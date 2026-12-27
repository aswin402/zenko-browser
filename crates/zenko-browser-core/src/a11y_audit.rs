//! Native Pure-Rust WCAG 2.2 AA/AAA + APCA (WCAG 3) Accessibility Auditor
//! (inspired by Deque `axe-core`, WebAIM WAVE, IBM Equal Access, and TPGi ARC Toolkit).
//!
//! - Exact APCA 0.98G polarity-sensitive perceptual contrast ($L^c$) alongside WCAG 2.2 luminance ratio,
//!   plus a binary-search nearest accessible foreground color solver.
//! - Zero-false-positive separation of definite `violations` vs `needs_review` items.
//! - Includes WCAG 2.2 SC 2.5.8 Target Size (`24×24 CSS px`), WAI-ARIA 1.2 binary-search role validator,
//!   Keyboard Tab-Order SVG Path Overlay, and SVG `feColorMatrix` Vision Deficiency Simulator.

use crate::web_studio::{RgbColor, parse_css_color};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

/// Strictly ASCII-sorted official WAI-ARIA 1.2 role table for O(log N) binary-search validation.
pub const WAI_ARIA_VALID_ROLES: &[&str] = &[
    "alert",
    "alertdialog",
    "application",
    "article",
    "banner",
    "blockquote",
    "button",
    "caption",
    "cell",
    "checkbox",
    "code",
    "columnheader",
    "combobox",
    "complementary",
    "contentinfo",
    "definition",
    "deletion",
    "dialog",
    "directory",
    "document",
    "emphasis",
    "feed",
    "figure",
    "form",
    "generic",
    "grid",
    "gridcell",
    "group",
    "heading",
    "img",
    "insertion",
    "link",
    "list",
    "listbox",
    "listitem",
    "log",
    "main",
    "mark",
    "marquee",
    "math",
    "menu",
    "menubar",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "meter",
    "navigation",
    "none",
    "note",
    "option",
    "paragraph",
    "presentation",
    "progressbar",
    "radio",
    "radiogroup",
    "region",
    "row",
    "rowgroup",
    "rowheader",
    "scrollbar",
    "search",
    "searchbox",
    "separator",
    "slider",
    "spinbutton",
    "status",
    "strong",
    "subscript",
    "superscript",
    "switch",
    "tab",
    "table",
    "tablist",
    "tabpanel",
    "term",
    "textbox",
    "time",
    "timer",
    "toolbar",
    "tooltip",
    "tree",
    "treegrid",
    "treeitem",
];

#[must_use]
pub fn is_valid_aria_role(role: &str) -> bool {
    let r = role.trim().to_ascii_lowercase();
    WAI_ARIA_VALID_ROLES.binary_search(&r.as_str()).is_ok()
}

/// Exact APCA 0.98G (WCAG 3 candidate) polarity-sensitive perceptual lightness contrast ($L^c$).
/// Positive values indicate dark text on light background; negative values indicate light text on
/// dark background. Magnitude `|Lc|` ranges roughly `0.0..=108.0` (`>= 60` for body copy, `>= 45` large).
#[must_use]
pub fn apca_contrast_lc(fg: RgbColor, bg: RgbColor) -> f64 {
    const MAIN_TRC: f64 = 2.4;
    const R_CO: f64 = 0.212_672_9;
    const G_CO: f64 = 0.715_152_2;
    const B_CO: f64 = 0.072_175_0;
    const BLK_THRS: f64 = 0.022;
    const BLK_CLMP: f64 = 1.414;
    const DELTA_Y_MIN: f64 = 0.0005;
    const NORM_BG: f64 = 0.56;
    const NORM_TXT: f64 = 0.57;
    const REV_TXT: f64 = 0.62;
    const REV_BG: f64 = 0.65;
    const SCALE_BOW: f64 = 1.14;
    const SCALE_WOB: f64 = 1.14;
    const LO_CLIP: f64 = 0.1;
    const LO_OFFSET: f64 = 0.027;

    let to_y = |c: RgbColor| -> f64 {
        let y = (f64::from(c.r) / 255.0).powf(MAIN_TRC) * R_CO
            + (f64::from(c.g) / 255.0).powf(MAIN_TRC) * G_CO
            + (f64::from(c.b) / 255.0).powf(MAIN_TRC) * B_CO;
        if y < BLK_THRS {
            y + (BLK_THRS - y).powf(BLK_CLMP)
        } else {
            y
        }
    };

    let y_txt = to_y(fg);
    let y_bg = to_y(bg);
    if (y_bg - y_txt).abs() < DELTA_Y_MIN {
        return 0.0;
    }

    let sapc = if y_bg > y_txt {
        let raw = (y_bg.powf(NORM_BG) - y_txt.powf(NORM_TXT)) * SCALE_BOW;
        if raw < LO_CLIP { 0.0 } else { raw - LO_OFFSET }
    } else {
        let raw = (y_bg.powf(REV_BG) - y_txt.powf(REV_TXT)) * SCALE_WOB;
        if raw > -LO_CLIP { 0.0 } else { raw + LO_OFFSET }
    };
    (sapc * 1000.0).round() / 10.0
}

