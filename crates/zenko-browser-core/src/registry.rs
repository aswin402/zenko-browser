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

pub const ZBROWSER_ADBLOCK_LEVELS: &[BrowserMenuPositionDescriptor] = &[
    BrowserMenuPositionDescriptor { id: "standard", label: "Standard (Recommended)" },
    BrowserMenuPositionDescriptor { id: "aggressive", label: "Aggressive (Strict Trackers)" },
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

/// Declarative typography preset descriptor shared across GTK3 chrome and `zenko://` pages.
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct BrowserFontPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub brand: &'static str,
    pub category: &'static str,
    pub css_stack: &'static str,
    pub display_stack: &'static str,
    pub mono_stack: &'static str,
    pub gtk_family: &'static str,
    pub letter_spacing: &'static str,
    pub note: &'static str,
}

pub const ZBROWSER_FONT_PRESETS: &[BrowserFontPreset] = &[
    BrowserFontPreset {
        id: "apple_sf",
        label: "Apple SF Pro",
        brand: "Apple",
        category: "company",
        css_stack: "-apple-system, BlinkMacSystemFont, \"SF Pro Text\", \"SF Pro Display\", \"Plus Jakarta Sans\", \"Helvetica Neue\", system-ui, sans-serif",
        display_stack: "-apple-system, BlinkMacSystemFont, \"SF Pro Display\", \"Plus Jakarta Sans\", \"Helvetica Neue\", system-ui, sans-serif",
        mono_stack: "\"SF Mono\", \"OpenMono Nerd\", \"JetBrains Mono\", ui-monospace, monospace",
        gtk_family: "\"SF Pro Text\", \"Plus Jakarta Sans\", \"Noto Sans\", sans-serif",
        letter_spacing: "-0.012em",
        note: "Clean Cupertino human-interface clarity",
    },
    BrowserFontPreset {
        id: "samsung_one",
        label: "Samsung One UI",
        brand: "Samsung",
        category: "company",
        css_stack: "\"One UI Sans\", \"SamsungOne\", \"Samsung Sans\", \"Outfit\", \"Outfit Thin\", \"Noto Sans\", sans-serif",
        display_stack: "\"One UI Sans\", \"SamsungOne\", \"Outfit\", \"Outfit Thin\", \"Noto Sans\", sans-serif",
        mono_stack: "\"JetBrains Mono\", \"OpenMono Nerd\", ui-monospace, monospace",
        gtk_family: "\"One UI Sans\", \"SamsungOne\", \"Outfit Thin\", \"Noto Sans\", sans-serif",
        letter_spacing: "0em",
        note: "Soft rounded flagship Korean readability",
    },
    BrowserFontPreset {
        id: "google_sans",
        label: "Google Sans",
        brand: "Google",
        category: "company",
        css_stack: "\"Google Sans\", \"Product Sans\", \"Plus Jakarta Sans\", \"DM Sans\", \"DM Sans 9pt\", \"Noto Sans\", sans-serif",
        display_stack: "\"Google Sans Display\", \"Google Sans\", \"Plus Jakarta Sans\", \"Noto Sans\", sans-serif",
        mono_stack: "\"Roboto Mono\", \"JetBrains Mono\", ui-monospace, monospace",
        gtk_family: "\"Google Sans\", \"Plus Jakarta Sans\", \"DM Sans 9pt\", sans-serif",
        letter_spacing: "-0.008em",
        note: "Friendly geometric Material precision",
    },
    BrowserFontPreset {
        id: "microsoft_fluent",
        label: "Segoe Fluent",
        brand: "Microsoft",
        category: "company",
        css_stack: "\"Segoe UI Variable\", \"Segoe UI\", \"Manrope\", \"Manrope ExtraLight\", \"Ubuntu Sans\", \"Noto Sans\", sans-serif",
        display_stack: "\"Segoe UI Variable Display\", \"Segoe UI\", \"Manrope\", \"Manrope ExtraLight\", \"Ubuntu Sans\", sans-serif",
        mono_stack: "\"Cascadia Code\", \"JetBrains Mono\", ui-monospace, monospace",
        gtk_family: "\"Segoe UI Variable\", \"Manrope ExtraLight\", \"Ubuntu Sans\", sans-serif",
        letter_spacing: "-0.006em",
        note: "Balanced Fluent variable workstation UI",
    },
    BrowserFontPreset {
        id: "vercel_geist",
        label: "Geist / Inter",
        brand: "Vercel & Linear",
        category: "modern",
        css_stack: "\"Geist\", \"Inter\", \"DM Sans\", \"DM Sans 9pt\", \"Plus Jakarta Sans\", system-ui, sans-serif",
        display_stack: "\"Geist\", \"Inter\", \"DM Sans\", \"DM Sans 9pt\", system-ui, sans-serif",
        mono_stack: "\"Geist Mono\", \"OpenMono Nerd\", \"JetBrains Mono\", ui-monospace, monospace",
        gtk_family: "\"Geist\", \"Inter\", \"DM Sans 9pt\", sans-serif",
        letter_spacing: "-0.015em",
        note: "Tight engineered modern product sans",
    },
    BrowserFontPreset {
        id: "swiss_grotesk",
        label: "Swiss Grotesk",
        brand: "Stripe & Braun",
        category: "modern",
        css_stack: "\"Neue Haas Grotesk\", \"Helvetica Neue\", \"Space Grotesk\", \"Space Grotesk Light\", \"TeX Gyre Heros\", sans-serif",
        display_stack: "\"Neue Haas Grotesk\", \"Space Grotesk\", \"Space Grotesk Light\", \"TeX Gyre Heros\", sans-serif",
        mono_stack: "\"Space Mono\", \"OpenMono Nerd\", ui-monospace, monospace",
        gtk_family: "\"Neue Haas Grotesk\", \"Space Grotesk Light\", \"TeX Gyre Heros\", sans-serif",
        letter_spacing: "-0.014em",
        note: "Architectural Swiss neo-grotesk precision",
    },
    BrowserFontPreset {
        id: "sora_neo",
        label: "Sora Neo",
        brand: "Modern Tech",
        category: "modern",
        css_stack: "\"Sora\", \"Plus Jakarta Sans\", \"DM Sans 9pt\", sans-serif",
        display_stack: "\"Sora\", \"Plus Jakarta Sans\", sans-serif",
        mono_stack: "\"OpenMono Nerd\", \"JetBrains Mono\", ui-monospace, monospace",
        gtk_family: "\"Sora\", \"Plus Jakarta Sans\", sans-serif",
        letter_spacing: "-0.01em",
        note: "Crisp low-contrast modern tech geometry",
    },
    BrowserFontPreset {
        id: "poppins_studio",
        label: "Poppins Studio",
        brand: "Geometric",
        category: "modern",
        css_stack: "\"Poppins\", \"Outfit\", \"Outfit Thin\", \"Noto Sans\", sans-serif",
        display_stack: "\"Poppins\", \"Outfit\", \"Outfit Thin\", sans-serif",
        mono_stack: "\"Fira Code Light\", \"JetBrains Mono\", ui-monospace, monospace",
        gtk_family: "\"Poppins\", \"Outfit Thin\", sans-serif",
        letter_spacing: "-0.005em",
        note: "Pure circular studio geometric sans",
    },
    BrowserFontPreset {
        id: "luxury_editorial",
        label: "Instrument Luxury",
        brand: "Luxury Editorial",
        category: "luxury",
        css_stack: "\"Lato\", \"DM Sans\", \"DM Sans 9pt\", \"Noto Sans\", sans-serif",
        display_stack: "\"Instrument Serif\", \"Playfair Display\", \"Fraunces\", Georgia, serif",
        mono_stack: "\"IBM Plex Mono\", \"OpenMono Nerd\", ui-monospace, monospace",
        gtk_family: "\"Lato\", \"DM Sans 9pt\", sans-serif",
        letter_spacing: "0.004em",
        note: "Tall Instrument Serif headings with calm Lato UI",
    },
    BrowserFontPreset {
        id: "vogue_playfair",
        label: "Playfair Maison",
        brand: "Haute Luxury",
        category: "luxury",
        css_stack: "\"Montserrat\", \"Montserrat Thin\", \"Lato\", \"Noto Sans\", sans-serif",
        display_stack: "\"Playfair Display\", \"Instrument Serif\", Georgia, serif",
        mono_stack: "\"IBM Plex Mono\", ui-monospace, monospace",
        gtk_family: "\"Montserrat Thin\", \"Lato\", sans-serif",
        letter_spacing: "0.005em",
        note: "High-contrast Parisian display serif pairing",
    },
    BrowserFontPreset {
        id: "fraunces_atelier",
        label: "Fraunces Atelier",
        brand: "Editorial Soft",
        category: "luxury",
        css_stack: "\"DM Sans\", \"DM Sans 9pt\", \"Lato\", \"Noto Sans\", sans-serif",
        display_stack: "\"Fraunces\", \"Instrument Serif\", Georgia, serif",
        mono_stack: "\"IBM Plex Mono\", \"OpenMono Nerd\", ui-monospace, monospace",
        gtk_family: "\"DM Sans 9pt\", \"Lato\", sans-serif",
        letter_spacing: "-0.004em",
        note: "Warm bespoke soft-serif titles and crisp UI",
    },
    BrowserFontPreset {
        id: "openmono",
        label: "OpenMono",
        brand: "Anomaly · openmono",
        category: "mono",
        css_stack: "\"OpenMono Nerd\", \"OpenMono\", \"Iosevka\", \"JetBrains Mono\", ui-monospace, monospace",
        display_stack: "\"OpenMono Nerd\", \"OpenMono\", \"Iosevka\", \"JetBrains Mono\", ui-monospace, monospace",
        mono_stack: "\"OpenMono Nerd\", \"OpenMono\", \"Iosevka\", ui-monospace, monospace",
        gtk_family: "\"OpenMono Nerd\", \"OpenMono\", \"JetBrains Mono\", monospace",
        letter_spacing: "-0.01em",
        note: "github.com/anomalyco/openmono single-cell mono",
    },
    BrowserFontPreset {
        id: "jetbrains_mono",
        label: "JetBrains Mono",
        brand: "JetBrains",
        category: "mono",
        css_stack: "\"JetBrains Mono\", \"OpenMono Nerd\", \"Fira Code Light\", ui-monospace, monospace",
        display_stack: "\"JetBrains Mono\", \"OpenMono Nerd\", ui-monospace, monospace",
        mono_stack: "\"JetBrains Mono\", \"OpenMono Nerd\", ui-monospace, monospace",
        gtk_family: "\"JetBrains Mono\", \"OpenMono Nerd\", monospace",
        letter_spacing: "-0.015em",
        note: "Tall x-height precision developer monospace",
    },
    BrowserFontPreset {
        id: "ibm_plex",
        label: "IBM Plex Mono",
        brand: "IBM Carbon",
        category: "mono",
        css_stack: "\"IBM Plex Mono\", \"IBM Plex Sans\", \"JetBrains Mono\", ui-monospace, monospace",
        display_stack: "\"IBM Plex Mono\", \"IBM Plex Sans\", ui-monospace, monospace",
        mono_stack: "\"IBM Plex Mono\", ui-monospace, monospace",
        gtk_family: "\"IBM Plex Mono\", \"JetBrains Mono\", monospace",
        letter_spacing: "-0.01em",
        note: "Engineered IBM Carbon architectural mono",
    },
];

