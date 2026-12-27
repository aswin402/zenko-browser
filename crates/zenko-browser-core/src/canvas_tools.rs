//! Native VisBug + Chris Pederick Web Developer + Link Highlighter Interactive Canvas Toolkit.
//!
//! Generates self-contained, zero-dependency, 60/30/10 theme-matched interactive page scripts:
//! - **VisBug Canvas Dock:** Guides (smart Figma-style pixel distance rulers), Spacing (arrow-key
//!   margin/padding nudger + live CSS export), Move/Nudge, Live Text Copy Edit (`contentEditable`),
//!   Flex/Grid container overlay, and Element Selector/Text Search.
//! - **Web Developer Toggles:** Disable All CSS, Outline Headings (H1–H6), Outline Layout Blocks,
//!   Show Element IDs & Classes, Image Dimensions & Missing Alt Badges, Safe Dummy Form Filler
//!   (never touches password or vault-sealed inputs), and Ahrefs/MozBar-style Link Highlighter
//!   (`Internal`, `External`, `nofollow`, `sponsored`, `ugc`).

use serde::{Deserialize, Serialize};

/// Declarative Web Developer & SEO canvas diagnostic toggle actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CanvasToolAction {
    VisbugToggle,
    DisableCss,
    DisableImages,
    ReloadCss,
    OutlineHeadings,
    OutlineBlocks,
    ShowIdsClasses,
    ShowFormDetails,
    ImageAltOverlay,
    HighlightLinks,
    FillDummyForms,
    ResetAll,
}

impl CanvasToolAction {
    #[must_use]
    pub fn from_str_lossy(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "visbug" | "visbug_toggle" => Some(Self::VisbugToggle),
            "disable_css" => Some(Self::DisableCss),
            "disable_images" => Some(Self::DisableImages),
            "reload_css" => Some(Self::ReloadCss),
            "outline_headings" => Some(Self::OutlineHeadings),
            "outline_blocks" => Some(Self::OutlineBlocks),
            "show_ids_classes" => Some(Self::ShowIdsClasses),
            "show_form_details" => Some(Self::ShowFormDetails),
            "image_alt_overlay" => Some(Self::ImageAltOverlay),
            "highlight_links" => Some(Self::HighlightLinks),
            "fill_dummy_forms" => Some(Self::FillDummyForms),
            "reset_all" => Some(Self::ResetAll),
            _ => None,
        }
    }
}

