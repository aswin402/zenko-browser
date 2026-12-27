//! Obsidian Graph-style interactive visual browsing & search history page (`zenko://history`).
//!
//! Renders visited pages, domain hubs, search queries, and directed referrer/search/session trails
//! onto a HiDPI HTML5 `<canvas>` force-directed graph with pan, zoom, node dragging, 1-hop hover
//! neighborhood highlighting, Graph/List view toggle, live search & time-range filtering, and
//! instant node/domain/all removal over the `zenkoInternal` bridge.
//!
//! Strictly adheres to Zenko's 60/30/10 theme tokens, zero native `<select>` elements, zero regex,
//! and zero-network self-contained rendering.

use crate::icons::build_custom_fonts_face_css;
use crate::internal_pages::safe_json_for_script;
use serde_json::{Value, json};
use std::path::Path;
use zenko_browser_core::{
    BrowserThemeColors, ZBROWSER_APP_NAME, ZBROWSER_INTERNAL_MSG_HANDLER,
    build_history_graph_payload, load_custom_studio, load_history_entries, resolve_font_spec,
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

/// Builds the JSON graph payload embedded into `zenko://history` and pushed on live deletions.
#[must_use]
pub fn build_history_graph_state_payload(data_dir: &Path, toast: Option<&str>) -> Value {
    let entries = load_history_entries(data_dir);
    let mut graph = build_history_graph_payload(&entries, 180);
    if let Some(map) = graph.as_object_mut() {
        map.insert("toast".to_string(), json!(toast.unwrap_or("")));
    }
    graph
}

/// Renders the standalone Obsidian Graph-style `zenko://history` HTML document.
#[must_use]
pub fn render_history_graph_page_html(
    data_dir: &Path,
    theme: &BrowserThemeColors,
    font_preset_id: &str,
) -> String {
    let bg = sanitize_css_token(&theme.bg, "#0a0a0b");
    let surface = sanitize_css_token(&theme.surface, "#141417");
    let text = sanitize_css_token(&theme.text, "#f5f5f6");
    let muted = sanitize_css_token(&theme.muted, "#9ca3af");
    let border = sanitize_css_token(&theme.border, "#27272a");
    let accent = sanitize_css_token(&theme.accent, "#ea5829");
    let studio = load_custom_studio(data_dir);
    let font_spec = resolve_font_spec(data_dir, font_preset_id);
    let custom_fonts_css = build_custom_fonts_face_css(&studio.fonts);
    let state_json = safe_json_for_script(&build_history_graph_state_payload(data_dir, None));
    let handler = ZBROWSER_INTERNAL_MSG_HANDLER;
    let app_name = ZBROWSER_APP_NAME;

    format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>History Graph — {app_name}</title>
<style>
{custom_fonts_css}
:root {{
  --bg: {bg};
  --surface: {surface};
  --text: {text};
  --muted: {muted};
  --border: {border};
  --accent: {accent};
  --font-ui: {ui_stack};
  --font-mono: {mono_stack};
}}
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
html, body {{
  width: 100%; height: 100%; overflow: hidden;
  background: var(--bg); color: var(--text);
  font-family: var(--font-ui);
  -webkit-font-smoothing: antialiased;
  user-select: none;
}}
.app {{
  position: relative; width: 100%; height: 100%;
  display: flex; flex-direction: column;
  background: radial-gradient(circle at 50% 42%, color-mix(in srgb, var(--surface) 70%, var(--bg) 30%), var(--bg) 72%);
}}
.topbar {{
  position: relative; z-index: 20;
  display: flex; align-items: center; gap: 6px; flex-wrap: wrap;
  padding: 8px 12px;
  background: color-mix(in srgb, var(--bg) 88%, transparent);
  border-bottom: 1px solid color-mix(in srgb, var(--border) 75%, transparent);
  backdrop-filter: blur(14px);
}}
.brand {{
  display: flex; align-items: center; gap: 7px;
  font-size: 13px; font-weight: 600; letter-spacing: -0.01em;
  white-space: nowrap; flex-shrink: 0;
}}
.brand-dot {{
  width: 8px; height: 8px; border-radius: 999px; background: var(--accent);
}}
.stats-pill {{
  font-size: 11px; color: var(--muted);
  padding: 3px 8px; border-radius: 999px;
  background: var(--surface);
  border: 1px solid var(--border);
  font-variant-numeric: tabular-nums;
  white-space: nowrap; flex-shrink: 0;
}}
.search-wrap {{
  flex: 1 1 110px; max-width: 220px; min-width: 90px;
  display: flex; align-items: center; gap: 6px;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 999px;
  padding: 0 10px; height: 30px;
  transition: border-color 140ms ease;
}}
.search-wrap:focus-within {{ border-color: var(--accent); }}
.search-input {{
  width: 100%; border: 0; outline: 0; background: transparent;
  color: var(--text); font: inherit; font-size: 12px;
}}
.search-input::placeholder {{ color: var(--muted); }}
.pill-group {{
  display: inline-flex; align-items: center; gap: 2px;
  background: var(--surface); border: 1px solid var(--border);
  border-radius: 999px; padding: 2px; flex-shrink: 0;
}}
.pill-btn {{
  border: 0; background: transparent; color: var(--muted);
  font: inherit; font-size: 11px; font-weight: 500;
  padding: 4px 8px; border-radius: 999px; cursor: pointer;
  white-space: nowrap;
  transition: background 120ms ease, color 120ms ease;
}}
.pill-btn:hover {{ color: var(--text); }}
.pill-btn.active {{
  background: var(--accent); color: #ffffff;
}}
.chip-btn {{
  border: 1px solid var(--border); background: var(--surface); color: var(--muted);
  font: inherit; font-size: 11px; font-weight: 500;
  padding: 4px 8px; border-radius: 999px; cursor: pointer;
  white-space: nowrap; flex-shrink: 0;
  transition: border-color 120ms ease, color 120ms ease, background 120ms ease;
}}
.chip-btn:hover {{ color: var(--text); border-color: color-mix(in srgb, var(--accent) 60%, var(--border)); }}
.chip-btn.active {{
  color: var(--text);
  border-color: var(--accent);
  background: color-mix(in srgb, var(--accent) 14%, var(--surface));
}}
.chip-btn.danger {{
  border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
  color: var(--accent);
}}
.chip-btn.danger.confirming {{
  background: var(--accent); color: #ffffff; border-color: var(--accent);
}}
.spacer {{ flex: 1 1 auto; }}

.stage {{
  position: relative; flex: 1 1 auto; overflow: hidden;
}}
#graph {{
  display: block; width: 100%; height: 100%;
  cursor: grab;
}}
#graph.dragging {{ cursor: grabbing; }}
#graph.hovering {{ cursor: pointer; }}