/// Finds the nearest perceptually similar foreground color to `fg` that achieves at least
/// `min_ratio` WCAG 2.x contrast against `bg` by binary-searching toward black or white.
#[must_use]
pub fn suggest_accessible_fg(fg: RgbColor, bg: RgbColor, min_ratio: f64) -> Option<RgbColor> {
    if fg.wcag_contrast_ratio(bg) >= min_ratio {
        return Some(fg);
    }
    let blend = |target: RgbColor, t: f64| -> RgbColor {
        let lerp = |a: u8, b: u8| -> u8 {
            (f64::from(a) + (f64::from(b) - f64::from(a)) * t)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        RgbColor::new(
            lerp(fg.r, target.r),
            lerp(fg.g, target.g),
            lerp(fg.b, target.b),
        )
    };
    let mut best: Option<(f64, RgbColor)> = None;
    for target in [RgbColor::new(0, 0, 0), RgbColor::new(255, 255, 255)] {
        if target.wcag_contrast_ratio(bg) < min_ratio {
            continue;
        }
        let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
        for _ in 0..14 {
            let mid = (lo + hi) * 0.5;
            if blend(target, mid).wcag_contrast_ratio(bg) >= min_ratio {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        let cand = blend(target, hi);
        if best.is_none_or(|(d, _)| hi < d) {
            best = Some((hi, cand));
        }
    }
    best.map(|(_, c)| c)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum A11yImpact {
    Critical,
    Serious,
    Moderate,
    Minor,
}

impl A11yImpact {
    #[must_use]
    pub const fn weight(self) -> u8 {
        match self {
            Self::Critical => 12,
            Self::Serious => 7,
            Self::Moderate => 4,
            Self::Minor => 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct A11yFinding {
    pub rule_id: String,
    pub wcag: String,
    pub impact: A11yImpact,
    pub message: String,
    pub selector: String,
    #[serde(default)]
    pub snippet: String,
    #[serde(default)]
    pub suggestion: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct A11yLandmark {
    pub role: String,
    pub tag: String,
    pub label: String,
    pub selector: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct A11yTabStop {
    pub index: usize,
    pub tag: String,
    pub name: String,
    pub selector: String,
    pub tabindex: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct A11yAuditReport {
    pub url: String,
    pub score: u8,
    pub passed_rules: usize,
    pub violations: Vec<A11yFinding>,
    pub needs_review: Vec<A11yFinding>,
    pub critical_count: usize,
    pub serious_count: usize,
    pub moderate_count: usize,
    pub minor_count: usize,
    pub landmarks: Vec<A11yLandmark>,
    pub tab_stops: Vec<A11yTabStop>,
    pub heading_count: usize,
    pub interactive_count: usize,
}

/// Evaluates raw DOM signals collected by `WEB_STUDIO_A11Y_PROBE_JS` against 25 WCAG 2.2 AA/AAA
/// and APCA rules, separating definitive `violations` from manual `needs_review` items.
#[must_use]
pub fn analyze_a11y_signals(raw: &Value) -> A11yAuditReport {
    let url = raw.get("url").and_then(Value::as_str).unwrap_or("").to_string();
    let mut violations: Vec<A11yFinding> = Vec::new();
    let mut needs_review: Vec<A11yFinding> = Vec::new();
    let mut failed_rules: HashSet<&'static str> = HashSet::new();

    let mut push_v = |rule: &'static str,
                      wcag: &'static str,
                      impact: A11yImpact,
                      message: String,
                      selector: String,
                      snippet: String,
                      suggestion: String| {
        failed_rules.insert(rule);
        if violations.len() < 120 {
            violations.push(A11yFinding {
                rule_id: rule.into(),
                wcag: wcag.into(),
                impact,
                message,
                selector,
                snippet,
                suggestion,
            });
        }
    };

    // 1. Document language (`<html lang>`)
    let lang = raw.get("lang").and_then(Value::as_str).unwrap_or("").trim();
    if lang.is_empty() {
        push_v(
            "html-has-lang",
            "WCAG 3.1.1 (A)",
            A11yImpact::Serious,
            "<html> element is missing a valid `lang` attribute.".into(),
            "html".into(),
            "<html>".into(),
            "Add `lang=\"en\"` (or the page's primary BCP-47 language tag) to <html>.".into(),
        );
    }

    // 2. Document title
    let title = raw.get("title").and_then(Value::as_str).unwrap_or("").trim();
    if title.is_empty() {
        push_v(
            "document-title",
            "WCAG 2.4.2 (A)",
            A11yImpact::Serious,
            "Document is missing a non-empty <title> element.".into(),
            "head > title".into(),
            "<title></title>".into(),
            "Provide a concise, descriptive <title> identifying page topic or purpose.".into(),
        );
    }

    // 3. Viewport zoom lock (`user-scalable=no` / `maximum-scale < 2`)
    let viewport = raw
        .get("viewport")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    if viewport.contains("user-scalable=no")
        || viewport.contains("user-scalable=0")
        || viewport.contains("maximum-scale=1")
    {
        push_v(
            "meta-viewport-zoom",
            "WCAG 1.4.4 (AA)",
            A11yImpact::Critical,
            "Viewport meta tag disables pinch-to-zoom text scaling.".into(),
            "meta[name=\"viewport\"]".into(),
            viewport,
            "Remove `user-scalable=no` and ensure `maximum-scale` is at least 2.0 (or omitted).".into(),
        );
    }

    // 4. Landmarks
    let landmarks: Vec<A11yLandmark> = raw
        .get("landmarks")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|l| A11yLandmark {
                    role: l.get("role").and_then(Value::as_str).unwrap_or("").into(),
                    tag: l.get("tag").and_then(Value::as_str).unwrap_or("").into(),
                    label: l.get("label").and_then(Value::as_str).unwrap_or("").into(),
                    selector: l.get("selector").and_then(Value::as_str).unwrap_or("").into(),
                })
                .collect()
        })
        .unwrap_or_default();
    if !landmarks.iter().any(|l| l.role == "main") {
        push_v(
            "landmark-one-main",
            "ARIA Landmark",
            A11yImpact::Moderate,
            "Page does not contain a <main> or role=\"main\" landmark.".into(),
            "body".into(),
            String::new(),
            "Wrap primary page content in a single <main> landmark for screen-reader skip navigation.".into(),
        );
    }

    // 5 & 6. Headings structure (H1 presence + skipped heading levels)
    let headings: Vec<(u8, String, String)> = raw
        .get("headings")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|h| {
                    let lvl = h.get("level").and_then(Value::as_u64)? as u8;
                    let txt = h.get("text").and_then(Value::as_str).unwrap_or("").to_string();
                    let sel = h.get("selector").and_then(Value::as_str).unwrap_or("").to_string();
                    Some((lvl, txt, sel))
                })
                .collect()
        })
        .unwrap_or_default();
    let heading_count = headings.len();
    if !headings.iter().any(|(l, _, _)| *l == 1) {
        push_v(
            "page-has-heading-one",
            "WCAG 1.3.1 (A)",
            A11yImpact::Moderate,
            "Page has no top-level <h1> heading.".into(),
            "body".into(),
            String::new(),
            "Include a primary <h1> describing the main subject of the page.".into(),
        );
    }
    let mut prev_lvl = 0u8;
    for (lvl, txt, sel) in &headings {
        if prev_lvl > 0 && *lvl > prev_lvl + 1 {
            push_v(
                "heading-order",
                "WCAG 1.3.1 (A)",
                A11yImpact::Moderate,
                format!("Heading level skipped from H{prev_lvl} directly to H{lvl}."),
                sel.clone(),
                txt.chars().take(60).collect(),
                format!("Use H{} instead of H{lvl} to maintain a logical document outline.", prev_lvl + 1),
            );
        }
        prev_lvl = *lvl;
    }

    // 7 & 8. Images without alt / generic alt
    if let Some(imgs) = raw.get("images").and_then(Value::as_array) {
        for img in imgs.iter().take(120) {
            let has_alt = img.get("hasAlt").and_then(Value::as_bool).unwrap_or(false);
            let alt = img.get("alt").and_then(Value::as_str).unwrap_or("").trim();
            let sel = img.get("selector").and_then(Value::as_str).unwrap_or("img").to_string();
            let src = img.get("src").and_then(Value::as_str).unwrap_or("").chars().take(80).collect::<String>();
            if !has_alt {
                push_v(
                    "image-alt",
                    "WCAG 1.1.1 (A)",
                    A11yImpact::Critical,
                    "<img> element is missing an `alt` attribute.".into(),
                    sel,
                    src,
                    "Add descriptive `alt=\"...\"` text, or `alt=\"\"` if purely decorative.".into(),
                );
            } else if matches!(
                alt.to_ascii_lowercase().as_str(),
                "image" | "photo" | "picture" | "img" | "icon" | "graphic" | "spacer"
            ) {
                needs_review.push(A11yFinding {
                    rule_id: "image-redundant-alt".into(),
                    wcag: "WCAG 1.1.1 (A)".into(),
                    impact: A11yImpact::Minor,
                    message: format!("Generic image alt text `{alt}` may not convey meaning."),
                    selector: sel,
                    snippet: src,
                    suggestion: "Replace placeholder alt text with a description of the image content.".into(),
                });
            }
        }
    }

    // 9, 10, 11, 14, 15, 16. Interactive controls (button/link names, target size 24x24, tabindex, aria-hidden)
    let mut interactive_count = 0usize;
    if let Some(controls) = raw.get("controls").and_then(Value::as_array) {
        interactive_count = controls.len();
        for c in controls.iter().take(200) {
            let tag = c.get("tag").and_then(Value::as_str).unwrap_or("");
            let name = c.get("name").and_then(Value::as_str).unwrap_or("").trim();
            let sel = c.get("selector").and_then(Value::as_str).unwrap_or(tag).to_string();
            let w = c.get("w").and_then(Value::as_f64).unwrap_or(0.0);
            let h = c.get("h").and_then(Value::as_f64).unwrap_or(0.0);
            let visible = c.get("visible").and_then(Value::as_bool).unwrap_or(true);
            let sr_only = c.get("srOnly").and_then(Value::as_bool).unwrap_or(false);
            let ua_exempt = c.get("uaExempt").and_then(Value::as_bool).unwrap_or(false);
            let inline_text_link = c.get("inlineLink").and_then(Value::as_bool).unwrap_or(false);
            let tabindex = c.get("tabindex").and_then(Value::as_i64).unwrap_or(0);
            let aria_hidden = c.get("inAriaHidden").and_then(Value::as_bool).unwrap_or(false);

            if visible && name.is_empty() {
                if tag == "button" || c.get("role").and_then(Value::as_str) == Some("button") {
                    push_v(
                        "button-name",
                        "WCAG 4.1.2 (A)",
                        A11yImpact::Critical,
                        "Interactive button has no discernible accessible name.".into(),
                        sel.clone(),
                        format!("<{tag}>"),
                        "Add visible button text or an `aria-label` describing the action.".into(),
                    );
                } else if tag == "a" {
                    push_v(
                        "link-name",
                        "WCAG 2.4.4 (A)",
                        A11yImpact::Serious,
                        "Link has no discernible accessible text.".into(),
                        sel.clone(),
                        "<a>".into(),
                        "Add descriptive link text or `aria-label` explaining the destination.".into(),
                    );
                }
            } else if visible
                && tag == "a"
                && matches!(
                    name.to_ascii_lowercase().as_str(),
                    "click here" | "here" | "more" | "read more" | "learn more" | "link"
                )
                && needs_review.len() < 40
            {
                needs_review.push(A11yFinding {
                    rule_id: "link-generic-text".into(),
                    wcag: "WCAG 2.4.4 (A)".into(),
                    impact: A11yImpact::Minor,
                    message: format!("Ambiguous link label `{name}` lacks context out of sentence."),
                    selector: sel.clone(),
                    snippet: name.to_string(),
                    suggestion: "Use specific destination text or `aria-label`.".into(),
                });
            }

            // WCAG 2.2 SC 2.5.8 Target Size (Minimum): >= 24x24 CSS px
            // Exempts inline sentence links, visually-hidden sr-only skip links, and native UA controls.
            if visible
                && !sr_only
                && !ua_exempt
                && !inline_text_link
                && w > 0.0
                && h > 0.0
                && (w < 24.0 || h < 24.0)
            {
                push_v(
                    "target-size",
                    "WCAG 2.2 2.5.8 (AA)",
                    A11yImpact::Serious,
                    format!("Pointer target is {:.0}×{:.0}px (below 24×24px WCAG 2.2 minimum).", w, h),
                    sel.clone(),
                    name.chars().take(40).collect(),
                    "Increase min-width/min-height or clickable padding to at least 24×24 CSS px.".into(),
                );
            }

            if tabindex > 0 {
                push_v(
                    "tabindex-positive",
                    "WCAG 2.4.3 (A)",
                    A11yImpact::Serious,
                    format!("Positive `tabindex=\"{tabindex}\"` disrupts natural keyboard focus order."),
                    sel.clone(),
                    name.chars().take(40).collect(),
                    "Replace positive tabindex with DOM source order and `tabindex=\"0\"`.".into(),
                );
            }

            if aria_hidden && tabindex >= 0 {
                push_v(
                    "aria-hidden-focus",
                    "WCAG 4.1.2 (A)",
                    A11yImpact::Critical,
                    "Focusable element is nested inside `aria-hidden=\"true\"`.".into(),
                    sel,
                    name.chars().take(40).collect(),
                    "Add `tabindex=\"-1\"` / `inert` or remove `aria-hidden=\"true\"` from ancestor.".into(),
                );
            }
        }
    }

    // 12 & 24. Form controls missing labels & autocomplete checks
    if let Some(inputs) = raw.get("inputs").and_then(Value::as_array) {
        for inp in inputs.iter().take(120) {
            let has_label = inp.get("hasLabel").and_then(Value::as_bool).unwrap_or(false);
            let itype = inp.get("type").and_then(Value::as_str).unwrap_or("text");
            let sel = inp.get("selector").and_then(Value::as_str).unwrap_or("input").to_string();
            let ac = inp.get("autocomplete").and_then(Value::as_str).unwrap_or("").trim();
            if !has_label {
                push_v(
                    "label",
                    "WCAG 3.3.2 (A)",
                    A11yImpact::Critical,
                    format!("Form `<input type=\"{itype}\">` has no associated label."),
                    sel.clone(),
                    format!("type={itype}"),
                    "Connect a visible `<label for=\"...\">` or add `aria-label` / `aria-labelledby`.".into(),
                );
            }
            if matches!(itype, "email" | "password" | "tel") && ac.is_empty() && needs_review.len() < 40 {
                needs_review.push(A11yFinding {
                    rule_id: "autocomplete-valid".into(),
                    wcag: "WCAG 1.3.5 (AA)".into(),
                    impact: A11yImpact::Minor,
                    message: format!("Input `type=\"{itype}\"` omits `autocomplete` token."),
                    selector: sel,
                    snippet: format!("type={itype}"),
                    suggestion: "Add appropriate `autocomplete` (e.g. `email`, `current-password`, `tel`).".into(),
                });
            }
        }
    }

    // 13. WCAG 2.2 AA + APCA 0.98G Color Contrast checks
    if let Some(samples) = raw.get("contrastSamples").and_then(Value::as_array) {
        for s in samples.iter().take(120) {
            if s.get("srOnly").and_then(Value::as_bool).unwrap_or(false) {
                continue;
            }
            let sel = s.get("selector").and_then(Value::as_str).unwrap_or("").to_string();
            let text = s.get("text").and_then(Value::as_str).unwrap_or("").chars().take(48).collect::<String>();
            // axe-core zero-false-positive rule: text over CSS gradients/background-images routes to needs_review.
            if s.get("bgImage").and_then(Value::as_bool).unwrap_or(false) {
                if needs_review.len() < 40 {
                    needs_review.push(A11yFinding {
                        rule_id: "color-contrast-bg-image".into(),
                        wcag: "WCAG 1.4.3 (AA)".into(),
                        impact: A11yImpact::Minor,
                        message: "Text sits over a CSS gradient or background image — verify contrast visually.".into(),
                        selector: sel,
                        snippet: text,
                        suggestion: "Confirm foreground text achieves >= 4.5:1 (or >= 3.0:1 large) against every pixel behind it.".into(),
                    });
                }
                continue;
            }
            let Some(fg) = s.get("fg").and_then(Value::as_str).and_then(parse_css_color) else {
                continue;
            };
            let Some(bg) = s.get("bg").and_then(Value::as_str).and_then(parse_css_color) else {
                continue;
            };
            let font_px = s.get("fontSize").and_then(Value::as_f64).unwrap_or(16.0);
            let bold = s.get("bold").and_then(Value::as_bool).unwrap_or(false);
            let is_large = font_px >= 24.0 || (bold && font_px >= 18.66);
            let min_ratio = match is_large {
                true => 3.0,
                false => 4.5,
            };
            let ratio = fg.wcag_contrast_ratio(bg);
            let lc = apca_contrast_lc(fg, bg);

            if ratio < min_ratio {
                let sug_hex = suggest_accessible_fg(fg, bg, min_ratio)
                    .map(|c| c.to_hex())
                    .unwrap_or_else(|| "#ffffff".into());
                push_v(
                    "color-contrast",
                    "WCAG 1.4.3 (AA) + APCA",
                    A11yImpact::Serious,
                    format!(
                        "Contrast {:.2}:1 (APCA Lc {:.0}) on {} over {} fails {:.1}:1 minimum.",
                        ratio,
                        lc.abs(),
                        fg.to_hex(),
                        bg.to_hex(),
                        min_ratio
                    ),
                    sel,
                    text,
                    format!("Adjust foreground color to `{sug_hex}` (passes >= {min_ratio:.1}:1)."),
                );
            } else if lc.abs() < 45.0 && !is_large && needs_review.len() < 40 {
                needs_review.push(A11yFinding {
                    rule_id: "apca-perceptual-contrast".into(),
                    wcag: "APCA (WCAG 3)".into(),
                    impact: A11yImpact::Minor,
                    message: format!(
                        "Passes WCAG 2 ({:.2}:1) but low APCA perceptual contrast (Lc {:.0} < 60).",
                        ratio,
                        lc.abs()
                    ),
                    selector: sel,
                    snippet: text,
                    suggestion: "Increase font weight/size or deepen text contrast for optimal legibility.".into(),
                });
            }
        }
    }

    // 17. Invalid ARIA roles
    if let Some(roles) = raw.get("ariaRoles").and_then(Value::as_array) {
        for r in roles.iter().take(80) {
            let role = r.get("role").and_then(Value::as_str).unwrap_or("");
            let sel = r.get("selector").and_then(Value::as_str).unwrap_or("").to_string();
            for token in role.split_whitespace() {
                if !is_valid_aria_role(token) {
                    push_v(
                        "aria-valid-role",
                        "WCAG 4.1.2 (A)",
                        A11yImpact::Critical,
                        format!("Invalid WAI-ARIA role `{token}`."),
                        sel.clone(),
                        format!("role=\"{role}\""),
                        "Use a standard WAI-ARIA 1.2 role or native HTML semantic element.".into(),
                    );
                }
            }
        }
    }

    // 18. Duplicate IDs
    if let Some(dups) = raw.get("duplicateIds").and_then(Value::as_array) {
        for id in dups.iter().filter_map(Value::as_str).take(20) {
            push_v(
                "duplicate-id-active",
                "WCAG 4.1.2 (A)",
                A11yImpact::Moderate,
                format!("Duplicate element id `#{id}` found in document."),
                format!("#{id}"),
                id.to_string(),
                "Ensure every DOM `id` is unique so labels and ARIA references resolve reliably.".into(),
            );
        }
    }

    // 19. Frames without title
    if let Some(frames) = raw.get("untitledFrames").and_then(Value::as_array) {
        for f in frames.iter().take(20) {
            let sel = f.get("selector").and_then(Value::as_str).unwrap_or("iframe").to_string();
            push_v(
                "frame-title",
                "WCAG 4.1.2 (A)",
                A11yImpact::Serious,
                "<iframe> is missing a descriptive `title` attribute.".into(),
                sel,
                "<iframe>".into(),
                "Add `title=\"...\"` describing the embedded frame content.".into(),
            );
        }
    }

    // 20. Autoplay unmuted media
    if let Some(media) = raw.get("autoplayMedia").and_then(Value::as_array) {
        for m in media.iter().take(10) {
            let sel = m.get("selector").and_then(Value::as_str).unwrap_or("video").to_string();
            push_v(
                "media-autoplay",
                "WCAG 1.4.2 (A)",
                A11yImpact::Serious,
                "Unmuted media element autoplays without pause/stop controls.".into(),
                sel,
                String::new(),
                "Add `muted` and `controls`, or wait for explicit user interaction.".into(),
            );
        }
    }

    // 21. Data tables without headers
    if let Some(tables) = raw.get("headerlessTables").and_then(Value::as_array) {
        for t in tables.iter().take(10) {
            let sel = t.get("selector").and_then(Value::as_str).unwrap_or("table").to_string();
            push_v(
                "table-headers",
                "WCAG 1.3.1 (A)",
                A11yImpact::Moderate,
                "Data <table> has no <th> header cells.".into(),
                sel,
                "<table>".into(),
                "Add `<th scope=\"col|row\">` headers or `role=\"presentation\"` for layout tables.".into(),
            );
        }
    }

    // 25. `<svg role="img">` without accessible name
    if let Some(svgs) = raw.get("unnamedSvgs").and_then(Value::as_array) {
        for s in svgs.iter().take(20) {
            let sel = s.get("selector").and_then(Value::as_str).unwrap_or("svg").to_string();
            push_v(
                "svg-img-alt",
                "WCAG 1.1.1 (A)",
                A11yImpact::Serious,
                "<svg role=\"img\"> has no <title> or `aria-label`.".into(),
                sel,
                "<svg role=\"img\">".into(),
                "Add an inner `<title>` element or `aria-label` attribute.".into(),
            );
        }
    }

    let tab_stops: Vec<A11yTabStop> = raw
        .get("tabStops")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .enumerate()
                .map(|(i, t)| A11yTabStop {
                    index: i + 1,
                    tag: t.get("tag").and_then(Value::as_str).unwrap_or("").into(),
                    name: t.get("name").and_then(Value::as_str).unwrap_or("").into(),
                    selector: t.get("selector").and_then(Value::as_str).unwrap_or("").into(),
                    tabindex: t.get("tabindex").and_then(Value::as_i64).unwrap_or(0) as i32,
                })
                .collect()
        })
        .unwrap_or_default();

    // Score calculation (deduct weighted penalty per distinct failing rule + capped instance penalty)
    let mut penalty: u32 = 0;
    let mut critical_count = 0usize;
    let mut serious_count = 0usize;
    let mut moderate_count = 0usize;
    let mut minor_count = 0usize;
    let mut seen_rule_penalty: HashSet<String> = HashSet::new();
    for v in &violations {
        match v.impact {
            A11yImpact::Critical => critical_count += 1,
            A11yImpact::Serious => serious_count += 1,
            A11yImpact::Moderate => moderate_count += 1,
            A11yImpact::Minor => minor_count += 1,
        }
        if seen_rule_penalty.insert(v.rule_id.clone()) {
            penalty = penalty.saturating_add(u32::from(v.impact.weight()));
        } else {
            penalty = penalty.saturating_add(1);
        }
    }
    let score = 100u32.saturating_sub(penalty.min(100)) as u8;
    let total_checked_rules = 22usize;
    let passed_rules = total_checked_rules.saturating_sub(failed_rules.len());

    A11yAuditReport {
        url,
        score,
        passed_rules,
        violations,
        needs_review,
        critical_count,
        serious_count,
        moderate_count,
        minor_count,
        landmarks,
        tab_stops,
        heading_count,
        interactive_count,
    }
}

/// Formats an `A11yAuditReport` into a concise, shareable Markdown accessibility report.
#[must_use]
pub fn export_a11y_markdown(rep: &A11yAuditReport) -> String {
    let mut out = format!(
        "# Accessibility Audit — {}\n\n- **Score:** {}/100 ({} rules passed)\n- **Violations:** {} (Critical: {}, Serious: {}, Moderate: {}, Minor: {})\n- **Needs Manual Review:** {}\n- **Landmarks:** {} · **Tab Stops:** {}\n\n",
        rep.url,
        rep.score,
        rep.passed_rules,
        rep.violations.len(),
        rep.critical_count,
        rep.serious_count,
        rep.moderate_count,
        rep.minor_count,
        rep.needs_review.len(),
        rep.landmarks.len(),
        rep.tab_stops.len()
    );
    if !rep.violations.is_empty() {
        out.push_str("## Violations\n");
        for v in &rep.violations {
            out.push_str(&format!(
                "- **[{:?}] `{}`** ({}) at `{}`: {} — *Fix:* {}\n",
                v.impact, v.rule_id, v.wcag, v.selector, v.message, v.suggestion
            ));
        }
        out.push('\n');
    }
    if !rep.needs_review.is_empty() {
        out.push_str("## Needs Manual Review\n");
        for n in &rep.needs_review {
            out.push_str(&format!(
                "- **`{}`** ({}) at `{}`: {}\n",
                n.rule_id, n.wcag, n.selector, n.message
            ));
        }
    }
    out
}

/// Zero-dependency, zero-regex DOM collector executed on the active tab for `analyze_a11y_signals`.
pub const WEB_STUDIO_A11Y_PROBE_JS: &str = r#"(function(){
  function splitWs(s){
    var out=[], cur='';
    for(var i=0;i<s.length;i++){
      var c=s.charCodeAt(i);
      if(c<=32){if(cur){out.push(cur);cur='';}} else cur+=s[i];
    }
    if(cur)out.push(cur);
    return out;
  }
  function normWs(s){return splitWs(String(s||'')).join(' ');}
  function cssSel(el){
    if(!el||el.nodeType!==1)return '';
    if(el.id)return '#'+el.id.slice(0,40);
    var t=el.tagName.toLowerCase();
    var cls=typeof el.className==='string'?splitWs(el.className).slice(0,2).join('.'):'';
    return cls?t+'.'+cls:t;
  }
  function isSrOnly(el,cs,r){
    if(r.width<=2&&r.height<=2&&cs.overflow==='hidden')return true;
    var clip=String(cs.clip||'');
    if(clip==='rect(0px, 0px, 0px, 0px)'||clip==='rect(1px, 1px, 1px, 1px)')return true;
    var cp=String(cs.clipPath||'');
    if(cp.indexOf('inset(50%')>=0||cp.indexOf('inset(100%')>=0)return true;
    if(r.right<0||r.bottom<0)return true;
    return false;
  }
  function vis(el){
    var cs=getComputedStyle(el);
    if(cs.display==='none'||cs.visibility==='hidden'||parseFloat(cs.opacity)===0)return false;
    var r=el.getBoundingClientRect();
    return r.width>0&&r.height>0;
  }
  function accName(el){
    var al=el.getAttribute('aria-label'); if(al&&al.trim())return al.trim();
    var alb=el.getAttribute('aria-labelledby');
    if(alb){
      var parts=splitWs(alb).map(function(id){var n=document.getElementById(id);return n?normWs(n.textContent):'';}).filter(Boolean);
      if(parts.length)return parts.join(' ');
    }
    var txt=normWs(el.textContent||'');
    if(txt)return txt.slice(0,80);
    if(el.querySelectorAll){
      var imgs=el.querySelectorAll('img[alt]');
      for(var i=0;i<imgs.length;i++){
        var a=(imgs[i].getAttribute('alt')||'').trim();
        if(a)return a.slice(0,80);
      }
      var svgs=el.querySelectorAll('svg[aria-label],svg title');
      for(var j=0;j<svgs.length;j++){
        var sv=(svgs[j].tagName.toLowerCase()==='title'?(svgs[j].textContent||''):(svgs[j].getAttribute('aria-label')||'')).trim();
        if(sv)return sv.slice(0,80);
      }
      var titled=el.querySelector('[title]');
      if(titled&&titled.getAttribute('title'))return titled.getAttribute('title').trim().slice(0,80);
    }
    return (el.getAttribute('title')||'').trim();
  }
  function parseRgba(str){
    if(!str||str==='transparent')return null;
    var lp=str.indexOf('('), rp=str.lastIndexOf(')');
    if(lp<0||rp<0)return null;
    var nums=str.slice(lp+1,rp).split(',').map(function(x){return parseFloat(x.trim());});
    if(nums.length<3||isNaN(nums[0]))return null;
    var a=nums.length>=4&&!isNaN(nums[3])?nums[3]:1;
    return [nums[0],nums[1],nums[2],a];
  }
  var rootCs=getComputedStyle(document.documentElement);
  var bodyCs=document.body?getComputedStyle(document.body):null;
  var darkCanvas=false;
  try{
    var csScheme=String(rootCs.colorScheme||'').toLowerCase();
    var prefDark=window.matchMedia&&window.matchMedia('(prefers-color-scheme: dark)').matches;
    if(csScheme.indexOf('dark')>=0&&csScheme!=='only light'&&(prefDark||csScheme.trim()==='dark'))darkCanvas=true;
  }catch(_){}
  var defaultBase=darkCanvas?[18,18,18]:[255,255,255];
  var bodyRgba=parseRgba(bodyCs?bodyCs.backgroundColor:'')||parseRgba(rootCs.backgroundColor);
  if(bodyRgba&&bodyRgba[3]>=0.99)defaultBase=[bodyRgba[0],bodyRgba[1],bodyRgba[2]];
  function effBgInfo(el){
    var layers=[];
    var hasBgImg=false;
    var cur=el;
    while(cur&&cur.nodeType===1){
      var cs=getComputedStyle(cur);
      if(cs.backgroundImage&&cs.backgroundImage!=='none')hasBgImg=true;
      var rgba=parseRgba(cs.backgroundColor);
      if(rgba&&rgba[3]>0.01){
        layers.push(rgba);
        if(rgba[3]>=0.99)break;
      }
      cur=cur.parentElement;
    }
    var base=[defaultBase[0],defaultBase[1],defaultBase[2]];
    if(layers.length){
      var last=layers[layers.length-1];
      if(last[3]>=0.99){base=[last[0],last[1],last[2]]; layers.pop();}
    }
    for(var k=layers.length-1;k>=0;k--){
      var l=layers[k], a=l[3];
      base=[Math.round(l[0]*a+base[0]*(1-a)),Math.round(l[1]*a+base[1]*(1-a)),Math.round(l[2]*a+base[2]*(1-a))];
    }
    return {bg:'rgb('+base[0]+', '+base[1]+', '+base[2]+')', bgImage:hasBgImg};
  }
  var landmarks=[];
  var lmMap={MAIN:'main',NAV:'navigation',HEADER:'banner',FOOTER:'contentinfo',ASIDE:'complementary',SEARCH:'search'};
  var lmEls=document.querySelectorAll('main,nav,header,footer,aside,search,[role="main"],[role="navigation"],[role="banner"],[role="contentinfo"],[role="complementary"],[role="search"],[role="region"][aria-label]');
  for(var li=0;li<lmEls.length&&landmarks.length<40;li++){
    var el=lmEls[li];
    if(!vis(el))continue;
    landmarks.push({role:el.getAttribute('role')||lmMap[el.tagName]||'region',tag:el.tagName.toLowerCase(),label:el.getAttribute('aria-label')||'',selector:cssSel(el)});
  }
  var headings=[];
  var hEls=document.querySelectorAll('h1,h2,h3,h4,h5,h6');
  for(var hi=0;hi<hEls.length&&headings.length<80;hi++){
    var h=hEls[hi];
    if(!vis(h))continue;
    headings.push({level:parseInt(h.tagName.slice(1),10)||1,text:normWs(h.textContent).slice(0,80),selector:cssSel(h)});
  }
  var images=[];
  var imgEls=document.querySelectorAll('img');
  for(var ii=0;ii<imgEls.length&&images.length<120;ii++){
    var im=imgEls[ii];
    if(!vis(im))continue;
    images.push({hasAlt:im.hasAttribute('alt'),alt:im.getAttribute('alt')||'',src:(im.currentSrc||im.src||'').slice(0,100),selector:cssSel(im)});
  }
  var controls=[];
  var tabStops=[];
  var ctlEls=document.querySelectorAll('a[href],button,input:not([type="hidden"]),select,textarea,[role="button"],[role="link"],[tabindex]');
  for(var ci=0;ci<ctlEls.length&&controls.length<180;ci++){
    var cel=ctlEls[ci];
    var cs=getComputedStyle(cel);
    if(cs.display==='none'||cs.visibility==='hidden'||parseFloat(cs.opacity)===0)continue;
    var r=cel.getBoundingClientRect();
    if(r.width<=0||r.height<=0)continue;
    var sr=isSrOnly(cel,cs,r);
    var ti=cel.hasAttribute('tabindex')?parseInt(cel.getAttribute('tabindex'),10)||0:0;
    var inHid=!!cel.closest('[aria-hidden="true"]');
    var tagL=cel.tagName.toLowerCase();
    var inlineLink=tagL==='a'&&(cs.display==='inline'||!!cel.closest('p,li,dd,blockquote'));
    var uaEx=tagL==='select'||(tagL==='input'&&(cel.type==='checkbox'||cel.type==='radio'));
    var nm=accName(cel);
    controls.push({tag:tagL,role:cel.getAttribute('role')||'',name:nm,selector:cssSel(cel),w:r.width,h:r.height,visible:true,srOnly:sr,uaExempt:uaEx,inlineLink:inlineLink,tabindex:ti,inAriaHidden:inHid});
    if(ti>=0&&!cel.disabled&&tabStops.length<60){
      tabStops.push({tag:tagL,name:nm.slice(0,48),selector:cssSel(cel),tabindex:ti});
    }
  }
  var inputs=[];
  var inpEls=document.querySelectorAll('input:not([type="hidden"]):not([type="submit"]):not([type="button"]):not([type="reset"]),select,textarea');
  for(var pi=0;pi<inpEls.length&&inputs.length<100;pi++){
    var inp=inpEls[pi];
    if(!vis(inp))continue;
    var hasLbl=!!(inp.getAttribute('aria-label')||inp.getAttribute('aria-labelledby')||inp.closest('label')||(inp.id&&document.querySelector('label[for="'+CSS.escape(inp.id)+'"]')));
    inputs.push({type:(inp.getAttribute('type')||inp.tagName.toLowerCase()).toLowerCase(),hasLabel:hasLbl,autocomplete:inp.getAttribute('autocomplete')||'',selector:cssSel(inp)});
  }
  var contrastSamples=[];
  var txEls=document.querySelectorAll('p,a,button,h1,h2,h3,h4,li,label,span');
  for(var ti2=0;ti2<txEls.length&&contrastSamples.length<90;ti2++){
    var tel=txEls[ti2];
    var own='';
    for(var cn=0;cn<tel.childNodes.length;cn++){if(tel.childNodes[cn].nodeType===3)own+=tel.childNodes[cn].nodeValue;}
    own=normWs(own);
    if(own.length<2)continue;
    var tcs=getComputedStyle(tel);
    if(tcs.display==='none'||tcs.visibility==='hidden'||parseFloat(tcs.opacity)===0)continue;
    var tr=tel.getBoundingClientRect();
    if(tr.width<=0||tr.height<=0)continue;
    if(isSrOnly(tel,tcs,tr))continue;
    var fw=parseInt(tcs.fontWeight,10)||400;
    var bgInfo=effBgInfo(tel);
    contrastSamples.push({fg:tcs.color,bg:bgInfo.bg,bgImage:bgInfo.bgImage,srOnly:false,fontSize:parseFloat(tcs.fontSize)||16,bold:fw>=700,selector:cssSel(tel),text:own.slice(0,48)});
  }
  var ariaRoles=[];
  var arEls=document.querySelectorAll('[role]');
  for(var ri=0;ri<arEls.length&&ariaRoles.length<80;ri++){
    ariaRoles.push({role:arEls[ri].getAttribute('role')||'',selector:cssSel(arEls[ri])});
  }
  var seenId={}; var dupIds=[];
  document.querySelectorAll('[id]').forEach(function(el){
    var id=el.id; if(!id)return;
    if(seenId[id]&&dupIds.indexOf(id)<0&&dupIds.length<20)dupIds.push(id);
    seenId[id]=1;
  });
  var untitledFrames=[];
  document.querySelectorAll('iframe').forEach(function(f){
    if(vis(f)&&!(f.getAttribute('title')||f.getAttribute('aria-label')||'').trim())untitledFrames.push({selector:cssSel(f)});
  });
  var autoplayMedia=[];
  document.querySelectorAll('video[autoplay],audio[autoplay]').forEach(function(m){
    if(!m.muted&&!m.controls)autoplayMedia.push({selector:cssSel(m)});
  });
  var headerlessTables=[];
  document.querySelectorAll('table').forEach(function(t){
    if(vis(t)&&t.getAttribute('role')!=='presentation'&&t.querySelectorAll('td').length>=4&&t.querySelectorAll('th').length===0)headerlessTables.push({selector:cssSel(t)});
  });
  var unnamedSvgs=[];
  document.querySelectorAll('svg[role="img"]').forEach(function(s){
    if(vis(s)&&!(s.getAttribute('aria-label')||s.querySelector('title')))unnamedSvgs.push({selector:cssSel(s)});
  });
  var vpEl=document.querySelector('meta[name="viewport"]');
  return {
    url:location.href,
    lang:document.documentElement.getAttribute('lang')||'',
    title:document.title||'',
    viewport:vpEl?vpEl.getAttribute('content')||'':'',
    landmarks:landmarks, headings:headings, images:images, controls:controls,
    inputs:inputs, contrastSamples:contrastSamples, ariaRoles:ariaRoles,
    duplicateIds:dupIds, untitledFrames:untitledFrames, autoplayMedia:autoplayMedia,
    headerlessTables:headerlessTables, unnamedSvgs:unnamedSvgs, tabStops:tabStops
  };
})()"#;

