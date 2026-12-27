//! Shared persistent Bookmarks & Playlist-style Categories CRUD store (`0o600` atomic JSON)
//! used by standalone `zenko://bookmarks`, GTK left sidebar, and `BrowserManager`.

use crate::constants::{
    ZBROWSER_BOOKMARKS_FILENAME, ZBROWSER_BOOKMARK_CATEGORIES_FILENAME,
    ZBROWSER_DEFAULT_PINNED_SHORTCUTS, ZBROWSER_SHORTCUTS_FILENAME,
};
use crate::error::{BrowserError, Result};
use crate::history::current_utc_rfc3339;
use crate::types::{
    BookmarkBulkAction, BookmarkDuplicateGroup, BookmarkKind, BookmarkLinkCheckResult,
    BookmarkSortMode, BrowserBookmark,
};
use std::collections::{BTreeMap, HashSet};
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
    if let Some(existing) = list
        .iter_mut()
        .find(|b| !b.is_separator() && b.url.eq_ignore_ascii_case(&clean_url))
    {
        existing.title = clean_title;
        existing.folder = clean_cat;
        existing.tags = clean_tags;
        let out = existing.clone();
        save_bookmarks_list(data_dir, &list)?;
        return Ok(out);
    }

    let min_pos = list
        .iter()
        .filter(|b| normalize_category_name(&b.folder).eq_ignore_ascii_case(&clean_cat))
        .map(|b| b.position)
        .min()
        .unwrap_or(10);
    let mut bm = BrowserBookmark::new_link(
        format!("bm_{}", crate::new_id()),
        clean_title,
        clean_url,
        clean_cat,
        clean_tags,
        current_utc_rfc3339(),
    );
    bm.position = min_pos.saturating_sub(10);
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
    if !target.url.eq_ignore_ascii_case(&clean_url) {
        target.health_status.clear();
        target.health_detail.clear();
    }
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

/// Deletes a bookmark (or separator) by `id` or exact URL.
pub fn delete_bookmark_item(data_dir: &Path, id_or_url: &str) -> Result<bool> {
    let needle = id_or_url.trim();
    if needle.is_empty() {
        return Ok(false);
    }
    let mut list = load_bookmarks_store(data_dir);
    let before = list.len();
    list.retain(|b| b.id != needle && (b.is_separator() || !b.url.eq_ignore_ascii_case(needle)));
    let removed = list.len() != before;
    if removed {
        save_bookmarks_list(data_dir, &list)?;
    }
    Ok(removed)
}

fn renumber_folder_positions(list: &mut [BrowserBookmark], folder: &str) {
    let clean_folder = normalize_category_name(folder);
    let mut seq: i64 = 10;
    for bm in list.iter_mut() {
        if normalize_category_name(&bm.folder).eq_ignore_ascii_case(&clean_folder) {
            bm.position = seq;
            seq = seq.saturating_add(10);
        }
    }
}

/// Inserts a visual horizontal separator inside a bookmark folder (optionally after `after_id`).
pub fn add_bookmark_separator(
    data_dir: &Path,
    folder: &str,
    after_id: Option<&str>,
) -> Result<BrowserBookmark> {
    let clean_cat = normalize_category_name(folder);
    if !clean_cat.is_empty() {
        let _ = create_bookmark_category(data_dir, &clean_cat);
    }
    let mut list = load_bookmarks_store(data_dir);
    let sep = BrowserBookmark::new_separator(
        format!("bm_sep_{}", crate::new_id()),
        clean_cat.clone(),
        0,
        current_utc_rfc3339(),
    );
    let insert_idx = after_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|aid| list.iter().position(|b| b.id == aid).map(|idx| idx + 1))
        .unwrap_or(list.len());
    list.insert(insert_idx.min(list.len()), sep.clone());
    renumber_folder_positions(&mut list, &clean_cat);
    let out = list
        .iter()
        .find(|b| b.id == sep.id)
        .cloned()
        .unwrap_or(sep);
    save_bookmarks_list(data_dir, &list)?;
    Ok(out)
}

