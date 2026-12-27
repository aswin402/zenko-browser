//! Bespoke 60/30/10 minimal **Zenko DevTools** workbench (`zenko://devtools`).
//! Replaces legacy Safari/WebKit inspector chrome with a flat, distraction-free, theme-native
//! inspector featuring:
//! - Interactive collapsible DOM tree, live Element Picker (Promise-based, zero security bypass),
//!   60/30/10 concentric Box Model, live inline style editor, and Computed Styles
//! - Live Console stream + interactive JS REPL with command history
//! - Live Network table (`fetch`/`XHR` + Resource Timing + Zenko Shield telemetry)
//! - Live Storage inspector (`localStorage`, `sessionStorage`, `Cookies`)
//! - Live appearance sync across all 5 theme presets, 14 typography presets, and 10 icon packs,
//!   plus a subtle 1-click escape hatch to open raw WebKit Inspector if desired.

use crate::icons::{ChromeIcon, IconPackStyle, ZENKO_ICON_MOTION_CSS, render_web_icon_svg};
use crate::internal_pages::safe_json_for_script;
use serde_json::json;
use zenko_browser_core::{BrowserThemeColors, ZBROWSER_APP_NAME, find_font_preset};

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

/// Pure-DOM snapshot probe executed on the inspected page to feed Zenko DevTools.
/// Uses pure integer child paths (`"0.2.1"`) without mutating target page DOM attributes.
pub const ZENKO_DEVTOOLS_SNAPSHOT_JS: &str = r#"(function(){
  var MAX_NODES = 220;
  var SKIP_TAGS = { SCRIPT:1, STYLE:1, NOSCRIPT:1, LINK:1, META:1, TEMPLATE:1 };
  var count = 0;

  function serializeNode(el, path, depth) {
    if (!el || el.nodeType !== 1 || count >= MAX_NODES || depth > 11) return null;
    if (el.id === '__zbrowser_overlay_host' || el.id === '__zbrowser_frame_corners' || el.id === '__zdt_hl_host') return null;
    if (SKIP_TAGS[el.tagName]) return null;
    count++;
    var tag = el.tagName.toLowerCase();
    var id = el.id ? String(el.id).slice(0, 48) : '';
    var cls = typeof el.className === 'string'
      ? el.className.trim().split(/\s+/).filter(Boolean).slice(0, 3).join('.')
      : '';
    var text = '';
    for (var i = 0; i < el.childNodes.length; i++) {
      if (el.childNodes[i].nodeType === 3) {
        var t = String(el.childNodes[i].nodeValue || '').trim();
        if (t) { text = t.slice(0, 64); break; }
      }
    }
    var children = [];
    var kids = el.children || [];
    for (var k = 0; k < kids.length && count < MAX_NODES; k++) {
      var childPath = path ? (path + '.' + k) : String(k);
      var sub = serializeNode(kids[k], childPath, depth + 1);
      if (sub) children.push(sub);
    }
    return { p: path, t: tag, id: id, c: cls, tx: text, ch: children, n: kids.length };
  }

  var tree = document.documentElement ? serializeNode(document.documentElement, 'r', 0) : null;

  var logs = [];
  try {
    if (window.__zbrowser && typeof window.__zbrowser.console === 'function') {
      var rawLogs = window.__zbrowser.console() || [];
      for (var li = 0; li < rawLogs.length; li++) {
        var entry = rawLogs[li];
        logs.push({
          level: String((entry && entry.level) || 'log'),
          text: String((entry && (entry.text || entry.message)) || '').slice(0, 800),
          ts: Number((entry && entry.ts) || 0)
        });
      }
    }
  } catch (_) {}

  var net = [];
  var seenNet = Object.create(null);
  try {
    if (window.__zbrowser && typeof window.__zbrowser.network === 'function') {
      var rawNet = window.__zbrowser.network() || [];
      for (var ni = 0; ni < rawNet.length; ni++) {
        var n = rawNet[ni];
        if (!n || !n.url) continue;
        var key = String(n.method || 'GET') + '|' + String(n.url);
        seenNet[key] = 1;
        net.push({
          method: String(n.method || 'GET').toUpperCase(),
          status: Number(n.status || 0),
          url: String(n.url).slice(0, 260),
          kind: String(n.kind || 'fetch'),
          ms: Math.round(Number(n.duration_ms || n.ms || 0)),
          bytes: Number(n.size || n.bytes || 0)
        });
      }
    }
  } catch (_) {}
  try {
    if (window.performance && typeof performance.getEntriesByType === 'function') {
      var res = performance.getEntriesByType('resource') || [];
      var start = Math.max(0, res.length - 120);
      for (var ri = start; ri < res.length; ri++) {
        var r = res[ri];
        if (!r || !r.name) continue;
        var rk = 'GET|' + r.name;
        if (seenNet[rk]) continue;
        seenNet[rk] = 1;
        net.push({
          method: 'GET',
          status: Number(r.responseStatus || 200),
          url: String(r.name).slice(0, 260),
          kind: String(r.initiatorType || 'resource'),
          ms: Math.round(Number(r.duration || 0)),
          bytes: Number(r.transferSize || r.encodedBodySize || 0)
        });
      }
    }
  } catch (_) {}

  function readStorage(store) {
    var out = [];
    try {
      for (var si = 0; si < store.length && si < 80; si++) {
        var k = store.key(si);
        out.push({ key: String(k), value: String(store.getItem(k) || '').slice(0, 500) });
      }
    } catch (_) {}
    return out;
  }

  var cookies = [];
  try {
    var rawC = String(document.cookie || '').trim();
    if (rawC) {
      var parts = rawC.split(';');
      for (var ci = 0; ci < parts.length && ci < 80; ci++) {
        var eq = parts[ci].indexOf('=');
        if (eq > 0) {
          cookies.push({
            key: parts[ci].slice(0, eq).trim(),
            value: parts[ci].slice(eq + 1).trim().slice(0, 400)
          });
        }
      }
    }
  } catch (_) {}

  return {
    url: String(location.href || ''),
    title: String(document.title || ''),
    dom_count: document.getElementsByTagName('*').length,
    tree: tree,
    console: logs.slice(-160),
    network: net.slice(-160),
    storage: {
      local: readStorage(window.localStorage),
      session: readStorage(window.sessionStorage),
      cookies: cookies
    }
  };
})()"#;

/// Builds a pure-JS probe resolving integer child path `"r.1.0.3"` to detailed styles, attributes,
/// and exact Box Model metrics for the Elements inspector pane.
pub fn build_inspect_node_js(path: &str) -> String {
    let p_json = serde_json::to_string(path).unwrap_or_else(|_| "\"r\"".into());
    format!(
        r#"(function(){{
  var path = {p_json};
  var el = document.documentElement;
  if (path && path !== 'r') {{
    var parts = String(path).replace(/^r\.?/, '').split('.').filter(Boolean);
    for (var i = 0; i < parts.length && el; i++) {{
      var idx = parseInt(parts[i], 10);
      el = (el.children && Number.isFinite(idx)) ? el.children[idx] : null;
    }}
  }}
  if (!el || el.nodeType !== 1) return {{ ok: false }};
  var cs = getComputedStyle(el);
  var rect = el.getBoundingClientRect();
  var props = [
    'display','position','z-index','box-sizing','flex-direction','justify-content','align-items','gap',
    'grid-template-columns','width','height','min-width','max-width','margin','padding',
    'border','border-radius','background-color','color','opacity','overflow',
    'font-family','font-size','font-weight','line-height','letter-spacing','text-align'
  ];
  var styles = [];
  for (var j = 0; j < props.length; j++) {{
    var v = cs.getPropertyValue(props[j]);
    if (v && v !== 'none' && v !== 'auto' && v !== 'normal' && v !== '0px' && v !== 'rgba(0, 0, 0, 0)') {{
      styles.push([props[j], v.trim()]);
    }}
  }}
  var attrs = [];
  for (var a = 0; a < el.attributes.length && a < 32; a++) {{
    var at = el.attributes[a];
    attrs.push([at.name, String(at.value || '').slice(0, 200)]);
  }}
  function px(name) {{ return Math.round(parseFloat(cs.getPropertyValue(name)) || 0); }}
  return {{
    ok: true,
    path: path,
    selector: el.tagName.toLowerCase() + (el.id ? '#' + el.id : '') + (typeof el.className === 'string' && el.className.trim() ? '.' + el.className.trim().split(/\s+/).slice(0, 2).join('.') : ''),
    inline_style: el.getAttribute('style') || '',
    styles: styles,
    attrs: attrs,
    box: {{
      w: Math.round(rect.width),
      h: Math.round(rect.height),
      mt: px('margin-top'), mr: px('margin-right'), mb: px('margin-bottom'), ml: px('margin-left'),
      bt: px('border-top-width'), br: px('border-right-width'), bb: px('border-bottom-width'), bl: px('border-left-width'),
      pt: px('padding-top'), pr: px('padding-right'), pb: px('padding-bottom'), pl: px('padding-left')
    }}
  }};
}})()"#
    )
}

/// Builds a TrustedHTML-safe highlight overlay script on the inspected page using the active accent.
pub fn build_highlight_node_js(path: Option<&str>, accent_hex: &str) -> String {
    let p_json = match path {
        Some(p) => serde_json::to_string(p).unwrap_or_else(|_| "null".into()),
        None => "null".to_string(),
    };
    let acc_json = serde_json::to_string(accent_hex).unwrap_or_else(|_| "\"#ea5829\"".into());
    format!(
        r#"(function(){{
  var existing = document.getElementById('__zdt_hl_host');
  var path = {p_json};
  if (!path) {{ if (existing) existing.remove(); return true; }}
  var el = document.documentElement;
  if (path !== 'r') {{
    var parts = String(path).replace(/^r\.?/, '').split('.').filter(Boolean);
    for (var i = 0; i < parts.length && el; i++) {{
      var idx = parseInt(parts[i], 10);
      el = (el.children && Number.isFinite(idx)) ? el.children[idx] : null;
    }}
  }}
  if (!el || el.nodeType !== 1) {{ if (existing) existing.remove(); return false; }}
  var rect = el.getBoundingClientRect();
  var acc = {acc_json};
  if (!existing) {{
    existing = document.createElement('div');
    existing.id = '__zdt_hl_host';
    existing.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483646;transition:all 90ms ease-out;box-sizing:border-box;';
    var tag = document.createElement('div');
    tag.id = '__zdt_hl_tag';
    tag.style.cssText = 'position:absolute;left:0;top:-22px;padding:2px 7px;border-radius:6px;font:600 10.5px/1.3 ui-monospace,monospace;white-space:nowrap;';
    existing.appendChild(tag);
    document.documentElement.appendChild(existing);
  }}
  existing.style.left = Math.max(0, rect.left) + 'px';
  existing.style.top = Math.max(0, rect.top) + 'px';
  existing.style.width = Math.max(2, rect.width) + 'px';
  existing.style.height = Math.max(2, rect.height) + 'px';
  existing.style.border = '1.5px solid ' + acc;
  existing.style.background = 'color-mix(in srgb, ' + acc + ' 14%, transparent)';
  var tagEl = existing.firstChild;
  if (tagEl) {{
    tagEl.style.background = acc;
    tagEl.style.color = '#0a0a0b';
    tagEl.textContent = el.tagName.toLowerCase() + (el.id ? '#' + el.id : '') + ' · ' + Math.round(rect.width) + '×' + Math.round(rect.height);
  }}
  return true;
}})()"#
    )
}

/// Builds a live inline-style mutation script for the selected DOM path.
pub fn build_set_node_style_js(path: &str, css_text: &str) -> String {
    let p_json = serde_json::to_string(path).unwrap_or_else(|_| "\"r\"".into());
    let c_json = serde_json::to_string(css_text).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"(function(){{
  var path = {p_json};
  var el = document.documentElement;
  if (path && path !== 'r') {{
    var parts = String(path).replace(/^r\.?/, '').split('.').filter(Boolean);
    for (var i = 0; i < parts.length && el; i++) {{
      var idx = parseInt(parts[i], 10);
      el = (el.children && Number.isFinite(idx)) ? el.children[idx] : null;
    }}
  }}
  if (!el || el.nodeType !== 1) return false;
  el.setAttribute('style', {c_json});
  return true;
}})()"#
    )
}

/// Resolves viewport coordinates `(x, y)` (from right-click -> Inspect Element) to the exact
/// integer child path (`"r.1.0.2"`) of the clicked DOM element.
pub fn build_element_at_point_path_js(x: f64, y: f64) -> String {
    let sx = match x.is_finite() {
        true => x,
        false => -1.0,
    };
    let sy = match y.is_finite() {
        true => y,
        false => -1.0,
    };
    format!(
        r#"(function(){{
  var x = {sx}, y = {sy};
  var el = (x >= 0 && y >= 0) ? document.elementFromPoint(x, y) : (document.body || document.documentElement);
  while (el && (el.id === '__zbrowser_overlay_host' || el.id === '__zbrowser_frame_corners' || el.id === '__zdt_hl_host')) {{
    el = el.parentElement;
  }}
  if (!el || el.nodeType !== 1) el = document.body || document.documentElement;
  if (!el) return 'r';
  var segs = [];
  var cur = el;
  while (cur && cur !== document.documentElement && cur.parentElement) {{
    var p = cur.parentElement;
    var kids = p.children;
    var idx = 0;
    for (var i = 0; i < kids.length; i++) {{ if (kids[i] === cur) {{ idx = i; break; }} }}
    segs.push(String(idx));
    cur = p;
  }}
  segs.reverse();
  return segs.length ? ('r.' + segs.join('.')) : 'r';
}})()"#
    )
}

