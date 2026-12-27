//! Declarative multi-pack vector SVG icon engine shared between native GTK3 chrome
//! (`librsvg` / `GdkPixbuf`) and `zenko://` internal pages (`zenko://settings`, `zenko://home`).
//!
//! Supports 10 curated packs with genuinely distinct geometry & micro-animations:
//! - `lucide_animated` (lucide-animated.com)
//! - `hugeicons_animated` (hugeicons-animated.com)
//! - `rune_duotone` / `rune_outline` (github.com/Runeicons/runeicons)
//! - `bigbull` (ui.bigbullapp.com/icons)
//! - `openmono` (github.com/anomalyco/openmono)
//! - `apple_sf` (Apple SF Symbols style)
//! - `samsung_oneui` (Samsung One UI style)
//! - `luxury_hairline` (Minimal Atelier 1.2px hairline)
//! - `phosphor_duotone` (phosphoricons.com duotone)

use serde_json::{Map, Value, json};
use std::cell::RefCell;
use zenko_browser_core::{CustomFontSpec, CustomIconPackSpec, ZBROWSER_ICON_PACKS};

thread_local! {
    static ACTIVE_CUSTOM_ICON_PACK: RefCell<Option<CustomIconPackSpec>> = const { RefCell::new(None) };
}

/// Sets or clears the thread-local custom icon pack override used by `render_gtk_icon_svg`
/// and `render_web_icon_svg` when a `cicon_*` pack ID is active.
pub fn set_active_custom_icon_pack_override(pack: Option<CustomIconPackSpec>) {
    ACTIVE_CUSTOM_ICON_PACK.with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut() {
            *slot = pack;
        }
    });
}

/// Generates `@font-face` CSS rules for all custom imported font files (`zenko://asset/fonts/...`).
pub fn build_custom_fonts_face_css(custom_fonts: &[CustomFontSpec]) -> String {
    let mut out = String::new();
    for cf in custom_fonts {
        if cf.asset_uri.is_empty() || cf.family_name.is_empty() {
            continue;
        }
        let fam = cf.family_name.replace('"', "");
        let fmt = match cf.asset_format.as_str() {
            "woff2" => "woff2",
            "woff" => "woff",
            "opentype" => "opentype",
            _ => "truetype",
        };
        out.push_str(&format!(
            "@font-face {{ font-family: \"{fam}\"; src: url(\"{uri}\") format(\"{fmt}\"); font-display: swap; }}\n",
            uri = cf.asset_uri
        ));
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconPackStyle {
    LucideAnimated,
    HugeiconsAnimated,
    RuneDuotone,
    RuneOutline,
    BigBull,
    OpenMono,
    AppleSf,
    SamsungOneUi,
    LuxuryHairline,
    PhosphorDuotone,
}

impl IconPackStyle {
    pub fn parse(id: &str) -> Self {
        match id.trim().to_ascii_lowercase().as_str() {
            "hugeicons_animated" | "hugeicons" => Self::HugeiconsAnimated,
            "rune_duotone" | "rune" => Self::RuneDuotone,
            "rune_outline" => Self::RuneOutline,
            "bigbull" | "bigbullicons" => Self::BigBull,
            "openmono" | "openmono_glyph" => Self::OpenMono,
            "apple_sf" | "sf_symbols" => Self::AppleSf,
            "samsung_oneui" | "one_ui" => Self::SamsungOneUi,
            "luxury_hairline" | "luxury" => Self::LuxuryHairline,
            "phosphor_duotone" | "phosphor" => Self::PhosphorDuotone,
            _ => Self::LucideAnimated,
        }
    }

    pub fn stroke_width(self) -> &'static str {
        match self {
            Self::LucideAnimated => "1.75",
            Self::HugeiconsAnimated => "1.8",
            Self::RuneDuotone => "1.7",
            Self::RuneOutline => "1.75",
            Self::BigBull => "1.85",
            Self::OpenMono => "1.6",
            Self::AppleSf => "1.95",
            Self::SamsungOneUi => "1.85",
            Self::LuxuryHairline => "1.2",
            Self::PhosphorDuotone => "1.65",
        }
    }

    pub fn linecap(self) -> &'static str {
        match self {
            Self::BigBull | Self::OpenMono => "square",
            _ => "round",
        }
    }

    pub fn linejoin(self) -> &'static str {
        match self {
            Self::BigBull | Self::OpenMono => "miter",
            _ => "round",
        }
    }

    pub fn is_animated(self) -> bool {
        matches!(self, Self::LucideAnimated | Self::HugeiconsAnimated)
    }

    pub fn family_key(self) -> &'static str {
        match self {
            Self::LucideAnimated => "lucide",
            Self::HugeiconsAnimated => "hugeicons",
            Self::RuneDuotone => "rune_duotone",
            Self::RuneOutline => "rune_outline",
            Self::BigBull => "bigbull",
            Self::OpenMono => "openmono",
            Self::AppleSf => "apple_sf",
            Self::SamsungOneUi => "samsung_oneui",
            Self::LuxuryHairline => "luxury_hairline",
            Self::PhosphorDuotone => "phosphor_duotone",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromeIcon {
    Sidebar,
    Back,
    Forward,
    Reload,
    Plus,
    Bookmark,
    BookmarkFilled,
    DevTools,
    Pause,
    Play,
    Home,
    Bookmarks,
    Search,
    Settings,
    WinMin,
    WinMax,
    WinClose,
    General,
    Appearance,
    Privacy,
    Engine,
    About,
    Trash,
    Copy,
    Lock,
    Check,
    ChevronDown,
    Shield,
    ShieldOff,
    Split,
    Reader,
    Volume,
    VolumeMute,
    Camera,
    Command,
    Compact,
    Sleep,
    Pin,
    Globe,
    Picker,
    DockRight,
    DockBottom,
    Folder,
    FolderOpen,
    FolderPlus,
    ChevronRight,
    Edit,
    MoveFolder,
    BookmarkPlus,
    Sliders,
    MoreHorizontal,
    History,
    Layers,
    ExternalLink,
    User,
    Briefcase,
    Terminal,
    Compass,
}

impl ChromeIcon {
    pub fn key(self) -> &'static str {
        match self {
            Self::Sidebar => "sidebar",
            Self::Back => "back",
            Self::Forward => "forward",
            Self::Reload => "reload",
            Self::Plus => "plus",
            Self::Bookmark => "bookmark",
            Self::BookmarkFilled => "bookmark_filled",
            Self::DevTools => "devtools",
            Self::Pause => "pause",
            Self::Play => "play",
            Self::Home => "home",
            Self::Bookmarks => "bookmarks",
            Self::Search => "search",
            Self::Settings => "settings",
            Self::WinMin => "win_min",
            Self::WinMax => "win_max",
            Self::WinClose => "win_close",
            Self::General => "general",
            Self::Appearance => "appearance",
            Self::Privacy => "privacy",
            Self::Engine => "engine",
            Self::About => "about",
            Self::Trash => "trash",
            Self::Copy => "copy",
            Self::Lock => "lock",
            Self::Check => "check",
            Self::ChevronDown => "chevron_down",
            Self::Shield => "shield",
            Self::ShieldOff => "shield_off",
            Self::Split => "split",
            Self::Reader => "reader",
            Self::Volume => "volume",
            Self::VolumeMute => "volume_mute",
            Self::Camera => "camera",
            Self::Command => "command",
            Self::Compact => "compact",
            Self::Sleep => "sleep",
            Self::Pin => "pin",
            Self::Globe => "globe",
            Self::Picker => "picker",
            Self::DockRight => "dock_right",
            Self::DockBottom => "dock_bottom",
            Self::Folder => "folder",
            Self::FolderOpen => "folder_open",
            Self::FolderPlus => "folder_plus",
            Self::ChevronRight => "chevron_right",
            Self::Edit => "edit",
            Self::MoveFolder => "move_folder",
            Self::BookmarkPlus => "bookmark_plus",
            Self::Sliders => "sliders",
            Self::MoreHorizontal => "more_horizontal",
            Self::History => "history",
            Self::Layers => "layers",
            Self::ExternalLink => "external_link",
            Self::User => "user",
            Self::Briefcase => "briefcase",
            Self::Terminal => "terminal",
            Self::Compass => "compass",
        }
    }

    pub fn anim_class(self) -> &'static str {
        match self {
            Self::Reload | Self::Settings => "zi-anim-spin",
            Self::Back => "zi-anim-nudge-l",
            Self::Forward => "zi-anim-nudge-r",
            Self::Search | Self::Appearance => "zi-anim-tilt",
            Self::Bookmark | Self::BookmarkFilled | Self::Bookmarks | Self::Home | Self::Privacy => {
                "zi-anim-pop"
            }
            Self::Plus | Self::Check => "zi-anim-scale",
            _ => "zi-anim-lift",
        }
    }
}

const WEB_EXPORT_ICONS: &[ChromeIcon] = &[
    ChromeIcon::Sidebar,
    ChromeIcon::Back,
    ChromeIcon::Forward,
    ChromeIcon::Reload,
    ChromeIcon::Plus,
    ChromeIcon::Bookmark,
    ChromeIcon::BookmarkFilled,
    ChromeIcon::DevTools,
    ChromeIcon::Home,
    ChromeIcon::Bookmarks,
    ChromeIcon::Search,
    ChromeIcon::Settings,
    ChromeIcon::General,
    ChromeIcon::Appearance,
    ChromeIcon::Privacy,
    ChromeIcon::Engine,
    ChromeIcon::About,
    ChromeIcon::Trash,
    ChromeIcon::Copy,
    ChromeIcon::Lock,
    ChromeIcon::Check,
    ChromeIcon::ChevronDown,
];

