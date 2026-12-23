//! AI Studio & User Customization Store (`custom_studio.json`) + jailed binary asset storage
//! (`~/.zenko/assets/{images,fonts}/`) served natively over `zenko://asset/...`.
//!
//! Enables both humans and ANY AI agent (via `BrowserManager::customize`, `~/.zenko/zenko-browser.sock`,
//! or `zenko-browser customize`) to create, customize, import, and live-apply:
//! - Custom visual/animated home widgets (`cw_*`) rendered in strictly sandboxed iframes
//! - Custom generated/imported animated backgrounds (`cbg_*`) for `zenko://home` & browser shell
//! - Custom imported fonts (`cfont_*`, `.woff2`/`.woff`/`.ttf`/`.otf` or CSS stacks)
//! - Custom vector icon packs (`cicon_*`, sanitized SVG primitives rendered in Web + GTK3 Cairo)
//! - Native local/uploaded/remote background images (`zenko://asset/images/...`, up to 16 MB)

use crate::constants::{
    ZBROWSER_ASSET_FONT_MAX_BYTES, ZBROWSER_ASSET_IMAGE_MAX_BYTES, ZBROWSER_ASSET_URI_PREFIX,
    ZBROWSER_ASSETS_DIR_NAME, ZBROWSER_CUSTOM_BACKGROUNDS_MAX, ZBROWSER_CUSTOM_BG_ID_PREFIX,
    ZBROWSER_CUSTOM_CODE_MAX_BYTES, ZBROWSER_CUSTOM_FONT_ID_PREFIX, ZBROWSER_CUSTOM_FONTS_MAX,
    ZBROWSER_CUSTOM_ICON_ID_PREFIX, ZBROWSER_CUSTOM_ICON_PACKS_MAX, ZBROWSER_CUSTOM_STUDIO_FILENAME,
    ZBROWSER_CUSTOM_WIDGET_ID_PREFIX, ZBROWSER_CUSTOM_WIDGETS_MAX,
};
use crate::history::current_utc_rfc3339;
use crate::registry::find_font_preset;
use crate::vault::write_owner_only_atomic;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Validates a custom entity identifier (`[a-z0-9_-]`) carrying an expected namespace prefix
/// (`cw_`, `cbg_`, `cfont_`, `cicon_`).
pub fn is_valid_custom_id(raw: &str, prefix: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.len() <= prefix.len() || trimmed.len() > 64 || !trimmed.starts_with(prefix) {
        return false;
    }
    trimmed[prefix.len()..]
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// Normalizes any human/AI-supplied ID or title into a safe lowercase slug prefixed with `prefix`.
pub fn normalize_custom_id(raw: &str, prefix: &str, fallback_slug: &str) -> String {
    let mut slug = String::with_capacity(48);
    let stripped = raw.trim().to_ascii_lowercase();
    let body = stripped.strip_prefix(prefix).unwrap_or(&stripped);
    let mut prev_sep = true;
    for b in body.bytes() {
        if b.is_ascii_lowercase() || b.is_ascii_digit() {
            slug.push(b as char);
            prev_sep = false;
        } else if matches!(b, b'_' | b'-' | b' ' | b'.' | b':') && !prev_sep && slug.len() < 44 {
            slug.push('_');
            prev_sep = true;
        }
        if slug.len() >= 48 {
            break;
        }
    }
    let trimmed = slug.trim_matches('_');
    let final_body = match trimmed.is_empty() {
        true => fallback_slug,
        false => trimmed,
    };
    format!("{prefix}{final_body}")
}

fn truncate_clean_text(raw: &str, max_chars: usize) -> String {
    raw.trim()
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .take(max_chars)
        .collect()
}

fn truncate_code_bytes(raw: &str, max_bytes: usize) -> String {
    if raw.len() <= max_bytes {
        return raw.to_string();
    }
    let cut = raw.floor_char_boundary(max_bytes);
    raw[..cut].to_string()
}

/// Sanitizes SVG inner primitives (for custom widget icons & custom icon packs) deterministically
/// without regex: strips dangerous elements (`<script`, `<foreignObject`, `<image`, `<use`,
/// `<iframe`, `<style`) and event/URL vectors (`javascript:`, `on*=`) while keeping clean vector
/// primitives (`<path>`, `<circle>`, `<rect>`, `<line>`, `<polyline>`, `<polygon>`, `<ellipse>`, `<g>`).
pub fn sanitize_svg_inner_markup(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 16_384 {
        return String::new();
    }
    let lc = trimmed.to_ascii_lowercase();
    for forbidden in [
        "<script",
        "</script",
        "<foreignobject",
        "<iframe",
        "<object",
        "<embed",
        "<image",
        "<use",
        "<style",
        "javascript:",
        "vbscript:",
        "data:text/html",
        "onload=",
        "onerror=",
        "onclick=",
        "onmouseover=",
        "onfocus=",
        "href=",
        "xlink:href",
    ] {
        if lc.contains(forbidden) {
            return String::new();
        }
    }
    // Also reject any `<tag ... onXXX=` pattern deterministically.
    let bytes = lc.as_bytes();
    for i in 0..bytes.len().saturating_sub(4) {
        if matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r')
            && bytes[i + 1] == b'o'
            && bytes[i + 2] == b'n'
            && bytes[i + 3].is_ascii_alphabetic()
        {
            let mut j = i + 3;
            while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                j += 1;
            }
            while j < bytes.len() && matches!(bytes[j], b' ' | b'\t') {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'=' {
                return String::new();
            }
        }
    }
    trimmed.to_string()
}

fn default_widget_height() -> u16 {
    220
}
fn default_col_span() -> u8 {
    1
}
fn default_author() -> String {
    "ai".to_string()
}
fn default_layer_color() -> String {
    "accent".to_string()
}
fn default_layer_alpha() -> f64 {
    0.16
}
fn default_layer_speed() -> f64 {
    0.6
}
fn default_layer_count() -> u8 {
    6
}
fn default_layer_scale() -> f64 {
    1.0
}
fn default_bg_target() -> String {
    "both".to_string()
}
fn default_stroke_width() -> String {
    "1.75".to_string()
}
fn default_linecap() -> String {
    "round".to_string()
}
fn default_linejoin() -> String {
    "round".to_string()
}
fn default_font_tracking() -> String {
    "-0.01em".to_string()
}

/// Custom visual/animated home widget authored by an AI agent or human user.
/// Executed strictly inside a sandboxed `<iframe sandbox="allow-scripts">` with live 60/30/10
/// theme inheritance and live `data` updates via `postMessage`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomWidgetSpec {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon_svg: String,
    #[serde(default)]
    pub html: String,
    #[serde(default)]
    pub css: String,
    #[serde(default)]
    pub script: String,
    #[serde(default)]
    pub data: Value,
    #[serde(default = "default_widget_height")]
    pub height_px: u16,
    #[serde(default = "default_col_span")]
    pub col_span: u8,
    #[serde(default = "default_author")]
    pub author: String,
    #[serde(default)]
    pub updated_at: String,
}