/// Builds a Promise-based interactive Element Picker script executed on the target page
/// via `webkit_web_view_call_async_javascript_function` (returns picked DOM path cleanly without
/// exposing `zenkoInternal` to untrusted pages).
pub fn build_element_picker_promise_js(accent_hex: &str) -> String {
    let acc_json = serde_json::to_string(accent_hex).unwrap_or_else(|_| "\"#ea5829\"".into());
    format!(
        r#"return await new Promise(function(resolve) {{
  var acc = {acc_json};
  var prev = document.getElementById('__zdt_hl_host');
  if (prev) prev.remove();
  var box = document.createElement('div');
  box.id = '__zdt_hl_host';
  box.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483646;border:1.5px solid ' + acc + ';background:color-mix(in srgb, ' + acc + ' 14%, transparent);box-sizing:border-box;';
  var tag = document.createElement('div');
  tag.style.cssText = 'position:absolute;left:0;top:-22px;padding:2px 7px;border-radius:6px;font:600 10.5px/1.3 ui-monospace,monospace;white-space:nowrap;background:' + acc + ';color:#0a0a0b;';
  box.appendChild(tag);
  document.documentElement.appendChild(box);

  function pathOf(el) {{
    var segs = [];
    var cur = el;
    while (cur && cur !== document.documentElement && cur.parentElement) {{
      var p = cur.parentElement;
      var kids = p.children;
      var idx = 0;
      for (var i = 0; i < kids.length; i++) {{ if (kids[i] === cur) {{ idx = i; break; }} }}
      segs.push(String(idx));
      cur = p;
    }}
    segs.reverse();
    return segs.length ? ('r.' + segs.join('.')) : 'r';
  }}

  function cleanup(result) {{
    document.removeEventListener('mousemove', onMove, true);
    document.removeEventListener('click', onClick, true);
    document.removeEventListener('keydown', onKey, true);
    box.remove();
    resolve(result);
  }}
  function onMove(ev) {{
    var el = document.elementFromPoint(ev.clientX, ev.clientY);
    if (!el || el === box || el.id === '__zdt_hl_host') return;
    var r = el.getBoundingClientRect();
    box.style.left = Math.max(0, r.left) + 'px';
    box.style.top = Math.max(0, r.top) + 'px';
    box.style.width = Math.max(2, r.width) + 'px';
    box.style.height = Math.max(2, r.height) + 'px';
    tag.textContent = el.tagName.toLowerCase() + (el.id ? '#' + el.id : '') + ' · ' + Math.round(r.width) + '×' + Math.round(r.height);
  }}
  function onClick(ev) {{
    ev.preventDefault();
    ev.stopPropagation();
    var el = document.elementFromPoint(ev.clientX, ev.clientY);
    cleanup(el ? pathOf(el) : null);
  }}
  function onKey(ev) {{
    if (ev.key === 'Escape') {{
      ev.preventDefault();
      cleanup(null);
    }}
  }}
  document.addEventListener('mousemove', onMove, true);
  document.addEventListener('click', onClick, true);
  document.addEventListener('keydown', onKey, true);
}});"#
    )
}

/// Renders the minimal 60/30/10 `zenko://devtools` workbench HTML.
pub fn render_devtools_page_html(
    theme: &BrowserThemeColors,
    font_preset_id: &str,
    icon_pack_id: &str,
    shield_blocked: u64,
    dock_bottom: bool,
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
    let icon_anim = match IconPackStyle::parse(icon_pack_id).is_animated() {
        true => "true",
        false => "false",
    };

    let ico_pick = render_web_icon_svg(icon_pack_id, ChromeIcon::Picker, "ico");
    let ico_reload = render_web_icon_svg(icon_pack_id, ChromeIcon::Reload, "ico");
    let ico_dock = render_web_icon_svg(
        icon_pack_id,
        match dock_bottom {
            true => ChromeIcon::DockRight,
            false => ChromeIcon::DockBottom,
        },
        "ico",
    );
    let ico_close = render_web_icon_svg(icon_pack_id, ChromeIcon::WinClose, "ico");

    let init_json = safe_json_for_script(&json!({
        "shield_blocked": shield_blocked,
        "dock_bottom": dock_bottom,
    }));

    format!(
        r#"<!doctype html>
<html lang="en" data-icon-anim="{icon_anim}">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>DevTools — {app_name}</title>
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
  --raised: color-mix(in srgb, var(--text) 6%, var(--surface));
  --rule: color-mix(in srgb, var(--border) 82%, transparent);
}}
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
html, body {{
  height: 100%;
  overflow: hidden;
  background: var(--bg);
  color: var(--text);
  font-family: var(--font-ui);
  font-size: 12.5px;
  line-height: 1.45;
  -webkit-font-smoothing: antialiased;
}}
button, input {{ font-family: inherit; }}
{icon_motion_css}

.dt-shell {{
  display: flex;
  flex-direction: column;
  height: 100vh;
  background: var(--bg);
}}
@keyframes dtPaneFade {{
  from {{ opacity: 0; transform: translateY(3px); }}
  to {{ opacity: 1; transform: translateY(0); }}
}}
@media (prefers-reduced-motion: reduce) {{
  .dt-shell, .pane.active {{ animation: none; transition: none; }}
}}
.dt-bar {{
  height: 36px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 0 10px;
  background: var(--surface);
  border-bottom: 1px solid var(--rule);
}}
.dt-left, .dt-right {{
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
}}
.dt-tabs {{
  display: flex;
  align-items: stretch;
  gap: 2px;
  height: 36px;
  margin-left: 4px;
  overflow-x: auto;
  scrollbar-width: none;
  min-width: 0;
}}
.dt-tabs::-webkit-scrollbar {{ display: none; }}
.dt-tab {{
  appearance: none;
  border: 0;
  border-bottom: 2px solid transparent;
  background: transparent;
  color: var(--muted);
  padding: 0 11px;
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  white-space: nowrap;
  transition: color 140ms ease, border-color 140ms ease;
}}
.dt-tab:hover {{ color: var(--text); }}
.dt-tab.active {{
  color: var(--text);
  border-bottom-color: var(--accent);
}}
.dt-cnt {{
  font-family: var(--font-mono);
  font-variant-numeric: tabular-nums;
  font-size: 10.5px;
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--raised);
  color: var(--muted);
}}
.dt-cnt.err {{ color: var(--accent); }}
.dt-host {{
  font-size: 11.5px;
  color: var(--muted);
  max-width: 180px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  margin-right: 4px;
}}
.ibtn {{
  appearance: none;
  border: 1px solid transparent;
  background: transparent;
  color: var(--muted);
  height: 26px;
  min-width: 26px;
  padding: 0 6px;
  border-radius: 7px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  font-size: 11.5px;
  cursor: pointer;
  transition: background 120ms ease, color 120ms ease, border-color 120ms ease;
}}
.ibtn:hover {{
  background: var(--raised);
  color: var(--text);
  border-color: var(--rule);
}}
.ibtn.on {{
  background: var(--accent);
  color: var(--bg);
  border-color: var(--accent);
}}
.ibtn .ico {{ width: 14px; height: 14px; }}

.dt-body {{
  flex: 1;
  min-height: 0;
  position: relative;
}}
.pane {{
  display: none;
  height: 100%;
  min-height: 0;
}}
.pane.active {{
  display: flex;
  flex-direction: column;
  animation: dtPaneFade 135ms cubic-bezier(0.22, 1, 0.36, 1) both;
}}

/* Elements split layout */
.el-split {{
  display: grid;
  grid-template-columns: minmax(220px, 1.3fr) minmax(220px, 1fr);
  height: 100%;
  min-height: 0;
}}
@media (max-width: 640px) {{
  .el-split {{ grid-template-columns: 1fr; grid-template-rows: 1fr 1fr; }}
}}
.el-col {{
  display: flex;
  flex-direction: column;
  min-height: 0;
  border-right: 1px solid var(--rule);
}}
.el-col:last-child {{ border-right: 0; }}
.sub-bar {{
  height: 34px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 10px;
  border-bottom: 1px solid var(--rule);
  background: var(--bg);
}}
.in {{
  flex: 1;
  min-width: 0;
  height: 24px;
  padding: 0 10px;
  border-radius: 999px;
  border: 1px solid var(--rule);
  background: var(--surface);
  color: var(--text);
  font-size: 11.5px;
  outline: none;
  caret-color: var(--accent);
}}
.in:focus {{ border-color: var(--accent); }}
.scroll {{
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 8px 10px;
}}

/* DOM Tree */
.dom-row {{
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 2px 6px;
  border-radius: 6px;
  cursor: pointer;
  font-family: var(--font-mono);
  font-size: 11.5px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.dom-row:hover {{ background: var(--surface); }}
.dom-row.sel {{
  background: var(--surface);
  outline: 1px solid var(--accent);
}}
.dom-caret {{
  width: 12px;
  color: var(--muted);
  text-align: center;
  flex-shrink: 0;
  user-select: none;
}}
.tok-tag {{ color: var(--accent); font-weight: 500; }}
.tok-id {{ color: var(--text); font-weight: 600; }}
.tok-cls {{ color: var(--muted); }}
.tok-txt {{ color: var(--muted); opacity: 0.8; margin-left: 6px; }}

/* Clean 60/30/10 Concentric Box Model */
.box-wrap {{
  margin: 8px 0 12px;
  padding: 10px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--rule);
  font-family: var(--font-mono);
  font-variant-numeric: tabular-nums;
  font-size: 10.5px;
  color: var(--muted);
  text-align: center;
}}
.bm-layer {{
  position: relative;
  border: 1px solid var(--rule);
  border-radius: 7px;
  padding: 16px 24px;
  background: var(--bg);
}}
.bm-layer.pad {{ background: var(--surface); border-style: dashed; }}
.bm-core {{
  padding: 6px 10px;
  border-radius: 5px;
  background: var(--raised);
  border: 1px solid var(--accent);
  color: var(--text);
  font-weight: 600;
}}
.bm-lbl {{
  position: absolute;
  top: 2px;
  left: 6px;
  font-size: 9px;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  opacity: 0.7;
}}
.bm-t {{ position: absolute; top: 1px; left: 50%; transform: translateX(-50%); }}
.bm-b {{ position: absolute; bottom: 1px; left: 50%; transform: translateX(-50%); }}
.bm-l {{ position: absolute; left: 5px; top: 50%; transform: translateY(-50%); }}
.bm-r {{ position: absolute; right: 5px; top: 50%; transform: translateY(-50%); }}

.sec-h {{
  font-size: 11px;
  font-weight: 600;
  color: var(--muted);
  margin: 10px 0 6px;
  display: flex;
  justify-content: space-between;
}}
.prop-row {{
  display: flex;
  justify-content: space-between;
  gap: 10px;
  padding: 3px 0;
  border-bottom: 1px solid var(--rule);
  font-family: var(--font-mono);
  font-size: 11px;
}}
.prop-k {{ color: var(--muted); flex-shrink: 0; }}
.prop-v {{ color: var(--text); text-align: right; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }}

/* Console */
.pill {{
  appearance: none;
  border: 1px solid var(--rule);
  background: transparent;
  color: var(--muted);
  height: 22px;
  padding: 0 9px;
  border-radius: 999px;
  font-size: 11px;
  cursor: pointer;
}}
.pill.active, .pill:hover {{
  color: var(--text);
  border-color: var(--accent);
  background: var(--surface);
}}
.log-row {{
  padding: 5px 8px;
  margin-bottom: 4px;
  border-radius: 7px;
  background: var(--surface);
  border-left: 2px solid var(--rule);
  font-family: var(--font-mono);
  font-size: 11.5px;
  white-space: pre-wrap;
  word-break: break-word;
}}
.log-row.error {{ border-left-color: var(--accent); color: var(--text); }}
.log-row.warn {{ border-left-color: var(--muted); }}
.log-row.eval {{ border-left-color: var(--accent); background: var(--raised); }}
.repl {{
  height: 36px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 12px;
  border-top: 1px solid var(--rule);
  background: var(--surface);
}}
.repl-prompt {{ color: var(--accent); font-family: var(--font-mono); font-weight: 700; }}
.repl input {{
  flex: 1;
  background: transparent;
  border: 0;
  outline: 0;
  color: var(--text);
  font-family: var(--font-mono);
  font-size: 12px;
  caret-color: var(--accent);
}}

/* Network & Storage tables */
.tbl {{
  width: 100%;
  border-collapse: collapse;
  font-family: var(--font-mono);
  font-variant-numeric: tabular-nums;
  font-size: 11.5px;
}}
.tbl th {{
  text-align: left;
  padding: 6px 8px;
  color: var(--muted);
  font-weight: 500;
  border-bottom: 1px solid var(--rule);
  position: sticky;
  top: 0;
  background: var(--bg);
}}
.tbl td {{
  padding: 5px 8px;
  border-bottom: 1px solid var(--rule);
  max-width: 340px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}}
.tbl tr:hover td {{ background: var(--surface); }}
.st-bad {{ color: var(--accent); font-weight: 600; }}
.empty {{ color: var(--muted); padding: 18px 8px; font-size: 12px; }}

/* Web Studio tabs (Tech, SEO, Palette, Assets) — strict 60/30/10 */
.st-grid {{
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(195px, 1fr));
  gap: 8px;
}}
.st-card {{
  padding: 9px 11px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--rule);
  display: flex;
  flex-direction: column;
  gap: 4px;
}}
.st-card:hover {{ border-color: var(--border); }}
.st-card-hd {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}}
.st-title {{ font-size: 12.5px; font-weight: 600; color: var(--text); }}
.st-sub {{ font-size: 10.5px; color: var(--muted); font-family: var(--font-mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }}
.st-badge {{
  font-size: 9.5px;
  padding: 1px 6px;
  border-radius: 999px;
  border: 1px solid var(--rule);
  color: var(--muted);
  font-family: var(--font-mono);
}}
.st-badge.acc {{ border-color: var(--accent); color: var(--accent); }}
.seo-head {{
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 10px 12px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--rule);
  margin-bottom: 10px;
}}
.seo-score {{
  width: 44px;
  height: 44px;
  border-radius: 50%;
  border: 2px solid var(--accent);
  display: grid;
  place-items: center;
  font: 700 15px var(--font-mono);
  color: var(--text);
  flex-shrink: 0;
}}
.sw-grid {{
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(176px, 1fr));
  gap: 8px;
}}
.sw-card {{
  padding: 8px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--rule);
  display: flex;
  gap: 9px;
  align-items: center;
}}
.sw-chip {{
  width: 34px;
  height: 34px;
  border-radius: 8px;
  border: 1px solid var(--border);
  flex-shrink: 0;
}}
.sw-meta {{ min-width: 0; flex: 1; display: flex; flex-direction: column; gap: 2px; }}
.sw-actions {{ display: flex; gap: 4px; margin-top: 3px; flex-wrap: wrap; }}
.asset-grid {{
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(164px, 1fr));
  gap: 8px;
}}
.asset-card {{
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--rule);
  overflow: hidden;
  display: flex;
  flex-direction: column;
  position: relative;
}}
.asset-card.sel {{ border-color: var(--accent); }}
.asset-chk {{
  position: absolute;
  top: 6px;
  left: 6px;
  width: 16px;
  height: 16px;
  accent-color: var(--accent);
  cursor: pointer;
  z-index: 2;
}}
.asset-thumb {{
  height: 86px;
  background: var(--bg);
  display: grid;
  place-items: center;
  overflow: hidden;
  border-bottom: 1px solid var(--rule);
}}
.asset-thumb img {{ max-width: 100%; max-height: 100%; object-fit: contain; }}
.asset-body {{ padding: 7px 8px; display: flex; flex-direction: column; gap: 4px; }}

