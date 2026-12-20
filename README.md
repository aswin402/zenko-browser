# Zenko Browser

**Ultra-light, AI-native Linux desktop browser & multi-engine automation runtime written in pure Rust.**

- **~1.8 MB native binary** (`GTK3 + WebKit2GTK-4.1`, zero Electron, zero Node.js, zero telemetry)
- **Standalone daily-driver desktop browser** (`zenko-browser`) with zero-network `zenko://home` start page, 8 free privacy search engines, 18 Helium-style `!bang` shortcuts, frecency URL autocomplete, `Ctrl+F` find-in-page, `Ctrl+Shift+T` reopen closed tabs, live downloads pill, C++ tracker blocker, and native "Save Login in Zenko Vault?" bar (ChaCha20-Poly1305 encrypted)
- **Live Zenko Agent Integration:** Exposes an owner-only (`0600`) UNIX domain socket (`~/.zenko/zenko-browser.sock`) with 9ms single-instance URL forwarding and zero-clobber live agent attachment — when closed, hibernates cleanly to `0 MB` RAM

## Quick Start

```bash
# Build stripped release binaries (~1.8 MB each)
just release -j 1

# Install into ~/.local/bin + XDG desktop app launcher + icon
./target/release/zenko-browser --install-desktop

# Launch standalone desktop browser
zenko-browser https://github.com/aswin402/zenko

# Open an isolated private window
zenko-browser --private
```

## Workspace Crates

| Crate | Purpose |
| :--- | :--- |
| `crates/zenko-browser-core` | Constants, declarative registries, `BrowserConfig`, `BrowserError`, zero-regex `scrub_secrets`, and `BrowserSecretStore` + ChaCha20-Poly1305 `BrowserVault` |
| `crates/zenko-browser` | Multi-engine `BrowserManager` (WebKit2GTK, Chromium/Helium/Brave/Edge CDP, Firefox BiDi, Obscura/Moli/Lightpanda), `bridge.js`, AXTree distillation, SSRF guard, HAR 1.2, PNG pixel diff, 0-token recipes, and Benchmark Arena |
| `crates/zenko-webkit` | Native Linux `zenko-browser` standalone desktop binary + `zenko-webkit` sidecar RPC binary |

## Documentation

- [Product Requirements Document (PRD)](docs/PRD.md) — Vision, KPIs, user stories, 47-action AI tool surface, benchmark evaluation, and roadmap
- [Architecture Guide](docs/ARCHITECTURE.md) — Crate topology, multi-engine adapters, `0600` UNIX IPC/RPC protocol, dynamic GTK3/WebKit2GTK FFI, `bridge.js`, and security/persistence layout

## License

MIT — see [LICENSE](LICENSE).