/// Returns pack-styled geometry for extended utility icons (zero-duplication across 10 packs).
fn extended_icon_inner_svg(pack: IconPackStyle, icon: ChromeIcon) -> Option<&'static str> {
    let duotone = matches!(pack, IconPackStyle::RuneDuotone | IconPackStyle::PhosphorDuotone);
    Some(match icon {
        ChromeIcon::Shield => match duotone {
            true => r#"<path fill="currentColor" fill-opacity="0.22" d="M12 3l7.2 3v5.5c0 4.6-3.1 8.3-7.2 9.9-4.1-1.6-7.2-5.3-7.2-9.9V6L12 3z"/><path d="M9.2 12.2l2 2 3.8-4"/>"#,
            false => r#"<path d="M12 3l7.2 3v5.5c0 4.6-3.1 8.3-7.2 9.9-4.1-1.6-7.2-5.3-7.2-9.9V6L12 3z"/><path d="M9.2 12.2l2 2 3.8-4"/>"#,
        },
        ChromeIcon::ShieldOff => r#"<path d="M12 3l7.2 3v5.5c0 4.6-3.1 8.3-7.2 9.9-4.1-1.6-7.2-5.3-7.2-9.9V6L12 3z"/><path d="M4.5 4.5l15 15"/>"#,
        ChromeIcon::Split => match duotone {
            true => r#"<rect x="3" y="4" width="9" height="16" rx="2" fill="currentColor" fill-opacity="0.2" stroke="none"/><rect x="3" y="4" width="18" height="16" rx="2.5"/><path d="M12 4v16"/>"#,
            false => r#"<rect x="3" y="4" width="18" height="16" rx="2.5"/><path d="M12 4v16"/>"#,
        },
        ChromeIcon::Reader => match duotone {
            true => r#"<rect x="4" y="3.5" width="16" height="17" rx="2.5" fill="currentColor" fill-opacity="0.18"/><path d="M8 8.5h8M8 12h8M8 15.5h5"/>"#,
            false => r#"<rect x="4" y="3.5" width="16" height="17" rx="2.5"/><path d="M8 8.5h8M8 12h8M8 15.5h5"/>"#,
        },
        ChromeIcon::Volume => r#"<polygon points="11 5 6 9 2.5 9 2.5 15 6 15 11 19 11 5"/><path d="M15.5 8.5a5 5 0 0 1 0 7M18.8 6a8.5 8.5 0 0 1 0 12"/>"#,
        ChromeIcon::VolumeMute => r#"<polygon points="11 5 6 9 2.5 9 2.5 15 6 15 11 19 11 5"/><path d="M16 9l5 6M21 9l-5 6"/>"#,
        ChromeIcon::Camera => match duotone {
            true => r#"<path fill="currentColor" fill-opacity="0.18" d="M4 8.5A2 2 0 0 1 6 6.5h2.2l1.3-2h5l1.3 2H18a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-9z"/><circle cx="12" cy="13" r="3.2"/>"#,
            false => r#"<path d="M4 8.5A2 2 0 0 1 6 6.5h2.2l1.3-2h5l1.3 2H18a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-9z"/><circle cx="12" cy="13" r="3.2"/>"#,
        },
        ChromeIcon::Command => r#"<path d="M18 3a3 3 0 0 0-3 3v12a3 3 0 0 0 3 3 3 3 0 0 0 3-3 3 3 0 0 0-3-3H6a3 3 0 0 0-3 3 3 3 0 0 0 3 3 3 3 0 0 0 3-3V6a3 3 0 0 0-3-3 3 3 0 0 0-3 3 3 3 0 0 0 3 3h12a3 3 0 0 0 3-3 3 3 0 0 0-3-3z"/>"#,
        ChromeIcon::Compact => r#"<path d="M4 9V5h4M20 9V5h-4M4 15v4h4M20 15v4h-4"/>"#,
        ChromeIcon::Sleep => r#"<path d="M20.5 14.5A8.5 8.5 0 1 1 9.5 3.5a6.8 6.8 0 0 0 11 11z"/>"#,
        ChromeIcon::Pin => r#"<path d="M12 17v5"/><path d="M9 10.8V5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v5.8l2 2.2v1.5H7V13l2-2.2z"/>"#,
        ChromeIcon::Globe => match duotone {
            true => r#"<circle cx="12" cy="12" r="9" fill="currentColor" fill-opacity="0.16"/><path d="M3 12h18"/><path d="M12 3a13.5 13.5 0 0 1 0 18 13.5 13.5 0 0 1 0-18z"/>"#,
            false => r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><path d="M12 3a13.5 13.5 0 0 1 0 18 13.5 13.5 0 0 1 0-18z"/>"#,
        },
        ChromeIcon::Picker => r#"<path d="M4 4l7 17 2.6-6.4L20 12 4 4z"/><path d="M14.5 14.5L20 20"/>"#,
        ChromeIcon::DockRight => r#"<rect x="3" y="4" width="18" height="16" rx="2.5"/><path d="M14.5 4v16"/>"#,
        ChromeIcon::DockBottom => r#"<rect x="3" y="4" width="18" height="16" rx="2.5"/><path d="M3 14.5h18"/>"#,
        ChromeIcon::Folder => match duotone {
            true => r#"<path fill="currentColor" fill-opacity="0.18" d="M3 7a2 2 0 0 1 2-2h4.2l2 2.4H19a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z"/>"#,
            false => r#"<path d="M3 7a2 2 0 0 1 2-2h4.2l2 2.4H19a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z"/>"#,
        },
        ChromeIcon::FolderOpen => match duotone {
            true => r#"<path fill="currentColor" fill-opacity="0.2" d="M3 7a2 2 0 0 1 2-2h4.2l2 2.2H19a2 2 0 0 1 2 2v1.3H5.4L3 17V7z"/><path d="M3 17l2.2-6.5h16.3L19.4 18a1.8 1.8 0 0 1-1.7 1.2H5a2 2 0 0 1-2-2.2z"/>"#,
            false => r#"<path d="M3 7a2 2 0 0 1 2-2h4.2l2 2.2H19a2 2 0 0 1 2 2v1.3"/><path d="M3 17l2.2-6.5h16.3L19.4 18a1.8 1.8 0 0 1-1.7 1.2H5a2 2 0 0 1-2-2.2V7"/>"#,
        },
        ChromeIcon::FolderPlus => match duotone {
            true => r#"<path fill="currentColor" fill-opacity="0.16" d="M3 7a2 2 0 0 1 2-2h4.2l2 2.4H19a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z"/><path d="M12 10.5v5M9.5 13h5"/>"#,
            false => r#"<path d="M3 7a2 2 0 0 1 2-2h4.2l2 2.4H19a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z"/><path d="M12 10.5v5M9.5 13h5"/>"#,
        },
        ChromeIcon::ChevronRight => r#"<path d="M9 6l6 6-6 6"/>"#,
        ChromeIcon::Edit => r#"<path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4 12.5-12.5z"/>"#,
        ChromeIcon::MoveFolder => r#"<path d="M7 10l-4 4 4 4"/><path d="M3 14h11"/><path d="M17 6l4 4-4 4"/><path d="M21 10H10"/>"#,
        ChromeIcon::BookmarkPlus => r#"<path d="M6 4h12a1 1 0 0 1 1 1v16l-7-4-7 4V5a1 1 0 0 1 1-1z"/><path d="M12 8v5M9.5 10.5h5"/>"#,
        ChromeIcon::Sliders => r#"<path d="M4 7h16M4 17h16"/><circle cx="9" cy="7" r="2.2" fill="var(--bg, #0a0a0b)"/><circle cx="15" cy="17" r="2.2" fill="var(--bg, #0a0a0b)"/>"#,
        ChromeIcon::MoreHorizontal => r#"<circle cx="5.5" cy="12" r="1.4" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.4" fill="currentColor" stroke="none"/><circle cx="18.5" cy="12" r="1.4" fill="currentColor" stroke="none"/>"#,
        ChromeIcon::History => match duotone {
            true => r#"<circle cx="6" cy="7" r="2.6" fill="currentColor" fill-opacity="0.24"/><circle cx="18" cy="7" r="2.6" fill="currentColor" fill-opacity="0.24"/><circle cx="12" cy="17.5" r="2.8" fill="currentColor" fill-opacity="0.24"/><path d="M8.5 7.5h7M7.4 9.2l3.4 5.9M16.6 9.2l-3.4 5.9"/>"#,
            false => r#"<circle cx="6" cy="7" r="2.5"/><circle cx="18" cy="7" r="2.5"/><circle cx="12" cy="17.5" r="2.7"/><path d="M8.5 7h7M7.3 9.2l3.4 5.9M16.7 9.2l-3.4 5.9"/>"#,
        },
        ChromeIcon::Layers => match duotone {
            true => r#"<polygon fill="currentColor" fill-opacity="0.2" points="12 3 21 8 12 13 3 8 12 3"/><path d="M3 12.5l9 5 9-5M3 17l9 5 9-5"/>"#,
            false => r#"<polygon points="12 3 21 8 12 13 3 8 12 3"/><path d="M3 12.5l9 5 9-5M3 17l9 5 9-5"/>"#,
        },
        ChromeIcon::ExternalLink => r#"<path d="M14 4h6v6"/><path d="M20 4l-9.5 9.5"/><path d="M18 13.5V18a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4.5"/>"#,
        ChromeIcon::User => match duotone {
            true => r#"<circle cx="12" cy="8" r="3.8" fill="currentColor" fill-opacity="0.22"/><path d="M5 20a7 7 0 0 1 14 0"/>"#,
            false => r#"<circle cx="12" cy="8" r="3.8"/><path d="M5 20a7 7 0 0 1 14 0"/>"#,
        },
        ChromeIcon::Briefcase => match duotone {
            true => r#"<rect x="3" y="7.5" width="18" height="12.5" rx="2.5" fill="currentColor" fill-opacity="0.2"/><path d="M8.5 7.5V5.5a1.5 1.5 0 0 1 1.5-1.5h4a1.5 1.5 0 0 1 1.5 1.5v2"/><path d="M3 13h18"/>"#,
            false => r#"<rect x="3" y="7.5" width="18" height="12.5" rx="2.5"/><path d="M8.5 7.5V5.5a1.5 1.5 0 0 1 1.5-1.5h4a1.5 1.5 0 0 1 1.5 1.5v2"/><path d="M3 13h18"/>"#,
        },
        ChromeIcon::Terminal => match duotone {
            true => r#"<rect x="3" y="4.5" width="18" height="15" rx="2.5" fill="currentColor" fill-opacity="0.18"/><path d="M7.5 9.5l3 2.5-3 2.5M12.5 14.5h4"/>"#,
            false => r#"<rect x="3" y="4.5" width="18" height="15" rx="2.5"/><path d="M7.5 9.5l3 2.5-3 2.5M12.5 14.5h4"/>"#,
        },
        ChromeIcon::Compass => match duotone {
            true => r#"<circle cx="12" cy="12" r="8.5" fill="currentColor" fill-opacity="0.18"/><polygon points="15.5 8.5 13.5 13.5 8.5 15.5 10.5 10.5 15.5 8.5"/>"#,
            false => r#"<circle cx="12" cy="12" r="8.5"/><polygon points="15.5 8.5 13.5 13.5 8.5 15.5 10.5 10.5 15.5 8.5"/>"#,
        },
        _ => return None,
    })
}

/// Declaratively maps a workspace (by ID, name, default container, or index) to its vector icon.
#[must_use]
pub fn workspace_chrome_icon(id: &str, name: &str, default_container: &str, index: usize) -> ChromeIcon {
    const FALLBACK_CYCLE: &[ChromeIcon] = &[
        ChromeIcon::Layers,
        ChromeIcon::Globe,
        ChromeIcon::Folder,
        ChromeIcon::Compass,
        ChromeIcon::Engine,
    ];
    let id_lc = id.trim().to_ascii_lowercase();
    let name_lc = name.trim().to_ascii_lowercase();
    let cont_lc = default_container.trim().to_ascii_lowercase();
    for key in [id_lc.as_str(), name_lc.as_str(), cont_lc.as_str()] {
        match key {
            "ws_personal" | "personal" | "home" | "me" | "general" => return ChromeIcon::User,
            "ws_work" | "work" | "office" | "business" | "job" => return ChromeIcon::Briefcase,
            "ws_dev" | "dev" | "code" | "coding" | "engineering" | "terminal" => {
                return ChromeIcon::Terminal;
            }
            "ws_research" | "research" | "study" | "reading" | "explore" | "learn" => {
                return ChromeIcon::Compass;
            }
            "banking" | "finance" | "security" | "vault" | "private" => return ChromeIcon::Shield,
            "design" | "art" | "creative" | "media" => return ChromeIcon::Appearance,
            "bookmarks" | "saved" | "library" => return ChromeIcon::Bookmark,
            _ => {}
        }
    }
    FALLBACK_CYCLE[index % FALLBACK_CYCLE.len()]
}

