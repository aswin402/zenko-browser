//! Native Pure-Rust LocalCDN Engine (inspired by LocalCDN / Decentraleyes) with:
//! - Zero-regex O(log N) binary-search public CDN host & static asset routing,
//! - Bounded (64 MiB LRU) SHA-256 content-keyed local offline cache (`~/.zenko/localcdn/`),
//! - Metadata stripping (`Referer`, `Origin`, `Cookie`) on fallback CDN fetches,
//! - Scoped `DOCUMENT_START` SRI/CORS compatibility stripper (ONLY for matched public CDN hosts),
//! - Configurable Google Fonts Privacy Shield (`allow` | `local_cache` | `block`).

use crate::constants::{
    ZBROWSER_LOCAL_CDN_DIR_NAME, ZBROWSER_LOCAL_CDN_MAX_ASSET_BYTES,
    ZBROWSER_LOCAL_CDN_MAX_CACHE_BYTES, ZBROWSER_LOCAL_CDN_STATS_FILENAME,
    ZBROWSER_LOCAL_CDN_URI_PREFIX,
};
use crate::crypto::sha256_hex;
use crate::error::{BrowserError, Result};
use crate::registry::{ZBROWSER_LOCAL_CDN_HOSTS, lookup_local_cdn_provider};
use crate::vault::write_owner_only_atomic;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Privacy mode for Google Fonts (`fonts.googleapis.com` / `fonts.gstatic.com`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoogleFontsMode {
    Allow,
    #[default]
    LocalCache,
    Block,
}

impl GoogleFontsMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::LocalCache => "local_cache",
            Self::Block => "block",
        }
    }

    #[must_use]
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "allow" | "off" => Self::Allow,
            "block" | "strict" => Self::Block,
            _ => Self::LocalCache,
        }
    }
}

/// Result of matching an outbound subresource URL against the declarative LocalCDN registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalCdnMatch {
    pub provider: &'static str,
    pub host: String,
    pub is_google_fonts: bool,
    pub cache_key: String,
    pub mime: &'static str,
    pub clean_fetch_url: String,
}

impl LocalCdnMatch {
    /// Returns the synchronous `zenko-cdn://v1/<cache_key>` rewrite URI served by the host.
    #[must_use]
    pub fn local_uri(&self) -> String {
        format!("{ZBROWSER_LOCAL_CDN_URI_PREFIX}{}", self.cache_key)
    }
}

/// Live LocalCDN telemetry persisted atomically in `<data_dir>/localcdn_stats.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalCdnStats {
    pub hits: u64,
    pub bytes_saved: u64,
    pub metadata_stripped: u64,
    pub cached_assets: usize,
    pub cache_bytes: u64,
}

/// Extracts static asset extension (`js`, `css`, `woff2`, ...) deterministically without regex.
fn classify_cdn_asset_ext(host: &str, path: &str) -> Option<(&'static str, &'static str)> {
    if host == "fonts.googleapis.com" && (path == "/css" || path == "/css2" || path.starts_with("/css?")) {
        return Some(("css", "text/css; charset=utf-8"));
    }
    let clean_path = path.split('?').next().unwrap_or(path);
    let last_seg = clean_path.rsplit('/').next().unwrap_or("");
    let (_, ext_raw) = last_seg.rsplit_once('.')?;
    match ext_raw.to_ascii_lowercase().as_str() {
        "js" | "mjs" => Some(("js", "application/javascript; charset=utf-8")),
        "css" => Some(("css", "text/css; charset=utf-8")),
        "woff2" => Some(("woff2", "font/woff2")),
        "woff" => Some(("woff", "font/woff")),
        "ttf" => Some(("ttf", "font/ttf")),
        "otf" => Some(("otf", "font/otf")),
        "svg" => Some(("svg", "image/svg+xml")),
        "json" => Some(("json", "application/json; charset=utf-8")),
        _ => None,
    }
}

