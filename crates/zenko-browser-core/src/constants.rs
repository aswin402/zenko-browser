//! Centralized declarative constants for Zenko Browser (zero hardcoding).

pub const BROWSER_APP_NAME: &str = "zenko";
pub const BROWSER_FILE_MODE_OWNER_ONLY: u32 = 0o600;
pub const BROWSER_DIR_MODE_OWNER_ONLY: u32 = 0o700;
pub const BROWSER_REDACTED_PLACEHOLDER: &str = "[REDACTED]";
pub const BROWSER_HUB_SUBDIR_DOWNLOADS: &str = "artifacts/downloads";
pub const BROWSER_HUB_SUBDIR_STATES: &str = "artifacts/states";
pub const BROWSER_HUB_SUBDIR_FLOWS: &str = "artifacts/flows";

pub const ZBROWSER_WEBKIT_RAM_LIMIT_MB: u32 = 384;
pub const ZBROWSER_WEBKIT_GUI_RAM_LIMIT_MB: u32 = 2560;
pub const ZBROWSER_WEBKIT_RAM_CONSERVATIVE_HEADLESS: f64 = 0.60;
pub const ZBROWSER_WEBKIT_RAM_STRICT_HEADLESS: f64 = 0.85;
pub const ZBROWSER_WEBKIT_RAM_CONSERVATIVE_GUI: f64 = 0.82;
pub const ZBROWSER_WEBKIT_RAM_STRICT_GUI: f64 = 0.94;
pub const ZBROWSER_WEBKIT_RAM_POLL_SECS_HEADLESS: f64 = 4.0;
pub const ZBROWSER_WEBKIT_RAM_POLL_SECS_GUI: f64 = 15.0;
pub const ZBROWSER_WEBKIT_CROSS_ORIGIN_RECYCLE_PSS_MB: u64 = 384;
pub const ZBROWSER_WEBKIT_DPI_PANGO_SCALE: i32 = 1024;
pub const ZBROWSER_WEBKIT_CONTENT_FILTER_ID: &str = "zenko-tracker-policy";
pub const ZBROWSER_WEBKIT_HEADLESS_ASSET_FILTER_ID: &str = "zenko-headless-assets";
pub const ZBROWSER_WEBKIT_CONTENT_FILTER_DIR_NAME: &str = "webkit_filters";
pub const ZBROWSER_WEBKIT_CONTENT_FILTER_TMP_PREFIX: &str = "zenko-webkit-ucf-";
pub const ZBROWSER_WEBKIT_EGL_DISABLE_ENV: &str = "__EGL_VENDOR_LIBRARY_FILENAMES";
pub const ZBROWSER_WEBKIT_EGL_NULL_DEVICE: &str = "/dev/null";
pub const ZBROWSER_WEBKIT_ENABLE_WEBGL_ENV: &str = "ZENKO_WEBKIT_WEBGL";
pub const ZBROWSER_WEBKIT_DISABLE_GPU_ENV: &str = "ZENKO_WEBKIT_DISABLE_GPU";
pub const ZBROWSER_WEBKIT_RESPECT_HOST_DPI_ENV: &str = "ZENKO_WEBKIT_RESPECT_HOST_DPI";
pub const ZBROWSER_BACKEND_FAILURE_COOLDOWN_SECS: u64 = 45;
pub const ZBROWSER_UPLOAD_MAX_FILE_BYTES: usize = 25 * 1024 * 1024;
/// GStreamer VA-API decoder rank override bypassing tiled DMABuf sink modifiers that render
/// black video frames on GTK3 + WebKit2GTK Linux hosts (AMD/Intel).
pub const ZBROWSER_WEBKIT_GST_VAAPI_RANK: &str =
    "vah264dec:NONE,vavp9dec:NONE,vaav1dec:NONE,vah265dec:NONE,vaapih264dec:NONE,vaapivp9dec:NONE,vaapiav1dec:NONE";
/// Lean headless allocator + bounded JSC JIT/GC diet + 96 DPI + GStreamer VA-API guard for `zenko-webkit`.
/// Intentionally omits `WEBKIT_DISABLE_DMABUF_RENDERER`, `WEBKIT_DISABLE_COMPOSITING_MODE`,
/// and `GDK_GL=disable` (which SIGSEGV `-11` in WebKit2GTK 2.52+ on composited sites like YouTube)
/// and keeps JIT tiers + Gigacage enabled so in-place `headless -> gui` reparenting stays 60fps
/// smooth and secure while capping JIT reservation pools (`32 MiB`) and compiler/GC worker threads.
pub const ZBROWSER_WEBKIT_RAM_DIET_ENV: &[(&str, &str)] = &[
    ("MALLOC_ARENA_MAX", "2"),
    ("MALLOC_TRIM_THRESHOLD_", "65536"),
    ("G_SLICE", "always-malloc"),
    ("NO_AT_BRIDGE", "1"),
    ("GSETTINGS_BACKEND", "memory"),
    ("JSC_jitMemoryReservationSize", "33554432"),
    ("JSC_forceRAMSize", "268435456"),
    ("JSC_freeRetiredWasmCode", "1"),
    ("JSC_maxNumWasmFastMemories", "0"),
    ("JSC_numberOfDFGCompilerThreads", "1"),
    ("JSC_numberOfFTLCompilerThreads", "1"),
    ("JSC_numberOfWasmCompilerThreads", "1"),
    ("JSC_numberOfGCMarkers", "1"),
    ("GDK_SCALE", "1"),
    ("GDK_DPI_SCALE", "1"),
    ("GST_GL_WINDOW", "dummy"),
    ("WEBKIT_GST_DMABUF_SINK_DISABLED", "1"),
    ("GST_PLUGIN_FEATURE_RANK", ZBROWSER_WEBKIT_GST_VAAPI_RANK),
];
/// Native desktop GUI environment for `zenko-webkit` / `zenko-browser`: keeps GPU compositing,
/// Gigacage, full multi-core JSC JIT/GC throughput, native allocator arenas, and WebKit's GL video
/// sink enabled for snappy page loads, 60fps interaction, and glitch-free YouTube adaptive
/// playback (`480p -> 720p/1080p`).
/// `WEBKIT_GST_DMABUF_SINK_DISABLED=1` + `ZBROWSER_WEBKIT_GST_VAAPI_RANK` bypass AMD/Intel
/// tiled DMABuf VA-API modifier mismatches in WebKit2GTK 2.52 that cause green/blocky/flickering
/// video glitches on Linux GTK3 + Wayland, while keeping full GPU page compositing active.
/// Strict thread/arena/heap caps remain scoped to `ZBROWSER_WEBKIT_RAM_DIET_ENV` (headless).
pub const ZBROWSER_WEBKIT_GUI_ENV: &[(&str, &str)] = &[
    ("NO_AT_BRIDGE", "1"),
    ("JSC_freeRetiredWasmCode", "1"),
    ("JSC_maxNumWasmFastMemories", "0"),
    ("GDK_SCALE", "1"),
    ("GDK_DPI_SCALE", "1"),
    ("WEBKIT_GST_DMABUF_SINK_DISABLED", "1"),
    ("GST_PLUGIN_FEATURE_RANK", ZBROWSER_WEBKIT_GST_VAAPI_RANK),
];
/// Declarative W3C -> X11/GDK keyboard descriptor table:
/// `(alias, key, code, dom_key_code, gdk_keyval, x11_hw_keycode)`.
pub const ZBROWSER_KEY_DESCRIPTORS: &[(&str, &str, &str, u32, u32, u16)] = &[
    ("Enter", "Enter", "Enter", 13, 0xff0d, 36),
    ("enter", "Enter", "Enter", 13, 0xff0d, 36),
    ("Return", "Enter", "Enter", 13, 0xff0d, 36),
    ("Escape", "Escape", "Escape", 27, 0xff1b, 9),
    ("escape", "Escape", "Escape", 27, 0xff1b, 9),
    ("Esc", "Escape", "Escape", 27, 0xff1b, 9),
    ("Tab", "Tab", "Tab", 9, 0xff09, 23),
    ("tab", "Tab", "Tab", 9, 0xff09, 23),
    ("Backspace", "Backspace", "Backspace", 8, 0xff08, 22),
    ("backspace", "Backspace", "Backspace", 8, 0xff08, 22),
    ("Delete", "Delete", "Delete", 46, 0xffff, 119),
    ("delete", "Delete", "Delete", 46, 0xffff, 119),
    ("ArrowDown", "ArrowDown", "ArrowDown", 40, 0xff54, 116),
    ("Down", "ArrowDown", "ArrowDown", 40, 0xff54, 116),
    ("ArrowUp", "ArrowUp", "ArrowUp", 38, 0xff52, 111),
    ("Up", "ArrowUp", "ArrowUp", 38, 0xff52, 111),
    ("ArrowLeft", "ArrowLeft", "ArrowLeft", 37, 0xff51, 113),
    ("Left", "ArrowLeft", "ArrowLeft", 37, 0xff51, 113),
    ("ArrowRight", "ArrowRight", "ArrowRight", 39, 0xff53, 114),
    ("Right", "ArrowRight", "ArrowRight", 39, 0xff53, 114),
    ("PageDown", "PageDown", "PageDown", 34, 0xff56, 117),
    ("PageUp", "PageUp", "PageUp", 33, 0xff55, 112),
    ("Home", "Home", "Home", 36, 0xff50, 110),
    ("End", "End", "End", 35, 0xff57, 115),
    ("Space", " ", "Space", 32, 0x0020, 65),
    ("Spacebar", " ", "Space", 32, 0x0020, 65),
    (" ", " ", "Space", 32, 0x0020, 65),
];
/// Sorted file extension -> MIME type table for WebKit `DataTransfer` file upload injection (binary searched).
pub const ZBROWSER_UPLOAD_MIME_TYPES: &[(&str, &str)] = &[
    ("avif", "image/avif"),
    ("bmp", "image/bmp"),
    ("css", "text/css"),
    ("csv", "text/csv"),
    ("gif", "image/gif"),
    ("htm", "text/html"),
    ("html", "text/html"),
    ("jpeg", "image/jpeg"),
    ("jpg", "image/jpeg"),
    ("js", "application/javascript"),
    ("json", "application/json"),
    ("md", "text/markdown"),
    ("mp3", "audio/mpeg"),
    ("mp4", "video/mp4"),
    ("pdf", "application/pdf"),
    ("png", "image/png"),
    ("svg", "image/svg+xml"),
    ("tar", "application/x-tar"),
    ("txt", "text/plain"),
    ("wav", "audio/wav"),
    ("webm", "video/webm"),
    ("webp", "image/webp"),
    ("xml", "application/xml"),
    ("yaml", "text/yaml"),
    ("yml", "text/yaml"),
    ("zip", "application/zip"),
];
/// Sorted ad/tracker/beacon domain list compiled into native WebKit `WebKitUserContentFilterStore` rules.
pub const ZBROWSER_TRACKER_DOMAINS: &[&str] = &[
    "2mdn.net",
    "adnxs.com",
    "ads-twitter.com",
    "ads.linkedin.com",
    "ads.reddit.com",
    "ads.tiktok.com",
    "ads.yahoo.com",
    "adsafeprotected.com",
    "adservice.google.com",
    "adsrvr.org",
    "adsystem.com",
    "amazon-adsystem.com",
    "amplitude.com",
    "analytics.tiktok.com",
    "app-measurement.com",
    "bat.bing.com",
    "bingads.microsoft.com",
    "bounceexchange.com",
    "branch.io",
    "bugsnag.com",
    "casalemedia.com",
    "cdn.cookielaw.org",
    "chartbeat.com",
    "chartbeat.net",
    "clarity.ms",
    "cloudflareinsights.com",
    "comscore.com",
    "connect.facebook.net",
    "consent.cookiebot.com",
    "criteo.com",
    "criteo.net",
    "datadoghq-browser-agent.com",
    "demdex.net",
    "doubleclick.net",
    "everesttech.net",
    "exelator.com",
    "facebook.net",
    "fullstory.com",
    "google-analytics.com",
    "googleadservices.com",
    "googlesyndication.com",
    "googletagmanager.com",
    "googletagservices.com",
    "heapanalytics.com",
    "hotjar.com",
    "hotjar.io",
    "hs-analytics.net",
    "hs-scripts.com",
    "indexww.com",
    "intercom.io",
    "krxd.net",
    "liadm.com",
    "logrocket.com",
    "logrocket.io",
    "mathtag.com",
    "media.net",
    "mixpanel.com",
    "moatads.com",
    "newrelic.com",
    "nr-data.net",
    "omtrdc.net",
    "onetrust.com",
    "openx.net",
    "outbrain.com",
    "pendo.io",
    "posthog.com",
    "pubmatic.com",
    "px.ads.linkedin.com",
    "quantserve.com",
    "rubiconproject.com",
    "scorecardresearch.com",
    "segment.com",
    "segment.io",
    "sentry-cdn.com",
    "sentry.io",
    "sharethrough.com",
    "smartadserver.com",
    "snap.licdn.com",
    "taboola.com",
    "tapad.com",
    "teads.tv",
    "triplelift.com",
    "yieldmo.com",
    "zemanta.com",
];
/// Native WebKit C++ `css-display-none` cosmetic ad-container selectors (Helium uBlock-inspired,
/// zero JS runtime overhead; prevents layout/decoding of sponsored ad slots).
pub const ZBROWSER_COSMETIC_AD_SELECTORS: &[&str] = &[
    "ytd-ad-slot-renderer",
    "ytd-promoted-sparkles-web-renderer",
    "ytd-display-ad-renderer",
    "ytd-in-feed-ad-layout-renderer",
    "ytd-banner-promo-renderer",
    "ins.adsbygoogle",
    ".adsbygoogle",
    "[id^=\"google_ads_iframe\"]",
    "[data-ad-slot]",
];
/// Domains exempt from YouTube-sensitive Google ad/cosmetic WebKit Content Blocker rules so
/// YouTube's anti-adblock telemetry never kills active playback mid-stream ("Something went wrong").
pub const ZBROWSER_CONTENT_FILTER_YOUTUBE_EXEMPT_DOMAINS: &[&str] = &[
    "*youtube.com",
    "*youtu.be",
    "*youtube-nocookie.com",
];
/// Google ad/measurement third-party hosts that YouTube probes during playback; blocked everywhere
/// EXCEPT YouTube origins via native WebKit `unless-domain` triggers.
pub const ZBROWSER_YOUTUBE_ANTI_ADBLOCK_SENSITIVE_DOMAINS: &[&str] = &[
    "adservice.google.com",
    "doubleclick.net",
    "google-analytics.com",
    "googleadservices.com",
    "googlesyndication.com",
    "googletagmanager.com",
    "googletagservices.com",
];
/// Resource types blocked natively at WebKit's C++ network layer in headless mode (Obscura-inspired
/// network diet — skips downloading/decoding heavy web fonts and background media when invisible).
pub const ZBROWSER_WEBKIT_HEADLESS_BLOCKED_RESOURCE_TYPES: &[&str] = &["font", "media"];
/// Clean desktop Safari/WebKit User-Agent so modern SPAs and media sites never downgrade to legacy fallbacks.
pub const ZBROWSER_WEBKIT_DEFAULT_USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.3 Safari/605.1.15";
pub const ZBROWSER_WEBKIT_DEFAULT_DPI: f64 = 96.0;
pub const ZBROWSER_WEBKIT_NAV_SETTLE_MS: u32 = 110;
/// Bounded post-commit settle ceiling so streaming/looping-video SPAs return promptly once
/// the document is committed and interactive instead of waiting 30s for background media.
pub const ZBROWSER_WEBKIT_NAV_COMMIT_SETTLE_MS: u32 = 3_500;
/// Minimum WebKit estimated load progress fallback when JS readyState probe is unavailable.
pub const ZBROWSER_WEBKIT_NAV_COMMIT_MIN_PROGRESS: f64 = 0.85;
/// Recheck cadence when post-commit fallback fires while `document.readyState === "loading"`.
pub const ZBROWSER_WEBKIT_NAV_COMMIT_RECHECK_MS: u32 = 1_000;
/// Maximum number of post-commit readyState rechecks before settling regardless of infinite streams.
pub const ZBROWSER_WEBKIT_NAV_COMMIT_MAX_RECHECKS: u8 = 4;
pub const ZBROWSER_WEBKIT_NAV_MAX_REDIRECT_RETRIES: u8 = 2;
/// Sentinel returned by lazy 1-RTT `eval_bridge` in CDP/BiDi when `bridge.js` needs injection.
pub const ZBROWSER_BRIDGE_MISSING_SENTINEL: &str = "__ZENKO_BRIDGE_MISSING__";
pub const ZBROWSER_WEBKIT_MAX_AUTO_RELOAD_ON_CRASH: u8 = 2;
pub const ZBROWSER_WAYLAND_SOCKET_CANDIDATES: &[&str] = &["wayland-0", "wayland-1"];
pub const ZBROWSER_X11_DISPLAY_CANDIDATES: &[u8] = &[0, 1];
/// Snap-confined Firefox cannot access hidden `~/.zenko/` dot-directories under AppArmor;
/// store its isolated BiDi profile inside `~/snap/firefox/common/zenko-bidi` when Snap Firefox is used.
pub const ZBROWSER_SNAP_FIREFOX_PROFILE_REL: &str = "snap/firefox/common/zenko-bidi";
/// Declarative JS statement-block prefixes for automatic async IIFE wrapping in `eval_js` (zero regex).
pub const ZBROWSER_EVAL_JS_STMT_PREFIXES: &[&str] = &[
    "const ",
    "let ",
    "var ",
    "return ",
    "if ",
    "if(",
    "for ",
    "for(",
    "while ",
    "while(",
    "try ",
    "try{",
    "switch ",
    "switch(",
    "throw ",
    "class ",
    "function ",
    "async function ",
];

