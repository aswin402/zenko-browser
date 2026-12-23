//! Browser configuration & lightweight standalone `zenko.toml` loader (zero coupling to `ZenkoConfig`).

use crate::constants::*;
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
    /// Display the centered search & `!bang` pill.
    #[serde(default = "default_true")]
    pub show_search_bar: bool,
    /// Display the pinned shortcuts grid.
    #[serde(default = "default_true")]
    pub show_shortcuts: bool,
    /// Number of columns for pinned shortcuts (`4`, `5`, `6`, or `8`).
    #[serde(default = "default_home_shortcut_columns")]
    pub shortcut_columns: u8,
    /// Shortcut card visual style (`tiles` | `compact` | `minimal`).
    #[serde(default = "default_home_shortcut_style")]
    pub shortcut_style: String,
    /// Vertical canvas alignment (`center` | `top`).
    #[serde(default = "default_home_alignment")]
    pub alignment: String,
    /// Canvas backdrop atmosphere (`flat` | `grid` | `dots` | `glow` | `custom`).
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
            show_shortcuts: true,
            shortcut_columns: default_home_shortcut_columns(),
            shortcut_style: default_home_shortcut_style(),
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
        let style_lc = self.shortcut_style.trim().to_ascii_lowercase();
        let shortcut_style = ZBROWSER_HOME_SHORTCUT_STYLES
            .iter()
            .find(|d| d.id == style_lc)
            .map_or_else(default_home_shortcut_style, |d| d.id.to_string());
        let align_lc = self.alignment.trim().to_ascii_lowercase();
        let alignment = ZBROWSER_HOME_ALIGNMENTS
            .iter()
            .find(|d| d.id == align_lc)
            .map_or_else(default_home_alignment, |d| d.id.to_string());
        let bd_lc = self.backdrop.trim().to_ascii_lowercase();
        let backdrop = ZBROWSER_HOME_BACKDROPS
            .iter()
            .find(|d| d.id == bd_lc)
            .map_or_else(default_home_backdrop, |d| d.id.to_string());
        let greeting_text: String = self
            .greeting_text
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(ZBROWSER_HOME_GREETING_MAX_LEN)
            .collect();
        let raw_wp = self.wallpaper_url.trim();
        let wp_safe = !raw_wp.is_empty()
            && raw_wp.len() <= ZBROWSER_HOME_WALLPAPER_MAX_LEN
            && !raw_wp.chars().any(|c| matches!(c, '\r' | '\n' | '"' | '\'' | '(' | ')' | '<' | '>'))
            && (raw_wp.starts_with("https://")
                || raw_wp.starts_with("http://")
                || raw_wp.starts_with("data:image/png;base64,")
                || raw_wp.starts_with("data:image/jpeg;base64,")
                || raw_wp.starts_with("data:image/webp;base64,"));
        Self {
            show_clock: self.show_clock,
            clock_24h: self.clock_24h,
            show_date: self.show_date,
            greeting_text,
            show_search_bar: self.show_search_bar,
            show_shortcuts: self.show_shortcuts,
            shortcut_columns: cols,
            shortcut_style,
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

fn default_home_shortcut_columns() -> u8 {
    6
}
fn default_home_shortcut_style() -> String {
    "tiles".to_string()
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
    /// Active UI typography preset ID (`apple_sf`, `samsung_one`, `google_sans`, `openmono`, ...).
    #[serde(default = "default_browser_font_preset")]
    pub font_preset: String,
    /// Active vector icon pack ID (`lucide_animated`, `hugeicons_animated`, `rune_duotone`, `bigbull`, `openmono`, ...).
    #[serde(default = "default_browser_icon_pack")]
    pub icon_pack: String,
    /// Start page (`zenko://home`) layout, clock, shortcuts, and backdrop customization.
    #[serde(default)]
    pub home: HomePageConfig,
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
            lazy_session_restore: true,
            memory_saver_mode: default_memory_saver_mode(),
            bfcache_enabled: true,
            hover_preconnect: true,
            theme_preset: default_browser_theme_preset(),
            color_mode: default_browser_color_mode(),
            shell_layout: default_browser_shell_layout(),
            font_preset: default_browser_font_preset(),
            icon_pack: default_browser_icon_pack(),
            home: HomePageConfig::default(),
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
        bcfg.home.shortcut_columns = 8;
        bcfg.home.shortcut_style = "compact".into();
        bcfg.home.backdrop = "grid".into();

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
        assert_eq!(loaded.browser.home.shortcut_columns, 8);
        assert_eq!(loaded.browser.home.shortcut_style, "compact");
        assert_eq!(loaded.browser.home.backdrop, "grid");
        assert_eq!(loaded.browser_theme.accent, "#3b82f6");
        assert_eq!(loaded.browser_theme.chrome_style, "compact");

        let bad_home = HomePageConfig {
            shortcut_columns: 99,
            shortcut_style: "invalid".into(),
            alignment: "sideways".into(),
            backdrop: "neon".into(),
            wallpaper_url: "javascript:alert(1)".into(),
            wallpaper_dim: 250,
            ..HomePageConfig::default()
        }
        .sanitized();
        assert_eq!(bad_home.shortcut_columns, 6);
        assert_eq!(bad_home.shortcut_style, "tiles");
        assert_eq!(bad_home.alignment, "center");
        assert_eq!(bad_home.backdrop, "flat");
        assert!(bad_home.wallpaper_url.is_empty());
        assert_eq!(bad_home.wallpaper_dim, 90);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
