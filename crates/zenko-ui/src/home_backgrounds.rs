//! Official React Bits (`@react-bits/*-TS-TW`) WebGL2 / OGL / Three / Canvas2D animated
//! background assets and zero-dependency micro-hook runtime powering `zenko://home` and
//! `zenko://settings`.
//!
//! Architecture:
//! - All 26 official React Bits components are pre-compiled into minified, gzip-compressed
//!   browser IIFE bundles (`assets/backgrounds/<id>.js.gz`, ~312 KB total across all 26).
//! - At runtime there is ZERO Node.js, ZERO React/ReactDOM bundle, and ZERO network access:
//!   only the single active background is decompressed on demand via `zenko://bg/<id>.js`
//!   (or inlined on frame 0 for `zenko://home`), leaving inactive backgrounds at `0 KB` RAM.
//! - A tiny (~2.5 KB) zero-dependency hook & DOM reconciler (`window.__zenkoRB`) executes the
//!   exact upstream GLSL shaders, interactive cursor/ripple physics, and cleanup lifecycles.

use flate2::read::GzDecoder;
use std::io::Read;

/// Declarative registry table mapping every animated `ZBROWSER_HOME_BACKDROPS` ID to its
/// gzip-compressed official React Bits component bundle.
const REACT_BITS_BG_ASSETS: &[(&str, &[u8])] = &[
    ("antigravity", include_bytes!("../assets/backgrounds/antigravity.js.gz")),
    ("particle_rays", include_bytes!("../assets/backgrounds/particle_rays.js.gz")),
    ("gradient_ascii", include_bytes!("../assets/backgrounds/gradient_ascii.js.gz")),
    ("pattern_waves", include_bytes!("../assets/backgrounds/pattern_waves.js.gz")),
    ("ghost_fibers", include_bytes!("../assets/backgrounds/ghost_fibers.js.gz")),
    ("topography", include_bytes!("../assets/backgrounds/topography.js.gz")),
    ("light_tunnel", include_bytes!("../assets/backgrounds/light_tunnel.js.gz")),
    ("lightfall", include_bytes!("../assets/backgrounds/lightfall.js.gz")),
    ("light_pillar", include_bytes!("../assets/backgrounds/light_pillar.js.gz")),
    ("silk", include_bytes!("../assets/backgrounds/silk.js.gz")),
    ("side_rays", include_bytes!("../assets/backgrounds/side_rays.js.gz")),
    ("light_rays", include_bytes!("../assets/backgrounds/light_rays.js.gz")),
    ("pixel_blast", include_bytes!("../assets/backgrounds/pixel_blast.js.gz")),
    ("line_waves", include_bytes!("../assets/backgrounds/line_waves.js.gz")),
    ("soft_aurora", include_bytes!("../assets/backgrounds/soft_aurora.js.gz")),
    ("particles", include_bytes!("../assets/backgrounds/particles.js.gz")),
    ("grainient", include_bytes!("../assets/backgrounds/grainient.js.gz")),
    ("grid_scan", include_bytes!("../assets/backgrounds/grid_scan.js.gz")),
    ("pixel_snow", include_bytes!("../assets/backgrounds/pixel_snow.js.gz")),
    ("lightning", include_bytes!("../assets/backgrounds/lightning.js.gz")),
    ("prismatic_burst", include_bytes!("../assets/backgrounds/prismatic_burst.js.gz")),
    ("galaxy", include_bytes!("../assets/backgrounds/galaxy.js.gz")),
    ("dither", include_bytes!("../assets/backgrounds/dither.js.gz")),
    ("hyperspeed", include_bytes!("../assets/backgrounds/hyperspeed.js.gz")),
    ("letter_glitch", include_bytes!("../assets/backgrounds/letter_glitch.js.gz")),
    ("shape_grid", include_bytes!("../assets/backgrounds/shape_grid.js.gz")),
];

/// Returns `true` if `id` is one of the 26 bundled animated React Bits backgrounds.
pub fn is_animated_background_id(id: &str) -> bool {
    let needle = id.trim();
    REACT_BITS_BG_ASSETS.iter().any(|(k, _)| *k == needle)
}

/// Decompresses the exact official React Bits JavaScript bundle for `id` (or `None` if unknown).
/// Accepts either `"soft_aurora"` or `"soft_aurora.js"`.
pub fn decompress_background_js(raw_id: &str) -> Option<String> {
    let trimmed = raw_id
        .trim()
        .trim_start_matches('/')
        .strip_suffix(".js")
        .unwrap_or_else(|| raw_id.trim().trim_start_matches('/'));
    let (_, gz_bytes) = REACT_BITS_BG_ASSETS.iter().find(|(k, _)| *k == trimmed)?;
    let mut decoder = GzDecoder::new(*gz_bytes);
    let mut out = String::new();
    decoder.read_to_string(&mut out).ok()?;
    Some(out)
}

