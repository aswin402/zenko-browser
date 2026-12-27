//! Cross-platform 60/30/10 Obsidian Vermilion Zenko Left Sidebar Chrome (`zenko://sidebar`)
//! rendered natively inside a child WebView on macOS (`WKWebView`) and Windows (`WebView2`).
//!
//! Mirrors the Linux GTK3 sidebar 1:1 in layout, proportions (`274px` width, `36px` URL pill,
//! `34px` quick actions, `32px` rounded tab & bookmark rows, `34px` utility footer, `34px`
//! Settings button), active icon pack (`icons.rs`), and font preset (`find_font_preset`).

use crate::icons::{ChromeIcon, IconPackStyle, ZENKO_ICON_MOTION_CSS, render_web_icon_svg};
use crate::internal_pages::safe_json_for_script;
use serde_json::{Value, json};
use zenko_browser_core::{
    BrowserThemeColors, ZBROWSER_APP_NAME, ZBROWSER_SHELL_BG_GRADIENTS, ZBROWSER_SIDEBAR_WIDTH_PX,
    find_font_preset,
};

fn sanitize_css_token(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'#' | b'-' | b'_' | b'.'))
    {
        return fallback.to_string();
    }
    trimmed.to_string()
}

/// Renders the full cross-platform `zenko://sidebar` chrome document inheriting active
/// `BrowserThemeColors`, `font_preset_id`, `icon_pack_id`, and `initial_state` JSON.
pub fn render_sidebar_shell_html(
    theme: &BrowserThemeColors,
    font_preset_id: &str,
    icon_pack_id: &str,
    initial_state: &Value,
) -> String {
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
    let pack = IconPackStyle::parse(icon_pack_id);
    let icon_anim = match pack.is_animated() {
        true => "true",
        false => "false",
    };

    let ico = |icon: ChromeIcon| -> String {
        render_web_icon_svg(icon_pack_id, icon, &format!("zi-svg zi-{}", icon.key()))
    };

    const SIDEBAR_ICON_ENTRIES: &[(&str, ChromeIcon)] = &[
        ("win_min", ChromeIcon::WinMin),
        ("win_max", ChromeIcon::WinMax),
        ("win_close", ChromeIcon::WinClose),
        ("home", ChromeIcon::Home),
        ("command", ChromeIcon::Command),
        ("reload", ChromeIcon::Reload),
        ("shield", ChromeIcon::Shield),
        ("sliders", ChromeIcon::Sliders),
        ("star", ChromeIcon::Bookmark),
        ("star_filled", ChromeIcon::BookmarkFilled),
        ("back", ChromeIcon::Back),
        ("plus", ChromeIcon::Plus),
        ("bookmarks", ChromeIcon::Bookmarks),
        ("forward", ChromeIcon::Forward),
        ("reader", ChromeIcon::Reader),
        ("camera", ChromeIcon::Camera),
        ("history", ChromeIcon::History),
        ("more", ChromeIcon::MoreHorizontal),
        ("takeover", ChromeIcon::Pause),
        ("takeover_play", ChromeIcon::Play),
        ("pin", ChromeIcon::Pin),
        ("settings", ChromeIcon::Settings),
        ("globe", ChromeIcon::Globe),
        ("folder", ChromeIcon::Folder),
        ("folder_open", ChromeIcon::FolderOpen),
        ("folder_plus", ChromeIcon::FolderPlus),
        ("bm_plus", ChromeIcon::BookmarkPlus),
        ("chevron_down", ChromeIcon::ChevronDown),
        ("chevron_right", ChromeIcon::ChevronRight),
        ("edit", ChromeIcon::Edit),
        ("move_folder", ChromeIcon::MoveFolder),
        ("close_sm", ChromeIcon::WinClose),
        ("plus_sm", ChromeIcon::Plus),
        ("volume", ChromeIcon::Volume),
        ("volume_mute", ChromeIcon::VolumeMute),
        ("ws_user", ChromeIcon::User),
        ("ws_briefcase", ChromeIcon::Briefcase),
        ("ws_terminal", ChromeIcon::Terminal),
        ("ws_compass", ChromeIcon::Compass),
        ("ws_layers", ChromeIcon::Layers),
        ("ws_appearance", ChromeIcon::Appearance),
        ("ws_engine", ChromeIcon::Engine),
    ];
    let icons_map: serde_json::Map<String, Value> = SIDEBAR_ICON_ENTRIES
        .iter()
        .map(|(k, icon)| ((*k).to_string(), Value::String(ico(*icon))))
        .collect();
    let icons_json = safe_json_for_script(&Value::Object(icons_map));
    let state_json = safe_json_for_script(initial_state);
    let shell_grads_json = safe_json_for_script(&json!(ZBROWSER_SHELL_BG_GRADIENTS));

    format!(
        r##"<!doctype html>
<html lang="en" data-icon-anim="{icon_anim}">
<head>
<meta charset="utf-8" />
<title>{ZBROWSER_APP_NAME} Sidebar</title>
<style id="zenkoCustomFonts"></style>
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
  --font-mono: {font_mono};
  --sb-w: {sb_w}px;
}}
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
html, body {{
  width: 100%;
  height: 100%;
  overflow: hidden;
  background: var(--bg);
  color: var(--text);
  font-family: var(--font-ui);
  font-size: 12.5px;
  -webkit-font-smoothing: antialiased;
  user-select: none;
}}
{ZENKO_ICON_MOTION_CSS}
.zi-svg {{ width: 16px; height: 16px; display: block; }}
.quick-btn .zi-svg {{ width: 17px; height: 17px; }}
.util-row .zi-svg {{ width: 16px; height: 16px; }}
.row-mini .zi-svg {{ width: 13px; height: 13px; }}
.tab-ico .zi-svg {{ width: 16px; height: 16px; }}
.shell {{
  position: relative;
  z-index: 1;
  display: flex;
  flex-direction: column;
  height: 100%;
  padding: 6px 8px 8px 8px;
  border-right: 1px solid var(--border);
  background: var(--bg);
}}
.shell-bg-layer {{
  position: fixed;
  inset: 0;
  z-index: 0;
  pointer-events: none;
  overflow: hidden;
}}
.shell-bg-img, .shell-bg-canvas, .shell-bg-scrim {{
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  display: none;
}}
.shell-bg-img {{
  background-size: cover;
  background-position: center;
}}
body[data-shell-bg="custom"] .shell {{
  background: transparent;
}}
body[data-shell-bg="custom"] .url-pill,
body[data-shell-bg="custom"] .tab-row.active {{
  background: color-mix(in srgb, var(--surface) 78%, transparent);
}}
.row {{
  display: flex;
  align-items: center;
  gap: 4px;
}}
.top-row {{
  justify-content: space-between;
  padding-bottom: 6px;
  cursor: grab;
}}
.top-group {{
  display: flex;
  align-items: center;
  gap: 3px;
}}
.icon-btn {{
  appearance: none;
  border: 1px solid transparent;
  background: transparent;
  color: var(--muted);
  min-width: 30px;
  height: 30px;
  border-radius: 9px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
}}
.icon-btn:hover {{
  background: var(--surface);
  border-color: var(--border);
  color: var(--text);
}}
.icon-btn.active {{
  background: var(--surface);
  border-color: var(--accent);
  color: var(--accent);
}}
.icon-btn.danger:hover {{
  color: var(--accent);
}}
.url-pill {{
  display: flex;
  align-items: center;
  height: 36px;
  border-radius: 11px;
  background: var(--surface);
  border: 1px solid var(--border);
  margin-bottom: 8px;
  overflow: hidden;
  transition: border-color 140ms ease;
}}
.url-pill:focus-within {{
  border-color: var(--accent);
}}
.url-side {{
  appearance: none;
  border: none;
  background: transparent;
  color: var(--muted);
  width: 34px;
  height: 100%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  flex-shrink: 0;
  transition: color 120ms ease, background-color 120ms ease;
}}
.url-side.shield {{
  color: var(--accent);
  border-right: 1px solid var(--border);
}}
.url-side.star {{
  border-left: 1px solid var(--border);
}}
.url-side.star.on {{ color: var(--accent); }}
.url-side:hover {{ background: rgba(255,255,255,0.03); color: var(--text); }}
#urlInput {{
  flex: 1;
  min-width: 0;
  height: 100%;
  border: none;
  outline: none;
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: 13px;
  padding: 0 9px;
  caret-color: var(--accent);
}}
#urlInput::placeholder {{ color: var(--muted); opacity: 0.72; }}
.quick-row {{
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 4px;
  padding-bottom: 8px;
  margin-bottom: 8px;
  border-bottom: 1px solid var(--border);
}}
.quick-btn {{
  appearance: none;
  border: 1px solid transparent;
  background: transparent;
  color: var(--muted);
  height: 34px;
  border-radius: 10px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
}}
.quick-btn:hover {{
  background: var(--surface);
  border-color: var(--border);
  color: var(--text);
}}
.quick-btn.active {{
  background: var(--surface);
  border-color: var(--accent);
  color: var(--accent);
}}
.sec-head {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 3px 4px 6px 6px;
}}
.sec-lbl {{
  font-size: 10.5px;
  font-weight: 700;
  letter-spacing: 0.9px;
  color: var(--muted);
  text-transform: uppercase;
}}
.scroll-area {{
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overflow-x: hidden;
  padding-right: 1px;
}}
.scroll-area::-webkit-scrollbar {{ width: 5px; }}
.scroll-area::-webkit-scrollbar-thumb {{
  background: var(--border);
  border-radius: 99px;
}}
.tab-row, .bm-row, .bm-folder {{
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 34px;
  padding: 2px 5px 2px 8px;
  margin: 2px 0;
  border-radius: 10px;
  border: 1px solid transparent;
  cursor: pointer;
  transition: background-color 140ms ease, border-color 140ms ease;
}}
.tab-row:hover, .bm-row:hover, .bm-folder:hover {{
  background: var(--surface);
  border-color: var(--border);
}}
.tab-row.active {{
  background: var(--surface);
  border-color: var(--accent);
}}
.tab-row.sleeping {{ opacity: 0.56; }}
.tab-ico {{
  width: 17px;
  height: 17px;
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--muted);
}}
.tab-row.active .tab-ico {{ color: var(--text); }}
.tab-title {{
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--muted);
  font-weight: 500;
}}
.tab-row.active .tab-title {{ color: var(--text); font-weight: 600; }}
.bm-row .tab-title {{ color: var(--text); }}
.bm-folder .tab-title {{ color: var(--text); font-weight: 600; }}
.row-mini {{
  appearance: none;
  border: none;
  background: transparent;
  color: var(--muted);
  width: 24px;
  height: 24px;
  border-radius: 7px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  opacity: 0.34;
  flex-shrink: 0;
  transition: opacity 120ms ease, background-color 120ms ease, color 120ms ease;
}}
.tab-row .row-mini.del {{ opacity: 0.85; }}
.tab-row:hover .row-mini, .bm-row:hover .row-mini, .bm-folder:hover .row-mini {{ opacity: 1; }}
.row-mini:hover {{ background: var(--bg); color: var(--text); }}
.row-mini.del:hover {{ color: var(--accent); }}
.bm-search {{
  width: 100%;
  height: 34px;
  padding: 0 11px;
  margin-bottom: 7px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--border);
  color: var(--text);
  font: inherit;
  outline: none;
  caret-color: var(--accent);
}}
.bm-search:focus {{ border-color: var(--muted); }}
.bm-children {{
  margin: 1px 0 5px 10px;
  padding-left: 6px;
  border-left: 1px solid var(--border);
}}
.bm-count {{
  font-size: 11px;
  color: var(--muted);
  padding: 0 3px;
}}
.bm-empty {{
  font-size: 11.5px;
  color: var(--muted);
  padding: 8px;
}}
.bm-folder-bar {{
  display: none;
  gap: 5px;
  padding: 4px;
  margin-bottom: 7px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--border);
}}
.bm-folder-bar.open {{ display: flex; }}
.bm-folder-in {{
  flex: 1;
  min-width: 0;
  height: 28px;
  padding: 0 8px;
  border-radius: 8px;
  border: 1px solid var(--border);
  background: var(--bg);
  color: var(--text);
  font: inherit;
  outline: none;
}}
.bm-folder-in:focus {{ border-color: var(--accent); }}
.bm-folder-ok {{
  border: none;
  border-radius: 8px;
  padding: 0 10px;
  background: var(--accent);
  color: var(--bg);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}}
