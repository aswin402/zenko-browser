<a id="readme-top"></a>

<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./assets/hero-dark.jpg">
  <source media="(prefers-color-scheme: light)" srcset="./assets/hero-light.jpg">
  <img alt="ZBrowser — Ultra-Light AI-Native Cross-Platform Rust Browser" src="./assets/hero-dark.jpg" width="100%">
</picture>

<br /><br />

[![Release][release-shield]][release-url]
[![CI][ci-shield]][ci-url]
[![Runtime][runtime-shield]][quickstart-url]
[![Stars][stars-shield]][stars-url]
[![License][license-shield]][license-url]

</div>

---

### One Pure-Rust Browser for Daily Driving and Autonomous Agents

> *Browser automation stacks drag hundreds of megabytes of Electron, Node.js, or Python into RAM, expose local debugging ports, and lock human users out of the session the moment an agent starts.*

**ZBrowser** is an ultra-light, cross-platform desktop browser and multi-engine AI automation runtime written in pure Rust (Edition 2024) with zero Electron, zero Node.js, zero Python, and zero OpenSSL (`rustls` everywhere). It pairs a native daily-driver browser (`zbrowser`, built on `WebKit2GTK-4.1`, `WKWebView`, and `WebView2`) with a 47-action multi-engine automation engine (`zenko-browser` + `zenko-webkit`) that attaches live over owner-only local IPC and hibernates cleanly to `0 MB` RAM when idle.

---

## Highlights

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>OS-Native Footprint &amp; Zero-RAM Hibernation</h3>
      <p>Compiles to native cross-platform binaries on Linux (<code>WebKit2GTK-4.1</code> via runtime <code>dlopen</code>), macOS (<code>WKWebView</code>), and Windows (<code>WebView2</code>) with <code>mimalloc</code> and <code>rustls</code>. Two-stage event-driven idle reaping suspends background tabs and hibernates sidecar sessions all the way to <code>0 MB</code> RAM.</p>
    </td>
    <td width="50%" valign="top">
      <h3>60/30/10 Daily-Driver Chrome &amp; Web Studio</h3>
      <p>Switchable collapsible Left Sidebar or Top Bar, workspaces and pinned icon grids, live-synced <code>zenko://home</code> with 26 bundled animated backdrops, <code>Ctrl/Cmd+K</code> Command Palette, native AdBlock + YouTube Shield, LocalCDN WebExtension, Focus Guard, and built-in Web Studio (WCAG 2.2/APCA A11y, SEO Pro, Tech v2, JSON Studio, Hover Inspector).</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Multi-Engine AI Automation &amp; Human Takeover</h3>
      <p>Unified 47-action <code>BrowserManager</code> orchestrating native WebKit, Chromium-family CDP (Chromium, Helium, Brave, Vivaldi, Edge), Firefox W3C BiDi, and zero-paint engines (Lightpanda, Moli, Obscura). Features Shadow DOM + iframe <code>@eN</code> self-healing refs, W3C WebMCP tool discovery, 0-token replayable recipes, and instant GUI Take-Over without clobbering user tabs.</p>
    </td>
    <td width="50%" valign="top">
      <h3>Zero-Exposure Vault &amp; Defense-in-Depth</h3>
      <p>ChaCha20-Poly1305 AEAD <code>BrowserVault</code> backed by Argon2id v1.3 and OS keyring integration, autonomous blind environment handles (<code>{{env:ALIAS}}</code>), sealed DOM and screenshot masking, owner-only <code>0600</code> local IPC (<code>SO_PEERCRED</code> / <code>getpeereid</code> / constant-time loopback token), strict SSRF guard, and zero-regex secret and prompt-injection scrubbing.</p>
    </td>
  </tr>
</table>

<div align="center">
  <img src="./assets/logo.png" alt="ZBrowser Japanese Neo-Traditional Kitsune-Z Emblem" width="220">
  <br />
  <sub>ZBrowser Emblem — Japanese Neo-Traditional Ink &amp; Watercolor Kitsune-Z Mark</sub>
</div>

---

## Quick Start

### Human Quick Start (30 Seconds)

**Linux & macOS** *(SHA-256 verified installer)*:

```sh
curl -fsSL https://raw.githubusercontent.com/aswin402/zenko-browser/main/scripts/install.sh | bash
zbrowser https://github.com/aswin402/zenko-browser
zbrowser --private
```

**Windows (PowerShell)** *(SHA-256 verified installer)*:

```powershell
irm https://raw.githubusercontent.com/aswin402/zenko-browser/main/scripts/install.ps1 | iex
zbrowser https://github.com/aswin402/zenko-browser
```