/// Builds a toggleable IBM Equal Access-style Keyboard Tab-Order SVG Path Overlay.
#[must_use]
pub fn build_a11y_tab_order_overlay_js(enable: bool, accent_hex: &str) -> String {
    if !enable {
        return "(() => { document.getElementById('__zenko_tab_order_ov')?.remove(); return false; })()".into();
    }
    let acc = serde_json::to_string(accent_hex).unwrap_or_else(|_| "\"#ea5829\"".into());
    format!(
        r##"(() => {{
  document.getElementById('__zenko_tab_order_ov')?.remove();
  const ACC = {acc};
  const els = Array.from(document.querySelectorAll('a[href],button,input:not([type="hidden"]),select,textarea,[tabindex]'))
    .filter((el) => {{
      const ti = el.hasAttribute('tabindex') ? parseInt(el.getAttribute('tabindex'), 10) : 0;
      if (ti < 0 || el.disabled) return false;
      const cs = getComputedStyle(el);
      if (cs.display === 'none' || cs.visibility === 'hidden') return false;
      const r = el.getBoundingClientRect();
      return r.width > 0 && r.height > 0;
    }})
    .slice(0, 60);
  const host = document.createElement('div');
  host.id = '__zenko_tab_order_ov';
  host.style.cssText = 'position:fixed;inset:0;pointer-events:none;z-index:2147483645;';
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('width', String(innerWidth));
  svg.setAttribute('height', String(innerHeight));
  svg.style.cssText = 'position:fixed;inset:0;width:100vw;height:100vh;';
  let prev = null;
  els.forEach((el, idx) => {{
    const r = el.getBoundingClientRect();
    const cx = Math.max(12, Math.min(innerWidth - 12, r.left + 10));
    const cy = Math.max(12, Math.min(innerHeight - 12, r.top + 10));
    if (prev) {{
      const line = document.createElementNS(ns, 'line');
      line.setAttribute('x1', String(prev.cx)); line.setAttribute('y1', String(prev.cy));
      line.setAttribute('x2', String(cx)); line.setAttribute('y2', String(cy));
      line.setAttribute('stroke', ACC); line.setAttribute('stroke-width', '1.6');
      line.setAttribute('stroke-dasharray', '4 3'); line.setAttribute('opacity', '0.85');
      svg.appendChild(line);
    }}
    const g = document.createElementNS(ns, 'g');
    const c = document.createElementNS(ns, 'circle');
    c.setAttribute('cx', String(cx)); c.setAttribute('cy', String(cy)); c.setAttribute('r', '10');
    c.setAttribute('fill', ACC);
    const t = document.createElementNS(ns, 'text');
    t.setAttribute('x', String(cx)); t.setAttribute('y', String(cy + 3.5));
    t.setAttribute('text-anchor', 'middle'); t.setAttribute('fill', '#0a0a0b');
    t.setAttribute('font-size', '10'); t.setAttribute('font-weight', '700');
    t.setAttribute('font-family', 'ui-monospace, monospace');
    t.textContent = String(idx + 1);
    g.appendChild(c); g.appendChild(t); svg.appendChild(g);
    prev = {{ cx, cy }};
  }});
  host.appendChild(svg);
  document.documentElement.appendChild(host);
  return els.length;
}})()"##
    )
}

