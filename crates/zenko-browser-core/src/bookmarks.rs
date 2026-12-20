//! Shared persistent Bookmarks & Playlist-style Categories CRUD store (`0o600` atomic JSON)
//! used by standalone `zenko://bookmarks`, GTK left sidebar, and `BrowserManager`.

use crate::constants::{
    ZBROWSER_BOOKMARKS_FILENAME, ZBROWSER_BOOKMARK_CATEGORIES_FILENAME,
    ZBROWSER_DEFAULT_PINNED_SHORTCUTS, ZBROWSER_SHORTCUTS_FILENAME,
};
use crate::error::{BrowserError, Result};
use crate::history::current_utc_rfc3339;
use crate::types::BrowserBookmark;
use crate::vault::write_owner_only_atomic;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A Firefox-style pinned shortcut tile displayed on `zenko://home`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BrowserShortcut {
    pub id: String,
    pub title: String,
    pub url: String,
}

fn shortcuts_file(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_SHORTCUTS_FILENAME)
}

fn default_pinned_shortcuts() -> Vec<BrowserShortcut> {
    ZBROWSER_DEFAULT_PINNED_SHORTCUTS
        .iter()
        .enumerate()
        .map(|(i, &(title, url))| BrowserShortcut {
            id: format!("sc_default_{i}"),
            title: title.to_string(),
            url: url.to_string(),
        })
        .collect()
}

fn save_shortcuts_list(data_dir: &Path, list: &[BrowserShortcut]) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec_pretty(list)?;
    write_owner_only_atomic(&shortcuts_file(data_dir), &bytes)
}

/// Loads Firefox-style pinned shortcuts for `zenko://home`.
/// Returns curated starter shortcuts only when `browser_shortcuts.json` does not yet exist;
/// once saved (including when emptied by the user), the persisted list is authoritative.
pub fn load_pinned_shortcuts(data_dir: &Path) -> Vec<BrowserShortcut> {
    let path = shortcuts_file(data_dir);
    if !path.exists() {
        return default_pinned_shortcuts();
    }
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<BrowserShortcut>>(&raw).unwrap_or_default()
}

/// Creates or updates a pinned shortcut on `zenko://home` (0o600 atomic JSON).
pub fn upsert_pinned_shortcut(
    data_dir: &Path,
    id: Option<&str>,
    title: &str,
    url: &str,
) -> Result<BrowserShortcut> {
    let clean_url = normalize_bookmark_url(url)?;
    let clean_title = match title.trim() {
        "" => clean_url
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_start_matches("www.")
            .split('/')
            .next()
            .unwrap_or(&clean_url)
            .to_string(),
        t => t.to_string(),
    };

    let mut list = load_pinned_shortcuts(data_dir);
    let clean_id = id.map(str::trim).filter(|s| !s.is_empty());
    if let Some(target_id) = clean_id
        && let Some(existing) = list.iter_mut().find(|s| s.id == target_id)
    {
        existing.title = clean_title;
        existing.url = clean_url;
        let out = existing.clone();
        save_shortcuts_list(data_dir, &list)?;
        return Ok(out);
    }
    if let Some(existing) = list.iter_mut().find(|s| s.url.eq_ignore_ascii_case(&clean_url)) {
        existing.title = clean_title;
        let out = existing.clone();
        save_shortcuts_list(data_dir, &list)?;
        return Ok(out);
    }

    let item = BrowserShortcut {
        id: format!("sc_{}", crate::new_id()),
        title: clean_title,
        url: clean_url,
    };
    list.push(item.clone());
    save_shortcuts_list(data_dir, &list)?;
    Ok(item)
}

/// Removes a pinned shortcut by `id` or exact URL.
pub fn delete_pinned_shortcut(data_dir: &Path, id_or_url: &str) -> Result<bool> {
    let needle = id_or_url.trim();
    if needle.is_empty() {
        return Ok(false);
    }
    let mut list = load_pinned_shortcuts(data_dir);
    let before = list.len();
    list.retain(|s| s.id != needle && !s.url.eq_ignore_ascii_case(needle));
    let removed = list.len() != before;
    if removed {
        save_shortcuts_list(data_dir, &list)?;
    }
    Ok(removed)
}

