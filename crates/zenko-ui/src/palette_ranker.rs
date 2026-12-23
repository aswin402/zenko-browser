//! Cross-platform Command Palette & Awesomebar deterministic fuzzy ranker
//! (`Ctrl+K` / `Cmd+K`, `@tabs`, `@bm`, `@history`, `@settings`, `>`).

use std::path::Path;
use zenko_browser_core::{
    AwesomebarPrefix, BrowserBookmark, BrowserHistoryEntry, BrowserWorkspace,
    ZBROWSER_BOOKMARKS_FILENAME, ZBROWSER_HISTORY_FILENAME, ZBROWSER_PALETTE_COMMANDS,
    fuzzy_match_score, parse_awesomebar_prefix,
};

/// Action kind executed when a Command Palette row is activated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteItemKind {
    SwitchTab(String),
    RunCommand(&'static str),
    SwitchWorkspace(String),
    OpenUrl(String),
    SubmitInput(String),
}

/// Ranked Command Palette candidate row displayed inside the floating `Ctrl+K` spotlight.
#[derive(Debug, Clone)]
pub struct PaletteItem {
    pub badge: String,
    pub title: String,
    pub subtitle: String,
    pub shortcut: String,
    pub score: i32,
    pub kind: PaletteItemKind,
}

/// Snapshot of an open tab supplied to the Command Palette ranker.
pub struct OpenTabSnapshot<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub url: &'a str,
    pub workspace_name: &'a str,
    pub is_active: bool,
}

/// Declarative Sidebar Right-Click Tab Power Menu action descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabContextAction {
    ToggleMute,
    ToggleSleep,
    Duplicate,
    CopyCleanLink,
    ReopenInContainer(&'static str),
    CloseOthers,
    CloseTab,
}

