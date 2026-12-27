//! Pure-Rust, zero-regex **Zenko Web Studio & Page Intelligence** engine shared by both
//! human desktop features (Hover Inspector/Font Finder, True Pixel Eyedropper, DevTools Studio
//! tabs, Image Reverse Search, Native Proxy) and AI Agent `BrowserManager` / sidecar RPCs.
//!
//! Zero idle memory footprint: all DOM probes execute strictly on demand when requested.

use crate::constants::{
    ZBROWSER_ALLOWED_PROXY_SCHEMES, ZBROWSER_FULLPAGE_AUTOSCROLL_MAX_HEIGHT_PX,
    ZBROWSER_FULLPAGE_AUTOSCROLL_MAX_STEPS, ZBROWSER_FULLPAGE_AUTOSCROLL_STEP_DELAY_MS,
    ZBROWSER_SEO_DESC_MAX, ZBROWSER_SEO_DESC_MIN, ZBROWSER_SEO_TITLE_MAX, ZBROWSER_SEO_TITLE_MIN,
    ZBROWSER_WEB_STUDIO_MAX_ASSETS, ZBROWSER_WEB_STUDIO_MAX_CSS_VARS,
    ZBROWSER_WEB_STUDIO_MAX_INLINE_SVG_BYTES, ZBROWSER_WEB_STUDIO_MAX_PALETTE_COLORS,
    find_reverse_image_engine,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

// ═════════════════════════════════════════════════════════════════════════════
// 1. PURE-RUST COLOR, CSS COLOR 4 OKLCH & WCAG 2.1 CONTRAST ENGINE
// ═════════════════════════════════════════════════════════════════════════════

/// Exact 8-bit sRGB color triplet with pure-Rust conversions to HEX, RGB, HSL, OKLCH, and WCAG contrast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// Complete multi-format color readout returned by Eyedropper, Palette Extractor, and Typography Inspector.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColorBreakdown {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub hex: String,
    pub rgb: String,
    pub hsl: String,
    pub oklch: String,
    pub luminance: f64,
    pub contrast_on_dark: f64,
    pub contrast_on_light: f64,
}

impl RgbColor {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn to_rgb_string(self) -> String {
        format!("rgb({}, {}, {})", self.r, self.g, self.b)
    }

    /// Returns `(h_deg: 0..360, s_pct: 0..100, l_pct: 0..100)`.
    pub fn to_hsl(self) -> (f64, f64, f64) {
        let r = f64::from(self.r) / 255.0;
        let g = f64::from(self.g) / 255.0;
        let b = f64::from(self.b) / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = (max + min) * 0.5;
        let d = max - min;
        if d <= 1e-9 {
            return (0.0, 0.0, l * 100.0);
        }
        let s = match l > 0.5 {
            true => d / (2.0 - max - min),
            false => d / (max + min),
        };
        let mut h = if (max - r).abs() <= 1e-9 {
            (g - b) / d + if g < b { 6.0 } else { 0.0 }
        } else if (max - g).abs() <= 1e-9 {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        h *= 60.0;
        (h.rem_euclid(360.0), s * 100.0, l * 100.0)
    }

    pub fn to_hsl_string(self) -> String {
        let (h, s, l) = self.to_hsl();
        format!("hsl({:.0} {:.0}% {:.0}%)", h, s, l)
    }

    /// Converts sRGB channel `[0..255]` to IEC 61966-2-1 linear light `[0..1]`.
    fn srgb_to_linear(u: u8) -> f64 {
        let c = f64::from(u) / 255.0;
        match c <= 0.04045 {
            true => c / 12.92,
            false => ((c + 0.055) / 1.055).powf(2.4),
        }
    }

    /// Exact Björn Ottosson sRGB → OKLab → CSS Color 4 OKLCH conversion:
    /// returns `(L_pct: 0..100, C: 0..~0.4, H_deg: 0..360)`.
    pub fn to_oklch(self) -> (f64, f64, f64) {
        let r = Self::srgb_to_linear(self.r);
        let g = Self::srgb_to_linear(self.g);
        let b = Self::srgb_to_linear(self.b);

        let l = 0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b;
        let m = 0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b;
        let s = 0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b;

        let l_ = l.cbrt();
        let m_ = m.cbrt();
        let s_ = s.cbrt();

        let ok_l = 0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_;
        let ok_a = 1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_;
        let ok_b = 0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_;

        let c = (ok_a * ok_a + ok_b * ok_b).sqrt();
        let h = match c < 1e-5 {
            true => 0.0,
            false => ok_b.atan2(ok_a).to_degrees().rem_euclid(360.0),
        };
        ((ok_l * 100.0).clamp(0.0, 100.0), c.max(0.0), h)
    }

    pub fn to_oklch_string(self) -> String {
        let (l, c, h) = self.to_oklch();
        format!("oklch({l:.1}% {c:.3} {h:.1})")
    }

    /// WCAG 2.1 relative luminance (`0.0..=1.0`).
    pub fn relative_luminance(self) -> f64 {
        0.2126 * Self::srgb_to_linear(self.r)
            + 0.7152 * Self::srgb_to_linear(self.g)
            + 0.0722 * Self::srgb_to_linear(self.b)
    }

    /// WCAG 2.1 contrast ratio (`1.0..=21.0`).
    pub fn wcag_contrast_ratio(self, other: Self) -> f64 {
        let l1 = self.relative_luminance();
        let l2 = other.relative_luminance();
        let (hi, lo) = match l1 >= l2 {
            true => (l1, l2),
            false => (l2, l1),
        };
        (hi + 0.05) / (lo + 0.05)
    }

    pub fn breakdown(self) -> ColorBreakdown {
        let lum = self.relative_luminance();
        let dark = self.wcag_contrast_ratio(Self::new(10, 10, 11));
        let light = self.wcag_contrast_ratio(Self::new(255, 255, 255));
        ColorBreakdown {
            r: self.r,
            g: self.g,
            b: self.b,
            hex: self.to_hex(),
            rgb: self.to_rgb_string(),
            hsl: self.to_hsl_string(),
            oklch: self.to_oklch_string(),
            luminance: (lum * 1000.0).round() / 1000.0,
            contrast_on_dark: (dark * 100.0).round() / 100.0,
            contrast_on_light: (light * 100.0).round() / 100.0,
        }
    }
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(10 + (b - b'a')),
        b'A'..=b'F' => Some(10 + (b - b'A')),
        _ => None,
    }
}

fn hex_byte(hi: u8, lo: u8) -> Option<u8> {
    Some((hex_nibble(hi)? << 4) | hex_nibble(lo)?)
}

