//! `zenko-webkit` / `zenko-browser` — Ultra-light native Linux WebKit2GTK-4.1 browser engine.
//!
//! Supports two first-class modes behind one compact native binary:
//! 1. **Standalone Desktop Browser (`zenko-browser`, or `zenko-webkit --standalone`)**:
//!    Launches immediately into a persistent 60/30/10 GTK3 window with `zenko://home`,
//!    bookmarks, frecency history, encrypted `SecretVault` login bar, `!bang` shortcuts,
//!    single-instance URL forwarding, and an owner-only UNIX domain socket (`zenko-browser.sock`)
//!    so Zenko Agent can attach live without opening a duplicate window.
//! 2. **Sidecar RPC Mode (`zenko-webkit`, default for agent automation)**:
//!    Speaks framed 1-line NDJSON over stdin/stdout (zero open TCP ports), hibernating cleanly
//!    to `0 MB` RAM when idle.

#[cfg(target_os = "linux")]
pub mod cairo_icons;
#[cfg(target_os = "linux")]
pub mod chrome;
#[cfg(target_os = "linux")]
mod content_filter;
#[cfg(target_os = "linux")]
mod cookies;
#[cfg(target_os = "linux")]
pub mod engine;
#[cfg(target_os = "linux")]
pub mod features;
#[cfg(target_os = "linux")]
pub mod ffi;
#[cfg(target_os = "linux")]
mod input;

pub mod customize;
pub mod home_feeds;
pub mod ipc;

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub mod engine_cross;
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub mod install_cross;

pub use zenko_ui::{
    devtools, history_graph, icons, internal_pages, palette, palette_ranker, protocol, reader,
    sidebar_shell, start_page, tui,
};

use std::path::PathBuf;
use zenko_browser_core::{
    AgentAccessPolicy, BrowserThemeColors, BrowserVault, BROWSER_HUB_SUBDIR_DOWNLOADS,
    EnvSecretKind, KeyringBackendKind, OsKeyringStore, SavedLoginMeta, StandaloneBrowserSettings,
    UriMatchMode,
    VaultCredentialPolicy, ZBROWSER_APP_NAME, ZBROWSER_DEFAULT_PROFILE,
    ZBROWSER_DEFAULT_SEARCH_ENGINE, ZBROWSER_DEFAULT_VIEWPORT_HEIGHT,
    ZBROWSER_DEFAULT_VIEWPORT_WIDTH, ZBROWSER_INSTALL_STEPS, ZBROWSER_IPC_SOCKET_NAME,
    ZBROWSER_PROFILES_DIR_NAME, ZBROWSER_SAVED_LOGINS_FILENAME, ZBROWSER_UNINSTALL_STEPS,
    ZBROWSER_VAULT_AUDIT_MAX_ENTRIES, ZBROWSER_VAULT_ENC_FILENAME, ZBROWSER_VAULT_KEY_FILENAME,
    ZBROWSER_VAULT_LOGIN_KEY_PREFIX, ZBROWSER_WEBKIT_GUI_ENV,
    ZBROWSER_WEBKIT_RESPECT_HOST_DPI_ENV, canonical_origin, current_utc_rfc3339,
    delete_agent_env_handle, harden_process_memory, list_agent_env_handles,
    list_agent_env_manifest, load_vault_audit_log, parse_bitwarden_json_export,
    parse_password_csv_export, save_vault_credential_policy, upsert_agent_env_handle,
    vault_totp_key_for_login, verify_vault_audit_chain, write_owner_only_atomic,
};

/// Applies declarative desktop GUI WebKit/GStreamer runtime defaults before GTK/WebKit initializes,
/// strictly honoring any explicit overrides already present in the user's environment.
#[cfg(target_os = "linux")]
fn apply_desktop_webkit_env_defaults(gui: bool) {
    if !gui {
        return;
    }
    let respect_host_dpi = std::env::var(ZBROWSER_WEBKIT_RESPECT_HOST_DPI_ENV)
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    for &(key, val) in ZBROWSER_WEBKIT_GUI_ENV {
        if respect_host_dpi && matches!(key, "GDK_SCALE" | "GDK_DPI_SCALE") {
            continue;
        }
        if std::env::var_os(key).is_none() {
            // SAFETY: invoked at process startup on the main thread before spawning any threads.
            unsafe { std::env::set_var(key, val) };
        }
    }
}

fn print_help(default_standalone: bool) {
    let bin = match default_standalone {
        true => "zenko-browser",
        false => "zenko-webkit",
    };
    println!(
        "{ZBROWSER_APP_NAME} v{} — Ultra-light native cross-platform browser powered by Zenko\n\n\
USAGE:\n  {bin} [OPTIONS] [URL ...]\n  {bin} customize [--json '<json>' | --file <path> | status | image-import <src> | widget-list | ...]\n  {bin} env <manifest|list|set|delete|status|audit|enable-keyring|import-bitwarden|import-csv> [OPTIONS]\n  {bin} audit <redirects|json|a11y|seo|tech|canvas> [OPTIONS]\n\n\
OPTIONS:\n  \
  --standalone            Launch as standalone desktop browser (default for zenko-browser)\n  \
  --rpc                   Launch in stdin/stdout NDJSON sidecar mode (default for zenko-webkit)\n  \
  --private               Open an ephemeral private window (no saved cookies/history/IPC)\n  \
  --new-window            Open a new window instead of forwarding URLs to a running instance\n  \
  --mode <gui|headless>   Display mode override\n  \
  --profile-dir <path>    Browser profile directory\n  \
  --data-dir <path>       Zenko data directory (vault, bookmarks, history, IPC socket)\n  \
  --downloads-dir <path>  Downloads directory\n  \
  --socket <path>         Override owner-only IPC socket / metadata path\n  \
  --no-ipc                Disable IPC listener\n  \
  --search-engine <id>    Search engine id (duckduckgo, brave, startpage, qwant, ...)\n  \
  --install-desktop       Install standalone desktop app (Linux XDG, macOS .app, Windows Start Menu)\n  \
  --set-default           With --install-desktop, also register as system default browser\n  \
  --uninstall-desktop     Remove desktop entry, icon, and installed binary\n  \
  --json                  Print raw JSON output for install/uninstall (disables TUI animation)\n  \
  --check                 Verify native WebView runtime (WebKit2GTK / WKWebView / WebView2) and exit\n  \
  -V, --version           Print version\n  \
  -h, --help              Show this help",
        env!("CARGO_PKG_VERSION")
    );
}

