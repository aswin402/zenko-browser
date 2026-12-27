//! Core serializable data types for Zenko Browser (zero agent-runtime coupling).

use serde::{Deserialize, Serialize};

fn default_true_bool() -> bool {
    true
}

/// Parses `#RRGGBB` or `RRGGBB` hex color strings deterministically without regex.
pub fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let bytes = hex.trim().strip_prefix('#').unwrap_or(hex.trim()).as_bytes();
    match bytes {
        [r1, r2, g1, g2, b1, b2] => Some((
            hex_pair(*r1, *r2)?,
            hex_pair(*g1, *g2)?,
            hex_pair(*b1, *b2)?,
        )),
        _ => None,
    }
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn hex_pair(hi: u8, lo: u8) -> Option<u8> {
    Some((hex_nibble(hi)? << 4) | hex_nibble(lo)?)
}

/// Dual-mode `zbrowser` execution mode (Headless, visible GUI window, or Attach to external CDP).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BrowserDisplayMode {
    #[default]
    Headless,
    Gui,
    Attach,
}

impl BrowserDisplayMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Headless => "headless",
            Self::Gui => "gui",
            Self::Attach => "attach",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "headless" | "hidden" | "background" => Some(Self::Headless),
            "gui" | "headed" | "visible" | "window" => Some(Self::Gui),
            "attach" | "cdp" | "connect" => Some(Self::Attach),
            _ => None,
        }
    }
}

/// Declarative `zbrowser` rendering engine / browser selector supporting Zenko Browser (`webkit`),
/// Firefox (`firefox`), user-choice Chromium/WebKit apps (`helium`, `safari`, `brave`, `vivaldi`, `edge`),
/// Chrome/Chromium (`cdp`), and specialized headless engines (`moli`, `obscura`, `lightpanda`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BrowserBackendKind {
    #[default]
    Auto,
    Webkit,
    Firefox,
    Helium,
    Safari,
    Brave,
    Vivaldi,
    Edge,
    Cdp,
    Moli,
    Obscura,
    Lightpanda,
}

impl BrowserBackendKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Webkit => "webkit",
            Self::Firefox => "firefox",
            Self::Helium => "helium",
            Self::Safari => "safari",
            Self::Brave => "brave",
            Self::Vivaldi => "vivaldi",
            Self::Edge => "edge",
            Self::Cdp => "cdp",
            Self::Moli => "moli",
            Self::Obscura => "obscura",
            Self::Lightpanda => "lightpanda",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" | "default" => Some(Self::Auto),
            "webkit" | "webkit2gtk" | "gtk" | "lite" | "ultralight" | "zenko" | "zenko-browser"
            | "zenko_browser" => Some(Self::Webkit),
            "firefox" | "ff" | "firefox_bidi" | "librewolf" | "zen" | "waterfox" => {
                Some(Self::Firefox)
            }
            "helium" | "helium-browser" => Some(Self::Helium),
            "safari" => Some(Self::Safari),
            "brave" | "brave-browser" => Some(Self::Brave),
            "vivaldi" => Some(Self::Vivaldi),
            "edge" | "msedge" | "microsoft-edge" => Some(Self::Edge),
            "cdp" | "chromium" | "chrome" | "cdp_chromium" | "google-chrome" => Some(Self::Cdp),
            "moli" | "lexmount" => Some(Self::Moli),
            "obscura" => Some(Self::Obscura),
            "lightpanda" | "lp" | "panda" => Some(Self::Lightpanda),
            _ => None,
        }
    }
}

/// Declarative action enum for the unified `zbrowser` tool (pure `match` dispatch, zero `if/else`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserAction {
    Status,
    Open,
    Show,
    Hide,
    Navigate,
    Back,
    Forward,
    Reload,
    Tabs,
    SwitchTab,
    CloseTab,
    SuspendIdle,
    Tree,
    Extract,
    Inspect,
    Diff,
    Click,
    Hover,
    MoveCursor,
    DragDrop,
    Type,
    FillForm,
    Select,
    UploadFile,
    Scroll,
    PressKey,
    WaitFor,
    Dialog,
    Downloads,
    State,
    Route,
    Emulate,
    Frame,
    Network,
    Console,
    Cookies,
    Screenshot,
    Pdf,
    EvalJs,
    Cdp,
    PageAgent,
    DevTools,
    Flow,
    Bookmarks,
    Credentials,
    History,
    Batch,
    Close,
}