impl CustomWidgetSpec {
    #[must_use]
    pub fn sanitized(&self) -> Self {
        let id_src = match self.id.trim().is_empty() {
            true => self.label.as_str(),
            false => self.id.as_str(),
        };
        let id = normalize_custom_id(id_src, ZBROWSER_CUSTOM_WIDGET_ID_PREFIX, "widget");
        let label = {
            let l = truncate_clean_text(&self.label, 48);
            match l.is_empty() {
                true => id.clone(),
                false => l,
            }
        };
        let category = {
            let c = truncate_clean_text(&self.category, 24);
            match c.is_empty() {
                true => "AI Studio".to_string(),
                false => c,
            }
        };
        let description = truncate_clean_text(&self.description, 160);
        let icon_svg = sanitize_svg_inner_markup(&self.icon_svg);
        let html = truncate_code_bytes(&self.html, ZBROWSER_CUSTOM_CODE_MAX_BYTES);
        let css = truncate_code_bytes(&self.css, ZBROWSER_CUSTOM_CODE_MAX_BYTES / 2);
        let script = truncate_code_bytes(&self.script, ZBROWSER_CUSTOM_CODE_MAX_BYTES);
        let height_px = self.height_px.clamp(110, 440);
        let col_span = match self.col_span {
            2 => 2,
            _ => 1,
        };
        let author = match self.author.trim().eq_ignore_ascii_case("user") {
            true => "user".to_string(),
            false => "ai".to_string(),
        };
        let updated_at = match self.updated_at.trim().is_empty() {
            true => current_utc_rfc3339(),
            false => truncate_clean_text(&self.updated_at, 40),
        };
        Self {
            id,
            label,
            category,
            description,
            icon_svg,
            html,
            css,
            script,
            data: self.data.clone(),
            height_px,
            col_span,
            author,
            updated_at,
        }
    }
}

/// Declarative parametric animation layer rendered natively in Linux GTK3 Cairo and
/// macOS/Windows Canvas2D for AI-generated browser shell animations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShellAnimLayer {
    #[serde(default)]
    pub kind: String,
    #[serde(default = "default_layer_color")]
    pub color: String,
    #[serde(default = "default_layer_alpha")]
    pub alpha: f64,
    #[serde(default = "default_layer_speed")]
    pub speed: f64,
    #[serde(default = "default_layer_count")]
    pub count: u8,
    #[serde(default = "default_layer_scale")]
    pub scale: f64,
    #[serde(default)]
    pub angle_deg: f64,
}

impl ShellAnimLayer {
    #[must_use]
    pub fn sanitized(&self) -> Self {
        let kind = match self.kind.trim().to_ascii_lowercase().as_str() {
            "wave" | "waves" => "wave",
            "particles" | "stars" | "dots" => "particles",
            "beam" | "sweep" | "rays" => "beam",
            "grid" | "scan" => "grid",
            _ => "orb",
        }
        .to_string();
        let raw_col = self.color.trim().to_ascii_lowercase();
        let color = match raw_col.as_str() {
            "accent" | "text" | "surface" | "muted" | "border" => raw_col,
            _ if raw_col.len() == 7
                && raw_col.starts_with('#')
                && raw_col.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit) =>
            {
                raw_col
            }
            _ => "accent".to_string(),
        };
        Self {
            kind,
            color,
            alpha: match self.alpha.is_finite() {
                true => self.alpha.clamp(0.02, 0.85),
                false => default_layer_alpha(),
            },
            speed: match self.speed.is_finite() {
                true => self.speed.clamp(0.05, 4.0),
                false => default_layer_speed(),
            },
            count: self.count.clamp(1, 64),
            scale: match self.scale.is_finite() {
                true => self.scale.clamp(0.2, 3.0),
                false => default_layer_scale(),
            },
            angle_deg: match self.angle_deg.is_finite() {
                true => self.angle_deg.rem_euclid(360.0),
                false => 0.0,
            },
        }
    }
}