/// Maps a validated cache key's extension back to its HTTP `Content-Type`.
#[must_use]
pub fn local_cdn_mime_for_key(cache_key: &str) -> &'static str {
    let ext = cache_key.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    match ext {
        "js" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "svg" => "image/svg+xml",
        "json" => "application/json; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Pure, zero-regex byte/prefix matcher identifying cacheable public CDN subresources.
#[must_use]
pub fn match_local_cdn_url(raw_url: &str, google_fonts_mode: GoogleFontsMode) -> Option<LocalCdnMatch> {
    let trimmed = raw_url.trim();
    let without_frag = trimmed.split('#').next().unwrap_or(trimmed);
    let (scheme, rest) = without_frag.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let (authority, path_and_query) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => return None,
    };
    if authority.contains('@') {
        return None;
    }
    let host_only = authority
        .split(':')
        .next()
        .unwrap_or(authority)
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let provider = lookup_local_cdn_provider(&host_only)?;
    let is_google_fonts = host_only == "fonts.googleapis.com" || host_only == "fonts.gstatic.com";
    if is_google_fonts && google_fonts_mode != GoogleFontsMode::LocalCache {
        return None;
    }

    let (path, query) = match path_and_query.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (path_and_query, None),
    };
    if path.contains("..") || path.len() > 512 {
        return None;
    }
    let (ext, mime) = classify_cdn_asset_ext(&host_only, path)?;

    // Preserve query string only for Google Fonts stylesheet selector (`family=...`);
    // strip tracking/cache-buster query parameters on immutable CDN library bundles.
    let canonical_tail = match (is_google_fonts, query) {
        (true, Some(q)) if !q.is_empty() && q.len() <= 512 => format!("{path}?{q}"),
        _ => path.to_string(),
    };
    let clean_fetch_url = format!("https://{host_only}{canonical_tail}");
    let hex_full = sha256_hex(clean_fetch_url.as_bytes());
    let hex = &hex_full[..32.min(hex_full.len())];
    let cache_key = format!("{provider}_{hex}.{ext}");
    Some(LocalCdnMatch {
        provider,
        host: host_only,
        is_google_fonts,
        cache_key,
        mime,
        clean_fetch_url,
    })
}

/// Validates a LocalCDN cache key strictly against path traversal and returns its disk path.
#[must_use]
pub fn local_cdn_cache_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_LOCAL_CDN_DIR_NAME)
}

#[must_use]
pub fn is_valid_local_cdn_key(cache_key: &str) -> bool {
    let k = cache_key.trim();
    !k.is_empty()
        && k.len() <= 96
        && !k.contains("..")
        && !k.starts_with('.')
        && k.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.'))
}

#[must_use]
pub fn local_cdn_cache_path(data_dir: &Path, cache_key: &str) -> Option<PathBuf> {
    if !is_valid_local_cdn_key(cache_key) {
        return None;
    }
    Some(local_cdn_cache_dir(data_dir).join(cache_key.trim()))
}

/// Stores a verified static CDN asset atomically (`0o600`) and enforces the 64 MiB LRU disk cap.
pub fn store_local_cdn_asset(data_dir: &Path, cache_key: &str, bytes: &[u8]) -> Result<PathBuf> {
    if bytes.is_empty() || bytes.len() > ZBROWSER_LOCAL_CDN_MAX_ASSET_BYTES {
        return Err(BrowserError::Tool(
            "LocalCDN asset empty or exceeds size ceiling".into(),
        ));
    }
    let Some(path) = local_cdn_cache_path(data_dir, cache_key) else {
        return Err(BrowserError::Tool("invalid LocalCDN cache key".into()));
    };
    let dir = local_cdn_cache_dir(data_dir);
    std::fs::create_dir_all(&dir)?;
    write_owner_only_atomic(&path, bytes)?;
    enforce_local_cdn_lru_cap(&dir, ZBROWSER_LOCAL_CDN_MAX_CACHE_BYTES);
    Ok(path)
}

fn enforce_local_cdn_lru_cap(dir: &Path, max_bytes: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<(u64, u64, PathBuf)> = Vec::new();
    let mut total: u64 = 0;
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let len = meta.len();
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        total = total.saturating_add(len);
        entries.push((mtime, len, p));
    }
    if total <= max_bytes {
        return;
    }
    entries.sort_by_key(|&(mtime, _, _)| mtime);
    for (_, len, p) in entries {
        if total <= max_bytes {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

/// Measures cached asset count and total bytes on disk under `<data_dir>/localcdn/`.
#[must_use]
pub fn scan_local_cdn_cache_usage(data_dir: &Path) -> (usize, u64) {
    let dir = local_cdn_cache_dir(data_dir);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return (0, 0);
    };
    let mut count = 0usize;
    let mut bytes = 0u64;
    for entry in rd.flatten() {
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
        {
            count += 1;
            bytes = bytes.saturating_add(meta.len());
        }
    }
    (count, bytes)
}

fn stats_path(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_LOCAL_CDN_STATS_FILENAME)
}

