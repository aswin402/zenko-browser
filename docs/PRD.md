# Zenko Browser — Product Requirements Document (PRD)

**Version:** 0.1.1  
**Status:** Implemented Baseline (Extracted from Zenko `v0.1.222`)  
**Repository:** `zenko-browser` (`crates/zenko-browser-core`, `crates/zenko-browser`, `crates/zenko-webkit`)

---

## 1. Executive Summary

### Problem Statement
Modern AI-driven browser automation stacks rely on heavy Node.js/Python/Playwright/Electron runtimes (often 200–600 MB RAM at rest), expose local debugging ports or plaintext credentials, and isolate human desktop browsing from AI agent sessions. Meanwhile, lightweight headless engines lack interactive GUI takeover for logins, 2FA, and human-verified workflows.

### Proposed Solution
**Zenko Browser** is a pure-Rust (Edition 2024, zero Node.js, zero Python, zero OpenSSL) dual-purpose platform combining:
1. An ultra-light (**~1.8 MB** stripped) native Linux desktop browser (`zenko-browser`, GTK3 + WebKit2GTK-4.1) with zero telemetry, C++ ad/tracker filtering, `zenko://home`, `!bang` shortcuts, frecency autocomplete, and a ChaCha20-Poly1305 encrypted credential vault.
2. A multi-engine AI browser automation runtime (`zenko-browser` crate + `zenko-webkit` sidecar) supporting headless, visible GUI with Human Takeover, and live attachment over an owner-only (`0600`) UNIX domain socket across WebKit2GTK, Firefox (W3C BiDi), Chromium-family browsers (CDP), and zero-paint headless engines (Lightpanda, Moli, Obscura).

### Success Criteria (Measurable KPIs)
| Metric | Target | Enforcement Mechanism |
|---|---|---|
| Stripped release binary size (`zenko-browser`, `zenko-webkit`) | `<= 2.5 MB` (~1.8 MB current) | `opt-level = "z"`, thin LTO, `strip = "symbols"`, dynamic `dlopen` FFI |
| Idle memory footprint when hibernated | `0 MB` RAM | Two-stage event-driven idle reaper (`180s` default) + `XvfbLease` teardown |
| Active memory governance (PSS) | `<= 280 MB` headless / `<= 520 MB` GUI multi-tab suspend trigger | `enforce_pss_memory_governor` + WebKit `MemoryPressureSettings` (`384 MiB` / `2560 MiB`) |
| Single-instance URL forward latency | `<= 25 ms` (~9 ms target) | Owner-only UNIX socket (`~/.zenko/zenko-browser.sock`) NDJSON IPC |
| Secret exposure rate | `0` plaintext passwords in stdout, IPC, JSON, HAR, or LLM tool outputs | Direct WebKit `zenkoVault` → ChaCha20-Poly1305 `BrowserVault` + zero-regex `scrub_secrets` |
| Offline Benchmark Arena pass rate | `100%` (6/6 workloads B1–B6) | `crates/zenko-browser/src/bench.rs` automated regression suite |

---

## 2. User Experience & Functionality

### User Personas
1. **Linux Desktop Power User:** Wants a fast, minimal, privacy-respecting daily-driver browser (`zenko-browser`) without Electron bloat, telemetry, or forced accounts, featuring `!bang` search, `Ctrl+F`, `Ctrl+Shift+T`, private windows, and local encrypted logins.
2. **AI Agent / Orchestrator (Zenko):** Needs compact semantic DOM/AXTree perception, deterministic multi-step execution, zero-token replayable recipes, network/API flow discovery, and safe human handoff when authentication or verification walls appear.
3. **Human + AI Co-Browser:** Browses normally in `zenko-browser` and lets an AI agent attach live without losing tabs or clobbering active pages, pausing/resuming automation at any moment via a native Take-Over toggle or in-viewport floating pill.

### User Stories & Acceptance Criteria