/// Scoped layout CSS utility classes matching the minimal Tailwind positioning utilities
/// used by React Bits background wrappers (`relative`, `absolute`, `inset-0`, `h-full`, `w-full`, etc.).
pub const ZENKO_HOME_BG_HOST_CSS: &str = r#"
.bg-rb-host {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  overflow: hidden;
  opacity: 0;
  transition: opacity 280ms ease;
}
.bg-rb-host .relative { position: relative; }
.bg-rb-host .absolute { position: absolute; }
.bg-rb-host .inset-0 { top: 0; right: 0; bottom: 0; left: 0; }
.bg-rb-host .top-0 { top: 0; }
.bg-rb-host .left-0 { left: 0; }
.bg-rb-host .block { display: block; }
.bg-rb-host .w-full { width: 100%; }
.bg-rb-host .h-full { height: 100%; }
.bg-rb-host .overflow-hidden { overflow: hidden; }
.bg-rb-host .pointer-events-none { pointer-events: none; }
"#;

/// Compact zero-dependency micro-hook runtime (`window.__zenkoRB`) + dynamic `zenko://bg/<id>.js`
/// loader & controller (`window.__zenkoMountHomeBg(hostEl)`).
pub const ZENKO_HOME_BACKGROUNDS_JS: &str = r##"(function(){
if (window.__zenkoMountHomeBg) return;

const FRAG = Symbol.for('zenko.rb.fragment');
const UNITLESS = new Set([
  'opacity', 'zIndex', 'flex', 'flexGrow', 'flexShrink', 'fontWeight',
  'lineHeight', 'order', 'scale', 'zoom', 'aspectRatio'
]);
const ANIM_IDS = new Set([
  'antigravity','particle_rays','gradient_ascii','pattern_waves','ghost_fibers',
  'topography','light_tunnel','lightfall','light_pillar','silk','side_rays',
  'light_rays','pixel_blast','line_waves','soft_aurora','particles','grainient',
  'grid_scan','pixel_snow','lightning','prismatic_burst','galaxy','dither',
  'hyperspeed','letter_glitch','shape_grid'
]);
const MODE_KIND = {
  hyperspeed: 'theme',
  dither: 'dither',
  pattern_waves: 'pattern_waves',
  shape_grid: 'shape_grid',
  grid_scan: 'grid_scan'
};

let activeInst = null;

function depsChanged(prev, next) {
  if (!prev || !next || prev.length !== next.length) return true;
  for (let i = 0; i < prev.length; i++) {
    if (!Object.is(prev[i], next[i])) return true;
  }
  return false;
}

function flattenChildren(input, out) {
  if (input == null || input === false || input === true) return;
  if (Array.isArray(input)) {
    for (let i = 0; i < input.length; i++) flattenChildren(input[i], out);
  } else {
    out.push(input);
  }
}

function jsx(type, props) {
  const p = props || {};
  const kids = [];
  if (p.children !== undefined) flattenChildren(p.children, kids);
  return { t: type, p, c: kids };
}

function createElement(type, props, ...rest) {
  const p = props ? Object.assign({}, props) : {};
  if (rest.length === 1) p.children = rest[0];
  else if (rest.length > 1) p.children = rest;
  return jsx(type, p);
}

function applyStyle(el, styleObj) {
  el.removeAttribute('style');
  if (!styleObj || typeof styleObj !== 'object') return;
  for (const [k, v] of Object.entries(styleObj)) {
    if (v == null || v === false) continue;
    if (k.startsWith('--')) {
      el.style.setProperty(k, String(v));
    } else {
      const val = (typeof v === 'number' && v !== 0 && !UNITLESS.has(k)) ? (v + 'px') : String(v);
      try { el.style[k] = val; } catch (_) {}
    }
  }
}

