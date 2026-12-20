//! Zero-network 60/30/10 native internal pages for Zenko Browser:
//! - `zenko://bookmarks` — Playlist/category-organized Bookmarks manager with full live CRUD
//! - `zenko://settings` — Extensible multi-section Browser Settings workbench (persists to `zenko.toml`)
//!
//! Both pages communicate strictly with Rust over the `zenko://`-gated WebKit script message
//! handler `zenkoInternal` (zero open ports, zero external network requests).

#![cfg(target_os = "linux")]

use serde_json::{Value, json};
use std::path::Path;
use zenko_browser_core::{
    BrowserConfig, BrowserThemeColors, SavedLoginMeta, StandaloneBrowserSettings,
    ZBROWSER_APP_NAME, ZBROWSER_CHROME_STYLES, ZBROWSER_ENGINE_DESCRIPTORS,
    ZBROWSER_IPC_SOCKET_NAME, ZBROWSER_SAVED_LOGINS_FILENAME, ZBROWSER_SEARCH_BANGS,
    ZBROWSER_SEARCH_ENGINES, ZBROWSER_THEME_PRESETS, ZBROWSER_WINDOW_CONTROL_STYLES,
    load_bookmark_categories, load_bookmarks_store,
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
    json!({
        "bookmarks": bookmarks,
        "categories": categories,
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
    let saved_logins: Vec<Value> = load_saved_logins_meta(data_dir)
        .into_iter()
        .map(|m| {
            json!({
                "id": m.id,
                "domain": m.domain,
                "username": m.username,
                "label": m.label,
                "updated_at": m.updated_at,
            })
        })
        .collect();

    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "app_name": ZBROWSER_APP_NAME,
        "config": config,
        "theme": theme,
        "search_engines": search_engines,
        "theme_presets": ZBROWSER_THEME_PRESETS,
        "chrome_styles": ZBROWSER_CHROME_STYLES,
        "window_controls": ZBROWSER_WINDOW_CONTROL_STYLES,
        "engines": ZBROWSER_ENGINE_DESCRIPTORS,
        "bangs": bangs,
        "saved_logins": saved_logins,
        "paths": {
            "config_file": StandaloneBrowserSettings::default_config_path().display().to_string(),
            "data_dir": data_dir.display().to_string(),
            "profile_dir": profile_dir.display().to_string(),
            "ipc_socket": data_dir.join(ZBROWSER_IPC_SOCKET_NAME).display().to_string(),
        },
        "toast": toast.unwrap_or(""),
    })
}