.status-pills {{
  display: flex;
  gap: 5px;
  padding: 4px 0;
  flex-wrap: wrap;
}}
.status-pill {{
  border: 1px solid var(--border);
  background: var(--surface);
  color: var(--muted);
  border-radius: 9px;
  height: 26px;
  padding: 0 9px;
  font-size: 11px;
  cursor: pointer;
}}
.status-pill:hover {{ color: var(--text); border-color: var(--accent); }}
.ws-bar {{
  display: flex;
  align-items: center;
  gap: 3px;
  padding-bottom: 6px;
}}
.ws-pill {{
  flex: 1;
  min-width: 28px;
  height: 28px;
  padding: 0 6px;
  border-radius: 9px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--muted);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
}}
.ws-pill .zi-svg {{ width: 15px; height: 15px; }}
.ws-pill:hover {{ background: var(--surface); border-color: var(--border); color: var(--text); }}
.ws-pill.active {{ background: var(--surface); border-color: var(--accent); color: var(--accent); }}
.ws-add {{
  width: 28px;
  height: 28px;
  flex-shrink: 0;
  border-radius: 9px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--muted);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
}}
.ws-add .zi-svg {{ width: 13px; height: 13px; }}
.ws-add:hover {{ background: var(--surface); border-color: var(--border); color: var(--text); }}
.ess-grid {{
  display: grid;
  grid-template-columns: repeat(var(--ess-cols, 4), minmax(0, 1fr));
  gap: 5px;
  padding: 2px 0 8px 0;
  margin-bottom: 6px;
  border-bottom: 1px solid var(--border);
}}
.ess-tile {{
  height: 38px;
  border-radius: 10px;
  border: 1px solid var(--border);
  background: var(--surface);
  color: var(--muted);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  transition: border-color 140ms ease, color 140ms ease;
}}
.ess-tile:hover {{ border-color: var(--muted); color: var(--text); }}
.ess-tile.active {{ border-color: var(--accent); color: var(--text); }}
.util-row {{
  display: grid;
  grid-template-columns: repeat(6, minmax(0, 1fr));
  gap: 3px;
  padding-top: 8px;
  margin-top: 6px;
  border-top: 1px solid var(--border);
}}
.hidden {{ display: none !important; }}