fn hsl_to_rgb(h_deg: f64, s_unit: f64, l_unit: f64) -> RgbColor {
    let c = (1.0 - (2.0 * l_unit - 1.0).abs()) * s_unit;
    let h = h_deg.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let (r1, g1, b1) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l_unit - c * 0.5;
    RgbColor::new(
        ((r1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((g1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((b1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

/// Deterministic zero-regex CSS color parser (`#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`, `hsl()`, `hsla()`).
/// Returns `None` for transparent (`alpha <= 0.05`) or unsupported color strings.
pub fn parse_css_color(raw: &str) -> Option<RgbColor> {
    let trimmed = raw.trim();
    if let Some(hex) = trimmed.strip_prefix('#') {
        let bytes = hex.as_bytes();
        return match bytes.len() {
            3 => {
                let r = hex_nibble(bytes[0])?;
                let g = hex_nibble(bytes[1])?;
                let b = hex_nibble(bytes[2])?;
                Some(RgbColor::new((r << 4) | r, (g << 4) | g, (b << 4) | b))
            }
            6 => Some(RgbColor::new(
                hex_byte(bytes[0], bytes[1])?,
                hex_byte(bytes[2], bytes[3])?,
                hex_byte(bytes[4], bytes[5])?,
            )),
            8 => {
                let a = hex_byte(bytes[6], bytes[7])?;
                (a > 12).then_some(RgbColor::new(
                    hex_byte(bytes[0], bytes[1])?,
                    hex_byte(bytes[2], bytes[3])?,
                    hex_byte(bytes[4], bytes[5])?,
                ))
            }
            _ => None,
        };
    }

    let low = trimmed.to_ascii_lowercase();
    let (fn_name, inner) = low.split_once('(')?;
    let args_str = inner.strip_suffix(')')?;
    let tokens: Vec<&str> = args_str
        .split(|c: char| c == ',' || c == '/' || c.is_ascii_whitespace())
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.len() < 3 {
        return None;
    }
    if tokens.len() >= 4 {
        let alpha_tok = tokens[3];
        let alpha = match alpha_tok.strip_suffix('%') {
            Some(pct) => pct.parse::<f64>().ok()? / 100.0,
            None => alpha_tok.parse::<f64>().ok()?,
        };
        if !alpha.is_finite() || alpha <= 0.05 {
            return None;
        }
    }
    match fn_name.trim() {
        "rgb" | "rgba" => {
            let parse_chan = |t: &str| -> Option<u8> {
                let v = match t.strip_suffix('%') {
                    Some(pct) => pct.parse::<f64>().ok()? * 2.55,
                    None => t.parse::<f64>().ok()?,
                };
                v.is_finite().then_some(v.clamp(0.0, 255.0).round() as u8)
            };
            Some(RgbColor::new(
                parse_chan(tokens[0])?,
                parse_chan(tokens[1])?,
                parse_chan(tokens[2])?,
            ))
        }
        "hsl" | "hsla" => {
            let h = tokens[0]
                .trim_end_matches("deg")
                .parse::<f64>()
                .ok()?;
            let s = tokens[1].strip_suffix('%')?.parse::<f64>().ok()? / 100.0;
            let l = tokens[2].strip_suffix('%')?.parse::<f64>().ok()? / 100.0;
            if !h.is_finite() || !s.is_finite() || !l.is_finite() {
                return None;
            }
            Some(hsl_to_rgb(h, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0)))
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedColor {
    pub hex: String,
    pub rgb: String,
    pub hsl: String,
    pub oklch: String,
    pub count: usize,
    pub roles: Vec<String>,
    pub contrast_on_dark: f64,
    pub contrast_on_light: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CssVarColor {
    pub name: String,
    pub raw_value: String,
    pub hex: String,
    pub oklch: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PagePaletteReport {
    pub url: String,
    pub total_unique_colors: usize,
    pub colors: Vec<ExtractedColor>,
    pub css_vars: Vec<CssVarColor>,
}

/// Pure-Rust analyzer converting raw DOM palette probe JSON into ranked `HEX/RGB/HSL/OKLCH` swatches.
pub fn analyze_page_palette(raw: &Value) -> PagePaletteReport {
    let url = raw
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let mut counts: HashMap<RgbColor, (usize, BTreeMap<String, usize>)> = HashMap::new();
    if let Some(samples) = raw.get("samples").and_then(Value::as_array) {
        for item in samples {
            let Some(color_str) = item.get("c").and_then(Value::as_str) else {
                continue;
            };
            let Some(rgb) = parse_css_color(color_str) else {
                continue;
            };
            let role = item
                .get("r")
                .and_then(Value::as_str)
                .unwrap_or("surface")
                .to_string();
            let weight = item.get("n").and_then(Value::as_u64).unwrap_or(1).min(5000) as usize;
            let entry = counts.entry(rgb).or_insert_with(|| (0, BTreeMap::new()));
            entry.0 = entry.0.saturating_add(weight);
            *entry.1.entry(role).or_insert(0) += weight;
        }
    }

    let total_unique_colors = counts.len();
    let mut ranked: Vec<(RgbColor, usize, Vec<String>)> = counts
        .into_iter()
        .map(|(rgb, (cnt, roles))| {
            let mut role_pairs: Vec<(String, usize)> = roles.into_iter().collect();
            role_pairs.sort_by(|a, b| b.1.cmp(&a.1));
            let top_roles = role_pairs.into_iter().take(3).map(|(r, _)| r).collect();
            (rgb, cnt, top_roles)
        })
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_hex().cmp(&b.0.to_hex())));

    let colors: Vec<ExtractedColor> = ranked
        .into_iter()
        .take(ZBROWSER_WEB_STUDIO_MAX_PALETTE_COLORS)
        .map(|(rgb, count, roles)| {
            let bd = rgb.breakdown();
            ExtractedColor {
                hex: bd.hex,
                rgb: bd.rgb,
                hsl: bd.hsl,
                oklch: bd.oklch,
                count,
                roles,
                contrast_on_dark: bd.contrast_on_dark,
                contrast_on_light: bd.contrast_on_light,
            }
        })
        .collect();

    let mut css_vars: Vec<CssVarColor> = Vec::new();
    let mut seen_vars: HashSet<String> = HashSet::new();
    if let Some(vars) = raw.get("css_vars").and_then(Value::as_array) {
        for v in vars {
            if css_vars.len() >= ZBROWSER_WEB_STUDIO_MAX_CSS_VARS {
                break;
            }
            let Some(name) = v.get("name").and_then(Value::as_str) else {
                continue;
            };
            let Some(val) = v.get("value").and_then(Value::as_str) else {
                continue;
            };
            if !seen_vars.insert(name.to_string()) {
                continue;
            }
            if let Some(rgb) = parse_css_color(val) {
                css_vars.push(CssVarColor {
                    name: name.to_string(),
                    raw_value: val.trim().to_string(),
                    hex: rgb.to_hex(),
                    oklch: rgb.to_oklch_string(),
                });
            }
        }
    }

    PagePaletteReport {
        url,
        total_unique_colors,
        colors,
        css_vars,
    }
}

/// Pure-Rust enrichment for typography & spacing inspection (replaces Font Finder + Inspeck for AI agents).
pub fn analyze_typography_probe(raw: &Value) -> Value {
    if raw.get("ok").and_then(Value::as_bool) != Some(true) {
        return raw.clone();
    }
    let fg = raw
        .get("color")
        .and_then(Value::as_str)
        .and_then(parse_css_color);
    let bg = raw
        .get("background_color")
        .and_then(Value::as_str)
        .and_then(parse_css_color);
    let contrast = match (fg, bg) {
        (Some(f), Some(b)) => Some((f.wcag_contrast_ratio(b) * 100.0).round() / 100.0),
        _ => None,
    };
    let font_size_px = raw
        .get("font_size")
        .and_then(Value::as_str)
        .and_then(|s| s.trim().strip_suffix("px"))
        .and_then(|n| n.parse::<f64>().ok())
        .unwrap_or(16.0);
    let font_weight_num = raw
        .get("font_weight")
        .and_then(Value::as_str)
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(400);
    let is_large = font_size_px >= 24.0 || (font_size_px >= 18.66 && font_weight_num >= 700);
    let aa_threshold = match is_large {
        true => 3.0,
        false => 4.5,
    };
    let aaa_threshold = match is_large {
        true => 4.5,
        false => 7.0,
    };

    json!({
        "ok": true,
        "tag": raw.get("tag").and_then(Value::as_str).unwrap_or(""),
        "selector": raw.get("selector").and_then(Value::as_str).unwrap_or(""),
        "text_sample": raw.get("text_sample").and_then(Value::as_str).unwrap_or(""),
        "box": raw.get("box").cloned().unwrap_or(Value::Null),
        "spacing": raw.get("spacing").cloned().unwrap_or(Value::Null),
        "typography": {
            "font_family": raw.get("font_family").and_then(Value::as_str).unwrap_or(""),
            "primary_font": raw.get("primary_font").and_then(Value::as_str).unwrap_or(""),
            "font_size": raw.get("font_size").and_then(Value::as_str).unwrap_or(""),
            "font_weight": raw.get("font_weight").and_then(Value::as_str).unwrap_or(""),
            "line_height": raw.get("line_height").and_then(Value::as_str).unwrap_or(""),
            "letter_spacing": raw.get("letter_spacing").and_then(Value::as_str).unwrap_or(""),
            "text_align": raw.get("text_align").and_then(Value::as_str).unwrap_or(""),
            "color": fg.map(RgbColor::breakdown),
            "background": bg.map(RgbColor::breakdown),
            "wcag_contrast": contrast,
            "wcag_aa": contrast.map(|c| c >= aa_threshold),
            "wcag_aaa": contrast.map(|c| c >= aaa_threshold),
        }
    })
}

// ═════════════════════════════════════════════════════════════════════════════
// 2. PURE-RUST ZERO-REGEX WEBSITE TECHNOLOGY STACK DETECTOR
// ═════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TechSignalKind {
    Global,
    ScriptContains,
    LinkContains,
    GeneratorContains,
    MetaNameContains,
    HtmlAttrContains,
    CssHintContains,
    ClassContains,
}

#[derive(Debug, Clone, Copy)]
pub struct TechSignature {
    pub name: &'static str,
    pub category: &'static str,
    pub kind: TechSignalKind,
    pub needle: &'static str,
    pub high_confidence: bool,
}

/// Declarative zero-regex technology signature table (replaces Wappalyzer & Website Technology Detector).
pub const ZBROWSER_TECH_SIGNATURES: &[TechSignature] = &[
    // JS Frameworks & Meta-Frameworks
    TechSignature { name: "Next.js", category: "Meta-Framework", kind: TechSignalKind::Global, needle: "__next_data__", high_confidence: true },
    TechSignature { name: "Next.js", category: "Meta-Framework", kind: TechSignalKind::ScriptContains, needle: "/_next/static/", high_confidence: true },
    TechSignature { name: "Nuxt", category: "Meta-Framework", kind: TechSignalKind::Global, needle: "__nuxt", high_confidence: true },
    TechSignature { name: "Nuxt", category: "Meta-Framework", kind: TechSignalKind::ScriptContains, needle: "/_nuxt/", high_confidence: true },
    TechSignature { name: "Astro", category: "Meta-Framework", kind: TechSignalKind::GeneratorContains, needle: "astro", high_confidence: true },
    TechSignature { name: "Astro", category: "Meta-Framework", kind: TechSignalKind::HtmlAttrContains, needle: "data-astro-", high_confidence: true },
    TechSignature { name: "SvelteKit", category: "Meta-Framework", kind: TechSignalKind::ScriptContains, needle: "/_app/immutable/", high_confidence: true },
    TechSignature { name: "Svelte", category: "Framework", kind: TechSignalKind::ClassContains, needle: "svelte-", high_confidence: true },
    TechSignature { name: "Remix", category: "Meta-Framework", kind: TechSignalKind::Global, needle: "__remixcontext", high_confidence: true },
    TechSignature { name: "Gatsby", category: "Meta-Framework", kind: TechSignalKind::GeneratorContains, needle: "gatsby", high_confidence: true },
    TechSignature { name: "Qwik", category: "Framework", kind: TechSignalKind::HtmlAttrContains, needle: "q:container", high_confidence: true },
    TechSignature { name: "SolidJS", category: "Framework", kind: TechSignalKind::Global, needle: "_$hy", high_confidence: true },
    TechSignature { name: "React", category: "Framework", kind: TechSignalKind::Global, needle: "__react_devtools_global_hook__", high_confidence: false },
    TechSignature { name: "React", category: "Framework", kind: TechSignalKind::HtmlAttrContains, needle: "data-reactroot", high_confidence: true },
    TechSignature { name: "React", category: "Framework", kind: TechSignalKind::Global, needle: "__react_fiber_found__", high_confidence: true },
    TechSignature { name: "Preact", category: "Framework", kind: TechSignalKind::Global, needle: "__preact_found__", high_confidence: true },
    TechSignature { name: "Vue.js", category: "Framework", kind: TechSignalKind::Global, needle: "__vue_app__", high_confidence: true },
    TechSignature { name: "Vue.js", category: "Framework", kind: TechSignalKind::HtmlAttrContains, needle: "data-v-", high_confidence: true },
    TechSignature { name: "Angular", category: "Framework", kind: TechSignalKind::HtmlAttrContains, needle: "ng-version", high_confidence: true },
    TechSignature { name: "Alpine.js", category: "Framework", kind: TechSignalKind::Global, needle: "alpine", high_confidence: true },
    TechSignature { name: "Alpine.js", category: "Framework", kind: TechSignalKind::HtmlAttrContains, needle: "x-data", high_confidence: false },
    TechSignature { name: "HTMX", category: "Framework", kind: TechSignalKind::Global, needle: "htmx", high_confidence: true },
    TechSignature { name: "HTMX", category: "Framework", kind: TechSignalKind::HtmlAttrContains, needle: "hx-get", high_confidence: true },
    TechSignature { name: "jQuery", category: "Library", kind: TechSignalKind::Global, needle: "jquery", high_confidence: true },
    TechSignature { name: "Three.js", category: "3D / Graphics", kind: TechSignalKind::Global, needle: "three", high_confidence: true },
    TechSignature { name: "D3.js", category: "Visualization", kind: TechSignalKind::Global, needle: "d3", high_confidence: true },
    TechSignature { name: "GSAP", category: "Animation", kind: TechSignalKind::Global, needle: "gsap", high_confidence: true },
    TechSignature { name: "Lottie", category: "Animation", kind: TechSignalKind::ScriptContains, needle: "lottie", high_confidence: true },
    TechSignature { name: "WebAssembly", category: "Runtime", kind: TechSignalKind::ScriptContains, needle: ".wasm", high_confidence: true },

    // CSS & Design Systems
    TechSignature { name: "Tailwind CSS", category: "CSS / UI", kind: TechSignalKind::CssHintContains, needle: "--tw-", high_confidence: true },
    TechSignature { name: "Tailwind CSS", category: "CSS / UI", kind: TechSignalKind::ScriptContains, needle: "cdn.tailwindcss.com", high_confidence: true },
    TechSignature { name: "Bootstrap", category: "CSS / UI", kind: TechSignalKind::CssHintContains, needle: "--bs-", high_confidence: true },
    TechSignature { name: "Bootstrap", category: "CSS / UI", kind: TechSignalKind::LinkContains, needle: "bootstrap", high_confidence: true },
    TechSignature { name: "Material UI", category: "CSS / UI", kind: TechSignalKind::ClassContains, needle: "muibutton-", high_confidence: true },
    TechSignature { name: "Chakra UI", category: "CSS / UI", kind: TechSignalKind::CssHintContains, needle: "--chakra-", high_confidence: true },
    TechSignature { name: "Radix UI", category: "CSS / UI", kind: TechSignalKind::HtmlAttrContains, needle: "data-radix-", high_confidence: true },
    TechSignature { name: "shadcn/ui", category: "CSS / UI", kind: TechSignalKind::HtmlAttrContains, needle: "data-slot=", high_confidence: false },
    TechSignature { name: "Font Awesome", category: "Icons", kind: TechSignalKind::LinkContains, needle: "font-awesome", high_confidence: true },
    TechSignature { name: "Font Awesome", category: "Icons", kind: TechSignalKind::LinkContains, needle: "fontawesome", high_confidence: true },
    TechSignature { name: "Google Fonts", category: "Fonts", kind: TechSignalKind::LinkContains, needle: "fonts.googleapis.com", high_confidence: true },
    TechSignature { name: "Typekit / Adobe Fonts", category: "Fonts", kind: TechSignalKind::LinkContains, needle: "use.typekit.net", high_confidence: true },

    // Build / Bundlers
    TechSignature { name: "Vite", category: "Bundler", kind: TechSignalKind::ScriptContains, needle: "/@vite/client", high_confidence: true },
    TechSignature { name: "Vite", category: "Bundler", kind: TechSignalKind::Global, needle: "__vite_is_modern_browser", high_confidence: true },
    TechSignature { name: "Webpack", category: "Bundler", kind: TechSignalKind::Global, needle: "webpackchunk", high_confidence: true },

    // CMS & Commerce
    TechSignature { name: "WordPress", category: "CMS", kind: TechSignalKind::GeneratorContains, needle: "wordpress", high_confidence: true },
    TechSignature { name: "WordPress", category: "CMS", kind: TechSignalKind::LinkContains, needle: "/wp-content/", high_confidence: true },
    TechSignature { name: "WooCommerce", category: "Commerce", kind: TechSignalKind::LinkContains, needle: "woocommerce", high_confidence: true },
    TechSignature { name: "Shopify", category: "Commerce", kind: TechSignalKind::Global, needle: "shopify", high_confidence: true },
    TechSignature { name: "Shopify", category: "Commerce", kind: TechSignalKind::ScriptContains, needle: "cdn.shopify.com", high_confidence: true },
    TechSignature { name: "Webflow", category: "CMS", kind: TechSignalKind::GeneratorContains, needle: "webflow", high_confidence: true },
    TechSignature { name: "Webflow", category: "CMS", kind: TechSignalKind::HtmlAttrContains, needle: "data-wf-site", high_confidence: true },
    TechSignature { name: "Framer", category: "CMS", kind: TechSignalKind::GeneratorContains, needle: "framer", high_confidence: true },
    TechSignature { name: "Framer", category: "CMS", kind: TechSignalKind::LinkContains, needle: "framerusercontent.com", high_confidence: true },
    TechSignature { name: "Ghost", category: "CMS", kind: TechSignalKind::GeneratorContains, needle: "ghost", high_confidence: true },
    TechSignature { name: "Drupal", category: "CMS", kind: TechSignalKind::GeneratorContains, needle: "drupal", high_confidence: true },
    TechSignature { name: "Wix", category: "CMS", kind: TechSignalKind::GeneratorContains, needle: "wix.com", high_confidence: true },
    TechSignature { name: "Squarespace", category: "CMS", kind: TechSignalKind::ScriptContains, needle: "static1.squarespace.com", high_confidence: true },
    TechSignature { name: "Contentful", category: "CMS", kind: TechSignalKind::LinkContains, needle: "ctfassets.net", high_confidence: true },
    TechSignature { name: "Sanity", category: "CMS", kind: TechSignalKind::LinkContains, needle: "cdn.sanity.io", high_confidence: true },
    TechSignature { name: "Hugo", category: "Static Site", kind: TechSignalKind::GeneratorContains, needle: "hugo", high_confidence: true },
    TechSignature { name: "Docusaurus", category: "Docs", kind: TechSignalKind::GeneratorContains, needle: "docusaurus", high_confidence: true },
    TechSignature { name: "VitePress", category: "Docs", kind: TechSignalKind::GeneratorContains, needle: "vitepress", high_confidence: true },
    TechSignature { name: "MediaWiki", category: "Wiki / CMS", kind: TechSignalKind::GeneratorContains, needle: "mediawiki", high_confidence: true },
    TechSignature { name: "Ruby on Rails", category: "Framework", kind: TechSignalKind::MetaNameContains, needle: "csrf-param", high_confidence: true },
    TechSignature { name: "Hotwire Turbo", category: "Framework", kind: TechSignalKind::HtmlAttrContains, needle: "data-turbo", high_confidence: true },
    TechSignature { name: "Hotwire Turbo", category: "Framework", kind: TechSignalKind::Global, needle: "__zenko_turbo_found__", high_confidence: true },
    TechSignature { name: "React", category: "Framework", kind: TechSignalKind::Global, needle: "__zenko_react_partial__", high_confidence: true },
    TechSignature { name: "GitHub Primer", category: "CSS / UI", kind: TechSignalKind::LinkContains, needle: "primer", high_confidence: true },
    TechSignature { name: "GitHub Primer", category: "CSS / UI", kind: TechSignalKind::HtmlAttrContains, needle: "data-color-mode", high_confidence: false },
    TechSignature { name: "Tachyons CSS", category: "CSS / UI", kind: TechSignalKind::LinkContains, needle: "tachyons", high_confidence: true },
    TechSignature { name: "Astro", category: "Framework", kind: TechSignalKind::Global, needle: "__zenko_astro_found__", high_confidence: true },
    TechSignature { name: "OpenGraph", category: "SEO / Metadata", kind: TechSignalKind::MetaNameContains, needle: "og:title", high_confidence: true },
    TechSignature { name: "PWA Manifest", category: "Web Standard", kind: TechSignalKind::Global, needle: "__zenko_pwa_manifest__", high_confidence: true },
    TechSignature { name: "OpenSearch", category: "Search", kind: TechSignalKind::Global, needle: "__zenko_opensearch__", high_confidence: true },
    TechSignature { name: "JSON-LD / Schema.org", category: "SEO / Metadata", kind: TechSignalKind::Global, needle: "__zenko_jsonld__", high_confidence: true },

    // Hosting, CDN, Auth, BaaS, Payments, Analytics, Security
    TechSignature { name: "Cloudflare", category: "CDN / Hosting", kind: TechSignalKind::ScriptContains, needle: "cloudflareinsights.com", high_confidence: true },
    TechSignature { name: "Cloudflare", category: "CDN / Hosting", kind: TechSignalKind::ScriptContains, needle: "/cdn-cgi/", high_confidence: true },
    TechSignature { name: "Vercel", category: "CDN / Hosting", kind: TechSignalKind::ScriptContains, needle: "/_vercel/", high_confidence: true },
    TechSignature { name: "Vercel", category: "CDN / Hosting", kind: TechSignalKind::LinkContains, needle: "vercel-storage.com", high_confidence: true },
    TechSignature { name: "Netlify", category: "CDN / Hosting", kind: TechSignalKind::ScriptContains, needle: "/.netlify/", high_confidence: true },
    TechSignature { name: "AWS CloudFront", category: "CDN / Hosting", kind: TechSignalKind::LinkContains, needle: "cloudfront.net", high_confidence: true },
    TechSignature { name: "BunnyCDN", category: "CDN / Hosting", kind: TechSignalKind::LinkContains, needle: "b-cdn.net", high_confidence: true },
    TechSignature { name: "Stripe", category: "Payments", kind: TechSignalKind::ScriptContains, needle: "js.stripe.com", high_confidence: true },
    TechSignature { name: "PayPal", category: "Payments", kind: TechSignalKind::ScriptContains, needle: "paypal.com/sdk/js", high_confidence: true },
    TechSignature { name: "Paddle", category: "Payments", kind: TechSignalKind::ScriptContains, needle: "cdn.paddle.com", high_confidence: true },
    TechSignature { name: "Lemon Squeezy", category: "Payments", kind: TechSignalKind::ScriptContains, needle: "assets.lemonsqueezy.com", high_confidence: true },
    TechSignature { name: "Clerk", category: "Auth", kind: TechSignalKind::ScriptContains, needle: "clerk.browser.js", high_confidence: true },
    TechSignature { name: "Auth0", category: "Auth", kind: TechSignalKind::ScriptContains, needle: "cdn.auth0.com", high_confidence: true },
    TechSignature { name: "Supabase", category: "Backend", kind: TechSignalKind::LinkContains, needle: "supabase.co", high_confidence: true },
    TechSignature { name: "Firebase", category: "Backend", kind: TechSignalKind::ScriptContains, needle: "gstatic.com/firebasejs", high_confidence: true },
    TechSignature { name: "Firebase", category: "Backend", kind: TechSignalKind::Global, needle: "firebase", high_confidence: true },
    TechSignature { name: "Sentry", category: "Observability", kind: TechSignalKind::Global, needle: "__sentry__", high_confidence: true },
    TechSignature { name: "Sentry", category: "Observability", kind: TechSignalKind::ScriptContains, needle: "sentry-cdn.com", high_confidence: true },
    TechSignature { name: "PostHog", category: "Analytics", kind: TechSignalKind::Global, needle: "posthog", high_confidence: true },
    TechSignature { name: "Plausible", category: "Analytics", kind: TechSignalKind::ScriptContains, needle: "plausible.io/js", high_confidence: true },
    TechSignature { name: "Google Analytics", category: "Analytics", kind: TechSignalKind::ScriptContains, needle: "googletagmanager.com/gtag", high_confidence: true },
    TechSignature { name: "Google Tag Manager", category: "Analytics", kind: TechSignalKind::ScriptContains, needle: "googletagmanager.com/gtm.js", high_confidence: true },
    TechSignature { name: "Intercom", category: "Support", kind: TechSignalKind::Global, needle: "intercom", high_confidence: true },
    TechSignature { name: "Crisp", category: "Support", kind: TechSignalKind::Global, needle: "$crisp", high_confidence: true },
    TechSignature { name: "Cloudflare Turnstile", category: "Anti-Bot", kind: TechSignalKind::ScriptContains, needle: "challenges.cloudflare.com/turnstile", high_confidence: true },
    TechSignature { name: "reCAPTCHA", category: "Anti-Bot", kind: TechSignalKind::ScriptContains, needle: "google.com/recaptcha", high_confidence: true },
    TechSignature { name: "hCaptcha", category: "Anti-Bot", kind: TechSignalKind::ScriptContains, needle: "js.hcaptcha.com", high_confidence: true },
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedTech {
    pub name: String,
    pub category: String,
    pub confidence: String,
    pub evidence: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TechStackReport {
    pub url: String,
    pub count: usize,
    pub technologies: Vec<DetectedTech>,
}

fn collect_lower_strings(raw: &Value, key: &str) -> Vec<String> {
    raw.get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Deterministic zero-regex website technology detector over extracted page signals.
pub fn detect_tech_stack(raw: &Value) -> TechStackReport {
    let url = raw
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let generator = raw
        .get("generator")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let globals = collect_lower_strings(raw, "globals");
    let scripts = collect_lower_strings(raw, "scripts");
    let links = collect_lower_strings(raw, "links");
    let meta_names = collect_lower_strings(raw, "meta_names");
    let html_attrs = collect_lower_strings(raw, "html_attrs");
    let css_hints = collect_lower_strings(raw, "css_hints");
    let class_sample = raw
        .get("class_sample")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();

    let mut matched: BTreeMap<&'static str, (&'static str, bool, String)> = BTreeMap::new();

    for sig in ZBROWSER_TECH_SIGNATURES {
        let hit: Option<String> = match sig.kind {
            TechSignalKind::Global => globals
                .iter()
                .find(|g| g.as_str() == sig.needle || g.starts_with(sig.needle))
                .map(|g| format!("global:{g}")),
            TechSignalKind::ScriptContains => scripts
                .iter()
                .find(|s| s.contains(sig.needle))
                .map(|_| format!("script:{}", sig.needle)),
            TechSignalKind::LinkContains => links
                .iter()
                .find(|l| l.contains(sig.needle))
                .map(|_| format!("resource:{}", sig.needle)),
            TechSignalKind::GeneratorContains => {
                generator.contains(sig.needle).then(|| format!("meta:generator={generator}"))
            }
            TechSignalKind::MetaNameContains => meta_names
                .iter()
                .find(|m| m.contains(sig.needle))
                .map(|m| format!("meta:{m}")),
            TechSignalKind::HtmlAttrContains => html_attrs
                .iter()
                .find(|a| a.contains(sig.needle))
                .map(|a| format!("attr:{a}")),
            TechSignalKind::CssHintContains => css_hints
                .iter()
                .find(|c| c.contains(sig.needle))
                .map(|c| format!("css:{c}")),
            TechSignalKind::ClassContains => class_sample
                .contains(sig.needle)
                .then(|| format!("class:{}", sig.needle)),
        };

        if let Some(evidence) = hit {
            matched
                .entry(sig.name)
                .and_modify(|entry| {
                    if sig.high_confidence && !entry.1 {
                        entry.1 = true;
                        entry.2 = evidence.clone();
                    }
                })
                .or_insert((sig.category, sig.high_confidence, evidence));
        }
    }

    let mut technologies: Vec<DetectedTech> = matched
        .into_iter()
        .map(|(name, (category, high, evidence))| DetectedTech {
            name: name.to_string(),
            category: category.to_string(),
            confidence: match high {
                true => "high".to_string(),
                false => "medium".to_string(),
            },
            evidence,
        })
        .collect();
    technologies.sort_by(|a, b| a.category.cmp(&b.category).then_with(|| a.name.cmp(&b.name)));

    TechStackReport {
        url,
        count: technologies.len(),
        technologies,
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// 3. PURE-RUST SEO & META AUDITOR (REPLACES SEO PRO EXTENSION)
// ═════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeoIssue {
    pub severity: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeoHeading {
    pub level: u8,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeoAuditReport {
    pub url: String,
    pub score: u8,
    pub title: String,
    pub title_len: usize,
    pub description: String,
    pub description_len: usize,
    pub canonical: String,
    pub robots: String,
    pub lang: String,
    pub viewport: String,
    pub word_count: usize,
    pub h1_count: usize,
    pub headings: Vec<SeoHeading>,
    pub og: BTreeMap<String, String>,
    pub twitter: BTreeMap<String, String>,
    pub json_ld_types: Vec<String>,
    pub images_total: usize,
    pub images_missing_alt: usize,
    pub links_internal: usize,
    pub links_external: usize,
    pub links_nofollow: usize,
    pub issues: Vec<SeoIssue>,
}

fn read_str_map(raw: &Value, key: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(obj) = raw.get(key).and_then(Value::as_object) {
        for (k, v) in obj {
            if let Some(s) = v.as_str()
                && !s.trim().is_empty()
            {
                out.insert(k.clone(), s.trim().to_string());
            }
        }
    }
    out
}

/// Pure-Rust deterministic SEO & structured-data audit over extracted DOM metadata.
pub fn analyze_seo_signals(raw: &Value) -> SeoAuditReport {
    let url = raw.get("url").and_then(Value::as_str).unwrap_or("").to_string();
    let title = raw.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let description = raw
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let canonical = raw
        .get("canonical")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let robots = raw
        .get("robots")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let lang = raw.get("lang").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let viewport = raw
        .get("viewport")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let word_count = raw.get("word_count").and_then(Value::as_u64).unwrap_or(0) as usize;

    let headings: Vec<SeoHeading> = raw
        .get("headings")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|h| {
                    let level = h.get("level").and_then(Value::as_u64)? as u8;
                    let text = h.get("text").and_then(Value::as_str)?.trim().to_string();
                    ((1..=6).contains(&level)).then_some(SeoHeading { level, text })
                })
                .take(80)
                .collect()
        })
        .unwrap_or_default();

    let og = read_str_map(raw, "og");
    let twitter = read_str_map(raw, "twitter");
    let json_ld_types: Vec<String> = raw
        .get("json_ld_types")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let images_total = raw.get("images_total").and_then(Value::as_u64).unwrap_or(0) as usize;
    let images_missing_alt = raw
        .get("images_missing_alt")
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let links_internal = raw.get("links_internal").and_then(Value::as_u64).unwrap_or(0) as usize;
    let links_external = raw.get("links_external").and_then(Value::as_u64).unwrap_or(0) as usize;
    let links_nofollow = raw.get("links_nofollow").and_then(Value::as_u64).unwrap_or(0) as usize;

    let title_len = title.chars().count();
    let description_len = description.chars().count();
    let h1_count = headings.iter().filter(|h| h.level == 1).count();

    let mut penalty: i32 = 0;
    let mut issues: Vec<SeoIssue> = Vec::new();

    if title_len == 0 {
        penalty += 18;
        issues.push(SeoIssue {
            severity: "error".into(),
            code: "missing_title".into(),
            message: "Page has no <title> tag.".into(),
        });
    } else if title_len < ZBROWSER_SEO_TITLE_MIN || title_len > ZBROWSER_SEO_TITLE_MAX {
        penalty += 6;
        issues.push(SeoIssue {
            severity: "warn".into(),
            code: "title_length".into(),
            message: format!(
                "Title is {title_len} chars (ideal {ZBROWSER_SEO_TITLE_MIN}–{ZBROWSER_SEO_TITLE_MAX})."
            ),
        });
    }

    if description_len == 0 {
        penalty += 14;
        issues.push(SeoIssue {
            severity: "error".into(),
            code: "missing_description".into(),
            message: "Missing meta description.".into(),
        });
    } else if description_len < ZBROWSER_SEO_DESC_MIN || description_len > ZBROWSER_SEO_DESC_MAX {
        penalty += 5;
        issues.push(SeoIssue {
            severity: "warn".into(),
            code: "description_length".into(),
            message: format!(
                "Meta description is {description_len} chars (ideal {ZBROWSER_SEO_DESC_MIN}–{ZBROWSER_SEO_DESC_MAX})."
            ),
        });
    }

    if canonical.is_empty() {
        penalty += 8;
        issues.push(SeoIssue {
            severity: "warn".into(),
            code: "missing_canonical".into(),
            message: "No <link rel=\"canonical\"> defined.".into(),
        });
    }

    if robots.to_ascii_lowercase().contains("noindex") {
        penalty += 10;
        issues.push(SeoIssue {
            severity: "warn".into(),
            code: "robots_noindex".into(),
            message: format!("Robots directive blocks indexing: {robots}."),
        });
    }

    if lang.is_empty() {
        penalty += 5;
        issues.push(SeoIssue {
            severity: "warn".into(),
            code: "missing_lang".into(),
            message: "<html> element is missing a lang attribute.".into(),
        });
    }

    if viewport.is_empty() {
        penalty += 8;
        issues.push(SeoIssue {
            severity: "warn".into(),
            code: "missing_viewport".into(),
            message: "Missing responsive <meta name=\"viewport\"> tag.".into(),
        });
    }

    match h1_count {
        0 => {
            penalty += 12;
            issues.push(SeoIssue {
                severity: "error".into(),
                code: "missing_h1".into(),
                message: "No <h1> heading found on page.".into(),
            });
        }
        1 => {}
        n => {
            penalty += 6;
            issues.push(SeoIssue {
                severity: "warn".into(),
                code: "multiple_h1".into(),
                message: format!("Found {n} <h1> headings (prefer a single primary <h1>)."),
            });
        }
    }

    let mut skipped_heading = false;
    for pair in headings.windows(2) {
        if pair[1].level > pair[0].level.saturating_add(1) {
            skipped_heading = true;
            break;
        }
    }
    if skipped_heading {
        penalty += 4;
        issues.push(SeoIssue {
            severity: "info".into(),
            code: "heading_level_skip".into(),
            message: "Heading outline skips levels (e.g. H1 directly to H3).".into(),
        });
    }

    if !og.contains_key("og:title") || !og.contains_key("og:image") {
        penalty += 6;
        issues.push(SeoIssue {
            severity: "info".into(),
            code: "incomplete_opengraph".into(),
            message: "Incomplete Open Graph tags (missing og:title or og:image).".into(),
        });
    }

    if images_missing_alt > 0 {
        penalty += (images_missing_alt.min(5) as i32) * 2;
        issues.push(SeoIssue {
            severity: "warn".into(),
            code: "images_missing_alt".into(),
            message: format!("{images_missing_alt} of {images_total} images are missing alt text."),
        });
    }

    let score = (100 - penalty).clamp(0, 100) as u8;
    SeoAuditReport {
        url,
        score,
        title,
        title_len,
        description,
        description_len,
        canonical,
        robots,
        lang,
        viewport,
        word_count,
        h1_count,
        headings,
        og,
        twitter,
        json_ld_types,
        images_total,
        images_missing_alt,
        links_internal,
        links_external,
        links_nofollow,
        issues,
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// 4. PURE-RUST PAGE ASSET & IMAGE EXTRACTOR (REPLACES IMAGEYE)
// ═════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageAsset {
    pub kind: String,
    pub url: String,
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub alt: String,
    pub inline_svg: Option<String>,
    pub suggested_filename: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageAssetsReport {
    pub url: String,
    pub total_found: usize,
    pub returned: usize,
    pub format_counts: BTreeMap<String, usize>,
    pub assets: Vec<PageAsset>,
}

/// Classifies an image/SVG asset format deterministically without regex.
pub fn classify_asset_format(url: &str, kind: &str) -> &'static str {
    if kind == "inline_svg" {
        return "svg";
    }
    let low = url.trim().to_ascii_lowercase();
    if let Some(rest) = low.strip_prefix("data:image/") {
        if rest.starts_with("svg") {
            return "svg";
        }
        if rest.starts_with("png") {
            return "png";
        }
        if rest.starts_with("jpeg") || rest.starts_with("jpg") {
            return "jpg";
        }
        if rest.starts_with("webp") {
            return "webp";
        }
        if rest.starts_with("avif") {
            return "avif";
        }
        if rest.starts_with("gif") {
            return "gif";
        }
        if rest.starts_with("x-icon") || rest.starts_with("vnd.microsoft.icon") {
            return "ico";
        }
        return "other";
    }
    let path_only = low.split(['?', '#']).next().unwrap_or(&low);
    const EXT_MAP: &[(&str, &str)] = &[
        (".svg", "svg"),
        (".png", "png"),
        (".jpg", "jpg"),
        (".jpeg", "jpg"),
        (".webp", "webp"),
        (".avif", "avif"),
        (".gif", "gif"),
        (".ico", "ico"),
    ];
    for (ext, fmt) in EXT_MAP {
        if path_only.ends_with(ext) {
            return fmt;
        }
    }
    "other"
}

/// Produces a safe, traversal-free filename inside `downloads/` for an extracted asset.
pub fn sanitize_asset_filename(url: &str, format: &str, idx: usize) -> String {
    let raw_stem = if url.starts_with("data:") || url.starts_with("inline-svg:") {
        format!("zenko-asset-{}", idx + 1)
    } else {
        let path = url.split(['?', '#']).next().unwrap_or("");
        let seg = path.rsplit('/').next().unwrap_or("");
        let base = seg.rsplit_once('.').map_or(seg, |(stem, _)| stem);
        let cleaned: String = base
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .take(48)
            .collect();
        match cleaned.is_empty() {
            true => format!("zenko-asset-{}", idx + 1),
            false => cleaned,
        }
    };
    let ext = match format {
        "png" | "jpg" | "webp" | "avif" | "gif" | "svg" | "ico" => format,
        _ => "bin",
    };
    format!("{raw_stem}.{ext}")
}

/// Builds a sanitized subfolder name (`zenko-assets-<host>-<ts>`) for bulk page asset downloads.
pub fn sanitize_bulk_folder_name(page_url: &str, ts_secs: u64) -> String {
    let without_scheme = page_url
        .split_once("://")
        .map_or(page_url, |(_, rest)| rest);
    let host_port = without_scheme.split('/').next().unwrap_or("site");
    let host = host_port.split(':').next().unwrap_or("site");
    let clean: String = host
        .chars()
        .map(|c| match c.is_ascii_alphanumeric() || c == '-' || c == '.' {
            true => c.to_ascii_lowercase(),
            false => '-',
        })
        .take(40)
        .collect();
    let trimmed = clean.trim_matches(|c| c == '.' || c == '-');
    let slug = match trimmed.is_empty() {
        true => "page",
        false => trimmed,
    };
    format!("zenko-assets-{slug}-{ts_secs}")
}

/// Pure-Rust deduplication, format classification, and filtering of extracted page images & SVGs.
pub fn analyze_page_assets(
    raw: &Value,
    format_filter: Option<&str>,
    min_width: u32,
) -> PageAssetsReport {
    let url = raw.get("url").and_then(Value::as_str).unwrap_or("").to_string();
    let norm_fmt = format_filter
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty() && s != "all");

    let mut seen: HashSet<String> = HashSet::new();
    let mut all: Vec<PageAsset> = Vec::new();
    let mut format_counts: BTreeMap<String, usize> = BTreeMap::new();

    if let Some(items) = raw.get("assets").and_then(Value::as_array) {
        for (i, it) in items.iter().enumerate() {
            if all.len() >= ZBROWSER_WEB_STUDIO_MAX_ASSETS {
                break;
            }
            let kind = it.get("kind").and_then(Value::as_str).unwrap_or("img");
            let asset_url = it
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let inline_svg = it
                .get("inline_svg")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty() && s.len() <= ZBROWSER_WEB_STUDIO_MAX_INLINE_SVG_BYTES)
                .map(str::to_string);
            let dedup_key = match (&inline_svg, asset_url.is_empty()) {
                (Some(svg), _) => format!("svg:{}:{}", svg.len(), &svg[..svg.len().min(96)]),
                (None, false) => asset_url.clone(),
                (None, true) => continue,
            };
            if !seen.insert(dedup_key) {
                continue;
            }
            let width = it.get("width").and_then(Value::as_u64).unwrap_or(0) as u32;
            let height = it.get("height").and_then(Value::as_u64).unwrap_or(0) as u32;
            let alt = it
                .get("alt")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .chars()
                .take(120)
                .collect();
            let format = classify_asset_format(&asset_url, kind).to_string();
            *format_counts.entry(format.clone()).or_insert(0) += 1;

            let display_url = match asset_url.is_empty() {
                true => format!("inline-svg:#{}", i + 1),
                false => asset_url,
            };
            let suggested_filename = sanitize_asset_filename(&display_url, &format, all.len());
            all.push(PageAsset {
                kind: kind.to_string(),
                url: display_url,
                format,
                width,
                height,
                alt,
                inline_svg,
                suggested_filename,
            });
        }
    }

    let total_found = all.len();
    let assets: Vec<PageAsset> = all
        .into_iter()
        .filter(|a| {
            let fmt_ok = norm_fmt
                .as_deref()
                .is_none_or(|want| a.format.eq_ignore_ascii_case(want));
            let w_ok = min_width == 0 || a.width >= min_width || a.kind == "inline_svg";
            fmt_ok && w_ok
        })
        .collect();

    PageAssetsReport {
        url,
        total_found,
        returned: assets.len(),
        format_counts,
        assets,
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// 5. REVERSE IMAGE SEARCH & NATIVE NETWORK PROXY VALIDATION
// ═════════════════════════════════════════════════════════════════════════════

fn percent_encode_url_component(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len() + 16);
    for &b in input.as_bytes() {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

/// Builds a reverse image search URL from declarative `ZBROWSER_REVERSE_IMAGE_ENGINES`.
/// Only accepts `http://` or `https://` image URLs (rejects `file://`, `data:`, `javascript:`).
pub fn build_reverse_image_search_url(engine_id: &str, image_url: &str) -> Option<String> {
    let trimmed = image_url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return None;
    }
    let engine = find_reverse_image_engine(engine_id);
    let encoded = percent_encode_url_component(trimmed);
    Some(engine.query_template.replace("{url}", &encoded))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetworkProxySpec {
    SystemDefault,
    DirectNoProxy,
    Custom(String),
}

/// Validates a user/config network proxy specification without regex.
/// Accepts `""` (system default), `"direct"` (no proxy), or `http(s)://` / `socks4(a)://` / `socks5(h)://`.
pub fn parse_network_proxy_spec(raw: &str) -> Result<NetworkProxySpec, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("system") || trimmed.eq_ignore_ascii_case("default") {
        return Ok(NetworkProxySpec::SystemDefault);
    }
    if trimmed.eq_ignore_ascii_case("direct") || trimmed.eq_ignore_ascii_case("none") {
        return Ok(NetworkProxySpec::DirectNoProxy);
    }
    if trimmed.len() > 256 || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return Err("Proxy URL contains invalid whitespace or control characters".into());
    }
    let lower = trimmed.to_ascii_lowercase();
    let Some(scheme) = ZBROWSER_ALLOWED_PROXY_SCHEMES
        .iter()
        .find(|s| lower.starts_with(**s))
    else {
        return Err(
            "Unsupported proxy scheme (use http://, https://, socks4://, socks4a://, socks5://, or socks5h://)"
                .into(),
        );
    };
    let rest = &trimmed[scheme.len()..];
    let host_port = rest.rsplit_once('@').map_or(rest, |(_, hp)| hp);
    let host = host_port.split('/').next().unwrap_or("");
    if host.is_empty() || host.starts_with(':') {
        return Err("Proxy URL is missing a hostname".into());
    }
    Ok(NetworkProxySpec::Custom(trimmed.to_string()))
}

// ═════════════════════════════════════════════════════════════════════════════
// 6. ZERO-IDLE-RAM ON-DEMAND PROBE & INTERACTIVE OVERLAY SCRIPTS
// ═════════════════════════════════════════════════════════════════════════════

/// On-demand DOM signal collector for `detect_tech_stack` (runs in <2ms, zero persistent state).
pub const WEB_STUDIO_TECH_PROBE_JS: &str = r#"(function(){
  var globals = [];
  var CHECK_GLOBALS = [
    '__NEXT_DATA__', '__NUXT__', '__REMIXCONTEXT', '__remixContext', '__VUE_APP__',
    '__REACT_DEVTOOLS_GLOBAL_HOOK__', '__VITE_IS_MODERN_BROWSER', '_$HY',
    'Alpine', 'htmx', 'jQuery', 'THREE', 'd3', 'gsap', 'Shopify', 'firebase',
    '__SENTRY__', 'posthog', 'Intercom', '$crisp'
  ];
  for (var i = 0; i < CHECK_GLOBALS.length; i++) {
    try {
      var k = CHECK_GLOBALS[i];
      if (typeof window[k] !== 'undefined' && window[k] !== null) globals.push(k);
    } catch (_) {}
  }
  try {
    var keys = Object.keys(window);
    for (var wi = 0; wi < keys.length && wi < 1200; wi++) {
      var wk = keys[wi];
      if (wk.indexOf('webpackChunk') === 0) { globals.push('webpackChunk'); break; }
    }
  } catch (_) {}

  try {
    if (document.querySelector('react-partial, react-app, [data-reactroot]')) globals.push('__zenko_react_partial__');
    if (document.querySelector('turbo-frame, [data-turbo], [data-turbo-track]')) globals.push('__zenko_turbo_found__');
    if (document.querySelector('astro-island')) globals.push('__zenko_astro_found__');
    if (document.querySelector('link[rel="manifest"]')) globals.push('__zenko_pwa_manifest__');
    if (document.querySelector('link[rel="search"][type*="opensearch"]')) globals.push('__zenko_opensearch__');
    if (document.querySelector('script[type="application/ld+json"]')) globals.push('__zenko_jsonld__');
  } catch (_) {}

  var root = document.documentElement;
  var htmlAttrs = [];
  var classParts = [];
  var all = document.querySelectorAll('html, body, body > *, [id="root"], [id="app"], [id="__next"]');
  for (var ai = 0; ai < all.length && ai < 90; ai++) {
    var el = all[ai];
    if (!el) continue;
    try {
      var ek = Object.keys(el);
      for (var j = 0; j < ek.length; j++) {
        if (ek[j].indexOf('__reactFiber$') === 0 || ek[j].indexOf('__reactContainer$') === 0) {
          if (globals.indexOf('__react_fiber_found__') === -1) globals.push('__react_fiber_found__');
        }
        if (ek[j] === '__k' && el.__k && el.__k.type) {
          if (globals.indexOf('__preact_found__') === -1) globals.push('__preact_found__');
        }
      }
    } catch (_) {}
    if (el.attributes) {
      for (var at = 0; at < el.attributes.length; at++) {
        var an = el.attributes[at].name;
        if (an && (an.indexOf('data-') === 0 || an.indexOf('ng-') === 0 || an.indexOf('hx-') === 0 || an.indexOf('x-') === 0 || an.indexOf('q:') === 0)) {
          if (htmlAttrs.length < 120 && htmlAttrs.indexOf(an) === -1) htmlAttrs.push(an);
        }
      }
    }
    if (typeof el.className === 'string' && el.className && classParts.length < 40) {
      classParts.push(el.className.slice(0, 120));
    }
  }

  var scripts = [];
  var sc = document.querySelectorAll('script[src]');
  for (var si = 0; si < sc.length && si < 120; si++) {
    if (sc[si].src) scripts.push(String(sc[si].src).slice(0, 260));
  }

  var links = [];
  var lk = document.querySelectorAll('link[href], img[src]');
  for (var li = 0; li < lk.length && li < 140; li++) {
    var u = lk[li].href || lk[li].src || '';
    if (u && u.indexOf('data:') !== 0) links.push(String(u).slice(0, 260));
  }

  var generator = '';
  var metaNames = [];
  var ms = document.querySelectorAll('meta[name], meta[property]');
  for (var mi = 0; mi < ms.length && mi < 80; mi++) {
    var mn = String(ms[mi].getAttribute('name') || ms[mi].getAttribute('property') || '').trim();
    if (!mn) continue;
    if (mn.toLowerCase() === 'generator') generator = String(ms[mi].getAttribute('content') || '');
    metaNames.push(mn);
  }

  var cssHints = [];
  try {
    if (root) {
      var cs = getComputedStyle(root);
      for (var ci = 0; ci < cs.length && cssHints.length < 160; ci++) {
        var prop = cs[ci];
        if (prop && prop.indexOf('--') === 0) cssHints.push(prop);
      }
    }
    var sheets = document.styleSheets || [];
    for (var shi = 0; shi < sheets.length && shi < 10; shi++) {
      try {
        var rules = sheets[shi].cssRules || [];
        for (var ri = 0; ri < rules.length && ri < 80; ri++) {
          var txt = String(rules[ri].cssText || '');
          if (txt.indexOf('--tw-') !== -1 && cssHints.indexOf('--tw-vars') === -1) cssHints.push('--tw-vars');
          if (txt.indexOf('--bs-') !== -1 && cssHints.indexOf('--bs-vars') === -1) cssHints.push('--bs-vars');
          if (txt.indexOf('--chakra-') !== -1 && cssHints.indexOf('--chakra-vars') === -1) cssHints.push('--chakra-vars');
        }
      } catch (_) {}
    }
  } catch (_) {}

  return {
    url: String(location.href || ''),
    generator: generator,
    meta_names: metaNames,
    scripts: scripts,
    links: links,
    globals: globals,
    html_attrs: htmlAttrs,
    css_hints: cssHints,
    class_sample: classParts.join(' ').slice(0, 2400)
  };
})()"#;

/// On-demand DOM metadata probe for `analyze_seo_signals` (runs in <2ms, zero persistent state).
pub const WEB_STUDIO_SEO_PROBE_JS: &str = r#"(function(){
  function metaContent(sel) {
    var el = document.querySelector(sel);
    return el ? String(el.getAttribute('content') || '').trim() : '';
  }
  var canEl = document.querySelector('link[rel="canonical"]');
  var og = {};
  var twitter = {};
  var metas = document.querySelectorAll('meta[property], meta[name]');
  for (var i = 0; i < metas.length; i++) {
    var p = String(metas[i].getAttribute('property') || metas[i].getAttribute('name') || '').trim().toLowerCase();
    var c = String(metas[i].getAttribute('content') || '').trim();
    if (!p || !c) continue;
    if (p.indexOf('og:') === 0) og[p] = c.slice(0, 300);
    else if (p.indexOf('twitter:') === 0) twitter[p] = c.slice(0, 300);
  }
  var headings = [];
  var hs = document.querySelectorAll('h1, h2, h3, h4, h5, h6');
  for (var hi = 0; hi < hs.length && hi < 80; hi++) {
    headings.push({
      level: Number(hs[hi].tagName.slice(1)) || 1,
      text: String(hs[hi].innerText || hs[hi].textContent || '').trim().slice(0, 140)
    });
  }
  var jsonLdTypes = [];
  var lds = document.querySelectorAll('script[type="application/ld+json"]');
  for (var li = 0; li < lds.length && li < 12; li++) {
    try {
      var parsed = JSON.parse(lds[li].textContent || '');
      var queue = Array.isArray(parsed) ? parsed.slice() : [parsed];
      while (queue.length && jsonLdTypes.length < 24) {
        var cur = queue.shift();
        if (!cur || typeof cur !== 'object') continue;
        if (cur['@type']) {
          var t = Array.isArray(cur['@type']) ? cur['@type'].join(', ') : String(cur['@type']);
          if (jsonLdTypes.indexOf(t) === -1) jsonLdTypes.push(t);
        }
        if (Array.isArray(cur['@graph'])) queue = queue.concat(cur['@graph']);
      }
    } catch (_) {}
  }
  var imgs = document.querySelectorAll('img');
  var missingAlt = 0;
  for (var ii = 0; ii < imgs.length; ii++) {
    if (!String(imgs[ii].getAttribute('alt') || '').trim()) missingAlt++;
  }
  var links = document.querySelectorAll('a[href]');
  var internal = 0, external = 0, nofollow = 0;
  var curHost = String(location.hostname || '').toLowerCase();
  for (var ai = 0; ai < links.length; ai++) {
    var rel = String(links[ai].getAttribute('rel') || '').toLowerCase();
    if (rel.indexOf('nofollow') !== -1) nofollow++;
    try {
      var u = new URL(links[ai].href, location.href);
      if (u.protocol === 'http:' || u.protocol === 'https:') {
        if (u.hostname.toLowerCase() === curHost) internal++;
        else external++;
      }
    } catch (_) {}
  }
  var words = String((document.body && document.body.innerText) || '').trim().split(/\s+/).filter(Boolean).length;
  return {
    url: String(location.href || ''),
    title: String(document.title || ''),
    description: metaContent('meta[name="description"]'),
    canonical: canEl ? String(canEl.href || canEl.getAttribute('href') || '') : '',
    robots: metaContent('meta[name="robots"]'),
    lang: document.documentElement ? String(document.documentElement.getAttribute('lang') || '') : '',
    viewport: metaContent('meta[name="viewport"]'),
    word_count: words,
    headings: headings,
    og: og,
    twitter: twitter,
    json_ld_types: jsonLdTypes,
    images_total: imgs.length,
    images_missing_alt: missingAlt,
    links_internal: internal,
    links_external: external,
    links_nofollow: nofollow
  };
})()"#;

/// On-demand DOM image/SVG asset probe for `analyze_page_assets` (replaces Imageye).
pub const WEB_STUDIO_ASSETS_PROBE_JS: &str = r#"(function(){
  var assets = [];
  var MAX = 140;
  var imgs = document.querySelectorAll('img');
  for (var i = 0; i < imgs.length && assets.length < MAX; i++) {
    var im = imgs[i];
    var src = String(im.currentSrc || im.src || im.getAttribute('data-src') || '').trim();
    if (!src) continue;
    var r = im.getBoundingClientRect();
    assets.push({
      kind: 'img',
      url: src,
      width: Math.round(im.naturalWidth || r.width || 0),
      height: Math.round(im.naturalHeight || r.height || 0),
      alt: String(im.alt || '').slice(0, 120)
    });
  }
  var pics = document.querySelectorAll('picture source[srcset]');
  for (var pi = 0; pi < pics.length && assets.length < MAX; pi++) {
    var ss = String(pics[pi].getAttribute('srcset') || '').split(',')[0].trim().split(' ')[0].trim();
    if (!ss) continue;
    try {
      assets.push({ kind: 'picture', url: new URL(ss, location.href).href, width: 0, height: 0, alt: '' });
    } catch (_) {}
  }
  var bgEls = document.querySelectorAll('div, section, header, figure, a, span');
  for (var bi = 0; bi < bgEls.length && bi < 240 && assets.length < MAX; bi++) {
    try {
      var bg = getComputedStyle(bgEls[bi]).backgroundImage || '';
      var idx = bg.indexOf('url(');
      if (idx === -1) continue;
      var end = bg.indexOf(')', idx + 4);
      if (end === -1) continue;
      var rawUrl = bg.slice(idx + 4, end).trim().replace(/^["']|["']$/g, '');
      if (!rawUrl || rawUrl.indexOf('data:') === 0) continue;
      var br = bgEls[bi].getBoundingClientRect();
      assets.push({
        kind: 'background',
        url: new URL(rawUrl, location.href).href,
        width: Math.round(br.width || 0),
        height: Math.round(br.height || 0),
        alt: ''
      });
    } catch (_) {}
  }
  var svgs = document.querySelectorAll('svg');
  for (var si = 0; si < svgs.length && si < 40 && assets.length < MAX; si++) {
    var sv = svgs[si];
    if (sv.closest && sv.closest('#__zbrowser_frame_corners, #__zbrowser_overlay_host, #__zstudio_hover_host')) continue;
    try {
      var sr = sv.getBoundingClientRect();
      var ser = new XMLSerializer().serializeToString(sv);
      if (ser && ser.length <= 65000) {
        assets.push({
          kind: 'inline_svg',
          url: '',
          width: Math.round(sr.width || 24),
          height: Math.round(sr.height || 24),
          alt: String(sv.getAttribute('aria-label') || ''),
          inline_svg: ser
        });
      }
    } catch (_) {}
  }
  return { url: String(location.href || ''), assets: assets };
})()"#;

/// On-demand DOM color & CSS custom property probe for `analyze_page_palette`.
pub const WEB_STUDIO_PALETTE_PROBE_JS: &str = r#"(function(){
  var samples = [];
  var els = document.querySelectorAll('body, header, nav, main, section, article, aside, footer, button, a, h1, h2, h3, p, input, div');
  var step = Math.max(1, Math.floor(els.length / 240));
  for (var i = 0; i < els.length && samples.length < 720; i += step) {
    var el = els[i];
    if (!el || el.id === '__zbrowser_frame_corners' || el.id === '__zstudio_hover_host') continue;
    try {
      var cs = getComputedStyle(el);
      if (cs.backgroundColor) samples.push({ c: cs.backgroundColor, r: 'surface', n: 2 });
      if (cs.color) samples.push({ c: cs.color, r: 'text', n: 1 });
      if (cs.borderTopColor && parseFloat(cs.borderTopWidth) > 0) {
        samples.push({ c: cs.borderTopColor, r: 'border', n: 1 });
      }
    } catch (_) {}
  }
  var cssVars = [];
  try {
    var rootCs = document.documentElement ? getComputedStyle(document.documentElement) : null;
    if (rootCs) {
      for (var vi = 0; vi < rootCs.length && cssVars.length < 120; vi++) {
        var name = rootCs[vi];
        if (name && name.indexOf('--') === 0) {
          var val = String(rootCs.getPropertyValue(name) || '').trim();
          if (val && (val[0] === '#' || val.indexOf('rgb') === 0 || val.indexOf('hsl') === 0)) {
            cssVars.push({ name: name, value: val });
          }
        }
      }
    }
  } catch (_) {}
  return { url: String(location.href || ''), samples: samples, css_vars: cssVars };
})()"#;

/// Builds a targeted element typography, spacing & box-model probe (for AI agents & Font Finder).
pub fn build_typography_probe_js(selector: Option<&str>, x: Option<f64>, y: Option<f64>) -> String {
    let sel_json = serde_json::to_string(selector.unwrap_or("")).unwrap_or_else(|_| "\"\"".into());
    let has_pt = x.is_some() && y.is_some();
    let px = x.unwrap_or(0.0);
    let py = y.unwrap_or(0.0);
    format!(
        r#"(function(){{
  var sel = {sel_json};
  var el = null;
  if (sel) {{
    try {{ el = document.querySelector(sel); }} catch (_) {{}}
  }} else if ({has_pt}) {{
    el = document.elementFromPoint({px}, {py});
  }} else {{
    el = document.querySelector('h1, main h2, article p, p, body');
  }}
  if (!el || el.nodeType !== 1) return {{ ok: false, error: 'element_not_found' }};
  var cs = getComputedStyle(el);
  var r = el.getBoundingClientRect();
  function resolveBg(node) {{
    var cur = node;
    while (cur && cur.nodeType === 1) {{
      var c = getComputedStyle(cur).backgroundColor;
      if (c && c !== 'rgba(0, 0, 0, 0)' && c !== 'transparent') return c;
      cur = cur.parentElement;
    }}
    return 'rgb(255, 255, 255)';
  }}
  var ff = String(cs.fontFamily || '');
  var primary = ff.split(',')[0].trim().replace(/^["']|["']$/g, '');
  var desc = el.tagName.toLowerCase() + (el.id ? '#' + el.id : '')
    + (typeof el.className === 'string' && el.className.trim()
      ? '.' + el.className.trim().split(/\s+/).slice(0, 2).join('.') : '');
  var pRect = el.parentElement ? el.parentElement.getBoundingClientRect() : null;
  return {{
    ok: true,
    tag: el.tagName.toLowerCase(),
    selector: desc,
    text_sample: String(el.innerText || el.textContent || '').trim().slice(0, 100),
    font_family: ff,
    primary_font: primary,
    font_size: cs.fontSize,
    font_weight: cs.fontWeight,
    line_height: cs.lineHeight,
    letter_spacing: cs.letterSpacing,
    text_align: cs.textAlign,
    color: cs.color,
    background_color: resolveBg(el),
    box: {{
      x: Math.round(r.left), y: Math.round(r.top),
      width: Math.round(r.width), height: Math.round(r.height),
      padding: [cs.paddingTop, cs.paddingRight, cs.paddingBottom, cs.paddingLeft],
      margin: [cs.marginTop, cs.marginRight, cs.marginBottom, cs.marginLeft],
      border_radius: cs.borderRadius
    }},
    spacing: pRect ? {{
      parent_top: Math.round(r.top - pRect.top),
      parent_right: Math.round(pRect.right - r.right),
      parent_bottom: Math.round(pRect.bottom - r.bottom),
      parent_left: Math.round(r.left - pRect.left)
    }} : null
  }};
}})()"#
    )
}

/// Builds the Shadow-DOM isolated on-page Hover Inspector, Spacing Measurer, Font Finder &
/// Quick Live Editor toggle (replaces Hoverify + Inspeck + Font Finder with 0 KB idle RAM).
/// Supports 1-click copying of every displayed data row plus `Copy CSS`, `Copy All`, and `Copy JSON`.
pub fn build_hover_inspector_toggle_js(
    bg: &str,
    surface: &str,
    border: &str,
    text: &str,
    muted: &str,
    accent: &str,
) -> String {
    let cfg = json!({
        "bg": bg,
        "surface": surface,
        "border": border,
        "text": text,
        "muted": muted,
        "accent": accent,
    });
    let cfg_s = serde_json::to_string(&cfg).unwrap_or_else(|_| "{}".into());
    format!(
        r#"(function(){{
  var ID = '__zstudio_hover_host';
  var prev = document.getElementById(ID);
  if (prev && typeof prev.__zstudioCleanup === 'function') {{
    prev.__zstudioCleanup();
    return {{ active: false }};
  }}
  var C = {cfg_s};
  var host = document.createElement('div');
  host.id = ID;
  host.style.cssText = 'position:fixed;inset:0;pointer-events:none;z-index:2147483645;';
  var sh = host.attachShadow({{ mode: 'open' }});
  var st = document.createElement('style');
  st.textContent = ''
    + '*{{box-sizing:border-box;font-family:system-ui,-apple-system,sans-serif;}}'
    + '.box{{position:fixed;pointer-events:none;border:1.5px solid ' + C.accent + ';background:color-mix(in srgb,' + C.accent + ' 11%,transparent);border-radius:3px;}}'
    + '.guide{{position:fixed;pointer-events:none;background:' + C.accent + ';opacity:0.75;}}'
    + '.gbadge{{position:fixed;pointer-events:none;background:' + C.bg + ';color:' + C.accent + ';border:1px solid ' + C.accent + ';border-radius:4px;padding:1px 4px;font:600 10px/1.2 ui-monospace,monospace;}}'
    + '.hud{{position:fixed;width:328px;background:' + C.bg + ';color:' + C.text + ';border:1px solid ' + C.border + ';border-radius:12px;padding:10px 12px;box-shadow:0 12px 32px rgba(0,0,0,0.45);font-size:11.5px;pointer-events:none;}}'
    + '.hud.pinned{{pointer-events:auto;border-color:' + C.accent + ';}}'
    + '.hd{{display:flex;align-items:center;justify-content:space-between;gap:8px;margin-bottom:7px;}}'
    + '.sel{{font:600 11.5px ui-monospace,monospace;color:' + C.accent + ';overflow:hidden;text-overflow:ellipsis;white-space:nowrap;cursor:pointer;}}'
    + '.dim{{font:500 10.5px ui-monospace,monospace;color:' + C.muted + ';flex-shrink:0;cursor:pointer;}}'
    + '.grid{{display:flex;flex-direction:column;gap:2px;font:11px/1.35 ui-monospace,monospace;margin-bottom:8px;}}'
    + '.drow{{display:grid;grid-template-columns:82px 1fr auto;gap:6px;align-items:center;padding:2px 4px;border-radius:6px;}}'
    + '.hud.pinned .drow:hover{{background:' + C.surface + ';}}'
    + '.k{{color:' + C.muted + ';}}'
    + '.v{{color:' + C.text + ';overflow:hidden;text-overflow:ellipsis;white-space:nowrap;display:flex;align-items:center;gap:5px;min-width:0;}}'
    + '.sw{{width:10px;height:10px;border-radius:3px;border:1px solid ' + C.border + ';flex-shrink:0;}}'
    + '.cp{{display:none;background:' + C.surface + ';color:' + C.muted + ';border:1px solid ' + C.border + ';border-radius:5px;padding:1px 5px;font:600 9.5px/1.3 ui-monospace,monospace;cursor:pointer;flex-shrink:0;}}'
    + '.hud.pinned .cp{{display:inline-flex;}}'
    + '.cp:hover{{color:' + C.accent + ';border-color:' + C.accent + ';}}'
    + '.hint{{font-size:10px;color:' + C.muted + ';border-top:1px solid ' + C.border + ';padding-top:6px;display:flex;justify-content:space-between;gap:6px;}}'
    + '.ed{{display:none;margin-top:8px;padding-top:8px;border-top:1px solid ' + C.border + ';}}'
    + '.hud.pinned .ed{{display:block;}}'
    + '.ed-row{{display:flex;gap:5px;margin-bottom:5px;align-items:center;flex-wrap:wrap;}}'
    + '.ed-row input{{flex:1;min-width:0;background:' + C.surface + ';color:' + C.text + ';border:1px solid ' + C.border + ';border-radius:6px;padding:3px 6px;font:11px ui-monospace,monospace;outline:none;}}'
    + '.ed-row input:focus{{border-color:' + C.accent + ';}}'
    + '.btn{{background:' + C.surface + ';color:' + C.text + ';border:1px solid ' + C.border + ';border-radius:7px;padding:4px 7px;font-size:10.5px;cursor:pointer;}}'
    + '.btn:hover{{border-color:' + C.accent + ';}}'
    + '.btn.acc{{border-color:' + C.accent + ';color:' + C.accent + ';}}';
  sh.appendChild(st);

  var box = document.createElement('div'); box.className = 'box'; box.style.display = 'none';
  var guides = document.createElement('div');
  var hud = document.createElement('div'); hud.className = 'hud'; hud.style.display = 'none';
  sh.appendChild(box); sh.appendChild(guides); sh.appendChild(hud);
  (document.documentElement || document.body).appendChild(host);

  var pinned = false;
  var curEl = null;

  function copyText(text, btn) {{
    var s = String(text || '');
    var done = function() {{
      if (!btn) return;
      var orig = btn.textContent;
      btn.textContent = 'Copied';
      setTimeout(function(){{ btn.textContent = orig; }}, 900);
    }};
    var fallback = function() {{
      try {{
        var ta = document.createElement('textarea');
        ta.value = s;
        ta.style.cssText = 'position:fixed;left:-9999px;top:0;opacity:0;';
        document.body.appendChild(ta);
        ta.focus(); ta.select();
        document.execCommand('copy');
        document.body.removeChild(ta);
      }} catch(_) {{}}
      done();
    }};
    if (navigator.clipboard && navigator.clipboard.writeText) {{
      navigator.clipboard.writeText(s).then(done, fallback);
    }} else {{
      fallback();
    }}
  }}

  function parseRgb(rgbStr) {{
    var i = rgbStr.indexOf('('), j = rgbStr.indexOf(')');
    if (i < 0 || j < 0) return null;
    var p = rgbStr.slice(i + 1, j).split(',');
    if (p.length < 3) return null;
    var a = p.length >= 4 ? parseFloat(p[3]) : 1;
    if (!isNaN(a) && a <= 0.02) return null;
    return [
      Math.max(0, Math.min(255, parseInt(p[0], 10) || 0)),
      Math.max(0, Math.min(255, parseInt(p[1], 10) || 0)),
      Math.max(0, Math.min(255, parseInt(p[2], 10) || 0))
    ];
  }}

  function rgbToHex(rgb) {{
    if (!rgb) return 'transparent';
    var h = function(n){{ var v = n.toString(16); return v.length < 2 ? '0' + v : v; }};
    return '#' + h(rgb[0]) + h(rgb[1]) + h(rgb[2]);
  }}

  function srgbLin(u) {{
    var c = u / 255;
    return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  }}

  function rgbToOklch(rgb) {{
    if (!rgb) return '';
    var r = srgbLin(rgb[0]), g = srgbLin(rgb[1]), b = srgbLin(rgb[2]);
    var l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
    var m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    var s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    var okL = Math.max(0, Math.min(1, 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s)) * 100;
    var okA = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    var okB = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    var ch = Math.sqrt(okA * okA + okB * okB);
    var hh = ch < 1e-5 ? 0 : ((Math.atan2(okB, okA) * 180 / Math.PI) + 360) % 360;
    return 'oklch(' + okL.toFixed(1) + '% ' + ch.toFixed(3) + ' ' + hh.toFixed(1) + ')';
  }}

  function wcagContrast(a, b) {{
    if (!a || !b) return null;
    var lum = function(rgb){{ return 0.2126 * srgbLin(rgb[0]) + 0.7152 * srgbLin(rgb[1]) + 0.0722 * srgbLin(rgb[2]); }};
    var l1 = lum(a), l2 = lum(b);
    return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
  }}

  function resolveBgRgb(node) {{
    var cur = node;
    while (cur && cur.nodeType === 1) {{
      var p = parseRgb(getComputedStyle(cur).backgroundColor || '');
      if (p) return p;
      cur = cur.parentElement;
    }}
    return [255, 255, 255];
  }}

  function drawGuide(x, y, w, h, label) {{
    var g = document.createElement('div');
    g.className = 'guide';
    g.style.cssText = 'left:' + x + 'px;top:' + y + 'px;width:' + Math.max(1, w) + 'px;height:' + Math.max(1, h) + 'px;';
    guides.appendChild(g);
    if (label > 2) {{
      var b = document.createElement('div');
      b.className = 'gbadge';
      b.textContent = Math.round(label) + 'px';
      b.style.left = Math.round(x + w / 2 - 14) + 'px';
      b.style.top = Math.round(y + h / 2 - 8) + 'px';
      guides.appendChild(b);
    }}
  }}

  function renderEl(el, cx, cy) {{
    if (!el || el === host || el.closest && el.closest('#' + ID)) return;
    curEl = el;
    var r = el.getBoundingClientRect();
    var cs = getComputedStyle(el);
    box.style.display = 'block';
    box.style.left = r.left + 'px'; box.style.top = r.top + 'px';
    box.style.width = r.width + 'px'; box.style.height = r.height + 'px';

    guides.textContent = '';
    if (el.parentElement) {{
      var pr = el.parentElement.getBoundingClientRect();
      var dt = r.top - pr.top, dl = r.left - pr.left, dr = pr.right - r.right, db = pr.bottom - r.bottom;
      if (dt > 1 && dt < 600) drawGuide(r.left + r.width / 2, pr.top, 1, dt, dt);
      if (dl > 1 && dl < 600) drawGuide(pr.left, r.top + r.height / 2, dl, 1, dl);
      if (dr > 1 && dr < 600) drawGuide(r.right, r.top + r.height / 2, dr, 1, dr);
      if (db > 1 && db < 600) drawGuide(r.left + r.width / 2, r.bottom, 1, db, db);
    }}

    var tag = el.tagName.toLowerCase();
    var sel = tag + (el.id ? '#' + el.id : '') + (typeof el.className === 'string' && el.className.trim() ? '.' + el.className.trim().split(/\s+/).slice(0, 2).join('.') : '');
    var font = String(cs.fontFamily || '').split(',')[0].trim().replace(/^["']|["']$/g, '');
    var fgRgb = parseRgb(cs.color || '') || [255, 255, 255];
    var rawBgRgb = parseRgb(cs.backgroundColor || '');
    var effBgRgb = rawBgRgb || resolveBgRgb(el);
    var fgHex = rgbToHex(fgRgb);
    var fgOklch = rgbToOklch(fgRgb);
    var bgHex = rawBgRgb ? rgbToHex(rawBgRgb) : ('transparent (' + rgbToHex(effBgRgb) + ')');
    var bgCopyHex = rgbToHex(effBgRgb);
    var contrast = wcagContrast(fgRgb, effBgRgb);
    var contrastStr = contrast ? (contrast.toFixed(2) + ':1 ' + (contrast >= 7 ? 'AAA' : (contrast >= 4.5 ? 'AA' : 'Low'))) : '—';
    var padStr = cs.paddingTop + ' ' + cs.paddingRight + ' ' + cs.paddingBottom + ' ' + cs.paddingLeft;
    var marStr = cs.marginTop + ' ' + cs.marginRight + ' ' + cs.marginBottom + ' ' + cs.marginLeft;
    var dimStr = Math.round(r.width) + ' × ' + Math.round(r.height);

    hud.style.display = 'block';
    var hx = Math.min(window.innerWidth - 340, Math.max(10, (cx || r.left) + 16));
    var hy = Math.min(window.innerHeight - 310, Math.max(10, (cy || r.bottom) + 16));
    if (!pinned) {{ hud.style.left = hx + 'px'; hud.style.top = hy + 'px'; }}

    hud.textContent = '';
    var hd = document.createElement('div'); hd.className = 'hd';
    var s1 = document.createElement('span'); s1.className = 'sel'; s1.textContent = sel; s1.title = 'Click to copy selector';
    s1.addEventListener('click', function(){{ copyText(sel, s1); }});
    var s2 = document.createElement('span'); s2.className = 'dim'; s2.textContent = dimStr; s2.title = 'Click to copy dimensions';
    s2.addEventListener('click', function(){{ copyText(Math.round(r.width) + 'px × ' + Math.round(r.height) + 'px', s2); }});
    hd.appendChild(s1); hd.appendChild(s2); hud.appendChild(hd);

    var grid = document.createElement('div'); grid.className = 'grid';
    var rows = [
      ['Font', font + ' · ' + cs.fontWeight, null, cs.fontFamily],
      ['Size / LH', cs.fontSize + ' / ' + cs.lineHeight, null, 'font-size: ' + cs.fontSize + '; line-height: ' + cs.lineHeight + ';'],
      ['Spacing', 'ls ' + cs.letterSpacing + ' · rad ' + cs.borderRadius, null, 'letter-spacing: ' + cs.letterSpacing + '; border-radius: ' + cs.borderRadius + ';'],
      ['Padding', padStr, null, padStr],
      ['Margin', marStr, null, marStr],
      ['Color', fgHex + ' · ' + fgOklch, cs.color, fgHex],
      ['Background', bgHex, rawBgRgb ? cs.backgroundColor : bgCopyHex, bgCopyHex],
      ['Contrast', contrastStr, null, contrastStr]
    ];
    for (var i = 0; i < rows.length; i++) {{
      (function(rowData) {{
        var drow = document.createElement('div'); drow.className = 'drow';
        var rk = document.createElement('span'); rk.className = 'k'; rk.textContent = rowData[0];
        var rv = document.createElement('span'); rv.className = 'v'; rv.title = rowData[1];
        if (rowData[2]) {{
          var sw = document.createElement('span'); sw.className = 'sw'; sw.style.background = rowData[2];
          rv.appendChild(sw);
        }}
        rv.appendChild(document.createTextNode(rowData[1]));
        var cp = document.createElement('button'); cp.className = 'cp'; cp.textContent = 'Copy';
        cp.addEventListener('click', function(e){{ e.stopPropagation(); copyText(rowData[3], cp); }});
        drow.appendChild(rk); drow.appendChild(rv); drow.appendChild(cp);
        grid.appendChild(drow);
      }})(rows[i]);
    }}
    hud.appendChild(grid);

    var ed = document.createElement('div'); ed.className = 'ed';
    var fields = [['fontSize', cs.fontSize], ['color', fgHex], ['padding', cs.padding], ['background', bgCopyHex]];
    for (var fi = 0; fi < fields.length; fi++) {{
      (function(prop, val) {{
        var row = document.createElement('div'); row.className = 'ed-row';
        var lbl = document.createElement('span'); lbl.className = 'k'; lbl.style.width = '74px'; lbl.textContent = prop;
        var inp = document.createElement('input'); inp.value = val;
        inp.addEventListener('input', function(){{ if (curEl) curEl.style[prop] = inp.value; }});
        row.appendChild(lbl); row.appendChild(inp); ed.appendChild(row);
      }})(fields[fi][0], fields[fi][1]);
    }}

    function currentComputedPayload() {{
      var live = curEl ? getComputedStyle(curEl) : cs;
      var lr = curEl ? curEl.getBoundingClientRect() : r;
      var lFg = parseRgb(live.color || '') || fgRgb;
      var lBg = parseRgb(live.backgroundColor || '') || effBgRgb;
      return {{
        selector: sel,
        width: Math.round(lr.width),
        height: Math.round(lr.height),
        font_family: live.fontFamily,
        font_size: live.fontSize,
        font_weight: live.fontWeight,
        line_height: live.lineHeight,
        letter_spacing: live.letterSpacing,
        border_radius: live.borderRadius,
        padding: live.paddingTop + ' ' + live.paddingRight + ' ' + live.paddingBottom + ' ' + live.paddingLeft,
        margin: live.marginTop + ' ' + live.marginRight + ' ' + live.marginBottom + ' ' + live.marginLeft,
        color_hex: rgbToHex(lFg),
        color_rgb: live.color,
        color_oklch: rgbToOklch(lFg),
        background_hex: rgbToHex(lBg),
        background_rgb: live.backgroundColor,
        wcag_contrast: contrastStr
      }};
    }}

    var act = document.createElement('div'); act.className = 'ed-row';
    var bCopy = document.createElement('button'); bCopy.className = 'btn acc'; bCopy.textContent = 'Copy CSS';
    bCopy.addEventListener('click', function(){{
      var d = currentComputedPayload();
      var css = '/* ' + d.selector + ' (' + d.width + '×' + d.height + ') */\n'
        + 'font-family: ' + d.font_family + ';\n'
        + 'font-size: ' + d.font_size + ';\n'
        + 'font-weight: ' + d.font_weight + ';\n'
        + 'line-height: ' + d.line_height + ';\n'
        + 'letter-spacing: ' + d.letter_spacing + ';\n'
        + 'color: ' + d.color_hex + ';\n'
        + 'background-color: ' + d.background_hex + ';\n'
        + 'padding: ' + d.padding + ';\n'
        + 'margin: ' + d.margin + ';\n'
        + 'border-radius: ' + d.border_radius + ';';
      copyText(css, bCopy);
    }});
    var bAll = document.createElement('button'); bAll.className = 'btn'; bAll.textContent = 'Copy All';
    bAll.addEventListener('click', function(){{
      var d = currentComputedPayload();
      var txt = [
        'Element: ' + d.selector + ' (' + d.width + ' × ' + d.height + ')',
        'Font: ' + d.font_family + ' · ' + d.font_weight,
        'Size / LH: ' + d.font_size + ' / ' + d.line_height,
        'Spacing: ls ' + d.letter_spacing + ' · radius ' + d.border_radius,
        'Padding: ' + d.padding,
        'Margin: ' + d.margin,
        'Color: ' + d.color_hex + ' | ' + d.color_rgb + ' | ' + d.color_oklch,
        'Background: ' + d.background_hex + ' | ' + d.background_rgb,
        'WCAG Contrast: ' + d.wcag_contrast
      ].join('\n');
      copyText(txt, bAll);
    }});
    var bJson = document.createElement('button'); bJson.className = 'btn'; bJson.textContent = 'Copy JSON';
    bJson.addEventListener('click', function(){{
      copyText(JSON.stringify(currentComputedPayload(), null, 2), bJson);
    }});
    var bUnpin = document.createElement('button'); bUnpin.className = 'btn'; bUnpin.textContent = 'Resume';
    bUnpin.addEventListener('click', function(){{ pinned = false; hud.classList.remove('pinned'); }});
    var bClose = document.createElement('button'); bClose.className = 'btn'; bClose.textContent = 'Close';
    bClose.addEventListener('click', cleanup);
    act.appendChild(bCopy); act.appendChild(bAll); act.appendChild(bJson); act.appendChild(bUnpin); act.appendChild(bClose); ed.appendChild(act);
    hud.appendChild(ed);

    var hint = document.createElement('div'); hint.className = 'hint';
    hint.textContent = pinned ? 'Click any row Copy button or Copy All/CSS/JSON · Esc exits' : 'Click element to pin, copy data & edit · Esc or Ctrl+Shift+X exits';
    hud.appendChild(hint);
  }}

  function onMove(ev) {{
    if (pinned) return;
    var el = document.elementFromPoint(ev.clientX, ev.clientY);
    if (el) renderEl(el, ev.clientX, ev.clientY);
  }}
  function onClick(ev) {{
    if (ev.composedPath && ev.composedPath().indexOf(hud) !== -1) return;
    ev.preventDefault(); ev.stopPropagation();
    pinned = !pinned;
    hud.classList.toggle('pinned', pinned);
    var el = document.elementFromPoint(ev.clientX, ev.clientY);
    if (el) renderEl(el, ev.clientX, ev.clientY);
  }}
  function onKey(ev) {{
    if (ev.key === 'Escape') {{ ev.preventDefault(); cleanup(); }}
  }}
  function cleanup() {{
    window.removeEventListener('mousemove', onMove, true);
    window.removeEventListener('click', onClick, true);
    window.removeEventListener('keydown', onKey, true);
    if (host.parentNode) host.parentNode.removeChild(host);
  }}
  host.__zstudioCleanup = cleanup;
  window.addEventListener('mousemove', onMove, true);
  window.addEventListener('click', onClick, true);
  window.addEventListener('keydown', onKey, true);
  return {{ active: true }};
}})()"#
    )
}

/// Builds a Promise-based Shadow-DOM pixel eyedropper cursor with a live 0ms pixel color preview
/// swatch sampled from the Cairo snapshot image, plus clean click-to-toggle cancel support.
pub fn build_eyedropper_promise_js(
    snapshot_data_uri: Option<&str>,
    bg: &str,
    surface: &str,
    border: &str,
    text: &str,
    muted: &str,
    accent: &str,
) -> String {
    let cfg = json!({
        "bg": bg,
        "surface": surface,
        "border": border,
        "text": text,
        "muted": muted,
        "accent": accent,
        "snap": snapshot_data_uri.unwrap_or(""),
    });
    let cfg_s = serde_json::to_string(&cfg).unwrap_or_else(|_| "{}".into());
    format!(
        r#"new Promise(function(resolve){{
  var C = {cfg_s};
  var prev = document.getElementById('__zstudio_eyedrop_host');
  if (prev && typeof prev.__zstudioEyedropCancel === 'function') {{
    prev.__zstudioEyedropCancel();
    resolve({{ ok: false, cancelled: true }});
    return;
  }}
  var prevCard = document.getElementById('__zstudio_color_card');
  if (prevCard && prevCard.parentNode) prevCard.parentNode.removeChild(prevCard);

  var host = document.createElement('div');
  host.id = '__zstudio_eyedrop_host';
  host.style.cssText = 'position:fixed;inset:0;cursor:crosshair;z-index:2147483646;background:transparent;';
  var sh = host.attachShadow({{ mode: 'open' }});
  var pill = document.createElement('div');
  pill.style.cssText = 'position:fixed;pointer-events:none;background:' + C.bg + ';color:' + C.text + ';border:1px solid ' + C.border + ';border-radius:12px;padding:6px 10px;font:600 11.5px ui-monospace,monospace;box-shadow:0 10px 28px rgba(0,0,0,0.48);display:flex;align-items:center;gap:8px;';
  var swatch = document.createElement('span');
  swatch.style.cssText = 'width:22px;height:22px;border-radius:7px;border:1.5px solid ' + C.border + ';background:' + C.surface + ';flex-shrink:0;box-shadow:inset 0 0 0 1px rgba(255,255,255,0.12);';
  var col = document.createElement('div');
  col.style.cssText = 'display:flex;flex-direction:column;gap:1px;line-height:1.25;';
  var hexLbl = document.createElement('span');
  hexLbl.textContent = 'Hover pixel to preview';
  hexLbl.style.cssText = 'color:' + C.text + ';font-size:11.5px;font-weight:700;';
  var subLbl = document.createElement('span');
  subLbl.textContent = 'Click to pick · Esc or Ctrl+Shift+P off';
  subLbl.style.cssText = 'color:' + C.muted + ';font-size:9.5px;font-weight:500;';
  col.appendChild(hexLbl); col.appendChild(subLbl);
  pill.appendChild(swatch); pill.appendChild(col);
  pill.style.left = '16px'; pill.style.top = '16px';
  sh.appendChild(pill);
  (document.documentElement || document.body).appendChild(host);

  var snapCtx = null;
  var snapW = 0, snapH = 0;
  if (C.snap) {{
    try {{
      var img = new Image();
      img.onload = function() {{
        try {{
          var cv = document.createElement('canvas');
          cv.width = img.naturalWidth || img.width;
          cv.height = img.naturalHeight || img.height;
          var cx = cv.getContext('2d', {{ willReadFrequently: true }});
          if (cx && cv.width > 0 && cv.height > 0) {{
            cx.drawImage(img, 0, 0);
            snapCtx = cx; snapW = cv.width; snapH = cv.height;
          }}
        }} catch(_) {{}}
      }};
      img.src = C.snap;
    }} catch(_) {{}}
  }}

  function toHex2(n) {{ var v = Math.max(0, Math.min(255, n | 0)).toString(16); return v.length < 2 ? '0' + v : v; }}

  function sampleLive(x, y) {{
    if (snapCtx && snapW > 0 && snapH > 0) {{
      try {{
        var sx = snapW / Math.max(1, window.innerWidth);
        var sy = snapH / Math.max(1, window.innerHeight);
        var px = Math.max(0, Math.min(snapW - 1, Math.round(x * sx)));
        var py = Math.max(0, Math.min(snapH - 1, Math.round(y * sy)));
        var d = snapCtx.getImageData(px, py, 1, 1).data;
        return [d[0], d[1], d[2]];
      }} catch(_) {{}}
    }}
    host.style.pointerEvents = 'none';
    var el = document.elementFromPoint(x, y);
    host.style.pointerEvents = 'auto';
    while (el && el.nodeType === 1) {{
      var bg = getComputedStyle(el).backgroundColor || '';
      var i = bg.indexOf('('), j = bg.indexOf(')');
      if (i > 0 && j > i) {{
        var p = bg.slice(i + 1, j).split(',');
        var a = p.length >= 4 ? parseFloat(p[3]) : 1;
        if (p.length >= 3 && (isNaN(a) || a > 0.05)) {{
          return [parseInt(p[0], 10) || 0, parseInt(p[1], 10) || 0, parseInt(p[2], 10) || 0];
        }}
      }}
      el = el.parentElement;
    }}
    return null;
  }}

  var settled = false;
  function done(val) {{
    if (settled) return;
    settled = true;
    window.removeEventListener('mousemove', onMove, true);
    window.removeEventListener('click', onClick, true);
    window.removeEventListener('keydown', onKey, true);
    if (host.parentNode) host.parentNode.removeChild(host);
    resolve(val);
  }}
  host.__zstudioEyedropCancel = function() {{ done({{ ok: false, cancelled: true }}); }};

  function onMove(ev) {{
    var x = ev.clientX, y = ev.clientY;
    pill.style.left = Math.min(window.innerWidth - 235, Math.max(10, x + 16)) + 'px';
    pill.style.top = Math.min(window.innerHeight - 58, Math.max(10, y + 16)) + 'px';
    var rgb = sampleLive(x, y);
    if (rgb) {{
      var hex = '#' + toHex2(rgb[0]) + toHex2(rgb[1]) + toHex2(rgb[2]);
      swatch.style.background = hex;
      hexLbl.textContent = hex + '  rgb(' + rgb[0] + ', ' + rgb[1] + ', ' + rgb[2] + ')';
    }} else {{
      hexLbl.textContent = Math.round(x) + ', ' + Math.round(y);
    }}
    subLbl.textContent = Math.round(x) + ', ' + Math.round(y) + ' · Click to pick · Esc off';
  }}
  function onClick(ev) {{
    ev.preventDefault(); ev.stopPropagation();
    done({{ ok: true, x: ev.clientX, y: ev.clientY, dpr: window.devicePixelRatio || 1 }});
  }}
  function onKey(ev) {{
    if (ev.key === 'Escape') {{ ev.preventDefault(); done({{ ok: false, cancelled: true }}); }}
  }}
  window.addEventListener('mousemove', onMove, true);
  window.addEventListener('click', onClick, true);
  window.addEventListener('keydown', onKey, true);
}})"#
    )
}