fn bookmarks_file(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_BOOKMARKS_FILENAME)
}

fn categories_file(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_BOOKMARK_CATEGORIES_FILENAME)
}

fn normalize_category_name(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn normalize_bookmark_url(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(BrowserError::Tool("bookmark URL cannot be empty".into()));
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Ok(trimmed.to_string());
    }
    if trimmed.starts_with("localhost") || trimmed.starts_with("127.") || trimmed.starts_with("[::1]") {
        return Ok(format!("http://{trimmed}"));
    }
    if !trimmed.contains(char::is_whitespace) && trimmed.contains('.') {
        return Ok(format!("https://{trimmed}"));
    }
    Err(BrowserError::Tool(
        "bookmark URL must be a valid http(s):// address".into(),
    ))
}

fn save_bookmarks_list(data_dir: &Path, list: &[BrowserBookmark]) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec_pretty(list)?;
    write_owner_only_atomic(&bookmarks_file(data_dir), &bytes)
}

fn save_categories_list(data_dir: &Path, list: &[String]) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec_pretty(list)?;
    write_owner_only_atomic(&categories_file(data_dir), &bytes)
}

/// Loads all saved bookmarks from `browser_bookmarks.json`.
pub fn load_bookmarks_store(data_dir: &Path) -> Vec<BrowserBookmark> {
    let Ok(raw) = std::fs::read_to_string(bookmarks_file(data_dir)) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<BrowserBookmark>>(&raw).unwrap_or_default()
}

/// Loads all bookmark categories/playlists (merging explicit `browser_bookmark_categories.json`
/// entries with any non-empty `folder` values already present on bookmarks, case-insensitive dedup).
pub fn load_bookmark_categories(data_dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let explicit: Vec<String> = std::fs::read_to_string(categories_file(data_dir))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();

    for raw in explicit {
        let name = normalize_category_name(&raw);
        if !name.is_empty() && !out.iter().any(|c| c.eq_ignore_ascii_case(&name)) {
            out.push(name);
        }
    }
    for bm in load_bookmarks_store(data_dir) {
        let name = normalize_category_name(&bm.folder);
        if !name.is_empty() && !out.iter().any(|c| c.eq_ignore_ascii_case(&name)) {
            out.push(name);
        }
    }
    out
}

/// Creates a new category/playlist in `browser_bookmark_categories.json` (idempotent).
pub fn create_bookmark_category(data_dir: &Path, name: &str) -> Result<String> {
    let clean = normalize_category_name(name);
    if clean.is_empty() {
        return Err(BrowserError::Tool("category name cannot be empty".into()));
    }
    let mut cats = load_bookmark_categories(data_dir);
    if let Some(existing) = cats.iter().find(|c| c.eq_ignore_ascii_case(&clean)) {
        return Ok(existing.clone());
    }
    cats.push(clean.clone());
    save_categories_list(data_dir, &cats)?;
    Ok(clean)
}

/// Renames a category/playlist and migrates all bookmarks assigned to it.
pub fn rename_bookmark_category(data_dir: &Path, old_name: &str, new_name: &str) -> Result<String> {
    let old_clean = normalize_category_name(old_name);
    let new_clean = normalize_category_name(new_name);
    if old_clean.is_empty() || new_clean.is_empty() {
        return Err(BrowserError::Tool("category names cannot be empty".into()));
    }
    let mut cats = load_bookmark_categories(data_dir);
    let mut found = false;
    for cat in &mut cats {
        if cat.eq_ignore_ascii_case(&old_clean) {
            *cat = new_clean.clone();
            found = true;
        }
    }
    if !found {
        return Err(BrowserError::NotFound(format!("category `{old_clean}` not found")));
    }
    // Deduplicate in case `new_clean` already existed (merges playlists cleanly).
    let mut deduped: Vec<String> = Vec::with_capacity(cats.len());
    for c in cats {
        if !deduped.iter().any(|d| d.eq_ignore_ascii_case(&c)) {
            deduped.push(c);
        }
    }
    save_categories_list(data_dir, &deduped)?;

    let mut bms = load_bookmarks_store(data_dir);
    let mut changed = false;
    for bm in &mut bms {
        if normalize_category_name(&bm.folder).eq_ignore_ascii_case(&old_clean) {
            bm.folder = new_clean.clone();
            changed = true;
        }
    }
    if changed {
        save_bookmarks_list(data_dir, &bms)?;
    }
    Ok(new_clean)
}

