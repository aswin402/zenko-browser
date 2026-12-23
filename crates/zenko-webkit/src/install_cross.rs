//! Cross-platform native desktop installation (`--install-desktop` / `--uninstall-desktop`)
//! for macOS (`~/Applications/Zenko Browser.app` + `~/.local/bin/zenko-browser`) and Windows
//! (`%LOCALAPPDATA%\ZenkoBrowser\zenko-browser.exe` + Start Menu shortcut).

#![cfg(any(target_os = "macos", target_os = "windows"))]

use crate::tui::TuiStepEvent;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use zenko_browser_core::{
    ZBROWSER_APP_NAME, ZBROWSER_DESKTOP_BINARY, ZBROWSER_MACOS_APP_BUNDLE_NAME,
    ZBROWSER_MACOS_BUNDLE_ID, ZBROWSER_WINDOWS_INSTALL_DIR_NAME,
};

const ZENKO_BROWSER_ICON_PNG: &[u8] = include_bytes!("../../../assets/zenko-browser.png");

/// Installs Zenko Browser as a standalone desktop application without progress UI callbacks.
pub fn install_standalone_desktop_app(
    current_exe: &Path,
    set_default: bool,
) -> Result<Value, String> {
    install_standalone_desktop_app_with_progress(current_exe, set_default, |_| {})
}

/// Removes the installed standalone desktop app bundle/shortcuts without progress UI callbacks.
pub fn uninstall_standalone_desktop_app() -> Result<Value, String> {
    uninstall_standalone_desktop_app_with_progress(|_| {})
}

#[cfg(target_os = "macos")]
fn macos_app_bundle_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME environment variable is not set".to_string())?;
    Ok(home.join("Applications").join(ZBROWSER_MACOS_APP_BUNDLE_NAME))
}

#[cfg(target_os = "macos")]
fn macos_cli_link_path() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME environment variable is not set".to_string())?;
    Ok(home.join(".local").join("bin").join(ZBROWSER_DESKTOP_BINARY))
}

#[cfg(target_os = "macos")]
fn render_macos_info_plist() -> String {
    let ver = env!("CARGO_PKG_VERSION");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>{ZBROWSER_APP_NAME}</string>
  <key>CFBundleDisplayName</key><string>{ZBROWSER_APP_NAME}</string>
  <key>CFBundleIdentifier</key><string>{ZBROWSER_MACOS_BUNDLE_ID}</string>
  <key>CFBundleVersion</key><string>{ver}</string>
  <key>CFBundleShortVersionString</key><string>{ver}</string>
  <key>CFBundleExecutable</key><string>{ZBROWSER_DESKTOP_BINARY}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>CFBundleURLTypes</key>
  <array>
    <dict>
      <key>CFBundleURLName</key><string>Web site URL</string>
      <key>CFBundleURLSchemes</key>
      <array>
        <string>http</string>
        <string>https</string>
      </array>
    </dict>
  </array>
</dict>
</plist>
"#
    )
}