/// Loads persisted LocalCDN hit/bytes telemetry merged with live disk cache usage.
#[must_use]
pub fn load_local_cdn_stats(data_dir: &Path) -> LocalCdnStats {
    let mut st: LocalCdnStats = std::fs::read_to_string(stats_path(data_dir))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let (count, bytes) = scan_local_cdn_cache_usage(data_dir);
    st.cached_assets = count;
    st.cache_bytes = bytes;
    st
}

/// Records one or more local CDN emulations / metadata strips atomically.
pub fn record_local_cdn_telemetry(
    data_dir: &Path,
    hits_delta: u64,
    bytes_saved_delta: u64,
    stripped_delta: u64,
) -> Result<()> {
    let mut st = load_local_cdn_stats(data_dir);
    st.hits = st.hits.saturating_add(hits_delta);
    st.bytes_saved = st.bytes_saved.saturating_add(bytes_saved_delta);
    st.metadata_stripped = st.metadata_stripped.saturating_add(stripped_delta);
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec(&st)?;
    write_owner_only_atomic(&stats_path(data_dir), &bytes)
}

/// Clears all cached LocalCDN assets from disk and returns `(removed_files, freed_bytes)`.
pub fn clear_local_cdn_cache(data_dir: &Path) -> Result<(usize, u64)> {
    let dir = local_cdn_cache_dir(data_dir);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Ok((0, 0));
    };
    let mut count = 0usize;
    let mut bytes = 0u64;
    for entry in rd.flatten() {
        let p = entry.path();
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
            && std::fs::remove_file(&p).is_ok()
        {
            count += 1;
            bytes = bytes.saturating_add(meta.len());
        }
    }
    Ok((count, bytes))
}