#### US-1: Standalone Desktop Daily Driver
*As a Linux desktop user, I want an installable native browser with fast startup, zero-network start page, privacy search, and keyboard shortcuts so I can browse daily without Chromium/Electron memory overhead.*
- **Acceptance Criteria:**
  - `--install-desktop` atomically installs `~/.local/bin/zenko-browser`, 256×256 PNG icon, and XDG `.desktop` entry with `new-window` and `private-window` actions (optional `--set-default`).
  - Launches to zero-network `zenko://home` displaying bookmarks, frecency-ranked history, saved recipes, and search bar themed strictly in 60/30/10 `BrowserThemeColors`.
  - Address bar supports 8 free privacy search engines (`duckduckgo`, `brave`, `startpage`, `qwant`, `ecosia`, `mojeek`, `wikipedia`, `google`), 18 `!bang` shortcuts, and frecency `GtkEntryCompletion` autocomplete (up to `120` entries).
  - Supports `Ctrl+L`/`F6`, `Ctrl+T`, `Ctrl+Shift+T` (bounded `16`), `Ctrl+W`, `Ctrl+R`/`F5`, `Ctrl+D`, `Ctrl+F`, `Alt+Left`/`Right`, `Ctrl++/-`/`0`, `F12`, and `Esc`.
  - Native C++ `WebKitUserContentFilterStore` blocks 80+ tracker domains and cosmetic ad containers while preserving YouTube playback via `unless-domain` exemptions.
  - Standalone human browsing persists sanitized HTTP(S) visits to `browser_history.json` (when `save_history = true` and not private/isolated) and refreshes URL autocomplete.

#### US-2: Isolated Private Browsing
*As a user opening `--private`, I want strict session isolation so no cookies, logins, history, or open tab URLs leak to persistent disk.*
- **Acceptance Criteria:**
  - Allocates an ephemeral `/tmp/zenko_browser_private_<pid>_<id>` profile directory and deletes it on exit.
  - Disables UNIX IPC socket listening, session restoration, `browser_last_session.json` writes, history recording, and `zenkoVault` save-login prompts.

#### US-3: Live Agent Attachment & Human Takeover
*As a co-browsing user, I want the AI agent to attach to my running browser without disrupting my work and immediately yield control when I click Pause/Take-Over.*
- **Acceptance Criteria:**
  - Single-instance forwarding opens CLI URLs in the running instance and focuses the window via `~/.zenko/zenko-browser.sock` (`0o600`).
  - Agent attachment opens new tabs rather than overwriting a user's active HTTP(S) tab, and `detach` / non-forced `shutdown` from a socket client keeps the desktop browser running.
  - Toggling Take-Over (GTK header button or Shadow DOM floating pill) immediately blocks mutating agent actions and aborts multi-step `pageAgentAct` loops between steps.
  - Headless ↔ GUI switching reparents `GtkNotebook` in place on X11/XWayland without reloading tabs or dropping state.

#### US-4: Encrypted Credential Vault
*As a user, I want login credentials stored locally with authenticated encryption so neither disk metadata nor AI agent outputs ever see raw passwords.*
- **Acceptance Criteria:**
  - Form submissions in GUI mode post credentials directly to WebKit's native `zenkoVault` message handler and prompt via `#zenko-vaultbar`.
  - Saving encrypts secrets with ChaCha20-Poly1305 AEAD (`vault.enc` + `vault.key`, `0o600` atomic write) under `zbrowser_login:<id>`, storing only non-secret `SavedLoginMeta` in `browser_logins.json`.
  - Agent `credentials(autofill)` decrypts in-process, injects directly into DOM inputs, scrubs output receipts, and never returns plaintext passwords.

#### US-5: Multi-Engine Smart Routing & Visual Escalation
*As an AI agent, I want automatic engine selection so normal tasks stay ultra-light while DRM/WebGL studios and visual captures transparently use capable engines.*
- **Acceptance Criteria:**
  - Default `auto` priority resolves `webkit → firefox → helium → safari → brave → vivaldi → edge → cdp` with 45-second per-`(engine, mode)` failure cooldowns.
  - Optional `headless_fast_engine = true` runs Tier-1 zero-paint engines (`lightpanda`, `moli`, `obscura`) in headless mode and transparently escalates to Tier-2 visual engines on `screenshot`, `pdf`, `show`, or visual audit, carrying live cookies and open URLs across.
  - `auto_domain_routing = true` routes Chrome-first studios/DRM domains (Figma, Google Docs/Sheets/Slides/Meet/Flow, Canva, Netflix, Spotify, Prime Video, Disney+) to CDP when installed.

### Non-Goals
- **No CAPTCHA or anti-bot wall bypassing:** Always surface visible GUI + Human Takeover (`Pause/Resume`) instead.
- **No Electron, Node.js, Python, or OpenSSL runtime dependencies.**
- **No cloud sync, telemetry, crash reporting, or remote account services.**
- **No full Chrome extension ecosystem (`chrome.*` extension store).**

---

## 3. AI System Requirements