/// Returns authentic pack-specific 24×24 SVG inner elements using `currentColor`.
pub fn icon_inner_svg(pack: IconPackStyle, icon: ChromeIcon) -> &'static str {
    if let Some(ext) = extended_icon_inner_svg(pack, icon) {
        return ext;
    }
    match pack {
        // 1. Lucide Animated — classic 24px clean geometric strokes
        IconPackStyle::LucideAnimated => match icon {
            ChromeIcon::Sidebar => r#"<rect x="3" y="4" width="18" height="16" rx="2.5"/><path d="M9 4v16"/>"#,
            ChromeIcon::Back => r#"<path d="M15 18l-6-6 6-6"/>"#,
            ChromeIcon::Forward => r#"<path d="M9 18l6-6-6-6"/>"#,
            ChromeIcon::Reload => r#"<path d="M21 12a9 9 0 1 1-2.64-6.36"/><path d="M21 3v6h-6"/>"#,
            ChromeIcon::Plus => r#"<path d="M12 5v14M5 12h14"/>"#,
            ChromeIcon::Bookmark => r#"<polygon points="12 2.5 15.05 8.68 21.85 9.67 16.92 14.47 18.09 21.25 12 18.05 5.91 21.25 7.08 14.47 2.15 9.67 8.95 8.68 12 2.5"/>"#,
            ChromeIcon::BookmarkFilled => r#"<polygon fill="currentColor" points="12 2.5 15.05 8.68 21.85 9.67 16.92 14.47 18.09 21.25 12 18.05 5.91 21.25 7.08 14.47 2.15 9.67 8.95 8.68 12 2.5"/>"#,
            ChromeIcon::DevTools => r#"<path d="M8 7l-5 5 5 5M16 7l5 5-5 5M13.5 5.5l-3 13"/>"#,
            ChromeIcon::Pause => r#"<rect x="6" y="4.5" width="4" height="15" rx="1"/><rect x="14" y="4.5" width="4" height="15" rx="1"/>"#,
            ChromeIcon::Play => r#"<polygon points="7 4.5 19.5 12 7 19.5 7 4.5"/>"#,
            ChromeIcon::Home => r#"<path d="M3 10.5L12 3l9 7.5"/><path d="M5 9.5V20a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V9.5"/>"#,
            ChromeIcon::Bookmarks => r#"<path d="M6 4h12a1 1 0 0 1 1 1v16l-7-4-7 4V5a1 1 0 0 1 1-1z"/>"#,
            ChromeIcon::Search => r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/>"#,
            ChromeIcon::Settings => r#"<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.01a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.01a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>"#,
            ChromeIcon::WinMin => r#"<path d="M5 12h14"/>"#,
            ChromeIcon::WinMax => r#"<rect x="5" y="5" width="14" height="14" rx="2"/>"#,
            ChromeIcon::WinClose => r#"<path d="M6 6l12 12M18 6L6 18"/>"#,
            ChromeIcon::General => r#"<path d="M4 6h16M4 12h16M4 18h16"/><circle cx="9" cy="6" r="2" fill="var(--bg, #0a0a0b)"/><circle cx="15" cy="12" r="2" fill="var(--bg, #0a0a0b)"/><circle cx="11" cy="18" r="2" fill="var(--bg, #0a0a0b)"/>"#,
            ChromeIcon::Appearance => r#"<circle cx="12" cy="12" r="9"/><circle cx="9" cy="10" r="1" fill="currentColor" stroke="none"/><circle cx="13" cy="8.5" r="1" fill="currentColor" stroke="none"/><circle cx="16" cy="11.5" r="1" fill="currentColor" stroke="none"/><path d="M12 21a3 3 0 0 1 0-6h3.5a2.5 2.5 0 0 0 0-5"/>"#,
            ChromeIcon::Privacy => r#"<path d="M12 3l7 3v5c0 4.6-3 8.4-7 10-4-1.6-7-5.4-7-10V6l7-3z"/>"#,
            ChromeIcon::Engine => r#"<rect x="7" y="7" width="10" height="10" rx="2"/><path d="M10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4"/>"#,
            ChromeIcon::About => r#"<rect x="3" y="6" width="18" height="12" rx="2.5"/><path d="M7 10h.01M10.5 10h.01M14 10h.01M17 10h.01M7 14h10"/>"#,
            ChromeIcon::Trash => r#"<path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M6 6l1 14h10l1-14"/>"#,
            ChromeIcon::Copy => r#"<rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>"#,
            ChromeIcon::Lock => r#"<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>"#,
            ChromeIcon::Check => r#"<path d="M20 6L9 17l-5-5"/>"#,
            ChromeIcon::ChevronDown => r#"<path d="M6 9l6 6 6-6"/>"#,
            _ => "",
        },

        // 2. Hugeicons Animated — signature soft rounded 24px modern squircle strokes
        IconPackStyle::HugeiconsAnimated => match icon {
            ChromeIcon::Sidebar => r#"<rect x="2.5" y="3.5" width="19" height="17" rx="5"/><path d="M9.5 3.5v17"/><path d="M6 9h1M6 12.5h1"/>"#,
            ChromeIcon::Back => r#"<path d="M15 6c-3 2.5-6 4.5-6 6s3 3.5 6 6"/>"#,
            ChromeIcon::Forward => r#"<path d="M9 6c3 2.5 6 4.5 6 6s-3 3.5-6 6"/>"#,
            ChromeIcon::Reload => r#"<path d="M20.5 11.5A8.5 8.5 0 1 1 17 4.7"/><path d="M20.5 3.5v4.5h-4.5"/>"#,
            ChromeIcon::Plus => r#"<path d="M12 4.5v15M4.5 12h15"/>"#,
            ChromeIcon::Bookmark => r#"<path d="M12 3c.7 0 2 3.3 2.6 4.5.6 1.2 4.3 1.4 4.8 2.2.5.8-2.3 3.3-2.5 4.5-.2 1.2 1 4.8.2 5.4-.8.6-3.9-1.3-5.1-1.3s-4.3 1.9-5.1 1.3c-.8-.6.4-4.2.2-5.4-.2-1.2-3-3.7-2.5-4.5.5-.8 4.2-1 4.8-2.2C10 6.3 11.3 3 12 3z"/>"#,
            ChromeIcon::BookmarkFilled => r#"<path fill="currentColor" d="M12 3c.7 0 2 3.3 2.6 4.5.6 1.2 4.3 1.4 4.8 2.2.5.8-2.3 3.3-2.5 4.5-.2 1.2 1 4.8.2 5.4-.8.6-3.9-1.3-5.1-1.3s-4.3 1.9-5.1 1.3c-.8-.6.4-4.2.2-5.4-.2-1.2-3-3.7-2.5-4.5.5-.8 4.2-1 4.8-2.2C10 6.3 11.3 3 12 3z"/>"#,
            ChromeIcon::DevTools => r#"<path d="M8.5 8c-2.5 2-4.5 3.2-4.5 4s2 2 4.5 4M15.5 8c2.5 2 4.5 3.2 4.5 4s-2 2-4.5 4M13.5 5l-3 14"/>"#,
            ChromeIcon::Pause => r#"<rect x="5.5" y="4" width="4.5" height="16" rx="2.2"/><rect x="14" y="4" width="4.5" height="16" rx="2.2"/>"#,
            ChromeIcon::Play => r#"<path d="M7.5 5.6c0-1.4 1.5-2.2 2.7-1.5l9.4 5.9c1.1.7 1.1 2.3 0 3l-9.4 5.9c-1.2.7-2.7-.1-2.7-1.5V5.6z"/>"#,
            ChromeIcon::Home => r#"<path d="M3.5 10.6c0-1.2.6-2.3 1.6-3l5-3.6c1.1-.8 2.7-.8 3.8 0l5 3.6c1 .7 1.6 1.8 1.6 3V17c0 2.2-1.8 4-4 4h-9c-2.2 0-4-1.8-4-4v-6.4z"/><path d="M9.5 16.5h5"/>"#,
            ChromeIcon::Bookmarks => r#"<path d="M5.5 7c0-2.2 1.8-4 4-4h5c2.2 0 4 1.8 4 4v11.8c0 1.4-1.5 2.2-2.7 1.5L12 18l-3.8 2.3c-1.2.7-2.7-.1-2.7-1.5V7z"/>"#,
            ChromeIcon::Search => r#"<path d="M17.5 17.5L21 21"/><circle cx="11" cy="11" r="7.5"/>"#,
            ChromeIcon::Settings => r#"<path d="M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7z"/><path d="M12 2.8c1.5 0 2 1.5 3.2 2 1.2.5 2.7-.3 3.7.7s.2 2.5.7 3.7c.5 1.2 2 1.7 2 3.2s-1.5 2-2 3.2c-.5 1.2.3 2.7-.7 3.7s-2.5.2-3.7.7c-1.2.5-1.7 2-3.2 2s-2-1.5-3.2-2c-1.2-.5-2.7.3-3.7-.7s-.2-2.5-.7-3.7c-.5-1.2-2-1.7-2-3.2s1.5-2 2-3.2c.5-1.2-.3-2.7.7-3.7s2.5-.2 3.7-.7c1.2-.5 1.7-2 3.2-2z"/>"#,
            ChromeIcon::WinMin => r#"<path d="M6 12h12"/>"#,
            ChromeIcon::WinMax => r#"<rect x="4.5" y="4.5" width="15" height="15" rx="4.5"/>"#,
            ChromeIcon::WinClose => r#"<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>"#,
            ChromeIcon::General => r#"<path d="M3.5 7h17M3.5 17h17"/><rect x="13" y="4.5" width="5" height="5" rx="2.5" fill="var(--bg, #0a0a0b)"/><rect x="6" y="14.5" width="5" height="5" rx="2.5" fill="var(--bg, #0a0a0b)"/>"#,
            ChromeIcon::Appearance => r#"<path d="M12 3C7 3 3 7 3 12s4 9 9 9c1.4 0 2.5-1.1 2.5-2.5 0-.6-.2-1.2-.6-1.6-.4-.4-.6-1-.6-1.6 0-1.4 1.1-2.5 2.5-2.5H18c1.7 0 3-1.3 3-3 0-3.8-4-6.8-9-6.8z"/><circle cx="8" cy="10.5" r="1.2" fill="currentColor" stroke="none"/><circle cx="11.5" cy="7.8" r="1.2" fill="currentColor" stroke="none"/><circle cx="15.8" cy="9.2" r="1.2" fill="currentColor" stroke="none"/>"#,
            ChromeIcon::Privacy => r#"<path d="M12 2.8c2.6 1.6 5.4 2.4 7.5 2.7v5.7c0 4.7-3 8.4-7.5 10-4.5-1.6-7.5-5.3-7.5-10V5.5c2.1-.3 4.9-1.1 7.5-2.7z"/><path d="M9.5 12.2l1.8 1.8 3.6-3.8"/>"#,
            ChromeIcon::Engine => r#"<rect x="6" y="6" width="12" height="12" rx="4"/><rect x="9.5" y="9.5" width="5" height="5" rx="1.5"/><path d="M9.5 2.8V6M14.5 2.8V6M9.5 18v3.2M14.5 18v3.2M2.8 9.5H6M2.8 14.5H6M18 9.5h3.2M18 14.5h3.2"/>"#,
            ChromeIcon::About => r#"<rect x="2.5" y="5.5" width="19" height="13" rx="4.5"/><path d="M7.5 10h1M11.5 10h1M15.5 10h1M8 14.5h8"/>"#,
            ChromeIcon::Trash => r#"<path d="M4 6.5h16"/><path d="M9 6.5V5a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v1.5"/><path d="M6.5 6.5l.8 11c.1 1.7 1.5 3 3.2 3h3c1.7 0 3.1-1.3 3.2-3l.8-11"/>"#,
            ChromeIcon::Copy => r#"<rect x="8.5" y="8.5" width="12.5" height="12.5" rx="3.5"/><path d="M5.5 15.5H5A2.5 2.5 0 0 1 2.5 13V5A2.5 2.5 0 0 1 5 2.5h8A2.5 2.5 0 0 1 15.5 5v.5"/>"#,
            ChromeIcon::Lock => r#"<rect x="4.5" y="10.5" width="15" height="10.5" rx="4"/><path d="M8 10.5V7.5a4 4 0 0 1 8 0v3"/><circle cx="12" cy="15.5" r="1.2" fill="currentColor" stroke="none"/>"#,
            ChromeIcon::Check => r#"<path d="M5 13l4.5 4.5L19.5 7"/>"#,
            ChromeIcon::ChevronDown => r#"<path d="M6 9c2.5 3 4.5 5.5 6 5.5S15.5 12 18 9"/>"#,
            _ => "",
        },

        // 3. Rune Icons Duotone — uniform-grid Rune shapes with subtle 20% tonal fill depth
        IconPackStyle::RuneDuotone => match icon {
            ChromeIcon::Sidebar => r#"<rect x="3" y="4" width="6.5" height="16" rx="2" fill="currentColor" fill-opacity="0.2" stroke="none"/><rect x="3" y="4" width="18" height="16" rx="3"/><path d="M9.5 4v16"/>"#,
            ChromeIcon::Back => r#"<circle cx="12" cy="12" r="9" fill="currentColor" fill-opacity="0.14" stroke="none"/><path d="M14.5 7.5L9.5 12l5 4.5"/>"#,
            ChromeIcon::Forward => r#"<circle cx="12" cy="12" r="9" fill="currentColor" fill-opacity="0.14" stroke="none"/><path d="M9.5 7.5l5 4.5-5 4.5"/>"#,
            ChromeIcon::Reload => r#"<circle cx="12" cy="12" r="8" fill="currentColor" fill-opacity="0.14" stroke="none"/><path d="M20 12a8 8 0 1 1-2.34-5.66L20 8.5"/><path d="M20 3.5v5h-5"/>"#,
            ChromeIcon::Plus => r#"<rect x="4" y="4" width="16" height="16" rx="4" fill="currentColor" fill-opacity="0.15" stroke="none"/><path d="M12 6.5v11M6.5 12h11"/>"#,
            ChromeIcon::Bookmark => r#"<polygon fill="currentColor" fill-opacity="0.18" points="12 3 14.9 8.9 21.4 9.8 16.7 14.4 17.8 20.9 12 17.8 6.2 20.9 7.3 14.4 2.6 9.8 9.1 8.9 12 3"/>"#,
            ChromeIcon::BookmarkFilled => r#"<polygon fill="currentColor" points="12 3 14.9 8.9 21.4 9.8 16.7 14.4 17.8 20.9 12 17.8 6.2 20.9 7.3 14.4 2.6 9.8 9.1 8.9 12 3"/>"#,
            ChromeIcon::DevTools => r#"<rect x="3" y="4.5" width="18" height="15" rx="3" fill="currentColor" fill-opacity="0.14" stroke="none"/><path d="M8.5 8.5L5 12l3.5 3.5M15.5 8.5L19 12l-3.5 3.5M13.5 7l-3 10"/>"#,
            ChromeIcon::Pause => r#"<rect x="6" y="4.5" width="4.5" height="15" rx="1.5" fill="currentColor" fill-opacity="0.22"/><rect x="13.5" y="4.5" width="4.5" height="15" rx="1.5" fill="currentColor" fill-opacity="0.22"/>"#,
            ChromeIcon::Play => r#"<polygon fill="currentColor" fill-opacity="0.22" points="7 4.5 19.5 12 7 19.5 7 4.5"/>"#,
            ChromeIcon::Home => r#"<path fill="currentColor" fill-opacity="0.2" d="M5 10.5L12 4.5l7 6V19a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 5 19v-8.5z"/><path d="M3 11l9-7.5L21 11"/><path d="M10 20.5v-5.5h4v5.5"/>"#,
            ChromeIcon::Bookmarks => r#"<path fill="currentColor" fill-opacity="0.2" d="M6 4.5A1.5 1.5 0 0 1 7.5 3h9A1.5 1.5 0 0 1 18 4.5V21l-6-3.8L6 21V4.5z"/>"#,
            ChromeIcon::Search => r#"<circle cx="11" cy="11" r="7" fill="currentColor" fill-opacity="0.2"/><path d="M20 20l-3.8-3.8"/>"#,
            ChromeIcon::Settings => r#"<circle cx="12" cy="12" r="3.5" fill="currentColor" fill-opacity="0.24"/><path d="M12 3v2.5M12 18.5V21M3 12h2.5M18.5 12H21M5.6 5.6l1.8 1.8M16.6 16.6l1.8 1.8M18.4 5.6l-1.8 1.8M7.4 16.6l-1.8 1.8"/><circle cx="12" cy="12" r="7" fill="currentColor" fill-opacity="0.08"/>"#,
            ChromeIcon::WinMin => r#"<path d="M5.5 12h13"/>"#,
            ChromeIcon::WinMax => r#"<rect x="5" y="5" width="14" height="14" rx="2.5" fill="currentColor" fill-opacity="0.16"/>"#,
            ChromeIcon::WinClose => r#"<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>"#,
            ChromeIcon::General => r#"<path d="M4 7h16M4 12h16M4 17h16"/><circle cx="8.5" cy="7" r="2.2" fill="currentColor" fill-opacity="0.3"/><circle cx="15.5" cy="12" r="2.2" fill="currentColor" fill-opacity="0.3"/><circle cx="10.5" cy="17" r="2.2" fill="currentColor" fill-opacity="0.3"/>"#,
            ChromeIcon::Appearance => r#"<circle cx="12" cy="12" r="8.5" fill="currentColor" fill-opacity="0.16"/><circle cx="9.5" cy="10" r="1.3" fill="currentColor" stroke="none"/><circle cx="14.5" cy="10" r="1.3" fill="currentColor" stroke="none"/><circle cx="12" cy="14.5" r="1.5" fill="currentColor" stroke="none"/>"#,
            ChromeIcon::Privacy => r#"<path fill="currentColor" fill-opacity="0.2" d="M12 3l7.5 3v5.5c0 4.5-3.2 8.2-7.5 9.8-4.3-1.6-7.5-5.3-7.5-9.8V6L12 3z"/>"#,
            ChromeIcon::Engine => r#"<rect x="6.5" y="6.5" width="11" height="11" rx="2.5" fill="currentColor" fill-opacity="0.2"/><path d="M10 3v3.5M14 3v3.5M10 17.5V21M14 17.5V21M3 10h3.5M3 14h3.5M17.5 10H21M17.5 14H21"/>"#,
            ChromeIcon::About => r#"<rect x="3" y="6" width="18" height="12" rx="3" fill="currentColor" fill-opacity="0.18"/><path d="M7.5 10.5h.5M11.5 10.5h.5M15.5 10.5h.5M7.5 14.5h9"/>"#,
            ChromeIcon::Trash => r#"<path fill="currentColor" fill-opacity="0.18" d="M6.5 7h11l-.9 13h-9.2L6.5 7z"/><path d="M3.5 7h17M9 7V4.5h6V7"/>"#,
            ChromeIcon::Copy => r#"<rect x="8.5" y="8.5" width="12" height="12" rx="2.5" fill="currentColor" fill-opacity="0.2"/><path d="M5.5 15.5H4.5a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>"#,
            ChromeIcon::Lock => r#"<rect x="5" y="10.5" width="14" height="10" rx="2.5" fill="currentColor" fill-opacity="0.2"/><path d="M8.5 10.5V7a3.5 3.5 0 0 1 7 0v3.5"/>"#,
            ChromeIcon::Check => r#"<path d="M5 12.5l4.5 4.5L19.5 7"/>"#,
            ChromeIcon::ChevronDown => r#"<path d="M6.5 9.5L12 15l5.5-5.5"/>"#,
            _ => "",
        },

        // 4. Rune Icons Outline — pure uniform-grid Rune line geometry
        IconPackStyle::RuneOutline => match icon {
            ChromeIcon::Sidebar => r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M9.5 4v16M6 8.5h1M6 12h1"/>"#,
            ChromeIcon::Back => r#"<path d="M14.5 7L9.5 12l5 5"/>"#,
            ChromeIcon::Forward => r#"<path d="M9.5 7l5 5-5 5"/>"#,
            ChromeIcon::Reload => r#"<path d="M20 12a8 8 0 1 1-2.34-5.66L20 8.5"/><path d="M20 3.5v5h-5"/>"#,
            ChromeIcon::Plus => r#"<path d="M12 5.5v13M5.5 12h13"/>"#,
            ChromeIcon::Bookmark => r#"<polygon points="12 3 14.9 8.9 21.4 9.8 16.7 14.4 17.8 20.9 12 17.8 6.2 20.9 7.3 14.4 2.6 9.8 9.1 8.9 12 3"/>"#,
            ChromeIcon::BookmarkFilled => r#"<polygon fill="currentColor" points="12 3 14.9 8.9 21.4 9.8 16.7 14.4 17.8 20.9 12 17.8 6.2 20.9 7.3 14.4 2.6 9.8 9.1 8.9 12 3"/>"#,
            ChromeIcon::DevTools => r#"<path d="M8.5 8L4.5 12l4 4M15.5 8l4 4-4 4M13.5 6.5l-3 11"/>"#,
            ChromeIcon::Pause => r#"<rect x="6" y="4.5" width="4.5" height="15" rx="1.5"/><rect x="13.5" y="4.5" width="4.5" height="15" rx="1.5"/>"#,
            ChromeIcon::Play => r#"<polygon points="7 4.5 19.5 12 7 19.5 7 4.5"/>"#,
            ChromeIcon::Home => r#"<path d="M3.5 11L12 3.8 20.5 11"/><path d="M5.5 9.5V19a1.5 1.5 0 0 0 1.5 1.5h10a1.5 1.5 0 0 0 1.5-1.5V9.5"/><path d="M10 20.5V15h4v5.5"/>"#,
            ChromeIcon::Bookmarks => r#"<path d="M6 4.5A1.5 1.5 0 0 1 7.5 3h9A1.5 1.5 0 0 1 18 4.5V21l-6-3.8L6 21V4.5z"/>"#,
            ChromeIcon::Search => r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-3.8-3.8"/>"#,
            ChromeIcon::Settings => r#"<circle cx="12" cy="12" r="3.2"/><path d="M12 3v2.5M12 18.5V21M3 12h2.5M18.5 12H21M5.6 5.6l1.8 1.8M16.6 16.6l1.8 1.8M18.4 5.6l-1.8 1.8M7.4 16.6l-1.8 1.8"/><circle cx="12" cy="12" r="7"/>"#,
            ChromeIcon::WinMin => r#"<path d="M5.5 12h13"/>"#,
            ChromeIcon::WinMax => r#"<rect x="5" y="5" width="14" height="14" rx="2.5"/>"#,
            ChromeIcon::WinClose => r#"<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>"#,
            ChromeIcon::General => r#"<path d="M4 7h16M4 12h16M4 17h16"/><circle cx="8.5" cy="7" r="2" fill="var(--bg, #0a0a0b)"/><circle cx="15.5" cy="12" r="2" fill="var(--bg, #0a0a0b)"/><circle cx="10.5" cy="17" r="2" fill="var(--bg, #0a0a0b)"/>"#,
            ChromeIcon::Appearance => r#"<circle cx="12" cy="12" r="8.5"/><circle cx="9.5" cy="10" r="1.2" fill="currentColor" stroke="none"/><circle cx="14.5" cy="10" r="1.2" fill="currentColor" stroke="none"/><circle cx="12" cy="14.5" r="1.4" fill="currentColor" stroke="none"/>"#,
            ChromeIcon::Privacy => r#"<path d="M12 3l7.5 3v5.5c0 4.5-3.2 8.2-7.5 9.8-4.3-1.6-7.5-5.3-7.5-9.8V6L12 3z"/>"#,
            ChromeIcon::Engine => r#"<rect x="6.5" y="6.5" width="11" height="11" rx="2.5"/><path d="M10 3v3.5M14 3v3.5M10 17.5V21M14 17.5V21M3 10h3.5M3 14h3.5M17.5 10H21M17.5 14H21"/>"#,
            ChromeIcon::About => r#"<rect x="3" y="6" width="18" height="12" rx="3"/><path d="M7.5 10.5h.5M11.5 10.5h.5M15.5 10.5h.5M7.5 14.5h9"/>"#,
            ChromeIcon::Trash => r#"<path d="M3.5 7h17M9 7V4.5h6V7M6.5 7l.9 13h9.2l.9-13"/>"#,
            ChromeIcon::Copy => r#"<rect x="8.5" y="8.5" width="12" height="12" rx="2.5"/><path d="M5.5 15.5H4.5a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>"#,
            ChromeIcon::Lock => r#"<rect x="5" y="10.5" width="14" height="10" rx="2.5"/><path d="M8.5 10.5V7a3.5 3.5 0 0 1 7 0v3.5"/>"#,
            ChromeIcon::Check => r#"<path d="M5 12.5l4.5 4.5L19.5 7"/>"#,
            ChromeIcon::ChevronDown => r#"<path d="M6.5 9.5L12 15l5.5-5.5"/>"#,
            _ => "",
        },

        // 5. BigBull UI — sharp architectural "Ticket Stub" industrial developer utility icons
        IconPackStyle::BigBull => match icon {
            ChromeIcon::Sidebar => r#"<path d="M3 4h18v16H3zM9 4v16M5.5 8h1M5.5 12h1M5.5 16h1"/>"#,
            ChromeIcon::Back => r#"<path d="M15 5l-7 7 7 7M9 12h10"/>"#,
            ChromeIcon::Forward => r#"<path d="M9 5l7 7-7 7M5 12h10"/>"#,
            ChromeIcon::Reload => r#"<path d="M20 12a8 8 0 1 1-2.5-5.8L20 8.5M20 3v5.5h-5.5"/>"#,
            ChromeIcon::Plus => r#"<path d="M12 4v16M4 12h16"/>"#,
            ChromeIcon::Bookmark => r#"<polygon points="12 2.5 15 8.5 21.5 9.5 16.8 14 18 20.5 12 17.4 6 20.5 7.2 14 2.5 9.5 9 8.5"/>"#,
            ChromeIcon::BookmarkFilled => r#"<polygon fill="currentColor" points="12 2.5 15 8.5 21.5 9.5 16.8 14 18 20.5 12 17.4 6 20.5 7.2 14 2.5 9.5 9 8.5"/>"#,
            ChromeIcon::DevTools => r#"<path d="M4 5h16v14H4zM8 10l2.5 2-2.5 2M13 14h3.5"/>"#,
            ChromeIcon::Pause => r#"<path d="M6 4h4v16H6zM14 4h4v16h-4z"/>"#,
            ChromeIcon::Play => r#"<polygon points="6.5 4.5 19.5 12 6.5 19.5"/>"#,
            ChromeIcon::Home => r#"<path d="M3 11l9-8 9 8v9.5H3V11zM9.5 20.5v-6h5v6"/>"#,
            ChromeIcon::Bookmarks => r#"<path d="M5.5 3.5h13v17L12 16.5l-6.5 4v-17zM5.5 8h13"/>"#,
            ChromeIcon::Search => r#"<path d="M4 4h12v12H4zM16 16l4.5 4.5"/>"#,
            ChromeIcon::Settings => r#"<path d="M9.5 3h5l.8 2.8 2.8.8 2.4-1.4 2.5 4.3-2.2 1.8v1.4l2.2 1.8-2.5 4.3-2.4-1.4-2.8.8L14.5 21h-5l-.8-2.8-2.8-.8-2.4 1.4L1 14.5l2.2-1.8v-1.4L1 9.5l2.5-4.3 2.4 1.4 2.8-.8z"/><rect x="9.5" y="9.5" width="5" height="5"/>"#,
            ChromeIcon::WinMin => r#"<path d="M4.5 12h15"/>"#,
            ChromeIcon::WinMax => r#"<path d="M4.5 4.5h15v15h-15z"/>"#,
            ChromeIcon::WinClose => r#"<path d="M5.5 5.5l13 13M18.5 5.5l-13 13"/>"#,
            ChromeIcon::General => r#"<path d="M3.5 6.5h17M3.5 12h17M3.5 17.5h17"/><rect x="7" y="4.5" width="4" height="4" fill="var(--bg, #0a0a0b)"/><rect x="13" y="10" width="4" height="4" fill="var(--bg, #0a0a0b)"/><rect x="8.5" y="15.5" width="4" height="4" fill="var(--bg, #0a0a0b)"/>"#,
            ChromeIcon::Appearance => r#"<path d="M4 4h16v16H4zM4 12h16M12 4v16"/>"#,
            ChromeIcon::Privacy => r#"<path d="M12 2.5L20 6v6c0 4.5-3.4 7.8-8 9.5C7.4 19.8 4 16.5 4 12V6l8-3.5zM9 12h6"/>"#,
            ChromeIcon::Engine => r#"<path d="M6.5 6.5h11v11h-11zM10 3v3.5M14 3v3.5M10 17.5V21M14 17.5V21M3 10h3.5M3 14h3.5M17.5 10H21M17.5 14H21"/>"#,
            ChromeIcon::About => r#"<path d="M3 6h18v12H3zM7 10h2M11 10h2M15 10h2M7 14.5h10"/>"#,
            ChromeIcon::Trash => r#"<path d="M3.5 6.5h17M8.5 6.5V3.5h7v3M6 6.5V20.5h12V6.5M10 10.5v6M14 10.5v6"/>"#,
            ChromeIcon::Copy => r#"<path d="M8.5 8.5h12v12h-12zM5.5 15.5h-2v-12h12v2"/>"#,
            ChromeIcon::Lock => r#"<path d="M4.5 10.5h15v10h-15zM8 10.5V6.5a4 4 0 0 1 8 0v4"/>"#,
            ChromeIcon::Check => r#"<path d="M4.5 12.5l5 5 10-11"/>"#,
            ChromeIcon::ChevronDown => r#"<path d="M5.5 9l6.5 6.5L18.5 9"/>"#,
            _ => "",
        },

        // 6. OpenMono Glyph — precision single-cell technical terminal/monospace symbols (anomalyco/openmono)
        IconPackStyle::OpenMono => match icon {
            ChromeIcon::Sidebar => r#"<path d="M4 3.5h16v17H4zM10 3.5v17M6.5 7.5h1M6.5 11.5h1M6.5 15.5h1"/>"#,
            ChromeIcon::Back => r#"<path d="M15 6l-6 6 6 6"/>"#,
            ChromeIcon::Forward => r#"<path d="M9 6l6 6-6 6"/>"#,
            ChromeIcon::Reload => r#"<path d="M18.5 9A7 7 0 1 0 19 14M18.5 4.5V9H14"/>"#,
            ChromeIcon::Plus => r#"<path d="M12 5v14M5 12h14"/>"#,
            ChromeIcon::Bookmark => r#"<path d="M12 3.5l2.5 5.5 6 .8-4.4 4.2 1.1 6-5.2-2.9L6.8 20l1.1-6-4.4-4.2 6-.8z"/>"#,
            ChromeIcon::BookmarkFilled => r#"<path fill="currentColor" d="M12 3.5l2.5 5.5 6 .8-4.4 4.2 1.1 6-5.2-2.9L6.8 20l1.1-6-4.4-4.2 6-.8z"/>"#,
            ChromeIcon::DevTools => r#"<path d="M7.5 7.5L3.5 12l4 4.5M16.5 7.5l4 4.5-4 4.5M13.5 6l-3 12"/>"#,
            ChromeIcon::Pause => r#"<path d="M8 5v14M16 5v14"/>"#,
            ChromeIcon::Play => r#"<path d="M7.5 5.5L18.5 12l-11 6.5z"/>"#,
            ChromeIcon::Home => r#"<path d="M4.5 10.5L12 4l7.5 6.5V20h-15v-9.5zM10 20v-5h4v5"/>"#,
            ChromeIcon::Bookmarks => r#"<path d="M6.5 3.5h11v17L12 16.5l-5.5 4v-17z"/>"#,
            ChromeIcon::Search => r#"<path d="M10.5 4.5l6 6-6 6-6-6 6-6zM15.5 15.5l4.5 4.5"/>"#,
            ChromeIcon::Settings => r#"<path d="M12 3.5l7 4v9l-7 4-7-4v-9l7-4z"/><rect x="10" y="10" width="4" height="4"/>"#,
            ChromeIcon::WinMin => r#"<path d="M5 12h14"/>"#,
            ChromeIcon::WinMax => r#"<path d="M5.5 5.5h13v13h-13z"/>"#,
            ChromeIcon::WinClose => r#"<path d="M6 6l12 12M18 6L6 18"/>"#,
            ChromeIcon::General => r#"<path d="M4.5 7h15M4.5 12h15M4.5 17h15M8.5 5v4M15.5 10v4M10.5 15v4"/>"#,
            ChromeIcon::Appearance => r#"<path d="M12 3.5l8 8.5-8 8.5-8-8.5 8-8.5zM12 8.5l3.5 3.5-3.5 3.5-3.5-3.5 3.5-3.5z"/>"#,
            ChromeIcon::Privacy => r#"<path d="M12 3.5L19 6.5V13l-7 7.5L5 13V6.5l7-3z"/>"#,
            ChromeIcon::Engine => r#"<path d="M7 7h10v10H7zM12 3.5V7M12 17v3.5M3.5 12H7M17 12h3.5M10.5 10.5h3v3h-3z"/>"#,
            ChromeIcon::About => r#"<path d="M4 6.5h16v11H4zM7.5 10h2M11 10h2M14.5 10h2M7.5 14h9"/>"#,
            ChromeIcon::Trash => r#"<path d="M4.5 6.5h15M9 6.5V4h6v2.5M6.5 6.5v13.5h11V6.5"/>"#,
            ChromeIcon::Copy => r#"<path d="M9 9h11v11H9zM6 15H4V4h11v2"/>"#,
            ChromeIcon::Lock => r#"<path d="M5.5 11h13v9.5h-13zM8.5 11V7.5h7V11"/>"#,
            ChromeIcon::Check => r#"<path d="M4.5 12.5l5 5 10-11"/>"#,
            ChromeIcon::ChevronDown => r#"<path d="M6 9l6 6 6-6"/>"#,
            _ => "",
        },

        // 7. Apple SF Symbols — medium-weight Cupertino precision
        IconPackStyle::AppleSf => match icon {
            ChromeIcon::Sidebar => r#"<rect x="2.8" y="4" width="18.4" height="16" rx="3.2"/><path d="M9 4v16M5.5 8h1.2M5.5 11.2h1.2M5.5 14.4h1.2"/>"#,
            ChromeIcon::Back => r#"<path d="M14.8 5.5L8.3 12l6.5 6.5"/>"#,
            ChromeIcon::Forward => r#"<path d="M9.2 5.5L15.7 12l-6.5 6.5"/>"#,
            ChromeIcon::Reload => r#"<path d="M19.5 12.5a7.5 7.5 0 1 1-2.2-5.3"/><path d="M19.5 4v4.5H15"/>"#,
            ChromeIcon::Plus => r#"<path d="M12 5v14M5 12h14"/>"#,
            ChromeIcon::Bookmark => r#"<path d="M12 2.8l2.7 5.7 6.3.9-4.6 4.4 1.1 6.2-5.5-3-5.5 3 1.1-6.2-4.6-4.4 6.3-.9z"/>"#,
            ChromeIcon::BookmarkFilled => r#"<path fill="currentColor" d="M12 2.8l2.7 5.7 6.3.9-4.6 4.4 1.1 6.2-5.5-3-5.5 3 1.1-6.2-4.6-4.4 6.3-.9z"/>"#,
            ChromeIcon::DevTools => r#"<path d="M8.5 7.5L4 12l4.5 4.5M15.5 7.5L20 12l-4.5 4.5M13.2 5.5l-2.4 13"/>"#,
            ChromeIcon::Pause => r#"<path d="M8.5 5v14M15.5 5v14"/>"#,
            ChromeIcon::Play => r#"<path fill="currentColor" d="M7.5 5.6c0-1 .9-1.6 1.8-1.1l10.2 6.4c.8.5.8 1.7 0 2.2L9.3 19.5c-.9.5-1.8-.1-1.8-1.1V5.6z"/>"#,
            ChromeIcon::Home => r#"<path d="M3 10.8L12 3.2l9 7.6"/><path d="M5.5 9.2V19a1.8 1.8 0 0 0 1.8 1.8h9.4a1.8 1.8 0 0 0 1.8-1.8V9.2"/>"#,
            ChromeIcon::Bookmarks => r#"<path d="M6.2 4.8A1.8 1.8 0 0 1 8 3h8a1.8 1.8 0 0 1 1.8 1.8V21l-5.8-3.6L6.2 21V4.8z"/>"#,
            ChromeIcon::Search => r#"<circle cx="10.8" cy="10.8" r="6.8"/><path d="M19.8 19.8l-3.9-3.9"/>"#,
            ChromeIcon::Settings => r#"<circle cx="12" cy="12" r="3"/><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6l1.5 1.5M16.9 16.9l1.5 1.5M18.4 5.6l-1.5 1.5M7.1 16.9l-1.5 1.5"/><circle cx="12" cy="12" r="6.8"/>"#,
            ChromeIcon::WinMin => r#"<path d="M5.5 12h13"/>"#,
            ChromeIcon::WinMax => r#"<rect x="4.8" y="4.8" width="14.4" height="14.4" rx="3"/>"#,
            ChromeIcon::WinClose => r#"<path d="M6.2 6.2l11.6 11.6M17.8 6.2L6.2 17.8"/>"#,
            ChromeIcon::General => r#"<path d="M4 6.5h16M4 12h16M4 17.5h16"/><circle cx="8.5" cy="6.5" r="2.2" fill="currentColor" stroke="none"/><circle cx="15.5" cy="12" r="2.2" fill="currentColor" stroke="none"/><circle cx="10.5" cy="17.5" r="2.2" fill="currentColor" stroke="none"/>"#,
            ChromeIcon::Appearance => r#"<circle cx="12" cy="12" r="8.8"/><path d="M12 3.2v17.6"/><path fill="currentColor" fill-opacity="0.22" stroke="none" d="M12 3.2a8.8 8.8 0 0 1 0 17.6V3.2z"/>"#,
            ChromeIcon::Privacy => r#"<path d="M12 2.8l7.2 3v5.4c0 4.6-3 8.4-7.2 10-4.2-1.6-7.2-5.4-7.2-10V5.8l7.2-3z"/><path d="M12 6.5v11"/>"#,
            ChromeIcon::Engine => r#"<rect x="6.5" y="6.5" width="11" height="11" rx="2.6"/><path d="M9.5 3v3.5M14.5 3v3.5M9.5 17.5V21M14.5 17.5V21M3 9.5h3.5M3 14.5h3.5M17.5 9.5H21M17.5 14.5H21"/>"#,
            ChromeIcon::About => r#"<rect x="3" y="5.8" width="18" height="12.4" rx="3.2"/><path d="M7.5 10h.5M11.8 10h.5M16 10h.5M7.5 14.2h9"/>"#,
            ChromeIcon::Trash => r#"<path d="M4 6.5h16M9 6.5V4.5a1.5 1.5 0 0 1 1.5-1.5h3A1.5 1.5 0 0 1 15 4.5v2M6.5 6.5l.8 12.2a1.8 1.8 0 0 0 1.8 1.8h5.8a1.8 1.8 0 0 0 1.8-1.8l.8-12.2"/>"#,
            ChromeIcon::Copy => r#"<rect x="8.5" y="8.5" width="12" height="12" rx="2.8"/><path d="M5.5 15.5H4.8a2 2 0 0 1-2-2V4.8a2 2 0 0 1 2-2h8.7a2 2 0 0 1 2 2v.7"/>"#,
            ChromeIcon::Lock => r#"<rect x="5" y="10.5" width="14" height="10" rx="2.8"/><path d="M8.5 10.5V7.2a3.5 3.5 0 0 1 7 0v3.3"/>"#,
            ChromeIcon::Check => r#"<path d="M5 12.5l4.6 4.6L19.5 7"/>"#,
            ChromeIcon::ChevronDown => r#"<path d="M6.2 9.2L12 15l5.8-5.8"/>"#,
            _ => "",
        },

        // 8. Samsung One UI — friendly continuous-squircle curves
        IconPackStyle::SamsungOneUi => match icon {
            ChromeIcon::Sidebar => r#"<rect x="2.5" y="3.5" width="19" height="17" rx="6"/><path d="M9.5 4v16"/>"#,
            ChromeIcon::Back => r#"<path d="M15 6.5c-2.5 2-5.5 4-5.5 5.5s3 3.5 5.5 5.5"/>"#,
            ChromeIcon::Forward => r#"<path d="M9 6.5c2.5 2 5.5 4 5.5 5.5S11.5 15.5 9 17.5"/>"#,
            ChromeIcon::Reload => r#"<path d="M19.8 12a7.8 7.8 0 1 1-2.6-5.8"/><path d="M19.8 4v4.5h-4.5"/>"#,
            ChromeIcon::Plus => r#"<path d="M12 5v14M5 12h14"/>"#,
            ChromeIcon::Bookmark => r#"<path d="M12 3.2c.8 0 2.1 3.4 2.8 4.4.7 1 4.4 1.3 4.8 2.1.4.8-2.3 3.2-2.5 4.4-.2 1.2.9 4.7.1 5.3-.8.6-3.9-1.2-5.2-1.2s-4.4 1.8-5.2 1.2c-.8-.6.3-4.1.1-5.3-.2-1.2-2.9-3.6-2.5-4.4.4-.8 4.1-1.1 4.8-2.1.7-1 2-4.4 2.8-4.4z"/>"#,
            ChromeIcon::BookmarkFilled => r#"<path fill="currentColor" d="M12 3.2c.8 0 2.1 3.4 2.8 4.4.7 1 4.4 1.3 4.8 2.1.4.8-2.3 3.2-2.5 4.4-.2 1.2.9 4.7.1 5.3-.8.6-3.9-1.2-5.2-1.2s-4.4 1.8-5.2 1.2c-.8-.6.3-4.1.1-5.3-.2-1.2-2.9-3.6-2.5-4.4.4-.8 4.1-1.1 4.8-2.1.7-1 2-4.4 2.8-4.4z"/>"#,
            ChromeIcon::DevTools => r#"<rect x="3" y="4.5" width="18" height="15" rx="5"/><path d="M8.5 9.5L6 12l2.5 2.5M15.5 9.5L18 12l-2.5 2.5"/>"#,
            ChromeIcon::Pause => r#"<rect x="6" y="4.5" width="4.2" height="15" rx="2.1"/><rect x="13.8" y="4.5" width="4.2" height="15" rx="2.1"/>"#,
            ChromeIcon::Play => r#"<path d="M7.5 6.2c0-1.5 1.6-2.4 2.9-1.6l8.8 5.8c1.1.7 1.1 2.4 0 3.2l-8.8 5.8c-1.3.8-2.9-.1-2.9-1.6V6.2z"/>"#,
            ChromeIcon::Home => r#"<path d="M4 11.2c0-1.6.8-3 2.1-3.9l3.7-2.6c1.3-.9 3.1-.9 4.4 0l3.7 2.6c1.3.9 2.1 2.3 2.1 3.9V16c0 2.8-2.2 5-5 5H9c-2.8 0-5-2.2-5-5v-4.8z"/>"#,
            ChromeIcon::Bookmarks => r#"<path d="M5.5 8c0-2.8 2.2-5 5-5h3c2.8 0 5 2.2 5 5v11c0 1.4-1.6 2.2-2.7 1.4L12 17.8l-3.8 2.6C7.1 21.2 5.5 20.4 5.5 19V8z"/>"#,
            ChromeIcon::Search => r#"<circle cx="11" cy="11" r="7.2"/><path d="M20 20l-3.6-3.6"/>"#,
            ChromeIcon::Settings => r#"<circle cx="12" cy="12" r="3.4"/><rect x="3.5" y="3.5" width="17" height="17" rx="6.5"/>"#,
            ChromeIcon::WinMin => r#"<path d="M6 12h12"/>"#,
            ChromeIcon::WinMax => r#"<rect x="4.5" y="4.5" width="15" height="15" rx="5.5"/>"#,
            ChromeIcon::WinClose => r#"<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>"#,
            ChromeIcon::General => r#"<rect x="3.5" y="4.5" width="17" height="6" rx="3"/><circle cx="15.5" cy="7.5" r="1.6" fill="currentColor" stroke="none"/><rect x="3.5" y="13.5" width="17" height="6" rx="3"/><circle cx="8.5" cy="16.5" r="1.6" fill="currentColor" stroke="none"/>"#,
            ChromeIcon::Appearance => r#"<rect x="3.5" y="3.5" width="17" height="17" rx="6.5"/><circle cx="9.5" cy="10" r="1.4" fill="currentColor" stroke="none"/><circle cx="14.5" cy="10" r="1.4" fill="currentColor" stroke="none"/><path d="M9 14.8c1.5 1.2 4.5 1.2 6 0"/>"#,
            ChromeIcon::Privacy => r#"<path d="M12 3c3 1.5 6 2.2 7.5 2.5v5.5c0 4.8-3 8.5-7.5 10-4.5-1.5-7.5-5.2-7.5-10V5.5C6 5.2 9 4.5 12 3z"/>"#,
            ChromeIcon::Engine => r#"<rect x="5" y="5" width="14" height="14" rx="5"/><circle cx="12" cy="12" r="2.6"/>"#,
            ChromeIcon::About => r#"<rect x="2.8" y="5.5" width="18.4" height="13" rx="5"/><path d="M8 10.5h8M9.5 14.2h5"/>"#,
            ChromeIcon::Trash => r#"<path d="M4.5 6.5h15M9.5 6.5V5a2 2 0 0 1 2-2h1a2 2 0 0 1 2 2v1.5M6.5 6.5l.8 10.8c.1 1.8 1.6 3.2 3.4 3.2h2.6c1.8 0 3.3-1.4 3.4-3.2l.8-10.8"/>"#,
            ChromeIcon::Copy => r#"<rect x="8.5" y="8.5" width="12.5" height="12.5" rx="4.2"/><path d="M5.5 15.5H5.2A2.7 2.7 0 0 1 2.5 12.8V5.2A2.7 2.7 0 0 1 5.2 2.5h7.6a2.7 2.7 0 0 1 2.7 2.7v.3"/>"#,
            ChromeIcon::Lock => r#"<rect x="4.5" y="10" width="15" height="11" rx="4.5"/><path d="M8.5 10V7.2a3.5 3.5 0 0 1 7 0V10"/>"#,
            ChromeIcon::Check => r#"<path d="M5.5 12.5l4.3 4.3L19 7.5"/>"#,
            ChromeIcon::ChevronDown => r#"<path d="M6.5 9.5c2 2.5 4 4.8 5.5 4.8s3.5-2.3 5.5-4.8"/>"#,
            _ => "",
        },

        // 9. Luxury Hairline — ultra-refined 1.2px atelier editorial minimalism
        IconPackStyle::LuxuryHairline => match icon {
            ChromeIcon::Sidebar => r#"<rect x="3" y="4" width="18" height="16" rx="1.5"/><path d="M8.5 4v16"/>"#,
            ChromeIcon::Back => r#"<path d="M15 5l-7 7 7 7"/>"#,
            ChromeIcon::Forward => r#"<path d="M9 5l7 7-7 7"/>"#,
            ChromeIcon::Reload => r#"<path d="M20.5 12a8.5 8.5 0 1 1-2.5-6"/><path d="M20.5 3.5V9H15"/>"#,
            ChromeIcon::Plus => r#"<path d="M12 4v16M4 12h16"/>"#,
            ChromeIcon::Bookmark => r#"<polygon points="12 2.5 14.6 8.8 21.5 9.5 16.3 14.1 17.8 20.9 12 17.4 6.2 20.9 7.7 14.1 2.5 9.5 9.4 8.8"/>"#,
            ChromeIcon::BookmarkFilled => r#"<polygon fill="currentColor" points="12 2.5 14.6 8.8 21.5 9.5 16.3 14.1 17.8 20.9 12 17.4 6.2 20.9 7.7 14.1 2.5 9.5 9.4 8.8"/>"#,
            ChromeIcon::DevTools => r#"<path d="M8 6.5L2.5 12 8 17.5M16 6.5l5.5 5.5-5.5 5.5M13.5 5l-3 14"/>"#,
            ChromeIcon::Pause => r#"<path d="M8.5 4.5v15M15.5 4.5v15"/>"#,
            ChromeIcon::Play => r#"<polygon points="7 4 20 12 7 20"/>"#,
            ChromeIcon::Home => r#"<path d="M3 10.5L12 3l9 7.5"/><path d="M5 9v11.5h14V9"/>"#,
            ChromeIcon::Bookmarks => r#"<path d="M6.5 3.5h11V21L12 17l-5.5 4V3.5z"/>"#,
            ChromeIcon::Search => r#"<circle cx="10.8" cy="10.8" r="7.2"/><path d="M20.5 20.5l-4.4-4.4"/>"#,
            ChromeIcon::Settings => r#"<circle cx="12" cy="12" r="3.2"/><circle cx="12" cy="12" r="7.5"/><path d="M12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2"/>"#,
            ChromeIcon::WinMin => r#"<path d="M4.5 12h15"/>"#,
            ChromeIcon::WinMax => r#"<rect x="4.5" y="4.5" width="15" height="15" rx="1"/>"#,
            ChromeIcon::WinClose => r#"<path d="M5.5 5.5l13 13M18.5 5.5l-13 13"/>"#,
            ChromeIcon::General => r#"<path d="M3.5 6.5h17M3.5 12h17M3.5 17.5h17"/><circle cx="9" cy="6.5" r="1.8" fill="var(--bg, #0a0a0b)"/><circle cx="15" cy="12" r="1.8" fill="var(--bg, #0a0a0b)"/><circle cx="11" cy="17.5" r="1.8" fill="var(--bg, #0a0a0b)"/>"#,
            ChromeIcon::Appearance => r#"<circle cx="12" cy="12" r="8.8"/><circle cx="12" cy="12" r="3.2"/>"#,
            ChromeIcon::Privacy => r#"<path d="M12 2.5L19.5 5.5v6c0 4.8-3.2 8.4-7.5 10-4.3-1.6-7.5-5.2-7.5-10v-6L12 2.5z"/>"#,
            ChromeIcon::Engine => r#"<rect x="6.5" y="6.5" width="11" height="11" rx="1"/><path d="M10 2.5v4M14 2.5v4M10 17.5v4M14 17.5v4M2.5 10h4M2.5 14h4M17.5 10h4M17.5 14h4"/>"#,
            ChromeIcon::About => r#"<rect x="3" y="6" width="18" height="12" rx="1.5"/><path d="M7.5 10.5h9M9 14h6"/>"#,
            ChromeIcon::Trash => r#"<path d="M3.5 6.5h17M9 6.5V4h6v2.5M6 6.5l1 14h10l1-14"/>"#,
            ChromeIcon::Copy => r#"<rect x="8.5" y="8.5" width="12" height="12" rx="1.5"/><path d="M5.5 15.5H4V4h11.5v1.5"/>"#,
            ChromeIcon::Lock => r#"<rect x="5" y="10.5" width="14" height="10" rx="1.5"/><path d="M8.5 10.5V7a3.5 3.5 0 0 1 7 0v3.5"/>"#,
            ChromeIcon::Check => r#"<path d="M4.5 12.5l4.8 4.8L19.8 6.5"/>"#,
            ChromeIcon::ChevronDown => r#"<path d="M5.5 9l6.5 6.5L18.5 9"/>"#,
            _ => "",
        },

        // 10. Phosphor Duotone — famous crisp geometric strokes with balanced duotone fills
        IconPackStyle::PhosphorDuotone => match icon {
            ChromeIcon::Sidebar => r#"<path fill="currentColor" fill-opacity="0.22" stroke="none" d="M3.5 5.5A1.5 1.5 0 0 1 5 4h4.5v16H5a1.5 1.5 0 0 1-1.5-1.5v-13z"/><rect x="3.5" y="4" width="17" height="16" rx="2"/><path d="M9.5 4v16"/>"#,
            ChromeIcon::Back => r#"<path d="M15 5.5L8.5 12 15 18.5"/>"#,
            ChromeIcon::Forward => r#"<path d="M9 5.5L15.5 12 9 18.5"/>"#,
            ChromeIcon::Reload => r#"<path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3L20 9"/><path d="M20 4v5h-5"/>"#,
            ChromeIcon::Plus => r#"<path d="M12 4.5v15M4.5 12h15"/>"#,
            ChromeIcon::Bookmark => r#"<polygon fill="currentColor" fill-opacity="0.22" points="12 2.8 14.9 8.7 21.4 9.6 16.7 14.2 17.8 20.7 12 17.6 6.2 20.7 7.3 14.2 2.6 9.6 9.1 8.7"/>"#,
            ChromeIcon::BookmarkFilled => r#"<polygon fill="currentColor" points="12 2.8 14.9 8.7 21.4 9.6 16.7 14.2 17.8 20.7 12 17.6 6.2 20.7 7.3 14.2 2.6 9.6 9.1 8.7"/>"#,
            ChromeIcon::DevTools => r#"<path fill="currentColor" fill-opacity="0.18" stroke="none" d="M4 5h16v14H4z"/><path d="M8 8L3.5 12 8 16M16 8l4.5 4-4.5 4M13.5 5.5l-3 13"/>"#,
            ChromeIcon::Pause => r#"<rect x="6" y="4.5" width="4.2" height="15" rx="1.2" fill="currentColor" fill-opacity="0.22"/><rect x="13.8" y="4.5" width="4.2" height="15" rx="1.2" fill="currentColor" fill-opacity="0.22"/>"#,
            ChromeIcon::Play => r#"<polygon fill="currentColor" fill-opacity="0.22" points="7 4.5 19.5 12 7 19.5"/>"#,
            ChromeIcon::Home => r#"<path fill="currentColor" fill-opacity="0.22" d="M4.5 10.5L12 3.8l7.5 6.7V19a1.5 1.5 0 0 1-1.5 1.5h-4V14.5h-4v6H6A1.5 1.5 0 0 1 4.5 19v-8.5z"/>"#,
            ChromeIcon::Bookmarks => r#"<path fill="currentColor" fill-opacity="0.22" d="M6.5 4.5A1.5 1.5 0 0 1 8 3h8a1.5 1.5 0 0 1 1.5 1.5V21L12 17.2 6.5 21V4.5z"/>"#,
            ChromeIcon::Search => r#"<circle cx="10.8" cy="10.8" r="7" fill="currentColor" fill-opacity="0.22"/><path d="M20 20l-4.2-4.2"/>"#,
            ChromeIcon::Settings => r#"<circle cx="12" cy="12" r="7" fill="currentColor" fill-opacity="0.16"/><circle cx="12" cy="12" r="3" fill="var(--bg, #0a0a0b)"/><path d="M12 2.8V5M12 19v2.2M2.8 12H5M19 12h2.2M5.5 5.5l1.6 1.6M16.9 16.9l1.6 1.6M18.5 5.5l-1.6 1.6M7.1 16.9l-1.6 1.6"/>"#,
            ChromeIcon::WinMin => r#"<path d="M5 12h14"/>"#,
            ChromeIcon::WinMax => r#"<rect x="5" y="5" width="14" height="14" rx="2" fill="currentColor" fill-opacity="0.18"/>"#,
            ChromeIcon::WinClose => r#"<path d="M6 6l12 12M18 6L6 18"/>"#,
            ChromeIcon::General => r#"<path d="M4 6.5h16M4 12h16M4 17.5h16"/><circle cx="9" cy="6.5" r="2.2" fill="currentColor" fill-opacity="0.28"/><circle cx="15" cy="12" r="2.2" fill="currentColor" fill-opacity="0.28"/><circle cx="10" cy="17.5" r="2.2" fill="currentColor" fill-opacity="0.28"/>"#,
            ChromeIcon::Appearance => r#"<circle cx="12" cy="12" r="8.5" fill="currentColor" fill-opacity="0.2"/><circle cx="9" cy="10" r="1.2" fill="currentColor" stroke="none"/><circle cx="13" cy="8.5" r="1.2" fill="currentColor" stroke="none"/><circle cx="16" cy="11.5" r="1.2" fill="currentColor" stroke="none"/>"#,
            ChromeIcon::Privacy => r#"<path fill="currentColor" fill-opacity="0.22" d="M12 3l7.5 3v5.5c0 4.6-3.2 8.2-7.5 9.8-4.3-1.6-7.5-5.2-7.5-9.8V6L12 3z"/><path d="M12 3v18.3"/>"#,
            ChromeIcon::Engine => r#"<rect x="6.5" y="6.5" width="11" height="11" rx="2" fill="currentColor" fill-opacity="0.22"/><rect x="10" y="10" width="4" height="4"/><path d="M10 3v3.5M14 3v3.5M10 17.5V21M14 17.5V21M3 10h3.5M3 14h3.5M17.5 10H21M17.5 14H21"/>"#,
            ChromeIcon::About => r#"<rect x="3" y="6" width="18" height="12" rx="2.5" fill="currentColor" fill-opacity="0.2"/><path d="M7.5 10.5h.5M11.8 10.5h.5M16 10.5h.5M7.5 14.5h9"/>"#,
            ChromeIcon::Trash => r#"<path fill="currentColor" fill-opacity="0.22" d="M6.5 6.5h11l-.9 13.5H7.4l-.9-13.5z"/><path d="M3.5 6.5h17M9 6.5V4h6v2.5"/>"#,
            ChromeIcon::Copy => r#"<rect x="8.5" y="8.5" width="12" height="12" rx="2" fill="currentColor" fill-opacity="0.22"/><path d="M5.5 15.5H4.5a1.5 1.5 0 0 1-1.5-1.5V4.5A1.5 1.5 0 0 1 4.5 3H14a1.5 1.5 0 0 1 1.5 1.5v1"/>"#,
            ChromeIcon::Lock => r#"<rect x="5" y="10.5" width="14" height="10" rx="2" fill="currentColor" fill-opacity="0.22"/><path d="M8.5 10.5V7a3.5 3.5 0 0 1 7 0v3.5"/>"#,
            ChromeIcon::Check => r#"<path d="M4.8 12.5l4.7 4.7L19.5 7"/>"#,
            ChromeIcon::ChevronDown => r#"<path d="M6 9l6 6 6-6"/>"#,
            _ => "",
        },
    }
}