.empty-state {{
  position: absolute; inset: 0; display: none;
  align-items: center; justify-content: center; flex-direction: column; gap: 8px;
  color: var(--muted); text-align: center; padding: 32px; pointer-events: none;
}}
.empty-state.visible {{ display: flex; }}
.empty-title {{ color: var(--text); font-size: 16px; font-weight: 600; }}
.empty-sub {{ font-size: 12.5px; max-width: 380px; line-height: 1.5; }}

.hud-bottom-left {{
  position: absolute; left: 16px; bottom: 16px; z-index: 15;
  display: flex; align-items: center; gap: 8px; flex-wrap: wrap;
}}
.controls-pill {{
  display: inline-flex; align-items: center; gap: 2px;
  background: color-mix(in srgb, var(--surface) 92%, transparent);
  border: 1px solid var(--border);
  border-radius: 999px; padding: 3px;
  backdrop-filter: blur(12px);
}}
.ctrl-btn {{
  border: 0; background: transparent; color: var(--text);
  font: inherit; font-size: 12px; font-weight: 600;
  min-width: 28px; height: 26px; padding: 0 8px; border-radius: 999px;
  cursor: pointer; transition: background 120ms ease;
}}
.ctrl-btn:hover {{ background: color-mix(in srgb, var(--text) 10%, transparent); }}
.legend-pill {{
  display: inline-flex; align-items: center; gap: 12px;
  padding: 5px 12px; border-radius: 999px;
  background: color-mix(in srgb, var(--surface) 88%, transparent);
  border: 1px solid var(--border);
  font-size: 11px; color: var(--muted);
  backdrop-filter: blur(12px);
}}
.lg-item {{ display: inline-flex; align-items: center; gap: 5px; }}
.lg-dot {{ width: 7px; height: 7px; border-radius: 999px; background: var(--text); }}
.lg-dot.query {{ background: var(--accent); transform: rotate(45deg); border-radius: 1px; }}
.lg-dot.domain {{ background: transparent; border: 1.5px solid var(--muted); width: 8px; height: 8px; }}
.lg-line {{ width: 12px; height: 2px; background: var(--accent); border-radius: 1px; }}