### Unified Tool Surface (`BrowserAction`, 47 Actions)
- **Lifecycle & Windows:** `status`, `open`, `show`, `hide`, `close`, `devtools`.
- **Navigation & Tabs:** `navigate`, `back`, `forward`, `reload`, `tabs`, `switch_tab`, `close_tab`, `suspend_idle`.
- **Perception & Inspection:** `tree` (AXTree / dehydrated DOM with `@eN` refs), `extract` (Markdown + structured JSON-LD/OG/tables), `inspect` (computed styles, bounding boxes, occlusion), `diff` (text & pixel visual diff), `page_agent` (`observe`, `act`, `highlight`, `tools`, `call_tool`, `status`, `pause`, `resume`).
- **Interaction:** `click`, `hover`, `move_cursor`, `drag_drop`, `type`, `fill_form`, `select`, `upload_file`, `scroll`, `press_key`, `wait_for`, `dialog`.
- **Network, State & Artifacts:** `downloads` (`hub:artifacts/downloads/`), `state` (`hub:artifacts/states/`), `route` (`block`/`mock`/`list`/`clear` across `fetch` + `XHR` on WebKit and CDP `Fetch`), `emulate` (6 presets + timezone/locale/geo/color-scheme), `frame`, `network` (incl. HAR 1.2), `console`, `cookies`, `screenshot`, `pdf`, `eval_js`, `cdp` (denylist-guarded).
- **Persistence & Zero-Token Automation:** `flow` (`discover`, `save`, `list`, `replay` first-party APIs), `batch` (`run`, `save`, `replay`, `list`, `delete`, `compile_recent` up to 16 steps), `bookmarks`, `credentials`, `history`.

### Agent Perception, Guardrails & Self-Healing
- **Compact AXTree & `@eN` Refs:** Bounded to `420` nodes and depth `14`; prunes noise roles (`none`, `presentation`, `generic`, `InlineTextBox`) and duplicate `StaticText`. Stale SPA refs self-heal via weighted signature + Jaccard similarity scoring.
- **Agent-E Change Observation & Watchdog:** Every mutating action activates a scoped `MutationObserver` (capped at `160` mutations, quiet-window settled) returning DOM/URL/scroll/HTTP-error/console-error deltas; `ActionWatchdog` flags loops after `2` no-change actions or `3` repeated calls.
- **W3C WebMCP Support:** Discovers imperative (`navigator.modelContext` / `document.modelContext`) and declarative (`<form toolname="...">`) tools (up to `32`) for structured invocation.
- **Read-Only Plan Mode Safety:** `is_zbrowser_args_mutating()` classifies read-only vs page-mutating actions declaratively.

### Evaluation Strategy (Benchmark Arena — `crates/zenko-browser/src/bench.rs`)
Quality and regression gates are continuously measured via 7 automated workloads:
- **B1 (AXTree Compression):** Verifies noise pruning, token reduction, and `[axN]` ref extraction.
- **B2 (Lazy 1-RTT Bridge IPC):** Verifies `DOCUMENT_START` version guard eliminates redundant `bridge.js` payloads.
- **B3 (Watchdog State Machine):** Verifies stagnation (`>= 2`) and repeat-loop (`>= 3`) detection accuracy.
- **B4 (API Flow Discovery):** Verifies first-party JSON endpoint recall, telemetry/static filtering, `{{slot}}` parameterization, and credential header stripping.
- **B5 (Snapshot Diff & Wildcard Match):** Verifies deterministic zero-regex diffing and glob matching.
- **B6 (Batch, `!bang`, & Domain Routing):** Verifies recipe constraints, `!bang` resolution, and domain engine hints.
- **B7 (Live SPA E2E, opt-in):** Spawns a local `127.0.0.1` SPA fixture testing Shadow DOM, same+cross-origin iframes, modal `MutationObserver`, dead-button watchdog, HTTP 401/console delta, and WebMCP.

---

## 4. Technical Specifications

### Architecture Overview
Three-crate Cargo workspace (`resolver = "2"`, Rust `>= 1.88`, Edition `2024`):
- `crates/zenko-browser-core`: Zero-agent-dependency types, constants, registries, config loader, history sanitizer, zero-regex secret/markup scrubber, and ChaCha20-Poly1305 `BrowserVault`.
- `crates/zenko-browser`: Async `tokio` `BrowserManager`, `BrowserBackend` trait, `WebKitBackend`, `CdpBackend`, `BidiBackend`, `bridge.js`, SSRF guard, AXTree compressor, PNG pixel diff, HAR 1.2, API Flow engine, profile store, Benchmark Arena.
- `crates/zenko-webkit`: Shared `libzenko_webkit` + `zenko-browser` & `zenko-webkit` native Linux binaries using runtime `dlopen` FFI to GTK3/WebKit2GTK-4.1/Cairo/SoupCookie with `mimalloc`.

See [ARCHITECTURE.md](./ARCHITECTURE.md) for detailed diagrams, wire protocols, FFI internals, and module references.