/// Renders a standalone concrete-color SVG suitable for GTK3 Cairo vector icons or `gdk_pixbuf_loader`.
pub fn render_gtk_icon_svg(
    pack_id: &str,
    icon: ChromeIcon,
    color_hex: &str,
    bg_hex: &str,
    size_px: u32,
) -> String {
    let custom_hit: Option<(String, String, String, String)> =
        ACTIVE_CUSTOM_ICON_PACK.with(|cell| {
            let borrow = cell.try_borrow().ok()?;
            let cp = borrow.as_ref()?;
            if !cp.id.eq_ignore_ascii_case(pack_id.trim()) {
                return None;
            }
            let inner = cp
                .icons
                .get(icon.key())
                .cloned()
                .unwrap_or_else(|| icon_inner_svg(IconPackStyle::LucideAnimated, icon).to_string());
            Some((
                inner,
                cp.stroke_width.clone(),
                cp.linecap.clone(),
                cp.linejoin.clone(),
            ))
        });
    if let Some((raw_inner, sw, cap, join)) = custom_hit {
        let inner = raw_inner
            .replace("currentColor", color_hex)
            .replace("var(--bg, #0a0a0b)", bg_hex);
        return format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{size_px}" height="{size_px}" viewBox="0 0 24 24" fill="none" stroke="{color_hex}" stroke-width="{sw}" stroke-linecap="{cap}" stroke-linejoin="{join}">{inner}</svg>"#
        );
    }
    let pack = IconPackStyle::parse(pack_id);
    let inner = icon_inner_svg(pack, icon)
        .replace("currentColor", color_hex)
        .replace("var(--bg, #0a0a0b)", bg_hex);
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{size_px}" height="{size_px}" viewBox="0 0 24 24" fill="none" stroke="{color_hex}" stroke-width="{sw}" stroke-linecap="{cap}" stroke-linejoin="{join}">{inner}</svg>"#,
        sw = pack.stroke_width(),
        cap = pack.linecap(),
        join = pack.linejoin(),
    )
}

