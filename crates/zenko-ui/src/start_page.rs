//! Minimal `true-black-flat` `zenko://home` Start Page & Frecency Autocomplete
//! candidate generator for Zenko Browser (`zenko-webkit`).
//! Renders 8 customizable search box variants, card-free icon-only & tile pinned shortcuts
//! (`browser_shortcuts.json`), and 8 visual animated dashboard widgets (Weather, Stocks, Crypto,
//! Air Quality & UV, FX Currency, Solar & Lunar Orbit, Chronograph Dial, Calendar & Rings)
//! strictly inheriting active 60/30/10 theme tokens.

use crate::home_backgrounds::{
    ZENKO_HOME_BACKGROUNDS_JS, ZENKO_HOME_BG_HOST_CSS, decompress_background_js,
};
use crate::icons::{
    ChromeIcon, IconPackStyle, ZENKO_ICON_MOTION_CSS, build_custom_fonts_face_css,
    render_web_icon_svg,
};
use crate::internal_pages::safe_json_for_script;
use serde_json::json;
use std::collections::HashSet;
use std::path::Path;
use zenko_browser_core::{
    BrowserBookmark, BrowserHistoryEntry, BrowserThemeColors, HomePageConfig, ZBROWSER_APP_NAME,
    ZBROWSER_BOOKMARKS_FILENAME, ZBROWSER_DEFAULT_FONT_PRESET, ZBROWSER_DEFAULT_ICON_PACK,
    ZBROWSER_HISTORY_FILENAME, ZBROWSER_HOME_CRYPTO_PRESETS, ZBROWSER_HOME_FX_CURRENCIES,
    ZBROWSER_HOME_SEARCH_RADII, ZBROWSER_HOME_SEARCH_SIZES, ZBROWSER_HOME_SEARCH_VARIANTS,
    ZBROWSER_HOME_SHORTCUT_COLUMNS, ZBROWSER_HOME_SHORTCUT_STYLES, ZBROWSER_HOME_WIDGET_COLUMNS,
    ZBROWSER_HOME_WIDGETS, ZBROWSER_HOME_WORLD_CLOCK_PRESETS, ZBROWSER_SEARCH_BANGS,
    ZBROWSER_SEARCH_ENGINES, ZBROWSER_URL_AUTOCOMPLETE_MAX, find_browser_search_engine,
    load_custom_bangs, load_custom_studio, load_home_feeds_cache, load_home_widgets_data,
    load_pinned_shortcuts, resolve_font_spec,
};

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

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

fn safe_http_href(url: &str) -> Option<&str> {
    let u = url.trim();
    match u.starts_with("https://") || u.starts_with("http://") {
        true => Some(u),
        false => None,
    }
}

fn load_bookmarks_file(data_dir: &Path) -> Vec<BrowserBookmark> {
    let Ok(raw) = std::fs::read_to_string(data_dir.join(ZBROWSER_BOOKMARKS_FILENAME)) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<BrowserBookmark>>(&raw).unwrap_or_default()
}

fn load_history_file(data_dir: &Path) -> Vec<BrowserHistoryEntry> {
    let Ok(raw) = std::fs::read_to_string(data_dir.join(ZBROWSER_HISTORY_FILENAME)) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<BrowserHistoryEntry>>(&raw).unwrap_or_default()
}