/// Builds a sleek Shadow-DOM floating card immediately shown after picking a pixel color,
/// allowing 1-click copy of `HEX`, `RGB`, `HSL`, and CSS Color 4 `OKLCH` plus WCAG contrast readout.
pub fn build_picked_color_popover_js(
    bd: &ColorBreakdown,
    x: f64,
    y: f64,
    bg: &str,
    surface: &str,
    border: &str,
    text: &str,
    muted: &str,
    accent: &str,
) -> String {
    let payload = json!({
        "hex": bd.hex,
        "rgb": bd.rgb,
        "hsl": bd.hsl,
        "oklch": bd.oklch,
        "contrast_dark": bd.contrast_on_dark,
        "contrast_light": bd.contrast_on_light,
        "x": x,
        "y": y,
        "bg": bg,
        "surface": surface,
        "border": border,
        "text": text,
        "muted": muted,
        "accent": accent,
    });
    let payload_s = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".into());
    format!(
        r#"(function(){{
  var D = {payload_s};
  var ID = '__zstudio_color_card';
  var prev = document.getElementById(ID);
  if (prev && prev.parentNode) prev.parentNode.removeChild(prev);

  var host = document.createElement('div');
  host.id = ID;
  host.style.cssText = 'position:fixed;inset:0;pointer-events:none;z-index:2147483646;';
  var sh = host.attachShadow({{ mode: 'open' }});
  var st = document.createElement('style');
  st.textContent = ''
    + '*{{box-sizing:border-box;font-family:system-ui,-apple-system,sans-serif;}}'
    + '.card{{position:fixed;width:296px;background:' + D.bg + ';color:' + D.text + ';border:1px solid ' + D.accent + ';border-radius:12px;padding:10px 12px;box-shadow:0 14px 36px rgba(0,0,0,0.52);pointer-events:auto;}}'
    + '.top{{display:flex;align-items:center;gap:10px;margin-bottom:8px;}}'
    + '.sw{{width:34px;height:34px;border-radius:9px;border:1px solid ' + D.border + ';background:' + D.hex + ';flex-shrink:0;}}'
    + '.meta{{flex:1;min-width:0;}}'
    + '.hex{{font:700 13.5px ui-monospace,monospace;color:' + D.text + ';}}'
    + '.wcag{{font:500 10px ui-monospace,monospace;color:' + D.muted + ';margin-top:2px;}}'
    + '.xbtn{{background:' + D.surface + ';color:' + D.muted + ';border:1px solid ' + D.border + ';border-radius:7px;padding:2px 7px;font-size:11px;cursor:pointer;}}'
    + '.xbtn:hover{{color:' + D.text + ';border-color:' + D.accent + ';}}'
    + '.rows{{display:flex;flex-direction:column;gap:4px;}}'
    + '.row{{display:grid;grid-template-columns:46px 1fr auto;gap:6px;align-items:center;padding:4px 6px;border-radius:7px;background:' + D.surface + ';border:1px solid ' + D.border + ';}}'
    + '.lbl{{font:600 10px ui-monospace,monospace;color:' + D.muted + ';}}'
    + '.val{{font:500 11px ui-monospace,monospace;color:' + D.text + ';overflow:hidden;text-overflow:ellipsis;white-space:nowrap;}}'
    + '.cp{{background:' + D.bg + ';color:' + D.text + ';border:1px solid ' + D.border + ';border-radius:6px;padding:2px 7px;font:600 10px ui-monospace,monospace;cursor:pointer;}}'
    + '.cp:hover,.cp.ok{{border-color:' + D.accent + ';color:' + D.accent + ';}}'
    + '.ft{{margin-top:7px;font-size:10px;color:' + D.muted + ';}}';
  sh.appendChild(st);

  var card = document.createElement('div');
  card.className = 'card';
  card.style.left = Math.min(window.innerWidth - 310, Math.max(12, D.x + 14)) + 'px';
  card.style.top = Math.min(window.innerHeight - 236, Math.max(12, D.y + 14)) + 'px';

  function copyVal(str, btn) {{
    var ok = function() {{
      btn.textContent = 'Copied'; btn.classList.add('ok');
      setTimeout(function(){{ btn.textContent = 'Copy'; btn.classList.remove('ok'); }}, 1000);
    }};
    var fb = function() {{
      try {{
        var ta = document.createElement('textarea');
        ta.value = str; ta.style.cssText = 'position:fixed;left:-9999px;top:0;opacity:0;';
        document.body.appendChild(ta); ta.focus(); ta.select();
        document.execCommand('copy'); document.body.removeChild(ta);
      }} catch(_) {{}}
      ok();
    }};
    if (navigator.clipboard && navigator.clipboard.writeText) {{
      navigator.clipboard.writeText(str).then(ok, fb);
    }} else {{ fb(); }}
  }}

  var top = document.createElement('div'); top.className = 'top';
  var sw = document.createElement('div'); sw.className = 'sw';
  var meta = document.createElement('div'); meta.className = 'meta';
  var hx = document.createElement('div'); hx.className = 'hex'; hx.textContent = D.hex;
  var wc = document.createElement('div'); wc.className = 'wcag';
  wc.textContent = 'Dark ' + D.contrast_dark + ':1 · Light ' + D.contrast_light + ':1';
  meta.appendChild(hx); meta.appendChild(wc);
  var xb = document.createElement('button'); xb.className = 'xbtn'; xb.textContent = 'Close';
  xb.addEventListener('click', cleanup);
  top.appendChild(sw); top.appendChild(meta); top.appendChild(xb);
  card.appendChild(top);

  var rows = document.createElement('div'); rows.className = 'rows';
  [['HEX', D.hex], ['RGB', D.rgb], ['HSL', D.hsl], ['OKLCH', D.oklch]].forEach(function(pair) {{
    var r = document.createElement('div'); r.className = 'row';
    var l = document.createElement('span'); l.className = 'lbl'; l.textContent = pair[0];
    var v = document.createElement('span'); v.className = 'val'; v.textContent = pair[1]; v.title = pair[1];
    var b = document.createElement('button'); b.className = 'cp'; b.textContent = pair[0] === 'HEX' ? 'Copied' : 'Copy';
    if (pair[0] === 'HEX') b.classList.add('ok');
    b.addEventListener('click', function(){{ copyVal(pair[1], b); }});
    r.appendChild(l); r.appendChild(v); r.appendChild(b); rows.appendChild(r);
  }});
  card.appendChild(rows);
  var ft = document.createElement('div'); ft.className = 'ft';
  ft.textContent = 'HEX copied · Click any format to copy · Esc closes';
  card.appendChild(ft);

  sh.appendChild(card);
  (document.documentElement || document.body).appendChild(host);

  function onDown(ev) {{
    if (ev.composedPath && ev.composedPath().indexOf(card) !== -1) return;
    cleanup();
  }}
  function onKey(ev) {{
    if (ev.key === 'Escape') cleanup();
  }}
  function cleanup() {{
    window.removeEventListener('mousedown', onDown, true);
    window.removeEventListener('keydown', onKey, true);
    if (host.parentNode) host.parentNode.removeChild(host);
  }}
  setTimeout(function(){{
    window.addEventListener('mousedown', onDown, true);
    window.addEventListener('keydown', onKey, true);
  }}, 120);
}})()"#
    )
}