/// Custom generated or imported animated background for `zenko://home` and/or browser shell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomBackgroundSpec {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_bg_target")]
    pub target: String,
    #[serde(default)]
    pub html: String,
    #[serde(default)]
    pub css: String,
    #[serde(default)]
    pub script: String,
    #[serde(default)]
    pub shell_layers: Vec<ShellAnimLayer>,
    #[serde(default = "default_author")]
    pub author: String,
    #[serde(default)]
    pub updated_at: String,
}

impl CustomBackgroundSpec {
    #[must_use]
    pub fn sanitized(&self) -> Self {
        let id_src = match self.id.trim().is_empty() {
            true => self.label.as_str(),
            false => self.id.as_str(),
        };
        let id = normalize_custom_id(id_src, ZBROWSER_CUSTOM_BG_ID_PREFIX, "bg");
        let label = {
            let l = truncate_clean_text(&self.label, 48);
            match l.is_empty() {
                true => id.clone(),
                false => l,
            }
        };
        let category = {
            let c = truncate_clean_text(&self.category, 24);
            match c.is_empty() {
                true => "Custom".to_string(),
                false => c,
            }
        };
        let target = match self.target.trim().to_ascii_lowercase().as_str() {
            "home" => "home",
            "shell" => "shell",
            _ => "both",
        }
        .to_string();
        let shell_layers: Vec<ShellAnimLayer> = self
            .shell_layers
            .iter()
            .take(8)
            .map(ShellAnimLayer::sanitized)
            .collect();
        let author = match self.author.trim().eq_ignore_ascii_case("user") {
            true => "user".to_string(),
            false => "ai".to_string(),
        };
        let updated_at = match self.updated_at.trim().is_empty() {
            true => current_utc_rfc3339(),
            false => truncate_clean_text(&self.updated_at, 40),
        };
        Self {
            id,
            label,
            category,
            description: truncate_clean_text(&self.description, 160),
            target,
            html: truncate_code_bytes(&self.html, ZBROWSER_CUSTOM_CODE_MAX_BYTES),
            css: truncate_code_bytes(&self.css, ZBROWSER_CUSTOM_CODE_MAX_BYTES / 2),
            script: truncate_code_bytes(&self.script, ZBROWSER_CUSTOM_CODE_MAX_BYTES),
            shell_layers,
            author,
            updated_at,
        }
    }
}

fn sanitize_css_font_stack(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !matches!(c, ';' | '{' | '}' | '<' | '>' | '\r' | '\n' | '\\'))
        .take(200)
        .collect();
    match cleaned.is_empty() {
        true => fallback.to_string(),
        false => cleaned,
    }
}

/// Custom imported or system font pairing usable across `zenko://` pages and GTK3 chrome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomFontSpec {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub brand: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub family_name: String,
    #[serde(default)]
    pub css_stack: String,
    #[serde(default)]
    pub display_stack: String,
    #[serde(default)]
    pub mono_stack: String,
    #[serde(default)]
    pub gtk_family: String,
    #[serde(default = "default_font_tracking")]
    pub letter_spacing: String,
    #[serde(default)]
    pub asset_uri: String,
    #[serde(default)]
    pub asset_format: String,
    #[serde(default)]
    pub updated_at: String,
}

impl CustomFontSpec {
    #[must_use]
    pub fn sanitized(&self) -> Self {
        let id_src = match self.id.trim().is_empty() {
            true => {
                if !self.label.trim().is_empty() {
                    self.label.as_str()
                } else {
                    self.family_name.as_str()
                }
            }
            false => self.id.as_str(),
        };
        let id = normalize_custom_id(id_src, ZBROWSER_CUSTOM_FONT_ID_PREFIX, "font");
        let family_name = sanitize_css_font_stack(
            match self.family_name.trim().is_empty() {
                true => &self.label,
                false => &self.family_name,
            },
            "ZenkoCustomFont",
        )
        .replace('"', "");
        let label = {
            let l = truncate_clean_text(&self.label, 48);
            match l.is_empty() {
                true => family_name.clone(),
                false => l,
            }
        };
        let brand = {
            let b = truncate_clean_text(&self.brand, 36);
            match b.is_empty() {
                true => "Custom Imported".to_string(),
                false => b,
            }
        };
        let category = match self.category.trim().to_ascii_lowercase().as_str() {
            "company" => "company",
            "modern" => "modern",
            "luxury" => "luxury",
            "mono" => "mono",
            _ => "custom",
        }
        .to_string();
        let fallback_ui = format!("\"{family_name}\", -apple-system, BlinkMacSystemFont, \"Inter\", system-ui, sans-serif");
        let css_stack = sanitize_css_font_stack(&self.css_stack, &fallback_ui);
        let display_stack = sanitize_css_font_stack(&self.display_stack, &css_stack);
        let mono_stack = sanitize_css_font_stack(
            &self.mono_stack,
            "\"JetBrains Mono\", ui-monospace, \"SF Mono\", monospace",
        );
        let gtk_family = sanitize_css_font_stack(
            match self.gtk_family.trim().is_empty() {
                true => &family_name,
                false => &self.gtk_family,
            },
            &family_name,
        );
        let letter_spacing = sanitize_css_font_stack(&self.letter_spacing, "-0.01em");
        let asset_uri = match self.asset_uri.trim().starts_with(ZBROWSER_ASSET_URI_PREFIX)
            && !self
                .asset_uri
                .chars()
                .any(|c| matches!(c, '\r' | '\n' | '"' | '\'' | '(' | ')' | '<' | '>'))
        {
            true => self.asset_uri.trim().to_string(),
            false => String::new(),
        };
        let asset_format = match self.asset_format.trim().to_ascii_lowercase().as_str() {
            "woff2" => "woff2",
            "woff" => "woff",
            "opentype" | "otf" => "opentype",
            "truetype" | "ttf" => "truetype",
            _ => {
                if asset_uri.ends_with(".woff2") {
                    "woff2"
                } else if asset_uri.ends_with(".woff") {
                    "woff"
                } else if asset_uri.ends_with(".otf") {
                    "opentype"
                } else {
                    "truetype"
                }
            }
        }
        .to_string();
        let updated_at = match self.updated_at.trim().is_empty() {
            true => current_utc_rfc3339(),
            false => truncate_clean_text(&self.updated_at, 40),
        };
        Self {
            id,
            label,
            brand,
            category,
            note: truncate_clean_text(&self.note, 140),
            family_name,
            css_stack,
            display_stack,
            mono_stack,
            gtk_family,
            letter_spacing,
            asset_uri,
            asset_format,
            updated_at,
        }
    }
}