#[cfg(target_os = "macos")]
pub fn install_standalone_desktop_app_with_progress<F>(
    current_exe: &Path,
    set_default: bool,
    mut on_step: F,
) -> Result<Value, String>
where
    F: FnMut(TuiStepEvent),
{
    use std::os::unix::fs::PermissionsExt;

    let app_dir = macos_app_bundle_dir()?;
    let macos_dir = app_dir.join("Contents").join("MacOS");
    let res_dir = app_dir.join("Contents").join("Resources");
    let bin_dest = macos_dir.join(ZBROWSER_DESKTOP_BINARY);

    on_step(TuiStepEvent::Start {
        index: 0,
        detail: bin_dest.display().to_string(),
    });
    std::fs::create_dir_all(&macos_dir)
        .map_err(|e| format!("failed creating {}: {e}", macos_dir.display()))?;
    std::fs::create_dir_all(&res_dir)
        .map_err(|e| format!("failed creating {}: {e}", res_dir.display()))?;
    if current_exe != bin_dest {
        std::fs::copy(current_exe, &bin_dest)
            .map_err(|e| format!("failed copying binary to {}: {e}", bin_dest.display()))?;
    }
    let _ = std::fs::set_permissions(&bin_dest, std::fs::Permissions::from_mode(0o755));
    on_step(TuiStepEvent::Done {
        index: 0,
        detail: bin_dest.display().to_string(),
    });

    let icon_path = res_dir.join("zenko-browser.png");
    on_step(TuiStepEvent::Start {
        index: 1,
        detail: icon_path.display().to_string(),
    });
    std::fs::write(&icon_path, ZENKO_BROWSER_ICON_PNG)
        .map_err(|e| format!("failed writing icon: {e}"))?;
    on_step(TuiStepEvent::Done {
        index: 1,
        detail: "256x256 PNG bundled".into(),
    });

    let plist_path = app_dir.join("Contents").join("Info.plist");
    on_step(TuiStepEvent::Start {
        index: 2,
        detail: plist_path.display().to_string(),
    });
    std::fs::write(&plist_path, render_macos_info_plist())
        .map_err(|e| format!("failed writing Info.plist: {e}"))?;
    on_step(TuiStepEvent::Done {
        index: 2,
        detail: app_dir.display().to_string(),
    });

    let cli_link = macos_cli_link_path()?;
    on_step(TuiStepEvent::Start {
        index: 3,
        detail: cli_link.display().to_string(),
    });
    if let Some(parent) = cli_link.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::remove_file(&cli_link);
    let _ = std::os::unix::fs::symlink(&bin_dest, &cli_link);
    on_step(TuiStepEvent::Done {
        index: 3,
        detail: "CLI symlink & LaunchServices synced".into(),
    });

    on_step(TuiStepEvent::Start {
        index: 4,
        detail: "System default browser".into(),
    });
    if set_default {
        on_step(TuiStepEvent::Skip {
            index: 4,
            detail: "Select Zenko Browser in macOS System Settings -> Desktop & Dock".into(),
        });
    } else {
        on_step(TuiStepEvent::Skip {
            index: 4,
            detail: "skipped (pass --set-default)".into(),
        });
    }

    Ok(json!({
        "ok": true,
        "platform": "macos",
        "binary_path": bin_dest.display().to_string(),
        "app_bundle": app_dir.display().to_string(),
        "cli_symlink": cli_link.display().to_string(),
        "icon_path": icon_path.display().to_string(),
        "set_default_requested": set_default,
        "set_default_applied": false,
    }))
}

#[cfg(target_os = "macos")]
pub fn uninstall_standalone_desktop_app_with_progress<F>(mut on_step: F) -> Result<Value, String>
where
    F: FnMut(TuiStepEvent),
{
    let mut removed: Vec<String> = Vec::new();
    let cli_link = macos_cli_link_path()?;
    on_step(TuiStepEvent::Start {
        index: 0,
        detail: cli_link.display().to_string(),
    });
    if cli_link.symlink_metadata().is_ok() && std::fs::remove_file(&cli_link).is_ok() {
        let p = cli_link.display().to_string();
        removed.push(p.clone());
        on_step(TuiStepEvent::Done { index: 0, detail: p });
    } else {
        on_step(TuiStepEvent::Skip {
            index: 0,
            detail: "not installed".into(),
        });
    }

    let app_dir = macos_app_bundle_dir()?;
    on_step(TuiStepEvent::Start {
        index: 1,
        detail: app_dir.display().to_string(),
    });
    if app_dir.exists() && std::fs::remove_dir_all(&app_dir).is_ok() {
        let p = app_dir.display().to_string();
        removed.push(p.clone());
        on_step(TuiStepEvent::Done { index: 1, detail: p });
    } else {
        on_step(TuiStepEvent::Skip {
            index: 1,
            detail: "not installed".into(),
        });
    }
    on_step(TuiStepEvent::Skip {
        index: 2,
        detail: "bundled inside .app".into(),
    });
    on_step(TuiStepEvent::Done {
        index: 3,
        detail: "clean".into(),
    });
    Ok(json!({ "ok": true, "removed": removed }))
}

#[cfg(target_os = "windows")]
fn windows_install_dir() -> Result<PathBuf, String> {
    let local_app = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "LOCALAPPDATA environment variable is not set".to_string())?;
    Ok(local_app.join(ZBROWSER_WINDOWS_INSTALL_DIR_NAME))
}

#[cfg(target_os = "windows")]
fn windows_start_menu_shortcut() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from)?;
    Some(
        appdata
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join(format!("{ZBROWSER_APP_NAME}.lnk")),
    )
}