/// Renders an inline `<svg>` element using `currentColor` for `zenko://` HTML pages.
pub fn render_web_icon_svg(pack_id: &str, icon: ChromeIcon, extra_class: &str) -> String {
    let custom_hit: Option<(String, String, String, String)> =
        ACTIVE_CUSTOM_ICON_PACK.with(|cell| {
            let borrow = cell.try_borrow().ok()?;
            let cp = borrow.as_ref()?;
            if !cp.id.eq_ignore_ascii_case(pack_id.trim()) {
                return None;
            }
            let inner = cp
                .icons
                .get(icon.key())
                .cloned()
                .unwrap_or_else(|| icon_inner_svg(IconPackStyle::LucideAnimated, icon).to_string());
            Some((
                inner,
                cp.stroke_width.clone(),
                cp.linecap.clone(),
                cp.linejoin.clone(),
            ))
        });
    let cls = match extra_class.trim().is_empty() {
        true => format!("zi {}", icon.anim_class()),
        false => format!("zi {} {}", icon.anim_class(), extra_class.trim()),
    };
    if let Some((inner, sw, cap, join)) = custom_hit {
        return format!(
            r#"<svg class="{cls}" data-zi="{key}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="{sw}" stroke-linecap="{cap}" stroke-linejoin="{join}" aria-hidden="true">{inner}</svg>"#,
            key = icon.key(),
        );
    }
    let pack = IconPackStyle::parse(pack_id);
    let inner = icon_inner_svg(pack, icon);
    format!(
        r#"<svg class="{cls}" data-zi="{key}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="{sw}" stroke-linecap="{cap}" stroke-linejoin="{join}" aria-hidden="true">{inner}</svg>"#,
        key = icon.key(),
        sw = pack.stroke_width(),
        cap = pack.linecap(),
        join = pack.linejoin(),
    )
}

