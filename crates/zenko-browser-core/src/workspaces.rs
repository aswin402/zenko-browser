//! Declarative Workspaces, Essentials, Tab Folders, Multi-Account Containers, Per-Site Zoom
//! Memory, Custom `!Bangs`, Awesomebar Prefix Filters, and Fuzzy Scoring Engine (zero regex).

use crate::constants::{
    ZBROWSER_CUSTOM_BANGS_FILENAME, ZBROWSER_WORKSPACES_FILENAME, ZBROWSER_ZOOM_FILENAME,
    ZBROWSER_ZOOM_STEPS, find_browser_bang,
};
use crate::error::{BrowserError, Result};
use crate::privacy::extract_url_host;
use crate::vault::write_owner_only_atomic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Multi-Account Container descriptor (Firefox / Helium inspired, strictly 60/30/10 monochrome glyphs).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct BrowserContainerPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub badge: &'static str,
    pub ephemeral: bool,
    pub description: &'static str,
}

pub const ZBROWSER_CONTAINER_PRESETS: &[BrowserContainerPreset] = &[
    BrowserContainerPreset {
        id: "default",
        label: "Default",
        badge: "",
        ephemeral: false,
        description: "Primary browser storage & cookies",
    },
    BrowserContainerPreset {
        id: "personal",
        label: "Personal",
        badge: "P",
        ephemeral: false,
        description: "Isolated cookie jar for personal accounts",
    },
    BrowserContainerPreset {
        id: "work",
        label: "Work",
        badge: "W",
        ephemeral: false,
        description: "Isolated cookie jar for work email, Slack, and tools",
    },
    BrowserContainerPreset {
        id: "dev",
        label: "Dev",
        badge: "D",
        ephemeral: false,
        description: "Isolated storage for staging apps & developer test logins",
    },
    BrowserContainerPreset {
        id: "banking",
        label: "Banking",
        badge: "B",
        ephemeral: false,
        description: "Isolated container for financial portals",
    },
    BrowserContainerPreset {
        id: "ephemeral",
        label: "Temporary",
        badge: "T",
        ephemeral: true,
        description: "In-memory ephemeral jar discarded immediately on tab close",
    },
];

pub fn find_container_preset(id: &str) -> &'static BrowserContainerPreset {
    let needle = id.trim().to_ascii_lowercase();
    ZBROWSER_CONTAINER_PRESETS
        .iter()
        .find(|c| c.id == needle)
        .unwrap_or(&ZBROWSER_CONTAINER_PRESETS[0])
}

/// Default starter Zen-style Workspaces (zero hardcoding in UI layers).
#[derive(Debug, Clone, Copy)]
pub struct DefaultWorkspaceSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub badge: &'static str,
    pub default_container: &'static str,
}

pub const ZBROWSER_DEFAULT_WORKSPACES: &[DefaultWorkspaceSpec] = &[
    DefaultWorkspaceSpec {
        id: "ws_personal",
        name: "Personal",
        badge: "1",
        default_container: "default",
    },
    DefaultWorkspaceSpec {
        id: "ws_work",
        name: "Work",
        badge: "2",
        default_container: "work",
    },
    DefaultWorkspaceSpec {
        id: "ws_dev",
        name: "Dev",
        badge: "3",
        default_container: "dev",
    },
    DefaultWorkspaceSpec {
        id: "ws_research",
        name: "Research",
        badge: "4",
        default_container: "default",
    },
];

/// Permanent sidebar Essential pinned site (shared across every workspace, Zen-style).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceEssential {
    pub id: String,
    pub title: String,
    pub url: String,
}

/// Collapsible Tab Folder inside a workspace sidebar (Zen-style).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TabFolder {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub collapsed: bool,
    #[serde(default)]
    pub tab_urls: Vec<String>,
}

