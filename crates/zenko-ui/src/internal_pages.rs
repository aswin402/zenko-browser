//! Zero-network 60/30/10 native internal pages for Zenko Browser:
//! - `zenko://bookmarks` — Playlist/category-organized Bookmarks manager with full live CRUD
//! - `zenko://settings` — Extensible multi-section Browser Settings workbench (persists to `zenko.toml`)
//!
//! Both pages communicate strictly with Rust over the `zenko://`-gated WebKit script message
//! handler `zenkoInternal` (zero open ports, zero external network requests).

use crate::home_backgrounds::{ZENKO_HOME_BACKGROUNDS_JS, ZENKO_HOME_BG_HOST_CSS};
use crate::icons::{
    IconPackStyle, ZENKO_ICON_MOTION_CSS, build_custom_fonts_face_css,
    build_icon_packs_svg_payload_with_custom,
};
use serde_json::{Value, json};
use std::path::Path;
use zenko_browser_core::{
    AdblockLevel, AdblockRuleSet, AdblockStats, BrowserConfig, BrowserThemeColors, BrowserVault,
    KeyringBackendKind, OsKeyringStore, SavedLoginMeta, StandaloneBrowserSettings,
    ZBROWSER_ADBLOCK_LEVELS,
    ZBROWSER_ADBLOCK_LIST_SOURCES, ZBROWSER_ADBLOCK_MAX_WEBKIT_RULES, ZBROWSER_APP_NAME,
    ZBROWSER_CHROME_STYLES, ZBROWSER_CLIPBOARD_AUTOCLEAR_SECS, ZBROWSER_COLOR_MODES,
    ZBROWSER_CONTAINER_PRESETS, ZBROWSER_ENGINE_DESCRIPTORS, ZBROWSER_FONT_PRESETS,
    ZBROWSER_GLANCE_TRIGGERS, ZBROWSER_HOME_ALIGNMENTS, ZBROWSER_HOME_BACKDROPS,
    ZBROWSER_HOME_SEARCH_RADII, ZBROWSER_HOME_SEARCH_SIZES, ZBROWSER_HOME_SEARCH_VARIANTS,
    ZBROWSER_HOME_SHORTCUT_COLUMNS, ZBROWSER_HOME_SHORTCUT_STYLES, ZBROWSER_HOME_WIDGET_COLUMNS,
    ZBROWSER_HOME_WIDGETS, ZBROWSER_ICON_PACKS, ZBROWSER_INTERNAL_MSG_HANDLER,
    ZBROWSER_IPC_SOCKET_NAME, ZBROWSER_LAST_SESSION_FILENAME, ZBROWSER_LOGIN_NEVER_FILENAME,
    ZBROWSER_MEMORY_SAVER_PRESETS, ZBROWSER_SAVED_LOGINS_FILENAME, ZBROWSER_SEARCH_BANGS,
    ZBROWSER_SEARCH_BAR_DENSITIES, ZBROWSER_SEARCH_BAR_STYLES, ZBROWSER_SEARCH_ENGINES,
    ZBROWSER_SHELL_BG_ANIMATED, ZBROWSER_SHELL_BG_GRADIENTS, ZBROWSER_SHELL_BG_MODES,
    ZBROWSER_SHELL_LAYOUTS, ZBROWSER_TABS_DENSITIES, ZBROWSER_TABS_STYLES,
    ZBROWSER_THEME_PRESETS, ZBROWSER_VAULT_AUDIT_MAX_ENTRIES, ZBROWSER_VAULT_ENC_FILENAME,
    ZBROWSER_VAULT_KEY_FILENAME, ZBROWSER_WINDOW_CONTROL_STYLES, find_font_preset,
    list_agent_env_handles, load_bookmark_categories, load_bookmarks_store,
    load_custom_adblock_rules, load_custom_bangs, load_custom_studio, load_vault_audit_log,
    load_vault_credential_policy, load_workspace_store, resolve_font_spec,
    verify_vault_audit_chain,
};

fn sanitize_css_token(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 48
        || trimmed.contains(';')
        || trimmed.contains('{')
        || trimmed.contains('}')
        || trimmed.contains('<')
    {
        return fallback.to_string();
    }
    trimmed.to_string()
}

/// Serializes JSON safely for embedding inside an HTML `<script>` block (prevents `</script>` breakouts).
pub fn safe_json_for_script(val: &Value) -> String {
    let raw = serde_json::to_string(val).unwrap_or_else(|_| "{}".into());
    let mut out = String::with_capacity(raw.len() + 16);
    for ch in raw.chars() {
        match ch {
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            other => out.push(other),
        }
    }
    out
}

/// Builds the JSON state payload shared with `zenko://bookmarks` on initial load and live CRUD syncs.
pub fn build_bookmarks_state_payload(data_dir: &Path, toast: Option<&str>) -> Value {
    let bookmarks = load_bookmarks_store(data_dir);
    let categories = load_bookmark_categories(data_dir);
    let duplicate_groups = zenko_browser_core::find_duplicate_bookmarks(&bookmarks);
    let pinned_count = bookmarks.iter().filter(|b| b.pinned && !b.is_separator()).count();
    let hidden_count = bookmarks.iter().filter(|b| b.hidden).count();
    let broken_count = bookmarks.iter().filter(|b| b.health_status == "broken").count();
    let redirect_count = bookmarks.iter().filter(|b| b.health_status == "redirect").count();
    json!({
        "bookmarks": bookmarks,
        "categories": categories,
        "duplicate_groups": duplicate_groups,
        "pinned_count": pinned_count,
        "hidden_count": hidden_count,
        "broken_count": broken_count,
        "redirect_count": redirect_count,
        "toast": toast.unwrap_or(""),
    })
}

fn load_saved_logins_meta(data_dir: &Path) -> Vec<SavedLoginMeta> {
    let path = data_dir.join(ZBROWSER_SAVED_LOGINS_FILENAME);
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<SavedLoginMeta>>(&raw).ok())
        .unwrap_or_default()
}

/// Builds the JSON state payload shared with `zenko://settings` (strictly non-secret metadata).
pub fn build_settings_state_payload(
    data_dir: &Path,
    profile_dir: &Path,
    config: &BrowserConfig,
    theme: &BrowserThemeColors,
    toast: Option<&str>,
) -> Value {
    build_settings_state_payload_with_shield(
        data_dir,
        profile_dir,
        config,
        theme,
        None,
        0,
        toast,
    )
}

/// Builds the JSON state payload shared with `zenko://settings`, including live Zenko Shield stats.
pub fn build_settings_state_payload_with_shield(
    data_dir: &Path,
    profile_dir: &Path,
    config: &BrowserConfig,
    theme: &BrowserThemeColors,
    shield_stats: Option<&AdblockStats>,
    shield_blocked_count: u64,
    toast: Option<&str>,
) -> Value {
    build_settings_state_payload_with_vault(
        data_dir,
        profile_dir,
        config,
        theme,
        shield_stats,
        shield_blocked_count,
        None,
        toast,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_settings_state_payload_with_vault(
    data_dir: &Path,
    profile_dir: &Path,
    config: &BrowserConfig,
    theme: &BrowserThemeColors,
    shield_stats: Option<&AdblockStats>,
    shield_blocked_count: u64,
    vault_opt: Option<&BrowserVault>,
    toast: Option<&str>,
) -> Value {
    let computed_stats = match shield_stats {
        Some(s) => s.clone(),
        None => {
            let level = AdblockLevel::parse(&config.adblock_level);
            AdblockRuleSet::with_builtins(level)
                .compile_webkit_content_blocker_json(
                    &config.adblock_allowlist,
                    ZBROWSER_ADBLOCK_MAX_WEBKIT_RULES,
                    0,
                    0,
                )
                .stats
        }
    };
    let custom_adblock_rules = load_custom_adblock_rules(data_dir);
    let custom_bangs = load_custom_bangs(data_dir);
    let workspaces = load_workspace_store(data_dir);
    let search_engines: Vec<Value> = ZBROWSER_SEARCH_ENGINES
        .iter()
        .map(|e| {
            json!({
                "id": e.id,
                "label": e.label,
                "privacy_note": e.privacy_note,
            })
        })
        .collect();
    let bangs: Vec<Value> = ZBROWSER_SEARCH_BANGS
        .iter()
        .map(|b| {
            json!({
                "tag": b.tag,
                "label": b.label,
                "home_url": b.home_url,
            })
        })
        .collect();
    let owned_vault;
    let vault = match vault_opt {
        Some(v) => v,
        None => {
            owned_vault = BrowserVault::open(
                data_dir.join(ZBROWSER_VAULT_ENC_FILENAME),
                data_dir.join(ZBROWSER_VAULT_KEY_FILENAME),
            );
            &owned_vault
        }
    };
    let vault_health = vault.health_check();
    let probed_keyring = OsKeyringStore::probe_backend();
    let keyring_available = probed_keyring != KeyringBackendKind::File0600Fallback;
    let keyring_name = probed_keyring.as_str();
    let saved_logins: Vec<Value> = load_saved_logins_meta(data_dir)
        .into_iter()
        .map(|m| {
            let pol = load_vault_credential_policy(vault, &m.id);
            json!({
                "id": m.id,
                "domain": m.domain,
                "origin": pol.as_ref().map(|p| p.origin.as_str()).unwrap_or(m.url.as_str()),
                "username": m.username,
                "label": m.label,
                "agent_allowed": pol.as_ref().map(|p| p.agent_autofill_allowed).unwrap_or(false),
                "uri_match_mode": pol.as_ref().map(|p| p.uri_match_mode.as_str()).unwrap_or("base_domain"),
                "has_totp": pol.as_ref().map(|p| p.has_totp).unwrap_or(false),
                "env_alias": pol.as_ref().map(|p| p.env_alias.as_str()).unwrap_or(""),
                "use_count": pol.as_ref().map(|p| p.use_count).unwrap_or(0),
                "updated_at": m.updated_at,
            })
        })
        .collect();
    let agent_env_handles = list_agent_env_handles(vault);
    let full_audit = load_vault_audit_log(data_dir, ZBROWSER_VAULT_AUDIT_MAX_ENTRIES);
    let audit_chain_valid = verify_vault_audit_chain(&full_audit);
    let recent_audit: Vec<_> = full_audit.iter().rev().take(25).cloned().collect();
    let never_save_domains: Vec<String> =
        std::fs::read_to_string(data_dir.join(ZBROWSER_LOGIN_NEVER_FILENAME))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

    let custom_studio = load_custom_studio(data_dir);
    let tt_store = zenko_browser_core::load_time_tracker_store(data_dir);
    let tt_now = zenko_browser_core::now_unix_secs();
    let time_tracker_today = zenko_browser_core::build_time_report(
        &tt_store,
        zenko_browser_core::TimePeriod::Today,
        zenko_browser_core::TimeSortOrder::TimeDesc,
        12,
        tt_now,
    );
    let time_tracker_week = zenko_browser_core::build_time_report(
        &tt_store,
        zenko_browser_core::TimePeriod::Week,
        zenko_browser_core::TimeSortOrder::TimeDesc,
        12,
        tt_now,
    );
    let time_tracker_month = zenko_browser_core::build_time_report(
        &tt_store,
        zenko_browser_core::TimePeriod::Month,
        zenko_browser_core::TimeSortOrder::TimeDesc,
        12,
        tt_now,
    );
    let custom_fonts_css = build_custom_fonts_face_css(&custom_studio.fonts);

    let mut font_presets: Vec<Value> = ZBROWSER_FONT_PRESETS
        .iter()
        .map(|f| json!(f))
        .collect();
    for cf in &custom_studio.fonts {
        let fam = cf.family_name.trim();
        let stack = if cf.css_stack.trim().is_empty() {
            format!("\"{fam}\", system-ui, -apple-system, sans-serif")
        } else {
            cf.css_stack.clone()
        };
        let disp = if cf.display_stack.trim().is_empty() {
            stack.clone()
        } else {
            cf.display_stack.clone()
        };
        let mono = if cf.mono_stack.trim().is_empty() {
            "ui-monospace, \"JetBrains Mono\", monospace".to_string()
        } else {
            cf.mono_stack.clone()
        };
        font_presets.push(json!({
            "id": cf.id,
            "label": cf.label,
            "category": "custom",
            "brand": if cf.brand.trim().is_empty() { "Custom font" } else { cf.brand.as_str() },
            "note": if !cf.note.trim().is_empty() {
                cf.note.as_str()
            } else if cf.asset_uri.is_empty() {
                "Custom CSS font stack"
            } else {
                "Imported local font file"
            },
            "css_stack": stack,
            "display_stack": disp,
            "mono_stack": mono,
            "gtk_family": if cf.gtk_family.trim().is_empty() { fam } else { cf.gtk_family.as_str() },
            "letter_spacing": if cf.letter_spacing.trim().is_empty() { "0em" } else { cf.letter_spacing.as_str() },
            "custom": true,
        }));
    }

    let mut icon_packs: Vec<Value> = ZBROWSER_ICON_PACKS.iter().map(|p| json!(p)).collect();
    for cp in &custom_studio.icon_packs {
        icon_packs.push(json!({
            "id": cp.id,
            "label": cp.label,
            "category": "custom",
            "source": if cp.source.trim().is_empty() { "Custom SVG Pack" } else { cp.source.as_str() },
            "animated": cp.animated,
            "note": if !cp.note.trim().is_empty() {
                cp.note.clone()
            } else {
                format!("{} custom icons · stroke {}", cp.icons.len(), cp.stroke_width)
            },
            "custom": true,
        }));
    }

    let mut home_backdrops: Vec<Value> = ZBROWSER_HOME_BACKDROPS
        .iter()
        .map(|d| {
            json!({
                "id": d.id,
                "label": d.label,
                "category": d.category,
                "animated": d.animated,
                "hint": d.hint,
            })
        })
        .collect();
    let mut shell_bg_animated: Vec<Value> = ZBROWSER_SHELL_BG_ANIMATED
        .iter()
        .map(|a| json!(a))
        .collect();
    for bg in &custom_studio.backgrounds {
        if bg.target != "shell" {
            home_backdrops.push(json!({
                "id": bg.id,
                "label": bg.label,
                "category": "Custom",
                "animated": true,
                "hint": if bg.description.trim().is_empty() { "Custom / AI animated background" } else { bg.description.as_str() },
                "author": bg.author,
                "custom": true,
            }));
        }
        if bg.target != "home" && !bg.shell_layers.is_empty() {
            shell_bg_animated.push(json!({
                "id": bg.id,
                "label": bg.label,
                "hint": if bg.description.trim().is_empty() { "Custom / AI parametric shell animation" } else { bg.description.as_str() },
                "author": bg.author,
                "custom": true,
            }));
        }
    }

    let mut home_widgets: Vec<Value> = ZBROWSER_HOME_WIDGETS.iter().map(|w| json!(w)).collect();
    for w in &custom_studio.widgets {
        home_widgets.push(json!({
            "id": w.id,
            "label": w.label,
            "category": if w.category.trim().is_empty() { "Custom" } else { w.category.as_str() },
            "description": if w.description.trim().is_empty() { "AI / custom sandboxed widget" } else { w.description.as_str() },
            "author": w.author,
            "custom": true,
        }));
    }

    let home_shortcut_styles: Vec<Value> = ZBROWSER_HOME_SHORTCUT_STYLES
        .iter()
        .map(|d| json!({ "id": d.id, "label": d.label, "hint": d.hint }))
        .collect();
    let home_search_variants: Vec<Value> = ZBROWSER_HOME_SEARCH_VARIANTS
        .iter()
        .map(|d| json!({ "id": d.id, "label": d.label, "hint": d.hint }))
        .collect();
    let home_search_sizes: Vec<Value> = ZBROWSER_HOME_SEARCH_SIZES
        .iter()
        .map(|d| json!({ "id": d.id, "label": d.label, "hint": d.hint }))
        .collect();
    let home_search_radii: Vec<Value> = ZBROWSER_HOME_SEARCH_RADII
        .iter()
        .map(|d| json!({ "id": d.id, "label": d.label, "hint": d.hint }))
        .collect();
    let home_widget_columns: Vec<Value> = ZBROWSER_HOME_WIDGET_COLUMNS
        .iter()
        .map(|&n| {
            json!({
                "id": n.to_string(),
                "label": match n {
                    1 => "1 column".to_string(),
                    _ => format!("{n} columns"),
                }
            })
        })
        .collect();
    let home_alignments: Vec<Value> = ZBROWSER_HOME_ALIGNMENTS
        .iter()
        .map(|d| json!({ "id": d.id, "label": d.label, "hint": d.hint }))
        .collect();
    let home_columns: Vec<Value> = ZBROWSER_HOME_SHORTCUT_COLUMNS
        .iter()
        .map(|&n| json!({ "id": n.to_string(), "label": format!("{n} columns") }))
        .collect();

    let saved_session_count: usize = std::fs::read_to_string(data_dir.join(ZBROWSER_LAST_SESSION_FILENAME))
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
        .map(|v| v.len())
        .unwrap_or(0);

    let mut payload = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "app_name": ZBROWSER_APP_NAME,
        "config": config,
        "theme": theme,
        "search_engines": search_engines,
        "color_modes": ZBROWSER_COLOR_MODES,
        "shell_layouts": ZBROWSER_SHELL_LAYOUTS,
        "theme_presets": ZBROWSER_THEME_PRESETS,
        "font_presets": font_presets,
        "icon_packs": icon_packs,
        "icon_svgs": build_icon_packs_svg_payload_with_custom(&custom_studio.icon_packs),
        "chrome_styles": ZBROWSER_CHROME_STYLES,
        "custom_bangs": custom_bangs,
        "containers": ZBROWSER_CONTAINER_PRESETS,
        "workspaces": workspaces,
        "window_controls": ZBROWSER_WINDOW_CONTROL_STYLES,
        "adblock_levels": ZBROWSER_ADBLOCK_LEVELS,
        "adblock_list_sources": ZBROWSER_ADBLOCK_LIST_SOURCES,
        "shield_stats": computed_stats,
        "shield_blocked_count": shield_blocked_count,
        "custom_adblock_rules": custom_adblock_rules,
        "engines": ZBROWSER_ENGINE_DESCRIPTORS,
        "memory_saver_presets": ZBROWSER_MEMORY_SAVER_PRESETS,
        "bangs": bangs,
        "saved_logins": saved_logins,
        "agent_env_handles": agent_env_handles,
        "vault_health": {
            "aead_verified": vault_health.aead_verified,
            "permissions_hardened": vault_health.permissions_hardened,
            "symlink_safe": vault_health.symlink_safe,
            "key_protection_mode": if vault_health.master_password_enabled {
                "master_password"
            } else if vault_health.key_backend != "file_0600" && !vault_health.key_backend.is_empty() {
                "os_keyring"
            } else {
                "file_0600"
            },
            "key_backend": vault_health.key_backend,
            "master_password_enabled": vault_health.master_password_enabled,
            "vault_locked": vault_health.locked,
            "mlock_supported": vault_health.mlock_active,
            "metadata_encrypted": vault_health.metadata_encrypted,
            "os_keyring_available": keyring_available,
            "os_keyring_backend": keyring_name,
            "auto_lock_mins": vault_health.auto_lock_mins,
            "clipboard_autoclear_secs": ZBROWSER_CLIPBOARD_AUTOCLEAR_SECS,
        },
        "vault_audit": {
            "chain_valid": audit_chain_valid,
            "total": full_audit.len(),
            "entries": recent_audit,
        },
        "never_save_domains": never_save_domains,
        "security_posture": {
            "vault_aead_ok": vault_health.aead_verified,
            "vault_perms_ok": vault_health.permissions_hardened && vault_health.symlink_safe,
            "origin_bound_vault": true,
            "third_party_cookies_blocked": true,
            "tls_strict": true,
            "webrtc_blocked": true,
            "permission_gate": true,
            "ipc_peercred": true,
            "prompt_injection_shield": true,
            "idle_hibernation": true,
        },
        "paths": {
            "config_file": StandaloneBrowserSettings::default_config_path().display().to_string(),
            "data_dir": data_dir.display().to_string(),
            "profile_dir": profile_dir.display().to_string(),
            "ipc_socket": data_dir.join(ZBROWSER_IPC_SOCKET_NAME).display().to_string(),
        },
        "toast": toast.unwrap_or(""),
    });
    if let Some(obj) = payload.as_object_mut() {
        obj.insert(
            "search_bar_styles".into(),
            json!(ZBROWSER_SEARCH_BAR_STYLES.iter().map(|&(id, label)| json!({ "id": id, "label": label })).collect::<Vec<_>>()),
        );
        obj.insert(
            "search_bar_densities".into(),
            json!(ZBROWSER_SEARCH_BAR_DENSITIES.iter().map(|&(id, label)| json!({ "id": id, "label": label })).collect::<Vec<_>>()),
        );
        obj.insert(
            "tabs_styles".into(),
            json!(ZBROWSER_TABS_STYLES.iter().map(|&(id, label)| json!({ "id": id, "label": label })).collect::<Vec<_>>()),
        );
        obj.insert(
            "tabs_densities".into(),
            json!(ZBROWSER_TABS_DENSITIES.iter().map(|&(id, label)| json!({ "id": id, "label": label })).collect::<Vec<_>>()),
        );
        obj.insert(
            "glance_triggers".into(),
            json!(ZBROWSER_GLANCE_TRIGGERS.iter().map(|&(id, label)| json!({ "id": id, "label": label })).collect::<Vec<_>>()),
        );
        obj.insert("saved_session_count".into(), json!(saved_session_count));
        obj.insert(
            "local_cdn_stats".into(),
            json!(zenko_browser_core::load_local_cdn_stats(data_dir)),
        );
        obj.insert(
            "google_fonts_modes".into(),
            json!(
                zenko_browser_core::ZBROWSER_GOOGLE_FONTS_MODES
                    .iter()
                    .map(|&(id, label)| json!({ "id": id, "label": label }))
                    .collect::<Vec<_>>()
            ),
        );
        obj.insert(
            "local_cdn_core_count".into(),
            json!(zenko_browser_core::ZBROWSER_LOCAL_CDN_CORE_PREFETCH.len()),
        );
        obj.insert(
            "time_tracker".into(),
            json!({
                "today": time_tracker_today,
                "week": time_tracker_week,
                "month": time_tracker_month,
                "categories": zenko_browser_core::SiteCategory::ALL.iter().map(|c| json!({
                    "id": c.as_str(),
                    "label": c.label(),
                    "productive": c.is_productive(),
                })).collect::<Vec<_>>(),
            }),
        );
        obj.insert("home_backdrops".into(), json!(home_backdrops));
        obj.insert("home_shortcut_styles".into(), json!(home_shortcut_styles));
        obj.insert("home_search_variants".into(), json!(home_search_variants));
        obj.insert("home_search_sizes".into(), json!(home_search_sizes));
        obj.insert("home_search_radii".into(), json!(home_search_radii));
        obj.insert("home_widgets".into(), json!(home_widgets));
        obj.insert("home_widget_columns".into(), json!(home_widget_columns));
        obj.insert("home_alignments".into(), json!(home_alignments));
        obj.insert("home_columns".into(), json!(home_columns));
        obj.insert("shell_bg_modes".into(), json!(ZBROWSER_SHELL_BG_MODES));
        obj.insert("shell_bg_gradients".into(), json!(ZBROWSER_SHELL_BG_GRADIENTS));
        obj.insert("shell_bg_animated".into(), json!(shell_bg_animated));
        obj.insert("custom_fonts_css".into(), json!(custom_fonts_css));
    }
    payload
}

fn shared_theme_css(theme: &BrowserThemeColors) -> String {
    let bg = sanitize_css_token(&theme.bg, "#0a0a0b");
    let surface = sanitize_css_token(&theme.surface, "#141417");
    let border = sanitize_css_token(&theme.border, "#26262b");
    let text = sanitize_css_token(&theme.text, "#f5f5f6");
    let muted = sanitize_css_token(&theme.muted, "#a1a1aa");
    let accent = sanitize_css_token(&theme.accent, "#ea5829");
    let scheme = match theme.mode.trim().eq_ignore_ascii_case("light") {
        true => "light",
        false => "dark",
    };
    format!(
        ":root {{ color-scheme:{scheme}; --bg:{bg}; --surface:{surface}; --border:{border}; --text:{text}; --muted:{muted}; --accent:{accent}; }}"
    )
}

/// Renders the zero-network `zenko://bookmarks` Playlist/Category Bookmarks Manager HTML.
pub fn render_bookmarks_page_html(data_dir: &Path, theme: &BrowserThemeColors) -> String {
    let vars = shared_theme_css(theme);
    let init_json = safe_json_for_script(&build_bookmarks_state_payload(data_dir, None));
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>Bookmarks — {app_name}</title>
<style>
{vars}
* {{ box-sizing:border-box; margin:0; padding:0; }}
html, body {{ height:100%; background:var(--bg); color:var(--text); font:13.5px/1.5 -apple-system,BlinkMacSystemFont,"Inter","Segoe UI",system-ui,sans-serif; -webkit-font-smoothing:antialiased; }}
.layout {{ display:grid; grid-template-columns:240px 1fr; min-height:100vh; }}
.rail {{ background:var(--bg); border-right:1px solid var(--border); padding:18px 12px; display:flex; flex-direction:column; gap:14px; }}
.rail-head {{ display:flex; align-items:center; justify-content:space-between; padding:0 6px; }}
.rail-title {{ font-size:15px; font-weight:600; letter-spacing:-0.01em; }}
.rail-sub {{ font-size:11px; color:var(--muted); padding:0 6px; margin-top:4px; }}
.nav-group {{ display:flex; flex-direction:column; gap:2px; }}
.sec-lbl {{ font-size:11px; font-weight:600; color:var(--muted); padding:6px 8px 4px; display:flex; align-items:center; justify-content:space-between; }}
.cat-row {{ display:flex; align-items:center; gap:4px; border-radius:8px; padding:2px 4px; border-left:2px solid transparent; transition:background 120ms ease; }}
.cat-row:hover {{ background:var(--surface); }}
.cat-row.active {{ background:var(--surface); border-left-color:var(--accent); }}
.cat-btn {{ flex:1; min-width:0; display:flex; align-items:center; justify-content:space-between; gap:8px; background:transparent; border:0; color:var(--muted); padding:6px 6px; text-align:left; font-size:12.5px; cursor:pointer; border-radius:6px; }}
.cat-row.active .cat-btn, .cat-btn:hover {{ color:var(--text); }}
.cat-name {{ overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }}
.cat-count {{ font-size:10.5px; color:var(--muted); background:var(--bg); border:1px solid var(--border); border-radius:999px; padding:0 6px; font-variant-numeric:tabular-nums; flex-shrink:0; }}
.cat-acts {{ display:flex; gap:2px; opacity:0; transition:opacity 120ms ease; }}
.cat-row:hover .cat-acts, .cat-row.active .cat-acts {{ opacity:1; }}
.icon-btn {{ background:transparent; border:1px solid transparent; color:var(--muted); border-radius:6px; width:24px; height:24px; display:grid; place-items:center; cursor:pointer; font-size:11.5px; }}
.icon-btn:hover {{ background:var(--bg); border-color:var(--border); color:var(--text); }}
.icon-btn.danger:hover {{ border-color:var(--accent); color:var(--accent); }}
.new-cat {{ display:flex; gap:6px; padding:0 4px; }}
.new-cat input, .field input, .field select {{ width:100%; background:var(--surface); border:1px solid var(--border); color:var(--text); border-radius:8px; padding:7px 10px; font-size:12.5px; outline:none; }}
.new-cat input:focus, .field input:focus, .field select:focus {{ border-color:var(--accent); }}
.btn {{ background:var(--surface); border:1px solid var(--border); color:var(--text); border-radius:8px; padding:6px 12px; font-size:12.5px; font-weight:500; cursor:pointer; white-space:nowrap; transition:border-color 120ms ease, opacity 120ms ease; }}
.btn:hover {{ border-color:var(--accent); }}
.btn.primary {{ background:var(--accent); border-color:var(--accent); color:var(--bg); font-weight:600; }}
.btn.primary:hover {{ opacity:0.9; }}
.btn.sm {{ padding:4px 9px; font-size:11.5px; }}

.main {{ padding:24px 30px 44px; max-width:980px; width:100%; }}
.top {{ display:flex; flex-wrap:wrap; align-items:center; gap:10px; margin-bottom:18px; }}
.top-title {{ font-size:20px; font-weight:600; letter-spacing:-0.02em; margin-right:auto; display:flex; align-items:center; gap:10px; }}
.search-in {{ width:240px; background:var(--surface); border:1px solid var(--border); color:var(--text); border-radius:9px; padding:7px 11px; font-size:12.5px; outline:none; }}
.search-in:focus {{ border-color:var(--accent); }}
.editor {{ background:var(--surface); border:1px solid var(--border); border-radius:12px; padding:14px 16px; margin-bottom:18px; display:none; }}
.editor.open {{ display:block; }}
.editor-head {{ display:flex; align-items:center; justify-content:space-between; margin-bottom:12px; }}
.editor-head h3 {{ font-size:13.5px; font-weight:600; }}
.editor-grid {{ display:grid; grid-template-columns:1fr 1fr; gap:10px; }}
.field label {{ display:block; font-size:11px; color:var(--muted); margin-bottom:4px; }}
.editor-foot {{ display:flex; justify-content:flex-end; gap:8px; margin-top:12px; }}
.inline-confirm {{ background:var(--surface); border:1px solid var(--accent); border-radius:10px; padding:10px 14px; margin-bottom:14px; display:none; align-items:center; justify-content:space-between; gap:10px; font-size:12.5px; }}
.inline-confirm.open {{ display:flex; flex-wrap:wrap; }}
.bm-list {{ display:flex; flex-direction:column; gap:8px; }}
.bm-card {{ display:flex; align-items:center; gap:12px; background:var(--surface); border:1px solid var(--border); border-radius:11px; padding:10px 12px; transition:border-color 120ms ease; }}
.bm-card:hover {{ border-color:var(--accent); }}
.bm-mark {{ width:32px; height:32px; border-radius:8px; background:var(--bg); border:1px solid var(--border); color:var(--text); display:grid; place-items:center; font-weight:600; font-size:13px; flex-shrink:0; }}
.bm-body {{ flex:1; min-width:0; }}
.bm-link {{ color:var(--text); text-decoration:none; font-size:13.5px; font-weight:500; display:block; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }}
.bm-link:hover {{ color:var(--accent); }}
.bm-sub {{ display:flex; flex-wrap:wrap; align-items:center; gap:6px; margin-top:2px; font-size:11.5px; color:var(--muted); }}
.bm-url {{ overflow:hidden; text-overflow:ellipsis; white-space:nowrap; max-width:340px; }}
.pill {{ font-size:10.5px; padding:1px 7px; border-radius:999px; border:1px solid var(--border); background:var(--bg); color:var(--muted); }}
.pill.cat {{ color:var(--accent); border-color:color-mix(in srgb, var(--accent) 45%, var(--border)); }}
.bm-controls {{ display:flex; align-items:center; gap:4px; flex-shrink:0; }}
.move-sel {{ background:var(--bg); border:1px solid var(--border); color:var(--muted); border-radius:6px; padding:3px 6px; font-size:11px; max-width:120px; cursor:pointer; outline:none; }}
.move-sel:focus {{ border-color:var(--accent); color:var(--text); }}
.empty {{ background:var(--surface); border:1px solid var(--border); border-radius:11px; padding:28px 20px; text-align:center; color:var(--muted); font-size:13px; }}
.toast {{ position:fixed; right:20px; bottom:20px; background:var(--surface); border:1px solid var(--accent); color:var(--text); border-radius:9px; padding:8px 14px; font-size:12px; opacity:0; pointer-events:none; transform:translateY(6px); transition:opacity 160ms ease, transform 160ms ease; }}
.toast.show {{ opacity:1; transform:translateY(0); }}
@media (max-width: 720px) {{
  .layout {{ grid-template-columns:1fr; }}
  .rail {{ border-right:0; border-bottom:1px solid var(--border); }}
  .editor-grid {{ grid-template-columns:1fr; }}
}}
</style>
</head>
<body>
<div class="layout">
  <aside class="rail">
    <div>
      <div class="rail-head">
        <span class="rail-title">Bookmarks</span>
        <button class="btn sm" id="btnHome" type="button">Home</button>
      </div>
      <div class="rail-sub">Organize links into playlists &amp; categories</div>
    </div>

    <div class="nav-group" id="builtinCats"></div>

    <div class="sec-lbl"><span>Playlists &amp; Categories</span><span id="catTotal">0</span></div>
    <div class="nav-group" id="customCats"></div>

    <form class="new-cat" id="newCatForm">
      <input id="newCatInput" type="text" placeholder="New category..." autocomplete="off" />
      <button class="btn primary sm" type="submit">+</button>
    </form>
  </aside>

  <main class="main">
    <div class="top">
      <div class="top-title">
        <span id="activeHeading">All bookmarks</span>
        <button class="btn sm" id="btnOpenPlaylist" type="button" style="display:none">Open all in tabs</button>
      </div>
      <input class="search-in" id="filterInput" type="text" placeholder="Filter title, URL, or tag..." autocomplete="off" />
      <button class="btn primary" id="btnAddBm" type="button">+ Add bookmark</button>
    </div>

    <div class="inline-confirm" id="confirmBox">
      <span id="confirmMsg"></span>
      <div style="display:flex;gap:6px">
        <button class="btn sm" id="confirmKeep" type="button">Keep bookmarks</button>
        <button class="btn primary sm" id="confirmDeleteAll" type="button">Delete category + bookmarks</button>
        <button class="btn sm" id="confirmCancel" type="button">Cancel</button>
      </div>
    </div>

    <div class="inline-confirm" id="renameBox">
      <span id="renameMsg">Rename category</span>
      <div style="display:flex;gap:6px;flex:1;max-width:340px">
        <input id="renameInput" type="text" style="flex:1;background:var(--bg);border:1px solid var(--border);color:var(--text);border-radius:7px;padding:5px 8px;font-size:12px;outline:none" />
        <button class="btn primary sm" id="renameSave" type="button">Save</button>
        <button class="btn sm" id="renameCancel" type="button">Cancel</button>
      </div>
    </div>

    <form class="editor" id="bmEditor">
      <div class="editor-head">
        <h3 id="editorTitle">Add bookmark</h3>
        <button class="icon-btn" id="editorClose" type="button">×</button>
      </div>
      <input type="hidden" id="bmId" />
      <div class="editor-grid">
        <div class="field">
          <label for="bmTitle">Title</label>
          <input id="bmTitle" type="text" placeholder="e.g. Rust Documentation" />
        </div>
        <div class="field">
          <label for="bmUrl">URL</label>
          <input id="bmUrl" type="text" placeholder="https://doc.rust-lang.org/" required />
        </div>
        <div class="field">
          <label for="bmCat">Category / Playlist</label>
          <select id="bmCat"></select>
        </div>
        <div class="field">
          <label for="bmTags">Tags (comma separated)</label>
          <input id="bmTags" type="text" placeholder="docs, rust, reference" />
        </div>
      </div>
      <div class="editor-foot">
        <button class="btn" id="editorCancel" type="button">Cancel</button>
        <button class="btn primary" type="submit" id="editorSubmit">Save bookmark</button>
      </div>
    </form>

    <div class="bm-list" id="bmList"></div>
  </main>
</div>
<div class="toast" id="toast"></div>

<script>
let STATE = {init_json};
let activeCat = '__ALL__';
let pendingDeleteCat = null;
let pendingRenameCat = null;
let toastTimer = null;

function postInternal(payload) {{
  try {{
    if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.zenkoInternal) {{
      window.webkit.messageHandlers.zenkoInternal.postMessage(payload);
    }}
  }} catch (_) {{}}
}}

function showToast(msg) {{
  if (!msg) return;
  const el = document.getElementById('toast');
  el.textContent = msg;
  el.classList.add('show');
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove('show'), 2200);
}}

function monogram(title, url) {{
  const host = String(url || '').replace(/^https?:\/\//i, '').replace(/^www\./i, '');
  const src = host || String(title || 'B');
  const m = src.match(/[a-zA-Z0-9]/);
  return m ? m[0].toUpperCase() : '★';
}}

function hostLabel(url) {{
  return String(url || '').replace(/^https?:\/\//i, '').replace(/^www\./i, '').split(/[/?#]/)[0] || url;
}}

function esc(s) {{
  return String(s || '').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');
}}

function filteredBookmarks() {{
  const q = (document.getElementById('filterInput').value || '').trim().toLowerCase();
  return (STATE.bookmarks || []).filter((bm) => {{
    const folder = (bm.folder || '').trim();
    if (activeCat === '__UNCAT__' && folder !== '') return false;
    if (activeCat !== '__ALL__' && activeCat !== '__UNCAT__' && folder.toLowerCase() !== activeCat.toLowerCase()) return false;
    if (!q) return true;
    const hay = [bm.title, bm.url, folder, ...(bm.tags || [])].join(' ').toLowerCase();
    return hay.includes(q);
  }});
}}

function renderCategorySelect(selected) {{
  const sel = document.getElementById('bmCat');
  const cats = STATE.categories || [];
  let html = '<option value="">Uncategorized</option>';
  for (const c of cats) {{
    const isSel = selected && c.toLowerCase() === selected.toLowerCase() ? ' selected' : '';
    html += `<option value="${{esc(c)}}"${{isSel}}>${{esc(c)}}</option>`;
  }}
  sel.innerHTML = html;
}}

function renderRail() {{
  const bms = STATE.bookmarks || [];
  const cats = STATE.categories || [];
  const uncatCount = bms.filter((b) => !(b.folder || '').trim()).length;

  document.getElementById('builtinCats').innerHTML = [
    {{ id: '__ALL__', label: 'All bookmarks', count: bms.length }},
    {{ id: '__UNCAT__', label: 'Uncategorized', count: uncatCount }},
  ].map((item) => `
    <div class="cat-row ${{activeCat === item.id ? 'active' : ''}}">
      <button class="cat-btn" data-select-cat="${{esc(item.id)}}" type="button">
        <span class="cat-name">${{esc(item.label)}}</span>
        <span class="cat-count">${{item.count}}</span>
      </button>
    </div>
  `).join('');

  document.getElementById('catTotal').textContent = String(cats.length);
  document.getElementById('customCats').innerHTML = cats.map((c) => {{
    const cnt = bms.filter((b) => (b.folder || '').trim().toLowerCase() === c.toLowerCase()).length;
    const isAct = activeCat.toLowerCase() === c.toLowerCase();
    return `
      <div class="cat-row ${{isAct ? 'active' : ''}}">
        <button class="cat-btn" data-select-cat="${{esc(c)}}" type="button">
          <span class="cat-name">${{esc(c)}}</span>
          <span class="cat-count">${{cnt}}</span>
        </button>
        <div class="cat-acts">
          <button class="icon-btn" data-play-cat="${{esc(c)}}" title="Open all in tabs" type="button">▶</button>
          <button class="icon-btn" data-rename-cat="${{esc(c)}}" title="Rename category" type="button">✎</button>
          <button class="icon-btn danger" data-del-cat="${{esc(c)}}" title="Delete category" type="button">×</button>
        </div>
      </div>
    `;
  }}).join('') || '<div style="font-size:11.5px;color:var(--muted);padding:4px 8px">Create a category below to group bookmarks like playlists.</div>';
}}

function renderList() {{
  const items = filteredBookmarks();
  const cats = STATE.categories || [];
  const heading = activeCat === '__ALL__' ? 'All bookmarks' : activeCat === '__UNCAT__' ? 'Uncategorized' : activeCat;
  document.getElementById('activeHeading').textContent = heading;
  const playBtn = document.getElementById('btnOpenPlaylist');
  playBtn.style.display = (activeCat !== '__ALL__' && activeCat !== '__UNCAT__' && items.length > 0) ? 'inline-block' : 'none';

  const host = document.getElementById('bmList');
  if (!items.length) {{
    host.innerHTML = '<div class="empty">No bookmarks in this view yet. Click <strong>+ Add bookmark</strong> or press <strong>Ctrl+D</strong> on any page.</div>';
    return;
  }}

  host.innerHTML = items.map((bm) => {{
    const cat = (bm.folder || '').trim();
    const tagsHtml = (bm.tags || []).map((t) => `<span class="pill">#${{esc(t)}}</span>`).join('');
    const moveOpts = '<option value="">Uncategorized</option>' + cats.map((c) =>
      `<option value="${{esc(c)}}"${{c.toLowerCase() === cat.toLowerCase() ? ' selected' : ''}}>${{esc(c)}}</option>`
    ).join('');
    return `
      <div class="bm-card">
        <div class="bm-mark">${{esc(monogram(bm.title, bm.url))}}</div>
        <div class="bm-body">
          <a class="bm-link" href="${{esc(bm.url)}}">${{esc(bm.title || hostLabel(bm.url))}}</a>
          <div class="bm-sub">
            <span class="bm-url">${{esc(hostLabel(bm.url))}}</span>
            ${{cat ? `<span class="pill cat">${{esc(cat)}}</span>` : ''}}
            ${{tagsHtml}}
          </div>
        </div>
        <div class="bm-controls">
          <select class="move-sel" data-move-id="${{esc(bm.id)}}" title="Move to category">${{moveOpts}}</select>
          <button class="icon-btn" data-open-tab="${{esc(bm.url)}}" title="Open in new tab" type="button">↗</button>
          <button class="icon-btn" data-edit-id="${{esc(bm.id)}}" title="Edit bookmark" type="button">✎</button>
          <button class="icon-btn danger" data-del-id="${{esc(bm.id)}}" title="Delete bookmark" type="button">×</button>
        </div>
      </div>
    `;
  }}).join('');
}}

function renderAll() {{
  if (activeCat !== '__ALL__' && activeCat !== '__UNCAT__') {{
    const exists = (STATE.categories || []).some((c) => c.toLowerCase() === activeCat.toLowerCase());
    if (!exists) activeCat = '__ALL__';
  }}
  renderRail();
  renderList();
  renderCategorySelect(activeCat !== '__ALL__' && activeCat !== '__UNCAT__' ? activeCat : '');
}}

function openEditor(bm) {{
  const ed = document.getElementById('bmEditor');
  document.getElementById('bmId').value = bm ? bm.id : '';
  document.getElementById('bmTitle').value = bm ? (bm.title || '') : '';
  document.getElementById('bmUrl').value = bm ? (bm.url || '') : '';
  document.getElementById('bmTags').value = bm ? (bm.tags || []).join(', ') : '';
  const defaultCat = bm ? (bm.folder || '') : (activeCat !== '__ALL__' && activeCat !== '__UNCAT__' ? activeCat : '');
  renderCategorySelect(defaultCat);
  document.getElementById('editorTitle').textContent = bm ? 'Edit bookmark' : 'Add bookmark';
  document.getElementById('editorSubmit').textContent = bm ? 'Update bookmark' : 'Save bookmark';
  ed.classList.add('open');
  document.getElementById('bmTitle').focus();
}}

function closeEditor() {{
  document.getElementById('bmEditor').classList.remove('open');
}}

window.__zenkoSyncState = (next) => {{
  if (!next) return;
  STATE = next;
  renderAll();
  if (next.toast) showToast(next.toast);
}};

document.getElementById('btnHome').addEventListener('click', () => postInternal({{ op: 'open_internal', uri: 'zenko://home' }}));
document.getElementById('btnAddBm').addEventListener('click', () => openEditor(null));
document.getElementById('editorClose').addEventListener('click', closeEditor);
document.getElementById('editorCancel').addEventListener('click', closeEditor);
document.getElementById('filterInput').addEventListener('input', renderList);

document.getElementById('btnOpenPlaylist').addEventListener('click', () => {{
  if (activeCat !== '__ALL__' && activeCat !== '__UNCAT__') {{
    postInternal({{ op: 'open_category_tabs', category: activeCat }});
  }}
}});

document.getElementById('newCatForm').addEventListener('submit', (e) => {{
  e.preventDefault();
  const inp = document.getElementById('newCatInput');
  const name = (inp.value || '').trim();
  if (!name) return;
  inp.value = '';
  activeCat = name;
  postInternal({{ op: 'category_create', name }});
}});

document.getElementById('bmEditor').addEventListener('submit', (e) => {{
  e.preventDefault();
  const id = (document.getElementById('bmId').value || '').trim();
  const title = (document.getElementById('bmTitle').value || '').trim();
  const url = (document.getElementById('bmUrl').value || '').trim();
  const category = document.getElementById('bmCat').value || '';
  const tags = (document.getElementById('bmTags').value || '').split(',').map((t) => t.trim()).filter(Boolean);
  if (!url) return;
  closeEditor();
  if (id) {{
    postInternal({{ op: 'bookmark_update', id, title, url, category, tags }});
  }} else {{
    postInternal({{ op: 'bookmark_create', title, url, category, tags }});
  }}
}});

document.getElementById('confirmKeep').addEventListener('click', () => {{
  if (pendingDeleteCat) {{
    postInternal({{ op: 'category_delete', name: pendingDeleteCat, delete_bookmarks: false }});
  }}
  pendingDeleteCat = null;
  document.getElementById('confirmBox').classList.remove('open');
}});
document.getElementById('confirmDeleteAll').addEventListener('click', () => {{
  if (pendingDeleteCat) {{
    postInternal({{ op: 'category_delete', name: pendingDeleteCat, delete_bookmarks: true }});
  }}
  pendingDeleteCat = null;
  document.getElementById('confirmBox').classList.remove('open');
}});
document.getElementById('confirmCancel').addEventListener('click', () => {{
  pendingDeleteCat = null;
  document.getElementById('confirmBox').classList.remove('open');
}});

document.getElementById('renameSave').addEventListener('click', () => {{
  const newName = (document.getElementById('renameInput').value || '').trim();
  if (pendingRenameCat && newName) {{
    if (activeCat.toLowerCase() === pendingRenameCat.toLowerCase()) activeCat = newName;
    postInternal({{ op: 'category_rename', old_name: pendingRenameCat, new_name: newName }});
  }}
  pendingRenameCat = null;
  document.getElementById('renameBox').classList.remove('open');
}});
document.getElementById('renameCancel').addEventListener('click', () => {{
  pendingRenameCat = null;
  document.getElementById('renameBox').classList.remove('open');
}});

document.addEventListener('click', (e) => {{
  const selBtn = e.target.closest('[data-select-cat]');
  if (selBtn) {{ activeCat = selBtn.dataset.selectCat; renderAll(); return; }}

  const playBtn = e.target.closest('[data-play-cat]');
  if (playBtn) {{ postInternal({{ op: 'open_category_tabs', category: playBtn.dataset.playCat }}); return; }}

  const renBtn = e.target.closest('[data-rename-cat]');
  if (renBtn) {{
    pendingRenameCat = renBtn.dataset.renameCat;
    document.getElementById('renameMsg').textContent = 'Rename "' + pendingRenameCat + '"';
    const rinp = document.getElementById('renameInput');
    rinp.value = pendingRenameCat;
    document.getElementById('confirmBox').classList.remove('open');
    document.getElementById('renameBox').classList.add('open');
    rinp.focus();
    rinp.select();
    return;
  }}

  const delCatBtn = e.target.closest('[data-del-cat]');
  if (delCatBtn) {{
    pendingDeleteCat = delCatBtn.dataset.delCat;
    document.getElementById('confirmMsg').textContent = 'Delete category "' + pendingDeleteCat + '"?';
    document.getElementById('renameBox').classList.remove('open');
    document.getElementById('confirmBox').classList.add('open');
    return;
  }}

  const openTabBtn = e.target.closest('[data-open-tab]');
  if (openTabBtn) {{ postInternal({{ op: 'open_url', url: openTabBtn.dataset.openTab, new_tab: true }}); return; }}

  const editBtn = e.target.closest('[data-edit-id]');
  if (editBtn) {{
    const bm = (STATE.bookmarks || []).find((b) => b.id === editBtn.dataset.editId);
    if (bm) openEditor(bm);
    return;
  }}

  const delBtn = e.target.closest('[data-del-id]');
  if (delBtn) {{ postInternal({{ op: 'bookmark_delete', id: delBtn.dataset.delId }}); return; }}
}});

document.addEventListener('change', (e) => {{
  const moveSel = e.target.closest('[data-move-id]');
  if (moveSel) {{
    const bm = (STATE.bookmarks || []).find((b) => b.id === moveSel.dataset.moveId);
    if (bm) {{
      postInternal({{
        op: 'bookmark_update',
        id: bm.id,
        title: bm.title,
        url: bm.url,
        category: moveSel.value || '',
        tags: bm.tags || [],
      }});
    }}
  }}
}});

renderAll();
</script>
</body>
</html>"#,
        app_name = ZBROWSER_APP_NAME,
    )
}

/// Renders the zero-network extensible `zenko://settings` workbench HTML.
/// Built on the `true-black-flat` app-screen architecture (elevation by lightness step, zero
/// gradients/glows/shadows/boxed-row-icons/emojis, monochrome outline SVG icons, two-column
/// minimal settings sections, and strict Zenko 60/30/10 theme inheritance).
pub fn render_settings_page_html(
    data_dir: &Path,
    profile_dir: &Path,
    config: &BrowserConfig,
    theme: &BrowserThemeColors,
) -> String {
    let level = AdblockLevel::parse(&config.adblock_level);
    let stats = AdblockRuleSet::with_builtins(level)
        .compile_webkit_content_blocker_json(
            &config.adblock_allowlist,
            ZBROWSER_ADBLOCK_MAX_WEBKIT_RULES,
            0,
            0,
        )
        .stats;
    render_settings_page_html_with_shield(data_dir, profile_dir, config, theme, &stats, 0)
}

pub fn render_settings_page_html_with_shield(
    data_dir: &Path,
    profile_dir: &Path,
    config: &BrowserConfig,
    theme: &BrowserThemeColors,
    shield_stats: &AdblockStats,
    shield_blocked_count: u64,
) -> String {
    render_settings_page_html_with_vault(
        data_dir,
        profile_dir,
        config,
        theme,
        shield_stats,
        shield_blocked_count,
        None,
    )
}

pub fn render_settings_page_html_with_vault(
    data_dir: &Path,
    profile_dir: &Path,
    config: &BrowserConfig,
    theme: &BrowserThemeColors,
    shield_stats: &AdblockStats,
    shield_blocked_count: u64,
    vault_opt: Option<&BrowserVault>,
) -> String {
    let vars = shared_theme_css(theme);
    let custom_studio = load_custom_studio(data_dir);
    let custom_fonts_css = build_custom_fonts_face_css(&custom_studio.fonts);
    let font = resolve_font_spec(data_dir, &config.font_preset);
    let icon_anim = match custom_studio.find_icon_pack(&config.icon_pack) {
        Some(cp) => {
            if cp.animated {
                "true"
            } else {
                "false"
            }
        }
        None => match IconPackStyle::parse(&config.icon_pack).is_animated() {
            true => "true",
            false => "false",
        },
    };
    let init_json = safe_json_for_script(&build_settings_state_payload_with_vault(
        data_dir,
        profile_dir,
        config,
        theme,
        Some(shield_stats),
        shield_blocked_count,
        vault_opt,
        None,
    ));
    format!(
        r##"<!doctype html>
<html lang="en" data-icon-anim="{icon_anim}">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>Settings — {app_name}</title>
<style id="zenkoCustomFonts">{custom_fonts_css}</style>
<style>
{vars}
:root {{
  --font-ui: {font_ui};
  --font-display: {font_display};
  --font-mono: {font_mono}; /* taste-skill-ignore: monospace font token */
  --font-tracking: {font_tracking};
  --raised: color-mix(in srgb, var(--text) 6%, var(--surface));
  --rule: color-mix(in srgb, var(--border) 78%, transparent);
  --ctrl-border: color-mix(in srgb, var(--text) 16%, var(--surface));
  --r-panel: 16px;
  --r-ctrl: 8px;
}}
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
html, body {{
  min-height: 100%;
  background: var(--bg);
  color: var(--text);
  font-family: var(--font-ui);
  font-size: 14px;
  line-height: 1.5;
  letter-spacing: var(--font-tracking);
  -webkit-font-smoothing: antialiased;
}}
button, input, select {{
  font-family: inherit;
}}
{icon_motion_css}
{home_bg_host_css}

/* Open-plane two-column app shell: 236px left sidebar on page ground + fluid main settings canvas */
.shell {{
  display: grid;
  grid-template-columns: 236px minmax(0, 1fr);
  min-height: 100vh;
  width: 100%;
}}

/* Minimal left sidebar on identical --bg ground, separated by one 1px hairline */
.sidebar {{
  position: sticky;
  top: 0;
  height: 100vh;
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 22px 14px 18px;
  background: var(--bg);
  border-right: 1px solid var(--rule);
}}
.brand {{
  display: inline-flex;
  align-items: center;
  gap: 9px;
  padding: 2px 8px;
  flex-shrink: 0;
}}
.brand svg {{ width: 16px; height: 16px; display: block; flex-shrink: 0; }}
.brand-name {{
  font-size: 14px;
  font-weight: 600;
  color: var(--text);
  letter-spacing: -0.01em;
}}
.brand-ver {{
  font-size: 12px;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}}

.search-wrap {{
  display: flex;
  align-items: center;
  gap: 8px;
  height: 34px;
  width: 100%;
  padding: 0 10px;
  background: var(--surface);
  border: 1px solid var(--rule);
  border-radius: var(--r-ctrl);
  transition: border-color 120ms ease;
}}
.search-wrap:focus-within {{ border-color: var(--ctrl-border); }}
.search-wrap svg {{ width: 14px; height: 14px; color: var(--muted); flex-shrink: 0; }}
.search-wrap input {{
  flex: 1;
  min-width: 0;
  background: transparent;
  border: 0;
  outline: 0;
  color: var(--text);
  font-size: 13px;
  line-height: 1;
  caret-color: var(--accent);
}}
.search-wrap input::placeholder {{ color: var(--muted); }}
.search-clear {{
  display: none;
  appearance: none;
  background: transparent;
  border: 0;
  color: var(--muted);
  cursor: pointer;
  padding: 2px;
  line-height: 0;
}}
.search-clear.show {{ display: inline-flex; }}
.search-clear:hover {{ color: var(--text); }}

.nav {{
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}}
.nav-btn {{
  appearance: none;
  -webkit-appearance: none;
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  height: 36px;
  padding: 0 10px;
  background: transparent;
  border: 0;
  border-radius: var(--r-ctrl);
  color: var(--muted);
  font-size: 13.5px;
  font-weight: 500;
  line-height: 1;
  text-align: left;
  cursor: pointer;
  white-space: nowrap;
  transition: color 120ms ease, background 120ms ease;
}}
.nav-btn svg {{
  width: 15px;
  height: 15px;
  flex-shrink: 0;
  color: currentColor;
}}
.nav-btn:hover {{
  color: var(--text);
  background: color-mix(in srgb, var(--surface) 65%, transparent);
}}
.nav-btn.active {{
  color: var(--text);
  background: var(--surface);
  font-weight: 600;
}}

.main-col {{
  min-width: 0;
  padding: 36px clamp(28px, 2.8vw, 44px) 72px;
  width: 100%;
}}

/* Floating transient confirmation toast — hidden when idle so sidebar stays clean */
.save-toast {{
  position: fixed;
  right: 24px;
  bottom: 20px;
  z-index: 90;
  max-width: min(360px, calc(100vw - 48px));
  padding: 9px 14px;
  border-radius: var(--r-ctrl);
  background: var(--surface);
  border: 1px solid var(--ctrl-border);
  color: var(--text);
  font-size: 12.5px;
  line-height: 1.35;
  opacity: 0;
  transform: translateY(6px);
  pointer-events: none;
  transition: opacity 150ms ease, transform 150ms ease;
}}
.save-toast.show {{
  opacity: 1;
  transform: translateY(0);
}}

/* Page title row */
.page-head {{
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 16px;
  padding-bottom: 24px;
  margin-bottom: 28px;
  border-bottom: 1px solid var(--rule);
}}
.page-head h1 {{
  font-family: var(--font-display);
  font-size: 24px;
  font-weight: 600;
  letter-spacing: -0.02em;
  line-height: 1.25;
  color: var(--text);
}}
.page-sub {{
  margin-top: 4px;
  font-size: 14px;
  color: var(--muted);
}}

/* Section views */
.sec {{ display: none; }}
.sec.active,
body.searching .sec.has-matches {{ display: block; }}

/* Two-column settings band (§8.2): label column + flat lightness-step panel */
.band {{
  display: grid;
  grid-template-columns: minmax(210px, 270px) minmax(0, 1fr);
  column-gap: clamp(28px, 3vw, 48px);
  row-gap: 16px;
  align-items: start;
  padding: 28px 0;
  border-top: 1px solid var(--rule);
}}
.band:first-child {{
  padding-top: 0;
  border-top: 0;
}}
.band.hidden-search {{ display: none; }}
.band-meta {{
  padding-top: 8px;
}}
.band-title {{
  font-size: 15px;
  font-weight: 500;
  line-height: 1.35;
  color: var(--text);
}}
.band-desc {{
  margin-top: 5px;
  font-size: 13px;
  line-height: 1.5;
  color: var(--muted);
}}
.band-summary {{
  margin-top: 12px;
  font-size: 12px;
  line-height: 1.45;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}}

/* Flat elevated surface panel — elevation by lightness alone (true-black-flat) */
.panel {{
  background: var(--surface);
  border-radius: var(--r-panel);
  padding: 4px 20px;
}}
.row {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 20px;
  padding: 16px 0;
  border-bottom: 1px solid var(--rule);
}}
.row:last-child {{ border-bottom: 0; }}
.row.stack {{ display: block; }}
.row.hidden-search {{ display: none !important; }}
.row-copy {{ min-width: 0; flex: 1; }}
.row-label {{
  font-size: 14px;
  font-weight: 500;
  line-height: 1.35;
  color: var(--text);
}}
.row-hint {{
  margin-top: 3px;
  font-size: 13px;
  line-height: 1.45;
  color: var(--muted);
}}

/* Unified 34px control height & 8px radius across custom dropdowns, inputs, and buttons */
.dd {{
  position: relative;
  display: inline-block;
  flex-shrink: 0;
}}
.dd.open {{
  z-index: 60;
}}
.dd-trigger {{
  appearance: none;
  -webkit-appearance: none;
  height: 34px;
  min-width: 196px;
  max-width: 280px;
  padding: 0 11px 0 12px;
  display: inline-flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  background: var(--raised);
  border: 1px solid var(--ctrl-border);
  border-radius: var(--r-ctrl);
  color: var(--text);
  font-size: 13px;
  line-height: 1;
  cursor: pointer;
  outline: none;
  transition: border-color 120ms ease, background 120ms ease;
}}
.dd-trigger:hover,
.dd-trigger:focus-visible,
.dd.open .dd-trigger {{
  border-color: var(--text);
}}
.dd-label {{
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  text-align: left;
}}
.dd-chev {{
  width: 14px;
  height: 14px;
  color: var(--muted);
  flex-shrink: 0;
  transition: transform 140ms ease, color 140ms ease;
}}
.dd.open .dd-chev {{
  transform: rotate(180deg);
  color: var(--text);
}}
.dd-menu {{
  display: none;
  position: absolute;
  top: calc(100% + 6px);
  right: 0;
  min-width: 100%;
  max-width: 310px;
  max-height: 312px;
  overflow-y: auto;
  scrollbar-width: thin;
  scrollbar-color: var(--ctrl-border) transparent;
  padding: 4px;
  background: var(--surface);
  border: 1px solid var(--ctrl-border);
  border-radius: 10px;
  z-index: 60;
  box-shadow: 0 12px 28px rgba(0, 0, 0, 0.42); /* taste-skill-ignore: floating dropdown menu */
}}
.dd.open .dd-menu {{
  display: flex;
  flex-direction: column;
  gap: 2px;
}}
.dd.flip-up .dd-menu {{
  top: auto;
  bottom: calc(100% + 6px);
}}
.dd-opt {{
  appearance: none;
  -webkit-appearance: none;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  width: 100%;
  min-height: 32px;
  padding: 6px 10px;
  background: transparent;
  border: 0;
  border-radius: 6px;
  color: var(--muted);
  font-size: 13px;
  line-height: 1.3;
  text-align: left;
  cursor: pointer;
  white-space: nowrap;
  transition: background 100ms ease, color 100ms ease;
}}
.dd-opt-text {{
  overflow: hidden;
  text-overflow: ellipsis;
}}
.dd-opt:hover,
.dd-opt.focused {{
  background: var(--raised);
  color: var(--text);
}}
.dd-opt[aria-selected="true"] {{
  color: var(--text);
  font-weight: 500;
}}
.dd-opt svg {{
  width: 14px;
  height: 14px;
  color: var(--accent);
  flex-shrink: 0;
  opacity: 0;
}}
.dd-opt[aria-selected="true"] svg {{
  opacity: 1;
}}

.num-in, .hex-in {{
  appearance: none;
  -webkit-appearance: none;
  height: 34px;
  padding: 0 10px;
  background: var(--raised);
  border: 1px solid var(--ctrl-border);
  border-radius: var(--r-ctrl);
  color: var(--text);
  font-size: 13px;
  line-height: 1;
  outline: none;
  caret-color: var(--accent);
  transition: border-color 120ms ease;
}}
.num-in::-webkit-inner-spin-button,
.num-in::-webkit-outer-spin-button {{ -webkit-appearance: none; margin: 0; }}
.num-in:hover, .num-in:focus,
.hex-in:hover, .hex-in:focus {{ border-color: var(--text); }}
.num-in {{
  width: 84px;
  text-align: right;
  font-variant-numeric: tabular-nums;
}}
.hex-in {{
  width: 92px;
  font-family: var(--font-mono); /* taste-skill-ignore: hex color literal */
  text-transform: lowercase;
}}
.dim-pair {{
  display: inline-flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
}}
.dim-sep {{ font-size: 13px; color: var(--muted); }}

.color-ctrl {{
  display: inline-flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
}}
.swatch-btn {{
  position: relative;
  width: 34px;
  height: 34px;
  border-radius: var(--r-ctrl);
  border: 1px solid var(--ctrl-border);
  overflow: hidden;
  flex-shrink: 0;
}}
.swatch-btn input[type=color] {{
  position: absolute;
  inset: -6px;
  width: 48px;
  height: 48px;
  border: 0;
  padding: 0;
  background: transparent;
  cursor: pointer;
}}

/* Quiet tactile switch (38x22) */
.switch {{
  position: relative;
  width: 38px;
  height: 22px;
  flex-shrink: 0;
}}
.switch input {{ opacity: 0; width: 0; height: 0; }}
.slider {{
  position: absolute;
  inset: 0;
  background: var(--raised);
  border: 1px solid var(--ctrl-border);
  border-radius: 999px;
  cursor: pointer;
  transition: background 140ms ease, border-color 140ms ease;
}}
.slider::before {{
  content: "";
  position: absolute;
  width: 14px;
  height: 14px;
  left: 3px;
  top: 3px;
  border-radius: 999px;
  background: var(--muted);
  transition: transform 150ms ease, background 140ms ease;
}}
.switch input:checked + .slider {{
  background: var(--accent);
  border-color: var(--accent);
}}
.switch input:checked + .slider::before {{
  transform: translateX(16px);
  background: var(--bg);
}}
.switch input:focus-visible + .slider {{
  outline: 2px solid var(--text);
  outline-offset: 2px;
}}

/* Buttons: monochrome neutral secondary + inverted primary (zero accent chrome) */
.btn {{
  appearance: none;
  -webkit-appearance: none;
  display: inline-flex;
  align-items: center;
  gap: 7px;
  height: 34px;
  padding: 0 13px;
  background: var(--raised);
  border: 1px solid var(--ctrl-border);
  border-radius: var(--r-ctrl);
  color: var(--text);
  font-size: 13px;
  font-weight: 500;
  line-height: 1;
  cursor: pointer;
  white-space: nowrap;
  transition: border-color 120ms ease, background 120ms ease;
}}
.btn svg {{ width: 14px; height: 14px; color: var(--muted); flex-shrink: 0; }}
.btn:hover {{ border-color: var(--text); }}
.btn:hover svg {{ color: var(--text); }}
.btn.primary {{
  background: var(--text);
  border-color: var(--text);
  color: var(--bg);
}}
.btn.primary svg {{ color: var(--bg); }}
.btn.primary:hover {{ opacity: 0.9; }}
.btn.ghost {{
  background: transparent;
  border-color: transparent;
  color: var(--muted);
  padding: 0 9px;
}}
.btn.ghost:hover {{
  background: var(--surface);
  border-color: transparent;
  color: var(--text);
}}
.btn-row {{ display: flex; flex-wrap: wrap; gap: 8px; flex-shrink: 0; }}

/* Product signature element: live Zenko Browser chrome preview */
.preview-frame {{
  border-radius: 12px;
  padding: 8px;
  border: 1px solid var(--rule);
  margin-top: 12px;
}}
.pv-bar {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  margin-bottom: 8px;
}}
.pv-nav {{ display: inline-flex; gap: 6px; align-items: center; }}
.pv-glyph {{ font-size: 11px; opacity: 0.72; }}
.pv-url {{
  flex: 1;
  max-width: 240px;
  height: 22px;
  border-radius: 999px;
  padding: 0 10px;
  font-size: 11px;
  display: flex;
  align-items: center;
  justify-content: space-between;
}}
.pv-ctrls {{ display: inline-flex; align-items: center; gap: 5px; }}
.pv-ctrl-dot {{ width: 8px; height: 8px; border-radius: 999px; display: inline-block; }}
.pv-ctrl-pill {{ padding: 1px 6px; border-radius: 999px; font-size: 11px; line-height: 15px; }}
.pv-ctrl-min {{ font-size: 11px; padding: 0 3px; }}
.pv-body {{
  display: grid;
  grid-template-columns: 108px 1fr;
  gap: 8px;
  height: 82px;
}}
.pv-side {{
  border-radius: 8px;
  padding: 6px;
  display: flex;
  flex-direction: column;
  gap: 5px;
}}
.pv-tab {{
  height: 20px;
  border-radius: 6px;
  padding: 0 6px;
  font-size: 11px;
  display: flex;
  align-items: center;
}}
.pv-page {{
  border-radius: 10px;
  padding: 10px 12px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
}}
.pv-page-top {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12px;
  font-weight: 500;
}}
.pv-page-meta {{
  font-size: 11px;
}}
.pv-accent-bar {{
  width: 32px;
  height: 4px;
  border-radius: 999px;
}}

.bang-inline {{
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
}}
.status-inline {{
  display: inline-flex;
  align-items: center;
  gap: 7px;
  font-size: 13px;
  color: var(--text);
  white-space: nowrap;
}}
.status-dot {{
  width: 7px;
  height: 7px;
  border-radius: 999px;
  background: var(--accent);
  flex-shrink: 0;
}}

/* Campsite ThemeToggle (Light / Dark / System) — faithful 3-card radio group in strict 60/30/10 */
.cm-grid {{
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 12px;
  padding-top: 14px;
}}
.cm-card {{
  appearance: none;
  -webkit-appearance: none;
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: flex-end;
  padding: 14px 8px 0;
  border-radius: 10px;
  border: 1px solid var(--rule);
  background: var(--raised);
  cursor: pointer;
  overflow: hidden;
  transition: border-color 140ms ease, box-shadow 140ms ease, transform 140ms ease;
}}
.cm-card[data-mode="light"] {{
  background: #f5f5f5;
}}
.cm-card:hover {{
  border-color: color-mix(in srgb, var(--text) 28%, var(--rule));
}}
.cm-card[aria-checked="true"] {{
  border-color: var(--accent);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 34%, transparent);
}}
.cm-mock {{
  display: block;
  width: 100%;
  max-width: 177px;
  border-radius: 6px 6px 0 0;
  border: 1px solid color-mix(in srgb, var(--border) 80%, transparent);
  border-bottom: 0;
  overflow: hidden;
  line-height: 0;
  box-shadow: 0 10px 24px rgba(0, 0, 0, 0.22); /* taste-skill-ignore: miniature device card elevation */
}}
.cm-mock svg {{
  display: block;
  width: 100%;
  height: auto;
}}
.cm-pill-wrap {{
  position: absolute;
  inset-inline: 0;
  bottom: 10px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 5px;
  pointer-events: none;
}}
.cm-pill {{
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: 28px;
  padding: 0 12px;
  border-radius: 7px;
  background: var(--surface);
  border: 1px solid var(--ctrl-border);
  color: var(--text);
  font-size: 12.5px;
  font-weight: 600;
  line-height: 1;
  box-shadow: 0 2px 8px rgba(0, 0, 0, 0.26); /* taste-skill-ignore: floating label pill */
}}
.cm-bar {{
  width: 28px;
  height: 2.5px;
  border-radius: 999px;
  background: var(--accent);
  opacity: 0;
  transform: scaleX(0.4);
  transition: opacity 160ms ease, transform 200ms cubic-bezier(0.22, 1, 0.36, 1);
}}
.cm-card[aria-checked="true"] .cm-bar {{
  opacity: 1;
  transform: scaleX(1);
}}

/* Rare UI Unified ThemeSelector — 4:3 miniature UI cards (1 card per dual-mode family) */
.rare-grid {{
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 12px;
  padding-top: 14px;
}}
.rare-card {{
  appearance: none;
  -webkit-appearance: none;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 8px;
  background: var(--raised);
  border: 1px solid var(--rule);
  border-radius: 11px;
  color: var(--text);
  text-align: left;
  cursor: pointer;
  transition: border-color 140ms ease, box-shadow 140ms ease, transform 140ms ease;
}}
.rare-card:hover {{
  border-color: color-mix(in srgb, var(--text) 28%, var(--rule));
  transform: translateY(-1px);
}}
.rare-card[aria-checked="true"] {{
  border-color: var(--accent);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 36%, transparent);
}}
.rare-thumb {{
  aspect-ratio: 4 / 3;
  width: 100%;
  border-radius: 7px;
  padding: 7px;
  display: grid;
  grid-template-columns: 28% 1fr;
  gap: 6px;
  overflow: hidden;
}}
.rare-side {{
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 3px 2px;
}}
.rare-sline {{
  height: 5px;
  border-radius: 3px;
}}
.rare-canvas {{
  border-radius: 5px;
  padding: 7px 8px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
}}
.rare-head {{
  height: 6px;
  width: 58%;
  border-radius: 3px;
}}
.rare-lines {{
  display: flex;
  flex-direction: column;
  gap: 4px;
}}
.rare-line {{
  height: 4px;
  border-radius: 2px;
}}
.rare-cta {{
  height: 7px;
  width: 34%;
  border-radius: 999px;
}}
.rare-foot {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  padding: 0 2px;
}}
.rare-name {{
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.rare-meta {{
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}}
.rare-card[aria-checked="true"] .preset-mark {{ opacity: 1; }}
.sw-stack {{
  display: inline-flex;
  align-items: center;
  flex-shrink: 0;
}}
.sw-dot {{
  width: 11px;
  height: 11px;
  border-radius: 999px;
  border: 1px solid var(--rule);
  margin-left: -3px;
}}
.sw-dot:first-child {{ margin-left: 0; }}
.preset-mark {{
  width: 14px;
  height: 14px;
  color: var(--accent);
  opacity: 0;
  flex-shrink: 0;
}}

/* Navigation Shell Layout picker (Left Sidebar vs Top Bar) */
.shell-grid {{
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
  padding-top: 12px;
}}
.shell-card {{
  appearance: none;
  -webkit-appearance: none;
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px;
  background: var(--raised);
  border: 1px solid var(--rule);
  border-radius: 11px;
  color: var(--text);
  text-align: left;
  cursor: pointer;
  transition: border-color 140ms ease, box-shadow 140ms ease;
}}
.shell-card:hover {{
  border-color: color-mix(in srgb, var(--text) 28%, var(--rule));
}}
.shell-card[aria-checked="true"] {{
  border-color: var(--accent);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 34%, transparent);
}}
.shell-card[aria-checked="true"] .preset-mark {{ opacity: 1; }}
.shell-wire {{
  height: 68px;
  width: 100%;
  border-radius: 7px;
  background: var(--bg);
  border: 1px solid var(--border);
  padding: 6px;
  display: flex;
  gap: 6px;
}}
.shell-wire.top {{
  flex-direction: column;
  gap: 5px;
}}
.shell-rail {{
  width: 28%;
  border-radius: 4px;
  background: var(--surface);
  border: 1px solid var(--border);
  padding: 4px;
  display: flex;
  flex-direction: column;
  gap: 4px;
}}
.shell-topstrip {{
  height: 18px;
  border-radius: 4px;
  background: var(--surface);
  border: 1px solid var(--border);
  padding: 0 5px;
  display: flex;
  align-items: center;
  gap: 4px;
}}
.shell-page {{
  flex: 1;
  border-radius: 4px;
  background: var(--surface);
  border: 1px solid var(--border);
  opacity: 0.72;
}}
.shell-pill {{
  height: 6px;
  border-radius: 3px;
  background: var(--border);
}}
.shell-pill.acc {{
  background: var(--accent);
}}
.shell-head {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}}
.shell-title {{
  font-size: 13.5px;
  font-weight: 500;
  color: var(--text);
}}
.shell-sub {{
  font-size: 12px;
  color: var(--muted);
  line-height: 1.4;
}}

/* Browser shell background customization (modes, solid swatches, dual-mode gradients, animated presets) */
.sbg-modes {{
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  gap: 8px;
  padding-top: 12px;
}}
.sbg-mode-btn {{
  appearance: none;
  -webkit-appearance: none;
  height: 36px;
  padding: 0 10px;
  border-radius: 9px;
  border: 1px solid var(--rule);
  background: var(--raised);
  color: var(--muted);
  font-size: 12.5px;
  font-weight: 500;
  cursor: pointer;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  transition: border-color 120ms ease, color 120ms ease, background 120ms ease;
}}
.sbg-mode-btn:hover {{
  color: var(--text);
  border-color: var(--ctrl-border);
}}
.sbg-mode-btn[aria-checked="true"] {{
  color: var(--text);
  border-color: var(--accent);
  background: color-mix(in srgb, var(--accent) 12%, var(--raised));
  font-weight: 600;
}}
.sbg-swatches {{
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}}
.sbg-chip {{
  appearance: none;
  -webkit-appearance: none;
  width: 24px;
  height: 24px;
  border-radius: 7px;
  border: 1px solid var(--ctrl-border);
  cursor: pointer;
  transition: transform 110ms ease, border-color 110ms ease;
}}
.sbg-chip:hover {{ transform: scale(1.08); border-color: var(--text); }}
.sbg-chip.active {{ border-color: var(--accent); box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 36%, transparent); }}
.sbg-grad-grid {{
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 8px;
  padding-top: 12px;
}}
.sbg-grad-card {{
  appearance: none;
  -webkit-appearance: none;
  display: flex;
  flex-direction: column;
  gap: 7px;
  padding: 7px;
  border-radius: 10px;
  border: 1px solid var(--rule);
  background: var(--raised);
  color: var(--text);
  text-align: left;
  cursor: pointer;
  transition: border-color 120ms ease, transform 120ms ease;
}}
.sbg-grad-card:hover {{ border-color: var(--ctrl-border); transform: translateY(-1px); }}
.sbg-grad-card[aria-checked="true"] {{
  border-color: var(--accent);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 34%, transparent);
}}
.sbg-grad-card[aria-checked="true"] .preset-mark {{ opacity: 1; }}
.sbg-grad-swatch {{
  height: 36px;
  width: 100%;
  border-radius: 6px;
  border: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
}}
.sbg-grad-foot {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 4px;
}}
.sbg-grad-name {{
  font-size: 12px;
  font-weight: 500;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}}
.sbg-anim-grid {{
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
  padding-top: 12px;
}}
.sbg-anim-card {{
  appearance: none;
  -webkit-appearance: none;
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 10px 11px;
  border-radius: 10px;
  border: 1px solid var(--rule);
  background: var(--raised);
  color: var(--text);
  text-align: left;
  cursor: pointer;
  transition: border-color 120ms ease, background 120ms ease;
}}
.sbg-anim-card:hover {{ border-color: var(--ctrl-border); }}
.sbg-anim-card[aria-checked="true"] {{
  border-color: var(--accent);
  background: color-mix(in srgb, var(--accent) 10%, var(--raised));
}}
.sbg-anim-card[aria-checked="true"] .preset-mark {{ opacity: 1; }}
.sbg-anim-head {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}}
.sbg-anim-title {{
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text);
}}
.sbg-anim-hint {{
  font-size: 11.5px;
  color: var(--muted);
  line-height: 1.35;
}}

/* Categorized Home Backdrop Gallery (31 backdrops: Minimal + Wallpaper + 26 React-Bits) */
.bd-cats {{
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  padding-top: 12px;
}}
.bd-cat-btn {{
  appearance: none;
  -webkit-appearance: none;
  height: 28px;
  padding: 0 10px;
  border-radius: 999px;
  border: 1px solid var(--rule);
  background: var(--bg);
  color: var(--muted);
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
  transition: border-color 120ms ease, color 120ms ease, background 120ms ease;
}}
.bd-cat-btn:hover {{ color: var(--text); border-color: var(--ctrl-border); }}
.bd-cat-btn.active {{
  background: var(--raised);
  border-color: var(--accent);
  color: var(--text);
}}
.bd-grid {{
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(156px, 1fr));
  gap: 8px;
  padding-top: 12px;
  max-height: 310px;
  overflow-y: auto;
  scrollbar-width: thin;
  scrollbar-color: var(--ctrl-border) transparent;
}}
.bd-tile {{
  appearance: none;
  -webkit-appearance: none;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 9px 11px;
  border-radius: 9px;
  border: 1px solid var(--rule);
  background: var(--raised);
  color: var(--text);
  text-align: left;
  cursor: pointer;
  transition: border-color 120ms ease, background 120ms ease;
}}
.bd-tile:hover {{ border-color: var(--ctrl-border); }}
.bd-tile.active {{
  border-color: var(--accent);
  background: color-mix(in srgb, var(--accent) 10%, var(--raised));
}}
.bd-tile.active .preset-mark {{ opacity: 1; }}
.bd-tile-info {{ min-width: 0; }}
.bd-tile-name {{
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.bd-tile-cat {{
  margin-top: 2px;
  font-size: 11px;
  color: var(--muted);
  display: inline-flex;
  align-items: center;
  gap: 5px;
  white-space: nowrap;
}}
.bd-live-dot {{
  width: 5px;
  height: 5px;
  border-radius: 999px;
  background: var(--accent);
  display: inline-block;
  flex-shrink: 0;
}}

/* Home search variant cards & widget library */
.sb-var-grid {{
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(154px, 1fr));
  gap: 8px;
  padding-top: 12px;
}}
.sb-var-card {{
  appearance: none;
  -webkit-appearance: none;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 11px;
  border-radius: 10px;
  border: 1px solid var(--rule);
  background: var(--raised);
  color: var(--text);
  text-align: left;
  cursor: pointer;
  transition: border-color 120ms ease, background 120ms ease;
}}
.sb-var-card:hover {{ border-color: var(--ctrl-border); }}
.sb-var-card.active {{
  border-color: var(--accent);
  background: color-mix(in srgb, var(--accent) 10%, var(--raised));
}}
.sb-var-card.active .preset-mark {{ opacity: 1; }}
.sb-var-stage {{
  height: 30px;
  width: 100%;
  border-radius: 7px;
  background: var(--bg);
  border: 1px solid var(--rule);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 0 9px;
}}
.sb-var-head {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}}
.sb-var-name {{
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.wg-lib-grid {{
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
  gap: 8px;
  padding-top: 12px;
}}
.wg-lib-card {{
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
  padding: 10px 12px;
  border-radius: 10px;
  border: 1px solid var(--rule);
  background: var(--raised);
  transition: border-color 120ms ease, background 120ms ease;
}}
.wg-lib-card.active {{
  border-color: var(--accent);
  background: color-mix(in srgb, var(--accent) 9%, var(--raised));
}}
.wg-lib-name {{
  font-size: 13px;
  font-weight: 500;
  color: var(--text);
}}
.wg-lib-cat {{
  font-size: 11px;
  color: var(--muted);
  margin-top: 1px;
}}
.wg-lib-desc {{
  font-size: 11.5px;
  color: var(--muted);
  margin-top: 4px;
  line-height: 1.4;
}}
.wg-order-list {{
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding-top: 10px;
}}
.wg-order-item {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 7px 10px;
  border-radius: 9px;
  border: 1px solid var(--rule);
  background: var(--bg);
  font-size: 12.5px;
}}

/* Category filter row for Typography & Icon Packs */
.row-head {{
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 14px;
  flex-wrap: wrap;
}}
.seg-tabs {{
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 3px;
  background: var(--bg);
  border: 1px solid var(--rule);
  border-radius: 9px;
  flex-shrink: 0;
}}
.row.stack .seg-tabs {{
  margin-top: 10px;
  flex-wrap: wrap;
  max-width: 100%;
}}
.seg-btn {{
  appearance: none;
  -webkit-appearance: none;
  height: 26px;
  padding: 0 9px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--muted);
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
  white-space: nowrap;
  transition: background 120ms ease, color 120ms ease;
}}
.seg-btn:hover {{ color: var(--text); }}
.seg-btn.active {{
  background: var(--raised);
  color: var(--text);
}}

/* Typography specimen grid */
.font-grid {{
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
  padding-top: 14px;
}}
.font-card {{
  appearance: none;
  -webkit-appearance: none;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 13px;
  background: var(--raised);
  border: 1px solid var(--rule);
  border-radius: var(--r-ctrl);
  color: var(--text);
  text-align: left;
  cursor: pointer;
  transition: border-color 120ms ease;
}}
.font-card:hover {{ border-color: var(--ctrl-border); }}
.font-card.active {{ border-color: var(--text); }}
.font-card.card-span,
.icon-card.card-span {{ grid-column: 1 / -1; }}
.font-left {{
  display: flex;
  align-items: center;
  gap: 12px;
  min-width: 0;
}}
.font-aa {{
  font-size: 22px;
  font-weight: 500;
  line-height: 1;
  color: var(--text);
  min-width: 30px;
  text-align: center;
  flex-shrink: 0;
}}
.font-name {{
  font-size: 13.5px;
  font-weight: 500;
  color: var(--text);
  line-height: 1.3;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.font-brand {{
  margin-top: 2px;
  font-size: 12px;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.font-card.active .preset-mark,
.icon-card.active .preset-mark {{ opacity: 1; }}

/* Icon pack specimen grid */
.icon-grid {{
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
  padding-top: 14px;
}}
.icon-card {{
  appearance: none;
  -webkit-appearance: none;
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px 13px;
  background: var(--raised);
  border: 1px solid var(--rule);
  border-radius: var(--r-ctrl);
  color: var(--text);
  text-align: left;
  cursor: pointer;
  transition: border-color 120ms ease;
}}
.icon-card:hover {{ border-color: var(--ctrl-border); }}
.icon-card.active {{ border-color: var(--text); }}
.icon-top {{
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
  width: 100%;
}}
.icon-name {{
  font-size: 13.5px;
  font-weight: 500;
  color: var(--text);
  line-height: 1.3;
}}
.icon-meta {{
  margin-top: 2px;
  font-size: 12px;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.icon-strip {{
  display: flex;
  align-items: center;
  gap: 14px;
  color: var(--text);
  padding-top: 2px;
}}
.icon-strip svg {{
  width: 17px;
  height: 17px;
}}

/* Custom AI Studio import panels & per-item delete buttons */
.custom-bar {{
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-top: 10px;
}}
.custom-panel {{
  display: none;
  flex-direction: column;
  gap: 8px;
  margin-top: 10px;
  padding: 12px;
  border-radius: 10px;
  background: var(--bg);
  border: 1px solid var(--rule);
}}
.custom-panel.open {{ display: flex; }}
.custom-tag {{
  display: inline-flex;
  align-items: center;
  height: 18px;
  padding: 0 6px;
  border-radius: 999px;
  border: 1px solid var(--ctrl-border);
  background: var(--bg);
  color: var(--accent);
  font-size: 10px;
  font-weight: 600;
  letter-spacing: 0.02em;
  text-transform: uppercase;
  flex-shrink: 0;
}}
.custom-del {{
  appearance: none;
  -webkit-appearance: none;
  width: 22px;
  height: 22px;
  border-radius: 6px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--muted);
  font-size: 13px;
  line-height: 1;
  display: inline-grid;
  place-items: center;
  cursor: pointer;
  flex-shrink: 0;
}}
.custom-del:hover {{
  border-color: var(--accent);
  color: var(--accent);
  background: var(--bg);
}}

/* Zenko Shield text inputs & rule editor */
.text-in {{
  appearance: none;
  -webkit-appearance: none;
  width: 260px;
  max-width: 100%;
  height: 34px;
  padding: 0 11px;
  background: var(--raised);
  border: 1px solid var(--ctrl-border);
  border-radius: var(--r-ctrl);
  color: var(--text);
  font-size: 13px;
  line-height: 1;
  outline: none;
  caret-color: var(--accent);
  transition: border-color 120ms ease;
}}
.text-in:hover, .text-in:focus {{ border-color: var(--text); }}
.rules-box {{
  width: 100%;
  min-height: 96px;
  margin-top: 12px;
  padding: 10px 12px;
  background: var(--raised);
  border: 1px solid var(--ctrl-border);
  border-radius: var(--r-ctrl);
  color: var(--text);
  font-family: var(--font-mono); /* taste-skill-ignore: adblock filter syntax literal */
  font-size: 12px;
  line-height: 1.5;
  resize: vertical;
  outline: none;
  caret-color: var(--accent);
  transition: border-color 120ms ease;
}}
.rules-box:hover, .rules-box:focus {{ border-color: var(--text); }}
.rules-foot {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
  margin-top: 10px;
}}
.shield-metrics {{
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 10px;
  margin-top: 12px;
}}
.shield-stat {{
  padding: 10px 12px;
  background: var(--raised);
  border: 1px solid var(--rule);
  border-radius: var(--r-ctrl);
}}
.shield-num {{
  font-size: 18px;
  font-weight: 600;
  color: var(--text);
  font-variant-numeric: tabular-nums;
  line-height: 1.2;
}}
.shield-lbl {{
  margin-top: 2px;
  font-size: 12px;
  color: var(--muted);
}}

/* Vault logins list */
.login-list {{ margin-top: 12px; }}
.login-item {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 0;
  border-top: 1px solid var(--rule);
  font-size: 13.5px;
}}
.login-item:first-child {{ border-top: 0; padding-top: 4px; }}
.login-meta {{ display: flex; align-items: center; gap: 8px; min-width: 0; flex-wrap: wrap; }}
.login-meta svg {{ width: 14px; height: 14px; color: var(--muted); flex-shrink: 0; }}
.login-user {{ color: var(--muted); }}
.vault-badge {{
  display: inline-flex;
  align-items: center;
  padding: 2px 7px;
  border-radius: 999px;
  border: 1px solid var(--ctrl-border);
  background: var(--raised);
  font-family: var(--font-mono);
  font-size: 11px;
  color: var(--muted);
}}
.vault-badge.accent {{
  border-color: color-mix(in srgb, var(--accent) 55%, var(--ctrl-border));
  color: var(--accent);
}}
.vault-form-grid {{
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
  margin-top: 12px;
  width: 100%;
}}
.vault-form-grid .dd,
.vault-form-grid .dd-trigger,
.vault-form-grid .text-in {{ width: 100%; max-width: none; min-width: 0; box-sizing: border-box; }}
.vault-form-full {{ grid-column: 1 / -1; }}
.vault-inline-row {{
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-top: 10px;
  width: 100%;
}}
.audit-item {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 8px 0;
  border-top: 1px solid var(--rule);
  font-size: 12.5px;
}}
.audit-item:first-child {{ border-top: 0; padding-top: 4px; }}
.audit-main {{ display: flex; align-items: center; gap: 8px; min-width: 0; flex-wrap: wrap; }}
.audit-ts {{ font-family: var(--font-mono); font-size: 11px; color: var(--muted); flex-shrink: 0; }}
.empty-slot {{
  margin-top: 12px;
  padding: 12px 14px;
  border: 1px dashed var(--ctrl-border);
  border-radius: var(--r-ctrl);
  font-size: 13px;
  color: var(--muted);
}}

/* Shortcuts, bangs & runtime paths */
.kv-grid {{
  display: grid;
  grid-template-columns: 1fr 1fr;
  column-gap: 24px;
}}
.kv-row {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 11px 0;
  border-bottom: 1px solid var(--rule);
  font-size: 13px;
}}
.kv-row:nth-last-child(-n+2) {{ border-bottom: 0; }}
.kv-name {{ color: var(--text); }}
kbd {{
  font-family: var(--font-mono); /* taste-skill-ignore: keyboard shortcut literal */
  font-size: 12px;
  color: var(--text);
  background: var(--raised);
  border: 1px solid var(--rule);
  border-radius: 6px;
  padding: 2px 7px;
  white-space: nowrap;
}}
.path-row {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  padding: 13px 0;
  border-bottom: 1px solid var(--rule);
}}
.path-row:last-child {{ border-bottom: 0; }}
.path-val {{
  display: inline-flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  max-width: 68%;
}}
.mono {{
  font-family: var(--font-mono); /* taste-skill-ignore: filesystem path literal */
  font-size: 12px;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.copy-btn {{
  appearance: none;
  background: transparent;
  border: 0;
  color: var(--muted);
  cursor: pointer;
  padding: 4px;
  border-radius: 6px;
  line-height: 0;
  flex-shrink: 0;
}}
.copy-btn svg {{ width: 14px; height: 14px; }}
.copy-btn:hover {{ color: var(--text); background: var(--raised); }}

.search-empty {{
  display: none;
  padding: 36px 20px;
  border: 1px dashed var(--ctrl-border);
  border-radius: var(--r-panel);
  text-align: center;
  color: var(--muted);
  font-size: 14px;
}}
.search-empty.show {{ display: block; }}

@media (max-width: 920px) {{
  .shell {{ grid-template-columns: 1fr; }}
  .sidebar {{
    position: static;
    height: auto;
    border-right: 0;
    border-bottom: 1px solid var(--rule);
    padding: 14px 20px;
    gap: 12px;
  }}
  .nav {{ flex-direction: row; flex-wrap: wrap; gap: 4px; }}
  .nav-btn {{ width: auto; height: 34px; padding: 0 10px; }}
  .main-col {{ padding: 24px 20px 56px; }}
  .band {{ grid-template-columns: 1fr; row-gap: 12px; padding: 22px 0; }}
  .band-meta {{ padding-top: 0; }}
  .kv-grid {{ grid-template-columns: 1fr; }}
  .kv-row:nth-last-child(2) {{ border-bottom: 1px solid var(--rule); }}
}}
@media (max-width: 520px) {{
  .sidebar {{ padding: 14px 16px; }}
  .main-col {{ padding: 22px 16px 48px; }}
  .nav-btn {{ height: 34px; padding: 0 9px; font-size: 13px; }}
  .page-head {{ flex-direction: column; align-items: flex-start; padding-bottom: 18px; margin-bottom: 20px; }}
  .row:not(.row-toggle) {{ flex-direction: column; align-items: flex-start; gap: 10px; }}
  .dd, .dd-trigger {{ width: 100%; max-width: 100%; }}
  .dd-menu {{ left: 0; right: 0; max-width: 100%; }}
  .path-row {{ flex-direction: column; align-items: flex-start; gap: 6px; }}
  .path-val {{ max-width: 100%; }}
  .cm-grid,
  .rare-grid,
  .shell-grid,
  .sbg-modes,
  .sbg-grad-grid,
  .sbg-anim-grid,
  .bd-grid,
  .font-grid,
  .icon-grid {{ grid-template-columns: 1fr; }}
  .shield-metrics {{ grid-template-columns: repeat(2, minmax(0, 1fr)); }}
  .text-in {{ width: 100%; }}
  .pv-body {{ grid-template-columns: 1fr; height: auto; }}
  .pv-side {{ display: none; }}
}}
@media (prefers-reduced-motion: reduce) {{
  * {{ transition: none !important; }}
}}
</style>
</head>
<body>
<div class="shell">
  <aside class="sidebar">
    <div class="brand">
      <svg viewBox="0 0 16 16" fill="none" aria-hidden="true">
        <path d="M3 3.5H13L5.2 12.5H13" stroke="var(--accent)" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/>
      </svg>
      <span class="brand-name">{app_name}</span>
      <span class="brand-ver" id="verPill"></span>
    </div>

    <label class="search-wrap">
      <svg class="zi zi-anim-tilt" data-zi="search" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg>
      <input id="searchSettings" type="text" autocomplete="off" placeholder="Search settings" aria-label="Search settings" />
      <button class="search-clear" id="searchClear" type="button" aria-label="Clear search">
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M18 6L6 18M6 6l12 12"/></svg>
      </button>
    </label>

    <nav class="nav" id="secNav" aria-label="Settings areas"></nav>
  </aside>

  <div class="main-col">
    <div class="page-head">
      <div>
        <h1 id="pageTitle">General</h1>
        <p class="page-sub" id="pageSub">Search provider, session restore, viewport dimensions, and desktop registration.</p>
      </div>
    </div>

    <main>
    <div class="search-empty" id="searchEmpty">No settings match that filter.</div>

    <section class="sec active" id="sec-general">
      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Search and startup</h2>
          <p class="band-desc">Choose where address bar queries go and how new desktop windows open.</p>
          <p class="band-summary" id="sumGeneral"></p>
        </div>
        <div class="panel">
          <div class="row" data-search="default search engine duckduckgo brave startpage query">
            <div class="row-copy">
              <div class="row-label">Default search engine</div>
              <div class="row-hint" id="engNote">Used by the address bar and zenko://home</div>
            </div>
            <div class="dd" data-dd="cfgSearch">
              <input type="hidden" id="cfgSearch" value="" />
              <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Default search engine">
                <span class="dd-label"></span>
                <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
              </button>
              <div class="dd-menu" role="listbox" aria-label="Default search engine"></div>
            </div>
          </div>
          <div class="row row-toggle" data-search="restore previous session startup tabs reopen">
            <div class="row-copy">
              <div class="row-label">Restore previous session</div>
              <div class="row-hint">Always reopen your last HTTP(S) tabs &amp; workspaces on launch (skipped in --private windows).</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgRestore" aria-label="Restore previous session" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="crash recovery restore session unexpected exit checkpoint">
            <div class="row-copy">
              <div class="row-label">Auto-restore after crash</div>
              <div class="row-hint">Continuously checkpoints open tabs &amp; restores them automatically if Zenko crashes or closes unexpectedly.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgRestoreOnCrash" aria-label="Auto-restore after crash" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="pinned websites essentials persist startup sidebar grid">
            <div class="row-copy">
              <div class="row-label">Keep pinned websites ready</div>
              <div class="row-hint">Persist pinned websites in the sidebar icon grid across launches for instant 1-click access.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgAutoOpenPinned" aria-label="Keep pinned websites ready" /><span class="slider"></span></label>
          </div>
          <div class="row" data-search="session checkpoint restore saved tabs backup">
            <div class="row-copy">
              <div class="row-label">Session checkpoint</div>
              <div class="row-hint" id="sessionCheckpointHint">Saved checkpoint ready for crash recovery.</div>
            </div>
            <div class="btn-row">
              <button class="btn" id="btnSessionCheckpoint" type="button">Save checkpoint</button>
              <button class="btn primary" id="btnSessionRestoreNow" type="button">Restore saved session</button>
            </div>
          </div>
          <div class="row stack" data-search="glance link preview modal alt click shift click dialog zen">
            <div class="row-copy">
              <div class="row-label">Glance link preview trigger</div>
              <div class="row-hint">Open links in a centered floating modal preview (also available via right-click -&gt; Preview Link).</div>
            </div>
            <div class="seg-tabs" id="glanceTriggerGroup" role="radiogroup" aria-label="Glance trigger"></div>
          </div>
          <div class="row" data-search="default window viewport width height size pixels">
            <div class="row-copy">
              <div class="row-label">Default window viewport</div>
              <div class="row-hint">Initial window width and height in CSS pixels (320 to 3840).</div>
            </div>
            <div class="dim-pair">
              <input class="num-in" id="cfgWidth" type="number" min="320" max="3840" aria-label="Viewport width" />
              <span class="dim-sep">×</span>
              <input class="num-in" id="cfgHeight" type="number" min="320" max="3840" aria-label="Viewport height" />
            </div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Desktop integration</h2>
          <p class="band-desc">Hand off external links from your desktop environment directly to Zenko Browser.</p>
        </div>
        <div class="panel">
          <div class="row" data-search="system default browser xdg http https desktop">
            <div class="row-copy">
              <div class="row-label">System default browser</div>
              <div class="row-hint">Register Zenko Browser for http:// and https:// links via xdg-settings.</div>
            </div>
            <button class="btn primary" id="btnSetDefault" type="button">Set as default</button>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Workspace and commands</h2>
          <p class="band-desc">Shared local profile, owner-only agent socket, and fast !bang jumps from the address bar.</p>
        </div>
        <div class="panel">
          <div class="row" data-search="active profile config zenko toml path">
            <div class="row-copy">
              <div class="row-label">Configuration file</div>
              <div class="row-hint">Shared with Zenko Agent; browser settings save here automatically.</div>
            </div>
            <span class="path-val">
              <span class="mono" id="genConfigPath"></span>
              <button class="copy-btn" id="btnCopyConfig" type="button" aria-label="Copy config path">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>
              </button>
            </span>
          </div>
          <div class="row" data-search="address bar bangs quick search yt gh rs mdn">
            <div class="row-copy">
              <div class="row-label">Quick !bang shortcuts</div>
              <div class="row-hint">Type a !bang in the URL bar or zenko://home (104+ built-in + custom).</div>
            </div>
            <div class="bang-inline" id="genBangs"></div>
          </div>
          <div class="row stack" data-search="custom bangs add shortcut helium template url">
            <div class="row-copy">
              <div class="row-label">Custom !bangs</div>
              <div class="row-hint">Add your own zero-redirect !bang templates using {{query}} as placeholder.</div>
            </div>
            <div class="btn-row" style="width:100%;flex-wrap:wrap">
              <input class="text-in" id="cbTag" type="text" placeholder="!docs" style="width:86px" aria-label="Bang tag" />
              <input class="text-in" id="cbLabel" type="text" placeholder="Label" style="width:120px" aria-label="Bang label" />
              <input class="text-in" id="cbTpl" type="text" placeholder="https://example.com/search?q={{query}}" style="flex:1;min-width:180px" aria-label="Bang URL template" />
              <button class="btn primary" id="btnAddBang" type="button">Add !bang</button>
            </div>
            <div class="login-list" id="customBangsList"></div>
          </div>
          <div class="row" data-search="unix ipc socket zenko agent attach 0600">
            <div class="row-copy">
              <div class="row-label">Local IPC socket</div>
              <div class="row-hint">Owner-only 0600 UNIX socket for single-instance tabs and live Zenko Agent attach.</div>
            </div>
            <span class="status-inline"><span class="status-dot" aria-hidden="true"></span><span>0600 Ready</span></span>
          </div>
        </div>
      </div>
    </section>

    <section class="sec" id="sec-appearance">
      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Theme</h2>
          <p class="band-desc">Choose Light, Dark, or follow your operating system. Applies simultaneously to Zenko chrome and websites via prefers-color-scheme.</p>
          <p class="band-summary" id="sumColorMode"></p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="theme color mode light dark system appearance prefers-color-scheme website dark mode">
            <div class="row-copy">
              <div class="row-label">Interface &amp; website theme</div>
              <div class="row-hint" id="colorModeHint">Active palettes automatically adapt between curated Dark and Light variants.</div>
            </div>
            <div class="cm-grid" id="colorModeGrid" role="radiogroup" aria-label="Interface color mode"></div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Color palette</h2>
          <p class="band-desc">Each unified palette includes paired Dark and Light 60/30/10 tokens and updates chrome, scrollbars, and tabs immediately.</p>
          <p class="band-summary" id="sumAppearance"></p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="theme presets obsidian vermilion cobalt forest graphite atelier rose monochrome dark light palette selector">
            <div class="row-copy">
              <div class="row-label">Palette family</div>
              <div class="row-hint">One unified entry per palette — automatically renders in Light or Dark mode.</div>
            </div>
            <div class="rare-grid" id="presetGrid" role="radiogroup" aria-label="Color palette"></div>
          </div>
          <div class="row stack" data-search="live window preview chrome theme">
            <div class="row-copy">
              <div class="row-label">Live window preview</div>
              <div class="row-hint">Reflects your active mode, palette, navigation layout, and window controls.</div>
            </div>
            <div id="livePreview"></div>
          </div>
          <div class="row" data-search="custom accent color hex focus active scrollbar">
            <div class="row-copy">
              <div class="row-label">Accent color</div>
              <div class="row-hint">Single 10% accent token for active indicators, switches, and focus marks.</div>
            </div>
            <div class="color-ctrl">
              <span class="swatch-btn"><input type="color" id="cfgAccentColor" aria-label="Pick accent color" /></span>
              <input class="hex-in" id="cfgAccentHex" type="text" maxlength="7" aria-label="Accent hex color" />
            </div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Typography</h2>
          <p class="band-desc">Change the interface font across the top bar, left sidebar, start page, and settings.</p>
          <p class="band-summary" id="sumFont"></p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="font typography apple sf pro samsung one ui google sans microsoft segoe fluent vercel geist inter swiss grotesk sora poppins luxury instrument serif playfair fraunces openmono anomaly jetbrains ibm plex mono">
            <div class="row-head">
              <div class="row-copy">
                <div class="row-label">Interface font</div>
                <div class="row-hint">Flagship company, modern geometric, luxury editorial, and developer monospace pairings.</div>
              </div>
              <div class="seg-tabs" id="fontFilter" role="tablist" aria-label="Filter fonts">
                <button class="seg-btn active" data-font-cat="all" type="button">All</button>
                <button class="seg-btn" data-font-cat="company" type="button">Company</button>
                <button class="seg-btn" data-font-cat="modern" type="button">Modern</button>
                <button class="seg-btn" data-font-cat="luxury" type="button">Luxury</button>
                <button class="seg-btn" data-font-cat="mono" type="button">Mono</button>
                <button class="seg-btn" data-font-cat="custom" type="button">Custom</button>
              </div>
            </div>
            <div class="custom-bar">
              <input id="customFontFile" type="file" accept=".woff2,.woff,.ttf,.otf,font/woff2,font/woff,font/ttf,font/otf" style="display:none" />
              <button class="btn" id="btnImportFontFile" type="button">Import font file</button>
              <button class="btn" id="btnToggleCssFont" type="button">Add CSS font</button>
            </div>
            <div class="custom-panel" id="cssFontPanel">
              <div class="btn-row" style="width:100%">
                <input class="text-in" id="cfLabel" type="text" placeholder="Font label (e.g. Satoshi)" style="flex:1;min-width:140px" aria-label="Custom font label" />
                <input class="text-in" id="cfFamily" type="text" placeholder="CSS family or installed font name" style="flex:1.4;min-width:180px" aria-label="Custom font family" />
                <button class="btn primary" id="btnSaveCssFont" type="button">Add &amp; apply</button>
              </div>
            </div>
            <div class="font-grid" id="fontGrid"></div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Icon pack</h2>
          <p class="band-desc">Switch vector iconography across desktop chrome and internal pages. Animated packs respond smoothly on hover.</p>
          <p class="band-summary" id="sumIcons"></p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="icons icon pack lucide animated hugeicons animated rune icons duotone outline bigbull ui openmono apple sf symbols samsung one ui luxury hairline phosphor duotone">
            <div class="row-head">
              <div class="row-copy">
                <div class="row-label">Browser and page icons</div>
                <div class="row-hint">Includes Lucide Animated, Hugeicons Animated, Rune Icons, BigBull UI, OpenMono, Apple SF, Samsung One UI, and Luxury Hairline.</div>
              </div>
              <div class="seg-tabs" id="iconFilter" role="tablist" aria-label="Filter icon packs">
                <button class="seg-btn active" data-icon-cat="all" type="button">All</button>
                <button class="seg-btn" data-icon-cat="animated" type="button">Animated</button>
                <button class="seg-btn" data-icon-cat="modern" type="button">Modern</button>
                <button class="seg-btn" data-icon-cat="company" type="button">Company</button>
                <button class="seg-btn" data-icon-cat="minimal" type="button">Minimal</button>
                <button class="seg-btn" data-icon-cat="custom" type="button">Custom</button>
              </div>
            </div>
            <div class="custom-bar">
              <button class="btn" id="btnToggleImportIcons" type="button">Import icon pack (JSON)</button>
            </div>
            <div class="custom-panel" id="iconImportPanel">
              <textarea class="rules-box" id="ciJson" style="margin-top:0;min-height:84px" spellcheck="false" placeholder='{{"id":"cicon_my_pack","label":"My Vector Pack","stroke_width":1.6,"icons":{{"home":"<path d=\\"M3 10.5L12 3l9 7.5V20H3z\\"/>","search":"<circle cx=\\"11\\" cy=\\"11\\" r=\\"7\\"/><path d=\\"M20 20l-4-4\\"/>"}}}}' aria-label="Custom icon pack JSON"></textarea>
              <div class="rules-foot" style="margin-top:0">
                <span class="row-hint" style="margin-top:0">Sanitized 24×24 SVG primitives render natively in GTK chrome &amp; internal pages.</span>
                <button class="btn primary" id="btnSaveCustomIcons" type="button">Import &amp; apply</button>
              </div>
            </div>
            <div class="icon-grid" id="iconGrid"></div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Navigation &amp; window chrome</h2>
          <p class="band-desc">Switch between the collapsible Zen left sidebar or a classic horizontal top bar, and tune window controls.</p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="shell layout navigation left sidebar top bar tabs menu zen classic horizontal vertical">
            <div class="row-copy">
              <div class="row-label">Navigation shell layout</div>
              <div class="row-hint">Switches live with zero restart between the hover/collapsible left sidebar and classic top bar.</div>
            </div>
            <div class="shell-grid" id="shellLayoutGrid" role="radiogroup" aria-label="Navigation shell layout"></div>
          </div>
          <div class="row" data-search="top bar chrome density minimal compact stealth header">
            <div class="row-copy">
              <div class="row-label">Top bar density</div>
              <div class="row-hint">Minimal, compact slim, or stealth header height.</div>
            </div>
            <div class="dd" data-dd="cfgChrome">
              <input type="hidden" id="cfgChrome" value="" />
              <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Top bar density">
                <span class="dd-label"></span>
                <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
              </button>
              <div class="dd-menu" role="listbox" aria-label="Top bar density"></div>
            </div>
          </div>
          <div class="row" data-search="window control buttons dots pills minimal close maximize">
            <div class="row-copy">
              <div class="row-label">Window controls</div>
              <div class="row-hint">Minimal glyphs, monochrome dots, or surface pills.</div>
            </div>
            <div class="dd" data-dd="cfgControls">
              <input type="hidden" id="cfgControls" value="" />
              <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Window controls">
                <span class="dd-label"></span>
                <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
              </button>
              <div class="dd-menu" role="listbox" aria-label="Window controls"></div>
            </div>
          </div>
          <div class="row row-toggle" data-search="compact mode zen auto hide sidebar topbar focus frameless">
            <div class="row-copy">
              <div class="row-label">Compact mode</div>
              <div class="row-hint">Hide the left sidebar and top bar for maximum reading space (toggle anytime with Ctrl+Alt+C).</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgCompactMode" aria-label="Compact mode" /><span class="slider"></span></label>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Search bar &amp; tabs</h2>
          <p class="band-desc">Customize the desktop URL search bar shape, density, sidebar tab style, and pinned website grid layout.</p>
          <p class="band-summary" id="sumSearchTabs"></p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="search bar url style rounded pill flat floating address bar">
            <div class="row-copy">
              <div class="row-label">Search bar style</div>
              <div class="row-hint">Shape and elevation of the sidebar and top bar address pill.</div>
            </div>
            <div class="seg-tabs" id="sbStyleGroup" role="radiogroup" aria-label="Search bar style"></div>
          </div>
          <div class="row stack" data-search="search bar density height compact balanced roomy default tall">
            <div class="row-copy">
              <div class="row-label">Search bar height</div>
              <div class="row-hint">Compact (32px), Balanced (36px), or Roomy (40px).</div>
            </div>
            <div class="seg-tabs" id="sbDensityGroup" role="radiogroup" aria-label="Search bar density"></div>
          </div>
          <div class="row row-toggle" data-search="search bar shield badge privacy url">
            <div class="row-copy">
              <div class="row-label">Show Shield icon in search bar</div>
              <div class="row-hint">Quick-toggle Zenko Shield protection on the left side of the address bar.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgSbShield" aria-label="Show Shield icon in search bar" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="search bar full url protocol https">
            <div class="row-copy">
              <div class="row-label">Show full URL protocol</div>
              <div class="row-hint">Keep https:// visible in the address bar while browsing.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgSbProtocol" aria-label="Show full URL protocol" /><span class="slider"></span></label>
          </div>
          <div class="row stack" data-search="tabs style pill minimal card compact sidebar tabs">
            <div class="row-copy">
              <div class="row-label">Sidebar tab style</div>
              <div class="row-hint">Visual treatment for tabs inside the left sidebar.</div>
            </div>
            <div class="seg-tabs" id="tabsStyleGroup" role="radiogroup" aria-label="Sidebar tab style"></div>
          </div>
          <div class="row stack" data-search="tabs density compact comfortable spacious row height">
            <div class="row-copy">
              <div class="row-label">Tab row density</div>
              <div class="row-hint">Compact (26px), Comfortable (32px), or Spacious (38px).</div>
            </div>
            <div class="seg-tabs" id="tabsDensityGroup" role="radiogroup" aria-label="Tab density"></div>
          </div>
          <div class="row stack" data-search="pinned websites grid columns essentials icons sidebar">
            <div class="row-copy">
              <div class="row-label">Pinned websites grid columns</div>
              <div class="row-hint">Responsive icon-only pinned websites layout above Tabs (Auto adapts 1–4 columns).</div>
            </div>
            <div class="seg-tabs" id="pinnedColsGroup" role="radiogroup" aria-label="Pinned grid columns"></div>
          </div>
          <div class="row row-toggle" data-search="tabs close button hover minimal">
            <div class="row-copy">
              <div class="row-label">Reveal tab close button on hover</div>
              <div class="row-hint">Keep tabs clean until hovered, matching the three-dots menu reveal.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgTabsCloseHover" aria-label="Reveal tab close button on hover" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="tabs audio mute indicator badge">
            <div class="row-copy">
              <div class="row-label">Show tab audio &amp; mute badge</div>
              <div class="row-hint">Display inline mute/playing indicator on tabs producing audio.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgTabsAudio" aria-label="Show tab audio badge" /><span class="slider"></span></label>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Browser shell background</h2>
          <p class="band-desc">Customize the left sidebar, top bar, and window chrome with a solid color, dual-mode gradient, wallpaper image, or native live animation.</p>
          <p class="band-summary" id="sumShellBg"></p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="browser shell background chrome sidebar topbar color gradient image wallpaper animated aurora ember starfield wave prism scan">
            <input type="hidden" id="cfgShellBgMode" value="theme" />
            <div class="row-copy">
              <div class="row-label">Shell surface style</div>
              <div class="row-hint">Applies live to the navigation sidebar, top bar, and window chrome without restarting.</div>
            </div>
            <div class="sbg-modes" id="shellBgModeGrid" role="radiogroup" aria-label="Browser shell background mode"></div>
          </div>
          <div class="row" id="shellBgColorRow" data-search="shell background solid custom color hex swatch sidebar tint">
            <div class="row-copy">
              <div class="row-label">Custom shell color</div>
              <div class="row-hint">Pick any solid tone or choose a quick curated shell swatch.</div>
            </div>
            <div class="color-ctrl" style="flex-wrap:wrap;justify-content:flex-end">
              <div class="sbg-swatches" id="shellBgSwatches"></div>
              <span class="swatch-btn"><input type="color" id="cfgShellBgColor" aria-label="Pick shell background color" /></span>
              <input class="hex-in" id="cfgShellBgColorHex" type="text" maxlength="7" aria-label="Shell background hex color" />
            </div>
          </div>
          <div class="row stack" id="shellBgGradRow" data-search="shell background gradient preset obsidian ocean forest dusk amber aurora slate velvet">
            <input type="hidden" id="cfgShellBgGrad" value="obsidian_glow" />
            <div class="row-copy">
              <div class="row-label">Gradient preset</div>
              <div class="row-hint">Each gradient pairs Dark and Light stops so switching theme mode stays legible.</div>
            </div>
            <div class="sbg-grad-grid" id="shellBgGradGrid" role="radiogroup" aria-label="Shell background gradient"></div>
          </div>
          <div class="row stack" id="shellBgImageRow" data-search="shell background image wallpaper upload url png jpg webp">
            <div class="row-copy">
              <div class="row-label">Shell background image</div>
              <div class="row-hint">Upload a local PNG/JPG/WebP/GIF/AVIF (up to 16 MB), or paste an HTTPS URL or local file path.</div>
            </div>
            <div class="btn-row" style="width:100%">
              <input class="text-in" id="cfgShellBgImageUrl" type="text" placeholder="https://..., /path/to/image.png, or Upload image" style="flex:1;min-width:180px" aria-label="Shell background image URL" />
              <input id="shellBgImageFile" type="file" accept="image/png,image/jpeg,image/webp,image/gif,image/avif,image/svg+xml" style="display:none" />
              <button class="btn primary" id="btnShellBgApplyUrl" type="button">Apply</button>
              <button class="btn" id="btnShellBgUpload" type="button">Upload image</button>
              <button class="btn" id="btnShellBgClear" type="button">Clear</button>
            </div>
          </div>
          <div class="row stack" id="shellBgAnimRow" data-search="shell background animated live aurora drift ember pulse starfield wave mesh prism sweep architect scan custom ai">
            <input type="hidden" id="cfgShellBgAnim" value="aurora_drift" />
            <div class="row-head">
              <div class="row-copy">
                <div class="row-label">Animated shell preset</div>
                <div class="row-hint">Rendered natively in low-CPU Cairo on Linux and Canvas2D on macOS/Windows, harmonized with your active palette.</div>
              </div>
              <button class="btn" id="btnToggleShellAnimImport" type="button">Import animation (JSON)</button>
            </div>
            <div class="custom-panel" id="shellAnimImportPanel">
              <textarea class="rules-box" id="cbgShellJson" style="margin-top:0;min-height:84px" spellcheck="false" placeholder='{{"id":"cbg_shell_pulse","label":"My Shell Aurora","target":"both","shell_layers":[{{"kind":"orb","cx":0.3,"cy":0.25,"radius":0.45,"color":"accent","alpha":0.22,"speed":0.4}}]}}' aria-label="Custom shell animation JSON"></textarea>
              <div class="rules-foot" style="margin-top:0">
                <span class="row-hint" style="margin-top:0">Parametric orb/wave/grid/beam/particles layers render natively in GTK3 Cairo &amp; macOS/Windows.</span>
                <button class="btn primary" id="btnSaveShellAnim" type="button">Import &amp; apply</button>
              </div>
            </div>
            <div class="sbg-anim-grid" id="shellBgAnimGrid" role="radiogroup" aria-label="Shell animated background"></div>
          </div>
          <div class="row" id="shellBgDimRow" data-search="shell background scrim dim readability overlay contrast opacity">
            <div class="row-copy">
              <div class="row-label">Shell readability scrim</div>
              <div class="row-hint">Blends your theme ground over images or softens animated intensity so tabs stay crisp.</div>
            </div>
            <div class="btn-row" style="align-items:center;gap:10px">
              <input id="cfgShellBgDim" type="range" min="0" max="90" step="5" value="45" style="width:130px;accent-color:var(--accent)" aria-label="Shell background scrim dim" />
              <span class="mono" id="shellBgDimVal" style="width:36px;text-align:right">45%</span>
            </div>
          </div>
        </div>
      </div>
    </section>

    <section class="sec" id="sec-home">
      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Start page preview</h2>
          <p class="band-desc">Changes apply live to every open zenko://home tab and persist to zenko.toml.</p>
          <p class="band-summary" id="sumHome"></p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="homescreen start page new tab preview layout">
            <div class="row-head">
              <div class="row-copy">
                <div class="row-label">Live homescreen preview</div>
                <div class="row-hint">Reflects clock, greeting, search bar, shortcut density, alignment, and backdrop.</div>
              </div>
              <button class="btn" id="btnHomeReset" type="button">Reset defaults</button>
            </div>
            <div id="homeLivePreview"></div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Clock &amp; greeting</h2>
          <p class="band-desc">Keep the top hero ultra-minimal or add a personal header line.</p>
        </div>
        <div class="panel">
          <div class="row row-toggle" data-search="homescreen show clock time new tab">
            <div class="row-copy">
              <div class="row-label">Show clock</div>
              <div class="row-hint">Display the live time above the search bar.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgHomeClock" aria-label="Show clock" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="homescreen 24 hour 12 hour am pm clock format">
            <div class="row-copy">
              <div class="row-label">24-hour time</div>
              <div class="row-hint">Off switches to 12-hour AM/PM format.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgHomeClock24" aria-label="24-hour time" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="homescreen show date weekday calendar">
            <div class="row-copy">
              <div class="row-label">Show date line</div>
              <div class="row-hint">Display weekday and calendar date below the clock.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgHomeDate" aria-label="Show date line" /><span class="slider"></span></label>
          </div>
          <div class="row" data-search="homescreen custom greeting title welcome text">
            <div class="row-copy">
              <div class="row-label">Custom greeting</div>
              <div class="row-hint">Optional short headline (leave blank for pure clock minimalism).</div>
            </div>
            <input class="text-in" id="cfgHomeGreeting" type="text" maxlength="80" placeholder="Leave blank or enter greeting..." style="width:240px" aria-label="Custom greeting" />
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Search box</h2>
          <p class="band-desc">Pick a search box variant, size, corner shape, engine switcher, and custom prompt for zenko://home.</p>
        </div>
        <div class="panel">
          <div class="row row-toggle" data-search="homescreen show search bar pill bang">
            <div class="row-copy">
              <div class="row-label">Show search bar</div>
              <div class="row-hint">Centered search &amp; !bang box (address bar Ctrl+L always stays available).</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgHomeSearch" aria-label="Show search bar" /><span class="slider"></span></label>
          </div>
          <div class="row stack" data-search="homescreen search box variant style pill glass spotlight command underline minimal accent frame terminal mono seek expandable circle">
            <input type="hidden" id="cfgHomeSearchVariant" value="pill" />
            <div class="row-copy">
              <div class="row-label">Search box variant</div>
              <div class="row-hint">8 distinct styles inheriting your active 60/30/10 theme tokens.</div>
            </div>
            <div class="sb-var-grid" id="sbVariantGrid" role="radiogroup" aria-label="Search box variant"></div>
          </div>
          <div class="row" data-search="homescreen search box size compact balanced wide width height">
            <div class="row-copy">
              <div class="row-label">Search box size</div>
              <div class="row-hint">Controls maximum width and input height on zenko://home.</div>
            </div>
            <div class="dd" data-dd="cfgHomeSearchSize">
              <input type="hidden" id="cfgHomeSearchSize" value="md" />
              <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Search box size">
                <span class="dd-label"></span>
                <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
              </button>
              <div class="dd-menu" role="listbox" aria-label="Search box size"></div>
            </div>
          </div>
          <div class="row" data-search="homescreen search box corner radius sharp rounded soft pill shape">
            <div class="row-copy">
              <div class="row-label">Corner shape</div>
              <div class="row-hint">Architectural sharp, soft squircle, or full stadium pill radius.</div>
            </div>
            <div class="dd" data-dd="cfgHomeSearchRadius">
              <input type="hidden" id="cfgHomeSearchRadius" value="full" />
              <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Search box corner shape">
                <span class="dd-label"></span>
                <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
              </button>
              <div class="dd-menu" role="listbox" aria-label="Search box corner shape"></div>
            </div>
          </div>
          <div class="row" data-search="homescreen search box custom placeholder prompt text">
            <div class="row-copy">
              <div class="row-label">Custom placeholder</div>
              <div class="row-hint">Optional prompt text (leave blank to show active search engine).</div>
            </div>
            <input class="text-in" id="cfgHomeSearchPlaceholder" type="text" maxlength="64" placeholder="Search or enter address..." style="width:240px" aria-label="Custom search placeholder" />
          </div>
          <div class="row row-toggle" data-search="homescreen search engine switcher badge pill selector">
            <div class="row-copy">
              <div class="row-label">Show engine switcher pill</div>
              <div class="row-hint">Switch search providers right inside the home search box.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgHomeSearchEngBadge" aria-label="Show engine switcher pill" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="homescreen search submit button arrow icon">
            <div class="row-copy">
              <div class="row-label">Show submit arrow button</div>
              <div class="row-hint">Hide for a cleaner Enter-only input bar.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgHomeSearchSubmit" aria-label="Show submit arrow button" /><span class="slider"></span></label>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Pinned shortcuts</h2>
          <p class="band-desc">Choose tile cards, compact pills, or card-free floating icons on zenko://home.</p>
        </div>
        <div class="panel">
          <div class="row row-toggle" data-search="homescreen show pinned shortcuts grid tiles">
            <div class="row-copy">
              <div class="row-label">Show pinned shortcuts</div>
              <div class="row-hint">Display your quick-launch pinned sites beneath search.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgHomeShortcuts" aria-label="Show pinned shortcuts" /><span class="slider"></span></label>
          </div>
          <div class="row" data-search="homescreen shortcut columns grid count 4 5 6 8">
            <div class="row-copy">
              <div class="row-label">Shortcut columns</div>
              <div class="row-hint">Maximum pinned shortcut tiles per row.</div>
            </div>
            <div class="dd" data-dd="cfgHomeColumns">
              <input type="hidden" id="cfgHomeColumns" value="6" />
              <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Shortcut columns">
                <span class="dd-label"></span>
                <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
              </button>
              <div class="dd-menu" role="listbox" aria-label="Shortcut columns"></div>
            </div>
          </div>
          <div class="row" data-search="homescreen shortcut style tiles compact pills icon only no card frameless minimal">
            <div class="row-copy">
              <div class="row-label">Shortcut style</div>
              <div class="row-hint">Pick Icon Only (No Card) or Frameless (No Card) to remove the card box completely.</div>
            </div>
            <div class="dd" data-dd="cfgHomeStyle">
              <input type="hidden" id="cfgHomeStyle" value="tiles" />
              <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Shortcut style">
                <span class="dd-label"></span>
                <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
              </button>
              <div class="dd-menu" role="listbox" aria-label="Shortcut style"></div>
            </div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Visual animated widgets</h2>
          <p class="band-desc">Add animated live dashboard components to zenko://home — Weather Sky, Stocks, Crypto, Air Quality, FX Currency, Solar Orbit, Chronograph, and Calendar Rings.</p>
        </div>
        <div class="panel">
          <div class="row" data-search="homescreen widgets columns grid layout 1 2 3">
            <div class="row-copy">
              <div class="row-label">Widget grid columns</div>
              <div class="row-hint">Number of widget cards per row beneath your shortcuts.</div>
            </div>
            <div class="dd" data-dd="cfgHomeWidgetCols">
              <input type="hidden" id="cfgHomeWidgetCols" value="2" />
              <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Widget grid columns">
                <span class="dd-label"></span>
                <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
              </button>
              <div class="dd-menu" role="listbox" aria-label="Widget grid columns"></div>
            </div>
          </div>
          <div class="row stack" data-search="homescreen active widgets order reorder remove">
            <div class="row-copy">
              <div class="row-label">Active widgets</div>
              <div class="row-hint">Reorder or remove widgets currently shown on zenko://home.</div>
            </div>
            <div id="homeActiveWidgets"></div>
          </div>
          <div class="row stack" data-search="homescreen widgets library weather sky stocks sparklines crypto bitcoin air quality aqi uv currency fx solar moon orbit analog clock chronograph calendar rings custom ai">
            <div class="row-head">
              <div class="row-copy">
                <div class="row-label">Visual widget library &amp; AI custom widgets</div>
                <div class="row-hint">Built-in feeds stay 0-network unless enabled; AI agents or humans can import sandboxed visual widgets anytime.</div>
              </div>
              <button class="btn" id="btnToggleWidgetImport" type="button">Import widget (JSON)</button>
            </div>
            <div class="custom-panel" id="widgetImportPanel">
              <textarea class="rules-box" id="cwJson" style="margin-top:0;min-height:84px" spellcheck="false" placeholder='{{"id":"cw_custom_card","label":"AI Focus Pulse","category":"AI","description":"Custom animated canvas widget","height_px":148,"html":"<canvas id=c style=width:100%;height:100%></canvas>","script":"const c=document.getElementById(&#39;c&#39;),x=c.getContext(&#39;2d&#39;);function f(t){{c.width=c.clientWidth;c.height=c.clientHeight;x.clearRect(0,0,c.width,c.height);x.fillStyle=getComputedStyle(document.documentElement).getPropertyValue(&#39;--accent&#39;);x.beginPath();x.arc(c.width/2,c.height/2,18+Math.sin(t/400)*6,0,7);x.fill();requestAnimationFrame(f);}}requestAnimationFrame(f);"}}' aria-label="Custom widget JSON"></textarea>
              <div class="rules-foot" style="margin-top:0">
                <span class="row-hint" style="margin-top:0">Runs inside a strict sandboxed iframe with live 60/30/10 theme tokens.</span>
                <button class="btn primary" id="btnSaveCustomWidget" type="button">Import &amp; add</button>
              </div>
            </div>
            <div class="wg-lib-grid" id="homeWidgetsGallery"></div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Layout &amp; backdrop</h2>
          <p class="band-desc">Choose vertical balance and a calm surface pattern or custom wallpaper.</p>
        </div>
        <div class="panel">
          <div class="row" data-search="homescreen layout vertical alignment center top">
            <div class="row-copy">
              <div class="row-label">Content alignment</div>
              <div class="row-hint">Vertically centered or anchored near the top third.</div>
            </div>
            <div class="dd" data-dd="cfgHomeAlign">
              <input type="hidden" id="cfgHomeAlign" value="center" />
              <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Content alignment">
                <span class="dd-label"></span>
                <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
              </button>
              <div class="dd-menu" role="listbox" aria-label="Content alignment"></div>
            </div>
          </div>
          <div class="row stack" data-search="homescreen backdrop wallpaper flat grid dots glow custom background antigravity particle rays gradient ascii pattern waves ghost fibers topography light tunnel lightfall light pillar silk side rays light rays pixel blast line waves soft aurora particles grainient grid scan pixel snow lightning prismatic burst galaxy dither hyperspeed letter glitch shape grid ai">
            <input type="hidden" id="cfgHomeBackdrop" value="flat" />
            <div class="row-head">
              <div class="row-copy">
                <div class="row-label">Canvas backdrop &amp; animated backgrounds</div>
                <div class="row-hint">Minimal patterns, custom background image, 26 animated atmospheres, or AI-generated custom animations.</div>
              </div>
              <div class="btn-row">
                <button class="btn" id="btnHomeQuickImage" type="button">Use custom image</button>
                <button class="btn" id="btnToggleHomeBgImport" type="button">Import animation (JSON)</button>
              </div>
            </div>
            <div class="custom-panel" id="homeBgImportPanel">
              <textarea class="rules-box" id="cbgHomeJson" style="margin-top:0;min-height:84px" spellcheck="false" placeholder='{{"id":"cbg_my_anim","label":"AI Horizon","target":"home","script":"window.render=(ctx,w,h,t,th)=>{{ctx.clearRect(0,0,w,h);ctx.fillStyle=th.accent;ctx.globalAlpha=0.18;ctx.beginPath();ctx.arc(w*0.5+Math.sin(t)*90,h*0.45,160,0,7);ctx.fill();}};"}}' aria-label="Custom home animation JSON"></textarea>
              <div class="rules-foot" style="margin-top:0">
                <span class="row-hint" style="margin-top:0">Provide html/css/js (supports window.render(ctx,w,h,t,theme)) — sandboxed &amp; theme-synced.</span>
                <button class="btn primary" id="btnSaveHomeBg" type="button">Import &amp; apply</button>
              </div>
            </div>
            <div class="bd-cats" id="bdCatTabs" role="tablist" aria-label="Filter backgrounds"></div>
            <div class="bd-grid" id="bdGalleryGrid"></div>
          </div>
          <div class="row stack" id="homeWallRow" data-search="homescreen custom wallpaper url image upload background">
            <div class="row-copy">
              <div class="row-label">Custom background image</div>
              <div class="row-hint">Upload a local PNG/JPG/WebP/GIF/AVIF (up to 16 MB), or paste an HTTPS URL or local file path.</div>
            </div>
            <div class="btn-row" style="width:100%">
              <input class="text-in" id="cfgHomeWallpaperUrl" type="text" placeholder="https://..., /path/to/wallpaper.png, or Upload image" style="flex:1;min-width:180px" aria-label="Custom wallpaper URL" />
              <input id="homeWallFile" type="file" accept="image/png,image/jpeg,image/webp,image/gif,image/avif,image/svg+xml" style="display:none" />
              <button class="btn primary" id="btnHomeWallApplyUrl" type="button">Apply</button>
              <button class="btn" id="btnHomeWallUpload" type="button">Upload image</button>
              <button class="btn" id="btnHomeWallClear" type="button">Clear</button>
            </div>
          </div>
          <div class="row" id="homeDimRow" data-search="homescreen wallpaper dim scrim readability contrast">
            <div class="row-copy">
              <div class="row-label">Wallpaper scrim dim</div>
              <div class="row-hint">Blends your theme ground over custom wallpaper to keep text crisp.</div>
            </div>
            <div class="btn-row" style="align-items:center;gap:10px">
              <input id="cfgHomeWallpaperDim" type="range" min="0" max="90" step="5" value="55" style="width:130px;accent-color:var(--accent)" aria-label="Wallpaper scrim dim" />
              <span class="mono" id="homeDimVal" style="width:36px;text-align:right">55%</span>
            </div>
          </div>
          <div class="row" id="homeBlurRow" data-search="homescreen wallpaper blur frost background image">
            <div class="row-copy">
              <div class="row-label">Wallpaper blur</div>
              <div class="row-hint">Softens busy photographs behind the clock and search bar (0 to 24 px).</div>
            </div>
            <div class="btn-row" style="align-items:center;gap:10px">
              <input id="cfgHomeWallpaperBlur" type="range" min="0" max="24" step="1" value="0" style="width:130px;accent-color:var(--accent)" aria-label="Wallpaper blur" />
              <span class="mono" id="homeBlurVal" style="width:36px;text-align:right">0px</span>
            </div>
          </div>
        </div>
      </div>
    </section>

    <section class="sec" id="sec-privacy">
      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Zenko Shield</h2>
          <p class="band-desc">Pure-Rust native ad, tracker, cosmetic, and YouTube scriptlet engine compiled into WebKit C++ DFA filters.</p>
          <p class="band-summary" id="sumPrivacy"></p>
        </div>
        <div class="panel">
          <div class="row row-toggle" data-search="block ads trackers content filter privacy shield adblock">
            <div class="row-copy">
              <div class="row-label">Block ads and trackers</div>
              <div class="row-hint">Native C++ WebKit DFA network blocking, cosmetic hiding, and DOCUMENT_START scriptlets.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgTrackers" aria-label="Block ads and trackers" /><span class="slider"></span></label>
          </div>
          <div class="row" data-search="adblock level standard aggressive strict trackers shield">
            <div class="row-copy">
              <div class="row-label">Protection level</div>
              <div class="row-hint">Standard blocks ads and trackers cleanly; Aggressive adds strict social widgets and beacons.</div>
            </div>
            <div class="dd" data-dd="cfgAdblockLevel">
              <input type="hidden" id="cfgAdblockLevel" value="standard" />
              <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Protection level">
                <span class="dd-label"></span>
                <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
              </button>
              <div class="dd-menu" role="listbox" aria-label="Protection level"></div>
            </div>
          </div>
          <div class="row row-toggle" data-search="youtube ad shield json prune shorts ssai pre-roll mid-roll ublock">
            <div class="row-copy">
              <div class="row-label">YouTube Ad Shield</div>
              <div class="row-hint">Prunes adPlacements, playerAds, adSlots, and Shorts ads at DOCUMENT_START with SSAI skip fallback.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgYoutubeShield" aria-label="YouTube Ad Shield" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="cookie consent banner blocker gdpr onetrust cookiebot annoyances brave">
            <div class="row-copy">
              <div class="row-label">Block cookie consent banners</div>
              <div class="row-hint">Automatically hides GDPR/cookie overlays and blocks third-party CMP scripts in WebKit C++.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgCookieBanners" aria-label="Block cookie consent banners" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="strip tracking query params utm fbclid gclid clean link helium firefox">
            <div class="row-copy">
              <div class="row-label">Clean links (strip tracking params)</div>
              <div class="row-hint">Deterministically strips utm_*, fbclid, gclid, si, and marketing parameters on navigation &amp; Ctrl+Shift+C.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgStripTracking" aria-label="Strip tracking params" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="debounce anti bounce redirect tracking facebook google reddit brave">
            <div class="row-copy">
              <div class="row-label">Anti-bounce redirect debouncing</div>
              <div class="row-hint">Skips tracking redirectors (l.facebook.com, google.com/url, out.reddit.com) straight to the target URL.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgDebounce" aria-label="Anti-bounce redirect debouncing" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="https first upgrade encryption http secure brave">
            <div class="row-copy">
              <div class="row-label">HTTPS-First upgrade</div>
              <div class="row-hint">Automatically upgrades public http:// navigations to https:// while preserving localhost and LAN hosts.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgHttpsFirst" aria-label="HTTPS-First upgrade" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="fingerprint protection farbling canvas audio webgl randomization brave">
            <div class="row-copy">
              <div class="row-label">Fingerprint protection (Farbling)</div>
              <div class="row-hint">Per-session, per-origin deterministic jitter on Canvas, Audio, and hardware signals to block tracking.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgFarbling" aria-label="Fingerprint protection" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="localcdn decentraleyes offline cdn cache jquery bootstrap privacy speed">
            <div class="row-copy">
              <div class="row-label">LocalCDN offline library emulation</div>
              <div class="row-hint">Intercepts public CDN libraries (cdnjs, jsDelivr, Google, unpkg) via <code>zenko-cdn://</code> with zero third-party tracking.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgLocalCdn" aria-label="LocalCDN emulation" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="localcdn strip metadata referer origin cookie headers privacy">
            <div class="row-copy">
              <div class="row-label">Strip CDN request metadata</div>
              <div class="row-hint">Strips Referer, Origin, and Cookie headers on uncached fallback requests to public CDNs.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgLocalCdnStrip" aria-label="Strip CDN metadata" /><span class="slider"></span></label>
          </div>
          <div class="row" data-search="google fonts privacy shield block local cache gstatic">
            <div class="row-copy">
              <div class="row-label">Google Fonts privacy posture</div>
              <div class="row-hint">Cache Google Fonts locally with zero Referer, or block <code>fonts.googleapis.com</code> completely.</div>
            </div>
            <div class="dd" data-dd="cfgGoogleFonts">
              <input type="hidden" id="cfgGoogleFonts" value="local_cache" />
              <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Google Fonts privacy posture">
                <span class="dd-label"></span>
                <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
              </button>
              <div class="dd-menu" role="listbox" aria-label="Google Fonts privacy posture"></div>
            </div>
          </div>
          <div class="row" data-search="localcdn cache stats prefetch core libraries clear">
            <div class="row-copy">
              <div class="row-label">LocalCDN verified cache</div>
              <div class="row-hint" id="localCdnStatsHint">0 emulated hits · 0 cached libraries · 0 KB on disk</div>
            </div>
            <div style="display:flex;gap:8px;flex-wrap:wrap">
              <button class="btn" id="btnLocalCdnPrefetch" type="button">Pre-fetch Core Pack</button>
              <button class="btn ghost" id="btnLocalCdnClear" type="button">Clear Cache</button>
            </div>
          </div>
          <div class="row" data-search="forgetful browsing auto clear site cookies storage on tab close brave">
            <div class="row-copy">
              <div class="row-label">Forgetful Browsing domains</div>
              <div class="row-hint">Comma-separated domains whose cookies &amp; storage clear automatically when their last tab closes.</div>
            </div>
            <input class="text-in" id="cfgForgetful" type="text" placeholder="example.com, news.site" aria-label="Forgetful browsing domains" />
          </div>
          <div class="row" data-search="network proxy socks5 http vpn direct routing privacy">
            <div class="row-copy">
              <div class="row-label">Network Proxy (HTTP / SOCKS5)</div>
              <div class="row-hint">Native WebKit proxy routing (leave blank for system default, <code>direct</code> for none, or <code>socks5://127.0.0.1:1080</code>).</div>
            </div>
            <input class="text-in" id="cfgProxyUrl" type="text" placeholder="socks5://127.0.0.1:1080" aria-label="Network proxy URL" />
          </div>
          <div class="row stack" data-search="filter lists ublock quick fixes peter lowe easylist update stats rules">
            <div class="row-head">
              <div class="row-copy">
                <div class="row-label">Native filter engine</div>
                <div class="row-hint" id="shieldListHint">Built-in Rust rule pack active; update upstream uAssets and Peter Lowe lists anytime.</div>
              </div>
              <button class="btn primary" id="btnUpdateLists" type="button">Update filter lists</button>
            </div>
            <div class="shield-metrics" id="shieldMetrics"></div>
          </div>
          <div class="row" data-search="allowlist whitelist pause shield domains exceptions">
            <div class="row-copy">
              <div class="row-label">Allowlisted sites</div>
              <div class="row-hint">Comma-separated domains where Zenko Shield stays paused (e.g. docs.rs, github.com).</div>
            </div>
            <input class="text-in" id="cfgAllowlist" type="text" placeholder="docs.rs, github.com" aria-label="Allowlisted domains" />
          </div>
          <div class="row stack" data-search="custom filter rules abp ublock hosts syntax">
            <div class="row-copy">
              <div class="row-label">Custom ABP / uBO filter rules</div>
              <div class="row-hint">Supports ||domain^, @@||allow^, site.com##.selector, hosts lines, and ##+js(json-prune, ...).</div>
            </div>
            <textarea class="rules-box" id="cfgCustomRules" spellcheck="false" placeholder="! Custom filter rules&#10;||ads.doubleclick.net^$third-party&#10;youtube.com##ytd-merch-shelf-renderer" aria-label="Custom filter rules"></textarea>
            <div class="rules-foot">
              <span class="row-hint" style="margin-top:0">Saved locally to adblock_custom.txt and compiled into WebKit DFA live.</span>
              <button class="btn" id="btnSaveRules" type="button">Compile custom rules</button>
            </div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Session and storage</h2>
          <p class="band-desc">Control local cookies, site storage, and sanitized browsing history.</p>
        </div>
        <div class="panel">
          <div class="row row-toggle" data-search="remember sessions cookies localstorage persist">
            <div class="row-copy">
              <div class="row-label">Remember sessions and cookies</div>
              <div class="row-hint">Keep cookies and site storage across browser restarts.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgRemember" aria-label="Remember sessions and cookies" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="record browsing history autocomplete frecency">
            <div class="row-copy">
              <div class="row-label">Record browsing history</div>
              <div class="row-hint">Store sanitized URLs (sensitive query tokens stripped) for address bar autocomplete.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgHistory" aria-label="Record browsing history" /><span class="slider"></span></label>
          </div>
          <div class="row stack" data-search="multi account containers isolated cookie jars personal work dev banking ephemeral firefox">
            <div class="row-copy">
              <div class="row-label">Multi-Account Containers</div>
              <div class="row-hint">Each container owns an isolated WebKitWebsiteDataManager cookie jar. Right-click any sidebar tab to reopen in a container.</div>
            </div>
            <div class="login-list" id="containersList"></div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Security hardening</h2>
          <p class="band-desc">Active transport, cookie, WebRTC, permission, IPC, and AI prompt-injection defenses across all browser tabs.</p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="security hardening audit tls sandbox webrtc peercred prompt injection">
            <div class="row-copy">
              <div class="row-label">Active Security Posture (Human + AI)</div>
              <div class="row-hint">Strict TLS, third-party cookie block, WebRTC leak block, deny-by-default permissions, IPC SO_PEERCRED, and prompt-injection shield.</div>
            </div>
            <div class="shield-metrics" id="secPostureGrid"></div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Clear browsing data</h2>
          <p class="band-desc">Remove stored history or flush cached site data and cookies immediately.</p>
        </div>
        <div class="panel">
          <div class="row" data-search="clear browsing data history cache cookies delete">
            <div class="row-copy">
              <div class="row-label">Local profile data</div>
              <div class="row-hint">Cleared immediately; saved bookmarks and Vault credentials stay untouched.</div>
            </div>
            <div class="btn-row">
              <button class="btn" id="btnClearHistory" type="button">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M6 6l1 14h10l1-14"/></svg>
                <span>Clear history</span>
              </button>
              <button class="btn" id="btnClearCookies" type="button">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M6 6l1 14h10l1-14"/></svg>
                <span>Clear cache and cookies</span>
              </button>
            </div>
          </div>
        </div>
      </div>
    </section>

    <section class="sec" id="sec-vault">
      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Vault Shield &amp; Key Hardware</h2>
          <p class="band-desc">Zero-exposure ChaCha20-Poly1305 AEAD vault with OS Keyring integration, Argon2id v1.3 Master Password, mlock RAM pinning, and 25s clipboard auto-clear.</p>
          <p class="band-summary" id="sumVault"></p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="vault health chacha20 aead encryption keyring argon2id mlock audit">
            <div class="row-copy">
              <div class="row-label">Cryptographic posture</div>
              <div class="row-hint">Per-item HKDF keys + origin-AAD prevent phishing and tampering; secrets never cross stdout, logs, DOM eval, or AI screenshots.</div>
            </div>
            <div class="shield-metrics" id="vaultMetricsGrid"></div>
          </div>
          <div class="row" data-search="os keyring libsecret gnome kwallet keychain dpapi vault key">
            <div class="row-copy">
              <div class="row-label">OS Keyring key storage</div>
              <div class="row-hint" id="vaultKeyringHint">Move the master key out of vault.key into your OS hardware-backed keyring and zero-wipe the plaintext key file.</div>
            </div>
            <button class="btn" id="btnVaultKeyring" type="button">Move Key to OS Keyring</button>
          </div>
          <div class="row stack" data-search="master password argon2id unlock lock auto lock timeout">
            <div class="row-copy">
              <div class="row-label">Master Password (Argon2id v1.3 · 64 MiB)</div>
              <div class="row-hint" id="vaultMasterHint">Protect the vault with an optional Master Password cached only inside mlock-pinned RAM while unlocked.</div>
            </div>
            <div id="vaultMasterControls" class="vault-inline-row"></div>
          </div>
          <div class="row" data-search="password generator csprng strong password clipboard autoclear">
            <div class="row-copy">
              <div class="row-label">Strong password generator</div>
              <div class="row-hint">Copies a 20-character CSPRNG password directly to clipboard and automatically wipes it after 25 seconds.</div>
            </div>
            <button class="btn" id="btnGenPw" type="button">Generate 20-char password</button>
          </div>
          <div class="row" data-search="autofill shortcut ctrl shift l phishing origin bound totp">
            <div class="row-copy">
              <div class="row-label">Origin-verified native autofill (+ 2FA)</div>
              <div class="row-hint">Press on any matching HTTPS login page to fill credentials and linked TOTP 2FA safely; blocks cross-domain phishing.</div>
            </div>
            <kbd>Ctrl+Shift+L</kbd>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Agent Env Handles</h2>
          <p class="band-desc">Autonomous zero-popup secret handles for AI agents. Agents type <code>{{{{env:ALIAS}}}}</code> or <code>$ZENKO_ENV_ALIAS</code> and Zenko fills &amp; seals the form locally while masking DOM, eval_js, and screenshots.</p>
          <p class="band-summary" id="sumEnvHandles"></p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="agent env handle autonomous blind fill form secret alias totp mask">
            <div class="row-copy">
              <div class="row-label">Add or update env handle</div>
              <div class="row-hint">Bind passwords, TOTP seeds, and API keys to exact domain(s). Reusable form fields (email, phone, address) may use <code>*</code> for multi-site autonomous automation.</div>
            </div>
            <div class="vault-form-grid">
              <input class="text-in" id="envAlias" type="text" autocomplete="off" placeholder="Alias (e.g. WORK_EMAIL, GITHUB_PASS)" aria-label="Env handle alias" />
              <div class="dd" data-dd="envKind">
                <input type="hidden" id="envKind" value="password" />
                <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Secret kind">
                  <span class="dd-label">Password</span>
                  <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
                </button>
                <div class="dd-menu" role="listbox" aria-label="Secret kind"></div>
              </div>
              <div class="dd" data-dd="envPolicy">
                <input type="hidden" id="envPolicy" value="autonomous_blind" />
                <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Agent access policy">
                  <span class="dd-label">Autonomous AI Blind</span>
                  <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
                </button>
                <div class="dd-menu" role="listbox" aria-label="Agent access policy"></div>
              </div>
              <div class="dd" data-dd="envMatch">
                <input type="hidden" id="envMatch" value="base_domain" />
                <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="URI match mode">
                  <span class="dd-label">Base Domain</span>
                  <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
                </button>
                <div class="dd-menu" role="listbox" aria-label="URI match mode"></div>
              </div>
              <input class="text-in" id="envDomains" type="text" autocomplete="off" placeholder="Allowed domains (github.com, accounts.google.com or *)" aria-label="Allowed domains" />
              <input class="text-in" id="envSecret" type="password" autocomplete="new-password" placeholder="Secret value (or Base32 / otpauth:// for TOTP)" aria-label="Secret value" />
            </div>
            <div class="vault-inline-row" style="justify-content:space-between">
              <label style="display:inline-flex;align-items:center;gap:8px;font-size:13px;color:var(--muted);cursor:pointer">
                <input type="checkbox" id="envMaskShot" checked />
                <span>Mask field in AI screenshots &amp; DOM</span>
              </label>
              <button class="btn primary" id="btnSaveEnv" type="button">Save Env Handle</button>
            </div>
            <div id="envHandlesList"></div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Saved accounts &amp; Import</h2>
          <p class="band-desc">Origin-bound logins with Bitwarden-grade URI matching, built-in RFC 6238 TOTP 2FA, and Bitwarden JSON / KeePassXC CSV import.</p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="saved logins passwords vault bitwarden keepass csv import totp 2fa uri match">
            <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;width:100%;flex-wrap:wrap">
              <div class="row-copy">
                <div class="row-label">Stored credentials</div>
                <div class="row-hint">Cycle URI match (Base / Host / Exact / Never), enroll TOTP 2FA, or toggle Human-Only vs Autonomous Blind.</div>
              </div>
              <div class="btn-row">
                <input type="file" id="vaultImportFile" accept=".json,.csv,application/json,text/csv" style="display:none" />
                <button class="btn" id="btnVaultImport" type="button">Import Bitwarden / CSV</button>
              </div>
            </div>
            <input class="text-in" id="vaultFilter" type="text" autocomplete="off" placeholder="Filter saved logins by domain or username..." aria-label="Filter saved logins" style="margin-top:12px;width:100%" />
            <div id="loginsList"></div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Audit Log &amp; Exclusions</h2>
          <p class="band-desc">Tamper-evident SHA-256 hash-chained log of every credential and env handle access, plus Never-Save site exclusions.</p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="audit log hash chain sha256 tamper evident history agent access">
            <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;width:100%">
              <div class="row-copy">
                <div class="row-label">Tamper-evident Vault audit log</div>
                <div class="row-hint">Records actor, handle/login ID, HTTPS origin, and allow/deny decision — never stores secrets.</div>
              </div>
              <span class="vault-badge" id="vaultAuditBadge">Chain Verified</span>
            </div>
            <div id="vaultAuditList"></div>
          </div>
          <div class="row stack" data-search="never save domains password prompt exclusions">
            <div class="row-copy">
              <div class="row-label">Never-Save domains</div>
              <div class="row-hint">Remove a domain below to re-enable Save Login prompts for that site.</div>
            </div>
            <div id="neverDomainsList"></div>
          </div>
        </div>
      </div>
    </section>

    <section class="sec" id="sec-ai">
      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Performance &amp; Memory Saver</h2>
          <p class="band-desc">Control automatic tab hibernation, WebKit RAM pressure limits, lazy session restore, Back/Forward Cache, and hover-intent preconnect.</p>
          <p class="band-summary" id="sumPerf"></p>
        </div>
        <div class="panel">
          <div class="row" data-search="memory saver balanced maximum off ram sleep hibernate pressure">
            <div class="row-copy">
              <div class="row-label">Memory Saver mode</div>
              <div class="row-hint" id="memSaverNote">Sleeps idle background tabs and tunes WebKit memory pressure limits automatically.</div>
            </div>
            <div class="dd" data-dd="cfgMemorySaver">
              <input type="hidden" id="cfgMemorySaver" value="" />
              <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Memory Saver mode">
                <span class="dd-label"></span>
                <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
              </button>
              <div class="dd-menu" role="listbox" aria-label="Memory Saver mode"></div>
            </div>
          </div>
          <div class="row row-toggle" data-search="lazy session restore on demand startup ram deferred tabs">
            <div class="row-copy">
              <div class="row-label">Lazy on-demand session restore</div>
              <div class="row-hint">Keep restored background tabs asleep (0 MB WebProcess) until you click them.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgLazyRestore" aria-label="Lazy on-demand session restore" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="bfcache back forward cache instant history navigation">
            <div class="row-copy">
              <div class="row-label">Instant Back/Forward Cache (BFCache)</div>
              <div class="row-hint">Keep recent page snapshots ready for instant Back/Forward navigation (auto-disabled in Maximum RAM Saver).</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgBfcache" aria-label="Instant Back/Forward Cache" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="hover preconnect speculative dns prefetch faster links privacy">
            <div class="row-copy">
              <div class="row-label">Privacy-safe hover preconnect</div>
              <div class="row-hint">Pre-resolve hovered public HTTPS link hosts after 85ms (strictly filtered through Zenko Shield so trackers never preconnect).</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgHoverPreconnect" aria-label="Privacy-safe hover preconnect" /><span class="slider"></span></label>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Engine routing</h2>
          <p class="band-desc">Select the primary engine and how Zenko routes DRM sites or headless automation tasks.</p>
          <p class="band-summary" id="sumEngine"></p>
        </div>
        <div class="panel">
          <div class="row" data-search="preferred automation engine webkit firefox cdp helium auto">
            <div class="row-copy">
              <div class="row-label">Preferred engine</div>
              <div class="row-hint">Auto uses native Zenko WebKit2GTK with automatic fallbacks.</div>
            </div>
            <div class="dd" data-dd="cfgBackend">
              <input type="hidden" id="cfgBackend" value="" />
              <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Preferred engine">
                <span class="dd-label"></span>
                <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
              </button>
              <div class="dd-menu" role="listbox" aria-label="Preferred engine"></div>
            </div>
          </div>
          <div class="row row-toggle" data-search="auto domain routing drm figma spotify netflix chromium">
            <div class="row-copy">
              <div class="row-label">Auto domain routing</div>
              <div class="row-hint">Route DRM streaming and Chrome-first studio apps to Chromium CDP when installed.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgDomainRouting" aria-label="Auto domain routing" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="tier 1 fast headless engine lightpanda moli obscura">
            <div class="row-copy">
              <div class="row-label">Fast zero-paint headless engine</div>
              <div class="row-hint">Prefer Lightpanda, Moli, or Obscura for low-RAM headless reads when installed.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgFastHeadless" aria-label="Fast zero-paint headless engine" /><span class="slider"></span></label>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Memory and agent windows</h2>
          <p class="band-desc">Keep idle memory near zero and control focus, audio, and diagnostics for agent-driven tabs.</p>
        </div>
        <div class="panel">
          <div class="row" data-search="auto suspend idle tabs memory ram seconds">
            <div class="row-copy">
              <div class="row-label">Auto-suspend idle tabs</div>
              <div class="row-hint">Seconds before unloading inactive background tabs (0 disables).</div>
            </div>
            <input class="num-in" id="cfgTabSuspend" type="number" min="0" max="3600" aria-label="Auto-suspend seconds" />
          </div>
          <div class="row" data-search="idle hibernation timeout zero mb agent">
            <div class="row-copy">
              <div class="row-label">Idle hibernation timeout</div>
              <div class="row-hint">Seconds before hibernating agent sidecar sessions back to 0 MB.</div>
            </div>
            <input class="num-in" id="cfgIdleTimeout" type="number" min="15" max="7200" aria-label="Idle hibernation seconds" />
          </div>
          <div class="row row-toggle" data-search="prevent focus stealing background window">
            <div class="row-copy">
              <div class="row-label">Prevent focus stealing</div>
              <div class="row-hint">Open background agent windows without pulling keyboard focus.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgNoFocus" aria-label="Prevent focus stealing" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="mute audio gui windows sound">
            <div class="row-copy">
              <div class="row-label">Mute audio in GUI windows</div>
              <div class="row-hint">Keep agent-opened visible windows muted by default.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgMuteGui" aria-label="Mute audio in GUI windows" /><span class="slider"></span></label>
          </div>
          <div class="row row-toggle" data-search="debug diagnostics logging events console">
            <div class="row-copy">
              <div class="row-label">Diagnostics logging</div>
              <div class="row-hint">Emit load and media diagnostics for troubleshooting.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgDebug" aria-label="Diagnostics logging" /><span class="slider"></span></label>
          </div>
        </div>
      </div>
    </section>

    <section class="sec" id="sec-about">
      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Keyboard shortcuts</h2>
          <p class="band-desc">Native GTK3 shortcuts active in every Zenko Browser window.</p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="keyboard shortcuts hotkeys ctrl sidebar bookmarks settings devtools">
            <div class="kv-grid">
              <div class="kv-row"><span class="kv-name">Pin / Auto-Hide left sidebar (or hover edge)</span><kbd>Ctrl+B</kbd></div>
              <div class="kv-row"><span class="kv-name">Bookmarks sidebar</span><kbd>Ctrl+Shift+O</kbd></div>
              <div class="kv-row"><span class="kv-name">Open Settings</span><kbd>Ctrl+,</kbd></div>
              <div class="kv-row"><span class="kv-name">Focus address bar</span><kbd>Ctrl+L</kbd></div>
              <div class="kv-row"><span class="kv-name">New tab</span><kbd>Ctrl+T</kbd></div>
              <div class="kv-row"><span class="kv-name">Close tab</span><kbd>Ctrl+W</kbd></div>
              <div class="kv-row"><span class="kv-name">Reopen closed tab</span><kbd>Ctrl+Shift+T</kbd></div>
              <div class="kv-row"><span class="kv-name">Bookmark page</span><kbd>Ctrl+D</kbd></div>
              <div class="kv-row"><span class="kv-name">Find in page</span><kbd>Ctrl+F</kbd></div>
              <div class="kv-row"><span class="kv-name">Back / Forward</span><kbd>Alt+← / →</kbd></div>
              <div class="kv-row"><span class="kv-name">Zoom in / out / reset</span><kbd>Ctrl++ / - / 0</kbd></div>
              <div class="kv-row"><span class="kv-name">Command Palette &amp; @tabs</span><kbd>Ctrl+K</kbd></div>
              <div class="kv-row"><span class="kv-name">Glance link preview</span><kbd>Alt+Click</kbd></div>
              <div class="kv-row"><span class="kv-name">Native Reader Mode</span><kbd>F9</kbd></div>
              <div class="kv-row"><span class="kv-name">Toggle Compact Mode</span><kbd>Ctrl+Alt+C</kbd></div>
              <div class="kv-row"><span class="kv-name">Copy Clean Link</span><kbd>Ctrl+Shift+C</kbd></div>
              <div class="kv-row"><span class="kv-name">Capture Screenshot</span><kbd>Ctrl+Shift+S</kbd></div>
              <div class="kv-row"><span class="kv-name">Zenko Shield Panel</span><kbd>Ctrl+Shift+E</kbd></div>
              <div class="kv-row"><span class="kv-name">Mute / Unmute Tab</span><kbd>Ctrl+M</kbd></div>
              <div class="kv-row"><span class="kv-name">Toggle Zenko DevTools / Inspect</span><kbd>F12 / Ctrl+Shift+I</kbd></div>
            </div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Quick !bang jumps</h2>
          <p class="band-desc">Prefix or suffix any search query in the address bar or zenko://home.</p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="bang shortcuts search yt gh rs mdn wiki">
            <div class="kv-grid" id="bangGrid"></div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Local runtime paths</h2>
          <p class="band-desc">Owner-only files shared between standalone Zenko Browser and Zenko Agent.</p>
        </div>
        <div class="panel" id="pathsCard"></div>
      </div>
    </section>

    <section class="section" id="sec-focus">
      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Tab Time Tracker &amp; Focus</h2>
          <p class="band-desc">100% local, zero-polling browsing analytics. Private tabs are never recorded.</p>
        </div>
        <div class="panel">
          <div class="row" data-search="focus time tracker enable privacy local">
            <div>
              <div class="row-label">Automatic active-tab time tracking</div>
              <div class="row-hint">Tracks active focused domains locally with zero background timers or cloud sync.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgFocusTracking" /><span class="slider"></span></label>
          </div>
          <div class="row" data-search="deep focus session timer block social entertainment">
            <div>
              <div class="row-label">Deep Focus Session</div>
              <div class="row-hint" id="focusSessionStatus">Start a timed focus sprint that pauses Social &amp; Entertainment domains.</div>
            </div>
            <div style="display:flex;gap:6px;flex-wrap:wrap">
              <button class="btn" type="button" data-focus-start="25">25m</button>
              <button class="btn" type="button" data-focus-start="45">45m</button>
              <button class="btn ghost" type="button" id="btnFocusStop">Stop</button>
            </div>
          </div>
          <div class="row stack" data-search="today week month productive score analytics">
            <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;width:100%">
              <div style="display:flex;gap:6px" id="focusPeriodBtns">
                <button class="btn" type="button" data-focus-period="today">Today</button>
                <button class="btn ghost" type="button" data-focus-period="week">This Week</button>
                <button class="btn ghost" type="button" data-focus-period="month">This Month</button>
              </div>
              <button class="btn ghost" type="button" id="btnFocusSort">Sort: Time</button>
            </div>
            <div id="focusSummaryStrip" style="display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:10px;width:100%;margin-top:8px"></div>
            <div id="focusCatBars" style="display:flex;flex-direction:column;gap:6px;width:100%;margin-top:10px"></div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Top Sites &amp; Categories</h2>
          <p class="band-desc">Recategorize any site retroactively to tune your Productive Time score.</p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="top sites domains recategorize productivity">
            <div id="focusSitesList" style="display:flex;flex-direction:column;gap:8px;width:100%"></div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Distraction Block &amp; Redirects</h2>
          <p class="band-desc">Block or set daily limits (minutes) with an optional productive redirect URL.</p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="block list daily limit redirect focus guard">
            <div style="display:grid;grid-template-columns:1.2fr 0.6fr 1.4fr auto;gap:8px;width:100%">
              <input class="inp" id="focusRuleDomain" type="text" placeholder="reddit.com or x.com" />
              <input class="inp" id="focusRuleMins" type="number" min="0" max="720" value="0" title="0 = always block, >0 = daily limit in minutes" />
              <input class="inp" id="focusRuleRedir" type="text" placeholder="Redirect URL (optional, default zenko://focus)" />
              <button class="btn primary" id="btnFocusAddRule" type="button">Add Rule</button>
            </div>
            <div id="focusRulesList" style="display:flex;flex-direction:column;gap:6px;width:100%;margin-top:8px"></div>
          </div>
          <div class="row" data-search="export clear time tracker json">
            <div>
              <div class="row-label">Local data controls</div>
              <div class="row-hint">Export your time tracker JSON to clipboard or wipe recorded browsing time.</div>
            </div>
            <div style="display:flex;gap:8px">
              <button class="btn ghost" id="btnFocusExport" type="button">Copy JSON</button>
              <button class="btn ghost" id="btnFocusClear" type="button">Clear History</button>
            </div>
          </div>
        </div>
      </div>
    </section>
    </main>
  </div>
</div>
<div class="save-toast" id="saveToast" role="status" aria-live="polite"></div>

<script>{home_bg_js}</script>
<script>
const SEC_ICON_KEY = {{
  general: 'general',
  appearance: 'appearance',
  home: 'home',
  privacy: 'privacy',
  vault: 'lock',
  focus: 'clock',
  ai: 'engine',
  about: 'about',
}};

const SECTIONS = [
  {{ id: 'general', label: 'General', title: 'General', sub: 'Search provider, session restore, viewport dimensions, and desktop registration.' }},
  {{ id: 'appearance', label: 'Appearance', title: 'Appearance', sub: 'Light/Dark/System theme, unified color palettes, typography, icon packs, and navigation shell.' }},
  {{ id: 'home', label: 'Home', title: 'Homescreen', sub: 'Customize your zenko://home start page clock, greeting, search bar, pinned shortcuts, wallpaper, and 26 animated backgrounds.' }},
  {{ id: 'privacy', label: 'Privacy', title: 'Privacy & Security', sub: 'Zenko Shield tracker blocking, active security posture, containers, and browsing data.' }},
  {{ id: 'vault', label: 'Passwords', title: 'Passwords & Vault', sub: 'Origin-bound ChaCha20-Poly1305 encrypted logins, generator, and Human-Only vs AI Agent access.' }},
  {{ id: 'focus', label: 'Focus & Time', title: 'Focus & Time', sub: 'Local automatic tab time tracker, productive score, retroactive categories, and distraction redirects.' }},
  {{ id: 'ai', label: 'Engine', title: 'AI & Engine', sub: 'Multi-engine routing, RAM governance, hibernation timers, and agent behavior.' }},
  {{ id: 'about', label: 'Shortcuts', title: 'Shortcuts & About', sub: 'Keyboard shortcuts, !bang search commands, and local runtime files.' }},
];

let focusPeriod = 'today';
let focusSortAlpha = false;

let STATE = {init_json};
let activeSec = 'general';
let fontCatFilter = 'all';
let iconCatFilter = 'all';
let bdCatFilter = 'All';
let stampTimer = null;
let homePrevBgCtrl = null;
let systemPrefersDark = (typeof window !== 'undefined' && window.matchMedia)
  ? window.matchMedia('(prefers-color-scheme: dark)').matches
  : true;

function activeColorMode() {{
  const m = String((STATE.config && STATE.config.color_mode) || '').toLowerCase();
  if (m === 'light' || m === 'dark' || m === 'system') return m;
  return (STATE.theme && String(STATE.theme.mode || '').toLowerCase() === 'light') ? 'light' : 'dark';
}}

function isResolvedDarkMode() {{
  const m = activeColorMode();
  if (m === 'light') return false;
  if (m === 'system') return systemPrefersDark;
  return true;
}}

function activeThemePresetId() {{
  const presets = STATE.theme_presets || [];
  const raw = String((STATE.config && STATE.config.theme_preset) || '').toLowerCase();
  const normalized = raw === 'warm_paper' ? 'obsidian_vermilion' : raw;
  if (presets.some((p) => p.id === normalized)) return normalized;
  const th = STATE.theme || {{}};
  const curBg = String(th.bg || '').toLowerCase();
  const hit = presets.find((p) => p.bg.toLowerCase() === curBg || p.light_bg.toLowerCase() === curBg);
  return hit ? hit.id : (presets[0] ? presets[0].id : 'obsidian_vermilion');
}}

function activeShellLayout() {{
  return String((STATE.config && STATE.config.shell_layout) || 'left_sidebar').toLowerCase() === 'top_bar'
    ? 'top_bar'
    : 'left_sidebar';
}}

const SHELL_BG_SWATCHES_DARK = ['#0d0d10', '#12151f', '#121916', '#1b1216', '#181410', '#14111d'];
const SHELL_BG_SWATCHES_LIGHT = ['#f4f3ef', '#eef2f8', '#edf5f1', '#f8eef1', '#f6f2e9', '#f1eef8'];

function activeShellBgConfig() {{
  const raw = (STATE.config && STATE.config.shell_bg) || {{}};
  const mode = String(raw.mode || 'theme').toLowerCase();
  const validMode = ['theme', 'color', 'gradient', 'image', 'animated'].includes(mode) ? mode : 'theme';
  const color = /^#[0-9a-fA-F]{{6}}$/.test(String(raw.color || '')) ? String(raw.color) : '#141417';
  const gradient_id = String(raw.gradient_id || 'obsidian_glow');
  const image_url = String(raw.image_url || '');
  const animated_id = String(raw.animated_id || 'aurora_drift');
  const dim = Math.max(0, Math.min(90, Number(raw.dim ?? 45)));
  return {{ mode: validMode, color, gradient_id, image_url, animated_id, dim }};
}}

function shellBgPreviewCss(sbg, th) {{
  const dark = isResolvedDarkMode();
  const baseBg = esc(th.bg || '#0a0a0b');
  if (!sbg || sbg.mode === 'theme') return `background:${{baseBg}};`;
  if (sbg.mode === 'color') return `background:${{esc(sbg.color)}};`;
  if (sbg.mode === 'gradient') {{
    const g = (STATE.shell_bg_gradients || []).find((x) => x.id === sbg.gradient_id) || (STATE.shell_bg_gradients || [])[0];
    if (g) {{
      const c1 = dark ? g.start_dark : g.start_light;
      const c2 = dark ? g.end_dark : g.end_light;
      return `background:linear-gradient(${{g.angle_deg}}deg,${{esc(c1)}},${{esc(c2)}});`;
    }}
  }}
  if (sbg.mode === 'image' && sbg.image_url) {{
    const safeUrl = String(sbg.image_url).replace(/["\\\r\n]/g, '');
    const alpha = Math.max(0, Math.min(90, Number(sbg.dim ?? 45))) / 100;
    const scrim = dark ? `rgba(10,10,11,${{alpha.toFixed(2)}})` : `rgba(250,249,246,${{alpha.toFixed(2)}})`;
    return `background:linear-gradient(${{scrim}},${{scrim}}),url("${{safeUrl}}") center/cover no-repeat;`;
  }}
  if (sbg.mode === 'animated') {{
    const acc = esc(th.accent || '#ea5829');
    return `background:linear-gradient(145deg,color-mix(in srgb,${{acc}} 22%,${{baseBg}}),${{baseBg}});`;
  }}
  return `background:${{baseBg}};`;
}}

function renderShellBgControls() {{
  const sbg = activeShellBgConfig();
  const dark = isResolvedDarkMode();
  const checkSvg = '<svg class="preset-mark" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6L9 17l-5-5"/></svg>';

  const modeEl = document.getElementById('shellBgModeGrid');
  if (modeEl) {{
    const modes = STATE.shell_bg_modes || [
      {{ id: 'theme', label: 'Follow Theme', hint: '' }},
      {{ id: 'color', label: 'Solid Color', hint: '' }},
      {{ id: 'gradient', label: 'Gradient', hint: '' }},
      {{ id: 'image', label: 'Image', hint: '' }},
      {{ id: 'animated', label: 'Animated', hint: '' }},
    ];
    modeEl.innerHTML = modes.map((m) => {{
      const sel = m.id === sbg.mode;
      return `<button class="sbg-mode-btn" type="button" role="radio" aria-checked="${{sel ? 'true' : 'false'}}" tabindex="${{sel ? '0' : '-1'}}" data-sbg-mode="${{esc(m.id)}}" title="${{esc(m.hint || '')}}">${{esc(m.label)}}</button>`;
    }}).join('');
  }}

  const swEl = document.getElementById('shellBgSwatches');
  if (swEl) {{
    const swatches = dark ? SHELL_BG_SWATCHES_DARK : SHELL_BG_SWATCHES_LIGHT;
    swEl.innerHTML = swatches.map((hex) => {{
      const sel = hex.toLowerCase() === sbg.color.toLowerCase();
      return `<button class="sbg-chip${{sel ? ' active' : ''}}" type="button" data-sbg-color="${{hex}}" style="background:${{hex}}" aria-label="Shell color ${{hex}}" title="${{hex}}"></button>`;
    }}).join('');
  }}

  const gradEl = document.getElementById('shellBgGradGrid');
  if (gradEl) {{
    const grads = STATE.shell_bg_gradients || [];
    gradEl.innerHTML = grads.map((g) => {{
      const sel = g.id === sbg.gradient_id;
      const c1 = dark ? g.start_dark : g.start_light;
      const c2 = dark ? g.end_dark : g.end_light;
      return `
        <button class="sbg-grad-card" type="button" role="radio" aria-checked="${{sel ? 'true' : 'false'}}" tabindex="${{sel ? '0' : '-1'}}" data-sbg-grad="${{esc(g.id)}}">
          <div class="sbg-grad-swatch" style="background:linear-gradient(${{g.angle_deg}}deg,${{esc(c1)}},${{esc(c2)}})" aria-hidden="true"></div>
          <div class="sbg-grad-foot">
            <span class="sbg-grad-name">${{esc(g.label)}}</span>
            ${{checkSvg}}
          </div>
        </button>
      `;
    }}).join('');
  }}

  const animEl = document.getElementById('shellBgAnimGrid');
  if (animEl) {{
    const anims = STATE.shell_bg_animated || [];
    animEl.innerHTML = anims.map((a) => {{
      const sel = a.id === sbg.animated_id;
      const customBadge = a.custom ? '<span class="custom-tag">AI</span>' : '';
      const delBtn = a.custom
        ? `<button class="custom-del" type="button" data-del-bg="${{esc(a.id)}}" aria-label="Delete ${{esc(a.label)}}" title="Delete custom animation">×</button>`
        : '';
      return `
        <div class="sbg-anim-card" role="radio" aria-checked="${{sel ? 'true' : 'false'}}" tabindex="${{sel ? '0' : '-1'}}" data-sbg-anim="${{esc(a.id)}}">
          <div class="sbg-anim-head">
            <span class="sbg-anim-title"><span class="bd-live-dot" aria-hidden="true"></span>${{esc(a.label)}} ${{customBadge}}</span>
            <span style="display:inline-flex;align-items:center;gap:4px">${{delBtn}}${{checkSvg}}</span>
          </div>
          <div class="sbg-anim-hint">${{esc(a.hint || '')}}</div>
        </div>
      `;
    }}).join('');
  }}

  const show = (id, visible) => {{
    const el = document.getElementById(id);
    if (el) el.style.display = visible ? '' : 'none';
  }};
  show('shellBgColorRow', sbg.mode === 'color');
  show('shellBgGradRow', sbg.mode === 'gradient');
  show('shellBgImageRow', sbg.mode === 'image');
  show('shellBgAnimRow', sbg.mode === 'animated');
  show('shellBgDimRow', sbg.mode === 'image' || sbg.mode === 'animated');

  const sum = document.getElementById('sumShellBg');
  if (sum) {{
    if (sbg.mode === 'color') sum.textContent = `Solid color · ${{sbg.color}}`;
    else if (sbg.mode === 'gradient') {{
      const g = (STATE.shell_bg_gradients || []).find((x) => x.id === sbg.gradient_id);
      sum.textContent = `Gradient · ${{g ? g.label : sbg.gradient_id}}`;
    }} else if (sbg.mode === 'image') {{
      sum.textContent = sbg.image_url ? `Custom image · ${{sbg.dim}}% scrim` : 'Custom image · paste URL or upload';
    }} else if (sbg.mode === 'animated') {{
      const a = (STATE.shell_bg_animated || []).find((x) => x.id === sbg.animated_id);
      sum.textContent = `Animated · ${{a ? a.label : sbg.animated_id}}`;
    }} else {{
      sum.textContent = 'Following active 60/30/10 palette';
    }}
  }}
}}

function resolvePresetTokens(preset, dark) {{
  if (!preset) return null;
  return dark
    ? {{ bg: preset.bg, surface: preset.surface, border: preset.border, text: preset.text, muted: preset.muted, accent: preset.accent, mode: 'dark' }}
    : {{ bg: preset.light_bg, surface: preset.light_surface, border: preset.light_border, text: preset.light_text, muted: preset.light_muted, accent: preset.light_accent, mode: 'light' }};
}}

const CAMPSITE_SVG_LIGHT = `<svg width="177" height="140" viewBox="0 0 177 140" fill="none" xmlns="http://www.w3.org/2000/svg"><g clip-path="url(#cm_clip_l)"><rect width="177" height="162" rx="3" fill="#FFFFFF"/><path d="M44 0H174C175.657 0 177 1.34315 177 3V151H44V0Z" fill="#FAFAFA"/><circle cx="35" cy="8" r="4" fill="#D4D4D4"/><circle cx="73" cy="40" r="4" fill="#D4D4D4"/><rect x="5" y="5" width="22" height="6" rx="1" fill="#E5E5E5"/><rect x="5" y="16" width="34" height="6" rx="1" fill="#FFFFFF" stroke="#E5E5E5"/><rect x="5" y="26" width="34" height="6" rx="1" fill="#E5E5E5"/><rect x="81" y="37" width="13" height="2" rx="1" fill="#A3A3A3"/><rect x="96" y="37" width="19" height="2" rx="1" fill="#A3A3A3"/><rect x="81" y="42" width="8" height="2" rx="1" fill="#E5E5E5"/><rect x="91" y="42" width="15" height="2" rx="1" fill="#E5E5E5"/><rect x="108" y="42" width="6" height="2" rx="1" fill="#E5E5E5"/><rect x="116" y="42" width="12" height="2" rx="1" fill="#E5E5E5"/><rect x="130" y="42" width="9" height="2" rx="1" fill="#E5E5E5"/><rect x="69" y="47" width="8" height="2" rx="1" fill="#E5E5E5"/><rect x="83" y="47" width="9" height="2" rx="1" fill="#E5E5E5"/><rect x="94" y="47" width="16" height="2" rx="1" fill="#E5E5E5"/><rect x="112" y="47" width="7" height="2" rx="1" fill="#E5E5E5"/><rect x="126" y="47" width="9" height="2" rx="1" fill="#E5E5E5"/><rect x="5" y="36" width="34" height="6" rx="1" fill="#F5F5F5"/><rect x="5" y="46" width="34" height="6" rx="1" fill="#F5F5F5"/><rect x="5" y="56" width="34" height="6" rx="1" fill="#F5F5F5"/><rect x="69" y="53" width="84" height="47" rx="4" fill="#E5E5E5"/><rect width="177" height="140" fill="url(#cm_grad_l)" fill-opacity="0.06"/></g><defs><linearGradient id="cm_grad_l" x1="88.5" y1="0" x2="88.5" y2="140" gradientUnits="userSpaceOnUse"><stop offset="0.56" stop-opacity="0"/><stop offset="1"/></linearGradient><clipPath id="cm_clip_l"><rect width="177" height="140" fill="white"/></clipPath></defs></svg>`;

const CAMPSITE_SVG_DARK = `<svg width="177" height="140" viewBox="0 0 177 140" fill="none" xmlns="http://www.w3.org/2000/svg"><g clip-path="url(#cm_clip_d)"><rect width="177" height="162" rx="3" fill="#171717"/><path d="M44 0H174C175.657 0 177 1.34315 177 3V151H44V0Z" fill="#262626"/><circle cx="35" cy="8" r="4" fill="#525252"/><circle cx="73" cy="40" r="4" fill="#525252"/><rect x="5" y="5" width="22" height="6" rx="1" fill="#404040"/><rect x="5" y="16" width="34" height="6" rx="1" fill="#171717"/><rect x="5.5" y="16.5" width="33" height="5" rx="0.5" stroke="white" stroke-opacity="0.12"/><rect x="5" y="26" width="34" height="6" rx="1" fill="#404040"/><rect x="81" y="37" width="13" height="2" rx="1" fill="#A3A3A3"/><rect x="96" y="37" width="19" height="2" rx="1" fill="#A3A3A3"/><rect x="81" y="42" width="8" height="2" rx="1" fill="#525252"/><rect x="91" y="42" width="15" height="2" rx="1" fill="#525252"/><rect x="108" y="42" width="6" height="2" rx="1" fill="#525252"/><rect x="116" y="42" width="12" height="2" rx="1" fill="#525252"/><rect x="130" y="42" width="9" height="2" rx="1" fill="#525252"/><rect x="69" y="47" width="8" height="2" rx="1" fill="#525252"/><rect x="83" y="47" width="9" height="2" rx="1" fill="#525252"/><rect x="94" y="47" width="16" height="2" rx="1" fill="#525252"/><rect x="112" y="47" width="7" height="2" rx="1" fill="#525252"/><rect x="126" y="47" width="9" height="2" rx="1" fill="#525252"/><rect x="5" y="36" width="34" height="6" rx="1" fill="#262626"/><rect x="5" y="46" width="34" height="6" rx="1" fill="#262626"/><rect x="5" y="56" width="34" height="6" rx="1" fill="#262626"/><rect x="69" y="53" width="84" height="47" rx="4" fill="#404040"/><rect width="177" height="140" fill="url(#cm_grad_d)" fill-opacity="0.32"/></g><defs><linearGradient id="cm_grad_d" x1="88.5" y1="0" x2="88.5" y2="140" gradientUnits="userSpaceOnUse"><stop offset="0.56" stop-opacity="0"/><stop offset="1"/></linearGradient><clipPath id="cm_clip_d"><rect width="177" height="140" fill="white"/></clipPath></defs></svg>`;

const CAMPSITE_SVG_SYSTEM = `<svg width="177" height="140" viewBox="0 0 177 140" fill="none" xmlns="http://www.w3.org/2000/svg"><g clip-path="url(#cm_clip_s)"><path d="M-12 -12H189L-12 140V-12Z" fill="#F5F5F5"/><mask id="cm_mask_d" style="mask-type:alpha" maskUnits="userSpaceOnUse" x="-12" y="-12" width="201" height="152"><path d="M189 -12V140H-12L189 -12Z" fill="#D9D9D9"/></mask><g mask="url(#cm_mask_d)"><path d="M174 0H3C1.34315 0 0 1.34315 0 3V159C0 160.657 1.34315 162 3 162H174C175.657 162 177 160.657 177 159V3C177 1.34315 175.657 0 174 0Z" fill="#171717"/><path d="M44 0H174C175.657 0 177 1.34315 177 3V151H44V0Z" fill="#262626"/><circle cx="35" cy="8" r="4" fill="#525252"/><circle cx="73" cy="40" r="4" fill="#525252"/><rect x="5" y="5" width="22" height="6" rx="1" fill="#404040"/><rect x="5" y="16" width="34" height="6" rx="1" fill="#171717"/><rect x="5" y="26" width="34" height="6" rx="1" fill="#404040"/><rect x="81" y="37" width="13" height="2" rx="1" fill="#A3A3A3"/><rect x="96" y="37" width="19" height="2" rx="1" fill="#A3A3A3"/><rect x="81" y="42" width="8" height="2" rx="1" fill="#525252"/><rect x="91" y="42" width="15" height="2" rx="1" fill="#525252"/><rect x="116" y="42" width="12" height="2" rx="1" fill="#525252"/><rect x="69" y="47" width="8" height="2" rx="1" fill="#525252"/><rect x="94" y="47" width="16" height="2" rx="1" fill="#525252"/><rect x="5" y="36" width="34" height="6" rx="1" fill="#262626"/><rect x="5" y="46" width="34" height="6" rx="1" fill="#262626"/><rect x="5" y="56" width="34" height="6" rx="1" fill="#262626"/><rect x="69" y="53" width="84" height="47" rx="4" fill="#404040"/></g><mask id="cm_mask_l" style="mask-type:alpha" maskUnits="userSpaceOnUse" x="-12" y="-12" width="201" height="152"><path d="M-12 -12H189L-12 140V-12Z" fill="#D9D9D9"/></mask><g mask="url(#cm_mask_l)"><path d="M0 3C0 1.34314 1.34315 0 3 0H174C175.657 0 177 1.34315 177 3V159C177 160.657 175.657 162 174 162H3C1.34315 162 0 160.657 0 159V3Z" fill="#FFFFFF"/><path d="M44 0H174C175.657 0 177 1.34315 177 3V151H44V0Z" fill="#FAFAFA"/><circle cx="35" cy="8" r="4" fill="#D4D4D4"/><circle cx="73" cy="40" r="4" fill="#D4D4D4"/><rect x="5" y="5" width="22" height="6" rx="1" fill="#E5E5E5"/><rect x="5" y="16" width="34" height="6" rx="1" fill="#FFFFFF"/><rect x="5" y="26" width="34" height="6" rx="1" fill="#E5E5E5"/><rect x="81" y="37" width="13" height="2" rx="1" fill="#A3A3A3"/><rect x="96" y="37" width="19" height="2" rx="1" fill="#A3A3A3"/><rect x="81" y="42" width="8" height="2" rx="1" fill="#E5E5E5"/><rect x="91" y="42" width="15" height="2" rx="1" fill="#E5E5E5"/><rect x="69" y="47" width="8" height="2" rx="1" fill="#E5E5E5"/><rect x="94" y="47" width="16" height="2" rx="1" fill="#E5E5E5"/><rect x="5" y="36" width="34" height="6" rx="1" fill="#F5F5F5"/><rect x="5" y="46" width="34" height="6" rx="1" fill="#F5F5F5"/><rect x="5" y="56" width="34" height="6" rx="1" fill="#F5F5F5"/><rect x="69" y="53" width="84" height="47" rx="4" fill="#E5E5E5"/></g><rect width="177" height="140" fill="url(#cm_grad_s)" fill-opacity="0.06"/></g><defs><linearGradient id="cm_grad_s" x1="88.5" y1="0" x2="88.5" y2="140" gradientUnits="userSpaceOnUse"><stop offset="0.56" stop-opacity="0"/><stop offset="1"/></linearGradient><clipPath id="cm_clip_s"><rect width="177" height="140" fill="white"/></clipPath></defs></svg>`;

function renderColorModeGrid() {{
  const grid = document.getElementById('colorModeGrid');
  if (!grid) return;
  const cur = activeColorMode();
  const svgs = {{ light: CAMPSITE_SVG_LIGHT, dark: CAMPSITE_SVG_DARK, system: CAMPSITE_SVG_SYSTEM }};
  const modes = STATE.color_modes || [
    {{ id: 'light', label: 'Light' }},
    {{ id: 'dark', label: 'Dark' }},
    {{ id: 'system', label: 'System' }},
  ];
  grid.innerHTML = modes.map((m) => {{
    const sel = m.id === cur;
    return `
      <button class="cm-card" type="button" role="radio" aria-checked="${{sel ? 'true' : 'false'}}" tabindex="${{sel ? '0' : '-1'}}" data-color-mode="${{esc(m.id)}}" data-mode="${{esc(m.id)}}">
        <span class="cm-mock" aria-hidden="true">${{svgs[m.id] || CAMPSITE_SVG_DARK}}</span>
        <span class="cm-pill-wrap">
          <span class="cm-pill">${{esc(m.label)}}</span>
          <span class="cm-bar" aria-hidden="true"></span>
        </span>
      </button>
    `;
  }}).join('');
  const sum = document.getElementById('sumColorMode');
  if (sum) {{
    const resolved = isResolvedDarkMode() ? 'Dark' : 'Light';
    sum.textContent = cur === 'system'
      ? `System (resolved: ${{resolved}}) · Websites follow prefers-color-scheme`
      : `${{resolved}} mode · Chrome & websites synced`;
  }}
}}

function renderPresetGrid() {{
  const grid = document.getElementById('presetGrid');
  if (!grid) return;
  const presets = STATE.theme_presets || [];
  const activeId = activeThemePresetId();
  const dark = isResolvedDarkMode();
  const checkSvg = '<svg class="preset-mark" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6L9 17l-5-5"/></svg>';
  let activeLabel = 'Custom';
  grid.innerHTML = presets.map((p) => {{
    const active = p.id === activeId;
    if (active) activeLabel = p.label;
    const c = resolvePresetTokens(p, dark);
    return `
      <button class="rare-card" type="button" role="radio" aria-checked="${{active ? 'true' : 'false'}}" tabindex="${{active ? '0' : '-1'}}" data-preset="${{esc(p.id)}}">
        <div class="rare-thumb" style="background:${{esc(c.bg)}};border:1px solid ${{esc(c.border)}}" aria-hidden="true">
          <div class="rare-side">
            <div class="rare-sline" style="width:70%;background:${{esc(c.accent)}}"></div>
            <div class="rare-sline" style="width:88%;background:${{esc(c.surface)}}"></div>
            <div class="rare-sline" style="width:62%;background:${{esc(c.surface)}}"></div>
          </div>
          <div class="rare-canvas" style="background:${{esc(c.surface)}};border:1px solid ${{esc(c.border)}}">
            <div class="rare-head" style="background:${{esc(c.text)}};opacity:0.86"></div>
            <div class="rare-lines">
              <div class="rare-line" style="width:92%;background:${{esc(c.muted)}};opacity:0.55"></div>
              <div class="rare-line" style="width:68%;background:${{esc(c.muted)}};opacity:0.4"></div>
            </div>
            <div class="rare-cta" style="background:${{esc(c.accent)}}"></div>
          </div>
        </div>
        <div class="rare-foot">
          <span class="rare-name">${{esc(p.label)}}</span>
          <span class="rare-meta">
            <span class="sw-stack" aria-hidden="true">
              <span class="sw-dot" style="background:${{esc(c.bg)}}"></span>
              <span class="sw-dot" style="background:${{esc(c.surface)}}"></span>
              <span class="sw-dot" style="background:${{esc(c.accent)}}"></span>
            </span>
            ${{checkSvg}}
          </span>
        </div>
      </button>
    `;
  }}).join('');
  const th = STATE.theme || {{}};
  const sum = document.getElementById('sumAppearance');
  if (sum) {{
    sum.textContent = `${{activeLabel}} (${{dark ? 'Dark' : 'Light'}}) · ${{activeShellLayout() === 'top_bar' ? 'Top Bar' : 'Left Sidebar'}} · ${{th.accent || '#ea5829'}}`;
  }}
}}

function renderShellLayoutGrid() {{
  const grid = document.getElementById('shellLayoutGrid');
  if (!grid) return;
  const cur = activeShellLayout();
  const checkSvg = '<svg class="preset-mark" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6L9 17l-5-5"/></svg>';
  const items = [
    {{
      id: 'left_sidebar',
      title: 'Left Sidebar',
      sub: 'Zen-style collapsible vertical rail with hover-edge auto-reveal & full-height viewport.',
      wire: `<div class="shell-wire"><div class="shell-rail"><div class="shell-pill acc" style="width:85%"></div><div class="shell-pill" style="width:100%"></div><div class="shell-pill" style="width:72%"></div></div><div class="shell-page"></div></div>`,
    }},
    {{
      id: 'top_bar',
      title: 'Top Bar',
      sub: 'Classic minimal horizontal tab strip and centered address bar along the top edge.',
      wire: `<div class="shell-wire top"><div class="shell-topstrip"><div class="shell-pill acc" style="width:24%"></div><div class="shell-pill" style="width:20%"></div><div class="shell-pill" style="width:36%;margin-left:auto"></div></div><div class="shell-page"></div></div>`,
    }},
  ];
  grid.innerHTML = items.map((it) => {{
    const sel = it.id === cur;
    return `
      <button class="shell-card" type="button" role="radio" aria-checked="${{sel ? 'true' : 'false'}}" tabindex="${{sel ? '0' : '-1'}}" data-shell-layout="${{it.id}}">
        ${{it.wire}}
        <div>
          <div class="shell-head"><span class="shell-title">${{it.title}}</span>${{checkSvg}}</div>
          <div class="shell-sub">${{it.sub}}</div>
        </div>
      </button>
    `;
  }}).join('');
}}

function renderBackdropGallery() {{
  const catsEl = document.getElementById('bdCatTabs');
  const gridEl = document.getElementById('bdGalleryGrid');
  if (!catsEl || !gridEl) return;
  const all = STATE.home_backdrops || [];
  const activeId = (document.getElementById('cfgHomeBackdrop') || {{}}).value || 'flat';
  const catNames = ['All'];
  for (const b of all) {{
    if (b.category && !catNames.includes(b.category)) catNames.push(b.category);
  }}
  catsEl.innerHTML = catNames.map((c) => `
    <button class="bd-cat-btn${{c === bdCatFilter ? ' active' : ''}}" type="button" data-bd-cat="${{esc(c)}}">${{esc(c)}}</button>
  `).join('');
  const filtered = bdCatFilter === 'All' ? all : all.filter((b) => b.category === bdCatFilter);
  const checkSvg = '<svg class="preset-mark" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6L9 17l-5-5"/></svg>';
  gridEl.innerHTML = filtered.map((b) => {{
    const active = b.id === activeId;
    const delBtn = b.custom
      ? `<button class="custom-del" type="button" data-del-bg="${{esc(b.id)}}" aria-label="Delete ${{esc(b.label)}}" title="Delete custom background">×</button>`
      : '';
    return `
      <div class="bd-tile${{active ? ' active' : ''}}" role="button" tabindex="0" data-home-backdrop="${{esc(b.id)}}" title="${{esc(b.hint || '')}}">
        <div class="bd-tile-info">
          <div class="bd-tile-name">${{esc(b.label)}}</div>
          <div class="bd-tile-cat">${{b.animated ? '<span class="bd-live-dot" aria-hidden="true"></span>' : ''}}<span>${{esc(b.category || 'Minimal')}}</span></div>
        </div>
        <span style="display:inline-flex;align-items:center;gap:4px">${{delBtn}}${{checkSvg}}</span>
      </div>
    `;
  }}).join('');
}}

function activeHomeWidgetsList() {{
  const raw = STATE.config && STATE.config.home && STATE.config.home.widgets;
  return Array.isArray(raw) ? raw.slice() : [];
}}

function searchVariantMiniThumb(id) {{
  if (id === 'glass') return '<span style="width:100%;height:15px;border-radius:999px;background:color-mix(in srgb,var(--text) 12%,var(--surface));border:1px solid color-mix(in srgb,var(--text) 28%,var(--border))"></span>';
  if (id === 'command') return '<span style="width:100%;height:15px;border-radius:5px;background:var(--surface);border:1px solid var(--ctrl-border);display:flex;align-items:center;justify-content:flex-end;padding:0 4px"><span style="width:8px;height:8px;border-radius:2px;background:var(--border)"></span></span>';
  if (id === 'minimal') return '<span style="width:100%;height:2px;background:var(--accent);margin-top:8px"></span>';
  if (id === 'accent_ring') return '<span style="width:100%;height:15px;border-radius:999px;background:var(--surface);border:1.5px solid var(--accent)"></span>';
  if (id === 'terminal') return '<span style="width:100%;height:15px;border-radius:3px;background:var(--bg);border:1px solid var(--ctrl-border);display:flex;align-items:center;padding:0 5px;font-family:var(--font-mono);font-size:9px;color:var(--accent)">&gt;_</span>';
  if (id === 'seek') return '<span style="width:18px;height:18px;border-radius:999px;background:var(--surface);border:1.5px solid var(--ctrl-border)"></span>';
  if (id === 'dual') return '<span style="width:100%;display:flex;align-items:center;gap:4px"><span style="flex:1;height:15px;border-radius:999px;background:var(--surface);border:1px solid var(--rule)"></span><span style="width:15px;height:15px;border-radius:999px;background:var(--accent);flex-shrink:0"></span></span>';
  return '<span style="width:100%;height:15px;border-radius:999px;background:var(--surface);border:1px solid var(--rule)"></span>';
}}

function renderSearchVariantGrid() {{
  const grid = document.getElementById('sbVariantGrid');
  if (!grid) return;
  const activeId = (document.getElementById('cfgHomeSearchVariant') || {{}}).value || 'pill';
  const checkSvg = '<svg class="preset-mark" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6L9 17l-5-5"/></svg>';
  grid.innerHTML = (STATE.home_search_variants || []).map((v) => {{
    const sel = v.id === activeId;
    return `
      <button class="sb-var-card${{sel ? ' active' : ''}}" type="button" role="radio" aria-checked="${{sel ? 'true' : 'false'}}" tabindex="${{sel ? '0' : '-1'}}" data-home-sb-var="${{esc(v.id)}}" title="${{esc(v.hint || '')}}">
        <div class="sb-var-stage" aria-hidden="true">${{searchVariantMiniThumb(v.id)}}</div>
        <div class="sb-var-head">
          <span class="sb-var-name">${{esc(v.label)}}</span>
          ${{checkSvg}}
        </div>
      </button>
    `;
  }}).join('');
}}

function renderHomeWidgetsManager() {{
  const activeEl = document.getElementById('homeActiveWidgets');
  const libEl = document.getElementById('homeWidgetsGallery');
  if (!activeEl || !libEl) return;
  const catalog = STATE.home_widgets || [];
  const active = activeHomeWidgetsList();
  if (!active.length) {{
    activeEl.innerHTML = '<div class="empty-slot">No widgets added yet — zenko://home stays pure and minimal until you add widgets below.</div>';
  }} else {{
    activeEl.innerHTML = '<div class="wg-order-list">' + active.map((id, idx) => {{
      const meta = catalog.find((w) => w.id === id) || {{ id, label: id, category: '' }};
      return `
        <div class="wg-order-item">
          <span><strong>${{esc(meta.label)}}</strong> <span class="login-user">· ${{esc(meta.category)}}</span></span>
          <div class="btn-row">
            ${{idx > 0 ? `<button class="btn" type="button" data-home-wg-move="${{esc(id)}}" data-dir="-1">Up</button>` : ''}}
            ${{idx < active.length - 1 ? `<button class="btn" type="button" data-home-wg-move="${{esc(id)}}" data-dir="1">Down</button>` : ''}}
            <button class="btn" type="button" data-home-wg-toggle="${{esc(id)}}">Remove</button>
          </div>
        </div>
      `;
    }}).join('') + '</div>';
  }}
  libEl.innerHTML = catalog.map((w) => {{
    const on = active.includes(w.id);
    const badge = w.custom ? `<span class="custom-tag">${{esc((w.author || 'Custom').slice(0, 10))}}</span>` : '';
    const delBtn = w.custom
      ? `<button class="btn" type="button" data-del-widget="${{esc(w.id)}}" title="Delete custom widget">Delete</button>`
      : '';
    return `
      <div class="wg-lib-card${{on ? ' active' : ''}}">
        <div style="min-width:0">
          <div class="wg-lib-name" style="display:flex;align-items:center;gap:6px;flex-wrap:wrap"><span>${{esc(w.label)}}</span>${{badge}}</div>
          <div class="wg-lib-cat">${{esc(w.category)}}</div>
          <div class="wg-lib-desc">${{esc(w.description)}}</div>
        </div>
        <div class="btn-row" style="flex-direction:column;align-items:flex-end;gap:6px">
          <button class="btn${{on ? ' primary' : ''}}" type="button" data-home-wg-toggle="${{esc(w.id)}}">${{on ? 'Added' : 'Add'}}</button>
          ${{delBtn}}
        </div>
      </div>
    `;
  }}).join('');
}}

if (typeof window !== 'undefined' && window.matchMedia) {{
  const mq = window.matchMedia('(prefers-color-scheme: dark)');
  const onSysChange = (ev) => {{
    systemPrefersDark = !!ev.matches;
    if (activeColorMode() === 'system') {{
      const preset = (STATE.theme_presets || []).find((p) => p.id === activeThemePresetId());
      const resolved = resolvePresetTokens(preset, systemPrefersDark);
      renderColorModeGrid();
      renderPresetGrid();
      if (resolved) saveCurrentSettings(resolved);
    }} else {{
      renderColorModeGrid();
    }}
  }};
  if (mq.addEventListener) mq.addEventListener('change', onSysChange);
}}

function activeFontObj() {{
  const id = (STATE.config && STATE.config.font_preset) || 'apple_sf';
  return (STATE.font_presets || []).find((f) => f.id === id) || (STATE.font_presets || [])[0] || null;
}}

function activeIconPackId() {{
  return (STATE.config && STATE.config.icon_pack) || 'lucide_animated';
}}

function iconAnimClass(key) {{
  if (key === 'reload' || key === 'settings') return 'zi-anim-spin';
  if (key === 'back') return 'zi-anim-nudge-l';
  if (key === 'forward') return 'zi-anim-nudge-r';
  if (key === 'search' || key === 'appearance') return 'zi-anim-tilt';
  if (key === 'bookmark' || key === 'bookmark_filled' || key === 'bookmarks' || key === 'home' || key === 'privacy') return 'zi-anim-pop';
  if (key === 'plus' || key === 'check') return 'zi-anim-scale';
  return 'zi-anim-lift';
}}

function packSvg(packId, iconKey, extraClass, sizePx) {{
  const packs = STATE.icon_svgs || {{}};
  const p = packs[packId] || packs.lucide_animated || {{ sw: '1.75', cap: 'round', join: 'round', icons: {{}} }};
  const inner = (p.icons && p.icons[iconKey]) || '';
  const cls = ['zi', iconAnimClass(iconKey), extraClass || ''].filter(Boolean).join(' ');
  const sz = sizePx ? ` width="${{sizePx}}" height="${{sizePx}}"` : '';
  return `<svg class="${{cls}}" data-zi="${{esc(iconKey)}}"${{sz}} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${{esc(p.sw || '1.75')}}" stroke-linecap="${{esc(p.cap || 'round')}}" stroke-linejoin="${{esc(p.join || 'round')}}" aria-hidden="true">${{inner}}</svg>`;
}}

function applyActiveIconPackDom(packId) {{
  const packs = STATE.icon_svgs || {{}};
  const p = packs[packId] || packs.lucide_animated;
  if (!p) return;
  document.documentElement.dataset.iconAnim = p.anim ? 'true' : 'false';
  document.querySelectorAll('svg[data-zi]').forEach((svg) => {{
    if (svg.closest('.icon-strip')) return;
    const k = svg.dataset.zi;
    if (p.icons && p.icons[k]) svg.innerHTML = p.icons[k];
    svg.setAttribute('stroke-width', p.sw || '1.75');
    svg.setAttribute('stroke-linecap', p.cap || 'round');
    svg.setAttribute('stroke-linejoin', p.join || 'round');
  }});
}}

function applyLiveFontVars(fontObj) {{
  if (!fontObj) return;
  const r = document.documentElement.style;
  if (fontObj.css_stack) r.setProperty('--font-ui', fontObj.css_stack);
  if (fontObj.display_stack) r.setProperty('--font-display', fontObj.display_stack);
  if (fontObj.mono_stack) r.setProperty('--font-mono', fontObj.mono_stack); // taste-skill-ignore: monospace font token
  if (fontObj.letter_spacing) r.setProperty('--font-tracking', fontObj.letter_spacing);
}}

function postInternal(payload) {{
  try {{
    if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.zenkoInternal) {{
      window.webkit.messageHandlers.zenkoInternal.postMessage(payload);
    }}
  }} catch (_) {{}}
}}

function setStamp(msg) {{
  const el = document.getElementById('saveToast');
  if (!el || !msg) return;
  el.textContent = msg;
  el.classList.add('show');
  if (stampTimer) clearTimeout(stampTimer);
  stampTimer = setTimeout(() => {{ el.classList.remove('show'); }}, 2400);
}}

function esc(s) {{
  return String(s || '').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');
}}

function applyLiveCssVars(t) {{
  if (!t) return;
  const r = document.documentElement.style;
  r.colorScheme = (String(t.mode || '').toLowerCase() === 'light') ? 'light' : 'dark';
  if (t.bg) r.setProperty('--bg', t.bg);
  if (t.surface) r.setProperty('--surface', t.surface);
  if (t.border) r.setProperty('--border', t.border);
  if (t.text) r.setProperty('--text', t.text);
  if (t.muted) r.setProperty('--muted', t.muted);
  if (t.accent) r.setProperty('--accent', t.accent);
}}

function renderHeaderForSection(searching, matchCount, query) {{
  const h1 = document.getElementById('pageTitle');
  const sub = document.getElementById('pageSub');
  if (searching) {{
    h1.textContent = 'Search results';
    sub.textContent = matchCount
      ? `${{matchCount}} matching setting${{matchCount === 1 ? '' : 's'}} for "${{query}}".`
      : `No settings matched "${{query}}".`;
    return;
  }}
  const cur = SECTIONS.find((s) => s.id === activeSec) || SECTIONS[0];
  h1.textContent = cur.title;
  sub.textContent = cur.sub;
}}

function renderNav() {{
  const packId = activeIconPackId();
  document.getElementById('secNav').innerHTML = SECTIONS.map((s) => `
    <button class="nav-btn ${{activeSec === s.id ? 'active' : ''}}" data-sec="${{s.id}}" type="button">
      ${{packSvg(packId, SEC_ICON_KEY[s.id] || 'general', '', 0)}}<span>${{s.label}}</span>
    </button>
  `).join('');
  for (const s of SECTIONS) {{
    const el = document.getElementById('sec-' + s.id);
    if (el) el.classList.toggle('active', s.id === activeSec);
  }}
  renderHeaderForSection(false, 0, '');
}}

function renderLivePreview(th) {{
  const host = document.getElementById('livePreview');
  if (!host) return;
  const bg = esc(th.bg || '#0a0a0b');
  const surf = esc(th.surface || '#141417');
  const bdr = esc(th.border || '#26262b');
  const txt = esc(th.text || '#f5f5f6');
  const mut = esc(th.muted || '#a1a1aa');
  const acc = esc(th.accent || '#ea5829');
  const padY = th.chrome_style === 'compact' ? '4px' : th.chrome_style === 'stealth' ? '2px' : '6px';
  const packId = activeIconPackId();
  const fontObj = activeFontObj();
  const pvFont = fontObj ? fontObj.css_stack : 'inherit';
  const pvDisp = fontObj ? fontObj.display_stack : 'inherit';
  const starSvg = `<span style="color:${{acc}};display:inline-flex">${{packSvg(packId, 'bookmark_filled', '', 11)}}</span>`;
  const sideSvg = packSvg(packId, 'sidebar', '', 11);
  const chevL = packSvg(packId, 'back', '', 10);
  const chevR = packSvg(packId, 'forward', '', 10);
  const minSvg = `<svg width="9" height="9" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" aria-hidden="true"><line x1="5" y1="12" x2="19" y2="12"/></svg>`;
  const maxSvg = `<svg width="9" height="9" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" aria-hidden="true"><rect x="5" y="5" width="14" height="14" rx="2"/></svg>`;
  const clsSvg = `<svg width="9" height="9" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>`;
  let ctrls = `<span class="pv-ctrl-min" style="color:${{mut}};display:inline-flex;gap:6px;align-items:center">${{minSvg}}${{maxSvg}}${{clsSvg}}</span>`;
  if (th.window_controls === 'macos_dots') {{
    ctrls = `<span class="pv-ctrl-dot" style="background:${{mut}}"></span><span class="pv-ctrl-dot" style="background:${{mut}}"></span><span class="pv-ctrl-dot" style="background:${{acc}}"></span>`;
  }} else if (th.window_controls === 'pill_icons') {{
    ctrls = `<span class="pv-ctrl-pill" style="background:${{surf}};border:1px solid ${{bdr}};color:${{txt}};display:inline-flex;align-items:center">${{minSvg}}</span><span class="pv-ctrl-pill" style="background:${{surf}};border:1px solid ${{bdr}};color:${{txt}};display:inline-flex;align-items:center">${{clsSvg}}</span>`;
  }}
  const isTopBar = activeShellLayout() === 'top_bar';
  const sbg = activeShellBgConfig();
  const sbgStyle = shellBgPreviewCss(sbg, th);
  const sideTint = sbg.mode === 'theme' ? bg : 'transparent';
  const bodyHtml = isTopBar
    ? `<div style="display:flex;gap:6px;margin-bottom:6px">
        <div class="pv-tab" style="background:${{surf}};border:1px solid ${{acc}};color:${{txt}};flex:0 0 84px">Settings</div>
        <div class="pv-tab" style="color:${{mut}};border:1px solid ${{bdr}};flex:0 0 84px">Start page</div>
      </div>
      <div class="pv-page" style="background:${{surf}};border:1px solid ${{bdr}};color:${{txt}};height:68px">
        <div class="pv-page-top">
          <span style="font-family:${{esc(pvDisp)}}">Zenko Browser</span>
          <span class="pv-page-meta" style="color:${{mut}}">${{esc(fontObj ? fontObj.label : 'SF Pro')}}</span>
        </div>
        <div class="pv-accent-bar" style="background:${{acc}}"></div>
      </div>`
    : `<div class="pv-body">
        <div class="pv-side" style="background:${{sideTint}}">
          <div class="pv-tab" style="background:${{surf}};border:1px solid ${{acc}};color:${{txt}}">Settings</div>
          <div class="pv-tab" style="color:${{mut}}">Start page</div>
        </div>
        <div class="pv-page" style="background:${{surf}};border:1px solid ${{bdr}};color:${{txt}}">
          <div class="pv-page-top">
            <span style="font-family:${{esc(pvDisp)}}">Zenko Browser</span>
            <span class="pv-page-meta" style="color:${{mut}}">${{esc(fontObj ? fontObj.label : 'SF Pro')}}</span>
          </div>
          <div class="pv-accent-bar" style="background:${{acc}}"></div>
        </div>
      </div>`;
  host.innerHTML = `
    <div class="preview-frame" style="${{sbgStyle}}border-color:${{bdr}};font-family:${{esc(pvFont)}}">
      <div class="pv-bar" style="padding:${{padY}} 2px">
        <span class="pv-nav" style="color:${{mut}}">
          ${{sideSvg}}${{chevL}}${{chevR}}
        </span>
        <span class="pv-url" style="background:${{surf}};border:1px solid ${{bdr}};color:${{mut}}">
          <span>zenko://home</span>${{starSvg}}
        </span>
        <span class="pv-ctrls">${{ctrls}}</span>
      </div>
      ${{bodyHtml}}
    </div>
  `;
}}

function renderFontGrid() {{
  const grid = document.getElementById('fontGrid');
  if (!grid) return;
  const activeId = (STATE.config && STATE.config.font_preset) || 'apple_sf';
  const allFonts = STATE.font_presets || [];
  const filtered = fontCatFilter === 'all' ? allFonts : allFonts.filter((f) => f.category === fontCatFilter);
  const checkSvg = '<svg class="preset-mark" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6L9 17l-5-5"/></svg>';
  grid.innerHTML = filtered.map((f, idx) => {{
    const active = f.id === activeId;
    const spanCls = (filtered.length % 2 === 1 && idx === filtered.length - 1) ? ' card-span' : '';
    const delBtn = f.custom
      ? `<button class="custom-del" type="button" data-del-font="${{esc(f.id)}}" aria-label="Delete ${{esc(f.label)}}" title="Delete custom font">×</button>`
      : '';
    return `
      <div class="font-card${{active ? ' active' : ''}}${{spanCls}}" role="button" tabindex="0" data-font="${{esc(f.id)}}" title="${{esc(f.note)}}">
        <div class="font-left">
          <span class="font-aa" style="font-family:${{esc(f.display_stack)}}" aria-hidden="true">Aa</span>
          <div style="min-width:0">
            <div class="font-name" style="font-family:${{esc(f.css_stack)}}">${{esc(f.label)}}</div>
            <div class="font-brand">${{esc(f.brand)}}</div>
          </div>
        </div>
        <span style="display:inline-flex;align-items:center;gap:4px">${{delBtn}}${{checkSvg}}</span>
      </div>
    `;
  }}).join('');
  document.querySelectorAll('#fontFilter .seg-btn').forEach((b) => {{
    b.classList.toggle('active', b.dataset.fontCat === fontCatFilter);
  }});
  const curFont = allFonts.find((f) => f.id === activeId) || allFonts[0];
  const sumFont = document.getElementById('sumFont');
  if (sumFont && curFont) sumFont.textContent = `${{curFont.label}} · ${{curFont.brand}}`;
}}

function renderIconGrid() {{
  const grid = document.getElementById('iconGrid');
  if (!grid) return;
  const activeId = activeIconPackId();
  const allPacks = STATE.icon_packs || [];
  const filtered = iconCatFilter === 'all'
    ? allPacks
    : iconCatFilter === 'minimal'
      ? allPacks.filter((p) => p.category === 'minimal' || p.category === 'luxury')
      : iconCatFilter === 'modern'
        ? allPacks.filter((p) => p.category === 'modern' || p.category === 'famous')
        : allPacks.filter((p) => p.category === iconCatFilter);
  const checkSvg = '<svg class="preset-mark" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6L9 17l-5-5"/></svg>';
  grid.innerHTML = filtered.map((p, idx) => {{
    const active = p.id === activeId;
    const spanCls = (filtered.length % 2 === 1 && idx === filtered.length - 1) ? ' card-span' : '';
    const strip = ['home', 'search', 'bookmarks', 'settings']
      .map((k) => packSvg(p.id, k, '', 17))
      .join('');
    const meta = p.animated ? `${{p.source}} · Animated` : `${{p.source}}`;
    const delBtn = p.custom
      ? `<button class="custom-del" type="button" data-del-icon-pack="${{esc(p.id)}}" aria-label="Delete ${{esc(p.label)}}" title="Delete custom icon pack">×</button>`
      : '';
    return `
      <div class="icon-card${{active ? ' active' : ''}}${{spanCls}}" role="button" tabindex="0" data-icon-pack="${{esc(p.id)}}" data-anim="${{p.animated ? 'true' : 'false'}}" title="${{esc(p.note)}}">
        <div class="icon-top">
          <div style="min-width:0">
            <div class="icon-name">${{esc(p.label)}}</div>
            <div class="icon-meta">${{esc(meta)}}</div>
          </div>
          <span style="display:inline-flex;align-items:center;gap:4px">${{delBtn}}${{checkSvg}}</span>
        </div>
        <div class="icon-strip" aria-hidden="true">${{strip}}</div>
      </div>
    `;
  }}).join('');
  document.querySelectorAll('#iconFilter .seg-btn').forEach((b) => {{
    b.classList.toggle('active', b.dataset.iconCat === iconCatFilter);
  }});
  const curPack = allPacks.find((p) => p.id === activeId) || allPacks[0];
  const sumIcons = document.getElementById('sumIcons');
  if (sumIcons && curPack) {{
    sumIcons.textContent = `${{curPack.label}} · ${{curPack.animated ? 'Hover motion' : curPack.source}}`;
  }}
}}

function applySearchFilter() {{
  const input = document.getElementById('searchSettings');
  const clearBtn = document.getElementById('searchClear');
  const emptyEl = document.getElementById('searchEmpty');
  const q = (input.value || '').trim().toLowerCase();
  clearBtn.classList.toggle('show', q.length > 0);
  document.body.classList.toggle('searching', q.length > 0);

  let totalMatches = 0;
  for (const s of SECTIONS) {{
    const secEl = document.getElementById('sec-' + s.id);
    if (!secEl) continue;
    let secMatches = 0;
    secEl.querySelectorAll('.band').forEach((band) => {{
      let bandMatches = 0;
      const rows = band.querySelectorAll('.row, .path-row');
      rows.forEach((row) => {{
        const hay = (row.dataset.search || '') + ' ' + (row.textContent || '');
        const hit = !q || hay.toLowerCase().includes(q);
        row.classList.toggle('hidden-search', Boolean(q) && !hit);
        if (hit) bandMatches++;
      }});
      band.classList.toggle('hidden-search', Boolean(q) && bandMatches === 0);
      secMatches += bandMatches;
    }});
    secEl.classList.toggle('has-matches', Boolean(q) && secMatches > 0);
    totalMatches += secMatches;
  }}

  emptyEl.classList.toggle('show', Boolean(q) && totalMatches === 0);
  renderHeaderForSection(Boolean(q), totalMatches, q);
}}

const DD_CHECK_SVG = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6L9 17l-5-5"/></svg>';

function renderDropdown(id, items, selectedId) {{
  const wrap = document.querySelector(`.dd[data-dd="${{id}}"]`);
  const input = document.getElementById(id);
  if (!wrap || !input) return;
  const list = items || [];
  const current = list.find((it) => it.id === selectedId) || list[0] || {{ id: selectedId || '', label: selectedId || '' }};
  input.value = current.id;
  const labelEl = wrap.querySelector('.dd-label');
  if (labelEl) labelEl.textContent = current.label;
  const menu = wrap.querySelector('.dd-menu');
  if (menu) {{
    menu.innerHTML = list.map((it) => `
      <button class="dd-opt" type="button" role="option" data-dd-opt="${{esc(it.id)}}" aria-selected="${{it.id === current.id ? 'true' : 'false'}}">
        <span class="dd-opt-text">${{esc(it.label)}}</span>
        ${{DD_CHECK_SVG}}
      </button>
    `).join('');
  }}
}}

function closeAllDropdowns(exceptWrap) {{
  document.querySelectorAll('.dd.open').forEach((dd) => {{
    if (dd === exceptWrap) return;
    dd.classList.remove('open', 'flip-up');
    const trig = dd.querySelector('.dd-trigger');
    if (trig) trig.setAttribute('aria-expanded', 'false');
    dd.querySelectorAll('.dd-opt.focused').forEach((o) => o.classList.remove('focused'));
  }});
}}

function openDropdown(wrap) {{
  closeAllDropdowns(wrap);
  wrap.classList.add('open');
  const trig = wrap.querySelector('.dd-trigger');
  if (trig) trig.setAttribute('aria-expanded', 'true');
  const rect = wrap.getBoundingClientRect();
  const menu = wrap.querySelector('.dd-menu');
  const estHeight = menu ? Math.min(312, menu.scrollHeight + 12) : 220;
  const spaceBelow = window.innerHeight - rect.bottom;
  const spaceAbove = rect.top;
  wrap.classList.toggle('flip-up', spaceBelow < estHeight && spaceAbove > spaceBelow);
  const activeOpt = wrap.querySelector('.dd-opt[aria-selected="true"]') || wrap.querySelector('.dd-opt');
  if (activeOpt) {{
    wrap.querySelectorAll('.dd-opt.focused').forEach((o) => o.classList.remove('focused'));
    activeOpt.classList.add('focused');
    activeOpt.scrollIntoView({{ block: 'nearest' }});
  }}
}}

function selectDropdownOption(wrap, optBtn) {{
  const id = wrap.dataset.dd;
  const val = optBtn.dataset.ddOpt;
  const input = document.getElementById(id);
  if (!input) return;
  const changed = input.value !== val;
  input.value = val;
  const labelEl = wrap.querySelector('.dd-label');
  const txtEl = optBtn.querySelector('.dd-opt-text');
  if (labelEl && txtEl) labelEl.textContent = txtEl.textContent;
  wrap.querySelectorAll('.dd-opt').forEach((o) => {{
    o.setAttribute('aria-selected', o === optBtn ? 'true' : 'false');
  }});
  closeAllDropdowns(null);
  const trig = wrap.querySelector('.dd-trigger');
  if (trig) trig.focus();
  if (changed) {{
    if (id === 'vaultAutoLock') {{
      postInternal({{ op: 'vault_set_autolock', minutes: Number(val) || 0 }});
      return;
    }}
    if (id === 'envKind' || id === 'envPolicy' || id === 'envMatch') {{
      return;
    }}
    if (id === 'cfgSearch') {{
      const curEng = (STATE.search_engines || []).find((e) => e.id === val);
      if (curEng) document.getElementById('engNote').textContent = curEng.privacy_note;
    }}
    saveCurrentSettings(null);
  }}
}}

function hydrateControls() {{
  const cfg = STATE.config || {{}};
  const th = STATE.theme || {{}};
  if (typeof STATE.custom_fonts_css === 'string') {{
    const cfEl = document.getElementById('zenkoCustomFonts');
    if (cfEl) cfEl.textContent = STATE.custom_fonts_css;
  }}
  applyLiveCssVars(th);
  applyLiveFontVars(activeFontObj());
  applyActiveIconPackDom(activeIconPackId());
  renderNav();

  document.getElementById('verPill').textContent = 'v' + (STATE.version || '{pkg_version}');

  renderDropdown('cfgSearch', STATE.search_engines || [], cfg.search_engine);
  const curEng = (STATE.search_engines || []).find((e) => e.id === cfg.search_engine);
  if (curEng) document.getElementById('engNote').textContent = curEng.privacy_note;

  document.getElementById('cfgRestore').checked = Boolean(cfg.restore_last_session);
  document.getElementById('cfgRestoreOnCrash').checked = cfg.restore_on_crash !== false;
  document.getElementById('cfgAutoOpenPinned').checked = cfg.auto_open_pinned_sites !== false;
  const savedCnt = Number(STATE.saved_session_count || 0);
  const cpHint = document.getElementById('sessionCheckpointHint');
  if (cpHint) {{
    cpHint.textContent = savedCnt > 0
      ? `${{savedCnt}} HTTP(S) tab(s) saved in crash-recovery checkpoint.`
      : 'No saved tabs in checkpoint yet — tabs auto-save continuously while browsing.';
  }}
  renderSegPills('glanceTriggerGroup', STATE.glance_triggers || [], cfg.glance_trigger || 'alt_click', (val) => {{
    STATE.config = Object.assign({{}}, STATE.config || {{}}, {{ glance_trigger: val }});
    saveCurrentSettings(null);
  }});
  const sbCfg = Object.assign({{ style: 'rounded', density: 'default', show_shield: true, show_protocol: false }}, cfg.search_bar || {{}});
  const tbCfg = Object.assign({{ style: 'pill', density: 'comfortable', pinned_columns: 0, close_on_hover: true, show_audio_badge: true }}, cfg.tabs_ui || {{}});
  document.getElementById('cfgSbShield').checked = sbCfg.show_shield !== false;
  document.getElementById('cfgSbProtocol').checked = Boolean(sbCfg.show_protocol);
  document.getElementById('cfgTabsCloseHover').checked = tbCfg.close_on_hover !== false;
  document.getElementById('cfgTabsAudio').checked = tbCfg.show_audio_badge !== false;
  renderSegPills('sbStyleGroup', STATE.search_bar_styles || [], sbCfg.style, (val) => {{
    STATE.config = Object.assign({{}}, STATE.config || {{}}, {{ search_bar: Object.assign({{}}, sbCfg, {{ style: val }}) }});
    saveCurrentSettings(null);
  }});
  renderSegPills('sbDensityGroup', STATE.search_bar_densities || [], sbCfg.density, (val) => {{
    STATE.config = Object.assign({{}}, STATE.config || {{}}, {{ search_bar: Object.assign({{}}, sbCfg, {{ density: val }}) }});
    saveCurrentSettings(null);
  }});
  renderSegPills('tabsStyleGroup', STATE.tabs_styles || [], tbCfg.style, (val) => {{
    STATE.config = Object.assign({{}}, STATE.config || {{}}, {{ tabs_ui: Object.assign({{}}, tbCfg, {{ style: val }}) }});
    saveCurrentSettings(null);
  }});
  renderSegPills('tabsDensityGroup', STATE.tabs_densities || [], tbCfg.density, (val) => {{
    STATE.config = Object.assign({{}}, STATE.config || {{}}, {{ tabs_ui: Object.assign({{}}, tbCfg, {{ density: val }}) }});
    saveCurrentSettings(null);
  }});
  renderSegPills('pinnedColsGroup', [
    {{ id: '0', label: 'Auto' }},
    {{ id: '3', label: '3' }},
    {{ id: '4', label: '4' }},
    {{ id: '5', label: '5' }},
  ], String(tbCfg.pinned_columns || 0), (val) => {{
    STATE.config = Object.assign({{}}, STATE.config || {{}}, {{ tabs_ui: Object.assign({{}}, tbCfg, {{ pinned_columns: Number(val) || 0 }}) }});
    saveCurrentSettings(null);
  }});
  const sumSt = document.getElementById('sumSearchTabs');
  if (sumSt) {{
    sumSt.textContent = `Search bar: ${{sbCfg.style}} · ${{sbCfg.density}} · Tabs: ${{tbCfg.style}} · ${{tbCfg.density}}`;
  }}
  document.getElementById('cfgWidth').value = cfg.viewport_width || 1280;
  document.getElementById('cfgHeight').value = cfg.viewport_height || 840;
  document.getElementById('sumGeneral').textContent =
    `${{curEng ? curEng.label : 'DuckDuckGo'}} · ${{cfg.viewport_width || 1280}} × ${{cfg.viewport_height || 840}} px · Crash restore ${{cfg.restore_on_crash !== false ? 'on' : 'off'}}`;

  renderColorModeGrid();
  renderPresetGrid();
  renderShellLayoutGrid();
  renderLivePreview(th);

  const accentVal = /^#[0-9a-fA-F]{{6}}$/.test(th.accent || '') ? th.accent : '#ea5829';
  document.getElementById('cfgAccentColor').value = accentVal;
  document.getElementById('cfgAccentHex').value = accentVal;

  renderFontGrid();
  renderIconGrid();

  renderDropdown('cfgChrome', STATE.chrome_styles || [], th.chrome_style);
  renderDropdown('cfgControls', STATE.window_controls || [], th.window_controls);
  document.getElementById('cfgCompactMode').checked = Boolean(cfg.compact_mode);

  const sbg = activeShellBgConfig();
  document.getElementById('cfgShellBgMode').value = sbg.mode;
  document.getElementById('cfgShellBgColor').value = sbg.color;
  if (document.activeElement !== document.getElementById('cfgShellBgColorHex')) {{
    document.getElementById('cfgShellBgColorHex').value = sbg.color;
  }}
  document.getElementById('cfgShellBgGrad').value = sbg.gradient_id;
  if (document.activeElement !== document.getElementById('cfgShellBgImageUrl')) {{
    document.getElementById('cfgShellBgImageUrl').value = sbg.image_url;
  }}
  document.getElementById('cfgShellBgAnim').value = sbg.animated_id;
  document.getElementById('cfgShellBgDim').value = String(sbg.dim);
  document.getElementById('shellBgDimVal').textContent = sbg.dim + '%';
  renderShellBgControls();

  const hc = Object.assign({{
    show_clock: true,
    clock_24h: true,
    show_date: true,
    greeting_text: '',
    show_search_bar: true,
    search_variant: 'pill',
    search_size: 'md',
    search_radius: 'full',
    search_placeholder: '',
    search_show_engine_badge: false,
    search_show_submit: true,
    show_shortcuts: true,
    shortcut_columns: 6,
    shortcut_style: 'tiles',
    widgets: [],
    widget_columns: 2,
    alignment: 'center',
    backdrop: 'flat',
    wallpaper_url: '',
    wallpaper_dim: 55,
    wallpaper_blur: 0,
  }}, cfg.home || {{}});
  document.getElementById('cfgHomeClock').checked = hc.show_clock !== false;
  document.getElementById('cfgHomeClock24').checked = hc.clock_24h !== false;
  document.getElementById('cfgHomeDate').checked = hc.show_date !== false;
  if (document.activeElement !== document.getElementById('cfgHomeGreeting')) {{
    document.getElementById('cfgHomeGreeting').value = hc.greeting_text || '';
  }}
  document.getElementById('cfgHomeSearch').checked = hc.show_search_bar !== false;
  document.getElementById('cfgHomeSearchVariant').value = hc.search_variant || 'pill';
  renderSearchVariantGrid();
  renderDropdown('cfgHomeSearchSize', STATE.home_search_sizes || [], hc.search_size || 'md');
  renderDropdown('cfgHomeSearchRadius', STATE.home_search_radii || [], hc.search_radius || 'full');
  if (document.activeElement !== document.getElementById('cfgHomeSearchPlaceholder')) {{
    document.getElementById('cfgHomeSearchPlaceholder').value = hc.search_placeholder || '';
  }}
  document.getElementById('cfgHomeSearchEngBadge').checked = Boolean(hc.search_show_engine_badge);
  document.getElementById('cfgHomeSearchSubmit').checked = hc.search_show_submit !== false;
  document.getElementById('cfgHomeShortcuts').checked = hc.show_shortcuts !== false;
  renderDropdown('cfgHomeColumns', STATE.home_columns || [], String(hc.shortcut_columns || 6));
  renderDropdown('cfgHomeStyle', STATE.home_shortcut_styles || [], hc.shortcut_style || 'tiles');
  renderDropdown('cfgHomeWidgetCols', STATE.home_widget_columns || [], String(hc.widget_columns || 2));
  renderHomeWidgetsManager();
  renderDropdown('cfgHomeAlign', STATE.home_alignments || [], hc.alignment || 'center');
  document.getElementById('cfgHomeBackdrop').value = hc.backdrop || 'flat';
  renderBackdropGallery();
  if (document.activeElement !== document.getElementById('cfgHomeWallpaperUrl')) {{
    document.getElementById('cfgHomeWallpaperUrl').value = hc.wallpaper_url || '';
  }}
  const dimVal = Math.max(0, Math.min(90, Number(hc.wallpaper_dim ?? 55)));
  document.getElementById('cfgHomeWallpaperDim').value = String(dimVal);
  document.getElementById('homeDimVal').textContent = dimVal + '%';
  const blurVal = Math.max(0, Math.min(24, Number(hc.wallpaper_blur ?? 0)));
  document.getElementById('cfgHomeWallpaperBlur').value = String(blurVal);
  document.getElementById('homeBlurVal').textContent = blurVal + 'px';
  renderHomePreview(hc, th);

  document.getElementById('cfgTrackers').checked = Boolean(cfg.block_trackers);
  renderDropdown('cfgAdblockLevel', STATE.adblock_levels || [], cfg.adblock_level || 'standard');
  document.getElementById('cfgYoutubeShield').checked = cfg.youtube_ad_shield !== false;
  document.getElementById('cfgCookieBanners').checked = cfg.cookie_banner_block !== false;
  document.getElementById('cfgStripTracking').checked = cfg.strip_tracking_params !== false;
  document.getElementById('cfgDebounce').checked = cfg.debounce_redirects !== false;
  document.getElementById('cfgHttpsFirst').checked = cfg.https_first !== false;
  document.getElementById('cfgFarbling').checked = cfg.fingerprint_farbling !== false;
  const lcdnEl = document.getElementById('cfgLocalCdn');
  if (lcdnEl) lcdnEl.checked = cfg.local_cdn_enabled !== false;
  const lcdnStripEl = document.getElementById('cfgLocalCdnStrip');
  if (lcdnStripEl) lcdnStripEl.checked = cfg.local_cdn_strip_metadata !== false;
  renderDropdown('cfgGoogleFonts', STATE.google_fonts_modes || [], cfg.google_fonts_mode || 'local_cache');
  const lcdnHint = document.getElementById('localCdnStatsHint');
  if (lcdnHint) {{
    const st = STATE.local_cdn_stats || {{}};
    const kb = Math.round((Number(st.cache_bytes || 0)) / 1024);
    const savedKb = Math.round((Number(st.bytes_saved || 0)) / 1024);
    lcdnHint.textContent = `${{st.hits || 0}} local hits (${{savedKb}} KB saved) · ${{st.cached_assets || 0}} cached assets (${{kb}} KB) · ${{st.metadata_stripped || 0}} stripped`;
  }}
  document.getElementById('cfgForgetful').value = Array.isArray(cfg.forgetful_domains) ? cfg.forgetful_domains.join(', ') : '';
  document.getElementById('cfgProxyUrl').value = String(cfg.proxy_url || '');
  document.getElementById('cfgAllowlist').value = Array.isArray(cfg.adblock_allowlist) ? cfg.adblock_allowlist.join(', ') : '';

  const cBangs = STATE.custom_bangs || [];
  const cbList = document.getElementById('customBangsList');
  if (cbList) {{
    cbList.innerHTML = cBangs.length ? cBangs.map((b) => `
      <div class="login-item">
        <div class="login-meta"><kbd>!${{esc(b.tag)}}</kbd><span><strong>${{esc(b.label)}}</strong> <span class="login-user">· ${{esc(b.query_template)}}</span></span></div>
        <button class="btn" data-del-bang="${{esc(b.tag)}}" type="button">Remove</button>
      </div>
    `).join('') : '<div class="empty-slot">No custom !bangs yet. Add one above for instant local jumps.</div>';
  }}

  const cList = document.getElementById('containersList');
  if (cList) {{
    cList.innerHTML = (STATE.containers || []).filter((c) => c.id !== 'default').map((c) => `
      <div class="login-item">
        <div class="login-meta">
          <kbd>${{esc(c.badge || 'C')}}</kbd>
          <span><strong>${{esc(c.label)}}</strong> <span class="login-user">· ${{esc(c.description)}}</span></span>
        </div>
        <div class="btn-row">
          <button class="btn" data-open-container="${{esc(c.id)}}" type="button">New tab</button>
          ${{c.ephemeral ? '' : `<button class="btn" data-clear-container="${{esc(c.id)}}" type="button">Clear jar</button>`}}
        </div>
      </div>
    `).join('');
  }}
  const customBox = document.getElementById('cfgCustomRules');
  if (customBox && document.activeElement !== customBox) {{
    customBox.value = STATE.custom_adblock_rules || '';
  }}
  const st = STATE.shield_stats || {{}};
  const blockedNow = Number(STATE.shield_blocked_count || 0);
  const metricsEl = document.getElementById('shieldMetrics');
  if (metricsEl) {{
    metricsEl.innerHTML = [
      [String(st.network_rules || 0), 'Network rules'],
      [String(st.cosmetic_rules || 0), 'Cosmetic rules'],
      [String(st.scriptlet_rules || 0), 'Scriptlets'],
      [String(blockedNow), 'Session neutralized'],
    ].map(([num, lbl]) => `<div class="shield-stat"><div class="shield-num">${{esc(num)}}</div><div class="shield-lbl">${{esc(lbl)}}</div></div>`).join('');
  }}
  const listHint = document.getElementById('shieldListHint');
  if (listHint) {{
    const cached = Number(st.cached_lists || 0);
    const totalSources = (STATE.adblock_list_sources || []).length;
    listHint.textContent = cached > 0
      ? `Built-in Rust pack + ${{cached}}/${{totalSources}} community lists cached locally (${{st.webkit_compiled_rules || 0}} WebKit DFA rules).`
      : `Built-in Rust pack active (${{st.webkit_compiled_rules || 0}} WebKit DFA rules); update uAssets & Peter Lowe lists anytime.`;
  }}
  document.getElementById('cfgRemember').checked = Boolean(cfg.remember_sessions);
  document.getElementById('cfgHistory').checked = Boolean(cfg.save_history);

  const logins = STATE.saved_logins || [];
  const envHandles = STATE.agent_env_handles || [];
  const vh = STATE.vault_health || {{}};
  const va = STATE.vault_audit || {{ chain_valid: true, entries: [] }};
  const aiAllowedCount = logins.filter((l) => Boolean(l.agent_allowed)).length;
  const autoEnvCount = envHandles.filter((h) => h.policy === 'autonomous_blind').length;
  const sec = STATE.security_posture || {{}};
  const secGrid = document.getElementById('secPostureGrid');
  if (secGrid) {{
    secGrid.innerHTML = [
      [sec.vault_aead_ok && sec.vault_perms_ok ? 'AEAD' : 'Check', 'Vault 0600'],
      [sec.third_party_cookies_blocked ? 'Blocked' : 'Off', '3P Cookies'],
      [sec.tls_strict && sec.webrtc_blocked ? 'Strict' : 'Std', 'TLS + WebRTC'],
      [sec.prompt_injection_shield && sec.ipc_peercred ? 'Active' : 'Off', 'AI + IPC Guard'],
    ].map(([num, lbl]) => `<div class="shield-stat"><div class="shield-num">${{esc(num)}}</div><div class="shield-lbl">${{esc(lbl)}}</div></div>`).join('');
  }}
  const keyModeLabel = vh.key_protection_mode === 'os_keyring'
    ? 'OS Keyring'
    : (vh.key_protection_mode === 'master_password' ? 'Argon2id' : 'File 0600');
  const vaultGrid = document.getElementById('vaultMetricsGrid');
  if (vaultGrid) {{
    vaultGrid.innerHTML = [
      [keyModeLabel, vh.vault_locked ? 'Locked' : 'Key Backend'],
      [vh.mlock_supported ? 'AEAD+mlock' : (sec.vault_aead_ok ? 'AEAD' : 'Check'), 'ChaCha20-Poly1305'],
      [String(autoEnvCount) + '/' + String(envHandles.length), 'Autonomous Env'],
      [va.chain_valid !== false ? 'Verified' : 'Check', 'SHA-256 Audit'],
    ].map(([num, lbl]) => `<div class="shield-stat"><div class="shield-num">${{esc(num)}}</div><div class="shield-lbl">${{esc(lbl)}}</div></div>`).join('');
  }}
  const sumVaultEl = document.getElementById('sumVault');
  if (sumVaultEl) {{
    sumVaultEl.textContent = `${{keyModeLabel}} · ${{logins.length}} login${{logins.length === 1 ? '' : 's'}} · ${{autoEnvCount}} autonomous env`;
  }}
  const sumEnvEl = document.getElementById('sumEnvHandles');
  if (sumEnvEl) {{
    sumEnvEl.textContent = `${{envHandles.length}} handle${{envHandles.length === 1 ? '' : 's'}} · ${{autoEnvCount}} autonomous blind`;
  }}

  const krBtn = document.getElementById('btnVaultKeyring');
  const krHint = document.getElementById('vaultKeyringHint');
  if (krBtn && krHint) {{
    const krName = vh.os_keyring_backend || 'OS Keyring';
    if (vh.key_protection_mode === 'os_keyring') {{
      krBtn.textContent = 'Active in OS Keyring';
      krBtn.disabled = true;
      krHint.textContent = `Master key sealed inside ${{krName}}; plaintext vault.key removed from disk.`;
    }} else if (vh.os_keyring_available) {{
      krBtn.textContent = 'Move Key to OS Keyring';
      krBtn.disabled = false;
      krHint.textContent = `Detected ${{krName}}. Migrate vault.key into hardware/OS keyring and zero-wipe the disk key file.`;
    }} else {{
      krBtn.textContent = 'OS Keyring Unavailable';
      krBtn.disabled = true;
      krHint.textContent = 'No desktop Secret Service or kernel keyring detected; using owner-only 0600 file key.';
    }}
  }}

  const masterCtrl = document.getElementById('vaultMasterControls');
  const masterHint = document.getElementById('vaultMasterHint');
  if (masterCtrl) {{
    if (vh.master_password_enabled && vh.vault_locked) {{
      if (masterHint) masterHint.textContent = 'Vault is currently LOCKED. Enter Master Password to derive the KEK into mlock-pinned RAM.';
      masterCtrl.innerHTML = `
        <input class="text-in" id="vaultUnlockPw" type="password" autocomplete="current-password" placeholder="Enter Master Password" aria-label="Master Password" style="flex:1;min-width:180px" />
        <button class="btn primary" id="btnVaultUnlock" type="button">Unlock Vault</button>
      `;
    }} else if (vh.master_password_enabled) {{
      if (masterHint) masterHint.textContent = 'Master Password active and UNLOCKED inside mlock-pinned RAM. Locking wipes the RAM key immediately.';
      masterCtrl.innerHTML = `
        <span class="vault-badge accent">Unlocked · mlock RAM</span>
        <div class="dd" data-dd="vaultAutoLock" style="min-width:140px">
          <input type="hidden" id="vaultAutoLock" value="${{Number(vh.auto_lock_mins || 0)}}" />
          <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Auto-lock timeout">
            <span class="dd-label"></span>
            <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
          </button>
          <div class="dd-menu" role="listbox" aria-label="Auto-lock timeout"></div>
        </div>
        <button class="btn" id="btnVaultLock" type="button">Lock Now</button>
        <button class="btn" id="btnVaultDisableMaster" type="button">Disable Master PW</button>
      `;
      renderDropdown('vaultAutoLock', [
        {{ id: '0', label: 'Auto-lock: Never' }},
        {{ id: '15', label: 'Auto-lock: 15 min' }},
        {{ id: '30', label: 'Auto-lock: 30 min' }},
        {{ id: '60', label: 'Auto-lock: 60 min' }},
      ], String(Number(vh.auto_lock_mins || 0)));
    }} else {{
      if (masterHint) masterHint.textContent = 'Optional Argon2id v1.3 (64 MiB) passphrase wrapping the Vault master key; zero-wipes vault.key on disk.';
      masterCtrl.innerHTML = `
        <input class="text-in" id="vaultNewMasterPw" type="password" autocomplete="new-password" placeholder="New Master Password (8+ chars)" aria-label="New Master Password" style="flex:1;min-width:170px" />
        <input class="text-in" id="vaultConfirmMasterPw" type="password" autocomplete="new-password" placeholder="Confirm password" aria-label="Confirm Master Password" style="flex:1;min-width:150px" />
        <button class="btn primary" id="btnVaultSetMaster" type="button">Enable Master Password</button>
      `;
    }}
  }}

  renderDropdown('envKind', [
    {{ id: 'password', label: 'Password' }},
    {{ id: 'email', label: 'Email' }},
    {{ id: 'username', label: 'Username' }},
    {{ id: 'totp', label: 'TOTP 2FA Seed' }},
    {{ id: 'api_key', label: 'API Key / Token' }},
    {{ id: 'phone', label: 'Phone' }},
    {{ id: 'address', label: 'Address' }},
    {{ id: 'custom', label: 'Custom Field' }},
  ], document.getElementById('envKind')?.value || 'password');
  renderDropdown('envPolicy', [
    {{ id: 'autonomous_blind', label: 'Autonomous AI Blind' }},
    {{ id: 'human_only', label: 'Human-Only' }},
  ], document.getElementById('envPolicy')?.value || 'autonomous_blind');
  renderDropdown('envMatch', [
    {{ id: 'base_domain', label: 'Base Domain' }},
    {{ id: 'host', label: 'Exact Host' }},
    {{ id: 'starts_with', label: 'Starts With URL' }},
    {{ id: 'exact', label: 'Exact URL' }},
  ], document.getElementById('envMatch')?.value || 'base_domain');

  const envListEl = document.getElementById('envHandlesList');
  if (envListEl) {{
    envListEl.innerHTML = envHandles.length ? `<div class="login-list">` + envHandles.map((h) => {{
      const isAuto = h.policy === 'autonomous_blind';
      const handleRef = `{{{{env:${{h.alias}}}}}}`;
      const doms = (h.allowed_origins || []).join(', ') || '(none)';
      return `
        <div class="login-item">
          <div class="login-meta">
            <span class="vault-badge accent">${{esc(handleRef)}}</span>
            <span class="vault-badge">${{esc(h.kind || 'secret')}}</span>
            <span class="login-user">${{esc(doms)}} · ${{esc(h.uri_match_mode || 'base_domain')}}${{h.use_count ? ' · ' + h.use_count + ' fills' : ''}}</span>
          </div>
          <div class="btn-row">
            <button class="btn" data-copy-env-ref="${{esc(handleRef)}}" type="button">Copy Ref</button>
            <button class="btn${{isAuto ? ' primary' : ''}}" data-toggle-env-policy="${{esc(h.alias)}}" data-env-policy-next="${{isAuto ? 'human_only' : 'autonomous_blind'}}" type="button">${{isAuto ? 'Autonomous Blind' : 'Human-Only'}}</button>
            <button class="btn" data-del-env="${{esc(h.alias)}}" type="button">Remove</button>
          </div>
        </div>
      `;
    }}).join('') + `</div>` : '<div class="empty-slot">No Agent Env handles yet. Add one above so AI agents can fill forms autonomously via <code>{{{{env:ALIAS}}}}</code> without ever seeing plaintext.</div>';
  }}

  const auditBadge = document.getElementById('vaultAuditBadge');
  if (auditBadge) {{
    const ok = va.chain_valid !== false;
    auditBadge.textContent = ok ? `SHA-256 Chain Verified (${{va.total || 0}})` : 'Chain Integrity Warning';
    auditBadge.classList.toggle('accent', ok);
  }}
  const auditEl = document.getElementById('vaultAuditList');
  if (auditEl) {{
    const entries = va.entries || [];
    auditEl.innerHTML = entries.length ? `<div class="login-list">` + entries.slice(0, 15).map((ev) => `
      <div class="audit-item">
        <div class="audit-main">
          <span class="vault-badge${{ev.outcome === 'allowed' ? ' accent' : ''}}">${{esc(ev.outcome || '')}}</span>
          <span class="vault-badge">${{esc(ev.actor || '')}}</span>
          <span><strong>${{esc(ev.op || '')}}</strong> <span class="login-user">${{esc(ev.target || '')}} · ${{esc(ev.origin || '')}}${{ev.reason ? ' · ' + ev.reason : ''}}</span></span>
        </div>
        <span class="audit-ts">${{esc(String(ev.ts || '').slice(0, 19).replace('T', ' '))}}</span>
      </div>
    `).join('') + `</div>` : '<div class="empty-slot">No Vault or Env access events recorded yet.</div>';
  }}
  document.getElementById('sumPrivacy').textContent =
    `Shield ${{cfg.block_trackers ? (cfg.adblock_level || 'standard') : 'off'}} · ${{st.network_rules || 0}} rules · Strict TLS`;

  renderSavedLoginsList();

  const nevers = STATE.never_save_domains || [];
  const neverEl = document.getElementById('neverDomainsList');
  if (neverEl) {{
    neverEl.innerHTML = nevers.length ? `<div class="login-list">` + nevers.map((d) => `
      <div class="login-item">
        <div class="login-meta"><span><strong>${{esc(d)}}</strong></span></div>
        <button class="btn" data-del-never="${{esc(d)}}" type="button">Allow again</button>
      </div>
    `).join('') + `</div>` : '<div class="empty-slot">No excluded domains.</div>';
  }}

  const memPresets = (STATE.memory_saver_presets || [
    {{ id: 'balanced', label: 'Balanced (Recommended)', note: '10 min idle sleep, 1 GB cap, BFCache on' }},
    {{ id: 'maximum', label: 'Maximum RAM Saver', note: '3 min idle sleep, 512 MB cap' }},
    {{ id: 'off', label: 'Off (Manual Sleep Only)', note: 'Manual sleep only, 2.5 GB cap' }},
  ]);
  const curMem = cfg.memory_saver_mode || 'balanced';
  renderDropdown('cfgMemorySaver', memPresets, curMem);
  const activeMem = memPresets.find((m) => m.id === curMem) || memPresets[0];
  const memNoteEl = document.getElementById('memSaverNote');
  if (memNoteEl && activeMem && activeMem.note) memNoteEl.textContent = activeMem.note;
  document.getElementById('cfgLazyRestore').checked = cfg.lazy_session_restore !== false;
  document.getElementById('cfgBfcache').checked = cfg.bfcache_enabled !== false;
  document.getElementById('cfgHoverPreconnect').checked = cfg.hover_preconnect !== false;
  const sumPerfEl = document.getElementById('sumPerf');
  if (sumPerfEl) {{
    sumPerfEl.textContent =
      `Memory Saver: ${{curMem}} · Lazy restore ${{cfg.lazy_session_restore !== false ? 'on' : 'off'}} · BFCache ${{cfg.bfcache_enabled !== false && curMem !== 'maximum' ? 'on' : 'off'}}`;
  }}

  const engines = [{{ id: 'auto', label: 'Auto (Recommended)' }}, ...(STATE.engines || [])];
  renderDropdown('cfgBackend', engines, cfg.backend || 'auto');
  document.getElementById('cfgDomainRouting').checked = Boolean(cfg.auto_domain_routing);
  document.getElementById('cfgFastHeadless').checked = Boolean(cfg.headless_fast_engine);
  document.getElementById('cfgTabSuspend').value = cfg.tab_suspend_secs ?? 60;
  document.getElementById('cfgIdleTimeout').value = cfg.idle_timeout_secs ?? 180;
  document.getElementById('cfgNoFocus').checked = Boolean(cfg.no_focus_steal);
  document.getElementById('cfgMuteGui').checked = Boolean(cfg.mute_audio_in_gui);
  document.getElementById('cfgDebug').checked = Boolean(cfg.debug_logging);
  document.getElementById('sumEngine').textContent =
    `Backend: ${{cfg.backend || 'auto'}} · Suspend ${{cfg.tab_suspend_secs ?? 60}}s · Hibernate ${{cfg.idle_timeout_secs ?? 180}}s`;

  document.getElementById('bangGrid').innerHTML = (STATE.bangs || []).map((b) =>
    `<div class="kv-row"><span class="kv-name">${{esc(b.label)}}</span><kbd>!${{esc(b.tag)}}</kbd></div>`
  ).join('');

  const p = STATE.paths || {{}};
  const genCfgEl = document.getElementById('genConfigPath');
  const genCopyBtn = document.getElementById('btnCopyConfig');
  if (genCfgEl) {{
    genCfgEl.textContent = p.config_file || '~/.zenko/zenko.toml';
    genCfgEl.title = p.config_file || '';
  }}
  if (genCopyBtn) genCopyBtn.dataset.copyPath = p.config_file || '';
  const genBangsEl = document.getElementById('genBangs');
  if (genBangsEl) {{
    genBangsEl.innerHTML = (STATE.bangs || []).slice(0, 5).map((b) =>
      `<kbd title="${{esc(b.label)}}">!${{esc(b.tag)}}</kbd>`
    ).join('') + '<button class="btn ghost" data-sec="about" type="button" style="height:26px;padding:0 6px;font-size:12px">All</button>';
  }}
  const copySvg = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>';
  document.getElementById('pathsCard').innerHTML = [
    ['Config file', p.config_file],
    ['Data directory', p.data_dir],
    ['Active profile', p.profile_dir],
    ['UNIX IPC socket (0600)', p.ipc_socket],
  ].map(([k, v]) => `
    <div class="path-row" data-search="runtime path ${{esc(k)}} ${{esc(v)}}">
      <span class="row-label">${{esc(k)}}</span>
      <span class="path-val">
        <span class="mono" title="${{esc(v)}}">${{esc(v)}}</span>
        <button class="copy-btn" data-copy-path="${{esc(v)}}" type="button" aria-label="Copy ${{esc(k)}}">${{copySvg}}</button>
      </span>
    </div>
  `).join('');

  renderFocusSection();
  applySearchFilter();
}}

function fmtDur(secs) {{
  const s = Math.max(0, Math.floor(Number(secs) || 0));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (h > 0) return `${{h}}h ${{m}}m`;
  if (m > 0) return `${{m}}m`;
  return `${{s}}s`;
}}

function renderFocusSection() {{
  const tt = STATE.time_tracker || {{}};
  const rep = tt[focusPeriod] || tt.today || {{}};
  const cats = tt.categories || [];
  const chk = document.getElementById('cfgFocusTracking');
  if (chk) chk.checked = rep.tracking_enabled !== false;

  const sessEl = document.getElementById('focusSessionStatus');
  if (sessEl) {{
    if (rep.focus_session && rep.focus_session.active && (rep.focus_remaining_secs || 0) > 0) {{
      sessEl.textContent = `${{rep.focus_session.label || 'Deep Focus'}} active — ${{fmtDur(rep.focus_remaining_secs)}} remaining.`;
    }} else {{
      sessEl.textContent = 'Start a timed focus sprint that pauses Social & Entertainment domains.';
    }}
  }}
  document.querySelectorAll('[data-focus-period]').forEach((b) => {{
    b.className = b.dataset.focusPeriod === focusPeriod ? 'btn' : 'btn ghost';
  }});
  const sortBtn = document.getElementById('btnFocusSort');
  if (sortBtn) sortBtn.textContent = focusSortAlpha ? 'Sort: A–Z' : 'Sort: Time';

  const strip = document.getElementById('focusSummaryStrip');
  if (strip) {{
    const delta = Number(rep.delta_pct || 0);
    const deltaStr = delta === 0 ? 'vs prev: 0%' : `vs prev: ${{delta > 0 ? '+' : ''}}${{delta}}%`;
    strip.innerHTML = [
      ['Active Time', fmtDur(rep.total_secs || 0), deltaStr],
      ['Productive Score', `${{rep.productive_pct || 0}}%`, `${{fmtDur(rep.productive_secs || 0)}} productive`],
      ['Sites Tracked', String(rep.active_domains || 0), focusPeriod.toUpperCase()],
    ].map(([k, v, s]) => `<div style="padding:10px 12px;border:1px solid var(--border);border-radius:10px;background:var(--bg)">
      <div style="font-size:11px;color:var(--muted)">${{esc(k)}}</div>
      <div style="font-size:19px;font-weight:700;font-variant-numeric:tabular-nums;margin:2px 0">${{esc(v)}}</div>
      <div style="font-size:11px;color:var(--muted)">${{esc(s)}}</div>
    </div>`).join('');
  }}

  const catBars = document.getElementById('focusCatBars');
  if (catBars) {{
    const list = rep.categories || [];
    catBars.innerHTML = list.length ? list.map((c) => `
      <div style="display:grid;grid-template-columns:100px 1fr 64px;align-items:center;gap:8px;font-size:12px">
        <span style="color:${{c.productive ? 'var(--text)' : 'var(--muted)'}}">${{esc(c.label)}}</span>
        <div style="height:6px;border-radius:999px;background:var(--border);overflow:hidden">
          <div style="height:100%;width:${{Math.min(100, c.share_pct || 0)}}%;background:${{c.productive ? 'var(--accent)' : 'var(--muted)'}}"></div>
        </div>
        <span style="text-align:right;font-variant-numeric:tabular-nums;color:var(--muted)">${{fmtDur(c.seconds)}}</span>
      </div>`).join('') : '<div class="row-hint">No browsing time recorded for this period yet.</div>';
  }}

  const sitesEl = document.getElementById('focusSitesList');
  if (sitesEl) {{
    let sites = (rep.top_sites || []).slice();
    if (focusSortAlpha) sites.sort((a, b) => String(a.domain).localeCompare(String(b.domain)));
    const catById = new Map(cats.map((c) => [c.id, c.label]));
    sitesEl.innerHTML = sites.length ? sites.slice(0, 8).map((s) => `
      <div style="display:grid;grid-template-columns:1fr auto auto;align-items:center;gap:10px;padding:7px 10px;border:1px solid var(--border);border-radius:9px;background:var(--bg)">
        <div>
          <div style="font-size:13px;font-weight:600">${{esc(s.domain)}}</div>
          <div style="font-size:11px;color:var(--muted)">${{fmtDur(s.seconds)}} · ${{s.share_pct || 0}}%</div>
        </div>
        <button class="btn ghost" type="button" data-focus-recat="${{esc(s.domain)}}" data-cur-cat="${{esc(s.category)}}" title="Click to recategorize site retroactively" style="height:28px;font-size:11.5px;min-width:108px">${{esc(catById.get(s.category) || s.category || 'Other')}} ↻</button>
        <button class="btn ghost" type="button" data-focus-quick-block="${{esc(s.domain)}}" style="height:28px;font-size:11.5px">Block</button>
      </div>`).join('') : '<div class="row-hint">Visit websites in normal tabs to see your Top Sites breakdown.</div>';
  }}

  const rulesEl = document.getElementById('focusRulesList');
  if (rulesEl) {{
    const rules = rep.block_rules || [];
    rulesEl.innerHTML = rules.length ? rules.map((r) => `
      <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;padding:7px 10px;border:1px solid var(--border);border-radius:9px;background:var(--bg)">
        <div>
          <span style="font-size:13px;font-weight:600">${{esc(r.domain)}}</span>
          <span style="font-size:11.5px;color:var(--muted);margin-left:8px">${{r.daily_limit_secs > 0 ? Math.round(r.daily_limit_secs / 60) + 'm/day limit' : 'Always blocked'}} · → ${{esc(r.redirect_url || 'zenko://focus')}}</span>
        </div>
        <button class="btn ghost" type="button" data-focus-del-rule="${{esc(r.domain)}}" style="height:26px;font-size:11.5px">Remove</button>
      </div>`).join('') : '<div class="row-hint">No distraction rules yet. Add any distracting domain above.</div>';
  }}
}}

let pendingSaves = 0;
let homeGreetTimer = null;

function saveCurrentSettings(themePatch) {{
  clearTimeout(homeGreetTimer);
  const nextTheme = Object.assign({{}}, STATE.theme || {{}}, themePatch || {{}}, {{
    chrome_style: document.getElementById('cfgChrome').value,
    window_controls: document.getElementById('cfgControls').value,
  }});
  const hex = (document.getElementById('cfgAccentHex').value || '').trim();
  if (/^#[0-9a-fA-F]{{6}}$/.test(hex) && !themePatch) {{
    nextTheme.accent = hex;
  }}
  const homeCfg = {{
    show_clock: document.getElementById('cfgHomeClock').checked,
    clock_24h: document.getElementById('cfgHomeClock24').checked,
    show_date: document.getElementById('cfgHomeDate').checked,
    greeting_text: (document.getElementById('cfgHomeGreeting').value || '').trim().slice(0, 80),
    show_search_bar: document.getElementById('cfgHomeSearch').checked,
    search_variant: document.getElementById('cfgHomeSearchVariant').value || 'pill',
    search_size: document.getElementById('cfgHomeSearchSize').value || 'md',
    search_radius: document.getElementById('cfgHomeSearchRadius').value || 'full',
    search_placeholder: (document.getElementById('cfgHomeSearchPlaceholder').value || '').trim().slice(0, 64),
    search_show_engine_badge: document.getElementById('cfgHomeSearchEngBadge').checked,
    search_show_submit: document.getElementById('cfgHomeSearchSubmit').checked,
    show_shortcuts: document.getElementById('cfgHomeShortcuts').checked,
    shortcut_columns: Number(document.getElementById('cfgHomeColumns').value) || 6,
    shortcut_style: document.getElementById('cfgHomeStyle').value || 'tiles',
    widgets: activeHomeWidgetsList(),
    widget_columns: Number(document.getElementById('cfgHomeWidgetCols').value) || 2,
    alignment: document.getElementById('cfgHomeAlign').value || 'center',
    backdrop: document.getElementById('cfgHomeBackdrop').value || 'flat',
    wallpaper_url: (document.getElementById('cfgHomeWallpaperUrl').value || '').trim(),
    wallpaper_dim: Math.max(0, Math.min(90, Number(document.getElementById('cfgHomeWallpaperDim').value) || 0)),
    wallpaper_blur: Math.max(0, Math.min(24, Number(document.getElementById('cfgHomeWallpaperBlur').value) || 0)),
  }};
  const shellBgCfg = {{
    mode: document.getElementById('cfgShellBgMode').value || 'theme',
    color: /^#[0-9a-fA-F]{{6}}$/.test((document.getElementById('cfgShellBgColorHex').value || '').trim())
      ? document.getElementById('cfgShellBgColorHex').value.trim()
      : (document.getElementById('cfgShellBgColor').value || '#141417'),
    gradient_id: document.getElementById('cfgShellBgGrad').value || 'obsidian_glow',
    image_url: (document.getElementById('cfgShellBgImageUrl').value || '').trim(),
    animated_id: document.getElementById('cfgShellBgAnim').value || 'aurora_drift',
    dim: Math.max(0, Math.min(90, Number(document.getElementById('cfgShellBgDim').value) || 0)),
  }};
  const curSbCfg = Object.assign({{ style: 'rounded', density: 'default', show_shield: true, show_protocol: false }}, (STATE.config && STATE.config.search_bar) || {{}});
  curSbCfg.show_shield = document.getElementById('cfgSbShield') ? document.getElementById('cfgSbShield').checked : true;
  curSbCfg.show_protocol = document.getElementById('cfgSbProtocol') ? document.getElementById('cfgSbProtocol').checked : false;
  const curTbCfg = Object.assign({{ style: 'pill', density: 'comfortable', pinned_columns: 0, close_on_hover: true, show_audio_badge: true }}, (STATE.config && STATE.config.tabs_ui) || {{}});
  curTbCfg.close_on_hover = document.getElementById('cfgTabsCloseHover') ? document.getElementById('cfgTabsCloseHover').checked : true;
  curTbCfg.show_audio_badge = document.getElementById('cfgTabsAudio') ? document.getElementById('cfgTabsAudio').checked : true;
  const patch = {{
    search_engine: document.getElementById('cfgSearch').value,
    restore_last_session: document.getElementById('cfgRestore').checked,
    restore_on_crash: document.getElementById('cfgRestoreOnCrash') ? document.getElementById('cfgRestoreOnCrash').checked : true,
    auto_open_pinned_sites: document.getElementById('cfgAutoOpenPinned') ? document.getElementById('cfgAutoOpenPinned').checked : true,
    glance_trigger: (STATE.config && STATE.config.glance_trigger) || 'alt_click',
    search_bar: curSbCfg,
    tabs_ui: curTbCfg,
    lazy_session_restore: document.getElementById('cfgLazyRestore').checked,
    memory_saver_mode: document.getElementById('cfgMemorySaver').value || 'balanced',
    bfcache_enabled: document.getElementById('cfgBfcache').checked,
    hover_preconnect: document.getElementById('cfgHoverPreconnect').checked,
    viewport_width: Number(document.getElementById('cfgWidth').value) || 1280,
    viewport_height: Number(document.getElementById('cfgHeight').value) || 840,
    block_trackers: document.getElementById('cfgTrackers').checked,
    adblock_level: document.getElementById('cfgAdblockLevel').value || 'standard',
    youtube_ad_shield: document.getElementById('cfgYoutubeShield').checked,
    cookie_banner_block: document.getElementById('cfgCookieBanners').checked,
    strip_tracking_params: document.getElementById('cfgStripTracking').checked,
    debounce_redirects: document.getElementById('cfgDebounce').checked,
    https_first: document.getElementById('cfgHttpsFirst').checked,
    fingerprint_farbling: document.getElementById('cfgFarbling').checked,
    local_cdn_enabled: document.getElementById('cfgLocalCdn') ? document.getElementById('cfgLocalCdn').checked : true,
    local_cdn_strip_metadata: document.getElementById('cfgLocalCdnStrip') ? document.getElementById('cfgLocalCdnStrip').checked : true,
    google_fonts_mode: document.getElementById('cfgGoogleFonts') ? document.getElementById('cfgGoogleFonts').value : 'local_cache',
    compact_mode: document.getElementById('cfgCompactMode').checked,
    forgetful_domains: (document.getElementById('cfgForgetful').value || '')
      .split(/[\s,]+/)
      .map((s) => s.trim().toLowerCase())
      .filter(Boolean),
    proxy_url: (document.getElementById('cfgProxyUrl').value || '').trim(),
    adblock_allowlist: (document.getElementById('cfgAllowlist').value || '')
      .split(/[\s,]+/)
      .map((s) => s.trim().toLowerCase())
      .filter(Boolean),
    remember_sessions: document.getElementById('cfgRemember').checked,
    save_history: document.getElementById('cfgHistory').checked,
    backend: document.getElementById('cfgBackend').value,
    auto_domain_routing: document.getElementById('cfgDomainRouting').checked,
    headless_fast_engine: document.getElementById('cfgFastHeadless').checked,
    tab_suspend_secs: Number(document.getElementById('cfgTabSuspend').value) || 0,
    idle_timeout_secs: Number(document.getElementById('cfgIdleTimeout').value) || 180,
    no_focus_steal: document.getElementById('cfgNoFocus').checked,
    mute_audio_in_gui: document.getElementById('cfgMuteGui').checked,
    debug_logging: document.getElementById('cfgDebug').checked,
    font_preset: (STATE.config && STATE.config.font_preset) || 'apple_sf',
    icon_pack: (STATE.config && STATE.config.icon_pack) || 'lucide_animated',
    theme_preset: activeThemePresetId(),
    color_mode: activeColorMode(),
    shell_layout: activeShellLayout(),
    shell_bg: shellBgCfg,
    home: homeCfg,
    theme: nextTheme,
  }};
  STATE.theme = nextTheme;
  STATE.config = Object.assign({{}}, STATE.config || {{}}, {{
    theme_preset: patch.theme_preset,
    color_mode: patch.color_mode,
    shell_layout: patch.shell_layout,
    shell_bg: shellBgCfg,
    search_bar: curSbCfg,
    tabs_ui: curTbCfg,
    glance_trigger: patch.glance_trigger,
    restore_on_crash: patch.restore_on_crash,
    auto_open_pinned_sites: patch.auto_open_pinned_sites,
    home: homeCfg,
  }});
  applyLiveCssVars(nextTheme);
  applyLiveFontVars(activeFontObj());
  applyActiveIconPackDom(activeIconPackId());
  renderColorModeGrid();
  renderPresetGrid();
  renderShellLayoutGrid();
  renderShellBgControls();
  renderLivePreview(nextTheme);
  renderHomePreview(homeCfg, nextTheme);
  setStamp('Saving...');
  pendingSaves += 1;
  postInternal({{ op: 'settings_save', patch }});
}}

window.__zenkoApplyAppearance = (ap) => {{
  if (!ap) return;
  if (typeof ap.custom_fonts_css === 'string') {{
    const cfEl = document.getElementById('zenkoCustomFonts');
    if (cfEl) cfEl.textContent = ap.custom_fonts_css;
  }}
  applyLiveCssVars({{
    bg: ap.bg,
    surface: ap.surface,
    border: ap.border,
    text: ap.text,
    muted: ap.muted,
    accent: ap.accent,
    mode: ap.scheme,
  }});
  if (ap.font_ui) {{
    applyLiveFontVars({{
      css_stack: ap.font_ui,
      display_stack: ap.font_display,
      mono_stack: ap.font_mono,
      letter_spacing: ap.font_tracking,
    }});
  }}
  if (ap.icon_pack) {{
    applyActiveIconPackDom(ap.icon_pack);
  }}
}};

window.__zenkoTriggerFileFallback = (target) => {{
  const id = target === 'shell' ? 'shellBgImageFile' : (target === 'font' ? 'customFontFile' : 'homeWallFile');
  const el = document.getElementById(id);
  if (el) el.click();
}};

window.__zenkoSyncState = (next) => {{
  if (!next) return;
  if (pendingSaves > 0) pendingSaves -= 1;
  STATE = next;
  if (pendingSaves === 0) {{
    hydrateControls();
  }}
  if (next.toast) setStamp(next.toast);
}};

function renderSavedLoginsList() {{
  const listEl = document.getElementById('loginsList');
  if (!listEl) return;
  const logins = STATE.saved_logins || [];
  const q = ((document.getElementById('vaultFilter') || {{}}).value || '').trim().toLowerCase();
  const filtered = q
    ? logins.filter((l) => String(l.domain || '').toLowerCase().includes(q) || String(l.username || '').toLowerCase().includes(q))
    : logins;
  if (!logins.length) {{
    listEl.innerHTML = '<div class="empty-slot">No saved logins yet. Sign in on any HTTPS site to save origin-bound credentials in Zenko Vault.</div>';
    return;
  }}
  if (!filtered.length) {{
    listEl.innerHTML = '<div class="empty-slot">No saved logins match that filter.</div>';
    return;
  }}
  const nextUriMode = (cur) => {{
    const order = ['base_domain', 'host', 'exact', 'never'];
    const idx = order.indexOf(cur || 'base_domain');
    return order[(idx + 1) % order.length];
  }};
  listEl.innerHTML = `<div class="login-list">` + filtered.map((l) => `
    <div class="login-item">
      <div class="login-meta">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/></svg>
        <span><strong>${{esc(l.domain)}}</strong> <span class="login-user">· ${{esc(l.username)}}${{l.use_count ? ' · ' + l.use_count + ' fills' : ''}}</span></span>
        <span class="vault-badge">${{esc(l.uri_match_mode || 'base_domain')}}</span>
        ${{l.has_totp ? '<span class="vault-badge accent">2FA</span>' : ''}}
      </div>
      <div class="btn-row">
        <button class="btn" data-cycle-uri="${{esc(l.id)}}" data-uri-next="${{esc(nextUriMode(l.uri_match_mode))}}" type="button" title="Cycle Bitwarden URI match rule">Match: ${{esc((l.uri_match_mode || 'base_domain').replace('_domain', ''))}}</button>
        ${{l.has_totp
          ? `<button class="btn" data-copy-totp="${{esc(l.id)}}" type="button">Copy 2FA</button>`
          : `<button class="btn" data-add-totp="${{esc(l.id)}}" type="button">+ 2FA</button>`}}
        <button class="btn${{l.agent_allowed ? ' primary' : ''}}" data-toggle-agent="${{esc(l.id)}}" data-agent-next="${{l.agent_allowed ? '0' : '1'}}" type="button">${{l.agent_allowed ? 'AI Autonomous' : 'Human-Only'}}</button>
        <button class="btn" data-del-login="${{esc(l.id)}}" type="button">Remove</button>
      </div>
    </div>
  `).join('') + `</div>`;
}}

const vaultImportInput = document.getElementById('vaultImportFile');
if (vaultImportInput) {{
  vaultImportInput.addEventListener('change', (ev) => {{
    const file = ev.target && ev.target.files && ev.target.files[0];
    if (!file) return;
    const fmt = String(file.name || '').toLowerCase().endsWith('.json') ? 'bitwarden_json' : 'csv';
    const reader = new FileReader();
    reader.onload = () => {{
      const content = typeof reader.result === 'string' ? reader.result : '';
      if (content.trim()) {{
        setStamp('Importing encrypted logins...');
        postInternal({{ op: 'vault_import_payload', format: fmt, content }});
      }}
      vaultImportInput.value = '';
    }};
    reader.readAsText(file);
  }});
}}

document.getElementById('vaultFilter').addEventListener('input', renderSavedLoginsList);
document.getElementById('btnSetDefault').addEventListener('click', () => postInternal({{ op: 'set_default_browser' }}));
document.getElementById('btnClearHistory').addEventListener('click', () => postInternal({{ op: 'clear_history' }}));
document.getElementById('btnClearCookies').addEventListener('click', () => postInternal({{ op: 'clear_cookies' }}));
document.getElementById('btnUpdateLists').addEventListener('click', () => {{
  setStamp('Updating filter lists...');
  postInternal({{ op: 'adblock_update_lists' }});
}});
document.getElementById('btnSaveRules').addEventListener('click', () => {{
  setStamp('Compiling rules...');
  postInternal({{ op: 'adblock_save_custom', rules: document.getElementById('cfgCustomRules').value || '' }});
}});
document.getElementById('btnAddBang').addEventListener('click', () => {{
  const tag = (document.getElementById('cbTag').value || '').trim();
  const label = (document.getElementById('cbLabel').value || '').trim();
  const tpl = (document.getElementById('cbTpl').value || '').trim();
  if (!tag || !tpl) return;
  postInternal({{ op: 'custom_bang_upsert', tag, label, query_template: tpl }});
  document.getElementById('cbTag').value = '';
  document.getElementById('cbLabel').value = '';
  document.getElementById('cbTpl').value = '';
}});

const searchEl = document.getElementById('searchSettings');
searchEl.addEventListener('input', applySearchFilter);
document.getElementById('searchClear').addEventListener('click', () => {{
  searchEl.value = '';
  applySearchFilter();
  searchEl.focus();
}});

function renderHomePreview(hc, th) {{
  const host = document.getElementById('homeLivePreview');
  if (!host) return;
  const bg = esc(th.bg || '#0a0a0b');
  const surf = esc(th.surface || '#141417');
  const bdr = esc(th.border || '#26262b');
  const txt = esc(th.text || '#f5f5f6');
  const mut = esc(th.muted || '#a1a1aa');
  const acc = esc(th.accent || '#ea5829');
  const isCustom = hc.backdrop === 'custom';
  const wallRow = document.getElementById('homeWallRow');
  const dimRow = document.getElementById('homeDimRow');
  const blurRow = document.getElementById('homeBlurRow');
  if (wallRow) wallRow.style.display = isCustom ? '' : 'none';
  if (dimRow) dimRow.style.display = isCustom ? '' : 'none';
  if (blurRow) blurRow.style.display = isCustom ? '' : 'none';
  const bdMeta = (STATE.home_backdrops || []).find((b) => b.id === hc.backdrop);
  const wgCount = Array.isArray(hc.widgets) ? hc.widgets.length : 0;
  const sum = document.getElementById('sumHome');
  if (sum) {{
    sum.textContent = `${{bdMeta ? bdMeta.label : (hc.backdrop || 'flat')}} · search: ${{hc.search_variant || 'pill'}} · ${{hc.shortcut_style || 'tiles'}} · ${{wgCount}} widget${{wgCount === 1 ? '' : 's'}}`;
  }}
  let bgDecor = '';
  if (hc.backdrop === 'grid') {{
    bgDecor = `background-image:linear-gradient(to right,${{bdr}} 1px,transparent 1px),linear-gradient(to bottom,${{bdr}} 1px,transparent 1px);background-size:18px 18px;`;
  }} else if (hc.backdrop === 'dots') {{
    bgDecor = `background-image:linear-gradient(${{bdr}} 1.5px,transparent 1.5px),linear-gradient(90deg,${{bdr}} 1.5px,transparent 1.5px);background-size:14px 14px;`;
  }} else if (hc.backdrop === 'glow') {{
    bgDecor = `box-shadow:inset 0 28px 46px -22px ${{acc}};`;
  }}
  const safeWallUrl = (isCustom && hc.wallpaper_url) ? String(hc.wallpaper_url).replace(/["\\\r\n]/g, '') : '';
  const blurPx = Math.max(0, Math.min(24, Number(hc.wallpaper_blur ?? 0)));
  const dimOp = isCustom && safeWallUrl ? (Math.max(0, Math.min(90, Number(hc.wallpaper_dim ?? 55))) / 100) : 0;
  const justify = hc.alignment === 'top' ? 'flex-start' : 'center';
  const greetHtml = hc.greeting_text
    ? `<div style="font-size:10px;color:${{hc.show_clock ? mut : txt}};font-weight:500">${{esc(hc.greeting_text)}}</div>`
    : '';
  const clockHtml = hc.show_clock
    ? `<div style="font-size:17px;font-weight:600;color:${{txt}};line-height:1.15;font-variant-numeric:tabular-nums">${{hc.clock_24h ? '19:42' : '7:42 PM'}}</div>`
    : '';
  const dateHtml = (hc.show_clock && hc.show_date)
    ? `<div style="font-size:9px;color:${{mut}};margin-top:2px">Wednesday, Dec 23</div>`
    : '';
  const sbVar = hc.search_variant || 'pill';
  const sbW = hc.search_size === 'sm' ? '52%' : (hc.search_size === 'lg' ? '78%' : '66%');
  const sbRad = hc.search_radius === 'sharp' ? '4px' : (hc.search_radius === 'rounded' ? '7px' : (hc.search_radius === 'soft' ? '10px' : '999px'));
  const sbPh = esc(hc.search_placeholder || 'Search or enter address');
  let searchHtml = '';
  if (hc.show_search_bar) {{
    if (sbVar === 'seek') {{
      searchHtml = `<div style="width:24px;height:24px;border-radius:999px;background:${{surf}};border:1px solid ${{bdr}};display:grid;place-items:center;font-size:9px;color:${{txt}}">○</div>`;
    }} else if (sbVar === 'dual') {{
      const sbBtn = hc.search_show_submit !== false ? `<span style="width:22px;height:22px;border-radius:${{sbRad}};background:${{acc}};flex-shrink:0"></span>` : '';
      searchHtml = `<div style="width:${{sbW}};display:flex;align-items:center;gap:5px"><div style="flex:1;height:22px;border-radius:${{sbRad}};background:${{surf}};border:1px solid ${{bdr}};display:flex;align-items:center;padding:0 9px;font-size:9px;color:${{mut}}"><span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${{sbPh}}</span></div>${{sbBtn}}</div>`;
    }} else if (sbVar === 'minimal') {{
      searchHtml = `<div style="width:${{sbW}};height:20px;border-bottom:1.5px solid ${{acc}};display:flex;align-items:center;padding:0 2px;font-size:9px;color:${{mut}}">${{sbPh}}</div>`;
    }} else {{
      const sbBorder = sbVar === 'accent_ring' ? `1.5px solid ${{acc}}` : `1px solid ${{bdr}}`;
      const sbBg = sbVar === 'terminal' ? bg : (sbVar === 'glass' ? `color-mix(in srgb,${{surf}} 68%,transparent)` : surf);
      const sbPrefix = sbVar === 'terminal' ? `<span style="color:${{acc}};margin-right:4px;font-family:var(--font-mono)">&gt;</span>` : '';
      const sbEng = hc.search_show_engine_badge ? `<span style="padding:1px 5px;border-radius:999px;background:${{bg}};border:1px solid ${{bdr}};font-size:7.5px;margin-right:5px;color:${{txt}}">DDG</span>` : '';
      const sbBtn = hc.search_show_submit !== false ? `<span style="margin-left:auto;width:14px;height:14px;border-radius:${{sbRad}};background:${{sbVar === 'accent_ring' ? acc : txt}}"></span>` : '';
      searchHtml = `<div style="width:${{sbW}};height:22px;border-radius:${{sbRad}};background:${{sbBg}};border:${{sbBorder}};display:flex;align-items:center;padding:0 5px 0 9px;font-size:9px;color:${{mut}}">${{sbPrefix}}${{sbEng}}<span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${{sbPh}}</span>${{sbBtn}}</div>`;
    }}
  }}
  const cols = Math.min(hc.shortcut_style === 'compact' ? 4 : (Number(hc.shortcut_columns) || 6), 8);
  let scHtml = '';
  if (hc.show_shortcuts) {{
    const count = Math.min(cols, 6);
    const items = Array.from({{ length: count }}, () => {{
      if (hc.shortcut_style === 'compact') {{
        return `<div style="height:18px;border-radius:6px;background:${{surf}};border:1px solid ${{bdr}}"></div>`;
      }}
      if (hc.shortcut_style === 'icon_only' || hc.shortcut_style === 'frameless') {{
        return `<div style="display:flex;flex-direction:column;align-items:center;gap:3px"><div style="width:14px;height:14px;border-radius:4px;background:${{txt}};opacity:0.82"></div>${{hc.shortcut_style === 'icon_only' ? '' : `<div style="width:16px;height:3px;border-radius:2px;background:${{bdr}}"></div>`}}</div>`;
      }}
      return `<div style="display:flex;flex-direction:column;align-items:center;gap:3px"><div style="width:22px;height:22px;border-radius:6px;background:${{surf}};border:1px solid ${{bdr}}"></div>${{hc.shortcut_style === 'minimal' ? '' : `<div style="width:18px;height:3px;border-radius:2px;background:${{bdr}}"></div>`}}</div>`;
    }}).join('');
    scHtml = `<div style="display:grid;grid-template-columns:repeat(${{count}},minmax(0,1fr));gap:6px;width:${{hc.shortcut_style === 'compact' ? '72%' : (hc.shortcut_style === 'icon_only' ? '44%' : '62%')}}">${{items}}</div>`;
  }}
  let wgPrevHtml = '';
  if (wgCount > 0) {{
    const wgCols = Math.max(1, Math.min(3, Number(hc.widget_columns) || 2));
    const shown = Math.min(wgCount, wgCols);
    const wgBoxes = Array.from({{ length: shown }}, () =>
      `<div style="height:24px;border-radius:6px;background:${{surf}};border:1px solid ${{bdr}};padding:4px 6px;display:flex;flex-direction:column;gap:3px"><div style="width:45%;height:3px;border-radius:2px;background:${{txt}};opacity:0.6"></div><div style="width:80%;height:3px;border-radius:2px;background:${{bdr}}"></div></div>`
    ).join('');
    wgPrevHtml = `<div style="display:grid;grid-template-columns:repeat(${{wgCols}},minmax(0,1fr));gap:5px;width:74%">${{wgBoxes}}</div>`;
  }}
  if (!document.getElementById('homePrevFrame')) {{
    host.innerHTML = `
      <div id="homePrevFrame" style="position:relative;height:186px;border-radius:12px;border:1px solid ${{bdr}};background-color:${{bg}};overflow:hidden;display:flex;flex-direction:column;align-items:center;justify-content:${{justify}};gap:9px;padding:16px 14px">
        <div id="homePrevWall" style="position:absolute;inset:-10px;background-size:cover;background-position:center;pointer-events:none;display:none"></div>
        <div id="homePrevScrim" style="position:absolute;inset:0;pointer-events:none;opacity:0"></div>
        <div class="bg-rb-host" id="homePrevCanvas" aria-hidden="true"></div>
        <div id="homePrevOverlay" style="position:relative;z-index:1;width:100%;display:flex;flex-direction:column;align-items:center;gap:9px;text-align:center;pointer-events:none"></div>
      </div>
    `;
  }}
  const frameEl = document.getElementById('homePrevFrame');
  const wallEl = document.getElementById('homePrevWall');
  const scrimEl = document.getElementById('homePrevScrim');
  const overEl = document.getElementById('homePrevOverlay');
  if (frameEl) {{
    frameEl.style.borderColor = th.border || '#26262b';
    frameEl.style.backgroundColor = th.bg || '#0a0a0b';
    frameEl.style.justifyContent = justify;
    frameEl.style.backgroundImage = '';
    frameEl.style.backgroundSize = '';
    frameEl.style.boxShadow = '';
    if (hc.backdrop === 'grid') {{
      frameEl.style.backgroundImage = `linear-gradient(to right,${{th.border || '#26262b'}} 1px,transparent 1px),linear-gradient(to bottom,${{th.border || '#26262b'}} 1px,transparent 1px)`;
      frameEl.style.backgroundSize = '18px 18px';
    }} else if (hc.backdrop === 'dots') {{
      frameEl.style.backgroundImage = `linear-gradient(${{th.border || '#26262b'}} 1.5px,transparent 1.5px),linear-gradient(90deg,${{th.border || '#26262b'}} 1.5px,transparent 1.5px)`;
      frameEl.style.backgroundSize = '14px 14px';
    }} else if (hc.backdrop === 'glow') {{
      frameEl.style.boxShadow = `inset 0 28px 46px -22px ${{th.accent || '#ea5829'}}`;
    }}
  }}
  if (wallEl) {{
    if (safeWallUrl) {{
      wallEl.style.display = 'block';
      wallEl.style.backgroundImage = `url("${{safeWallUrl}}")`;
      wallEl.style.filter = `blur(${{blurPx}}px)`;
    }} else {{
      wallEl.style.display = 'none';
      wallEl.style.backgroundImage = '';
    }}
  }}
  if (scrimEl) {{
    scrimEl.style.background = th.bg || '#0a0a0b';
    scrimEl.style.opacity = String(dimOp);
  }}
  if (overEl) {{
    overEl.innerHTML = `${{(greetHtml || clockHtml || dateHtml) ? `<div>${{greetHtml}}${{clockHtml}}${{dateHtml}}</div>` : ''}}${{searchHtml}}${{scHtml}}${{wgPrevHtml}}`;
  }}
  const cv = document.getElementById('homePrevCanvas');
  if (cv && window.__zenkoMountHomeBg) {{
    if (!homePrevBgCtrl) {{
      homePrevBgCtrl = window.__zenkoMountHomeBg(cv);
    }}
    const fontObj = activeFontObj();
    homePrevBgCtrl.setPalette({{
      bg: th.bg || '#0a0a0b',
      surface: th.surface || '#141417',
      border: th.border || '#26262b',
      text: th.text || '#f5f5f6',
      muted: th.muted || '#a1a1aa',
      accent: th.accent || '#ea5829',
      scheme: (String(th.mode || '').toLowerCase() === 'light') ? 'light' : 'dark',
      font_mono: (fontObj && fontObj.mono_stack) || 'ui-monospace, monospace',
    }});
    homePrevBgCtrl.setMode(activeSec === 'home' ? (hc.backdrop || 'flat') : 'flat');
  }}
}}

function renderSegPills(containerId, items, activeId, onPick) {{
  const el = document.getElementById(containerId);
  if (!el) return;
  while (el.firstChild) el.removeChild(el.firstChild);
  (items || []).forEach((it) => {{
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'seg-btn' + (String(it.id) === String(activeId) ? ' active' : '');
    btn.textContent = it.label || it.id;
    btn.setAttribute('aria-checked', String(String(it.id) === String(activeId)));
    btn.addEventListener('click', () => {{
      if (btn.classList.contains('active')) return;
      Array.from(el.children).forEach((c) => {{
        c.classList.toggle('active', c === btn);
        c.setAttribute('aria-checked', String(c === btn));
      }});
      onPick(String(it.id));
    }});
    el.appendChild(btn);
  }});
}}

[
  'cfgRestore', 'cfgRestoreOnCrash', 'cfgAutoOpenPinned', 'cfgLazyRestore', 'cfgBfcache', 'cfgHoverPreconnect',
  'cfgSbShield', 'cfgSbProtocol', 'cfgTabsCloseHover', 'cfgTabsAudio',
  'cfgWidth', 'cfgHeight', 'cfgCompactMode',
  'cfgShellBgImageUrl', 'cfgShellBgDim',
  'cfgHomeClock', 'cfgHomeClock24', 'cfgHomeDate', 'cfgHomeGreeting',
  'cfgHomeSearch', 'cfgHomeSearchPlaceholder', 'cfgHomeSearchEngBadge', 'cfgHomeSearchSubmit',
  'cfgHomeShortcuts', 'cfgHomeWallpaperUrl', 'cfgHomeWallpaperDim', 'cfgHomeWallpaperBlur',
  'cfgTrackers', 'cfgYoutubeShield', 'cfgCookieBanners', 'cfgStripTracking',
  'cfgDebounce', 'cfgHttpsFirst', 'cfgFarbling', 'cfgForgetful', 'cfgProxyUrl', 'cfgAllowlist',
  'cfgRemember', 'cfgHistory', 'cfgDomainRouting',
  'cfgFastHeadless', 'cfgTabSuspend', 'cfgIdleTimeout', 'cfgNoFocus', 'cfgMuteGui', 'cfgDebug'
].forEach((id) => {{
  const el = document.getElementById(id);
  if (el) el.addEventListener('change', () => saveCurrentSettings(null));
}});

document.getElementById('btnSessionRestoreNow')?.addEventListener('click', () => {{
  postInternal({{ op: 'session_restore_now' }});
}});
document.getElementById('btnSessionCheckpoint')?.addEventListener('click', () => {{
  postInternal({{ op: 'session_save_checkpoint' }});
}});

document.getElementById('cfgHomeGreeting').addEventListener('input', (e) => {{
  const curHome = Object.assign({{}}, (STATE.config && STATE.config.home) || {{}}, {{
    show_clock: !!document.getElementById('cfgHomeClock').checked,
    clock_24h: !!document.getElementById('cfgHomeClock24').checked,
    show_date: !!document.getElementById('cfgHomeDate').checked,
    greeting_text: (e.target.value || '').trim().slice(0, 80),
    show_search_bar: !!document.getElementById('cfgHomeSearch').checked,
    show_shortcuts: !!document.getElementById('cfgHomeShortcuts').checked,
    shortcut_columns: Number(document.getElementById('cfgHomeColumns').value) || 6,
    shortcut_style: document.getElementById('cfgHomeStyle').value || 'tiles',
    alignment: document.getElementById('cfgHomeAlign').value || 'center',
    backdrop: document.getElementById('cfgHomeBackdrop').value || 'flat',
    wallpaper_url: (document.getElementById('cfgHomeWallpaperUrl').value || '').trim(),
    wallpaper_dim: Number(document.getElementById('cfgHomeWallpaperDim').value) || 0,
    wallpaper_blur: Number(document.getElementById('cfgHomeWallpaperBlur').value) || 0,
  }});
  renderHomePreview(curHome, STATE.theme || {{}});
  clearTimeout(homeGreetTimer);
  homeGreetTimer = setTimeout(() => saveCurrentSettings(null), 260);
}});

document.getElementById('cfgHomeWallpaperDim').addEventListener('input', (e) => {{
  document.getElementById('homeDimVal').textContent = e.target.value + '%';
  const curHome = Object.assign({{}}, (STATE.config && STATE.config.home) || {{}}, {{
    backdrop: document.getElementById('cfgHomeBackdrop').value || 'flat',
    wallpaper_url: (document.getElementById('cfgHomeWallpaperUrl').value || '').trim(),
    wallpaper_dim: Number(e.target.value) || 0,
    wallpaper_blur: Number(document.getElementById('cfgHomeWallpaperBlur').value) || 0,
  }});
  renderHomePreview(curHome, STATE.theme || {{}});
}});

document.getElementById('cfgHomeWallpaperBlur').addEventListener('input', (e) => {{
  document.getElementById('homeBlurVal').textContent = e.target.value + 'px';
  const curHome = Object.assign({{}}, (STATE.config && STATE.config.home) || {{}}, {{
    backdrop: document.getElementById('cfgHomeBackdrop').value || 'flat',
    wallpaper_url: (document.getElementById('cfgHomeWallpaperUrl').value || '').trim(),
    wallpaper_dim: Number(document.getElementById('cfgHomeWallpaperDim').value) || 0,
    wallpaper_blur: Number(e.target.value) || 0,
  }});
  renderHomePreview(curHome, STATE.theme || {{}});
}});

document.getElementById('btnHomeQuickImage').addEventListener('click', () => {{
  document.getElementById('cfgHomeBackdrop').value = 'custom';
  renderBackdropGallery();
  renderHomePreview(Object.assign({{}}, (STATE.config && STATE.config.home) || {{}}, {{ backdrop: 'custom' }}), STATE.theme || {{}});
  saveCurrentSettings(null);
  const row = document.getElementById('homeWallRow');
  if (row) row.scrollIntoView({{ behavior: 'smooth', block: 'center' }});
}});
document.getElementById('btnHomeWallUpload').addEventListener('click', () => {{
  setStamp('Opening image picker...');
  postInternal({{ op: 'pick_image_file', target: 'home' }});
}});
document.getElementById('btnHomeWallApplyUrl').addEventListener('click', () => {{
  const url = (document.getElementById('cfgHomeWallpaperUrl').value || '').trim();
  if (!url) return;
  setStamp('Importing wallpaper...');
  postInternal({{ op: 'import_image_url', target: 'home', url }});
}});
document.getElementById('cfgHomeWallpaperUrl').addEventListener('keydown', (e) => {{
  if (e.key === 'Enter') {{
    e.preventDefault();
    const url = (e.target.value || '').trim();
    if (url) {{
      setStamp('Importing wallpaper...');
      postInternal({{ op: 'import_image_url', target: 'home', url }});
    }}
  }}
}});
document.getElementById('homeWallFile').addEventListener('change', (e) => {{
  const file = e.target.files && e.target.files[0];
  if (!file) return;
  if (file.size > 16 * 1024 * 1024) {{
    setStamp('Image must be under 16 MB');
    return;
  }}
  const reader = new FileReader();
  reader.onload = () => {{
    const url = String(reader.result || '');
    if (url.startsWith('data:image/')) {{
      setStamp('Saving image...');
      postInternal({{ op: 'import_image_data', target: 'home', filename: file.name || '', data_url: url }});
    }}
  }};
  reader.readAsDataURL(file);
  e.target.value = '';
}});
document.getElementById('btnHomeWallClear').addEventListener('click', () => {{
  document.getElementById('cfgHomeWallpaperUrl').value = '';
  saveCurrentSettings(null);
}});

document.getElementById('btnImportFontFile').addEventListener('click', () => {{
  setStamp('Opening font picker...');
  postInternal({{ op: 'pick_font_file' }});
}});
document.getElementById('customFontFile').addEventListener('change', (e) => {{
  const file = e.target.files && e.target.files[0];
  if (!file) return;
  if (file.size > 8 * 1024 * 1024) {{
    setStamp('Font must be under 8 MB');
    return;
  }}
  const reader = new FileReader();
  reader.onload = () => {{
    const url = String(reader.result || '');
    if (url.startsWith('data:')) {{
      setStamp('Importing font...');
      postInternal({{ op: 'import_custom_font', filename: file.name || '', data_url: url, activate: true }});
    }}
  }};
  reader.readAsDataURL(file);
  e.target.value = '';
}});
document.getElementById('btnToggleCssFont').addEventListener('click', () => {{
  document.getElementById('cssFontPanel').classList.toggle('open');
}});
document.getElementById('btnSaveCssFont').addEventListener('click', () => {{
  const label = (document.getElementById('cfLabel').value || '').trim();
  const family = (document.getElementById('cfFamily').value || '').trim();
  if (!family) {{ setStamp('Enter a font family name'); return; }}
  postInternal({{ op: 'import_custom_font', label: label || family, family_name: family, activate: true }});
  document.getElementById('cfLabel').value = '';
  document.getElementById('cfFamily').value = '';
  document.getElementById('cssFontPanel').classList.remove('open');
}});

document.getElementById('btnToggleImportIcons').addEventListener('click', () => {{
  document.getElementById('iconImportPanel').classList.toggle('open');
}});
document.getElementById('btnSaveCustomIcons').addEventListener('click', () => {{
  const raw = (document.getElementById('ciJson').value || '').trim();
  if (!raw) return;
  try {{
    const pack = JSON.parse(raw);
    postInternal({{ op: 'import_custom_icon_pack', pack, activate: true }});
    document.getElementById('ciJson').value = '';
    document.getElementById('iconImportPanel').classList.remove('open');
  }} catch (_) {{
    setStamp('Invalid icon pack JSON');
  }}
}});

document.getElementById('btnToggleShellAnimImport').addEventListener('click', () => {{
  document.getElementById('shellAnimImportPanel').classList.toggle('open');
}});
document.getElementById('btnSaveShellAnim').addEventListener('click', () => {{
  const raw = (document.getElementById('cbgShellJson').value || '').trim();
  if (!raw) return;
  try {{
    const bg = JSON.parse(raw);
    if (!bg.target) bg.target = 'shell';
    postInternal({{ op: 'import_custom_background', background: bg, activate: true }});
    document.getElementById('cbgShellJson').value = '';
    document.getElementById('shellAnimImportPanel').classList.remove('open');
  }} catch (_) {{
    setStamp('Invalid animation JSON');
  }}
}});

document.getElementById('btnToggleHomeBgImport').addEventListener('click', () => {{
  document.getElementById('homeBgImportPanel').classList.toggle('open');
}});
document.getElementById('btnSaveHomeBg').addEventListener('click', () => {{
  const raw = (document.getElementById('cbgHomeJson').value || '').trim();
  if (!raw) return;
  try {{
    const bg = JSON.parse(raw);
    if (!bg.target) bg.target = 'home';
    postInternal({{ op: 'import_custom_background', background: bg, activate: true }});
    document.getElementById('cbgHomeJson').value = '';
    document.getElementById('homeBgImportPanel').classList.remove('open');
  }} catch (_) {{
    setStamp('Invalid background JSON');
  }}
}});

document.getElementById('btnToggleWidgetImport').addEventListener('click', () => {{
  document.getElementById('widgetImportPanel').classList.toggle('open');
}});
document.getElementById('btnSaveCustomWidget').addEventListener('click', () => {{
  const raw = (document.getElementById('cwJson').value || '').trim();
  if (!raw) return;
  try {{
    const widget = JSON.parse(raw);
    postInternal({{ op: 'upsert_custom_widget', widget, enable: true }});
    document.getElementById('cwJson').value = '';
    document.getElementById('widgetImportPanel').classList.remove('open');
  }} catch (_) {{
    setStamp('Invalid widget JSON');
  }}
}});
document.getElementById('cfgHomeSearchPlaceholder').addEventListener('input', (e) => {{
  const curHome = Object.assign({{}}, (STATE.config && STATE.config.home) || {{}}, {{
    search_placeholder: (e.target.value || '').trim().slice(0, 64),
  }});
  renderHomePreview(curHome, STATE.theme || {{}});
  clearTimeout(homeGreetTimer);
  homeGreetTimer = setTimeout(() => saveCurrentSettings(null), 260);
}});

document.getElementById('btnHomeReset').addEventListener('click', () => {{
  document.getElementById('cfgHomeClock').checked = true;
  document.getElementById('cfgHomeClock24').checked = true;
  document.getElementById('cfgHomeDate').checked = true;
  document.getElementById('cfgHomeGreeting').value = '';
  document.getElementById('cfgHomeSearch').checked = true;
  document.getElementById('cfgHomeSearchVariant').value = 'pill';
  renderSearchVariantGrid();
  renderDropdown('cfgHomeSearchSize', STATE.home_search_sizes || [], 'md');
  renderDropdown('cfgHomeSearchRadius', STATE.home_search_radii || [], 'full');
  document.getElementById('cfgHomeSearchPlaceholder').value = '';
  document.getElementById('cfgHomeSearchEngBadge').checked = false;
  document.getElementById('cfgHomeSearchSubmit').checked = true;
  document.getElementById('cfgHomeShortcuts').checked = true;
  renderDropdown('cfgHomeColumns', STATE.home_columns || [], '6');
  renderDropdown('cfgHomeStyle', STATE.home_shortcut_styles || [], 'tiles');
  renderDropdown('cfgHomeWidgetCols', STATE.home_widget_columns || [], '2');
  STATE.config = Object.assign({{}}, STATE.config || {{}}, {{
    home: Object.assign({{}}, (STATE.config && STATE.config.home) || {{}}, {{ widgets: [] }}),
  }});
  renderHomeWidgetsManager();
  renderDropdown('cfgHomeAlign', STATE.home_alignments || [], 'center');
  document.getElementById('cfgHomeBackdrop').value = 'flat';
  bdCatFilter = 'All';
  renderBackdropGallery();
  document.getElementById('cfgHomeWallpaperUrl').value = '';
  document.getElementById('cfgHomeWallpaperDim').value = '55';
  document.getElementById('homeDimVal').textContent = '55%';
  document.getElementById('cfgHomeWallpaperBlur').value = '0';
  document.getElementById('homeBlurVal').textContent = '0px';
  saveCurrentSettings(null);
}});

document.getElementById('cfgAccentColor').addEventListener('input', (e) => {{
  document.getElementById('cfgAccentHex').value = e.target.value;
  saveCurrentSettings({{ accent: e.target.value }});
}});
document.getElementById('cfgAccentHex').addEventListener('change', (e) => {{
  const v = e.target.value.trim();
  if (/^#[0-9a-fA-F]{{6}}$/.test(v)) {{
    document.getElementById('cfgAccentColor').value = v;
    saveCurrentSettings({{ accent: v }});
  }}
}});

document.getElementById('cfgShellBgColor').addEventListener('input', (e) => {{
  document.getElementById('cfgShellBgColorHex').value = e.target.value;
  document.getElementById('cfgShellBgMode').value = 'color';
  saveCurrentSettings(null);
}});
document.getElementById('cfgShellBgColorHex').addEventListener('change', (e) => {{
  const v = e.target.value.trim();
  if (/^#[0-9a-fA-F]{{6}}$/.test(v)) {{
    document.getElementById('cfgShellBgColor').value = v;
    document.getElementById('cfgShellBgMode').value = 'color';
    saveCurrentSettings(null);
  }}
}});
document.getElementById('cfgShellBgDim').addEventListener('input', (e) => {{
  document.getElementById('shellBgDimVal').textContent = e.target.value + '%';
  STATE.config = Object.assign({{}}, STATE.config || {{}}, {{
    shell_bg: Object.assign(activeShellBgConfig(), {{ dim: Number(e.target.value) || 0 }}),
  }});
  renderLivePreview(STATE.theme || {{}});
}});
document.getElementById('btnShellBgUpload').addEventListener('click', () => {{
  setStamp('Opening image picker...');
  postInternal({{ op: 'pick_image_file', target: 'shell' }});
}});
document.getElementById('btnShellBgApplyUrl').addEventListener('click', () => {{
  const url = (document.getElementById('cfgShellBgImageUrl').value || '').trim();
  if (!url) return;
  setStamp('Importing shell image...');
  postInternal({{ op: 'import_image_url', target: 'shell', url }});
}});
document.getElementById('cfgShellBgImageUrl').addEventListener('keydown', (e) => {{
  if (e.key === 'Enter') {{
    e.preventDefault();
    const url = (e.target.value || '').trim();
    if (url) {{
      setStamp('Importing shell image...');
      postInternal({{ op: 'import_image_url', target: 'shell', url }});
    }}
  }}
}});
document.getElementById('shellBgImageFile').addEventListener('change', (e) => {{
  const file = e.target.files && e.target.files[0];
  if (!file) return;
  if (file.size > 16 * 1024 * 1024) {{
    setStamp('Image must be under 16 MB');
    return;
  }}
  const reader = new FileReader();
  reader.onload = () => {{
    const url = String(reader.result || '');
    if (url.startsWith('data:image/')) {{
      setStamp('Saving image...');
      postInternal({{ op: 'import_image_data', target: 'shell', filename: file.name || '', data_url: url }});
    }}
  }};
  reader.readAsDataURL(file);
  e.target.value = '';
}});
document.getElementById('btnShellBgClear').addEventListener('click', () => {{
  document.getElementById('cfgShellBgImageUrl').value = '';
  saveCurrentSettings(null);
}});

window.addEventListener('resize', () => closeAllDropdowns(null));

document.addEventListener('click', (e) => {{
  const ddTrig = e.target.closest('.dd-trigger');
  if (ddTrig) {{
    const wrap = ddTrig.closest('.dd');
    if (wrap) {{
      if (wrap.classList.contains('open')) closeAllDropdowns(null);
      else openDropdown(wrap);
    }}
    return;
  }}

  const ddOpt = e.target.closest('.dd-opt');
  if (ddOpt) {{
    const wrap = ddOpt.closest('.dd');
    if (wrap) selectDropdownOption(wrap, ddOpt);
    return;
  }}

  if (!e.target.closest('.dd')) {{
    closeAllDropdowns(null);
  }}

  const navBtn = e.target.closest('[data-sec]');
  if (navBtn) {{
    activeSec = navBtn.dataset.sec;
    if (searchEl.value) {{
      searchEl.value = '';
      applySearchFilter();
    }}
    renderNav();
    if (homePrevBgCtrl) {{
      homePrevBgCtrl.setMode(activeSec === 'home' ? (document.getElementById('cfgHomeBackdrop').value || 'flat') : 'flat');
    }}
    return;
  }}

  const modeBtn = e.target.closest('[data-color-mode]');
  if (modeBtn) {{
    const nextMode = modeBtn.dataset.colorMode || 'dark';
    STATE.config = Object.assign({{}}, STATE.config || {{}}, {{ color_mode: nextMode }});
    const dark = isResolvedDarkMode();
    const preset = (STATE.theme_presets || []).find((p) => p.id === activeThemePresetId());
    const resolved = resolvePresetTokens(preset, dark);
    if (resolved) {{
      document.getElementById('cfgAccentColor').value = resolved.accent;
      document.getElementById('cfgAccentHex').value = resolved.accent;
      saveCurrentSettings(resolved);
    }} else {{
      saveCurrentSettings({{ mode: dark ? 'dark' : 'light' }});
    }}
    return;
  }}

  const presetBtn = e.target.closest('[data-preset]');
  if (presetBtn) {{
    const found = (STATE.theme_presets || []).find((p) => p.id === presetBtn.dataset.preset);
    if (found) {{
      STATE.config = Object.assign({{}}, STATE.config || {{}}, {{ theme_preset: found.id }});
      const resolved = resolvePresetTokens(found, isResolvedDarkMode());
      if (resolved) {{
        document.getElementById('cfgAccentColor').value = resolved.accent;
        document.getElementById('cfgAccentHex').value = resolved.accent;
        saveCurrentSettings(resolved);
      }}
    }}
    return;
  }}

  const shellBtn = e.target.closest('[data-shell-layout]');
  if (shellBtn) {{
    const nextLayout = shellBtn.dataset.shellLayout === 'top_bar' ? 'top_bar' : 'left_sidebar';
    STATE.config = Object.assign({{}}, STATE.config || {{}}, {{ shell_layout: nextLayout }});
    renderShellLayoutGrid();
    renderLivePreview(STATE.theme || {{}});
    saveCurrentSettings(null);
    return;
  }}

  const sbgModeBtn = e.target.closest('[data-sbg-mode]');
  if (sbgModeBtn) {{
    document.getElementById('cfgShellBgMode').value = sbgModeBtn.dataset.sbgMode || 'theme';
    saveCurrentSettings(null);
    return;
  }}

  const sbgColorBtn = e.target.closest('[data-sbg-color]');
  if (sbgColorBtn) {{
    const hex = sbgColorBtn.dataset.sbgColor || '#141417';
    document.getElementById('cfgShellBgColor').value = hex;
    document.getElementById('cfgShellBgColorHex').value = hex;
    document.getElementById('cfgShellBgMode').value = 'color';
    saveCurrentSettings(null);
    return;
  }}

  const sbgGradBtn = e.target.closest('[data-sbg-grad]');
  if (sbgGradBtn) {{
    document.getElementById('cfgShellBgGrad').value = sbgGradBtn.dataset.sbgGrad || 'obsidian_glow';
    document.getElementById('cfgShellBgMode').value = 'gradient';
    saveCurrentSettings(null);
    return;
  }}

  const delFont = e.target.closest('[data-del-font]');
  if (delFont) {{
    e.stopPropagation();
    postInternal({{ op: 'delete_custom_font', id: delFont.dataset.delFont }});
    return;
  }}

  const delIconPack = e.target.closest('[data-del-icon-pack]');
  if (delIconPack) {{
    e.stopPropagation();
    postInternal({{ op: 'delete_custom_icon_pack', id: delIconPack.dataset.delIconPack }});
    return;
  }}

  const delBg = e.target.closest('[data-del-bg]');
  if (delBg) {{
    e.stopPropagation();
    postInternal({{ op: 'delete_custom_background', id: delBg.dataset.delBg }});
    return;
  }}

  const delWidget = e.target.closest('[data-del-widget]');
  if (delWidget) {{
    e.stopPropagation();
    postInternal({{ op: 'delete_custom_widget', id: delWidget.dataset.delWidget }});
    return;
  }}

  const sbgAnimBtn = e.target.closest('[data-sbg-anim]');
  if (sbgAnimBtn) {{
    document.getElementById('cfgShellBgAnim').value = sbgAnimBtn.dataset.sbgAnim || 'aurora_drift';
    document.getElementById('cfgShellBgMode').value = 'animated';
    saveCurrentSettings(null);
    return;
  }}

  const bdCatBtn = e.target.closest('[data-bd-cat]');
  if (bdCatBtn) {{
    bdCatFilter = bdCatBtn.dataset.bdCat || 'All';
    renderBackdropGallery();
    return;
  }}

  const bdTile = e.target.closest('[data-home-backdrop]');
  if (bdTile) {{
    const nextBd = bdTile.dataset.homeBackdrop || 'flat';
    document.getElementById('cfgHomeBackdrop').value = nextBd;
    renderBackdropGallery();
    saveCurrentSettings(null);
    return;
  }}

  const sbVarBtn = e.target.closest('[data-home-sb-var]');
  if (sbVarBtn) {{
    document.getElementById('cfgHomeSearchVariant').value = sbVarBtn.dataset.homeSbVar || 'pill';
    renderSearchVariantGrid();
    saveCurrentSettings(null);
    return;
  }}

  const wgToggleBtn = e.target.closest('[data-home-wg-toggle]');
  if (wgToggleBtn) {{
    const wid = wgToggleBtn.dataset.homeWgToggle;
    const cur = activeHomeWidgetsList();
    const idx = cur.indexOf(wid);
    if (idx >= 0) cur.splice(idx, 1);
    else cur.push(wid);
    STATE.config = Object.assign({{}}, STATE.config || {{}}, {{
      home: Object.assign({{}}, (STATE.config && STATE.config.home) || {{}}, {{ widgets: cur }}),
    }});
    renderHomeWidgetsManager();
    saveCurrentSettings(null);
    return;
  }}

  const wgMoveBtn = e.target.closest('[data-home-wg-move]');
  if (wgMoveBtn) {{
    const wid = wgMoveBtn.dataset.homeWgMove;
    const dir = Number(wgMoveBtn.dataset.dir) || 0;
    const cur = activeHomeWidgetsList();
    const idx = cur.indexOf(wid);
    const dst = idx + dir;
    if (idx >= 0 && dst >= 0 && dst < cur.length) {{
      [cur[idx], cur[dst]] = [cur[dst], cur[idx]];
      STATE.config = Object.assign({{}}, STATE.config || {{}}, {{
        home: Object.assign({{}}, (STATE.config && STATE.config.home) || {{}}, {{ widgets: cur }}),
      }});
      renderHomeWidgetsManager();
      saveCurrentSettings(null);
    }}
    return;
  }}

  const fontCatBtn = e.target.closest('[data-font-cat]');
  if (fontCatBtn) {{
    fontCatFilter = fontCatBtn.dataset.fontCat || 'all';
    renderFontGrid();
    return;
  }}

  const fontBtn = e.target.closest('[data-font]');
  if (fontBtn) {{
    STATE.config = Object.assign({{}}, STATE.config || {{}}, {{ font_preset: fontBtn.dataset.font }});
    applyLiveFontVars(activeFontObj());
    renderFontGrid();
    saveCurrentSettings(null);
    return;
  }}

  const iconCatBtn = e.target.closest('[data-icon-cat]');
  if (iconCatBtn) {{
    iconCatFilter = iconCatBtn.dataset.iconCat || 'all';
    renderIconGrid();
    return;
  }}

  const iconBtn = e.target.closest('[data-icon-pack]');
  if (iconBtn) {{
    STATE.config = Object.assign({{}}, STATE.config || {{}}, {{ icon_pack: iconBtn.dataset.iconPack }});
    applyActiveIconPackDom(activeIconPackId());
    renderNav();
    renderIconGrid();
    saveCurrentSettings(null);
    return;
  }}

  const toggleAgent = e.target.closest('[data-toggle-agent]');
  if (toggleAgent) {{
    postInternal({{
      op: 'vault_toggle_agent',
      id: toggleAgent.dataset.toggleAgent,
      allowed: toggleAgent.dataset.agentNext === '1',
    }});
    return;
  }}

  const delNever = e.target.closest('[data-del-never]');
  if (delNever) {{
    postInternal({{ op: 'vault_remove_never', domain: delNever.dataset.delNever }});
    return;
  }}

  if (e.target.closest('#btnGenPw')) {{
    postInternal({{ op: 'vault_gen_password' }});
    return;
  }}

  if (e.target.closest('#btnVaultKeyring')) {{
    postInternal({{ op: 'vault_enable_keyring' }});
    return;
  }}

  if (e.target.closest('#btnVaultSetMaster')) {{
    const p1 = (document.getElementById('vaultNewMasterPw')?.value || '');
    const p2 = (document.getElementById('vaultConfirmMasterPw')?.value || '');
    if (p1.length < 8) {{ setStamp('Master password must be at least 8 characters'); return; }}
    if (p1 !== p2) {{ setStamp('Master passwords do not match'); return; }}
    postInternal({{ op: 'vault_set_master_pw', password: p1 }});
    if (document.getElementById('vaultNewMasterPw')) document.getElementById('vaultNewMasterPw').value = '';
    if (document.getElementById('vaultConfirmMasterPw')) document.getElementById('vaultConfirmMasterPw').value = '';
    return;
  }}

  if (e.target.closest('#btnVaultUnlock')) {{
    const pw = (document.getElementById('vaultUnlockPw')?.value || '');
    if (!pw) return;
    postInternal({{ op: 'vault_unlock', password: pw }});
    if (document.getElementById('vaultUnlockPw')) document.getElementById('vaultUnlockPw').value = '';
    return;
  }}

  if (e.target.closest('#btnVaultLock')) {{
    postInternal({{ op: 'vault_lock' }});
    return;
  }}

  if (e.target.closest('#btnVaultDisableMaster')) {{
    const curPw = window.prompt('Enter your current Master Password to disable Master Password lock:');
    if (curPw) {{
      postInternal({{ op: 'vault_disable_master_pw', password: curPw }});
    }}
    return;
  }}

  if (e.target.closest('#btnSaveEnv')) {{
    const alias = (document.getElementById('envAlias')?.value || '').trim();
    const kind = (document.getElementById('envKind')?.value || 'password').trim();
    const policy = (document.getElementById('envPolicy')?.value || 'autonomous_blind').trim();
    const uri_match_mode = (document.getElementById('envMatch')?.value || 'base_domain').trim();
    const domainsRaw = (document.getElementById('envDomains')?.value || '').trim();
    const secret = (document.getElementById('envSecret')?.value || '');
    const mask_in_screenshots = Boolean(document.getElementById('envMaskShot')?.checked);
    if (!alias || !secret) {{ setStamp('Enter both an alias and secret value'); return; }}
    const allowed_origins = domainsRaw.split(',').map((s) => s.trim()).filter(Boolean);
    postInternal({{
      op: 'vault_env_upsert',
      alias,
      kind,
      policy,
      uri_match_mode,
      allowed_origins,
      secret,
      mask_in_screenshots,
    }});
    if (document.getElementById('envAlias')) document.getElementById('envAlias').value = '';
    if (document.getElementById('envDomains')) document.getElementById('envDomains').value = '';
    if (document.getElementById('envSecret')) document.getElementById('envSecret').value = '';
    return;
  }}

  const copyEnvRef = e.target.closest('[data-copy-env-ref]');
  if (copyEnvRef) {{
    const refText = copyEnvRef.dataset.copyEnvRef || '';
    if (navigator.clipboard && navigator.clipboard.writeText) {{
      navigator.clipboard.writeText(refText).then(() => setStamp(`Copied handle ${{refText}}`)).catch(() => setStamp(`Handle: ${{refText}}`));
    }} else {{
      setStamp(`Handle: ${{refText}}`);
    }}
    return;
  }}

  const toggleEnv = e.target.closest('[data-toggle-env-policy]');
  if (toggleEnv) {{
    postInternal({{
      op: 'vault_env_toggle_policy',
      alias: toggleEnv.dataset.toggleEnvPolicy,
      policy: toggleEnv.dataset.envPolicyNext,
    }});
    return;
  }}

  const delEnv = e.target.closest('[data-del-env]');
  if (delEnv) {{
    postInternal({{ op: 'vault_env_delete', alias: delEnv.dataset.delEnv }});
    return;
  }}

  const cycleUri = e.target.closest('[data-cycle-uri]');
  if (cycleUri) {{
    postInternal({{
      op: 'vault_login_set_uri_mode',
      id: cycleUri.dataset.cycleUri,
      uri_match_mode: cycleUri.dataset.uriNext,
    }});
    return;
  }}

  const copyTotp = e.target.closest('[data-copy-totp]');
  if (copyTotp) {{
    postInternal({{ op: 'vault_login_copy_totp', id: copyTotp.dataset.copyTotp }});
    return;
  }}

  const addTotp = e.target.closest('[data-add-totp]');
  if (addTotp) {{
    const seed = window.prompt('Paste Base32 TOTP secret or otpauth://totp/... URI (stored encrypted in Vault):');
    if (seed && seed.trim()) {{
      postInternal({{ op: 'vault_login_set_totp', id: addTotp.dataset.addTotp, secret: seed.trim() }});
    }}
    return;
  }}

  if (e.target.closest('#btnVaultImport')) {{
    const inp = document.getElementById('vaultImportFile');
    if (inp) inp.click();
    return;
  }}

  const delLogin = e.target.closest('[data-del-login]');
  if (delLogin) {{
    postInternal({{ op: 'vault_delete_login', id: delLogin.dataset.delLogin }});
    return;
  }}

  const delBang = e.target.closest('[data-del-bang]');
  if (delBang) {{
    postInternal({{ op: 'custom_bang_delete', tag: delBang.dataset.delBang }});
    return;
  }}

  const openContainer = e.target.closest('[data-open-container]');
  if (openContainer) {{
    postInternal({{ op: 'container_open_tab', container_id: openContainer.dataset.openContainer }});
    return;
  }}

  const clearContainer = e.target.closest('[data-clear-container]');
  if (clearContainer) {{
    postInternal({{ op: 'container_clear', container_id: clearContainer.dataset.clearContainer }});
    return;
  }}

  const copyBtn = e.target.closest('[data-copy-path]');
  if (copyBtn) {{
    const val = copyBtn.dataset.copyPath || '';
    if (navigator.clipboard && navigator.clipboard.writeText) {{
      navigator.clipboard.writeText(val).then(() => setStamp('Copied')).catch(() => setStamp('Copied'));
    }} else {{
      setStamp('Copied');
    }}
  }}
}});

document.addEventListener('keydown', (e) => {{
  const openDd = document.querySelector('.dd.open');
  if (openDd) {{
    const opts = Array.from(openDd.querySelectorAll('.dd-opt'));
    const curIdx = opts.findIndex((o) => o.classList.contains('focused'));
    if (e.key === 'Escape') {{
      e.preventDefault();
      const trig = openDd.querySelector('.dd-trigger');
      closeAllDropdowns(null);
      if (trig) trig.focus();
      return;
    }}
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {{
      e.preventDefault();
      if (!opts.length) return;
      const step = e.key === 'ArrowDown' ? 1 : -1;
      const nextIdx = curIdx < 0 ? 0 : (curIdx + step + opts.length) % opts.length;
      opts.forEach((o, i) => o.classList.toggle('focused', i === nextIdx));
      opts[nextIdx].scrollIntoView({{ block: 'nearest' }});
      return;
    }}
    if (e.key === 'Enter' || e.key === ' ') {{
      e.preventDefault();
      const pick = opts[curIdx >= 0 ? curIdx : 0];
      if (pick) selectDropdownOption(openDd, pick);
      return;
    }}
    if (e.key === 'Tab') {{
      closeAllDropdowns(null);
    }}
  }} else if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && document.activeElement && document.activeElement.classList.contains('dd-trigger')) {{
    e.preventDefault();
    const wrap = document.activeElement.closest('.dd');
    if (wrap) openDropdown(wrap);
    return;
  }}

  const radioGroup = document.activeElement && document.activeElement.closest('[role="radiogroup"]');
  if (radioGroup && ['ArrowRight', 'ArrowLeft', 'ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)) {{
    const radios = Array.from(radioGroup.querySelectorAll('[role="radio"]'));
    const cur = radios.indexOf(document.activeElement);
    if (cur >= 0 && radios.length > 1) {{
      e.preventDefault();
      let next = cur;
      if (e.key === 'Home') next = 0;
      else if (e.key === 'End') next = radios.length - 1;
      else if (e.key === 'ArrowRight' || e.key === 'ArrowDown') next = (cur + 1) % radios.length;
      else next = (cur - 1 + radios.length) % radios.length;
      radios[next].focus();
      radios[next].click();
      return;
    }}
  }}

  if (e.key === '/' && document.activeElement !== searchEl && !['INPUT','SELECT','TEXTAREA'].includes((document.activeElement || {{}}).tagName)) {{
    e.preventDefault();
    searchEl.focus();
  }}
}});

renderNav();
hydrateControls();

document.getElementById('cfgFocusTracking')?.addEventListener('change', (e) => {{
  postInternal({{ op: 'focus_tracking_toggle', enabled: !!e.target.checked }});
}});
document.querySelectorAll('[data-focus-start]').forEach((b) => {{
  b.addEventListener('click', () => postInternal({{ op: 'focus_session_start', minutes: Number(b.dataset.focusStart) || 25 }}));
}});
document.getElementById('btnFocusStop')?.addEventListener('click', () => postInternal({{ op: 'focus_session_stop' }}));
document.querySelectorAll('[data-focus-period]').forEach((b) => {{
  b.addEventListener('click', () => {{ focusPeriod = b.dataset.focusPeriod; renderFocusSection(); }});
}});
document.getElementById('btnFocusSort')?.addEventListener('click', () => {{
  focusSortAlpha = !focusSortAlpha;
  renderFocusSection();
}});
document.getElementById('focusSitesList')?.addEventListener('click', (e) => {{
  const recat = e.target.closest('[data-focus-recat]');
  if (recat) {{
    const cats = ((STATE.time_tracker || {{}}).categories || []).map((c) => c.id);
    if (cats.length > 0) {{
      const curIdx = Math.max(0, cats.indexOf(recat.dataset.curCat || 'other'));
      const nextCat = cats[(curIdx + 1) % cats.length];
      postInternal({{ op: 'focus_recategorize', domain: recat.dataset.focusRecat, category: nextCat }});
    }}
    return;
  }}
  const btn = e.target.closest('[data-focus-quick-block]');
  if (btn) postInternal({{ op: 'focus_rule_upsert', domain: btn.dataset.focusQuickBlock, daily_limit_mins: 0, redirect_url: '', enabled: true }});
}});
document.getElementById('btnFocusAddRule')?.addEventListener('click', () => {{
  const dom = (document.getElementById('focusRuleDomain')?.value || '').trim();
  const mins = Number(document.getElementById('focusRuleMins')?.value || 0);
  const redir = (document.getElementById('focusRuleRedir')?.value || '').trim();
  if (!dom) return;
  postInternal({{ op: 'focus_rule_upsert', domain: dom, daily_limit_mins: Math.max(0, mins), redirect_url: redir, enabled: true }});
  document.getElementById('focusRuleDomain').value = '';
  document.getElementById('focusRuleRedir').value = '';
}});
document.getElementById('focusRulesList')?.addEventListener('click', (e) => {{
  const btn = e.target.closest('[data-focus-del-rule]');
  if (btn) postInternal({{ op: 'focus_rule_delete', domain: btn.dataset.focusDelRule }});
}});
document.getElementById('btnFocusExport')?.addEventListener('click', () => {{
  const txt = JSON.stringify(STATE.time_tracker || {{}}, null, 2);
  navigator.clipboard?.writeText(txt).then(() => setStamp('Time tracker JSON copied')).catch(() => setStamp('Copy failed'));
}});
document.getElementById('btnFocusClear')?.addEventListener('click', () => postInternal({{ op: 'focus_clear_history', clear_rules: false }}));
document.getElementById('cfgLocalCdn')?.addEventListener('change', () => saveCurrentSettings());
document.getElementById('cfgLocalCdnStrip')?.addEventListener('change', () => saveCurrentSettings());
document.getElementById('btnLocalCdnPrefetch')?.addEventListener('click', () => postInternal({{ op: 'local_cdn_prefetch_core' }}));
document.getElementById('btnLocalCdnClear')?.addEventListener('click', () => postInternal({{ op: 'local_cdn_clear_cache' }}));
</script>
</body>
</html>"##,
        app_name = ZBROWSER_APP_NAME,
        pkg_version = env!("CARGO_PKG_VERSION"),
        custom_fonts_css = custom_fonts_css,
        font_ui = font.css_stack,
        font_display = font.display_stack,
        font_mono = font.mono_stack,
        font_tracking = font.letter_spacing,
        icon_motion_css = ZENKO_ICON_MOTION_CSS,
        home_bg_host_css = ZENKO_HOME_BG_HOST_CSS,
        home_bg_js = ZENKO_HOME_BACKGROUNDS_JS,
    )
}

/// Escapes HTML text/attribute content deterministically without regex.
fn html_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 16);
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// Renders the calm 60/30/10 `zenko://focus` pause page when Focus Guard intercepts a
/// blocked or over-quota domain without a custom external redirect URL.
pub fn render_focus_guard_page_html(
    domain: &str,
    reason: &str,
    spent_secs: u64,
    limit_secs: u64,
    theme: &BrowserThemeColors,
) -> String {
    let vars = shared_theme_css(theme);
    let safe_dom = html_escape(domain);
    let safe_reason = html_escape(match reason.trim() {
        "" => "Paused by Zenko Focus Guard",
        r => r,
    });
    let spent_str = match spent_secs >= 3600 {
        true => format!("{}h {}m", spent_secs / 3600, (spent_secs % 3600) / 60),
        false => format!("{}m {}s", spent_secs / 60, spent_secs % 60),
    };
    let limit_note = match limit_secs {
        0 => format!("Today on {safe_dom}: {spent_str}"),
        lim => format!("Today on {safe_dom}: {spent_str} / {}m limit", lim / 60),
    };
    let dom_json = safe_json_for_script(&json!(domain));
    format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>Focus Pause — {safe_dom}</title>
<style>
{vars}
* {{ box-sizing: border-box; }}
html, body {{ margin: 0; height: 100%; background: var(--bg); color: var(--text); font: 400 14px/1.5 ui-sans-serif, system-ui, sans-serif; display: grid; place-items: center; }}
.card {{ width: min(460px, calc(100vw - 32px)); background: var(--surface); border: 1px solid var(--border); border-radius: 16px; padding: 28px; text-align: center; }}
.pill {{ display: inline-flex; align-items: center; gap: 6px; padding: 4px 10px; border-radius: 999px; border: 1px solid var(--accent); color: var(--accent); font-size: 11.5px; font-weight: 600; margin-bottom: 14px; }}
h1 {{ margin: 0 0 8px 0; font-size: 21px; font-weight: 700; letter-spacing: -0.02em; }}
p {{ margin: 0 0 18px 0; color: var(--muted); font-size: 13.5px; }}
.meta {{ padding: 10px 12px; border-radius: 10px; background: var(--bg); border: 1px solid var(--border); font-size: 12.5px; color: var(--muted); margin-bottom: 20px; font-variant-numeric: tabular-nums; }}
.acts {{ display: flex; gap: 8px; justify-content: center; flex-wrap: wrap; }}
button {{ height: 36px; padding: 0 16px; border-radius: 10px; border: 1px solid var(--border); background: var(--bg); color: var(--text); font: 600 13px inherit; cursor: pointer; }}
button.primary {{ background: var(--accent); border-color: var(--accent); color: var(--bg); }}
button:hover {{ border-color: var(--accent); }}
</style>
</head>
<body>
  <main class="card">
    <div class="pill">Zenko Focus Guard</div>
    <h1>{safe_dom} is paused</h1>
    <p>{safe_reason}</p>
    <div class="meta">{limit_note}</div>
    <div class="acts">
      <button class="primary" id="btnHome" type="button">Return to Home</button>
      <button id="btnSnooze" type="button">Snooze 5 min</button>
      <button id="btnRules" type="button">Focus Settings</button>
    </div>
  </main>
<script>
const BLOCKED_DOM = {dom_json};
function send(msg) {{
  try {{ window.webkit?.messageHandlers?.zenkoInternal?.postMessage(msg); }} catch (_) {{}}
}}
document.getElementById('btnHome').addEventListener('click', () => {{ location.href = 'zenko://home'; }});
document.getElementById('btnRules').addEventListener('click', () => {{ location.href = 'zenko://settings'; }});
document.getElementById('btnSnooze').addEventListener('click', () => {{
  send({{ op: 'focus_snooze', domain: BLOCKED_DOM, minutes: 5 }});
}});
</script>
</body>
</html>"##
    )
}

/// Renders the zero-network 60/30/10 `zenko://crash` per-tab recovery page shown when a tab's
/// WebKit renderer process hits an OOM kill or crash loop.
pub fn render_crash_recovery_html(
    url: &str,
    reason: &str,
    theme: &BrowserThemeColors,
    font_preset: &str,
) -> String {
    let vars = shared_theme_css(theme);
    let font = find_font_preset(font_preset);
    let safe_url = html_escape(url.trim());
    let (headline, detail) = match reason.trim() {
        "exceeded_memory_limit" => (
            "Tab paused to protect system memory",
            "This tab exceeded the active Memory Saver limit and its renderer process was safely reclaimed.",
        ),
        "crashed" => (
            "This tab stopped responding",
            "The isolated renderer process closed unexpectedly. Your other open tabs and session were unaffected.",
        ),
        _ => (
            "This tab could not be displayed",
            "The tab renderer process exited before finishing the page.",
        ),
    };
    let display_url = match safe_url.is_empty() {
        true => "about:blank".to_string(),
        false => safe_url,
    };
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>Tab Recovery — {app_name}</title>
<style>
{vars}
:root {{
  --font-ui: {font_ui};
  --font-mono: {font_mono}; /* taste-skill-ignore: monospace font token */
  --font-tracking: {font_tracking};
}}
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
html, body {{
  min-height: 100%;
  background: var(--bg);
  color: var(--text);
  font-family: var(--font-ui);
  font-size: 14px;
  line-height: 1.5;
  letter-spacing: var(--font-tracking);
  -webkit-font-smoothing: antialiased;
  display: grid;
  place-items: center;
  padding: 24px;
}}
.card {{
  width: min(520px, 100%);
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 16px;
  padding: 28px;
  display: flex;
  flex-direction: column;
  gap: 16px;
}}
.head {{
  display: flex;
  align-items: center;
  gap: 12px;
}}
.badge {{
  width: 38px;
  height: 38px;
  border-radius: 10px;
  background: var(--bg);
  border: 1px solid var(--border);
  color: var(--accent);
  display: grid;
  place-items: center;
  flex-shrink: 0;
}}
.badge svg {{ width: 18px; height: 18px; display: block; }}
h1 {{
  font-size: 17px;
  font-weight: 600;
  letter-spacing: -0.015em;
  color: var(--text);
}}
.desc {{
  color: var(--muted);
  font-size: 13.5px;
}}
.url-pill {{
  background: var(--bg);
  border: 1px solid var(--border);
  border-radius: 9px;
  padding: 8px 12px;
  font-family: var(--font-mono);
  font-size: 12px;
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}}
.actions {{
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  margin-top: 4px;
}}
.btn {{
  appearance: none;
  border: 1px solid var(--border);
  background: var(--bg);
  color: var(--text);
  border-radius: 9px;
  padding: 8px 15px;
  font: inherit;
  font-size: 13px;
  font-weight: 500;
  cursor: pointer;
  transition: border-color 120ms ease, opacity 120ms ease;
}}
.btn:hover {{ border-color: var(--accent); }}
.btn.primary {{
  background: var(--accent);
  border-color: var(--accent);
  color: var(--bg);
  font-weight: 600;
}}
.btn.primary:hover {{ opacity: 0.92; }}
</style>
</head>
<body>
  <main class="card" role="main">
    <div class="head">
      <div class="badge" aria-hidden="true">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
          <path d="M12 9v4" />
          <path d="M12 17h.01" />
          <path d="M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0Z" />
        </svg>
      </div>
      <h1>{headline}</h1>
    </div>
    <p class="desc">{detail}</p>
    <div class="url-pill" title="{display_url}">{display_url}</div>
    <div class="actions">
      <button type="button" class="btn primary" id="btnReload">Reload Tab</button>
      <button type="button" class="btn" id="btnSleepReload">Sleep Other Tabs &amp; Reload</button>
    </div>
  </main>
<script>
(() => {{
  function postInternal(payload) {{
    try {{
      const h = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.{handler};
      if (h && typeof h.postMessage === 'function') h.postMessage(payload);
    }} catch (_) {{}}
  }}
  document.getElementById('btnReload').addEventListener('click', () => {{
    postInternal({{ op: 'crash_reload' }});
  }});
  document.getElementById('btnSleepReload').addEventListener('click', () => {{
    postInternal({{ op: 'crash_sleep_others_reload' }});
  }});
}})();
</script>
</body>
</html>"#,
        app_name = ZBROWSER_APP_NAME,
        font_ui = font.css_stack,
        font_mono = font.mono_stack,
        font_tracking = font.letter_spacing,
        handler = ZBROWSER_INTERNAL_MSG_HANDLER,
    )
}

/// Declarative error descriptor matched against WebKit/libsoup failure codes & lowercase message tokens.
fn classify_load_error(error_code: i32, message_lower: &str) -> (&'static str, &'static str) {
    const ERROR_RULES: &[(&[&str], &str, &str)] = &[
        (
            &["tls", "ssl", "certificate"],
            "Secure connection failed",
            "The site's TLS certificate could not be verified. Connection was halted to protect your traffic.",
        ),
        (
            &["timed out", "timeout"],
            "Connection timed out",
            "The server took too long to respond. It may be temporarily overloaded or unreachable.",
        ),
        (
            &[
                "resolv",
                "dns",
                "name or service",
                "network is unreachable",
                "offline",
                "connect",
            ],
            "Unable to reach this site",
            "Check your network connection or verify the address, then try again.",
        ),
    ];
    for &(tokens, headline, detail) in ERROR_RULES {
        if tokens.iter().any(|tok| message_lower.contains(tok)) {
            return (headline, detail);
        }
    }
    match error_code {
        1..=6 => (
            "Connection interrupted",
            "The network connection closed before the page finished loading.",
        ),
        _ => (
            "This page could not be loaded",
            "The destination returned an unexpected transport or document error.",
        ),
    }
}

/// Renders the zero-network 60/30/10 `zenko://error` themed page shown when a top-level
/// navigation fails (DNS failure, offline host, TLS error, refused connection, timeout).
pub fn render_load_error_html(
    url: &str,
    error_code: i32,
    message: &str,
    theme: &BrowserThemeColors,
    font_preset: &str,
) -> String {
    let vars = shared_theme_css(theme);
    let font = find_font_preset(font_preset);
    let trimmed_url = url.trim();
    let display_url = if trimmed_url.is_empty() {
        "about:blank".to_string()
    } else {
        html_escape(trimmed_url)
    };
    let clean_msg = message.trim();
    let msg_lower = clean_msg.to_ascii_lowercase();
    let (headline, detail) = classify_load_error(error_code, &msg_lower);
    let safe_diag = if clean_msg.is_empty() {
        String::new()
    } else {
        format!(r#"<div class="diag">{}</div>"#, html_escape(clean_msg))
    };
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>{headline} — {app_name}</title>
<style>
{vars}
:root {{
  --font-ui: {font_ui};
  --font-mono: {font_mono}; /* taste-skill-ignore: monospace font token */
  --font-tracking: {font_tracking};
}}
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
html, body {{
  min-height: 100%;
  background: var(--bg);
  color: var(--text);
  font-family: var(--font-ui);
  font-size: 14px;
  line-height: 1.5;
  letter-spacing: var(--font-tracking);
  -webkit-font-smoothing: antialiased;
  display: grid;
  place-items: center;
  padding: 24px;
}}
@keyframes errEnter {{
  from {{ opacity: 0; transform: translateY(8px); }}
  to {{ opacity: 1; transform: translateY(0); }}
}}
.card {{
  width: min(520px, 100%);
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 16px;
  padding: 28px;
  display: flex;
  flex-direction: column;
  gap: 15px;
  animation: errEnter 180ms cubic-bezier(0.22, 1, 0.36, 1) both;
}}
.head {{
  display: flex;
  align-items: center;
  gap: 12px;
}}
.badge {{
  width: 38px;
  height: 38px;
  border-radius: 10px;
  background: var(--bg);
  border: 1px solid var(--border);
  color: var(--accent);
  display: grid;
  place-items: center;
  flex-shrink: 0;
}}
.badge svg {{ width: 18px; height: 18px; display: block; }}
h1 {{
  font-size: 17px;
  font-weight: 600;
  letter-spacing: -0.015em;
  color: var(--text);
}}
.desc {{
  color: var(--muted);
  font-size: 13.5px;
}}
.url-pill {{
  background: var(--bg);
  border: 1px solid var(--border);
  border-radius: 9px;
  padding: 8px 12px;
  font-family: var(--font-mono);
  font-size: 12px;
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}}
.diag {{
  font-family: var(--font-mono);
  font-size: 11.5px;
  color: var(--muted);
  opacity: 0.78;
  word-break: break-word;
}}
.actions {{
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  margin-top: 4px;
}}
.btn {{
  appearance: none;
  border: 1px solid var(--border);
  background: var(--bg);
  color: var(--text);
  border-radius: 9px;
  padding: 8px 15px;
  font: inherit;
  font-size: 13px;
  font-weight: 500;
  cursor: pointer;
  transition: border-color 120ms ease, opacity 120ms ease;
}}
.btn:hover {{ border-color: var(--accent); }}
.btn.primary {{
  background: var(--accent);
  border-color: var(--accent);
  color: var(--bg);
  font-weight: 600;
}}
.btn.primary:hover {{ opacity: 0.92; }}
</style>
</head>
<body>
  <main class="card" role="main">
    <div class="head">
      <div class="badge" aria-hidden="true">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
          <circle cx="12" cy="12" r="10" />
          <path d="M12 8v4" />
          <path d="M12 16h.01" />
        </svg>
      </div>
      <h1>{headline}</h1>
    </div>
    <p class="desc">{detail}</p>
    <div class="url-pill" title="{display_url}">{display_url}</div>
    {safe_diag}
    <div class="actions">
      <button type="button" class="btn primary" id="btnRetry">Try Again</button>
      <button type="button" class="btn" id="btnBack">Go Back</button>
      <button type="button" class="btn" id="btnHome">Start Page</button>
    </div>
  </main>
<script>
(() => {{
  function postInternal(payload) {{
    try {{
      const h = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.{handler};
      if (h && typeof h.postMessage === 'function') h.postMessage(payload);
    }} catch (_) {{}}
  }}
  document.getElementById('btnRetry').addEventListener('click', () => postInternal({{ op: 'error_retry' }}));
  document.getElementById('btnBack').addEventListener('click', () => postInternal({{ op: 'error_back' }}));
  document.getElementById('btnHome').addEventListener('click', () => postInternal({{ op: 'error_home' }}));
  document.addEventListener('keydown', (e) => {{
    if (e.key === 'Enter' || e.key === 'r') postInternal({{ op: 'error_retry' }});
  }});
}})();
</script>
</body>
</html>"#,
        app_name = ZBROWSER_APP_NAME,
        font_ui = font.css_stack,
        font_mono = font.mono_stack,
        font_tracking = font.letter_spacing,
        handler = ZBROWSER_INTERNAL_MSG_HANDLER,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_browser_core::{create_bookmark_category, upsert_bookmark_item};

    #[test]
    fn internal_pages_render_safe_json_theme_and_bookmarks_settings() {
        let dir = std::env::temp_dir().join(format!(
            "zenko_internal_pages_{}",
            zenko_browser_core::new_id()
        ));
        create_bookmark_category(&dir, "Dev Docs").expect("create cat");
        upsert_bookmark_item(
            &dir,
            "https://doc.rust-lang.org/",
            "</script><script>alert(1)</script>Rust",
            "Dev Docs",
            vec!["rust".into()],
        )
        .expect("create bm");

        let mut theme = BrowserThemeColors::default();
        theme.accent = "#3b82f6".into();

        let bm_html = render_bookmarks_page_html(&dir, &theme);
        assert!(bm_html.contains("color-scheme:dark;"));
        assert!(bm_html.contains("--accent:#3b82f6"));
        assert!(bm_html.contains("Playlists &amp; Categories"));
        assert!(!bm_html.contains("</script><script>alert(1)"));
        assert!(bm_html.contains("\\u003c/script\\u003e"));

        let cfg = BrowserConfig::default();
        let set_html = render_settings_page_html(&dir, &dir.join("profile"), &cfg, &theme);
        assert!(set_html.contains("color-scheme:dark;"));
        assert!(set_html.contains("--accent:#3b82f6"));
        assert!(set_html.contains("Search and startup"));
        assert!(set_html.contains("Privacy & Security"));
        assert!(set_html.contains("Passwords & Vault"));
        assert!(set_html.contains("sec-vault"));
        assert!(set_html.contains("envHandlesList"));
        assert!(set_html.contains("vaultAuditList"));
        assert!(set_html.contains("btnVaultKeyring"));
        assert!(set_html.contains("btnSaveEnv"));
        assert!(set_html.contains("btnVaultImport"));
        assert!(!set_html.contains("<select"));
        assert!(!set_html.contains("side-foot"));
        assert!(set_html.contains("Obsidian Vermilion"));
        assert!(set_html.contains("searchSettings"));
        assert!(set_html.contains("<svg"));
        assert!(set_html.contains("class=\"dd-menu\""));
        assert!(set_html.contains("role=\"listbox\""));
        assert!(set_html.contains("fontGrid"));
        assert!(set_html.contains("iconGrid"));
        assert!(set_html.contains("OpenMono"));
        assert!(set_html.contains("Hugeicons Animated"));
        assert!(set_html.contains("Lucide Animated"));
        assert!(set_html.contains("Rune Icons Duotone"));
        assert!(set_html.contains("BigBull UI"));
        assert!(set_html.contains("Apple SF Pro"));
        assert!(set_html.contains("Samsung One UI"));
        assert!(set_html.contains("Zenko Shield"));
        assert!(set_html.contains("cfgMemorySaver"));
        assert!(set_html.contains("cfgLazyRestore"));
        assert!(set_html.contains("cfgBfcache"));
        assert!(set_html.contains("cfgHoverPreconnect"));
        assert!(set_html.contains("cfgYoutubeShield"));
        assert!(set_html.contains("cfgAdblockLevel"));
        assert!(set_html.contains("cfgCustomRules"));
        assert!(set_html.contains("colorModeGrid"));
        assert!(set_html.contains("shellLayoutGrid"));
        assert!(set_html.contains("shellBgModeGrid"));
        assert!(set_html.contains("shellBgGradGrid"));
        assert!(set_html.contains("shellBgAnimGrid"));
        assert!(set_html.contains("obsidian_glow"));
        assert!(set_html.contains("aurora_drift"));
        assert!(set_html.contains("bdGalleryGrid"));
        assert!(set_html.contains("sbVariantGrid"));
        assert!(set_html.contains("homeWidgetsGallery"));
        assert!(set_html.contains("weather"));
        assert!(set_html.contains("stocks"));
        assert!(set_html.contains("solar_orbit"));
        assert!(set_html.contains("analog_clock"));
        assert!(set_html.contains("calendar_rings"));
        assert!(set_html.contains("icon_only"));
        assert!(set_html.contains("cfgHomeWallpaperBlur"));
        assert!(set_html.contains("antigravity"));
        assert!(set_html.contains("hyperspeed"));
        assert!(set_html.contains("shape_grid"));
        assert!(!set_html.contains("<select"));
        assert!(!set_html.contains("radial-gradient"));
        assert!(!set_html.contains("backdrop-filter"));
        assert!(!set_html.contains('⚡'));
        assert!(set_html.contains("zenkoInternal"));

        let crash_html = render_crash_recovery_html(
            "https://example.com/<script>alert(1)</script>",
            "exceeded_memory_limit",
            &theme,
            "inter",
        );
        assert!(crash_html.contains("color-scheme:dark;"));
        assert!(crash_html.contains("--accent:#3b82f6"));
        assert!(crash_html.contains("Tab paused to protect system memory"));
        assert!(!crash_html.contains("<script>alert(1)</script>"));
        assert!(crash_html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(crash_html.contains("crash_reload"));
        assert!(crash_html.contains("crash_sleep_others_reload"));

        let err_html = render_load_error_html(
            "https://offline.example/<script>x</script>",
            2,
            "Error resolving hostname",
            &theme,
            "inter",
        );
        assert!(err_html.contains("color-scheme:dark;"));
        assert!(err_html.contains("--accent:#3b82f6"));
        assert!(err_html.contains("Unable to reach this site"));
        assert!(!err_html.contains("<script>x</script>"));
        assert!(err_html.contains("&lt;script&gt;x&lt;/script&gt;"));
        assert!(err_html.contains("error_retry"));
        assert!(err_html.contains("error_back"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
