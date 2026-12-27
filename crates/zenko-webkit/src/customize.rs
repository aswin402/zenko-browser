//! Unified AI Agent & CLI Customization Engine for Zenko Browser.
//!
//! Shared across:
//! - Linux WebKit2GTK live `customize` RPC (`engine.rs`)
//! - macOS / Windows native live `customize` RPC (`engine_cross.rs`)
//! - Standalone CLI (`zenko-browser customize ...`) for ANY external AI agent
//!
//! Persists all changes atomically to `zenko.toml`, `custom_studio.json`, and
//! `<data_dir>/assets/{images,fonts}/` while enforcing strict input sanitization,
//! zero-regex validation, and 60/30/10 theme coherence.

use crate::home_feeds::{import_remote_font_to_asset, resolve_any_image_to_asset};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use zenko_browser_core::{
    BrowserConfig, BrowserThemeColors, ChromeSearchBarConfig, ChromeTabsConfig,
    CustomBackgroundSpec, CustomFontSpec, CustomIconPackSpec, CustomWidgetSpec, HomePageConfig,
    ShellAnimLayer, ShellBackgroundConfig, StandaloneBrowserSettings, ZBROWSER_CUSTOMIZE_OPS,
    ZBROWSER_HOME_BACKDROPS, ZBROWSER_HOME_WIDGETS, custom_studio_summary_json, delete_custom_background,
    delete_custom_font, delete_custom_icon_pack, delete_custom_widget, expand_local_asset_path,
    find_theme_preset, import_font_asset_from_data_url, import_font_asset_from_local_path,
    load_custom_studio, resolve_is_dark_mode, resolve_theme_for_mode,
    save_standalone_browser_settings, update_custom_widget_data, upsert_custom_background,
    upsert_custom_font, upsert_custom_icon_pack, upsert_custom_widget, upsert_pinned_shortcut,
};

/// Result of executing a customization operation, indicating which live UI layers to refresh.
#[derive(Debug, Clone)]
pub struct CustomizeApplyEffect {
    pub response: Value,
    pub reload_theme: bool,
    pub reload_shell_bg: bool,
    pub reload_shell_layout: bool,
    pub reload_home: bool,
    pub reload_studio: bool,
    pub reload_settings: bool,
    pub widget_data_push: Option<(String, Value)>,
    pub updated_browser: BrowserConfig,
    pub updated_theme: BrowserThemeColors,
    pub toast: Option<String>,
}