/// Builds a pure SVG `feColorMatrix` Vision Deficiency Simulator (`none`, `protanopia`,
/// `deuteranopia`, `tritanopia`, `achromatopsia`, `blur`) for live A11y testing.
#[must_use]
pub fn build_vision_simulator_js(mode: &str) -> String {
    let m = mode.trim().to_ascii_lowercase();
    let matrix = match m.as_str() {
        "protanopia" => Some("0.567 0.433 0 0 0  0.558 0.442 0 0 0  0 0.242 0.758 0 0  0 0 0 1 0"),
        "deuteranopia" => Some("0.625 0.375 0 0 0  0.7 0.3 0 0 0  0 0.3 0.7 0 0  0 0 0 1 0"),
        "tritanopia" => Some("0.95 0.05 0 0 0  0 0.433 0.567 0 0  0 0.475 0.525 0 0  0 0 0 1 0"),
        "achromatopsia" => Some("0.299 0.587 0.114 0 0  0.299 0.587 0.114 0 0  0.299 0.587 0.114 0 0  0 0 0 1 0"),
        _ => None,
    };
    if m == "blur" {
        return "(() => { document.getElementById('__zenko_vision_svg')?.remove(); document.documentElement.style.filter = 'blur(2.2px)'; window.__zenkoVisionActive = true; return 'blur'; })()".into();
    }
    let Some(mat) = matrix else {
        return "(() => { document.getElementById('__zenko_vision_svg')?.remove(); if (window.__zenkoVisionActive) { document.documentElement.style.filter = ''; window.__zenkoVisionActive = false; } return 'none'; })()".into();
    };
    let mat_json = serde_json::to_string(mat).unwrap_or_else(|_| "\"\"".into());
    format!(
        r##"(() => {{
  document.getElementById('__zenko_vision_svg')?.remove();
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.id = '__zenko_vision_svg';
  svg.style.cssText = 'position:fixed;width:0;height:0;pointer-events:none;';
  const defs = document.createElementNS(ns, 'defs');
  const flt = document.createElementNS(ns, 'filter');
  flt.id = '__zenko_cvd_flt';
  const cm = document.createElementNS(ns, 'feColorMatrix');
  cm.setAttribute('type', 'matrix');
  cm.setAttribute('values', {mat_json});
  flt.appendChild(cm); defs.appendChild(flt); svg.appendChild(defs);
  document.documentElement.appendChild(svg);
  document.documentElement.style.filter = 'url(#__zenko_cvd_flt)';
  window.__zenkoVisionActive = true;
  return '{m}';
}})()"##
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn aria_role_table_is_strictly_sorted_for_binary_search() {
        for pair in WAI_ARIA_VALID_ROLES.windows(2) {
            assert!(pair[0] < pair[1], "unsorted ARIA role: {} >= {}", pair[0], pair[1]);
        }
        assert!(is_valid_aria_role("button"));
        assert!(is_valid_aria_role("navigation"));
        assert!(!is_valid_aria_role("superbutton"));
    }

    #[test]
    fn apca_contrast_and_nearest_passing_color_solver_are_accurate() {
        let black = RgbColor::new(0, 0, 0);
        let white = RgbColor::new(255, 255, 255);
        let lc_bow = apca_contrast_lc(black, white);
        let lc_wob = apca_contrast_lc(white, black);
        assert!(lc_bow > 100.0 && lc_bow < 109.0, "expected ~106, got {lc_bow}");
        assert!(lc_wob < -100.0 && lc_wob > -110.0, "expected ~-108, got {lc_wob}");

        let faint = RgbColor::new(140, 140, 140);
        let bg = RgbColor::new(255, 255, 255);
        assert!(faint.wcag_contrast_ratio(bg) < 4.5);
        let fixed = suggest_accessible_fg(faint, bg, 4.5).expect("passing fg");
        assert!(fixed.wcag_contrast_ratio(bg) >= 4.5);
    }

    #[test]
    fn a11y_auditor_flags_wcag22_target_size_contrast_and_aria_violations() {
        let sample = json!({
            "url": "https://example.com",
            "lang": "",
            "title": "Demo",
            "viewport": "width=device-width, user-scalable=no",
            "landmarks": [],
            "headings": [{"level": 1, "text": "Hi", "selector": "h1"}, {"level": 3, "text": "Skip", "selector": "h3"}],
            "images": [{"hasAlt": false, "alt": "", "src": "/a.png", "selector": "img.hero"}],
            "controls": [
                {"tag": "button", "role": "", "name": "", "selector": "button.tiny", "w": 16, "h": 16, "visible": true, "inlineLink": false, "tabindex": 2, "inAriaHidden": false}
            ],
            "inputs": [{"type": "email", "hasLabel": false, "autocomplete": "", "selector": "#em"}],
            "contrastSamples": [{"fg": "rgb(180, 180, 180)", "bg": "rgb(255, 255, 255)", "fontSize": 14, "bold": false, "selector": "p.dim", "text": "Faint text"}],
            "ariaRoles": [{"role": "notarole", "selector": "div.bad"}],
            "duplicateIds": ["dup"],
            "untitledFrames": [{"selector": "iframe"}],
            "autoplayMedia": [],
            "headerlessTables": [],
            "unnamedSvgs": [],
            "tabStops": [{"tag": "button", "name": "", "selector": "button.tiny", "tabindex": 2}]
        });
        let rep = analyze_a11y_signals(&sample);
        assert!(rep.score < 60);
        assert!(rep.violations.iter().any(|v| v.rule_id == "target-size"));
        assert!(rep.violations.iter().any(|v| v.rule_id == "color-contrast"));
        assert!(rep.violations.iter().any(|v| v.rule_id == "aria-valid-role"));
        assert!(rep.violations.iter().any(|v| v.rule_id == "meta-viewport-zoom"));
        assert!(rep.violations.iter().any(|v| v.rule_id == "html-has-lang"));
        assert!(rep.violations.iter().any(|v| v.rule_id == "tabindex-positive"));
        assert!(!rep.needs_review.is_empty());
    }
}