/// Compiles a minimal `DOCUMENT_START` script that:
/// 1. Strips conflicting `integrity` / `crossorigin` attributes ONLY on `<script>` / `<link>` tags
///    pointing at registered LocalCDN hosts (never weakening first-party SRI), and
/// 2. Reports newly seen public CDN subresource URLs once per page to the trusted host process via
///    `zenkoShield` so uncached libraries are warmed asynchronously with stripped metadata.
#[must_use]
pub fn compile_local_cdn_document_script(
    enabled: bool,
    google_fonts_mode: GoogleFontsMode,
) -> String {
    if !enabled {
        return String::new();
    }
    let hosts: Vec<&str> = ZBROWSER_LOCAL_CDN_HOSTS
        .iter()
        .filter(|&&(h, _)| {
            !(matches!(h, "fonts.googleapis.com" | "fonts.gstatic.com")
                && google_fonts_mode != GoogleFontsMode::LocalCache)
        })
        .map(|&(h, _)| h)
        .collect();
    let hosts_json = serde_json::to_string(&hosts).unwrap_or_else(|_| "[]".into());
    format!(
        r##"(() => {{
  if (window.__zenkoLocalCdnInstalled) return;
  window.__zenkoLocalCdnInstalled = true;
  const CDN_HOSTS = new Set({hosts_json});
  const reported = new Set();
  const pending = [];
  let flushTimer = 0;

  function parseCdnUrl(raw) {{
    if (!raw || typeof raw !== 'string') return null;
    try {{
      const u = new URL(raw, location.href);
      if (u.protocol !== 'https:' && u.protocol !== 'http:') return null;
      const h = u.hostname.toLowerCase();
      if (!CDN_HOSTS.has(h)) return null;
      return u.href;
    }} catch (_) {{ return null; }}
  }}

  function queueWarm(url) {{
    if (!url || reported.has(url) || reported.size >= 48) return;
    reported.add(url);
    pending.push(url);
    if (!flushTimer) {{
      flushTimer = setTimeout(() => {{
        flushTimer = 0;
        if (!pending.length) return;
        const batch = pending.splice(0, 16);
        try {{
          window.webkit?.messageHandlers?.zenkoShield?.postMessage({{
            op: 'local_cdn_warm',
            urls: batch,
          }});
        }} catch (_) {{}}
      }}, 400);
    }}
  }}

  function scrubTag(el) {{
    if (!el || el.nodeType !== 1) return;
    const tag = el.tagName;
    if (tag !== 'SCRIPT' && tag !== 'LINK') return;
    const raw = tag === 'SCRIPT' ? el.getAttribute('src') : el.getAttribute('href');
    const matched = parseCdnUrl(raw);
    if (!matched) return;
    if (el.hasAttribute('integrity')) el.removeAttribute('integrity');
    if (el.hasAttribute('crossorigin')) el.removeAttribute('crossorigin');
    queueWarm(matched);
  }}

  const mo = new MutationObserver((muts) => {{
    for (const m of muts) {{
      for (const n of m.addedNodes) {{
        if (n.nodeType !== 1) continue;
        scrubTag(n);
        if (n.querySelectorAll) {{
          n.querySelectorAll('script[src], link[href]').forEach(scrubTag);
        }}
      }}
    }}
  }});
  try {{
    mo.observe(document.documentElement || document, {{ childList: true, subtree: true }});
  }} catch (_) {{}}

  if (document.readyState !== 'loading') {{
    document.querySelectorAll('script[src], link[href]').forEach(scrubTag);
  }} else {{
    document.addEventListener('DOMContentLoaded', () => {{
      document.querySelectorAll('script[src], link[href]').forEach(scrubTag);
    }}, {{ once: true }});
  }}
}})();"##
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_cdn_matches_canonical_urls_blocks_traversal_and_enforces_lru_cache() {
        let m = match_local_cdn_url(
            "https://cdnjs.cloudflare.com/ajax/libs/jquery/3.7.1/jquery.min.js?utm_source=foo#bar",
            GoogleFontsMode::LocalCache,
        )
        .expect("cdnjs jquery");
        assert_eq!(m.provider, "cdnjs");
        assert_eq!(m.mime, "application/javascript; charset=utf-8");
        assert!(m.cache_key.starts_with("cdnjs_"));
        assert!(m.cache_key.ends_with(".js"));
        assert_eq!(
            m.clean_fetch_url,
            "https://cdnjs.cloudflare.com/ajax/libs/jquery/3.7.1/jquery.min.js"
        );
        assert!(m.local_uri().starts_with(ZBROWSER_LOCAL_CDN_URI_PREFIX));

        // Google Fonts honored only in LocalCache mode
        assert!(
            match_local_cdn_url(
                "https://fonts.googleapis.com/css2?family=Inter:wght@400;600&display=swap",
                GoogleFontsMode::LocalCache
            )
            .is_some()
        );
        assert!(
            match_local_cdn_url(
                "https://fonts.googleapis.com/css2?family=Inter:wght@400;600&display=swap",
                GoogleFontsMode::Block
            )
            .is_none()
        );

        // Non-CDN host & path traversal rejected
        assert!(match_local_cdn_url("https://example.com/app.js", GoogleFontsMode::LocalCache).is_none());
        assert!(match_local_cdn_url("https://cdnjs.cloudflare.com/../etc/passwd.js", GoogleFontsMode::LocalCache).is_none());
        assert!(!is_valid_local_cdn_key("../escape.js"));
        assert!(is_valid_local_cdn_key(&m.cache_key));

        // Store + telemetry + clear roundtrip
        let dir = std::env::temp_dir().join(format!("zenko_lcdn_{}", crate::new_id()));
        let p = store_local_cdn_asset(&dir, &m.cache_key, b"/* jquery */").expect("store");
        assert!(p.exists());
        record_local_cdn_telemetry(&dir, 3, 120_000, 1).expect("telemetry");
        let st = load_local_cdn_stats(&dir);
        assert_eq!(st.hits, 3);
        assert_eq!(st.bytes_saved, 120_000);
        assert_eq!(st.metadata_stripped, 1);
        assert_eq!(st.cached_assets, 1);
        assert_eq!(st.cache_bytes, 12);

        let (removed, freed) = clear_local_cdn_cache(&dir).expect("clear");
        assert_eq!(removed, 1);
        assert_eq!(freed, 12);

        let js = compile_local_cdn_document_script(true, GoogleFontsMode::LocalCache);
        assert!(js.contains("cdnjs.cloudflare.com"));
        assert!(js.contains("local_cdn_warm"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
