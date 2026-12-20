//! Shared zero-regex URL sanitization and persistent browsing history storage
//! (`browser_history.json`) used by both standalone `zenko-browser` and `BrowserManager`.

use crate::constants::{
    ZBROWSER_HISTORY_FILENAME, ZBROWSER_HISTORY_MAX_ENTRIES, ZBROWSER_HISTORY_SENSITIVE_QUERY_KEYS,
};
use crate::types::BrowserHistoryEntry;
use crate::vault::write_owner_only_atomic;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Strips sensitive OAuth/API/session query parameters and URL fragments before persisting
/// HTTP(S) URLs to browsing history.
pub fn sanitize_history_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return None;
    }
    let (base, rest) = match trimmed.split_once('?') {
        Some((b, r)) => (b, r),
        None => return Some(trimmed.split('#').next().unwrap_or(trimmed).to_string()),
    };
    let query_part = rest.split('#').next().unwrap_or(rest);
    let kept: Vec<&str> = query_part
        .split('&')
        .filter(|pair| {
            let key = pair
                .split_once('=')
                .map(|(k, _)| k)
                .unwrap_or(pair)
                .trim()
                .to_ascii_lowercase();
            !key.is_empty()
                && !ZBROWSER_HISTORY_SENSITIVE_QUERY_KEYS
                    .iter()
                    .any(|s| key == *s || key.ends_with(&format!("_{s}")))
        })
        .collect();
    match kept.is_empty() {
        true => Some(base.to_string()),
        false => Some(format!("{base}?{}", kept.join("&"))),
    }
}

/// Formats a Unix timestamp in seconds as an ISO-8601 / RFC-3339 UTC string (`YYYY-MM-DDTHH:MM:SSZ`)
/// using Howard Hinnant's civil-from-days algorithm (zero external date-crate dependency).
pub fn format_unix_secs_rfc3339(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    let z = days + 719_468;
    let era = match z >= 0 {
        true => z / 146_097,
        false => (z - 146_096) / 146_097,
    };
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = match mp < 10 {
        true => mp + 3,
        false => mp - 9,
    };
    let year = y + i64::from(month <= 2);

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Returns the current UTC wall-clock time formatted as RFC-3339 (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn current_utc_rfc3339() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_secs_rfc3339(secs)
}

/// Records or increments a sanitized HTTP(S) visit in `<data_dir>/browser_history.json`
/// atomically with `0o600` permissions, newest-first and bounded to `ZBROWSER_HISTORY_MAX_ENTRIES`.
pub fn record_history_visit_with_timestamp(
    data_dir: &Path,
    url: &str,
    title: &str,
    visited_at: &str,
) -> bool {
    let Some(clean_url) = sanitize_history_url(url) else {
        return false;
    };
    let path = data_dir.join(ZBROWSER_HISTORY_FILENAME);
    let clean_title = title.trim();
    let mut list: Vec<BrowserHistoryEntry> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();

    if let Some(pos) = list.iter().position(|e| e.url == clean_url) {
        let mut entry = list.remove(pos);
        if !clean_title.is_empty() {
            entry.title = clean_title.to_string();
        }
        entry.visited_at = visited_at.to_string();
        entry.visit_count = entry.visit_count.saturating_add(1);
        list.insert(0, entry);
    } else {
        list.insert(
            0,
            BrowserHistoryEntry {
                url: clean_url,
                title: clean_title.to_string(),
                visited_at: visited_at.to_string(),
                visit_count: 1,
            },
        );
    }

    if list.len() > ZBROWSER_HISTORY_MAX_ENTRIES {
        list.truncate(ZBROWSER_HISTORY_MAX_ENTRIES);
    }
    if std::fs::create_dir_all(data_dir).is_ok()
        && let Ok(bytes) = serde_json::to_vec_pretty(&list)
    {
        write_owner_only_atomic(&path, &bytes).is_ok()
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_history_url_strips_sensitive_tokens_and_fragments() {
        assert_eq!(
            sanitize_history_url(
                "https://example.com/cb?q=rust&access_token=abc&client_secret=xyz&page=2#sec"
            )
            .as_deref(),
            Some("https://example.com/cb?q=rust&page=2")
        );
        assert_eq!(
            sanitize_history_url("https://example.com/login?token=secret").as_deref(),
            Some("https://example.com/login")
        );
        assert!(sanitize_history_url("zenko://home").is_none());
        assert!(sanitize_history_url("about:blank").is_none());
    }

    #[test]
    fn format_unix_secs_rfc3339_handles_epoch_and_leap_day() {
        assert_eq!(format_unix_secs_rfc3339(0), "1970-01-01T00:00:00Z");
        // 2024-02-29T12:34:56Z = 1709210096
        assert_eq!(format_unix_secs_rfc3339(1_709_210_096), "2024-02-29T12:34:56Z");
    }

    #[test]
    fn record_history_visit_deduplicates_increments_and_sanitizes() {
        let dir = std::env::temp_dir().join(format!("zenko_hist_core_{}", crate::new_id()));
        assert!(record_history_visit_with_timestamp(
            &dir,
            "https://docs.rs/tokio?token=secret123&tab=1",
            "Tokio Docs",
            "2026-12-20T10:00:00Z"
        ));
        assert!(record_history_visit_with_timestamp(
            &dir,
            "https://docs.rs/tokio?tab=1",
            "",
            "2026-12-20T10:05:00Z"
        ));
        let raw = std::fs::read_to_string(dir.join(ZBROWSER_HISTORY_FILENAME)).expect("read");
        assert!(!raw.contains("secret123"));
        let entries: Vec<BrowserHistoryEntry> = serde_json::from_str(&raw).expect("parse");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].url, "https://docs.rs/tokio?tab=1");
        assert_eq!(entries[0].title, "Tokio Docs");
        assert_eq!(entries[0].visit_count, 2);
        assert_eq!(entries[0].visited_at, "2026-12-20T10:05:00Z");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