/* Classic Top Bar horizontal layout (`shell_layout == "top_bar"`) */
body[data-layout="top_bar"] .shell {{
  flex-direction: row;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  padding: 5px 10px;
  border-right: none;
  border-bottom: 1px solid var(--border);
}}
body[data-layout="top_bar"] .top-row {{
  order: 2;
  padding-bottom: 0;
  gap: 4px;
}}
body[data-layout="top_bar"] #tabsPane {{
  order: 1;
  flex: 1 1 55% !important;
  flex-direction: row !important;
  align-items: center;
  min-width: 0;
}}
body[data-layout="top_bar"] #tabsPane .sec-head {{ display: none; }}
body[data-layout="top_bar"] #tabsList {{
  display: flex;
  flex-direction: row;
  align-items: center;
  gap: 4px;
  overflow-x: auto;
  overflow-y: hidden;
}}
body[data-layout="top_bar"] .tab-row {{
  min-width: 120px;
  max-width: 210px;
  min-height: 28px;
  margin: 0;
}}
body[data-layout="top_bar"] .quick-row {{
  order: 3;
  display: flex;
  padding-bottom: 0;
  margin-bottom: 0;
  border-bottom: none;
}}
body[data-layout="top_bar"] .url-pill {{
  order: 4;
  flex: 1 1 320px;
  margin-bottom: 0;
  height: 32px;
}}
body[data-layout="top_bar"] .util-row {{
  order: 5;
  display: flex;
  padding-top: 0;
  margin-top: 0;
  border-top: none;
}}
body[data-layout="top_bar"] .settings-btn {{
  order: 6;
  width: 34px;
  height: 32px;
  margin-top: 0;
  padding: 0;
}}
body[data-layout="top_bar"] .settings-btn > span:last-child {{ display: none; }}
.bm-toolbar {{ display: flex; gap: 4px; margin: 2px 0 6px 0; }}
.bm-tool-chip {{
  flex: 1; height: 24px; border-radius: 7px; border: 1px solid var(--border);
  background: var(--surface); color: var(--muted); font: 500 10.5px var(--font-ui);
  cursor: pointer; transition: color 120ms ease, border-color 120ms ease;
}}
.bm-tool-chip:hover, .bm-tool-chip.active {{ color: var(--text); border-color: var(--accent); }}
.bm-bulk-bar {{
  display: none; align-items: center; gap: 4px; padding: 5px 6px; margin-bottom: 6px;
  border-radius: 9px; border: 1px solid var(--accent); background: var(--surface);
  font-size: 11px;
}}
.bm-bulk-bar.open {{ display: flex; flex-wrap: wrap; }}
.bm-bulk-bar button {{
  height: 22px; padding: 0 7px; border-radius: 6px; border: 1px solid var(--border);
  background: var(--bg); color: var(--text); font: 500 10.5px var(--font-ui); cursor: pointer;
}}
.bm-bulk-bar button:hover {{ border-color: var(--accent); color: var(--accent); }}
.bm-sep {{
  display: flex; align-items: center; gap: 4px; height: 18px; padding: 0 4px;
}}
.bm-sep-line {{ flex: 1; height: 1px; background: var(--border); }}
.bm-row.selected {{ background: var(--surface); border-color: var(--accent); }}
.bm-row.hidden-bm {{ opacity: 0.5; }}
.bm-row.drag-over, .bm-folder.drag-over {{ box-shadow: inset 0 2px 0 var(--accent); }}
.bm-badge {{ color: var(--accent); font-size: 10.5px; font-weight: 700; padding: 0 3px; }}
</style>
</head>
<body>
<div class="shell-bg-layer" id="shellBgLayer" aria-hidden="true">
  <div class="shell-bg-img" id="shellBgImg"></div>
  <canvas class="shell-bg-canvas" id="shellBgCanvas"></canvas>
  <div class="shell-bg-scrim" id="shellBgScrim"></div>
</div>
<div class="shell" id="shell">
  <div class="row top-row" id="dragBar">
    <div class="top-group">
      <button class="icon-btn" id="btnMin" title="Minimize"></button>
      <button class="icon-btn" id="btnMax" title="Maximize / Restore"></button>
      <button class="icon-btn danger" id="btnCloseWin" title="Close Window"></button>
    </div>
    <div class="top-group">
      <button class="icon-btn" id="btnHome" title="Start Page"></button>
      <button class="icon-btn" id="btnPalette" title="Command Palette"></button>
      <button class="icon-btn" id="btnReload" title="Reload"></button>
    </div>
  </div>

  <div class="ws-bar" id="wsBar"></div>

  <div class="url-pill">
    <button class="url-side shield" id="btnShield" title="Zenko Shield"></button>
    <input id="urlInput" type="text" autocomplete="off" spellcheck="false" placeholder="Search or URL — Ctrl+L" aria-label="Address bar" />
    <button class="url-side star" id="btnSiteSettings" title="Site Settings"></button>
  </div>

  <div class="quick-row">
    <button class="quick-btn" id="btnBack" title="Back"></button>
    <button class="quick-btn" id="btnNewTab" title="New Tab"></button>
    <button class="quick-btn" id="btnBmToggle" title="Bookmarks"></button>
    <button class="quick-btn" id="btnForward" title="Forward"></button>
  </div>

  <div id="tabsPane" style="display:flex;flex-direction:column;flex:1;min-height:0">
    <div class="ess-grid hidden" id="essGrid"></div>
    <div class="sec-head"><span class="sec-lbl">Tabs</span></div>
    <div class="scroll-area" id="tabsList"></div>
  </div>

  <div id="bmPane" class="hidden" style="display:flex;flex-direction:column;flex:1;min-height:0">
    <div class="sec-head">
      <span class="sec-lbl">Bookmarks</span>
      <div class="top-group">
        <button class="icon-btn" id="btnBmAddPage" style="min-width:26px;height:26px" title="Bookmark current page"></button>
        <button class="icon-btn" id="btnBmNewFolder" style="min-width:26px;height:26px" title="New bookmark folder"></button>
        <button class="icon-btn" id="btnBmClose" style="min-width:26px;height:26px" title="Back to Tabs"></button>
      </div>
    </div>
    <input class="bm-search" id="bmSearch" type="text" autocomplete="off" placeholder="Filter bookmarks..." aria-label="Filter bookmarks" />
    <div class="bm-toolbar">
      <button class="bm-tool-chip" id="btnBmSort" type="button" title="Cycle sort order">Manual</button>
      <button class="bm-tool-chip" id="btnBmSep" type="button" title="Insert separator">—</button>
      <button class="bm-tool-chip" id="btnBmHidden" type="button" title="Show/hide archived bookmarks">Hidden</button>
      <button class="bm-tool-chip" id="btnBmCheck" type="button" title="Check broken links & deduplicate">Check</button>
    </div>
    <div class="bm-bulk-bar" id="bmBulkBar">
      <span id="bmBulkCount" style="color:var(--muted);margin-right:auto">0 selected</span>
      <button type="button" data-bulk="open">Open</button>
      <button type="button" data-bulk="pin">Pin</button>
      <button type="button" data-bulk="hide">Hide</button>
      <button type="button" data-bulk="delete">Del</button>
      <button type="button" data-bulk="clear">×</button>
    </div>
    <div class="bm-folder-bar" id="bmFolderBar">
      <input class="bm-folder-in" id="bmFolderInput" type="text" placeholder="Folder name..." />
      <button class="bm-folder-ok" id="bmFolderOk" type="button">Add</button>
    </div>
    <div class="scroll-area" id="bmTree"></div>
  </div>

  <div class="status-pills hidden" id="statusPills"></div>

  <div class="util-row">
    <button class="quick-btn" id="btnReader" title="Reader Mode"></button>
    <button class="quick-btn" id="btnShot" title="Screenshot"></button>
    <button class="quick-btn" id="btnHistory" title="History Graph"></button>
    <button class="quick-btn" id="btnTakeover" title="Take Over"></button>
    <button class="quick-btn" id="btnPin" title="Pin Sidebar"></button>
    <button class="quick-btn" id="btnSettings" title="Settings"></button>
  </div>
