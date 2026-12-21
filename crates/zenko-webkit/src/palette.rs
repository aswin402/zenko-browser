//! Minimal spring-morphing Command Palette (`zenko://palette`, `Ctrl+K`) built around
//! Bencho's `Seek` search component (MIT License — https://bencho.dev/licence).
//!
//! Strictly inherits Zenko's active 60/30/10 `BrowserThemeColors` and Typography preset,
//! runs natively inside an isolated `WebKitWebView` with zero React/Node.js runtime, and
//! bridges fuzzy search queries & picks over `window.webkit.messageHandlers.zenkoInternal`.

#![cfg(target_os = "linux")]

use crate::features::PaletteItem;
use crate::internal_pages::safe_json_for_script;
use serde_json::{Value, json};
use zenko_browser_core::{
    BrowserThemeColors, ZBROWSER_APP_NAME, ZBROWSER_INTERNAL_MSG_HANDLER, find_font_preset,
    parse_hex_rgb,
};

fn sanitize_css_token(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'#' | b'(' | b')' | b',' | b'.' | b'%' | b' ' | b'-')
        })
    {
        return fallback.to_string();
    }
    trimmed.to_string()
}

/// Converts a hex theme color into bare `"r, g, b"` integers for Bencho's `rgba(var(--ink-rgb), ...)` token.
pub fn hex_to_bare_rgb(hex: &str, fallback: &str) -> String {
    match parse_hex_rgb(hex) {
        Some((r, g, b)) => format!("{r}, {g}, {b}"),
        None => fallback.to_string(),
    }
}

/// Serializes ranked `PaletteItem` rows into compact JSON for `zenko://palette`.
pub fn serialize_palette_items(items: &[PaletteItem]) -> Value {
    Value::Array(
        items
            .iter()
            .take(8)
            .enumerate()
            .map(|(idx, it)| {
                json!({
                    "index": idx,
                    "badge": it.badge,
                    "title": it.title,
                    "subtitle": it.subtitle,
                    "shortcut": it.shortcut,
                })
            })
            .collect(),
    )
}

/// Builds a live theme/font update script for an already-mounted `zenko://palette` WebView.
pub fn build_palette_style_sync_js(theme: &BrowserThemeColors, font_preset_id: &str) -> String {
    let bg = sanitize_css_token(&theme.bg, "#0a0a0b");
    let surface = sanitize_css_token(&theme.surface, "#141417");
    let border = sanitize_css_token(&theme.border, "#26262b");
    let text = sanitize_css_token(&theme.text, "#f5f5f6");
    let muted = sanitize_css_token(&theme.muted, "#a1a1aa");
    let accent = sanitize_css_token(&theme.accent, "#ea5829");
    let ink_rgb = hex_to_bare_rgb(&text, "245, 245, 246");
    let font = find_font_preset(font_preset_id);
    let payload = safe_json_for_script(&json!({
        "bg": bg,
        "pane": surface,
        "pane_edge": border,
        "ink": text,
        "ink_3": muted,
        "ink_rgb": ink_rgb,
        "accent": accent,
        "font_ui": font.css_stack,
        "font_mono": font.mono_stack,
    }));
    format!("window.__zenkoPaletteStyle && window.__zenkoPaletteStyle({payload});")
}