/// Deletes a category/playlist. When `delete_bookmarks` is `false`, bookmarks inside it are
/// safely preserved as uncategorized (`folder = ""`); when `true`, those bookmarks are removed too.
pub fn delete_bookmark_category(
    data_dir: &Path,
    name: &str,
    delete_bookmarks: bool,
) -> Result<bool> {
    let clean = normalize_category_name(name);
    if clean.is_empty() {
        return Ok(false);
    }
    let mut cats = load_bookmark_categories(data_dir);
    let before = cats.len();
    cats.retain(|c| !c.eq_ignore_ascii_case(&clean));
    let removed_cat = cats.len() != before;
    save_categories_list(data_dir, &cats)?;

    let mut bms = load_bookmarks_store(data_dir);
    let mut changed = false;
    if delete_bookmarks {
        let bm_before = bms.len();
        bms.retain(|bm| !normalize_category_name(&bm.folder).eq_ignore_ascii_case(&clean));
        changed = bms.len() != bm_before;
    } else {
        for bm in &mut bms {
            if normalize_category_name(&bm.folder).eq_ignore_ascii_case(&clean) {
                bm.folder.clear();
                changed = true;
            }
        }
    }
    if changed {
        save_bookmarks_list(data_dir, &bms)?;
    }
    Ok(removed_cat || changed)
}

/// Creates (or updates by URL) a bookmark and ensures its category/playlist exists.
pub fn upsert_bookmark_item(
    data_dir: &Path,
    url: &str,
    title: &str,
    category: &str,
    tags: Vec<String>,
) -> Result<BrowserBookmark> {
    let clean_url = normalize_bookmark_url(url)?;
    let clean_cat = normalize_category_name(category);
    if !clean_cat.is_empty() {
        let _ = create_bookmark_category(data_dir, &clean_cat);
    }
    let clean_title = match title.trim() {
        "" => clean_url
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap_or(&clean_url)
            .to_string(),
        t => t.to_string(),
    };
    let clean_tags: Vec<String> = tags
        .into_iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();

    let mut list = load_bookmarks_store(data_dir);
    if let Some(existing) = list.iter_mut().find(|b| b.url.eq_ignore_ascii_case(&clean_url)) {
        existing.title = clean_title;
        existing.folder = clean_cat;
        existing.tags = clean_tags;
        let out = existing.clone();
        save_bookmarks_list(data_dir, &list)?;
        return Ok(out);
    }

    let bm = BrowserBookmark {
        id: format!("bm_{}", crate::new_id()),
        title: clean_title,
        url: clean_url,
        folder: clean_cat,
        tags: clean_tags,
        created_at: current_utc_rfc3339(),
    };
    list.insert(0, bm.clone());
    save_bookmarks_list(data_dir, &list)?;
    Ok(bm)
}