fn run_customize_cli(raw_args: &[String]) -> i32 {
    let mut data_dir: Option<PathBuf> = None;
    let mut socket_override: Option<PathBuf> = None;
    let mut json_raw: Option<String> = None;
    let mut json_file: Option<PathBuf> = None;
    let mut target: Option<String> = None;
    let mut scope: Option<String> = None;
    let mut dim: Option<u64> = None;
    let mut blur: Option<u64> = None;
    let mut positionals: Vec<String> = Vec::new();

    let mut i = 0usize;
    while i < raw_args.len() {
        match raw_args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "zenko-browser customize — Live AI & CLI customization interface\n\n\
USAGE:\n  \
  zenko-browser customize --json '{{\"op\":\"status\"}}'\n  \
  zenko-browser customize --file <payload.json>\n  \
  zenko-browser customize status\n  \
  zenko-browser customize image-import <path-or-url> [--target home|shell|both] [--dim 45] [--blur 0]\n  \
  zenko-browser customize widget-list | bg-list | font-list | icon-pack-list\n  \
  zenko-browser customize widget-delete <id> | bg-delete <id> | font-delete <id> | icon-pack-delete <id>\n  \
  zenko-browser customize reset [--scope home|shell_bg|theme|all]\n\n\
OPTIONS:\n  \
  --data-dir <path>   Override Zenko data directory\n  \
  --socket <path>     Override live IPC socket path"
                );
                return 0;
            }
            "--data-dir" => {
                if let Some(v) = raw_args.get(i + 1) {
                    data_dir = Some(PathBuf::from(v));
                    i += 1;
                }
            }
            "--socket" => {
                if let Some(v) = raw_args.get(i + 1) {
                    socket_override = Some(PathBuf::from(v));
                    i += 1;
                }
            }
            "--json" => {
                if let Some(v) = raw_args.get(i + 1) {
                    json_raw = Some(v.clone());
                    i += 1;
                }
            }
            "--file" => {
                if let Some(v) = raw_args.get(i + 1) {
                    json_file = Some(PathBuf::from(v));
                    i += 1;
                }
            }
            "--target" => {
                if let Some(v) = raw_args.get(i + 1) {
                    target = Some(v.clone());
                    i += 1;
                }
            }
            "--scope" => {
                if let Some(v) = raw_args.get(i + 1) {
                    scope = Some(v.clone());
                    i += 1;
                }
            }
            "--dim" => {
                if let Some(v) = raw_args.get(i + 1) {
                    dim = v.parse::<u64>().ok();
                    i += 1;
                }
            }
            "--blur" => {
                if let Some(v) = raw_args.get(i + 1) {
                    blur = v.parse::<u64>().ok();
                    i += 1;
                }
            }
            other => positionals.push(other.to_string()),
        }
        i += 1;
    }

    let payload: serde_json::Value = if let Some(raw) = json_raw {
        match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("{}", serde_json::json!({ "ok": false, "error": format!("invalid --json: {e}") }));
                return 1;
            }
        }
    } else if let Some(path) = json_file {
        match std::fs::read_to_string(&path).and_then(|s| {
            serde_json::from_str(&s)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
        }) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("{}", serde_json::json!({ "ok": false, "error": format!("invalid --file: {e}") }));
                return 1;
            }
        }
    } else {
        let sub = positionals.first().map(String::as_str).unwrap_or("status");
        match sub {
            "status" | "get" => serde_json::json!({ "op": "status" }),
            "widget-list" => serde_json::json!({ "op": "widget_list" }),
            "bg-list" | "background-list" => serde_json::json!({ "op": "background_list" }),
            "font-list" => serde_json::json!({ "op": "font_list" }),
            "icon-pack-list" => serde_json::json!({ "op": "icon_pack_list" }),
            "widget-delete" => serde_json::json!({
                "op": "widget_delete",
                "id": positionals.get(1).cloned().unwrap_or_default(),
            }),
            "bg-delete" | "background-delete" => serde_json::json!({
                "op": "background_delete",
                "id": positionals.get(1).cloned().unwrap_or_default(),
            }),
            "font-delete" => serde_json::json!({
                "op": "font_delete",
                "id": positionals.get(1).cloned().unwrap_or_default(),
            }),
            "icon-pack-delete" => serde_json::json!({
                "op": "icon_pack_delete",
                "id": positionals.get(1).cloned().unwrap_or_default(),
            }),
            "image-import" => {
                let mut obj = serde_json::json!({
                    "op": "image_import",
                    "source": positionals.get(1).cloned().unwrap_or_default(),
                    "target": target.unwrap_or_else(|| "home".to_string()),
                });
                if let Some(d) = dim {
                    obj["dim"] = serde_json::json!(d);
                }
                if let Some(b) = blur {
                    obj["blur"] = serde_json::json!(b);
                }
                obj
            }
            "reset" => serde_json::json!({
                "op": "reset",
                "scope": scope.unwrap_or_else(|| "all".to_string()),
            }),
            other => {
                eprintln!(
                    "{}",
                    serde_json::json!({
                        "ok": false,
                        "error": format!("unknown customize subcommand `{other}` (use --json or --help)")
                    })
                );
                return 1;
            }
        }
    };

    let zcfg = StandaloneBrowserSettings::load_or_default(
        &StandaloneBrowserSettings::default_config_path(),
    );
    let default_data_dir = zcfg.resolved_data_dir();
    let resolved_data_dir = data_dir.unwrap_or_else(|| default_data_dir.clone());
    let cfg_path = if resolved_data_dir == default_data_dir {
        StandaloneBrowserSettings::default_config_path()
    } else {
        resolved_data_dir.join("zenko.toml")
    };
    let sock_path = socket_override
        .unwrap_or_else(|| resolved_data_dir.join(ZBROWSER_IPC_SOCKET_NAME));

    // Try live IPC first so any running standalone desktop window updates instantaneously.
    if let Ok(Some(reply)) = ipc::try_send_rpc_to_existing_instance(&sock_path, "customize", &payload) {
        if let Some(err) = reply.get("error").and_then(serde_json::Value::as_str) {
            eprintln!("{}", serde_json::json!({ "ok": false, "live": true, "error": err }));
            return 1;
        }
        let mut out = reply
            .get("result")
            .cloned()
            .unwrap_or(reply);
        if let Some(map) = out.as_object_mut() {
            map.insert("live".into(), serde_json::json!(true));
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&out).unwrap_or_else(|_| "{}".into())
        );
        return 0;
    }

    // No live desktop instance listening — apply directly to data_dir + zenko.toml.
    match customize::execute_customize_op(&resolved_data_dir, &cfg_path, &payload) {
        Ok(effect) => {
            let mut out = effect.response;
            if let Some(map) = out.as_object_mut() {
                map.insert("live".into(), serde_json::json!(false));
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&out).unwrap_or_else(|_| "{}".into())
            );
            0
        }
        Err(err) => {
            eprintln!("{}", serde_json::json!({ "ok": false, "live": false, "error": err }));
            1
        }
    }
}