> [!TIP]
> Building from source? Run `./scripts/build.sh release -j 1` (prefers `forge` with automatic `cargo` fallback), then `./target/release/zbrowser --install-desktop` to register the native desktop launcher (Linux XDG, macOS `~/Applications`, Windows Start Menu).

### For AI Coding Agents & LLMs

> [!NOTE]
> **Agent Entrypoint:** Before modifying this repository, read [`AGENTS.md`](./AGENTS.md) (mandatory zero-hardcoding, 60/30/10 theme, security, and Zenko compatibility invariants), [`docs/ARCHITECTURE.md`](./docs/ARCHITECTURE.md), and [`docs/PRD.md`](./docs/PRD.md).

**One-Line Setup Prompt** *(paste into Claude Code, Antigravity, or Cursor)*:

```text
Inspect AGENTS.md, docs/ARCHITECTURE.md, and Cargo.toml in this repository, verify the local runtime with `./target/release/zbrowser --check --json` (or build via `./scripts/build.sh check -j 1`), and run targeted tests with `./scripts/build.sh test -j 1 -- --test-threads=1`.
```

**Run as a Framed NDJSON Agent Sidecar** *(zero open ports, 0 MB idle hibernation)*:

```sh
zenko-webkit --rpc --mode headless --data-dir ~/.zenko
```

---

## Architecture & Execution Pipeline

```mermaid
flowchart LR
    A["CLI / Agent / Live IPC (0600)"] --> B["BrowserManager & Smart Router"]
    B --> C["Native WebView / CDP / BiDi"]
    C --> D["bridge.js Perception & Vault"]
    D --> E[("~/.zenko/ Encrypted Vault & Artifacts")]
```

| Stage | Complexity / Budget | Strategy |
| :--- | :---: | :--- |
| Local IPC & Response Routing | `O(1)` | Owner-only `0o600` UNIX socket (`SO_PEERCRED` / `getpeereid`) or constant-time loopback token with `1 << 40` dispatch-ID route map |
| Native Content Filtering | `~1 ms` warm reload | C++ `WebKitUserContentFilterStore` DFA bytecode cached by FNV-1a hash + synchronous `libzenko_webext` LocalCDN rewriting |
| AXTree & `@eN` Perception | `<= 420` nodes / depth `14` | Preloaded `DOCUMENT_START` `bridge.js` IIFE piercing open Shadow DOMs & same-origin iframes with Jaccard stale-ref recovery |
| Memory Governance & Hibernation | `0 MB` idle / `280 MB` headless PSS | Event-driven `tokio::select!` two-stage idle reaper + Linux PSI / macOS `vm_stat` / Win32 memory governor |

---

## Configuration & Secrets Contract

> [!CAUTION]
> Never commit raw passwords, API keys, or session tokens to version control. ZBrowser stores credentials exclusively in owner-only `0o600` ChaCha20-Poly1305 encrypted storage (`~/.zenko/vault.enc` / `browser_vault_v2.enc` + OS keyring) and scrubs raw secrets from stdout, IPC logs, JSON metadata, HAR exports, and LLM tool outputs.

| Environment Variable | Type | Default | Sensitive | Validation / Notes |
| :--- | :---: | :--- | :---: | :--- |
| `ZENKO_WEBKIT_SANDBOX` | `bool` | Enabled | No | Override WebKit2GTK subprocess sandbox behavior when debugging container setups |
| `ZENKO_WEBKIT_WEBGL` | `bool` | `false` (headless) | No | Explicitly enable WebGL in headless WebKit sessions |
| `ZENKO_WEBKIT_DISABLE_GPU` | `bool` | `false` | No | Force software rendering path on hosts with broken GPU/EGL drivers |
| `ZENKO_WEBKIT_RESPECT_HOST_DPI` | `bool` | `false` (`96 DPI` lock) | No | Respect host HiDPI scaling instead of deterministic 96 DPI locking |
| `ZENKO_VAULT_DISABLE_KEYRING` | `bool` | `false` | No | Disable OS keyring integration and use local `0o600` vault key file |
| `ZENKO_WEBKIT_DEBUG` | `flag` | Unset | No | Enable verbose WebKit content-filter and native runtime diagnostics |
| `ZENKO_VERSION` | `string` | Latest release | No | Pin a specific release tag (e.g. `v0.1.33`) when running `scripts/install.sh` |
| `ZENKO_ENV_<ALIAS>` | `handle` | Vault-backed | **Yes** | Domain-scoped blind credential placeholder resolved in-process via `BrowserVault` |

---

## Deep-Dive Accordion

<details>
<summary><strong>Workspace Crates &amp; CLI Workflows</strong></summary>
<br />