/// Custom imported or AI-generated vector SVG icon pack (renders in Web UI + native GTK3 Cairo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomIconPackSpec {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub note: String,
    #[serde(default = "default_stroke_width")]
    pub stroke_width: String,
    #[serde(default = "default_linecap")]
    pub linecap: String,
    #[serde(default = "default_linejoin")]
    pub linejoin: String,
    #[serde(default)]
    pub animated: bool,
    #[serde(default)]
    pub icons: BTreeMap<String, String>,
    #[serde(default)]
    pub updated_at: String,
}

impl CustomIconPackSpec {
    #[must_use]
    pub fn sanitized(&self) -> Self {
        let id_src = match self.id.trim().is_empty() {
            true => self.label.as_str(),
            false => self.id.as_str(),
        };
        let id = normalize_custom_id(id_src, ZBROWSER_CUSTOM_ICON_ID_PREFIX, "icons");
        let label = {
            let l = truncate_clean_text(&self.label, 48);
            match l.is_empty() {
                true => id.clone(),
                false => l,
            }
        };
        let source = {
            let s = truncate_clean_text(&self.source, 40);
            match s.is_empty() {
                true => "Custom Vector Pack".to_string(),
                false => s,
            }
        };
        let category = match self.category.trim().to_ascii_lowercase().as_str() {
            "animated" => "animated",
            "modern" => "modern",
            "company" => "company",
            "minimal" => "minimal",
            _ => "custom",
        }
        .to_string();
        let sw_num = self
            .stroke_width
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(0.8, 3.0))
            .unwrap_or(1.75);
        let stroke_width = format!("{sw_num:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string();
        let linecap = match self.linecap.trim().to_ascii_lowercase().as_str() {
            "butt" => "butt",
            "square" => "square",
            _ => "round",
        }
        .to_string();
        let linejoin = match self.linejoin.trim().to_ascii_lowercase().as_str() {
            "miter" => "miter",
            "bevel" => "bevel",
            _ => "round",
        }
        .to_string();
        let mut icons = BTreeMap::new();
        for (raw_k, raw_v) in &self.icons {
            if icons.len() >= 64 {
                break;
            }
            let key: String = raw_k
                .trim()
                .to_ascii_lowercase()
                .chars()
                .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
                .take(32)
                .collect();
            if key.is_empty() {
                continue;
            }
            let clean_svg = sanitize_svg_inner_markup(raw_v);
            if !clean_svg.is_empty() {
                icons.insert(key, clean_svg);
            }
        }
        let updated_at = match self.updated_at.trim().is_empty() {
            true => current_utc_rfc3339(),
            false => truncate_clean_text(&self.updated_at, 40),
        };
        Self {
            id,
            label,
            source,
            category,
            note: truncate_clean_text(&self.note, 140),
            stroke_width,
            linecap,
            linejoin,
            animated: self.animated,
            icons,
            updated_at,
        }
    }
}

/// Persistent AI Studio & Custom Assets registry saved in `<data_dir>/custom_studio.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CustomStudioStore {
    #[serde(default)]
    pub widgets: Vec<CustomWidgetSpec>,
    #[serde(default)]
    pub backgrounds: Vec<CustomBackgroundSpec>,
    #[serde(default)]
    pub fonts: Vec<CustomFontSpec>,
    #[serde(default)]
    pub icon_packs: Vec<CustomIconPackSpec>,
}

impl CustomStudioStore {
    #[must_use]
    pub fn sanitized(&self) -> Self {
        let mut widgets = Vec::with_capacity(self.widgets.len().min(ZBROWSER_CUSTOM_WIDGETS_MAX));
        for w in &self.widgets {
            let clean = w.sanitized();
            if !widgets.iter().any(|x: &CustomWidgetSpec| x.id == clean.id) {
                widgets.push(clean);
                if widgets.len() >= ZBROWSER_CUSTOM_WIDGETS_MAX {
                    break;
                }
            }
        }
        let mut backgrounds =
            Vec::with_capacity(self.backgrounds.len().min(ZBROWSER_CUSTOM_BACKGROUNDS_MAX));
        for b in &self.backgrounds {
            let clean = b.sanitized();
            if !backgrounds
                .iter()
                .any(|x: &CustomBackgroundSpec| x.id == clean.id)
            {
                backgrounds.push(clean);
                if backgrounds.len() >= ZBROWSER_CUSTOM_BACKGROUNDS_MAX {
                    break;
                }
            }
        }
        let mut fonts = Vec::with_capacity(self.fonts.len().min(ZBROWSER_CUSTOM_FONTS_MAX));
        for f in &self.fonts {
            let clean = f.sanitized();
            if !fonts.iter().any(|x: &CustomFontSpec| x.id == clean.id) {
                fonts.push(clean);
                if fonts.len() >= ZBROWSER_CUSTOM_FONTS_MAX {
                    break;
                }
            }
        }
        let mut icon_packs =
            Vec::with_capacity(self.icon_packs.len().min(ZBROWSER_CUSTOM_ICON_PACKS_MAX));
        for p in &self.icon_packs {
            let clean = p.sanitized();
            if !icon_packs
                .iter()
                .any(|x: &CustomIconPackSpec| x.id == clean.id)
            {
                icon_packs.push(clean);
                if icon_packs.len() >= ZBROWSER_CUSTOM_ICON_PACKS_MAX {
                    break;
                }
            }
        }
        Self {
            widgets,
            backgrounds,
            fonts,
            icon_packs,
        }
    }