/// Workspace context isolating active sidebar tabs & default container.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BrowserWorkspace {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub badge: String,
    #[serde(default = "default_container_id")]
    pub default_container: String,
    #[serde(default)]
    pub folders: Vec<TabFolder>,
}

fn default_container_id() -> String {
    "default".to_string()
}

/// Persisted store for Workspaces, shared Essentials, and active workspace ID.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceStore {
    #[serde(default)]
    pub active_workspace_id: String,
    #[serde(default)]
    pub workspaces: Vec<BrowserWorkspace>,
    #[serde(default)]
    pub essentials: Vec<WorkspaceEssential>,
}

impl Default for WorkspaceStore {
    fn default() -> Self {
        let workspaces: Vec<BrowserWorkspace> = ZBROWSER_DEFAULT_WORKSPACES
            .iter()
            .map(|spec| BrowserWorkspace {
                id: spec.id.to_string(),
                name: spec.name.to_string(),
                badge: spec.badge.to_string(),
                default_container: spec.default_container.to_string(),
                folders: Vec::new(),
            })
            .collect();
        let active_workspace_id = workspaces
            .first()
            .map(|w| w.id.clone())
            .unwrap_or_else(|| "ws_personal".to_string());
        let essentials = vec![
            WorkspaceEssential {
                id: "ess_gh".into(),
                title: "GitHub".into(),
                url: "https://github.com".into(),
            },
            WorkspaceEssential {
                id: "ess_yt".into(),
                title: "YouTube".into(),
                url: "https://www.youtube.com".into(),
            },
            WorkspaceEssential {
                id: "ess_mdn".into(),
                title: "MDN".into(),
                url: "https://developer.mozilla.org".into(),
            },
        ];
        Self {
            active_workspace_id,
            workspaces,
            essentials,
        }
    }
}

fn workspaces_file(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_WORKSPACES_FILENAME)
}

pub fn load_workspace_store(data_dir: &Path) -> WorkspaceStore {
    let path = workspaces_file(data_dir);
    let mut store = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<WorkspaceStore>(&raw).ok())
        .unwrap_or_default();
    if store.workspaces.is_empty() {
        store = WorkspaceStore::default();
    }
    if !store
        .workspaces
        .iter()
        .any(|w| w.id == store.active_workspace_id)
    {
        store.active_workspace_id = store
            .workspaces
            .first()
            .map(|w| w.id.clone())
            .unwrap_or_else(|| "ws_personal".to_string());
    }
    store
}

pub fn save_workspace_store(data_dir: &Path, store: &WorkspaceStore) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec_pretty(store)?;
    write_owner_only_atomic(&workspaces_file(data_dir), &bytes)
}

impl WorkspaceStore {
    pub fn active_workspace(&self) -> Option<&BrowserWorkspace> {
        self.workspaces
            .iter()
            .find(|w| w.id == self.active_workspace_id)
            .or_else(|| self.workspaces.first())
    }

