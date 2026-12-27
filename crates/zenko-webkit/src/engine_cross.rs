//! Native cross-platform desktop & AI-attachable browser engine for **macOS (`WKWebView`)**
//! and **Windows (`WebView2`)**, built on `tao` + multi-child `wry` WebViews.
//!
//! Shares 100% of `zenko-browser-core` (AdBlock, YouTube Shield, ChaCha20-Poly1305 Vault,
//! Privacy/HTTPS-First, Web Studio, Workspaces, `!bangs`, `HomePageConfig`, `SystemHealth`)
//! and 100% of `zenko-ui` (`zenko://home`, `zenko://settings`, `zenko://devtools`,
//! `zenko://palette`, `zenko://reader`, `zenko://sidebar`, 10 icon packs, 14 font presets).

#![cfg(any(target_os = "macos", target_os = "windows"))]

use crate::customize::{CustomizeApplyEffect, execute_customize_op};
use crate::home_feeds::{fetch_enabled_home_feeds, geocode_weather_city};
use crate::ipc::{
    broadcast_event, cleanup_bound_socket, send_rpc_response, set_stdout_rpc_enabled,
    start_ipc_socket_server,
};
use crate::protocol::{RpcRequest, RpcResponse};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Window, WindowBuilder};
use wry::dpi::{LogicalPosition, LogicalSize as WryLogicalSize};
use wry::http::{Response, StatusCode, header::CONTENT_TYPE};
use wry::{
    BackgroundThrottlingPolicy, NewWindowFeatures, NewWindowResponse, PageLoadEvent, ProxyConfig,
    ProxyEndpoint, Rect, WebContext, WebView, WebViewBuilder,
};
use zenko_browser_core::{
    AdblockEngine, AdblockLevel, AdblockStats, BrowserConfig, BrowserThemeColors, BrowserVault,
    HomePageConfig, HomeWidgetsData, NavigationPrivacyOptions, SavedLoginMeta,
    ShellBackgroundConfig, StandaloneBrowserSettings, WorkspaceStore,
    ZBROWSER_ADBLOCK_MAX_WEBKIT_RULES, ZBROWSER_APP_NAME, ZBROWSER_ASSET_URI_PREFIX,
    ZBROWSER_BOOKMARKS_PAGE_URI, ZBROWSER_CRASH_PAGE_URI, ZBROWSER_DEVTOOLS_PAGE_URI,
    ZBROWSER_PALETTE_FLOAT_WIDTH_PX, ZBROWSER_PALETTE_PAGE_URI, ZBROWSER_READER_PAGE_URI,
    ZBROWSER_SAVED_LOGINS_FILENAME, ZBROWSER_SETTINGS_PAGE_URI, ZBROWSER_SIDEBAR_PAGE_URI,
    ZBROWSER_SIDEBAR_WIDTH_PX, ZBROWSER_START_PAGE_URI, ZBROWSER_VAULT_ENC_FILENAME,
    ZBROWSER_VAULT_KEY_FILENAME, ZBROWSER_VAULT_LOGIN_KEY_PREFIX, add_bookmark,
    add_bookmark_category, asset_mime_for_path, build_active_adblock_ruleset_with_options,
    compile_farbling_script, current_native_backend_id, delete_bookmark, delete_bookmark_category,
    delete_custom_bang, delete_pinned_shortcut, extract_url_host, generate_session_farble_seed,
    generate_strong_password, load_bookmark_categories, load_bookmarks_store, load_custom_bangs,
    load_custom_studio, load_home_widgets_data, load_pinned_shortcuts, load_workspace_store,
    normalize_human_url_input_with_bangs, parse_hex_rgb, record_history_visit,
    rename_bookmark_category, resolve_asset_file_path, resolve_font_spec, sample_system_health,
    sanitize_navigation_url, save_home_widgets_data, save_standalone_browser_settings,
    step_zoom_level,
    strip_tracking_params, update_bookmark, upsert_custom_bang, upsert_pinned_shortcut,
    validate_proxy_url, write_owner_only_atomic,
};
use zenko_ui::devtools::render_devtools_page_html;
use zenko_ui::icons::{
    ChromeIcon, IconPackStyle, build_custom_fonts_face_css, icon_inner_svg,
};
use zenko_ui::internal_pages::{
    build_bookmarks_state_payload, build_settings_state_payload_with_shield,
    render_bookmarks_page_html, render_crash_recovery_html,
    render_settings_page_html_with_shield, safe_json_for_script,
};
use zenko_ui::palette::{render_palette_page_html, serialize_palette_items};
use zenko_ui::palette_ranker::{OpenTabSnapshot, PaletteItemKind, rank_palette_items};
use zenko_ui::reader::{ReaderArticle, ZENKO_READER_EXTRACT_JS, render_reader_page_html};
use zenko_ui::sidebar_shell::render_sidebar_shell_html;
use zenko_ui::start_page::render_start_page_html_with_home;
use zenko_ui::{CROSS_IPC_SHIM_JS, HUMAN_CORE_JS};

/// Cross-platform launch parameters shared with the Linux engine CLI.
#[derive(Debug, Clone)]
pub struct CrossLaunchConfig {
    pub gui: bool,
    pub standalone: bool,
    pub private_mode: bool,
    pub profile_dir: PathBuf,
    pub data_dir: PathBuf,
    pub downloads_dir: PathBuf,
    pub ipc_socket_path: Option<PathBuf>,
    pub initial_urls: Vec<String>,
    pub width: i32,
    pub height: i32,
    pub block_trackers: bool,
    pub adblock_level: String,
    pub youtube_ad_shield: bool,
    pub adblock_allowlist: Vec<String>,
    pub cookie_banner_block: bool,
    pub strip_tracking_params: bool,
    pub debounce_redirects: bool,
    pub https_first: bool,
    pub fingerprint_farbling: bool,
    pub compact_mode: bool,
    pub forgetful_domains: Vec<String>,
    pub https_http_allowlist: Vec<String>,
    pub search_engine: String,
    pub remember_sessions: bool,
    pub save_history: bool,
    pub restore_session: bool,
    pub lazy_session_restore: bool,
    pub memory_saver_mode: String,
    pub bfcache_enabled: bool,
    pub hover_preconnect: bool,
    pub proxy_url: String,
    pub debug_logging: bool,
    pub font_preset: String,
    pub icon_pack: String,
    pub theme_preset: String,
    pub color_mode: String,
    pub shell_layout: String,
    pub shell_bg: ShellBackgroundConfig,
    pub home_config: HomePageConfig,
    pub theme: BrowserThemeColors,
}

#[derive(Debug)]
enum CrossEvent {
    Rpc(RpcRequest),
    WebMessage {
        origin: String,
        body: String,
    },
    TitleChanged {
        tab_id: String,
        title: String,
    },
    PageLoaded {
        tab_id: String,
        url: String,
    },
    OpenUrlInNewTab(String),
    DownloadStarted,
    HomeFeedsReady(Value),
    GeoCitiesReady(Vec<Value>),
}

struct SharedRenderState {
    data_dir: PathBuf,
    profile_dir: PathBuf,
    browser_cfg: BrowserConfig,
    theme: BrowserThemeColors,
    search_engine: String,
    font_preset: String,
    icon_pack: String,
    home_config: HomePageConfig,
    shield_stats: AdblockStats,
    shield_blocked_count: u64,
    reader_html: String,
    sidebar_state: Value,
}

struct CrossTab {
    id: String,
    title: String,
    url: String,
    muted: bool,
    suspended: bool,
    zoom_level: f64,
    view: Option<WebView>,
}

/// Maps a logical `zenko://<host>` URI to the platform-native custom protocol URL that `wry`
/// intercepts (`zenko://<host>` on macOS, `http://zenko.<host>/` on Windows WebView2).
fn protocol_url_for_internal(logical_uri: &str) -> String {
    let trimmed = logical_uri.trim();
    let Some(rest) = trimmed.strip_prefix("zenko://") else {
        return trimmed.to_string();
    };
    #[cfg(windows)]
    {
        let (host, path) = match rest.split_once('/') {
            Some((h, p)) => (h, format!("/{p}")),
            None => (rest, "/".to_string()),
        };
        format!("http://zenko.{host}{path}")
    }
    #[cfg(not(windows))]
    {
        format!("zenko://{rest}")
    }
}

/// Normalizes a platform custom-protocol URL back to canonical `zenko://<host>` form.
fn normalize_internal_uri(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed
        .strip_prefix("http://zenko.")
        .or_else(|| trimmed.strip_prefix("https://zenko."))
    {
        let host = rest.split('/').next().unwrap_or("home");
        return format!("zenko://{host}");
    }
    if let Some(rest) = trimmed.strip_prefix("zenko://") {
        let host = rest.split('/').next().unwrap_or("home");
        return format!("zenko://{host}");
    }
    trimmed.to_string()
}

fn is_trusted_internal_origin(origin: &str) -> bool {
    let norm = normalize_internal_uri(origin);
    norm.starts_with(ZBROWSER_START_PAGE_URI)
        || norm.starts_with(ZBROWSER_SETTINGS_PAGE_URI)
        || norm.starts_with(ZBROWSER_BOOKMARKS_PAGE_URI)
        || norm.starts_with(ZBROWSER_DEVTOOLS_PAGE_URI)
        || norm.starts_with(ZBROWSER_PALETTE_PAGE_URI)
        || norm.starts_with(ZBROWSER_READER_PAGE_URI)
        || norm.starts_with(ZBROWSER_SIDEBAR_PAGE_URI)
        || norm.starts_with(ZBROWSER_CRASH_PAGE_URI)
}