    pub fn find_widget(&self, id: &str) -> Option<&CustomWidgetSpec> {
        let needle = id.trim().to_ascii_lowercase();
        self.widgets.iter().find(|w| w.id == needle)
    }

    pub fn find_background(&self, id: &str) -> Option<&CustomBackgroundSpec> {
        let needle = id.trim().to_ascii_lowercase();
        self.backgrounds.iter().find(|b| b.id == needle)
    }

    pub fn find_font(&self, id: &str) -> Option<&CustomFontSpec> {
        let needle = id.trim().to_ascii_lowercase();
        self.fonts.iter().find(|f| f.id == needle)
    }

    pub fn find_icon_pack(&self, id: &str) -> Option<&CustomIconPackSpec> {
        let needle = id.trim().to_ascii_lowercase();
        self.icon_packs.iter().find(|p| p.id == needle)
    }
}

pub fn load_custom_studio(data_dir: &Path) -> CustomStudioStore {
    let path = data_dir.join(ZBROWSER_CUSTOM_STUDIO_FILENAME);
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<CustomStudioStore>(&raw).ok())
        .map(|s| s.sanitized())
        .unwrap_or_default()
}

pub fn save_custom_studio(
    data_dir: &Path,
    store: &CustomStudioStore,
) -> std::io::Result<CustomStudioStore> {
    let clean = store.sanitized();
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec_pretty(&clean).map_err(std::io::Error::other)?;
    write_owner_only_atomic(&data_dir.join(ZBROWSER_CUSTOM_STUDIO_FILENAME), &bytes)
        .map_err(std::io::Error::other)?;
    Ok(clean)
}

pub fn upsert_custom_widget(
    data_dir: &Path,
    spec: CustomWidgetSpec,
) -> std::io::Result<CustomWidgetSpec> {
    let clean = spec.sanitized();
    let mut store = load_custom_studio(data_dir);
    if let Some(slot) = store.widgets.iter_mut().find(|w| w.id == clean.id) {
        *slot = clean.clone();
    } else {
        if store.widgets.len() >= ZBROWSER_CUSTOM_WIDGETS_MAX {
            store.widgets.remove(0);
        }
        store.widgets.push(clean.clone());
    }
    let _ = save_custom_studio(data_dir, &store)?;
    Ok(clean)
}

pub fn update_custom_widget_data(
    data_dir: &Path,
    id: &str,
    data: Value,
) -> std::io::Result<Option<CustomWidgetSpec>> {
    let needle = id.trim().to_ascii_lowercase();
    let mut store = load_custom_studio(data_dir);
    let Some(slot) = store.widgets.iter_mut().find(|w| w.id == needle) else {
        return Ok(None);
    };
    slot.data = data;
    slot.updated_at = current_utc_rfc3339();
    let updated = slot.clone();
    let _ = save_custom_studio(data_dir, &store)?;
    Ok(Some(updated))
}

pub fn delete_custom_widget(data_dir: &Path, id: &str) -> std::io::Result<bool> {
    let needle = id.trim().to_ascii_lowercase();
    let mut store = load_custom_studio(data_dir);
    let before = store.widgets.len();
    store.widgets.retain(|w| w.id != needle);
    if store.widgets.len() == before {
        return Ok(false);
    }
    let _ = save_custom_studio(data_dir, &store)?;
    Ok(true)
}

pub fn upsert_custom_background(
    data_dir: &Path,
    spec: CustomBackgroundSpec,
) -> std::io::Result<CustomBackgroundSpec> {
    let clean = spec.sanitized();
    let mut store = load_custom_studio(data_dir);
    if let Some(slot) = store.backgrounds.iter_mut().find(|b| b.id == clean.id) {
        *slot = clean.clone();
    } else {
        if store.backgrounds.len() >= ZBROWSER_CUSTOM_BACKGROUNDS_MAX {
            store.backgrounds.remove(0);
        }
        store.backgrounds.push(clean.clone());
    }
    let _ = save_custom_studio(data_dir, &store)?;
    Ok(clean)
}

pub fn delete_custom_background(data_dir: &Path, id: &str) -> std::io::Result<bool> {
    let needle = id.trim().to_ascii_lowercase();
    let mut store = load_custom_studio(data_dir);
    let before = store.backgrounds.len();
    store.backgrounds.retain(|b| b.id != needle);
    if store.backgrounds.len() == before {
        return Ok(false);
    }
    let _ = save_custom_studio(data_dir, &store)?;
    Ok(true)
}

pub fn upsert_custom_font(
    data_dir: &Path,
    spec: CustomFontSpec,
) -> std::io::Result<CustomFontSpec> {
    let clean = spec.sanitized();
    let mut store = load_custom_studio(data_dir);
    if let Some(slot) = store.fonts.iter_mut().find(|f| f.id == clean.id) {
        *slot = clean.clone();
    } else {
        if store.fonts.len() >= ZBROWSER_CUSTOM_FONTS_MAX {
            store.fonts.remove(0);
        }
        store.fonts.push(clean.clone());
    }
    let _ = save_custom_studio(data_dir, &store)?;
    Ok(clean)
}

