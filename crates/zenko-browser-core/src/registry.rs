//! Declarative browser registries: device presets, engines, beam styles, cursor packs,
//! chrome styles, and window controls (zero hardcoding).

/// Declarative device emulation preset descriptor for `zbrowser(action="emulate")`.
#[derive(Debug, Clone, Copy)]
pub struct BrowserDevicePreset {
    pub id: &'static str,
    pub label: &'static str,
    pub width: u32,
    pub height: u32,
    pub device_scale_factor: f64,
    pub mobile: bool,
}

pub const ZBROWSER_DEVICE_PRESETS: &[BrowserDevicePreset] = &[
    BrowserDevicePreset {
        id: "desktop",
        label: "Desktop 1440x900",
        width: 1440,
        height: 900,
        device_scale_factor: 1.0,
        mobile: false,
    },
    BrowserDevicePreset {
        id: "laptop",
        label: "Laptop 1280x800",
        width: 1280,
        height: 800,
        device_scale_factor: 1.0,
        mobile: false,
    },
    BrowserDevicePreset {
        id: "tablet",
        label: "Tablet 768x1024",
        width: 768,
        height: 1024,
        device_scale_factor: 2.0,
        mobile: true,
    },
    BrowserDevicePreset {
        id: "mobile",
        label: "Mobile 390x844",
        width: 390,
        height: 844,
        device_scale_factor: 3.0,
        mobile: true,
    },
    BrowserDevicePreset {
        id: "iphone",
        label: "iPhone 14 390x844",
        width: 390,
        height: 844,
        device_scale_factor: 3.0,
        mobile: true,
    },
    BrowserDevicePreset {
        id: "pixel",
        label: "Pixel 7 412x915",
        width: 412,
        height: 915,
        device_scale_factor: 2.625,
        mobile: true,
    },
];

pub fn find_device_preset(raw: &str) -> Option<&'static BrowserDevicePreset> {
    let needle = raw.trim().to_ascii_lowercase();
    ZBROWSER_DEVICE_PRESETS.iter().find(|p| p.id == needle)
}

/// Declarative browser/engine descriptor for Settings UI & automatic priority resolution.
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct BrowserEngineDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub supports_gui: bool,
    pub supports_headless: bool,
    pub description: &'static str,
}

pub const ZBROWSER_ENGINE_DESCRIPTORS: &[BrowserEngineDescriptor] = &[
    BrowserEngineDescriptor {
        id: "webkit",
        label: "Zenko Browser (Native WebKit2GTK)",
        category: "primary",
        supports_gui: true,
        supports_headless: true,
        description: "Zenko's own ultra-light native browser with GTK3 Take-Over header bar and RAM diet.",
    },
    BrowserEngineDescriptor {
        id: "firefox",
        label: "Firefox / LibreWolf / Zen (WebDriver BiDi)",
        category: "secondary",
        supports_gui: true,
        supports_headless: true,
        description: "Native pure-Rust W3C WebDriver BiDi controller for Firefox-family browsers.",
    },
    BrowserEngineDescriptor {
        id: "helium",
        label: "Helium Browser (CDP)",
        category: "user_choice",
        supports_gui: true,
        supports_headless: true,
        description: "Privacy-first Helium Chromium browser controlled over native Rust CDP.",
    },
    BrowserEngineDescriptor {
        id: "safari",
        label: "Safari (macOS WebKit)",
        category: "user_choice",
        supports_gui: true,
        supports_headless: false,
        description: "Apple Safari detection on macOS (gracefully skipped on Linux/Windows).",
    },
    BrowserEngineDescriptor {
        id: "brave",
        label: "Brave Browser (CDP)",
        category: "user_choice",
        supports_gui: true,
        supports_headless: true,
        description: "Brave browser controlled over native Rust CDP.",
    },
    BrowserEngineDescriptor {
        id: "vivaldi",
        label: "Vivaldi Browser (CDP)",
        category: "user_choice",
        supports_gui: true,
        supports_headless: true,
        description: "Vivaldi browser controlled over native Rust CDP.",
    },
    BrowserEngineDescriptor {
        id: "edge",
        label: "Microsoft Edge (CDP)",
        category: "user_choice",
        supports_gui: true,
        supports_headless: true,
        description: "Microsoft Edge controlled over native Rust CDP.",
    },
    BrowserEngineDescriptor {
        id: "cdp",
        label: "Chrome / Chromium (CDP)",
        category: "fallback",
        supports_gui: true,
        supports_headless: true,
        description: "Full Chrome/Chromium or Playwright Chromium over native Rust CDP.",
    },
    BrowserEngineDescriptor {
        id: "moli",
        label: "Moli (Headless Rust)",
        category: "headless_fast",
        supports_gui: false,
        supports_headless: true,
        description: "Optional structure-first Rust headless CDP engine.",
    },
    BrowserEngineDescriptor {
        id: "obscura",
        label: "Obscura (Headless Rust V8)",
        category: "headless_fast",
        supports_gui: false,
        supports_headless: true,
        description: "Optional lightweight Rust V8 headless CDP engine.",
    },
    BrowserEngineDescriptor {
        id: "lightpanda",
        label: "Lightpanda (Headless Zero-Paint)",
        category: "headless_fast",
        supports_gui: false,
        supports_headless: true,
        description: "Optional zero-paint Zig headless CDP engine.",
    },
];