fn parse_wry_proxy_config(raw: &str) -> Option<ProxyConfig> {
    let clean = validate_proxy_url(raw).ok()?;
    if clean.is_empty() || clean.eq_ignore_ascii_case("direct") {
        return None;
    }
    let (is_socks, rest) = if let Some(r) = clean
        .strip_prefix("socks5://")
        .or_else(|| clean.strip_prefix("socks5h://"))
    {
        (true, r)
    } else if let Some(r) = clean
        .strip_prefix("http://")
        .or_else(|| clean.strip_prefix("https://"))
    {
        (false, r)
    } else {
        return None;
    };
    let host_port = rest.split('/').next().unwrap_or("").trim();
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() && !p.is_empty() => (h.to_string(), p.to_string()),
        _ => (
            host_port.to_string(),
            if is_socks {
                "1080".to_string()
            } else {
                "8080".to_string()
            },
        ),
    };
    if host.is_empty() {
        return None;
    }
    let ep = ProxyEndpoint { host, port };
    match is_socks {
        true => Some(ProxyConfig::Socks5(ep)),
        false => Some(ProxyConfig::Http(ep)),
    }
}

fn theme_bg_rgba(theme: &BrowserThemeColors) -> (u8, u8, u8, u8) {
    let (r, g, b) = parse_hex_rgb(&theme.bg).unwrap_or((10, 10, 11));
    (r, g, b, 255)
}

fn make_rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect {
        position: LogicalPosition::new(x, y).into(),
        size: WryLogicalSize::new(w.max(1.0), h.max(1.0)).into(),
    }
}

fn delete_login_meta_file(data_dir: &Path, id: &str) {
    let path = data_dir.join(ZBROWSER_SAVED_LOGINS_FILENAME);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return;
    };
    let Ok(mut list) = serde_json::from_str::<Vec<SavedLoginMeta>>(&raw) else {
        return;
    };
    let before = list.len();
    list.retain(|m| m.id != id);
    if list.len() != before
        && let Ok(bytes) = serde_json::to_vec_pretty(&list)
    {
        let _ = write_owner_only_atomic(&path, &bytes);
    }
}

fn build_zenko_protocol_response(
    shared: &Arc<RwLock<SharedRenderState>>,
    raw_uri: &str,
) -> Response<Cow<'static, [u8]>> {
    let trimmed_raw = raw_uri.trim();
    if let Some(asset_rest) = trimmed_raw
        .strip_prefix(ZBROWSER_ASSET_URI_PREFIX)
        .or_else(|| trimmed_raw.strip_prefix("http://zenko.asset/"))
        .or_else(|| trimmed_raw.strip_prefix("https://zenko.asset/"))
    {
        let canonical = format!("{ZBROWSER_ASSET_URI_PREFIX}{asset_rest}");
        if let Ok(st) = shared.read()
            && let Some(path) = resolve_asset_file_path(&st.data_dir, &canonical)
            && let Ok(bytes) = std::fs::read(&path)
        {
            let mime = asset_mime_for_path(&path);
            return Response::builder()
                .status(StatusCode::OK)
                .header(CONTENT_TYPE, mime)
                .body(Cow::Owned(bytes))
                .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"")));
        }
        return Response::builder()
            .status(StatusCode::NOT_FOUND)
            .header(CONTENT_TYPE, "application/octet-stream")
            .body(Cow::Borrowed(b""))
            .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"")));
    }
    if let Some(bg_path) = trimmed_raw
        .strip_prefix("zenko://bg/")
        .or_else(|| trimmed_raw.strip_prefix("http://zenko.bg/"))
        .or_else(|| trimmed_raw.strip_prefix("https://zenko.bg/"))
    {
        let clean_id = bg_path.split(['?', '#']).next().unwrap_or("");
        let js = zenko_ui::home_backgrounds::decompress_background_js(clean_id).unwrap_or_default();
        return Response::builder()
            .status(StatusCode::OK)
            .header(CONTENT_TYPE, "application/javascript; charset=utf-8")
            .body(Cow::Owned(js.into_bytes()))
            .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"")));
    }
    let norm = normalize_internal_uri(raw_uri);
    let html = match shared.read() {
        Ok(st) => {
            if norm.starts_with(ZBROWSER_SIDEBAR_PAGE_URI) {
                render_sidebar_shell_html(&st.theme, &st.font_preset, &st.icon_pack, &st.sidebar_state)
            } else if norm.starts_with(ZBROWSER_SETTINGS_PAGE_URI) {
                render_settings_page_html_with_shield(
                    &st.data_dir,
                    &st.profile_dir,
                    &st.browser_cfg,
                    &st.theme,
                    &st.shield_stats,
                    st.shield_blocked_count,
                )
            } else if norm.starts_with(ZBROWSER_BOOKMARKS_PAGE_URI) {
                render_bookmarks_page_html(&st.data_dir, &st.theme)
            } else if norm.starts_with(ZBROWSER_DEVTOOLS_PAGE_URI) {
                render_devtools_page_html(
                    &st.theme,
                    &st.font_preset,
                    &st.icon_pack,
                    st.shield_blocked_count,
                    true,
                )
            } else if norm.starts_with(ZBROWSER_PALETTE_PAGE_URI) {
                render_palette_page_html(&st.theme, &st.font_preset)
            } else if norm.starts_with(ZBROWSER_READER_PAGE_URI) {
                if st.reader_html.is_empty() {
                    render_crash_recovery_html(
                        "zenko://reader",
                        "crashed",
                        &st.theme,
                        &st.font_preset,
                    )
                } else {
                    st.reader_html.clone()
                }
            } else if norm.starts_with(ZBROWSER_CRASH_PAGE_URI) {
                render_crash_recovery_html(raw_uri, "crashed", &st.theme, &st.font_preset)
            } else {
                render_start_page_html_with_home(
                    &st.data_dir,
                    &st.theme,
                    &st.search_engine,
                    &st.font_preset,
                    &st.icon_pack,
                    &st.home_config,
                )
            }
        }
        Err(_) => "<!doctype html><html><body>Zenko Browser</body></html>".to_string(),
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, "text/html; charset=utf-8")
        .body(Cow::Owned(html.into_bytes()))
        .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"<!doctype html><html></html>")))
}

struct CrossApp {
    cfg: CrossLaunchConfig,
    window: Window,
    proxy: EventLoopProxy<CrossEvent>,
    web_ctx: WebContext,
    shared: Arc<RwLock<SharedRenderState>>,
    adblock: Arc<AdblockEngine>,
    shield_script_js: String,
    farbling_script_js: String,
    proxy_cfg: Option<ProxyConfig>,
    sidebar_view: WebView,
    devtools_view: Option<WebView>,
    palette_view: Option<WebView>,
    tabs: Vec<CrossTab>,
    active_idx: usize,
    next_tab_seq: usize,
    sidebar_pinned: bool,
    bookmarks_open: bool,
    devtools_open: bool,
    palette_open: bool,
    human_takeover: bool,
    downloads_count: usize,
    workspaces: WorkspaceStore,
    custom_bangs: Vec<zenko_browser_core::CustomBang>,
    pending_palette_items: Vec<zenko_ui::palette_ranker::PaletteItem>,
}

impl CrossApp {
    fn logical_window_size(&self) -> (f64, f64) {
        let scale = self.window.scale_factor().max(0.5);
        let phys = self.window.inner_size();
        (phys.width as f64 / scale, phys.height as f64 / scale)
    }

    fn sidebar_width(&self) -> f64 {
        match self.sidebar_pinned {
            true => ZBROWSER_SIDEBAR_WIDTH_PX as f64,
            false => 52.0,
        }
    }

    fn layout_all(&self) {
        let (win_w, win_h) = self.logical_window_size();
        let is_top_bar = self.cfg.shell_layout.eq_ignore_ascii_case("top_bar");
        let (content_x, content_y, content_w, content_area_h) = match is_top_bar {
            true => {
                let tb_h = 80.0_f64.min(win_h * 0.3);
                let _ = self.sidebar_view.set_bounds(make_rect(0.0, 0.0, win_w, tb_h));
                (0.0, tb_h, win_w.max(160.0), (win_h - tb_h).max(160.0))
            }
            false => {
                let sb_w = self.sidebar_width().min(win_w * 0.45);
                let _ = self.sidebar_view.set_bounds(make_rect(0.0, 0.0, sb_w, win_h));
                (sb_w, 0.0, (win_w - sb_w).max(160.0), win_h.max(160.0))
            }
        };
        let dt_h = match self.devtools_open {
            true => (content_area_h * 0.40).clamp(200.0, content_area_h * 0.65),
            false => 0.0,
        };
        let content_h = (content_area_h - dt_h).max(160.0);

        for (i, tab) in self.tabs.iter().enumerate() {
            if let Some(ref view) = tab.view {
                let is_active = i == self.active_idx;
                let _ = view.set_visible(is_active);
                if is_active {
                    let _ = view.set_bounds(make_rect(content_x, content_y, content_w, content_h));
                }
            }
        }
        if let Some(ref dt) = self.devtools_view {
            let _ = dt.set_visible(self.devtools_open);
            if self.devtools_open {
                let _ = dt.set_bounds(make_rect(content_x, content_y + content_h, content_w, dt_h));
            }
        }
        if let Some(ref pal) = self.palette_view {
            let _ = pal.set_visible(self.palette_open);
            if self.palette_open {
                let pw = (ZBROWSER_PALETTE_FLOAT_WIDTH_PX as f64).min(win_w - 32.0);
                let ph = 420.0_f64.min(win_h - 48.0);
                let px = ((win_w - pw) / 2.0).max(8.0);
                let py = (win_h * 0.14).max(24.0);
                let _ = pal.set_bounds(make_rect(px, py, pw, ph));
            }
        }
    }

    fn build_sidebar_state_json(&self) -> Value {
        let active_url = self
            .tabs
            .get(self.active_idx)
            .map(|t| t.url.clone())
            .unwrap_or_default();
        let bookmarks = load_bookmarks_store(&self.cfg.data_dir);
        let categories = load_bookmark_categories(&self.cfg.data_dir);
        let active_bookmarked = !active_url.is_empty()
            && !active_url.starts_with("zenko://")
            && bookmarks
                .iter()
                .any(|b| b.url.eq_ignore_ascii_case(&active_url));
        let zoom_pct = self
            .tabs
            .get(self.active_idx)
            .map(|t| (t.zoom_level * 100.0).round() as u32)
            .unwrap_or(100);
        let tabs: Vec<Value> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| {
                json!({
                    "id": t.id,
                    "title": t.title,
                    "url": t.url,
                    "active": i == self.active_idx,
                    "suspended": t.suspended,
                    "muted": t.muted,
                })
            })
            .collect();
        let studio = load_custom_studio(&self.cfg.data_dir);
        let shell_custom_layers = if self.cfg.shell_bg.mode == "animated" {
            studio
                .find_background(&self.cfg.shell_bg.animated_id)
                .map(|b| b.shell_layers.clone())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        json!({
            "active_url": active_url,
            "active_bookmarked": active_bookmarked,
            "bookmarks_open": self.bookmarks_open,
            "devtools_open": self.devtools_open,
            "sidebar_pinned": self.sidebar_pinned,
            "shell_layout": self.cfg.shell_layout,
            "shell_bg": self.cfg.shell_bg,
            "shell_custom_layers": shell_custom_layers,
            "human_takeover": self.human_takeover,
            "zoom_pct": zoom_pct,
            "downloads_count": self.downloads_count,
            "tabs": tabs,
            "bookmarks": bookmarks,
            "bookmark_categories": categories,
        })
    }