</div>
<script>
const ICONS = {icons_json};
let STATE = {state_json};
let BM_QUERY = '';
let BM_EXPANDED = new Set(['', '__pinned__']);
let BM_RENAMING = null;
let BM_SORT = 'manual';
let BM_SHOW_HIDDEN = false;
let BM_SELECTED = new Set();
let BM_DRAG_ID = null;
const BM_SORT_ORDER = ['manual', 'title_asc', 'most_visited', 'newest'];
const BM_SORT_LABEL = {{ manual: 'Manual', title_asc: 'A–Z', most_visited: 'Visits', newest: 'Newest' }};

function post(op, extra) {{
  const msg = Object.assign({{ op }}, extra || {{}});
  if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.zenkoSidebar) {{
    window.webkit.messageHandlers.zenkoSidebar.postMessage(msg);
  }} else if (window.ipc && window.ipc.postMessage) {{
    window.ipc.postMessage(JSON.stringify({{ channel: 'zenkoSidebar', payload: msg }}));
  }}
}}

function esc(s) {{
  return String(s ?? '').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');
}}

function mountStaticIcons() {{
  const map = {{
    btnMin: 'win_min', btnMax: 'win_max', btnCloseWin: 'win_close',
    btnHome: 'home', btnPalette: 'command', btnReload: 'reload',
    btnShield: 'shield', btnSiteSettings: 'sliders', btnBack: 'back', btnNewTab: 'plus',
    btnBmToggle: 'bookmarks', btnForward: 'forward',
    btnBmAddPage: 'bm_plus', btnBmNewFolder: 'folder_plus', btnBmClose: 'close_sm',
    btnReader: 'reader', btnShot: 'camera', btnHistory: 'history',
    btnTakeover: 'takeover', btnPin: 'pin', btnSettings: 'settings'
  }};
  for (const [id, k] of Object.entries(map)) {{
    const el = document.getElementById(id);
    if (el && ICONS[k]) el.innerHTML = ICONS[k];
  }}
}}

function renderState() {{
  document.body.dataset.layout = STATE.shell_layout === 'top_bar' ? 'top_bar' : 'left_sidebar';
  const urlEl = document.getElementById('urlInput');
  if (document.activeElement !== urlEl) {{
    const u = String(STATE.active_url || '');
    urlEl.value = (u === 'zenko://home' || u === 'about:blank') ? '' : u;
  }}
  const wsBar = document.getElementById('wsBar');
  const wss = STATE.workspaces || [];
  const WS_FALLBACK = [ICONS.ws_layers, ICONS.globe, ICONS.folder, ICONS.ws_compass, ICONS.ws_engine];
  const WS_MAP = {{
    ws_personal: ICONS.ws_user, personal: ICONS.ws_user, home: ICONS.ws_user, me: ICONS.ws_user,
    ws_work: ICONS.ws_briefcase, work: ICONS.ws_briefcase, office: ICONS.ws_briefcase, business: ICONS.ws_briefcase,
    ws_dev: ICONS.ws_terminal, dev: ICONS.ws_terminal, code: ICONS.ws_terminal, coding: ICONS.ws_terminal, terminal: ICONS.ws_terminal,
    ws_research: ICONS.ws_compass, research: ICONS.ws_compass, study: ICONS.ws_compass, reading: ICONS.ws_compass,
    banking: ICONS.shield, finance: ICONS.shield, security: ICONS.shield, private: ICONS.shield,
    design: ICONS.ws_appearance, art: ICONS.ws_appearance, media: ICONS.ws_appearance,
  }};
  const wsIconSvg = (w, i) => WS_MAP[String(w.id || '').toLowerCase()]
    || WS_MAP[String(w.name || '').toLowerCase()]
    || WS_MAP[String(w.default_container || '').toLowerCase()]
    || WS_FALLBACK[i % WS_FALLBACK.length];
  if (wsBar) {{
    wsBar.innerHTML = wss.map((w, i) => `<button class="ws-pill${{w.id === STATE.active_workspace_id ? ' active' : ''}}" data-ws-id="${{esc(w.id)}}" title="${{esc(w.name)}}" aria-label="${{esc(w.name)}}">${{wsIconSvg(w, i)}}</button>`).join('') +
      `<button class="ws-add" id="btnWsAdd" title="New Workspace" aria-label="New Workspace">${{ICONS.plus_sm}}</button>`;
  }}

  const essGrid = document.getElementById('essGrid');
  const ess = STATE.essentials || [];
  if (essGrid) {{
    essGrid.classList.toggle('hidden', ess.length === 0);
    const cols = STATE.pinned_columns || Math.min(4, Math.max(1, ess.length));
    essGrid.style.setProperty('--ess-cols', String(cols));
    essGrid.innerHTML = ess.map((e) => {{
      const u = typeof e === 'string' ? e : (e.url || '');
      const t = typeof e === 'string' ? e : (e.title || u);
      return `<button class="ess-tile${{u === STATE.active_url ? ' active' : ''}}" data-ess-url="${{esc(u)}}" title="${{esc(t)}}">${{ICONS.globe}}</button>`;
    }}).join('');
  }}

  const bmOpen = !!STATE.bookmarks_open;
  document.getElementById('tabsPane').classList.toggle('hidden', bmOpen);
  document.getElementById('bmPane').classList.toggle('hidden', !bmOpen);
  document.getElementById('btnBmToggle').classList.toggle('active', bmOpen);
  document.getElementById('btnPin').classList.toggle('active', !!STATE.sidebar_pinned);
  document.getElementById('btnTakeover').classList.toggle('active', !!STATE.human_takeover);

  // Render Tabs
  const tabsList = document.getElementById('tabsList');
  const tabs = STATE.tabs || [];
  tabsList.innerHTML = tabs.map((t) => {{
    const iconSvg = (t.url || '').startsWith('zenko://settings')
      ? ICONS.settings
      : (t.url || '').startsWith('zenko://history')
        ? ICONS.history
        : (t.url || '').startsWith('zenko://home')
          ? ICONS.home
          : ICONS.globe;
    const cls = 'tab-row' + (t.active ? ' active' : '') + (t.suspended ? ' sleeping' : '');
    const tabTitle = t.title || t.url || 'New Tab';
    return `<div class="${{cls}}" data-tab-id="${{esc(t.id)}}" title="${{esc(tabTitle)}}">
      <span class="tab-ico">${{iconSvg}}</span>
      <span class="tab-title">${{esc(tabTitle)}}</span>
      ${{t.muted ? `<button class="row-mini" data-mute-id="${{esc(t.id)}}" title="Unmute">${{ICONS.volume_mute}}</button>` : ''}}
      <button class="row-mini" data-more-id="${{esc(t.id)}}" title="Tab menu">${{ICONS.more}}</button>
      <button class="row-mini del" data-close-id="${{esc(t.id)}}" title="Close tab">${{ICONS.close_sm}}</button>
    </div>`;
  }}).join('');

  // Render Bookmarks tree
  if (bmOpen) renderBookmarks();

  // Active status pills (Zoom / Downloads)
  const pills = document.getElementById('statusPills');
  const parts = [];
  if (STATE.zoom_pct && STATE.zoom_pct !== 100) {{
    parts.push(`<button class="status-pill" data-act="zoom_reset">${{STATE.zoom_pct}}%</button>`);
  }}
  if (STATE.downloads_count > 0) {{
    parts.push(`<button class="status-pill" data-act="open_downloads">${{STATE.downloads_count}} Downloads</button>`);
  }}
  pills.innerHTML = parts.join('');
  pills.classList.toggle('hidden', parts.length === 0);
}}

