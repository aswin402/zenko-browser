//! `zbrowser` — Standalone installable native desktop browser powered by WebKit2GTK / WKWebView / WebView2.
//! Launches directly into a 60/30/10 desktop window with shared SecretVault, bookmarks, history,
//! and an owner-only UNIX IPC socket (`zbrowser.sock`) so Zenko Agent attaches live on demand.

use mimalloc::MiMalloc;

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

fn main() {
    zenko_webkit::run_cli(true);
}
