# Changelog

All notable changes to **Zenko Browser** are documented in this file.

## [0.1.6] - 2026-12-21

### Added
- **Zenko Shield Pure-Rust Native Adblock Engine:** Added [`crates/zenko-browser-core/src/adblock.rs`](crates/zenko-browser-core/src/adblock.rs) inspired by Brave `adblock-rust`, uBlock Origin (`uAssets`), and AdGuard — zero regex crates, deterministic ABP / uBO / `/etc/hosts` parser, tokenized Rust network request matcher (`AdblockEngine`), WebKit Content Blocker DFA JSON compiler (`block` → `css-display-none` → `ignore-previous-rules`), and TrustedHTML-safe `DOCUMENT_START` scriptlet compiler (`json-prune`, `set-constant`, `abort-on-property-read`).
- **YouTube Ad Shield & SSAI Neutralizer:** Enabled surgical YouTube ad endpoint filtering (`/pagead/`, `/api/stats/ads`, `/ptracking`, `/get_midroll_info`, `/youtubei/v1/player/ad_break`, `googleads.g.doubleclick.net`, `pagead2.googlesyndication.com/pagead/`) + native C++ YouTube cosmetic hiding (`:has(ytd-ad-slot-renderer)` card collapse) + synchronous `DOCUMENT_START` pruning of `ytInitialPlayerResponse`, `ytInitialData`, `JSON.parse`, and `Response.prototype.json` (`adPlacements`, `playerAds`, `adSlots`, `adBreakHeartbeatParams`, `enforcementMessageViewModel`, Shorts `adClientParams`) with an event-driven `MutationObserver` SSAI skip/mute fallback.
- **Settings → Privacy Zenko Shield Controls & Live List Updater:** Added `adblock_level` (`standard`/`aggressive`), `youtube_ad_shield`, and `adblock_allowlist` to [`crates/zenko-browser-core/src/config.rs`](crates/zenko-browser-core/src/config.rs), live `zenkoShield` telemetry counter and hot-reload (`reload_shield_filters`) in [`crates/zenko-webkit/src/engine.rs`](crates/zenko-webkit/src/engine.rs), on-demand HTTPS community list updates (`uAssets Quick Fixes`, `Peter Lowe`, `uAssets Privacy`) in [`crates/zenko-webkit/src/content_filter.rs`](crates/zenko-webkit/src/content_filter.rs), and custom ABP/uBO rules editing (`~/.zenko/adblock_custom.txt`) in [`crates/zenko-webkit/src/internal_pages.rs`](crates/zenko-webkit/src/internal_pages.rs).

### Fixed
- **Startup Filter Race & YouTube Ad Exemptions:** Removed the legacy blanket YouTube exemptions that let YouTube ads through and attached `DOCUMENT_START` Shield user scripts synchronously at `WebKitUserContentManager` creation before tab #1 loads.

## [0.1.5] - 2026-12-21

