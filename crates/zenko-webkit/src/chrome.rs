//! Minimal theme-matched GTK3 window chrome for Zenko Browser (`zenko-webkit`).
//! Strictly inherits Zenko's active 60/30/10 theme (`bg` / `surface` / `accent`) via `GtkCssProvider`
//! with sleek minimal navigation, live page title, Take-Over pill, DevTools toggle, and custom
//! minimize (`—`), maximize/restore (`□`), and close (`×`) controls.

#![cfg(target_os = "linux")]

use crate::ffi::{
    GDK_2BUTTON_PRESS, GDK_BUTTON_PRESS, GDK_BUTTON_PRESS_MASK, GDK_CROSSING_NORMAL,
    GDK_ENTER_NOTIFY_MASK, GDK_GRAVITY_NORTH_WEST, GDK_GRAVITY_SOUTH_WEST, GDK_INTERP_BILINEAR,
    GDK_LEAVE_NOTIFY_MASK, GDK_NOTIFY_INFERIOR, GDK_POINTER_MOTION_MASK, GList, GTK_ALIGN_CENTER,
    GTK_ALIGN_FILL, GTK_ALIGN_START, GTK_FILE_CHOOSER_ACTION_OPEN, GTK_ORIENTATION_HORIZONTAL,
    GTK_ORIENTATION_VERTICAL, GTK_POLICY_AUTOMATIC, GTK_POLICY_NEVER, GTK_RESPONSE_ACCEPT,
    GTK_RESPONSE_CANCEL, GTK_STYLE_PROVIDER_PRIORITY_USER, GdkEventButton, GdkEventCrossing,
    GtkTreeIter, PANGO_ELLIPSIZE_END, WebKitApi,
};
use crate::icons::{ChromeIcon, render_gtk_icon_svg};
use libc::{c_int, c_void};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::ptr;
use zenko_browser_core::{
    BookmarkSortMode, BrowserBookmark, BrowserThemeColors, BrowserWorkspace, ChromeSearchBarConfig,
    ChromeTabsConfig, CustomBang, ShellAnimLayer, ShellBackgroundConfig, SitePermissionsStore,
    ZBROWSER_APP_ID, ZBROWSER_APP_NAME, ZBROWSER_BOOKMARKS_PAGE_URI, ZBROWSER_CONTAINER_PRESETS,
    ZBROWSER_DEFAULT_FONT_PRESET, ZBROWSER_DEFAULT_ICON_PACK, ZBROWSER_DESKTOP_BINARY,
    ZBROWSER_DESKTOP_CATEGORIES, ZBROWSER_DESKTOP_COMMENT, ZBROWSER_DESKTOP_GENERIC_NAME,
    ZBROWSER_DESKTOP_MIME_TYPES, ZBROWSER_DEVTOOLS_MIN_PANE_PX, ZBROWSER_DEVTOOLS_MIN_VIEWPORT_PX,
    ZBROWSER_FAVICON_SIZE_PX, ZBROWSER_HISTORY_PAGE_URI, ZBROWSER_NAV_PROGRESS_BAR_HEIGHT_PX,
    ZBROWSER_NAV_VEIL_MAX_ALPHA, ZBROWSER_PALETTE_FLOAT_TOP_PX, ZBROWSER_PALETTE_FLOAT_WIDTH_PX,
    ZBROWSER_SCREENSHOT_MODES, ZBROWSER_SCROLLBAR_THUMB_MAX_PX, ZBROWSER_SCROLLBAR_THUMB_MIN_PX,
    ZBROWSER_SCROLLBAR_WIDTH_PX, ZBROWSER_SETTINGS_PAGE_URI, ZBROWSER_SHELL_BG_GRADIENTS,
    ZBROWSER_SIDEBAR_HOTEDGE_PX, ZBROWSER_SIDEBAR_WIDTH_PX, ZBROWSER_SITE_PERMISSION_KEYS,
    ZBROWSER_START_PAGE_URI, ZBROWSER_TOP_DRAG_STRIP_PX, ZBROWSER_VIEWPORT_CORNER_RADIUS_PX,
    find_browser_search_engine, find_container_preset, find_font_preset, parse_hex_rgb,
    resolve_bang_template, sort_bookmarks,
};
#[cfg(test)]
use zenko_browser_core::ZBROWSER_DEFAULT_SEARCH_ENGINE;

pub const ZENKO_BROWSER_ICON_PNG: &[u8] = include_bytes!("../../../assets/zenko-browser-icon.png");

fn xdg_data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".local").join("share"))
        })
}

fn user_local_bin_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|h| PathBuf::from(h).join(".local").join("bin"))
}

/// Builds a freedesktop.org `.desktop` entry for standalone desktop Zenko Browser.
pub fn build_standalone_desktop_entry(exec_bin: &Path, icon_path: &Path) -> String {
    let exec_str = exec_bin.display();
    let icon_str = icon_path.display();
    format!(
        "[Desktop Entry]\n\
Version=1.0\n\
Type=Application\n\
Name={ZBROWSER_APP_NAME}\n\
GenericName={ZBROWSER_DESKTOP_GENERIC_NAME}\n\
Comment={ZBROWSER_DESKTOP_COMMENT}\n\
Exec=\"{exec_str}\" %U\n\
Icon={icon_str}\n\
Terminal=false\n\
StartupNotify=true\n\
StartupWMClass={ZBROWSER_APP_ID}\n\
Categories={ZBROWSER_DESKTOP_CATEGORIES}\n\
MimeType={ZBROWSER_DESKTOP_MIME_TYPES}\n\
Actions=new-window;private-window;\n\
\n\
[Desktop Action new-window]\n\
Name=New Window\n\
Exec=\"{exec_str}\" --new-window\n\
\n\
[Desktop Action private-window]\n\
Name=New Private Window\n\
Exec=\"{exec_str}\" --private\n"
    )
}

/// Writes the embedded Zenko Browser icon & `.desktop` entry into the user's XDG data dir
/// (`~/.local/share/{icons/hicolor/256x256/apps,applications}/`) so Wayland compositors
/// (KDE/GNOME/Hyprland) and X11 docks display the Zenko Fox-Z app icon automatically.
/// Non-destructive: preserves an already-installed visible standalone `.desktop` entry.
pub fn install_xdg_app_icon_and_desktop() {
    let Some(xdg_data) = xdg_data_home() else {
        return;
    };
    let icon_dir = xdg_data.join("icons").join("hicolor").join("256x256").join("apps");
    let icon_path = icon_dir.join(format!("{ZBROWSER_APP_ID}.png"));
    let needs_icon = std::fs::metadata(&icon_path)
        .map(|m| m.len() != ZENKO_BROWSER_ICON_PNG.len() as u64)
        .unwrap_or(true);
    if needs_icon && std::fs::create_dir_all(&icon_dir).is_ok() {
        let _ = std::fs::write(&icon_path, ZENKO_BROWSER_ICON_PNG);
    }

    let apps_dir = xdg_data.join("applications");
    let desktop_path = apps_dir.join(format!("{ZBROWSER_APP_ID}.desktop"));
    // Never downgrade a full launcher-visible standalone desktop installation back to NoDisplay.
    if let Ok(existing) = std::fs::read_to_string(&desktop_path)
        && existing.contains("Exec=")
        && !existing.contains("NoDisplay=true")
    {
        return;
    }
    let desktop_body = format!(
        "[Desktop Entry]\nType=Application\nName={ZBROWSER_APP_NAME}\nIcon={icon_path}\nStartupWMClass={ZBROWSER_APP_ID}\nCategories={ZBROWSER_DESKTOP_CATEGORIES}\nNoDisplay=true\n",
        icon_path = icon_path.display()
    );
    let needs_desktop = std::fs::read_to_string(&desktop_path)
        .map(|cur| cur != desktop_body)
        .unwrap_or(true);
    if needs_desktop && std::fs::create_dir_all(&apps_dir).is_ok() {
        let _ = std::fs::write(&desktop_path, desktop_body);
    }
}

/// Installs `zenko-browser` as a first-class standalone desktop browser for the current user:
/// copies/links the binary to `~/.local/bin/zenko-browser`, installs the 256×256 hicolor icon,
/// registers `~/.local/share/applications/zenko-browser.desktop` with `http`/`https` MIME types,
/// and optionally sets Zenko Browser as the system default browser (`--set-default`).
pub fn install_standalone_desktop_app(
    source_bin: &Path,
    set_default: bool,
) -> Result<Value, String> {
    install_standalone_desktop_app_with_progress(source_bin, set_default, |_| {})
}

/// Same as [`install_standalone_desktop_app`], emitting live `TuiStepEvent` progress updates
/// for interactive `cargo-pretty`-style TUI rendering.
pub fn install_standalone_desktop_app_with_progress<F>(
    source_bin: &Path,
    set_default: bool,
    on_step: F,
) -> Result<Value, String>
where
    F: Fn(crate::tui::TuiStepEvent),
{
    use crate::tui::TuiStepEvent;

    on_step(TuiStepEvent::Start {
        index: 0,
        detail: "XDG_DATA_HOME + ~/.local/bin".into(),
    });
    let xdg_data = xdg_data_home().ok_or_else(|| {
        let msg = "cannot resolve XDG_DATA_HOME / HOME for desktop install".to_string();
        on_step(TuiStepEvent::Fail {
            index: 0,
            detail: msg.clone(),
        });
        msg
    })?;
    let bin_dir = user_local_bin_dir().ok_or_else(|| {
        let msg = "cannot resolve ~/.local/bin for binary install".to_string();
        on_step(TuiStepEvent::Fail {
            index: 0,
            detail: msg.clone(),
        });
        msg
    })?;
    std::fs::create_dir_all(&bin_dir).map_err(|e| {
        let msg = format!("failed to create {}: {e}", bin_dir.display());
        on_step(TuiStepEvent::Fail {
            index: 0,
            detail: msg.clone(),
        });
        msg
    })?;
    on_step(TuiStepEvent::Done {
        index: 0,
        detail: bin_dir.display().to_string(),
    });

    let installed_bin = bin_dir.join(ZBROWSER_DESKTOP_BINARY);
    on_step(TuiStepEvent::Start {
        index: 1,
        detail: installed_bin.display().to_string(),
    });
    let src_canon = std::fs::canonicalize(source_bin).unwrap_or_else(|_| source_bin.to_path_buf());
    let dst_canon = std::fs::canonicalize(&installed_bin).ok();
    if dst_canon.as_ref() != Some(&src_canon) {
        let tmp_bin = bin_dir.join(format!(".{ZBROWSER_DESKTOP_BINARY}.tmp.{}", std::process::id()));
        std::fs::copy(&src_canon, &tmp_bin).map_err(|e| {
            let msg = format!("failed to copy {}: {e}", src_canon.display());
            on_step(TuiStepEvent::Fail {
                index: 1,
                detail: msg.clone(),
            });
            msg
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp_bin, std::fs::Permissions::from_mode(0o755));
        }
        std::fs::rename(&tmp_bin, &installed_bin).map_err(|e| {
            let msg = format!("failed to install {}: {e}", installed_bin.display());
            on_step(TuiStepEvent::Fail {
                index: 1,
                detail: msg.clone(),
            });
            msg
        })?;
    }
    // Also install the companion LocalCDN WebKit WebExtension (`libzenko_webext.so`) when built
    // beside `zenko-browser` so installed launches get synchronous `zenko-cdn://` rewriting.
    if let Some(src_dir) = src_canon.parent() {
        let src_ext = src_dir.join(zenko_browser_core::ZBROWSER_LOCAL_CDN_WEBEXT_BASENAME);
        if src_ext.is_file() {
            let lib_dir = bin_dir
                .parent()
                .map(|p| p.join("lib").join("zenko-browser"))
                .unwrap_or_else(|| bin_dir.join("zenko-browser-lib"));
            if std::fs::create_dir_all(&lib_dir).is_ok() {
                let dst_ext = lib_dir.join(zenko_browser_core::ZBROWSER_LOCAL_CDN_WEBEXT_BASENAME);
                let tmp_ext = lib_dir.join(format!(
                    ".{}.tmp.{}",
                    zenko_browser_core::ZBROWSER_LOCAL_CDN_WEBEXT_BASENAME,
                    std::process::id()
                ));
                if std::fs::copy(&src_ext, &tmp_ext).is_ok() {
                    let _ = std::fs::rename(&tmp_ext, &dst_ext);
                }
            }
        }
    }
    let bin_size_kb = std::fs::metadata(&installed_bin)
        .map(|m| m.len() / 1024)
        .unwrap_or(0);
    on_step(TuiStepEvent::Done {
        index: 1,
        detail: format!("{} ({:.1} MB)", installed_bin.display(), (bin_size_kb as f64) / 1024.0),
    });

    let icon_dir = xdg_data.join("icons").join("hicolor").join("256x256").join("apps");
    let icon_path = icon_dir.join(format!("{ZBROWSER_APP_ID}.png"));
    on_step(TuiStepEvent::Start {
        index: 2,
        detail: icon_path.display().to_string(),
    });
    std::fs::create_dir_all(&icon_dir).map_err(|e| {
        let msg = format!("failed to create {}: {e}", icon_dir.display());
        on_step(TuiStepEvent::Fail {
            index: 2,
            detail: msg.clone(),
        });
        msg
    })?;
    std::fs::write(&icon_path, ZENKO_BROWSER_ICON_PNG).map_err(|e| {
        let msg = format!("failed to write {}: {e}", icon_path.display());
        on_step(TuiStepEvent::Fail {
            index: 2,
            detail: msg.clone(),
        });
        msg
    })?;
    on_step(TuiStepEvent::Done {
        index: 2,
        detail: icon_path.display().to_string(),
    });

    let apps_dir = xdg_data.join("applications");
    let desktop_path = apps_dir.join(format!("{ZBROWSER_APP_ID}.desktop"));
    on_step(TuiStepEvent::Start {
        index: 3,
        detail: desktop_path.display().to_string(),
    });
    std::fs::create_dir_all(&apps_dir).map_err(|e| {
        let msg = format!("failed to create {}: {e}", apps_dir.display());
        on_step(TuiStepEvent::Fail {
            index: 3,
            detail: msg.clone(),
        });
        msg
    })?;
    let desktop_body = build_standalone_desktop_entry(&installed_bin, &icon_path);
    std::fs::write(&desktop_path, desktop_body).map_err(|e| {
        let msg = format!("failed to write {}: {e}", desktop_path.display());
        on_step(TuiStepEvent::Fail {
            index: 3,
            detail: msg.clone(),
        });
        msg
    })?;
    on_step(TuiStepEvent::Done {
        index: 3,
        detail: desktop_path.display().to_string(),
    });

    // Best-effort refresh of XDG desktop & icon caches (ignore if tools absent).
    on_step(TuiStepEvent::Start {
        index: 4,
        detail: "update-desktop-database + gtk-update-icon-cache".into(),
    });
    let _ = std::process::Command::new("update-desktop-database")
        .arg(&apps_dir)
        .output();
    let _ = std::process::Command::new("gtk-update-icon-cache")
        .args(["-f", "-t"])
        .arg(xdg_data.join("icons").join("hicolor"))
        .output();
    on_step(TuiStepEvent::Done {
        index: 4,
        detail: "XDG caches synced".into(),
    });

    let default_set = if set_default {
        on_step(TuiStepEvent::Start {
            index: 5,
            detail: "xdg-settings default-web-browser".into(),
        });
        let desktop_id = format!("{ZBROWSER_APP_ID}.desktop");
        let applied = std::process::Command::new("xdg-settings")
            .args(["set", "default-web-browser", &desktop_id])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        on_step(TuiStepEvent::Done {
            index: 5,
            detail: match applied {
                true => desktop_id,
                false => "xdg-settings unavailable".into(),
            },
        });
        applied
    } else {
        on_step(TuiStepEvent::Skip {
            index: 5,
            detail: "pass --set-default to enable".into(),
        });
        false
    };

    Ok(json!({
        "ok": true,
        "binary_path": installed_bin.display().to_string(),
        "desktop_file": desktop_path.display().to_string(),
        "icon_path": icon_path.display().to_string(),
        "set_default_requested": set_default,
        "set_default_applied": default_set,
    }))
}

/// Removes the user's standalone desktop installation (`zenko-browser` binary, icon, `.desktop`)
/// without deleting any bookmarks, history, cookies, or SecretVault credentials.
pub fn uninstall_standalone_desktop_app() -> Result<Value, String> {
    uninstall_standalone_desktop_app_with_progress(|_| {})
}

/// Same as [`uninstall_standalone_desktop_app`], emitting live `TuiStepEvent` progress updates.
pub fn uninstall_standalone_desktop_app_with_progress<F>(on_step: F) -> Result<Value, String>
where
    F: Fn(crate::tui::TuiStepEvent),
{
    use crate::tui::TuiStepEvent;

    let mut removed = Vec::new();
    on_step(TuiStepEvent::Start {
        index: 0,
        detail: "~/.local/bin/zenko-browser".into(),
    });
    if let Some(bin_dir) = user_local_bin_dir() {
        let bin_path = bin_dir.join(ZBROWSER_DESKTOP_BINARY);
        if bin_path.exists() && std::fs::remove_file(&bin_path).is_ok() {
            let p = bin_path.display().to_string();
            removed.push(p.clone());
            on_step(TuiStepEvent::Done { index: 0, detail: p });
        } else {
            on_step(TuiStepEvent::Skip {
                index: 0,
                detail: "not installed".into(),
            });
        }
    } else {
        on_step(TuiStepEvent::Skip {
            index: 0,
            detail: "HOME unresolved".into(),
        });
    }

    if let Some(xdg_data) = xdg_data_home() {
        let apps_dir = xdg_data.join("applications");
        let desktop_path = apps_dir.join(format!("{ZBROWSER_APP_ID}.desktop"));
        on_step(TuiStepEvent::Start {
            index: 1,
            detail: desktop_path.display().to_string(),
        });
        if desktop_path.exists() && std::fs::remove_file(&desktop_path).is_ok() {
            let p = desktop_path.display().to_string();
            removed.push(p.clone());
            on_step(TuiStepEvent::Done { index: 1, detail: p });
        } else {
            on_step(TuiStepEvent::Skip {
                index: 1,
                detail: "not installed".into(),
            });
        }

        let icon_path = xdg_data
            .join("icons")
            .join("hicolor")
            .join("256x256")
            .join("apps")
            .join(format!("{ZBROWSER_APP_ID}.png"));
        on_step(TuiStepEvent::Start {
            index: 2,
            detail: icon_path.display().to_string(),
        });
        if icon_path.exists() && std::fs::remove_file(&icon_path).is_ok() {
            let p = icon_path.display().to_string();
            removed.push(p.clone());
            on_step(TuiStepEvent::Done { index: 2, detail: p });
        } else {
            on_step(TuiStepEvent::Skip {
                index: 2,
                detail: "not installed".into(),
            });
        }

        on_step(TuiStepEvent::Start {
            index: 3,
            detail: "update-desktop-database".into(),
        });
        let _ = std::process::Command::new("update-desktop-database")
            .arg(&apps_dir)
            .output();
        on_step(TuiStepEvent::Done {
            index: 3,
            detail: "XDG cache synced".into(),
        });
    } else {
        for idx in 1..=3 {
            on_step(TuiStepEvent::Skip {
                index: idx,
                detail: "XDG_DATA_HOME unresolved".into(),
            });
        }
    }
    Ok(json!({
        "ok": true,
        "removed": removed,
    }))
}

/// Decodes raw image/SVG bytes into a newly-referenced `GdkPixbuf*` (caller must `g_object_unref`).
fn decode_bytes_pixbuf(api: &WebKitApi, bytes: &[u8]) -> *mut c_void {
    let (Some(new_fn), Some(write_fn), Some(close_fn), Some(get_fn)) = (
        api.gdk_pixbuf_loader_new,
        api.gdk_pixbuf_loader_write,
        api.gdk_pixbuf_loader_close,
        api.gdk_pixbuf_loader_get_pixbuf,
    ) else {
        return ptr::null_mut();
    };
    unsafe {
        let loader = new_fn();
        if loader.is_null() {
            return ptr::null_mut();
        }
        let mut err: *mut crate::ffi::GError = ptr::null_mut();
        let wrote = write_fn(loader, bytes.as_ptr(), bytes.len(), &mut err);
        if !err.is_null() {
            let _ = api.take_gerror(err);
            err = ptr::null_mut();
        }
        let closed = close_fn(loader, &mut err);
        if !err.is_null() {
            let _ = api.take_gerror(err);
        }
        let mut out = ptr::null_mut();
        if wrote != 0 && closed != 0 {
            let pb = get_fn(loader);
            if !pb.is_null() {
                if let Some(ref_fn) = api.g_object_ref {
                    let _ = ref_fn(pb);
                }
                out = pb;
            }
        }
        (api.g_object_unref)(loader);
        out
    }
}

/// Decodes the embedded PNG into a newly-referenced `GdkPixbuf*` (caller must `g_object_unref`).
fn decode_embedded_icon_pixbuf(api: &WebKitApi) -> *mut c_void {
    decode_bytes_pixbuf(api, ZENKO_BROWSER_ICON_PNG)
}

/// Renders an icon from the active vector pack onto a GTK3 button using pure in-process
/// Cairo vector drawing (`build_cairo_icon_image` — zero `gdk_pixbuf_loader` / `glycin-svg`),
/// falling back cleanly to `decode_bytes_pixbuf` or `fallback_glyph` only if Cairo is unavailable.
#[allow(clippy::too_many_arguments)]
fn set_button_svg_icon(
    api: &WebKitApi,
    btn: *mut c_void,
    pack_id: &str,
    icon: ChromeIcon,
    color_hex: &str,
    bg_hex: &str,
    size_px: u32,
    fallback_glyph: &str,
    text_label: Option<&str>,
) {
    if btn.is_null() {
        return;
    }
    if let Some(set_img) = api.gtk_button_set_image {
        let cairo_img = crate::cairo_icons::build_cairo_icon_image(
            api, pack_id, icon, color_hex, bg_hex, size_px,
        );
        if !cairo_img.is_null() {
            unsafe {
                set_img(btn, cairo_img);
                if let Some(always) = api.gtk_button_set_always_show_image {
                    always(btn, 1);
                }
                if let Some(set_lbl) = api.gtk_button_set_label {
                    let lbl = text_label.unwrap_or("");
                    let c = WebKitApi::cstring(lbl);
                    set_lbl(btn, c.as_ptr());
                }
            }
            return;
        }
    }
    let svg = render_gtk_icon_svg(pack_id, icon, color_hex, bg_hex, size_px);
    let pb = decode_bytes_pixbuf(api, svg.as_bytes());
    if !pb.is_null()
        && let (Some(img_new), Some(set_img)) = (api.gtk_image_new_from_pixbuf, api.gtk_button_set_image)
    {
        unsafe {
            let img = img_new(pb);
            (api.g_object_unref)(pb);
            if !img.is_null() {
                set_img(btn, img);
                if let Some(always) = api.gtk_button_set_always_show_image {
                    always(btn, 1);
                }
                if let Some(set_lbl) = api.gtk_button_set_label {
                    let lbl = text_label.unwrap_or("");
                    let c = WebKitApi::cstring(lbl);
                    set_lbl(btn, c.as_ptr());
                }
                return;
            }
        }
    } else if !pb.is_null() {
        unsafe { (api.g_object_unref)(pb) };
    }
    if let Some(set_img) = api.gtk_button_set_image {
        unsafe { set_img(btn, ptr::null_mut()) };
    }
    if let Some(set_lbl) = api.gtk_button_set_label {
        let lbl = match text_label {
            Some(t) if !t.is_empty() => format!("{fallback_glyph}{t}"),
            _ => fallback_glyph.to_string(),
        };
        let c = WebKitApi::cstring(&lbl);
        unsafe { set_lbl(btn, c.as_ptr()) };
    }
}

/// Cubic ease-out deceleration (`1 - (1 - t)^3`) for smooth sidebar and DevTools open curves.
pub fn ease_out_cubic(t: f64) -> f64 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

/// Smooth cubic ease-in-out curve for sidebar and DevTools close transitions.
pub fn ease_in_out_cubic(t: f64) -> f64 {
    let x = t.clamp(0.0, 1.0);
    match x < 0.5 {
        true => 4.0 * x * x * x,
        false => 1.0 - (-2.0 * x + 2.0).powi(3) / 2.0,
    }
}

/// Computes the clamped DevTools drawer thickness (height when bottom-docked, width when right-docked)
/// from the viewport span and stored page split ratio (`0.22..0.84`).
pub fn compute_devtools_pane_size(span: f64, split_ratio: f64) -> c_int {
    let min_pane = f64::from(ZBROWSER_DEVTOOLS_MIN_PANE_PX);
    let min_view = f64::from(ZBROWSER_DEVTOOLS_MIN_VIEWPORT_PX);
    let max_pane = (span - min_view).max(min_pane);
    let ratio = split_ratio.clamp(0.22, 0.84);
    (span * (1.0 - ratio)).round().clamp(min_pane, max_pane) as c_int
}

/// Applies the active vector icon pack across every GTK3 left-sidebar button live.
#[allow(clippy::too_many_arguments)]
pub fn apply_chrome_icons(
    api: &WebKitApi,
    handles: &ChromeHandles,
    theme: &BrowserThemeColors,
    icon_pack_id: &str,
    bookmarked: bool,
    bookmarks_panel_open: bool,
    sidebar_pinned: bool,
) {
    let bg = sanitize_css_color(&theme.bg, "#0a0a0b");
    let muted = sanitize_css_color(&theme.muted, "#a1a1aa");
    let accent = sanitize_css_color(&theme.accent, "#ea5829");
    let nav_color = &muted;

    set_button_svg_icon(api, handles.back_btn, icon_pack_id, ChromeIcon::Back, nav_color, &bg, 17, "‹", None);
    set_button_svg_icon(api, handles.forward_btn, icon_pack_id, ChromeIcon::Forward, nav_color, &bg, 17, "›", None);
    set_button_svg_icon(api, handles.reload_btn, icon_pack_id, ChromeIcon::Reload, nav_color, &bg, 15, "↻", None);
    set_button_svg_icon(api, handles.new_tab_btn, icon_pack_id, ChromeIcon::Plus, nav_color, &bg, 16, "+", None);
    set_button_svg_icon(
        api,
        handles.site_settings_btn,
        icon_pack_id,
        ChromeIcon::Sliders,
        nav_color,
        &bg,
        15,
        "⚙",
        None,
    );
    set_button_svg_icon(
        api,
        handles.bookmark_btn,
        icon_pack_id,
        match bookmarked {
            true => ChromeIcon::BookmarkFilled,
            false => ChromeIcon::Bookmark,
        },
        match bookmarked {
            true => &accent,
            false => nav_color,
        },
        &bg,
        16,
        match bookmarked {
            true => "★",
            false => "☆",
        },
        None,
    );
    set_button_svg_icon(api, handles.shield_btn, icon_pack_id, ChromeIcon::Shield, &accent, &bg, 16, "◈", None);
    set_button_svg_icon(api, handles.reader_btn, icon_pack_id, ChromeIcon::Reader, nav_color, &bg, 16, "▤", None);
    set_button_svg_icon(api, handles.screenshot_btn, icon_pack_id, ChromeIcon::Camera, nav_color, &bg, 16, "◎", None);
    set_button_svg_icon(api, handles.sidebar_history_btn, icon_pack_id, ChromeIcon::History, nav_color, &bg, 16, "✦", None);
    set_button_svg_icon(api, handles.compact_btn, icon_pack_id, ChromeIcon::Compact, nav_color, &bg, 16, "⛶", None);

    let takeover_active = !handles.takeover_btn.is_null()
        && api
            .gtk_toggle_button_get_active
            .map(|f| unsafe { f(handles.takeover_btn) != 0 })
            .unwrap_or(false);
    set_button_svg_icon(
        api,
        handles.takeover_btn,
        icon_pack_id,
        match takeover_active {
            true => ChromeIcon::Play,
            false => ChromeIcon::Pause,
        },
        match takeover_active {
            true => &bg,
            false => nav_color,
        },
        &bg,
        15,
        match takeover_active {
            true => "▶",
            false => "⏸",
        },
        None,
    );

    if theme.window_controls.trim() == "macos_dots" {
        for (btn, glyph) in [
            (handles.win_min_btn, "—"),
            (handles.win_max_btn, "□"),
            (handles.win_close_btn, "×"),
        ] {
            if !btn.is_null() {
                if let Some(set_img) = api.gtk_button_set_image {
                    unsafe { set_img(btn, ptr::null_mut()) };
                }
                if let Some(set_lbl) = api.gtk_button_set_label {
                    let c = WebKitApi::cstring(glyph);
                    unsafe { set_lbl(btn, c.as_ptr()) };
                }
            }
        }
    } else {
        set_button_svg_icon(api, handles.win_min_btn, icon_pack_id, ChromeIcon::WinMin, nav_color, &bg, 14, "—", None);
        set_button_svg_icon(api, handles.win_max_btn, icon_pack_id, ChromeIcon::WinMax, nav_color, &bg, 13, "□", None);
        set_button_svg_icon(api, handles.win_close_btn, icon_pack_id, ChromeIcon::WinClose, nav_color, &bg, 14, "×", None);
    }

    set_button_svg_icon(api, handles.sidebar_home_btn, icon_pack_id, ChromeIcon::Home, nav_color, &bg, 16, "⌂", None);
    set_button_svg_icon(api, handles.sidebar_new_tab_btn, icon_pack_id, ChromeIcon::Plus, nav_color, &bg, 17, "+", None);
    set_button_svg_icon(
        api,
        handles.sidebar_bm_action_btn,
        icon_pack_id,
        ChromeIcon::Bookmarks,
        match bookmarks_panel_open {
            true => &accent,
            false => nav_color,
        },
        &bg,
        17,
        "★",
        None,
    );
    set_button_svg_icon(api, handles.sidebar_find_btn, icon_pack_id, ChromeIcon::Command, nav_color, &bg, 16, "⌘", None);
    set_button_svg_icon(
        api,
        handles.sidebar_pin_btn,
        icon_pack_id,
        ChromeIcon::Pin,
        match sidebar_pinned {
            true => &accent,
            false => nav_color,
        },
        &bg,
        16,
        "◧",
        None,
    );
    set_button_svg_icon(api, handles.sidebar_bm_add_btn, icon_pack_id, ChromeIcon::BookmarkPlus, nav_color, &bg, 15, "+", None);
    set_button_svg_icon(api, handles.sidebar_bm_new_folder_btn, icon_pack_id, ChromeIcon::FolderPlus, nav_color, &bg, 15, "+", None);
    set_button_svg_icon(api, handles.sidebar_bm_close_btn, icon_pack_id, ChromeIcon::WinClose, nav_color, &bg, 13, "×", None);
    if !handles.sidebar_pin_btn.is_null() {
        set_widget_name(
            api,
            handles.sidebar_pin_btn,
            match sidebar_pinned {
                true => "zenko-sidebar-action-active",
                false => "zenko-sidebar-action",
            },
        );
        set_tooltip(
            api,
            handles.sidebar_pin_btn,
            match sidebar_pinned {
                true => "Unpin Left Sidebar — enable hover left-edge auto-hide (Ctrl+B)",
                false => "Pin Left Sidebar open (Ctrl+B)",
            },
        );
    }
    set_button_svg_icon(
        api,
        handles.sidebar_settings_btn,
        icon_pack_id,
        ChromeIcon::Settings,
        nav_color,
        &bg,
        16,
        "⚙",
        None,
    );

    // Mirror active icon pack onto Top Bar shell buttons so switching Left Sidebar <-> Top Bar
    // preserves the exact active icon pack, accent tokens, and window control style.
    set_button_svg_icon(api, handles.top_back_btn, icon_pack_id, ChromeIcon::Back, nav_color, &bg, 16, "‹", None);
    set_button_svg_icon(api, handles.top_forward_btn, icon_pack_id, ChromeIcon::Forward, nav_color, &bg, 16, "›", None);
    set_button_svg_icon(api, handles.top_reload_btn, icon_pack_id, ChromeIcon::Reload, nav_color, &bg, 15, "↻", None);
    set_button_svg_icon(api, handles.top_home_btn, icon_pack_id, ChromeIcon::Home, nav_color, &bg, 15, "⌂", None);
    set_button_svg_icon(api, handles.top_new_tab_btn, icon_pack_id, ChromeIcon::Plus, nav_color, &bg, 15, "+", None);
    set_button_svg_icon(api, handles.top_shield_btn, icon_pack_id, ChromeIcon::Shield, &accent, &bg, 15, "◈", None);
    set_button_svg_icon(
        api,
        handles.top_site_settings_btn,
        icon_pack_id,
        ChromeIcon::Sliders,
        nav_color,
        &bg,
        15,
        "⚙",
        None,
    );
    set_button_svg_icon(
        api,
        handles.top_bookmark_btn,
        icon_pack_id,
        match bookmarked {
            true => ChromeIcon::BookmarkFilled,
            false => ChromeIcon::Bookmark,
        },
        match bookmarked {
            true => &accent,
            false => nav_color,
        },
        &bg,
        15,
        match bookmarked {
            true => "★",
            false => "☆",
        },
        None,
    );
    set_button_svg_icon(api, handles.top_palette_btn, icon_pack_id, ChromeIcon::Command, nav_color, &bg, 15, "⌘", None);
    set_button_svg_icon(
        api,
        handles.top_bookmarks_btn,
        icon_pack_id,
        ChromeIcon::Bookmarks,
        match bookmarks_panel_open {
            true => &accent,
            false => nav_color,
        },
        &bg,
        15,
        "★",
        None,
    );
    set_button_svg_icon(api, handles.top_reader_btn, icon_pack_id, ChromeIcon::Reader, nav_color, &bg, 15, "▤", None);
    set_button_svg_icon(api, handles.top_screenshot_btn, icon_pack_id, ChromeIcon::Camera, nav_color, &bg, 15, "◎", None);
    set_button_svg_icon(api, handles.top_devtools_btn, icon_pack_id, ChromeIcon::DevTools, nav_color, &bg, 15, "</>", None);
    set_button_svg_icon(
        api,
        handles.top_takeover_btn,
        icon_pack_id,
        match takeover_active {
            true => ChromeIcon::Play,
            false => ChromeIcon::Pause,
        },
        match takeover_active {
            true => &bg,
            false => nav_color,
        },
        &bg,
        15,
        match takeover_active {
            true => "▶",
            false => "⏸",
        },
        None,
    );
    set_button_svg_icon(api, handles.top_settings_btn, icon_pack_id, ChromeIcon::Settings, nav_color, &bg, 15, "⚙", None);
    if theme.window_controls.trim() == "macos_dots" {
        for (btn, glyph) in [
            (handles.top_win_min_btn, "—"),
            (handles.top_win_max_btn, "□"),
            (handles.top_win_close_btn, "×"),
        ] {
            if !btn.is_null() {
                if let Some(set_img) = api.gtk_button_set_image {
                    unsafe { set_img(btn, ptr::null_mut()) };
                }
                if let Some(set_lbl) = api.gtk_button_set_label {
                    let c = WebKitApi::cstring(glyph);
                    unsafe { set_lbl(btn, c.as_ptr()) };
                }
            }
        }
    } else {
        set_button_svg_icon(api, handles.top_win_min_btn, icon_pack_id, ChromeIcon::WinMin, nav_color, &bg, 14, "—", None);
        set_button_svg_icon(api, handles.top_win_max_btn, icon_pack_id, ChromeIcon::WinMax, nav_color, &bg, 13, "□", None);
        set_button_svg_icon(api, handles.top_win_close_btn, icon_pack_id, ChromeIcon::WinClose, nav_color, &bg, 14, "×", None);
    }
}

/// Reflects Zenko DevTools open/closed state on both sidebar and top bar DevTools buttons.
pub fn set_devtools_button_active(
    api: &WebKitApi,
    handles: &ChromeHandles,
    theme: &BrowserThemeColors,
    icon_pack_id: &str,
    active: bool,
) {
    let bg = sanitize_css_color(&theme.bg, "#0a0a0b");
    let muted = sanitize_css_color(&theme.muted, "#a1a1aa");
    let accent = sanitize_css_color(&theme.accent, "#ea5829");
    for btn in [handles.devtools_btn, handles.top_devtools_btn] {
        if btn.is_null() {
            continue;
        }
        set_widget_name(
            api,
            btn,
            match active {
                true => "zenko-devtools-active",
                false => "zenko-devtools",
            },
        );
        set_button_svg_icon(
            api,
            btn,
            icon_pack_id,
            ChromeIcon::DevTools,
            match active {
                true => &accent,
                false => &muted,
            },
            &bg,
            14,
            "</>",
            None,
        );
    }
}

/// Applies the Zenko Obsidian-Vermilion emblem to the GTK window & default icon list
/// using pure in-process Cairo rendering (avoids spawning `glycin-image-rs` at startup).
fn apply_window_app_icon(api: &WebKitApi, window: *mut c_void) {
    if let Some(set_name) = api.gtk_window_set_icon_name {
        let c = WebKitApi::cstring(ZBROWSER_APP_ID);
        unsafe { set_name(window, c.as_ptr()) };
    }
    let mut pixbuf = crate::cairo_icons::render_zenko_window_icon_pixbuf(api);
    if pixbuf.is_null() {
        pixbuf = decode_embedded_icon_pixbuf(api);
    }
    if pixbuf.is_null() {
        return;
    }
    unsafe {
        if let Some(set_def) = api.gtk_window_set_default_icon {
            set_def(pixbuf);
        }
        if let Some(set_win) = api.gtk_window_set_icon {
            set_win(window, pixbuf);
        }
        (api.g_object_unref)(pixbuf);
    }
}

pub struct ChromeHandles {
    pub css_provider: *mut c_void,
    pub window: *mut c_void,
    pub headerbar: *mut c_void,
    pub viewport_stage: *mut c_void,
    pub content_box: *mut c_void,
    pub viewport_paned: *mut c_void,
    pub devtools_pane_box: *mut c_void,
    pub devtools_anim_stage: *mut c_void,
    pub nav_overlay: *mut c_void,
    pub sidebar_hotedge: *mut c_void,
    pub sidebar_stage: *mut c_void,
    pub sidebar_revealer: *mut c_void,
    pub sidebar_event_box: *mut c_void,
    pub sidebar: *mut c_void,
    pub sidebar_home_btn: *mut c_void,
    pub sidebar_new_tab_btn: *mut c_void,
    pub sidebar_bm_action_btn: *mut c_void,
    pub sidebar_find_btn: *mut c_void,
    pub sidebar_pin_btn: *mut c_void,
    pub sidebar_status_pills: *mut c_void,
    pub sidebar_settings_btn: *mut c_void,
    pub sidebar_tabs_pane: *mut c_void,
    pub sidebar_ws_bar: *mut c_void,
    pub sidebar_ws_create_bar: *mut c_void,
    pub sidebar_ws_create_entry: *mut c_void,
    pub sidebar_essentials_box: *mut c_void,
    pub sidebar_tabs_box: *mut c_void,
    pub sidebar_history_btn: *mut c_void,
    pub site_settings_btn: *mut c_void,
    pub top_site_settings_btn: *mut c_void,
    pub site_perm_bar: *mut c_void,
    pub site_perm_host_label: *mut c_void,
    pub site_perm_bm_btn: *mut c_void,
    pub site_perm_pin_btn: *mut c_void,
    pub site_perm_zoom_label: *mut c_void,
    pub site_perm_btns: Vec<(&'static str, *mut c_void)>,
    pub sidebar_bm_pane: *mut c_void,
    pub sidebar_bm_add_btn: *mut c_void,
    pub sidebar_bm_new_folder_btn: *mut c_void,
    pub sidebar_bm_close_btn: *mut c_void,
    pub sidebar_bm_search: *mut c_void,
    pub sidebar_bm_tree_box: *mut c_void,
    pub sidebar_bm_folder_bar: *mut c_void,
    pub sidebar_bm_folder_entry: *mut c_void,
    pub sidebar_bm_folder_ok_btn: *mut c_void,
    pub topbar_page_btn: *mut c_void,
    pub back_btn: *mut c_void,
    pub forward_btn: *mut c_void,
    pub reload_btn: *mut c_void,
    pub new_tab_btn: *mut c_void,
    pub shield_btn: *mut c_void,
    pub zoom_pill_btn: *mut c_void,
    pub reader_btn: *mut c_void,
    pub screenshot_btn: *mut c_void,
    pub compact_btn: *mut c_void,
    pub devtools_btn: *mut c_void,
    pub takeover_btn: *mut c_void,
    pub win_min_btn: *mut c_void,
    pub win_max_btn: *mut c_void,
    pub win_close_btn: *mut c_void,
    pub title_label: *mut c_void,
    pub url_entry: *mut c_void,
    pub url_completion_store: *mut c_void,
    pub bookmark_btn: *mut c_void,
    pub download_pill: *mut c_void,
    pub shield_bar: *mut c_void,
    pub shield_label: *mut c_void,
    pub shield_site_btn: *mut c_void,
    pub shield_level_btn: *mut c_void,
    pub shield_cookie_btn: *mut c_void,
    pub shield_clean_btn: *mut c_void,
    pub palette_bar: *mut c_void,
    pub glance_bar: *mut c_void,
    pub glance_label: *mut c_void,
    pub glance_view_box: *mut c_void,
    pub find_bar: *mut c_void,
    pub find_entry: *mut c_void,
    pub vault_bar: *mut c_void,
    pub vault_label: *mut c_void,
    // Switchable Top Bar shell widgets (`shell_layout == "top_bar"`)
    pub topbar_box: *mut c_void,
    pub top_tabs_box: *mut c_void,
    pub top_url_entry: *mut c_void,
    pub top_shield_btn: *mut c_void,
    pub top_bookmark_btn: *mut c_void,
    pub top_back_btn: *mut c_void,
    pub top_forward_btn: *mut c_void,
    pub top_reload_btn: *mut c_void,
    pub top_home_btn: *mut c_void,
    pub top_new_tab_btn: *mut c_void,
    pub top_bookmarks_btn: *mut c_void,
    pub top_palette_btn: *mut c_void,
    pub top_reader_btn: *mut c_void,
    pub top_screenshot_btn: *mut c_void,
    pub top_devtools_btn: *mut c_void,
    pub top_takeover_btn: *mut c_void,
    pub top_settings_btn: *mut c_void,
    pub top_win_min_btn: *mut c_void,
    pub top_win_max_btn: *mut c_void,
    pub top_win_close_btn: *mut c_void,
}

impl Default for ChromeHandles {
    fn default() -> Self {
        Self {
            css_provider: ptr::null_mut(),
            window: ptr::null_mut(),
            headerbar: ptr::null_mut(),
            viewport_stage: ptr::null_mut(),
            content_box: ptr::null_mut(),
            viewport_paned: ptr::null_mut(),
            devtools_pane_box: ptr::null_mut(),
            devtools_anim_stage: ptr::null_mut(),
            nav_overlay: ptr::null_mut(),
            sidebar_hotedge: ptr::null_mut(),
            sidebar_stage: ptr::null_mut(),
            sidebar_revealer: ptr::null_mut(),
            sidebar_event_box: ptr::null_mut(),
            sidebar: ptr::null_mut(),
            sidebar_home_btn: ptr::null_mut(),
            sidebar_new_tab_btn: ptr::null_mut(),
            sidebar_bm_action_btn: ptr::null_mut(),
            sidebar_find_btn: ptr::null_mut(),
            sidebar_pin_btn: ptr::null_mut(),
            sidebar_status_pills: ptr::null_mut(),
            sidebar_settings_btn: ptr::null_mut(),
            sidebar_tabs_pane: ptr::null_mut(),
            sidebar_ws_bar: ptr::null_mut(),
            sidebar_ws_create_bar: ptr::null_mut(),
            sidebar_ws_create_entry: ptr::null_mut(),
            sidebar_essentials_box: ptr::null_mut(),
            sidebar_tabs_box: ptr::null_mut(),
            sidebar_history_btn: ptr::null_mut(),
            site_settings_btn: ptr::null_mut(),
            top_site_settings_btn: ptr::null_mut(),
            site_perm_bar: ptr::null_mut(),
            site_perm_host_label: ptr::null_mut(),
            site_perm_bm_btn: ptr::null_mut(),
            site_perm_pin_btn: ptr::null_mut(),
            site_perm_zoom_label: ptr::null_mut(),
            site_perm_btns: Vec::new(),
            sidebar_bm_pane: ptr::null_mut(),
            sidebar_bm_add_btn: ptr::null_mut(),
            sidebar_bm_new_folder_btn: ptr::null_mut(),
            sidebar_bm_close_btn: ptr::null_mut(),
            sidebar_bm_search: ptr::null_mut(),
            sidebar_bm_tree_box: ptr::null_mut(),
            sidebar_bm_folder_bar: ptr::null_mut(),
            sidebar_bm_folder_entry: ptr::null_mut(),
            sidebar_bm_folder_ok_btn: ptr::null_mut(),
            topbar_page_btn: ptr::null_mut(),
            back_btn: ptr::null_mut(),
            forward_btn: ptr::null_mut(),
            reload_btn: ptr::null_mut(),
            new_tab_btn: ptr::null_mut(),
            shield_btn: ptr::null_mut(),
            zoom_pill_btn: ptr::null_mut(),
            reader_btn: ptr::null_mut(),
            screenshot_btn: ptr::null_mut(),
            compact_btn: ptr::null_mut(),
            devtools_btn: ptr::null_mut(),
            takeover_btn: ptr::null_mut(),
            win_min_btn: ptr::null_mut(),
            win_max_btn: ptr::null_mut(),
            win_close_btn: ptr::null_mut(),
            title_label: ptr::null_mut(),
            url_entry: ptr::null_mut(),
            url_completion_store: ptr::null_mut(),
            bookmark_btn: ptr::null_mut(),
            download_pill: ptr::null_mut(),
            shield_bar: ptr::null_mut(),
            shield_label: ptr::null_mut(),
            shield_site_btn: ptr::null_mut(),
            shield_level_btn: ptr::null_mut(),
            shield_cookie_btn: ptr::null_mut(),
            shield_clean_btn: ptr::null_mut(),
            palette_bar: ptr::null_mut(),
            glance_bar: ptr::null_mut(),
            glance_label: ptr::null_mut(),
            glance_view_box: ptr::null_mut(),
            find_bar: ptr::null_mut(),
            find_entry: ptr::null_mut(),
            vault_bar: ptr::null_mut(),
            vault_label: ptr::null_mut(),
            topbar_box: ptr::null_mut(),
            top_tabs_box: ptr::null_mut(),
            top_url_entry: ptr::null_mut(),
            top_shield_btn: ptr::null_mut(),
            top_bookmark_btn: ptr::null_mut(),
            top_back_btn: ptr::null_mut(),
            top_forward_btn: ptr::null_mut(),
            top_reload_btn: ptr::null_mut(),
            top_home_btn: ptr::null_mut(),
            top_new_tab_btn: ptr::null_mut(),
            top_bookmarks_btn: ptr::null_mut(),
            top_palette_btn: ptr::null_mut(),
            top_reader_btn: ptr::null_mut(),
            top_screenshot_btn: ptr::null_mut(),
            top_devtools_btn: ptr::null_mut(),
            top_takeover_btn: ptr::null_mut(),
            top_settings_btn: ptr::null_mut(),
            top_win_min_btn: ptr::null_mut(),
            top_win_max_btn: ptr::null_mut(),
            top_win_close_btn: ptr::null_mut(),
        }
    }
}

/// Normalizes human-typed address bar input using the default free search engine.
#[cfg(test)]
pub fn normalize_human_url_input(raw: &str) -> Option<String> {
    normalize_human_url_input_with_engine(raw, ZBROWSER_DEFAULT_SEARCH_ENGINE)
}

fn percent_encode_query(raw: &str) -> String {
    let mut encoded = String::with_capacity(raw.len() + 16);
    for b in raw.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(*b as char);
            }
            b' ' => encoded.push('+'),
            other => {
                encoded.push_str(&format!("%{other:02X}"));
            }
        }
    }
    encoded
}

/// Helium-inspired zero-regex `!bang` parser supporting custom user bangs + 100+ built-in
/// bangs in leading (`!yt lo-fi`), trailing (`lo-fi !yt`), and bare (`!gh`) positions.
fn resolve_bang_shortcut_with_custom(trimmed: &str, custom_bangs: &[CustomBang]) -> Option<String> {
    if !trimmed.contains('!') {
        return None;
    }
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.is_empty() {
        return None;
    }
    if let Some(first) = parts.first().copied().filter(|s| s.starts_with('!') && s.len() > 1)
        && let Some((tpl, home)) = resolve_bang_template(first, custom_bangs)
    {
        let rest = parts[1..].join(" ");
        return Some(match rest.is_empty() {
            true => home,
            false => tpl.replace("{query}", &percent_encode_query(&rest)),
        });
    }
    if parts.len() >= 2
        && let Some(last) = parts.last().copied().filter(|s| s.starts_with('!') && s.len() > 1)
        && let Some((tpl, home)) = resolve_bang_template(last, custom_bangs)
    {
        let rest = parts[..parts.len() - 1].join(" ");
        return Some(match rest.is_empty() {
            true => home,
            false => tpl.replace("{query}", &percent_encode_query(&rest)),
        });
    }
    None
}

/// Normalizes human-typed address bar input into a navigable URL (zero regex).
pub fn normalize_human_url_input_with_engine(raw: &str, search_engine_id: &str) -> Option<String> {
    normalize_human_url_input_with_bangs(raw, search_engine_id, &[])
}

/// Same as [`normalize_human_url_input_with_engine`], also honoring user-defined custom `!bangs`.
pub fn normalize_human_url_input_with_bangs(
    raw: &str,
    search_engine_id: &str,
    custom_bangs: &[CustomBang],
) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(bang_url) = resolve_bang_shortcut_with_custom(trimmed, custom_bangs) {
        return Some(bang_url);
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == ZBROWSER_START_PAGE_URI || lower == "about:home" {
        return Some(ZBROWSER_START_PAGE_URI.to_string());
    }
    if lower == ZBROWSER_BOOKMARKS_PAGE_URI || lower == "about:bookmarks" {
        return Some(ZBROWSER_BOOKMARKS_PAGE_URI.to_string());
    }
    if lower == ZBROWSER_SETTINGS_PAGE_URI || lower == "about:settings" {
        return Some(ZBROWSER_SETTINGS_PAGE_URI.to_string());
    }
    if lower == ZBROWSER_HISTORY_PAGE_URI || lower == "about:history" {
        return Some(ZBROWSER_HISTORY_PAGE_URI.to_string());
    }
    if lower.starts_with("zenko://") {
        return Some(trimmed.to_string());
    }
    if lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("about:")
    {
        return Some(trimmed.to_string());
    }
    let has_ws = trimmed.chars().any(char::is_whitespace);
    if !has_ws {
        let host_part = trimmed.split(['/', '?', '#']).next().unwrap_or("");
        let is_local = host_part.eq_ignore_ascii_case("localhost")
            || host_part.to_ascii_lowercase().starts_with("localhost:")
            || host_part.starts_with("127.")
            || host_part.starts_with("[::1]");
        if is_local {
            return Some(format!("http://{trimmed}"));
        }
        if let Some((left, right)) = host_part.rsplit_once('.')
            && !left.is_empty()
            && right.len() >= 2
            && right.chars().all(|c| c.is_ascii_alphanumeric() || c == ':')
        {
            return Some(format!("https://{trimmed}"));
        }
    }
    let encoded = percent_encode_query(trimmed);
    let eng = find_browser_search_engine(search_engine_id);
    Some(eng.query_template.replace("{query}", &encoded))
}

fn sanitize_css_color(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 48
        || trimmed.contains(';')
        || trimmed.contains('{')
        || trimmed.contains('}')
    {
        return fallback.to_string();
    }
    trimmed.to_string()
}

pub fn build_zenko_gtk_css(theme: &BrowserThemeColors) -> String {
    build_zenko_gtk_css_with_shell(
        theme,
        ZBROWSER_DEFAULT_FONT_PRESET,
        &ShellBackgroundConfig::default(),
        None,
    )
}

pub fn build_zenko_gtk_css_with_font(theme: &BrowserThemeColors, font_preset_id: &str) -> String {
    build_zenko_gtk_css_with_shell(theme, font_preset_id, &ShellBackgroundConfig::default(), None)
}

fn build_shell_bg_override_css(
    theme: &BrowserThemeColors,
    bg: &str,
    surface: &str,
    shell_bg: &ShellBackgroundConfig,
    shell_image_path: Option<&Path>,
) -> String {
    let clean = shell_bg.sanitized();
    let is_light = theme.mode.trim().eq_ignore_ascii_case("light");
    let translucent_controls = format!(
        r#"
box#zenko-sidebar,
box#zenko-sidebar scrolledwindow,
box#zenko-sidebar viewport {{
    background-color: transparent;
    background-image: none;
}}
box#zenko-url-group,
box#zenko-top-url-group,
box#zenko-sidebar-tab-active,
box#zenko-top-tab-active {{
    background-color: alpha({surface}, 0.78);
}}
box#zenko-sidebar button#zenko-sidebar-settings-btn:hover,
box#zenko-sidebar-quick button:hover,
box#zenko-sidebar-utility button:hover,
box#zenko-sidebar-utility togglebutton:hover,
box#zenko-sidebar-top button:hover,
box#zenko-top-tab:hover {{
    background-color: alpha({surface}, 0.68);
}}
"#
    );

    match clean.mode.as_str() {
        "color" if !clean.color.is_empty() => {
            let col = sanitize_css_color(&clean.color, bg);
            format!(
                r#"
window#zenko-window,
headerbar#zenko-topbar,
eventbox#zenko-sidebar-box,
eventbox#zenko-sidebar-hotedge,
box#zenko-topbar,
layout#zenko-sidebar-stage,
layout#zenko-viewport-stage {{
    background-color: {col};
    background-image: none;
}}
{translucent_controls}
"#
            )
        }
        "gradient" => {
            let preset = ZBROWSER_SHELL_BG_GRADIENTS
                .iter()
                .find(|g| g.id == clean.gradient_id)
                .unwrap_or(&ZBROWSER_SHELL_BG_GRADIENTS[0]);
            let (start, end) = match is_light {
                true => (preset.start_light, preset.end_light),
                false => (preset.start_dark, preset.end_dark),
            };
            let angle = preset.angle_deg;
            format!(
                r#"
window#zenko-window,
headerbar#zenko-topbar,
eventbox#zenko-sidebar-box,
eventbox#zenko-sidebar-hotedge,
box#zenko-topbar,
layout#zenko-sidebar-stage,
layout#zenko-viewport-stage {{
    background-color: {start};
    background-image: linear-gradient({angle}deg, {start}, {end});
}}
{translucent_controls}
"#
            )
        }
        "image" => {
            if shell_image_path.is_none() {
                return String::new();
            }
            // Transparent shell chrome containers so Cairo paints the decoded image with exact
            // aspect-fill (`cover`) center crop + readability scrim underneath (immune to GTK3 CSS
            // `alpha()` / WebP pixbuf URL quirks!).
            format!(
                r#"
eventbox#zenko-sidebar-box,
eventbox#zenko-sidebar-hotedge,
box#zenko-sidebar,
box#zenko-topbar {{
    background-color: transparent;
    background-image: none;
}}
{translucent_controls}
"#
            )
        }
        "animated" => format!(
            r#"
eventbox#zenko-sidebar-box,
eventbox#zenko-sidebar-hotedge,
box#zenko-sidebar,
box#zenko-topbar {{
    background-color: transparent;
    background-image: none;
}}
{translucent_controls}
"#
        ),
        _ => String::new(),
    }
}

pub fn build_zenko_gtk_css_with_shell(
    theme: &BrowserThemeColors,
    font_preset_id: &str,
    shell_bg: &ShellBackgroundConfig,
    shell_image_path: Option<&Path>,
) -> String {
    build_zenko_gtk_css_with_shell_and_font(theme, font_preset_id, None, shell_bg, shell_image_path)
}

pub fn build_zenko_gtk_css_with_shell_and_font(
    theme: &BrowserThemeColors,
    font_preset_id: &str,
    custom_gtk_font: Option<&str>,
    shell_bg: &ShellBackgroundConfig,
    shell_image_path: Option<&Path>,
) -> String {
    build_zenko_gtk_css_full(
        theme,
        font_preset_id,
        custom_gtk_font,
        shell_bg,
        shell_image_path,
        &ChromeSearchBarConfig::default(),
        &ChromeTabsConfig::default(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_zenko_gtk_css_full(
    theme: &BrowserThemeColors,
    font_preset_id: &str,
    custom_gtk_font: Option<&str>,
    shell_bg: &ShellBackgroundConfig,
    shell_image_path: Option<&Path>,
    search_bar: &ChromeSearchBarConfig,
    tabs_ui: &ChromeTabsConfig,
) -> String {
    let bg = sanitize_css_color(&theme.bg, "#0a0a0b");
    let surface = sanitize_css_color(&theme.surface, "#141417");
    let border = sanitize_css_color(&theme.border, "#26262b");
    let text = sanitize_css_color(&theme.text, "#f5f5f6");
    let muted = sanitize_css_color(&theme.muted, "#a1a1aa");
    let accent = sanitize_css_color(&theme.accent, "#ea5829");
    let gtk_font = custom_gtk_font
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| find_font_preset(font_preset_id).gtk_family);
    let shell_bg_css = build_shell_bg_override_css(theme, &bg, &surface, shell_bg, shell_image_path);

    let sb_clean = search_bar.sanitized();
    let tb_clean = tabs_ui.sanitized();

    let (url_h, url_fs) = match sb_clean.density.as_str() {
        "compact" => (31, "12px"),
        "tall" => (41, "13.5px"),
        _ => (36, "13px"),
    };
    let (url_r, url_side_r, url_extra_css) = match sb_clean.style.as_str() {
        "pill" => ("999px", "999px", ""),
        "flat" => (
            "8px",
            "7px",
            "border-color: transparent;",
        ),
        "floating" => (
            "13px",
            "12px",
            "box-shadow: 0 3px 12px rgba(0, 0, 0, 0.24);",
        ),
        _ => ("11px", "10px", ""),
    };
    let (tab_h, tab_fs) = match tb_clean.density.as_str() {
        "compact" => (26, "12px"),
        "spacious" => (38, "13px"),
        _ => (32, "12.5px"),
    };
    let (tab_r, tab_idle_bg, tab_idle_border, tab_pad_css) = match tb_clean.style.as_str() {
        "minimal" => ("7px", "transparent", "transparent", "margin: 1px 0; padding: 1px 4px;"),
        "card" => (
            "11px",
            "alpha(@surface_tok, 0.45)",
            "alpha(@border_tok, 0.65)",
            "margin: 2px 0; padding: 2px 4px;",
        ),
        "compact" => ("7px", "transparent", "transparent", "margin: 0.5px 0; padding: 0 3px;"),
        _ => ("10px", "transparent", "transparent", "margin: 1.5px 0; padding: 2px 4px;"),
    };
    let tab_idle_bg_resolved = tab_idle_bg.replace("@surface_tok", &surface);
    let tab_idle_border_resolved = tab_idle_border.replace("@border_tok", &border);
    let tab_close_rest_opacity = match tb_clean.close_on_hover {
        true => "0",
        false => "0.78",
    };

    let drag_h = ZBROWSER_TOP_DRAG_STRIP_PX;
    let vp_r = ZBROWSER_VIEWPORT_CORNER_RADIUS_PX;

    let win_ctrl_css = match theme.window_controls.trim() {
        "macos_dots" => format!(
            r#"
box#zenko-sidebar-top button#zenko-win-min,
box#zenko-sidebar-top button#zenko-win-max,
box#zenko-sidebar-top button#zenko-win-close {{
    min-width: 13px;
    min-height: 13px;
    padding: 0;
    margin: 0 3px;
    border-radius: 999px;
    background-color: {surface};
    border: 1px solid {border};
    color: transparent;
    font-size: 1px;
    transition: background-color 140ms cubic-bezier(0.22, 1, 0.36, 1),
                border-color 140ms ease, color 140ms ease, opacity 140ms ease;
}}
box#zenko-sidebar-top button#zenko-win-min:hover,
box#zenko-sidebar-top button#zenko-win-max:hover {{
    background-color: {muted};
    border-color: {muted};
    color: {bg};
    font-size: 9px;
}}
box#zenko-sidebar-top button#zenko-win-close {{
    background-color: {accent};
    border-color: {accent};
    opacity: 0.80;
}}
box#zenko-sidebar-top button#zenko-win-close:hover {{
    opacity: 1.0;
    background-color: {accent};
    color: {bg};
    font-size: 10px;
}}
"#
        ),
        "pill_icons" => format!(
            r#"
box#zenko-sidebar-top button#zenko-win-min,
box#zenko-sidebar-top button#zenko-win-max,
box#zenko-sidebar-top button#zenko-win-close {{
    min-width: 22px;
    min-height: 22px;
    padding: 0 5px;
    margin: 0 1px;
    border-radius: 999px;
    background-color: {surface};
    border: 1px solid {border};
    color: {text};
}}
box#zenko-sidebar-top button#zenko-win-close:hover {{
    background-color: {accent};
    color: {bg};
    border-color: {accent};
}}
"#
        ),
        _ => format!(
            r#"
box#zenko-sidebar-top button#zenko-win-close:hover {{
    background-color: {accent};
    color: {bg};
    border-color: {accent};
}}
"#
        ),
    };

    format!(
        r#"
window#zenko-window {{
    background-color: {bg};
    color: {text};
    font-family: {gtk_font};
}}
headerbar#zenko-topbar {{
    min-height: {drag_h}px;
    padding: 0;
    margin: 0;
    background-color: {bg};
    background-image: none;
    color: {text};
    border: none;
    box-shadow: none;
}}
box#zenko-sidebar-top {{
    padding: 3px 2px 7px 2px;
    margin-bottom: 4px;
}}
box#zenko-sidebar-top button {{
    min-height: 30px;
    min-width: 30px;
    padding: 0 5px;
    margin: 0 1px;
    border-radius: 9px;
    background-color: transparent;
    background-image: none;
    color: {muted};
    border: 1px solid transparent;
    box-shadow: none;
    text-shadow: none;
    font-size: 13px;
    font-weight: 500;
    transition: background-color 140ms cubic-bezier(0.22, 1, 0.36, 1),
                border-color 140ms ease, color 140ms ease;
}}
box#zenko-sidebar-top button:hover {{
    background-color: {surface};
    color: {text};
    border-color: {border};
}}
image#zenko-app-icon {{
    margin: 0 4px 0 2px;
}}
{win_ctrl_css}
label#zenko-accent-dot {{
    color: {accent};
    font-size: 10px;
    margin-right: 4px;
}}
label#zenko-title {{
    color: inherit;
    font-size: 12.5px;
    font-weight: 500;
}}
box#zenko-workspaces-bar {{
    padding: 0 0 6px 0;
    margin: 0 0 2px 0;
}}
box#zenko-workspaces-bar button#zenko-ws-pill,
box#zenko-workspaces-bar button#zenko-ws-pill-active,
box#zenko-workspaces-bar button#zenko-ws-add-btn {{
    min-height: 24px;
    min-width: 24px;
    padding: 1px 7px;
    margin: 0;
    border-radius: 999px;
    background-image: none;
    box-shadow: none;
    text-shadow: none;
    font-size: 11px;
    font-weight: 500;
    transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
}}
box#zenko-workspaces-bar button#zenko-ws-pill,
box#zenko-workspaces-bar button#zenko-ws-add-btn {{
    background-color: transparent;
    color: {muted};
    border: 1px solid transparent;
}}
box#zenko-workspaces-bar button#zenko-ws-pill:hover,
box#zenko-workspaces-bar button#zenko-ws-add-btn:hover {{
    background-color: {surface};
    color: {text};
    border-color: {border};
}}
box#zenko-workspaces-bar button#zenko-ws-pill-active {{
    background-color: {surface};
    color: {text};
    border: 1px solid {accent};
    font-weight: 600;
}}
box#zenko-ws-create-bar {{
    padding: 2px 0 6px 0;
}}
entry#zenko-ws-create-entry {{
    min-height: 26px;
    padding: 0 8px;
    border-radius: 8px;
    background-color: {surface};
    background-image: none;
    color: {text};
    border: 1px solid {accent};
    box-shadow: none;
    font-size: 11.5px;
}}
box#zenko-essentials-grid {{
    padding: 2px 0 8px 0;
    margin: 0 0 6px 0;
    border-bottom: 1px solid {border};
}}
box#zenko-essentials-row {{
    padding: 0;
    margin: 0;
}}
box#zenko-essentials-grid button#zenko-essential-tile,
box#zenko-essentials-grid button#zenko-essential-tile-active {{
    min-height: 38px;
    min-width: 36px;
    padding: 5px;
    margin: 0;
    border-radius: 10px;
    font-size: 13px;
    font-weight: 600;
    background-image: none;
    box-shadow: none;
    text-shadow: none;
    transition: background-color 140ms cubic-bezier(0.22, 1, 0.36, 1),
                border-color 140ms ease;
}}
box#zenko-essentials-grid button#zenko-essential-tile {{
    background-color: {surface};
    border: 1px solid {border};
    color: {muted};
}}
box#zenko-essentials-grid button#zenko-essential-tile:hover {{
    background-color: {surface};
    border-color: {muted};
    color: {text};
}}
box#zenko-essentials-grid button#zenko-essential-tile-active {{
    background-color: {surface};
    border: 1px solid {accent};
    color: {text};
}}
box#zenko-url-group {{
    background-color: {surface};
    border: 1px solid {border};
    border-radius: {url_r};
    margin: 2px 0 8px 0;
    padding: 0;
    {url_extra_css}
    transition: border-color 160ms ease;
}}
box#zenko-url-group:focus-within {{
    border-color: {accent};
}}
entry#zenko-url-bar {{
    min-height: {url_h}px;
    min-width: 0;
    padding: 0 8px;
    margin: 0;
    border-radius: 0;
    background-color: transparent;
    background-image: none;
    color: {text};
    border: none;
    box-shadow: none;
    caret-color: {accent};
    font-size: {url_fs};
}}
entry#zenko-url-bar:focus {{
    border: none;
    box-shadow: none;
}}
entry#zenko-url-bar selection {{
    background-color: {accent};
    color: {bg};
}}
entry#zenko-url-bar progress {{
    background-color: transparent;
    border-bottom: 2px solid {accent};
    border-radius: 0;
    margin: 0 -4px -1px -4px;
}}
box#zenko-sidebar box#zenko-url-group button#zenko-site-settings,
box#zenko-sidebar box#zenko-url-group button#zenko-site-settings-active,
box#zenko-sidebar box#zenko-url-group button#zenko-bookmark,
box#zenko-sidebar box#zenko-url-group button#zenko-bookmark-active {{
    min-width: 34px;
    min-height: {url_h}px;
    padding: 0 8px 0 7px;
    margin: 0;
    border-radius: 0 {url_side_r} {url_side_r} 0;
    border: none;
    border-left: 1px solid {border};
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    text-shadow: none;
    font-size: 13px;
    transition: background-color 140ms ease, color 140ms ease;
}}
box#zenko-sidebar box#zenko-url-group button#zenko-site-settings,
box#zenko-sidebar box#zenko-url-group button#zenko-bookmark {{
    color: {muted};
}}
box#zenko-sidebar box#zenko-url-group button#zenko-site-settings:hover,
box#zenko-sidebar box#zenko-url-group button#zenko-bookmark:hover {{
    color: {text};
    background-color: {bg};
}}
box#zenko-sidebar box#zenko-url-group button#zenko-site-settings-active,
box#zenko-sidebar box#zenko-url-group button#zenko-bookmark-active {{
    color: {accent};
}}
box#zenko-sidebar box#zenko-url-group button#zenko-shield-btn,
box#zenko-sidebar box#zenko-url-group button#zenko-shield-btn-paused {{
    min-width: 36px;
    min-height: {url_h}px;
    padding: 0 8px;
    margin: 0;
    border-radius: {url_side_r} 0 0 {url_side_r};
    border: none;
    border-right: 1px solid {border};
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    text-shadow: none;
    transition: background-color 140ms ease, color 140ms ease;
}}
box#zenko-sidebar box#zenko-url-group button#zenko-shield-btn {{
    color: {accent};
}}
box#zenko-sidebar box#zenko-url-group button#zenko-shield-btn-paused {{
    color: {muted};
}}
box#zenko-sidebar box#zenko-url-group button#zenko-shield-btn:hover,
box#zenko-sidebar box#zenko-url-group button#zenko-shield-btn-paused:hover {{
    background-color: {bg};
}}
box#zenko-sidebar-status-pills {{
    margin: 5px 0 3px 0;
}}
box#zenko-sidebar button#zenko-zoom-pill {{
    min-height: 26px;
    min-width: 42px;
    padding: 0 10px;
    margin: 0;
    border-radius: 999px;
    border: 1px solid {border};
    background-color: {surface};
    background-image: none;
    box-shadow: none;
    text-shadow: none;
    color: {accent};
    font-size: 11.5px;
    font-weight: 600;
    transition: border-color 140ms ease, background-color 140ms ease;
}}
box#zenko-sidebar button#zenko-zoom-pill:hover {{
    border-color: {accent};
}}
box#zenko-sidebar button#zenko-download-pill {{
    background-color: {surface};
    background-image: none;
    color: {text};
    border: 1px solid {border};
    border-radius: 999px;
    box-shadow: none;
    text-shadow: none;
    padding: 3px 11px;
    min-height: 26px;
    font-size: 11.5px;
    transition: border-color 140ms ease, color 140ms ease;
}}
box#zenko-sidebar button#zenko-download-pill:hover {{
    border-color: {accent};
    color: {accent};
}}
box#zenko-sidebar-utility {{
    border-top: 1px solid {border};
    padding: 8px 0 3px 0;
    margin-top: 6px;
}}
box#zenko-sidebar-utility button,
box#zenko-sidebar-utility togglebutton {{
    min-height: 34px;
    min-width: 32px;
    padding: 3px 5px;
    margin: 0;
    border-radius: 10px;
    background-color: transparent;
    background-image: none;
    color: {muted};
    border: 1px solid transparent;
    box-shadow: none;
    text-shadow: none;
    font-size: 13px;
    font-weight: 500;
    transition: background-color 140ms cubic-bezier(0.22, 1, 0.36, 1),
                border-color 140ms ease, color 140ms ease;
}}
box#zenko-sidebar-utility button:hover,
box#zenko-sidebar-utility togglebutton:hover {{
    background-color: {surface};
    color: {text};
    border-color: {border};
}}
box#zenko-sidebar-utility button#zenko-devtools-active,
box#zenko-sidebar-utility button#zenko-sidebar-action-active {{
    background-color: {surface};
    color: {accent};
    border-color: {accent};
}}
box#zenko-sidebar-utility togglebutton#zenko-takeover:checked {{
    background-color: {accent};
    color: {bg};
    border-color: {accent};
}}
box#zenko-shield-bar,
box#zenko-site-perm-bar {{
    background-color: {surface};
    border-bottom: 1px solid {border};
    padding: 6px 12px;
}}
box#zenko-site-perm-bar button#zenko-sperm-action,
box#zenko-site-perm-bar button#zenko-sperm-action-on,
box#zenko-site-perm-bar button#zenko-sperm-allow,
box#zenko-site-perm-bar button#zenko-sperm-ask,
box#zenko-site-perm-bar button#zenko-sperm-block {{
    min-height: 22px;
    padding: 2px 9px;
    border-radius: 999px;
    background-image: none;
    box-shadow: none;
    text-shadow: none;
    font-size: 11px;
    font-weight: 500;
    transition: border-color 120ms ease, background-color 120ms ease, color 120ms ease;
}}
box#zenko-site-perm-bar button#zenko-sperm-action,
box#zenko-site-perm-bar button#zenko-sperm-block {{
    background-color: {bg};
    color: {muted};
    border: 1px solid {border};
}}
box#zenko-site-perm-bar button#zenko-sperm-action:hover,
box#zenko-site-perm-bar button#zenko-sperm-block:hover,
box#zenko-site-perm-bar button#zenko-sperm-ask:hover {{
    color: {text};
    border-color: {accent};
}}
box#zenko-site-perm-bar button#zenko-sperm-ask {{
    background-color: {bg};
    color: {text};
    border: 1px solid {muted};
}}
box#zenko-site-perm-bar button#zenko-sperm-allow,
box#zenko-site-perm-bar button#zenko-sperm-action-on {{
    background-color: {accent};
    color: {bg};
    border: 1px solid {accent};
    font-weight: 600;
}}
eventbox#zenko-glance-backdrop {{
    background-color: rgba(0, 0, 0, 0.54);
}}
box#zenko-glance-dialog {{
    background-color: {surface};
    border: 1px solid {border};
    border-radius: 16px;
    box-shadow: 0 22px 54px rgba(0, 0, 0, 0.56);
    padding: 0;
}}
box#zenko-glance-dialog button#zenko-glance-btn,
box#zenko-glance-dialog button#zenko-glance-primary {{
    min-height: 24px;
    padding: 2px 10px;
    border-radius: 999px;
    background-image: none;
    box-shadow: none;
    text-shadow: none;
    font-size: 11px;
    font-weight: 500;
}}
box#zenko-glance-dialog button#zenko-glance-btn {{
    background-color: {bg};
    color: {muted};
    border: 1px solid {border};
}}
box#zenko-glance-dialog button#zenko-glance-btn:hover {{
    color: {text};
    border-color: {accent};
}}
box#zenko-glance-dialog button#zenko-glance-primary {{
    background-color: {accent};
    color: {bg};
    border: 1px solid {accent};
    font-weight: 600;
}}
box#zenko-glance-head {{
    padding: 8px 12px;
    background-color: {surface};
    border-bottom: 1px solid {border};
    border-radius: 16px 16px 0 0;
}}
box#zenko-glance-view-host {{
    background-color: {bg};
    border: none;
    border-radius: 0 0 15px 15px;
    margin: 0;
}}
webkitwebview,
layout#zenko-viewport-stage,
layout#zenko-sidebar-stage,
paned#zenko-paned,
box#zenko-devtools-pane {{
    background-color: {bg};
}}
layout#zenko-devtools-anim-stage {{
    background-color: {bg};
    border-top: 1px solid {border};
}}
layout#zenko-devtools-anim-stage-right {{
    background-color: {bg};
    border-left: 1px solid {border};
}}
overlay#zenko-viewport-overlay,
box#zenko-palette-bar,
webkitwebview#zenko-palette-view {{
    background-color: transparent;
    background-image: none;
    border: none;
    border-radius: 0;
    padding: 0;
    box-shadow: none;
}}
box#zenko-shield-bar button#zenko-shield-pill,
box#zenko-shield-bar button#zenko-shield-pill-on {{
    min-height: 22px;
    padding: 2px 9px;
    border-radius: 999px;
    background-image: none;
    box-shadow: none;
    text-shadow: none;
    font-size: 11px;
    font-weight: 500;
}}
box#zenko-shield-bar button#zenko-shield-pill {{
    background-color: {bg};
    color: {muted};
    border: 1px solid {border};
}}
box#zenko-shield-bar button#zenko-shield-pill:hover {{
    color: {text};
    border-color: {accent};
}}
box#zenko-shield-bar button#zenko-shield-pill-on {{
    background-color: {accent};
    color: {bg};
    border: 1px solid {accent};
    font-weight: 600;
}}
paned#zenko-paned > separator {{
    background-color: {bg};
    border: none;
    box-shadow: none;
}}
paned#zenko-paned.vertical > separator {{
    min-height: 6px;
    background-image: linear-gradient(
        to bottom,
        transparent 2px,
        alpha({border}, 0.65) 2px,
        alpha({border}, 0.65) 3px,
        transparent 3px
    );
}}
paned#zenko-paned.vertical > separator:hover,
paned#zenko-paned.vertical > separator:active {{
    background-image: linear-gradient(
        to bottom,
        transparent 2px,
        alpha({accent}, 0.72) 2px,
        alpha({accent}, 0.72) 3px,
        transparent 3px
    );
}}
paned#zenko-paned.horizontal > separator {{
    min-width: 6px;
    background-image: linear-gradient(
        to right,
        transparent 2px,
        alpha({border}, 0.65) 2px,
        alpha({border}, 0.65) 3px,
        transparent 3px
    );
}}
paned#zenko-paned.horizontal > separator:hover,
paned#zenko-paned.horizontal > separator:active {{
    background-image: linear-gradient(
        to right,
        transparent 2px,
        alpha({accent}, 0.72) 2px,
        alpha({accent}, 0.72) 3px,
        transparent 3px
    );
}}
box#zenko-devtools-pane {{
    background-color: {bg};
    border: none;
}}
eventbox#zenko-sidebar-hotedge {{
    background-color: {bg};
    transition: background-color 160ms ease;
}}
eventbox#zenko-sidebar-hotedge:hover {{
    background-color: alpha({border}, 0.72);
}}
eventbox#zenko-sidebar-box {{
    background-color: {bg};
    border-right: none;
    border-radius: 0;
    box-shadow: none;
}}
image#zenko-tab-favicon {{
    margin: 0 2px 0 1px;
}}
label#zenko-tab-badge {{
    color: {accent};
    font-size: 9.5px;
    font-weight: 700;
    padding: 0 3px;
}}
label#zenko-tab-loading-dot {{
    color: {accent};
    font-size: 8.5px;
    padding: 0 2px 0 0;
}}
drawingarea#zenko-nav-overlay {{
    background-color: transparent;
    background-image: none;
    border: none;
}}
box#zenko-sidebar-tab-sleeping button#zenko-sidebar-tab-btn {{
    opacity: 0.55;
}}
box#zenko-sidebar button#zenko-tab-audio {{
    min-height: 20px;
    min-width: 20px;
    padding: 0 3px;
    border-radius: 7px;
    background-color: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    text-shadow: none;
    color: {accent};
    font-size: 10.5px;
}}
box#zenko-sidebar button#zenko-tab-audio:hover {{
    background-color: {bg};
}}
box#zenko-viewport-frame {{
    background-color: {bg};
    border: 1px solid {border};
    border-radius: {vp_r}px;
    margin: 0 7px 7px 0;
}}
box#zenko-viewport-frame-top {{
    background-color: {bg};
    border: 1px solid {border};
    border-radius: {vp_r}px;
    margin: 0 7px 7px 7px;
}}
box#zenko-topbar {{
    background-color: {bg};
    font-family: {gtk_font};
    padding: 5px 8px 6px 8px;
}}
box#zenko-topbar-tabs {{
    padding: 0 0 4px 0;
}}
scrolledwindow#zenko-top-tabs-scroll {{
    background-color: transparent;
    border: none;
}}
box#zenko-top-tab,
box#zenko-top-tab-active,
box#zenko-top-tab-sleeping {{
    border-radius: 9px;
    margin: 0 2px;
    padding: 1px 4px;
    border: 1px solid transparent;
    min-width: 112px;
    transition: background-color 140ms ease, border-color 140ms ease;
}}
box#zenko-top-tab {{
    background-color: transparent;
}}
box#zenko-top-tab:hover {{
    background-color: {surface};
    border-color: {border};
}}
box#zenko-top-tab-active {{
    background-color: {surface};
    border-color: {accent};
}}
box#zenko-top-tab-sleeping {{
    background-color: transparent;
    opacity: 0.56;
}}
box#zenko-topbar button#zenko-top-tab-btn {{
    min-height: 26px;
    padding: 1px 6px;
    border-radius: 8px;
    background-color: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    text-shadow: none;
    color: {muted};
    font-size: 12px;
    font-weight: 500;
}}
box#zenko-top-tab-active button#zenko-top-tab-btn {{
    color: {text};
    font-weight: 600;
}}
box#zenko-topbar button#zenko-top-tab-btn:hover {{
    color: {text};
}}
box#zenko-topbar button#zenko-sidebar-tab-close {{
    min-height: 20px;
    min-width: 20px;
    padding: 0 3px;
    border-radius: 6px;
    background-color: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    text-shadow: none;
    color: {muted};
}}
box#zenko-topbar button#zenko-sidebar-tab-close:hover {{
    background-color: {bg};
    color: {accent};
}}
box#zenko-topbar-nav {{
    padding: 2px 0 0 0;
}}
box#zenko-topbar button#zenko-topbar-btn,
box#zenko-topbar button#zenko-devtools,
box#zenko-topbar button#zenko-devtools-active,
box#zenko-topbar button#zenko-takeover,
box#zenko-topbar button#zenko-sidebar-action,
box#zenko-topbar button#zenko-sidebar-action-active {{
    min-height: 30px;
    min-width: 30px;
    padding: 2px 5px;
    border-radius: 9px;
    background-color: transparent;
    background-image: none;
    border: 1px solid transparent;
    box-shadow: none;
    text-shadow: none;
    color: {muted};
    transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
}}
box#zenko-topbar button#zenko-topbar-btn:hover,
box#zenko-topbar button#zenko-devtools:hover,
box#zenko-topbar button#zenko-takeover:hover,
box#zenko-topbar button#zenko-sidebar-action:hover {{
    background-color: {surface};
    border-color: {border};
    color: {text};
}}
box#zenko-topbar button#zenko-devtools-active,
box#zenko-topbar button#zenko-sidebar-action-active {{
    background-color: {surface};
    border-color: {accent};
    color: {accent};
}}
box#zenko-topbar button#zenko-takeover:checked {{
    background-color: {accent};
    border-color: {accent};
    color: {bg};
}}
box#zenko-top-url-group {{
    background-color: {surface};
    border: 1px solid {border};
    border-radius: 11px;
    padding: 0 2px;
    margin: 0 8px;
    min-height: 34px;
}}
entry#zenko-top-url-bar {{
    min-height: 32px;
    padding: 0 8px;
    background-color: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    color: {text};
    caret-color: {accent};
    font-size: 12.5px;
}}
box#zenko-top-url-group button#zenko-shield-btn,
box#zenko-top-url-group button#zenko-shield-btn-paused,
box#zenko-top-url-group button#zenko-site-settings,
box#zenko-top-url-group button#zenko-site-settings-active,
box#zenko-top-url-group button#zenko-bookmark,
box#zenko-top-url-group button#zenko-bookmark-active {{
    min-height: 28px;
    min-width: 28px;
    padding: 0 6px;
    background-color: transparent;
    background-image: none;
    border: none;
    border-radius: 8px;
    box-shadow: none;
    text-shadow: none;
}}
box#zenko-topbar button#zenko-win-min,
box#zenko-topbar button#zenko-win-max,
box#zenko-topbar button#zenko-win-close {{
    min-height: 26px;
    min-width: 26px;
    padding: 0 4px;
    border-radius: 7px;
    background-color: transparent;
    background-image: none;
    border: 1px solid transparent;
    box-shadow: none;
    text-shadow: none;
    color: {muted};
}}
box#zenko-topbar button#zenko-win-min:hover,
box#zenko-topbar button#zenko-win-max:hover {{
    background-color: {surface};
    border-color: {border};
    color: {text};
}}
box#zenko-topbar button#zenko-win-close:hover {{
    background-color: {surface};
    border-color: {accent};
    color: {accent};
}}
box#zenko-sidebar {{
    background-color: {bg};
    font-family: {gtk_font};
    border-right: none;
    padding: 4px 7px 8px 4px;
}}
box#zenko-sidebar-actions {{
    padding: 0 0 8px 0;
    border-bottom: 1px solid {border};
    margin-bottom: 8px;
}}
box#zenko-sidebar button#zenko-sidebar-action,
box#zenko-sidebar button#zenko-sidebar-action-active {{
    min-height: 34px;
    min-width: 32px;
    padding: 3px 6px;
    border-radius: 10px;
    background-image: none;
    box-shadow: none;
    text-shadow: none;
    font-size: 13px;
    transition: background-color 140ms cubic-bezier(0.22, 1, 0.36, 1),
                border-color 140ms ease, color 140ms ease;
}}
box#zenko-sidebar button#zenko-sidebar-action {{
    background-color: transparent;
    color: {muted};
    border: 1px solid transparent;
}}
box#zenko-sidebar button#zenko-sidebar-action:hover {{
    background-color: {surface};
    color: {text};
    border-color: {border};
}}
box#zenko-sidebar button#zenko-sidebar-action-active {{
    background-color: {surface};
    color: {accent};
    border: 1px solid {accent};
}}
label#zenko-sidebar-section {{
    color: {muted};
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.9px;
    padding: 5px 6px 4px 6px;
}}
scrolledwindow#zenko-sidebar-scroll {{
    background-color: transparent;
    border: none;
}}
box#zenko-sidebar-tab,
box#zenko-sidebar-tab-active {{
    border-radius: {tab_r};
    {tab_pad_css}
    border: 1px solid {tab_idle_border_resolved};
    transition: background-color 140ms cubic-bezier(0.22, 1, 0.36, 1),
                border-color 140ms ease;
}}
box#zenko-sidebar-tab {{
    background-color: {tab_idle_bg_resolved};
}}
box#zenko-sidebar-tab:hover {{
    background-color: {surface};
    border-color: {border};
}}
box#zenko-sidebar-tab-active {{
    background-color: {surface};
    border-color: {accent};
}}
box#zenko-sidebar button#zenko-sidebar-tab-btn {{
    min-height: {tab_h}px;
    padding: 3px 6px;
    border-radius: {tab_r};
    background-color: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    text-shadow: none;
    color: {muted};
    font-size: {tab_fs};
    font-weight: 500;
}}
box#zenko-sidebar-tab-active button#zenko-sidebar-tab-btn {{
    color: {text};
    font-weight: 600;
}}
box#zenko-sidebar button#zenko-sidebar-tab-btn:hover {{
    color: {text};
}}
box#zenko-sidebar button#zenko-tab-more {{
    min-height: 22px;
    min-width: 22px;
    padding: 0 3px;
    border-radius: 7px;
    background-color: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    text-shadow: none;
    color: {muted};
    opacity: 0;
    transition: opacity 130ms ease, background-color 120ms ease, color 120ms ease;
}}
box#zenko-sidebar-tab:hover button#zenko-tab-more,
box#zenko-sidebar-tab-active:hover button#zenko-tab-more,
box#zenko-sidebar button#zenko-tab-more:hover {{
    opacity: 1;
}}
box#zenko-sidebar button#zenko-tab-more:hover {{
    background-color: {bg};
    color: {text};
}}
box#zenko-sidebar button#zenko-sidebar-tab-close {{
    min-height: 22px;
    min-width: 22px;
    padding: 0 3px;
    border-radius: 7px;
    background-color: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    text-shadow: none;
    color: {muted};
    font-size: 12px;
    opacity: {tab_close_rest_opacity};
    transition: opacity 130ms ease, background-color 120ms ease, color 120ms ease;
}}
box#zenko-sidebar-tab:hover button#zenko-sidebar-tab-close,
box#zenko-sidebar-tab-active:hover button#zenko-sidebar-tab-close,
box#zenko-sidebar button#zenko-sidebar-tab-close:hover {{
    opacity: 1;
}}
box#zenko-sidebar button#zenko-sidebar-tab-close:hover {{
    background-color: {bg};
    color: {accent};
}}
box#zenko-bm-panel-head {{
    padding: 2px 2px 5px 2px;
}}
box#zenko-sidebar button#zenko-bm-head-btn {{
    min-height: 28px;
    min-width: 28px;
    padding: 0 5px;
    border-radius: 8px;
    background-color: transparent;
    background-image: none;
    color: {muted};
    border: 1px solid transparent;
    box-shadow: none;
    text-shadow: none;
    transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
}}
box#zenko-sidebar button#zenko-bm-head-btn:hover {{
    background-color: {surface};
    color: {text};
    border-color: {border};
}}
entry#zenko-bm-search {{
    min-height: 34px;
    padding: 2px 11px;
    margin: 0 0 7px 0;
    border-radius: 10px;
    background-color: {surface};
    background-image: none;
    color: {text};
    border: 1px solid {border};
    box-shadow: none;
    caret-color: {accent};
    font-size: 12.5px;
    transition: border-color 140ms ease;
}}
entry#zenko-bm-search:focus {{
    border-color: {muted};
}}
box#zenko-bm-folder-bar {{
    margin: 0 0 7px 0;
    padding: 4px;
    border-radius: 10px;
    background-color: {surface};
    border: 1px solid {border};
}}
entry#zenko-bm-folder-entry {{
    min-height: 28px;
    padding: 0 9px;
    border-radius: 8px;
    background-color: {bg};
    background-image: none;
    color: {text};
    border: 1px solid {border};
    box-shadow: none;
    caret-color: {accent};
    font-size: 12px;
}}
entry#zenko-bm-folder-entry:focus {{
    border-color: {accent};
}}
box#zenko-sidebar button#zenko-bm-folder-ok {{
    min-height: 28px;
    min-width: 34px;
    padding: 0 10px;
    border-radius: 8px;
    background-color: {accent};
    background-image: none;
    color: {bg};
    border: none;
    box-shadow: none;
    text-shadow: none;
    font-size: 12px;
    font-weight: 600;
}}
box#zenko-bm-folder-row {{
    border-radius: 10px;
    margin: 1.5px 0;
    padding: 2px 4px;
    border: 1px solid transparent;
    background-color: transparent;
    transition: background-color 140ms cubic-bezier(0.22, 1, 0.36, 1),
                border-color 140ms ease;
}}
box#zenko-bm-folder-row:hover {{
    background-color: {surface};
    border-color: {border};
}}
box#zenko-sidebar button#zenko-bm-folder-btn {{
    min-height: 32px;
    padding: 3px 6px;
    border-radius: 9px;
    background-color: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    text-shadow: none;
    color: {text};
    font-size: 12.5px;
    font-weight: 600;
}}
box#zenko-sidebar button#zenko-bm-folder-btn:hover {{
    color: {text};
}}
label#zenko-bm-count {{
    color: {muted};
    font-size: 11px;
    font-weight: 500;
    padding: 0 4px;
}}
box#zenko-bm-children {{
    margin: 1px 0 5px 10px;
    padding-left: 6px;
    border-left: 1px solid {border};
}}
box#zenko-bm-item {{
    border-radius: 10px;
    margin: 1.5px 0;
    padding: 2px 4px;
    border: 1px solid transparent;
    background-color: transparent;
    transition: background-color 140ms cubic-bezier(0.22, 1, 0.36, 1),
                border-color 140ms ease;
}}
box#zenko-bm-item:hover {{
    background-color: {surface};
    border-color: {border};
}}
box#zenko-sidebar button#zenko-bm-item-btn {{
    min-height: 32px;
    padding: 3px 7px;
    border-radius: 9px;
    background-color: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    text-shadow: none;
    color: {text};
    font-size: 12.5px;
    font-weight: 500;
}}
box#zenko-sidebar button#zenko-bm-item-btn:hover {{
    color: {text};
}}
box#zenko-sidebar button#zenko-bm-mini-btn,
box#zenko-sidebar button#zenko-bm-mini-del {{
    min-height: 24px;
    min-width: 24px;
    padding: 0 4px;
    border-radius: 8px;
    background-color: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    text-shadow: none;
    color: {muted};
    opacity: 0.34;
    font-size: 11.5px;
    transition: opacity 120ms ease, background-color 120ms ease, color 120ms ease;
}}
box#zenko-bm-folder-row:hover button#zenko-bm-mini-btn,
box#zenko-bm-folder-row:hover button#zenko-bm-mini-del,
box#zenko-bm-item:hover button#zenko-bm-mini-btn,
box#zenko-bm-item:hover button#zenko-bm-mini-del {{
    opacity: 1.0;
}}
box#zenko-sidebar button#zenko-bm-mini-btn:hover {{
    background-color: {bg};
    color: {text};
    opacity: 1.0;
}}
box#zenko-sidebar button#zenko-bm-mini-del:hover {{
    background-color: {bg};
    color: {accent};
    opacity: 1.0;
}}
label#zenko-bm-empty {{
    color: {muted};
    font-size: 11.5px;
    padding: 8px 8px;
}}
box#zenko-bm-toolbar {{
    margin: 2px 0 4px 0;
    padding: 0 2px;
}}
box#zenko-sidebar button#zenko-bm-tool-btn {{
    min-height: 22px;
    padding: 1px 7px;
    border-radius: 7px;
    background-color: {surface};
    background-image: none;
    border: 1px solid {border};
    box-shadow: none;
    text-shadow: none;
    color: {muted};
    font-size: 10.5px;
    font-weight: 500;
    transition: color 120ms ease, border-color 120ms ease;
}}
box#zenko-sidebar button#zenko-bm-tool-btn:hover {{
    color: {text};
    border-color: {accent};
}}
box#zenko-bm-sep {{
    min-height: 18px;
    margin: 2px 2px;
    padding: 0 2px;
}}
box#zenko-bm-sep-line {{
    min-height: 1px;
    background-color: {border};
    margin: 8px 4px;
}}
label#zenko-bm-badge {{
    color: {accent};
    font-size: 10.5px;
    font-weight: 700;
    padding: 0 4px;
}}
box#zenko-bm-item-hidden {{
    opacity: 0.52;
}}
box#zenko-sidebar-footer {{
    border-top: none;
    padding: 4px 0 4px 0;
    margin-top: 2px;
}}
box#zenko-sidebar button#zenko-sidebar-settings {{
    min-height: 34px;
    padding: 4px 10px;
    border-radius: 10px;
    background-color: transparent;
    background-image: none;
    color: {muted};
    border: 1px solid transparent;
    box-shadow: none;
    text-shadow: none;
    font-size: 12.5px;
    font-weight: 500;
    transition: background-color 140ms cubic-bezier(0.22, 1, 0.36, 1),
                border-color 140ms ease, color 140ms ease;
}}
box#zenko-sidebar button#zenko-sidebar-settings:hover {{
    background-color: {surface};
    color: {text};
    border-color: {border};
}}
tooltip,
tooltip.background,
window.tooltip {{
    background-color: {surface};
    background-image: none;
    color: {text};
    border: 1px solid {border};
    border-radius: 10px;
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.48);
    padding: 0;
}}
tooltip decoration {{
    box-shadow: none;
}}
tooltip > box {{
    padding: 4px 10px;
    background-color: transparent;
}}
tooltip label {{
    color: {text};
    font-family: {gtk_font};
    font-size: 11px;
    font-weight: 500;
    text-shadow: none;
}}
menu,
.menu,
.context-menu,
popover,
popover.background {{
    background-color: {surface};
    background-image: none;
    color: {text};
    border: 1px solid {border};
    border-radius: 10px;
    padding: 4px;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
}}
button#zenko-popover-item {{
    background-color: transparent;
    background-image: none;
    color: {text};
    border: none;
    border-radius: 7px;
    padding: 6px 10px;
    min-height: 24px;
    font-family: {gtk_font};
    font-size: 12px;
    box-shadow: none;
}}
button#zenko-popover-item:hover {{
    background-color: {bg};
    color: {text};
}}
button#zenko-popover-item label {{
    color: inherit;
    text-shadow: none;
}}
menu menuitem,
.menu menuitem,
.context-menu menuitem {{
    background-color: transparent;
    background-image: none;
    color: {text};
    font-family: {gtk_font};
    border-radius: 7px;
    padding: 5px 10px;
    min-height: 22px;
    font-size: 12px;
}}
menu menuitem label,
.menu menuitem label,
.context-menu menuitem label {{
    color: inherit;
    text-shadow: none;
}}
menu menuitem arrow,
.menu menuitem arrow,
.context-menu menuitem arrow {{
    color: {muted};
}}
menu menuitem:hover,
.menu menuitem:hover,
.context-menu menuitem:hover {{
    background-color: {bg};
    color: {text};
}}
menu menuitem:hover label,
.menu menuitem:hover label,
.context-menu menuitem:hover label {{
    color: {text};
}}
menu menuitem:disabled,
.menu menuitem:disabled,
menu menuitem:disabled label,
.menu menuitem:disabled label {{
    color: {muted};
}}
menu separator,
.menu separator {{
    background-color: {border};
    min-height: 1px;
    margin: 4px 6px;
}}
window.popup,
window.popup > frame,
window.popup > scrolledwindow,
window.popup treeview,
window.popup treeview.view {{
    background-color: {surface};
    background-image: none;
    color: {text};
    border: 1px solid {border};
    border-radius: 10px;
}}
window.popup > scrolledwindow,
window.popup treeview,
window.popup treeview.view {{
    border: none;
}}
window.popup treeview.view:selected,
window.popup treeview.view:hover {{
    background-color: {bg};
    color: {accent};
}}
scrollbar,
scrollbar.vertical,
scrollbar.horizontal {{
    background-color: transparent;
    background-image: none;
    border: none;
    margin: 0;
    padding: 0;
}}
scrollbar trough {{
    background-color: transparent;
    background-image: none;
    border: none;
    min-width: {ZBROWSER_SCROLLBAR_WIDTH_PX}px;
    min-height: {ZBROWSER_SCROLLBAR_WIDTH_PX}px;
}}
scrollbar.vertical slider {{
    min-width: {ZBROWSER_SCROLLBAR_WIDTH_PX}px;
    min-height: {ZBROWSER_SCROLLBAR_THUMB_MIN_PX}px;
    margin: 1px;
    border-radius: 999px;
    background-color: {border};
    border: none;
}}
scrollbar.vertical slider:hover,
scrollbar.vertical slider:active {{
    background-color: {accent};
}}
scrollbar.horizontal slider {{
    min-height: {ZBROWSER_SCROLLBAR_WIDTH_PX}px;
    min-width: {ZBROWSER_SCROLLBAR_THUMB_MIN_PX}px;
    margin: 1px;
    border-radius: 999px;
    background-color: {border};
    border: none;
}}
scrollbar.horizontal slider:hover,
scrollbar.horizontal slider:active {{
    background-color: {accent};
}}
box#zenko-findbar {{
    background-color: {surface};
    border-bottom: 1px solid {border};
    border-radius: {vp_r}px {vp_r}px 0 0;
    padding: 5px 10px;
}}
entry#zenko-find-entry {{
    min-height: 25px;
    padding: 0 12px;
    border-radius: 999px;
    background-color: {bg};
    background-image: none;
    color: {text};
    border: 1px solid {border};
    caret-color: {accent};
    font-size: 11.5px;
}}
entry#zenko-find-entry:focus {{
    border-color: {accent};
}}
box#zenko-findbar button#zenko-find-btn {{
    background-color: transparent;
    background-image: none;
    color: {muted};
    border: none;
    border-radius: 8px;
    padding: 2px 7px;
    min-height: 22px;
    min-width: 24px;
}}
box#zenko-findbar button#zenko-find-btn:hover {{
    background-color: {bg};
    color: {text};
}}
box#zenko-vaultbar {{
    background-color: {surface};
    border-bottom: 1px solid {border};
    border-radius: {vp_r}px {vp_r}px 0 0;
    padding: 6px 12px;
}}
label#zenko-vault-label {{
    color: {text};
    font-size: 11.5px;
}}
box#zenko-vaultbar button#zenko-vault-save {{
    background-color: {accent};
    background-image: none;
    color: {bg};
    border: none;
    border-radius: 9px;
    padding: 3px 11px;
    min-height: 22px;
    font-size: 11px;
    font-weight: 600;
}}
box#zenko-vaultbar button#zenko-vault-muted {{
    background-color: transparent;
    background-image: none;
    color: {muted};
    border: 1px solid {border};
    border-radius: 9px;
    padding: 3px 9px;
    min-height: 22px;
    font-size: 11px;
}}
box#zenko-vaultbar button#zenko-vault-muted:hover {{
    color: {text};
    border-color: {accent};
}}
label#zenko-status {{
    color: {muted};
    font-size: 8px;
    margin: 0 2px;
}}
notebook#zenko-notebook {{
    background-color: {bg};
    border: none;
    border-radius: {vp_r}px;
}}
notebook#zenko-notebook > header {{
    background-color: {bg};
    background-image: none;
    border-bottom: 1px solid {border};
    padding: 2px 8px;
}}
notebook#zenko-notebook > header > tabs > tab {{
    background-color: transparent;
    background-image: none;
    color: {muted};
    padding: 4px 12px;
    margin: 2px 3px;
    border: 1px solid transparent;
    border-radius: 9px;
    box-shadow: none;
    font-size: 11.5px;
}}
notebook#zenko-notebook > header > tabs > tab:hover {{
    background-color: {surface};
    color: {text};
    border-color: {border};
}}
notebook#zenko-notebook > header > tabs > tab:checked {{
    background-color: {surface};
    color: {text};
    border-color: {accent};
}}
{shell_bg_css}
"#
    )
}

/// Renders native zero-allocation Cairo procedural animated backgrounds directly behind
/// the Linux GTK3 sidebar / topbar chrome when `shell_bg.mode == "animated"`.
pub fn draw_shell_animated_bg_cairo(
    api: &WebKitApi,
    cr: *mut c_void,
    width: f64,
    height: f64,
    theme: &BrowserThemeColors,
    shell_bg: &ShellBackgroundConfig,
    t: f64,
) {
    if cr.is_null() || width <= 1.0 || height <= 1.0 {
        return;
    }
    let (Some(save), Some(restore), Some(set_rgba), Some(paint)) = (
        api.cairo_save,
        api.cairo_restore,
        api.cairo_set_source_rgba,
        api.cairo_paint,
    ) else {
        return;
    };
    let (br, bg_g, bb) = parse_hex_rgb(&theme.bg).unwrap_or((10, 10, 11));
    let (sr, sg, sb) = parse_hex_rgb(&theme.surface).unwrap_or((20, 20, 23));
    let (ar, ag, ab) = parse_hex_rgb(&theme.accent).unwrap_or((234, 88, 41));
    let (tr, tg, tb) = parse_hex_rgb(&theme.text).unwrap_or((245, 245, 246));
    let intensity = (1.0 - (f64::from(shell_bg.dim.min(90)) / 100.0) * 0.85).clamp(0.15, 1.0);

    unsafe {
        save(cr);
        set_rgba(
            cr,
            f64::from(br) / 255.0,
            f64::from(bg_g) / 255.0,
            f64::from(bb) / 255.0,
            1.0,
        );
        paint(cr);

        match shell_bg.animated_id.as_str() {
            "ember_pulse" => {
                if let (Some(arc), Some(fill)) = (api.cairo_arc, api.cairo_fill) {
                    let cx1 = width * (0.28 + 0.22 * (t * 0.55).sin());
                    let cy1 = height * (0.22 + 0.14 * (t * 0.42).cos());
                    let base_r = width.max(height) * 0.42;
                    for layer in 0..5 {
                        let frac = 1.0 - (layer as f64) * 0.17;
                        let r = base_r * frac * (0.94 + 0.08 * (t * 0.9 + layer as f64).sin());
                        let alpha = 0.048 * intensity * (1.0 + (layer as f64) * 0.28);
                        set_rgba(
                            cr,
                            f64::from(ar) / 255.0,
                            f64::from(ag) / 255.0,
                            f64::from(ab) / 255.0,
                            alpha,
                        );
                        arc(cr, cx1, cy1, r.max(8.0), 0.0, std::f64::consts::TAU);
                        fill(cr);
                    }
                    let cx2 = width * (0.76 - 0.18 * (t * 0.37).cos());
                    let cy2 = height * (0.78 + 0.12 * (t * 0.48).sin());
                    for layer in 0..3 {
                        let r = base_r * (0.65 - (layer as f64) * 0.18);
                        set_rgba(
                            cr,
                            f64::from(sr) / 255.0,
                            f64::from(sg) / 255.0,
                            f64::from(sb) / 255.0,
                            0.22 * intensity,
                        );
                        arc(cr, cx2, cy2, r.max(8.0), 0.0, std::f64::consts::TAU);
                        fill(cr);
                    }
                }
            }
            "starfield" => {
                if let (Some(arc), Some(fill)) = (api.cairo_arc, api.cairo_fill) {
                    for i in 0..42u32 {
                        let seed = f64::from(i) * 1.618_033_9;
                        let x = ((seed * 197.3).fract() * width).abs();
                        let speed = 6.0 + (f64::from(i % 5) * 3.5);
                        let y = (height - ((seed * 311.7 + t * speed) % (height + 16.0))) + 8.0;
                        let twinkle = 0.22 + 0.55 * (0.5 + 0.5 * (t * 1.8 + seed * 5.0).sin());
                        let rad = if i % 7 == 0 { 1.7 } else { 1.05 };
                        let (cr_c, cg_c, cb_c) = match i % 5 == 0 {
                            true => (ar, ag, ab),
                            false => (tr, tg, tb),
                        };
                        set_rgba(
                            cr,
                            f64::from(cr_c) / 255.0,
                            f64::from(cg_c) / 255.0,
                            f64::from(cb_c) / 255.0,
                            twinkle * 0.42 * intensity,
                        );
                        arc(cr, x, y, rad, 0.0, std::f64::consts::TAU);
                        fill(cr);
                    }
                }
            }
            "wave_mesh" => {
                if let (Some(move_to), Some(line_to), Some(set_lw), Some(stroke)) = (
                    api.cairo_move_to,
                    api.cairo_line_to,
                    api.cairo_set_line_width,
                    api.cairo_stroke,
                ) {
                    set_lw(cr, 1.35);
                    for band in 0..7u32 {
                        let bf = f64::from(band);
                        let y_base = height * (0.14 + bf * 0.12);
                        let is_acc = band == 2 || band == 5;
                        let (cr_c, cg_c, cb_c, a) = match is_acc {
                            true => (ar, ag, ab, 0.24 * intensity),
                            false => (tr, tg, tb, 0.11 * intensity),
                        };
                        set_rgba(
                            cr,
                            f64::from(cr_c) / 255.0,
                            f64::from(cg_c) / 255.0,
                            f64::from(cb_c) / 255.0,
                            a,
                        );
                        let steps = 20;
                        for s in 0..=steps {
                            let u = (s as f64) / (steps as f64);
                            let x = u * width;
                            let y = y_base
                                + (u * 5.2 + t * (0.7 + bf * 0.11) + bf).sin() * 14.0
                                + (u * 2.4 - t * 0.45).cos() * 7.0;
                            if s == 0 {
                                move_to(cr, x, y);
                            } else {
                                line_to(cr, x, y);
                            }
                        }
                        stroke(cr);
                    }
                }
            }
            "prism_sweep" => {
                if let (Some(move_to), Some(line_to), Some(close_path), Some(fill)) = (
                    api.cairo_move_to,
                    api.cairo_line_to,
                    api.cairo_close_path,
                    api.cairo_fill,
                ) {
                    let pos = ((t * 0.14).fract()) * (width + height + 160.0) - 80.0;
                    for layer in 0..3 {
                        let w_band = 96.0 - (layer as f64) * 26.0;
                        let alpha = (0.06 + (layer as f64) * 0.035) * intensity;
                        set_rgba(
                            cr,
                            f64::from(ar) / 255.0,
                            f64::from(ag) / 255.0,
                            f64::from(ab) / 255.0,
                            alpha,
                        );
                        move_to(cr, pos - w_band, 0.0);
                        line_to(cr, pos + w_band, 0.0);
                        line_to(cr, pos + w_band - height * 0.45, height);
                        line_to(cr, pos - w_band - height * 0.45, height);
                        close_path(cr);
                        fill(cr);
                    }
                }
            }
            "cyber_grid" => {
                if let (Some(move_to), Some(line_to), Some(set_lw), Some(stroke)) = (
                    api.cairo_move_to,
                    api.cairo_line_to,
                    api.cairo_set_line_width,
                    api.cairo_stroke,
                ) {
                    let cell = 28.0;
                    set_lw(cr, 1.0);
                    set_rgba(
                        cr,
                        f64::from(tr) / 255.0,
                        f64::from(tg) / 255.0,
                        f64::from(tb) / 255.0,
                        0.065 * intensity,
                    );
                    let mut x = 0.0;
                    while x <= width {
                        move_to(cr, x, 0.0);
                        line_to(cr, x, height);
                        x += cell;
                    }
                    let y_off = (t * 8.0) % cell;
                    let mut y = y_off;
                    while y <= height {
                        move_to(cr, 0.0, y);
                        line_to(cr, width, y);
                        y += cell;
                    }
                    stroke(cr);

                    // Soft scanning accent beam
                    let scan_y = ((t * 0.18).fract()) * height;
                    set_lw(cr, 2.0);
                    set_rgba(
                        cr,
                        f64::from(ar) / 255.0,
                        f64::from(ag) / 255.0,
                        f64::from(ab) / 255.0,
                        0.36 * intensity,
                    );
                    move_to(cr, 0.0, scan_y);
                    line_to(cr, width, scan_y);
                    stroke(cr);
                }
            }
            _ => {
                // `aurora_drift` (default)
                if let (Some(arc), Some(fill)) = (api.cairo_arc, api.cairo_fill) {
                    for i in 0..4u32 {
                        let fi = f64::from(i);
                        let cx = width * (0.2 + 0.6 * (0.5 + 0.5 * (t * (0.28 + fi * 0.07) + fi * 1.4).sin()));
                        let cy = height * (0.15 + fi * 0.24 + 0.09 * (t * 0.35 + fi).cos());
                        let r = width.max(height * 0.45) * (0.55 - fi * 0.06);
                        let (cr_c, cg_c, cb_c, a) = match i % 2 == 0 {
                            true => (ar, ag, ab, 0.085 * intensity),
                            false => (tr, tg, tb, 0.045 * intensity),
                        };
                        set_rgba(
                            cr,
                            f64::from(cr_c) / 255.0,
                            f64::from(cg_c) / 255.0,
                            f64::from(cb_c) / 255.0,
                            a,
                        );
                        arc(cr, cx, cy, r.max(20.0), 0.0, std::f64::consts::TAU);
                        fill(cr);
                    }
                }
            }
        }

        restore(cr);
    }
}

/// Decodes a local image file (PNG, JPEG, WebP, GIF, SVG) into a newly-referenced `GdkPixbuf*`
/// for zero-flicker Cairo shell background rendering (caller must `g_object_unref`).
pub fn decode_shell_image_pixbuf(api: &WebKitApi, path: &Path) -> *mut c_void {
    let Ok(bytes) = std::fs::read(path) else {
        return ptr::null_mut();
    };
    if bytes.is_empty() {
        return ptr::null_mut();
    }
    decode_bytes_pixbuf(api, &bytes)
}

/// Renders a decoded `GdkPixbuf*` directly onto a GTK3 shell container via Cairo with true
/// aspect-fill (`object-fit: cover`) center-crop and a theme-matched readability scrim.
pub fn draw_shell_image_bg_cairo(
    api: &WebKitApi,
    cr: *mut c_void,
    width: f64,
    height: f64,
    pixbuf: *mut c_void,
    theme: &BrowserThemeColors,
    dim: u8,
) {
    if cr.is_null() || width <= 1.0 || height <= 1.0 {
        return;
    }
    let (Some(save), Some(restore), Some(set_rgba), Some(paint)) = (
        api.cairo_save,
        api.cairo_restore,
        api.cairo_set_source_rgba,
        api.cairo_paint,
    ) else {
        return;
    };
    let (br, bg_g, bb) = parse_hex_rgb(&theme.bg).unwrap_or((10, 10, 11));
    unsafe {
        save(cr);
        set_rgba(
            cr,
            f64::from(br) / 255.0,
            f64::from(bg_g) / 255.0,
            f64::from(bb) / 255.0,
            1.0,
        );
        paint(cr);

        if !pixbuf.is_null()
            && let (
                Some(get_w),
                Some(get_h),
                Some(translate),
                Some(scale),
                Some(set_pb),
            ) = (
                api.gdk_pixbuf_get_width,
                api.gdk_pixbuf_get_height,
                api.cairo_translate,
                api.cairo_scale,
                api.gdk_cairo_set_source_pixbuf,
            )
        {
            let iw = f64::from(get_w(pixbuf).max(1));
            let ih = f64::from(get_h(pixbuf).max(1));
            let cover = (width / iw).max(height / ih);
            let dx = (width - iw * cover) * 0.5;
            let dy = (height - ih * cover) * 0.5;
            save(cr);
            translate(cr, dx, dy);
            scale(cr, cover, cover);
            set_pb(cr, pixbuf, 0.0, 0.0);
            paint(cr);
            restore(cr);
        }

        let scrim_alpha = (f64::from(dim.min(90)) / 100.0).clamp(0.0, 0.90);
        if scrim_alpha > 0.005 {
            set_rgba(
                cr,
                f64::from(br) / 255.0,
                f64::from(bg_g) / 255.0,
                f64::from(bb) / 255.0,
                scrim_alpha,
            );
            paint(cr);
        }
        restore(cr);
    }
}

/// Renders AI-generated custom parametric animation layers (`ShellAnimLayer`) natively onto a
/// GTK3 shell container via Cairo at 30fps.
#[allow(clippy::too_many_arguments)]
pub fn draw_shell_custom_layers_cairo(
    api: &WebKitApi,
    cr: *mut c_void,
    width: f64,
    height: f64,
    theme: &BrowserThemeColors,
    layers: &[ShellAnimLayer],
    dim: u8,
    t: f64,
) {
    if cr.is_null() || width <= 1.0 || height <= 1.0 {
        return;
    }
    let (Some(save), Some(restore), Some(set_rgba), Some(paint)) = (
        api.cairo_save,
        api.cairo_restore,
        api.cairo_set_source_rgba,
        api.cairo_paint,
    ) else {
        return;
    };
    let (br, bg_g, bb) = parse_hex_rgb(&theme.bg).unwrap_or((10, 10, 11));
    let intensity = (1.0 - (f64::from(dim.min(90)) / 120.0)).clamp(0.18, 1.0);
    let resolve_layer_rgb = |col: &str| -> (u8, u8, u8) {
        match col {
            "text" => parse_hex_rgb(&theme.text).unwrap_or((245, 245, 246)),
            "surface" => parse_hex_rgb(&theme.surface).unwrap_or((20, 20, 23)),
            "muted" => parse_hex_rgb(&theme.muted).unwrap_or((161, 161, 170)),
            "border" => parse_hex_rgb(&theme.border).unwrap_or((38, 38, 43)),
            "accent" => parse_hex_rgb(&theme.accent).unwrap_or((234, 88, 41)),
            hex => parse_hex_rgb(hex)
                .or_else(|| parse_hex_rgb(&theme.accent))
                .unwrap_or((234, 88, 41)),
        }
    };

    unsafe {
        save(cr);
        set_rgba(
            cr,
            f64::from(br) / 255.0,
            f64::from(bg_g) / 255.0,
            f64::from(bb) / 255.0,
            1.0,
        );
        paint(cr);

        for (li, layer) in layers.iter().enumerate() {
            let (r, g, b) = resolve_layer_rgb(&layer.color);
            let a = (layer.alpha * intensity).clamp(0.01, 0.85);
            let lt = t * layer.speed + (li as f64) * 1.1;
            match layer.kind.as_str() {
                "wave" => {
                    if let (Some(move_to), Some(line_to), Some(set_lw), Some(stroke)) = (
                        api.cairo_move_to,
                        api.cairo_line_to,
                        api.cairo_set_line_width,
                        api.cairo_stroke,
                    ) {
                        set_lw(cr, (1.4 * layer.scale).clamp(0.8, 4.0));
                        set_rgba(cr, f64::from(r) / 255.0, f64::from(g) / 255.0, f64::from(b) / 255.0, a);
                        let n = usize::from(layer.count.clamp(1, 12));
                        for k in 0..n {
                            let fk = k as f64;
                            let y0 = height * (0.12 + 0.76 * (fk / (n.max(1) as f64)));
                            for s in 0..=18 {
                                let u = (s as f64) / 18.0;
                                let x = u * width;
                                let y = y0 + (u * 5.0 + lt + fk * 0.9).sin() * 14.0 * layer.scale;
                                if s == 0 {
                                    move_to(cr, x, y);
                                } else {
                                    line_to(cr, x, y);
                                }
                            }
                            stroke(cr);
                        }
                    }
                }
                "particles" => {
                    if let (Some(arc), Some(fill)) = (api.cairo_arc, api.cairo_fill) {
                        let n = u32::from(layer.count.clamp(4, 48));
                        for i in 0..n {
                            let h1 = i.wrapping_mul(2_654_435_761).wrapping_add(li as u32 * 97);
                            let h2 = h1.wrapping_mul(1_597_334_677);
                            let px = (f64::from(h1 & 0xFFFF) / 65535.0) * width;
                            let py = ((f64::from(h2 & 0xFFFF) / 65535.0) * height
                                + lt * (12.0 + f64::from(i % 5) * 4.0))
                                .rem_euclid(height);
                            let tw = 0.4 + 0.6 * (lt * 2.2 + f64::from(i)).sin().abs();
                            set_rgba(
                                cr,
                                f64::from(r) / 255.0,
                                f64::from(g) / 255.0,
                                f64::from(b) / 255.0,
                                a * tw,
                            );
                            arc(cr, px, py, (1.5 * layer.scale).clamp(0.8, 5.0), 0.0, std::f64::consts::TAU);
                            fill(cr);
                        }
                    }
                }
                "beam" => {
                    if let (Some(move_to), Some(line_to), Some(close_path), Some(fill)) = (
                        api.cairo_move_to,
                        api.cairo_line_to,
                        api.cairo_close_path,
                        api.cairo_fill,
                    ) {
                        let pos = ((lt * 0.2).fract()) * (width + height + 140.0) - 70.0;
                        let wb = 64.0 * layer.scale;
                        set_rgba(cr, f64::from(r) / 255.0, f64::from(g) / 255.0, f64::from(b) / 255.0, a);
                        move_to(cr, pos - wb, 0.0);
                        line_to(cr, pos + wb, 0.0);
                        line_to(cr, pos + wb - height * 0.4, height);
                        line_to(cr, pos - wb - height * 0.4, height);
                        close_path(cr);
                        fill(cr);
                    }
                }
                "grid" => {
                    if let (Some(move_to), Some(line_to), Some(set_lw), Some(stroke)) = (
                        api.cairo_move_to,
                        api.cairo_line_to,
                        api.cairo_set_line_width,
                        api.cairo_stroke,
                    ) {
                        let cell = (28.0 * layer.scale).clamp(14.0, 64.0);
                        set_lw(cr, 1.0);
                        set_rgba(cr, f64::from(r) / 255.0, f64::from(g) / 255.0, f64::from(b) / 255.0, a);
                        let mut x = 0.0;
                        while x <= width {
                            move_to(cr, x, 0.0);
                            line_to(cr, x, height);
                            x += cell;
                        }
                        let mut y = (lt * 10.0) % cell;
                        while y <= height {
                            move_to(cr, 0.0, y);
                            line_to(cr, width, y);
                            y += cell;
                        }
                        stroke(cr);
                    }
                }
                _ => {
                    if let (Some(arc), Some(fill)) = (api.cairo_arc, api.cairo_fill) {
                        let n = u32::from(layer.count.clamp(1, 8));
                        for i in 0..n {
                            let fi = f64::from(i);
                            let cx = width * (0.2 + 0.6 * (0.5 + 0.5 * (lt * 0.5 + fi * 1.3).sin()));
                            let cy = height * (0.18 + 0.64 * (0.5 + 0.5 * (lt * 0.4 + fi * 1.7).cos()));
                            let rad = width.max(height * 0.4) * 0.34 * layer.scale;
                            set_rgba(
                                cr,
                                f64::from(r) / 255.0,
                                f64::from(g) / 255.0,
                                f64::from(b) / 255.0,
                                a,
                            );
                            arc(cr, cx, cy, rad.max(18.0), 0.0, std::f64::consts::TAU);
                            fill(cr);
                        }
                    }
                }
            }
        }
        restore(cr);
    }
}

/// Opens a native GTK3 `GtkFileChooserDialog` for selecting a local image or font file cleanly,
/// bypassing WebKit2GTK sandboxed `<input type="file">` restrictions.
pub fn pick_native_file_gtk(
    api: &WebKitApi,
    parent_window: *mut c_void,
    title: &str,
    filter_label: &str,
    patterns: &[&str],
) -> Option<PathBuf> {
    let (Some(dlg_new), Some(dlg_run), Some(get_file)) = (
        api.gtk_file_chooser_dialog_new,
        api.gtk_dialog_run,
        api.gtk_file_chooser_get_filename,
    ) else {
        return None;
    };
    let c_title = WebKitApi::cstring(title);
    let c_cancel = WebKitApi::cstring("Cancel");
    let c_open = WebKitApi::cstring("Select");
    unsafe {
        let dlg = dlg_new(
            c_title.as_ptr(),
            parent_window,
            GTK_FILE_CHOOSER_ACTION_OPEN,
            c_cancel.as_ptr(),
            GTK_RESPONSE_CANCEL,
            c_open.as_ptr(),
            GTK_RESPONSE_ACCEPT,
            ptr::null::<libc::c_char>(),
        );
        if dlg.is_null() {
            return None;
        }
        if let (Some(f_new), Some(f_name), Some(f_pat), Some(add_f)) = (
            api.gtk_file_filter_new,
            api.gtk_file_filter_set_name,
            api.gtk_file_filter_add_pattern,
            api.gtk_file_chooser_add_filter,
        ) {
            let filter = f_new();
            if !filter.is_null() {
                let c_lbl = WebKitApi::cstring(filter_label);
                f_name(filter, c_lbl.as_ptr());
                for pat in patterns {
                    let c_pat = WebKitApi::cstring(pat);
                    f_pat(filter, c_pat.as_ptr());
                }
                add_f(dlg, filter);
            }
        }
        let resp = dlg_run(dlg);
        let picked = if resp == GTK_RESPONSE_ACCEPT {
            let raw = get_file(dlg);
            if raw.is_null() {
                None
            } else {
                let s = WebKitApi::cstr_to_string(raw);
                (api.g_free)(raw as *mut c_void);
                (!s.is_empty()).then(|| PathBuf::from(s))
            }
        } else {
            None
        };
        (api.gtk_widget_destroy)(dlg);
        picked
    }
}

/// Propagates Dark / Light color scheme preference to GTK3 + WebKit2GTK (`prefers-color-scheme`)
/// so every loaded website and native control updates live when the user toggles Dark / Light / System.
pub fn apply_gtk_prefer_dark_theme(api: &WebKitApi, prefer_dark: bool) {
    let (Some(get_settings), Some(set_prop)) = (api.gtk_settings_get_default, api.g_object_set)
    else {
        return;
    };
    unsafe {
        let settings = get_settings();
        if settings.is_null() {
            return;
        }
        let prop = WebKitApi::cstring("gtk-application-prefer-dark-theme");
        let val: c_int = if prefer_dark { 1 } else { 0 };
        set_prop(settings, prop.as_ptr(), val, ptr::null::<libc::c_char>());
    }
}

/// Generates a compact, theme-matched WebKit2GTK `WebKitUserStyleSheet` that slims and shortens
/// web page vertical scrollbars (`::-webkit-scrollbar`) and propagates `color-scheme` strictly
/// using active 60/30/10 theme tokens.
pub fn build_webkit_scrollbar_user_css(theme: &BrowserThemeColors) -> String {
    let border = sanitize_css_color(&theme.border, "#26262b");
    let accent = sanitize_css_color(&theme.accent, "#ea5829");
    let scheme = match theme.mode.trim().eq_ignore_ascii_case("light") {
        true => "light",
        false => "dark",
    };
    let w = ZBROWSER_SCROLLBAR_WIDTH_PX + 1;
    let min_h = ZBROWSER_SCROLLBAR_THUMB_MIN_PX;
    let max_h = ZBROWSER_SCROLLBAR_THUMB_MAX_PX;
    format!(
        ":root {{ color-scheme: {scheme}; scrollbar-width: thin; scrollbar-color: {border} transparent; }}\n\
         ::-webkit-scrollbar {{ width: {w}px !important; height: {w}px !important; }}\n\
         ::-webkit-scrollbar-track {{ background: transparent !important; }}\n\
         ::-webkit-scrollbar-thumb {{ background: {border} !important; border-radius: 999px !important; min-height: {min_h}px !important; max-height: {max_h}px !important; border: 1px solid transparent !important; background-clip: content-box !important; }}\n\
         ::-webkit-scrollbar-thumb:hover, ::-webkit-scrollbar-thumb:active {{ background: {accent} !important; }}\n\
         ::-webkit-scrollbar-corner {{ background: transparent !important; }}\n"
    )
}

pub fn apply_theme_css(api: &WebKitApi, provider: *mut c_void, theme: &BrowserThemeColors) {
    apply_theme_css_with_font(api, provider, theme, ZBROWSER_DEFAULT_FONT_PRESET);
}

pub fn apply_theme_css_with_font(
    api: &WebKitApi,
    provider: *mut c_void,
    theme: &BrowserThemeColors,
    font_preset_id: &str,
) {
    apply_theme_css_with_shell(
        api,
        provider,
        theme,
        font_preset_id,
        &ShellBackgroundConfig::default(),
        None,
    );
}

pub fn apply_theme_css_with_shell(
    api: &WebKitApi,
    provider: *mut c_void,
    theme: &BrowserThemeColors,
    font_preset_id: &str,
    shell_bg: &ShellBackgroundConfig,
    shell_image_path: Option<&Path>,
) {
    apply_theme_css_with_shell_and_font(
        api,
        provider,
        theme,
        font_preset_id,
        None,
        shell_bg,
        shell_image_path,
    );
}

pub fn apply_theme_css_with_shell_and_font(
    api: &WebKitApi,
    provider: *mut c_void,
    theme: &BrowserThemeColors,
    font_preset_id: &str,
    custom_gtk_font: Option<&str>,
    shell_bg: &ShellBackgroundConfig,
    shell_image_path: Option<&Path>,
) {
    apply_theme_css_full(
        api,
        provider,
        theme,
        font_preset_id,
        custom_gtk_font,
        shell_bg,
        shell_image_path,
        &ChromeSearchBarConfig::default(),
        &ChromeTabsConfig::default(),
    );
}

#[allow(clippy::too_many_arguments)]
pub fn apply_theme_css_full(
    api: &WebKitApi,
    provider: *mut c_void,
    theme: &BrowserThemeColors,
    font_preset_id: &str,
    custom_gtk_font: Option<&str>,
    shell_bg: &ShellBackgroundConfig,
    shell_image_path: Option<&Path>,
    search_bar: &ChromeSearchBarConfig,
    tabs_ui: &ChromeTabsConfig,
) {
    if provider.is_null() {
        return;
    }
    if let Some(load_fn) = api.gtk_css_provider_load_from_data {
        let css = build_zenko_gtk_css_full(
            theme,
            font_preset_id,
            custom_gtk_font,
            shell_bg,
            shell_image_path,
            search_bar,
            tabs_ui,
        );
        let c_css = WebKitApi::cstring(&css);
        unsafe {
            let _ = load_fn(provider, c_css.as_ptr(), -1, ptr::null_mut());
        }
    }
}

pub fn install_global_css_provider(api: &WebKitApi, theme: &BrowserThemeColors) -> *mut c_void {
    install_global_css_provider_with_font(api, theme, ZBROWSER_DEFAULT_FONT_PRESET)
}

pub fn install_global_css_provider_with_font(
    api: &WebKitApi,
    theme: &BrowserThemeColors,
    font_preset_id: &str,
) -> *mut c_void {
    let (Some(new_fn), Some(add_fn), Some(screen_fn)) = (
        api.gtk_css_provider_new,
        api.gtk_style_context_add_provider_for_screen,
        api.gdk_screen_get_default,
    ) else {
        return ptr::null_mut();
    };
    unsafe {
        let provider = new_fn();
        if provider.is_null() {
            return ptr::null_mut();
        }
        apply_theme_css_with_font(api, provider, theme, font_preset_id);
        let screen = screen_fn();
        if !screen.is_null() {
            add_fn(screen, provider, GTK_STYLE_PROVIDER_PRIORITY_USER);
        }
        provider
    }
}

pub fn set_widget_name(api: &WebKitApi, widget: *mut c_void, name: &str) {
    if !widget.is_null()
        && let Some(set_name) = api.gtk_widget_set_name
    {
        let c = WebKitApi::cstring(name);
        unsafe { set_name(widget, c.as_ptr()) };
    }
}

fn set_tooltip(api: &WebKitApi, widget: *mut c_void, tip: &str) {
    if !widget.is_null()
        && let Some(set_tip) = api.gtk_widget_set_tooltip_text
    {
        let c = WebKitApi::cstring(tip);
        unsafe { set_tip(widget, c.as_ptr()) };
    }
}

pub fn make_clean_tab_title(title: &str, url: &str) -> String {
    let t = title.trim();
    if !t.is_empty() {
        let cut = t.floor_char_boundary(28.min(t.len()));
        return match cut < t.len() {
            true => format!("{}...", &t[..cut]),
            false => t.to_string(),
        };
    }
    let clean_u = url
        .trim()
        .strip_prefix("https://")
        .or_else(|| url.trim().strip_prefix("http://"))
        .unwrap_or(url.trim());
    let host = clean_u.split('/').next().unwrap_or("");
    if !host.is_empty() && host != "about:blank" {
        return host.to_string();
    }
    "New Tab".to_string()
}

pub fn update_header_title(api: &WebKitApi, handles: &ChromeHandles, title: &str, url: &str) {
    let clean = make_clean_tab_title(title, url);
    if !handles.window.is_null() {
        let win_title = match clean.as_str() {
            "New Tab" => ZBROWSER_APP_NAME.to_string(),
            other => format!("{other} — {ZBROWSER_APP_NAME}"),
        };
        let c = WebKitApi::cstring(&win_title);
        unsafe { (api.gtk_window_set_title)(handles.window, c.as_ptr()) };
    }
    for entry in [handles.url_entry, handles.top_url_entry] {
        if !entry.is_null()
            && let Some(set_txt) = api.gtk_entry_set_text
        {
            let focused = api
                .gtk_widget_has_focus
                .map(|f| unsafe { f(entry) != 0 })
                .unwrap_or(false);
            if !focused {
                let display = match url.trim() {
                    "" | "about:blank" | "about:home" | ZBROWSER_START_PAGE_URI => "",
                    other => other,
                };
                let c = WebKitApi::cstring(display);
                unsafe { set_txt(entry, c.as_ptr()) };
            }
        }
    }
    if !handles.title_label.is_null()
        && let Some(set_txt) = api.gtk_label_set_text
    {
        let display = match clean.as_str() {
            "New Tab" => ZBROWSER_APP_NAME.to_string(),
            other => other.to_string(),
        };
        let c = WebKitApi::cstring(&display);
        unsafe { set_txt(handles.title_label, c.as_ptr()) };
    }
    if !handles.topbar_page_btn.is_null() {
        let tip = match url.trim() {
            "" | "about:blank" | "about:home" | ZBROWSER_START_PAGE_URI => {
                "Open sidebar address bar (Ctrl+L)".to_string()
            }
            other => format!("{other}\nClick or press Ctrl+L to search / navigate"),
        };
        set_tooltip(api, handles.topbar_page_btn, &tip);
    }
}

pub fn update_header_progress(api: &WebKitApi, handles: &ChromeHandles, progress: f64) {
    let clamped = match progress {
        p if !p.is_finite() || p <= 0.01 || p >= 0.99 => 0.0,
        p => p.clamp(0.02, 0.98),
    };
    if let Some(set_prog) = api.gtk_entry_set_progress_fraction {
        for entry in [handles.url_entry, handles.top_url_entry] {
            if !entry.is_null() {
                unsafe { set_prog(entry, clamped) };
            }
        }
    }
}

/// Swaps the reload control icon & tooltip cleanly between Reload (`↻`) and Stop (`×`)
/// while the active tab is navigating.
pub fn update_reload_button_loading(
    api: &WebKitApi,
    handles: &ChromeHandles,
    theme: &BrowserThemeColors,
    icon_pack_id: &str,
    is_loading: bool,
) {
    let bg = sanitize_css_color(&theme.bg, "#0a0a0b");
    let muted = sanitize_css_color(&theme.muted, "#a1a1aa");
    let accent = sanitize_css_color(&theme.accent, "#ea5829");
    let (icon, color, fallback, tip) = match is_loading {
        true => (ChromeIcon::WinClose, accent.as_str(), "×", "Stop loading (Esc)"),
        false => (ChromeIcon::Reload, muted.as_str(), "↻", "Reload (Ctrl+R)"),
    };
    for btn in [handles.reload_btn, handles.top_reload_btn] {
        if !btn.is_null() {
            set_button_svg_icon(api, btn, icon_pack_id, icon, color, &bg, 15, fallback, None);
            set_tooltip(api, btn, tip);
        }
    }
}

/// Renders the pass-through native Cairo navigation overlay on top of the viewport:
/// 1. Subtle cubic-eased dissolve veil (`veil_alpha`) during page commit & tab switches.
/// 2. Sleek 2.5px top-edge `theme.accent` progress bar with soft traveling sheen shimmer.
/// Draws nothing outside active pixels so the underlying WebKitWebView stays 100% unobstructed.
#[allow(clippy::too_many_arguments)]
pub fn draw_nav_overlay_cairo(
    api: &WebKitApi,
    cr: *mut c_void,
    width: f64,
    height: f64,
    theme: &BrowserThemeColors,
    page_bg: Option<(u8, u8, u8)>,
    displayed_progress: f64,
    progress_alpha: f64,
    shimmer_phase: f64,
    veil_alpha: f64,
) {
    if cr.is_null() || width <= 1.0 || height <= 1.0 {
        return;
    }
    let (Some(save), Some(restore), Some(set_rgba), Some(rect), Some(fill)) = (
        api.cairo_save,
        api.cairo_restore,
        api.cairo_set_source_rgba,
        api.cairo_rectangle,
        api.cairo_fill,
    ) else {
        return;
    };
    let (ar, ag, ab) = parse_hex_rgb(&theme.accent).unwrap_or((234, 88, 41));
    let (ar_f, ag_f, ab_f) = (
        f64::from(ar) / 255.0,
        f64::from(ag) / 255.0,
        f64::from(ab) / 255.0,
    );

    unsafe {
        save(cr);

        // 1. Subtle cubic-eased dissolve veil matching the page/theme canvas on commit & tab switch.
        if veil_alpha > 0.004 {
            let (vr, vg, vb) = page_bg
                .unwrap_or_else(|| parse_hex_rgb(&theme.bg).unwrap_or((10, 10, 11)));
            let alpha = (veil_alpha.clamp(0.0, 1.0)) * ZBROWSER_NAV_VEIL_MAX_ALPHA;
            set_rgba(
                cr,
                f64::from(vr) / 255.0,
                f64::from(vg) / 255.0,
                f64::from(vb) / 255.0,
                alpha,
            );
            rect(cr, 0.0, 0.0, width, height);
            fill(cr);

            // Soft 1.5px accent whisper along the top rim while transitioning.
            set_rgba(cr, ar_f, ag_f, ab_f, veil_alpha.clamp(0.0, 1.0) * 0.24);
            rect(cr, 0.0, 0.0, width, 1.5);
            fill(cr);
        }

        // 2. Silky 2.5px top-edge loading progress bar with traveling sheen & soft leading glow,
        //    inset cleanly inside the rounded viewport bezel corners.
        if progress_alpha > 0.004 && displayed_progress > 0.005 {
            let pa = progress_alpha.clamp(0.0, 1.0);
            let bar_h = ZBROWSER_NAV_PROGRESS_BAR_HEIGHT_PX;
            let inset_x = (f64::from(ZBROWSER_VIEWPORT_CORNER_RADIUS_PX) * 0.7).min(width * 0.1);
            let track_w = (width - inset_x * 2.0).max(12.0);
            let bar_w = (track_w * displayed_progress.clamp(0.0, 1.0)).clamp(12.0, track_w);

            // Subtle top track hairline so the accent bar reads crisply over both light & dark pages.
            let (br, bg_g, bb) = parse_hex_rgb(&theme.border).unwrap_or((38, 38, 43));
            set_rgba(
                cr,
                f64::from(br) / 255.0,
                f64::from(bg_g) / 255.0,
                f64::from(bb) / 255.0,
                0.22 * pa,
            );
            rect(cr, inset_x, 0.0, track_w, bar_h);
            fill(cr);

            // Accent gradient bar with gentle luminous highlight sweeping toward the leading tip.
            if let (Some(pat_lin), Some(add_stop), Some(set_src), Some(pat_destroy)) = (
                api.cairo_pattern_create_linear,
                api.cairo_pattern_add_color_stop_rgba,
                api.cairo_set_source,
                api.cairo_pattern_destroy,
            ) {
                let pat = pat_lin(inset_x, 0.0, inset_x + bar_w, 0.0);
                if !pat.is_null() {
                    let (tr, tg, tb) = parse_hex_rgb(&theme.text).unwrap_or((245, 245, 246));
                    let sheen_r = ar_f * 0.62 + (f64::from(tr) / 255.0) * 0.38;
                    let sheen_g = ag_f * 0.62 + (f64::from(tg) / 255.0) * 0.38;
                    let sheen_b = ab_f * 0.62 + (f64::from(tb) / 255.0) * 0.38;
                    add_stop(pat, 0.0, ar_f, ag_f, ab_f, 0.72 * pa);
                    if displayed_progress < 0.99 {
                        let center = shimmer_phase.clamp(0.08, 0.92);
                        let left = (center - 0.14).max(0.02);
                        let right = (center + 0.14).min(0.96);
                        add_stop(pat, left, ar_f, ag_f, ab_f, 0.88 * pa);
                        add_stop(pat, center, sheen_r, sheen_g, sheen_b, 1.0 * pa);
                        add_stop(pat, right, ar_f, ag_f, ab_f, 0.92 * pa);
                    }
                    add_stop(pat, 1.0, sheen_r, sheen_g, sheen_b, 1.0 * pa);
                    set_src(cr, pat);
                    rect(cr, inset_x, 0.0, bar_w, bar_h);
                    fill(cr);
                    pat_destroy(pat);
                } else {
                    set_rgba(cr, ar_f, ag_f, ab_f, 0.96 * pa);
                    rect(cr, inset_x, 0.0, bar_w, bar_h);
                    fill(cr);
                }

                // Soft vertical glow directly beneath the active bar (4.5px subtle bloom).
                let glow = pat_lin(0.0, bar_h, 0.0, bar_h + 4.5);
                if !glow.is_null() {
                    add_stop(glow, 0.0, ar_f, ag_f, ab_f, 0.24 * pa);
                    add_stop(glow, 1.0, ar_f, ag_f, ab_f, 0.0);
                    set_src(cr, glow);
                    rect(cr, inset_x, bar_h, bar_w, 4.5);
                    fill(cr);
                    pat_destroy(glow);
                }
            } else {
                set_rgba(cr, ar_f, ag_f, ab_f, 0.96 * pa);
                rect(cr, inset_x, 0.0, bar_w, bar_h);
                fill(cr);
            }
        }

        restore(cr);
    }
}

pub fn is_topbar_visible(api: &WebKitApi, handles: &ChromeHandles) -> bool {
    !handles.topbar_box.is_null()
        && api
            .gtk_widget_get_visible
            .map(|f| unsafe { f(handles.topbar_box) != 0 })
            .unwrap_or(false)
}

/// Switches native GTK3 chrome live between `Left Sidebar` (`is_top_bar = false`) and
/// `Top Bar` (`is_top_bar = true`) without restarting the browser.
pub fn apply_shell_layout_chrome(api: &WebKitApi, handles: &ChromeHandles, is_top_bar: bool) {
    if !handles.topbar_box.is_null() {
        match is_top_bar {
            true => unsafe { (api.gtk_widget_show)(handles.topbar_box) },
            false => {
                if let Some(hide_fn) = api.gtk_widget_hide {
                    unsafe { hide_fn(handles.topbar_box) };
                }
            }
        }
    }
    if !handles.sidebar_hotedge.is_null() {
        match is_top_bar {
            true => {
                if let Some(hide_fn) = api.gtk_widget_hide {
                    unsafe { hide_fn(handles.sidebar_hotedge) };
                }
            }
            false => unsafe { (api.gtk_widget_show)(handles.sidebar_hotedge) },
        }
    }
    if !handles.content_box.is_null() {
        set_widget_name(
            api,
            handles.content_box,
            match is_top_bar {
                true => "zenko-viewport-frame-top",
                false => "zenko-viewport-frame",
            },
        );
    }
    if is_top_bar {
        set_sidebar_visible(api, handles, false);
    }
}

pub fn focus_url_bar(api: &WebKitApi, handles: &ChromeHandles) {
    let target = match is_topbar_visible(api, handles) && !handles.top_url_entry.is_null() {
        true => handles.top_url_entry,
        false => handles.url_entry,
    };
    if target.is_null() {
        return;
    }
    if let Some(grab) = api.gtk_widget_grab_focus {
        unsafe { grab(target) };
    }
    if let Some(sel) = api.gtk_editable_select_region {
        unsafe { sel(target, 0, -1) };
    }
}

pub fn update_bookmark_star(api: &WebKitApi, handles: &ChromeHandles, bookmarked: bool) {
    update_bookmark_star_with_style(
        api,
        handles,
        &BrowserThemeColors::default(),
        ZBROWSER_DEFAULT_ICON_PACK,
        bookmarked,
    );
}

pub fn update_bookmark_star_with_style(
    api: &WebKitApi,
    handles: &ChromeHandles,
    theme: &BrowserThemeColors,
    icon_pack_id: &str,
    bookmarked: bool,
) {
    let bg = sanitize_css_color(&theme.bg, "#0a0a0b");
    let muted = sanitize_css_color(&theme.muted, "#a1a1aa");
    let accent = sanitize_css_color(&theme.accent, "#ea5829");
    for btn in [handles.bookmark_btn, handles.top_bookmark_btn] {
        if btn.is_null() {
            continue;
        }
        set_button_svg_icon(
            api,
            btn,
            icon_pack_id,
            match bookmarked {
                true => ChromeIcon::BookmarkFilled,
                false => ChromeIcon::Bookmark,
            },
            match bookmarked {
                true => &accent,
                false => &muted,
            },
            &bg,
            14,
            match bookmarked {
                true => "★",
                false => "☆",
            },
            None,
        );
        set_widget_name(
            api,
            btn,
            match bookmarked {
                true => "zenko-bookmark-active",
                false => "zenko-bookmark",
            },
        );
    }
}

fn sidebar_visibility_widget(handles: &ChromeHandles) -> *mut c_void {
    if !handles.sidebar_stage.is_null() {
        handles.sidebar_stage
    } else if !handles.sidebar_event_box.is_null() {
        handles.sidebar_event_box
    } else {
        handles.sidebar
    }
}

pub fn is_sidebar_visible(api: &WebKitApi, handles: &ChromeHandles) -> bool {
    let target = sidebar_visibility_widget(handles);
    if target.is_null() {
        return false;
    }
    api.gtk_widget_get_visible
        .map(|f| unsafe { f(target) != 0 })
        .unwrap_or(false)
}

/// Toggles the side-by-side left sidebar (`Ctrl+B`) and returns the new visibility state.
pub fn toggle_sidebar(api: &WebKitApi, handles: &ChromeHandles) -> bool {
    let next_visible = !is_sidebar_visible(api, handles);
    set_sidebar_visible(api, handles, next_visible);
    next_visible
}

/// Returns the exact live or preferred horizontal width (in CSS/GTK pixels) of the left sidebar
/// so side-by-side content margins and synchronized expand commits align to the exact pixel.
pub fn sidebar_effective_width(api: &WebKitApi, handles: &ChromeHandles) -> c_int {
    let target = match handles.sidebar_event_box.is_null() {
        true => handles.sidebar,
        false => handles.sidebar_event_box,
    };
    if target.is_null() {
        return ZBROWSER_SIDEBAR_WIDTH_PX;
    }
    if is_sidebar_visible(api, handles)
        && let Some(get_alloc) = api.gtk_widget_get_allocation
    {
        let mut alloc = crate::ffi::GtkAllocation {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
        unsafe { get_alloc(target, &mut alloc) };
        if alloc.width >= ZBROWSER_SIDEBAR_WIDTH_PX {
            return alloc.width;
        }
    }
    let measure_target = match handles.sidebar.is_null() {
        true => target,
        false => handles.sidebar,
    };
    if let Some(get_pref) = api.gtk_widget_get_preferred_width {
        let mut min_w: c_int = 0;
        let mut nat_w: c_int = 0;
        unsafe { get_pref(measure_target, &mut min_w, &mut nat_w) };
        if min_w >= ZBROWSER_SIDEBAR_WIDTH_PX {
            return min_w;
        }
    }
    ZBROWSER_SIDEBAR_WIDTH_PX
}

/// Positions and sizes `content_box` inside the clipping `GtkLayout` viewport stage.
/// Enables true Firefox WebRender-style synchronized expand commits: while closing the left
/// sidebar, `content_box` expands to full stage width while staying anchored at `x = inset`
/// (overflow clipped by `GtkLayout`'s native `GdkWindow`) until WebKit commits the full-width
/// frame, then shifts to `x = 0` in one vsync with zero right-side void and zero extra resize.
pub fn apply_viewport_stage_geometry(
    api: &WebKitApi,
    handles: &ChromeHandles,
    x: c_int,
    w: c_int,
    h: c_int,
) {
    if handles.content_box.is_null() {
        return;
    }
    if !handles.viewport_stage.is_null()
        && w > 0
        && h > 0
        && let (Some(set_sz), Some(mv), Some(set_req)) = (
            api.gtk_layout_set_size,
            api.gtk_layout_move,
            api.gtk_widget_set_size_request,
        )
    {
        let clamped_x = x.max(0);
        let stage_span_w = (clamped_x + w).max(w) as libc::c_uint;
        unsafe {
            set_sz(handles.viewport_stage, stage_span_w, h as libc::c_uint);
            set_req(handles.content_box, w, h);
            mv(handles.viewport_stage, handles.content_box, clamped_x, 0);
        }
        return;
    }
    if let Some(set_ms) = api.gtk_widget_set_margin_start {
        unsafe { set_ms(handles.content_box, x.max(0)) };
    }
}

/// Positions and sizes the left sidebar inside its clipping `GtkLayout` stage (`sidebar_stage`)
/// for smooth 60 FPS slide + opacity transitions without reflowing inner sidebar controls.
pub fn apply_sidebar_stage_frame(
    api: &WebKitApi,
    handles: &ChromeHandles,
    progress: f64,
    full_w: c_int,
    stage_h: c_int,
    opacity: f64,
) {
    let inner = match handles.sidebar_event_box.is_null() {
        true => handles.sidebar,
        false => handles.sidebar_event_box,
    };
    if inner.is_null() {
        return;
    }
    if let Some(set_op) = api.gtk_widget_set_opacity {
        unsafe { set_op(inner, opacity.clamp(0.0, 1.0)) };
    }
    if handles.sidebar_stage.is_null() || full_w <= 0 || stage_h <= 0 {
        return;
    }
    let clamped_p = progress.clamp(0.0, 1.0);
    let vis_w = ((f64::from(full_w) * clamped_p).round() as c_int).clamp(1, full_w);
    let inner_x = vis_w - full_w;
    if let (Some(set_sz), Some(mv), Some(set_req)) = (
        api.gtk_layout_set_size,
        api.gtk_layout_move,
        api.gtk_widget_set_size_request,
    ) {
        unsafe {
            set_sz(handles.sidebar_stage, full_w as libc::c_uint, stage_h as libc::c_uint);
            set_req(inner, full_w, stage_h);
            mv(handles.sidebar_stage, inner, inner_x, 0);
            set_req(handles.sidebar_stage, vis_w, stage_h);
        }
    }
}

/// Positions and sizes the DevTools WebView inside its clipping `GtkLayout` overlay stage
/// (`devtools_anim_stage`) for smooth 60 FPS slide + opacity open/close matching the left sidebar.
pub fn apply_devtools_stage_frame(
    api: &WebKitApi,
    handles: &ChromeHandles,
    dt_view: *mut c_void,
    dock_bottom: bool,
    progress: f64,
    pane_sz: c_int,
    vp_w: c_int,
    vp_h: c_int,
    opacity: f64,
) {
    let stage = handles.devtools_anim_stage;
    if stage.is_null() || dt_view.is_null() || pane_sz <= 0 || vp_w <= 0 || vp_h <= 0 {
        return;
    }
    let clamped_p = progress.clamp(0.0, 1.0);
    let vis_sz = ((f64::from(pane_sz) * clamped_p).round() as c_int).clamp(1, pane_sz);
    set_widget_name(
        api,
        stage,
        match dock_bottom {
            true => "zenko-devtools-anim-stage",
            false => "zenko-devtools-anim-stage-right",
        },
    );
    if let (Some(set_ha), Some(set_va)) = (api.gtk_widget_set_halign, api.gtk_widget_set_valign) {
        unsafe {
            match dock_bottom {
                true => {
                    set_ha(stage, crate::ffi::GTK_ALIGN_FILL);
                    set_va(stage, crate::ffi::GTK_ALIGN_END);
                }
                false => {
                    set_ha(stage, crate::ffi::GTK_ALIGN_END);
                    set_va(stage, crate::ffi::GTK_ALIGN_FILL);
                }
            }
        }
    }
    if let (Some(set_sz), Some(mv), Some(set_req)) = (
        api.gtk_layout_set_size,
        api.gtk_layout_move,
        api.gtk_widget_set_size_request,
    ) {
        unsafe {
            match dock_bottom {
                true => {
                    set_sz(stage, vp_w as libc::c_uint, pane_sz as libc::c_uint);
                    set_req(dt_view, vp_w, pane_sz);
                    mv(stage, dt_view, 0, 0);
                    set_req(stage, vp_w, vis_sz);
                }
                false => {
                    set_sz(stage, pane_sz as libc::c_uint, vp_h as libc::c_uint);
                    set_req(dt_view, pane_sz, vp_h);
                    mv(stage, dt_view, 0, 0);
                    set_req(stage, vis_sz, vp_h);
                }
            }
        }
    }
    if let Some(set_op) = api.gtk_widget_set_opacity {
        unsafe { set_op(dt_view, opacity.clamp(0.0, 1.0)) };
    }
}

/// Atomically shows or hides the left sidebar widget inside the root overlay.
pub fn set_sidebar_visible(api: &WebKitApi, handles: &ChromeHandles, visible: bool) {
    let target = sidebar_visibility_widget(handles);
    if target.is_null() {
        return;
    }
    match visible {
        true => unsafe { (api.gtk_widget_show)(target) },
        false => {
            if let Some(hide_fn) = api.gtk_widget_hide {
                unsafe { hide_fn(target) };
            }
        }
    }
}

/// Switches the left sidebar's primary pane in-place between Tabs (`false`) and
/// Firefox-style inline Bookmarks (`true`).
pub fn set_sidebar_bookmarks_mode(
    api: &WebKitApi,
    handles: &ChromeHandles,
    show_bookmarks: bool,
) {
    if handles.sidebar_tabs_pane.is_null() || handles.sidebar_bm_pane.is_null() {
        return;
    }
    if show_bookmarks {
        if let Some(hide_fn) = api.gtk_widget_hide {
            unsafe { hide_fn(handles.sidebar_tabs_pane) };
        }
        unsafe { (api.gtk_widget_show)(handles.sidebar_bm_pane) };
    } else {
        if let Some(hide_fn) = api.gtk_widget_hide {
            unsafe { hide_fn(handles.sidebar_bm_pane) };
        }
        hide_sidebar_bm_folder_bar(api, handles);
        unsafe { (api.gtk_widget_show)(handles.sidebar_tabs_pane) };
    }
    if !handles.sidebar_bm_action_btn.is_null() {
        set_widget_name(
            api,
            handles.sidebar_bm_action_btn,
            match show_bookmarks {
                true => "zenko-sidebar-action-active",
                false => "zenko-sidebar-action",
            },
        );
    }
}

pub fn is_sidebar_bm_folder_bar_visible(api: &WebKitApi, handles: &ChromeHandles) -> bool {
    if handles.sidebar_bm_folder_bar.is_null() {
        return false;
    }
    api.gtk_widget_get_visible
        .map(|f| unsafe { f(handles.sidebar_bm_folder_bar) != 0 })
        .unwrap_or(false)
}

/// Shows the inline folder create/rename input bar inside the Bookmarks sidebar.
pub fn show_sidebar_bm_folder_bar(
    api: &WebKitApi,
    handles: &ChromeHandles,
    initial_text: &str,
    placeholder: &str,
    confirm_label: &str,
) {
    if handles.sidebar_bm_folder_bar.is_null() {
        return;
    }
    if !handles.sidebar_bm_folder_entry.is_null() {
        if let Some(set_ph) = api.gtk_entry_set_placeholder_text {
            let c_ph = WebKitApi::cstring(placeholder);
            unsafe { set_ph(handles.sidebar_bm_folder_entry, c_ph.as_ptr()) };
        }
        if let Some(set_txt) = api.gtk_entry_set_text {
            let c_txt = WebKitApi::cstring(initial_text);
            unsafe { set_txt(handles.sidebar_bm_folder_entry, c_txt.as_ptr()) };
        }
    }
    if !handles.sidebar_bm_folder_ok_btn.is_null()
        && let Some(set_lbl) = api.gtk_button_set_label
    {
        let c_lbl = WebKitApi::cstring(confirm_label);
        unsafe { set_lbl(handles.sidebar_bm_folder_ok_btn, c_lbl.as_ptr()) };
    }
    unsafe { (api.gtk_widget_show)(handles.sidebar_bm_folder_bar) };
    if !handles.sidebar_bm_folder_entry.is_null() {
        if let Some(grab) = api.gtk_widget_grab_focus {
            unsafe { grab(handles.sidebar_bm_folder_entry) };
        }
        if let Some(sel) = api.gtk_editable_select_region {
            unsafe { sel(handles.sidebar_bm_folder_entry, 0, -1) };
        }
    }
}

pub fn hide_sidebar_bm_folder_bar(api: &WebKitApi, handles: &ChromeHandles) {
    if handles.sidebar_bm_folder_bar.is_null() {
        return;
    }
    if !handles.sidebar_bm_folder_entry.is_null()
        && let Some(set_txt) = api.gtk_entry_set_text
    {
        let empty = WebKitApi::cstring("");
        unsafe { set_txt(handles.sidebar_bm_folder_entry, empty.as_ptr()) };
    }
    if let Some(hide_fn) = api.gtk_widget_hide {
        unsafe { hide_fn(handles.sidebar_bm_folder_bar) };
    }
}

struct SidebarValueCtx {
    value: String,
    callback: fn(&str),
}

extern "C" fn on_sidebar_value_clicked(_btn: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const SidebarValueCtx) };
    (ctx.callback)(&ctx.value);
}

extern "C" fn drop_sidebar_value_ctx(user_data: *mut c_void) {
    if !user_data.is_null() {
        unsafe {
            let _ = Box::from_raw(user_data as *mut SidebarValueCtx);
        }
    }
}

fn clear_container_children(api: &WebKitApi, container: *mut c_void) {
    if container.is_null() {
        return;
    }
    let Some(get_children) = api.gtk_container_get_children else {
        return;
    };
    unsafe {
        let list = get_children(container);
        let mut cur: *mut GList = list;
        while !cur.is_null() {
            let child = (*cur).data;
            if !child.is_null() {
                (api.gtk_widget_destroy)(child);
            }
            cur = (*cur).next;
        }
        if !list.is_null()
            && let Some(free_fn) = api.g_list_free
        {
            free_fn(list);
        }
    }
}

fn style_left_ellipsized_button(api: &WebKitApi, btn: *mut c_void) {
    if btn.is_null() {
        return;
    }
    if let Some(get_child) = api.gtk_bin_get_child {
        unsafe {
            let lbl = get_child(btn);
            if !lbl.is_null() {
                if let Some(ell) = api.gtk_label_set_ellipsize {
                    ell(lbl, PANGO_ELLIPSIZE_END);
                }
                if let Some(xalign) = api.gtk_label_set_xalign {
                    xalign(lbl, 0.0);
                }
            }
        }
    }
}

/// Rich sidebar tab descriptor supporting live website favicons, Containers, Sleeping state,
/// Audio/Mute, and Right-Click Power Menu.
pub struct SidebarTabRenderItem {
    pub id: String,
    pub title: String,
    pub url: String,
    pub favicon_surface: *mut c_void,
    pub is_active: bool,
    pub is_loading: bool,
    pub is_sleeping: bool,
    pub is_playing_audio: bool,
    pub is_muted: bool,
    pub is_pinned: bool,
    pub is_bookmarked: bool,
    pub container_id: String,
    pub workspace_id: String,
    pub workspaces: Vec<(String, String)>,
}

pub struct SidebarEssentialRenderItem {
    pub url: String,
    pub title: String,
    pub favicon_surface: *mut c_void,
    pub is_active: bool,
}

#[derive(Clone, Copy)]
pub struct SidebarEssentialCallbacks {
    pub on_activate: fn(&str),
    pub on_action: fn(&str, &'static str),
}

#[derive(Clone, Copy)]
pub struct SidebarWorkspaceCallbacks {
    pub on_select: fn(&str),
    pub on_action: fn(&str, &'static str),
    pub on_add_clicked: fn(),
}

/// Builds a crisp 16×16 `GtkImage*` widget from WebKit2GTK's live `cairo_surface_t*` favicon,
/// falling back cleanly to a themed vector icon from the active icon pack for internal or icon-less pages.
fn build_favicon_image_widget(
    api: &WebKitApi,
    surface: *mut c_void,
    url: &str,
    theme: &BrowserThemeColors,
    icon_pack_id: &str,
) -> *mut c_void {
    let img_new = match api.gtk_image_new_from_pixbuf {
        Some(f) => f,
        None => return ptr::null_mut(),
    };
    if !surface.is_null()
        && let (Some(get_w), Some(get_h), Some(from_surf)) = (
            api.cairo_image_surface_get_width,
            api.cairo_image_surface_get_height,
            api.gdk_pixbuf_get_from_surface,
        )
    {
        unsafe {
            let w = get_w(surface);
            let h = get_h(surface);
            if w > 0 && h > 0 {
                let raw_pb = from_surf(surface, 0, 0, w, h);
                if !raw_pb.is_null() {
                    let final_pb = match (
                        w != ZBROWSER_FAVICON_SIZE_PX || h != ZBROWSER_FAVICON_SIZE_PX,
                        api.gdk_pixbuf_scale_simple,
                    ) {
                        (true, Some(scale_fn)) => {
                            let scaled = scale_fn(
                                raw_pb,
                                ZBROWSER_FAVICON_SIZE_PX,
                                ZBROWSER_FAVICON_SIZE_PX,
                                GDK_INTERP_BILINEAR,
                            );
                            (api.g_object_unref)(raw_pb);
                            scaled
                        }
                        _ => raw_pb,
                    };
                    if !final_pb.is_null() {
                        let img = img_new(final_pb);
                        (api.g_object_unref)(final_pb);
                        if !img.is_null() {
                            set_widget_name(api, img, "zenko-tab-favicon");
                            return img;
                        }
                    }
                }
            }
        }
    }

    let fallback_icon = match url.trim() {
        u if u.starts_with(ZBROWSER_SETTINGS_PAGE_URI) => ChromeIcon::Settings,
        u if u.starts_with(ZBROWSER_BOOKMARKS_PAGE_URI) => ChromeIcon::Bookmarks,
        u if u.starts_with(ZBROWSER_HISTORY_PAGE_URI) => ChromeIcon::History,
        u if u.is_empty() || u == "about:blank" || u.starts_with(ZBROWSER_START_PAGE_URI) => {
            ChromeIcon::Home
        }
        _ => ChromeIcon::Globe,
    };
    let bg = sanitize_css_color(&theme.bg, "#0a0a0b");
    let muted = sanitize_css_color(&theme.muted, "#a1a1aa");
    let cairo_img = crate::cairo_icons::build_cairo_icon_image(
        api,
        icon_pack_id,
        fallback_icon,
        &muted,
        &bg,
        ZBROWSER_FAVICON_SIZE_PX as u32,
    );
    if !cairo_img.is_null() {
        set_widget_name(api, cairo_img, "zenko-tab-favicon");
        return cairo_img;
    }
    let svg = render_gtk_icon_svg(
        icon_pack_id,
        fallback_icon,
        &muted,
        &bg,
        ZBROWSER_FAVICON_SIZE_PX as u32,
    );
    let pb = decode_bytes_pixbuf(api, svg.as_bytes());
    if pb.is_null() {
        return ptr::null_mut();
    }
    unsafe {
        let img = img_new(pb);
        (api.g_object_unref)(pb);
        if !img.is_null() {
            set_widget_name(api, img, "zenko-tab-favicon");
        }
        img
    }
}

#[derive(Clone, Copy)]
pub struct SidebarTabCallbacks {
    pub on_select_tab: fn(&str),
    pub on_close_tab: fn(&str),
    pub on_toggle_mute_tab: fn(&str),
    pub on_context_action: fn(&str, &'static str),
    pub on_move_tab_workspace: fn(&str, &str),
}

struct TabContextMenuCtx {
    api: WebKitApi,
    tab_id: String,
    is_sleeping: bool,
    is_muted: bool,
    is_pinned: bool,
    is_bookmarked: bool,
    workspace_id: String,
    workspaces: Vec<(String, String)>,
    on_context_action: fn(&str, &'static str),
    on_move_tab_workspace: fn(&str, &str),
}

struct MenuItemDispatchCtx {
    tab_id: String,
    action: &'static str,
    callback: fn(&str, &'static str),
}

struct MoveWorkspaceDispatchCtx {
    tab_id: String,
    workspace_id: String,
    callback: fn(&str, &str),
}

struct PopupMenuDropCtx {
    destroy_fn: unsafe extern "C" fn(*mut c_void),
    unref_fn: unsafe extern "C" fn(*mut c_void),
}

extern "C" fn drop_popup_menu_ctx(data: *mut c_void, _closure: *mut c_void) {
    if !data.is_null() {
        unsafe { drop(Box::from_raw(data as *mut PopupMenuDropCtx)) };
    }
}

extern "C" fn on_tab_menu_selection_done(menu: *mut c_void, user_data: *mut c_void) {
    if menu.is_null() || user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const PopupMenuDropCtx) };
    let destroy = ctx.destroy_fn;
    let unref = ctx.unref_fn;
    unsafe {
        destroy(menu);
        unref(menu);
    }
}

extern "C" fn on_tab_menu_item_activate(_item: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const MenuItemDispatchCtx) };
    (ctx.callback)(&ctx.tab_id, ctx.action);
}

extern "C" fn drop_menu_item_dispatch_ctx(user_data: *mut c_void) {
    if !user_data.is_null() {
        unsafe {
            let _ = Box::from_raw(user_data as *mut MenuItemDispatchCtx);
        }
    }
}

extern "C" fn on_move_ws_item_activate(_item: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const MoveWorkspaceDispatchCtx) };
    (ctx.callback)(&ctx.tab_id, &ctx.workspace_id);
}

extern "C" fn drop_move_ws_dispatch_ctx(user_data: *mut c_void) {
    if !user_data.is_null() {
        unsafe {
            let _ = Box::from_raw(user_data as *mut MoveWorkspaceDispatchCtx);
        }
    }
}

extern "C" fn drop_tab_context_menu_ctx(user_data: *mut c_void) {
    if !user_data.is_null() {
        unsafe {
            let _ = Box::from_raw(user_data as *mut TabContextMenuCtx);
        }
    }
}

fn popup_tab_context_menu(
    ctx: &TabContextMenuCtx,
    anchor_widget: *mut c_void,
    event_ptr: *mut c_void,
) {
    let (Some(menu_new), Some(item_new), Some(sep_new), Some(shell_append)) = (
        ctx.api.gtk_menu_new,
        ctx.api.gtk_menu_item_new_with_label,
        ctx.api.gtk_separator_menu_item_new,
        ctx.api.gtk_menu_shell_append,
    ) else {
        return;
    };

    let pin_label = match ctx.is_pinned {
        true => "Unpin Website from Sidebar",
        false => "Pin Website to Sidebar",
    };
    let bm_label = match ctx.is_bookmarked {
        true => "Remove Bookmark",
        false => "Bookmark Page (Ctrl+D)",
    };
    let mute_label = match ctx.is_muted {
        true => "Unmute Tab (Ctrl+M)",
        false => "Mute Tab (Ctrl+M)",
    };
    let sleep_label = match ctx.is_sleeping {
        true => "Wake Sleeping Tab",
        false => "Sleep / Unload Tab (Free RAM)",
    };

    let mut top_entries: Vec<Option<(String, &'static str)>> = vec![
        Some((pin_label.into(), "toggle_pin_essential")),
        Some((bm_label.into(), "toggle_bookmark")),
        Some(("Preview in Glance".into(), "glance_tab")),
        None,
        Some(("Duplicate Tab".into(), "duplicate")),
        Some((mute_label.into(), "mute")),
        Some((sleep_label.into(), "sleep")),
        Some(("Copy Clean Link".into(), "copy_clean")),
    ];

    let mut bottom_entries: Vec<Option<(String, &'static str)>> = vec![None];
    for preset in ZBROWSER_CONTAINER_PRESETS {
        let act: Option<&'static str> = match preset.id {
            "personal" => Some("container_personal"),
            "work" => Some("container_work"),
            "dev" => Some("container_dev"),
            "banking" => Some("container_banking"),
            "ephemeral" => Some("container_ephemeral"),
            _ => None,
        };
        if let Some(a) = act {
            bottom_entries.push(Some((format!("Reopen in {} Container", preset.label), a)));
        }
    }
    bottom_entries.push(None);
    bottom_entries.push(Some(("Close Other Tabs".into(), "close_others")));
    bottom_entries.push(Some(("Close Tab".into(), "close")));

    let sig_activate = WebKitApi::cstring("activate");
    unsafe {
        let menu = menu_new();
        for entry in top_entries.drain(..) {
            match entry {
                None => shell_append(menu, sep_new()),
                Some((label, action)) => {
                    let c_lbl = WebKitApi::cstring(&label);
                    let item = item_new(c_lbl.as_ptr());
                    let dctx = Box::new(MenuItemDispatchCtx {
                        tab_id: ctx.tab_id.clone(),
                        action,
                        callback: ctx.on_context_action,
                    });
                    (ctx.api.g_signal_connect_data)(
                        item,
                        sig_activate.as_ptr(),
                        on_tab_menu_item_activate as *const c_void,
                        Box::into_raw(dctx) as *mut c_void,
                        drop_menu_item_dispatch_ctx as *const c_void,
                        0,
                    );
                    shell_append(menu, item);
                }
            }
        }

        // Move to Workspace items (exclude current workspace)
        let other_ws: Vec<&(String, String)> = ctx
            .workspaces
            .iter()
            .filter(|(id, _)| id != &ctx.workspace_id)
            .collect();
        if !other_ws.is_empty() {
            shell_append(menu, sep_new());
            for (ws_id, ws_name) in other_ws {
                let lbl = format!("Move to Workspace: {ws_name}");
                let c_lbl = WebKitApi::cstring(&lbl);
                let item = item_new(c_lbl.as_ptr());
                let wctx = Box::new(MoveWorkspaceDispatchCtx {
                    tab_id: ctx.tab_id.clone(),
                    workspace_id: ws_id.clone(),
                    callback: ctx.on_move_tab_workspace,
                });
                (ctx.api.g_signal_connect_data)(
                    item,
                    sig_activate.as_ptr(),
                    on_move_ws_item_activate as *const c_void,
                    Box::into_raw(wctx) as *mut c_void,
                    drop_move_ws_dispatch_ctx as *const c_void,
                    0,
                );
                shell_append(menu, item);
            }
        }

        for entry in bottom_entries.drain(..) {
            match entry {
                None => shell_append(menu, sep_new()),
                Some((label, action)) => {
                    let c_lbl = WebKitApi::cstring(&label);
                    let item = item_new(c_lbl.as_ptr());
                    let dctx = Box::new(MenuItemDispatchCtx {
                        tab_id: ctx.tab_id.clone(),
                        action,
                        callback: ctx.on_context_action,
                    });
                    (ctx.api.g_signal_connect_data)(
                        item,
                        sig_activate.as_ptr(),
                        on_tab_menu_item_activate as *const c_void,
                        Box::into_raw(dctx) as *mut c_void,
                        drop_menu_item_dispatch_ctx as *const c_void,
                        0,
                    );
                    shell_append(menu, item);
                }
            }
        }

        let _ = (ctx.api.g_object_ref_sink)(menu);
        let pctx = Box::new(PopupMenuDropCtx {
            destroy_fn: ctx.api.gtk_widget_destroy,
            unref_fn: ctx.api.g_object_unref,
        });
        let sig_done = WebKitApi::cstring("selection-done");
        (ctx.api.g_signal_connect_data)(
            menu,
            sig_done.as_ptr(),
            on_tab_menu_selection_done as *const c_void,
            Box::into_raw(pctx) as *mut c_void,
            drop_popup_menu_ctx as *const c_void,
            0,
        );
        (ctx.api.gtk_widget_show_all)(menu);
        if !anchor_widget.is_null()
            && let Some(popup_w) = ctx.api.gtk_menu_popup_at_widget
        {
            popup_w(
                menu,
                anchor_widget,
                GDK_GRAVITY_SOUTH_WEST,
                GDK_GRAVITY_NORTH_WEST,
                ptr::null(),
            );
        } else if let Some(popup_ptr) = ctx.api.gtk_menu_popup_at_pointer {
            popup_ptr(menu, event_ptr);
        }
    }
}

extern "C" fn on_sidebar_tab_more_clicked(widget: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const TabContextMenuCtx) };
    popup_tab_context_menu(ctx, widget, ptr::null_mut());
}

extern "C" fn on_sidebar_tab_button_press(
    _widget: *mut c_void,
    event_ptr: *mut c_void,
    user_data: *mut c_void,
) -> libc::c_int {
    if event_ptr.is_null() || user_data.is_null() {
        return 0;
    }
    let ev = unsafe { &*(event_ptr as *const GdkEventButton) };
    if ev.event_type != GDK_BUTTON_PRESS || ev.button != 3 {
        return 0;
    }
    let ctx = unsafe { &*(user_data as *const TabContextMenuCtx) };
    popup_tab_context_menu(ctx, ptr::null_mut(), event_ptr);
    1
}

/// Rebuilds the vertical tab list inside the Zen-style left sidebar with live site favicons,
/// container badges, sleeping state, per-tab audio/mute controls, hover three-dots menu,
/// and right-click power menus.
pub fn sync_sidebar_tabs(
    api: &WebKitApi,
    handles: &ChromeHandles,
    tabs: &[SidebarTabRenderItem],
    theme: &BrowserThemeColors,
    icon_pack_id: &str,
    tabs_ui: &ChromeTabsConfig,
    callbacks: SidebarTabCallbacks,
) {
    if handles.sidebar_tabs_box.is_null() {
        return;
    }
    let (Some(box_new), Some(box_pack_start), Some(btn_new)) = (
        api.gtk_box_new,
        api.gtk_box_pack_start,
        api.gtk_button_new_with_label,
    ) else {
        return;
    };

    clear_container_children(api, handles.sidebar_tabs_box);
    let sig_clicked = WebKitApi::cstring("clicked");
    let sig_btn_press = WebKitApi::cstring("button-press-event");

    unsafe {
        for tab in tabs {
            let row = box_new(GTK_ORIENTATION_HORIZONTAL, 2);
            let row_name = match (tab.is_active, tab.is_sleeping) {
                (true, _) => "zenko-sidebar-tab-active",
                (false, true) => "zenko-sidebar-tab-sleeping",
                (false, false) => "zenko-sidebar-tab",
            };
            set_widget_name(api, row, row_name);

            let c_preset = find_container_preset(&tab.container_id);
            if !c_preset.badge.is_empty() {
                let badge_txt = format!("[{}]", c_preset.badge);
                let b_c = WebKitApi::cstring(&badge_txt);
                let blbl = (api.gtk_label_new)(b_c.as_ptr());
                set_widget_name(api, blbl, "zenko-tab-badge");
                set_tooltip(api, blbl, &format!("Container: {}", c_preset.label));
                box_pack_start(row, blbl, 0, 0, 0);
            }

            let raw_display = make_clean_tab_title(&tab.title, &tab.url);
            let display = match tab.is_sleeping {
                true => format!("☾ {raw_display}"),
                false => raw_display,
            };
            let empty_c = WebKitApi::cstring("");
            let sel_btn = btn_new(empty_c.as_ptr());
            set_widget_name(api, sel_btn, "zenko-sidebar-tab-btn");

            let inner = box_new(GTK_ORIENTATION_HORIZONTAL, 6);
            if tab.is_loading {
                let dot_c = WebKitApi::cstring("●");
                let dlbl = (api.gtk_label_new)(dot_c.as_ptr());
                set_widget_name(api, dlbl, "zenko-tab-loading-dot");
                box_pack_start(inner, dlbl, 0, 0, 0);
            } else {
                let fav_img = build_favicon_image_widget(
                    api,
                    tab.favicon_surface,
                    &tab.url,
                    theme,
                    icon_pack_id,
                );
                if !fav_img.is_null() {
                    box_pack_start(inner, fav_img, 0, 0, 0);
                }
            }
            let lbl_c = WebKitApi::cstring(&display);
            let tlbl = (api.gtk_label_new)(lbl_c.as_ptr());
            if let Some(ell) = api.gtk_label_set_ellipsize {
                ell(tlbl, PANGO_ELLIPSIZE_END);
            }
            if let Some(xalign) = api.gtk_label_set_xalign {
                xalign(tlbl, 0.0);
            }
            box_pack_start(inner, tlbl, 1, 1, 0);
            if let (Some(get_child), Some(rem_child)) = (api.gtk_bin_get_child, api.gtk_container_remove) {
                let old = get_child(sel_btn);
                if !old.is_null() {
                    rem_child(sel_btn, old);
                }
            }
            (api.gtk_container_add)(sel_btn, inner);

            let tip = match tab.url.trim().is_empty() {
                true => format!("{display}\nRight-click for tab actions"),
                false => format!("{display}\n{}\nRight-click for tab actions", tab.url.trim()),
            };
            set_tooltip(api, sel_btn, &tip);

            let sel_ctx = Box::new(SidebarValueCtx {
                value: tab.id.clone(),
                callback: callbacks.on_select_tab,
            });
            (api.g_signal_connect_data)(
                sel_btn,
                sig_clicked.as_ptr(),
                on_sidebar_value_clicked as *const c_void,
                Box::into_raw(sel_ctx) as *mut c_void,
                drop_sidebar_value_ctx as *const c_void,
                0,
            );
            let menu_ctx = Box::new(TabContextMenuCtx {
                api: *api,
                tab_id: tab.id.clone(),
                is_sleeping: tab.is_sleeping,
                is_muted: tab.is_muted,
                is_pinned: tab.is_pinned,
                is_bookmarked: tab.is_bookmarked,
                workspace_id: tab.workspace_id.clone(),
                workspaces: tab.workspaces.clone(),
                on_context_action: callbacks.on_context_action,
                on_move_tab_workspace: callbacks.on_move_tab_workspace,
            });
            (api.g_signal_connect_data)(
                sel_btn,
                sig_btn_press.as_ptr(),
                on_sidebar_tab_button_press as *const c_void,
                Box::into_raw(menu_ctx) as *mut c_void,
                drop_tab_context_menu_ctx as *const c_void,
                0,
            );
            box_pack_start(row, sel_btn, 1, 1, 0);

            if tabs_ui.show_audio_badge && (tab.is_playing_audio || tab.is_muted) {
                let aglyph = match tab.is_muted {
                    true => "✕♪",
                    false => "♪",
                };
                let ac = WebKitApi::cstring(aglyph);
                let abtn = btn_new(ac.as_ptr());
                set_widget_name(api, abtn, "zenko-tab-audio");
                set_tooltip(
                    api,
                    abtn,
                    match tab.is_muted {
                        true => "Unmute tab audio (Ctrl+M)",
                        false => "Mute tab audio (Ctrl+M)",
                    },
                );
                let actx = Box::new(SidebarValueCtx {
                    value: tab.id.clone(),
                    callback: callbacks.on_toggle_mute_tab,
                });
                (api.g_signal_connect_data)(
                    abtn,
                    sig_clicked.as_ptr(),
                    on_sidebar_value_clicked as *const c_void,
                    Box::into_raw(actx) as *mut c_void,
                    drop_sidebar_value_ctx as *const c_void,
                    0,
                );
                box_pack_start(row, abtn, 0, 0, 0);
            }

            // Hover-revealed three-dots (`⋯`) menu button (Pin, Bookmark, Glance, Move Workspace, ...)
            let bg = sanitize_css_color(&theme.bg, "#0a0a0b");
            let muted = sanitize_css_color(&theme.muted, "#a1a1aa");
            let more_c = WebKitApi::cstring("⋯");
            let more_btn = btn_new(more_c.as_ptr());
            set_widget_name(api, more_btn, "zenko-tab-more");
            set_button_svg_icon(
                api,
                more_btn,
                icon_pack_id,
                ChromeIcon::MoreHorizontal,
                &muted,
                &bg,
                13,
                "⋯",
                None,
            );
            set_tooltip(api, more_btn, "Tab menu — Pin, Bookmark, Glance, Workspace");
            let more_ctx = Box::new(TabContextMenuCtx {
                api: *api,
                tab_id: tab.id.clone(),
                is_sleeping: tab.is_sleeping,
                is_muted: tab.is_muted,
                is_pinned: tab.is_pinned,
                is_bookmarked: tab.is_bookmarked,
                workspace_id: tab.workspace_id.clone(),
                workspaces: tab.workspaces.clone(),
                on_context_action: callbacks.on_context_action,
                on_move_tab_workspace: callbacks.on_move_tab_workspace,
            });
            (api.g_signal_connect_data)(
                more_btn,
                sig_clicked.as_ptr(),
                on_sidebar_tab_more_clicked as *const c_void,
                Box::into_raw(more_ctx) as *mut c_void,
                drop_tab_context_menu_ctx as *const c_void,
                0,
            );
            box_pack_start(row, more_btn, 0, 0, 0);

            let close_c = WebKitApi::cstring("×");
            let close_btn = btn_new(close_c.as_ptr());
            set_widget_name(api, close_btn, "zenko-sidebar-tab-close");
            set_button_svg_icon(api, close_btn, icon_pack_id, ChromeIcon::WinClose, &muted, &bg, 11, "×", None);
            set_tooltip(api, close_btn, "Close tab (Ctrl+W)");
            let close_ctx = Box::new(SidebarValueCtx {
                value: tab.id.clone(),
                callback: callbacks.on_close_tab,
            });
            (api.g_signal_connect_data)(
                close_btn,
                sig_clicked.as_ptr(),
                on_sidebar_value_clicked as *const c_void,
                Box::into_raw(close_ctx) as *mut c_void,
                drop_sidebar_value_ctx as *const c_void,
                0,
            );
            box_pack_start(row, close_btn, 0, 0, 0);

            box_pack_start(handles.sidebar_tabs_box, row, 0, 0, 0);
            (api.gtk_widget_show_all)(row);
        }

        // Mirror horizontal tab strip inside the Top Bar shell only when Top Bar is active
        // (avoids destroying & rebuilding hidden GTK tab widgets on every sidebar load update).
        if !handles.top_tabs_box.is_null() && is_topbar_visible(api, handles) {
            clear_container_children(api, handles.top_tabs_box);
            for tab in tabs {
                let chip = box_new(GTK_ORIENTATION_HORIZONTAL, 2);
                let chip_name = match (tab.is_active, tab.is_sleeping) {
                    (true, _) => "zenko-top-tab-active",
                    (false, true) => "zenko-top-tab-sleeping",
                    (false, false) => "zenko-top-tab",
                };
                set_widget_name(api, chip, chip_name);

                let raw_display = make_clean_tab_title(&tab.title, &tab.url);
                let display = match tab.is_sleeping {
                    true => format!("☾ {raw_display}"),
                    false => raw_display,
                };
                let empty_c = WebKitApi::cstring("");
                let sel_btn = btn_new(empty_c.as_ptr());
                set_widget_name(api, sel_btn, "zenko-top-tab-btn");

                let inner = box_new(GTK_ORIENTATION_HORIZONTAL, 5);
                if tab.is_loading {
                    let dot_c = WebKitApi::cstring("●");
                    let dlbl = (api.gtk_label_new)(dot_c.as_ptr());
                    set_widget_name(api, dlbl, "zenko-tab-loading-dot");
                    box_pack_start(inner, dlbl, 0, 0, 0);
                } else {
                    let fav_img = build_favicon_image_widget(
                        api,
                        tab.favicon_surface,
                        &tab.url,
                        theme,
                        icon_pack_id,
                    );
                    if !fav_img.is_null() {
                        box_pack_start(inner, fav_img, 0, 0, 0);
                    }
                }
                let lbl_c = WebKitApi::cstring(&display);
                let tlbl = (api.gtk_label_new)(lbl_c.as_ptr());
                if let Some(ell) = api.gtk_label_set_ellipsize {
                    ell(tlbl, PANGO_ELLIPSIZE_END);
                }
                if let Some(set_mwc) = api.gtk_label_set_max_width_chars {
                    set_mwc(tlbl, 18);
                }
                box_pack_start(inner, tlbl, 1, 1, 0);
                if let (Some(get_child), Some(rem_child)) =
                    (api.gtk_bin_get_child, api.gtk_container_remove)
                {
                    let old = get_child(sel_btn);
                    if !old.is_null() {
                        rem_child(sel_btn, old);
                    }
                }
                (api.gtk_container_add)(sel_btn, inner);
                set_tooltip(
                    api,
                    sel_btn,
                    match tab.url.trim().is_empty() {
                        true => &display,
                        false => tab.url.trim(),
                    },
                );

                let sel_ctx = Box::new(SidebarValueCtx {
                    value: tab.id.clone(),
                    callback: callbacks.on_select_tab,
                });
                (api.g_signal_connect_data)(
                    sel_btn,
                    sig_clicked.as_ptr(),
                    on_sidebar_value_clicked as *const c_void,
                    Box::into_raw(sel_ctx) as *mut c_void,
                    drop_sidebar_value_ctx as *const c_void,
                    0,
                );
                let menu_ctx = Box::new(TabContextMenuCtx {
                    api: *api,
                    tab_id: tab.id.clone(),
                    is_sleeping: tab.is_sleeping,
                    is_muted: tab.is_muted,
                    is_pinned: tab.is_pinned,
                    is_bookmarked: tab.is_bookmarked,
                    workspace_id: tab.workspace_id.clone(),
                    workspaces: tab.workspaces.clone(),
                    on_context_action: callbacks.on_context_action,
                    on_move_tab_workspace: callbacks.on_move_tab_workspace,
                });
                (api.g_signal_connect_data)(
                    sel_btn,
                    sig_btn_press.as_ptr(),
                    on_sidebar_tab_button_press as *const c_void,
                    Box::into_raw(menu_ctx) as *mut c_void,
                    drop_tab_context_menu_ctx as *const c_void,
                    0,
                );
                box_pack_start(chip, sel_btn, 1, 1, 0);

                let close_c = WebKitApi::cstring("×");
                let close_btn = btn_new(close_c.as_ptr());
                set_widget_name(api, close_btn, "zenko-sidebar-tab-close");
                let bg = sanitize_css_color(&theme.bg, "#0a0a0b");
                let muted = sanitize_css_color(&theme.muted, "#a1a1aa");
                set_button_svg_icon(
                    api,
                    close_btn,
                    icon_pack_id,
                    ChromeIcon::WinClose,
                    &muted,
                    &bg,
                    11,
                    "×",
                    None,
                );
                set_tooltip(api, close_btn, "Close tab (Ctrl+W)");
                let close_ctx = Box::new(SidebarValueCtx {
                    value: tab.id.clone(),
                    callback: callbacks.on_close_tab,
                });
                (api.g_signal_connect_data)(
                    close_btn,
                    sig_clicked.as_ptr(),
                    on_sidebar_value_clicked as *const c_void,
                    Box::into_raw(close_ctx) as *mut c_void,
                    drop_sidebar_value_ctx as *const c_void,
                    0,
                );
                box_pack_start(chip, close_btn, 0, 0, 0);
                box_pack_start(handles.top_tabs_box, chip, 0, 0, 0);
                (api.gtk_widget_show_all)(chip);
            }
        }
    }
}

/// Updates the URL bar Zenko Shield button icon, color, and hover tooltip across both shells.
pub fn update_shield_badge(
    api: &WebKitApi,
    handles: &ChromeHandles,
    theme: &BrowserThemeColors,
    icon_pack_id: &str,
    shield_active: bool,
    blocked_count: u64,
    site_host: &str,
) {
    let bg = sanitize_css_color(&theme.bg, "#0a0a0b");
    let muted = sanitize_css_color(&theme.muted, "#a1a1aa");
    let accent = sanitize_css_color(&theme.accent, "#ea5829");
    let tip = match (shield_active, site_host.is_empty()) {
        (true, false) => format!("Zenko Shield active on {site_host} ({blocked_count} blocked) — click for controls"),
        (false, false) => format!("Zenko Shield paused on {site_host} — click to resume"),
        (true, true) => format!("Zenko Shield active ({blocked_count} blocked)"),
        (false, true) => "Zenko Shield paused — click to enable".to_string(),
    };
    for btn in [handles.shield_btn, handles.top_shield_btn] {
        if btn.is_null() {
            continue;
        }
        set_button_svg_icon(
            api,
            btn,
            icon_pack_id,
            match shield_active {
                true => ChromeIcon::Shield,
                false => ChromeIcon::ShieldOff,
            },
            match shield_active {
                true => &accent,
                false => &muted,
            },
            &bg,
            14,
            match shield_active {
                true => "◈",
                false => "◇",
            },
            None,
        );
        set_widget_name(
            api,
            btn,
            match shield_active {
                true => "zenko-shield-btn",
                false => "zenko-shield-btn-paused",
            },
        );
        set_tooltip(api, btn, &tip);
    }
}

fn sync_sidebar_status_pills(api: &WebKitApi, handles: &ChromeHandles) {
    if handles.sidebar_status_pills.is_null() {
        return;
    }
    let zoom_vis = !handles.zoom_pill_btn.is_null()
        && api
            .gtk_widget_get_visible
            .map(|f| unsafe { f(handles.zoom_pill_btn) != 0 })
            .unwrap_or(false);
    let dl_vis = !handles.download_pill.is_null()
        && api
            .gtk_widget_get_visible
            .map(|f| unsafe { f(handles.download_pill) != 0 })
            .unwrap_or(false);
    match zoom_vis || dl_vis {
        true => unsafe { (api.gtk_widget_show)(handles.sidebar_status_pills) },
        false => {
            if let Some(hide_fn) = api.gtk_widget_hide {
                unsafe { hide_fn(handles.sidebar_status_pills) };
            }
        }
    }
}

/// Updates the per-site zoom pill inside the left sidebar (auto-hidden at 100%, click resets to 100%).
pub fn update_zoom_pill(api: &WebKitApi, handles: &ChromeHandles, zoom_level: f64) {
    if handles.zoom_pill_btn.is_null() {
        return;
    }
    let pct = (zoom_level * 100.0).round() as i32;
    if (pct - 100).abs() <= 1 {
        if let Some(hide_fn) = api.gtk_widget_hide {
            unsafe { hide_fn(handles.zoom_pill_btn) };
        }
    } else {
        if let Some(set_lbl) = api.gtk_button_set_label {
            let txt = format!("{pct}%");
            let c = WebKitApi::cstring(&txt);
            unsafe { set_lbl(handles.zoom_pill_btn, c.as_ptr()) };
        }
        unsafe { (api.gtk_widget_show)(handles.zoom_pill_btn) };
    }
    sync_sidebar_status_pills(api, handles);
}

pub fn is_shield_bar_visible(api: &WebKitApi, handles: &ChromeHandles) -> bool {
    !handles.shield_bar.is_null()
        && api
            .gtk_widget_get_visible
            .map(|f| unsafe { f(handles.shield_bar) != 0 })
            .unwrap_or(false)
}

#[allow(clippy::too_many_arguments)]
pub fn show_shield_bar(
    api: &WebKitApi,
    handles: &ChromeHandles,
    host: &str,
    site_paused: bool,
    global_enabled: bool,
    aggressive: bool,
    cookie_banners: bool,
    clean_links: bool,
    blocked_count: u64,
) {
    if handles.shield_bar.is_null() {
        return;
    }
    if !handles.shield_label.is_null()
        && let Some(set_txt) = api.gtk_label_set_text
    {
        let target = match host.is_empty() {
            true => "Global",
            false => host,
        };
        let status = match (global_enabled, site_paused) {
            (false, _) => "Disabled",
            (true, true) => "Paused on site",
            (true, false) => "Active",
        };
        let msg = format!("Zenko Shield · {target} · {status} ({blocked_count} blocked)");
        let c = WebKitApi::cstring(&msg);
        unsafe { set_txt(handles.shield_label, c.as_ptr()) };
    }
    if !handles.shield_site_btn.is_null()
        && let Some(set_lbl) = api.gtk_button_set_label
    {
        let lbl = match site_paused {
            true => "Resume Site",
            false => "Pause Site",
        };
        let c = WebKitApi::cstring(lbl);
        unsafe { set_lbl(handles.shield_site_btn, c.as_ptr()) };
        set_widget_name(
            api,
            handles.shield_site_btn,
            match site_paused {
                true => "zenko-shield-pill-on",
                false => "zenko-shield-pill",
            },
        );
    }
    if !handles.shield_level_btn.is_null()
        && let Some(set_lbl) = api.gtk_button_set_label
    {
        let lbl = match aggressive {
            true => "Level: Aggressive",
            false => "Level: Standard",
        };
        let c = WebKitApi::cstring(lbl);
        unsafe { set_lbl(handles.shield_level_btn, c.as_ptr()) };
    }
    if !handles.shield_cookie_btn.is_null()
        && let Some(set_lbl) = api.gtk_button_set_label
    {
        let c = WebKitApi::cstring(match cookie_banners {
            true => "Cookies: Blocked",
            false => "Cookies: Off",
        });
        unsafe { set_lbl(handles.shield_cookie_btn, c.as_ptr()) };
    }
    if !handles.shield_clean_btn.is_null()
        && let Some(set_lbl) = api.gtk_button_set_label
    {
        let c = WebKitApi::cstring(match clean_links {
            true => "Clean Links: On",
            false => "Clean Links: Off",
        });
        unsafe { set_lbl(handles.shield_clean_btn, c.as_ptr()) };
    }
    unsafe { (api.gtk_widget_show)(handles.shield_bar) };
}

pub fn hide_shield_bar(api: &WebKitApi, handles: &ChromeHandles) {
    if !handles.shield_bar.is_null()
        && let Some(hide_fn) = api.gtk_widget_hide
    {
        unsafe { hide_fn(handles.shield_bar) };
    }
}

pub fn is_palette_bar_visible(api: &WebKitApi, handles: &ChromeHandles) -> bool {
    !handles.palette_bar.is_null()
        && api
            .gtk_widget_get_visible
            .map(|f| unsafe { f(handles.palette_bar) != 0 })
            .unwrap_or(false)
}

pub fn show_palette_bar(api: &WebKitApi, handles: &ChromeHandles) {
    if !handles.palette_bar.is_null() {
        unsafe { (api.gtk_widget_show)(handles.palette_bar) };
    }
}

pub fn hide_palette_bar(api: &WebKitApi, handles: &ChromeHandles) {
    if !handles.palette_bar.is_null()
        && let Some(hide_fn) = api.gtk_widget_hide
    {
        unsafe { hide_fn(handles.palette_bar) };
    }
}

pub fn is_glance_bar_visible(api: &WebKitApi, handles: &ChromeHandles) -> bool {
    !handles.glance_bar.is_null()
        && api
            .gtk_widget_get_visible
            .map(|f| unsafe { f(handles.glance_bar) != 0 })
            .unwrap_or(false)
}

pub fn show_glance_bar(api: &WebKitApi, handles: &ChromeHandles, title_text: &str) {
    if handles.glance_bar.is_null() {
        return;
    }
    if !handles.glance_label.is_null()
        && let Some(set_txt) = api.gtk_label_set_text
    {
        let c = WebKitApi::cstring(title_text);
        unsafe { set_txt(handles.glance_label, c.as_ptr()) };
    }
    unsafe { (api.gtk_widget_show)(handles.glance_bar) };
}

pub fn hide_glance_bar(api: &WebKitApi, handles: &ChromeHandles) {
    if !handles.glance_bar.is_null()
        && let Some(hide_fn) = api.gtk_widget_hide
    {
        unsafe { hide_fn(handles.glance_bar) };
    }
}

pub fn is_site_perm_bar_visible(api: &WebKitApi, handles: &ChromeHandles) -> bool {
    !handles.site_perm_bar.is_null()
        && api
            .gtk_widget_get_visible
            .map(|f| unsafe { f(handles.site_perm_bar) != 0 })
            .unwrap_or(false)
}

pub fn show_site_perm_bar(api: &WebKitApi, handles: &ChromeHandles) {
    if !handles.site_perm_bar.is_null() {
        unsafe { (api.gtk_widget_show)(handles.site_perm_bar) };
    }
    if !handles.site_settings_btn.is_null() {
        set_widget_name(api, handles.site_settings_btn, "zenko-site-settings-active");
    }
    if !handles.top_site_settings_btn.is_null() {
        set_widget_name(api, handles.top_site_settings_btn, "zenko-site-settings-active");
    }
}

pub fn hide_site_perm_bar(api: &WebKitApi, handles: &ChromeHandles) {
    if !handles.site_perm_bar.is_null()
        && let Some(hide_fn) = api.gtk_widget_hide
    {
        unsafe { hide_fn(handles.site_perm_bar) };
    }
    if !handles.site_settings_btn.is_null() {
        set_widget_name(api, handles.site_settings_btn, "zenko-site-settings");
    }
    if !handles.top_site_settings_btn.is_null() {
        set_widget_name(api, handles.top_site_settings_btn, "zenko-site-settings");
    }
}

/// Synchronizes the Additional Settings & Site Permissions panel for the active tab's host.
#[allow(clippy::too_many_arguments)]
pub fn sync_site_perm_panel(
    api: &WebKitApi,
    handles: &ChromeHandles,
    host: &str,
    store: &SitePermissionsStore,
    bookmarked: bool,
    pinned: bool,
    zoom_pct: i32,
) {
    let display_host = match host.trim().is_empty() {
        true => "Current Page",
        false => host.trim(),
    };
    if !handles.site_perm_host_label.is_null()
        && let Some(set_txt) = api.gtk_label_set_text
    {
        let c = WebKitApi::cstring(&format!("Site Settings · {display_host}"));
        unsafe { set_txt(handles.site_perm_host_label, c.as_ptr()) };
    }
    if !handles.site_perm_bm_btn.is_null()
        && let Some(set_lbl) = api.gtk_button_set_label
    {
        let c = WebKitApi::cstring(match bookmarked {
            true => "★ Bookmarked",
            false => "☆ Bookmark",
        });
        unsafe { set_lbl(handles.site_perm_bm_btn, c.as_ptr()) };
        set_widget_name(
            api,
            handles.site_perm_bm_btn,
            match bookmarked {
                true => "zenko-sperm-action-on",
                false => "zenko-sperm-action",
            },
        );
    }
    if !handles.site_perm_pin_btn.is_null()
        && let Some(set_lbl) = api.gtk_button_set_label
    {
        let c = WebKitApi::cstring(match pinned {
            true => "Pinned",
            false => "Pin Site",
        });
        unsafe { set_lbl(handles.site_perm_pin_btn, c.as_ptr()) };
        set_widget_name(
            api,
            handles.site_perm_pin_btn,
            match pinned {
                true => "zenko-sperm-action-on",
                false => "zenko-sperm-action",
            },
        );
    }
    if !handles.site_perm_zoom_label.is_null()
        && let Some(set_lbl) = api.gtk_button_set_label
    {
        let c = WebKitApi::cstring(&format!("{zoom_pct}%"));
        unsafe { set_lbl(handles.site_perm_zoom_label, c.as_ptr()) };
    }
    if let Some(set_lbl) = api.gtk_button_set_label {
        for &(key, btn) in &handles.site_perm_btns {
            if btn.is_null() {
                continue;
            }
            let title = ZBROWSER_SITE_PERMISSION_KEYS
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, l)| *l)
                .unwrap_or(key);
            let state = store.get(host, key);
            let (badge, wname) = match state {
                "allow" => ("Allow", "zenko-sperm-allow"),
                "ask" => ("Ask", "zenko-sperm-ask"),
                _ => ("Block", "zenko-sperm-block"),
            };
            let c = WebKitApi::cstring(&format!("{title}: {badge}"));
            unsafe { set_lbl(btn, c.as_ptr()) };
            set_widget_name(api, btn, wname);
        }
    }
}

/// Applies `ChromeSearchBarConfig` chrome-level visibility (such as showing/hiding the Shield badge).
pub fn set_search_bar_chrome_visibility(
    api: &WebKitApi,
    handles: &ChromeHandles,
    cfg: &ChromeSearchBarConfig,
) {
    for btn in [handles.shield_btn, handles.top_shield_btn] {
        if btn.is_null() {
            continue;
        }
        if cfg.show_shield {
            unsafe { (api.gtk_widget_show)(btn) };
        } else if let Some(hide_fn) = api.gtk_widget_hide {
            unsafe { hide_fn(btn) };
        }
    }
}

pub fn show_ws_create_bar(api: &WebKitApi, handles: &ChromeHandles, initial_name: &str) {
    if handles.sidebar_ws_create_bar.is_null() {
        return;
    }
    if !handles.sidebar_ws_create_entry.is_null() {
        if let Some(set_txt) = api.gtk_entry_set_text {
            let c = WebKitApi::cstring(initial_name);
            unsafe { set_txt(handles.sidebar_ws_create_entry, c.as_ptr()) };
        }
        unsafe { (api.gtk_widget_show)(handles.sidebar_ws_create_bar) };
        if let Some(grab) = api.gtk_widget_grab_focus {
            unsafe { grab(handles.sidebar_ws_create_entry) };
        }
    } else {
        unsafe { (api.gtk_widget_show)(handles.sidebar_ws_create_bar) };
    }
}

pub fn hide_ws_create_bar(api: &WebKitApi, handles: &ChromeHandles) {
    if !handles.sidebar_ws_create_bar.is_null()
        && let Some(hide_fn) = api.gtk_widget_hide
    {
        unsafe { hide_fn(handles.sidebar_ws_create_bar) };
    }
}

struct SimpleContextMenuCtx {
    api: WebKitApi,
    value: String,
    items: Vec<(&'static str, &'static str)>,
    callback: fn(&str, &'static str),
}

extern "C" fn drop_simple_context_menu_ctx(user_data: *mut c_void) {
    if !user_data.is_null() {
        unsafe {
            let _ = Box::from_raw(user_data as *mut SimpleContextMenuCtx);
        }
    }
}

extern "C" fn on_simple_context_menu_press(
    _widget: *mut c_void,
    event_ptr: *mut c_void,
    user_data: *mut c_void,
) -> libc::c_int {
    if event_ptr.is_null() || user_data.is_null() {
        return 0;
    }
    let ev = unsafe { &*(event_ptr as *const GdkEventButton) };
    if ev.event_type != GDK_BUTTON_PRESS || ev.button != 3 {
        return 0;
    }
    let ctx = unsafe { &*(user_data as *const SimpleContextMenuCtx) };
    let (Some(menu_new), Some(item_new), Some(shell_append), Some(popup_ptr)) = (
        ctx.api.gtk_menu_new,
        ctx.api.gtk_menu_item_new_with_label,
        ctx.api.gtk_menu_shell_append,
        ctx.api.gtk_menu_popup_at_pointer,
    ) else {
        return 0;
    };
    let sig_activate = WebKitApi::cstring("activate");
    unsafe {
        let menu = menu_new();
        for &(label, action) in &ctx.items {
            let c_lbl = WebKitApi::cstring(label);
            let item = item_new(c_lbl.as_ptr());
            let dctx = Box::new(MenuItemDispatchCtx {
                tab_id: ctx.value.clone(),
                action,
                callback: ctx.callback,
            });
            (ctx.api.g_signal_connect_data)(
                item,
                sig_activate.as_ptr(),
                on_tab_menu_item_activate as *const c_void,
                Box::into_raw(dctx) as *mut c_void,
                drop_menu_item_dispatch_ctx as *const c_void,
                0,
            );
            shell_append(menu, item);
        }
        let _ = (ctx.api.g_object_ref_sink)(menu);
        let pctx = Box::new(PopupMenuDropCtx {
            destroy_fn: ctx.api.gtk_widget_destroy,
            unref_fn: ctx.api.g_object_unref,
        });
        let sig_done = WebKitApi::cstring("selection-done");
        (ctx.api.g_signal_connect_data)(
            menu,
            sig_done.as_ptr(),
            on_tab_menu_selection_done as *const c_void,
            Box::into_raw(pctx) as *mut c_void,
            drop_popup_menu_ctx as *const c_void,
            0,
        );
        (ctx.api.gtk_widget_show_all)(menu);
        popup_ptr(menu, event_ptr);
    }
    1
}

/// Renders Zen-style Workspace switcher pills above the Search Bar (`Personal`, `Work`, `Dev`, ... + `+`).
pub fn sync_sidebar_workspaces(
    api: &WebKitApi,
    handles: &ChromeHandles,
    workspaces: &[BrowserWorkspace],
    active_workspace_id: &str,
    tab_counts: &[(String, usize)],
    callbacks: SidebarWorkspaceCallbacks,
) {
    if handles.sidebar_ws_bar.is_null() {
        return;
    }
    let (Some(box_pack_start), Some(btn_new)) =
        (api.gtk_box_pack_start, api.gtk_button_new_with_label)
    else {
        return;
    };
    clear_container_children(api, handles.sidebar_ws_bar);
    let sig_clicked = WebKitApi::cstring("clicked");
    let sig_btn_press = WebKitApi::cstring("button-press-event");

    unsafe {
        for ws in workspaces {
            let is_active = ws.id == active_workspace_id;
            let count = tab_counts
                .iter()
                .find(|(id, _)| id == &ws.id)
                .map(|(_, c)| *c)
                .unwrap_or(0);
            let lbl_c = WebKitApi::cstring(&ws.name);
            let btn = btn_new(lbl_c.as_ptr());
            set_widget_name(
                api,
                btn,
                match is_active {
                    true => "zenko-ws-pill-active",
                    false => "zenko-ws-pill",
                },
            );
            if let Some(get_child) = api.gtk_bin_get_child {
                let lbl = get_child(btn);
                if !lbl.is_null()
                    && let Some(ell) = api.gtk_label_set_ellipsize
                {
                    ell(lbl, PANGO_ELLIPSIZE_END);
                }
            }
            set_tooltip(
                api,
                btn,
                &format!(
                    "{} Workspace ({count} tabs)\nRight-click to rename or delete",
                    ws.name
                ),
            );
            let sel_ctx = Box::new(SidebarValueCtx {
                value: ws.id.clone(),
                callback: callbacks.on_select,
            });
            (api.g_signal_connect_data)(
                btn,
                sig_clicked.as_ptr(),
                on_sidebar_value_clicked as *const c_void,
                Box::into_raw(sel_ctx) as *mut c_void,
                drop_sidebar_value_ctx as *const c_void,
                0,
            );
            let rctx = Box::new(SimpleContextMenuCtx {
                api: *api,
                value: ws.id.clone(),
                items: vec![
                    ("Rename Workspace", "ws_rename"),
                    ("Delete Workspace", "ws_delete"),
                ],
                callback: callbacks.on_action,
            });
            (api.g_signal_connect_data)(
                btn,
                sig_btn_press.as_ptr(),
                on_simple_context_menu_press as *const c_void,
                Box::into_raw(rctx) as *mut c_void,
                drop_simple_context_menu_ctx as *const c_void,
                0,
            );
            box_pack_start(handles.sidebar_ws_bar, btn, 1, 1, 0);
        }

        let add_c = WebKitApi::cstring("+");
        let add_btn = btn_new(add_c.as_ptr());
        set_widget_name(api, add_btn, "zenko-ws-add-btn");
        set_tooltip(api, add_btn, "New Workspace");
        let add_ctx = Box::new(HoverCallbackCtx {
            callback: callbacks.on_add_clicked,
        });
        (api.g_signal_connect_data)(
            add_btn,
            sig_clicked.as_ptr(),
            on_simple_void_clicked as *const c_void,
            Box::into_raw(add_ctx) as *mut c_void,
            drop_hover_callback_ctx as *const c_void,
            0,
        );
        box_pack_start(handles.sidebar_ws_bar, add_btn, 0, 0, 0);
        (api.gtk_widget_show_all)(handles.sidebar_ws_bar);
    }
}

extern "C" fn on_simple_void_clicked(_btn: *mut c_void, user_data: *mut c_void) {
    if !user_data.is_null() {
        let ctx = unsafe { &*(user_data as *const HoverCallbackCtx) };
        (ctx.callback)();
    }
}

extern "C" fn drop_hover_callback_ctx(user_data: *mut c_void) {
    if !user_data.is_null() {
        unsafe {
            let _ = Box::from_raw(user_data as *mut HoverCallbackCtx);
        }
    }
}

/// Renders the responsive icon-only Pinned Websites ("Essentials") grid right above `TABS`.
pub fn sync_sidebar_essentials(
    api: &WebKitApi,
    handles: &ChromeHandles,
    items: &[SidebarEssentialRenderItem],
    tabs_ui: &ChromeTabsConfig,
    theme: &BrowserThemeColors,
    icon_pack_id: &str,
    callbacks: SidebarEssentialCallbacks,
) {
    if handles.sidebar_essentials_box.is_null() {
        return;
    }
    let (Some(box_new), Some(box_pack_start), Some(btn_new)) = (
        api.gtk_box_new,
        api.gtk_box_pack_start,
        api.gtk_button_new_with_label,
    ) else {
        return;
    };
    clear_container_children(api, handles.sidebar_essentials_box);
    if items.is_empty() {
        if let Some(hide_fn) = api.gtk_widget_hide {
            unsafe { hide_fn(handles.sidebar_essentials_box) };
        }
        return;
    }

    let cols: usize = match tabs_ui.pinned_columns {
        3 | 4 | 5 => tabs_ui.pinned_columns as usize,
        _ => items.len().clamp(1, 4),
    };
    let sig_clicked = WebKitApi::cstring("clicked");
    let sig_btn_press = WebKitApi::cstring("button-press-event");
    let multi_row = items.len() > cols;

    unsafe {
        for chunk in items.chunks(cols) {
            let row = box_new(GTK_ORIENTATION_HORIZONTAL, 5);
            set_widget_name(api, row, "zenko-essentials-row");
            for item in chunk {
                let use_icon_widget = !item.favicon_surface.is_null()
                    || item.url.trim().starts_with("zenko://")
                    || item.url.trim().is_empty()
                    || item.url.trim() == "about:blank";
                let monogram = if use_icon_widget {
                    String::new()
                } else {
                    let host_src = item
                        .url
                        .trim()
                        .strip_prefix("https://")
                        .or_else(|| item.url.trim().strip_prefix("http://"))
                        .unwrap_or(item.url.trim());
                    let host_clean = host_src
                        .strip_prefix("www.")
                        .unwrap_or(host_src)
                        .split(['/', '?', '#'])
                        .next()
                        .unwrap_or("");
                    let seed = match host_clean.is_empty() {
                        true => item.title.trim(),
                        false => host_clean,
                    };
                    seed.chars()
                        .find(|c| c.is_ascii_alphanumeric())
                        .map(|c| c.to_ascii_uppercase().to_string())
                        .unwrap_or_else(|| "•".to_string())
                };
                let lbl_c = WebKitApi::cstring(&monogram);
                let btn = btn_new(lbl_c.as_ptr());
                set_widget_name(
                    api,
                    btn,
                    match item.is_active {
                        true => "zenko-essential-tile-active",
                        false => "zenko-essential-tile",
                    },
                );
                if use_icon_widget {
                    let fav_img = build_favicon_image_widget(
                        api,
                        item.favicon_surface,
                        &item.url,
                        theme,
                        icon_pack_id,
                    );
                    if !fav_img.is_null() {
                        if let (Some(get_child), Some(rem_child)) =
                            (api.gtk_bin_get_child, api.gtk_container_remove)
                        {
                            let old = get_child(btn);
                            if !old.is_null() {
                                rem_child(btn, old);
                            }
                        }
                        (api.gtk_container_add)(btn, fav_img);
                    }
                }
                let clean_t = make_clean_tab_title(&item.title, &item.url);
                set_tooltip(
                    api,
                    btn,
                    &format!("{clean_t}\n{}\nRight-click for pinned site actions", item.url),
                );
                let act_ctx = Box::new(SidebarValueCtx {
                    value: item.url.clone(),
                    callback: callbacks.on_activate,
                });
                (api.g_signal_connect_data)(
                    btn,
                    sig_clicked.as_ptr(),
                    on_sidebar_value_clicked as *const c_void,
                    Box::into_raw(act_ctx) as *mut c_void,
                    drop_sidebar_value_ctx as *const c_void,
                    0,
                );
                let rctx = Box::new(SimpleContextMenuCtx {
                    api: *api,
                    value: item.url.clone(),
                    items: vec![
                        ("Open / Focus Pinned Site", "ess_open"),
                        ("Preview in Glance", "ess_glance"),
                        ("Reload Pinned Site", "ess_reload"),
                        ("Copy Clean Link", "ess_copy"),
                        ("Unpin Website", "ess_unpin"),
                    ],
                    callback: callbacks.on_action,
                });
                (api.g_signal_connect_data)(
                    btn,
                    sig_btn_press.as_ptr(),
                    on_simple_context_menu_press as *const c_void,
                    Box::into_raw(rctx) as *mut c_void,
                    drop_simple_context_menu_ctx as *const c_void,
                    0,
                );
                box_pack_start(row, btn, 1, 1, 0);
            }
            // Keep grid columns evenly aligned when the final row is partially filled
            if multi_row && chunk.len() < cols {
                for _ in chunk.len()..cols {
                    let spacer = box_new(GTK_ORIENTATION_HORIZONTAL, 0);
                    box_pack_start(row, spacer, 1, 1, 0);
                }
            }
            box_pack_start(handles.sidebar_essentials_box, row, 0, 0, 0);
            // `sidebar_essentials_box` has `no_show_all = true`, so show each child row explicitly.
            (api.gtk_widget_show_all)(row);
        }
        (api.gtk_widget_show)(handles.sidebar_essentials_box);
    }
}

/// Applies Zen-style Compact Mode by collapsing the left sidebar while preserving the minimal frameless top drag strip.
pub fn set_compact_mode_chrome(api: &WebKitApi, handles: &ChromeHandles, compact: bool) {
    set_sidebar_visible(api, handles, !compact);
}

#[derive(Clone, Copy)]
pub struct SidebarBookmarksCallbacks {
    pub on_toggle_folder: fn(&str),
    pub on_add_to_folder: fn(&str),
    pub on_rename_folder: fn(&str),
    pub on_delete_folder: fn(&str),
    pub on_open_url: fn(&str),
    pub on_cycle_category: fn(&str),
    pub on_delete_bookmark: fn(&str),
    pub on_toggle_pin: fn(&str),
    pub on_toggle_hidden: fn(&str),
    pub on_move_up: fn(&str),
    pub on_move_down: fn(&str),
}

fn build_sidebar_svg_image(
    api: &WebKitApi,
    icon_pack_id: &str,
    icon: ChromeIcon,
    color: &str,
    bg: &str,
    size_px: u32,
) -> *mut c_void {
    let cairo_img = crate::cairo_icons::build_cairo_icon_image(
        api,
        icon_pack_id,
        icon,
        color,
        bg,
        size_px,
    );
    if !cairo_img.is_null() {
        return cairo_img;
    }
    let Some(img_new) = api.gtk_image_new_from_pixbuf else {
        return ptr::null_mut();
    };
    let svg = render_gtk_icon_svg(icon_pack_id, icon, color, bg, size_px);
    let pb = decode_bytes_pixbuf(api, svg.as_bytes());
    if pb.is_null() {
        return ptr::null_mut();
    }
    unsafe {
        let img = img_new(pb);
        (api.g_object_unref)(pb);
        img
    }
}

#[allow(clippy::too_many_arguments)]
fn append_sidebar_bm_row(
    api: &WebKitApi,
    box_new: unsafe extern "C" fn(c_int, c_int) -> *mut c_void,
    box_pack_start: unsafe extern "C" fn(*mut c_void, *mut c_void, c_int, c_int, libc::c_uint),
    btn_new: unsafe extern "C" fn(*const libc::c_char) -> *mut c_void,
    sig_clicked: &std::ffi::CString,
    parent: *mut c_void,
    bm: &BrowserBookmark,
    has_categories: bool,
    is_manual_sort: bool,
    theme: &BrowserThemeColors,
    icon_pack_id: &str,
    callbacks: SidebarBookmarksCallbacks,
) {
    let bg = sanitize_css_color(&theme.bg, "#0a0a0b");
    let muted = sanitize_css_color(&theme.muted, "#a1a1aa");
    let accent = sanitize_css_color(&theme.accent, "#ea5829");
    unsafe {
        if bm.is_separator() {
            let sep_row = box_new(GTK_ORIENTATION_HORIZONTAL, 2);
            set_widget_name(api, sep_row, "zenko-bm-sep");
            let line = box_new(GTK_ORIENTATION_HORIZONTAL, 0);
            set_widget_name(api, line, "zenko-bm-sep-line");
            box_pack_start(sep_row, line, 1, 1, 0);

            let del_c = WebKitApi::cstring("×");
            let del_btn = btn_new(del_c.as_ptr());
            set_widget_name(api, del_btn, "zenko-bm-mini-del");
            set_tooltip(api, del_btn, "Remove separator");
            let del_ctx = Box::new(SidebarValueCtx {
                value: bm.id.clone(),
                callback: callbacks.on_delete_bookmark,
            });
            (api.g_signal_connect_data)(
                del_btn,
                sig_clicked.as_ptr(),
                on_sidebar_value_clicked as *const c_void,
                Box::into_raw(del_ctx) as *mut c_void,
                drop_sidebar_value_ctx as *const c_void,
                0,
            );
            box_pack_start(sep_row, del_btn, 0, 0, 0);
            box_pack_start(parent, sep_row, 0, 0, 0);
            return;
        }

        let row = box_new(GTK_ORIENTATION_HORIZONTAL, 2);
        set_widget_name(
            api,
            row,
            match bm.hidden {
                true => "zenko-bm-item-hidden",
                false => "zenko-bm-item",
            },
        );

        let clean = make_clean_tab_title(&bm.title, &bm.url);
        let empty_c = WebKitApi::cstring("");
        let open_btn = btn_new(empty_c.as_ptr());
        set_widget_name(api, open_btn, "zenko-bm-item-btn");

        // Tab-identical horizontal icon + ellipsized title layout
        let inner = box_new(GTK_ORIENTATION_HORIZONTAL, 7);
        let ico_img = build_favicon_image_widget(api, ptr::null_mut(), &bm.url, theme, icon_pack_id);
        if !ico_img.is_null() {
            box_pack_start(inner, ico_img, 0, 0, 0);
        }
        let lbl_c = WebKitApi::cstring(&clean);
        let tlbl = (api.gtk_label_new)(lbl_c.as_ptr());
        if let Some(ell) = api.gtk_label_set_ellipsize {
            ell(tlbl, PANGO_ELLIPSIZE_END);
        }
        if let Some(xalign) = api.gtk_label_set_xalign {
            xalign(tlbl, 0.0);
        }
        box_pack_start(inner, tlbl, 1, 1, 0);

        if bm.health_status == "broken" || bm.health_status == "redirect" {
            let badge_txt = match bm.health_status.as_str() {
                "broken" => "!",
                _ => "→",
            };
            let bc = WebKitApi::cstring(badge_txt);
            let blbl = (api.gtk_label_new)(bc.as_ptr());
            set_widget_name(api, blbl, "zenko-bm-badge");
            box_pack_start(inner, blbl, 0, 0, 0);
        }

        if let (Some(get_child), Some(rem_child)) = (api.gtk_bin_get_child, api.gtk_container_remove)
        {
            let old = get_child(open_btn);
            if !old.is_null() {
                rem_child(open_btn, old);
            }
        }
        (api.gtk_container_add)(open_btn, inner);

        let mut tip = match bm.title.trim().is_empty() {
            true => bm.url.clone(),
            false => format!("{}\n{}", bm.title.trim(), bm.url),
        };
        if !bm.health_detail.trim().is_empty() {
            tip.push_str(&format!("\nStatus: {}", bm.health_detail.trim()));
        }
        if bm.visit_count > 0 {
            tip.push_str(&format!("\nVisits: {}", bm.visit_count));
        }
        set_tooltip(api, open_btn, &tip);
        let open_ctx = Box::new(SidebarValueCtx {
            value: bm.url.clone(),
            callback: callbacks.on_open_url,
        });
        (api.g_signal_connect_data)(
            open_btn,
            sig_clicked.as_ptr(),
            on_sidebar_value_clicked as *const c_void,
            Box::into_raw(open_ctx) as *mut c_void,
            drop_sidebar_value_ctx as *const c_void,
            0,
        );
        box_pack_start(row, open_btn, 1, 1, 0);

        // Pin / Unpin favorite button
        let pin_c = WebKitApi::cstring("★");
        let pin_btn = btn_new(pin_c.as_ptr());
        set_widget_name(api, pin_btn, "zenko-bm-mini-btn");
        set_button_svg_icon(
            api,
            pin_btn,
            icon_pack_id,
            match bm.pinned {
                true => ChromeIcon::BookmarkFilled,
                false => ChromeIcon::Bookmark,
            },
            match bm.pinned {
                true => &accent,
                false => &muted,
            },
            &bg,
            11,
            "★",
            None,
        );
        set_tooltip(
            api,
            pin_btn,
            match bm.pinned {
                true => "Unpin favorite",
                false => "Pin to top favorites",
            },
        );
        let pin_ctx = Box::new(SidebarValueCtx {
            value: bm.id.clone(),
            callback: callbacks.on_toggle_pin,
        });
        (api.g_signal_connect_data)(
            pin_btn,
            sig_clicked.as_ptr(),
            on_sidebar_value_clicked as *const c_void,
            Box::into_raw(pin_ctx) as *mut c_void,
            drop_sidebar_value_ctx as *const c_void,
            0,
        );
        box_pack_start(row, pin_btn, 0, 0, 0);

        // Manual reorder up/down controls
        if is_manual_sort {
            for (glyph, tip_s, cb) in [
                ("↑", "Move bookmark up", callbacks.on_move_up),
                ("↓", "Move bookmark down", callbacks.on_move_down),
            ] {
                let gc = WebKitApi::cstring(glyph);
                let mb = btn_new(gc.as_ptr());
                set_widget_name(api, mb, "zenko-bm-mini-btn");
                set_tooltip(api, mb, tip_s);
                let mctx = Box::new(SidebarValueCtx {
                    value: bm.id.clone(),
                    callback: cb,
                });
                (api.g_signal_connect_data)(
                    mb,
                    sig_clicked.as_ptr(),
                    on_sidebar_value_clicked as *const c_void,
                    Box::into_raw(mctx) as *mut c_void,
                    drop_sidebar_value_ctx as *const c_void,
                    0,
                );
                box_pack_start(row, mb, 0, 0, 0);
            }
        }

        if has_categories {
            let move_c = WebKitApi::cstring("⇄");
            let move_btn = btn_new(move_c.as_ptr());
            set_widget_name(api, move_btn, "zenko-bm-mini-btn");
            set_button_svg_icon(
                api,
                move_btn,
                icon_pack_id,
                ChromeIcon::MoveFolder,
                &muted,
                &bg,
                12,
                "⇄",
                None,
            );
            let cur_cat = match bm.folder.trim() {
                "" => "Other Bookmarks",
                other => other,
            };
            set_tooltip(api, move_btn, &format!("Move to next folder (current: {cur_cat})"));
            let move_ctx = Box::new(SidebarValueCtx {
                value: bm.id.clone(),
                callback: callbacks.on_cycle_category,
            });
            (api.g_signal_connect_data)(
                move_btn,
                sig_clicked.as_ptr(),
                on_sidebar_value_clicked as *const c_void,
                Box::into_raw(move_ctx) as *mut c_void,
                drop_sidebar_value_ctx as *const c_void,
                0,
            );
            box_pack_start(row, move_btn, 0, 0, 0);
        }

        // Hide / Unhide archive button
        let hide_c = WebKitApi::cstring(match bm.hidden {
            true => "◉",
            false => "◌",
        });
        let hide_btn = btn_new(hide_c.as_ptr());
        set_widget_name(api, hide_btn, "zenko-bm-mini-btn");
        set_tooltip(
            api,
            hide_btn,
            match bm.hidden {
                true => "Unhide bookmark",
                false => "Hide bookmark",
            },
        );
        let hide_ctx = Box::new(SidebarValueCtx {
            value: bm.id.clone(),
            callback: callbacks.on_toggle_hidden,
        });
        (api.g_signal_connect_data)(
            hide_btn,
            sig_clicked.as_ptr(),
            on_sidebar_value_clicked as *const c_void,
            Box::into_raw(hide_ctx) as *mut c_void,
            drop_sidebar_value_ctx as *const c_void,
            0,
        );
        box_pack_start(row, hide_btn, 0, 0, 0);

        let del_c = WebKitApi::cstring("×");
        let del_btn = btn_new(del_c.as_ptr());
        set_widget_name(api, del_btn, "zenko-bm-mini-del");
        set_button_svg_icon(
            api,
            del_btn,
            icon_pack_id,
            ChromeIcon::WinClose,
            &muted,
            &bg,
            11,
            "×",
            None,
        );
        set_tooltip(api, del_btn, "Remove bookmark");
        let del_ctx = Box::new(SidebarValueCtx {
            value: bm.id.clone(),
            callback: callbacks.on_delete_bookmark,
        });
        (api.g_signal_connect_data)(
            del_btn,
            sig_clicked.as_ptr(),
            on_sidebar_value_clicked as *const c_void,
            Box::into_raw(del_ctx) as *mut c_void,
            drop_sidebar_value_ctx as *const c_void,
            0,
        );
        box_pack_start(row, del_btn, 0, 0, 0);

        box_pack_start(parent, row, 0, 0, 0);
    }
}

/// Rebuilds the minimal, icon-driven, tab-consistent Bookmarks & Folders tree inside the left sidebar.
#[allow(clippy::too_many_arguments)]
pub fn sync_sidebar_bookmarks_tree(
    api: &WebKitApi,
    handles: &ChromeHandles,
    categories: &[String],
    bookmarks: &[BrowserBookmark],
    expanded: &HashSet<String>,
    query: &str,
    sort_mode: BookmarkSortMode,
    show_hidden: bool,
    theme: &BrowserThemeColors,
    icon_pack_id: &str,
    callbacks: SidebarBookmarksCallbacks,
) {
    if handles.sidebar_bm_tree_box.is_null() {
        return;
    }
    let (Some(box_new), Some(box_pack_start), Some(btn_new)) = (
        api.gtk_box_new,
        api.gtk_box_pack_start,
        api.gtk_button_new_with_label,
    ) else {
        return;
    };

    clear_container_children(api, handles.sidebar_bm_tree_box);
    let sig_clicked = WebKitApi::cstring("clicked");
    let q = query.trim().to_ascii_lowercase();
    let has_categories = !categories.is_empty();
    let is_manual_sort = sort_mode == BookmarkSortMode::Manual;
    let bg = sanitize_css_color(&theme.bg, "#0a0a0b");
    let muted = sanitize_css_color(&theme.muted, "#a1a1aa");
    let accent = sanitize_css_color(&theme.accent, "#ea5829");

    let mut ordered = bookmarks.to_vec();
    sort_bookmarks(&mut ordered, sort_mode);

    let matches_bm = |bm: &BrowserBookmark| -> bool {
        if bm.hidden && !show_hidden && q.is_empty() {
            return false;
        }
        if bm.is_separator() {
            return q.is_empty() && is_manual_sort;
        }
        q.is_empty()
            || bm.title.to_ascii_lowercase().contains(&q)
            || bm.url.to_ascii_lowercase().contains(&q)
            || bm.folder.to_ascii_lowercase().contains(&q)
            || bm.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
    };

    let build_folder_button = |title: &str,
                               count: usize,
                               is_open: bool,
                               icon: ChromeIcon,
                               icon_color: &str,
                               folder_val: String,
                               tip: &str|
     -> *mut c_void {
        unsafe {
            let empty_c = WebKitApi::cstring("");
            let fbtn = btn_new(empty_c.as_ptr());
            set_widget_name(api, fbtn, "zenko-bm-folder-btn");

            let inner = box_new(GTK_ORIENTATION_HORIZONTAL, 6);
            let chev = build_sidebar_svg_image(
                api,
                icon_pack_id,
                match is_open {
                    true => ChromeIcon::ChevronDown,
                    false => ChromeIcon::ChevronRight,
                },
                &muted,
                &bg,
                12,
            );
            if !chev.is_null() {
                box_pack_start(inner, chev, 0, 0, 0);
            }
            let fico = build_sidebar_svg_image(api, icon_pack_id, icon, icon_color, &bg, 15);
            if !fico.is_null() {
                box_pack_start(inner, fico, 0, 0, 0);
            }
            let tc = WebKitApi::cstring(title);
            let tlbl = (api.gtk_label_new)(tc.as_ptr());
            if let Some(ell) = api.gtk_label_set_ellipsize {
                ell(tlbl, PANGO_ELLIPSIZE_END);
            }
            if let Some(xalign) = api.gtk_label_set_xalign {
                xalign(tlbl, 0.0);
            }
            box_pack_start(inner, tlbl, 1, 1, 0);

            if count > 0 {
                let cc = WebKitApi::cstring(&count.to_string());
                let clbl = (api.gtk_label_new)(cc.as_ptr());
                set_widget_name(api, clbl, "zenko-bm-count");
                box_pack_start(inner, clbl, 0, 0, 0);
            }

            if let (Some(get_child), Some(rem_child)) =
                (api.gtk_bin_get_child, api.gtk_container_remove)
            {
                let old = get_child(fbtn);
                if !old.is_null() {
                    rem_child(fbtn, old);
                }
            }
            (api.gtk_container_add)(fbtn, inner);
            set_tooltip(api, fbtn, tip);

            let tog_ctx = Box::new(SidebarValueCtx {
                value: folder_val,
                callback: callbacks.on_toggle_folder,
            });
            (api.g_signal_connect_data)(
                fbtn,
                sig_clicked.as_ptr(),
                on_sidebar_value_clicked as *const c_void,
                Box::into_raw(tog_ctx) as *mut c_void,
                drop_sidebar_value_ctx as *const c_void,
                0,
            );
            fbtn
        }
    };

    let mut rendered_folders = 0usize;

    unsafe {
        // Sticky Pinned Favorites section at the top of the Bookmark Sidebar
        let pinned_items: Vec<&BrowserBookmark> = ordered
            .iter()
            .filter(|b| b.pinned && !b.is_separator() && matches_bm(b))
            .collect();
        if !pinned_items.is_empty() {
            rendered_folders += 1;
            let p_open = !q.is_empty() || expanded.contains("__pinned__");
            let prow = box_new(GTK_ORIENTATION_HORIZONTAL, 1);
            set_widget_name(api, prow, "zenko-bm-folder-row");
            let pbtn = build_folder_button(
                "Pinned",
                pinned_items.len(),
                p_open,
                ChromeIcon::BookmarkFilled,
                &accent,
                "__pinned__".to_string(),
                "Pinned favorite bookmarks",
            );
            box_pack_start(prow, pbtn, 1, 1, 0);
            box_pack_start(handles.sidebar_bm_tree_box, prow, 0, 0, 0);
            (api.gtk_widget_show_all)(prow);
            if p_open {
                let pchild = box_new(GTK_ORIENTATION_VERTICAL, 1);
                set_widget_name(api, pchild, "zenko-bm-children");
                for bm in pinned_items {
                    append_sidebar_bm_row(
                        api,
                        box_new,
                        box_pack_start,
                        btn_new,
                        &sig_clicked,
                        pchild,
                        bm,
                        has_categories,
                        false,
                        theme,
                        icon_pack_id,
                        callbacks,
                    );
                }
                box_pack_start(handles.sidebar_bm_tree_box, pchild, 0, 0, 0);
                (api.gtk_widget_show_all)(pchild);
            }
        }

        for cat in categories {
            let items: Vec<&BrowserBookmark> = ordered
                .iter()
                .filter(|b| b.folder.trim().eq_ignore_ascii_case(cat) && matches_bm(b))
                .collect();
            if !q.is_empty() && items.is_empty() && !cat.to_ascii_lowercase().contains(&q) {
                continue;
            }
            rendered_folders += 1;
            let is_open = !q.is_empty() || expanded.contains(cat);

            let frow = box_new(GTK_ORIENTATION_HORIZONTAL, 1);
            set_widget_name(api, frow, "zenko-bm-folder-row");

            let fbtn = build_folder_button(
                cat,
                items.len(),
                is_open,
                match is_open {
                    true => ChromeIcon::FolderOpen,
                    false => ChromeIcon::Folder,
                },
                match is_open {
                    true => &accent,
                    false => &muted,
                },
                cat.clone(),
                &format!("{cat} — {} bookmark(s)", items.len()),
            );
            box_pack_start(frow, fbtn, 1, 1, 0);

            for (ico, fallback, sz, wname, tip, cb) in [
                (
                    ChromeIcon::Plus,
                    "+",
                    12u32,
                    "zenko-bm-mini-btn",
                    format!("Save current page into \"{cat}\""),
                    callbacks.on_add_to_folder,
                ),
                (
                    ChromeIcon::Edit,
                    "✎",
                    12u32,
                    "zenko-bm-mini-btn",
                    format!("Rename folder \"{cat}\""),
                    callbacks.on_rename_folder,
                ),
                (
                    ChromeIcon::WinClose,
                    "×",
                    11u32,
                    "zenko-bm-mini-del",
                    format!("Delete folder \"{cat}\" (keeps bookmarks)"),
                    callbacks.on_delete_folder,
                ),
            ] {
                let g_c = WebKitApi::cstring(fallback);
                let b = btn_new(g_c.as_ptr());
                set_widget_name(api, b, wname);
                set_button_svg_icon(api, b, icon_pack_id, ico, &muted, &bg, sz, fallback, None);
                set_tooltip(api, b, &tip);
                let ctx = Box::new(SidebarValueCtx {
                    value: cat.clone(),
                    callback: cb,
                });
                (api.g_signal_connect_data)(
                    b,
                    sig_clicked.as_ptr(),
                    on_sidebar_value_clicked as *const c_void,
                    Box::into_raw(ctx) as *mut c_void,
                    drop_sidebar_value_ctx as *const c_void,
                    0,
                );
                box_pack_start(frow, b, 0, 0, 0);
            }

            box_pack_start(handles.sidebar_bm_tree_box, frow, 0, 0, 0);
            (api.gtk_widget_show_all)(frow);

            if is_open {
                let child_box = box_new(GTK_ORIENTATION_VERTICAL, 1);
                set_widget_name(api, child_box, "zenko-bm-children");
                if items.is_empty() {
                    let e_c = WebKitApi::cstring("Empty folder");
                    let elbl = (api.gtk_label_new)(e_c.as_ptr());
                    set_widget_name(api, elbl, "zenko-bm-empty");
                    if let Some(set_halign) = api.gtk_widget_set_halign {
                        set_halign(elbl, GTK_ALIGN_START);
                    }
                    box_pack_start(child_box, elbl, 0, 0, 0);
                } else {
                    for bm in items {
                        append_sidebar_bm_row(
                            api,
                            box_new,
                            box_pack_start,
                            btn_new,
                            &sig_clicked,
                            child_box,
                            bm,
                            has_categories,
                            is_manual_sort,
                            theme,
                            icon_pack_id,
                            callbacks,
                        );
                    }
                }
                box_pack_start(handles.sidebar_bm_tree_box, child_box, 0, 0, 0);
                (api.gtk_widget_show_all)(child_box);
            }
        }

        let other_items: Vec<&BrowserBookmark> = ordered
            .iter()
            .filter(|b| {
                let f = b.folder.trim();
                let is_uncat = f.is_empty()
                    || !categories.iter().any(|c| c.eq_ignore_ascii_case(f));
                is_uncat && matches_bm(b)
            })
            .collect();

        if q.is_empty() || !other_items.is_empty() {
            rendered_folders += 1;
            let is_open = !q.is_empty() || expanded.contains("");

            let frow = box_new(GTK_ORIENTATION_HORIZONTAL, 1);
            set_widget_name(api, frow, "zenko-bm-folder-row");
            let fbtn = build_folder_button(
                "Other Bookmarks",
                other_items.len(),
                is_open,
                ChromeIcon::Bookmarks,
                match is_open {
                    true => &accent,
                    false => &muted,
                },
                String::new(),
                "Uncategorized bookmarks",
            );
            box_pack_start(frow, fbtn, 1, 1, 0);

            let add_c = WebKitApi::cstring("+");
            let add_btn = btn_new(add_c.as_ptr());
            set_widget_name(api, add_btn, "zenko-bm-mini-btn");
            set_button_svg_icon(
                api,
                add_btn,
                icon_pack_id,
                ChromeIcon::Plus,
                &muted,
                &bg,
                12,
                "+",
                None,
            );
            set_tooltip(api, add_btn, "Save current page here");
            let add_ctx = Box::new(SidebarValueCtx {
                value: String::new(),
                callback: callbacks.on_add_to_folder,
            });
            (api.g_signal_connect_data)(
                add_btn,
                sig_clicked.as_ptr(),
                on_sidebar_value_clicked as *const c_void,
                Box::into_raw(add_ctx) as *mut c_void,
                drop_sidebar_value_ctx as *const c_void,
                0,
            );
            box_pack_start(frow, add_btn, 0, 0, 0);

            box_pack_start(handles.sidebar_bm_tree_box, frow, 0, 0, 0);
            (api.gtk_widget_show_all)(frow);

            if is_open {
                let child_box = box_new(GTK_ORIENTATION_VERTICAL, 1);
                set_widget_name(api, child_box, "zenko-bm-children");
                if other_items.is_empty() {
                    let msg = match bookmarks.is_empty() {
                        true => "No bookmarks yet",
                        false => "No uncategorized bookmarks",
                    };
                    let e_c = WebKitApi::cstring(msg);
                    let elbl = (api.gtk_label_new)(e_c.as_ptr());
                    set_widget_name(api, elbl, "zenko-bm-empty");
                    if let Some(set_halign) = api.gtk_widget_set_halign {
                        set_halign(elbl, GTK_ALIGN_START);
                    }
                    box_pack_start(child_box, elbl, 0, 0, 0);
                } else {
                    for bm in other_items {
                        append_sidebar_bm_row(
                            api,
                            box_new,
                            box_pack_start,
                            btn_new,
                            &sig_clicked,
                            child_box,
                            bm,
                            has_categories,
                            is_manual_sort,
                            theme,
                            icon_pack_id,
                            callbacks,
                        );
                    }
                }
                box_pack_start(handles.sidebar_bm_tree_box, child_box, 0, 0, 0);
                (api.gtk_widget_show_all)(child_box);
            }
        }

        if rendered_folders == 0 && !q.is_empty() {
            let e_c = WebKitApi::cstring("No matching bookmarks");
            let elbl = (api.gtk_label_new)(e_c.as_ptr());
            set_widget_name(api, elbl, "zenko-bm-empty");
            if let Some(set_halign) = api.gtk_widget_set_halign {
                set_halign(elbl, GTK_ALIGN_START);
            }
            box_pack_start(handles.sidebar_bm_tree_box, elbl, 0, 0, 0);
            (api.gtk_widget_show_all)(elbl);
        }
    }
}

pub fn refresh_url_autocomplete(api: &WebKitApi, handles: &ChromeHandles, items: &[String]) {
    if handles.url_completion_store.is_null() {
        return;
    }
    let (Some(clear_fn), Some(append_fn), Some(set_fn)) = (
        api.gtk_list_store_clear,
        api.gtk_list_store_append,
        api.gtk_list_store_set,
    ) else {
        return;
    };
    unsafe {
        clear_fn(handles.url_completion_store);
        for item in items {
            let mut iter = GtkTreeIter::default();
            append_fn(handles.url_completion_store, &mut iter);
            let c = WebKitApi::cstring(item);
            set_fn(
                handles.url_completion_store,
                &mut iter,
                0 as c_int,
                c.as_ptr(),
                -1 as c_int,
            );
        }
    }
}

pub fn is_find_bar_visible(api: &WebKitApi, handles: &ChromeHandles) -> bool {
    if handles.find_bar.is_null() {
        return false;
    }
    api.gtk_widget_get_visible
        .map(|f| unsafe { f(handles.find_bar) != 0 })
        .unwrap_or(false)
}

pub fn show_find_bar(api: &WebKitApi, handles: &ChromeHandles) {
    if handles.find_bar.is_null() {
        return;
    }
    unsafe { (api.gtk_widget_show)(handles.find_bar) };
    if !handles.find_entry.is_null() {
        if let Some(grab) = api.gtk_widget_grab_focus {
            unsafe { grab(handles.find_entry) };
        }
        if let Some(sel) = api.gtk_editable_select_region {
            unsafe { sel(handles.find_entry, 0, -1) };
        }
    }
}

pub fn hide_find_bar(api: &WebKitApi, handles: &ChromeHandles) {
    if handles.find_bar.is_null() {
        return;
    }
    if let Some(hide_fn) = api.gtk_widget_hide {
        unsafe { hide_fn(handles.find_bar) };
    }
}

pub fn update_download_pill(api: &WebKitApi, handles: &ChromeHandles, label: Option<&str>) {
    if handles.download_pill.is_null() {
        return;
    }
    match label {
        Some(text) if !text.trim().is_empty() => {
            if let Some(set_lbl) = api.gtk_button_set_label {
                let c = WebKitApi::cstring(text);
                unsafe { set_lbl(handles.download_pill, c.as_ptr()) };
            }
            style_left_ellipsized_button(api, handles.download_pill);
            unsafe { (api.gtk_widget_show)(handles.download_pill) };
        }
        _ => {
            if let Some(hide_fn) = api.gtk_widget_hide {
                unsafe { hide_fn(handles.download_pill) };
            }
        }
    }
    sync_sidebar_status_pills(api, handles);
}

pub fn is_vault_bar_visible(api: &WebKitApi, handles: &ChromeHandles) -> bool {
    if handles.vault_bar.is_null() {
        return false;
    }
    api.gtk_widget_get_visible
        .map(|f| unsafe { f(handles.vault_bar) != 0 })
        .unwrap_or(false)
}

pub fn format_vault_prompt_message(domain: &str, username: &str) -> String {
    format!("Save login for {domain} ({username}) in Zenko ChaCha20-Poly1305 Vault?")
}

pub fn show_vault_prompt(api: &WebKitApi, handles: &ChromeHandles, domain: &str, username: &str) {
    if handles.vault_bar.is_null() {
        return;
    }
    if !handles.vault_label.is_null()
        && let Some(set_txt) = api.gtk_label_set_text
    {
        let msg = format_vault_prompt_message(domain, username);
        let c = WebKitApi::cstring(&msg);
        unsafe { set_txt(handles.vault_label, c.as_ptr()) };
    }
    unsafe { (api.gtk_widget_show)(handles.vault_bar) };
}

pub fn hide_vault_prompt(api: &WebKitApi, handles: &ChromeHandles) {
    if handles.vault_bar.is_null() {
        return;
    }
    if let Some(hide_fn) = api.gtk_widget_hide {
        unsafe { hide_fn(handles.vault_bar) };
    }
}

pub struct FindQueryCtx {
    pub api: WebKitApi,
    pub on_query: fn(&str),
}

extern "C" fn on_find_entry_changed(entry: *mut c_void, user_data: *mut c_void) {
    if entry.is_null() || user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const FindQueryCtx) };
    let Some(get_txt) = ctx.api.gtk_entry_get_text else {
        return;
    };
    let ptr = unsafe { get_txt(entry) };
    let raw = match ptr.is_null() {
        true => String::new(),
        false => unsafe { std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned() },
    };
    (ctx.on_query)(&raw);
}

pub struct WindowActionCtx {
    pub api: WebKitApi,
    pub window: *mut c_void,
}

pub struct TakeoverCtx {
    pub api: WebKitApi,
    pub status_label: *mut c_void,
    pub emit_event: fn(serde_json::Value),
    pub on_after_toggle: fn(&'static str),
}

pub struct NavActionCtx {
    pub on_action: fn(&'static str),
    pub action: &'static str,
}

pub struct UrlSubmitCtx {
    pub api: WebKitApi,
    pub on_url: fn(&str),
}

pub struct EntrySubmitCtx {
    pub api: WebKitApi,
    pub entry: *mut c_void,
    pub on_submit: fn(&str),
}

extern "C" fn on_entry_submit_signal(_widget: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const EntrySubmitCtx) };
    if ctx.entry.is_null() {
        return;
    }
    let Some(get_txt) = ctx.api.gtk_entry_get_text else {
        return;
    };
    let raw = unsafe { WebKitApi::cstr_to_string(get_txt(ctx.entry)) };
    (ctx.on_submit)(&raw);
}

extern "C" fn on_url_entry_activate(entry: *mut c_void, user_data: *mut c_void) {
    if entry.is_null() || user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const UrlSubmitCtx) };
    let Some(get_txt) = ctx.api.gtk_entry_get_text else {
        return;
    };
    let raw = unsafe { WebKitApi::cstr_to_string(get_txt(entry)) };
    (ctx.on_url)(&raw);
}

extern "C" fn on_minimize_clicked(_btn: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const WindowActionCtx) };
    if let Some(f) = ctx.api.gtk_window_iconify {
        unsafe { f(ctx.window) };
    }
}

extern "C" fn on_maximize_clicked(btn: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const WindowActionCtx) };
    let is_max = ctx
        .api
        .gtk_window_is_maximized
        .map(|f| unsafe { f(ctx.window) != 0 })
        .unwrap_or(false);
    if is_max {
        if let Some(f) = ctx.api.gtk_window_unmaximize {
            unsafe { f(ctx.window) };
        }
        set_tooltip(&ctx.api, btn, "Maximize");
    } else {
        if let Some(f) = ctx.api.gtk_window_maximize {
            unsafe { f(ctx.window) };
        }
        set_tooltip(&ctx.api, btn, "Restore");
    }
}

extern "C" fn on_close_clicked(_btn: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const WindowActionCtx) };
    if let Some(f) = ctx.api.gtk_window_close {
        unsafe { f(ctx.window) };
    }
}

extern "C" fn on_takeover_toggled(button: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const TakeoverCtx) };
    let active = ctx
        .api
        .gtk_toggle_button_get_active
        .map(|f| unsafe { f(button) != 0 })
        .unwrap_or(false);
    let (tip_txt, status_tip) = match active {
        true => (
            "Resume Agent — Return control to Zenko",
            "Human Control Active",
        ),
        false => (
            "Take Over — Pause agent for human control",
            "Zenko Active",
        ),
    };
    set_tooltip(&ctx.api, button, tip_txt);
    if !ctx.status_label.is_null() {
        set_tooltip(&ctx.api, ctx.status_label, status_tip);
    }
    (ctx.on_after_toggle)("takeover_sync");
    (ctx.emit_event)(json!({
        "event": "human_takeover_toggled",
        "human_control": active,
    }));
}

extern "C" fn on_nav_clicked(_btn: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const NavActionCtx) };
    (ctx.on_action)(ctx.action);
}

struct HoverCallbackCtx {
    callback: fn(),
}

extern "C" fn on_sidebar_enter_notify(
    _widget: *mut c_void,
    _event: *mut c_void,
    user_data: *mut c_void,
) -> libc::c_int {
    if !user_data.is_null() {
        let ctx = unsafe { &*(user_data as *const HoverCallbackCtx) };
        (ctx.callback)();
    }
    0
}

extern "C" fn on_sidebar_leave_notify(
    _widget: *mut c_void,
    event_ptr: *mut c_void,
    user_data: *mut c_void,
) -> libc::c_int {
    if !event_ptr.is_null() {
        let ev = unsafe { &*(event_ptr as *const GdkEventCrossing) };
        if ev.mode != GDK_CROSSING_NORMAL || ev.detail == GDK_NOTIFY_INFERIOR {
            return 0;
        }
    }
    if !user_data.is_null() {
        let ctx = unsafe { &*(user_data as *const HoverCallbackCtx) };
        (ctx.callback)();
    }
    0
}

extern "C" fn on_sidebar_drag_press(
    _widget: *mut c_void,
    event_ptr: *mut c_void,
    user_data: *mut c_void,
) -> libc::c_int {
    if event_ptr.is_null() || user_data.is_null() {
        return 0;
    }
    let ev = unsafe { &*(event_ptr as *const GdkEventButton) };
    if ev.button != 1 {
        return 0;
    }
    let ctx = unsafe { &*(user_data as *const WindowActionCtx) };
    match ev.event_type {
        GDK_2BUTTON_PRESS => {
            on_maximize_clicked(ptr::null_mut(), user_data);
            1
        }
        GDK_BUTTON_PRESS => {
            if let Some(begin_drag) = ctx.api.gtk_window_begin_move_drag {
                unsafe {
                    begin_drag(
                        ctx.window,
                        ev.button as c_int,
                        ev.x_root.round() as c_int,
                        ev.y_root.round() as c_int,
                        ev.time,
                    );
                }
                return 1;
            }
            0
        }
        _ => 0,
    }
}

extern "C" fn on_glance_backdrop_press(
    _widget: *mut c_void,
    event_ptr: *mut c_void,
    user_data: *mut c_void,
) -> libc::c_int {
    if !event_ptr.is_null() {
        let ev = unsafe { &*(event_ptr as *const GdkEventButton) };
        if ev.event_type != GDK_BUTTON_PRESS || ev.button != 1 {
            return 0;
        }
    }
    if !user_data.is_null() {
        let ctx = unsafe { &*(user_data as *const NavActionCtx) };
        (ctx.on_action)(ctx.action);
    }
    1
}

extern "C" fn on_glance_card_absorb(
    _widget: *mut c_void,
    _event_ptr: *mut c_void,
    _user_data: *mut c_void,
) -> libc::c_int {
    1
}

#[derive(Clone, Copy)]
pub struct ChromeExtraCallbacks {
    pub on_sidebar_hover_enter: fn(),
    pub on_sidebar_hover_leave: fn(),
    pub on_ws_create_submit: fn(&str),
}

#[allow(clippy::too_many_arguments)]
pub fn attach_minimal_chrome(
    api: &WebKitApi,
    window: *mut c_void,
    theme: &BrowserThemeColors,
    font_preset_id: &str,
    icon_pack_id: &str,
    emit_event: fn(serde_json::Value),
    on_nav_action: fn(&'static str),
    on_url_submit: fn(&str),
    on_find_change: fn(&str),
    on_bm_search_change: fn(&str),
    on_bm_folder_submit: fn(&str),
    extra: ChromeExtraCallbacks,
) -> ChromeHandles {
    set_widget_name(api, window, "zenko-window");
    let css_provider = install_global_css_provider_with_font(api, theme, font_preset_id);

    let (
        Some(hb_new),
        Some(hb_close),
        Some(win_titlebar),
        Some(box_new),
        Some(box_pack_start),
        Some(btn_new),
        Some(toggle_new),
    ) = (
        api.gtk_header_bar_new,
        api.gtk_header_bar_set_show_close_button,
        api.gtk_window_set_titlebar,
        api.gtk_box_new,
        api.gtk_box_pack_start,
        api.gtk_button_new_with_label,
        api.gtk_toggle_button_new_with_label,
    )
    else {
        return ChromeHandles {
            css_provider,
            window,
            ..ChromeHandles::default()
        };
    };

    unsafe {
        apply_window_app_icon(api, window);
        let sig_clicked = WebKitApi::cstring("clicked");
        let sig_toggled = WebKitApi::cstring("toggled");
        let sig_btn_press = WebKitApi::cstring("button-press-event");

        // Zero-clutter Zen chromeless top frame: bare 8px CSD drag strip (window drag + double-click maximize)
        let hb = hb_new();
        set_widget_name(api, hb, "zenko-topbar");
        hb_close(hb, 0);
        let top_drag_spacer = box_new(GTK_ORIENTATION_HORIZONTAL, 0);
        set_widget_name(api, top_drag_spacer, "zenko-top-drag");
        if let Some(set_sz) = api.gtk_widget_set_size_request {
            set_sz(top_drag_spacer, -1, ZBROWSER_TOP_DRAG_STRIP_PX);
        }
        if let Some(set_custom) = api.gtk_header_bar_set_custom_title {
            set_custom(hb, top_drag_spacer);
        }
        (api.gtk_widget_show_all)(hb);
        if let Some(no_show) = api.gtk_widget_set_no_show_all {
            no_show(hb, 1);
        }
        win_titlebar(window, hb);

        // Firefox-style side-by-side responsive horizontal layout:
        // [8px Left Hot-Edge | Flush Side-by-Side Left Sidebar (1-shot atomic show/hide) | Main Viewport Frame]
        // Eliminates 12-frame `GtkRevealer` width-tween IPC storms while always pushing/resizing
        // the webpage cleanly on both hover-open and pin (`Ctrl+B`), identical to DevTools (`F12`).
        let root_box = box_new(GTK_ORIENTATION_HORIZONTAL, 0);

        let sig_enter = WebKitApi::cstring("enter-notify-event");
        let sig_leave = WebKitApi::cstring("leave-notify-event");
        let sig_motion = WebKitApi::cstring("motion-notify-event");
        let mut sidebar_hotedge = ptr::null_mut();
        if let Some(ebox_new) = api.gtk_event_box_new {
            let hotedge = ebox_new();
            set_widget_name(api, hotedge, "zenko-sidebar-hotedge");
            if let Some(set_vis) = api.gtk_event_box_set_visible_window {
                set_vis(hotedge, 1);
            }
            if let Some(set_sz) = api.gtk_widget_set_size_request {
                set_sz(hotedge, ZBROWSER_SIDEBAR_HOTEDGE_PX, -1);
            }
            if let Some(set_hexp) = api.gtk_widget_set_hexpand {
                set_hexp(hotedge, 0);
            }
            if let Some(set_vexp) = api.gtk_widget_set_vexpand {
                set_vexp(hotedge, 1);
            }
            if let Some(add_ev) = api.gtk_widget_add_events {
                add_ev(
                    hotedge,
                    GDK_ENTER_NOTIFY_MASK | GDK_LEAVE_NOTIFY_MASK | GDK_POINTER_MOTION_MASK,
                );
            }
            let enter_ctx = Box::new(HoverCallbackCtx {
                callback: extra.on_sidebar_hover_enter,
            });
            (api.g_signal_connect_data)(
                hotedge,
                sig_enter.as_ptr(),
                on_sidebar_enter_notify as *const c_void,
                Box::into_raw(enter_ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            let motion_ctx = Box::new(HoverCallbackCtx {
                callback: extra.on_sidebar_hover_enter,
            });
            (api.g_signal_connect_data)(
                hotedge,
                sig_motion.as_ptr(),
                on_sidebar_enter_notify as *const c_void,
                Box::into_raw(motion_ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            let leave_ctx = Box::new(HoverCallbackCtx {
                callback: extra.on_sidebar_hover_leave,
            });
            (api.g_signal_connect_data)(
                hotedge,
                sig_leave.as_ptr(),
                on_sidebar_leave_notify as *const c_void,
                Box::into_raw(leave_ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(root_box, hotedge, 0, 0, 0);
            sidebar_hotedge = hotedge;
        }

        // Zen-browser-style single-toolbar left sidebar:
        // [— □ × | drag | Startpage CommandPalette Reload] -> [URL/Search Pill] -> [Back + Bookmarks Forward]
        // -> [Tabs / Bookmarks] -> [Active Zoom / Downloads Pills] -> [Utility Icon Footer] -> [Settings]
        let sidebar = box_new(GTK_ORIENTATION_VERTICAL, 4);
        set_widget_name(api, sidebar, "zenko-sidebar");
        if let Some(set_sz) = api.gtk_widget_set_size_request {
            set_sz(sidebar, ZBROWSER_SIDEBAR_WIDTH_PX, -1);
        }
        if let Some(set_hexp) = api.gtk_widget_set_hexpand {
            set_hexp(sidebar, 0);
        }

        // Row 1: Window Controls (— □ ×) + draggable spacer + Startpage + Command Palette + Reload
        let sidebar_top = box_new(GTK_ORIENTATION_HORIZONTAL, 1);
        set_widget_name(api, sidebar_top, "zenko-sidebar-top");

        let min_c = WebKitApi::cstring("—");
        let min_btn = btn_new(min_c.as_ptr());
        set_widget_name(api, min_btn, "zenko-win-min");
        set_tooltip(api, min_btn, "Minimize");
        let min_ctx = Box::new(WindowActionCtx { api: *api, window });
        (api.g_signal_connect_data)(
            min_btn,
            sig_clicked.as_ptr(),
            on_minimize_clicked as *const c_void,
            Box::into_raw(min_ctx) as *mut c_void,
            ptr::null(),
            0,
        );

        let max_c = WebKitApi::cstring("□");
        let max_btn = btn_new(max_c.as_ptr());
        set_widget_name(api, max_btn, "zenko-win-max");
        set_tooltip(api, max_btn, "Maximize / Restore");
        let max_ctx = Box::new(WindowActionCtx { api: *api, window });
        (api.g_signal_connect_data)(
            max_btn,
            sig_clicked.as_ptr(),
            on_maximize_clicked as *const c_void,
            Box::into_raw(max_ctx) as *mut c_void,
            ptr::null(),
            0,
        );

        let close_c = WebKitApi::cstring("×");
        let close_btn = btn_new(close_c.as_ptr());
        set_widget_name(api, close_btn, "zenko-win-close");
        set_tooltip(api, close_btn, "Close Zenko Browser");
        let close_ctx = Box::new(WindowActionCtx { api: *api, window });
        (api.g_signal_connect_data)(
            close_btn,
            sig_clicked.as_ptr(),
            on_close_clicked as *const c_void,
            Box::into_raw(close_ctx) as *mut c_void,
            ptr::null(),
            0,
        );

        box_pack_start(sidebar_top, min_btn, 0, 0, 0);
        box_pack_start(sidebar_top, max_btn, 0, 0, 0);
        box_pack_start(sidebar_top, close_btn, 0, 0, 0);

        // Flexible drag-to-move / double-click-to-maximize handle between — □ × and top quick controls
        if let Some(ebox_new) = api.gtk_event_box_new {
            let drag_ebox = ebox_new();
            set_widget_name(api, drag_ebox, "zenko-sidebar-drag");
            if let Some(set_vis) = api.gtk_event_box_set_visible_window {
                set_vis(drag_ebox, 0);
            }
            if let Some(add_ev) = api.gtk_widget_add_events {
                add_ev(drag_ebox, GDK_BUTTON_PRESS_MASK);
            }
            let drag_ctx = Box::new(WindowActionCtx { api: *api, window });
            (api.g_signal_connect_data)(
                drag_ebox,
                sig_btn_press.as_ptr(),
                on_sidebar_drag_press as *const c_void,
                Box::into_raw(drag_ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(sidebar_top, drag_ebox, 1, 1, 0);
        }

        let mut sidebar_home_btn = ptr::null_mut();
        let mut sidebar_find_btn = ptr::null_mut();
        let mut reload_btn = ptr::null_mut();
        let top_action_specs: [(&str, &'static str, &str); 3] = [
            ("⌂", "home", "Start Page (zenko://home)"),
            ("⌘", "palette_open", "Command Palette & Tab Switcher (Ctrl+K)"),
            ("↻", "reload", "Reload (Ctrl+R)"),
        ];
        for (glyph, act, tip) in top_action_specs {
            let lbl = WebKitApi::cstring(glyph);
            let b = btn_new(lbl.as_ptr());
            set_widget_name(api, b, "zenko-sidebar-nav");
            set_tooltip(api, b, tip);
            if let Some(set_cf) = api.gtk_widget_set_can_focus {
                set_cf(b, 0);
            }
            let nctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: act,
            });
            (api.g_signal_connect_data)(
                b,
                sig_clicked.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(nctx) as *mut c_void,
                ptr::null(),
                0,
            );
            match act {
                "home" => sidebar_home_btn = b,
                "palette_open" => sidebar_find_btn = b,
                "reload" => reload_btn = b,
                _ => {}
            }
            box_pack_start(sidebar_top, b, 0, 0, 0);
        }
        box_pack_start(sidebar, sidebar_top, 0, 0, 0);

        // Row 1b: Zen-style Workspace Switcher strip ABOVE the Search Bar (`Personal`, `Work`, `Dev`, +)
        let sidebar_ws_bar = box_new(GTK_ORIENTATION_HORIZONTAL, 3);
        set_widget_name(api, sidebar_ws_bar, "zenko-workspaces-bar");
        box_pack_start(sidebar, sidebar_ws_bar, 0, 0, 0);

        // Hidden-by-default inline Workspace create/rename bar (strict `no_show_all` rule)
        let mut sidebar_ws_create_bar = ptr::null_mut();
        let mut sidebar_ws_create_entry = ptr::null_mut();
        if let Some(entry_new) = api.gtk_entry_new {
            let wbar = box_new(GTK_ORIENTATION_HORIZONTAL, 3);
            set_widget_name(api, wbar, "zenko-ws-create-bar");
            let wentry = entry_new();
            set_widget_name(api, wentry, "zenko-ws-create-entry");
            if let Some(set_ph) = api.gtk_entry_set_placeholder_text {
                let ph = WebKitApi::cstring("Workspace name...");
                set_ph(wentry, ph.as_ptr());
            }
            if let Some(set_wc) = api.gtk_entry_set_width_chars {
                set_wc(wentry, 10);
            }
            let sig_act = WebKitApi::cstring("activate");
            let wact_ctx = Box::new(EntrySubmitCtx {
                api: *api,
                entry: wentry,
                on_submit: extra.on_ws_create_submit,
            });
            (api.g_signal_connect_data)(
                wentry,
                sig_act.as_ptr(),
                on_entry_submit_signal as *const c_void,
                Box::into_raw(wact_ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(wbar, wentry, 1, 1, 0);

            let wok_c = WebKitApi::cstring("Save");
            let wok_btn = btn_new(wok_c.as_ptr());
            set_widget_name(api, wok_btn, "zenko-bm-folder-ok");
            let wok_ctx = Box::new(EntrySubmitCtx {
                api: *api,
                entry: wentry,
                on_submit: extra.on_ws_create_submit,
            });
            (api.g_signal_connect_data)(
                wok_btn,
                sig_clicked.as_ptr(),
                on_entry_submit_signal as *const c_void,
                Box::into_raw(wok_ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(wbar, wok_btn, 0, 0, 0);

            let wcan_c = WebKitApi::cstring("×");
            let wcan_btn = btn_new(wcan_c.as_ptr());
            set_widget_name(api, wcan_btn, "zenko-bm-mini-del");
            let wcan_ctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: "ws_create_cancel",
            });
            (api.g_signal_connect_data)(
                wcan_btn,
                sig_clicked.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(wcan_ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(wbar, wcan_btn, 0, 0, 0);

            (api.gtk_widget_show_all)(wbar);
            if let Some(hide_fn) = api.gtk_widget_hide {
                hide_fn(wbar);
            }
            if let Some(no_show) = api.gtk_widget_set_no_show_all {
                no_show(wbar, 1);
            }
            box_pack_start(sidebar, wbar, 0, 0, 0);
            sidebar_ws_create_bar = wbar;
            sidebar_ws_create_entry = wentry;
        }

        // Row 2: Zen-style URL / Search pill (`[Shield] + [URL Entry] + [Site Settings & Permissions]`)
        // NOTE: Never call `gtk_widget_set_hexpand(..., 1)` inside the sidebar; GTK3 propagates
        // `hexpand` upward through `GtkRevealer`, causing empty horizontal space when collapsed.
        let url_group = box_new(GTK_ORIENTATION_HORIZONTAL, 0);
        set_widget_name(api, url_group, "zenko-url-group");

        let sh_lbl = WebKitApi::cstring("◈");
        let shield_btn = btn_new(sh_lbl.as_ptr());
        set_widget_name(api, shield_btn, "zenko-shield-btn");
        set_tooltip(api, shield_btn, "Zenko Shield — Site ad/tracker controls (Ctrl+Shift+E)");
        let sh_ctx = Box::new(NavActionCtx {
            on_action: on_nav_action,
            action: "shield_popover",
        });
        (api.g_signal_connect_data)(
            shield_btn,
            sig_clicked.as_ptr(),
            on_nav_clicked as *const c_void,
            Box::into_raw(sh_ctx) as *mut c_void,
            ptr::null(),
            0,
        );
        box_pack_start(url_group, shield_btn, 0, 0, 0);

        let mut url_entry = ptr::null_mut();
        let mut url_completion_store = ptr::null_mut();
        if let Some(entry_new) = api.gtk_entry_new {
            let entry = entry_new();
            set_widget_name(api, entry, "zenko-url-bar");
            set_tooltip(api, entry, "Search, URL, or !bang (!yt, !gh, !w, !rs) — Ctrl+L");
            if let Some(set_ph) = api.gtk_entry_set_placeholder_text {
                let ph = WebKitApi::cstring("Search or URL — Ctrl+L");
                set_ph(entry, ph.as_ptr());
            }
            if let Some(set_wc) = api.gtk_entry_set_width_chars {
                set_wc(entry, 10);
            }
            if let Some(set_mwc) = api.gtk_entry_set_max_width_chars {
                set_mwc(entry, 22);
            }
            // Attach native GTK3 frecency autocomplete (`GtkEntryCompletion` + `GtkListStore`).
            if let (
                Some(type_from_name),
                Some(store_newv),
                Some(comp_new),
                Some(comp_set_model),
                Some(comp_set_col),
                Some(entry_set_comp),
            ) = (
                api.g_type_from_name,
                api.gtk_list_store_newv,
                api.gtk_entry_completion_new,
                api.gtk_entry_completion_set_model,
                api.gtk_entry_completion_set_text_column,
                api.gtk_entry_set_completion,
            ) {
                let gstr_c = WebKitApi::cstring("gchararray");
                let mut gtype = type_from_name(gstr_c.as_ptr());
                if gtype != 0 {
                    let store = store_newv(1, &mut gtype);
                    let comp = comp_new();
                    if !store.is_null() && !comp.is_null() {
                        comp_set_model(comp, store);
                        comp_set_col(comp, 0);
                        if let Some(min_k) = api.gtk_entry_completion_set_minimum_key_length {
                            min_k(comp, 1);
                        }
                        if let Some(inl) = api.gtk_entry_completion_set_inline_completion {
                            inl(comp, 0);
                        }
                        if let Some(pop) = api.gtk_entry_completion_set_popup_completion {
                            pop(comp, 1);
                        }
                        entry_set_comp(entry, comp);
                        url_completion_store = store;
                    }
                }
            }
            let sig_act = WebKitApi::cstring("activate");
            let uctx = Box::new(UrlSubmitCtx {
                api: *api,
                on_url: on_url_submit,
            });
            (api.g_signal_connect_data)(
                entry,
                sig_act.as_ptr(),
                on_url_entry_activate as *const c_void,
                Box::into_raw(uctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(url_group, entry, 1, 1, 0);
            url_entry = entry;
        }

        let ss_lbl = WebKitApi::cstring("⚙");
        let site_settings_btn = btn_new(ss_lbl.as_ptr());
        set_widget_name(api, site_settings_btn, "zenko-site-settings");
        set_tooltip(
            api,
            site_settings_btn,
            "Site Settings & Permissions (Camera, Mic, Location, Notifications, Bookmark, Pin, Zoom)",
        );
        let ss_ctx = Box::new(NavActionCtx {
            on_action: on_nav_action,
            action: "site_settings_popover",
        });
        (api.g_signal_connect_data)(
            site_settings_btn,
            sig_clicked.as_ptr(),
            on_nav_clicked as *const c_void,
            Box::into_raw(ss_ctx) as *mut c_void,
            ptr::null(),
            0,
        );
        box_pack_start(url_group, site_settings_btn, 0, 0, 0);
        box_pack_start(sidebar, url_group, 0, 0, 0);

        // Row 3: Quick Actions Strip: [Back] [New Tab] [Bookmarks] [Forward]
        let sb_actions = box_new(GTK_ORIENTATION_HORIZONTAL, 2);
        set_widget_name(api, sb_actions, "zenko-sidebar-actions");
        let mut back_btn = ptr::null_mut();
        let mut sidebar_new_tab_btn = ptr::null_mut();
        let mut sidebar_bm_action_btn = ptr::null_mut();
        let mut forward_btn = ptr::null_mut();
        for (glyph, act, tip) in [
            ("‹", "back", "Back (Alt+Left)"),
            ("+", "new_tab", "New Tab (Ctrl+T)"),
            ("★", "toggle_bookmarks_panel", "Bookmarks Sidebar (Ctrl+Shift+O)"),
            ("›", "forward", "Forward (Alt+Right)"),
        ] {
            let l = WebKitApi::cstring(glyph);
            let b = btn_new(l.as_ptr());
            set_widget_name(api, b, "zenko-sidebar-action");
            set_tooltip(api, b, tip);
            let actx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: act,
            });
            (api.g_signal_connect_data)(
                b,
                sig_clicked.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(actx) as *mut c_void,
                ptr::null(),
                0,
            );
            match act {
                "back" => back_btn = b,
                "new_tab" => sidebar_new_tab_btn = b,
                "toggle_bookmarks_panel" => sidebar_bm_action_btn = b,
                "forward" => forward_btn = b,
                _ => {}
            }
            box_pack_start(sb_actions, b, 1, 1, 0);
        }
        box_pack_start(sidebar, sb_actions, 0, 0, 0);

        // Pane A (default): Responsive Icon-Only Pinned Websites Grid + Vertical Tabs list
        let sidebar_tabs_pane = box_new(GTK_ORIENTATION_VERTICAL, 2);
        set_widget_name(api, sidebar_tabs_pane, "zenko-sidebar-tabs-pane");
        if let Some(set_vexp) = api.gtk_widget_set_vexpand {
            set_vexp(sidebar_tabs_pane, 1);
        }

        // Responsive icon-only Pinned Websites ("Essentials") grid ABOVE `TABS` (hidden when empty)
        let sidebar_essentials_box = box_new(GTK_ORIENTATION_VERTICAL, 5);
        set_widget_name(api, sidebar_essentials_box, "zenko-essentials-grid");
        (api.gtk_widget_show_all)(sidebar_essentials_box);
        if let Some(hide_fn) = api.gtk_widget_hide {
            hide_fn(sidebar_essentials_box);
        }
        if let Some(no_show) = api.gtk_widget_set_no_show_all {
            no_show(sidebar_essentials_box, 1);
        }
        box_pack_start(sidebar_tabs_pane, sidebar_essentials_box, 0, 0, 0);

        let tabs_hdr_c = WebKitApi::cstring("TABS");
        let tabs_hdr = (api.gtk_label_new)(tabs_hdr_c.as_ptr());
        set_widget_name(api, tabs_hdr, "zenko-sidebar-section");
        if let Some(set_halign) = api.gtk_widget_set_halign {
            set_halign(tabs_hdr, GTK_ALIGN_START);
        }
        box_pack_start(sidebar_tabs_pane, tabs_hdr, 0, 0, 0);

        let sidebar_tabs_box = box_new(GTK_ORIENTATION_VERTICAL, 2);
        set_widget_name(api, sidebar_tabs_box, "zenko-sidebar-tabs");
        if let Some(sw_new) = api.gtk_scrolled_window_new {
            let sw = sw_new(ptr::null_mut(), ptr::null_mut());
            set_widget_name(api, sw, "zenko-sidebar-scroll");
            if let Some(set_pol) = api.gtk_scrolled_window_set_policy {
                set_pol(sw, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
            }
            if let Some(set_vexp) = api.gtk_widget_set_vexpand {
                set_vexp(sw, 1);
            }
            (api.gtk_container_add)(sw, sidebar_tabs_box);
            box_pack_start(sidebar_tabs_pane, sw, 1, 1, 0);
        } else {
            box_pack_start(sidebar_tabs_pane, sidebar_tabs_box, 1, 1, 0);
        }
        (api.gtk_widget_show_all)(sidebar_tabs_pane);
        if let Some(no_show) = api.gtk_widget_set_no_show_all {
            no_show(sidebar_tabs_pane, 1);
        }
        box_pack_start(sidebar, sidebar_tabs_pane, 1, 1, 0);

        // Pane B (hidden by default): Minimal, icon-driven Bookmarks & Folders panel matching Tabs
        let sidebar_bm_pane = box_new(GTK_ORIENTATION_VERTICAL, 2);
        set_widget_name(api, sidebar_bm_pane, "zenko-sidebar-bm-pane");
        if let Some(set_vexp) = api.gtk_widget_set_vexpand {
            set_vexp(sidebar_bm_pane, 1);
        }

        let bm_head = box_new(GTK_ORIENTATION_HORIZONTAL, 2);
        set_widget_name(api, bm_head, "zenko-bm-panel-head");
        let bm_title_c = WebKitApi::cstring("BOOKMARKS");
        let bm_title = (api.gtk_label_new)(bm_title_c.as_ptr());
        set_widget_name(api, bm_title, "zenko-sidebar-section");
        if let Some(set_halign) = api.gtk_widget_set_halign {
            set_halign(bm_title, GTK_ALIGN_START);
        }
        box_pack_start(bm_head, bm_title, 1, 1, 0);

        let mut sidebar_bm_add_btn = ptr::null_mut();
        let mut sidebar_bm_new_folder_btn = ptr::null_mut();
        let mut sidebar_bm_close_btn = ptr::null_mut();
        for (glyph, act, tip) in [
            ("+", "bm_add_current", "Bookmark active tab (Ctrl+D)"),
            ("+", "bm_new_folder", "New bookmark folder"),
            ("×", "close_bookmarks_panel", "Back to Tabs"),
        ] {
            let l = WebKitApi::cstring(glyph);
            let b = btn_new(l.as_ptr());
            set_widget_name(api, b, "zenko-bm-head-btn");
            set_tooltip(api, b, tip);
            let ctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: act,
            });
            (api.g_signal_connect_data)(
                b,
                sig_clicked.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            match act {
                "bm_add_current" => sidebar_bm_add_btn = b,
                "bm_new_folder" => sidebar_bm_new_folder_btn = b,
                "close_bookmarks_panel" => sidebar_bm_close_btn = b,
                _ => {}
            }
            box_pack_start(bm_head, b, 0, 0, 0);
        }
        box_pack_start(sidebar_bm_pane, bm_head, 0, 0, 0);

        let mut sidebar_bm_search = ptr::null_mut();
        if let Some(entry_new) = api.gtk_entry_new {
            let search = entry_new();
            set_widget_name(api, search, "zenko-bm-search");
            if let Some(set_ph) = api.gtk_entry_set_placeholder_text {
                let ph = WebKitApi::cstring("Filter bookmarks...");
                set_ph(search, ph.as_ptr());
            }
            if let Some(set_wc) = api.gtk_entry_set_width_chars {
                set_wc(search, 14);
            }
            let sig_changed = WebKitApi::cstring("changed");
            let sctx = Box::new(FindQueryCtx {
                api: *api,
                on_query: on_bm_search_change,
            });
            (api.g_signal_connect_data)(
                search,
                sig_changed.as_ptr(),
                on_find_entry_changed as *const c_void,
                Box::into_raw(sctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(sidebar_bm_pane, search, 0, 0, 0);
            sidebar_bm_search = search;
        }

        // Compact Bookmark Sidebar micro-toolbar (Sort, Separator, Hidden, Check Links)
        let bm_tools = box_new(GTK_ORIENTATION_HORIZONTAL, 3);
        set_widget_name(api, bm_tools, "zenko-bm-toolbar");
        for (lbl, act, tip) in [
            ("Sort", "bm_cycle_sort", "Cycle bookmark sort (Manual / A–Z / Most Visited / Newest)"),
            ("—", "bm_add_separator", "Insert horizontal separator"),
            ("Hidden", "bm_toggle_hidden_view", "Show or hide archived bookmarks"),
            ("Check", "bm_check_links", "Check links & remove duplicates"),
        ] {
            let l = WebKitApi::cstring(lbl);
            let b = btn_new(l.as_ptr());
            set_widget_name(api, b, "zenko-bm-tool-btn");
            set_tooltip(api, b, tip);
            let ctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: act,
            });
            (api.g_signal_connect_data)(
                b,
                sig_clicked.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(bm_tools, b, 1, 1, 0);
        }
        box_pack_start(sidebar_bm_pane, bm_tools, 0, 0, 0);

        // Hidden-by-default inline folder create/rename bar
        let mut sidebar_bm_folder_bar = ptr::null_mut();
        let mut sidebar_bm_folder_entry = ptr::null_mut();
        let mut sidebar_bm_folder_ok_btn = ptr::null_mut();
        if let Some(entry_new) = api.gtk_entry_new {
            let fbar = box_new(GTK_ORIENTATION_HORIZONTAL, 3);
            set_widget_name(api, fbar, "zenko-bm-folder-bar");
            let fentry = entry_new();
            set_widget_name(api, fentry, "zenko-bm-folder-entry");
            if let Some(set_ph) = api.gtk_entry_set_placeholder_text {
                let ph = WebKitApi::cstring("New category...");
                set_ph(fentry, ph.as_ptr());
            }
            if let Some(set_wc) = api.gtk_entry_set_width_chars {
                set_wc(fentry, 10);
            }
            let sig_act = WebKitApi::cstring("activate");
            let act_ctx = Box::new(EntrySubmitCtx {
                api: *api,
                entry: fentry,
                on_submit: on_bm_folder_submit,
            });
            (api.g_signal_connect_data)(
                fentry,
                sig_act.as_ptr(),
                on_entry_submit_signal as *const c_void,
                Box::into_raw(act_ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(fbar, fentry, 1, 1, 0);

            let ok_c = WebKitApi::cstring("Add");
            let ok_btn = btn_new(ok_c.as_ptr());
            set_widget_name(api, ok_btn, "zenko-bm-folder-ok");
            set_tooltip(api, ok_btn, "Confirm folder name (Enter)");
            let ok_ctx = Box::new(EntrySubmitCtx {
                api: *api,
                entry: fentry,
                on_submit: on_bm_folder_submit,
            });
            (api.g_signal_connect_data)(
                ok_btn,
                sig_clicked.as_ptr(),
                on_entry_submit_signal as *const c_void,
                Box::into_raw(ok_ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(fbar, ok_btn, 0, 0, 0);

            let cancel_c = WebKitApi::cstring("×");
            let cancel_btn = btn_new(cancel_c.as_ptr());
            set_widget_name(api, cancel_btn, "zenko-bm-mini-del");
            set_tooltip(api, cancel_btn, "Cancel (Esc)");
            let cancel_ctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: "bm_folder_cancel",
            });
            (api.g_signal_connect_data)(
                cancel_btn,
                sig_clicked.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(cancel_ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(fbar, cancel_btn, 0, 0, 0);

            (api.gtk_widget_show_all)(fbar);
            if let Some(hide_fn) = api.gtk_widget_hide {
                hide_fn(fbar);
            }
            if let Some(no_show) = api.gtk_widget_set_no_show_all {
                no_show(fbar, 1);
            }
            box_pack_start(sidebar_bm_pane, fbar, 0, 0, 0);
            sidebar_bm_folder_bar = fbar;
            sidebar_bm_folder_entry = fentry;
            sidebar_bm_folder_ok_btn = ok_btn;
        }

        let sidebar_bm_tree_box = box_new(GTK_ORIENTATION_VERTICAL, 2);
        set_widget_name(api, sidebar_bm_tree_box, "zenko-bm-tree");
        if let Some(sw_new) = api.gtk_scrolled_window_new {
            let sw = sw_new(ptr::null_mut(), ptr::null_mut());
            set_widget_name(api, sw, "zenko-sidebar-scroll");
            if let Some(set_pol) = api.gtk_scrolled_window_set_policy {
                set_pol(sw, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
            }
            if let Some(set_vexp) = api.gtk_widget_set_vexpand {
                set_vexp(sw, 1);
            }
            (api.gtk_container_add)(sw, sidebar_bm_tree_box);
            box_pack_start(sidebar_bm_pane, sw, 1, 1, 0);
        } else {
            box_pack_start(sidebar_bm_pane, sidebar_bm_tree_box, 1, 1, 0);
        }

        // Strict GTK3 `no_show_all` rule: show_all -> hide BEFORE no_show_all(1)
        (api.gtk_widget_show_all)(sidebar_bm_pane);
        if let Some(hide_fn) = api.gtk_widget_hide {
            hide_fn(sidebar_bm_pane);
        }
        if let Some(no_show) = api.gtk_widget_set_no_show_all {
            no_show(sidebar_bm_pane, 1);
        }
        box_pack_start(sidebar, sidebar_bm_pane, 1, 1, 0);

        // Row 5 (hidden unless active): Dynamic Zoom & Downloads status pills
        let sidebar_status_pills = box_new(GTK_ORIENTATION_HORIZONTAL, 4);
        set_widget_name(api, sidebar_status_pills, "zenko-sidebar-status-pills");

        let zm_lbl = WebKitApi::cstring("100%");
        let zoom_pill_btn = btn_new(zm_lbl.as_ptr());
        set_widget_name(api, zoom_pill_btn, "zenko-zoom-pill");
        set_tooltip(api, zoom_pill_btn, "Per-site zoom level — click to reset to 100% (Ctrl+0)");
        let zm_ctx = Box::new(NavActionCtx {
            on_action: on_nav_action,
            action: "zoom_reset",
        });
        (api.g_signal_connect_data)(
            zoom_pill_btn,
            sig_clicked.as_ptr(),
            on_nav_clicked as *const c_void,
            Box::into_raw(zm_ctx) as *mut c_void,
            ptr::null(),
            0,
        );
        (api.gtk_widget_show_all)(zoom_pill_btn);
        if let Some(hide_fn) = api.gtk_widget_hide {
            hide_fn(zoom_pill_btn);
        }
        if let Some(no_show) = api.gtk_widget_set_no_show_all {
            no_show(zoom_pill_btn, 1);
        }

        let dl_c = WebKitApi::cstring("↓");
        let download_pill = btn_new(dl_c.as_ptr());
        set_widget_name(api, download_pill, "zenko-download-pill");
        style_left_ellipsized_button(api, download_pill);
        set_tooltip(api, download_pill, "Active download in hub:artifacts/downloads (click to dismiss)");
        let dl_ctx = Box::new(NavActionCtx {
            on_action: on_nav_action,
            action: "download_dismiss",
        });
        (api.g_signal_connect_data)(
            download_pill,
            sig_clicked.as_ptr(),
            on_nav_clicked as *const c_void,
            Box::into_raw(dl_ctx) as *mut c_void,
            ptr::null(),
            0,
        );
        (api.gtk_widget_show_all)(download_pill);
        if let Some(hide_fn) = api.gtk_widget_hide {
            hide_fn(download_pill);
        }
        if let Some(no_show) = api.gtk_widget_set_no_show_all {
            no_show(download_pill, 1);
        }

        box_pack_start(sidebar_status_pills, zoom_pill_btn, 0, 0, 0);
        box_pack_start(sidebar_status_pills, download_pill, 1, 1, 0);
        (api.gtk_widget_show_all)(sidebar_status_pills);
        if let Some(hide_fn) = api.gtk_widget_hide {
            hide_fn(sidebar_status_pills);
        }
        if let Some(no_show) = api.gtk_widget_set_no_show_all {
            no_show(sidebar_status_pills, 1);
        }
        box_pack_start(sidebar, sidebar_status_pills, 0, 0, 0);

        // Row 6 (single bottom horizontal icon-only row): [Reader, Screenshot, History Graph, Takeover, Pin, Settings]
        // (DevTools button intentionally removed from left sidebar — right-click -> Inspect Element / F12 handles DevTools.)
        let sb_utility = box_new(GTK_ORIENTATION_HORIZONTAL, 2);
        set_widget_name(api, sb_utility, "zenko-sidebar-utility");

        let rd_lbl = WebKitApi::cstring("▤");
        let reader_btn = btn_new(rd_lbl.as_ptr());
        set_widget_name(api, reader_btn, "zenko-sidebar-util-btn");
        set_tooltip(api, reader_btn, "Toggle Native Reader Mode (F9)");
        let rd_ctx = Box::new(NavActionCtx {
            on_action: on_nav_action,
            action: "reader_toggle",
        });
        (api.g_signal_connect_data)(
            reader_btn,
            sig_clicked.as_ptr(),
            on_nav_clicked as *const c_void,
            Box::into_raw(rd_ctx) as *mut c_void,
            ptr::null(),
            0,
        );

        let sc_lbl = WebKitApi::cstring("◎");
        let screenshot_btn = btn_new(sc_lbl.as_ptr());
        set_widget_name(api, screenshot_btn, "zenko-sidebar-util-btn");
        set_tooltip(
            api,
            screenshot_btn,
            "Screenshot Menu — Visible Page or Full Page Auto-Scroll (Ctrl+Shift+S / Ctrl+Shift+A)",
        );
        let sc_ctx = Box::new(NavActionCtx {
            on_action: on_nav_action,
            action: "screenshot_menu",
        });
        (api.g_signal_connect_data)(
            screenshot_btn,
            sig_clicked.as_ptr(),
            on_nav_clicked as *const c_void,
            Box::into_raw(sc_ctx) as *mut c_void,
            ptr::null(),
            0,
        );

        let hist_lbl = WebKitApi::cstring("✦");
        let sidebar_history_btn = btn_new(hist_lbl.as_ptr());
        set_widget_name(api, sidebar_history_btn, "zenko-sidebar-util-btn");
        set_tooltip(api, sidebar_history_btn, "History Graph (Ctrl+H)");
        let hist_ctx = Box::new(NavActionCtx {
            on_action: on_nav_action,
            action: "open_history",
        });
        (api.g_signal_connect_data)(
            sidebar_history_btn,
            sig_clicked.as_ptr(),
            on_nav_clicked as *const c_void,
            Box::into_raw(hist_ctx) as *mut c_void,
            ptr::null(),
            0,
        );

        let take_c = WebKitApi::cstring("⏸");
        let takeover_btn = toggle_new(take_c.as_ptr());
        set_widget_name(api, takeover_btn, "zenko-takeover");
        set_tooltip(api, takeover_btn, "Take Over — Pause agent for human control");
        let tctx = Box::new(TakeoverCtx {
            api: *api,
            status_label: ptr::null_mut(),
            emit_event,
            on_after_toggle: on_nav_action,
        });
        (api.g_signal_connect_data)(
            takeover_btn,
            sig_toggled.as_ptr(),
            on_takeover_toggled as *const c_void,
            Box::into_raw(tctx) as *mut c_void,
            ptr::null(),
            0,
        );

        let pin_c = WebKitApi::cstring("◧");
        let sidebar_pin_btn = btn_new(pin_c.as_ptr());
        set_widget_name(api, sidebar_pin_btn, "zenko-sidebar-action");
        set_tooltip(api, sidebar_pin_btn, "Pin Left Sidebar open (Ctrl+B)");
        let pin_ctx = Box::new(NavActionCtx {
            on_action: on_nav_action,
            action: "toggle_sidebar_pin",
        });
        (api.g_signal_connect_data)(
            sidebar_pin_btn,
            sig_clicked.as_ptr(),
            on_nav_clicked as *const c_void,
            Box::into_raw(pin_ctx) as *mut c_void,
            ptr::null(),
            0,
        );

        let set_lbl = WebKitApi::cstring("⚙");
        let settings_btn = btn_new(set_lbl.as_ptr());
        set_widget_name(api, settings_btn, "zenko-sidebar-settings");
        set_tooltip(api, settings_btn, "Browser Settings (Ctrl+,)");
        let set_ctx = Box::new(NavActionCtx {
            on_action: on_nav_action,
            action: "open_settings",
        });
        (api.g_signal_connect_data)(
            settings_btn,
            sig_clicked.as_ptr(),
            on_nav_clicked as *const c_void,
            Box::into_raw(set_ctx) as *mut c_void,
            ptr::null(),
            0,
        );

        box_pack_start(sb_utility, reader_btn, 1, 1, 0);
        box_pack_start(sb_utility, screenshot_btn, 1, 1, 0);
        box_pack_start(sb_utility, sidebar_history_btn, 1, 1, 0);
        box_pack_start(sb_utility, takeover_btn, 1, 1, 0);
        box_pack_start(sb_utility, sidebar_pin_btn, 1, 1, 0);
        box_pack_start(sb_utility, settings_btn, 1, 1, 0);
        box_pack_start(sidebar, sb_utility, 0, 0, 0);

        // Wrap sidebar inside GtkEventBox (hover enter/motion/leave tracking + crisp opacity entrance)
        let mut sidebar_event_box = ptr::null_mut();
        let sidebar_inner = match api.gtk_event_box_new {
            Some(ebox_new) => {
                let ebox = ebox_new();
                set_widget_name(api, ebox, "zenko-sidebar-box");
                if let Some(set_vis) = api.gtk_event_box_set_visible_window {
                    set_vis(ebox, 1);
                }
                if let Some(set_hexp) = api.gtk_widget_set_hexpand {
                    set_hexp(ebox, 0);
                }
                if let Some(add_ev) = api.gtk_widget_add_events {
                    add_ev(
                        ebox,
                        GDK_ENTER_NOTIFY_MASK | GDK_LEAVE_NOTIFY_MASK | GDK_POINTER_MOTION_MASK,
                    );
                }
                let enter_ctx = Box::new(HoverCallbackCtx {
                    callback: extra.on_sidebar_hover_enter,
                });
                (api.g_signal_connect_data)(
                    ebox,
                    sig_enter.as_ptr(),
                    on_sidebar_enter_notify as *const c_void,
                    Box::into_raw(enter_ctx) as *mut c_void,
                    ptr::null(),
                    0,
                );
                let motion_ctx = Box::new(HoverCallbackCtx {
                    callback: extra.on_sidebar_hover_enter,
                });
                (api.g_signal_connect_data)(
                    ebox,
                    sig_motion.as_ptr(),
                    on_sidebar_enter_notify as *const c_void,
                    Box::into_raw(motion_ctx) as *mut c_void,
                    ptr::null(),
                    0,
                );
                let leave_ctx = Box::new(HoverCallbackCtx {
                    callback: extra.on_sidebar_hover_leave,
                });
                (api.g_signal_connect_data)(
                    ebox,
                    sig_leave.as_ptr(),
                    on_sidebar_leave_notify as *const c_void,
                    Box::into_raw(leave_ctx) as *mut c_void,
                    ptr::null(),
                    0,
                );
                (api.gtk_container_add)(ebox, sidebar);
                sidebar_event_box = ebox;
                ebox
            }
            None => sidebar,
        };

        // Strict GTK3 `no_show_all` rule: wrap `sidebar_inner` in a clipping `GtkLayout`
        // (`sidebar_stage`) when available so the sidebar slides smoothly at 60 FPS (-S -> 0)
        // without reflowing inner sidebar controls, while pushing `content_box` in lockstep.
        let mut sidebar_stage = ptr::null_mut();
        let sidebar_host = if let (Some(layout_new), Some(layout_put)) =
            (api.gtk_layout_new, api.gtk_layout_put)
        {
            let stg = layout_new(ptr::null_mut(), ptr::null_mut());
            set_widget_name(api, stg, "zenko-sidebar-stage");
            if let Some(set_halign) = api.gtk_widget_set_halign {
                set_halign(stg, GTK_ALIGN_START);
            }
            if let Some(set_valign) = api.gtk_widget_set_valign {
                set_valign(stg, crate::ffi::GTK_ALIGN_FILL);
            }
            if let Some(set_hexp) = api.gtk_widget_set_hexpand {
                set_hexp(stg, 0);
            }
            if let Some(set_vexp) = api.gtk_widget_set_vexpand {
                set_vexp(stg, 1);
            }
            layout_put(stg, sidebar_inner, 0, 0);
            (api.gtk_widget_show_all)(stg);
            if let Some(hide_fn) = api.gtk_widget_hide {
                hide_fn(stg);
            }
            if let Some(no_show) = api.gtk_widget_set_no_show_all {
                no_show(stg, 1);
            }
            sidebar_stage = stg;
            stg
        } else {
            if let Some(set_halign) = api.gtk_widget_set_halign {
                set_halign(sidebar_inner, GTK_ALIGN_START);
            }
            if let Some(set_valign) = api.gtk_widget_set_valign {
                set_valign(sidebar_inner, crate::ffi::GTK_ALIGN_FILL);
            }
            if let Some(set_vexp) = api.gtk_widget_set_vexpand {
                set_vexp(sidebar_inner, 1);
            }
            (api.gtk_widget_show_all)(sidebar_inner);
            if let Some(hide_fn) = api.gtk_widget_hide {
                hide_fn(sidebar_inner);
            }
            if let Some(no_show) = api.gtk_widget_set_no_show_all {
                no_show(sidebar_inner, 1);
            }
            sidebar_inner
        };
        let sidebar_revealer = ptr::null_mut();

        // Vertical main content card with curved viewport framing (stable name & border — never
        // swapped mid-animation so GTK avoids frame-0 CSS invalidation jumps):
        // [Shield Bar, Find Bar, Vault Bar, Glance Bar, GtkOverlay(GtkPaned(Notebook | DevTools) + Palette)]
        let content_box = box_new(GTK_ORIENTATION_VERTICAL, 0);
        set_widget_name(api, content_box, "zenko-viewport-frame");
        if let Some(set_hexp) = api.gtk_widget_set_hexpand {
            set_hexp(content_box, 1);
        }
        if let Some(set_vexp) = api.gtk_widget_set_vexpand {
            set_vexp(content_box, 1);
        }

        // 1. Hidden-by-default Zenko Shield Per-Site Quick Controls bar
        let shield_bar = box_new(GTK_ORIENTATION_HORIZONTAL, 6);
        set_widget_name(api, shield_bar, "zenko-shield-bar");
        let sh_txt_c = WebKitApi::cstring("Zenko Shield · Active");
        let shield_label = (api.gtk_label_new)(sh_txt_c.as_ptr());
        set_widget_name(api, shield_label, "zenko-vault-label");
        if let Some(ell) = api.gtk_label_set_ellipsize {
            ell(shield_label, PANGO_ELLIPSIZE_END);
        }
        box_pack_start(shield_bar, shield_label, 1, 1, 2);

        let mut shield_site_btn = ptr::null_mut();
        let mut shield_level_btn = ptr::null_mut();
        let mut shield_cookie_btn = ptr::null_mut();
        let mut shield_clean_btn = ptr::null_mut();
        for (lbl, act, tip) in [
            ("Pause Site", "shield_toggle_site", "Pause/resume Zenko Shield on current site"),
            ("Level: Standard", "shield_toggle_level", "Switch Standard / Aggressive filtering"),
            ("Cookies: Blocked", "shield_toggle_cookies", "Toggle GDPR cookie banner blocker"),
            ("Clean Links: On", "shield_toggle_clean", "Toggle tracking param stripping & debouncing"),
            ("Settings", "open_settings", "Open full Zenko Shield settings"),
            ("×", "shield_close", "Close Shield panel (Esc)"),
        ] {
            let lc = WebKitApi::cstring(lbl);
            let b = btn_new(lc.as_ptr());
            set_widget_name(api, b, "zenko-shield-pill");
            set_tooltip(api, b, tip);
            let bctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: act,
            });
            (api.g_signal_connect_data)(
                b,
                sig_clicked.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(bctx) as *mut c_void,
                ptr::null(),
                0,
            );
            match act {
                "shield_toggle_site" => shield_site_btn = b,
                "shield_toggle_level" => shield_level_btn = b,
                "shield_toggle_cookies" => shield_cookie_btn = b,
                "shield_toggle_clean" => shield_clean_btn = b,
                _ => {}
            }
            box_pack_start(shield_bar, b, 0, 0, 0);
        }
        (api.gtk_widget_show_all)(shield_bar);
        if let Some(hide_fn) = api.gtk_widget_hide {
            hide_fn(shield_bar);
        }
        if let Some(no_show) = api.gtk_widget_set_no_show_all {
            no_show(shield_bar, 1);
        }
        box_pack_start(content_box, shield_bar, 0, 0, 0);

        // 1b. Hidden-by-default Additional Settings & Site Permissions panel (`site_perm_bar`)
        let site_perm_bar = box_new(GTK_ORIENTATION_VERTICAL, 5);
        set_widget_name(api, site_perm_bar, "zenko-site-perm-bar");
        let sp_top = box_new(GTK_ORIENTATION_HORIZONTAL, 6);
        let sp_host_c = WebKitApi::cstring("Site Settings");
        let site_perm_host_label = (api.gtk_label_new)(sp_host_c.as_ptr());
        set_widget_name(api, site_perm_host_label, "zenko-vault-label");
        if let Some(ell) = api.gtk_label_set_ellipsize {
            ell(site_perm_host_label, PANGO_ELLIPSIZE_END);
        }
        box_pack_start(sp_top, site_perm_host_label, 1, 1, 2);

        let mut site_perm_bm_btn = ptr::null_mut();
        let mut site_perm_pin_btn = ptr::null_mut();
        let mut site_perm_zoom_label = ptr::null_mut();
        for (lbl, act, tip) in [
            ("☆ Bookmark", "bookmark", "Bookmark or unbookmark this page (Ctrl+D)"),
            ("Pin Site", "site_perm_pin", "Pin or unpin website in sidebar essentials"),
            ("−", "zoom_out", "Zoom out (Ctrl+-)"),
            ("100%", "zoom_reset", "Reset zoom to 100% (Ctrl+0)"),
            ("+", "zoom_in", "Zoom in (Ctrl+=)"),
            ("Clear Site Data", "site_perm_clear_data", "Clear cached data & permissions for this site"),
            ("×", "site_perm_close", "Close Site Settings (Esc)"),
        ] {
            let lc = WebKitApi::cstring(lbl);
            let b = btn_new(lc.as_ptr());
            set_widget_name(api, b, "zenko-sperm-action");
            set_tooltip(api, b, tip);
            let bctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: act,
            });
            (api.g_signal_connect_data)(
                b,
                sig_clicked.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(bctx) as *mut c_void,
                ptr::null(),
                0,
            );
            match act {
                "bookmark" => site_perm_bm_btn = b,
                "site_perm_pin" => site_perm_pin_btn = b,
                "zoom_reset" => site_perm_zoom_label = b,
                _ => {}
            }
            box_pack_start(sp_top, b, 0, 0, 0);
        }
        box_pack_start(site_perm_bar, sp_top, 0, 0, 0);

        let sp_perms_row = box_new(GTK_ORIENTATION_HORIZONTAL, 5);
        set_widget_name(api, sp_perms_row, "zenko-sperm-row");
        let mut site_perm_btns: Vec<(&'static str, *mut c_void)> =
            Vec::with_capacity(ZBROWSER_SITE_PERMISSION_KEYS.len());
        for &(key, label) in ZBROWSER_SITE_PERMISSION_KEYS {
            let act: &'static str = match key {
                "camera" => "site_perm_cycle_camera",
                "microphone" => "site_perm_cycle_microphone",
                "location" => "site_perm_cycle_location",
                "notifications" => "site_perm_cycle_notifications",
                "clipboard" => "site_perm_cycle_clipboard",
                "autoplay" => "site_perm_cycle_autoplay",
                _ => "site_perm_close",
            };
            let lc = WebKitApi::cstring(&format!("{label}: Block"));
            let b = btn_new(lc.as_ptr());
            set_widget_name(api, b, "zenko-sperm-block");
            set_tooltip(api, b, &format!("Cycle {label} permission (Block / Allow / Ask)"));
            let bctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: act,
            });
            (api.g_signal_connect_data)(
                b,
                sig_clicked.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(bctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(sp_perms_row, b, 1, 1, 0);
            site_perm_btns.push((key, b));
        }
        box_pack_start(site_perm_bar, sp_perms_row, 0, 0, 0);

        (api.gtk_widget_show_all)(site_perm_bar);
        if let Some(hide_fn) = api.gtk_widget_hide {
            hide_fn(site_perm_bar);
        }
        if let Some(no_show) = api.gtk_widget_set_no_show_all {
            no_show(site_perm_bar, 1);
        }
        box_pack_start(content_box, site_perm_bar, 0, 0, 0);

        let mut find_bar = ptr::null_mut();
        let mut find_entry = ptr::null_mut();
        if let Some(entry_new) = api.gtk_entry_new {
            let fbar = box_new(GTK_ORIENTATION_HORIZONTAL, 4);
            set_widget_name(api, fbar, "zenko-findbar");
            let fentry = entry_new();
            set_widget_name(api, fentry, "zenko-find-entry");
            if let Some(set_ph) = api.gtk_entry_set_placeholder_text {
                let ph = WebKitApi::cstring("Find in page (Enter = next, Esc = close)");
                set_ph(fentry, ph.as_ptr());
            }
            if let Some(set_wc) = api.gtk_entry_set_width_chars {
                set_wc(fentry, 28);
            }
            let sig_changed = WebKitApi::cstring("changed");
            let fctx = Box::new(FindQueryCtx {
                api: *api,
                on_query: on_find_change,
            });
            (api.g_signal_connect_data)(
                fentry,
                sig_changed.as_ptr(),
                on_find_entry_changed as *const c_void,
                Box::into_raw(fctx) as *mut c_void,
                ptr::null(),
                0,
            );
            let sig_act = WebKitApi::cstring("activate");
            let next_act_ctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: "find_next",
            });
            (api.g_signal_connect_data)(
                fentry,
                sig_act.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(next_act_ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(fbar, fentry, 0, 0, 2);

            for (glyph, act, tip) in [
                ("‹", "find_prev", "Previous match"),
                ("›", "find_next", "Next match"),
                ("×", "find_close", "Close find bar (Esc)"),
            ] {
                let l = WebKitApi::cstring(glyph);
                let b = btn_new(l.as_ptr());
                set_widget_name(api, b, "zenko-find-btn");
                set_tooltip(api, b, tip);
                let bctx = Box::new(NavActionCtx {
                    on_action: on_nav_action,
                    action: act,
                });
                (api.g_signal_connect_data)(
                    b,
                    sig_clicked.as_ptr(),
                    on_nav_clicked as *const c_void,
                    Box::into_raw(bctx) as *mut c_void,
                    ptr::null(),
                    0,
                );
                box_pack_start(fbar, b, 0, 0, 0);
            }
            (api.gtk_widget_show_all)(fbar);
            if let Some(hide_fn) = api.gtk_widget_hide {
                hide_fn(fbar);
            }
            if let Some(no_show) = api.gtk_widget_set_no_show_all {
                no_show(fbar, 1);
            }
            box_pack_start(content_box, fbar, 0, 0, 0);
            find_bar = fbar;
            find_entry = fentry;
        }

        // Hidden-by-default 60/30/10 "Save Login in Zenko Vault?" prompt bar
        let vbar = box_new(GTK_ORIENTATION_HORIZONTAL, 6);
        set_widget_name(api, vbar, "zenko-vaultbar");
        let vlbl_c = WebKitApi::cstring("Save login in Zenko Vault?");
        let vault_label = (api.gtk_label_new)(vlbl_c.as_ptr());
        set_widget_name(api, vault_label, "zenko-vault-label");
        if let Some(ell) = api.gtk_label_set_ellipsize {
            ell(vault_label, PANGO_ELLIPSIZE_END);
        }
        box_pack_start(vbar, vault_label, 1, 1, 2);

        for (lbl_txt, wname, act, tip) in [
            ("Save", "zenko-vault-save", "vault_save", "Encrypt & save login in Zenko Vault"),
            ("Never", "zenko-vault-muted", "vault_never", "Never prompt for this domain"),
            ("×", "zenko-vault-muted", "vault_dismiss", "Dismiss"),
        ] {
            let l = WebKitApi::cstring(lbl_txt);
            let b = btn_new(l.as_ptr());
            set_widget_name(api, b, wname);
            set_tooltip(api, b, tip);
            let vctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: act,
            });
            (api.g_signal_connect_data)(
                b,
                sig_clicked.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(vctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(vbar, b, 0, 0, 0);
        }
        (api.gtk_widget_show_all)(vbar);
        if let Some(hide_fn) = api.gtk_widget_hide {
            hide_fn(vbar);
        }
        if let Some(no_show) = api.gtk_widget_set_no_show_all {
            no_show(vbar, 1);
        }
        box_pack_start(content_box, vbar, 0, 0, 0);

        // 5. Hidden-by-default Zen-style Glance Centered Floating Modal Dialog (mounted in `overlay`)
        let glance_dialog = box_new(GTK_ORIENTATION_VERTICAL, 0);
        set_widget_name(api, glance_dialog, "zenko-glance-dialog");
        if let Some(set_hexp) = api.gtk_widget_set_hexpand {
            set_hexp(glance_dialog, 1);
        }
        if let Some(set_vexp) = api.gtk_widget_set_vexpand {
            set_vexp(glance_dialog, 1);
        }

        let ghead = box_new(GTK_ORIENTATION_HORIZONTAL, 5);
        set_widget_name(api, ghead, "zenko-glance-head");
        for (lbl, act, tip) in [
            ("‹", "glance_back", "Glance Back"),
            ("›", "glance_forward", "Glance Forward"),
            ("↻", "glance_reload", "Reload Glance Preview"),
        ] {
            let lc = WebKitApi::cstring(lbl);
            let b = btn_new(lc.as_ptr());
            set_widget_name(api, b, "zenko-glance-btn");
            set_tooltip(api, b, tip);
            let ctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: act,
            });
            (api.g_signal_connect_data)(
                b,
                sig_clicked.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(ghead, b, 0, 0, 0);
        }

        let gl_c = WebKitApi::cstring("Glance Preview");
        let glance_label = (api.gtk_label_new)(gl_c.as_ptr());
        set_widget_name(api, glance_label, "zenko-vault-label");
        if let Some(ell) = api.gtk_label_set_ellipsize {
            ell(glance_label, PANGO_ELLIPSIZE_END);
        }
        box_pack_start(ghead, glance_label, 1, 1, 4);

        for (lbl, wname, act, tip) in [
            ("Expand to Tab", "zenko-glance-primary", "glance_expand", "Promote Glance preview into a full tab"),
            ("+ Bg Tab", "zenko-glance-btn", "glance_bg_tab", "Open link in a background tab"),
            ("Copy Link", "zenko-glance-btn", "glance_copy", "Copy tracking-free URL"),
            ("×", "zenko-glance-btn", "glance_close", "Dismiss Glance preview (Esc)"),
        ] {
            let lc = WebKitApi::cstring(lbl);
            let b = btn_new(lc.as_ptr());
            set_widget_name(api, b, wname);
            set_tooltip(api, b, tip);
            let ctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: act,
            });
            (api.g_signal_connect_data)(
                b,
                sig_clicked.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(ghead, b, 0, 0, 0);
        }
        box_pack_start(glance_dialog, ghead, 0, 0, 0);

        let glance_view_box = box_new(GTK_ORIENTATION_VERTICAL, 0);
        set_widget_name(api, glance_view_box, "zenko-glance-view-host");
        if let Some(set_hexp) = api.gtk_widget_set_hexpand {
            set_hexp(glance_view_box, 1);
        }
        if let Some(set_vexp) = api.gtk_widget_set_vexpand {
            set_vexp(glance_view_box, 1);
        }
        box_pack_start(glance_dialog, glance_view_box, 1, 1, 0);

        let glance_bar = match api.gtk_event_box_new {
            Some(ebox_new) => {
                let backdrop = ebox_new();
                set_widget_name(api, backdrop, "zenko-glance-backdrop");
                if let Some(set_vis) = api.gtk_event_box_set_visible_window {
                    set_vis(backdrop, 1);
                }
                if let Some(set_hexp) = api.gtk_widget_set_hexpand {
                    set_hexp(backdrop, 1);
                }
                if let Some(set_vexp) = api.gtk_widget_set_vexpand {
                    set_vexp(backdrop, 1);
                }
                if let Some(add_ev) = api.gtk_widget_add_events {
                    add_ev(backdrop, GDK_BUTTON_PRESS_MASK);
                }
                let bg_ctx = Box::new(NavActionCtx {
                    on_action: on_nav_action,
                    action: "glance_close",
                });
                (api.g_signal_connect_data)(
                    backdrop,
                    sig_btn_press.as_ptr(),
                    on_glance_backdrop_press as *const c_void,
                    Box::into_raw(bg_ctx) as *mut c_void,
                    ptr::null(),
                    0,
                );

                let card_guard = ebox_new();
                if let Some(set_vis) = api.gtk_event_box_set_visible_window {
                    set_vis(card_guard, 0);
                }
                if let Some(set_hexp) = api.gtk_widget_set_hexpand {
                    set_hexp(card_guard, 1);
                }
                if let Some(set_vexp) = api.gtk_widget_set_vexpand {
                    set_vexp(card_guard, 1);
                }
                if let Some(set_halign) = api.gtk_widget_set_halign {
                    set_halign(card_guard, GTK_ALIGN_FILL);
                }
                if let Some(set_valign) = api.gtk_widget_set_valign {
                    set_valign(card_guard, GTK_ALIGN_FILL);
                }
                if let Some(mt) = api.gtk_widget_set_margin_top {
                    mt(card_guard, 32);
                }
                if let Some(mb) = api.gtk_widget_set_margin_bottom {
                    mb(card_guard, 32);
                }
                if let Some(ms) = api.gtk_widget_set_margin_start {
                    ms(card_guard, 52);
                }
                if let Some(me) = api.gtk_widget_set_margin_end {
                    me(card_guard, 52);
                }
                if let Some(add_ev) = api.gtk_widget_add_events {
                    add_ev(card_guard, GDK_BUTTON_PRESS_MASK);
                }
                (api.g_signal_connect_data)(
                    card_guard,
                    sig_btn_press.as_ptr(),
                    on_glance_card_absorb as *const c_void,
                    ptr::null_mut(),
                    ptr::null(),
                    0,
                );
                (api.gtk_container_add)(card_guard, glance_dialog);
                (api.gtk_container_add)(backdrop, card_guard);
                backdrop
            }
            None => glance_dialog,
        };
        (api.gtk_widget_show_all)(glance_bar);
        if let Some(hide_fn) = api.gtk_widget_hide {
            hide_fn(glance_bar);
        }
        if let Some(no_show) = api.gtk_widget_set_no_show_all {
            no_show(glance_bar, 1);
        }

        // 6. Native `GtkOverlay` hosting native `GtkPaned` (Tabs | DevTools — Wayland-safe native
        //    drag-resize), a clipping `GtkLayout` DevTools animation stage, and the Bencho Seek Palette
        let mut viewport_paned = ptr::null_mut();
        let mut devtools_pane_box = ptr::null_mut();
        let mut devtools_anim_stage = ptr::null_mut();
        let mut nav_overlay = ptr::null_mut();
        let palette_bar = box_new(GTK_ORIENTATION_VERTICAL, 0);
        set_widget_name(api, palette_bar, "zenko-palette-bar");
        if let Some(set_sz) = api.gtk_widget_set_size_request {
            set_sz(palette_bar, ZBROWSER_PALETTE_FLOAT_WIDTH_PX, -1);
        }
        if let Some(set_hexp) = api.gtk_widget_set_hexpand {
            set_hexp(palette_bar, 0);
        }
        if let Some(set_vexp) = api.gtk_widget_set_vexpand {
            set_vexp(palette_bar, 0);
        }
        if let Some(set_halign) = api.gtk_widget_set_halign {
            set_halign(palette_bar, GTK_ALIGN_CENTER);
        }
        if let Some(set_valign) = api.gtk_widget_set_valign {
            set_valign(palette_bar, GTK_ALIGN_START);
        }
        if let Some(set_mt) = api.gtk_widget_set_margin_top {
            set_mt(palette_bar, ZBROWSER_PALETTE_FLOAT_TOP_PX);
        }
        (api.gtk_widget_show_all)(palette_bar);
        if let Some(hide_fn) = api.gtk_widget_hide {
            hide_fn(palette_bar);
        }
        if let Some(no_show) = api.gtk_widget_set_no_show_all {
            no_show(palette_bar, 1);
        }

        if let (Some(paned_new), Some(paned_pack2)) = (api.gtk_paned_new, api.gtk_paned_pack2) {
            let paned = paned_new(GTK_ORIENTATION_VERTICAL);
            set_widget_name(api, paned, "zenko-paned");
            if let Some(set_wide) = api.gtk_paned_set_wide_handle {
                set_wide(paned, 1);
            }
            if let Some(set_hexp) = api.gtk_widget_set_hexpand {
                set_hexp(paned, 1);
            }
            if let Some(set_vexp) = api.gtk_widget_set_vexpand {
                set_vexp(paned, 1);
            }
            let dt_box = box_new(GTK_ORIENTATION_VERTICAL, 0);
            set_widget_name(api, dt_box, "zenko-devtools-pane");
            if let Some(set_hexp) = api.gtk_widget_set_hexpand {
                set_hexp(dt_box, 1);
            }
            if let Some(set_vexp) = api.gtk_widget_set_vexpand {
                set_vexp(dt_box, 1);
            }
            (api.gtk_widget_show_all)(dt_box);
            if let Some(hide_fn) = api.gtk_widget_hide {
                hide_fn(dt_box);
            }
            if let Some(no_show) = api.gtk_widget_set_no_show_all {
                no_show(dt_box, 1);
            }
            paned_pack2(paned, dt_box, 1, 1);

            if let (Some(ov_new), Some(ov_add)) = (api.gtk_overlay_new, api.gtk_overlay_add_overlay) {
                let overlay = ov_new();
                set_widget_name(api, overlay, "zenko-viewport-overlay");
                if let Some(set_hexp) = api.gtk_widget_set_hexpand {
                    set_hexp(overlay, 1);
                }
                if let Some(set_vexp) = api.gtk_widget_set_vexpand {
                    set_vexp(overlay, 1);
                }
                (api.gtk_container_add)(overlay, paned);
                if let Some(layout_new) = api.gtk_layout_new {
                    let dt_stage = layout_new(ptr::null_mut(), ptr::null_mut());
                    set_widget_name(api, dt_stage, "zenko-devtools-anim-stage");
                    if let Some(set_hexp) = api.gtk_widget_set_hexpand {
                        set_hexp(dt_stage, 0);
                    }
                    if let Some(set_vexp) = api.gtk_widget_set_vexpand {
                        set_vexp(dt_stage, 0);
                    }
                    (api.gtk_widget_show_all)(dt_stage);
                    if let Some(hide_fn) = api.gtk_widget_hide {
                        hide_fn(dt_stage);
                    }
                    if let Some(no_show) = api.gtk_widget_set_no_show_all {
                        no_show(dt_stage, 1);
                    }
                    ov_add(overlay, dt_stage);
                    devtools_anim_stage = dt_stage;
                }
                if let Some(da_new) = api.gtk_drawing_area_new {
                    let nov = da_new();
                    set_widget_name(api, nov, "zenko-nav-overlay");
                    if let Some(can_focus) = api.gtk_widget_set_can_focus {
                        can_focus(nov, 0);
                    }
                    if let Some(app_paint) = api.gtk_widget_set_app_paintable {
                        app_paint(nov, 1);
                    }
                    if let Some(set_hexp) = api.gtk_widget_set_hexpand {
                        set_hexp(nov, 1);
                    }
                    if let Some(set_vexp) = api.gtk_widget_set_vexpand {
                        set_vexp(nov, 1);
                    }
                    // Strict GTK3 `no_show_all` rule: show_all -> hide -> set_no_show_all(1)
                    // so the overlay costs 0% GPU/CPU compositing when idle.
                    (api.gtk_widget_show_all)(nov);
                    if let Some(hide_fn) = api.gtk_widget_hide {
                        hide_fn(nov);
                    }
                    if let Some(no_show) = api.gtk_widget_set_no_show_all {
                        no_show(nov, 1);
                    }
                    ov_add(overlay, nov);
                    if let Some(pass_through) = api.gtk_overlay_set_overlay_pass_through {
                        pass_through(overlay, nov, 1);
                    }
                    nav_overlay = nov;
                }
                ov_add(overlay, glance_bar);
                ov_add(overlay, palette_bar);
                box_pack_start(content_box, overlay, 1, 1, 0);
            } else {
                box_pack_start(content_box, glance_bar, 0, 0, 0);
                box_pack_start(content_box, palette_bar, 0, 0, 0);
                box_pack_start(content_box, paned, 1, 1, 0);
            }

            viewport_paned = paned;
            devtools_pane_box = dt_box;
        }

        let mut viewport_stage = ptr::null_mut();
        if let (Some(ov_new), Some(ov_add)) = (api.gtk_overlay_new, api.gtk_overlay_add_overlay) {
            let root_overlay = ov_new();
            set_widget_name(api, root_overlay, "zenko-root-overlay");
            if let Some(set_hexp) = api.gtk_widget_set_hexpand {
                set_hexp(root_overlay, 1);
            }
            if let Some(set_vexp) = api.gtk_widget_set_vexpand {
                set_vexp(root_overlay, 1);
            }
            if let (Some(layout_new), Some(layout_put)) = (api.gtk_layout_new, api.gtk_layout_put) {
                let stage = layout_new(ptr::null_mut(), ptr::null_mut());
                set_widget_name(api, stage, "zenko-viewport-stage");
                if let Some(set_hexp) = api.gtk_widget_set_hexpand {
                    set_hexp(stage, 1);
                }
                if let Some(set_vexp) = api.gtk_widget_set_vexpand {
                    set_vexp(stage, 1);
                }
                if let Some(set_req) = api.gtk_widget_set_size_request {
                    set_req(content_box, 320, 240);
                }
                layout_put(stage, content_box, 0, 0);
                (api.gtk_container_add)(root_overlay, stage);
                viewport_stage = stage;
            } else {
                (api.gtk_container_add)(root_overlay, content_box);
            }
            ov_add(root_overlay, sidebar_host);
            box_pack_start(root_box, root_overlay, 1, 1, 0);
        } else {
            box_pack_start(root_box, sidebar_host, 0, 0, 0);
            box_pack_start(root_box, content_box, 1, 1, 0);
        }
        let shell_vbox = box_new(GTK_ORIENTATION_VERTICAL, 0);

        // Hidden-by-default switchable classic Top Bar shell (`shell_layout == "top_bar"`).
        // Follows strict GTK3 `no_show_all` rule: `show_all` -> `hide` -> `set_no_show_all(1)`.
        let topbar_box = box_new(GTK_ORIENTATION_VERTICAL, 2);
        set_widget_name(api, topbar_box, "zenko-topbar");

        // Top Bar Row 1: horizontal tab strip + `+` new tab + drag handle + window controls (`— □ ×`)
        let top_tabs_row = box_new(GTK_ORIENTATION_HORIZONTAL, 4);
        set_widget_name(api, top_tabs_row, "zenko-topbar-tabs");
        let top_tabs_box = box_new(GTK_ORIENTATION_HORIZONTAL, 2);
        set_widget_name(api, top_tabs_box, "zenko-top-tabs");
        if let Some(sw_new) = api.gtk_scrolled_window_new {
            let sw = sw_new(ptr::null_mut(), ptr::null_mut());
            set_widget_name(api, sw, "zenko-top-tabs-scroll");
            if let Some(set_pol) = api.gtk_scrolled_window_set_policy {
                set_pol(sw, GTK_POLICY_AUTOMATIC, GTK_POLICY_NEVER);
            }
            if let Some(set_hexp) = api.gtk_widget_set_hexpand {
                set_hexp(sw, 1);
            }
            (api.gtk_container_add)(sw, top_tabs_box);
            box_pack_start(top_tabs_row, sw, 1, 1, 0);
        } else {
            box_pack_start(top_tabs_row, top_tabs_box, 1, 1, 0);
        }

        let top_new_c = WebKitApi::cstring("+");
        let top_new_tab_btn = btn_new(top_new_c.as_ptr());
        set_widget_name(api, top_new_tab_btn, "zenko-topbar-btn");
        set_tooltip(api, top_new_tab_btn, "New Tab (Ctrl+T)");
        let tnt_ctx = Box::new(NavActionCtx {
            on_action: on_nav_action,
            action: "new_tab",
        });
        (api.g_signal_connect_data)(
            top_new_tab_btn,
            sig_clicked.as_ptr(),
            on_nav_clicked as *const c_void,
            Box::into_raw(tnt_ctx) as *mut c_void,
            ptr::null(),
            0,
        );
        box_pack_start(top_tabs_row, top_new_tab_btn, 0, 0, 0);

        if let Some(ebox_new) = api.gtk_event_box_new {
            let drag = ebox_new();
            set_widget_name(api, drag, "zenko-topbar-drag");
            if let Some(set_vis) = api.gtk_event_box_set_visible_window {
                set_vis(drag, 0);
            }
            if let Some(set_sz) = api.gtk_widget_set_size_request {
                set_sz(drag, 36, -1);
            }
            if let Some(add_ev) = api.gtk_widget_add_events {
                add_ev(drag, GDK_BUTTON_PRESS_MASK);
            }
            let drag_ctx = Box::new(WindowActionCtx { api: *api, window });
            (api.g_signal_connect_data)(
                drag,
                sig_btn_press.as_ptr(),
                on_sidebar_drag_press as *const c_void,
                Box::into_raw(drag_ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(top_tabs_row, drag, 0, 0, 0);
        }

        let tmin_c = WebKitApi::cstring("—");
        let top_win_min_btn = btn_new(tmin_c.as_ptr());
        set_widget_name(api, top_win_min_btn, "zenko-win-min");
        set_tooltip(api, top_win_min_btn, "Minimize");
        let tmin_ctx = Box::new(WindowActionCtx { api: *api, window });
        (api.g_signal_connect_data)(
            top_win_min_btn,
            sig_clicked.as_ptr(),
            on_minimize_clicked as *const c_void,
            Box::into_raw(tmin_ctx) as *mut c_void,
            ptr::null(),
            0,
        );
        let tmax_c = WebKitApi::cstring("□");
        let top_win_max_btn = btn_new(tmax_c.as_ptr());
        set_widget_name(api, top_win_max_btn, "zenko-win-max");
        set_tooltip(api, top_win_max_btn, "Maximize / Restore");
        let tmax_ctx = Box::new(WindowActionCtx { api: *api, window });
        (api.g_signal_connect_data)(
            top_win_max_btn,
            sig_clicked.as_ptr(),
            on_maximize_clicked as *const c_void,
            Box::into_raw(tmax_ctx) as *mut c_void,
            ptr::null(),
            0,
        );
        let tcls_c = WebKitApi::cstring("×");
        let top_win_close_btn = btn_new(tcls_c.as_ptr());
        set_widget_name(api, top_win_close_btn, "zenko-win-close");
        set_tooltip(api, top_win_close_btn, "Close Zenko Browser");
        let tcls_ctx = Box::new(WindowActionCtx { api: *api, window });
        (api.g_signal_connect_data)(
            top_win_close_btn,
            sig_clicked.as_ptr(),
            on_close_clicked as *const c_void,
            Box::into_raw(tcls_ctx) as *mut c_void,
            ptr::null(),
            0,
        );
        box_pack_start(top_tabs_row, top_win_min_btn, 0, 0, 0);
        box_pack_start(top_tabs_row, top_win_max_btn, 0, 0, 0);
        box_pack_start(top_tabs_row, top_win_close_btn, 0, 0, 0);
        box_pack_start(topbar_box, top_tabs_row, 0, 0, 0);

        // Top Bar Row 2: [‹ › ↻ ⌂] + [Shield | URL Entry | ★] + [⌘ Bookmarks Reader Shot DevTools Takeover Settings]
        let top_nav_row = box_new(GTK_ORIENTATION_HORIZONTAL, 3);
        set_widget_name(api, top_nav_row, "zenko-topbar-nav");

        let mut top_back_btn = ptr::null_mut();
        let mut top_forward_btn = ptr::null_mut();
        let mut top_reload_btn = ptr::null_mut();
        let mut top_home_btn = ptr::null_mut();
        for (glyph, act, tip) in [
            ("‹", "back", "Back (Alt+←)"),
            ("›", "forward", "Forward (Alt+→)"),
            ("↻", "reload", "Reload (Ctrl+R)"),
            ("⌂", "home", "Start Page (zenko://home)"),
        ] {
            let lc = WebKitApi::cstring(glyph);
            let b = btn_new(lc.as_ptr());
            set_widget_name(api, b, "zenko-topbar-btn");
            set_tooltip(api, b, tip);
            let ctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: act,
            });
            (api.g_signal_connect_data)(
                b,
                sig_clicked.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            match act {
                "back" => top_back_btn = b,
                "forward" => top_forward_btn = b,
                "reload" => top_reload_btn = b,
                "home" => top_home_btn = b,
                _ => {}
            }
            box_pack_start(top_nav_row, b, 0, 0, 0);
        }

        let top_url_group = box_new(GTK_ORIENTATION_HORIZONTAL, 0);
        set_widget_name(api, top_url_group, "zenko-top-url-group");
        let tsh_c = WebKitApi::cstring("◈");
        let top_shield_btn = btn_new(tsh_c.as_ptr());
        set_widget_name(api, top_shield_btn, "zenko-shield-btn");
        set_tooltip(api, top_shield_btn, "Zenko Shield — Site ad/tracker controls (Ctrl+Shift+E)");
        let tsh_ctx = Box::new(NavActionCtx {
            on_action: on_nav_action,
            action: "shield_popover",
        });
        (api.g_signal_connect_data)(
            top_shield_btn,
            sig_clicked.as_ptr(),
            on_nav_clicked as *const c_void,
            Box::into_raw(tsh_ctx) as *mut c_void,
            ptr::null(),
            0,
        );
        box_pack_start(top_url_group, top_shield_btn, 0, 0, 0);

        let mut top_url_entry = ptr::null_mut();
        if let Some(entry_new) = api.gtk_entry_new {
            let entry = entry_new();
            set_widget_name(api, entry, "zenko-top-url-bar");
            set_tooltip(api, entry, "Search, URL, or !bang (!yt, !gh, !w, !rs) — Ctrl+L");
            if let Some(set_ph) = api.gtk_entry_set_placeholder_text {
                let ph = WebKitApi::cstring("Search or enter address — Ctrl+L");
                set_ph(entry, ph.as_ptr());
            }
            if !url_completion_store.is_null()
                && let (
                    Some(comp_new),
                    Some(comp_set_model),
                    Some(comp_set_col),
                    Some(entry_set_comp),
                ) = (
                    api.gtk_entry_completion_new,
                    api.gtk_entry_completion_set_model,
                    api.gtk_entry_completion_set_text_column,
                    api.gtk_entry_set_completion,
                )
            {
                let comp = comp_new();
                if !comp.is_null() {
                    comp_set_model(comp, url_completion_store);
                    comp_set_col(comp, 0);
                    if let Some(min_k) = api.gtk_entry_completion_set_minimum_key_length {
                        min_k(comp, 1);
                    }
                    if let Some(inl) = api.gtk_entry_completion_set_inline_completion {
                        inl(comp, 0);
                    }
                    if let Some(pop) = api.gtk_entry_completion_set_popup_completion {
                        pop(comp, 1);
                    }
                    entry_set_comp(entry, comp);
                }
            }
            let sig_act = WebKitApi::cstring("activate");
            let uctx = Box::new(UrlSubmitCtx {
                api: *api,
                on_url: on_url_submit,
            });
            (api.g_signal_connect_data)(
                entry,
                sig_act.as_ptr(),
                on_url_entry_activate as *const c_void,
                Box::into_raw(uctx) as *mut c_void,
                ptr::null(),
                0,
            );
            box_pack_start(top_url_group, entry, 1, 1, 0);
            top_url_entry = entry;
        }

        let tss_c = WebKitApi::cstring("⚙");
        let top_site_settings_btn = btn_new(tss_c.as_ptr());
        set_widget_name(api, top_site_settings_btn, "zenko-site-settings");
        set_tooltip(api, top_site_settings_btn, "Site Settings & Permissions");
        let tss_ctx = Box::new(NavActionCtx {
            on_action: on_nav_action,
            action: "site_settings_popover",
        });
        (api.g_signal_connect_data)(
            top_site_settings_btn,
            sig_clicked.as_ptr(),
            on_nav_clicked as *const c_void,
            Box::into_raw(tss_ctx) as *mut c_void,
            ptr::null(),
            0,
        );
        box_pack_start(top_url_group, top_site_settings_btn, 0, 0, 0);
        box_pack_start(top_nav_row, top_url_group, 1, 1, 0);

        let mut top_palette_btn = ptr::null_mut();
        let mut top_bookmarks_btn = ptr::null_mut();
        let mut top_reader_btn = ptr::null_mut();
        let mut top_screenshot_btn = ptr::null_mut();
        let mut top_devtools_btn = ptr::null_mut();
        for (glyph, act, wname, tip) in [
            ("⌘", "palette_open", "zenko-topbar-btn", "Command Palette & Tab Switcher (Ctrl+K)"),
            ("★", "open_bookmarks", "zenko-sidebar-action", "Bookmarks Drawer (Ctrl+Shift+O)"),
            ("▤", "reader_toggle", "zenko-topbar-btn", "Reader Mode (F9)"),
            ("◎", "screenshot_capture", "zenko-topbar-btn", "Capture Screenshot (Ctrl+Shift+S)"),
            ("</>", "devtools", "zenko-devtools", "Zenko DevTools & Inspector (F12)"),
        ] {
            let lc = WebKitApi::cstring(glyph);
            let b = btn_new(lc.as_ptr());
            set_widget_name(api, b, wname);
            set_tooltip(api, b, tip);
            let ctx = Box::new(NavActionCtx {
                on_action: on_nav_action,
                action: act,
            });
            (api.g_signal_connect_data)(
                b,
                sig_clicked.as_ptr(),
                on_nav_clicked as *const c_void,
                Box::into_raw(ctx) as *mut c_void,
                ptr::null(),
                0,
            );
            match act {
                "palette_open" => top_palette_btn = b,
                "open_bookmarks" => top_bookmarks_btn = b,
                "reader_toggle" => top_reader_btn = b,
                "screenshot_capture" => top_screenshot_btn = b,
                "devtools" => top_devtools_btn = b,
                _ => {}
            }
            box_pack_start(top_nav_row, b, 0, 0, 0);
        }

        let ttake_c = WebKitApi::cstring("⏸");
        let top_takeover_btn = toggle_new(ttake_c.as_ptr());
        set_widget_name(api, top_takeover_btn, "zenko-takeover");
        set_tooltip(api, top_takeover_btn, "Take Over — Pause agent for human control");
        let ttctx = Box::new(TakeoverCtx {
            api: *api,
            status_label: ptr::null_mut(),
            emit_event,
            on_after_toggle: on_nav_action,
        });
        (api.g_signal_connect_data)(
            top_takeover_btn,
            sig_toggled.as_ptr(),
            on_takeover_toggled as *const c_void,
            Box::into_raw(ttctx) as *mut c_void,
            ptr::null(),
            0,
        );
        box_pack_start(top_nav_row, top_takeover_btn, 0, 0, 0);

        let tset_c = WebKitApi::cstring("⚙");
        let tset_btn = btn_new(tset_c.as_ptr());
        set_widget_name(api, tset_btn, "zenko-topbar-btn");
        set_tooltip(api, tset_btn, "Browser Settings (Ctrl+,)");
        let tset_ctx = Box::new(NavActionCtx {
            on_action: on_nav_action,
            action: "open_settings",
        });
        (api.g_signal_connect_data)(
            tset_btn,
            sig_clicked.as_ptr(),
            on_nav_clicked as *const c_void,
            Box::into_raw(tset_ctx) as *mut c_void,
            ptr::null(),
            0,
        );
        let top_settings_btn = tset_btn;
        box_pack_start(top_nav_row, top_settings_btn, 0, 0, 0);
        box_pack_start(topbar_box, top_nav_row, 0, 0, 0);

        (api.gtk_widget_show_all)(topbar_box);
        if let Some(hide_fn) = api.gtk_widget_hide {
            hide_fn(topbar_box);
        }
        if let Some(no_show) = api.gtk_widget_set_no_show_all {
            no_show(topbar_box, 1);
        }

        box_pack_start(shell_vbox, topbar_box, 0, 0, 0);
        box_pack_start(shell_vbox, root_box, 1, 1, 0);
        (api.gtk_container_add)(window, shell_vbox);

        let handles = ChromeHandles {
            css_provider,
            window,
            headerbar: hb,
            viewport_stage,
            content_box,
            viewport_paned,
            devtools_pane_box,
            devtools_anim_stage,
            nav_overlay,
            sidebar_hotedge,
            sidebar_stage,
            sidebar_revealer,
            sidebar_event_box,
            sidebar,
            sidebar_home_btn,
            sidebar_new_tab_btn,
            sidebar_bm_action_btn,
            sidebar_find_btn,
            sidebar_pin_btn,
            sidebar_status_pills,
            sidebar_settings_btn: settings_btn,
            sidebar_tabs_pane,
            sidebar_ws_bar,
            sidebar_ws_create_bar,
            sidebar_ws_create_entry,
            sidebar_essentials_box,
            sidebar_tabs_box,
            sidebar_history_btn,
            site_settings_btn,
            top_site_settings_btn,
            site_perm_bar,
            site_perm_host_label,
            site_perm_bm_btn,
            site_perm_pin_btn,
            site_perm_zoom_label,
            site_perm_btns,
            sidebar_bm_pane,
            sidebar_bm_add_btn,
            sidebar_bm_new_folder_btn,
            sidebar_bm_close_btn,
            sidebar_bm_search,
            sidebar_bm_tree_box,
            sidebar_bm_folder_bar,
            sidebar_bm_folder_entry,
            sidebar_bm_folder_ok_btn,
            topbar_page_btn: ptr::null_mut(),
            back_btn,
            forward_btn,
            reload_btn,
            new_tab_btn: ptr::null_mut(),
            shield_btn,
            zoom_pill_btn,
            reader_btn,
            screenshot_btn,
            compact_btn: ptr::null_mut(),
            devtools_btn: ptr::null_mut(),
            takeover_btn,
            win_min_btn: min_btn,
            win_max_btn: max_btn,
            win_close_btn: close_btn,
            title_label: ptr::null_mut(),
            url_entry,
            url_completion_store,
            bookmark_btn: ptr::null_mut(),
            download_pill,
            shield_bar,
            shield_label,
            shield_site_btn,
            shield_level_btn,
            shield_cookie_btn,
            shield_clean_btn,
            palette_bar,
            glance_bar,
            glance_label,
            glance_view_box,
            find_bar,
            find_entry,
            vault_bar: vbar,
            vault_label,
            topbar_box,
            top_tabs_box,
            top_url_entry,
            top_shield_btn,
            top_bookmark_btn: ptr::null_mut(),
            top_back_btn,
            top_forward_btn,
            top_reload_btn,
            top_home_btn,
            top_new_tab_btn,
            top_bookmarks_btn,
            top_palette_btn,
            top_reader_btn,
            top_screenshot_btn,
            top_devtools_btn,
            top_takeover_btn,
            top_settings_btn,
            top_win_min_btn,
            top_win_max_btn,
            top_win_close_btn,
        };
        apply_chrome_icons(api, &handles, theme, icon_pack_id, false, false, false);
        handles
    }
}

struct PopoverActionCtx {
    api: WebKitApi,
    popover: *mut c_void,
    on_action: fn(&'static str),
    action: &'static str,
}

extern "C" fn on_popover_item_clicked(_btn: *mut c_void, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const PopoverActionCtx) };
    if let Some(popdown) = ctx.api.gtk_popover_popdown
        && !ctx.popover.is_null()
    {
        unsafe { popdown(ctx.popover) };
    }
    (ctx.on_action)(ctx.action);
}

extern "C" fn drop_popover_action_ctx(user_data: *mut c_void, _closure: *mut c_void) {
    if !user_data.is_null() {
        let _ = unsafe { Box::from_raw(user_data as *mut PopoverActionCtx) };
    }
}

extern "C" fn on_popover_closed(popover: *mut c_void, user_data: *mut c_void) {
    if !popover.is_null() && !user_data.is_null() {
        let api = unsafe { Box::from_raw(user_data as *mut WebKitApi) };
        unsafe { (api.gtk_widget_destroy)(popover) };
    }
}

/// Opens a sleek 60/30/10 native GTK3 Screenshot Popover above the sidebar camera button
/// offering Visible Page, Full Page (Auto-Scroll Reveal), and Full Page (Fast Snapshot).
pub fn show_screenshot_popover(
    api: &WebKitApi,
    anchor: *mut c_void,
    on_action: fn(&'static str),
) {
    let (Some(pop_new), Some(pop_popup), Some(box_new), Some(box_pack), Some(btn_new)) = (
        api.gtk_popover_new,
        api.gtk_popover_popup,
        api.gtk_box_new,
        api.gtk_box_pack_start,
        api.gtk_button_new_with_label,
    ) else {
        on_action("screenshot_visible");
        return;
    };
    if anchor.is_null() {
        on_action("screenshot_visible");
        return;
    }
    unsafe {
        let pop = pop_new(anchor);
        if pop.is_null() {
            on_action("screenshot_visible");
            return;
        }
        if let Some(set_pos) = api.gtk_popover_set_position {
            set_pos(pop, 2); // GTK_POS_TOP
        }
        let vbox = box_new(GTK_ORIENTATION_VERTICAL, 2);
        let sig_clicked = WebKitApi::cstring("clicked");
        for mode in ZBROWSER_SCREENSHOT_MODES {
            let text = match mode.shortcut.is_empty() {
                true => mode.label.to_string(),
                false => format!("{}   ({})", mode.label, mode.shortcut),
            };
            let c_lbl = WebKitApi::cstring(&text);
            let btn = btn_new(c_lbl.as_ptr());
            set_widget_name(api, btn, "zenko-popover-item");
            set_tooltip(api, btn, mode.subtitle);
            if let Some(set_ha) = api.gtk_widget_set_halign {
                set_ha(btn, GTK_ALIGN_START);
            }
            let ctx = Box::new(PopoverActionCtx {
                api: *api,
                popover: pop,
                on_action,
                action: mode.action,
            });
            (api.g_signal_connect_data)(
                btn,
                sig_clicked.as_ptr(),
                on_popover_item_clicked as *const c_void,
                Box::into_raw(ctx) as *mut c_void,
                drop_popover_action_ctx as *const c_void,
                0,
            );
            box_pack(vbox, btn, 0, 0, 0);
        }
        (api.gtk_container_add)(pop, vbox);
        (api.gtk_widget_show_all)(vbox);
        let sig_closed = WebKitApi::cstring("closed");
        (api.g_signal_connect_data)(
            pop,
            sig_closed.as_ptr(),
            on_popover_closed as *const c_void,
            Box::into_raw(Box::new(*api)) as *mut c_void,
            ptr::null(),
            0,
        );
        pop_popup(pop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gtk_css_inherits_zenko_theme_colors_and_sanitizes_input() {
        let mut theme = BrowserThemeColors::default();
        theme.bg = "#101216".into();
        theme.accent = "#ea5829".into();
        let css = build_zenko_gtk_css(&theme);
        assert!(css.contains("headerbar#zenko-topbar"));
        assert!(css.contains("box#zenko-sidebar-top"));
        assert!(css.contains("box#zenko-sidebar-utility"));
        assert!(css.contains("box#zenko-sidebar-status-pills"));
        assert!(css.contains("entry#zenko-url-bar"));
        assert!(css.contains("box#zenko-url-group"));
        assert!(css.contains("box#zenko-viewport-frame"));
        assert!(css.contains("border-radius: 12px;"));
        assert!(css.contains("box#zenko-sidebar"));
        assert!(css.contains("webkitwebview,"));
        assert!(css.contains("layout#zenko-sidebar-stage,"));
        assert!(css.contains("layout#zenko-devtools-anim-stage"));
        assert!(css.contains("paned#zenko-paned,"));
        assert!(css.contains("eventbox#zenko-sidebar-box"));
        assert!(css.contains("eventbox#zenko-sidebar-hotedge"));
        assert!(!css.contains("button#zenko-page-pill"));
        assert!(css.contains("box#zenko-devtools-pane"));
        assert!(css.contains("image#zenko-tab-favicon"));
        assert!(css.contains("box#zenko-essentials-grid"));
        assert!(css.contains("box#zenko-workspaces-bar"));
        assert!(css.contains("button#zenko-site-settings"));
        assert!(css.contains("button#zenko-tab-more"));
        assert!(css.contains("eventbox#zenko-glance-backdrop"));
        assert!(css.contains("box#zenko-site-perm-bar"));
        assert!(!css.contains("box#zenko-split-pane"));
        let custom_css = build_zenko_gtk_css_full(
            &theme,
            "apple_sf",
            None,
            &ShellBackgroundConfig::default(),
            None,
            &ChromeSearchBarConfig {
                style: "pill".into(),
                density: "compact".into(),
                show_shield: true,
                show_protocol: false,
            },
            &ChromeTabsConfig {
                style: "card".into(),
                density: "spacious".into(),
                pinned_columns: 4,
                close_on_hover: false,
                show_audio_badge: true,
            },
        );
        assert!(custom_css.contains("min-height: 31px;"));
        assert!(custom_css.contains("min-height: 38px;"));
        assert!(css.contains("entry#zenko-bm-search"));
        assert!(css.contains("box#zenko-bm-folder-row"));
        assert!(css.contains("button#zenko-sidebar-settings"));
        assert!(!css.contains("button#zenko-sidebar-bm"));
        assert!(css.contains("button#zenko-devtools-active"));
        assert!(css.contains("togglebutton#zenko-takeover:checked"));
        assert!(css.contains("cubic-bezier(0.22, 1, 0.36, 1)"));
        assert!(css.contains("tooltip.background"));
        assert!(css.contains(".context-menu menuitem"));
        assert!(css.contains("scrollbar.vertical slider"));
        assert!(css.contains("background-color: #101216;"));
        assert!(css.contains("#ea5829"));
        assert!(css.contains("font-family:"));
        let mono_css = build_zenko_gtk_css_with_font(&theme, "openmono");
        assert!(mono_css.contains("OpenMono Nerd"));
        assert!(css.contains("button#zenko-win-close:hover"));

        // Verify pure animation easing curves stay bounded and monotonic
        assert!((ease_out_cubic(0.0) - 0.0).abs() < 1e-9);
        assert!((ease_out_cubic(1.0) - 1.0).abs() < 1e-9);
        assert!(ease_out_cubic(0.5) > 0.8);
        assert!((ease_in_out_cubic(0.0) - 0.0).abs() < 1e-9);
        assert!((ease_in_out_cubic(0.5) - 0.5).abs() < 1e-9);
        assert!((ease_in_out_cubic(1.0) - 1.0).abs() < 1e-9);
        assert_eq!(compute_devtools_pane_size(1000.0, 0.58), 420);
        assert_eq!(compute_devtools_pane_size(1000.0, 0.99), 160);
        assert_eq!(compute_devtools_pane_size(300.0, 0.22), 140);

        let wk_scroll = build_webkit_scrollbar_user_css(&theme);
        assert!(wk_scroll.contains("::-webkit-scrollbar-thumb"));
        assert!(wk_scroll.contains("max-height:"));
        assert!(wk_scroll.contains("#ea5829"));
        assert_eq!(make_clean_tab_title("", "https://www.youtube.com/watch?v=1"), "www.youtube.com");
        assert_eq!(make_clean_tab_title("YouTube", "https://www.youtube.com"), "YouTube");
        assert_eq!(
            normalize_human_url_input("github.com/aswin402/zenko").as_deref(),
            Some("https://github.com/aswin402/zenko")
        );
        assert_eq!(
            normalize_human_url_input("localhost:3000/chat").as_deref(),
            Some("http://localhost:3000/chat")
        );
        assert_eq!(
            normalize_human_url_input("rust async runtime").as_deref(),
            Some("https://duckduckgo.com/?q=rust+async+runtime")
        );
        assert_eq!(
            normalize_human_url_input_with_engine("rust async", "brave").as_deref(),
            Some("https://search.brave.com/search?q=rust+async")
        );
        assert_eq!(
            normalize_human_url_input_with_engine("rust async", "startpage").as_deref(),
            Some("https://www.startpage.com/sp/search?query=rust+async")
        );
        assert_eq!(
            normalize_human_url_input("!yt lo-fi beats").as_deref(),
            Some("https://www.youtube.com/results?search_query=lo-fi+beats")
        );
        assert_eq!(
            normalize_human_url_input("zenko !gh").as_deref(),
            Some("https://github.com/search?q=zenko")
        );
        assert_eq!(
            normalize_human_url_input("!rs").as_deref(),
            Some("https://doc.rust-lang.org/std/")
        );
        assert_eq!(
            normalize_human_url_input("zenko://bookmarks").as_deref(),
            Some("zenko://bookmarks")
        );
        assert_eq!(
            normalize_human_url_input("zenko://settings").as_deref(),
            Some("zenko://settings")
        );
        assert!(normalize_human_url_input("   ").is_none());

        let desktop = build_standalone_desktop_entry(
            Path::new("/home/user/.local/bin/zenko-browser"),
            Path::new("/home/user/.local/share/icons/hicolor/256x256/apps/zenko-browser.png"),
        );
        assert!(desktop.contains("Name=Zenko Browser"));
        assert!(desktop.contains("Exec=\"/home/user/.local/bin/zenko-browser\" %U"));
        assert!(desktop.contains("x-scheme-handler/https;"));
        assert!(desktop.contains("[Desktop Action private-window]"));
        assert!(!desktop.contains("NoDisplay=true"));

        let vault_msg = format_vault_prompt_message("github.com", "alice");
        assert!(vault_msg.contains("ChaCha20-Poly1305"));
        assert!(!vault_msg.contains("AES-256"));
    }
}
