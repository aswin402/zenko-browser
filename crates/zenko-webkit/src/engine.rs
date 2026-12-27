//! Event-driven GTK3 + WebKit2GTK-4.1 browser engine running on the GTK main thread.
//! Communicates with the parent `zenko-browser` via 1-line NDJSON over stdin/stdout.
//!
//! Architecture highlights:
//! - Offscreen-first headless (`GtkOffscreenWindow`) with zero-state-loss in-place
//!   `set_window_mode` reparenting into a themed GTK3 GUI window (no process restart).
//! - Deterministic zero-LLVM 2D Cairo pipeline + scoped EGL bypass + exact 96 DPI lock.
//! - Native C++ `WebKitUserContentFilterStore` ad/tracker blocking (`--block-trackers`).
//! - Ephemeral `WebKitWebsiteDataManager` + `WebKitWebContext` per `isolated` Space tab.
//! - Authentic `GDK_FOCUS_CHANGE` + `GdkEventKey` / `GdkEventButton` input synthesis.
//! - Zero-reparse lazy bridge eval (trusts `DOCUMENT_START` `WebKitUserScript` instead of
//!   re-sending 120 KB on every RPC) + cross-origin memory recycling.

#![cfg(target_os = "linux")]

use crate::chrome::{
    ChromeExtraCallbacks, ChromeHandles, SidebarBookmarksCallbacks, SidebarEssentialCallbacks,
    SidebarEssentialRenderItem, SidebarTabCallbacks, SidebarTabRenderItem,
    SidebarWorkspaceCallbacks, apply_chrome_icons, apply_devtools_stage_frame,
    apply_gtk_prefer_dark_theme, apply_shell_layout_chrome, apply_sidebar_stage_frame,
    apply_theme_css_full, apply_viewport_stage_geometry, attach_minimal_chrome,
    build_webkit_scrollbar_user_css, compute_devtools_pane_size, decode_shell_image_pixbuf,
    draw_nav_overlay_cairo, draw_shell_animated_bg_cairo, draw_shell_custom_layers_cairo,
    draw_shell_image_bg_cairo, ease_in_out_cubic, ease_out_cubic, focus_url_bar, hide_find_bar,
    hide_glance_bar, hide_palette_bar, hide_shield_bar, hide_sidebar_bm_folder_bar,
    hide_site_perm_bar, hide_vault_prompt, hide_ws_create_bar, is_find_bar_visible,
    is_glance_bar_visible, is_palette_bar_visible, is_shield_bar_visible,
    is_sidebar_bm_folder_bar_visible, is_sidebar_visible, is_site_perm_bar_visible,
    is_vault_bar_visible, make_clean_tab_title, normalize_human_url_input_with_bangs,
    pick_native_file_gtk, refresh_url_autocomplete, set_compact_mode_chrome,
    set_devtools_button_active, set_search_bar_chrome_visibility, set_sidebar_bookmarks_mode,
    set_sidebar_visible, set_widget_name, show_find_bar, show_glance_bar, show_palette_bar,
    show_screenshot_popover, show_shield_bar, show_sidebar_bm_folder_bar, show_site_perm_bar,
    show_vault_prompt, show_ws_create_bar, sidebar_effective_width, sync_sidebar_bookmarks_tree,
    sync_sidebar_essentials, sync_sidebar_tabs, sync_sidebar_workspaces, sync_site_perm_panel,
    update_bookmark_star_with_style, update_download_pill, update_header_progress,
    update_header_title, update_reload_button_loading, update_shield_badge, update_zoom_pill,
};
use crate::history_graph::{build_history_graph_state_payload, render_history_graph_page_html};
use crate::content_filter::{
    append_local_cdn_script, apply_google_fonts_block_rule, build_shield_bundle_cached,
    build_shield_bundle_full, create_filter_store, headless_asset_filter_spec,
    load_or_compile_filter_async, load_or_compile_filter_async_lazy, update_community_filter_lists,
};
use crate::devtools::{
    ZENKO_DEVTOOLS_SNAPSHOT_JS, build_element_at_point_path_js, build_element_picker_promise_js,
    build_highlight_node_js, build_inspect_node_js, build_set_node_style_js,
    render_devtools_page_html,
};
use crate::features::{
    OpenTabSnapshot, PaletteItem, PaletteItemKind, copy_cairo_surface_to_clipboard,
    copy_secret_to_clipboard_with_autoclear, copy_text_to_clipboard, rank_palette_items,
};
use crate::ffi::{
    CAIRO_FORMAT_A1, CAIRO_FORMAT_ARGB32, CAIRO_STATUS_SUCCESS, G_PRIORITY_DEFAULT,
    G_SOURCE_CONTINUE,
    G_SOURCE_REMOVE, GBoolean, GDK_BUTTON_PRESS, GDK_BUTTON1_MASK, GDK_BUTTON2_MASK,
    GDK_BUTTON3_MASK, GDK_CONTROL_MASK, GDK_MOD1_MASK, GDK_SHIFT_MASK, GError,
    GTK_ORIENTATION_HORIZONTAL, GTK_ORIENTATION_VERTICAL, GTK_WINDOW_TOPLEVEL, GdkEventButton,
    GdkEventKey, GdkRGBA, GtkAllocation, WEBKIT_AUTOPLAY_ALLOW_WITHOUT_SOUND,
    WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER,
    WEBKIT_CACHE_MODEL_WEB_BROWSER, WEBKIT_CONTEXT_MENU_ACTION_INSPECT_ELEMENT,
    WEBKIT_COOKIE_PERSISTENT_STORAGE_SQLITE, WEBKIT_COOKIE_POLICY_ACCEPT_NO_THIRD_PARTY,
    WEBKIT_FIND_OPTIONS_CASE_INSENSITIVE, WEBKIT_FIND_OPTIONS_WRAP_AROUND,
    WEBKIT_HARDWARE_ACCELERATION_POLICY_ALWAYS, WEBKIT_HARDWARE_ACCELERATION_POLICY_NEVER,
    WEBKIT_HARDWARE_ACCELERATION_POLICY_ON_DEMAND,
    WEBKIT_LOAD_COMMITTED, WEBKIT_LOAD_FINISHED, WEBKIT_LOAD_REDIRECTED, WEBKIT_LOAD_STARTED,
    WEBKIT_NAVIGATION_TYPE_LINK_CLICKED, WEBKIT_NAVIGATION_TYPE_OTHER,
    WEBKIT_NETWORK_ERROR_CANCELLED, WEBKIT_NETWORK_PROXY_MODE_CUSTOM,
    WEBKIT_NETWORK_PROXY_MODE_DEFAULT, WEBKIT_NETWORK_PROXY_MODE_NO_PROXY,
    WEBKIT_PLUGIN_ERROR_WILL_HANDLE_LOAD, WEBKIT_POLICY_DECISION_TYPE_NAVIGATION_ACTION,
    WEBKIT_POLICY_DECISION_TYPE_NEW_WINDOW_ACTION, WEBKIT_POLICY_ERROR_INTERRUPTED,
    WEBKIT_SCRIPT_DIALOG_ALERT, WEBKIT_SCRIPT_DIALOG_BEFORE_UNLOAD_CONFIRM,
    WEBKIT_SCRIPT_DIALOG_CONFIRM, WEBKIT_SCRIPT_DIALOG_PROMPT, WEBKIT_SNAPSHOT_OPTIONS_NONE,
    WEBKIT_SNAPSHOT_REGION_FULL_DOCUMENT, WEBKIT_SNAPSHOT_REGION_VISIBLE,
    WEBKIT_TLS_ERRORS_POLICY_FAIL, WEBKIT_USER_CONTENT_INJECT_ALL_FRAMES,
    WEBKIT_USER_CONTENT_INJECT_TOP_FRAME, WEBKIT_USER_SCRIPT_INJECT_AT_DOCUMENT_END,
    WEBKIT_USER_SCRIPT_INJECT_AT_DOCUMENT_START,
    WEBKIT_USER_STYLE_LEVEL_USER, WEBKIT_WEBSITE_DATA_MEMORY_CACHE, WebKitApi,
};
use crate::customize::{CustomizeApplyEffect, execute_customize_op};
use crate::home_feeds::{
    cached_shell_bg_remote_path, check_page_links_desktop, fetch_and_cache_shell_bg_remote,
    fetch_enabled_home_feeds, fetch_response_headers_desktop, fetch_robots_txt_desktop,
    geocode_weather_city, import_remote_image_to_asset, materialize_shell_bg_data_url,
    trace_redirect_chain_desktop,
};
use crate::icons::{
    ChromeIcon, IconPackStyle, build_custom_fonts_face_css, icon_inner_svg,
    set_active_custom_icon_pack_override,
};
use crate::input::{
    apply_webkit_focus_state, synthesize_gdk_click, synthesize_gdk_drag, synthesize_gdk_key,
    synthesize_gdk_motion,
};
use crate::internal_pages::{
    build_bookmarks_state_payload, build_settings_state_payload_with_vault,
    render_bookmarks_page_html, render_crash_recovery_html, render_focus_guard_page_html,
    render_load_error_html,
    render_settings_page_html_with_vault, safe_json_for_script,
};
use crate::palette::{
    build_palette_style_sync_js, render_palette_page_html, serialize_palette_items,
};
use crate::protocol::{RpcRequest, RpcResponse, SidecarTab, build_key_dispatch_js};
use crate::reader::{ReaderArticle, ZENKO_READER_EXTRACT_JS, render_reader_page_html};
use crate::start_page::{collect_url_autocomplete_entries, render_start_page_html_with_home};
use base64::Engine;
use libc::{c_char, c_int, c_long, c_uint, c_ulong, c_void};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::ptr;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;
use zenko_browser_core::{
    ActiveTabTimer, AdblockEngine, AdblockLevel, AdblockRuleSet, AdblockStats, AgentAccessPolicy,
    BROWSER_DIR_MODE_OWNER_ONLY, BROWSER_FILE_MODE_OWNER_ONLY, BookmarkBulkAction,
    BookmarkSortMode, BrowserBookmark, BrowserConfig,
    BrowserThemeColors, BrowserVault, ChromeSearchBarConfig, ChromeTabsConfig, ColorBreakdown,
    CustomBang, DownloadRisk, EffectiveMemoryBudget, EnvSecretKind, FocusDecision,
    GoogleFontsMode, HomePageConfig, HomeWidgetsData, NavigationPrivacyOptions, NetworkProxySpec,
    RgbColor, SavedLoginMeta, ShellAnimLayer, ShellBackgroundConfig, SiteCategory,
    SitePermissionsStore, StandaloneBrowserSettings, UriMatchMode, VaultCredentialPolicy,
    WorkspaceStore, CanvasToolAction,
    WEB_STUDIO_A11Y_PROBE_JS, WEB_STUDIO_ASSETS_PROBE_JS, WEB_STUDIO_JSON_PAGE_PROBE_JS,
    WEB_STUDIO_PALETTE_PROBE_JS, WEB_STUDIO_SEO_PROBE_JS, WEB_STUDIO_SEO_PRO_PROBE_JS,
    WEB_STUDIO_TECH_PROBE_JS, ZBROWSER_ANIM_FRAME_MS, ZBROWSER_APP_ID, ZBROWSER_ASSET_URI_PREFIX,
    ZBROWSER_AUX_VIEW_IDLE_REAP_MAX_SAVER_SECS, ZBROWSER_AUX_VIEW_IDLE_REAP_SECS,
    ZBROWSER_BOOKMARKS_FILENAME, ZBROWSER_BOOKMARKS_PAGE_URI, ZBROWSER_BRIDGE_VERSION,
    ZBROWSER_CLIPBOARD_AUTOCLEAR_SECS, ZBROWSER_CLOSED_TABS_MAX, ZBROWSER_CONTAINERS_DIR_NAME,
    ZBROWSER_CRASH_PAGE_URI, ZBROWSER_DEVTOOLS_ANIM_CLOSE_MS, ZBROWSER_DEVTOOLS_ANIM_OPEN_MS,
    ZBROWSER_DEVTOOLS_MIN_PANE_PX, ZBROWSER_DEVTOOLS_MIN_VIEWPORT_PX, ZBROWSER_DEVTOOLS_PAGE_URI,
    ZBROWSER_ERROR_PAGE_URI, ZBROWSER_FOCUS_PAGE_URI, ZBROWSER_HISTORY_FILENAME,
    ZBROWSER_HISTORY_FLUSH_DEBOUNCE_MS, ZBROWSER_HISTORY_PAGE_URI,
    ZBROWSER_HOVER_PRECONNECT_MAX_CACHE, ZBROWSER_IDLE_TAB_POLL_MS, ZBROWSER_INTERNAL_MSG_HANDLER,
    ZBROWSER_INTERNAL_SCHEME, ZBROWSER_LAST_SESSION_FILENAME, ZBROWSER_LOCAL_CDN_SCHEME,
    ZBROWSER_LOCAL_CDN_URI_PREFIX, ZBROWSER_LOCAL_CDN_WEBEXT_BASENAME,
    ZBROWSER_LOGIN_NEVER_FILENAME,
    ZBROWSER_NAV_PROGRESS_FADE_MS, ZBROWSER_NAV_PROGRESS_INITIAL,
    ZBROWSER_NAV_PROGRESS_REDIRECT_FLOOR, ZBROWSER_NAV_PROGRESS_SMOOTH_ALPHA,
    ZBROWSER_NAV_TAB_VEIL_START, ZBROWSER_NAV_TRANSITION_MS, ZBROWSER_PALETTE_FLOAT_WIDTH_PX,
    ZBROWSER_PALETTE_PAGE_URI, ZBROWSER_PRECONNECT_MSG_HANDLER, ZBROWSER_READER_PAGE_URI,
    ZBROWSER_RESIZE_SYNC_TIMEOUT_MS, ZBROWSER_REVERSE_IMAGE_ENGINES, ZBROWSER_SAVED_LOGINS_FILENAME,
    ZBROWSER_SESSION_LOCK_FILENAME, ZBROWSER_SESSION_RESTORE_MAX_TABS, ZBROWSER_SETTINGS_PAGE_URI,
    ZBROWSER_SHIELD_MSG_HANDLER,
    ZBROWSER_SIDEBAR_CLOSE_MS, ZBROWSER_SIDEBAR_HOTEDGE_PX, ZBROWSER_SIDEBAR_HOVER_ENTER_DELAY_MS,
    ZBROWSER_SIDEBAR_HOVER_HIDE_MS, ZBROWSER_SIDEBAR_SYNC_DEBOUNCE_MS,
    ZBROWSER_SIDEBAR_TRANSITION_MS, ZBROWSER_SIDEBAR_WIDTH_PX, ZBROWSER_START_PAGE_URI,
    ZBROWSER_STARTUP_PREFETCH_SHORTCUTS_MAX, ZBROWSER_TAB_MAX_CRASH_RELOADS,
    ZBROWSER_TAB_SWITCH_TRANSITION_MS, ZBROWSER_URL_PREFETCH_DEBOUNCE_MS,
    ZBROWSER_VAULT_ENC_FILENAME, ZBROWSER_VAULT_KEY_FILENAME, ZBROWSER_VAULT_LOGIN_KEY_PREFIX,
    ZBROWSER_VAULT_MSG_HANDLER, ZBROWSER_VAULT_PROMPT_TTL_SECS, ZBROWSER_VIEWPORT_CORNER_RADIUS_PX,
    ZBROWSER_WEB_STUDIO_MAX_ASSETS, ZBROWSER_WEB_STUDIO_PICKED_HISTORY_MAX,
    ZBROWSER_WEBKIT_CROSS_ORIGIN_RECYCLE_PSS_MB, ZBROWSER_WEBKIT_DEFAULT_DPI,
    ZBROWSER_WEBKIT_DEFAULT_USER_AGENT, ZBROWSER_WEBKIT_DISABLE_GPU_ENV,
    ZBROWSER_WEBKIT_DPI_PANGO_SCALE, ZBROWSER_WEBKIT_ENABLE_WEBGL_ENV,
    ZBROWSER_WEBKIT_NAV_COMMIT_MAX_RECHECKS, ZBROWSER_WEBKIT_NAV_COMMIT_RECHECK_MS,
    ZBROWSER_WEBKIT_NAV_COMMIT_SETTLE_MS, ZBROWSER_WEBKIT_NAV_MAX_REDIRECT_RETRIES,
    ZBROWSER_WEBKIT_NAV_SETTLE_MS, ZBROWSER_WEBKIT_RAM_CONSERVATIVE_HEADLESS,
    ZBROWSER_WEBKIT_RAM_LIMIT_MB, ZBROWSER_WEBKIT_RAM_POLL_SECS_HEADLESS,
    ZBROWSER_WEBKIT_RAM_STRICT_HEADLESS, ZBROWSER_WEBKIT_RESPECT_HOST_DPI_ENV,
    ZBROWSER_WEBKIT_SANDBOX_ENV, FULLPAGE_AUTOSCROLL_RESTORE_JS, ZoomMemoryStore,
    add_bookmark_separator, analyze_a11y_signals, analyze_page_assets, analyze_page_palette,
    analyze_seo_signals, analyze_typography_probe, append_vault_audit_event,
    apply_bookmark_bulk_action, apply_bookmark_redirect_fix, asset_mime_for_path,
    build_a11y_tab_order_overlay_js, build_auto_json_viewer_js, build_eyedropper_promise_js,
    build_fullpage_autoscroll_prep_js, build_hover_inspector_toggle_js,
    build_picked_color_popover_js, build_reverse_image_search_url, build_seo_pro_report,
    build_typography_probe_js, build_visbug_toolkit_js, build_vision_simulator_js,
    build_webdev_action_js, canonical_origin, classify_download_filename, clear_all_history,
    compute_effective_memory_budget, create_bookmark_category, current_utc_rfc3339,
    deduplicate_bookmarks, delete_agent_env_handle, delete_bookmark_category, delete_bookmark_item,
    delete_custom_bang, delete_history_domain, delete_history_url, delete_pinned_shortcut,
    detect_idn_spoof, detect_tech_stack,
    detect_tech_stack_v2, diff_json, expand_local_asset_path, export_a11y_markdown,
    extract_url_host, find_browser_search_engine, find_container_preset, find_memory_saver_preset,
    flatten_json_table, generate_json_graph_svg, generate_json_schema, generate_rust_serde_structs,
    generate_typescript_interfaces, infer_json_semantic_hint, json_table_to_csv, query_jsonpath,
    generate_default_strong_password, generate_live_totp, generate_session_farble_seed,
    import_image_asset_from_data_url, import_image_asset_from_local_path,
    is_credential_origin_match, is_domain_in_list, is_local_or_private_host,
    list_agent_env_handles, load_bookmark_categories, load_bookmarks_store, load_custom_bangs,
    load_custom_studio, load_home_widgets_data, load_pinned_shortcuts, load_site_permissions,
    load_vault_credential_policy, load_workspace_store, load_zoom_memory, match_credential_uri,
    parse_bitwarden_json_export, parse_hex_rgb, parse_network_proxy_spec,
    parse_password_csv_export, parse_totp_spec, record_history_visit_with_referrer,
    remove_vault_credential_policy, rename_bookmark_category, resolve_asset_file_path,
    resolve_font_spec, sample_system_health, sanitize_asset_filename, sanitize_bulk_folder_name,
    sanitize_credential_meta_url, sanitize_navigation_url, save_custom_adblock_rules,
    save_home_widgets_data, save_site_permissions, save_standalone_browser_settings,
    save_vault_credential_policy, save_workspace_store, save_zoom_memory, step_zoom_level,
    strip_tracking_params, update_bookmark_item,
    upsert_agent_env_handle, upsert_bookmark_item, upsert_custom_bang, upsert_pinned_shortcut,
    vault_totp_key_for_login, write_owner_only_atomic,
};
use zeroize::Zeroizing;

const ZBROWSER_BRIDGE_JS: &str = include_str!("../../zenko-browser/src/bridge.js");
const ZBROWSER_HUMAN_CORE_JS: &str = zenko_ui::HUMAN_CORE_JS;

/// Governs which JavaScript runtime is injected at `DOCUMENT_START`:
/// - `HumanLightweight`: ~6 KB `TOP_FRAME`-only human browsing core (vault capture, bezel corners,
///   mute, hover preconnect, hidden muted video pause) — zero 216 KB AI bridge parse per page/iframe.
/// - `FullAgent`: full 216 KB `ALL_FRAMES` AI automation bridge, automatically promoted on demand
///   when an AI agent connects and invokes `eval_bridge(__zbrowser...)` or `set_overlay`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BridgeInjectionMode {
    HumanLightweight,
    FullAgent,
}

impl BridgeInjectionMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::HumanLightweight => "human_lightweight",
            Self::FullAgent => "full_agent",
        }
    }
}

pub struct SidecarLaunchConfig {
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
    pub block_images: bool,
    pub block_trackers: bool,
    pub adblock_level: String,
    pub youtube_ad_shield: bool,
    pub adblock_allowlist: Vec<String>,
    pub cookie_banner_block: bool,
    pub strip_tracking_params: bool,
    pub debounce_redirects: bool,
    pub https_first: bool,
    pub fingerprint_farbling: bool,
    pub local_cdn_enabled: bool,
    pub local_cdn_strip_metadata: bool,
    pub google_fonts_mode: String,
    pub compact_mode: bool,
    pub forgetful_domains: Vec<String>,
    pub https_http_allowlist: Vec<String>,
    pub mute_audio: bool,
    pub no_focus_steal: bool,
    pub search_engine: String,
    pub remember_sessions: bool,
    pub save_history: bool,
    pub restore_session: bool,
    pub restore_on_crash: bool,
    pub auto_open_pinned_sites: bool,
    pub glance_trigger: String,
    pub search_bar: ChromeSearchBarConfig,
    pub tabs_ui: ChromeTabsConfig,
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

struct EyedropperPixelBuffer {
    width: usize,
    height: usize,
    rgb: Vec<u8>,
}

impl EyedropperPixelBuffer {
    fn sample(&self, x: f64, y: f64) -> Option<RgbColor> {
        if self.width == 0 || self.height == 0 {
            return None;
        }
        let px = (x.round() as isize).clamp(0, (self.width - 1) as isize) as usize;
        let py = (y.round() as isize).clamp(0, (self.height - 1) as isize) as usize;
        let idx = (py * self.width + px) * 3;
        let slice = self.rgb.get(idx..idx + 3)?;
        Some(RgbColor::new(slice[0], slice[1], slice[2]))
    }
}

struct ContainerRuntime {
    wdm: *mut c_void,
    web_context: *mut c_void,
    ucm: *mut c_void,
    cookie_manager: *mut c_void,
}

struct TabEntry {
    id: String,
    slot_box: *mut c_void,
    view: *mut c_void,
    isolated: bool,
    container_id: String,
    workspace_id: String,
    previous_url: String,
    muted: bool,
    sleeping_url: Option<String>,
    saved_title: String,
    saved_session_state: *mut c_void,
    reader_origin_url: Option<String>,
    last_sanitized_uri: String,
    ephemeral_context: *mut c_void,
    ephemeral_ucm: *mut c_void,
    ephemeral_cookie_manager: *mut c_void,
    last_origin: String,
    last_tab_label: String,
    last_active_at: Instant,
    crash_count: u8,
    last_crash_url: String,
    last_crash_reason: String,
    main_frame_committed: bool,
    is_loading: bool,
    load_progress: f64,
    last_error_url: String,
    last_error_code: i32,
    last_error_msg: String,
    page_bg: Option<(f64, f64, f64)>,
}

/// 60fps native Cairo progress bar & page/tab dissolve overlay animation state.
/// Automatically stops its GLib timer and hides `chrome.nav_overlay` when settled (0% idle CPU).
#[derive(Debug, Clone)]
struct NavOverlayAnim {
    displayed_progress: f64,
    target_progress: f64,
    progress_alpha: f64,
    progress_fading: bool,
    shimmer_phase: f64,
    veil_alpha: f64,
    veil_duration_ms: f64,
    last_tick: Instant,
    timer_id: c_uint,
}

impl NavOverlayAnim {
    fn new() -> Self {
        Self {
            displayed_progress: 0.0,
            target_progress: 0.0,
            progress_alpha: 0.0,
            progress_fading: false,
            shimmer_phase: 0.0,
            veil_alpha: 0.0,
            veil_duration_ms: ZBROWSER_NAV_TRANSITION_MS,
            last_tick: Instant::now(),
            timer_id: 0,
        }
    }

    fn start_loading(&mut self, initial: f64) {
        let clamped = initial.clamp(ZBROWSER_NAV_PROGRESS_INITIAL, 0.92);
        self.progress_fading = false;
        self.target_progress = clamped;
        self.displayed_progress = if self.progress_alpha > 0.1 {
            self.displayed_progress.min(clamped).max(ZBROWSER_NAV_PROGRESS_INITIAL)
        } else {
            ZBROWSER_NAV_PROGRESS_INITIAL * 0.6
        };
        self.progress_alpha = self.progress_alpha.max(0.75);
        self.last_tick = Instant::now();
    }

    fn set_target_progress(&mut self, progress: f64) {
        if self.progress_fading || !progress.is_finite() {
            return;
        }
        let clamped = progress.clamp(ZBROWSER_NAV_PROGRESS_INITIAL, 0.98);
        if clamped > self.target_progress {
            self.target_progress = clamped;
        }
        self.progress_alpha = self.progress_alpha.max(0.9);
    }

    fn finish_loading(&mut self) {
        if self.progress_alpha <= 0.004 && self.displayed_progress <= 0.005 {
            self.target_progress = 0.0;
            self.progress_fading = false;
            return;
        }
        self.target_progress = 1.0;
        self.progress_fading = true;
    }

    fn trigger_veil(&mut self, start_alpha: f64, duration_ms: f64) {
        self.veil_alpha = start_alpha.clamp(0.0, 1.0);
        self.veil_duration_ms = duration_ms.max(80.0);
        self.last_tick = Instant::now();
    }

    fn visual_veil_alpha(&self) -> f64 {
        let t = self.veil_alpha.clamp(0.0, 1.0);
        if t <= 0.004 {
            return 0.0;
        }
        // Cubic ease-out dissolve: begins soft and tapers invisibly to 0.
        1.0 - ease_out_cubic(1.0 - t)
    }

    /// Advances animation state by `dt_ms`. Returns `true` while still animating, `false` when settled.
    fn step(&mut self, dt_ms: f64) -> bool {
        let dt = dt_ms.clamp(1.0, 50.0);
        let frame = dt / 16.67;

        if self.progress_fading {
            let k = 1.0 - 0.52_f64.powf(frame);
            self.displayed_progress += (1.0 - self.displayed_progress) * k;
            if self.displayed_progress >= 0.982 {
                self.displayed_progress = 1.0;
                self.progress_alpha =
                    (self.progress_alpha - dt / ZBROWSER_NAV_PROGRESS_FADE_MS).max(0.0);
            }
            if self.progress_alpha <= 0.004 {
                self.displayed_progress = 0.0;
                self.target_progress = 0.0;
                self.progress_alpha = 0.0;
                self.progress_fading = false;
            }
        } else if self.target_progress > 0.005 {
            self.progress_alpha = (self.progress_alpha + 0.25 * frame).min(1.0);
            let k = 1.0 - (1.0 - ZBROWSER_NAV_PROGRESS_SMOOTH_ALPHA).powf(frame);
            self.displayed_progress += (self.target_progress - self.displayed_progress) * k;
            // Gentle trickle while waiting on slow servers so the bar always feels alive.
            if self.displayed_progress < 0.86 && self.target_progress < 0.86 {
                let trickle = (0.86 - self.displayed_progress) * 0.0075 * frame;
                self.displayed_progress = (self.displayed_progress + trickle).min(0.86);
                self.target_progress = self.target_progress.max(self.displayed_progress);
            }
            self.shimmer_phase = (self.shimmer_phase + 0.022 * frame) % 1.0;
        } else {
            self.progress_alpha = 0.0;
            self.displayed_progress = 0.0;
        }

        if self.veil_alpha > 0.0 {
            self.veil_alpha = (self.veil_alpha - dt / self.veil_duration_ms.max(80.0)).max(0.0);
        }

        self.is_active()
    }

    fn is_active(&self) -> bool {
        self.progress_alpha > 0.004 || self.veil_alpha > 0.004 || self.target_progress > 0.005
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
struct SavedSessionTab {
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    workspace_id: String,
}

struct PendingScriptDialog {
    ptr: *mut c_void,
    dialog_type: String,
    message: String,
    url: String,
}

#[derive(Clone)]
struct TrackedDownload {
    id: String,
    url: String,
    filename: String,
    saved_path: String,
    received_bytes: u64,
    state: String,
}

struct PendingVaultLogin {
    url: String,
    origin: String,
    domain: String,
    username: String,
    password: Zeroizing<String>,
    captured_at: Instant,
}

struct SidebarSlideAnim {
    tick_id: c_uint,
    timeout_id: c_uint,
    start_progress: f64,
    target_progress: f64,
    opening: bool,
    full_width: c_int,
    start_instant: Instant,
    duration_ms: u64,
}

struct PendingSidebarClose {
    generation: u64,
    offset_x: c_int,
    target_view: *mut c_void,
    timeout_id: c_uint,
}

struct SidebarCloseSyncCtx {
    api: WebKitApi,
    generation: u64,
}

struct DevToolsSlideAnim {
    tick_id: c_uint,
    timeout_id: c_uint,
    start_progress: f64,
    target_progress: f64,
    opening: bool,
    pane_size: c_int,
    vp_w: c_int,
    vp_h: c_int,
    start_instant: Instant,
    duration_ms: u64,
}

struct PendingDevToolsClose {
    generation: u64,
    pane_size: c_int,
    vp_w: c_int,
    vp_h: c_int,
    target_view: *mut c_void,
    timeout_id: c_uint,
}

struct DevToolsCloseSyncCtx {
    api: WebKitApi,
    generation: u64,
}

struct EngineState {
    api: WebKitApi,
    gui: bool,
    standalone: bool,
    private_mode: bool,
    full_render_override: bool,
    webgl: bool,
    disable_gpu: bool,
    block_images: bool,
    block_trackers: bool,
    adblock_level: AdblockLevel,
    youtube_ad_shield: bool,
    adblock_allowlist: Vec<String>,
    cookie_banner_block: bool,
    strip_tracking_params: bool,
    debounce_redirects: bool,
    https_first: bool,
    fingerprint_farbling: bool,
    local_cdn_enabled: bool,
    local_cdn_strip_metadata: bool,
    google_fonts_mode: String,
    local_cdn_warmed: HashSet<String>,
    farble_seed: u64,
    compact_mode: bool,
    forgetful_domains: Vec<String>,
    https_http_allowlist: Vec<String>,
    zoom_memory: ZoomMemoryStore,
    custom_bangs: Vec<CustomBang>,
    containers: HashMap<String, ContainerRuntime>,
    glance_view: *mut c_void,
    glance_ephemeral_ctx: *mut c_void,
    glance_ephemeral_ucm: *mut c_void,
    glance_url: String,
    palette_items: Vec<PaletteItem>,
    palette_view: *mut c_void,
    palette_ucm: *mut c_void,
    palette_ready: bool,
    palette_pending_query: Option<String>,
    palette_close_fallback_timer: c_uint,
    palette_opened_at: Option<Instant>,
    palette_closed_at: Option<Instant>,
    palette_last_height: c_int,
    palette_last_shape: Option<PaletteShapeSpec>,
    sidebar_pinned: bool,
    sidebar_hovered: bool,
    sidebar_hover_enter_timer: c_uint,
    sidebar_hover_hide_timer: c_uint,
    sidebar_outside_ticks: u8,
    sidebar_progress: f64,
    sidebar_anim: Option<SidebarSlideAnim>,
    sidebar_close_gen: u64,
    pending_sidebar_close: Option<PendingSidebarClose>,
    stage_width: c_int,
    stage_height: c_int,
    last_stage_geom: (c_int, c_int, c_int),
    stage_sync_idle: c_uint,
    devtools_view: *mut c_void,
    devtools_ucm: *mut c_void,
    devtools_dock_bottom: bool,
    devtools_split_ratio: f64,
    devtools_html_key: String,
    devtools_progress: f64,
    devtools_opacity: f64,
    devtools_anim: Option<DevToolsSlideAnim>,
    devtools_close_gen: u64,
    pending_devtools_close: Option<PendingDevToolsClose>,
    devtools_sync_idle: c_uint,
    last_dt_spacer_geom: (c_int, c_int),
    devtools_closed_at: Option<Instant>,
    pending_inspect_path: Option<String>,
    pending_devtools_tab: Option<String>,
    picked_colors: Vec<ColorBreakdown>,
    eyedropper_snapshot: Option<EyedropperPixelBuffer>,
    hover_inspector_active: bool,
    eyedropper_active: bool,
    pending_bulk_downloads: HashMap<String, PathBuf>,
    proxy_url: String,
    mute_audio: bool,
    no_focus_steal: bool,
    viewport_width: i32,
    viewport_height: i32,
    bridge_mode: BridgeInjectionMode,
    native_zenko_scheme: bool,
    profile_dir: PathBuf,
    data_dir: PathBuf,
    downloads_dir: PathBuf,
    search_engine: String,
    remember_sessions: bool,
    save_history: bool,
    restore_session: bool,
    restore_on_crash: bool,
    auto_open_pinned_sites: bool,
    glance_trigger: String,
    search_bar_cfg: ChromeSearchBarConfig,
    tabs_ui_cfg: ChromeTabsConfig,
    workspaces: WorkspaceStore,
    ws_renaming_id: Option<String>,
    site_permissions: SitePermissionsStore,
    session_checkpoint_dirty: bool,
    recovered_from_crash: bool,
    lazy_session_restore: bool,
    memory_saver_mode: String,
    bfcache_enabled: bool,
    hover_preconnect: bool,
    prefetched_dns_hosts: Vec<String>,
    preconnect_adblock: Option<AdblockEngine>,
    startup_ui_synced: bool,
    debug_logging: bool,
    window: *mut c_void,
    window_destroy_hid: c_ulong,
    notebook: *mut c_void,
    website_data_manager: *mut c_void,
    web_context: *mut c_void,
    cookie_manager: *mut c_void,
    user_content: *mut c_void,
    settings: *mut c_void,
    filter_store: *mut c_void,
    filter_store_dir: Option<PathBuf>,
    filter_store_ephemeral: bool,
    compiled_filter: *mut c_void,
    compiled_filter_id: String,
    shield_script_js: String,
    shield_stats: AdblockStats,
    shield_blocked_count: u64,
    headless_asset_filter: *mut c_void,
    headless_asset_filter_id: String,
    chrome: ChromeHandles,
    last_header_key: String,
    last_sidebar_key: String,
    sidebar_bookmarks_open: bool,
    sidebar_bm_query: String,
    sidebar_bm_expanded: HashSet<String>,
    sidebar_bm_renaming_cat: Option<String>,
    sidebar_bm_sort: BookmarkSortMode,
    sidebar_bm_show_hidden: bool,
    active_tab_timer: ActiveTabTimer,
    font_preset: String,
    icon_pack: String,
    theme_preset: String,
    color_mode: String,
    shell_layout: String,
    shell_bg: ShellBackgroundConfig,
    shell_bg_image_path: Option<PathBuf>,
    shell_bg_pixbuf: *mut c_void,
    shell_custom_layers: Vec<ShellAnimLayer>,
    shell_bg_anim_timer: c_uint,
    shell_bg_anim_start: Instant,
    home_config: HomePageConfig,
    active_bookmarked: bool,
    bookmarked_urls: HashSet<String>,
    sidebar_sync_timer: c_uint,
    pending_history_entries: Vec<(String, String, Option<String>)>,
    history_flush_timer: c_uint,
    url_prefetch_timer: c_uint,
    url_prefetch_candidate: String,
    nav_overlay_anim: NavOverlayAnim,
    theme: BrowserThemeColors,
    overlay_config_json: Option<String>,
    devtools_open: bool,
    tabs: Vec<TabEntry>,
    active_idx: usize,
    next_tab_seq: u64,
    next_dl_seq: u64,
    pending_dialog: Option<PendingScriptDialog>,
    pending_vault_login: Option<PendingVaultLogin>,
    vault: BrowserVault,
    downloads: Vec<TrackedDownload>,
    closed_tabs: Vec<String>,
    webkit_sandbox_active: bool,
    permissions_blocked_count: u64,
    idle_hibernate_timer: c_uint,
}

fn ensure_owner_only_dir(path: &Path) {
    let _ = std::fs::create_dir_all(path);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(
            path,
            std::fs::Permissions::from_mode(BROWSER_DIR_MODE_OWNER_ONLY),
        );
    }
}

/// Probes once at startup whether kernel user-namespace bubblewrap (`bwrap`) sandboxing is
/// usable in this host environment (automatically enabled on desktop Linux, cleanly skipped
/// inside nested CI/container sandboxes where `bwrap` returns `ENOSYS`/`EPERM`).
fn probe_bwrap_sandbox_available() -> bool {
    static PROBED: OnceLock<bool> = OnceLock::new();
    *PROBED.get_or_init(|| {
        if let Ok(raw) = std::env::var(ZBROWSER_WEBKIT_SANDBOX_ENV) {
            let trimmed = raw.trim();
            if trimmed == "0" || trimmed.eq_ignore_ascii_case("false") {
                return false;
            }
            if trimmed == "1" || trimmed.eq_ignore_ascii_case("true") {
                return true;
            }
        }
        std::process::Command::new("bwrap")
            .args(["--ro-bind", "/", "/", "/bin/true"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    })
}

/// Applies strict TLS errors policy (`FAIL`) and optional bubblewrap OS renderer sandboxing
/// onto a `WebKitWebsiteDataManager` + `WebKitWebContext` pair.
unsafe fn harden_webkit_context(
    api: &WebKitApi,
    wdm: *mut c_void,
    ctx: *mut c_void,
    downloads_dir: &Path,
) -> bool {
    unsafe {
        if !wdm.is_null()
            && let Some(set_tls) = api.webkit_website_data_manager_set_tls_errors_policy
        {
            set_tls(wdm, WEBKIT_TLS_ERRORS_POLICY_FAIL);
        }
        if !ctx.is_null()
            && let Some(set_tls) = api.webkit_web_context_set_tls_errors_policy
        {
            set_tls(ctx, WEBKIT_TLS_ERRORS_POLICY_FAIL);
        }
        if !ctx.is_null()
            && let Some(set_spell) = api.webkit_web_context_set_spell_checking_enabled
        {
            // Avoid loading Enchant/Hunspell dictionaries into every WebKitWebProcess.
            set_spell(ctx, 0);
        }
        if !ctx.is_null()
            && probe_bwrap_sandbox_available()
            && let Some(set_sb) = api.webkit_web_context_set_sandbox_enabled
        {
            if let Some(add_path) = api.webkit_web_context_add_path_to_sandbox {
                let c_dl = WebKitApi::cstring(&downloads_dir.to_string_lossy());
                add_path(ctx, c_dl.as_ptr(), 0);
            }
            set_sb(ctx, 1);
            return true;
        }
    }
    false
}

/// Extracts the normalized host component from a `zenko://<host>[/...][?...]` URI without regex.
fn parse_zenko_scheme_host(uri: &str) -> &str {
    uri.trim()
        .strip_prefix("zenko://")
        .unwrap_or("")
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
}

/// Extracts a simple `key=value` query parameter from a `zenko://` URI without regex.
fn parse_zenko_query_param<'a>(uri: &'a str, key: &str) -> Option<&'a str> {
    let query = uri.split_once('?')?.1.split('#').next().unwrap_or("");
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && k == key
            && !v.is_empty()
        {
            return Some(v);
        }
    }
    None
}

/// Non-owning native `zenko://` URI scheme callback (WRY zero-cycle pattern: passes null user_data
/// and borrows thread-local `ENGINE` read-only so `WebKitWebContext` never retains Rust state).
extern "C" fn on_zenko_uri_scheme_request(request: *mut c_void, _user_data: *mut c_void) {
    if request.is_null() {
        return;
    }
    let rendered: Option<(WebKitApi, Vec<u8>, &'static str)> = ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return None;
        };
        let state = borrow.as_ref()?;
        let get_uri = state.api.webkit_uri_scheme_request_get_uri?;
        let uri = unsafe { WebKitApi::cstr_to_string(get_uri(request)) };
        if uri.starts_with(ZBROWSER_ASSET_URI_PREFIX) {
            if let Some(path) = resolve_asset_file_path(&state.data_dir, &uri)
                && let Ok(bytes) = std::fs::read(&path)
            {
                let mime = asset_mime_for_path(&path);
                return Some((state.api, bytes, mime));
            }
            return Some((state.api, Vec::new(), "application/octet-stream"));
        }
        if let Some(bg_path) = uri.strip_prefix("zenko://bg/") {
            let clean_id = bg_path.split(['?', '#']).next().unwrap_or("");
            let js = zenko_ui::home_backgrounds::decompress_background_js(clean_id)
                .unwrap_or_default();
            return Some((state.api, js.into_bytes(), "application/javascript; charset=utf-8"));
        }
        let (html, _) = state.render_internal_page_html(&uri);
        Some((state.api, html.into_bytes(), "text/html; charset=utf-8"))
    });
    let Some((api, raw, content_type)) = rendered else {
        return;
    };
    let (Some(bytes_new), Some(bytes_unref), Some(mem_stream), Some(finish)) = (
        api.g_bytes_new,
        api.g_bytes_unref,
        api.g_memory_input_stream_new_from_bytes,
        api.webkit_uri_scheme_request_finish,
    ) else {
        return;
    };
    let mime = WebKitApi::cstring(content_type);
    unsafe {
        let gbytes = bytes_new(raw.as_ptr() as *const c_void, raw.len());
        if gbytes.is_null() {
            return;
        }
        let stream = mem_stream(gbytes);
        if !stream.is_null() {
            finish(request, stream, raw.len() as i64, mime.as_ptr());
            (api.g_object_unref)(stream);
        }
        bytes_unref(gbytes);
    }
}

/// Registers `zenko://` natively on `web_context` and locks it down as `secure` + `local` via
/// `WebKitSecurityManager` so untrusted web origins can never navigate to, iframe, or fetch it.
unsafe fn register_zenko_uri_scheme(api: &WebKitApi, web_context: *mut c_void) -> bool {
    if web_context.is_null() {
        return false;
    }
    let (Some(reg_scheme), Some(_), Some(_), Some(_), Some(_)) = (
        api.webkit_web_context_register_uri_scheme,
        api.webkit_uri_scheme_request_get_uri,
        api.webkit_uri_scheme_request_finish,
        api.g_bytes_new,
        api.g_memory_input_stream_new_from_bytes,
    ) else {
        return false;
    };
    let scheme_c = WebKitApi::cstring(ZBROWSER_INTERNAL_SCHEME);
    unsafe {
        reg_scheme(
            web_context,
            scheme_c.as_ptr(),
            on_zenko_uri_scheme_request as *const c_void,
            ptr::null_mut(),
            ptr::null(),
        );
        if let Some(get_sm) = api.webkit_web_context_get_security_manager {
            let sm = get_sm(web_context);
            if !sm.is_null() {
                if let Some(as_sec) = api.webkit_security_manager_register_uri_scheme_as_secure {
                    as_sec(sm, scheme_c.as_ptr());
                }
                if let Some(as_loc) = api.webkit_security_manager_register_uri_scheme_as_local {
                    as_loc(sm, scheme_c.as_ptr());
                }
            }
        }
    }
    true
}

struct WebExtInitCtx {
    api: WebKitApi,
    ext_dir: String,
    init_payload: String,
}

fn discover_local_cdn_webext_dir() -> Option<PathBuf> {
    let so = ZBROWSER_LOCAL_CDN_WEBEXT_BASENAME;
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        if dir.join(so).is_file() {
            return Some(dir.to_path_buf());
        }
        for anc in dir.ancestors().take(5) {
            for profile in ["release", "debug"] {
                let cand = anc.join("target").join(profile);
                if cand.join(so).is_file() {
                    return Some(cand);
                }
            }
        }
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let installed = home.join(".local").join("lib").join("zenko-browser");
        if installed.join(so).is_file() {
            return Some(installed);
        }
    }
    None
}

extern "C" fn on_initialize_web_extensions(web_context: *mut c_void, user_data: *mut c_void) {
    if web_context.is_null() || user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const WebExtInitCtx) };
    if let Some(set_dir) = ctx.api.webkit_web_context_set_web_extensions_directory {
        let c_dir = WebKitApi::cstring(&ctx.ext_dir);
        unsafe { set_dir(web_context, c_dir.as_ptr()) };
    }
    if let (Some(set_ud), Some(var_str)) = (
        ctx.api.webkit_web_context_set_web_extensions_initialization_user_data,
        ctx.api.g_variant_new_string,
    ) {
        let c_payload = WebKitApi::cstring(&ctx.init_payload);
        unsafe {
            let var = var_str(c_payload.as_ptr());
            if !var.is_null() {
                set_ud(web_context, var);
            }
        }
    }
}

extern "C" fn on_zenko_cdn_uri_scheme_request(request: *mut c_void, _user_data: *mut c_void) {
    if request.is_null() {
        return;
    }
    let resolved: Option<(WebKitApi, Vec<u8>, &'static str)> = ENGINE.with(|cell| {
        let borrow = cell.try_borrow().ok()?;
        let state = borrow.as_ref()?;
        let get_uri = state.api.webkit_uri_scheme_request_get_uri?;
        let uri = unsafe { WebKitApi::cstr_to_string(get_uri(request)) };
        let key = uri
            .strip_prefix(ZBROWSER_LOCAL_CDN_URI_PREFIX)?
            .split(['?', '#'])
            .next()?
            .trim();
        let path = zenko_browser_core::local_cdn_cache_path(&state.data_dir, key)?;
        let bytes = std::fs::read(&path).ok()?;
        let mime = zenko_browser_core::local_cdn_mime_for_key(key);
        let _ = zenko_browser_core::record_local_cdn_telemetry(
            &state.data_dir,
            1,
            bytes.len() as u64,
            0,
        );
        Some((state.api, bytes, mime))
    });
    let Some((api, raw, content_type)) = resolved else {
        return;
    };
    let (Some(finish), Some(bytes_new), Some(bytes_unref), Some(mem_stream)) = (
        api.webkit_uri_scheme_request_finish,
        api.g_bytes_new,
        api.g_bytes_unref,
        api.g_memory_input_stream_new_from_bytes,
    ) else {
        return;
    };
    let mime = WebKitApi::cstring(content_type);
    unsafe {
        let gbytes = bytes_new(raw.as_ptr() as *const c_void, raw.len());
        if gbytes.is_null() {
            return;
        }
        let stream = mem_stream(gbytes);
        if !stream.is_null() {
            finish(request, stream, raw.len() as i64, mime.as_ptr());
            (api.g_object_unref)(stream);
        }
        bytes_unref(gbytes);
    }
}

/// Registers `zenko-cdn://` (secure + CORS-enabled) and attaches the pure-Rust `libzenko_webext.so`
/// WebExtension with strictly read-only `bwrap` sandbox access to `<data_dir>/localcdn/`.
unsafe fn register_local_cdn_on_context(
    api: &WebKitApi,
    web_context: *mut c_void,
    data_dir: &Path,
    enabled: bool,
    strip_metadata: bool,
    google_fonts_mode: &str,
) {
    if web_context.is_null() {
        return;
    }
    if let Some(reg_scheme) = api.webkit_web_context_register_uri_scheme {
        let scheme_c = WebKitApi::cstring(ZBROWSER_LOCAL_CDN_SCHEME);
        unsafe {
            reg_scheme(
                web_context,
                scheme_c.as_ptr(),
                on_zenko_cdn_uri_scheme_request as *const c_void,
                ptr::null_mut(),
                ptr::null(),
            );
            if let Some(get_sm) = api.webkit_web_context_get_security_manager {
                let sm = get_sm(web_context);
                if !sm.is_null() {
                    if let Some(as_sec) = api.webkit_security_manager_register_uri_scheme_as_secure {
                        as_sec(sm, scheme_c.as_ptr());
                    }
                    if let Some(as_cors) =
                        api.webkit_security_manager_register_uri_scheme_as_cors_enabled
                    {
                        as_cors(sm, scheme_c.as_ptr());
                    }
                }
            }
        }
    }

    let cdn_dir = zenko_browser_core::local_cdn_cache_dir(data_dir);
    let _ = std::fs::create_dir_all(&cdn_dir);
    if let Some(add_sb) = api.webkit_web_context_add_path_to_sandbox {
        let c_cdn = WebKitApi::cstring(&cdn_dir.to_string_lossy());
        unsafe { add_sb(web_context, c_cdn.as_ptr(), 1) };
    }

    if let Some(ext_dir) = discover_local_cdn_webext_dir() {
        if let Some(add_sb) = api.webkit_web_context_add_path_to_sandbox {
            let c_ext = WebKitApi::cstring(&ext_dir.to_string_lossy());
            unsafe { add_sb(web_context, c_ext.as_ptr(), 1) };
        }
        let payload = format!(
            "enabled={}\nstrip={}\ngfonts={}\ndata_dir={}",
            u8::from(enabled),
            u8::from(strip_metadata),
            GoogleFontsMode::from_str_lossy(google_fonts_mode).as_str(),
            data_dir.to_string_lossy()
        );
        let ctx = Box::new(WebExtInitCtx {
            api: *api,
            ext_dir: ext_dir.to_string_lossy().to_string(),
            init_payload: payload,
        });
        let sig = WebKitApi::cstring("initialize-web-extensions");
        unsafe {
            (api.g_signal_connect_data)(
                web_context,
                sig.as_ptr(),
                on_initialize_web_extensions as *const c_void,
                Box::into_raw(ctx) as *mut c_void,
                ptr::null(),
                0,
            );
        }
    }
}

extern "C" fn on_idle_tab_hibernate_tick(_user_data: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return G_SOURCE_CONTINUE;
        };
        let Some(state) = borrow.as_mut() else {
            return G_SOURCE_REMOVE;
        };
        let health = sample_system_health();
        let preset = find_memory_saver_preset(&state.memory_saver_mode);
        let base_aux_grace = aux_view_reap_grace_secs(&state.memory_saver_mode);
        let budget = compute_effective_memory_budget(
            preset.idle_hibernate_secs,
            preset.idle_min_tabs,
            base_aux_grace,
            health.pressure,
            health.power,
        );
        let slept = state.hibernate_idle_background_tabs_with_budget(&budget);
        let reaped =
            state.reap_idle_aux_views_with_grace(budget.aux_reap_grace_secs, budget.force_reap_aux);
        if budget.force_trim && slept == 0 && reaped == 0 {
            state.clear_web_caches();
        }
        if state.gui && !state.private_mode && state.restore_on_crash && state.session_checkpoint_dirty {
            state.save_session_urls();
            state.session_checkpoint_dirty = false;
        }
        G_SOURCE_CONTINUE
    })
}

/// Deferred one-shot post-first-paint startup hook so cold boot presents the window and opens
/// the IPC socket before indexing URL autocomplete, pre-warming the preconnect filter engine,
/// and resolving DNS for the active search engine + top pinned shortcuts.
extern "C" fn on_post_paint_startup_idle(_user_data: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return G_SOURCE_REMOVE;
        };
        let Some(state) = borrow.as_mut() else {
            return G_SOURCE_REMOVE;
        };
        if state.gui && !state.startup_ui_synced {
            state.startup_ui_synced = true;
            state.refresh_autocomplete();
            state.sync_sidebar_bookmarks_tree_ui();
            if state.hover_preconnect {
                if state.block_trackers && state.preconnect_adblock.is_none() {
                    state.preconnect_adblock = Some(AdblockEngine::from_ruleset(
                        &AdblockRuleSet::with_builtins(state.adblock_level),
                        &state.adblock_allowlist,
                    ));
                }
                let eng = find_browser_search_engine(&state.search_engine);
                state.prefetch_dns_for_url(eng.home_url);
                let shortcuts = load_pinned_shortcuts(&state.data_dir);
                for sc in shortcuts
                    .iter()
                    .take(ZBROWSER_STARTUP_PREFETCH_SHORTCUTS_MAX)
                {
                    state.prefetch_dns_for_url(&sc.url);
                }
            }
        }
        G_SOURCE_REMOVE
    })
}

/// Pure decision predicate gating `decide-policy` top-level URL rewrites (`ignore` + `load_uri`).
///
/// WebKit2GTK fires `decide-policy` for BOTH main-frame and subframe (`<iframe>`) loads.
/// Calling `webkit_web_view_load_uri(view, ...)` on an iframe load would abort the parent page
/// and clobber the entire tab with the iframe's URL. Subframes cannot exist prior to main-frame
/// commit (`main_frame_committed == false`), and explicit user gestures targeting the top frame
/// are always top-level navigations.
fn should_rewrite_navigation_policy(
    nav_type: c_int,
    is_user_gesture: bool,
    is_redirect: bool,
    frame_name: &str,
    main_frame_committed: bool,
) -> bool {
    let targets_top = frame_name.is_empty()
        || frame_name.eq_ignore_ascii_case("_top")
        || frame_name.eq_ignore_ascii_case("_self");
    if !targets_top {
        return false;
    }
    if nav_type == WEBKIT_NAVIGATION_TYPE_LINK_CLICKED && is_user_gesture {
        return true;
    }
    !main_frame_committed && (is_redirect || nav_type == WEBKIT_NAVIGATION_TYPE_OTHER)
}

/// Returns `true` when a `load-failed` error represents an intentional cancellation or policy
/// handoff (redirect, user stop, sanitizer rewrite, download) rather than a real transport error.
fn is_cancelled_load_error(code: i32, msg_lower: &str) -> bool {
    matches!(
        code,
        WEBKIT_POLICY_ERROR_INTERRUPTED
            | WEBKIT_PLUGIN_ERROR_WILL_HANDLE_LOAD
            | WEBKIT_NETWORK_ERROR_CANCELLED
    ) || msg_lower.contains("cancelled")
        || msg_lower.contains("interrupted by policy")
}

/// Normalizes host POSIX locale (e.g. `en_US.UTF-8` -> `["en-US", "en"]`) for WebKit's
/// `Accept-Language` negotiation so multi-region CDNs skip locale redirect hops.
fn detect_preferred_languages_from_raw(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("C") || trimmed.starts_with("POSIX") {
        return vec!["en-US".to_string(), "en".to_string()];
    }
    let clean = trimmed
        .split(['.', '@'])
        .next()
        .unwrap_or("")
        .replace('_', "-");
    if clean.len() < 2 || !clean.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return vec!["en-US".to_string(), "en".to_string()];
    }
    let mut out = vec![clean.clone()];
    if let Some((base, _)) = clean.split_once('-')
        && base.len() >= 2
        && !out.iter().any(|x| x.eq_ignore_ascii_case(base))
    {
        out.push(base.to_ascii_lowercase());
    }
    if !out.iter().any(|x| x.eq_ignore_ascii_case("en")) {
        out.push("en".to_string());
    }
    out
}

unsafe fn apply_preferred_languages(api: &WebKitApi, web_context: *mut c_void) {
    if web_context.is_null() {
        return;
    }
    let Some(set_langs) = api.webkit_web_context_set_preferred_languages else {
        return;
    };
    let raw = std::env::var("LC_ALL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("LANG").ok())
        .unwrap_or_default();
    let langs = detect_preferred_languages_from_raw(&raw);
    let c_langs: Vec<std::ffi::CString> = langs.iter().map(|s| WebKitApi::cstring(s)).collect();
    let mut ptrs: Vec<*const c_char> = c_langs.iter().map(|c| c.as_ptr()).collect();
    ptrs.push(ptr::null());
    unsafe { set_langs(web_context, ptrs.as_ptr()) };
}

fn load_bookmarked_url_set(data_dir: &Path) -> HashSet<String> {
    load_bookmarks_store(data_dir)
        .into_iter()
        .map(|b| b.url.trim().to_ascii_lowercase())
        .filter(|u| !u.is_empty())
        .collect()
}

extern "C" fn on_nav_overlay_draw(
    widget: *mut c_void,
    cr: *mut c_void,
    _user: *mut c_void,
) -> GBoolean {
    if widget.is_null() || cr.is_null() {
        return 0;
    }
    ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(state) = borrow.as_ref() else {
            return;
        };
        if !state.gui || !state.nav_overlay_anim.is_active() {
            return;
        }
        let mut alloc = GtkAllocation {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
        if let Some(get_alloc) = state.api.gtk_widget_get_allocation {
            unsafe { get_alloc(widget, &mut alloc) };
        }
        if alloc.width <= 1 || alloc.height <= 1 {
            return;
        }
        let page_bg = state
            .tabs
            .get(state.active_idx)
            .and_then(|t| t.page_bg)
            .map(|(r, g, b)| {
                (
                    (r.clamp(0.0, 1.0) * 255.0).round() as u8,
                    (g.clamp(0.0, 1.0) * 255.0).round() as u8,
                    (b.clamp(0.0, 1.0) * 255.0).round() as u8,
                )
            });
        draw_nav_overlay_cairo(
            &state.api,
            cr,
            f64::from(alloc.width),
            f64::from(alloc.height),
            &state.theme,
            page_bg,
            state.nav_overlay_anim.displayed_progress,
            state.nav_overlay_anim.progress_alpha,
            state.nav_overlay_anim.shimmer_phase,
            state.nav_overlay_anim.visual_veil_alpha(),
        );
    });
    0
}

extern "C" fn on_nav_overlay_tick(_user: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return G_SOURCE_CONTINUE;
        };
        let Some(state) = borrow.as_mut() else {
            return G_SOURCE_REMOVE;
        };
        let now = Instant::now();
        let dt_ms = now
            .duration_since(state.nav_overlay_anim.last_tick)
            .as_secs_f64()
            * 1000.0;
        state.nav_overlay_anim.last_tick = now;
        let still_active = state.nav_overlay_anim.step(dt_ms);
        if !state.chrome.nav_overlay.is_null() {
            if still_active {
                if let Some(qdraw) = state.api.gtk_widget_queue_draw {
                    unsafe { qdraw(state.chrome.nav_overlay) };
                }
            } else if let Some(hide_fn) = state.api.gtk_widget_hide {
                unsafe { hide_fn(state.chrome.nav_overlay) };
            }
        }
        if !still_active {
            state.nav_overlay_anim.timer_id = 0;
            return G_SOURCE_REMOVE;
        }
        G_SOURCE_CONTINUE
    })
}

extern "C" fn on_sidebar_tabs_sync_timer(_user: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return G_SOURCE_REMOVE;
        };
        let Some(state) = borrow.as_mut() else {
            return G_SOURCE_REMOVE;
        };
        state.sidebar_sync_timer = 0;
        state.sync_sidebar_tabs_ui();
        G_SOURCE_REMOVE
    })
}

extern "C" fn on_autocomplete_ready_idle(user_data: *mut c_void) -> GBoolean {
    if user_data.is_null() {
        return G_SOURCE_REMOVE;
    }
    let items = unsafe { *Box::from_raw(user_data as *mut Vec<String>) };
    ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(state) = borrow.as_ref() else {
            return;
        };
        if state.gui && !state.chrome.url_completion_store.is_null() {
            refresh_url_autocomplete(&state.api, &state.chrome, &items);
        }
    });
    G_SOURCE_REMOVE
}

extern "C" fn on_history_flush_timer(_user: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return G_SOURCE_REMOVE;
        };
        let Some(state) = borrow.as_mut() else {
            return G_SOURCE_REMOVE;
        };
        state.history_flush_timer = 0;
        if state.pending_history_entries.is_empty() {
            return G_SOURCE_REMOVE;
        }
        let batch = std::mem::take(&mut state.pending_history_entries);
        let data_dir = state.data_dir.clone();
        let standalone = state.standalone;
        let save_history = state.save_history;
        let private_mode = state.private_mode;
        let idle_add = state.api.g_idle_add;
        let want_ac = state.gui && !state.chrome.url_completion_store.is_null();
        std::thread::spawn(move || {
            let mut wrote = false;
            for (url, title, referrer) in batch {
                if record_standalone_history_if_allowed(
                    &data_dir,
                    &url,
                    &title,
                    referrer.as_deref(),
                    standalone,
                    save_history,
                    private_mode,
                    false,
                ) {
                    wrote = true;
                }
            }
            if wrote && want_ac {
                let entries = collect_url_autocomplete_entries(&data_dir);
                let ptr = Box::into_raw(Box::new(entries)) as *mut c_void;
                unsafe { idle_add(on_autocomplete_ready_idle, ptr) };
            }
        });
        G_SOURCE_REMOVE
    })
}

extern "C" fn on_url_entry_changed(entry: *mut c_void, _user: *mut c_void) {
    if entry.is_null() {
        return;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.gui || !state.hover_preconnect {
            return;
        }
        let focused = state
            .api
            .gtk_widget_has_focus
            .map(|f| unsafe { f(entry) != 0 })
            .unwrap_or(false);
        if !focused {
            return;
        }
        let Some(get_txt) = state.api.gtk_entry_get_text else {
            return;
        };
        let raw = unsafe { WebKitApi::cstr_to_string(get_txt(entry)) };
        let trimmed = raw.trim();
        if trimmed.len() < 3 || trimmed.starts_with('@') || trimmed.starts_with('>') {
            return;
        }
        state.url_prefetch_candidate = trimmed.to_string();
        if state.url_prefetch_timer != 0 {
            unsafe { (state.api.g_source_remove)(state.url_prefetch_timer) };
            state.url_prefetch_timer = 0;
        }
        state.url_prefetch_timer = unsafe {
            (state.api.g_timeout_add_full)(
                G_PRIORITY_DEFAULT,
                ZBROWSER_URL_PREFETCH_DEBOUNCE_MS,
                on_url_prefetch_timer,
                ptr::null_mut(),
                None,
            )
        };
    });
}

extern "C" fn on_url_prefetch_timer(_user: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return G_SOURCE_REMOVE;
        };
        let Some(state) = borrow.as_mut() else {
            return G_SOURCE_REMOVE;
        };
        state.url_prefetch_timer = 0;
        let raw = std::mem::take(&mut state.url_prefetch_candidate);
        if raw.len() < 3 {
            return G_SOURCE_REMOVE;
        }
        if let Some(resolved) =
            normalize_human_url_input_with_bangs(&raw, &state.search_engine, &state.custom_bangs)
        {
            state.prefetch_dns_for_url(&resolved);
        }
        G_SOURCE_REMOVE
    })
}

extern "C" fn on_deferred_load_error_page(user_data: *mut c_void) -> GBoolean {
    if user_data.is_null() {
        return G_SOURCE_REMOVE;
    }
    let tab_id = unsafe { *Box::from_raw(user_data as *mut String) };
    ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(state) = borrow.as_ref() else {
            return;
        };
        if !state.gui {
            return;
        }
        let Some(tab) = state.tabs.iter().find(|t| t.id == tab_id) else {
            return;
        };
        if tab.view.is_null() || tab.is_loading || tab.last_error_url.is_empty() {
            return;
        }
        let err_uri = format!("{ZBROWSER_ERROR_PAGE_URI}?tab={}", tab.id);
        if state.native_zenko_scheme {
            let c_uri = WebKitApi::cstring(&err_uri);
            unsafe { (state.api.webkit_web_view_load_uri)(tab.view, c_uri.as_ptr()) };
        } else if let Some(load_html) = state.api.webkit_web_view_load_html {
            let html = render_load_error_html(
                &tab.last_error_url,
                tab.last_error_code,
                &tab.last_error_msg,
                &state.theme,
                &state.font_preset,
            );
            let c_html = WebKitApi::cstring(&html);
            let c_base = WebKitApi::cstring(ZBROWSER_ERROR_PAGE_URI);
            unsafe { load_html(tab.view, c_html.as_ptr(), c_base.as_ptr()) };
        }
    });
    G_SOURCE_REMOVE
}

/// Runs before WebKit's default error handler (`flags = 0`) and returns `0` (`FALSE`) so any
/// attached RPC `NavWaiter` still receives crisp transport errors, while scheduling our themed
/// 60/30/10 `zenko://error` page on the next idle tick before WebKit paints its plain fallback.
extern "C" fn on_view_load_failed(
    view: *mut c_void,
    _load_event: c_int,
    failing_uri: *const c_char,
    error: *mut GError,
    _user: *mut c_void,
) -> GBoolean {
    if view.is_null() {
        return 0;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return 0;
        };
        let Some(state) = borrow.as_mut() else {
            return 0;
        };
        let (code, msg) = if error.is_null() {
            (0, String::new())
        } else {
            unsafe { ((*error).code, WebKitApi::cstr_to_string((*error).message)) }
        };
        let msg_lower = msg.to_ascii_lowercase();
        if is_cancelled_load_error(code, &msg_lower) {
            return 0;
        }
        let uri = unsafe { WebKitApi::cstr_to_string(failing_uri) };
        if let Some(tab) = state.tabs.iter_mut().find(|t| t.view == view) {
            tab.is_loading = false;
            tab.load_progress = 0.0;
        }
        if !state.gui {
            return 0;
        }
        state.schedule_sidebar_tabs_sync();
        if state.active_view() == Some(view) {
            state.finish_nav_progress();
            update_header_progress(&state.api, &state.chrome, 0.0);
            update_reload_button_loading(
                &state.api,
                &state.chrome,
                &state.theme,
                &state.icon_pack,
                false,
            );
        }
        if !(uri.starts_with("http://") || uri.starts_with("https://")) {
            return 0;
        }
        let Some(tab_idx) = state.tabs.iter().position(|t| t.view == view) else {
            return 0;
        };
        state.tabs[tab_idx].last_error_url = uri;
        state.tabs[tab_idx].last_error_code = code;
        state.tabs[tab_idx].last_error_msg = msg;
        let tab_id = Box::new(state.tabs[tab_idx].id.clone());
        unsafe {
            (state.api.g_idle_add)(
                on_deferred_load_error_page,
                Box::into_raw(tab_id) as *mut c_void,
            );
        }
        0
    })
}

fn send_json_line(val: &Value) {
    crate::ipc::send_stdout_line(val);
}

fn send_json_event(val: Value) {
    crate::ipc::broadcast_event(val);
}

fn send_response(resp: RpcResponse) {
    crate::ipc::send_rpc_response(resp);
}

thread_local! {
    static ENGINE: RefCell<Option<EngineState>> = const { RefCell::new(None) };
}

fn env_flag_enabled(name: &str) -> bool {
    std::env::var(name)
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Returns `true` when GTK is initialized against an X11 / XWayland display where
/// `GtkOffscreenWindow` supports WebKit2GTK 2.52+ compositing without GL context aborts.
fn is_x11_gdk_backend() -> bool {
    std::env::var("GDK_BACKEND")
        .map(|v| v.trim().eq_ignore_ascii_case("x11"))
        .unwrap_or_else(|_| {
            std::env::var_os("WAYLAND_DISPLAY").is_none()
                && std::env::var_os("DISPLAY").is_some()
        })
}

/// Extracts `scheme://authority` origin from an HTTP(S) URL without regex.
fn extract_http_origin(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let (scheme, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        ("https://", r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        ("http://", r)
    } else {
        return None;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    (!authority.is_empty()).then(|| format!("{scheme}{}", authority.to_ascii_lowercase()))
}

/// Measures aggregate PSS (MiB) across `zenko-webkit` and its direct WebKit child processes
/// using `/proc/<pid>/task/*/children` (reads ~3–6 files in <0.2ms instead of scanning every OS PID).
fn measure_self_tree_pss_mb() -> u64 {
    let root_pid = std::process::id();
    let mut queue = std::collections::VecDeque::from([root_pid]);
    let mut visited = std::collections::HashSet::new();
    let mut total_kb: u64 = 0;
    while let Some(pid) = queue.pop_front() {
        if !visited.insert(pid) {
            continue;
        }
        if let Ok(rollup) = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")) {
            for line in rollup.lines() {
                if let Some(rest) = line.strip_prefix("Pss:") {
                    if let Some(kb) = rest
                        .split_whitespace()
                        .next()
                        .and_then(|s| s.parse::<u64>().ok())
                    {
                        total_kb = total_kb.saturating_add(kb);
                    }
                    break;
                }
            }
        }
        if let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) {
            for task_ent in tasks.flatten() {
                let children_path = task_ent.path().join("children");
                if let Ok(raw) = std::fs::read_to_string(&children_path) {
                    for tok in raw.split_whitespace() {
                        if let Ok(child_pid) = tok.parse::<u32>()
                            && !visited.contains(&child_pid)
                        {
                            queue.push_back(child_pid);
                        }
                    }
                }
            }
        }
    }
    total_kb / 1024
}

fn toggle_active_tab_bookmark(state: &mut EngineState) {
    let Some(view) = state.active_view() else {
        return;
    };
    let (url, title) = state.tab_url_and_title(view);
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return;
    }
    let path = state.data_dir.join(ZBROWSER_BOOKMARKS_FILENAME);
    let mut list: Vec<BrowserBookmark> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let now_bookmarked = if let Some(pos) = list.iter().position(|b| b.url.eq_ignore_ascii_case(trimmed)) {
        list.remove(pos);
        false
    } else {
        let clean_title = match title.trim().is_empty() {
            true => make_clean_tab_title("", trimmed),
            false => title.trim().to_string(),
        };
        list.insert(
            0,
            BrowserBookmark::new_link(
                format!("bm_{}", zenko_browser_core::new_id()),
                clean_title,
                trimmed.to_string(),
                String::new(),
                Vec::new(),
                format!(
                    "{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0)
                ),
            ),
        );
        true
    };
    if std::fs::create_dir_all(&state.data_dir).is_ok()
        && let Ok(bytes) = serde_json::to_vec_pretty(&list)
    {
        let _ = write_owner_only_atomic(&path, &bytes);
    }
    state.reload_bookmarked_urls_cache();
    state.active_bookmarked = now_bookmarked;
    update_bookmark_star_with_style(
        &state.api,
        &state.chrome,
        &state.theme,
        &state.icon_pack,
        now_bookmarked,
    );
    state.refresh_autocomplete();
    state.sync_sidebar_bookmarks_tree_ui();
    send_json_event(json!({
        "event": "bookmark_toggled",
        "bookmarked": now_bookmarked,
        "url": trimmed,
        "title": title,
    }));
}

fn on_chrome_find_change(query: &str) {
    ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(state) = borrow.as_ref() else {
            return;
        };
        state.run_find_query(query);
    });
}

fn format_download_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", (bytes as f64) / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{} KB", bytes / 1024)
    } else {
        format!("{bytes} B")
    }
}

fn on_chrome_nav_action(action: &'static str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        match action {
            "toggle_sidebar" | "toggle_sidebar_pin" => {
                state.toggle_sidebar_pin();
                return;
            }
            "focus_url" => {
                state.reveal_sidebar_and_focus_url();
                return;
            }
            "devtools" => {
                state.toggle_devtools(None);
                return;
            }
            "hover_inspector" => {
                state.toggle_hover_inspector();
                return;
            }
            "pixel_eyedropper" => {
                state.toggle_pixel_eyedropper();
                return;
            }
            "studio_tech" => {
                state.open_devtools_on_tab("tech");
                return;
            }
            "studio_seo" => {
                state.open_devtools_on_tab("seo");
                return;
            }
            "studio_palette" => {
                state.open_devtools_on_tab("palette");
                return;
            }
            "studio_assets" => {
                state.open_devtools_on_tab("assets");
                return;
            }
            "takeover_sync" => {
                apply_chrome_icons(
                    &state.api,
                    &state.chrome,
                    &state.theme,
                    &state.icon_pack,
                    state.active_bookmarked,
                    state.sidebar_bookmarks_open,
                    state.sidebar_pinned,
                );
                set_devtools_button_active(
                    &state.api,
                    &state.chrome,
                    &state.theme,
                    &state.icon_pack,
                    state.devtools_open,
                );
                return;
            }
            "home" => {
                state.load_start_page_on_active();
                return;
            }
            "toggle_bookmarks_panel" => {
                state.toggle_sidebar_bookmarks_panel();
                return;
            }
            "close_bookmarks_panel" => {
                state.set_sidebar_bookmarks_open(false);
                return;
            }
            "bm_add_current" => {
                state.bookmark_active_tab_into_category("");
                return;
            }
            "bm_add_separator" => {
                let _ = add_bookmark_separator(&state.data_dir, "", None);
                state.sidebar_bm_expanded.insert(String::new());
                state.sync_sidebar_bookmarks_tree_ui();
                return;
            }
            "bm_cycle_sort" => {
                state.sidebar_bm_sort = state.sidebar_bm_sort.next();
                state.sync_sidebar_bookmarks_tree_ui();
                return;
            }
            "bm_toggle_hidden_view" => {
                state.sidebar_bm_show_hidden = !state.sidebar_bm_show_hidden;
                state.sync_sidebar_bookmarks_tree_ui();
                return;
            }
            "bm_check_links" => {
                let _ = deduplicate_bookmarks(&state.data_dir);
                let data_dir = state.data_dir.clone();
                let api = state.api;
                std::thread::spawn(move || {
                    let _ = crate::home_feeds::check_bookmarks_health_desktop(&data_dir);
                    unsafe {
                        (api.g_idle_add)(on_sidebar_bm_health_refresh_idle, ptr::null_mut());
                    }
                });
                state.sync_sidebar_bookmarks_tree_ui();
                return;
            }
            "bm_new_folder" => {
                if is_sidebar_bm_folder_bar_visible(&state.api, &state.chrome)
                    && state.sidebar_bm_renaming_cat.is_none()
                {
                    hide_sidebar_bm_folder_bar(&state.api, &state.chrome);
                } else {
                    state.sidebar_bm_renaming_cat = None;
                    show_sidebar_bm_folder_bar(
                        &state.api,
                        &state.chrome,
                        "",
                        "New category name...",
                        "Add",
                    );
                }
                return;
            }
            "bm_folder_cancel" => {
                state.sidebar_bm_renaming_cat = None;
                hide_sidebar_bm_folder_bar(&state.api, &state.chrome);
                return;
            }
            "open_bookmarks" => {
                state.set_sidebar_bookmarks_open(true);
                return;
            }
            "open_settings" => {
                state.open_internal_page(ZBROWSER_SETTINGS_PAGE_URI);
                return;
            }
            "open_history" => {
                state.open_internal_page(ZBROWSER_HISTORY_PAGE_URI);
                return;
            }
            "ws_create_cancel" => {
                state.ws_renaming_id = None;
                hide_ws_create_bar(&state.api, &state.chrome);
                return;
            }
            "site_settings_popover" => {
                if is_site_perm_bar_visible(&state.api, &state.chrome) {
                    hide_site_perm_bar(&state.api, &state.chrome);
                } else {
                    hide_shield_bar(&state.api, &state.chrome);
                    state.open_site_perm_bar();
                }
                return;
            }
            "site_perm_close" => {
                hide_site_perm_bar(&state.api, &state.chrome);
                return;
            }
            "site_perm_pin" => {
                if let Some(id) = state.tabs.get(state.active_idx).map(|t| t.id.clone()) {
                    state.toggle_pin_essential_by_tab_id(&id);
                    if is_site_perm_bar_visible(&state.api, &state.chrome) {
                        state.open_site_perm_bar();
                    }
                }
                return;
            }
            "site_perm_clear_data" => {
                let host = state
                    .active_view()
                    .and_then(|v| extract_url_host(&state.tab_url_and_title(v).0))
                    .unwrap_or_default();
                if !host.is_empty() {
                    state.site_permissions.clear_host(&host);
                    let _ = save_site_permissions(&state.data_dir, &state.site_permissions);
                    state.clear_web_caches();
                    update_download_pill(
                        &state.api,
                        &state.chrome,
                        Some(&format!("✓ Cleared site cache & permissions for {host}")),
                    );
                    state.open_site_perm_bar();
                }
                return;
            }
            "site_perm_cycle_camera"
            | "site_perm_cycle_microphone"
            | "site_perm_cycle_location"
            | "site_perm_cycle_notifications"
            | "site_perm_cycle_clipboard"
            | "site_perm_cycle_autoplay" => {
                let perm_key = action.trim_start_matches("site_perm_cycle_");
                let host = state
                    .active_view()
                    .and_then(|v| extract_url_host(&state.tab_url_and_title(v).0))
                    .unwrap_or_default();
                if !host.is_empty() {
                    let next = state.site_permissions.cycle(&host, perm_key);
                    let _ = save_site_permissions(&state.data_dir, &state.site_permissions);
                    state.open_site_perm_bar();
                    update_download_pill(
                        &state.api,
                        &state.chrome,
                        Some(&format!("{host} · {perm_key} -> {next}")),
                    );
                }
                return;
            }
            "reopen_closed_tab" => {
                if let Some(url) = state.closed_tabs.pop() {
                    state.create_tab(Some(&url), false);
                }
                return;
            }
            "find_open" => {
                show_find_bar(&state.api, &state.chrome);
                return;
            }
            "new_tab" => {
                state.create_tab(None, false);
                if state.gui {
                    state.load_start_page_on_active();
                    state.reveal_sidebar_and_focus_url();
                }
                return;
            }
            "bookmark" => {
                toggle_active_tab_bookmark(state);
                return;
            }
            "find_next" => {
                state.find_step(true);
                return;
            }
            "find_prev" => {
                state.find_step(false);
                return;
            }
            "find_close" => {
                state.close_find_bar();
                return;
            }
            "download_dismiss" => {
                update_download_pill(&state.api, &state.chrome, None);
                return;
            }
            "vault_save" => {
                state.commit_pending_vault_login();
                return;
            }
            "vault_never" => {
                state.never_save_pending_vault_domain();
                return;
            }
            "vault_dismiss" => {
                state.pending_vault_login = None;
                hide_vault_prompt(&state.api, &state.chrome);
                return;
            }
            "shield_popover" => {
                if is_shield_bar_visible(&state.api, &state.chrome) {
                    hide_shield_bar(&state.api, &state.chrome);
                } else {
                    state.open_shield_bar();
                }
                return;
            }
            "shield_close" => {
                hide_shield_bar(&state.api, &state.chrome);
                return;
            }
            "shield_toggle_site" => {
                state.toggle_shield_active_site();
                return;
            }
            "shield_toggle_level" => {
                state.adblock_level = match state.adblock_level {
                    AdblockLevel::Standard => AdblockLevel::Aggressive,
                    AdblockLevel::Aggressive => AdblockLevel::Standard,
                };
                state.persist_privacy_flags();
                state.reload_shield_filters();
                state.open_shield_bar();
                return;
            }
            "shield_toggle_cookies" => {
                state.cookie_banner_block = !state.cookie_banner_block;
                state.persist_privacy_flags();
                state.reload_shield_filters();
                state.open_shield_bar();
                return;
            }
            "shield_toggle_clean" => {
                state.strip_tracking_params = !state.strip_tracking_params;
                state.debounce_redirects = state.strip_tracking_params;
                state.persist_privacy_flags();
                state.open_shield_bar();
                return;
            }
            "palette_open" => {
                if is_palette_bar_visible(&state.api, &state.chrome) {
                    state.close_palette(false);
                } else {
                    state.open_palette("");
                }
                return;
            }
            "palette_close" => {
                state.close_palette(false);
                return;
            }
            "compact_toggle" => {
                state.set_compact_mode(!state.compact_mode, true);
                return;
            }
            "reader_toggle" => {
                state.toggle_reader_mode_active();
                return;
            }
            "copy_clean_link" => {
                state.copy_active_clean_link();
                return;
            }
            "vault_autofill" => {
                state.autofill_active_tab_from_vault();
                return;
            }
            "vault_gen_password" => {
                let pw = generate_default_strong_password();
                if copy_secret_to_clipboard_with_autoclear(
                    state.api,
                    pw.as_str(),
                    ZBROWSER_CLIPBOARD_AUTOCLEAR_SECS,
                ) {
                    update_download_pill(
                        &state.api,
                        &state.chrome,
                        Some("✓ Strong 20-char password copied (auto-clears in 25s)"),
                    );
                }
                return;
            }
            "mute_tab" => {
                if let Some(id) = state.tabs.get(state.active_idx).map(|t| t.id.clone()) {
                    state.toggle_tab_mute(&id);
                }
                return;
            }
            "sleep_tab" => {
                if let Some(id) = state.tabs.get(state.active_idx).map(|t| t.id.clone()) {
                    state.toggle_tab_sleep(&id);
                }
                return;
            }
            "duplicate_tab" => {
                if let Some(id) = state.tabs.get(state.active_idx).map(|t| t.id.clone()) {
                    state.duplicate_tab_by_id(&id);
                }
                return;
            }
            "screenshot_menu" => {
                show_screenshot_popover(
                    &state.api,
                    state.chrome.screenshot_btn,
                    on_chrome_nav_action,
                );
                return;
            }
            "screenshot_visible" => {
                state.capture_desktop_screenshot(false, false);
                return;
            }
            "screenshot_full" => {
                state.capture_desktop_screenshot(true, true);
                return;
            }
            "screenshot_full_instant" => {
                state.capture_desktop_screenshot(true, false);
                return;
            }
            "glance_close" => {
                state.close_glance_preview();
                return;
            }
            "glance_back" => {
                if !state.glance_view.is_null() {
                    unsafe {
                        if (state.api.webkit_web_view_can_go_back)(state.glance_view) != 0 {
                            (state.api.webkit_web_view_go_back)(state.glance_view);
                        }
                    }
                }
                return;
            }
            "glance_forward" => {
                if !state.glance_view.is_null() {
                    unsafe {
                        if (state.api.webkit_web_view_can_go_forward)(state.glance_view) != 0 {
                            (state.api.webkit_web_view_go_forward)(state.glance_view);
                        }
                    }
                }
                return;
            }
            "glance_reload" => {
                if !state.glance_view.is_null() {
                    unsafe { (state.api.webkit_web_view_reload)(state.glance_view) };
                }
                return;
            }
            "glance_expand" => {
                let u = match state.glance_view.is_null() {
                    true => state.glance_url.clone(),
                    false => {
                        let live = state.tab_url_and_title(state.glance_view).0;
                        if live.starts_with("http://") || live.starts_with("https://") {
                            live
                        } else {
                            state.glance_url.clone()
                        }
                    }
                };
                state.close_glance_preview();
                if !u.is_empty() {
                    state.create_tab(Some(&u), false);
                }
                return;
            }
            "glance_bg_tab" => {
                let u = match state.glance_view.is_null() {
                    true => state.glance_url.clone(),
                    false => {
                        let live = state.tab_url_and_title(state.glance_view).0;
                        if live.starts_with("http://") || live.starts_with("https://") {
                            live
                        } else {
                            state.glance_url.clone()
                        }
                    }
                };
                if !u.is_empty() {
                    let prev = state.active_idx;
                    state.create_tab(Some(&u), false);
                    if prev < state.tabs.len() {
                        state.active_idx = prev;
                        unsafe {
                            (state.api.gtk_notebook_set_current_page)(state.notebook, prev as c_int);
                        }
                        state.sync_active_header();
                    }
                    update_download_pill(&state.api, &state.chrome, Some("✓ Opened in background tab"));
                }
                state.close_glance_preview();
                return;
            }
            "glance_copy" => {
                let live_u = match state.glance_view.is_null() {
                    true => state.glance_url.clone(),
                    false => {
                        let live = state.tab_url_and_title(state.glance_view).0;
                        if live.starts_with("http://") || live.starts_with("https://") {
                            live
                        } else {
                            state.glance_url.clone()
                        }
                    }
                };
                if !live_u.is_empty() {
                    let clean = strip_tracking_params(&live_u);
                    if copy_text_to_clipboard(&state.api, &clean) {
                        update_download_pill(&state.api, &state.chrome, Some("✓ Clean link copied"));
                    }
                }
                return;
            }
            "zoom_in" => {
                state.adjust_active_zoom(1);
                return;
            }
            "zoom_out" => {
                state.adjust_active_zoom(-1);
                return;
            }
            "zoom_reset" => {
                state.adjust_active_zoom(0);
                return;
            }
            "container_personal" | "container_work" | "container_dev" | "container_banking"
            | "container_ephemeral" => {
                let cid = action.trim_start_matches("container_");
                state.create_tab_in_container(None, cid);
                if state.gui {
                    state.load_start_page_on_active();
                    state.reveal_sidebar_and_focus_url();
                }
                return;
            }
            _ => {}
        }
        let Some(view) = state.active_view() else {
            return;
        };
        unsafe {
            match action {
                "back" => {
                    if (state.api.webkit_web_view_can_go_back)(view) != 0 {
                        (state.api.webkit_web_view_go_back)(view);
                    }
                }
                "forward" => {
                    if (state.api.webkit_web_view_can_go_forward)(view) != 0 {
                        (state.api.webkit_web_view_go_forward)(view);
                    }
                }
                "reload" => {
                    let is_loading = state
                        .tabs
                        .get(state.active_idx)
                        .is_some_and(|t| t.is_loading);
                    if is_loading
                        && let Some(stop_fn) = state.api.webkit_web_view_stop_loading
                    {
                        stop_fn(view);
                        if let Some(tab) = state.tabs.get_mut(state.active_idx) {
                            tab.is_loading = false;
                            tab.load_progress = 0.0;
                        }
                        state.finish_nav_progress();
                        update_header_progress(&state.api, &state.chrome, 0.0);
                        update_reload_button_loading(
                            &state.api,
                            &state.chrome,
                            &state.theme,
                            &state.icon_pack,
                            false,
                        );
                        state.schedule_sidebar_tabs_sync();
                    } else {
                        (state.api.webkit_web_view_reload)(view);
                    }
                }
                _ => {}
            }
        }
    });
}

fn on_sidebar_hover_enter() {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.gui || state.shell_layout == "top_bar" {
            return;
        }
        state.sidebar_hovered = true;
        state.sidebar_outside_ticks = 0;
        let is_closing = state.pending_sidebar_close.is_some()
            || state.sidebar_anim.as_ref().is_some_and(|a| !a.opening);
        if state.sidebar_pinned || (is_sidebar_visible(&state.api, &state.chrome) && !is_closing) {
            state.cancel_sidebar_hover_enter_timer();
            if !state.sidebar_pinned {
                state.ensure_sidebar_hover_watchdog();
            }
            return;
        }
        if is_closing {
            state.set_sidebar_animated(true);
            state.ensure_sidebar_hover_watchdog();
            return;
        }
        // Firefox `sidebar.animation.expand-on-hover.delay-duration-ms` dwell debounce:
        // prevents accidental flashes when brushing the left edge while feeling instant on intent.
        state.schedule_sidebar_hover_enter();
    });
}

extern "C" fn on_sidebar_hover_enter_delay(_user_data: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return G_SOURCE_REMOVE;
        };
        let Some(state) = borrow.as_mut() else {
            return G_SOURCE_REMOVE;
        };
        state.sidebar_hover_enter_timer = 0;
        if !state.gui || state.sidebar_pinned {
            return G_SOURCE_REMOVE;
        }
        if state.sidebar_hovered || state.is_pointer_holding_sidebar_open() {
            state.sidebar_outside_ticks = 0;
            state.set_sidebar_animated(true);
            state.ensure_sidebar_hover_watchdog();
        }
        G_SOURCE_REMOVE
    })
}

fn on_sidebar_hover_leave() {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.gui {
            return;
        }
        state.sidebar_hovered = false;
        state.cancel_sidebar_hover_enter_timer();
        if !state.sidebar_pinned && is_sidebar_visible(&state.api, &state.chrome) {
            state.ensure_sidebar_hover_watchdog();
        }
    });
}

extern "C" fn on_sidebar_hover_hide_timeout(_user_data: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return G_SOURCE_CONTINUE;
        };
        let Some(state) = borrow.as_mut() else {
            return G_SOURCE_REMOVE;
        };
        if !state.gui || state.sidebar_pinned || !is_sidebar_visible(&state.api, &state.chrome) {
            state.sidebar_hover_hide_timer = 0;
            state.sidebar_outside_ticks = 0;
            return G_SOURCE_REMOVE;
        }
        if state.is_pointer_holding_sidebar_open() {
            state.sidebar_outside_ticks = 0;
            return G_SOURCE_CONTINUE;
        }
        state.sidebar_outside_ticks = state.sidebar_outside_ticks.saturating_add(1);
        if state.sidebar_outside_ticks >= 2 {
            state.set_sidebar_animated(false);
            state.sidebar_hover_hide_timer = 0;
            state.sidebar_outside_ticks = 0;
            return G_SOURCE_REMOVE;
        }
        G_SOURCE_CONTINUE
    })
}

extern "C" fn on_sidebar_anim_tick(
    _widget: *mut c_void,
    _frame_clock: *mut c_void,
    _user_data: *mut c_void,
) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return G_SOURCE_CONTINUE;
        };
        let Some(state) = borrow.as_mut() else {
            return G_SOURCE_REMOVE;
        };
        state.step_sidebar_anim()
    })
}

extern "C" fn on_sidebar_anim_timeout(_user_data: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return G_SOURCE_CONTINUE;
        };
        let Some(state) = borrow.as_mut() else {
            return G_SOURCE_REMOVE;
        };
        state.step_sidebar_anim()
    })
}

extern "C" fn on_devtools_anim_tick(
    _widget: *mut c_void,
    _frame_clock: *mut c_void,
    _user_data: *mut c_void,
) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return G_SOURCE_CONTINUE;
        };
        let Some(state) = borrow.as_mut() else {
            return G_SOURCE_REMOVE;
        };
        state.step_devtools_anim()
    })
}

extern "C" fn on_devtools_anim_timeout(_user_data: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return G_SOURCE_CONTINUE;
        };
        let Some(state) = borrow.as_mut() else {
            return G_SOURCE_REMOVE;
        };
        state.step_devtools_anim()
    })
}

fn on_sidebar_select_tab(tab_id: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if let Some(idx) = state.tabs.iter().position(|t| t.id == tab_id) {
            state.active_idx = idx;
            unsafe {
                (state.api.gtk_notebook_set_current_page)(state.notebook, idx as c_int);
            }
            state.wake_tab_if_sleeping(idx);
            state.last_header_key.clear();
            state.last_sidebar_key.clear();
            state.sync_active_header();
            if state.devtools_open {
                state.refresh_devtools_snapshot();
            }
        }
    });
}

fn on_sidebar_toggle_mute_tab(tab_id: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.toggle_tab_mute(tab_id);
    });
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct PaletteShapeRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    r: f64,
}

#[derive(Debug, Clone, PartialEq)]
struct PaletteShapeSpec {
    width: c_int,
    height: c_int,
    rects: Vec<PaletteShapeRect>,
}

fn parse_palette_shape_rects(arr: &[Value]) -> Vec<PaletteShapeRect> {
    arr.iter()
        .take(4)
        .filter_map(|v| {
            let m = v.as_object()?;
            let x = m.get("x")?.as_f64()?;
            let y = m.get("y")?.as_f64()?;
            let w = m.get("w")?.as_f64()?;
            let h = m.get("h")?.as_f64()?;
            if !x.is_finite() || !y.is_finite() || !w.is_finite() || !h.is_finite() || w < 2.0 || h < 2.0 {
                return None;
            }
            let r = m
                .get("r")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(0.0);
            Some(PaletteShapeRect { x, y, w, h, r })
        })
        .collect()
}

extern "C" fn on_palette_size_allocate(
    _widget: *mut c_void,
    _alloc: *mut GtkAllocation,
    _user_data: *mut c_void,
) {
    ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(state) = borrow.as_ref() else {
            return;
        };
        if is_palette_bar_visible(&state.api, &state.chrome) {
            state.reapply_palette_shape();
        }
    });
}

extern "C" fn on_tab_view_button_press(
    _widget: *mut c_void,
    _event: *mut c_void,
    _user_data: *mut c_void,
) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if is_palette_bar_visible(&state.api, &state.chrome)
            && state
                .palette_opened_at
                .map(|t| t.elapsed().as_millis() >= 220)
                .unwrap_or(true)
        {
            state.close_palette(false);
        }
    });
    0
}

extern "C" fn on_palette_close_fallback_timeout(_user_data: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return G_SOURCE_REMOVE;
        };
        let Some(state) = borrow.as_mut() else {
            return G_SOURCE_REMOVE;
        };
        state.palette_close_fallback_timer = 0;
        state.finish_palette_close();
        G_SOURCE_REMOVE
    })
}

/// Script message bridge strictly bound to `zenko://palette`'s isolated `WebKitUserContentManager`.
extern "C" fn on_palette_script_message(
    _ucm: *mut c_void,
    js_result: *mut c_void,
    _user_data: *mut c_void,
) {
    if js_result.is_null() {
        return;
    }
    let picked_kind: Option<PaletteItemKind> = ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return None;
        };
        let Some(state) = borrow.as_mut() else {
            return None;
        };
        if !state.gui || state.palette_view.is_null() {
            return None;
        }
        let Some(get_val) = state.api.webkit_javascript_result_get_js_value else {
            return None;
        };
        let parsed: Option<Value> = unsafe {
            let jsc_val = get_val(js_result);
            if jsc_val.is_null() || (state.api.jsc_value_is_undefined)(jsc_val) != 0 {
                None
            } else {
                let raw_ptr = (state.api.jsc_value_to_json)(jsc_val, 0);
                if raw_ptr.is_null() {
                    None
                } else {
                    let s = WebKitApi::cstr_to_string(raw_ptr);
                    (state.api.g_free)(raw_ptr as *mut c_void);
                    serde_json::from_str::<Value>(&s).ok()
                }
            }
        };
        let obj = parsed.as_ref().and_then(Value::as_object)?;
        let op = obj.get("op").and_then(Value::as_str).unwrap_or("").trim();

        match op {
            "palette_ready" => {
                state.palette_ready = true;
                if is_palette_bar_visible(&state.api, &state.chrome) {
                    let q = state.palette_pending_query.take().unwrap_or_default();
                    state.push_palette_open_js(&q);
                    if let Some(grab) = state.api.gtk_widget_grab_focus {
                        unsafe { grab(state.palette_view) };
                    }
                }
                None
            }
            "palette_query" => {
                let query = obj.get("query").and_then(Value::as_str).unwrap_or("");
                state.refresh_palette(query);
                state.push_palette_results_js();
                None
            }
            "palette_geometry" | "palette_height" => {
                let h = obj
                    .get("height")
                    .and_then(Value::as_i64)
                    .unwrap_or(72)
                    .clamp(68, 376) as c_int;
                let mut resized = false;
                if h != state.palette_last_height {
                    state.palette_last_height = h;
                    resized = true;
                    if let Some(set_req) = state.api.gtk_widget_set_size_request {
                        unsafe {
                            set_req(state.palette_view, ZBROWSER_PALETTE_FLOAT_WIDTH_PX, h);
                            if !state.chrome.palette_bar.is_null() {
                                set_req(
                                    state.chrome.palette_bar,
                                    ZBROWSER_PALETTE_FLOAT_WIDTH_PX,
                                    h,
                                );
                            }
                        }
                    }
                    if let Some(qres) = state.api.gtk_widget_queue_resize {
                        unsafe {
                            qres(state.palette_view);
                            if !state.chrome.palette_bar.is_null() {
                                qres(state.chrome.palette_bar);
                            }
                        }
                    }
                }
                if let Some(rects_arr) = obj.get("rects").and_then(Value::as_array) {
                    let rects = parse_palette_shape_rects(rects_arr);
                    if !rects.is_empty() {
                        let w = obj
                            .get("w")
                            .and_then(Value::as_i64)
                            .unwrap_or(i64::from(ZBROWSER_PALETTE_FLOAT_WIDTH_PX))
                            .clamp(64, 1024) as c_int;
                        let sh = obj
                            .get("h")
                            .and_then(Value::as_i64)
                            .unwrap_or(i64::from(h))
                            .clamp(48, 720) as c_int;
                        state.apply_palette_window_shape(PaletteShapeSpec {
                            width: w,
                            height: sh,
                            rects,
                        });
                    }
                } else if resized {
                    state.reapply_palette_shape();
                }
                None
            }
            "palette_closed" => {
                state.finish_palette_close();
                None
            }
            "palette_pick" => {
                let idx = obj.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                state.palette_items.get(idx).map(|it| it.kind.clone())
            }
            "palette_submit" => {
                let query = obj.get("query").and_then(Value::as_str).unwrap_or("");
                if state.palette_items.is_empty() {
                    state.refresh_palette(query);
                }
                state.palette_items.first().map(|it| it.kind.clone())
            }
            _ => None,
        }
    });
    if let Some(kind) = picked_kind {
        on_palette_pick(kind);
    }
}

fn on_palette_pick(kind: PaletteItemKind) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.finish_palette_close();
        match kind {
            PaletteItemKind::SwitchTab(tid) => {
                if let Some(idx) = state.tabs.iter().position(|t| t.id == tid) {
                    state.active_idx = idx;
                    unsafe {
                        (state.api.gtk_notebook_set_current_page)(state.notebook, idx as c_int);
                    }
                    state.wake_tab_if_sleeping(idx);
                    state.last_header_key.clear();
                    state.last_sidebar_key.clear();
                    state.sync_active_header();
                    if state.devtools_open {
                        state.refresh_devtools_snapshot();
                    }
                }
            }
            PaletteItemKind::SwitchWorkspace(_) => {}
            PaletteItemKind::OpenUrl(url) => {
                if let Some(view) = state.active_view() {
                    let c = WebKitApi::cstring(&url);
                    unsafe { (state.api.webkit_web_view_load_uri)(view, c.as_ptr()) };
                }
            }
            PaletteItemKind::SubmitInput(raw) => {
                drop(borrow);
                on_chrome_url_submit(&raw);
            }
            PaletteItemKind::RunCommand(cmd) => {
                drop(borrow);
                on_chrome_nav_action(cmd);
            }
        }
    });
}

fn on_sidebar_tab_context_action(tab_id: &str, action: &'static str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        match action {
            "toggle_pin_essential" => state.toggle_pin_essential_by_tab_id(tab_id),
            "toggle_bookmark" => state.toggle_bookmark_by_tab_id(tab_id),
            "glance_tab" => {
                if let Some(tab) = state.tabs.iter().find(|t| t.id == tab_id) {
                    let (url, _) = state.tab_effective_url_and_title(tab);
                    if url.starts_with("http://") || url.starts_with("https://") {
                        state.open_glance_preview(&url);
                    }
                }
            }
            "mute" => state.toggle_tab_mute(tab_id),
            "sleep" => state.toggle_tab_sleep(tab_id),
            "duplicate" => state.duplicate_tab_by_id(tab_id),
            "copy_clean" => {
                if let Some(tab) = state.tabs.iter().find(|t| t.id == tab_id) {
                    let (url, _) = state.tab_effective_url_and_title(tab);
                    let clean = strip_tracking_params(&url);
                    if copy_text_to_clipboard(&state.api, &clean) {
                        update_download_pill(&state.api, &state.chrome, Some("✓ Clean link copied"));
                    }
                }
            }
            "container_work" | "container_dev" | "container_personal" | "container_banking"
            | "container_ephemeral" => {
                let cid = action.trim_start_matches("container_");
                let url = state
                    .tabs
                    .iter()
                    .find(|t| t.id == tab_id)
                    .map(|t| state.tab_effective_url_and_title(t).0)
                    .filter(|u| u.starts_with("http://") || u.starts_with("https://"));
                state.create_tab_in_container(url.as_deref(), cid);
            }
            "close_others" => {
                let ids_to_close: Vec<String> = state
                    .tabs
                    .iter()
                    .filter(|t| t.id != tab_id)
                    .map(|t| t.id.clone())
                    .collect();
                for cid in ids_to_close {
                    if state.tabs.len() <= 1 {
                        break;
                    }
                    if let Some(idx) = state.tabs.iter().position(|t| t.id == cid) {
                        let (u, _) = state.tab_effective_url_and_title(&state.tabs[idx]);
                        state.push_closed_tab(&u);
                        state.close_tab_at_index(idx);
                    }
                }
                state.last_header_key.clear();
                state.last_sidebar_key.clear();
                state.sync_active_header();
            }
            "close" => {
                if let Some(idx) = state.tabs.iter().position(|t| t.id == tab_id) {
                    let (u, _) = state.tab_effective_url_and_title(&state.tabs[idx]);
                    state.push_closed_tab(&u);
                    if state.tabs.len() > 1 {
                        state.close_tab_at_index(idx);
                        state.last_header_key.clear();
                        state.last_sidebar_key.clear();
                        state.sync_active_header();
                    } else {
                        state.wake_tab_if_sleeping(0);
                        state.load_start_page_on_active();
                    }
                }
            }
            _ => {}
        }
    });
}

fn on_sidebar_move_tab_workspace(tab_id: &str, ws_id: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if let Some(tab) = state.tabs.iter_mut().find(|t| t.id == tab_id) {
            tab.workspace_id = ws_id.to_string();
            state.session_checkpoint_dirty = true;
            state.last_sidebar_key.clear();
            state.sync_workspaces_and_essentials_ui();
            state.sync_sidebar_tabs_ui();
        }
    });
}

fn on_sidebar_ws_select(ws_id: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.switch_workspace(ws_id);
    });
}

fn on_sidebar_ws_action(ws_id: &str, action: &'static str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        match action {
            "ws_rename" => {
                let cur_name = state
                    .workspaces
                    .workspaces
                    .iter()
                    .find(|w| w.id == ws_id)
                    .map(|w| w.name.clone())
                    .unwrap_or_default();
                state.ws_renaming_id = Some(ws_id.to_string());
                show_ws_create_bar(&state.api, &state.chrome, &cur_name);
            }
            "ws_delete" => {
                if state.workspaces.delete_workspace(ws_id) {
                    let fallback = state.workspaces.active_workspace_id.clone();
                    for tab in &mut state.tabs {
                        if tab.workspace_id == ws_id {
                            tab.workspace_id = fallback.clone();
                        }
                    }
                    let _ = save_workspace_store(&state.data_dir, &state.workspaces);
                    state.session_checkpoint_dirty = true;
                    state.last_sidebar_key.clear();
                    state.sync_workspaces_and_essentials_ui();
                    state.sync_sidebar_tabs_ui();
                }
            }
            _ => {}
        }
    });
}

fn on_sidebar_ws_add_clicked() {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.ws_renaming_id = None;
        show_ws_create_bar(&state.api, &state.chrome, "");
    });
}

fn on_ws_create_submit(raw_name: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let trimmed = raw_name.trim();
        let renaming = state.ws_renaming_id.take();
        if !trimmed.is_empty() {
            match renaming {
                Some(ws_id) => {
                    let _ = state.workspaces.rename_workspace(&ws_id, trimmed);
                }
                None => {
                    if let Ok(created) = state.workspaces.add_workspace(trimmed, "default") {
                        state.workspaces.active_workspace_id = created.id.clone();
                    }
                }
            }
            let _ = save_workspace_store(&state.data_dir, &state.workspaces);
            state.last_sidebar_key.clear();
            state.sync_workspaces_and_essentials_ui();
            state.sync_sidebar_tabs_ui();
        }
        hide_ws_create_bar(&state.api, &state.chrome);
    });
}

fn on_sidebar_essential_activate(url: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.activate_or_open_essential(url);
    });
}

fn on_sidebar_essential_action(url: &str, action: &'static str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        match action {
            "ess_open" => state.activate_or_open_essential(url),
            "ess_glance" => state.open_glance_preview(url),
            "ess_reload" => {
                state.activate_or_open_essential(url);
                if let Some(view) = state.active_view() {
                    unsafe { (state.api.webkit_web_view_reload)(view) };
                }
            }
            "ess_copy" => {
                let clean = strip_tracking_params(url);
                if copy_text_to_clipboard(&state.api, &clean) {
                    update_download_pill(&state.api, &state.chrome, Some("✓ Clean link copied"));
                }
            }
            "ess_unpin" => {
                let _ = state.workspaces.toggle_essential("", url);
                let _ = save_workspace_store(&state.data_dir, &state.workspaces);
                state.last_sidebar_key.clear();
                state.sync_workspaces_and_essentials_ui();
                state.sync_sidebar_tabs_ui();
            }
            _ => {}
        }
    });
}

fn drop_noop_rpc(_resp: RpcResponse) {}

extern "C" fn on_view_favicon_changed(_view: *mut c_void, _pspec: *mut c_void, _user: *mut c_void) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if state.gui {
            state.last_sidebar_key.clear();
            state.schedule_sidebar_tabs_sync();
        }
    });
}

extern "C" fn on_view_audio_changed(_view: *mut c_void, _pspec: *mut c_void, _user: *mut c_void) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if state.gui {
            state.last_sidebar_key.clear();
            state.schedule_sidebar_tabs_sync();
        }
    });
}

/// Native WebKit2GTK navigation policy handler:
/// - `Alt+Click` on any link -> Zen-style floating **Glance** preview overlay
/// - Middle-Click or `Ctrl+Click` -> Open clean URL in a new tab
/// - Top-level HTTP(S) navigation -> Pure-Rust Anti-Bounce Debouncing + Tracking Param Strip + HTTPS-First
extern "C" fn on_view_decide_policy(
    view: *mut c_void,
    decision: *mut c_void,
    decision_type: c_int,
    _user: *mut c_void,
) -> GBoolean {
    if decision.is_null()
        || (decision_type != WEBKIT_POLICY_DECISION_TYPE_NAVIGATION_ACTION
            && decision_type != WEBKIT_POLICY_DECISION_TYPE_NEW_WINDOW_ACTION)
    {
        return 0;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return 0;
        };
        let Some(state) = borrow.as_mut() else {
            return 0;
        };
        let (
            Some(get_action),
            Some(get_req),
            Some(get_uri),
            Some(ignore_fn),
        ) = (
            state.api.webkit_navigation_policy_decision_get_navigation_action,
            state.api.webkit_navigation_action_get_request,
            state.api.webkit_uri_request_get_uri,
            state.api.webkit_policy_decision_ignore,
        ) else {
            return 0;
        };
        let (uri, nav_type, mods, btn, is_user_gesture, is_redirect, frame_name) = unsafe {
            let nav_action = get_action(decision);
            if nav_action.is_null() {
                return 0;
            }
            let req = get_req(nav_action);
            if req.is_null() {
                return 0;
            }
            let uri = WebKitApi::cstr_to_string(get_uri(req));
            let nav_type = state
                .api
                .webkit_navigation_action_get_navigation_type
                .map(|f| f(nav_action))
                .unwrap_or(-1);
            let mods = state
                .api
                .webkit_navigation_action_get_modifiers
                .map(|f| f(nav_action))
                .unwrap_or(0);
            let btn = state
                .api
                .webkit_navigation_action_get_mouse_button
                .map(|f| f(nav_action))
                .unwrap_or(0);
            let is_user_gesture = state
                .api
                .webkit_navigation_action_is_user_gesture
                .map(|f| f(nav_action) != 0)
                .unwrap_or(false);
            let is_redirect = state
                .api
                .webkit_navigation_action_is_redirect
                .map(|f| f(nav_action) != 0)
                .unwrap_or(false);
            let frame_name = state
                .api
                .webkit_navigation_action_get_frame_name
                .map(|f| WebKitApi::cstr_to_string(f(nav_action)))
                .unwrap_or_default();
            (uri, nav_type, mods, btn, is_user_gesture, is_redirect, frame_name)
        };
        if !(uri.starts_with("http://") || uri.starts_with("https://")) {
            return 0;
        }
        let privacy_opts = state.navigation_privacy_options();
        let clean_uri = sanitize_navigation_url(&uri, &privacy_opts);

        // 0. Native Focus Guard (distraction block list, daily quotas & Deep Focus sessions)
        if view != state.glance_view
            && let Some(tab) = state.tabs.iter_mut().find(|t| t.view == view)
            && should_rewrite_navigation_policy(
                nav_type,
                is_user_gesture,
                is_redirect,
                &frame_name,
                tab.main_frame_committed,
            )
        {
            let tt_store = zenko_browser_core::load_time_tracker_store(&state.data_dir);
            if let FocusDecision::Redirect { target_url, .. } =
                zenko_browser_core::evaluate_focus_guard(
                    &tt_store,
                    &clean_uri,
                    zenko_browser_core::now_unix_secs(),
                )
            {
                tab.main_frame_committed = false;
                unsafe {
                    ignore_fn(decision);
                    let c_redir = WebKitApi::cstring(&target_url);
                    (state.api.webkit_web_view_load_uri)(view, c_redir.as_ptr());
                }
                return 1;
            }
        }

        // 1. Glance (`Alt+Click` / `Shift+Click` configurable via `glance_trigger`)
        let glance_mod_hit = match state.glance_trigger.as_str() {
            "shift_click" => (mods & GDK_SHIFT_MASK) != 0 && (mods & GDK_CONTROL_MASK) == 0,
            "alt_or_shift" => {
                (mods & (GDK_MOD1_MASK | GDK_SHIFT_MASK)) != 0 && (mods & GDK_CONTROL_MASK) == 0
            }
            _ => (mods & GDK_MOD1_MASK) != 0,
        };
        if state.gui
            && view != state.glance_view
            && nav_type == WEBKIT_NAVIGATION_TYPE_LINK_CLICKED
            && btn == 1
            && glance_mod_hit
        {
            unsafe { ignore_fn(decision) };
            state.open_glance_preview(&clean_uri);
            return 1;
        }

        // 2. Middle-click or `Ctrl + Click` or target="_blank" new window -> open cleanly in new tab
        let wants_new_tab = decision_type == WEBKIT_POLICY_DECISION_TYPE_NEW_WINDOW_ACTION
            || (nav_type == WEBKIT_NAVIGATION_TYPE_LINK_CLICKED
                && (btn == 2 || (btn == 1 && (mods & GDK_CONTROL_MASK) != 0)));
        if state.gui && view != state.glance_view && wants_new_tab {
            unsafe { ignore_fn(decision) };
            let container = state
                .tabs
                .iter()
                .find(|t| t.view == view)
                .map(|t| t.container_id.clone())
                .unwrap_or_else(|| "default".to_string());
            state.create_tab_in_container(Some(&clean_uri), &container);
            return 1;
        }

        // 3. Anti-bounce + Tracking Param Strip + HTTPS-First rewrite (strictly top-level only so
        //    embedded `<iframe>` subframes never abort or clobber the parent tab).
        if clean_uri != uri
            && let Some(tab) = state.tabs.iter_mut().find(|t| t.view == view)
            && should_rewrite_navigation_policy(
                nav_type,
                is_user_gesture,
                is_redirect,
                &frame_name,
                tab.main_frame_committed,
            )
            && tab.last_sanitized_uri != clean_uri
        {
            tab.last_sanitized_uri = clean_uri.clone();
            tab.main_frame_committed = false;
            unsafe {
                ignore_fn(decision);
                let c_clean = WebKitApi::cstring(&clean_uri);
                (state.api.webkit_web_view_load_uri)(view, c_clean.as_ptr());
            }
            return 1;
        }
        0
    })
}

fn on_sidebar_close_tab(tab_id: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let Some(idx) = state.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        let (cur_u, _) = state.tab_effective_url_and_title(&state.tabs[idx]);
        state.push_closed_tab(&cur_u);
        if state.tabs.len() > 1 {
            state.close_tab_at_index(idx);
            state.last_header_key.clear();
            state.sync_tab_bar_visibility();
            state.sync_active_header();
        } else {
            state.wake_tab_if_sleeping(0);
            state.load_start_page_on_active();
        }
    });
}

fn on_sidebar_bm_search_change(query: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.sidebar_bm_query = query.to_string();
        state.sync_sidebar_bookmarks_tree_ui();
    });
}

fn on_sidebar_bm_folder_submit(raw_name: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let trimmed = raw_name.trim();
        let renaming = state.sidebar_bm_renaming_cat.take();
        if !trimmed.is_empty() {
            match renaming {
                Some(old_cat) => {
                    if let Ok(new_cat) = rename_bookmark_category(&state.data_dir, &old_cat, trimmed)
                    {
                        state.sidebar_bm_expanded.remove(&old_cat);
                        state.sidebar_bm_expanded.insert(new_cat);
                    }
                }
                None => {
                    if let Ok(created) = create_bookmark_category(&state.data_dir, trimmed) {
                        state.sidebar_bm_expanded.insert(created);
                    }
                }
            }
        }
        hide_sidebar_bm_folder_bar(&state.api, &state.chrome);
        state.sync_sidebar_bookmarks_tree_ui();
    });
}

fn on_sidebar_bm_toggle_folder(cat: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if state.sidebar_bm_expanded.contains(cat) {
            state.sidebar_bm_expanded.remove(cat);
        } else {
            state.sidebar_bm_expanded.insert(cat.to_string());
        }
        state.sync_sidebar_bookmarks_tree_ui();
    });
}

fn on_sidebar_bm_add_to_folder(cat: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.bookmark_active_tab_into_category(cat);
    });
}

fn on_sidebar_bm_rename_folder(cat: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.sidebar_bm_renaming_cat = Some(cat.to_string());
        show_sidebar_bm_folder_bar(&state.api, &state.chrome, cat, "Rename category...", "Save");
    });
}

fn on_sidebar_bm_delete_folder(cat: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let _ = delete_bookmark_category(&state.data_dir, cat, false);
        state.sidebar_bm_expanded.remove(cat);
        state.sidebar_bm_expanded.insert(String::new());
        if state.sidebar_bm_renaming_cat.as_deref() == Some(cat) {
            state.sidebar_bm_renaming_cat = None;
            hide_sidebar_bm_folder_bar(&state.api, &state.chrome);
        }
        state.refresh_autocomplete();
        state.sync_sidebar_bookmarks_tree_ui();
    });
}

fn on_sidebar_bm_cycle_category(bm_id: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let cats = load_bookmark_categories(&state.data_dir);
        if cats.is_empty() {
            state.sidebar_bm_renaming_cat = None;
            show_sidebar_bm_folder_bar(
                &state.api,
                &state.chrome,
                "",
                "New category name...",
                "Add",
            );
            return;
        }
        let bms = load_bookmarks_store(&state.data_dir);
        let Some(bm) = bms.iter().find(|b| b.id == bm_id) else {
            return;
        };
        let mut slots: Vec<&str> = cats.iter().map(String::as_str).collect();
        slots.push("");
        let cur = bm.folder.trim();
        let cur_pos = slots
            .iter()
            .position(|s| s.eq_ignore_ascii_case(cur))
            .unwrap_or(slots.len() - 1);
        let next_cat = slots[(cur_pos + 1) % slots.len()];
        if update_bookmark_item(
            &state.data_dir,
            &bm.id,
            &bm.url,
            &bm.title,
            next_cat,
            bm.tags.clone(),
        )
        .is_ok()
        {
            state.sidebar_bm_expanded.insert(next_cat.to_string());
            state.sync_sidebar_bookmarks_tree_ui();
        }
    });
}

fn on_sidebar_bm_delete_item(bm_id: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let _ = delete_bookmark_item(&state.data_dir, bm_id);
        state.reload_bookmarked_urls_cache();
        if let Some(view) = state.active_view() {
            let (url, _) = state.tab_url_and_title(view);
            let bm = state.is_bookmarked_cached(&url);
            state.active_bookmarked = bm;
            update_bookmark_star_with_style(
                &state.api,
                &state.chrome,
                &state.theme,
                &state.icon_pack,
                bm,
            );
        }
        state.refresh_autocomplete();
        state.sync_sidebar_bookmarks_tree_ui();
    });
}

fn on_sidebar_bm_open_url(url: &str) {
    ENGINE.with(|cell| {
        if let Ok(borrow) = cell.try_borrow()
            && let Some(state) = borrow.as_ref()
        {
            let _ = zenko_browser_core::record_bookmark_visit(&state.data_dir, url);
        }
    });
    on_chrome_url_submit(url);
}

fn on_sidebar_bm_toggle_pin(bm_id: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let _ = zenko_browser_core::toggle_bookmark_pin(&state.data_dir, bm_id);
        state.sidebar_bm_expanded.insert("__pinned__".to_string());
        state.sync_sidebar_bookmarks_tree_ui();
    });
}

fn on_sidebar_bm_toggle_hidden(bm_id: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let _ = zenko_browser_core::toggle_bookmark_hidden(&state.data_dir, bm_id);
        state.sync_sidebar_bookmarks_tree_ui();
    });
}

fn on_sidebar_bm_move_up(bm_id: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if zenko_browser_core::move_bookmark_step(&state.data_dir, bm_id, -1).unwrap_or(false) {
            state.sync_sidebar_bookmarks_tree_ui();
        }
    });
}

fn on_sidebar_bm_move_down(bm_id: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if zenko_browser_core::move_bookmark_step(&state.data_dir, bm_id, 1).unwrap_or(false) {
            state.sync_sidebar_bookmarks_tree_ui();
        }
    });
}

extern "C" fn on_sidebar_bm_health_refresh_idle(_: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        if let Ok(borrow) = cell.try_borrow()
            && let Some(state) = borrow.as_ref()
        {
            state.sync_sidebar_bookmarks_tree_ui();
            if let Some(view) = state.active_view() {
                let (url, _) = state.tab_url_and_title(view);
                if url.starts_with(ZBROWSER_BOOKMARKS_PAGE_URI) {
                    state.push_bookmarks_sync(view, Some("Bookmark link check complete"));
                }
            }
        }
    });
    G_SOURCE_REMOVE
}

extern "C" fn on_local_cdn_refresh_idle(_: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        if let Ok(borrow) = cell.try_borrow()
            && let Some(state) = borrow.as_ref()
            && let Some(view) = state.active_view()
        {
            let (url, _) = state.tab_url_and_title(view);
            if url.starts_with(ZBROWSER_SETTINGS_PAGE_URI) {
                let loaded = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(
                    view,
                    &loaded.browser,
                    Some("LocalCDN core libraries cached locally"),
                );
            }
        }
    });
    G_SOURCE_REMOVE
}

fn apply_viewport_corners(
    api: WebKitApi,
    view: *mut c_void,
    enabled: bool,
    theme: &BrowserThemeColors,
) {
    if view.is_null() {
        return;
    }
    let spec = json!({
        "enabled": enabled,
        "bg": theme.bg,
        "border": theme.border,
        "radius": ZBROWSER_VIEWPORT_CORNER_RADIUS_PX,
    });
    let expr = format!(
        "((zb) => zb && zb.setViewportCorners && zb.setViewportCorners({spec}))(window.__zbrowser || window.__zbrowser_core)"
    );
    fire_and_forget_js(api, view, &expr);
}

fn on_chrome_url_submit(raw: &str) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        // Support Firefox-style Awesomebar prefixes (`@tabs`, `@bm`, `@history`, `>`) directly in URL bar!
        let trimmed = raw.trim();
        let (prefix, _) = zenko_browser_core::parse_awesomebar_prefix(trimmed);
        if prefix != zenko_browser_core::AwesomebarPrefix::None {
            state.open_palette(trimmed);
            return;
        }
        let Some(raw_target) =
            normalize_human_url_input_with_bangs(raw, &state.search_engine, &state.custom_bangs)
        else {
            return;
        };
        if raw_target == ZBROWSER_START_PAGE_URI
            || raw_target == ZBROWSER_BOOKMARKS_PAGE_URI
            || raw_target == ZBROWSER_SETTINGS_PAGE_URI
            || raw_target.starts_with(ZBROWSER_FOCUS_PAGE_URI)
            || raw_target.starts_with(ZBROWSER_CRASH_PAGE_URI)
        {
            state.load_internal_page_on_active(&raw_target);
            if let Some(view) = state.active_view()
                && let Some(grab) = state.api.gtk_widget_grab_focus
            {
                unsafe { grab(view) };
            }
            state.schedule_sidebar_auto_hide();
            return;
        }
        let opts = state.navigation_privacy_options();
        let target_url = sanitize_navigation_url(&raw_target, &opts);
        state.prefetch_dns_for_url(&target_url);
        let Some(view) = state.active_view() else {
            return;
        };
        if let Some(tab) = state.tabs.get_mut(state.active_idx) {
            tab.main_frame_committed = false;
            tab.is_loading = true;
            tab.load_progress = ZBROWSER_NAV_PROGRESS_INITIAL;
        }
        state.start_nav_progress(ZBROWSER_NAV_PROGRESS_INITIAL);
        update_reload_button_loading(
            &state.api,
            &state.chrome,
            &state.theme,
            &state.icon_pack,
            true,
        );
        let c_url = WebKitApi::cstring(&target_url);
        unsafe {
            (state.api.webkit_web_view_load_uri)(view, c_url.as_ptr());
            if let Some(grab) = state.api.gtk_widget_grab_focus {
                grab(view);
            }
        }
        state.schedule_sidebar_auto_hide();
    });
}

extern "C" fn on_view_progress_changed(view: *mut c_void, _pspec: *mut c_void, _user: *mut c_void) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.gui {
            return;
        }
        let Some(get_prog) = state.api.webkit_web_view_get_estimated_load_progress else {
            return;
        };
        let p = unsafe { get_prog(view) };
        let is_loading = if let Some(tab) = state.tabs.iter_mut().find(|t| t.view == view) {
            tab.load_progress = p;
            tab.is_loading
        } else {
            false
        };
        if state.active_view() != Some(view) {
            return;
        }
        update_header_progress(&state.api, &state.chrome, p);
        if is_loading && p > 0.01 && p < 0.995 {
            state.update_nav_progress(p);
        }
    });
}

extern "C" fn on_notebook_switch_page(
    _notebook: *mut c_void,
    _page: *mut c_void,
    page_num: c_uint,
    _user: *mut c_void,
) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let idx = page_num as usize;
        if idx < state.tabs.len() && state.active_idx != idx {
            state.active_idx = idx;
            state.wake_tab_if_sleeping(idx);
            state.last_header_key.clear();
            state.sync_active_header();
            if state.devtools_open {
                state.refresh_devtools_snapshot();
            }
            if state.gui {
                state.trigger_nav_veil(
                    ZBROWSER_NAV_TAB_VEIL_START,
                    ZBROWSER_TAB_SWITCH_TRANSITION_MS,
                );
                let (is_loading, prog) = state
                    .tabs
                    .get(idx)
                    .map(|t| (t.is_loading, t.load_progress))
                    .unwrap_or((false, 0.0));
                if is_loading {
                    state.start_nav_progress(prog.max(ZBROWSER_NAV_PROGRESS_INITIAL));
                } else {
                    state.finish_nav_progress();
                }
                update_reload_button_loading(
                    &state.api,
                    &state.chrome,
                    &state.theme,
                    &state.icon_pack,
                    is_loading,
                );
            }
            if let Some(view) = state.active_view()
                && let Some(get_prog) = state.api.webkit_web_view_get_estimated_load_progress
            {
                let p = unsafe { get_prog(view) };
                update_header_progress(&state.api, &state.chrome, p);
            }
        }
    });
}

extern "C" fn on_window_key_press(
    _window: *mut c_void,
    event_ptr: *mut c_void,
    _user: *mut c_void,
) -> GBoolean {
    if event_ptr.is_null() {
        return 0;
    }
    let ev = unsafe { &*(event_ptr as *const GdkEventKey) };
    let ctrl = (ev.state & GDK_CONTROL_MASK) != 0;
    let alt = (ev.state & GDK_MOD1_MASK) != 0;
    let shift = (ev.state & GDK_SHIFT_MASK) != 0;
    let keyval = ev.keyval;

    // Declarative GDK keysym dispatch table (zero if/else ladders)
    let action: Option<&'static str> = match (ctrl, alt, shift, keyval) {
        (true, false, false, 0x006c | 0x004c) | (false, false, false, 0xffc3) => Some("focus_url"),
        (true, false, true, 0x006c | 0x004c) => Some("vault_autofill"),
        (true, false, false, 0x006b | 0x004b) => Some("palette_open"),
        (true, false, true, 0x0074 | 0x0054) => Some("reopen_closed_tab"),
        (true, false, false, 0x0074 | 0x0054) => Some("new_tab"),
        (true, false, false, 0x0077 | 0x0057) => Some("close_tab"),
        (true, false, false, 0x0072 | 0x0052) | (false, false, false, 0xffc2) => Some("reload"),
        (true, false, false, 0x0064 | 0x0044) => Some("bookmark"),
        (true, false, true, 0x006f | 0x004f) => Some("open_bookmarks"),
        (true, false, true, 0x0063 | 0x0043) => Some("copy_clean_link"),
        (true, false, true, 0x0073 | 0x0053) => Some("screenshot_visible"),
        (true, false, true, 0x0061 | 0x0041) => Some("screenshot_full"),
        (true, false, true, 0x0065 | 0x0045) => Some("shield_popover"),
        (true, false, true, 0x0078 | 0x0058) => Some("hover_inspector"),
        (true, false, true, 0x0070 | 0x0050) => Some("pixel_eyedropper"),
        (true, false, false, 0x006d | 0x004d) => Some("mute_tab"),
        (true, true, false, 0x0063 | 0x0043) => Some("compact_toggle"),
        (true, false, false, 0x002c) => Some("open_settings"),
        (true, false, false, 0x0068 | 0x0048) => Some("open_history"),
        (true, false, false, 0x0062 | 0x0042) => Some("toggle_sidebar"),
        (true, false, false, 0x0066 | 0x0046) => Some("find_open"),
        (false, true, false, 0xff51) => Some("back"),
        (false, true, false, 0xff53) => Some("forward"),
        (true, false, _, 0x002b | 0x003d | 0xffab) => Some("zoom_in"),
        (true, false, _, 0x002d | 0xffad) => Some("zoom_out"),
        (true, false, false, 0x0030 | 0xffb0) => Some("zoom_reset"),
        (false, false, false, 0xffc6) => Some("reader_toggle"),
        (false, false, false, 0xffc9) | (true, false, true, 0x0049 | 0x0069) => Some("devtools"),
        (false, false, false, 0xff1b) => Some("escape"),
        _ => None,
    };
    let Some(act) = action else {
        return 0;
    };

    let mut handled = false;
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.gui {
            return;
        }
        match act {
            "focus_url" => {
                state.reveal_sidebar_and_focus_url();
                handled = true;
            }
            "new_tab" => {
                state.create_tab(None, false);
                state.load_start_page_on_active();
                state.reveal_sidebar_and_focus_url();
                handled = true;
            }
            "reopen_closed_tab" => {
                if let Some(url) = state.closed_tabs.pop() {
                    state.create_tab(Some(&url), false);
                }
                handled = true;
            }
            "close_tab" => {
                if let Some(view) = state.active_view() {
                    let (cur_u, _) = state.tab_url_and_title(view);
                    state.push_closed_tab(&cur_u);
                }
                if state.tabs.len() > 1 {
                    let idx = state.active_idx.min(state.tabs.len().saturating_sub(1));
                    state.close_tab_at_index(idx);
                    state.last_header_key.clear();
                    state.sync_tab_bar_visibility();
                    state.sync_active_header();
                } else {
                    state.load_start_page_on_active();
                }
                handled = true;
            }
            "reload" => {
                if let Some(view) = state.active_view() {
                    unsafe { (state.api.webkit_web_view_reload)(view) };
                    handled = true;
                }
            }
            "back" => {
                if let Some(view) = state.active_view() {
                    unsafe {
                        if (state.api.webkit_web_view_can_go_back)(view) != 0 {
                            (state.api.webkit_web_view_go_back)(view);
                        }
                    }
                    handled = true;
                }
            }
            "forward" => {
                if let Some(view) = state.active_view() {
                    unsafe {
                        if (state.api.webkit_web_view_can_go_forward)(view) != 0 {
                            (state.api.webkit_web_view_go_forward)(view);
                        }
                    }
                    handled = true;
                }
            }
            "zoom_in" => {
                state.adjust_active_zoom(1);
                handled = true;
            }
            "zoom_out" => {
                state.adjust_active_zoom(-1);
                handled = true;
            }
            "zoom_reset" => {
                state.adjust_active_zoom(0);
                handled = true;
            }
            "palette_open" => {
                if is_palette_bar_visible(&state.api, &state.chrome) {
                    state.close_palette(false);
                } else {
                    state.open_palette("");
                }
                handled = true;
            }
            "reader_toggle" => {
                state.toggle_reader_mode_active();
                handled = true;
            }
            "compact_toggle" => {
                state.set_compact_mode(!state.compact_mode, true);
                handled = true;
            }
            "copy_clean_link" => {
                state.copy_active_clean_link();
                handled = true;
            }
            "vault_autofill" => {
                state.autofill_active_tab_from_vault();
                handled = true;
            }
            "screenshot_visible" => {
                state.capture_desktop_screenshot(false, false);
                handled = true;
            }
            "screenshot_full" => {
                state.capture_desktop_screenshot(true, true);
                handled = true;
            }
            "shield_popover" => {
                if is_shield_bar_visible(&state.api, &state.chrome) {
                    hide_shield_bar(&state.api, &state.chrome);
                } else {
                    state.open_shield_bar();
                }
                handled = true;
            }
            "hover_inspector" => {
                state.toggle_hover_inspector();
                handled = true;
            }
            "pixel_eyedropper" => {
                state.toggle_pixel_eyedropper();
                handled = true;
            }
            "mute_tab" => {
                if let Some(id) = state.tabs.get(state.active_idx).map(|t| t.id.clone()) {
                    state.toggle_tab_mute(&id);
                }
                handled = true;
            }
            "devtools" => {
                state.toggle_devtools(None);
                handled = true;
            }
            "bookmark" => {
                toggle_active_tab_bookmark(state);
                handled = true;
            }
            "open_bookmarks" => {
                state.toggle_sidebar_bookmarks_panel();
                handled = true;
            }
            "open_settings" => {
                state.open_internal_page(ZBROWSER_SETTINGS_PAGE_URI);
                handled = true;
            }
            "open_history" => {
                state.open_internal_page(ZBROWSER_HISTORY_PAGE_URI);
                handled = true;
            }
            "toggle_sidebar" => {
                state.toggle_sidebar_pin();
                handled = true;
            }
            "find_open" => {
                show_find_bar(&state.api, &state.chrome);
                handled = true;
            }
            "escape" => {
                if is_palette_bar_visible(&state.api, &state.chrome) {
                    state.close_palette(false);
                    handled = true;
                } else if is_site_perm_bar_visible(&state.api, &state.chrome) {
                    hide_site_perm_bar(&state.api, &state.chrome);
                    handled = true;
                } else if is_shield_bar_visible(&state.api, &state.chrome) {
                    hide_shield_bar(&state.api, &state.chrome);
                    handled = true;
                } else if is_glance_bar_visible(&state.api, &state.chrome) {
                    state.close_glance_preview();
                    handled = true;
                } else if is_sidebar_bm_folder_bar_visible(&state.api, &state.chrome) {
                    state.sidebar_bm_renaming_cat = None;
                    hide_sidebar_bm_folder_bar(&state.api, &state.chrome);
                    handled = true;
                } else if !state.chrome.sidebar_ws_create_bar.is_null()
                    && state
                        .api
                        .gtk_widget_get_visible
                        .map(|f| unsafe { f(state.chrome.sidebar_ws_create_bar) != 0 })
                        .unwrap_or(false)
                {
                    state.ws_renaming_id = None;
                    hide_ws_create_bar(&state.api, &state.chrome);
                    handled = true;
                } else if is_find_bar_visible(&state.api, &state.chrome) {
                    state.close_find_bar();
                    handled = true;
                } else if is_vault_bar_visible(&state.api, &state.chrome) {
                    state.pending_vault_login = None;
                    hide_vault_prompt(&state.api, &state.chrome);
                    handled = true;
                } else if !state.sidebar_pinned
                    && is_sidebar_visible(&state.api, &state.chrome)
                    && state.sidebar_has_focused_entry()
                {
                    if let Some(view) = state.active_view()
                        && let Some(grab) = state.api.gtk_widget_grab_focus
                    {
                        unsafe { grab(view) };
                    }
                    state.set_sidebar_animated(false);
                    handled = true;
                } else if let (Some(view), Some(stop_fn)) =
                    (state.active_view(), state.api.webkit_web_view_stop_loading)
                    && unsafe { (state.api.webkit_web_view_is_loading)(view) != 0 }
                {
                    unsafe { stop_fn(view) };
                    update_header_progress(&state.api, &state.chrome, 0.0);
                    handled = true;
                }
            }
            _ => {}
        }
    });
    i32::from(handled)
}

extern "C" fn on_view_title_changed(view: *mut c_void, _pspec: *mut c_void, _user: *mut c_void) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let (url, title) = state.tab_url_and_title(view);
        let label = make_clean_tab_title(&title, &url);
        let label_changed = state
            .tabs
            .iter_mut()
            .find(|t| t.view == view)
            .is_none_or(|t| {
                if t.last_tab_label == label {
                    false
                } else {
                    t.last_tab_label = label.clone();
                    true
                }
            });
        let page_widget = state
            .tabs
            .iter()
            .find(|t| t.view == view)
            .map(|t| match t.slot_box.is_null() {
                true => t.view,
                false => t.slot_box,
            })
            .unwrap_or(view);
        if label_changed
            && let Some(set_tab) = state.api.gtk_notebook_set_tab_label_text
        {
            let c = WebKitApi::cstring(&label);
            unsafe { set_tab(state.notebook, page_widget, c.as_ptr()) };
        }
        if label_changed {
            state.schedule_sidebar_tabs_sync();
        }
        if state.active_view() == Some(view) {
            let header_key = format!("{title}\0{url}");
            if state.last_header_key != header_key {
                state.last_header_key = header_key;
                update_header_title(&state.api, &state.chrome, &title, &url);
                let bm = state.is_bookmarked_cached(&url);
                state.active_bookmarked = bm;
                update_bookmark_star_with_style(
                    &state.api,
                    &state.chrome,
                    &state.theme,
                    &state.icon_pack,
                    bm,
                );
            }
        }
    });
}

extern "C" fn on_overlay_reinject_done(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let api = unsafe { *Box::from_raw(user_data as *mut WebKitApi) };
    let mut err: *mut GError = ptr::null_mut();
    let val = unsafe {
        (api.webkit_web_view_call_async_javascript_function_finish)(source_obj, res, &mut err)
    };
    if !err.is_null() {
        let _ = unsafe { api.take_gerror(err) };
    }
    if !val.is_null() {
        unsafe { (api.g_object_unref)(val) };
    }
}

/// Lightweight fire-and-forget page JS call (works in both `HumanLightweight` and `FullAgent` modes).
fn fire_and_forget_js(api: WebKitApi, view: *mut c_void, expr: &str) {
    if view.is_null() {
        return;
    }
    let wrapped = format!("return await (\n{expr}\n);");
    let c_body = WebKitApi::cstring(&wrapped);
    let ctx = Box::new(api);
    unsafe {
        (api.webkit_web_view_call_async_javascript_function)(
            view,
            c_body.as_ptr(),
            -1,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            on_overlay_reinject_done,
            Box::into_raw(ctx) as *mut c_void,
        );
    }
}

/// Fire-and-forget call targeting the full AI bridge (`window.__zbrowser`). When `inject_if_missing`
/// is `true`, lazily injects `bridge.js` onto an already-open `HumanLightweight` page in one shot.
fn fire_and_forget_agent_js(
    api: WebKitApi,
    view: *mut c_void,
    expr: &str,
    inject_if_missing: bool,
) {
    if view.is_null() {
        return;
    }
    let wrapped = match inject_if_missing {
        true => format!(
            "if (!window.__zbrowser || window.__zbrowser.__v !== {ZBROWSER_BRIDGE_VERSION}) {{\n{ZBROWSER_BRIDGE_JS}\n}}\nreturn await (\n{expr}\n);"
        ),
        false => format!(
            "if (window.__zbrowser && window.__zbrowser.__v === {ZBROWSER_BRIDGE_VERSION}) {{ return await (\n{expr}\n); }} return null;"
        ),
    };
    let c_body = WebKitApi::cstring(&wrapped);
    let ctx = Box::new(api);
    unsafe {
        (api.webkit_web_view_call_async_javascript_function)(
            view,
            c_body.as_ptr(),
            -1,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            on_overlay_reinject_done,
            Box::into_raw(ctx) as *mut c_void,
        );
    }
}

/// Emits a structured NDJSON event when a WebKit renderer subprocess crashes or hits the Memory
/// Saver OOM `kill_threshold`, performing bounded per-tab auto-reload before showing the 60/30/10
/// `zenko://crash` recovery card.
extern "C" fn on_web_process_terminated(
    view: *mut c_void,
    reason: c_int,
    _user: *mut c_void,
) {
    let reason_str = match reason {
        0 => "crashed",
        1 => "exceeded_memory_limit",
        2 => "terminated_by_api",
        _ => "unknown",
    };
    let mut reloaded = false;
    let mut showed_recovery = false;
    let mut url = String::new();
    // `reason == 2` (`terminated_by_api`) fires synchronously inside `webkit_web_view_terminate_web_process`
    // while `handle_rpc` or `sleep_tab_at_index` already holds a mutable borrow on `ENGINE`.
    if reason != 2 && !view.is_null() {
        ENGINE.with(|cell| {
            let Ok(mut borrow) = cell.try_borrow_mut() else {
                return;
            };
            let Some(state) = borrow.as_mut() else {
                return;
            };
            if reason == 1 {
                state.clear_web_caches();
            }
            url = unsafe { WebKitApi::cstr_to_string((state.api.webkit_web_view_get_uri)(view)) };
            let recoverable_url = url.starts_with("http://") || url.starts_with("https://");
            if !recoverable_url {
                return;
            }
            let Some(tab_idx) = state.tabs.iter().position(|t| t.view == view) else {
                return;
            };
            if state.tabs[tab_idx].crash_count < ZBROWSER_TAB_MAX_CRASH_RELOADS {
                state.tabs[tab_idx].crash_count = state.tabs[tab_idx].crash_count.saturating_add(1);
                unsafe { (state.api.webkit_web_view_reload)(view) };
                reloaded = true;
            } else {
                state.tabs[tab_idx].last_crash_url = url.clone();
                state.tabs[tab_idx].last_crash_reason = reason_str.to_string();
                let crash_uri = format!("{ZBROWSER_CRASH_PAGE_URI}?tab={}", state.tabs[tab_idx].id);
                if state.native_zenko_scheme {
                    let c_uri = WebKitApi::cstring(&crash_uri);
                    unsafe { (state.api.webkit_web_view_load_uri)(view, c_uri.as_ptr()) };
                    showed_recovery = true;
                } else if let Some(load_html) = state.api.webkit_web_view_load_html {
                    let html = render_crash_recovery_html(
                        &url,
                        reason_str,
                        &state.theme,
                        &state.font_preset,
                    );
                    let c_html = WebKitApi::cstring(&html);
                    let c_base = WebKitApi::cstring(ZBROWSER_CRASH_PAGE_URI);
                    unsafe { load_html(view, c_html.as_ptr(), c_base.as_ptr()) };
                    showed_recovery = true;
                }
            }
        });
    }
    send_json_event(json!({
        "event": "web_process_terminated",
        "reason": reason_str,
        "code": reason,
        "url": url,
        "auto_reloaded": reloaded,
        "recovery_page_shown": showed_recovery,
    }));
}

/// Tracks WebKit load lifecycle (`STARTED -> REDIRECTED -> COMMITTED -> FINISHED`) to drive
/// the native 60fps progress bar & smooth page-reveal transition, maintain top-level commit state
/// for `decide-policy`, apply zoom/corners without redundant work, and queue non-blocking history.
extern "C" fn on_view_load_overlay_sync(
    view: *mut c_void,
    load_event: c_int,
    _user: *mut c_void,
) {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let is_active = state.active_view() == Some(view);

        match load_event {
            WEBKIT_LOAD_STARTED => {
                if let Some(tab) = state.tabs.iter_mut().find(|t| t.view == view) {
                    tab.main_frame_committed = false;
                    tab.is_loading = true;
                    tab.load_progress = ZBROWSER_NAV_PROGRESS_INITIAL;
                }
                if state.gui {
                    state.schedule_sidebar_tabs_sync();
                    if is_active {
                        state.start_nav_progress(ZBROWSER_NAV_PROGRESS_INITIAL);
                        update_reload_button_loading(
                            &state.api,
                            &state.chrome,
                            &state.theme,
                            &state.icon_pack,
                            true,
                        );
                    }
                }
            }
            WEBKIT_LOAD_REDIRECTED => {
                if let Some(tab) = state.tabs.iter_mut().find(|t| t.view == view) {
                    tab.main_frame_committed = false;
                    tab.load_progress = tab.load_progress.max(ZBROWSER_NAV_PROGRESS_REDIRECT_FLOOR);
                }
                if state.gui && is_active {
                    state.update_nav_progress(ZBROWSER_NAV_PROGRESS_REDIRECT_FLOOR);
                }
            }
            WEBKIT_LOAD_COMMITTED => {
                if let Some(tab) = state.tabs.iter_mut().find(|t| t.view == view) {
                    tab.main_frame_committed = true;
                    tab.last_sanitized_uri.clear();
                }
                if state.gui {
                    let (committed_url, _) = state.tab_url_and_title(view);
                    if !(committed_url.starts_with("http://")
                        || committed_url.starts_with("https://"))
                    {
                        if let Some(tab) = state.tabs.iter_mut().find(|t| t.view == view) {
                            tab.page_bg = None;
                        }
                        apply_webview_background(&state.api, view, &state.theme);
                    }
                    apply_viewport_corners(state.api, view, true, &state.theme);
                    state.apply_saved_zoom_for_view(view);
                    if is_active {
                        state.trigger_nav_veil(1.0, ZBROWSER_NAV_TRANSITION_MS);
                        state.sync_shield_badge_ui();
                    }
                }
            }
            WEBKIT_LOAD_FINISHED => {
                let (loaded_url, loaded_title) = state.tab_url_and_title(view);
                let is_http =
                    loaded_url.starts_with("http://") || loaded_url.starts_with("https://");
                let mut isolated_tab = false;
                let mut tab_muted = false;
                let mut prev_referrer: Option<String> = None;
                if let Some(tab) = state.tabs.iter_mut().find(|t| t.view == view) {
                    tab.main_frame_committed = true;
                    tab.is_loading = false;
                    tab.load_progress = 1.0;
                    if is_http {
                        tab.crash_count = 0;
                        if !tab.previous_url.is_empty() && tab.previous_url != loaded_url {
                            prev_referrer = Some(tab.previous_url.clone());
                        }
                        tab.previous_url = loaded_url.clone();
                    }
                    isolated_tab = tab.isolated;
                    tab_muted = tab.muted;
                }
                if state.debug_logging {
                    send_json_event(json!({
                        "event": "debug_load_finished",
                        "url": loaded_url,
                        "title": loaded_title,
                        "remember_sessions": state.remember_sessions,
                    }));
                }
                if !state.gui {
                    return;
                }
                state.schedule_sidebar_tabs_sync();
                if is_http {
                    sample_page_bg_async(state.api, view);
                    // Cached O(1) no-op in `human_core.js` if corner host stayed intact during hydration.
                    apply_viewport_corners(state.api, view, true, &state.theme);
                } else {
                    if let Some(tab) = state.tabs.iter_mut().find(|t| t.view == view) {
                        tab.page_bg = None;
                    }
                    apply_webview_background(&state.api, view, &state.theme);
                }
                if tab_muted {
                    fire_and_forget_js(
                        state.api,
                        view,
                        "((zb) => zb && zb.setTabMuted && zb.setTabMuted(true))(window.__zbrowser || window.__zbrowser_core)",
                    );
                }
                if is_active {
                    state.finish_nav_progress();
                    update_header_progress(&state.api, &state.chrome, 0.0);
                    update_reload_button_loading(
                        &state.api,
                        &state.chrome,
                        &state.theme,
                        &state.icon_pack,
                        false,
                    );
                    state.sync_shield_badge_ui();
                    if state.devtools_open {
                        state.refresh_devtools_snapshot();
                    }
                }
                if state.standalone
                    && state.save_history
                    && !state.private_mode
                    && !isolated_tab
                    && is_http
                {
                    state.queue_history_visit(loaded_url, loaded_title, prev_referrer);
                }
                if is_http {
                    state.session_checkpoint_dirty = true;
                }
                if is_active && is_site_perm_bar_visible(&state.api, &state.chrome) {
                    state.open_site_perm_bar();
                }
                if let Some(ref cfg_json) = state.overlay_config_json {
                    let expr = format!(
                        "window.__zbrowser && window.__zbrowser.configureOverlay && window.__zbrowser.configureOverlay({cfg_json})"
                    );
                    fire_and_forget_agent_js(state.api, view, &expr, true);
                }
            }
            _ => {}
        }
    });
}

fn on_tracker_filter_ready(filter: *mut c_void) {
    if filter.is_null() {
        return;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.compiled_filter.is_null()
            && let Some(unref_f) = state.api.webkit_user_content_filter_unref
        {
            unsafe { unref_f(state.compiled_filter) };
        }
        state.compiled_filter = filter;
        if let Some(add_filter) = state.api.webkit_user_content_manager_add_filter {
            unsafe {
                add_filter(state.user_content, filter);
                for tab in &state.tabs {
                    if !tab.ephemeral_ucm.is_null() {
                        add_filter(tab.ephemeral_ucm, filter);
                    }
                }
                for crt in state.containers.values() {
                    if !crt.ucm.is_null() {
                        add_filter(crt.ucm, filter);
                    }
                }
            }
        }
    });
}

fn on_headless_asset_filter_ready(filter: *mut c_void) {
    if filter.is_null() {
        return;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.headless_asset_filter.is_null()
            && let Some(unref_f) = state.api.webkit_user_content_filter_unref
        {
            unsafe { unref_f(state.headless_asset_filter) };
        }
        state.headless_asset_filter = filter;
        state.sync_headless_asset_filter();
    });
}

fn apply_webview_background(api: &WebKitApi, view: *mut c_void, theme: &BrowserThemeColors) {
    if view.is_null() {
        return;
    }
    let Some(set_bg) = api.webkit_web_view_set_background_color else {
        return;
    };
    let (r, g, b) = parse_hex_rgb(&theme.bg).unwrap_or((10, 10, 11));
    let rgba = GdkRGBA {
        red: f64::from(r) / 255.0,
        green: f64::from(g) / 255.0,
        blue: f64::from(b) / 255.0,
        alpha: 1.0,
    };
    unsafe { set_bg(view, &rgba) };
}

/// Asynchronously queries the page's computed opaque canvas background color and updates
/// `webkit_web_view_set_background_color` so 1-shot side-by-side resizes (sidebar & DevTools)
/// blend seamlessly into both light and dark webpages (matching Firefox's canvas clear color).
fn sample_page_bg_async(api: WebKitApi, view: *mut c_void) {
    if view.is_null() || api.webkit_web_view_set_background_color.is_none() {
        return;
    }
    let body = "return (window.__zbrowser_core && window.__zbrowser_core.pageBg) ? window.__zbrowser_core.pageBg() : null;";
    let c_body = WebKitApi::cstring(body);
    let ctx = Box::new(api);
    unsafe {
        (api.webkit_web_view_call_async_javascript_function)(
            view,
            c_body.as_ptr(),
            -1,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            on_page_bg_sampled,
            Box::into_raw(ctx) as *mut c_void,
        );
    }
}

extern "C" fn on_page_bg_sampled(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let api = unsafe { *Box::from_raw(user_data as *mut WebKitApi) };
    let mut err: *mut GError = ptr::null_mut();
    let jsc_val = unsafe {
        (api.webkit_web_view_call_async_javascript_function_finish)(source_obj, res, &mut err)
    };
    if !err.is_null() {
        let _ = unsafe { api.take_gerror(err) };
    }
    let raw_json: Option<String> = if !jsc_val.is_null() {
        let out = unsafe {
            if (api.jsc_value_is_undefined)(jsc_val) != 0 {
                None
            } else {
                let p = (api.jsc_value_to_json)(jsc_val, 0);
                if p.is_null() {
                    None
                } else {
                    let s = WebKitApi::cstr_to_string(p);
                    (api.g_free)(p as *mut c_void);
                    Some(s)
                }
            }
        };
        unsafe { (api.g_object_unref)(jsc_val) };
        out
    } else {
        None
    };
    let Some(json_str) = raw_json else {
        return;
    };
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(&json_str) else {
        return;
    };
    let (Some(r), Some(g), Some(b)) = (
        obj.get("r").and_then(Value::as_f64),
        obj.get("g").and_then(Value::as_f64),
        obj.get("b").and_then(Value::as_f64),
    ) else {
        return;
    };
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.gui {
            return;
        }
        let Some(tab) = state.tabs.iter_mut().find(|t| t.view == source_obj) else {
            return;
        };
        let rn = (r / 255.0).clamp(0.0, 1.0);
        let gn = (g / 255.0).clamp(0.0, 1.0);
        let bn = (b / 255.0).clamp(0.0, 1.0);
        tab.page_bg = Some((rn, gn, bn));
        if let Some(set_bg) = state.api.webkit_web_view_set_background_color {
            let rgba = GdkRGBA {
                red: rn,
                green: gn,
                blue: bn,
                alpha: 1.0,
            };
            unsafe { set_bg(source_obj, &rgba) };
        }
    });
}

/// Pre-draw hook on every tab `WebKitWebView`: paints the page's real computed background color
/// (`tab.page_bg`) before WebKit blits its backing store so any transient resize gutter (OS window
/// drag, DevTools close, or fallback) never flashes a mismatched `#0a0a0b` void.
extern "C" fn on_view_draw(view: *mut c_void, cr: *mut c_void, _user: *mut c_void) -> GBoolean {
    if view.is_null() || cr.is_null() {
        return 0;
    }
    ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(state) = borrow.as_ref() else {
            return;
        };
        if !state.gui {
            return;
        }
        if let (Some(set_rgba), Some(paint)) =
            (state.api.cairo_set_source_rgba, state.api.cairo_paint)
            && let Some(tab) = state.tabs.iter().find(|t| t.view == view)
            && let Some((r, g, b)) = tab.page_bg
        {
            unsafe {
                set_rgba(cr, r, g, b, 1.0);
                paint(cr);
            }
        }
    });
    0
}

extern "C" fn on_shell_bg_draw(
    widget: *mut c_void,
    cr: *mut c_void,
    _user: *mut c_void,
) -> GBoolean {
    if widget.is_null() || cr.is_null() {
        return 0;
    }
    ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(state) = borrow.as_ref() else {
            return;
        };
        if !state.gui {
            return;
        }
        if state.shell_bg.mode != "animated" && state.shell_bg.mode != "image" {
            return;
        }
        let mut alloc = GtkAllocation {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
        if let Some(get_alloc) = state.api.gtk_widget_get_allocation {
            unsafe { get_alloc(widget, &mut alloc) };
        }
        let w = f64::from(alloc.width.max(1));
        let h = f64::from(alloc.height.max(1));
        if state.shell_bg.mode == "image" {
            draw_shell_image_bg_cairo(
                &state.api,
                cr,
                w,
                h,
                state.shell_bg_pixbuf,
                &state.theme,
                state.shell_bg.dim,
            );
            return;
        }
        let t = state.shell_bg_anim_start.elapsed().as_secs_f64();
        if !state.shell_custom_layers.is_empty() {
            draw_shell_custom_layers_cairo(
                &state.api,
                cr,
                w,
                h,
                &state.theme,
                &state.shell_custom_layers,
                state.shell_bg.dim,
                t,
            );
        } else {
            draw_shell_animated_bg_cairo(&state.api, cr, w, h, &state.theme, &state.shell_bg, t);
        }
    });
    0
}

extern "C" fn on_shell_bg_anim_tick(_user: *mut c_void) -> GBoolean {
    let mut keep_going = false;
    ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(state) = borrow.as_ref() else {
            return;
        };
        if !state.gui || state.shell_bg.mode != "animated" {
            return;
        }
        keep_going = true;
        state.queue_shell_bg_redraw();
    });
    match keep_going {
        true => G_SOURCE_CONTINUE,
        false => G_SOURCE_REMOVE,
    }
}

struct ShellBgImageReadyMsg {
    url: String,
    path: PathBuf,
}

extern "C" fn on_shell_bg_image_ready(user_data: *mut c_void) -> GBoolean {
    if user_data.is_null() {
        return G_SOURCE_REMOVE;
    }
    let msg = unsafe { *Box::from_raw(user_data as *mut ShellBgImageReadyMsg) };
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if state.shell_bg.mode == "image" && state.shell_bg.image_url.trim() == msg.url {
            state.shell_bg_image_path = Some(msg.path);
            state.reload_shell_bg_pixbuf();
            let font = resolve_font_spec(&state.data_dir, &state.font_preset);
            apply_theme_css_full(
                &state.api,
                state.chrome.css_provider,
                &state.theme,
                &state.font_preset,
                Some(&font.gtk_family),
                &state.shell_bg,
                state.shell_bg_image_path.as_deref(),
                &state.search_bar_cfg,
                &state.tabs_ui_cfg,
            );
            state.queue_shell_bg_redraw();
        }
    });
    G_SOURCE_REMOVE
}

struct RemoteImageImportReadyMsg {
    target: String,
    asset_uri: Option<String>,
}

extern "C" fn on_remote_image_import_ready(user_data: *mut c_void) -> GBoolean {
    if user_data.is_null() {
        return G_SOURCE_REMOVE;
    }
    let msg = unsafe { *Box::from_raw(user_data as *mut RemoteImageImportReadyMsg) };
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let cfg_path = state.effective_config_path();
        if let Some(uri) = msg.asset_uri {
            let params = json!({
                "op": "image_import",
                "source": uri,
                "target": msg.target,
            });
            if let Ok(effect) = execute_customize_op(&state.data_dir, &cfg_path, &params) {
                state.apply_customize_effect(effect);
            }
        } else {
            let loaded = StandaloneBrowserSettings::load_or_default(&cfg_path);
            state.sync_open_settings_tabs(&loaded.browser, Some("Could not download image from URL"));
        }
    });
    G_SOURCE_REMOVE
}

extern "C" fn on_home_feeds_ready(user_data: *mut c_void) -> GBoolean {
    if user_data.is_null() {
        return G_SOURCE_REMOVE;
    }
    let feeds = unsafe { *Box::from_raw(user_data as *mut Value) };
    ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(state) = borrow.as_ref() else {
            return;
        };
        let safe = safe_json_for_script(&feeds);
        let expr = format!(
            "(() => {{ if (window.__zenkoSyncHomeFeeds) window.__zenkoSyncHomeFeeds({safe}); }})()"
        );
        for tab in &state.tabs {
            if !tab.view.is_null() {
                let (u, _) = state.tab_url_and_title(tab.view);
                if u.starts_with(ZBROWSER_START_PAGE_URI) {
                    fire_and_forget_js(state.api, tab.view, &expr);
                }
            }
        }
    });
    G_SOURCE_REMOVE
}

extern "C" fn on_geo_cities_ready(user_data: *mut c_void) -> GBoolean {
    if user_data.is_null() {
        return G_SOURCE_REMOVE;
    }
    let cities = unsafe { *Box::from_raw(user_data as *mut Vec<Value>) };
    ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(state) = borrow.as_ref() else {
            return;
        };
        let safe = safe_json_for_script(&json!(cities));
        let expr = format!(
            "(() => {{ if (window.__zenkoSyncGeoCities) window.__zenkoSyncGeoCities({safe}); }})()"
        );
        for tab in &state.tabs {
            if !tab.view.is_null() {
                let (u, _) = state.tab_url_and_title(tab.view);
                if u.starts_with(ZBROWSER_START_PAGE_URI) {
                    fire_and_forget_js(state.api, tab.view, &expr);
                }
            }
        }
    });
    G_SOURCE_REMOVE
}

extern "C" fn on_devtools_stage_draw(
    _widget: *mut c_void,
    cr: *mut c_void,
    _user: *mut c_void,
) -> GBoolean {
    if cr.is_null() {
        return 0;
    }
    ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(state) = borrow.as_ref() else {
            return;
        };
        if !state.gui {
            return;
        }
        if let (Some(set_rgba), Some(paint)) =
            (state.api.cairo_set_source_rgba, state.api.cairo_paint)
        {
            let (r, g, b) = parse_hex_rgb(&state.theme.bg).unwrap_or((10, 10, 11));
            unsafe {
                set_rgba(
                    cr,
                    f64::from(r) / 255.0,
                    f64::from(g) / 255.0,
                    f64::from(b) / 255.0,
                    state.devtools_opacity.clamp(0.0, 1.0),
                );
                paint(cr);
            }
        }
    });
    0
}

extern "C" fn on_devtools_spacer_allocate(
    _widget: *mut c_void,
    alloc: *mut GtkAllocation,
    _user: *mut c_void,
) {
    if alloc.is_null() {
        return;
    }
    let (w, h) = unsafe { ((*alloc).width, (*alloc).height) };
    if w <= 1 || h <= 1 {
        return;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.gui
            || !state.devtools_open
            || state.devtools_anim.is_some()
            || state.pending_devtools_close.is_some()
        {
            return;
        }
        if state.last_dt_spacer_geom != (w, h) {
            state.last_dt_spacer_geom = (w, h);
            state.schedule_devtools_spacer_sync();
        }
    });
}

extern "C" fn on_devtools_spacer_sync_idle(_user_data: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.devtools_sync_idle = 0;
        state.sync_devtools_to_spacer();
    });
    G_SOURCE_REMOVE
}

extern "C" fn on_viewport_stage_allocate(
    _widget: *mut c_void,
    alloc: *mut GtkAllocation,
    _user: *mut c_void,
) {
    if alloc.is_null() {
        return;
    }
    let (w, h) = unsafe { ((*alloc).width, (*alloc).height) };
    if w <= 0 || h <= 0 {
        return;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.gui {
            return;
        }
        if state.stage_width != w || state.stage_height != h {
            state.stage_width = w;
            state.stage_height = h;
            state.schedule_stage_sync();
        }
    });
}

extern "C" fn on_stage_sync_idle(_user_data: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.stage_sync_idle = 0;
        if !state.gui || state.chrome.viewport_stage.is_null() {
            return;
        }
        if let Some(get_alloc) = state.api.gtk_widget_get_allocation {
            let mut alloc = GtkAllocation {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
            };
            unsafe { get_alloc(state.chrome.viewport_stage, &mut alloc) };
            if alloc.width > 1 && alloc.height > 1 {
                state.stage_width = alloc.width;
                state.stage_height = alloc.height;
            }
        }
        state.sync_viewport_stage_layout();
    });
    G_SOURCE_REMOVE
}

extern "C" fn on_sidebar_close_sync_done(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let ctx = unsafe { *Box::from_raw(user_data as *mut SidebarCloseSyncCtx) };
    let mut err: *mut GError = ptr::null_mut();
    let val = unsafe {
        (ctx.api.webkit_web_view_call_async_javascript_function_finish)(source_obj, res, &mut err)
    };
    if !err.is_null() {
        let _ = unsafe { ctx.api.take_gerror(err) };
    }
    if !val.is_null() {
        unsafe { (ctx.api.g_object_unref)(val) };
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if state
            .pending_sidebar_close
            .as_ref()
            .is_some_and(|p| p.generation == ctx.generation)
        {
            state.finish_pending_sidebar_close();
        }
    });
}

extern "C" fn on_sidebar_close_sync_timeout(_user_data: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return G_SOURCE_REMOVE;
        };
        let Some(state) = borrow.as_mut() else {
            return G_SOURCE_REMOVE;
        };
        if let Some(ref mut pending) = state.pending_sidebar_close {
            pending.timeout_id = 0;
        }
        state.finish_pending_sidebar_close();
        G_SOURCE_REMOVE
    })
}

extern "C" fn on_devtools_close_sync_done(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let ctx = unsafe { *Box::from_raw(user_data as *mut DevToolsCloseSyncCtx) };
    let mut err: *mut GError = ptr::null_mut();
    let val = unsafe {
        (ctx.api.webkit_web_view_call_async_javascript_function_finish)(source_obj, res, &mut err)
    };
    if !err.is_null() {
        let _ = unsafe { ctx.api.take_gerror(err) };
    }
    if !val.is_null() {
        unsafe { (ctx.api.g_object_unref)(val) };
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if state
            .pending_devtools_close
            .as_ref()
            .is_some_and(|p| p.generation == ctx.generation)
        {
            state.finish_pending_devtools_close();
        }
    });
}

extern "C" fn on_devtools_close_sync_timeout(_user_data: *mut c_void) -> GBoolean {
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return G_SOURCE_REMOVE;
        };
        let Some(state) = borrow.as_mut() else {
            return G_SOURCE_REMOVE;
        };
        if let Some(ref mut pending) = state.pending_devtools_close {
            pending.timeout_id = 0;
        }
        state.finish_pending_devtools_close();
        G_SOURCE_REMOVE
    })
}

fn apply_transparent_webview_background(api: &WebKitApi, view: *mut c_void) {
    let Some(set_bg) = api.webkit_web_view_set_background_color else {
        return;
    };
    let rgba = GdkRGBA {
        red: 0.0,
        green: 0.0,
        blue: 0.0,
        alpha: 0.0,
    };
    unsafe { set_bg(view, &rgba) };
}

fn apply_webkit_settings(
    api: &WebKitApi,
    settings: *mut c_void,
    gui: bool,
    webgl: bool,
    disable_gpu: bool,
    block_images: bool,
    enable_bfcache: bool,
) {
    let gpu_accel = (gui && !disable_gpu) || webgl;
    unsafe {
        if let Some(set_pc) = api.webkit_settings_set_enable_page_cache {
            set_pc(settings, i32::from(gui && enable_bfcache));
        }
        if let Some(set_hw) = api.webkit_settings_set_hardware_acceleration_policy {
            // Desktop GUI keeps persistent accelerated compositing (`ALWAYS`) so WebKit2GTK 2.52
            // never tears down/rebuilds GPU backing stores mid-resize or mid-YouTube video playback.
            let policy = match (gui && !disable_gpu, webgl) {
                (true, _) => WEBKIT_HARDWARE_ACCELERATION_POLICY_ALWAYS,
                (false, true) => WEBKIT_HARDWARE_ACCELERATION_POLICY_ON_DEMAND,
                (false, false) => WEBKIT_HARDWARE_ACCELERATION_POLICY_NEVER,
            };
            set_hw(settings, policy);
        }
        (api.webkit_settings_set_auto_load_images)(settings, i32::from(!(block_images && !gui)));
        if let Some(set_gl) = api.webkit_settings_set_enable_webgl {
            set_gl(settings, i32::from(gpu_accel));
        }
        if let Some(set_2d) = api.webkit_settings_set_enable_2d_canvas_acceleration {
            set_2d(settings, i32::from(gpu_accel));
        }
        if let Some(set_media) = api.webkit_settings_set_enable_media {
            set_media(settings, 1);
        }
        // Keep MSE, WebAudio, and Media Capabilities enabled even before a headless -> GUI switch
        // so players never boot crippled when a tab transitions to a visible window (headless
        // already blocks media downloads at the native C++ content-filter layer).
        if let Some(set_ms) = api.webkit_settings_set_enable_mediasource {
            set_ms(settings, 1);
        }
        if let Some(set_mc) = api.webkit_settings_set_enable_media_capabilities {
            set_mc(settings, 1);
        }
        if let Some(set_stream) = api.webkit_settings_set_enable_media_stream {
            set_stream(settings, 0);
        }
        if let Some(set_inline) = api.webkit_settings_set_media_playback_allows_inline {
            set_inline(settings, 1);
        }
        if let Some(set_gesture) = api.webkit_settings_set_media_playback_requires_user_gesture {
            set_gesture(settings, i32::from(!gui));
        }
        if let Some(set_wa) = api.webkit_settings_set_enable_webaudio {
            set_wa(settings, 1);
        }
        if let Some(set_em) = api.webkit_settings_set_enable_encrypted_media {
            set_em(settings, i32::from(gui));
        }
        if let Some(set_smooth) = api.webkit_settings_set_enable_smooth_scrolling {
            set_smooth(settings, i32::from(gui));
        }
        if let Some(set_dev) = api.webkit_settings_set_enable_developer_extras {
            // Keep WebKit's legacy unthemed C++ Inspector disabled so F12, Ctrl+Shift+I,
            // and right-click -> Inspect Element all route to unified themed Zenko DevTools.
            set_dev(settings, 0);
        }
        if let Some(set_dns) = api.webkit_settings_set_enable_dns_prefetching {
            set_dns(settings, 0);
        }
        if let Some(set_gest) = api.webkit_settings_set_enable_back_forward_navigation_gestures {
            set_gest(settings, 0);
        }
        if let Some(set_appcache) = api.webkit_settings_set_enable_offline_web_application_cache {
            set_appcache(settings, 0);
        }
        if let Some(set_pop) = api.webkit_settings_set_javascript_can_open_windows_automatically {
            // Block unsolicited script-opened popups and ad-redirect windows.
            set_pop(settings, 0);
        }
        if let Some(set_rtc) = api.webkit_settings_set_enable_webrtc {
            // Prevent WebRTC ICE/STUN local IP leakage in both human & AI sessions.
            set_rtc(settings, 0);
        }
        if let Some(set_ua) = api.webkit_settings_set_user_agent {
            let ua_c = WebKitApi::cstring(ZBROWSER_WEBKIT_DEFAULT_USER_AGENT);
            set_ua(settings, ua_c.as_ptr());
        }
    }
}

extern "C" fn on_script_dialog(
    view: *mut c_void,
    dialog: *mut c_void,
    _user: *mut c_void,
) -> GBoolean {
    if dialog.is_null() {
        return 0;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return 0;
        };
        let Some(state) = borrow.as_mut() else {
            return 0;
        };
        let (Some(ref_fn), Some(type_fn), Some(msg_fn)) = (
            state.api.webkit_script_dialog_ref,
            state.api.webkit_script_dialog_get_dialog_type,
            state.api.webkit_script_dialog_get_message,
        ) else {
            return 0;
        };
        unsafe {
            if let Some(prev) = state.pending_dialog.take() {
                if let Some(close_fn) = state.api.webkit_script_dialog_close {
                    close_fn(prev.ptr);
                }
                if let Some(unref_fn) = state.api.webkit_script_dialog_unref {
                    unref_fn(prev.ptr);
                }
            }
            let held = ref_fn(dialog);
            let raw_ty = type_fn(held);
            let dtype = match raw_ty {
                WEBKIT_SCRIPT_DIALOG_CONFIRM => "confirm",
                WEBKIT_SCRIPT_DIALOG_PROMPT => "prompt",
                WEBKIT_SCRIPT_DIALOG_BEFORE_UNLOAD_CONFIRM => "beforeunload",
                WEBKIT_SCRIPT_DIALOG_ALERT => "alert",
                _ => "alert",
            }
            .to_string();
            let message = WebKitApi::cstr_to_string(msg_fn(held));
            let (url, _) = state.tab_url_and_title(view);
            // Auto-accept `beforeunload` immediately so navigation never stalls; hold others for explicit API.
            if raw_ty == WEBKIT_SCRIPT_DIALOG_BEFORE_UNLOAD_CONFIRM {
                if let Some(f) = state.api.webkit_script_dialog_confirm_set_confirmed {
                    f(held, 1);
                }
                if let Some(close_fn) = state.api.webkit_script_dialog_close {
                    close_fn(held);
                }
                if let Some(unref_fn) = state.api.webkit_script_dialog_unref {
                    unref_fn(held);
                }
            } else {
                state.pending_dialog = Some(PendingScriptDialog {
                    ptr: held,
                    dialog_type: dtype.clone(),
                    message: message.clone(),
                    url: url.clone(),
                });
            }
            send_json_event(json!({
                "event": "script_dialog",
                "dialog_type": dtype,
                "message": message,
                "url": url,
            }));
        }
        1
    })
}

struct DownloadSignalCtx {
    dl_id: String,
}

extern "C" fn on_download_received_data(
    download: *mut c_void,
    _data_len: u64,
    user_data: *mut c_void,
) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const DownloadSignalCtx) };
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let bytes = state
            .api
            .webkit_download_get_received_data_length
            .map(|f| unsafe { f(download) })
            .unwrap_or(0);
        if let Some(entry) = state.downloads.iter_mut().find(|d| d.id == ctx.dl_id) {
            entry.received_bytes = bytes;
            if state.gui {
                let lbl = format!("↓ {} · {}", entry.filename, format_download_size(bytes));
                update_download_pill(&state.api, &state.chrome, Some(&lbl));
            }
        }
    });
}

extern "C" fn on_download_finished(download: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const DownloadSignalCtx) };
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let bytes = state
            .api
            .webkit_download_get_received_data_length
            .map(|f| unsafe { f(download) })
            .unwrap_or(0);
        if let Some(entry) = state.downloads.iter_mut().find(|d| d.id == ctx.dl_id) {
            entry.received_bytes = bytes;
            entry.state = "completed".into();
            // Enforce non-executable owner-only `0o600` mode on every downloaded file.
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let p = Path::new(&entry.saved_path);
                if p.exists() {
                    let _ = std::fs::set_permissions(
                        p,
                        std::fs::Permissions::from_mode(BROWSER_FILE_MODE_OWNER_ONLY),
                    );
                }
            }
            if state.gui {
                let risk = classify_download_filename(&entry.filename);
                let lbl = match risk {
                    DownloadRisk::ExecutableWarning => format!(
                        "⚠ Non-exec script/bin saved: {} ({})",
                        entry.filename,
                        format_download_size(bytes)
                    ),
                    DownloadRisk::Safe => {
                        format!("✓ {} ({})", entry.filename, format_download_size(bytes))
                    }
                };
                update_download_pill(&state.api, &state.chrome, Some(&lbl));
            }
        }
    });
}

extern "C" fn on_download_failed(
    _download: *mut c_void,
    _err: *mut GError,
    user_data: *mut c_void,
) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const DownloadSignalCtx) };
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if let Some(entry) = state.downloads.iter_mut().find(|d| d.id == ctx.dl_id) {
            entry.state = "failed".into();
            if state.gui {
                let lbl = format!("× {} failed", entry.filename);
                update_download_pill(&state.api, &state.chrome, Some(&lbl));
            }
        }
    });
}

extern "C" fn drop_download_ctx(data: *mut c_void, _closure: *mut c_void) {
    if !data.is_null() {
        let _ = unsafe { Box::from_raw(data as *mut DownloadSignalCtx) };
    }
}

fn sanitize_download_filename(raw_url: &str, seq: u64) -> String {
    let tail = raw_url
        .split('?')
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("");
    let clean: String = tail
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .take(80)
        .collect();
    if clean.is_empty() || clean.starts_with('.') {
        format!("download_{seq}.bin")
    } else {
        clean
    }
}

extern "C" fn on_download_started(_ctx: *mut c_void, download: *mut c_void, _user: *mut c_void) {
    if download.is_null() {
        return;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.next_dl_seq += 1;
        let seq = state.next_dl_seq;
        let url = match (
            state.api.webkit_download_get_request,
            state.api.webkit_uri_request_get_uri,
        ) {
            (Some(get_req), Some(get_uri)) => unsafe {
                let req = get_req(download);
                match req.is_null() {
                    true => String::new(),
                    false => WebKitApi::cstr_to_string(get_uri(req)),
                }
            },
            _ => String::new(),
        };
        let (filename, dest_path) = match state.pending_bulk_downloads.remove(&url) {
            Some(custom_path) => {
                if let Some(parent) = custom_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let fname = custom_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(String::from)
                    .unwrap_or_else(|| sanitize_download_filename(&url, seq));
                (fname, custom_path)
            }
            None => {
                let fname = sanitize_download_filename(&url, seq);
                let _ = std::fs::create_dir_all(&state.downloads_dir);
                let dp = state.downloads_dir.join(&fname);
                (fname, dp)
            }
        };
        let dest_uri = format!("file://{}", dest_path.display());
        if let Some(set_dest) = state.api.webkit_download_set_destination {
            let c_uri = WebKitApi::cstring(&dest_uri);
            unsafe { set_dest(download, c_uri.as_ptr()) };
        }
        let dl_id = format!("wk-dl-{seq}");
        if state.gui {
            let lbl = format!("↓ {filename}");
            update_download_pill(&state.api, &state.chrome, Some(&lbl));
        }
        state.downloads.push(TrackedDownload {
            id: dl_id.clone(),
            url,
            filename,
            saved_path: dest_path.display().to_string(),
            received_bytes: 0,
            state: "in_progress".into(),
        });
        if state.downloads.len() > 64 {
            state.downloads.remove(0);
        }

        let sig_recv = WebKitApi::cstring("received-data");
        let sig_fin = WebKitApi::cstring("finished");
        let sig_fail = WebKitApi::cstring("failed");
        unsafe {
            (state.api.g_signal_connect_data)(
                download,
                sig_recv.as_ptr(),
                on_download_received_data as *const c_void,
                Box::into_raw(Box::new(DownloadSignalCtx {
                    dl_id: dl_id.clone(),
                })) as *mut c_void,
                drop_download_ctx as *const c_void,
                0,
            );
            (state.api.g_signal_connect_data)(
                download,
                sig_fin.as_ptr(),
                on_download_finished as *const c_void,
                Box::into_raw(Box::new(DownloadSignalCtx {
                    dl_id: dl_id.clone(),
                })) as *mut c_void,
                drop_download_ctx as *const c_void,
                0,
            );
            (state.api.g_signal_connect_data)(
                download,
                sig_fail.as_ptr(),
                on_download_failed as *const c_void,
                Box::into_raw(Box::new(DownloadSignalCtx { dl_id })) as *mut c_void,
                drop_download_ctx as *const c_void,
                0,
            );
        }
    });
}

/// Native permission-request gate (`camera`, `microphone`, `geolocation`, `notifications`,
/// `clipboard`): strictly denies unsolicited prompts in headless/AI sessions and respects
/// user-saved per-site permissions (`browser_site_permissions.json`) in human GUI sessions.
extern "C" fn on_view_permission_request(
    view: *mut c_void,
    request: *mut c_void,
    _user_data: *mut c_void,
) -> GBoolean {
    if request.is_null() {
        return 0;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return 0;
        };
        let Some(state) = borrow.as_mut() else {
            return 0;
        };
        let perm_kind: &'static str = if let Some(is_a) = state.api.g_type_check_instance_is_a {
            unsafe {
                if state
                    .api
                    .webkit_geolocation_permission_request_get_type
                    .is_some_and(|gt| is_a(request, gt()) != 0)
                {
                    "location"
                } else if state
                    .api
                    .webkit_user_media_permission_request_get_type
                    .is_some_and(|gt| is_a(request, gt()) != 0)
                {
                    "user_media"
                } else if state
                    .api
                    .webkit_notification_permission_request_get_type
                    .is_some_and(|gt| is_a(request, gt()) != 0)
                {
                    "notifications"
                } else if state
                    .api
                    .webkit_clipboard_permission_request_get_type
                    .is_some_and(|gt| is_a(request, gt()) != 0)
                {
                    "clipboard"
                } else {
                    "unknown"
                }
            }
        } else {
            "unknown"
        };

        let host = if !view.is_null() {
            let (u, _) = state.tab_url_and_title(view);
            extract_url_host(&u).unwrap_or_default()
        } else {
            String::new()
        };

        let allowed = state.gui
            && !host.is_empty()
            && match perm_kind {
                "user_media" => {
                    state.site_permissions.get(&host, "camera") == "allow"
                        || state.site_permissions.get(&host, "microphone") == "allow"
                }
                "location" | "notifications" | "clipboard" => {
                    state.site_permissions.get(&host, perm_kind) == "allow"
                }
                _ => false,
            };

        if allowed
            && let Some(allow_fn) = state.api.webkit_permission_request_allow
        {
            unsafe { allow_fn(request) };
            return 1;
        }
        if let Some(deny) = state.api.webkit_permission_request_deny {
            unsafe { deny(request) };
            state.permissions_blocked_count = state.permissions_blocked_count.saturating_add(1);
            if state.gui && !host.is_empty() {
                update_download_pill(
                    &state.api,
                    &state.chrome,
                    Some(&format!(
                        "⊘ Blocked {perm_kind} on {host} — click ⚙ in URL bar to allow"
                    )),
                );
            }
            return 1;
        }
        0
    })
}

extern "C" fn on_vault_script_message(
    _ucm: *mut c_void,
    js_result: *mut c_void,
    _user_data: *mut c_void,
) {
    if js_result.is_null() {
        return;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.gui || state.private_mode {
            return;
        }
        let Some(active_view) = state.active_view() else {
            return;
        };
        // Authoritatively derive origin & domain from WebKit native URI — NEVER trust JS-supplied domain/URL!
        let (live_uri, _) = state.tab_url_and_title(active_view);
        let Some(canon) = canonical_origin(&live_uri) else {
            return;
        };
        if !canon.is_secure_context {
            return;
        }
        let Some(get_val) = state.api.webkit_javascript_result_get_js_value else {
            return;
        };
        let parsed: Option<Value> = unsafe {
            let jsc_val = get_val(js_result);
            if jsc_val.is_null() || (state.api.jsc_value_is_undefined)(jsc_val) != 0 {
                None
            } else {
                let raw_ptr = (state.api.jsc_value_to_json)(jsc_val, 0);
                if raw_ptr.is_null() {
                    None
                } else {
                    let s = Zeroizing::new(WebKitApi::cstr_to_string(raw_ptr));
                    (state.api.g_free)(raw_ptr as *mut c_void);
                    serde_json::from_str::<Value>(s.as_str()).ok()
                }
            }
        };
        let Some(obj) = parsed.as_ref().and_then(Value::as_object) else {
            return;
        };
        if obj.get("is_top_frame").and_then(Value::as_bool) == Some(false) {
            return;
        }
        let username = obj
            .get("username")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let password = Zeroizing::new(
            obj.get("password")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        );
        if username.is_empty() || password.is_empty() {
            return;
        }
        let clean_url = sanitize_credential_meta_url(&live_uri);
        let domain = canon.host.trim_start_matches("www.").to_string();
        state.offer_vault_login_prompt(PendingVaultLogin {
            url: clean_url,
            origin: canon.origin,
            domain,
            username,
            password,
            captured_at: Instant::now(),
        });
    });
}

fn is_trusted_internal_uri(uri: &str) -> bool {
    let trimmed = uri.trim();
    trimmed.starts_with(ZBROWSER_START_PAGE_URI)
        || trimmed.starts_with(ZBROWSER_BOOKMARKS_PAGE_URI)
        || trimmed.starts_with(ZBROWSER_SETTINGS_PAGE_URI)
        || trimmed.starts_with(ZBROWSER_HISTORY_PAGE_URI)
        || trimmed.starts_with(ZBROWSER_CRASH_PAGE_URI)
        || trimmed.starts_with(ZBROWSER_ERROR_PAGE_URI)
        || trimmed.starts_with(ZBROWSER_READER_PAGE_URI)
        || trimmed.starts_with(ZBROWSER_FOCUS_PAGE_URI)
        || trimmed.starts_with(ZBROWSER_DEVTOOLS_PAGE_URI)
}

/// Pushes a JS snippet directly to the trusted `zenko://devtools` view (no `bridge.js` guard).
fn push_js_to_devtools_view(api: WebKitApi, dt_view: *mut c_void, body: &str) {
    if dt_view.is_null() {
        return;
    }
    let c_body = WebKitApi::cstring(body);
    let ctx = Box::new(api);
    unsafe {
        (api.webkit_web_view_call_async_javascript_function)(
            dt_view,
            c_body.as_ptr(),
            -1,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            on_overlay_reinject_done,
            Box::into_raw(ctx) as *mut c_void,
        );
    }
}

enum RpcStudioKind {
    Tech,
    TechV2,
    Seo,
    SeoPro,
    A11y,
    Json {
        jsonpath: Option<String>,
    },
    Palette,
    Assets {
        format_filter: Option<String>,
        min_width: u32,
    },
    Typography,
    RawValue,
}

fn build_json_studio_payload(
    raw_str: &str,
    jsonpath: Option<&str>,
    include_raw: bool,
    theme: &BrowserThemeColors,
) -> Value {
    let trimmed = raw_str.trim();
    if trimmed.is_empty() {
        return json!({ "ok": false, "error": "No JSON content found on page. Paste JSON above and click Run." });
    }
    let parsed: Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(e) => return json!({ "ok": false, "error": format!("Invalid JSON: {e}") }),
    };
    let matches = match jsonpath.map(str::trim).filter(|s| !s.is_empty()) {
        Some(expr) => match query_jsonpath(&parsed, expr) {
            Ok(hits) => Some(hits),
            Err(e) => return json!({ "ok": false, "error": format!("JSONPath error: {e}") }),
        },
        None => None,
    };
    let table = flatten_json_table(&parsed, 200);
    let csv = table.as_ref().map(json_table_to_csv);
    let mut semantic_hints: Vec<Value> = Vec::new();
    fn walk_hints(v: &Value, path: &str, out: &mut Vec<Value>) {
        if out.len() >= 24 {
            return;
        }
        match v {
            Value::String(s) => {
                if let Some(h) = infer_json_semantic_hint(s) {
                    out.push(json!({
                        "path": path,
                        "value": s.chars().take(120).collect::<String>(),
                        "hint": h
                    }));
                }
            }
            Value::Array(arr) => {
                for (i, it) in arr.iter().take(40).enumerate() {
                    walk_hints(it, &format!("{path}[{i}]"), out);
                }
            }
            Value::Object(map) => {
                for (k, val) in map.iter().take(60) {
                    walk_hints(val, &format!("{path}.{k}"), out);
                }
            }
            _ => {}
        }
    }
    walk_hints(&parsed, "$", &mut semantic_hints);

    let pretty = serde_json::to_string_pretty(&parsed)
        .unwrap_or_else(|_| trimmed.to_string())
        .chars()
        .take(160_000)
        .collect::<String>();
    let codegen = if trimmed.len() <= 131_072 {
        json!({
            "typescript": generate_typescript_interfaces(&parsed, "Root"),
            "rust": generate_rust_serde_structs(&parsed, "Root"),
            "json_schema": generate_json_schema(&parsed),
        })
    } else {
        json!({})
    };
    let graph_svg = generate_json_graph_svg(
        &parsed,
        &theme.bg,
        &theme.surface,
        &theme.border,
        &theme.text,
        &theme.muted,
        &theme.accent,
    );
    let mut out = json!({
        "ok": true,
        "size_bytes": trimmed.len(),
        "pretty": pretty,
        "matches": matches,
        "table": table,
        "csv": csv,
        "semantic_hints": semantic_hints,
        "codegen": codegen,
        "graph_svg": graph_svg,
    });
    if include_raw && let Some(obj) = out.as_object_mut() {
        obj.insert(
            "raw".into(),
            json!(trimmed.chars().take(200_000).collect::<String>()),
        );
    }
    out
}

extern "C" fn on_devtools_async_studio_idle(user_data: *mut c_void) -> GBoolean {
    if user_data.is_null() {
        return 0;
    }
    let (kind, payload) = unsafe { *Box::from_raw(user_data as *mut (String, Value)) };
    ENGINE.with(|cell| {
        if let Ok(borrow) = cell.try_borrow()
            && let Some(state) = borrow.as_ref()
            && state.devtools_open
            && !state.devtools_view.is_null()
        {
            let k_js = safe_json_for_script(&json!(kind));
            let p_js = safe_json_for_script(&payload);
            let picked_js = safe_json_for_script(&json!(state.picked_colors));
            let js = format!(
                "window.__zenkoDevtoolsStudio && window.__zenkoDevtoolsStudio({k_js}, {p_js}, {picked_js});"
            );
            push_js_to_devtools_view(state.api, state.devtools_view, &js);
        }
    });
    0
}

extern "C" fn on_rpc_async_result_idle(user_data: *mut c_void) -> GBoolean {
    if user_data.is_null() {
        return 0;
    }
    let (req_id, payload) = unsafe { *Box::from_raw(user_data as *mut (u64, Value)) };
    send_response(RpcResponse::ok(req_id, payload));
    0
}

enum DevToolsProbeKind {
    Snapshot,
    InspectNode,
    ElementPicker,
    ResolvePointAndInspect,
    ConsoleEval(String),
    RefreshAfterMutate,
    InspectAfterStyle(String),
    StudioScan(String),
    HoverToggle,
    EyedropperPick,
    FullPageScrollPrep {
        req_id: Option<u64>,
        downloads_dir: Option<PathBuf>,
    },
    RpcStudio {
        req_id: u64,
        kind: RpcStudioKind,
    },
}

struct ContextImageActionCtx {
    image_url: String,
    engine_id: Option<&'static str>,
}

extern "C" fn on_context_menu_image_action(
    _action: *mut c_void,
    _param: *mut c_void,
    user_data: *mut c_void,
) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const ContextImageActionCtx) };
    let img_url = ctx.image_url.clone();
    let engine_id = ctx.engine_id;
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        match engine_id {
            Some(eid) => {
                if let Some(search_url) = build_reverse_image_search_url(eid, &img_url) {
                    state.create_tab(Some(&search_url), false);
                }
            }
            None => {
                state.trigger_uri_download(&img_url);
            }
        }
    });
}

extern "C" fn drop_context_image_action_ctx(data: *mut c_void, _closure: *mut c_void) {
    if !data.is_null() {
        let _ = unsafe { Box::from_raw(data as *mut ContextImageActionCtx) };
    }
}

struct InspectPointCtx {
    x: f64,
    y: f64,
}

extern "C" fn on_context_menu_inspect_activate(
    _action: *mut c_void,
    _param: *mut c_void,
    user_data: *mut c_void,
) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const InspectPointCtx) };
    let (x, y) = (ctx.x, ctx.y);
    ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(state) = borrow.as_ref() else {
            return;
        };
        if let Some(av) = state.active_view() {
            let body = format!("return ({});", build_element_at_point_path_js(x, y));
            run_devtools_probe_async(
                state.api,
                av,
                &body,
                DevToolsProbeKind::ResolvePointAndInspect,
            );
        }
    });
}

extern "C" fn drop_inspect_point_ctx(data: *mut c_void, _closure: *mut c_void) {
    if !data.is_null() {
        let _ = unsafe { Box::from_raw(data as *mut InspectPointCtx) };
    }
}

struct ContextGlanceLinkCtx {
    link_uri: String,
}

extern "C" fn on_context_menu_glance_link(
    _action: *mut c_void,
    _param: *mut c_void,
    user_data: *mut c_void,
) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const ContextGlanceLinkCtx) };
    let uri = ctx.link_uri.clone();
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        if let Some(state) = borrow.as_mut() {
            let clean = sanitize_navigation_url(&uri, &state.navigation_privacy_options());
            state.open_glance_preview(&clean);
        }
    });
}

extern "C" fn drop_context_glance_link_ctx(user_data: *mut c_void, _closure: *mut c_void) {
    if !user_data.is_null() {
        unsafe {
            let _ = Box::from_raw(user_data as *mut ContextGlanceLinkCtx);
        }
    }
}

/// Unified right-click context menu hook: strips WebKit's legacy unthemed Inspector action,
/// appends native Image Reverse Search / Save Image actions when clicking an image, and appends
/// our themed Zenko DevTools "Inspect Element" action targeted at the clicked coordinates.
extern "C" fn on_view_context_menu(
    _view: *mut c_void,
    context_menu: *mut c_void,
    event_ptr: *mut c_void,
    hit_test: *mut c_void,
    _user_data: *mut c_void,
) -> GBoolean {
    if context_menu.is_null() {
        return 0;
    }
    ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(state) = borrow.as_ref() else {
            return;
        };
        if !state.gui {
            return;
        }
        unsafe {
            // Strip any legacy stock Inspect Element action so unthemed WebKit Inspector never appears.
            if let (
                Some(get_n),
                Some(get_at),
                Some(get_act),
                Some(rem_item),
            ) = (
                state.api.webkit_context_menu_get_n_items,
                state.api.webkit_context_menu_get_item_at_position,
                state.api.webkit_context_menu_item_get_stock_action,
                state.api.webkit_context_menu_remove,
            ) {
                let n = get_n(context_menu);
                for idx in (0..n).rev() {
                    let item = get_at(context_menu, idx);
                    if !item.is_null()
                        && get_act(item) == WEBKIT_CONTEXT_MENU_ACTION_INSPECT_ELEMENT
                    {
                        rem_item(context_menu, item);
                    }
                }
            }

            let (
                Some(action_new),
                Some(item_from_gaction),
                Some(menu_append),
            ) = (
                state.api.g_simple_action_new,
                state.api.webkit_context_menu_item_new_from_gaction,
                state.api.webkit_context_menu_append,
            ) else {
                return;
            };

            let (click_x, click_y) = if !event_ptr.is_null() {
                let ev = &*(event_ptr as *const GdkEventButton);
                match ev.event_type == GDK_BUTTON_PRESS {
                    true => (ev.x, ev.y),
                    false => (-1.0, -1.0),
                }
            } else {
                (-1.0, -1.0)
            };

            if let (Some(get_n), Some(sep_new)) = (
                state.api.webkit_context_menu_get_n_items,
                state.api.webkit_context_menu_item_new_separator,
            ) && get_n(context_menu) > 0
            {
                let sep = sep_new();
                if !sep.is_null() {
                    menu_append(context_menu, sep);
                }
            }

            let act_name = WebKitApi::cstring("zenko-inspect-element");
            let gact = action_new(act_name.as_ptr(), ptr::null());
            if gact.is_null() {
                return;
            }
            let sig_act = WebKitApi::cstring("activate");
            let ictx = Box::new(InspectPointCtx {
                x: click_x,
                y: click_y,
            });
            (state.api.g_signal_connect_data)(
                gact,
                sig_act.as_ptr(),
                on_context_menu_inspect_activate as *const c_void,
                Box::into_raw(ictx) as *mut c_void,
                drop_inspect_point_ctx as *const c_void,
                0,
            );
            let lbl = WebKitApi::cstring("Inspect Element");
            let item = item_from_gaction(gact, lbl.as_ptr(), ptr::null_mut());
            if !item.is_null() {
                menu_append(context_menu, item);
            }
            (state.api.g_object_unref)(gact);

            // Zen-style "Preview Link (Glance)" when right-clicking any HTTP(S) hyperlink
            if !hit_test.is_null()
                && let (Some(is_link), Some(get_link_uri)) = (
                    state.api.webkit_hit_test_result_context_is_link,
                    state.api.webkit_hit_test_result_get_link_uri,
                )
                && is_link(hit_test) != 0
            {
                let link_uri = WebKitApi::cstr_to_string(get_link_uri(hit_test));
                if link_uri.starts_with("http://") || link_uri.starts_with("https://") {
                    let g_id = WebKitApi::cstring("zenko-glance-link");
                    let ga = action_new(g_id.as_ptr(), ptr::null());
                    if !ga.is_null() {
                        let lc = Box::new(ContextGlanceLinkCtx { link_uri });
                        (state.api.g_signal_connect_data)(
                            ga,
                            sig_act.as_ptr(),
                            on_context_menu_glance_link as *const c_void,
                            Box::into_raw(lc) as *mut c_void,
                            drop_context_glance_link_ctx as *const c_void,
                            0,
                        );
                        let g_lbl = WebKitApi::cstring("Preview Link (Glance)");
                        let mi = item_from_gaction(ga, g_lbl.as_ptr(), ptr::null_mut());
                        if !mi.is_null() {
                            menu_append(context_menu, mi);
                        }
                        (state.api.g_object_unref)(ga);
                    }
                }
            }

            // Native Reverse Image Search (replaces Search by Image) + Save Image to Downloads
            if !hit_test.is_null()
                && let (Some(is_img), Some(get_img_uri)) = (
                    state.api.webkit_hit_test_result_context_is_image,
                    state.api.webkit_hit_test_result_get_image_uri,
                )
                && is_img(hit_test) != 0
            {
                let raw_uri = WebKitApi::cstr_to_string(get_img_uri(hit_test));
                if raw_uri.starts_with("http://") || raw_uri.starts_with("https://") {
                    if let Some(sep_new) = state.api.webkit_context_menu_item_new_separator {
                        let sep = sep_new();
                        if !sep.is_null() {
                            menu_append(context_menu, sep);
                        }
                    }
                    let append_img_action = |act_id: &str,
                                             label: &str,
                                             engine_id: Option<&'static str>| {
                        let c_id = WebKitApi::cstring(act_id);
                        let ga = action_new(c_id.as_ptr(), ptr::null());
                        if ga.is_null() {
                            return;
                        }
                        let ic = Box::new(ContextImageActionCtx {
                            image_url: raw_uri.clone(),
                            engine_id,
                        });
                        (state.api.g_signal_connect_data)(
                            ga,
                            sig_act.as_ptr(),
                            on_context_menu_image_action as *const c_void,
                            Box::into_raw(ic) as *mut c_void,
                            drop_context_image_action_ctx as *const c_void,
                            0,
                        );
                        let c_lbl = WebKitApi::cstring(label);
                        let mi = item_from_gaction(ga, c_lbl.as_ptr(), ptr::null_mut());
                        if !mi.is_null() {
                            menu_append(context_menu, mi);
                        }
                        (state.api.g_object_unref)(ga);
                    };
                    append_img_action("zenko-save-image", "Save Image to Downloads", None);
                    for eng in ZBROWSER_REVERSE_IMAGE_ENGINES {
                        append_img_action(
                            &format!("zenko-rev-img-{}", eng.id),
                            &format!("Search Image with {}", eng.label),
                            Some(eng.id),
                        );
                    }
                }
            }
        }
    });
    0
}

struct DevToolsProbeCtx {
    api: WebKitApi,
    kind: DevToolsProbeKind,
}

fn run_devtools_probe_async(
    api: WebKitApi,
    target_view: *mut c_void,
    body_js: &str,
    kind: DevToolsProbeKind,
) {
    if target_view.is_null() {
        return;
    }
    let c_body = WebKitApi::cstring(body_js);
    let ctx = Box::new(DevToolsProbeCtx { api, kind });
    unsafe {
        (api.webkit_web_view_call_async_javascript_function)(
            target_view,
            c_body.as_ptr(),
            -1,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            on_devtools_probe_done,
            Box::into_raw(ctx) as *mut c_void,
        );
    }
}

extern "C" fn on_devtools_probe_done(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let ctx = unsafe { Box::from_raw(user_data as *mut DevToolsProbeCtx) };
    let mut err: *mut GError = ptr::null_mut();
    let jsc_val = unsafe {
        (ctx.api.webkit_web_view_call_async_javascript_function_finish)(source_obj, res, &mut err)
    };
    let err_msg = if !err.is_null() {
        Some(unsafe { ctx.api.take_gerror(err) })
    } else {
        None
    };
    let raw_json: Option<String> = if !jsc_val.is_null() {
        let out = unsafe {
            if (ctx.api.jsc_value_is_undefined)(jsc_val) != 0 {
                None
            } else {
                let p = (ctx.api.jsc_value_to_json)(jsc_val, 0);
                if p.is_null() {
                    None
                } else {
                    let s = WebKitApi::cstr_to_string(p);
                    (ctx.api.g_free)(p as *mut c_void);
                    Some(s)
                }
            }
        };
        unsafe { (ctx.api.g_object_unref)(jsc_val) };
        out
    } else {
        None
    };

    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        match ctx.kind {
            DevToolsProbeKind::ResolvePointAndInspect => {
                let path = raw_json
                    .as_deref()
                    .and_then(|s| serde_json::from_str::<Value>(s).ok())
                    .and_then(|v| v.as_str().map(String::from))
                    .filter(|p| !p.is_empty())
                    .unwrap_or_else(|| "r".to_string());
                state.pending_inspect_path = Some(path);
                if state.devtools_open {
                    state.refresh_devtools_snapshot();
                } else {
                    state.toggle_devtools(Some(true));
                }
                return;
            }
            DevToolsProbeKind::HoverToggle => {
                let active = raw_json
                    .as_deref()
                    .and_then(|s| serde_json::from_str::<Value>(s).ok())
                    .and_then(|v| v.get("active").and_then(Value::as_bool))
                    .unwrap_or(false);
                state.hover_inspector_active = active;
                state.sync_devtools_tool_state();
                return;
            }
            DevToolsProbeKind::FullPageScrollPrep {
                req_id,
                downloads_dir,
            } => {
                let Some(view) = state.active_view() else {
                    if let Some(id) = req_id {
                        send_response(RpcResponse::err(id, "no active WebKit view"));
                    }
                    return;
                };
                match (req_id, downloads_dir) {
                    (Some(id), _) => {
                        let ctx = Box::new(SnapshotContext {
                            api: state.api,
                            req_id: id,
                            format: SnapshotOutput::Png,
                            width: state.viewport_width,
                            height: state.viewport_height,
                            restore_autoscroll: true,
                        });
                        unsafe {
                            (state.api.webkit_web_view_get_snapshot)(
                                view,
                                WEBKIT_SNAPSHOT_REGION_FULL_DOCUMENT,
                                WEBKIT_SNAPSHOT_OPTIONS_NONE,
                                ptr::null_mut(),
                                on_snapshot_finished,
                                Box::into_raw(ctx) as *mut c_void,
                            );
                        }
                    }
                    (None, Some(dl_dir)) => {
                        let ctx = Box::new(DesktopScreenshotCtx {
                            api: state.api,
                            downloads_dir: dl_dir,
                            full_page: true,
                            restore_autoscroll: true,
                        });
                        unsafe {
                            (state.api.webkit_web_view_get_snapshot)(
                                view,
                                WEBKIT_SNAPSHOT_REGION_FULL_DOCUMENT,
                                WEBKIT_SNAPSHOT_OPTIONS_NONE,
                                ptr::null_mut(),
                                on_desktop_screenshot_done,
                                Box::into_raw(ctx) as *mut c_void,
                            );
                        }
                    }
                    (None, None) => {}
                }
                return;
            }
            DevToolsProbeKind::EyedropperPick => {
                state.eyedropper_active = false;
                state.sync_devtools_tool_state();
                let buf = state.eyedropper_snapshot.take();
                let parsed: Option<Value> = raw_json
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok());
                if let (Some(buf), Some(v)) = (buf, parsed)
                    && v.get("ok").and_then(Value::as_bool) == Some(true)
                    && let (Some(x), Some(y)) = (
                        v.get("x").and_then(Value::as_f64),
                        v.get("y").and_then(Value::as_f64),
                    )
                {
                    let dpr = v.get("dpr").and_then(Value::as_f64).unwrap_or(1.0).clamp(0.5, 4.0);
                    let rgb = buf.sample(x * dpr, y * dpr).or_else(|| buf.sample(x, y));
                    if let Some(rgb) = rgb {
                        let bd = rgb.breakdown();
                        let _ = copy_text_to_clipboard(&state.api, &bd.hex);
                        let msg = format!("✓ Picked {} · {} (Copied)", bd.hex, bd.oklch);
                        update_download_pill(&state.api, &state.chrome, Some(&msg));
                        if let Some(av) = state.active_view() {
                            let card_js = build_picked_color_popover_js(
                                &bd,
                                x,
                                y,
                                &state.theme.bg,
                                &state.theme.surface,
                                &state.theme.border,
                                &state.theme.text,
                                &state.theme.muted,
                                &state.theme.accent,
                            );
                            push_js_to_devtools_view(state.api, av, &card_js);
                        }
                        state.picked_colors.retain(|c| c.hex != bd.hex);
                        state.picked_colors.insert(0, bd);
                        state.picked_colors.truncate(ZBROWSER_WEB_STUDIO_PICKED_HISTORY_MAX);
                        if state.devtools_open && !state.devtools_view.is_null() {
                            let picked_js = safe_json_for_script(&json!(state.picked_colors));
                            let js = format!(
                                "window.__zenkoDevtoolsStudio && window.__zenkoDevtoolsStudio('picked', null, {picked_js});"
                            );
                            push_js_to_devtools_view(state.api, state.devtools_view, &js);
                        }
                    }
                }
                return;
            }
            DevToolsProbeKind::RpcStudio { req_id, kind } => {
                if let Some(em) = err_msg {
                    send_response(RpcResponse::err(req_id, em));
                    return;
                }
                let raw_val: Value = raw_json
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_else(|| json!({}));
                let out = match kind {
                    RpcStudioKind::Tech => {
                        serde_json::to_value(detect_tech_stack(&raw_val)).unwrap_or(Value::Null)
                    }
                    RpcStudioKind::TechV2 => {
                        let dom = raw_val.get("dom").cloned().unwrap_or_else(|| raw_val.clone());
                        let cookies: Vec<String> = raw_val
                            .get("cookies")
                            .and_then(Value::as_array)
                            .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                            .unwrap_or_default();
                        let url = dom
                            .get("url")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        if url.starts_with("http://") || url.starts_with("https://") {
                            let idle_fn = state.api.g_idle_add;
                            std::thread::spawn(move || {
                                let hdrs = fetch_response_headers_desktop(&url, true);
                                let rep = detect_tech_stack_v2(&dom, &hdrs, &cookies);
                                let val = serde_json::to_value(rep).unwrap_or(Value::Null);
                                let ptr = Box::into_raw(Box::new((req_id, val))) as *mut c_void;
                                unsafe { (idle_fn)(on_rpc_async_result_idle, ptr) };
                            });
                            return;
                        }
                        serde_json::to_value(detect_tech_stack_v2(&dom, &BTreeMap::new(), &cookies))
                            .unwrap_or(Value::Null)
                    }
                    RpcStudioKind::Seo => {
                        serde_json::to_value(analyze_seo_signals(&raw_val)).unwrap_or(Value::Null)
                    }
                    RpcStudioKind::SeoPro => {
                        let base = raw_val.get("base").unwrap_or(&Value::Null);
                        let pro = raw_val.get("pro").unwrap_or(&Value::Null);
                        build_seo_pro_report(base, pro, None)
                    }
                    RpcStudioKind::A11y => {
                        serde_json::to_value(analyze_a11y_signals(&raw_val)).unwrap_or(Value::Null)
                    }
                    RpcStudioKind::Json { jsonpath } => {
                        let raw_s = raw_val.get("raw").and_then(Value::as_str).unwrap_or("");
                        build_json_studio_payload(raw_s, jsonpath.as_deref(), false, &state.theme)
                    }
                    RpcStudioKind::Palette => {
                        serde_json::to_value(analyze_page_palette(&raw_val)).unwrap_or(Value::Null)
                    }
                    RpcStudioKind::Assets {
                        format_filter,
                        min_width,
                    } => serde_json::to_value(analyze_page_assets(
                        &raw_val,
                        format_filter.as_deref(),
                        min_width,
                    ))
                    .unwrap_or(Value::Null),
                    RpcStudioKind::Typography => analyze_typography_probe(&raw_val),
                    RpcStudioKind::RawValue => raw_val,
                };
                send_response(RpcResponse::ok(req_id, out));
                return;
            }
            _ => {}
        }
        if !state.devtools_open || state.devtools_view.is_null() {
            return;
        }
        match ctx.kind {
            DevToolsProbeKind::Snapshot => {
                let snap_val: Value = raw_json
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or(Value::Null);
                let safe = safe_json_for_script(&snap_val);
                let js = format!(
                    "window.__zenkoDevtoolsSync && window.__zenkoDevtoolsSync({safe}, {});",
                    state.shield_blocked_count
                );
                push_js_to_devtools_view(state.api, state.devtools_view, &js);
                if let Some(pending_path) = state.pending_inspect_path.take()
                    && let Some(av) = state.active_view()
                {
                    let body = format!("return ({});", build_inspect_node_js(&pending_path));
                    run_devtools_probe_async(state.api, av, &body, DevToolsProbeKind::InspectNode);
                }
            }
            DevToolsProbeKind::ResolvePointAndInspect
            | DevToolsProbeKind::HoverToggle
            | DevToolsProbeKind::FullPageScrollPrep { .. }
            | DevToolsProbeKind::EyedropperPick
            | DevToolsProbeKind::RpcStudio { .. } => {}
            DevToolsProbeKind::InspectNode => {
                let det_val: Value = raw_json
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or(Value::Null);
                let safe = safe_json_for_script(&det_val);
                let js = format!(
                    "window.__zenkoDevtoolsNode && window.__zenkoDevtoolsNode({safe});"
                );
                push_js_to_devtools_view(state.api, state.devtools_view, &js);
            }
            DevToolsProbeKind::ElementPicker => {
                let picked_path: Option<String> = raw_json
                    .as_deref()
                    .and_then(|s| serde_json::from_str::<Value>(s).ok())
                    .and_then(|v| v.as_str().map(String::from));
                match picked_path {
                    Some(path) if !path.is_empty() => {
                        if let Some(av) = state.active_view() {
                            let body = format!("return ({});", build_inspect_node_js(&path));
                            run_devtools_probe_async(
                                state.api,
                                av,
                                &body,
                                DevToolsProbeKind::InspectNode,
                            );
                        }
                    }
                    _ => {
                        push_js_to_devtools_view(
                            state.api,
                            state.devtools_view,
                            "window.__zenkoDevtoolsNode && window.__zenkoDevtoolsNode(null);",
                        );
                    }
                }
            }
            DevToolsProbeKind::ConsoleEval(expr) => {
                let parsed: Option<Value> = raw_json
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok());
                let (ok, text) = match (err_msg, parsed) {
                    (Some(em), _) => (false, em),
                    (None, Some(v)) => (
                        v.get("ok").and_then(Value::as_bool).unwrap_or(true),
                        v.get("text")
                            .and_then(Value::as_str)
                            .unwrap_or("undefined")
                            .to_string(),
                    ),
                    (None, None) => (true, "undefined".to_string()),
                };
                let e_js = safe_json_for_script(&json!(expr));
                let t_js = safe_json_for_script(&json!(text));
                let is_err = !ok;
                let js = format!(
                    "window.__zenkoDevtoolsEvalResult && window.__zenkoDevtoolsEvalResult({e_js}, {t_js}, {is_err});"
                );
                push_js_to_devtools_view(state.api, state.devtools_view, &js);
            }
            DevToolsProbeKind::RefreshAfterMutate => {
                state.refresh_devtools_snapshot();
            }
            DevToolsProbeKind::InspectAfterStyle(path) => {
                if let Some(av) = state.active_view() {
                    let body = format!("return ({});", build_inspect_node_js(&path));
                    run_devtools_probe_async(state.api, av, &body, DevToolsProbeKind::InspectNode);
                }
            }
            DevToolsProbeKind::StudioScan(kind) => {
                let raw_val: Value = raw_json
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_else(|| json!({}));
                if kind == "tech" {
                    let dom = raw_val.get("dom").cloned().unwrap_or_else(|| raw_val.clone());
                    let cookies: Vec<String> = raw_val
                        .get("cookies")
                        .and_then(Value::as_array)
                        .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                        .unwrap_or_default();
                    let url = dom
                        .get("url")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if url.starts_with("http://") || url.starts_with("https://") {
                        let idle_fn = state.api.g_idle_add;
                        std::thread::spawn(move || {
                            let hdrs = fetch_response_headers_desktop(&url, true);
                            let rep = detect_tech_stack_v2(&dom, &hdrs, &cookies);
                            let val = serde_json::to_value(rep).unwrap_or(Value::Null);
                            let ptr =
                                Box::into_raw(Box::new(("tech".to_string(), val))) as *mut c_void;
                            unsafe { (idle_fn)(on_devtools_async_studio_idle, ptr) };
                        });
                        return;
                    }
                }
                let analyzed = match kind.as_str() {
                    "tech" => {
                        let dom = raw_val.get("dom").unwrap_or(&raw_val);
                        serde_json::to_value(detect_tech_stack_v2(dom, &BTreeMap::new(), &[]))
                            .unwrap_or(Value::Null)
                    }
                    "seo" => {
                        let base = raw_val.get("base").unwrap_or(&Value::Null);
                        let pro = raw_val.get("pro").unwrap_or(&Value::Null);
                        build_seo_pro_report(base, pro, None)
                    }
                    "a11y" => {
                        serde_json::to_value(analyze_a11y_signals(&raw_val)).unwrap_or(Value::Null)
                    }
                    "json" => {
                        let raw_s = raw_val.get("raw").and_then(Value::as_str).unwrap_or("");
                        build_json_studio_payload(raw_s, None, true, &state.theme)
                    }
                    "palette" => {
                        serde_json::to_value(analyze_page_palette(&raw_val)).unwrap_or(Value::Null)
                    }
                    "assets" => serde_json::to_value(analyze_page_assets(&raw_val, None, 0))
                        .unwrap_or(Value::Null),
                    _ => raw_val,
                };
                let k_js = safe_json_for_script(&json!(kind));
                let p_js = safe_json_for_script(&analyzed);
                let picked_js = safe_json_for_script(&json!(state.picked_colors));
                let js = format!(
                    "window.__zenkoDevtoolsStudio && window.__zenkoDevtoolsStudio({k_js}, {p_js}, {picked_js});"
                );
                push_js_to_devtools_view(state.api, state.devtools_view, &js);
            }
        }
    });
}

/// Dedicated script message handler bound ONLY to `devtools_ucm` (`zenko://devtools`), ensuring
/// untrusted web pages can never invoke DevTools inspection or eval operations.
extern "C" fn on_devtools_script_message(
    _ucm: *mut c_void,
    js_result: *mut c_void,
    _user_data: *mut c_void,
) {
    if js_result.is_null() {
        return;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.gui || state.devtools_view.is_null() {
            return;
        }
        let Some(get_val) = state.api.webkit_javascript_result_get_js_value else {
            return;
        };
        let parsed: Option<Value> = unsafe {
            let jsc_val = get_val(js_result);
            if jsc_val.is_null() || (state.api.jsc_value_is_undefined)(jsc_val) != 0 {
                None
            } else {
                let raw_ptr = (state.api.jsc_value_to_json)(jsc_val, 0);
                if raw_ptr.is_null() {
                    None
                } else {
                    let s = WebKitApi::cstr_to_string(raw_ptr);
                    (state.api.g_free)(raw_ptr as *mut c_void);
                    serde_json::from_str::<Value>(&s).ok()
                }
            }
        };
        let Some(obj) = parsed.as_ref().and_then(Value::as_object) else {
            return;
        };
        let op = obj.get("op").and_then(Value::as_str).unwrap_or("").trim();

        match op {
            "devtools_refresh" => {
                state.refresh_devtools_snapshot();
                if let Some(tab) = state.pending_devtools_tab.take() {
                    let t_js = safe_json_for_script(&json!(tab));
                    let js = format!(
                        "window.__zenkoDevtoolsSelectTab && window.__zenkoDevtoolsSelectTab({t_js});"
                    );
                    push_js_to_devtools_view(state.api, state.devtools_view, &js);
                }
            }
            "devtools_studio_scan" => {
                let kind = obj.get("kind").and_then(Value::as_str).unwrap_or("").trim();
                state.run_devtools_studio_scan(kind);
            }
            "devtools_a11y_tab_order" => {
                let enable = obj.get("enable").and_then(Value::as_bool).unwrap_or(true);
                if let Some(av) = state.active_view() {
                    let js = build_a11y_tab_order_overlay_js(enable, &state.theme.accent);
                    push_js_to_devtools_view(state.api, av, &js);
                }
            }
            "devtools_vision_sim" => {
                let mode = obj.get("mode").and_then(Value::as_str).unwrap_or("none");
                if let Some(av) = state.active_view() {
                    let js = build_vision_simulator_js(mode);
                    push_js_to_devtools_view(state.api, av, &js);
                }
            }
            "devtools_highlight_selector" => {
                let sel = obj.get("selector").and_then(Value::as_str).unwrap_or("").trim();
                if !sel.is_empty()
                    && let Some(av) = state.active_view()
                {
                    let sel_js = serde_json::to_string(sel).unwrap_or_else(|_| "\"\"".into());
                    let acc_js =
                        serde_json::to_string(&state.theme.accent).unwrap_or_else(|_| "\"#ea5829\"".into());
                    let js = format!(
                        "(() => {{ try {{ var el = document.querySelector({sel_js}); if (!el) return; el.scrollIntoView({{ behavior:'smooth', block:'center' }}); var prev = el.style.outline; el.style.outline = '2px solid ' + {acc_js}; setTimeout(function(){{ el.style.outline = prev; }}, 2200); }} catch(_) {{}} }})();"
                    );
                    push_js_to_devtools_view(state.api, av, &js);
                }
            }
            "devtools_json_op" => {
                let raw = obj.get("raw").and_then(Value::as_str).unwrap_or("");
                let jp = obj.get("jsonpath").and_then(Value::as_str);
                let payload = build_json_studio_payload(raw, jp, false, &state.theme);
                let p_js = safe_json_for_script(&payload);
                let js = format!(
                    "window.__zenkoDevtoolsStudio && window.__zenkoDevtoolsStudio('json', {p_js}, null);"
                );
                push_js_to_devtools_view(state.api, state.devtools_view, &js);
            }
            "devtools_seo_robots" => {
                let requested = obj.get("url").and_then(Value::as_str).unwrap_or("").trim();
                let target_url = if !requested.is_empty() {
                    requested.to_string()
                } else {
                    state
                        .tabs
                        .get(state.active_idx)
                        .map(|t| state.tab_effective_url_and_title(t).0)
                        .unwrap_or_default()
                };
                let idle_fn = state.api.g_idle_add;
                std::thread::spawn(move || {
                    let rep = fetch_robots_txt_desktop(&target_url, true);
                    let val = serde_json::to_value(rep).unwrap_or(Value::Null);
                    let ptr =
                        Box::into_raw(Box::new(("seo_robots".to_string(), val))) as *mut c_void;
                    unsafe { (idle_fn)(on_devtools_async_studio_idle, ptr) };
                });
            }
            "devtools_seo_broken_links" => {
                let links: Vec<String> = obj
                    .get("links")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                    .unwrap_or_default();
                let idle_fn = state.api.g_idle_add;
                std::thread::spawn(move || {
                    let val = check_page_links_desktop(&links, true);
                    let ptr =
                        Box::into_raw(Box::new(("seo_broken".to_string(), val))) as *mut c_void;
                    unsafe { (idle_fn)(on_devtools_async_studio_idle, ptr) };
                });
            }
            "devtools_a11y_copy_md" => {
                if let Some(rep_val) = obj.get("report")
                    && let Ok(rep) = serde_json::from_value::<zenko_browser_core::A11yAuditReport>(
                        rep_val.clone(),
                    )
                {
                    let md = export_a11y_markdown(&rep);
                    if copy_text_to_clipboard(&state.api, &md) {
                        update_download_pill(
                            &state.api,
                            &state.chrome,
                            Some("✓ A11y Markdown report copied"),
                        );
                    }
                }
            }
            "devtools_trace_redirects" => {
                let requested = obj.get("url").and_then(Value::as_str).unwrap_or("").trim();
                let target_url = if !requested.is_empty() {
                    requested.to_string()
                } else {
                    state
                        .tabs
                        .get(state.active_idx)
                        .map(|t| state.tab_effective_url_and_title(t).0)
                        .unwrap_or_default()
                };
                let idle_fn = state.api.g_idle_add;
                std::thread::spawn(move || {
                    let rep = trace_redirect_chain_desktop(&target_url, true);
                    let val = serde_json::to_value(rep).unwrap_or(Value::Null);
                    let ptr =
                        Box::into_raw(Box::new(("redirects".to_string(), val))) as *mut c_void;
                    unsafe { (idle_fn)(on_devtools_async_studio_idle, ptr) };
                });
            }
            "devtools_canvas_tool" => {
                let action_str = obj.get("action").and_then(Value::as_str).unwrap_or("");
                if let Some(act) = CanvasToolAction::from_str_lossy(action_str)
                    && let Some(av) = state.active_view()
                {
                    let js = match act {
                        CanvasToolAction::VisbugToggle => build_visbug_toolkit_js(
                            &state.theme.bg,
                            &state.theme.surface,
                            &state.theme.border,
                            &state.theme.text,
                            &state.theme.muted,
                            &state.theme.accent,
                        ),
                        other => build_webdev_action_js(other, &state.theme.accent),
                    };
                    push_js_to_devtools_view(state.api, av, &js);
                }
            }
            "devtools_hover_inspector" => {
                state.toggle_hover_inspector();
            }
            "devtools_eyedropper" => {
                state.toggle_pixel_eyedropper();
            }
            "devtools_copy_text" => {
                let text = obj.get("text").and_then(Value::as_str).unwrap_or("");
                if !text.is_empty() && copy_text_to_clipboard(&state.api, text) {
                    update_download_pill(&state.api, &state.chrome, Some("✓ Copied to clipboard"));
                }
            }
            "devtools_save_asset" => {
                let url = obj.get("url").and_then(Value::as_str).unwrap_or("");
                let filename = obj.get("filename").and_then(Value::as_str).unwrap_or("");
                let inline_svg = obj.get("inline_svg").and_then(Value::as_str);
                state.save_studio_asset(url, filename, inline_svg);
            }
            "devtools_bulk_save_assets" => {
                let subfolder = obj
                    .get("subfolder")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let page_url = obj.get("page_url").and_then(Value::as_str).unwrap_or("");
                let items = obj
                    .get("items")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let _ = state.bulk_save_studio_assets(&items, subfolder, page_url);
            }
            "devtools_open_url" => {
                let url = obj.get("url").and_then(Value::as_str).unwrap_or("");
                if url.starts_with("http://") || url.starts_with("https://") {
                    state.create_tab(Some(url), false);
                }
            }
            "devtools_inspect_node" => {
                let path = obj.get("path").and_then(Value::as_str).unwrap_or("r");
                if let Some(av) = state.active_view() {
                    let body = format!("return ({});", build_inspect_node_js(path));
                    run_devtools_probe_async(state.api, av, &body, DevToolsProbeKind::InspectNode);
                }
            }
            "devtools_highlight" => {
                let path = obj.get("path").and_then(Value::as_str);
                if let Some(av) = state.active_view() {
                    let body = format!(
                        "return ({});",
                        build_highlight_node_js(path, &state.theme.accent)
                    );
                    push_js_to_devtools_view(state.api, av, &body);
                }
            }
            "devtools_set_style" => {
                let path = obj
                    .get("path")
                    .and_then(Value::as_str)
                    .unwrap_or("r")
                    .to_string();
                let style = obj.get("style").and_then(Value::as_str).unwrap_or("");
                if let Some(av) = state.active_view() {
                    let body = format!("return ({});", build_set_node_style_js(&path, style));
                    run_devtools_probe_async(
                        state.api,
                        av,
                        &body,
                        DevToolsProbeKind::InspectAfterStyle(path),
                    );
                }
            }
            "devtools_pick_start" => {
                if let Some(av) = state.active_view() {
                    let body = build_element_picker_promise_js(&state.theme.accent);
                    run_devtools_probe_async(
                        state.api,
                        av,
                        &body,
                        DevToolsProbeKind::ElementPicker,
                    );
                }
            }
            "devtools_eval" => {
                let expr = obj.get("expr").and_then(Value::as_str).unwrap_or("").trim();
                if !expr.is_empty()
                    && let Some(av) = state.active_view()
                {
                    let expr_json = serde_json::to_string(expr).unwrap_or_else(|_| "\"\"".into());
                    let body = format!(
                        r#"try {{
  var __v = (0, eval)({expr_json});
  var __out;
  if (__v === undefined) __out = 'undefined';
  else if (__v === null) __out = 'null';
  else if (typeof __v === 'string') __out = __v;
  else {{ try {{ __out = JSON.stringify(__v, null, 2); }} catch (_) {{ __out = String(__v); }} }}
  return {{ ok: true, text: String(__out).slice(0, 4000) }};
}} catch (e) {{
  return {{ ok: false, text: String((e && e.stack) || e) }};
}}"#
                    );
                    run_devtools_probe_async(
                        state.api,
                        av,
                        &body,
                        DevToolsProbeKind::ConsoleEval(expr.to_string()),
                    );
                }
            }
            "devtools_storage_delete" => {
                let kind = obj.get("kind").and_then(Value::as_str).unwrap_or("");
                let key = obj.get("key").and_then(Value::as_str).unwrap_or("");
                if !key.is_empty()
                    && let Some(av) = state.active_view()
                {
                    let k_json = serde_json::to_string(key).unwrap_or_else(|_| "\"\"".into());
                    let body = match kind {
                        "local" => format!("try {{ localStorage.removeItem({k_json}); }} catch(_) {{}} return true;"),
                        "session" => format!("try {{ sessionStorage.removeItem({k_json}); }} catch(_) {{}} return true;"),
                        "cookies" => format!(
                            "try {{ document.cookie = {k_json} + '=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/'; }} catch(_) {{}} return true;"
                        ),
                        _ => String::new(),
                    };
                    if !body.is_empty() {
                        run_devtools_probe_async(
                            state.api,
                            av,
                            &body,
                            DevToolsProbeKind::RefreshAfterMutate,
                        );
                    }
                }
            }
            "devtools_dock_flip" => {
                state.flip_devtools_dock();
            }
            "devtools_close" => {
                state.toggle_devtools(Some(false));
            }
            _ => {}
        }
    });
}

extern "C" fn on_shield_script_message(
    _ucm: *mut c_void,
    js_result: *mut c_void,
    _user_data: *mut c_void,
) {
    if js_result.is_null() {
        return;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let Some(get_val) = state.api.webkit_javascript_result_get_js_value else {
            return;
        };
        let payload = unsafe {
            let jsc_val = get_val(js_result);
            if jsc_val.is_null() || (state.api.jsc_value_is_undefined)(jsc_val) != 0 {
                None
            } else {
                let raw_ptr = (state.api.jsc_value_to_json)(jsc_val, 0);
                if raw_ptr.is_null() {
                    None
                } else {
                    let s = WebKitApi::cstr_to_string(raw_ptr);
                    (state.api.g_free)(raw_ptr as *mut c_void);
                    serde_json::from_str::<Value>(&s).ok()
                }
            }
        };
        let Some(val) = payload else {
            return;
        };
        if val.get("op").and_then(Value::as_str) == Some("local_cdn_warm") {
            if !state.local_cdn_enabled {
                return;
            }
            let gfonts = GoogleFontsMode::from_str_lossy(&state.google_fonts_mode);
            let mut to_warm: Vec<String> = Vec::new();
            if let Some(arr) = val.get("urls").and_then(Value::as_array) {
                for u in arr.iter().filter_map(Value::as_str).take(16) {
                    if state.local_cdn_warmed.len() >= 256 {
                        break;
                    }
                    if state.local_cdn_warmed.insert(u.to_string()) {
                        to_warm.push(u.to_string());
                    }
                }
            }
            if !to_warm.is_empty() {
                let dir = state.data_dir.clone();
                std::thread::spawn(move || {
                    for u in to_warm {
                        let _ = crate::home_feeds::warm_local_cdn_url(&dir, &u, gfonts);
                    }
                });
            }
            return;
        }
        let count = val.get("count").and_then(Value::as_u64).unwrap_or(0);
        if count > 0 {
            state.shield_blocked_count = state.shield_blocked_count.saturating_add(count.min(256));
            state.sync_shield_badge_ui();
        }
    });
}

/// Privacy-safe Hover-Intent Speculative DNS Preconnect handler (`zenkoPreconnect`):
/// validates host is a public domain, checks against `AdblockEngine` so trackers/ads are NEVER
/// preconnected, deduplicates in a bounded 64-entry ring, and calls `webkit_web_context_prefetch_dns`.
extern "C" fn on_preconnect_script_message(
    _ucm: *mut c_void,
    js_result: *mut c_void,
    _user_data: *mut c_void,
) {
    if js_result.is_null() {
        return;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.gui || !state.hover_preconnect || state.web_context.is_null() {
            return;
        }
        let Some(get_val) = state.api.webkit_javascript_result_get_js_value else {
            return;
        };
        let raw_host: Option<String> = unsafe {
            let jsc_val = get_val(js_result);
            if jsc_val.is_null() || (state.api.jsc_value_is_undefined)(jsc_val) != 0 {
                None
            } else {
                let raw_ptr = (state.api.jsc_value_to_json)(jsc_val, 0);
                if raw_ptr.is_null() {
                    None
                } else {
                    let s = WebKitApi::cstr_to_string(raw_ptr);
                    (state.api.g_free)(raw_ptr as *mut c_void);
                    serde_json::from_str::<Value>(&s)
                        .ok()
                        .and_then(|v| v.get("host").and_then(Value::as_str).map(str::to_string))
                }
            }
        };
        if let Some(host) = raw_host {
            state.prefetch_dns_host(&host);
        }
    });
}

struct AdblockListUpdateResult {
    outcome: Result<(usize, usize), String>,
}

extern "C" fn on_adblock_lists_updated(user_data: *mut c_void) -> GBoolean {
    if user_data.is_null() {
        return G_SOURCE_REMOVE;
    }
    let res = unsafe { Box::from_raw(user_data as *mut AdblockListUpdateResult) };
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let toast = match res.outcome {
            Ok((lists, rules)) => {
                state.reload_shield_filters();
                format!("Updated {lists} lists ({rules} rules)")
            }
            Err(err) => format!("List update failed: {err}"),
        };
        let cfg_path = StandaloneBrowserSettings::default_config_path();
        let mut loaded = StandaloneBrowserSettings::load_or_default(&cfg_path);
        loaded.browser.block_trackers = state.block_trackers;
        loaded.browser.adblock_level = state.adblock_level.as_str().to_string();
        loaded.browser.youtube_ad_shield = state.youtube_ad_shield;
        loaded.browser.adblock_allowlist = state.adblock_allowlist.clone();
        for tab in &state.tabs {
            if tab.view.is_null() {
                continue;
            }
            let (u, _) = state.tab_url_and_title(tab.view);
            if u.starts_with(ZBROWSER_SETTINGS_PAGE_URI) {
                state.push_settings_sync(tab.view, &loaded.browser, Some(&toast));
            }
        }
    });
    G_SOURCE_REMOVE
}

extern "C" fn on_internal_script_message(
    _ucm: *mut c_void,
    js_result: *mut c_void,
    _user_data: *mut c_void,
) {
    if js_result.is_null() {
        return;
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        if !state.gui {
            return;
        }
        let Some(active_view) = state.active_view() else {
            return;
        };
        let (cur_uri, _) = state.tab_url_and_title(active_view);
        if !is_trusted_internal_uri(&cur_uri) {
            return;
        }
        let Some(get_val) = state.api.webkit_javascript_result_get_js_value else {
            return;
        };
        let parsed: Option<Value> = unsafe {
            let jsc_val = get_val(js_result);
            if jsc_val.is_null() || (state.api.jsc_value_is_undefined)(jsc_val) != 0 {
                None
            } else {
                let raw_ptr = (state.api.jsc_value_to_json)(jsc_val, 0);
                if raw_ptr.is_null() {
                    None
                } else {
                    let s = WebKitApi::cstr_to_string(raw_ptr);
                    (state.api.g_free)(raw_ptr as *mut c_void);
                    serde_json::from_str::<Value>(&s).ok()
                }
            }
        };
        let Some(obj) = parsed.as_ref().and_then(Value::as_object) else {
            return;
        };
        let op = obj.get("op").and_then(Value::as_str).unwrap_or("").trim();

        match op {
            "open_internal" => {
                if let Some(uri) = obj.get("uri").and_then(Value::as_str)
                    && is_trusted_internal_uri(uri)
                {
                    if uri == ZBROWSER_BOOKMARKS_PAGE_URI {
                        state.set_sidebar_bookmarks_open(true);
                    } else {
                        state.load_internal_page_on_active(uri);
                    }
                }
            }
            "open_url" => {
                let raw_url = obj.get("url").and_then(Value::as_str).unwrap_or("").trim();
                if !(raw_url.starts_with("http://") || raw_url.starts_with("https://")) {
                    return;
                }
                let new_tab = obj.get("new_tab").and_then(Value::as_bool).unwrap_or(false);
                if new_tab {
                    state.create_tab(Some(raw_url), false);
                } else {
                    let c_url = WebKitApi::cstring(raw_url);
                    unsafe { (state.api.webkit_web_view_load_uri)(active_view, c_url.as_ptr()) };
                }
            }
            "shortcut_upsert" => {
                let id = obj
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let title = obj.get("title").and_then(Value::as_str).unwrap_or("");
                let url = obj.get("url").and_then(Value::as_str).unwrap_or("");
                let _ = upsert_pinned_shortcut(&state.data_dir, id, title, url);
                state.push_shortcuts_sync();
            }
            "shortcut_delete" => {
                let id = obj.get("id").and_then(Value::as_str).unwrap_or("");
                let _ = delete_pinned_shortcut(&state.data_dir, id);
                state.push_shortcuts_sync();
            }
            "home_update" => {
                let cfg_path = state.effective_config_path();
                let mut loaded = StandaloneBrowserSettings::load_or_default(&cfg_path);
                let bcfg = &mut loaded.browser;
                let mut engine_changed = false;
                if let Some(se) = obj.get("search_engine").and_then(Value::as_str)
                    && !se.trim().is_empty()
                {
                    let norm_se = se.trim().to_ascii_lowercase();
                    bcfg.search_engine = norm_se.clone();
                    if state.search_engine != norm_se {
                        state.search_engine = norm_se;
                        engine_changed = true;
                    }
                }
                if let Some(hp) = obj.get("home")
                    && let Ok(mut parsed_home) = serde_json::from_value::<HomePageConfig>(hp.clone())
                {
                    let raw_wall = parsed_home.wallpaper_url.trim().to_string();
                    if raw_wall.starts_with("data:image/") {
                        if let Ok((uri, _)) = import_image_asset_from_data_url(&state.data_dir, &raw_wall) {
                            parsed_home.wallpaper_url = uri;
                        }
                    } else if expand_local_asset_path(&raw_wall).is_some()
                        && let Ok((uri, _)) = import_image_asset_from_local_path(&state.data_dir, &raw_wall)
                    {
                        parsed_home.wallpaper_url = uri;
                    }
                    let clean_home = parsed_home.sanitized();
                    bcfg.home = clean_home.clone();
                    state.home_config = clean_home;
                }
                let _ = save_standalone_browser_settings(&cfg_path, bcfg, &state.theme);
                state.sync_open_home_tabs();
                state.trigger_home_feeds_fetch(false);
                if engine_changed {
                    let safe_eng = safe_json_for_script(&json!(&state.search_engine));
                    let expr = format!(
                        "(() => {{ if (window.__zenkoSyncSearchEngine) window.__zenkoSyncSearchEngine({safe_eng}); }})()"
                    );
                    for tab in &state.tabs {
                        if !tab.view.is_null() {
                            let (u, _) = state.tab_url_and_title(tab.view);
                            if u.starts_with(ZBROWSER_START_PAGE_URI) {
                                fire_and_forget_js(state.api, tab.view, &expr);
                            }
                        }
                    }
                }
                for tab in &state.tabs {
                    if !tab.view.is_null() {
                        let (u, _) = state.tab_url_and_title(tab.view);
                        if u.starts_with(ZBROWSER_SETTINGS_PAGE_URI) {
                            state.push_settings_sync(tab.view, bcfg, None);
                        }
                    }
                }
            }
            "home_widgets_data_save" => {
                if let Some(data_val) = obj.get("data")
                    && let Ok(parsed) = serde_json::from_value::<HomeWidgetsData>(data_val.clone())
                    && let Ok(saved) = save_home_widgets_data(&state.data_dir, &parsed)
                {
                    let safe_data = safe_json_for_script(&json!(&saved));
                    let expr = format!(
                        "(() => {{ if (window.__zenkoSyncWidgetData) window.__zenkoSyncWidgetData({safe_data}); }})()"
                    );
                    for tab in &state.tabs {
                        if !tab.view.is_null() {
                            let (u, _) = state.tab_url_and_title(tab.view);
                            if u.starts_with(ZBROWSER_START_PAGE_URI) {
                                fire_and_forget_js(state.api, tab.view, &expr);
                            }
                        }
                    }
                    if obj.get("refetch").and_then(Value::as_bool) == Some(true) {
                        state.trigger_home_feeds_fetch(true);
                    }
                }
            }
            "home_feeds_fetch" => {
                let force = obj.get("force").and_then(Value::as_bool).unwrap_or(false);
                state.trigger_home_feeds_fetch(force);
            }
            "home_weather_geocode" => {
                let query = obj
                    .get("query")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if query.len() >= 2 {
                    let idle_fn = state.api.g_idle_add;
                    let _ = std::thread::Builder::new()
                        .name("zenko-geo".into())
                        .spawn(move || {
                            let results = geocode_weather_city(&query);
                            let ptr = Box::into_raw(Box::new(results)) as *mut c_void;
                            unsafe { idle_fn(on_geo_cities_ready, ptr) };
                        });
                }
            }
            "open_category_tabs" => {
                let cat = obj.get("category").and_then(Value::as_str).unwrap_or("").trim();
                if cat.is_empty() {
                    return;
                }
                let urls: Vec<String> = load_bookmarks_store(&state.data_dir)
                    .into_iter()
                    .filter(|b| b.folder.trim().eq_ignore_ascii_case(cat))
                    .map(|b| b.url)
                    .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
                    .take(8)
                    .collect();
                for u in urls {
                    state.create_tab(Some(&u), false);
                }
            }
            "bookmark_create" => {
                let title = obj.get("title").and_then(Value::as_str).unwrap_or("");
                let url = obj.get("url").and_then(Value::as_str).unwrap_or("");
                let category = obj.get("category").and_then(Value::as_str).unwrap_or("");
                let tags: Vec<String> = obj
                    .get("tags")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(String::from)
                            .collect()
                    })
                    .unwrap_or_default();
                let toast = match upsert_bookmark_item(&state.data_dir, url, title, category, tags) {
                    Ok(_) => "Bookmark saved",
                    Err(_) => "Invalid bookmark URL",
                };
                state.reload_bookmarked_urls_cache();
                state.refresh_autocomplete();
                state.sync_sidebar_bookmarks_tree_ui();
                state.push_bookmarks_sync(active_view, Some(toast));
            }
            "bookmark_update" => {
                let id = obj.get("id").and_then(Value::as_str).unwrap_or("");
                let title = obj.get("title").and_then(Value::as_str).unwrap_or("");
                let url = obj.get("url").and_then(Value::as_str).unwrap_or("");
                let category = obj.get("category").and_then(Value::as_str).unwrap_or("");
                let tags: Vec<String> = obj
                    .get("tags")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(String::from)
                            .collect()
                    })
                    .unwrap_or_default();
                let toast = match update_bookmark_item(&state.data_dir, id, url, title, category, tags) {
                    Ok(_) => "Bookmark updated",
                    Err(_) => "Failed to update bookmark",
                };
                state.reload_bookmarked_urls_cache();
                state.refresh_autocomplete();
                state.sync_sidebar_bookmarks_tree_ui();
                state.push_bookmarks_sync(active_view, Some(toast));
            }
            "bookmark_delete" => {
                let id = obj.get("id").and_then(Value::as_str).unwrap_or("");
                let toast = match delete_bookmark_item(&state.data_dir, id) {
                    Ok(true) => "Bookmark removed",
                    _ => "Bookmark not found",
                };
                state.reload_bookmarked_urls_cache();
                state.refresh_autocomplete();
                state.sync_sidebar_bookmarks_tree_ui();
                state.push_bookmarks_sync(active_view, Some(toast));
            }
            "category_create" => {
                let name = obj.get("name").and_then(Value::as_str).unwrap_or("");
                let toast = match create_bookmark_category(&state.data_dir, name) {
                    Ok(_) => "Category created",
                    Err(_) => "Invalid category name",
                };
                state.sync_sidebar_bookmarks_tree_ui();
                state.push_bookmarks_sync(active_view, Some(toast));
            }
            "category_rename" => {
                let old_name = obj.get("old_name").and_then(Value::as_str).unwrap_or("");
                let new_name = obj.get("new_name").and_then(Value::as_str).unwrap_or("");
                let toast = match rename_bookmark_category(&state.data_dir, old_name, new_name) {
                    Ok(_) => "Category renamed",
                    Err(_) => "Failed to rename category",
                };
                state.sync_sidebar_bookmarks_tree_ui();
                state.push_bookmarks_sync(active_view, Some(toast));
            }
            "category_delete" => {
                let name = obj.get("name").and_then(Value::as_str).unwrap_or("");
                let del_bms = obj
                    .get("delete_bookmarks")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let toast = match delete_bookmark_category(&state.data_dir, name, del_bms) {
                    Ok(true) => "Category deleted",
                    _ => "Category not found",
                };
                state.reload_bookmarked_urls_cache();
                state.refresh_autocomplete();
                state.sync_sidebar_bookmarks_tree_ui();
                state.push_bookmarks_sync(active_view, Some(toast));
            }
            "bookmark_toggle_pin" => {
                let id = obj.get("id").and_then(Value::as_str).unwrap_or("");
                let toast = match zenko_browser_core::toggle_bookmark_pin(&state.data_dir, id) {
                    Ok(bm) if bm.pinned => "Bookmark pinned",
                    Ok(_) => "Bookmark unpinned",
                    Err(_) => "Bookmark not found",
                };
                state.sync_sidebar_bookmarks_tree_ui();
                state.push_bookmarks_sync(active_view, Some(toast));
            }
            "bookmark_toggle_hidden" => {
                let id = obj.get("id").and_then(Value::as_str).unwrap_or("");
                let toast = match zenko_browser_core::toggle_bookmark_hidden(&state.data_dir, id) {
                    Ok(bm) if bm.hidden => "Bookmark hidden",
                    Ok(_) => "Bookmark restored",
                    Err(_) => "Bookmark not found",
                };
                state.sync_sidebar_bookmarks_tree_ui();
                state.push_bookmarks_sync(active_view, Some(toast));
            }
            "bookmark_add_separator" => {
                let folder = obj.get("category").and_then(Value::as_str).unwrap_or("");
                let _ = add_bookmark_separator(&state.data_dir, folder, None);
                state.sync_sidebar_bookmarks_tree_ui();
                state.push_bookmarks_sync(active_view, Some("Separator added"));
            }
            "bookmark_reorder" => {
                let id = obj.get("id").and_then(Value::as_str).unwrap_or("");
                let folder = obj.get("folder").and_then(Value::as_str);
                let before_id = obj.get("before_id").and_then(Value::as_str);
                let _ = zenko_browser_core::reorder_bookmark(&state.data_dir, id, folder, before_id);
                state.sync_sidebar_bookmarks_tree_ui();
                state.push_bookmarks_sync(active_view, None);
            }
            "bookmark_bulk" => {
                let ids: Vec<String> = obj
                    .get("ids")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                    .unwrap_or_default();
                let act = obj
                    .get("action")
                    .and_then(|v| serde_json::from_value::<BookmarkBulkAction>(v.clone()).ok());
                if let Some(action) = act {
                    let count = apply_bookmark_bulk_action(&state.data_dir, &ids, &action).unwrap_or(0);
                    state.reload_bookmarked_urls_cache();
                    state.sync_sidebar_bookmarks_tree_ui();
                    state.push_bookmarks_sync(
                        active_view,
                        Some(&format!("Updated {count} bookmark(s)")),
                    );
                }
            }
            "bookmark_dedupe" => {
                let removed = deduplicate_bookmarks(&state.data_dir).unwrap_or(0);
                state.reload_bookmarked_urls_cache();
                state.sync_sidebar_bookmarks_tree_ui();
                let msg = match removed {
                    0 => "No duplicate bookmarks found".to_string(),
                    n => format!("Merged & removed {n} duplicate(s)"),
                };
                state.push_bookmarks_sync(active_view, Some(&msg));
            }
            "bookmark_check_links" => {
                let data_dir = state.data_dir.clone();
                let api = state.api;
                std::thread::spawn(move || {
                    let _ = crate::home_feeds::check_bookmarks_health_desktop(&data_dir);
                    unsafe {
                        (api.g_idle_add)(on_sidebar_bm_health_refresh_idle, ptr::null_mut());
                    }
                });
                state.push_bookmarks_sync(active_view, Some("Checking bookmark links…"));
            }
            "bookmark_apply_redirect" => {
                let id = obj.get("id").and_then(Value::as_str).unwrap_or("");
                let new_url = obj.get("new_url").and_then(Value::as_str).unwrap_or("");
                let toast = match apply_bookmark_redirect_fix(&state.data_dir, id, new_url) {
                    Ok(_) => "Bookmark URL updated",
                    Err(_) => "Could not update redirect URL",
                };
                state.reload_bookmarked_urls_cache();
                state.sync_sidebar_bookmarks_tree_ui();
                state.push_bookmarks_sync(active_view, Some(toast));
            }
            "focus_tracking_toggle" => {
                let en = obj.get("enabled").and_then(Value::as_bool).unwrap_or(true);
                let _ = zenko_browser_core::set_time_tracking_enabled(&state.data_dir, en);
                let loaded = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(
                    active_view,
                    &loaded.browser,
                    Some(match en {
                        true => "Time tracking enabled",
                        false => "Time tracking paused",
                    }),
                );
            }
            "focus_recategorize" => {
                let dom = obj.get("domain").and_then(Value::as_str).unwrap_or("");
                let cat = SiteCategory::from_str_lossy(
                    obj.get("category").and_then(Value::as_str).unwrap_or("other"),
                );
                let _ = zenko_browser_core::set_domain_category_override(&state.data_dir, dom, cat);
                let loaded = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(
                    active_view,
                    &loaded.browser,
                    Some("Category updated retroactively"),
                );
            }
            "focus_rule_upsert" => {
                let dom = obj.get("domain").and_then(Value::as_str).unwrap_or("");
                let mins = obj.get("daily_limit_mins").and_then(Value::as_u64).unwrap_or(0);
                let redir = obj.get("redirect_url").and_then(Value::as_str).unwrap_or("");
                let en = obj.get("enabled").and_then(Value::as_bool).unwrap_or(true);
                let toast = match zenko_browser_core::upsert_focus_block_rule(
                    &state.data_dir,
                    dom,
                    mins,
                    redir,
                    en,
                ) {
                    Ok(_) => "Focus rule saved",
                    Err(_) => "Invalid domain for focus rule",
                };
                let loaded = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &loaded.browser, Some(toast));
            }
            "focus_rule_delete" => {
                let dom = obj.get("domain").and_then(Value::as_str).unwrap_or("");
                let _ = zenko_browser_core::remove_focus_block_rule(&state.data_dir, dom);
                let loaded = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &loaded.browser, Some("Focus rule removed"));
            }
            "focus_session_start" => {
                let mins = obj.get("minutes").and_then(Value::as_u64).unwrap_or(25);
                let label = obj.get("label").and_then(Value::as_str).unwrap_or("Deep Focus");
                let _ = zenko_browser_core::start_focus_session(
                    &state.data_dir,
                    mins,
                    label,
                    Vec::new(),
                    "",
                    zenko_browser_core::now_unix_secs(),
                );
                let loaded = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(
                    active_view,
                    &loaded.browser,
                    Some("Deep Focus session started"),
                );
            }
            "focus_session_stop" => {
                let _ = zenko_browser_core::stop_focus_session(&state.data_dir);
                let loaded = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(
                    active_view,
                    &loaded.browser,
                    Some("Focus session stopped"),
                );
            }
            "focus_snooze" => {
                let dom = obj.get("domain").and_then(Value::as_str).unwrap_or("");
                let mins = obj.get("minutes").and_then(Value::as_u64).unwrap_or(5);
                if zenko_browser_core::snooze_focus_domain(
                    &state.data_dir,
                    dom,
                    mins,
                    zenko_browser_core::now_unix_secs(),
                )
                .is_ok()
                {
                    let clean = zenko_browser_core::normalize_tracker_domain(dom);
                    if !clean.is_empty() {
                        let c_url = WebKitApi::cstring(&format!("https://{clean}/"));
                        unsafe { (state.api.webkit_web_view_load_uri)(active_view, c_url.as_ptr()) };
                    }
                }
            }
            "focus_clear_history" => {
                let clear_rules = obj.get("clear_rules").and_then(Value::as_bool).unwrap_or(false);
                let _ = zenko_browser_core::clear_time_tracker_history(&state.data_dir, clear_rules);
                let loaded = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(
                    active_view,
                    &loaded.browser,
                    Some("Time tracker history cleared"),
                );
            }
            "local_cdn_prefetch_core" => {
                let dir = state.data_dir.clone();
                let api = state.api;
                let loaded = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(
                    active_view,
                    &loaded.browser,
                    Some("Pre-fetching core LocalCDN libraries…"),
                );
                std::thread::spawn(move || {
                    let _ = crate::home_feeds::prefetch_local_cdn_core_pack(&dir);
                    unsafe {
                        (api.g_idle_add)(on_local_cdn_refresh_idle, ptr::null_mut());
                    }
                });
            }
            "local_cdn_clear_cache" => {
                let (removed, freed) =
                    zenko_browser_core::clear_local_cdn_cache(&state.data_dir).unwrap_or((0, 0));
                state.local_cdn_warmed.clear();
                let loaded = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                let msg = format!(
                    "Cleared {removed} LocalCDN asset(s) ({} KB freed)",
                    freed / 1024
                );
                state.push_settings_sync(active_view, &loaded.browser, Some(&msg));
            }
            "history_open_url" => {
                if let Some(u) = obj.get("url").and_then(Value::as_str)
                    && (u.starts_with("http://") || u.starts_with("https://"))
                {
                    state.create_tab(Some(u), false);
                }
            }
            "history_glance_url" => {
                if let Some(u) = obj.get("url").and_then(Value::as_str)
                    && (u.starts_with("http://") || u.starts_with("https://"))
                {
                    state.open_glance_preview(u);
                }
            }
            "history_delete_url" => {
                let url = obj.get("url").and_then(Value::as_str).unwrap_or("");
                if delete_history_url(&state.data_dir, url) {
                    state.refresh_autocomplete();
                    state.push_history_sync(active_view, Some("Removed node from history"));
                }
            }
            "history_delete_domain" => {
                let dom = obj.get("domain").and_then(Value::as_str).unwrap_or("");
                let removed = delete_history_domain(&state.data_dir, dom);
                if removed > 0 {
                    state.refresh_autocomplete();
                    state.push_history_sync(
                        active_view,
                        Some(&format!("Removed {removed} visit(s) for {dom}")),
                    );
                }
            }
            "history_clear_all" => {
                if clear_all_history(&state.data_dir) {
                    state.pending_history_entries.clear();
                    state.refresh_autocomplete();
                    state.push_history_sync(active_view, Some("Cleared all browsing history"));
                }
            }
            "session_restore_now" => {
                let n = state.restore_saved_session_now();
                let loaded = StandaloneBrowserSettings::load_or_default(
                    &state.effective_config_path(),
                );
                let msg = match n {
                    0 => "No saved session tabs found".to_string(),
                    1 => "Restored 1 tab from saved session".to_string(),
                    k => format!("Restored {k} tabs from saved session"),
                };
                state.push_settings_sync(active_view, &loaded.browser, Some(&msg));
            }
            "session_save_checkpoint" => {
                state.save_session_urls();
                state.session_checkpoint_dirty = false;
                let loaded = StandaloneBrowserSettings::load_or_default(
                    &state.effective_config_path(),
                );
                state.push_settings_sync(
                    active_view,
                    &loaded.browser,
                    Some("Saved crash-recovery session checkpoint"),
                );
            }
            "settings_save" => {
                let Some(patch) = obj.get("patch").and_then(Value::as_object) else {
                    return;
                };
                let cfg_path = state.effective_config_path();
                let mut loaded = StandaloneBrowserSettings::load_or_default(&cfg_path);
                let bcfg = &mut loaded.browser;

                if let Some(se) = patch.get("search_engine").and_then(Value::as_str)
                    && !se.trim().is_empty()
                {
                    bcfg.search_engine = se.trim().to_ascii_lowercase();
                    state.search_engine = bcfg.search_engine.clone();
                }
                if let Some(v) = patch.get("restore_last_session").and_then(Value::as_bool) {
                    bcfg.restore_last_session = v;
                    state.restore_session = v;
                }
                if let Some(v) = patch.get("restore_on_crash").and_then(Value::as_bool) {
                    bcfg.restore_on_crash = v;
                    state.restore_on_crash = v;
                }
                if let Some(v) = patch.get("auto_open_pinned_sites").and_then(Value::as_bool) {
                    bcfg.auto_open_pinned_sites = v;
                    state.auto_open_pinned_sites = v;
                }
                if let Some(gt) = patch.get("glance_trigger").and_then(Value::as_str) {
                    let norm = match gt.trim().to_ascii_lowercase().as_str() {
                        "shift_click" => "shift_click",
                        "alt_or_shift" => "alt_or_shift",
                        _ => "alt_click",
                    };
                    bcfg.glance_trigger = norm.to_string();
                    state.glance_trigger = norm.to_string();
                }
                if let Some(v) = patch.get("lazy_session_restore").and_then(Value::as_bool) {
                    bcfg.lazy_session_restore = v;
                    state.lazy_session_restore = v;
                }
                let mut perf_changed = false;
                if let Some(ms) = patch.get("memory_saver_mode").and_then(Value::as_str) {
                    let norm = find_memory_saver_preset(ms).id.to_string();
                    bcfg.memory_saver_mode = norm.clone();
                    if state.memory_saver_mode != norm {
                        state.memory_saver_mode = norm;
                        perf_changed = true;
                    }
                }
                if let Some(v) = patch.get("bfcache_enabled").and_then(Value::as_bool) {
                    bcfg.bfcache_enabled = v;
                    if state.bfcache_enabled != v {
                        state.bfcache_enabled = v;
                        perf_changed = true;
                    }
                }
                if let Some(v) = patch.get("hover_preconnect").and_then(Value::as_bool) {
                    bcfg.hover_preconnect = v;
                    state.hover_preconnect = v;
                }
                if perf_changed {
                    let preset = find_memory_saver_preset(&state.memory_saver_mode);
                    apply_webkit_memory_pressure_diet(
                        &state.api,
                        state.gui,
                        &state.memory_saver_mode,
                    );
                    apply_webkit_settings(
                        &state.api,
                        state.settings,
                        state.gui,
                        state.webgl,
                        state.disable_gpu,
                        state.block_images,
                        state.bfcache_enabled && preset.enable_bfcache,
                    );
                }
                if let Some(w) = patch.get("viewport_width").and_then(Value::as_u64) {
                    bcfg.viewport_width = (w as u32).clamp(320, 3840);
                }
                if let Some(h) = patch.get("viewport_height").and_then(Value::as_u64) {
                    bcfg.viewport_height = (h as u32).clamp(320, 3840);
                }
                let mut shield_changed = false;
                if let Some(v) = patch.get("block_trackers").and_then(Value::as_bool) {
                    bcfg.block_trackers = v;
                    if state.block_trackers != v {
                        state.block_trackers = v;
                        shield_changed = true;
                    }
                }
                if let Some(lvl) = patch.get("adblock_level").and_then(Value::as_str)
                    && !lvl.trim().is_empty()
                {
                    let parsed = AdblockLevel::parse(lvl);
                    bcfg.adblock_level = parsed.as_str().to_string();
                    if state.adblock_level != parsed {
                        state.adblock_level = parsed;
                        shield_changed = true;
                    }
                }
                if let Some(v) = patch.get("youtube_ad_shield").and_then(Value::as_bool) {
                    bcfg.youtube_ad_shield = v;
                    if state.youtube_ad_shield != v {
                        state.youtube_ad_shield = v;
                        shield_changed = true;
                    }
                }
                if let Some(v) = patch.get("cookie_banner_block").and_then(Value::as_bool) {
                    bcfg.cookie_banner_block = v;
                    if state.cookie_banner_block != v {
                        state.cookie_banner_block = v;
                        shield_changed = true;
                    }
                }
                if let Some(v) = patch.get("strip_tracking_params").and_then(Value::as_bool) {
                    bcfg.strip_tracking_params = v;
                    state.strip_tracking_params = v;
                }
                if let Some(v) = patch.get("debounce_redirects").and_then(Value::as_bool) {
                    bcfg.debounce_redirects = v;
                    state.debounce_redirects = v;
                }
                if let Some(v) = patch.get("https_first").and_then(Value::as_bool) {
                    bcfg.https_first = v;
                    state.https_first = v;
                }
                if let Some(v) = patch.get("fingerprint_farbling").and_then(Value::as_bool) {
                    bcfg.fingerprint_farbling = v;
                    if state.fingerprint_farbling != v {
                        state.fingerprint_farbling = v;
                        shield_changed = true;
                    }
                }
                if let Some(v) = patch.get("local_cdn_enabled").and_then(Value::as_bool) {
                    bcfg.local_cdn_enabled = v;
                    if state.local_cdn_enabled != v {
                        state.local_cdn_enabled = v;
                        shield_changed = true;
                    }
                }
                if let Some(v) = patch.get("local_cdn_strip_metadata").and_then(Value::as_bool) {
                    bcfg.local_cdn_strip_metadata = v;
                    state.local_cdn_strip_metadata = v;
                }
                if let Some(raw_gf) = patch.get("google_fonts_mode").and_then(Value::as_str) {
                    let norm_gf = GoogleFontsMode::from_str_lossy(raw_gf).as_str().to_string();
                    bcfg.google_fonts_mode = norm_gf.clone();
                    if state.google_fonts_mode != norm_gf {
                        state.google_fonts_mode = norm_gf;
                        shield_changed = true;
                    }
                }
                if let Some(v) = patch.get("compact_mode").and_then(Value::as_bool) {
                    bcfg.compact_mode = v;
                    state.set_compact_mode(v, false);
                }
                if let Some(fd) = patch.get("forgetful_domains").and_then(Value::as_array) {
                    let parsed_fd: Vec<String> = fd
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_ascii_lowercase())
                        .filter(|s| !s.is_empty())
                        .collect();
                    bcfg.forgetful_domains = parsed_fd.clone();
                    state.forgetful_domains = parsed_fd;
                }
                if let Some(raw_proxy) = patch.get("proxy_url").and_then(Value::as_str) {
                    if let Ok(spec) = parse_network_proxy_spec(raw_proxy) {
                        let normalized = match spec {
                            NetworkProxySpec::SystemDefault => String::new(),
                            NetworkProxySpec::DirectNoProxy => "direct".to_string(),
                            NetworkProxySpec::Custom(ref u) => u.clone(),
                        };
                        bcfg.proxy_url = normalized.clone();
                        state.proxy_url = normalized;
                        state.apply_network_proxy_all();
                    }
                }
                if let Some(al) = patch.get("adblock_allowlist").and_then(Value::as_array) {
                    let parsed_al: Vec<String> = al
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_ascii_lowercase())
                        .filter(|s| !s.is_empty())
                        .collect();
                    bcfg.adblock_allowlist = parsed_al.clone();
                    if state.adblock_allowlist != parsed_al {
                        state.adblock_allowlist = parsed_al;
                        shield_changed = true;
                    }
                }
                if shield_changed {
                    state.reload_shield_filters();
                }
                if let Some(v) = patch.get("remember_sessions").and_then(Value::as_bool) {
                    bcfg.remember_sessions = v;
                    state.remember_sessions = v;
                }
                if let Some(v) = patch.get("save_history").and_then(Value::as_bool) {
                    bcfg.save_history = v;
                    state.save_history = !state.private_mode && state.standalone && v;
                }
                if let Some(bk) = patch.get("backend").and_then(Value::as_str)
                    && !bk.trim().is_empty()
                {
                    bcfg.backend = bk.trim().to_ascii_lowercase();
                }
                if let Some(v) = patch.get("auto_domain_routing").and_then(Value::as_bool) {
                    bcfg.auto_domain_routing = v;
                }
                if let Some(v) = patch.get("headless_fast_engine").and_then(Value::as_bool) {
                    bcfg.headless_fast_engine = v;
                }
                if let Some(v) = patch.get("tab_suspend_secs").and_then(Value::as_u64) {
                    bcfg.tab_suspend_secs = v.min(3600);
                }
                if let Some(v) = patch.get("idle_timeout_secs").and_then(Value::as_u64) {
                    bcfg.idle_timeout_secs = v.clamp(15, 7200);
                }
                if let Some(v) = patch.get("no_focus_steal").and_then(Value::as_bool) {
                    bcfg.no_focus_steal = v;
                    state.no_focus_steal = v;
                }
                if let Some(v) = patch.get("mute_audio_in_gui").and_then(Value::as_bool) {
                    bcfg.mute_audio_in_gui = v;
                    state.mute_audio = v;
                }
                if let Some(v) = patch.get("debug_logging").and_then(Value::as_bool) {
                    bcfg.debug_logging = v;
                    state.debug_logging = v;
                }
                if let Some(fp) = patch.get("font_preset").and_then(Value::as_str)
                    && !fp.trim().is_empty()
                {
                    bcfg.font_preset = fp.trim().to_ascii_lowercase();
                    state.font_preset = bcfg.font_preset.clone();
                }
                if let Some(ip) = patch.get("icon_pack").and_then(Value::as_str)
                    && !ip.trim().is_empty()
                {
                    bcfg.icon_pack = ip.trim().to_ascii_lowercase();
                    state.icon_pack = bcfg.icon_pack.clone();
                }
                if let Some(tp) = patch.get("theme_preset").and_then(Value::as_str)
                    && !tp.trim().is_empty()
                {
                    bcfg.theme_preset = tp.trim().to_ascii_lowercase();
                    state.theme_preset = bcfg.theme_preset.clone();
                }
                if let Some(cm) = patch.get("color_mode").and_then(Value::as_str) {
                    let norm_cm = match cm.trim().to_ascii_lowercase().as_str() {
                        "light" => "light",
                        "system" => "system",
                        _ => "dark",
                    };
                    bcfg.color_mode = norm_cm.to_string();
                    state.color_mode = bcfg.color_mode.clone();
                }
                let mut layout_changed = false;
                if let Some(sl) = patch.get("shell_layout").and_then(Value::as_str) {
                    let norm_sl = match sl.trim().to_ascii_lowercase().as_str() {
                        "top_bar" => "top_bar",
                        _ => "left_sidebar",
                    };
                    bcfg.shell_layout = norm_sl.to_string();
                    if state.shell_layout != norm_sl {
                        state.shell_layout = norm_sl.to_string();
                        layout_changed = true;
                    }
                }
                if let Some(sbg_val) = patch.get("shell_bg")
                    && let Ok(mut parsed_sbg) =
                        serde_json::from_value::<ShellBackgroundConfig>(sbg_val.clone())
                {
                    let raw_img = parsed_sbg.image_url.trim().to_string();
                    if raw_img.starts_with("data:image/") {
                        if let Ok((uri, _)) = import_image_asset_from_data_url(&state.data_dir, &raw_img) {
                            parsed_sbg.image_url = uri;
                        }
                    } else if expand_local_asset_path(&raw_img).is_some()
                        && let Ok((uri, _)) = import_image_asset_from_local_path(&state.data_dir, &raw_img)
                    {
                        parsed_sbg.image_url = uri;
                    }
                    let clean_sbg = parsed_sbg.sanitized();
                    bcfg.shell_bg = clean_sbg.clone();
                    state.shell_bg = clean_sbg;
                }
                let mut home_changed = false;
                if let Some(hp) = patch.get("home")
                    && let Ok(mut parsed_home) = serde_json::from_value::<HomePageConfig>(hp.clone())
                {
                    let raw_wall = parsed_home.wallpaper_url.trim().to_string();
                    if raw_wall.starts_with("data:image/") {
                        if let Ok((uri, _)) = import_image_asset_from_data_url(&state.data_dir, &raw_wall) {
                            parsed_home.wallpaper_url = uri;
                        }
                    } else if expand_local_asset_path(&raw_wall).is_some()
                        && let Ok((uri, _)) = import_image_asset_from_local_path(&state.data_dir, &raw_wall)
                    {
                        parsed_home.wallpaper_url = uri;
                    }
                    let clean_home = parsed_home.sanitized();
                    if state.home_config != clean_home {
                        home_changed = true;
                    }
                    bcfg.home = clean_home.clone();
                    state.home_config = clean_home;
                }
                if let Some(sb_val) = patch.get("search_bar")
                    && let Ok(parsed_sb) =
                        serde_json::from_value::<ChromeSearchBarConfig>(sb_val.clone())
                {
                    let clean_sb = parsed_sb.sanitized();
                    bcfg.search_bar = clean_sb.clone();
                    state.search_bar_cfg = clean_sb;
                }
                if let Some(tb_val) = patch.get("tabs_ui")
                    && let Ok(parsed_tb) =
                        serde_json::from_value::<ChromeTabsConfig>(tb_val.clone())
                {
                    let clean_tb = parsed_tb.sanitized();
                    bcfg.tabs_ui = clean_tb.clone();
                    state.tabs_ui_cfg = clean_tb;
                }
                let next_theme = patch
                    .get("theme")
                    .and_then(|v| serde_json::from_value::<BrowserThemeColors>(v.clone()).ok())
                    .unwrap_or_else(|| state.theme.clone());
                state.apply_live_theme(next_theme);
                state.sync_shell_bg_live();
                set_search_bar_chrome_visibility(&state.api, &state.chrome, &state.search_bar_cfg);
                state.last_sidebar_key.clear();
                state.sync_workspaces_and_essentials_ui();
                state.sync_sidebar_tabs_ui();
                if layout_changed {
                    let next_layout = state.shell_layout.clone();
                    state.apply_shell_layout(&next_layout);
                }
                if home_changed {
                    state.sync_open_home_tabs();
                    state.trigger_home_feeds_fetch(false);
                }
                let safe_eng = safe_json_for_script(&json!(&state.search_engine));
                let eng_expr = format!(
                    "(() => {{ if (window.__zenkoSyncSearchEngine) window.__zenkoSyncSearchEngine({safe_eng}); }})()"
                );
                for tab in &state.tabs {
                    if !tab.view.is_null() {
                        let (u, _) = state.tab_url_and_title(tab.view);
                        if u.starts_with(ZBROWSER_START_PAGE_URI) {
                            fire_and_forget_js(state.api, tab.view, &eng_expr);
                        }
                    }
                }

                let toast = match save_standalone_browser_settings(&cfg_path, bcfg, &state.theme) {
                    Ok(()) => "Settings saved",
                    Err(_) => "Applied live (failed writing zenko.toml)",
                };
                state.push_settings_sync(active_view, bcfg, Some(toast));
            }
            "adblock_save_custom" => {
                let raw = obj.get("rules").and_then(Value::as_str).unwrap_or("");
                let toast = match save_custom_adblock_rules(&state.data_dir, raw) {
                    Ok(()) => {
                        state.reload_shield_filters();
                        "Custom Shield rules compiled"
                    }
                    Err(_) => "Failed to save custom rules",
                };
                let cfg_path = StandaloneBrowserSettings::default_config_path();
                let mut loaded = StandaloneBrowserSettings::load_or_default(&cfg_path);
                loaded.browser.block_trackers = state.block_trackers;
                loaded.browser.adblock_level = state.adblock_level.as_str().to_string();
                loaded.browser.youtube_ad_shield = state.youtube_ad_shield;
                loaded.browser.adblock_allowlist = state.adblock_allowlist.clone();
                state.push_settings_sync(active_view, &loaded.browser, Some(toast));
            }
            "adblock_update_lists" => {
                let data_dir = state.data_dir.clone();
                let idle_add = state.api.g_idle_add;
                std::thread::spawn(move || {
                    let outcome = update_community_filter_lists(&data_dir);
                    let boxed = Box::new(AdblockListUpdateResult { outcome });
                    unsafe {
                        idle_add(
                            on_adblock_lists_updated,
                            Box::into_raw(boxed) as *mut c_void,
                        );
                    }
                });
            }
            "clear_history" => {
                let hist_path = state.data_dir.join(ZBROWSER_HISTORY_FILENAME);
                let _ = std::fs::remove_file(&hist_path);
                state.refresh_autocomplete();
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some("Browsing history cleared"));
            }
            "clear_cookies" => {
                state.clear_web_caches();
                if let Some(clear_wdm) = state.api.webkit_website_data_manager_clear
                    && !state.website_data_manager.is_null()
                {
                    // Clear memory cache, disk cache, localStorage, sessionStorage, IndexedDB, and cookies.
                    const ALL_BROWSING_DATA_MASK: u32 =
                        (1 << 0) | (1 << 1) | (1 << 3) | (1 << 4) | (1 << 6) | (1 << 8);
                    unsafe {
                        clear_wdm(
                            state.website_data_manager,
                            ALL_BROWSING_DATA_MASK,
                            0,
                            ptr::null_mut(),
                            ptr::null(),
                            ptr::null_mut(),
                        );
                    }
                }
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some("Cache & cookies cleared"));
            }
            "vault_delete_login" => {
                let target_id = obj.get("id").and_then(Value::as_str).unwrap_or("").trim();
                if !target_id.is_empty() {
                    let meta_path = state.data_dir.join(ZBROWSER_SAVED_LOGINS_FILENAME);
                    let mut list: Vec<SavedLoginMeta> = std::fs::read_to_string(&meta_path)
                        .ok()
                        .and_then(|raw| serde_json::from_str(&raw).ok())
                        .unwrap_or_default();
                    let before = list.len();
                    list.retain(|m| m.id != target_id);
                    if list.len() != before
                        && let Ok(bytes) = serde_json::to_vec_pretty(&list)
                    {
                        let _ = write_owner_only_atomic(&meta_path, &bytes);
                    }
                    let _ = state.vault.remove(&format!("{ZBROWSER_VAULT_LOGIN_KEY_PREFIX}{target_id}"));
                    let _ = state.vault.remove(&vault_totp_key_for_login(target_id));
                    let _ = remove_vault_credential_policy(&state.vault, target_id);
                    let _ = append_vault_audit_event(
                        &state.data_dir,
                        "human",
                        "login_delete",
                        target_id,
                        "zenko://settings",
                        "allowed",
                        "removed saved login",
                    );
                }
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some("Saved login removed"));
            }
            "vault_toggle_agent" => {
                let target_id = obj.get("id").and_then(Value::as_str).unwrap_or("").trim();
                let allowed = obj.get("allowed").and_then(Value::as_bool).unwrap_or(false);
                let mut toast = "Could not update login policy";
                if !target_id.is_empty() {
                    let meta_path = state.data_dir.join(ZBROWSER_SAVED_LOGINS_FILENAME);
                    let list: Vec<SavedLoginMeta> = std::fs::read_to_string(&meta_path)
                        .ok()
                        .and_then(|raw| serde_json::from_str(&raw).ok())
                        .unwrap_or_default();
                    if let Some(meta) = list.iter().find(|m| m.id == target_id) {
                        let mut pol = load_vault_credential_policy(&state.vault, target_id).unwrap_or_else(|| {
                            let u = match meta.url.is_empty() {
                                true => format!("https://{}", meta.domain),
                                false => meta.url.clone(),
                            };
                            let canon = canonical_origin(&u);
                            VaultCredentialPolicy {
                                origin: canon.as_ref().map(|c| c.origin.clone()).unwrap_or_else(|| format!("https://{}", meta.domain)),
                                registrable_domain: canon.as_ref().map(|c| c.registrable_domain.clone()).unwrap_or_else(|| meta.domain.clone()),
                                username: meta.username.clone(),
                                agent_autofill_allowed: allowed,
                                require_https: true,
                                uri_match_mode: UriMatchMode::BaseDomain,
                                has_totp: false,
                                env_alias: String::new(),
                                created_at: meta.updated_at.clone(),
                                last_used_at: String::new(),
                                use_count: 0,
                            }
                        });
                        pol.agent_autofill_allowed = allowed;
                        if save_vault_credential_policy(&state.vault, target_id, &pol).is_ok() {
                            toast = match allowed {
                                true => "Autonomous AI blind autofill enabled for this login",
                                false => "Login locked to Human-Only",
                            };
                        }
                    }
                }
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some(toast));
            }
            "vault_login_set_uri_mode" => {
                let target_id = obj.get("id").and_then(Value::as_str).unwrap_or("").trim();
                let mode_str = obj.get("uri_match_mode").and_then(Value::as_str).unwrap_or("base_domain");
                let next_mode = UriMatchMode::parse(mode_str);
                let mut toast = "Could not update URI match mode".to_string();
                if !target_id.is_empty()
                    && let Some(mut pol) = load_vault_credential_policy(&state.vault, target_id)
                {
                    pol.uri_match_mode = next_mode;
                    if save_vault_credential_policy(&state.vault, target_id, &pol).is_ok() {
                        toast = format!("URI match updated to {}", next_mode.as_str());
                    }
                }
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some(&toast));
            }
            "vault_login_set_totp" => {
                let target_id = obj.get("id").and_then(Value::as_str).unwrap_or("").trim();
                let seed = obj.get("secret").and_then(Value::as_str).unwrap_or("").trim();
                let toast = if target_id.is_empty() || seed.is_empty() {
                    "TOTP secret cannot be empty".to_string()
                } else if let Err(err) = parse_totp_spec(seed) {
                    format!("Invalid TOTP secret: {err}")
                } else if state.vault.set(&vault_totp_key_for_login(target_id), seed).is_ok() {
                    if let Some(mut pol) = load_vault_credential_policy(&state.vault, target_id) {
                        pol.has_totp = true;
                        let _ = save_vault_credential_policy(&state.vault, target_id, &pol);
                    }
                    "2FA TOTP secret encrypted in Vault".to_string()
                } else {
                    "Failed to save TOTP secret (is Vault locked?)".to_string()
                };
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some(&toast));
            }
            "vault_login_copy_totp" => {
                let target_id = obj.get("id").and_then(Value::as_str).unwrap_or("").trim();
                let toast = match state.vault.get(&vault_totp_key_for_login(target_id)) {
                    Ok(Some(raw_seed)) => match generate_live_totp(raw_seed.as_str()) {
                        Ok((code, rem)) => {
                            if copy_secret_to_clipboard_with_autoclear(
                                state.api,
                                code.as_str(),
                                ZBROWSER_CLIPBOARD_AUTOCLEAR_SECS,
                            ) {
                                format!("2FA code copied ({rem}s valid · auto-clears in 25s)")
                            } else {
                                "Clipboard unavailable".to_string()
                            }
                        }
                        Err(err) => format!("TOTP error: {err}"),
                    },
                    _ => "No 2FA secret enrolled (or Vault locked)".to_string(),
                };
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some(&toast));
            }
            "vault_enable_keyring" => {
                let toast = match state.vault.enable_os_keyring_protection() {
                    Ok(backend) => {
                        let _ = append_vault_audit_event(
                            &state.data_dir,
                            "human",
                            "enable_keyring",
                            backend.as_str(),
                            "zenko://settings",
                            "allowed",
                            "migrated master key to OS keyring",
                        );
                        format!("Master key moved to {}", backend.as_str())
                    }
                    Err(err) => format!("Keyring migration failed: {err}"),
                };
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some(&toast));
            }
            "vault_set_master_pw" => {
                let pw = obj.get("password").and_then(Value::as_str).unwrap_or("");
                let toast = match state.vault.set_master_password(pw, 30, None) {
                    Ok(()) => {
                        let _ = append_vault_audit_event(
                            &state.data_dir,
                            "human",
                            "enable_master_pw",
                            "argon2id",
                            "zenko://settings",
                            "allowed",
                            "enabled Argon2id Master Password",
                        );
                        "Argon2id Master Password enabled (vault.key wiped)".to_string()
                    }
                    Err(err) => format!("Master Password error: {err}"),
                };
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some(&toast));
            }
            "vault_unlock" => {
                let pw = obj.get("password").and_then(Value::as_str).unwrap_or("");
                let toast = match state.vault.unlock_with_password(pw) {
                    Ok(()) => "Vault unlocked into mlock-pinned RAM".to_string(),
                    Err(err) => format!("Unlock failed: {err}"),
                };
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some(&toast));
            }
            "vault_lock" => {
                state.vault.lock();
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some("Vault locked & RAM key wiped"));
            }
            "vault_disable_master_pw" => {
                let pw = obj.get("password").and_then(Value::as_str).unwrap_or("");
                let toast = match state.vault.disable_master_password(pw) {
                    Ok(backend) => format!("Master Password disabled (key backend: {})", backend.as_str()),
                    Err(err) => format!("Could not disable Master Password: {err}"),
                };
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some(&toast));
            }
            "vault_set_autolock" => {
                let mins = obj.get("minutes").and_then(Value::as_u64).unwrap_or(0) as u32;
                let toast = match state.vault.set_auto_lock_mins(mins) {
                    Ok(()) => match mins {
                        0 => "Vault auto-lock set to Never".to_string(),
                        m => format!("Vault auto-lock set to {m} min"),
                    },
                    Err(err) => format!("Auto-lock error: {err}"),
                };
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some(&toast));
            }
            "vault_env_upsert" => {
                let alias = obj.get("alias").and_then(Value::as_str).unwrap_or("");
                let kind = EnvSecretKind::parse(obj.get("kind").and_then(Value::as_str).unwrap_or("password"));
                let policy = AgentAccessPolicy::parse(
                    obj.get("policy").and_then(Value::as_str).unwrap_or("autonomous_blind"),
                );
                let uri_mode = UriMatchMode::parse(
                    obj.get("uri_match_mode").and_then(Value::as_str).unwrap_or("base_domain"),
                );
                let secret = obj.get("secret").and_then(Value::as_str).unwrap_or("");
                let mask_shots = obj.get("mask_in_screenshots").and_then(Value::as_bool).unwrap_or(true);
                let allowed_origins: Vec<String> = obj
                    .get("allowed_origins")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let toast = match upsert_agent_env_handle(
                    &state.vault,
                    Some(&state.vault),
                    alias,
                    secret,
                    kind,
                    allowed_origins,
                    uri_mode,
                    policy,
                    true,
                    mask_shots,
                    None,
                    "",
                ) {
                    Ok(meta) => {
                        let _ = append_vault_audit_event(
                            &state.data_dir,
                            "human",
                            "env_upsert",
                            &meta.alias,
                            "zenko://settings",
                            "allowed",
                            "configured agent env handle",
                        );
                        format!("Saved handle {{{{env:{}}}}}", meta.alias)
                    }
                    Err(err) => format!("Env handle error: {err}"),
                };
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some(&toast));
            }
            "vault_env_toggle_policy" => {
                let alias = obj.get("alias").and_then(Value::as_str).unwrap_or("").trim();
                let next_pol = AgentAccessPolicy::parse(
                    obj.get("policy").and_then(Value::as_str).unwrap_or("human_only"),
                );
                let mut toast = "Env handle not found".to_string();
                if let Some(ex) = list_agent_env_handles(&state.vault)
                    .into_iter()
                    .find(|m| m.alias.eq_ignore_ascii_case(alias))
                    && let Ok(Some(sec)) = state.vault.get(&zenko_browser_core::vault_env_key(&ex.alias))
                {
                    match upsert_agent_env_handle(
                        &state.vault,
                        Some(&state.vault),
                        &ex.alias,
                        sec.as_str(),
                        ex.kind,
                        ex.allowed_origins,
                        ex.uri_match_mode,
                        next_pol,
                        ex.require_https,
                        ex.mask_in_screenshots,
                        ex.linked_login_id,
                        &ex.notes,
                    ) {
                        Ok(_) => {
                            toast = match next_pol {
                                AgentAccessPolicy::AutonomousBlind => {
                                    format!("{{{{env:{}}}}}: Autonomous AI Blind enabled", ex.alias)
                                }
                                AgentAccessPolicy::HumanOnly => {
                                    format!("{{{{env:{}}}}}: locked to Human-Only", ex.alias)
                                }
                            };
                        }
                        Err(err) => toast = format!("Policy update failed: {err}"),
                    }
                }
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some(&toast));
            }
            "vault_env_delete" => {
                let alias = obj.get("alias").and_then(Value::as_str).unwrap_or("");
                let toast = match delete_agent_env_handle(&state.vault, Some(&state.vault), alias) {
                    Ok(true) => format!("Removed env handle {alias}"),
                    Ok(false) => "Env handle not found".to_string(),
                    Err(err) => format!("Remove failed: {err}"),
                };
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some(&toast));
            }
            "vault_import_payload" => {
                let fmt = obj.get("format").and_then(Value::as_str).unwrap_or("csv");
                let content = obj.get("content").and_then(Value::as_str).unwrap_or("");
                let records = match fmt {
                    "bitwarden_json" => parse_bitwarden_json_export(content).unwrap_or_default(),
                    _ => parse_password_csv_export(content).unwrap_or_default(),
                };
                let meta_path = state.data_dir.join(ZBROWSER_SAVED_LOGINS_FILENAME);
                let mut list: Vec<SavedLoginMeta> = std::fs::read_to_string(&meta_path)
                    .ok()
                    .and_then(|raw| serde_json::from_str(&raw).ok())
                    .unwrap_or_default();
                let now = current_utc_rfc3339();
                let mut imported = 0usize;
                for rec in records {
                    let Some(canon) = canonical_origin(&rec.url) else {
                        continue;
                    };
                    if !canon.is_secure_context || rec.username.is_empty() || rec.password.is_empty() {
                        continue;
                    }
                    let id = format!("lg_{}", zenko_browser_core::new_id());
                    let key = format!("{ZBROWSER_VAULT_LOGIN_KEY_PREFIX}{id}");
                    if state.vault.set(&key, &rec.password).is_err() {
                        continue;
                    }
                    let mut has_totp = false;
                    if let Some(ref t) = rec.totp
                        && !t.trim().is_empty()
                        && state.vault.set(&vault_totp_key_for_login(&id), t.trim()).is_ok()
                    {
                        has_totp = true;
                    }
                    let pol = VaultCredentialPolicy {
                        origin: canon.origin.clone(),
                        registrable_domain: canon.registrable_domain.clone(),
                        username: rec.username.clone(),
                        agent_autofill_allowed: false,
                        require_https: true,
                        uri_match_mode: rec.uri_match_mode,
                        has_totp,
                        env_alias: String::new(),
                        created_at: now.clone(),
                        last_used_at: String::new(),
                        use_count: 0,
                    };
                    let _ = save_vault_credential_policy(&state.vault, &id, &pol);
                    list.insert(
                        0,
                        SavedLoginMeta {
                            id,
                            domain: canon.host.clone(),
                            url: canon.origin,
                            username: rec.username,
                            label: rec.label,
                            remember_session: true,
                            updated_at: now.clone(),
                        },
                    );
                    imported += 1;
                }
                if imported > 0
                    && let Ok(bytes) = serde_json::to_vec_pretty(&list)
                {
                    let _ = write_owner_only_atomic(&meta_path, &bytes);
                    let _ = append_vault_audit_event(
                        &state.data_dir,
                        "human",
                        "vault_import",
                        fmt,
                        "zenko://settings",
                        "allowed",
                        &format!("imported {imported} logins (Human-Only)"),
                    );
                }
                let toast = match imported {
                    0 => "No valid HTTPS logins found in import file".to_string(),
                    n => format!("Imported {n} encrypted logins (Human-Only by default)"),
                };
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some(&toast));
            }
            "vault_gen_password" => {
                let pw = generate_default_strong_password();
                let toast = match copy_secret_to_clipboard_with_autoclear(
                    state.api,
                    pw.as_str(),
                    ZBROWSER_CLIPBOARD_AUTOCLEAR_SECS,
                ) {
                    true => "Strong 20-char password copied (auto-clears in 25s)",
                    false => "Clipboard unavailable",
                };
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some(toast));
            }
            "vault_remove_never" => {
                let target_dom = obj.get("domain").and_then(Value::as_str).unwrap_or("").trim();
                if !target_dom.is_empty() {
                    let path = state.data_dir.join(ZBROWSER_LOGIN_NEVER_FILENAME);
                    let mut list: Vec<String> = std::fs::read_to_string(&path)
                        .ok()
                        .and_then(|s| serde_json::from_str(&s).ok())
                        .unwrap_or_default();
                    let before = list.len();
                    list.retain(|d| !d.eq_ignore_ascii_case(target_dom));
                    if list.len() != before
                        && let Ok(bytes) = serde_json::to_vec_pretty(&list)
                    {
                        let _ = write_owner_only_atomic(&path, &bytes);
                    }
                }
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some("Domain removed from Never-Save list"));
            }
            "set_default_browser" => {
                let desktop_id = format!("{ZBROWSER_APP_ID}.desktop");
                let ok = std::process::Command::new("xdg-settings")
                    .args(["set", "default-web-browser", &desktop_id])
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                let msg = match ok {
                    true => "Zenko Browser set as system default",
                    false => "xdg-settings unavailable on this system",
                };
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some(msg));
            }
            "custom_bang_upsert" => {
                let tag = obj.get("tag").and_then(Value::as_str).unwrap_or("");
                let label = obj.get("label").and_then(Value::as_str).unwrap_or("");
                let tpl = obj
                    .get("query_template")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let toast = match upsert_custom_bang(&state.data_dir, tag, label, tpl, "") {
                    Ok(_) => {
                        state.custom_bangs = load_custom_bangs(&state.data_dir);
                        state.refresh_autocomplete();
                        "Custom !bang saved"
                    }
                    Err(_) => "Invalid !bang tag or https:// URL template",
                };
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some(toast));
            }
            "custom_bang_delete" => {
                let tag = obj.get("tag").and_then(Value::as_str).unwrap_or("");
                let _ = delete_custom_bang(&state.data_dir, tag);
                state.custom_bangs = load_custom_bangs(&state.data_dir);
                state.refresh_autocomplete();
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(active_view, &cfg.browser, Some("Custom !bang removed"));
            }
            "container_open_tab" => {
                let cid = obj
                    .get("container_id")
                    .and_then(Value::as_str)
                    .unwrap_or("personal");
                state.create_tab_in_container(None, cid);
                if state.gui {
                    state.load_start_page_on_active();
                }
                focus_url_bar(&state.api, &state.chrome);
            }
            "container_clear" => {
                let cid = obj
                    .get("container_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                state.clear_container_data(cid);
                let cfg = StandaloneBrowserSettings::load_or_default(
                    &StandaloneBrowserSettings::default_config_path(),
                );
                state.push_settings_sync(
                    active_view,
                    &cfg.browser,
                    Some("Container cookies & storage cleared"),
                );
            }
            "pick_image_file" => {
                let target = obj
                    .get("target")
                    .and_then(Value::as_str)
                    .unwrap_or("home")
                    .trim()
                    .to_ascii_lowercase();
                if state.api.gtk_file_chooser_dialog_new.is_none() || state.window.is_null() {
                    let safe_t = safe_json_for_script(&json!(&target));
                    fire_and_forget_js(
                        state.api,
                        active_view,
                        &format!(
                            "(() => {{ if (window.__zenkoTriggerFileFallback) window.__zenkoTriggerFileFallback({safe_t}); }})()"
                        ),
                    );
                    return;
                }
                if let Some(picked) = pick_native_file_gtk(
                    &state.api,
                    state.window,
                    "Choose Background Image",
                    "Images (PNG, JPEG, WebP, GIF, AVIF, SVG)",
                    &["*.png", "*.jpg", "*.jpeg", "*.webp", "*.gif", "*.avif", "*.svg"],
                ) {
                    let cfg_path = state.effective_config_path();
                    let params = json!({
                        "op": "image_import",
                        "source": picked.to_string_lossy(),
                        "target": target,
                    });
                    match execute_customize_op(&state.data_dir, &cfg_path, &params) {
                        Ok(effect) => state.apply_customize_effect(effect),
                        Err(err) => {
                            let loaded = StandaloneBrowserSettings::load_or_default(&cfg_path);
                            state.sync_open_settings_tabs(&loaded.browser, Some(&err));
                        }
                    }
                }
            }
            "import_image_data" => {
                let target = obj
                    .get("target")
                    .and_then(Value::as_str)
                    .unwrap_or("home")
                    .trim()
                    .to_ascii_lowercase();
                let data_url = obj.get("data_url").and_then(Value::as_str).unwrap_or("");
                let cfg_path = state.effective_config_path();
                let params = json!({
                    "op": "image_import",
                    "source": data_url,
                    "target": target,
                });
                match execute_customize_op(&state.data_dir, &cfg_path, &params) {
                    Ok(effect) => state.apply_customize_effect(effect),
                    Err(err) => {
                        let loaded = StandaloneBrowserSettings::load_or_default(&cfg_path);
                        state.sync_open_settings_tabs(&loaded.browser, Some(&err));
                    }
                }
            }
            "import_image_url" => {
                let target = obj
                    .get("target")
                    .and_then(Value::as_str)
                    .unwrap_or("home")
                    .trim()
                    .to_ascii_lowercase();
                let raw_url = obj
                    .get("url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if raw_url.is_empty() {
                    return;
                }
                if raw_url.starts_with("https://") || raw_url.starts_with("http://") {
                    let data_dir = state.data_dir.clone();
                    let idle_fn = state.api.g_idle_add;
                    let _ = std::thread::Builder::new()
                        .name("zenko-img-import".into())
                        .spawn(move || {
                            let asset_uri = import_remote_image_to_asset(&data_dir, &raw_url)
                                .map(|(u, _)| u);
                            let msg = Box::new(RemoteImageImportReadyMsg { target, asset_uri });
                            unsafe {
                                idle_fn(
                                    on_remote_image_import_ready,
                                    Box::into_raw(msg) as *mut c_void,
                                )
                            };
                        });
                } else {
                    let cfg_path = state.effective_config_path();
                    let params = json!({
                        "op": "image_import",
                        "source": raw_url,
                        "target": target,
                    });
                    match execute_customize_op(&state.data_dir, &cfg_path, &params) {
                        Ok(effect) => state.apply_customize_effect(effect),
                        Err(err) => {
                            let loaded = StandaloneBrowserSettings::load_or_default(&cfg_path);
                            state.sync_open_settings_tabs(&loaded.browser, Some(&err));
                        }
                    }
                }
            }
            "pick_font_file" => {
                if state.api.gtk_file_chooser_dialog_new.is_none() || state.window.is_null() {
                    fire_and_forget_js(
                        state.api,
                        active_view,
                        "(() => { if (window.__zenkoTriggerFileFallback) window.__zenkoTriggerFileFallback('font'); })()",
                    );
                    return;
                }
                if let Some(picked) = pick_native_file_gtk(
                    &state.api,
                    state.window,
                    "Import Font File",
                    "Fonts (WOFF2, WOFF, TTF, OTF)",
                    &["*.woff2", "*.woff", "*.ttf", "*.otf"],
                ) {
                    let cfg_path = state.effective_config_path();
                    let params = json!({
                        "op": "font_import",
                        "source": picked.to_string_lossy(),
                        "activate": true,
                    });
                    match execute_customize_op(&state.data_dir, &cfg_path, &params) {
                        Ok(effect) => state.apply_customize_effect(effect),
                        Err(err) => {
                            let loaded = StandaloneBrowserSettings::load_or_default(&cfg_path);
                            state.sync_open_settings_tabs(&loaded.browser, Some(&err));
                        }
                    }
                }
            }
            "import_custom_font" => {
                let mut params = Value::Object(obj.clone());
                if let Some(map) = params.as_object_mut() {
                    map.insert("op".into(), json!("font_import"));
                }
                let cfg_path = state.effective_config_path();
                match execute_customize_op(&state.data_dir, &cfg_path, &params) {
                    Ok(effect) => state.apply_customize_effect(effect),
                    Err(err) => {
                        let loaded = StandaloneBrowserSettings::load_or_default(&cfg_path);
                        state.sync_open_settings_tabs(&loaded.browser, Some(&err));
                    }
                }
            }
            "delete_custom_font" => {
                let cfg_path = state.effective_config_path();
                let params = json!({
                    "op": "font_delete",
                    "id": obj.get("id").and_then(Value::as_str).unwrap_or(""),
                });
                if let Ok(effect) = execute_customize_op(&state.data_dir, &cfg_path, &params) {
                    state.apply_customize_effect(effect);
                }
            }
            "import_custom_icon_pack" => {
                let mut params = Value::Object(obj.clone());
                if let Some(map) = params.as_object_mut() {
                    map.insert("op".into(), json!("icon_pack_upsert"));
                }
                let cfg_path = state.effective_config_path();
                match execute_customize_op(&state.data_dir, &cfg_path, &params) {
                    Ok(effect) => state.apply_customize_effect(effect),
                    Err(err) => {
                        let loaded = StandaloneBrowserSettings::load_or_default(&cfg_path);
                        state.sync_open_settings_tabs(&loaded.browser, Some(&err));
                    }
                }
            }
            "delete_custom_icon_pack" => {
                let cfg_path = state.effective_config_path();
                let params = json!({
                    "op": "icon_pack_delete",
                    "id": obj.get("id").and_then(Value::as_str).unwrap_or(""),
                });
                if let Ok(effect) = execute_customize_op(&state.data_dir, &cfg_path, &params) {
                    state.apply_customize_effect(effect);
                }
            }
            "import_custom_background" => {
                let mut params = Value::Object(obj.clone());
                if let Some(map) = params.as_object_mut() {
                    map.insert("op".into(), json!("background_upsert"));
                }
                let cfg_path = state.effective_config_path();
                match execute_customize_op(&state.data_dir, &cfg_path, &params) {
                    Ok(effect) => state.apply_customize_effect(effect),
                    Err(err) => {
                        let loaded = StandaloneBrowserSettings::load_or_default(&cfg_path);
                        state.sync_open_settings_tabs(&loaded.browser, Some(&err));
                    }
                }
            }
            "delete_custom_background" => {
                let cfg_path = state.effective_config_path();
                let params = json!({
                    "op": "background_delete",
                    "id": obj.get("id").and_then(Value::as_str).unwrap_or(""),
                });
                if let Ok(effect) = execute_customize_op(&state.data_dir, &cfg_path, &params) {
                    state.apply_customize_effect(effect);
                }
            }
            "upsert_custom_widget" => {
                let mut params = Value::Object(obj.clone());
                if let Some(map) = params.as_object_mut() {
                    map.insert("op".into(), json!("widget_upsert"));
                }
                let cfg_path = state.effective_config_path();
                match execute_customize_op(&state.data_dir, &cfg_path, &params) {
                    Ok(effect) => state.apply_customize_effect(effect),
                    Err(err) => {
                        let loaded = StandaloneBrowserSettings::load_or_default(&cfg_path);
                        state.sync_open_settings_tabs(&loaded.browser, Some(&err));
                    }
                }
            }
            "delete_custom_widget" => {
                let cfg_path = state.effective_config_path();
                let params = json!({
                    "op": "widget_delete",
                    "id": obj.get("id").and_then(Value::as_str).unwrap_or(""),
                });
                if let Ok(effect) = execute_customize_op(&state.data_dir, &cfg_path, &params) {
                    state.apply_customize_effect(effect);
                }
            }
            "copy_clean_link" => {
                let raw_u = obj.get("url").and_then(Value::as_str).unwrap_or("");
                let clean = strip_tracking_params(raw_u);
                if !clean.is_empty() && copy_text_to_clipboard(&state.api, &clean) {
                    update_download_pill(&state.api, &state.chrome, Some("✓ Clean link copied"));
                }
            }
            "reader_exit" => {
                state.toggle_reader_mode_active();
            }
            "crash_reload" => {
                let target_url = state
                    .tabs
                    .get_mut(state.active_idx)
                    .map(|t| {
                        t.crash_count = 0;
                        t.last_crash_url.clone()
                    })
                    .unwrap_or_default();
                if target_url.starts_with("http://") || target_url.starts_with("https://") {
                    let c_url = WebKitApi::cstring(&target_url);
                    unsafe { (state.api.webkit_web_view_load_uri)(active_view, c_url.as_ptr()) };
                } else {
                    state.load_start_page_on_active();
                }
            }
            "crash_sleep_others_reload" => {
                let active_idx = state.active_idx;
                let others: Vec<usize> = (0..state.tabs.len())
                    .filter(|&i| i != active_idx)
                    .collect();
                let mut slept = 0usize;
                for idx in others {
                    if state.sleep_tab_at_index(idx) {
                        slept += 1;
                    }
                }
                if slept > 0 {
                    state.clear_web_caches();
                    state.last_sidebar_key.clear();
                    state.sync_sidebar_tabs_ui();
                }
                let target_url = state
                    .tabs
                    .get_mut(active_idx)
                    .map(|t| {
                        t.crash_count = 0;
                        t.last_crash_url.clone()
                    })
                    .unwrap_or_default();
                if target_url.starts_with("http://") || target_url.starts_with("https://") {
                    let c_url = WebKitApi::cstring(&target_url);
                    unsafe { (state.api.webkit_web_view_load_uri)(active_view, c_url.as_ptr()) };
                } else {
                    state.load_start_page_on_active();
                }
            }
            "prefetch_host" => {
                if let Some(u) = obj.get("url").and_then(Value::as_str) {
                    state.prefetch_dns_for_url(u);
                }
            }
            "error_retry" => {
                let target_url = state
                    .tabs
                    .get(state.active_idx)
                    .map(|t| t.last_error_url.clone())
                    .unwrap_or_default();
                if target_url.starts_with("http://") || target_url.starts_with("https://") {
                    state.prefetch_dns_for_url(&target_url);
                    if let Some(tab) = state.tabs.get_mut(state.active_idx) {
                        tab.main_frame_committed = false;
                    }
                    let c_url = WebKitApi::cstring(&target_url);
                    unsafe { (state.api.webkit_web_view_load_uri)(active_view, c_url.as_ptr()) };
                } else {
                    state.load_start_page_on_active();
                }
            }
            "error_back" => unsafe {
                if (state.api.webkit_web_view_can_go_back)(active_view) != 0 {
                    (state.api.webkit_web_view_go_back)(active_view);
                } else {
                    state.load_start_page_on_active();
                }
            },
            "error_home" => {
                state.load_start_page_on_active();
            }
            _ => {}
        }
    });
}

unsafe fn apply_scrollbar_user_stylesheet(
    api: &WebKitApi,
    ucm: *mut c_void,
    theme: &BrowserThemeColors,
) {
    if ucm.is_null() {
        return;
    }
    let (Some(new_ss), Some(add_ss), Some(unref_ss)) = (
        api.webkit_user_style_sheet_new,
        api.webkit_user_content_manager_add_style_sheet,
        api.webkit_user_style_sheet_unref,
    ) else {
        return;
    };
    if let Some(clear_ss) = api.webkit_user_content_manager_remove_all_style_sheets {
        unsafe { clear_ss(ucm) };
    }
    let css = build_webkit_scrollbar_user_css(theme);
    let c_css = WebKitApi::cstring(&css);
    unsafe {
        let sheet = new_ss(
            c_css.as_ptr(),
            WEBKIT_USER_CONTENT_INJECT_ALL_FRAMES,
            WEBKIT_USER_STYLE_LEVEL_USER,
            ptr::null(),
            ptr::null(),
        );
        if !sheet.is_null() {
            add_ss(ucm, sheet);
            unref_ss(sheet);
        }
    }
}

unsafe fn apply_ucm_user_scripts(
    api: &WebKitApi,
    ucm: *mut c_void,
    bridge_mode: BridgeInjectionMode,
    shield_script: Option<&str>,
    theme: &BrowserThemeColors,
) {
    if ucm.is_null() {
        return;
    }
    unsafe {
        if let Some(clear_scripts) = api.webkit_user_content_manager_remove_all_scripts {
            clear_scripts(ucm);
        }
        let (bridge_src, inject_frames) = match bridge_mode {
            BridgeInjectionMode::HumanLightweight => {
                (ZBROWSER_HUMAN_CORE_JS, WEBKIT_USER_CONTENT_INJECT_TOP_FRAME)
            }
            BridgeInjectionMode::FullAgent => {
                (ZBROWSER_BRIDGE_JS, WEBKIT_USER_CONTENT_INJECT_ALL_FRAMES)
            }
        };
        let bridge_c = WebKitApi::cstring(bridge_src);
        let bridge_script = (api.webkit_user_script_new)(
            bridge_c.as_ptr(),
            inject_frames,
            WEBKIT_USER_SCRIPT_INJECT_AT_DOCUMENT_START,
            ptr::null(),
            ptr::null(),
        );
        (api.webkit_user_content_manager_add_script)(ucm, bridge_script);
        (api.webkit_user_script_unref)(bridge_script);

        if let Some(shield_src) = shield_script
            && !shield_src.is_empty()
        {
            let shield_c = WebKitApi::cstring(shield_src);
            let sc = (api.webkit_user_script_new)(
                shield_c.as_ptr(),
                WEBKIT_USER_CONTENT_INJECT_ALL_FRAMES,
                WEBKIT_USER_SCRIPT_INJECT_AT_DOCUMENT_START,
                ptr::null(),
                ptr::null(),
            );
            (api.webkit_user_content_manager_add_script)(ucm, sc);
            (api.webkit_user_script_unref)(sc);
        }

        // Auto JSON Studio: upgrades raw `application/json` pages to a sleek 60/30/10
        // collapsible Tree / Table / Raw viewer at DOCUMENT_END (O(1) no-op on HTML pages).
        let json_viewer_src = build_auto_json_viewer_js(
            &theme.bg,
            &theme.surface,
            &theme.border,
            &theme.text,
            &theme.muted,
            &theme.accent,
        );
        let jv_c = WebKitApi::cstring(&json_viewer_src);
        let jv_script = (api.webkit_user_script_new)(
            jv_c.as_ptr(),
            WEBKIT_USER_CONTENT_INJECT_TOP_FRAME,
            WEBKIT_USER_SCRIPT_INJECT_AT_DOCUMENT_END,
            ptr::null(),
            ptr::null(),
        );
        (api.webkit_user_content_manager_add_script)(ucm, jv_script);
        (api.webkit_user_script_unref)(jv_script);
    }
}

unsafe fn create_bridge_ucm(
    api: &WebKitApi,
    compiled_filter: *mut c_void,
    headless_filter: *mut c_void,
    bridge_mode: BridgeInjectionMode,
    shield_script: Option<&str>,
    theme: &BrowserThemeColors,
) -> *mut c_void {
    let ucm = unsafe { (api.webkit_user_content_manager_new)() };
    unsafe {
        apply_ucm_user_scripts(api, ucm, bridge_mode, shield_script, theme);
        apply_scrollbar_user_stylesheet(api, ucm, theme);
        if let Some(reg_fn) = api.webkit_user_content_manager_register_script_message_handler {
            let h_name = WebKitApi::cstring(ZBROWSER_VAULT_MSG_HANDLER);
            if reg_fn(ucm, h_name.as_ptr()) != 0 {
                let sig = WebKitApi::cstring(&format!(
                    "script-message-received::{ZBROWSER_VAULT_MSG_HANDLER}"
                ));
                (api.g_signal_connect_data)(
                    ucm,
                    sig.as_ptr(),
                    on_vault_script_message as *const c_void,
                    ptr::null_mut(),
                    ptr::null(),
                    0,
                );
            }
            let int_name = WebKitApi::cstring(ZBROWSER_INTERNAL_MSG_HANDLER);
            if reg_fn(ucm, int_name.as_ptr()) != 0 {
                let sig = WebKitApi::cstring(&format!(
                    "script-message-received::{ZBROWSER_INTERNAL_MSG_HANDLER}"
                ));
                (api.g_signal_connect_data)(
                    ucm,
                    sig.as_ptr(),
                    on_internal_script_message as *const c_void,
                    ptr::null_mut(),
                    ptr::null(),
                    0,
                );
            }
            let sh_name = WebKitApi::cstring(ZBROWSER_SHIELD_MSG_HANDLER);
            if reg_fn(ucm, sh_name.as_ptr()) != 0 {
                let sig = WebKitApi::cstring(&format!(
                    "script-message-received::{ZBROWSER_SHIELD_MSG_HANDLER}"
                ));
                (api.g_signal_connect_data)(
                    ucm,
                    sig.as_ptr(),
                    on_shield_script_message as *const c_void,
                    ptr::null_mut(),
                    ptr::null(),
                    0,
                );
            }
            let pre_name = WebKitApi::cstring(ZBROWSER_PRECONNECT_MSG_HANDLER);
            if reg_fn(ucm, pre_name.as_ptr()) != 0 {
                let sig = WebKitApi::cstring(&format!(
                    "script-message-received::{ZBROWSER_PRECONNECT_MSG_HANDLER}"
                ));
                (api.g_signal_connect_data)(
                    ucm,
                    sig.as_ptr(),
                    on_preconnect_script_message as *const c_void,
                    ptr::null_mut(),
                    ptr::null(),
                    0,
                );
            }
        }
        if let Some(add_filter) = api.webkit_user_content_manager_add_filter {
            if !compiled_filter.is_null() {
                add_filter(ucm, compiled_filter);
            }
            if !headless_filter.is_null() {
                add_filter(ucm, headless_filter);
            }
        }
    }
    ucm
}

fn create_container_window(
    api: &WebKitApi,
    gui: bool,
    width: i32,
    height: i32,
    no_focus_steal: bool,
    steal_focus: bool,
    theme: &BrowserThemeColors,
    font_preset: &str,
    icon_pack: &str,
) -> (*mut c_void, ChromeHandles, c_ulong) {
    if gui {
        crate::chrome::install_xdg_app_icon_and_desktop();
    }
    unsafe {
        let window = match (gui, api.gtk_offscreen_window_new) {
            (false, Some(offscreen_new)) => offscreen_new(),
            _ => (api.gtk_window_new)(GTK_WINDOW_TOPLEVEL),
        };
        if gui
            && let (Some(get_scr), Some(get_rgba), Some(set_vis)) = (
                api.gdk_screen_get_default,
                api.gdk_screen_get_rgba_visual,
                api.gtk_widget_set_visual,
            )
        {
            let scr = get_scr();
            if !scr.is_null() {
                let vis = get_rgba(scr);
                if !vis.is_null() {
                    set_vis(window, vis);
                }
            }
        }
        let title_c = WebKitApi::cstring("Zenko Browser");
        (api.gtk_window_set_title)(window, title_c.as_ptr());
        (api.gtk_window_set_default_size)(window, width.max(320), height.max(320));
        (api.gtk_window_resize)(window, width.max(320), height.max(320));

        let chrome = if gui {
            if no_focus_steal && !steal_focus {
                (api.gtk_window_set_focus_on_map)(window, 0);
            }
            let sig_key = WebKitApi::cstring("key-press-event");
            (api.g_signal_connect_data)(
                window,
                sig_key.as_ptr(),
                on_window_key_press as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            let handles = attach_minimal_chrome(
                api,
                window,
                theme,
                font_preset,
                icon_pack,
                send_json_event,
                on_chrome_nav_action,
                on_chrome_url_submit,
                on_chrome_find_change,
                on_sidebar_bm_search_change,
                on_sidebar_bm_folder_submit,
                ChromeExtraCallbacks {
                    on_sidebar_hover_enter,
                    on_sidebar_hover_leave,
                    on_ws_create_submit,
                },
            );
            if !handles.viewport_stage.is_null() {
                let sig_alloc = WebKitApi::cstring("size-allocate");
                (api.g_signal_connect_data)(
                    handles.viewport_stage,
                    sig_alloc.as_ptr(),
                    on_viewport_stage_allocate as *const c_void,
                    ptr::null_mut(),
                    ptr::null(),
                    1, // G_CONNECT_AFTER
                );
            }
            if !handles.devtools_anim_stage.is_null() {
                let sig_draw = WebKitApi::cstring("draw");
                (api.g_signal_connect_data)(
                    handles.devtools_anim_stage,
                    sig_draw.as_ptr(),
                    on_devtools_stage_draw as *const c_void,
                    ptr::null_mut(),
                    ptr::null(),
                    0,
                );
            }
            if !handles.nav_overlay.is_null() {
                let sig_draw = WebKitApi::cstring("draw");
                (api.g_signal_connect_data)(
                    handles.nav_overlay,
                    sig_draw.as_ptr(),
                    on_nav_overlay_draw as *const c_void,
                    ptr::null_mut(),
                    ptr::null(),
                    0,
                );
            }
            let sig_url_changed = WebKitApi::cstring("changed");
            for entry in [handles.url_entry, handles.top_url_entry] {
                if !entry.is_null() {
                    (api.g_signal_connect_data)(
                        entry,
                        sig_url_changed.as_ptr(),
                        on_url_entry_changed as *const c_void,
                        ptr::null_mut(),
                        ptr::null(),
                        0,
                    );
                }
            }
            if !handles.devtools_pane_box.is_null() {
                let sig_alloc = WebKitApi::cstring("size-allocate");
                (api.g_signal_connect_data)(
                    handles.devtools_pane_box,
                    sig_alloc.as_ptr(),
                    on_devtools_spacer_allocate as *const c_void,
                    ptr::null_mut(),
                    ptr::null(),
                    1, // G_CONNECT_AFTER
                );
            }
            let sig_shell_draw = WebKitApi::cstring("draw");
            for shell_w in [
                handles.sidebar_event_box,
                handles.topbar_box,
                handles.sidebar_hotedge,
            ] {
                if !shell_w.is_null() {
                    (api.g_signal_connect_data)(
                        shell_w,
                        sig_shell_draw.as_ptr(),
                        on_shell_bg_draw as *const c_void,
                        ptr::null_mut(),
                        ptr::null(),
                        0,
                    );
                }
            }
            handles
        } else {
            ChromeHandles::default()
        };

        let sig_destroy = WebKitApi::cstring("destroy");
        let destroy_hid = (api.g_signal_connect_data)(
            window,
            sig_destroy.as_ptr(),
            on_window_destroy as *const c_void,
            api.gtk_main_quit as *mut c_void,
            ptr::null(),
            0,
        );
        (window, chrome, destroy_hid)
    }
}

impl EngineState {
    fn render_internal_page_html(&self, uri: &str) -> (String, &'static str) {
        match parse_zenko_scheme_host(uri).to_ascii_lowercase().as_str() {
            "bookmarks" => (
                render_bookmarks_page_html(&self.data_dir, &self.theme),
                ZBROWSER_BOOKMARKS_PAGE_URI,
            ),
            "history" => (
                render_history_graph_page_html(&self.data_dir, &self.theme, &self.font_preset),
                ZBROWSER_HISTORY_PAGE_URI,
            ),
            "settings" => {
                let cfg_path = StandaloneBrowserSettings::default_config_path();
                let mut loaded = StandaloneBrowserSettings::load_or_default(&cfg_path);
                loaded.browser.search_engine = self.search_engine.clone();
                loaded.browser.remember_sessions = self.remember_sessions;
                loaded.browser.save_history = self.save_history;
                loaded.browser.restore_last_session = self.restore_session;
                loaded.browser.restore_on_crash = self.restore_on_crash;
                loaded.browser.auto_open_pinned_sites = self.auto_open_pinned_sites;
                loaded.browser.glance_trigger = self.glance_trigger.clone();
                loaded.browser.search_bar = self.search_bar_cfg.clone();
                loaded.browser.tabs_ui = self.tabs_ui_cfg.clone();
                loaded.browser.lazy_session_restore = self.lazy_session_restore;
                loaded.browser.memory_saver_mode = self.memory_saver_mode.clone();
                loaded.browser.bfcache_enabled = self.bfcache_enabled;
                loaded.browser.hover_preconnect = self.hover_preconnect;
                loaded.browser.debug_logging = self.debug_logging;
                loaded.browser.block_trackers = self.block_trackers;
                loaded.browser.adblock_level = self.adblock_level.as_str().to_string();
                loaded.browser.youtube_ad_shield = self.youtube_ad_shield;
                loaded.browser.adblock_allowlist = self.adblock_allowlist.clone();
                loaded.browser.cookie_banner_block = self.cookie_banner_block;
                loaded.browser.strip_tracking_params = self.strip_tracking_params;
                loaded.browser.debounce_redirects = self.debounce_redirects;
                loaded.browser.https_first = self.https_first;
                loaded.browser.fingerprint_farbling = self.fingerprint_farbling;
                loaded.browser.local_cdn_enabled = self.local_cdn_enabled;
                loaded.browser.local_cdn_strip_metadata = self.local_cdn_strip_metadata;
                loaded.browser.google_fonts_mode = self.google_fonts_mode.clone();
                loaded.browser.compact_mode = self.compact_mode;
                loaded.browser.forgetful_domains = self.forgetful_domains.clone();
                loaded.browser.https_http_allowlist = self.https_http_allowlist.clone();
                loaded.browser.mute_audio_in_gui = self.mute_audio;
                loaded.browser.no_focus_steal = self.no_focus_steal;
                loaded.browser.font_preset = self.font_preset.clone();
                loaded.browser.icon_pack = self.icon_pack.clone();
                loaded.browser.theme_preset = self.theme_preset.clone();
                loaded.browser.color_mode = self.color_mode.clone();
                loaded.browser.shell_layout = self.shell_layout.clone();
                loaded.browser.shell_bg = self.shell_bg.clone();
                loaded.browser.home = self.home_config.clone();
                loaded.browser.proxy_url = self.proxy_url.clone();
                (
                    render_settings_page_html_with_vault(
                        &self.data_dir,
                        &self.profile_dir,
                        &loaded.browser,
                        &self.theme,
                        &self.shield_stats,
                        self.shield_blocked_count,
                        Some(&self.vault),
                    ),
                    ZBROWSER_SETTINGS_PAGE_URI,
                )
            }
            "focus" => {
                let dom = parse_zenko_query_param(uri, "domain").unwrap_or_default();
                let reason = parse_zenko_query_param(uri, "reason")
                    .map(|s| s.replace('+', " "))
                    .unwrap_or_default();
                let spent = parse_zenko_query_param(uri, "spent")
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                let limit = parse_zenko_query_param(uri, "limit")
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                (
                    render_focus_guard_page_html(&dom, &reason, spent, limit, &self.theme),
                    ZBROWSER_FOCUS_PAGE_URI,
                )
            }
            "crash" => {
                let target_tab = parse_zenko_query_param(uri, "tab")
                    .and_then(|tid| self.tabs.iter().find(|t| t.id == tid))
                    .or_else(|| self.tabs.get(self.active_idx))
                    .or_else(|| self.tabs.iter().find(|t| !t.last_crash_url.is_empty()));
                let (crash_url, crash_reason) = match target_tab {
                    Some(t) => (t.last_crash_url.as_str(), t.last_crash_reason.as_str()),
                    None => ("", "crashed"),
                };
                (
                    render_crash_recovery_html(
                        crash_url,
                        crash_reason,
                        &self.theme,
                        &self.font_preset,
                    ),
                    ZBROWSER_CRASH_PAGE_URI,
                )
            }
            "error" => {
                let target_tab = parse_zenko_query_param(uri, "tab")
                    .and_then(|tid| self.tabs.iter().find(|t| t.id == tid))
                    .or_else(|| self.tabs.get(self.active_idx))
                    .or_else(|| self.tabs.iter().find(|t| !t.last_error_url.is_empty()));
                let (err_url, err_code, err_msg) = match target_tab {
                    Some(t) => (
                        t.last_error_url.as_str(),
                        t.last_error_code,
                        t.last_error_msg.as_str(),
                    ),
                    None => ("", 0, ""),
                };
                (
                    render_load_error_html(
                        err_url,
                        err_code,
                        err_msg,
                        &self.theme,
                        &self.font_preset,
                    ),
                    ZBROWSER_ERROR_PAGE_URI,
                )
            }
            _ => (
                render_start_page_html_with_home(
                    &self.data_dir,
                    &self.theme,
                    &self.search_engine,
                    &self.font_preset,
                    &self.icon_pack,
                    &self.home_config,
                ),
                ZBROWSER_START_PAGE_URI,
            ),
        }
    }

    fn load_internal_page_on_active(&self, uri: &str) {
        let Some(view) = self.active_view() else {
            return;
        };
        if self.native_zenko_scheme {
            let c_uri = WebKitApi::cstring(uri);
            unsafe { (self.api.webkit_web_view_load_uri)(view, c_uri.as_ptr()) };
            return;
        }
        let Some(load_html) = self.api.webkit_web_view_load_html else {
            return;
        };
        let (html, base_uri) = self.render_internal_page_html(uri);
        let c_html = WebKitApi::cstring(&html);
        let c_base = WebKitApi::cstring(base_uri);
        unsafe { load_html(view, c_html.as_ptr(), c_base.as_ptr()) };
    }

    fn load_start_page_on_active(&self) {
        self.load_internal_page_on_active(ZBROWSER_START_PAGE_URI);
    }

    /// Promotes `HumanLightweight` (~6 KB `TOP_FRAME`) to `FullAgent` (216 KB `ALL_FRAMES`) on
    /// first AI agent automation request so pure human desktop browsing pays zero AI bridge cost.
    fn ensure_full_agent_bridge(&mut self) {
        if self.bridge_mode == BridgeInjectionMode::FullAgent {
            return;
        }
        self.bridge_mode = BridgeInjectionMode::FullAgent;
        let active_script = match self.block_trackers || self.fingerprint_farbling {
            true => Some(self.shield_script_js.as_str()),
            false => None,
        };
        unsafe {
            apply_ucm_user_scripts(
                &self.api,
                self.user_content,
                self.bridge_mode,
                active_script,
                &self.theme,
            );
            for tab in &self.tabs {
                if !tab.ephemeral_ucm.is_null() {
                    apply_ucm_user_scripts(
                        &self.api,
                        tab.ephemeral_ucm,
                        self.bridge_mode,
                        active_script,
                        &self.theme,
                    );
                }
            }
            for crt in self.containers.values() {
                if !crt.ucm.is_null() {
                    apply_ucm_user_scripts(
                        &self.api,
                        crt.ucm,
                        self.bridge_mode,
                        active_script,
                        &self.theme,
                    );
                }
            }
        }
    }

    /// Opens an internal `zenko://` page cleanly: switches to an existing matching tab if open,
    /// reuses an empty/`zenko://` active tab, or opens a fresh tab so active websites aren't clobbered.
    fn open_internal_page(&mut self, uri: &str) {
        if let Some(existing_idx) = self.tabs.iter().position(|t| {
            let (u, _) = self.tab_effective_url_and_title(t);
            u.starts_with(uri)
        }) {
            self.active_idx = existing_idx;
            unsafe {
                (self.api.gtk_notebook_set_current_page)(self.notebook, existing_idx as c_int);
            }
            self.wake_tab_if_sleeping(existing_idx);
            self.load_internal_page_on_active(uri);
            self.last_header_key.clear();
            self.sync_active_header();
            return;
        }
        let reuse_active = self.active_view().is_some_and(|v| {
            let (u, _) = self.tab_url_and_title(v);
            let t = u.trim();
            t.is_empty()
                || t == "about:blank"
                || t.starts_with("zenko://")
        });
        if !reuse_active {
            self.create_tab(None, false);
        }
        self.load_internal_page_on_active(uri);
        self.last_header_key.clear();
        self.sync_tab_bar_visibility();
        self.sync_active_header();
    }

    fn push_shortcuts_sync(&self) {
        let list = load_pinned_shortcuts(&self.data_dir);
        let payload = safe_json_for_script(&json!(list));
        let expr = format!(
            "window.__zenkoSyncShortcuts && window.__zenkoSyncShortcuts({payload})"
        );
        for tab in &self.tabs {
            if tab.view.is_null() {
                continue;
            }
            let (u, _) = self.tab_url_and_title(tab.view);
            if u.starts_with(ZBROWSER_START_PAGE_URI) {
                fire_and_forget_js(self.api, tab.view, &expr);
            }
        }
    }

    fn push_history_sync(&self, view: *mut c_void, toast: Option<&str>) {
        let payload = build_history_graph_state_payload(&self.data_dir, toast);
        let expr = format!(
            "window.__zenkoHistoryApply && window.__zenkoHistoryApply({})",
            safe_json_for_script(&payload)
        );
        fire_and_forget_js(self.api, view, &expr);
    }

    fn open_site_perm_bar(&mut self) {
        if !self.gui || self.chrome.site_perm_bar.is_null() {
            return;
        }
        let (url, _) = self
            .active_view()
            .map(|v| self.tab_url_and_title(v))
            .unwrap_or_default();
        let host = extract_url_host(&url).unwrap_or_default();
        let pinned = self.workspaces.is_essential(&url);
        let zoom = self
            .active_view()
            .and_then(|v| self.api.webkit_web_view_get_zoom_level.map(|f| unsafe { f(v) }))
            .unwrap_or(1.0);
        let zoom_pct = (zoom * 100.0).round() as i32;
        sync_site_perm_panel(
            &self.api,
            &self.chrome,
            &host,
            &self.site_permissions,
            self.active_bookmarked,
            pinned,
            zoom_pct,
        );
        show_site_perm_bar(&self.api, &self.chrome);
    }

    fn toggle_pin_essential_by_tab_id(&mut self, tab_id: &str) {
        let Some((url, title)) = self
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .map(|t| self.tab_effective_url_and_title(t))
            .filter(|(u, _)| u.starts_with("http://") || u.starts_with("https://"))
        else {
            return;
        };
        let clean_t = make_clean_tab_title(&title, &url);
        let pinned = self.workspaces.toggle_essential(&clean_t, &url);
        let _ = save_workspace_store(&self.data_dir, &self.workspaces);
        self.last_sidebar_key.clear();
        self.sync_workspaces_and_essentials_ui();
        self.sync_sidebar_tabs_ui();
        update_download_pill(
            &self.api,
            &self.chrome,
            Some(match pinned {
                true => "✓ Pinned website to sidebar",
                false => "Unpinned website from sidebar",
            }),
        );
    }

    fn toggle_bookmark_by_tab_id(&mut self, tab_id: &str) {
        let Some((url, title)) = self
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .map(|t| self.tab_effective_url_and_title(t))
            .filter(|(u, _)| u.starts_with("http://") || u.starts_with("https://"))
        else {
            return;
        };
        let bms = load_bookmarks_store(&self.data_dir);
        if let Some(existing) = bms.iter().find(|b| b.url == url) {
            let _ = delete_bookmark_item(&self.data_dir, &existing.id);
            self.bookmarked_urls.remove(&url);
            update_download_pill(&self.api, &self.chrome, Some("Removed bookmark"));
        } else {
            let clean = make_clean_tab_title(&title, &url);
            let _ = upsert_bookmark_item(&self.data_dir, &clean, &url, "", Vec::new());
            self.bookmarked_urls.insert(url);
            update_download_pill(&self.api, &self.chrome, Some("★ Bookmarked page"));
        }
        self.last_sidebar_key.clear();
        self.sync_active_header();
        self.sync_sidebar_tabs_ui();
        if self.sidebar_bookmarks_open {
            self.sync_sidebar_bookmarks_tree_ui();
        }
    }

    fn switch_workspace(&mut self, ws_id: &str) {
        if !self.workspaces.workspaces.iter().any(|w| w.id == ws_id) {
            return;
        }
        if self.workspaces.active_workspace_id == ws_id {
            return;
        }
        self.workspaces.active_workspace_id = ws_id.to_string();
        let _ = save_workspace_store(&self.data_dir, &self.workspaces);
        // Focus the most recently active tab in this workspace, or create a clean tab in it
        if let Some((best_idx, _)) = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| t.workspace_id == ws_id)
            .max_by_key(|(_, t)| t.last_active_at)
        {
            self.active_idx = best_idx;
            unsafe {
                (self.api.gtk_notebook_set_current_page)(self.notebook, best_idx as c_int);
            }
            self.wake_tab_if_sleeping(best_idx);
        } else {
            self.create_tab(None, false);
            if self.gui {
                self.load_start_page_on_active();
            }
        }
        self.session_checkpoint_dirty = true;
        self.last_header_key.clear();
        self.last_sidebar_key.clear();
        self.sync_workspaces_and_essentials_ui();
        self.sync_sidebar_tabs_ui();
        self.sync_active_header();
    }

    fn activate_or_open_essential(&mut self, url: &str) {
        let target_host = extract_url_host(url).unwrap_or_default();
        let existing_idx = self
            .tabs
            .iter()
            .position(|t| {
                let (u, _) = self.tab_effective_url_and_title(t);
                u.eq_ignore_ascii_case(url)
            })
            .or_else(|| {
                if target_host.is_empty() {
                    return None;
                }
                self.tabs.iter().position(|t| {
                    let (u, _) = self.tab_effective_url_and_title(t);
                    extract_url_host(&u)
                        .is_some_and(|h| h.eq_ignore_ascii_case(&target_host))
                })
            });
        if let Some(idx) = existing_idx {
            self.active_idx = idx;
            unsafe {
                (self.api.gtk_notebook_set_current_page)(self.notebook, idx as c_int);
            }
            self.wake_tab_if_sleeping(idx);
            self.last_header_key.clear();
            self.last_sidebar_key.clear();
            self.sync_active_header();
            self.sync_workspaces_and_essentials_ui();
            self.sync_sidebar_tabs_ui();
            return;
        }
        self.create_tab(Some(url), false);
        self.last_sidebar_key.clear();
        self.sync_workspaces_and_essentials_ui();
        self.sync_sidebar_tabs_ui();
    }

    fn sync_workspaces_and_essentials_ui(&mut self) {
        if !self.gui {
            return;
        }
        let mut counts: Vec<(String, usize)> = Vec::new();
        for ws in &self.workspaces.workspaces {
            let c = self
                .tabs
                .iter()
                .filter(|t| t.workspace_id == ws.id)
                .count();
            counts.push((ws.id.clone(), c));
        }
        sync_sidebar_workspaces(
            &self.api,
            &self.chrome,
            &self.workspaces.workspaces,
            &self.workspaces.active_workspace_id,
            &counts,
            SidebarWorkspaceCallbacks {
                on_select: on_sidebar_ws_select,
                on_action: on_sidebar_ws_action,
                on_add_clicked: on_sidebar_ws_add_clicked,
            },
        );

        let active_url = self
            .tabs
            .get(self.active_idx)
            .map(|t| self.tab_effective_url_and_title(t).0)
            .unwrap_or_default();
        let active_host = extract_url_host(&active_url).unwrap_or_default();
        let mut ess_items: Vec<SidebarEssentialRenderItem> =
            Vec::with_capacity(self.workspaces.essentials.len());
        for ess in &self.workspaces.essentials {
            let ess_url = ess.url.as_str();
            let ess_host = extract_url_host(ess_url).unwrap_or_default();
            let mut fav = ptr::null_mut();
            let mut title = match ess.title.trim().is_empty() {
                true => ess_host.clone(),
                false => ess.title.clone(),
            };
            for tab in &self.tabs {
                let (tu, tt) = self.tab_effective_url_and_title(tab);
                let host_match = !ess_host.is_empty()
                    && extract_url_host(&tu).is_some_and(|h| h.eq_ignore_ascii_case(&ess_host));
                if tu.eq_ignore_ascii_case(ess_url) || host_match {
                    if !tt.trim().is_empty() {
                        title = tt;
                    }
                    if !tab.view.is_null() && tab.sleeping_url.is_none() {
                        fav = self
                            .api
                            .webkit_web_view_get_favicon
                            .map(|f| unsafe { f(tab.view) })
                            .unwrap_or(ptr::null_mut());
                    }
                    if !fav.is_null() {
                        break;
                    }
                }
            }
            let is_active = active_url.eq_ignore_ascii_case(ess_url)
                || (!ess_host.is_empty() && ess_host.eq_ignore_ascii_case(&active_host));
            ess_items.push(SidebarEssentialRenderItem {
                url: ess.url.clone(),
                title,
                favicon_surface: fav,
                is_active,
            });
        }
        sync_sidebar_essentials(
            &self.api,
            &self.chrome,
            &ess_items,
            &self.tabs_ui_cfg,
            &self.theme,
            &self.icon_pack,
            SidebarEssentialCallbacks {
                on_activate: on_sidebar_essential_activate,
                on_action: on_sidebar_essential_action,
            },
        );
    }

    fn restore_saved_session_now(&mut self) -> usize {
        let saved = self.load_saved_session_tabs();
        if saved.is_empty() {
            return 0;
        }
        let mut count = 0usize;
        for entry in saved {
            if self.lazy_session_restore {
                let idx = self.create_deferred_tab(&entry.url, &entry.title);
                if !entry.workspace_id.is_empty()
                    && self
                        .workspaces
                        .workspaces
                        .iter()
                        .any(|w| w.id == entry.workspace_id)
                    && let Some(t) = self.tabs.get_mut(idx)
                {
                    t.workspace_id = entry.workspace_id;
                }
            } else {
                let idx = self.create_tab(Some(&entry.url), false);
                if !entry.workspace_id.is_empty()
                    && self
                        .workspaces
                        .workspaces
                        .iter()
                        .any(|w| w.id == entry.workspace_id)
                    && let Some(t) = self.tabs.get_mut(idx)
                {
                    t.workspace_id = entry.workspace_id;
                }
            }
            count += 1;
        }
        self.last_sidebar_key.clear();
        self.sync_workspaces_and_essentials_ui();
        self.sync_sidebar_tabs_ui();
        count
    }

    fn push_bookmarks_sync(&self, view: *mut c_void, toast: Option<&str>) {
        let payload = build_bookmarks_state_payload(&self.data_dir, toast);
        let expr = format!(
            "window.__zenkoSyncState && window.__zenkoSyncState({})",
            safe_json_for_script(&payload)
        );
        fire_and_forget_js(self.api, view, &expr);
    }

    fn push_settings_sync(&self, view: *mut c_void, cfg: &zenko_browser_core::BrowserConfig, toast: Option<&str>) {
        let payload = build_settings_state_payload_with_vault(
            &self.data_dir,
            &self.profile_dir,
            cfg,
            &self.theme,
            Some(&self.shield_stats),
            self.shield_blocked_count,
            Some(&self.vault),
            toast,
        );
        let expr = format!(
            "window.__zenkoSyncState && window.__zenkoSyncState({})",
            safe_json_for_script(&payload)
        );
        fire_and_forget_js(self.api, view, &expr);
    }

    /// Recompiles Zenko Shield's WebKit C++ DFA filter and `DOCUMENT_START` scriptlets live
    /// across the primary, container, and isolated Space tabs without restarting the browser.
    fn reload_shield_filters(&mut self) {
        if let Some(rem_f) = self.api.webkit_user_content_manager_remove_filter_by_id
            && !self.compiled_filter_id.is_empty()
        {
            let cid = WebKitApi::cstring(&self.compiled_filter_id);
            unsafe {
                rem_f(self.user_content, cid.as_ptr());
                for tab in &self.tabs {
                    if !tab.ephemeral_ucm.is_null() {
                        rem_f(tab.ephemeral_ucm, cid.as_ptr());
                    }
                }
                for crt in self.containers.values() {
                    if !crt.ucm.is_null() {
                        rem_f(crt.ucm, cid.as_ptr());
                    }
                }
            }
        }
        let gfonts_mode = GoogleFontsMode::from_str_lossy(&self.google_fonts_mode);
        let mut bundle = build_shield_bundle_cached(
            &self.profile_dir,
            &self.data_dir,
            self.adblock_level,
            self.youtube_ad_shield,
            self.cookie_banner_block,
            self.fingerprint_farbling,
            self.farble_seed,
            &self.adblock_allowlist,
        );
        if gfonts_mode == GoogleFontsMode::Block {
            bundle.filter_id.push_str("-gfblk");
            bundle.rules_json = bundle
                .rules_json
                .map(|j| apply_google_fonts_block_rule(j, gfonts_mode));
        }
        bundle.shield_script_js = append_local_cdn_script(
            bundle.shield_script_js,
            self.local_cdn_enabled,
            gfonts_mode,
        );
        self.preconnect_adblock = None;
        self.compiled_filter_id = bundle.filter_id.clone();
        self.shield_script_js = bundle.shield_script_js;
        self.shield_stats = bundle.stats;

        let active_script =
            match self.block_trackers || self.fingerprint_farbling || self.local_cdn_enabled {
                true => Some(self.shield_script_js.as_str()),
                false => None,
            };
        unsafe {
            apply_ucm_user_scripts(
                &self.api,
                self.user_content,
                self.bridge_mode,
                active_script,
                &self.theme,
            );
            for tab in &self.tabs {
                if !tab.ephemeral_ucm.is_null() {
                    apply_ucm_user_scripts(
                        &self.api,
                        tab.ephemeral_ucm,
                        self.bridge_mode,
                        active_script,
                        &self.theme,
                    );
                }
            }
            for crt in self.containers.values() {
                if !crt.ucm.is_null() {
                    apply_ucm_user_scripts(
                        &self.api,
                        crt.ucm,
                        self.bridge_mode,
                        active_script,
                        &self.theme,
                    );
                }
            }
        }
        if self.block_trackers && !self.filter_store.is_null() {
            let fb_data_dir = self.data_dir.clone();
            let fb_level = self.adblock_level;
            let fb_yt = self.youtube_ad_shield;
            let fb_cb = self.cookie_banner_block;
            let fb_allow = self.adblock_allowlist.clone();
            load_or_compile_filter_async_lazy(
                &self.api,
                self.filter_store,
                bundle.filter_id,
                bundle.rules_json,
                Some(Box::new(move || {
                    let base = build_shield_bundle_full(
                        &fb_data_dir,
                        fb_level,
                        fb_yt,
                        fb_cb,
                        false,
                        0,
                        &fb_allow,
                    )
                    .rules_json
                    .unwrap_or_else(|| "[]".to_string());
                    apply_google_fonts_block_rule(base, gfonts_mode)
                })),
                on_tracker_filter_ready,
            );
        }
        self.sync_shield_badge_ui();
    }

    fn cancel_shell_bg_anim_timer(&mut self) {
        if self.shell_bg_anim_timer != 0 {
            unsafe { (self.api.g_source_remove)(self.shell_bg_anim_timer) };
            self.shell_bg_anim_timer = 0;
        }
    }

    fn queue_shell_bg_redraw(&self) {
        let Some(q_draw) = self.api.gtk_widget_queue_draw else {
            return;
        };
        let vis_fn = self.api.gtk_widget_get_visible;
        for w in [
            self.chrome.sidebar_event_box,
            self.chrome.topbar_box,
            self.chrome.sidebar_hotedge,
        ] {
            if !w.is_null() {
                let is_vis = vis_fn.map(|f| unsafe { f(w) != 0 }).unwrap_or(true);
                if is_vis {
                    unsafe { q_draw(w) };
                }
            }
        }
    }

    fn effective_config_path(&self) -> PathBuf {
        let default_data = StandaloneBrowserSettings::default().resolved_data_dir();
        if self.standalone && self.data_dir == default_data {
            StandaloneBrowserSettings::default_config_path()
        } else {
            self.data_dir.join("zenko.toml")
        }
    }

    fn reload_shell_bg_pixbuf(&mut self) {
        if !self.shell_bg_pixbuf.is_null() {
            unsafe { (self.api.g_object_unref)(self.shell_bg_pixbuf) };
            self.shell_bg_pixbuf = ptr::null_mut();
        }
        if self.gui
            && self.shell_bg.mode == "image"
            && let Some(ref p) = self.shell_bg_image_path
        {
            self.shell_bg_pixbuf = decode_shell_image_pixbuf(&self.api, p);
        }
    }

    fn sync_shell_bg_live(&mut self) {
        if self.shell_bg.mode == "image" && !self.shell_bg.image_url.trim().is_empty() {
            let raw = self.shell_bg.image_url.trim().to_string();
            if raw.starts_with(ZBROWSER_ASSET_URI_PREFIX) {
                self.shell_bg_image_path = resolve_asset_file_path(&self.data_dir, &raw);
            } else if raw.starts_with("data:image/") {
                self.shell_bg_image_path = materialize_shell_bg_data_url(&self.data_dir, &raw);
            } else if expand_local_asset_path(&raw).is_some() {
                self.shell_bg_image_path = import_image_asset_from_local_path(&self.data_dir, &raw)
                    .ok()
                    .map(|(_, p)| p);
            } else if raw.starts_with("https://") || raw.starts_with("http://") {
                if let Some(cached) = cached_shell_bg_remote_path(&self.data_dir, &raw) {
                    self.shell_bg_image_path = Some(cached);
                } else {
                    self.shell_bg_image_path = None;
                    let data_dir = self.data_dir.clone();
                    let idle_fn = self.api.g_idle_add;
                    let _ = std::thread::Builder::new()
                        .name("zenko-shell-bg".into())
                        .spawn(move || {
                            if let Some(path) = fetch_and_cache_shell_bg_remote(&data_dir, &raw) {
                                let msg = Box::new(ShellBgImageReadyMsg { url: raw, path });
                                unsafe {
                                    idle_fn(on_shell_bg_image_ready, Box::into_raw(msg) as *mut c_void)
                                };
                            }
                        });
                }
            } else {
                self.shell_bg_image_path = None;
            }
        } else {
            self.shell_bg_image_path = None;
        }
        self.reload_shell_bg_pixbuf();

        self.shell_custom_layers = if self.shell_bg.mode == "animated" {
            load_custom_studio(&self.data_dir)
                .find_background(&self.shell_bg.animated_id)
                .map(|b| b.shell_layers.clone())
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        let font = resolve_font_spec(&self.data_dir, &self.font_preset);
        apply_theme_css_full(
            &self.api,
            self.chrome.css_provider,
            &self.theme,
            &self.font_preset,
            Some(&font.gtk_family),
            &self.shell_bg,
            self.shell_bg_image_path.as_deref(),
            &self.search_bar_cfg,
            &self.tabs_ui_cfg,
        );

        if self.gui && self.shell_bg.mode == "animated" {
            if self.shell_bg_anim_timer == 0 {
                self.shell_bg_anim_start = Instant::now();
                self.shell_bg_anim_timer = unsafe {
                    (self.api.g_timeout_add_full)(
                        G_PRIORITY_DEFAULT,
                        33,
                        on_shell_bg_anim_tick,
                        ptr::null_mut(),
                        None,
                    )
                };
            }
            self.queue_shell_bg_redraw();
        } else {
            self.cancel_shell_bg_anim_timer();
            self.queue_shell_bg_redraw();
        }
    }

    fn sync_open_studio_tabs(&self) {
        let studio = load_custom_studio(&self.data_dir);
        let safe_studio = safe_json_for_script(&json!(&studio));
        let fonts_css = build_custom_fonts_face_css(&studio.fonts);
        let safe_fonts_css = safe_json_for_script(&json!(fonts_css));
        let expr = format!(
            "(() => {{ const f = document.getElementById('zenkoCustomFonts'); if (f) f.textContent = {safe_fonts_css}; if (window.__zenkoSyncCustomStudio) window.__zenkoSyncCustomStudio({safe_studio}); }})()"
        );
        for tab in &self.tabs {
            if !tab.view.is_null() {
                let (u, _) = self.tab_url_and_title(tab.view);
                if u.starts_with(ZBROWSER_START_PAGE_URI) {
                    fire_and_forget_js(self.api, tab.view, &expr);
                }
            }
        }
    }

    fn sync_open_settings_tabs(&self, bcfg: &BrowserConfig, toast: Option<&str>) {
        for tab in &self.tabs {
            if !tab.view.is_null() {
                let (u, _) = self.tab_url_and_title(tab.view);
                if u.starts_with(ZBROWSER_SETTINGS_PAGE_URI) {
                    self.push_settings_sync(tab.view, bcfg, toast);
                }
            }
        }
    }

    fn apply_customize_effect(&mut self, effect: CustomizeApplyEffect) {
        let bcfg = effect.updated_browser.clone();
        self.search_engine = bcfg.search_engine.clone();
        self.color_mode = bcfg.color_mode.clone();
        self.theme_preset = bcfg.theme_preset.clone();
        self.font_preset = bcfg.font_preset.clone();
        self.icon_pack = bcfg.icon_pack.clone();
        let prev_layout = self.shell_layout.clone();
        self.shell_layout = bcfg.shell_layout.clone();
        let prev_compact = self.compact_mode;
        self.compact_mode = bcfg.compact_mode;
        self.shell_bg = bcfg.shell_bg.clone();
        self.home_config = bcfg.home.clone();
        self.search_bar_cfg = bcfg.search_bar.sanitized();
        self.tabs_ui_cfg = bcfg.tabs_ui.sanitized();
        self.glance_trigger = bcfg.glance_trigger.clone();
        self.restore_on_crash = bcfg.restore_on_crash;
        self.auto_open_pinned_sites = bcfg.auto_open_pinned_sites;

        if effect.reload_theme {
            self.apply_live_theme(effect.updated_theme);
        }
        if effect.reload_shell_bg || effect.reload_theme {
            self.sync_shell_bg_live();
            set_search_bar_chrome_visibility(&self.api, &self.chrome, &self.search_bar_cfg);
            self.last_sidebar_key.clear();
            self.sync_workspaces_and_essentials_ui();
            self.sync_sidebar_tabs_ui();
        }
        if effect.reload_shell_layout {
            if self.compact_mode != prev_compact {
                self.set_compact_mode(self.compact_mode, false);
            }
            if self.shell_layout != prev_layout {
                let next_layout = self.shell_layout.clone();
                self.apply_shell_layout(&next_layout);
            }
        }
        if effect.reload_studio {
            self.sync_open_studio_tabs();
        }
        if effect.reload_home {
            self.sync_open_home_tabs();
            self.trigger_home_feeds_fetch(false);
        }
        if let Some((ref wid, ref data)) = effect.widget_data_push {
            let safe_id = safe_json_for_script(&json!(wid));
            let safe_data = safe_json_for_script(data);
            let expr = format!(
                "(() => {{ if (window.__zenkoUpdateCustomWidgetData) window.__zenkoUpdateCustomWidgetData({safe_id}, {safe_data}); }})()"
            );
            for tab in &self.tabs {
                if !tab.view.is_null() {
                    let (u, _) = self.tab_url_and_title(tab.view);
                    if u.starts_with(ZBROWSER_START_PAGE_URI) {
                        fire_and_forget_js(self.api, tab.view, &expr);
                    }
                }
            }
        }
        if effect.reload_settings {
            self.sync_open_settings_tabs(&bcfg, effect.toast.as_deref());
        }
    }

    fn trigger_home_feeds_fetch(&self, force: bool) {
        let needs_network = self.home_config.widgets.iter().any(|w| {
            matches!(
                w.as_str(),
                "weather" | "solar_orbit" | "air_quality" | "stocks" | "crypto" | "currency"
            )
        });
        if !needs_network {
            return;
        }
        let data_dir = self.data_dir.clone();
        let enabled = self.home_config.widgets.clone();
        let prefs = load_home_widgets_data(&self.data_dir);
        let idle_fn = self.api.g_idle_add;
        let _ = std::thread::Builder::new()
            .name("zenko-home-feeds".into())
            .spawn(move || {
                let feeds = fetch_enabled_home_feeds(&data_dir, &enabled, &prefs, force);
                let ptr = Box::into_raw(Box::new(feeds)) as *mut c_void;
                unsafe { idle_fn(on_home_feeds_ready, ptr) };
            });
    }

    fn sync_open_home_tabs(&self) {
        let safe_home = safe_json_for_script(&json!(&self.home_config));
        let expr = format!(
            "(() => {{ if (window.__zenkoApplyHomeConfig) window.__zenkoApplyHomeConfig({safe_home}); }})()"
        );
        for tab in &self.tabs {
            if !tab.view.is_null() {
                let (u, _) = self.tab_url_and_title(tab.view);
                if u.starts_with(ZBROWSER_START_PAGE_URI) {
                    fire_and_forget_js(self.api, tab.view, &expr);
                }
            }
        }
    }

    fn apply_live_theme(&mut self, theme: BrowserThemeColors) {
        let prefer_dark = !theme.mode.trim().eq_ignore_ascii_case("light");
        apply_gtk_prefer_dark_theme(&self.api, prefer_dark);
        let studio = load_custom_studio(&self.data_dir);
        let active_custom_icons = studio.find_icon_pack(&self.icon_pack).cloned();
        set_active_custom_icon_pack_override(active_custom_icons.clone());
        let font = resolve_font_spec(&self.data_dir, &self.font_preset);
        let custom_fonts_css = build_custom_fonts_face_css(&studio.fonts);
        crate::cairo_icons::clear_cairo_icon_cache();
        apply_theme_css_full(
            &self.api,
            self.chrome.css_provider,
            &theme,
            &self.font_preset,
            Some(&font.gtk_family),
            &self.shell_bg,
            self.shell_bg_image_path.as_deref(),
            &self.search_bar_cfg,
            &self.tabs_ui_cfg,
        );
        apply_chrome_icons(
            &self.api,
            &self.chrome,
            &theme,
            &self.icon_pack,
            self.active_bookmarked,
            self.sidebar_bookmarks_open,
            self.sidebar_pinned,
        );
        set_devtools_button_active(
            &self.api,
            &self.chrome,
            &theme,
            &self.icon_pack,
            self.devtools_open,
        );
        unsafe {
            apply_scrollbar_user_stylesheet(&self.api, self.user_content, &theme);
            if !self.devtools_ucm.is_null() {
                apply_scrollbar_user_stylesheet(&self.api, self.devtools_ucm, &theme);
            }
            if !self.palette_ucm.is_null() {
                apply_scrollbar_user_stylesheet(&self.api, self.palette_ucm, &theme);
            }
        }
        let scheme = match theme.mode.trim().eq_ignore_ascii_case("light") {
            true => "light",
            false => "dark",
        };
        let ip_style = IconPackStyle::parse(&self.icon_pack);
        let (icon_sw, icon_cap, icon_join, icon_anim, ic_search, ic_fwd, ic_plus) =
            if let Some(ref cp) = active_custom_icons {
                (
                    cp.stroke_width.clone(),
                    cp.linecap.clone(),
                    cp.linejoin.clone(),
                    cp.animated,
                    cp.icons
                        .get("search")
                        .cloned()
                        .unwrap_or_else(|| icon_inner_svg(ip_style, ChromeIcon::Search).to_string()),
                    cp.icons
                        .get("forward")
                        .cloned()
                        .unwrap_or_else(|| icon_inner_svg(ip_style, ChromeIcon::Forward).to_string()),
                    cp.icons
                        .get("plus")
                        .cloned()
                        .unwrap_or_else(|| icon_inner_svg(ip_style, ChromeIcon::Plus).to_string()),
                )
            } else {
                (
                    ip_style.stroke_width().to_string(),
                    ip_style.linecap().to_string(),
                    ip_style.linejoin().to_string(),
                    ip_style.is_animated(),
                    icon_inner_svg(ip_style, ChromeIcon::Search).to_string(),
                    icon_inner_svg(ip_style, ChromeIcon::Forward).to_string(),
                    icon_inner_svg(ip_style, ChromeIcon::Plus).to_string(),
                )
            };
        let appearance_sync = json!({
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
            "icon_pack": self.icon_pack,
            "icon_sw": icon_sw,
            "icon_cap": icon_cap,
            "icon_join": icon_join,
            "icon_anim": icon_anim,
            "icons": {
                "search": ic_search,
                "forward": ic_fwd,
                "plus": ic_plus,
            },
        });
        let css_expr = format!(
            "(() => {{ const t = {appearance_sync}; if (window.__zenkoApplyAppearance) {{ window.__zenkoApplyAppearance(t); return; }} const r = document.documentElement.style; r.colorScheme = t.scheme; r.setProperty('--bg', t.bg); r.setProperty('--surface', t.surface); r.setProperty('--border', t.border); r.setProperty('--text', t.text); r.setProperty('--muted', t.muted); r.setProperty('--accent', t.accent); if (t.font_ui) r.setProperty('--font-ui', t.font_ui); if (t.font_display) r.setProperty('--font-display', t.font_display); if (t.font_mono) r.setProperty('--font-mono', t.font_mono); if (t.font_tracking) r.setProperty('--font-tracking', t.font_tracking); }})()"
        );
        for tab in &self.tabs {
            if !tab.view.is_null() {
                apply_webview_background(&self.api, tab.view, &theme);
                if self.gui {
                    apply_viewport_corners(self.api, tab.view, true, &theme);
                }
                let (u, _) = self.tab_url_and_title(tab.view);
                if u.starts_with("zenko://") {
                    fire_and_forget_js(self.api, tab.view, &css_expr);
                }
            }
            if !tab.ephemeral_ucm.is_null() {
                unsafe {
                    apply_scrollbar_user_stylesheet(&self.api, tab.ephemeral_ucm, &theme);
                }
            }
        }
        if !self.devtools_view.is_null() {
            apply_webview_background(&self.api, self.devtools_view, &theme);
            push_js_to_devtools_view(self.api, self.devtools_view, &css_expr);
        }
        if !self.palette_view.is_null() {
            apply_transparent_webview_background(&self.api, self.palette_view);
            let pal_js = build_palette_style_sync_js(&theme, &self.font_preset);
            push_js_to_devtools_view(self.api, self.palette_view, &pal_js);
        }
        self.theme = theme;
        self.last_sidebar_key.clear();
        self.sync_sidebar_tabs_ui();
        self.sync_sidebar_bookmarks_tree_ui();
    }

    fn refresh_autocomplete(&self) {
        if !self.gui || self.chrome.url_completion_store.is_null() {
            return;
        }
        let items = collect_url_autocomplete_entries(&self.data_dir);
        refresh_url_autocomplete(&self.api, &self.chrome, &items);
    }

    fn run_find_query(&self, query: &str) {
        let Some(view) = self.active_view() else {
            return;
        };
        let Some(get_fc) = self.api.webkit_web_view_get_find_controller else {
            return;
        };
        let fc = unsafe { get_fc(view) };
        if fc.is_null() {
            return;
        }
        let trimmed = query.trim();
        if trimmed.is_empty() {
            if let Some(finish) = self.api.webkit_find_controller_search_finish {
                unsafe { finish(fc) };
            }
            return;
        }
        if let Some(search_fn) = self.api.webkit_find_controller_search {
            let c_q = WebKitApi::cstring(trimmed);
            unsafe {
                search_fn(
                    fc,
                    c_q.as_ptr(),
                    WEBKIT_FIND_OPTIONS_CASE_INSENSITIVE | WEBKIT_FIND_OPTIONS_WRAP_AROUND,
                    500,
                );
            }
        }
    }

    fn find_step(&self, forward: bool) {
        let Some(view) = self.active_view() else {
            return;
        };
        let Some(get_fc) = self.api.webkit_web_view_get_find_controller else {
            return;
        };
        let fc = unsafe { get_fc(view) };
        if fc.is_null() {
            return;
        }
        match forward {
            true => {
                if let Some(f) = self.api.webkit_find_controller_search_next {
                    unsafe { f(fc) };
                }
            }
            false => {
                if let Some(f) = self.api.webkit_find_controller_search_previous {
                    unsafe { f(fc) };
                }
            }
        }
    }

    fn close_find_bar(&self) {
        if let Some(view) = self.active_view()
            && let (Some(get_fc), Some(finish)) = (
                self.api.webkit_web_view_get_find_controller,
                self.api.webkit_find_controller_search_finish,
            )
        {
            let fc = unsafe { get_fc(view) };
            if !fc.is_null() {
                unsafe { finish(fc) };
            }
            if let Some(grab) = self.api.gtk_widget_grab_focus {
                unsafe { grab(view) };
            }
        }
        hide_find_bar(&self.api, &self.chrome);
    }

    fn push_closed_tab(&mut self, url: &str) {
        let u = url.trim();
        if !(u.starts_with("http://") || u.starts_with("https://")) {
            return;
        }
        if self.closed_tabs.len() >= ZBROWSER_CLOSED_TABS_MAX {
            self.closed_tabs.remove(0);
        }
        self.closed_tabs.push(u.to_string());
    }

    fn close_tab_at_index(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        let closing_view = self.tabs[idx].view;
        if self
            .pending_sidebar_close
            .as_ref()
            .is_some_and(|p| p.target_view == closing_view)
        {
            self.finish_pending_sidebar_close_immediate();
        }
        if self
            .pending_devtools_close
            .as_ref()
            .is_some_and(|p| p.target_view == closing_view)
        {
            self.finish_pending_devtools_close();
        }
        // Brave-style Forgetful Browsing: purge cookies & web storage when last tab for domain closes.
        let (closing_url, _) = self.tab_effective_url_and_title(&self.tabs[idx]);
        if let Some(closing_host) = extract_url_host(&closing_url)
            && is_domain_in_list(&closing_host, &self.forgetful_domains)
        {
            let still_open = self.tabs.iter().enumerate().any(|(i, t)| {
                i != idx
                    && extract_url_host(&self.tab_effective_url_and_title(t).0)
                        .is_some_and(|h| h == closing_host)
            });
            if !still_open {
                if !self.tabs[idx].view.is_null() {
                    fire_and_forget_js(
                        self.api,
                        self.tabs[idx].view,
                        "try{localStorage.clear();sessionStorage.clear();}catch(_){}",
                    );
                }
                let cm = match self.tabs[idx].ephemeral_cookie_manager.is_null() {
                    false => self.tabs[idx].ephemeral_cookie_manager,
                    true => self
                        .containers
                        .get(&self.tabs[idx].container_id)
                        .map(|c| c.cookie_manager)
                        .filter(|p| !p.is_null())
                        .unwrap_or(self.cookie_manager),
                };
                crate::cookies::clear_cookies_async(
                    self.api,
                    cm,
                    0,
                    Some(&closing_url),
                    drop_noop_rpc,
                );
            }
        }

        let removed = self.tabs.remove(idx);
        unsafe {
            let page_widget = match removed.slot_box.is_null() {
                true => removed.view,
                false => removed.slot_box,
            };
            // Hold a strong ref across `gtk_notebook_remove_page` so `gtk_widget_destroy`
            // never touches an already-freed widget (fixes double-destroy UAF).
            if !page_widget.is_null() {
                if let Some(g_ref) = self.api.g_object_ref {
                    let _ = g_ref(page_widget);
                    (self.api.gtk_notebook_remove_page)(self.notebook, idx as c_int);
                    (self.api.gtk_widget_destroy)(page_widget);
                    (self.api.g_object_unref)(page_widget);
                } else {
                    (self.api.gtk_notebook_remove_page)(self.notebook, idx as c_int);
                }
            } else {
                (self.api.gtk_notebook_remove_page)(self.notebook, idx as c_int);
            }
            if !removed.ephemeral_ucm.is_null() {
                (self.api.g_object_unref)(removed.ephemeral_ucm);
            }
            if !removed.ephemeral_cookie_manager.is_null() {
                (self.api.g_object_unref)(removed.ephemeral_cookie_manager);
            }
            if !removed.ephemeral_context.is_null() {
                (self.api.g_object_unref)(removed.ephemeral_context);
            }
            if !removed.saved_session_state.is_null()
                && let Some(unref_ss) = self.api.webkit_web_view_session_state_unref
            {
                unref_ss(removed.saved_session_state);
            }
        }
        self.clear_web_caches();
        if self.active_idx >= self.tabs.len() {
            self.active_idx = self.tabs.len().saturating_sub(1);
        }
        if !self.tabs.is_empty() {
            unsafe {
                (self.api.gtk_notebook_set_current_page)(
                    self.notebook,
                    self.active_idx as c_int,
                );
            }
            self.wake_tab_if_sleeping(self.active_idx);
        }
    }

    fn save_session_urls(&self) {
        if self.private_mode {
            return;
        }
        let mut entries: Vec<SavedSessionTab> = Vec::new();
        for tab in &self.tabs {
            let (url, title) = self.tab_effective_url_and_title(tab);
            if url.starts_with("http://") || url.starts_with("https://") {
                entries.push(SavedSessionTab {
                    title: make_clean_tab_title(&title, &url),
                    url,
                    workspace_id: tab.workspace_id.clone(),
                });
            }
        }
        persist_session_tabs_if_allowed(&self.data_dir, &entries, self.private_mode);
    }

    fn load_saved_session_tabs(&self) -> Vec<SavedSessionTab> {
        let path = self.data_dir.join(ZBROWSER_LAST_SESSION_FILENAME);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Vec::new();
        };
        parse_saved_session_tabs(&raw)
    }

    fn is_vault_never_domain(&self, domain: &str) -> bool {
        let path = self.data_dir.join(ZBROWSER_LOGIN_NEVER_FILENAME);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return false;
        };
        serde_json::from_str::<Vec<String>>(&raw)
            .unwrap_or_default()
            .iter()
            .any(|d| d.eq_ignore_ascii_case(domain))
    }

    fn offer_vault_login_prompt(&mut self, cand: PendingVaultLogin) {
        if self.private_mode || self.is_vault_never_domain(&cand.domain) {
            return;
        }
        // Skip nagging if this exact (domain, username, password) is already encrypted in SecretVault.
        let meta_path = self.data_dir.join(ZBROWSER_SAVED_LOGINS_FILENAME);
        let existing: Vec<SavedLoginMeta> = std::fs::read_to_string(&meta_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if let Some(found) = existing
            .iter()
            .find(|m| m.domain.eq_ignore_ascii_case(&cand.domain) && m.username.eq_ignore_ascii_case(&cand.username))
        {
            let vault = BrowserVault::open(
                self.data_dir.join(ZBROWSER_VAULT_ENC_FILENAME),
                self.data_dir.join(ZBROWSER_VAULT_KEY_FILENAME),
            );
            let key = format!("{ZBROWSER_VAULT_LOGIN_KEY_PREFIX}{}", found.id);
            if let Ok(Some(stored)) = vault.get(&key)
                && stored.as_str() == cand.password.as_str()
            {
                return;
            }
        }
        show_vault_prompt(&self.api, &self.chrome, &cand.domain, &cand.username);
        self.pending_vault_login = Some(cand);
    }

    fn expire_stale_vault_prompt(&mut self, current_url: &str) {
        let should_clear = match self.pending_vault_login.as_ref() {
            Some(cand) => {
                cand.captured_at.elapsed().as_secs() > ZBROWSER_VAULT_PROMPT_TTL_SECS
                    || canonical_origin(current_url)
                        .is_some_and(|c| c.origin != cand.origin)
            }
            None => false,
        };
        if should_clear {
            self.pending_vault_login = None;
            hide_vault_prompt(&self.api, &self.chrome);
        }
    }

    fn commit_pending_vault_login(&mut self) {
        let Some(cand) = self.pending_vault_login.take() else {
            hide_vault_prompt(&self.api, &self.chrome);
            return;
        };
        hide_vault_prompt(&self.api, &self.chrome);
        if cand.captured_at.elapsed().as_secs() > ZBROWSER_VAULT_PROMPT_TTL_SECS {
            update_download_pill(
                &self.api,
                &self.chrome,
                Some("Vault prompt expired — sign in again to save"),
            );
            return;
        }
        ensure_owner_only_dir(&self.data_dir);
        let meta_path = self.data_dir.join(ZBROWSER_SAVED_LOGINS_FILENAME);
        let mut list: Vec<SavedLoginMeta> = std::fs::read_to_string(&meta_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let now = current_utc_rfc3339();
        let canon = canonical_origin(&cand.url);
        let bound_origin = canon
            .as_ref()
            .map(|c| c.origin.clone())
            .unwrap_or_else(|| cand.origin.clone());
        let reg_domain = canon
            .as_ref()
            .map(|c| c.registrable_domain.clone())
            .unwrap_or_else(|| cand.domain.clone());
        let saved_ok = if let Some(ex) = list
            .iter_mut()
            .find(|m| m.domain.eq_ignore_ascii_case(&cand.domain) && m.username.eq_ignore_ascii_case(&cand.username))
        {
            let key = format!("{ZBROWSER_VAULT_LOGIN_KEY_PREFIX}{}", ex.id);
            if self.vault.set(&key, cand.password.as_str()).is_ok() {
                let prev = load_vault_credential_policy(&self.vault, &ex.id);
                let pol = VaultCredentialPolicy {
                    origin: bound_origin,
                    registrable_domain: reg_domain,
                    username: cand.username.clone(),
                    agent_autofill_allowed: prev.as_ref().map(|p| p.agent_autofill_allowed).unwrap_or(false),
                    require_https: true,
                    uri_match_mode: prev.as_ref().map(|p| p.uri_match_mode).unwrap_or(UriMatchMode::BaseDomain),
                    has_totp: prev.as_ref().map(|p| p.has_totp).unwrap_or(false),
                    env_alias: prev.as_ref().map(|p| p.env_alias.clone()).unwrap_or_default(),
                    created_at: prev
                        .as_ref()
                        .map(|p| p.created_at.clone())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| now.clone()),
                    last_used_at: prev.as_ref().map(|p| p.last_used_at.clone()).unwrap_or_default(),
                    use_count: prev.map(|p| p.use_count).unwrap_or(0),
                };
                let _ = save_vault_credential_policy(&self.vault, &ex.id, &pol);
                let _ = append_vault_audit_event(
                    &self.data_dir,
                    "human",
                    "login_update",
                    &ex.id,
                    &cand.url,
                    "allowed",
                    "updated encrypted login",
                );
                ex.url = cand.url.clone();
                ex.remember_session = true;
                ex.updated_at = now;
                true
            } else {
                false
            }
        } else {
            let id = format!("lg_{}", zenko_browser_core::new_id());
            let key = format!("{ZBROWSER_VAULT_LOGIN_KEY_PREFIX}{id}");
            if self.vault.set(&key, cand.password.as_str()).is_ok() {
                // Human-captured GUI logins default to `agent_autofill_allowed: false` (Human-Only)
                // until explicitly opted-in under zenko://settings -> Vault!
                let pol = VaultCredentialPolicy {
                    origin: bound_origin,
                    registrable_domain: reg_domain,
                    username: cand.username.clone(),
                    agent_autofill_allowed: false,
                    require_https: true,
                    uri_match_mode: UriMatchMode::BaseDomain,
                    has_totp: false,
                    env_alias: String::new(),
                    created_at: now.clone(),
                    last_used_at: String::new(),
                    use_count: 0,
                };
                let _ = save_vault_credential_policy(&self.vault, &id, &pol);
                let _ = append_vault_audit_event(
                    &self.data_dir,
                    "human",
                    "login_save",
                    &id,
                    &cand.url,
                    "allowed",
                    "saved encrypted login (Human-Only)",
                );
                list.insert(
                    0,
                    SavedLoginMeta {
                        id,
                        domain: cand.domain.clone(),
                        url: cand.url.clone(),
                        username: cand.username.clone(),
                        label: format!("{} ({})", cand.domain, cand.username),
                        remember_session: true,
                        updated_at: now,
                    },
                );
                true
            } else {
                false
            }
        };
        if saved_ok && let Ok(bytes) = serde_json::to_vec_pretty(&list) {
            let _ = write_owner_only_atomic(&meta_path, &bytes);
            update_download_pill(
                &self.api,
                &self.chrome,
                Some(&format!("✓ Encrypted in Vault (Human-Only): {}", cand.domain)),
            );
            send_json_event(json!({
                "event": "vault_login_saved",
                "domain": cand.domain,
                "username": cand.username,
            }));
        }
    }

    /// Native human one-click / `Ctrl+Shift+L` origin-verified credential autofill.
    /// Verifies BOTH metadata domain AND AEAD-encrypted `VaultCredentialPolicy` against the
    /// authoritative live WebKit tab URI before injecting credentials into the top-level HTTPS frame.
    fn autofill_active_tab_from_vault(&mut self) {
        let Some(view) = self.active_view() else {
            return;
        };
        let (live_url, _) = self.tab_url_and_title(view);
        let Some(canon) = canonical_origin(&live_url) else {
            update_download_pill(&self.api, &self.chrome, Some("Vault Fill requires an https:// page"));
            return;
        };
        if !canon.is_secure_context {
            update_download_pill(
                &self.api,
                &self.chrome,
                Some("⊘ Refused Vault Fill on insecure HTTP page"),
            );
            return;
        }
        let meta_path = self.data_dir.join(ZBROWSER_SAVED_LOGINS_FILENAME);
        let list: Vec<SavedLoginMeta> = std::fs::read_to_string(&meta_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let found = list.into_iter().find(|m| {
            let bound = match m.url.is_empty() {
                true => m.domain.as_str(),
                false => m.url.as_str(),
            };
            is_credential_origin_match(&live_url, bound, true).is_allowed()
        });
        let Some(meta) = found else {
            update_download_pill(
                &self.api,
                &self.chrome,
                Some(&format!("No saved login for {}", canon.host)),
            );
            return;
        };
        if let Some(mut pol) = load_vault_credential_policy(&self.vault, &meta.id) {
            if !match_credential_uri(&live_url, &pol.origin, pol.uri_match_mode, pol.require_https)
                .is_allowed()
            {
                let _ = append_vault_audit_event(
                    &self.data_dir,
                    "human",
                    "login_autofill",
                    &meta.id,
                    &live_url,
                    "denied",
                    "AEAD URI match denied",
                );
                update_download_pill(
                    &self.api,
                    &self.chrome,
                    Some("⊘ Blocked Vault Fill: AEAD URI match mismatch"),
                );
                return;
            }
            pol.use_count = pol.use_count.saturating_add(1);
            pol.last_used_at = current_utc_rfc3339();
            let _ = save_vault_credential_policy(&self.vault, &meta.id, &pol);
        }
        let key = format!("{ZBROWSER_VAULT_LOGIN_KEY_PREFIX}{}", meta.id);
        let Ok(Some(secret_pw)) = self.vault.get(&key) else {
            update_download_pill(
                &self.api,
                &self.chrome,
                Some("Vault locked or secret missing — unlock in Settings -> Vault"),
            );
            return;
        };
        let live_totp = self
            .vault
            .get(&vault_totp_key_for_login(&meta.id))
            .ok()
            .flatten()
            .and_then(|seed| generate_live_totp(seed.as_str()).ok())
            .map(|(code, _)| code);
        let mut fill_obj = json!({
            "username": meta.username,
            "password": secret_pw.as_str(),
            "submit": false,
        });
        if let Some(ref code) = live_totp
            && let Some(map) = fill_obj.as_object_mut()
        {
            map.insert("totp".into(), json!(code.as_str()));
        }
        let payload = Zeroizing::new(serde_json::to_string(&fill_obj).unwrap_or_default());
        drop(live_totp);
        drop(secret_pw);
        if payload.is_empty() {
            return;
        }
        let _ = append_vault_audit_event(
            &self.data_dir,
            "human",
            "login_autofill",
            &meta.id,
            &live_url,
            "allowed",
            "native Ctrl+Shift+L autofill",
        );
        let expr = Zeroizing::new(format!(
            "((zb) => zb && zb.autofillCredentials && zb.autofillCredentials({}))(window.__zbrowser || window.__zbrowser_core)",
            payload.as_str()
        ));
        fire_and_forget_js(self.api, view, expr.as_str());
        update_download_pill(
            &self.api,
            &self.chrome,
            Some(&format!("✓ Filled {} ({})", meta.username, meta.domain)),
        );
    }

    fn never_save_pending_vault_domain(&mut self) {
        let Some(cand) = self.pending_vault_login.take() else {
            hide_vault_prompt(&self.api, &self.chrome);
            return;
        };
        hide_vault_prompt(&self.api, &self.chrome);
        let path = self.data_dir.join(ZBROWSER_LOGIN_NEVER_FILENAME);
        let mut list: Vec<String> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if !list.iter().any(|d| d.eq_ignore_ascii_case(&cand.domain)) {
            list.push(cand.domain);
            if let Ok(bytes) = serde_json::to_vec_pretty(&list) {
                let _ = write_owner_only_atomic(&path, &bytes);
            }
        }
    }

    fn sync_tab_bar_visibility(&self) {
        // Tabs live exclusively in the Zen-style left sidebar; never duplicate a top tab strip.
        unsafe {
            (self.api.gtk_notebook_set_show_tabs)(self.notebook, 0);
        }
    }

    fn cancel_sidebar_hover_hide_timer(&mut self) {
        if self.sidebar_hover_hide_timer != 0 {
            unsafe { (self.api.g_source_remove)(self.sidebar_hover_hide_timer) };
            self.sidebar_hover_hide_timer = 0;
        }
        self.sidebar_outside_ticks = 0;
    }

    fn sidebar_has_focused_entry(&self) -> bool {
        let Some(has_focus) = self.api.gtk_widget_has_focus else {
            return false;
        };
        [
            self.chrome.url_entry,
            self.chrome.sidebar_bm_search,
            self.chrome.sidebar_bm_folder_entry,
        ]
        .into_iter()
        .any(|w| !w.is_null() && unsafe { has_focus(w) != 0 })
    }

    /// Geometrically verifies via GDK3 (`gdk_window_get_device_position` + `gtk_widget_translate_coordinates`)
    /// whether the live pointer, an active mouse drag, a focused sidebar input, or a GTK popup grab
    /// (tab context menu / URL autocomplete) is currently holding the hover sidebar open.
    /// Immune to GTK3 child `GdkWindow` crossing-event races.
    fn is_pointer_holding_sidebar_open(&self) -> bool {
        if self.sidebar_pinned
            || self.sidebar_has_focused_entry()
            || self.sidebar_anim.as_ref().is_some_and(|a| a.opening)
        {
            return true;
        }
        if let Some(get_grab) = self.api.gtk_grab_get_current
            && !unsafe { get_grab() }.is_null()
        {
            return true;
        }
        let (
            Some(disp_fn),
            Some(seat_fn),
            Some(ptr_fn),
            Some(get_win),
            Some(get_pos),
        ) = (
            self.api.gdk_display_get_default,
            self.api.gdk_display_get_default_seat,
            self.api.gdk_seat_get_pointer,
            self.api.gtk_widget_get_window,
            self.api.gdk_window_get_device_position,
        ) else {
            return self.sidebar_hovered;
        };
        unsafe {
            let disp = disp_fn();
            if disp.is_null() || self.window.is_null() {
                return self.sidebar_hovered;
            }
            let seat = seat_fn(disp);
            if seat.is_null() {
                return self.sidebar_hovered;
            }
            let pointer = ptr_fn(seat);
            let gdk_win = get_win(self.window);
            if pointer.is_null() || gdk_win.is_null() {
                return self.sidebar_hovered;
            }
            let mut px: c_int = -1;
            let mut py: c_int = -1;
            let mut mask: c_uint = 0;
            let _child = get_pos(gdk_win, pointer, &mut px, &mut py, &mut mask);
            if (mask & (GDK_BUTTON1_MASK | GDK_BUTTON2_MASK | GDK_BUTTON3_MASK)) != 0 {
                return true;
            }
            let mut win_alloc = GtkAllocation {
                x: 0,
                y: 0,
                width: self.viewport_width,
                height: self.viewport_height,
            };
            if let Some(get_alloc) = self.api.gtk_widget_get_allocation {
                get_alloc(self.window, &mut win_alloc);
            }
            let mut left_edge: c_int = 0;
            if !self.chrome.sidebar_hotedge.is_null()
                && let Some(xlate) = self.api.gtk_widget_translate_coordinates
            {
                let mut lx: c_int = 0;
                let mut ly: c_int = 0;
                if xlate(self.chrome.sidebar_hotedge, self.window, 0, 0, &mut lx, &mut ly) != 0 {
                    left_edge = lx;
                }
            }
            let open = is_sidebar_visible(&self.api, &self.chrome);
            let mut right_edge = match open {
                true => left_edge + ZBROWSER_SIDEBAR_HOTEDGE_PX + ZBROWSER_SIDEBAR_WIDTH_PX + 12,
                false => left_edge + ZBROWSER_SIDEBAR_HOTEDGE_PX + 4,
            };
            let panel = match self.chrome.sidebar_event_box.is_null() {
                true => self.chrome.sidebar,
                false => self.chrome.sidebar_event_box,
            };
            if open
                && !panel.is_null()
                && let (Some(get_alloc), Some(xlate)) = (
                    self.api.gtk_widget_get_allocation,
                    self.api.gtk_widget_translate_coordinates,
                )
            {
                let mut ralloc = GtkAllocation {
                    x: 0,
                    y: 0,
                    width: 0,
                    height: 0,
                };
                get_alloc(panel, &mut ralloc);
                let mut rx: c_int = 0;
                let mut ry: c_int = 0;
                if xlate(
                    panel,
                    self.window,
                    ralloc.width,
                    0,
                    &mut rx,
                    &mut ry,
                ) != 0
                {
                    right_edge = right_edge.max(rx + 12);
                }
            }
            let max_y = win_alloc.height.max(self.viewport_height);
            px >= left_edge && px <= right_edge && py >= 0 && py <= max_y
        }
    }

    fn cancel_sidebar_hover_enter_timer(&mut self) {
        if self.sidebar_hover_enter_timer != 0 {
            unsafe { (self.api.g_source_remove)(self.sidebar_hover_enter_timer) };
            self.sidebar_hover_enter_timer = 0;
        }
    }

    fn schedule_sidebar_hover_enter(&mut self) {
        if !self.gui || self.sidebar_pinned || self.sidebar_hover_enter_timer != 0 {
            return;
        }
        let sid = unsafe {
            (self.api.g_timeout_add_full)(
                G_PRIORITY_DEFAULT,
                ZBROWSER_SIDEBAR_HOVER_ENTER_DELAY_MS,
                on_sidebar_hover_enter_delay,
                ptr::null_mut(),
                None,
            )
        };
        self.sidebar_hover_enter_timer = sid;
    }

    fn ensure_sidebar_hover_watchdog(&mut self) {
        if !self.gui || self.sidebar_pinned || self.sidebar_hover_hide_timer != 0 {
            return;
        }
        let poll_ms = (ZBROWSER_SIDEBAR_HOVER_HIDE_MS / 2).max(120);
        let sid = unsafe {
            (self.api.g_timeout_add_full)(
                G_PRIORITY_DEFAULT,
                poll_ms,
                on_sidebar_hover_hide_timeout,
                ptr::null_mut(),
                None,
            )
        };
        self.sidebar_hover_hide_timer = sid;
    }

    fn schedule_sidebar_auto_hide(&mut self) {
        if !self.gui || self.sidebar_pinned {
            return;
        }
        self.ensure_sidebar_hover_watchdog();
    }

    fn queue_viewport_redraw(&self) {
        let Some(qdraw) = self.api.gtk_widget_queue_draw else {
            return;
        };
        unsafe {
            if let Some(av) = self.active_view() {
                qdraw(av);
            }
            if !self.notebook.is_null() {
                qdraw(self.notebook);
            }
            if !self.chrome.viewport_paned.is_null() {
                qdraw(self.chrome.viewport_paned);
            }
        }
    }

    fn cancel_sidebar_anim(&mut self) {
        if let Some(anim) = self.sidebar_anim.take() {
            if anim.tick_id != 0
                && !self.window.is_null()
                && let Some(rm_tick) = self.api.gtk_widget_remove_tick_callback
            {
                unsafe { rm_tick(self.window, anim.tick_id) };
            }
            if anim.timeout_id != 0 {
                unsafe { (self.api.g_source_remove)(anim.timeout_id) };
            }
        }
    }

    fn cancel_stage_sync_idle(&mut self) {
        if self.stage_sync_idle != 0 {
            unsafe { (self.api.g_source_remove)(self.stage_sync_idle) };
            self.stage_sync_idle = 0;
        }
    }

    fn schedule_stage_sync(&mut self) {
        if !self.gui || self.chrome.viewport_stage.is_null() || self.stage_sync_idle != 0 {
            return;
        }
        self.stage_sync_idle = unsafe { (self.api.g_idle_add)(on_stage_sync_idle, ptr::null_mut()) };
    }

    fn sync_viewport_stage_layout(&mut self) {
        if !self.gui {
            return;
        }
        let sw = self.stage_width;
        let sh = self.stage_height;
        let visible = is_sidebar_visible(&self.api, &self.chrome);
        let (x, w) = match (&self.pending_sidebar_close, &self.sidebar_anim, visible) {
            // Phase 1 synchronized close: hold left edge anchored beside sidebar while expanding
            // WebKit once to full stage width (zero right-side void).
            (Some(pending), _, _) => (pending.offset_x.max(0), sw),
            // Active 60 FPS open/close push-slide: content_box glides smoothly at full stage width
            // with zero WebKit resize IPCs during the entire slide!
            (None, Some(anim), _) => {
                let dx = ((f64::from(anim.full_width) * self.sidebar_progress).round() as c_int)
                    .clamp(0, anim.full_width);
                (dx, sw)
            }
            // Settled OPEN: genuine side-by-side responsive page resize (`w = sw - inset`, rc == 1).
            (None, None, true) => {
                let inset = sidebar_effective_width(&self.api, &self.chrome);
                if sh > 0 {
                    apply_sidebar_stage_frame(&self.api, &self.chrome, 1.0, inset, sh, 1.0);
                }
                (inset, (sw - inset).max(160))
            }
            // Settled CLOSED: full stage width at x = 0.
            (None, None, false) => (0, sw),
        };
        if sw <= 0 || sh <= 0 {
            if self.chrome.viewport_stage.is_null() {
                apply_viewport_stage_geometry(&self.api, &self.chrome, x, 0, 0);
            }
            return;
        }
        let geom = (x, w, sh);
        if geom != self.last_stage_geom {
            self.last_stage_geom = geom;
            apply_viewport_stage_geometry(&self.api, &self.chrome, x, w, sh);
        }
    }

    fn cancel_pending_sidebar_close(&mut self) {
        if let Some(pending) = self.pending_sidebar_close.take()
            && pending.timeout_id != 0
        {
            unsafe { (self.api.g_source_remove)(pending.timeout_id) };
        }
    }

    fn finish_pending_sidebar_close_immediate(&mut self) {
        let had = self.pending_sidebar_close.is_some();
        self.cancel_pending_sidebar_close();
        if !had {
            return;
        }
        self.sidebar_progress = 0.0;
        set_sidebar_visible(&self.api, &self.chrome, false);
        self.sync_viewport_stage_layout();
        self.queue_viewport_redraw();
    }

    /// Phase 2 of closing the left sidebar: now that WebKit has committed the full-width frame,
    /// smoothly slide the sidebar back into the left bezel while gliding the full-width page from
    /// `x = offset_x -> 0` at 60 FPS with zero extra resize IPCs and zero right-side void.
    fn finish_pending_sidebar_close(&mut self) {
        let Some(pending) = self.pending_sidebar_close.take() else {
            return;
        };
        if pending.timeout_id != 0 {
            unsafe { (self.api.g_source_remove)(pending.timeout_id) };
        }
        if !self.gui {
            return;
        }
        let full_w = pending.offset_x.max(ZBROWSER_SIDEBAR_WIDTH_PX);
        self.sidebar_progress = 1.0;
        self.start_sidebar_slide_anim(false, full_w);
    }

    fn start_sidebar_slide_anim(&mut self, opening: bool, full_width: c_int) {
        self.cancel_sidebar_anim();
        let sh = match self.stage_height > 0 {
            true => self.stage_height,
            false => self.viewport_height.max(320),
        };
        let target_progress = match opening {
            true => 1.0,
            false => 0.0,
        };
        let start_progress = match opening {
            true => self.sidebar_progress.clamp(0.0, 0.99),
            false => self.sidebar_progress.clamp(0.01, 1.0),
        };
        let base_ms = match opening {
            true => f64::from(ZBROWSER_SIDEBAR_TRANSITION_MS),
            false => ZBROWSER_SIDEBAR_CLOSE_MS as f64,
        };
        let frac = (target_progress - start_progress).abs().clamp(0.18, 1.0);
        let duration_ms = (base_ms * frac).round().max(48.0) as u64;

        let init_opacity = match opening {
            true => (0.25 + 0.75 * start_progress).clamp(0.25, 1.0),
            false => start_progress.clamp(0.0, 1.0),
        };
        if opening && !is_sidebar_visible(&self.api, &self.chrome) {
            apply_sidebar_stage_frame(
                &self.api,
                &self.chrome,
                start_progress.max(0.04),
                full_width,
                sh,
                init_opacity,
            );
            set_sidebar_visible(&self.api, &self.chrome, true);
        }

        let mut tick_id: c_uint = 0;
        let mut timeout_id: c_uint = 0;
        if !self.window.is_null()
            && let Some(add_tick) = self.api.gtk_widget_add_tick_callback
        {
            tick_id = unsafe {
                add_tick(
                    self.window,
                    on_sidebar_anim_tick,
                    ptr::null_mut(),
                    None,
                )
            };
        }
        if tick_id == 0 {
            timeout_id = unsafe {
                (self.api.g_timeout_add_full)(
                    G_PRIORITY_DEFAULT,
                    ZBROWSER_ANIM_FRAME_MS,
                    on_sidebar_anim_timeout,
                    ptr::null_mut(),
                    None,
                )
            };
        }
        self.sidebar_anim = Some(SidebarSlideAnim {
            tick_id,
            timeout_id,
            start_progress,
            target_progress,
            opening,
            full_width,
            start_instant: Instant::now(),
            duration_ms,
        });
        self.sync_viewport_stage_layout();
    }

    /// Firefox-style side-by-side sidebar with smooth 60 FPS push-slide + opacity transitions:
    /// - Open: glides sidebar out from the left bezel (`175 ms`, `ease_out_cubic`) while pushing
    ///   `content_box` cleanly rightward (`0 -> S`), then performs ONE responsive page resize when
    ///   landed (`rc == 1`, zero black void).
    /// - Close: pre-expands WebKit once (`rc == 1`) behind the anchored sidebar (`rAF` + `220 ms`
    ///   deadline), then glides sidebar back into the left bezel (`155 ms`, `ease_out_cubic`)
    ///   while gliding the already-reflowed full-width page back (`S -> 0`) with zero void.
    fn set_sidebar_animated(&mut self, visible: bool) {
        if !self.gui {
            return;
        }
        self.cancel_sidebar_hover_enter_timer();
        let was_visible = is_sidebar_visible(&self.api, &self.chrome);
        let was_closing_sync = self.pending_sidebar_close.is_some();
        let was_opening_slide = self.sidebar_anim.as_ref().is_some_and(|a| a.opening);

        if !visible {
            if was_closing_sync || self.sidebar_anim.as_ref().is_some_and(|a| !a.opening) {
                return;
            }
            if !was_visible {
                self.cancel_sidebar_anim();
                self.sidebar_progress = 0.0;
                self.sync_viewport_stage_layout();
                return;
            }
            // Reversing mid-open slide: content_box is STILL full stage width -> slide straight
            // back to 0 without triggering any extra resize!
            if was_opening_slide {
                let full_w = self
                    .sidebar_anim
                    .as_ref()
                    .map(|a| a.full_width)
                    .unwrap_or_else(|| sidebar_effective_width(&self.api, &self.chrome));
                self.start_sidebar_slide_anim(false, full_w);
                return;
            }
            self.cancel_sidebar_anim();
            let offset_x = match self.last_stage_geom.0 > 0 {
                true => self.last_stage_geom.0,
                false => sidebar_effective_width(&self.api, &self.chrome),
            };
            if let Some(av) = self.active_view()
                && !av.is_null()
                && !self.chrome.viewport_stage.is_null()
                && offset_x > 0
                && self.stage_width > offset_x
            {
                let mut cur_w: c_int = 0;
                if let Some(get_alloc) = self.api.gtk_widget_get_allocation {
                    let mut valloc = GtkAllocation {
                        x: 0,
                        y: 0,
                        width: 0,
                        height: 0,
                    };
                    unsafe { get_alloc(av, &mut valloc) };
                    cur_w = valloc.width;
                }
                let target_w = (cur_w + offset_x - 8).max(offset_x);
                self.sidebar_close_gen = self.sidebar_close_gen.wrapping_add(1);
                let generation = self.sidebar_close_gen;
                let timeout_id = unsafe {
                    (self.api.g_timeout_add_full)(
                        G_PRIORITY_DEFAULT,
                        ZBROWSER_RESIZE_SYNC_TIMEOUT_MS,
                        on_sidebar_close_sync_timeout,
                        ptr::null_mut(),
                        None,
                    )
                };
                self.pending_sidebar_close = Some(PendingSidebarClose {
                    generation,
                    offset_x,
                    target_view: av,
                    timeout_id,
                });
                self.sync_viewport_stage_layout();
                let body = format!(
                    "return await new Promise((resolve) => {{ const targetW = {target_w}; let tries = 0; function check() {{ if (window.innerWidth >= targetW || ++tries >= 12) {{ requestAnimationFrame(() => setTimeout(() => requestAnimationFrame(() => resolve(window.innerWidth)), 24)); }} else {{ requestAnimationFrame(check); }} }} requestAnimationFrame(check); }});"
                );
                let c_body = WebKitApi::cstring(&body);
                let ctx = Box::new(SidebarCloseSyncCtx {
                    api: self.api,
                    generation,
                });
                unsafe {
                    (self.api.webkit_web_view_call_async_javascript_function)(
                        av,
                        c_body.as_ptr(),
                        -1,
                        ptr::null_mut(),
                        ptr::null(),
                        ptr::null(),
                        ptr::null_mut(),
                        on_sidebar_close_sync_done,
                        Box::into_raw(ctx) as *mut c_void,
                    );
                }
                return;
            }
            self.sidebar_progress = 1.0;
            self.start_sidebar_slide_anim(false, offset_x.max(ZBROWSER_SIDEBAR_WIDTH_PX));
            return;
        }

        // Opening or reversing a close:
        if let Some(av) = self.active_view() {
            let (u, _) = self.tab_url_and_title(av);
            if u.starts_with("http://") || u.starts_with("https://") {
                sample_page_bg_async(self.api, av);
            }
        }
        if was_closing_sync {
            self.cancel_pending_sidebar_close();
            self.sidebar_progress = 1.0;
            self.sync_viewport_stage_layout();
            self.queue_viewport_redraw();
            return;
        }
        if was_opening_slide {
            return;
        }
        if was_visible && self.sidebar_anim.is_none() && self.sidebar_progress >= 0.99 {
            self.sync_viewport_stage_layout();
            return;
        }
        let full_w = self
            .sidebar_anim
            .as_ref()
            .map(|a| a.full_width)
            .unwrap_or_else(|| sidebar_effective_width(&self.api, &self.chrome));
        if !was_visible {
            self.sidebar_progress = 0.0;
        }
        self.start_sidebar_slide_anim(true, full_w);
    }

    fn step_sidebar_anim(&mut self) -> GBoolean {
        let Some(anim) = self.sidebar_anim.as_ref() else {
            return G_SOURCE_REMOVE;
        };
        let elapsed_ms = anim.start_instant.elapsed().as_secs_f64() * 1000.0;
        let raw_t = (elapsed_ms / (anim.duration_ms.max(1) as f64)).clamp(0.0, 1.0);
        let opening = anim.opening;
        let eased = match opening {
            true => ease_out_cubic(raw_t),
            false => ease_in_out_cubic(raw_t),
        };
        let p = (anim.start_progress + (anim.target_progress - anim.start_progress) * eased)
            .clamp(0.0, 1.0);
        let full_w = anim.full_width;
        let sh = match self.stage_height > 0 {
            true => self.stage_height,
            false => self.viewport_height.max(320),
        };
        self.sidebar_progress = p;
        let opacity = match opening {
            true => (0.20 + 0.80 * p).clamp(0.20, 1.0),
            false => (0.15 + 0.85 * p).clamp(0.0, 1.0),
        };
        apply_sidebar_stage_frame(&self.api, &self.chrome, p, full_w, sh, opacity);
        self.sync_viewport_stage_layout();

        if raw_t >= 1.0 {
            self.sidebar_anim = None;
            if opening {
                self.sidebar_progress = 1.0;
                apply_sidebar_stage_frame(&self.api, &self.chrome, 1.0, full_w, sh, 1.0);
                self.sync_viewport_stage_layout();
                self.queue_viewport_redraw();
            } else {
                self.sidebar_progress = 0.0;
                set_sidebar_visible(&self.api, &self.chrome, false);
                self.sync_viewport_stage_layout();
                self.queue_viewport_redraw();
            }
            return G_SOURCE_REMOVE;
        }
        G_SOURCE_CONTINUE
    }

    fn apply_shell_layout(&mut self, layout: &str) {
        let is_top_bar = layout.trim().eq_ignore_ascii_case("top_bar");
        self.shell_layout = match is_top_bar {
            true => "top_bar".to_string(),
            false => "left_sidebar".to_string(),
        };
        if !self.gui {
            return;
        }
        if is_top_bar {
            self.cancel_sidebar_hover_enter_timer();
            self.cancel_sidebar_hover_hide_timer();
            self.cancel_sidebar_anim();
            self.cancel_pending_sidebar_close();
            self.sidebar_pinned = false;
            self.sidebar_progress = 0.0;
        }
        apply_shell_layout_chrome(&self.api, &self.chrome, is_top_bar && !self.compact_mode);
        self.sync_viewport_stage_layout();
        self.last_sidebar_key.clear();
        self.sync_sidebar_tabs_ui();
        self.last_header_key.clear();
        self.sync_active_header();
        self.queue_viewport_redraw();
    }

    fn reveal_sidebar_and_focus_url(&mut self) {
        if !self.gui {
            return;
        }
        if self.shell_layout == "top_bar" {
            focus_url_bar(&self.api, &self.chrome);
            return;
        }
        self.cancel_sidebar_hover_enter_timer();
        self.sidebar_outside_ticks = 0;
        if !self.sidebar_pinned {
            self.set_sidebar_animated(true);
            self.ensure_sidebar_hover_watchdog();
        }
        focus_url_bar(&self.api, &self.chrome);
    }

    /// Toggles Firefox-style pinned side-by-side sidebar (`Ctrl+B` / Pin button `◧`).
    /// Both pinned and hover states use the exact same 1-shot side-by-side layout split.
    fn toggle_sidebar_pin(&mut self) {
        if !self.gui {
            return;
        }
        self.cancel_sidebar_hover_enter_timer();
        self.cancel_sidebar_hover_hide_timer();
        self.sidebar_pinned = !self.sidebar_pinned;
        let pinned = self.sidebar_pinned;
        self.set_sidebar_animated(pinned);
        apply_chrome_icons(
            &self.api,
            &self.chrome,
            &self.theme,
            &self.icon_pack,
            self.active_bookmarked,
            self.sidebar_bookmarks_open,
            pinned,
        );
        set_devtools_button_active(
            &self.api,
            &self.chrome,
            &self.theme,
            &self.icon_pack,
            self.devtools_open,
        );
        self.sync_tab_bar_visibility();
    }

    fn set_sidebar_bookmarks_open(&mut self, open: bool) {
        if !self.gui {
            return;
        }
        if open && !is_sidebar_visible(&self.api, &self.chrome) {
            self.sidebar_outside_ticks = 0;
            self.set_sidebar_animated(true);
            self.ensure_sidebar_hover_watchdog();
        }
        self.sidebar_bookmarks_open = open;
        if !open {
            self.sidebar_bm_renaming_cat = None;
        }
        set_sidebar_bookmarks_mode(&self.api, &self.chrome, open);
        apply_chrome_icons(
            &self.api,
            &self.chrome,
            &self.theme,
            &self.icon_pack,
            self.active_bookmarked,
            open,
            self.sidebar_pinned,
        );
        set_devtools_button_active(
            &self.api,
            &self.chrome,
            &self.theme,
            &self.icon_pack,
            self.devtools_open,
        );
        if open {
            self.sync_sidebar_bookmarks_tree_ui();
        }
        self.sync_tab_bar_visibility();
    }

    fn toggle_sidebar_bookmarks_panel(&mut self) {
        if !self.gui {
            return;
        }
        if !is_sidebar_visible(&self.api, &self.chrome) {
            self.set_sidebar_bookmarks_open(true);
            return;
        }
        let next = !self.sidebar_bookmarks_open;
        self.set_sidebar_bookmarks_open(next);
    }

    fn bookmark_active_tab_into_category(&mut self, category: &str) {
        let Some(view) = self.active_view() else {
            return;
        };
        let (url, title) = self.tab_url_and_title(view);
        let trimmed = url.trim();
        if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
            return;
        }
        if upsert_bookmark_item(&self.data_dir, trimmed, &title, category, Vec::new()).is_ok() {
            self.reload_bookmarked_urls_cache();
            self.sidebar_bm_expanded.insert(category.trim().to_string());
            self.active_bookmarked = true;
            update_bookmark_star_with_style(
                &self.api,
                &self.chrome,
                &self.theme,
                &self.icon_pack,
                true,
            );
            self.refresh_autocomplete();
            self.sync_sidebar_bookmarks_tree_ui();
        }
    }

    fn is_bookmarked_cached(&self, url: &str) -> bool {
        let trimmed = url.trim();
        if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
            return false;
        }
        self.bookmarked_urls.contains(&trimmed.to_ascii_lowercase())
    }

    fn reload_bookmarked_urls_cache(&mut self) {
        self.bookmarked_urls = load_bookmarked_url_set(&self.data_dir);
    }

    fn prefetch_dns_host(&mut self, raw_host: &str) {
        if !self.gui || !self.hover_preconnect || self.web_context.is_null() {
            return;
        }
        let Some(prefetch_fn) = self.api.webkit_web_context_prefetch_dns else {
            return;
        };
        let host = raw_host.trim().to_ascii_lowercase();
        if !is_safe_preconnect_host(&host) {
            return;
        }
        if self.prefetched_dns_hosts.iter().any(|h| h == &host) {
            return;
        }
        let cur_host = self.active_site_host();
        if self.block_trackers {
            let probe_url = format!("https://{host}/");
            let engine = self.preconnect_adblock.get_or_insert_with(|| {
                AdblockEngine::from_ruleset(
                    &AdblockRuleSet::with_builtins(self.adblock_level),
                    &self.adblock_allowlist,
                )
            });
            if engine
                .check_network_request(&probe_url, &cur_host, "document")
                .is_blocked()
            {
                return;
            }
        }
        if self.prefetched_dns_hosts.len() >= ZBROWSER_HOVER_PRECONNECT_MAX_CACHE {
            self.prefetched_dns_hosts.remove(0);
        }
        self.prefetched_dns_hosts.push(host.clone());
        let c_host = WebKitApi::cstring(&host);
        unsafe { prefetch_fn(self.web_context, c_host.as_ptr()) };
    }

    fn prefetch_dns_for_url(&mut self, url: &str) {
        if let Some(host) = extract_url_host(url) {
            self.prefetch_dns_host(&host);
        }
    }

    fn schedule_sidebar_tabs_sync(&mut self) {
        if !self.gui || self.chrome.sidebar_tabs_box.is_null() {
            return;
        }
        if self.sidebar_sync_timer != 0 {
            return;
        }
        self.sidebar_sync_timer = unsafe {
            (self.api.g_timeout_add_full)(
                G_PRIORITY_DEFAULT,
                ZBROWSER_SIDEBAR_SYNC_DEBOUNCE_MS,
                on_sidebar_tabs_sync_timer,
                ptr::null_mut(),
                None,
            )
        };
    }

    fn cancel_sidebar_sync_timer(&mut self) {
        if self.sidebar_sync_timer != 0 {
            unsafe { (self.api.g_source_remove)(self.sidebar_sync_timer) };
            self.sidebar_sync_timer = 0;
        }
    }

    fn queue_history_visit(&mut self, url: String, title: String, referrer: Option<String>) {
        if self.pending_history_entries.len() >= 32 {
            self.pending_history_entries.remove(0);
        }
        self.pending_history_entries.push((url, title, referrer));
        if self.history_flush_timer != 0 {
            unsafe { (self.api.g_source_remove)(self.history_flush_timer) };
            self.history_flush_timer = 0;
        }
        self.history_flush_timer = unsafe {
            (self.api.g_timeout_add_full)(
                G_PRIORITY_DEFAULT,
                ZBROWSER_HISTORY_FLUSH_DEBOUNCE_MS,
                on_history_flush_timer,
                ptr::null_mut(),
                None,
            )
        };
    }

    fn flush_pending_history_sync(&mut self) {
        if !self.private_mode
            && let Some((dom, secs)) =
                self.active_tab_timer.checkpoint(zenko_browser_core::now_unix_secs())
        {
            let _ = zenko_browser_core::record_domain_time(
                &self.data_dir,
                &dom,
                secs,
                zenko_browser_core::now_unix_secs(),
            );
        }
        if self.history_flush_timer != 0 {
            unsafe { (self.api.g_source_remove)(self.history_flush_timer) };
            self.history_flush_timer = 0;
        }
        let batch = std::mem::take(&mut self.pending_history_entries);
        for (url, title, referrer) in batch {
            let _ = record_standalone_history_if_allowed(
                &self.data_dir,
                &url,
                &title,
                referrer.as_deref(),
                self.standalone,
                self.save_history,
                self.private_mode,
                false,
            );
        }
        if self.gui && !self.private_mode && self.restore_on_crash && self.session_checkpoint_dirty {
            self.save_session_urls();
            self.session_checkpoint_dirty = false;
        }
    }

    fn cancel_url_prefetch_timer(&mut self) {
        if self.url_prefetch_timer != 0 {
            unsafe { (self.api.g_source_remove)(self.url_prefetch_timer) };
            self.url_prefetch_timer = 0;
        }
    }

    fn ensure_nav_overlay_anim_running(&mut self) {
        if !self.gui || self.chrome.nav_overlay.is_null() {
            return;
        }
        unsafe {
            (self.api.gtk_widget_show)(self.chrome.nav_overlay);
            if let Some(qdraw) = self.api.gtk_widget_queue_draw {
                qdraw(self.chrome.nav_overlay);
            }
        }
        if self.nav_overlay_anim.timer_id == 0 {
            self.nav_overlay_anim.last_tick = Instant::now();
            self.nav_overlay_anim.timer_id = unsafe {
                (self.api.g_timeout_add_full)(
                    G_PRIORITY_DEFAULT,
                    ZBROWSER_ANIM_FRAME_MS,
                    on_nav_overlay_tick,
                    ptr::null_mut(),
                    None,
                )
            };
        }
    }

    fn start_nav_progress(&mut self, initial: f64) {
        if !self.gui {
            return;
        }
        self.nav_overlay_anim.start_loading(initial);
        self.ensure_nav_overlay_anim_running();
    }

    fn update_nav_progress(&mut self, progress: f64) {
        if !self.gui {
            return;
        }
        self.nav_overlay_anim.set_target_progress(progress);
        self.ensure_nav_overlay_anim_running();
    }

    fn finish_nav_progress(&mut self) {
        if !self.gui {
            return;
        }
        self.nav_overlay_anim.finish_loading();
        if self.nav_overlay_anim.is_active() {
            self.ensure_nav_overlay_anim_running();
        }
    }

    fn trigger_nav_veil(&mut self, start_alpha: f64, duration_ms: f64) {
        if !self.gui {
            return;
        }
        self.nav_overlay_anim.trigger_veil(start_alpha, duration_ms);
        self.ensure_nav_overlay_anim_running();
    }

    fn cancel_nav_overlay_anim(&mut self) {
        if self.nav_overlay_anim.timer_id != 0 {
            unsafe { (self.api.g_source_remove)(self.nav_overlay_anim.timer_id) };
            self.nav_overlay_anim.timer_id = 0;
        }
    }

    fn sync_sidebar_tabs_ui(&mut self) {
        if !self.gui || self.chrome.sidebar_tabs_box.is_null() {
            return;
        }
        let active_ws = self.workspaces.active_workspace_id.clone();
        let ws_pairs: Vec<(String, String)> = self
            .workspaces
            .workspaces
            .iter()
            .map(|w| (w.id.clone(), w.name.clone()))
            .collect();
        let has_ws_tabs = self.tabs.iter().any(|t| t.workspace_id == active_ws);
        let mut items: Vec<SidebarTabRenderItem> = Vec::with_capacity(self.tabs.len());
        let mut key = format!(
            "{}|{}|{}|{}|{}|",
            self.active_idx,
            self.icon_pack,
            self.shell_layout,
            active_ws,
            self.tabs_ui_cfg.pinned_columns,
        );
        for (idx, tab) in self.tabs.iter().enumerate() {
            if has_ws_tabs && tab.workspace_id != active_ws {
                continue;
            }
            let is_sleeping = tab.sleeping_url.is_some() || tab.view.is_null();
            let (url, title) = self.tab_effective_url_and_title(tab);
            let clean = make_clean_tab_title(&title, &url);
            let favicon_surface = match is_sleeping || tab.view.is_null() {
                true => ptr::null_mut(),
                false => self
                    .api
                    .webkit_web_view_get_favicon
                    .map(|f| unsafe { f(tab.view) })
                    .unwrap_or(ptr::null_mut()),
            };
            let is_playing_audio = match is_sleeping || tab.view.is_null() {
                true => false,
                false => self
                    .api
                    .webkit_web_view_is_playing_audio
                    .map(|f| unsafe { f(tab.view) != 0 })
                    .unwrap_or(false),
            };
            let is_pinned = self.workspaces.is_essential(&url);
            let is_bookmarked = self.bookmarked_urls.contains(&url);
            key.push_str(&tab.id);
            key.push(':');
            key.push_str(&clean);
            key.push(':');
            key.push_str(&tab.container_id);
            key.push(':');
            key.push_str(&(favicon_surface as usize).to_string());
            key.push(if is_sleeping { 'S' } else { 'A' });
            key.push(if tab.is_loading { 'L' } else { 'I' });
            key.push(if is_playing_audio { 'P' } else { 'Q' });
            key.push(if tab.muted { 'M' } else { 'U' });
            key.push(if is_pinned { 'E' } else { 'N' });
            key.push(if is_bookmarked { 'B' } else { 'O' });
            key.push(';');
            items.push(SidebarTabRenderItem {
                id: tab.id.clone(),
                title,
                url,
                favicon_surface,
                is_active: idx == self.active_idx,
                is_loading: tab.is_loading,
                is_sleeping,
                is_playing_audio,
                is_muted: tab.muted,
                is_pinned,
                is_bookmarked,
                container_id: tab.container_id.clone(),
                workspace_id: tab.workspace_id.clone(),
                workspaces: ws_pairs.clone(),
            });
        }
        if key == self.last_sidebar_key {
            return;
        }
        self.last_sidebar_key = key;
        self.sync_workspaces_and_essentials_ui();
        sync_sidebar_tabs(
            &self.api,
            &self.chrome,
            &items,
            &self.theme,
            &self.icon_pack,
            &self.tabs_ui_cfg,
            SidebarTabCallbacks {
                on_select_tab: on_sidebar_select_tab,
                on_close_tab: on_sidebar_close_tab,
                on_toggle_mute_tab: on_sidebar_toggle_mute_tab,
                on_context_action: on_sidebar_tab_context_action,
                on_move_tab_workspace: on_sidebar_move_tab_workspace,
            },
        );
    }

    fn navigation_privacy_options(&self) -> NavigationPrivacyOptions {
        NavigationPrivacyOptions {
            strip_tracking_params: self.strip_tracking_params,
            debounce_redirects: self.debounce_redirects,
            https_first: self.https_first,
            http_allowlist: self.https_http_allowlist.clone(),
        }
    }

    fn persist_privacy_flags(&self) {
        let cfg_path = StandaloneBrowserSettings::default_config_path();
        let mut loaded = StandaloneBrowserSettings::load_or_default(&cfg_path);
        loaded.browser.block_trackers = self.block_trackers;
        loaded.browser.adblock_level = self.adblock_level.as_str().to_string();
        loaded.browser.youtube_ad_shield = self.youtube_ad_shield;
        loaded.browser.adblock_allowlist = self.adblock_allowlist.clone();
        loaded.browser.cookie_banner_block = self.cookie_banner_block;
        loaded.browser.strip_tracking_params = self.strip_tracking_params;
        loaded.browser.debounce_redirects = self.debounce_redirects;
        loaded.browser.https_first = self.https_first;
        loaded.browser.fingerprint_farbling = self.fingerprint_farbling;
        loaded.browser.compact_mode = self.compact_mode;
        loaded.browser.forgetful_domains = self.forgetful_domains.clone();
        let _ = save_standalone_browser_settings(&cfg_path, &loaded.browser, &self.theme);
    }

    fn active_site_host(&self) -> String {
        self.active_view()
            .and_then(|v| extract_url_host(&self.tab_url_and_title(v).0))
            .unwrap_or_default()
    }

    fn sync_shield_badge_ui(&self) {
        if !self.gui {
            return;
        }
        let host = self.active_site_host();
        let site_paused = !host.is_empty() && is_domain_in_list(&host, &self.adblock_allowlist);
        let active = self.block_trackers && !site_paused;
        update_shield_badge(
            &self.api,
            &self.chrome,
            &self.theme,
            &self.icon_pack,
            active,
            self.shield_blocked_count,
            &host,
        );
    }

    fn open_shield_bar(&self) {
        if !self.gui {
            return;
        }
        let host = self.active_site_host();
        let site_paused = !host.is_empty() && is_domain_in_list(&host, &self.adblock_allowlist);
        show_shield_bar(
            &self.api,
            &self.chrome,
            &host,
            site_paused,
            self.block_trackers,
            self.adblock_level == AdblockLevel::Aggressive,
            self.cookie_banner_block,
            self.strip_tracking_params,
            self.shield_blocked_count,
        );
    }

    fn toggle_shield_active_site(&mut self) {
        let host = self.active_site_host();
        if host.is_empty() {
            self.block_trackers = !self.block_trackers;
        } else if let Some(pos) = self
            .adblock_allowlist
            .iter()
            .position(|d| d.eq_ignore_ascii_case(&host))
        {
            self.adblock_allowlist.remove(pos);
        } else {
            self.adblock_allowlist.push(host);
        }
        self.persist_privacy_flags();
        self.reload_shield_filters();
        self.open_shield_bar();
        if let Some(view) = self.active_view() {
            let (u, _) = self.tab_url_and_title(view);
            if u.starts_with("http://") || u.starts_with("https://") {
                unsafe { (self.api.webkit_web_view_reload)(view) };
            }
        }
    }

    fn apply_saved_zoom_for_view(&self, view: *mut c_void) {
        if !self.gui {
            return;
        }
        let Some(set_z) = self.api.webkit_web_view_set_zoom_level else {
            return;
        };
        let (url, _) = self.tab_url_and_title(view);
        let z = self.zoom_memory.get_for_url(&url);
        let cur = self
            .api
            .webkit_web_view_get_zoom_level
            .map(|f| unsafe { f(view) })
            .unwrap_or(1.0);
        if (cur - z).abs() > 0.001 {
            unsafe { set_z(view, z) };
        }
        if self.active_view() == Some(view) {
            update_zoom_pill(&self.api, &self.chrome, z);
        }
    }

    fn adjust_active_zoom(&mut self, delta: i8) {
        let (Some(view), Some(set_z)) =
            (self.active_view(), self.api.webkit_web_view_set_zoom_level)
        else {
            return;
        };
        let cur = self
            .api
            .webkit_web_view_get_zoom_level
            .map(|f| unsafe { f(view) })
            .unwrap_or(1.0);
        let next = step_zoom_level(cur, delta);
        unsafe { set_z(view, next) };
        update_zoom_pill(&self.api, &self.chrome, next);
        let (url, _) = self.tab_url_and_title(view);
        if self.zoom_memory.set_for_url(&url, next).is_some() {
            let _ = save_zoom_memory(&self.data_dir, &self.zoom_memory);
        }
    }

    fn cancel_palette_close_timer(&mut self) {
        if self.palette_close_fallback_timer != 0 {
            unsafe { (self.api.g_source_remove)(self.palette_close_fallback_timer) };
            self.palette_close_fallback_timer = 0;
        }
    }

    fn ensure_palette_view(&mut self) -> bool {
        if !self.palette_view.is_null() {
            return true;
        }
        if !self.gui || self.chrome.palette_bar.is_null() {
            return false;
        }
        unsafe {
            let p_ucm = (self.api.webkit_user_content_manager_new)();
            if p_ucm.is_null() {
                return false;
            }
            apply_scrollbar_user_stylesheet(&self.api, p_ucm, &self.theme);
            if let Some(reg_fn) = self.api.webkit_user_content_manager_register_script_message_handler
            {
                let int_name = WebKitApi::cstring(ZBROWSER_INTERNAL_MSG_HANDLER);
                if reg_fn(p_ucm, int_name.as_ptr()) != 0 {
                    let sig = WebKitApi::cstring(&format!(
                        "script-message-received::{ZBROWSER_INTERNAL_MSG_HANDLER}"
                    ));
                    (self.api.g_signal_connect_data)(
                        p_ucm,
                        sig.as_ptr(),
                        on_palette_script_message as *const c_void,
                        ptr::null_mut(),
                        ptr::null(),
                        0,
                    );
                }
            }
            let p_ctx = WebKitApi::cstring("web-context");
            let p_ucm_key = WebKitApi::cstring("user-content-manager");
            let p_set = WebKitApi::cstring("settings");
            let p_settings = create_internal_ui_webview_settings(
                &self.api,
                WEBKIT_HARDWARE_ACCELERATION_POLICY_NEVER,
            );
            let use_settings = match p_settings.is_null() {
                true => self.settings,
                false => p_settings,
            };
            let vtype = (self.api.webkit_web_view_get_type)();
            let p_view = (self.api.g_object_new)(
                vtype,
                p_ctx.as_ptr(),
                self.web_context,
                p_ucm_key.as_ptr(),
                p_ucm,
                p_set.as_ptr(),
                use_settings,
                ptr::null::<c_void>(),
            );
            if !p_settings.is_null() {
                (self.api.g_object_unref)(p_settings);
            }
            if p_view.is_null() {
                (self.api.g_object_unref)(p_ucm);
                return false;
            }
            set_widget_name(&self.api, p_view, "zenko-palette-view");
            apply_transparent_webview_background(&self.api, p_view);
            if let Some(set_req) = self.api.gtk_widget_set_size_request {
                set_req(p_view, ZBROWSER_PALETTE_FLOAT_WIDTH_PX, 72);
            }
            let sig_alloc = WebKitApi::cstring("size-allocate");
            (self.api.g_signal_connect_data)(
                p_view,
                sig_alloc.as_ptr(),
                on_palette_size_allocate as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            if let Some(pack) = self.api.gtk_box_pack_start {
                pack(self.chrome.palette_bar, p_view, 1, 1, 0);
            }
            (self.api.gtk_widget_show)(self.chrome.palette_bar);
            (self.api.gtk_widget_show)(p_view);
            if let Some(load_html) = self.api.webkit_web_view_load_html {
                let html = render_palette_page_html(&self.theme, &self.font_preset);
                let c_html = WebKitApi::cstring(&html);
                let c_base = WebKitApi::cstring(ZBROWSER_PALETTE_PAGE_URI);
                load_html(p_view, c_html.as_ptr(), c_base.as_ptr());
            }
            self.palette_ucm = p_ucm;
            self.palette_view = p_view;
            self.palette_ready = false;
            self.palette_closed_at = None;
            self.palette_last_height = 72;
            self.palette_last_shape = None;
        }
        true
    }

    fn apply_palette_window_shape(&mut self, spec: PaletteShapeSpec) {
        self.palette_last_shape = Some(spec);
        self.reapply_palette_shape();
    }

    /// On X11/XWayland, clips `palette_bar` and `palette_view`'s child `GdkWindow`s to exact
    /// rounded-rect silhouettes (standalone Bencho search pill + optional results card below) via
    /// `gdk_window_ensure_native` + `gdk_window_shape_combine_region` so surrounding pixels and
    /// the air gap stay 100% see-through & click-through over hardware-accelerated tabs.
    ///
    /// On Wayland, calling `gdk_window_ensure_native` on child widgets inside `GtkOverlay`
    /// detaches them into broken/invisible subsurfaces; instead Wayland relies on the window's
    /// 32-bit RGBA visual + `palette_view`'s Cairo `HARDWARE_ACCELERATION_POLICY_NEVER` surface.
    fn reapply_palette_shape(&self) {
        if !is_x11_gdk_backend() {
            return;
        }
        let Some(ref spec) = self.palette_last_shape else {
            return;
        };
        if !self.gui || self.palette_view.is_null() || spec.rects.is_empty() {
            return;
        }
        let (
            Some(get_win),
            Some(surf_create),
            Some(cairo_create),
            Some(new_sub_path),
            Some(arc),
            Some(close_path),
            Some(fill),
            Some(cairo_destroy),
            Some(region_from_surf),
            Some(region_destroy),
            Some(shape_combine),
        ) = (
            self.api.gtk_widget_get_window,
            self.api.cairo_image_surface_create,
            self.api.cairo_create,
            self.api.cairo_new_sub_path,
            self.api.cairo_arc,
            self.api.cairo_close_path,
            self.api.cairo_fill,
            self.api.cairo_destroy,
            self.api.gdk_cairo_region_create_from_surface,
            self.api.cairo_region_destroy,
            self.api.gdk_window_shape_combine_region,
        )
        else {
            return;
        };

        unsafe {
            let main_win = match self.window.is_null() {
                true => ptr::null_mut(),
                false => get_win(self.window),
            };
            let bar_win = match self.chrome.palette_bar.is_null() {
                true => ptr::null_mut(),
                false => get_win(self.chrome.palette_bar),
            };
            let view_win = get_win(self.palette_view);
            let can_shape_bar = !bar_win.is_null() && bar_win != main_win;
            let can_shape_view = !view_win.is_null() && view_win != main_win && view_win != bar_win;
            if !can_shape_bar && !can_shape_view {
                return;
            }

            let w = spec.width.clamp(64, 1024);
            let h = spec.height.clamp(48, 720);
            let surf = surf_create(CAIRO_FORMAT_A1, w, h);
            if surf.is_null() {
                return;
            }
            let cr = cairo_create(surf);
            if cr.is_null() {
                (self.api.cairo_surface_destroy)(surf);
                return;
            }
            let half_pi = std::f64::consts::FRAC_PI_2;
            let pi = std::f64::consts::PI;
            for rect in &spec.rects {
                let r = rect.r.max(0.0).min(rect.w * 0.5).min(rect.h * 0.5);
                let x0 = rect.x;
                let y0 = rect.y;
                let x1 = rect.x + rect.w;
                let y1 = rect.y + rect.h;
                new_sub_path(cr);
                arc(cr, x1 - r, y0 + r, r, -half_pi, 0.0);
                arc(cr, x1 - r, y1 - r, r, 0.0, half_pi);
                arc(cr, x0 + r, y1 - r, r, half_pi, pi);
                arc(cr, x0 + r, y0 + r, r, pi, 3.0 * half_pi);
                close_path(cr);
                fill(cr);
            }
            if let Some(flush) = self.api.cairo_surface_flush {
                flush(surf);
            }
            let region = region_from_surf(surf);
            if !region.is_null() {
                if let Some(ensure_native) = self.api.gdk_window_ensure_native {
                    if can_shape_bar {
                        let _ = ensure_native(bar_win);
                    }
                    if can_shape_view {
                        let _ = ensure_native(view_win);
                    }
                }
                if can_shape_bar {
                    shape_combine(bar_win, region, 0, 0);
                }
                if can_shape_view {
                    shape_combine(view_win, region, 0, 0);
                }
                region_destroy(region);
                if let Some(av) = self.active_view()
                    && let Some(queue_draw) = self.api.gtk_widget_queue_draw
                {
                    queue_draw(av);
                }
            }
            cairo_destroy(cr);
            (self.api.cairo_surface_destroy)(surf);
        }
    }

    fn destroy_palette_view(&mut self) {
        self.cancel_palette_close_timer();
        self.palette_ready = false;
        self.palette_pending_query = None;
        self.palette_opened_at = None;
        self.palette_closed_at = None;
        self.palette_last_height = 0;
        self.palette_last_shape = None;
        let p_view = self.palette_view;
        let p_ucm = self.palette_ucm;
        self.palette_view = ptr::null_mut();
        self.palette_ucm = ptr::null_mut();
        unsafe {
            if !p_view.is_null() {
                if let Some(term) = self.api.webkit_web_view_terminate_web_process {
                    term(p_view);
                }
                (self.api.gtk_widget_destroy)(p_view);
            }
            if !p_ucm.is_null() {
                (self.api.g_object_unref)(p_ucm);
            }
        }
    }

    fn push_palette_open_js(&self, initial_query: &str) {
        if self.palette_view.is_null() {
            return;
        }
        let q_json = safe_json_for_script(&Value::String(initial_query.to_string()));
        let items_json = safe_json_for_script(&serialize_palette_items(&self.palette_items));
        let js = format!(
            "window.__zenkoPaletteOpen && window.__zenkoPaletteOpen({q_json}, {items_json});"
        );
        push_js_to_devtools_view(self.api, self.palette_view, &js);
    }

    fn push_palette_results_js(&self) {
        if self.palette_view.is_null() {
            return;
        }
        let items_json = safe_json_for_script(&serialize_palette_items(&self.palette_items));
        let js = format!(
            "window.__zenkoPaletteResults && window.__zenkoPaletteResults({items_json});"
        );
        push_js_to_devtools_view(self.api, self.palette_view, &js);
    }

    fn open_palette(&mut self, initial_query: &str) {
        if !self.gui || self.chrome.palette_bar.is_null() {
            return;
        }
        self.cancel_palette_close_timer();
        if !self.ensure_palette_view() {
            return;
        }
        self.refresh_palette(initial_query);
        let initial_h = match self.palette_items.len().min(6) {
            0 => 72,
            n => (78 + (n as i32) * 36 + 14).min(352),
        };
        self.palette_opened_at = Some(Instant::now());
        self.palette_closed_at = None;
        self.palette_last_height = initial_h;
        if let Some(set_req) = self.api.gtk_widget_set_size_request {
            unsafe {
                set_req(self.palette_view, ZBROWSER_PALETTE_FLOAT_WIDTH_PX, initial_h);
                if !self.chrome.palette_bar.is_null() {
                    set_req(
                        self.chrome.palette_bar,
                        ZBROWSER_PALETTE_FLOAT_WIDTH_PX,
                        initial_h,
                    );
                }
            }
        }
        show_palette_bar(&self.api, &self.chrome);
        unsafe { (self.api.gtk_widget_show)(self.palette_view) };
        if let Some(qres) = self.api.gtk_widget_queue_resize {
            unsafe {
                qres(self.chrome.palette_bar);
                qres(self.palette_view);
            }
        }
        if let Some(qdraw) = self.api.gtk_widget_queue_draw {
            unsafe {
                qdraw(self.chrome.palette_bar);
                qdraw(self.palette_view);
            }
        }
        if !self.sidebar_pinned {
            self.set_sidebar_animated(false);
        }
        let initial_pill_x = f64::from(ZBROWSER_PALETTE_FLOAT_WIDTH_PX - 48) * 0.5;
        self.apply_palette_window_shape(PaletteShapeSpec {
            width: ZBROWSER_PALETTE_FLOAT_WIDTH_PX,
            height: initial_h,
            rects: vec![PaletteShapeRect {
                x: initial_pill_x,
                y: 10.0,
                w: 48.0,
                h: 48.0,
                r: 24.0,
            }],
        });
        if let Some(grab) = self.api.gtk_widget_grab_focus {
            unsafe { grab(self.palette_view) };
        }
        if self.palette_ready {
            self.palette_pending_query = None;
            self.push_palette_open_js(initial_query);
        } else {
            self.palette_pending_query = Some(initial_query.to_string());
        }
    }

    fn close_palette(&mut self, immediate: bool) {
        if !is_palette_bar_visible(&self.api, &self.chrome) {
            return;
        }
        self.cancel_palette_close_timer();
        if immediate || !self.palette_ready || self.palette_view.is_null() {
            self.finish_palette_close();
            return;
        }
        push_js_to_devtools_view(
            self.api,
            self.palette_view,
            "window.__zenkoPaletteClose && window.__zenkoPaletteClose();",
        );
        self.palette_close_fallback_timer = unsafe {
            (self.api.g_timeout_add_full)(
                G_PRIORITY_DEFAULT,
                320,
                on_palette_close_fallback_timeout,
                ptr::null_mut(),
                None,
            )
        };
    }

    fn finish_palette_close(&mut self) {
        self.cancel_palette_close_timer();
        self.palette_pending_query = None;
        self.palette_opened_at = None;
        self.palette_closed_at = (!self.palette_view.is_null()).then(Instant::now);
        hide_palette_bar(&self.api, &self.chrome);
        if let Some(view) = self.active_view()
            && let Some(grab) = self.api.gtk_widget_grab_focus
        {
            unsafe { grab(view) };
        }
    }

    fn refresh_palette(&mut self, query: &str) {
        let mut snaps: Vec<(String, String, String, String, bool)> =
            Vec::with_capacity(self.tabs.len());
        for (idx, tab) in self.tabs.iter().enumerate() {
            let (url, title) = self.tab_effective_url_and_title(tab);
            let container_label = find_container_preset(&tab.container_id).label.to_string();
            snaps.push((
                tab.id.clone(),
                title,
                url,
                container_label,
                idx == self.active_idx,
            ));
        }
        let borrowed: Vec<OpenTabSnapshot<'_>> = snaps
            .iter()
            .map(|(id, title, url, ws_name, active)| OpenTabSnapshot {
                id,
                title,
                url,
                workspace_name: ws_name,
                is_active: *active,
            })
            .collect();
        self.palette_items = rank_palette_items(query, &borrowed, &[], &self.data_dir, 8);
    }

    fn toggle_tab_mute(&mut self, tab_id: &str) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) else {
            return;
        };
        tab.muted = !tab.muted;
        let muted = tab.muted;
        let view = tab.view;
        if !view.is_null() {
            let expr = format!(
                "((zb) => zb && zb.setTabMuted && zb.setTabMuted({muted}))(window.__zbrowser || window.__zbrowser_core)"
            );
            fire_and_forget_js(self.api, view, &expr);
        }
        self.last_sidebar_key.clear();
        self.sync_sidebar_tabs_ui();
    }

    /// True widget-destroying tab hibernation (GNOME Web / Nyxt pattern): preserves
    /// `WebKitWebViewSessionState`, title, and URL, terminates the tab's WebProcess, and
    /// destroys the `WebKitWebView` widget itself (`tab.view = null`) while keeping its
    /// lightweight `slot_box` placeholder in `GtkNotebook`.
    fn sleep_tab_at_index(&mut self, idx: usize) -> bool {
        let Some(tab) = self.tabs.get(idx) else {
            return false;
        };
        if tab.sleeping_url.is_some() || tab.view.is_null() {
            return false;
        }
        let view = tab.view;
        let has_slot = !tab.slot_box.is_null();
        let (url, raw_title) = self.tab_url_and_title(view);
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return false;
        }
        let clean_title = make_clean_tab_title(&raw_title, &url);
        let new_ss = self
            .api
            .webkit_web_view_get_session_state
            .map(|f| unsafe { f(view) })
            .unwrap_or(ptr::null_mut());
        if let Some(tab_mut) = self.tabs.get_mut(idx) {
            if !tab_mut.saved_session_state.is_null()
                && let Some(unref_ss) = self.api.webkit_web_view_session_state_unref
            {
                unsafe { unref_ss(tab_mut.saved_session_state) };
            }
            tab_mut.saved_session_state = new_ss;
            tab_mut.saved_title = clean_title;
            tab_mut.sleeping_url = Some(url);
            tab_mut.last_origin.clear();
            if has_slot {
                tab_mut.view = ptr::null_mut();
            }
        }
        unsafe {
            if let Some(term) = self.api.webkit_web_view_terminate_web_process {
                term(view);
            }
            if has_slot {
                (self.api.gtk_widget_destroy)(view);
            } else {
                let blank = WebKitApi::cstring("about:blank");
                (self.api.webkit_web_view_load_uri)(view, blank.as_ptr());
            }
        }
        true
    }

    fn toggle_tab_sleep(&mut self, tab_id: &str) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        if self.tabs[idx].sleeping_url.is_some() || self.tabs[idx].view.is_null() {
            self.wake_tab_if_sleeping(idx);
            return;
        }
        if !self.sleep_tab_at_index(idx) {
            return;
        }
        self.clear_web_caches();
        self.last_sidebar_key.clear();
        self.sync_sidebar_tabs_ui();
        update_download_pill(&self.api, &self.chrome, Some("☾ Tab hibernated (RAM freed)"));
    }

    /// Re-instantiates a destroyed `WebKitWebView` inside the tab's `slot_box`, restores its
    /// saved `WebKitWebViewSessionState` (history + scroll position), and loads its URL.
    fn wake_tab_if_sleeping(&mut self, idx: usize) {
        let Some((needs_view, has_url, slot_box, ectx, eucm, container_id)) =
            self.tabs.get_mut(idx).map(|tab| {
                tab.last_active_at = Instant::now();
                (
                    tab.view.is_null(),
                    tab.sleeping_url.is_some(),
                    tab.slot_box,
                    tab.ephemeral_context,
                    tab.ephemeral_ucm,
                    tab.container_id.clone(),
                )
            })
        else {
            return;
        };
        if !needs_view && !has_url {
            return;
        }
        let (ctx_for_view, ucm_for_view) = if !ectx.is_null() && !eucm.is_null() {
            (ectx, eucm)
        } else if container_id != "default" {
            self.ensure_container_runtime(&container_id)
                .map(|(cctx, cucm, _)| (cctx, cucm))
                .unwrap_or((self.web_context, self.user_content))
        } else {
            (self.web_context, self.user_content)
        };
        let view = if needs_view {
            let new_view = self.create_and_wire_webview(ctx_for_view, ucm_for_view);
            unsafe {
                if !slot_box.is_null()
                    && let Some(bpack) = self.api.gtk_box_pack_start
                {
                    bpack(slot_box, new_view, 1, 1, 0);
                }
                (self.api.gtk_widget_show)(new_view);
            }
            if let Some(tab) = self.tabs.get_mut(idx) {
                tab.view = new_view;
            }
            new_view
        } else {
            self.tabs[idx].view
        };
        let (url, saved_ss) = {
            let tab = &mut self.tabs[idx];
            let u = tab.sleeping_url.take();
            let ss = tab.saved_session_state;
            tab.saved_session_state = ptr::null_mut();
            (u, ss)
        };
        unsafe {
            if !saved_ss.is_null() {
                if let Some(restore) = self.api.webkit_web_view_restore_session_state {
                    restore(view, saved_ss);
                }
                if let Some(unref_ss) = self.api.webkit_web_view_session_state_unref {
                    unref_ss(saved_ss);
                }
            }
            if let Some(ref target) = url {
                if let Some(orig) = extract_http_origin(target)
                    && let Some(tab) = self.tabs.get_mut(idx)
                {
                    tab.last_origin = orig;
                }
                let c = WebKitApi::cstring(target);
                (self.api.webkit_web_view_load_uri)(view, c.as_ptr());
            } else if needs_view {
                self.load_start_page_on_active();
            }
        }
        if idx == self.active_idx {
            apply_webkit_focus_state(&self.api, self.window, view, true);
        }
        self.last_sidebar_key.clear();
        self.sync_sidebar_tabs_ui();
    }

    /// Automatically hibernates idle background tabs according to the active `EffectiveMemoryBudget`
    /// (combining `MemorySaverPreset`, Linux kernel PSI + `MemAvailable`, and AC/battery state),
    /// evicting least-recently-used non-audio HTTP(S) tabs first while preserving session state.
    fn hibernate_idle_background_tabs_with_budget(
        &mut self,
        budget: &EffectiveMemoryBudget,
    ) -> usize {
        if budget.idle_hibernate_secs == 0
            || budget.max_sleep_per_tick == 0
            || self.tabs.len() <= budget.idle_min_tabs
        {
            return 0;
        }
        let mut candidates: Vec<(usize, u64)> = Vec::new();
        for (idx, tab) in self.tabs.iter().enumerate() {
            if idx == self.active_idx || tab.sleeping_url.is_some() || tab.view.is_null() {
                continue;
            }
            let idle_secs = tab.last_active_at.elapsed().as_secs();
            if idle_secs < budget.idle_hibernate_secs {
                continue;
            }
            let playing_audio = self
                .api
                .webkit_web_view_is_playing_audio
                .map(|f| unsafe { f(tab.view) != 0 })
                .unwrap_or(false);
            if playing_audio {
                continue;
            }
            let (url, _) = self.tab_url_and_title(tab.view);
            if url.starts_with("http://") || url.starts_with("https://") {
                candidates.push((idx, idle_secs));
            }
        }
        // Evict least-recently-used (longest idle) background tabs first.
        candidates.sort_by(|a, b| b.1.cmp(&a.1));
        let mut count = 0usize;
        for (idx, _) in candidates.into_iter().take(budget.max_sleep_per_tick) {
            if self.sleep_tab_at_index(idx) {
                count += 1;
            }
        }
        if count == 0 {
            return 0;
        }
        self.clear_web_caches();
        self.last_sidebar_key.clear();
        self.sync_sidebar_tabs_ui();
        count
    }

    /// Reclaims idle closed auxiliary UI WebViews (`devtools_view`, `palette_view`) and their
    /// dedicated `WebKitWebProcess` RAM (~45–70 MB PSS each) once their warm grace window has
    /// elapsed — or immediately when `force == true` (explicit `trim_memory`).
    fn reap_idle_aux_views(&mut self, force: bool) -> usize {
        let grace_secs = aux_view_reap_grace_secs(&self.memory_saver_mode);
        self.reap_idle_aux_views_with_grace(grace_secs, force)
    }

    fn reap_idle_aux_views_with_grace(&mut self, grace_secs: u64, force: bool) -> usize {
        let mut reaped = 0usize;

        let reap_devtools = should_reap_idle_aux_view(
            !self.devtools_view.is_null(),
            self.devtools_open,
            self.devtools_anim.is_some() || self.pending_devtools_close.is_some(),
            self.devtools_closed_at.map(|t| t.elapsed().as_secs()),
            grace_secs,
            force,
        );
        if reap_devtools {
            self.destroy_devtools_view();
            reaped += 1;
        }

        let reap_palette = should_reap_idle_aux_view(
            !self.palette_view.is_null(),
            is_palette_bar_visible(&self.api, &self.chrome),
            self.palette_close_fallback_timer != 0,
            self.palette_closed_at.map(|t| t.elapsed().as_secs()),
            grace_secs,
            force,
        );
        if reap_palette {
            self.destroy_palette_view();
            reaped += 1;
        }

        if reaped > 0
            && let Some(trim_fn) = self.api.malloc_trim
        {
            unsafe {
                let _ = trim_fn(0);
            }
        }
        reaped
    }

    fn build_security_status_json(&self) -> Value {
        let health_vault = self.vault.health_check();
        let meta_path = self.data_dir.join(ZBROWSER_SAVED_LOGINS_FILENAME);
        let metas: Vec<SavedLoginMeta> = std::fs::read_to_string(&meta_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let agent_allowed_count = metas
            .iter()
            .filter(|m| {
                load_vault_credential_policy(&self.vault, &m.id)
                    .map(|p| p.agent_autofill_allowed)
                    .unwrap_or(false)
            })
            .count();
        let hibernated_tabs = self
            .tabs
            .iter()
            .filter(|t| t.sleeping_url.is_some() || t.view.is_null())
            .count();
        let live_webviews_count = self.tabs.iter().filter(|t| !t.view.is_null()).count();
        let preset = find_memory_saver_preset(&self.memory_saver_mode);
        let health = sample_system_health();
        let hw_accel_policy = match (self.gui && !self.disable_gpu, self.webgl) {
            (true, _) => "always",
            (false, true) => "on_demand",
            (false, false) => "never",
        };
        let autoplay_policy = match self.gui {
            true => "allow_without_sound",
            false => "user_gesture",
        };
        json!({
            "sandbox_enabled": self.webkit_sandbox_active,
            "tls_strict": true,
            "third_party_cookies_blocked": true,
            "permission_gate": "deny_by_default",
            "permissions_blocked_count": self.permissions_blocked_count,
            "webrtc_blocked": true,
            "hyperlink_auditing_blocked": true,
            "popup_blocker": true,
            "gpc_enabled": self.fingerprint_farbling,
            "fingerprint_farbling": self.fingerprint_farbling,
            "https_first": self.https_first,
            "ipc_peercred_enforced": true,
            "prompt_injection_shield": true,
            "origin_bound_vault": true,
            "vault_health": health_vault,
            "saved_logins_count": metas.len(),
            "agent_allowed_logins_count": agent_allowed_count,
            "idle_hibernation_enabled": preset.idle_hibernate_secs > 0,
            "hibernated_tabs_count": hibernated_tabs,
            "live_webviews_count": live_webviews_count,
            "memory_saver_mode": preset.id,
            "memory_saver_kill_threshold": preset.kill_threshold,
            "web_process_memory_pressure": self.api.webkit_web_context_get_type.is_some(),
            "autoplay_policy": autoplay_policy,
            "canvas_2d_accel": (self.gui && !self.disable_gpu) || self.webgl,
            "proxy_configured": !self.proxy_url.is_empty(),
            "system_memory_pressure": health.pressure.as_str(),
            "mem_available_mb": health.mem.map(|m| m.available_mb()),
            "psi_some_avg10": health.psi.map(|p| (p.some_avg10 * 100.0).round() / 100.0),
            "power_source": health.power.as_str(),
            "lazy_session_restore": self.lazy_session_restore,
            "bfcache_enabled": self.gui && self.bfcache_enabled && preset.enable_bfcache,
            "hover_preconnect": self.hover_preconnect,
            "prefetched_dns_count": self.prefetched_dns_hosts.len(),
            "bridge_mode": self.bridge_mode.as_str(),
            "native_zenko_scheme": self.native_zenko_scheme,
            "hw_accel_policy": hw_accel_policy,
        })
    }

    fn duplicate_tab_by_id(&mut self, tab_id: &str) {
        let Some(tab) = self.tabs.iter().find(|t| t.id == tab_id) else {
            return;
        };
        let (url, _) = self.tab_effective_url_and_title(tab);
        let cid = tab.container_id.clone();
        if url.starts_with("http://") || url.starts_with("https://") {
            self.create_tab_in_container(Some(&url), &cid);
        } else {
            self.create_tab_in_container(None, &cid);
            if self.gui {
                self.load_start_page_on_active();
            }
        }
    }

    fn ensure_container_runtime(
        &mut self,
        container_id: &str,
    ) -> Option<(*mut c_void, *mut c_void, *mut c_void)> {
        let preset = find_container_preset(container_id);
        if preset.id == "default" || preset.ephemeral {
            return None;
        }
        if let Some(rt) = self.containers.get(preset.id) {
            return Some((rt.web_context, rt.ucm, rt.cookie_manager));
        }
        let base = self
            .profile_dir
            .join(ZBROWSER_CONTAINERS_DIR_NAME)
            .join(preset.id);
        let data_dir = base.join("webkit_data");
        let cache_dir = base.join("webkit_cache");
        let fav_dir = base.join("webkit_favicons");
        let _ = std::fs::create_dir_all(&data_dir);
        let _ = std::fs::create_dir_all(&cache_dir);
        let _ = std::fs::create_dir_all(&fav_dir);
        let cookies_path = data_dir.join("cookies.sqlite");
        let k_data = WebKitApi::cstring("base-data-directory");
        let k_cache = WebKitApi::cstring("base-cache-directory");
        let v_data = WebKitApi::cstring(&data_dir.to_string_lossy());
        let v_cache = WebKitApi::cstring(&cache_dir.to_string_lossy());
        let v_cookies = WebKitApi::cstring(&cookies_path.to_string_lossy());

        unsafe {
            let wdm = (self.api.webkit_website_data_manager_new)(
                k_data.as_ptr(),
                v_data.as_ptr(),
                k_cache.as_ptr(),
                v_cache.as_ptr(),
                ptr::null::<c_void>(),
            );
            if wdm.is_null() {
                return None;
            }
            apply_network_proxy_to_wdm(&self.api, wdm, &self.proxy_url);
            if self.remember_sessions
                && let Some(set_itp) = self.api.webkit_website_data_manager_set_itp_enabled
            {
                set_itp(wdm, 0);
            }
            let cm = (self.api.webkit_website_data_manager_get_cookie_manager)(wdm);
            if !cm.is_null() {
                (self.api.webkit_cookie_manager_set_persistent_storage)(
                    cm,
                    v_cookies.as_ptr(),
                    WEBKIT_COOKIE_PERSISTENT_STORAGE_SQLITE,
                );
                if self.remember_sessions
                    && let Some(set_pol) = self.api.webkit_cookie_manager_set_accept_policy
                {
                    set_pol(cm, WEBKIT_COOKIE_POLICY_ACCEPT_NO_THIRD_PARTY);
                }
                if let Some(g_ref) = self.api.g_object_ref {
                    let _ = g_ref(cm);
                }
            }
            let ctx = create_web_context_with_memory_diet(
                &self.api,
                wdm,
                self.gui,
                &self.memory_saver_mode,
            );
            if ctx.is_null() {
                if !cm.is_null() {
                    (self.api.g_object_unref)(cm);
                }
                (self.api.g_object_unref)(wdm);
                return None;
            }
            let _ = harden_webkit_context(&self.api, wdm, ctx, &self.downloads_dir);
            let _ = register_zenko_uri_scheme(&self.api, ctx);
            register_local_cdn_on_context(
                &self.api,
                ctx,
                &self.data_dir,
                self.local_cdn_enabled,
                self.local_cdn_strip_metadata,
                &self.google_fonts_mode,
            );
            (self.api.webkit_web_context_set_cache_model)(ctx, WEBKIT_CACHE_MODEL_WEB_BROWSER);
            if let Some(set_fav) = self.api.webkit_web_context_set_favicon_database_directory {
                let c_fav = WebKitApi::cstring(&fav_dir.to_string_lossy());
                set_fav(ctx, c_fav.as_ptr());
            }
            let sig_dl = WebKitApi::cstring("download-started");
            (self.api.g_signal_connect_data)(
                ctx,
                sig_dl.as_ptr(),
                on_download_started as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            let active_shield = match self.block_trackers || self.fingerprint_farbling {
                true => Some(self.shield_script_js.as_str()),
                false => None,
            };
            let ucm = create_bridge_ucm(
                &self.api,
                self.compiled_filter,
                ptr::null_mut(),
                self.bridge_mode,
                active_shield,
                &self.theme,
            );
            self.containers.insert(
                preset.id.to_string(),
                ContainerRuntime {
                    wdm,
                    web_context: ctx,
                    ucm,
                    cookie_manager: cm,
                },
            );
            Some((ctx, ucm, cm))
        }
    }

    fn clear_container_data(&mut self, container_id: &str) {
        let preset = find_container_preset(container_id);
        if preset.id == "default" || preset.ephemeral {
            return;
        }
        const ALL_MASK: u32 = (1 << 0) | (1 << 1) | (1 << 3) | (1 << 4) | (1 << 6) | (1 << 8);
        if let Some(rt) = self.containers.get(preset.id)
            && let Some(clear_wdm) = self.api.webkit_website_data_manager_clear
            && !rt.wdm.is_null()
        {
            unsafe {
                clear_wdm(rt.wdm, ALL_MASK, 0, ptr::null_mut(), ptr::null(), ptr::null_mut());
            }
        }
        let dir = self
            .profile_dir
            .join(ZBROWSER_CONTAINERS_DIR_NAME)
            .join(preset.id);
        let _ = std::fs::remove_file(dir.join("webkit_data").join("cookies.sqlite"));
    }

    fn open_glance_preview(&mut self, url: &str) {
        if !self.gui || self.chrome.glance_view_box.is_null() {
            return;
        }
        self.close_glance_preview();
        let Some(new_ephem) = self.api.webkit_website_data_manager_new_ephemeral else {
            return;
        };
        unsafe {
            let dm = new_ephem();
            if dm.is_null() {
                return;
            }
            if let Some(set_pol) = self.api.webkit_cookie_manager_set_accept_policy {
                let cm = (self.api.webkit_website_data_manager_get_cookie_manager)(dm);
                if !cm.is_null() {
                    set_pol(cm, WEBKIT_COOKIE_POLICY_ACCEPT_NO_THIRD_PARTY);
                }
            }
            let ectx = create_web_context_with_memory_diet(
                &self.api,
                dm,
                self.gui,
                &self.memory_saver_mode,
            );
            if !ectx.is_null() {
                let _ = harden_webkit_context(&self.api, dm, ectx, &self.downloads_dir);
            }
            (self.api.g_object_unref)(dm);
            if ectx.is_null() {
                return;
            }
            let active_shield = match self.block_trackers || self.fingerprint_farbling {
                true => Some(self.shield_script_js.as_str()),
                false => None,
            };
            let ucm = create_bridge_ucm(
                &self.api,
                self.compiled_filter,
                ptr::null_mut(),
                self.bridge_mode,
                active_shield,
                &self.theme,
            );
            let p_ctx = WebKitApi::cstring("web-context");
            let p_ucm = WebKitApi::cstring("user-content-manager");
            let p_set = WebKitApi::cstring("settings");
            let vtype = (self.api.webkit_web_view_get_type)();
            let view = (self.api.g_object_new)(
                vtype,
                p_ctx.as_ptr(),
                ectx,
                p_ucm.as_ptr(),
                ucm,
                p_set.as_ptr(),
                self.settings,
                ptr::null::<c_void>(),
            );
            if view.is_null() {
                (self.api.g_object_unref)(ucm);
                (self.api.g_object_unref)(ectx);
                return;
            }
            let sig_perm = WebKitApi::cstring("permission-request");
            (self.api.g_signal_connect_data)(
                view,
                sig_perm.as_ptr(),
                on_view_permission_request as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            apply_webview_background(&self.api, view, &self.theme);
            if let Some(pack) = self.api.gtk_box_pack_start {
                pack(self.chrome.glance_view_box, view, 1, 1, 0);
            }
            (self.api.gtk_widget_show)(view);
            let c_url = WebKitApi::cstring(url);
            (self.api.webkit_web_view_load_uri)(view, c_url.as_ptr());

            self.glance_view = view;
            self.glance_ephemeral_ctx = ectx;
            self.glance_ephemeral_ucm = ucm;
            self.glance_url = url.to_string();
        }
        let host = extract_url_host(url).unwrap_or_else(|| url.to_string());
        show_glance_bar(&self.api, &self.chrome, &format!("Glance · {host}"));
    }

    fn close_glance_preview(&mut self) {
        hide_glance_bar(&self.api, &self.chrome);
        unsafe {
            if !self.glance_view.is_null() {
                (self.api.gtk_widget_destroy)(self.glance_view);
                self.glance_view = ptr::null_mut();
            }
            if !self.glance_ephemeral_ucm.is_null() {
                (self.api.g_object_unref)(self.glance_ephemeral_ucm);
                self.glance_ephemeral_ucm = ptr::null_mut();
            }
            if !self.glance_ephemeral_ctx.is_null() {
                (self.api.g_object_unref)(self.glance_ephemeral_ctx);
                self.glance_ephemeral_ctx = ptr::null_mut();
            }
        }
        self.glance_url.clear();
    }

    fn set_compact_mode(&mut self, enabled: bool, persist: bool) {
        self.compact_mode = enabled;
        if self.gui {
            if self.shell_layout == "top_bar" {
                apply_shell_layout_chrome(&self.api, &self.chrome, !enabled);
                if enabled && !self.chrome.sidebar_hotedge.is_null()
                    && let Some(hide_fn) = self.api.gtk_widget_hide
                {
                    unsafe { hide_fn(self.chrome.sidebar_hotedge) };
                }
            } else {
                self.set_sidebar_animated(!enabled);
            }
            if enabled {
                update_download_pill(
                    &self.api,
                    &self.chrome,
                    Some("Compact mode on (Ctrl+Alt+C to exit)"),
                );
            }
        }
        if persist {
            self.persist_privacy_flags();
        }
    }

    fn copy_active_clean_link(&self) {
        let Some(view) = self.active_view() else {
            return;
        };
        let (url, _) = self.tab_url_and_title(view);
        let clean = strip_tracking_params(&url);
        if !clean.is_empty() && copy_text_to_clipboard(&self.api, &clean) {
            update_download_pill(&self.api, &self.chrome, Some("✓ Clean link copied"));
        }
    }

    fn toggle_reader_mode_active(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.active_idx) else {
            return;
        };
        if tab.view.is_null() {
            return;
        }
        if let Some(origin_url) = tab.reader_origin_url.take() {
            let c = WebKitApi::cstring(&origin_url);
            unsafe { (self.api.webkit_web_view_load_uri)(tab.view, c.as_ptr()) };
            return;
        }
        let view = tab.view;
        let (url, _) = self.tab_url_and_title(view);
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return;
        }
        let body = format!("return ({ZENKO_READER_EXTRACT_JS});");
        let c_body = WebKitApi::cstring(&body);
        let ctx = Box::new(ReaderExtractCtx {
            api: self.api,
            view,
            origin_url: url,
        });
        unsafe {
            (self.api.webkit_web_view_call_async_javascript_function)(
                view,
                c_body.as_ptr(),
                -1,
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                on_reader_extract_done,
                Box::into_raw(ctx) as *mut c_void,
            );
        }
    }

    fn capture_desktop_screenshot(&self, full_page: bool, auto_scroll: bool) {
        let Some(view) = self.active_view() else {
            return;
        };
        if full_page && auto_scroll {
            update_download_pill(
                &self.api,
                &self.chrome,
                Some("↓ Scrolling page to reveal animations..."),
            );
            let body = format!(
                "return await {};",
                build_fullpage_autoscroll_prep_js(0, 0, 0)
            );
            run_devtools_probe_async(
                self.api,
                view,
                &body,
                DevToolsProbeKind::FullPageScrollPrep {
                    req_id: None,
                    downloads_dir: Some(self.downloads_dir.clone()),
                },
            );
            return;
        }
        let region = match full_page {
            true => WEBKIT_SNAPSHOT_REGION_FULL_DOCUMENT,
            false => WEBKIT_SNAPSHOT_REGION_VISIBLE,
        };
        let ctx = Box::new(DesktopScreenshotCtx {
            api: self.api,
            downloads_dir: self.downloads_dir.clone(),
            full_page,
            restore_autoscroll: false,
        });
        unsafe {
            (self.api.webkit_web_view_get_snapshot)(
                view,
                region,
                WEBKIT_SNAPSHOT_OPTIONS_NONE,
                ptr::null_mut(),
                on_desktop_screenshot_done,
                Box::into_raw(ctx) as *mut c_void,
            );
        }
    }

    fn sync_sidebar_bookmarks_tree_ui(&self) {
        if !self.gui || self.chrome.sidebar_bm_tree_box.is_null() {
            return;
        }
        let categories = load_bookmark_categories(&self.data_dir);
        let bookmarks = load_bookmarks_store(&self.data_dir);
        sync_sidebar_bookmarks_tree(
            &self.api,
            &self.chrome,
            &categories,
            &bookmarks,
            &self.sidebar_bm_expanded,
            &self.sidebar_bm_query,
            self.sidebar_bm_sort,
            self.sidebar_bm_show_hidden,
            &self.theme,
            &self.icon_pack,
            SidebarBookmarksCallbacks {
                on_toggle_folder: on_sidebar_bm_toggle_folder,
                on_add_to_folder: on_sidebar_bm_add_to_folder,
                on_rename_folder: on_sidebar_bm_rename_folder,
                on_delete_folder: on_sidebar_bm_delete_folder,
                on_open_url: on_sidebar_bm_open_url,
                on_cycle_category: on_sidebar_bm_cycle_category,
                on_delete_bookmark: on_sidebar_bm_delete_item,
                on_toggle_pin: on_sidebar_bm_toggle_pin,
                on_toggle_hidden: on_sidebar_bm_toggle_hidden,
                on_move_up: on_sidebar_bm_move_up,
                on_move_down: on_sidebar_bm_move_down,
            },
        );
    }

    fn sync_active_header(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active_idx) {
            tab.last_active_at = Instant::now();
        }
        if let Some(view) = self.active_view() {
            let (url, title) = self.tab_url_and_title(view);
            let is_isolated_tab = self
                .tabs
                .get(self.active_idx)
                .is_some_and(|t| t.isolated);
            let now_u = zenko_browser_core::now_unix_secs();
            let track_dom = match !self.private_mode && !is_isolated_tab {
                true => Some(url.clone()),
                false => None,
            };
            if let Some((prev_dom, secs)) = self.active_tab_timer.switch_domain(track_dom, now_u) {
                let _ = zenko_browser_core::record_domain_time(&self.data_dir, &prev_dom, secs, now_u);
            }
            self.expire_stale_vault_prompt(&url);
            let display_title = match extract_url_host(&url)
                .map(|h| detect_idn_spoof(&h).suspicious)
                .unwrap_or(false)
            {
                true => format!("⚠ IDN · {title}"),
                false => title,
            };
            update_header_title(&self.api, &self.chrome, &display_title, &url);
            let bm = self.is_bookmarked_cached(&url);
            self.active_bookmarked = bm;
            update_bookmark_star_with_style(
                &self.api,
                &self.chrome,
                &self.theme,
                &self.icon_pack,
                bm,
            );
            let z = self
                .api
                .webkit_web_view_get_zoom_level
                .map(|f| unsafe { f(view) })
                .unwrap_or(1.0);
            update_zoom_pill(&self.api, &self.chrome, z);
            self.sync_shield_badge_ui();
        }
        self.sync_sidebar_tabs_ui();
    }

    /// Attaches the native C++ headless font/media asset blocker when in headless mode (unless
    /// `full_render_override` is active) and removes it cleanly on `Headless -> GUI` or `full_render`.
    fn sync_headless_asset_filter(&self) {
        let allow_full_assets = self.gui || self.full_render_override;
        unsafe {
            match allow_full_assets {
                true => {
                    if let Some(rem) = self.api.webkit_user_content_manager_remove_filter_by_id
                        && !self.headless_asset_filter_id.is_empty()
                    {
                        let cid = WebKitApi::cstring(&self.headless_asset_filter_id);
                        rem(self.user_content, cid.as_ptr());
                        for tab in &self.tabs {
                            if !tab.ephemeral_ucm.is_null() {
                                rem(tab.ephemeral_ucm, cid.as_ptr());
                            }
                        }
                    }
                }
                false => {
                    if !self.headless_asset_filter.is_null()
                        && let Some(add_filter) = self.api.webkit_user_content_manager_add_filter
                    {
                        add_filter(self.user_content, self.headless_asset_filter);
                        for tab in &self.tabs {
                            if !tab.ephemeral_ucm.is_null() {
                                add_filter(tab.ephemeral_ucm, self.headless_asset_filter);
                            }
                        }
                    }
                }
            }
        }
    }

    fn clear_web_caches(&self) {
        unsafe {
            if let Some(clear_fn) = self.api.webkit_web_context_clear_cache {
                if !self.web_context.is_null() {
                    clear_fn(self.web_context);
                }
                for tab in &self.tabs {
                    if !tab.ephemeral_context.is_null() {
                        clear_fn(tab.ephemeral_context);
                    }
                }
            }
            if let Some(clear_wdm) = self.api.webkit_website_data_manager_clear
                && !self.website_data_manager.is_null()
            {
                clear_wdm(
                    self.website_data_manager,
                    WEBKIT_WEBSITE_DATA_MEMORY_CACHE,
                    0,
                    ptr::null_mut(),
                    ptr::null(),
                    ptr::null_mut(),
                );
            }
            if let Some(trim_fn) = self.api.malloc_trim {
                let _ = trim_fn(0);
            }
        }
    }

    fn ensure_devtools_view(&mut self) -> bool {
        if !self.devtools_view.is_null() {
            return true;
        }
        if !self.gui || self.chrome.devtools_pane_box.is_null() {
            return false;
        }
        unsafe {
            let dt_ucm = (self.api.webkit_user_content_manager_new)();
            if dt_ucm.is_null() {
                return false;
            }
            apply_scrollbar_user_stylesheet(&self.api, dt_ucm, &self.theme);
            if let Some(reg_fn) = self.api.webkit_user_content_manager_register_script_message_handler
            {
                let int_name = WebKitApi::cstring(ZBROWSER_INTERNAL_MSG_HANDLER);
                if reg_fn(dt_ucm, int_name.as_ptr()) != 0 {
                    let sig = WebKitApi::cstring(&format!(
                        "script-message-received::{ZBROWSER_INTERNAL_MSG_HANDLER}"
                    ));
                    (self.api.g_signal_connect_data)(
                        dt_ucm,
                        sig.as_ptr(),
                        on_devtools_script_message as *const c_void,
                        ptr::null_mut(),
                        ptr::null(),
                        0,
                    );
                }
            }
            let p_ctx = WebKitApi::cstring("web-context");
            let p_ucm = WebKitApi::cstring("user-content-manager");
            let p_set = WebKitApi::cstring("settings");
            let dt_hw = match self.gui && !self.disable_gpu {
                true => WEBKIT_HARDWARE_ACCELERATION_POLICY_ALWAYS,
                false => WEBKIT_HARDWARE_ACCELERATION_POLICY_NEVER,
            };
            let dt_settings = create_internal_ui_webview_settings(&self.api, dt_hw);
            let use_settings = match dt_settings.is_null() {
                true => self.settings,
                false => dt_settings,
            };
            let vtype = (self.api.webkit_web_view_get_type)();
            let dt_view = (self.api.g_object_new)(
                vtype,
                p_ctx.as_ptr(),
                self.web_context,
                p_ucm.as_ptr(),
                dt_ucm,
                p_set.as_ptr(),
                use_settings,
                ptr::null::<c_void>(),
            );
            if !dt_settings.is_null() {
                (self.api.g_object_unref)(dt_settings);
            }
            if dt_view.is_null() {
                (self.api.g_object_unref)(dt_ucm);
                return false;
            }
            apply_webview_background(&self.api, dt_view, &self.theme);
            if !self.chrome.devtools_anim_stage.is_null()
                && let Some(layout_put) = self.api.gtk_layout_put
            {
                layout_put(self.chrome.devtools_anim_stage, dt_view, 0, 0);
            } else {
                if let Some(set_req) = self.api.gtk_widget_set_size_request {
                    set_req(dt_view, 140, 110);
                }
                if let Some(pack) = self.api.gtk_box_pack_start {
                    pack(self.chrome.devtools_pane_box, dt_view, 1, 1, 0);
                }
            }
            (self.api.gtk_widget_show)(dt_view);
            self.devtools_ucm = dt_ucm;
            self.devtools_view = dt_view;
            self.devtools_closed_at = None;
        }
        true
    }

    fn cancel_devtools_spacer_sync(&mut self) {
        if self.devtools_sync_idle != 0 {
            unsafe { (self.api.g_source_remove)(self.devtools_sync_idle) };
            self.devtools_sync_idle = 0;
        }
    }

    fn schedule_devtools_spacer_sync(&mut self) {
        if !self.gui || self.devtools_sync_idle != 0 {
            return;
        }
        self.devtools_sync_idle =
            unsafe { (self.api.g_idle_add)(on_devtools_spacer_sync_idle, ptr::null_mut()) };
    }

    /// Keeps `devtools_anim_stage` (hosting the never-reparented `devtools_view`) aligned
    /// pixel-for-pixel with `devtools_pane_box` inside native `GtkPaned` so the 6 px Wayland
    /// drag handle remains uncovered and live drag-resizing updates smoothly at 60 FPS.
    fn sync_devtools_to_spacer(&mut self) {
        if !self.gui
            || !self.devtools_open
            || self.devtools_anim.is_some()
            || self.pending_devtools_close.is_some()
            || self.devtools_view.is_null()
            || self.chrome.devtools_anim_stage.is_null()
            || self.chrome.devtools_pane_box.is_null()
        {
            return;
        }
        let Some(get_alloc) = self.api.gtk_widget_get_allocation else {
            return;
        };
        let mut alloc = GtkAllocation {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
        unsafe { get_alloc(self.chrome.devtools_pane_box, &mut alloc) };
        if alloc.width <= 1 || alloc.height <= 1 {
            return;
        }
        let pane_sz = match self.devtools_dock_bottom {
            true => alloc.height,
            false => alloc.width,
        };
        self.devtools_opacity = 1.0;
        apply_devtools_stage_frame(
            &self.api,
            &self.chrome,
            self.devtools_view,
            self.devtools_dock_bottom,
            1.0,
            pane_sz,
            alloc.width,
            alloc.height,
            1.0,
        );
    }

    fn cancel_devtools_anim(&mut self) {
        if let Some(anim) = self.devtools_anim.take() {
            if anim.tick_id != 0
                && !self.window.is_null()
                && let Some(rm_tick) = self.api.gtk_widget_remove_tick_callback
            {
                unsafe { rm_tick(self.window, anim.tick_id) };
            }
            if anim.timeout_id != 0 {
                unsafe { (self.api.g_source_remove)(anim.timeout_id) };
            }
        }
    }

    fn cancel_pending_devtools_close(&mut self) {
        if let Some(pending) = self.pending_devtools_close.take()
            && pending.timeout_id != 0
        {
            unsafe { (self.api.g_source_remove)(pending.timeout_id) };
        }
    }

    fn devtools_viewport_dims(&self) -> (c_int, c_int) {
        let mut alloc = GtkAllocation {
            x: 0,
            y: 0,
            width: self.viewport_width,
            height: self.viewport_height,
        };
        if !self.chrome.viewport_paned.is_null()
            && let Some(get_alloc) = self.api.gtk_widget_get_allocation
        {
            unsafe { get_alloc(self.chrome.viewport_paned, &mut alloc) };
        }
        let w = match alloc.width > 160 {
            true => alloc.width,
            false => self.viewport_width.max(320),
        };
        let h = match alloc.height > 160 {
            true => alloc.height,
            false => self.viewport_height.max(320),
        };
        (w, h)
    }

    fn start_devtools_slide_anim(&mut self, opening: bool, pane_size: c_int, vp_w: c_int, vp_h: c_int) {
        self.cancel_devtools_anim();
        if self.devtools_view.is_null() || self.chrome.devtools_anim_stage.is_null() {
            return;
        }
        let target_progress = match opening {
            true => 1.0,
            false => 0.0,
        };
        let start_progress = match opening {
            true => self.devtools_progress.clamp(0.0, 0.99),
            false => self.devtools_progress.clamp(0.01, 1.0),
        };
        let base_ms = match opening {
            true => ZBROWSER_DEVTOOLS_ANIM_OPEN_MS as f64,
            false => ZBROWSER_DEVTOOLS_ANIM_CLOSE_MS as f64,
        };
        let frac = (target_progress - start_progress).abs().clamp(0.18, 1.0);
        let duration_ms = (base_ms * frac).round().max(48.0) as u64;
        let init_opacity = match opening {
            true => (0.25 + 0.75 * start_progress).clamp(0.25, 1.0),
            false => start_progress.clamp(0.0, 1.0),
        };
        self.devtools_opacity = init_opacity;
        apply_devtools_stage_frame(
            &self.api,
            &self.chrome,
            self.devtools_view,
            self.devtools_dock_bottom,
            start_progress.max(0.04),
            pane_size,
            vp_w,
            vp_h,
            init_opacity,
        );
        unsafe {
            (self.api.gtk_widget_show)(self.devtools_view);
            (self.api.gtk_widget_show)(self.chrome.devtools_anim_stage);
        }

        let mut tick_id: c_uint = 0;
        let mut timeout_id: c_uint = 0;
        if !self.window.is_null()
            && let Some(add_tick) = self.api.gtk_widget_add_tick_callback
        {
            tick_id = unsafe {
                add_tick(
                    self.window,
                    on_devtools_anim_tick,
                    ptr::null_mut(),
                    None,
                )
            };
        }
        if tick_id == 0 {
            timeout_id = unsafe {
                (self.api.g_timeout_add_full)(
                    G_PRIORITY_DEFAULT,
                    ZBROWSER_ANIM_FRAME_MS,
                    on_devtools_anim_timeout,
                    ptr::null_mut(),
                    None,
                )
            };
        }
        self.devtools_anim = Some(DevToolsSlideAnim {
            tick_id,
            timeout_id,
            start_progress,
            target_progress,
            opening,
            pane_size,
            vp_w,
            vp_h,
            start_instant: Instant::now(),
            duration_ms,
        });
    }

    fn finish_pending_devtools_close(&mut self) {
        let Some(pending) = self.pending_devtools_close.take() else {
            return;
        };
        if pending.timeout_id != 0 {
            unsafe { (self.api.g_source_remove)(pending.timeout_id) };
        }
        if !self.gui || self.devtools_open {
            return;
        }
        self.devtools_progress = 1.0;
        self.start_devtools_slide_anim(false, pending.pane_size, pending.vp_w, pending.vp_h);
    }

    fn step_devtools_anim(&mut self) -> GBoolean {
        let Some(anim) = self.devtools_anim.as_ref() else {
            return G_SOURCE_REMOVE;
        };
        let elapsed_ms = anim.start_instant.elapsed().as_secs_f64() * 1000.0;
        let raw_t = (elapsed_ms / (anim.duration_ms.max(1) as f64)).clamp(0.0, 1.0);
        let opening = anim.opening;
        let eased = match opening {
            true => ease_out_cubic(raw_t),
            false => ease_in_out_cubic(raw_t),
        };
        let p = (anim.start_progress + (anim.target_progress - anim.start_progress) * eased)
            .clamp(0.0, 1.0);
        let pane_size = anim.pane_size;
        let vp_w = anim.vp_w;
        let vp_h = anim.vp_h;
        self.devtools_progress = p;
        let opacity = match opening {
            true => (0.20 + 0.80 * p).clamp(0.20, 1.0),
            false => (0.15 + 0.85 * p).clamp(0.0, 1.0),
        };
        self.devtools_opacity = opacity;
        apply_devtools_stage_frame(
            &self.api,
            &self.chrome,
            self.devtools_view,
            self.devtools_dock_bottom,
            p,
            pane_size,
            vp_w,
            vp_h,
            opacity,
        );

        if raw_t >= 1.0 {
            self.devtools_anim = None;
            if opening {
                self.devtools_progress = 1.0;
                self.devtools_opacity = 1.0;
                self.devtools_closed_at = None;
                self.last_dt_spacer_geom = (0, 0);
                self.apply_devtools_paned_layout();
                unsafe {
                    (self.api.gtk_widget_show)(self.chrome.devtools_pane_box);
                }
                self.schedule_devtools_spacer_sync();
                self.queue_viewport_redraw();
            } else {
                self.devtools_progress = 0.0;
                self.devtools_opacity = 0.0;
                self.devtools_closed_at = (!self.devtools_view.is_null()).then(Instant::now);
                if !self.chrome.devtools_anim_stage.is_null()
                    && let Some(hide_fn) = self.api.gtk_widget_hide
                {
                    unsafe { hide_fn(self.chrome.devtools_anim_stage) };
                }
                self.queue_viewport_redraw();
            }
            return G_SOURCE_REMOVE;
        }
        G_SOURCE_CONTINUE
    }

    fn destroy_devtools_view(&mut self) {
        self.cancel_devtools_anim();
        self.cancel_pending_devtools_close();
        self.cancel_devtools_spacer_sync();
        self.devtools_open = false;
        self.devtools_progress = 0.0;
        self.devtools_opacity = 0.0;
        self.devtools_closed_at = None;
        self.last_dt_spacer_geom = (0, 0);
        self.devtools_html_key.clear();
        if let Some(hide_fn) = self.api.gtk_widget_hide {
            if !self.chrome.devtools_pane_box.is_null() {
                unsafe { hide_fn(self.chrome.devtools_pane_box) };
            }
            if !self.chrome.devtools_anim_stage.is_null() {
                unsafe { hide_fn(self.chrome.devtools_anim_stage) };
            }
        }
        let dt_view = self.devtools_view;
        let dt_ucm = self.devtools_ucm;
        self.devtools_view = ptr::null_mut();
        self.devtools_ucm = ptr::null_mut();
        unsafe {
            if !dt_view.is_null() {
                if let Some(term) = self.api.webkit_web_view_terminate_web_process {
                    term(dt_view);
                }
                (self.api.gtk_widget_destroy)(dt_view);
            }
            if !dt_ucm.is_null() {
                (self.api.g_object_unref)(dt_ucm);
            }
        }
    }

    fn devtools_paned_span(&self) -> f64 {
        let mut alloc = GtkAllocation {
            x: 0,
            y: 0,
            width: self.viewport_width,
            height: self.viewport_height,
        };
        if !self.chrome.viewport_paned.is_null()
            && let Some(get_alloc) = self.api.gtk_widget_get_allocation
        {
            unsafe { get_alloc(self.chrome.viewport_paned, &mut alloc) };
        }
        match self.devtools_dock_bottom {
            true => match alloc.height > ZBROWSER_DEVTOOLS_MIN_VIEWPORT_PX {
                true => f64::from(alloc.height),
                false => f64::from(self.viewport_height.max(420)),
            },
            false => match alloc.width > ZBROWSER_DEVTOOLS_MIN_VIEWPORT_PX + 80 {
                true => f64::from(alloc.width),
                false => f64::from(self.viewport_width.max(600)),
            },
        }
    }

    fn apply_devtools_paned_layout(&self) {
        if self.chrome.viewport_paned.is_null() {
            return;
        }
        if let Some(set_ori) = self.api.gtk_orientable_set_orientation {
            let ori = match self.devtools_dock_bottom {
                true => GTK_ORIENTATION_VERTICAL,
                false => GTK_ORIENTATION_HORIZONTAL,
            };
            unsafe { set_ori(self.chrome.viewport_paned, ori) };
        }
        if let Some(set_pos) = self.api.gtk_paned_set_position {
            let span = self.devtools_paned_span();
            let pane_sz = compute_devtools_pane_size(span, self.devtools_split_ratio);
            let pos = (span.round() as c_int - pane_sz).max(ZBROWSER_DEVTOOLS_MIN_VIEWPORT_PX);
            unsafe { set_pos(self.chrome.viewport_paned, pos) };
        }
    }

    fn devtools_render_key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.theme.bg,
            self.theme.surface,
            self.theme.border,
            self.theme.text,
            self.theme.muted,
            self.theme.accent,
            self.font_preset,
            self.icon_pack,
            self.devtools_dock_bottom
        )
    }

    fn refresh_devtools_snapshot(&self) {
        if !self.devtools_open || self.devtools_view.is_null() {
            return;
        }
        let Some(av) = self.active_view() else {
            return;
        };
        let body = format!("return ({ZENKO_DEVTOOLS_SNAPSHOT_JS});");
        run_devtools_probe_async(self.api, av, &body, DevToolsProbeKind::Snapshot);
    }

    fn open_devtools_on_tab(&mut self, tab: &str) {
        if !self.gui {
            return;
        }
        if !self.devtools_open {
            self.pending_devtools_tab = Some(tab.to_string());
            self.toggle_devtools(Some(true));
        } else if !self.devtools_view.is_null() {
            let t_js = safe_json_for_script(&json!(tab));
            let js = format!(
                "window.__zenkoDevtoolsSelectTab && window.__zenkoDevtoolsSelectTab({t_js});"
            );
            push_js_to_devtools_view(self.api, self.devtools_view, &js);
        }
    }

    fn run_devtools_studio_scan(&self, kind: &str) {
        let Some(av) = self.active_view() else {
            return;
        };
        let body = match kind {
            "tech" => format!(
                "return ({{ dom: ({WEB_STUDIO_TECH_PROBE_JS}), cookies: (document.cookie||'').split(';').map(function(s){{return s.split('=')[0].trim();}}).filter(Boolean) }});"
            ),
            "seo" => format!(
                "return ({{ base: ({WEB_STUDIO_SEO_PROBE_JS}), pro: ({WEB_STUDIO_SEO_PRO_PROBE_JS}) }});"
            ),
            "a11y" => format!("return ({WEB_STUDIO_A11Y_PROBE_JS});"),
            "json" => format!("return ({WEB_STUDIO_JSON_PAGE_PROBE_JS});"),
            "palette" => format!("return ({WEB_STUDIO_PALETTE_PROBE_JS});"),
            "assets" => format!("return ({WEB_STUDIO_ASSETS_PROBE_JS});"),
            _ => return,
        };
        run_devtools_probe_async(
            self.api,
            av,
            &body,
            DevToolsProbeKind::StudioScan(kind.to_string()),
        );
    }

    fn sync_devtools_tool_state(&self) {
        if self.devtools_open && !self.devtools_view.is_null() {
            let st = safe_json_for_script(&json!({
                "hover": self.hover_inspector_active,
                "eyedropper": self.eyedropper_active,
            }));
            let js = format!(
                "window.__zenkoDevtoolsToolState && window.__zenkoDevtoolsToolState({st});"
            );
            push_js_to_devtools_view(self.api, self.devtools_view, &js);
        }
    }

    fn toggle_hover_inspector(&mut self) {
        let Some(av) = self.active_view() else {
            return;
        };
        let body = format!(
            "return ({});",
            build_hover_inspector_toggle_js(
                &self.theme.bg,
                &self.theme.surface,
                &self.theme.border,
                &self.theme.text,
                &self.theme.muted,
                &self.theme.accent,
            )
        );
        run_devtools_probe_async(self.api, av, &body, DevToolsProbeKind::HoverToggle);
    }

    fn toggle_pixel_eyedropper(&mut self) {
        let Some(av) = self.active_view() else {
            return;
        };
        if self.eyedropper_active {
            self.eyedropper_active = false;
            self.eyedropper_snapshot = None;
            self.sync_devtools_tool_state();
            push_js_to_devtools_view(
                self.api,
                av,
                "var h=document.getElementById('__zstudio_eyedrop_host');if(h&&typeof h.__zstudioEyedropCancel==='function'){h.__zstudioEyedropCancel();}else if(h&&h.parentNode){h.parentNode.removeChild(h);}",
            );
            update_download_pill(&self.api, &self.chrome, Some("Color picker turned off"));
            return;
        }
        self.eyedropper_active = true;
        self.eyedropper_snapshot = None;
        self.sync_devtools_tool_state();
        let ctx = Box::new(SnapshotContext {
            api: self.api,
            req_id: 0,
            format: SnapshotOutput::EyedropperBuffer,
            width: self.viewport_width,
            height: self.viewport_height,
            restore_autoscroll: false,
        });
        unsafe {
            (self.api.webkit_web_view_get_snapshot)(
                av,
                WEBKIT_SNAPSHOT_REGION_VISIBLE,
                WEBKIT_SNAPSHOT_OPTIONS_NONE,
                ptr::null_mut(),
                on_snapshot_finished,
                Box::into_raw(ctx) as *mut c_void,
            );
        }
    }

    fn bulk_save_studio_assets(
        &mut self,
        items: &[Value],
        use_subfolder: bool,
        page_url: &str,
    ) -> Value {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let target_dir = match use_subfolder {
            true => self
                .downloads_dir
                .join(sanitize_bulk_folder_name(page_url, ts)),
            false => self.downloads_dir.clone(),
        };
        let _ = std::fs::create_dir_all(&target_dir);

        let mut used_names: HashSet<String> = HashSet::new();
        let mut saved_inline = 0usize;
        let mut queued_downloads = 0usize;

        for (idx, item) in items.iter().take(ZBROWSER_WEB_STUDIO_MAX_ASSETS).enumerate() {
            let url = item.get("url").and_then(Value::as_str).unwrap_or("").trim();
            let raw_name = item
                .get("filename")
                .and_then(Value::as_str)
                .unwrap_or("asset.bin");
            let inline_svg = item
                .get("inline_svg")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty());
            let ext_hint = raw_name.rsplit_once('.').map_or("bin", |(_, e)| e);
            let base_name = match inline_svg.is_some() {
                true => sanitize_asset_filename(raw_name, "svg", idx),
                false => sanitize_asset_filename(
                    match url.is_empty() {
                        true => raw_name,
                        false => url,
                    },
                    ext_hint,
                    idx,
                ),
            };
            let mut unique_name = base_name.clone();
            let mut n = 2usize;
            while !used_names.insert(unique_name.to_ascii_lowercase()) {
                let (stem, ext) = base_name
                    .rsplit_once('.')
                    .unwrap_or((base_name.as_str(), "bin"));
                unique_name = format!("{stem}-{n}.{ext}");
                n += 1;
            }
            let dest_path = target_dir.join(&unique_name);

            if let Some(svg) = inline_svg {
                if write_owner_only_atomic(&dest_path, svg.as_bytes()).is_ok() {
                    saved_inline += 1;
                }
            } else if url.starts_with("http://") || url.starts_with("https://") {
                self.pending_bulk_downloads
                    .insert(url.to_string(), dest_path);
                self.trigger_uri_download(url);
                queued_downloads += 1;
            }
        }
        let total = saved_inline + queued_downloads;
        let folder_short = target_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Downloads");
        let msg = format!("↓ Saving {total} assets → {folder_short}");
        if self.gui {
            update_download_pill(&self.api, &self.chrome, Some(&msg));
        }
        json!({
            "ok": true,
            "dir": target_dir.display().to_string(),
            "saved_inline": saved_inline,
            "queued_downloads": queued_downloads,
            "total": total,
        })
    }

    fn trigger_uri_download(&self, url: &str) {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return;
        }
        let Some(av) = self.active_view() else {
            return;
        };
        if let Some(dl_fn) = self.api.webkit_web_view_download_uri {
            let c_url = WebKitApi::cstring(url);
            unsafe {
                let dl = dl_fn(av, c_url.as_ptr());
                if !dl.is_null() {
                    (self.api.g_object_unref)(dl);
                }
            }
        }
    }

    fn save_studio_asset(&self, url: &str, filename: &str, inline_svg: Option<&str>) {
        if let Some(svg) = inline_svg {
            let safe_name = sanitize_asset_filename(filename, "svg", 0);
            let _ = std::fs::create_dir_all(&self.downloads_dir);
            let target = self.downloads_dir.join(&safe_name);
            if write_owner_only_atomic(&target, svg.as_bytes()).is_ok() {
                let msg = format!("✓ Saved {safe_name}");
                update_download_pill(&self.api, &self.chrome, Some(&msg));
            }
            return;
        }
        self.trigger_uri_download(url);
    }

    fn apply_network_proxy_all(&self) {
        unsafe {
            apply_network_proxy_to_wdm(&self.api, self.website_data_manager, &self.proxy_url);
            for crt in self.containers.values() {
                apply_network_proxy_to_wdm(&self.api, crt.wdm, &self.proxy_url);
            }
        }
    }

    fn flip_devtools_dock(&mut self) {
        self.cancel_devtools_anim();
        self.cancel_pending_devtools_close();
        self.devtools_dock_bottom = !self.devtools_dock_bottom;
        self.devtools_split_ratio = match self.devtools_dock_bottom {
            true => 0.58,
            false => 0.60,
        };
        self.last_dt_spacer_geom = (0, 0);
        self.apply_devtools_paned_layout();
        if self.devtools_open {
            self.devtools_progress = 1.0;
            self.devtools_opacity = 1.0;
            unsafe {
                (self.api.gtk_widget_show)(self.chrome.devtools_pane_box);
                if !self.chrome.devtools_anim_stage.is_null() {
                    (self.api.gtk_widget_show)(self.chrome.devtools_anim_stage);
                }
            }
            self.schedule_devtools_spacer_sync();
        }
        if self.devtools_open
            && !self.devtools_view.is_null()
            && let Some(load_html) = self.api.webkit_web_view_load_html
        {
            let html = render_devtools_page_html(
                &self.theme,
                &self.font_preset,
                &self.icon_pack,
                self.shield_blocked_count,
                self.devtools_dock_bottom,
            );
            let c_html = WebKitApi::cstring(&html);
            let c_base = WebKitApi::cstring(ZBROWSER_DEVTOOLS_PAGE_URI);
            unsafe { load_html(self.devtools_view, c_html.as_ptr(), c_base.as_ptr()) };
            self.devtools_html_key = self.devtools_render_key();
        }
        self.queue_viewport_redraw();
    }

    /// Unified 60 FPS slide + opacity DevTools drawer mirroring the left menu bar:
    /// - Open: glides smoothly out from the bottom/right bezel (`175 ms`, `ease_out_cubic`),
    ///   then docks atomically into native `GtkPaned` (`rc == 1`, zero jump, Wayland drag handle).
    /// - Close: moves warm `devtools_view` to the overlay stage, pre-expands the webpage once
    ///   (`rc == 1`) underneath (`rAF` + `220 ms` deadline), then glides DevTools out (`155 ms`,
    ///   `ease_out_cubic`) uncovering the already-reflowed webpage with zero dark void.
    fn toggle_devtools(&mut self, desired: Option<bool>) -> bool {
        let next = desired.unwrap_or(!self.devtools_open);
        if !self.gui || self.chrome.devtools_pane_box.is_null() {
            return self.devtools_open;
        }

        if next {
            if let Some(av) = self.active_view() {
                let (u, _) = self.tab_url_and_title(av);
                if u.starts_with("http://") || u.starts_with("https://") {
                    sample_page_bg_async(self.api, av);
                }
            }
            if !self.ensure_devtools_view() {
                return self.devtools_open;
            }
            let was_closing_sync = self.pending_devtools_close.is_some();
            self.cancel_pending_devtools_close();
            let render_key = self.devtools_render_key();
            let needs_html = self.devtools_html_key != render_key;
            if needs_html
                && let Some(load_html) = self.api.webkit_web_view_load_html
            {
                let html = render_devtools_page_html(
                    &self.theme,
                    &self.font_preset,
                    &self.icon_pack,
                    self.shield_blocked_count,
                    self.devtools_dock_bottom,
                );
                let c_html = WebKitApi::cstring(&html);
                let c_base = WebKitApi::cstring(ZBROWSER_DEVTOOLS_PAGE_URI);
                unsafe { load_html(self.devtools_view, c_html.as_ptr(), c_base.as_ptr()) };
                self.devtools_html_key = render_key;
            }

            self.devtools_open = true;
            self.devtools_closed_at = None;
            set_devtools_button_active(
                &self.api,
                &self.chrome,
                &self.theme,
                &self.icon_pack,
                true,
            );
            if !needs_html {
                self.refresh_devtools_snapshot();
            }

            if was_closing_sync || self.chrome.devtools_anim_stage.is_null() {
                self.cancel_devtools_anim();
                self.devtools_progress = 1.0;
                self.devtools_opacity = 1.0;
                self.last_dt_spacer_geom = (0, 0);
                self.apply_devtools_paned_layout();
                unsafe {
                    (self.api.gtk_widget_show)(self.chrome.devtools_pane_box);
                    if !self.chrome.devtools_anim_stage.is_null() {
                        (self.api.gtk_widget_show)(self.chrome.devtools_anim_stage);
                    }
                    (self.api.gtk_widget_show)(self.devtools_view);
                }
                self.schedule_devtools_spacer_sync();
                self.queue_viewport_redraw();
            } else {
                let (vp_w, vp_h) = self.devtools_viewport_dims();
                let span = match self.devtools_dock_bottom {
                    true => f64::from(vp_h),
                    false => f64::from(vp_w),
                };
                let pane_sz = compute_devtools_pane_size(span, self.devtools_split_ratio);
                self.start_devtools_slide_anim(true, pane_sz, vp_w, vp_h);
            }
        } else {
            if let Some(av) = self.active_view() {
                let clear_js = format!(
                    "return ({});",
                    build_highlight_node_js(None, &self.theme.accent)
                );
                push_js_to_devtools_view(self.api, av, &clear_js);
            }
            let was_opening_slide = self.devtools_anim.as_ref().is_some_and(|a| a.opening);
            if self.devtools_open
                && !was_opening_slide
                && !self.chrome.viewport_paned.is_null()
                && let Some(get_pos) = self.api.gtk_paned_get_position
            {
                let span = self.devtools_paned_span();
                let cur_pos = f64::from(unsafe { get_pos(self.chrome.viewport_paned) });
                if cur_pos > f64::from(ZBROWSER_DEVTOOLS_MIN_VIEWPORT_PX)
                    && cur_pos < span - f64::from(ZBROWSER_DEVTOOLS_MIN_PANE_PX)
                {
                    self.devtools_split_ratio = (cur_pos / span).clamp(0.22, 0.84);
                }
            }
            self.devtools_open = false;
            set_devtools_button_active(
                &self.api,
                &self.chrome,
                &self.theme,
                &self.icon_pack,
                false,
            );

            // Reversing mid-open slide: notebook was never shrunk yet -> slide straight back out!
            if was_opening_slide
                && let Some(anim) = self.devtools_anim.as_ref()
            {
                let (ps, vw, vh) = (anim.pane_size, anim.vp_w, anim.vp_h);
                self.start_devtools_slide_anim(false, ps, vw, vh);
                return self.devtools_open;
            }
            if self.pending_devtools_close.is_some()
                || self.devtools_anim.as_ref().is_some_and(|a| !a.opening)
            {
                return self.devtools_open;
            }
            self.cancel_devtools_anim();
            self.cancel_devtools_spacer_sync();

            if !self.chrome.devtools_anim_stage.is_null() && !self.devtools_view.is_null() {
                let (vp_w, vp_h) = self.devtools_viewport_dims();
                let mut dt_alloc = GtkAllocation {
                    x: 0,
                    y: 0,
                    width: 0,
                    height: 0,
                };
                if let Some(get_alloc) = self.api.gtk_widget_get_allocation {
                    unsafe { get_alloc(self.chrome.devtools_pane_box, &mut dt_alloc) };
                }
                let fallback_span = match self.devtools_dock_bottom {
                    true => f64::from(vp_h),
                    false => f64::from(vp_w),
                };
                let live_pane_sz = match self.devtools_dock_bottom {
                    true => dt_alloc.height,
                    false => dt_alloc.width,
                };
                let pane_sz = match live_pane_sz >= ZBROWSER_DEVTOOLS_MIN_PANE_PX {
                    true => live_pane_sz,
                    false => compute_devtools_pane_size(fallback_span, self.devtools_split_ratio),
                };

                self.devtools_opacity = 1.0;
                apply_devtools_stage_frame(
                    &self.api,
                    &self.chrome,
                    self.devtools_view,
                    self.devtools_dock_bottom,
                    1.0,
                    pane_sz,
                    vp_w,
                    vp_h,
                    1.0,
                );
                unsafe {
                    (self.api.gtk_widget_show)(self.devtools_view);
                    (self.api.gtk_widget_show)(self.chrome.devtools_anim_stage);
                }
                if let Some(hide_fn) = self.api.gtk_widget_hide {
                    unsafe { hide_fn(self.chrome.devtools_pane_box) };
                }

                if let Some(av) = self.active_view()
                    && !av.is_null()
                {
                    let (prop, target_dim) = match self.devtools_dock_bottom {
                        true => ("innerHeight", (vp_h - 12).max(ZBROWSER_DEVTOOLS_MIN_VIEWPORT_PX)),
                        false => ("innerWidth", (vp_w - 12).max(ZBROWSER_DEVTOOLS_MIN_VIEWPORT_PX)),
                    };
                    self.devtools_close_gen = self.devtools_close_gen.wrapping_add(1);
                    let generation = self.devtools_close_gen;
                    let timeout_id = unsafe {
                        (self.api.g_timeout_add_full)(
                            G_PRIORITY_DEFAULT,
                            ZBROWSER_RESIZE_SYNC_TIMEOUT_MS,
                            on_devtools_close_sync_timeout,
                            ptr::null_mut(),
                            None,
                        )
                    };
                    self.pending_devtools_close = Some(PendingDevToolsClose {
                        generation,
                        pane_size: pane_sz,
                        vp_w,
                        vp_h,
                        target_view: av,
                        timeout_id,
                    });
                    let body = format!(
                        "return await new Promise((resolve) => {{ const target = {target_dim}; let tries = 0; function check() {{ if (window.{prop} >= target || ++tries >= 12) {{ requestAnimationFrame(() => setTimeout(() => requestAnimationFrame(() => resolve(window.{prop})), 24)); }} else {{ requestAnimationFrame(check); }} }} requestAnimationFrame(check); }});"
                    );
                    let c_body = WebKitApi::cstring(&body);
                    let ctx = Box::new(DevToolsCloseSyncCtx {
                        api: self.api,
                        generation,
                    });
                    unsafe {
                        (self.api.webkit_web_view_call_async_javascript_function)(
                            av,
                            c_body.as_ptr(),
                            -1,
                            ptr::null_mut(),
                            ptr::null(),
                            ptr::null(),
                            ptr::null_mut(),
                            on_devtools_close_sync_done,
                            Box::into_raw(ctx) as *mut c_void,
                        );
                    }
                    return self.devtools_open;
                }
                self.devtools_progress = 1.0;
                self.start_devtools_slide_anim(false, pane_sz, vp_w, vp_h);
                return self.devtools_open;
            }
            if let Some(hide_fn) = self.api.gtk_widget_hide {
                unsafe { hide_fn(self.chrome.devtools_pane_box) };
            }
            self.devtools_progress = 0.0;
            self.devtools_closed_at = (!self.devtools_view.is_null()).then(Instant::now);
            self.queue_viewport_redraw();
        }
        self.devtools_open
    }

    /// Reparents the live `GtkNotebook` (and every open `WebKitWebView`) in-place between
    /// `GtkOffscreenWindow` (headless) and a themed visible `GtkWindow` (GUI) with zero reload.
    fn reparent_window_mode(
        &mut self,
        target_gui: bool,
        steal_focus: bool,
        mute_audio: Option<bool>,
    ) -> bool {
        if let Some(mute) = mute_audio {
            self.mute_audio = mute;
        } else {
            self.mute_audio = !target_gui;
        }

        if target_gui == self.gui {
            unsafe {
                if target_gui
                    && steal_focus
                    && let Some(present) = self.api.gtk_window_present
                {
                    present(self.window);
                }
                if let Some(set_muted) = self.api.webkit_web_view_set_is_muted {
                    for tab in &self.tabs {
                        if !tab.view.is_null() {
                            set_muted(tab.view, 0);
                        }
                    }
                }
            }
            return false;
        }

        // On pure Wayland (without XWayland / `GDK_BACKEND=x11`), `GdkOffscreenWindow` cannot
        // create an EGL context for WebKit2GTK 2.52+, so decline in-place offscreen reparenting
        // and let `BrowserManager` hand off cleanly to an Xvfb headless instance.
        if !target_gui && !is_x11_gdk_backend() {
            return false;
        }

        self.cancel_sidebar_hover_enter_timer();
        self.cancel_sidebar_hover_hide_timer();
        self.cancel_sidebar_anim();
        self.cancel_pending_sidebar_close();
        self.cancel_stage_sync_idle();
        if !self.palette_view.is_null() {
            self.destroy_palette_view();
        }
        if !self.devtools_view.is_null() {
            self.destroy_devtools_view();
        }
        if !self.glance_view.is_null() {
            self.close_glance_preview();
        }

        let (Some(g_ref), Some(container_remove)) =
            (self.api.g_object_ref, self.api.gtk_container_remove)
        else {
            return false;
        };

        unsafe {
            let old_window = self.window;
            let old_destroy_hid = self.window_destroy_hid;
            if old_destroy_hid != 0 && !old_window.is_null() {
                (self.api.g_signal_handler_disconnect)(old_window, old_destroy_hid);
                self.window_destroy_hid = 0;
            }

            // Hold a strong ref on the live notebook while moving it to the new window container.
            let _ = g_ref(self.notebook);
            let old_parent = if !self.chrome.viewport_paned.is_null() {
                self.chrome.viewport_paned
            } else if !self.chrome.content_box.is_null() {
                self.chrome.content_box
            } else {
                old_window
            };
            container_remove(old_parent, self.notebook);

            let (new_window, new_chrome, new_destroy_hid) = create_container_window(
                &self.api,
                target_gui,
                self.viewport_width,
                self.viewport_height,
                self.no_focus_steal,
                steal_focus,
                &self.theme,
                &self.font_preset,
                &self.icon_pack,
            );

            if let Some(set_req) = self.api.gtk_widget_set_size_request {
                match target_gui {
                    true => set_req(self.notebook, 240, 160),
                    false => set_req(self.notebook, self.viewport_width, self.viewport_height),
                }
                for tab in &self.tabs {
                    if tab.view.is_null() {
                        continue;
                    }
                    match target_gui {
                        true => set_req(tab.view, 120, 120),
                        false => set_req(tab.view, self.viewport_width, self.viewport_height),
                    }
                }
            }
            if !new_chrome.viewport_paned.is_null()
                && let Some(pack1) = self.api.gtk_paned_pack1
            {
                pack1(new_chrome.viewport_paned, self.notebook, 1, 1);
            } else if !new_chrome.content_box.is_null()
                && let Some(pack) = self.api.gtk_box_pack_start
            {
                pack(new_chrome.content_box, self.notebook, 1, 1, 0);
            } else {
                (self.api.gtk_container_add)(new_window, self.notebook);
            }
            (self.api.g_object_unref)(self.notebook);

            if !self.chrome.css_provider.is_null() {
                (self.api.g_object_unref)(self.chrome.css_provider);
            }
            if !old_window.is_null() {
                (self.api.gtk_widget_destroy)(old_window);
            }

            self.window = new_window;
            self.window_destroy_hid = new_destroy_hid;
            self.chrome = new_chrome;
            self.gui = target_gui;
            self.stage_width = 0;
            self.stage_height = 0;
            self.last_stage_geom = (0, 0, 0);
            if self.gui {
                self.refresh_autocomplete();
            }
            self.last_header_key.clear();
            self.last_sidebar_key.clear();
            self.sync_headless_asset_filter();
            if self.gui {
                self.sidebar_progress = match self.sidebar_pinned {
                    true => 1.0,
                    false => 0.0,
                };
                set_sidebar_visible(&self.api, &self.chrome, self.sidebar_pinned);
                self.schedule_stage_sync();
                set_sidebar_bookmarks_mode(&self.api, &self.chrome, self.sidebar_bookmarks_open);
                self.sync_sidebar_bookmarks_tree_ui();
                if self.compact_mode {
                    set_compact_mode_chrome(&self.api, &self.chrome, true);
                }
                self.sync_shell_bg_live();
            } else {
                self.cancel_shell_bg_anim_timer();
            }

            let preset = find_memory_saver_preset(&self.memory_saver_mode);
            apply_webkit_settings(
                &self.api,
                self.settings,
                self.gui,
                self.webgl,
                self.disable_gpu,
                self.block_images,
                self.bfcache_enabled && preset.enable_bfcache,
            );
            apply_webkit_memory_pressure_diet(&self.api, self.gui, &self.memory_saver_mode);
            let cache_model = match self.gui {
                true => WEBKIT_CACHE_MODEL_WEB_BROWSER,
                false => WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER,
            };
            (self.api.webkit_web_context_set_cache_model)(self.web_context, cache_model);
            for tab in &self.tabs {
                if tab.view.is_null() {
                    continue;
                }
                // Never call `webkit_web_view_set_is_muted(view, 1)` on GUI views: WebKit2GTK 2.52
                // stalls the GStreamer audio sink clock at t=0.00s when the view is muted at the
                // WebKit level, causing YouTube/MSE players to throw "Something went wrong".
                if let Some(set_muted) = self.api.webkit_web_view_set_is_muted {
                    set_muted(tab.view, 0);
                }
                apply_viewport_corners(self.api, tab.view, self.gui, &self.theme);
                if !self.gui
                    && let Some(set_zoom) = self.api.webkit_web_view_set_zoom_level
                {
                    set_zoom(tab.view, 1.0);
                }
            }
            self.sync_tab_bar_visibility();
            self.sync_active_header();
            (self.api.gtk_widget_show_all)(self.window);
            if let Some(queue_draw) = self.api.gtk_widget_queue_draw {
                queue_draw(self.window);
                queue_draw(self.notebook);
                for tab in &self.tabs {
                    if !tab.view.is_null() {
                        queue_draw(tab.view);
                    }
                }
            }
            if target_gui
                && steal_focus
                && let Some(present) = self.api.gtk_window_present
            {
                present(self.window);
            }
            if let Some(iter_do) = self.api.gtk_main_iteration_do {
                for _ in 0..6 {
                    if iter_do(0) == 0 {
                        break;
                    }
                }
            }
            if let Some(view) = self.active_view() {
                apply_webkit_focus_state(&self.api, self.window, view, true);
                // When transitioning Headless -> GUI on a live HTTP(S) page whose media resources
                // were blocked by `headless_asset_filter`, reload once so video/MSE players boot cleanly.
                if target_gui && !self.full_render_override {
                    let (cur_u, _) = self.tab_url_and_title(view);
                    if cur_u.starts_with("http://") || cur_u.starts_with("https://") {
                        (self.api.webkit_web_view_reload)(view);
                    }
                }
                if target_gui
                    && let Some(ref cfg_json) = self.overlay_config_json
                {
                    let expr = format!(
                        "window.__zbrowser && window.__zbrowser.configureOverlay && window.__zbrowser.configureOverlay({cfg_json})"
                    );
                    fire_and_forget_agent_js(self.api, view, &expr, true);
                } else if !target_gui {
                    fire_and_forget_agent_js(
                        self.api,
                        view,
                        "window.__zbrowser && window.__zbrowser.hideBanner && window.__zbrowser.hideBanner()",
                        false,
                    );
                }
            }
        }
        true
    }

    /// Allocates and wires all GTK/WebKit signals on a fresh `WebKitWebView`. Shared between
    /// initial tab creation and lazy wake-up of widget-destroyed sleeping/deferred tabs.
    fn create_and_wire_webview(
        &self,
        ctx_for_view: *mut c_void,
        ucm_for_view: *mut c_void,
    ) -> *mut c_void {
        let p_ctx = WebKitApi::cstring("web-context");
        let p_ucm = WebKitApi::cstring("user-content-manager");
        let p_set = WebKitApi::cstring("settings");
        let view = unsafe {
            let vtype = (self.api.webkit_web_view_get_type)();
            let policies = if self.gui
                && let Some(new_pol) = self.api.webkit_website_policies_new_with_policies
            {
                let k_auto = WebKitApi::cstring("autoplay");
                new_pol(
                    k_auto.as_ptr(),
                    WEBKIT_AUTOPLAY_ALLOW_WITHOUT_SOUND,
                    ptr::null::<c_void>(),
                )
            } else {
                ptr::null_mut()
            };
            let created = if !policies.is_null() {
                let p_pol = WebKitApi::cstring("website-policies");
                (self.api.g_object_new)(
                    vtype,
                    p_ctx.as_ptr(),
                    ctx_for_view,
                    p_ucm.as_ptr(),
                    ucm_for_view,
                    p_set.as_ptr(),
                    self.settings,
                    p_pol.as_ptr(),
                    policies,
                    ptr::null::<c_void>(),
                )
            } else {
                (self.api.g_object_new)(
                    vtype,
                    p_ctx.as_ptr(),
                    ctx_for_view,
                    p_ucm.as_ptr(),
                    ucm_for_view,
                    p_set.as_ptr(),
                    self.settings,
                    ptr::null::<c_void>(),
                )
            };
            if !policies.is_null() {
                (self.api.g_object_unref)(policies);
            }
            created
        };
        if let Some(set_req) = self.api.gtk_widget_set_size_request {
            unsafe {
                match self.gui {
                    true => set_req(view, 120, 120),
                    false => set_req(view, self.viewport_width, self.viewport_height),
                }
            }
        }
        apply_webview_background(&self.api, view, &self.theme);
        // Never mute via `webkit_web_view_set_is_muted(view, 1)` (WebKit2GTK 2.52 GStreamer clock bug).
        if let Some(set_muted) = self.api.webkit_web_view_set_is_muted {
            unsafe { set_muted(view, 0) };
        }
        if !self.gui
            && let Some(set_zoom) = self.api.webkit_web_view_set_zoom_level
        {
            unsafe { set_zoom(view, 1.0) };
        }
        let sig_title = WebKitApi::cstring("notify::title");
        let sig_uri = WebKitApi::cstring("notify::uri");
        let sig_fav = WebKitApi::cstring("notify::favicon");
        let sig_prog = WebKitApi::cstring("notify::estimated-load-progress");
        let sig_audio = WebKitApi::cstring("notify::is-playing-audio");
        let sig_policy = WebKitApi::cstring("decide-policy");
        let sig_ctx_menu = WebKitApi::cstring("context-menu");
        let sig_dialog = WebKitApi::cstring("script-dialog");
        let sig_load = WebKitApi::cstring("load-changed");
        let sig_term = WebKitApi::cstring("web-process-terminated");
        let sig_btn = WebKitApi::cstring("button-press-event");
        let sig_perm = WebKitApi::cstring("permission-request");
        unsafe {
            (self.api.g_signal_connect_data)(
                view,
                sig_btn.as_ptr(),
                on_tab_view_button_press as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            (self.api.g_signal_connect_data)(
                view,
                sig_perm.as_ptr(),
                on_view_permission_request as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            (self.api.g_signal_connect_data)(
                view,
                sig_title.as_ptr(),
                on_view_title_changed as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            (self.api.g_signal_connect_data)(
                view,
                sig_uri.as_ptr(),
                on_view_title_changed as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            (self.api.g_signal_connect_data)(
                view,
                sig_fav.as_ptr(),
                on_view_favicon_changed as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            (self.api.g_signal_connect_data)(
                view,
                sig_prog.as_ptr(),
                on_view_progress_changed as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            (self.api.g_signal_connect_data)(
                view,
                sig_audio.as_ptr(),
                on_view_audio_changed as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            (self.api.g_signal_connect_data)(
                view,
                sig_policy.as_ptr(),
                on_view_decide_policy as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            (self.api.g_signal_connect_data)(
                view,
                sig_ctx_menu.as_ptr(),
                on_view_context_menu as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            (self.api.g_signal_connect_data)(
                view,
                sig_dialog.as_ptr(),
                on_script_dialog as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            (self.api.g_signal_connect_data)(
                view,
                sig_load.as_ptr(),
                on_view_load_overlay_sync as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            (self.api.g_signal_connect_data)(
                view,
                sig_term.as_ptr(),
                on_web_process_terminated as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            let sig_load_failed = WebKitApi::cstring("load-failed");
            (self.api.g_signal_connect_data)(
                view,
                sig_load_failed.as_ptr(),
                on_view_load_failed as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
            let sig_draw = WebKitApi::cstring("draw");
            (self.api.g_signal_connect_data)(
                view,
                sig_draw.as_ptr(),
                on_view_draw as *const c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
            );
        }
        view
    }

    fn create_tab(&mut self, initial_url: Option<&str>, isolated: bool) -> usize {
        let cid = match isolated {
            true => "ephemeral",
            false => "default",
        };
        self.create_tab_in_container(initial_url, cid)
    }

    fn create_tab_in_container(&mut self, initial_url: Option<&str>, container_id: &str) -> usize {
        self.next_tab_seq += 1;
        let id = format!("wk-tab-{}", self.next_tab_seq);
        let preset = find_container_preset(container_id);
        let isolated = preset.ephemeral;
        let resolved_container = preset.id.to_string();

        let (
            ctx_for_view,
            ucm_for_view,
            ephemeral_context,
            ephemeral_ucm,
            ephemeral_cookie_manager,
            is_isolated,
        ) = if !isolated && resolved_container != "default" {
            match self.ensure_container_runtime(&resolved_container) {
                Some((cctx, cucm, _ccm)) => (
                    cctx,
                    cucm,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    false,
                ),
                None => (
                    self.web_context,
                    self.user_content,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    false,
                ),
            }
        } else if isolated
            && let Some(new_ephem_dm) = self.api.webkit_website_data_manager_new_ephemeral
        {
            unsafe {
                let dm = new_ephem_dm();
                if !dm.is_null() {
                    let ecm = (self.api.webkit_website_data_manager_get_cookie_manager)(dm);
                    if !ecm.is_null() {
                        if let Some(set_pol) = self.api.webkit_cookie_manager_set_accept_policy {
                            set_pol(ecm, WEBKIT_COOKIE_POLICY_ACCEPT_NO_THIRD_PARTY);
                        }
                        if let Some(g_ref) = self.api.g_object_ref {
                            let _ = g_ref(ecm);
                        }
                    }
                    let ectx = create_web_context_with_memory_diet(
                        &self.api,
                        dm,
                        self.gui,
                        &self.memory_saver_mode,
                    );
                    if !ectx.is_null() {
                        let _ = harden_webkit_context(&self.api, dm, ectx, &self.downloads_dir);
                        apply_network_proxy_to_wdm(&self.api, dm, &self.proxy_url);
                        let _ = register_zenko_uri_scheme(&self.api, ectx);
                        register_local_cdn_on_context(
                            &self.api,
                            ectx,
                            &self.data_dir,
                            self.local_cdn_enabled,
                            self.local_cdn_strip_metadata,
                            &self.google_fonts_mode,
                        );
                    }
                    (self.api.g_object_unref)(dm);
                    if !ectx.is_null() {
                        (self.api.webkit_web_context_set_cache_model)(
                            ectx,
                            WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER,
                        );
                        if let Some(set_fav) =
                            self.api.webkit_web_context_set_favicon_database_directory
                        {
                            set_fav(ectx, ptr::null());
                        }
                        let sig_dl = WebKitApi::cstring("download-started");
                        (self.api.g_signal_connect_data)(
                            ectx,
                            sig_dl.as_ptr(),
                            on_download_started as *const c_void,
                            ptr::null_mut(),
                            ptr::null(),
                            0,
                        );
                        let h_filter = match self.gui {
                            true => ptr::null_mut(),
                            false => self.headless_asset_filter,
                        };
                        let active_shield = match self.block_trackers {
                            true => Some(self.shield_script_js.as_str()),
                            false => None,
                        };
                        let eucm = create_bridge_ucm(
                            &self.api,
                            self.compiled_filter,
                            h_filter,
                            self.bridge_mode,
                            active_shield,
                            &self.theme,
                        );
                        (ectx, eucm, ectx, eucm, ecm, true)
                    } else {
                        if !ecm.is_null() {
                            (self.api.g_object_unref)(ecm);
                        }
                        (
                            self.web_context,
                            self.user_content,
                            ptr::null_mut(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                            false,
                        )
                    }
                } else {
                    (
                        self.web_context,
                        self.user_content,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                        false,
                    )
                }
            }
        } else {
            (
                self.web_context,
                self.user_content,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                false,
            )
        };

        let view = self.create_and_wire_webview(ctx_for_view, ucm_for_view);
        let lbl_c = WebKitApi::cstring("New Tab");
        let label = unsafe { (self.api.gtk_label_new)(lbl_c.as_ptr()) };
        let (slot_box, page_idx) = unsafe {
            let (slot, page_widget) = match (self.api.gtk_box_new, self.api.gtk_box_pack_start) {
                (Some(bnew), Some(bpack)) => {
                    let s = bnew(GTK_ORIENTATION_VERTICAL, 0);
                    bpack(s, view, 1, 1, 0);
                    (self.api.gtk_widget_show_all)(s);
                    (s, s)
                }
                _ => {
                    (self.api.gtk_widget_show)(view);
                    (ptr::null_mut(), view)
                }
            };
            let idx = (self.api.gtk_notebook_append_page)(self.notebook, page_widget, label);
            (self.api.gtk_notebook_set_current_page)(self.notebook, idx);
            (slot, idx.max(0) as usize)
        };
        let initial_origin = initial_url
            .and_then(extract_http_origin)
            .unwrap_or_default();
        if let Some(url) = initial_url {
            let c_url = WebKitApi::cstring(url);
            unsafe { (self.api.webkit_web_view_load_uri)(view, c_url.as_ptr()) };
        }
        self.tabs.push(TabEntry {
            id,
            slot_box,
            view,
            isolated: is_isolated,
            container_id: resolved_container,
            workspace_id: self.workspaces.active_workspace_id.clone(),
            previous_url: String::new(),
            muted: false,
            sleeping_url: None,
            saved_title: String::new(),
            saved_session_state: ptr::null_mut(),
            reader_origin_url: None,
            last_sanitized_uri: String::new(),
            ephemeral_context,
            ephemeral_ucm,
            ephemeral_cookie_manager,
            last_origin: initial_origin,
            last_tab_label: String::new(),
            last_active_at: Instant::now(),
            crash_count: 0,
            last_crash_url: String::new(),
            last_crash_reason: String::new(),
            main_frame_committed: false,
            is_loading: initial_url.is_some(),
            load_progress: if initial_url.is_some() { ZBROWSER_NAV_PROGRESS_INITIAL } else { 0.0 },
            last_error_url: String::new(),
            last_error_code: 0,
            last_error_msg: String::new(),
            page_bg: None,
        });
        self.active_idx = page_idx.min(self.tabs.len().saturating_sub(1));
        self.session_checkpoint_dirty = true;
        self.sync_tab_bar_visibility();
        self.sync_active_header();
        apply_webkit_focus_state(&self.api, self.window, view, true);
        self.active_idx
    }

    /// Creates a true zero-WebView lazy-restored background tab (`0 KB` WebKitWebView & `0 MB`
    /// WebProcess until clicked): appends only an empty `GtkBox` slot to `GtkNotebook` and sets
    /// `view = ptr::null_mut()`. Clicking or switching to the tab materializes the `WebKitWebView`
    /// lazily via `wake_tab_if_sleeping`.
    fn create_deferred_tab(&mut self, url: &str, title: &str) -> usize {
        if let Some(bnew) = self.api.gtk_box_new {
            self.next_tab_seq += 1;
            let id = format!("wk-tab-{}", self.next_tab_seq);
            let clean_title = make_clean_tab_title(title, url);
            let lbl_c = WebKitApi::cstring(&clean_title);
            let slot_box = unsafe {
                let s = bnew(GTK_ORIENTATION_VERTICAL, 0);
                (self.api.gtk_widget_show)(s);
                let label = (self.api.gtk_label_new)(lbl_c.as_ptr());
                let _ = (self.api.gtk_notebook_append_page)(self.notebook, s, label);
                s
            };
            self.tabs.push(TabEntry {
                id,
                slot_box,
                view: ptr::null_mut(),
                isolated: false,
                container_id: "default".to_string(),
                workspace_id: self.workspaces.active_workspace_id.clone(),
                previous_url: String::new(),
                muted: false,
                sleeping_url: Some(url.to_string()),
                saved_title: clean_title.clone(),
                saved_session_state: ptr::null_mut(),
                reader_origin_url: None,
                last_sanitized_uri: String::new(),
                ephemeral_context: ptr::null_mut(),
                ephemeral_ucm: ptr::null_mut(),
                ephemeral_cookie_manager: ptr::null_mut(),
                last_origin: String::new(),
                last_tab_label: clean_title,
                last_active_at: Instant::now(),
                crash_count: 0,
                last_crash_url: String::new(),
                last_crash_reason: String::new(),
                main_frame_committed: false,
                is_loading: false,
                load_progress: 0.0,
                last_error_url: String::new(),
                last_error_code: 0,
                last_error_msg: String::new(),
                page_bg: None,
            });
            return self.tabs.len().saturating_sub(1);
        }
        let prev_active = self.active_idx;
        let idx = self.create_tab_in_container(None, "default");
        if let Some(tab) = self.tabs.get_mut(idx) {
            tab.sleeping_url = Some(url.to_string());
            tab.saved_title = make_clean_tab_title(title, url);
            tab.last_origin.clear();
        }
        if prev_active < self.tabs.len() {
            self.active_idx = prev_active;
            unsafe {
                (self.api.gtk_notebook_set_current_page)(self.notebook, prev_active as c_int);
            }
        }
        idx
    }

    fn active_view(&self) -> Option<*mut c_void> {
        self.tabs
            .get(self.active_idx)
            .or_else(|| self.tabs.first())
            .map(|t| t.view)
            .filter(|v| !v.is_null())
    }

    fn active_cookie_manager(&self) -> *mut c_void {
        if let Some(tab) = self.tabs.get(self.active_idx).or_else(|| self.tabs.first()) {
            if !tab.ephemeral_cookie_manager.is_null() {
                return tab.ephemeral_cookie_manager;
            }
            if let Some(crt) = self.containers.get(&tab.container_id)
                && !crt.cookie_manager.is_null()
            {
                return crt.cookie_manager;
            }
        }
        self.cookie_manager
    }

    fn active_http_url(&self) -> Option<String> {
        let view = self.active_view()?;
        let (url, _) = self.tab_url_and_title(view);
        (url.starts_with("http://") || url.starts_with("https://")).then_some(url)
    }

    fn tab_url_and_title(&self, view: *mut c_void) -> (String, String) {
        if view.is_null() {
            return ("about:blank".into(), String::new());
        }
        let url = unsafe { WebKitApi::cstr_to_string((self.api.webkit_web_view_get_uri)(view)) };
        let title =
            unsafe { WebKitApi::cstr_to_string((self.api.webkit_web_view_get_title)(view)) };
        (
            match url.is_empty() {
                true => "about:blank".into(),
                false => url,
            },
            title,
        )
    }

    /// Returns the effective `(url, title)` for both live tabs and widget-destroyed sleeping tabs.
    fn tab_effective_url_and_title(&self, tab: &TabEntry) -> (String, String) {
        if let Some(ref sleeping) = tab.sleeping_url {
            let title = match tab.saved_title.trim().is_empty() {
                true => make_clean_tab_title("", sleeping),
                false => tab.saved_title.clone(),
            };
            return (sleeping.clone(), title);
        }
        self.tab_url_and_title(tab.view)
    }

    fn list_tabs(&self) -> Vec<SidecarTab> {
        self.tabs
            .iter()
            .enumerate()
            .map(|(idx, tab)| {
                let (url, title) = self.tab_effective_url_and_title(tab);
                let playing_audio = match tab.view.is_null() {
                    true => false,
                    false => self
                        .api
                        .webkit_web_view_is_playing_audio
                        .map(|f| unsafe { f(tab.view) != 0 })
                        .unwrap_or(false),
                };
                SidecarTab {
                    id: tab.id.clone(),
                    index: idx,
                    title,
                    url,
                    active: idx == self.active_idx,
                    isolated: tab.isolated,
                    playing_audio,
                }
            })
            .collect()
    }
}

struct NavWaiter {
    api: WebKitApi,
    req_id: u64,
    view: *mut c_void,
    holds_view_ref: bool,
    tab_id: Option<String>,
    tab_index: Option<usize>,
    isolated: bool,
    timeout_secs: u64,
    redirect_retries: u8,
    require_started: bool,
    saw_started: bool,
    timed_out: bool,
    changed_hid: c_ulong,
    failed_hid: c_ulong,
    timeout_sid: c_uint,
    commit_settle_sid: c_uint,
    commit_rechecks: u8,
    done: bool,
}

impl Drop for NavWaiter {
    fn drop(&mut self) {
        if self.holds_view_ref && !self.view.is_null() {
            unsafe { (self.api.g_object_unref)(self.view) };
            self.holds_view_ref = false;
            self.view = ptr::null_mut();
        }
    }
}

impl NavWaiter {
    fn disconnect_signals(&mut self) {
        unsafe {
            if self.changed_hid != 0 {
                (self.api.g_signal_handler_disconnect)(self.view, self.changed_hid);
                self.changed_hid = 0;
            }
            if self.failed_hid != 0 {
                (self.api.g_signal_handler_disconnect)(self.view, self.failed_hid);
                self.failed_hid = 0;
            }
            if self.timeout_sid != 0 {
                // `g_timeout_add_full` invokes `destroy_waiter_rc` automatically on cancel!
                (self.api.g_source_remove)(self.timeout_sid);
                self.timeout_sid = 0;
            }
            if self.commit_settle_sid != 0 {
                (self.api.g_source_remove)(self.commit_settle_sid);
                self.commit_settle_sid = 0;
            }
        }
    }

    fn finish_with_settle(waiter_rc: Rc<RefCell<Self>>) {
        {
            let mut w = waiter_rc.borrow_mut();
            if w.done {
                return;
            }
            w.done = true;
            w.disconnect_signals();
        }
        let api = waiter_rc.borrow().api;
        let boxed = Box::new(waiter_rc);
        unsafe {
            (api.g_timeout_add_full)(
                G_PRIORITY_DEFAULT,
                ZBROWSER_WEBKIT_NAV_SETTLE_MS,
                on_nav_settle_done,
                Box::into_raw(boxed) as *mut c_void,
                Some(destroy_waiter_rc),
            );
        }
    }

    fn finish_err(waiter_rc: Rc<RefCell<Self>>, err_msg: String) {
        let req_id = {
            let mut w = waiter_rc.borrow_mut();
            if w.done {
                return;
            }
            w.done = true;
            w.disconnect_signals();
            w.req_id
        };
        send_response(RpcResponse::err(req_id, err_msg));
    }
}

extern "C" fn on_nav_settle_done(user_data: *mut c_void) -> GBoolean {
    // Borrow only; GLib invokes `destroy_waiter_rc` when `G_SOURCE_REMOVE` completes.
    let waiter_rc = unsafe { &*(user_data as *const Rc<RefCell<NavWaiter>>) }.clone();
    let (api, req_id, view, tab_id, tab_index, isolated, timeout_secs, redirect_retries, timed_out) = {
        let w = waiter_rc.borrow();
        (
            w.api,
            w.req_id,
            w.view,
            w.tab_id.clone(),
            w.tab_index,
            w.isolated,
            w.timeout_secs,
            w.redirect_retries,
            w.timed_out,
        )
    };
    let tab_alive = ENGINE.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|b| b.as_ref().map(|st| st.tabs.iter().any(|t| t.view == view)))
            .unwrap_or(false)
    });
    if !tab_alive {
        send_response(RpcResponse::err(req_id, "tab closed during navigation"));
        return G_SOURCE_REMOVE;
    }
    let still_loading = unsafe { (api.webkit_web_view_is_loading)(view) != 0 };
    if !timed_out && still_loading && redirect_retries < ZBROWSER_WEBKIT_NAV_MAX_REDIRECT_RETRIES {
        attach_load_waiter_inner(
            api,
            req_id,
            view,
            timeout_secs.clamp(4, 8),
            tab_id,
            tab_index,
            isolated,
            false,
            redirect_retries.saturating_add(1),
        );
        return G_SOURCE_REMOVE;
    }
    let url = unsafe { WebKitApi::cstr_to_string((api.webkit_web_view_get_uri)(view)) };
    let title = unsafe { WebKitApi::cstr_to_string((api.webkit_web_view_get_title)(view)) };
    ENGINE.with(|cell| {
        if let Ok(borrow) = cell.try_borrow()
            && let Some(st) = borrow.as_ref()
        {
            let lbl = make_clean_tab_title(&title, &url);
            let page_widget = st
                .tabs
                .iter()
                .find(|t| t.view == view)
                .map(|t| match t.slot_box.is_null() {
                    true => t.view,
                    false => t.slot_box,
                })
                .unwrap_or(view);
            if let Some(set_tab) = st.api.gtk_notebook_set_tab_label_text {
                let c = WebKitApi::cstring(&lbl);
                unsafe { set_tab(st.notebook, page_widget, c.as_ptr()) };
            }
            if st.active_view() == Some(view) {
                update_header_title(&st.api, &st.chrome, &title, &url);
                apply_webkit_focus_state(&st.api, st.window, view, true);
            }
        }
    });
    let mut payload = json!({
        "url": match url.is_empty() { true => "about:blank", false => url.as_str() },
        "title": title,
    });
    if let (Some(id), Some(index)) = (tab_id, tab_index)
        && let Some(obj) = payload.as_object_mut()
    {
        obj.insert("id".into(), json!(id));
        obj.insert("index".into(), json!(index));
        obj.insert("active".into(), json!(true));
        obj.insert("isolated".into(), json!(isolated));
    }
    send_response(RpcResponse::ok(req_id, payload));
    G_SOURCE_REMOVE
}

extern "C" fn on_nav_commit_ready_check(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let waiter_rc = unsafe { *Box::from_raw(user_data as *mut Rc<RefCell<NavWaiter>>) };
    let api = waiter_rc.borrow().api;
    let mut err: *mut GError = ptr::null_mut();
    let jsc_val = unsafe {
        (api.webkit_web_view_call_async_javascript_function_finish)(source_obj, res, &mut err)
    };
    if !err.is_null() {
        let _ = unsafe { api.take_gerror(err) };
    }
    let dom_ready = if jsc_val.is_null() {
        true
    } else {
        let ok = unsafe {
            if (api.jsc_value_is_undefined)(jsc_val) != 0 {
                true
            } else {
                let p = (api.jsc_value_to_json)(jsc_val, 0);
                if p.is_null() {
                    true
                } else {
                    let s = WebKitApi::cstr_to_string(p);
                    (api.g_free)(p as *mut c_void);
                    s.trim() == "true"
                }
            }
        };
        unsafe { (api.g_object_unref)(jsc_val) };
        ok
    };
    let action: Option<bool> = {
        let mut w = waiter_rc.borrow_mut();
        if w.done {
            None
        } else if !dom_ready && w.commit_rechecks < ZBROWSER_WEBKIT_NAV_COMMIT_MAX_RECHECKS {
            w.commit_rechecks = w.commit_rechecks.saturating_add(1);
            Some(false)
        } else {
            w.timed_out = true;
            Some(true)
        }
    };
    match action {
        Some(true) => NavWaiter::finish_with_settle(waiter_rc),
        Some(false) => {
            let commit_ptr = Box::into_raw(Box::new(waiter_rc.clone())) as *mut c_void;
            let sid = unsafe {
                (api.g_timeout_add_full)(
                    G_PRIORITY_DEFAULT,
                    ZBROWSER_WEBKIT_NAV_COMMIT_RECHECK_MS,
                    on_nav_commit_settle,
                    commit_ptr,
                    Some(destroy_waiter_rc),
                )
            };
            waiter_rc.borrow_mut().commit_settle_sid = sid;
        }
        None => {}
    }
}

extern "C" fn on_nav_commit_settle(user_data: *mut c_void) -> GBoolean {
    let waiter_rc = unsafe { &*(user_data as *const Rc<RefCell<NavWaiter>>) }.clone();
    let probe: Option<(WebKitApi, *mut c_void)> = {
        let mut w = waiter_rc.borrow_mut();
        w.commit_settle_sid = 0;
        if w.done {
            None
        } else {
            let url = unsafe { WebKitApi::cstr_to_string((w.api.webkit_web_view_get_uri)(w.view)) };
            if url.starts_with("http://") || url.starts_with("https://") {
                Some((w.api, w.view))
            } else {
                None
            }
        }
    };
    if let Some((api, view)) = probe {
        let c_body = WebKitApi::cstring(
            "return document.readyState !== 'loading' && Boolean(document.body && document.body.children.length > 0);",
        );
        let ctx_ptr = Box::into_raw(Box::new(waiter_rc)) as *mut c_void;
        unsafe {
            (api.webkit_web_view_call_async_javascript_function)(
                view,
                c_body.as_ptr(),
                -1,
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                on_nav_commit_ready_check,
                ctx_ptr,
            );
        }
    }
    G_SOURCE_REMOVE
}

extern "C" fn on_load_changed(_view: *mut c_void, load_event: c_int, user_data: *mut c_void) {
    let waiter_rc = unsafe { &*(user_data as *const Rc<RefCell<NavWaiter>>) }.clone();
    if load_event == 0 || load_event == 1 {
        let mut w = waiter_rc.borrow_mut();
        w.saw_started = true;
        if w.commit_settle_sid != 0 {
            unsafe { (w.api.g_source_remove)(w.commit_settle_sid) };
            w.commit_settle_sid = 0;
        }
        return;
    }
    if load_event == 2 {
        let api = {
            let mut w = waiter_rc.borrow_mut();
            w.saw_started = true;
            if w.done || w.commit_settle_sid != 0 {
                return;
            }
            w.api
        };
        let commit_ptr = Box::into_raw(Box::new(waiter_rc.clone())) as *mut c_void;
        let sid = unsafe {
            (api.g_timeout_add_full)(
                G_PRIORITY_DEFAULT,
                ZBROWSER_WEBKIT_NAV_COMMIT_SETTLE_MS,
                on_nav_commit_settle,
                commit_ptr,
                Some(destroy_waiter_rc),
            )
        };
        waiter_rc.borrow_mut().commit_settle_sid = sid;
        return;
    }
    if load_event != WEBKIT_LOAD_FINISHED {
        return;
    }
    let ready = {
        let w = waiter_rc.borrow();
        !w.require_started || w.saw_started
    };
    if !ready {
        return;
    }
    NavWaiter::finish_with_settle(waiter_rc);
}

extern "C" fn on_load_failed(
    _view: *mut c_void,
    _load_event: c_int,
    _failing_uri: *const c_char,
    error: *mut GError,
    user_data: *mut c_void,
) -> GBoolean {
    let waiter_rc = unsafe { &*(user_data as *const Rc<RefCell<NavWaiter>>) }.clone();
    let msg = if error.is_null() {
        "WebKit navigation failed".into()
    } else {
        unsafe { WebKitApi::cstr_to_string((*error).message) }
    };
    let lower = msg.to_ascii_lowercase();
    if lower.contains("cancelled") || lower.contains("interrupted by policy") {
        return 0;
    }
    NavWaiter::finish_err(waiter_rc, format!("WebKit navigation failed: {msg}"));
    0
}

extern "C" fn on_nav_timeout(user_data: *mut c_void) -> GBoolean {
    // Borrow only; GLib invokes `destroy_waiter_rc` when `G_SOURCE_REMOVE` completes.
    let waiter_rc = unsafe { &*(user_data as *const Rc<RefCell<NavWaiter>>) }.clone();
    {
        let mut w = waiter_rc.borrow_mut();
        w.timeout_sid = 0;
        w.timed_out = true;
    }
    NavWaiter::finish_with_settle(waiter_rc);
    G_SOURCE_REMOVE
}

#[allow(clippy::too_many_arguments)]
fn attach_load_waiter(
    api: WebKitApi,
    req_id: u64,
    view: *mut c_void,
    timeout_secs: u64,
    tab_id: Option<String>,
    tab_index: Option<usize>,
    isolated: bool,
    require_started: bool,
) {
    attach_load_waiter_inner(
        api,
        req_id,
        view,
        timeout_secs,
        tab_id,
        tab_index,
        isolated,
        require_started,
        0,
    );
}

#[allow(clippy::too_many_arguments)]
fn attach_load_waiter_inner(
    api: WebKitApi,
    req_id: u64,
    view: *mut c_void,
    timeout_secs: u64,
    tab_id: Option<String>,
    tab_index: Option<usize>,
    isolated: bool,
    require_started: bool,
    redirect_retries: u8,
) {
    let holds_view_ref = if let Some(g_ref) = api.g_object_ref {
        unsafe {
            let _ = g_ref(view);
        }
        true
    } else {
        false
    };
    let waiter = Rc::new(RefCell::new(NavWaiter {
        api,
        req_id,
        view,
        holds_view_ref,
        tab_id,
        tab_index,
        isolated,
        timeout_secs,
        redirect_retries,
        require_started,
        saw_started: false,
        timed_out: false,
        changed_hid: 0,
        failed_hid: 0,
        timeout_sid: 0,
        commit_settle_sid: 0,
        commit_rechecks: 0,
        done: false,
    }));
    let sig_changed = WebKitApi::cstring("load-changed");
    let sig_failed = WebKitApi::cstring("load-failed");

    let changed_ptr = Box::into_raw(Box::new(waiter.clone())) as *mut c_void;
    let failed_ptr = Box::into_raw(Box::new(waiter.clone())) as *mut c_void;
    let timeout_ptr = Box::into_raw(Box::new(waiter.clone())) as *mut c_void;

    unsafe {
        let changed_hid = (api.g_signal_connect_data)(
            view,
            sig_changed.as_ptr(),
            on_load_changed as *const c_void,
            changed_ptr,
            drop_waiter_rc as *const c_void,
            0,
        );
        let failed_hid = (api.g_signal_connect_data)(
            view,
            sig_failed.as_ptr(),
            on_load_failed as *const c_void,
            failed_ptr,
            drop_waiter_rc as *const c_void,
            0,
        );
        let timeout_ms = (timeout_secs.saturating_sub(2).clamp(2, 28) * 1000) as c_uint;
        let timeout_sid = (api.g_timeout_add_full)(
            G_PRIORITY_DEFAULT,
            timeout_ms,
            on_nav_timeout,
            timeout_ptr,
            Some(destroy_waiter_rc),
        );
        let mut w = waiter.borrow_mut();
        w.changed_hid = changed_hid;
        w.failed_hid = failed_hid;
        w.timeout_sid = timeout_sid;
    }
}

extern "C" fn drop_waiter_rc(data: *mut c_void, _closure: *mut c_void) {
    if !data.is_null() {
        let _ = unsafe { Box::from_raw(data as *mut Rc<RefCell<NavWaiter>>) };
    }
}

extern "C" fn destroy_waiter_rc(data: *mut c_void) {
    if !data.is_null() {
        let _ = unsafe { Box::from_raw(data as *mut Rc<RefCell<NavWaiter>>) };
    }
}

struct EvalContext {
    api: WebKitApi,
    req_id: u64,
    expr: String,
    injected_bridge: bool,
}

extern "C" fn on_eval_finished(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let ctx = unsafe { Box::from_raw(user_data as *mut EvalContext) };
    let mut err: *mut GError = ptr::null_mut();
    let jsc_val = unsafe {
        (ctx.api.webkit_web_view_call_async_javascript_function_finish)(source_obj, res, &mut err)
    };
    if !err.is_null() {
        let msg = unsafe { ctx.api.take_gerror(err) };
        if !jsc_val.is_null() {
            unsafe { (ctx.api.g_object_unref)(jsc_val) };
        }
        send_response(RpcResponse::err(ctx.req_id, msg));
        return;
    }
    if jsc_val.is_null() {
        send_response(RpcResponse::ok(ctx.req_id, Value::Null));
        return;
    }
    let out_val = unsafe {
        if (ctx.api.jsc_value_is_undefined)(jsc_val) != 0 {
            Value::Null
        } else {
            let json_ptr = (ctx.api.jsc_value_to_json)(jsc_val, 0);
            if !json_ptr.is_null() {
                let s = WebKitApi::cstr_to_string(json_ptr);
                (ctx.api.g_free)(json_ptr as *mut c_void);
                serde_json::from_str::<Value>(&s).unwrap_or(Value::String(s))
            } else {
                let str_ptr = (ctx.api.jsc_value_to_string)(jsc_val);
                let s = WebKitApi::cstr_to_string(str_ptr);
                if !str_ptr.is_null() {
                    (ctx.api.g_free)(str_ptr as *mut c_void);
                }
                Value::String(s)
            }
        }
    };
    unsafe { (ctx.api.g_object_unref)(jsc_val) };

    // Lazy bridge injection fallback: only ships the full `bridge.js` when a page missed `DOCUMENT_START`.
    if !ctx.injected_bridge
        && out_val
            .get("__zb_need_bridge")
            .and_then(Value::as_bool)
            == Some(true)
    {
        eval_async_js_inner(ctx.api, ctx.req_id, source_obj, &ctx.expr, true, true);
        return;
    }

    send_response(RpcResponse::ok(ctx.req_id, out_val));
}

fn eval_async_js(
    api: WebKitApi,
    req_id: u64,
    view: *mut c_void,
    expr: &str,
    require_bridge: bool,
) {
    eval_async_js_inner(api, req_id, view, expr, require_bridge, false);
}

fn eval_async_js_inner(
    api: WebKitApi,
    req_id: u64,
    view: *mut c_void,
    expr: &str,
    require_bridge: bool,
    embed_bridge: bool,
) {
    let wrapped = match (require_bridge, embed_bridge) {
        (false, _) => format!("return await (\n{expr}\n);"),
        (true, false) => format!(
            "if (!window.__zbrowser || window.__zbrowser.__v !== {ZBROWSER_BRIDGE_VERSION}) return {{ __zb_need_bridge: true }};\nreturn await (\n{expr}\n);"
        ),
        (true, true) => format!(
            "if (!window.__zbrowser || window.__zbrowser.__v !== {ZBROWSER_BRIDGE_VERSION}) {{\n{ZBROWSER_BRIDGE_JS}\n}}\nreturn await (\n{expr}\n);"
        ),
    };
    let c_body = WebKitApi::cstring(&wrapped);
    let ctx = Box::new(EvalContext {
        api,
        req_id,
        expr: expr.to_string(),
        injected_bridge: embed_bridge || !require_bridge,
    });
    unsafe {
        (api.webkit_web_view_call_async_javascript_function)(
            view,
            c_body.as_ptr(),
            -1,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            on_eval_finished,
            Box::into_raw(ctx) as *mut c_void,
        );
    }
}

enum SnapshotOutput {
    Png,
    Pdf,
    PickColorRpc { x: f64, y: f64 },
    EyedropperBuffer,
}

unsafe fn read_cairo_surface_rgb_buffer(
    api: &WebKitApi,
    surface: *mut c_void,
) -> Option<EyedropperPixelBuffer> {
    let (Some(get_w), Some(get_h), Some(get_stride), Some(get_data)) = (
        api.cairo_image_surface_get_width,
        api.cairo_image_surface_get_height,
        api.cairo_image_surface_get_stride,
        api.cairo_image_surface_get_data,
    ) else {
        return None;
    };
    unsafe {
        if let Some(flush) = api.cairo_surface_flush {
            flush(surface);
        }
        let w = get_w(surface);
        let h = get_h(surface);
        let stride = get_stride(surface);
        let data = get_data(surface);
        if w <= 0 || h <= 0 || stride < w * 4 || data.is_null() {
            return None;
        }
        let wu = w as usize;
        let hu = h as usize;
        let su = stride as usize;
        let total = su.checked_mul(hu)?;
        let bytes = std::slice::from_raw_parts(data, total);
        let mut rgb = Vec::with_capacity(wu.checked_mul(hu)?.checked_mul(3)?);
        for row in 0..hu {
            let row_off = row * su;
            for col in 0..wu {
                let off = row_off + col * 4;
                let word = u32::from_ne_bytes([
                    bytes[off],
                    bytes[off + 1],
                    bytes[off + 2],
                    bytes[off + 3],
                ]);
                rgb.push(((word >> 16) & 0xff) as u8);
                rgb.push(((word >> 8) & 0xff) as u8);
                rgb.push((word & 0xff) as u8);
            }
        }
        Some(EyedropperPixelBuffer {
            width: wu,
            height: hu,
            rgb,
        })
    }
}

unsafe fn apply_network_proxy_to_wdm(api: &WebKitApi, wdm: *mut c_void, raw_proxy: &str) {
    if wdm.is_null() {
        return;
    }
    let Some(set_proxy) = api.webkit_website_data_manager_set_network_proxy_settings else {
        return;
    };
    let Ok(spec) = parse_network_proxy_spec(raw_proxy) else {
        return;
    };
    unsafe {
        match spec {
            NetworkProxySpec::SystemDefault => {
                set_proxy(wdm, WEBKIT_NETWORK_PROXY_MODE_DEFAULT, ptr::null_mut());
            }
            NetworkProxySpec::DirectNoProxy => {
                set_proxy(wdm, WEBKIT_NETWORK_PROXY_MODE_NO_PROXY, ptr::null_mut());
            }
            NetworkProxySpec::Custom(uri) => {
                if let (Some(new_ps), Some(free_ps)) = (
                    api.webkit_network_proxy_settings_new,
                    api.webkit_network_proxy_settings_free,
                ) {
                    let c_uri = WebKitApi::cstring(&uri);
                    let ps = new_ps(c_uri.as_ptr(), ptr::null());
                    if !ps.is_null() {
                        set_proxy(wdm, WEBKIT_NETWORK_PROXY_MODE_CUSTOM, ps);
                        free_ps(ps);
                    }
                }
            }
        }
    }
}

struct SnapshotContext {
    api: WebKitApi,
    req_id: u64,
    format: SnapshotOutput,
    width: i32,
    height: i32,
    restore_autoscroll: bool,
}

fn fallback_widget_surface(api: &WebKitApi, view: *mut c_void, width: i32, height: i32) -> *mut c_void {
    let (Some(create_img), Some(cr_new), Some(draw_fn), Some(cr_destroy)) = (
        api.cairo_image_surface_create,
        api.cairo_create,
        api.gtk_widget_draw,
        api.cairo_destroy,
    ) else {
        return ptr::null_mut();
    };
    unsafe {
        let surf = create_img(CAIRO_FORMAT_ARGB32, width.max(320), height.max(320));
        if surf.is_null() {
            return ptr::null_mut();
        }
        let cr = cr_new(surf);
        if !cr.is_null() {
            draw_fn(view, cr);
            cr_destroy(cr);
        }
        if let Some(flush_fn) = api.cairo_surface_flush {
            flush_fn(surf);
        }
        surf
    }
}

extern "C" fn cairo_vec_writer(
    closure: *mut c_void,
    data: *const u8,
    length: c_uint,
) -> c_int {
    let buf = unsafe { &mut *(closure as *mut Vec<u8>) };
    let slice = unsafe { std::slice::from_raw_parts(data, length as usize) };
    buf.extend_from_slice(slice);
    CAIRO_STATUS_SUCCESS
}

extern "C" fn on_snapshot_finished(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let ctx = unsafe { Box::from_raw(user_data as *mut SnapshotContext) };
    let mut err: *mut GError = ptr::null_mut();
    let raw_surface =
        unsafe { (ctx.api.webkit_web_view_get_snapshot_finish)(source_obj, res, &mut err) };
    let err_msg = match err.is_null() {
        true => None,
        false => Some(unsafe { ctx.api.take_gerror(err) }),
    };
    let surface = match raw_surface.is_null() {
        false => raw_surface,
        true => fallback_widget_surface(&ctx.api, source_obj, ctx.width, ctx.height),
    };
    if surface.is_null() {
        if ctx.restore_autoscroll {
            push_js_to_devtools_view(ctx.api, source_obj, FULLPAGE_AUTOSCROLL_RESTORE_JS);
        }
        if !matches!(ctx.format, SnapshotOutput::EyedropperBuffer) {
            send_response(RpcResponse::err(
                ctx.req_id,
                err_msg.unwrap_or_else(|| "WebKit snapshot returned null Cairo surface".into()),
            ));
        } else {
            ENGINE.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut()
                    && let Some(st) = b.as_mut()
                {
                    st.eyedropper_active = false;
                    st.sync_devtools_tool_state();
                }
            });
        }
        return;
    }
    match ctx.format {
        SnapshotOutput::Png => {
            let mut png_bytes: Vec<u8> = Vec::with_capacity(64 * 1024);
            let status = unsafe {
                (ctx.api.cairo_surface_write_to_png_stream)(
                    surface,
                    cairo_vec_writer,
                    (&mut png_bytes as *mut Vec<u8>) as *mut c_void,
                )
            };
            unsafe { (ctx.api.cairo_surface_destroy)(surface) };
            if ctx.restore_autoscroll {
                push_js_to_devtools_view(ctx.api, source_obj, FULLPAGE_AUTOSCROLL_RESTORE_JS);
            }
            if status != CAIRO_STATUS_SUCCESS {
                send_response(RpcResponse::err(
                    ctx.req_id,
                    format!("Cairo PNG encode failed (status={status})"),
                ));
                return;
            }
            let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
            send_response(RpcResponse::ok(ctx.req_id, json!({ "png_base64": b64 })));
        }
        SnapshotOutput::Pdf => {
            let pdf_res: Result<Vec<u8>, String> = match (
                ctx.api.cairo_image_surface_get_width,
                ctx.api.cairo_image_surface_get_height,
                ctx.api.cairo_pdf_surface_create_for_stream,
                ctx.api.cairo_create,
                ctx.api.cairo_set_source_surface,
                ctx.api.cairo_paint,
                ctx.api.cairo_show_page,
                ctx.api.cairo_destroy,
            ) {
                (
                    Some(get_w),
                    Some(get_h),
                    Some(pdf_create),
                    Some(cr_new),
                    Some(set_src),
                    Some(paint),
                    Some(show_page),
                    Some(cr_destroy),
                ) => unsafe {
                    let w = (get_w(surface).max(320)) as f64;
                    let h = (get_h(surface).max(320)) as f64;
                    let mut pdf_bytes: Vec<u8> = Vec::with_capacity(96 * 1024);
                    let pdf_surface = pdf_create(
                        cairo_vec_writer,
                        (&mut pdf_bytes as *mut Vec<u8>) as *mut c_void,
                        w,
                        h,
                    );
                    if pdf_surface.is_null() {
                        Err("Cairo PDF surface allocation failed".into())
                    } else {
                        let cr = cr_new(pdf_surface);
                        set_src(cr, surface, 0.0, 0.0);
                        paint(cr);
                        show_page(cr);
                        cr_destroy(cr);
                        if let Some(fin) = ctx.api.cairo_surface_finish {
                            fin(pdf_surface);
                        }
                        (ctx.api.cairo_surface_destroy)(pdf_surface);
                        Ok(pdf_bytes)
                    }
                },
                _ => Err("Cairo PDF surface symbols unavailable on this host".into()),
            };
            unsafe { (ctx.api.cairo_surface_destroy)(surface) };
            match pdf_res {
                Ok(bytes) => {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                    send_response(RpcResponse::ok(ctx.req_id, json!({ "pdf_base64": b64 })));
                }
                Err(e) => send_response(RpcResponse::err(ctx.req_id, e)),
            }
        }
        SnapshotOutput::PickColorRpc { x, y } => {
            let buf = unsafe { read_cairo_surface_rgb_buffer(&ctx.api, surface) };
            unsafe { (ctx.api.cairo_surface_destroy)(surface) };
            match buf.and_then(|b| {
                let sx = match usize::try_from(ctx.width).ok().filter(|&w| w > 0 && b.width > w) {
                    Some(w) => b.width as f64 / w as f64,
                    None => 1.0,
                };
                let sy = match usize::try_from(ctx.height).ok().filter(|&h| h > 0 && b.height > h) {
                    Some(h) => b.height as f64 / h as f64,
                    None => 1.0,
                };
                b.sample(x * sx, y * sy)
                    .or_else(|| b.sample(x, y))
                    .map(|rgb| (b.width, b.height, rgb))
            }) {
                Some((w, h, rgb)) => {
                    let bd = rgb.breakdown();
                    send_response(RpcResponse::ok(
                        ctx.req_id,
                        json!({
                            "ok": true,
                            "x": x,
                            "y": y,
                            "surface_width": w,
                            "surface_height": h,
                            "r": bd.r,
                            "g": bd.g,
                            "b": bd.b,
                            "hex": bd.hex,
                            "rgb": bd.rgb,
                            "hsl": bd.hsl,
                            "oklch": bd.oklch,
                            "luminance": bd.luminance,
                            "contrast_on_dark": bd.contrast_on_dark,
                            "contrast_on_light": bd.contrast_on_light,
                        }),
                    ));
                }
                None => send_response(RpcResponse::err(
                    ctx.req_id,
                    "failed to sample pixel from WebKit Cairo snapshot",
                )),
            }
        }
        SnapshotOutput::EyedropperBuffer => {
            let buf = unsafe { read_cairo_surface_rgb_buffer(&ctx.api, surface) };
            let mut preview_png: Vec<u8> = Vec::with_capacity(64 * 1024);
            let png_status = unsafe {
                (ctx.api.cairo_surface_write_to_png_stream)(
                    surface,
                    cairo_vec_writer,
                    (&mut preview_png as *mut Vec<u8>) as *mut c_void,
                )
            };
            unsafe { (ctx.api.cairo_surface_destroy)(surface) };
            let data_uri = match png_status == CAIRO_STATUS_SUCCESS && !preview_png.is_empty() {
                true => Some(format!(
                    "data:image/png;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(&preview_png)
                )),
                false => None,
            };
            if let Some(buf) = buf {
                ENGINE.with(|cell| {
                    let Ok(mut borrow) = cell.try_borrow_mut() else {
                        return;
                    };
                    let Some(state) = borrow.as_mut() else {
                        return;
                    };
                    if !state.eyedropper_active {
                        return;
                    }
                    state.eyedropper_snapshot = Some(buf);
                    if let Some(av) = state.active_view() {
                        let body = format!(
                            "return await {};",
                            build_eyedropper_promise_js(
                                data_uri.as_deref(),
                                &state.theme.bg,
                                &state.theme.surface,
                                &state.theme.border,
                                &state.theme.text,
                                &state.theme.muted,
                                &state.theme.accent,
                            )
                        );
                        run_devtools_probe_async(
                            state.api,
                            av,
                            &body,
                            DevToolsProbeKind::EyedropperPick,
                        );
                    }
                });
            } else {
                ENGINE.with(|cell| {
                    if let Ok(mut borrow) = cell.try_borrow_mut()
                        && let Some(state) = borrow.as_mut()
                    {
                        state.eyedropper_active = false;
                        state.sync_devtools_tool_state();
                    }
                });
            }
        }
    }
}

enum IncomingEvent {
    Rpc(RpcRequest),
    Eof,
}

extern "C" fn on_idle_dispatch(user_data: *mut c_void) -> GBoolean {
    let event_ptr = user_data as *mut IncomingEvent;
    let deferred = ENGINE.with(|cell| match cell.try_borrow_mut() {
        Ok(mut borrow) => {
            let event = unsafe { *Box::from_raw(event_ptr) };
            if let Some(state) = borrow.as_mut() {
                match event {
                    IncomingEvent::Eof => {
                        unsafe { (state.api.gtk_main_quit)() };
                    }
                    IncomingEvent::Rpc(req) => handle_rpc(state, req),
                }
            }
            false
        }
        // Re-entered via nested `gtk_main_iteration_do` while `ENGINE` is already borrowed;
        // leave the idle source scheduled so GLib re-dispatches once the outer borrow drops.
        Err(_) => true,
    });
    match deferred {
        true => G_SOURCE_CONTINUE,
        false => G_SOURCE_REMOVE,
    }
}

fn handle_rpc(state: &mut EngineState, req: RpcRequest) {
    let id = req.id;
    let params = req.params;
    match req.method.as_str() {
        "list_tabs" => {
            let tabs = state.list_tabs();
            send_response(RpcResponse::ok(id, json!({ "tabs": tabs })));
        }
        "open_tab" | "open_isolated_tab" => {
            let url = params
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("about:blank");
            let timeout = params
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(25);
            let isolated = req.method == "open_isolated_tab"
                || params
                    .get("isolated")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
            let idx = state.create_tab(None, isolated);
            let tab_id = state.tabs[idx].id.clone();
            let view = state.tabs[idx].view;
            let actually_isolated = state.tabs[idx].isolated;
            if let Some(orig) = extract_http_origin(url) {
                state.tabs[idx].last_origin = orig;
            }
            attach_load_waiter(
                state.api,
                id,
                view,
                timeout,
                Some(tab_id),
                Some(idx),
                actually_isolated,
                true,
            );
            let c_url = WebKitApi::cstring(url);
            unsafe { (state.api.webkit_web_view_load_uri)(view, c_url.as_ptr()) };
        }
        "switch_tab" => {
            let tab_ref = params.get("tab").and_then(Value::as_str).unwrap_or("").trim();
            let found = if let Ok(idx) = tab_ref.parse::<usize>() {
                (idx < state.tabs.len()).then_some(idx)
            } else {
                state.tabs.iter().enumerate().find_map(|(i, t)| {
                    let (u, _) = state.tab_effective_url_and_title(t);
                    (t.id == tab_ref || u.contains(tab_ref)).then_some(i)
                })
            };
            match found {
                Some(idx) => {
                    state.active_idx = idx;
                    unsafe {
                        (state.api.gtk_notebook_set_current_page)(state.notebook, idx as c_int);
                    }
                    state.wake_tab_if_sleeping(idx);
                    state.sync_active_header();
                    if let Some(view) = state.active_view() {
                        apply_webkit_focus_state(&state.api, state.window, view, true);
                    }
                    let tabs = state.list_tabs();
                    if let Some(tab) = tabs.into_iter().nth(idx) {
                        send_response(RpcResponse::ok(id, json!({ "tab": tab })));
                    } else {
                        send_response(RpcResponse::err(id, "tab index out of bounds"));
                    }
                }
                None => send_response(RpcResponse::err(id, format!("tab `{tab_ref}` not found"))),
            }
        }
        "close_tab" => {
            let tab_ref = params
                .get("tab")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let target_idx = match tab_ref {
                Some(r) => {
                    if let Ok(idx) = r.parse::<usize>() {
                        (idx < state.tabs.len()).then_some(idx)
                    } else {
                        state.tabs.iter().position(|t| t.id == r)
                    }
                }
                None => (!state.tabs.is_empty()).then_some(state.active_idx),
            };
            let Some(idx) = target_idx else {
                send_response(RpcResponse::err(id, "target tab not found"));
                return;
            };
            if state.tabs.len() <= 1 {
                state.wake_tab_if_sleeping(0);
                if let Some(view) = state.active_view() {
                    state.tabs[0].last_origin.clear();
                    let blank = WebKitApi::cstring("about:blank");
                    unsafe { (state.api.webkit_web_view_load_uri)(view, blank.as_ptr()) };
                }
                state.clear_web_caches();
                state.sync_active_header();
                send_response(RpcResponse::ok(id, json!({ "tabs": state.list_tabs() })));
                return;
            }
            state.close_tab_at_index(idx);
            state.sync_tab_bar_visibility();
            state.sync_active_header();
            send_response(RpcResponse::ok(id, json!({ "tabs": state.list_tabs() })));
        }
        "set_window_mode" => {
            let target_gui = params.get("gui").and_then(Value::as_bool).unwrap_or(true);
            let steal_focus = params
                .get("steal_focus")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mute_audio = params.get("mute_audio").and_then(Value::as_bool);
            let reparented = state.reparent_window_mode(target_gui, steal_focus, mute_audio);
            send_response(RpcResponse::ok(
                id,
                json!({
                    "ok": state.gui == target_gui,
                    "gui": state.gui,
                    "reparented": reparented,
                }),
            ));
        }
        "navigate" => {
            let url = params
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("about:blank");
            let timeout = params
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(25);
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            // Cross-origin memory governor (headless RAM diet): keep GUI HTTP/memory caches warm
            // across normal browsing so repeat visits & assets stay instant.
            if let Some(next_origin) = extract_http_origin(url) {
                if !state.gui {
                    let prev_origin = state
                        .tabs
                        .get(state.active_idx)
                        .map(|t| t.last_origin.as_str())
                        .unwrap_or("");
                    if !prev_origin.is_empty() && prev_origin != next_origin {
                        state.clear_web_caches();
                        let pss_mb = measure_self_tree_pss_mb();
                        if pss_mb > ZBROWSER_WEBKIT_CROSS_ORIGIN_RECYCLE_PSS_MB
                            && let Some(term_fn) = state.api.webkit_web_view_terminate_web_process
                        {
                            unsafe { term_fn(view) };
                        }
                    }
                }
                if let Some(tab) = state.tabs.get_mut(state.active_idx) {
                    tab.last_origin = next_origin;
                    tab.main_frame_committed = false;
                }
            }
            state.prefetch_dns_for_url(url);
            attach_load_waiter(state.api, id, view, timeout, None, None, false, true);
            let c_url = WebKitApi::cstring(url);
            unsafe { (state.api.webkit_web_view_load_uri)(view, c_url.as_ptr()) };
        }
        "history_delta" => {
            let delta = params.get("delta").and_then(Value::as_i64).unwrap_or(0);
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            if delta < 0 {
                let can = unsafe { (state.api.webkit_web_view_can_go_back)(view) != 0 };
                if !can {
                    send_response(RpcResponse::err(id, "no previous history entry"));
                    return;
                }
                attach_load_waiter(state.api, id, view, 15, None, None, false, true);
                unsafe { (state.api.webkit_web_view_go_back)(view) };
            } else if delta > 0 {
                let can = unsafe { (state.api.webkit_web_view_can_go_forward)(view) != 0 };
                if !can {
                    send_response(RpcResponse::err(id, "no forward history entry"));
                    return;
                }
                attach_load_waiter(state.api, id, view, 15, None, None, false, true);
                unsafe { (state.api.webkit_web_view_go_forward)(view) };
            } else {
                let (url, title) = state.tab_url_and_title(view);
                send_response(RpcResponse::ok(id, json!({ "url": url, "title": title })));
            }
        }
        "reload" => {
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            attach_load_waiter(state.api, id, view, 20, None, None, false, true);
            unsafe { (state.api.webkit_web_view_reload)(view) };
        }
        "wait_settle_and_url" => {
            let timeout = params
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(15);
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            let loading = unsafe { (state.api.webkit_web_view_is_loading)(view) != 0 };
            if loading {
                attach_load_waiter(state.api, id, view, timeout, None, None, false, false);
            } else {
                let holds_view_ref = if let Some(g_ref) = state.api.g_object_ref {
                    unsafe {
                        let _ = g_ref(view);
                    }
                    true
                } else {
                    false
                };
                let waiter = Rc::new(RefCell::new(NavWaiter {
                    api: state.api,
                    req_id: id,
                    view,
                    holds_view_ref,
                    tab_id: None,
                    tab_index: None,
                    isolated: false,
                    timeout_secs: timeout,
                    redirect_retries: 0,
                    require_started: false,
                    saw_started: true,
                    timed_out: true,
                    changed_hid: 0,
                    failed_hid: 0,
                    timeout_sid: 0,
                    commit_settle_sid: 0,
                    commit_rechecks: 0,
                    done: false,
                }));
                NavWaiter::finish_with_settle(waiter);
            }
        }
        "set_viewport" => {
            let width = params.get("width").and_then(Value::as_i64).unwrap_or(1280) as c_int;
            let height = params.get("height").and_then(Value::as_i64).unwrap_or(840) as c_int;
            state.viewport_width = width.max(320);
            state.viewport_height = height.max(320);
            unsafe {
                // GTK3 shrink algorithm: clear rigid minimum size requests (`-1, -1`) first so
                // `GtkOffscreenWindow` and `GtkWindow` can shrink below prior widths (e.g. 1280 -> 390).
                if let Some(set_req) = state.api.gtk_widget_set_size_request {
                    set_req(state.window, -1, -1);
                    set_req(state.notebook, -1, -1);
                    for tab in &state.tabs {
                        if !tab.view.is_null() {
                            set_req(tab.view, -1, -1);
                        }
                    }
                    set_req(state.notebook, state.viewport_width, state.viewport_height);
                    for tab in &state.tabs {
                        if !tab.view.is_null() {
                            set_req(tab.view, state.viewport_width, state.viewport_height);
                        }
                    }
                    if !state.gui {
                        set_req(state.window, state.viewport_width, state.viewport_height);
                    }
                }
                (state.api.gtk_window_set_default_size)(
                    state.window,
                    state.viewport_width,
                    state.viewport_height,
                );
                (state.api.gtk_window_resize)(
                    state.window,
                    state.viewport_width,
                    state.viewport_height,
                );
                if let Some(q_resize) = state.api.gtk_widget_queue_resize {
                    q_resize(state.window);
                    q_resize(state.notebook);
                }
                if let Some(iter_do) = state.api.gtk_main_iteration_do {
                    for _ in 0..16 {
                        if iter_do(0) == 0 {
                            break;
                        }
                    }
                }
            }
            send_response(RpcResponse::ok(
                id,
                json!({ "width": state.viewport_width, "height": state.viewport_height }),
            ));
        }
        "set_resource_policy" => {
            let raw = params
                .get("policy")
                .and_then(Value::as_str)
                .unwrap_or("agent_default");
            let norm = raw.trim().to_ascii_lowercase();
            let (full_override, block_imgs) = match norm.as_str() {
                "full_render" | "full" => (true, false),
                "text_only" | "text" => (false, true),
                _ => (false, state.block_images),
            };
            state.full_render_override = full_override;
            let effective_rich = state.gui || state.full_render_override;
            let preset = find_memory_saver_preset(&state.memory_saver_mode);
            apply_webkit_settings(
                &state.api,
                state.settings,
                effective_rich,
                state.webgl,
                state.disable_gpu,
                block_imgs,
                state.bfcache_enabled && preset.enable_bfcache,
            );
            unsafe {
                let cm = match effective_rich {
                    true => WEBKIT_CACHE_MODEL_WEB_BROWSER,
                    false => WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER,
                };
                (state.api.webkit_web_context_set_cache_model)(state.web_context, cm);
            }
            state.sync_headless_asset_filter();
            send_response(RpcResponse::ok(
                id,
                json!({
                    "ok": true,
                    "policy": norm,
                    "full_render_override": state.full_render_override
                }),
            ));
        }
        "set_user_agent" => {
            let ua = params.get("user_agent").and_then(Value::as_str).unwrap_or("");
            if let Some(set_ua) = state.api.webkit_settings_set_user_agent {
                let effective = match ua.trim().is_empty() {
                    true => ZBROWSER_WEBKIT_DEFAULT_USER_AGENT,
                    false => ua.trim(),
                };
                let c = WebKitApi::cstring(effective);
                unsafe { set_ua(state.settings, c.as_ptr()) };
            }
            send_response(RpcResponse::ok(id, json!({ "user_agent": ua })));
        }
        "set_theme" => {
            if let Ok(theme) = serde_json::from_value::<BrowserThemeColors>(params) {
                state.apply_live_theme(theme);
                send_response(RpcResponse::ok(id, json!({ "ok": true })));
            } else {
                send_response(RpcResponse::err(id, "invalid theme payload"));
            }
        }
        "set_overlay" => {
            if let Ok(cfg_json) = serde_json::to_string(&params) {
                state.ensure_full_agent_bridge();
                state.overlay_config_json = Some(cfg_json.clone());
                if state.gui
                    && let Some(view) = state.active_view()
                {
                    let expr = format!(
                        "window.__zbrowser && window.__zbrowser.configureOverlay && window.__zbrowser.configureOverlay({cfg_json})"
                    );
                    fire_and_forget_agent_js(state.api, view, &expr, true);
                }
                send_response(RpcResponse::ok(id, json!({ "ok": true })));
            } else {
                send_response(RpcResponse::err(id, "invalid overlay payload"));
            }
        }
        "devtools" => {
            let op = params
                .get("op")
                .and_then(Value::as_str)
                .unwrap_or("toggle")
                .trim()
                .to_ascii_lowercase();
            let desired = match op.as_str() {
                "open" | "show" | "on" => Some(true),
                "close" | "hide" | "off" => Some(false),
                _ => None,
            };
            let open = state.toggle_devtools(desired);
            send_response(RpcResponse::ok(id, json!({ "open": open })));
        }
        "eval_bridge" => {
            let expr = params.get("expr").and_then(Value::as_str).unwrap_or("null");
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            let needs_agent_bridge = expr_requires_full_agent_bridge(expr);
            if needs_agent_bridge {
                state.ensure_full_agent_bridge();
            }
            eval_async_js(state.api, id, view, expr, needs_agent_bridge);
        }
        "mouse_move" => {
            let x = params.get("x").and_then(Value::as_f64).unwrap_or(0.0);
            let y = params.get("y").and_then(Value::as_f64).unwrap_or(0.0);
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            let native = synthesize_gdk_motion(&state.api, view, x, y, 0);
            send_response(RpcResponse::ok(
                id,
                json!({ "ok": true, "native": native, "x": x, "y": y }),
            ));
        }
        "mouse_click" => {
            let x = params.get("x").and_then(Value::as_f64).unwrap_or(0.0);
            let y = params.get("y").and_then(Value::as_f64).unwrap_or(0.0);
            let button = params.get("button").and_then(Value::as_str).unwrap_or("left");
            let click_count = params.get("click_count").and_then(Value::as_u64).unwrap_or(1) as u8;
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            let native =
                synthesize_gdk_click(&state.api, state.window, view, x, y, button, click_count);
            send_response(RpcResponse::ok(
                id,
                json!({ "ok": true, "native": native, "x": x, "y": y }),
            ));
        }
        "drag_drop" => {
            let x1 = params.get("x1").and_then(Value::as_f64).unwrap_or(0.0);
            let y1 = params.get("y1").and_then(Value::as_f64).unwrap_or(0.0);
            let x2 = params.get("x2").and_then(Value::as_f64).unwrap_or(0.0);
            let y2 = params.get("y2").and_then(Value::as_f64).unwrap_or(0.0);
            let steps = params.get("steps").and_then(Value::as_u64).unwrap_or(8) as u8;
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            let native =
                synthesize_gdk_drag(&state.api, state.window, view, x1, y1, x2, y2, steps);
            send_response(RpcResponse::ok(id, json!({ "ok": true, "native": native })));
        }
        "dispatch_key" => {
            let key = params.get("key").and_then(Value::as_str).unwrap_or("Enter");
            let modifiers = params.get("modifiers").and_then(Value::as_u64).unwrap_or(0) as u8;
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            let prev_url = state.tab_url_and_title(view).0;
            let native_ok = synthesize_gdk_key(&state.api, state.window, view, key, modifiers);
            if native_ok {
                if key.eq_ignore_ascii_case("enter") || key.eq_ignore_ascii_case("return") {
                    struct EnterFallbackCtx {
                        api: WebKitApi,
                        req_id: u64,
                        view: *mut c_void,
                        holds_view_ref: bool,
                        prev_url: String,
                        modifiers: u8,
                    }
                    impl Drop for EnterFallbackCtx {
                        fn drop(&mut self) {
                            if self.holds_view_ref && !self.view.is_null() {
                                unsafe { (self.api.g_object_unref)(self.view) };
                                self.holds_view_ref = false;
                                self.view = ptr::null_mut();
                            }
                        }
                    }
                    extern "C" fn destroy_enter_fallback_ctx(data: *mut c_void) {
                        if !data.is_null() {
                            let _ = unsafe { Box::from_raw(data as *mut EnterFallbackCtx) };
                        }
                    }
                    extern "C" fn on_enter_check(user_data: *mut c_void) -> GBoolean {
                        // Borrow only; GLib invokes `destroy_enter_fallback_ctx` on removal.
                        let ctx = unsafe { &*(user_data as *const EnterFallbackCtx) };
                        let tab_alive = ENGINE.with(|cell| {
                            cell.try_borrow()
                                .ok()
                                .and_then(|b| {
                                    b.as_ref()
                                        .map(|st| st.tabs.iter().any(|t| t.view == ctx.view))
                                })
                                .unwrap_or(false)
                        });
                        if !tab_alive {
                            send_response(RpcResponse::err(ctx.req_id, "tab closed"));
                            return G_SOURCE_REMOVE;
                        }
                        let loading =
                            unsafe { (ctx.api.webkit_web_view_is_loading)(ctx.view) != 0 };
                        let cur_url = unsafe {
                            WebKitApi::cstr_to_string((ctx.api.webkit_web_view_get_uri)(ctx.view))
                        };
                        if loading || (!cur_url.is_empty() && cur_url != ctx.prev_url) {
                            send_response(RpcResponse::ok(
                                ctx.req_id,
                                json!({ "ok": true, "native": true }),
                            ));
                        } else {
                            let js = build_key_dispatch_js("Enter", ctx.modifiers);
                            eval_async_js(ctx.api, ctx.req_id, ctx.view, &js, false);
                        }
                        G_SOURCE_REMOVE
                    }
                    let holds_view_ref = if let Some(g_ref) = state.api.g_object_ref {
                        unsafe {
                            let _ = g_ref(view);
                        }
                        true
                    } else {
                        false
                    };
                    let ctx = Box::new(EnterFallbackCtx {
                        api: state.api,
                        req_id: id,
                        view,
                        holds_view_ref,
                        prev_url,
                        modifiers,
                    });
                    unsafe {
                        (state.api.g_timeout_add_full)(
                            G_PRIORITY_DEFAULT,
                            50,
                            on_enter_check,
                            Box::into_raw(ctx) as *mut c_void,
                            Some(destroy_enter_fallback_ctx),
                        );
                    }
                } else {
                    send_response(RpcResponse::ok(id, json!({ "ok": true, "native": true })));
                }
            } else {
                let js = build_key_dispatch_js(key, modifiers);
                eval_async_js(state.api, id, view, &js, false);
            }
        }
        "pending_dialog" => {
            let payload = match state.pending_dialog.as_ref() {
                Some(d) => json!({
                    "dialog": {
                        "dialog_type": d.dialog_type,
                        "message": d.message,
                        "url": d.url,
                    }
                }),
                None => json!({ "dialog": Value::Null }),
            };
            send_response(RpcResponse::ok(id, payload));
        }
        "handle_dialog" => {
            let accept = params.get("accept").and_then(Value::as_bool).unwrap_or(true);
            let prompt_text = params.get("prompt_text").and_then(Value::as_str);
            let Some(dlg) = state.pending_dialog.take() else {
                // Also propagate default policy into the non-blocking in-page JS dialog trap.
                if let Some(view) = state.active_view() {
                    let pt = match prompt_text {
                        Some(s) => serde_json::to_string(s).unwrap_or_else(|_| "null".into()),
                        None => "null".into(),
                    };
                    fire_and_forget_agent_js(
                        state.api,
                        view,
                        &format!(
                            "window.__zbrowser && window.__zbrowser.configureDialog && window.__zbrowser.configureDialog({accept}, {pt})"
                        ),
                        false,
                    );
                }
                send_response(RpcResponse::ok(
                    id,
                    json!({ "handled": true, "configured_in_page_trap": true }),
                ));
                return;
            };
            unsafe {
                if dlg.dialog_type == "confirm" || dlg.dialog_type == "beforeunload" {
                    if let Some(f) = state.api.webkit_script_dialog_confirm_set_confirmed {
                        f(dlg.ptr, i32::from(accept));
                    }
                } else if dlg.dialog_type == "prompt" {
                    if accept {
                        if let Some(f) = state.api.webkit_script_dialog_prompt_set_text {
                            let c = WebKitApi::cstring(prompt_text.unwrap_or(""));
                            f(dlg.ptr, c.as_ptr());
                        }
                    } else if let Some(f) = state.api.webkit_script_dialog_prompt_set_text {
                        f(dlg.ptr, ptr::null());
                    }
                }
                if let Some(close_fn) = state.api.webkit_script_dialog_close {
                    close_fn(dlg.ptr);
                }
                if let Some(unref_fn) = state.api.webkit_script_dialog_unref {
                    unref_fn(dlg.ptr);
                }
            }
            send_response(RpcResponse::ok(id, json!({ "handled": true })));
        }
        "list_cookies" => {
            let cm = state.active_cookie_manager();
            let target_url = params
                .get("url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .or_else(|| state.active_http_url());
            crate::cookies::list_cookies_async(
                state.api,
                cm,
                id,
                target_url.as_deref(),
                send_response,
            );
        }
        "set_cookies" => {
            let cm = state.active_cookie_manager();
            let raw_cookies = params
                .get("cookies")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let default_host = params
                .get("url")
                .and_then(Value::as_str)
                .and_then(crate::cookies::extract_http_host)
                .or_else(|| {
                    state
                        .active_http_url()
                        .as_deref()
                        .and_then(crate::cookies::extract_http_host)
                });
            crate::cookies::set_cookies_async(
                state.api,
                cm,
                id,
                raw_cookies,
                default_host,
                send_response,
            );
        }
        "clear_cookies" => {
            let cm = state.active_cookie_manager();
            let target_url = params
                .get("url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .or_else(|| state.active_http_url());
            crate::cookies::clear_cookies_async(
                state.api,
                cm,
                id,
                target_url.as_deref(),
                send_response,
            );
        }
        "list_downloads" => {
            let items: Vec<Value> = state
                .downloads
                .iter()
                .map(|d| {
                    json!({
                        "guid": d.id,
                        "url": d.url,
                        "filename": d.filename,
                        "saved_path": d.saved_path,
                        "received_bytes": d.received_bytes,
                        "total_bytes": d.received_bytes,
                        "state": d.state,
                    })
                })
                .collect();
            send_response(RpcResponse::ok(id, json!({ "downloads": items })));
        }
        "capture_png" => {
            let full_page = params
                .get("full_page")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let auto_scroll = params
                .get("auto_scroll")
                .and_then(Value::as_bool)
                .unwrap_or(full_page);
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            if full_page && auto_scroll {
                let body = format!(
                    "return await {};",
                    build_fullpage_autoscroll_prep_js(0, 0, 0)
                );
                run_devtools_probe_async(
                    state.api,
                    view,
                    &body,
                    DevToolsProbeKind::FullPageScrollPrep {
                        req_id: Some(id),
                        downloads_dir: None,
                    },
                );
                return;
            }
            let region = match full_page {
                true => WEBKIT_SNAPSHOT_REGION_FULL_DOCUMENT,
                false => WEBKIT_SNAPSHOT_REGION_VISIBLE,
            };
            let ctx = Box::new(SnapshotContext {
                api: state.api,
                req_id: id,
                format: SnapshotOutput::Png,
                width: state.viewport_width,
                height: state.viewport_height,
                restore_autoscroll: false,
            });
            unsafe {
                (state.api.webkit_web_view_get_snapshot)(
                    view,
                    region,
                    WEBKIT_SNAPSHOT_OPTIONS_NONE,
                    ptr::null_mut(),
                    on_snapshot_finished,
                    Box::into_raw(ctx) as *mut c_void,
                );
            }
        }
        "print_pdf" => {
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active WebKit view"));
                return;
            };
            let ctx = Box::new(SnapshotContext {
                api: state.api,
                req_id: id,
                format: SnapshotOutput::Pdf,
                width: state.viewport_width,
                height: state.viewport_height,
                restore_autoscroll: false,
            });
            unsafe {
                (state.api.webkit_web_view_get_snapshot)(
                    view,
                    WEBKIT_SNAPSHOT_REGION_FULL_DOCUMENT,
                    WEBKIT_SNAPSHOT_OPTIONS_NONE,
                    ptr::null_mut(),
                    on_snapshot_finished,
                    Box::into_raw(ctx) as *mut c_void,
                );
            }
        }
        "suspend_tab" => {
            let tab_ref = params.get("tab").and_then(Value::as_str).unwrap_or("").trim();
            let target_idx = if let Ok(idx) = tab_ref.parse::<usize>() {
                (idx < state.tabs.len()).then_some(idx)
            } else {
                state.tabs.iter().position(|t| t.id == tab_ref)
            };
            let suspended = match target_idx {
                Some(idx) if idx != state.active_idx => {
                    if state.sleep_tab_at_index(idx) {
                        state.clear_web_caches();
                        state.last_sidebar_key.clear();
                        state.sync_sidebar_tabs_ui();
                        true
                    } else if !state.tabs[idx].view.is_null() {
                        let view = state.tabs[idx].view;
                        state.tabs[idx].last_origin.clear();
                        let blank = WebKitApi::cstring("about:blank");
                        unsafe {
                            (state.api.webkit_web_view_load_uri)(view, blank.as_ptr());
                            if let Some(term_fn) = state.api.webkit_web_view_terminate_web_process {
                                term_fn(view);
                            }
                        }
                        state.clear_web_caches();
                        true
                    } else {
                        true
                    }
                }
                _ => false,
            };
            send_response(RpcResponse::ok(id, json!({ "suspended": suspended })));
        }
        "trim_memory" => {
            let before = measure_self_tree_pss_mb();
            let reaped_aux = state.reap_idle_aux_views(true);
            for tab in &state.tabs {
                if tab.view.is_null() {
                    continue;
                }
                fire_and_forget_js(
                    state.api,
                    tab.view,
                    "((zb) => zb && zb.trimMediaAndCaches && zb.trimMediaAndCaches())(window.__zbrowser || window.__zbrowser_core)",
                );
            }
            state.clear_web_caches();
            let after = measure_self_tree_pss_mb();
            send_response(RpcResponse::ok(
                id,
                json!({
                    "before_pss_mb": before,
                    "after_pss_mb": after,
                    "reaped_aux_views": reaped_aux,
                }),
            ));
        }
        "ping" => {
            send_response(RpcResponse::ok(
                id,
                json!({
                    "ok": true,
                    "pid": std::process::id(),
                    "backend": zenko_browser_core::ZBROWSER_BACKEND_ID_WEBKIT,
                    "gui": state.gui,
                    "standalone": state.standalone,
                    "tab_count": state.tabs.len(),
                }),
            ));
        }
        "focus_window" => {
            if state.gui
                && let Some(present) = state.api.gtk_window_present
            {
                unsafe { present(state.window) };
            }
            send_response(RpcResponse::ok(id, json!({ "focused": state.gui })));
        }
        "open_url" => {
            let raw = params
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let resolved = if raw.is_empty() || raw.eq_ignore_ascii_case(ZBROWSER_START_PAGE_URI) {
                None
            } else {
                normalize_human_url_input_with_bangs(raw, &state.search_engine, &state.custom_bangs)
                    .or_else(|| Some(raw.to_string()))
            };
            let idx = match resolved.as_deref() {
                Some(u) => state.create_tab(Some(u), false),
                None => {
                    let i = state.create_tab(None, false);
                    state.load_start_page_on_active();
                    i
                }
            };
            let tab_id = state.tabs.get(idx).map(|t| t.id.clone()).unwrap_or_default();
            if state.gui
                && let Some(present) = state.api.gtk_window_present
            {
                unsafe { present(state.window) };
            }
            send_response(RpcResponse::ok(
                id,
                json!({
                    "ok": true,
                    "tab_id": tab_id,
                    "url": resolved.unwrap_or_else(|| ZBROWSER_START_PAGE_URI.to_string()),
                }),
            ));
        }
        "security_status" => {
            send_response(RpcResponse::ok(id, state.build_security_status_json()));
        }
        "detect_tech" => {
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active tab"));
                return;
            };
            let body = format!("return ({WEB_STUDIO_TECH_PROBE_JS});");
            run_devtools_probe_async(
                state.api,
                view,
                &body,
                DevToolsProbeKind::RpcStudio {
                    req_id: id,
                    kind: RpcStudioKind::Tech,
                },
            );
        }
        "seo_audit" => {
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active tab"));
                return;
            };
            let body = format!("return ({WEB_STUDIO_SEO_PROBE_JS});");
            run_devtools_probe_async(
                state.api,
                view,
                &body,
                DevToolsProbeKind::RpcStudio {
                    req_id: id,
                    kind: RpcStudioKind::Seo,
                },
            );
        }
        "extract_palette" => {
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active tab"));
                return;
            };
            let body = format!("return ({WEB_STUDIO_PALETTE_PROBE_JS});");
            run_devtools_probe_async(
                state.api,
                view,
                &body,
                DevToolsProbeKind::RpcStudio {
                    req_id: id,
                    kind: RpcStudioKind::Palette,
                },
            );
        }
        "extract_assets" => {
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active tab"));
                return;
            };
            let format_filter = params
                .get("format")
                .and_then(Value::as_str)
                .map(str::to_string);
            let min_width = params
                .get("min_width")
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32;
            let body = format!("return ({WEB_STUDIO_ASSETS_PROBE_JS});");
            run_devtools_probe_async(
                state.api,
                view,
                &body,
                DevToolsProbeKind::RpcStudio {
                    req_id: id,
                    kind: RpcStudioKind::Assets {
                        format_filter,
                        min_width,
                    },
                },
            );
        }
        "inspect_typography" => {
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active tab"));
                return;
            };
            let selector = params.get("selector").and_then(Value::as_str);
            let x = params.get("x").and_then(Value::as_f64);
            let y = params.get("y").and_then(Value::as_f64);
            let body = format!("return ({});", build_typography_probe_js(selector, x, y));
            run_devtools_probe_async(
                state.api,
                view,
                &body,
                DevToolsProbeKind::RpcStudio {
                    req_id: id,
                    kind: RpcStudioKind::Typography,
                },
            );
        }
        "audit_a11y" => {
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active tab"));
                return;
            };
            let body = format!("return ({WEB_STUDIO_A11Y_PROBE_JS});");
            run_devtools_probe_async(
                state.api,
                view,
                &body,
                DevToolsProbeKind::RpcStudio {
                    req_id: id,
                    kind: RpcStudioKind::A11y,
                },
            );
        }
        "seo_audit_pro" => {
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active tab"));
                return;
            };
            let body = format!(
                "return ({{ base: ({WEB_STUDIO_SEO_PROBE_JS}), pro: ({WEB_STUDIO_SEO_PRO_PROBE_JS}) }});"
            );
            run_devtools_probe_async(
                state.api,
                view,
                &body,
                DevToolsProbeKind::RpcStudio {
                    req_id: id,
                    kind: RpcStudioKind::SeoPro,
                },
            );
        }
        "detect_tech_v2" => {
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active tab"));
                return;
            };
            let body = format!(
                "return ({{ dom: ({WEB_STUDIO_TECH_PROBE_JS}), cookies: (document.cookie||'').split(';').map(function(s){{return s.split('=')[0].trim();}}).filter(Boolean) }});"
            );
            run_devtools_probe_async(
                state.api,
                view,
                &body,
                DevToolsProbeKind::RpcStudio {
                    req_id: id,
                    kind: RpcStudioKind::TechV2,
                },
            );
        }
        "trace_redirects" => {
            let url = params
                .get("url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or_else(|| {
                    state
                        .tabs
                        .get(state.active_idx)
                        .map(|t| state.tab_effective_url_and_title(t).0)
                        .unwrap_or_default()
                });
            let idle_fn = state.api.g_idle_add;
            std::thread::spawn(move || {
                let rep = trace_redirect_chain_desktop(&url, true);
                let val = serde_json::to_value(rep).unwrap_or(Value::Null);
                let ptr = Box::into_raw(Box::new((id, val))) as *mut c_void;
                unsafe { (idle_fn)(on_rpc_async_result_idle, ptr) };
            });
        }
        "inspect_json" => {
            let jsonpath = params
                .get("jsonpath")
                .and_then(Value::as_str)
                .map(String::from);
            if let Some(raw) = params.get("raw").and_then(Value::as_str) {
                let out = build_json_studio_payload(raw, jsonpath.as_deref(), false, &state.theme);
                send_response(RpcResponse::ok(id, out));
                return;
            }
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active tab"));
                return;
            };
            let body = format!("return ({WEB_STUDIO_JSON_PAGE_PROBE_JS});");
            run_devtools_probe_async(
                state.api,
                view,
                &body,
                DevToolsProbeKind::RpcStudio {
                    req_id: id,
                    kind: RpcStudioKind::Json { jsonpath },
                },
            );
        }
        "diff_json" => {
            let left = params.get("left").cloned().unwrap_or(Value::Null);
            let right = params.get("right").cloned().unwrap_or(Value::Null);
            let diffs = diff_json(&left, &right);
            send_response(RpcResponse::ok(
                id,
                json!({ "diff_count": diffs.len(), "diffs": diffs }),
            ));
        }
        "audit_robots_txt" => {
            let url = params
                .get("url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or_else(|| {
                    state
                        .tabs
                        .get(state.active_idx)
                        .map(|t| state.tab_effective_url_and_title(t).0)
                        .unwrap_or_default()
                });
            let idle_fn = state.api.g_idle_add;
            std::thread::spawn(move || {
                let rep = fetch_robots_txt_desktop(&url, true);
                let val = serde_json::to_value(rep).unwrap_or(Value::Null);
                let ptr = Box::into_raw(Box::new((id, val))) as *mut c_void;
                unsafe { (idle_fn)(on_rpc_async_result_idle, ptr) };
            });
        }
        "check_broken_links" => {
            let links: Vec<String> = params
                .get("links")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                .unwrap_or_default();
            let idle_fn = state.api.g_idle_add;
            std::thread::spawn(move || {
                let val = check_page_links_desktop(&links, true);
                let ptr = Box::into_raw(Box::new((id, val))) as *mut c_void;
                unsafe { (idle_fn)(on_rpc_async_result_idle, ptr) };
            });
        }
        "canvas_tool" => {
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active tab"));
                return;
            };
            let action_str = params.get("action").and_then(Value::as_str).unwrap_or("");
            let Some(act) = CanvasToolAction::from_str_lossy(action_str) else {
                send_response(RpcResponse::err(id, "unknown canvas_tool action"));
                return;
            };
            let js = match act {
                CanvasToolAction::VisbugToggle => build_visbug_toolkit_js(
                    &state.theme.bg,
                    &state.theme.surface,
                    &state.theme.border,
                    &state.theme.text,
                    &state.theme.muted,
                    &state.theme.accent,
                ),
                other => build_webdev_action_js(other, &state.theme.accent),
            };
            let body = format!("return ({js});");
            run_devtools_probe_async(
                state.api,
                view,
                &body,
                DevToolsProbeKind::RpcStudio {
                    req_id: id,
                    kind: RpcStudioKind::RawValue,
                },
            );
        }
        "a11y_tab_order" => {
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active tab"));
                return;
            };
            let enable = params.get("enable").and_then(Value::as_bool).unwrap_or(true);
            let body = format!(
                "return ({});",
                build_a11y_tab_order_overlay_js(enable, &state.theme.accent)
            );
            run_devtools_probe_async(
                state.api,
                view,
                &body,
                DevToolsProbeKind::RpcStudio {
                    req_id: id,
                    kind: RpcStudioKind::RawValue,
                },
            );
        }
        "vision_simulator" => {
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active tab"));
                return;
            };
            let mode = params
                .get("mode")
                .and_then(Value::as_str)
                .unwrap_or("none");
            let body = format!("return ({});", build_vision_simulator_js(mode));
            run_devtools_probe_async(
                state.api,
                view,
                &body,
                DevToolsProbeKind::RpcStudio {
                    req_id: id,
                    kind: RpcStudioKind::RawValue,
                },
            );
        }
        "pick_color" => {
            let Some(view) = state.active_view() else {
                send_response(RpcResponse::err(id, "no active tab"));
                return;
            };
            let x = params.get("x").and_then(Value::as_f64).unwrap_or(0.0);
            let y = params.get("y").and_then(Value::as_f64).unwrap_or(0.0);
            let ctx = Box::new(SnapshotContext {
                api: state.api,
                req_id: id,
                format: SnapshotOutput::PickColorRpc { x, y },
                width: state.viewport_width,
                height: state.viewport_height,
                restore_autoscroll: false,
            });
            unsafe {
                (state.api.webkit_web_view_get_snapshot)(
                    view,
                    WEBKIT_SNAPSHOT_REGION_VISIBLE,
                    WEBKIT_SNAPSHOT_OPTIONS_NONE,
                    ptr::null_mut(),
                    on_snapshot_finished,
                    Box::into_raw(ctx) as *mut c_void,
                );
            }
        }
        "bulk_download_assets" => {
            let subfolder = params
                .get("subfolder")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let page_url = params.get("page_url").and_then(Value::as_str).unwrap_or("");
            let items = params
                .get("items")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let res = state.bulk_save_studio_assets(&items, subfolder, page_url);
            send_response(RpcResponse::ok(id, res));
        }
        "customize" => {
            let cfg_path = state.effective_config_path();
            match execute_customize_op(&state.data_dir, &cfg_path, &params) {
                Ok(effect) => {
                    let resp = effect.response.clone();
                    state.apply_customize_effect(effect);
                    send_response(RpcResponse::ok(id, resp));
                }
                Err(err) => send_response(RpcResponse::err(id, err)),
            }
        }
        "detach" => {
            state.overlay_config_json = None;
            if let Some(view) = state.active_view() {
                fire_and_forget_agent_js(
                    state.api,
                    view,
                    "if (window.__zbrowser) { window.__zbrowser.configureOverlay && window.__zbrowser.configureOverlay({active:false}); window.__zbrowser.hideBanner && window.__zbrowser.hideBanner(); }",
                    false,
                );
            }
            send_response(RpcResponse::ok(id, json!({ "detached": true })));
        }
        "shutdown" => {
            let force = params.get("force").and_then(Value::as_bool).unwrap_or(false);
            if state.standalone && crate::ipc::is_socket_request_id(id) && !force {
                state.overlay_config_json = None;
                if let Some(view) = state.active_view() {
                    fire_and_forget_agent_js(
                        state.api,
                        view,
                        "if (window.__zbrowser) { window.__zbrowser.configureOverlay && window.__zbrowser.configureOverlay({active:false}); window.__zbrowser.hideBanner && window.__zbrowser.hideBanner(); }",
                        false,
                    );
                }
                send_response(RpcResponse::ok(
                    id,
                    json!({ "shutdown": false, "detached": true }),
                ));
            } else {
                send_response(RpcResponse::ok(id, json!({ "shutdown": true })));
                unsafe { (state.api.gtk_main_quit)() };
            }
        }
        other => {
            send_response(RpcResponse::err(
                id,
                format!("unknown zenko-webkit RPC method `{other}`"),
            ));
        }
    }
}

extern "C" fn on_window_destroy(_widget: *mut c_void, user_data: *mut c_void) {
    let quit_fn: unsafe extern "C" fn() = unsafe { std::mem::transmute(user_data) };
    unsafe { quit_fn() };
}

/// Builds a stripped, low-RAM `WebKitSettings` instance for trusted internal drawer WebViews
/// (`devtools_view`, `palette_view`) disabling WebGL, Media/MSE/WebAudio, WebRTC, and BFCache.
unsafe fn create_internal_ui_webview_settings(api: &WebKitApi, hw_policy: c_int) -> *mut c_void {
    unsafe {
        let s = (api.webkit_settings_new)();
        if s.is_null() {
            return ptr::null_mut();
        }
        (api.webkit_settings_set_auto_load_images)(s, 1);
        if let Some(f) = api.webkit_settings_set_hardware_acceleration_policy {
            f(s, hw_policy);
        }
        if let Some(f) = api.webkit_settings_set_enable_page_cache {
            f(s, 0);
        }
        if let Some(f) = api.webkit_settings_set_enable_webgl {
            f(s, 0);
        }
        if let Some(f) = api.webkit_settings_set_enable_2d_canvas_acceleration {
            f(s, 0);
        }
        if let Some(f) = api.webkit_settings_set_enable_media {
            f(s, 0);
        }
        if let Some(f) = api.webkit_settings_set_enable_mediasource {
            f(s, 0);
        }
        if let Some(f) = api.webkit_settings_set_enable_media_capabilities {
            f(s, 0);
        }
        if let Some(f) = api.webkit_settings_set_enable_media_stream {
            f(s, 0);
        }
        if let Some(f) = api.webkit_settings_set_enable_webaudio {
            f(s, 0);
        }
        if let Some(f) = api.webkit_settings_set_enable_encrypted_media {
            f(s, 0);
        }
        if let Some(f) = api.webkit_settings_set_enable_webrtc {
            f(s, 0);
        }
        if let Some(f) = api.webkit_settings_set_enable_dns_prefetching {
            f(s, 0);
        }
        if let Some(f) = api.webkit_settings_set_javascript_can_open_windows_automatically {
            f(s, 0);
        }
        s
    }
}

/// Constructs a `WebKitMemoryPressureSettings` handle tuned to the active `MemorySaverPreset`
/// (GUI) or headless RAM diet. Caller owns the returned boxed pointer and must free it.
unsafe fn build_webkit_memory_pressure_settings(
    api: &WebKitApi,
    gui: bool,
    memory_saver_mode: &str,
) -> *mut c_void {
    let (Some(new_fn), Some(set_limit)) = (
        api.webkit_memory_pressure_settings_new,
        api.webkit_memory_pressure_settings_set_memory_limit,
    ) else {
        return ptr::null_mut();
    };
    unsafe {
        let mps = new_fn();
        if mps.is_null() {
            return ptr::null_mut();
        }
        let (limit_mb, conservative, strict, kill, poll_secs) = match gui {
            true => {
                let preset = find_memory_saver_preset(memory_saver_mode);
                (
                    preset.webkit_ram_limit_mb,
                    preset.conservative_threshold,
                    preset.strict_threshold,
                    preset.kill_threshold,
                    preset.poll_secs,
                )
            }
            false => (
                ZBROWSER_WEBKIT_RAM_LIMIT_MB,
                ZBROWSER_WEBKIT_RAM_CONSERVATIVE_HEADLESS,
                ZBROWSER_WEBKIT_RAM_STRICT_HEADLESS,
                0.0,
                ZBROWSER_WEBKIT_RAM_POLL_SECS_HEADLESS,
            ),
        };
        set_limit(mps, limit_mb);
        // WebKit asserts `conservative < strict` and `kill == 0.0 || kill > strict`,
        // so configure strict -> conservative -> kill in order.
        if let Some(set_strict) = api.webkit_memory_pressure_settings_set_strict_threshold {
            set_strict(mps, strict);
        }
        if let Some(set_cons) = api.webkit_memory_pressure_settings_set_conservative_threshold {
            set_cons(mps, conservative);
        }
        if let Some(set_kill) = api.webkit_memory_pressure_settings_set_kill_threshold {
            set_kill(mps, kill);
        }
        if let Some(set_poll) = api.webkit_memory_pressure_settings_set_poll_interval {
            set_poll(mps, poll_secs);
        }
        mps
    }
}

fn apply_webkit_memory_pressure_diet(api: &WebKitApi, gui: bool, memory_saver_mode: &str) {
    if let (Some(set_mgr), Some(free_fn)) = (
        api.webkit_website_data_manager_set_memory_pressure_settings,
        api.webkit_memory_pressure_settings_free,
    ) {
        unsafe {
            let mps = build_webkit_memory_pressure_settings(api, gui, memory_saver_mode);
            if !mps.is_null() {
                set_mgr(mps);
                free_fn(mps);
            }
        }
    }
}

/// Creates a `WebKitWebContext` bound to `wdm` AND attaches `"memory-pressure-settings"` so
/// every spawned `WebKitWebProcess` enforces the active `MemorySaverPreset` RAM ceiling,
/// conservative/strict cache eviction, JSC GC pressure handler, and runaway-tab kill guard.
unsafe fn create_web_context_with_memory_diet(
    api: &WebKitApi,
    wdm: *mut c_void,
    gui: bool,
    memory_saver_mode: &str,
) -> *mut c_void {
    unsafe {
        let mps = build_webkit_memory_pressure_settings(api, gui, memory_saver_mode);
        let ctx = if !mps.is_null()
            && let Some(get_type) = api.webkit_web_context_get_type
        {
            let k_wdm = WebKitApi::cstring("website-data-manager");
            let k_mps = WebKitApi::cstring("memory-pressure-settings");
            let ctx_type = get_type();
            (api.g_object_new)(
                ctx_type,
                k_wdm.as_ptr(),
                wdm,
                k_mps.as_ptr(),
                mps,
                ptr::null::<c_void>(),
            )
        } else {
            (api.webkit_web_context_new_with_website_data_manager)(wdm)
        };
        if !mps.is_null()
            && let Some(free_fn) = api.webkit_memory_pressure_settings_free
        {
            free_fn(mps);
        }
        apply_preferred_languages(api, ctx);
        ctx
    }
}

/// Locks GTK Xft DPI to exact 96 DPI in both headless and GUI modes so host GNOME/Wayland
/// fractional text-scaling-factor (e.g. 1.1x) never shrinks CSS viewports (`1280x840 -> 1163x763`)
/// or offsets CSS-vs-GDK click coordinates. Opt out via `ZENKO_WEBKIT_RESPECT_HOST_DPI=1`.
fn lock_deterministic_screen_dpi(api: &WebKitApi, gui: bool) {
    if gui && env_flag_enabled(ZBROWSER_WEBKIT_RESPECT_HOST_DPI_ENV) {
        return;
    }
    let pango_dpi = (ZBROWSER_WEBKIT_DEFAULT_DPI as c_int) * ZBROWSER_WEBKIT_DPI_PANGO_SCALE;
    unsafe {
        if let Some(get_screen) = api.gdk_screen_get_default {
            let screen = get_screen();
            if !screen.is_null()
                && let Some(set_res) = api.gdk_screen_set_resolution
            {
                set_res(screen, ZBROWSER_WEBKIT_DEFAULT_DPI);
            }
        }
        if let Some(get_settings) = api.gtk_settings_get_default {
            let gtk_settings = get_settings();
            if !gtk_settings.is_null() {
                let prop = WebKitApi::cstring("gtk-xft-dpi");
                if let Some(set_long) = api.gtk_settings_set_long_property {
                    let origin = WebKitApi::cstring(zenko_browser_core::ZBROWSER_APP_ID);
                    set_long(
                        gtk_settings,
                        prop.as_ptr(),
                        c_long::from(pango_dpi),
                        origin.as_ptr(),
                    );
                } else if let Some(set_prop) = api.g_object_set {
                    set_prop(
                        gtk_settings,
                        prop.as_ptr(),
                        pango_dpi,
                        ptr::null::<c_char>(),
                    );
                }
            }
        }
    }
}

struct ReaderExtractCtx {
    api: WebKitApi,
    view: *mut c_void,
    origin_url: String,
}

extern "C" fn on_reader_extract_done(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let ctx = unsafe { *Box::from_raw(user_data as *mut ReaderExtractCtx) };
    let mut err: *mut GError = ptr::null_mut();
    let val = unsafe {
        (ctx.api.webkit_web_view_call_async_javascript_function_finish)(source_obj, res, &mut err)
    };
    if !err.is_null() {
        let _ = unsafe { ctx.api.take_gerror(err) };
        return;
    }
    if val.is_null() {
        return;
    }
    let article: Option<ReaderArticle> = unsafe {
        if (ctx.api.jsc_value_is_undefined)(val) != 0 {
            None
        } else {
            let raw_ptr = (ctx.api.jsc_value_to_json)(val, 0);
            if raw_ptr.is_null() {
                None
            } else {
                let s = WebKitApi::cstr_to_string(raw_ptr);
                (ctx.api.g_free)(raw_ptr as *mut c_void);
                serde_json::from_str::<ReaderArticle>(&s).ok()
            }
        }
    };
    unsafe { (ctx.api.g_object_unref)(val) };
    let Some(mut art) = article else {
        return;
    };
    if art.url.is_empty() {
        art.url = ctx.origin_url.clone();
    }
    ENGINE.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let Some(load_html) = state.api.webkit_web_view_load_html else {
            return;
        };
        if let Some(tab) = state.tabs.iter_mut().find(|t| t.view == ctx.view) {
            tab.reader_origin_url = Some(ctx.origin_url.clone());
            let html = render_reader_page_html(&art, &state.theme, &state.font_preset, &state.icon_pack);
            let c_html = WebKitApi::cstring(&html);
            let c_base = WebKitApi::cstring(ZBROWSER_READER_PAGE_URI);
            unsafe { load_html(tab.view, c_html.as_ptr(), c_base.as_ptr()) };
        }
    });
}

struct DesktopScreenshotCtx {
    api: WebKitApi,
    downloads_dir: PathBuf,
    full_page: bool,
    restore_autoscroll: bool,
}

extern "C" fn on_desktop_screenshot_done(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let ctx = unsafe { *Box::from_raw(user_data as *mut DesktopScreenshotCtx) };
    let mut err: *mut GError = ptr::null_mut();
    let surface =
        unsafe { (ctx.api.webkit_web_view_get_snapshot_finish)(source_obj, res, &mut err) };
    if !err.is_null() {
        let _ = unsafe { ctx.api.take_gerror(err) };
    }
    if ctx.restore_autoscroll {
        push_js_to_devtools_view(ctx.api, source_obj, FULLPAGE_AUTOSCROLL_RESTORE_JS);
    }
    if surface.is_null() {
        return;
    }
    let copied = copy_cairo_surface_to_clipboard(&ctx.api, surface);
    let mut png_bytes: Vec<u8> = Vec::with_capacity(64 * 1024);
    let status = unsafe {
        (ctx.api.cairo_surface_write_to_png_stream)(
            surface,
            cairo_vec_writer,
            (&mut png_bytes as *mut Vec<u8>) as *mut c_void,
        )
    };
    unsafe { (ctx.api.cairo_surface_destroy)(surface) };
    if status != CAIRO_STATUS_SUCCESS || png_bytes.is_empty() {
        return;
    }
    let _ = std::fs::create_dir_all(&ctx.downloads_dir);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let suffix = match ctx.full_page {
        true => "full",
        false => "view",
    };
    let filename = format!("screenshot_{suffix}_{ts}.png");
    let dest = ctx.downloads_dir.join(&filename);
    let saved = write_owner_only_atomic(&dest, &png_bytes).is_ok();
    ENGINE.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(state) = borrow.as_ref() else {
            return;
        };
        let msg = match (saved, copied) {
            (true, true) => format!("✓ {filename} saved & copied"),
            (true, false) => format!("✓ {filename} saved"),
            (false, true) => "✓ Screenshot copied to clipboard".to_string(),
            (false, false) => "× Screenshot failed".to_string(),
        };
        update_download_pill(&state.api, &state.chrome, Some(&msg));
    });
}

pub fn run_sidecar(cfg: SidecarLaunchConfig) -> Result<(), String> {
    let webgl = env_flag_enabled(ZBROWSER_WEBKIT_ENABLE_WEBGL_ENV);
    let disable_gpu = env_flag_enabled(ZBROWSER_WEBKIT_DISABLE_GPU_ENV);
    let api = WebKitApi::load()?;

    if let Some(set_prg) = api.g_set_prgname {
        let c = WebKitApi::cstring(zenko_browser_core::ZBROWSER_APP_ID);
        unsafe { set_prg(c.as_ptr()) };
    }
    if let Some(set_app) = api.g_set_application_name {
        let c = WebKitApi::cstring(zenko_browser_core::ZBROWSER_APP_NAME);
        unsafe { set_app(c.as_ptr()) };
    }

    let ok = unsafe { (api.gtk_init_check)(ptr::null_mut(), ptr::null_mut()) };
    if ok == 0 {
        return Err(
            "GTK3 display initialization failed (ensure Wayland/X11 display is active or Xvfb is installed for displayless headless mode)".into(),
        );
    }
    lock_deterministic_screen_dpi(&api, cfg.gui);
    apply_gtk_prefer_dark_theme(&api, !cfg.theme.mode.trim().eq_ignore_ascii_case("light"));

    let data_dir = cfg.profile_dir.join("webkit_data");
    let cache_dir = cfg.profile_dir.join("webkit_cache");
    let favicons_dir = cfg.profile_dir.join("webkit_favicons");
    ensure_owner_only_dir(&cfg.profile_dir);
    ensure_owner_only_dir(&cfg.data_dir);
    ensure_owner_only_dir(&data_dir);
    ensure_owner_only_dir(&cache_dir);
    ensure_owner_only_dir(&favicons_dir);
    let _ = std::fs::create_dir_all(&cfg.downloads_dir);
    let cookies_path = data_dir.join("cookies.sqlite");

    let k_data = WebKitApi::cstring("base-data-directory");
    let k_cache = WebKitApi::cstring("base-cache-directory");
    let v_data = WebKitApi::cstring(&data_dir.to_string_lossy());
    let v_cache = WebKitApi::cstring(&cache_dir.to_string_lossy());
    let v_cookies = WebKitApi::cstring(&cookies_path.to_string_lossy());

    let (
        window,
        window_destroy_hid,
        notebook,
        website_data_manager,
        web_context,
        cookie_manager,
        user_content,
        settings,
        filter_store,
        filter_store_dir,
        filter_store_ephemeral,
        chrome,
        initial_adblock_level,
        farble_seed,
        initial_shield,
        webkit_sandbox_active,
        initial_bridge_mode,
        native_zenko_scheme,
    ) = unsafe {
        apply_webkit_memory_pressure_diet(&api, cfg.gui, &cfg.memory_saver_mode);
        let wdm = (api.webkit_website_data_manager_new)(
            k_data.as_ptr(),
            v_data.as_ptr(),
            k_cache.as_ptr(),
            v_cache.as_ptr(),
            ptr::null::<c_void>(),
        );
        apply_network_proxy_to_wdm(&api, wdm, &cfg.proxy_url);
        if cfg.remember_sessions
            && let Some(set_itp) = api.webkit_website_data_manager_set_itp_enabled
        {
            // Keep first-party OAuth logins remembered while blocking third-party cookies below.
            set_itp(wdm, 0);
        }
        let cm = (api.webkit_website_data_manager_get_cookie_manager)(wdm);
        if !cm.is_null() {
            (api.webkit_cookie_manager_set_persistent_storage)(
                cm,
                v_cookies.as_ptr(),
                WEBKIT_COOKIE_PERSISTENT_STORAGE_SQLITE,
            );
            if let Some(set_pol) = api.webkit_cookie_manager_set_accept_policy {
                // Privacy-first default: keep first-party logins remembered while blocking
                // third-party cross-site tracking cookies natively in WebKit C++.
                set_pol(cm, WEBKIT_COOKIE_POLICY_ACCEPT_NO_THIRD_PARTY);
            }
            if let Some(g_ref) = api.g_object_ref {
                let _ = g_ref(cm);
            }
        }
        let web_context =
            create_web_context_with_memory_diet(&api, wdm, cfg.gui, &cfg.memory_saver_mode);
        let webkit_sandbox_active = harden_webkit_context(&api, wdm, web_context, &cfg.downloads_dir);
        let native_zenko_scheme = register_zenko_uri_scheme(&api, web_context);
        register_local_cdn_on_context(
            &api,
            web_context,
            &cfg.data_dir,
            cfg.local_cdn_enabled,
            cfg.local_cdn_strip_metadata,
            &cfg.google_fonts_mode,
        );
        // Use full `WEB_BROWSER` cache model in GUI mode so MSE/media subresources stay stable
        // during long playback; keep zero-BFCache `DOCUMENT_VIEWER` in headless mode for low RAM.
        let initial_cache_model = match cfg.gui {
            true => WEBKIT_CACHE_MODEL_WEB_BROWSER,
            false => WEBKIT_CACHE_MODEL_DOCUMENT_VIEWER,
        };
        (api.webkit_web_context_set_cache_model)(web_context, initial_cache_model);
        if let Some(set_fav) = api.webkit_web_context_set_favicon_database_directory {
            if cfg.private_mode {
                set_fav(web_context, ptr::null());
            } else {
                let c_fav = WebKitApi::cstring(&favicons_dir.to_string_lossy());
                set_fav(web_context, c_fav.as_ptr());
            }
        }
        let sig_dl = WebKitApi::cstring("download-started");
        (api.g_signal_connect_data)(
            web_context,
            sig_dl.as_ptr(),
            on_download_started as *const c_void,
            ptr::null_mut(),
            ptr::null(),
            0,
        );

        let initial_adblock_level = AdblockLevel::parse(&cfg.adblock_level);
        let initial_gfonts_mode = GoogleFontsMode::from_str_lossy(&cfg.google_fonts_mode);
        let farble_seed = generate_session_farble_seed();
        let mut initial_shield = build_shield_bundle_cached(
            &cfg.profile_dir,
            &cfg.data_dir,
            initial_adblock_level,
            cfg.youtube_ad_shield,
            cfg.cookie_banner_block,
            cfg.fingerprint_farbling,
            farble_seed,
            &cfg.adblock_allowlist,
        );
        if initial_gfonts_mode == GoogleFontsMode::Block {
            initial_shield.filter_id.push_str("-gfblk");
            initial_shield.rules_json = initial_shield
                .rules_json
                .map(|j| apply_google_fonts_block_rule(j, initial_gfonts_mode));
        }
        initial_shield.shield_script_js = append_local_cdn_script(
            initial_shield.shield_script_js,
            cfg.local_cdn_enabled,
            initial_gfonts_mode,
        );
        let initial_script =
            match cfg.block_trackers || cfg.fingerprint_farbling || cfg.local_cdn_enabled {
                true => Some(initial_shield.shield_script_js.as_str()),
                false => None,
            };
        let initial_bridge_mode = match cfg.gui && cfg.standalone {
            true => BridgeInjectionMode::HumanLightweight,
            false => BridgeInjectionMode::FullAgent,
        };
        let user_content = create_bridge_ucm(
            &api,
            ptr::null_mut(),
            ptr::null_mut(),
            initial_bridge_mode,
            initial_script,
            &cfg.theme,
        );
        let (filter_store, filter_store_dir, filter_store_ephemeral) =
            create_filter_store(&api, &cfg.profile_dir);

        let settings = (api.webkit_settings_new)();
        (api.g_object_ref_sink)(settings);
        let startup_preset = find_memory_saver_preset(&cfg.memory_saver_mode);
        apply_webkit_settings(
            &api,
            settings,
            cfg.gui,
            webgl,
            disable_gpu,
            cfg.block_images,
            cfg.bfcache_enabled && startup_preset.enable_bfcache,
        );

        let (window, chrome, window_destroy_hid) = create_container_window(
            &api,
            cfg.gui,
            cfg.width,
            cfg.height,
            cfg.no_focus_steal,
            false,
            &cfg.theme,
            &cfg.font_preset,
            &cfg.icon_pack,
        );

        let notebook = (api.gtk_notebook_new)();
        set_widget_name(&api, notebook, "zenko-notebook");
        (api.gtk_notebook_set_show_tabs)(notebook, 0);
        (api.gtk_notebook_set_show_border)(notebook, 0);
        if let Some(scroll_fn) = api.gtk_notebook_set_scrollable {
            scroll_fn(notebook, 1);
        }
        if let Some(set_req) = api.gtk_widget_set_size_request {
            if cfg.gui {
                set_req(notebook, 320, 240);
            } else {
                set_req(notebook, cfg.width.max(320), cfg.height.max(320));
            }
        }
        let sig_switch = WebKitApi::cstring("switch-page");
        (api.g_signal_connect_data)(
            notebook,
            sig_switch.as_ptr(),
            on_notebook_switch_page as *const c_void,
            ptr::null_mut(),
            ptr::null(),
            0,
        );
        if !chrome.viewport_paned.is_null()
            && let Some(pack1) = api.gtk_paned_pack1
        {
            pack1(chrome.viewport_paned, notebook, 1, 1);
        } else if !chrome.content_box.is_null()
            && let Some(pack) = api.gtk_box_pack_start
        {
            pack(chrome.content_box, notebook, 1, 1, 0);
        } else {
            (api.gtk_container_add)(window, notebook);
        }

        (
            window,
            window_destroy_hid,
            notebook,
            wdm,
            web_context,
            cm,
            user_content,
            settings,
            filter_store,
            filter_store_dir,
            filter_store_ephemeral,
            chrome,
            initial_adblock_level,
            farble_seed,
            initial_shield,
            webkit_sandbox_active,
            initial_bridge_mode,
            native_zenko_scheme,
        )
    };

    let (headless_filter_id, headless_filter_rules) =
        headless_asset_filter_spec(cfg.block_images);

    let zoom_memory = load_zoom_memory(&cfg.data_dir);
    let custom_bangs = load_custom_bangs(&cfg.data_dir);

    let mut state = EngineState {
        api,
        gui: cfg.gui,
        standalone: cfg.standalone,
        private_mode: cfg.private_mode,
        full_render_override: false,
        webgl,
        disable_gpu,
        block_images: cfg.block_images,
        block_trackers: cfg.block_trackers,
        adblock_level: initial_adblock_level,
        youtube_ad_shield: cfg.youtube_ad_shield,
        adblock_allowlist: cfg.adblock_allowlist.clone(),
        cookie_banner_block: cfg.cookie_banner_block,
        strip_tracking_params: cfg.strip_tracking_params,
        debounce_redirects: cfg.debounce_redirects,
        https_first: cfg.https_first,
        fingerprint_farbling: cfg.fingerprint_farbling,
        local_cdn_enabled: cfg.local_cdn_enabled,
        local_cdn_strip_metadata: cfg.local_cdn_strip_metadata,
        google_fonts_mode: cfg.google_fonts_mode,
        local_cdn_warmed: HashSet::new(),
        farble_seed,
        compact_mode: cfg.compact_mode,
        forgetful_domains: cfg.forgetful_domains,
        https_http_allowlist: cfg.https_http_allowlist,
        zoom_memory,
        custom_bangs,
        containers: HashMap::new(),
        glance_view: ptr::null_mut(),
        glance_ephemeral_ctx: ptr::null_mut(),
        glance_ephemeral_ucm: ptr::null_mut(),
        glance_url: String::new(),
        palette_items: Vec::new(),
        palette_view: ptr::null_mut(),
        palette_ucm: ptr::null_mut(),
        palette_ready: false,
        palette_pending_query: None,
        palette_close_fallback_timer: 0,
        palette_opened_at: None,
        palette_closed_at: None,
        palette_last_height: 0,
        palette_last_shape: None,
        sidebar_pinned: false,
        sidebar_hovered: false,
        sidebar_hover_enter_timer: 0,
        sidebar_hover_hide_timer: 0,
        sidebar_outside_ticks: 0,
        sidebar_progress: 0.0,
        sidebar_anim: None,
        sidebar_close_gen: 0,
        pending_sidebar_close: None,
        stage_width: 0,
        stage_height: 0,
        last_stage_geom: (0, 0, 0),
        stage_sync_idle: 0,
        devtools_view: ptr::null_mut(),
        devtools_ucm: ptr::null_mut(),
        devtools_dock_bottom: true,
        devtools_split_ratio: 0.58,
        devtools_html_key: String::new(),
        devtools_progress: 0.0,
        devtools_opacity: 0.0,
        devtools_anim: None,
        devtools_close_gen: 0,
        pending_devtools_close: None,
        devtools_sync_idle: 0,
        last_dt_spacer_geom: (0, 0),
        devtools_closed_at: None,
        pending_inspect_path: None,
        pending_devtools_tab: None,
        picked_colors: Vec::new(),
        eyedropper_snapshot: None,
        hover_inspector_active: false,
        eyedropper_active: false,
        pending_bulk_downloads: HashMap::new(),
        proxy_url: cfg.proxy_url,
        mute_audio: cfg.mute_audio,
        no_focus_steal: cfg.no_focus_steal,
        viewport_width: cfg.width.max(320),
        viewport_height: cfg.height.max(320),
        bridge_mode: initial_bridge_mode,
        native_zenko_scheme,
        profile_dir: cfg.profile_dir.clone(),
        data_dir: cfg.data_dir.clone(),
        downloads_dir: cfg.downloads_dir,
        search_engine: cfg.search_engine,
        remember_sessions: cfg.remember_sessions,
        save_history: cfg.save_history,
        restore_session: cfg.restore_session,
        restore_on_crash: cfg.restore_on_crash,
        auto_open_pinned_sites: cfg.auto_open_pinned_sites,
        glance_trigger: cfg.glance_trigger.clone(),
        search_bar_cfg: cfg.search_bar.sanitized(),
        tabs_ui_cfg: cfg.tabs_ui.sanitized(),
        workspaces: load_workspace_store(&cfg.data_dir),
        ws_renaming_id: None,
        site_permissions: load_site_permissions(&cfg.data_dir),
        session_checkpoint_dirty: false,
        recovered_from_crash: false,
        lazy_session_restore: cfg.lazy_session_restore,
        memory_saver_mode: find_memory_saver_preset(&cfg.memory_saver_mode)
            .id
            .to_string(),
        bfcache_enabled: cfg.bfcache_enabled,
        hover_preconnect: cfg.hover_preconnect,
        prefetched_dns_hosts: Vec::new(),
        preconnect_adblock: None,
        startup_ui_synced: false,
        debug_logging: cfg.debug_logging,
        window,
        window_destroy_hid,
        notebook,
        website_data_manager,
        web_context,
        cookie_manager,
        user_content,
        settings,
        filter_store,
        filter_store_dir,
        filter_store_ephemeral,
        compiled_filter: ptr::null_mut(),
        compiled_filter_id: initial_shield.filter_id.clone(),
        shield_script_js: initial_shield.shield_script_js,
        shield_stats: initial_shield.stats,
        shield_blocked_count: 0,
        headless_asset_filter: ptr::null_mut(),
        headless_asset_filter_id: headless_filter_id.clone(),
        chrome,
        last_header_key: String::new(),
        last_sidebar_key: String::new(),
        sidebar_bookmarks_open: false,
        sidebar_bm_query: String::new(),
        sidebar_bm_expanded: {
            let mut set = HashSet::from([String::new(), "__pinned__".to_string()]);
            for cat in zenko_browser_core::load_bookmark_categories(&cfg.data_dir)
                .into_iter()
                .take(4)
            {
                set.insert(cat);
            }
            set
        },
        sidebar_bm_renaming_cat: None,
        sidebar_bm_sort: BookmarkSortMode::Manual,
        sidebar_bm_show_hidden: false,
        active_tab_timer: ActiveTabTimer::default(),
        font_preset: cfg.font_preset,
        icon_pack: cfg.icon_pack,
        theme_preset: cfg.theme_preset,
        color_mode: cfg.color_mode,
        shell_layout: match cfg.shell_layout.trim().eq_ignore_ascii_case("top_bar") {
            true => "top_bar".to_string(),
            false => "left_sidebar".to_string(),
        },
        shell_bg: cfg.shell_bg.sanitized(),
        shell_bg_image_path: None,
        shell_bg_pixbuf: ptr::null_mut(),
        shell_custom_layers: Vec::new(),
        shell_bg_anim_timer: 0,
        shell_bg_anim_start: Instant::now(),
        home_config: cfg.home_config.sanitized(),
        active_bookmarked: false,
        bookmarked_urls: load_bookmarked_url_set(&cfg.data_dir),
        sidebar_sync_timer: 0,
        pending_history_entries: Vec::new(),
        history_flush_timer: 0,
        url_prefetch_timer: 0,
        url_prefetch_candidate: String::new(),
        nav_overlay_anim: NavOverlayAnim::new(),
        theme: cfg.theme,
        overlay_config_json: None,
        devtools_open: false,
        tabs: Vec::new(),
        active_idx: 0,
        next_tab_seq: 0,
        next_dl_seq: 0,
        pending_dialog: None,
        pending_vault_login: None,
        vault: BrowserVault::open(
            cfg.data_dir.join(ZBROWSER_VAULT_ENC_FILENAME),
            cfg.data_dir.join(ZBROWSER_VAULT_KEY_FILENAME),
        ),
        downloads: Vec::new(),
        closed_tabs: Vec::new(),
        webkit_sandbox_active,
        permissions_blocked_count: 0,
        idle_hibernate_timer: 0,
    };
    // Crash-recovery lock file detection (`browser_session_dirty.lock`): if a previous non-private
    // GUI run exited uncleanly (crash / kill / power loss), automatically restore the checkpoint!
    let dirty_lock_path = state.data_dir.join(ZBROWSER_SESSION_LOCK_FILENAME);
    let previous_run_crashed =
        state.gui && !state.private_mode && dirty_lock_path.exists();
    if state.gui && !state.private_mode {
        let marker = format!("pid={}\nstarted={}\n", std::process::id(), current_utc_rfc3339());
        let _ = write_owner_only_atomic(&dirty_lock_path, marker.as_bytes());
    }
    let should_restore_session = state.gui
        && !state.private_mode
        && (state.restore_session || (state.restore_on_crash && previous_run_crashed));

    let initial_urls = cfg.initial_urls;
    if !initial_urls.is_empty() {
        for raw in &initial_urls {
            if let Some(u) = normalize_human_url_input_with_bangs(
                raw,
                &state.search_engine,
                &state.custom_bangs,
            ) {
                state.create_tab(Some(&u), false);
            }
        }
        if state.tabs.is_empty() {
            state.create_tab(None, false);
            if state.gui {
                state.load_start_page_on_active();
            }
        }
    } else if should_restore_session {
        let restored = state.load_saved_session_tabs();
        if restored.is_empty() {
            state.create_tab(None, false);
            state.load_start_page_on_active();
        } else {
            let restored_len = restored.len();
            for (idx, entry) in restored.into_iter().enumerate() {
                let tab_idx = if idx == 0 || !state.lazy_session_restore {
                    state.create_tab(Some(&entry.url), false)
                } else {
                    state.create_deferred_tab(&entry.url, &entry.title)
                };
                if !entry.workspace_id.is_empty()
                    && state
                        .workspaces
                        .workspaces
                        .iter()
                        .any(|w| w.id == entry.workspace_id)
                    && let Some(t) = state.tabs.get_mut(tab_idx)
                {
                    t.workspace_id = entry.workspace_id;
                }
            }
            if state.lazy_session_restore && !state.tabs.is_empty() {
                state.active_idx = 0;
                unsafe {
                    (state.api.gtk_notebook_set_current_page)(state.notebook, 0);
                }
            }
            if previous_run_crashed && !state.restore_session {
                state.recovered_from_crash = true;
                update_download_pill(
                    &state.api,
                    &state.chrome,
                    Some(&format!("↻ Restored {restored_len} tab(s) after unexpected exit")),
                );
            }
        }
    } else {
        state.create_tab(None, false);
        if state.gui {
            state.load_start_page_on_active();
        }
    }
    if state.gui {
        let initial_studio = load_custom_studio(&state.data_dir);
        set_active_custom_icon_pack_override(
            initial_studio.find_icon_pack(&state.icon_pack).cloned(),
        );
        set_search_bar_chrome_visibility(&state.api, &state.chrome, &state.search_bar_cfg);
        state.sync_workspaces_and_essentials_ui();
        state.sync_sidebar_tabs_ui();
        state.sync_shield_badge_ui();
        state.sync_tab_bar_visibility();
        if state.compact_mode {
            set_compact_mode_chrome(&state.api, &state.chrome, true);
        }
        state.sync_shell_bg_live();
    }
    unsafe { (api.gtk_widget_show_all)(state.window) };
    if state.gui && state.shell_layout == "top_bar" {
        let layout = state.shell_layout.clone();
        state.apply_shell_layout(&layout);
    }
    if let Some(view) = state.active_view() {
        apply_webkit_focus_state(&api, state.window, view, true);
    }

    let start_filter_store = state.filter_store;
    let load_trackers = state.block_trackers;
    let start_tracker_id = initial_shield.filter_id;
    let start_tracker_rules = initial_shield.rules_json;
    let start_fb_data_dir = state.data_dir.clone();
    let start_fb_level = state.adblock_level;
    let start_fb_yt = state.youtube_ad_shield;
    let start_fb_cb = state.cookie_banner_block;
    let start_fb_gfonts = GoogleFontsMode::from_str_lossy(&state.google_fonts_mode);
    let start_fb_allow = state.adblock_allowlist.clone();
    state.idle_hibernate_timer = unsafe {
        (api.g_timeout_add_full)(
            G_PRIORITY_DEFAULT,
            ZBROWSER_IDLE_TAB_POLL_MS,
            on_idle_tab_hibernate_tick,
            ptr::null_mut(),
            None,
        )
    };
    ENGINE.with(|cell| {
        let mut slot = cell.borrow_mut();
        *slot = Some(state);
        if let Some(st) = slot.as_mut() {
            st.schedule_stage_sync();
        }
    });
    if cfg.gui {
        unsafe {
            (api.g_idle_add)(on_post_paint_startup_idle, ptr::null_mut());
        }
    }

    let idle_fn = api.g_idle_add;
    let ready_payload = json!({
        "ready": true,
        "backend": zenko_browser_core::ZBROWSER_BACKEND_ID_WEBKIT,
        "gui": cfg.gui,
        "standalone": cfg.standalone,
        "pid": std::process::id(),
        "offscreen": !cfg.gui && api.gtk_offscreen_window_new.is_some(),
        "block_trackers": cfg.block_trackers,
        "remember_sessions": cfg.remember_sessions,
        "debug_logging": cfg.debug_logging,
    });

    crate::ipc::set_stdout_rpc_enabled(!cfg.standalone);

    if let Some(ref sock_path) = cfg.ipc_socket_path {
        if let Err(err) = crate::ipc::start_ipc_socket_server(
            sock_path,
            ready_payload.clone(),
            move |req| {
                let ev = Box::new(IncomingEvent::Rpc(req));
                unsafe { idle_fn(on_idle_dispatch, Box::into_raw(ev) as *mut c_void) };
            },
        ) {
            eprintln!("zenko-browser IPC socket warning: {err}");
        }
    }

    if !start_filter_store.is_null() {
        if load_trackers {
            load_or_compile_filter_async_lazy(
                &api,
                start_filter_store,
                start_tracker_id,
                start_tracker_rules,
                Some(Box::new(move || {
                    let base = build_shield_bundle_full(
                        &start_fb_data_dir,
                        start_fb_level,
                        start_fb_yt,
                        start_fb_cb,
                        false,
                        0,
                        &start_fb_allow,
                    )
                    .rules_json
                    .unwrap_or_else(|| "[]".to_string());
                    apply_google_fonts_block_rule(base, start_fb_gfonts)
                })),
                on_tracker_filter_ready,
            );
        }
        load_or_compile_filter_async(
            &api,
            start_filter_store,
            headless_filter_id,
            headless_filter_rules,
            on_headless_asset_filter_ready,
        );
    }

    if !cfg.standalone {
        std::thread::spawn(move || {
            let stdin = io::stdin();
            for line_res in stdin.lock().lines() {
                let Ok(line) = line_res else {
                    break;
                };
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                match serde_json::from_str::<RpcRequest>(trimmed) {
                    Ok(req) => {
                        let ev = Box::new(IncomingEvent::Rpc(req));
                        unsafe { idle_fn(on_idle_dispatch, Box::into_raw(ev) as *mut c_void) };
                    }
                    Err(e) => {
                        send_response(RpcResponse::err(0, format!("invalid RPC JSON: {e}")));
                    }
                }
            }
            let eof = Box::new(IncomingEvent::Eof);
            unsafe { idle_fn(on_idle_dispatch, Box::into_raw(eof) as *mut c_void) };
        });

        send_json_line(&ready_payload);
    }

    unsafe { (api.gtk_main)() };

    crate::ipc::cleanup_bound_socket();

    ENGINE.with(|cell| {
        if let Some(mut st) = cell.borrow_mut().take() {
            st.cancel_sidebar_hover_enter_timer();
            st.cancel_sidebar_hover_hide_timer();
            st.cancel_sidebar_anim();
            st.cancel_pending_sidebar_close();
            st.cancel_devtools_anim();
            st.cancel_pending_devtools_close();
            st.cancel_devtools_spacer_sync();
            st.cancel_stage_sync_idle();
            st.cancel_palette_close_timer();
            st.cancel_shell_bg_anim_timer();
            st.cancel_sidebar_sync_timer();
            st.cancel_url_prefetch_timer();
            st.cancel_nav_overlay_anim();
            st.flush_pending_history_sync();
            if !st.shell_bg_pixbuf.is_null() {
                unsafe { (st.api.g_object_unref)(st.shell_bg_pixbuf) };
                st.shell_bg_pixbuf = ptr::null_mut();
            }
            set_active_custom_icon_pack_override(None);
            if st.idle_hibernate_timer != 0 {
                unsafe { (st.api.g_source_remove)(st.idle_hibernate_timer) };
                st.idle_hibernate_timer = 0;
            }
            st.pending_vault_login = None;
            if st.gui && !st.private_mode {
                st.save_session_urls();
                let _ = std::fs::remove_file(st.data_dir.join(ZBROWSER_SESSION_LOCK_FILENAME));
            }
            unsafe {
                if !st.palette_ucm.is_null() {
                    (st.api.g_object_unref)(st.palette_ucm);
                    st.palette_ucm = ptr::null_mut();
                }
                if !st.devtools_ucm.is_null() {
                    (st.api.g_object_unref)(st.devtools_ucm);
                    st.devtools_ucm = ptr::null_mut();
                }
                if let Some(dlg) = st.pending_dialog.take() {
                    if let Some(close_fn) = st.api.webkit_script_dialog_close {
                        close_fn(dlg.ptr);
                    }
                    if let Some(unref_fn) = st.api.webkit_script_dialog_unref {
                        unref_fn(dlg.ptr);
                    }
                }
                for tab in st.tabs.drain(..) {
                    if !tab.saved_session_state.is_null()
                        && let Some(unref_ss) = st.api.webkit_web_view_session_state_unref
                    {
                        unref_ss(tab.saved_session_state);
                    }
                    if !tab.ephemeral_ucm.is_null() {
                        (st.api.g_object_unref)(tab.ephemeral_ucm);
                    }
                    if !tab.ephemeral_cookie_manager.is_null() {
                        (st.api.g_object_unref)(tab.ephemeral_cookie_manager);
                    }
                    if !tab.ephemeral_context.is_null() {
                        (st.api.g_object_unref)(tab.ephemeral_context);
                    }
                }
                crate::cairo_icons::clear_cairo_icon_cache();
                if !st.glance_ephemeral_ucm.is_null() {
                    (st.api.g_object_unref)(st.glance_ephemeral_ucm);
                }
                if !st.glance_ephemeral_ctx.is_null() {
                    (st.api.g_object_unref)(st.glance_ephemeral_ctx);
                }
                for (_, crt) in st.containers.drain() {
                    if !crt.ucm.is_null() {
                        (st.api.g_object_unref)(crt.ucm);
                    }
                    if !crt.cookie_manager.is_null() {
                        (st.api.g_object_unref)(crt.cookie_manager);
                    }
                    if !crt.wdm.is_null() {
                        (st.api.g_object_unref)(crt.wdm);
                    }
                    if !crt.web_context.is_null() {
                        (st.api.g_object_unref)(crt.web_context);
                    }
                }
                if !st.compiled_filter.is_null()
                    && let Some(unref_f) = st.api.webkit_user_content_filter_unref
                {
                    unref_f(st.compiled_filter);
                }
                if !st.headless_asset_filter.is_null()
                    && let Some(unref_f) = st.api.webkit_user_content_filter_unref
                {
                    unref_f(st.headless_asset_filter);
                }
                if !st.filter_store.is_null() {
                    (st.api.g_object_unref)(st.filter_store);
                }
                if st.filter_store_ephemeral
                    && let Some(ref dir) = st.filter_store_dir
                {
                    let _ = std::fs::remove_dir_all(dir);
                }
                if !st.chrome.css_provider.is_null() {
                    (st.api.g_object_unref)(st.chrome.css_provider);
                }
                (st.api.g_object_unref)(st.settings);
                (st.api.g_object_unref)(st.user_content);
                if !st.cookie_manager.is_null() {
                    (st.api.g_object_unref)(st.cookie_manager);
                }
                if !st.website_data_manager.is_null() {
                    (st.api.g_object_unref)(st.website_data_manager);
                }
                (st.api.g_object_unref)(st.web_context);
            }
        }
    });
    Ok(())
}

/// Returns `true` when an `eval_bridge` expression references the full AI agent runtime
/// (`__zbrowser`) rather than only the lightweight human core (`__zbrowser_core`).
fn expr_requires_full_agent_bridge(expr: &str) -> bool {
    let bytes = expr.as_bytes();
    let needle = b"__zbrowser";
    let mut i = 0usize;
    while i + needle.len() <= bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let next = bytes.get(i + needle.len()).copied();
            if next != Some(b'_') {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Validates that a hover-intent speculative preconnect host is a safe public DNS hostname
/// (never an IP literal, loopback, RFC1918 private LAN, or malformed label).
fn is_safe_preconnect_host(host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    if h.len() < 3 || h.len() > 253 || !h.contains('.') || is_local_or_private_host(&h) {
        return false;
    }
    if h.parse::<std::net::IpAddr>().is_ok() {
        return false;
    }
    h.bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
        && !h.starts_with('.')
        && !h.ends_with('.')
        && !h.contains("..")
}

/// Persists structured HTTP(S) tab entries (URL + title) for lazy session restore unless `--private`.
fn persist_session_tabs_if_allowed(
    data_dir: &Path,
    tabs: &[SavedSessionTab],
    private_mode: bool,
) -> bool {
    if private_mode {
        return false;
    }
    let path = data_dir.join(ZBROWSER_LAST_SESSION_FILENAME);
    if let Ok(bytes) = serde_json::to_vec_pretty(tabs) {
        write_owner_only_atomic(&path, &bytes).is_ok()
    } else {
        false
    }
}

/// Parses both modern structured `[{url, title}]` and legacy `["https://..."]` session restore files.
fn parse_saved_session_tabs(raw: &str) -> Vec<SavedSessionTab> {
    if let Ok(structured) = serde_json::from_str::<Vec<SavedSessionTab>>(raw) {
        return structured
            .into_iter()
            .filter(|e| e.url.starts_with("http://") || e.url.starts_with("https://"))
            .take(ZBROWSER_SESSION_RESTORE_MAX_TABS)
            .collect();
    }
    serde_json::from_str::<Vec<String>>(raw)
        .unwrap_or_default()
        .into_iter()
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .take(ZBROWSER_SESSION_RESTORE_MAX_TABS)
        .map(|url| SavedSessionTab {
            title: String::new(),
            url,
            workspace_id: String::new(),
        })
        .collect()
}

/// Persists open HTTP(S) tab URLs to `browser_last_session.json` unless running in `--private` mode.
#[cfg(test)]
fn persist_session_urls_if_allowed(data_dir: &Path, urls: &[String], private_mode: bool) -> bool {
    if private_mode {
        return false;
    }
    let path = data_dir.join(ZBROWSER_LAST_SESSION_FILENAME);
    if let Ok(bytes) = serde_json::to_vec_pretty(urls) {
        write_owner_only_atomic(&path, &bytes).is_ok()
    } else {
        false
    }
}

/// Resolves the closed-idle grace window (seconds) for auxiliary UI WebViews (`devtools_view`,
/// `palette_view`) from the active `memory_saver_mode`.
fn aux_view_reap_grace_secs(memory_saver_mode: &str) -> u64 {
    match memory_saver_mode {
        "maximum" => ZBROWSER_AUX_VIEW_IDLE_REAP_MAX_SAVER_SECS,
        _ => ZBROWSER_AUX_VIEW_IDLE_REAP_SECS,
    }
}

/// Pure decision helper governing when a closed auxiliary WebView (`devtools_view` or
/// `palette_view`) should be destroyed to reclaim its dedicated `WebKitWebProcess` RAM.
fn should_reap_idle_aux_view(
    has_view: bool,
    is_open: bool,
    is_animating: bool,
    closed_elapsed_secs: Option<u64>,
    grace_secs: u64,
    force: bool,
) -> bool {
    if !has_view || is_open || is_animating {
        return false;
    }
    force || closed_elapsed_secs.is_some_and(|secs| secs >= grace_secs)
}

/// Records standalone desktop visits into `browser_history.json` unless disabled, private,
/// or originating from an isolated ephemeral tab.
fn record_standalone_history_if_allowed(
    data_dir: &Path,
    url: &str,
    title: &str,
    referrer: Option<&str>,
    standalone: bool,
    save_history: bool,
    private_mode: bool,
    isolated_tab: bool,
) -> bool {
    if !standalone || !save_history || private_mode || isolated_tab {
        return false;
    }
    let now = current_utc_rfc3339();
    record_history_visit_with_referrer(data_dir, url, title, referrer, &now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_mode_never_persists_or_overwrites_last_session_urls() {
        let dir = std::env::temp_dir().join(format!(
            "zenko_webkit_priv_session_{}",
            zenko_browser_core::new_id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let session_file = dir.join(ZBROWSER_LAST_SESSION_FILENAME);

        let normal_urls = vec!["https://example.com/normal".to_string()];
        assert!(persist_session_urls_if_allowed(&dir, &normal_urls, false));
        let before = std::fs::read_to_string(&session_file).expect("read normal session");
        assert!(before.contains("https://example.com/normal"));

        let private_urls = vec!["https://secret.example.com/private".to_string()];
        assert!(!persist_session_urls_if_allowed(&dir, &private_urls, true));
        let after = std::fs::read_to_string(&session_file).expect("read after private close");
        assert_eq!(before, after);
        assert!(!after.contains("secret.example.com"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saved_session_parser_handles_structured_and_legacy_formats_and_preconnect_guard() {
        let structured = r#"[{"url":"https://github.com/rust-lang","title":"Rust"},{"url":"javascript:alert(1)","title":"Bad"}]"#;
        let parsed = parse_saved_session_tabs(structured);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].url, "https://github.com/rust-lang");
        assert_eq!(parsed[0].title, "Rust");

        let legacy = r#"["https://example.com/a","file:///etc/passwd","http://localhost:3000"]"#;
        let parsed_legacy = parse_saved_session_tabs(legacy);
        assert_eq!(parsed_legacy.len(), 2);
        assert_eq!(parsed_legacy[0].url, "https://example.com/a");
        assert_eq!(parsed_legacy[1].url, "http://localhost:3000");

        assert!(is_safe_preconnect_host("github.com"));
        assert!(is_safe_preconnect_host("docs.rs"));
        assert!(!is_safe_preconnect_host("localhost"));
        assert!(!is_safe_preconnect_host("127.0.0.1"));
        assert!(!is_safe_preconnect_host("192.168.1.1"));
        assert!(!is_safe_preconnect_host("internal.local"));
        assert!(!is_safe_preconnect_host("bad..host"));
    }

    #[test]
    fn standalone_history_respects_private_isolated_and_save_flags() {
        let dir = std::env::temp_dir().join(format!(
            "zenko_webkit_hist_guard_{}",
            zenko_browser_core::new_id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let hist_file = dir.join(zenko_browser_core::ZBROWSER_HISTORY_FILENAME);

        // Private, isolated, non-standalone, and disabled modes must NOT write history.
        assert!(!record_standalone_history_if_allowed(
            &dir,
            "https://private.example.com",
            "Private",
            None,
            true,
            true,
            true,
            false
        ));
        assert!(!record_standalone_history_if_allowed(
            &dir,
            "https://isolated.example.com",
            "Isolated",
            None,
            true,
            true,
            false,
            true
        ));
        assert!(!record_standalone_history_if_allowed(
            &dir,
            "https://sidecar.example.com",
            "Sidecar",
            None,
            false,
            true,
            false,
            false
        ));
        assert!(!record_standalone_history_if_allowed(
            &dir,
            "https://disabled.example.com",
            "Disabled",
            None,
            true,
            false,
            false,
            false
        ));
        assert!(!hist_file.exists());

        // Standalone non-private normal tab records sanitized URL.
        assert!(record_standalone_history_if_allowed(
            &dir,
            "https://docs.rs/zenko?token=secret999&q=browser",
            "Zenko Docs",
            Some("https://duckduckgo.com/?q=zenko"),
            true,
            true,
            false,
            false
        ));
        let raw = std::fs::read_to_string(&hist_file).expect("read history");
        assert!(raw.contains("https://docs.rs/zenko?q=browser"));
        assert!(!raw.contains("secret999"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn internal_message_gate_allows_only_zenko_internal_uris() {
        assert!(is_trusted_internal_uri("zenko://home"));
        assert!(is_trusted_internal_uri("zenko://bookmarks"));
        assert!(is_trusted_internal_uri("zenko://settings"));
        assert!(is_trusted_internal_uri("zenko://crash"));
        assert!(is_trusted_internal_uri("zenko://crash?tab=wk-tab-2"));
        assert!(is_trusted_internal_uri("zenko://devtools"));
        assert!(!is_trusted_internal_uri("https://example.com/zenko://settings"));
        assert!(!is_trusted_internal_uri("http://localhost:3000/"));
        assert!(!is_trusted_internal_uri("about:blank"));

        assert_eq!(parse_zenko_scheme_host("zenko://settings"), "settings");
        assert_eq!(parse_zenko_scheme_host("zenko://crash?tab=wk-tab-3"), "crash");
        assert_eq!(parse_zenko_scheme_host("zenko://home/#top"), "home");
        assert_eq!(
            parse_zenko_query_param("zenko://crash?tab=wk-tab-3&x=1", "tab"),
            Some("wk-tab-3")
        );
        assert_eq!(parse_zenko_query_param("zenko://crash", "tab"), None);
        assert_eq!(
            BridgeInjectionMode::HumanLightweight.as_str(),
            "human_lightweight"
        );
        assert_eq!(BridgeInjectionMode::FullAgent.as_str(), "full_agent");
        assert!(expr_requires_full_agent_bridge("window.__zbrowser.info()"));
        assert!(expr_requires_full_agent_bridge("window.__zbrowser"));
        assert!(!expr_requires_full_agent_bridge("window.__zbrowser_core.setTabMuted(true)"));
        assert!(!expr_requires_full_agent_bridge("document.title"));
    }

    #[test]
    fn palette_shape_parser_filters_invalid_and_keeps_pill_and_results_card() {
        let raw = vec![
            json!({ "x": 18.0, "y": 10.0, "w": 488.0, "h": 48.0, "r": 24.0 }),
            json!({ "x": 18.0, "y": 70.0, "w": 488.0, "h": 212.0, "r": 16.0 }),
            json!({ "x": 0.0, "y": 0.0, "w": 0.5, "h": 10.0, "r": 4.0 }),
        ];
        let parsed = parse_palette_shape_rects(&raw);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].r, 24.0);
        assert_eq!(parsed[1].y, 70.0);
        assert_eq!(parsed[1].r, 16.0);
    }

    #[test]
    fn idle_aux_view_reaper_respects_open_animating_grace_and_force_trim() {
        let balanced_grace = aux_view_reap_grace_secs("balanced");
        let max_grace = aux_view_reap_grace_secs("maximum");
        assert_eq!(balanced_grace, ZBROWSER_AUX_VIEW_IDLE_REAP_SECS);
        assert_eq!(max_grace, ZBROWSER_AUX_VIEW_IDLE_REAP_MAX_SAVER_SECS);
        assert!(max_grace < balanced_grace);

        // Missing view, open view, or view mid-animation must never be reaped — even on force trim.
        assert!(!should_reap_idle_aux_view(false, false, false, Some(999), balanced_grace, true));
        assert!(!should_reap_idle_aux_view(true, true, false, Some(999), balanced_grace, true));
        assert!(!should_reap_idle_aux_view(true, false, true, Some(999), balanced_grace, true));

        // Within grace window: kept warm for instant reopen unless explicit trim_memory forces reap.
        assert!(!should_reap_idle_aux_view(true, false, false, Some(balanced_grace - 1), balanced_grace, false));
        assert!(!should_reap_idle_aux_view(true, false, false, None, balanced_grace, false));
        assert!(should_reap_idle_aux_view(true, false, false, Some(0), balanced_grace, true));

        // Past grace window: reaped automatically by the idle background tick.
        assert!(should_reap_idle_aux_view(true, false, false, Some(balanced_grace), balanced_grace, false));
        assert!(should_reap_idle_aux_view(true, false, false, Some(max_grace), max_grace, false));
    }

    #[test]
    fn decide_policy_rewrite_guards_iframes_and_allows_top_level_loads() {
        // Post-commit automatic iframe navigation MUST NEVER clobber the parent tab.
        assert!(!should_rewrite_navigation_policy(
            WEBKIT_NAVIGATION_TYPE_OTHER,
            false,
            false,
            "",
            true,
        ));
        assert!(!should_rewrite_navigation_policy(
            WEBKIT_NAVIGATION_TYPE_OTHER,
            false,
            true,
            "",
            true,
        ));
        // Named subframe targets must never rewrite the top frame.
        assert!(!should_rewrite_navigation_policy(
            WEBKIT_NAVIGATION_TYPE_LINK_CLICKED,
            true,
            false,
            "ad_iframe_1",
            true,
        ));
        // Explicit top-frame user clicks rewrite cleanly.
        assert!(should_rewrite_navigation_policy(
            WEBKIT_NAVIGATION_TYPE_LINK_CLICKED,
            true,
            false,
            "",
            true,
        ));
        assert!(should_rewrite_navigation_policy(
            WEBKIT_NAVIGATION_TYPE_LINK_CLICKED,
            true,
            false,
            "_top",
            true,
        ));
        // Pre-commit top-level redirects & initial loads rewrite cleanly before subframes can exist.
        assert!(should_rewrite_navigation_policy(
            WEBKIT_NAVIGATION_TYPE_OTHER,
            false,
            true,
            "",
            false,
        ));
        assert!(should_rewrite_navigation_policy(
            WEBKIT_NAVIGATION_TYPE_OTHER,
            false,
            false,
            "",
            false,
        ));
    }

    #[test]
    fn nav_overlay_anim_smoothly_tracks_progress_fades_and_parks_at_zero_cpu() {
        let mut anim = NavOverlayAnim::new();
        assert!(!anim.is_active());

        anim.start_loading(ZBROWSER_NAV_PROGRESS_INITIAL);
        assert!(anim.is_active());
        assert!(anim.step(16.67));
        assert!(anim.displayed_progress > 0.05);
        assert!(anim.progress_alpha > 0.7);

        anim.set_target_progress(0.75);
        for _ in 0..8 {
            assert!(anim.step(16.67));
        }
        assert!(anim.displayed_progress > 0.55);

        anim.trigger_veil(1.0, ZBROWSER_NAV_TRANSITION_MS);
        assert!(anim.visual_veil_alpha() > 0.9);
        anim.finish_loading();

        let mut steps = 0;
        while anim.step(16.67) && steps < 120 {
            steps += 1;
        }
        assert!(steps < 60, "overlay should finish gliding & fading smoothly in <1s");
        assert!(!anim.is_active());
        assert_eq!(anim.progress_alpha, 0.0);
        assert_eq!(anim.veil_alpha, 0.0);
    }

    #[test]
    fn cancelled_load_errors_and_preferred_languages_are_classified_cleanly() {
        assert!(is_cancelled_load_error(WEBKIT_NETWORK_ERROR_CANCELLED, ""));
        assert!(is_cancelled_load_error(WEBKIT_POLICY_ERROR_INTERRUPTED, ""));
        assert!(is_cancelled_load_error(WEBKIT_PLUGIN_ERROR_WILL_HANDLE_LOAD, ""));
        assert!(is_cancelled_load_error(99, "load request was cancelled"));
        assert!(!is_cancelled_load_error(2, "error resolving hostname"));

        assert_eq!(
            detect_preferred_languages_from_raw("en_US.UTF-8"),
            vec!["en-US", "en"]
        );
        assert_eq!(
            detect_preferred_languages_from_raw("de_DE.UTF-8"),
            vec!["de-DE", "de", "en"]
        );
        assert_eq!(
            detect_preferred_languages_from_raw("C"),
            vec!["en-US", "en"]
        );
        assert!(is_trusted_internal_uri("zenko://error"));
        assert!(is_trusted_internal_uri("zenko://error?tab=wk-tab-1"));
    }
}