pub fn delete_custom_font(data_dir: &Path, id: &str) -> std::io::Result<bool> {
    let needle = id.trim().to_ascii_lowercase();
    let mut store = load_custom_studio(data_dir);
    let before = store.fonts.len();
    store.fonts.retain(|f| f.id != needle);
    if store.fonts.len() == before {
        return Ok(false);
    }
    let _ = save_custom_studio(data_dir, &store)?;
    Ok(true)
}

pub fn upsert_custom_icon_pack(
    data_dir: &Path,
    spec: CustomIconPackSpec,
) -> std::io::Result<CustomIconPackSpec> {
    let clean = spec.sanitized();
    let mut store = load_custom_studio(data_dir);
    if let Some(slot) = store.icon_packs.iter_mut().find(|p| p.id == clean.id) {
        *slot = clean.clone();
    } else {
        if store.icon_packs.len() >= ZBROWSER_CUSTOM_ICON_PACKS_MAX {
            store.icon_packs.remove(0);
        }
        store.icon_packs.push(clean.clone());
    }
    let _ = save_custom_studio(data_dir, &store)?;
    Ok(clean)
}

pub fn delete_custom_icon_pack(data_dir: &Path, id: &str) -> std::io::Result<bool> {
    let needle = id.trim().to_ascii_lowercase();
    let mut store = load_custom_studio(data_dir);
    let before = store.icon_packs.len();
    store.icon_packs.retain(|p| p.id != needle);
    if store.icon_packs.len() == before {
        return Ok(false);
    }
    let _ = save_custom_studio(data_dir, &store)?;
    Ok(true)
}

fn fnv1a64_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Deterministically sniffs image format from binary header magic bytes (zero external crates).
pub fn sniff_image_ext(bytes: &[u8], hint_ext: Option<&str>) -> Option<&'static str> {
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return Some("png");
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some("jpg");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    if bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        return Some("gif");
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        let brand = &bytes[8..12];
        if brand == b"avif" || brand == b"avis" || brand == b"mif1" {
            return Some("avif");
        }
    }
    // Safe SVG check (reject `<script` inside uploaded SVG images!)
    let head_len = bytes.len().min(512);
    if let Ok(head) = std::str::from_utf8(&bytes[..head_len]) {
        let head_lc = head.to_ascii_lowercase();
        if head_lc.contains("<svg") {
            if let Ok(full) = std::str::from_utf8(bytes) {
                let full_lc = full.to_ascii_lowercase();
                if !full_lc.contains("<script") && !full_lc.contains("javascript:") {
                    return Some("svg");
                }
            }
            return None;
        }
    }
    match hint_ext.map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase()).as_deref() {
        Some("png") => Some("png"),
        Some("jpg" | "jpeg") => Some("jpg"),
        Some("webp") => Some("webp"),
        Some("gif") => Some("gif"),
        Some("avif") => Some("avif"),
        _ => None,
    }
}

/// Deterministically sniffs font format (`woff2`, `woff`, `ttf`, `otf`) from magic bytes.
pub fn sniff_font_ext(bytes: &[u8], hint_ext: Option<&str>) -> Option<(&'static str, &'static str)> {
    if bytes.len() >= 4 {
        if &bytes[0..4] == b"wOF2" {
            return Some(("woff2", "woff2"));
        }
        if &bytes[0..4] == b"wOFF" {
            return Some(("woff", "woff"));
        }
        if &bytes[0..4] == b"OTTO" {
            return Some(("otf", "opentype"));
        }
        if &bytes[0..4] == b"\x00\x01\x00\x00" || &bytes[0..4] == b"true" {
            return Some(("ttf", "truetype"));
        }
    }
    match hint_ext.map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase()).as_deref() {
        Some("woff2") => Some(("woff2", "woff2")),
        Some("woff") => Some(("woff", "woff")),
        Some("otf") => Some(("otf", "opentype")),
        Some("ttf") => Some(("ttf", "truetype")),
        _ => None,
    }
}

/// Returns the MIME Content-Type for a stored asset path.
pub fn asset_mime_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("avif") => "image/avif",
        Some("svg") => "image/svg+xml",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        _ => "application/octet-stream",
    }
}

/// Safely resolves a `zenko://asset/<kind>/<filename>` URI into a jailed file path under
/// `<data_dir>/assets/<kind>/<filename>` (strictly blocks path traversal `..` and symlinks).
pub fn resolve_asset_file_path(data_dir: &Path, uri: &str) -> Option<PathBuf> {
    let rest = uri
        .trim()
        .strip_prefix(ZBROWSER_ASSET_URI_PREFIX)?
        .split(['?', '#'])
        .next()?
        .trim_start_matches('/');
    let (kind, filename) = rest.split_once('/')?;
    if !matches!(kind, "images" | "fonts") {
        return None;
    }
    if filename.is_empty()
        || filename.len() > 96
        || filename.contains('/')
        || filename.contains('\\')
        || filename.contains("..")
        || !filename
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    {
        return None;
    }
    let path = data_dir
        .join(ZBROWSER_ASSETS_DIR_NAME)
        .join(kind)
        .join(filename);
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.file_type().is_symlink() {
        return None;
    }
    Some(path)
}

