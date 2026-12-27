//! Browser configuration & lightweight standalone `zenko.toml` loader (zero coupling to `ZenkoConfig`).

use crate::constants::*;
use crate::custom_studio::is_valid_custom_id;
use crate::error::{BrowserError, Result};
use crate::types::BrowserThemeColors;
use crate::vault::write_owner_only_atomic;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn default_true() -> bool {
    true
}

pub fn expand_tilde(input: &str) -> PathBuf {
    if let Some(stripped) = input.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(stripped);
        }
    } else if input == "~"
        && let Some(home) = dirs::home_dir()
    {
        return home;
    }
    PathBuf::from(input)
}

#[derive(Debug, Clone, Default, Deserialize)]
struct StandaloneGeneralSection {
    #[serde(default)]
    data_dir: Option<String>,
    #[serde(default)]
    hub_dir: Option<String>,
}

/// Lightweight subset of `~/.zenko/zenko.toml` parsed by standalone desktop `zenko-browser`
/// so it shares data_dir, hub downloads, profile, search engine, theme, and vault with Zenko
/// without importing Zenko's full agent configuration.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct StandaloneBrowserSettings {
    #[serde(default)]
    general: StandaloneGeneralSection,
    #[serde(default)]
    pub browser: BrowserConfig,
    #[serde(default)]
    pub browser_theme: BrowserThemeColors,
}

impl StandaloneBrowserSettings {
    pub fn default_config_path() -> PathBuf {
        expand_tilde("~/.zenko/zenko.toml")
    }

    pub fn load_or_default(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| toml::from_str::<Self>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn resolved_data_dir(&self) -> PathBuf {
        self.general
            .data_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(expand_tilde)
            .unwrap_or_else(|| expand_tilde("~/.zenko"))
    }

    pub fn resolved_hub_dir(&self) -> PathBuf {
        self.general
            .hub_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(expand_tilde)
            .unwrap_or_else(|| self.resolved_data_dir().join("hub"))
    }
}

/// In-viewport agent overlay & native chrome customization (Top Bar, Border Beam/Aura, Bibata Cursor, Floating Menu, Page-Agent HUD).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserOverlayConfig {
    /// `minimal` | `compact` | `stealth`
    #[serde(default = "default_chrome_style")]
    pub chrome_style: String,
    /// `minimal_glyphs` | `macos_dots` | `pill_icons`
    #[serde(default = "default_window_controls")]
    pub window_controls: String,
    #[serde(default = "default_true")]
    pub beam_enabled: bool,
    /// `md` | `aura` | `sm` | `line` | `pulse-inner` | `pulse-outside` | `orbit` | `corners` | `none`
    #[serde(default = "default_beam_style")]
    pub beam_style: String,
    /// `theme_accent` | `colorful` | `mono` | `ocean` | `sunset` | `forest` | `candy` | `ice` | `gold`
    #[serde(default = "default_beam_color")]
    pub beam_color_variant: String,
    /// Glow intensity `0.0..=1.0`
    #[serde(default = "default_beam_strength")]
    pub beam_strength: f32,
    #[serde(default = "default_true")]
    pub cursor_enabled: bool,
    /// `bibata_modern_classic` | `bibata_modern_ice` | `bibata_modern_amber` | `bibata_original_classic` | `bibata_original_ice` | `bibata_original_amber` | `bibata_zenko`
    #[serde(default = "default_cursor_style")]
    pub cursor_style: String,
    #[serde(default = "default_cursor_size_px")]
    pub cursor_size_px: u16,
    #[serde(default = "default_true")]
    pub floating_menu_enabled: bool,
    /// `bottom-center` | `bottom-right` | `top-right` | `bottom-left`
    #[serde(default = "default_menu_position")]
    pub floating_menu_position: String,
    #[serde(default = "default_true")]
    pub page_agent_hud: bool,
}

impl Default for BrowserOverlayConfig {
    fn default() -> Self {
        Self {
            chrome_style: default_chrome_style(),
            window_controls: default_window_controls(),
            beam_enabled: true,
            beam_style: default_beam_style(),
            beam_color_variant: default_beam_color(),
            beam_strength: default_beam_strength(),
            cursor_enabled: true,
            cursor_style: default_cursor_style(),
            cursor_size_px: default_cursor_size_px(),
            floating_menu_enabled: true,
            floating_menu_position: default_menu_position(),
            page_agent_hud: true,
        }
    }
}

fn default_chrome_style() -> String {
    ZBROWSER_DEFAULT_CHROME_STYLE.to_string()
}
fn default_window_controls() -> String {
    ZBROWSER_DEFAULT_WINDOW_CONTROLS.to_string()
}
fn default_beam_style() -> String {
    ZBROWSER_DEFAULT_BEAM_STYLE.to_string()
}
fn default_beam_color() -> String {
    ZBROWSER_DEFAULT_BEAM_COLOR.to_string()
}
fn default_beam_strength() -> f32 {
    ZBROWSER_DEFAULT_BEAM_STRENGTH
}

/// Customizable background for the browser shell chrome (left sidebar, top bar, window frame).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ShellBackgroundConfig {
    /// Background mode (`theme` | `color` | `gradient` | `image` | `animated`).
    #[serde(default = "default_shell_bg_mode")]
    pub mode: String,
    /// Custom hex color (`#rrggbb`) used when `mode == "color"`.
    #[serde(default)]
    pub color: String,
    /// Curated dual-mode gradient ID used when `mode == "gradient"`.
    #[serde(default = "default_shell_bg_gradient")]
    pub gradient_id: String,
    /// Optional `https://`, `http://`, or `data:image/` background image used when `mode == "image"`.
    #[serde(default)]
    pub image_url: String,
    /// Animated shell background preset ID used when `mode == "animated"`.
    #[serde(default = "default_shell_bg_animated")]
    pub animated_id: String,
    /// Readability scrim dim intensity (`0..=90`%) over custom images and animated shell surfaces.
    #[serde(default = "default_shell_bg_dim")]
    pub dim: u8,
}

