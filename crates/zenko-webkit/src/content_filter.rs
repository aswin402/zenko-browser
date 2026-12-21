//! Native C++ WebKit2GTK `WebKitUserContentFilterStore` ad/tracker, cosmetic, scriptlet
//! (**Zenko Shield**), and headless asset-diet filter compiler with persistent bytecode
//! caching in `<profile_dir>/webkit_filters/`.
//!
//! Powered directly by the pure-Rust ABP/uBO engine in `zenko_browser_core::adblock`:
//! pre-compiled WebKit DFA filters load directly off disk in ~1ms on startup, paired with a
//! synchronous `DOCUMENT_START` YouTube + scriptlet Shield user script.

#![cfg(target_os = "linux")]

use crate::ffi::{GError, WebKitApi};
use libc::c_void;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::ptr;
use zenko_browser_core::{
    AdblockLevel, AdblockRuleSet, AdblockStats, ZBROWSER_ADBLOCK_LIST_SOURCES,
    ZBROWSER_ADBLOCK_MAX_WEBKIT_RULES, ZBROWSER_WEBKIT_CONTENT_FILTER_DIR_NAME,
    ZBROWSER_WEBKIT_CONTENT_FILTER_ID, ZBROWSER_WEBKIT_CONTENT_FILTER_TMP_PREFIX,
    ZBROWSER_WEBKIT_HEADLESS_ASSET_FILTER_ID, ZBROWSER_WEBKIT_HEADLESS_BLOCKED_RESOURCE_TYPES,
    build_active_adblock_ruleset_with_options, compile_farbling_script, save_cached_filter_list,
};

/// Compiled Zenko Shield bundle combining WebKit C++ DFA filter rules + `DOCUMENT_START`
/// scriptlet payload + live rule counts.
#[derive(Debug, Clone)]
pub struct CompiledShieldBundle {
    pub filter_id: String,
    pub rules_json: String,
    pub shield_script_js: String,
    pub stats: AdblockStats,
}

/// Deterministic 64-bit FNV-1a hex digest used to version cached WebKit filter bytecode.
pub fn fnv1a64_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Builds a full Zenko Shield bundle from built-in rules + cached community lists
/// (`~/.zenko/adblock_lists/`) + user custom rules (`~/.zenko/adblock_custom.txt`),
/// optionally including cookie consent banner blocking and Brave-style Fingerprint Farbling.
#[cfg(test)]
pub fn build_shield_bundle(
    data_dir: &Path,
    level: AdblockLevel,
    youtube_ad_shield: bool,
    allowlist: &[String],
) -> CompiledShieldBundle {
    build_shield_bundle_full(data_dir, level, youtube_ad_shield, true, false, 0, allowlist)
}

#[allow(clippy::too_many_arguments)]
pub fn build_shield_bundle_full(
    data_dir: &Path,
    level: AdblockLevel,
    youtube_ad_shield: bool,
    cookie_banner_block: bool,
    fingerprint_farbling: bool,
    farble_seed: u64,
    allowlist: &[String],
) -> CompiledShieldBundle {
    let (ruleset, cached_lists, custom_rules) =
        build_active_adblock_ruleset_with_options(data_dir, level, cookie_banner_block);
    let compiled = ruleset.compile_webkit_content_blocker_json(
        allowlist,
        ZBROWSER_ADBLOCK_MAX_WEBKIT_RULES,
        cached_lists,
        custom_rules,
    );
    let filter_id = format!(
        "{ZBROWSER_WEBKIT_CONTENT_FILTER_ID}-{}",
        fnv1a64_hex(compiled.rules_json.as_bytes())
    );
    let mut shield_script_js = ruleset.compile_shield_script(youtube_ad_shield, allowlist);
    if fingerprint_farbling {
        shield_script_js.push('\n');
        shield_script_js.push_str(&compile_farbling_script(farble_seed, allowlist));
    }
    CompiledShieldBundle {
        filter_id,
        rules_json: compiled.rules_json,
        shield_script_js,
        stats: compiled.stats,
    }
}

/// Builds the default built-in WebKit Content Blocker JSON rule array via `AdblockRuleSet`.
#[cfg(test)]
pub fn build_tracker_filter_rules_json() -> String {
    let set = AdblockRuleSet::with_builtins(AdblockLevel::Standard);
    set.compile_webkit_content_blocker_json(&[], ZBROWSER_ADBLOCK_MAX_WEBKIT_RULES, 0, 0)
        .rules_json
}

/// Builds a native C++ WebKit network filter for headless mode (Obscura-inspired asset diet)
/// blocking web fonts and background media (plus images when `block_images` is true) before download.
pub fn build_headless_asset_filter_rules_json(block_images: bool) -> String {
    let mut types: Vec<&str> = ZBROWSER_WEBKIT_HEADLESS_BLOCKED_RESOURCE_TYPES.to_vec();
    if block_images && !types.contains(&"image") {
        types.push("image");
    }
    let rules = vec![json!({
        "trigger": {
            "url-filter": "^https?://",
            "resource-type": types,
        },
        "action": {
            "type": "block",
        }
    })];
    serde_json::to_string(&rules).unwrap_or_else(|_| "[]".into())
}