### Added
- **Live Browser Typography System (14 Curated Font Presets):** Added `BrowserFontPreset`, `ZBROWSER_FONT_PRESETS`, and `find_font_preset` in [`crates/zenko-browser-core/src/registry.rs`](crates/zenko-browser-core/src/registry.rs) plus `font_preset` persistence in [`crates/zenko-browser-core/src/config.rs`](crates/zenko-browser-core/src/config.rs), spanning flagship company fonts (`Apple SF Pro`, `Samsung One UI`, `Google Sans`, `Segoe Fluent`), modern product sans (`Geist / Inter`, `Swiss Grotesk`, `Sora Neo`, `Poppins Studio`), luxury editorial pairings (`Instrument Luxury`, `Playfair Maison`, `Fraunces Atelier`), and developer monospaced fonts (`OpenMono` by Anomaly, `JetBrains Mono`, `IBM Plex Mono`).
- **Multi-Pack Vector SVG Icon Engine (10 Curated Packs):** Added `BrowserIconPack` / `ZBROWSER_ICON_PACKS` in [`crates/zenko-browser-core/src/registry.rs`](crates/zenko-browser-core/src/registry.rs) and the pure-Rust 24×24 SVG icon engine [`crates/zenko-webkit/src/icons.rs`](crates/zenko-webkit/src/icons.rs) featuring `Lucide Animated`, `Hugeicons Animated`, `Rune Icons Duotone`, `Rune Icons Outline`, `BigBull UI`, `OpenMono Glyph`, `Apple SF Symbols`, `Samsung One UI`, `Luxury Hairline`, and `Phosphor Duotone` (with spring hover micro-animations for animated packs).
- **Live GTK3 Chrome SVG Icons & Typography Sync:** Wired `gtk_button_set_image` + `gdk_pixbuf_loader` (`librsvg`) SVG rendering in [`crates/zenko-webkit/src/chrome.rs`](crates/zenko-webkit/src/chrome.rs) and [`crates/zenko-webkit/src/ffi.rs`](crates/zenko-webkit/src/ffi.rs), applying font families and pack-matched vector icons live across GTK3 topbar, left sidebar, `zenko://settings`, and `zenko://home` ([`crates/zenko-webkit/src/engine.rs`](crates/zenko-webkit/src/engine.rs), [`crates/zenko-webkit/src/start_page.rs`](crates/zenko-webkit/src/start_page.rs)).
- **Appearance Typography & Icon Pack Pickers (`zenko://settings`):** Added filterable specimen-grid pickers for Typography (`Aa` cards rendered in each preset's real typeface) and Icon Packs (live 4-icon specimen cards with animated hover previews) to Settings → Appearance in [`crates/zenko-webkit/src/internal_pages.rs`](crates/zenko-webkit/src/internal_pages.rs).

## [0.1.4] - 2026-12-21

### Changed
- **Removed Duplicate Top Horizontal Tab Bar:** Updated `sync_tab_bar_visibility` in [`crates/zenko-webkit/src/engine.rs`](crates/zenko-webkit/src/engine.rs) to keep `GtkNotebook` tabs permanently hidden (`0`) so tabs live exclusively in the Zen-style left sidebar, even when the sidebar is collapsed or switched to Bookmarks.
- **Custom Theme-Native Dropdowns on `zenko://settings`:** Replaced all four native `<select>` controls (`Default search engine`, `Top bar density`, `Window controls`, `Preferred engine`) in [`crates/zenko-webkit/src/internal_pages.rs`](crates/zenko-webkit/src/internal_pages.rs) with accessible custom `role="combobox"` / `role="listbox"` dropdowns styled in our `true-black-flat` 60/30/10 tokens (`--surface`, `--raised`, `--ctrl-border`, `--accent` checkmarks, automatic viewport-edge flip-up, full keyboard navigation, and instant live theme updates).
- **Themed GTK3 Popups & Context Menus:** Added 60/30/10 GTK3 CSS styling for `menu`, `.menu`, `.context-menu`, `popover`, `menuitem` (`label`/`arrow`/`separator`), and `window.popup treeview` in [`crates/zenko-webkit/src/chrome.rs`](crates/zenko-webkit/src/chrome.rs) so right-click menus, URL autocomplete popups, and native `<select>` menus on external websites match the active Zenko theme.

## [0.1.3] - 2026-12-21

### Added
- **Firefox-Style Pinned Shortcuts Store (`browser_shortcuts.json`):** Added `BrowserShortcut`, `load_pinned_shortcuts`, `upsert_pinned_shortcut`, and `delete_pinned_shortcut` (`0o600` atomic JSON) in [`crates/zenko-browser-core/src/bookmarks.rs`](crates/zenko-browser-core/src/bookmarks.rs) and declarative defaults in [`crates/zenko-browser-core/src/constants.rs`](crates/zenko-browser-core/src/constants.rs), wired over `zenkoInternal` (`shortcut_upsert` / `shortcut_delete`) with live tab sync in [`crates/zenko-webkit/src/engine.rs`](crates/zenko-webkit/src/engine.rs).
- **Live Browser Chrome Preview & Settings Search (`zenko://settings`):** Added a real-time Zenko Browser chrome wireframe preview in Appearance (reflecting palette, accent, topbar density, and window controls) plus instant cross-section Settings search (`/` shortcut).

### Changed
- **Minimal `true-black-flat` Left-Sidebar Settings Page:** Rebuilt `zenko://settings` in [`crates/zenko-webkit/src/internal_pages.rs`](crates/zenko-webkit/src/internal_pages.rs) using pure monochrome inline SVG icons (zero emojis), dynamic `color-scheme` + custom-themed `<select>`/`<input>` controls, flat lightness-step panels (zero gradients, glows, shadows, or boxed row icons), a `236px` left navigation sidebar, two-column setting bands with live state summaries, and live CSS variable sync across open `zenko://` tabs.
- **Minimal `zenko://home` Start Page:** Simplified [`crates/zenko-webkit/src/start_page.rs`](crates/zenko-webkit/src/start_page.rs) to a serene centered clock, minimal `564px` pill search bar with inline `!bang` detection, and an edge-aligned 6-column grid of `64×64` Firefox-style pinned shortcut tiles (favicons + monogram fallback, hover edit/remove, `+ Add` inline composer); removed the header status bar, pinned bookmarks block, frequent/recent panel, and bottom shortcuts footer.
- **Taller GTK3 Top Navbar (`#zenko-topbar`):** Increased topbar minimum height (`34px` → `42px` default, `28px` → `34px` compact, `24px` → `28px` stealth), button height (`23px` → `28px`), URL bar padding/width, and topbar icon size (`18px` → `20px`) in [`crates/zenko-webkit/src/chrome.rs`](crates/zenko-webkit/src/chrome.rs).

## [0.1.2] - 2026-12-20

### Added
- **Zen-Style Collapsible Left Sidebar (`Ctrl+B` / `◧`):** Added a native GTK3 left sidebar with quick actions (`⌂` Home, `+` New Tab, `★` Bookmarks Panel, `⌕` Find), vertical scrollable tab list, and a bottom `⚙ Settings` footer (`Ctrl+,`).
- **Inline Firefox-Style Bookmarks & Categories Sidebar (`★` / `Ctrl+Shift+O`):** Clicking `★` swaps the left sidebar in-place from Tabs to a themed Bookmarks panel with a `×` close-to-tabs button, pill-shaped live search input, collapsible/expandable category folders (`▾`/`▸`) + `Other Bookmarks`, and full inline CRUD (create/rename/delete folders, save current page into a specific folder, cycle/move bookmarks across categories, and remove bookmarks) backed by [`crates/zenko-browser-core/src/bookmarks.rs`](crates/zenko-browser-core/src/bookmarks.rs) (`0o600` atomic JSON).
- **Live Browser Settings Workbench (`zenko://settings`):** Added [`crates/zenko-webkit/src/internal_pages.rs`](crates/zenko-webkit/src/internal_pages.rs) and `zenko://`-gated `zenkoInternal` message handling for live 60/30/10 theme presets (5 curated presets in `registry.rs` + custom accent picker, chrome style, window controls), search engine, privacy & tracker blocker toggles, engine/performance settings, clear history/cookies/cache, and config persistence in `~/.zenko/zenko.toml` (`save_standalone_browser_settings`).
- **Curved Viewport Corners & Rounded Chrome:** Added seamless `12px` curved viewport framing (`#zenko-viewport-frame` + TrustedHTML-safe `setViewportCorners` Shadow DOM mask in `bridge.js` applied on `WEBKIT_LOAD_COMMITTED`/`WEBKIT_LOAD_FINISHED` and live theme updates) plus pill-shaped search bars (`999px`) and soft `9px–12px` rounded UI chrome.

### Changed
- **Refined Topbar & Controls:** Centered balanced pill URL bar with attached right-side bookmark star (`☆`/`★`), icon-only Take-Over toggle (`⏸`/`▶`), right-side DevTools (`</>`), 60/30/10 themed tooltips, and slim compact GTK + WebKit scrollbars (`WebKitUserStyleSheet`).
- **Redesigned `zenko://home` Welcome Page:** Rebuilt [`crates/zenko-webkit/src/start_page.rs`](crates/zenko-webkit/src/start_page.rs) as a zero-network 60/30/10 command deck with live clock & greeting, inline `!bang` detection badge, `/` focus shortcut, monogram speed-dial bookmarks, and recent/automations grid.
- **Test Coverage:** Expanded workspace unit test suite to 51 passing tests covering bookmarks/category CRUD, standalone settings round-trip, internal pages security gate, and curvy GTK/WebKit chrome CSS.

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