/// Frecency ranking score combining visit frequency (`visit_count`) with recency index decay
/// (history is stored newest-first, so lower index = more recent).
fn frecency_rank_history(mut list: Vec<BrowserHistoryEntry>) -> Vec<BrowserHistoryEntry> {
    let mut scored: Vec<(f64, BrowserHistoryEntry)> = list
        .drain(..)
        .enumerate()
        .map(|(idx, entry)| {
            let recency_weight = 1.0 / (1.0 + (idx as f64) * 0.15);
            let freq_weight = (entry.visit_count.max(1) as f64).ln_1p() + 1.0;
            (recency_weight * freq_weight, entry)
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.into_iter().map(|(_, e)| e).collect()
}

/// Collects deduplicated URL bar autocomplete suggestions ordered by priority:
/// 1. Bookmarks, 2. Frecency-ranked History, 3. Helium-style `!bang` shortcuts.
pub fn collect_url_autocomplete_entries(data_dir: &Path) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::with_capacity(ZBROWSER_URL_AUTOCOMPLETE_MAX);

    for bm in load_bookmarks_file(data_dir) {
        if out.len() >= ZBROWSER_URL_AUTOCOMPLETE_MAX {
            break;
        }
        if let Some(u) = safe_http_href(&bm.url) {
            let key = u.to_ascii_lowercase();
            if seen.insert(key) {
                out.push(u.to_string());
            }
        }
    }

    for h in frecency_rank_history(load_history_file(data_dir)) {
        if out.len() >= ZBROWSER_URL_AUTOCOMPLETE_MAX {
            break;
        }
        if let Some(u) = safe_http_href(&h.url) {
            let key = u.to_ascii_lowercase();
            if seen.insert(key) {
                out.push(u.to_string());
            }
        }
    }

    for cb in load_custom_bangs(data_dir) {
        if out.len() >= ZBROWSER_URL_AUTOCOMPLETE_MAX {
            break;
        }
        out.push(format!("!{} ", cb.tag));
    }

    for bang in ZBROWSER_SEARCH_BANGS {
        if out.len() >= ZBROWSER_URL_AUTOCOMPLETE_MAX {
            break;
        }
        out.push(format!("!{} ", bang.tag));
    }
    out
}

/// Renders the minimal `true-black-flat` `zenko://home` Start Page HTML
/// with a centered search pill and Firefox-style pinned shortcuts grid.
pub fn render_start_page_html(
    data_dir: &Path,
    theme: &BrowserThemeColors,
    search_engine_id: &str,
) -> String {
    render_start_page_html_with_style(
        data_dir,
        theme,
        search_engine_id,
        ZBROWSER_DEFAULT_FONT_PRESET,
        ZBROWSER_DEFAULT_ICON_PACK,
    )
}

pub fn render_start_page_html_with_style(
    data_dir: &Path,
    theme: &BrowserThemeColors,
    search_engine_id: &str,
    font_preset_id: &str,
    icon_pack_id: &str,
) -> String {
    render_start_page_html_with_home(
        data_dir,
        theme,
        search_engine_id,
        font_preset_id,
        icon_pack_id,
        &HomePageConfig::default(),
    )
}

pub fn render_start_page_html_with_home(
    data_dir: &Path,
    theme: &BrowserThemeColors,
    search_engine_id: &str,
    font_preset_id: &str,
    icon_pack_id: &str,
    home_cfg: &HomePageConfig,
) -> String {
    let home = home_cfg.sanitized();
    let home_json = safe_json_for_script(&json!(&home));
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
    let custom_studio = load_custom_studio(data_dir);
    let custom_fonts_css = build_custom_fonts_face_css(&custom_studio.fonts);
    let custom_studio_json = safe_json_for_script(&json!({
        "widgets": custom_studio.widgets,
        "backgrounds": custom_studio.backgrounds,
    }));
    let font = resolve_font_spec(data_dir, font_preset_id);
    let custom_icon_anim = custom_studio
        .find_icon_pack(icon_pack_id)
        .map(|p| p.animated);
    let icon_anim = match custom_icon_anim.unwrap_or_else(|| IconPackStyle::parse(icon_pack_id).is_animated()) {
        true => "true",
        false => "false",
    };
    let search_svg = render_web_icon_svg(icon_pack_id, ChromeIcon::Search, "search-ico");
    let forward_svg = render_web_icon_svg(icon_pack_id, ChromeIcon::Forward, "");
    let plus_svg_json = safe_json_for_script(&json!(render_web_icon_svg(
        icon_pack_id,
        ChromeIcon::Plus,
        ""
    )));

    let eng = find_browser_search_engine(search_engine_id);
    let shortcuts = load_pinned_shortcuts(data_dir);
    let shortcuts_json = safe_json_for_script(&json!(shortcuts));

    let widget_prefs = load_home_widgets_data(data_dir);
    let widget_prefs_json = safe_json_for_script(&json!(widget_prefs));
    let feeds_cache_json = safe_json_for_script(&load_home_feeds_cache(data_dir));
    let focus_report_json = safe_json_for_script(&json!(zenko_browser_core::build_time_report(
        &zenko_browser_core::load_time_tracker_store(data_dir),
        zenko_browser_core::TimePeriod::Today,
        zenko_browser_core::TimeSortOrder::TimeDesc,
        4,
        zenko_browser_core::now_unix_secs(),
    )));

    let engines_json = safe_json_for_script(&json!(
        ZBROWSER_SEARCH_ENGINES
            .iter()
            .map(|e| json!({
                "id": e.id,
                "label": e.label,
                "tpl": e.query_template,
            }))
            .collect::<Vec<_>>()
    ));
    let active_engine_json = safe_json_for_script(&json!(eng.id));

    let home_catalog_json = safe_json_for_script(&json!({
        "search_variants": ZBROWSER_HOME_SEARCH_VARIANTS.iter().map(|d| json!({"id": d.id, "label": d.label, "hint": d.hint})).collect::<Vec<_>>(),
        "search_sizes": ZBROWSER_HOME_SEARCH_SIZES.iter().map(|d| json!({"id": d.id, "label": d.label, "hint": d.hint})).collect::<Vec<_>>(),
        "search_radii": ZBROWSER_HOME_SEARCH_RADII.iter().map(|d| json!({"id": d.id, "label": d.label, "hint": d.hint})).collect::<Vec<_>>(),
        "shortcut_styles": ZBROWSER_HOME_SHORTCUT_STYLES.iter().map(|d| json!({"id": d.id, "label": d.label, "hint": d.hint})).collect::<Vec<_>>(),
        "shortcut_columns": ZBROWSER_HOME_SHORTCUT_COLUMNS,
        "widgets": ZBROWSER_HOME_WIDGETS,
        "widget_columns": ZBROWSER_HOME_WIDGET_COLUMNS,
        "crypto_presets": ZBROWSER_HOME_CRYPTO_PRESETS,
        "fx_currencies": ZBROWSER_HOME_FX_CURRENCIES,
        "clock_zones": ZBROWSER_HOME_WORLD_CLOCK_PRESETS,
    }));

    let bang_map_json = {
        let mut pairs: Vec<String> = ZBROWSER_SEARCH_BANGS
            .iter()
            .map(|b| {
                format!(
                    "{}:[{},{},{}]",
                    serde_json::to_string(b.tag).unwrap_or_else(|_| "\"\"".into()),
                    serde_json::to_string(b.query_template).unwrap_or_else(|_| "\"\"".into()),
                    serde_json::to_string(b.home_url).unwrap_or_else(|_| "\"\"".into()),
                    serde_json::to_string(b.label).unwrap_or_else(|_| "\"\"".into()),
                )
            })
            .collect();
        for cb in load_custom_bangs(data_dir) {
            pairs.push(format!(
                "{}:[{},{},{}]",
                serde_json::to_string(&cb.tag).unwrap_or_else(|_| "\"\"".into()),
                serde_json::to_string(&cb.query_template).unwrap_or_else(|_| "\"\"".into()),
                serde_json::to_string(&cb.home_url).unwrap_or_else(|_| "\"\"".into()),
                serde_json::to_string(&cb.label).unwrap_or_else(|_| "\"\"".into()),
            ));
        }
        format!("{{{}}}", pairs.join(","))
    };

    let init_pal_json = safe_json_for_script(&json!({
        "bg": bg,
        "surface": surface,
        "border": border,
        "text": text,
        "muted": muted,
        "accent": accent,
        "scheme": scheme,
        "font_mono": font.mono_stack,
    }));
    let initial_bg_script = decompress_background_js(&home.backdrop)
        .map(|js| format!("<script>{js}</script>"))
        .unwrap_or_default();

    format!(
        r##"<!doctype html>
<html lang="en" data-icon-anim="{icon_anim}">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>{app_name}</title>
<style id="zenkoCustomFonts">{custom_fonts_css}</style>
<style>
:root {{
  color-scheme: {scheme};
  --bg: {bg};
  --surface: {surface};
  --border: {border};
  --text: {text};
  --muted: {muted};
  --accent: {accent};
  --font-ui: {font_ui};
  --font-display: {font_display};
  --font-mono: {font_mono};
  --font-tracking: {font_tracking};
  --raised: color-mix(in srgb, var(--text) 7%, var(--surface));
  --rule: color-mix(in srgb, var(--border) 78%, transparent);
  --ctrl-border: color-mix(in srgb, var(--text) 16%, var(--surface));
  --sb-max: 564px;
  --sb-h: 46px;
  --sb-fs: 14px;
  --sb-r: 999px;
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
  position: relative;
  overflow-x: hidden;
}}
button, input {{ font-family: inherit; }}
{icon_motion_css}

/* Optional atmosphere & exact React Bits WebGL/Canvas background layer */
.bg-layer {{
  position: fixed;
  inset: 0;
  pointer-events: auto;
  z-index: 0;
  overflow: hidden;
}}
{home_bg_host_css}
.bg-grid {{
  position: absolute;
  inset: 0;
  opacity: 0;
  transition: opacity 220ms ease;
}}
body[data-backdrop="grid"] .bg-grid {{
  opacity: 0.28;
  background-image:
    linear-gradient(to right, var(--border) 1px, transparent 1px),
    linear-gradient(to bottom, var(--border) 1px, transparent 1px);
  background-size: 40px 40px;
}}
body[data-backdrop="dots"] .bg-grid {{
  opacity: 0.42;
  background-image: linear-gradient(var(--border) 1.5px, transparent 1.5px),
    linear-gradient(90deg, var(--border) 1.5px, transparent 1.5px);
  background-size: 26px 26px;
  mask-image: linear-gradient(to bottom, rgba(0,0,0,0.85), rgba(0,0,0,0.12));
  -webkit-mask-image: linear-gradient(to bottom, rgba(0,0,0,0.85), rgba(0,0,0,0.12));
}}
.bg-glow {{
  position: absolute;
  top: -140px;
  left: 50%;
  transform: translateX(-50%);
  width: 620px;
  height: 280px;
  border-radius: 999px;
  background: var(--accent);
  filter: blur(110px);
  opacity: 0;
  transition: opacity 260ms ease;
}}
body[data-backdrop="glow"] .bg-glow {{ opacity: 0.14; }}
.bg-wall {{
  position: absolute;
  inset: -16px;
  background-size: cover;
  background-position: center;
  filter: blur(var(--wall-blur, 0px));
  opacity: 0;
  transition: opacity 220ms ease, filter 200ms ease;
}}
body[data-backdrop="custom"].has-wall .bg-wall {{ opacity: 1; }}
.bg-scrim {{
  position: absolute;
  inset: 0;
  background: var(--bg);
  opacity: 0;
  transition: opacity 220ms ease;
}}
body[data-backdrop="custom"].has-wall .bg-scrim {{ opacity: var(--wall-dim, 0.55); }}
.bg-custom-frame {{
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  border: 0;
  pointer-events: none;
  opacity: 0;
  transition: opacity 240ms ease;
}}
body.has-custom-bg .bg-custom-frame {{ opacity: 1; }}
.wg-card.span-2 {{ grid-column: 1 / -1; }}
.wg-custom-frame {{
  width: 100%;
  border: 0;
  display: block;
  border-radius: 10px;
  background: transparent;
}}
.wg-ai-tag {{
  font-size: 9.5px;
  font-weight: 600;
  letter-spacing: 0.03em;
  padding: 1px 6px;
  border-radius: 999px;
  border: 1px solid color-mix(in srgb, var(--accent) 45%, var(--border));
  color: var(--accent);
  background: color-mix(in srgb, var(--accent) 10%, var(--bg));
}}

.canvas {{
  position: relative;
  z-index: 1;
  min-height: 100vh;
  max-width: 960px;
  width: 100%;
  margin: 0 auto;
  padding: 52px 28px 80px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  pointer-events: none;
}}
.time-head, .search-wrap, .shortcuts-wrap, .widgets-wrap, .home-fab, .home-drawer-backdrop, .home-drawer {{
  pointer-events: auto;
}}
body.has-anim-bg .clock,
body.has-anim-bg .date-line,
body.has-anim-bg .greeting,
body.has-anim-bg .sc-label,
body.has-wall .clock,
body.has-wall .date-line,
body.has-wall .greeting,
body.has-wall .sc-label {{
  text-shadow: 0 1px 12px color-mix(in srgb, var(--bg) 78%, transparent);
}}
body[data-align="top"] .canvas {{
  justify-content: flex-start;
  padding-top: 9vh;
}}

.time-head {{
  text-align: center;
  margin-bottom: 26px;
}}
.time-head.hidden {{ display: none; }}
.greeting {{
  font-family: var(--font-display);
  font-size: 16px;
  font-weight: 500;
  color: var(--muted);
  margin-bottom: 6px;
  letter-spacing: -0.01em;
}}
.greeting.solo {{
  font-size: 28px;
  color: var(--text);
  margin-bottom: 0;
}}
.greeting.hidden {{ display: none; }}
.clock {{
  font-family: var(--font-display);
  font-size: 36px;
  font-weight: 500;
  letter-spacing: -0.025em;
  line-height: 1.15;
  font-variant-numeric: tabular-nums;
  color: var(--text);
}}
.clock.hidden {{ display: none; }}
.date-line {{
  margin-top: 6px;
  font-size: 13px;
  color: var(--muted);
}}
.date-line.hidden {{ display: none; }}

/* ── Customizable Search Box (8 variants × 3 sizes × 4 corner radii) ── */
body[data-sb-size="sm"] {{ --sb-max: 460px; --sb-h: 40px; --sb-fs: 13.5px; }}
body[data-sb-size="md"] {{ --sb-max: 564px; --sb-h: 46px; --sb-fs: 14px; }}
body[data-sb-size="lg"] {{ --sb-max: 680px; --sb-h: 52px; --sb-fs: 15px; }}

body[data-sb-radius="sharp"] {{ --sb-r: 6px; }}
body[data-sb-radius="rounded"] {{ --sb-r: 14px; }}
body[data-sb-radius="soft"] {{ --sb-r: 20px; }}
body[data-sb-radius="full"] {{ --sb-r: 999px; }}

.search-wrap {{
  position: relative;
  width: 100%;
  max-width: var(--sb-max);
  display: flex;
  flex-direction: column;
  align-items: center;
  z-index: 6;
}}
.search-wrap.hidden {{ display: none; }}
.search {{
  position: relative;
  width: 100%;
  display: flex;
  align-items: center;
  gap: 10px;
  height: var(--sb-h);
  padding: 0 7px 0 16px;
  background: var(--surface);
  border: 1px solid var(--rule);
  border-radius: var(--sb-r);
  transition:
    width 320ms cubic-bezier(0.22, 1.12, 0.36, 1),
    border-color 160ms ease,
    background 180ms ease,
    box-shadow 180ms ease,
    transform 160ms cubic-bezier(0.22, 1, 0.36, 1),
    padding 240ms ease;
}}
.search:focus-within {{ border-color: var(--text); }}
.search-main {{
  flex: 1;
  min-width: 0;
  height: 100%;
  display: flex;
  align-items: center;
  gap: 10px;
}}
.search-ico {{
  width: 16px;
  height: 16px;
  color: var(--muted);
  flex-shrink: 0;
  display: block;
  transition: color 140ms ease, transform 160ms ease;
}}
.search:focus-within .search-ico {{ color: var(--text); }}
.search-prompt {{
  display: none;
  font-family: var(--font-mono);
  font-size: 14px;
  font-weight: 700;
  color: var(--accent);
  line-height: 1;
  flex-shrink: 0;
  user-select: none;
}}
.search-kbd {{
  display: none;
  align-items: center;
  justify-content: center;
  height: 22px;
  min-width: 22px;
  padding: 0 6px;
  border-radius: 6px;
  border: 1px solid var(--rule);
  background: var(--bg);
  color: var(--muted);
  font-family: var(--font-mono);
  font-size: 11px;
  line-height: 1;
  flex-shrink: 0;
  user-select: none;
}}
.eng-wrap {{
  position: relative;
  display: none;
  flex-shrink: 0;
}}
body[data-sb-eng="1"] .eng-wrap {{ display: inline-flex; }}
.eng-pill {{
  appearance: none;
  -webkit-appearance: none;
  height: 26px;
  padding: 0 9px;
  border-radius: 999px;
  border: 1px solid var(--rule);
  background: var(--raised);
  color: var(--muted);
  font-size: 11.5px;
  font-weight: 500;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  cursor: pointer;
  white-space: nowrap;
  transition: color 120ms ease, border-color 120ms ease;
}}
.eng-pill:hover {{ color: var(--text); border-color: var(--ctrl-border); }}
.eng-pill svg {{ width: 11px; height: 11px; opacity: 0.7; }}
.eng-menu {{
  position: absolute;
  top: calc(100% + 8px);
  left: 0;
  min-width: 168px;
  padding: 5px;
  border-radius: 12px;
  background: var(--surface);
  border: 1px solid var(--ctrl-border);
  box-shadow: 0 12px 32px color-mix(in srgb, var(--bg) 68%, transparent);
  display: none;
  flex-direction: column;
  gap: 2px;
  z-index: 30;
}}
.eng-menu.open {{ display: flex; }}
.eng-opt {{
  appearance: none;
  -webkit-appearance: none;
  width: 100%;
  text-align: left;
  padding: 6px 9px;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--muted);
  font-size: 12.5px;
  cursor: pointer;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}}
.eng-opt:hover {{ background: var(--raised); color: var(--text); }}
.eng-opt.active {{ color: var(--text); font-weight: 500; }}
.eng-opt.active::after {{
  content: "";
  width: 6px;
  height: 6px;
  border-radius: 999px;
  background: var(--accent);
}}

.bang-badge {{
  display: none;
  align-items: center;
  height: 24px;
  padding: 0 9px;
  border-radius: 999px;
  background: var(--raised);
  color: var(--accent);
  font-size: 12px;
  font-weight: 600;
  white-space: nowrap;
  flex-shrink: 0;
}}
.bang-badge.on {{ display: inline-flex; }}
.search input {{
  flex: 1;
  min-width: 0;
  background: transparent;
  border: 0;
  outline: 0;
  color: var(--text);
  font-size: var(--sb-fs);
  line-height: 1.2;
  caret-color: var(--accent);
}}
.search input::placeholder {{ color: var(--muted); }}
.search-go {{
  appearance: none;
  -webkit-appearance: none;
  width: calc(var(--sb-h) - 14px);
  height: calc(var(--sb-h) - 14px);
  min-width: 28px;
  min-height: 28px;
  border-radius: calc(var(--sb-r) - 2px);
  border: 0;
  background: var(--text);
  color: var(--bg);
  display: grid;
  place-items: center;
  cursor: pointer;
  flex-shrink: 0;
  transition: opacity 120ms ease, background 140ms ease, color 140ms ease;
}}
.search-go:hover {{ opacity: 0.88; }}
.search-go svg {{ width: 15px; height: 15px; }}
body[data-sb-submit="0"] .search-go {{ display: none; }}
body[data-sb-submit="0"] .search {{ padding-right: 16px; }}

body[data-sb-variant="glass"] .search {{
  background: color-mix(in srgb, var(--surface) 58%, transparent);
  -webkit-backdrop-filter: blur(18px) saturate(145%);
  backdrop-filter: blur(18px) saturate(145%);
  border: 1px solid color-mix(in srgb, var(--text) 16%, transparent);
  box-shadow:
    inset 0 1px 0 color-mix(in srgb, var(--text) 10%, transparent),
    0 10px 30px color-mix(in srgb, var(--bg) 38%, transparent);
}}
body[data-sb-variant="glass"] .search:focus-within {{
  background: color-mix(in srgb, var(--surface) 76%, transparent);
  border-color: color-mix(in srgb, var(--text) 34%, transparent);
}}
body[data-sb-variant="command"] .search {{
  border-radius: min(var(--sb-r), 16px);
  background: var(--surface);
  border: 1px solid var(--ctrl-border);
  box-shadow: 0 12px 34px color-mix(in srgb, var(--bg) 52%, transparent);
  padding-left: 15px;
}}
body[data-sb-variant="command"] .search:focus-within {{
  border-color: var(--accent);
  box-shadow:
    0 12px 34px color-mix(in srgb, var(--bg) 52%, transparent),
    0 0 0 2px color-mix(in srgb, var(--accent) 26%, transparent);
}}
body[data-sb-variant="command"] .search:not(:focus-within):not([data-has-val="1"]) .search-kbd {{
  display: inline-flex;
}}
body[data-sb-variant="minimal"] .search {{
  background: transparent;
  border: 0;
  border-bottom: 1.5px solid var(--ctrl-border);
  border-radius: 0;
  padding: 0 2px;
  box-shadow: none;
}}
body[data-sb-variant="minimal"] .search::after {{
  content: "";
  position: absolute;
  left: 0;
  right: 0;
  bottom: -1.5px;
  height: 2px;
  background: var(--accent);
  transform: scaleX(0);
  transform-origin: center;
  transition: transform 200ms cubic-bezier(0.22, 1, 0.36, 1);
  pointer-events: none;
}}
body[data-sb-variant="minimal"] .search:focus-within::after {{ transform: scaleX(1); }}
body[data-sb-variant="minimal"] .search-go {{
  background: transparent;
  color: var(--muted);
  border-radius: 8px;
}}
body[data-sb-variant="minimal"] .search-go:hover {{ color: var(--text); background: var(--raised); }}
body[data-sb-variant="accent_ring"] .search {{
  background: var(--surface);
  border: 1.5px solid color-mix(in srgb, var(--accent) 52%, var(--rule));
}}
body[data-sb-variant="accent_ring"] .search:focus-within {{
  border-color: var(--accent);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 18%, transparent);
}}
body[data-sb-variant="accent_ring"] .search-go {{ background: var(--accent); color: var(--bg); }}
body[data-sb-variant="terminal"] .search {{
  font-family: var(--font-mono);
  background: color-mix(in srgb, var(--bg) 78%, var(--surface));
  border: 1px solid var(--ctrl-border);
  border-radius: min(var(--sb-r), 10px);
  padding-left: 14px;
}}
body[data-sb-variant="terminal"] .search:focus-within {{ border-color: var(--accent); }}
body[data-sb-variant="terminal"] .search-ico {{ display: none; }}
body[data-sb-variant="terminal"] .search-prompt {{ display: inline-block; }}
body[data-sb-variant="terminal"] .search input {{ font-size: calc(var(--sb-fs) - 0.5px); }}
body[data-sb-variant="terminal"] .search-go {{
  border-radius: 6px;
  background: var(--raised);
  color: var(--accent);
  border: 1px solid var(--rule);
}}
body[data-sb-variant="terminal"] .search-go:hover {{
  border-color: var(--accent);
  background: var(--accent);
  color: var(--bg);
}}
body[data-sb-variant="seek"] .search {{
  border-radius: 999px;
  margin: 0 auto;
  overflow: hidden;
}}
body[data-sb-variant="seek"] .search:not([data-seek-open="1"]) {{
  width: var(--sb-h);
  padding: 0;
  gap: 0;
  justify-content: center;
  cursor: pointer;
  background: color-mix(in srgb, var(--surface) 84%, transparent);
  -webkit-backdrop-filter: blur(12px);
  backdrop-filter: blur(12px);
  border-color: var(--ctrl-border);
}}
body[data-sb-variant="seek"] .search:not([data-seek-open="1"]):hover {{
  transform: scale(1.055);
  border-color: var(--text);
}}
body[data-sb-variant="seek"] .search:not([data-seek-open="1"]):active {{ transform: scale(0.93); }}
body[data-sb-variant="seek"] .search:not([data-seek-open="1"]) .search-ico {{ color: var(--text); }}
body[data-sb-variant="seek"] .search:not([data-seek-open="1"]) .search-main {{ justify-content: center; gap: 0; }}
body[data-sb-variant="seek"] .search:not([data-seek-open="1"]) input,
body[data-sb-variant="seek"] .search:not([data-seek-open="1"]) .search-go,
body[data-sb-variant="seek"] .search:not([data-seek-open="1"]) .eng-wrap,
body[data-sb-variant="seek"] .search:not([data-seek-open="1"]) .bang-badge {{
  width: 0;
  min-width: 0;
  padding: 0;
  margin: 0;
  opacity: 0;
  pointer-events: none;
  flex: 0 0 0;
  overflow: hidden;
}}
body[data-sb-variant="seek"] .search[data-seek-open="1"] {{ width: 100%; overflow: visible; }}
body[data-sb-variant="dual"] .search {{
  background: transparent;
  border: 0;
  padding: 0;
  gap: 10px;
  border-radius: 0;
}}
body[data-sb-variant="dual"] .search-main {{
  background: var(--surface);
  border: 1px solid var(--rule);
  border-radius: var(--sb-r);
  padding: 0 16px;
  transition: border-color 160ms ease;
}}
body[data-sb-variant="dual"] .search:focus-within .search-main {{ border-color: var(--text); }}
body[data-sb-variant="dual"] .search-go {{
  width: var(--sb-h);
  height: var(--sb-h);
  border-radius: var(--sb-r);
  background: var(--accent);
  color: var(--bg);
}}

/* ── Pinned Shortcuts (Tiles | Compact Pills | Icon Only No Card | Frameless No Card | Minimal) ── */
.shortcuts-wrap {{
  width: 100%;
  max-width: 680px;
  margin-top: 30px;
}}
.shortcuts-wrap.hidden {{ display: none; }}
.shortcuts {{
  display: grid;
  grid-template-columns: repeat(var(--sc-cols, 6), minmax(0, 88px));
  justify-content: center;
  gap: 20px 14px;
}}
body[data-sc-style="compact"] .shortcuts {{
  grid-template-columns: repeat(var(--sc-cols, 4), minmax(120px, 168px));
  gap: 10px;
}}
body[data-sc-style="compact"] .sc-item {{ width: 100%; }}
body[data-sc-style="compact"] .sc-link,
body[data-sc-style="compact"] .sc-add-btn {{
  flex-direction: row;
  align-items: center;
  gap: 9px;
  padding: 8px 11px;
  border-radius: 12px;
  background: var(--surface);
  border: 1px solid var(--rule);
  transition: border-color 140ms ease, background 140ms ease;
}}
body[data-sc-style="compact"] .sc-link:hover,
body[data-sc-style="compact"] .sc-add-btn:hover {{
  background: var(--raised);
  border-color: var(--ctrl-border);
}}
body[data-sc-style="compact"] .sc-tile,
body[data-sc-style="compact"] .sc-add-tile {{
  width: 28px;
  height: 28px;
  border-radius: 8px;
  flex-shrink: 0;
  border: 0;
  background: var(--bg);
}}
body[data-sc-style="compact"] .sc-ico {{ width: 18px; height: 18px; }}
body[data-sc-style="compact"] .sc-mono {{ font-size: 13px; }}
body[data-sc-style="compact"] .sc-label {{
  margin-top: 0;
  width: auto;
  flex: 1;
  text-align: left;
  color: var(--text);
}}
body[data-sc-style="minimal"] .sc-label {{ display: none; }}
body[data-sc-style="minimal"] .shortcuts {{ gap: 16px 12px; }}

body[data-sc-style="icon_only"] .shortcuts {{
  grid-template-columns: repeat(var(--sc-cols, 6), minmax(0, 58px));
  gap: 14px 12px;
}}
body[data-sc-style="icon_only"] .sc-item {{ width: 56px; }}
body[data-sc-style="icon_only"] .sc-label {{ display: none; }}
body[data-sc-style="icon_only"] .sc-tile,
body[data-sc-style="frameless"] .sc-tile {{
  width: 44px;
  height: 44px;
  border-radius: 12px;
  background: transparent;
  border: 0;
  box-shadow: none;
  overflow: visible;
}}
body[data-sc-style="icon_only"] .sc-link:hover .sc-tile,
body[data-sc-style="icon_only"] .sc-link:focus-visible .sc-tile,
body[data-sc-style="frameless"] .sc-link:hover .sc-tile,
body[data-sc-style="frameless"] .sc-link:focus-visible .sc-tile {{
  background: transparent;
  border-color: transparent;
}}
body[data-sc-style="icon_only"] .sc-ico,
body[data-sc-style="frameless"] .sc-ico {{
  width: 34px;
  height: 34px;
  border-radius: 9px;
  transition: transform 160ms cubic-bezier(0.22, 1, 0.36, 1), opacity 120ms ease;
}}
body[data-sc-style="icon_only"] .sc-mono,
body[data-sc-style="frameless"] .sc-mono {{
  font-size: 22px;
  font-weight: 600;
  transition: transform 160ms cubic-bezier(0.22, 1, 0.36, 1), color 120ms ease;
}}
body[data-sc-style="icon_only"] .sc-link:hover .sc-ico,
body[data-sc-style="icon_only"] .sc-link:focus-visible .sc-ico,
body[data-sc-style="icon_only"] .sc-link:hover .sc-mono,
body[data-sc-style="icon_only"] .sc-link:focus-visible .sc-mono,
body[data-sc-style="frameless"] .sc-link:hover .sc-ico,
body[data-sc-style="frameless"] .sc-link:focus-visible .sc-ico,
body[data-sc-style="frameless"] .sc-link:hover .sc-mono,
body[data-sc-style="frameless"] .sc-link:focus-visible .sc-mono {{
  transform: translateY(-2px) scale(1.12);
}}
body[data-sc-style="icon_only"] .sc-add-tile,
body[data-sc-style="frameless"] .sc-add-tile {{
  width: 44px;
  height: 44px;
  background: transparent;
  border: 0;
  opacity: 0.52;
  transition: opacity 140ms ease, transform 160ms cubic-bezier(0.22, 1, 0.36, 1), color 140ms ease;
}}
body[data-sc-style="icon_only"] .sc-add-btn:hover .sc-add-tile,
body[data-sc-style="icon_only"] .sc-add-btn:focus-visible .sc-add-tile,
body[data-sc-style="frameless"] .sc-add-btn:hover .sc-add-tile,
body[data-sc-style="frameless"] .sc-add-btn:focus-visible .sc-add-tile {{
  background: transparent;
  border-color: transparent;
  opacity: 1;
  color: var(--text);
  transform: scale(1.1);
}}
body[data-sc-style="icon_only"] .sc-ops {{ top: -8px; right: -6px; }}
.sc-tip {{
  display: none;
  position: absolute;
  top: calc(100% + 6px);
  left: 50%;
  transform: translateX(-50%);
  padding: 3px 8px;
  border-radius: 6px;
  background: var(--surface);
  border: 1px solid var(--ctrl-border);
  color: var(--text);
  font-size: 11px;
  white-space: nowrap;
  pointer-events: none;
  opacity: 0;
  transition: opacity 120ms ease;
  z-index: 12;
}}
body[data-sc-style="icon_only"] .sc-tip {{ display: block; }}
body[data-sc-style="icon_only"] .sc-item:hover .sc-tip,
body[data-sc-style="icon_only"] .sc-link:focus-visible ~ .sc-tip {{ opacity: 1; }}

.sc-item {{
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  width: 84px;
}}
.sc-link {{
  display: flex;
  flex-direction: column;
  align-items: center;
  text-decoration: none;
  color: inherit;
  width: 100%;
  outline: none;
}}
.sc-tile {{
  position: relative;
  width: 64px;
  height: 64px;
  border-radius: 16px;
  background: var(--raised);
  border: 1px solid transparent;
  display: grid;
  place-items: center;
  overflow: hidden;
  transition: border-color 140ms ease, background 140ms ease;
}}
.sc-link:hover .sc-tile,
.sc-link:focus-visible .sc-tile {{
  background: color-mix(in srgb, var(--text) 12%, var(--surface));
  border-color: var(--ctrl-border);
}}
.sc-mono {{
  font-size: 20px;
  font-weight: 500;
  color: var(--text);
  line-height: 1;
  user-select: none;
}}
.sc-ico {{
  position: absolute;
  width: 28px;
  height: 28px;
  border-radius: 6px;
  object-fit: contain;
  opacity: 0;
  transition: opacity 120ms ease;
}}
.sc-ico.loaded {{ opacity: 1; }}
.sc-ico.loaded + .sc-mono {{ opacity: 0; }}
.sc-label {{
  margin-top: 8px;
  width: 82px;
  text-align: center;
  font-size: 13px;
  line-height: 1.3;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  transition: color 120ms ease;
}}
.sc-link:hover .sc-label,
.sc-link:focus-visible .sc-label {{ color: var(--text); }}

.sc-ops {{
  position: absolute;
  top: -6px;
  right: 2px;
  display: flex;
  gap: 3px;
  opacity: 0;
  pointer-events: none;
  transition: opacity 120ms ease;
  z-index: 4;
}}
.sc-item:hover .sc-ops,
.sc-item:focus-within .sc-ops {{ opacity: 1; pointer-events: auto; }}
.sc-op {{
  appearance: none;
  -webkit-appearance: none;
  width: 20px;
  height: 20px;
  border-radius: 999px;
  background: var(--bg);
  border: 1px solid var(--ctrl-border);
  color: var(--muted);
  display: grid;
  place-items: center;
  cursor: pointer;
  padding: 0;
}}
.sc-op svg {{ width: 11px; height: 11px; }}
.sc-op:hover {{ color: var(--text); border-color: var(--text); }}

.sc-add-btn {{
  appearance: none;
  -webkit-appearance: none;
  background: transparent;
  border: 0;
  color: inherit;
  cursor: pointer;
  display: flex;
  flex-direction: column;
  align-items: center;
  width: 100%;
  outline: none;
}}
.sc-add-tile {{
  width: 64px;
  height: 64px;
  border-radius: 16px;
  background: transparent;
  border: 1px dashed var(--ctrl-border);
  color: var(--muted);
  display: grid;
  place-items: center;
  transition: border-color 140ms ease, color 140ms ease, background 140ms ease;
}}
.sc-add-tile svg {{ width: 18px; height: 18px; }}
.sc-add-btn:hover .sc-add-tile,
.sc-add-btn:focus-visible .sc-add-tile {{ background: var(--surface); border-color: var(--text); color: var(--text); }}
.sc-add-btn:hover .sc-label {{ color: var(--text); }}

.sc-editor {{
  display: none;
  margin: 22px auto 0;
  width: 100%;
  max-width: 560px;
  padding: 16px 18px;
  background: var(--surface);
  border: 1px solid var(--rule);
  border-radius: 16px;
}}
.sc-editor.open {{ display: block; }}
.sc-ed-title {{ font-size: 13.5px; font-weight: 500; color: var(--text); margin-bottom: 12px; }}
.sc-ed-row {{ display: grid; grid-template-columns: 1fr 1.4fr auto auto; gap: 8px; align-items: center; }}
.sc-in {{
  appearance: none;
  -webkit-appearance: none;
  height: 34px;
  padding: 0 11px;
  background: var(--raised);
  border: 1px solid var(--ctrl-border);
  border-radius: 8px;
  color: var(--text);
  font-size: 13px;
  outline: none;
  min-width: 0;
  caret-color: var(--accent);
}}
.sc-in:focus {{ border-color: var(--text); }}
.sc-in::placeholder {{ color: var(--muted); }}
.ed-btn {{
  appearance: none;
  -webkit-appearance: none;
  height: 34px;
  padding: 0 13px;
  border-radius: 8px;
  font-size: 13px;
  font-weight: 500;
  cursor: pointer;
  white-space: nowrap;
  border: 1px solid var(--ctrl-border);
  background: var(--raised);
  color: var(--text);
}}
.ed-btn.primary {{ background: var(--text); border-color: var(--text); color: var(--bg); }}
.ed-btn:hover {{ opacity: 0.9; }}

/* ── 8 Visual Animated Dashboard Widgets ── */
@keyframes wgLivePulse {{
  0%, 100% {{ opacity: 1; transform: scale(1); }}
  50% {{ opacity: 0.42; transform: scale(1.38); }}
}}
@keyframes wgSparkDraw {{
  from {{ stroke-dashoffset: 320; }}
  to {{ stroke-dashoffset: 0; }}
}}
@keyframes wgFadeIn {{
  from {{ opacity: 0; transform: translateY(4px); }}
  to {{ opacity: 1; transform: translateY(0); }}
}}
@keyframes wgShimmer {{
  0% {{ background-position: -180% 0; }}
  100% {{ background-position: 180% 0; }}
}}

.widgets-wrap {{
  width: 100%;
  max-width: 900px;
  margin-top: 32px;
}}
.widgets-wrap.hidden {{ display: none; }}
.widgets-grid {{
  display: grid;
  grid-template-columns: repeat(var(--wg-cols, 2), minmax(0, 1fr));
  gap: 14px;
  align-items: stretch;
}}
.wg-card {{
  position: relative;
  overflow: hidden;
  background: var(--surface);
  border: 1px solid var(--rule);
  border-radius: 16px;
  padding: 15px 16px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-width: 0;
  transition: border-color 160ms ease, transform 160ms ease;
  animation: wgFadeIn 220ms ease both;
}}
body.has-anim-bg .wg-card,
body.has-wall .wg-card {{
  background: color-mix(in srgb, var(--surface) 78%, transparent);
  -webkit-backdrop-filter: blur(18px) saturate(140%);
  backdrop-filter: blur(18px) saturate(140%);
}}
.wg-card:hover {{ border-color: var(--ctrl-border); }}
.wg-content {{
  position: relative;
  z-index: 2;
  display: flex;
  flex-direction: column;
  gap: 11px;
  height: 100%;
}}
.wg-head {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}}
.wg-title-wrap {{
  display: flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
}}
.wg-ico {{
  width: 15px;
  height: 15px;
  color: var(--accent);
  flex-shrink: 0;
}}
.wg-title {{
  font-size: 13px;
  font-weight: 600;
  color: var(--text);
  letter-spacing: -0.01em;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.wg-live-dot {{
  width: 6px;
  height: 6px;
  border-radius: 999px;
  background: var(--accent);
  display: inline-block;
  flex-shrink: 0;
  animation: wgLivePulse 2.2s ease-in-out infinite;
}}
.wg-actions {{
  display: flex;
  align-items: center;
  gap: 3px;
  opacity: 0;
  transition: opacity 130ms ease;
  flex-shrink: 0;
}}
.wg-card:hover .wg-actions,
.wg-card:focus-within .wg-actions {{ opacity: 1; }}
.wg-act {{
  appearance: none;
  -webkit-appearance: none;
  width: 22px;
  height: 22px;
  border-radius: 6px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--muted);
  display: grid;
  place-items: center;
  cursor: pointer;
  padding: 0;
}}
.wg-act:hover {{ background: var(--raised); border-color: var(--rule); color: var(--text); }}
.wg-act svg {{ width: 12px; height: 12px; }}

.wg-mini-btn {{
  appearance: none;
  -webkit-appearance: none;
  height: 24px;
  padding: 0 8px;
  border-radius: 7px;
  border: 1px solid var(--rule);
  background: color-mix(in srgb, var(--raised) 82%, transparent);
  color: var(--muted);
  font-size: 11px;
  font-weight: 500;
  cursor: pointer;
  white-space: nowrap;
  transition: color 120ms ease, border-color 120ms ease, background 120ms ease;
}}
.wg-mini-btn:hover {{ color: var(--text); border-color: var(--ctrl-border); }}
.wg-mini-btn.accent {{
  background: var(--accent);
  border-color: var(--accent);
  color: var(--bg);
  font-weight: 600;
}}
.wg-mini-btn.active {{ color: var(--text); border-color: var(--accent); }}
.wg-in {{
  appearance: none;
  -webkit-appearance: none;
  width: 100%;
  height: 30px;
  padding: 0 9px;
  border-radius: 8px;
  border: 1px solid var(--rule);
  background: color-mix(in srgb, var(--bg) 82%, transparent);
  color: var(--text);
  font-size: 12px;
  outline: none;
  caret-color: var(--accent);
}}
.wg-in:focus {{ border-color: var(--accent); }}
.wg-in::placeholder {{ color: var(--muted); }}
.wg-skel {{
  height: 54px;
  border-radius: 10px;
  background: linear-gradient(90deg, var(--bg) 25%, var(--raised) 50%, var(--bg) 75%);
  background-size: 200% 100%;
  animation: wgShimmer 1.6s linear infinite;
}}
.wg-foot {{
  margin-top: auto;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  font-size: 11px;
  color: var(--muted);
}}

/* 1. Live Weather (animated sky scene canvas) */
.w-sky-canvas {{
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  pointer-events: none;
  z-index: 1;
  opacity: 0.72;
}}
.w-hero {{
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 12px;
}}
.w-temp {{
  font-family: var(--font-display);
  font-size: 40px;
  font-weight: 500;
  line-height: 1;
  letter-spacing: -0.03em;
  font-variant-numeric: tabular-nums;
  color: var(--text);
}}
.w-cond {{ font-size: 13px; font-weight: 500; color: var(--text); margin-top: 2px; }}
.w-meta {{ font-size: 11.5px; color: var(--muted); margin-top: 3px; font-variant-numeric: tabular-nums; }}
.w-city-btn {{
  appearance: none;
  border: 0;
  background: transparent;
  color: var(--text);
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 0;
}}
.w-city-btn:hover {{ color: var(--accent); }}
.w-city-box {{
  display: none;
  flex-direction: column;
  gap: 6px;
  padding: 8px;
  border-radius: 10px;
  background: color-mix(in srgb, var(--bg) 92%, transparent);
  border: 1px solid var(--ctrl-border);
}}
.w-city-box.open {{ display: flex; }}
.w-city-hits {{ display: flex; flex-direction: column; gap: 3px; }}
.w-city-hit {{
  appearance: none;
  border: 0;
  background: transparent;
  color: var(--text);
  text-align: left;
  font-size: 12px;
  padding: 5px 7px;
  border-radius: 6px;
  cursor: pointer;
}}
.w-city-hit:hover {{ background: var(--raised); }}
.w-daily {{
  display: flex;
  flex-direction: column;
  gap: 5px;
}}
.w-day-row {{
  display: grid;
  grid-template-columns: 36px 28px 1fr 28px;
  align-items: center;
  gap: 8px;
  font-size: 11.5px;
  font-variant-numeric: tabular-nums;
}}
.w-bar-track {{
  height: 4px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--border) 65%, transparent);
  position: relative;
  overflow: hidden;
}}
.w-bar-fill {{
  position: absolute;
  top: 0;
  bottom: 0;
  border-radius: 999px;
  background: linear-gradient(90deg, var(--muted), var(--accent));
  transition: left 420ms ease, width 420ms ease;
}}

