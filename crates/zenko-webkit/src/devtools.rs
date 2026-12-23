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

#![cfg(target_os = "linux")]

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
  animation: dtShellEnter 140ms cubic-bezier(0.22, 1, 0.36, 1) both;
}}
html.dt-reenter .dt-shell {{
  animation: dtShellReenter 140ms cubic-bezier(0.22, 1, 0.36, 1) both;
}}
@keyframes dtShellEnter {{
  from {{ opacity: 0; transform: translateY(4px); }}
  to {{ opacity: 1; transform: translateY(0); }}
}}
@keyframes dtShellReenter {{
  from {{ opacity: 0; transform: translateY(4px); }}
  to {{ opacity: 1; transform: translateY(0); }}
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
}}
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
</style>
</head>
<body>
<div class="dt-shell">
  <header class="dt-bar">
    <div class="dt-left">
      <button class="ibtn" id="btnPick" title="Pick element on page">{ico_pick}</button>
      <nav class="dt-tabs" role="tablist">
        <button class="dt-tab active" data-tab="elements">Elements</button>
        <button class="dt-tab" data-tab="console">Console <span class="dt-cnt" id="cntConsole">0</span></button>
        <button class="dt-tab" data-tab="network">Network <span class="dt-cnt" id="cntNet">0</span></button>
        <button class="dt-tab" data-tab="storage">Storage</button>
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
        assert!(!html.contains("devtools_native_webkit"));
        assert!(build_element_at_point_path_js(120.0, 240.0).contains("elementFromPoint"));
    }
}