pub const ZBROWSER_AXTREE_MAX_NODES: usize = 420;
pub const ZBROWSER_AXTREE_MAX_DEPTH: usize = 14;
pub const ZBROWSER_AXTREE_NOISE_ROLES: &[&str] = &[
    "none",
    "presentation",
    "generic",
    "InlineTextBox",
    "LayoutTable",
    "LayoutTableRow",
    "LayoutTableCell",
    "LineBreak",
];
pub const ZBROWSER_AXTREE_INTERACTIVE_ROLES: &[&str] = &[
    "button",
    "link",
    "textbox",
    "searchbox",
    "combobox",
    "listbox",
    "option",
    "checkbox",
    "radio",
    "switch",
    "tab",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "slider",
    "spinbutton",
    "treeitem",
];
pub const ZBROWSER_NAV_CONTEXT_ERROR_MARKERS: &[&str] = &[
    "navigated or closed",
    "execution context was destroyed",
    "cannot find context with specified id",
    "context with specified id",
    "frame load interrupted",
    "javascript evaluation was cancelled",
    "evaluation was canceled",
    "completion handler",
    "no longer reachable",
    "cancelled",
];
/// Declarative error markers indicating the underlying browser process/RPC transport died
/// and the session should be cleanly evicted so the next operation relaunches automatically.
pub const ZBROWSER_DEAD_CHANNEL_MARKERS: &[&str] = &[
    "sidecar disconnected",
    "sidecar closed",
    "write failed",
    "broken pipe",
    "connection closed",
    "websocket closed",
    "cdp channel closed",
    "bidi channel closed",
];

// Phase 10 / ZBrowser: Dual-Mode (Headless + GUI) Native Pure-Rust Multi-Engine Agent Browser
pub const ZBROWSER_DEFAULT_MODE: &str = "headless";
pub const ZBROWSER_DEFAULT_BACKEND: &str = "auto";
pub const ZBROWSER_BACKEND_AUTO: &str = "auto";
pub const ZBROWSER_BACKEND_WEBKIT: &str = "webkit";
pub const ZBROWSER_BACKEND_FIREFOX: &str = "firefox";
pub const ZBROWSER_BACKEND_HELIUM: &str = "helium";
pub const ZBROWSER_BACKEND_SAFARI: &str = "safari";
pub const ZBROWSER_BACKEND_BRAVE: &str = "brave";
pub const ZBROWSER_BACKEND_VIVALDI: &str = "vivaldi";
pub const ZBROWSER_BACKEND_EDGE: &str = "edge";
pub const ZBROWSER_BACKEND_MOLI: &str = "moli";
pub const ZBROWSER_BACKEND_OBSCURA: &str = "obscura";
pub const ZBROWSER_BACKEND_LIGHTPANDA: &str = "lightpanda";
pub const ZBROWSER_BACKEND_CDP: &str = "cdp";
pub const ZBROWSER_BACKENDS: &[&str] = &[
    ZBROWSER_BACKEND_AUTO,
    ZBROWSER_BACKEND_WEBKIT,
    ZBROWSER_BACKEND_FIREFOX,
    ZBROWSER_BACKEND_HELIUM,
    ZBROWSER_BACKEND_SAFARI,
    ZBROWSER_BACKEND_BRAVE,
    ZBROWSER_BACKEND_VIVALDI,
    ZBROWSER_BACKEND_EDGE,
    ZBROWSER_BACKEND_CDP,
    ZBROWSER_BACKEND_MOLI,
    ZBROWSER_BACKEND_OBSCURA,
    ZBROWSER_BACKEND_LIGHTPANDA,
];
/// Default priority order for BOTH GUI and Headless auto-selection:
/// 1. Zenko Browser (`webkit`) -> 2. Firefox (`firefox`) -> 3. User choice (`helium`/`safari`/`brave`/`vivaldi`/`edge`) -> 4. Chrome/Chromium (`cdp`).
pub const ZBROWSER_DEFAULT_PRIORITY_ORDER: &[&str] = &[
    ZBROWSER_BACKEND_WEBKIT,
    ZBROWSER_BACKEND_FIREFOX,
    ZBROWSER_BACKEND_HELIUM,
    ZBROWSER_BACKEND_SAFARI,
    ZBROWSER_BACKEND_BRAVE,
    ZBROWSER_BACKEND_VIVALDI,
    ZBROWSER_BACKEND_EDGE,
    ZBROWSER_BACKEND_CDP,
];
/// Tier-1 zero-paint / structure-first headless engines prioritized ahead of full renderers
/// in `auto` headless mode when `[browser].headless_fast_engine = true`, escalating seamlessly
/// to Tier-2 (`webkit` / `cdp`) on visual/GUI operations (`screenshot`, `pdf`, `show`, `audit`).
pub const ZBROWSER_HEADLESS_FAST_ENGINES: &[&str] = &[
    ZBROWSER_BACKEND_LIGHTPANDA,
    ZBROWSER_BACKEND_MOLI,
    ZBROWSER_BACKEND_OBSCURA,
];
/// Per-tab PSS auto-suspend memory budgets (MB) enforced by `BrowserManager` when `tabs.len() > 1`.
pub const ZBROWSER_AUTO_SUSPEND_PSS_HEADLESS_MB: u64 = 280;
pub const ZBROWSER_AUTO_SUSPEND_PSS_GUI_MB: u64 = 520;
pub const ZBROWSER_BACKEND_ID_MOLI: &str = "moli";
pub const ZBROWSER_BACKEND_ID_OBSCURA: &str = "obscura";
pub const ZBROWSER_BACKEND_ID_LIGHTPANDA: &str = "lightpanda";
pub const ZBROWSER_BACKEND_ID_CDP: &str = "cdp_chromium";
pub const ZBROWSER_BACKEND_ID_FIREFOX: &str = "firefox_bidi";
pub const ZBROWSER_BACKEND_ID_WEBKIT: &str = "webkit2gtk";
pub const ZBROWSER_WAIT_MS_MIN: u64 = 100;
pub const ZBROWSER_WAIT_MS_MAX: u64 = 15_000;
pub const ZBROWSER_HEADLESS_AUDIO_FLAG: &str = "--mute-audio";
pub const ZBROWSER_GUI_AUTOPLAY_FLAG: &str = "--autoplay-policy=no-user-gesture-required";
pub const ZBROWSER_MOLI_BINARIES: &[&str] = &["moli"];
pub const ZBROWSER_OBSCURA_BINARIES: &[&str] = &["obscura"];
pub const ZBROWSER_LIGHTPANDA_BINARIES: &[&str] = &["lightpanda"];
pub const ZBROWSER_WEBKIT_SIDECAR_BINARY: &str = "zenko-webkit";
pub const ZBROWSER_WEBKIT_STARTUP_TIMEOUT_MS: u64 = 10_000;
pub const ZBROWSER_XVFB_BINARY: &str = "Xvfb";
pub const ZBROWSER_WEBKIT_SO_CANDIDATES: &[&str] = &["libwebkit2gtk-4.1.so.0", "libwebkit2gtk-4.1.so"];
pub const ZBROWSER_JSC_SO_CANDIDATES: &[&str] = &[
    "libjavascriptcoregtk-4.1.so.0",
    "libjavascriptcoregtk-4.1.so",
];
pub const ZBROWSER_GTK_SO_CANDIDATES: &[&str] = &["libgtk-3.so.0", "libgtk-3.so"];
pub const ZBROWSER_GDK_SO_CANDIDATES: &[&str] = &["libgdk-3.so.0", "libgdk-3.so"];
pub const ZBROWSER_GDK_PIXBUF_SO_CANDIDATES: &[&str] =
    &["libgdk_pixbuf-2.0.so.0", "libgdk_pixbuf-2.0.so"];
pub const ZBROWSER_APP_ID: &str = "zenko-browser";
pub const ZBROWSER_APP_NAME: &str = "Zenko Browser";
pub const ZBROWSER_GLIB_SO_CANDIDATES: &[&str] = &["libglib-2.0.so.0", "libglib-2.0.so"];
pub const ZBROWSER_GOBJECT_SO_CANDIDATES: &[&str] = &["libgobject-2.0.so.0", "libgobject-2.0.so"];
pub const ZBROWSER_GIO_SO_CANDIDATES: &[&str] = &["libgio-2.0.so.0", "libgio-2.0.so"];
pub const ZBROWSER_CAIRO_SO_CANDIDATES: &[&str] = &["libcairo.so.2", "libcairo.so"];
pub const ZBROWSER_DEFAULT_PROFILE: &str = "default";
pub const ZBROWSER_PROFILES_DIR_NAME: &str = "browser_profiles";
pub const ZBROWSER_DEFAULT_VIEWPORT_WIDTH: u32 = 1280;
pub const ZBROWSER_DEFAULT_VIEWPORT_HEIGHT: u32 = 840;
pub const ZBROWSER_XVFB_MIN_WIDTH: u32 = 1920;
pub const ZBROWSER_XVFB_MIN_HEIGHT: u32 = 1200;
pub const ZBROWSER_VIEWPORT_SETTLE_MS: u64 = 120;
pub const ZBROWSER_CLICK_NAV_SETTLE_MS: u64 = 180;
pub const ZBROWSER_MOBILE_USER_AGENT: &str =
    "Mozilla/5.0 (iPhone; CPU iPhone OS 18_3 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.3 Mobile/15E148 Safari/604.1";
