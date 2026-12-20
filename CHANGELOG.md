# Changelog

All notable changes to **Zenko Browser** are documented in this file.

## [0.1.1] - 2026-12-20

### Added
- **`cargo-pretty`-style TUI Install & Build Animations:** Zero-dependency inline TUI renderer ([`crates/zenko-webkit/src/tui.rs`](crates/zenko-webkit/src/tui.rs)) with 60/30/10 Obsidian Vermilion progress bars, braille spinner, per-step timers, and summary card for `zenko-browser --install-desktop` / `--uninstall-desktop` (automatic JSON fallback for piped stdout or `--json`), plus matching Forge TUI progress in `scripts/build.sh` (`just install` / `just release`) and `just clippy`.
- **Shared History Sanitization & Standalone History Persistence:** Added [`crates/zenko-browser-core/src/history.rs`](crates/zenko-browser-core/src/history.rs) with zero-regex URL query sanitization and RFC-3339 UTC timestamps, wired into standalone `zenko-browser` (`WEBKIT_LOAD_FINISHED`) to update `browser_history.json` and refresh URL bar autocomplete while respecting `save_history`, `--private`, and isolated tabs.
- **WebKit XHR Route Interception Parity:** Extended `XMLHttpRequest.prototype.open`/`send` in `bridge.js` to resolve relative URLs and apply `block`/`mock` route rules identically to `window.fetch`.
- **Project Documentation:** Added formal [`docs/PRD.md`](docs/PRD.md) and [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) and linked them from `README.md`.
- **Regression Unit Tests:** Expanded workspace test suite from 32 to 47 passing unit tests covering `redact.rs`, `history.rs`, `bidi.rs`, `profile_store.rs`, `webkit.rs`, `cookies.rs`, `engine.rs`, `chrome.rs`, and `tui.rs`.

### Fixed
- **Private Mode Isolation (`--private`):** Propagated `private_mode` into `EngineState` so private windows never write `browser_last_session.json`, never record history, and never display `zenkoVault` save-login prompts.
- **WebKit Async Cookie FFI Safety:** Added RAII `RetainedCookieManager` (`g_object_ref`/`g_object_unref`) and `Drop` cleanup of `SoupCookie*` across `AddCookiesChain`, `ClearCookiesFetchCtx`, and `DeleteCookiesChain` in `crates/zenko-webkit/src/cookies.rs`.
- **Symmetric Tab Teardown & Socket Event Broadcast:** Unified `Ctrl+W` and RPC `close_tab` on safe `close_tab_at_index` teardown, and switched `web_process_terminated` and `script_dialog` events to `broadcast_event` so attached UNIX socket clients receive them.
- **Clean `Xvfb` Hibernation Teardown:** Introduced refcounted `XvfbLease` in `crates/zenko-browser/src/webkit.rs` so headless WebKit shutdown cleanly terminates and reaps `Xvfb` (`0 MB` idle) and removed the production `unreachable!()` arm.
- **WebSocket Liveness, BiDi Modifiers, & Off-Executor I/O:** Tracked `connected: Arc<AtomicBool>` in `CdpRpc` and `BidiRpc` for Attach-mode `is_alive()`, implemented W3C modifier chords in `BidiBackend::dispatch_key`, moved `/proc` PSS memory governance and `doctor_report` (`gst-inspect-1.0`) onto `tokio::task::spawn_blocking`, fixed `"grantUniversalAccess"` CDP typo, added `create_dir_all` in `save_recipes`, and corrected stale `AES-256` labels to `ChaCha20-Poly1305`.

## [0.1.0] - 2026-12-20

Initial standalone repository extraction from Zenko `v0.1.222`:
- Created self-contained 3-crate workspace: `zenko-browser-core`, `zenko-browser`, and `zenko-webkit` (zero dependency on Zenko agent internals).
- Ships both `zenko-browser` (1.8 MB standalone desktop browser with owner-only `0600` UNIX socket IPC, single-instance URL forwarding, `zenko://home`, `Ctrl+F`, frecency autocomplete, `Ctrl+Shift+T`, live downloads pill, native Save Login Vault bar, and XDG desktop installer) and `zenko-webkit` (stdin/stdout sidecar).
- Wired cleanly into `/home/aswin/programming/vscode/zenko` via `zenko-browser-core` + `zenko-browser` with full ChaCha20-Poly1305 `SecretVault` interoperability.