    pub fn add_workspace(&mut self, name: &str, default_container: &str) -> Result<BrowserWorkspace> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(BrowserError::Config("workspace name cannot be empty".into()));
        }
        let next_num = (self.workspaces.len() + 1).to_string();
        let container = find_container_preset(default_container).id.to_string();
        let ws = BrowserWorkspace {
            id: format!("ws_{}", crate::new_id()),
            name: trimmed.chars().take(24).collect(),
            badge: next_num,
            default_container: container,
            folders: Vec::new(),
        };
        self.workspaces.push(ws.clone());
        Ok(ws)
    }

    pub fn rename_workspace(&mut self, id: &str, new_name: &str) -> bool {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return false;
        }
        let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == id) else {
            return false;
        };
        ws.name = trimmed.chars().take(24).collect();
        true
    }

    pub fn delete_workspace(&mut self, id: &str) -> bool {
        if self.workspaces.len() <= 1 {
            return false;
        }
        let before = self.workspaces.len();
        self.workspaces.retain(|w| w.id != id);
        if self.workspaces.len() == before {
            return false;
        }
        if self.active_workspace_id == id {
            self.active_workspace_id = self
                .workspaces
                .first()
                .map(|w| w.id.clone())
                .unwrap_or_default();
        }
        true
    }

    pub fn toggle_essential(&mut self, title: &str, url: &str) -> bool {
        let trimmed = url.trim();
        if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
            return false;
        }
        if let Some(pos) = self
            .essentials
            .iter()
            .position(|e| e.url.eq_ignore_ascii_case(trimmed))
        {
            self.essentials.remove(pos);
            return false;
        }
        if self.essentials.len() >= 12 {
            self.essentials.pop();
        }
        let clean_title = match title.trim() {
            "" => extract_url_host(trimmed).unwrap_or_else(|| "Site".into()),
            t => t.chars().take(20).collect(),
        };
        self.essentials.push(WorkspaceEssential {
            id: format!("ess_{}", crate::new_id()),
            title: clean_title,
            url: trimmed.to_string(),
        });
        true
    }

    pub fn is_essential(&self, url: &str) -> bool {
        let trimmed = url.trim();
        self.essentials
            .iter()
            .any(|e| e.url.eq_ignore_ascii_case(trimmed))
    }

    pub fn create_folder(&mut self, workspace_id: &str, name: &str) -> Option<TabFolder> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return None;
        }
        let ws = self.workspaces.iter_mut().find(|w| w.id == workspace_id)?;
        let folder = TabFolder {
            id: format!("tf_{}", crate::new_id()),
            name: trimmed.chars().take(28).collect(),
            collapsed: false,
            tab_urls: Vec::new(),
        };
        ws.folders.push(folder.clone());
        Some(folder)
    }

    pub fn toggle_folder_collapsed(&mut self, workspace_id: &str, folder_id: &str) -> bool {
        let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == workspace_id) else {
            return false;
        };
        let Some(f) = ws.folders.iter_mut().find(|f| f.id == folder_id) else {
            return false;
        };
        f.collapsed = !f.collapsed;
        true
    }
}

/// Per-site Zoom Memory store (`~/.zenko/browser_zoom.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ZoomMemoryStore {
    #[serde(default)]
    pub host_zooms: BTreeMap<String, f64>,
}

fn zoom_file(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_ZOOM_FILENAME)
}

pub fn load_zoom_memory(data_dir: &Path) -> ZoomMemoryStore {
    std::fs::read_to_string(zoom_file(data_dir))
        .ok()
        .and_then(|raw| serde_json::from_str::<ZoomMemoryStore>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_zoom_memory(data_dir: &Path, store: &ZoomMemoryStore) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec_pretty(store)?;
    write_owner_only_atomic(&zoom_file(data_dir), &bytes)
}

impl ZoomMemoryStore {
    pub fn get_for_url(&self, url: &str) -> f64 {
        let Some(host) = extract_url_host(url) else {
            return 1.0;
        };
        self.host_zooms
            .get(&host)
            .copied()
            .filter(|z| z.is_finite() && *z >= 0.5 && *z <= 2.5)
            .unwrap_or(1.0)
    }

    pub fn set_for_url(&mut self, url: &str, zoom: f64) -> Option<String> {
        let host = extract_url_host(url)?;
        let clamped = (zoom.clamp(0.5, 2.5) * 100.0).round() / 100.0;
        if (clamped - 1.0).abs() < 0.005 {
            self.host_zooms.remove(&host);
        } else {
            self.host_zooms.insert(host.clone(), clamped);
        }
        Some(host)
    }
}

/// Deterministic step up (`delta > 0`), step down (`delta < 0`), or reset (`delta == 0`)
/// over the sorted `ZBROWSER_ZOOM_STEPS` table (zero float drift).
pub fn step_zoom_level(current: f64, delta: i8) -> f64 {
    if delta == 0 || !current.is_finite() {
        return 1.0;
    }
    let eps = 0.015;
    if delta > 0 {
        ZBROWSER_ZOOM_STEPS
            .iter()
            .copied()
            .find(|&step| step > current + eps)
            .unwrap_or(*ZBROWSER_ZOOM_STEPS.last().unwrap_or(&2.5))
    } else {
        ZBROWSER_ZOOM_STEPS
            .iter()
            .rev()
            .copied()
            .find(|&step| step < current - eps)
            .unwrap_or(*ZBROWSER_ZOOM_STEPS.first().unwrap_or(&0.5))
    }
}

/// User-defined custom `!bang` shortcut (`~/.zenko/browser_custom_bangs.json`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomBang {
    pub tag: String,
    pub label: String,
    pub query_template: String,
    pub home_url: String,
}