fn run_env_cli(raw_args: &[String]) -> i32 {
    let mut data_dir: Option<PathBuf> = None;
    let mut kind_str = "password".to_string();
    let mut policy_str = "autonomous_blind".to_string();
    let mut match_str = "base_domain".to_string();
    let mut domains_raw = String::new();
    let mut value_arg: Option<String> = None;
    let mut value_stdin = false;
    let mut notes = String::new();
    let mut mask_shots = true;
    let mut limit: usize = 30;
    let mut pos: Vec<String> = Vec::new();

    let mut i = 0usize;
    while i < raw_args.len() {
        match raw_args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "zenko-browser env — Autonomous Zero-Exposure Credential & Env Handle CLI\n\n\
SUBCOMMANDS:\n  \
  manifest                           Print AI-safe non-secret {{env:ALIAS}} manifest\n  \
  list                               List all env handles (non-secret metadata)\n  \
  set <ALIAS> --domains <d1,d2> (--value <v> | --value-stdin) [--kind password|email|username|totp|api_key|phone|address|custom] [--policy autonomous_blind|human_only] [--match base_domain|host|starts_with|exact] [--notes <txt>]\n  \
  delete <ALIAS>                     Remove env handle and encrypted value\n  \
  status                             Show Vault Shield / Keyring / Argon2id / mlock status\n  \
  audit [--limit N]                  Show tamper-evident SHA-256 audit log & integrity\n  \
  enable-keyring                     Move vault.key into OS Keyring & zero-wipe disk key\n  \
  import-bitwarden <file.json>       Import Bitwarden JSON export into Vault (Human-Only)\n  \
  import-csv <file.csv>              Import KeePassXC/Chrome/Firefox CSV into Vault (Human-Only)"
                );
                return 0;
            }
            "--data-dir" if i + 1 < raw_args.len() => {
                data_dir = Some(PathBuf::from(&raw_args[i + 1]));
                i += 2;
            }
            "--kind" if i + 1 < raw_args.len() => {
                kind_str = raw_args[i + 1].clone();
                i += 2;
            }
            "--policy" if i + 1 < raw_args.len() => {
                policy_str = raw_args[i + 1].clone();
                i += 2;
            }
            "--match" if i + 1 < raw_args.len() => {
                match_str = raw_args[i + 1].clone();
                i += 2;
            }
            "--domains" if i + 1 < raw_args.len() => {
                domains_raw = raw_args[i + 1].clone();
                i += 2;
            }
            "--value" if i + 1 < raw_args.len() => {
                value_arg = Some(raw_args[i + 1].clone());
                i += 2;
            }
            "--value-stdin" => {
                value_stdin = true;
                i += 1;
            }
            "--notes" if i + 1 < raw_args.len() => {
                notes = raw_args[i + 1].clone();
                i += 2;
            }
            "--no-mask-screenshots" => {
                mask_shots = false;
                i += 1;
            }
            "--limit" if i + 1 < raw_args.len() => {
                limit = raw_args[i + 1].parse::<usize>().unwrap_or(30).clamp(1, 500);
                i += 2;
            }
            other => {
                pos.push(other.to_string());
                i += 1;
            }
        }
    }

    let resolved_data_dir = data_dir.unwrap_or_else(|| {
        StandaloneBrowserSettings::default_config_path()
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(".zenko"))
    });
    let vault = BrowserVault::open(
        resolved_data_dir.join(ZBROWSER_VAULT_ENC_FILENAME),
        resolved_data_dir.join(ZBROWSER_VAULT_KEY_FILENAME),
    );
    let sub = pos.first().map(String::as_str).unwrap_or("manifest");
    match sub {
        "manifest" => {
            let items = list_agent_env_manifest(&vault, true);
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "ok": true,
                    "count": items.len(),
                    "handles": items,
                }))
                .unwrap_or_else(|_| "{}".into())
            );
            0
        }
        "list" => {
            let items = list_agent_env_handles(&vault);
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "ok": true,
                    "count": items.len(),
                    "handles": items,
                }))
                .unwrap_or_else(|_| "{}".into())
            );
            0
        }
        "status" => {
            let h = vault.health_check();
            let probed = OsKeyringStore::probe_backend();
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "ok": true,
                    "vault_health": h,
                    "os_keyring_available": probed != KeyringBackendKind::File0600Fallback,
                    "os_keyring_backend": probed.as_str(),
                }))
                .unwrap_or_else(|_| "{}".into())
            );
            0
        }
        "audit" => {
            let full = load_vault_audit_log(&resolved_data_dir, ZBROWSER_VAULT_AUDIT_MAX_ENTRIES);
            let valid = verify_vault_audit_chain(&full);
            let entries: Vec<_> = full.iter().rev().take(limit).cloned().collect();
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "ok": true,
                    "chain_valid": valid,
                    "total": full.len(),
                    "entries": entries,
                }))
                .unwrap_or_else(|_| "{}".into())
            );
            0
        }
        "enable-keyring" => match vault.enable_os_keyring_protection() {
            Ok(backend) => {
                println!(
                    "{}",
                    serde_json::json!({ "ok": true, "backend": backend.as_str(), "key_file_wiped": true })
                );
                0
            }
            Err(err) => {
                eprintln!("{}", serde_json::json!({ "ok": false, "error": err.to_string() }));
                1
            }
        },
        "set" => {
            let Some(alias) = pos.get(1) else {
                eprintln!("{}", serde_json::json!({ "ok": false, "error": "missing <ALIAS>" }));
                return 1;
            };
            let secret = if value_stdin {
                use std::io::Read;
                let mut buf = String::new();
                let _ = std::io::stdin().read_to_string(&mut buf);
                buf.trim_end_matches(['\r', '\n']).to_string()
            } else {
                value_arg.unwrap_or_default()
            };
            let allowed: Vec<String> = domains_raw
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
            match upsert_agent_env_handle(
                &vault,
                Some(&vault),
                alias,
                &secret,
                EnvSecretKind::parse(&kind_str),
                allowed,
                UriMatchMode::parse(&match_str),
                AgentAccessPolicy::parse(&policy_str),
                true,
                mask_shots,
                None,
                &notes,
            ) {
                Ok(meta) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "ok": true,
                            "handle": format!("{{{{env:{}}}}}", meta.alias),
                            "meta": meta,
                        }))
                        .unwrap_or_else(|_| "{}".into())
                    );
                    0
                }
                Err(err) => {
                    eprintln!("{}", serde_json::json!({ "ok": false, "error": err.to_string() }));
                    1
                }
            }
        }
        "delete" => {
            let Some(alias) = pos.get(1) else {
                eprintln!("{}", serde_json::json!({ "ok": false, "error": "missing <ALIAS>" }));
                return 1;
            };
            match delete_agent_env_handle(&vault, Some(&vault), alias) {
                Ok(removed) => {
                    println!("{}", serde_json::json!({ "ok": true, "removed": removed }));
                    0
                }
                Err(err) => {
                    eprintln!("{}", serde_json::json!({ "ok": false, "error": err.to_string() }));
                    1
                }
            }
        }
        "import-bitwarden" | "import-csv" => {
            let Some(path) = pos.get(1) else {
                eprintln!("{}", serde_json::json!({ "ok": false, "error": "missing import file path" }));
                return 1;
            };
            let raw = match std::fs::read_to_string(path) {
                Ok(s) => s,
                Err(err) => {
                    eprintln!("{}", serde_json::json!({ "ok": false, "error": err.to_string() }));
                    return 1;
                }
            };
            let records = match sub {
                "import-bitwarden" => match parse_bitwarden_json_export(&raw) {
                    Ok(v) => v,
                    Err(err) => {
                        eprintln!("{}", serde_json::json!({ "ok": false, "error": err.to_string() }));
                        return 1;
                    }
                },
                _ => match parse_password_csv_export(&raw) {
                    Ok(v) => v,
                    Err(err) => {
                        eprintln!("{}", serde_json::json!({ "ok": false, "error": err.to_string() }));
                        return 1;
                    }
                },
            };
            let meta_path = resolved_data_dir.join(ZBROWSER_SAVED_LOGINS_FILENAME);
            let mut list: Vec<SavedLoginMeta> = std::fs::read_to_string(&meta_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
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
                if vault.set(&key, &rec.password).is_err() {
                    continue;
                }
                let mut has_totp = false;
                if let Some(ref t) = rec.totp
                    && !t.trim().is_empty()
                    && vault.set(&vault_totp_key_for_login(&id), t.trim()).is_ok()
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
                let _ = save_vault_credential_policy(&vault, &id, &pol);
                list.push(SavedLoginMeta {
                    id,
                    domain: canon.host.clone(),
                    url: canon.origin,
                    username: rec.username,
                    label: rec.label,
                    remember_session: true,
                    updated_at: now.clone(),
                });
                imported += 1;
            }
            if let Ok(bytes) = serde_json::to_vec_pretty(&list) {
                let _ = write_owner_only_atomic(&meta_path, &bytes);
            }
            println!(
                "{}",
                serde_json::json!({ "ok": true, "imported": imported, "policy": "human_only" })
            );
            0
        }
        other => {
            eprintln!("{}", serde_json::json!({ "ok": false, "error": format!("unknown env subcommand `{other}`") }));
            1
        }
    }
}