pub fn headless_asset_filter_spec(block_images: bool) -> (String, String) {
    let rules = build_headless_asset_filter_rules_json(block_images);
    let id = format!(
        "{ZBROWSER_WEBKIT_HEADLESS_ASSET_FILTER_ID}-{}",
        fnv1a64_hex(rules.as_bytes())
    );
    (id, rules)
}

/// Downloads the curated upstream open-source filter lists (`uAssets Quick Fixes`,
/// `Peter Lowe Ad & Tracker List`, `uAssets Privacy`) over HTTPS into `<data_dir>/adblock_lists/`
/// using bounded timeouts and size caps. Returns `(lists_updated, total_rules_parsed)`.
pub fn update_community_filter_lists(data_dir: &Path) -> Result<(usize, usize), String> {
    let mut updated = 0usize;
    let mut parsed_total = 0usize;
    let mut last_err = String::new();

    for src in ZBROWSER_ADBLOCK_LIST_SOURCES {
        let cap_arg = src.max_bytes.to_string();
        let output = std::process::Command::new("curl")
            .args([
                "-fsSL",
                "--proto",
                "=https",
                "--max-time",
                "15",
                "--max-filesize",
                &cap_arg,
                src.url,
            ])
            .output();
        match output {
            Ok(out) if out.status.success() && !out.stdout.is_empty() => {
                let text = String::from_utf8_lossy(&out.stdout);
                let mut probe = AdblockRuleSet::new();
                let count = probe.parse_list(&text);
                if count > 0 {
                    if let Err(err) = save_cached_filter_list(data_dir, src.filename, &text) {
                        last_err = format!("failed writing {}: {err}", src.filename);
                    } else {
                        updated += 1;
                        parsed_total += count;
                    }
                }
            }
            Ok(out) => {
                let stderr = String::from_utf8_lossy(&out.stderr);
                last_err = format!("{}: {}", src.label, stderr.trim());
            }
            Err(err) => {
                last_err = format!("curl unavailable: {err}");
                break;
            }
        }
    }

    if updated == 0 {
        Err(if last_err.is_empty() {
            "no upstream filter lists could be fetched".to_string()
        } else {
            last_err
        })
    } else {
        Ok((updated, parsed_total))
    }
}

