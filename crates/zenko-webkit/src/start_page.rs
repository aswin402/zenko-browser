//! Zero-network 60/30/10 theme-matched `zenko://home` Start Page & Frecency Autocomplete
//! candidate generator for Zenko Browser (`zenko-webkit`).
//! Reads shared human + AI `browser_bookmarks.json`, `browser_history.json`, and
//! `browser_recipes.json` directly from `data_dir` with deterministic byte-level HTML escaping.

#![cfg(target_os = "linux")]

use std::collections::HashSet;
use std::path::Path;
use zenko_browser_core::{
    BrowserBookmark, BrowserHistoryEntry, BrowserRecipe, BrowserThemeColors, ZBROWSER_APP_NAME,
    ZBROWSER_BOOKMARKS_FILENAME, ZBROWSER_HISTORY_FILENAME, ZBROWSER_RECIPES_FILENAME,
    ZBROWSER_SEARCH_BANGS, ZBROWSER_URL_AUTOCOMPLETE_MAX, find_browser_search_engine,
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

fn extract_host_display(url: &str) -> String {
    let rest = url
        .trim()
        .strip_prefix("https://")
        .or_else(|| url.trim().strip_prefix("http://"))
        .unwrap_or(url.trim());
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

fn extract_monogram(title: &str, host: &str) -> String {
    let source = match host.trim().is_empty() {
        false => host.trim(),
        true => title.trim(),
    };
    source
        .chars()
        .find(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase().to_string())
        .unwrap_or_else(|| "Z".to_string())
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

fn load_recipes_file(data_dir: &Path) -> Vec<BrowserRecipe> {
    let Ok(raw) = std::fs::read_to_string(data_dir.join(ZBROWSER_RECIPES_FILENAME)) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<BrowserRecipe>>(&raw).unwrap_or_default()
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

    for bang in ZBROWSER_SEARCH_BANGS {
        if out.len() >= ZBROWSER_URL_AUTOCOMPLETE_MAX {
            break;
        }
        out.push(format!("!{} ", bang.tag));
    }
    out
}

/// Renders the zero-network 60/30/10 themed `zenko://home` Start Page HTML.
pub fn render_start_page_html(
    data_dir: &Path,
    theme: &BrowserThemeColors,
    search_engine_id: &str,
) -> String {
    let bg = sanitize_css_token(&theme.bg, "#0a0a0b");
    let surface = sanitize_css_token(&theme.surface, "#141417");
    let border = sanitize_css_token(&theme.border, "#26262b");
    let text = sanitize_css_token(&theme.text, "#f5f5f6");
    let muted = sanitize_css_token(&theme.muted, "#a1a1aa");
    let accent = sanitize_css_token(&theme.accent, "#ea5829");

    let eng = find_browser_search_engine(search_engine_id);
    let bookmarks = load_bookmarks_file(data_dir);
    let history = frecency_rank_history(load_history_file(data_dir));
    let recipes = load_recipes_file(data_dir);

    let bang_map_json = {
        let pairs: Vec<String> = ZBROWSER_SEARCH_BANGS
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
        format!("{{{}}}", pairs.join(","))
    };

    let quick_bangs: &[(&str, &str)] = &[
        ("yt", "YouTube"),
        ("gh", "GitHub"),
        ("rs", "Rust"),
        ("crates", "crates.io"),
        ("mdn", "MDN"),
        ("w", "Wikipedia"),
        ("hn", "HN"),
        ("arxiv", "arXiv"),
    ];
    let mut bang_chips = String::new();
    for &(tag, label) in quick_bangs {
        bang_chips.push_str(&format!(
            "<button type=\"button\" class=\"chip\" data-bang=\"!{t} \" title=\"Search {l} with !{t}\"><span class=\"chip-tag\">!{t}</span><span class=\"chip-lbl\">{l}</span></button>",
            t = escape_html(tag),
            l = escape_html(label),
        ));
    }

    let mut bm_cards = String::new();
    for bm in bookmarks.iter().take(12) {
        if let Some(href) = safe_http_href(&bm.url) {
            let host = extract_host_display(href);
            let title = if bm.title.trim().is_empty() {
                host.clone()
            } else {
                bm.title.trim().to_string()
            };
            let mono = extract_monogram(&title, &host);
            bm_cards.push_str(&format!(
                "<a class=\"dial\" href=\"{href}\" title=\"{href}\"><span class=\"dial-mark\">{m}</span><span class=\"dial-meta\"><span class=\"dial-t\">{t}</span><span class=\"dial-h\">{h}</span></span></a>",
                href = escape_html(href),
                m = escape_html(&mono),
                t = escape_html(&title),
                h = escape_html(&host),
            ));
        }
    }

    let mut hist_rows = String::new();
    for item in history.iter().take(8) {
        if let Some(href) = safe_http_href(&item.url) {
            let host = extract_host_display(href);
            let title = if item.title.trim().is_empty() {
                host.clone()
            } else {
                item.title.trim().to_string()
            };
            let mono = extract_monogram(&title, &host);
            hist_rows.push_str(&format!(
                "<a class=\"row\" href=\"{href}\" title=\"{href}\"><span class=\"row-mark\">{m}</span><span class=\"row-t\">{t}</span><span class=\"row-h\">{h}</span><span class=\"row-n\">{n}×</span></a>",
                href = escape_html(href),
                m = escape_html(&mono),
                t = escape_html(&title),
                h = escape_html(&host),
                n = item.visit_count.max(1),
            ));
        }
    }

    let mut recipe_rows = String::new();
    for r in recipes.iter().take(6) {
        recipe_rows.push_str(&format!(
            "<div class=\"recipe\"><span class=\"recipe-name\">{name}</span><span class=\"recipe-meta\">{steps} step{s} · {runs} run{rs}</span></div>",
            name = escape_html(&r.name),
            steps = r.steps.len(),
            s = if r.steps.len() == 1 { "" } else { "s" },
            runs = r.run_count,
            rs = if r.run_count == 1 { "" } else { "s" },
        ));
    }

    let bm_section = match bm_cards.is_empty() {
        true => "<div class=\"empty-pin\">No pinned sites yet. Press <kbd>Ctrl+D</kbd> on any page to pin it here and in your left sidebar.</div>".to_string(),
        false => format!("<div class=\"dials\">{bm_cards}</div>"),
    };

    let lower_grid = match (hist_rows.is_empty(), recipe_rows.is_empty()) {
        (true, true) => String::new(),
        (false, true) => format!(
            "<section class=\"panel\"><div class=\"sec-head\"><h2>Frequent &amp; recent</h2><span class=\"sec-count\">{}</span></div><div class=\"list\">{hist_rows}</div></section>",
            history.len().min(8)
        ),
        (true, false) => format!(
            "<section class=\"panel\"><div class=\"sec-head\"><h2>Saved automations</h2><span class=\"sec-count\">{}</span></div><div class=\"recipes\">{recipe_rows}</div></section>",
            recipes.len().min(6)
        ),
        (false, false) => format!(
            "<div class=\"split\"><section class=\"panel\"><div class=\"sec-head\"><h2>Frequent &amp; recent</h2><span class=\"sec-count\">{}</span></div><div class=\"list\">{hist_rows}</div></section><section class=\"panel\"><div class=\"sec-head\"><h2>Saved automations</h2><span class=\"sec-count\">{}</span></div><div class=\"recipes\">{recipe_rows}</div></section></div>",
            history.len().min(8),
            recipes.len().min(6),
        ),
    };

    let default_tpl_json = serde_json::to_string(eng.query_template)
        .unwrap_or_else(|_| "\"https://duckduckgo.com/?q={query}\"".into());
    let eng_label_json = serde_json::to_string(eng.label).unwrap_or_else(|_| "\"DuckDuckGo\"".into());

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>{app_name}</title>
<style>
:root {{
  --bg: {bg};
  --surface: {surface};
  --border: {border};
  --text: {text};
  --muted: {muted};
  --accent: {accent};
}}
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
html, body {{
  min-height: 100%;
  background:
    radial-gradient(640px 300px at 50% -40px, color-mix(in srgb, var(--accent) 11%, transparent), transparent 72%),
    var(--bg);
  color: var(--text);
  font: 14px/1.5 -apple-system, BlinkMacSystemFont, "Inter", "Segoe UI", system-ui, sans-serif;
  -webkit-font-smoothing: antialiased;
}}
.shell {{
  max-width: 820px;
  min-height: 100vh;
  margin: 0 auto;
  padding: 52px 28px 36px;
  display: flex;
  flex-direction: column;
}}
.topbar {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 42px;
}}
.brand {{
  display: flex;
  align-items: center;
  gap: 10px;
}}
.brand-mark {{
  width: 24px;
  height: 24px;
  border-radius: 7px;
  background: var(--surface);
  border: 1px solid var(--border);
  display: grid;
  place-items: center;
}}
.brand-name {{
  font-size: 13.5px;
  font-weight: 600;
  letter-spacing: -0.01em;
  color: var(--text);
}}
.brand-ver {{
  font-size: 11px;
  color: var(--muted);
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 999px;
  padding: 1px 8px;
}}
.engine-pill {{
  font-size: 11.5px;
  color: var(--muted);
  display: inline-flex;
  align-items: center;
  gap: 7px;
}}
.engine-dot {{
  width: 6px;
  height: 6px;
  border-radius: 999px;
  background: var(--accent);
}}
.hero {{
  text-align: center;
  margin-bottom: 34px;
}}
.clock {{
  font-size: clamp(42px, 6vw, 58px);
  font-weight: 300;
  letter-spacing: -0.04em;
  line-height: 1.05;
  font-variant-numeric: tabular-nums;
  color: var(--text);
}}
.greet {{
  margin-top: 8px;
  font-size: 13px;
  color: var(--muted);
}}
.search-wrap {{
  max-width: 640px;
  margin: 26px auto 0;
}}
.search {{
  display: flex;
  align-items: center;
  gap: 8px;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 14px;
  padding: 7px 8px 7px 14px;
  box-shadow: 0 10px 32px rgba(0, 0, 0, 0.28);
  transition: border-color 140ms ease, box-shadow 140ms ease;
}}
.search:focus-within {{
  border-color: var(--accent);
  box-shadow: 0 10px 32px rgba(0, 0, 0, 0.34), 0 0 0 3px color-mix(in srgb, var(--accent) 16%, transparent);
}}
.search-ico {{
  color: var(--muted);
  flex-shrink: 0;
  display: flex;
}}
.bang-badge {{
  display: none;
  align-items: center;
  padding: 2px 8px;
  border-radius: 6px;
  background: color-mix(in srgb, var(--accent) 18%, var(--bg));
  border: 1px solid color-mix(in srgb, var(--accent) 55%, var(--border));
  color: var(--accent);
  font-size: 11.5px;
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
  font-size: 14.5px;
  padding: 6px 4px;
}}
.search input::placeholder {{ color: var(--muted); opacity: 0.85; }}
.search button[type=submit] {{
  background: var(--accent);
  color: var(--bg);
  border: 0;
  border-radius: 9px;
  padding: 7px 15px;
  font-size: 12.5px;
  font-weight: 600;
  cursor: pointer;
  flex-shrink: 0;
  transition: opacity 120ms ease;
}}
.search button[type=submit]:hover {{ opacity: 0.9; }}
.chips {{
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 6px;
  margin-top: 12px;
}}
.chip {{
  display: inline-flex;
  align-items: center;
  gap: 5px;
  background: var(--surface);
  border: 1px solid var(--border);
  color: var(--text);
  border-radius: 999px;
  padding: 4px 10px;
  font-size: 11.5px;
  cursor: pointer;
  transition: border-color 120ms ease, color 120ms ease;
}}
.chip-tag {{ color: var(--accent); font-weight: 600; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 11px; }}
.chip-lbl {{ color: var(--muted); }}
.chip:hover {{ border-color: var(--accent); }}
.chip:hover .chip-lbl {{ color: var(--text); }}

.sec-head {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 10px;
}}
h2 {{
  font-size: 12.5px;
  font-weight: 600;
  color: var(--muted);
  letter-spacing: -0.01em;
}}
.sec-count {{
  font-size: 11px;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}}
.pinned {{ margin-top: 8px; }}
.dials {{
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(176px, 1fr));
  gap: 8px;
}}
.dial {{
  display: flex;
  align-items: center;
  gap: 10px;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 10px;
  padding: 10px 11px;
  text-decoration: none;
  color: var(--text);
  transition: border-color 130ms ease, background-color 130ms ease;
}}
.dial:hover {{
  border-color: var(--accent);
}}
.dial-mark {{
  width: 30px;
  height: 30px;
  border-radius: 8px;
  background: var(--bg);
  border: 1px solid var(--border);
  color: var(--text);
  display: grid;
  place-items: center;
  font-size: 12.5px;
  font-weight: 600;
  flex-shrink: 0;
  transition: border-color 130ms ease, color 130ms ease;
}}
.dial:hover .dial-mark {{
  border-color: var(--accent);
  color: var(--accent);
}}
.dial-meta {{
  min-width: 0;
  display: flex;
  flex-direction: column;
}}
.dial-t {{
  font-size: 12.5px;
  font-weight: 500;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.dial-h {{
  font-size: 11px;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.empty-pin {{
  font-size: 12.5px;
  color: var(--muted);
  padding: 13px 14px;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 10px;
}}
.split {{
  display: grid;
  grid-template-columns: 1.35fr 0.95fr;
  gap: 16px;
  margin-top: 26px;
}}
.panel {{ margin-top: 26px; }}
.split .panel {{ margin-top: 0; }}
.list {{
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border);
  border-radius: 11px;
  overflow: hidden;
  background: var(--surface);
}}
.row {{
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 9px 12px;
  text-decoration: none;
  color: var(--text);
  border-bottom: 1px solid var(--border);
  transition: background-color 120ms ease;
}}
.row:last-child {{ border-bottom: 0; }}
.row:hover {{ background: color-mix(in srgb, var(--accent) 6%, var(--surface)); }}
.row:hover .row-t {{ color: var(--accent); }}
.row-mark {{
  width: 22px;
  height: 22px;
  border-radius: 6px;
  background: var(--bg);
  border: 1px solid var(--border);
  color: var(--muted);
  font-size: 10.5px;
  font-weight: 600;
  display: grid;
  place-items: center;
  flex-shrink: 0;
}}
.row-t {{
  flex: 1;
  min-width: 0;
  font-size: 12.5px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.row-h {{
  font-size: 11px;
  color: var(--muted);
  max-width: 150px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.row-n {{
  font-size: 10.5px;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--bg);
  border: 1px solid var(--border);
  flex-shrink: 0;
}}
.recipes {{
  display: flex;
  flex-direction: column;
  gap: 7px;
}}
.recipe {{
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 10px;
  padding: 9px 12px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}}
.recipe-name {{
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.recipe-meta {{
  font-size: 11px;
  color: var(--muted);
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}}
.foot {{
  margin-top: auto;
  padding-top: 34px;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: center;
  gap: 14px;
  font-size: 11px;
  color: var(--muted);
}}
.foot span {{ display: inline-flex; align-items: center; gap: 5px; }}
kbd {{
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 10.5px;
  color: var(--text);
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 5px;
  padding: 1px 5px;
}}
@media (max-width: 680px) {{
  .shell {{ padding: 28px 16px 24px; }}
  .split {{ grid-template-columns: 1fr; }}
  .row-h {{ display: none; }}
}}
@media (prefers-reduced-motion: reduce) {{
  * {{ transition: none !important; }}
}}
</style>
</head>
<body>
<main class="shell">
  <header class="topbar">
    <div class="brand">
      <span class="brand-mark" aria-hidden="true">
        <svg width="13" height="13" viewBox="0 0 16 16" fill="none">
          <path d="M3 3.5H13L5.2 12.5H13" stroke="var(--accent)" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/>
        </svg>
      </span>
      <span class="brand-name">{app_name}</span>
      <span class="brand-ver">v{version}</span>
    </div>
    <div class="engine-pill">
      <span class="engine-dot"></span>
      <span>{eng_label} · Private local session</span>
    </div>
  </header>

  <section class="hero">
    <div class="clock" id="clock">--:--</div>
    <div class="greet" id="greet">Ready to browse</div>
    <div class="search-wrap">
      <form class="search" id="sf">
        <span class="search-ico" aria-hidden="true">
          <svg width="15" height="15" viewBox="0 0 16 16" fill="none">
            <circle cx="7" cy="7" r="4.8" stroke="currentColor" stroke-width="1.6"/>
            <path d="M10.8 10.8L14 14" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>
          </svg>
        </span>
        <span class="bang-badge" id="bb"></span>
        <input id="q" type="text" autofocus autocomplete="off" placeholder="Search with {eng_label}, enter a URL, or type !gh !yt !rs..." />
        <button type="submit">Open</button>
      </form>
      <div class="chips">{bang_chips}</div>
    </div>
  </section>

  <section class="pinned">
    <div class="sec-head">
      <h2>Pinned bookmarks</h2>
      <span class="sec-count">{bm_count}</span>
    </div>
    {bm_section}
  </section>

  {lower_grid}

  <footer class="foot">
    <span><kbd>Ctrl+B</kbd> Sidebar</span>
    <span><kbd>Ctrl+L</kbd> Address</span>
    <span><kbd>Ctrl+T</kbd> New tab</span>
    <span><kbd>Ctrl+Shift+T</kbd> Reopen</span>
    <span><kbd>Ctrl+F</kbd> Find</span>
    <span><kbd>Ctrl+D</kbd> Pin</span>
    <span><kbd>F12</kbd> DevTools</span>
  </footer>
</main>
<script>
const DEFAULT_TPL = {default_tpl_json};
const DEFAULT_ENGINE = {eng_label_json};
const BANGS = {bang_map_json};
const q = document.getElementById('q');
const bb = document.getElementById('bb');
const clockEl = document.getElementById('clock');
const greetEl = document.getElementById('greet');

function updateClock() {{
  const now = new Date();
  const hh = String(now.getHours()).padStart(2, '0');
  const mm = String(now.getMinutes()).padStart(2, '0');
  clockEl.textContent = hh + ':' + mm;
  const hr = now.getHours();
  const phase = hr < 5 ? 'Late night' : hr < 12 ? 'Good morning' : hr < 18 ? 'Good afternoon' : 'Good evening';
  const day = now.toLocaleDateString(undefined, {{ weekday: 'long', month: 'short', day: 'numeric' }});
  greetEl.textContent = phase + ' — ' + day;
}}
updateClock();
setInterval(updateClock, 15000);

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
  if (e.key === '/' && document.activeElement !== q && !e.ctrlKey && !e.metaKey && !e.altKey) {{
    e.preventDefault();
    q.focus();
  }} else if (e.key === 'Escape' && document.activeElement === q && q.value) {{
    q.value = '';
    syncBangBadge();
  }}
}});

document.querySelectorAll('.chip').forEach((btn) => {{
  btn.addEventListener('click', () => {{
    const clean = (q.value || '').replace(/^!\S+\s*/, '').trimStart();
    q.value = btn.dataset.bang + clean;
    syncBangBadge();
    q.focus();
  }});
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
</script>
</body>
</html>"#,
        app_name = escape_html(ZBROWSER_APP_NAME),
        version = env!("CARGO_PKG_VERSION"),
        eng_label = escape_html(eng.label),
        bm_count = bookmarks.len().min(12),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
            title: "<script>alert(1)</script>Zenko".into(),
            folder: String::new(),
            tags: Vec::new(),
            created_at: "2026-12-20T00:00:00Z".into(),
        }];
        let _ = std::fs::write(
            tmp.join(ZBROWSER_BOOKMARKS_FILENAME),
            serde_json::to_vec(&bms).unwrap(),
        );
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
        assert!(html.contains("--bg: #101216"));
        assert!(html.contains("--accent: #ea5829"));
        assert!(html.contains("Brave Search"));
        assert!(html.contains("id=\"clock\""));
        assert!(html.contains("id=\"bb\""));
        assert!(html.contains("class=\"dial-mark\""));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;Zenko"));
        assert!(!html.contains("<script>alert(1)</script>"));

        let ac = collect_url_autocomplete_entries(&tmp);
        assert_eq!(ac[0], "https://github.com/aswin402/zenko");
        assert_eq!(ac[1], "https://youtube.com/");
        assert!(ac.iter().any(|s| s == "!yt "));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