function applyProps(el, nextProps, prevProps) {
  const prev = prevProps || {};
  for (const k of Object.keys(prev)) {
    if (k === 'children' || k === 'key' || k === 'ref' || k === 'style') continue;
    if (!(k in nextProps)) {
      if (k === 'className') el.className = '';
      else if (k.startsWith('on') && typeof prev[k] === 'function') {
        el.removeEventListener(k.slice(2).toLowerCase(), prev[k]);
      } else {
        el.removeAttribute(k);
      }
    }
  }
  for (const [k, v] of Object.entries(nextProps)) {
    if (k === 'children' || k === 'key') continue;
    if (k === 'ref') {
      if (typeof v === 'function') v(el);
      else if (v && typeof v === 'object') v.current = el;
      continue;
    }
    if (k === 'style') {
      applyStyle(el, v);
      continue;
    }
    if (k === 'className') {
      el.className = v || '';
      continue;
    }
    if (k.startsWith('on') && typeof v === 'function') {
      const ev = k.slice(2).toLowerCase();
      if (prev[k] !== v) {
        if (typeof prev[k] === 'function') el.removeEventListener(ev, prev[k]);
        el.addEventListener(ev, v);
      }
      continue;
    }
    if (v == null || v === false) {
      el.removeAttribute(k);
    } else if (v === true) {
      if (k in el) { try { el[k] = true; } catch (_) {} }
      el.setAttribute(k, '');
    } else {
      if (k === 'width' || k === 'height' || k === 'tabIndex' || k === 'muted' || k === 'playsInline' || k === 'autoPlay') {
        try { el[k] = v; } catch (_) {}
      }
      el.setAttribute(k, String(v));
    }
  }
}

function renderVNode(parent, vnode, existingNode) {
  if (vnode == null || vnode === false || vnode === true) {
    if (existingNode && existingNode.__rb) existingNode.remove();
    return null;
  }
  if (typeof vnode === 'string' || typeof vnode === 'number') {
    const txt = String(vnode);
    if (existingNode && existingNode.nodeType === 3) {
      if (existingNode.nodeValue !== txt) existingNode.nodeValue = txt;
      return existingNode;
    }
    const tn = document.createTextNode(txt);
    tn.__rb = 1;
    if (existingNode && existingNode.__rb) parent.replaceChild(tn, existingNode);
    else parent.appendChild(tn);
    return tn;
  }
  if (vnode.t === FRAG) {
    const managed = Array.from(parent.childNodes).filter((n) => n.__rb);
    for (let i = 0; i < vnode.c.length; i++) {
      renderVNode(parent, vnode.c[i], managed[i] || null);
    }
    for (let i = vnode.c.length; i < managed.length; i++) managed[i].remove();
    return null;
  }
  if (typeof vnode.t === 'function') {
    return renderVNode(parent, vnode.t(vnode.p), existingNode);
  }
  const tag = String(vnode.t);
  let el;
  if (existingNode && existingNode.nodeType === 1 && existingNode.tagName.toLowerCase() === tag.toLowerCase()) {
    el = existingNode;
  } else {
    el = document.createElement(tag);
    el.__rb = 1;
    if (existingNode && existingNode.__rb) parent.replaceChild(el, existingNode);
    else parent.appendChild(el);
  }
  applyProps(el, vnode.p, el.__rbProps);
  el.__rbProps = vnode.p;
  if (vnode.c.length > 0) {
    const managed = Array.from(el.childNodes).filter((n) => n.__rb);
    for (let i = 0; i < vnode.c.length; i++) {
      renderVNode(el, vnode.c[i], managed[i] || null);
    }
    for (let i = vnode.c.length; i < managed.length; i++) managed[i].remove();
  }
  return el;
}

function mountComponent(hostEl, Comp, initialProps) {
  const inst = {
    hostEl,
    Comp,
    props: initialProps || {},
    hooks: [],
    hookIdx: 0,
    pendingEffects: [],
    rootNode: null,
    destroyed: false,
    scheduled: false,
  };

  function runRender() {
    if (inst.destroyed) return;
    inst.hookIdx = 0;
    inst.pendingEffects = [];
    const prevInst = activeInst;
    activeInst = inst;
    let vnode = null;
    try {
      vnode = inst.Comp(inst.props);
    } finally {
      activeInst = prevInst;
    }
    inst.rootNode = renderVNode(inst.hostEl, vnode, inst.rootNode);
    const toRun = inst.pendingEffects.slice();
    inst.pendingEffects = [];
    for (let i = 0; i < toRun.length; i++) {
      const slot = toRun[i];
      if (typeof slot.cleanup === 'function') {
        try { slot.cleanup(); } catch (_) {}
        slot.cleanup = null;
      }
      if (!inst.destroyed && typeof slot.fn === 'function') {
        try { slot.cleanup = slot.fn() || null; } catch (e) { console.error('[zenko-rb effect]', e); }
      }
    }
  }

  function schedule() {
    if (inst.destroyed || inst.scheduled) return;
    inst.scheduled = true;
    Promise.resolve().then(() => {
      inst.scheduled = false;
      runRender();
    });
  }

  inst.schedule = schedule;
  runRender();

  return {
    update(nextProps) {
      if (inst.destroyed) return;
      inst.props = nextProps || {};
      runRender();
    },
    destroy() {
      if (inst.destroyed) return;
      inst.destroyed = true;
      for (let i = inst.hooks.length - 1; i >= 0; i--) {
        const h = inst.hooks[i];
        if (h && h.kind === 'effect' && typeof h.cleanup === 'function') {
          try { h.cleanup(); } catch (_) {}
          h.cleanup = null;
        }
      }
      inst.hooks = [];
      inst.rootNode = null;
      inst.hostEl.textContent = '';
    },
  };
}

