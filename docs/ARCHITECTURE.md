# Zenko Browser — Architecture Guide

This document describes the system architecture, crate boundaries, multi-engine backend layer, IPC/RPC wire protocols, GTK3/WebKit2GTK dynamic FFI design, `bridge.js` in-page runtime, and security/memory invariants of **Zenko Browser**.

---

## 1. Workspace Topology

```mermaid
flowchart TD
    Zenko["External Host: Zenko Agent (/vscode/zenko)"] --> Core["crates/zenko-browser-core"]
    Zenko --> Runtime["crates/zenko-browser"]
    Runtime --> Core
    WebKitCrate["crates/zenko-webkit (libzenko_webkit)"] --> Core
    WebKitCrate --> BinDesktop["bin: zenko-browser (standalone desktop)"]
    WebKitCrate --> BinSidecar["bin: zenko-webkit (NDJSON sidecar)"]
    Runtime -- "NDJSON stdin/stdout or 0600 UNIX socket" --> WebKitCrate
    Runtime -- "WebSocket CDP" --> Chromium["Chromium / Helium / Brave / Vivaldi / Edge / Lightpanda / Moli / Obscura"]
    Runtime -- "WebSocket W3C BiDi" --> Firefox["Firefox / LibreWolf / Zen"]
```

| Crate | Purpose | Key Dependencies |
|---|---|---|
| [`crates/zenko-browser-core`](../crates/zenko-browser-core) | Zero-Zenko-dependency shared contract: types, constants, declarative registries, `BrowserConfig`, `StandaloneBrowserSettings`, zero-regex `scrub_secrets` & `sanitize_history_url`, ChaCha20-Poly1305 `BrowserVault` + `BrowserSecretStore` trait | `serde`, `toml`, `thiserror`, `chacha20poly1305`, `zeroize`, `ulid`, `dirs` |
| [`crates/zenko-browser`](../crates/zenko-browser) | Pure-Rust async multi-engine runtime: `BrowserManager`, `BrowserBackend` adapters, embedded `bridge.js`, SSRF guard, AXTree compressor, pure-Rust PNG diff, HAR 1.2, API Flow engine, profile store, Benchmark Arena | `tokio`, `tokio-tungstenite` (`rustls`), `reqwest` (`rustls`), `flate2`, `chrono`, `tracing` |
| [`crates/zenko-webkit`](../crates/zenko-webkit) | Native Linux GTK3 + WebKit2GTK-4.1 engine (`libzenko_webkit`) shipping both `zenko-browser` (standalone desktop) and `zenko-webkit` (sidecar RPC) with zero compile-time C/GTK `-dev` headers | `zenko-browser-core`, `serde_json`, `base64`, `libc`, `mimalloc` (no `tokio`) |

---

## 2. Dual-Binary Execution Model (`crates/zenko-webkit`)

Both binaries use `mimalloc::MiMalloc` as `#[global_allocator]` and call `zenko_webkit::run_cli(default_standalone)`:

| Aspect | `zenko-browser` (`default_standalone = true`) | `zenko-webkit` (`default_standalone = false`) |
|---|---|---|
| Entrypoint | `src/bin/zenko_browser.rs` | `src/main.rs` |
| Default Mode | Visible GTK3 GUI window (`gui = true`) | Offscreen headless sidecar (`gui = false`) |
| Primary Transport | Owner-only UNIX socket (`~/.zenko/zenko-browser.sock`, `0o600`); stdout RPC disabled | 1-line NDJSON over stdin/stdout pipes (zero open ports) |
| Config Source | Hydrates `~/.zenko/zenko.toml` via `StandaloneBrowserSettings` | Driven by CLI flags from `WebKitBackend::launch` |
| Single-Instance | Forwards CLI URLs (`open_url` + `focus_window`) to running socket unless `--new-window` or `--private` | Dedicated per-session child process |
| Agent Detach Behavior | Socket `detach` or non-forced `shutdown` clears overlays and keeps window alive | Exits cleanly on stdin EOF or `shutdown` (`0 MB` idle) |

---

## 3. Multi-Engine Runtime (`crates/zenko-browser`)

### 3.1 `BrowserBackend` Trait & Concrete Adapters
`BrowserManager` (`crates/zenko-browser/src/lib.rs`) owns an `Arc<Mutex<Option<ActiveSession>>>` around a `Box<dyn BrowserBackend>` (`backend.rs`, ~37 async methods):