function sortBmList(arr) {{
  const copy = arr.slice();
  if (BM_SORT === 'title_asc') {{
    copy.sort((a, b) => (a.kind === 'separator') - (b.kind === 'separator') || String(a.title || a.url).localeCompare(String(b.title || b.url)));
  }} else if (BM_SORT === 'most_visited') {{
    copy.sort((a, b) => (a.kind === 'separator') - (b.kind === 'separator') || (b.visit_count || 0) - (a.visit_count || 0));
  }} else if (BM_SORT === 'newest') {{
    copy.sort((a, b) => (a.kind === 'separator') - (b.kind === 'separator') || String(b.created_at || '').localeCompare(String(a.created_at || '')));
  }} else {{
    copy.sort((a, b) => (a.position || 0) - (b.position || 0));
  }}
  return copy;
}}

function syncBulkBar() {{
  const bar = document.getElementById('bmBulkBar');
  const cnt = document.getElementById('bmBulkCount');
  if (!bar || !cnt) return;
  bar.classList.toggle('open', BM_SELECTED.size > 0);
  cnt.textContent = `${{BM_SELECTED.size}} selected`;
}}

function renderBookmarks() {{
  const tree = document.getElementById('bmTree');
  const sortBtn = document.getElementById('btnBmSort');
  const hidBtn = document.getElementById('btnBmHidden');
  if (sortBtn) sortBtn.textContent = BM_SORT_LABEL[BM_SORT] || 'Manual';
  if (hidBtn) hidBtn.classList.toggle('active', BM_SHOW_HIDDEN);
  const cats = STATE.bookmark_categories || [];
  const items = sortBmList(STATE.bookmarks || []);
  const q = BM_QUERY.trim().toLowerCase();
  const match = (bm) => {{
    if (bm.hidden && !BM_SHOW_HIDDEN && !q) return false;
    if (bm.kind === 'separator') return !q && BM_SORT === 'manual';
    return !q
      || (bm.title || '').toLowerCase().includes(q)
      || (bm.url || '').toLowerCase().includes(q)
      || (bm.folder || '').toLowerCase().includes(q);
  }};

  const pinned = items.filter((bm) => bm.pinned && bm.kind !== 'separator' && match(bm));
  const grouped = new Map();
  for (const c of cats) grouped.set(c, []);
  const other = [];
  for (const bm of items) {{
    if (!match(bm)) continue;
    const f = (bm.folder || '').trim();
    if (f) {{
      if (!grouped.has(f)) grouped.set(f, []);
      grouped.get(f).push(bm);
    }} else {{
      other.push(bm);
    }}
  }}

  let html = '';
  if (pinned.length > 0) {{
    const pOpen = !!q || BM_EXPANDED.has('__pinned__');
    html += `<div class="bm-folder" data-bm-cat="__pinned__">
      <span class="tab-ico" style="width:12px">${{pOpen ? ICONS.chevron_down : ICONS.chevron_right}}</span>
      <span class="tab-ico" style="color:var(--accent)">${{ICONS.star_filled}}</span>
      <span class="tab-title">Pinned</span>
      <span class="bm-count">${{pinned.length}}</span>
    </div>`;
    if (pOpen) {{
      html += '<div class="bm-children">' + pinned.map(renderBmItem).join('') + '</div>';
    }}
  }}
  for (const [cat, list] of grouped.entries()) {{
    if (q && list.length === 0) continue;
    const open = !!q || BM_EXPANDED.has(cat);
    html += `<div class="bm-folder" data-bm-cat="${{esc(cat)}}" data-drop-folder="${{esc(cat)}}">
      <span class="tab-ico" style="width:12px">${{open ? ICONS.chevron_down : ICONS.chevron_right}}</span>
      <span class="tab-ico" style="color:${{open ? 'var(--accent)' : 'var(--muted)'}}">${{open ? ICONS.folder_open : ICONS.folder}}</span>
      <span class="tab-title">${{esc(cat)}}</span>
      <span class="bm-count">${{list.length}}</span>
      <button class="row-mini" data-bm-add="${{esc(cat)}}" title="Add current page">${{ICONS.plus_sm}}</button>
      <button class="row-mini" data-bm-ren="${{esc(cat)}}" title="Rename folder">${{ICONS.edit}}</button>
      <button class="row-mini del" data-bm-delcat="${{esc(cat)}}" title="Delete folder">${{ICONS.close_sm}}</button>
    </div>`;
    if (open) {{
      html += '<div class="bm-children">' + (list.length
        ? list.map(renderBmItem).join('')
        : '<div class="bm-empty">Empty folder</div>') + '</div>';
    }}
  }}

  const otherOpen = !!q || BM_EXPANDED.has('');
  if (!q || other.length > 0) {{
    html += `<div class="bm-folder" data-bm-cat="" data-drop-folder="">
      <span class="tab-ico" style="width:12px">${{otherOpen ? ICONS.chevron_down : ICONS.chevron_right}}</span>
      <span class="tab-ico" style="color:${{otherOpen ? 'var(--accent)' : 'var(--muted)'}}">${{ICONS.bookmarks}}</span>
      <span class="tab-title">Other Bookmarks</span>
      <span class="bm-count">${{other.length}}</span>
      <button class="row-mini" data-bm-add="" title="Add current page">${{ICONS.plus_sm}}</button>
    </div>`;
    if (otherOpen) {{
      html += '<div class="bm-children">' + (other.length
        ? other.map(renderBmItem).join('')
        : '<div class="bm-empty">No bookmarks yet</div>') + '</div>';
    }}
  }}
  tree.innerHTML = html;
  syncBulkBar();
}}

function renderBmItem(bm) {{
  if (bm.kind === 'separator') {{
    return `<div class="bm-sep" draggable="true" data-bm-id="${{esc(bm.id)}}" data-bm-folder="${{esc(bm.folder || '')}}">
      <span class="bm-sep-line"></span>
      <button class="row-mini del" data-bm-del="${{esc(bm.id)}}" title="Remove separator">${{ICONS.close_sm}}</button>
    </div>`;
  }}
  const sel = BM_SELECTED.has(bm.id) ? ' selected' : '';
  const hid = bm.hidden ? ' hidden-bm' : '';
  const badge = bm.health_status === 'broken'
    ? `<span class="bm-badge" title="${{esc(bm.health_detail || 'Broken link')}}">!</span>`
    : bm.health_status === 'redirect'
      ? `<span class="bm-badge" title="${{esc(bm.health_detail || 'Redirected URL')}}">→</span>`
      : '';
  return `<div class="bm-row${{sel}}${{hid}}" draggable="true" data-bm-id="${{esc(bm.id)}}" data-bm-folder="${{esc(bm.folder || '')}}" data-bm-url="${{esc(bm.url)}}" title="${{esc(bm.title || bm.url)}}">
    <span class="tab-ico">${{ICONS.globe}}</span>
    <span class="tab-title">${{esc(bm.title || bm.url)}}</span>
    ${{badge}}
    <button class="row-mini" data-bm-pin="${{esc(bm.id)}}" style="${{bm.pinned ? 'color:var(--accent);opacity:1' : ''}}" title="${{bm.pinned ? 'Unpin favorite' : 'Pin favorite'}}">${{bm.pinned ? ICONS.star_filled : ICONS.star}}</button>
    <button class="row-mini" data-bm-move="${{esc(bm.id)}}" title="Move folder">${{ICONS.move_folder}}</button>
    <button class="row-mini del" data-bm-del="${{esc(bm.id)}}" title="Remove bookmark">${{ICONS.close_sm}}</button>
  </div>`;
}}

