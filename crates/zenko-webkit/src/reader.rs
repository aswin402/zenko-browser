//! Native Reader Mode (`F9` / Speedreader-style) for Zenko Browser:
//! - Pure-DOM deterministic Readability scoring algorithm (zero regex, zero external deps)
//! - Safe Rust HTML escaping & 60/30/10 typography renderer inheriting active `BrowserThemeColors`
//!   and the user's chosen font preset (from 14 flagship/modern/luxury/mono presets).

#![cfg(target_os = "linux")]

use crate::icons::{ChromeIcon, render_web_icon_svg};
use serde::Deserialize;
use zenko_browser_core::{
    BrowserThemeColors, ZBROWSER_APP_NAME, extract_url_host, find_font_preset,
};

/// Pure-DOM deterministic Readability extractor executed on the active page before switching
/// to `zenko://reader`. Scores candidate semantic blocks by text density, punctuation cadence,
/// and link-density penalty (zero regex, zero `innerHTML`).
pub const ZENKO_READER_EXTRACT_JS: &str = r#"(function(){
  var BAD_TAGS = { SCRIPT:1, STYLE:1, NOSCRIPT:1, SVG:1, CANVAS:1, IFRAME:1, NAV:1, FOOTER:1, ASIDE:1, FORM:1, BUTTON:1, INPUT:1, SELECT:1, TEXTAREA:1, DIALOG:1, TEMPLATE:1 };
  var NEG_WORDS = ['sidebar','comment','footer','navbar','nav-','menu','promo','sponsor','cookie','consent','related','recommend','share','social','newsletter','subscribe','popup','modal','banner','advert','breadcrumb','toc'];
  var POS_WORDS = ['article','content','entry','post','story','body','main','prose','markdown','doc','chapter','essay','reading'];

  function cleanText(s) {
    return String(s || '').replace(/\s+/g, ' ').trim();
  }
  function classHintScore(el) {
    var hay = (String(el.className || '') + ' ' + String(el.id || '')).toLowerCase();
    var score = 0;
    for (var i = 0; i < POS_WORDS.length; i++) {
      if (hay.indexOf(POS_WORDS[i]) !== -1) score += 16;
    }
    for (var j = 0; j < NEG_WORDS.length; j++) {
      if (hay.indexOf(NEG_WORDS[j]) !== -1) score -= 24;
    }
    return score;
  }
  function linkDensity(el) {
    var total = cleanText(el.textContent).length;
    if (total === 0) return 1;
    var links = el.querySelectorAll('a');
    var linkLen = 0;
    for (var i = 0; i < links.length; i++) linkLen += cleanText(links[i].textContent).length;
    return Math.min(1, linkLen / total);
  }
  function isVisible(el) {
    try {
      var st = getComputedStyle(el);
      return st.display !== 'none' && st.visibility !== 'hidden' && st.opacity !== '0';
    } catch (_) { return true; }
  }

  var candidates = document.querySelectorAll('article, main, [role="main"], section, div');
  var bestEl = document.body;
  var bestScore = -1e9;

  for (var c = 0; c < candidates.length && c < 450; c++) {
    var el = candidates[c];
    if (!el || BAD_TAGS[el.tagName] || !isVisible(el)) continue;
    var tagBonus = el.tagName === 'ARTICLE' ? 36 : (el.tagName === 'MAIN' ? 28 : (el.tagName === 'SECTION' ? 10 : 0));
    var ps = el.querySelectorAll('p, pre, blockquote');
    if (ps.length === 0) continue;
    var textScore = 0;
    for (var p = 0; p < ps.length && p < 120; p++) {
      var t = cleanText(ps[p].textContent);
      if (t.length < 32) continue;
      var commas = 0;
      for (var ch = 0; ch < t.length; ch++) {
        var code = t.charCodeAt(ch);
        if (code === 44 || code === 46) commas++;
      }
      textScore += Math.min(t.length, 420) / 14 + commas * 2;
    }
    if (textScore < 18) continue;
    var ld = linkDensity(el);
    var totalScore = (tagBonus + classHintScore(el) + textScore) * (1 - ld * 0.85);
    if (totalScore > bestScore) {
      bestScore = totalScore;
      bestEl = el;
    }
  }

  var title = '';
  var h1 = (bestEl && bestEl.querySelector && bestEl.querySelector('h1')) || document.querySelector('h1');
  if (h1) title = cleanText(h1.textContent);
  if (!title || title.length < 3) title = cleanText(document.title);

  var byline = '';
  var metaAuthor = document.querySelector('meta[name="author"], meta[property="article:author"]');
  if (metaAuthor) byline = cleanText(metaAuthor.getAttribute('content'));
  if (!byline) {
    var authEl = document.querySelector('[rel="author"], .author, .byline, time');
    if (authEl) byline = cleanText(authEl.textContent).slice(0, 96);
  }

  var blocks = [];
  var words = 0;
  var seenText = Object.create(null);

  function pushBlock(tag, text, extra) {
    var t = cleanText(text);
    if (tag !== 'img' && tag !== 'ul' && tag !== 'ol') {
      if (!t || t.length < 2) return;
      if (seenText[t]) return;
      seenText[t] = 1;
      words += t.split(' ').length;
    }
    var item = { tag: tag, text: t };
    if (extra) {
      for (var k in extra) item[k] = extra[k];
    }
    blocks.push(item);
  }

  function walk(node, depth) {
    if (!node || depth > 18 || blocks.length >= 220) return;
    if (node.nodeType !== 1) return;
    var tag = node.tagName;
    if (BAD_TAGS[tag] || !isVisible(node)) return;
    if (classHintScore(node) <= -24 && tag !== 'ARTICLE' && tag !== 'MAIN') return;

    if (tag === 'H1' || tag === 'H2' || tag === 'H3' || tag === 'H4') {
      var ht = cleanText(node.textContent);
      if (ht && ht !== title) pushBlock(tag.toLowerCase(), ht);
      return;
    }
    if (tag === 'P') {
      var pt = cleanText(node.textContent);
      if (pt.length >= 16) pushBlock('p', pt);
      return;
    }
    if (tag === 'BLOCKQUOTE') {
      var bt = cleanText(node.textContent);
      if (bt.length >= 12) pushBlock('blockquote', bt);
      return;
    }
    if (tag === 'PRE') {
      var rawCode = String(node.textContent || '').trim();
      if (rawCode.length >= 4) {
        blocks.push({ tag: 'pre', text: rawCode.slice(0, 6000) });
        words += Math.min(300, rawCode.split(/\s+/).length);
      }
      return;
    }
    if (tag === 'UL' || tag === 'OL') {
      var lis = node.children;
      var items = [];
      for (var i = 0; i < lis.length && items.length < 40; i++) {
        if (lis[i].tagName === 'LI') {
          var lt = cleanText(lis[i].textContent);
          if (lt.length >= 3) {
            items.push(lt);
            words += lt.split(' ').length;
          }
        }
      }
      if (items.length > 0) pushBlock(tag.toLowerCase(), '', { items: items });
      return;
    }
    if (tag === 'IMG') {
      var src = String(node.currentSrc || node.src || '').trim();
      var w = node.naturalWidth || node.width || 0;
      if ((src.indexOf('https://') === 0 || src.indexOf('http://') === 0) && (w === 0 || w >= 220)) {
        pushBlock('img', '', { src: src, alt: cleanText(node.alt || '').slice(0, 140) });
      }
      return;
    }
    var children = node.children;
    for (var k = 0; k < children.length; k++) walk(children[k], depth + 1);
  }

  if (bestEl) walk(bestEl, 0);
  if (blocks.length === 0 && document.body) {
    var fallback = cleanText(document.body.innerText || document.body.textContent || '');
    if (fallback.length > 0) {
      pushBlock('p', fallback.slice(0, 12000));
    }
  }

  return {
    title: title || 'Untitled Article',
    byline: byline,
    url: String(location.href || ''),
    word_count: words,
    reading_mins: Math.max(1, Math.round(words / 220)),
    blocks: blocks
  };
})()"#;