### Integration Points & Compatibility Contract
- **Primary Consumer:** `/home/aswin/programming/vscode/zenko` consumes `zenko-browser-core` (re-exported via `zenko-core`) and `zenko-browser::BrowserManager`, sharing `~/.zenko/zenko.toml`, `~/.zenko/vault.enc` + `vault.key`, `~/.zenko/browser_*.json`, `~/.zenko/hub/artifacts/`, and `~/.zenko/zenko-browser.sock`.
- **Backward Compatibility:** Public struct additions require `#[serde(default)]`; existing `BrowserManager` signatures and `zenko-webkit` NDJSON RPC methods must remain backward-compatible.

### Security & Privacy Controls
- **SSRF Guard (`ssrf.rs`):** Enforces `http`/`https` only; rejects authority backslashes and userinfo; blocks cloud IMDS (including IPv6 `fd00:ec2::254` and NAT64/6to4/SIIT/v4-mapped embeddings); resolves DNS and validates every IP against `allow_localhost`, `allow_private_lan`, and `allowed_domains`.
- **Secret & Prompt-Injection Scrubbing (`redact.rs`):** Zero-regex single-pass redaction of Vault secrets, PEM keys, auth headers, Telegram bot tokens, and 18 API key prefixes; neutralizes 27 prompt-injection XML tags (`<system>`, `<tool_call>`, etc.).
- **Filesystem & Socket Jailing:** `0o600` UNIX socket (`0o700` parent), atomic `0o600` writes (`write_owner_only_atomic`), downloads jailed to `hub:artifacts/downloads/`, uploads capped at `25 MiB` on WebKit, CDP method denylist (`ZBROWSER_DENIED_CDP_METHODS`).

---

## 5. Risks & Roadmap

### Phased Rollout
- **v0.1 (Current — Shipped Baseline):** Self-contained 3-crate workspace; native `zenko-browser` desktop app + `zenko-webkit` sidecar; WebKit/CDP/BiDi/zero-paint backends; ChaCha20-Poly1305 Vault; `0o600` UNIX IPC; 47-action `BrowserManager`; Benchmark Arena B1–B7; private-mode isolation, standalone history persistence, XHR route parity, and `XvfbLease` hibernation cleanup.
- **v0.2 (Hardening & Modularization):**
  - True concurrent multi-tab loading in `parallel_fanout_extract`.
  - Split monoliths (`zenko-webkit/src/engine.rs`, `zenko-browser/src/lib.rs`, `bridge.js`) into focused submodules with expanded unit test coverage and zero clippy `not_unsafe_ptr_arg_deref` warnings.
  - Eliminate per-reparent GTK signal closure & `GtkCssProvider` leaks in `chrome.rs`.
  - Coordinate `bridge.js` dialog trap with native CDP/BiDi/WebKit dialog events (opt-in vs native modal handoff).
- **v1.0 (Cross-Platform & Production Polish):**
  - Native macOS WebKit/WKWebView backend parity alongside Linux WebKit2GTK-4.1.
  - Browser-level DNS/proxy pinning to eliminate DNS-rebinding TOCTOU windows between Rust SSRF checks and renderer fetches.
  - Standalone `bridge.js` automated JS test harness and CI matrix running B7 live E2E benchmarks.

### Technical Risks & Mitigations
| Risk | Impact | Mitigation |
|---|---|---|
| WebKit2GTK 2.52+ ABI / DMABuf / GStreamer regressions across distros | Blank video frames, audio clock stalls, or SIGSEGV on composited sites | Runtime `dlopen` optional symbol fallbacks, scoped `ZBROWSER_WEBKIT_RAM_DIET_ENV` vs `ZBROWSER_WEBKIT_GUI_ENV`, VA-API rank overrides in headless, unmuted audio sink workaround, bounded `2x` crash auto-reload |
| DNS-rebinding TOCTOU between `ssrf.rs` lookup and browser socket connect | Potential SSRF bypass against internal hosts | Strict `allowed_domains` allowlist option + planned browser proxy/DNS pinning in v1.0 |
| Monolith maintenance cost (`lib.rs` ~6k LOC, `bridge.js` ~5k LOC, `engine.rs` ~4.3k LOC) | Slower reviews and higher regression risk | Incremental submodule extraction + expanded unit tests per crate in v0.2 |
| Snap/Flatpak confinement on Linux (e.g. Snap Firefox AppArmor) | Browser launch failures when accessing `~/.zenko` | Automatic Snap profile relocation (`~/snap/firefox/common/zenko-bidi`) and Snap stub filtering in `discovery.rs` |
