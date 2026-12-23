# Zenko Browser

**Ultra-light, AI-native cross-platform desktop browser & multi-engine automation runtime written in pure Rust.**

- **~3 MB native binary on Linux, macOS & Windows** — uses OS-native engines (`WebKit2GTK-4.1` on Linux, `WKWebView` on macOS, `WebView2` on Windows) with zero Electron, zero Node.js, zero Python, and zero telemetry
- **Minimal 60/30/10 daily-driver desktop browser (`zenko-browser`)** — Zen-style collapsible left sidebar, icon-driven Bookmarks folders, customizable live-synced `zenko://home`, Bencho-physics `Ctrl/Cmd+K` Command Palette, 14 font presets, 10 vector icon packs, native Rust AdBlock & YouTube Shield, HTTPS-First, HTTP/SOCKS5 proxy, ChaCha20-Poly1305 encrypted Password Vault, and native Rust **Web Studio** (Hover Inspector, Pixel Eyedropper with OKLCH/WCAG, Tech Detector, SEO Auditor, Asset Extractor & Bulk Downloader, Auto-Scroll Full-Page Screenshots)
- **Live Zenko Agent Integration:** Owner-only local IPC (`0600` UNIX socket on Linux/macOS with `SO_PEERCRED`/`getpeereid`; token-authenticated loopback IPC on Windows) for single-instance URL forwarding and zero-clobber live agent attachment — hibernates cleanly to `0 MB` RAM in sidecar mode

## Install

### Linux & macOS (one-line verified installer)
```bash
curl -fsSL https://raw.githubusercontent.com/aswin402/zenko-browser/main/scripts/install.sh | bash
```
- **Linux** also ships `.deb` packages and `.tar.gz` archives on [GitHub Releases](https://github.com/aswin402/zenko-browser/releases).
- **macOS** also ships Universal (`Apple Silicon + Intel`) `.dmg` bundles and a Homebrew Cask template in [`packaging/homebrew/zenko-browser.rb`](packaging/homebrew/zenko-browser.rb).

### Windows (PowerShell verified installer)
```powershell
irm https://raw.githubusercontent.com/aswin402/zenko-browser/main/scripts/install.ps1 | iex
```
- Also ships `Zenko-Browser-*-windows-x86_64-setup.exe` (InnoSetup, no admin required) and portable `.zip` archives on [GitHub Releases](https://github.com/aswin402/zenko-browser/releases).

### Build from Source (Linux, macOS, Windows)
```bash
# Build stripped release binaries
./scripts/build.sh release -j 1   # or: cargo build --release -p zenko-webkit --bins

# Install desktop launcher (Linux XDG, macOS ~/Applications/.app, Windows Start Menu)
./target/release/zenko-browser --install-desktop

# Launch standalone desktop browser or private window
zenko-browser https://github.com/aswin402/zenko-browser
zenko-browser --private
```

## Workspace Crates

| Crate | Purpose |
| :--- | :--- |
| `crates/zenko-browser-core` | Cross-platform constants, declarative registries, `BrowserConfig`, `HomePageConfig`, AdBlock/YouTube Shield, Privacy/HTTPS-First, Web Studio, OS memory/battery health (Linux/macOS/Windows), and ChaCha20-Poly1305 `BrowserVault` |
| `crates/zenko-ui` | Cross-platform 60/30/10 UI renderers (`zenko://home`, `settings`, `devtools`/Web Studio, `palette`, `reader`, `sidebar`, 10 icon packs, NDJSON protocol, animated TUI) |
| `crates/zenko-browser` | Multi-engine `BrowserManager` (Zenko native, Chromium/Helium/Brave/Edge CDP, Firefox BiDi, Obscura/Moli/Lightpanda), `bridge.js`, AXTree distillation, SSRF guard, HAR 1.2, PNG pixel diff, 0-token recipes, and Benchmark Arena |
| `crates/zenko-webkit` | Native cross-platform `zenko-browser` desktop binary & `zenko-webkit` sidecar (Linux `GTK3 + WebKit2GTK-4.1`, macOS `tao + WKWebView`, Windows `tao + WebView2`) |

## Documentation

- [Product Requirements Document (PRD)](docs/PRD.md) — Vision, KPIs, user stories, 47-action AI tool surface, benchmark evaluation, and roadmap
- [Architecture Guide](docs/ARCHITECTURE.md) — Crate topology, multi-engine adapters, IPC/RPC protocol, native WebView backends, `bridge.js`, and security/persistence layout

## License

MIT — see [LICENSE](LICENSE).