fn load_bookmarks_for_palette(data_dir: &Path) -> Vec<BrowserBookmark> {
    std::fs::read_to_string(data_dir.join(ZBROWSER_BOOKMARKS_FILENAME))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn load_history_for_palette(data_dir: &Path) -> Vec<BrowserHistoryEntry> {
    std::fs::read_to_string(data_dir.join(ZBROWSER_HISTORY_FILENAME))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Deterministically ranks open tabs, commands, workspaces, bookmarks, and history entries
/// for the Floating Command Palette and Awesomebar prefix filters (`@tabs`, `@bm`, `@history`,
/// `@settings`, `>`). Zero regex; pure weighted subsequence scoring.
pub fn rank_palette_items(
    raw_query: &str,
    tabs: &[OpenTabSnapshot<'_>],
    workspaces: &[BrowserWorkspace],
    data_dir: &Path,
    limit: usize,
) -> Vec<PaletteItem> {
    let (prefix, needle) = parse_awesomebar_prefix(raw_query);
    let mut out: Vec<PaletteItem> = Vec::with_capacity(32);

    let include_tabs = matches!(prefix, AwesomebarPrefix::None | AwesomebarPrefix::Tabs);
    let include_cmds = matches!(
        prefix,
        AwesomebarPrefix::None | AwesomebarPrefix::Commands | AwesomebarPrefix::Settings
    );
    let include_ws = matches!(prefix, AwesomebarPrefix::None | AwesomebarPrefix::Commands);
    let include_bm = matches!(prefix, AwesomebarPrefix::None | AwesomebarPrefix::Bookmarks);
    let include_hist = matches!(prefix, AwesomebarPrefix::None | AwesomebarPrefix::History);

    if include_tabs {
        for tab in tabs {
            let hay = format!("{} {} {}", tab.title, tab.url, tab.workspace_name);
            if let Some(base_score) = fuzzy_match_score(needle, &hay) {
                let boost = match (prefix == AwesomebarPrefix::Tabs, tab.is_active) {
                    (true, false) => 60,
                    (true, true) => 45,
                    (false, false) => 22,
                    (false, true) => 8,
                };
                out.push(PaletteItem {
                    badge: format!("TAB · {}", tab.workspace_name),
                    title: match tab.title.trim().is_empty() {
                        true => tab.url.to_string(),
                        false => tab.title.trim().to_string(),
                    },
                    subtitle: tab.url.to_string(),
                    shortcut: String::new(),
                    score: base_score + boost,
                    kind: PaletteItemKind::SwitchTab(tab.id.to_string()),
                });
            }
        }
    }

    if include_cmds {
        for cmd in ZBROWSER_PALETTE_COMMANDS {
            if prefix == AwesomebarPrefix::Settings && cmd.id != "open_settings" {
                continue;
            }
            let hay = format!("{} {} {}", cmd.label, cmd.category, cmd.keywords);
            if let Some(base_score) = fuzzy_match_score(needle, &hay) {
                let boost = match prefix {
                    AwesomebarPrefix::Commands | AwesomebarPrefix::Settings => 55,
                    _ => 18,
                };
                out.push(PaletteItem {
                    badge: cmd.category.to_ascii_uppercase(),
                    title: cmd.label.to_string(),
                    subtitle: String::new(),
                    shortcut: cmd.shortcut.to_string(),
                    score: base_score + boost,
                    kind: PaletteItemKind::RunCommand(cmd.id),
                });
            }
        }
    }

    if include_ws {
        for ws in workspaces {
            let hay = format!("workspace {} {}", ws.name, ws.default_container);
            if let Some(base_score) = fuzzy_match_score(needle, &hay) {
                out.push(PaletteItem {
                    badge: "SPACE".into(),
                    title: format!("Switch to Workspace: {}", ws.name),
                    subtitle: format!("Container: {}", ws.default_container),
                    shortcut: match ws.badge.as_str() {
                        "1" | "2" | "3" | "4" => format!("Ctrl+Alt+{}", ws.badge),
                        _ => String::new(),
                    },
                    score: base_score + 14,
                    kind: PaletteItemKind::SwitchWorkspace(ws.id.clone()),
                });
            }
        }
    }

    if include_bm && (!needle.is_empty() || prefix == AwesomebarPrefix::Bookmarks) {
        for bm in load_bookmarks_for_palette(data_dir).into_iter().take(120) {
            let hay = format!("{} {} {}", bm.title, bm.url, bm.folder);
            if let Some(base_score) = fuzzy_match_score(needle, &hay) {
                out.push(PaletteItem {
                    badge: "BOOKMARK".into(),
                    title: match bm.title.trim().is_empty() {
                        true => bm.url.clone(),
                        false => bm.title,
                    },
                    subtitle: bm.url.clone(),
                    shortcut: String::new(),
                    score: base_score + 12,
                    kind: PaletteItemKind::OpenUrl(bm.url),
                });
            }
        }
    }

    if include_hist && (!needle.is_empty() || prefix == AwesomebarPrefix::History) {
        for h in load_history_for_palette(data_dir).into_iter().take(120) {
            let hay = format!("{} {}", h.title, h.url);
            if let Some(base_score) = fuzzy_match_score(needle, &hay) {
                out.push(PaletteItem {
                    badge: "HISTORY".into(),
                    title: match h.title.trim().is_empty() {
                        true => h.url.clone(),
                        false => h.title,
                    },
                    subtitle: h.url.clone(),
                    shortcut: String::new(),
                    score: base_score + 6,
                    kind: PaletteItemKind::OpenUrl(h.url),
                });
            }
        }
    }

    out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
    out.truncate(limit.max(1));

    if prefix == AwesomebarPrefix::None && !needle.is_empty() {
        out.push(PaletteItem {
            badge: "GO".into(),
            title: format!("Open or search \"{needle}\""),
            subtitle: "Supports URLs, !bangs, and search".into(),
            shortcut: "Enter".into(),
            score: i32::MIN,
            kind: PaletteItemKind::SubmitInput(needle.to_string()),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_ranker_supports_prefix_filters_and_fuzzy_commands() {
        let dir = std::env::temp_dir().join(format!("zenko_pal_{}", zenko_browser_core::new_id()));
        let _ = std::fs::create_dir_all(&dir);
        let tabs = vec![
            OpenTabSnapshot {
                id: "wk-tab-1",
                title: "YouTube — Rust Async",
                url: "https://www.youtube.com/watch?v=123",
                workspace_name: "Personal",
                is_active: false,
            },
            OpenTabSnapshot {
                id: "wk-tab-2",
                title: "GitHub PRs",
                url: "https://github.com/pulls",
                workspace_name: "Work",
                is_active: true,
            },
        ];
        let ws = zenko_browser_core::WorkspaceStore::default();

        let tab_res = rank_palette_items("@tabs yt", &tabs, &ws.workspaces, &dir, 8);
        assert_eq!(tab_res.len(), 1);
        assert_eq!(
            tab_res[0].kind,
            PaletteItemKind::SwitchTab("wk-tab-1".to_string())
        );

        let cmd_res = rank_palette_items("> reader", &tabs, &[], &dir, 8);
        assert!(cmd_res
            .iter()
            .any(|i| matches!(i.kind, PaletteItemKind::RunCommand("reader_toggle"))));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