pub const ZBROWSER_MIN_VIEWPORT: u32 = 320;
pub const ZBROWSER_MAX_VIEWPORT: u32 = 3840;
pub const ZBROWSER_DEFAULT_IDLE_TIMEOUT_SECS: u64 = 180;
pub const ZBROWSER_DEFAULT_TAB_SUSPEND_SECS: u64 = 60;
pub const ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS: u64 = 25;
pub const ZBROWSER_MAX_ACTION_TIMEOUT_SECS: u64 = 180;
pub const ZBROWSER_DEFAULT_NAV_TIMEOUT_SECS: u64 = 30;
pub const ZBROWSER_DEFAULT_WAIT_TIMEOUT_SECS: u64 = 12;
pub const ZBROWSER_DEFAULT_MAX_CHARS: usize = 9_000;
pub const ZBROWSER_MIN_MAX_CHARS: usize = 800;
pub const ZBROWSER_HARD_MAX_CHARS: usize = 24_000;
pub const ZBROWSER_MAX_TABS: usize = 12;
pub const ZBROWSER_MAX_NETWORK_RING: usize = 60;
pub const ZBROWSER_MAX_CONSOLE_RING: usize = 60;
pub const ZBROWSER_CDP_STARTUP_TIMEOUT_MS: u64 = 12_000;
pub const ZBROWSER_CDP_POLL_INTERVAL_MS: u64 = 12;
pub const ZBROWSER_CDP_SLOW_POLL_INTERVAL_MS: u64 = 35;
pub const ZBROWSER_CDP_FAST_POLL_PROBES: u32 = 25;
/// Bounded tail buffer for child browser stderr diagnostics captured during startup.
pub const ZBROWSER_STDERR_TAIL_MAX_BYTES: usize = 600;
pub const ZBROWSER_SPA_MIN_HTML_BYTES: usize = 6_000;
pub const ZBROWSER_SPA_MAX_TEXT_CHARS: usize = 240;
pub const ZBROWSER_PLAYWRIGHT_CACHE_REL: &str = ".cache/ms-playwright";
pub const ZBROWSER_DISPLAY_MODES: &[&str] = &["headless", "gui", "attach"];
pub const ZBROWSER_COOKIE_OPS: &[&str] = &["list", "clear"];
pub const ZBROWSER_DIALOG_OPS: &[&str] = &["status", "accept", "dismiss"];
pub const ZBROWSER_STATE_OPS: &[&str] = &["save", "load", "list"];
pub const ZBROWSER_ROUTE_OPS: &[&str] = &["block", "mock", "list", "clear"];
pub const ZBROWSER_DIFF_OPS: &[&str] = &["baseline", "compare"];
pub const ZBROWSER_FRAME_OPS: &[&str] = &["list", "select", "main"];
pub const ZBROWSER_EMULATE_DEVICES: &[&str] = &[
    "desktop", "laptop", "tablet", "mobile", "iphone", "pixel", "reset",
];
pub const ZBROWSER_COLOR_SCHEMES: &[&str] = &["light", "dark", "no-preference"];
pub const ZBROWSER_PIXEL_DIFF_DEFAULT_TOLERANCE: u8 = 16;
pub const ZBROWSER_PNG_MAX_BYTES: usize = 16 * 1024 * 1024;
pub const ZBROWSER_AUDIT_MAX_FINDINGS: usize = 40;
pub const ZBROWSER_WCAG_AA_NORMAL_RATIO: f64 = 4.5;
pub const ZBROWSER_WCAG_AA_LARGE_RATIO: f64 = 3.0;
pub const ZBROWSER_MOUSE_BUTTONS: &[&str] = &["left", "right", "middle"];
pub const ZBROWSER_BLOCKED_ASSET_PATTERNS: &[&str] = &[
    "*.png", "*.jpg", "*.jpeg", "*.gif", "*.webp", "*.mp4", "*.webm", "*.mov", "*.mp3", "*.wav",
    "*.woff", "*.woff2", "*.ttf", "*.otf",
];
/// Declarative privacy/speed tracker & analytics URL blocklist (keeps CSS intact so layout/visibility stay accurate).
pub const ZBROWSER_TRACKER_URL_PATTERNS: &[&str] = &[
    "*://*.google-analytics.com/*",
    "*://*.googletagmanager.com/*",
    "*://*.doubleclick.net/*",
    "*://*.googlesyndication.com/*",
    "*://*.facebook.net/*",
    "*://connect.facebook.net/*",
    "*://*.hotjar.com/*",
    "*://*.segment.io/*",
    "*://*.segment.com/*",
    "*://*.mixpanel.com/*",
    "*://*.clarity.ms/*",
    "*://*.amplitude.com/*",
    "*://*.fullstory.com/*",
    "*://*.newrelic.com/*",
    "*://*.sentry.io/*",
    "*://*.intercom.io/*",
    "*://*.tiktok.com/i18n/pixel/*",
    "*://*.ads-twitter.com/*",
];
pub const ZBROWSER_IGNORED_URL_PREFIXES: &[&str] = &[
    "chrome://omnibox-popup",
    "chrome://new-tab-page-third-party",
    "devtools://",
    "chrome-extension://",
    "chrome-untrusted://",
];
pub const ZBROWSER_DEVTOOLS_ACTIVE_PORT_DIRS: &[&str] = &[
    ".config/google-chrome",
    ".config/chromium",
    ".config/BraveSoftware/Brave-Browser",
    ".config/microsoft-edge",
    "Library/Application Support/Google/Chrome",
    "Library/Application Support/Chromium",
    "Library/Application Support/BraveSoftware/Brave-Browser",
];
/// Declarative security denylist for the raw `zbrowser(action="cdp")` escape hatch
/// (prevents bypassing Zenko's workspace/hub upload & download jails or raw host filesystem reads).
pub const ZBROWSER_DENIED_CDP_METHODS: &[&str] = &[
    "browser.",
    "page.navigate",
    "page.setdocumentcontent",
    "page.addscripttoevaluateonnewdocument",
    "page.setdownloadbehavior",
    "target.createtarget",
    "network.getallcookies",
    "network.getcookies",
    "storage.getcookies",
    "fetch.",
    "runtime.evaluate",
    "dom.setfileinputfiles",
    "io.read",
    "io.resolveblob",
    "filesystem.",
    "systeminfo.",
    "tracing.",
];
pub const ZBROWSER_SENSITIVE_COOKIE_TOKENS: &[&str] = &[
    "session",
    "token",
    "auth",
    "jwt",
    "sid",
    "csrf",
    "xsrf",
    "secret",
    "key",
    "pass",
    "oauth",
    "bearer",
    "credential",
    "login",
];
pub const ZBROWSER_ALL_ACTIONS: &[&str] = &[
    "status",
    "open",
    "show",
    "hide",
    "navigate",
    "back",
    "forward",
    "reload",
    "tabs",
    "switch_tab",
    "close_tab",
    "suspend_idle",
    "tree",
    "extract",
    "inspect",
    "diff",
    "click",
    "hover",
    "move_cursor",
    "drag_drop",
    "type",
    "fill_form",
    "select",
    "upload_file",
    "scroll",
    "press_key",
    "wait_for",
    "dialog",
    "downloads",
    "state",
    "route",
    "emulate",
    "frame",
    "network",
    "console",
    "cookies",
    "screenshot",
    "pdf",
    "eval_js",
    "cdp",
    "page_agent",
    "devtools",
    "flow",
    "bookmarks",
    "credentials",
    "history",
    "batch",
    "close",
];
pub const ZBROWSER_READ_ONLY_ACTIONS: &[&str] = &[
    "status",
    "open",
    "show",
    "hide",
    "navigate",
    "back",
    "forward",
    "reload",
    "tabs",
    "switch_tab",
    "close_tab",
    "suspend_idle",
    "tree",
    "extract",
    "inspect",
    "diff",
    "move_cursor",
    "emulate",
    "frame",
    "scroll",
    "wait_for",
    "downloads",
    "network",
    "console",
    "screenshot",
    "pdf",
    "devtools",
    "detect_tech",
    "seo_audit",
    "extract_assets",
    "extract_palette",
    "pick_color",
    "inspect_typography",
    "close",
];
pub const ZBROWSER_BRIDGE_VERSION: u32 = 21;
pub const ZBROWSER_BATCH_MAX_STEPS: usize = 16;
pub const ZBROWSER_PARALLEL_FANOUT_MAX_URLS: usize = 6;
pub const ZBROWSER_RECORDER_MAX_STEPS: usize = 32;
pub const ZBROWSER_RECIPES_FILENAME: &str = "browser_recipes.json";
pub const ZBROWSER_BATCH_RECIPE_OPS: &[&str] = &[
    "run",
    "save",
    "replay",
    "list",
    "delete",
    "compile_recent",
];
/// Declarative per-domain engine hints used when `[browser].auto_domain_routing = true`
/// and `backend = "auto"`: heavy Chrome-first web studios & Widevine DRM streaming domains
/// route automatically to Chromium/Helium (`cdp`) when available, preserving cookies & URL.
pub const ZBROWSER_DOMAIN_ENGINE_HINTS: &[(&str, &str)] = &[
    ("labs.google", ZBROWSER_BACKEND_CDP),
    ("flow.google", ZBROWSER_BACKEND_CDP),
    ("docs.google.com", ZBROWSER_BACKEND_CDP),
    ("sheets.google.com", ZBROWSER_BACKEND_CDP),
    ("slides.google.com", ZBROWSER_BACKEND_CDP),
    ("meet.google.com", ZBROWSER_BACKEND_CDP),
    ("figma.com", ZBROWSER_BACKEND_CDP),
    ("canva.com", ZBROWSER_BACKEND_CDP),
    ("netflix.com", ZBROWSER_BACKEND_CDP),
    ("open.spotify.com", ZBROWSER_BACKEND_CDP),
    ("primevideo.com", ZBROWSER_BACKEND_CDP),
    ("disneyplus.com", ZBROWSER_BACKEND_CDP),
];
pub const ZBROWSER_DEFAULT_SEARCH_ENGINE: &str = "duckduckgo";
pub const ZBROWSER_BOOKMARKS_FILENAME: &str = "browser_bookmarks.json";
pub const ZBROWSER_BOOKMARK_CATEGORIES_FILENAME: &str = "browser_bookmark_categories.json";
pub const ZBROWSER_HISTORY_FILENAME: &str = "browser_history.json";
pub const ZBROWSER_SAVED_LOGINS_FILENAME: &str = "browser_logins.json";
pub const ZBROWSER_LOGIN_NEVER_FILENAME: &str = "browser_login_never.json";
pub const ZBROWSER_VAULT_ENC_FILENAME: &str = "vault.enc";
pub const ZBROWSER_VAULT_KEY_FILENAME: &str = "vault.key";
pub const ZBROWSER_VAULT_SHIELD_FILENAME: &str = "vault_shield.json";
pub const ZBROWSER_VAULT_V2_FILENAME: &str = "browser_vault_v2.enc";
pub const ZBROWSER_VAULT_AUDIT_FILENAME: &str = "browser_vault_audit.jsonl";
pub const ZBROWSER_VAULT_KEYRING_SERVICE: &str = "ai.zenko.browser.vault";
pub const ZBROWSER_VAULT_KEYRING_ACCOUNT: &str = "master_vault_key_v2";
pub const ZBROWSER_VAULT_DISABLE_KEYRING_ENV: &str = "ZENKO_VAULT_DISABLE_KEYRING";
pub const ZBROWSER_VAULT_MSG_HANDLER: &str = "zenkoVault";
/// Bitwarden-grade Argon2id v1.3 defaults (64 MiB memory-hard, 3 iterations, 1 lane).
pub const ZBROWSER_ARGON2_MEMORY_KIB: u32 = 65_536;
pub const ZBROWSER_ARGON2_ITERATIONS: u32 = 3;
pub const ZBROWSER_ARGON2_PARALLELISM: u32 = 1;
/// KeePassXC/Bitwarden clipboard auto-clear window (seconds) after copying a secret.
pub const ZBROWSER_CLIPBOARD_AUTOCLEAR_SECS: u32 = 25;
pub const ZBROWSER_VAULT_AUDIT_MAX_ENTRIES: usize = 500;
pub const ZBROWSER_TOTP_DEFAULT_PERIOD_SECS: u64 = 30;
pub const ZBROWSER_TOTP_DEFAULT_DIGITS: u32 = 6;
pub const ZBROWSER_INTERNAL_MSG_HANDLER: &str = "zenkoInternal";
pub const ZBROWSER_SHIELD_MSG_HANDLER: &str = "zenkoShield";
pub const ZBROWSER_ADBLOCK_CUSTOM_RULES_FILENAME: &str = "adblock_custom.txt";
pub const ZBROWSER_ADBLOCK_LISTS_DIR: &str = "adblock_lists";
pub const ZBROWSER_DEFAULT_ADBLOCK_LEVEL: &str = "standard";
pub const ZBROWSER_ADBLOCK_MAX_WEBKIT_RULES: usize = 35_000;
pub const ZBROWSER_INSPECTOR_DEFAULT_LIMIT: usize = 40;
pub const ZBROWSER_INSPECTOR_MAX_LIMIT: usize = 120;
pub const ZBROWSER_DESKTOP_BINARY: &str = "zenko-browser";
pub const ZBROWSER_IPC_SOCKET_NAME: &str = "zenko-browser.sock";
pub const ZBROWSER_DESKTOP_GENERIC_NAME: &str = "AI-Native Web Browser";
pub const ZBROWSER_DESKTOP_COMMENT: &str = "Ultra-light native Linux web browser powered by Zenko";
pub const ZBROWSER_DESKTOP_MIME_TYPES: &str =
    "text/html;text/xml;application/xhtml+xml;x-scheme-handler/http;x-scheme-handler/https;";
pub const ZBROWSER_DESKTOP_CATEGORIES: &str = "Network;WebBrowser;";
pub const ZBROWSER_TUI_SPINNER_FRAMES: &[&str] =
    &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
pub const ZBROWSER_TUI_SPINNER_FRAME_MS: u64 = 60;
pub const ZBROWSER_TUI_BAR_WIDTH: usize = 28;
pub const ZBROWSER_INSTALL_STEPS: &[&str] = &[
    "Resolving target paths",
    "Installing binary (~/.local/bin)",
    "Writing 256x256 app icon",
    "Registering XDG desktop launcher",
    "Refreshing desktop & icon caches",
    "Applying default browser setting",
];
pub const ZBROWSER_UNINSTALL_STEPS: &[&str] = &[
    "Removing ~/.local/bin binary",
    "Removing XDG desktop entry",
    "Removing hicolor app icon",
    "Refreshing desktop database",
];
pub const ZBROWSER_IPC_CONNECT_TIMEOUT_MS: u64 = 1_500;
pub const ZBROWSER_IPC_DISPATCH_ID_BASE: u64 = 1u64 << 40;
pub const ZBROWSER_IPC_MAX_LINE_BYTES: usize = 4 * 1024 * 1024;
pub const ZBROWSER_IPC_MAX_CLIENTS: usize = 16;
pub const ZBROWSER_WEBKIT_SANDBOX_ENV: &str = "ZENKO_WEBKIT_SANDBOX";
pub const ZBROWSER_IDLE_TAB_HIBERNATE_SECS: u64 = 600;
pub const ZBROWSER_IDLE_TAB_MIN_COUNT: usize = 2;
pub const ZBROWSER_IDLE_TAB_POLL_MS: u32 = 30_000;
/// Grace period (seconds) before closed auxiliary UI WebViews (`devtools_view`, `palette_view`)
/// are reaped to reclaim their dedicated `WebKitWebProcess` RAM (~45–70 MB PSS each).
pub const ZBROWSER_AUX_VIEW_IDLE_REAP_SECS: u64 = 150;
/// Shorter grace period (seconds) for closed auxiliary WebViews under `memory_saver_mode = "maximum"`.
pub const ZBROWSER_AUX_VIEW_IDLE_REAP_MAX_SAVER_SECS: u64 = 45;
/// Linux kernel Pressure Stall Information (PSI) memory path for proactive low-RAM hibernation.
pub const ZBROWSER_PROC_PSI_MEMORY_PATH: &str = "/proc/pressure/memory";
/// Linux `/proc/meminfo` path for `MemAvailable` / `MemTotal` pressure fallback.
pub const ZBROWSER_PROC_MEMINFO_PATH: &str = "/proc/meminfo";
/// Linux sysfs power supply directory for zero-dependency AC vs. battery detection.
pub const ZBROWSER_SYS_POWER_SUPPLY_DIR: &str = "/sys/class/power_supply";
/// PSI `some avg10` (%) threshold triggering elevated proactive background tab sleep + cache trim
/// (guarded by `ZBROWSER_MEM_AVAIL_PSI_GUARD_PCT` so transient cache reclaim on plentiful RAM stays calm).
pub const ZBROWSER_PSI_ELEVATED_SOME_AVG10: f64 = 10.0;
/// PSI `some avg10` (%) threshold triggering critical background tab reclamation under tight RAM.
pub const ZBROWSER_PSI_CRITICAL_SOME_AVG10: f64 = 30.0;
/// PSI `full avg10` (%) threshold indicating sustained system-wide memory thrashing.
pub const ZBROWSER_PSI_CRITICAL_FULL_AVG10: f64 = 15.0;
/// PSI `full avg10` (%) hard emergency ceiling regardless of `MemAvailable`.
pub const ZBROWSER_PSI_EMERGENCY_FULL_AVG10: f64 = 25.0;
/// `MemAvailable / MemTotal` (%) ceiling below which PSI stalls escalate pressure level.
pub const ZBROWSER_MEM_AVAIL_PSI_GUARD_PCT: f64 = 25.0;
/// `MemAvailable / MemTotal` (%) below which memory pressure is elevated.
pub const ZBROWSER_MEM_AVAIL_ELEVATED_PCT: f64 = 15.0;
/// `MemAvailable / MemTotal` (%) below which memory pressure is critical.
pub const ZBROWSER_MEM_AVAIL_CRITICAL_PCT: f64 = 8.0;
/// Minimum tab idle duration (seconds) before elevated-pressure hibernation sleeps a background tab.
pub const ZBROWSER_PSI_MIN_TAB_IDLE_ELEVATED_SECS: u64 = 60;
/// Minimum tab idle duration (seconds) before critical-pressure hibernation sleeps a background tab.
pub const ZBROWSER_PSI_MIN_TAB_IDLE_CRITICAL_SECS: u64 = 15;
/// Floor (seconds) when battery power halves the configured background tab sleep timer.
pub const ZBROWSER_BATTERY_MIN_TAB_IDLE_SECS: u64 = 90;
/// Battery capacity (%) threshold for aggressive low-battery power saver scaling.
pub const ZBROWSER_BATTERY_LOW_PCT: u8 = 25;
/// Stamp-validated shield manifest filename persisted inside `<profile_dir>/webkit_filters/`.
pub const ZBROWSER_SHIELD_MANIFEST_FILENAME: &str = "shield_manifest.json";
/// Schema version for `shield_manifest.json`; bump whenever compiled filter layout changes.
pub const ZBROWSER_SHIELD_MANIFEST_SCHEMA_VERSION: u32 = 1;
pub const ZBROWSER_DEFAULT_MEMORY_SAVER_MODE: &str = "balanced";
pub const ZBROWSER_PRECONNECT_MSG_HANDLER: &str = "zenkoPreconnect";
pub const ZBROWSER_HOVER_PRECONNECT_DELAY_MS: u32 = 45;
pub const ZBROWSER_HOVER_PRECONNECT_MAX_CACHE: usize = 64;
pub const ZBROWSER_SESSION_RESTORE_MAX_TABS: usize = 16;
pub const ZBROWSER_INTERNAL_SCHEME: &str = "zenko";
pub const ZBROWSER_CRASH_PAGE_URI: &str = "zenko://crash";
pub const ZBROWSER_ERROR_PAGE_URI: &str = "zenko://error";
/// Native 60fps top-edge loading progress bar & smooth page/tab dissolve constants.
pub const ZBROWSER_NAV_PROGRESS_BAR_HEIGHT_PX: f64 = 2.5;
pub const ZBROWSER_NAV_PROGRESS_INITIAL: f64 = 0.14;
pub const ZBROWSER_NAV_PROGRESS_REDIRECT_FLOOR: f64 = 0.28;
pub const ZBROWSER_NAV_PROGRESS_SMOOTH_ALPHA: f64 = 0.24;
pub const ZBROWSER_NAV_PROGRESS_FADE_MS: f64 = 220.0;
pub const ZBROWSER_NAV_TRANSITION_MS: f64 = 160.0;
pub const ZBROWSER_TAB_SWITCH_TRANSITION_MS: f64 = 135.0;
pub const ZBROWSER_NAV_VEIL_MAX_ALPHA: f64 = 0.34;
pub const ZBROWSER_NAV_TAB_VEIL_START: f64 = 0.72;
/// Main-thread UI & I/O coalescing timers for stutter-free page loads.
pub const ZBROWSER_SIDEBAR_SYNC_DEBOUNCE_MS: u32 = 32;
pub const ZBROWSER_HISTORY_FLUSH_DEBOUNCE_MS: u32 = 400;
pub const ZBROWSER_URL_PREFETCH_DEBOUNCE_MS: u32 = 140;
pub const ZBROWSER_STARTUP_PREFETCH_SHORTCUTS_MAX: usize = 4;
pub const ZBROWSER_CAIRO_ICON_CACHE_MAX: usize = 256;
pub const ZBROWSER_TAB_MAX_CRASH_RELOADS: u8 = 2;
pub const ZBROWSER_VAULT_PROMPT_TTL_SECS: u64 = 45;
pub const ZBROWSER_PASSWORD_GEN_DEFAULT_LEN: usize = 20;
pub const ZBROWSER_LAST_SESSION_FILENAME: &str = "browser_last_session.json";
pub const ZBROWSER_SHORTCUTS_FILENAME: &str = "browser_shortcuts.json";
/// Default Firefox-style pinned shortcuts shown on `zenko://home` before the user customizes them.
pub const ZBROWSER_DEFAULT_PINNED_SHORTCUTS: &[(&str, &str)] = &[
    ("GitHub", "https://github.com"),
    ("YouTube", "https://www.youtube.com"),
    ("Wikipedia", "https://en.wikipedia.org"),
    ("Claude", "https://claude.ai"),
    ("MDN", "https://developer.mozilla.org"),
];
pub const ZBROWSER_START_PAGE_URI: &str = "zenko://home";
pub const ZBROWSER_BOOKMARKS_PAGE_URI: &str = "zenko://bookmarks";
pub const ZBROWSER_SETTINGS_PAGE_URI: &str = "zenko://settings";
pub const ZBROWSER_READER_PAGE_URI: &str = "zenko://reader";
pub const ZBROWSER_DEVTOOLS_PAGE_URI: &str = "zenko://devtools";
pub const ZBROWSER_PALETTE_PAGE_URI: &str = "zenko://palette";
pub const ZBROWSER_SIDEBAR_HOTEDGE_PX: i32 = 8;
pub const ZBROWSER_SIDEBAR_HOVER_ENTER_DELAY_MS: u32 = 45;
pub const ZBROWSER_SIDEBAR_HOVER_HIDE_MS: u32 = 260;
pub const ZBROWSER_TOP_DRAG_STRIP_PX: i32 = 8;
pub const ZBROWSER_SIDEBAR_TRANSITION_MS: u32 = 210;
pub const ZBROWSER_SIDEBAR_CLOSE_MS: u64 = 190;
/// Maximum deadline (ms) for synchronized side-by-side expand commit before revealing unconditionally
/// (matches Firefox WebRender's compositor resize sync deadline so hung pages never stall closing).
pub const ZBROWSER_RESIZE_SYNC_TIMEOUT_MS: u32 = 220;
pub const ZBROWSER_PALETTE_TRANSITION_MS: u32 = 180;
pub const ZBROWSER_PALETTE_FLOAT_WIDTH_PX: i32 = 524;
pub const ZBROWSER_PALETTE_FLOAT_TOP_PX: i32 = 34;
pub const ZBROWSER_DEVTOOLS_ANIM_OPEN_MS: u64 = 210;
pub const ZBROWSER_DEVTOOLS_ANIM_CLOSE_MS: u64 = 190;
pub const ZBROWSER_DEVTOOLS_MIN_PANE_PX: i32 = 140;
pub const ZBROWSER_DEVTOOLS_MIN_VIEWPORT_PX: i32 = 160;
pub const ZBROWSER_ANIM_FRAME_MS: u32 = 16;
pub const ZBROWSER_FAVICON_SIZE_PX: i32 = 17;
pub const ZBROWSER_WORKSPACES_FILENAME: &str = "browser_workspaces.json";
pub const ZBROWSER_ZOOM_FILENAME: &str = "browser_zoom.json";
pub const ZBROWSER_CUSTOM_BANGS_FILENAME: &str = "browser_custom_bangs.json";
pub const ZBROWSER_CONTAINERS_DIR_NAME: &str = "containers";
pub const ZBROWSER_ZOOM_STEPS: &[f64] = &[
    0.50, 0.67, 0.75, 0.80, 0.90, 1.00, 1.10, 1.25, 1.50, 1.75, 2.00, 2.50,
];
pub const ZBROWSER_CLOSED_TABS_MAX: usize = 16;
pub const ZBROWSER_SIDEBAR_WIDTH_PX: i32 = 274;
pub const ZBROWSER_SIDEBAR_MAX_BOOKMARKS: usize = 6;
pub const ZBROWSER_VIEWPORT_CORNER_RADIUS_PX: u32 = 12;
pub const ZBROWSER_URL_BAR_WIDTH_CHARS: i32 = 44;
pub const ZBROWSER_URL_BAR_MAX_WIDTH_CHARS: i32 = 64;
pub const ZBROWSER_SCROLLBAR_WIDTH_PX: u32 = 4;
pub const ZBROWSER_SCROLLBAR_THUMB_MIN_PX: u32 = 12;
pub const ZBROWSER_SCROLLBAR_THUMB_MAX_PX: u32 = 38;
pub const ZBROWSER_URL_AUTOCOMPLETE_MAX: usize = 120;
pub const ZBROWSER_VAULT_LOGIN_KEY_PREFIX: &str = "zbrowser_login:";
pub const ZBROWSER_VAULT_POLICY_KEY_PREFIX: &str = "zbrowser_login_guard:";
pub const ZBROWSER_VAULT_TOTP_KEY_PREFIX: &str = "zbrowser_login_totp:";
pub const ZBROWSER_VAULT_ENV_KEY_PREFIX: &str = "zbrowser_env:";
pub const ZBROWSER_HISTORY_MAX_ENTRIES: usize = 500;
pub const ZBROWSER_BOOKMARK_OPS: &[&str] = &["list", "add", "remove", "open"];
pub const ZBROWSER_CREDENTIAL_OPS: &[&str] = &[
    "list",
    "save",
    "delete",
    "autofill",
    "env_list",
    "env_set",
    "env_delete",
    "totp",
    "audit",
    "status",
    "lock",
    "unlock",
    "import",
];
/// Strictly sorted lowercase cookie-name tokens stripped from AI-agent cookie & session-state
/// reads (Google SID/HSID/SSID/__Secure-1PSID, GitHub user_session, OAuth/JWT/CSRF/Remember-Me
/// tokens) so browser sessions remain usable without exposing raw tokens to LLM context.
pub const ZBROWSER_PROTECTED_AUTH_COOKIE_TOKENS: &[&str] = &[
    "__host-",
    "__secure-",
    "_session",
    "access_token",
    "apisid",
    "auth",
    "csrf",
    "hsid",
    "id_token",
    "jwt",
    "logged_in",
    "lsid",
    "nid",
    "oauth",
    "osid",
    "phpsessid",
    "refresh_token",
    "remember",
    "sapisid",
    "sess",
    "session",
    "sid",
    "sidcc",
    "ssid",
    "token",
    "user_session",
    "xsrf",
];
pub const ZBROWSER_HISTORY_OPS: &[&str] = &["list", "search", "clear"];
pub const ZBROWSER_HISTORY_SENSITIVE_QUERY_KEYS: &[&str] = &[
    "token",
    "access_token",
    "id_token",
    "refresh_token",
    "code",
    "api_key",
    "apikey",
    "key",
    "secret",
    "password",
    "passwd",
    "auth",
    "session",
];