/// Toggles the `pinned` favorite flag on a bookmark by `id`.
pub fn toggle_bookmark_pin(data_dir: &Path, id: &str) -> Result<BrowserBookmark> {
    let clean_id = id.trim();
    let mut list = load_bookmarks_store(data_dir);
    let Some(target) = list.iter_mut().find(|b| b.id == clean_id && !b.is_separator()) else {
        return Err(BrowserError::NotFound(format!("bookmark `{clean_id}` not found")));
    };
    target.pinned = !target.pinned;
    let out = target.clone();
    save_bookmarks_list(data_dir, &list)?;
    Ok(out)
}

/// Toggles the `hidden` archive flag on a bookmark or separator by `id`.
pub fn toggle_bookmark_hidden(data_dir: &Path, id: &str) -> Result<BrowserBookmark> {
    let clean_id = id.trim();
    let mut list = load_bookmarks_store(data_dir);
    let Some(target) = list.iter_mut().find(|b| b.id == clean_id) else {
        return Err(BrowserError::NotFound(format!("bookmark `{clean_id}` not found")));
    };
    target.hidden = !target.hidden;
    let out = target.clone();
    save_bookmarks_list(data_dir, &list)?;
    Ok(out)
}

/// Records an open/visit on a bookmark by `id` or URL so `MostVisited` sorting stays accurate.
pub fn record_bookmark_visit(data_dir: &Path, id_or_url: &str) -> Result<bool> {
    let needle = id_or_url.trim();
    if needle.is_empty() {
        return Ok(false);
    }
    let mut list = load_bookmarks_store(data_dir);
    let Some(target) = list
        .iter_mut()
        .find(|b| !b.is_separator() && (b.id == needle || b.url.eq_ignore_ascii_case(needle)))
    else {
        return Ok(false);
    };
    target.visit_count = target.visit_count.saturating_add(1);
    target.last_opened_at = current_utc_rfc3339();
    save_bookmarks_list(data_dir, &list)?;
    Ok(true)
}

/// Reorders a bookmark or separator via drag-and-drop (optionally moving it into `target_folder`
/// and placing it immediately before `before_id`, or at the end of the folder when `None`).
pub fn reorder_bookmark(
    data_dir: &Path,
    id: &str,
    target_folder: Option<&str>,
    before_id: Option<&str>,
) -> Result<Vec<BrowserBookmark>> {
    let clean_id = id.trim();
    let mut list = load_bookmarks_store(data_dir);
    let Some(src_idx) = list.iter().position(|b| b.id == clean_id) else {
        return Err(BrowserError::NotFound(format!("bookmark `{clean_id}` not found")));
    };
    let mut item = list.remove(src_idx);
    let old_folder = normalize_category_name(&item.folder);
    let new_folder = match target_folder {
        Some(f) => {
            let clean = normalize_category_name(f);
            if !clean.is_empty() {
                let _ = create_bookmark_category(data_dir, &clean);
            }
            item.folder = clean.clone();
            clean
        }
        None => old_folder.clone(),
    };

    let dest_idx = before_id
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != clean_id)
        .and_then(|bid| list.iter().position(|b| b.id == bid))
        .unwrap_or(list.len());
    list.insert(dest_idx.min(list.len()), item);

    renumber_folder_positions(&mut list, &new_folder);
    if !old_folder.eq_ignore_ascii_case(&new_folder) {
        renumber_folder_positions(&mut list, &old_folder);
    }
    save_bookmarks_list(data_dir, &list)?;
    Ok(list)
}