/* A11y, JSON Studio, Redirect Path, VisBug/WebDev Design cards — strict 60/30/10 */
.cwv-grid {{
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(110px, 1fr));
  gap: 6px;
  margin-bottom: 10px;
}}
.cwv-card {{
  padding: 7px 9px;
  border-radius: 9px;
  background: var(--surface);
  border: 1px solid var(--rule);
  display: flex;
  flex-direction: column;
  gap: 2px;
}}
.cwv-val {{ font: 700 13.5px var(--font-mono); color: var(--text); }}
.code-pre {{
  margin: 0;
  padding: 10px 12px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--rule);
  color: var(--text);
  font: 11.5px/1.5 var(--font-mono);
  white-space: pre-wrap;
  word-break: break-word;
  overflow: auto;
}}
.json-ta {{
  width: 100%;
  min-height: 84px;
  max-height: 180px;
  resize: vertical;
  padding: 8px 10px;
  border-radius: 9px;
  border: 1px solid var(--rule);
  background: var(--surface);
  color: var(--text);
  font: 11.5px/1.45 var(--font-mono);
  outline: none;
  margin-bottom: 8px;
}}
.json-ta:focus {{ border-color: var(--accent); }}
.hop-card {{
  padding: 9px 11px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--rule);
  margin-bottom: 7px;
  display: flex;
  flex-direction: column;
  gap: 4px;
}}
.tool-card {{
  padding: 10px 12px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--rule);
  display: flex;
  flex-direction: column;
  gap: 5px;
  cursor: pointer;
  text-align: left;
  color: var(--text);
  transition: border-color 140ms ease, background 140ms ease;
}}
.tool-card:hover, .tool-card.on {{
  border-color: var(--accent);
  background: var(--raised);
}}
.sel-btn {{
  appearance: none;
  border: 1px solid var(--rule);
  background: var(--bg);
  color: var(--accent);
  border-radius: 6px;
  padding: 1px 6px;
  font: 10.5px var(--font-mono);
  cursor: pointer;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}}
.sel-btn:hover {{ border-color: var(--accent); }}
</style>
</head>
<body>
<div class="dt-shell">
  <header class="dt-bar">
    <div class="dt-left">
      <button class="ibtn" id="btnPick" title="Pick element on page">{ico_pick}</button>
      <button class="pill" id="btnHoverInspect" title="Hover Inspector, Spacing & Font Finder (Ctrl+Shift+X)">Hover</button>
      <button class="pill" id="btnEyedrop" title="True Pixel Eyedropper (Ctrl+Shift+P)">Pick Color</button>
      <nav class="dt-tabs" role="tablist">
        <button class="dt-tab active" data-tab="elements">Elements</button>
        <button class="dt-tab" data-tab="console">Console <span class="dt-cnt" id="cntConsole">0</span></button>
        <button class="dt-tab" data-tab="network">Network <span class="dt-cnt" id="cntNet">0</span></button>
        <button class="dt-tab" data-tab="storage">Storage</button>
        <button class="dt-tab" data-tab="tech">Tech <span class="dt-cnt" id="cntTech">0</span></button>
        <button class="dt-tab" data-tab="seo">SEO</button>
        <button class="dt-tab" data-tab="a11y">A11y <span class="dt-cnt" id="cntA11y">0</span></button>
        <button class="dt-tab" data-tab="json">JSON</button>
        <button class="dt-tab" data-tab="redirects">Redirects</button>
        <button class="dt-tab" data-tab="design">Design</button>
        <button class="dt-tab" data-tab="palette">Palette</button>
        <button class="dt-tab" data-tab="assets">Assets <span class="dt-cnt" id="cntAssets">0</span></button>
      </nav>
    </div>
    <div class="dt-right">
      <span class="dt-host" id="hostLbl">Ready</span>
      <button class="ibtn" id="btnRefresh" title="Refresh snapshot">{ico_reload}</button>
      <button class="ibtn" id="btnDock" title="Switch Dock Bottom / Right">{ico_dock}</button>
      <button class="ibtn" id="btnClose" title="Close DevTools (F12)">{ico_close}</button>
    </div>
  </header>

  <div class="dt-body">
    <section class="pane active" id="pane-elements">
      <div class="el-split">
        <div class="el-col">
          <div class="sub-bar">
            <input class="in" id="domSearch" type="text" placeholder="Filter DOM tree (tag, #id, .class)" />
            <span class="dt-cnt" id="domCount">0</span>
          </div>
          <div class="scroll" id="domTree"></div>
        </div>
        <div class="el-col">
          <div class="sub-bar">
            <span id="selSelector" style="font-family:var(--font-mono);font-size:11.5px;color:var(--text);overflow:hidden;text-overflow:ellipsis;white-space:nowrap">Select an element</span>
          </div>
          <div class="scroll" id="elInspector">
            <div class="empty">Click any DOM node or use the element picker to inspect styles and box model.</div>
          </div>
        </div>
      </div>
    </section>

    <section class="pane" id="pane-console">
      <div class="sub-bar">
        <button class="pill active" data-log-f="all">All</button>
        <button class="pill" data-log-f="error">Errors</button>
        <button class="pill" data-log-f="warn">Warnings</button>
        <button class="pill" data-log-f="log">Logs</button>
        <span style="flex:1"></span>
        <button class="pill" id="btnClearConsole">Clear</button>
      </div>
      <div class="scroll" id="consoleList"></div>
      <div class="repl">
        <span class="repl-prompt">&gt;</span>
        <input id="replIn" type="text" autocomplete="off" spellcheck="false" placeholder="Evaluate JavaScript on active tab (Enter)" />
      </div>
    </section>

    <section class="pane" id="pane-network">
      <div class="sub-bar">
        <input class="in" id="netSearch" type="text" placeholder="Filter requests by URL, method, or status" />
        <span class="dt-cnt" id="shieldCnt">0 blocked</span>
      </div>
      <div class="scroll" style="padding:0">
        <table class="tbl">
          <thead><tr><th>Method</th><th>Status</th><th>Resource</th><th>Type</th><th>Time</th><th>Size</th></tr></thead>
          <tbody id="netBody"></tbody>
        </table>
      </div>
    </section>

    <section class="pane" id="pane-storage">
      <div class="sub-bar">
        <button class="pill active" data-st-tab="local">localStorage</button>
        <button class="pill" data-st-tab="session">sessionStorage</button>
        <button class="pill" data-st-tab="cookies">Cookies</button>
        <input class="in" id="stSearch" type="text" placeholder="Filter keys..." />
      </div>
      <div class="scroll" style="padding:0">
        <table class="tbl">
          <thead><tr><th>Key</th><th>Value</th><th style="width:68px"></th></tr></thead>
          <tbody id="stBody"></tbody>
        </table>
      </div>
    </section>

    <section class="pane" id="pane-tech">
      <div class="sub-bar">
        <span class="st-sub" id="techSummary">Zero-regex Rust website technology detector</span>
        <span style="flex:1"></span>
        <button class="pill" id="btnScanTech">Rescan</button>
      </div>
      <div class="scroll" id="techHost">
        <div class="empty">Open this tab on any website to detect frameworks, CSS libraries, CDNs, CMS, and services.</div>
      </div>
    </section>

    <section class="pane" id="pane-seo">
      <div class="sub-bar" style="flex-wrap:wrap;height:auto;min-height:34px;padding:4px 10px;gap:5px">
        <span class="st-sub" id="seoSummary">SERP pixels, JSON-LD schema, Core Web Vitals, keywords &amp; readability</span>
        <span style="flex:1"></span>
        <button class="pill" id="btnSeoRobots">Robots.txt</button>
        <button class="pill" id="btnSeoBrokenLinks">Check Links</button>
        <button class="pill" id="btnScanSeo">Rescan</button>
      </div>
      <div class="scroll" id="seoHost">
        <div class="empty">Open this tab to run an instant SEO Pro, Keyword &amp; Readability audit.</div>
      </div>
    </section>

    <section class="pane" id="pane-a11y">
      <div class="sub-bar" style="flex-wrap:wrap;height:auto;min-height:34px;padding:4px 10px;gap:5px">
        <span class="st-sub" id="a11ySummary">WCAG 2.2 AA/AAA + APCA perceptual contrast auditor</span>
        <span style="flex:1"></span>
        <button class="pill" id="btnA11yCopyMd">Copy MD</button>
        <button class="pill" id="btnA11yTabOrder" title="Toggle numbered SVG keyboard tab-order overlay">Tab Order</button>
        <button class="pill active" data-vision="none">Normal</button>
        <button class="pill" data-vision="protanopia">Protan</button>
        <button class="pill" data-vision="deuteranopia">Deutan</button>
        <button class="pill" data-vision="tritanopia">Tritan</button>
        <button class="pill" data-vision="achromatopsia">Mono</button>
        <button class="pill" data-vision="blur">Blur</button>
        <button class="pill" id="btnScanA11y">Rescan</button>
      </div>
      <div class="scroll" id="a11yHost">
        <div class="empty">Open this tab to run a WCAG 2.2 + APCA accessibility audit with landmark and tab-order mapping.</div>
      </div>
    </section>

    <section class="pane" id="pane-json">
      <div class="sub-bar" style="flex-wrap:wrap;height:auto;min-height:34px;padding:4px 10px;gap:5px">
        <button class="pill" id="btnJsonLoad">Load Page JSON</button>
        <input class="in" id="jsonPathIn" type="text" placeholder="JSONPath (e.g. $.items[*].name or $..email)" />
        <button class="pill active" id="btnJsonQuery">Run</button>
        <button class="pill active" data-json-v="tree">Tree</button>
        <button class="pill" data-json-v="graph">Graph</button>
        <button class="pill" data-json-v="table">Table</button>
        <button class="pill" data-json-v="ts">TypeScript</button>
        <button class="pill" data-json-v="rust">Rust</button>
        <button class="pill" data-json-v="schema">Schema</button>
        <button class="pill" id="btnJsonCopyOut">Copy</button>
      </div>
      <div class="scroll" id="jsonHost">
        <textarea class="json-ta" id="jsonRawIn" spellcheck="false" placeholder="Paste JSON here or click Load Page JSON..."></textarea>
        <div id="jsonOut"><div class="empty">Paste JSON or open any JSON API / page with JSON-LD to query with JSONPath, preview JWT/colors/URLs, flatten tables, or generate TS/Rust/JSON Schema.</div></div>
      </div>
    </section>

    <section class="pane" id="pane-redirects">
      <div class="sub-bar">
        <input class="in" id="redirUrlIn" type="text" placeholder="https://example.com (defaults to active tab URL)" />
        <button class="pill active" id="btnTraceRedir">Trace Path</button>
        <span class="st-badge" id="redirGradeBadge">—</span>
      </div>
      <div class="scroll" id="redirHost">
        <div class="empty">Open this tab to trace HTTP 301/302/307/308 hops, &lt;meta refresh&gt;, loops, and Security Headers (A+–F).</div>
      </div>
    </section>

    <section class="pane" id="pane-design">
      <div class="sub-bar">
        <span class="st-sub">VisBug Canvas + Web Developer Overlays + Link Highlighter</span>
        <span style="flex:1"></span>
        <button class="pill active" id="btnVisbugDock" style="border-color:var(--accent);color:var(--accent)">Toggle VisBug Dock</button>
        <button class="pill" id="btnDesignReset">Reset All</button>
      </div>
      <div class="scroll" id="designHost"></div>
    </section>

    <section class="pane" id="pane-palette">
      <div class="sub-bar">
        <span class="st-sub" id="palSummary">Page palette, CSS variables &amp; OKLCH eyedropper history</span>
        <span style="flex:1"></span>
        <button class="pill active" id="btnPalPick">Pick Pixel (Ctrl+Shift+P)</button>
        <button class="pill" id="btnScanPal">Rescan</button>
      </div>
      <div class="scroll" id="palHost">
        <div class="empty">Open this tab to extract page colors and CSS variables in HEX, RGB, HSL, and OKLCH.</div>
      </div>
    </section>

    <section class="pane" id="pane-assets">
      <div class="sub-bar" style="flex-wrap:wrap;height:auto;min-height:34px;padding:4px 10px;gap:5px">
        <button class="pill active" data-asset-f="all">All</button>
        <button class="pill" data-asset-f="png">PNG</button>
        <button class="pill" data-asset-f="jpg">JPG</button>
        <button class="pill" data-asset-f="webp">WebP</button>
        <button class="pill" data-asset-f="svg">SVG</button>
        <button class="pill" data-asset-f="avif">AVIF</button>
        <button class="pill" data-asset-f="gif">GIF</button>
        <span class="st-sub" style="margin-left:4px">Min:</span>
        <button class="pill active" data-asset-min="0">Any</button>
        <button class="pill" data-asset-min="64">&ge;64px</button>
        <button class="pill" data-asset-min="256">&ge;256px</button>
        <span style="flex:1"></span>
        <button class="pill" id="btnAssetsSelAll">Select All</button>
        <button class="pill active" id="btnAssetsSubfolder" title="Save bulk downloads into a per-site subfolder inside Downloads">Subfolder: On</button>
        <button class="pill active" id="btnAssetsBulk" style="border-color:var(--accent);color:var(--accent)">Download All</button>
        <span class="st-sub" id="assetsSummary">0 assets</span>
        <button class="pill" id="btnScanAssets">Rescan</button>
      </div>
      <div class="scroll" id="assetsHost">
        <div class="empty">Open this tab to list and download images, backgrounds, and inline SVGs.</div>
      </div>
    </section>
  </div>
</div>