/// Declarative reverse image search engine descriptor (zero hardcoding; replaces Search by Image).
#[derive(Debug, Clone, Copy)]
pub struct ReverseImageEngineDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub query_template: &'static str,
}

pub const ZBROWSER_REVERSE_IMAGE_ENGINES: &[ReverseImageEngineDescriptor] = &[
    ReverseImageEngineDescriptor {
        id: "google_lens",
        label: "Google Lens",
        query_template: "https://lens.google.com/uploadbyurl?url={url}",
    },
    ReverseImageEngineDescriptor {
        id: "bing",
        label: "Bing Visual Search",
        query_template: "https://www.bing.com/images/search?view=detailv2&iss=sbi&q=imgurl:{url}",
    },
    ReverseImageEngineDescriptor {
        id: "yandex",
        label: "Yandex Images",
        query_template: "https://yandex.com/images/search?rpt=imageview&url={url}",
    },
    ReverseImageEngineDescriptor {
        id: "tineye",
        label: "TinEye",
        query_template: "https://tineye.com/search?url={url}",
    },
];

pub fn find_reverse_image_engine(id: &str) -> &'static ReverseImageEngineDescriptor {
    let norm = id.trim().to_ascii_lowercase();
    ZBROWSER_REVERSE_IMAGE_ENGINES
        .iter()
        .find(|e| e.id == norm)
        .unwrap_or(&ZBROWSER_REVERSE_IMAGE_ENGINES[0])
}

/// Declarative SEO & Web Studio audit bounds (zero hardcoding).
pub const ZBROWSER_SEO_TITLE_MIN: usize = 30;
pub const ZBROWSER_SEO_TITLE_MAX: usize = 60;
pub const ZBROWSER_SEO_DESC_MIN: usize = 70;
pub const ZBROWSER_SEO_DESC_MAX: usize = 160;
pub const ZBROWSER_WEB_STUDIO_MAX_ASSETS: usize = 120;
pub const ZBROWSER_WEB_STUDIO_MAX_PALETTE_COLORS: usize = 24;
pub const ZBROWSER_WEB_STUDIO_MAX_CSS_VARS: usize = 48;
pub const ZBROWSER_WEB_STUDIO_PICKED_HISTORY_MAX: usize = 16;
pub const ZBROWSER_WEB_STUDIO_MAX_INLINE_SVG_BYTES: usize = 65_536;
pub const ZBROWSER_FULLPAGE_AUTOSCROLL_MAX_HEIGHT_PX: u32 = 24_000;
pub const ZBROWSER_FULLPAGE_AUTOSCROLL_MAX_STEPS: u32 = 40;
pub const ZBROWSER_FULLPAGE_AUTOSCROLL_STEP_DELAY_MS: u32 = 150;
pub const ZBROWSER_ALLOWED_PROXY_SCHEMES: &[&str] = &[
    "http://",
    "https://",
    "socks4://",
    "socks4a://",
    "socks5://",
    "socks5h://",
];

/// Declarative desktop screenshot capture mode descriptor (shared across popover menu & commands).
#[derive(Debug, Clone, Copy)]
pub struct ScreenshotModeDescriptor {
    pub action: &'static str,
    pub label: &'static str,
    pub subtitle: &'static str,
    pub shortcut: &'static str,
}

pub const ZBROWSER_SCREENSHOT_MODES: &[ScreenshotModeDescriptor] = &[
    ScreenshotModeDescriptor {
        action: "screenshot_visible",
        label: "Visible Page",
        subtitle: "Capture current viewport (Save & Copy)",
        shortcut: "Ctrl+Shift+S",
    },
    ScreenshotModeDescriptor {
        action: "screenshot_full",
        label: "Full Page (Auto-Scroll Reveal)",
        subtitle: "Scrolls to reveal animations & lazy images",
        shortcut: "Ctrl+Shift+A",
    },
    ScreenshotModeDescriptor {
        action: "screenshot_full_instant",
        label: "Full Page (Fast Snapshot)",
        subtitle: "Instant full-document PNG without scrolling",
        shortcut: "",
    },
];

/// Declarative Homescreen (`zenko://home`) customization option descriptor.
#[derive(Debug, Clone, Copy)]
pub struct HomeOptionDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
}

/// Declarative homescreen backdrop descriptor (static, custom image, or animated canvas effect).
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct HomeBackdropDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub animated: bool,
    pub hint: &'static str,
}

pub const ZBROWSER_HOME_BACKDROPS: &[HomeBackdropDescriptor] = &[
    // Minimal & Wallpaper
    HomeBackdropDescriptor { id: "flat", label: "Pure Flat", category: "Minimal", animated: false, hint: "Calm solid canvas using your active 60% ground color" },
    HomeBackdropDescriptor { id: "grid", label: "Architect Grid", category: "Minimal", animated: false, hint: "Ultra-subtle hairline coordinate grid derived from theme border" },
    HomeBackdropDescriptor { id: "dots", label: "Dot Matrix", category: "Minimal", animated: false, hint: "Minimal micro-dot canvas texture with zero visual noise" },
    HomeBackdropDescriptor { id: "glow", label: "Soft Accent Glow", category: "Minimal", animated: false, hint: "Quiet horizon glow using your active 10% accent" },
    HomeBackdropDescriptor { id: "custom", label: "Background Image", category: "Wallpaper", animated: false, hint: "Custom image URL or uploaded local wallpaper with dim & blur" },
    // React-Bits: Light & Rays (7)
    HomeBackdropDescriptor { id: "light_rays", label: "Light Rays", category: "Light & Rays", animated: true, hint: "Volumetric overhead light rays sweeping gently across canvas" },
    HomeBackdropDescriptor { id: "side_rays", label: "Side Rays", category: "Light & Rays", animated: true, hint: "Angled atmospheric light shafts radiating from the sides" },
    HomeBackdropDescriptor { id: "lightfall", label: "Lightfall", category: "Light & Rays", animated: true, hint: "Soft cascading vertical light curtains" },
    HomeBackdropDescriptor { id: "light_pillar", label: "Light Pillar", category: "Light & Rays", animated: true, hint: "Centered volumetric accent pillar with atmospheric shimmer" },
    HomeBackdropDescriptor { id: "light_tunnel", label: "Light Tunnel", category: "Light & Rays", animated: true, hint: "Receding geometric rings receding into depth" },
    HomeBackdropDescriptor { id: "prismatic_burst", label: "Prismatic Burst", category: "Light & Rays", animated: true, hint: "Radiant rotational light petals synced to theme tokens" },
    HomeBackdropDescriptor { id: "lightning", label: "Lightning", category: "Light & Rays", animated: true, hint: "Procedural electric filament arcs with calm atmospheric glow" },
    // React-Bits: Particles & Space (5)
    HomeBackdropDescriptor { id: "antigravity", label: "Antigravity", category: "Particles & Space", animated: true, hint: "Weightless particles drifting organically away from cursor" },
    HomeBackdropDescriptor { id: "particle_rays", label: "Particle Rays", category: "Particles & Space", animated: true, hint: "Radial streaks of glowing theme particles" },
    HomeBackdropDescriptor { id: "particles", label: "Particles", category: "Particles & Space", animated: true, hint: "3D-projected floating constellation with gentle parallax" },
    HomeBackdropDescriptor { id: "galaxy", label: "Galaxy", category: "Particles & Space", animated: true, hint: "Slowly rotating spiral starfield nebula" },
    HomeBackdropDescriptor { id: "hyperspeed", label: "Hyperspeed", category: "Particles & Space", animated: true, hint: "Forward-rushing star and light streak perspective field" },
    // React-Bits: Waves & Organic (6)
    HomeBackdropDescriptor { id: "pattern_waves", label: "Pattern Waves", category: "Waves & Organic", animated: true, hint: "Layered harmonic interference wave contours" },
    HomeBackdropDescriptor { id: "line_waves", label: "Line Waves", category: "Waves & Organic", animated: true, hint: "Fluid undulating multi-ribbon wave lines" },
    HomeBackdropDescriptor { id: "ghost_fibers", label: "Ghost Fibers", category: "Waves & Organic", animated: true, hint: "Ethereal translucent drifting silk threads" },
    HomeBackdropDescriptor { id: "topography", label: "Topography", category: "Waves & Organic", animated: true, hint: "Animated elevation contour map lines" },
    HomeBackdropDescriptor { id: "silk", label: "Silk", category: "Waves & Organic", animated: true, hint: "Smooth flowing liquid silk folds" },
    HomeBackdropDescriptor { id: "soft_aurora", label: "Soft Aurora", category: "Waves & Organic", animated: true, hint: "Organic drifting aurora borealis light ribbons" },
    // React-Bits: Grid & Retro (8)
    HomeBackdropDescriptor { id: "grainient", label: "Grainient", category: "Grid & Retro", animated: true, hint: "Animated multi-stop gradient with tactile film grain" },
    HomeBackdropDescriptor { id: "grid_scan", label: "Grid Scan", category: "Grid & Retro", animated: true, hint: "Perspective coordinate grid with sweeping accent scanner" },
    HomeBackdropDescriptor { id: "shape_grid", label: "Shape Grid", category: "Grid & Retro", animated: true, hint: "Interactive geometric grid reacting softly to pointer" },
    HomeBackdropDescriptor { id: "pixel_blast", label: "Pixel Blast", category: "Grid & Retro", animated: true, hint: "Quantized pixel wave bursts responding to clicks & motion" },
    HomeBackdropDescriptor { id: "pixel_snow", label: "Pixel Snow", category: "Grid & Retro", animated: true, hint: "Crisp pixel snowflakes drifting softly across the page" },
    HomeBackdropDescriptor { id: "dither", label: "Dither", category: "Grid & Retro", animated: true, hint: "Ordered 4x4 Bayer retro-dithered harmonic wave field" },
    HomeBackdropDescriptor { id: "gradient_ascii", label: "Gradient ASCII", category: "Grid & Retro", animated: true, hint: "Flowing ASCII luminance gradient in monospace glyphs" },
    HomeBackdropDescriptor { id: "letter_glitch", label: "Letter Glitch", category: "Grid & Retro", animated: true, hint: "Subtle morphing monospace character matrix" },
];