fn custom_bangs_file(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_CUSTOM_BANGS_FILENAME)
}

pub fn load_custom_bangs(data_dir: &Path) -> Vec<CustomBang> {
    std::fs::read_to_string(custom_bangs_file(data_dir))
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<CustomBang>>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_custom_bangs(data_dir: &Path, bangs: &[CustomBang]) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec_pretty(bangs)?;
    write_owner_only_atomic(&custom_bangs_file(data_dir), &bytes)
}

pub fn upsert_custom_bang(
    data_dir: &Path,
    tag: &str,
    label: &str,
    query_template: &str,
    home_url: &str,
) -> Result<CustomBang> {
    let norm_tag: String = tag
        .trim()
        .trim_start_matches('!')
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(24)
        .collect();
    let tpl = query_template.trim();
    if norm_tag.is_empty() || !(tpl.starts_with("https://") || tpl.starts_with("http://")) {
        return Err(BrowserError::Config(
            "custom bang requires an alphanumeric tag and http(s) query template".into(),
        ));
    }
    let clean_home = match home_url.trim() {
        h if h.starts_with("https://") || h.starts_with("http://") => h.to_string(),
        _ => extract_url_host(tpl)
            .map(|host| format!("https://{host}/"))
            .unwrap_or_else(|| tpl.to_string()),
    };
    let clean_label = match label.trim() {
        "" => norm_tag.clone(),
        l => l.chars().take(36).collect(),
    };
    let item = CustomBang {
        tag: norm_tag.clone(),
        label: clean_label,
        query_template: tpl.to_string(),
        home_url: clean_home,
    };
    let mut list = load_custom_bangs(data_dir);
    if let Some(existing) = list.iter_mut().find(|b| b.tag == norm_tag) {
        *existing = item.clone();
    } else {
        list.push(item.clone());
    }
    list.sort_by(|a, b| a.tag.cmp(&b.tag));
    save_custom_bangs(data_dir, &list)?;
    Ok(item)
}

pub fn delete_custom_bang(data_dir: &Path, tag: &str) -> Result<bool> {
    let norm = tag.trim().trim_start_matches('!').to_ascii_lowercase();
    let mut list = load_custom_bangs(data_dir);
    let before = list.len();
    list.retain(|b| b.tag != norm);
    if list.len() == before {
        return Ok(false);
    }
    save_custom_bangs(data_dir, &list)?;
    Ok(true)
}

/// Resolves a `!bang` tag against user custom bangs first, then the sorted 100+ built-in bang table.
pub fn resolve_bang_template(tag: &str, custom: &[CustomBang]) -> Option<(String, String)> {
    let norm = tag.trim().trim_start_matches('!').to_ascii_lowercase();
    if norm.is_empty() {
        return None;
    }
    if let Some(cb) = custom.iter().find(|b| b.tag == norm) {
        return Some((cb.query_template.clone(), cb.home_url.clone()));
    }
    find_browser_bang(&norm).map(|b| (b.query_template.to_string(), b.home_url.to_string()))
}