1. **`WebKitBackend` (`webkit.rs`):**
   - Connects either to an existing standalone desktop socket (`~/.zenko/zenko-browser.sock`, `attached_external = true`) or spawns `zenko-webkit` over stdin/stdout NDJSON.
   - **Display routing:** Uses `GDK_BACKEND=x11` on X11/XWayland hosts for both `GtkOffscreenWindow` (headless) and `GtkWindow` (GUI), enabling zero-reload in-place reparenting. On displayless or pure-Wayland headless hosts, acquires a refcounted `XvfbLease` (`LIBGL_ALWAYS_SOFTWARE=1`) that kills and reaps `Xvfb` when the last headless WebKit session shuts down.
2. **`CdpBackend` (`cdp.rs`):**
   - Pure-Rust `tokio-tungstenite` WebSocket multiplexing flattened target sessions (`Target.attachToTarget(..., flatten: true)`).
   - Supports four `CdpEngineFlavor`s (`Chromium` including Helium/Brave/Vivaldi/Edge + BYOC `Attach`, plus zero-paint headless `Moli`, `Obscura`, and `Lightpanda`).
   - Intercepts push events (`Fetch.requestPaused`, `Page.javascriptDialogOpening/Closed`, `Browser.downloadWillBegin/downloadProgress`). Tracks WebSocket health via `CdpRpc::connected` (`AtomicBool`) so `is_alive()` detects disconnects even in `Attach` mode.
3. **`BidiBackend` (`bidi.rs`):**
   - Pure-Rust W3C WebDriver BiDi WebSocket controller for Firefox / LibreWolf / Zen (zero GeckoDriver).
   - Generates `user.js` from `ZBROWSER_FIREFOX_{GUI,LOW_RAM}_PREFS`, relocates profiles under `~/snap/firefox/common/zenko-bidi` for Snap Firefox, tracks WebSocket health via `BidiRpc::connected`, and translates `modifiers: u8` bitflags into nested W3C `input.performActions` key chords.

### 3.2 Candidate Resolution, Escalation & Self-Healing
- **Priority & Cooldowns:** `resolve_candidate_backends` orders `ZBROWSER_HEADLESS_FAST_ENGINES` (when `headless_fast_engine = true` in headless `auto`) before `cfg.priority_order` (`webkit → firefox → helium → safari → brave → vivaldi → edge → cdp`), demoting engines within the 45-second `backend_failures` cooldown.
- **Seamless Handoff:** Engine switches (per-domain routing for Figma/Google Studios/DRM via `ZBROWSER_DOMAIN_ENGINE_HINTS`, or Tier-1 → Tier-2 visual escalation on `screenshot`/`pdf`/`show`) harvest live cookies and open/suspended tab URLs from the previous backend and replay them into the replacement engine.
- **Two-Stage Event-Driven Idle Reaper:** Uses `tokio::select!` against `activity_wake: Arc<Notify>` (zero busy-polling). Stage 1 (`tab_suspend_secs`, default `60s`) suspends inactive non-audio background tabs to `about:blank` while preserving URL/title in `tab_meta`; Stage 2 (`idle_timeout_secs`, default `180s`) closes the session to `0 MB` RAM unless GUI Human Takeover or active audio playback is detected.
- **Off-Executor Diagnostics & Memory Governor:** `enforce_pss_memory_governor` probes Linux `/proc/<pid>/task/*/children` + `smaps_rollup` inside `tokio::task::spawn_blocking` without holding `self.session.lock()`, locking only when PSS exceeds budget (`280 MB` headless / `520 MB` GUI) to suspend up to 2 oldest idle tabs. `doctor_report()` similarly offloads `gst-inspect-1.0` and filesystem probes onto `spawn_blocking`.

---

## 4. IPC & RPC Wire Protocol (`crates/zenko-webkit/src/{ipc,protocol,engine}.rs`)

### Framing & Multiplexing
- **Wire format:** Strict 1-line UTF-8 NDJSON (`\n`-delimited):
  - Request: `{"id": u64, "method": String, "params": Value}`
  - Response: `{"id": u64, "ok": bool, "result"?: Value, "error"?: String}`
  - Handshake (sent immediately on socket accept or sidecar boot): `{"ready": true, "backend": "webkit2gtk", "gui": bool, "standalone": bool, "pid": u32}`
