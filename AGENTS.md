# Zenko Browser — Agent Instructions

## Project
- **Name:** `zenko-browser` (Standalone AI-Native Linux Desktop Browser & Multi-Engine Automation Stack)
- **Runtime:** Rust 1.88+ (Edition 2024), zero Node.js, zero Python, zero OpenSSL (`rustls`)
- **Package Manager / Build Driver:** Forge (`0xtlt/forge`) with automatic `cargo` fallback via `./scripts/build.sh`
- **Sibling Consumer:** `/home/aswin/programming/vscode/zenko` consumes `crates/zenko-browser-core` and `crates/zenko-browser` directly via Cargo path dependencies and launches `zenko-browser` / `zenko-webkit` binaries (or attaches live to `~/.zenko/zenko-browser.sock`).

## Workspace Architecture
- `crates/zenko-browser-core` — Zero-Zenko-dependency core types, constants, declarative registries (search engines, `!bangs`, device presets, overlay/chrome descriptors), `BrowserConfig`, `BrowserError`, zero-regex secret redactor (`scrub_secrets`), and `BrowserSecretStore` trait + `BrowserVault` (ChaCha20-Poly1305 AEAD, 100% on-disk compatible with Zenko's `~/.zenko/vault.enc` + `vault.key`).
- `crates/zenko-browser` — Multi-engine `BrowserManager` (WebKit2GTK-4.1, Chromium/Helium/Brave/Vivaldi/Edge CDP, Firefox BiDi, Obscura/Moli/Lightpanda zero-paint engines), `bridge.js`, AXTree distillation, SSRF guard, HAR 1.2 export, pure-Rust PNG visual diff, 0-token recipes, parallel fan-out, and Benchmark Arena (`bench.rs`).
- `crates/zenko-webkit` — Shared library (`libzenko_webkit`) + two ~1.8 MB native Linux GTK3/WebKit2GTK-4.1 binaries:
  - `zenko-browser`: Standalone installable desktop browser (`--standalone`, single-instance `0600` UNIX socket IPC forwarding, `--private`, `--new-window`, `--install-desktop`, `zenko://home`, `Ctrl+F`, frecency URL bar autocomplete, `Ctrl+Shift+T`, live downloads pill, native Save Login Vault bar).
  - `zenko-webkit`: Stdin/stdout framed NDJSON sidecar for headless/GUI agent sessions (`0 MB` idle hibernation).

## Commands
- `just check` — Fast workspace typecheck (`-j 1` recommended on constrained RAM)
- `just test` — Run all unit tests (`just test -j 1 -- --test-threads=1`)
- `just build` — Build dev `zenko-browser` & `zenko-webkit`
- `just release` — Build stripped release binaries (`target/release/zenko-browser`, `target/release/zenko-webkit`)
- `just install` — Build release binaries and install desktop launcher (`~/.local/bin/zenko-browser` + `.desktop` + icon)
- `just sweep` / `just clean` — Disk hygiene

## Mandatory Engineering Principles (Non-Negotiable)
1. **Zero Hardcoding:** Centralize all constants, URLs, search engines, `!bangs`, flags, and UI/overlay descriptors in `crates/zenko-browser-core/src/{constants,registry}.rs`.
2. **No `if/else` Ladders or Ad-Hoc Regex:** Prefer declarative data tables, `match`, enum/trait dispatch, binary search over sorted tables, and deterministic byte/arithmetic algorithms.
3. **Error Safety & Low-RAM Discipline:** Never use `.unwrap()` or `.expect()` in production code. Keep `mimalloc`, `rustls`, bounded caches, and zero busy-polling. Always build/test with `-j 1` when system RAM is constrained.
4. **Strict 60/30/10 Color Discipline:** All GTK chrome, `zenko://home`, overlays, and dialogs strictly inherit `BrowserThemeColors` (60% `bg`, 30% `surface`/`text`, 10% single `accent` — default Zenko Obsidian Vermilion `#0a0a0b` / `#141417` / `#ea5829`). Never scatter extra competing colors.
5. **Security & Policy Invariants:**
   - Raw passwords MUST NEVER cross stdout, UNIX IPC logs, plaintext JSON (`browser_logins.json`), or LLM tool outputs. Use WebKit's native `zenkoVault` script message handler -> ChaCha20-Poly1305 `BrowserVault` directly.
   - UNIX IPC socket (`zenko-browser.sock`) MUST remain owner-only `0o600`.
   - Never implement CAPTCHA or anti-bot bypasses; always support visible GUI + human takeover (`Pause/Resume`).
6. **Zenko Compatibility Contract (CRITICAL):**
   - `/home/aswin/programming/vscode/zenko` re-exports `zenko_browser_core::*` inside `zenko-core` and uses `zenko_browser::BrowserManager`.
   - Keep existing public struct fields (`#[serde(default)]` on any newly added fields), public `BrowserManager` method signatures, and `zenko-webkit` NDJSON RPC methods backward-compatible so `zenko` always compiles cleanly against this repo.
   - After breaking or major API changes, verify `just check` in `/home/aswin/programming/vscode/zenko` as well!
7. **GTK3 `no_show_all` Rule:** For any hidden-by-default GTK bar (`find_bar`, `vault_bar`, etc.), always call `gtk_widget_show_all` -> `gtk_widget_hide` BEFORE `gtk_widget_set_no_show_all(bar, 1)`.