impl BrowserAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Open => "open",
            Self::Show => "show",
            Self::Hide => "hide",
            Self::Navigate => "navigate",
            Self::Back => "back",
            Self::Forward => "forward",
            Self::Reload => "reload",
            Self::Tabs => "tabs",
            Self::SwitchTab => "switch_tab",
            Self::CloseTab => "close_tab",
            Self::SuspendIdle => "suspend_idle",
            Self::Tree => "tree",
            Self::Extract => "extract",
            Self::Inspect => "inspect",
            Self::Diff => "diff",
            Self::Click => "click",
            Self::Hover => "hover",
            Self::MoveCursor => "move_cursor",
            Self::DragDrop => "drag_drop",
            Self::Type => "type",
            Self::FillForm => "fill_form",
            Self::Select => "select",
            Self::UploadFile => "upload_file",
            Self::Scroll => "scroll",
            Self::PressKey => "press_key",
            Self::WaitFor => "wait_for",
            Self::Dialog => "dialog",
            Self::Downloads => "downloads",
            Self::State => "state",
            Self::Route => "route",
            Self::Emulate => "emulate",
            Self::Frame => "frame",
            Self::Network => "network",
            Self::Console => "console",
            Self::Cookies => "cookies",
            Self::Screenshot => "screenshot",
            Self::Pdf => "pdf",
            Self::EvalJs => "eval_js",
            Self::Cdp => "cdp",
            Self::PageAgent => "page_agent",
            Self::DevTools => "devtools",
            Self::Flow => "flow",
            Self::Bookmarks => "bookmarks",
            Self::Credentials => "credentials",
            Self::History => "history",
            Self::Batch => "batch",
            Self::Close => "close",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "status" => Some(Self::Status),
            "open" | "launch" | "start" => Some(Self::Open),
            "show" | "gui" => Some(Self::Show),
            "hide" | "headless" => Some(Self::Hide),
            "navigate" | "goto" | "visit" => Some(Self::Navigate),
            "back" => Some(Self::Back),
            "forward" => Some(Self::Forward),
            "reload" | "refresh" => Some(Self::Reload),
            "tabs" | "list_tabs" => Some(Self::Tabs),
            "switch_tab" | "focus_tab" => Some(Self::SwitchTab),
            "close_tab" => Some(Self::CloseTab),
            "suspend_idle" | "suspend_tabs" | "freeze_idle" => Some(Self::SuspendIdle),
            "tree" | "snapshot" | "dom" => Some(Self::Tree),
            "extract" | "read" | "markdown" => Some(Self::Extract),
            "inspect" | "styles" | "bbox" | "box" => Some(Self::Inspect),
            "diff" | "compare" => Some(Self::Diff),
            "click" => Some(Self::Click),
            "hover" | "mouseover" => Some(Self::Hover),
            "move_cursor" | "mouse_move" | "cursor" | "move" => Some(Self::MoveCursor),
            "drag_drop" | "drag" | "dnd" => Some(Self::DragDrop),
            "type" | "input" => Some(Self::Type),
            "fill_form" | "fill" => Some(Self::FillForm),
            "select" => Some(Self::Select),
            "upload_file" | "upload" | "attach_file" => Some(Self::UploadFile),
            "scroll" => Some(Self::Scroll),
            "press_key" | "key" => Some(Self::PressKey),
            "wait_for" | "wait" => Some(Self::WaitFor),
            "dialog" | "alert" | "confirm" | "prompt" => Some(Self::Dialog),
            "downloads" | "download" => Some(Self::Downloads),
            "state" | "session_state" => Some(Self::State),
            "route" | "mock" | "intercept" => Some(Self::Route),
            "emulate" | "device" | "viewport" => Some(Self::Emulate),
            "frame" | "iframe" | "frames" => Some(Self::Frame),
            "network" | "requests" => Some(Self::Network),
            "console" | "logs" => Some(Self::Console),
            "cookies" | "cookie" => Some(Self::Cookies),
            "screenshot" | "capture" => Some(Self::Screenshot),
            "pdf" | "print_pdf" => Some(Self::Pdf),
            "eval_js" | "eval" | "js" => Some(Self::EvalJs),
            "cdp" | "raw_cdp" => Some(Self::Cdp),
            "page_agent" | "pageagent" | "observe" => Some(Self::PageAgent),
            "devtools" | "inspector" | "debug_tools" => Some(Self::DevTools),
            "flow" | "api_flow" | "flows" => Some(Self::Flow),
            "bookmarks" | "bookmark" => Some(Self::Bookmarks),
            "credentials" | "credential" | "logins" | "passwords" => Some(Self::Credentials),
            "history" => Some(Self::History),
            "batch" | "run_script" | "recipe" | "recipes" => Some(Self::Batch),
            "close" | "stop" | "shutdown" => Some(Self::Close),
            _ => None,
        }
    }
}

/// Bookmark item discriminator (`Link` or visual horizontal `Separator`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BookmarkKind {
    #[default]
    Link,
    Separator,
}