| Crate | Purpose |
| :--- | :--- |
| [`crates/zenko-browser-core`](./crates/zenko-browser-core) | Zero-agent-dependency types, declarative registries, `BrowserConfig`, `HomePageConfig`, AdBlock/YouTube Shield, Web Studio auditors (WCAG 2.2/APCA, SEO Pro, Tech v2, JSON Studio), cross-platform OS memory/battery telemetry, zero-exposure env handles, and ChaCha20-Poly1305 `BrowserVault` |
| [`crates/zenko-ui`](./crates/zenko-ui) | Platform-neutral 60/30/10 UI renderers (`zenko://home` with 26 animated backdrops, `zenko://settings`, `zenko://devtools`, `zenko://palette`, `zenko://reader`, `zenko://sidebar`), 10 vector icon packs, NDJSON protocol, and animated TUI |
| [`crates/zenko-browser`](./crates/zenko-browser) | Async multi-engine `BrowserManager` (47 actions across WebKit, CDP, BiDi, and zero-paint engines), embedded `bridge.js`, SSRF guard, AXTree compressor, HAR 1.2 export, pure-Rust PNG diff, 0-token recipes, API Flow discovery, and Benchmark Arena (B1–B7) |
| [`crates/zenko-webkit`](./crates/zenko-webkit) | Native cross-platform `zbrowser` desktop binary and `zenko-webkit` NDJSON sidecar (Linux `GTK3 + WebKit2GTK-4.1`, macOS `tao + WKWebView`, Windows `tao + WebView2`) |
| [`crates/zenko-webkit-ext`](./crates/zenko-webkit-ext) | Pure-Rust `cdylib` WebKit2GTK WebExtension (`libzenko_webext`) for synchronous LocalCDN rewriting and metadata stripping |

| Command | Purpose |
| :--- | :--- |
| `just check -j 1` | Fast workspace typecheck via `./scripts/build.sh` |
| `just test -j 1 -- --test-threads=1` | Run workspace unit tests with low-RAM concurrency |
| `just release -j 1` | Build stripped release binaries (`zbrowser`, `zenko-webkit`) |
| `just install` | Build release binaries and install desktop launcher |
| `zbrowser --check --json` | Verify native OS WebView runtime readiness |
| `zbrowser customize status` | Inspect or live-update theme, wallpapers, widgets, and layout |
| `zbrowser env list` | Manage zero-exposure domain-scoped vault environment handles |
| `zbrowser audit <a11y\|seo\|tech\|json\|redirects>` | Run native headless Web Studio audits from the CLI |

</details>

<details>
<summary><strong>All Installation Methods</strong></summary>
<br />