impl Default for ShellBackgroundConfig {
    fn default() -> Self {
        Self {
            mode: default_shell_bg_mode(),
            color: String::new(),
            gradient_id: default_shell_bg_gradient(),
            image_url: String::new(),
            animated_id: default_shell_bg_animated(),
            dim: default_shell_bg_dim(),
        }
    }
}

fn is_valid_hex6(raw: &str) -> bool {
    let s = raw.trim();
    s.len() == 7
        && s.starts_with('#')
        && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}

fn is_safe_background_image_ref(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > ZBROWSER_HOME_WALLPAPER_MAX_LEN
        || trimmed
            .chars()
            .any(|c| matches!(c, '\r' | '\n' | '"' | '\'' | '(' | ')' | '<' | '>'))
    {
        return false;
    }
    trimmed.starts_with(ZBROWSER_ASSET_URI_PREFIX)
        || trimmed.starts_with("https://")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("data:image/png;base64,")
        || trimmed.starts_with("data:image/jpeg;base64,")
        || trimmed.starts_with("data:image/jpg;base64,")
        || trimmed.starts_with("data:image/webp;base64,")
        || trimmed.starts_with("data:image/gif;base64,")
        || trimmed.starts_with("data:image/avif;base64,")
        || trimmed.starts_with("data:image/svg+xml;base64,")
}

impl ShellBackgroundConfig {
    /// Returns a validated copy constrained to declarative shell background registries and safe URLs.
    #[must_use]
    pub fn sanitized(&self) -> Self {
        let mode_lc = self.mode.trim().to_ascii_lowercase();
        let mode = ZBROWSER_SHELL_BG_MODES
            .iter()
            .find(|d| d.id == mode_lc)
            .map_or_else(default_shell_bg_mode, |d| d.id.to_string());
        let color = match is_valid_hex6(&self.color) {
            true => self.color.trim().to_ascii_lowercase(),
            false => String::new(),
        };
        let grad_lc = self.gradient_id.trim().to_ascii_lowercase();
        let gradient_id = ZBROWSER_SHELL_BG_GRADIENTS
            .iter()
            .find(|g| g.id == grad_lc)
            .map_or_else(default_shell_bg_gradient, |g| g.id.to_string());
        let anim_lc = self.animated_id.trim().to_ascii_lowercase();
        let animated_id = if is_valid_custom_id(&anim_lc, ZBROWSER_CUSTOM_BG_ID_PREFIX) {
            anim_lc
        } else {
            ZBROWSER_SHELL_BG_ANIMATED
                .iter()
                .find(|a| a.id == anim_lc)
                .map_or_else(default_shell_bg_animated, |a| a.id.to_string())
        };
        let raw_img = self.image_url.trim();
        let img_safe = is_safe_background_image_ref(raw_img);
        Self {
            mode,
            color,
            gradient_id,
            image_url: match img_safe {
                true => raw_img.to_string(),
                false => String::new(),
            },
            animated_id,
            dim: self.dim.min(90),
        }
    }
}

fn default_shell_bg_mode() -> String {
    "theme".to_string()
}
fn default_shell_bg_gradient() -> String {
    "obsidian_glow".to_string()
}
fn default_shell_bg_animated() -> String {
    "aurora_drift".to_string()
}
fn default_shell_bg_dim() -> u8 {
    45
}

/// Customizable settings for the `zenko://home` Start Page (strictly backward-compatible via `#[serde(default)]`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HomePageConfig {
    /// Display the live clock on `zenko://home`.
    #[serde(default = "default_true")]
    pub show_clock: bool,
    /// Use 24-hour time (`19:40`) instead of 12-hour (`7:40 PM`).
    #[serde(default = "default_true")]
    pub clock_24h: bool,
    /// Display the weekday & calendar date line beneath the clock.
    #[serde(default = "default_true")]
    pub show_date: bool,
    /// Optional short greeting or header line (empty = hidden).
    #[serde(default)]
    pub greeting_text: String,
    /// Display the centered search & `!bang` bar.
    #[serde(default = "default_true")]
    pub show_search_bar: bool,
    /// Visual variant for the `zenko://home` search box
    /// (`pill` | `glass` | `command` | `minimal` | `accent_ring` | `terminal` | `seek`).
    #[serde(default = "default_home_search_variant")]
    pub search_variant: String,
    /// Search box scale (`sm` | `md` | `lg`).
    #[serde(default = "default_home_search_size")]
    pub search_size: String,
    /// Search box corner radius (`sharp` | `rounded` | `soft` | `full`).
    #[serde(default = "default_home_search_radius")]
    pub search_radius: String,
    /// Optional custom search input placeholder (empty uses active engine prompt).
    #[serde(default)]
    pub search_placeholder: String,
    /// Display interactive search-engine switcher badge inside the search box.
    #[serde(default)]
    pub search_show_engine_badge: bool,
    /// Display submit arrow trigger button inside the search box.
    #[serde(default = "default_true")]
    pub search_show_submit: bool,
    /// Display the pinned shortcuts grid.
    #[serde(default = "default_true")]
    pub show_shortcuts: bool,
    /// Number of columns for pinned shortcuts (`4`, `5`, `6`, or `8`).
    #[serde(default = "default_home_shortcut_columns")]
    pub shortcut_columns: u8,
    /// Shortcut visual style (`tiles` | `compact` | `icon_only` | `frameless` | `minimal`).
    #[serde(default = "default_home_shortcut_style")]
    pub shortcut_style: String,
    /// Ordered list of active home screen widget IDs (empty by default).
    #[serde(default)]
    pub widgets: Vec<String>,
    /// Widget grid column count (`1`, `2`, or `3`).
    #[serde(default = "default_home_widget_columns")]
    pub widget_columns: u8,
    /// Vertical canvas alignment (`center` | `top`).
    #[serde(default = "default_home_alignment")]
    pub alignment: String,
    /// Canvas backdrop atmosphere (`flat` | `grid` | `dots` | `glow` | `custom` | react-bits ID).
    #[serde(default = "default_home_backdrop")]
    pub backdrop: String,
    /// Optional `https://`, `http://`, or `data:image/` wallpaper when `backdrop == "custom"`.
    #[serde(default)]
    pub wallpaper_url: String,
    /// Scrim dim intensity (`0..=90`%) over custom wallpaper to guarantee WCAG text legibility.
    #[serde(default = "default_home_wallpaper_dim")]
    pub wallpaper_dim: u8,
    /// Optional blur radius (`0..=24` px) applied to custom wallpaper images.
    #[serde(default)]
    pub wallpaper_blur: u8,
}