fn run_focus_cli(args: &[String]) -> i32 {
    let mut data_dir = StandaloneBrowserSettings::default_config_path()
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(".zenko"));
    let mut filtered: Vec<String> = Vec::with_capacity(args.len());
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--data-dir" && i + 1 < args.len() {
            data_dir = PathBuf::from(&args[i + 1]);
            i += 2;
        } else {
            filtered.push(args[i].clone());
            i += 1;
        }
    }
    let sub = filtered.first().map(String::as_str).unwrap_or("status");
    let now = zenko_browser_core::now_unix_secs();
    match sub {
        "status" | "report" => {
            let period = filtered
                .get(1)
                .map(|s| zenko_browser_core::TimePeriod::from_str_lossy(s))
                .unwrap_or(zenko_browser_core::TimePeriod::Today);
            let sort = filtered
                .get(2)
                .map(|s| zenko_browser_core::TimeSortOrder::from_str_lossy(s))
                .unwrap_or(zenko_browser_core::TimeSortOrder::TimeDesc);
            let store = zenko_browser_core::load_time_tracker_store(&data_dir);
            let rep = zenko_browser_core::build_time_report(&store, period, sort, 12, now);
            println!(
                "{}",
                serde_json::to_string_pretty(&rep).unwrap_or_else(|_| "{}".into())
            );
            0
        }
        "start" => {
            let mins = filtered
                .get(1)
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(zenko_browser_core::ZBROWSER_FOCUS_SESSION_DEFAULT_MINS);
            let label = filtered.get(2).map(String::as_str).unwrap_or("Deep Focus");
            match zenko_browser_core::start_focus_session(
                &data_dir,
                mins,
                label,
                Vec::new(),
                "",
                now,
            ) {
                Ok(sess) => {
                    println!("{}", serde_json::json!({ "ok": true, "session": sess }));
                    0
                }
                Err(err) => {
                    eprintln!("{}", serde_json::json!({ "ok": false, "error": err.to_string() }));
                    1
                }
            }
        }
        "stop" => match zenko_browser_core::stop_focus_session(&data_dir) {
            Ok(()) => {
                println!("{}", serde_json::json!({ "ok": true, "stopped": true }));
                0
            }
            Err(err) => {
                eprintln!("{}", serde_json::json!({ "ok": false, "error": err.to_string() }));
                1
            }
        },
        "block" => {
            let Some(dom) = filtered.get(1).map(String::as_str) else {
                eprintln!("{}", serde_json::json!({ "ok": false, "error": "usage: zenko-browser focus block <domain> [daily_limit_mins] [redirect_url]" }));
                return 1;
            };
            let mins = filtered
                .get(2)
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let redir = filtered.get(3).map(String::as_str).unwrap_or("");
            match zenko_browser_core::upsert_focus_block_rule(&data_dir, dom, mins, redir, true) {
                Ok(rule) => {
                    println!("{}", serde_json::json!({ "ok": true, "rule": rule }));
                    0
                }
                Err(err) => {
                    eprintln!("{}", serde_json::json!({ "ok": false, "error": err.to_string() }));
                    1
                }
            }
        }
        "unblock" => {
            let Some(dom) = filtered.get(1).map(String::as_str) else {
                eprintln!("{}", serde_json::json!({ "ok": false, "error": "usage: zenko-browser focus unblock <domain>" }));
                return 1;
            };
            match zenko_browser_core::remove_focus_block_rule(&data_dir, dom) {
                Ok(removed) => {
                    println!("{}", serde_json::json!({ "ok": true, "removed": removed }));
                    0
                }
                Err(err) => {
                    eprintln!("{}", serde_json::json!({ "ok": false, "error": err.to_string() }));
                    1
                }
            }
        }
        "recat" => {
            let (Some(dom), Some(cat_s)) = (filtered.get(1), filtered.get(2)) else {
                eprintln!("{}", serde_json::json!({ "ok": false, "error": "usage: zenko-browser focus recat <domain> <work|dev|learning|social|entertainment|news|shopping|other>" }));
                return 1;
            };
            let cat = zenko_browser_core::SiteCategory::from_str_lossy(cat_s);
            match zenko_browser_core::set_domain_category_override(&data_dir, dom, cat) {
                Ok(norm) => {
                    println!("{}", serde_json::json!({ "ok": true, "domain": norm, "category": cat.as_str() }));
                    0
                }
                Err(err) => {
                    eprintln!("{}", serde_json::json!({ "ok": false, "error": err.to_string() }));
                    1
                }
            }
        }
        "export" => match zenko_browser_core::export_time_tracker_json(&data_dir) {
            Ok(json) => {
                println!("{json}");
                0
            }
            Err(err) => {
                eprintln!("{}", serde_json::json!({ "ok": false, "error": err.to_string() }));
                1
            }
        },
        "clear" => {
            let all = filtered.iter().any(|a| a == "--all");
            match zenko_browser_core::clear_time_tracker_history(&data_dir, all) {
                Ok(()) => {
                    println!("{}", serde_json::json!({ "ok": true, "cleared_rules": all }));
                    0
                }
                Err(err) => {
                    eprintln!("{}", serde_json::json!({ "ok": false, "error": err.to_string() }));
                    1
                }
            }
        }
        other => {
            eprintln!("{}", serde_json::json!({ "ok": false, "error": format!("unknown focus subcommand `{other}`") }));
            1
        }
    }
}

fn run_localcdn_cli(args: &[String]) -> i32 {
    let mut data_dir = StandaloneBrowserSettings::default_config_path()
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(".zenko"));
    let mut filtered: Vec<String> = Vec::with_capacity(args.len());
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--data-dir" && i + 1 < args.len() {
            data_dir = PathBuf::from(&args[i + 1]);
            i += 2;
        } else {
            filtered.push(args[i].clone());
            i += 1;
        }
    }
    let sub = filtered.first().map(String::as_str).unwrap_or("status");
    match sub {
        "status" => {
            let stats = zenko_browser_core::load_local_cdn_stats(&data_dir);
            println!(
                "{}",
                serde_json::to_string_pretty(&stats).unwrap_or_else(|_| "{}".into())
            );
            0
        }
        "prefetch" => {
            let (cached, total) = crate::home_feeds::prefetch_local_cdn_core_pack(&data_dir);
            let stats = zenko_browser_core::load_local_cdn_stats(&data_dir);
            println!(
                "{}",
                serde_json::json!({ "ok": true, "newly_cached": cached, "pack_total": total, "stats": stats })
            );
            0
        }
        "clear" => match zenko_browser_core::clear_local_cdn_cache(&data_dir) {
            Ok((removed, freed)) => {
                println!(
                    "{}",
                    serde_json::json!({ "ok": true, "removed_files": removed, "freed_bytes": freed })
                );
                0
            }
            Err(err) => {
                eprintln!("{}", serde_json::json!({ "ok": false, "error": err.to_string() }));
                1
            }
        },
        other => {
            eprintln!("{}", serde_json::json!({ "ok": false, "error": format!("unknown localcdn subcommand `{other}`") }));
            1
        }
    }
}