fn parse_widget_from_value(raw: &Value) -> CustomWidgetSpec {
    let obj = raw.get("widget").unwrap_or(raw);
    let label = obj
        .get("label")
        .or_else(|| obj.get("title"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let script = obj
        .get("script")
        .or_else(|| obj.get("js"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    CustomWidgetSpec {
        id: obj
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        label,
        category: obj
            .get("category")
            .and_then(Value::as_str)
            .unwrap_or("AI Studio")
            .to_string(),
        description: obj
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        icon_svg: obj
            .get("icon_svg")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        html: obj
            .get("html")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        css: obj
            .get("css")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        script,
        data: obj.get("data").cloned().unwrap_or(Value::Null),
        height_px: obj
            .get("height_px")
            .and_then(Value::as_u64)
            .map(|n| n as u16)
            .unwrap_or(168),
        col_span: obj
            .get("col_span")
            .and_then(Value::as_u64)
            .map(|n| n as u8)
            .unwrap_or(1),
        author: obj
            .get("author")
            .and_then(Value::as_str)
            .unwrap_or("ai")
            .to_string(),
        updated_at: String::new(),
    }
}

fn parse_background_from_value(raw: &Value) -> CustomBackgroundSpec {
    let obj = raw.get("background").unwrap_or(raw);
    let script = obj
        .get("script")
        .or_else(|| obj.get("js"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let shell_layers: Vec<ShellAnimLayer> = obj
        .get("shell_layers")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    CustomBackgroundSpec {
        id: obj
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        label: obj
            .get("label")
            .or_else(|| obj.get("title"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        category: obj
            .get("category")
            .and_then(Value::as_str)
            .unwrap_or("Custom")
            .to_string(),
        description: obj
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        target: obj
            .get("target")
            .and_then(Value::as_str)
            .unwrap_or(if !shell_layers.is_empty() && script.is_empty() {
                "shell"
            } else if !shell_layers.is_empty() {
                "both"
            } else {
                "home"
            })
            .to_string(),
        html: obj
            .get("html")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        css: obj
            .get("css")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        script,
        shell_layers,
        author: obj
            .get("author")
            .and_then(Value::as_str)
            .unwrap_or("ai")
            .to_string(),
        updated_at: String::new(),
    }
}

fn parse_icon_pack_from_value(raw: &Value) -> CustomIconPackSpec {
    let obj = raw.get("pack").unwrap_or(raw);
    let stroke_width = match obj.get("stroke_width") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => "1.75".to_string(),
    };
    let mut icons = BTreeMap::new();
    if let Some(map) = obj.get("icons").and_then(Value::as_object) {
        for (k, v) in map {
            if let Some(s) = v.as_str() {
                icons.insert(k.clone(), s.to_string());
            }
        }
    }
    CustomIconPackSpec {
        id: obj
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        label: obj
            .get("label")
            .or_else(|| obj.get("title"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        source: obj
            .get("source")
            .or_else(|| obj.get("author"))
            .and_then(Value::as_str)
            .unwrap_or("AI Vector Pack")
            .to_string(),
        category: "custom".to_string(),
        note: obj
            .get("note")
            .or_else(|| obj.get("description"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        stroke_width,
        linecap: obj
            .get("linecap")
            .and_then(Value::as_str)
            .unwrap_or("round")
            .to_string(),
        linejoin: obj
            .get("linejoin")
            .and_then(Value::as_str)
            .unwrap_or("round")
            .to_string(),
        animated: obj.get("animated").and_then(Value::as_bool).unwrap_or(false),
        icons,
        updated_at: String::new(),
    }
}

fn merge_home_patch(base: &HomePageConfig, patch: &Value, data_dir: &Path) -> HomePageConfig {
    let mut val = serde_json::to_value(base).unwrap_or_else(|_| json!({}));
    if let (Some(dst), Some(src)) = (val.as_object_mut(), patch.as_object()) {
        for (k, v) in src {
            dst.insert(k.clone(), v.clone());
        }
    }
    let mut merged: HomePageConfig = serde_json::from_value(val).unwrap_or_else(|_| base.clone());
    if !merged.wallpaper_url.trim().is_empty()
        && !merged
            .wallpaper_url
            .trim()
            .starts_with(zenko_browser_core::ZBROWSER_ASSET_URI_PREFIX)
        && let Some((asset_uri, _)) = resolve_any_image_to_asset(data_dir, &merged.wallpaper_url)
    {
        merged.wallpaper_url = asset_uri;
    }
    merged.sanitized()
}

fn merge_shell_bg_patch(
    base: &ShellBackgroundConfig,
    patch: &Value,
    data_dir: &Path,
) -> ShellBackgroundConfig {
    let mut val = serde_json::to_value(base).unwrap_or_else(|_| json!({}));
    if let (Some(dst), Some(src)) = (val.as_object_mut(), patch.as_object()) {
        for (k, v) in src {
            dst.insert(k.clone(), v.clone());
        }
    }
    let mut merged: ShellBackgroundConfig =
        serde_json::from_value(val).unwrap_or_else(|_| base.clone());
    if !merged.image_url.trim().is_empty()
        && !merged
            .image_url
            .trim()
            .starts_with(zenko_browser_core::ZBROWSER_ASSET_URI_PREFIX)
        && let Some((asset_uri, _)) = resolve_any_image_to_asset(data_dir, &merged.image_url)
    {
        merged.image_url = asset_uri;
    }
    merged.sanitized()
}

/// Executes any customization operation cleanly against `data_dir` + `cfg_path` (`zenko.toml`)
/// and returns both the structured JSON result and exact live-UI reload flags.
pub fn execute_customize_op(
    data_dir: &Path,
    cfg_path: &Path,
    params: &Value,
) -> Result<CustomizeApplyEffect, String> {
    let op = params
        .get("op")
        .or_else(|| params.get("action"))
        .and_then(Value::as_str)
        .unwrap_or("status")
        .trim()
        .to_ascii_lowercase();

    let mut settings = StandaloneBrowserSettings::load_or_default(cfg_path);
    let mut effect = CustomizeApplyEffect {
        response: json!({ "ok": true }),
        reload_theme: false,
        reload_shell_bg: false,
        reload_shell_layout: false,
        reload_home: false,
        reload_studio: false,
        reload_settings: false,
        widget_data_push: None,
        updated_browser: settings.browser.clone(),
        updated_theme: settings.browser_theme.clone(),
        toast: None,
    };

    match op.as_str() {
        "status" | "get" => {
            let studio = load_custom_studio(data_dir);
            effect.response = json!({
                "ok": true,
                "supported_ops": ZBROWSER_CUSTOMIZE_OPS,
                "browser": {
                    "search_engine": settings.browser.search_engine,
                    "color_mode": settings.browser.color_mode,
                    "theme_preset": settings.browser.theme_preset,
                    "font_preset": settings.browser.font_preset,
                    "icon_pack": settings.browser.icon_pack,
                    "shell_layout": settings.browser.shell_layout,
                    "compact_mode": settings.browser.compact_mode,
                    "restore_on_crash": settings.browser.restore_on_crash,
                    "auto_open_pinned_sites": settings.browser.auto_open_pinned_sites,
                    "glance_trigger": settings.browser.glance_trigger,
                    "shell_bg": settings.browser.shell_bg,
                    "search_bar": settings.browser.search_bar,
                    "tabs_ui": settings.browser.tabs_ui,
                    "home": settings.browser.home,
                },
                "theme": settings.browser_theme,
                "custom_studio": custom_studio_summary_json(&studio),
            });
            return Ok(effect);
        }
        "apply" | "set" => {
            let patch = params.get("patch").unwrap_or(params);
            let mut preset_or_mode_changed = false;

            if let Some(se) = patch.get("search_engine").and_then(Value::as_str)
                && !se.trim().is_empty()
            {
                settings.browser.search_engine = se.trim().to_ascii_lowercase();
                effect.reload_settings = true;
            }
            if let Some(cm) = patch.get("color_mode").and_then(Value::as_str) {
                let norm = match cm.trim().to_ascii_lowercase().as_str() {
                    "light" => "light",
                    "system" => "system",
                    _ => "dark",
                };
                settings.browser.color_mode = norm.to_string();
                preset_or_mode_changed = true;
                effect.reload_theme = true;
                effect.reload_shell_bg = true;
            }
            if let Some(tp) = patch.get("theme_preset").and_then(Value::as_str)
                && !tp.trim().is_empty()
            {
                settings.browser.theme_preset = tp.trim().to_ascii_lowercase();
                preset_or_mode_changed = true;
                effect.reload_theme = true;
                effect.reload_shell_bg = true;
            }
            if preset_or_mode_changed
                && let Some(preset) = find_theme_preset(&settings.browser.theme_preset)
            {
                let dark = resolve_is_dark_mode(&settings.browser.color_mode);
                settings.browser_theme = resolve_theme_for_mode(
                    preset,
                    dark,
                    &settings.browser_theme.chrome_style,
                    &settings.browser_theme.window_controls,
                );
            }
            if let Some(th_val) = patch.get("theme") {
                let mut cur = serde_json::to_value(&settings.browser_theme).unwrap_or_else(|_| json!({}));
                if let (Some(dst), Some(src)) = (cur.as_object_mut(), th_val.as_object()) {
                    for (k, v) in src {
                        dst.insert(k.clone(), v.clone());
                    }
                }
                if let Ok(parsed) = serde_json::from_value::<BrowserThemeColors>(cur) {
                    settings.browser_theme = parsed;
                    effect.reload_theme = true;
                    effect.reload_shell_bg = true;
                }
            }
            if let Some(acc) = patch.get("accent").and_then(Value::as_str)
                && acc.starts_with('#')
                && acc.len() == 7
            {
                settings.browser_theme.accent = acc.to_string();
                effect.reload_theme = true;
            }
            if let Some(fp) = patch.get("font_preset").and_then(Value::as_str)
                && !fp.trim().is_empty()
            {
                settings.browser.font_preset = fp.trim().to_ascii_lowercase();
                effect.reload_theme = true;
            }
            if let Some(ip) = patch.get("icon_pack").and_then(Value::as_str)
                && !ip.trim().is_empty()
            {
                settings.browser.icon_pack = ip.trim().to_ascii_lowercase();
                effect.reload_theme = true;
            }
            if let Some(sl) = patch.get("shell_layout").and_then(Value::as_str) {
                settings.browser.shell_layout = match sl.trim().eq_ignore_ascii_case("top_bar") {
                    true => "top_bar".to_string(),
                    false => "left_sidebar".to_string(),
                };
                effect.reload_shell_layout = true;
                effect.reload_shell_bg = true;
            }
            if let Some(cm) = patch.get("compact_mode").and_then(Value::as_bool) {
                settings.browser.compact_mode = cm;
                effect.reload_shell_layout = true;
            }
            if let Some(sbg) = patch.get("shell_bg") {
                settings.browser.shell_bg = merge_shell_bg_patch(&settings.browser.shell_bg, sbg, data_dir);
                effect.reload_shell_bg = true;
            }
            if let Some(hp) = patch.get("home") {
                settings.browser.home = merge_home_patch(&settings.browser.home, hp, data_dir);
                effect.reload_home = true;
            }
            if let Some(sb) = patch.get("search_bar") {
                let mut cur = serde_json::to_value(&settings.browser.search_bar).unwrap_or_else(|_| json!({}));
                if let (Some(dst), Some(src)) = (cur.as_object_mut(), sb.as_object()) {
                    for (k, v) in src {
                        dst.insert(k.clone(), v.clone());
                    }
                }
                if let Ok(parsed) = serde_json::from_value::<ChromeSearchBarConfig>(cur) {
                    settings.browser.search_bar = parsed.sanitized();
                    effect.reload_shell_bg = true;
                }
            }
            if let Some(tb) = patch.get("tabs_ui") {
                let mut cur = serde_json::to_value(&settings.browser.tabs_ui).unwrap_or_else(|_| json!({}));
                if let (Some(dst), Some(src)) = (cur.as_object_mut(), tb.as_object()) {
                    for (k, v) in src {
                        dst.insert(k.clone(), v.clone());
                    }
                }
                if let Ok(parsed) = serde_json::from_value::<ChromeTabsConfig>(cur) {
                    settings.browser.tabs_ui = parsed.sanitized();
                    effect.reload_shell_bg = true;
                }
            }
            if let Some(gt) = patch.get("glance_trigger").and_then(Value::as_str) {
                settings.browser.glance_trigger = match gt.trim().to_ascii_lowercase().as_str() {
                    "shift_click" => "shift_click",
                    "alt_or_shift" => "alt_or_shift",
                    _ => "alt_click",
                }
                .to_string();
            }
            if let Some(v) = patch.get("restore_on_crash").and_then(Value::as_bool) {
                settings.browser.restore_on_crash = v;
            }
            if let Some(v) = patch.get("auto_open_pinned_sites").and_then(Value::as_bool) {
                settings.browser.auto_open_pinned_sites = v;
            }
            if let Some(shortcuts) = patch.get("shortcuts").and_then(Value::as_array) {
                for sc in shortcuts {
                    let url = sc.get("url").and_then(Value::as_str).unwrap_or("");
                    let title = sc.get("title").and_then(Value::as_str).unwrap_or("");
                    if !url.trim().is_empty() {
                        let sc_id = sc.get("id").and_then(Value::as_str);
                        let _ = upsert_pinned_shortcut(data_dir, sc_id, title, url);
                        effect.reload_home = true;
                    }
                }
            }

            save_standalone_browser_settings(cfg_path, &settings.browser, &settings.browser_theme)
                .map_err(|e| format!("failed saving settings: {e}"))?;
            effect.reload_settings = true;
            effect.updated_browser = settings.browser.clone();
            effect.updated_theme = settings.browser_theme.clone();
            effect.toast = Some("Browser customization applied".to_string());
            effect.response = json!({
                "ok": true,
                "op": "apply",
                "browser": {
                    "color_mode": settings.browser.color_mode,
                    "theme_preset": settings.browser.theme_preset,
                    "font_preset": settings.browser.font_preset,
                    "icon_pack": settings.browser.icon_pack,
                    "shell_layout": settings.browser.shell_layout,
                    "shell_bg": settings.browser.shell_bg,
                    "search_bar": settings.browser.search_bar,
                    "tabs_ui": settings.browser.tabs_ui,
                    "glance_trigger": settings.browser.glance_trigger,
                    "restore_on_crash": settings.browser.restore_on_crash,
                    "home": settings.browser.home,
                },
                "theme": settings.browser_theme,
            });
            return Ok(effect);
        }
        "widget_upsert" => {
            let spec = parse_widget_from_value(params);
            let saved = upsert_custom_widget(data_dir, spec)
                .map_err(|e| format!("failed saving custom widget: {e}"))?;
            let enable = params
                .get("enable")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            if enable && !settings.browser.home.widgets.contains(&saved.id) {
                settings.browser.home.widgets.push(saved.id.clone());
                settings.browser.home = settings.browser.home.sanitized();
                save_standalone_browser_settings(
                    cfg_path,
                    &settings.browser,
                    &settings.browser_theme,
                )
                .map_err(|e| format!("failed enabling custom widget: {e}"))?;
            }
            effect.reload_studio = true;
            effect.reload_home = true;
            effect.reload_settings = true;
            effect.updated_browser = settings.browser;
            effect.updated_theme = settings.browser_theme;
            effect.toast = Some(format!("Widget \"{}\" ready", saved.label));
            effect.response = json!({
                "ok": true,
                "op": "widget_upsert",
                "widget": saved,
                "enabled": enable,
            });
            return Ok(effect);
        }
        "widget_update_data" => {
            let id = params
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if id.is_empty() {
                return Err("widget_update_data requires `id`".into());
            }
            let data = params.get("data").cloned().unwrap_or(Value::Null);
            let updated = update_custom_widget_data(data_dir, id, data.clone())
                .map_err(|e| format!("failed updating widget data: {e}"))?;
            if updated.is_none() {
                return Err(format!("custom widget `{id}` not found"));
            }
            effect.widget_data_push = Some((id.to_string(), data.clone()));
            effect.response = json!({
                "ok": true,
                "op": "widget_update_data",
                "id": id,
                "data": data,
            });
            return Ok(effect);
        }
        "widget_delete" => {
            let id = params
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if id.is_empty() {
                return Err("widget_delete requires `id`".into());
            }
            let removed = delete_custom_widget(data_dir, id)
                .map_err(|e| format!("failed deleting widget: {e}"))?;
            let before = settings.browser.home.widgets.len();
            settings.browser.home.widgets.retain(|w| w != id);
            if settings.browser.home.widgets.len() != before {
                save_standalone_browser_settings(
                    cfg_path,
                    &settings.browser,
                    &settings.browser_theme,
                )
                .map_err(|e| format!("failed saving settings: {e}"))?;
            }
            effect.reload_studio = true;
            effect.reload_home = true;
            effect.reload_settings = true;
            effect.updated_browser = settings.browser;
            effect.updated_theme = settings.browser_theme;
            effect.toast = Some("Custom widget deleted".to_string());
            effect.response = json!({
                "ok": true,
                "op": "widget_delete",
                "id": id,
                "deleted": removed,
            });
            return Ok(effect);
        }
        "widget_list" => {
            let studio = load_custom_studio(data_dir);
            effect.response = json!({
                "ok": true,
                "op": "widget_list",
                "active_widgets": settings.browser.home.widgets,
                "builtin_widgets": ZBROWSER_HOME_WIDGETS,
                "custom_widgets": studio.widgets,
            });
            return Ok(effect);
        }
        "background_upsert" => {
            let spec = parse_background_from_value(params);
            let saved = upsert_custom_background(data_dir, spec)
                .map_err(|e| format!("failed saving custom background: {e}"))?;
            let activate = params
                .get("activate")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            if activate {
                if saved.target != "shell" {
                    settings.browser.home.backdrop = saved.id.clone();
                    effect.reload_home = true;
                }
                if saved.target != "home" && !saved.shell_layers.is_empty() {
                    settings.browser.shell_bg.mode = "animated".to_string();
                    settings.browser.shell_bg.animated_id = saved.id.clone();
                    effect.reload_shell_bg = true;
                }
                settings.browser.home = settings.browser.home.sanitized();
                settings.browser.shell_bg = settings.browser.shell_bg.sanitized();
                save_standalone_browser_settings(
                    cfg_path,
                    &settings.browser,
                    &settings.browser_theme,
                )
                .map_err(|e| format!("failed activating background: {e}"))?;
            }
            effect.reload_studio = true;
            effect.reload_settings = true;
            effect.updated_browser = settings.browser;
            effect.updated_theme = settings.browser_theme;
            effect.toast = Some(format!("Background \"{}\" saved", saved.label));
            effect.response = json!({
                "ok": true,
                "op": "background_upsert",
                "background": saved,
                "activated": activate,
            });
            return Ok(effect);
        }
        "background_delete" => {
            let id = params
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if id.is_empty() {
                return Err("background_delete requires `id`".into());
            }
            let removed = delete_custom_background(data_dir, id)
                .map_err(|e| format!("failed deleting background: {e}"))?;
            let mut cfg_dirty = false;
            if settings.browser.home.backdrop == id {
                settings.browser.home.backdrop = "flat".to_string();
                effect.reload_home = true;
                cfg_dirty = true;
            }
            if settings.browser.shell_bg.animated_id == id {
                settings.browser.shell_bg.animated_id = "aurora_drift".to_string();
                effect.reload_shell_bg = true;
                cfg_dirty = true;
            }
            if cfg_dirty {
                let _ = save_standalone_browser_settings(
                    cfg_path,
                    &settings.browser,
                    &settings.browser_theme,
                );
            }
            effect.reload_studio = true;
            effect.reload_settings = true;
            effect.updated_browser = settings.browser;
            effect.updated_theme = settings.browser_theme;
            effect.toast = Some("Custom background deleted".to_string());
            effect.response = json!({
                "ok": true,
                "op": "background_delete",
                "id": id,
                "deleted": removed,
            });
            return Ok(effect);
        }
        "background_list" => {
            let studio = load_custom_studio(data_dir);
            effect.response = json!({
                "ok": true,
                "op": "background_list",
                "active_home_backdrop": settings.browser.home.backdrop,
                "active_shell_bg": settings.browser.shell_bg,
                "builtin_count": ZBROWSER_HOME_BACKDROPS.len(),
                "custom_backgrounds": studio.backgrounds,
            });
            return Ok(effect);
        }
        "font_import" => {
            let obj = params.get("font").unwrap_or(params);
            let mut asset_uri = String::new();
            let mut asset_format = String::new();
            let mut inferred_name = String::new();

            if let Some(data_url) = obj.get("data_url").and_then(Value::as_str)
                && !data_url.trim().is_empty()
            {
                let hint_name = obj.get("filename").and_then(Value::as_str).unwrap_or("");
                let hint_ext = Path::new(hint_name).extension().and_then(|e| e.to_str());
                let (uri, fmt, _) = import_font_asset_from_data_url(data_dir, data_url, hint_ext)
                    .map_err(|e| format!("failed importing font data URL: {e}"))?;
                asset_uri = uri;
                asset_format = fmt.to_string();
                inferred_name = Path::new(hint_name)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Custom Font")
                    .replace(['-', '_'], " ");
            } else if let Some(src) = obj
                .get("source")
                .or_else(|| obj.get("path"))
                .or_else(|| obj.get("url"))
                .and_then(Value::as_str)
                && !src.trim().is_empty()
            {
                let trimmed = src.trim();
                if expand_local_asset_path(trimmed).is_some() {
                    let (uri, fmt, p) = import_font_asset_from_local_path(data_dir, trimmed)
                        .map_err(|e| format!("failed importing local font: {e}"))?;
                    asset_uri = uri;
                    asset_format = fmt.to_string();
                    inferred_name = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Custom Font")
                        .replace(['-', '_'], " ");
                } else if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
                    let (uri, fmt, _) = import_remote_font_to_asset(data_dir, trimmed)
                        .ok_or_else(|| "failed downloading remote font file".to_string())?;
                    asset_uri = uri;
                    asset_format = fmt.to_string();
                    inferred_name = trimmed
                        .rsplit('/')
                        .next()
                        .unwrap_or("Custom Font")
                        .split('.')
                        .next()
                        .unwrap_or("Custom Font")
                        .replace(['-', '_'], " ");
                }
            }

            let label = obj
                .get("label")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .or_else(|| {
                    obj.get("family_name")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                })
                .unwrap_or_else(|| {
                    if inferred_name.is_empty() {
                        "Custom Font".to_string()
                    } else {
                        inferred_name.clone()
                    }
                });
            let family_name = obj
                .get("family_name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or_else(|| label.clone());

            let spec = CustomFontSpec {
                id: obj
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                label,
                brand: obj
                    .get("brand")
                    .or_else(|| obj.get("author"))
                    .and_then(Value::as_str)
                    .unwrap_or("Custom")
                    .to_string(),
                category: "custom".to_string(),
                note: obj
                    .get("note")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                family_name,
                css_stack: obj
                    .get("css_stack")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                display_stack: obj
                    .get("display_stack")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                mono_stack: obj
                    .get("mono_stack")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                gtk_family: obj
                    .get("gtk_family")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                letter_spacing: obj
                    .get("letter_spacing")
                    .and_then(Value::as_str)
                    .unwrap_or("0em")
                    .to_string(),
                asset_uri,
                asset_format,
                updated_at: String::new(),
            };
            let saved = upsert_custom_font(data_dir, spec)
                .map_err(|e| format!("failed saving custom font: {e}"))?;
            let activate = params
                .get("activate")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            if activate {
                settings.browser.font_preset = saved.id.clone();
                save_standalone_browser_settings(
                    cfg_path,
                    &settings.browser,
                    &settings.browser_theme,
                )
                .map_err(|e| format!("failed activating font: {e}"))?;
                effect.reload_theme = true;
            }
            effect.reload_studio = true;
            effect.reload_settings = true;
            effect.updated_browser = settings.browser;
            effect.updated_theme = settings.browser_theme;
            effect.toast = Some(format!("Font \"{}\" imported", saved.label));
            effect.response = json!({
                "ok": true,
                "op": "font_import",
                "font": saved,
                "activated": activate,
            });
            return Ok(effect);
        }
        "font_delete" => {
            let id = params
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if id.is_empty() {
                return Err("font_delete requires `id`".into());
            }
            let removed = delete_custom_font(data_dir, id)
                .map_err(|e| format!("failed deleting font: {e}"))?;
            if settings.browser.font_preset == id {
                settings.browser.font_preset = "apple_sf".to_string();
                let _ = save_standalone_browser_settings(
                    cfg_path,
                    &settings.browser,
                    &settings.browser_theme,
                );
                effect.reload_theme = true;
            }
            effect.reload_studio = true;
            effect.reload_settings = true;
            effect.updated_browser = settings.browser;
            effect.updated_theme = settings.browser_theme;
            effect.toast = Some("Custom font removed".to_string());
            effect.response = json!({
                "ok": true,
                "op": "font_delete",
                "id": id,
                "deleted": removed,
            });
            return Ok(effect);
        }
        "font_list" => {
            let studio = load_custom_studio(data_dir);
            effect.response = json!({
                "ok": true,
                "op": "font_list",
                "active_font_preset": settings.browser.font_preset,
                "custom_fonts": studio.fonts,
            });
            return Ok(effect);
        }
        "icon_pack_upsert" => {
            let spec = parse_icon_pack_from_value(params);
            let saved = upsert_custom_icon_pack(data_dir, spec)
                .map_err(|e| format!("failed saving custom icon pack: {e}"))?;
            let activate = params
                .get("activate")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            if activate {
                settings.browser.icon_pack = saved.id.clone();
                save_standalone_browser_settings(
                    cfg_path,
                    &settings.browser,
                    &settings.browser_theme,
                )
                .map_err(|e| format!("failed activating icon pack: {e}"))?;
                effect.reload_theme = true;
            }
            effect.reload_studio = true;
            effect.reload_settings = true;
            effect.updated_browser = settings.browser;
            effect.updated_theme = settings.browser_theme;
            effect.toast = Some(format!("Icon pack \"{}\" imported", saved.label));
            effect.response = json!({
                "ok": true,
                "op": "icon_pack_upsert",
                "icon_pack": saved,
                "activated": activate,
            });
            return Ok(effect);
        }
        "icon_pack_delete" => {
            let id = params
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if id.is_empty() {
                return Err("icon_pack_delete requires `id`".into());
            }
            let removed = delete_custom_icon_pack(data_dir, id)
                .map_err(|e| format!("failed deleting icon pack: {e}"))?;
            if settings.browser.icon_pack == id {
                settings.browser.icon_pack = "lucide_animated".to_string();
                let _ = save_standalone_browser_settings(
                    cfg_path,
                    &settings.browser,
                    &settings.browser_theme,
                );
                effect.reload_theme = true;
            }
            effect.reload_studio = true;
            effect.reload_settings = true;
            effect.updated_browser = settings.browser;
            effect.updated_theme = settings.browser_theme;
            effect.toast = Some("Custom icon pack removed".to_string());
            effect.response = json!({
                "ok": true,
                "op": "icon_pack_delete",
                "id": id,
                "deleted": removed,
            });
            return Ok(effect);
        }
        "icon_pack_list" => {
            let studio = load_custom_studio(data_dir);
            effect.response = json!({
                "ok": true,
                "op": "icon_pack_list",
                "active_icon_pack": settings.browser.icon_pack,
                "custom_icon_packs": studio.icon_packs,
            });
            return Ok(effect);
        }
        "image_import" => {
            let source = params
                .get("source")
                .or_else(|| params.get("url"))
                .or_else(|| params.get("path"))
                .or_else(|| params.get("data_url"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if source.is_empty() {
                return Err("image_import requires `source` (local path, https URL, or data:image URL)".into());
            }
            let (asset_uri, local_path) = resolve_any_image_to_asset(data_dir, source)
                .ok_or_else(|| "could not import image (check format PNG/JPG/WebP/GIF/AVIF/SVG and <= 16 MB)".to_string())?;
            let target = params
                .get("target")
                .and_then(Value::as_str)
                .unwrap_or("home")
                .trim()
                .to_ascii_lowercase();
            let dim_opt = params.get("dim").and_then(Value::as_u64).map(|d| d.min(90) as u8);
            let blur_opt = params.get("blur").and_then(Value::as_u64).map(|b| b.min(24) as u8);

            let mut cfg_changed = false;
            if target == "home" || target == "both" {
                settings.browser.home.backdrop = "custom".to_string();
                settings.browser.home.wallpaper_url = asset_uri.clone();
                if let Some(d) = dim_opt {
                    settings.browser.home.wallpaper_dim = d;
                }
                if let Some(b) = blur_opt {
                    settings.browser.home.wallpaper_blur = b;
                }
                settings.browser.home = settings.browser.home.sanitized();
                effect.reload_home = true;
                cfg_changed = true;
            }
            if target == "shell" || target == "both" {
                settings.browser.shell_bg.mode = "image".to_string();
                settings.browser.shell_bg.image_url = asset_uri.clone();
                if let Some(d) = dim_opt {
                    settings.browser.shell_bg.dim = d;
                }
                settings.browser.shell_bg = settings.browser.shell_bg.sanitized();
                effect.reload_shell_bg = true;
                cfg_changed = true;
            }
            if cfg_changed {
                save_standalone_browser_settings(
                    cfg_path,
                    &settings.browser,
                    &settings.browser_theme,
                )
                .map_err(|e| format!("failed saving image settings: {e}"))?;
                effect.reload_settings = true;
            }
            effect.updated_browser = settings.browser;
            effect.updated_theme = settings.browser_theme;
            effect.toast = Some("Background image applied".to_string());
            effect.response = json!({
                "ok": true,
                "op": "image_import",
                "asset_uri": asset_uri,
                "local_path": local_path.display().to_string(),
                "target": target,
            });
            return Ok(effect);
        }
        "reset" => {
            let scope = params
                .get("scope")
                .and_then(Value::as_str)
                .unwrap_or("all")
                .trim()
                .to_ascii_lowercase();
            if scope == "home" || scope == "all" {
                settings.browser.home = HomePageConfig::default();
                effect.reload_home = true;
            }
            if scope == "shell_bg" || scope == "all" {
                settings.browser.shell_bg = ShellBackgroundConfig::default();
                effect.reload_shell_bg = true;
            }
            if scope == "theme" || scope == "all" {
                settings.browser.theme_preset = "obsidian_vermilion".to_string();
                settings.browser.color_mode = "dark".to_string();
                settings.browser.font_preset = "apple_sf".to_string();
                settings.browser.icon_pack = "lucide_animated".to_string();
                settings.browser_theme = BrowserThemeColors::default();
                effect.reload_theme = true;
                effect.reload_shell_bg = true;
            }
            save_standalone_browser_settings(cfg_path, &settings.browser, &settings.browser_theme)
                .map_err(|e| format!("failed resetting settings: {e}"))?;
            effect.reload_settings = true;
            effect.updated_browser = settings.browser;
            effect.updated_theme = settings.browser_theme;
            effect.toast = Some("Customization reset to defaults".to_string());
            effect.response = json!({ "ok": true, "op": "reset", "scope": scope });
            return Ok(effect);
        }
        other => {
            return Err(format!(
                "unknown customize op `{other}` (valid: {})",
                ZBROWSER_CUSTOMIZE_OPS.join(", ")
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn customize_engine_roundtrips_widgets_backgrounds_fonts_icons_and_images() {
        let dir = std::env::temp_dir().join(format!("zenko_customize_test_{}", zenko_browser_core::new_id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let cfg_path = dir.join("zenko.toml");

        // 1. Upsert AI widget + stream live data
        let w_eff = execute_customize_op(
            &dir,
            &cfg_path,
            &json!({
                "op": "widget_upsert",
                "id": "cw_test_pulse",
                "label": "Test Pulse",
                "html": "<div id='v'>0</div>",
                "script": "window.addEventListener('message',()=>{});",
                "data": { "score": 99 },
                "enable": true,
            }),
        )
        .expect("widget upsert");
        assert!(w_eff.reload_home);
        assert!(w_eff.updated_browser.home.widgets.contains(&"cw_test_pulse".to_string()));

        let d_eff = execute_customize_op(
            &dir,
            &cfg_path,
            &json!({
                "op": "widget_update_data",
                "id": "cw_test_pulse",
                "data": { "score": 100 },
            }),
        )
        .expect("widget data");
        assert_eq!(d_eff.widget_data_push.as_ref().map(|(id, _)| id.as_str()), Some("cw_test_pulse"));

        // 2. Import image from local PNG file for both home + shell
        let png_path = dir.join("wall.png");
        let tiny_png: [u8; 16] = [
            0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A,
            0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D', b'R',
        ];
        std::fs::write(&png_path, tiny_png).expect("write png");
        let img_eff = execute_customize_op(
            &dir,
            &cfg_path,
            &json!({
                "op": "image_import",
                "source": png_path.to_string_lossy(),
                "target": "both",
                "dim": 40,
                "blur": 6,
            }),
        )
        .expect("image import");
        assert!(img_eff.updated_browser.home.wallpaper_url.starts_with("zenko://asset/images/"));
        assert!(img_eff.updated_browser.shell_bg.image_url.starts_with("zenko://asset/images/"));
        assert_eq!(img_eff.updated_browser.home.backdrop, "custom");
        assert_eq!(img_eff.updated_browser.shell_bg.mode, "image");

        // 3. Upsert custom background + font + icon pack
        let bg_eff = execute_customize_op(
            &dir,
            &cfg_path,
            &json!({
                "op": "background_upsert",
                "id": "cbg_test_wave",
                "label": "Test Wave",
                "target": "both",
                "script": "window.render=()=>{};",
                "shell_layers": [{ "kind": "orb", "cx": 0.5, "cy": 0.5, "radius": 0.4 }],
            }),
        )
        .expect("bg upsert");
        assert_eq!(bg_eff.updated_browser.home.backdrop, "cbg_test_wave");
        assert_eq!(bg_eff.updated_browser.shell_bg.animated_id, "cbg_test_wave");

        let f_eff = execute_customize_op(
            &dir,
            &cfg_path,
            &json!({
                "op": "font_import",
                "id": "cfont_test_sans",
                "label": "Test Sans",
                "family_name": "Inter",
            }),
        )
        .expect("font import");
        assert_eq!(f_eff.updated_browser.font_preset, "cfont_test_sans");

        let ic_eff = execute_customize_op(
            &dir,
            &cfg_path,
            &json!({
                "op": "icon_pack_upsert",
                "id": "cicon_test_geo",
                "label": "Test Geo",
                "icons": { "home": "<circle cx=\"12\" cy=\"12\" r=\"6\"/>" },
            }),
        )
        .expect("icon pack upsert");
        assert_eq!(ic_eff.updated_browser.icon_pack, "cicon_test_geo");

        let st = execute_customize_op(&dir, &cfg_path, &json!({ "op": "status" })).expect("status");
        assert_eq!(st.response["ok"], true);
        assert_eq!(st.response["custom_studio"]["widgets"].as_array().map(|a| a.len()), Some(1));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
