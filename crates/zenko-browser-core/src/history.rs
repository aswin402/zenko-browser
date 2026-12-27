//! Shared zero-regex URL sanitization and persistent browsing history storage
//! (`browser_history.json`) used by both standalone `zenko-browser` and `BrowserManager`.

use crate::constants::{
    ZBROWSER_HISTORY_FILENAME, ZBROWSER_HISTORY_MAX_ENTRIES, ZBROWSER_HISTORY_SENSITIVE_QUERY_KEYS,
    ZBROWSER_SEARCH_QUERY_PARAM_KEYS,
};
use crate::privacy::extract_url_host;
use crate::types::BrowserHistoryEntry;
use crate::vault::write_owner_only_atomic;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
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

fn decode_percent_query_value(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = |b: u8| -> Option<u8> {
                    match b {
                        b'0'..=b'9' => Some(b - b'0'),
                        b'a'..=b'f' => Some(b - b'a' + 10),
                        b'A'..=b'F' => Some(b - b'A' + 10),
                        _ => None,
                    }
                };
                if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Deterministically extracts a human search query from common search engine URLs without regex.
#[must_use]
pub fn extract_search_query_from_url(url: &str) -> Option<String> {
    let (_, rest) = url.split_once('?')?;
    let query_part = rest.split('#').next().unwrap_or(rest);
    for pair in query_part.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        let key_lc = k.trim().to_ascii_lowercase();
        if ZBROWSER_SEARCH_QUERY_PARAM_KEYS
            .binary_search(&key_lc.as_str())
            .is_ok()
        {
            let decoded = decode_percent_query_value(v);
            if decoded.len() >= 2 && decoded.len() <= 160 {
                return Some(decoded);
            }
        }
    }
    None
}

/// Loads all persistent browsing history entries from `<data_dir>/browser_history.json`.
#[must_use]
pub fn load_history_entries(data_dir: &Path) -> Vec<BrowserHistoryEntry> {
    let path = data_dir.join(ZBROWSER_HISTORY_FILENAME);
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<BrowserHistoryEntry>>(&raw).ok())
        .unwrap_or_default()
}

fn persist_history_entries(data_dir: &Path, list: &[BrowserHistoryEntry]) -> bool {
    let path = data_dir.join(ZBROWSER_HISTORY_FILENAME);
    if std::fs::create_dir_all(data_dir).is_ok()
        && let Ok(bytes) = serde_json::to_vec_pretty(list)
    {
        write_owner_only_atomic(&path, &bytes).is_ok()
    } else {
        false
    }
}

/// Records or increments a sanitized HTTP(S) visit with optional navigation referrer so
/// `zenko://history` can build real directed Obsidian-style browsing trail connections.
pub fn record_history_visit_with_referrer(
    data_dir: &Path,
    url: &str,
    title: &str,
    referrer: Option<&str>,
    visited_at: &str,
) -> bool {
    let Some(clean_url) = sanitize_history_url(url) else {
        return false;
    };
    let clean_ref = referrer
        .and_then(sanitize_history_url)
        .filter(|r| r != &clean_url)
        .unwrap_or_default();
    let search_query = extract_search_query_from_url(&clean_url).unwrap_or_default();
    let clean_title = title.trim();
    let mut list = load_history_entries(data_dir);

    if let Some(pos) = list.iter().position(|e| e.url == clean_url) {
        let mut entry = list.remove(pos);
        if !clean_title.is_empty() {
            entry.title = clean_title.to_string();
        }
        entry.visited_at = visited_at.to_string();
        entry.visit_count = entry.visit_count.saturating_add(1);
        if !search_query.is_empty() && entry.search_query.is_empty() {
            entry.search_query = search_query;
        }
        if !clean_ref.is_empty() {
            entry.referrer = clean_ref.clone();
            if !entry.linked_from.contains(&clean_ref) {
                entry.linked_from.push(clean_ref);
                if entry.linked_from.len() > 8 {
                    entry.linked_from.remove(0);
                }
            }
        }
        list.insert(0, entry);
    } else {
        let linked_from = if clean_ref.is_empty() {
            Vec::new()
        } else {
            vec![clean_ref.clone()]
        };
        list.insert(
            0,
            BrowserHistoryEntry {
                url: clean_url,
                title: clean_title.to_string(),
                visited_at: visited_at.to_string(),
                visit_count: 1,
                referrer: clean_ref,
                search_query,
                linked_from,
            },
        );
    }

    if list.len() > ZBROWSER_HISTORY_MAX_ENTRIES {
        list.truncate(ZBROWSER_HISTORY_MAX_ENTRIES);
    }
    persist_history_entries(data_dir, &list)
}