window.__zenkoRB = {
  useRef(init) {
    const inst = activeInst;
    const idx = inst.hookIdx++;
    if (idx >= inst.hooks.length) inst.hooks.push({ kind: 'ref', ref: { current: init } });
    return inst.hooks[idx].ref;
  },
  useState(init) {
    const inst = activeInst;
    const idx = inst.hookIdx++;
    if (idx >= inst.hooks.length) {
      const v = typeof init === 'function' ? init() : init;
      const slot = {
        kind: 'state',
        value: v,
        set(next) {
          const nv = typeof next === 'function' ? next(slot.value) : next;
          if (!Object.is(slot.value, nv)) {
            slot.value = nv;
            inst.schedule();
          }
        },
      };
      inst.hooks.push(slot);
    }
    const slot = inst.hooks[idx];
    return [slot.value, slot.set];
  },
  useMemo(fn, deps) {
    const inst = activeInst;
    const idx = inst.hookIdx++;
    if (idx >= inst.hooks.length) {
      inst.hooks.push({ kind: 'memo', deps, value: fn() });
    } else {
      const slot = inst.hooks[idx];
      if (depsChanged(slot.deps, deps)) {
        slot.deps = deps;
        slot.value = fn();
      }
    }
    return inst.hooks[idx].value;
  },
  useCallback(fn, deps) {
    return window.__zenkoRB.useMemo(() => fn, deps);
  },
  useEffect(fn, deps) {
    const inst = activeInst;
    const idx = inst.hookIdx++;
    if (idx >= inst.hooks.length) {
      const slot = { kind: 'effect', fn, deps, cleanup: null };
      inst.hooks.push(slot);
      inst.pendingEffects.push(slot);
    } else {
      const slot = inst.hooks[idx];
      if (deps === undefined || depsChanged(slot.deps, deps)) {
        slot.fn = fn;
        slot.deps = deps;
        inst.pendingEffects.push(slot);
      }
    }
  },
  jsx,
  createElement,
  Fragment: FRAG,
};

const REG = (window.__zenkoRBReg = window.__zenkoRBReg || {});
const PENDING = (window.__zenkoRBPending = window.__zenkoRBPending || {});

window.__zenkoRBRegister = function(id, Comp) {
  REG[id] = Comp;
  const waiters = PENDING[id];
  if (waiters) {
    delete PENDING[id];
    for (let i = 0; i < waiters.length; i++) waiters[i](Comp);
  }
};

function bgScriptUrl(id) {
  if (location.protocol === 'http:' && location.hostname.startsWith('zenko.')) {
    return 'http://zenko.bg/' + id + '.js';
  }
  return 'zenko://bg/' + id + '.js';
}

function loadBgComponent(id) {
  if (REG[id]) return Promise.resolve(REG[id]);
  return new Promise((resolve) => {
    if (!PENDING[id]) {
      PENDING[id] = [];
      const sc = document.createElement('script');
      sc.src = bgScriptUrl(id);
      sc.async = true;
      sc.onerror = () => {
        const w = PENDING[id] || [];
        delete PENDING[id];
        for (let i = 0; i < w.length; i++) w[i](null);
      };
      document.head.appendChild(sc);
    }
    PENDING[id].push(resolve);
  });
}