#[derive(Debug, Clone, Deserialize)]
pub struct ReaderBlock {
    pub tag: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(default)]
    pub src: String,
    #[serde(default)]
    pub alt: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReaderArticle {
    pub title: String,
    #[serde(default)]
    pub byline: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub word_count: usize,
    #[serde(default)]
    pub reading_mins: usize,
    #[serde(default)]
    pub blocks: Vec<ReaderBlock>,
}

fn escape_html(raw: &str) -> String {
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

fn render_blocks_html(blocks: &[ReaderBlock]) -> String {
    let mut out = String::with_capacity(blocks.len() * 128);
    for block in blocks {
        match block.tag.as_str() {
            "h1" | "h2" => {
                out.push_str("<h2>");
                out.push_str(&escape_html(&block.text));
                out.push_str("</h2>\n");
            }
            "h3" | "h4" => {
                out.push_str("<h3>");
                out.push_str(&escape_html(&block.text));
                out.push_str("</h3>\n");
            }
            "p" => {
                out.push_str("<p>");
                out.push_str(&escape_html(&block.text));
                out.push_str("</p>\n");
            }
            "blockquote" => {
                out.push_str("<blockquote>");
                out.push_str(&escape_html(&block.text));
                out.push_str("</blockquote>\n");
            }
            "pre" => {
                out.push_str("<pre><code>");
                out.push_str(&escape_html(&block.text));
                out.push_str("</code></pre>\n");
            }
            "ul" | "ol" => {
                let tag = match block.tag.as_str() {
                    "ol" => "ol",
                    _ => "ul",
                };
                out.push('<');
                out.push_str(tag);
                out.push('>');
                for item in &block.items {
                    out.push_str("<li>");
                    out.push_str(&escape_html(item));
                    out.push_str("</li>");
                }
                out.push_str("</");
                out.push_str(tag);
                out.push_str(">\n");
            }
            "img" if block.src.starts_with("https://") || block.src.starts_with("http://") => {
                out.push_str("<figure><img src=\"");
                out.push_str(&escape_html(&block.src));
                out.push_str("\" alt=\"");
                out.push_str(&escape_html(&block.alt));
                out.push_str("\" loading=\"lazy\" />");
                if !block.alt.is_empty() {
                    out.push_str("<figcaption>");
                    out.push_str(&escape_html(&block.alt));
                    out.push_str("</figcaption>");
                }
                out.push_str("</figure>\n");
            }
            _ => {}
        }
    }
    if out.is_empty() {
        out.push_str("<p class=\"empty\">No readable article content found on this page.</p>");
    }
    out
}

/// Renders a distraction-free 60/30/10 Native Reader Mode HTML document using the active
/// `BrowserThemeColors` and Typography Preset.
pub fn render_reader_page_html(
    article: &ReaderArticle,
    theme: &BrowserThemeColors,
    font_preset_id: &str,
    icon_pack_id: &str,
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
    let host = extract_url_host(&article.url).unwrap_or_else(|| "Article".into());
    let read_mins = article.reading_mins.max(1);
    let body_html = render_blocks_html(&article.blocks);
    let copy_svg = render_web_icon_svg(icon_pack_id, ChromeIcon::Copy, "ico");
    let close_svg = render_web_icon_svg(icon_pack_id, ChromeIcon::WinClose, "ico");
    let reader_svg = render_web_icon_svg(icon_pack_id, ChromeIcon::Reader, "ico");

    let byline_html = match article.byline.trim().is_empty() {
        true => String::new(),
        false => format!("<span class=\"sep\">·</span><span>{}</span>", escape_html(article.byline.trim())),
    };

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>{title} — Reader · {app_name}</title>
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
  --reader-size: 18px;
  --reader-width: 680px;
  --reader-lh: 1.75;
}}
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
html, body {{
  min-height: 100%;
  background: var(--bg);
  color: var(--text);
  font-family: var(--font-ui);
  -webkit-font-smoothing: antialiased;
}}
.bar {{
  position: sticky;
  top: 0;
  z-index: 20;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 24px;
  background: var(--bg);
  border-bottom: 1px solid var(--border);
}}
.bar-left {{
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12.5px;
  color: var(--muted);
  min-width: 0;
}}
.bar-left .ico {{ width: 15px; height: 15px; color: var(--accent); }}
.bar-host {{ color: var(--text); font-weight: 600; }}
.bar-ctrls {{
  display: flex;
  align-items: center;
  gap: 6px;
}}
.btn {{
  appearance: none;
  border: 1px solid var(--border);
  background: var(--surface);
  color: var(--text);
  border-radius: 999px;
  height: 28px;
  padding: 0 11px;
  font: 500 12px/1 var(--font-ui);
  display: inline-flex;
  align-items: center;
  gap: 6px;
  cursor: pointer;
  transition: border-color 140ms ease, color 140ms ease;
}}
.btn:hover {{ border-color: var(--accent); color: var(--accent); }}
.btn .ico {{ width: 13px; height: 13px; }}
.btn-exit {{ background: transparent; }}
main {{
  max-width: var(--reader-width);
  margin: 0 auto;
  padding: 48px 24px 96px;
  transition: max-width 180ms ease;
}}
header.art-head {{
  margin-bottom: 32px;
  padding-bottom: 24px;
  border-bottom: 1px solid var(--border);
}}
header.art-head h1 {{
  font-family: var(--font-display);
  font-size: clamp(26px, 4vw, 36px);
  line-height: 1.2;
  letter-spacing: -0.025em;
  font-weight: 600;
  color: var(--text);
}}
.meta {{
  margin-top: 14px;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  color: var(--muted);
}}
.sep {{ opacity: 0.45; }}
article {{
  font-size: var(--reader-size);
  line-height: var(--reader-lh);
  color: var(--text);
}}
article p {{ margin: 0 0 1.25em; }}
article h2 {{
  font-family: var(--font-display);
  font-size: 1.42em;
  line-height: 1.3;
  margin: 1.8em 0 0.65em;
  letter-spacing: -0.015em;
}}
article h3 {{
  font-size: 1.18em;
  line-height: 1.35;
  margin: 1.5em 0 0.55em;
}}
article blockquote {{
  margin: 1.4em 0;
  padding: 6px 0 6px 18px;
  border-left: 2px solid var(--accent);
  color: var(--muted);
}}
article pre {{
  margin: 1.4em 0;
  padding: 16px 18px;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 10px;
  overflow-x: auto;
  font-family: var(--font-mono);
  font-size: 0.82em;
  line-height: 1.55;
}}
article ul, article ol {{
  margin: 0 0 1.25em 1.4em;
}}
article li {{ margin-bottom: 0.45em; }}
article figure {{
  margin: 1.8em 0;
  text-align: center;
}}
article img {{
  max-width: 100%;
  height: auto;
  border-radius: 10px;
  border: 1px solid var(--border);
}}
article figcaption {{
  margin-top: 8px;
  font-size: 12.5px;
  color: var(--muted);
}}
.empty {{ color: var(--muted); font-style: italic; }}
</style>
</head>
<body>
<div class="bar">
  <div class="bar-left">
    {reader_svg}
    <span class="bar-host">{host}</span>
    <span class="sep">·</span>
    <span>{read_mins} min read</span>
  </div>
  <div class="bar-ctrls">
    <button class="btn" id="sz-dec" title="Smaller text">A-</button>
    <button class="btn" id="sz-inc" title="Larger text">A+</button>
    <button class="btn" id="w-cyc" title="Cycle reading width">Width</button>
    <button class="btn" id="copy-btn" title="Copy clean link">{copy_svg}<span>Clean Link</span></button>
    <button class="btn btn-exit" id="exit-btn" title="Exit Reader Mode (F9)">{close_svg}<span>Exit</span></button>
  </div>