/// Records or increments a sanitized HTTP(S) visit in `<data_dir>/browser_history.json`
/// atomically with `0o600` permissions, newest-first and bounded to `ZBROWSER_HISTORY_MAX_ENTRIES`.
pub fn record_history_visit_with_timestamp(
    data_dir: &Path,
    url: &str,
    title: &str,
    visited_at: &str,
) -> bool {
    record_history_visit_with_referrer(data_dir, url, title, None, visited_at)
}

/// Removes a single URL node from `<data_dir>/browser_history.json` (and prunes dangling referrer links).
pub fn delete_history_url(data_dir: &Path, target_url: &str) -> bool {
    let trimmed = target_url.trim();
    if trimmed.is_empty() {
        return false;
    }
    let mut list = load_history_entries(data_dir);
    let before = list.len();
    list.retain(|e| e.url != trimmed);
    if list.len() == before {
        return false;
    }
    for e in &mut list {
        if e.referrer == trimmed {
            e.referrer.clear();
        }
        e.linked_from.retain(|r| r != trimmed);
    }
    persist_history_entries(data_dir, &list)
}

/// Removes every history node belonging to `host` (e.g. `example.com`) and returns the removed count.
pub fn delete_history_domain(data_dir: &Path, host: &str) -> usize {
    let needle = host.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return 0;
    }
    let mut list = load_history_entries(data_dir);
    let before = list.len();
    list.retain(|e| {
        extract_url_host(&e.url)
            .map(|h| h.to_ascii_lowercase() != needle)
            .unwrap_or(true)
    });
    let removed = before.saturating_sub(list.len());
    if removed > 0 {
        let _ = persist_history_entries(data_dir, &list);
    }
    removed
}

/// Clears all persistent browsing history atomically.
pub fn clear_all_history(data_dir: &Path) -> bool {
    persist_history_entries(data_dir, &[])
}