    fn sync_sidebar_ui(&self) {
        let state = self.build_sidebar_state_json();
        if let Ok(mut st) = self.shared.write() {
            st.sidebar_state = state.clone();
        }
        let safe = safe_json_for_script(&state);
        let _ = self.sidebar_view.evaluate_script(&format!(
            "if (window.__zenkoSidebarSync) window.__zenkoSidebarSync({safe});"
        ));
    }

    fn trigger_home_feeds_fetch(&self, force: bool) {
        let needs_network = self.cfg.home_config.widgets.iter().any(|w| {
            matches!(
                w.as_str(),
                "weather" | "solar_orbit" | "air_quality" | "stocks" | "crypto" | "currency"
            )
        });
        if !needs_network {
            return;
        }
        let data_dir = self.cfg.data_dir.clone();
        let enabled = self.cfg.home_config.widgets.clone();
        let prefs = load_home_widgets_data(&self.cfg.data_dir);
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new()
            .name("zenko-home-feeds".into())
            .spawn(move || {
                let feeds = fetch_enabled_home_feeds(&data_dir, &enabled, &prefs, force);
                let _ = proxy.send_event(CrossEvent::HomeFeedsReady(feeds));
            });
    }

    fn spawn_tab_webview(&mut self, tab_id: &str, logical_url: &str) -> Result<WebView, String> {
        let (win_w, win_h) = self.logical_window_size();
        let sb_w = self.sidebar_width();
        let bounds = make_rect(sb_w, 0.0, (win_w - sb_w).max(160.0), win_h.max(160.0));
        let nav_url = protocol_url_for_internal(logical_url);
        let shared = self.shared.clone();
        let proxy_ipc = self.proxy.clone();
        let proxy_title = self.proxy.clone();
        let proxy_load = self.proxy.clone();
        let proxy_newwin = self.proxy.clone();
        let proxy_dl = self.proxy.clone();
        let tid_title = tab_id.to_string();
        let tid_load = tab_id.to_string();
        let adblock = self.adblock.clone();
        let block_trackers = self.cfg.block_trackers;
        let dl_dir = self.cfg.downloads_dir.clone();

        let mut builder = if self.cfg.private_mode {
            WebViewBuilder::new().with_incognito(true)
        } else {
            WebViewBuilder::new_with_web_context(&mut self.web_ctx)
        };
        if let Some(ref pcfg) = self.proxy_cfg {
            builder = builder.with_proxy_config(pcfg.clone());
        }
        builder = builder
            .with_bounds(bounds)
            .with_background_color(theme_bg_rgba(&self.cfg.theme))
            .with_background_throttling(BackgroundThrottlingPolicy::Throttle)
            .with_devtools(true)
            .with_initialization_script(CROSS_IPC_SHIM_JS)
            .with_initialization_script(HUMAN_CORE_JS)
            .with_custom_protocol("zenko".into(), move |_wid, req| {
                build_zenko_protocol_response(&shared, &req.uri().to_string())
            })
            .with_ipc_handler(move |req| {
                let origin = req.uri().to_string();
                let body = req.into_body();
                let _ = proxy_ipc.send_event(CrossEvent::WebMessage { origin, body });
            })
            .with_document_title_changed_handler(move |title| {
                let _ = proxy_title.send_event(CrossEvent::TitleChanged {
                    tab_id: tid_title.clone(),
                    title,
                });
            })
            .with_on_page_load_handler(move |ev, url| {
                if matches!(ev, PageLoadEvent::Finished) {
                    let _ = proxy_load.send_event(CrossEvent::PageLoaded {
                        tab_id: tid_load.clone(),
                        url,
                    });
                }
            })
            .with_navigation_handler(move |url| {
                if block_trackers
                    && (url.starts_with("http://") || url.starts_with("https://"))
                    && adblock
                        .check_network_request(&url, "", "document")
                        .is_blocked()
                {
                    return false;
                }
                true
            })
            .with_new_window_req_handler(move |url, _features: NewWindowFeatures| {
                if !url.trim().is_empty() {
                    let _ = proxy_newwin.send_event(CrossEvent::OpenUrlInNewTab(url));
                }
                NewWindowResponse::Deny
            })
            .with_download_started_handler(move |_url, path| {
                let _ = std::fs::create_dir_all(&dl_dir);
                let fname = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("download.bin")
                    .to_string();
                *path = dl_dir.join(fname);
                let _ = proxy_dl.send_event(CrossEvent::DownloadStarted);
                true
            })
            .with_url(&nav_url);

        if !self.shield_script_js.is_empty() {
            builder = builder.with_initialization_script(&self.shield_script_js);
        }
        if !self.farbling_script_js.is_empty() {
            builder = builder.with_initialization_script(&self.farbling_script_js);
        }
        builder
            .build_as_child(&self.window)
            .map_err(|e| format!("failed creating WebView for tab {tab_id}: {e}"))
    }

    fn open_tab(&mut self, raw_url: &str, activate: bool) -> Result<String, String> {
        self.next_tab_seq += 1;
        let id = format!("wk-tab-{}", self.next_tab_seq);
        let url = match raw_url.trim() {
            "" => ZBROWSER_START_PAGE_URI.to_string(),
            u => self.prepare_navigation_url(u),
        };
        let view = self.spawn_tab_webview(&id, &url)?;
        let title = match url.as_str() {
            ZBROWSER_START_PAGE_URI => ZBROWSER_APP_NAME.to_string(),
            ZBROWSER_SETTINGS_PAGE_URI => format!("Settings — {ZBROWSER_APP_NAME}"),
            ZBROWSER_BOOKMARKS_PAGE_URI => format!("Bookmarks — {ZBROWSER_APP_NAME}"),
            _ => url.clone(),
        };
        self.tabs.push(CrossTab {
            id: id.clone(),
            title,
            url,
            muted: false,
            suspended: false,
            zoom_level: 1.0,
            view: Some(view),
        });
        if activate {
            self.active_idx = self.tabs.len().saturating_sub(1);
        }
        self.layout_all();
        self.sync_sidebar_ui();
        Ok(id)
    }

    fn prepare_navigation_url(&self, raw: &str) -> String {
        let trimmed = raw.trim();
        if trimmed.starts_with("zenko://") {
            return trimmed.to_string();
        }
        let target = normalize_human_url_input_with_bangs(
            trimmed,
            &self.cfg.search_engine,
            &self.custom_bangs,
        )
        .unwrap_or_else(|| trimmed.to_string());
        if target.starts_with("http://") || target.starts_with("https://") {
            let opts = NavigationPrivacyOptions {
                strip_tracking_params: self.cfg.strip_tracking_params,
                debounce_redirects: self.cfg.debounce_redirects,
                https_first: self.cfg.https_first,
                http_allowlist: self.cfg.https_http_allowlist.clone(),
            };
            sanitize_navigation_url(&target, &opts)
        } else {
            target
        }
    }

    fn navigate_active(&mut self, raw_input: &str) {
        let url = self.prepare_navigation_url(raw_input);
        if self.tabs.is_empty() {
            let _ = self.open_tab(&url, true);
            return;
        }
        let idx = self.active_idx.min(self.tabs.len() - 1);
        let id = self.tabs[idx].id.clone();
        self.tabs[idx].url = url.clone();
        self.tabs[idx].suspended = false;
        let nav = protocol_url_for_internal(&url);
        if let Some(ref view) = self.tabs[idx].view {
            let _ = view.load_url(&nav);
        } else if let Ok(v) = self.spawn_tab_webview(&id, &url) {
            self.tabs[idx].view = Some(v);
        }
        self.layout_all();
        self.sync_sidebar_ui();
    }

    fn switch_tab_by_index(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        self.active_idx = idx;
        if self.tabs[idx].view.is_none() {
            let id = self.tabs[idx].id.clone();
            let url = self.tabs[idx].url.clone();
            if let Ok(v) = self.spawn_tab_webview(&id, &url) {
                self.tabs[idx].view = Some(v);
                self.tabs[idx].suspended = false;
            }
        }
        self.layout_all();
        self.sync_sidebar_ui();
    }

    fn close_tab_by_id(&mut self, id: &str) {
        if let Some(pos) = self.tabs.iter().position(|t| t.id == id) {
            self.tabs.remove(pos);
            if self.tabs.is_empty() {
                let _ = self.open_tab(ZBROWSER_START_PAGE_URI, true);
                return;
            }
            if self.active_idx >= self.tabs.len() {
                self.active_idx = self.tabs.len() - 1;
            }
            self.switch_tab_by_index(self.active_idx);
        }
    }