/// Shared CSS hover/active micro-animation rules activated whenever an animated icon pack
/// (`lucide_animated` or `hugeicons_animated`) is active on a `zenko://` page.
pub const ZENKO_ICON_MOTION_CSS: &str = r#"
.zi {
  display: block;
  flex-shrink: 0;
  transition: transform 220ms cubic-bezier(0.34, 1.56, 0.64, 1);
  transform-origin: center;
}
html[data-icon-anim="true"] button:hover .zi-anim-spin,
.icon-card[data-anim="true"]:hover .zi-anim-spin { transform: rotate(90deg); }
html[data-icon-anim="true"] button:hover .zi-anim-nudge-l,
.icon-card[data-anim="true"]:hover .zi-anim-nudge-l { transform: translateX(-2px); }
html[data-icon-anim="true"] button:hover .zi-anim-nudge-r,
.icon-card[data-anim="true"]:hover .zi-anim-nudge-r { transform: translateX(2px); }
html[data-icon-anim="true"] button:hover .zi-anim-tilt,
.icon-card[data-anim="true"]:hover .zi-anim-tilt { transform: rotate(-12deg) scale(1.08); }
html[data-icon-anim="true"] button:hover .zi-anim-pop,
.icon-card[data-anim="true"]:hover .zi-anim-pop { transform: translateY(-1.5px) scale(1.1); }
html[data-icon-anim="true"] button:hover .zi-anim-scale,
.icon-card[data-anim="true"]:hover .zi-anim-scale { transform: scale(1.12); }
html[data-icon-anim="true"] button:hover .zi-anim-lift,
.icon-card[data-anim="true"]:hover .zi-anim-lift { transform: translateY(-1px); }
@media (prefers-reduced-motion: reduce) {
  .zi { transition: none !important; transform: none !important; }
}
"#;