impl Default for HomePageConfig {
    fn default() -> Self {
        Self {
            show_clock: true,
            clock_24h: true,
            show_date: true,
            greeting_text: String::new(),
            show_search_bar: true,
            search_variant: default_home_search_variant(),
            search_size: default_home_search_size(),
            search_radius: default_home_search_radius(),
            search_placeholder: String::new(),
            search_show_engine_badge: false,
            search_show_submit: true,
            show_shortcuts: true,
            shortcut_columns: default_home_shortcut_columns(),
            shortcut_style: default_home_shortcut_style(),
            widgets: Vec::new(),
            widget_columns: default_home_widget_columns(),
            alignment: default_home_alignment(),
            backdrop: default_home_backdrop(),
            wallpaper_url: String::new(),
            wallpaper_dim: default_home_wallpaper_dim(),
            wallpaper_blur: 0,
        }
    }
}

impl HomePageConfig {
    /// Returns a validated copy constrained to declarative registry tables and safe URL schemes.
    pub fn sanitized(&self) -> Self {
        let cols = match ZBROWSER_HOME_SHORTCUT_COLUMNS.contains(&self.shortcut_columns) {
            true => self.shortcut_columns,
            false => default_home_shortcut_columns(),
        };
        let widget_columns = match ZBROWSER_HOME_WIDGET_COLUMNS.contains(&self.widget_columns) {
            true => self.widget_columns,
            false => default_home_widget_columns(),
        };
        let search_var_lc = self.search_variant.trim().to_ascii_lowercase();
        let search_variant = ZBROWSER_HOME_SEARCH_VARIANTS
            .iter()
            .find(|d| d.id == search_var_lc)
            .map_or_else(default_home_search_variant, |d| d.id.to_string());
        let search_size_lc = self.search_size.trim().to_ascii_lowercase();
        let search_size = ZBROWSER_HOME_SEARCH_SIZES
            .iter()
            .find(|d| d.id == search_size_lc)
            .map_or_else(default_home_search_size, |d| d.id.to_string());
        let search_rad_lc = self.search_radius.trim().to_ascii_lowercase();
        let search_radius = ZBROWSER_HOME_SEARCH_RADII
            .iter()
            .find(|d| d.id == search_rad_lc)
            .map_or_else(default_home_search_radius, |d| d.id.to_string());
        let search_placeholder: String = self
            .search_placeholder
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(ZBROWSER_HOME_PLACEHOLDER_MAX_LEN)
            .collect();
        let style_lc = self.shortcut_style.trim().to_ascii_lowercase();
        let shortcut_style = ZBROWSER_HOME_SHORTCUT_STYLES
            .iter()
            .find(|d| d.id == style_lc)
            .map_or_else(default_home_shortcut_style, |d| d.id.to_string());
        let mut widgets: Vec<String> = Vec::with_capacity(self.widgets.len());
        for raw_w in &self.widgets {
            let w_lc = raw_w.trim().to_ascii_lowercase();
            let valid_id = ZBROWSER_HOME_WIDGETS
                .iter()
                .find(|d| d.id == w_lc)
                .map(|d| d.id.to_string())
                .or_else(|| {
                    is_valid_custom_id(&w_lc, ZBROWSER_CUSTOM_WIDGET_ID_PREFIX).then_some(w_lc)
                });
            if let Some(id) = valid_id
                && !widgets.iter().any(|existing| existing == &id)
            {
                widgets.push(id);
            }
        }
        let align_lc = self.alignment.trim().to_ascii_lowercase();
        let alignment = ZBROWSER_HOME_ALIGNMENTS
            .iter()
            .find(|d| d.id == align_lc)
            .map_or_else(default_home_alignment, |d| d.id.to_string());
        let bd_lc = self.backdrop.trim().to_ascii_lowercase();
        let backdrop = if is_valid_custom_id(&bd_lc, ZBROWSER_CUSTOM_BG_ID_PREFIX) {
            bd_lc
        } else {
            ZBROWSER_HOME_BACKDROPS
                .iter()
                .find(|d| d.id == bd_lc)
                .map_or_else(default_home_backdrop, |d| d.id.to_string())
        };
        let greeting_text: String = self
            .greeting_text
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(ZBROWSER_HOME_GREETING_MAX_LEN)
            .collect();
        let raw_wp = self.wallpaper_url.trim();
        let wp_safe = is_safe_background_image_ref(raw_wp);
        Self {
            show_clock: self.show_clock,
            clock_24h: self.clock_24h,
            show_date: self.show_date,
            greeting_text,
            show_search_bar: self.show_search_bar,
            search_variant,
            search_size,
            search_radius,
            search_placeholder,
            search_show_engine_badge: self.search_show_engine_badge,
            search_show_submit: self.search_show_submit,
            show_shortcuts: self.show_shortcuts,
            shortcut_columns: cols,
            shortcut_style,
            widgets,
            widget_columns,
            alignment,
            backdrop,
            wallpaper_url: match wp_safe {
                true => raw_wp.to_string(),
                false => String::new(),
            },
            wallpaper_dim: self.wallpaper_dim.min(90),
            wallpaper_blur: self.wallpaper_blur.min(24),
        }
    }
}