/// Builds an async Promise script that smoothly auto-scrolls the active page before a full-page
/// screenshot so lazy-loaded images, `IntersectionObserver` reveals, Framer Motion `whileInView`,
/// GSAP ScrollTrigger, AOS/WOW animations, and finite CSS entrance transitions all trigger and
/// stay locked visible while scrolling back to `y = 0` for capture.
pub fn build_fullpage_autoscroll_prep_js(
    max_height_px: u32,
    max_steps: u32,
    step_delay_ms: u32,
) -> String {
    let max_h = match max_height_px {
        0 => ZBROWSER_FULLPAGE_AUTOSCROLL_MAX_HEIGHT_PX,
        v => v.min(60_000),
    };
    let steps = match max_steps {
        0 => ZBROWSER_FULLPAGE_AUTOSCROLL_MAX_STEPS,
        v => v.min(80),
    };
    let delay = match step_delay_ms {
        0 => ZBROWSER_FULLPAGE_AUTOSCROLL_STEP_DELAY_MS,
        v => v.min(600),
    };
    format!(
        r#"(async function(){{
  var docEl = document.documentElement;
  var body = document.body;
  if (!docEl) return {{ ok: true, steps: 0 }};

  var origX = window.scrollX || 0;
  var origY = window.scrollY || 0;
  var origScrollBehavior = docEl.style.scrollBehavior || '';
  var locked = [];
  var lockedSet = typeof WeakSet !== 'undefined' ? new WeakSet() : null;

  var lockStyle = document.getElementById('__zstudio_cap_lock');
  if (!lockStyle) {{
    lockStyle = document.createElement('style');
    lockStyle.id = '__zstudio_cap_lock';
    lockStyle.textContent = '[data-zcap-lock="1"]{{opacity:1 !important;visibility:visible !important;transition:none !important;animation-play-state:paused !important;}}'
      + '[data-zcap-untf="1"]{{transform:none !important;}}';
    (document.head || docEl).appendChild(lockStyle);
  }}

  function lockVisible(el, clearTransform) {{
    if (!el || el.nodeType !== 1) return;
    if (lockedSet && lockedSet.has(el)) {{
      if (clearTransform) el.setAttribute('data-zcap-untf', '1');
      return;
    }}
    if (lockedSet) lockedSet.add(el);
    locked.push(el);
    el.setAttribute('data-zcap-lock', '1');
    if (clearTransform) el.setAttribute('data-zcap-untf', '1');
  }}

  function wakeLazyImages() {{
    var imgs = document.querySelectorAll('img');
    for (var i = 0; i < imgs.length && i < 240; i++) {{
      var im = imgs[i];
      try {{
        if (im.loading === 'lazy') im.loading = 'eager';
        var ds = im.getAttribute('data-src') || im.getAttribute('data-lazy-src') || im.getAttribute('data-original');
        if (ds && (!im.getAttribute('src') || im.getAttribute('src').indexOf('data:image/gif') === 0 || im.getAttribute('src').indexOf('data:image/svg+xml') === 0)) {{
          im.src = ds;
        }}
        var dss = im.getAttribute('data-srcset') || im.getAttribute('data-lazy-srcset');
        if (dss && !im.getAttribute('srcset')) im.srcset = dss;
      }} catch(_) {{}}
    }}
  }}

  function finishEntranceAnimations() {{
    if (typeof document.getAnimations !== 'function') return;
    try {{
      var anims = document.getAnimations();
      for (var i = 0; i < anims.length && i < 200; i++) {{
        var a = anims[i];
        var eff = a && a.effect && typeof a.effect.getComputedTiming === 'function' ? a.effect.getComputedTiming() : null;
        if (eff && eff.iterations !== Infinity && Number(eff.activeDuration || 0) > 0 && Number(eff.activeDuration || 0) <= 5000) {{
          try {{ a.finish(); }} catch(_) {{}}
        }}
      }}
    }} catch(_) {{}}
  }}

  function lockInViewportRevealed() {{
    var vh = window.innerHeight || 800;
    var candidates = document.querySelectorAll('section, article, main > *, [data-aos], [data-sal], [data-scroll], [data-reveal], .wow, .aos-init, [style*="opacity"], [style*="transform"]');
    for (var i = 0; i < candidates.length && i < 320; i++) {{
      var el = candidates[i];
      if (!el || el.id === '__zbrowser_frame_corners' || el.id === '__zbrowser_overlay_host') continue;
      try {{
        var r = el.getBoundingClientRect();
        if (r.width < 2 || r.height < 2) continue;
        if (r.bottom < -40 || r.top > vh + 40) continue;
        var cs = getComputedStyle(el);
        if (cs.display === 'none') continue;
        var op = parseFloat(cs.opacity);
        var hasRevealHook = el.hasAttribute('data-aos') || el.hasAttribute('data-sal') || el.hasAttribute('data-scroll')
          || el.hasAttribute('data-reveal') || (el.classList && (el.classList.contains('wow') || el.classList.contains('aos-init')));
        var hasOpacityStyle = (el.getAttribute('style') || '').indexOf('opacity') !== -1;
        if ((hasRevealHook || hasOpacityStyle) && (isNaN(op) || op >= 0.01 || hasRevealHook)) {{
          lockVisible(el, hasRevealHook);
        }}
      }} catch(_) {{}}
    }}
  }}

  function waitFrame(ms) {{
    return new Promise(function(res) {{
      setTimeout(function() {{
        requestAnimationFrame(function() {{ requestAnimationFrame(res); }});
      }}, ms);
    }});
  }}

  window.__zstudioCaptureState = {{
    origX: origX,
    origY: origY,
    origScrollBehavior: origScrollBehavior,
    locked: locked
  }};

  docEl.style.scrollBehavior = 'auto';
  wakeLazyImages();

  var vh = Math.max(240, window.innerHeight || 800);
  var stepPx = Math.max(180, Math.round(vh * 0.72));
  var totalH = Math.min({max_h}, Math.max(docEl.scrollHeight || 0, body ? (body.scrollHeight || 0) : 0));
  var count = 0;

  for (var y = 0; y < totalH && count < {steps}; y += stepPx) {{
    window.scrollTo(0, y);
    window.dispatchEvent(new Event('scroll'));
    count += 1;
    await waitFrame({delay});
    finishEntranceAnimations();
    lockInViewportRevealed();
    totalH = Math.min({max_h}, Math.max(docEl.scrollHeight || 0, body ? (body.scrollHeight || 0) : 0));
  }}
  if (totalH > vh) {{
    window.scrollTo(0, Math.max(0, totalH - vh));
    window.dispatchEvent(new Event('scroll'));
    await waitFrame({delay});
    finishEntranceAnimations();
    lockInViewportRevealed();
  }}

  wakeLazyImages();
  try {{
    var decodePromises = [];
    var imgs = document.querySelectorAll('img');
    for (var ii = 0; ii < imgs.length && decodePromises.length < 40; ii++) {{
      if (imgs[ii].src && !imgs[ii].complete && typeof imgs[ii].decode === 'function') {{
        decodePromises.push(imgs[ii].decode().catch(function(){{}}));
      }}
    }}
    if (decodePromises.length) {{
      await Promise.race([
        Promise.all(decodePromises),
        new Promise(function(r){{ setTimeout(r, 450); }})
      ]);
    }}
  }} catch(_) {{}}

  window.scrollTo(0, 0);
  window.dispatchEvent(new Event('scroll'));
  await waitFrame(60);
  return {{ ok: true, steps: count, scroll_height: totalH, locked_nodes: locked.length }};
}})()"#
    )
}