pub fn find_font_preset(id: &str) -> &'static BrowserFontPreset {
    let needle = id.trim().to_ascii_lowercase();
    ZBROWSER_FONT_PRESETS
        .iter()
        .find(|p| p.id == needle)
        .unwrap_or(&ZBROWSER_FONT_PRESETS[0])
}

/// Declarative vector icon pack descriptor shared across native GTK3 chrome and `zenko://` pages.
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct BrowserIconPack {
    pub id: &'static str,
    pub label: &'static str,
    pub source: &'static str,
    pub category: &'static str,
    pub animated: bool,
    pub stroke_width: &'static str,
    pub note: &'static str,
}

pub const ZBROWSER_ICON_PACKS: &[BrowserIconPack] = &[
    BrowserIconPack {
        id: "lucide_animated",
        label: "Lucide Animated",
        source: "lucide-animated.com",
        category: "animated",
        animated: true,
        stroke_width: "1.75",
        note: "Crisp 24px geometric strokes with spring hover motion",
    },
    BrowserIconPack {
        id: "hugeicons_animated",
        label: "Hugeicons Animated",
        source: "hugeicons-animated.com",
        category: "animated",
        animated: true,
        stroke_width: "1.8",
        note: "Soft rounded modern strokes with fluid micro-interactions",
    },
    BrowserIconPack {
        id: "rune_duotone",
        label: "Rune Icons Duotone",
        source: "github.com/Runeicons/runeicons",
        category: "modern",
        animated: false,
        stroke_width: "1.7",
        note: "Uniform-grid Rune geometry with subtle tonal fills",
    },
    BrowserIconPack {
        id: "rune_outline",
        label: "Rune Icons Outline",
        source: "github.com/Runeicons/runeicons",
        category: "minimal",
        animated: false,
        stroke_width: "1.75",
        note: "Clean balanced Rune outline system",
    },
    BrowserIconPack {
        id: "bigbull",
        label: "BigBull UI",
        source: "ui.bigbullapp.com/icons",
        category: "modern",
        animated: false,
        stroke_width: "1.85",
        note: "Sharp ticket-stub industrial developer utility icons",
    },
    BrowserIconPack {
        id: "openmono",
        label: "OpenMono Glyph",
        source: "github.com/anomalyco/openmono",
        category: "minimal",
        animated: false,
        stroke_width: "1.6",
        note: "Single-cell technical monospace symbol geometry",
    },
    BrowserIconPack {
        id: "apple_sf",
        label: "Apple SF Symbols",
        source: "Apple Human Interface",
        category: "company",
        animated: false,
        stroke_width: "1.95",
        note: "Medium-weight rounded Cupertino precision",
    },
    BrowserIconPack {
        id: "samsung_oneui",
        label: "Samsung One UI",
        source: "Samsung One UI",
        category: "company",
        animated: false,
        stroke_width: "1.85",
        note: "Friendly continuous-squircle flagship icons",
    },
    BrowserIconPack {
        id: "luxury_hairline",
        label: "Luxury Hairline",
        source: "Minimal Atelier",
        category: "luxury",
        animated: false,
        stroke_width: "1.2",
        note: "Ultra-thin editorial hairline strokes",
    },
    BrowserIconPack {
        id: "phosphor_duotone",
        label: "Phosphor Duotone",
        source: "phosphoricons.com",
        category: "famous",
        animated: false,
        stroke_width: "1.65",
        note: "Iconic geometric strokes paired with soft duotone depth",
    },
];