/* 2 & 3. Live Stocks & Crypto (animated SVG sparklines) */
.mkt-list {{
  display: flex;
  flex-direction: column;
  gap: 6px;
}}
.mkt-row {{
  display: grid;
  grid-template-columns: minmax(76px, 1fr) 86px auto;
  align-items: center;
  gap: 10px;
  padding: 6px 8px;
  border-radius: 10px;
  background: color-mix(in srgb, var(--bg) 74%, transparent);
  border: 1px solid var(--rule);
  position: relative;
  transition: border-color 120ms ease;
}}
.mkt-row:hover {{ border-color: var(--ctrl-border); }}
.mkt-sym {{ font-size: 12.5px; font-weight: 600; color: var(--text); line-height: 1.2; }}
.mkt-name {{
  font-size: 10.5px;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.mkt-spark {{
  width: 86px;
  height: 26px;
  display: block;
  overflow: visible;
}}
.mkt-spark path.line {{
  fill: none;
  stroke-width: 1.75;
  stroke-linecap: round;
  stroke-linejoin: round;
  stroke-dasharray: 320;
  animation: wgSparkDraw 820ms cubic-bezier(0.22, 1, 0.36, 1) forwards;
}}
.mkt-spark circle.live-pt {{
  animation: wgLivePulse 2.4s ease-in-out infinite;
  transform-box: fill-box;
  transform-origin: center;
}}
.mkt-right {{ text-align: right; font-variant-numeric: tabular-nums; }}
.mkt-price {{ font-size: 12.5px; font-weight: 600; color: var(--text); line-height: 1.2; }}
.mkt-chg {{
  display: inline-block;
  margin-top: 2px;
  font-size: 10.5px;
  font-weight: 600;
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--raised);
  color: var(--muted);
}}
.mkt-chg.up {{
  background: color-mix(in srgb, var(--accent) 16%, var(--bg));
  color: var(--accent);
}}
.mkt-del {{
  position: absolute;
  top: -6px;
  right: -6px;
  width: 17px;
  height: 17px;
  border-radius: 999px;
  border: 1px solid var(--ctrl-border);
  background: var(--surface);
  color: var(--muted);
  font-size: 11px;
  line-height: 1;
  display: grid;
  place-items: center;
  cursor: pointer;
  opacity: 0;
  transition: opacity 110ms ease;
}}
.mkt-row:hover .mkt-del {{ opacity: 1; }}
.mkt-del:hover {{ color: var(--text); border-color: var(--text); }}
.mkt-add-box {{
  display: none;
  gap: 6px;
  align-items: center;
  flex-wrap: wrap;
}}
.mkt-add-box.open {{ display: flex; }}

/* 4. Air Quality & UV (dual animated SVG arc gauges) */
.gauge-pair {{
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 10px;
}}
.gauge-box {{
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: 10px 8px 8px;
  border-radius: 11px;
  background: color-mix(in srgb, var(--bg) 74%, transparent);
  border: 1px solid var(--rule);
}}
.gauge-svg {{ width: 104px; height: 64px; overflow: visible; }}
.gauge-bg {{ fill: none; stroke: var(--border); stroke-width: 7; stroke-linecap: round; }}
.gauge-arc {{
  fill: none;
  stroke: var(--accent);
  stroke-width: 7;
  stroke-linecap: round;
  transition: stroke-dashoffset 820ms cubic-bezier(0.22, 1, 0.36, 1);
}}
.gauge-num {{
  font-family: var(--font-display);
  font-size: 20px;
  font-weight: 600;
  fill: var(--text);
  font-variant-numeric: tabular-nums;
}}
.gauge-lbl {{ font-size: 11px; color: var(--muted); margin-top: 2px; }}
.aqi-bars {{ display: grid; grid-template-columns: repeat(3, 1fr); gap: 7px; }}
.aqi-mini {{
  padding: 6px 8px;
  border-radius: 8px;
  background: color-mix(in srgb, var(--bg) 74%, transparent);
  border: 1px solid var(--rule);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}}
.aqi-mini strong {{ display: block; font-size: 13px; color: var(--text); }}

/* 5. FX Currency Pulse */
.fx-bar {{
  display: flex;
  align-items: center;
  gap: 6px;
}}
.fx-pills {{ display: flex; gap: 4px; flex-wrap: wrap; }}

/* 6. Solar & Lunar Orbit */
.solar-stage {{
  display: grid;
  grid-template-columns: 1.35fr 0.85fr;
  gap: 10px;
  align-items: center;
}}
.solar-arc-box, .moon-box {{
  padding: 10px;
  border-radius: 11px;
  background: color-mix(in srgb, var(--bg) 74%, transparent);
  border: 1px solid var(--rule);
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
}}
.solar-times {{
  width: 100%;
  display: flex;
  justify-content: space-between;
  font-size: 11px;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}}

/* 7. Chronograph Dial (60fps sweeping canvas watch) */
.chrono-wrap {{
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 4px 2px;
}}
.chrono-canvas {{
  width: 122px;
  height: 122px;
  flex-shrink: 0;
  display: block;
}}
.chrono-info {{ flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 6px; }}
.chrono-dig {{
  font-family: var(--font-display);
  font-size: 26px;
  font-weight: 500;
  line-height: 1.1;
  font-variant-numeric: tabular-nums;
  color: var(--text);
}}
.chrono-sub {{ font-size: 12px; color: var(--muted); }}
.chrono-zones {{ display: flex; flex-wrap: wrap; gap: 4px; margin-top: 2px; }}

/* 8. Calendar & Progress Rings */
.cal-stage {{
  display: grid;
  grid-template-columns: 118px 1fr;
  gap: 14px;
  align-items: center;
}}
.rings-box {{
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
}}
.rings-svg {{ width: 104px; height: 104px; display: block; }}
.ring-track {{ fill: none; stroke: var(--border); stroke-width: 6; opacity: 0.5; }}
.ring-val {{
  fill: none;
  stroke-width: 6;
  stroke-linecap: round;
  transform: rotate(-90deg);
  transform-origin: 52px 52px;
  transition: stroke-dashoffset 860ms cubic-bezier(0.22, 1, 0.36, 1);
}}
.ring-legend {{
  display: flex;
  gap: 8px;
  font-size: 10.5px;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}}
.cal-grid {{
  display: grid;
  grid-template-columns: repeat(7, 1fr);
  gap: 3px;
  text-align: center;
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}}
.cal-dow {{ font-size: 10px; color: var(--muted); padding-bottom: 3px; font-weight: 600; }}
.cal-day {{
  height: 22px;
  display: grid;
  place-items: center;
  border-radius: 6px;
  color: var(--muted);
}}
.cal-day.cur {{ color: var(--text); }}
.cal-day.today {{
  background: var(--accent);
  color: var(--bg);
  font-weight: 700;
}}

/* ── Quiet Bottom-Right Customize Trigger & Home Studio Drawer ── */
.home-fab {{
  position: fixed;
  right: 18px;
  bottom: 18px;
  z-index: 20;
  appearance: none;
  -webkit-appearance: none;
  height: 34px;
  padding: 0 12px;
  border-radius: 999px;
  border: 1px solid var(--rule);
  background: color-mix(in srgb, var(--surface) 84%, transparent);
  -webkit-backdrop-filter: blur(12px);
  backdrop-filter: blur(12px);
  color: var(--muted);
  font-size: 12px;
  font-weight: 500;
  display: inline-flex;
  align-items: center;
  gap: 7px;
  cursor: pointer;
  opacity: 0.72;
  transition: opacity 140ms ease, color 140ms ease, border-color 140ms ease, transform 140ms ease;
}}
.home-fab:hover, .home-fab:focus-visible {{
  opacity: 1;
  color: var(--text);
  border-color: var(--ctrl-border);
  transform: translateY(-1px);
}}
.home-fab svg {{ width: 14px; height: 14px; }}

.home-drawer-backdrop {{
  position: fixed;
  inset: 0;
  z-index: 35;
  background: color-mix(in srgb, var(--bg) 42%, transparent);
  opacity: 0;
  pointer-events: none;
  transition: opacity 180ms ease;
}}
.home-drawer-backdrop.open {{ opacity: 1; pointer-events: auto; }}
.home-drawer {{
  position: fixed;
  top: 12px;
  right: 12px;
  bottom: 12px;
  width: min(358px, calc(100vw - 24px));
  z-index: 40;
  background: var(--surface);
  border: 1px solid var(--ctrl-border);
  border-radius: 16px;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  transform: translateX(calc(100% + 24px));
  transition: transform 220ms cubic-bezier(0.22, 1, 0.36, 1);
  box-shadow: 0 18px 48px color-mix(in srgb, var(--bg) 72%, transparent);
}}
.home-drawer.open {{ transform: translateX(0); }}
.dr-head {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 14px 16px 10px;
  border-bottom: 1px solid var(--rule);
}}
.dr-title {{ font-size: 14px; font-weight: 600; color: var(--text); }}
.dr-close {{
  appearance: none;
  width: 28px;
  height: 28px;
  border-radius: 8px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--muted);
  display: grid;
  place-items: center;
  cursor: pointer;
}}
.dr-close:hover {{ background: var(--raised); border-color: var(--rule); color: var(--text); }}
.dr-tabs {{
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 4px;
  padding: 8px 14px;
  border-bottom: 1px solid var(--rule);
  background: var(--bg);
}}
.dr-tab {{
  appearance: none;
  height: 28px;
  border-radius: 7px;
  border: 0;
  background: transparent;
  color: var(--muted);
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
}}
.dr-tab:hover {{ color: var(--text); }}
.dr-tab.active {{ background: var(--surface); color: var(--text); border: 1px solid var(--rule); }}
.dr-body {{
  flex: 1;
  overflow-y: auto;
  padding: 14px 16px 18px;
  display: flex;
  flex-direction: column;
  gap: 14px;
  scrollbar-width: thin;
}}
.dr-sec-lbl {{
  font-size: 11.5px;
  font-weight: 600;
  color: var(--muted);
  margin-bottom: 7px;
  display: flex;
  align-items: center;
  justify-content: space-between;
}}
.dr-seg {{ display: flex; gap: 5px; flex-wrap: wrap; }}
.dr-chip {{
  appearance: none;
  flex: 1;
  min-width: 56px;
  height: 30px;
  padding: 0 9px;
  border-radius: 8px;
  border: 1px solid var(--rule);
  background: var(--bg);
  color: var(--muted);
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
  white-space: nowrap;
}}
.dr-chip:hover {{ color: var(--text); border-color: var(--ctrl-border); }}
.dr-chip.active {{ background: var(--raised); border-color: var(--accent); color: var(--text); }}
.dr-var-grid {{ display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; }}
.dr-var-card {{
  appearance: none;
  padding: 9px 10px;
  border-radius: 10px;
  border: 1px solid var(--rule);
  background: var(--bg);
  color: var(--text);
  text-align: left;
  cursor: pointer;
  display: flex;
  flex-direction: column;
  gap: 6px;
}}
.dr-var-card:hover {{ border-color: var(--ctrl-border); }}
.dr-var-card.active {{
  border-color: var(--accent);
  background: color-mix(in srgb, var(--accent) 9%, var(--bg));
}}
.dr-var-name {{ font-size: 12px; font-weight: 500; color: var(--text); }}
.dr-var-mini {{ height: 18px; width: 100%; display: flex; align-items: center; justify-content: center; }}
.dr-row {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 8px 0;
  border-top: 1px solid var(--rule);
  font-size: 12.5px;
}}
.dr-row:first-child {{ border-top: 0; padding-top: 0; }}
.dr-wg-item {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 9px 10px;
  border-radius: 10px;
  border: 1px solid var(--rule);
  background: var(--bg);
}}
.dr-wg-item.active {{ border-color: color-mix(in srgb, var(--accent) 55%, var(--rule)); }}
.dr-wg-name {{ font-size: 12.5px; font-weight: 500; color: var(--text); }}
.dr-wg-desc {{ font-size: 11px; color: var(--muted); line-height: 1.35; margin-top: 2px; }}
.dr-foot {{
  padding: 10px 14px;
  border-top: 1px solid var(--rule);
  background: var(--bg);
  display: flex;
  justify-content: space-between;
  align-items: center;
}}
.dr-link {{
  appearance: none;
  border: 0;
  background: transparent;
  color: var(--muted);
  font-size: 12px;
  cursor: pointer;
  padding: 4px 2px;
}}
.dr-link:hover {{ color: var(--text); }}

@media (max-width: 720px) {{
  .canvas {{ padding: 36px 16px 72px; justify-content: flex-start; }}
  .clock {{ font-size: 24px; }}
  .shortcuts {{ grid-template-columns: repeat(3, minmax(0, 1fr)); justify-content: center; gap: 18px 10px; }}
  .sc-item {{ width: 100%; }}
  .sc-label {{ width: 100%; max-width: 88px; }}
  .sc-ed-row {{ grid-template-columns: 1fr; }}
  .widgets-grid {{ grid-template-columns: 1fr; }}
  .solar-stage, .cal-stage {{ grid-template-columns: 1fr; }}
  .home-fab span {{ display: none; }}
  .home-fab {{ padding: 0 10px; }}
}}
@media (prefers-reduced-motion: reduce) {{
  * {{ transition: none !important; animation: none !important; }}
}}
</style>
</head>
<body>
<div class="bg-layer" aria-hidden="true">
  <div class="bg-wall" id="bgWall"></div>
  <div class="bg-scrim" id="bgScrim"></div>
  <div class="bg-grid"></div>
  <div class="bg-glow"></div>
  <div class="bg-rb-host" id="bgCanvas" aria-hidden="true"></div>
  <iframe class="bg-custom-frame" id="bgCustomFrame" sandbox="allow-scripts" title="Custom background" aria-hidden="true"></iframe>
</div>
<main class="canvas">
  <header class="time-head" id="timeHead">
    <p class="greeting hidden" id="greetingLine"></p>
    <h1 class="clock" id="clock">00:00</h1>
    <p class="date-line" id="dateLine">Ready</p>
  </header>

  <section class="search-wrap" id="searchWrap" aria-label="Search">
    <form class="search" id="sf" data-seek-open="0" data-has-val="0">
      <div class="search-main">
        {search_svg}
        <span class="search-prompt" aria-hidden="true">&gt;</span>
        <div class="eng-wrap" id="engWrap">
          <button class="eng-pill" id="engPill" type="button" aria-haspopup="listbox" aria-expanded="false">
            <span id="engPillLbl">{eng_label}</span>
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
          </button>
          <div class="eng-menu" id="engMenu" role="listbox" aria-label="Search engine"></div>
        </div>
        <span class="bang-badge" id="bb"></span>
        <input id="q" type="text" autofocus autocomplete="off" placeholder="Search with {eng_label} or enter address" aria-label="Search or enter address" />
        <kbd class="search-kbd" aria-hidden="true">/</kbd>
      </div>
      <button class="search-go" type="submit" aria-label="Search">
        {forward_svg}
      </button>
    </form>
  </section>

  <section class="shortcuts-wrap" id="shortcutsWrap" aria-label="Pinned shortcuts">
    <div class="shortcuts" id="shortcutsGrid"></div>
    <form class="sc-editor" id="scEditor">
      <div class="sc-ed-title" id="scEdTitle">Add shortcut</div>
      <div class="sc-ed-row">
        <input class="sc-in" id="scName" type="text" placeholder="Name" autocomplete="off" aria-label="Shortcut name" />
        <input class="sc-in" id="scUrl" type="text" placeholder="https://github.com" autocomplete="off" required aria-label="Shortcut URL" />
        <button class="ed-btn primary" type="submit">Save</button>
        <button class="ed-btn" id="scCancel" type="button">Cancel</button>
      </div>
    </form>
  </section>

  <section class="widgets-wrap hidden" id="widgetsWrap" aria-label="Home widgets">
    <div class="widgets-grid" id="widgetsGrid"></div>
  </section>
</main>

<button class="home-fab" id="homeFab" type="button" aria-label="Customize home screen and widgets">
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><path d="M17.5 14v7M14 17.5h7"/></svg>
  <span>Customize</span>
</button>