<script>
(function(){{
  var INIT = {init_json};
  var SNAP = null;
  var ACTIVE_TAB = 'elements';
  var LOG_FILTER = 'all';
  var ST_TAB = 'local';
  var SELECTED_PATH = null;
  var COLLAPSED = Object.create(null);
  var EVAL_LOGS = [];
  var REPL_HIST = [];
  var REPL_IDX = -1;
  var STUDIO_TECH = null;
  var STUDIO_SEO = null;
  var STUDIO_A11Y = null;
  var STUDIO_JSON = null;
  var STUDIO_REDIRECTS = null;
  var STUDIO_PALETTE = null;
  var STUDIO_ASSETS = null;
  var PICKED_COLORS = [];
  var ASSET_FILTER = 'all';
  var ASSET_MIN_W = 0;
  var ASSET_SELECTED = Object.create(null);
  var ASSET_SUBFOLDER = true;
  var A11Y_TAB_ORDER = false;
  var JSON_VIEW = 'tree';
  var DESIGN_ACTIVE = Object.create(null);

  function copyClip(val, btn) {{
    send({{ op: 'devtools_copy_text', text: String(val || '') }});
    if (btn) {{
      var orig = btn.textContent;
      btn.textContent = 'Copied';
      setTimeout(function() {{ btn.textContent = orig; }}, 900);
    }}
  }}

  function send(msg) {{
    try {{
      window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.zenkoInternal &&
        window.webkit.messageHandlers.zenkoInternal.postMessage(msg);
    }} catch(_) {{}}
  }}
  function esc(s) {{
    return String(s || '').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');
  }}
  function fmtBytes(n) {{
    n = Number(n || 0);
    if (n <= 0) return '—';
    if (n >= 1048576) return (n / 1048576).toFixed(1) + ' MB';
    if (n >= 1024) return (n / 1024).toFixed(1) + ' KB';
    return n + ' B';
  }}

  function switchTab(id) {{
    ACTIVE_TAB = id;
    document.querySelectorAll('.dt-tab').forEach(function(b) {{
      b.classList.toggle('active', b.dataset.tab === id);
    }});
    document.querySelectorAll('.pane').forEach(function(p) {{
      p.classList.toggle('active', p.id === 'pane-' + id);
    }});
    if (id === 'tech' || id === 'seo' || id === 'a11y' || id === 'palette' || id === 'assets') {{
      send({{ op: 'devtools_studio_scan', kind: id }});
    }} else if (id === 'json') {{
      var ta = document.getElementById('jsonRawIn');
      if (ta && !ta.value.trim()) {{
        send({{ op: 'devtools_studio_scan', kind: 'json' }});
      }}
    }} else if (id === 'redirects') {{
      var uIn = document.getElementById('redirUrlIn');
      if (uIn && !uIn.value.trim() && SNAP && SNAP.url) uIn.value = SNAP.url;
      send({{ op: 'devtools_trace_redirects', url: (uIn && uIn.value.trim()) || (SNAP && SNAP.url) || '' }});
    }} else if (id === 'design') {{
      renderDesign();
    }}
  }}

  function renderTech() {{
    var host = document.getElementById('techHost');
    var sum = document.getElementById('techSummary');
    var badge = document.getElementById('cntTech');
    if (!STUDIO_TECH) {{
      host.textContent = '';
      var em = document.createElement('div'); em.className = 'empty'; em.textContent = 'Scanning website technologies & HTTP headers...';
      host.appendChild(em); return;
    }}
    var items = STUDIO_TECH.technologies || [];
    var sec = STUDIO_TECH.security_headers || null;
    badge.textContent = String(items.length);
    sum.textContent = items.length + ' detected' + (sec && sec.grade ? (' · Security Headers ' + sec.grade + ' (' + sec.score + '/100)') : '') + ' · ' + (STUDIO_TECH.url || 'active page');
    host.textContent = '';
    if (sec && sec.grade) {{
      var sh = document.createElement('div'); sh.className = 'seo-head';
      var sc = document.createElement('div'); sc.className = 'seo-score'; sc.textContent = sec.grade;
      var sm = document.createElement('div'); sm.style.flex = '1'; sm.style.minWidth = '0';
      var st = document.createElement('div'); st.className = 'st-title'; st.textContent = 'Tech Stack v2 + HTTP Security Headers (' + sec.score + '/100)';
      var presentNames = (sec.checks || []).filter(function(c) {{ return c.present; }}).map(function(c) {{ return c.header; }});
      var ss = document.createElement('div'); ss.className = 'st-sub'; ss.textContent = presentNames.length ? ('Present: ' + presentNames.join(', ')) : 'No HTTP security headers detected (or non-HTTP page)';
      sm.appendChild(st); sm.appendChild(ss); sh.appendChild(sc); sh.appendChild(sm); host.appendChild(sh);
    }}
    if (!items.length) {{
      var em2 = document.createElement('div'); em2.className = 'empty'; em2.textContent = 'No known frameworks or services matched on this page.';
      host.appendChild(em2); return;
    }}
    var grid = document.createElement('div'); grid.className = 'st-grid';
    items.forEach(function(t) {{
      var card = document.createElement('div'); card.className = 'st-card';
      var hd = document.createElement('div'); hd.className = 'st-card-hd';
      var nm = document.createElement('span'); nm.className = 'st-title'; nm.textContent = t.name + (t.version ? (' ' + t.version) : '');
      var isHigh = t.confidence === 'high' || Number(t.confidence || 0) >= 90;
      var bg = document.createElement('span'); bg.className = 'st-badge' + (isHigh ? ' acc' : ''); bg.textContent = t.category;
      hd.appendChild(nm); hd.appendChild(bg);
      var evTxt = Array.isArray(t.evidence) ? t.evidence.join(' · ') : (t.evidence || String(t.confidence || ''));
      var ev = document.createElement('span'); ev.className = 'st-sub'; ev.textContent = evTxt; ev.title = evTxt;
      card.appendChild(hd); card.appendChild(ev);
      grid.appendChild(card);
    }});
    host.appendChild(grid);
  }}

  function renderSeo() {{
    var host = document.getElementById('seoHost');
    var sum = document.getElementById('seoSummary');
    if (!STUDIO_SEO) {{
      host.textContent = '';
      var em = document.createElement('div'); em.className = 'empty'; em.textContent = 'Auditing SEO Pro, keywords & readability...';
      host.appendChild(em); return;
    }}
    var s = STUDIO_SEO;
    var serp = s.serp_preview || null;
    var kw = s.keywords || null;
    var cwv = s.cwv || null;
    var idx = s.indexability || null;
    sum.textContent = 'Score ' + s.score + '/100' + (idx ? (' · ' + idx.status) : '') + ' · ' + s.word_count + ' words'
      + (kw ? (' · Readability ' + kw.flesch_reading_ease + ' (' + kw.readability_label + ') · ' + kw.reading_time_mins + 'm read') : '')
      + ' · ' + s.images_total + ' imgs';
    host.textContent = '';

    var hd = document.createElement('div'); hd.className = 'seo-head';
    var sc = document.createElement('div'); sc.className = 'seo-score'; sc.textContent = String(s.score);
    var meta = document.createElement('div'); meta.style.minWidth = '0'; meta.style.flex = '1';
    var ttRow = document.createElement('div'); ttRow.className = 'st-card-hd';
    var tt = document.createElement('div'); tt.className = 'st-title'; tt.textContent = s.title || '(Missing <title>)';
    ttRow.appendChild(tt);
    if (idx) {{
      var ib = document.createElement('span'); ib.className = 'st-badge' + (idx.indexable ? '' : ' acc');
      ib.textContent = idx.status;
      ttRow.appendChild(ib);
    }}
    var ds = document.createElement('div'); ds.className = 'st-sub'; ds.style.whiteSpace = 'normal'; ds.textContent = s.description || '(Missing meta description)';
    var lnTxt = 'Title ' + s.title_len + ' ch' + (serp ? (' (' + serp.title_px + '/580px' + (serp.title_truncated ? ' TRUNC' : '') + ')') : '')
      + ' · Desc ' + s.description_len + ' ch' + (serp ? (' (' + serp.description_px + '/920px' + (serp.description_truncated ? ' TRUNC' : '') + ')') : '')
      + ' · H1: ' + s.h1_count + ' · Lang: ' + (s.lang || '—');
    var ln = document.createElement('div'); ln.className = 'st-sub'; ln.textContent = lnTxt;
    meta.appendChild(ttRow); meta.appendChild(ds); meta.appendChild(ln);
    hd.appendChild(sc); hd.appendChild(meta);
    host.appendChild(hd);

    if (s._robots) {{
      var rb = s._robots;
      var rc = document.createElement('div'); rc.className = 'hop-card';
      var rt = document.createElement('div'); rt.className = 'st-card-hd';
      var rTitle = document.createElement('span'); rTitle.className = 'st-title'; rTitle.textContent = 'robots.txt (' + rb.target_path + ')';
      var rBadge = document.createElement('span'); rBadge.className = 'st-badge' + (rb.allowed ? '' : ' acc'); rBadge.textContent = rb.allowed ? 'Allowed' : 'Disallowed';
      rt.appendChild(rTitle); rt.appendChild(rBadge);
      var rSub = document.createElement('div'); rSub.className = 'st-sub'; rSub.textContent = rb.matched_rule + (rb.sitemaps && rb.sitemaps.length ? (' · ' + rb.sitemaps.length + ' sitemap(s): ' + rb.sitemaps.join(', ')) : '');
      rc.appendChild(rt); rc.appendChild(rSub); host.appendChild(rc);
    }}
    if (s._broken) {{
      var bl = s._broken;
      var bc = document.createElement('div'); bc.className = 'hop-card';
      var bt = document.createElement('div'); bt.className = 'st-card-hd';
      var bTitle = document.createElement('span'); bTitle.className = 'st-title'; bTitle.textContent = 'Page Link Health (' + bl.checked + ' checked)';
      var bBadge = document.createElement('span'); bBadge.className = 'st-badge' + (bl.broken > 0 ? ' acc' : ''); bBadge.textContent = bl.broken + ' broken · ' + bl.redirects + ' redirect · ' + bl.ok + ' ok';
      bt.appendChild(bTitle); bt.appendChild(bBadge); bc.appendChild(bt);
      (bl.items || []).filter(function(x) {{ return x.status === 0 || x.status >= 400; }}).slice(0, 12).forEach(function(bad) {{
        var row = document.createElement('div'); row.className = 'log-row error';
        row.textContent = '[' + (bad.status || 'ERR') + '] ' + bad.url;
        bc.appendChild(row);
      }});
      host.appendChild(bc);
    }}

    if (cwv) {{
      var cg = document.createElement('div'); cg.className = 'cwv-grid';
      [
        ['TTFB', cwv.ttfb_ms !== null && cwv.ttfb_ms !== undefined ? (cwv.ttfb_ms + ' ms') : '—', cwv.ttfb_rating],
        ['FCP', cwv.fcp_ms !== null && cwv.fcp_ms !== undefined ? (cwv.fcp_ms + ' ms') : '—', cwv.fcp_rating],
        ['LCP', cwv.lcp_ms !== null && cwv.lcp_ms !== undefined ? (cwv.lcp_ms + ' ms') : '—', cwv.lcp_rating],
        ['CLS', cwv.cls !== null && cwv.cls !== undefined ? String(cwv.cls) : '—', cwv.cls_rating]
      ].forEach(function(item) {{
        var c = document.createElement('div'); c.className = 'cwv-card';
        var r1 = document.createElement('div'); r1.className = 'st-card-hd';
        var k = document.createElement('span'); k.className = 'st-sub'; k.textContent = item[0];
        var b = document.createElement('span'); b.className = 'st-badge' + (item[2] === 'poor' ? ' acc' : ''); b.textContent = item[2] || 'n/a';
        r1.appendChild(k); r1.appendChild(b);
        var v = document.createElement('div'); v.className = 'cwv-val'; v.textContent = item[1];
        c.appendChild(r1); c.appendChild(v); cg.appendChild(c);
      }});
      host.appendChild(cg);
    }}

    var issues = s.issues || [];
    if (issues.length) {{
      var ih = document.createElement('div'); ih.className = 'sec-h'; ih.textContent = 'Audit findings (' + issues.length + ')';
      host.appendChild(ih);
      issues.forEach(function(it) {{
        var row = document.createElement('div'); row.className = 'log-row ' + (it.severity === 'error' ? 'error' : 'warn');
        row.textContent = '[' + String(it.severity || 'info').toUpperCase() + '] ' + it.message;
        host.appendChild(row);
      }});
    }}

    var schemas = s.schemas || [];
    if (schemas.length) {{
      var schH = document.createElement('div'); schH.className = 'sec-h'; schH.textContent = 'Structured Data / JSON-LD (' + schemas.length + ')';
      host.appendChild(schH);
      var schG = document.createElement('div'); schG.className = 'st-grid';
      schemas.forEach(function(scItem) {{
        var c = document.createElement('div'); c.className = 'st-card';
        var r1 = document.createElement('div'); r1.className = 'st-card-hd';
        var nm = document.createElement('span'); nm.className = 'st-title'; nm.textContent = scItem.schema_type;
        var bd = document.createElement('span'); bd.className = 'st-badge' + (scItem.valid ? '' : ' acc'); bd.textContent = scItem.valid ? 'Valid' : 'Missing Props';
        r1.appendChild(nm); r1.appendChild(bd);
        var sb = document.createElement('span'); sb.className = 'st-sub';
        sb.textContent = scItem.valid ? (scItem.properties_count + ' properties · ' + scItem.format) : ('Missing: ' + (scItem.missing_required || []).join(', '));
        c.appendChild(r1); c.appendChild(sb); schG.appendChild(c);
      }});
      host.appendChild(schG);
    }}

    if (kw && ((kw.unigrams && kw.unigrams.length) || (kw.bigrams && kw.bigrams.length))) {{
      var kh = document.createElement('div'); kh.className = 'sec-h';
      kh.textContent = 'Keywords & Readability · Flesch ' + kw.flesch_reading_ease + ' · Grade ' + kw.flesch_kincaid_grade;
      host.appendChild(kh);
      var kTbl = document.createElement('table'); kTbl.className = 'tbl';
      kTbl.innerHTML = '<thead><tr><th>Phrase</th><th>N</th><th>Count</th><th>Density</th><th>Signals</th></tr></thead>';
      var kBody = document.createElement('tbody');
      var topKws = (kw.bigrams || []).slice(0, 6).concat((kw.unigrams || []).slice(0, 6)).concat((kw.trigrams || []).slice(0, 3));
      topKws.forEach(function(kp) {{
        var tr = document.createElement('tr');
        var sigs = [];
        if (kp.in_title) sigs.push('Title');
        if (kp.in_h1) sigs.push('H1');
        if (kp.in_url) sigs.push('URL');
        [kp.phrase, kp.ngram + '-gram', String(kp.count), kp.density_pct + '%', sigs.join(' · ') || '—'].forEach(function(val) {{
          var td = document.createElement('td'); td.textContent = val; tr.appendChild(td);
        }});
        kBody.appendChild(tr);
      }});
      kTbl.appendChild(kBody);
      host.appendChild(kTbl);
    }}

    var mh = document.createElement('div'); mh.className = 'sec-h'; mh.textContent = 'Core tags & links';
    host.appendChild(mh);
    var ls = s.link_stats || {{}};
    [
      ['Canonical', s.canonical || '—'],
      ['Robots', s.robots || 'index, follow (default)'],
      ['Viewport', s.viewport || '—'],
      ['Meta Refresh', s.meta_refresh || 'None'],
      ['Hreflang', ((s.hreflangs || []).map(function(h) {{ return h.lang; }}).join(', ')) || 'None'],
      ['Images', s.images_total + ' total (' + s.images_missing_alt + ' missing alt)'],
      ['Links', s.links_internal + ' internal · ' + s.links_external + ' external · ' + s.links_nofollow + ' nofollow'
        + (ls.sponsored ? (' · ' + ls.sponsored + ' sponsored') : '') + (ls.ugc ? (' · ' + ls.ugc + ' ugc') : '')]
    ].forEach(function(pair) {{
      var r = document.createElement('div'); r.className = 'prop-row';
      var k = document.createElement('span'); k.className = 'prop-k'; k.textContent = pair[0];
      var v = document.createElement('span'); v.className = 'prop-v'; v.textContent = pair[1]; v.title = pair[1];
      r.appendChild(k); r.appendChild(v); host.appendChild(r);
    }});

    var paa = s.people_also_ask || [];
    if (paa.length) {{
      var ph = document.createElement('div'); ph.className = 'sec-h'; ph.textContent = 'People Also Ask (' + paa.length + ')';
      host.appendChild(ph);
      paa.forEach(function(qTxt) {{
        var r = document.createElement('div'); r.className = 'log-row'; r.textContent = qTxt; host.appendChild(r);
      }});
    }}

    var ogEntries = Object.keys(s.og || {{}}).concat(Object.keys(s.twitter || {{}}));
    if (ogEntries.length) {{
      var oh = document.createElement('div'); oh.className = 'sec-h'; oh.textContent = 'Open Graph & Twitter Cards';
      host.appendChild(oh);
      Object.keys(s.og || {{}}).forEach(function(k) {{
        var r = document.createElement('div'); r.className = 'prop-row';
        var pk = document.createElement('span'); pk.className = 'prop-k'; pk.textContent = k;
        var pv = document.createElement('span'); pv.className = 'prop-v'; pv.textContent = s.og[k]; pv.title = s.og[k];
        r.appendChild(pk); r.appendChild(pv); host.appendChild(r);
      }});
      Object.keys(s.twitter || {{}}).forEach(function(k) {{
        var r = document.createElement('div'); r.className = 'prop-row';
        var pk = document.createElement('span'); pk.className = 'prop-k'; pk.textContent = k;
        var pv = document.createElement('span'); pv.className = 'prop-v'; pv.textContent = s.twitter[k]; pv.title = s.twitter[k];
        r.appendChild(pk); r.appendChild(pv); host.appendChild(r);
      }});
    }}

    var hs = s.headings || [];
    if (hs.length) {{
      var hh = document.createElement('div'); hh.className = 'sec-h'; hh.textContent = 'Heading outline (' + hs.length + ')';
      host.appendChild(hh);
      hs.forEach(function(h) {{
        var r = document.createElement('div'); r.className = 'prop-row'; r.style.paddingLeft = ((h.level - 1) * 12) + 'px';
        var pk = document.createElement('span'); pk.className = 'st-badge' + (h.level === 1 ? ' acc' : ''); pk.textContent = 'H' + h.level;
        var pv = document.createElement('span'); pv.className = 'prop-v'; pv.textContent = h.text; pv.title = h.text;
        r.appendChild(pk); r.appendChild(pv); host.appendChild(r);
      }});
    }}
  }}

  function renderA11y() {{
    var host = document.getElementById('a11yHost');
    var sum = document.getElementById('a11ySummary');
    var badge = document.getElementById('cntA11y');
    if (!STUDIO_A11Y) {{
      host.textContent = '';
      var em = document.createElement('div'); em.className = 'empty'; em.textContent = 'Running WCAG 2.2 + APCA accessibility audit...';
      host.appendChild(em); return;
    }}
    var a = STUDIO_A11Y;
    var vs = a.violations || [];
    var nr = a.needs_review || [];
    badge.textContent = String(vs.length);
    badge.classList.toggle('err', vs.length > 0);
    sum.textContent = 'Score ' + a.score + '/100 · ' + vs.length + ' violations (' + a.critical_count + ' crit, ' + a.serious_count + ' serious) · ' + a.passed_rules + ' passed';
    host.textContent = '';

    var hd = document.createElement('div'); hd.className = 'seo-head';
    var sc = document.createElement('div'); sc.className = 'seo-score'; sc.textContent = String(a.score);
    var meta = document.createElement('div'); meta.style.flex = '1'; meta.style.minWidth = '0';
    var tt = document.createElement('div'); tt.className = 'st-title';
    tt.textContent = vs.length === 0 ? 'Zero automated WCAG 2.2 / APCA violations' : (vs.length + ' Accessibility Violation' + (vs.length === 1 ? '' : 's') + ' Found');
    var sb = document.createElement('div'); sb.className = 'st-sub';
    sb.textContent = 'Critical ' + a.critical_count + ' · Serious ' + a.serious_count + ' · Moderate ' + a.moderate_count + ' · Minor ' + a.minor_count + ' · Landmarks ' + (a.landmarks || []).length + ' · Tab stops ' + (a.tab_stops || []).length;
    meta.appendChild(tt); meta.appendChild(sb); hd.appendChild(sc); hd.appendChild(meta); host.appendChild(hd);

    function appendFindingList(titleText, list, isViolation) {{
      if (!list.length) return;
      var sh = document.createElement('div'); sh.className = 'sec-h'; sh.textContent = titleText + ' (' + list.length + ')';
      host.appendChild(sh);
      list.forEach(function(f) {{
        var card = document.createElement('div'); card.className = 'hop-card';
        var top = document.createElement('div'); top.className = 'st-card-hd';
        var rName = document.createElement('span'); rName.className = 'st-title'; rName.textContent = f.rule_id + ' · ' + f.wcag;
        var imp = document.createElement('span'); imp.className = 'st-badge' + (isViolation && (f.impact === 'critical' || f.impact === 'serious') ? ' acc' : '');
        imp.textContent = String(f.impact || 'info').toUpperCase();
        top.appendChild(rName); top.appendChild(imp);
        var msg = document.createElement('div'); msg.className = 'st-sub'; msg.style.whiteSpace = 'normal'; msg.style.color = 'var(--text)'; msg.textContent = f.message;
        var row = document.createElement('div'); row.className = 'sw-actions';
        if (f.selector) {{
          var sbtn = document.createElement('button'); sbtn.className = 'sel-btn'; sbtn.textContent = f.selector; sbtn.title = 'Click to highlight element on page';
          sbtn.addEventListener('click', function() {{ send({{ op: 'devtools_highlight_selector', selector: f.selector }}); }});
          row.appendChild(sbtn);
        }}
        card.appendChild(top); card.appendChild(msg);
        if (f.suggestion) {{
          var sg = document.createElement('div'); sg.className = 'st-sub'; sg.style.whiteSpace = 'normal'; sg.textContent = 'Fix: ' + f.suggestion;
          card.appendChild(sg);
          var hxIdx = f.suggestion.indexOf('`#');
          if (hxIdx >= 0) {{
            var hxVal = f.suggestion.slice(hxIdx + 1, hxIdx + 8);
            var hbtn = document.createElement('button'); hbtn.className = 'pill'; hbtn.textContent = 'Copy ' + hxVal;
            hbtn.addEventListener('click', function() {{ copyClip(hxVal, hbtn); }});
            row.appendChild(hbtn);
          }}
        }}
        card.appendChild(row);
        host.appendChild(card);
      }});
    }}

    appendFindingList('Violations', vs, true);
    appendFindingList('Needs Manual Review', nr, false);

    var lms = a.landmarks || [];
    if (lms.length) {{
      var lh = document.createElement('div'); lh.className = 'sec-h'; lh.textContent = 'ARIA Landmarks (' + lms.length + ')';
      host.appendChild(lh);
      var lrow = document.createElement('div'); lrow.className = 'sw-actions';
      lms.forEach(function(lm) {{
        var b = document.createElement('button'); b.className = 'pill';
        b.textContent = lm.role + (lm.label ? (' · ' + lm.label) : '');
        b.addEventListener('click', function() {{ send({{ op: 'devtools_highlight_selector', selector: lm.selector }}); }});
        lrow.appendChild(b);
      }});
      host.appendChild(lrow);
    }}
  }}

  function renderJsonStudio() {{
    var out = document.getElementById('jsonOut');
    if (!STUDIO_JSON) return;
    out.textContent = '';
    if (STUDIO_JSON.error) {{
      var er = document.createElement('div'); er.className = 'log-row error'; er.textContent = STUDIO_JSON.error;
      out.appendChild(er); return;
    }}
    var hints = STUDIO_JSON.semantic_hints || [];
    if (hints.length) {{
      var hh = document.createElement('div'); hh.className = 'sec-h'; hh.textContent = 'Smart Semantic Detections (' + hints.length + ')';
      out.appendChild(hh);
      var hrow = document.createElement('div'); hrow.className = 'sw-actions'; hrow.style.marginBottom = '8px';
      hints.slice(0, 12).forEach(function(h) {{
        var kind = (h.hint && h.hint.kind) || 'value';
        var b = document.createElement('button'); b.className = 'pill';
        b.textContent = kind.toUpperCase() + ' · ' + h.path;
        b.title = (h.hint && h.hint.payload) ? h.hint.payload : h.value;
        b.addEventListener('click', function() {{ copyClip(h.hint && h.hint.payload ? h.hint.payload : h.value, b); }});
        hrow.appendChild(b);
      }});
      out.appendChild(hrow);
    }}

    var matches = STUDIO_JSON.matches;
    if (Array.isArray(matches)) {{
      var mh = document.createElement('div'); mh.className = 'sec-h'; mh.textContent = 'JSONPath Matches (' + matches.length + ')';
      out.appendChild(mh);
      if (!matches.length) {{
        var em = document.createElement('div'); em.className = 'empty'; em.textContent = 'No nodes matched that JSONPath expression.';
        out.appendChild(em);
      }} else {{
        matches.slice(0, 80).forEach(function(m) {{
          var r = document.createElement('div'); r.className = 'prop-row';
          var pk = document.createElement('span'); pk.className = 'prop-k'; pk.textContent = m.path;
          var pv = document.createElement('span'); pv.className = 'prop-v';
          var vs = typeof m.value === 'string' ? m.value : JSON.stringify(m.value);
          pv.textContent = vs; pv.title = vs;
          r.appendChild(pk); r.appendChild(pv); out.appendChild(r);
        }});
      }}
    }}

    var cg = STUDIO_JSON.codegen || {{}};
    if (JSON_VIEW === 'graph') {{
      var box = document.createElement('div');
      box.style.cssText = 'overflow:auto;border:1px solid var(--rule);border-radius:10px;background:var(--bg);padding:6px';
      if (STUDIO_JSON.graph_svg) {{
        var img = document.createElement('img');
        img.alt = 'JSON Node Graph';
        img.style.cssText = 'display:block;max-width:none;';
        try {{
          img.src = 'data:image/svg+xml;base64,' + btoa(unescape(encodeURIComponent(STUDIO_JSON.graph_svg)));
        }} catch(_) {{}}
        box.appendChild(img);
      }} else {{
        var emG = document.createElement('div'); emG.className = 'empty'; emG.textContent = 'No graph generated.';
        box.appendChild(emG);
      }}
      out.appendChild(box);
    }} else if (JSON_VIEW === 'ts' || JSON_VIEW === 'rust' || JSON_VIEW === 'schema') {{
      var pre = document.createElement('pre'); pre.className = 'code-pre';
      pre.textContent = JSON_VIEW === 'ts' ? (cg.typescript || '// Empty')
        : JSON_VIEW === 'rust' ? (cg.rust || '// Empty')
        : JSON.stringify(cg.json_schema || {{}}, null, 2);
      out.appendChild(pre);
    }} else if (JSON_VIEW === 'table') {{
      var tblData = STUDIO_JSON.table;
      if (!tblData || !(tblData.rows || []).length) {{
        var em2 = document.createElement('div'); em2.className = 'empty'; em2.textContent = 'No array of objects found to flatten into a table.';
        out.appendChild(em2);
      }} else {{
        var tbl = document.createElement('table'); tbl.className = 'tbl';
        var thead = document.createElement('thead'); var htr = document.createElement('tr');
        (tblData.columns || []).forEach(function(c) {{ var th = document.createElement('th'); th.textContent = c; htr.appendChild(th); }});
        thead.appendChild(htr); tbl.appendChild(thead);
        var tb = document.createElement('tbody');
        (tblData.rows || []).forEach(function(row) {{
          var tr = document.createElement('tr');
          row.forEach(function(cell) {{ var td = document.createElement('td'); td.textContent = cell; td.title = cell; tr.appendChild(td); }});
          tb.appendChild(tr);
        }});
        tbl.appendChild(tb); out.appendChild(tbl);
      }}
    }} else {{
      var pre2 = document.createElement('pre'); pre2.className = 'code-pre';
      pre2.textContent = STUDIO_JSON.pretty || '';
      out.appendChild(pre2);
    }}
  }}

  function renderRedirects() {{
    var host = document.getElementById('redirHost');
    var badge = document.getElementById('redirGradeBadge');
    if (!STUDIO_REDIRECTS) {{
      host.textContent = '';
      var em = document.createElement('div'); em.className = 'empty'; em.textContent = 'Tracing HTTP redirect chain & security headers...';
      host.appendChild(em); return;
    }}
    var r = STUDIO_REDIRECTS;
    var sec = r.security_headers || {{ grade: '—', score: 0, checks: [] }};
    badge.textContent = 'Headers ' + sec.grade;
    badge.className = 'st-badge' + (sec.score >= 85 ? '' : ' acc');
    host.textContent = '';

    var hd = document.createElement('div'); hd.className = 'seo-head';
    var sc = document.createElement('div'); sc.className = 'seo-score'; sc.textContent = String(r.final_status || '—');
    var meta = document.createElement('div'); meta.style.flex = '1'; meta.style.minWidth = '0';
    var tt = document.createElement('div'); tt.className = 'st-title'; tt.textContent = r.total_hops + ' hop' + (r.total_hops === 1 ? '' : 's') + ' · Security Grade ' + sec.grade + ' (' + sec.score + '/100)';
    var sb = document.createElement('div'); sb.className = 'st-sub'; sb.textContent = r.final_url || r.start_url; sb.title = r.final_url || '';
    meta.appendChild(tt); meta.appendChild(sb); hd.appendChild(sc); hd.appendChild(meta); host.appendChild(hd);

    (r.warnings || []).forEach(function(w) {{
      var row = document.createElement('div'); row.className = 'log-row warn'; row.textContent = w; host.appendChild(row);
    }});

    var hh = document.createElement('div'); hh.className = 'sec-h'; hh.textContent = 'Redirect Path Timeline';
    host.appendChild(hh);
    (r.hops || []).forEach(function(h) {{
      var card = document.createElement('div'); card.className = 'hop-card';
      var top = document.createElement('div'); top.className = 'st-card-hd';
      var st = document.createElement('span'); st.className = 'st-title'; st.textContent = '#' + h.index + ' · HTTP ' + h.status + ' (' + h.hop_kind + ')';
      var bd = document.createElement('span'); bd.className = 'st-badge' + (h.status >= 300 || h.status === 0 ? ' acc' : ''); bd.textContent = String(h.status || 'ERR');
      top.appendChild(st); top.appendChild(bd);
      var u = document.createElement('div'); u.className = 'st-sub'; u.style.color = 'var(--text)'; u.textContent = h.url; u.title = h.url;
      card.appendChild(top); card.appendChild(u);
      if (h.location) {{
        var loc = document.createElement('div'); loc.className = 'st-sub'; loc.textContent = '→ Location: ' + h.location; loc.title = h.location;
        card.appendChild(loc);
      }}
      host.appendChild(card);
    }});

    var sh = document.createElement('div'); sh.className = 'sec-h'; sh.textContent = 'Final Response Security Headers (' + sec.grade + ')';
    host.appendChild(sh);
    (sec.checks || []).forEach(function(c) {{
      var rRow = document.createElement('div'); rRow.className = 'prop-row';
      var pk = document.createElement('span'); pk.className = 'prop-k'; pk.textContent = (c.present ? '✓ ' : '✗ ') + c.header;
      var pv = document.createElement('span'); pv.className = 'prop-v'; pv.textContent = c.present ? c.value : ('Missing — ' + c.note); pv.title = pv.textContent;
      rRow.appendChild(pk); rRow.appendChild(pv); host.appendChild(rRow);
    }});
  }}

  function renderDesign() {{
    var host = document.getElementById('designHost');
    if (!host) return;
    host.textContent = '';
    var tools = [
      ['visbug_toggle', 'VisBug Canvas Dock', 'Floating Guides distance rulers, Inspect, arrow-key Spacing nudger, Move, Live Edit Text, Flex/Grid, Undo & Copy CSS'],
      ['disable_css', 'Disable All CSS', 'Strip stylesheets to inspect raw semantic HTML reading order and heading flow'],
      ['disable_images', 'Disable Images (Show Alt)', 'Hide images and reveal inline [IMG: alt] badges to verify text-only accessibility'],
      ['reload_css', 'Hot-Reload CSS', 'Cache-bust and reload all page stylesheets without reloading the full page'],
      ['outline_headings', 'Outline Headings (H1–H6)', 'Pin scroll-locked H1–H6 badges and highlight document heading hierarchy'],
      ['outline_blocks', 'Outline Layout Blocks', 'Reveal div, section, nav, main, header, footer, and container bounds'],
      ['show_ids_classes', 'Show IDs & Classes', 'Display #id and .class pills directly over matching DOM elements'],
      ['show_form_details', 'Show Form Details', 'Reveal form method/action and input name/type badges (masks secrets)'],
      ['image_alt_overlay', 'Image Alt & Sizes', 'Highlight images missing alt text and show intrinsic W×H dimensions'],
      ['highlight_links', 'Highlight SEO Links', 'Color-code Internal, External, nofollow, sponsored, and UGC anchor links'],
      ['fill_dummy_forms', 'Fill Safe Dummy Forms', 'Populate text/email/number inputs for QA testing (never touches password/vault fields)']
    ];
    var grid = document.createElement('div'); grid.className = 'st-grid';
    tools.forEach(function(t) {{
      var btn = document.createElement('button'); btn.type = 'button';
      btn.className = 'tool-card' + (DESIGN_ACTIVE[t[0]] ? ' on' : '');
      var hd = document.createElement('div'); hd.className = 'st-card-hd';
      var nm = document.createElement('span'); nm.className = 'st-title'; nm.textContent = t[1];
      var st = document.createElement('span'); st.className = 'st-badge' + (DESIGN_ACTIVE[t[0]] ? ' acc' : ''); st.textContent = DESIGN_ACTIVE[t[0]] ? 'Active' : 'Run';
      hd.appendChild(nm); hd.appendChild(st);
      var ds = document.createElement('div'); ds.className = 'st-sub'; ds.style.whiteSpace = 'normal'; ds.textContent = t[2];
      btn.appendChild(hd); btn.appendChild(ds);
      btn.addEventListener('click', function() {{
        send({{ op: 'devtools_canvas_tool', action: t[0] }});
        if (t[0] !== 'fill_dummy_forms') {{
          DESIGN_ACTIVE[t[0]] = !DESIGN_ACTIVE[t[0]];
          renderDesign();
        }}
      }});
      grid.appendChild(btn);
    }});
    host.appendChild(grid);
  }}

  function appendSwatchCard(grid, col, labelText) {{
    var card = document.createElement('div'); card.className = 'sw-card';
    var chip = document.createElement('div'); chip.className = 'sw-chip'; chip.style.background = col.hex;
    var meta = document.createElement('div'); meta.className = 'sw-meta';
    var t1 = document.createElement('div'); t1.className = 'st-title'; t1.style.fontFamily = 'var(--font-mono)'; t1.textContent = col.hex;
    var t2 = document.createElement('div'); t2.className = 'st-sub'; t2.textContent = labelText || col.oklch || ''; t2.title = col.oklch || '';
    var acts = document.createElement('div'); acts.className = 'sw-actions';
    [['HEX', col.hex], ['RGB', col.rgb], ['HSL', col.hsl], ['OKLCH', col.oklch]].forEach(function(pair) {{
      if (!pair[1]) return;
      var b = document.createElement('button'); b.className = 'pill'; b.style.height = '19px'; b.style.fontSize = '10px'; b.textContent = pair[0];
      b.addEventListener('click', function() {{ copyClip(pair[1], b); }});
      acts.appendChild(b);
    }});
    meta.appendChild(t1); meta.appendChild(t2); meta.appendChild(acts);
    card.appendChild(chip); card.appendChild(meta); grid.appendChild(card);
  }}

  function renderPalette() {{
    var host = document.getElementById('palHost');
    var sum = document.getElementById('palSummary');
    host.textContent = '';
    if (PICKED_COLORS.length) {{
      var ph = document.createElement('div'); ph.className = 'sec-h'; ph.textContent = 'Picked Pixels (' + PICKED_COLORS.length + ')';
      host.appendChild(ph);
      var pgrid = document.createElement('div'); pgrid.className = 'sw-grid';
      PICKED_COLORS.forEach(function(c) {{ appendSwatchCard(pgrid, c, c.oklch); }});
      host.appendChild(pgrid);
    }}
    if (!STUDIO_PALETTE) {{
      if (!PICKED_COLORS.length) {{
        var em = document.createElement('div'); em.className = 'empty'; em.textContent = 'Extracting page palette...';
        host.appendChild(em);
      }}
      return;
    }}
    var cols = STUDIO_PALETTE.colors || [];
    var vars = STUDIO_PALETTE.css_vars || [];
    sum.textContent = STUDIO_PALETTE.total_unique_colors + ' unique colors · ' + vars.length + ' CSS color vars';
    if (cols.length) {{
      var ch = document.createElement('div'); ch.className = 'sec-h'; ch.textContent = 'Dominant Page Colors (' + cols.length + ')';
      host.appendChild(ch);
      var grid = document.createElement('div'); grid.className = 'sw-grid';
      cols.forEach(function(c) {{ appendSwatchCard(grid, c, (c.roles || []).join(', ') + ' · ' + c.oklch); }});
      host.appendChild(grid);
    }}
    if (vars.length) {{
      var vh = document.createElement('div'); vh.className = 'sec-h'; vh.textContent = 'CSS Custom Properties (' + vars.length + ')';
      host.appendChild(vh);
      vars.forEach(function(v) {{
        var r = document.createElement('div'); r.className = 'prop-row';
        var pk = document.createElement('span'); pk.className = 'prop-k'; pk.textContent = v.name;
        var pv = document.createElement('span'); pv.className = 'prop-v'; pv.style.display = 'flex'; pv.style.gap = '4px'; pv.style.alignItems = 'center'; pv.style.justifyContent = 'flex-end';
        var txt = document.createElement('span'); txt.textContent = v.hex + ' · ' + v.oklch;
        pv.appendChild(txt);
        [['Var', 'var(' + v.name + ')'], ['HEX', v.hex], ['OKLCH', v.oklch]].forEach(function(pair) {{
          if (!pair[1]) return;
          var cb = document.createElement('button'); cb.className = 'pill'; cb.style.height = '18px'; cb.style.fontSize = '9.5px'; cb.textContent = pair[0];
          cb.addEventListener('click', function() {{ copyClip(pair[1], cb); }});
          pv.appendChild(cb);
        }});
        r.appendChild(pk); r.appendChild(pv); host.appendChild(r);
      }});
    }}
  }}

  function assetKey(a, idx) {{
    return a.url || ('inline:' + idx + ':' + a.suggested_filename);
  }}

  function filteredAssets() {{
    var all = (STUDIO_ASSETS && STUDIO_ASSETS.assets) || [];
    return all.filter(function(a) {{
      if (ASSET_FILTER !== 'all' && a.format !== ASSET_FILTER) return false;
      if (ASSET_MIN_W > 0 && a.format !== 'svg' && Number(a.width || 0) < ASSET_MIN_W) return false;
      return true;
    }});
  }}

  function updateAssetBulkLabel(shown) {{
    var selCount = 0;
    shown.forEach(function(a, i) {{ if (ASSET_SELECTED[assetKey(a, i)]) selCount += 1; }});
    var btn = document.getElementById('btnAssetsBulk');
    var btnSel = document.getElementById('btnAssetsSelAll');
    if (btn) {{
      btn.textContent = selCount > 0 ? ('Download Selected (' + selCount + ')') : ('Download All (' + shown.length + ')');
      btn.disabled = shown.length === 0;
    }}
    if (btnSel) {{
      btnSel.textContent = (selCount > 0 && selCount === shown.length) ? 'Clear Selection' : 'Select All';
    }}
  }}

  function renderAssets() {{
    var host = document.getElementById('assetsHost');
    var sum = document.getElementById('assetsSummary');
    var badge = document.getElementById('cntAssets');
    if (!STUDIO_ASSETS) {{
      host.textContent = '';
      var em = document.createElement('div'); em.className = 'empty'; em.textContent = 'Scanning page images and SVGs...';
      host.appendChild(em); return;
    }}
    var all = STUDIO_ASSETS.assets || [];
    badge.textContent = String(all.length);
    var shown = filteredAssets();
    sum.textContent = shown.length + ' / ' + all.length + ' assets';
    updateAssetBulkLabel(shown);
    host.textContent = '';
    if (!shown.length) {{
      var em2 = document.createElement('div'); em2.className = 'empty'; em2.textContent = 'No matching assets on this page.';
      host.appendChild(em2); return;
    }}
    var grid = document.createElement('div'); grid.className = 'asset-grid';
    shown.forEach(function(a, idx) {{
      var key = assetKey(a, idx);
      var card = document.createElement('div'); card.className = 'asset-card' + (ASSET_SELECTED[key] ? ' sel' : '');
      var chk = document.createElement('input'); chk.type = 'checkbox'; chk.className = 'asset-chk'; chk.checked = !!ASSET_SELECTED[key];
      chk.addEventListener('change', function() {{
        if (chk.checked) ASSET_SELECTED[key] = true; else delete ASSET_SELECTED[key];
        card.classList.toggle('sel', chk.checked);
        updateAssetBulkLabel(shown);
      }});
      card.appendChild(chk);

      var th = document.createElement('div'); th.className = 'asset-thumb';
      var img = document.createElement('img'); img.loading = 'lazy'; img.alt = a.alt || a.suggested_filename;
      if (a.inline_svg) {{
        try {{
          img.src = 'data:image/svg+xml;base64,' + btoa(unescape(encodeURIComponent(a.inline_svg)));
        }} catch(_) {{}}
      }} else {{
        img.src = a.url;
      }}
      th.appendChild(img);
      var bd = document.createElement('div'); bd.className = 'asset-body';
      var nm = document.createElement('div'); nm.className = 'st-sub'; nm.style.color = 'var(--text)'; nm.textContent = a.suggested_filename; nm.title = a.url || a.suggested_filename;
      var dim = document.createElement('div'); dim.className = 'st-sub'; dim.textContent = a.format.toUpperCase() + (a.width ? (' · ' + a.width + '×' + a.height) : '');
      var row = document.createElement('div'); row.className = 'sw-actions';
      var bSave = document.createElement('button'); bSave.className = 'pill active'; bSave.textContent = 'Download';
      bSave.addEventListener('click', function() {{
        send({{ op: 'devtools_save_asset', url: a.url, filename: a.suggested_filename, inline_svg: a.inline_svg || null }});
        bSave.textContent = 'Saved';
        setTimeout(function() {{ bSave.textContent = 'Download'; }}, 1200);
      }});
      row.appendChild(bSave);
      if (a.inline_svg) {{
        var bSvg = document.createElement('button'); bSvg.className = 'pill'; bSvg.textContent = 'Copy SVG';
        bSvg.addEventListener('click', function() {{ copyClip(a.inline_svg, bSvg); }});
        row.appendChild(bSvg);
      }} else if (a.url && (a.url.indexOf('http://') === 0 || a.url.indexOf('https://') === 0)) {{
        var bCopy = document.createElement('button'); bCopy.className = 'pill'; bCopy.textContent = 'URL';
        bCopy.addEventListener('click', function() {{ copyClip(a.url, bCopy); }});
        row.appendChild(bCopy);
        var bOpen = document.createElement('button'); bOpen.className = 'pill'; bOpen.textContent = 'Open';
        bOpen.addEventListener('click', function() {{ send({{ op: 'devtools_open_url', url: a.url }}); }});
        row.appendChild(bOpen);
      }}
      bd.appendChild(nm); bd.appendChild(dim); bd.appendChild(row);
      card.appendChild(th); card.appendChild(bd); grid.appendChild(card);
    }});
    host.appendChild(grid);
  }}

  function renderDom() {{
    var host = document.getElementById('domTree');
    if (!SNAP || !SNAP.tree) {{
      host.textContent = '';
      var d = document.createElement('div');
      d.className = 'empty';
      d.textContent = 'No live DOM tree on this page.';
      host.appendChild(d);
      return;
    }}
    var q = (document.getElementById('domSearch').value || '').trim().toLowerCase();
    var frag = document.createDocumentFragment();

    function matchSub(node) {{
      if (!q) return true;
      var hay = (node.t + ' #' + node.id + ' .' + node.c + ' ' + node.tx).toLowerCase();
      if (hay.indexOf(q) !== -1) return true;
      for (var i = 0; i < node.ch.length; i++) {{ if (matchSub(node.ch[i])) return true; }}
      return false;
    }}

    function appendNode(node, depth) {{
      if (!matchSub(node)) return;
      var row = document.createElement('div');
      row.className = 'dom-row' + (SELECTED_PATH === node.p ? ' sel' : '');
      row.style.paddingLeft = (6 + depth * 14) + 'px';
      row.dataset.path = node.p;

      var caret = document.createElement('span');
      caret.className = 'dom-caret';
      var hasKids = node.ch && node.ch.length > 0;
      var isClosed = Boolean(COLLAPSED[node.p]) && !q;
      caret.textContent = hasKids ? (isClosed ? '▸' : '▾') : '·';
      caret.addEventListener('click', function(ev) {{
        ev.stopPropagation();
        if (!hasKids) return;
        COLLAPSED[node.p] = !COLLAPSED[node.p];
        renderDom();
      }});
      row.appendChild(caret);

      var sTag = document.createElement('span');
      sTag.className = 'tok-tag';
      sTag.textContent = '<' + node.t + '>';
      row.appendChild(sTag);

      if (node.id) {{
        var sId = document.createElement('span');
        sId.className = 'tok-id';
        sId.textContent = '#' + node.id;
        row.appendChild(sId);
      }}
      if (node.c) {{
        var sCls = document.createElement('span');
        sCls.className = 'tok-cls';
        sCls.textContent = '.' + node.c;
        row.appendChild(sCls);
      }}
      if (node.tx) {{
        var sTx = document.createElement('span');
        sTx.className = 'tok-txt';
        sTx.textContent = node.tx;
        row.appendChild(sTx);
      }}

      row.addEventListener('mouseenter', function() {{
        send({{ op: 'devtools_highlight', path: node.p }});
      }});
      row.addEventListener('click', function() {{
        SELECTED_PATH = node.p;
        renderDom();
        send({{ op: 'devtools_inspect_node', path: node.p }});
      }});
      frag.appendChild(row);

      if (hasKids && !isClosed) {{
        for (var i = 0; i < node.ch.length; i++) appendNode(node.ch[i], depth + 1);
      }}
    }}
    appendNode(SNAP.tree, 0);
    host.textContent = '';
    host.appendChild(frag);
  }}

  function renderInspector(detail) {{
    var selEl = document.getElementById('selSelector');
    var host = document.getElementById('elInspector');
    if (!detail || !detail.ok) {{
      selEl.textContent = 'Select an element';
      return;
    }}
    selEl.textContent = detail.selector || detail.path;
    var b = detail.box || {{}};
    var html = ''
      + '<div class="box-wrap">'
      + '  <div class="bm-layer">'
      + '    <span class="bm-lbl">margin</span>'
      + '    <span class="bm-t">' + esc(b.mt) + '</span><span class="bm-r">' + esc(b.mr) + '</span><span class="bm-b">' + esc(b.mb) + '</span><span class="bm-l">' + esc(b.ml) + '</span>'
      + '    <div class="bm-layer pad">'
      + '      <span class="bm-lbl">padding</span>'
      + '      <span class="bm-t">' + esc(b.pt) + '</span><span class="bm-r">' + esc(b.pr) + '</span><span class="bm-b">' + esc(b.pb) + '</span><span class="bm-l">' + esc(b.pl) + '</span>'
      + '      <div class="bm-core">' + esc(b.w) + ' × ' + esc(b.h) + '</div>'
      + '    </div>'
      + '  </div>'
      + '</div>'
      + '<div class="sec-h"><span>Inline style</span><span>Enter to apply</span></div>'
      + '<input class="in" id="inlineStyleIn" style="width:100%;border-radius:8px;height:28px;font-family:var(--font-mono)" value="' + esc(detail.inline_style || '') + '" placeholder="color: var(--accent); padding: 8px" />'
      + '<div class="sec-h"><span>Computed styles</span><span>' + (detail.styles || []).length + '</span></div>'
      + (detail.styles || []).map(function(pair) {{
          return '<div class="prop-row"><span class="prop-k">' + esc(pair[0]) + '</span><span class="prop-v" title="' + esc(pair[1]) + '">' + esc(pair[1]) + '</span></div>';
        }}).join('')
      + ((detail.attrs && detail.attrs.length)
          ? '<div class="sec-h"><span>Attributes</span><span>' + detail.attrs.length + '</span></div>'
            + detail.attrs.map(function(pair) {{
                return '<div class="prop-row"><span class="prop-k">' + esc(pair[0]) + '</span><span class="prop-v" title="' + esc(pair[1]) + '">' + esc(pair[1]) + '</span></div>';
              }}).join('')
          : '');
    host.innerHTML = html;
    var stIn = document.getElementById('inlineStyleIn');
    if (stIn) {{
      stIn.addEventListener('keydown', function(ev) {{
        if (ev.key === 'Enter') {{
          send({{ op: 'devtools_set_style', path: detail.path, style: stIn.value }});
        }}
      }});
    }}
  }}

  function renderConsole() {{
    var list = document.getElementById('consoleList');
    var all = ((SNAP && SNAP.console) || []).concat(EVAL_LOGS);
    var errCount = all.filter(function(l) {{ return l.level === 'error'; }}).length;
    var badge = document.getElementById('cntConsole');
    badge.textContent = String(all.length);
    badge.classList.toggle('err', errCount > 0);
    var shown = LOG_FILTER === 'all' ? all : all.filter(function(l) {{ return l.level === LOG_FILTER; }});
    list.textContent = '';
    if (!shown.length) {{
      var em = document.createElement('div');
      em.className = 'empty';
      em.textContent = 'Console is clean. Run any JS expression below.';
      list.appendChild(em);
      return;
    }}
    var frag = document.createDocumentFragment();
    shown.forEach(function(l) {{
      var r = document.createElement('div');
      r.className = 'log-row ' + (l.level || 'log');
      r.textContent = '[' + String(l.level || 'log').toUpperCase() + '] ' + String(l.text || '');
      frag.appendChild(r);
    }});
    list.appendChild(frag);
    list.scrollTop = list.scrollHeight;
  }}

  function renderNetwork() {{
    var body = document.getElementById('netBody');
    var rows = (SNAP && SNAP.network) || [];
    document.getElementById('cntNet').textContent = String(rows.length);
    var q = (document.getElementById('netSearch').value || '').trim().toLowerCase();
    var shown = q ? rows.filter(function(r) {{
      return (r.url + ' ' + r.method + ' ' + r.status + ' ' + r.kind).toLowerCase().indexOf(q) !== -1;
    }}) : rows;
    body.textContent = '';
    if (!shown.length) {{
      var tr = document.createElement('tr');
      var td = document.createElement('td');
      td.colSpan = 6;
      td.className = 'empty';
      td.textContent = 'No network requests captured yet.';
      tr.appendChild(td);
      body.appendChild(tr);
      return;
    }}
    var frag = document.createDocumentFragment();
    shown.slice().reverse().forEach(function(r) {{
      var tr = document.createElement('tr');
      var shortUrl = r.url.replace(/^https?:\/\//, '');
      var cells = [r.method, String(r.status || '—'), shortUrl, r.kind, r.ms ? (r.ms + ' ms') : '—', fmtBytes(r.bytes)];
      cells.forEach(function(val, idx) {{
        var td = document.createElement('td');
        td.textContent = val;
        if (idx === 1 && Number(r.status) >= 400) td.className = 'st-bad';
        if (idx === 2) td.title = r.url;
        tr.appendChild(td);
      }});
      frag.appendChild(tr);
    }});
    body.appendChild(frag);
  }}

  function renderStorage() {{
    var body = document.getElementById('stBody');
    var store = (SNAP && SNAP.storage && SNAP.storage[ST_TAB]) || [];
    var q = (document.getElementById('stSearch').value || '').trim().toLowerCase();
    var shown = q ? store.filter(function(it) {{
      return (it.key + ' ' + it.value).toLowerCase().indexOf(q) !== -1;
    }}) : store;
    body.textContent = '';
    if (!shown.length) {{
      var tr = document.createElement('tr');
      var td = document.createElement('td');
      td.colSpan = 3;
      td.className = 'empty';
      td.textContent = 'No entries in ' + ST_TAB + '.';
      tr.appendChild(td);
      body.appendChild(tr);
      return;
    }}
    var frag = document.createDocumentFragment();
    shown.forEach(function(it) {{
      var tr = document.createElement('tr');
      var tdK = document.createElement('td'); tdK.textContent = it.key; tdK.title = it.key;
      var tdV = document.createElement('td'); tdV.textContent = it.value; tdV.title = it.value;
      var tdA = document.createElement('td');
      var del = document.createElement('button');
      del.className = 'pill';
      del.textContent = 'Del';
      del.addEventListener('click', function() {{
        send({{ op: 'devtools_storage_delete', kind: ST_TAB, key: it.key }});
      }});
      tdA.appendChild(del);
      tr.appendChild(tdK); tr.appendChild(tdV); tr.appendChild(tdA);
      frag.appendChild(tr);
    }});
    body.appendChild(frag);
  }}

  window.__zenkoDevtoolsSync = function(snap, shieldBlocked) {{
    SNAP = snap || null;
    if (typeof shieldBlocked === 'number') {{
      document.getElementById('shieldCnt').textContent = shieldBlocked + ' blocked';
    }}
    var host = 'Page';
    if (SNAP && SNAP.url) {{
      try {{ host = new URL(SNAP.url).hostname || SNAP.url; }} catch(_) {{ host = SNAP.url; }}
    }}
    document.getElementById('hostLbl').textContent = host;
    document.getElementById('domCount').textContent = String((SNAP && SNAP.dom_count) || 0);
    renderDom();
    renderConsole();
    renderNetwork();
    renderStorage();
  }};

  window.__zenkoDevtoolsNode = function(detail) {{
    if (detail && detail.path) {{
      switchTab('elements');
      SELECTED_PATH = detail.path;
      var parts = String(detail.path).split('.');
      var accPath = '';
      for (var i = 0; i < parts.length; i++) {{
        accPath = i === 0 ? parts[i] : (accPath + '.' + parts[i]);
        delete COLLAPSED[accPath];
      }}
      renderDom();
      var selRow = document.querySelector('.dom-row.sel');
      if (selRow && typeof selRow.scrollIntoView === 'function') {{
        selRow.scrollIntoView({{ block: 'nearest' }});
      }}
    }}
    document.getElementById('btnPick').classList.remove('on');
    renderInspector(detail);
  }};

  window.__zenkoDevtoolsEvalResult = function(expr, resultText, isErr) {{
    EVAL_LOGS.push({{ level: isErr ? 'error' : 'eval', text: '> ' + expr + '\n' + resultText }});
    if (EVAL_LOGS.length > 80) EVAL_LOGS.shift();
    renderConsole();
  }};

  window.__zenkoDevtoolsSelectTab = function(tab) {{
    if (tab) switchTab(tab);
  }};

  window.__zenkoDevtoolsStudio = function(kind, payload, picked) {{
    if (Array.isArray(picked)) PICKED_COLORS = picked;
    if (kind === 'tech') {{ STUDIO_TECH = payload; renderTech(); }}
    else if (kind === 'seo') {{ STUDIO_SEO = payload; renderSeo(); }}
    else if (kind === 'seo_robots') {{ if (!STUDIO_SEO) STUDIO_SEO = {{}}; STUDIO_SEO._robots = payload; renderSeo(); }}
    else if (kind === 'seo_broken') {{ if (!STUDIO_SEO) STUDIO_SEO = {{}}; STUDIO_SEO._broken = payload; renderSeo(); }}
    else if (kind === 'a11y') {{ STUDIO_A11Y = payload; renderA11y(); }}
    else if (kind === 'json') {{
      STUDIO_JSON = payload;
      var ta = document.getElementById('jsonRawIn');
      if (ta && payload && typeof payload.raw === 'string' && payload.raw.length) ta.value = payload.raw;
      renderJsonStudio();
    }}
    else if (kind === 'redirects') {{ STUDIO_REDIRECTS = payload; renderRedirects(); }}
    else if (kind === 'palette') {{ STUDIO_PALETTE = payload; renderPalette(); }}
    else if (kind === 'assets') {{ STUDIO_ASSETS = payload; ASSET_SELECTED = Object.create(null); renderAssets(); }}
    else if (kind === 'picked') {{ renderPalette(); }}
  }};

  window.__zenkoDevtoolsToolState = function(st) {{
    if (!st) return;
    var bh = document.getElementById('btnHoverInspect');
    var be = document.getElementById('btnEyedrop');
    var bp = document.getElementById('btnPalPick');
    if (bh && typeof st.hover === 'boolean') bh.classList.toggle('active', st.hover);
    if (be && typeof st.eyedropper === 'boolean') {{
      be.classList.toggle('active', st.eyedropper);
      be.textContent = st.eyedropper ? 'Stop Picker' : 'Pick Color';
    }}
    if (bp && typeof st.eyedropper === 'boolean') {{
      bp.classList.toggle('active', st.eyedropper);
      bp.textContent = st.eyedropper ? 'Stop Picker (Esc)' : 'Pick Pixel (Ctrl+Shift+P)';
    }}
  }};

  window.__zenkoApplyAppearance = function(ap) {{
    if (!ap) return;
    var r = document.documentElement.style;
    if (ap.scheme) r.colorScheme = ap.scheme;
    if (ap.bg) r.setProperty('--bg', ap.bg);
    if (ap.surface) r.setProperty('--surface', ap.surface);
    if (ap.border) r.setProperty('--border', ap.border);
    if (ap.text) r.setProperty('--text', ap.text);
    if (ap.muted) r.setProperty('--muted', ap.muted);
    if (ap.accent) r.setProperty('--accent', ap.accent);
    if (ap.font_ui) r.setProperty('--font-ui', ap.font_ui);
    if (ap.font_mono) r.setProperty('--font-mono', ap.font_mono);
  }};

  document.getElementById('shieldCnt').textContent = (INIT.shield_blocked || 0) + ' blocked';
  document.querySelectorAll('.dt-tab').forEach(function(b) {{
    b.addEventListener('click', function() {{ switchTab(b.dataset.tab); }});
  }});
  document.querySelectorAll('[data-log-f]').forEach(function(b) {{
    b.addEventListener('click', function() {{
      LOG_FILTER = b.dataset.logF;
      document.querySelectorAll('[data-log-f]').forEach(function(x) {{ x.classList.toggle('active', x === b); }});
      renderConsole();
    }});
  }});
  document.querySelectorAll('[data-st-tab]').forEach(function(b) {{
    b.addEventListener('click', function() {{
      ST_TAB = b.dataset.stTab;
      document.querySelectorAll('[data-st-tab]').forEach(function(x) {{ x.classList.toggle('active', x === b); }});
      renderStorage();
    }});
  }});
  document.getElementById('domSearch').addEventListener('input', renderDom);
  document.getElementById('netSearch').addEventListener('input', renderNetwork);
  document.getElementById('stSearch').addEventListener('input', renderStorage);
  document.getElementById('domTree').addEventListener('mouseleave', function() {{
    send({{ op: 'devtools_highlight', path: null }});
  }});
  document.getElementById('btnClearConsole').addEventListener('click', function() {{
    EVAL_LOGS = [];
    if (SNAP) SNAP.console = [];
    renderConsole();
  }});
  document.getElementById('btnPick').addEventListener('click', function() {{
    document.getElementById('btnPick').classList.add('on');
    switchTab('elements');
    send({{ op: 'devtools_pick_start' }});
  }});
  document.getElementById('btnHoverInspect').addEventListener('click', function() {{
    send({{ op: 'devtools_hover_inspector' }});
  }});
  document.getElementById('btnEyedrop').addEventListener('click', function() {{
    send({{ op: 'devtools_eyedropper' }});
  }});
  document.getElementById('btnPalPick').addEventListener('click', function() {{
    send({{ op: 'devtools_eyedropper' }});
  }});
  document.getElementById('btnScanTech').addEventListener('click', function() {{ send({{ op: 'devtools_studio_scan', kind: 'tech' }}); }});
  document.getElementById('btnScanSeo').addEventListener('click', function() {{ send({{ op: 'devtools_studio_scan', kind: 'seo' }}); }});
  document.getElementById('btnSeoRobots').addEventListener('click', function() {{
    send({{ op: 'devtools_seo_robots', url: (STUDIO_SEO && STUDIO_SEO.url) || (SNAP && SNAP.url) || '' }});
  }});
  document.getElementById('btnSeoBrokenLinks').addEventListener('click', function() {{
    var links = (STUDIO_SEO && STUDIO_SEO.page_links) || [];
    send({{ op: 'devtools_seo_broken_links', links: links }});
  }});
  document.getElementById('btnScanA11y').addEventListener('click', function() {{ send({{ op: 'devtools_studio_scan', kind: 'a11y' }}); }});
  document.getElementById('btnA11yCopyMd').addEventListener('click', function() {{
    if (!STUDIO_A11Y) return;
    send({{ op: 'devtools_a11y_copy_md', report: STUDIO_A11Y }});
    var b = document.getElementById('btnA11yCopyMd');
    b.textContent = 'Copied'; setTimeout(function() {{ b.textContent = 'Copy MD'; }}, 1000);
  }});
  document.getElementById('btnA11yTabOrder').addEventListener('click', function() {{
    A11Y_TAB_ORDER = !A11Y_TAB_ORDER;
    var b = document.getElementById('btnA11yTabOrder');
    b.classList.toggle('active', A11Y_TAB_ORDER);
    send({{ op: 'devtools_a11y_tab_order', enable: A11Y_TAB_ORDER }});
  }});
  document.querySelectorAll('[data-vision]').forEach(function(b) {{
    b.addEventListener('click', function() {{
      document.querySelectorAll('[data-vision]').forEach(function(x) {{ x.classList.toggle('active', x === b); }});
      send({{ op: 'devtools_vision_sim', mode: b.dataset.vision || 'none' }});
    }});
  }});
  document.getElementById('btnJsonLoad').addEventListener('click', function() {{ send({{ op: 'devtools_studio_scan', kind: 'json' }}); }});
  function triggerJsonRun() {{
    var raw = (document.getElementById('jsonRawIn') && document.getElementById('jsonRawIn').value) || '';
    var jp = (document.getElementById('jsonPathIn') && document.getElementById('jsonPathIn').value) || '';
    if (!raw.trim()) {{ send({{ op: 'devtools_studio_scan', kind: 'json' }}); return; }}
    send({{ op: 'devtools_json_op', raw: raw, jsonpath: jp }});
  }}
  document.getElementById('btnJsonQuery').addEventListener('click', triggerJsonRun);
  document.getElementById('jsonPathIn').addEventListener('keydown', function(ev) {{ if (ev.key === 'Enter') triggerJsonRun(); }});
  document.querySelectorAll('[data-json-v]').forEach(function(b) {{
    b.addEventListener('click', function() {{
      JSON_VIEW = b.dataset.jsonV || 'tree';
      document.querySelectorAll('[data-json-v]').forEach(function(x) {{ x.classList.toggle('active', x === b); }});
      renderJsonStudio();
    }});
  }});
  document.getElementById('btnJsonCopyOut').addEventListener('click', function() {{
    if (!STUDIO_JSON) return;
    var cg = STUDIO_JSON.codegen || {{}};
    var txt = JSON_VIEW === 'ts' ? (cg.typescript || '')
      : JSON_VIEW === 'rust' ? (cg.rust || '')
      : JSON_VIEW === 'schema' ? JSON.stringify(cg.json_schema || {{}}, null, 2)
      : JSON_VIEW === 'table' ? (STUDIO_JSON.csv || '')
      : (STUDIO_JSON.pretty || '');
    copyClip(txt, document.getElementById('btnJsonCopyOut'));
  }});
  function triggerTraceRedir() {{
    var u = (document.getElementById('redirUrlIn') && document.getElementById('redirUrlIn').value.trim()) || (SNAP && SNAP.url) || '';
    STUDIO_REDIRECTS = null;
    renderRedirects();
    send({{ op: 'devtools_trace_redirects', url: u }});
  }}
  document.getElementById('btnTraceRedir').addEventListener('click', triggerTraceRedir);
  document.getElementById('redirUrlIn').addEventListener('keydown', function(ev) {{ if (ev.key === 'Enter') triggerTraceRedir(); }});
  document.getElementById('btnVisbugDock').addEventListener('click', function() {{
    send({{ op: 'devtools_canvas_tool', action: 'visbug_toggle' }});
    DESIGN_ACTIVE['visbug_toggle'] = !DESIGN_ACTIVE['visbug_toggle'];
    renderDesign();
  }});
  document.getElementById('btnDesignReset').addEventListener('click', function() {{
    send({{ op: 'devtools_canvas_tool', action: 'reset_all' }});
    DESIGN_ACTIVE = Object.create(null);
    renderDesign();
  }});
  document.getElementById('btnScanPal').addEventListener('click', function() {{ send({{ op: 'devtools_studio_scan', kind: 'palette' }}); }});
  document.getElementById('btnScanAssets').addEventListener('click', function() {{ send({{ op: 'devtools_studio_scan', kind: 'assets' }}); }});
  document.querySelectorAll('[data-asset-f]').forEach(function(b) {{
    b.addEventListener('click', function() {{
      ASSET_FILTER = b.dataset.assetF;
      document.querySelectorAll('[data-asset-f]').forEach(function(x) {{ x.classList.toggle('active', x === b); }});
      renderAssets();
    }});
  }});
  document.querySelectorAll('[data-asset-min]').forEach(function(b) {{
    b.addEventListener('click', function() {{
      ASSET_MIN_W = Number(b.dataset.assetMin || 0);
      document.querySelectorAll('[data-asset-min]').forEach(function(x) {{ x.classList.toggle('active', x === b); }});
      renderAssets();
    }});
  }});
  document.getElementById('btnAssetsSelAll').addEventListener('click', function() {{
    var shown = filteredAssets();
    var allSel = shown.length > 0 && shown.every(function(a, i) {{ return !!ASSET_SELECTED[assetKey(a, i)]; }});
    if (allSel) {{
      ASSET_SELECTED = Object.create(null);
    }} else {{
      shown.forEach(function(a, i) {{ ASSET_SELECTED[assetKey(a, i)] = true; }});
    }}
    renderAssets();
  }});
  document.getElementById('btnAssetsSubfolder').addEventListener('click', function() {{
    ASSET_SUBFOLDER = !ASSET_SUBFOLDER;
    var b = document.getElementById('btnAssetsSubfolder');
    b.classList.toggle('active', ASSET_SUBFOLDER);
    b.textContent = ASSET_SUBFOLDER ? 'Subfolder: On' : 'Subfolder: Off';
  }});
  document.getElementById('btnAssetsBulk').addEventListener('click', function() {{
    var shown = filteredAssets();
    var picked = shown.filter(function(a, i) {{ return !!ASSET_SELECTED[assetKey(a, i)]; }});
    var targets = picked.length ? picked : shown;
    if (!targets.length) return;
    send({{
      op: 'devtools_bulk_save_assets',
      subfolder: ASSET_SUBFOLDER,
      page_url: (STUDIO_ASSETS && STUDIO_ASSETS.url) || '',
      items: targets.map(function(a) {{
        return {{
          url: a.url || '',
          filename: a.suggested_filename || 'asset.bin',
          inline_svg: a.inline_svg || null
        }};
      }})
    }});
    var b = document.getElementById('btnAssetsBulk');
    var prev = b.textContent;
    b.textContent = 'Downloading ' + targets.length + '...';
    setTimeout(function() {{ b.textContent = prev; }}, 1800);
  }});
  document.getElementById('btnRefresh').addEventListener('click', function() {{ send({{ op: 'devtools_refresh' }}); }});
  document.getElementById('btnDock').addEventListener('click', function() {{ send({{ op: 'devtools_dock_flip' }}); }});
  document.getElementById('btnClose').addEventListener('click', function() {{ send({{ op: 'devtools_close' }}); }});

  var repl = document.getElementById('replIn');
  repl.addEventListener('keydown', function(ev) {{
    if (ev.key === 'Enter' && repl.value.trim()) {{
      var expr = repl.value.trim();
      REPL_HIST.push(expr);
      REPL_IDX = REPL_HIST.length;
      repl.value = '';
      send({{ op: 'devtools_eval', expr: expr }});
    }} else if (ev.key === 'ArrowUp' && REPL_HIST.length) {{
      ev.preventDefault();
      REPL_IDX = Math.max(0, REPL_IDX - 1);
      repl.value = REPL_HIST[REPL_IDX] || '';
    }} else if (ev.key === 'ArrowDown' && REPL_HIST.length) {{
      ev.preventDefault();
      REPL_IDX = Math.min(REPL_HIST.length, REPL_IDX + 1);
      repl.value = REPL_HIST[REPL_IDX] || '';
    }}
  }});

  send({{ op: 'devtools_refresh' }});
}})();
</script>
</body>
</html>"#,
        app_name = ZBROWSER_APP_NAME,
        font_ui = font.css_stack,
        font_mono = font.mono_stack,
        icon_motion_css = ZENKO_ICON_MOTION_CSS,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devtools_html_inherits_60_30_10_theme_and_supports_live_appearance_sync() {
        let mut theme = BrowserThemeColors::default();
        theme.accent = "#3b82f6".into();
        let html = render_devtools_page_html(&theme, "openmono", "hugeicons_animated", 7, false);
        assert!(html.contains("#3b82f6"));
        assert!(html.contains("OpenMono Nerd"));
        assert!(html.contains("__zenkoDevtoolsSync"));
        assert!(html.contains("__zenkoApplyAppearance"));
        assert!(html.contains("devtools_pick_start"));
        assert!(html.contains("data-tab=\"a11y\""));
        assert!(html.contains("data-tab=\"json\""));
        assert!(html.contains("data-tab=\"redirects\""));
        assert!(html.contains("data-tab=\"design\""));
        assert!(html.contains("devtools_trace_redirects"));
        assert!(html.contains("devtools_canvas_tool"));
        assert!(html.contains("devtools_json_op"));
        assert!(!html.contains("<select"));
        assert!(!html.contains("devtools_native_webkit"));
        assert!(build_element_at_point_path_js(120.0, 240.0).contains("elementFromPoint"));
    }
}