pub const ZBROWSER_HOME_SHORTCUT_STYLES: &[HomeOptionDescriptor] = &[
    HomeOptionDescriptor {
        id: "tiles",
        label: "Tile Cards",
        hint: "Classic 64px elevated icon cards with labels beneath",
    },
    HomeOptionDescriptor {
        id: "compact",
        label: "Compact Pills",
        hint: "Dense horizontal favicon + title pills",
    },
    HomeOptionDescriptor {
        id: "icon_only",
        label: "Icon Only (No Card)",
        hint: "Pure floating site icons with card background and labels removed",
    },
    HomeOptionDescriptor {
        id: "frameless",
        label: "Frameless (No Card)",
        hint: "Card-free floating icons with clean labels beneath",
    },
    HomeOptionDescriptor {
        id: "minimal",
        label: "Minimal Tiles",
        hint: "Elevated icon tiles with labels hidden",
    },
];

pub const ZBROWSER_HOME_SEARCH_VARIANTS: &[HomeOptionDescriptor] = &[
    HomeOptionDescriptor {
        id: "pill",
        label: "Classic Pill",
        hint: "Clean elevated capsule bar on flat surface with crisp hairline",
    },
    HomeOptionDescriptor {
        id: "glass",
        label: "Frosted Glass",
        hint: "Translucent blurred glass capsule tuned for wallpapers & animated shaders",
    },
    HomeOptionDescriptor {
        id: "command",
        label: "Spotlight Box",
        hint: "Structured squircle command bar with / shortcut keycap hint",
    },
    HomeOptionDescriptor {
        id: "minimal",
        label: "Underline Minimal",
        hint: "Borderless editorial input with animated bottom hairline",
    },
    HomeOptionDescriptor {
        id: "accent_ring",
        label: "Accent Frame",
        hint: "Sculpted bar with 10% theme accent border and matching submit trigger",
    },
    HomeOptionDescriptor {
        id: "terminal",
        label: "Mono Prompt",
        hint: "Monospace developer prompt bar with > prefix and crisp geometry",
    },
    HomeOptionDescriptor {
        id: "seek",
        label: "Expandable Circle",
        hint: "Compact floating search lens at rest that springs open into a full pill",
    },
    HomeOptionDescriptor {
        id: "dual",
        label: "Split Pill",
        hint: "Input capsule paired with a detached circular accent launch button",
    },
];

pub const ZBROWSER_HOME_SEARCH_SIZES: &[HomeOptionDescriptor] = &[
    HomeOptionDescriptor {
        id: "sm",
        label: "Compact",
        hint: "460px max width, 40px height",
    },
    HomeOptionDescriptor {
        id: "md",
        label: "Balanced",
        hint: "564px max width, 46px height",
    },
    HomeOptionDescriptor {
        id: "lg",
        label: "Wide",
        hint: "680px max width, 52px height",
    },
];

pub const ZBROWSER_HOME_SEARCH_RADII: &[HomeOptionDescriptor] = &[
    HomeOptionDescriptor {
        id: "sharp",
        label: "Sharp",
        hint: "Crisp 6px architectural corners",
    },
    HomeOptionDescriptor {
        id: "rounded",
        label: "Rounded",
        hint: "Balanced 14px soft squircle corners",
    },
    HomeOptionDescriptor {
        id: "soft",
        label: "Soft",
        hint: "Generous 20px smooth corners",
    },
    HomeOptionDescriptor {
        id: "full",
        label: "Full Pill",
        hint: "Complete stadium capsule radius",
    },
];

/// Declarative `zenko://home` widget catalog entry (zero hardcoding).
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct HomeWidgetDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub description: &'static str,
}

pub const ZBROWSER_HOME_WIDGETS: &[HomeWidgetDescriptor] = &[
    HomeWidgetDescriptor {
        id: "weather",
        label: "Live Weather",
        category: "Environment",
        description: "Animated live sky scene (sun, clouds, rain, snow, stars), city search & 5-day forecast",
    },
    HomeWidgetDescriptor {
        id: "stocks",
        label: "Live Stocks",
        category: "Markets",
        description: "Animated intraday SVG sparklines, live % moves, hover scrub & editable ticker watchlist",
    },
    HomeWidgetDescriptor {
        id: "crypto",
        label: "Crypto Markets",
        category: "Markets",
        description: "Live BTC, ETH, SOL & custom coins with animated area sparklines and 24h pulses",
    },
    HomeWidgetDescriptor {
        id: "air_quality",
        label: "Air Quality & UV",
        category: "Environment",
        description: "Dual animated radial arc gauges for live US AQI, UV Index, PM2.5 & Ozone",
    },
    HomeWidgetDescriptor {
        id: "currency",
        label: "FX Currency Pulse",
        category: "Markets",
        description: "Live exchange rates with animated 7-day trend sparklines & quick conversion",
    },
    HomeWidgetDescriptor {
        id: "solar_orbit",
        label: "Solar & Lunar Orbit",
        category: "Astronomy",
        description: "Animated sun arc from sunrise to sunset paired with a live illuminated moon phase orb",
    },
    HomeWidgetDescriptor {
        id: "analog_clock",
        label: "Chronograph Dial",
        category: "Time",
        description: "60fps sweeping Swiss/Braun analog timepiece with selectable world timezone",
    },
    HomeWidgetDescriptor {
        id: "calendar_rings",
        label: "Calendar & Rings",
        category: "Time",
        description: "Minimal monthly calendar paired with animated Day, Month & Year progress rings",
    },
    HomeWidgetDescriptor {
        id: "focus_time",
        label: "Focus & Screen Time",
        category: "Productivity",
        description: "Local privacy-first daily time tracker, productivity ring, top sites & 1-click Deep Focus session",
    },
];

/// Declarative Browser Shell background mode descriptor.
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct ShellBgOptionDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
}

pub const ZBROWSER_SHELL_BG_MODES: &[ShellBgOptionDescriptor] = &[
    ShellBgOptionDescriptor {
        id: "theme",
        label: "Follow Theme",
        hint: "Matches your active 60/30/10 palette ground cleanly",
    },
    ShellBgOptionDescriptor {
        id: "color",
        label: "Solid Color",
        hint: "Custom solid color across the sidebar, top bar, and window frame",
    },
    ShellBgOptionDescriptor {
        id: "gradient",
        label: "Gradient",
        hint: "Curated dual-mode atmospheric gradients adapting to Dark & Light",
    },
    ShellBgOptionDescriptor {
        id: "image",
        label: "Image",
        hint: "Custom wallpaper URL or local image behind the browser chrome",
    },
    ShellBgOptionDescriptor {
        id: "animated",
        label: "Animated",
        hint: "Low-CPU live animated backgrounds rendered natively inside the shell",
    },
];

/// Declarative dual-mode gradient preset for the browser shell chrome.
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct ShellGradientPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub angle_deg: u16,
    pub start_dark: &'static str,
    pub end_dark: &'static str,
    pub start_light: &'static str,
    pub end_light: &'static str,
}

pub const ZBROWSER_SHELL_BG_GRADIENTS: &[ShellGradientPreset] = &[
    ShellGradientPreset {
        id: "obsidian_glow",
        label: "Obsidian Vermilion",
        angle_deg: 160,
        start_dark: "#1c100d",
        end_dark: "#09090b",
        start_light: "#faede8",
        end_light: "#f6f5f2",
    },
    ShellGradientPreset {
        id: "midnight_ocean",
        label: "Midnight Ocean",
        angle_deg: 155,
        start_dark: "#0c1829",
        end_dark: "#080b12",
        start_light: "#e8f0fa",
        end_light: "#f4f6fa",
    },
    ShellGradientPreset {
        id: "forest_mist",
        label: "Forest Mist",
        angle_deg: 165,
        start_dark: "#0c1c17",
        end_dark: "#080d0b",
        start_light: "#e6f4ee",
        end_light: "#f3f7f5",
    },
    ShellGradientPreset {
        id: "sunset_dusk",
        label: "Sunset Dusk",
        angle_deg: 150,
        start_dark: "#21121c",
        end_dark: "#0d0a12",
        start_light: "#f8eaf0",
        end_light: "#f7f3f0",
    },
    ShellGradientPreset {
        id: "amber_forge",
        label: "Amber Forge",
        angle_deg: 160,
        start_dark: "#1f170c",
        end_dark: "#0b0a09",
        start_light: "#f8f1e4",
        end_light: "#f6f4ef",
    },
    ShellGradientPreset {
        id: "violet_aurora",
        label: "Violet Aurora",
        angle_deg: 155,
        start_dark: "#171126",
        end_dark: "#090910",
        start_light: "#efeafb",
        end_light: "#f5f4f9",
    },
    ShellGradientPreset {
        id: "arctic_slate",
        label: "Arctic Slate",
        angle_deg: 170,
        start_dark: "#111921",
        end_dark: "#090c10",
        start_light: "#eaf1f5",
        end_light: "#f4f6f8",
    },
    ShellGradientPreset {
        id: "rose_velvet",
        label: "Rose Velvet",
        angle_deg: 155,
        start_dark: "#210f16",
        end_dark: "#0b090b",
        start_light: "#fae9ef",
        end_light: "#f8f4f6",
    },
];

pub const ZBROWSER_SHELL_BG_ANIMATED: &[ShellBgOptionDescriptor] = &[
    ShellBgOptionDescriptor {
        id: "aurora_drift",
        label: "Aurora Drift",
        hint: "Soft translucent atmospheric bands gliding across the shell",
    },
    ShellBgOptionDescriptor {
        id: "ember_pulse",
        label: "Ember Pulse",
        hint: "Warm breathing orbital glow harmonized with your active accent",
    },
    ShellBgOptionDescriptor {
        id: "starfield",
        label: "Starfield",
        hint: "Calm twinkling constellation drifting vertically along the chrome",
    },
    ShellBgOptionDescriptor {
        id: "wave_mesh",
        label: "Wave Mesh",
        hint: "Fluid undulating harmonic wave ribbons in theme strokes",
    },
    ShellBgOptionDescriptor {
        id: "prism_sweep",
        label: "Prism Sweep",
        hint: "Slow architectural light beam gliding smoothly across the shell",
    },
    ShellBgOptionDescriptor {
        id: "cyber_grid",
        label: "Architect Scan",
        hint: "Subtle precision grid with a gentle traveling accent scanline",
    },
];

pub const ZBROWSER_SHELL_BG_IMAGE_CACHE_BASENAME: &str = "shell_bg_image";
pub const ZBROWSER_HOME_FEEDS_CACHE_FILENAME: &str = "browser_home_feeds_cache.json";
pub const ZBROWSER_HOME_STOCKS_MAX: usize = 8;
pub const ZBROWSER_HOME_CRYPTO_MAX: usize = 6;
pub const ZBROWSER_HOME_FX_CURRENCIES: &[&str] = &[
    "USD", "EUR", "GBP", "INR", "JPY", "CAD", "AUD", "CHF", "SGD", "KRW",
];

/// Curated default cryptocurrency catalog (CoinGecko ID, ticker symbol, display name).
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct HomeCryptoPreset {
    pub id: &'static str,
    pub symbol: &'static str,
    pub label: &'static str,
}

pub const ZBROWSER_HOME_CRYPTO_PRESETS: &[HomeCryptoPreset] = &[
    HomeCryptoPreset { id: "bitcoin", symbol: "BTC", label: "Bitcoin" },
    HomeCryptoPreset { id: "ethereum", symbol: "ETH", label: "Ethereum" },
    HomeCryptoPreset { id: "solana", symbol: "SOL", label: "Solana" },
    HomeCryptoPreset { id: "ripple", symbol: "XRP", label: "XRP" },
    HomeCryptoPreset { id: "cardano", symbol: "ADA", label: "Cardano" },
    HomeCryptoPreset { id: "dogecoin", symbol: "DOGE", label: "Dogecoin" },
    HomeCryptoPreset { id: "chainlink", symbol: "LINK", label: "Chainlink" },
    HomeCryptoPreset { id: "sui", symbol: "SUI", label: "Sui" },
];

/// Curated IANA timezones selectable inside the `world_clock` widget.
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct HomeWorldClockPreset {
    pub label: &'static str,
    pub tz: &'static str,
}

pub const ZBROWSER_HOME_WORLD_CLOCK_PRESETS: &[HomeWorldClockPreset] = &[
    HomeWorldClockPreset { label: "UTC", tz: "UTC" },
    HomeWorldClockPreset { label: "San Francisco", tz: "America/Los_Angeles" },
    HomeWorldClockPreset { label: "New York", tz: "America/New_York" },
    HomeWorldClockPreset { label: "Toronto", tz: "America/Toronto" },
    HomeWorldClockPreset { label: "Sao Paulo", tz: "America/Sao_Paulo" },
    HomeWorldClockPreset { label: "London", tz: "Europe/London" },
    HomeWorldClockPreset { label: "Paris", tz: "Europe/Paris" },
    HomeWorldClockPreset { label: "Berlin", tz: "Europe/Berlin" },
    HomeWorldClockPreset { label: "Dubai", tz: "Asia/Dubai" },
    HomeWorldClockPreset { label: "Mumbai", tz: "Asia/Kolkata" },
    HomeWorldClockPreset { label: "Singapore", tz: "Asia/Singapore" },
    HomeWorldClockPreset { label: "Seoul", tz: "Asia/Seoul" },
    HomeWorldClockPreset { label: "Tokyo", tz: "Asia/Tokyo" },
    HomeWorldClockPreset { label: "Sydney", tz: "Australia/Sydney" },
];

pub const ZBROWSER_HOME_ALIGNMENTS: &[HomeOptionDescriptor] = &[
    HomeOptionDescriptor {
        id: "center",
        label: "Centered",
        hint: "Vertically balanced in the middle of the viewport",
    },
    HomeOptionDescriptor {
        id: "top",
        label: "Top Aligned",
        hint: "Anchored near the upper third for fast scanning",
    },
];

pub const ZBROWSER_HOME_SHORTCUT_COLUMNS: &[u8] = &[4, 5, 6, 8];
pub const ZBROWSER_HOME_WIDGET_COLUMNS: &[u8] = &[1, 2, 3];
pub const ZBROWSER_HOME_WIDGET_DATA_FILENAME: &str = "browser_home_widgets.json";
pub const ZBROWSER_HOME_WALLPAPER_MAX_LEN: usize = 12_000_000;
pub const ZBROWSER_HOME_GREETING_MAX_LEN: usize = 80;
pub const ZBROWSER_HOME_PLACEHOLDER_MAX_LEN: usize = 64;
pub const ZBROWSER_HOME_NOTES_MAX_LEN: usize = 16_000;
pub const ZBROWSER_HOME_TODOS_MAX: usize = 64;
pub const ZBROWSER_HOME_WORLD_CLOCKS_MAX: usize = 8;

/// AI Studio & Custom Assets constants (custom widgets, animations, fonts, icon packs, wallpapers).
pub const ZBROWSER_CUSTOM_STUDIO_FILENAME: &str = "custom_studio.json";
pub const ZBROWSER_ASSETS_DIR_NAME: &str = "assets";
pub const ZBROWSER_ASSET_URI_PREFIX: &str = "zenko://asset/";
pub const ZBROWSER_CUSTOM_WIDGET_ID_PREFIX: &str = "cw_";
pub const ZBROWSER_CUSTOM_BG_ID_PREFIX: &str = "cbg_";
pub const ZBROWSER_CUSTOM_FONT_ID_PREFIX: &str = "cfont_";
pub const ZBROWSER_CUSTOM_ICON_ID_PREFIX: &str = "cicon_";
pub const ZBROWSER_ASSET_IMAGE_MAX_BYTES: usize = 16 * 1024 * 1024;
pub const ZBROWSER_ASSET_FONT_MAX_BYTES: usize = 8 * 1024 * 1024;
pub const ZBROWSER_CUSTOM_WIDGETS_MAX: usize = 24;
pub const ZBROWSER_CUSTOM_BACKGROUNDS_MAX: usize = 24;
pub const ZBROWSER_CUSTOM_FONTS_MAX: usize = 24;
pub const ZBROWSER_CUSTOM_ICON_PACKS_MAX: usize = 16;
pub const ZBROWSER_CUSTOM_CODE_MAX_BYTES: usize = 128 * 1024;
pub const ZBROWSER_CUSTOMIZE_OPS: &[&str] = &[
    "status",
    "get",
    "apply",
    "set",
    "widget_upsert",
    "widget_update_data",
    "widget_delete",
    "widget_list",
    "background_upsert",
    "background_delete",
    "background_list",
    "font_import",
    "font_delete",
    "font_list",
    "icon_pack_upsert",
    "icon_pack_delete",
    "icon_pack_list",
    "image_import",
    "reset",
];