/// Exports all built-in + custom icon packs' SVG metadata and inner glyph strings as compact JSON
/// for instant zero-network live icon swapping and pack previews in `zenko://settings`.
pub fn build_icon_packs_svg_payload() -> Value {
    build_icon_packs_svg_payload_with_custom(&[])
}

pub fn build_icon_packs_svg_payload_with_custom(custom_packs: &[CustomIconPackSpec]) -> Value {
    let mut packs_obj = Map::new();
    for desc in ZBROWSER_ICON_PACKS {
        let style = IconPackStyle::parse(desc.id);
        let mut icons_map = Map::new();
        for icon in WEB_EXPORT_ICONS {
            icons_map.insert(
                icon.key().to_string(),
                Value::String(icon_inner_svg(style, *icon).to_string()),
            );
        }
        packs_obj.insert(
            desc.id.to_string(),
            json!({
                "sw": style.stroke_width(),
                "cap": style.linecap(),
                "join": style.linejoin(),
                "anim": style.is_animated(),
                "icons": icons_map,
            }),
        );
    }
    for cp in custom_packs {
        let mut icons_map = Map::new();
        for icon in WEB_EXPORT_ICONS {
            let glyph = cp
                .icons
                .get(icon.key())
                .map(|s| s.as_str())
                .unwrap_or_else(|| icon_inner_svg(IconPackStyle::LucideAnimated, *icon));
            icons_map.insert(icon.key().to_string(), Value::String(glyph.to_string()));
        }
        for (k, v) in &cp.icons {
            icons_map
                .entry(k.clone())
                .or_insert_with(|| Value::String(v.clone()));
        }
        packs_obj.insert(
            cp.id.clone(),
            json!({
                "sw": cp.stroke_width,
                "cap": cp.linecap,
                "join": cp.linejoin,
                "anim": cp.animated,
                "icons": icons_map,
            }),
        );
    }
    Value::Object(packs_obj)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_registered_icon_packs_render_valid_gtk_and_web_svgs() {
        assert_eq!(ZBROWSER_ICON_PACKS.len(), 10);
        for pack in ZBROWSER_ICON_PACKS {
            let gtk_svg =
                render_gtk_icon_svg(pack.id, ChromeIcon::Home, "#f5f5f6", "#0a0a0b", 16);
            assert!(gtk_svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
            assert!(!gtk_svg.contains("currentColor"));
            assert!(!gtk_svg.contains("var(--bg"));
            assert!(gtk_svg.contains("#f5f5f6"));

            let web_svg = render_web_icon_svg(pack.id, ChromeIcon::Settings, "");
            assert!(web_svg.contains("data-zi=\"settings\""));
            assert!(web_svg.contains("stroke=\"currentColor\""));
        }
        let payload = build_icon_packs_svg_payload();
        assert!(payload.get("lucide_animated").is_some());
        assert!(payload.get("hugeicons_animated").is_some());
        assert!(payload.get("rune_duotone").is_some());
        assert!(payload.get("bigbull").is_some());
        assert!(payload.get("openmono").is_some());
        assert!(payload.get("luxury_hairline").is_some());

        assert_eq!(workspace_chrome_icon("ws_personal", "Personal", "default", 0), ChromeIcon::User);
        assert_eq!(workspace_chrome_icon("ws_work", "Work", "work", 1), ChromeIcon::Briefcase);
        assert_eq!(workspace_chrome_icon("ws_dev", "Dev", "dev", 2), ChromeIcon::Terminal);
        assert_eq!(workspace_chrome_icon("ws_research", "Research", "default", 3), ChromeIcon::Compass);
        assert_eq!(workspace_chrome_icon("ws_custom", "My Stuff", "default", 0), ChromeIcon::Layers);
        for icon in [ChromeIcon::User, ChromeIcon::Briefcase, ChromeIcon::Terminal, ChromeIcon::Compass] {
            let svg = render_gtk_icon_svg("lucide_animated", icon, "#f5f5f6", "#0a0a0b", 15);
            assert!(svg.starts_with("<svg"));
            assert!(!svg.contains("currentColor"));
        }
    }
}