function isDarkHex(hex) {
  const s = String(hex || '').trim().replace(/^#/, '');
  if (s.length !== 6) return true;
  const r = parseInt(s.slice(0, 2), 16);
  const g = parseInt(s.slice(2, 4), 16);
  const b = parseInt(s.slice(4, 6), 16);
  return (0.2126 * r + 0.7152 * g + 0.0722 * b) < 128;
}

function buildPropsForMode(mode, pal) {
  const isDark = pal && typeof pal.scheme === 'string'
    ? pal.scheme.toLowerCase() !== 'light'
    : isDarkHex(pal && pal.bg);
  const kind = MODE_KIND[mode] || 'lightMode';
  const base = { style: { width: '100%', height: '100%' } };
  if (kind === 'theme') {
    return Object.assign(base, { theme: isDark ? 'dark' : 'light' });
  }
  if (kind === 'grid_scan') {
    return Object.assign(base, { lightMode: !isDark, enableWebcam: false, showPreview: false });
  }
  if (kind === 'dither') {
    return isDark ? base : Object.assign(base, { backgroundColor: (pal && pal.bg) || '#f8f7f4' });
  }
  if (kind === 'pattern_waves') {
    return isDark
      ? base
      : Object.assign(base, {
          color: (pal && pal.accent) || '#d94e20',
          backgroundColor: (pal && pal.bg) || '#f8f7f4',
        });
  }
  if (kind === 'shape_grid') {
    return isDark
      ? base
      : Object.assign(base, {
          lineColor: 'rgba(20, 20, 23, 0.16)',
          hoverColor: (pal && pal.accent) || '#d94e20',
          hoverFillColor: 'rgba(20, 20, 23, 0.08)',
        });
  }
  return Object.assign(base, { lightMode: !isDark });
}

window.__zenkoMountHomeBg = function(hostEl) {
  let mode = 'flat';
  let mountedMode = '';
  let mounted = null;
  let loadSeq = 0;
  let pal = { bg: '#0a0a0b', surface: '#141417', border: '#26262b', text: '#f5f5f6', muted: '#a1a1aa', accent: '#ea5829', scheme: 'dark' };

  function unmount() {
    if (mounted) {
      mounted.destroy();
      mounted = null;
    }
    mountedMode = '';
    if (hostEl) {
      hostEl.style.opacity = '0';
      hostEl.textContent = '';
    }
  }

  function apply() {
    if (!hostEl) return;
    if (!ANIM_IDS.has(mode)) {
      loadSeq++;
      unmount();
      return;
    }
    const props = buildPropsForMode(mode, pal);
    if (mounted && mountedMode === mode) {
      mounted.update(props);
      hostEl.style.opacity = '1';
      return;
    }
    const reqMode = mode;
    const seq = ++loadSeq;
    loadBgComponent(reqMode).then((Comp) => {
      if (seq !== loadSeq || mode !== reqMode || !Comp || !hostEl) return;
      unmount();
      try {
        mounted = mountComponent(hostEl, Comp, buildPropsForMode(reqMode, pal));
        mountedMode = reqMode;
        hostEl.style.opacity = '1';
      } catch (err) {
        console.error('[zenko-rb mount]', reqMode, err);
        unmount();
      }
    });
  }

  return {
    isAnimated(m) { return ANIM_IDS.has(m); },
    setMode(m) {
      mode = String(m || 'flat');
      apply();
    },
    setPalette(next) {
      if (!next) return;
      pal = Object.assign({}, pal, next);
      if (mounted && mountedMode === mode) {
        mounted.update(buildPropsForMode(mode, pal));
      }
    },
    destroy() {
      loadSeq++;
      unmount();
    },
  };
};
})();"##;

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_browser_core::ZBROWSER_HOME_BACKDROPS;

    #[test]
    fn every_animated_backdrop_in_registry_has_a_valid_gzipped_react_bits_bundle() {
        let mut animated_count = 0usize;
        for bd in ZBROWSER_HOME_BACKDROPS {
            if bd.animated {
                animated_count += 1;
                assert!(
                    is_animated_background_id(bd.id),
                    "missing asset table entry for `{}`",
                    bd.id
                );
                let js = decompress_background_js(bd.id)
                    .unwrap_or_else(|| panic!("failed decompressing bundle for `{}`", bd.id));
                assert!(
                    js.len() > 2_000,
                    "unexpectedly tiny bundle for `{}` ({} bytes)",
                    bd.id,
                    js.len()
                );
                assert!(
                    js.contains("__zenkoRBRegister"),
                    "bundle `{}` missing __zenkoRBRegister hook",
                    bd.id
                );
                assert!(
                    !js.contains("</script"),
                    "bundle `{}` contains unescaped </script sequence",
                    bd.id
                );
            }
        }
        assert_eq!(animated_count, 26, "expected all 26 official React Bits backgrounds");
        assert!(!ZENKO_HOME_BACKGROUNDS_JS.contains("radial-gradient"));
        assert!(!ZENKO_HOME_BACKGROUNDS_JS.contains("backdrop-filter"));
    }
}