    fn suspend_background_tabs(&mut self) -> usize {
        let mut slept = 0usize;
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            if i != self.active_idx && !tab.url.starts_with("zenko://") && tab.view.is_some() {
                tab.view = None;
                tab.suspended = true;
                slept += 1;
            }
        }
        if slept > 0 {
            self.sync_sidebar_ui();
        }
        slept
    }

    fn ensure_devtools_view(&mut self) {
        if self.devtools_view.is_some() {
            return;
        }
        let shared = self.shared.clone();
        let proxy_ipc = self.proxy.clone();
        let url = protocol_url_for_internal(ZBROWSER_DEVTOOLS_PAGE_URI);
        if let Ok(view) = WebViewBuilder::new()
            .with_bounds(make_rect(self.sidebar_width(), 400.0, 800.0, 320.0))
            .with_background_color(theme_bg_rgba(&self.cfg.theme))
            .with_initialization_script(CROSS_IPC_SHIM_JS)
            .with_custom_protocol("zenko".into(), move |_wid, req| {
                build_zenko_protocol_response(&shared, &req.uri().to_string())
            })
            .with_ipc_handler(move |req| {
                let origin = req.uri().to_string();
                let body = req.into_body();
                let _ = proxy_ipc.send_event(CrossEvent::WebMessage { origin, body });
            })
            .with_url(&url)
            .build_as_child(&self.window)
        {
            self.devtools_view = Some(view);
        }
    }

    fn ensure_palette_view(&mut self) {
        if self.palette_view.is_some() {
            return;
        }
        let shared = self.shared.clone();
        let proxy_ipc = self.proxy.clone();
        let url = protocol_url_for_internal(ZBROWSER_PALETTE_PAGE_URI);
        if let Ok(view) = WebViewBuilder::new()
            .with_bounds(make_rect(260.0, 100.0, 560.0, 420.0))
            .with_transparent(true)
            .with_initialization_script(CROSS_IPC_SHIM_JS)
            .with_custom_protocol("zenko".into(), move |_wid, req| {
                build_zenko_protocol_response(&shared, &req.uri().to_string())
            })
            .with_ipc_handler(move |req| {
                let origin = req.uri().to_string();
                let body = req.into_body();
                let _ = proxy_ipc.send_event(CrossEvent::WebMessage { origin, body });
            })
            .with_url(&url)
            .build_as_child(&self.window)
        {
            self.palette_view = Some(view);
        }
    }

    fn toggle_palette(&mut self) {
        self.palette_open = !self.palette_open;
        if self.palette_open {
            self.ensure_palette_view();
            self.layout_all();
            self.update_palette_results("");
            if let Some(ref pv) = self.palette_view {
                let _ = pv.focus();
                let _ = pv.evaluate_script(
                    "if (window.__zenkoPaletteOpen) window.__zenkoPaletteOpen('', []);",
                );
            }
        } else {
            self.layout_all();
        }
    }

    fn update_palette_results(&mut self, query: &str) {
        let snaps: Vec<OpenTabSnapshot<'_>> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| OpenTabSnapshot {
                id: &t.id,
                title: &t.title,
                url: &t.url,
                workspace_name: "Default",
                is_active: i == self.active_idx,
            })
            .collect();
        let items = rank_palette_items(
            query,
            &snaps,
            &self.workspaces.workspaces,
            &self.cfg.data_dir,
            10,
        );
        let serialized = serialize_palette_items(&items);
        self.pending_palette_items = items;
        if let Some(ref pv) = self.palette_view {
            let safe = safe_json_for_script(&serialized);
            let _ = pv.evaluate_script(&format!(
                "if (window.__zenkoPaletteSetItems) window.__zenkoPaletteSetItems({safe});"
            ));
        }
    }

    fn apply_live_appearance(&self) {
        let theme = &self.cfg.theme;
        let scheme = match theme.mode.trim().eq_ignore_ascii_case("light") {
            true => "light",
            false => "dark",
        };
        let studio = load_custom_studio(&self.cfg.data_dir);
        let custom_fonts_css = build_custom_fonts_face_css(&studio.fonts);
        let font = resolve_font_spec(&self.cfg.data_dir, &self.cfg.font_preset);
        let ip = IconPackStyle::parse(&self.cfg.icon_pack);
        let payload = json!({
            "bg": theme.bg,
            "surface": theme.surface,
            "border": theme.border,
            "text": theme.text,
            "muted": theme.muted,
            "accent": theme.accent,
            "scheme": scheme,
            "custom_fonts_css": custom_fonts_css,
            "font_ui": font.css_stack,
            "font_display": font.display_stack,
            "font_mono": font.mono_stack,
            "font_tracking": font.letter_spacing,
            "icon_pack": self.cfg.icon_pack,
            "icon_anim": ip.is_animated(),
            "icons": {
                "search": icon_inner_svg(ip, ChromeIcon::Search),
                "forward": icon_inner_svg(ip, ChromeIcon::Forward),
                "plus": icon_inner_svg(ip, ChromeIcon::Plus),
            },
        });
        let safe = safe_json_for_script(&payload);
        let js =
            format!("if (window.__zenkoApplyAppearance) window.__zenkoApplyAppearance({safe});");
        let _ = self.sidebar_view.evaluate_script(&js);
        for tab in &self.tabs {
            if let Some(ref v) = tab.view {
                if tab.url.starts_with("zenko://") {
                    let _ = v.evaluate_script(&js);
                } else {
                    let _ = v.evaluate_script(&format!(
                        "document.documentElement.style.colorScheme = '{scheme}';"
                    ));
                }
            }
        }
        if let Some(ref dt) = self.devtools_view {
            let _ = dt.evaluate_script(&js);
        }
        if let Some(ref pv) = self.palette_view {
            let _ = pv.evaluate_script(&js);
        }
    }

    fn sync_open_home_tabs(&self) {
        let safe = safe_json_for_script(&json!(&self.cfg.home_config));
        let js =
            format!("if (window.__zenkoApplyHomeConfig) window.__zenkoApplyHomeConfig({safe});");
        for tab in &self.tabs {
            if tab.url.starts_with(ZBROWSER_START_PAGE_URI)
                && let Some(ref v) = tab.view
            {
                let _ = v.evaluate_script(&js);
            }
        }
    }

    fn sync_shared_render_state(&self, bcfg: Option<&BrowserConfig>) {
        if let Ok(mut st) = self.shared.write() {
            if let Some(b) = bcfg {
                st.browser_cfg = b.clone();
            }
            st.theme = self.cfg.theme.clone();
            st.search_engine = self.cfg.search_engine.clone();
            st.font_preset = self.cfg.font_preset.clone();
            st.icon_pack = self.cfg.icon_pack.clone();
            st.home_config = self.cfg.home_config.clone();
        }
    }

    fn handle_sidebar_op(&mut self, op: &str, payload: &Value, control_flow: &mut ControlFlow) {
        match op {
            "drag_window" => {
                let _ = self.window.drag_window();
            }
            "win_minimize" => self.window.set_minimized(true),
            "win_maximize" => self.window.set_maximized(!self.window.is_maximized()),
            "win_close" => *control_flow = ControlFlow::Exit,
            "open_home" => self.navigate_active(ZBROWSER_START_PAGE_URI),
            "open_settings" | "open_settings_privacy" => {
                let _ = self.open_tab(ZBROWSER_SETTINGS_PAGE_URI, true);
            }
            "open_palette" => self.toggle_palette(),
            "reload" => {
                if let Some(tab) = self.tabs.get(self.active_idx)
                    && let Some(ref v) = tab.view
                {
                    let _ = v.evaluate_script("location.reload();");
                }
            }
            "back" => {
                if let Some(tab) = self.tabs.get(self.active_idx)
                    && let Some(ref v) = tab.view
                {
                    let _ = v.evaluate_script("history.back();");
                }
            }
            "forward" => {
                if let Some(tab) = self.tabs.get(self.active_idx)
                    && let Some(ref v) = tab.view
                {
                    let _ = v.evaluate_script("history.forward();");
                }
            }
            "new_tab" => {
                let _ = self.open_tab(ZBROWSER_START_PAGE_URI, true);
            }
            "switch_tab" => {
                if let Some(id) = payload.get("id").and_then(Value::as_str)
                    && let Some(idx) = self.tabs.iter().position(|t| t.id == id)
                {
                    self.switch_tab_by_index(idx);
                }
            }
            "close_tab" => {
                if let Some(id) = payload.get("id").and_then(Value::as_str) {
                    self.close_tab_by_id(id);
                }
            }
            "toggle_mute" => {
                if let Some(id) = payload.get("id").and_then(Value::as_str)
                    && let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id)
                {
                    tab.muted = !tab.muted;
                    if let Some(ref v) = tab.view {
                        let _ = v.evaluate_script(&format!(
                            "if (window.__zbrowser_core && window.__zbrowser_core.setTabMuted) window.__zbrowser_core.setTabMuted({});",
                            tab.muted
                        ));
                    }
                    self.sync_sidebar_ui();
                }
            }
            "navigate_input" => {
                if let Some(raw) = payload.get("input").and_then(Value::as_str) {
                    self.navigate_active(raw);
                }
            }
            "open_url" => {
                if let Some(url) = payload.get("url").and_then(Value::as_str) {
                    self.navigate_active(url);
                }
            }
            "toggle_bookmarks_panel" => {
                self.bookmarks_open = !self.bookmarks_open;
                self.sync_sidebar_ui();
            }
            "toggle_bookmark" | "bm_add_current" => {
                if let Some(tab) = self.tabs.get(self.active_idx)
                    && !tab.url.starts_with("zenko://")
                {
                    let folder = payload.get("folder").and_then(Value::as_str).unwrap_or("");
                    let existing = load_bookmarks_store(&self.cfg.data_dir)
                        .into_iter()
                        .find(|b| b.url.eq_ignore_ascii_case(&tab.url));
                    if op == "toggle_bookmark"
                        && let Some(bm) = existing
                    {
                        let _ = delete_bookmark(&self.cfg.data_dir, &bm.id);
                    } else {
                        let _ = add_bookmark(
                            &self.cfg.data_dir,
                            &tab.title,
                            &tab.url,
                            folder,
                            Vec::new(),
                        );
                    }
                    self.sync_sidebar_ui();
                }
            }
            "bm_create_folder" => {
                if let Some(name) = payload.get("name").and_then(Value::as_str) {
                    let _ = add_bookmark_category(&self.cfg.data_dir, name);
                    self.sync_sidebar_ui();
                }
            }
            "bm_rename_folder" => {
                if let (Some(old_n), Some(new_n)) = (
                    payload.get("old_name").and_then(Value::as_str),
                    payload.get("new_name").and_then(Value::as_str),
                ) {
                    let _ = rename_bookmark_category(&self.cfg.data_dir, old_n, new_n);
                    self.sync_sidebar_ui();
                }
            }
            "bm_delete_folder" => {
                if let Some(name) = payload.get("name").and_then(Value::as_str) {
                    let _ = delete_bookmark_category(&self.cfg.data_dir, name, false);
                    self.sync_sidebar_ui();
                }
            }
            "bm_delete" => {
                if let Some(id) = payload.get("id").and_then(Value::as_str) {
                    let _ = delete_bookmark(&self.cfg.data_dir, id);
                    self.sync_sidebar_ui();
                }
            }
            "bm_add_separator" => {
                let folder = payload.get("folder").and_then(Value::as_str).unwrap_or("");
                let _ = zenko_browser_core::add_bookmark_separator(&self.cfg.data_dir, folder, None);
                self.sync_sidebar_ui();
            }
            "bm_toggle_pin" => {
                if let Some(id) = payload.get("id").and_then(Value::as_str) {
                    let _ = zenko_browser_core::toggle_bookmark_pin(&self.cfg.data_dir, id);
                    self.sync_sidebar_ui();
                }
            }
            "bm_toggle_hidden" => {
                if let Some(id) = payload.get("id").and_then(Value::as_str) {
                    let _ = zenko_browser_core::toggle_bookmark_hidden(&self.cfg.data_dir, id);
                    self.sync_sidebar_ui();
                }
            }
            "bm_reorder" => {
                if let Some(id) = payload.get("id").and_then(Value::as_str) {
                    let folder = payload.get("folder").and_then(Value::as_str);
                    let before_id = payload.get("before_id").and_then(Value::as_str);
                    let _ = zenko_browser_core::reorder_bookmark(
                        &self.cfg.data_dir,
                        id,
                        folder,
                        before_id,
                    );
                    self.sync_sidebar_ui();
                }
            }
            "bm_bulk_action" => {
                let ids: Vec<String> = payload
                    .get("ids")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                    .unwrap_or_default();
                let op_kind = payload.get("op_kind").and_then(Value::as_str).unwrap_or("");
                let action = match op_kind {
                    "pin" => Some(zenko_browser_core::BookmarkBulkAction::Pin),
                    "unpin" => Some(zenko_browser_core::BookmarkBulkAction::Unpin),
                    "hide" => Some(zenko_browser_core::BookmarkBulkAction::Hide),
                    "unhide" => Some(zenko_browser_core::BookmarkBulkAction::Unhide),
                    "delete" => Some(zenko_browser_core::BookmarkBulkAction::Delete),
                    _ => None,
                };
                if let Some(act) = action {
                    let _ = zenko_browser_core::apply_bookmark_bulk_action(
                        &self.cfg.data_dir,
                        &ids,
                        &act,
                    );
                    self.sync_sidebar_ui();
                }
            }
            "bm_check_links" => {
                let _ = zenko_browser_core::deduplicate_bookmarks(&self.cfg.data_dir);
                let data_dir = self.cfg.data_dir.clone();
                std::thread::spawn(move || {
                    let _ = crate::home_feeds::check_bookmarks_health_desktop(&data_dir);
                });
                self.sync_sidebar_ui();
            }
            "bm_open_url" => {
                if let Some(url) = payload.get("url").and_then(Value::as_str) {
                    let _ = zenko_browser_core::record_bookmark_visit(&self.cfg.data_dir, url);
                    self.navigate_active(url);
                }
            }
            "bm_cycle_folder" => {
                if let Some(id) = payload.get("id").and_then(Value::as_str) {
                    let cats = load_bookmark_categories(&self.cfg.data_dir);
                    if let Some(bm) = load_bookmarks_store(&self.cfg.data_dir)
                        .into_iter()
                        .find(|b| b.id == id)
                    {
                        let mut ring = vec![String::new()];
                        ring.extend(cats);
                        let pos = ring
                            .iter()
                            .position(|c| c.eq_ignore_ascii_case(&bm.folder))
                            .unwrap_or(0);
                        let next_folder = &ring[(pos + 1) % ring.len()];
                        let _ = update_bookmark(
                            &self.cfg.data_dir,
                            &bm.id,
                            Some(&bm.title),
                            Some(&bm.url),
                            Some(next_folder),
                            None,
                        );
                        self.sync_sidebar_ui();
                    }
                }
            }
            "toggle_sidebar_pin" => {
                self.sidebar_pinned = !self.sidebar_pinned;
                self.layout_all();
                self.sync_sidebar_ui();
            }
            "devtools_toggle" => {
                self.devtools_open = !self.devtools_open;
                if self.devtools_open {
                    self.ensure_devtools_view();
                }
                self.layout_all();
                self.sync_sidebar_ui();
            }
            "takeover_toggle" => {
                self.human_takeover = !self.human_takeover;
                broadcast_event(json!({
                    "event": "human_takeover_toggled",
                    "paused": self.human_takeover,
                }));
                self.sync_sidebar_ui();
            }
            "reader_toggle" => {
                if let Some(tab) = self.tabs.get(self.active_idx)
                    && let Some(ref v) = tab.view
                {
                    let shared = self.shared.clone();
                    let proxy = self.proxy.clone();
                    let theme = self.cfg.theme.clone();
                    let font = self.cfg.font_preset.clone();
                    let pack = self.cfg.icon_pack.clone();
                    let _ = v.evaluate_script_with_callback(ZENKO_READER_EXTRACT_JS, move |raw| {
                        let parsed = serde_json::from_str::<ReaderArticle>(&raw)
                            .or_else(|_| {
                                serde_json::from_str::<String>(&raw)
                                    .ok()
                                    .and_then(|inner| serde_json::from_str::<ReaderArticle>(&inner).ok())
                                    .ok_or(())
                            });
                        if let Ok(article) = parsed {
                            let html = render_reader_page_html(&article, &theme, &font, &pack);
                            if let Ok(mut st) = shared.write() {
                                st.reader_html = html;
                            }
                            let _ = proxy.send_event(CrossEvent::OpenUrlInNewTab(
                                ZBROWSER_READER_PAGE_URI.to_string(),
                            ));
                        }
                    });
                }
            }
            "zoom_reset" => {
                if let Some(tab) = self.tabs.get_mut(self.active_idx) {
                    tab.zoom_level = 1.0;
                    if let Some(ref v) = tab.view {
                        let _ = v.zoom(1.0);
                    }
                    self.sync_sidebar_ui();
                }
            }
            _ => {}
        }
    }

    fn handle_internal_op(&mut self, origin: &str, payload: &Value) {
        if !is_trusted_internal_origin(origin) {
            return;
        }
        let op = payload.get("op").and_then(Value::as_str).unwrap_or("");
        match op {
            "open_internal" => {
                if let Some(uri) = payload.get("uri").and_then(Value::as_str) {
                    self.navigate_active(uri);
                }
            }
            "shortcut_upsert" => {
                let id = payload
                    .get("id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty());
                let title = payload.get("title").and_then(Value::as_str).unwrap_or("");
                let url = payload.get("url").and_then(Value::as_str).unwrap_or("");
                let _ = upsert_pinned_shortcut(&self.cfg.data_dir, id, title, url);
                let sc = load_pinned_shortcuts(&self.cfg.data_dir);
                let safe = safe_json_for_script(&json!(sc));
                for tab in &self.tabs {
                    if tab.url.starts_with(ZBROWSER_START_PAGE_URI)
                        && let Some(ref v) = tab.view
                    {
                        let _ = v.evaluate_script(&format!(
                            "if (window.__zenkoSyncShortcuts) window.__zenkoSyncShortcuts({safe});"
                        ));
                    }
                }
            }
            "shortcut_delete" => {
                if let Some(id) = payload.get("id").and_then(Value::as_str) {
                    let _ = delete_pinned_shortcut(&self.cfg.data_dir, id);
                }
            }
            "home_update" => {
                let cfg_path = StandaloneBrowserSettings::default_config_path();
                let mut zcfg = StandaloneBrowserSettings::load_or_default(&cfg_path);
                let bcfg = &mut zcfg.browser;
                let mut eng_changed = false;
                if let Some(s) = payload.get("search_engine").and_then(Value::as_str)
                    && !s.trim().is_empty()
                {
                    let norm = s.trim().to_ascii_lowercase();
                    bcfg.search_engine = norm.clone();
                    if self.cfg.search_engine != norm {
                        self.cfg.search_engine = norm;
                        eng_changed = true;
                    }
                }
                if let Some(home_val) = payload.get("home")
                    && let Ok(h) = serde_json::from_value::<HomePageConfig>(home_val.clone())
                {
                    let clean = h.sanitized();
                    bcfg.home = clean.clone();
                    self.cfg.home_config = clean;
                }
                let _ = save_standalone_browser_settings(&cfg_path, bcfg, &self.cfg.theme);
                self.sync_shared_render_state(Some(bcfg));
                self.sync_open_home_tabs();
                if eng_changed {
                    let safe_eng = safe_json_for_script(&json!(&self.cfg.search_engine));
                    for tab in &self.tabs {
                        if tab.url.starts_with(ZBROWSER_START_PAGE_URI)
                            && let Some(ref v) = tab.view
                        {
                            let _ = v.evaluate_script(&format!(
                                "if (window.__zenkoSyncSearchEngine) window.__zenkoSyncSearchEngine({safe_eng});"
                            ));
                        }
                    }
                }
                let sync_payload = build_settings_state_payload_with_shield(
                    &self.cfg.data_dir,
                    &self.cfg.profile_dir,
                    bcfg,
                    &self.cfg.theme,
                    None,
                    0,
                    None,
                );
                let safe = safe_json_for_script(&sync_payload);
                for tab in &self.tabs {
                    if tab.url.starts_with(ZBROWSER_SETTINGS_PAGE_URI)
                        && let Some(ref v) = tab.view
                    {
                        let _ = v.evaluate_script(&format!(
                            "if (window.__zenkoSyncState) window.__zenkoSyncState({safe});"
                        ));
                    }
                }
            }
            "home_widgets_data_save" => {
                if let Some(data_val) = payload.get("data")
                    && let Ok(parsed) = serde_json::from_value::<HomeWidgetsData>(data_val.clone())
                    && let Ok(saved) = save_home_widgets_data(&self.cfg.data_dir, &parsed)
                {
                    let safe = safe_json_for_script(&json!(&saved));
                    for tab in &self.tabs {
                        if tab.url.starts_with(ZBROWSER_START_PAGE_URI)
                            && let Some(ref v) = tab.view
                        {
                            let _ = v.evaluate_script(&format!(
                                "if (window.__zenkoSyncWidgetData) window.__zenkoSyncWidgetData({safe});"
                            ));
                        }
                    }
                    if payload.get("refetch").and_then(Value::as_bool) == Some(true) {
                        self.trigger_home_feeds_fetch(true);
                    }
                }
            }
            "home_feeds_fetch" => {
                let force = payload.get("force").and_then(Value::as_bool).unwrap_or(false);
                self.trigger_home_feeds_fetch(force);
            }
            "home_weather_geocode" => {
                let query = payload
                    .get("query")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if query.len() >= 2 {
                    let proxy = self.proxy.clone();
                    let _ = std::thread::Builder::new()
                        .name("zenko-geo".into())
                        .spawn(move || {
                            let results = geocode_weather_city(&query);
                            let _ = proxy.send_event(CrossEvent::GeoCitiesReady(results));
                        });
                }
            }
            "settings_save" => {
                let patch = payload.get("patch").unwrap_or(payload);
                let cfg_path = StandaloneBrowserSettings::default_config_path();
                let mut zcfg = StandaloneBrowserSettings::load_or_default(&cfg_path);
                let bcfg = &mut zcfg.browser;
                if let Some(s) = patch.get("search_engine").and_then(Value::as_str) {
                    bcfg.search_engine = s.to_string();
                    self.cfg.search_engine = s.to_string();
                }
                if let Some(s) = patch.get("font_preset").and_then(Value::as_str) {
                    bcfg.font_preset = s.to_string();
                    self.cfg.font_preset = s.to_string();
                }
                if let Some(s) = patch.get("icon_pack").and_then(Value::as_str) {
                    bcfg.icon_pack = s.to_string();
                    self.cfg.icon_pack = s.to_string();
                }
                if let Some(s) = patch.get("theme_preset").and_then(Value::as_str) {
                    bcfg.theme_preset = s.to_string();
                    self.cfg.theme_preset = s.to_string();
                }
                if let Some(s) = patch.get("color_mode").and_then(Value::as_str) {
                    bcfg.color_mode = s.to_string();
                    self.cfg.color_mode = s.to_string();
                }
                if let Some(s) = patch.get("shell_layout").and_then(Value::as_str) {
                    bcfg.shell_layout = s.to_string();
                    self.cfg.shell_layout = s.to_string();
                    self.layout_all();
                }
                if let Some(sbg_val) = patch.get("shell_bg")
                    && let Ok(sbg) = serde_json::from_value::<ShellBackgroundConfig>(sbg_val.clone())
                {
                    let clean = sbg.sanitized();
                    bcfg.shell_bg = clean.clone();
                    self.cfg.shell_bg = clean;
                }
                if let Some(home_val) = patch.get("home")
                    && let Ok(h) = serde_json::from_value::<HomePageConfig>(home_val.clone())
                {
                    let clean = h.sanitized();
                    bcfg.home = clean.clone();
                    self.cfg.home_config = clean;
                }
                if let Some(t_val) = patch.get("theme")
                    && let Ok(th) = serde_json::from_value::<BrowserThemeColors>(t_val.clone())
                {
                    zcfg.browser_theme = th.clone();
                    self.cfg.theme = th;
                }
                if let Some(b) = patch.get("block_trackers").and_then(Value::as_bool) {
                    bcfg.block_trackers = b;
                    self.cfg.block_trackers = b;
                }
                if let Some(b) = patch.get("https_first").and_then(Value::as_bool) {
                    bcfg.https_first = b;
                    self.cfg.https_first = b;
                }
                if let Some(b) = patch.get("strip_tracking_params").and_then(Value::as_bool) {
                    bcfg.strip_tracking_params = b;
                    self.cfg.strip_tracking_params = b;
                }
                if let Some(b) = patch.get("debounce_redirects").and_then(Value::as_bool) {
                    bcfg.debounce_redirects = b;
                    self.cfg.debounce_redirects = b;
                }
                if let Some(p) = patch.get("proxy_url").and_then(Value::as_str)
                    && let Ok(clean_p) = validate_proxy_url(p)
                {
                    bcfg.proxy_url = clean_p.clone();
                    self.cfg.proxy_url = clean_p;
                    self.proxy_cfg = parse_wry_proxy_config(&self.cfg.proxy_url);
                }
                let _ = save_standalone_browser_settings(&cfg_path, bcfg, &self.cfg.theme);
                self.sync_shared_render_state(Some(bcfg));
                self.apply_live_appearance();
                self.sync_open_home_tabs();
                self.trigger_home_feeds_fetch(false);
                self.sync_sidebar_ui();
                let sync_payload = build_settings_state_payload_with_shield(
                    &self.cfg.data_dir,
                    &self.cfg.profile_dir,
                    bcfg,
                    &self.cfg.theme,
                    None,
                    0,
                    Some("Settings saved"),
                );
                let safe = safe_json_for_script(&sync_payload);
                for tab in &self.tabs {
                    if tab.url.starts_with(ZBROWSER_SETTINGS_PAGE_URI)
                        && let Some(ref v) = tab.view
                    {
                        let _ = v.evaluate_script(&format!(
                            "if (window.__zenkoSyncState) window.__zenkoSyncState({safe});"
                        ));
                    }
                }
            }
            "palette_query" => {
                let q = payload.get("query").and_then(Value::as_str).unwrap_or("");
                self.update_palette_results(q);
            }
            "palette_close" => {
                self.palette_open = false;
                self.layout_all();
            }
            "palette_pick" => {
                let idx = payload.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                self.palette_open = false;
                self.layout_all();
                if let Some(item) = self.pending_palette_items.get(idx).cloned() {
                    match item.kind {
                        PaletteItemKind::SwitchTab(tid) => {
                            if let Some(p) = self.tabs.iter().position(|t| t.id == tid) {
                                self.switch_tab_by_index(p);
                            }
                        }
                        PaletteItemKind::OpenUrl(u) | PaletteItemKind::SubmitInput(u) => {
                            self.navigate_active(&u);
                        }
                        PaletteItemKind::RunCommand(cmd) => {
                            let mut dummy = ControlFlow::Wait;
                            match cmd {
                                "new_tab" => {
                                    self.handle_sidebar_op("new_tab", &json!({}), &mut dummy)
                                }
                                "open_settings" => {
                                    self.handle_sidebar_op("open_settings", &json!({}), &mut dummy)
                                }
                                "reader_toggle" => {
                                    self.handle_sidebar_op("reader_toggle", &json!({}), &mut dummy)
                                }
                                "devtools_toggle" => self.handle_sidebar_op(
                                    "devtools_toggle",
                                    &json!({}),
                                    &mut dummy,
                                ),
                                "toggle_sidebar_pin" => self.handle_sidebar_op(
                                    "toggle_sidebar_pin",
                                    &json!({}),
                                    &mut dummy,
                                ),
                                "copy_clean_link" => {
                                    if let Some(tab) = self.tabs.get(self.active_idx) {
                                        let _clean = strip_tracking_params(&tab.url);
                                    }
                                }
                                _ => {}
                            }
                        }
                        PaletteItemKind::SwitchWorkspace(_) => {}
                    }
                }
            }
            "vault_gen_password" => {
                let pw = generate_strong_password(20);
                let safe = safe_json_for_script(&json!({ "password": pw.as_str() }));
                for tab in &self.tabs {
                    if tab.url.starts_with(ZBROWSER_SETTINGS_PAGE_URI)
                        && let Some(ref v) = tab.view
                    {
                        let _ = v.evaluate_script(&format!(
                            "if (window.__zenkoShowGeneratedPassword) window.__zenkoShowGeneratedPassword({safe});"
                        ));
                    }
                }
            }
            "vault_delete_login" => {
                if let Some(id) = payload.get("id").and_then(Value::as_str) {
                    delete_login_meta_file(&self.cfg.data_dir, id);
                    let vault = BrowserVault::open(
                        self.cfg.data_dir.join(ZBROWSER_VAULT_ENC_FILENAME),
                        self.cfg.data_dir.join(ZBROWSER_VAULT_KEY_FILENAME),
                    );
                    let _ = vault.remove(&format!("{ZBROWSER_VAULT_LOGIN_KEY_PREFIX}{id}"));
                }
            }
            "custom_bang_upsert" => {
                let tag = payload.get("tag").and_then(Value::as_str).unwrap_or("");
                let label = payload.get("label").and_then(Value::as_str).unwrap_or("");
                let tpl = payload.get("template").and_then(Value::as_str).unwrap_or("");
                let _ = upsert_custom_bang(&self.cfg.data_dir, tag, label, tpl);
                self.custom_bangs = load_custom_bangs(&self.cfg.data_dir);
            }
            "custom_bang_delete" => {
                if let Some(tag) = payload.get("tag").and_then(Value::as_str) {
                    let _ = delete_custom_bang(&self.cfg.data_dir, tag);
                    self.custom_bangs = load_custom_bangs(&self.cfg.data_dir);
                }
            }
            "pick_image_file" | "pick_font_file" => {
                let target = if op == "pick_font_file" {
                    "font"
                } else {
                    payload
                        .get("target")
                        .and_then(Value::as_str)
                        .unwrap_or("home")
                };
                let safe_t = safe_json_for_script(&json!(target));
                if let Some(tab) = self.tabs.get(self.active_idx)
                    && let Some(ref v) = tab.view
                {
                    let _ = v.evaluate_script(&format!(
                        "if (window.__zenkoTriggerFileFallback) window.__zenkoTriggerFileFallback({safe_t});"
                    ));
                }
            }
            "import_image_data" | "import_image_url" => {
                let target = payload
                    .get("target")
                    .and_then(Value::as_str)
                    .unwrap_or("home");
                let source = payload
                    .get("data_url")
                    .or_else(|| payload.get("url"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let cfg_path = StandaloneBrowserSettings::default_config_path();
                if let Ok(effect) = execute_customize_op(
                    &self.cfg.data_dir,
                    &cfg_path,
                    &json!({ "op": "image_import", "source": source, "target": target }),
                ) {
                    self.apply_customize_effect(effect);
                }
            }
            "import_custom_font"
            | "delete_custom_font"
            | "import_custom_icon_pack"
            | "delete_custom_icon_pack"
            | "import_custom_background"
            | "delete_custom_background"
            | "upsert_custom_widget"
            | "delete_custom_widget" => {
                let mapped_op = match op {
                    "import_custom_font" => "font_import",
                    "delete_custom_font" => "font_delete",
                    "import_custom_icon_pack" => "icon_pack_upsert",
                    "delete_custom_icon_pack" => "icon_pack_delete",
                    "import_custom_background" => "background_upsert",
                    "delete_custom_background" => "background_delete",
                    "upsert_custom_widget" => "widget_upsert",
                    _ => "widget_delete",
                };
                let mut params = payload.clone();
                if let Some(obj) = params.as_object_mut() {
                    obj.insert("op".into(), json!(mapped_op));
                }
                let cfg_path = StandaloneBrowserSettings::default_config_path();
                if let Ok(effect) = execute_customize_op(&self.cfg.data_dir, &cfg_path, &params) {
                    self.apply_customize_effect(effect);
                }
            }
            "bm_create" | "bm_update" | "bm_delete" => {
                let state = build_bookmarks_state_payload(&self.cfg.data_dir, None);
                let safe = safe_json_for_script(&state);
                for tab in &self.tabs {
                    if tab.url.starts_with(ZBROWSER_BOOKMARKS_PAGE_URI)
                        && let Some(ref v) = tab.view
                    {
                        let _ = v.evaluate_script(&format!(
                            "if (window.__zenkoSyncBookmarks) window.__zenkoSyncBookmarks({safe});"
                        ));
                    }
                }
                self.sync_sidebar_ui();
            }
            _ => {}
        }
    }

    fn apply_customize_effect(&mut self, effect: CustomizeApplyEffect) {
        let bcfg = effect.updated_browser.clone();
        self.cfg.search_engine = bcfg.search_engine.clone();
        self.cfg.color_mode = bcfg.color_mode.clone();
        self.cfg.theme_preset = bcfg.theme_preset.clone();
        self.cfg.font_preset = bcfg.font_preset.clone();
        self.cfg.icon_pack = bcfg.icon_pack.clone();
        self.cfg.shell_layout = bcfg.shell_layout.clone();
        self.cfg.compact_mode = bcfg.compact_mode;
        self.cfg.shell_bg = bcfg.shell_bg.clone();
        self.cfg.home_config = bcfg.home.clone();
        if effect.reload_theme {
            self.cfg.theme = effect.updated_theme.clone();
        }
        self.sync_shared_render_state(Some(&bcfg));
        if effect.reload_theme {
            self.apply_live_appearance();
        }
        if effect.reload_shell_layout {
            self.layout_all();
        }
        if effect.reload_studio {
            let studio = load_custom_studio(&self.cfg.data_dir);
            let safe_studio = safe_json_for_script(&json!(&studio));
            for tab in &self.tabs {
                if tab.url.starts_with(ZBROWSER_START_PAGE_URI)
                    && let Some(ref v) = tab.view
                {
                    let _ = v.evaluate_script(&format!(
                        "if (window.__zenkoSyncCustomStudio) window.__zenkoSyncCustomStudio({safe_studio});"
                    ));
                }
            }
        }
        if effect.reload_home {
            self.sync_open_home_tabs();
            self.trigger_home_feeds_fetch(false);
        }
        if let Some((ref wid, ref data)) = effect.widget_data_push {
            let safe_id = safe_json_for_script(&json!(wid));
            let safe_data = safe_json_for_script(data);
            for tab in &self.tabs {
                if tab.url.starts_with(ZBROWSER_START_PAGE_URI)
                    && let Some(ref v) = tab.view
                {
                    let _ = v.evaluate_script(&format!(
                        "if (window.__zenkoUpdateCustomWidgetData) window.__zenkoUpdateCustomWidgetData({safe_id}, {safe_data});"
                    ));
                }
            }
        }
        if effect.reload_shell_bg || effect.reload_shell_layout || effect.reload_theme {
            self.sync_sidebar_ui();
        }
        if effect.reload_settings {
            let sync_payload = build_settings_state_payload_with_shield(
                &self.cfg.data_dir,
                &self.cfg.profile_dir,
                &bcfg,
                &self.cfg.theme,
                None,
                0,
                effect.toast.as_deref(),
            );
            let safe = safe_json_for_script(&sync_payload);
            for tab in &self.tabs {
                if tab.url.starts_with(ZBROWSER_SETTINGS_PAGE_URI)
                    && let Some(ref v) = tab.view
                {
                    let _ = v.evaluate_script(&format!(
                        "if (window.__zenkoSyncState) window.__zenkoSyncState({safe});"
                    ));
                }
            }
        }
    }

    fn handle_rpc(&mut self, req: RpcRequest, control_flow: &mut ControlFlow) {
        let id = req.id;
        match req.method.as_str() {
            "ping" => send_rpc_response(RpcResponse::ok(
                id,
                json!({
                    "pong": true,
                    "backend": current_native_backend_id(),
                    "pid": std::process::id(),
                }),
            )),
            "focus_window" => {
                self.window.set_minimized(false);
                self.window.set_focus();
                send_rpc_response(RpcResponse::ok(id, json!({ "focused": true })));
            }
            "open_url" | "open_tab" | "open_isolated_tab" => {
                let url = req
                    .params
                    .get("url")
                    .and_then(Value::as_str)
                    .unwrap_or(ZBROWSER_START_PAGE_URI);
                match self.open_tab(url, true) {
                    Ok(tid) => send_rpc_response(RpcResponse::ok(
                        id,
                        json!({
                            "id": tid,
                            "index": self.active_idx,
                            "url": self.tabs[self.active_idx].url,
                            "title": self.tabs[self.active_idx].title,
                            "active": true,
                        }),
                    )),
                    Err(e) => send_rpc_response(RpcResponse::err(id, e)),
                }
            }
            "navigate" => {
                let url = req.params.get("url").and_then(Value::as_str).unwrap_or("");
                self.navigate_active(url);
                send_rpc_response(RpcResponse::ok(
                    id,
                    json!({ "url": self.tabs.get(self.active_idx).map(|t| t.url.as_str()).unwrap_or("") }),
                ));
            }
            "tabs" | "list_tabs" => {
                let list: Vec<Value> = self
                    .tabs
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        json!({
                            "id": t.id,
                            "index": i,
                            "title": t.title,
                            "url": t.url,
                            "active": i == self.active_idx,
                            "suspended": t.suspended,
                        })
                    })
                    .collect();
                send_rpc_response(RpcResponse::ok(id, json!({ "tabs": list })));
            }
            "switch_tab" => {
                if let Some(idx) = req.params.get("index").and_then(Value::as_u64) {
                    self.switch_tab_by_index(idx as usize);
                } else if let Some(tid) = req.params.get("tab_id").and_then(Value::as_str)
                    && let Some(pos) = self.tabs.iter().position(|t| t.id == tid)
                {
                    self.switch_tab_by_index(pos);
                }
                send_rpc_response(RpcResponse::ok(id, json!({ "active_idx": self.active_idx })));
            }
            "close_tab" => {
                if let Some(tid) = req.params.get("tab_id").and_then(Value::as_str) {
                    self.close_tab_by_id(tid);
                } else if let Some(tab) = self.tabs.get(self.active_idx) {
                    let tid = tab.id.clone();
                    self.close_tab_by_id(&tid);
                }
                send_rpc_response(RpcResponse::ok(id, json!({ "ok": true })));
            }
            "eval_bridge" | "eval_js" => {
                let expr = req
                    .params
                    .get("expr")
                    .and_then(Value::as_str)
                    .unwrap_or("null");
                if let Some(tab) = self.tabs.get(self.active_idx)
                    && let Some(ref v) = tab.view
                {
                    let res = v.evaluate_script_with_callback(expr, move |raw| {
                        let val =
                            serde_json::from_str::<Value>(&raw).unwrap_or(Value::String(raw));
                        send_rpc_response(RpcResponse::ok(id, val));
                    });
                    if let Err(e) = res {
                        send_rpc_response(RpcResponse::err(id, format!("eval failed: {e}")));
                    }
                } else {
                    send_rpc_response(RpcResponse::err(id, "no active WebView"));
                }
            }
            "suspend_idle_tabs" => {
                let slept = self.suspend_background_tabs();
                send_rpc_response(RpcResponse::ok(id, json!({ "suspended": slept })));
            }
            "trim_memory" => {
                let slept = self.suspend_background_tabs();
                let mut reaped = 0usize;
                if !self.devtools_open && self.devtools_view.take().is_some() {
                    reaped += 1;
                }
                if !self.palette_open && self.palette_view.take().is_some() {
                    reaped += 1;
                }
                send_rpc_response(RpcResponse::ok(
                    id,
                    json!({ "suspended_tabs": slept, "reaped_aux_views": reaped }),
                ));
            }
            "security_status" => {
                let health = sample_system_health();
                send_rpc_response(RpcResponse::ok(
                    id,
                    json!({
                        "backend": current_native_backend_id(),
                        "memory_pressure": health.pressure.as_str(),
                        "power_state": health.power.as_str(),
                        "tab_count": self.tabs.len(),
                        "https_first": self.cfg.https_first,
                        "block_trackers": self.cfg.block_trackers,
                    }),
                ));
            }
            "zoom" => {
                let dir = req
                    .params
                    .get("direction")
                    .and_then(Value::as_str)
                    .unwrap_or("reset");
                if let Some(tab) = self.tabs.get_mut(self.active_idx) {
                    tab.zoom_level = match dir {
                        "in" => step_zoom_level(tab.zoom_level, 1),
                        "out" => step_zoom_level(tab.zoom_level, -1),
                        _ => 1.0,
                    };
                    if let Some(ref v) = tab.view {
                        let _ = v.zoom(tab.zoom_level);
                    }
                    self.sync_sidebar_ui();
                }
                send_rpc_response(RpcResponse::ok(id, json!({ "ok": true })));
            }
            "customize" => {
                let cfg_path = StandaloneBrowserSettings::default_config_path();
                match execute_customize_op(&self.cfg.data_dir, &cfg_path, &req.params) {
                    Ok(effect) => {
                        let resp = effect.response.clone();
                        self.apply_customize_effect(effect);
                        send_rpc_response(RpcResponse::ok(id, resp));
                    }
                    Err(err) => send_rpc_response(RpcResponse::err(id, err)),
                }
            }
            "shutdown" | "close" => {
                send_rpc_response(RpcResponse::ok(id, json!({ "shutdown": true })));
                *control_flow = ControlFlow::Exit;
            }
            other => send_rpc_response(RpcResponse::err(
                id,
                format!("unsupported cross-platform RPC `{other}`"),
            )),
        }
    }
}