fn default_home_search_variant() -> String {
    "pill".to_string()
}
fn default_home_search_size() -> String {
    "md".to_string()
}
fn default_home_search_radius() -> String {
    "full".to_string()
}
fn default_home_shortcut_columns() -> u8 {
    6
}
fn default_home_shortcut_style() -> String {
    "tiles".to_string()
}
fn default_home_widget_columns() -> u8 {
    2
}
fn default_home_alignment() -> String {
    "center".to_string()
}
fn default_home_backdrop() -> String {
    "flat".to_string()
}
fn default_home_wallpaper_dim() -> u8 {
    55
}
fn default_cursor_style() -> String {
    ZBROWSER_DEFAULT_CURSOR_STYLE.to_string()
}
fn default_cursor_size_px() -> u16 {
    ZBROWSER_DEFAULT_CURSOR_SIZE_PX
}
fn default_menu_position() -> String {
    ZBROWSER_DEFAULT_MENU_POSITION.to_string()
}

/// Customizable desktop URL / Search Bar appearance (`[browser.search_bar]` in `zenko.toml`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChromeSearchBarConfig {
    /// Visual style (`pill` | `rounded` | `flat` | `floating`).
    #[serde(default = "default_chrome_search_style")]
    pub style: String,
    /// Bar height density (`compact` | `default` | `tall`).
    #[serde(default = "default_chrome_search_density")]
    pub density: String,
    /// Show Zenko Shield quick button on the left side of the address bar.
    #[serde(default = "default_true")]
    pub show_shield: bool,
    /// Show full `https://` URL vs clean domain highlight.
    #[serde(default = "default_true")]
    pub show_protocol: bool,
}

impl Default for ChromeSearchBarConfig {
    fn default() -> Self {
        Self {
            style: default_chrome_search_style(),
            density: default_chrome_search_density(),
            show_shield: true,
            show_protocol: true,
        }
    }
}

impl ChromeSearchBarConfig {
    #[must_use]
    pub fn sanitized(&self) -> Self {
        let s_lc = self.style.trim().to_ascii_lowercase();
        let style = ZBROWSER_SEARCH_BAR_STYLES
            .iter()
            .find(|(k, _)| *k == s_lc)
            .map_or_else(default_chrome_search_style, |(k, _)| (*k).to_string());
        let d_lc = self.density.trim().to_ascii_lowercase();
        let density = ZBROWSER_SEARCH_BAR_DENSITIES
            .iter()
            .find(|(k, _)| *k == d_lc)
            .map_or_else(default_chrome_search_density, |(k, _)| (*k).to_string());
        Self {
            style,
            density,
            show_shield: self.show_shield,
            show_protocol: self.show_protocol,
        }
    }
}

fn default_chrome_search_style() -> String {
    "rounded".to_string()
}
fn default_chrome_search_density() -> String {
    "default".to_string()
}

/// Customizable Sidebar Tabs & Pinned Essentials Grid appearance (`[browser.tabs_ui]` in `zenko.toml`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChromeTabsConfig {
    /// Tab row style (`pill` | `minimal` | `card` | `compact`).
    #[serde(default = "default_chrome_tabs_style")]
    pub style: String,
    /// Tab row vertical spacing (`compact` | `comfortable` | `spacious`).
    #[serde(default = "default_chrome_tabs_density")]
    pub density: String,
    /// Pinned websites grid columns (`0` = responsive auto, or `3`..=`5`).
    #[serde(default)]
    pub pinned_columns: u8,
    /// Legacy field kept for serde compatibility; left sidebar tab close (`×`) is always visible.
    #[serde(default)]
    pub close_on_hover: bool,
    /// Show playing audio / mute badges on tabs.
    #[serde(default = "default_true")]
    pub show_audio_badge: bool,
}

impl Default for ChromeTabsConfig {
    fn default() -> Self {
        Self {
            style: default_chrome_tabs_style(),
            density: default_chrome_tabs_density(),
            pinned_columns: 0,
            close_on_hover: false,
            show_audio_badge: true,
        }
    }
}

impl ChromeTabsConfig {
    #[must_use]
    pub fn sanitized(&self) -> Self {
        let s_lc = self.style.trim().to_ascii_lowercase();
        let style = ZBROWSER_TABS_STYLES
            .iter()
            .find(|(k, _)| *k == s_lc)
            .map_or_else(default_chrome_tabs_style, |(k, _)| (*k).to_string());
        let d_lc = self.density.trim().to_ascii_lowercase();
        let density = ZBROWSER_TABS_DENSITIES
            .iter()
            .find(|(k, _)| *k == d_lc)
            .map_or_else(default_chrome_tabs_density, |(k, _)| (*k).to_string());
        let pinned_columns = match self.pinned_columns {
            3..=5 => self.pinned_columns,
            _ => 0,
        };
        Self {
            style,
            density,
            pinned_columns,
            close_on_hover: self.close_on_hover,
            show_audio_badge: self.show_audio_badge,
        }
    }
}

fn default_chrome_tabs_style() -> String {
    "pill".to_string()
}
fn default_chrome_tabs_density() -> String {
    "comfortable".to_string()
}
fn default_glance_trigger() -> String {
    "alt_click".to_string()
}

/// Per-origin user permission policy (`ask` | `allow` | `block`), stored owner-only `0600`
/// in `~/.zenko/browser_site_permissions.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SitePermissionsStore {
    #[serde(default)]
    pub hosts: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
}

impl SitePermissionsStore {
    pub fn get(&self, host: &str, key: &str) -> &str {
        let h = host.trim().to_ascii_lowercase();
        self.hosts
            .get(&h)
            .and_then(|m| m.get(key))
            .map(String::as_str)
            .unwrap_or("block")
    }

    pub fn set(&mut self, host: &str, key: &str, decision: &str) -> String {
        let h = host.trim().to_ascii_lowercase();
        let norm = match decision.trim().to_ascii_lowercase().as_str() {
            "allow" => "allow",
            "ask" => "ask",
            _ => "block",
        }
        .to_string();
        if !h.is_empty() && ZBROWSER_SITE_PERMISSION_KEYS.iter().any(|(k, _)| *k == key) {
            let entry = self.hosts.entry(h).or_default();
            entry.insert(key.to_string(), norm.clone());
        }
        norm
    }

    pub fn cycle(&mut self, host: &str, key: &str) -> String {
        let next = match self.get(host, key) {
            "block" => "allow",
            "allow" => "ask",
            _ => "block",
        };
        self.set(host, key, next)
    }