/// Restores original scroll position, `scroll-behavior`, and any temporarily locked reveal styles
/// immediately after an auto-scroll full-page screenshot completes.
pub const FULLPAGE_AUTOSCROLL_RESTORE_JS: &str = r#"(function(){
  var st = window.__zstudioCaptureState;
  if (!st) return false;
  delete window.__zstudioCaptureState;
  try {
    var list = st.locked || [];
    for (var i = 0; i < list.length; i++) {
      var el = list[i];
      if (!el || !el.removeAttribute) continue;
      el.removeAttribute('data-zcap-lock');
      el.removeAttribute('data-zcap-untf');
    }
    var lockStyle = document.getElementById('__zstudio_cap_lock');
    if (lockStyle && lockStyle.parentNode) lockStyle.parentNode.removeChild(lockStyle);
    if (document.documentElement) {
      document.documentElement.style.scrollBehavior = st.origScrollBehavior || '';
    }
    window.scrollTo(st.origX || 0, st.origY || 0);
  } catch(_) {}
  return true;
})()"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_parser_oklch_and_wcag_contrast_are_accurate() {
        let vermilion = parse_css_color("#ea5829").expect("parse hex");
        assert_eq!(vermilion, RgbColor::new(234, 88, 41));
        assert_eq!(vermilion.to_hex(), "#ea5829");
        assert_eq!(parse_css_color("rgb(234, 88, 41)"), Some(vermilion));
        assert_eq!(parse_css_color("rgba(0, 0, 0, 0)"), None);

        let (l, c, h) = vermilion.to_oklch();
        assert!((60.0..=70.0).contains(&l), "L={l}");
        assert!((0.17..=0.23).contains(&c), "C={c}");
        assert!((30.0..=45.0).contains(&h), "H={h}");

        let white = RgbColor::new(255, 255, 255);
        let black = RgbColor::new(0, 0, 0);
        assert!((white.wcag_contrast_ratio(black) - 21.0).abs() < 0.05);

        let hsl_blue = parse_css_color("hsl(240 100% 50%)").expect("parse hsl");
        assert_eq!(hsl_blue, RgbColor::new(0, 0, 255));
    }

    #[test]
    fn tech_detector_identifies_frameworks_css_and_infra_without_regex() {
        let signals = json!({
            "url": "https://example.dev",
            "generator": "Astro v5.0",
            "globals": ["__NEXT_DATA__", "posthog"],
            "scripts": ["https://example.dev/_next/static/chunks/app.js", "https://js.stripe.com/v3/"],
            "links": ["https://fonts.googleapis.com/css2?family=Inter"],
            "html_attrs": ["data-radix-popper-content-wrapper"],
            "css_hints": ["--tw-ring-color", "--bg"],
            "class_sample": "flex items-center"
        });
        let report = detect_tech_stack(&signals);
        let names: Vec<&str> = report.technologies.iter().map(|t| t.name.as_str()).collect();
        assert!(names.contains(&"Next.js"));
        assert!(names.contains(&"Astro"));
        assert!(names.contains(&"Tailwind CSS"));
        assert!(names.contains(&"Radix UI"));
        assert!(names.contains(&"Stripe"));
        assert!(names.contains(&"PostHog"));
        assert!(names.contains(&"Google Fonts"));
    }

    #[test]
    fn seo_auditor_scores_and_flags_missing_meta_and_heading_skips() {
        let raw = json!({
            "url": "https://example.com",
            "title": "Short",
            "description": "",
            "canonical": "",
            "robots": "noindex, nofollow",
            "lang": "",
            "viewport": "",
            "word_count": 420,
            "headings": [
                { "level": 1, "text": "Main" },
                { "level": 3, "text": "Skipped H2" }
            ],
            "og": {},
            "twitter": {},
            "json_ld_types": ["Organization"],
            "images_total": 4,
            "images_missing_alt": 2,
            "links_internal": 10,
            "links_external": 3,
            "links_nofollow": 1
        });
        let report = analyze_seo_signals(&raw);
        assert!(report.score < 50);
        let codes: Vec<&str> = report.issues.iter().map(|i| i.code.as_str()).collect();
        assert!(codes.contains(&"title_length"));
        assert!(codes.contains(&"missing_description"));
        assert!(codes.contains(&"robots_noindex"));
        assert!(codes.contains(&"heading_level_skip"));
        assert!(codes.contains(&"images_missing_alt"));
    }

    #[test]
    fn asset_extractor_deduplicates_filters_and_sanitizes_filenames() {
        let raw = json!({
            "url": "https://example.com",
            "assets": [
                { "kind": "img", "url": "https://cdn.example.com/hero-banner.webp?w=1200", "width": 1200, "height": 630, "alt": "Hero" },
                { "kind": "img", "url": "https://cdn.example.com/hero-banner.webp?w=1200", "width": 1200, "height": 630, "alt": "Dup" },
                { "kind": "img", "url": "https://cdn.example.com/tiny.png", "width": 16, "height": 16, "alt": "" },
                { "kind": "inline_svg", "url": "", "width": 24, "height": 24, "alt": "Logo", "inline_svg": "<svg viewBox='0 0 24 24'><circle cx='12' cy='12' r='10'/></svg>" }
            ]
        });
        let report = analyze_page_assets(&raw, None, 100);
        assert_eq!(report.total_found, 3);
        assert_eq!(report.returned, 2); // hero + inline_svg (tiny filtered out by min_width)
        assert_eq!(report.assets[0].suggested_filename, "hero-banner.webp");
        assert_eq!(report.assets[1].format, "svg");
        assert!(!sanitize_asset_filename("https://x.test/../../etc/passwd.png", "png", 0).contains(".."));
    }

    #[test]
    fn reverse_image_search_and_proxy_validators_enforce_safe_schemes() {
        let url = build_reverse_image_search_url("google_lens", "https://example.com/pic.png?a=1&b=2")
            .expect("valid image url");
        assert!(url.starts_with("https://lens.google.com/uploadbyurl?url=https%3A%2F%2F"));
        assert!(build_reverse_image_search_url("tineye", "file:///etc/passwd").is_none());

        assert_eq!(parse_network_proxy_spec("").expect("empty"), NetworkProxySpec::SystemDefault);
        assert_eq!(parse_network_proxy_spec("direct").expect("direct"), NetworkProxySpec::DirectNoProxy);
        assert_eq!(
            parse_network_proxy_spec("socks5://127.0.0.1:1080").expect("socks5"),
            NetworkProxySpec::Custom("socks5://127.0.0.1:1080".into())
        );
        assert!(parse_network_proxy_spec("ftp://evil.com:21").is_err());
        assert!(parse_network_proxy_spec("http://bad host:8080").is_err());
    }

    #[test]
    fn studio_overlays_bulk_folder_and_autoscroll_scripts_are_well_formed() {
        assert_eq!(
            sanitize_bulk_folder_name("https://Example.COM:8443/gallery/page", 12345),
            "zenko-assets-example.com-12345"
        );
        let hover = build_hover_inspector_toggle_js("#0a0a0b", "#141417", "#2a2a30", "#f4f4f6", "#888", "#ea5829");
        assert!(hover.contains("Copy All") && hover.contains("Copy JSON") && hover.contains("rgbToOklch"));

        let eye = build_eyedropper_promise_js(Some("data:image/png;base64,AA=="), "#0a0a0b", "#141417", "#2a2a30", "#f4f4f6", "#888", "#ea5829");
        assert!(eye.contains("__zstudioEyedropCancel") && eye.contains("getImageData"));

        let bd = RgbColor::new(0xEA, 0x58, 0x29).breakdown();
        let pop = build_picked_color_popover_js(&bd, 120.0, 80.0, "#0a0a0b", "#141417", "#2a2a30", "#f4f4f6", "#888", "#ea5829");
        assert!(pop.contains("#ea5829") && pop.contains("OKLCH") && pop.contains("HSL"));

        let prep = build_fullpage_autoscroll_prep_js(0, 0, 0);
        assert!(prep.contains("window.__zstudioCaptureState") && prep.contains("getAnimations"));
        assert!(FULLPAGE_AUTOSCROLL_RESTORE_JS.contains("__zstudioCaptureState"));
    }
}