const SHELL_GRADIENTS = {shell_grads_json};
let shellBgRaf = 0;
let shellBgCfg = (STATE && STATE.shell_bg) || {{ mode: 'theme' }};

function applyShellBg(cfg) {{
  shellBgCfg = Object.assign({{ mode: 'theme', color: '', gradient_id: 'obsidian_glow', image_url: '', animated_id: 'aurora_drift', dim: 45 }}, cfg || {{}});
  if (shellBgRaf) {{ cancelAnimationFrame(shellBgRaf); shellBgRaf = 0; }}
  const layer = document.getElementById('shellBgLayer');
  const imgEl = document.getElementById('shellBgImg');
  const cv = document.getElementById('shellBgCanvas');
  const scrim = document.getElementById('shellBgScrim');
  if (!layer || !imgEl || !cv || !scrim) return;
  imgEl.style.display = 'none';
  cv.style.display = 'none';
  scrim.style.display = 'none';
  layer.style.background = '';

  const m = shellBgCfg.mode || 'theme';
  if (m === 'theme') {{
    delete document.body.dataset.shellBg;
    return;
  }}
  document.body.dataset.shellBg = 'custom';
  const dim = Math.max(0, Math.min(90, Number(shellBgCfg.dim ?? 45))) / 100;
  const isLight = (document.documentElement.style.colorScheme || '{scheme}') === 'light';

  if (m === 'color' && /^#[0-9a-fA-F]{{6}}$/.test(shellBgCfg.color || '')) {{
    layer.style.background = shellBgCfg.color;
    return;
  }}
  if (m === 'gradient') {{
    const g = SHELL_GRADIENTS.find((x) => x.id === shellBgCfg.gradient_id) || SHELL_GRADIENTS[0];
    if (g) {{
      const s = isLight ? g.start_light : g.start_dark;
      const e = isLight ? g.end_light : g.end_dark;
      layer.style.background = `linear-gradient(${{g.angle_deg}}deg, ${{s}}, ${{e}})`;
    }}
    return;
  }}
  if (m === 'image' && shellBgCfg.image_url) {{
    const u = String(shellBgCfg.image_url).trim();
    if (u.startsWith('zenko://asset/') || u.startsWith('https://') || u.startsWith('http://') || u.startsWith('data:image/')) {{
      imgEl.style.display = 'block';
      imgEl.style.backgroundImage = 'url("' + u.replace(/["\\\r\n]/g, '') + '")';
      scrim.style.display = 'block';
      scrim.style.background = 'var(--bg)';
      scrim.style.opacity = String(dim);
    }}
    return;
  }}
  if (m === 'animated') {{
    cv.style.display = 'block';
    const ctx = cv.getContext('2d');
    if (!ctx) return;
    const preset = shellBgCfg.animated_id || 'aurora_drift';
    const intensity = Math.max(0.15, 1 - dim * 0.85);
    const draw = (ts) => {{
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const w = Math.max(1, cv.clientWidth);
      const h = Math.max(1, cv.clientHeight);
      if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) {{
        cv.width = Math.round(w * dpr);
        cv.height = Math.round(h * dpr);
      }}
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      const cs = getComputedStyle(document.documentElement);
      const bgC = cs.getPropertyValue('--bg').trim() || '#0a0a0b';
      const accC = cs.getPropertyValue('--accent').trim() || '#ea5829';
      const txtC = cs.getPropertyValue('--text').trim() || '#f5f5f6';
      ctx.fillStyle = bgC;
      ctx.fillRect(0, 0, w, h);
      const t = ts * 0.001;
      ctx.save();
      const customLayers = Array.isArray(STATE.shell_custom_layers) && preset.startsWith('cbg_')
        ? STATE.shell_custom_layers
        : null;
      if (customLayers && customLayers.length) {{
        const pickCol = (c) => c === 'text' ? txtC : (c === 'accent' ? accC : (String(c || '').startsWith('#') ? c : accC));
        for (let li = 0; li < customLayers.length; li++) {{
          const L = customLayers[li] || {{}};
          const col = pickCol(L.color);
          const a = Math.max(0.02, Math.min(0.85, (Number(L.alpha) || 0.16) * intensity));
          const lt = t * (Number(L.speed) || 0.6) + li * 1.1;
          const cnt = Math.max(1, Math.min(48, Number(L.count) || 6));
          const sc = Math.max(0.2, Math.min(3, Number(L.scale) || 1));
          ctx.fillStyle = col; ctx.strokeStyle = col; ctx.globalAlpha = a;
          if (L.kind === 'wave') {{
            ctx.lineWidth = 1.4 * sc;
            for (let k = 0; k < Math.min(cnt, 12); k++) {{
              const y0 = h * (0.12 + 0.76 * (k / Math.max(1, Math.min(cnt, 12))));
              ctx.beginPath();
              for (let s = 0; s <= 18; s++) {{
                const u = s / 18;
                const y = y0 + Math.sin(u * 5 + lt + k * 0.9) * 14 * sc;
                if (s === 0) ctx.moveTo(u * w, y); else ctx.lineTo(u * w, y);
              }}
              ctx.stroke();
            }}
          }} else if (L.kind === 'particles') {{
            for (let i = 0; i < cnt; i++) {{
              const px = (((i * 0.6180339 + li * 0.13) % 1) * w);
              const py = (((i * 0.381966) * h + lt * (14 + (i % 5) * 4)) % h);
              ctx.globalAlpha = a * (0.4 + 0.6 * Math.abs(Math.sin(lt * 2 + i)));
              ctx.beginPath(); ctx.arc(px, py, 1.5 * sc, 0, Math.PI * 2); ctx.fill();
            }}
          }} else if (L.kind === 'beam') {{
            const pos = ((lt * 0.2) % 1) * (w + h + 140) - 70;
            const wb = 64 * sc;
            ctx.beginPath();
            ctx.moveTo(pos - wb, 0); ctx.lineTo(pos + wb, 0);
            ctx.lineTo(pos + wb - h * 0.4, h); ctx.lineTo(pos - wb - h * 0.4, h);
            ctx.closePath(); ctx.fill();
          }} else if (L.kind === 'grid') {{
            const cell = Math.max(14, Math.min(64, 28 * sc));
            ctx.lineWidth = 1;
            for (let x = 0; x <= w; x += cell) {{ ctx.beginPath(); ctx.moveTo(x, 0); ctx.lineTo(x, h); ctx.stroke(); }}
            for (let y = (lt * 10) % cell; y <= h; y += cell) {{ ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(w, y); ctx.stroke(); }}
          }} else {{
            for (let i = 0; i < Math.min(cnt, 8); i++) {{
              const cx = w * (0.2 + 0.6 * (0.5 + 0.5 * Math.sin(lt * 0.5 + i * 1.3)));
              const cy = h * (0.18 + 0.64 * (0.5 + 0.5 * Math.cos(lt * 0.4 + i * 1.7)));
              ctx.beginPath(); ctx.arc(cx, cy, Math.max(18, Math.max(w, h * 0.4) * 0.34 * sc), 0, Math.PI * 2); ctx.fill();
            }}
          }}
        }}
      }} else if (preset === 'starfield') {{
        for (let i = 0; i < 36; i++) {{
          const s = i * 1.6180339;
          const x = ((s * 197.3) % 1) * w;
          const y = h - (((s * 311.7) + t * (8 + (i % 5) * 4)) % (h + 12));
          ctx.globalAlpha = (0.2 + 0.5 * (0.5 + 0.5 * Math.sin(t * 1.8 + s * 5))) * 0.45 * intensity;
          ctx.fillStyle = i % 5 === 0 ? accC : txtC;
          ctx.beginPath();
          ctx.arc(x, y, i % 7 === 0 ? 1.6 : 1.0, 0, Math.PI * 2);
          ctx.fill();
        }}
      }} else if (preset === 'wave_mesh') {{
        ctx.lineWidth = 1.3;
        for (let b = 0; b < 6; b++) {{
          ctx.strokeStyle = (b === 2 || b === 4) ? accC : txtC;
          ctx.globalAlpha = ((b === 2 || b === 4) ? 0.24 : 0.1) * intensity;
          ctx.beginPath();
          const yb = h * (0.16 + b * 0.13);
          for (let i = 0; i <= 20; i++) {{
            const u = i / 20;
            const y = yb + Math.sin(u * 5 + t * (0.7 + b * 0.1) + b) * 14;
            if (i === 0) ctx.moveTo(u * w, y); else ctx.lineTo(u * w, y);
          }}
          ctx.stroke();
        }}
      }} else if (preset === 'cyber_grid') {{
        ctx.strokeStyle = txtC;
        ctx.globalAlpha = 0.065 * intensity;
        ctx.lineWidth = 1;
        for (let x = 0; x <= w; x += 28) {{ ctx.beginPath(); ctx.moveTo(x, 0); ctx.lineTo(x, h); ctx.stroke(); }}
        for (let y = (t * 8) % 28; y <= h; y += 28) {{ ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(w, y); ctx.stroke(); }}
        const sy = ((t * 0.18) % 1) * h;
        ctx.strokeStyle = accC;
        ctx.globalAlpha = 0.35 * intensity;
        ctx.lineWidth = 2;
        ctx.beginPath(); ctx.moveTo(0, sy); ctx.lineTo(w, sy); ctx.stroke();
      }} else if (preset === 'prism_sweep') {{
        const pos = ((t * 0.14) % 1) * (w + h + 160) - 80;
        ctx.fillStyle = accC;
        ctx.globalAlpha = 0.1 * intensity;
        ctx.beginPath();
        ctx.moveTo(pos - 70, 0); ctx.lineTo(pos + 70, 0);
        ctx.lineTo(pos + 70 - h * 0.45, h); ctx.lineTo(pos - 70 - h * 0.45, h);
        ctx.closePath(); ctx.fill();
      }} else {{
        for (let i = 0; i < 4; i++) {{
          const cx = w * (0.2 + 0.6 * (0.5 + 0.5 * Math.sin(t * (0.3 + i * 0.08) + i * 1.4)));
          const cy = h * (0.18 + i * 0.22 + 0.08 * Math.cos(t * 0.35 + i));
          const r = Math.max(w, h * 0.45) * (0.52 - i * 0.06);
          ctx.fillStyle = i % 2 === 0 ? accC : txtC;
          ctx.globalAlpha = (i % 2 === 0 ? 0.09 : 0.045) * intensity;
          ctx.beginPath(); ctx.arc(cx, cy, r, 0, Math.PI * 2); ctx.fill();
        }}
      }}
      ctx.restore();
      shellBgRaf = requestAnimationFrame(draw);
    }};
    shellBgRaf = requestAnimationFrame(draw);
  }}
}}