/// Declarative free search engine descriptor shared across Zenko Browser GUI address bar,
/// WebUI Browser Settings, and CLI diagnostics (zero hardcoding).
#[derive(Debug, Clone, Copy)]
pub struct BrowserSearchEngineDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub query_template: &'static str,
    pub home_url: &'static str,
    pub privacy_note: &'static str,
}

pub const ZBROWSER_SEARCH_ENGINES: &[BrowserSearchEngineDescriptor] = &[
    BrowserSearchEngineDescriptor {
        id: "duckduckgo",
        label: "DuckDuckGo",
        query_template: "https://duckduckgo.com/?q={query}",
        home_url: "https://duckduckgo.com/",
        privacy_note: "Free, private, zero tracking",
    },
    BrowserSearchEngineDescriptor {
        id: "brave",
        label: "Brave Search",
        query_template: "https://search.brave.com/search?q={query}",
        home_url: "https://search.brave.com/",
        privacy_note: "Free independent index, private",
    },
    BrowserSearchEngineDescriptor {
        id: "startpage",
        label: "Startpage",
        query_template: "https://www.startpage.com/sp/search?query={query}",
        home_url: "https://www.startpage.com/",
        privacy_note: "Free private Google-quality results",
    },
    BrowserSearchEngineDescriptor {
        id: "qwant",
        label: "Qwant",
        query_template: "https://www.qwant.com/?q={query}",
        home_url: "https://www.qwant.com/",
        privacy_note: "Free EU privacy search engine",
    },
    BrowserSearchEngineDescriptor {
        id: "ecosia",
        label: "Ecosia",
        query_template: "https://www.ecosia.org/search?q={query}",
        home_url: "https://www.ecosia.org/",
        privacy_note: "Free privacy-friendly search",
    },
    BrowserSearchEngineDescriptor {
        id: "mojeek",
        label: "Mojeek",
        query_template: "https://www.mojeek.com/search?q={query}",
        home_url: "https://www.mojeek.com/",
        privacy_note: "Free independent crawler, zero tracking",
    },
    BrowserSearchEngineDescriptor {
        id: "wikipedia",
        label: "Wikipedia",
        query_template: "https://en.wikipedia.org/w/index.php?search={query}",
        home_url: "https://en.wikipedia.org/",
        privacy_note: "Free open encyclopedia",
    },
    BrowserSearchEngineDescriptor {
        id: "google",
        label: "Google",
        query_template: "https://www.google.com/search?q={query}",
        home_url: "https://www.google.com/",
        privacy_note: "Classic Google web search",
    },
];

pub fn find_browser_search_engine(id: &str) -> &'static BrowserSearchEngineDescriptor {
    let norm = id.trim().to_ascii_lowercase();
    ZBROWSER_SEARCH_ENGINES
        .iter()
        .find(|e| e.id == norm)
        .unwrap_or(&ZBROWSER_SEARCH_ENGINES[0])
}

/// Helium-inspired declarative `!bang` quick-jump descriptor for Zenko Browser's URL bar (zero regex).
#[derive(Debug, Clone, Copy)]
pub struct BrowserBangDescriptor {
    pub tag: &'static str,
    pub label: &'static str,
    pub query_template: &'static str,
    pub home_url: &'static str,
}

/// Strictly sorted Helium-inspired local `!bang` catalog (105+ instant zero-redirect shortcuts;
/// `O(log N)` binary search via `find_browser_bang`, zero regex).
pub const ZBROWSER_SEARCH_BANGS: &[BrowserBangDescriptor] = &[
    BrowserBangDescriptor { tag: "a", label: "Amazon", query_template: "https://www.amazon.com/s?k={query}", home_url: "https://www.amazon.com/" },
    BrowserBangDescriptor { tag: "ai", label: "Perplexity", query_template: "https://www.perplexity.ai/search?q={query}", home_url: "https://www.perplexity.ai/" },
    BrowserBangDescriptor { tag: "alp", label: "Alpine Packages", query_template: "https://pkgs.alpinelinux.org/packages?name={query}", home_url: "https://pkgs.alpinelinux.org/" },
    BrowserBangDescriptor { tag: "alt", label: "AlternativeTo", query_template: "https://alternativeto.net/browse/search/?q={query}", home_url: "https://alternativeto.net/" },
    BrowserBangDescriptor { tag: "ani", label: "AniList", query_template: "https://anilist.co/search/anime?search={query}", home_url: "https://anilist.co/" },
    BrowserBangDescriptor { tag: "arch", label: "Arch Wiki", query_template: "https://wiki.archlinux.org/index.php?search={query}", home_url: "https://wiki.archlinux.org/" },
    BrowserBangDescriptor { tag: "archive", label: "Wayback Machine", query_template: "https://web.archive.org/web/*/{query}", home_url: "https://web.archive.org/" },
    BrowserBangDescriptor { tag: "arxiv", label: "arXiv", query_template: "https://arxiv.org/search/?query={query}&searchtype=all", home_url: "https://arxiv.org/" },
    BrowserBangDescriptor { tag: "aur", label: "Arch AUR", query_template: "https://aur.archlinux.org/packages?K={query}", home_url: "https://aur.archlinux.org/" },
    BrowserBangDescriptor { tag: "b", label: "Bing", query_template: "https://www.bing.com/search?q={query}", home_url: "https://www.bing.com/" },
    BrowserBangDescriptor { tag: "bd", label: "Bundlephobia", query_template: "https://bundlephobia.com/package/{query}", home_url: "https://bundlephobia.com/" },
    BrowserBangDescriptor { tag: "br", label: "Brave Search", query_template: "https://search.brave.com/search?q={query}", home_url: "https://search.brave.com/" },
    BrowserBangDescriptor { tag: "bsky", label: "Bluesky", query_template: "https://bsky.app/search?q={query}", home_url: "https://bsky.app/" },
    BrowserBangDescriptor { tag: "caniuse", label: "Can I Use", query_template: "https://caniuse.com/?search={query}", home_url: "https://caniuse.com/" },
    BrowserBangDescriptor { tag: "cb", label: "Codeberg", query_template: "https://codeberg.org/explore/repos?q={query}", home_url: "https://codeberg.org/" },
    BrowserBangDescriptor { tag: "cf", label: "Cloudflare Docs", query_template: "https://developers.cloudflare.com/search/?query={query}", home_url: "https://developers.cloudflare.com/" },
    BrowserBangDescriptor { tag: "claude", label: "Claude", query_template: "https://claude.ai/new?q={query}", home_url: "https://claude.ai/" },
    BrowserBangDescriptor { tag: "cpp", label: "cppreference", query_template: "https://en.cppreference.com/mwiki/index.php?search={query}", home_url: "https://en.cppreference.com/" },
    BrowserBangDescriptor { tag: "crates", label: "crates.io", query_template: "https://crates.io/search?q={query}", home_url: "https://crates.io/" },
    BrowserBangDescriptor { tag: "css", label: "CSS-Tricks", query_template: "https://css-tricks.com/?s={query}", home_url: "https://css-tricks.com/" },
    BrowserBangDescriptor { tag: "cve", label: "CVE Search", query_template: "https://cve.mitre.org/cgi-bin/cvekey.cgi?keyword={query}", home_url: "https://cve.mitre.org/" },
    BrowserBangDescriptor { tag: "d", label: "Dictionary", query_template: "https://www.merriam-webster.com/dictionary/{query}", home_url: "https://www.merriam-webster.com/" },
    BrowserBangDescriptor { tag: "ddg", label: "DuckDuckGo", query_template: "https://duckduckgo.com/?q={query}", home_url: "https://duckduckgo.com/" },
    BrowserBangDescriptor { tag: "deb", label: "Debian Packages", query_template: "https://packages.debian.org/search?keywords={query}", home_url: "https://packages.debian.org/" },
    BrowserBangDescriptor { tag: "deepl", label: "DeepL Translate", query_template: "https://www.deepl.com/translator#auto/en/{query}", home_url: "https://www.deepl.com/translator" },
    BrowserBangDescriptor { tag: "dev", label: "DevDocs", query_template: "https://devdocs.io/#q={query}", home_url: "https://devdocs.io/" },
    BrowserBangDescriptor { tag: "dh", label: "Docker Hub", query_template: "https://hub.docker.com/search?q={query}", home_url: "https://hub.docker.com/" },
    BrowserBangDescriptor { tag: "docs", label: "Docs.rs", query_template: "https://docs.rs/releases/search?query={query}", home_url: "https://docs.rs/" },
    BrowserBangDescriptor { tag: "doi", label: "DOI Resolver", query_template: "https://doi.org/{query}", home_url: "https://doi.org/" },
    BrowserBangDescriptor { tag: "dr", label: "Dribbble", query_template: "https://dribbble.com/search/{query}", home_url: "https://dribbble.com/" },
    BrowserBangDescriptor { tag: "eb", label: "eBay", query_template: "https://www.ebay.com/sch/i.html?_nkw={query}", home_url: "https://www.ebay.com/" },
    BrowserBangDescriptor { tag: "ec", label: "Ecosia", query_template: "https://www.ecosia.org/search?q={query}", home_url: "https://www.ecosia.org/" },
    BrowserBangDescriptor { tag: "emoji", label: "Emojipedia", query_template: "https://emojipedia.org/search?q={query}", home_url: "https://emojipedia.org/" },
    BrowserBangDescriptor { tag: "ex", label: "Exa Search", query_template: "https://exa.ai/search?q={query}", home_url: "https://exa.ai/" },
    BrowserBangDescriptor { tag: "f", label: "Flathub", query_template: "https://flathub.org/apps/search?q={query}", home_url: "https://flathub.org/" },
    BrowserBangDescriptor { tag: "fig", label: "Figma Community", query_template: "https://www.figma.com/community/search?resource_type=mixed&query={query}", home_url: "https://www.figma.com/community" },
    BrowserBangDescriptor { tag: "font", label: "Google Fonts", query_template: "https://fonts.google.com/?query={query}", home_url: "https://fonts.google.com/" },
    BrowserBangDescriptor { tag: "g", label: "Google", query_template: "https://www.google.com/search?q={query}", home_url: "https://www.google.com/" },
    BrowserBangDescriptor { tag: "gem", label: "RubyGems", query_template: "https://rubygems.org/search?query={query}", home_url: "https://rubygems.org/" },
    BrowserBangDescriptor { tag: "gh", label: "GitHub", query_template: "https://github.com/search?q={query}", home_url: "https://github.com/" },
    BrowserBangDescriptor { tag: "ghc", label: "GitHub Code", query_template: "https://github.com/search?type=code&q={query}", home_url: "https://github.com/search" },
    BrowserBangDescriptor { tag: "ghi", label: "GitHub Issues", query_template: "https://github.com/search?type=issues&q={query}", home_url: "https://github.com/issues" },
    BrowserBangDescriptor { tag: "gi", label: "Google Images", query_template: "https://www.google.com/search?tbm=isch&q={query}", home_url: "https://images.google.com/" },
    BrowserBangDescriptor { tag: "gist", label: "GitHub Gist", query_template: "https://gist.github.com/search?q={query}", home_url: "https://gist.github.com/" },
    BrowserBangDescriptor { tag: "gl", label: "GitLab", query_template: "https://gitlab.com/search?search={query}", home_url: "https://gitlab.com/" },
    BrowserBangDescriptor { tag: "gm", label: "Google Maps", query_template: "https://www.google.com/maps/search/{query}", home_url: "https://maps.google.com/" },
    BrowserBangDescriptor { tag: "gn", label: "Google News", query_template: "https://news.google.com/search?q={query}", home_url: "https://news.google.com/" },
    BrowserBangDescriptor { tag: "go", label: "Go Packages", query_template: "https://pkg.go.dev/search?q={query}", home_url: "https://pkg.go.dev/" },
    BrowserBangDescriptor { tag: "gr", label: "Goodreads", query_template: "https://www.goodreads.com/search?q={query}", home_url: "https://www.goodreads.com/" },
    BrowserBangDescriptor { tag: "gs", label: "Google Scholar", query_template: "https://scholar.google.com/scholar?q={query}", home_url: "https://scholar.google.com/" },
    BrowserBangDescriptor { tag: "gt", label: "Google Translate", query_template: "https://translate.google.com/?sl=auto&tl=en&text={query}", home_url: "https://translate.google.com/" },
    BrowserBangDescriptor { tag: "gtk", label: "GTK Docs", query_template: "https://docs.gtk.org/gtk3/?q={query}", home_url: "https://docs.gtk.org/" },
    BrowserBangDescriptor { tag: "hf", label: "Hugging Face", query_template: "https://huggingface.co/search/full-text?q={query}", home_url: "https://huggingface.co/" },
    BrowserBangDescriptor { tag: "hn", label: "Hacker News", query_template: "https://hn.algolia.com/?q={query}", home_url: "https://news.ycombinator.com/" },
    BrowserBangDescriptor { tag: "imdb", label: "IMDb", query_template: "https://www.imdb.com/find/?q={query}", home_url: "https://www.imdb.com/" },
    BrowserBangDescriptor { tag: "k", label: "Kagi", query_template: "https://kagi.com/search?q={query}", home_url: "https://kagi.com/" },
    BrowserBangDescriptor { tag: "kb", label: "Kaggle", query_template: "https://www.kaggle.com/search?q={query}", home_url: "https://www.kaggle.com/" },
    BrowserBangDescriptor { tag: "lb", label: "Letterboxd", query_template: "https://letterboxd.com/search/{query}/", home_url: "https://letterboxd.com/" },
    BrowserBangDescriptor { tag: "li", label: "LinkedIn", query_template: "https://www.linkedin.com/search/results/all/?keywords={query}", home_url: "https://www.linkedin.com/" },
    BrowserBangDescriptor { tag: "lib", label: "Lib.rs", query_template: "https://lib.rs/search?q={query}", home_url: "https://lib.rs/" },
    BrowserBangDescriptor { tag: "lob", label: "Lobsters", query_template: "https://lobste.rs/search?q={query}&what=stories", home_url: "https://lobste.rs/" },
    BrowserBangDescriptor { tag: "man", label: "Linux Man Pages", query_template: "https://man7.org/linux/man-pages/dir_all_alphabetic.html", home_url: "https://man7.org/linux/man-pages/" },
    BrowserBangDescriptor { tag: "maps", label: "OpenStreetMap", query_template: "https://www.openstreetmap.org/search?query={query}", home_url: "https://www.openstreetmap.org/" },
    BrowserBangDescriptor { tag: "maven", label: "Maven Central", query_template: "https://central.sonatype.com/search?q={query}", home_url: "https://central.sonatype.com/" },
    BrowserBangDescriptor { tag: "mdn", label: "MDN Web Docs", query_template: "https://developer.mozilla.org/en-US/search?q={query}", home_url: "https://developer.mozilla.org/" },
    BrowserBangDescriptor { tag: "mj", label: "Mojeek", query_template: "https://www.mojeek.com/search?q={query}", home_url: "https://www.mojeek.com/" },
    BrowserBangDescriptor { tag: "ms", label: "Microsoft Learn", query_template: "https://learn.microsoft.com/en-us/search/?terms={query}", home_url: "https://learn.microsoft.com/" },
    BrowserBangDescriptor { tag: "music", label: "YouTube Music", query_template: "https://music.youtube.com/search?q={query}", home_url: "https://music.youtube.com/" },
    BrowserBangDescriptor { tag: "nix", label: "NixOS Packages", query_template: "https://search.nixos.org/packages?query={query}", home_url: "https://search.nixos.org/packages" },
    BrowserBangDescriptor { tag: "nixo", label: "NixOS Options", query_template: "https://search.nixos.org/options?query={query}", home_url: "https://search.nixos.org/options" },
    BrowserBangDescriptor { tag: "npm", label: "npm", query_template: "https://www.npmjs.com/search?q={query}", home_url: "https://www.npmjs.com/" },
    BrowserBangDescriptor { tag: "nuget", label: "NuGet", query_template: "https://www.nuget.org/packages?q={query}", home_url: "https://www.nuget.org/" },
    BrowserBangDescriptor { tag: "osm", label: "OpenStreetMap", query_template: "https://www.openstreetmap.org/search?query={query}", home_url: "https://www.openstreetmap.org/" },
    BrowserBangDescriptor { tag: "p", label: "Pinterest", query_template: "https://www.pinterest.com/search/pins/?q={query}", home_url: "https://www.pinterest.com/" },
    BrowserBangDescriptor { tag: "ph", label: "Product Hunt", query_template: "https://www.producthunt.com/search?q={query}", home_url: "https://www.producthunt.com/" },
    BrowserBangDescriptor { tag: "php", label: "PHP Manual", query_template: "https://www.php.net/manual-lookup.php?pattern={query}", home_url: "https://www.php.net/" },
    BrowserBangDescriptor { tag: "pkg", label: "Repology", query_template: "https://repology.org/projects/?search={query}", home_url: "https://repology.org/" },
    BrowserBangDescriptor { tag: "py", label: "Python Docs", query_template: "https://docs.python.org/3/search.html?q={query}", home_url: "https://docs.python.org/3/" },
    BrowserBangDescriptor { tag: "pypi", label: "PyPI", query_template: "https://pypi.org/search/?q={query}", home_url: "https://pypi.org/" },
    BrowserBangDescriptor { tag: "qw", label: "Qwant", query_template: "https://www.qwant.com/?q={query}", home_url: "https://www.qwant.com/" },
    BrowserBangDescriptor { tag: "r", label: "Reddit", query_template: "https://www.reddit.com/search/?q={query}", home_url: "https://www.reddit.com/" },
    BrowserBangDescriptor { tag: "rd", label: "Reddit", query_template: "https://www.reddit.com/search/?q={query}", home_url: "https://www.reddit.com/" },
    BrowserBangDescriptor { tag: "react", label: "React Docs", query_template: "https://react.dev/?q={query}", home_url: "https://react.dev/" },
    BrowserBangDescriptor { tag: "rfc", label: "IETF RFC", query_template: "https://datatracker.ietf.org/doc/search?name={query}&rfcs=on", home_url: "https://datatracker.ietf.org/" },
    BrowserBangDescriptor { tag: "rs", label: "Rust Std Docs", query_template: "https://doc.rust-lang.org/std/?search={query}", home_url: "https://doc.rust-lang.org/std/" },
    BrowserBangDescriptor { tag: "sc", label: "SoundCloud", query_template: "https://soundcloud.com/search?q={query}", home_url: "https://soundcloud.com/" },
    BrowserBangDescriptor { tag: "sf", label: "Spotify", query_template: "https://open.spotify.com/search/{query}", home_url: "https://open.spotify.com/" },
    BrowserBangDescriptor { tag: "so", label: "Stack Overflow", query_template: "https://stackoverflow.com/search?q={query}", home_url: "https://stackoverflow.com/" },
    BrowserBangDescriptor { tag: "sp", label: "Startpage", query_template: "https://www.startpage.com/sp/search?query={query}", home_url: "https://www.startpage.com/" },
    BrowserBangDescriptor { tag: "steam", label: "Steam Store", query_template: "https://store.steampowered.com/search/?term={query}", home_url: "https://store.steampowered.com/" },
    BrowserBangDescriptor { tag: "syn", label: "Thesaurus", query_template: "https://www.merriam-webster.com/thesaurus/{query}", home_url: "https://www.merriam-webster.com/thesaurus" },
    BrowserBangDescriptor { tag: "ts", label: "TypeScript Docs", query_template: "https://www.typescriptlang.org/search?q={query}", home_url: "https://www.typescriptlang.org/" },
    BrowserBangDescriptor { tag: "tw", label: "Tailwind CSS Docs", query_template: "https://tailwindcss.com/docs/installation?q={query}", home_url: "https://tailwindcss.com/docs" },
    BrowserBangDescriptor { tag: "twitch", label: "Twitch", query_template: "https://www.twitch.tv/search?term={query}", home_url: "https://www.twitch.tv/" },
    BrowserBangDescriptor { tag: "ud", label: "Urban Dictionary", query_template: "https://www.urbandictionary.com/define.php?term={query}", home_url: "https://www.urbandictionary.com/" },
    BrowserBangDescriptor { tag: "un", label: "Unsplash", query_template: "https://unsplash.com/s/photos/{query}", home_url: "https://unsplash.com/" },
    BrowserBangDescriptor { tag: "w", label: "Wikipedia", query_template: "https://en.wikipedia.org/w/index.php?search={query}", home_url: "https://en.wikipedia.org/" },
    BrowserBangDescriptor { tag: "wa", label: "WolframAlpha", query_template: "https://www.wolframalpha.com/input?i={query}", home_url: "https://www.wolframalpha.com/" },
    BrowserBangDescriptor { tag: "wb", label: "Wayback Machine", query_template: "https://web.archive.org/web/*/{query}", home_url: "https://web.archive.org/" },
    BrowserBangDescriptor { tag: "wk", label: "Wiktionary", query_template: "https://en.wiktionary.org/wiki/Special:Search?search={query}", home_url: "https://en.wiktionary.org/" },
    BrowserBangDescriptor { tag: "wt", label: "Weather (wttr.in)", query_template: "https://wttr.in/{query}", home_url: "https://wttr.in/" },
    BrowserBangDescriptor { tag: "x", label: "X / Twitter", query_template: "https://x.com/search?q={query}", home_url: "https://x.com/" },
    BrowserBangDescriptor { tag: "yt", label: "YouTube", query_template: "https://www.youtube.com/results?search_query={query}", home_url: "https://www.youtube.com/" },
    BrowserBangDescriptor { tag: "zig", label: "Zig Std Docs", query_template: "https://ziglang.org/documentation/master/std/#{query}", home_url: "https://ziglang.org/documentation/master/" },
];