/// Stores validated image bytes atomically inside `<data_dir>/assets/images/` and returns
/// `(zenko_asset_uri, local_path)`.
pub fn import_image_asset_bytes(
    data_dir: &Path,
    bytes: &[u8],
    hint_ext: Option<&str>,
) -> std::io::Result<(String, PathBuf)> {
    if bytes.is_empty() || bytes.len() > ZBROWSER_ASSET_IMAGE_MAX_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "image must be between 1 byte and 16 MB",
        ));
    }
    let ext = sniff_image_ext(bytes, hint_ext).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "unsupported or unsafe image format (supported: PNG, JPEG, WebP, GIF, AVIF, safe SVG)",
        )
    })?;
    let hash = fnv1a64_hex(bytes);
    let filename = format!("img_{hash}.{ext}");
    let dir = data_dir.join(ZBROWSER_ASSETS_DIR_NAME).join("images");
    std::fs::create_dir_all(&dir)?;
    let dest = dir.join(&filename);
    if !dest.exists() {
        write_owner_only_atomic(&dest, bytes).map_err(std::io::Error::other)?;
    }
    Ok((format!("{ZBROWSER_ASSET_URI_PREFIX}images/{filename}"), dest))
}

/// Stores validated font bytes atomically inside `<data_dir>/assets/fonts/` and returns
/// `(zenko_asset_uri, css_format, local_path)`.
pub fn import_font_asset_bytes(
    data_dir: &Path,
    bytes: &[u8],
    hint_ext: Option<&str>,
) -> std::io::Result<(String, &'static str, PathBuf)> {
    if bytes.is_empty() || bytes.len() > ZBROWSER_ASSET_FONT_MAX_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "font file must be between 1 byte and 8 MB",
        ));
    }
    let (ext, css_fmt) = sniff_font_ext(bytes, hint_ext).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "unsupported font format (supported: WOFF2, WOFF, TTF, OTF)",
        )
    })?;
    let hash = fnv1a64_hex(bytes);
    let filename = format!("font_{hash}.{ext}");
    let dir = data_dir.join(ZBROWSER_ASSETS_DIR_NAME).join("fonts");
    std::fs::create_dir_all(&dir)?;
    let dest = dir.join(&filename);
    if !dest.exists() {
        write_owner_only_atomic(&dest, bytes).map_err(std::io::Error::other)?;
    }
    Ok((
        format!("{ZBROWSER_ASSET_URI_PREFIX}fonts/{filename}"),
        css_fmt,
        dest,
    ))
}

/// Expands `~/...` and `file://...` into a local filesystem `PathBuf`.
pub fn expand_local_asset_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("file://") {
        let decoded = percent_decode_path(rest);
        if decoded.starts_with('/') {
            return Some(PathBuf::from(decoded));
        }
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        let home = dirs::home_dir()?;
        return Some(home.join(rest));
    }
    if trimmed.starts_with('/') {
        return Some(PathBuf::from(trimmed));
    }
    None
}

fn percent_decode_path(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Imports an image directly from a local path (`/path`, `~/...`, or `file://...`) into
/// `<data_dir>/assets/images/`.
pub fn import_image_asset_from_local_path(
    data_dir: &Path,
    raw_path: &str,
) -> std::io::Result<(String, PathBuf)> {
    let path = expand_local_asset_path(raw_path).ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid local image path")
    })?;
    let meta = std::fs::metadata(&path)?;
    if !meta.is_file() || meta.len() as usize > ZBROWSER_ASSET_IMAGE_MAX_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "local image missing or exceeds 16 MB limit",
        ));
    }
    let bytes = std::fs::read(&path)?;
    let hint = path.extension().and_then(|e| e.to_str());
    import_image_asset_bytes(data_dir, &bytes, hint)
}

/// Imports a `data:image/<mime>;base64,...` payload into `<data_dir>/assets/images/`.
pub fn import_image_asset_from_data_url(
    data_dir: &Path,
    data_url: &str,
) -> std::io::Result<(String, PathBuf)> {
    let trimmed = data_url.trim();
    let (header, b64) = trimmed
        .split_once(";base64,")
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a base64 data URL"))?;
    let mime = header
        .strip_prefix("data:")
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let hint = match mime.as_str() {
        "image/png" => Some("png"),
        "image/jpeg" | "image/jpg" => Some("jpg"),
        "image/webp" => Some("webp"),
        "image/gif" => Some("gif"),
        "image/avif" => Some("avif"),
        "image/svg+xml" => Some("svg"),
        _ => None,
    };
    if hint.is_none() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "unsupported data URL image MIME type",
        ));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
    import_image_asset_bytes(data_dir, &bytes, hint)
}

/// Imports a font file from a local path into `<data_dir>/assets/fonts/`.
pub fn import_font_asset_from_local_path(
    data_dir: &Path,
    raw_path: &str,
) -> std::io::Result<(String, &'static str, PathBuf)> {
    let path = expand_local_asset_path(raw_path).ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid local font path")
    })?;
    let meta = std::fs::metadata(&path)?;
    if !meta.is_file() || meta.len() as usize > ZBROWSER_ASSET_FONT_MAX_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "local font missing or exceeds 8 MB limit",
        ));
    }
    let bytes = std::fs::read(&path)?;
    let hint = path.extension().and_then(|e| e.to_str());
    import_font_asset_bytes(data_dir, &bytes, hint)
}

/// Imports a `data:font/...;base64,...` or `data:application/octet-stream;base64,...` payload.
pub fn import_font_asset_from_data_url(
    data_dir: &Path,
    data_url: &str,
    hint_filename: Option<&str>,
) -> std::io::Result<(String, &'static str, PathBuf)> {
    let (_, b64) = data_url
        .trim()
        .split_once(";base64,")
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a base64 data URL"))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
    let hint = hint_filename.and_then(|f| Path::new(f).extension().and_then(|e| e.to_str()));
    import_font_asset_bytes(data_dir, &bytes, hint)
}