/// Firefox-style Awesomebar & Command Palette filter prefix (`@tabs`, `@bookmarks`, `@history`, `@settings`, `>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AwesomebarPrefix {
    None,
    Tabs,
    Bookmarks,
    History,
    Settings,
    Commands,
}

/// Parses an Awesomebar / Command Palette query into `(AwesomebarPrefix, remainder)`.
pub fn parse_awesomebar_prefix(raw: &str) -> (AwesomebarPrefix, &str) {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('>') {
        return (AwesomebarPrefix::Commands, rest.trim());
    }
    if let Some(rest) = trimmed.strip_prefix('%') {
        return (AwesomebarPrefix::Tabs, rest.trim());
    }
    let Some(at_rest) = trimmed.strip_prefix('@') else {
        return (AwesomebarPrefix::None, trimmed);
    };
    let (token, tail) = match at_rest.find(char::is_whitespace) {
        Some(idx) => (&at_rest[..idx], at_rest[idx..].trim()),
        None => (at_rest, ""),
    };
    let prefix = match token.to_ascii_lowercase().as_str() {
        "t" | "tab" | "tabs" => AwesomebarPrefix::Tabs,
        "b" | "bm" | "bookmark" | "bookmarks" => AwesomebarPrefix::Bookmarks,
        "h" | "hist" | "history" => AwesomebarPrefix::History,
        "s" | "set" | "setting" | "settings" => AwesomebarPrefix::Settings,
        "c" | "cmd" | "command" | "commands" => AwesomebarPrefix::Commands,
        _ => return (AwesomebarPrefix::None, trimmed),
    };
    (prefix, tail)
}

/// Deterministic weighted subsequence fuzzy matcher (zero regex):
/// Rewards exact prefix match, word-boundary starts (` `, `-`, `_`, `/`, `.`), consecutive streaks,
/// and shorter candidate spans. Returns `None` if not all query chars appear in order.
pub fn fuzzy_match_score(query: &str, candidate: &str) -> Option<i32> {
    let q: Vec<char> = query
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if q.is_empty() {
        return Some(0);
    }
    let cand_chars: Vec<char> = candidate.chars().collect();
    if cand_chars.len() < q.len() {
        return None;
    }

    let mut qi = 0usize;
    let mut score: i32 = 0;
    let mut streak: i32 = 0;
    let mut prev_sep = true;
    let mut first_match: Option<usize> = None;

    for (ci, &ch) in cand_chars.iter().enumerate() {
        let lower = ch.to_ascii_lowercase();
        let is_sep = matches!(ch, ' ' | '-' | '_' | '/' | '.' | ':' | '|');
        let is_camel = ch.is_ascii_uppercase() && ci > 0 && cand_chars[ci - 1].is_ascii_lowercase();
        if qi < q.len() && lower == q[qi] {
            if first_match.is_none() {
                first_match = Some(ci);
                if ci == 0 {
                    score += 40;
                }
            }
            streak += 1;
            score += 12 + streak * 6;
            if prev_sep || is_camel {
                score += 18;
            }
            qi += 1;
        } else {
            streak = 0;
        }
        prev_sep = is_sep;
    }

    if qi != q.len() {
        return None;
    }
    // Prefer tighter candidates and earlier matches
    let start_penalty = first_match.unwrap_or(0) as i32;
    let len_penalty = (cand_chars.len().saturating_sub(q.len())).min(80) as i32;
    Some(score - start_penalty * 2 - len_penalty / 2)
}

/// Declarative Floating Command Palette (`Ctrl+K`) action descriptor.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct PaletteCommandDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub shortcut: &'static str,
    pub keywords: &'static str,
}

