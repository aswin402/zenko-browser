//! Minimal `true-black-flat` `zenko://home` Start Page & Frecency Autocomplete
//! candidate generator for Zenko Browser (`zenko-webkit`).
//! Renders a calm centered search bar and Firefox-style pinned shortcuts grid
//! (`browser_shortcuts.json`) strictly inheriting active 60/30/10 theme tokens.

use crate::home_backgrounds::{
    ZENKO_HOME_BACKGROUNDS_JS, ZENKO_HOME_BG_HOST_CSS, decompress_background_js,
};
use crate::icons::{ChromeIcon, IconPackStyle, ZENKO_ICON_MOTION_CSS, render_web_icon_svg};
use crate::internal_pages::safe_json_for_script;
use std::collections::HashSet;
use std::path::Path;
use zenko_browser_core::{
    BrowserBookmark, BrowserHistoryEntry, BrowserThemeColors, HomePageConfig, ZBROWSER_APP_NAME,
    ZBROWSER_BOOKMARKS_FILENAME, ZBROWSER_DEFAULT_FONT_PRESET, ZBROWSER_DEFAULT_ICON_PACK,
    ZBROWSER_HISTORY_FILENAME, ZBROWSER_SEARCH_BANGS, ZBROWSER_URL_AUTOCOMPLETE_MAX,
    find_browser_search_engine, find_font_preset, load_custom_bangs, load_pinned_shortcuts,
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
    let home_json = safe_json_for_script(&serde_json::json!(&home));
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
    let font = find_font_preset(font_preset_id);
    let icon_anim = match IconPackStyle::parse(icon_pack_id).is_animated() {
        true => "true",
        false => "false",
    };
    let search_svg = render_web_icon_svg(icon_pack_id, ChromeIcon::Search, "search-ico");
    let forward_svg = render_web_icon_svg(icon_pack_id, ChromeIcon::Forward, "");
    let plus_svg_json =
        safe_json_for_script(&serde_json::json!(render_web_icon_svg(icon_pack_id, ChromeIcon::Plus, "")));

    let eng = find_browser_search_engine(search_engine_id);
    let shortcuts = load_pinned_shortcuts(data_dir);
    let shortcuts_json = safe_json_for_script(&serde_json::json!(shortcuts));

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

    let default_tpl_json = serde_json::to_string(eng.query_template)
        .unwrap_or_else(|_| "\"https://duckduckgo.com/?q={query}\"".into());
    let init_pal_json = safe_json_for_script(&serde_json::json!({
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
        r#"<!doctype html>
<html lang="en" data-icon-anim="{icon_anim}">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>{app_name}</title>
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
.bg-canvas {{
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  opacity: 0;
  transition: opacity 280ms ease;
}}

.canvas {{
  position: relative;
  z-index: 1;
  min-height: 100vh;
  max-width: 820px;
  width: 100%;
  margin: 0 auto;
  padding: 56px 28px 64px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  pointer-events: none;
}}
.time-head, .search-wrap, .shortcuts-wrap {{
  pointer-events: auto;
}}
body.has-anim-bg .clock,
body.has-anim-bg .date-line,
body.has-anim-bg .greeting,
body.has-anim-bg .sc-label {{
  text-shadow: 0 1px 12px color-mix(in srgb, var(--bg) 76%, transparent);
}}
body[data-align="top"] .canvas {{
  justify-content: flex-start;
  padding-top: 13vh;
}}

.time-head {{
  text-align: center;
  margin-bottom: 28px;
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

/* Minimal centered pill search bar on flat elevated surface */
.search-wrap {{
  width: 100%;
  max-width: 564px;
}}
.search-wrap.hidden {{ display: none; }}
.search {{
  display: flex;
  align-items: center;
  gap: 10px;
  height: 46px;
  padding: 0 7px 0 16px;
  background: var(--surface);
  border: 1px solid var(--rule);
  border-radius: 999px;
  transition: border-color 140ms ease;
}}
.search:focus-within {{
  border-color: var(--text);
}}
.search-ico {{
  width: 16px;
  height: 16px;
  color: var(--muted);
  flex-shrink: 0;
  display: block;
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
  font-size: 14px;
  line-height: 1;
  caret-color: var(--accent);
}}
.search input::placeholder {{ color: var(--muted); }}
.search-go {{
  appearance: none;
  -webkit-appearance: none;
  width: 32px;
  height: 32px;
  border-radius: 999px;
  border: 0;
  background: var(--text);
  color: var(--bg);
  display: grid;
  place-items: center;
  cursor: pointer;
  flex-shrink: 0;
  transition: opacity 120ms ease;
}}
.search-go:hover {{ opacity: 0.88; }}
.search-go svg {{ width: 15px; height: 15px; }}

/* Firefox-style Pinned Shortcuts grid — configurable columns (4/5/6/8) & styles (tiles/compact/minimal) */
.shortcuts-wrap {{
  width: 100%;
  max-width: 660px;
  margin-top: 36px;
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
.sc-link:focus-visible .sc-label {{
  color: var(--text);
}}

/* Hover-only mini edit & remove controls on shortcut tiles */
.sc-ops {{
  position: absolute;
  top: -6px;
  right: 2px;
  display: flex;
  gap: 3px;
  opacity: 0;
  pointer-events: none;
  transition: opacity 120ms ease;
}}
.sc-item:hover .sc-ops,
.sc-item:focus-within .sc-ops {{
  opacity: 1;
  pointer-events: auto;
}}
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
  transition: color 120ms ease, border-color 120ms ease;
}}
.sc-op svg {{ width: 11px; height: 11px; }}
.sc-op:hover {{
  color: var(--text);
  border-color: var(--text);
}}

/* Add shortcut tile */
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
.sc-add-btn:focus-visible .sc-add-tile {{
  background: var(--surface);
  border-color: var(--text);
  color: var(--text);
}}
.sc-add-btn:hover .sc-label {{ color: var(--text); }}

/* Inline flat shortcut composer (hidden until + Add or Edit is clicked) */
.sc-editor {{
  display: none;
  margin: 26px auto 0;
  width: 100%;
  max-width: 560px;
  padding: 16px 18px;
  background: var(--surface);
  border-radius: 16px;
}}
.sc-editor.open {{ display: block; }}
.sc-ed-title {{
  font-size: 13.5px;
  font-weight: 500;
  color: var(--text);
  margin-bottom: 12px;
}}
.sc-ed-row {{
  display: grid;
  grid-template-columns: 1fr 1.4fr auto auto;
  gap: 8px;
  align-items: center;
}}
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
.ed-btn.primary {{
  background: var(--text);
  border-color: var(--text);
  color: var(--bg);
}}
.ed-btn:hover {{ opacity: 0.9; }}

@media (max-width: 640px) {{
  .canvas {{ padding: 36px 16px 48px; justify-content: flex-start; }}
  .clock {{ font-size: 24px; }}
  .shortcuts {{ grid-template-columns: repeat(3, minmax(0, 1fr)); justify-content: center; gap: 18px 10px; }}
  .sc-item {{ width: 100%; }}
  .sc-label {{ width: 100%; max-width: 88px; }}
  .sc-ed-row {{ grid-template-columns: 1fr; }}
}}
@media (prefers-reduced-motion: reduce) {{
  * {{ transition: none !important; }}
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
</div>
<main class="canvas">
  <header class="time-head" id="timeHead">
    <p class="greeting hidden" id="greetingLine"></p>
    <h1 class="clock" id="clock">00:00</h1>
    <p class="date-line" id="dateLine">Ready</p>
  </header>

  <section class="search-wrap" id="searchWrap" aria-label="Search">
    <form class="search" id="sf">
      {search_svg}
      <span class="bang-badge" id="bb"></span>
      <input id="q" type="text" autofocus autocomplete="off" placeholder="Search with {eng_label} or enter address" aria-label="Search or enter address" />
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
</main>

<script>{home_bg_js}</script>
{initial_bg_script}
<script>
const DEFAULT_TPL = {default_tpl_json};
const BANGS = {bang_map_json};
let PLUS_SVG = {plus_svg_json};
let SHORTCUTS = {shortcuts_json};
let HOME_CFG = {home_json};
let BG_PAL = {init_pal_json};
const BG_CTRL = window.__zenkoMountHomeBg ? window.__zenkoMountHomeBg(document.getElementById('bgCanvas')) : null;
if (BG_CTRL) BG_CTRL.setPalette(BG_PAL);
let editingId = null;

const q = document.getElementById('q');
const bb = document.getElementById('bb');
const timeHeadEl = document.getElementById('timeHead');
const greetingEl = document.getElementById('greetingLine');
const clockEl = document.getElementById('clock');
const dateEl = document.getElementById('dateLine');
const searchWrapEl = document.getElementById('searchWrap');
const shortcutsWrapEl = document.getElementById('shortcutsWrap');
const bgWallEl = document.getElementById('bgWall');
const gridEl = document.getElementById('shortcutsGrid');
const editorEl = document.getElementById('scEditor');
const edTitleEl = document.getElementById('scEdTitle');
const nameIn = document.getElementById('scName');
const urlIn = document.getElementById('scUrl');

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
  try {{
    return new URL(u).hostname.replace(/^www\./, '');
  }} catch (_) {{
    return u.replace(/^https?:\/\//i, '').replace(/^www\./, '').split(/[/?#]/)[0] || '';
  }}
}}

function originOf(u) {{
  try {{ return new URL(u).origin; }} catch (_) {{ return ''; }}
}}

function monogramOf(title, host) {{
  const src = String(title || host || 'Z').trim();
  const m = src.match(/[A-Za-z0-9]/);
  return m ? m[0].toUpperCase() : 'Z';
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

function applyHomeConfig(cfg) {{
  HOME_CFG = Object.assign({{
    show_clock: true,
    clock_24h: true,
    show_date: true,
    greeting_text: '',
    show_search_bar: true,
    show_shortcuts: true,
    shortcut_columns: 6,
    shortcut_style: 'tiles',
    alignment: 'center',
    backdrop: 'flat',
    wallpaper_url: '',
    wallpaper_dim: 55,
    wallpaper_blur: 0,
  }}, cfg || {{}});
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

  const cols = Number(HOME_CFG.shortcut_columns) || 6;
  const style = String(HOME_CFG.shortcut_style || 'tiles');
  const effCols = style === 'compact' ? Math.min(cols, 4) : cols;
  document.documentElement.style.setProperty('--sc-cols', String(effCols));
  document.body.dataset.scStyle = style;
  document.body.dataset.align = String(HOME_CFG.alignment || 'center');
  document.body.dataset.backdrop = String(HOME_CFG.backdrop || 'flat');

  const dim = Math.max(0, Math.min(90, Number(HOME_CFG.wallpaper_dim ?? 55))) / 100;
  const blurPx = Math.max(0, Math.min(24, Number(HOME_CFG.wallpaper_blur ?? 0)));
  document.documentElement.style.setProperty('--wall-dim', String(dim));
  document.documentElement.style.setProperty('--wall-blur', blurPx + 'px');
  const wp = String(HOME_CFG.wallpaper_url || '').trim();
  const safeWp = wp && (wp.startsWith('https://') || wp.startsWith('http://') || wp.startsWith('data:image/'));
  if (HOME_CFG.backdrop === 'custom' && safeWp) {{
    bgWallEl.style.backgroundImage = 'url("' + wp.replace(/["\\\r\n]/g, '') + '")';
    document.body.classList.add('has-wall');
  }} else {{
    bgWallEl.style.backgroundImage = '';
    document.body.classList.remove('has-wall');
  }}
  const isAnim = !!(BG_CTRL && BG_CTRL.isAnimated(HOME_CFG.backdrop || 'flat'));
  document.body.classList.toggle('has-anim-bg', isAnim);
  if (BG_CTRL) BG_CTRL.setMode(HOME_CFG.backdrop || 'flat');
  updateClock();
}}
window.__zenkoApplyHomeConfig = applyHomeConfig;
applyHomeConfig(HOME_CFG);
setInterval(updateClock, 15000);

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
      ? `<img class="sc-ico" src="${{esc(fav)}}" width="28" height="28" alt="" loading="lazy" onload="this.classList.add('loaded')" onerror="this.remove()" />`
      : '';
    return `
      <div class="sc-item">
        <a class="sc-link" href="${{esc(href)}}" title="${{esc(label)}} — ${{esc(host)}}">
          <span class="sc-tile">${{imgTag}}<span class="sc-mono">${{esc(mono)}}</span></span>
          <span class="sc-label">${{esc(label)}}</span>
        </a>
        <div class="sc-ops">
          <button class="sc-op" type="button" data-edit-sc="${{esc(sc.id)}}" aria-label="Edit ${{esc(label)}}">${{editSvg}}</button>
          <button class="sc-op" type="button" data-del-sc="${{esc(sc.id)}}" aria-label="Remove ${{esc(label)}}">${{delSvg}}</button>
        </div>
      </div>
    `;
  }}).join('');

  const addTile = `
    <div class="sc-item">
      <button class="sc-add-btn" id="btnAddShortcut" type="button" aria-label="Add pinned shortcut">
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
  if (Array.isArray(next)) {{
    SHORTCUTS = next;
    renderShortcuts();
  }}
}};

gridEl.addEventListener('click', (e) => {{
  if (e.target.closest('#btnAddShortcut')) {{
    openEditor(null);
    return;
  }}
  const editBtn = e.target.closest('[data-edit-sc]');
  if (editBtn) {{
    e.preventDefault();
    e.stopPropagation();
    const sc = (SHORTCUTS || []).find((s) => s.id === editBtn.dataset.editSc);
    if (sc) openEditor(sc);
    return;
  }}
  const delBtn = e.target.closest('[data-del-sc]');
  if (delBtn) {{
    e.preventDefault();
    e.stopPropagation();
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
  const hit = detectBang(q.value || '');
  if (hit) {{
    bb.textContent = hit.info[2] || ('!' + hit.key);
    bb.classList.add('on');
  }} else {{
    bb.textContent = '';
    bb.classList.remove('on');
  }}
}}

q.addEventListener('input', syncBangBadge);
document.addEventListener('keydown', (e) => {{
  const tag = (document.activeElement || {{}}).tagName;
  if (e.key === '/' && !['INPUT', 'TEXTAREA'].includes(tag) && !e.ctrlKey && !e.metaKey && !e.altKey) {{
    e.preventDefault();
    q.focus();
  }} else if (e.key === 'Escape') {{
    if (editorEl.classList.contains('open')) {{
      closeEditor();
    }} else if (document.activeElement === q && q.value) {{
      q.value = '';
      syncBangBadge();
    }}
  }}
}});

document.getElementById('sf').addEventListener('submit', (e) => {{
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
  location.href = DEFAULT_TPL.replace('{{query}}', encodeURIComponent(raw));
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

renderShortcuts();
</script>
</body>
</html>"#,
        app_name = escape_html(ZBROWSER_APP_NAME),
        eng_label = escape_html(eng.label),
        font_ui = font.css_stack,
        font_display = font.display_stack,
        font_mono = font.mono_stack,
        font_tracking = font.letter_spacing,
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
        let bms = vec![BrowserBookmark {
            id: "bm_1".into(),
            url: "https://github.com/aswin402/zenko".into(),
            title: "Zenko".into(),
            folder: String::new(),
            tags: Vec::new(),
            created_at: "2026-12-20T00:00:00Z".into(),
        }];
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
            },
            BrowserHistoryEntry {
                url: "https://youtube.com/".into(),
                title: "YouTube".into(),
                visited_at: "2026-12-19T00:00:00Z".into(),
                visit_count: 25,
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