<div class="home-drawer-backdrop" id="drawerBackdrop"></div>
<aside class="home-drawer" id="homeDrawer" aria-label="Customize Home Screen" aria-hidden="true">
  <div class="dr-head">
    <div class="dr-title">Home Studio</div>
    <button class="dr-close" id="drClose" type="button" aria-label="Close">
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M18 6L6 18M6 6l12 12"/></svg>
    </button>
  </div>
  <div class="dr-tabs" role="tablist">
    <button class="dr-tab active" type="button" data-dr-tab="widgets" role="tab">Widgets</button>
    <button class="dr-tab" type="button" data-dr-tab="search" role="tab">Search</button>
    <button class="dr-tab" type="button" data-dr-tab="shortcuts" role="tab">Shortcuts</button>
    <button class="dr-tab" type="button" data-dr-tab="backdrop" role="tab">Backdrop</button>
  </div>
  <div class="dr-body" id="drBody"></div>
  <div class="dr-foot">
    <button class="dr-link" id="drOpenSettings" type="button">Shell backgrounds, wallpapers &amp; settings →</button>
  </div>
</aside>

<script>{home_bg_js}</script>
{initial_bg_script}
<script>
const SEARCH_ENGINES = {engines_json};
let ACTIVE_ENGINE_ID = {active_engine_json};
const BANGS = {bang_map_json};
const HOME_CATALOG = {home_catalog_json};
let PLUS_SVG = {plus_svg_json};
let SHORTCUTS = {shortcuts_json};
let HOME_CFG = {home_json};
let WIDGET_PREFS = {widget_prefs_json};
let HOME_FEEDS = {feeds_cache_json};
let FOCUS_REPORT = {focus_report_json};
let CUSTOM_STUDIO = {custom_studio_json};
let BG_PAL = {init_pal_json};
const BG_CTRL = window.__zenkoMountHomeBg ? window.__zenkoMountHomeBg(document.getElementById('bgCanvas')) : null;
if (BG_CTRL) BG_CTRL.setPalette(BG_PAL);
let mountedCustomBgId = '';

let editingId = null;
let drawerOpen = false;
let drawerTab = 'widgets';
let weatherCityOpen = false;
let weatherCityResults = [];
let stockAddOpen = false;
let cryptoAddOpen = false;
let fxAmount = 100;
let widgetRafIds = [];
let feedsFetchPending = false;
let citySearchTimer = null;

const sf = document.getElementById('sf');
const q = document.getElementById('q');
const bb = document.getElementById('bb');
const engPill = document.getElementById('engPill');
const engPillLbl = document.getElementById('engPillLbl');
const engMenu = document.getElementById('engMenu');
const timeHeadEl = document.getElementById('timeHead');
const greetingEl = document.getElementById('greetingLine');
const clockEl = document.getElementById('clock');
const dateEl = document.getElementById('dateLine');
const searchWrapEl = document.getElementById('searchWrap');
const shortcutsWrapEl = document.getElementById('shortcutsWrap');
const widgetsWrapEl = document.getElementById('widgetsWrap');
const widgetsGridEl = document.getElementById('widgetsGrid');
const bgWallEl = document.getElementById('bgWall');
const bgCustomFrameEl = document.getElementById('bgCustomFrame');
const gridEl = document.getElementById('shortcutsGrid');
const editorEl = document.getElementById('scEditor');
const edTitleEl = document.getElementById('scEdTitle');
const nameIn = document.getElementById('scName');
const urlIn = document.getElementById('scUrl');
const homeFabEl = document.getElementById('homeFab');
const drawerEl = document.getElementById('homeDrawer');
const drawerBackdropEl = document.getElementById('drawerBackdrop');
const drBodyEl = document.getElementById('drBody');

function postInternal(payload) {{
  try {{
    if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.zenkoInternal) {{
      window.webkit.messageHandlers.zenkoInternal.postMessage(payload);
    }}
  }} catch (_) {{}}
}}

function esc(s) {{
  return String(s || '').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;').replace(/'/g,'&#39;');
}}

function safeHref(u) {{
  const s = String(u || '').trim();
  return /^https?:\/\//i.test(s) ? s : '';
}}

