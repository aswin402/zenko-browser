//! Tiny pure-Rust WebKit2GTK 4.1 `WebKitWebExtension` (`libzenko_webext.so`) providing:
//! 1. Synchronous `WebKitWebPage::send-request` URI rewriting (`https://<public-cdn>/...` ->
//!    `zenko-cdn://v1/<cache_key>`) whenever a verified asset is present in the read-only
//!    sandbox-bound LocalCDN cache directory — zero network leaks, exact `<script>` order preserved.
//! 2. Automatic `libsoup3` metadata stripping (`Referer`, `Origin`, `Cookie`, `X-Client-Data`) on
//!    uncached public CDN requests so fallback fetches never leak cross-site browsing identity.
//!
//! Resolves WebKit2GTK / GLib / libsoup3 symbols dynamically from the host WebProcess via
//! `dlsym(RTLD_DEFAULT, ...)` with zero compile-time C linkage dependencies.

#![cfg(target_os = "linux")]

use libc::{RTLD_DEFAULT, c_char, c_int, c_ulong, c_void, dlsym};
use std::ffi::{CStr, CString};
use std::path::PathBuf;
use std::ptr;
use std::sync::OnceLock;
use zenko_browser_core::{
    GoogleFontsMode, ZBROWSER_LOCAL_CDN_STRIP_HEADERS, local_cdn_cache_path, match_local_cdn_url,
};

type GSignalConnectDataFn = unsafe extern "C" fn(
    *mut c_void,
    *const c_char,
    *const c_void,
    *mut c_void,
    *const c_void,
    c_int,
) -> c_ulong;
type GVariantGetStringFn = unsafe extern "C" fn(*mut c_void, *mut usize) -> *const c_char;
type WebKitUriRequestGetUriFn = unsafe extern "C" fn(*mut c_void) -> *const c_char;
type WebKitUriRequestSetUriFn = unsafe extern "C" fn(*mut c_void, *const c_char);
type WebKitUriRequestGetHeadersFn = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type SoupHeadersRemoveFn = unsafe extern "C" fn(*mut c_void, *const c_char);

#[derive(Clone, Copy)]
struct ExtSyms {
    g_signal_connect_data: GSignalConnectDataFn,
    g_variant_get_string: Option<GVariantGetStringFn>,
    webkit_uri_request_get_uri: WebKitUriRequestGetUriFn,
    webkit_uri_request_set_uri: WebKitUriRequestSetUriFn,
    webkit_uri_request_get_http_headers: Option<WebKitUriRequestGetHeadersFn>,
    soup_message_headers_remove: Option<SoupHeadersRemoveFn>,
}

struct ExtConfig {
    enabled: bool,
    strip_metadata: bool,
    google_fonts_mode: GoogleFontsMode,
    data_dir: PathBuf,
    syms: ExtSyms,
}

static EXT_CFG: OnceLock<ExtConfig> = OnceLock::new();

unsafe fn resolve_sym<T>(name: &[u8]) -> Option<T> {
    let ptr = unsafe { dlsym(RTLD_DEFAULT, name.as_ptr() as *const c_char) };
    if ptr.is_null() {
        None
    } else {
        Some(unsafe { std::mem::transmute_copy(&ptr) })
    }
}

fn load_syms() -> Option<ExtSyms> {
    unsafe {
        Some(ExtSyms {
            g_signal_connect_data: resolve_sym(b"g_signal_connect_data\0")?,
            g_variant_get_string: resolve_sym(b"g_variant_get_string\0"),
            webkit_uri_request_get_uri: resolve_sym(b"webkit_uri_request_get_uri\0")?,
            webkit_uri_request_set_uri: resolve_sym(b"webkit_uri_request_set_uri\0")?,
            webkit_uri_request_get_http_headers: resolve_sym(
                b"webkit_uri_request_get_http_headers\0",
            ),
            soup_message_headers_remove: resolve_sym(b"soup_message_headers_remove\0"),
        })
    }
}