/// Moves a bookmark one step up (`delta < 0`) or down (`delta > 0`) within its current folder.
pub fn move_bookmark_step(data_dir: &Path, id: &str, delta: i32) -> Result<bool> {
    if delta == 0 {
        return Ok(false);
    }
    let clean_id = id.trim();
    let mut list = load_bookmarks_store(data_dir);
    let Some(src_idx) = list.iter().position(|b| b.id == clean_id) else {
        return Ok(false);
    };
    let folder = normalize_category_name(&list[src_idx].folder);
    let sibling_indices: Vec<usize> = list
        .iter()
        .enumerate()
        .filter(|(_, b)| normalize_category_name(&b.folder).eq_ignore_ascii_case(&folder))
        .map(|(i, _)| i)
        .collect();
    let Some(pos_in_folder) = sibling_indices.iter().position(|&idx| idx == src_idx) else {
        return Ok(false);
    };
    let target_pos = match delta < 0 {
        true => pos_in_folder.saturating_sub(1),
        false => (pos_in_folder + 1).min(sibling_indices.len().saturating_sub(1)),
    };
    if target_pos == pos_in_folder {
        return Ok(false);
    }
    list.swap(sibling_indices[pos_in_folder], sibling_indices[target_pos]);
    renumber_folder_positions(&mut list, &folder);
    save_bookmarks_list(data_dir, &list)?;
    Ok(true)
}

/// Applies a multi-select bulk operation (`Delete`, `Pin`, `Unpin`, `Hide`, `Unhide`, `MoveToFolder`)
/// to all matching bookmark IDs in a single atomic write.
pub fn apply_bookmark_bulk_action(
    data_dir: &Path,
    ids: &[String],
    action: &BookmarkBulkAction,
) -> Result<usize> {
    let selected: HashSet<&str> = ids
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if selected.is_empty() {
        return Ok(0);
    }
    let mut list = load_bookmarks_store(data_dir);
    let mut affected = 0usize;
    match action {
        BookmarkBulkAction::Delete => {
            let before = list.len();
            list.retain(|b| !selected.contains(b.id.as_str()));
            affected = before.saturating_sub(list.len());
        }
        BookmarkBulkAction::Pin => {
            for bm in &mut list {
                if selected.contains(bm.id.as_str()) && !bm.is_separator() && !bm.pinned {
                    bm.pinned = true;
                    affected += 1;
                }
            }
        }
        BookmarkBulkAction::Unpin => {
            for bm in &mut list {
                if selected.contains(bm.id.as_str()) && bm.pinned {
                    bm.pinned = false;
                    affected += 1;
                }
            }
        }
        BookmarkBulkAction::Hide => {
            for bm in &mut list {
                if selected.contains(bm.id.as_str()) && !bm.hidden {
                    bm.hidden = true;
                    affected += 1;
                }
            }
        }
        BookmarkBulkAction::Unhide => {
            for bm in &mut list {
                if selected.contains(bm.id.as_str()) && bm.hidden {
                    bm.hidden = false;
                    affected += 1;
                }
            }
        }
        BookmarkBulkAction::MoveToFolder { folder } => {
            let clean_cat = normalize_category_name(folder);
            if !clean_cat.is_empty() {
                let _ = create_bookmark_category(data_dir, &clean_cat);
            }
            for bm in &mut list {
                if selected.contains(bm.id.as_str())
                    && !normalize_category_name(&bm.folder).eq_ignore_ascii_case(&clean_cat)
                {
                    bm.folder = clean_cat.clone();
                    affected += 1;
                }
            }
            if affected > 0 {
                renumber_folder_positions(&mut list, &clean_cat);
            }
        }
    }
    if affected > 0 {
        save_bookmarks_list(data_dir, &list)?;
    }
    Ok(affected)
}