function hostOf(u) {{
  try {{ return new URL(u).hostname.replace(/^www\./, ''); }}
  catch (_) {{ return u.replace(/^https?:\/\//i, '').replace(/^www\./, '').split(/[/?#]/)[0] || ''; }}
}}

function originOf(u) {{
  try {{ return new URL(u).origin; }} catch (_) {{ return ''; }}
}}

function monogramOf(title, host) {{
  const src = String(title || host || 'Z').trim();
  const m = src.match(/[A-Za-z0-9]/);
  return m ? m[0].toUpperCase() : 'Z';
}}

function activeEngineObj() {{
  return SEARCH_ENGINES.find((e) => e.id === ACTIVE_ENGINE_ID) || SEARCH_ENGINES[0] || {{
    id: 'duckduckgo', label: 'DuckDuckGo', tpl: 'https://duckduckgo.com/?q={{query}}'
  }};
}}

function syncSearchPlaceholder() {{
  const eng = activeEngineObj();
  const custom = String((HOME_CFG && HOME_CFG.search_placeholder) || '').trim();
  q.placeholder = custom || ('Search with ' + eng.label + ' or enter address');
  if (engPillLbl) engPillLbl.textContent = eng.label.replace(' Search', '');
}}

function renderEngineMenu() {{
  if (!engMenu) return;
  engMenu.innerHTML = SEARCH_ENGINES.map((e) => `
    <button class="eng-opt${{e.id === ACTIVE_ENGINE_ID ? ' active' : ''}}" type="button" data-pick-engine="${{esc(e.id)}}">
      <span>${{esc(e.label)}}</span>
    </button>
  `).join('');
}}

function updateClock() {{
  const now = new Date();
  const h24 = now.getHours();
  const mm = String(now.getMinutes()).padStart(2, '0'); // taste-skill-ignore: clock time
  if (HOME_CFG && HOME_CFG.clock_24h === false) {{
    const suffix = h24 >= 12 ? ' PM' : ' AM';
    const h12 = (h24 % 12) || 12;
    clockEl.textContent = String(h12) + ':' + mm + suffix;
  }} else {{
    const hh = String(h24).padStart(2, '0'); // taste-skill-ignore: clock time
    clockEl.textContent = hh + ':' + mm;
  }}
  dateEl.textContent = now.toLocaleDateString(undefined, {{ weekday: 'long', month: 'short', day: 'numeric' }});
}}

function requestHomeFeeds(force) {{
  const active = Array.isArray(HOME_CFG && HOME_CFG.widgets) ? HOME_CFG.widgets : [];
  const needsNet = active.some((w) => ['weather', 'solar_orbit', 'air_quality', 'stocks', 'crypto', 'currency'].includes(w));
  if (!needsNet) return;
  feedsFetchPending = true;
  postInternal({{ op: 'home_feeds_fetch', force: Boolean(force) }});
}}

function saveWidgetPrefs(patch, refetchForce) {{
  WIDGET_PREFS = Object.assign({{}}, WIDGET_PREFS || {{}}, patch || {{}});
  postInternal({{ op: 'home_widgets_data_save', data: WIDGET_PREFS, refetch: Boolean(refetchForce) }});
  renderWidgets();
}}

function persistHomePatch(patch, extra) {{
  HOME_CFG = Object.assign({{}}, HOME_CFG, patch || {{}});
  applyHomeConfig(HOME_CFG);
  postInternal(Object.assign({{ op: 'home_update', home: HOME_CFG }}, extra || {{}}));
  if (patch && Array.isArray(patch.widgets)) requestHomeFeeds(false);
  if (drawerOpen) renderDrawerBody();
}}

function buildSandboxedCssVars(pal) {{
  const p = pal || BG_PAL || {{}};
  const cs = getComputedStyle(document.documentElement);
  const fUi = cs.getPropertyValue('--font-ui').trim() || 'system-ui, sans-serif';
  const fMono = cs.getPropertyValue('--font-mono').trim() || 'ui-monospace, monospace';
  return `:root{{color-scheme:${{p.scheme || 'dark'}};--bg:${{p.bg || '#0a0a0b'}};--surface:${{p.surface || '#141417'}};--border:${{p.border || '#26262b'}};--text:${{p.text || '#f5f5f6'}};--muted:${{p.muted || '#a1a1aa'}};--accent:${{p.accent || '#ea5829'}};--raised:color-mix(in srgb,var(--text) 7%,var(--surface));--font-ui:${{fUi}};--font-mono:${{fMono}};}}`;
}}

function safeScriptPayload(obj) {{
  return JSON.stringify(obj == null ? {{}} : obj).replace(/</g, '\\u003c').replace(/>/g, '\\u003e').replace(/&/g, '\\u0026');
}}

function safeInlineScript(code) {{
  return String(code || '').replace(/<\/script/gi, '<\\/script');
}}

function buildCustomBgSrcdoc(spec, pal) {{
  const pJson = safeScriptPayload(pal || BG_PAL);
  const vars = buildSandboxedCssVars(pal);
  const userCss = String(spec.css || '').replace(/<\/style/gi, '<\\/style');
  const userHtml = String(spec.html || '');
  const userJs = safeInlineScript(spec.script || '');
  return `<!doctype html><html><head><meta charset="utf-8"><style>${{vars}}*{{box-sizing:border-box;margin:0;padding:0;}}html,body{{width:100%;height:100%;overflow:hidden;background:var(--bg);color:var(--text);font-family:var(--font-ui);}}#zenkoBgCanvas{{position:fixed;inset:0;width:100%;height:100%;display:block;}}${{userCss}}</style></head><body><canvas id="zenkoBgCanvas"></canvas>${{userHtml}}<script>window.ZENKO_THEME=${{pJson}};window.addEventListener('message',(e)=>{{const m=e&&e.data;if(!m||m.type!=='zenko-theme'||!m.theme)return;window.ZENKO_THEME=m.theme;const r=document.documentElement.style;if(m.theme.scheme)r.colorScheme=m.theme.scheme;for(const k of ['bg','surface','border','text','muted','accent'])if(m.theme[k])r.setProperty('--'+k,m.theme[k]);if(typeof window.onZenkoTheme==='function')try{{window.onZenkoTheme(m.theme);}}catch(_){{}}}});try{{${{userJs}}}}catch(err){{console.error(err);}}if(typeof window.render==='function'){{const cv=document.getElementById('zenkoBgCanvas');const ctx=cv&&cv.getContext('2d');if(ctx){{const loop=(ts)=>{{const dpr=Math.min(window.devicePixelRatio||1,2);const w=Math.max(1,window.innerWidth),h=Math.max(1,window.innerHeight);if(cv.width!==Math.round(w*dpr)||cv.height!==Math.round(h*dpr)){{cv.width=Math.round(w*dpr);cv.height=Math.round(h*dpr);}}ctx.setTransform(dpr,0,0,dpr,0,0);try{{window.render(ctx,w,h,ts*0.001,window.ZENKO_THEME);}}catch(_){{}}requestAnimationFrame(loop);}};requestAnimationFrame(loop);}}}}<\/script></body></html>`;
}}

function buildCustomWidgetSrcdoc(spec, pal) {{
  const pJson = safeScriptPayload(pal || BG_PAL);
  const dJson = safeScriptPayload(spec.data == null ? {{}} : spec.data);
  const vars = buildSandboxedCssVars(pal);
  const userCss = String(spec.css || '').replace(/<\/style/gi, '<\\/style');
  const userHtml = String(spec.html || '');
  const userJs = safeInlineScript(spec.script || '');
  return `<!doctype html><html><head><meta charset="utf-8"><style>${{vars}}*{{box-sizing:border-box;margin:0;padding:0;}}html,body{{width:100%;height:100%;overflow:hidden;background:transparent;color:var(--text);font:13px/1.45 var(--font-ui);-webkit-font-smoothing:antialiased;}}${{userCss}}</style></head><body>${{userHtml}}<script>window.ZENKO_THEME=${{pJson}};window.ZENKO_DATA=${{dJson}};window.addEventListener('message',(e)=>{{const m=e&&e.data;if(!m)return;if(m.type==='zenko-theme'&&m.theme){{window.ZENKO_THEME=m.theme;const r=document.documentElement.style;if(m.theme.scheme)r.colorScheme=m.theme.scheme;for(const k of ['bg','surface','border','text','muted','accent'])if(m.theme[k])r.setProperty('--'+k,m.theme[k]);if(typeof window.onZenkoTheme==='function')try{{window.onZenkoTheme(m.theme);}}catch(_){{}}}}else if(m.type==='zenko-data'){{window.ZENKO_DATA=m.data;if(typeof window.onZenkoData==='function')try{{window.onZenkoData(m.data);}}catch(_){{}}}}}});try{{${{userJs}}}}catch(err){{console.error(err);}}<\/script></body></html>`;
}}

function broadcastThemeToSandboxedFrames() {{
  const msg = {{ type: 'zenko-theme', theme: BG_PAL }};
  if (bgCustomFrameEl && bgCustomFrameEl.contentWindow) {{
    try {{ bgCustomFrameEl.contentWindow.postMessage(msg, '*'); }} catch (_) {{}}
  }}
  document.querySelectorAll('.wg-custom-frame').forEach((fr) => {{
    if (fr.contentWindow) {{
      try {{ fr.contentWindow.postMessage(msg, '*'); }} catch (_) {{}}
    }}
  }});
}}

function applyHomeConfig(cfg) {{
  HOME_CFG = Object.assign({{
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
  }}, cfg || {{}});
  if (!Array.isArray(HOME_CFG.widgets)) HOME_CFG.widgets = [];

  const showClock = HOME_CFG.show_clock !== false;
  const showDate = HOME_CFG.show_date !== false && showClock;
  const greet = String(HOME_CFG.greeting_text || '').trim();

  clockEl.classList.toggle('hidden', !showClock);
  dateEl.classList.toggle('hidden', !showDate);
  greetingEl.textContent = greet;
  greetingEl.classList.toggle('hidden', !greet);
  greetingEl.classList.toggle('solo', Boolean(greet) && !showClock);
  timeHeadEl.classList.toggle('hidden', !showClock && !greet);

  searchWrapEl.classList.toggle('hidden', HOME_CFG.show_search_bar === false);
  shortcutsWrapEl.classList.toggle('hidden', HOME_CFG.show_shortcuts === false);

  document.body.dataset.sbVariant = String(HOME_CFG.search_variant || 'pill');
  document.body.dataset.sbSize = String(HOME_CFG.search_size || 'md');
  document.body.dataset.sbRadius = String(HOME_CFG.search_radius || 'full');
  document.body.dataset.sbEng = HOME_CFG.search_show_engine_badge ? '1' : '0';
  document.body.dataset.sbSubmit = HOME_CFG.search_show_submit === false ? '0' : '1';
  if (HOME_CFG.search_variant === 'seek') {{
    const hasText = Boolean((q.value || '').trim());
    if (!hasText && document.activeElement === q) q.blur();
    sf.dataset.seekOpen = hasText ? '1' : '0';
  }} else {{
    sf.dataset.seekOpen = '1';
  }}
  syncSearchPlaceholder();
  renderEngineMenu();

  const cols = Number(HOME_CFG.shortcut_columns) || 6;
  const style = String(HOME_CFG.shortcut_style || 'tiles');
  const effCols = style === 'compact' ? Math.min(cols, 4) : cols;
  document.documentElement.style.setProperty('--sc-cols', String(effCols));
  document.body.dataset.scStyle = style;
  document.body.dataset.align = String(HOME_CFG.alignment || 'center');
  document.body.dataset.backdrop = String(HOME_CFG.backdrop || 'flat');

  const wgCols = Math.max(1, Math.min(3, Number(HOME_CFG.widget_columns) || 2));
  document.documentElement.style.setProperty('--wg-cols', String(wgCols));

  const dim = Math.max(0, Math.min(90, Number(HOME_CFG.wallpaper_dim ?? 55))) / 100;
  const blurPx = Math.max(0, Math.min(24, Number(HOME_CFG.wallpaper_blur ?? 0)));
  document.documentElement.style.setProperty('--wall-dim', String(dim));
  document.documentElement.style.setProperty('--wall-blur', blurPx + 'px');
  const wp = String(HOME_CFG.wallpaper_url || '').trim();
  const safeWp = wp && (wp.startsWith('zenko://asset/') || wp.startsWith('https://') || wp.startsWith('http://') || wp.startsWith('data:image/'));
  if (HOME_CFG.backdrop === 'custom' && safeWp) {{
    bgWallEl.style.backgroundImage = 'url("' + wp.replace(/["\\\r\n]/g, '') + '")';
    document.body.classList.add('has-wall');
  }} else {{
    bgWallEl.style.backgroundImage = '';
    document.body.classList.remove('has-wall');
  }}
  const bdId = String(HOME_CFG.backdrop || 'flat');
  const customBg = (CUSTOM_STUDIO && Array.isArray(CUSTOM_STUDIO.backgrounds))
    ? CUSTOM_STUDIO.backgrounds.find((b) => b.id === bdId)
    : null;
  if (customBg && bgCustomFrameEl) {{
    if (mountedCustomBgId !== customBg.id) {{
      mountedCustomBgId = customBg.id;
      bgCustomFrameEl.srcdoc = buildCustomBgSrcdoc(customBg, BG_PAL);
    }}
    document.body.classList.add('has-custom-bg', 'has-anim-bg');
    if (BG_CTRL) BG_CTRL.setMode('flat');
  }} else {{
    if (mountedCustomBgId && bgCustomFrameEl) {{
      mountedCustomBgId = '';
      bgCustomFrameEl.removeAttribute('srcdoc');
    }}
    document.body.classList.remove('has-custom-bg');
    const isAnim = !!(BG_CTRL && BG_CTRL.isAnimated(bdId));
    document.body.classList.toggle('has-anim-bg', isAnim);
    if (BG_CTRL) BG_CTRL.setMode(bdId);
  }}
  updateClock();
  renderWidgets();
}}
window.__zenkoApplyHomeConfig = applyHomeConfig;

/* ── Visual Animated Widget Helpers ── */
const WG_ICONS = {{
  weather: '<svg class="wg-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M6.3 17.7l-1.4 1.4M19.1 4.9l-1.4 1.4"/></svg>',
  stocks: '<svg class="wg-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 17l6-6 4 4 8-8"/><path d="M15 7h6v6"/></svg>',
  crypto: '<svg class="wg-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M9.5 8h4a2 2 0 0 1 0 4h-4h4.5a2 2 0 0 1 0 4H9.5V8z"/></svg>',
  air_quality: '<svg class="wg-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M9.6 4.6A2 2 0 1 1 11 8H2"/><path d="M12.6 19.4A2 2 0 1 0 14 16H2"/><path d="M17.7 7.7A2.5 2.5 0 1 1 19.5 12H2"/></svg>',
  currency: '<svg class="wg-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M17 3l4 4-4 4"/><path d="M3 7h18"/><path d="M7 21l-4-4 4-4"/><path d="M21 17H3"/></svg>',
  solar_orbit: '<svg class="wg-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v2M5.6 5.6l1.4 1.4M18.4 5.6l-1.4 1.4M2 18h20"/><path d="M6 18a6 6 0 0 1 12 0"/></svg>',
  analog_clock: '<svg class="wg-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/></svg>',
  calendar_rings: '<svg class="wg-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="18" rx="2"/><path d="M16 2v4M8 2v4M3 10h18"/></svg>',
  focus_time: '<svg class="wg-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></svg>',
}};

function wmoDescribe(code) {{
  const c = Number(code) || 0;
  if (c === 0) return {{ label: 'Clear Sky', kind: 'clear' }};
  if (c <= 2) return {{ label: 'Partly Cloudy', kind: 'partly' }};
  if (c === 3) return {{ label: 'Overcast', kind: 'cloud' }};
  if (c === 45 || c === 48) return {{ label: 'Misty Fog', kind: 'cloud' }};
  if ((c >= 51 && c <= 67) || (c >= 80 && c <= 82)) return {{ label: 'Rain Showers', kind: 'rain' }};
  if ((c >= 71 && c <= 77) || c === 85 || c === 86) return {{ label: 'Snowfall', kind: 'snow' }};
  if (c >= 95) return {{ label: 'Thunderstorm', kind: 'storm' }};
  return {{ label: 'Fair', kind: 'partly' }};
}}

function fmtTemp(c) {{
  const n = Number(c);
  if (!Number.isFinite(n)) return '--';
  const v = (WIDGET_PREFS && WIDGET_PREFS.temp_unit === 'f') ? (n * 9 / 5 + 32) : n;
  return Math.round(v) + '°';
}}

function fmtMoney(n, sym) {{
  const v = Number(n);
  if (!Number.isFinite(v)) return '--';
  const p = sym || '$';
  if (v >= 1000) return p + v.toLocaleString(undefined, {{ maximumFractionDigits: 0 }});
  if (v >= 1) return p + v.toLocaleString(undefined, {{ minimumFractionDigits: 2, maximumFractionDigits: 2 }});
  return p + v.toFixed(4);
}}

function buildSparklineSvg(points, positive, fillArea, uid) {{
  const arr = (Array.isArray(points) ? points : []).map(Number).filter(Number.isFinite);
  if (arr.length < 2) return '';
  const w = 86, h = 26, pad = 3;
  const lo = Math.min(...arr), hi = Math.max(...arr);
  const span = Math.max(hi - lo, 1e-9);
  const coords = arr.map((v, i) => [
    pad + (i / (arr.length - 1)) * (w - pad * 2),
    (h - pad) - ((v - lo) / span) * (h - pad * 2),
  ]);
  const d = coords.map(([x, y], i) => (i === 0 ? 'M' : 'L') + x.toFixed(1) + ' ' + y.toFixed(1)).join(' ');
  const last = coords[coords.length - 1];
  const strokeCol = positive ? 'var(--accent)' : 'var(--muted)';
  const area = fillArea
    ? `<defs><linearGradient id="sp_${{uid}}" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="${{strokeCol}}" stop-opacity="0.28"/><stop offset="100%" stop-color="${{strokeCol}}" stop-opacity="0"/></linearGradient></defs><path d="${{d}} L${{last[0].toFixed(1)}} ${{h}} L${{coords[0][0].toFixed(1)}} ${{h}} Z" fill="url(#sp_${{uid}})"/>`
    : '';
  return `<svg class="mkt-spark" viewBox="0 0 ${{w}} ${{h}}" aria-hidden="true">${{area}}<path class="line" d="${{d}}" stroke="${{strokeCol}}"/><circle class="live-pt" cx="${{last[0].toFixed(1)}}" cy="${{last[1].toFixed(1)}}" r="2.4" fill="${{strokeCol}}"/></svg>`;
}}

function computeMoonPhase(date) {{
  // Known new moon reference: 2000-01-06 18:14 UTC; synodic month = 29.53058867 days
  const synodic = 29.53058867;
  const ref = Date.UTC(2000, 0, 6, 18, 14, 0);
  const days = (date.getTime() - ref) / 86400000;
  const phase = ((days % synodic) + synodic) % synodic / synodic; // 0..1
  const illum = Math.round((1 - Math.cos(phase * Math.PI * 2)) * 50);
  const names = ['New Moon', 'Waxing Crescent', 'First Quarter', 'Waxing Gibbous', 'Full Moon', 'Waning Gibbous', 'Last Quarter', 'Waning Crescent'];
  const name = names[Math.floor(((phase + 0.0625) % 1) * 8)];
  return {{ phase, illum, name }};
}}

function wgHeaderHtml(id, label, idx, total, liveDot, extraHtml) {{
  const upSvg = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 15l-6-6-6 6"/></svg>';
  const dnSvg = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"/></svg>';
  const rmSvg = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M18 6L6 18M6 6l12 12"/></svg>';
  return `
    <div class="wg-head">
      <div class="wg-title-wrap">
        ${{WG_ICONS[id] || ''}}
        ${{extraHtml || `<span class="wg-title">${{esc(label)}}</span>`}}
        ${{liveDot ? '<span class="wg-live-dot" aria-hidden="true"></span>' : ''}}
      </div>
      <div class="wg-actions">
        ${{idx > 0 ? `<button class="wg-act" type="button" data-wg-move="${{esc(id)}}" data-dir="-1" title="Move up">${{upSvg}}</button>` : ''}}
        ${{idx < total - 1 ? `<button class="wg-act" type="button" data-wg-move="${{esc(id)}}" data-dir="1" title="Move down">${{dnSvg}}</button>` : ''}}
        <button class="wg-act" type="button" data-wg-remove="${{esc(id)}}" title="Remove widget">${{rmSvg}}</button>
      </div>
    </div>
  `;
}}

function renderSingleWidget(id, idx, total) {{
  const customW = (CUSTOM_STUDIO && Array.isArray(CUSTOM_STUDIO.widgets))
    ? CUSTOM_STUDIO.widgets.find((w) => w.id === id)
    : null;
  if (customW) {{
    const ico = customW.icon_svg
      ? `<svg class="wg-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${{customW.icon_svg}}</svg>`
      : '<svg class="wg-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l2.2 5.8L20 11l-5.8 2.2L12 19l-2.2-5.8L4 11l5.8-2.2z"/></svg>';
    const spanCls = customW.col_span === 2 ? ' span-2' : '';
    const hPx = Math.max(110, Math.min(440, Number(customW.height_px) || 220));
    const tag = customW.author === 'user' ? 'Custom' : 'AI';
    const srcdoc = esc(buildCustomWidgetSrcdoc(customW, BG_PAL));
    const titleHtml = `${{ico}}<span class="wg-title">${{esc(customW.label)}}</span><span class="wg-ai-tag">${{tag}}</span>`;
    return `
      <article class="wg-card${{spanCls}}" data-wg-id="${{esc(customW.id)}}">
        <div class="wg-content">
          ${{wgHeaderHtml(customW.id, customW.label, idx, total, true, titleHtml)}}
          <iframe class="wg-custom-frame" data-cw-id="${{esc(customW.id)}}" sandbox="allow-scripts" style="height:${{hPx}}px" title="${{esc(customW.label)}}" srcdoc="${{srcdoc}}"></iframe>
        </div>
      </article>
    `;
  }}

  const meta = (HOME_CATALOG.widgets || []).find((w) => w.id === id);
  if (!meta) return '';

  if (id === 'weather') {{
    const w = HOME_FEEDS && HOME_FEEDS.weather && HOME_FEEDS.weather.data;
    const info = w ? wmoDescribe(w.code) : {{ label: feedsFetchPending ? 'Updating sky...' : 'Tap refresh', kind: 'clear' }};
    const isDay = w ? w.is_day !== false : (new Date().getHours() >= 6 && new Date().getHours() < 19);
    const cityBtn = `<button class="w-city-btn" type="button" data-w-city-toggle="1">${{esc((WIDGET_PREFS && WIDGET_PREFS.weather_city) || 'San Francisco')}} ▾</button>`;
    const daily = (w && Array.isArray(w.daily)) ? w.daily : [];
    const allMin = daily.length ? Math.min(...daily.map((d) => Number(d.min_c) || 0)) : 0;
    const allMax = daily.length ? Math.max(...daily.map((d) => Number(d.max_c) || 20)) : 20;
    const span = Math.max(allMax - allMin, 1);
    const dayRows = daily.slice(0, 4).map((d, di) => {{
      const dt = new Date(String(d.date || '') + 'T12:00:00');
      const dn = di === 0 ? 'Today' : (Number.isNaN(dt.getTime()) ? '' : dt.toLocaleDateString(undefined, {{ weekday: 'short' }}));
      const leftPct = Math.max(0, ((Number(d.min_c) - allMin) / span) * 100);
      const widthPct = Math.max(12, ((Number(d.max_c) - Number(d.min_c)) / span) * 100);
      return `<div class="w-day-row"><span style="color:var(--muted)">${{esc(dn)}}</span><span style="color:var(--muted);text-align:right">${{fmtTemp(d.min_c)}}</span><div class="w-bar-track"><div class="w-bar-fill" style="left:${{leftPct.toFixed(0)}}%;width:${{widthPct.toFixed(0)}}%"></div></div><span style="color:var(--text)">${{fmtTemp(d.max_c)}}</span></div>`;
    }}).join('');
    const hitsHtml = (weatherCityResults || []).map((c, ci) =>
      `<button class="w-city-hit" type="button" data-w-pick-city="${{ci}}">${{esc(c.name)}}${{c.admin1 ? ', ' + esc(c.admin1) : ''}} · ${{esc(c.country)}}</button>`
    ).join('');
    return `
      <article class="wg-card" data-wg-id="weather">
        <canvas class="w-sky-canvas" id="wSkyCanvas" data-kind="${{esc(info.kind)}}" data-day="${{isDay ? '1' : '0'}}" aria-hidden="true"></canvas>
        <div class="wg-content">
          ${{wgHeaderHtml(id, meta.label, idx, total, true, cityBtn)}}
          <div class="w-city-box${{weatherCityOpen ? ' open' : ''}}">
            <input class="wg-in" id="wCitySearch" type="text" placeholder="Search any city (e.g. Tokyo, Kochi, London)..." autocomplete="off" />
            <div class="w-city-hits">${{hitsHtml}}</div>
          </div>
          ${{w ? `
            <div class="w-hero">
              <div>
                <div class="w-temp">${{fmtTemp(w.temp_c)}}</div>
                <div class="w-cond">${{esc(info.label)}}</div>
                <div class="w-meta">Feels ${{fmtTemp(w.feels_c)}} · Wind ${{Math.round(Number(w.wind_kmh) || 0)}} km/h · ${{w.humidity}}% RH</div>
              </div>
              <button class="wg-mini-btn" type="button" data-w-unit-toggle="1">${{WIDGET_PREFS.temp_unit === 'f' ? '°F → °C' : '°C → °F'}}</button>
            </div>
            <div class="w-daily">${{dayRows}}</div>
          ` : `<div class="wg-skel"></div>`}}
          <div class="wg-foot">
            <span>Open-Meteo Live</span>
            <button class="wg-mini-btn" type="button" data-wg-refresh="1">Refresh</button>
          </div>
        </div>
      </article>
    `;
  }}

  if (id === 'stocks') {{
    const sData = HOME_FEEDS && HOME_FEEDS.stocks && HOME_FEEDS.stocks.data;
    const items = (sData && Array.isArray(sData.items)) ? sData.items : [];
    const rows = items.length ? items.map((st, si) => {{
      const up = Number(st.change_pct) >= 0;
      const sign = up ? '▲ +' : '▼ ';
      return `
        <div class="mkt-row">
          <div style="min-width:0">
            <div class="mkt-sym">${{esc(st.symbol)}}</div>
            <div class="mkt-name">${{esc(st.name)}}</div>
          </div>
          ${{buildSparklineSvg(st.spark, up, false, 'st' + si)}}
          <div class="mkt-right">
            <div class="mkt-price">${{fmtMoney(st.price, st.currency === 'INR' ? '₹' : (st.currency === 'EUR' ? '€' : '$'))}}</div>
            <span class="mkt-chg${{up ? ' up' : ''}}">${{sign}}${{Number(st.change_pct || 0).toFixed(2)}}%</span>
          </div>
          <button class="mkt-del" type="button" data-stock-del="${{esc(st.symbol)}}" aria-label="Remove ${{esc(st.symbol)}}">×</button>
        </div>
      `;
    }}).join('') : '<div class="wg-skel"></div>';
    return `
      <article class="wg-card" data-wg-id="stocks">
        <div class="wg-content">
          ${{wgHeaderHtml(id, meta.label, idx, total, true, '')}}
          <div class="mkt-list">${{rows}}</div>
          <form class="mkt-add-box${{stockAddOpen ? ' open' : ''}}" data-stock-add-form="1">
            <input class="wg-in" id="stockAddIn" type="text" maxlength="14" placeholder="Ticker (e.g. GOOGL, SPY, RELIANCE.NS)" style="flex:1;width:auto" autocomplete="off" />
            <button class="wg-mini-btn accent" type="submit">Add</button>
          </form>
          <div class="wg-foot">
            <button class="wg-mini-btn" type="button" data-stock-toggle-add="1">${{stockAddOpen ? 'Done' : '+ Ticker'}}</button>
            <button class="wg-mini-btn" type="button" data-wg-refresh="1">Refresh</button>
          </div>
        </div>
      </article>
    `;
  }}

  if (id === 'crypto') {{
    const cData = HOME_FEEDS && HOME_FEEDS.crypto && HOME_FEEDS.crypto.data;
    const items = (cData && Array.isArray(cData.items)) ? cData.items : [];
    const curIds = (WIDGET_PREFS && WIDGET_PREFS.crypto_ids) || [];
    const avail = (HOME_CATALOG.crypto_presets || []).filter((c) => !curIds.includes(c.id));
    const rows = items.length ? items.map((c, ci) => {{
      const up = Number(c.change_24h) >= 0;
      const sign = up ? '▲ +' : '▼ ';
      return `
        <div class="mkt-row">
          <div style="min-width:0">
            <div class="mkt-sym">${{esc(c.symbol)}}</div>
            <div class="mkt-name">${{esc(c.name)}}</div>
          </div>
          ${{buildSparklineSvg(c.spark, up, true, 'cr' + ci)}}
          <div class="mkt-right">
            <div class="mkt-price">${{fmtMoney(c.price, '$')}}</div>
            <span class="mkt-chg${{up ? ' up' : ''}}">${{sign}}${{Number(c.change_24h || 0).toFixed(2)}}%</span>
          </div>
          <button class="mkt-del" type="button" data-crypto-del="${{esc(c.id)}}" aria-label="Remove ${{esc(c.name)}}">×</button>
        </div>
      `;
    }}).join('') : '<div class="wg-skel"></div>';
    const addChips = avail.map((c) =>
      `<button class="wg-mini-btn" type="button" data-crypto-add="${{esc(c.id)}}">+ ${{esc(c.symbol)}}</button>`
    ).join('');
    return `
      <article class="wg-card" data-wg-id="crypto">
        <div class="wg-content">
          ${{wgHeaderHtml(id, meta.label, idx, total, true, '')}}
          <div class="mkt-list">${{rows}}</div>
          <div class="mkt-add-box${{cryptoAddOpen ? ' open' : ''}}">${{addChips || '<span style="font-size:11px;color:var(--muted)">All coins added</span>'}}</div>
          <div class="wg-foot">
            <button class="wg-mini-btn" type="button" data-crypto-toggle-add="1">${{cryptoAddOpen ? 'Done' : '+ Coin'}}</button>
            <button class="wg-mini-btn" type="button" data-wg-refresh="1">Refresh</button>
          </div>
        </div>
      </article>
    `;
  }}

  if (id === 'air_quality') {{
    const aq = HOME_FEEDS && HOME_FEEDS.air_quality && HOME_FEEDS.air_quality.data;
    const aqi = aq ? Math.max(0, Number(aq.us_aqi) || 0) : 0;
    const uv = aq ? Math.max(0, Number(aq.uv_index) || 0) : 0;
    const arcLen = 126; // semicircle path length for r=40
    const aqiOff = arcLen * (1 - Math.min(1, aqi / 200));
    const uvOff = arcLen * (1 - Math.min(1, uv / 11));
    const aqiLbl = aqi <= 50 ? 'Good' : (aqi <= 100 ? 'Moderate' : (aqi <= 150 ? 'Sensitive' : 'Unhealthy'));
    const uvLbl = uv < 3 ? 'Low' : (uv < 6 ? 'Moderate' : (uv < 8 ? 'High' : 'Very High'));
    return `
      <article class="wg-card" data-wg-id="air_quality">
        <div class="wg-content">
          ${{wgHeaderHtml(id, meta.label + ' · ' + ((WIDGET_PREFS && WIDGET_PREFS.weather_city) || ''), idx, total, true, '')}}
          ${{aq ? `
            <div class="gauge-pair">
              <div class="gauge-box">
                <svg class="gauge-svg" viewBox="0 0 104 62">
                  <path class="gauge-bg" d="M 12 52 A 40 40 0 0 1 92 52" />
                  <path class="gauge-arc" d="M 12 52 A 40 40 0 0 1 92 52" stroke-dasharray="${{arcLen}}" stroke-dashoffset="${{aqiOff.toFixed(1)}}" />
                  <text class="gauge-num" x="52" y="48" text-anchor="middle">${{aqi}}</text>
                </svg>
                <div class="gauge-lbl">US AQI · ${{aqiLbl}}</div>
              </div>
              <div class="gauge-box">
                <svg class="gauge-svg" viewBox="0 0 104 62">
                  <path class="gauge-bg" d="M 12 52 A 40 40 0 0 1 92 52" />
                  <path class="gauge-arc" d="M 12 52 A 40 40 0 0 1 92 52" stroke-dasharray="${{arcLen}}" stroke-dashoffset="${{uvOff.toFixed(1)}}" />
                  <text class="gauge-num" x="52" y="48" text-anchor="middle">${{uv.toFixed(1)}}</text>
                </svg>
                <div class="gauge-lbl">UV Index · ${{uvLbl}}</div>
              </div>
            </div>
            <div class="aqi-bars">
              <div class="aqi-mini"><strong>${{Number(aq.pm2_5 || 0).toFixed(1)}}</strong>PM2.5 µg/m³</div>
              <div class="aqi-mini"><strong>${{Number(aq.pm10 || 0).toFixed(1)}}</strong>PM10 µg/m³</div>
              <div class="aqi-mini"><strong>${{Math.round(Number(aq.ozone || 0))}}</strong>O₃ µg/m³</div>
            </div>
          ` : `<div class="wg-skel"></div>`}}
          <div class="wg-foot">
            <span>Synced with Weather city</span>
            <button class="wg-mini-btn" type="button" data-wg-refresh="1">Refresh</button>
          </div>
        </div>
      </article>
    `;
  }}

  if (id === 'currency') {{
    const fx = HOME_FEEDS && HOME_FEEDS.currency && HOME_FEEDS.currency.data;
    const base = (WIDGET_PREFS && WIDGET_PREFS.fx_base) || 'USD';
    const basePills = ['USD', 'EUR', 'GBP', 'INR', 'JPY'].map((c) =>
      `<button class="wg-mini-btn${{base === c ? ' active' : ''}}" type="button" data-fx-base="${{c}}">${{c}}</button>`
    ).join('');
    const rates = (fx && Array.isArray(fx.rates)) ? fx.rates : [];
    const rows = rates.length ? rates.map((r, ri) => {{
      const up = Number(r.change_pct) >= 0;
      const converted = (Number(r.rate) || 0) * (Number(fxAmount) || 1);
      return `
        <div class="mkt-row">
          <div>
            <div class="mkt-sym">${{esc(r.code)}}</div>
            <div class="mkt-name">1 ${{esc(base)}} = ${{Number(r.rate || 0).toFixed(3)}}</div>
          </div>
          ${{buildSparklineSvg(r.spark, up, false, 'fx' + ri)}}
          <div class="mkt-right">
            <div class="mkt-price">${{converted >= 100 ? converted.toLocaleString(undefined, {{ maximumFractionDigits: 1 }}) : converted.toFixed(2)}}</div>
            <span class="mkt-chg${{up ? ' up' : ''}}">${{up ? '+' : ''}}${{Number(r.change_pct || 0).toFixed(2)}}%</span>
          </div>
        </div>
      `;
    }}).join('') : '<div class="wg-skel"></div>';
    return `
      <article class="wg-card" data-wg-id="currency">
        <div class="wg-content">
          ${{wgHeaderHtml(id, meta.label, idx, total, true, '')}}
          <div class="fx-bar">
            <div class="fx-pills">${{basePills}}</div>
            <input class="wg-in" id="fxAmtIn" type="number" min="1" value="${{esc(String(fxAmount))}}" style="width:74px;margin-left:auto;text-align:right;font-variant-numeric:tabular-nums" aria-label="Amount" />
          </div>
          <div class="mkt-list">${{rows}}</div>
          <div class="wg-foot">
            <span>ECB 7-day trend${{fx && fx.updated ? ' · ' + esc(fx.updated) : ''}}</span>
            <button class="wg-mini-btn" type="button" data-wg-refresh="1">Refresh</button>
          </div>
        </div>
      </article>
    `;
  }}

  if (id === 'solar_orbit') {{
    const w = HOME_FEEDS && HOME_FEEDS.weather && HOME_FEEDS.weather.data;
    const now = new Date();
    const srStr = w && w.sunrise ? String(w.sunrise).slice(11, 16) : '06:30';
    const ssStr = w && w.sunset ? String(w.sunset).slice(11, 16) : '18:30';
    const parseHm = (s, fb) => {{
      const p = String(s || '').split(':').map(Number);
      return (p.length >= 2 && Number.isFinite(p[0]) && Number.isFinite(p[1])) ? (p[0] * 60 + p[1]) : fb;
    }};
    const srM = parseHm(srStr, 390), ssM = parseHm(ssStr, 1110);
    const curM = now.getHours() * 60 + now.getMinutes();
    const frac = Math.max(0, Math.min(1, (curM - srM) / Math.max(1, ssM - srM)));
    const isDay = curM >= srM && curM <= ssM;
    const angle = Math.PI * (1 - frac);
    const sunX = 80 + 62 * Math.cos(angle);
    const sunY = 70 - 54 * Math.sin(angle);
    const moon = computeMoonPhase(now);
    const moonShift = (moon.phase <= 0.5) ? (22 - moon.phase * 44) : ((1 - moon.phase) * 44 - 22);
    const remM = isDay ? Math.max(0, ssM - curM) : (curM < srM ? (srM - curM) : (1440 - curM + srM));
    const remTxt = Math.floor(remM / 60) + 'h ' + (remM % 60) + 'm ' + (isDay ? 'to sunset' : 'to sunrise');
    const daySpanM = Math.max(0, ssM - srM);
    const daySpanTxt = Math.floor(daySpanM / 60) + 'h ' + String(daySpanM % 60).padStart(2, '0') + 'm';
    const noonM = Math.round((srM + ssM) / 2);
    const noonTxt = String(Math.floor(noonM / 60) % 24).padStart(2, '0') + ':' + String(noonM % 60).padStart(2, '0');
    const lunarAgeDays = (moon.phase * 29.53).toFixed(1) + 'd';
    return `
      <article class="wg-card" data-wg-id="solar_orbit">
        <div class="wg-content">
          ${{wgHeaderHtml(id, meta.label, idx, total, true, '')}}
          <div class="solar-stage">
            <div class="solar-arc-box">
              <svg viewBox="0 0 160 82" style="width:100%;max-width:168px;height:78px;overflow:visible">
                <line x1="10" y1="70" x2="150" y2="70" stroke="var(--border)" stroke-width="1" stroke-dasharray="3 3"/>
                <path d="M 18 70 A 62 54 0 0 1 142 70" fill="none" stroke="var(--border)" stroke-width="2" stroke-dasharray="3 4"/>
                <path d="M 18 70 A 62 54 0 0 1 ${{sunX.toFixed(1)}} ${{sunY.toFixed(1)}}" fill="none" stroke="var(--accent)" stroke-width="2.5" stroke-linecap="round"/>
                <circle cx="${{sunX.toFixed(1)}}" cy="${{sunY.toFixed(1)}}" r="8" fill="var(--accent)" opacity="0.22" class="live-pt"/>
                <circle cx="${{sunX.toFixed(1)}}" cy="${{sunY.toFixed(1)}}" r="4.5" fill="var(--accent)"/>
              </svg>
              <div class="solar-times"><span>↑ ${{esc(srStr)}}</span><span>${{Math.round(frac * 100)}}%</span><span>↓ ${{esc(ssStr)}}</span></div>
            </div>
            <div class="moon-box">
              <svg viewBox="0 0 56 56" style="width:52px;height:52px">
                <defs><clipPath id="moonClip${{idx}}"><circle cx="28" cy="28" r="20"/></clipPath></defs>
                <circle cx="28" cy="28" r="20" fill="var(--raised)" stroke="var(--border)" stroke-width="1"/>
                <g clip-path="url(#moonClip${{idx}})">
                  <circle cx="28" cy="28" r="20" fill="var(--text)" opacity="0.9"/>
                  <circle cx="${{(28 + moonShift).toFixed(1)}}" cy="28" r="19.5" fill="var(--bg)" opacity="${{moon.illum > 95 ? 0 : 0.96}}"/>
                </g>
              </svg>
              <div style="font-size:11.5px;font-weight:500;color:var(--text);text-align:center">${{esc(moon.name)}}</div>
              <div style="font-size:10.5px;color:var(--muted)">${{moon.illum}}% lit</div>
            </div>
          </div>
          <div class="aqi-bars">
            <div class="aqi-mini"><strong>${{esc(daySpanTxt)}}</strong>Daylight</div>
            <div class="aqi-mini"><strong>${{esc(noonTxt)}}</strong>Solar noon</div>
            <div class="aqi-mini"><strong>${{esc(lunarAgeDays)}}</strong>Lunar cycle</div>
          </div>
          <div class="wg-foot">
            <span>${{esc((WIDGET_PREFS && WIDGET_PREFS.weather_city) || 'Local')}}</span>
            <span>${{esc(remTxt)}}</span>
          </div>
        </div>
      </article>
    `;
  }}

  if (id === 'analog_clock') {{
    const tz = (WIDGET_PREFS && WIDGET_PREFS.clock_tz) || 'local';
    const lbl = (WIDGET_PREFS && WIDGET_PREFS.clock_label) || 'Local';
    const quickZones = [
      {{ label: 'Local', tz: 'local' }},
      {{ label: 'UTC', tz: 'UTC' }},
      {{ label: 'New York', tz: 'America/New_York' }},
      {{ label: 'London', tz: 'Europe/London' }},
      {{ label: 'Mumbai', tz: 'Asia/Kolkata' }},
      {{ label: 'Tokyo', tz: 'Asia/Tokyo' }},
    ];
    const zChips = quickZones.map((z) =>
      `<button class="wg-mini-btn${{tz === z.tz ? ' active' : ''}}" type="button" data-chrono-tz="${{esc(z.tz)}}" data-chrono-lbl="${{esc(z.label)}}">${{esc(z.label)}}</button>`
    ).join('');
    return `
      <article class="wg-card" data-wg-id="analog_clock">
        <div class="wg-content">
          ${{wgHeaderHtml(id, meta.label, idx, total, true, '')}}
          <div class="chrono-wrap">
            <canvas class="chrono-canvas" id="chronoCanvas" width="244" height="244" data-tz="${{esc(tz)}}" aria-label="Analog clock"></canvas>
            <div class="chrono-info">
              <div class="chrono-dig" id="chronoDig">--:--:--</div>
              <div class="chrono-sub" id="chronoSub">${{esc(lbl)}}</div>
              <div class="chrono-zones">${{zChips}}</div>
            </div>
          </div>
        </div>
      </article>
    `;
  }}

  if (id === 'calendar_rings') {{
    const now = new Date();
    const yr = now.getFullYear(), mo = now.getMonth(), day = now.getDate();
    const firstDow = new Date(yr, mo, 1).getDay();
    const daysInMo = new Date(yr, mo + 1, 0).getDate();
    const dayPct = ((now.getHours() * 3600 + now.getMinutes() * 60 + now.getSeconds()) / 86400);
    const moPct = ((day - 1 + dayPct) / daysInMo);
    const startYr = new Date(yr, 0, 1);
    const endYr = new Date(yr + 1, 0, 1);
    const yrPct = (now - startYr) / (endYr - startYr);
    const c1 = 2 * Math.PI * 42, c2 = 2 * Math.PI * 32, c3 = 2 * Math.PI * 22;
    const monthTitle = now.toLocaleDateString(undefined, {{ month: 'long', year: 'numeric' }});
    const dows = ['S', 'M', 'T', 'W', 'T', 'F', 'S'].map((d) => `<span class="cal-dow">${{d}}</span>`).join('');
    const blanks = Array.from({{ length: firstDow }}, () => '<span class="cal-day"></span>').join('');
    const cells = Array.from({{ length: daysInMo }}, (_, i) => {{
      const d = i + 1;
      return `<span class="cal-day cur${{d === day ? ' today' : ''}}">${{d}}</span>`;
    }}).join('');
    return `
      <article class="wg-card" data-wg-id="calendar_rings">
        <div class="wg-content">
          ${{wgHeaderHtml(id, monthTitle, idx, total, false, '')}}
          <div class="cal-stage">
            <div class="rings-box">
              <svg class="rings-svg" viewBox="0 0 104 104">
                <circle class="ring-track" cx="52" cy="52" r="42"/>
                <circle class="ring-val" cx="52" cy="52" r="42" stroke="var(--accent)" stroke-dasharray="${{c1.toFixed(1)}}" stroke-dashoffset="${{(c1 * (1 - yrPct)).toFixed(1)}}"/>
                <circle class="ring-track" cx="52" cy="52" r="32"/>
                <circle class="ring-val" cx="52" cy="52" r="32" stroke="var(--text)" stroke-dasharray="${{c2.toFixed(1)}}" stroke-dashoffset="${{(c2 * (1 - moPct)).toFixed(1)}}"/>
                <circle class="ring-track" cx="52" cy="52" r="22"/>
                <circle class="ring-val" cx="52" cy="52" r="22" stroke="var(--muted)" stroke-dasharray="${{c3.toFixed(1)}}" stroke-dashoffset="${{(c3 * (1 - dayPct)).toFixed(1)}}"/>
                <text x="52" y="56" text-anchor="middle" fill="var(--text)" font-size="13" font-weight="600" font-variant-numeric="tabular-nums">${{Math.round(yrPct * 100)}}%</text>
              </svg>
              <div class="ring-legend"><span>Y ${{Math.round(yrPct * 100)}}%</span><span>M ${{Math.round(moPct * 100)}}%</span><span>D ${{Math.round(dayPct * 100)}}%</span></div>
            </div>
            <div class="cal-grid">${{dows}}${{blanks}}${{cells}}</div>
          </div>
        </div>
      </article>
    `;
  }}

  if (id === 'focus_time') {{
    const rep = FOCUS_REPORT || {{}};
    const prodPct = Math.max(0, Math.min(100, Number(rep.productive_pct || 0)));
    const circ = 2 * Math.PI * 36;
    const fmt = (secs) => {{
      const s = Math.max(0, Math.floor(Number(secs) || 0));
      const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60);
      return h > 0 ? `${{h}}h ${{m}}m` : m > 0 ? `${{m}}m` : `${{s}}s`;
    }};
    const activeSess = rep.focus_session && rep.focus_session.active && (rep.focus_remaining_secs || 0) > 0;
    const topRows = (rep.top_sites || []).slice(0, 3).map((s) => `
      <div style="display:grid;grid-template-columns:1fr auto;gap:6px;font-size:11.5px;align-items:center">
        <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${{esc(s.domain)}}</span>
        <span style="color:var(--muted);font-variant-numeric:tabular-nums">${{fmt(s.seconds)}}</span>
      </div>`).join('') || '<div style="font-size:11.5px;color:var(--muted)">Browse to track today’s focus</div>';
    return `
      <article class="wg-card" data-wg-id="focus_time">
        <div class="wg-content">
          ${{wgHeaderHtml(id, 'Focus & Time', idx, total, false, '')}}
          <div style="display:grid;grid-template-columns:92px 1fr;gap:14px;align-items:center;margin-top:4px">
            <svg viewBox="0 0 92 92" width="92" height="92" style="display:block">
              <circle class="ring-track" cx="46" cy="46" r="36"/>
              <circle class="ring-val" cx="46" cy="46" r="36" stroke="var(--accent)" stroke-dasharray="${{circ.toFixed(1)}}" stroke-dashoffset="${{(circ * (1 - prodPct / 100)).toFixed(1)}}"/>
              <text x="46" y="45" text-anchor="middle" fill="var(--text)" font-size="14" font-weight="700" font-variant-numeric="tabular-nums">${{prodPct}}%</text>
              <text x="46" y="59" text-anchor="middle" fill="var(--muted)" font-size="9.5">${{fmt(rep.total_secs || 0)}}</text>
            </svg>
            <div style="display:flex;flex-direction:column;gap:6px;min-width:0">
              ${{topRows}}
              <button type="button" data-home-focus-toggle="${{activeSess ? 'stop' : 'start'}}" style="margin-top:4px;height:26px;border-radius:8px;border:1px solid ${{activeSess ? 'var(--accent)' : 'var(--rule)'}};background:var(--bg);color:${{activeSess ? 'var(--accent)' : 'var(--text)'}};font:600 11px var(--font-ui);cursor:pointer">${{activeSess ? 'Stop Focus (' + fmt(rep.focus_remaining_secs) + ')' : 'Start 25m Focus'}}</button>
            </div>
          </div>
        </div>
      </article>
    `;
  }}

  return '';
}}

function stopWidgetAnimations() {{
  for (const id of widgetRafIds) cancelAnimationFrame(id);
  widgetRafIds = [];
}}

function startWidgetAnimations() {{
  stopWidgetAnimations();
  const skyCv = document.getElementById('wSkyCanvas');
  if (skyCv) {{
    const ctx = skyCv.getContext('2d');
    if (ctx) {{
      const kind = skyCv.dataset.kind || 'clear';
      const isDay = skyCv.dataset.day === '1';
      const drops = Array.from({{ length: 28 }}, (_, i) => ({{
        x: (i * 0.6180339) % 1,
        y: (i * 0.381966) % 1,
        sp: 0.4 + (i % 5) * 0.18,
        sz: 1.2 + (i % 3) * 0.7,
      }}));
      let lastT = 0;
      const tickSky = (ts) => {{
        if (!document.body.contains(skyCv)) return;
        if (ts - lastT >= 32) {{
          lastT = ts;
          const dpr = Math.min(window.devicePixelRatio || 1, 2);
          const w = Math.max(1, skyCv.clientWidth), h = Math.max(1, skyCv.clientHeight);
          if (skyCv.width !== Math.round(w * dpr) || skyCv.height !== Math.round(h * dpr)) {{
            skyCv.width = Math.round(w * dpr); skyCv.height = Math.round(h * dpr);
          }}
          ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
          ctx.clearRect(0, 0, w, h);
          const cs = getComputedStyle(document.documentElement);
          const acc = cs.getPropertyValue('--accent').trim() || '#ea5829';
          const txt = cs.getPropertyValue('--text').trim() || '#f5f5f6';
          const t = ts * 0.001;
          if ((kind === 'clear' || kind === 'partly') && isDay) {{
            const cx = w - 42, cy = 34;
            ctx.save();
            ctx.translate(cx, cy);
            ctx.rotate(t * 0.18);
            ctx.strokeStyle = acc;
            ctx.lineWidth = 1.4;
            for (let i = 0; i < 12; i++) {{
              const a = (i / 12) * Math.PI * 2;
              const r1 = 18 + Math.sin(t * 1.8 + i) * 2;
              const r2 = 34 + Math.cos(t * 1.4 + i) * 4;
              ctx.globalAlpha = 0.24;
              ctx.beginPath(); ctx.moveTo(Math.cos(a) * r1, Math.sin(a) * r1);
              ctx.lineTo(Math.cos(a) * r2, Math.sin(a) * r2); ctx.stroke();
            }}
            ctx.globalAlpha = 0.16; ctx.fillStyle = acc;
            ctx.beginPath(); ctx.arc(0, 0, 26 + Math.sin(t * 1.5) * 3, 0, Math.PI * 2); ctx.fill();
            ctx.globalAlpha = 0.42;
            ctx.beginPath(); ctx.arc(0, 0, 12, 0, Math.PI * 2); ctx.fill();
            ctx.restore();
          }} else if (!isDay && (kind === 'clear' || kind === 'partly')) {{
            ctx.fillStyle = txt;
            for (const d of drops) {{
              ctx.globalAlpha = 0.14 + 0.35 * (0.5 + 0.5 * Math.sin(t * 2 + d.x * 18));
              ctx.beginPath(); ctx.arc(d.x * w, d.y * h * 0.6, d.sz * 0.7, 0, Math.PI * 2); ctx.fill();
            }}
          }}
          if (kind === 'partly' || kind === 'cloud' || kind === 'rain' || kind === 'storm') {{
            ctx.fillStyle = txt;
            for (let i = 0; i < 4; i++) {{
              const cx = (((t * (8 + i * 3) + i * 110) % (w + 160)) - 80);
              const cy = 24 + i * 18;
              ctx.globalAlpha = 0.055;
              ctx.beginPath(); ctx.ellipse(cx, cy, 62 + i * 12, 16 + i * 3, 0, 0, Math.PI * 2); ctx.fill();
            }}
          }}
          if (kind === 'rain' || kind === 'storm') {{
            ctx.strokeStyle = acc;
            ctx.lineWidth = 1.1;
            ctx.globalAlpha = 0.26;
            for (const d of drops) {{
              const rx = ((d.x * w + t * 24) % w);
              const ry = ((d.y * h + t * 140 * d.sp) % h);
              ctx.beginPath(); ctx.moveTo(rx, ry); ctx.lineTo(rx - 4, ry + 11); ctx.stroke();
            }}
            if (kind === 'storm' && Math.sin(t * 3.7) > 0.985) {{
              ctx.fillStyle = acc; ctx.globalAlpha = 0.09; ctx.fillRect(0, 0, w, h);
            }}
          }} else if (kind === 'snow') {{
            ctx.fillStyle = txt;
            for (const d of drops) {{
              const sx = (d.x * w + Math.sin(t * 1.4 + d.y * 8) * 14 + w) % w;
              const sy = (d.y * h + t * 26 * d.sp) % h;
              ctx.globalAlpha = 0.36;
              ctx.beginPath(); ctx.arc(sx, sy, d.sz, 0, Math.PI * 2); ctx.fill();
            }}
          }}
        }}
        widgetRafIds.push(requestAnimationFrame(tickSky));
      }};
      widgetRafIds.push(requestAnimationFrame(tickSky));
    }}
  }}

  const chronoCv = document.getElementById('chronoCanvas');
  if (chronoCv) {{
    const ctx = chronoCv.getContext('2d');
    if (ctx) {{
      const tz = chronoCv.dataset.tz || 'local';
      const digEl = document.getElementById('chronoDig');
      const subEl = document.getElementById('chronoSub');
      const tickChrono = () => {{
        if (!document.body.contains(chronoCv)) return;
        const now = new Date();
        let h = now.getHours(), m = now.getMinutes(), s = now.getSeconds(), ms = now.getMilliseconds();
        if (tz !== 'local') {{
          try {{
            const parts = new Intl.DateTimeFormat('en-GB', {{ timeZone: tz, hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false }}).formatToParts(now);
            h = Number(parts.find((p) => p.type === 'hour')?.value || h);
            m = Number(parts.find((p) => p.type === 'minute')?.value || m);
            s = Number(parts.find((p) => p.type === 'second')?.value || s);
          }} catch (_) {{}}
        }}
        if (digEl) {{
          const hDisp = HOME_CFG.clock_24h === false ? ((h % 12) || 12) : h;
          const suf = HOME_CFG.clock_24h === false ? (h >= 12 ? ' PM' : ' AM') : '';
          digEl.textContent = String(hDisp).padStart(2, '0') + ':' + String(m).padStart(2, '0') + ':' + String(s).padStart(2, '0') + suf;
        }}
        if (subEl) {{
          try {{
            const opts = tz === 'local' ? {{ weekday: 'short', month: 'short', day: 'numeric' }} : {{ timeZone: tz, weekday: 'short', month: 'short', day: 'numeric' }};
            subEl.textContent = ((WIDGET_PREFS && WIDGET_PREFS.clock_label) || 'Local') + ' · ' + now.toLocaleDateString(undefined, opts);
          }} catch (_) {{}}
        }}
        const cs = getComputedStyle(document.documentElement);
        const bgC = cs.getPropertyValue('--bg').trim() || '#0a0a0b';
        const bdrC = cs.getPropertyValue('--border').trim() || '#26262b';
        const txtC = cs.getPropertyValue('--text').trim() || '#f5f5f6';
        const mutC = cs.getPropertyValue('--muted').trim() || '#a1a1aa';
        const accC = cs.getPropertyValue('--accent').trim() || '#ea5829';
        const W = chronoCv.width, cx = W / 2, cy = W / 2, R = W * 0.45;
        ctx.clearRect(0, 0, W, W);
        ctx.fillStyle = bgC;
        ctx.strokeStyle = bdrC;
        ctx.lineWidth = 2;
        ctx.beginPath(); ctx.arc(cx, cy, R, 0, Math.PI * 2); ctx.fill(); ctx.stroke();
        for (let i = 0; i < 60; i++) {{
          const a = (i / 60) * Math.PI * 2 - Math.PI / 2;
          const major = i % 5 === 0;
          const r1 = R - (major ? 16 : 8), r2 = R - 4;
          ctx.strokeStyle = major ? txtC : mutC;
          ctx.globalAlpha = major ? 0.85 : 0.35;
          ctx.lineWidth = major ? 2.4 : 1.2;
          ctx.beginPath();
          ctx.moveTo(cx + Math.cos(a) * r1, cy + Math.sin(a) * r1);
          ctx.lineTo(cx + Math.cos(a) * r2, cy + Math.sin(a) * r2);
          ctx.stroke();
        }}
        ctx.globalAlpha = 1;
        const secF = s + ms / 1000;
        const minF = m + secF / 60;
        const hrF = (h % 12) + minF / 60;
        const drawHand = (ang, len, tail, lw, col) => {{
          ctx.strokeStyle = col; ctx.lineWidth = lw; ctx.lineCap = 'round';
          ctx.beginPath();
          ctx.moveTo(cx - Math.cos(ang) * tail, cy - Math.sin(ang) * tail);
          ctx.lineTo(cx + Math.cos(ang) * len, cy + Math.sin(ang) * len);
          ctx.stroke();
        }};
        drawHand((hrF / 12) * Math.PI * 2 - Math.PI / 2, R * 0.52, 10, 5.2, txtC);
        drawHand((minF / 60) * Math.PI * 2 - Math.PI / 2, R * 0.74, 14, 3.6, txtC);
        drawHand((secF / 60) * Math.PI * 2 - Math.PI / 2, R * 0.82, 20, 2.0, accC);
        ctx.fillStyle = accC;
        ctx.beginPath(); ctx.arc(cx, cy, 4.8, 0, Math.PI * 2); ctx.fill();
        widgetRafIds.push(requestAnimationFrame(tickChrono));
      }};
      widgetRafIds.push(requestAnimationFrame(tickChrono));
    }}
  }}
}}

function renderWidgets() {{
  const list = Array.isArray(HOME_CFG && HOME_CFG.widgets) ? HOME_CFG.widgets : [];
  widgetsWrapEl.classList.toggle('hidden', list.length === 0);
  if (!list.length) {{
    stopWidgetAnimations();
    widgetsGridEl.innerHTML = '';
    return;
  }}
  widgetsGridEl.innerHTML = list.map((id, idx) => renderSingleWidget(id, idx, list.length)).join('');
  startWidgetAnimations();
}}

/* ── Home Studio Customize Drawer ── */
function setDrawerOpen(next) {{
  drawerOpen = Boolean(next);
  drawerEl.classList.toggle('open', drawerOpen);
  drawerEl.setAttribute('aria-hidden', drawerOpen ? 'false' : 'true');
  drawerBackdropEl.classList.toggle('open', drawerOpen);
  if (drawerOpen) renderDrawerBody();
}}

function variantMiniGlyph(id) {{
  if (id === 'glass') return '<span style="width:82%;height:14px;border-radius:999px;background:color-mix(in srgb,var(--text) 14%,transparent);border:1px solid color-mix(in srgb,var(--text) 28%,transparent)"></span>';
  if (id === 'command') return '<span style="width:82%;height:14px;border-radius:5px;background:var(--surface);border:1px solid var(--ctrl-border);display:flex;align-items:center;justify-content:flex-end;padding:0 4px"><span style="width:8px;height:8px;border-radius:2px;background:var(--border)"></span></span>';
  if (id === 'minimal') return '<span style="width:82%;height:2px;background:var(--accent);margin-top:8px"></span>';
  if (id === 'accent_ring') return '<span style="width:82%;height:14px;border-radius:999px;background:var(--surface);border:1.5px solid var(--accent)"></span>';
  if (id === 'terminal') return '<span style="width:82%;height:14px;border-radius:3px;background:var(--bg);border:1px solid var(--ctrl-border);display:flex;align-items:center;padding:0 5px;font-family:var(--font-mono);font-size:9px;color:var(--accent)">&gt;_</span>';
  if (id === 'seek') return '<span style="width:16px;height:16px;border-radius:999px;background:var(--surface);border:1.5px solid var(--ctrl-border)"></span>';
  if (id === 'dual') return '<span style="width:82%;display:flex;align-items:center;gap:4px"><span style="flex:1;height:14px;border-radius:999px;background:var(--surface);border:1px solid var(--rule)"></span><span style="width:14px;height:14px;border-radius:999px;background:var(--accent);flex-shrink:0"></span></span>';
  return '<span style="width:82%;height:14px;border-radius:999px;background:var(--surface);border:1px solid var(--rule)"></span>';
}}

function renderDrawerBody() {{
  document.querySelectorAll('.dr-tab').forEach((b) => {{
    b.classList.toggle('active', b.dataset.drTab === drawerTab);
  }});
  if (drawerTab === 'widgets') {{
    const active = Array.isArray(HOME_CFG.widgets) ? HOME_CFG.widgets : [];
    const colsHtml = (HOME_CATALOG.widget_columns || [1, 2, 3]).map((n) =>
      `<button class="dr-chip${{Number(HOME_CFG.widget_columns) === n ? ' active' : ''}}" type="button" data-dr-wg-cols="${{n}}">${{n}} col${{n === 1 ? '' : 's'}}</button>`
    ).join('');
    const customList = (CUSTOM_STUDIO && Array.isArray(CUSTOM_STUDIO.widgets)) ? CUSTOM_STUDIO.widgets : [];
    const customHtml = customList.length ? `
      <div style="display:flex;flex-direction:column;gap:8px">
        <div class="dr-sec-lbl"><span>AI &amp; Custom widgets</span><span>${{customList.length}}</span></div>
        ${{customList.map((w) => {{
          const on = active.includes(w.id);
          return `
            <div class="dr-wg-item${{on ? ' active' : ''}}">
              <div style="min-width:0">
                <div class="dr-wg-name">${{esc(w.label)}} <span class="wg-ai-tag" style="margin-left:4px">${{w.author === 'user' ? 'Custom' : 'AI'}}</span></div>
                <div class="dr-wg-desc">${{esc(w.description || w.category || 'Custom sandboxed widget')}}</div>
              </div>
              <button class="wg-mini-btn${{on ? ' accent' : ''}}" type="button" data-dr-toggle-wg="${{esc(w.id)}}">${{on ? 'Added' : '+ Add'}}</button>
            </div>
          `;
        }}).join('')}}
      </div>
    ` : '';
    const listHtml = (HOME_CATALOG.widgets || []).map((w) => {{
      const on = active.includes(w.id);
      return `
        <div class="dr-wg-item${{on ? ' active' : ''}}">
          <div style="min-width:0">
            <div class="dr-wg-name">${{esc(w.label)}}</div>
            <div class="dr-wg-desc">${{esc(w.description)}}</div>
          </div>
          <button class="wg-mini-btn${{on ? ' accent' : ''}}" type="button" data-dr-toggle-wg="${{esc(w.id)}}">${{on ? 'Added' : '+ Add'}}</button>
        </div>
      `;
    }}).join('');
    drBodyEl.innerHTML = `
      <div>
        <div class="dr-sec-lbl"><span>Widget grid columns</span><span>${{active.length}} active</span></div>
        <div class="dr-seg">${{colsHtml}}</div>
      </div>
      ${{customHtml}}
      <div style="display:flex;flex-direction:column;gap:8px">
        <div class="dr-sec-lbl"><span>Visual animated widgets</span></div>
        ${{listHtml}}
      </div>
    `;
    return;
  }}

  if (drawerTab === 'backdrop') {{
    const curBd = String(HOME_CFG.backdrop || 'flat');
    const customBgs = (CUSTOM_STUDIO && Array.isArray(CUSTOM_STUDIO.backgrounds))
      ? CUSTOM_STUDIO.backgrounds.filter((b) => b.target !== 'shell')
      : [];
    const quickModes = [
      {{ id: 'flat', label: 'Flat' }},
      {{ id: 'grid', label: 'Grid' }},
      {{ id: 'dots', label: 'Dots' }},
      {{ id: 'glow', label: 'Glow' }},
      {{ id: 'custom', label: 'Image' }},
    ];
    const modeChips = quickModes.map((m) =>
      `<button class="dr-chip${{curBd === m.id ? ' active' : ''}}" type="button" data-dr-backdrop="${{m.id}}">${{m.label}}</button>`
    ).join('');
    const customBgHtml = customBgs.length ? `
      <div style="display:flex;flex-direction:column;gap:8px">
        <div class="dr-sec-lbl"><span>AI &amp; Custom backgrounds</span><span>${{customBgs.length}}</span></div>
        ${{customBgs.map((b) => `
          <div class="dr-wg-item${{curBd === b.id ? ' active' : ''}}">
            <div style="min-width:0">
              <div class="dr-wg-name">${{esc(b.label)}}</div>
              <div class="dr-wg-desc">${{esc(b.description || b.category || 'Custom animation')}}</div>
            </div>
            <button class="wg-mini-btn${{curBd === b.id ? ' accent' : ''}}" type="button" data-dr-backdrop="${{esc(b.id)}}">${{curBd === b.id ? 'Active' : 'Use'}}</button>
          </div>
        `).join('')}}
      </div>
    ` : '';
    const dim = Number(HOME_CFG.wallpaper_dim ?? 55);
    const blur = Number(HOME_CFG.wallpaper_blur ?? 0);
    drBodyEl.innerHTML = `
      <div>
        <div class="dr-sec-lbl"><span>Surface backdrop</span></div>
        <div class="dr-seg" style="flex-wrap:wrap">${{modeChips}}</div>
      </div>
      <div style="display:flex;flex-direction:column;gap:8px">
        <div class="dr-sec-lbl"><span>Background image</span></div>
        <input class="wg-in" id="drWallUrl" type="text" value="${{esc(HOME_CFG.wallpaper_url || '')}}" placeholder="https://... or /path/to/image.png" />
        <div style="display:flex;gap:6px">
          <button class="wg-mini-btn accent" type="button" id="drWallPick" style="flex:1">Upload image</button>
          <button class="wg-mini-btn" type="button" id="drWallApply">Apply URL</button>
          <button class="wg-mini-btn" type="button" id="drWallClear">Clear</button>
        </div>
        <div class="dr-row">
          <span>Scrim dim (${{dim}}%)</span>
          <input id="drWallDim" type="range" min="0" max="90" step="5" value="${{dim}}" style="width:120px;accent-color:var(--accent)" />
        </div>
        <div class="dr-row">
          <span>Image blur (${{blur}}px)</span>
          <input id="drWallBlur" type="range" min="0" max="24" step="1" value="${{blur}}" style="width:120px;accent-color:var(--accent)" />
        </div>
      </div>
      ${{customBgHtml}}
    `;
    return;
  }}

  if (drawerTab === 'search') {{
    const varCards = (HOME_CATALOG.search_variants || []).map((v) => `
      <button class="dr-var-card${{HOME_CFG.search_variant === v.id ? ' active' : ''}}" type="button" data-dr-sb-var="${{esc(v.id)}}" title="${{esc(v.hint)}}">
        <div class="dr-var-mini">${{variantMiniGlyph(v.id)}}</div>
        <div class="dr-var-name">${{esc(v.label)}}</div>
      </button>
    `).join('');
    const sizeBtns = (HOME_CATALOG.search_sizes || []).map((s) =>
      `<button class="dr-chip${{HOME_CFG.search_size === s.id ? ' active' : ''}}" type="button" data-dr-sb-size="${{esc(s.id)}}">${{esc(s.label)}}</button>`
    ).join('');
    const radBtns = (HOME_CATALOG.search_radii || []).map((r) =>
      `<button class="dr-chip${{HOME_CFG.search_radius === r.id ? ' active' : ''}}" type="button" data-dr-sb-rad="${{esc(r.id)}}">${{esc(r.label)}}</button>`
    ).join('');
    drBodyEl.innerHTML = `
      <div>
        <div class="dr-sec-lbl"><span>Search box variant</span></div>
        <div class="dr-var-grid">${{varCards}}</div>
      </div>
      <div>
        <div class="dr-sec-lbl"><span>Size</span></div>
        <div class="dr-seg">${{sizeBtns}}</div>
      </div>
      <div>
        <div class="dr-sec-lbl"><span>Corner shape</span></div>
        <div class="dr-seg">${{radBtns}}</div>
      </div>
      <div>
        <div class="dr-sec-lbl"><span>Custom placeholder</span></div>
        <input class="wg-in" id="drSearchPh" type="text" maxlength="64" value="${{esc(HOME_CFG.search_placeholder || '')}}" placeholder="Leave blank for engine default..." />
      </div>
      <div>
        <div class="dr-row">
          <span>Show search bar</span>
          <button class="wg-mini-btn${{HOME_CFG.show_search_bar !== false ? ' active' : ''}}" type="button" data-dr-toggle="show_search_bar">${{HOME_CFG.show_search_bar !== false ? 'On' : 'Off'}}</button>
        </div>
        <div class="dr-row">
          <span>Engine switcher pill</span>
          <button class="wg-mini-btn${{HOME_CFG.search_show_engine_badge ? ' active' : ''}}" type="button" data-dr-toggle="search_show_engine_badge">${{HOME_CFG.search_show_engine_badge ? 'On' : 'Off'}}</button>
        </div>
        <div class="dr-row">
          <span>Submit arrow button</span>
          <button class="wg-mini-btn${{HOME_CFG.search_show_submit !== false ? ' active' : ''}}" type="button" data-dr-toggle="search_show_submit">${{HOME_CFG.search_show_submit !== false ? 'On' : 'Off'}}</button>
        </div>
      </div>
    `;
    return;
  }}

  const stBtns = (HOME_CATALOG.shortcut_styles || []).map((st) => `
    <div class="dr-wg-item${{HOME_CFG.shortcut_style === st.id ? ' active' : ''}}">
      <div style="min-width:0">
        <div class="dr-wg-name">${{esc(st.label)}}</div>
        <div class="dr-wg-desc">${{esc(st.hint)}}</div>
      </div>
      <button class="wg-mini-btn${{HOME_CFG.shortcut_style === st.id ? ' accent' : ''}}" type="button" data-dr-sc-style="${{esc(st.id)}}">${{HOME_CFG.shortcut_style === st.id ? 'Active' : 'Use'}}</button>
    </div>
  `).join('');
  const scCols = (HOME_CATALOG.shortcut_columns || [4, 5, 6, 8]).map((n) =>
    `<button class="dr-chip${{Number(HOME_CFG.shortcut_columns) === n ? ' active' : ''}}" type="button" data-dr-sc-cols="${{n}}">${{n}}</button>`
  ).join('');
  drBodyEl.innerHTML = `
    <div style="display:flex;flex-direction:column;gap:8px">
      <div class="dr-sec-lbl"><span>Shortcut appearance</span></div>
      ${{stBtns}}
    </div>
    <div>
      <div class="dr-sec-lbl"><span>Columns per row</span></div>
      <div class="dr-seg">${{scCols}}</div>
    </div>
    <div>
      <div class="dr-row">
        <span>Show pinned shortcuts</span>
        <button class="wg-mini-btn${{HOME_CFG.show_shortcuts !== false ? ' active' : ''}}" type="button" data-dr-toggle="show_shortcuts">${{HOME_CFG.show_shortcuts !== false ? 'On' : 'Off'}}</button>
      </div>
    </div>
  `;
}}

function renderShortcuts() {{
  const editSvg = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4 12.5-12.5z"/></svg>';
  const delSvg = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" aria-hidden="true"><path d="M18 6L6 18M6 6l12 12"/></svg>';
  const addSvg = PLUS_SVG;

  const tiles = (SHORTCUTS || []).map((sc) => {{
    const href = safeHref(sc.url);
    if (!href) return '';
    const host = hostOf(href);
    const label = (sc.title || host || href).trim();
    const mono = monogramOf(label, host);
    const fav = originOf(href) ? originOf(href) + '/favicon.ico' : '';
    const imgTag = fav
      ? `<img class="sc-ico" src="${{esc(fav)}}" width="34" height="34" alt="" loading="lazy" onload="this.classList.add('loaded')" onerror="this.remove()" />`
      : '';
    return `
      <div class="sc-item">
        <a class="sc-link" href="${{esc(href)}}" title="${{esc(label)}} — ${{esc(host)}}">
          <span class="sc-tile">${{imgTag}}<span class="sc-mono">${{esc(mono)}}</span></span>
          <span class="sc-label">${{esc(label)}}</span>
        </a>
        <span class="sc-tip" aria-hidden="true">${{esc(label)}}</span>
        <div class="sc-ops">
          <button class="sc-op" type="button" data-edit-sc="${{esc(sc.id)}}" aria-label="Edit ${{esc(label)}}">${{editSvg}}</button>
          <button class="sc-op" type="button" data-del-sc="${{esc(sc.id)}}" aria-label="Remove ${{esc(label)}}">${{delSvg}}</button>
        </div>
      </div>
    `;
  }}).join('');

  const addTile = `
    <div class="sc-item">
      <button class="sc-add-btn" id="btnAddShortcut" type="button" aria-label="Add pinned shortcut" title="Add shortcut">
        <span class="sc-add-tile">${{addSvg}}</span>
        <span class="sc-label">Add</span>
      </button>
    </div>
  `;
  gridEl.innerHTML = tiles + addTile;
}}

function openEditor(sc) {{
  editingId = sc ? sc.id : null;
  edTitleEl.textContent = sc ? 'Edit shortcut' : 'Add shortcut';
  nameIn.value = sc ? (sc.title || '') : '';
  urlIn.value = sc ? (sc.url || '') : '';
  editorEl.classList.add('open');
  (sc ? nameIn : urlIn).focus();
}}

function closeEditor() {{
  editingId = null;
  editorEl.classList.remove('open');
  nameIn.value = '';
  urlIn.value = '';
}}

window.__zenkoSyncShortcuts = (next) => {{
  if (Array.isArray(next)) {{ SHORTCUTS = next; renderShortcuts(); }}
}};
window.__zenkoSyncWidgetData = (next) => {{
  if (next && typeof next === 'object') {{ WIDGET_PREFS = next; renderWidgets(); }}
}};
window.__zenkoSyncHomeFeeds = (next) => {{
  feedsFetchPending = false;
  if (next && typeof next === 'object') {{ HOME_FEEDS = next; renderWidgets(); }}
}};
window.__zenkoSyncGeoCities = (list) => {{
  weatherCityResults = Array.isArray(list) ? list : [];
  renderWidgets();
  const inp = document.getElementById('wCitySearch');
  if (inp) inp.focus();
}};
window.__zenkoSyncSearchEngine = (engId) => {{
  if (engId && SEARCH_ENGINES.some((e) => e.id === engId)) {{
    ACTIVE_ENGINE_ID = engId;
    syncSearchPlaceholder();
    renderEngineMenu();
  }}
}};
window.__zenkoSyncCustomStudio = (studio) => {{
  if (studio && typeof studio === 'object') {{
    CUSTOM_STUDIO = {{
      widgets: Array.isArray(studio.widgets) ? studio.widgets : [],
      backgrounds: Array.isArray(studio.backgrounds) ? studio.backgrounds : [],
    }};
    mountedCustomBgId = '';
    applyHomeConfig(HOME_CFG);
    if (drawerOpen) renderDrawerBody();
  }}
}};
window.__zenkoUpdateCustomWidgetData = (wid, nextData) => {{
  if (!wid) return;
  if (CUSTOM_STUDIO && Array.isArray(CUSTOM_STUDIO.widgets)) {{
    const hit = CUSTOM_STUDIO.widgets.find((w) => w.id === wid);
    if (hit) hit.data = nextData;
  }}
  const fr = document.querySelector(`.wg-custom-frame[data-cw-id="${{wid}}"]`);
  if (fr && fr.contentWindow) {{
    try {{ fr.contentWindow.postMessage({{ type: 'zenko-data', data: nextData }}, '*'); }} catch (_) {{}}
  }}
}};

/* ── Event Wiring ── */
homeFabEl.addEventListener('click', () => setDrawerOpen(!drawerOpen));
document.getElementById('drClose').addEventListener('click', () => setDrawerOpen(false));
drawerBackdropEl.addEventListener('click', () => setDrawerOpen(false));
document.getElementById('drOpenSettings').addEventListener('click', () => {{
  setDrawerOpen(false);
  postInternal({{ op: 'open_internal', uri: 'zenko://settings' }});
}});

drawerEl.addEventListener('click', (e) => {{
  const tab = e.target.closest('[data-dr-tab]');
  if (tab) {{ drawerTab = tab.dataset.drTab; renderDrawerBody(); return; }}
  const wgCols = e.target.closest('[data-dr-wg-cols]');
  if (wgCols) {{ persistHomePatch({{ widget_columns: Number(wgCols.dataset.drWgCols) || 2 }}); return; }}
  const toggleWg = e.target.closest('[data-dr-toggle-wg]');
  if (toggleWg) {{
    const id = toggleWg.dataset.drToggleWg;
    const cur = Array.isArray(HOME_CFG.widgets) ? HOME_CFG.widgets.slice() : [];
    const idx = cur.indexOf(id);
    if (idx >= 0) cur.splice(idx, 1); else cur.push(id);
    persistHomePatch({{ widgets: cur }});
    return;
  }}
  const sbVar = e.target.closest('[data-dr-sb-var]');
  if (sbVar) {{ persistHomePatch({{ search_variant: sbVar.dataset.drSbVar }}); return; }}
  const sbSize = e.target.closest('[data-dr-sb-size]');
  if (sbSize) {{ persistHomePatch({{ search_size: sbSize.dataset.drSbSize }}); return; }}
  const sbRad = e.target.closest('[data-dr-sb-rad]');
  if (sbRad) {{ persistHomePatch({{ search_radius: sbRad.dataset.drSbRad }}); return; }}
  const scStyle = e.target.closest('[data-dr-sc-style]');
  if (scStyle) {{ persistHomePatch({{ shortcut_style: scStyle.dataset.drScStyle }}); return; }}
  const scCols = e.target.closest('[data-dr-sc-cols]');
  if (scCols) {{ persistHomePatch({{ shortcut_columns: Number(scCols.dataset.drScCols) || 6 }}); return; }}
  const bdPick = e.target.closest('[data-dr-backdrop]');
  if (bdPick) {{ persistHomePatch({{ backdrop: bdPick.dataset.drBackdrop }}); return; }}
  if (e.target.closest('#drWallPick')) {{
    postInternal({{ op: 'pick_image_file', target: 'home' }});
    return;
  }}
  if (e.target.closest('#drWallApply')) {{
    const inp = document.getElementById('drWallUrl');
    const url = (inp && inp.value || '').trim();
    if (url) {{
      postInternal({{ op: 'import_image_url', target: 'home', url }});
    }}
    return;
  }}
  if (e.target.closest('#drWallClear')) {{
    persistHomePatch({{ wallpaper_url: '', backdrop: 'flat' }});
    return;
  }}
  const tog = e.target.closest('[data-dr-toggle]');
  if (tog) {{
    const key = tog.dataset.drToggle;
    const curVal = key === 'search_show_engine_badge' ? Boolean(HOME_CFG[key]) : HOME_CFG[key] !== false;
    persistHomePatch({{ [key]: !curVal }});
  }}
}});

let drPhTimer = null;
drawerEl.addEventListener('input', (e) => {{
  if (e.target && e.target.id === 'drSearchPh') {{
    const val = String(e.target.value || '').trim().slice(0, 64);
    HOME_CFG.search_placeholder = val;
    syncSearchPlaceholder();
    clearTimeout(drPhTimer);
    drPhTimer = setTimeout(() => persistHomePatch({{ search_placeholder: val }}), 260);
  }} else if (e.target && e.target.id === 'drWallDim') {{
    const v = Math.max(0, Math.min(90, Number(e.target.value) || 0));
    persistHomePatch({{ wallpaper_dim: v }});
  }} else if (e.target && e.target.id === 'drWallBlur') {{
    const v = Math.max(0, Math.min(24, Number(e.target.value) || 0));
    persistHomePatch({{ wallpaper_blur: v }});
  }}
}});

widgetsGridEl.addEventListener('click', (e) => {{
  const rm = e.target.closest('[data-wg-remove]');
  if (rm) {{
    persistHomePatch({{ widgets: (HOME_CFG.widgets || []).filter((w) => w !== rm.dataset.wgRemove) }});
    return;
  }}
  const mv = e.target.closest('[data-wg-move]');
  if (mv) {{
    const arr = (HOME_CFG.widgets || []).slice();
    const idx = arr.indexOf(mv.dataset.wgMove);
    const dst = idx + (Number(mv.dataset.dir) || 0);
    if (idx >= 0 && dst >= 0 && dst < arr.length) {{
      [arr[idx], arr[dst]] = [arr[dst], arr[idx]];
      persistHomePatch({{ widgets: arr }});
    }}
    return;
  }}
  if (e.target.closest('[data-wg-refresh]')) {{ requestHomeFeeds(true); return; }}
  const focBtn = e.target.closest('[data-home-focus-toggle]');
  if (focBtn) {{
    if (focBtn.dataset.homeFocusToggle === 'stop') {{
      postInternal({{ op: 'focus_session_stop' }});
      if (FOCUS_REPORT && FOCUS_REPORT.focus_session) FOCUS_REPORT.focus_session.active = false;
      FOCUS_REPORT.focus_remaining_secs = 0;
    }} else {{
      postInternal({{ op: 'focus_session_start', minutes: 25 }});
      FOCUS_REPORT = Object.assign({{}}, FOCUS_REPORT || {{}}, {{
        focus_session: {{ active: true, label: 'Deep Focus' }},
        focus_remaining_secs: 1500,
      }});
    }}
    renderWidgets();
    return;
  }}
  if (e.target.closest('[data-w-city-toggle]')) {{
    weatherCityOpen = !weatherCityOpen;
    weatherCityResults = [];
    renderWidgets();
    if (weatherCityOpen) {{
      const inp = document.getElementById('wCitySearch');
      if (inp) inp.focus();
    }}
    return;
  }}
  const pickCity = e.target.closest('[data-w-pick-city]');
  if (pickCity) {{
    const hit = weatherCityResults[Number(pickCity.dataset.wPickCity)];
    if (hit) {{
      weatherCityOpen = false;
      weatherCityResults = [];
      saveWidgetPrefs({{ weather_city: hit.name, weather_lat: hit.lat, weather_lon: hit.lon }}, true);
    }}
    return;
  }}
  if (e.target.closest('[data-w-unit-toggle]')) {{
    saveWidgetPrefs({{ temp_unit: WIDGET_PREFS.temp_unit === 'f' ? 'c' : 'f' }}, false);
    return;
  }}
  if (e.target.closest('[data-stock-toggle-add]')) {{
    stockAddOpen = !stockAddOpen;
    renderWidgets();
    if (stockAddOpen) {{ const i = document.getElementById('stockAddIn'); if (i) i.focus(); }}
    return;
  }}
  const sDel = e.target.closest('[data-stock-del]');
  if (sDel) {{
    const next = (WIDGET_PREFS.stock_symbols || []).filter((s) => s !== sDel.dataset.stockDel);
    if (next.length) saveWidgetPrefs({{ stock_symbols: next }}, true);
    return;
  }}
  if (e.target.closest('[data-crypto-toggle-add]')) {{
    cryptoAddOpen = !cryptoAddOpen;
    renderWidgets();
    return;
  }}
  const cAdd = e.target.closest('[data-crypto-add]');
  if (cAdd) {{
    const cur = (WIDGET_PREFS.crypto_ids || []).slice();
    if (!cur.includes(cAdd.dataset.cryptoAdd)) {{
      cur.push(cAdd.dataset.cryptoAdd);
      saveWidgetPrefs({{ crypto_ids: cur }}, true);
    }}
    return;
  }}
  const cDel = e.target.closest('[data-crypto-del]');
  if (cDel) {{
    const next = (WIDGET_PREFS.crypto_ids || []).filter((c) => c !== cDel.dataset.cryptoDel);
    if (next.length) saveWidgetPrefs({{ crypto_ids: next }}, true);
    return;
  }}
  const fxB = e.target.closest('[data-fx-base]');
  if (fxB) {{
    const nextBase = fxB.dataset.fxBase;
    const targets = ['USD', 'EUR', 'GBP', 'INR', 'JPY'].filter((c) => c !== nextBase).slice(0, 4);
    saveWidgetPrefs({{ fx_base: nextBase, fx_targets: targets }}, true);
    return;
  }}
  const cz = e.target.closest('[data-chrono-tz]');
  if (cz) {{
    saveWidgetPrefs({{ clock_tz: cz.dataset.chronoTz, clock_label: cz.dataset.chronoLbl || cz.dataset.chronoTz }}, false);
  }}
}});

widgetsGridEl.addEventListener('submit', (e) => {{
  if (e.target && e.target.dataset.stockAddForm) {{
    e.preventDefault();
    const inp = document.getElementById('stockAddIn');
    const sym = (inp && inp.value || '').trim().toUpperCase();
    if (!sym) return;
    const cur = (WIDGET_PREFS.stock_symbols || []).slice();
    if (!cur.includes(sym) && cur.length < 8) {{
      cur.push(sym);
      stockAddOpen = false;
      saveWidgetPrefs({{ stock_symbols: cur }}, true);
    }}
  }}
}});

widgetsGridEl.addEventListener('input', (e) => {{
  if (e.target && e.target.id === 'wCitySearch') {{
    const val = (e.target.value || '').trim();
    clearTimeout(citySearchTimer);
    if (val.length >= 2) {{
      citySearchTimer = setTimeout(() => postInternal({{ op: 'home_weather_geocode', query: val }}), 300);
    }}
  }} else if (e.target && e.target.id === 'fxAmtIn') {{
    const n = Number(e.target.value);
    if (Number.isFinite(n) && n > 0) {{
      fxAmount = n;
      renderWidgets();
      const el = document.getElementById('fxAmtIn');
      if (el) {{ el.focus(); el.value = String(n); }}
    }}
  }}
}});

/* Engine switcher dropdown inside search bar */
if (engPill && engMenu) {{
  engPill.addEventListener('click', (e) => {{
    e.stopPropagation();
    const open = !engMenu.classList.contains('open');
    engMenu.classList.toggle('open', open);
    engPill.setAttribute('aria-expanded', open ? 'true' : 'false');
  }});
  engMenu.addEventListener('click', (e) => {{
    const opt = e.target.closest('[data-pick-engine]');
    if (!opt) return;
    ACTIVE_ENGINE_ID = opt.dataset.pickEngine;
    engMenu.classList.remove('open');
    engPill.setAttribute('aria-expanded', 'false');
    syncSearchPlaceholder();
    renderEngineMenu();
    postInternal({{ op: 'home_update', home: HOME_CFG, search_engine: ACTIVE_ENGINE_ID }});
    q.focus();
  }});
  document.addEventListener('click', (e) => {{
    if (!e.target.closest('#engWrap')) {{
      engMenu.classList.remove('open');
      engPill.setAttribute('aria-expanded', 'false');
    }}
  }});
}}

sf.addEventListener('click', (e) => {{
  if (HOME_CFG.search_variant === 'seek' && sf.dataset.seekOpen !== '1') {{
    e.preventDefault();
    sf.dataset.seekOpen = '1';
    setTimeout(() => q.focus(), 60);
  }}
}});
q.addEventListener('focus', () => {{
  if (HOME_CFG.search_variant === 'seek') sf.dataset.seekOpen = '1';
}});
q.addEventListener('blur', () => {{
  if (HOME_CFG.search_variant === 'seek' && !(q.value || '').trim()) {{
    setTimeout(() => {{
      if (document.activeElement !== q && !document.activeElement?.closest('#sf')) {{
        sf.dataset.seekOpen = '0';
      }}
    }}, 120);
  }}
}});

const prefetchedHosts = new Set();
let scPrefetchTimer = 0;
let qPrefetchTimer = 0;
function prefetchHostUrl(url) {{
  try {{
    const u = new URL(String(url || ''));
    if (u.protocol !== 'https:' && u.protocol !== 'http:') return;
    const h = String(u.hostname || '').toLowerCase();
    if (!h || prefetchedHosts.has(h)) return;
    if (prefetchedHosts.size >= 64) {{
      const oldest = prefetchedHosts.values().next().value;
      if (oldest) prefetchedHosts.delete(oldest);
    }}
    prefetchedHosts.add(h);
    postInternal({{ op: 'prefetch_host', url: u.origin }});
  }} catch (_) {{}}
}}

gridEl.addEventListener('pointerover', (e) => {{
  const link = e.target.closest('a.sc-link[href]');
  clearTimeout(scPrefetchTimer);
  if (!link) return;
  const href = link.href;
  scPrefetchTimer = setTimeout(() => prefetchHostUrl(href), 40);
}}, {{ passive: true }});
gridEl.addEventListener('pointerdown', (e) => {{
  const link = e.target.closest('a.sc-link[href]');
  if (link) {{
    clearTimeout(scPrefetchTimer);
    prefetchHostUrl(link.href);
  }}
}}, {{ passive: true }});

gridEl.addEventListener('click', (e) => {{
  if (e.target.closest('#btnAddShortcut')) {{ openEditor(null); return; }}
  const editBtn = e.target.closest('[data-edit-sc]');
  if (editBtn) {{
    e.preventDefault(); e.stopPropagation();
    const sc = (SHORTCUTS || []).find((s) => s.id === editBtn.dataset.editSc);
    if (sc) openEditor(sc);
    return;
  }}
  const delBtn = e.target.closest('[data-del-sc]');
  if (delBtn) {{
    e.preventDefault(); e.stopPropagation();
    const id = delBtn.dataset.delSc;
    SHORTCUTS = (SHORTCUTS || []).filter((s) => s.id !== id);
    renderShortcuts();
    postInternal({{ op: 'shortcut_delete', id }});
  }}
}});

document.getElementById('scCancel').addEventListener('click', closeEditor);
editorEl.addEventListener('submit', (e) => {{
  e.preventDefault();
  const title = nameIn.value.trim();
  const url = urlIn.value.trim();
  if (!url) return;
  postInternal({{ op: 'shortcut_upsert', id: editingId || '', title, url }});
  closeEditor();
}});

function detectBang(raw) {{
  const parts = raw.trim().split(/\s+/);
  if (!parts[0]) return null;
  if (parts[0].startsWith('!') && parts[0].length > 1) {{
    const key = parts[0].slice(1).toLowerCase();
    if (BANGS[key]) return {{ key, info: BANGS[key], query: parts.slice(1).join(' ') }};
  }}
  if (parts.length >= 2 && parts[parts.length - 1].startsWith('!')) {{
    const key = parts[parts.length - 1].slice(1).toLowerCase();
    if (BANGS[key]) return {{ key, info: BANGS[key], query: parts.slice(0, -1).join(' ') }};
  }}
  return null;
}}

function syncBangBadge() {{
  const raw = (q.value || '').trim();
  sf.dataset.hasVal = raw ? '1' : '0';
  const hit = detectBang(raw);
  if (hit) {{ bb.textContent = hit.info[2] || ('!' + hit.key); bb.classList.add('on'); }}
  else {{ bb.textContent = ''; bb.classList.remove('on'); }}
  clearTimeout(qPrefetchTimer);
  if (raw.length >= 2) {{
    qPrefetchTimer = setTimeout(() => {{
      if (hit) {{
        prefetchHostUrl(hit.info[1] || hit.info[0]);
      }} else if (/^https?:\/\//i.test(raw)) {{
        prefetchHostUrl(raw);
      }} else if (!/\s/.test(raw) && /\.[a-z]{{2,}}($|[/:?#])/i.test(raw)) {{
        prefetchHostUrl('https://' + raw);
      }} else {{
        prefetchHostUrl(activeEngineObj().tpl.replace('{{query}}', ''));
      }}
    }}, 140);
  }}
}}

q.addEventListener('input', syncBangBadge);
document.addEventListener('keydown', (e) => {{
  const tag = (document.activeElement || {{}}).tagName;
  if (e.key === '/' && !['INPUT', 'TEXTAREA'].includes(tag) && !e.ctrlKey && !e.metaKey && !e.altKey) {{
    e.preventDefault();
    if (HOME_CFG.search_variant === 'seek') sf.dataset.seekOpen = '1';
    q.focus();
  }} else if (e.key === 'Escape') {{
    if (drawerOpen) setDrawerOpen(false);
    else if (editorEl.classList.contains('open')) closeEditor();
    else if (document.activeElement === q) {{
      if (q.value) {{ q.value = ''; syncBangBadge(); }}
      else if (HOME_CFG.search_variant === 'seek') {{ q.blur(); sf.dataset.seekOpen = '0'; }}
    }}
  }}
}});

sf.addEventListener('submit', (e) => {{
  e.preventDefault();
  const raw = (q.value || '').trim();
  if (!raw) return;
  const hit = detectBang(raw);
  if (hit) {{
    location.href = hit.query ? hit.info[0].replace('{{query}}', encodeURIComponent(hit.query)) : hit.info[1];
    return;
  }}
  if (/^https?:\/\//i.test(raw)) {{ location.href = raw; return; }}
  if (!/\s/.test(raw) && (raw.startsWith('localhost') || raw.startsWith('127.') || /\.[a-z]{{2,}}($|[/:?#])/i.test(raw))) {{
    location.href = (raw.startsWith('localhost') || raw.startsWith('127.') ? 'http://' : 'https://') + raw;
    return;
  }}
  location.href = activeEngineObj().tpl.replace('{{query}}', encodeURIComponent(raw));
}});

window.__zenkoApplyAppearance = (ap) => {{
  if (!ap) return;
  const r = document.documentElement.style;
  if (ap.scheme) r.colorScheme = ap.scheme;
  if (ap.bg) r.setProperty('--bg', ap.bg);
  if (ap.surface) r.setProperty('--surface', ap.surface);
  if (ap.border) r.setProperty('--border', ap.border);
  if (ap.text) r.setProperty('--text', ap.text);
  if (ap.muted) r.setProperty('--muted', ap.muted);
  if (ap.accent) r.setProperty('--accent', ap.accent);
  if (ap.font_ui) r.setProperty('--font-ui', ap.font_ui);
  if (ap.font_display) r.setProperty('--font-display', ap.font_display);
  if (ap.font_mono) r.setProperty('--font-mono', ap.font_mono);
  if (ap.font_tracking) r.setProperty('--font-tracking', ap.font_tracking);
  BG_PAL = Object.assign({{}}, BG_PAL, {{
    bg: ap.bg || BG_PAL.bg,
    surface: ap.surface || BG_PAL.surface,
    border: ap.border || BG_PAL.border,
    text: ap.text || BG_PAL.text,
    muted: ap.muted || BG_PAL.muted,
    accent: ap.accent || BG_PAL.accent,
    scheme: ap.scheme || BG_PAL.scheme,
    font_mono: ap.font_mono || BG_PAL.font_mono,
  }});
  if (BG_CTRL) BG_CTRL.setPalette(BG_PAL);
  if (typeof ap.custom_fonts_css === 'string') {{
    const fs = document.getElementById('zenkoCustomFonts');
    if (fs) fs.textContent = ap.custom_fonts_css;
  }}
  broadcastThemeToSandboxedFrames();
  if (typeof ap.icon_anim === 'boolean') {{
    document.documentElement.dataset.iconAnim = ap.icon_anim ? 'true' : 'false';
  }}
  if (ap.icons) {{
    document.querySelectorAll('svg[data-zi]').forEach((svg) => {{
      const k = svg.dataset.zi;
      if (ap.icons[k]) svg.innerHTML = ap.icons[k];
      if (ap.icon_sw) svg.setAttribute('stroke-width', ap.icon_sw);
      if (ap.icon_cap) svg.setAttribute('stroke-linecap', ap.icon_cap);
      if (ap.icon_join) svg.setAttribute('stroke-linejoin', ap.icon_join);
    }});
    if (ap.icons.plus) {{
      PLUS_SVG = `<svg class="zi zi-anim-scale" data-zi="plus" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${{ap.icon_sw || '1.75'}}" stroke-linecap="${{ap.icon_cap || 'round'}}" stroke-linejoin="${{ap.icon_join || 'round'}}" aria-hidden="true">${{ap.icons.plus}}</svg>`;
    }}
  }}
}};

applyHomeConfig(HOME_CFG);
setInterval(updateClock, 15000);
renderShortcuts();
requestHomeFeeds(false);
</script>
</body>
</html>"##,
        app_name = escape_html(ZBROWSER_APP_NAME),
        eng_label = escape_html(eng.label),
        font_ui = font.css_stack,
        font_display = font.display_stack,
        font_mono = font.mono_stack,
        font_tracking = font.letter_spacing,
        custom_fonts_css = custom_fonts_css,
        icon_motion_css = ZENKO_ICON_MOTION_CSS,
        home_bg_host_css = ZENKO_HOME_BG_HOST_CSS,
        home_bg_js = ZENKO_HOME_BACKGROUNDS_JS,
        initial_bg_script = initial_bg_script,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_browser_core::upsert_pinned_shortcut;

    #[test]
    fn start_page_inherits_theme_escapes_xss_and_ranks_frecency() {
        let tmp = std::env::temp_dir().join(format!(
            "zenko_startpage_{}",
            zenko_browser_core::new_id()
        ));
        let _ = std::fs::create_dir_all(&tmp);
        let bms = vec![BrowserBookmark::new_link(
            "bm_1".into(),
            "Zenko".into(),
            "https://github.com/aswin402/zenko".into(),
            String::new(),
            Vec::new(),
            "2026-12-20T00:00:00Z".into(),
        )];
        let _ = std::fs::write(
            tmp.join(ZBROWSER_BOOKMARKS_FILENAME),
            serde_json::to_vec(&bms).unwrap(),
        );
        upsert_pinned_shortcut(
            &tmp,
            None,
            "</script><script>alert(1)</script>Zenko",
            "https://github.com/aswin402/zenko",
        )
        .expect("add shortcut");
        let hist = vec![
            BrowserHistoryEntry {
                url: "https://docs.rs/tokio".into(),
                title: "Tokio Docs".into(),
                visited_at: "2026-12-20T00:00:00Z".into(),
                visit_count: 1,
                ..BrowserHistoryEntry::default()
            },
            BrowserHistoryEntry {
                url: "https://youtube.com/".into(),
                title: "YouTube".into(),
                visited_at: "2026-12-19T00:00:00Z".into(),
                visit_count: 25,
                ..BrowserHistoryEntry::default()
            },
        ];
        let _ = std::fs::write(
            tmp.join(ZBROWSER_HISTORY_FILENAME),
            serde_json::to_vec(&hist).unwrap(),
        );

        let mut theme = BrowserThemeColors::default();
        theme.bg = "#101216".into();
        theme.accent = "#ea5829".into();
        let html = render_start_page_html(&tmp, &theme, "brave");
        assert!(html.contains("color-scheme: dark;"));
        assert!(html.contains("--bg: #101216"));
        assert!(html.contains("--accent: #ea5829"));
        assert!(html.contains("Brave Search"));
        assert!(html.contains("id=\"clock\""));
        assert!(html.contains("id=\"shortcutsGrid\""));
        assert!(html.contains("id=\"widgetsGrid\""));
        assert!(html.contains("id=\"homeDrawer\""));
        assert!(html.contains("data-sc-style=\"icon_only\""));
        assert!(html.contains("data-sb-variant=\"glass\""));
        assert!(html.contains("data-sb-variant=\"dual\""));
        assert!(html.contains("wSkyCanvas"));
        assert!(html.contains("chronoCanvas"));
        assert!(html.contains("solar_orbit"));
        assert!(html.contains("air_quality"));
        assert!(!html.contains("radial-gradient"));
        assert!(!html.contains("Private local session"));
        assert!(!html.contains("Frequent &amp; recent"));
        assert!(!html.contains("Pinned bookmarks"));
        assert!(!html.contains("DevTools"));
        assert!(!html.contains("</script><script>alert(1)"));
        assert!(html.contains("\\u003c/script\\u003e"));

        let ac = collect_url_autocomplete_entries(&tmp);
        assert_eq!(ac[0], "https://github.com/aswin402/zenko");
        assert_eq!(ac[1], "https://youtube.com/");
        assert!(ac.iter().any(|s| s == "!yt "));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