window.__zenkoSidebarSync = (next) => {{
  STATE = Object.assign({{}}, STATE, next || {{}});
  if (Array.isArray(STATE.bookmark_categories) && BM_EXPANDED.size === 1) {{
    for (const c of STATE.bookmark_categories.slice(0, 4)) BM_EXPANDED.add(c);
  }}
  if (STATE.shell_bg) applyShellBg(STATE.shell_bg);
  renderState();
}};

window.__zenkoApplyAppearance = (ap) => {{
  if (!ap) return;
  const r = document.documentElement.style;
  if (ap.scheme) r.colorScheme = ap.scheme;
  for (const k of ['bg','surface','border','text','muted','accent']) {{
    if (ap[k]) r.setProperty('--' + k, ap[k]);
  }}
  if (ap.font_ui) r.setProperty('--font-ui', ap.font_ui);
  if (ap.font_mono) r.setProperty('--font-mono', ap.font_mono);
  if (typeof ap.custom_fonts_css === 'string') {{
    const fs = document.getElementById('zenkoCustomFonts');
    if (fs) fs.textContent = ap.custom_fonts_css;
  }}
  if (typeof ap.icon_anim === 'boolean') {{
    document.documentElement.dataset.iconAnim = ap.icon_anim ? 'true' : 'false';
  }}
}};

document.getElementById('dragBar').addEventListener('mousedown', (e) => {{
  if (!e.target.closest('button')) post('drag_window');
}});

const clicks = {{
  btnMin: 'win_minimize', btnMax: 'win_maximize', btnCloseWin: 'win_close',
  btnHome: 'open_home', btnPalette: 'open_palette', btnReload: 'reload',
  btnShield: 'open_settings_privacy', btnSiteSettings: 'site_settings_popover',
  btnBack: 'back', btnNewTab: 'new_tab', btnBmToggle: 'toggle_bookmarks_panel',
  btnForward: 'forward', btnBmAddPage: 'bm_add_current', btnBmClose: 'toggle_bookmarks_panel',
  btnReader: 'reader_toggle', btnShot: 'screenshot', btnHistory: 'open_history',
  btnTakeover: 'takeover_toggle', btnPin: 'toggle_sidebar_pin', btnSettings: 'open_settings'
}};
for (const [id, op] of Object.entries(clicks)) {{
  const el = document.getElementById(id);
  if (el) el.addEventListener('click', () => post(op));
}}

document.getElementById('urlInput').addEventListener('keydown', (e) => {{
  if (e.key === 'Enter') {{
    e.preventDefault();
    const raw = e.target.value.trim();
    if (raw) post('navigate_input', {{ input: raw }});
    e.target.blur();
  }} else if (e.key === 'Escape') {{
    e.target.blur();
    renderState();
  }}
}});

document.getElementById('bmSearch').addEventListener('input', (e) => {{
  BM_QUERY = e.target.value || '';
  renderBookmarks();
}});
document.getElementById('bmSearch').addEventListener('keydown', (e) => {{
  if (e.key === 'Enter') {{
    const first = document.querySelector('#bmTree [data-bm-url]');
    if (first) post('bm_open_url', {{ url: first.dataset.bmUrl }});
  }}
}});
document.getElementById('btnBmSort').addEventListener('click', () => {{
  const idx = BM_SORT_ORDER.indexOf(BM_SORT);
  BM_SORT = BM_SORT_ORDER[(idx + 1) % BM_SORT_ORDER.length];
  renderBookmarks();
}});
document.getElementById('btnBmSep').addEventListener('click', () => post('bm_add_separator', {{ folder: '' }}));
document.getElementById('btnBmHidden').addEventListener('click', () => {{
  BM_SHOW_HIDDEN = !BM_SHOW_HIDDEN;
  renderBookmarks();
}});
document.getElementById('btnBmCheck').addEventListener('click', () => post('bm_check_links'));
document.getElementById('bmBulkBar').addEventListener('click', (e) => {{
  const btn = e.target.closest('[data-bulk]');
  if (!btn) return;
  const act = btn.dataset.bulk;
  const ids = Array.from(BM_SELECTED);
  if (act === 'clear') {{ BM_SELECTED.clear(); renderBookmarks(); return; }}
  if (act === 'open') {{
    const byId = new Map((STATE.bookmarks || []).map((b) => [b.id, b.url]));
    for (const id of ids) {{ const u = byId.get(id); if (u) post('new_tab', {{ url: u }}); }}
    BM_SELECTED.clear(); renderBookmarks(); return;
  }}
  post('bm_bulk_action', {{ ids, op_kind: act }});
  BM_SELECTED.clear();
  renderBookmarks();
}});