/// Declarative Border Beam animation styles (Libraries.dev `border-beam` + Zenko styles).
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct BrowserBeamStyleDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub family: &'static str,
    pub description: &'static str,
}

pub const ZBROWSER_BEAM_STYLES: &[BrowserBeamStyleDescriptor] = &[
    BrowserBeamStyleDescriptor {
        id: "md",
        label: "Beam Full (md)",
        family: "rotate",
        description: "Libraries.dev full-border traveling glow with soft inner aura.",
    },
    BrowserBeamStyleDescriptor {
        id: "aura",
        label: "Ambient Aura",
        family: "aura",
        description: "Dreamy multi-edge living glow radiating softly around the entire viewport.",
    },
    BrowserBeamStyleDescriptor {
        id: "sm",
        label: "Beam Compact (sm)",
        family: "rotate",
        description: "Tighter crisp traveling edge beam with refined bloom.",
    },
    BrowserBeamStyleDescriptor {
        id: "line",
        label: "Bottom Line (line)",
        family: "rotate",
        description: "Minimal bottom-edge traveling beam with breathing accent spike.",
    },
    BrowserBeamStyleDescriptor {
        id: "pulse-inner",
        label: "Pulse Inner",
        family: "pulse",
        description: "Contained breathing border glow hugging inside the viewport edge.",
    },
    BrowserBeamStyleDescriptor {
        id: "pulse-outside",
        label: "Pulse Outside",
        family: "pulse",
        description: "Radiant outward breathing halo around the active frame.",
    },
    BrowserBeamStyleDescriptor {
        id: "orbit",
        label: "Conic Orbit",
        family: "rotate",
        description: "Smooth high-precision conic spotlight orbiting the viewport frame.",
    },
    BrowserBeamStyleDescriptor {
        id: "corners",
        label: "Precision Corners",
        family: "minimal",
        description: "Minimal glowing corner brackets framing the active agent viewport.",
    },
    BrowserBeamStyleDescriptor {
        id: "none",
        label: "None (Off)",
        family: "none",
        description: "Disable the border beam effect while keeping cursor or menu optional.",
    },
];

/// Declarative Border Beam color variants (Libraries.dev palettes + Zenko active theme accent).
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct BrowserBeamColorDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub swatch: &'static str,
}

pub const ZBROWSER_BEAM_COLORS: &[BrowserBeamColorDescriptor] = &[
    BrowserBeamColorDescriptor { id: "theme_accent", label: "Theme Accent (60/30/10)", swatch: "#ea5829" },
    BrowserBeamColorDescriptor { id: "colorful", label: "Colorful Spectrum", swatch: "#ff3264" },
    BrowserBeamColorDescriptor { id: "mono", label: "Monochrome", swatch: "#a1a1aa" },
    BrowserBeamColorDescriptor { id: "ocean", label: "Ocean Blue", swatch: "#3c78ff" },
    BrowserBeamColorDescriptor { id: "sunset", label: "Sunset Warm", swatch: "#ff5032" },
    BrowserBeamColorDescriptor { id: "forest", label: "Forest Emerald", swatch: "#2ea05a" },
    BrowserBeamColorDescriptor { id: "candy", label: "Candy Magenta", swatch: "#f046aa" },
    BrowserBeamColorDescriptor { id: "ice", label: "Ice Cyan", swatch: "#5ac8f0" },
    BrowserBeamColorDescriptor { id: "gold", label: "Gold Amber", swatch: "#f0be3c" },
];

/// Declarative Bibata Cursor (`ful1e5/Bibata_Cursor`) styles for the live agent pointer.
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct BrowserCursorStyleDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub shape: &'static str,
    pub body: &'static str,
    pub outline: &'static str,
    pub accent: &'static str,
}