fn run_audit_cli(raw_args: &[String]) -> i32 {
    let sub = raw_args.first().map(String::as_str).unwrap_or("--help");
    if matches!(sub, "-h" | "--help" | "help") {
        println!(
            "zenko-browser audit — Native Web Studio CLI (A11y, SEO Pro, Tech v2, Redirect Path, JSON Studio, Canvas)\n\n\
USAGE:\n  \
  zenko-browser audit redirects <url> [--allow-local]\n  \
  zenko-browser audit robots <url> [--allow-local]\n  \
  zenko-browser audit json <file|-> [--path '$.items[*]'] [--ts|--rust|--schema|--csv] [--name Root]\n  \
  zenko-browser audit a11y [--socket <path>]          (queries active desktop tab)\n  \
  zenko-browser audit seo [--socket <path>]           (queries active desktop tab)\n  \
  zenko-browser audit tech [--socket <path>]          (queries active desktop tab)\n  \
  zenko-browser audit canvas <action> [--socket <path>]\n\n\
CANVAS ACTIONS:\n  \
  visbug_toggle | disable_css | outline_headings | outline_blocks | show_ids_classes |\n  \
  image_alt_overlay | highlight_links | fill_dummy_forms | reset_all"
        );
        return 0;
    }

    let mut socket_override: Option<PathBuf> = None;
    let mut allow_local = false;
    let mut jsonpath: Option<String> = None;
    let mut codegen_mode: Option<&'static str> = None;
    let mut root_name = "Root".to_string();
    let mut pos: Vec<String> = Vec::new();

    let mut i = 1usize;
    while i < raw_args.len() {
        match raw_args[i].as_str() {
            "--socket" => {
                if let Some(v) = raw_args.get(i + 1) {
                    socket_override = Some(PathBuf::from(v));
                    i += 1;
                }
            }
            "--allow-local" => allow_local = true,
            "--path" | "--jsonpath" => {
                if let Some(v) = raw_args.get(i + 1) {
                    jsonpath = Some(v.clone());
                    i += 1;
                }
            }
            "--name" => {
                if let Some(v) = raw_args.get(i + 1) {
                    root_name = v.clone();
                    i += 1;
                }
            }
            "--ts" | "--typescript" => codegen_mode = Some("ts"),
            "--rust" | "--rs" => codegen_mode = Some("rust"),
            "--schema" => codegen_mode = Some("schema"),
            "--csv" => codegen_mode = Some("csv"),
            other => pos.push(other.to_string()),
        }
        i += 1;
    }

    match sub {
        "redirects" | "redirect" => {
            let Some(url) = pos.first() else {
                eprintln!("{}", serde_json::json!({ "ok": false, "error": "missing <url>" }));
                return 1;
            };
            let report = home_feeds::trace_redirect_chain_desktop(url, allow_local);
            println!(
                "{}",
                serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".into())
            );
            0
        }
        "robots" => {
            let Some(url) = pos.first() else {
                eprintln!("{}", serde_json::json!({ "ok": false, "error": "missing <url>" }));
                return 1;
            };
            let report = home_feeds::fetch_robots_txt_desktop(url, allow_local);
            println!(
                "{}",
                serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".into())
            );
            0
        }
        "json" => {
            let src = pos.first().map(String::as_str).unwrap_or("-");
            let raw = if src == "-" {
                use std::io::Read;
                let mut buf = String::new();
                match std::io::stdin().read_to_string(&mut buf) {
                    Ok(_) => buf,
                    Err(e) => {
                        eprintln!("{}", serde_json::json!({ "ok": false, "error": e.to_string() }));
                        return 1;
                    }
                }
            } else {
                match std::fs::read_to_string(src) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("{}", serde_json::json!({ "ok": false, "error": e.to_string() }));
                        return 1;
                    }
                }
            };
            let parsed: serde_json::Value = match serde_json::from_str(&raw) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("{}", serde_json::json!({ "ok": false, "error": format!("invalid JSON: {e}") }));
                    return 1;
                }
            };
            match codegen_mode {
                Some("ts") => {
                    print!("{}", zenko_browser_core::generate_typescript_interfaces(&parsed, &root_name));
                    return 0;
                }
                Some("rust") => {
                    print!("{}", zenko_browser_core::generate_rust_serde_structs(&parsed, &root_name));
                    return 0;
                }
                Some("schema") => {
                    let s = zenko_browser_core::generate_json_schema(&parsed);
                    println!("{}", serde_json::to_string_pretty(&s).unwrap_or_else(|_| "{}".into()));
                    return 0;
                }
                Some("csv") => {
                    match zenko_browser_core::flatten_json_table(&parsed, 1000) {
                        Some(tbl) => {
                            print!("{}", zenko_browser_core::json_table_to_csv(&tbl));
                            return 0;
                        }
                        None => {
                            eprintln!("{}", serde_json::json!({ "ok": false, "error": "no array of objects found for CSV export" }));
                            return 1;
                        }
                    }
                }
                _ => {}
            }
            let matches = match jsonpath.as_deref() {
                Some(expr) => match zenko_browser_core::query_jsonpath(&parsed, expr) {
                    Ok(h) => Some(h),
                    Err(e) => {
                        eprintln!("{}", serde_json::json!({ "ok": false, "error": e.to_string() }));
                        return 1;
                    }
                },
                None => None,
            };
            let table = zenko_browser_core::flatten_json_table(&parsed, 200);
            let out = serde_json::json!({
                "ok": true,
                "size_bytes": raw.len(),
                "matches": matches,
                "table_rows": table.as_ref().map(|t| t.rows.len()).unwrap_or(0),
                "table_columns": table.as_ref().map(|t| t.columns.clone()).unwrap_or_default(),
            });
            println!("{}", serde_json::to_string_pretty(&out).unwrap_or_else(|_| "{}".into()));
            0
        }
        "a11y" | "seo" | "tech" | "canvas" => {
            let zcfg = StandaloneBrowserSettings::load_or_default(
                &StandaloneBrowserSettings::default_config_path(),
            );
            let sock_path = socket_override
                .unwrap_or_else(|| zcfg.resolved_data_dir().join(ZBROWSER_IPC_SOCKET_NAME));
            let (method, params) = match sub {
                "a11y" => ("audit_a11y", serde_json::json!({})),
                "seo" => ("seo_audit_pro", serde_json::json!({})),
                "tech" => ("detect_tech_v2", serde_json::json!({})),
                "canvas" => (
                    "canvas_tool",
                    serde_json::json!({ "action": pos.first().cloned().unwrap_or_else(|| "visbug_toggle".into()) }),
                ),
                _ => unreachable!(),
            };
            match ipc::try_send_rpc_to_existing_instance(&sock_path, method, &params) {
                Ok(Some(reply)) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&reply).unwrap_or_else(|_| "{}".into())
                    );
                    if reply.get("error").is_some() { 1 } else { 0 }
                }
                Ok(None) => {
                    eprintln!(
                        "{}",
                        serde_json::json!({
                            "ok": false,
                            "error": format!("no running zenko-browser instance listening on {}", sock_path.display())
                        })
                    );
                    1
                }
                Err(e) => {
                    eprintln!("{}", serde_json::json!({ "ok": false, "error": e.to_string() }));
                    1
                }
            }
        }
        other => {
            eprintln!(
                "{}",
                serde_json::json!({ "ok": false, "error": format!("unknown audit subcommand `{other}` (use `zenko-browser audit --help`)") })
            );
            1
        }
    }
}