pub fn find_icon_pack(id: &str) -> &'static BrowserIconPack {
    let needle = id.trim().to_ascii_lowercase();
    ZBROWSER_ICON_PACKS
        .iter()
        .find(|p| p.id == needle)
        .unwrap_or(&ZBROWSER_ICON_PACKS[0])
}

/// Declarative Memory Saver & WebKit RAM pressure preset (inspired by Helium/Brave/Zen).
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct MemorySaverPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub note: &'static str,
    /// Idle seconds before background non-audio tabs are hibernated (`0` disables auto-sleep).
    pub idle_hibernate_secs: u64,
    /// Minimum open tabs before automatic background hibernation engages.
    pub idle_min_tabs: usize,
    /// Target per-process `WebKitMemoryPressureSettings` ceiling in MiB for desktop GUI mode.
    pub webkit_ram_limit_mb: u32,
    /// Conservative WebKit GC/cache purge threshold (`0.0..1.0`).
    pub conservative_threshold: f64,
    /// Strict WebKit GC/cache purge threshold (`> conservative_threshold`).
    pub strict_threshold: f64,
    /// Runaway-tab OOM kill threshold multiplier (`0.0` disables; `> 1.0` terminates only the leaking tab).
    pub kill_threshold: f64,
    /// WebKit memory pressure poll cadence in seconds.
    pub poll_secs: f64,
    /// Whether desktop GUI Back/Forward Cache (BFCache) is enabled under this preset.
    pub enable_bfcache: bool,
}