pub const ZBROWSER_CURSOR_STYLES: &[BrowserCursorStyleDescriptor] = &[
    BrowserCursorStyleDescriptor {
        id: "bibata_modern_classic",
        label: "Bibata Modern Classic",
        shape: "modern",
        body: "#000000",
        outline: "#ffffff",
        accent: "#000000",
    },
    BrowserCursorStyleDescriptor {
        id: "bibata_modern_ice",
        label: "Bibata Modern Ice",
        shape: "modern",
        body: "#ffffff",
        outline: "#000000",
        accent: "#ffffff",
    },
    BrowserCursorStyleDescriptor {
        id: "bibata_modern_amber",
        label: "Bibata Modern Amber",
        shape: "modern",
        body: "#ff8300",
        outline: "#ffffff",
        accent: "#001524",
    },
    BrowserCursorStyleDescriptor {
        id: "bibata_zenko",
        label: "Bibata Modern Zenko",
        shape: "modern",
        body: "theme_accent",
        outline: "#ffffff",
        accent: "#0a0a0b",
    },
    BrowserCursorStyleDescriptor {
        id: "bibata_original_classic",
        label: "Bibata Original Classic",
        shape: "original",
        body: "#000000",
        outline: "#ffffff",
        accent: "#000000",
    },
    BrowserCursorStyleDescriptor {
        id: "bibata_original_ice",
        label: "Bibata Original Ice",
        shape: "original",
        body: "#ffffff",
        outline: "#000000",
        accent: "#ffffff",
    },
    BrowserCursorStyleDescriptor {
        id: "bibata_original_amber",
        label: "Bibata Original Amber",
        shape: "original",
        body: "#ff8300",
        outline: "#ffffff",
        accent: "#001524",
    },
];

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct BrowserMenuPositionDescriptor {
    pub id: &'static str,
    pub label: &'static str,
}

pub const ZBROWSER_MENU_POSITIONS: &[BrowserMenuPositionDescriptor] = &[
    BrowserMenuPositionDescriptor { id: "bottom-center", label: "Bottom Center" },
    BrowserMenuPositionDescriptor { id: "bottom-right", label: "Bottom Right" },
    BrowserMenuPositionDescriptor { id: "top-right", label: "Top Right" },
    BrowserMenuPositionDescriptor { id: "bottom-left", label: "Bottom Left" },
];

pub const ZBROWSER_CHROME_STYLES: &[BrowserMenuPositionDescriptor] = &[
    BrowserMenuPositionDescriptor { id: "minimal", label: "Minimal Bar" },
    BrowserMenuPositionDescriptor { id: "compact", label: "Compact Slim" },
    BrowserMenuPositionDescriptor { id: "stealth", label: "Stealth Borderless" },
];

pub const ZBROWSER_WINDOW_CONTROL_STYLES: &[BrowserMenuPositionDescriptor] = &[
    BrowserMenuPositionDescriptor { id: "minimal_glyphs", label: "Minimal Glyphs" },
    BrowserMenuPositionDescriptor { id: "macos_dots", label: "Monochrome Dots" },
    BrowserMenuPositionDescriptor { id: "pill_icons", label: "Surface Pills" },
];

/// Declarative 60/30/10 theme preset descriptor shared between `zenko://settings` and GTK chrome.
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct BrowserThemePreset {
    pub id: &'static str,
    pub label: &'static str,
    pub mode: &'static str,
    pub bg: &'static str,
    pub surface: &'static str,
    pub border: &'static str,
    pub text: &'static str,
    pub muted: &'static str,
    pub accent: &'static str,
}

pub const ZBROWSER_THEME_PRESETS: &[BrowserThemePreset] = &[
    BrowserThemePreset {
        id: "obsidian_vermilion",
        label: "Obsidian Vermilion",
        mode: "dark",
        bg: "#0a0a0b",
        surface: "#141417",
        border: "#26262b",
        text: "#f5f5f6",
        muted: "#a1a1aa",
        accent: "#ea5829",
    },
    BrowserThemePreset {
        id: "midnight_cobalt",
        label: "Midnight Cobalt",
        mode: "dark",
        bg: "#0b0d12",
        surface: "#141822",
        border: "#252c3d",
        text: "#f1f5f9",
        muted: "#94a3b8",
        accent: "#3b82f6",
    },
    BrowserThemePreset {
        id: "forest_slate",
        label: "Forest Slate",
        mode: "dark",
        bg: "#090e0b",
        surface: "#111a15",
        border: "#223028",
        text: "#eff7f2",
        muted: "#9ab0a3",
        accent: "#22c55e",
    },
    BrowserThemePreset {
        id: "graphite_amber",
        label: "Graphite Amber",
        mode: "dark",
        bg: "#0c0b0a",
        surface: "#171513",
        border: "#2b2723",
        text: "#faf6f0",
        muted: "#a8a095",
        accent: "#f59e0b",
    },
    BrowserThemePreset {
        id: "warm_paper",
        label: "Warm Paper Light",
        mode: "light",
        bg: "#f7f6f2",
        surface: "#eeece6",
        border: "#d9d5cb",
        text: "#18181b",
        muted: "#64646d",
        accent: "#d94e20",
    },
];

pub fn find_theme_preset(id: &str) -> Option<&'static BrowserThemePreset> {
    let needle = id.trim().to_ascii_lowercase();
    ZBROWSER_THEME_PRESETS.iter().find(|p| p.id == needle)
}