    pub fn clear_host(&mut self, host: &str) {
        self.hosts.remove(&host.trim().to_ascii_lowercase());
    }
}

pub fn load_site_permissions(data_dir: &Path) -> SitePermissionsStore {
    let path = data_dir.join(ZBROWSER_SITE_PERMISSIONS_FILENAME);
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<SitePermissionsStore>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_site_permissions(data_dir: &Path, store: &SitePermissionsStore) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec_pretty(store)?;
    write_owner_only_atomic(&data_dir.join(ZBROWSER_SITE_PERMISSIONS_FILENAME), &bytes)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// `auto` | `webkit` | `firefox` | `helium` | `safari` | `brave` | `vivaldi` | `edge` | `cdp` | `moli` | `obscura` | `lightpanda`
    #[serde(default = "default_browser_backend")]
    pub backend: String,
    /// Ordered priority list used when `backend = "auto"` (for BOTH `gui` and `headless`).
    /// Defaults to `["webkit", "firefox", "helium", "safari", "brave", "vivaldi", "edge", "cdp"]`.
    #[serde(default = "default_browser_priority_order")]
    pub priority_order: Vec<String>,
    /// `headless` | `gui` | `attach`
    #[serde(default = "default_browser_mode")]
    pub default_mode: String,
    #[serde(default)]
    pub binary_path: String,
    #[serde(default)]
    pub cdp_url: String,
    /// Optional HTTP/HTTPS/SOCKS5 proxy URL applied across all browser engines (`""` = system default, `"direct"` = no proxy).
    #[serde(default)]
    pub proxy_url: String,
    #[serde(default = "default_browser_profile")]
    pub default_profile: String,
    /// Optional strict domain allowlist (`example.com` matches `example.com` and `*.example.com`). Empty = unrestricted.
    #[serde(default)]
    pub allowed_domains: Vec<String>,
    /// Allow browsing local dev servers (`localhost` / `127.0.0.1`) while still blocking cloud metadata & LAN IPs.
    #[serde(default = "default_true")]
    pub allow_localhost: bool,
    #[serde(default)]
    pub allow_private_lan: bool,
    #[serde(default)]
    pub block_images_in_headless: bool,
    /// Block known analytics/ad/telemetry tracker hosts in headless Chromium while preserving CSS layout.
    #[serde(default = "default_true")]
    pub block_trackers: bool,
    /// Zenko Shield protection aggressiveness (`standard` | `aggressive`).
    #[serde(default = "default_adblock_level")]
    pub adblock_level: String,
    /// Enable YouTube Ad Shield (`DOCUMENT_START` JSON ad pruning, Shorts/feed scrub, SSAI instant skip).
    #[serde(default = "default_true")]
    pub youtube_ad_shield: bool,
    /// User-allowlisted sites where Zenko Shield pauses filtering (e.g. `["example.com"]`).
    #[serde(default)]
    pub adblock_allowlist: Vec<String>,
    /// Block GDPR & cookie consent banners automatically via native C++ cosmetic/CMP rules.
    #[serde(default = "default_true")]
    pub cookie_banner_block: bool,
    /// Strip tracking query parameters (`utm_*`, `fbclid`, `gclid`, `si`, ...) on navigation & copy.
    #[serde(default = "default_true")]
    pub strip_tracking_params: bool,
    /// Unwrap bounce-tracking redirectors (`l.facebook.com`, `google.com/url`, `out.reddit.com`, ...).
    #[serde(default = "default_true")]
    pub debounce_redirects: bool,
    /// Automatically upgrade public `http://` navigations to `https://` (excludes localhost/LAN).
    #[serde(default = "default_true")]
    pub https_first: bool,
    /// Enable Brave-style per-session, per-origin Fingerprint Protection ("Farbling").
    #[serde(default = "default_true")]
    pub fingerprint_farbling: bool,
    /// Enable Native LocalCDN emulation (serve cached public CDN JS/CSS libraries locally via `zenko-cdn://`).
    #[serde(default = "default_true")]
    pub local_cdn_enabled: bool,
    /// Strip `Referer`, `Origin`, and `Cookie` metadata on fallback uncached public CDN requests.
    #[serde(default = "default_true")]
    pub local_cdn_strip_metadata: bool,
    /// Google Fonts privacy posture (`local_cache` | `block` | `allow`).
    #[serde(default = "default_google_fonts_mode")]
    pub google_fonts_mode: String,
    /// Enable Zen-style Compact Mode (auto-hide sidebar & topbar for distraction-free viewport).
    #[serde(default)]
    pub compact_mode: bool,
    /// Forgetful Browsing domains: automatically purge cookies & storage when their last tab closes.
    #[serde(default)]
    pub forgetful_domains: Vec<String>,
    /// Domains allowed to stay on plain `http://` when HTTPS-First is enabled.
    #[serde(default)]
    pub https_http_allowlist: Vec<String>,
    /// Keep audio muted when launching visible GUI browser windows (default `false` so video/music playback is audible).
    #[serde(default)]
    pub mute_audio_in_gui: bool,
    #[serde(default = "default_true")]
    pub auto_escalate_spa: bool,
    /// Keep GUI browser windows from stealing keyboard focus when opened (`gtk_window_set_focus_on_map(false)`).
    #[serde(default = "default_true")]
    pub no_focus_steal: bool,
    #[serde(default = "default_browser_idle_timeout")]
    pub idle_timeout_secs: u64,
    /// Idle duration in seconds before inactive background tabs are auto-suspended to `about:blank` (0 disables).
    #[serde(default = "default_browser_tab_suspend_secs")]
    pub tab_suspend_secs: u64,
    #[serde(default = "default_browser_viewport_width")]
    pub viewport_width: u32,
    #[serde(default = "default_browser_viewport_height")]
    pub viewport_height: u32,
    /// Default free search engine used by Zenko Browser's address bar (`duckduckgo`, `brave`,
    /// `startpage`, `qwant`, `ecosia`, `mojeek`, `wikipedia`, `google`).
    #[serde(default = "default_browser_search_engine")]
    pub search_engine: String,
    /// Persist cookies, localStorage, and IndexedDB across restarts ("Remember Me" logins,
    /// disables WebKit ITP on persistent profiles so cross-subdomain OAuth logins like YouTube stay signed in).
    #[serde(default = "default_true")]
    pub remember_sessions: bool,
    /// Record visited URLs (with sensitive query tokens stripped) into shared human + AI history.
    #[serde(default = "default_true")]
    pub save_history: bool,
    /// Preserve authentic native browser prototypes/fidelity (`fetch.toString()`, hardware media,
    /// clean non-automated signatures) so mainstream sites don't reject Zenko Browser.
    #[serde(default = "default_true")]
    pub stealth_fidelity: bool,
    /// Emit verbose WebKit/GStreamer/network debug diagnostics for troubleshooting.
    #[serde(default)]
    pub debug_logging: bool,
    /// When `backend = "auto"` and `mode = "headless"`, prioritize installed Tier-1 zero-paint
    /// headless engines (`lightpanda`, `moli`, `obscura`) for ultra-low RAM (~30-60 MB) and
    /// transparently escalate to `webkit`/`cdp` (preserving cookies & URL) when visual/GUI
    /// actions (`screenshot`, `pdf`, `show`, `audit`) are requested. Opt-in (default `false`)
    /// so default `auto` preserves 100% full-standards fidelity on `zenko-webkit`.
    #[serde(default)]
    pub headless_fast_engine: bool,
    /// Automatically route known DRM / Chrome-first studio domains (e.g. Figma, Google Flow/Docs,
    /// Netflix, Spotify) to an installed Chromium/Helium engine when `backend = "auto"`.
    #[serde(default = "default_true")]
    pub auto_domain_routing: bool,
    /// Optional user-defined per-domain engine overrides (`{"github.com": "obscura", "figma.com": "cdp"}`).
    #[serde(default)]
    pub domain_backends: std::collections::BTreeMap<String, String>,
    /// Restore previously open HTTP(S) tabs automatically when opening Zenko Browser in GUI mode.
    #[serde(default)]
    pub restore_last_session: bool,
    /// Continuously checkpoint open tabs & automatically restore them when reopening after a crash.
    #[serde(default = "default_true")]
    pub restore_on_crash: bool,
    /// Keep pinned websites ("Essentials") loaded/ready at the top of the sidebar across restarts.
    #[serde(default = "default_true")]
    pub auto_open_pinned_sites: bool,
    /// Zen Glance floating link-preview trigger (`alt_click` | `shift_click` | `alt_or_shift`).
    #[serde(default = "default_glance_trigger")]
    pub glance_trigger: String,
    /// Defer loading background restored tabs until clicked (`0 MB` until activated, Firefox/Brave-style).
    #[serde(default = "default_true")]
    pub lazy_session_restore: bool,
    /// Memory Saver tier (`balanced` | `maximum` | `off`) controlling idle tab sleep & WebKit RAM pressure.
    #[serde(default = "default_memory_saver_mode")]
    pub memory_saver_mode: String,
    /// Enable instant Back/Forward Cache (BFCache) in desktop GUI mode when Memory Saver allows it.
    #[serde(default = "default_true")]
    pub bfcache_enabled: bool,
    /// Pre-resolve non-tracker HTTPS link hosts after an 85ms hover (privacy-safe speculative preconnect).
    #[serde(default = "default_true")]
    pub hover_preconnect: bool,
    /// Active unified theme palette family ID (`obsidian_vermilion`, `midnight_cobalt`, ...).
    #[serde(default = "default_browser_theme_preset")]
    pub theme_preset: String,
    /// Global color mode (`dark` | `light` | `system`) governing chrome, internal pages, and websites.
    #[serde(default = "default_browser_color_mode")]
    pub color_mode: String,
    /// Desktop navigation chrome layout (`left_sidebar` | `top_bar`).
    #[serde(default = "default_browser_shell_layout")]
    pub shell_layout: String,
    /// Browser shell background customization (solid color, curated gradient, image, or animated).
    #[serde(default)]
    pub shell_bg: ShellBackgroundConfig,
    /// Active UI typography preset ID (`apple_sf`, `samsung_one`, `google_sans`, `openmono`, ...).
    #[serde(default = "default_browser_font_preset")]
    pub font_preset: String,
    /// Active vector icon pack ID (`lucide_animated`, `hugeicons_animated`, `rune_duotone`, `bigbull`, `openmono`, ...).
    #[serde(default = "default_browser_icon_pack")]
    pub icon_pack: String,
    /// Start page (`zenko://home`) layout, clock, shortcuts, and backdrop customization.
    #[serde(default)]
    pub home: HomePageConfig,
    /// Desktop URL / Search Bar customization.
    #[serde(default)]
    pub search_bar: ChromeSearchBarConfig,
    /// Desktop Sidebar Tabs & Pinned Grid customization.
    #[serde(default)]
    pub tabs_ui: ChromeTabsConfig,
    /// Visual agent overlay customization (Border Beam, Bibata Cursor, Floating Menu, Page-Agent HUD).
    #[serde(default)]
    pub overlay: BrowserOverlayConfig,
}