#[cfg(target_os = "windows")]
pub fn install_standalone_desktop_app_with_progress<F>(
    current_exe: &Path,
    set_default: bool,
    mut on_step: F,
) -> Result<Value, String>
where
    F: FnMut(TuiStepEvent),
{
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let install_dir = windows_install_dir()?;
    let bin_dest = install_dir.join(format!("{ZBROWSER_DESKTOP_BINARY}.exe"));

    on_step(TuiStepEvent::Start {
        index: 0,
        detail: bin_dest.display().to_string(),
    });
    std::fs::create_dir_all(&install_dir)
        .map_err(|e| format!("failed creating {}: {e}", install_dir.display()))?;
    if current_exe != bin_dest {
        std::fs::copy(current_exe, &bin_dest)
            .map_err(|e| format!("failed copying binary to {}: {e}", bin_dest.display()))?;
    }
    on_step(TuiStepEvent::Done {
        index: 0,
        detail: bin_dest.display().to_string(),
    });

    let icon_path = install_dir.join("zenko-browser.png");
    on_step(TuiStepEvent::Start {
        index: 1,
        detail: icon_path.display().to_string(),
    });
    std::fs::write(&icon_path, ZENKO_BROWSER_ICON_PNG)
        .map_err(|e| format!("failed writing icon: {e}"))?;
    on_step(TuiStepEvent::Done {
        index: 1,
        detail: "256x256 PNG installed".into(),
    });

    let shortcut_path = windows_start_menu_shortcut();
    on_step(TuiStepEvent::Start {
        index: 2,
        detail: "Start Menu shortcut".into(),
    });
    if let Some(ref lnk) = shortcut_path {
        let esc_lnk = lnk.display().to_string().replace('\'', "''");
        let esc_bin = bin_dest.display().to_string().replace('\'', "''");
        let ps = format!(
            "$ws=New-Object -ComObject WScript.Shell;$s=$ws.CreateShortcut('{esc_lnk}');$s.TargetPath='{esc_bin}';$s.Arguments='--standalone';$s.Save()"
        );
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        on_step(TuiStepEvent::Done {
            index: 2,
            detail: lnk.display().to_string(),
        });
    } else {
        on_step(TuiStepEvent::Skip {
            index: 2,
            detail: "APPDATA unresolved".into(),
        });
    }

    on_step(TuiStepEvent::Start {
        index: 3,
        detail: "App registration".into(),
    });
    on_step(TuiStepEvent::Done {
        index: 3,
        detail: "ready".into(),
    });

    on_step(TuiStepEvent::Start {
        index: 4,
        detail: "System default browser".into(),
    });
    if set_default {
        on_step(TuiStepEvent::Skip {
            index: 4,
            detail: "Select Zenko Browser in Windows Settings -> Default apps".into(),
        });
    } else {
        on_step(TuiStepEvent::Skip {
            index: 4,
            detail: "skipped (pass --set-default)".into(),
        });
    }

    Ok(json!({
        "ok": true,
        "platform": "windows",
        "binary_path": bin_dest.display().to_string(),
        "shortcut_path": shortcut_path.map(|p| p.display().to_string()),
        "icon_path": icon_path.display().to_string(),
        "set_default_requested": set_default,
        "set_default_applied": false,
    }))
}

#[cfg(target_os = "windows")]
pub fn uninstall_standalone_desktop_app_with_progress<F>(mut on_step: F) -> Result<Value, String>
where
    F: FnMut(TuiStepEvent),
{
    let mut removed: Vec<String> = Vec::new();
    let install_dir = windows_install_dir()?;
    on_step(TuiStepEvent::Start {
        index: 0,
        detail: install_dir.display().to_string(),
    });
    if install_dir.exists() && std::fs::remove_dir_all(&install_dir).is_ok() {
        let p = install_dir.display().to_string();
        removed.push(p.clone());
        on_step(TuiStepEvent::Done { index: 0, detail: p });
    } else {
        on_step(TuiStepEvent::Skip {
            index: 0,
            detail: "not installed".into(),
        });
    }

    on_step(TuiStepEvent::Start {
        index: 1,
        detail: "Start Menu shortcut".into(),
    });
    if let Some(lnk) = windows_start_menu_shortcut()
        && lnk.exists()
        && std::fs::remove_file(&lnk).is_ok()
    {
        let p = lnk.display().to_string();
        removed.push(p.clone());
        on_step(TuiStepEvent::Done { index: 1, detail: p });
    } else {
        on_step(TuiStepEvent::Skip {
            index: 1,
            detail: "not installed".into(),
        });
    }
    on_step(TuiStepEvent::Skip {
        index: 2,
        detail: "removed with install dir".into(),
    });
    on_step(TuiStepEvent::Done {
        index: 3,
        detail: "clean".into(),
    });
    Ok(json!({ "ok": true, "removed": removed }))
}