</div>
<main>
  <header class="art-head">
    <h1>{title}</h1>
    <div class="meta">
      <span>{host}</span>
      {byline_html}
      <span class="sep">·</span>
      <span>{read_mins} min read ({words} words)</span>
    </div>
  </header>
  <article>{body_html}</article>
</main>
<script>
(function(){{
  var sizes = [15, 17, 18, 20, 22, 24];
  var si = 2;
  var widths = [580, 680, 820];
  var wi = 1;
  var root = document.documentElement.style;
  function send(msg) {{
    try {{ window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.zenkoInternal && window.webkit.messageHandlers.zenkoInternal.postMessage(msg); }} catch(_) {{}}
  }}
  document.getElementById('sz-dec').addEventListener('click', function() {{
    si = Math.max(0, si - 1);
    root.setProperty('--reader-size', sizes[si] + 'px');
  }});
  document.getElementById('sz-inc').addEventListener('click', function() {{
    si = Math.min(sizes.length - 1, si + 1);
    root.setProperty('--reader-size', sizes[si] + 'px');
  }});
  document.getElementById('w-cyc').addEventListener('click', function() {{
    wi = (wi + 1) % widths.length;
    root.setProperty('--reader-width', widths[wi] + 'px');
  }});
  document.getElementById('copy-btn').addEventListener('click', function() {{
    send({{ op: 'copy_clean_link', url: {orig_url_json} }});
  }});
  document.getElementById('exit-btn').addEventListener('click', function() {{
    send({{ op: 'reader_exit' }});
  }});
}})();
</script>
</body>
</html>"#,
        title = escape_html(&article.title),
        app_name = ZBROWSER_APP_NAME,
        font_ui = font.css_stack,
        font_display = font.display_stack,
        font_mono = font.mono_stack,
        host = escape_html(&host),
        words = article.word_count,
        orig_url_json = serde_json::to_string(&article.url).unwrap_or_else(|_| "\"\"".into()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reader_renderer_escapes_untrusted_content_and_inherits_theme() {
        let art = ReaderArticle {
            title: "Rust <script>alert(1)</script> Guide".into(),
            byline: "Jane Doe".into(),
            url: "https://example.com/guide?utm_source=x".into(),
            word_count: 440,
            reading_mins: 2,
            blocks: vec![
                ReaderBlock {
                    tag: "p".into(),
                    text: "Clean <b>escaped</b> paragraph.".into(),
                    items: Vec::new(),
                    src: String::new(),
                    alt: String::new(),
                },
                ReaderBlock {
                    tag: "img".into(),
                    text: String::new(),
                    items: Vec::new(),
                    src: "javascript:alert(1)".into(),
                    alt: "evil".into(),
                },
            ],
        };
        let html = render_reader_page_html(
            &art,
            &BrowserThemeColors::default(),
            "apple_sf",
            "lucide_animated",
        );
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("&lt;b&gt;escaped&lt;/b&gt;"));
        assert!(!html.contains("javascript:alert(1)"));
        assert!(html.contains("2 min read"));
    }
}