impl Default for BrowserConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            backend: default_browser_backend(),
            priority_order: default_browser_priority_order(),
            default_mode: default_browser_mode(),
            binary_path: String::new(),
            cdp_url: String::new(),
            proxy_url: String::new(),
            default_profile: default_browser_profile(),
            allowed_domains: Vec::new(),
            allow_localhost: true,
            allow_private_lan: false,
            block_images_in_headless: false,
            block_trackers: true,
            adblock_level: default_adblock_level(),
            youtube_ad_shield: true,
            adblock_allowlist: Vec::new(),
            cookie_banner_block: true,
            strip_tracking_params: true,
            debounce_redirects: true,
            https_first: true,
            fingerprint_farbling: true,
            local_cdn_enabled: true,
            local_cdn_strip_metadata: true,
            google_fonts_mode: default_google_fonts_mode(),
            compact_mode: false,
            forgetful_domains: Vec::new(),
            https_http_allowlist: Vec::new(),
            mute_audio_in_gui: false,
            auto_escalate_spa: true,
            no_focus_steal: true,
            idle_timeout_secs: default_browser_idle_timeout(),
            tab_suspend_secs: default_browser_tab_suspend_secs(),
            viewport_width: default_browser_viewport_width(),
            viewport_height: default_browser_viewport_height(),
            search_engine: default_browser_search_engine(),
            remember_sessions: true,
            save_history: true,
            stealth_fidelity: true,
            debug_logging: false,
            headless_fast_engine: false,
            auto_domain_routing: true,
            domain_backends: std::collections::BTreeMap::new(),
            restore_last_session: false,
            restore_on_crash: true,
            auto_open_pinned_sites: true,
            glance_trigger: default_glance_trigger(),
            lazy_session_restore: true,
            memory_saver_mode: default_memory_saver_mode(),
            bfcache_enabled: true,
            hover_preconnect: true,
            theme_preset: default_browser_theme_preset(),
            color_mode: default_browser_color_mode(),
            shell_layout: default_browser_shell_layout(),
            shell_bg: ShellBackgroundConfig::default(),
            font_preset: default_browser_font_preset(),
            icon_pack: default_browser_icon_pack(),
            home: HomePageConfig::default(),
            search_bar: ChromeSearchBarConfig::default(),
            tabs_ui: ChromeTabsConfig::default(),
            overlay: BrowserOverlayConfig::default(),
        }
    }
}