pub const ZBROWSER_PALETTE_COMMANDS: &[PaletteCommandDescriptor] = &[
    PaletteCommandDescriptor {
        id: "new_tab",
        label: "New Tab",
        category: "Tabs",
        shortcut: "Ctrl+T",
        keywords: "open create blank home",
    },
    PaletteCommandDescriptor {
        id: "open_history",
        label: "Open History Graph (Obsidian Visual Map)",
        category: "Navigation",
        shortcut: "Ctrl+H",
        keywords: "history graph obsidian nodes trail visits search",
    },
    PaletteCommandDescriptor {
        id: "reopen_closed_tab",
        label: "Reopen Closed Tab",
        category: "Tabs",
        shortcut: "Ctrl+Shift+T",
        keywords: "undo restore previous tab",
    },
    PaletteCommandDescriptor {
        id: "duplicate_tab",
        label: "Duplicate Active Tab",
        category: "Tabs",
        shortcut: "",
        keywords: "clone copy tab",
    },
    PaletteCommandDescriptor {
        id: "compact_toggle",
        label: "Toggle Compact Mode (Auto-Hide Chrome)",
        category: "Layout",
        shortcut: "Ctrl+Alt+C",
        keywords: "focus zen frameless hide sidebar topbar",
    },
    PaletteCommandDescriptor {
        id: "toggle_sidebar",
        label: "Pin / Auto-Hide Left Sidebar",
        category: "Layout",
        shortcut: "Ctrl+B",
        keywords: "panel vertical tabs pin hover",
    },
    PaletteCommandDescriptor {
        id: "reader_toggle",
        label: "Toggle Native Reader Mode",
        category: "Reading",
        shortcut: "F9",
        keywords: "speedreader article clean typography",
    },
    PaletteCommandDescriptor {
        id: "shield_popover",
        label: "Open Zenko Shield Panel (Site Controls)",
        category: "Privacy",
        shortcut: "Ctrl+Shift+E",
        keywords: "adblock tracker pause allowlist youtube",
    },
    PaletteCommandDescriptor {
        id: "copy_clean_link",
        label: "Copy Clean Link (Strip Tracking Params)",
        category: "Privacy",
        shortcut: "Ctrl+Shift+C",
        keywords: "url utm fbclid share helium firefox",
    },
    PaletteCommandDescriptor {
        id: "mute_tab",
        label: "Mute / Unmute Active Tab Audio",
        category: "Media",
        shortcut: "Ctrl+M",
        keywords: "sound silence speaker video",
    },
    PaletteCommandDescriptor {
        id: "hover_inspector",
        label: "Toggle Hover Inspector, Spacing & Font Finder",
        category: "Studio",
        shortcut: "Ctrl+Shift+X",
        keywords: "hoverify inspeck font finder measure css spacing typography inspect edit",
    },
    PaletteCommandDescriptor {
        id: "pixel_eyedropper",
        label: "Pick Pixel Color (Native Eyedropper)",
        category: "Studio",
        shortcut: "Ctrl+Shift+P",
        keywords: "colorzilla planify color picker hex rgb hsl oklch swatch eyedropper",
    },
    PaletteCommandDescriptor {
        id: "studio_tech",
        label: "Detect Website Tech Stack",
        category: "Studio",
        shortcut: "",
        keywords: "wappalyzer technology detector react nextjs tailwind framework stack",
    },
    PaletteCommandDescriptor {
        id: "studio_seo",
        label: "Run SEO & Meta Audit",
        category: "Studio",
        shortcut: "",
        keywords: "seo pro meta title description headings canonical opengraph schema",
    },
    PaletteCommandDescriptor {
        id: "studio_palette",
        label: "Extract Page Color Palette & OKLCH",
        category: "Studio",
        shortcut: "",
        keywords: "colors palette css variables contrast wcag swatches",
    },
    PaletteCommandDescriptor {
        id: "studio_assets",
        label: "Extract & Download Page Images / SVGs",
        category: "Studio",
        shortcut: "",
        keywords: "imageye image downloader svg picture assets media export",
    },
    PaletteCommandDescriptor {
        id: "sleep_tab",
        label: "Sleep / Unload Active Tab (Free RAM)",
        category: "Memory",
        shortcut: "",
        keywords: "hibernate suspend unload ram",
    },
    PaletteCommandDescriptor {
        id: "screenshot_visible",
        label: "Capture Visible Screenshot (Save & Copy)",
        category: "Capture",
        shortcut: "Ctrl+Shift+S",
        keywords: "snap png clipboard viewport firefox",
    },
    PaletteCommandDescriptor {
        id: "screenshot_full",
        label: "Capture Full-Page Screenshot (Auto-Scroll & Reveal)",
        category: "Capture",
        shortcut: "Ctrl+Shift+A",
        keywords: "fullpage scroll reveal animations lazy capture png",
    },
    PaletteCommandDescriptor {
        id: "screenshot_full_instant",
        label: "Capture Full-Page Screenshot (Fast Snapshot)",
        category: "Capture",
        shortcut: "",
        keywords: "fullpage fast instant png",
    },
    PaletteCommandDescriptor {
        id: "container_personal",
        label: "New Tab in Personal Container",
        category: "Containers",
        shortcut: "",
        keywords: "firefox multi-account isolated cookie jar",
    },
    PaletteCommandDescriptor {
        id: "container_work",
        label: "New Tab in Work Container",
        category: "Containers",
        shortcut: "",
        keywords: "firefox multi-account isolated cookie jar",
    },
    PaletteCommandDescriptor {
        id: "container_dev",
        label: "New Tab in Dev Container",
        category: "Containers",
        shortcut: "",
        keywords: "firefox multi-account staging test isolated",
    },
    PaletteCommandDescriptor {
        id: "container_banking",
        label: "New Tab in Banking Container",
        category: "Containers",
        shortcut: "",
        keywords: "finance isolated cookie jar",
    },
    PaletteCommandDescriptor {
        id: "container_ephemeral",
        label: "New Ephemeral Temporary Container Tab",
        category: "Containers",
        shortcut: "",
        keywords: "incognito private disposable temporary",
    },
    PaletteCommandDescriptor {
        id: "open_bookmarks",
        label: "Toggle Bookmarks Sidebar",
        category: "Navigation",
        shortcut: "Ctrl+Shift+O",
        keywords: "favorites folders categories",
    },
    PaletteCommandDescriptor {
        id: "open_settings",
        label: "Open Browser Settings",
        category: "Navigation",
        shortcut: "Ctrl+,",
        keywords: "preferences theme fonts icons shield bangs",
    },
    PaletteCommandDescriptor {
        id: "find_open",
        label: "Find in Page",
        category: "Navigation",
        shortcut: "Ctrl+F",
        keywords: "search text highlight",
    },
    PaletteCommandDescriptor {
        id: "devtools",
        label: "Toggle Zenko DevTools & Inspect Element",
        category: "Developer",
        shortcut: "F12",
        keywords: "console inspect element network elements devtools",
    },
    PaletteCommandDescriptor {
        id: "zoom_in",
        label: "Zoom In (Remembered Per Site)",
        category: "View",
        shortcut: "Ctrl++",
        keywords: "scale larger font",
    },
    PaletteCommandDescriptor {
        id: "zoom_out",
        label: "Zoom Out (Remembered Per Site)",
        category: "View",
        shortcut: "Ctrl+-",
        keywords: "scale smaller font",
    },
    PaletteCommandDescriptor {
        id: "vault_autofill",
        label: "Fill Saved Login (Origin-Verified Vault)",
        category: "Vault",
        shortcut: "Ctrl+Shift+L",
        keywords: "password login credentials autofill vault fill",
    },
    PaletteCommandDescriptor {
        id: "vault_gen_password",
        label: "Generate Strong 20-Char Password (Copy)",
        category: "Vault",
        shortcut: "",
        keywords: "password generator random strong csprng secret",
    },
    PaletteCommandDescriptor {
        id: "zoom_reset",
        label: "Reset Site Zoom to 100%",
        category: "View",
        shortcut: "Ctrl+0",
        keywords: "scale normal default",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_steps_are_strictly_ascending_and_step_cleanly() {
        assert!(ZBROWSER_ZOOM_STEPS.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(step_zoom_level(1.0, 1), 1.1);
        assert_eq!(step_zoom_level(1.1, 1), 1.25);
        assert_eq!(step_zoom_level(1.0, -1), 0.9);
        assert_eq!(step_zoom_level(2.5, 1), 2.5);
        assert_eq!(step_zoom_level(0.5, -1), 0.5);
        assert_eq!(step_zoom_level(1.75, 0), 1.0);
    }

    #[test]
    fn builtin_search_bangs_are_strictly_sorted_for_binary_search() {
        let bangs = crate::constants::ZBROWSER_SEARCH_BANGS;
        assert!(bangs.len() >= 100);
        assert!(
            bangs.windows(2).all(|w| w[0].tag < w[1].tag),
            "ZBROWSER_SEARCH_BANGS must be strictly sorted by tag"
        );
        for b in bangs {
            let found = find_browser_bang(b.tag).expect("binary search bang");
            assert_eq!(found.tag, b.tag);
        }
    }

    #[test]
    fn fuzzy_matcher_ranks_prefix_and_word_boundaries_higher() {
        let s_exact = fuzzy_match_score("split", "Split View").expect("match");
        let s_loose = fuzzy_match_score("split", "Some Page Link In Tabs").expect("match");
        assert!(s_exact > s_loose);
        assert!(fuzzy_match_score("zzz", "Split View").is_none());
    }

    #[test]
    fn awesomebar_prefix_parses_all_modes() {
        assert_eq!(parse_awesomebar_prefix("@tabs youtube"), (AwesomebarPrefix::Tabs, "youtube"));
        assert_eq!(parse_awesomebar_prefix("% rust"), (AwesomebarPrefix::Tabs, "rust"));
        assert_eq!(parse_awesomebar_prefix("@bm docs"), (AwesomebarPrefix::Bookmarks, "docs"));
        assert_eq!(parse_awesomebar_prefix("@history git"), (AwesomebarPrefix::History, "git"));
        assert_eq!(parse_awesomebar_prefix("> split"), (AwesomebarPrefix::Commands, "split"));
        assert_eq!(parse_awesomebar_prefix("github.com"), (AwesomebarPrefix::None, "github.com"));
    }

    #[test]
    fn workspace_and_custom_bang_stores_roundtrip_cleanly() {
        let dir = std::env::temp_dir().join(format!("zenko_ws_test_{}", crate::new_id()));
        std::fs::create_dir_all(&dir).expect("mkdir");

        let mut ws = load_workspace_store(&dir);
        assert_eq!(ws.workspaces.len(), ZBROWSER_DEFAULT_WORKSPACES.len());
        let added = ws.add_workspace("Design", "dev").expect("add workspace");
        assert_eq!(added.default_container, "dev");
        assert!(ws.toggle_essential("Rust", "https://www.rust-lang.org"));
        assert!(ws.is_essential("https://www.rust-lang.org"));
        save_workspace_store(&dir, &ws).expect("save ws");

        let reloaded = load_workspace_store(&dir);
        assert!(reloaded.workspaces.iter().any(|w| w.name == "Design"));
        assert!(reloaded.is_essential("https://www.rust-lang.org"));

        upsert_custom_bang(
            &dir,
            "!zen",
            "Zenko Docs",
            "https://github.com/aswin402/zenko-browser/search?q={query}",
            "https://github.com/aswin402/zenko-browser",
        )
        .expect("upsert bang");
        let bangs = load_custom_bangs(&dir);
        assert!(resolve_bang_template("!zen", &bangs).is_some());
        assert!(resolve_bang_template("!crates", &bangs).is_some());
        assert!(delete_custom_bang(&dir, "zen").expect("del"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