/// Updates an existing bookmark by `id` (title, URL, category/playlist, tags).
pub fn update_bookmark_item(
    data_dir: &Path,
    id: &str,
    url: &str,
    title: &str,
    category: &str,
    tags: Vec<String>,
) -> Result<BrowserBookmark> {
    let clean_id = id.trim();
    if clean_id.is_empty() {
        return Err(BrowserError::Tool("bookmark id cannot be empty".into()));
    }
    let clean_url = normalize_bookmark_url(url)?;
    let clean_cat = normalize_category_name(category);
    if !clean_cat.is_empty() {
        let _ = create_bookmark_category(data_dir, &clean_cat);
    }
    let clean_tags: Vec<String> = tags
        .into_iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();

    let mut list = load_bookmarks_store(data_dir);
    let Some(target) = list.iter_mut().find(|b| b.id == clean_id) else {
        return Err(BrowserError::NotFound(format!("bookmark `{clean_id}` not found")));
    };
    target.url = clean_url.clone();
    target.title = match title.trim() {
        "" => clean_url,
        t => t.to_string(),
    };
    target.folder = clean_cat;
    target.tags = clean_tags;
    let out = target.clone();
    save_bookmarks_list(data_dir, &list)?;
    Ok(out)
}

/// Deletes a bookmark by `id` or exact URL.
pub fn delete_bookmark_item(data_dir: &Path, id_or_url: &str) -> Result<bool> {
    let needle = id_or_url.trim();
    if needle.is_empty() {
        return Ok(false);
    }
    let mut list = load_bookmarks_store(data_dir);
    let before = list.len();
    list.retain(|b| b.id != needle && !b.url.eq_ignore_ascii_case(needle));
    let removed = list.len() != before;
    if removed {
        save_bookmarks_list(data_dir, &list)?;
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmark_and_category_playlist_crud_roundtrips_cleanly() {
        let dir = std::env::temp_dir().join(format!("zenko_bm_crud_{}", crate::new_id()));
        assert_eq!(create_bookmark_category(&dir, "  Rust   Reading ").expect("cat"), "Rust Reading");
        assert_eq!(create_bookmark_category(&dir, "Music").expect("cat2"), "Music");

        let bm = upsert_bookmark_item(
            &dir,
            "docs.rs/tokio",
            "Tokio",
            "Rust Reading",
            vec!["async".into(), "rust".into()],
        )
        .expect("create bm");
        assert_eq!(bm.url, "https://docs.rs/tokio");
        assert_eq!(bm.folder, "Rust Reading");

        let updated = update_bookmark_item(
            &dir,
            &bm.id,
            "https://tokio.rs/",
            "Tokio Home",
            "Rust Reading",
            vec!["runtime".into()],
        )
        .expect("update bm");
        assert_eq!(updated.title, "Tokio Home");
        assert_eq!(updated.url, "https://tokio.rs/");

        rename_bookmark_category(&dir, "Rust Reading", "Systems Dev").expect("rename cat");
        let cats = load_bookmark_categories(&dir);
        assert!(cats.iter().any(|c| c == "Systems Dev"));
        assert!(!cats.iter().any(|c| c == "Rust Reading"));
        let bms = load_bookmarks_store(&dir);
        assert_eq!(bms[0].folder, "Systems Dev");

        // Deleting category with delete_bookmarks=false preserves the bookmark as uncategorized.
        assert!(delete_bookmark_category(&dir, "Systems Dev", false).expect("del cat"));
        let bms_after = load_bookmarks_store(&dir);
        assert_eq!(bms_after.len(), 1);
        assert_eq!(bms_after[0].folder, "");

        assert!(delete_bookmark_item(&dir, &bm.id).expect("del bm"));
        assert!(load_bookmarks_store(&dir).is_empty());

        // Pinned shortcuts CRUD (seeds defaults when absent, persists edits/deletes cleanly)
        let defaults = load_pinned_shortcuts(&dir);
        assert!(!defaults.is_empty());
        let added = upsert_pinned_shortcut(&dir, None, "Linear", "linear.app").expect("add sc");
        assert_eq!(added.url, "https://linear.app");
        let edited = upsert_pinned_shortcut(&dir, Some(&added.id), "Linear App", "https://linear.app/inbox")
            .expect("edit sc");
        assert_eq!(edited.title, "Linear App");
        assert!(delete_pinned_shortcut(&dir, &added.id).expect("del sc"));
        assert!(!load_pinned_shortcuts(&dir).iter().any(|s| s.id == added.id));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