fn default_browser_theme_preset() -> String {
    crate::registry::ZBROWSER_DEFAULT_THEME_PRESET.to_string()
}
fn default_browser_color_mode() -> String {
    crate::registry::ZBROWSER_DEFAULT_COLOR_MODE.to_string()
}
fn default_browser_shell_layout() -> String {
    crate::registry::ZBROWSER_DEFAULT_SHELL_LAYOUT.to_string()
}
fn default_browser_search_engine() -> String {
    ZBROWSER_DEFAULT_SEARCH_ENGINE.to_string()
}

fn default_browser_backend() -> String {
    ZBROWSER_DEFAULT_BACKEND.to_string()
}
fn default_browser_priority_order() -> Vec<String> {
    ZBROWSER_DEFAULT_PRIORITY_ORDER
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}
fn default_browser_mode() -> String {
    ZBROWSER_DEFAULT_MODE.to_string()
}
fn default_browser_profile() -> String {
    ZBROWSER_DEFAULT_PROFILE.to_string()
}
fn default_browser_idle_timeout() -> u64 {
    ZBROWSER_DEFAULT_IDLE_TIMEOUT_SECS
}
fn default_browser_tab_suspend_secs() -> u64 {
    ZBROWSER_DEFAULT_TAB_SUSPEND_SECS
}
fn default_browser_viewport_width() -> u32 {
    ZBROWSER_DEFAULT_VIEWPORT_WIDTH
}
fn default_browser_viewport_height() -> u32 {
    ZBROWSER_DEFAULT_VIEWPORT_HEIGHT
}
fn default_browser_font_preset() -> String {
    ZBROWSER_DEFAULT_FONT_PRESET.to_string()
}
fn default_browser_icon_pack() -> String {
    ZBROWSER_DEFAULT_ICON_PACK.to_string()
}
fn default_adblock_level() -> String {
    ZBROWSER_DEFAULT_ADBLOCK_LEVEL.to_string()
}
fn default_memory_saver_mode() -> String {
    ZBROWSER_DEFAULT_MEMORY_SAVER_MODE.to_string()
}
fn default_google_fonts_mode() -> String {
    ZBROWSER_DEFAULT_GOOGLE_FONTS_MODE.to_string()
}

