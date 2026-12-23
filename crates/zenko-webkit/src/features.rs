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