/// Resolved font tokens for either a built-in `FontPreset` or a custom imported `CustomFontSpec`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedFontSpec {
    pub id: String,
    pub label: String,
    pub css_stack: String,
    pub display_stack: String,
    pub mono_stack: String,
    pub gtk_family: String,
    pub letter_spacing: String,
}

/// Resolves a font ID against custom imported fonts first, falling back to built-in `ZBROWSER_FONT_PRESETS`.
pub fn resolve_font_spec(data_dir: &Path, font_id: &str) -> ResolvedFontSpec {
    let id_lc = font_id.trim().to_ascii_lowercase();
    if is_valid_custom_id(&id_lc, ZBROWSER_CUSTOM_FONT_ID_PREFIX) {
        let store = load_custom_studio(data_dir);
        if let Some(cf) = store.find_font(&id_lc) {
            return ResolvedFontSpec {
                id: cf.id.clone(),
                label: cf.label.clone(),
                css_stack: cf.css_stack.clone(),
                display_stack: cf.display_stack.clone(),
                mono_stack: cf.mono_stack.clone(),
                gtk_family: cf.gtk_family.clone(),
                letter_spacing: cf.letter_spacing.clone(),
            };
        }
    }
    let builtin = find_font_preset(font_id);
    ResolvedFontSpec {
        id: builtin.id.to_string(),
        label: builtin.label.to_string(),
        css_stack: builtin.css_stack.to_string(),
        display_stack: builtin.display_stack.to_string(),
        mono_stack: builtin.mono_stack.to_string(),
        gtk_family: builtin.gtk_family.to_string(),
        letter_spacing: builtin.letter_spacing.to_string(),
    }
}

/// Summary JSON of all custom studio assets for AI agents inspecting customization state.
pub fn custom_studio_summary_json(store: &CustomStudioStore) -> Value {
    json!({
        "widgets": store.widgets.iter().map(|w| json!({
            "id": w.id,
            "label": w.label,
            "category": w.category,
            "description": w.description,
            "height_px": w.height_px,
            "col_span": w.col_span,
            "author": w.author,
            "updated_at": w.updated_at,
        })).collect::<Vec<_>>(),
        "backgrounds": store.backgrounds.iter().map(|b| json!({
            "id": b.id,
            "label": b.label,
            "category": b.category,
            "target": b.target,
            "has_script": !b.script.is_empty(),
            "shell_layers": b.shell_layers.len(),
            "author": b.author,
            "updated_at": b.updated_at,
        })).collect::<Vec<_>>(),
        "fonts": store.fonts.iter().map(|f| json!({
            "id": f.id,
            "label": f.label,
            "family_name": f.family_name,
            "category": f.category,
            "asset_uri": f.asset_uri,
            "updated_at": f.updated_at,
        })).collect::<Vec<_>>(),
        "icon_packs": store.icon_packs.iter().map(|p| json!({
            "id": p.id,
            "label": p.label,
            "source": p.source,
            "icon_count": p.icons.len(),
            "animated": p.animated,
            "updated_at": p.updated_at,
        })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_studio_crud_svg_sanitizer_and_assets_work() {
        let dir = std::env::temp_dir().join(format!("zenko_studio_{}", crate::new_id()));
        let w = upsert_custom_widget(
            &dir,
            CustomWidgetSpec {
                id: "Pomodoro Pulse!".into(),
                label: "Pomodoro Pulse".into(),
                category: "AI Studio".into(),
                description: "Animated SVG ring timer".into(),
                icon_svg: r#"<circle cx="12" cy="12" r="9"/>"#.into(),
                html: "<canvas id='c'></canvas>".into(),
                css: "body{margin:0}".into(),
                script: "console.log('ok')".into(),
                data: json!({"minutes": 25}),
                height_px: 200,
                col_span: 1,
                author: "ai".into(),
                updated_at: String::new(),
            },
        )
        .expect("upsert widget");
        assert_eq!(w.id, "cw_pomodoro_pulse");
        assert!(is_valid_custom_id(&w.id, ZBROWSER_CUSTOM_WIDGET_ID_PREFIX));

        // SVG sanitizer must block XSS payloads cleanly
        assert!(sanitize_svg_inner_markup(r#"<path d="M0 0" onclick="alert(1)"/>"#).is_empty());
        assert!(sanitize_svg_inner_markup("<script>alert(1)</script>").is_empty());
        assert!(!sanitize_svg_inner_markup(r#"<path d="M4 12h16"/>"#).is_empty());

        // PNG asset import + jailed path resolution
        let png_hdr = [137u8, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13];
        let (uri, local_path) =
            import_image_asset_bytes(&dir, &png_hdr, None).expect("import png");
        assert!(uri.starts_with("zenko://asset/images/img_"));
        assert!(uri.ends_with(".png"));
        assert_eq!(resolve_asset_file_path(&dir, &uri), Some(local_path));
        assert!(resolve_asset_file_path(&dir, "zenko://asset/images/../../etc/passwd").is_none());

        // Custom widget data update + delete
        let upd = update_custom_widget_data(&dir, &w.id, json!({"minutes": 45}))
            .expect("update data")
            .expect("widget exists");
        assert_eq!(upd.data["minutes"], 45);
        assert!(delete_custom_widget(&dir, &w.id).expect("delete"));
        assert!(load_custom_studio(&dir).widgets.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