/// Removes orphaned legacy `zenko-webkit-ucf-<pid>` temp directories whose owning process has exited.
pub fn cleanup_stale_filter_dirs() {
    let tmp = std::env::temp_dir();
    let Ok(entries) = std::fs::read_dir(&tmp) else {
        return;
    };
    let my_pid = std::process::id();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        let Some(pid_str) = name_str.strip_prefix(ZBROWSER_WEBKIT_CONTENT_FILTER_TMP_PREFIX) else {
            continue;
        };
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };
        if pid == my_pid {
            continue;
        }
        let alive = Path::new(&format!("/proc/{pid}")).exists();
        if !alive {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Creates a persistent `WebKitUserContentFilterStore` inside `<profile_dir>/webkit_filters/`
/// so compiled DFA bytecode reloads in ~1ms on subsequent launches (falls back to temp dir if needed).
/// Returns `(store_ptr, dir_opt, remove_on_exit)`.
pub fn create_filter_store(api: &WebKitApi, profile_dir: &Path) -> (*mut c_void, Option<PathBuf>, bool) {
    let Some(new_store) = api.webkit_user_content_filter_store_new else {
        return (ptr::null_mut(), None, false);
    };
    cleanup_stale_filter_dirs();
    let persistent_dir = profile_dir.join(ZBROWSER_WEBKIT_CONTENT_FILTER_DIR_NAME);
    let (dir, ephemeral) = match std::fs::create_dir_all(&persistent_dir) {
        Ok(()) => (persistent_dir, false),
        Err(_) => {
            let fallback = std::env::temp_dir().join(format!(
                "{}{}",
                ZBROWSER_WEBKIT_CONTENT_FILTER_TMP_PREFIX,
                std::process::id()
            ));
            if std::fs::create_dir_all(&fallback).is_err() {
                return (ptr::null_mut(), None, false);
            }
            (fallback, true)
        }
    };
    let c_dir = WebKitApi::cstring(&dir.to_string_lossy());
    let store = unsafe { new_store(c_dir.as_ptr()) };
    match store.is_null() {
        true => {
            if ephemeral {
                let _ = std::fs::remove_dir_all(&dir);
            }
            (ptr::null_mut(), None, false)
        }
        false => (store, Some(dir), ephemeral),
    }
}

struct FilterLoadCtx {
    api: WebKitApi,
    store: *mut c_void,
    filter_id: String,
    rules_json: String,
    on_ready: fn(*mut c_void),
}

fn save_filter_from_ctx(ctx: Box<FilterLoadCtx>) {
    let (Some(g_bytes_new), Some(g_bytes_unref), Some(store_save)) = (
        ctx.api.g_bytes_new,
        ctx.api.g_bytes_unref,
        ctx.api.webkit_user_content_filter_store_save,
    ) else {
        return;
    };
    let c_id = WebKitApi::cstring(&ctx.filter_id);
    let store = ctx.store;
    let bytes = unsafe {
        g_bytes_new(
            ctx.rules_json.as_ptr().cast::<c_void>(),
            ctx.rules_json.len(),
        )
    };
    if bytes.is_null() {
        return;
    }
    let ptr = Box::into_raw(ctx) as *mut c_void;
    unsafe {
        store_save(
            store,
            c_id.as_ptr(),
            bytes,
            ptr::null_mut(),
            on_filter_saved,
            ptr,
        );
        g_bytes_unref(bytes);
    }
}

extern "C" fn on_filter_loaded(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let ctx = unsafe { Box::from_raw(user_data as *mut FilterLoadCtx) };
    if let Some(load_finish) = ctx.api.webkit_user_content_filter_store_load_finish {
        let mut err: *mut GError = ptr::null_mut();
        let filter = unsafe { load_finish(source_obj, res, &mut err) };
        if !err.is_null() {
            let _ = unsafe { ctx.api.take_gerror(err) };
        }
        if !filter.is_null() {
            (ctx.on_ready)(filter);
            return;
        }
    }
    // Cache miss or schema update: compile and persist into the store for future launches.
    save_filter_from_ctx(ctx);
}

extern "C" fn on_filter_saved(
    source_obj: *mut c_void,
    res: *mut c_void,
    user_data: *mut c_void,
) {
    let ctx = unsafe { Box::from_raw(user_data as *mut FilterLoadCtx) };
    let Some(save_finish) = ctx.api.webkit_user_content_filter_store_save_finish else {
        return;
    };
    let mut err: *mut GError = ptr::null_mut();
    let filter = unsafe { save_finish(source_obj, res, &mut err) };
    if !err.is_null() {
        let msg = unsafe { ctx.api.take_gerror(err) };
        if std::env::var_os("ZENKO_WEBKIT_DEBUG").is_some() {
            eprintln!("zenko-shield filter compile error ({}): {msg}", ctx.filter_id);
        }
        return;
    }
    if !filter.is_null() {
        (ctx.on_ready)(filter);
    }
}

/// Loads a pre-compiled filter off disk if present (`~1ms`), compiling and persisting it only on cache miss.
pub fn load_or_compile_filter_async(
    api: &WebKitApi,
    store: *mut c_void,
    filter_id: String,
    rules_json: String,
    on_ready: fn(*mut c_void),
) {
    if store.is_null() {
        return;
    }
    let ctx = Box::new(FilterLoadCtx {
        api: *api,
        store,
        filter_id,
        rules_json,
        on_ready,
    });
    if let (Some(store_load), Some(_)) = (
        api.webkit_user_content_filter_store_load,
        api.webkit_user_content_filter_store_load_finish,
    ) {
        let c_id = WebKitApi::cstring(&ctx.filter_id);
        let ptr = Box::into_raw(ctx) as *mut c_void;
        unsafe {
            store_load(store, c_id.as_ptr(), ptr::null_mut(), on_filter_loaded, ptr);
        }
    } else {
        save_filter_from_ctx(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_filter_rules_compile_to_valid_webkit_blocker_json() {
        let raw = build_tracker_filter_rules_json();
        let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
        let arr = parsed.as_array().expect("rule array");
        assert!(arr.len() >= 220);
        assert_eq!(arr[0]["action"]["type"], "block");
        // Verify surgical YouTube path blocking AND YouTube-scoped cosmetic hiding are active
        assert!(arr.iter().any(|r| {
            r["action"]["type"] == "block"
                && r["trigger"]["url-filter"]
                    .as_str()
                    .is_some_and(|u| u.contains("youtube\\.com/pagead/"))
        }));
        assert!(arr.iter().any(|r| {
            r["action"]["type"] == "css-display-none"
                && r["trigger"]["if-domain"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|v| v == "*youtube.com"))
                && r["action"]["selector"]
                    .as_str()
                    .is_some_and(|s| s.contains("ytd-ad-slot-renderer"))
        }));
        let tmp = std::env::temp_dir().join(format!("zenko_shield_{}", zenko_browser_core::new_id()));
        let bundle = build_shield_bundle(&tmp, AdblockLevel::Standard, true, &[]);
        assert!(bundle.shield_script_js.contains("ytInitialPlayerResponse"));
        assert!(bundle.stats.network_rules >= 220);
        assert!(bundle.stats.scriptlet_rules >= 4);
    }

    #[test]
    fn headless_asset_filter_blocks_fonts_media_and_optional_images() {
        let raw = build_headless_asset_filter_rules_json(true);
        let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
        let types = parsed[0]["trigger"]["resource-type"]
            .as_array()
            .expect("resource-type array");
        assert!(types.iter().any(|v| v == "font"));
        assert!(types.iter().any(|v| v == "media"));
        assert!(types.iter().any(|v| v == "image"));
    }
}