/// Deterministic in-place sort for a bookmark slice according to `BookmarkSortMode`.
pub fn sort_bookmarks(items: &mut [BrowserBookmark], mode: BookmarkSortMode) {
    match mode {
        BookmarkSortMode::Manual => {
            items.sort_by(|a, b| a.position.cmp(&b.position));
        }
        BookmarkSortMode::TitleAsc => {
            items.sort_by(|a, b| {
                a.is_separator()
                    .cmp(&b.is_separator())
                    .then_with(|| {
                        a.title
                            .to_ascii_lowercase()
                            .cmp(&b.title.to_ascii_lowercase())
                    })
                    .then_with(|| a.url.to_ascii_lowercase().cmp(&b.url.to_ascii_lowercase()))
            });
        }
        BookmarkSortMode::MostVisited => {
            items.sort_by(|a, b| {
                a.is_separator()
                    .cmp(&b.is_separator())
                    .then_with(|| b.visit_count.cmp(&a.visit_count))
                    .then_with(|| b.last_opened_at.cmp(&a.last_opened_at))
                    .then_with(|| {
                        a.title
                            .to_ascii_lowercase()
                            .cmp(&b.title.to_ascii_lowercase())
                    })
            });
        }
        BookmarkSortMode::Newest => {
            items.sort_by(|a, b| {
                a.is_separator()
                    .cmp(&b.is_separator())
                    .then_with(|| b.created_at.cmp(&a.created_at))
                    .then_with(|| b.id.cmp(&a.id))
            });
        }
    }
}

/// Pure deterministic URL canonicalizer for duplicate bookmark detection (zero regex):
/// lowercases scheme & host, removes default ports (`:80`/`:443`), strips `#fragment`,
/// and trims redundant trailing `/` on root or non-root paths.
#[must_use]
pub fn canonical_bookmark_url(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_frag = trimmed.split('#').next().unwrap_or(trimmed);
    let Some((scheme, rest)) = without_frag.split_once("://") else {
        return without_frag.to_ascii_lowercase();
    };
    let scheme_lc = scheme.to_ascii_lowercase();
    let (authority, path_and_query) = match rest.find(['/', '?']) {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    let host_lc = authority.to_ascii_lowercase();
    let clean_host = match (scheme_lc.as_str(), host_lc.strip_suffix(":80"), host_lc.strip_suffix(":443")) {
        ("http", Some(h), _) => h,
        ("https", _, Some(h)) => h,
        _ => host_lc.as_str(),
    };
    let (path, query) = match path_and_query.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (path_and_query, None),
    };
    let clean_path = path.trim_end_matches('/');
    match query {
        Some(q) if !q.is_empty() => format!("{scheme_lc}://{clean_host}{clean_path}?{q}"),
        _ => format!("{scheme_lc}://{clean_host}{clean_path}"),
    }
}

/// Finds groups of bookmarks sharing the same canonical URL (excluding separators).
#[must_use]
pub fn find_duplicate_bookmarks(bookmarks: &[BrowserBookmark]) -> Vec<BookmarkDuplicateGroup> {
    let mut by_canon: BTreeMap<String, Vec<&BrowserBookmark>> = BTreeMap::new();
    for bm in bookmarks {
        if bm.kind == BookmarkKind::Separator || bm.url.trim().is_empty() {
            continue;
        }
        by_canon
            .entry(canonical_bookmark_url(&bm.url))
            .or_default()
            .push(bm);
    }
    let mut groups = Vec::new();
    for (canon, mut members) in by_canon {
        if members.len() < 2 {
            continue;
        }
        // Keep the highest-value primary (pinned > most visited > non-empty folder > earliest created).
        members.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.visit_count.cmp(&a.visit_count))
                .then_with(|| (!b.folder.is_empty()).cmp(&(!a.folder.is_empty())))
                .then_with(|| a.created_at.cmp(&b.created_at))
        });
        let keep_id = members[0].id.clone();
        let duplicate_ids = members[1..].iter().map(|m| m.id.clone()).collect();
        groups.push(BookmarkDuplicateGroup {
            canonical_url: canon,
            keep_id,
            duplicate_ids,
        });
    }
    groups
}