/// Deterministic bookmark list sort modes inspired by Bookmark Sidebar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BookmarkSortMode {
    #[default]
    Manual,
    TitleAsc,
    MostVisited,
    Newest,
}

impl BookmarkSortMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::TitleAsc => "title_asc",
            Self::MostVisited => "most_visited",
            Self::Newest => "newest",
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Manual => "Manual",
            Self::TitleAsc => "A–Z",
            Self::MostVisited => "Most Visited",
            Self::Newest => "Newest",
        }
    }

    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Manual => Self::TitleAsc,
            Self::TitleAsc => Self::MostVisited,
            Self::MostVisited => Self::Newest,
            Self::Newest => Self::Manual,
        }
    }

    #[must_use]
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "title_asc" | "title" | "az" | "a-z" => Self::TitleAsc,
            "most_visited" | "visited" | "visits" => Self::MostVisited,
            "newest" | "recent" | "date" => Self::Newest,
            _ => Self::Manual,
        }
    }
}

/// Multi-select bulk operation for Bookmark Sidebar and AI agents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum BookmarkBulkAction {
    Delete,
    Pin,
    Unpin,
    Hide,
    Unhide,
    MoveToFolder { folder: String },
}

/// Canonical duplicate bookmark group produced by `find_duplicate_bookmarks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarkDuplicateGroup {
    pub canonical_url: String,
    pub keep_id: String,
    pub duplicate_ids: Vec<String>,
}

/// Health state discovered by Zenko's native Rust bookmark link checker.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BookmarkLinkStatus {
    #[default]
    Unchecked,
    Ok,
    Redirect,
    Broken,
    Skipped,
}

impl BookmarkLinkStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unchecked => "",
            Self::Ok => "ok",
            Self::Redirect => "redirect",
            Self::Broken => "broken",
            Self::Skipped => "skipped",
        }
    }
}

/// Per-bookmark link check result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarkLinkCheckResult {
    pub id: String,
    pub url: String,
    pub status: BookmarkLinkStatus,
    #[serde(default)]
    pub http_status: u16,
    #[serde(default)]
    pub redirected_url: Option<String>,
    #[serde(default)]
    pub detail: String,
}

/// Aggregate summary returned by the native Rust bookmark health & duplicate checker.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarkHealthReport {
    pub checked_at: String,
    pub total_links: usize,
    pub ok_count: usize,
    pub redirect_count: usize,
    pub broken_count: usize,
    pub skipped_count: usize,
    pub duplicate_groups: Vec<BookmarkDuplicateGroup>,
    pub results: Vec<BookmarkLinkCheckResult>,
}

/// Persistent human + AI bookmark entry stored in `browser_bookmarks.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserBookmark {
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub created_at: String,
    #[serde(default)]
    pub kind: BookmarkKind,
    #[serde(default)]
    pub position: i64,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub visit_count: u32,
    #[serde(default)]
    pub last_opened_at: String,
    #[serde(default)]
    pub health_status: String,
    #[serde(default)]
    pub health_detail: String,
}

impl BrowserBookmark {
    /// Constructs a standard link bookmark with backward-compatible defaults.
    #[must_use]
    pub fn new_link(
        id: String,
        title: String,
        url: String,
        folder: String,
        tags: Vec<String>,
        created_at: String,
    ) -> Self {
        Self {
            id,
            title,
            url,
            folder,
            tags,
            created_at,
            kind: BookmarkKind::Link,
            position: 0,
            pinned: false,
            hidden: false,
            visit_count: 0,
            last_opened_at: String::new(),
            health_status: String::new(),
            health_detail: String::new(),
        }
    }

    /// Constructs a visual horizontal separator entry inside a bookmark folder.
    #[must_use]
    pub fn new_separator(id: String, folder: String, position: i64, created_at: String) -> Self {
        Self {
            id,
            title: String::new(),
            url: String::new(),
            folder,
            tags: Vec::new(),
            created_at,
            kind: BookmarkKind::Separator,
            position,
            pinned: false,
            hidden: false,
            visit_count: 0,
            last_opened_at: String::new(),
            health_status: String::new(),
            health_detail: String::new(),
        }
    }

    #[must_use]
    pub const fn is_separator(&self) -> bool {
        matches!(self.kind, BookmarkKind::Separator)
    }
}

/// Persistent browsing history entry stored in `browser_history.json` (sensitive query tokens stripped).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserHistoryEntry {
    pub url: String,
    pub title: String,
    pub visited_at: String,
    #[serde(default = "default_one_u32")]
    pub visit_count: u32,
    /// Sanitized URL navigated from (creates directed trail edges in `zenko://history` Obsidian Graph).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub referrer: String,
    /// Decoded search query if this URL was a search results page (creates search hub nodes).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub search_query: String,
    /// Bounded list of unique sanitized referrer URLs that led to this page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked_from: Vec<String>,
}