/// Renders the minimal 60/30/10 `zenko://palette` HTML hosting Bencho's `Seek`
/// single-object spring-morphing search control + keyboard-navigable fuzzy command list.
pub fn render_palette_page_html(theme: &BrowserThemeColors, font_preset_id: &str) -> String {
    let bg = sanitize_css_token(&theme.bg, "#0a0a0b");
    let surface = sanitize_css_token(&theme.surface, "#141417");
    let border = sanitize_css_token(&theme.border, "#26262b");
    let text = sanitize_css_token(&theme.text, "#f5f5f6");
    let muted = sanitize_css_token(&theme.muted, "#a1a1aa");
    let accent = sanitize_css_token(&theme.accent, "#ea5829");
    let ink_rgb = hex_to_bare_rgb(&text, "245, 245, 246");
    let scheme = match theme.mode.trim().eq_ignore_ascii_case("light") {
        true => "light",
        false => "dark",
    };
    let font = find_font_preset(font_preset_id);

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>Command Palette — {app_name}</title>
<style>
/* Bencho "Seek" (Search) — MIT License (https://bencho.dev/licence)
   Tokens mapped strictly to Zenko Browser's 60/30/10 BrowserThemeColors
   and scoped locally on .sek-root so nothing leaks out. */
:root {{
  color-scheme: {scheme};
}}
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
html, body {{
  width: 100%;
  height: 100%;
  overflow: hidden;
  background: transparent;
  color: {text};
  font-family: {font_ui};
  -webkit-font-smoothing: antialiased;
}}
.sek-root {{
  --bg: {bg};
  --font-ui: {font_ui};
  --font-mono: {font_mono};
  --g-blur: 10px;
  --g-sat: 150%;
  --ink: {text};
  --ink-2: color-mix(in srgb, var(--ink) 88%, var(--bg));
  --ink-3: {muted};
  --ink-4: color-mix(in srgb, var(--ink) 62%, var(--bg));
  --ink-5: color-mix(in srgb, var(--ink) 42%, var(--bg));
  --ink-rgb: {ink_rgb};
  --pane: {surface};
  --pane-edge: {border};
  --accent: {accent};

  width: 100%;
  min-height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: 4px 10px 8px;
  background: transparent;
  font-family: var(--font-ui);
  opacity: 1;
  transition: opacity 150ms cubic-bezier(0.22, 1, 0.36, 1);
}}
.sek-root.closing {{
  opacity: 0;
}}

/* ── flat panes ────────────────────────────────────────────
   Set data-surface="flat" on any ancestor and every glass
   surface under it becomes a solid fill with a hairline. The
   inner buttons already sit on rgba(var(--ink-rgb), 0.05)
   with no border, which is what flat wants anyway, so they
   need nothing.

   The frost is switched off at the element rather than through
   a token. A var() holding a url() filter cannot be validated
   at parse time, so the browser would treat it as invalid at
   computed-value time and drop the property outright — which
   breaks the two-declaration fallback the glass depends on. */
/* ══ stroke ═════════════════════════════════════════════════
   Whether a component draws a hairline round itself. OFF by
   default, which is the change: every glass surface carried
   one unconditionally, and a grey line round everything makes
   a wall of components look like a wall of boxes rather than
   a wall of things.

   The line is not load-bearing. A flat pane is a fill against
   a different fill and reads on its own; the ring was there
   to sharpen an edge that was already there.

   Placed ABOVE the glass rules on purpose. Glass draws its
   own lit rim, and that rim is the material rather than a
   stroke — it is what gives a pane thickness. So glass wins
   the border wherever the two meet, and Stroke governs the
   drawn line that flat surfaces would otherwise have. */
[data-stroke="on"] .sek-skin::before {{
  border-color: var(--pane-edge);
}}

/* ══ Seek ═══════════════════════════════════════════════════
   A search icon that becomes a search field, as one object.

   Everything below is width and radius. There is no crossfade
   between two components, no second element to keep in sync,
   and nothing that animates on a clock of its own — the box
   is sprung in JS and every other value here is derived from
   how far through that spring it is. That is the whole reason
   the transformation reads as continuous: there is only one
   number, so nothing can arrive at the wrong time relative to
   anything else. */
.sek {{
  /* the frame is the composition. It never moves, which is
     what gives the magnet a stable home to measure from and
     keeps the object centred at every width. */
  position: relative;
  flex-shrink: 0;
  display: grid;
  place-items: center;
  width: var(--frame, 500px);
  height: var(--frameh, 60px);
  max-width: 100%;
  font-family: var(--font-ui);
}}

/* ── the object ─────────────────────────────────────────────
   Width is the state. Height is fixed, so the radius can be
   derived from the width rather than animated beside it —
   at 48 the corner is 24 and the shape IS a circle, and there
   is no frame where the two disagree.

   The surface is the quietest thing that still reads as an
   object: a low-alpha ink fill and a hairline. No shadow, no
   glass, no gradient — at this size any of them would be the
   loudest thing on an otherwise empty page. */
.sek-skin {{
  position: relative;
  width: var(--w);
  /* --shut, NOT a number. The component sets the closed width
     and the height from one constant precisely so they cannot
     drift, and its own comment says so: "the skin's height and
     the closed width are the same number by definition, and
     two places holding it is two places to get it wrong." */
  height: var(--shut);
  /* ── ONE SHAPE RULE ─────────────────────────────────────
     Fully round, at every width. The radius used to
     interpolate 22 -> 13, which was a second thing to keep in
     agreement with the first; a stadium corner needs no
     agreement at all. At --shut wide it is a circle and at
     full width a pill, and those are the same rule rather
     than two ends of a tween. Height is fixed, so it cannot
     be anything else. */
  border-radius: var(--sek-r, 999px);
  /* ── FLAT, and glass only if asked ──────────────────────
     `--pane` is the bench's own material token, so this
     follows the surface token rather than deciding for itself. */
  background: var(--pane);
  -webkit-backdrop-filter:
    blur(var(--g-blur, 2px)) saturate(var(--g-sat, 150%)) brightness(var(--g-bright, 100%));
  backdrop-filter:
    blur(var(--g-blur, 2px)) saturate(var(--g-sat, 150%)) brightness(var(--g-bright, 100%));
  isolation: isolate;
  /* the magnet, and the press, on one transform — two
     transforms on one element is one of them winning */
  transform: translate(var(--lx, 0px), var(--ly, 0px)) scale(var(--sk, 1));
  transition:
    transform 220ms cubic-bezier(0.22, 1, 0.36, 1),
    background 220ms ease;
  /* the field is inside from the first frame; this is what
     keeps it from spilling out of a 48px circle */
  overflow: hidden;
}}

/* the edge, and NOTHING until Stroke asks for it. */
.sek-skin::before {{
  content: "";
  position: absolute;
  inset: 0;
  border-radius: inherit;
  border: 1px solid transparent;
  pointer-events: none;
  z-index: 2;
  transition: border-color 180ms ease;
}}

.sek[data-open="true"] .sek-skin::before {{
  border-color: color-mix(in srgb, var(--accent) 44%, var(--pane-edge));
}}

/* Hover: it comes up a hair and lifts off the ground. Both
   are small enough to be felt rather than seen, which is the
   point — a hover state you notice is a hover state that has
   said too much. */
.sek:not([data-open="true"]) .sek-skin:hover {{
  --sk: 1.045;
  --g-bright: 104%;
}}

/* pressed: it yields before it moves. A thing that gives
   under a click reads as having been pushed; a thing that
   only expands reads as having been triggered.

   Two moments, one rule. `:active` is the button held down —
   a click only fires on release, so without it there was
   nothing under a finger that stayed. `data-press` is the 90ms
   beat after the click (and after Enter or Space) before it
   opens. Both carry the hover rule's own :not([data-open]) and
   come after it, so they win on order at equal specificity. */
.sek:not([data-open="true"]) .sek-skin:active,
.sek:not([data-open="true"])[data-press="true"] .sek-skin {{
  --sk: 0.93;
  transition: transform 160ms cubic-bezier(0.22, 1, 0.36, 1);
}}

/* the field is a text target, and the object is a button */
.sek[data-open="true"] .sek-skin {{ cursor: text; }}

/* ── the lens ───────────────────────────────────────────────
   Fixed to the box's left inset and never animated. At the
   shut width that inset centres it; at the open width it is
   the field's padding. The lens crossing the page is the box
   growing around a mark that stayed still. */
.sek-lens {{
  position: absolute;
  left: var(--inset);
  top: 50%;
  width: var(--lens);
  height: var(--lens);
  margin-top: calc(var(--lens) / -2);
  fill: none;
  stroke: var(--ink-3);
  /* 1.5, AND THE NUMBER CANNOT BE COMPARED TO LUCIDE'S.
     Every lucide glyph is drawn on a 24-unit grid; this one is
     drawn on 18. A stroke-width of u paints at u/viewBox of
     the icon's size, so lucide's 2-on-24 is 0.0833 and a 2
     here would be 0.1111 — the same number, a third heavier.
     1.5/18 is 0.0833 exactly, which is the radial menu's
     weight and the nav's. */
  stroke-width: 1.5;
  stroke-linecap: round;
  pointer-events: none;
  transition: stroke 220ms ease, stroke-width 220ms ease;
}}

.sek-skin:hover .sek-lens {{ stroke: var(--ink); }}

.sek[data-open="true"] .sek-lens {{ stroke: var(--ink-4); }}

/* typing: the lens thickens a hair and darkens. One beat per
   burst, not one per keystroke — a mark that flickers at the
   rate of your typing is noise wearing the costume of
   feedback. */
.sek[data-busy="true"] .sek-lens {{ stroke: var(--ink-2); stroke-width: 1.8; }}

/* ── the field ──────────────────────────────────────────────
   Present from the first frame and revealed by --say, which
   is the last third of the width's own progress. It slides a
   few pixels as it arrives, from the left, so it reads as
   having come out of the lens rather than as having faded up
   where it stood. */
.sek-field {{
  position: absolute;
  left: calc(var(--inset) + var(--lens) + 11px);
  right: 46px;
  top: 0;
  height: 100%;
  border: 0;
  background: none;
  font: inherit;
  font-size: 14.5px;
  letter-spacing: -0.01em;
  color: var(--ink);
  caret-color: var(--accent);
  outline: none;
  opacity: var(--say);
  transform: translateX(calc((1 - var(--say)) * -6px));
  /* until it is most of the way open it is not a target, and
     a caret that can be placed in a 48px circle is a caret in
     the wrong place */
  pointer-events: var(--say-hit, none);
}}

.sek[data-open="true"] .sek-field {{ --say-hit: auto; }}

.sek-field::placeholder {{ color: var(--ink-5); }}

.sek-kbd {{
  position: absolute;
  right: 12px;
  top: 50%;
  transform: translateY(-50%);
  font-family: var(--font-mono);
  font-size: 10px;
  letter-spacing: 0.02em;
  color: var(--ink-4);
  padding: 2px 6px;
  border-radius: 999px;
  border: 1px solid var(--pane-edge);
  background: color-mix(in srgb, var(--bg) 55%, transparent);
  opacity: calc(var(--say) * 0.85);
  pointer-events: none;
  user-select: none;
}}

/* the way in, while there is one */
.sek-hit {{
  position: absolute;
  inset: 0;
  border: 0;
  border-radius: inherit;
  background: none;
  cursor: pointer;
}}

.sek-hit:focus-visible {{
  outline: none;
  box-shadow: 0 0 0 2px var(--bg), 0 0 0 4px rgba(var(--ink-rgb), 0.4);
}}

/* ── minimal fuzzy results card (only under the floating search pill) ── */
.pal-tray {{
  width: 100%;
  max-width: var(--tray-w, 488px);
  flex-shrink: 0;
  margin-top: 6px;
  padding: 6px;
  border-radius: 16px;
  background: var(--bg);
  border: 1px solid var(--pane-edge);
  display: flex;
  flex-direction: column;
  gap: 2px;
  max-height: 268px;
  overflow-y: auto;
  opacity: 0;
  pointer-events: none;
  transition:
    opacity 160ms cubic-bezier(0.22, 1, 0.36, 1);
}}
.pal-tray.show {{
  opacity: 1;
  pointer-events: auto;
}}
.pal-tray:empty {{
  margin-top: 0;
  display: none;
}}
.pal-row {{
  appearance: none;
  width: 100%;
  border: 1px solid transparent;
  background: transparent;
  color: var(--ink);
  font: inherit;
  text-align: left;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 7px 12px;
  border-radius: 11px;
  cursor: pointer;
  transition:
    background-color 130ms cubic-bezier(0.22, 1, 0.36, 1),
    border-color 130ms ease,
    color 130ms ease;
}}
.pal-row:hover {{
  background: var(--pane);
}}
.pal-row.active {{
  background: var(--pane);
  border-color: color-mix(in srgb, var(--accent) 52%, var(--pane-edge));
}}
.pal-badge {{
  flex-shrink: 0;
  font-family: var(--font-mono);
  font-size: 9.5px;
  font-weight: 600;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  color: var(--ink-3);
  background: rgba(var(--ink-rgb), 0.05);
  border-radius: 6px;
  padding: 2px 6px;
  min-width: 44px;
  text-align: center;
}}
.pal-row.active .pal-badge {{
  color: var(--accent);
}}
.pal-main {{
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}}
.pal-title {{
  font-size: 12.5px;
  font-weight: 500;
  color: var(--ink);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.pal-sub {{
  font-size: 10.5px;
  color: var(--ink-4);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}}
.pal-short {{
  flex-shrink: 0;
  font-family: var(--font-mono);
  font-size: 10px;
  color: var(--ink-4);
}}
.pal-row.active .pal-short {{
  color: var(--ink-3);
}}
@media (prefers-reduced-motion: reduce) {{
  .sek-skin, .sek-lens, .pal-tray, .pal-row {{ transition: none; }}
}}
</style>
</head>
<body>
  <div class="sek-root" id="root" data-stroke="on">
    <div class="sek" id="sek" data-open="false" data-press="false" data-busy="false">
      <div class="sek-skin" id="skin">
        <!-- Drawn rather than imported. The lens has to take a
             state — it thickens a hair while you type — and an
             icon you cannot address is an icon that can only
             be swapped for another one. -->
        <svg class="sek-lens" viewBox="0 0 18 18" aria-hidden="true">
          <circle cx="7.6" cy="7.6" r="5.4" />
          <path d="M11.6 11.6 L15.4 15.4" />
        </svg>

        <input
          id="field"
          class="sek-field"
          type="text"
          value=""
          placeholder="Search commands, @tabs, @bm, !bang..."
          aria-label="Command Palette Search"
          autocomplete="off"
          spellcheck="false"
          tabindex="-1"
        />
        <span class="sek-kbd" aria-hidden="true">ESC</span>
        <button id="hit" class="sek-hit" aria-label="Search"></button>
      </div>
    </div>

    <div class="pal-tray" id="tray" role="listbox" aria-label="Command Palette Results"></div>
  </div>

<script>
(() => {{
  /* ══ Seek ═════════════════════════════════════════════════
     A search icon that becomes a search field.
     ONE OBJECT, NOT TWO. Everything here follows from that.
     MIT licensed — https://bencho.dev/licence */

  const post = (msg) => {{
    try {{
      window.webkit?.messageHandlers?.{handler}?.postMessage(msg);
    }} catch (_) {{}}
  }};

  const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

  /* Read once, the way the wheel and the pill nav do. A
     preference, not a live input. */
  const still = !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);

  /* The pair is chosen by DAMPING RATIO and then written back
     as stiffness and decay, because the ratio is the thing a
     person is actually setting and the two numbers on their own
     do not say what they add up to.

       zeta = -ln(d) / (2 * sqrt(k))

       0   -> zeta ~0.85, heavy, arrives without a ring
       50  -> zeta ~0.41, near where Humidity and Brightness sit
       100 -> zeta ~0.20, lively, two visible rebounds */
  const springOf = (tune) => ({{
    /* stiffness: how hard it is pulled toward the target */
    k: 0.08 + (tune / 100) * 0.16,
    /* decay, per frame: how much of the velocity survives */
    d: 0.62 + (tune / 100) * 0.2,
  }});

  /* The closed object: a circle, so the width IS the height. */
  const SHUT = 48;
  /* the lens, and its inset — one number does both jobs:
     centred in the closed circle and left-aligned in the open field. */
  const LENS = 20;
  const INSET = (SHUT - LENS) / 2;
  /* the field's corner. 24 is half of its 48px height:
     circle when shut, pill when open. */
  const CORNER = 24;
  const GIVE = 50;
  const SPRING_TUNE = 22;

  const root = document.getElementById('root');
  const sek = document.getElementById('sek');
  const skin = document.getElementById('skin');
  const field = document.getElementById('field');
  const hit = document.getElementById('hit');
  const tray = document.getElementById('tray');

  let open = false;
  let press = false;
  let busy = false;
  let closingToHide = false;
  let items = [];
  let selectedIdx = 0;

  let curW = SHUT;
  let velW = 0;
  let targetW = SHUT;
  let springRaf = 0;
  let springPrev = 0;
  let beatTimer = 0;
  let restTimer = 0;
  let leanRaf = 0;
  let leanAt = {{ x: 0, y: 0 }};
  let lastReportedH = 72;
  let lastGeoKey = '';

  const computeSpan = () => clamp((window.innerWidth || 524) - 36, 240, 488);

  /* Reports the overlay widget height + exact pixel silhouettes of the standalone
     Bencho search pill and (when visible) the separate results card below so GTK3
     clips away every surrounding background pixel and the transparent air gap. */
  const emitGeometry = () => {{
    const vw = Math.max(64, Math.round(window.innerWidth || 524));
    const showTray = open && items.length > 0 && tray.childElementCount > 0;
    const rawTrayH = showTray
      ? Math.min(268, Math.ceil(tray.offsetHeight || tray.scrollHeight || (Math.min(items.length, 6) * 36 + 14)))
      : 0;
    const targetH = closingToHide
      ? lastReportedH
      : clamp(Math.ceil(4 + (SHUT + 12) + (showTray ? 6 + rawTrayH : 0) + 8), 72, 360);
    lastReportedH = targetH;

    const rects = [];
    const sb = skin.getBoundingClientRect();
    if (sb.width >= 10 && sb.height >= 10) {{
      rects.push({{
        x: Math.floor(sb.left),
        y: Math.floor(sb.top),
        w: Math.ceil(sb.width),
        h: Math.ceil(sb.height),
        r: Math.min(CORNER, Math.round(sb.height / 2)),
      }});
    }}
    if (showTray) {{
      const tb = tray.getBoundingClientRect();
      if (tb.width >= 20 && tb.height >= 20) {{
        rects.push({{
          x: Math.floor(tb.left),
          y: Math.floor(tb.top),
          w: Math.ceil(tb.width),
          h: Math.ceil(tb.height),
          r: 16,
        }});
      }}
    }}
    const key = targetH + '|' + vw + '|' + rects.map((q) => q.x + ',' + q.y + ',' + q.w + ',' + q.h + ',' + q.r).join(';');
    if (key !== lastGeoKey) {{
      lastGeoKey = key;
      post({{ op: 'palette_geometry', height: targetH, w: vw, h: targetH, rects }});
    }}
  }};

  const renderSpringVars = () => {{
    const span = computeSpan();
    const p = clamp((curW - SHUT) / Math.max(1, Math.max(SHUT, span) - SHUT), 0, 1);
    /* the placeholder and the caret arrive in the last third,
       once there is somewhere for them to be */
    const say = clamp((p - 0.55) / 0.45, 0, 1);
    sek.style.setProperty('--sek-r', CORNER + 'px');
    sek.style.setProperty('--w', curW.toFixed(2) + 'px');
    sek.style.setProperty('--p', p.toFixed(3));
    sek.style.setProperty('--say', say.toFixed(3));
    sek.style.setProperty('--inset', INSET + 'px');
    sek.style.setProperty('--lens', LENS + 'px');
    sek.style.setProperty('--shut', SHUT + 'px');
    sek.style.setProperty('--frame', (Math.max(SHUT, span) + 12) + 'px');
    sek.style.setProperty('--frameh', (SHUT + 12) + 'px');
    root.style.setProperty('--tray-w', Math.max(SHUT, span) + 'px');
    emitGeometry();
  }};

  const driveSpring = (nextTarget) => {{
    targetW = nextTarget;
    if (still) {{
      if (springRaf) {{ cancelAnimationFrame(springRaf); springRaf = 0; }}
      curW = targetW;
      velW = 0;
      renderSpringVars();
      if (closingToHide && !open) {{
        closingToHide = false;
        post({{ op: 'palette_closed' }});
      }}
      return;
    }}
    const {{ k, d }} = springOf(SPRING_TUNE);
    if (springRaf) {{ cancelAnimationFrame(springRaf); springRaf = 0; }}
    springPrev = 0;
    /* Frames, not milliseconds. `dt` is expressed in sixtieths of
       a second and the damping is RAISED to it rather than
       multiplied by it, so a dropped frame decays the same amount
       of energy as the two frames it replaced. The loop parks
       itself the moment the value has settled. */
    const tick = (t) => {{
      const dt = springPrev ? clamp((t - springPrev) / 16.67, 0, 2.5) : 1;
      springPrev = t;
      velW += (targetW - curW) * k * dt;
      velW *= Math.pow(d, dt);
      curW += velW * dt;
      if (Math.abs(targetW - curW) < 0.02 && Math.abs(velW) < 0.02) {{
        curW = targetW;
        velW = 0;
        springRaf = 0;
        renderSpringVars();
        if (closingToHide && !open) {{
          closingToHide = false;
          post({{ op: 'palette_closed' }});
        }}
        return;
      }}
      renderSpringVars();
      springRaf = requestAnimationFrame(tick);
    }};
    springRaf = requestAnimationFrame(tick);
  }};

  const syncDomState = () => {{
    sek.dataset.open = open ? 'true' : 'false';
    sek.dataset.press = press ? 'true' : 'false';
    sek.dataset.busy = busy ? 'true' : 'false';
    field.tabIndex = open ? 0 : -1;
    hit.style.display = open ? 'none' : 'block';
    if (open && items.length > 0) {{
      tray.classList.add('show');
    }} else {{
      tray.classList.remove('show');
    }}
    emitGeometry();
  }};

  /* Compress, then expand, then focus. 90ms is long enough to be
     felt as the object yielding and short enough that nobody waits
     for it. Focus lands with the expansion so the caret is ready
     when the field arrives. */
  const start = (initialQuery) => {{
    closingToHide = false;
    root.classList.remove('closing');
    if (typeof initialQuery === 'string') {{
      field.value = initialQuery;
    }}
    if (open) {{
      driveSpring(Math.max(SHUT, computeSpan()));
      syncDomState();
      field.focus();
      if (field.value) field.setSelectionRange(field.value.length, field.value.length);
      return;
    }}
    press = true;
    leanAt = {{ x: 0, y: 0 }};
    sek.style.setProperty('--lx', '0px');
    sek.style.setProperty('--ly', '0px');
    syncDomState();
    clearTimeout(beatTimer);
    beatTimer = setTimeout(() => {{
      press = false;
      open = true;
      syncDomState();
      driveSpring(Math.max(SHUT, computeSpan()));
      field.focus();
      if (field.value) field.setSelectionRange(field.value.length, field.value.length);
    }}, still ? 0 : 90);
  }};

  const collapse = (hideAfter) => {{
    clearTimeout(beatTimer);
    press = false;
    open = false;
    closingToHide = !!hideAfter;
    if (closingToHide) {{
      root.classList.add('closing');
    }}
    field.blur();
    syncDomState();
    driveSpring(SHUT);
  }};

  /* the lens acknowledges typing without performing it — one
     short beat per burst, not one per character */
  const tapped = () => {{
    busy = true;
    sek.dataset.busy = 'true';
    clearTimeout(restTimer);
    restTimer = setTimeout(() => {{
      busy = false;
      sek.dataset.busy = 'false';
    }}, 340);
  }};

  const renderTray = () => {{
    tray.innerHTML = '';
    if (!items.length) {{
      syncDomState();
      return;
    }}
    selectedIdx = clamp(selectedIdx, 0, items.length - 1);
    const frag = document.createDocumentFragment();
    items.slice(0, 6).forEach((it, idx) => {{
      const row = document.createElement('button');
      row.type = 'button';
      row.className = 'pal-row' + (idx === selectedIdx ? ' active' : '');
      row.setAttribute('role', 'option');
      row.setAttribute('aria-selected', idx === selectedIdx ? 'true' : 'false');

      const badge = document.createElement('span');
      badge.className = 'pal-badge';
      badge.textContent = it.badge || 'Cmd';
      row.appendChild(badge);

      const main = document.createElement('span');
      main.className = 'pal-main';
      const title = document.createElement('span');
      title.className = 'pal-title';
      title.textContent = it.title || '';
      main.appendChild(title);
      if (it.subtitle) {{
        const sub = document.createElement('span');
        sub.className = 'pal-sub';
        sub.textContent = it.subtitle;
        main.appendChild(sub);
      }}
      row.appendChild(main);

      const sh = document.createElement('span');
      sh.className = 'pal-short';
      sh.textContent = it.shortcut || (idx === selectedIdx ? '↵' : '');
      row.appendChild(sh);

      row.addEventListener('mouseenter', () => {{
        if (selectedIdx !== idx) {{
          selectedIdx = idx;
          updateActiveRow();
        }}
      }});
      row.addEventListener('mousedown', (ev) => {{
        ev.preventDefault();
      }});
      row.addEventListener('click', () => {{
        post({{ op: 'palette_pick', index: it.index }});
      }});
      frag.appendChild(row);
    }});
    tray.appendChild(frag);
    syncDomState();
    requestAnimationFrame(emitGeometry);
  }};

  const updateActiveRow = () => {{
    const rows = tray.querySelectorAll('.pal-row');
    rows.forEach((el, i) => {{
      const on = i === selectedIdx;
      el.classList.toggle('active', on);
      el.setAttribute('aria-selected', on ? 'true' : 'false');
      const sh = el.querySelector('.pal-short');
      const item = items[i];
      if (sh && item && !item.shortcut) {{
        sh.textContent = on ? '↵' : '';
      }}
      if (on) {{
        el.scrollIntoView({{ block: 'nearest' }});
      }}
    }});
  }};

  /* ── the magnet ──────────────────────────────────────────
     Measured from the FRAME, which never moves, and not from
     the object, which does. Off entirely once open. */
  const publishLean = () => {{
    leanRaf = 0;
    sek.style.setProperty('--lx', leanAt.x.toFixed(2) + 'px');
    sek.style.setProperty('--ly', leanAt.y.toFixed(2) + 'px');
    emitGeometry();
  }};
  document.addEventListener('pointermove', (e) => {{
    if (open || still) return;
    const b = sek.getBoundingClientRect();
    const k = b.width / (sek.offsetWidth || b.width) || 1;
    const dx = (e.clientX - (b.left + b.width / 2)) / k;
    const dy = (e.clientY - (b.top + b.height / 2)) / k;
    const d = Math.hypot(dx, dy);
    const R = 110;
    if (d > R) {{
      if (leanAt.x || leanAt.y) {{
        leanAt = {{ x: 0, y: 0 }};
        if (!leanRaf) leanRaf = requestAnimationFrame(publishLean);
      }}
      return;
    }}
    const pull = Math.pow(1 - d / R, 1.4) * (2 + (GIVE / 100) * 5);
    leanAt = {{ x: (dx / (d || 1)) * pull, y: (dy / (d || 1)) * pull }};
    if (!leanRaf) leanRaf = requestAnimationFrame(publishLean);
  }}, {{ passive: true }});
  document.addEventListener('pointerleave', () => {{
    if (leanAt.x || leanAt.y) {{
      leanAt = {{ x: 0, y: 0 }};
      if (!leanRaf) leanRaf = requestAnimationFrame(publishLean);
    }}
  }});

  tray.addEventListener('mousedown', (ev) => {{
    ev.preventDefault();
  }});

  hit.addEventListener('click', () => start());

  field.addEventListener('input', () => {{
    tapped();
    selectedIdx = 0;
    post({{ op: 'palette_query', query: field.value }});
  }});

  field.addEventListener('keydown', (e) => {{
    if (e.key === 'Escape') {{
      e.preventDefault();
      field.value = '';
      collapse(true);
      return;
    }}
    if (e.key === 'ArrowDown' || (e.key === 'Tab' && !e.shiftKey)) {{
      if (items.length > 0) {{
        e.preventDefault();
        selectedIdx = (selectedIdx + 1) % Math.min(items.length, 6);
        updateActiveRow();
      }}
      return;
    }}
    if (e.key === 'ArrowUp' || (e.key === 'Tab' && e.shiftKey)) {{
      if (items.length > 0) {{
        e.preventDefault();
        const len = Math.min(items.length, 6);
        selectedIdx = (selectedIdx - 1 + len) % len;
        updateActiveRow();
      }}
      return;
    }}
    if (e.key === 'Enter') {{
      e.preventDefault();
      if (items.length > 0 && items[selectedIdx]) {{
        post({{ op: 'palette_pick', index: items[selectedIdx].index }});
      }} else {{
        post({{ op: 'palette_submit', query: field.value }});
      }}
    }}
  }});

  /* Away with nothing typed and it goes back. Away with
     something typed and it stays: the value IS the reason the
     field exists, and closing over it would either hide it or
     throw it away. */
  field.addEventListener('blur', () => {{
    if (!field.value.trim() && open) {{
      collapse(true);
    }}
  }});

  root.addEventListener('mousedown', (e) => {{
    if ((e.target === root || e.target === sek) && open && !field.value.trim()) {{
      collapse(true);
    }}
  }});

  window.addEventListener('resize', () => {{
    lastGeoKey = '';
    if (open) {{
      driveSpring(Math.max(SHUT, computeSpan()));
    }} else {{
      renderSpringVars();
    }}
  }});

  window.__zenkoPaletteOpen = (initialQuery, initialItems) => {{
    lastGeoKey = '';
    items = Array.isArray(initialItems) ? initialItems : [];
    selectedIdx = 0;
    curW = SHUT;
    velW = 0;
    open = false;
    press = false;
    renderSpringVars();
    renderTray();
    start(typeof initialQuery === 'string' ? initialQuery : '');
  }};

  window.__zenkoPaletteClose = () => {{
    field.value = '';
    collapse(true);
  }};

  window.__zenkoPaletteResults = (nextItems) => {{
    items = Array.isArray(nextItems) ? nextItems : [];
    selectedIdx = 0;
    renderTray();
  }};

  window.__zenkoPaletteStyle = (st) => {{
    if (!st) return;
    if (st.bg) root.style.setProperty('--bg', st.bg);
    if (st.pane) root.style.setProperty('--pane', st.pane);
    if (st.pane_edge) root.style.setProperty('--pane-edge', st.pane_edge);
    if (st.ink) root.style.setProperty('--ink', st.ink);
    if (st.ink_3) root.style.setProperty('--ink-3', st.ink_3);
    if (st.ink_rgb) root.style.setProperty('--ink-rgb', st.ink_rgb);
    if (st.accent) root.style.setProperty('--accent', st.accent);
    if (st.font_ui) {{ root.style.setProperty('--font-ui', st.font_ui); document.body.style.fontFamily = st.font_ui; }}
    if (st.font_mono) root.style.setProperty('--font-mono', st.font_mono);
  }};

  renderSpringVars();
  syncDomState();
  post({{ op: 'palette_ready' }});
}})();
</script>
</body>
</html>"#,
        app_name = ZBROWSER_APP_NAME,
        scheme = scheme,
        bg = bg,
        surface = surface,
        border = border,
        text = text,
        muted = muted,
        accent = accent,
        ink_rgb = ink_rgb,
        font_ui = font.css_stack,
        font_mono = font.mono_stack,
        handler = ZBROWSER_INTERNAL_MSG_HANDLER,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_html_implements_bencho_seek_tokens_and_spring_physics() {
        let mut theme = BrowserThemeColors::default();
        theme.bg = "#0a0a0b".into();
        theme.surface = "#141417".into();
        theme.border = "#26262b".into();
        theme.text = "#f5f5f6".into();
        theme.muted = "#a1a1aa".into();
        theme.accent = "#ea5829".into();

        assert_eq!(hex_to_bare_rgb("#f5f5f6", "0, 0, 0"), "245, 245, 246");
        let html = render_palette_page_html(&theme, "inter");
        assert!(html.contains("bencho.dev/licence"));
        assert!(html.contains(".sek-skin"));
        assert!(html.contains(".sek-lens"));
        assert!(html.contains(".sek-field"));
        assert!(html.contains(".sek-hit"));
        assert!(html.contains("--ink-rgb: 245, 245, 246;"));
        assert!(html.contains("--pane: #141417;"));
        assert!(html.contains("--pane-edge: #26262b;"));
        assert!(html.contains("const springOf = (tune) =>"));
        assert!(html.contains("Math.pow(d, dt)"));
        assert!(html.contains("window.__zenkoPaletteOpen"));
        assert!(html.contains("window.__zenkoPaletteClose"));
        assert!(html.contains("window.__zenkoPaletteStyle"));
        assert!(html.contains("palette_geometry"));
        assert!(!html.contains("box-shadow: 0 12px"));
        assert!(!html.contains("box-shadow: 0 18px"));

        let sync_js = build_palette_style_sync_js(&theme, "openmono");
        assert!(sync_js.contains("__zenkoPaletteStyle"));
        assert!(sync_js.contains("245, 245, 246"));
    }
}