/// Atomically updates `[browser]` and `[browser_theme]` sections inside `zenko.toml` while
/// preserving `[general]` and any other existing Zenko agent sections untouched.
pub fn save_standalone_browser_settings(
    path: &Path,
    browser: &BrowserConfig,
    theme: &BrowserThemeColors,
) -> Result<()> {
    let mut root: toml::Table = std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| toml::from_str::<toml::Table>(&raw).ok())
        .unwrap_or_default();

    let browser_val = toml::Value::try_from(browser)
        .map_err(|e| BrowserError::Config(format!("failed to serialize browser config: {e}")))?;
    let theme_val = toml::Value::try_from(theme)
        .map_err(|e| BrowserError::Config(format!("failed to serialize browser theme: {e}")))?;

    root.insert("browser".to_string(), browser_val);
    root.insert("browser_theme".to_string(), theme_val);

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let rendered = toml::to_string_pretty(&root)
        .map_err(|e| BrowserError::Config(format!("failed to format zenko.toml: {e}")))?;
    write_owner_only_atomic(path, rendered.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_standalone_browser_settings_preserves_other_sections_and_roundtrips() {
        let dir = std::env::temp_dir().join(format!("zenko_cfg_save_{}", crate::new_id()));
        let cfg_path = dir.join("zenko.toml");
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(
            &cfg_path,
            "[general]\ndata_dir = \"~/.zenko\"\n\n[llm]\nmodel = \"gemini-2.5-pro\"\n",
        )
        .expect("seed toml");

        let mut bcfg = BrowserConfig::default();
        bcfg.search_engine = "brave".into();
        bcfg.restore_last_session = true;
        bcfg.viewport_width = 1440;
        bcfg.font_preset = "openmono".into();
        bcfg.icon_pack = "hugeicons_animated".into();
        bcfg.home.clock_24h = false;
        bcfg.home.greeting_text = "Focus Mode".into();
        bcfg.home.search_variant = "glass".into();
        bcfg.home.search_size = "lg".into();
        bcfg.home.search_radius = "rounded".into();
        bcfg.home.search_placeholder = "Ask or jump...".into();
        bcfg.home.search_show_engine_badge = true;
        bcfg.home.search_show_submit = false;
        bcfg.home.shortcut_columns = 8;
        bcfg.home.shortcut_style = "icon_only".into();
        bcfg.home.widgets = vec!["weather".into(), "stocks".into()];
        bcfg.home.widget_columns = 3;
        bcfg.home.backdrop = "grid".into();
        bcfg.shell_bg.mode = "gradient".into();
        bcfg.shell_bg.gradient_id = "midnight_ocean".into();
        bcfg.shell_bg.dim = 50;

        let mut theme = BrowserThemeColors::default();
        theme.accent = "#3b82f6".into();
        theme.chrome_style = "compact".into();

        save_standalone_browser_settings(&cfg_path, &bcfg, &theme).expect("save settings");

        let raw = std::fs::read_to_string(&cfg_path).expect("read toml");
        assert!(raw.contains("gemini-2.5-pro"));
        let loaded = StandaloneBrowserSettings::load_or_default(&cfg_path);
        assert_eq!(loaded.browser.search_engine, "brave");
        assert!(loaded.browser.restore_last_session);
        assert_eq!(loaded.browser.viewport_width, 1440);
        assert_eq!(loaded.browser.font_preset, "openmono");
        assert_eq!(loaded.browser.icon_pack, "hugeicons_animated");
        assert!(!loaded.browser.home.clock_24h);
        assert_eq!(loaded.browser.home.greeting_text, "Focus Mode");
        assert_eq!(loaded.browser.home.search_variant, "glass");
        assert_eq!(loaded.browser.home.search_size, "lg");
        assert_eq!(loaded.browser.home.search_radius, "rounded");
        assert_eq!(loaded.browser.home.search_placeholder, "Ask or jump...");
        assert!(loaded.browser.home.search_show_engine_badge);
        assert!(!loaded.browser.home.search_show_submit);
        assert_eq!(loaded.browser.home.shortcut_columns, 8);
        assert_eq!(loaded.browser.home.shortcut_style, "icon_only");
        assert_eq!(
            loaded.browser.home.widgets,
            vec!["weather".to_string(), "stocks".to_string()]
        );
        assert_eq!(loaded.browser.home.widget_columns, 3);
        assert_eq!(loaded.browser.home.backdrop, "grid");
        assert_eq!(loaded.browser.shell_bg.mode, "gradient");
        assert_eq!(loaded.browser.shell_bg.gradient_id, "midnight_ocean");
        assert_eq!(loaded.browser.shell_bg.dim, 50);
        assert_eq!(loaded.browser_theme.accent, "#3b82f6");
        assert_eq!(loaded.browser_theme.chrome_style, "compact");

        let bad_home = HomePageConfig {
            search_variant: "bogus".into(),
            search_size: "huge".into(),
            search_radius: "oval".into(),
            shortcut_columns: 99,
            shortcut_style: "invalid".into(),
            widgets: vec![
                "weather".into(),
                "unknown_widget".into(),
                "weather".into(),
                "crypto".into(),
            ],
            widget_columns: 9,
            alignment: "sideways".into(),
            backdrop: "neon".into(),
            wallpaper_url: "javascript:alert(1)".into(),
            wallpaper_dim: 250,
            ..HomePageConfig::default()
        }
        .sanitized();
        assert_eq!(bad_home.search_variant, "pill");
        assert_eq!(bad_home.search_size, "md");
        assert_eq!(bad_home.search_radius, "full");
        assert_eq!(bad_home.shortcut_columns, 6);
        assert_eq!(bad_home.shortcut_style, "tiles");
        assert_eq!(
            bad_home.widgets,
            vec!["weather".to_string(), "crypto".to_string()]
        );
        assert_eq!(bad_home.widget_columns, 2);
        assert_eq!(bad_home.alignment, "center");
        assert_eq!(bad_home.backdrop, "flat");
        assert!(bad_home.wallpaper_url.is_empty());
        assert_eq!(bad_home.wallpaper_dim, 90);

        let bad_shell = ShellBackgroundConfig {
            mode: "bogus".into(),
            color: "red;background:url(x)".into(),
            gradient_id: "none".into(),
            image_url: "javascript:alert(1)".into(),
            animated_id: "invalid".into(),
            dim: 200,
        }
        .sanitized();
        assert_eq!(bad_shell.mode, "theme");
        assert!(bad_shell.color.is_empty());
        assert_eq!(bad_shell.gradient_id, "obsidian_glow");
        assert!(bad_shell.image_url.is_empty());
        assert_eq!(bad_shell.animated_id, "aurora_drift");
        assert_eq!(bad_shell.dim, 90);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn search_bar_tabs_and_site_permissions_sanitize_and_roundtrip() {
        let sb = ChromeSearchBarConfig {
            style: "unknown".into(),
            density: "giant".into(),
            show_shield: false,
            show_protocol: true,
        }
        .sanitized();
        assert_eq!(sb.style, "rounded");
        assert_eq!(sb.density, "default");
        assert!(!sb.show_shield);
        assert!(sb.show_protocol);

        let tb = ChromeTabsConfig {
            style: "bogus".into(),
            density: "tiny".into(),
            pinned_columns: 9,
            close_on_hover: false,
            show_audio_badge: true,
        }
        .sanitized();
        assert_eq!(tb.style, "pill");
        assert_eq!(tb.density, "comfortable");
        assert_eq!(tb.pinned_columns, 0);
        assert!(!tb.close_on_hover);

        let dir = std::env::temp_dir().join(format!("zenko_sperm_{}", crate::new_id()));
        let mut store = SitePermissionsStore::default();
        assert_eq!(store.get("example.com", "camera"), "block");
        assert_eq!(store.cycle("example.com", "camera"), "allow");
        assert_eq!(store.cycle("example.com", "camera"), "ask");
        assert_eq!(store.cycle("example.com", "camera"), "block");
        store.set("Example.COM", "notifications", "allow");
        store.set("example.com", "bogus_key", "allow");
        save_site_permissions(&dir, &store).expect("save site perms");

        let reloaded = load_site_permissions(&dir);
        assert_eq!(reloaded.get("example.com", "notifications"), "allow");
        assert_eq!(reloaded.get("example.com", "bogus_key"), "block");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
