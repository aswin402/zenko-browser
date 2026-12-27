//! Cross-platform 60/30/10 UI renderers, icon packs, internal pages, Web Studio DevTools,
//! Bencho Seek Command Palette, Reader Mode, Sidebar Chrome, NDJSON RPC protocol, and TUI
//! shared cleanly across Linux (`WebKit2GTK`), macOS (`WKWebView`), and Windows (`WebView2`).

pub mod devtools;
pub mod history_graph;
pub mod home_backgrounds;
pub mod icons;
pub mod internal_pages;
pub mod palette;
pub mod palette_ranker;
pub mod protocol;
pub mod reader;
pub mod sidebar_shell;
pub mod start_page;
pub mod tui;

/// Lightweight page-level helper JS injected into GUI web tabs (background color sampler,
/// rounded viewport frame clipping, tab audio muting, and hidden-tab media RAM diet).
pub const HUMAN_CORE_JS: &str = include_str!("human_core.js");

/// Cross-platform `window.webkit.messageHandlers` compatibility shim for `wry` (`WKWebView`
/// on macOS and `WebView2` on Windows), routing internal/vault/devtools/sidebar messages
/// cleanly into `window.ipc.postMessage`.
pub const CROSS_IPC_SHIM_JS: &str = r#"(function(){
  if (window.__zenkoCrossIpcReady) return;
  window.__zenkoCrossIpcReady = true;
  if (!window.ipc || typeof window.ipc.postMessage !== 'function') return;
  window.webkit = window.webkit || {};
  window.webkit.messageHandlers = window.webkit.messageHandlers || {};
  var channels = ['zenkoInternal', 'zenkoVault', 'zenkoDevTools', 'zenkoSidebar', 'zenkoShield'];
  for (var i = 0; i < channels.length; i++) {
    (function(ch){
      if (!window.webkit.messageHandlers[ch]) {
        window.webkit.messageHandlers[ch] = {
          postMessage: function(payload) {
            try {
              window.ipc.postMessage(JSON.stringify({ channel: ch, payload: payload }));
            } catch (_) {}
          }
        };
      }
    })(channels[i]);
  }
})();"#;