/// Builds the Obsidian Graph-style nodes & connections payload for `zenko://history`
/// (`page` nodes, `domain` hub nodes, `search` query nodes, and `trail` / `search` / `domain` edges).
#[must_use]
pub fn build_history_graph_payload(entries: &[BrowserHistoryEntry], max_pages: usize) -> Value {
    let cap = max_pages.clamp(1, 220);
    let slice = &entries[..entries.len().min(cap)];
    let mut nodes: Vec<Value> = Vec::with_capacity(slice.len() + 32);
    let mut edges: Vec<Value> = Vec::with_capacity(slice.len() * 2);
    let mut url_to_id: HashMap<&str, String> = HashMap::with_capacity(slice.len());
    let mut domain_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut search_nodes: HashMap<String, String> = HashMap::new();

    for (idx, e) in slice.iter().enumerate() {
        let pid = format!("p_{idx}");
        let host = extract_url_host(&e.url).unwrap_or_else(|| "web".to_string());
        *domain_counts.entry(host.clone()).or_insert(0) += 1;
        let query = if !e.search_query.is_empty() {
            e.search_query.clone()
        } else {
            extract_search_query_from_url(&e.url).unwrap_or_default()
        };
        let label = if !query.is_empty() {
            format!("? {query}")
        } else if !e.title.trim().is_empty() {
            e.title.trim().chars().take(48).collect()
        } else {
            host.clone()
        };
        url_to_id.insert(e.url.as_str(), pid.clone());
        nodes.push(json!({
            "id": pid,
            "kind": if query.is_empty() { "page" } else { "search_page" },
            "label": label,
            "title": e.title,
            "url": e.url,
            "domain": host,
            "search_query": query,
            "visits": e.visit_count.max(1),
            "visited_at": e.visited_at,
        }));
    }

    // Domain hub nodes (for domains with >= 2 visited pages or top hubs)
    let mut domain_hub_ids: HashMap<String, String> = HashMap::new();
    for (dom, cnt) in &domain_counts {
        if *cnt >= 2 {
            let hid = format!("d_{dom}");
            domain_hub_ids.insert(dom.clone(), hid.clone());
            nodes.push(json!({
                "id": hid,
                "kind": "domain",
                "label": dom,
                "title": format!("{dom} ({cnt} pages)"),
                "url": format!("https://{dom}"),
                "domain": dom,
                "search_query": "",
                "visits": *cnt,
                "visited_at": "",
            }));
        }
    }

    let mut seen_edges: HashSet<(String, String, &'static str)> = HashSet::new();
    for (idx, e) in slice.iter().enumerate() {
        let pid = format!("p_{idx}");
        let host = extract_url_host(&e.url).unwrap_or_else(|| "web".to_string());
        if let Some(dhid) = domain_hub_ids.get(&host)
            && seen_edges.insert((dhid.clone(), pid.clone(), "domain"))
        {
            edges.push(json!({ "source": dhid, "target": pid, "kind": "domain" }));
        }

        // Real navigation trail edges from recorded referrers
        let mut refs: Vec<&str> = e.linked_from.iter().map(String::as_str).collect();
        if !e.referrer.is_empty() && !refs.contains(&e.referrer.as_str()) {
            refs.push(e.referrer.as_str());
        }
        for r_url in refs {
            if let Some(src_id) = url_to_id.get(r_url)
                && src_id != &pid
                && seen_edges.insert((src_id.clone(), pid.clone(), "trail"))
            {
                edges.push(json!({ "source": src_id, "target": pid, "kind": "trail" }));
            }
        }

        // Link search query terms to result pages that share significant keywords
        let q = if !e.search_query.is_empty() {
            e.search_query.clone()
        } else {
            extract_search_query_from_url(&e.url).unwrap_or_default()
        };
        if !q.is_empty() {
            let q_key = q.to_ascii_lowercase();
            let next_q_idx = search_nodes.len();
            let sid = search_nodes
                .entry(q_key)
                .or_insert_with(|| {
                    let id = format!("q_{next_q_idx}");
                    nodes.push(json!({
                        "id": id,
                        "kind": "query",
                        "label": q.chars().take(36).collect::<String>(),
                        "title": format!("Search: {q}"),
                        "url": e.url,
                        "domain": host,
                        "search_query": q,
                        "visits": e.visit_count.max(1),
                        "visited_at": e.visited_at,
                    }));
                    id
                })
                .clone();
            if seen_edges.insert((sid.clone(), pid.clone(), "search")) {
                edges.push(json!({ "source": sid, "target": pid, "kind": "search" }));
            }
        }
    }

    // Temporal sequence trails between consecutive visits within the same day/session when no explicit referrer exists
    for pair in slice.windows(2).enumerate() {
        let (idx, win) = pair;
        let newer = &win[0];
        let older = &win[1];
        let same_day = newer.visited_at.get(..10) == older.visited_at.get(..10)
            && newer.visited_at.len() >= 10;
        if same_day && newer.referrer.is_empty() && newer.linked_from.is_empty() {
            let src = format!("p_{}", idx + 1);
            let dst = format!("p_{idx}");
            if seen_edges.insert((src.clone(), dst.clone(), "session")) {
                edges.push(json!({ "source": src, "target": dst, "kind": "session" }));
            }
        }
    }

    json!({
        "total_entries": entries.len(),
        "shown_pages": slice.len(),
        "domain_count": domain_counts.len(),
        "query_count": search_nodes.len(),
        "nodes": nodes,
        "edges": edges,
    })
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

    #[test]
    fn extract_search_query_and_graph_crud_work() {
        assert_eq!(
            extract_search_query_from_url("https://duckduckgo.com/?q=rust+webkit2gtk&t=h_").as_deref(),
            Some("rust webkit2gtk")
        );
        assert_eq!(
            extract_search_query_from_url("https://www.google.com/search?hl=en&q=zen%20browser").as_deref(),
            Some("zen browser")
        );
        assert!(extract_search_query_from_url("https://docs.rs/tokio").is_none());

        let dir = std::env::temp_dir().join(format!("zenko_hist_graph_{}", crate::new_id()));
        assert!(record_history_visit_with_referrer(
            &dir,
            "https://duckduckgo.com/?q=rust+async",
            "rust async at DuckDuckGo",
            None,
            "2026-12-27T10:00:00Z",
        ));
        assert!(record_history_visit_with_referrer(
            &dir,
            "https://docs.rs/tokio",
            "Tokio Docs",
            Some("https://duckduckgo.com/?q=rust+async"),
            "2026-12-27T10:01:00Z",
        ));
        assert!(record_history_visit_with_referrer(
            &dir,
            "https://docs.rs/serde",
            "Serde Docs",
            Some("https://docs.rs/tokio"),
            "2026-12-27T10:02:00Z",
        ));

        let entries = load_history_entries(&dir);
        assert_eq!(entries.len(), 3);
        let graph = build_history_graph_payload(&entries, 50);
        assert_eq!(graph["shown_pages"], 3);
        assert_eq!(graph["query_count"], 1);
        let edges = graph["edges"].as_array().expect("edges");
        assert!(edges.iter().any(|e| e["kind"] == "trail"));
        assert!(edges.iter().any(|e| e["kind"] == "domain"));
        assert!(edges.iter().any(|e| e["kind"] == "search"));

        // Delete a single URL and verify dangling referrer references are cleaned
        assert!(delete_history_url(&dir, "https://docs.rs/tokio"));
        let after_one = load_history_entries(&dir);
        assert_eq!(after_one.len(), 2);
        let serde_entry = after_one
            .iter()
            .find(|e| e.url == "https://docs.rs/serde")
            .expect("serde entry");
        assert!(serde_entry.referrer.is_empty());

        // Delete whole domain
        assert_eq!(delete_history_domain(&dir, "docs.rs"), 1);
        assert_eq!(load_history_entries(&dir).len(), 1);

        // Clear all
        assert!(clear_all_history(&dir));
        assert!(load_history_entries(&dir).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