- **Response Routing:** Socket requests are assigned internal `dispatch_id >= (1 << 40)` (`ZBROWSER_IPC_DISPATCH_ID_BASE`) stored in `RESPONSE_ROUTES -> (orig_id, client_id, writer)`; replies restore `orig_id` and route back to the originating client while `< (1 << 40)` writes to stdout.
- **Broadcast Events (`ipc::broadcast_event`):** Unsolicited push events (`human_takeover_toggled`, `bookmark_toggled`, `vault_login_saved`, `web_process_terminated`, `script_dialog`, `debug_load_finished`) fan out to stdout (when enabled) and all connected UNIX socket clients.

### Supported `zenko-webkit` RPC Methods (35 Handlers)
- **Tabs & Windows:** `list_tabs`, `open_tab`, `open_isolated_tab`, `switch_tab`, `close_tab`, `suspend_tab`, `set_window_mode`, `focus_window`, `open_url`
- **Navigation & Evaluation:** `navigate`, `history_delta`, `reload`, `wait_settle_and_url`, `eval_bridge`
- **Viewport, Policy & Chrome:** `set_viewport`, `set_resource_policy`, `set_user_agent`, `set_theme`, `set_overlay`, `devtools`
- **Native GDK Input:** `mouse_move`, `mouse_click`, `drag_drop`, `dispatch_key`
- **Dialogs, Cookies & Downloads:** `pending_dialog`, `handle_dialog`, `list_cookies`, `set_cookies`, `clear_cookies`, `list_downloads`
- **Capture, Memory & Lifecycle:** `capture_png`, `print_pdf`, `trim_memory`, `ping`, `detach`, `shutdown`

---

## 5. GTK3 / WebKit2GTK Dynamic FFI & Threading (`crates/zenko-webkit`)

- **Dynamic Loader (`ffi.rs`):** `WebKitApi::load()` opens GLib, GObject, GDK3, GTK3, Cairo, JSC 4.1, WebKit2GTK 4.1, and optional GdkPixbuf via `dlopen(RTLD_NOW | RTLD_GLOBAL)` plus glibc `malloc_trim`. Version-dependent symbols are `Option<fn>` for graceful degradation; C-variadic functions (`g_object_set`, `g_object_new`, `gtk_list_store_set`, `webkit_website_data_manager_new`) declare true `...` signatures for SysV x86_64/AArch64 ABI correctness.
- **Main-Thread Ownership & Re-entrancy Guard (`engine.rs`):** All GTK/WebKit state lives in `thread_local! { static ENGINE: RefCell<Option<EngineState>> }` driven by `gtk_main()`. Background stdin and socket threads post `IncomingEvent` via `g_idle_add`; `on_idle_dispatch` uses `try_borrow_mut()` and returns `G_SOURCE_CONTINUE` if an outer borrow (e.g., nested `gtk_main_iteration_do` during reparenting) is active.
- **Hidden Bar Invariant (`chrome.rs`):** Hidden bars (`#zenko-findbar`, `#zenko-vaultbar`) strictly invoke `gtk_widget_show_all` → `gtk_widget_hide` → `gtk_widget_set_no_show_all(bar, 1)` so parent `show_all()` never flashes hidden controls.
- **RAII FFI Resource Safety (`cookies.rs`, `engine.rs`):** Async cookie chains retain `WebKitCookieManager*` via `RetainedCookieManager` (`g_object_ref`/`g_object_unref`) and free unconsumed `SoupCookie*` pointers in `Drop`; tab closing (`close_tab_at_index`) holds a strong `g_object_ref` across `gtk_notebook_remove_page` → `gtk_widget_destroy` → `g_object_unref` before releasing ephemeral contexts.
- **Native Content Filtering (`content_filter.rs`):** Compiles tracker/cosmetic and headless asset-diet JSON rules into native C++ `WebKitUserContentFilterStore` DFA bytecode cached under `<profile>/webkit_filters/` by FNV-1a content hash (~1 ms reload).
- **OS-Level Input (`input.rs`):** Synthesizes `GDK_FOCUS_CHANGE`, pointer motion/click/drag (`gtk_main_do_event`), and `GdkEventKey` press/release (`gtk_widget_event`) with deterministic 96 DPI locking so web pages see `isTrusted === true` and `document.hasFocus() === true`.