document.getElementById('btnBmNewFolder').addEventListener('click', () => {{
  BM_RENAMING = null;
  const bar = document.getElementById('bmFolderBar');
  const inp = document.getElementById('bmFolderInput');
  document.getElementById('bmFolderOk').textContent = 'Add';
  inp.value = '';
  bar.classList.toggle('open');
  if (bar.classList.contains('open')) inp.focus();
}});

function commitFolderBar() {{
  const name = document.getElementById('bmFolderInput').value.trim();
  document.getElementById('bmFolderBar').classList.remove('open');
  if (!name) return;
  if (BM_RENAMING) {{
    post('bm_rename_folder', {{ old_name: BM_RENAMING, new_name: name }});
    BM_RENAMING = null;
  }} else {{
    BM_EXPANDED.add(name);
    post('bm_create_folder', {{ name }});
  }}
}}
document.getElementById('bmFolderOk').addEventListener('click', commitFolderBar);
document.getElementById('bmFolderInput').addEventListener('keydown', (e) => {{
  if (e.key === 'Enter') commitFolderBar();
  if (e.key === 'Escape') document.getElementById('bmFolderBar').classList.remove('open');
}});

document.getElementById('wsBar').addEventListener('click', (e) => {{
  const ws = e.target.closest('[data-ws-id]');
  if (ws) {{ post('workspace_select', {{ id: ws.dataset.wsId }}); return; }}
  if (e.target.closest('#btnWsAdd')) {{ post('workspace_create'); }}
}});

document.getElementById('essGrid').addEventListener('click', (e) => {{
  const tile = e.target.closest('[data-ess-url]');
  if (tile) post('essential_activate', {{ url: tile.dataset.essUrl }});
}});

document.getElementById('tabsList').addEventListener('click', (e) => {{
  const close = e.target.closest('[data-close-id]');
  if (close) {{ e.stopPropagation(); post('close_tab', {{ id: close.dataset.closeId }}); return; }}
  const more = e.target.closest('[data-more-id]');
  if (more) {{ e.stopPropagation(); post('tab_menu', {{ id: more.dataset.moreId }}); return; }}
  const mute = e.target.closest('[data-mute-id]');
  if (mute) {{ e.stopPropagation(); post('toggle_mute', {{ id: mute.dataset.muteId }}); return; }}
  const row = e.target.closest('[data-tab-id]');
  if (row) post('switch_tab', {{ id: row.dataset.tabId }});
}});

document.getElementById('bmTree').addEventListener('click', (e) => {{
  const add = e.target.closest('[data-bm-add]');
  if (add) {{ e.stopPropagation(); post('bm_add_current', {{ folder: add.dataset.bmAdd }}); return; }}
  const ren = e.target.closest('[data-bm-ren]');
  if (ren) {{
    e.stopPropagation();
    BM_RENAMING = ren.dataset.bmRen;
    const bar = document.getElementById('bmFolderBar');
    const inp = document.getElementById('bmFolderInput');
    document.getElementById('bmFolderOk').textContent = 'Save';
    inp.value = BM_RENAMING;
    bar.classList.add('open');
    inp.focus();
    return;
  }}
  const delCat = e.target.closest('[data-bm-delcat]');
  if (delCat) {{ e.stopPropagation(); post('bm_delete_folder', {{ name: delCat.dataset.bmDelcat }}); return; }}
  const pin = e.target.closest('[data-bm-pin]');
  if (pin) {{ e.stopPropagation(); post('bm_toggle_pin', {{ id: pin.dataset.bmPin }}); return; }}
  const move = e.target.closest('[data-bm-move]');
  if (move) {{ e.stopPropagation(); post('bm_cycle_folder', {{ id: move.dataset.bmMove }}); return; }}
  const del = e.target.closest('[data-bm-del]');
  if (del) {{ e.stopPropagation(); post('bm_delete', {{ id: del.dataset.bmDel }}); return; }}
  const item = e.target.closest('[data-bm-url]');
  if (item) {{
    if (e.ctrlKey || e.metaKey || e.shiftKey) {{
      e.preventDefault();
      const id = item.dataset.bmId;
      if (id) {{
        if (BM_SELECTED.has(id)) BM_SELECTED.delete(id); else BM_SELECTED.add(id);
        renderBookmarks();
      }}
      return;
    }}
    post('bm_open_url', {{ url: item.dataset.bmUrl }});
    return;
  }}
  const folder = e.target.closest('[data-bm-cat]');
  if (folder) {{
    const c = folder.dataset.bmCat;
    if (BM_EXPANDED.has(c)) BM_EXPANDED.delete(c); else BM_EXPANDED.add(c);
    renderBookmarks();
  }}
}});

document.getElementById('bmTree').addEventListener('dragstart', (e) => {{
  const row = e.target.closest('[data-bm-id]');
  if (!row) return;
  BM_DRAG_ID = row.dataset.bmId;
  e.dataTransfer.effectAllowed = 'move';
  e.dataTransfer.setData('text/plain', BM_DRAG_ID);
}});
document.getElementById('bmTree').addEventListener('dragover', (e) => {{
  if (!BM_DRAG_ID) return;
  const target = e.target.closest('[data-bm-id], [data-drop-folder]');
  if (!target) return;
  e.preventDefault();
  document.querySelectorAll('#bmTree .drag-over').forEach((n) => n.classList.remove('drag-over'));
  target.classList.add('drag-over');
}});
document.getElementById('bmTree').addEventListener('dragleave', (e) => {{
  const target = e.target.closest('[data-bm-id], [data-drop-folder]');
  if (target) target.classList.remove('drag-over');
}});
document.getElementById('bmTree').addEventListener('drop', (e) => {{
  document.querySelectorAll('#bmTree .drag-over').forEach((n) => n.classList.remove('drag-over'));
  if (!BM_DRAG_ID) return;
  e.preventDefault();
  const row = e.target.closest('[data-bm-id]');
  const folderEl = e.target.closest('[data-drop-folder]');
  const dragged = BM_DRAG_ID;
  BM_DRAG_ID = null;
  if (row && row.dataset.bmId !== dragged) {{
    post('bm_reorder', {{ id: dragged, folder: row.dataset.bmFolder ?? '', before_id: row.dataset.bmId }});
  }} else if (folderEl) {{
    post('bm_reorder', {{ id: dragged, folder: folderEl.dataset.dropFolder ?? '' }});
  }}
}});

document.getElementById('statusPills').addEventListener('click', (e) => {{
  const btn = e.target.closest('[data-act]');
  if (btn) post(btn.dataset.act);
}});

mountStaticIcons();
if (STATE && STATE.shell_bg) applyShellBg(STATE.shell_bg);
renderState();
</script>
</body>
</html>"##,
        font_ui = font.css_stack,
        font_mono = font.mono_stack,
        sb_w = ZBROWSER_SIDEBAR_WIDTH_PX,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_shell_inherits_theme_and_escapes_state() {
        let mut theme = BrowserThemeColors::default();
        theme.accent = "#10b981".into();
        let state = json!({
            "active_url": "https://example.com/?x=</script>",
            "tabs": [{ "id": "t1", "title": "<b>Hi</b>", "url": "https://example.com", "active": true }]
        });
        let html = render_sidebar_shell_html(&theme, "apple_sf", "lucide_animated", &state);
        assert!(html.contains("--accent: #10b981;"));
        assert!(html.contains("window.__zenkoSidebarSync"));
        assert!(!html.contains("</script><script>"));
    }
}