/// Builds the self-contained VisBug-inspired floating visual design canvas toolbar script
/// inheriting Zenko's 60/30/10 theme tokens (`bg`, `surface`, `border`, `text`, `muted`, `accent`).
#[must_use]
pub fn build_visbug_toolkit_js(
    bg: &str,
    surface: &str,
    border: &str,
    text: &str,
    muted: &str,
    accent: &str,
) -> String {
    let pal = serde_json::json!({
        "bg": bg,
        "surface": surface,
        "border": border,
        "text": text,
        "muted": muted,
        "accent": accent,
    });
    let pal_json = serde_json::to_string(&pal).unwrap_or_else(|_| "{}".into());
    format!(
        r##"(() => {{
  if (window.__zenkoVisbugTeardown) {{
    window.__zenkoVisbugTeardown();
    return {{ active: false }};
  }}
  const P = {pal_json};
  let mode = 'guides'; // guides | spacing | move | text | layout | search
  let selected = null;
  const overlays = [];

  const root = document.createElement('div');
  root.id = '__zenko_visbug_root';
  root.style.cssText = 'position:fixed;left:16px;bottom:16px;z-index:2147483646;display:flex;align-items:center;gap:4px;padding:6px 8px;border-radius:12px;border:1px solid '+P.border+';background:'+P.surface+';color:'+P.text+';font:500 11.5px ui-sans-serif,system-ui,sans-serif;box-shadow:0 12px 32px rgba(0,0,0,.45);';

  const hud = document.createElement('div');
  hud.id = '__zenko_visbug_hud';
  hud.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483645;inset:0;';
  document.documentElement.appendChild(hud);

  const selBox = document.createElement('div');
  selBox.style.cssText = 'position:fixed;pointer-events:none;border:2px solid '+P.accent+';border-radius:3px;display:none;';
  hud.appendChild(selBox);

  const guideSvg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  guideSvg.style.cssText = 'position:fixed;inset:0;width:100vw;height:100vh;pointer-events:none;';
  hud.appendChild(guideSvg);

  const tools = [
    ['guides', 'Guides'],
    ['inspect', 'Inspect'],
    ['spacing', 'Spacing'],
    ['move', 'Move'],
    ['text', 'Edit Text'],
    ['layout', 'Flex/Grid'],
    ['search', 'Search'],
  ];
  const undoStack = [];
  const editedEls = new Set();

  const btns = new Map();
  for (const [id, lbl] of tools) {{
    const b = document.createElement('button');
    b.type = 'button';
    b.textContent = lbl;
    b.style.cssText = 'height:26px;padding:0 9px;border-radius:8px;border:1px solid transparent;background:transparent;color:'+P.muted+';font:600 11px inherit;cursor:pointer;';
    b.onclick = () => setMode(id);
    root.appendChild(b);
    btns.set(id, b);
  }}

  const searchIn = document.createElement('input');
  searchIn.type = 'text';
  searchIn.placeholder = 'CSS selector or text...';
  searchIn.style.cssText = 'display:none;height:26px;width:150px;padding:0 8px;border-radius:8px;border:1px solid '+P.border+';background:'+P.bg+';color:'+P.text+';font:11px inherit;outline:none;';
  root.appendChild(searchIn);

  const info = document.createElement('span');
  info.style.cssText = 'font:500 10.5px ui-monospace,monospace;color:'+P.muted+';padding:0 6px;max-width:240px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;';
  info.textContent = 'Click element · Esc closes';
  root.appendChild(info);

  const copyCssBtn = document.createElement('button');
  copyCssBtn.type = 'button';
  copyCssBtn.textContent = 'Copy CSS';
  copyCssBtn.title = 'Copy live style edits as CSS';
  copyCssBtn.style.cssText = 'height:26px;padding:0 8px;border-radius:8px;border:1px solid '+P.border+';background:'+P.bg+';color:'+P.text+';cursor:pointer;font:600 10.5px inherit;';
  copyCssBtn.onclick = () => {{
    const lines = [];
    editedEls.forEach((el) => {{
      const sel = el.id ? ('#' + el.id) : el.tagName.toLowerCase();
      if (el.getAttribute('style')) lines.push(sel + ' {{ ' + el.getAttribute('style') + ' }}');
    }});
    const out = lines.join('\n') || (selected ? (selected.tagName.toLowerCase() + ' {{ font-size: ' + getComputedStyle(selected).fontSize + '; color: ' + getComputedStyle(selected).color + '; }}') : '/* No edits yet */');
    if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(out).catch(() => {{}});
    copyCssBtn.textContent = 'Copied';
    setTimeout(() => {{ copyCssBtn.textContent = 'Copy CSS'; }}, 900);
  }};
  root.appendChild(copyCssBtn);

  const closeBtn = document.createElement('button');
  closeBtn.type = 'button';
  closeBtn.textContent = '×';
  closeBtn.style.cssText = 'height:26px;width:26px;border-radius:8px;border:1px solid '+P.border+';background:'+P.bg+';color:'+P.text+';cursor:pointer;font:700 13px inherit;';
  closeBtn.onclick = () => teardown();
  root.appendChild(closeBtn);
  document.documentElement.appendChild(root);

  function paintSelected() {{
    if (!selected || !document.contains(selected)) {{ selBox.style.display = 'none'; return; }}
    const r = selected.getBoundingClientRect();
    selBox.style.display = 'block';
    selBox.style.left = r.left + 'px';
    selBox.style.top = r.top + 'px';
    selBox.style.width = r.width + 'px';
    selBox.style.height = r.height + 'px';
  }}

  function clearLayoutOverlays() {{
    while (overlays.length) overlays.pop().remove();
  }}

  function renderLayoutBoxes() {{
    clearLayoutOverlays();
    document.querySelectorAll('*').forEach((el) => {{
      if (overlays.length >= 60 || root.contains(el)) return;
      const cs = getComputedStyle(el);
      if (cs.display !== 'flex' && cs.display !== 'inline-flex' && cs.display !== 'grid' && cs.display !== 'inline-grid') return;
      const r = el.getBoundingClientRect();
      if (r.width < 12 || r.height < 12) return;
      const box = document.createElement('div');
      box.style.cssText = 'position:fixed;pointer-events:none;left:'+r.left+'px;top:'+r.top+'px;width:'+r.width+'px;height:'+r.height+'px;border:1px dashed '+P.accent+';z-index:2147483644;';
      const tag = document.createElement('span');
      tag.textContent = cs.display + (cs.gap && cs.gap !== 'normal' ? ' gap:' + cs.gap : '');
      tag.style.cssText = 'position:absolute;top:0;left:0;background:'+P.accent+';color:'+P.bg+';font:700 9px ui-monospace,monospace;padding:1px 4px;';
      box.appendChild(tag);
      hud.appendChild(box);
      overlays.push(box);
    }});
  }}

  function setMode(next) {{
    mode = next;
    guideSvg.innerHTML = '';
    clearLayoutOverlays();
    searchIn.style.display = mode === 'search' ? 'inline-block' : 'none';
    for (const [id, b] of btns.entries()) {{
      const on = id === mode;
      b.style.background = on ? P.bg : 'transparent';
      b.style.borderColor = on ? P.accent : 'transparent';
      b.style.color = on ? P.accent : P.muted;
    }}
    if (mode === 'layout') renderLayoutBoxes();
    if (mode === 'search') searchIn.focus();
    const hints = {{
      guides: 'Click A, hover B for px gap',
      inspect: 'Click element for font, color & ARIA',
      spacing: 'Arrows: padding · Alt+Arrows: margin · Ctrl+Z undo',
      move: 'Arrows: nudge position (Shift=10px) · Ctrl+Z undo',
      text: 'Click any text to edit live',
      layout: 'Flex & Grid containers outlined',
      search: 'Type selector or text'
    }};
    info.textContent = hints[mode] || '';
  }}

  function drawLine(x1, y1, x2, y2, label) {{
    const ns = 'http://www.w3.org/2000/svg';
    const l = document.createElementNS(ns, 'line');
    l.setAttribute('x1', x1); l.setAttribute('y1', y1); l.setAttribute('x2', x2); l.setAttribute('y2', y2);
    l.setAttribute('stroke', P.accent); l.setAttribute('stroke-width', '1.5');
    guideSvg.appendChild(l);
    const t = document.createElementNS(ns, 'text');
    t.setAttribute('x', String((x1 + x2) / 2 + 4)); t.setAttribute('y', String((y1 + y2) / 2 - 4));
    t.setAttribute('fill', P.accent); t.setAttribute('font-size', '10.5'); t.setAttribute('font-weight', '700');
    t.setAttribute('font-family', 'ui-monospace,monospace');
    t.textContent = label;
    guideSvg.appendChild(t);
  }}

  function onMove(e) {{
    if (mode !== 'guides' || !selected) return;
    const tgt = document.elementFromPoint(e.clientX, e.clientY);
    if (!tgt || tgt === selected || root.contains(tgt) || hud.contains(tgt)) return;
    const a = selected.getBoundingClientRect();
    const b = tgt.getBoundingClientRect();
    guideSvg.innerHTML = '';
    const midY = (Math.max(a.top, b.top) + Math.min(a.bottom, b.bottom)) / 2 || (a.top + a.height / 2);
    const midX = (Math.max(a.left, b.left) + Math.min(a.right, b.right)) / 2 || (a.left + a.width / 2);
    if (b.left > a.right) drawLine(a.right, midY, b.left, midY, Math.round(b.left - a.right) + 'px');
    else if (a.left > b.right) drawLine(b.right, midY, a.left, midY, Math.round(a.left - b.right) + 'px');
    if (b.top > a.bottom) drawLine(midX, a.bottom, midX, b.top, Math.round(b.top - a.bottom) + 'px');
    else if (a.top > b.bottom) drawLine(midX, b.bottom, midX, a.top, Math.round(a.top - b.bottom) + 'px');
    info.textContent = Math.round(b.width) + '×' + Math.round(b.height) + 'px';
  }}

  function onClick(e) {{
    if (root.contains(e.target) || hud.contains(e.target)) return;
    e.preventDefault();
    e.stopPropagation();
    selected = e.target;
    paintSelected();
    if (mode === 'text') {{
      selected.contentEditable = 'true';
      selected.focus();
      info.textContent = 'Editing text live';
    }} else if (mode === 'inspect') {{
      const cs = getComputedStyle(selected);
      const role = selected.getAttribute('role') || selected.tagName.toLowerCase();
      const fam = cs.fontFamily.split(',')[0].split('"').join('').split("'").join('').trim();
      info.textContent = role + ' · ' + cs.fontSize + ' ' + fam + ' · ' + cs.color;
    }} else {{
      const cs = getComputedStyle(selected);
      info.textContent = selected.tagName.toLowerCase() + ' · ' + Math.round(selected.getBoundingClientRect().width) + '×' + Math.round(selected.getBoundingClientRect().height) + ' · pad ' + cs.paddingTop;
    }}
  }}

  function onKey(e) {{
    if (e.key === 'Escape') {{ teardown(); return; }}
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z' && undoStack.length) {{
      e.preventDefault();
      const prev = undoStack.pop();
      if (prev && prev.el) {{
        prev.el.style[prev.prop] = prev.oldVal;
        paintSelected();
        info.textContent = 'Undid ' + prev.prop;
      }}
      return;
    }}
    if (!selected || mode === 'text' || document.activeElement === searchIn) return;
    const step = e.shiftKey ? 10 : 1;
    if (mode === 'spacing' && ['ArrowUp','ArrowDown','ArrowLeft','ArrowRight'].includes(e.key)) {{
      e.preventDefault();
      const prop = e.altKey ? 'margin' : 'padding';
      const side = e.key === 'ArrowUp' ? 'Top' : e.key === 'ArrowDown' ? 'Bottom' : e.key === 'ArrowLeft' ? 'Left' : 'Right';
      const fullProp = prop + side;
      undoStack.push({{ el: selected, prop: fullProp, oldVal: selected.style[fullProp] || '' }});
      editedEls.add(selected);
      const cur = parseFloat(getComputedStyle(selected)[fullProp]) || 0;
      const next = Math.max(0, cur + (e.ctrlKey ? -step : step));
      selected.style[fullProp] = next + 'px';
      paintSelected();
      info.textContent = prop + '-' + side.toLowerCase() + ': ' + next + 'px';
    }} else if (mode === 'move' && ['ArrowUp','ArrowDown','ArrowLeft','ArrowRight'].includes(e.key)) {{
      e.preventDefault();
      undoStack.push({{ el: selected, prop: 'transform', oldVal: selected.style.transform || '' }});
      editedEls.add(selected);
      const dx = Number(selected.dataset.__zvbX || 0) + (e.key === 'ArrowRight' ? step : e.key === 'ArrowLeft' ? -step : 0);
      const dy = Number(selected.dataset.__zvbY || 0) + (e.key === 'ArrowDown' ? step : e.key === 'ArrowUp' ? -step : 0);
      selected.dataset.__zvbX = String(dx);
      selected.dataset.__zvbY = String(dy);
      selected.style.transform = `translate(${{dx}}px, ${{dy}}px)`;
      paintSelected();
      info.textContent = `translate(${{dx}}px, ${{dy}}px)`;
    }}
  }}

  searchIn.addEventListener('input', () => {{
    clearLayoutOverlays();
    const q = searchIn.value.trim();
    if (!q) {{ info.textContent = '0 matches'; return; }}
    let els = [];
    try {{ els = Array.from(document.querySelectorAll(q)).slice(0, 40); }} catch (_) {{}}
    if (!els.length) {{
      const ql = q.toLowerCase();
      els = Array.from(document.querySelectorAll('a,button,h1,h2,h3,p,span,div,li,input'))
        .filter((el) => !root.contains(el) && (el.textContent || '').toLowerCase().includes(ql))
        .slice(0, 30);
    }}
    els.forEach((el) => {{
      const r = el.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) return;
      const box = document.createElement('div');
      box.style.cssText = 'position:fixed;pointer-events:none;left:'+r.left+'px;top:'+r.top+'px;width:'+r.width+'px;height:'+r.height+'px;border:1.5px solid '+P.accent+';background:rgba(234,88,41,0.12);';
      hud.appendChild(box);
      overlays.push(box);
    }});
    info.textContent = els.length + ' match(es)';
  }});

  document.addEventListener('mousemove', onMove, true);
  document.addEventListener('click', onClick, true);
  document.addEventListener('keydown', onKey, true);
  setMode('guides');

  function teardown() {{
    document.removeEventListener('mousemove', onMove, true);
    document.removeEventListener('click', onClick, true);
    document.removeEventListener('keydown', onKey, true);
    clearLayoutOverlays();
    root.remove();
    hud.remove();
    delete window.__zenkoVisbugTeardown;
  }}
  window.__zenkoVisbugTeardown = teardown;
  return {{ active: true }};
}})()"##
    )
}