| Platform / Channel | Command or Package |
| :--- | :--- |
| **Linux &amp; macOS (Installer)** | `curl -fsSL https://raw.githubusercontent.com/aswin402/zenko-browser/main/scripts/install.sh \| bash` |
| **Windows (PowerShell)** | `irm https://raw.githubusercontent.com/aswin402/zenko-browser/main/scripts/install.ps1 \| iex` |
| **Linux Packages** | `.deb` and `.tar.gz` archives on [GitHub Releases](https://github.com/aswin402/zenko-browser/releases) |
| **macOS Universal** | Universal (Apple Silicon + Intel) `.dmg` and Homebrew Cask template in [`packaging/homebrew/zenko-browser.rb`](./packaging/homebrew/zenko-browser.rb) |
| **Windows Setup / Portable** | `Zenko-Browser-*-windows-x86_64-setup.exe` (InnoSetup, no admin required) and `.zip` on [GitHub Releases](https://github.com/aswin402/zenko-browser/releases) |
| **From Source** | `git clone https://github.com/aswin402/zenko-browser.git && cd zenko-browser && ./scripts/build.sh install -j 1` |

</details>

<details>
<summary><strong>Configuration File Reference (~/.zenko/zenko.toml)</strong></summary>
<br />

```toml
[browser]
enabled = true
backend = "auto" # auto | webkit | firefox | helium | safari | brave | vivaldi | edge | cdp | moli | obscura | lightpanda
priority_order = ["webkit", "firefox", "helium", "safari", "brave", "vivaldi", "edge", "cdp"]
default_mode = "headless" # headless | gui | attach
default_profile = "default"
proxy_url = "" # "" = system default, "direct" = bypass proxy, or http(s)/socks5 URL
allow_localhost = true
allow_private_lan = false
block_trackers = true
adblock_level = "standard" # standard | aggressive
youtube_ad_shield = true
adblock_allowlist = []
```

All sensitive files under `~/.zenko/` (`vault.enc`, `vault.key`, `browser_vault_v2.enc`, `zbrowser.sock`, `browser_logins.json`, `browser_history.json`, `browser_bookmarks.json`, `browser_recipes.json`) are written atomically with owner-only `0o600` permissions (or owner-only NTFS ACLs on Windows).

</details>

<details>
<summary><strong>Documentation, Roadmap &amp; Contributing</strong></summary>
<br />

- [Product Requirements Document (PRD)](./docs/PRD.md) — Vision, KPIs, user stories, 47-action AI tool surface, Benchmark Arena (B1–B7), and roadmap
- [Architecture Guide](./docs/ARCHITECTURE.md) — Crate topology, multi-engine adapters, IPC/RPC wire protocol, dynamic FFI, `bridge.js`, and security layout
- [Changelog](./CHANGELOG.md) — Full release history through `v0.1.33`

**Roadmap Highlights:**
- [x] Pure-Rust cross-platform desktop browser (`Linux WebKit2GTK-4.1`, `macOS WKWebView`, `Windows WebView2`) and 47-action multi-engine AI runtime (`v0.1.x`)
- [x] Native Web Studio (WCAG 2.2/APCA A11y, SEO Pro, Tech v2, JSON Studio), LocalCDN WebExtension, Focus Guard, Workspaces, and zero-exposure Argon2id/OS-keyring Vault
- [ ] True concurrent multi-tab loading in `parallel_fanout_extract` and modular submodule splits
- [ ] Browser-level DNS/proxy pinning to eliminate DNS-rebinding TOCTOU windows and CI B7 live E2E matrix

**Contributing:** Fork the repository, create a feature branch (`feat/your-change`), follow the invariants in [`AGENTS.md`](./AGENTS.md), verify with `./scripts/build.sh check -j 1 && ./scripts/build.sh test -j 1 -- --test-threads=1`, and open a pull request.

</details>

---

<div align="center">

[![Rust][rust-badge]][rust-url]
[![WebKit][webkit-badge]][webkit-url]
[![Tokio][tokio-badge]][tokio-url]
[![ChaCha20-Poly1305][crypto-badge]][crypto-url]
[![Mimalloc][mimalloc-badge]][mimalloc-url]

<br />

<sub>Built with Kurohi craftsmanship &middot; Distributed under the <strong>MIT License</strong> &middot; <a href="#readme-top">Back to top ↑</a></sub>

<br /><br />
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./assets/footer-kurohi-sumie-waves-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="./assets/footer-kurohi-sumie-waves-light.png">
  <img alt="Kurohi Sumi-e Ink & Watercolor Waves Footer" src="./assets/footer-kurohi-sumie-waves-dark.png" width="100%">
</picture>

</div>

<!-- MARKDOWN LINKS & IMAGES -->
[release-shield]: https://img.shields.io/github/v/release/aswin402/zenko-browser?style=for-the-badge&labelColor=0d090a&color=ff2414&include_prereleases
[release-url]: https://github.com/aswin402/zenko-browser/releases
[ci-shield]: https://img.shields.io/github/actions/workflow/status/aswin402/zenko-browser/ci.yml?style=for-the-badge&labelColor=0d090a&color=5ee6b0&label=CI
[ci-url]: https://github.com/aswin402/zenko-browser/actions
[runtime-shield]: https://img.shields.io/badge/RUST%202024-ZERO%20ELECTRON-ff8c42?style=for-the-badge&labelColor=0d090a
[quickstart-url]: #quick-start
[stars-shield]: https://img.shields.io/github/stars/aswin402/zenko-browser?style=for-the-badge&labelColor=0d090a&color=ffd07b
[stars-url]: https://github.com/aswin402/zenko-browser/stargazers
[license-shield]: https://img.shields.io/github/license/aswin402/zenko-browser?style=for-the-badge&labelColor=0d090a&color=78dcff
[license-url]: ./LICENSE

[rust-badge]: https://img.shields.io/badge/Rust-2024-0d090a?style=for-the-badge&logo=rust&logoColor=ff8c42
[rust-url]: https://www.rust-lang.org/
[webkit-badge]: https://img.shields.io/badge/Native-WebKit%20%7C%20WKWebView%20%7C%20WebView2-0d090a?style=for-the-badge&logo=safari&logoColor=78dcff
[webkit-url]: ./docs/ARCHITECTURE.md
[tokio-badge]: https://img.shields.io/badge/Tokio-Async%20Runtime-0d090a?style=for-the-badge&logo=rust&logoColor=5ee6b0
[tokio-url]: https://tokio.rs/
[crypto-badge]: https://img.shields.io/badge/Vault-ChaCha20--Poly1305%20%2B%20Argon2id-0d090a?style=for-the-badge&logo=letsencrypt&logoColor=ff2414
[crypto-url]: ./docs/ARCHITECTURE.md#7-security--persistence-layout-zenko
[mimalloc-badge]: https://img.shields.io/badge/Allocator-mimalloc-0d090a?style=for-the-badge&logo=rust&logoColor=ffd07b
[mimalloc-url]: ./Cargo.toml