pub fn find_browser_bang(raw_tag: &str) -> Option<&'static BrowserBangDescriptor> {
    let norm = raw_tag.trim().trim_start_matches('!').to_ascii_lowercase();
    ZBROWSER_SEARCH_BANGS
        .binary_search_by(|b| b.tag.cmp(norm.as_str()))
        .ok()
        .map(|idx| &ZBROWSER_SEARCH_BANGS[idx])
}
pub const ZBROWSER_WATCHDOG_NO_CHANGE_THRESHOLD: u8 = 2;
pub const ZBROWSER_WATCHDOG_REPEAT_THRESHOLD: u8 = 3;
pub const ZBROWSER_WEBMCP_MAX_TOOLS: usize = 32;
pub const ZBROWSER_WATCHDOG_TRACKED_METHODS: &[&str] = &[
    "click",
    "clickAt",
    "type",
    "fillForm",
    "select",
    "scroll",
    "press_key",
    "pageAgentAct",
];
pub const ZBROWSER_SCROLL_DIRECTIONS: &[&str] = &["down", "up", "top", "bottom", "left", "right"];
pub const ZBROWSER_PAGE_AGENT_OPS: &[&str] = &[
    "observe",
    "act",
    "highlight",
    "tools",
    "call_tool",
    "status",
    "pause",
    "resume",
];
pub const ZBROWSER_FLOW_OPS: &[&str] = &["discover", "save", "list", "replay"];
pub const ZBROWSER_RESOURCE_POLICIES: &[&str] = &["agent_default", "text_only", "full_render"];
pub const ZBROWSER_AUDIT_MODES: &[&str] = &["layout", "taste", "taste_responsive"];
/// Declarative responsive visual finish-gate viewports (`(label, width, height)`).
pub const ZBROWSER_TASTE_VIEWPORTS: &[(&str, u32, u32)] = &[
    ("desktop", 1440, 900),
    ("laptop", 1024, 768),
    ("tablet", 768, 1024),
    ("mobile", 390, 844),
];
/// Declarative telemetry/analytics URL path markers dropped by native API Flow discovery.
pub const ZBROWSER_FLOW_TELEMETRY_MARKERS: &[&str] = &[
    "/collect",
    "/track",
    "/beacon",
    "/analytics",
    "/pixel",
    "/telemetry",
    "/metrics",
    "/log",
    "/rum",
    "/sentry",
    "google-analytics.com",
    "googletagmanager.com",
    "doubleclick.net",
    "clarity.ms",
    "segment.io",
    "hotjar.com",
];
/// Declarative static asset extensions excluded from first-party API Flow discovery.
pub const ZBROWSER_FLOW_STATIC_EXTENSIONS: &[&str] = &[
    ".js", ".mjs", ".css", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".ico", ".bmp",
    ".avif", ".woff", ".woff2", ".ttf", ".eot", ".otf", ".map", ".mp4", ".webm", ".mp3", ".wav",
];
/// Declarative credential header names NEVER persisted to saved API flow files.
pub const ZBROWSER_FLOW_CREDENTIAL_HEADERS: &[&str] = &[
    "authorization",
    "proxy-authorization",
    "x-api-key",
    "api-key",
];
/// Declarative per-connection/tracing header names omitted from saved API flow templates.
pub const ZBROWSER_FLOW_DROPPED_HEADERS: &[&str] = &[
    "cookie",
    "host",
    "content-length",
    "connection",
    "accept-encoding",
    "x-client-ip",
    "x-forwarded-for",
    "x-real-ip",
    "forwarded",
    "traceparent",
    "tracestate",
    "x-request-id",
    "request-id",
    "x-amzn-trace-id",
    "sentry-trace",
    "baggage",
    "cf-connecting-ip",
    "true-client-ip",
];
/// Declarative asset URL patterns blocked under `resource_policy="agent_default"`.
pub const ZBROWSER_RESOURCE_POLICY_AGENT_DEFAULT_PATTERNS: &[&str] = &[
    "*.png", "*.jpg", "*.jpeg", "*.gif", "*.webp", "*.avif", "*.woff", "*.woff2", "*.ttf", "*.otf",
];
/// Declarative asset URL patterns blocked under `resource_policy="text_only"`.
pub const ZBROWSER_RESOURCE_POLICY_TEXT_ONLY_PATTERNS: &[&str] = &[
    "*.png", "*.jpg", "*.jpeg", "*.gif", "*.webp", "*.avif", "*.svg", "*.woff", "*.woff2",
    "*.ttf", "*.otf", "*.mp4", "*.webm", "*.mov", "*.mp3", "*.wav", "*.ogg",
];
pub const ZBROWSER_DEFAULT_CHROME_STYLE: &str = "minimal";
pub const ZBROWSER_DEFAULT_WINDOW_CONTROLS: &str = "minimal_glyphs";
pub const ZBROWSER_DEFAULT_FONT_PRESET: &str = "apple_sf";
pub const ZBROWSER_DEFAULT_ICON_PACK: &str = "lucide_animated";
pub const ZBROWSER_DEFAULT_BEAM_STYLE: &str = "md";
pub const ZBROWSER_DEFAULT_BEAM_COLOR: &str = "theme_accent";
pub const ZBROWSER_DEFAULT_BEAM_STRENGTH: f32 = 0.75;
pub const ZBROWSER_DEFAULT_CURSOR_STYLE: &str = "bibata_modern_classic";
pub const ZBROWSER_DEFAULT_CURSOR_SIZE_PX: u16 = 26;
pub const ZBROWSER_MIN_CURSOR_SIZE_PX: u16 = 18;
pub const ZBROWSER_MAX_CURSOR_SIZE_PX: u16 = 48;
pub const ZBROWSER_DEFAULT_MENU_POSITION: &str = "bottom-center";
pub const ZBROWSER_VISION_MAX_IMAGE_BYTES: usize = 1_500_000;
pub const ZBROWSER_VISION_MAX_ATTACHMENTS_PER_TURN: usize = 2;

