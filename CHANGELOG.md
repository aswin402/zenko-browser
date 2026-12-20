# Changelog

All notable changes to **Zenko Browser** are documented in this file.

## [0.1.0] - 2026-12-20

Initial standalone repository extraction from Zenko `v0.1.222`:
- Created self-contained 3-crate workspace: `zenko-browser-core`, `zenko-browser`, and `zenko-webkit` (zero dependency on Zenko agent internals).
- Ships both `zenko-browser` (1.8 MB standalone desktop browser with owner-only `0600` UNIX socket IPC, single-instance URL forwarding, `zenko://home`, `Ctrl+F`, frecency autocomplete, `Ctrl+Shift+T`, live downloads pill, native Save Login Vault bar, and XDG desktop installer) and `zenko-webkit` (stdin/stdout sidecar).
- Wired cleanly into `/home/aswin/programming/vscode/zenko` via `zenko-browser-core` + `zenko-browser` with full ChaCha20-Poly1305 `SecretVault` interoperability.