fn default_one_u32() -> u32 {
    1
}

/// Non-secret credential metadata stored in `browser_logins.json`.
/// The actual password is NEVER stored in this struct or file — it lives exclusively in Zenko's
/// ChaCha20-Poly1305 `BrowserVault` / `SecretVault` under `zbrowser_login:<id>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedLoginMeta {
    pub id: String,
    pub domain: String,
    #[serde(default)]
    pub url: String,
    pub username: String,
    #[serde(default)]
    pub label: String,
    #[serde(default = "default_true_bool")]
    pub remember_session: bool,
    pub updated_at: String,
}

/// Deterministic 0-token multi-step browser automation recipe stored in `browser_recipes.json`
/// (inspired by Lightpanda PandaScript & Ego-Lite batched execution).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrowserRecipe {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub steps: Vec<serde_json::Value>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub run_count: u32,
}

/// Active theme palette & chrome styling forwarded to native Zenko Browser & in-viewport overlay (60/30/10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserThemeColors {
    pub bg: String,
    pub surface: String,
    pub border: String,
    pub text: String,
    pub muted: String,
    pub accent: String,
    pub mode: String,
    #[serde(default = "default_browser_chrome_style_str")]
    pub chrome_style: String,
    #[serde(default = "default_browser_window_controls_str")]
    pub window_controls: String,
}

fn default_browser_chrome_style_str() -> String {
    crate::ZBROWSER_DEFAULT_CHROME_STYLE.into()
}

fn default_browser_window_controls_str() -> String {
    crate::ZBROWSER_DEFAULT_WINDOW_CONTROLS.into()
}

impl Default for BrowserThemeColors {
    fn default() -> Self {
        Self {
            bg: "#0a0a0b".into(),
            surface: "#141417".into(),
            border: "#26262b".into(),
            text: "#f5f5f6".into(),
            muted: "#a1a1aa".into(),
            accent: "#ea5829".into(),
            mode: "dark".into(),
            chrome_style: default_browser_chrome_style_str(),
            window_controls: default_browser_window_controls_str(),
        }
    }
}


/// Declarative device/environment emulation specification for `zbrowser(action="emulate")`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BrowserEmulateSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport_width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport_height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_scale_factor: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mobile: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latitude: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub longitude: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accuracy: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_scheme: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reduced_motion: Option<bool>,
    #[serde(default)]
    pub reset: bool,
}

/// Frame tree descriptor returned by `zbrowser(action="frame", frame_op="list")`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BrowserFrameInfo {
    pub index: usize,
    pub frame_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub name: String,
    pub url: String,
    pub is_main: bool,
    pub active: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BrowserRouteRule {
    pub id: String,
    pub pattern: String,
    /// `block` | `mock`
    pub action: String,
    #[serde(default)]
    pub status: u16,
    #[serde(default)]
    pub content_type: String,
    #[serde(default)]
    pub body: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BrowserDialogInfo {
    pub dialog_type: String,
    pub message: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub default_prompt: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BrowserDownloadInfo {
    pub guid: String,
    pub url: String,
    pub filename: String,
    pub state: String,
    #[serde(default)]
    pub received_bytes: u64,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hub_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BrowserTabInfo {
    pub id: String,
    pub index: usize,
    pub title: String,
    pub url: String,
    pub active: bool,
    #[serde(default)]
    pub workspace: String,
    #[serde(default)]
    pub isolated: bool,
    #[serde(default)]
    pub suspended: bool,
    #[serde(default)]
    pub playing_audio: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_action: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BrowserRuntimeStatus {
    pub enabled: bool,
    pub running: bool,
    pub backend: String,
    #[serde(default)]
    pub configured_backend: String,
    #[serde(default)]
    pub available_backends: Vec<String>,
    pub mode: BrowserDisplayMode,
    pub profile: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binary_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cdp_endpoint: Option<String>,
    pub tab_count: usize,
    #[serde(default)]
    pub suspended_tab_count: usize,
    #[serde(default)]
    pub tabs: Vec<BrowserTabInfo>,
    #[serde(default)]
    pub workspaces: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rss_mb: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pss_mb: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub renderer_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_dialog: Option<BrowserDialogInfo>,
    #[serde(default)]
    pub downloads_count: usize,
    #[serde(default)]
    pub active_routes_count: usize,
    pub idle_secs: u64,
    pub idle_timeout_secs: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_title: Option<String>,
}
