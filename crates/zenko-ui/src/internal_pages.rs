//! Zero-network 60/30/10 native internal pages for Zenko Browser:
//! - `zenko://bookmarks` — Playlist/category-organized Bookmarks manager with full live CRUD
//! - `zenko://settings` — Extensible multi-section Browser Settings workbench (persists to `zenko.toml`)
//!
//! Both pages communicate strictly with Rust over the `zenko://`-gated WebKit script message
//! handler `zenkoInternal` (zero open ports, zero external network requests).

use crate::icons::{IconPackStyle, ZENKO_ICON_MOTION_CSS, build_icon_packs_svg_payload};
use serde_json::{Value, json};
use std::path::Path;
use zenko_browser_core::{
    AdblockLevel, AdblockRuleSet, AdblockStats, BrowserConfig, BrowserThemeColors, BrowserVault,
    SavedLoginMeta, StandaloneBrowserSettings, ZBROWSER_ADBLOCK_LEVELS,
    ZBROWSER_ADBLOCK_LIST_SOURCES, ZBROWSER_ADBLOCK_MAX_WEBKIT_RULES, ZBROWSER_APP_NAME,
    ZBROWSER_CHROME_STYLES, ZBROWSER_CONTAINER_PRESETS, ZBROWSER_ENGINE_DESCRIPTORS,
    ZBROWSER_FONT_PRESETS, ZBROWSER_HOME_ALIGNMENTS, ZBROWSER_HOME_BACKDROPS,
    ZBROWSER_HOME_SHORTCUT_COLUMNS, ZBROWSER_HOME_SHORTCUT_STYLES, ZBROWSER_ICON_PACKS,
    ZBROWSER_INTERNAL_MSG_HANDLER,
    ZBROWSER_IPC_SOCKET_NAME,
    ZBROWSER_LOGIN_NEVER_FILENAME, ZBROWSER_MEMORY_SAVER_PRESETS, ZBROWSER_SAVED_LOGINS_FILENAME,
    ZBROWSER_SEARCH_BANGS,
    ZBROWSER_SEARCH_ENGINES, ZBROWSER_THEME_PRESETS, ZBROWSER_VAULT_ENC_FILENAME,
    ZBROWSER_VAULT_KEY_FILENAME, ZBROWSER_WINDOW_CONTROL_STYLES, find_font_preset,
    load_bookmark_categories, load_bookmarks_store, load_custom_adblock_rules, load_custom_bangs,
    load_vault_credential_policy, load_workspace_store,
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
    let vault = BrowserVault::open(
        data_dir.join(ZBROWSER_VAULT_ENC_FILENAME),
        data_dir.join(ZBROWSER_VAULT_KEY_FILENAME),
    );
    let vault_health = vault.health_check();
    let saved_logins: Vec<Value> = load_saved_logins_meta(data_dir)
        .into_iter()
        .map(|m| {
            let pol = load_vault_credential_policy(&vault, &m.id);
            json!({
                "id": m.id,
                "domain": m.domain,
                "origin": pol.as_ref().map(|p| p.origin.as_str()).unwrap_or(m.url.as_str()),
                "username": m.username,
                "label": m.label,
                "agent_allowed": pol.as_ref().map(|p| p.agent_autofill_allowed).unwrap_or(false),
                "use_count": pol.as_ref().map(|p| p.use_count).unwrap_or(0),
                "updated_at": m.updated_at,
            })
        })
        .collect();
    let never_save_domains: Vec<String> =
        std::fs::read_to_string(data_dir.join(ZBROWSER_LOGIN_NEVER_FILENAME))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

    let home_backdrops: Vec<Value> = ZBROWSER_HOME_BACKDROPS
        .iter()
        .map(|d| json!({ "id": d.id, "label": d.label, "hint": d.hint }))
        .collect();
    let home_shortcut_styles: Vec<Value> = ZBROWSER_HOME_SHORTCUT_STYLES
        .iter()
        .map(|d| json!({ "id": d.id, "label": d.label, "hint": d.hint }))
        .collect();
    let home_alignments: Vec<Value> = ZBROWSER_HOME_ALIGNMENTS
        .iter()
        .map(|d| json!({ "id": d.id, "label": d.label, "hint": d.hint }))
        .collect();
    let home_columns: Vec<Value> = ZBROWSER_HOME_SHORTCUT_COLUMNS
        .iter()
        .map(|&n| json!({ "id": n.to_string(), "label": format!("{n} columns") }))
        .collect();

    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "app_name": ZBROWSER_APP_NAME,
        "config": config,
        "theme": theme,
        "search_engines": search_engines,
        "theme_presets": ZBROWSER_THEME_PRESETS,
        "font_presets": ZBROWSER_FONT_PRESETS,
        "icon_packs": ZBROWSER_ICON_PACKS,
        "icon_svgs": build_icon_packs_svg_payload(),
        "chrome_styles": ZBROWSER_CHROME_STYLES,
        "home_backdrops": home_backdrops,
        "home_shortcut_styles": home_shortcut_styles,
        "home_alignments": home_alignments,
        "home_columns": home_columns,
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
    })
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
    let vars = shared_theme_css(theme);
    let font = find_font_preset(&config.font_preset);
    let icon_anim = match IconPackStyle::parse(&config.icon_pack).is_animated() {
        true => "true",
        false => "false",
    };
    let init_json = safe_json_for_script(&build_settings_state_payload_with_shield(
        data_dir,
        profile_dir,
        config,
        theme,
        Some(shield_stats),
        shield_blocked_count,
        None,
    ));
    format!(
        r#"<!doctype html>
<html lang="en" data-icon-anim="{icon_anim}">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>Settings — {app_name}</title>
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

/* Clean 5-preset palette grid: 2x2 dark themes + full-width light theme (zero orphan cell, zero truncation) */
.preset-grid {{
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
  padding-top: 14px;
}}
.preset.preset-span {{
  grid-column: 1 / -1;
}}
.preset {{
  appearance: none;
  -webkit-appearance: none;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 11px 12px;
  background: var(--raised);
  border: 1px solid var(--rule);
  border-radius: var(--r-ctrl);
  color: var(--text);
  text-align: left;
  cursor: pointer;
  transition: border-color 120ms ease;
}}
.preset:hover {{ border-color: var(--ctrl-border); }}
.preset.active {{ border-color: var(--text); }}
.preset-left {{ display: flex; align-items: center; gap: 10px; min-width: 0; }}
.sw-stack {{
  display: inline-flex;
  align-items: center;
  flex-shrink: 0;
}}
.sw-dot {{
  width: 14px;
  height: 14px;
  border-radius: 999px;
  border: 1px solid var(--rule);
  margin-left: -4px;
}}
.sw-dot:first-child {{ margin-left: 0; }}
.preset-name {{ font-size: 13px; font-weight: 500; color: var(--text); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }}
.preset-mode {{ font-size: 12px; color: var(--muted); text-transform: capitalize; }}
.preset-mark {{
  width: 15px;
  height: 15px;
  color: var(--accent);
  opacity: 0;
  flex-shrink: 0;
}}
.preset.active .preset-mark {{ opacity: 1; }}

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
.login-meta {{ display: flex; align-items: center; gap: 8px; min-width: 0; }}
.login-meta svg {{ width: 14px; height: 14px; color: var(--muted); flex-shrink: 0; }}
.login-user {{ color: var(--muted); }}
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
  .preset-grid,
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
              <div class="row-hint">Reopen your last HTTP(S) tabs on launch; skipped in --private windows.</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgRestore" aria-label="Restore previous session" /><span class="slider"></span></label>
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
          <h2 class="band-title">Theme palette</h2>
          <p class="band-desc">Every palette follows a 60/30/10 split and updates GTK chrome, scrollbars, and viewport corners immediately.</p>
          <p class="band-summary" id="sumAppearance"></p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="theme presets obsidian vermilion cobalt forest graphite paper dark light palette">
            <div class="row-copy">
              <div class="row-label">Live window preview</div>
              <div class="row-hint">Reflects your active palette, top bar density, and window controls.</div>
            </div>
            <div id="livePreview"></div>
            <div class="preset-grid" id="presetGrid"></div>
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
              </div>
            </div>
            <div class="icon-grid" id="iconGrid"></div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Window chrome</h2>
          <p class="band-desc">Tune the GTK header height and minimize, maximize, and close button style.</p>
        </div>
        <div class="panel">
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
          <h2 class="band-title">Search &amp; shortcuts</h2>
          <p class="band-desc">Control the search pill and how pinned shortcuts arrange on zenko://home.</p>
        </div>
        <div class="panel">
          <div class="row row-toggle" data-search="homescreen show search bar pill bang">
            <div class="row-copy">
              <div class="row-label">Show search bar</div>
              <div class="row-hint">Centered search &amp; !bang pill (address bar Ctrl+L always stays available).</div>
            </div>
            <label class="switch"><input type="checkbox" id="cfgHomeSearch" aria-label="Show search bar" /><span class="slider"></span></label>
          </div>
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
          <div class="row" data-search="homescreen shortcut style tiles compact pills icon only minimal">
            <div class="row-copy">
              <div class="row-label">Shortcut style</div>
              <div class="row-hint">Rounded icon tiles, compact horizontal pills, or icon-only minimal tiles.</div>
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
          <div class="row" data-search="homescreen backdrop wallpaper flat grid dots glow custom background">
            <div class="row-copy">
              <div class="row-label">Canvas backdrop</div>
              <div class="row-hint">Strict theme-derived patterns or your own wallpaper image.</div>
            </div>
            <div class="dd" data-dd="cfgHomeBackdrop">
              <input type="hidden" id="cfgHomeBackdrop" value="flat" />
              <button class="dd-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-label="Canvas backdrop">
                <span class="dd-label"></span>
                <svg class="dd-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
              </button>
              <div class="dd-menu" role="listbox" aria-label="Canvas backdrop"></div>
            </div>
          </div>
          <div class="row stack" id="homeWallRow" data-search="homescreen custom wallpaper url image upload background">
            <div class="row-copy">
              <div class="row-label">Custom wallpaper image</div>
              <div class="row-hint">Paste an HTTPS image URL or upload a local PNG/JPG/WebP (max 1.5 MB).</div>
            </div>
            <div class="btn-row" style="width:100%">
              <input class="text-in" id="cfgHomeWallpaperUrl" type="text" placeholder="https://... or upload an image" style="flex:1;min-width:180px" aria-label="Custom wallpaper URL" />
              <input id="homeWallFile" type="file" accept="image/png,image/jpeg,image/webp" style="display:none" />
              <button class="btn" id="btnHomeWallUpload" type="button">Upload</button>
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
          <h2 class="band-title">Encrypted Vault</h2>
          <p class="band-desc">Origin-bound ChaCha20-Poly1305 AEAD credentials (0600, symlink-safe). Human logins default to Human-Only so AI agents cannot autofill them without explicit opt-in.</p>
          <p class="band-summary" id="sumVault"></p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="vault health chacha20 aead encryption permissions symlink">
            <div class="row-copy">
              <div class="row-label">Vault status</div>
              <div class="row-hint">Secrets are encrypted at rest inside vault.enc and never cross plaintext JSON, stdout, or LLM tool outputs.</div>
            </div>
            <div class="shield-metrics" id="vaultMetricsGrid"></div>
          </div>
          <div class="row" data-search="password generator csprng strong password clipboard">
            <div class="row-copy">
              <div class="row-label">Strong password generator</div>
              <div class="row-hint">Generates an unbiased 20-character CSPRNG password directly to your clipboard without exposing it in page DOM.</div>
            </div>
            <button class="btn" id="btnGenPw" type="button">Generate 20-char password</button>
          </div>
          <div class="row" data-search="autofill shortcut ctrl shift l phishing origin bound">
            <div class="row-copy">
              <div class="row-label">Origin-verified native autofill</div>
              <div class="row-hint">Press on any matching HTTPS login page to fill credentials securely; blocks cross-domain phishing and shared-host tenants.</div>
            </div>
            <kbd>Ctrl+Shift+L</kbd>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Saved accounts</h2>
          <p class="band-desc">Manage origin-bound logins and choose whether AI agents are permitted to autofill each account.</p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="saved logins passwords vault chacha20 credentials agent filter">
            <div class="row-copy">
              <div class="row-label">Stored credentials</div>
              <div class="row-hint">Toggle Human-Only vs AI Allowed per account. Raw passwords stay inside vault.enc.</div>
            </div>
            <input class="text-in" id="vaultFilter" type="text" autocomplete="off" placeholder="Filter saved logins by domain or username..." aria-label="Filter saved logins" style="margin-top:12px;width:100%" />
            <div id="loginsList"></div>
          </div>
        </div>
      </div>

      <div class="band">
        <div class="band-meta">
          <h2 class="band-title">Never-Save Domains</h2>
          <p class="band-desc">Sites where Zenko Vault will never show the Save Login prompt.</p>
        </div>
        <div class="panel">
          <div class="row stack" data-search="never save domains password prompt exclusions">
            <div class="row-copy">
              <div class="row-label">Excluded sites</div>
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
    </main>
  </div>
</div>
<div class="save-toast" id="saveToast" role="status" aria-live="polite"></div>

<script>
const SEC_ICON_KEY = {{
  general: 'general',
  appearance: 'appearance',
  home: 'home',
  privacy: 'privacy',
  vault: 'lock',
  ai: 'engine',
  about: 'about',
}};

const SECTIONS = [
  {{ id: 'general', label: 'General', title: 'General', sub: 'Search provider, session restore, viewport dimensions, and desktop registration.' }},
  {{ id: 'appearance', label: 'Appearance', title: 'Appearance', sub: 'Theme palette, typography, vector icon packs, top bar density, and window controls.' }},
  {{ id: 'home', label: 'Home', title: 'Homescreen', sub: 'Customize your zenko://home start page clock, greeting, search bar, pinned shortcuts, and backdrop.' }},
  {{ id: 'privacy', label: 'Privacy', title: 'Privacy & Security', sub: 'Zenko Shield tracker blocking, active security posture, containers, and browsing data.' }},
  {{ id: 'vault', label: 'Passwords', title: 'Passwords & Vault', sub: 'Origin-bound ChaCha20-Poly1305 encrypted logins, generator, and Human-Only vs AI Agent access.' }},
  {{ id: 'ai', label: 'Engine', title: 'AI & Engine', sub: 'Multi-engine routing, RAM governance, hibernation timers, and agent behavior.' }},
  {{ id: 'about', label: 'Shortcuts', title: 'Shortcuts & About', sub: 'Keyboard shortcuts, !bang search commands, and local runtime files.' }},
];

let STATE = {init_json};
let activeSec = 'general';
let fontCatFilter = 'all';
let iconCatFilter = 'all';
let stampTimer = null;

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
  host.innerHTML = `
    <div class="preview-frame" style="background:${{bg}};border-color:${{bdr}};font-family:${{esc(pvFont)}}">
      <div class="pv-bar" style="padding:${{padY}} 2px">
        <span class="pv-nav" style="color:${{mut}}">
          ${{sideSvg}}${{chevL}}${{chevR}}
        </span>
        <span class="pv-url" style="background:${{surf}};border:1px solid ${{bdr}};color:${{mut}}">
          <span>zenko://home</span>${{starSvg}}
        </span>
        <span class="pv-ctrls">${{ctrls}}</span>
      </div>
      <div class="pv-body">
        <div class="pv-side" style="background:${{bg}}">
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
      </div>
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
    return `
      <button class="font-card${{active ? ' active' : ''}}${{spanCls}}" data-font="${{esc(f.id)}}" type="button" title="${{esc(f.note)}}">
        <div class="font-left">
          <span class="font-aa" style="font-family:${{esc(f.display_stack)}}" aria-hidden="true">Aa</span>
          <div style="min-width:0">
            <div class="font-name" style="font-family:${{esc(f.css_stack)}}">${{esc(f.label)}}</div>
            <div class="font-brand">${{esc(f.brand)}}</div>
          </div>
        </div>
        ${{checkSvg}}
      </button>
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
    return `
      <button class="icon-card${{active ? ' active' : ''}}${{spanCls}}" data-icon-pack="${{esc(p.id)}}" data-anim="${{p.animated ? 'true' : 'false'}}" type="button" title="${{esc(p.note)}}">
        <div class="icon-top">
          <div style="min-width:0">
            <div class="icon-name">${{esc(p.label)}}</div>
            <div class="icon-meta">${{esc(meta)}}</div>
          </div>
          ${{checkSvg}}
        </div>
        <div class="icon-strip" aria-hidden="true">${{strip}}</div>
      </button>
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
  applyLiveCssVars(th);
  applyLiveFontVars(activeFontObj());
  applyActiveIconPackDom(activeIconPackId());
  renderNav();

  document.getElementById('verPill').textContent = 'v' + (STATE.version || '{pkg_version}');

  renderDropdown('cfgSearch', STATE.search_engines || [], cfg.search_engine);
  const curEng = (STATE.search_engines || []).find((e) => e.id === cfg.search_engine);
  if (curEng) document.getElementById('engNote').textContent = curEng.privacy_note;

  document.getElementById('cfgRestore').checked = Boolean(cfg.restore_last_session);
  document.getElementById('cfgWidth').value = cfg.viewport_width || 1280;
  document.getElementById('cfgHeight').value = cfg.viewport_height || 840;
  document.getElementById('sumGeneral').textContent =
    `${{curEng ? curEng.label : 'DuckDuckGo'}} · ${{cfg.viewport_width || 1280}} × ${{cfg.viewport_height || 840}} px · Session restore ${{cfg.restore_last_session ? 'on' : 'off'}}`;

  renderLivePreview(th);

  const checkSvg = '<svg class="preset-mark" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6L9 17l-5-5"/></svg>';
  let activePresetLabel = 'Custom';
  const presets = STATE.theme_presets || [];
  document.getElementById('presetGrid').innerHTML = presets.map((p, idx) => {{
    const active = (th.bg || '').toLowerCase() === p.bg.toLowerCase() && (th.accent || '').toLowerCase() === p.accent.toLowerCase();
    if (active) activePresetLabel = p.label;
    const spanCls = (presets.length % 2 === 1 && idx === presets.length - 1) ? ' preset-span' : '';
    return `
      <button class="preset${{active ? ' active' : ''}}${{spanCls}}" data-preset="${{esc(p.id)}}" type="button">
        <div class="preset-left">
          <span class="sw-stack" aria-hidden="true">
            <span class="sw-dot" style="background:${{esc(p.bg)}}"></span>
            <span class="sw-dot" style="background:${{esc(p.surface)}}"></span>
            <span class="sw-dot" style="background:${{esc(p.accent)}}"></span>
          </span>
          <div style="min-width:0">
            <div class="preset-name">${{esc(p.label)}}</div>
            <div class="preset-mode">${{esc(p.mode)}}</div>
          </div>
        </div>
        ${{checkSvg}}
      </button>
    `;
  }}).join('');
  document.getElementById('sumAppearance').textContent =
    `${{activePresetLabel}} · ${{th.chrome_style || 'minimal'}} bar · ${{th.accent || '#ea5829'}}`;

  const accentVal = /^#[0-9a-fA-F]{{6}}$/.test(th.accent || '') ? th.accent : '#ea5829';
  document.getElementById('cfgAccentColor').value = accentVal;
  document.getElementById('cfgAccentHex').value = accentVal;

  renderFontGrid();
  renderIconGrid();

  renderDropdown('cfgChrome', STATE.chrome_styles || [], th.chrome_style);
  renderDropdown('cfgControls', STATE.window_controls || [], th.window_controls);
  document.getElementById('cfgCompactMode').checked = Boolean(cfg.compact_mode);

  const hc = Object.assign({{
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
  }}, cfg.home || {{}});
  document.getElementById('cfgHomeClock').checked = hc.show_clock !== false;
  document.getElementById('cfgHomeClock24').checked = hc.clock_24h !== false;
  document.getElementById('cfgHomeDate').checked = hc.show_date !== false;
  if (document.activeElement !== document.getElementById('cfgHomeGreeting')) {{
    document.getElementById('cfgHomeGreeting').value = hc.greeting_text || '';
  }}
  document.getElementById('cfgHomeSearch').checked = hc.show_search_bar !== false;
  document.getElementById('cfgHomeShortcuts').checked = hc.show_shortcuts !== false;
  renderDropdown('cfgHomeColumns', STATE.home_columns || [], String(hc.shortcut_columns || 6));
  renderDropdown('cfgHomeStyle', STATE.home_shortcut_styles || [], hc.shortcut_style || 'tiles');
  renderDropdown('cfgHomeAlign', STATE.home_alignments || [], hc.alignment || 'center');
  renderDropdown('cfgHomeBackdrop', STATE.home_backdrops || [], hc.backdrop || 'flat');
  if (document.activeElement !== document.getElementById('cfgHomeWallpaperUrl')) {{
    document.getElementById('cfgHomeWallpaperUrl').value = hc.wallpaper_url || '';
  }}
  const dimVal = Math.max(0, Math.min(90, Number(hc.wallpaper_dim ?? 55)));
  document.getElementById('cfgHomeWallpaperDim').value = String(dimVal);
  document.getElementById('homeDimVal').textContent = dimVal + '%';
  renderHomePreview(hc, th);

  document.getElementById('cfgTrackers').checked = Boolean(cfg.block_trackers);
  renderDropdown('cfgAdblockLevel', STATE.adblock_levels || [], cfg.adblock_level || 'standard');
  document.getElementById('cfgYoutubeShield').checked = cfg.youtube_ad_shield !== false;
  document.getElementById('cfgCookieBanners').checked = cfg.cookie_banner_block !== false;
  document.getElementById('cfgStripTracking').checked = cfg.strip_tracking_params !== false;
  document.getElementById('cfgDebounce').checked = cfg.debounce_redirects !== false;
  document.getElementById('cfgHttpsFirst').checked = cfg.https_first !== false;
  document.getElementById('cfgFarbling').checked = cfg.fingerprint_farbling !== false;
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
  const aiAllowedCount = logins.filter((l) => Boolean(l.agent_allowed)).length;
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
  const vaultGrid = document.getElementById('vaultMetricsGrid');
  if (vaultGrid) {{
    vaultGrid.innerHTML = [
      [sec.vault_aead_ok ? 'AEAD' : 'Check', 'ChaCha20-Poly1305'],
      [sec.vault_perms_ok ? '0600' : 'Check', 'Symlink-safe key'],
      [String(logins.length), 'Saved logins'],
      [String(aiAllowedCount), 'AI-allowed'],
    ].map(([num, lbl]) => `<div class="shield-stat"><div class="shield-num">${{esc(num)}}</div><div class="shield-lbl">${{esc(lbl)}}</div></div>`).join('');
  }}
  const sumVaultEl = document.getElementById('sumVault');
  if (sumVaultEl) {{
    sumVaultEl.textContent = `${{logins.length}} saved login${{logins.length === 1 ? '' : 's'}} · ${{aiAllowedCount}} AI-allowed`;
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

  applySearchFilter();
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
    show_shortcuts: document.getElementById('cfgHomeShortcuts').checked,
    shortcut_columns: Number(document.getElementById('cfgHomeColumns').value) || 6,
    shortcut_style: document.getElementById('cfgHomeStyle').value || 'tiles',
    alignment: document.getElementById('cfgHomeAlign').value || 'center',
    backdrop: document.getElementById('cfgHomeBackdrop').value || 'flat',
    wallpaper_url: (document.getElementById('cfgHomeWallpaperUrl').value || '').trim(),
    wallpaper_dim: Math.max(0, Math.min(90, Number(document.getElementById('cfgHomeWallpaperDim').value) || 0)),
  }};
  const patch = {{
    search_engine: document.getElementById('cfgSearch').value,
    restore_last_session: document.getElementById('cfgRestore').checked,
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
    home: homeCfg,
    theme: nextTheme,
  }};
  STATE.theme = nextTheme;
  STATE.config = Object.assign({{}}, STATE.config || {{}}, {{ home: homeCfg }});
  applyLiveCssVars(nextTheme);
  applyLiveFontVars(activeFontObj());
  applyActiveIconPackDom(activeIconPackId());
  renderLivePreview(nextTheme);
  renderHomePreview(homeCfg, nextTheme);
  setStamp('Saving...');
  pendingSaves += 1;
  postInternal({{ op: 'settings_save', patch }});
}}

window.__zenkoApplyAppearance = (ap) => {{
  if (!ap) return;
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
  listEl.innerHTML = `<div class="login-list">` + filtered.map((l) => `
    <div class="login-item">
      <div class="login-meta">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/></svg>
        <span><strong>${{esc(l.domain)}}</strong> <span class="login-user">· ${{esc(l.username)}}${{l.use_count ? ' · ' + l.use_count + ' fills' : ''}}</span></span>
      </div>
      <div class="btn-row">
        <button class="btn${{l.agent_allowed ? ' primary' : ''}}" data-toggle-agent="${{esc(l.id)}}" data-agent-next="${{l.agent_allowed ? '0' : '1'}}" type="button">${{l.agent_allowed ? 'AI Allowed' : 'Human-Only'}}</button>
        <button class="btn" data-del-login="${{esc(l.id)}}" type="button">Remove</button>
      </div>
    </div>
  `).join('') + `</div>`;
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
  if (wallRow) wallRow.style.display = isCustom ? '' : 'none';
  if (dimRow) dimRow.style.display = isCustom ? '' : 'none';
  const sum = document.getElementById('sumHome');
  if (sum) {{
    sum.textContent = `${{hc.backdrop || 'flat'}} · ${{hc.alignment || 'center'}} · ${{hc.shortcut_style || 'tiles'}} (${{hc.shortcut_columns || 6}} cols)`;
  }}
  let bgDecor = '';
  if (hc.backdrop === 'grid') {{
    bgDecor = `background-image:linear-gradient(to right,${{bdr}} 1px,transparent 1px),linear-gradient(to bottom,${{bdr}} 1px,transparent 1px);background-size:18px 18px;`;
  }} else if (hc.backdrop === 'dots') {{
    bgDecor = `background-image:linear-gradient(${{bdr}} 1.5px,transparent 1.5px),linear-gradient(90deg,${{bdr}} 1.5px,transparent 1.5px);background-size:14px 14px;`;
  }} else if (hc.backdrop === 'glow') {{
    bgDecor = `box-shadow:inset 0 28px 46px -22px ${{acc}};`;
  }} else if (hc.backdrop === 'custom' && hc.wallpaper_url) {{
    const safeUrl = String(hc.wallpaper_url).replace(/["\\\r\n]/g, '');
    bgDecor = `background-image:url("${{safeUrl}}");background-size:cover;background-position:center;`;
  }}
  const dimOp = isCustom && hc.wallpaper_url ? (Math.max(0, Math.min(90, Number(hc.wallpaper_dim ?? 55))) / 100) : 0;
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
  const searchHtml = hc.show_search_bar
    ? `<div style="width:66%;height:22px;border-radius:999px;background:${{surf}};border:1px solid ${{bdr}};display:flex;align-items:center;padding:0 9px;font-size:9px;color:${{mut}}">Search or enter address</div>`
    : '';
  const cols = Math.min(hc.shortcut_style === 'compact' ? 4 : (Number(hc.shortcut_columns) || 6), 8);
  let scHtml = '';
  if (hc.show_shortcuts) {{
    const count = Math.min(cols, 6);
    const items = Array.from({{ length: count }}, () => {{
      if (hc.shortcut_style === 'compact') {{
        return `<div style="height:18px;border-radius:6px;background:${{surf}};border:1px solid ${{bdr}}"></div>`;
      }}
      return `<div style="display:flex;flex-direction:column;align-items:center;gap:3px"><div style="width:22px;height:22px;border-radius:6px;background:${{surf}};border:1px solid ${{bdr}}"></div>${{hc.shortcut_style === 'minimal' ? '' : `<div style="width:18px;height:3px;border-radius:2px;background:${{bdr}}"></div>`}}</div>`;
    }}).join('');
    scHtml = `<div style="display:grid;grid-template-columns:repeat(${{count}},minmax(0,1fr));gap:6px;width:${{hc.shortcut_style === 'compact' ? '72%' : '62%'}}">${{items}}</div>`;
  }}
  host.innerHTML = `
    <div style="position:relative;height:148px;border-radius:12px;border:1px solid ${{bdr}};background-color:${{bg}};${{bgDecor}}overflow:hidden;display:flex;flex-direction:column;align-items:center;justify-content:${{justify}};gap:9px;padding:16px 14px">
      ${{dimOp > 0 ? `<div style="position:absolute;inset:0;background:${{bg}};opacity:${{dimOp}}"></div>` : ''}}
      <div style="position:relative;z-index:1;width:100%;display:flex;flex-direction:column;align-items:center;gap:9px;text-align:center">
        ${{(greetHtml || clockHtml || dateHtml) ? `<div>${{greetHtml}}${{clockHtml}}${{dateHtml}}</div>` : ''}}
        ${{searchHtml}}
        ${{scHtml}}
      </div>
    </div>
  `;
}}

[
  'cfgRestore', 'cfgLazyRestore', 'cfgBfcache', 'cfgHoverPreconnect',
  'cfgWidth', 'cfgHeight', 'cfgCompactMode',
  'cfgHomeClock', 'cfgHomeClock24', 'cfgHomeDate', 'cfgHomeGreeting',
  'cfgHomeSearch', 'cfgHomeShortcuts', 'cfgHomeWallpaperUrl', 'cfgHomeWallpaperDim',
  'cfgTrackers', 'cfgYoutubeShield', 'cfgCookieBanners', 'cfgStripTracking',
  'cfgDebounce', 'cfgHttpsFirst', 'cfgFarbling', 'cfgForgetful', 'cfgProxyUrl', 'cfgAllowlist',
  'cfgRemember', 'cfgHistory', 'cfgDomainRouting',
  'cfgFastHeadless', 'cfgTabSuspend', 'cfgIdleTimeout', 'cfgNoFocus', 'cfgMuteGui', 'cfgDebug'
].forEach((id) => {{
  const el = document.getElementById(id);
  if (el) el.addEventListener('change', () => saveCurrentSettings(null));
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
  }});
  renderHomePreview(curHome, STATE.theme || {{}});
}});

document.getElementById('btnHomeWallUpload').addEventListener('click', () => {{
  document.getElementById('homeWallFile').click();
}});
document.getElementById('homeWallFile').addEventListener('change', (e) => {{
  const file = e.target.files && e.target.files[0];
  if (!file) return;
  if (file.size > 1500000) {{
    setStamp('Image must be under 1.5 MB');
    return;
  }}
  const reader = new FileReader();
  reader.onload = () => {{
    const url = String(reader.result || '');
    if (url.startsWith('data:image/')) {{
      document.getElementById('cfgHomeWallpaperUrl').value = url;
      renderDropdown('cfgHomeBackdrop', STATE.home_backdrops || [], 'custom');
      saveCurrentSettings(null);
    }}
  }};
  reader.readAsDataURL(file);
}});
document.getElementById('btnHomeWallClear').addEventListener('click', () => {{
  document.getElementById('cfgHomeWallpaperUrl').value = '';
  saveCurrentSettings(null);
}});
document.getElementById('btnHomeReset').addEventListener('click', () => {{
  document.getElementById('cfgHomeClock').checked = true;
  document.getElementById('cfgHomeClock24').checked = true;
  document.getElementById('cfgHomeDate').checked = true;
  document.getElementById('cfgHomeGreeting').value = '';
  document.getElementById('cfgHomeSearch').checked = true;
  document.getElementById('cfgHomeShortcuts').checked = true;
  renderDropdown('cfgHomeColumns', STATE.home_columns || [], '6');
  renderDropdown('cfgHomeStyle', STATE.home_shortcut_styles || [], 'tiles');
  renderDropdown('cfgHomeAlign', STATE.home_alignments || [], 'center');
  renderDropdown('cfgHomeBackdrop', STATE.home_backdrops || [], 'flat');
  document.getElementById('cfgHomeWallpaperUrl').value = '';
  document.getElementById('cfgHomeWallpaperDim').value = '55';
  document.getElementById('homeDimVal').textContent = '55%';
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
    return;
  }}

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

  if (e.key === '/' && document.activeElement !== searchEl && !['INPUT','SELECT','TEXTAREA'].includes((document.activeElement || {{}}).tagName)) {{
    e.preventDefault();
    searchEl.focus();
  }}
}});

renderNav();
hydrateControls();
</script>
</body>
</html>"#,
        app_name = ZBROWSER_APP_NAME,
        pkg_version = env!("CARGO_PKG_VERSION"),
        font_ui = font.css_stack,
        font_display = font.display_stack,
        font_mono = font.mono_stack,
        font_tracking = font.letter_spacing,
        icon_motion_css = ZENKO_ICON_MOTION_CSS,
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

        let _ = std::fs::remove_dir_all(&dir);
    }
}
