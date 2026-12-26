(() => {
  if (window !== window.top || window.__zbrowser_core) return;

  const NON_PASSWORD_TOKENS = ['cc-', 'one-time-code', 'cvv', 'cvc', 'otp', 'totp', 'cardnumber', 'card-number'];
  const IDENTITY_TOKENS = ['user', 'email', 'login', 'account', 'identifier', 'phone'];
  const LOCAL_HOSTS = ['localhost', '127.0.0.1', '[::1]'];

  let cornerFrameHost = null;
  let cornerFrameSpec = null;
  let cornerFullscreenBound = false;
  let tabMutedState = false;
  let tabMuteObserver = null;
  let lastTypedIdentity = '';
  let lastVaultPostTs = 0;

  function isSecureCredContext() {
    try {
      const proto = String(location.protocol || '').toLowerCase();
      if (proto === 'https:') return true;
      const host = String(location.hostname || '').toLowerCase();
      return proto === 'http:' && LOCAL_HOSTS.indexOf(host) !== -1;
    } catch (_) {
      return false;
    }
  }

  function hasAnyToken(haystack, tokens) {
    const low = String(haystack || '').toLowerCase();
    for (let i = 0; i < tokens.length; i++) {
      if (low.indexOf(tokens[i]) !== -1) return true;
    }
    return false;
  }

  function isExcludedSecretField(el) {
    const ac = String(el.getAttribute('autocomplete') || '');
    const nm = String(el.name || '') + ' ' + String(el.id || '') + ' ' + String(el.placeholder || '');
    return hasAnyToken(ac, NON_PASSWORD_TOKENS) || hasAnyToken(nm, NON_PASSWORD_TOKENS);
  }

  function setNativeInputValue(el, val) {
    try {
      const desc = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
      if (desc && typeof desc.set === 'function') desc.set.call(el, val);
      else el.value = val;
      el.dispatchEvent(new Event('input', { bubbles: true }));
      el.dispatchEvent(new Event('change', { bubbles: true }));
    } catch (_) {}
  }

  function findIdentityInput(root) {
    const scope = root || document;
    const inputs = scope.querySelectorAll('input');
    for (let i = 0; i < inputs.length; i++) {
      const el = inputs[i];
      if (!el || el.disabled || el.readOnly) continue;
      const t = String(el.type || 'text').toLowerCase();
      if (t !== 'email' && t !== 'text' && t !== 'tel') continue;
      if (isExcludedSecretField(el)) continue;
      const meta = [el.type, el.name, el.id, el.autocomplete, el.placeholder].join(' ');
      if (t === 'email' || hasAnyToken(meta, IDENTITY_TOKENS)) return el;
    }
    return null;
  }

  function emitVaultCapture(passEl) {
    try {
      if (!isSecureCredContext() || !passEl || passEl.type !== 'password') return;
      if (isExcludedSecretField(passEl)) return;
      const pw = String(passEl.value || '');
      if (!pw || pw.length > 512) return;
      const now = Date.now();
      if (now - lastVaultPostTs < 1200) return;
      const form = passEl.form || document;
      const idEl = findIdentityInput(form);
      const user = String((idEl && idEl.value) || lastTypedIdentity || '').trim();
      if (!user || user.length > 256) return;
      const h = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.zenkoVault;
      if (!h) return;
      lastVaultPostTs = now;
      h.postMessage({ is_top_frame: window === window.top, username: user, password: pw });
    } catch (_) {}
  }

  function autofillCredentials(opts, legacyPassword) {
    try {
      if (!isSecureCredContext()) return { ok: false, reason: 'insecure_context' };
      const spec = (opts && typeof opts === 'object')
        ? opts
        : { username: opts, password: legacyPassword, submit: false };
      const username = String(spec.username || '');
      const password = String(spec.password || '');
      const passInputs = document.querySelectorAll('input[type="password"]');
      let passEl = null;
      for (let i = 0; i < passInputs.length; i++) {
        const el = passInputs[i];
        if (el && !el.disabled && !el.readOnly && !isExcludedSecretField(el)) {
          passEl = el;
          break;
        }
      }
      if (!passEl || passEl.type !== 'password') return { ok: false, reason: 'no_password_input' };
      const userEl = findIdentityInput(passEl.form || document);
      if (userEl && username) setNativeInputValue(userEl, username);
      if (password) setNativeInputValue(passEl, password);
      return { ok: true, filled_user: Boolean(userEl) };
    } catch (_) {
      return { ok: false };
    }
  }

  function syncCornerFullscreenVisibility() {
    if (!cornerFrameHost) return;
    const isFs = Boolean(document.fullscreenElement || document.webkitFullscreenElement);
    cornerFrameHost.style.display = isFs ? 'none' : '';
  }

  function setViewportCorners(spec) {
    try {
      const cfg = spec || {};
      if (cfg.enabled === false) {
        if (cornerFrameHost) {
          cornerFrameHost.remove();
          cornerFrameHost = null;
        }
        cornerFrameSpec = null;
        return { ok: true, enabled: false };
      }
      const bg = String(cfg.bg || '#0a0a0b');
      const border = String(cfg.border || '#26262b');
      const r = Math.max(6, Math.min(20, Number(cfg.radius) || 12));
      const root = document.documentElement || document.body;
      if (!root) return { ok: false };
      if (cornerFrameHost && !cornerFrameHost.isConnected) {
        cornerFrameHost = null;
        cornerFrameSpec = null;
      }
      if (
        cornerFrameHost &&
        cornerFrameSpec &&
        cornerFrameSpec.bg === bg &&
        cornerFrameSpec.border === border &&
        cornerFrameSpec.r === r
      ) {
        syncCornerFullscreenVisibility();
        return { ok: true, enabled: true, radius: r, cached: true };
      }
      if (!cornerFrameHost) {
        // Zero-area fixed anchor (0x0) with 4 tiny rxr corner SVGs only: avoids allocating a
        // full-viewport translucent compositing layer over <video> or re-rasterizing box-shadow on resize.
        cornerFrameHost = document.createElement('div');
        cornerFrameHost.id = '__zbrowser_frame_corners';
        cornerFrameHost.setAttribute('aria-hidden', 'true');
        cornerFrameHost.style.cssText =
          'position:fixed;top:0;left:0;width:0;height:0;overflow:visible;pointer-events:none;z-index:2147483646;';
        cornerFrameHost.__shadow = cornerFrameHost.attachShadow({ mode: 'open' });
        root.appendChild(cornerFrameHost);
      }
      if (!cornerFullscreenBound) {
        cornerFullscreenBound = true;
        document.addEventListener('fullscreenchange', syncCornerFullscreenVisibility, { passive: true });
        document.addEventListener('webkitfullscreenchange', syncCornerFullscreenVisibility, { passive: true });
      }
      const shadow = cornerFrameHost.__shadow;
      while (shadow.firstChild) shadow.removeChild(shadow.firstChild);
      const ns = 'http://www.w3.org/2000/svg';
      const corners = [
        ['top:0;left:0;', 0],
        ['top:0;right:0;', 90],
        ['bottom:0;right:0;', 180],
        ['bottom:0;left:0;', 270],
      ];
      for (let i = 0; i < corners.length; i++) {
        const svg = document.createElementNS(ns, 'svg');
        svg.setAttribute('width', String(r));
        svg.setAttribute('height', String(r));
        svg.setAttribute('viewBox', `0 0 ${r} ${r}`);
        svg.style.cssText =
          `position:fixed;${corners[i][0]}width:${r}px;height:${r}px;pointer-events:none;display:block;contain:strict;`
          + (corners[i][1] ? `transform:rotate(${corners[i][1]}deg);` : '');
        const mask = document.createElementNS(ns, 'path');
        mask.setAttribute('d', `M-1 -1 H${r} V0 A${r} ${r} 0 0 0 0 ${r} H-1 Z`);
        mask.setAttribute('fill', bg);
        mask.setAttribute('shape-rendering', 'geometricPrecision');
        const arc = document.createElementNS(ns, 'path');
        arc.setAttribute('d', `M0.5 ${r} A${r - 0.5} ${r - 0.5} 0 0 1 ${r} 0.5`);
        arc.setAttribute('fill', 'none');
        arc.setAttribute('stroke', border);
        arc.setAttribute('stroke-width', '1');
        svg.appendChild(mask);
        svg.appendChild(arc);
        shadow.appendChild(svg);
      }
      cornerFrameSpec = { bg, border, r };
      syncCornerFullscreenVisibility();
      return { ok: true, enabled: true, radius: r };
    } catch (_) {
      return { ok: false };
    }
  }

  function applyMediaMute(el, muted) {
    try {
      el.muted = muted;
      if (muted) el.setAttribute('muted', '');
    } catch (_) {}
  }

  function setTabMuted(muted) {
    tabMutedState = Boolean(muted);
    try {
      document.querySelectorAll('video, audio').forEach((el) => applyMediaMute(el, tabMutedState));
      if (tabMutedState && !tabMuteObserver && typeof MutationObserver !== 'undefined') {
        tabMuteObserver = new MutationObserver(() => {
          if (!tabMutedState) return;
          document.querySelectorAll('video, audio').forEach((el) => {
            if (!el.muted) applyMediaMute(el, true);
          });
        });
        if (document.documentElement) {
          tabMuteObserver.observe(document.documentElement, { childList: true, subtree: true });
        }
      } else if (!tabMutedState && tabMuteObserver) {
        tabMuteObserver.disconnect();
        tabMuteObserver = null;
      }
    } catch (_) {}
    return { ok: true, muted: tabMutedState };
  }

  function trimMediaAndCaches() {
    try {
      const vids = document.querySelectorAll('video');
      for (let i = 0; i < vids.length; i++) {
        if (vids[i].paused) vids[i].preload = 'none';
      }
    } catch (_) {}
    return { ok: true };
  }

  // Vault form capture listeners
  document.addEventListener('input', (ev) => {
    const t = ev && ev.target;
    if (!t || t.tagName !== 'INPUT') return;
    const typ = String(t.type || 'text').toLowerCase();
    if ((typ === 'email' || typ === 'text') && !isExcludedSecretField(t)) {
      const v = String(t.value || '').trim();
      if (v && v.length <= 256) lastTypedIdentity = v;
    }
  }, { passive: true, capture: true });

  document.addEventListener('submit', (ev) => {
    const form = ev && ev.target;
    if (!form || !form.querySelector) return;
    const pw = form.querySelector('input[type="password"]');
    if (pw) emitVaultCapture(pw);
  }, { passive: true, capture: true });

  document.addEventListener('keydown', (ev) => {
    if (ev && ev.key === 'Enter' && ev.target && ev.target.type === 'password') {
      emitVaultCapture(ev.target);
    }
  }, { passive: true, capture: true });

  window.addEventListener('pagehide', () => { lastTypedIdentity = ''; }, { passive: true });

  // Privacy-safe 45ms hover-intent + instant pointerdown speculative DNS preconnect
  try {
    const pre = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.zenkoPreconnect;
    if (pre) {
      const seen = new Set();
      let timer = 0;
      let pending = '';
      const reset = () => {
        if (timer) { clearTimeout(timer); timer = 0; }
        pending = '';
      };
      const extractCrossOriginHttpsHost = (ev) => {
        const a = ev && ev.target && ev.target.closest ? ev.target.closest('a[href]') : null;
        if (!a) return '';
        const href = a.getAttribute('href') || '';
        if (!href || href.startsWith('#') || href.startsWith('javascript:')) return '';
        try {
          const u = new URL(href, location.href);
          if (u.protocol !== 'https:') return '';
          const host = String(u.hostname || '').toLowerCase();
          if (!host || host === String(location.hostname || '').toLowerCase()) return '';
          return host;
        } catch (_) {
          return '';
        }
      };
      const emitPreconnect = (host) => {
        if (!host || seen.has(host)) return;
        if (seen.size >= 64) {
          const first = seen.values().next().value;
          if (first) seen.delete(first);
        }
        seen.add(host);
        try { pre.postMessage({ host }); } catch (_) {}
      };
      document.addEventListener('pointerover', (ev) => {
        const host = extractCrossOriginHttpsHost(ev);
        if (!host) { reset(); return; }
        if (seen.has(host) || host === pending) return;
        reset();
        pending = host;
        timer = setTimeout(() => {
          timer = 0;
          const target = pending;
          pending = '';
          emitPreconnect(target);
        }, 45);
      }, { passive: true, capture: true });
      document.addEventListener('pointerdown', (ev) => {
        const host = extractCrossOriginHttpsHost(ev);
        if (!host) return;
        reset();
        emitPreconnect(host);
      }, { passive: true, capture: true });
      document.addEventListener('pointerout', (ev) => {
        if (pending && ev && ev.target && ev.target.closest && ev.target.closest('a[href]')) reset();
      }, { passive: true, capture: true });
      window.addEventListener('pagehide', reset, { passive: true });
    }
  } catch (_) {}

  // Hidden-tab muted autoplay video pause/resume + 60s offscreen media buffer trim
  try {
    const pausedBg = new WeakSet();
    let hiddenTrimTimer = 0;
    document.addEventListener('visibilitychange', () => {
      if (window.__zbrowser && window.__zbrowser.info && window.__zbrowser.info().visibility_always_visible) return;
      const vids = document.querySelectorAll('video');
      if (document.hidden) {
        for (let i = 0; i < vids.length; i++) {
          const v = vids[i];
          if (v && !v.paused && (v.muted || v.volume === 0)) {
            v.pause();
            pausedBg.add(v);
          }
        }
        if (!hiddenTrimTimer) {
          hiddenTrimTimer = setTimeout(() => {
            hiddenTrimTimer = 0;
            if (!document.hidden) return;
            trimMediaAndCaches();
          }, 60000);
        }
      } else {
        if (hiddenTrimTimer) {
          clearTimeout(hiddenTrimTimer);
          hiddenTrimTimer = 0;
        }
        for (let i = 0; i < vids.length; i++) {
          const v = vids[i];
          if (v && pausedBg.has(v)) {
            pausedBg.delete(v);
            const p = v.play();
            if (p && typeof p.catch === 'function') p.catch(() => {});
          }
        }
      }
    }, { passive: true });
  } catch (_) {}

  // Zero-regex computed canvas background sampler used by GTK/WebKit side-by-side
  // resizes so newly exposed edges match the page's actual background (like Firefox)
  // instead of flashing a mismatched dark/light clear color during reflow.
  function parseCssRgb(raw) {
    if (!raw || typeof raw !== 'string') return null;
    const open = raw.indexOf('(');
    const close = raw.indexOf(')', open + 1);
    if (open < 0 || close < 0) return null;
    const parts = raw.slice(open + 1, close).split(',');
    if (parts.length < 3) return null;
    const r = parseInt(parts[0], 10);
    const g = parseInt(parts[1], 10);
    const b = parseInt(parts[2], 10);
    const a = parts.length >= 4 ? parseFloat(parts[3]) : 1;
    if (!Number.isFinite(r) || !Number.isFinite(g) || !Number.isFinite(b) || !Number.isFinite(a)) {
      return null;
    }
    if (a <= 0.1) return null;
    return {
      r: Math.max(0, Math.min(255, r)),
      g: Math.max(0, Math.min(255, g)),
      b: Math.max(0, Math.min(255, b)),
    };
  }

  function samplePageBg() {
    try {
      const candidates = [
        document.body,
        document.documentElement,
        document.body && document.body.firstElementChild,
      ];
      for (let i = 0; i < candidates.length; i++) {
        const el = candidates[i];
        if (!el) continue;
        const parsed = parseCssRgb(getComputedStyle(el).backgroundColor);
        if (parsed) return parsed;
      }
    } catch (_) {}
    return null;
  }

  window.__zbrowser_core = {
    setViewportCorners,
    setTabMuted,
    trimMediaAndCaches,
    autofillCredentials,
    pageBg: samplePageBg,
  };
})();