/// Builds a self-contained Chris Pederick Web Developer / Ahrefs-MozBar Link Highlighter toggle script.
#[must_use]
pub fn build_webdev_action_js(action: CanvasToolAction, accent_hex: &str) -> String {
    let acc = serde_json::to_string(accent_hex).unwrap_or_else(|_| "\"#ea5829\"".into());
    match action {
        CanvasToolAction::VisbugToggle => {
            build_visbug_toolkit_js("#0a0a0b", "#141417", "#26262b", "#f5f5f6", "#a1a1aa", accent_hex)
        }
        CanvasToolAction::DisableCss => r##"(() => {
  const off = !window.__zenkoCssDisabled;
  window.__zenkoCssDisabled = off;
  for (const sheet of Array.from(document.styleSheets || [])) {
    try { sheet.disabled = off; } catch (_) {}
  }
  document.querySelectorAll('style, link[rel="stylesheet"]').forEach((el) => { el.disabled = off; });
  return { disabled: off };
})()"##.into(),
        CanvasToolAction::DisableImages => format!(
            r##"(() => {{
  const id = '__zenko_wd_noimg';
  const cur = document.getElementById(id);
  if (cur) {{
    cur.remove();
    document.querySelectorAll('[data-zenko-alt-badge]').forEach((b) => b.remove());
    return {{ active: false }};
  }}
  const st = document.createElement('style');
  st.id = id;
  st.textContent = 'img, picture, svg, video {{ visibility: hidden !important; }}';
  document.head.appendChild(st);
  const ACC = {acc};
  let n = 0;
  document.querySelectorAll('img').forEach((img) => {{
    if (n >= 80) return;
    const alt = (img.getAttribute('alt') || '').trim();
    const badge = document.createElement('span');
    badge.setAttribute('data-zenko-alt-badge', '1');
    badge.textContent = alt ? ('[IMG: ' + alt.slice(0, 40) + ']') : '[IMG: missing alt]';
    badge.style.cssText = 'display:inline-block;padding:1px 5px;margin:2px;border-radius:4px;background:#141417;color:'+(alt?'#f5f5f6':ACC)+';border:1px solid '+ACC+';font:600 10px ui-monospace,monospace;';
    img.insertAdjacentElement('afterend', badge);
    n++;
  }});
  return {{ active: true, count: n }};
}})()"##
        ),
        CanvasToolAction::ReloadCss => r##"(() => {
  let reloaded = 0;
  const ts = String(Date.now());
  document.querySelectorAll('link[rel="stylesheet"][href]').forEach((el) => {
    try {
      const u = new URL(el.href, location.href);
      u.searchParams.set('__zcss', ts);
      el.href = u.toString();
      reloaded++;
    } catch (_) {}
  });
  return { reloaded };
})()"##.into(),
        CanvasToolAction::OutlineHeadings => format!(
            r##"(() => {{
  const id = '__zenko_wd_headings';
  const cur = document.getElementById(id);
  if (cur) {{ cur.remove(); return {{ active: false }}; }}
  const host = document.createElement('div');
  host.id = id;
  host.style.cssText = 'position:absolute;top:0;left:0;width:0;height:0;pointer-events:none;z-index:2147483644;';
  const ACC = {acc};
  const sx = window.scrollX || 0, sy = window.scrollY || 0;
  let n = 0;
  document.querySelectorAll('h1,h2,h3,h4,h5,h6').forEach((h) => {{
    if (n >= 80) return;
    const r = h.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) return;
    n++;
    const box = document.createElement('div');
    box.style.cssText = 'position:absolute;left:'+(r.left+sx)+'px;top:'+(r.top+sy)+'px;width:'+r.width+'px;height:'+r.height+'px;border:1.5px solid '+ACC+';';
    const b = document.createElement('span');
    b.textContent = h.tagName;
    b.style.cssText = 'position:absolute;top:-15px;left:0;background:'+ACC+';color:#0a0a0b;font:700 10px ui-monospace,monospace;padding:0 4px;border-radius:3px;';
    box.appendChild(b); host.appendChild(box);
  }});
  document.documentElement.appendChild(host);
  return {{ active: true, count: n }};
}})()"##
        ),
        CanvasToolAction::OutlineBlocks => format!(
            r##"(() => {{
  const id = '__zenko_wd_blocks';
  const cur = document.getElementById(id);
  if (cur) {{ cur.remove(); return {{ active: false }}; }}
  const st = document.createElement('style');
  st.id = id;
  st.textContent = 'header,nav,main,section,article,aside,footer,div,form,table{{outline:1px solid color-mix(in srgb, {accent_hex} 55%, transparent) !important;}}';
  document.head.appendChild(st);
  return {{ active: true }};
}})()"##
        ),
        CanvasToolAction::ShowIdsClasses => format!(
            r##"(() => {{
  const id = '__zenko_wd_idcls';
  const cur = document.getElementById(id);
  if (cur) {{ cur.remove(); return {{ active: false }}; }}
  const host = document.createElement('div');
  host.id = id;
  host.style.cssText = 'position:absolute;top:0;left:0;width:0;height:0;pointer-events:none;z-index:2147483644;';
  const ACC = {acc};
  const sx = window.scrollX || 0, sy = window.scrollY || 0;
  let n = 0;
  document.querySelectorAll('[id], [class]').forEach((el) => {{
    if (n >= 70) return;
    const r = el.getBoundingClientRect();
    if (r.width < 24 || r.height < 14) return;
    const clsParts = typeof el.className === 'string' ? el.className.trim().split(' ').filter(Boolean).slice(0,2) : [];
    const lbl = (el.id ? '#' + el.id : '') + (clsParts.length ? '.' + clsParts.join('.') : '');
    if (!lbl) return;
    n++;
    const tag = document.createElement('span');
    tag.textContent = lbl.slice(0, 36);
    tag.style.cssText = 'position:absolute;left:'+(r.left+sx)+'px;top:'+(r.top+sy)+'px;background:#141417;color:'+ACC+';border:1px solid '+ACC+';font:600 9.5px ui-monospace,monospace;padding:0 4px;border-radius:3px;white-space:nowrap;';
    host.appendChild(tag);
  }});
  document.documentElement.appendChild(host);
  return {{ active: true, count: n }};
}})()"##
        ),
        CanvasToolAction::ShowFormDetails => format!(
            r##"(() => {{
  const id = '__zenko_wd_forms';
  const cur = document.getElementById(id);
  if (cur) {{ cur.remove(); return {{ active: false }}; }}
  const host = document.createElement('div');
  host.id = id;
  host.style.cssText = 'position:absolute;top:0;left:0;width:0;height:0;pointer-events:none;z-index:2147483644;';
  const ACC = {acc};
  const sx = window.scrollX || 0, sy = window.scrollY || 0;
  let forms = 0, inputs = 0;
  document.querySelectorAll('form').forEach((f) => {{
    if (forms >= 20) return;
    const r = f.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) return;
    forms++;
    const tag = document.createElement('span');
    const m = (f.getAttribute('method') || 'GET').toUpperCase();
    const act = (f.getAttribute('action') || '(same-page)').slice(0, 48);
    tag.textContent = 'FORM ' + m + ' → ' + act;
    tag.style.cssText = 'position:absolute;left:'+(r.left+sx)+'px;top:'+Math.max(0, r.top+sy-16)+'px;background:'+ACC+';color:#0a0a0b;font:700 9.5px ui-monospace,monospace;padding:1px 5px;border-radius:3px;white-space:nowrap;';
    host.appendChild(tag);
  }});
  document.querySelectorAll('input, select, textarea').forEach((el) => {{
    if (inputs >= 80) return;
    const r = el.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) return;
    inputs++;
    const t = (el.getAttribute('type') || el.tagName.toLowerCase()).toLowerCase();
    const nm = el.getAttribute('name') || el.id || '(unnamed)';
    const tag = document.createElement('span');
    tag.textContent = t + ' · ' + nm.slice(0, 28);
    tag.style.cssText = 'position:absolute;left:'+(r.left+sx)+'px;top:'+(r.top+sy)+'px;background:#141417;color:#f5f5f6;border:1px solid '+ACC+';font:600 9px ui-monospace,monospace;padding:0 4px;border-radius:3px;white-space:nowrap;';
    host.appendChild(tag);
  }});
  document.documentElement.appendChild(host);
  return {{ active: true, forms, inputs }};
}})()"##
        ),
        CanvasToolAction::ImageAltOverlay => format!(
            r##"(() => {{
  const id = '__zenko_wd_imgalt';
  const cur = document.getElementById(id);
  if (cur) {{ cur.remove(); return {{ active: false }}; }}
  const host = document.createElement('div');
  host.id = id;
  host.style.cssText = 'position:absolute;top:0;left:0;width:0;height:0;pointer-events:none;z-index:2147483644;';
  const ACC = {acc};
  const sx = window.scrollX || 0, sy = window.scrollY || 0;
  let n = 0;
  document.querySelectorAll('img').forEach((img) => {{
    if (n >= 80) return;
    const r = img.getBoundingClientRect();
    if (r.width < 12 || r.height < 12) return;
    n++;
    const missing = !img.hasAttribute('alt');
    const alt = (img.getAttribute('alt') || '').trim();
    const tag = document.createElement('div');
    tag.textContent = `${{img.naturalWidth}}×${{img.naturalHeight}} · ${{missing ? 'MISSING ALT' : alt ? 'alt="' + alt.slice(0, 28) + '"' : 'alt="" (decorative)'}}`;
    tag.style.cssText = 'position:absolute;left:'+(r.left+sx)+'px;top:'+(r.top+sy)+'px;background:'+(missing ? ACC : '#141417')+';color:'+(missing ? '#0a0a0b' : '#f5f5f6')+';border:1px solid '+ACC+';font:700 10px ui-monospace,monospace;padding:2px 5px;border-radius:4px;white-space:nowrap;';
    host.appendChild(tag);
  }});
  document.documentElement.appendChild(host);
  return {{ active: true, count: n }};
}})()"##
        ),
        CanvasToolAction::HighlightLinks => format!(
            r##"(() => {{
  const id = '__zenko_wd_links';
  const cur = document.getElementById(id);
  if (cur) {{ cur.remove(); return {{ active: false }}; }}
  const host = document.createElement('div');
  host.id = id;
  host.style.cssText = 'position:absolute;top:0;left:0;width:0;height:0;pointer-events:none;z-index:2147483644;';
  const ACC = {acc};
  const sx = window.scrollX || 0, sy = window.scrollY || 0;
  const h = location.hostname.toLowerCase();
  let c = {{ internal: 0, external: 0, nofollow: 0 }};
  document.querySelectorAll('a[href]').forEach((a) => {{
    const r = a.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) return;
    const rel = (a.getAttribute('rel') || '').toLowerCase();
    const nf = rel.includes('nofollow') || rel.includes('sponsored') || rel.includes('ugc');
    let ext = false;
    try {{ ext = new URL(a.href, location.href).hostname.toLowerCase() !== h; }} catch (_) {{}}
    if (nf) c.nofollow++; else if (ext) c.external++; else c.internal++;
    if (c.internal + c.external + c.nofollow > 220) return;
    const box = document.createElement('div');
    const col = nf ? ACC : (ext ? '#f5f5f6' : '#a1a1aa');
    const sty = nf ? 'dashed' : 'solid';
    box.style.cssText = 'position:absolute;left:'+(r.left+sx)+'px;top:'+(r.top+sy)+'px;width:'+r.width+'px;height:'+r.height+'px;border:1.5px '+sty+' '+col+';border-radius:2px;';
    host.appendChild(box);
  }});
  const leg = document.createElement('div');
  leg.textContent = `Links · Internal: ${{c.internal}} · External: ${{c.external}} · Nofollow/UGC: ${{c.nofollow}}`;
  leg.style.cssText = 'position:fixed;right:16px;bottom:16px;background:#141417;color:#f5f5f6;border:1px solid '+ACC+';padding:6px 10px;border-radius:10px;font:600 11px ui-monospace,monospace;z-index:2147483645;';
  host.appendChild(leg);
  document.documentElement.appendChild(host);
  return {{ active: true, counts: c }};
}})()"##
        ),
        CanvasToolAction::FillDummyForms => r##"(() => {
  let filled = 0;
  document.querySelectorAll('input, textarea, select').forEach((el) => {
    if (el.disabled || el.readOnly) return;
    const t = (el.getAttribute('type') || el.tagName.toLowerCase()).toLowerCase();
    if (['password', 'hidden', 'submit', 'button', 'reset', 'file'].includes(t)) return;
    if (el.dataset && (el.dataset.zenkoSealed || el.dataset.zenkoVault)) return;
    if (el.tagName === 'SELECT' && el.options && el.options.length > 1) {
      el.selectedIndex = 1; filled++;
    } else if (t === 'checkbox' || t === 'radio') {
      el.checked = true; filled++;
    } else if (t === 'email') {
      el.value = 'qa.tester@example.invalid'; filled++;
    } else if (t === 'url') {
      el.value = 'https://example.com'; filled++;
    } else if (t === 'tel') {
      el.value = '+1-555-0100'; filled++;
    } else if (t === 'number') {
      el.value = '42'; filled++;
    } else if (t === 'date') {
      el.value = '2026-12-27'; filled++;
    } else if (!el.value) {
      el.value = 'Zenko Sample Input'; filled++;
    }
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  });
  return { filled };
})()"##.into(),
        CanvasToolAction::ResetAll => r##"(() => {
  if (window.__zenkoVisbugTeardown) window.__zenkoVisbugTeardown();
  for (const id of ['__zenko_wd_headings','__zenko_wd_blocks','__zenko_wd_idcls','__zenko_wd_forms','__zenko_wd_imgalt','__zenko_wd_noimg','__zenko_wd_links','__zenko_tab_order_ov','__zenko_vision_svg']) {
    document.getElementById(id)?.remove();
  }
  document.querySelectorAll('[data-zenko-alt-badge]').forEach((b) => b.remove());
  if (window.__zenkoVisionActive) {
    document.documentElement.style.filter = '';
    window.__zenkoVisionActive = false;
  }
  if (window.__zenkoCssDisabled) {
    window.__zenkoCssDisabled = false;
    for (const s of Array.from(document.styleSheets || [])) { try { s.disabled = false; } catch (_) {} }
    document.querySelectorAll('style, link[rel="stylesheet"]').forEach((el) => { el.disabled = false; });
  }
  return { reset: true };
})()"##.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_tools_scripts_are_well_formed_and_parse_actions() {
        assert_eq!(CanvasToolAction::from_str_lossy("visbug"), Some(CanvasToolAction::VisbugToggle));
        assert_eq!(CanvasToolAction::from_str_lossy("highlight_links"), Some(CanvasToolAction::HighlightLinks));
        let vb = build_visbug_toolkit_js("#0a0a0b", "#141417", "#26262b", "#f5f5f6", "#a1a1aa", "#ea5829");
        assert!(vb.contains("__zenkoVisbugTeardown"));
        assert!(vb.contains("Flex/Grid"));
        let hl = build_webdev_action_js(CanvasToolAction::HighlightLinks, "#ea5829");
        assert!(hl.contains("nofollow"));
        let df = build_webdev_action_js(CanvasToolAction::FillDummyForms, "#ea5829");
        assert!(df.contains("password"));
    }
}