---

## 6. In-Page Runtime (`crates/zenko-browser/src/bridge.js`)

Single self-contained IIFE (`window.__zbrowser`, `__v: 20`) preloaded at `DOCUMENT_START` across all three backends with 1-RTT version-guarded lazy fallback:
- **Perception & `@eN` Self-Healing:** Iterative DOM walker piercing open `ShadowRoot`s and same-origin `<iframe>`s (marking cross-origin iframes explicitly), 5-point occlusion check (`isTopElement`) with 4 px quantized hit-cache, stable `@eN` refs backed by structural signatures + weighted Jaccard stale-ref recovery, and synthetic CDP-compatible AXTree export for WebKit/BiDi.
- **Change Observation:** Scoped `MutationObserver` active strictly during mutating calls (`click`, `type`, `fillForm`, `select`, WebMCP, autofill) combining DOM/ARIA mutations, URL/scroll changes, HTTP errors, and console errors into compact receipts for `ActionWatchdog`.
- **Network Interception & Capture:** Wraps `window.fetch` and `XMLHttpRequest` (`markNativeLike` preserving `[native code]` `Function.prototype.toString`) with bounded 60-entry network/console rings and full `block`/`mock` route matching for both `fetch` and `XHR`.
- **TrustedHTML-Safe Overlays:** Shadow DOM (`#__zbrowser_overlay_host`) built exclusively via `createElementNS` (zero `innerHTML`) for GPU-composited border beams, 7 Bibata cursor presets, floating Take-Over pill, and numeric badges.
- **Native Vault Capture:** Capture-phase login form listeners post `{url, domain, username, password}` directly to `window.webkit.messageHandlers.zenkoVault` in standalone GUI mode (never logged or written to plaintext).

---

## 7. Security & Persistence Layout (`~/.zenko/`)

| Path | Permissions | Contents |
|---|---|---|
| `~/.zenko/zenko.toml` | user | Shared Zenko + standalone `[general]` & `[browser]` config |
| `~/.zenko/zenko-browser.sock` | `0o600` (`0o700` dir) | Standalone desktop UNIX domain IPC socket |
| `~/.zenko/vault.enc` + `vault.key` | `0o600` atomic | ChaCha20-Poly1305 AEAD encrypted credential vault (`zbrowser_login:<id>`) |
| `~/.zenko/browser_logins.json` | `0o600` atomic | Non-secret `SavedLoginMeta` only (zero passwords) |
| `~/.zenko/browser_login_never.json` | `0o600` atomic | Domains opted out of Vault save prompts |
| `~/.zenko/browser_bookmarks.json` | `0o600` atomic | Shared human + AI bookmarks |
| `~/.zenko/browser_history.json` | `0o600` atomic | Sanitized browsing history (sensitive query keys stripped, max `500`) |
| `~/.zenko/browser_recipes.json` | `0o600` atomic | 0-token automation recipes (`password` keys stripped) |
| `~/.zenko/browser_last_session.json` | `0o600` atomic | Last normal GUI HTTP(S) tab URLs (never written in `--private` mode) |
| `~/.zenko/browser_profiles/<profile>/` | user | Persistent WebKit SQLite cookies/localStorage + compiled DFA content filters |
| `~/.zenko/hub/artifacts/{downloads,states,flows}/` | user | Jailed downloads, portable session state JSONs, and credential-stripped API flows |

---

## 8. Build, Test & Compatibility Rules

- **Build Driver:** `./scripts/build.sh` (via `just`) prefers `forge` (`0xtlt/forge`) with automatic `cargo` fallback and `CARGO_INCREMENTAL=0`.
- **Low-RAM Commands:**
  - `just check -j 1` — Workspace typecheck
  - `just test -j 1 -- --test-threads=1` — Unit test suite across all 3 crates
  - `just release -j 1` — Stripped `~1.8 MB` release binaries (`zenko-browser`, `zenko-webkit`)
  - `just install` — Build release and install XDG desktop launcher
- **Zenko Compatibility:** Any new config/type field must carry `#[serde(default)]`, and changes affecting public APIs in `zenko-browser-core` or `zenko-browser` should be verified against `/home/aswin/programming/vscode/zenko`.