/// Merges duplicate bookmarks (preserving pinned flag, combined visit counts, and union of tags)
/// and deletes redundant copies atomically. Returns the number of removed duplicates.
pub fn deduplicate_bookmarks(data_dir: &Path) -> Result<usize> {
    let mut list = load_bookmarks_store(data_dir);
    let groups = find_duplicate_bookmarks(&list);
    if groups.is_empty() {
        return Ok(0);
    }
    let mut remove_ids: HashSet<String> = HashSet::new();
    for grp in &groups {
        let mut merged_pinned = false;
        let mut merged_visits = 0u32;
        let mut merged_tags: Vec<String> = Vec::new();
        let mut fallback_folder = String::new();
        for bm in &list {
            let is_member = bm.id == grp.keep_id || grp.duplicate_ids.iter().any(|d| d == &bm.id);
            if !is_member {
                continue;
            }
            merged_pinned |= bm.pinned;
            merged_visits = merged_visits.saturating_add(bm.visit_count);
            if fallback_folder.is_empty() && !bm.folder.trim().is_empty() {
                fallback_folder = bm.folder.clone();
            }
            for t in &bm.tags {
                if !merged_tags.iter().any(|e| e.eq_ignore_ascii_case(t)) {
                    merged_tags.push(t.clone());
                }
            }
        }
        if let Some(primary) = list.iter_mut().find(|b| b.id == grp.keep_id) {
            primary.pinned = merged_pinned;
            primary.visit_count = merged_visits;
            primary.tags = merged_tags;
            if primary.folder.trim().is_empty() && !fallback_folder.is_empty() {
                primary.folder = fallback_folder;
            }
        }
        for dup in &grp.duplicate_ids {
            remove_ids.insert(dup.clone());
        }
    }
    let before = list.len();
    list.retain(|b| !remove_ids.contains(&b.id));
    let removed = before.saturating_sub(list.len());
    if removed > 0 {
        save_bookmarks_list(data_dir, &list)?;
    }
    Ok(removed)
}

/// Persists native Rust link-checker health outcomes onto saved bookmarks.
pub fn apply_bookmark_health_results(
    data_dir: &Path,
    results: &[BookmarkLinkCheckResult],
) -> Result<usize> {
    if results.is_empty() {
        return Ok(0);
    }
    let mut list = load_bookmarks_store(data_dir);
    let mut updated = 0usize;
    for res in results {
        if let Some(bm) = list.iter_mut().find(|b| b.id == res.id) {
            bm.health_status = res.status.as_str().to_string();
            bm.health_detail = match &res.redirected_url {
                Some(target) if !target.is_empty() => format!("{} -> {}", res.http_status, target),
                _ => res.detail.clone(),
            };
            updated += 1;
        }
    }
    if updated > 0 {
        save_bookmarks_list(data_dir, &list)?;
    }
    Ok(updated)
}