pub const ZBROWSER_MEMORY_SAVER_PRESETS: &[MemorySaverPreset] = &[
    MemorySaverPreset {
        id: "balanced",
        label: "Balanced (Recommended)",
        note: "Sleeps idle background tabs after 10 min (>2 tabs), 1 GB WebKit pressure cap, 2 GB runaway-tab guard, instant BFCache",
        idle_hibernate_secs: 600,
        idle_min_tabs: 2,
        webkit_ram_limit_mb: 1024,
        conservative_threshold: 0.72,
        strict_threshold: 0.88,
        kill_threshold: 2.0,
        poll_secs: 8.0,
        enable_bfcache: true,
    },
    MemorySaverPreset {
        id: "maximum",
        label: "Maximum RAM Saver",
        note: "Sleeps idle background tabs after 3 min (>1 tab), tight 512 MB cap, 900 MB runaway-tab guard, minimal cache",
        idle_hibernate_secs: 180,
        idle_min_tabs: 1,
        webkit_ram_limit_mb: 512,
        conservative_threshold: 0.60,
        strict_threshold: 0.80,
        kill_threshold: 1.75,
        poll_secs: 4.0,
        enable_bfcache: false,
    },
    MemorySaverPreset {
        id: "off",
        label: "Off (Manual Sleep Only)",
        note: "Never auto-hibernates background tabs; generous 2.5 GB cap and full BFCache",
        idle_hibernate_secs: 0,
        idle_min_tabs: usize::MAX,
        webkit_ram_limit_mb: 2560,
        conservative_threshold: 0.82,
        strict_threshold: 0.94,
        kill_threshold: 0.0,
        poll_secs: 15.0,
        enable_bfcache: true,
    },
];

pub fn find_memory_saver_preset(id: &str) -> &'static MemorySaverPreset {
    let needle = id.trim().to_ascii_lowercase();
    ZBROWSER_MEMORY_SAVER_PRESETS
        .iter()
        .find(|p| p.id == needle)
        .unwrap_or(&ZBROWSER_MEMORY_SAVER_PRESETS[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_saver_presets_satisfy_webkit_pressure_invariants() {
        for preset in ZBROWSER_MEMORY_SAVER_PRESETS {
            assert!(preset.webkit_ram_limit_mb >= 256);
            assert!(preset.conservative_threshold > 0.0 && preset.conservative_threshold < 1.0);
            assert!(preset.strict_threshold > preset.conservative_threshold);
            assert!(preset.strict_threshold < 1.0);
            assert!(preset.kill_threshold == 0.0 || preset.kill_threshold > preset.strict_threshold);
            assert!(preset.poll_secs >= 1.0);
        }
        assert_eq!(find_memory_saver_preset("balanced").id, "balanced");
        assert_eq!(find_memory_saver_preset("maximum").id, "maximum");
        assert_eq!(find_memory_saver_preset("off").id, "off");
        assert_eq!(find_memory_saver_preset("unknown").id, "balanced");
    }
}