pub const ZBROWSER_SPA_SHELL_MARKERS: &[&str] = &[
    "id=\"root\"",
    "id=\"app\"",
    "id=\"__next\"",
    "id=\"__nuxt\"",
    "you need to enable javascript",
    "please enable javascript",
    "javascript is required",
    "requires javascript",
];
pub const ZBROWSER_SENSITIVE_ACTION_KEYWORDS: &[&str] = &[
    "pay now",
    "place order",
    "complete purchase",
    "confirm payment",
    "wire transfer",
    "delete account",
    "permanently delete",
];
pub const ZBROWSER_FIREFOX_BINARIES: &[&str] = &[
    "firefox",
    "firefox-esr",
    "librewolf",
    "zen-browser",
    "waterfox",
];
pub const ZBROWSER_FIREFOX_LINUX_EXTRA_PATHS: &[&str] = &[
    "/snap/bin/firefox",
    "/snap/firefox/current/usr/lib/firefox/firefox",
    "/usr/lib/firefox/firefox",
    "/usr/lib/firefox-esr/firefox-esr",
    "/opt/firefox/firefox",
    "/var/lib/flatpak/exports/bin/org.mozilla.firefox",
    "/var/lib/flatpak/exports/bin/io.gitlab.librewolf-community",
    "/var/lib/flatpak/exports/bin/app.zen_browser.zen",
];
pub const ZBROWSER_FIREFOX_MACOS_PATHS: &[&str] = &[
    "/Applications/Firefox.app/Contents/MacOS/firefox",
    "/Applications/LibreWolf.app/Contents/MacOS/librewolf",
    "/Applications/Zen Browser.app/Contents/MacOS/zen",
];
pub const ZBROWSER_HELIUM_BINARIES: &[&str] = &["helium", "helium-browser"];
pub const ZBROWSER_HELIUM_MACOS_PATHS: &[&str] = &[
    "/Applications/Helium.app/Contents/MacOS/Helium",
];
pub const ZBROWSER_SAFARI_MACOS_PATHS: &[&str] = &[
    "/Applications/Safari.app/Contents/MacOS/Safari",
];
pub const ZBROWSER_BRAVE_BINARIES: &[&str] = &["brave-browser", "brave"];
pub const ZBROWSER_BRAVE_MACOS_PATHS: &[&str] = &[
    "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
];
pub const ZBROWSER_VIVALDI_BINARIES: &[&str] = &["vivaldi", "vivaldi-stable"];
pub const ZBROWSER_VIVALDI_MACOS_PATHS: &[&str] = &[
    "/Applications/Vivaldi.app/Contents/MacOS/Vivaldi",
];
pub const ZBROWSER_EDGE_BINARIES: &[&str] = &["microsoft-edge", "microsoft-edge-stable"];
pub const ZBROWSER_EDGE_MACOS_PATHS: &[&str] = &[
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
];
pub const ZBROWSER_CHROMIUM_BINARIES: &[&str] = &[
    "google-chrome-stable",
    "google-chrome",
    "chromium",
    "chromium-browser",
    "helium",
    "helium-browser",
    "brave-browser",
    "brave",
    "microsoft-edge-stable",
    "microsoft-edge",
    "vivaldi-stable",
    "vivaldi",
];
pub const ZBROWSER_CHROMIUM_LINUX_EXTRA_PATHS: &[&str] = &[
    "/opt/google/chrome/chrome",
    "/usr/bin/google-chrome-stable",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
    "/snap/bin/chromium",
    "/var/lib/flatpak/exports/bin/com.google.Chrome",
    "/var/lib/flatpak/exports/bin/org.chromium.Chromium",
    "/var/lib/flatpak/exports/bin/com.brave.Browser",
];
pub const ZBROWSER_CHROMIUM_MACOS_PATHS: &[&str] = &[
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/Applications/Helium.app/Contents/MacOS/Helium",
    "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
];
pub const ZBROWSER_LOW_RAM_FLAGS: &[&str] = &[
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-extensions",
    "--disable-sync",
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-default-apps",
    "--disable-domain-reliability",
    "--disable-features=Translate,MediaRouter,OptimizationHints,AutofillServerCommunication",
    "--enable-features=HighEfficiencyModeAvailable,ThrottleDisplayNoneAndVisibilityHiddenCrossOriginIframes",
    "--metrics-recording-only",
    "--password-store=basic",
    "--use-mock-keychain",
];
/// Tight V8 heap & renderer bounds applied strictly in Headless CDP mode.
pub const ZBROWSER_CHROMIUM_HEADLESS_HEAP_FLAGS: &[&str] = &[
    "--renderer-process-limit=2",
    "--js-flags=--max-old-space-size=192",
];
/// Smooth interactive V8 heap & renderer bounds for visible GUI Chrome/Chromium sessions
/// (eliminates 192 MB stop-the-world GC lag on heavy modern SPAs & video studios).
pub const ZBROWSER_CHROMIUM_GUI_HEAP_FLAGS: &[&str] = &[
    "--renderer-process-limit=4",
    "--js-flags=--max-old-space-size=768",
    "--disable-background-timer-throttling",
];
/// Helium-inspired Linux GUI compositor flags for Chromium-family CDP backends (offloads raster
/// to GPU with zero-copy buffers and auto-detects Wayland/X11 Ozone platform).
pub const ZBROWSER_CHROMIUM_GUI_GPU_FLAGS: &[&str] = &[
    "--enable-gpu-rasterization",
    "--enable-zero-copy",
    "--ozone-platform-hint=auto",
];
/// Declarative Firefox `user.js` low-RAM + WebRender optimization table for Headless `BidiBackend`.
pub const ZBROWSER_FIREFOX_LOW_RAM_PREFS: &[(&str, &str)] = &[
    ("browser.shell.checkDefaultBrowser", "false"),
    ("datareporting.policy.dataSubmissionEnabled", "false"),
    ("toolkit.telemetry.enabled", "false"),
    ("toolkit.telemetry.unified", "false"),
    ("dom.ipc.processCount", "2"),
    ("browser.sessionhistory.max_total_viewers", "0"),
    ("browser.cache.disk.enable", "false"),
    ("browser.cache.memory.enable", "true"),
    ("browser.cache.memory.capacity", "65536"),
    ("browser.tabs.unloadOnLowMemory", "true"),
    ("gfx.webrender.all", "true"),
    ("network.prefetch-next", "false"),
    ("network.dns.disablePrefetch", "true"),
    ("network.predictor.enabled", "false"),
    (
        "browser.newtabpage.activity-stream.feeds.section.topstories",
        "false",
    ),
    ("browser.newtabpage.activity-stream.feeds.telemetry", "false"),
];
/// Smooth interactive Firefox GUI `user.js` preferences (keeps WebRender GPU, 4 content
/// processes, and 128 MiB memory cache so modern SPAs never stutter in GUI mode).
pub const ZBROWSER_FIREFOX_GUI_PREFS: &[(&str, &str)] = &[
    ("browser.shell.checkDefaultBrowser", "false"),
    ("datareporting.policy.dataSubmissionEnabled", "false"),
    ("toolkit.telemetry.enabled", "false"),
    ("toolkit.telemetry.unified", "false"),
    ("dom.ipc.processCount", "4"),
    ("browser.sessionhistory.max_total_viewers", "1"),
    ("browser.cache.disk.enable", "true"),
    ("browser.cache.memory.enable", "true"),
    ("browser.cache.memory.capacity", "131072"),
    ("browser.tabs.unloadOnLowMemory", "true"),
    ("gfx.webrender.all", "true"),
    ("network.prefetch-next", "false"),
    ("network.dns.disablePrefetch", "true"),
    ("network.predictor.enabled", "false"),
    (
        "browser.newtabpage.activity-stream.feeds.section.topstories",
        "false",
    ),
    ("browser.newtabpage.activity-stream.feeds.telemetry", "false"),
];
/// Declarative Tier-1 browser directive (zero hardcoding in prompt builders; KV-cache frozen).
pub const ZBROWSER_ENVIRONMENT_POLICY: &str = "browser_policy: Prefer `zsearch` / `zcrawl` / `web_fetch` for static pages. When a site requires JavaScript rendering, live interactive UI control, form filling, hover menus, drag-and-drop, cross-origin iframe/canvas coordinate clicks, JS alert/confirm dialogs, file uploads/downloads, PDF export, cookie inspection, DOM/CSS occlusion inspection, or visual screenshots, use `zbrowser` (starts lazily on Zenko's native browser by default and auto-hibernates to 0 MB when idle). ALWAYS omit `backend` (use default `auto`) unless the user explicitly asks for Firefox or Chrome or the default backend fails — Zenko Browser supports full GPU compositing & media in `mode=\"gui\"`. For multi-step sequences (e.g. navigate -> fill -> click -> observe), prefer `batch(steps=[...])` to collapse 5-10 turns into 1 call, and `batch(recipe_op=\"save\"|\"replay\")` for deterministic 0-token replay. Use `page_agent(page_agent_op=\"observe\")` or `tree(axtree=true, wait_stable=true)` for ultra-compact Shadow DOM + iframe refs and W3C WebMCP tool discovery (`page_agent_op=\"tools\"|\"call_tool\"`), read the inline Change Observation (`Changes:` / `[NO_CHANGE_DETECTED]`) and Watchdog hints returned on every action before retrying, `diff` (`baseline`/`compare`) to verify exact UI mutations, `inspect` for bounding boxes/occlusion, `isolated=true` for clean Spaces, `state` (`save`/`load`/`list`) for portable session snapshots, `bookmarks` (`list`/`add`/`open`/`remove`), `history` (`list`/`search`), vault-encrypted `credentials` (`list`/`autofill` — never exposes raw passwords), `route` (`block`/`mock`/`list`/`clear`) for mocking/blocking, `dialog` for JS alerts/confirms, and `downloads` for files in `hub:artifacts/downloads/`. Never attempt to bypass CAPTCHAs or anti-bot walls — switch to visible GUI (`action=\"show\"` or `mode=\"gui\"`) and call `ask_user` so the human can sign in or complete verification directly.";

/// Returns `true` when `zbrowser` args invoke a page-mutating / interactive action
/// (blocks unintended remote mutations in Read-Only Plan Mode while permitting inspection).
/// Cross-platform desktop packaging, IPC, and WebView shell constants.
pub const ZBROWSER_SIDEBAR_PAGE_URI: &str = "zenko://sidebar";
pub const ZBROWSER_FOCUS_PAGE_URI: &str = "zenko://focus";
pub const ZBROWSER_HISTORY_PAGE_URI: &str = "zenko://history";
pub const ZBROWSER_SITE_PERMISSIONS_FILENAME: &str = "browser_site_permissions.json";
pub const ZBROWSER_SESSION_LOCK_FILENAME: &str = "browser_session_dirty.lock";

/// Declarative Search/Address Bar customization style presets.
pub const ZBROWSER_SEARCH_BAR_STYLES: &[(&str, &str)] = &[
    ("pill", "Rounded Pill"),
    ("rounded", "Soft Square"),
    ("flat", "Minimal Flat"),
    ("floating", "Floating Accent"),
];
pub const ZBROWSER_SEARCH_BAR_DENSITIES: &[(&str, &str)] = &[
    ("compact", "Compact (32px)"),
    ("default", "Balanced (36px)"),
    ("tall", "Roomy (40px)"),
];

/// Declarative Sidebar Tabs & Pinned Essentials customization presets.
pub const ZBROWSER_TABS_STYLES: &[(&str, &str)] = &[
    ("pill", "Rounded Pill"),
    ("minimal", "Minimal Ghost"),
    ("card", "Outlined Card"),
    ("compact", "Compact Strip"),
];
pub const ZBROWSER_TABS_DENSITIES: &[(&str, &str)] = &[
    ("compact", "Compact"),
    ("comfortable", "Comfortable"),
    ("spacious", "Spacious"),
];

/// Declarative Zen Glance link preview activation triggers.
pub const ZBROWSER_GLANCE_TRIGGERS: &[(&str, &str)] = &[
    ("alt_click", "Alt + Click"),
    ("shift_click", "Shift + Click"),
    ("alt_or_shift", "Alt or Shift + Click"),
];

/// Declarative per-site permission categories managed via the URL bar Site Settings button.
pub const ZBROWSER_SITE_PERMISSION_KEYS: &[(&str, &str)] = &[
    ("camera", "Camera"),
    ("microphone", "Microphone"),
    ("geolocation", "Location"),
    ("notifications", "Notifications"),
    ("clipboard", "Clipboard"),
    ("autoplay", "Autoplay"),
];

/// Declarative search engine query parameter keys for Obsidian History Graph query-node extraction.
pub const ZBROWSER_SEARCH_QUERY_PARAM_KEYS: &[&str] = &[
    "p",
    "q",
    "query",
    "search_query",
    "text",
    "wd",
];

pub const ZBROWSER_TIME_TRACKER_FILENAME: &str = "browser_time_tracker.json";
pub const ZBROWSER_TIME_TRACKER_MAX_DAYS: usize = 90;
pub const ZBROWSER_TIME_TRACKER_MAX_SESSION_SLICE_SECS: u64 = 900;
pub const ZBROWSER_FOCUS_SNOOZE_DEFAULT_MINS: u64 = 5;
pub const ZBROWSER_FOCUS_SESSION_DEFAULT_MINS: u64 = 25;

// Native LocalCDN (Decentraleyes / LocalCDN-inspired offline CDN emulation + metadata stripping)
pub const ZBROWSER_LOCAL_CDN_SCHEME: &str = "zenko-cdn";
pub const ZBROWSER_LOCAL_CDN_URI_PREFIX: &str = "zenko-cdn://v1/";
pub const ZBROWSER_LOCAL_CDN_DIR_NAME: &str = "localcdn";
pub const ZBROWSER_LOCAL_CDN_STATS_FILENAME: &str = "localcdn_stats.json";
pub const ZBROWSER_LOCAL_CDN_WEBEXT_BASENAME: &str = "libzenko_webext.so";
pub const ZBROWSER_LOCAL_CDN_MAX_CACHE_BYTES: u64 = 64 * 1024 * 1024;
pub const ZBROWSER_LOCAL_CDN_MAX_ASSET_BYTES: usize = 4 * 1024 * 1024;
pub const ZBROWSER_DEFAULT_GOOGLE_FONTS_MODE: &str = "local_cache";
pub const ZBROWSER_GOOGLE_FONTS_MODES: &[(&str, &str)] = &[
    ("local_cache", "Anonymize & Cache Locally (Recommended)"),
    ("block", "Block Google Fonts (Strict Privacy)"),
    ("allow", "Allow Normally"),
];
pub const ZBROWSER_LOCAL_CDN_STRIP_HEADERS: &[&str] = &[
    "Referer",
    "Origin",
    "Cookie",
    "X-Client-Data",
    "Sec-CH-UA-Full-Version-List",
];
/// Curated core immutable libraries pre-fetched on explicit user/agent request into `~/.zenko/localcdn/`.
pub const ZBROWSER_LOCAL_CDN_CORE_PREFETCH: &[(&str, &str)] = &[
    ("jQuery 3.7.1", "https://cdnjs.cloudflare.com/ajax/libs/jquery/3.7.1/jquery.min.js"),
    ("jQuery 3.7.1 (Google)", "https://ajax.googleapis.com/ajax/libs/jquery/3.7.1/jquery.min.js"),
    ("jQuery 3.7.1 (Official)", "https://code.jquery.com/jquery-3.7.1.min.js"),
    ("Lodash 4.17.21", "https://cdnjs.cloudflare.com/ajax/libs/lodash.js/4.17.21/lodash.min.js"),
    ("Axios 1.7.9", "https://cdnjs.cloudflare.com/ajax/libs/axios/1.7.9/axios.min.js"),
    ("Day.js 1.11.13", "https://cdnjs.cloudflare.com/ajax/libs/dayjs/1.11.13/dayjs.min.js"),
    ("Bootstrap 5.3.3 CSS", "https://cdn.jsdelivr.net/npm/bootstrap@5.3.3/dist/css/bootstrap.min.css"),
    ("Bootstrap 5.3.3 JS", "https://cdn.jsdelivr.net/npm/bootstrap@5.3.3/dist/js/bootstrap.bundle.min.js"),
    ("Chart.js 4.4.7", "https://cdnjs.cloudflare.com/ajax/libs/Chart.js/4.4.7/chart.umd.min.js"),
    ("Highlight.js 11.11.1", "https://cdnjs.cloudflare.com/ajax/libs/highlight.js/11.11.1/highlight.min.js"),
    ("Marked 15.0.6", "https://cdnjs.cloudflare.com/ajax/libs/marked/15.0.6/marked.min.js"),
    ("HTMX 2.0.4", "https://unpkg.com/htmx.org@2.0.4/dist/htmx.min.js"),
    ("Normalize.css 8.0.1", "https://cdnjs.cloudflare.com/ajax/libs/normalize/8.0.1/normalize.min.css"),
    ("Font Awesome 6.7.2 CSS", "https://cdnjs.cloudflare.com/ajax/libs/font-awesome/6.7.2/css/all.min.css"),
];
pub const ZBROWSER_MACOS_APP_BUNDLE_NAME: &str = "Zenko Browser.app";
pub const ZBROWSER_MACOS_BUNDLE_ID: &str = "dev.zenko.browser";
pub const ZBROWSER_WINDOWS_INSTALL_DIR_NAME: &str = "ZenkoBrowser";
pub const ZBROWSER_WINDOWS_IPC_META_FILENAME: &str = "zenko-browser.ipc.json";
pub const ZBROWSER_IPC_LOOPBACK_HOST: &str = "127.0.0.1";
pub const ZBROWSER_BACKEND_ID_WKWEBVIEW: &str = "wkwebview";
pub const ZBROWSER_BACKEND_ID_WEBVIEW2: &str = "webview2";
pub const ZBROWSER_GITHUB_REPO_SLUG: &str = "aswin402/zenko-browser";

/// Declarative per-platform native backend identifier for `--check --json` & telemetry.
pub const fn current_native_backend_id() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        ZBROWSER_BACKEND_ID_WKWEBVIEW
    }
    #[cfg(target_os = "windows")]
    {
        ZBROWSER_BACKEND_ID_WEBVIEW2
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        ZBROWSER_BACKEND_ID_WEBKIT
    }
}

pub fn is_zbrowser_args_mutating(args: &serde_json::Value) -> bool {
    let action = args
        .get("action")
        .and_then(serde_json::Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    match action.as_str() {
        "cookies" => matches!(
            args.get("cookie_op")
                .and_then(serde_json::Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .as_deref(),
            Some("clear" | "delete" | "remove")
        ),
        "dialog" => matches!(
            args.get("dialog_op")
                .and_then(serde_json::Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .as_deref(),
            Some("accept" | "dismiss" | "ok" | "cancel")
        ),
        "state" => matches!(
            args.get("state_op")
                .and_then(serde_json::Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .as_deref(),
            Some("save" | "load" | "restore")
        ),
        "route" => matches!(
            args.get("route_op")
                .and_then(serde_json::Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .as_deref(),
            Some("block" | "mock" | "clear" | "remove")
        ),
        "page_agent" => matches!(
            args.get("page_agent_op")
                .or_else(|| args.get("op"))
                .and_then(serde_json::Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .as_deref(),
            Some("act" | "run" | "execute" | "call_tool" | "invoke_tool")
        ),
        "flow" => matches!(
            args.get("flow_op")
                .or_else(|| args.get("op"))
                .and_then(serde_json::Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .as_deref(),
            Some("save" | "replay")
        ),
        "bookmarks" => matches!(
            args.get("bookmark_op")
                .or_else(|| args.get("op"))
                .and_then(serde_json::Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .as_deref(),
            Some("add" | "remove" | "delete")
        ),
        "credentials" => matches!(
            args.get("credential_op")
                .or_else(|| args.get("op"))
                .and_then(serde_json::Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .as_deref(),
            Some("save" | "delete" | "remove" | "autofill" | "fill")
        ),
        "history" => matches!(
            args.get("history_op")
                .or_else(|| args.get("op"))
                .and_then(serde_json::Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .as_deref(),
            Some("clear")
        ),
        "batch" | "run_script" | "recipe" | "recipes" => {
            let op = args
                .get("recipe_op")
                .or_else(|| args.get("op"))
                .and_then(serde_json::Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase());
            match op.as_deref() {
                Some("list") => false,
                Some("save" | "delete" | "remove" | "replay" | "compile_recent") => true,
                _ => args
                    .get("batch_steps")
                    .or_else(|| args.get("steps"))
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|steps| steps.iter().any(is_zbrowser_args_mutating)),
            }
        }
        other => !ZBROWSER_READ_ONLY_ACTIONS.contains(&other),
    }
}