/// Applies a permanent redirect update discovered by the native link checker.
pub fn apply_bookmark_redirect_fix(
    data_dir: &Path,
    id: &str,
    new_url: &str,
) -> Result<BrowserBookmark> {
    let clean_url = normalize_bookmark_url(new_url)?;
    let mut list = load_bookmarks_store(data_dir);
    let Some(target) = list.iter_mut().find(|b| b.id == id.trim() && !b.is_separator()) else {
        return Err(BrowserError::NotFound(format!("bookmark `{id}` not found")));
    };
    target.url = clean_url;
    target.health_status = "ok".into();
    target.health_detail = "Updated from redirect".into();
    let out = target.clone();
    save_bookmarks_list(data_dir, &list)?;
    Ok(out)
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

    #[test]
    fn bookmark_sidebar_power_ops_separators_reorder_bulk_sort_and_dedupe() {
        let dir = std::env::temp_dir().join(format!("zenko_bm_power_{}", crate::new_id()));
        let a = upsert_bookmark_item(&dir, "https://Rust-Lang.org:443/", "Rust", "Dev", vec!["sys".into()])
            .expect("a");
        let b = upsert_bookmark_item(&dir, "https://docs.rs/serde", "Serde", "Dev", vec!["json".into()])
            .expect("b");
        let sep = add_bookmark_separator(&dir, "Dev", Some(&a.id)).expect("sep");
        assert!(sep.is_separator());

        // Pin + hide + visit tracking
        let pinned = toggle_bookmark_pin(&dir, &b.id).expect("pin");
        assert!(pinned.pinned);
        assert!(record_bookmark_visit(&dir, &b.id).expect("visit"));
        assert!(record_bookmark_visit(&dir, &b.url).expect("visit2"));
        let hidden = toggle_bookmark_hidden(&dir, &a.id).expect("hide");
        assert!(hidden.hidden);

        // Reorder b before a and verify positions
        let reordered = reorder_bookmark(&dir, &b.id, Some("Dev"), Some(&a.id)).expect("reorder");
        let pos_b = reordered.iter().find(|x| x.id == b.id).map(|x| x.position);
        let pos_a = reordered.iter().find(|x| x.id == a.id).map(|x| x.position);
        assert!(pos_b < pos_a);
        assert!(move_bookmark_step(&dir, &b.id, 1).expect("step down"));

        // Sort modes
        let mut sorted = load_bookmarks_store(&dir);
        sort_bookmarks(&mut sorted, BookmarkSortMode::MostVisited);
        assert_eq!(sorted[0].id, b.id);
        assert_eq!(sorted[0].visit_count, 2);

        // Bulk unhide + move
        let n = apply_bookmark_bulk_action(&dir, &[a.id.clone()], &BookmarkBulkAction::Unhide)
            .expect("bulk unhide");
        assert_eq!(n, 1);

        // Duplicate canonicalization & merge
        assert_eq!(
            canonical_bookmark_url("HTTPS://Rust-Lang.org:443/#intro"),
            canonical_bookmark_url("https://rust-lang.org/")
        );
        let mut raw_list = load_bookmarks_store(&dir);
        let mut dup = BrowserBookmark::new_link(
            "bm_dup_1".into(),
            "Rust Duplicate".into(),
            "https://rust-lang.org#section".into(),
            String::new(),
            vec!["lang".into()],
            current_utc_rfc3339(),
        );
        dup.visit_count = 5;
        raw_list.push(dup);
        save_bookmarks_list(&dir, &raw_list).expect("save dup");

        let groups = find_duplicate_bookmarks(&load_bookmarks_store(&dir));
        assert_eq!(groups.len(), 1);
        assert_eq!(deduplicate_bookmarks(&dir).expect("dedupe"), 1);
        let after = load_bookmarks_store(&dir);
        let merged = after
            .iter()
            .find(|x| canonical_bookmark_url(&x.url) == "https://rust-lang.org")
            .expect("merged rust");
        assert_eq!(merged.visit_count, 5);
        assert!(merged.tags.iter().any(|t| t == "sys"));
        assert!(merged.tags.iter().any(|t| t == "lang"));

        // Health + redirect fix
        let h = apply_bookmark_health_results(
            &dir,
            &[BookmarkLinkCheckResult {
                id: b.id.clone(),
                url: b.url.clone(),
                status: crate::types::BookmarkLinkStatus::Redirect,
                http_status: 301,
                redirected_url: Some("https://docs.rs/serde/latest/serde/".into()),
                detail: "Moved Permanently".into(),
            }],
        )
        .expect("health");
        assert_eq!(h, 1);
        let fixed = apply_bookmark_redirect_fix(&dir, &b.id, "https://docs.rs/serde/latest/serde/")
            .expect("fix");
        assert_eq!(fixed.url, "https://docs.rs/serde/latest/serde/");
        assert_eq!(fixed.health_status, "ok");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