.tooltip {{
  position: absolute; z-index: 25; pointer-events: none;
  max-width: 280px; padding: 7px 10px; border-radius: 10px;
  background: color-mix(in srgb, var(--surface) 96%, transparent);
  border: 1px solid var(--border);
  box-shadow: 0 10px 26px rgba(0,0,0,0.34);
  font-size: 11.5px; line-height: 1.4; display: none;
}}
.tooltip-title {{ font-weight: 600; color: var(--text); word-break: break-word; }}
.tooltip-meta {{ color: var(--muted); font-size: 10.5px; margin-top: 2px; font-family: var(--font-mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }}

.drawer {{
  position: absolute; top: 14px; right: 14px; bottom: 14px; width: 320px; z-index: 22;
  background: color-mix(in srgb, var(--surface) 95%, transparent);
  border: 1px solid var(--border);
  border-radius: 16px;
  backdrop-filter: blur(18px);
  box-shadow: 0 18px 44px rgba(0,0,0,0.38);
  display: flex; flex-direction: column; overflow: hidden;
  transform: translateX(350px); opacity: 0; pointer-events: none;
  transition: transform 200ms cubic-bezier(0.22, 1, 0.36, 1), opacity 160ms ease;
}}
.drawer.open {{
  transform: translateX(0); opacity: 1; pointer-events: auto;
}}
.drawer-head {{
  display: flex; align-items: center; justify-content: space-between; gap: 8px;
  padding: 12px 14px; border-bottom: 1px solid var(--border);
}}
.kind-badge {{
  font-size: 10px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.06em;
  padding: 3px 8px; border-radius: 999px;
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  color: var(--accent);
}}
.drawer-close {{
  border: 0; background: transparent; color: var(--muted);
  width: 26px; height: 26px; border-radius: 999px; cursor: pointer; font-size: 15px;
}}
.drawer-close:hover {{ background: color-mix(in srgb, var(--text) 10%, transparent); color: var(--text); }}
.drawer-body {{
  flex: 1 1 auto; overflow-y: auto; padding: 14px;
  display: flex; flex-direction: column; gap: 12px; user-select: text;
}}
.drawer-title {{ font-size: 15px; font-weight: 600; line-height: 1.35; word-break: break-word; }}
.drawer-url {{
  font-size: 11px; color: var(--muted); font-family: var(--font-mono);
  word-break: break-all; padding: 8px 10px; border-radius: 10px;
  background: var(--bg); border: 1px solid var(--border);
}}
.meta-grid {{
  display: grid; grid-template-columns: 1fr 1fr; gap: 8px;
}}
.meta-card {{
  padding: 8px 10px; border-radius: 10px;
  background: var(--bg); border: 1px solid var(--border);
}}
.meta-k {{ font-size: 10px; text-transform: uppercase; letter-spacing: 0.05em; color: var(--muted); }}
.meta-v {{ font-size: 12.5px; font-weight: 600; margin-top: 2px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }}
.drawer-actions {{
  display: grid; grid-template-columns: 1fr 1fr; gap: 8px;
}}
.act-btn {{
  border: 1px solid var(--border); background: var(--bg); color: var(--text);
  font: inherit; font-size: 12px; font-weight: 500;
  padding: 8px 10px; border-radius: 10px; cursor: pointer;
  transition: border-color 120ms ease, background 120ms ease;
}}
.act-btn:hover {{ border-color: var(--accent); }}
.act-btn.primary {{ background: var(--accent); border-color: var(--accent); color: #ffffff; }}
.act-btn.danger {{ color: var(--accent); border-color: color-mix(in srgb, var(--accent) 50%, var(--border)); }}
.neighbors-hdr {{
  font-size: 10.5px; font-weight: 700; text-transform: uppercase;
  letter-spacing: 0.06em; color: var(--muted);
}}
.neighbor-list {{ display: flex; flex-direction: column; gap: 4px; }}
.neighbor-item {{
  display: flex; align-items: center; justify-content: space-between; gap: 8px;
  padding: 7px 9px; border-radius: 9px; border: 1px solid transparent;
  background: var(--bg); color: var(--text); cursor: pointer; text-align: left;
  font: inherit; font-size: 12px;
}}
.neighbor-item:hover {{ border-color: var(--accent); }}
.neighbor-label {{ overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }}
.neighbor-rel {{ font-size: 10px; color: var(--muted); flex-shrink: 0; }}

.list-view {{
  position: absolute; inset: 0; z-index: 16; display: none;
  overflow-y: auto; padding: 18px 24px; background: var(--bg);
}}
.list-view.visible {{ display: block; }}
.list-inner {{ max-width: 940px; margin: 0 auto; display: flex; flex-direction: column; gap: 8px; }}
.list-row {{
  display: flex; align-items: center; gap: 12px;
  padding: 10px 14px; border-radius: 12px;
  background: var(--surface); border: 1px solid var(--border);
  transition: border-color 120ms ease;
}}
.list-row:hover {{ border-color: color-mix(in srgb, var(--accent) 60%, var(--border)); }}
.list-main {{ flex: 1 1 auto; min-width: 0; cursor: pointer; }}
.list-title {{ font-size: 13px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }}
.list-sub {{ font-size: 11px; color: var(--muted); font-family: var(--font-mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; margin-top: 2px; }}
.list-visits {{
  font-size: 11px; color: var(--muted); padding: 2px 8px; border-radius: 999px;
  background: var(--bg); border: 1px solid var(--border); flex-shrink: 0;
}}
.list-act {{
  border: 1px solid var(--border); background: var(--bg); color: var(--muted);
  font: inherit; font-size: 11px; padding: 5px 9px; border-radius: 8px; cursor: pointer;
}}
.list-act:hover {{ color: var(--text); border-color: var(--accent); }}
.list-act.del:hover {{ color: var(--accent); }}

.toast {{
  position: absolute; left: 50%; bottom: 20px; z-index: 30;
  transform: translateX(-50%) translateY(16px); opacity: 0; pointer-events: none;
  padding: 7px 14px; border-radius: 999px;
  background: var(--surface); border: 1px solid var(--accent); color: var(--text);
  font-size: 12px; font-weight: 500;
  transition: opacity 160ms ease, transform 160ms ease;
}}
.toast.show {{ opacity: 1; transform: translateX(-50%) translateY(0); }}
</style>
</head>
<body>
<div class="app">
  <div class="topbar">
    <div class="brand"><span class="brand-dot"></span><span>History Graph</span></div>
    <span class="stats-pill" id="stats-pill">0 nodes · 0 links</span>
    <div class="search-wrap">
      <input id="filter-input" class="search-input" type="text" placeholder="Filter pages, domains, or searches..." autocomplete="off">
    </div>
    <div class="pill-group" id="range-group">
      <button class="pill-btn active" data-range="all">All</button>
      <button class="pill-btn" data-range="today">Today</button>
      <button class="pill-btn" data-range="7d">7d</button>
      <button class="pill-btn" data-range="30d">30d</button>
    </div>
    <button class="chip-btn active" id="btn-hubs" title="Toggle domain hub nodes">Hubs</button>
    <button class="chip-btn" id="btn-trails" title="Show only navigation & search trails">Trails</button>
    <div class="spacer"></div>
    <div class="pill-group" id="mode-group">
      <button class="pill-btn active" data-mode="graph">Graph</button>
      <button class="pill-btn" data-mode="list">List</button>
    </div>
    <button class="chip-btn danger" id="btn-clear" title="Clear all browsing history">Clear</button>
  </div>

  <div class="stage">
    <canvas id="graph"></canvas>
    <div class="empty-state" id="empty-state">
      <div class="empty-title">No history nodes match</div>
      <div class="empty-sub">Visit websites or search from the URL bar — Zenko maps every page, search query, and navigation trail into an interactive graph here.</div>
    </div>

    <div class="hud-bottom-left" id="graph-hud">
      <div class="controls-pill">
        <button class="ctrl-btn" id="btn-zoom-in" title="Zoom in">+</button>
        <button class="ctrl-btn" id="btn-zoom-out" title="Zoom out">−</button>
        <button class="ctrl-btn" id="btn-fit" title="Fit all nodes">Fit</button>
        <button class="ctrl-btn" id="btn-reheat" title="Re-settle graph">Relax</button>
      </div>
      <div class="legend-pill">
        <span class="lg-item"><span class="lg-dot"></span>Page</span>
        <span class="lg-item"><span class="lg-dot query"></span>Search</span>
        <span class="lg-item"><span class="lg-dot domain"></span>Domain</span>
        <span class="lg-item"><span class="lg-line"></span>Trail</span>
      </div>
    </div>

    <div class="tooltip" id="tooltip">
      <div class="tooltip-title" id="tt-title"></div>
      <div class="tooltip-meta" id="tt-meta"></div>
    </div>

    <aside class="drawer" id="drawer">
      <div class="drawer-head">
        <span class="kind-badge" id="dr-kind">Page</span>
        <button class="drawer-close" id="dr-close" aria-label="Close">×</button>
      </div>
      <div class="drawer-body">
        <div class="drawer-title" id="dr-title"></div>
        <div class="drawer-url" id="dr-url"></div>
        <div class="meta-grid">
          <div class="meta-card"><div class="meta-k">Domain</div><div class="meta-v" id="dr-domain"></div></div>
          <div class="meta-card"><div class="meta-k">Visits</div><div class="meta-v" id="dr-visits"></div></div>
        </div>
        <div class="meta-card"><div class="meta-k">Last Visited</div><div class="meta-v" id="dr-time"></div></div>
        <div class="drawer-actions">
          <button class="act-btn primary" id="dr-open">Open Tab</button>
          <button class="act-btn" id="dr-glance">Glance Preview</button>
          <button class="act-btn danger" id="dr-del-node">Remove Node</button>
          <button class="act-btn danger" id="dr-del-domain">Remove Domain</button>
        </div>
        <div class="neighbors-hdr" id="dr-nb-hdr">Connections</div>
        <div class="neighbor-list" id="dr-neighbors"></div>
      </div>
    </aside>

    <div class="list-view" id="list-view">
      <div class="list-inner" id="list-inner"></div>
    </div>

    <div class="toast" id="toast"></div>
  </div>
</div>

<script>
(function(){{
  var INITIAL = {state_json};
  var rawNodes = Array.isArray(INITIAL.nodes) ? INITIAL.nodes : [];
  var rawEdges = Array.isArray(INITIAL.edges) ? INITIAL.edges : [];

  var state = {{
    query: '',
    range: 'all',
    mode: 'graph',
    showHubs: true,
    trailsOnly: false,
    selectedId: null,
    hoveredId: null,
    confirmClear: false,
    confirmTimer: 0
  }};

  var canvas = document.getElementById('graph');
  var ctx = canvas.getContext('2d');
  var statsPill = document.getElementById('stats-pill');
  var emptyState = document.getElementById('empty-state');
  var graphHud = document.getElementById('graph-hud');
  var tooltip = document.getElementById('tooltip');
  var ttTitle = document.getElementById('tt-title');
  var ttMeta = document.getElementById('tt-meta');
  var drawer = document.getElementById('drawer');
  var listView = document.getElementById('list-view');
  var listInner = document.getElementById('list-inner');
  var toastEl = document.getElementById('toast');

  function send(msg) {{
    try {{
      var h = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers['{handler}'];
      if (h && typeof h.postMessage === 'function') h.postMessage(msg);
    }} catch (_) {{}}
  }}

  var toastTimer = 0;
  function showToast(txt) {{
    if (!txt) return;
    toastEl.textContent = txt;
    toastEl.classList.add('show');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function(){{ toastEl.classList.remove('show'); }}, 2200);
  }}

  function readColors() {{
    var cs = getComputedStyle(document.documentElement);
    return {{
      bg: cs.getPropertyValue('--bg').trim() || '#0a0a0b',
      surface: cs.getPropertyValue('--surface').trim() || '#141417',
      text: cs.getPropertyValue('--text').trim() || '#f5f5f6',
      muted: cs.getPropertyValue('--muted').trim() || '#9ca3af',
      border: cs.getPropertyValue('--border').trim() || '#27272a',
      accent: cs.getPropertyValue('--accent').trim() || '#ea5829',
      font: cs.getPropertyValue('--font-ui').trim() || 'sans-serif'
    }};
  }}
  var C = readColors();

  function parseTimestampMs(iso) {{
    if (!iso || typeof iso !== 'string') return 0;
    var t = Date.parse(iso);
    return isNaN(t) ? 0 : t;
  }}

  function hashAngle(str) {{
    var h = 2166136261;
    for (var i = 0; i < str.length; i++) {{
      h ^= str.charCodeAt(i);
      h = Math.imul(h, 16777619);
    }}
    return ((h >>> 0) % 3600) / 3600 * Math.PI * 2;
  }}

  var simNodes = [];
  var simEdges = [];
  var nodeById = Object.create(null);
  var adj = Object.create(null);

  var cam = {{ x: 0, y: 0, zoom: 1 }};
  var width = 800, height = 600, dpr = 1;
  var rafId = 0;
  var energy = 1.0;

  function resizeCanvas() {{
    var rect = canvas.parentElement.getBoundingClientRect();
    width = Math.max(320, Math.floor(rect.width));
    height = Math.max(240, Math.floor(rect.height));
    dpr = Math.min(2, window.devicePixelRatio || 1);
    canvas.width = Math.floor(width * dpr);
    canvas.height = Math.floor(height * dpr);
    draw();
  }}

  function matchesFilters(n) {{
    if (!state.showHubs && n.kind === 'domain') return false;
    var q = state.query.trim().toLowerCase();
    if (q) {{
      var hay = ((n.label || '') + ' ' + (n.title || '') + ' ' + (n.url || '') + ' ' + (n.domain || '') + ' ' + (n.search_query || '')).toLowerCase();
      if (hay.indexOf(q) === -1) return false;
    }}
    if (state.range !== 'all' && n.kind !== 'domain') {{
      var ms = parseTimestampMs(n.visited_at);
      if (ms > 0) {{
        var ageDays = (Date.now() - ms) / 86400000;
        if (state.range === 'today' && ageDays > 1.05) return false;
        if (state.range === '7d' && ageDays > 7.5) return false;
        if (state.range === '30d' && ageDays > 30.5) return false;
      }}
    }}
    return true;
  }}

  function rebuildGraph(preservePositions) {{
    var prevPos = Object.create(null);
    if (preservePositions) {{
      for (var i = 0; i < simNodes.length; i++) {{
        prevPos[simNodes[i].id] = {{ x: simNodes[i].x, y: simNodes[i].y }};
      }}
    }}

    var kept = Object.create(null);
    simNodes = [];
    nodeById = Object.create(null);
    adj = Object.create(null);

    for (var i = 0; i < rawNodes.length; i++) {{
      var rn = rawNodes[i];
      if (!matchesFilters(rn)) continue;
      kept[rn.id] = true;
    }}

    // Drop domain hubs that have 0 remaining connected pages
    var hubDegree = Object.create(null);
    for (var e = 0; e < rawEdges.length; e++) {{
      var re = rawEdges[e];
      if (kept[re.source] && kept[re.target]) {{
        hubDegree[re.source] = (hubDegree[re.source] || 0) + 1;
        hubDegree[re.target] = (hubDegree[re.target] || 0) + 1;
      }}
    }}

    for (var i = 0; i < rawNodes.length; i++) {{
      var rn = rawNodes[i];
      if (!kept[rn.id]) continue;
      if (rn.kind === 'domain' && !hubDegree[rn.id]) {{
        delete kept[rn.id];
        continue;
      }}
      var deg = hubDegree[rn.id] || 0;
      var visits = Math.max(1, rn.visits || 1);
      var radius = rn.kind === 'domain'
        ? Math.min(16, 8 + Math.sqrt(visits) * 1.8)
        : rn.kind === 'query'
          ? 8.5
          : Math.min(13, 5 + Math.sqrt(visits) * 1.9 + Math.min(3, deg * 0.35));

      var p = prevPos[rn.id];
      var ang = hashAngle(rn.domain || rn.id);
      var jitter = hashAngle(rn.id + ':j');
      var ring = rn.kind === 'domain' ? 90 : rn.kind === 'query' ? 160 : 120 + (i % 7) * 26;
      var x = p ? p.x : Math.cos(ang) * ring + Math.cos(jitter) * 38;
      var y = p ? p.y : Math.sin(ang) * ring + Math.sin(jitter) * 38;

      var sn = {{
        id: rn.id,
        kind: rn.kind || 'page',
        label: rn.label || rn.domain || rn.url || 'Page',
        title: rn.title || rn.label || '',
        url: rn.url || '',
        domain: rn.domain || '',
        search_query: rn.search_query || '',
        visits: visits,
        visited_at: rn.visited_at || '',
        r: radius,
        x: x, y: y, vx: 0, vy: 0, deg: 0
      }};
      simNodes.push(sn);
      nodeById[sn.id] = sn;
      adj[sn.id] = [];
    }}

    simEdges = [];
    for (var e = 0; e < rawEdges.length; e++) {{
      var re = rawEdges[e];
      if (state.trailsOnly && re.kind !== 'trail' && re.kind !== 'search') continue;
      var a = nodeById[re.source];
      var b = nodeById[re.target];
      if (!a || !b || a === b) continue;
      simEdges.push({{ source: a, target: b, kind: re.kind || 'domain' }});
      a.deg++; b.deg++;
      adj[a.id].push({{ node: b, kind: re.kind, dir: 'out' }});
      adj[b.id].push({{ node: a, kind: re.kind, dir: 'in' }});
    }}

    var domains = Object.create(null);
    for (var i = 0; i < simNodes.length; i++) {{
      if (simNodes[i].domain) domains[simNodes[i].domain] = true;
    }}
    statsPill.textContent = simNodes.length + ' nodes · ' + simEdges.length + ' links · ' + Object.keys(domains).length + ' domains';
    emptyState.classList.toggle('visible', simNodes.length === 0 && state.mode === 'graph');

    if (state.selectedId && !nodeById[state.selectedId]) {{
      state.selectedId = null;
      drawer.classList.remove('open');
    }} else if (state.selectedId) {{
      renderDrawer(nodeById[state.selectedId]);
    }}

    renderList();
    energy = 1.0;
    wake();
  }}

  function wake() {{
    if (!rafId && state.mode === 'graph') {{
      rafId = requestAnimationFrame(tick);
    }}
  }}

  var dragNode = null;
  var isPanning = false;
  var panStart = {{ x: 0, y: 0, cx: 0, cy: 0 }};
  var pointerDownPos = {{ x: 0, y: 0 }};
  var movedDuringDrag = false;

  function stepPhysics() {{
    var n = simNodes.length;
    if (n === 0) return 0;
    var repulse = 1850;
    for (var i = 0; i < n; i++) {{
      var a = simNodes[i];
      for (var j = i + 1; j < n; j++) {{
        var b = simNodes[j];
        var dx = b.x - a.x;
        var dy = b.y - a.y;
        var d2 = dx * dx + dy * dy + 16;
        if (d2 > 180000) continue;
        var d = Math.sqrt(d2);
        var f = repulse / d2;
        var fx = (dx / d) * f;
        var fy = (dy / d) * f;
        a.vx -= fx; a.vy -= fy;
        b.vx += fx; b.vy += fy;
      }}
    }}
    for (var e = 0; e < simEdges.length; e++) {{
      var edge = simEdges[e];
      var a = edge.source, b = edge.target;
      var dx = b.x - a.x;
      var dy = b.y - a.y;
      var d = Math.sqrt(dx * dx + dy * dy) || 1;
      var targetLen = edge.kind === 'domain' ? 68 : edge.kind === 'search' ? 84 : edge.kind === 'trail' ? 92 : 112;
      var k = edge.kind === 'trail' ? 0.045 : edge.kind === 'search' ? 0.04 : edge.kind === 'domain' ? 0.03 : 0.015;
      var f = (d - targetLen) * k;
      var fx = (dx / d) * f;
      var fy = (dy / d) * f;
      a.vx += fx; a.vy += fy;
      b.vx -= fx; b.vy -= fy;
    }}
    var maxV = 0;
    for (var i = 0; i < n; i++) {{
      var nd = simNodes[i];
      if (nd === dragNode) {{
        nd.vx = 0; nd.vy = 0;
        continue;
      }}
      nd.vx += -nd.x * 0.0042;
      nd.vy += -nd.y * 0.0042;
      nd.vx *= 0.84;
      nd.vy *= 0.84;
      var v = Math.hypot(nd.vx, nd.vy);
      if (v > 14) {{
        nd.vx = (nd.vx / v) * 14;
        nd.vy = (nd.vy / v) * 14;
        v = 14;
      }}
      nd.x += nd.vx;
      nd.y += nd.vy;
      if (v > maxV) maxV = v;
    }}
    return maxV;
  }}

  function worldToScreen(wx, wy) {{
    return {{
      x: (wx - cam.x) * cam.zoom + width * 0.5,
      y: (wy - cam.y) * cam.zoom + height * 0.5
    }};
  }}

  function screenToWorld(sx, sy) {{
    return {{
      x: (sx - width * 0.5) / cam.zoom + cam.x,
      y: (sy - height * 0.5) / cam.zoom + cam.y
    }};
  }}

  function draw() {{
    ctx.save();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, width, height);

    var focusId = state.hoveredId || state.selectedId;
    var focusSet = null;
    if (focusId && adj[focusId]) {{
      focusSet = Object.create(null);
      focusSet[focusId] = true;
      var nb = adj[focusId];
      for (var i = 0; i < nb.length; i++) focusSet[nb[i].node.id] = true;
    }}

    ctx.translate(width * 0.5, height * 0.5);
    ctx.scale(cam.zoom, cam.zoom);
    ctx.translate(-cam.x, -cam.y);

    // Draw edges
    for (var e = 0; e < simEdges.length; e++) {{
      var edge = simEdges[e];
      var a = edge.source, b = edge.target;
      var hot = focusSet && (a.id === focusId || b.id === focusId);
      var dim = focusSet && !hot;

      ctx.beginPath();
      if (edge.kind === 'search') {{
        ctx.setLineDash([4 / cam.zoom, 3 / cam.zoom]);
      }} else {{
        ctx.setLineDash([]);
      }}
      ctx.moveTo(a.x, a.y);
      ctx.lineTo(b.x, b.y);

      if (edge.kind === 'trail') {{
        ctx.strokeStyle = C.accent;
        ctx.globalAlpha = dim ? 0.08 : hot ? 0.92 : 0.48;
        ctx.lineWidth = (hot ? 1.8 : 1.25) / cam.zoom;
      }} else if (edge.kind === 'search') {{
        ctx.strokeStyle = C.accent;
        ctx.globalAlpha = dim ? 0.07 : hot ? 0.85 : 0.4;
        ctx.lineWidth = (hot ? 1.5 : 1.0) / cam.zoom;
      }} else if (edge.kind === 'domain') {{
        ctx.strokeStyle = C.muted;
        ctx.globalAlpha = dim ? 0.05 : hot ? 0.55 : 0.2;
        ctx.lineWidth = (hot ? 1.2 : 0.85) / cam.zoom;
      }} else {{
        ctx.strokeStyle = C.border;
        ctx.globalAlpha = dim ? 0.04 : hot ? 0.45 : 0.16;
        ctx.lineWidth = 0.8 / cam.zoom;
      }}
      ctx.stroke();

      // Directed arrowhead for navigation trails
      if (edge.kind === 'trail' && !dim) {{
        var ang = Math.atan2(b.y - a.y, b.x - a.x);
        var tipX = b.x - Math.cos(ang) * (b.r + 3.5);
        var tipY = b.y - Math.sin(ang) * (b.r + 3.5);
        var sz = Math.max(4, 6 / Math.sqrt(cam.zoom));
        ctx.setLineDash([]);
        ctx.beginPath();
        ctx.moveTo(tipX, tipY);
        ctx.lineTo(tipX - Math.cos(ang - 0.45) * sz, tipY - Math.sin(ang - 0.45) * sz);
        ctx.lineTo(tipX - Math.cos(ang + 0.45) * sz, tipY - Math.sin(ang + 0.45) * sz);
        ctx.closePath();
        ctx.fillStyle = C.accent;
        ctx.fill();
      }}
    }}
    ctx.setLineDash([]);

    // Draw nodes
    for (var i = 0; i < simNodes.length; i++) {{
      var nd = simNodes[i];
      var isSel = nd.id === state.selectedId;
      var isHov = nd.id === state.hoveredId;
      var inHood = !focusSet || !!focusSet[nd.id];
      ctx.globalAlpha = inHood ? 1.0 : 0.16;

      if (isSel || isHov) {{
        ctx.beginPath();
        ctx.arc(nd.x, nd.y, nd.r + 5 / cam.zoom, 0, Math.PI * 2);
        ctx.fillStyle = C.accent;
        ctx.globalAlpha = isSel ? 0.24 : 0.16;
        ctx.fill();
        ctx.globalAlpha = 1.0;
      }}

      ctx.beginPath();
      if (nd.kind === 'query') {{
        var r = nd.r;
        ctx.moveTo(nd.x, nd.y - r);
        ctx.lineTo(nd.x + r, nd.y);
        ctx.lineTo(nd.x, nd.y + r);
        ctx.lineTo(nd.x - r, nd.y);
        ctx.closePath();
        ctx.fillStyle = C.accent;
        ctx.fill();
        ctx.lineWidth = 1.2 / cam.zoom;
        ctx.strokeStyle = C.bg;
        ctx.stroke();
      }} else if (nd.kind === 'domain') {{
        ctx.arc(nd.x, nd.y, nd.r, 0, Math.PI * 2);
        ctx.fillStyle = C.surface;
        ctx.fill();
        ctx.lineWidth = (isSel || isHov ? 2.0 : 1.35) / cam.zoom;
        ctx.strokeStyle = (isSel || isHov) ? C.accent : C.muted;
        ctx.stroke();
      }} else {{
        ctx.arc(nd.x, nd.y, nd.r, 0, Math.PI * 2);
        ctx.fillStyle = (isSel || isHov || nd.kind === 'search_page') ? C.accent : C.text;
        ctx.fill();
        ctx.lineWidth = 1.2 / cam.zoom;
        ctx.strokeStyle = C.bg;
        ctx.stroke();
      }}

      // Labels (Obsidian-style LOD: show domain hubs, focused nodes, or when zoomed in)
      var showLabel = isSel || isHov || nd.kind === 'domain' || nd.kind === 'query' || (focusSet && focusSet[nd.id]) || (cam.zoom >= 1.1 && simNodes.length <= 90) || (cam.zoom >= 1.55);
      if (showLabel) {{
        var fs = Math.max(9.5, Math.min(13, 11 / Math.pow(cam.zoom, 0.35)));
        ctx.font = (nd.kind === 'domain' || isSel || isHov ? '600 ' : '500 ') + fs + 'px ' + C.font;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'top';
        ctx.fillStyle = (isSel || isHov) ? C.text : (nd.kind === 'domain' ? C.text : C.muted);
        ctx.globalAlpha = inHood ? (isSel || isHov ? 1.0 : 0.85) : 0.14;
        var txt = nd.label.length > 28 ? nd.label.slice(0, 26) + '…' : nd.label;
        ctx.fillText(txt, nd.x, nd.y + nd.r + 4 / cam.zoom);
      }}
    }}

    ctx.restore();
  }}

  function tick() {{
    rafId = 0;
    var maxV = stepPhysics();
    draw();
    if (maxV > 0.04 || dragNode) {{
      rafId = requestAnimationFrame(tick);
    }}
  }}

  function fitView() {{
    if (simNodes.length === 0) {{
      cam.x = 0; cam.y = 0; cam.zoom = 1;
      draw();
      return;
    }}
    var minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
    for (var i = 0; i < simNodes.length; i++) {{
      var n = simNodes[i];
      if (n.x < minX) minX = n.x;
      if (n.x > maxX) maxX = n.x;
      if (n.y < minY) minY = n.y;
      if (n.y > maxY) maxY = n.y;
    }}
    var spanX = Math.max(120, maxX - minX + 120);
    var spanY = Math.max(120, maxY - minY + 120);
    cam.x = (minX + maxX) * 0.5;
    cam.y = (minY + maxY) * 0.5;
    cam.zoom = Math.max(0.28, Math.min(1.6, Math.min(width / spanX, height / spanY) * 0.88));
    draw();
  }}

  function hitTest(sx, sy) {{
    var w = screenToWorld(sx, sy);
    var pad = 6 / cam.zoom;
    for (var i = simNodes.length - 1; i >= 0; i--) {{
      var nd = simNodes[i];
      var d = Math.hypot(w.x - nd.x, w.y - nd.y);
      if (d <= nd.r + pad) return nd;
    }}
    return null;
  }}

  function renderDrawer(nd) {{
    if (!nd) {{
      drawer.classList.remove('open');
      return;
    }}
    document.getElementById('dr-kind').textContent =
      nd.kind === 'domain' ? 'Domain Hub' : nd.kind === 'query' ? 'Search Query' : 'Visited Page';
    document.getElementById('dr-title').textContent = nd.title || nd.label;
    document.getElementById('dr-url').textContent = nd.url || ('https://' + nd.domain);
    document.getElementById('dr-domain').textContent = nd.domain || '—';
    document.getElementById('dr-visits').textContent = String(nd.visits || 1);
    document.getElementById('dr-time').textContent = nd.visited_at ? nd.visited_at.replace('T', ' ').replace('Z', ' UTC') : 'Cluster hub';

    var delBtn = document.getElementById('dr-del-node');
    delBtn.style.display = nd.kind === 'domain' ? 'none' : '';

    var list = document.getElementById('dr-neighbors');
    while (list.firstChild) list.removeChild(list.firstChild);
    var nb = adj[nd.id] || [];
    document.getElementById('dr-nb-hdr').textContent = 'Connections (' + nb.length + ')';
    for (var i = 0; i < Math.min(nb.length, 30); i++) {{
      (function(item){{
        var btn = document.createElement('button');
        btn.className = 'neighbor-item';
        var sp1 = document.createElement('span');
        sp1.className = 'neighbor-label';
        sp1.textContent = item.node.label;
        var sp2 = document.createElement('span');
        sp2.className = 'neighbor-rel';
        sp2.textContent = item.kind;
        btn.appendChild(sp1);
        btn.appendChild(sp2);
        btn.addEventListener('click', function(){{
          state.selectedId = item.node.id;
          cam.x = item.node.x;
          cam.y = item.node.y;
          renderDrawer(item.node);
          draw();
        }});
        list.appendChild(btn);
      }})(nb[i]);
    }}
    drawer.classList.add('open');
  }}

  function removeUrlLocally(url) {{
    rawNodes = rawNodes.filter(function(n){{ return n.kind === 'domain' || n.url !== url; }});
    var alive = Object.create(null);
    for (var i = 0; i < rawNodes.length; i++) alive[rawNodes[i].id] = true;
    rawEdges = rawEdges.filter(function(e){{ return alive[e.source] && alive[e.target]; }});
    rebuildGraph(true);
    showToast('Removed node from history');
  }}

  function removeDomainLocally(domain) {{
    var dom = (domain || '').toLowerCase();
    rawNodes = rawNodes.filter(function(n){{ return (n.domain || '').toLowerCase() !== dom; }});
    var alive = Object.create(null);
    for (var i = 0; i < rawNodes.length; i++) alive[rawNodes[i].id] = true;
    rawEdges = rawEdges.filter(function(e){{ return alive[e.source] && alive[e.target]; }});
    rebuildGraph(true);
    showToast('Removed ' + domain + ' from history');
  }}

  function renderList() {{
    while (listInner.firstChild) listInner.removeChild(listInner.firstChild);
    var pages = simNodes.filter(function(n){{ return n.kind !== 'domain' && n.kind !== 'query'; }});
    if (pages.length === 0) {{
      var em = document.createElement('div');
      em.style.cssText = 'text-align:center;color:var(--muted);padding:48px 16px;font-size:13px;';
      em.textContent = 'No matching browsing history entries.';
      listInner.appendChild(em);
      return;
    }}
    for (var i = 0; i < pages.length; i++) {{
      (function(nd){{
        var row = document.createElement('div');
        row.className = 'list-row';
        var main = document.createElement('div');
        main.className = 'list-main';
        var t = document.createElement('div');
        t.className = 'list-title';
        t.textContent = nd.title || nd.label;
        var s = document.createElement('div');
        s.className = 'list-sub';
        s.textContent = nd.url;
        main.appendChild(t);
        main.appendChild(s);
        main.addEventListener('click', function(){{ send({{ op: 'history_open_url', url: nd.url }}); }});

        var vis = document.createElement('span');
        vis.className = 'list-visits';
        vis.textContent = nd.visits + '×';

        var gl = document.createElement('button');
        gl.className = 'list-act';
        gl.textContent = 'Glance';
        gl.addEventListener('click', function(){{ send({{ op: 'history_glance_url', url: nd.url }}); }});

        var rm = document.createElement('button');
        rm.className = 'list-act del';
        rm.textContent = 'Remove';
        rm.addEventListener('click', function(){{
          send({{ op: 'history_delete_url', url: nd.url }});
          removeUrlLocally(nd.url);
        }});

        row.appendChild(main);
        row.appendChild(vis);
        row.appendChild(gl);
        row.appendChild(rm);
        listInner.appendChild(row);
      }})(pages[i]);
    }}
  }}

  // Canvas pointer & wheel interactions
  canvas.addEventListener('pointerdown', function(e){{
    var rect = canvas.getBoundingClientRect();
    var sx = e.clientX - rect.left;
    var sy = e.clientY - rect.top;
    pointerDownPos = {{ x: sx, y: sy }};
    movedDuringDrag = false;
    var hit = hitTest(sx, sy);
    if (hit) {{
      dragNode = hit;
      canvas.classList.add('dragging');
      wake();
    }} else {{
      isPanning = true;
      panStart = {{ x: sx, y: sy, cx: cam.x, cy: cam.y }};
      canvas.classList.add('dragging');
    }}
    canvas.setPointerCapture(e.pointerId);
  }});

  canvas.addEventListener('pointermove', function(e){{
    var rect = canvas.getBoundingClientRect();
    var sx = e.clientX - rect.left;
    var sy = e.clientY - rect.top;
    if (Math.hypot(sx - pointerDownPos.x, sy - pointerDownPos.y) > 4) movedDuringDrag = true;

    if (dragNode) {{
      var w = screenToWorld(sx, sy);
      dragNode.x = w.x;
      dragNode.y = w.y;
      tooltip.style.display = 'none';
      wake();
      return;
    }}
    if (isPanning) {{
      cam.x = panStart.cx - (sx - panStart.x) / cam.zoom;
      cam.y = panStart.cy - (sy - panStart.y) / cam.zoom;
      tooltip.style.display = 'none';
      draw();
      return;
    }}
    var hit = hitTest(sx, sy);
    var nextId = hit ? hit.id : null;
    if (nextId !== state.hoveredId) {{
      state.hoveredId = nextId;
      canvas.classList.toggle('hovering', !!hit);
      draw();
    }}
    if (hit) {{
      ttTitle.textContent = hit.title || hit.label;
      ttMeta.textContent = (hit.kind === 'domain' ? 'Domain hub · ' + hit.visits + ' pages' : (hit.domain + ' · ' + hit.visits + ' visits'));
      tooltip.style.display = 'block';
      tooltip.style.left = Math.min(width - 290, sx + 14) + 'px';
      tooltip.style.top = Math.max(10, sy - 14) + 'px';
    }} else {{
      tooltip.style.display = 'none';
    }}
  }});

  canvas.addEventListener('pointerup', function(e){{
    var rect = canvas.getBoundingClientRect();
    var sx = e.clientX - rect.left;
    var sy = e.clientY - rect.top;
    if (!movedDuringDrag) {{
      var hit = hitTest(sx, sy);
      if (hit) {{
        state.selectedId = hit.id;
        renderDrawer(hit);
      }} else {{
        state.selectedId = null;
        drawer.classList.remove('open');
      }}
      draw();
    }}
    dragNode = null;
    isPanning = false;
    canvas.classList.remove('dragging');
  }});

  canvas.addEventListener('dblclick', function(e){{
    var rect = canvas.getBoundingClientRect();
    var hit = hitTest(e.clientX - rect.left, e.clientY - rect.top);
    if (hit && hit.url) send({{ op: 'history_open_url', url: hit.url }});
  }});

  canvas.addEventListener('wheel', function(e){{
    e.preventDefault();
    var rect = canvas.getBoundingClientRect();
    var sx = e.clientX - rect.left;
    var sy = e.clientY - rect.top;
    var before = screenToWorld(sx, sy);
    var factor = e.deltaY < 0 ? 1.12 : 0.89;
    cam.zoom = Math.max(0.22, Math.min(3.6, cam.zoom * factor));
    var after = screenToWorld(sx, sy);
    cam.x += before.x - after.x;
    cam.y += before.y - after.y;
    draw();
  }}, {{ passive: false }});

  // Toolbar controls
  document.getElementById('filter-input').addEventListener('input', function(e){{
    state.query = e.target.value || '';
    rebuildGraph(true);
  }});
  document.getElementById('range-group').addEventListener('click', function(e){{
    var btn = e.target.closest('[data-range]');
    if (!btn) return;
    state.range = btn.getAttribute('data-range');
    var all = document.querySelectorAll('#range-group .pill-btn');
    for (var i = 0; i < all.length; i++) all[i].classList.toggle('active', all[i] === btn);
    rebuildGraph(true);
  }});
  document.getElementById('mode-group').addEventListener('click', function(e){{
    var btn = e.target.closest('[data-mode]');
    if (!btn) return;
    state.mode = btn.getAttribute('data-mode');
    var all = document.querySelectorAll('#mode-group .pill-btn');
    for (var i = 0; i < all.length; i++) all[i].classList.toggle('active', all[i] === btn);
    listView.classList.toggle('visible', state.mode === 'list');
    graphHud.style.display = state.mode === 'graph' ? '' : 'none';
    emptyState.classList.toggle('visible', simNodes.length === 0 && state.mode === 'graph');
    if (state.mode === 'graph') wake();
  }});
  document.getElementById('btn-hubs').addEventListener('click', function(){{
    state.showHubs = !state.showHubs;
    this.classList.toggle('active', state.showHubs);
    rebuildGraph(true);
  }});
  document.getElementById('btn-trails').addEventListener('click', function(){{
    state.trailsOnly = !state.trailsOnly;
    this.classList.toggle('active', state.trailsOnly);
    rebuildGraph(true);
  }});
  document.getElementById('btn-clear').addEventListener('click', function(){{
    var btn = this;
    if (!state.confirmClear) {{
      state.confirmClear = true;
      btn.classList.add('confirming');
      btn.textContent = 'Confirm?';
      clearTimeout(state.confirmTimer);
      state.confirmTimer = setTimeout(function(){{
        state.confirmClear = false;
        btn.classList.remove('confirming');
        btn.textContent = 'Clear';
      }}, 3200);
      return;
    }}
    state.confirmClear = false;
    btn.classList.remove('confirming');
    btn.textContent = 'Clear';
    send({{ op: 'history_clear_all' }});
    rawNodes = [];
    rawEdges = [];
    rebuildGraph(false);
    showToast('Cleared all browsing history');
  }});

  document.getElementById('btn-zoom-in').addEventListener('click', function(){{
    cam.zoom = Math.min(3.6, cam.zoom * 1.25); draw();
  }});
  document.getElementById('btn-zoom-out').addEventListener('click', function(){{
    cam.zoom = Math.max(0.22, cam.zoom * 0.8); draw();
  }});
  document.getElementById('btn-fit').addEventListener('click', fitView);
  document.getElementById('btn-reheat').addEventListener('click', function(){{
    for (var i = 0; i < simNodes.length; i++) {{
      simNodes[i].vx += (Math.random() - 0.5) * 6;
      simNodes[i].vy += (Math.random() - 0.5) * 6;
    }}
    wake();
  }});

  document.getElementById('dr-close').addEventListener('click', function(){{
    state.selectedId = null;
    drawer.classList.remove('open');
    draw();
  }});
  document.getElementById('dr-open').addEventListener('click', function(){{
    var nd = state.selectedId && nodeById[state.selectedId];
    if (nd && nd.url) send({{ op: 'history_open_url', url: nd.url }});
  }});
  document.getElementById('dr-glance').addEventListener('click', function(){{
    var nd = state.selectedId && nodeById[state.selectedId];
    if (nd && nd.url) send({{ op: 'history_glance_url', url: nd.url }});
  }});
  document.getElementById('dr-del-node').addEventListener('click', function(){{
    var nd = state.selectedId && nodeById[state.selectedId];
    if (!nd || !nd.url) return;
    send({{ op: 'history_delete_url', url: nd.url }});
    removeUrlLocally(nd.url);
  }});
  document.getElementById('dr-del-domain').addEventListener('click', function(){{
    var nd = state.selectedId && nodeById[state.selectedId];
    if (!nd || !nd.domain) return;
    send({{ op: 'history_delete_domain', domain: nd.domain }});
    removeDomainLocally(nd.domain);
  }});

  window.__zenkoHistoryApply = function(payload) {{
    if (!payload) return;
    rawNodes = Array.isArray(payload.nodes) ? payload.nodes : [];
    rawEdges = Array.isArray(payload.edges) ? payload.edges : [];
    rebuildGraph(true);
    if (payload.toast) showToast(payload.toast);
  }};

  window.addEventListener('resize', resizeCanvas);
  resizeCanvas();
  rebuildGraph(false);
  for (var k = 0; k < 48; k++) stepPhysics();
  fitView();
  wake();
}})();
</script>
</body>
</html>
"##,
        ui_stack = font_spec.css_stack,
        mono_stack = font_spec.mono_stack,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_browser_core::record_history_visit_with_referrer;

    #[test]
    fn renders_obsidian_history_graph_without_select_and_escapes_script_payload() {
        let dir = std::env::temp_dir().join(format!("zenko_ui_hist_{}", zenko_browser_core::new_id()));
        assert!(record_history_visit_with_referrer(
            &dir,
            "https://duckduckgo.com/?q=zenko+graph",
            "</script><script>alert(1)</script>",
            None,
            "2026-12-27T11:00:00Z",
        ));
        assert!(record_history_visit_with_referrer(
            &dir,
            "https://rust-lang.org/learn",
            "Learn Rust",
            Some("https://duckduckgo.com/?q=zenko+graph"),
            "2026-12-27T11:01:00Z",
        ));

        let html = render_history_graph_page_html(&dir, &BrowserThemeColors::default(), "apple_sf");
        assert!(html.contains("<canvas id=\"graph\"></canvas>"));
        assert!(html.contains("History Graph"));
        assert!(!html.contains("<select"));
        assert!(!html.contains("</script><script>alert(1)</script>"));
        assert!(html.contains("history_delete_url"));
        assert!(html.contains("history_delete_domain"));
        assert!(html.contains("history_clear_all"));
        assert!(html.contains("history_glance_url"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
