//! Linux GTK3 desktop clipboard helpers + re-exports of cross-platform Command Palette ranker.

#![cfg(target_os = "linux")]

use crate::ffi::WebKitApi;
use libc::c_void;

pub use zenko_ui::palette_ranker::{
    OpenTabSnapshot, PaletteItem, PaletteItemKind, TabContextAction, rank_palette_items,
};

/// Copies UTF-8 text into the default GTK3 clipboard cleanly (`Ctrl+Shift+C` Clean Link).
pub fn copy_text_to_clipboard(api: &WebKitApi, text: &str) -> bool {
    let (Some(disp_fn), Some(cb_get), Some(cb_set)) = (
        api.gdk_display_get_default,
        api.gtk_clipboard_get_default,
        api.gtk_clipboard_set_text,
    ) else {
        return false;
    };
    unsafe {
        let disp = disp_fn();
        if disp.is_null() {
            return false;
        }
        let cb = cb_get(disp);
        if cb.is_null() {
            return false;
        }
        let c_txt = WebKitApi::cstring(text);
        cb_set(cb, c_txt.as_ptr(), -1);
        if let Some(store_fn) = api.gtk_clipboard_store {
            store_fn(cb);
        }
        true
    }
}

struct SecretClipboardClearCtx {
    api: WebKitApi,
    expected_sha256: String,
}

extern "C" fn on_secret_clipboard_autoclear(user_data: *mut c_void) -> libc::c_int {
    if user_data.is_null() {
        return 0;
    }
    let ctx = unsafe { Box::from_raw(user_data as *mut SecretClipboardClearCtx) };
    let (Some(disp_fn), Some(cb_get), Some(cb_set)) = (
        ctx.api.gdk_display_get_default,
        ctx.api.gtk_clipboard_get_default,
        ctx.api.gtk_clipboard_set_text,
    ) else {
        return 0;
    };
    unsafe {
        let disp = disp_fn();
        if disp.is_null() {
            return 0;
        }
        let cb = cb_get(disp);
        if cb.is_null() {
            return 0;
        }
        // Only wipe the clipboard if its current text STILL hashes to the secret we copied,
        // so we never clobber something else the user copied in the meantime.
        let should_clear = match ctx.api.gtk_clipboard_wait_for_text {
            Some(wait_fn) => {
                let raw = wait_fn(cb);
                if raw.is_null() {
                    false
                } else {
                    let matches = std::ffi::CStr::from_ptr(raw)
                        .to_str()
                        .ok()
                        .is_some_and(|s| {
                            zenko_browser_core::sha256_hex(s.as_bytes()) == ctx.expected_sha256
                        });
                    (ctx.api.g_free)(raw as *mut c_void);
                    matches
                }
            }
            None => true,
        };
        if should_clear {
            let empty = WebKitApi::cstring("");
            cb_set(cb, empty.as_ptr(), 0);
            if let Some(clear_fn) = ctx.api.gtk_clipboard_clear {
                clear_fn(cb);
            }
        }
    }
    0 // G_SOURCE_REMOVE (one-shot)
}

/// Copies a sensitive secret (password or live TOTP code) to the GTK3 clipboard WITHOUT
/// calling `gtk_clipboard_store` (minimizing clipboard-manager persistence) and schedules
/// a one-shot GLib timer that wipes the clipboard after `clear_secs` seconds if unchanged.
/// Only the SHA-256 hash is kept in the timer closure — never the raw secret!
pub fn copy_secret_to_clipboard_with_autoclear(
    api: WebKitApi,
    secret: &str,
    clear_secs: u32,
) -> bool {
    let (Some(disp_fn), Some(cb_get), Some(cb_set)) = (
        api.gdk_display_get_default,
        api.gtk_clipboard_get_default,
        api.gtk_clipboard_set_text,
    ) else {
        return false;
    };
    unsafe {
        let disp = disp_fn();
        if disp.is_null() {
            return false;
        }
        let cb = cb_get(disp);
        if cb.is_null() {
            return false;
        }
        let c_txt = WebKitApi::cstring(secret);
        cb_set(cb, c_txt.as_ptr(), -1);
        let delay_ms = (clear_secs as u64).clamp(5, 300).saturating_mul(1000) as libc::c_uint;
        let ctx = Box::new(SecretClipboardClearCtx {
            api,
            expected_sha256: zenko_browser_core::sha256_hex(secret.as_bytes()),
        });
        (api.g_timeout_add_full)(
            0,
            delay_ms,
            on_secret_clipboard_autoclear,
            Box::into_raw(ctx) as *mut c_void,
            None,
        );
        true
    }
}

/// Copies a live Cairo image surface directly into the default GTK3 clipboard as a `GdkPixbuf`.
pub fn copy_cairo_surface_to_clipboard(api: &WebKitApi, surface: *mut c_void) -> bool {
    if surface.is_null() {
        return false;
    }
    let (
        Some(disp_fn),
        Some(cb_get),
        Some(cb_set_img),
        Some(from_surf),
        Some(get_w),
        Some(get_h),
    ) = (
        api.gdk_display_get_default,
        api.gtk_clipboard_get_default,
        api.gtk_clipboard_set_image,
        api.gdk_pixbuf_get_from_surface,
        api.cairo_image_surface_get_width,
        api.cairo_image_surface_get_height,
    ) else {
        return false;
    };
    unsafe {
        let w = get_w(surface);
        let h = get_h(surface);
        if w <= 0 || h <= 0 {
            return false;
        }
        let disp = disp_fn();
        if disp.is_null() {
            return false;
        }
        let cb = cb_get(disp);
        if cb.is_null() {
            return false;
        }
        let pb = from_surf(surface, 0, 0, w, h);
        if pb.is_null() {
            return false;
        }
        cb_set_img(cb, pb);
        if let Some(store_fn) = api.gtk_clipboard_store {
            store_fn(cb);
        }
        (api.g_object_unref)(pb);
        true
    }
}