/// Runs the native macOS (`WKWebView`) or Windows (`WebView2`) Zenko Browser event loop.
pub fn run_cross_browser(cfg: CrossLaunchConfig) -> Result<(), String> {
    set_stdout_rpc_enabled(!cfg.standalone);
    let _ = std::fs::create_dir_all(&cfg.profile_dir);
    let _ = std::fs::create_dir_all(&cfg.data_dir);
    let _ = std::fs::create_dir_all(&cfg.downloads_dir);

    let level = AdblockLevel::parse(&cfg.adblock_level);
    let (ruleset, cached_lists, custom_rules) =
        build_active_adblock_ruleset_with_options(&cfg.data_dir, level, cfg.cookie_banner_block);
    let compiled = ruleset.compile_webkit_content_blocker_json(
        &cfg.adblock_allowlist,
        ZBROWSER_ADBLOCK_MAX_WEBKIT_RULES,
        cached_lists,
        custom_rules,
    );
    let shield_stats = compiled.stats;
    let adblock = Arc::new(AdblockEngine::from_ruleset(&ruleset, &cfg.adblock_allowlist));
    let shield_script_js = match cfg.block_trackers {
        true => ruleset.compile_shield_script(cfg.youtube_ad_shield, &cfg.adblock_allowlist),
        false => String::new(),
    };
    let farbling_script_js = match cfg.fingerprint_farbling {
        true => compile_farbling_script(generate_session_farble_seed(), &cfg.adblock_allowlist),
        false => String::new(),
    };

    let event_loop = EventLoopBuilder::<CrossEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title(ZBROWSER_APP_NAME)
        .with_inner_size(LogicalSize::new(
            cfg.width.max(320) as f64,
            cfg.height.max(320) as f64,
        ))
        .with_decorations(false)
        .build(&event_loop)
        .map_err(|e| format!("failed creating native window: {e}"))?;

    let initial_bcfg =
        StandaloneBrowserSettings::load_or_default(&StandaloneBrowserSettings::default_config_path())
            .browser;
    let shared = Arc::new(RwLock::new(SharedRenderState {
        data_dir: cfg.data_dir.clone(),
        profile_dir: cfg.profile_dir.clone(),
        browser_cfg: initial_bcfg,
        theme: cfg.theme.clone(),
        search_engine: cfg.search_engine.clone(),
        font_preset: cfg.font_preset.clone(),
        icon_pack: cfg.icon_pack.clone(),
        home_config: cfg.home_config.clone(),
        shield_stats,
        shield_blocked_count: 0,
        reader_html: String::new(),
        sidebar_state: json!({}),
    }));

    let web_ctx = WebContext::new(Some(cfg.profile_dir.clone()));

    let shared_sb = shared.clone();
    let proxy_sb = proxy.clone();
    let sb_url = protocol_url_for_internal(ZBROWSER_SIDEBAR_PAGE_URI);
    let sidebar_view = WebViewBuilder::new()
        .with_bounds(make_rect(
            0.0,
            0.0,
            ZBROWSER_SIDEBAR_WIDTH_PX as f64,
            cfg.height as f64,
        ))
        .with_background_color(theme_bg_rgba(&cfg.theme))
        .with_initialization_script(CROSS_IPC_SHIM_JS)
        .with_custom_protocol("zenko".into(), move |_wid, req| {
            build_zenko_protocol_response(&shared_sb, &req.uri().to_string())
        })
        .with_ipc_handler(move |req| {
            let origin = req.uri().to_string();
            let body = req.into_body();
            let _ = proxy_sb.send_event(CrossEvent::WebMessage { origin, body });
        })
        .with_url(&sb_url)
        .build_as_child(&window)
        .map_err(|e| format!("failed creating sidebar WebView: {e}"))?;

    let ready_payload = json!({
        "ready": true,
        "backend": current_native_backend_id(),
        "standalone": cfg.standalone,
        "pid": std::process::id(),
    });
    if let Some(ref sock) = cfg.ipc_socket_path {
        let proxy_ipc = proxy.clone();
        let _ = start_ipc_socket_server(sock, ready_payload.clone(), move |req| {
            let _ = proxy_ipc.send_event(CrossEvent::Rpc(req));
        });
    }
    if !cfg.standalone {
        crate::ipc::send_stdout_line(&ready_payload);
        let proxy_stdin = proxy.clone();
        let _ = std::thread::Builder::new()
            .name("zenko-stdin-rpc".into())
            .spawn(move || {
                let stdin = std::io::stdin();
                for line in stdin.lock().lines().map_while(Result::ok) {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if let Ok(req) = serde_json::from_str::<RpcRequest>(trimmed) {
                        let _ = proxy_stdin.send_event(CrossEvent::Rpc(req));
                    }
                }
            });
    }

    let proxy_cfg = parse_wry_proxy_config(&cfg.proxy_url);
    let custom_bangs = load_custom_bangs(&cfg.data_dir);
    let workspaces = load_workspace_store(&cfg.data_dir);

    let mut app = CrossApp {
        cfg: cfg.clone(),
        window,
        proxy,
        web_ctx,
        shared,
        adblock,
        shield_script_js,
        farbling_script_js,
        proxy_cfg,
        sidebar_view,
        devtools_view: None,
        palette_view: None,
        tabs: Vec::new(),
        active_idx: 0,
        next_tab_seq: 0,
        sidebar_pinned: true,
        bookmarks_open: false,
        devtools_open: false,
        palette_open: false,
        human_takeover: false,
        downloads_count: 0,
        workspaces,
        custom_bangs,
        pending_palette_items: Vec::new(),
    };

    if cfg.initial_urls.is_empty() {
        app.open_tab(ZBROWSER_START_PAGE_URI, true)?;
    } else {
        for u in &cfg.initial_urls {
            let _ = app.open_tab(u, true);
        }
    }

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                cleanup_bound_socket();
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                app.layout_all();
            }
            Event::UserEvent(ev) => match ev {
                CrossEvent::Rpc(req) => app.handle_rpc(req, control_flow),
                CrossEvent::TitleChanged { tab_id, title } => {
                    if let Some(tab) = app.tabs.iter_mut().find(|t| t.id == tab_id) {
                        tab.title = title;
                        app.sync_sidebar_ui();
                    }
                }
                CrossEvent::PageLoaded { tab_id, url } => {
                    let norm = normalize_internal_uri(&url);
                    if let Some(tab) = app.tabs.iter_mut().find(|t| t.id == tab_id) {
                        tab.url = norm.clone();
                        if app.cfg.save_history
                            && (norm.starts_with("http://") || norm.starts_with("https://"))
                        {
                            let host = extract_url_host(&norm).unwrap_or_else(|| norm.clone());
                            let title = match tab.title.trim().is_empty() {
                                true => host,
                                false => tab.title.clone(),
                            };
                            let _ = record_history_visit(&app.cfg.data_dir, &norm, &title);
                        }
                        app.sync_sidebar_ui();
                    }
                }
                CrossEvent::OpenUrlInNewTab(u) => {
                    let _ = app.open_tab(&u, true);
                }
                CrossEvent::DownloadStarted => {
                    app.downloads_count += 1;
                    app.sync_sidebar_ui();
                }
                CrossEvent::HomeFeedsReady(feeds) => {
                    let safe = safe_json_for_script(&feeds);
                    for tab in &app.tabs {
                        if tab.url.starts_with(ZBROWSER_START_PAGE_URI)
                            && let Some(ref v) = tab.view
                        {
                            let _ = v.evaluate_script(&format!(
                                "if (window.__zenkoSyncHomeFeeds) window.__zenkoSyncHomeFeeds({safe});"
                            ));
                        }
                    }
                }
                CrossEvent::GeoCitiesReady(cities) => {
                    let safe = safe_json_for_script(&json!(cities));
                    for tab in &app.tabs {
                        if tab.url.starts_with(ZBROWSER_START_PAGE_URI)
                            && let Some(ref v) = tab.view
                        {
                            let _ = v.evaluate_script(&format!(
                                "if (window.__zenkoSyncGeoCities) window.__zenkoSyncGeoCities({safe});"
                            ));
                        }
                    }
                }
                CrossEvent::WebMessage { origin, body } => {
                    if let Ok(env) = serde_json::from_str::<Value>(&body) {
                        let channel = env.get("channel").and_then(Value::as_str).unwrap_or("");
                        let payload = env.get("payload").unwrap_or(&Value::Null);
                        match channel {
                            "zenkoSidebar" => {
                                if is_trusted_internal_origin(&origin) {
                                    let op =
                                        payload.get("op").and_then(Value::as_str).unwrap_or("");
                                    app.handle_sidebar_op(op, payload, control_flow);
                                }
                            }
                            "zenkoInternal" => app.handle_internal_op(&origin, payload),
                            "zenkoDevTools" => {
                                if is_trusted_internal_origin(&origin)
                                    && payload.get("op").and_then(Value::as_str) == Some("close")
                                {
                                    app.devtools_open = false;
                                    app.layout_all();
                                    app.sync_sidebar_ui();
                                }
                            }
                            _ => {}
                        }
                    }
                }
            },
            Event::LoopDestroyed => {
                cleanup_bound_socket();
            }
            _ => {}
        }
    });
}