pub fn run_cli(default_standalone: bool) {
    // Hardens process memory against ptrace & core-dump credential harvesting (Linux PR_SET_DUMPABLE=0).
    harden_process_memory();
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    if raw_args.first().map(String::as_str) == Some("customize") {
        std::process::exit(run_customize_cli(&raw_args[1..]));
    }
    if raw_args.first().map(String::as_str) == Some("env") {
        std::process::exit(run_env_cli(&raw_args[1..]));
    }
    if raw_args.first().map(String::as_str) == Some("focus") {
        std::process::exit(run_focus_cli(&raw_args[1..]));
    }
    if raw_args.first().map(String::as_str) == Some("localcdn") {
        std::process::exit(run_localcdn_cli(&raw_args[1..]));
    }
    if raw_args.first().map(String::as_str) == Some("audit") {
        std::process::exit(run_audit_cli(&raw_args[1..]));
    }
    let mut args = raw_args.into_iter();
    let mut standalone = default_standalone;
    let mut gui = default_standalone;
    let mut private_mode = false;
    let mut new_window = false;
    let mut disable_ipc = false;
    let mut install_desktop = false;
    let mut uninstall_desktop = false;
    let mut set_default = false;
    let mut json_output = false;
    let mut profile_dir: Option<PathBuf> = None;
    let mut data_dir: Option<PathBuf> = None;
    let mut downloads_dir: Option<PathBuf> = None;
    let mut socket_override: Option<PathBuf> = None;
    let mut search_engine_override: Option<String> = None;
    let mut remember_sessions_override: Option<bool> = None;
    let mut restore_session_override: Option<bool> = None;
    let mut debug_logging_override: Option<bool> = None;
    let mut width_override: Option<i32> = None;
    let mut height_override: Option<i32> = None;
    let mut block_images = false;
    let mut block_trackers_override: Option<bool> = None;
    let mut mute_audio = false;
    let mut no_focus_steal = false;
    let mut check_only = false;
    let mut theme = BrowserThemeColors::default();
    let mut theme_overridden = false;
    let mut initial_urls: Vec<String> = Vec::new();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help(default_standalone);
                std::process::exit(0);
            }
            "-V" | "--version" => {
                println!("{ZBROWSER_APP_NAME} {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "--standalone" => {
                standalone = true;
                gui = true;
            }
            "--rpc" => {
                standalone = false;
            }
            "--private" | "--incognito" => {
                private_mode = true;
                standalone = true;
                gui = true;
                new_window = true;
                disable_ipc = true;
                remember_sessions_override = Some(false);
                restore_session_override = Some(false);
            }
            "--new-window" => new_window = true,
            "--no-ipc" => disable_ipc = true,
            "--install-desktop" => install_desktop = true,
            "--uninstall-desktop" => uninstall_desktop = true,
            "--set-default" => set_default = true,
            "--json" => json_output = true,
            "--mode" => {
                if let Some(val) = args.next() {
                    gui = val.eq_ignore_ascii_case("gui");
                }
            }
            "--profile-dir" => {
                if let Some(val) = args.next() {
                    profile_dir = Some(PathBuf::from(val));
                }
            }
            "--data-dir" => {
                if let Some(val) = args.next() {
                    data_dir = Some(PathBuf::from(val));
                }
            }
            "--downloads-dir" => {
                if let Some(val) = args.next() {
                    downloads_dir = Some(PathBuf::from(val));
                }
            }
            "--socket" => {
                if let Some(val) = args.next() {
                    socket_override = Some(PathBuf::from(val));
                }
            }
            "--search-engine" => {
                if let Some(val) = args.next() {
                    search_engine_override = Some(val);
                }
            }
            "--no-remember-sessions" => remember_sessions_override = Some(false),
            "--restore-session" => restore_session_override = Some(true),
            "--debug-logging" => debug_logging_override = Some(true),
            "--width" => {
                if let Some(val) = args.next()
                    && let Ok(n) = val.parse::<i32>()
                {
                    width_override = Some(n.clamp(320, 3840));
                }
            }
            "--height" => {
                if let Some(val) = args.next()
                    && let Ok(n) = val.parse::<i32>()
                {
                    height_override = Some(n.clamp(320, 3840));
                }
            }
            "--block-images" => block_images = true,
            "--block-trackers" => block_trackers_override = Some(true),
            "--mute-audio" => mute_audio = true,
            "--no-focus-steal" => no_focus_steal = true,
            "--check" => check_only = true,
            "--theme-bg" => {
                if let Some(val) = args.next() {
                    theme.bg = val;
                    theme_overridden = true;
                }
            }
            "--theme-surface" => {
                if let Some(val) = args.next() {
                    theme.surface = val;
                    theme_overridden = true;
                }
            }
            "--theme-border" => {
                if let Some(val) = args.next() {
                    theme.border = val;
                    theme_overridden = true;
                }
            }
            "--theme-text" => {
                if let Some(val) = args.next() {
                    theme.text = val;
                    theme_overridden = true;
                }
            }
            "--theme-muted" => {
                if let Some(val) = args.next() {
                    theme.muted = val;
                    theme_overridden = true;
                }
            }
            "--theme-accent" => {
                if let Some(val) = args.next() {
                    theme.accent = val;
                    theme_overridden = true;
                }
            }
            "--theme-mode" => {
                if let Some(val) = args.next() {
                    theme.mode = val;
                    theme_overridden = true;
                }
            }
            "--theme-chrome" => {
                if let Some(val) = args.next() {
                    theme.chrome_style = val;
                    theme_overridden = true;
                }
            }
            "--theme-controls" => {
                if let Some(val) = args.next() {
                    theme.window_controls = val;
                    theme_overridden = true;
                }
            }
            other if !other.starts_with('-') => {
                let trimmed = other.trim();
                if !trimmed.is_empty() {
                    initial_urls.push(trimmed.to_string());
                }
            }
            _ => {}
        }
    }

    #[cfg(target_os = "linux")]
    {
        if install_desktop {
            let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("zenko-browser"));
            let res = if !json_output && tui::is_interactive_tty() {
                let exe_bg = exe.clone();
                tui::run_animated_steps(
                    "Installing Desktop App",
                    env!("CARGO_PKG_VERSION"),
                    ZBROWSER_INSTALL_STEPS,
                    &theme,
                    move |report| {
                        chrome::install_standalone_desktop_app_with_progress(
                            &exe_bg,
                            set_default,
                            |ev| report(ev),
                        )
                    },
                )
            } else {
                chrome::install_standalone_desktop_app(&exe, set_default)
            };
            match res {
                Ok(report) => {
                    if json_output || !tui::is_interactive_tty() {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".into())
                        );
                    }
                    std::process::exit(0);
                }
                Err(err) => {
                    if json_output || !tui::is_interactive_tty() {
                        eprintln!("zenko-browser install failed: {err}");
                    }
                    std::process::exit(1);
                }
            }
        }
        if uninstall_desktop {
            let res = if !json_output && tui::is_interactive_tty() {
                tui::run_animated_steps(
                    "Uninstalling Desktop App",
                    env!("CARGO_PKG_VERSION"),
                    ZBROWSER_UNINSTALL_STEPS,
                    &theme,
                    move |report| {
                        chrome::uninstall_standalone_desktop_app_with_progress(|ev| report(ev))
                    },
                )
            } else {
                chrome::uninstall_standalone_desktop_app()
            };
            match res {
                Ok(report) => {
                    if json_output || !tui::is_interactive_tty() {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".into())
                        );
                    }
                    std::process::exit(0);
                }
                Err(err) => {
                    if json_output || !tui::is_interactive_tty() {
                        eprintln!("zenko-browser uninstall failed: {err}");
                    }
                    std::process::exit(1);
                }
            }
        }
        if check_only {
            match ffi::WebKitApi::load() {
                Ok(_) => {
                    println!(
                        "{}",
                        serde_json::json!({
                            "ok": true,
                            "backend": zenko_browser_core::ZBROWSER_BACKEND_ID_WEBKIT
                        })
                    );
                    std::process::exit(0);
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }

        // Load user's Zenko config gracefully when launching standalone so the desktop browser
        // automatically shares data_dir, SecretVault, bookmarks, search engine, and profile.
        let zcfg = match standalone {
            true => StandaloneBrowserSettings::load_or_default(
                &StandaloneBrowserSettings::default_config_path(),
            ),
            false => StandaloneBrowserSettings::default(),
        };

        let resolved_data_dir = data_dir.unwrap_or_else(|| {
            if standalone {
                zcfg.resolved_data_dir()
            } else if let Some(ref pdir) = profile_dir {
                pdir.parent()
                    .and_then(|p| p.parent())
                    .map(PathBuf::from)
                    .unwrap_or_else(|| pdir.clone())
            } else {
                PathBuf::from("/tmp/zenko_webkit_profile")
            }
        });

        let resolved_profile_dir = profile_dir.unwrap_or_else(|| {
            if private_mode {
                std::env::temp_dir().join(format!(
                    "zenko_browser_private_{}_{}",
                    std::process::id(),
                    zenko_browser_core::new_id()
                ))
            } else if standalone {
                let prof = match zcfg.browser.default_profile.trim() {
                    "" => ZBROWSER_DEFAULT_PROFILE,
                    p => p,
                };
                resolved_data_dir
                    .join(ZBROWSER_PROFILES_DIR_NAME)
                    .join(prof)
            } else {
                PathBuf::from("/tmp/zenko_webkit_profile")
            }
        });

        let resolved_downloads = downloads_dir.unwrap_or_else(|| {
            if standalone {
                zcfg.resolved_hub_dir().join(BROWSER_HUB_SUBDIR_DOWNLOADS)
            } else {
                resolved_profile_dir.join("downloads")
            }
        });

        let ipc_socket_path = if disable_ipc || private_mode {
            None
        } else if let Some(sock) = socket_override {
            Some(sock)
        } else if standalone {
            Some(resolved_data_dir.join(ZBROWSER_IPC_SOCKET_NAME))
        } else {
            None
        };

        // Single-instance desktop UX: if an existing standalone Zenko Browser is already
        // listening on our UNIX socket, forward any URLs + focus its window and exit cleanly.
        if standalone
            && !new_window
            && let Some(ref sock) = ipc_socket_path
            && matches!(
                ipc::try_forward_to_existing_instance(sock, &initial_urls),
                Ok(true)
            )
        {
            std::process::exit(0);
        }

        let search_engine = search_engine_override.unwrap_or_else(|| {
            if standalone && !zcfg.browser.search_engine.trim().is_empty() {
                zcfg.browser.search_engine.clone()
            } else {
                ZBROWSER_DEFAULT_SEARCH_ENGINE.to_string()
            }
        });
        let remember_sessions = remember_sessions_override.unwrap_or(match standalone {
            true => zcfg.browser.remember_sessions,
            false => true,
        });
        let save_history = !private_mode && standalone && zcfg.browser.save_history;
        let restore_session = restore_session_override.unwrap_or(match standalone {
            true => zcfg.browser.restore_last_session,
            false => false,
        });
        let debug_logging = debug_logging_override.unwrap_or(match standalone {
            true => zcfg.browser.debug_logging,
            false => false,
        });
        let block_trackers = block_trackers_override.unwrap_or(match standalone {
            true => zcfg.browser.block_trackers,
            false => false,
        });
        let width = width_override.unwrap_or_else(|| match standalone {
            true => (zcfg.browser.viewport_width as i32).clamp(320, 3840),
            false => ZBROWSER_DEFAULT_VIEWPORT_WIDTH as i32,
        });
        let height = height_override.unwrap_or_else(|| match standalone {
            true => (zcfg.browser.viewport_height as i32).clamp(320, 3840),
            false => ZBROWSER_DEFAULT_VIEWPORT_HEIGHT as i32,
        });

        let effective_theme = match (standalone, theme_overridden) {
            (true, false) => {
                if zcfg.browser.color_mode.trim().eq_ignore_ascii_case("system")
                    && let Some(preset) =
                        zenko_browser_core::find_theme_preset(&zcfg.browser.theme_preset)
                {
                    let resolved_dark =
                        zenko_browser_core::resolve_is_dark_mode(&zcfg.browser.color_mode);
                    zenko_browser_core::resolve_theme_for_mode(
                        preset,
                        resolved_dark,
                        &zcfg.browser_theme.chrome_style,
                        &zcfg.browser_theme.window_controls,
                    )
                } else {
                    zcfg.browser_theme.clone()
                }
            }
            _ => theme,
        };
        let font_preset = zcfg.browser.font_preset.clone();
        let icon_pack = zcfg.browser.icon_pack.clone();
        let theme_preset = zcfg.browser.theme_preset.clone();
        let color_mode = zcfg.browser.color_mode.clone();
        let shell_layout = zcfg.browser.shell_layout.clone();
        let shell_bg = zcfg.browser.shell_bg.sanitized();
        let home_config = zcfg.browser.home.sanitized();
        let adblock_level = zcfg.browser.adblock_level.clone();
        let youtube_ad_shield = zcfg.browser.youtube_ad_shield;
        let adblock_allowlist = zcfg.browser.adblock_allowlist.clone();
        let cookie_banner_block = zcfg.browser.cookie_banner_block;
        let strip_tracking_params = zcfg.browser.strip_tracking_params;
        let debounce_redirects = zcfg.browser.debounce_redirects;
        let https_first = zcfg.browser.https_first;
        let fingerprint_farbling = zcfg.browser.fingerprint_farbling;
        let local_cdn_enabled = zcfg.browser.local_cdn_enabled;
        let local_cdn_strip_metadata = zcfg.browser.local_cdn_strip_metadata;
        let google_fonts_mode = zcfg.browser.google_fonts_mode.clone();
        let compact_mode = zcfg.browser.compact_mode;
        let forgetful_domains = zcfg.browser.forgetful_domains.clone();
        let https_http_allowlist = zcfg.browser.https_http_allowlist.clone();
        let restore_on_crash = zcfg.browser.restore_on_crash;
        let auto_open_pinned_sites = zcfg.browser.auto_open_pinned_sites;
        let glance_trigger = zcfg.browser.glance_trigger.clone();
        let search_bar = zcfg.browser.search_bar.sanitized();
        let tabs_ui = zcfg.browser.tabs_ui.sanitized();
        let lazy_session_restore = zcfg.browser.lazy_session_restore;
        let memory_saver_mode = zcfg.browser.memory_saver_mode.clone();
        let bfcache_enabled = zcfg.browser.bfcache_enabled;
        let hover_preconnect = zcfg.browser.hover_preconnect;
        let proxy_url = zcfg.browser.proxy_url.clone();

        apply_desktop_webkit_env_defaults(gui);

        let res = engine::run_sidecar(engine::SidecarLaunchConfig {
            gui,
            standalone,
            private_mode,
            profile_dir: resolved_profile_dir.clone(),
            data_dir: resolved_data_dir,
            downloads_dir: resolved_downloads,
            ipc_socket_path,
            initial_urls,
            width,
            height,
            block_images,
            block_trackers,
            adblock_level,
            youtube_ad_shield,
            adblock_allowlist,
            cookie_banner_block,
            strip_tracking_params,
            debounce_redirects,
            https_first,
            fingerprint_farbling,
            local_cdn_enabled,
            local_cdn_strip_metadata,
            google_fonts_mode,
            compact_mode,
            forgetful_domains,
            https_http_allowlist,
            mute_audio,
            no_focus_steal,
            search_engine,
            remember_sessions,
            save_history,
            restore_session,
            restore_on_crash,
            auto_open_pinned_sites,
            glance_trigger,
            search_bar,
            tabs_ui,
            lazy_session_restore,
            memory_saver_mode,
            bfcache_enabled,
            hover_preconnect,
            proxy_url,
            debug_logging,
            font_preset,
            icon_pack,
            theme_preset,
            color_mode,
            shell_layout,
            shell_bg,
            home_config,
            theme: effective_theme,
        });
        if private_mode {
            let _ = std::fs::remove_dir_all(&resolved_profile_dir);
        }
        if let Err(err) = res {
            eprintln!("zenko-browser error: {err}");
            std::process::exit(1);
        }
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        if install_desktop {
            let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("zenko-browser"));
            let res = if !json_output && tui::is_interactive_tty() {
                let exe_bg = exe.clone();
                tui::run_animated_steps(
                    "Installing Desktop App",
                    env!("CARGO_PKG_VERSION"),
                    ZBROWSER_INSTALL_STEPS,
                    &theme,
                    move |report| {
                        install_cross::install_standalone_desktop_app_with_progress(
                            &exe_bg,
                            set_default,
                            |ev| report(ev),
                        )
                    },
                )
            } else {
                install_cross::install_standalone_desktop_app(&exe, set_default)
            };
            match res {
                Ok(report) => {
                    if json_output || !tui::is_interactive_tty() {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".into())
                        );
                    }
                    std::process::exit(0);
                }
                Err(err) => {
                    if json_output || !tui::is_interactive_tty() {
                        eprintln!("zenko-browser install failed: {err}");
                    }
                    std::process::exit(1);
                }
            }
        }
        if uninstall_desktop {
            let res = if !json_output && tui::is_interactive_tty() {
                tui::run_animated_steps(
                    "Uninstalling Desktop App",
                    env!("CARGO_PKG_VERSION"),
                    ZBROWSER_UNINSTALL_STEPS,
                    &theme,
                    move |report| {
                        install_cross::uninstall_standalone_desktop_app_with_progress(|ev| {
                            report(ev)
                        })
                    },
                )
            } else {
                install_cross::uninstall_standalone_desktop_app()
            };
            match res {
                Ok(report) => {
                    if json_output || !tui::is_interactive_tty() {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".into())
                        );
                    }
                    std::process::exit(0);
                }
                Err(err) => {
                    if json_output || !tui::is_interactive_tty() {
                        eprintln!("zenko-browser uninstall failed: {err}");
                    }
                    std::process::exit(1);
                }
            }
        }
        if check_only {
            let webview_ok = {
                #[cfg(target_os = "windows")]
                {
                    wry::webview_version().is_ok()
                }
                #[cfg(target_os = "macos")]
                {
                    true
                }
            };
            println!(
                "{}",
                serde_json::json!({
                    "ok": webview_ok,
                    "backend": zenko_browser_core::current_native_backend_id(),
                    "os": std::env::consts::OS,
                    "arch": std::env::consts::ARCH,
                })
            );
            std::process::exit(if webview_ok { 0 } else { 1 });
        }

        let _ = (block_images, mute_audio, no_focus_steal);
        let zcfg = match standalone {
            true => StandaloneBrowserSettings::load_or_default(
                &StandaloneBrowserSettings::default_config_path(),
            ),
            false => StandaloneBrowserSettings::default(),
        };
        let resolved_data_dir = data_dir.unwrap_or_else(|| {
            if standalone {
                zcfg.resolved_data_dir()
            } else {
                std::env::temp_dir().join("zenko_webkit_profile")
            }
        });
        let resolved_profile_dir = profile_dir.unwrap_or_else(|| {
            if private_mode {
                std::env::temp_dir().join(format!(
                    "zenko_browser_private_{}_{}",
                    std::process::id(),
                    zenko_browser_core::new_id()
                ))
            } else if standalone {
                let prof = match zcfg.browser.default_profile.trim() {
                    "" => ZBROWSER_DEFAULT_PROFILE,
                    p => p,
                };
                resolved_data_dir
                    .join(ZBROWSER_PROFILES_DIR_NAME)
                    .join(prof)
            } else {
                std::env::temp_dir().join("zenko_webkit_profile")
            }
        });
        let resolved_downloads = downloads_dir.unwrap_or_else(|| {
            if standalone {
                zcfg.resolved_hub_dir().join(BROWSER_HUB_SUBDIR_DOWNLOADS)
            } else {
                resolved_profile_dir.join("downloads")
            }
        });
        let ipc_socket_path = if disable_ipc || private_mode {
            None
        } else if let Some(sock) = socket_override {
            Some(sock)
        } else if standalone {
            Some(resolved_data_dir.join(ZBROWSER_IPC_SOCKET_NAME))
        } else {
            None
        };
        if standalone
            && !new_window
            && let Some(ref sock) = ipc_socket_path
            && matches!(
                ipc::try_forward_to_existing_instance(sock, &initial_urls),
                Ok(true)
            )
        {
            std::process::exit(0);
        }

        let search_engine = search_engine_override.unwrap_or_else(|| {
            if standalone && !zcfg.browser.search_engine.trim().is_empty() {
                zcfg.browser.search_engine.clone()
            } else {
                ZBROWSER_DEFAULT_SEARCH_ENGINE.to_string()
            }
        });
        let effective_theme = match (standalone, theme_overridden) {
            (true, false) => {
                if zcfg.browser.color_mode.trim().eq_ignore_ascii_case("system")
                    && let Some(preset) =
                        zenko_browser_core::find_theme_preset(&zcfg.browser.theme_preset)
                {
                    let resolved_dark =
                        zenko_browser_core::resolve_is_dark_mode(&zcfg.browser.color_mode);
                    zenko_browser_core::resolve_theme_for_mode(
                        preset,
                        resolved_dark,
                        &zcfg.browser_theme.chrome_style,
                        &zcfg.browser_theme.window_controls,
                    )
                } else {
                    zcfg.browser_theme.clone()
                }
            }
            _ => theme,
        };
        let res = engine_cross::run_cross_browser(engine_cross::CrossLaunchConfig {
            gui,
            standalone,
            private_mode,
            profile_dir: resolved_profile_dir.clone(),
            data_dir: resolved_data_dir,
            downloads_dir: resolved_downloads,
            ipc_socket_path,
            initial_urls,
            width: width_override.unwrap_or_else(|| match standalone {
                true => (zcfg.browser.viewport_width as i32).clamp(320, 3840),
                false => ZBROWSER_DEFAULT_VIEWPORT_WIDTH as i32,
            }),
            height: height_override.unwrap_or_else(|| match standalone {
                true => (zcfg.browser.viewport_height as i32).clamp(320, 3840),
                false => ZBROWSER_DEFAULT_VIEWPORT_HEIGHT as i32,
            }),
            block_trackers: block_trackers_override.unwrap_or(standalone && zcfg.browser.block_trackers),
            adblock_level: zcfg.browser.adblock_level.clone(),
            youtube_ad_shield: zcfg.browser.youtube_ad_shield,
            adblock_allowlist: zcfg.browser.adblock_allowlist.clone(),
            cookie_banner_block: zcfg.browser.cookie_banner_block,
            strip_tracking_params: zcfg.browser.strip_tracking_params,
            debounce_redirects: zcfg.browser.debounce_redirects,
            https_first: zcfg.browser.https_first,
            fingerprint_farbling: zcfg.browser.fingerprint_farbling,
            compact_mode: zcfg.browser.compact_mode,
            forgetful_domains: zcfg.browser.forgetful_domains.clone(),
            https_http_allowlist: zcfg.browser.https_http_allowlist.clone(),
            search_engine,
            remember_sessions: remember_sessions_override.unwrap_or(!standalone || zcfg.browser.remember_sessions),
            save_history: !private_mode && standalone && zcfg.browser.save_history,
            restore_session: restore_session_override.unwrap_or(standalone && zcfg.browser.restore_last_session),
            lazy_session_restore: zcfg.browser.lazy_session_restore,
            memory_saver_mode: zcfg.browser.memory_saver_mode.clone(),
            bfcache_enabled: zcfg.browser.bfcache_enabled,
            hover_preconnect: zcfg.browser.hover_preconnect,
            proxy_url: zcfg.browser.proxy_url.clone(),
            debug_logging: debug_logging_override.unwrap_or(standalone && zcfg.browser.debug_logging),
            font_preset: zcfg.browser.font_preset.clone(),
            icon_pack: zcfg.browser.icon_pack.clone(),
            theme_preset: zcfg.browser.theme_preset.clone(),
            color_mode: zcfg.browser.color_mode.clone(),
            shell_layout: zcfg.browser.shell_layout.clone(),
            shell_bg: zcfg.browser.shell_bg.sanitized(),
            home_config: zcfg.browser.home.sanitized(),
            theme: effective_theme,
        });
        if private_mode {
            let _ = std::fs::remove_dir_all(&resolved_profile_dir);
        }
        if let Err(err) = res {
            eprintln!("zenko-browser error: {err}");
            std::process::exit(1);
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = (
            standalone,
            gui,
            private_mode,
            new_window,
            disable_ipc,
            install_desktop,
            uninstall_desktop,
            set_default,
            json_output,
            profile_dir,
            data_dir,
            downloads_dir,
            socket_override,
            search_engine_override,
            remember_sessions_override,
            restore_session_override,
            debug_logging_override,
            width_override,
            height_override,
            block_images,
            block_trackers_override,
            mute_audio,
            no_focus_steal,
            check_only,
            theme,
            theme_overridden,
            initial_urls,
        );
        eprintln!("zenko-browser supports Linux (WebKit2GTK), macOS (WKWebView), and Windows (WebView2)");
        std::process::exit(1);
    }
}