fn parse_init_config(raw: &str) -> (bool, bool, GoogleFontsMode, PathBuf) {
    let mut enabled = true;
    let mut strip_metadata = true;
    let mut gfonts = GoogleFontsMode::LocalCache;
    let mut dir = PathBuf::new();
    for pair in raw.split('\n') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        match k.trim() {
            "enabled" => enabled = v.trim() == "1" || v.trim().eq_ignore_ascii_case("true"),
            "strip" => strip_metadata = v.trim() == "1" || v.trim().eq_ignore_ascii_case("true"),
            "gfonts" => gfonts = GoogleFontsMode::from_str_lossy(v),
            "data_dir" => dir = PathBuf::from(v.trim()),
            _ => {}
        }
    }
    (enabled, strip_metadata, gfonts, dir)
}

unsafe extern "C" fn on_send_request(
    _web_page: *mut c_void,
    request: *mut c_void,
    _redirected_response: *mut c_void,
    _user_data: *mut c_void,
) -> c_int {
    let Some(cfg) = EXT_CFG.get() else {
        return 0;
    };
    if !cfg.enabled || request.is_null() {
        return 0;
    }
    let uri_ptr = unsafe { (cfg.syms.webkit_uri_request_get_uri)(request) };
    if uri_ptr.is_null() {
        return 0;
    }
    let Ok(uri) = unsafe { CStr::from_ptr(uri_ptr) }.to_str() else {
        return 0;
    };
    let Some(matched) = match_local_cdn_url(uri, cfg.google_fonts_mode) else {
        return 0;
    };

    // Fast synchronous local rewrite when the verified asset is cached in the read-only LocalCDN dir.
    if !cfg.data_dir.as_os_str().is_empty()
        && let Some(cache_file) = local_cdn_cache_path(&cfg.data_dir, &matched.cache_key)
        && cache_file.is_file()
        && let Ok(c_local) = CString::new(matched.local_uri())
    {
        unsafe { (cfg.syms.webkit_uri_request_set_uri)(request, c_local.as_ptr()) };
        return 0;
    }

    // Fallback network fetch: strip identifying cross-site headers (`Referer`, `Origin`, `Cookie`).
    if cfg.strip_metadata
        && let (Some(get_hdrs), Some(rm_hdr)) = (
            cfg.syms.webkit_uri_request_get_http_headers,
            cfg.syms.soup_message_headers_remove,
        )
    {
        let headers = unsafe { get_hdrs(request) };
        if !headers.is_null() {
            for &h in ZBROWSER_LOCAL_CDN_STRIP_HEADERS {
                if let Ok(c_hdr) = CString::new(h) {
                    unsafe { rm_hdr(headers, c_hdr.as_ptr()) };
                }
            }
        }
    }
    0
}

unsafe extern "C" fn on_page_created(
    _extension: *mut c_void,
    web_page: *mut c_void,
    _user_data: *mut c_void,
) {
    let Some(cfg) = EXT_CFG.get() else {
        return;
    };
    if web_page.is_null() {
        return;
    }
    let sig = b"send-request\0";
    unsafe {
        (cfg.syms.g_signal_connect_data)(
            web_page,
            sig.as_ptr() as *const c_char,
            on_send_request as *const c_void,
            ptr::null_mut(),
            ptr::null(),
            0,
        );
    }
}

/// Official WebKit2GTK WebExtension entry point invoked inside each WebProcess.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn webkit_web_extension_initialize_with_user_data(
    extension: *mut c_void,
    user_data: *mut c_void,
) {
    if extension.is_null() {
        return;
    }
    let Some(syms) = load_syms() else {
        return;
    };
    let mut raw_cfg = String::new();
    if !user_data.is_null()
        && let Some(get_str) = syms.g_variant_get_string
    {
        let mut len: usize = 0;
        let ptr = unsafe { get_str(user_data, &mut len) };
        if !ptr.is_null()
            && let Ok(s) = unsafe { CStr::from_ptr(ptr) }.to_str()
        {
            raw_cfg = s.to_string();
        }
    }
    let (enabled, strip_metadata, google_fonts_mode, data_dir) = parse_init_config(&raw_cfg);
    let _ = EXT_CFG.set(ExtConfig {
        enabled,
        strip_metadata,
        google_fonts_mode,
        data_dir,
        syms,
    });
    let sig = b"page-created\0";
    unsafe {
        (syms.g_signal_connect_data)(
            extension,
            sig.as_ptr() as *const c_char,
            on_page_created as *const c_void,
            ptr::null_mut(),
            ptr::null(),
            0,
        );
    }
}