fn shared_theme_css(theme: &BrowserThemeColors) -> String {
    let bg = sanitize_css_token(&theme.bg, "#0a0a0b");
    let surface = sanitize_css_token(&theme.surface, "#141417");
    let border = sanitize_css_token(&theme.border, "#26262b");
    let text = sanitize_css_token(&theme.text, "#f5f5f6");
    let muted = sanitize_css_token(&theme.muted, "#a1a1aa");
    let accent = sanitize_css_token(&theme.accent, "#ea5829");
    format!(
        ":root {{ --bg:{bg}; --surface:{surface}; --border:{border}; --text:{text}; --muted:{muted}; --accent:{accent}; }}"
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
pub fn render_settings_page_html(
    data_dir: &Path,
    profile_dir: &Path,
    config: &BrowserConfig,
    theme: &BrowserThemeColors,
) -> String {
    let vars = shared_theme_css(theme);
    let init_json = safe_json_for_script(&build_settings_state_payload(
        data_dir,
        profile_dir,
        config,
        theme,
        None,
    ));
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>Settings — {app_name}</title>
<style>
{vars}
* {{ box-sizing:border-box; margin:0; padding:0; }}
html, body {{ height:100%; background:var(--bg); color:var(--text); font:13.5px/1.5 -apple-system,BlinkMacSystemFont,"Inter","Segoe UI",system-ui,sans-serif; -webkit-font-smoothing:antialiased; }}
.layout {{ display:grid; grid-template-columns:236px 1fr; min-height:100vh; }}
.rail {{ background:var(--bg); border-right:1px solid var(--border); padding:20px 12px; display:flex; flex-direction:column; gap:12px; }}
.rail-head {{ padding:0 8px; display:flex; align-items:center; justify-content:space-between; }}
.rail-title {{ font-size:15px; font-weight:600; }}
.ver {{ font-size:10.5px; color:var(--muted); background:var(--surface); border:1px solid var(--border); border-radius:999px; padding:1px 7px; }}
.rail-nav {{ display:flex; flex-direction:column; gap:2px; }}
.tab-btn {{ width:100%; background:transparent; border:0; border-left:2px solid transparent; color:var(--muted); padding:8px 10px; border-radius:8px; text-align:left; font-size:13px; cursor:pointer; display:flex; align-items:center; gap:9px; transition:background 120ms ease, color 120ms ease; }}
.tab-btn:hover {{ background:var(--surface); color:var(--text); }}
.tab-btn.active {{ background:var(--surface); color:var(--text); border-left-color:var(--accent); font-weight:600; }}
.rail-foot {{ margin-top:auto; padding-top:12px; border-top:1px solid var(--border); display:flex; gap:6px; }}

.main {{ padding:26px 34px 52px; max-width:840px; width:100%; }}
.sec {{ display:none; }}
.sec.active {{ display:block; }}
.sec-title {{ font-size:20px; font-weight:600; letter-spacing:-0.02em; margin-bottom:4px; }}
.sec-desc {{ font-size:12.5px; color:var(--muted); margin-bottom:20px; }}
.card {{ background:var(--surface); border:1px solid var(--border); border-radius:12px; padding:4px 16px; margin-bottom:16px; }}
.setting-row {{ display:flex; align-items:center; justify-content:space-between; gap:16px; padding:12px 0; border-bottom:1px solid var(--border); }}
.setting-row:last-child {{ border-bottom:0; }}
.s-meta {{ min-width:0; }}
.s-title {{ font-size:13px; font-weight:500; color:var(--text); }}
.s-hint {{ font-size:11.5px; color:var(--muted); margin-top:2px; }}
.select, .num-in, .hex-in {{ background:var(--bg); border:1px solid var(--border); color:var(--text); border-radius:8px; padding:6px 10px; font-size:12.5px; outline:none; }}
.select:focus, .num-in:focus, .hex-in:focus {{ border-color:var(--accent); }}
.num-in {{ width:88px; text-align:right; font-variant-numeric:tabular-nums; }}
.hex-in {{ width:96px; font-family:ui-monospace,SFMono-Regular,Menlo,monospace; }}
.switch {{ position:relative; width:38px; height:22px; flex-shrink:0; }}
.switch input {{ opacity:0; width:0; height:0; }}
.slider {{ position:absolute; inset:0; background:var(--bg); border:1px solid var(--border); border-radius:999px; cursor:pointer; transition:background 140ms ease, border-color 140ms ease; }}
.slider:before {{ content:""; position:absolute; width:14px; height:14px; left:3px; top:3px; border-radius:999px; background:var(--muted); transition:transform 140ms ease, background 140ms ease; }}
.switch input:checked + .slider {{ background:var(--accent); border-color:var(--accent); }}
.switch input:checked + .slider:before {{ transform:translateX(16px); background:var(--bg); }}

.preset-grid {{ display:grid; grid-template-columns:repeat(auto-fill, minmax(150px, 1fr)); gap:8px; padding:12px 0; }}
.preset {{ background:var(--bg); border:1px solid var(--border); border-radius:10px; padding:10px 11px; cursor:pointer; text-align:left; color:var(--text); transition:border-color 120ms ease; }}
.preset:hover, .preset.active {{ border-color:var(--accent); }}
.swatches {{ display:flex; gap:5px; margin-bottom:8px; }}
.sw {{ width:16px; height:16px; border-radius:999px; border:1px solid rgba(128,128,128,0.35); }}
.preset-name {{ font-size:12px; font-weight:600; }}
.preset-mode {{ font-size:10.5px; color:var(--muted); }}

.btn {{ background:var(--bg); border:1px solid var(--border); color:var(--text); border-radius:8px; padding:6px 12px; font-size:12px; font-weight:500; cursor:pointer; white-space:nowrap; }}
.btn:hover {{ border-color:var(--accent); color:var(--accent); }}
.btn.primary {{ background:var(--accent); border-color:var(--accent); color:var(--bg); font-weight:600; }}
.btn.primary:hover {{ opacity:0.9; color:var(--bg); }}
.login-row {{ display:flex; align-items:center; justify-content:space-between; gap:10px; padding:9px 0; border-bottom:1px solid var(--border); font-size:12.5px; }}
.login-row:last-child {{ border-bottom:0; }}
.mono {{ font-family:ui-monospace,SFMono-Regular,Menlo,monospace; font-size:11.5px; color:var(--muted); word-break:break-all; }}
.grid-kv {{ display:grid; grid-template-columns:1fr 1fr; gap:8px; padding:10px 0; }}
.kv {{ background:var(--bg); border:1px solid var(--border); border-radius:8px; padding:8px 10px; display:flex; justify-content:space-between; align-items:center; gap:8px; font-size:12px; }}
kbd {{ font-family:ui-monospace,SFMono-Regular,Menlo,monospace; font-size:11px; color:var(--text); background:var(--surface); border:1px solid var(--border); border-radius:5px; padding:1px 6px; }}
.toast {{ position:fixed; right:20px; bottom:20px; background:var(--surface); border:1px solid var(--accent); color:var(--text); border-radius:9px; padding:8px 14px; font-size:12px; opacity:0; pointer-events:none; transform:translateY(6px); transition:opacity 160ms ease, transform 160ms ease; }}
.toast.show {{ opacity:1; transform:translateY(0); }}
@media (max-width: 720px) {{
  .layout {{ grid-template-columns:1fr; }}
  .rail {{ border-right:0; border-bottom:1px solid var(--border); }}
  .grid-kv {{ grid-template-columns:1fr; }}
}}
</style>
</head>
<body>
<div class="layout">
  <aside class="rail">
    <div class="rail-head">
      <span class="rail-title">Settings</span>
      <span class="ver" id="verPill"></span>
    </div>
    <nav class="rail-nav" id="secNav"></nav>
    <div class="rail-foot">
      <button class="btn" id="btnHome" type="button" style="flex:1">Home</button>
      <button class="btn" id="btnBookmarks" type="button" style="flex:1">Bookmarks</button>
    </div>
  </aside>

  <main class="main">
    <section class="sec active" id="sec-general">
      <h1 class="sec-title">General &amp; Search</h1>
      <p class="sec-desc">Configure search, startup tabs, viewport dimensions, and desktop integration.</p>
      <div class="card">
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Default search engine</div><div class="s-hint" id="engNote">Used by the address bar and zenko://home</div></div>
          <select class="select" id="cfgSearch"></select>
        </div>
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Restore previous session on startup</div><div class="s-hint">Reopen your last HTTP(S) tabs automatically (skipped in --private mode)</div></div>
          <label class="switch"><input type="checkbox" id="cfgRestore" /><span class="slider"></span></label>
        </div>
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Default window viewport</div><div class="s-hint">Initial width × height in CSS pixels (320–3840)</div></div>
          <div style="display:flex;align-items:center;gap:6px">
            <input class="num-in" id="cfgWidth" type="number" min="320" max="3840" />
            <span style="color:var(--muted)">×</span>
            <input class="num-in" id="cfgHeight" type="number" min="320" max="3840" />
          </div>
        </div>
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">System default browser</div><div class="s-hint">Register Zenko Browser for http:// and https:// links via xdg-settings</div></div>
          <button class="btn" id="btnSetDefault" type="button">Set as default</button>
        </div>
      </div>
    </section>

    <section class="sec" id="sec-appearance">
      <h1 class="sec-title">Appearance</h1>
      <p class="sec-desc">Strict 60/30/10 theme palettes applied live to GTK chrome, tooltips, scrollbars, and start pages.</p>
      <div class="card">
        <div class="setting-row" style="display:block">
          <div class="s-title">Theme presets</div>
          <div class="s-hint">Choose a 60/30/10 palette — saved to zenko.toml and applied instantly</div>
          <div class="preset-grid" id="presetGrid"></div>
        </div>
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Custom accent color</div><div class="s-hint">The 10% accent color used across focus rings, active tabs, and scrollbars</div></div>
          <div style="display:flex;align-items:center;gap:8px">
            <input type="color" id="cfgAccentColor" style="width:32px;height:28px;border:1px solid var(--border);border-radius:6px;background:var(--bg);cursor:pointer" />
            <input class="hex-in" id="cfgAccentHex" type="text" maxlength="7" />
          </div>
        </div>
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Top bar chrome density</div><div class="s-hint">Minimal, compact slim, or stealth borderless header height</div></div>
          <select class="select" id="cfgChrome"></select>
        </div>
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Window control buttons</div><div class="s-hint">Minimal glyphs, monochrome dots, or surface pills</div></div>
          <select class="select" id="cfgControls"></select>
        </div>
      </div>
    </section>

    <section class="sec" id="sec-privacy">
      <h1 class="sec-title">Privacy &amp; Vault</h1>
      <p class="sec-desc">Native C++ ad/tracker filtering, browsing history controls, and ChaCha20-Poly1305 Vault logins.</p>
      <div class="card">
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Block ads &amp; trackers</div><div class="s-hint">Native C++ WebKitUserContentFilterStore (80+ tracker domains + cosmetic rules)</div></div>
          <label class="switch"><input type="checkbox" id="cfgTrackers" /><span class="slider"></span></label>
        </div>
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Remember sessions &amp; cookies</div><div class="s-hint">Persist cookies and localStorage across restarts</div></div>
          <label class="switch"><input type="checkbox" id="cfgRemember" /><span class="slider"></span></label>
        </div>
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Record browsing history</div><div class="s-hint">Sanitized URLs (sensitive tokens stripped) for frecency autocomplete</div></div>
          <label class="switch"><input type="checkbox" id="cfgHistory" /><span class="slider"></span></label>
        </div>
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Clear browsing data</div><div class="s-hint">Remove local history or flush cached web data &amp; cookies</div></div>
          <div style="display:flex;gap:8px">
            <button class="btn" id="btnClearHistory" type="button">Clear history</button>
            <button class="btn" id="btnClearCookies" type="button">Clear cache &amp; cookies</button>
          </div>
        </div>
      </div>
      <div class="card">
        <div class="setting-row" style="display:block">
          <div class="s-title">Saved logins (ChaCha20-Poly1305 Vault)</div>
          <div class="s-hint" style="margin-bottom:8px">Only domain and username metadata are listed here — passwords stay encrypted in vault.enc</div>
          <div id="loginsList"></div>
        </div>
      </div>
    </section>

    <section class="sec" id="sec-ai">
      <h1 class="sec-title">AI &amp; Performance</h1>
      <p class="sec-desc">Multi-engine routing, RAM governance, and Zenko Agent integration behavior.</p>
      <div class="card">
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Preferred automation engine</div><div class="s-hint">Keep "auto" for native Zenko WebKit2GTK with automatic fallbacks</div></div>
          <select class="select" id="cfgBackend"></select>
        </div>
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Auto domain routing (DRM &amp; studios)</div><div class="s-hint">Automatically route Figma, Google Docs/Flow, Netflix, and Spotify to Chromium CDP</div></div>
          <label class="switch"><input type="checkbox" id="cfgDomainRouting" /><span class="slider"></span></label>
        </div>
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Tier-1 fast headless engine</div><div class="s-hint">Prefer zero-paint headless engines (Lightpanda/Moli/Obscura) when installed</div></div>
          <label class="switch"><input type="checkbox" id="cfgFastHeadless" /><span class="slider"></span></label>
        </div>
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Auto-suspend idle tabs (seconds)</div><div class="s-hint">Unload inactive background tabs to free RAM (0 disables)</div></div>
          <input class="num-in" id="cfgTabSuspend" type="number" min="0" max="3600" />
        </div>
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Idle hibernation timeout (seconds)</div><div class="s-hint">Hibernate agent browser sessions back to 0 MB when idle</div></div>
          <input class="num-in" id="cfgIdleTimeout" type="number" min="15" max="7200" />
        </div>
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Prevent focus stealing</div><div class="s-hint">Open background agent GUI windows without stealing keyboard focus</div></div>
          <label class="switch"><input type="checkbox" id="cfgNoFocus" /><span class="slider"></span></label>
        </div>
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Mute audio in GUI windows</div><div class="s-hint">Keep agent-opened GUI windows muted by default</div></div>
          <label class="switch"><input type="checkbox" id="cfgMuteGui" /><span class="slider"></span></label>
        </div>
        <div class="setting-row">
          <div class="s-meta"><div class="s-title">Debug diagnostics logging</div><div class="s-hint">Emit load &amp; media diagnostic events for troubleshooting</div></div>
          <label class="switch"><input type="checkbox" id="cfgDebug" /><span class="slider"></span></label>
        </div>
      </div>
    </section>

    <section class="sec" id="sec-about">
      <h1 class="sec-title">Shortcuts &amp; About</h1>
      <p class="sec-desc">Keyboard shortcuts, !bang search jumps, and local Zenko Browser runtime paths.</p>
      <div class="card">
        <div class="setting-row" style="display:block">
          <div class="s-title">Keyboard shortcuts</div>
          <div class="grid-kv">
            <div class="kv"><span>Toggle left sidebar</span><kbd>Ctrl+B</kbd></div>
            <div class="kv"><span>Open Settings</span><kbd>Ctrl+,</kbd></div>
            <div class="kv"><span>Focus address bar</span><kbd>Ctrl+L</kbd></div>
            <div class="kv"><span>New tab</span><kbd>Ctrl+T</kbd></div>
            <div class="kv"><span>Close tab</span><kbd>Ctrl+W</kbd></div>
            <div class="kv"><span>Reopen closed tab</span><kbd>Ctrl+Shift+T</kbd></div>
            <div class="kv"><span>Bookmark page</span><kbd>Ctrl+D</kbd></div>
            <div class="kv"><span>Find in page</span><kbd>Ctrl+F</kbd></div>
            <div class="kv"><span>Back / Forward</span><kbd>Alt+← / →</kbd></div>
            <div class="kv"><span>Zoom in / out / reset</span><kbd>Ctrl++ / - / 0</kbd></div>
            <div class="kv"><span>Toggle WebKit DevTools</span><kbd>F12</kbd></div>
            <div class="kv"><span>Reload page</span><kbd>Ctrl+R</kbd></div>
          </div>
        </div>
      </div>
      <div class="card">
        <div class="setting-row" style="display:block">
          <div class="s-title">Quick !bang shortcuts</div>
          <div class="grid-kv" id="bangGrid"></div>
        </div>
      </div>
      <div class="card" id="pathsCard"></div>
    </section>
  </main>
</div>
<div class="toast" id="toast"></div>

<script>
const SECTIONS = [
  {{ id: 'general', label: 'General & Search', icon: '⌕' }},
  {{ id: 'appearance', label: 'Appearance', icon: '◐' }},
  {{ id: 'privacy', label: 'Privacy & Vault', icon: '◈' }},
  {{ id: 'ai', label: 'AI & Performance', icon: '⚡' }},
  {{ id: 'about', label: 'Shortcuts & About', icon: '⌘' }},
];
let STATE = {init_json};
let activeSec = 'general';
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

function esc(s) {{
  return String(s || '').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');
}}

function applyLiveCssVars(t) {{
  if (!t) return;
  const r = document.documentElement.style;
  if (t.bg) r.setProperty('--bg', t.bg);
  if (t.surface) r.setProperty('--surface', t.surface);
  if (t.border) r.setProperty('--border', t.border);
  if (t.text) r.setProperty('--text', t.text);
  if (t.muted) r.setProperty('--muted', t.muted);
  if (t.accent) r.setProperty('--accent', t.accent);
}}

function renderNav() {{
  document.getElementById('secNav').innerHTML = SECTIONS.map((s) => `
    <button class="tab-btn ${{activeSec === s.id ? 'active' : ''}}" data-sec="${{s.id}}" type="button">
      <span>${{s.icon}}</span><span>${{s.label}}</span>
    </button>
  `).join('');
  for (const s of SECTIONS) {{
    const el = document.getElementById('sec-' + s.id);
    if (el) el.classList.toggle('active', s.id === activeSec);
  }}
}}

function hydrateControls() {{
  const cfg = STATE.config || {{}};
  const th = STATE.theme || {{}};
  applyLiveCssVars(th);

  document.getElementById('verPill').textContent = 'v' + (STATE.version || '0.1.1');

  const engSel = document.getElementById('cfgSearch');
  engSel.innerHTML = (STATE.search_engines || []).map((e) =>
    `<option value="${{esc(e.id)}}"${{e.id === cfg.search_engine ? ' selected' : ''}}>${{esc(e.label)}}</option>`
  ).join('');
  const curEng = (STATE.search_engines || []).find((e) => e.id === cfg.search_engine);
  if (curEng) document.getElementById('engNote').textContent = curEng.privacy_note;

  document.getElementById('cfgRestore').checked = Boolean(cfg.restore_last_session);
  document.getElementById('cfgWidth').value = cfg.viewport_width || 1280;
  document.getElementById('cfgHeight').value = cfg.viewport_height || 840;

  document.getElementById('presetGrid').innerHTML = (STATE.theme_presets || []).map((p) => {{
    const active = (th.bg || '').toLowerCase() === p.bg.toLowerCase() && (th.accent || '').toLowerCase() === p.accent.toLowerCase();
    return `
      <button class="preset ${{active ? 'active' : ''}}" data-preset="${{esc(p.id)}}" type="button">
        <div class="swatches">
          <span class="sw" style="background:${{esc(p.bg)}}"></span>
          <span class="sw" style="background:${{esc(p.surface)}}"></span>
          <span class="sw" style="background:${{esc(p.accent)}}"></span>
        </div>
        <div class="preset-name">${{esc(p.label)}}</div>
        <div class="preset-mode">${{esc(p.mode)}}</div>
      </button>
    `;
  }}).join('');

  const accentVal = /^#[0-9a-fA-F]{{6}}$/.test(th.accent || '') ? th.accent : '#ea5829';
  document.getElementById('cfgAccentColor').value = accentVal;
  document.getElementById('cfgAccentHex').value = accentVal;

  document.getElementById('cfgChrome').innerHTML = (STATE.chrome_styles || []).map((c) =>
    `<option value="${{esc(c.id)}}"${{c.id === th.chrome_style ? ' selected' : ''}}>${{esc(c.label)}}</option>`
  ).join('');
  document.getElementById('cfgControls').innerHTML = (STATE.window_controls || []).map((c) =>
    `<option value="${{esc(c.id)}}"${{c.id === th.window_controls ? ' selected' : ''}}>${{esc(c.label)}}</option>`
  ).join('');

  document.getElementById('cfgTrackers').checked = Boolean(cfg.block_trackers);
  document.getElementById('cfgRemember').checked = Boolean(cfg.remember_sessions);
  document.getElementById('cfgHistory').checked = Boolean(cfg.save_history);

  const logins = STATE.saved_logins || [];
  document.getElementById('loginsList').innerHTML = logins.length ? logins.map((l) => `
    <div class="login-row">
      <div><strong>${{esc(l.domain)}}</strong> <span style="color:var(--muted)">· ${{esc(l.username)}}</span></div>
      <button class="btn" data-del-login="${{esc(l.id)}}" type="button">Remove</button>
    </div>
  `).join('') : '<div style="font-size:12px;color:var(--muted);padding:4px 0">No saved logins yet. Sign in on any website to save encrypted credentials in Zenko Vault.</div>';

  const backendSel = document.getElementById('cfgBackend');
  const engines = [{{ id: 'auto', label: 'Auto (Recommended)' }}, ...(STATE.engines || [])];
  backendSel.innerHTML = engines.map((e) =>
    `<option value="${{esc(e.id)}}"${{e.id === cfg.backend ? ' selected' : ''}}>${{esc(e.label)}}</option>`
  ).join('');
  document.getElementById('cfgDomainRouting').checked = Boolean(cfg.auto_domain_routing);
  document.getElementById('cfgFastHeadless').checked = Boolean(cfg.headless_fast_engine);
  document.getElementById('cfgTabSuspend').value = cfg.tab_suspend_secs ?? 60;
  document.getElementById('cfgIdleTimeout').value = cfg.idle_timeout_secs ?? 180;
  document.getElementById('cfgNoFocus').checked = Boolean(cfg.no_focus_steal);
  document.getElementById('cfgMuteGui').checked = Boolean(cfg.mute_audio_in_gui);
  document.getElementById('cfgDebug').checked = Boolean(cfg.debug_logging);

  document.getElementById('bangGrid').innerHTML = (STATE.bangs || []).map((b) =>
    `<div class="kv"><span>${{esc(b.label)}}</span><kbd>!${{esc(b.tag)}}</kbd></div>`
  ).join('');

  const p = STATE.paths || {{}};
  document.getElementById('pathsCard').innerHTML = [
    ['Config file', p.config_file],
    ['Data directory', p.data_dir],
    ['Active profile', p.profile_dir],
    ['UNIX IPC socket (0600)', p.ipc_socket],
  ].map(([k, v]) => `
    <div class="setting-row">
      <div class="s-title">${{esc(k)}}</div>
      <div class="mono">${{esc(v)}}</div>
    </div>
  `).join('');
}}

function saveCurrentSettings(themePatch) {{
  const nextTheme = Object.assign({{}}, STATE.theme || {{}}, themePatch || {{}}, {{
    chrome_style: document.getElementById('cfgChrome').value,
    window_controls: document.getElementById('cfgControls').value,
  }});
  const hex = (document.getElementById('cfgAccentHex').value || '').trim();
  if (/^#[0-9a-fA-F]{{6}}$/.test(hex) && !themePatch) {{
    nextTheme.accent = hex;
  }}
  const patch = {{
    search_engine: document.getElementById('cfgSearch').value,
    restore_last_session: document.getElementById('cfgRestore').checked,
    viewport_width: Number(document.getElementById('cfgWidth').value) || 1280,
    viewport_height: Number(document.getElementById('cfgHeight').value) || 840,
    block_trackers: document.getElementById('cfgTrackers').checked,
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
    theme: nextTheme,
  }};
  applyLiveCssVars(nextTheme);
  postInternal({{ op: 'settings_save', patch }});
}}

window.__zenkoSyncState = (next) => {{
  if (!next) return;
  STATE = next;
  hydrateControls();
  if (next.toast) showToast(next.toast);
}};

document.getElementById('btnHome').addEventListener('click', () => postInternal({{ op: 'open_internal', uri: 'zenko://home' }}));
document.getElementById('btnBookmarks').addEventListener('click', () => postInternal({{ op: 'open_internal', uri: 'zenko://bookmarks' }}));
document.getElementById('btnSetDefault').addEventListener('click', () => postInternal({{ op: 'set_default_browser' }}));
document.getElementById('btnClearHistory').addEventListener('click', () => postInternal({{ op: 'clear_history' }}));
document.getElementById('btnClearCookies').addEventListener('click', () => postInternal({{ op: 'clear_cookies' }}));

[
  'cfgSearch', 'cfgRestore', 'cfgWidth', 'cfgHeight', 'cfgChrome', 'cfgControls',
  'cfgTrackers', 'cfgRemember', 'cfgHistory', 'cfgBackend', 'cfgDomainRouting',
  'cfgFastHeadless', 'cfgTabSuspend', 'cfgIdleTimeout', 'cfgNoFocus', 'cfgMuteGui', 'cfgDebug'
].forEach((id) => {{
  const el = document.getElementById(id);
  if (el) el.addEventListener('change', () => saveCurrentSettings(null));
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

document.addEventListener('click', (e) => {{
  const navBtn = e.target.closest('[data-sec]');
  if (navBtn) {{ activeSec = navBtn.dataset.sec; renderNav(); return; }}

  const presetBtn = e.target.closest('[data-preset]');
  if (presetBtn) {{
    const found = (STATE.theme_presets || []).find((p) => p.id === presetBtn.dataset.preset);
    if (found) {{
      saveCurrentSettings({{
        bg: found.bg,
        surface: found.surface,
        border: found.border,
        text: found.text,
        muted: found.muted,
        accent: found.accent,
        mode: found.mode,
      }});
    }}
    return;
  }}

  const delLogin = e.target.closest('[data-del-login]');
  if (delLogin) {{
    postInternal({{ op: 'vault_delete_login', id: delLogin.dataset.delLogin }});
  }}
}});

renderNav();
hydrateControls();
</script>
</body>
</html>"#,
        app_name = ZBROWSER_APP_NAME,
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
        assert!(bm_html.contains("--accent:#3b82f6"));
        assert!(bm_html.contains("Playlists &amp; Categories"));
        assert!(!bm_html.contains("</script><script>alert(1)"));
        assert!(bm_html.contains("\\u003c/script\\u003e"));

        let cfg = BrowserConfig::default();
        let set_html = render_settings_page_html(&dir, &dir.join("profile"), &cfg, &theme);
        assert!(set_html.contains("--accent:#3b82f6"));
        assert!(set_html.contains("General &amp; Search"));
        assert!(set_html.contains("Privacy &amp; Vault"));
        assert!(set_html.contains("Obsidian Vermilion"));
        assert!(set_html.contains("zenkoInternal"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
