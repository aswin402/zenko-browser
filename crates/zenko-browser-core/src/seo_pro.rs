//! Native Pure-Rust Tech Stack v2 (`enthec/webappanalyzer`-grade), Technical SEO Pro
//! (Detailed SEO + META SEO Inspector + SEO Minion + Ahrefs/MozBar local tools),
//! Redirect Path Analyzer, Core Web Vitals Grader, and Free Keyword / Readability Intelligence
//! (SEOquake + Keywords Everywhere — 100% offline/local, zero paid API keys, zero ad-hoc regex).

use crate::web_studio::{TechStackReport, analyze_seo_signals, detect_tech_stack};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

// ─── 1. Tech Stack v2 (HTTP Headers + Cookies + Implication Graph + Security Grade) ───

#[derive(Debug, Clone, Copy)]
struct HeaderTechRule {
    header_lc: &'static str,
    needle_lc: &'static str,
    name: &'static str,
    category: &'static str,
    confidence: u8,
    implies: &'static [&'static str],
}

const HEADER_TECH_RULES: &[HeaderTechRule] = &[
    HeaderTechRule { header_lc: "cf-ray", needle_lc: "", name: "Cloudflare", category: "CDN", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "cf-cache-status", needle_lc: "", name: "Cloudflare", category: "CDN", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "x-vercel-id", needle_lc: "", name: "Vercel", category: "Hosting / PaaS", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "x-nextjs-cache", needle_lc: "", name: "Next.js", category: "Framework", confidence: 100, implies: &["React", "Node.js"] },
    HeaderTechRule { header_lc: "x-powered-by", needle_lc: "next.js", name: "Next.js", category: "Framework", confidence: 100, implies: &["React", "Node.js"] },
    HeaderTechRule { header_lc: "x-powered-by", needle_lc: "express", name: "Express", category: "Web Server", confidence: 100, implies: &["Node.js"] },
    HeaderTechRule { header_lc: "x-powered-by", needle_lc: "php", name: "PHP", category: "Language", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "x-powered-by", needle_lc: "asp.net", name: "ASP.NET", category: "Framework", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "server", needle_lc: "nginx", name: "Nginx", category: "Web Server", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "server", needle_lc: "openresty", name: "OpenResty", category: "Web Server", confidence: 100, implies: &["Nginx"] },
    HeaderTechRule { header_lc: "server", needle_lc: "apache", name: "Apache HTTP Server", category: "Web Server", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "server", needle_lc: "ats/", name: "Apache Traffic Server", category: "CDN / Proxy", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "server", needle_lc: "haproxy", name: "HAProxy", category: "Proxy", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "server", needle_lc: "envoy", name: "Envoy", category: "Proxy", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "server", needle_lc: "litespeed", name: "LiteSpeed", category: "Web Server", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "server", needle_lc: "microsoft-iis", name: "Microsoft IIS", category: "Web Server", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "server", needle_lc: "caddy", name: "Caddy", category: "Web Server", confidence: 100, implies: &["Go"] },
    HeaderTechRule { header_lc: "server", needle_lc: "cloudflare", name: "Cloudflare", category: "CDN", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "server", needle_lc: "cloudfront", name: "Amazon CloudFront", category: "CDN", confidence: 100, implies: &["AWS"] },
    HeaderTechRule { header_lc: "server", needle_lc: "github.com", name: "GitHub", category: "Hosting / PaaS", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "via", needle_lc: "varnish", name: "Varnish", category: "Cache / Proxy", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "x-varnish", needle_lc: "", name: "Varnish", category: "Cache / Proxy", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "x-amz-cf-id", needle_lc: "", name: "Amazon CloudFront", category: "CDN", confidence: 100, implies: &["AWS"] },
    HeaderTechRule { header_lc: "x-fastly-request-id", needle_lc: "", name: "Fastly", category: "CDN", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "x-served-by", needle_lc: "cache-", name: "Fastly", category: "CDN", confidence: 90, implies: &[] },
    HeaderTechRule { header_lc: "x-akamai-transformed", needle_lc: "", name: "Akamai", category: "CDN", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "x-nf-request-id", needle_lc: "", name: "Netlify", category: "Hosting / PaaS", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "fly-request-id", needle_lc: "", name: "Fly.io", category: "Hosting / PaaS", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "x-shopify-stage", needle_lc: "", name: "Shopify", category: "Ecommerce", confidence: 100, implies: &["Cloudflare"] },
    HeaderTechRule { header_lc: "x-drupal-cache", needle_lc: "", name: "Drupal", category: "CMS", confidence: 100, implies: &["PHP"] },
    HeaderTechRule { header_lc: "x-github-request-id", needle_lc: "", name: "GitHub", category: "Hosting / PaaS", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "alt-svc", needle_lc: "h3", name: "HTTP/3", category: "Protocol", confidence: 100, implies: &[] },
    HeaderTechRule { header_lc: "strict-transport-security", needle_lc: "", name: "HSTS", category: "Security", confidence: 100, implies: &[] },
];

const COOKIE_TECH_RULES: &[(&str, &str, &str, &[&str])] = &[
    ("phpsessid", "PHP", "Language", &[]),
    ("jsessionid", "Java Servlet", "Language", &[]),
    ("asp.net_sessionid", "ASP.NET", "Framework", &[]),
    ("laravel_session", "Laravel", "Framework", &["PHP"]),
    ("csrftoken", "Django", "Framework", &["Python"]),
    ("_shopify_y", "Shopify", "Ecommerce", &[]),
    ("wordpress_logged_in", "WordPress", "CMS", &["PHP"]),
    ("__cf_bm", "Cloudflare", "CDN", &[]),
    ("_rails_session", "Ruby on Rails", "Framework", &["Ruby"]),
];

/// Declarative implication graph (`detected_name_lc -> &[(implied_name, category)]`).
const TECH_IMPLIES_TABLE: &[(&str, &[(&str, &str)])] = &[
    ("next.js", &[("React", "Framework"), ("Node.js", "Runtime")]),
    ("nuxt", &[("Vue.js", "Framework"), ("Node.js", "Runtime")]),
    ("sveltekit", &[("Svelte", "Framework")]),
    ("gatsby", &[("React", "Framework"), ("GraphQL", "API")]),
    ("remix", &[("React", "Framework")]),
    ("wordpress", &[("PHP", "Language")]),
    ("mediawiki", &[("PHP", "Language")]),
    ("drupal", &[("PHP", "Language")]),
    ("laravel", &[("PHP", "Language")]),
    ("ruby on rails", &[("Ruby", "Language")]),
    ("shopify", &[("Cloudflare", "CDN")]),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityHeaderCheck {
    pub header: String,
    pub present: bool,
    pub value: String,
    pub note: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityHeadersAudit {
    pub grade: String,
    pub score: u8,
    pub checks: Vec<SecurityHeaderCheck>,
}

/// Grades HTTP response security headers (`A+` through `F`) deterministically.
#[must_use]
pub fn audit_security_headers(headers: &BTreeMap<String, String>) -> SecurityHeadersAudit {
    let lower: HashMap<String, String> = headers
        .iter()
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    let specs: &[(&str, u8, &str)] = &[
        ("strict-transport-security", 20, "Enforces HTTPS against protocol downgrade."),
        ("content-security-policy", 25, "Mitigates XSS and unauthorized script injection."),
        ("x-content-type-options", 15, "Prevents MIME-sniffing (`nosniff`)."),
        ("x-frame-options", 15, "Defends against clickjacking (or CSP `frame-ancestors`)."),
        ("referrer-policy", 15, "Controls cross-origin Referer header leakage."),
        ("permissions-policy", 10, "Restricts camera, mic, geolocation, and sensor APIs."),
    ];
    let mut score: u8 = 0;
    let mut checks = Vec::with_capacity(specs.len());
    let has_csp_frame = lower
        .get("content-security-policy")
        .is_some_and(|v| v.to_ascii_lowercase().contains("frame-ancestors"));

    for &(h, pts, note) in specs {
        let val = lower.get(h).cloned().unwrap_or_default();
        let present = !val.is_empty() || (h == "x-frame-options" && has_csp_frame);
        if present {
            score = score.saturating_add(pts);
        }
        checks.push(SecurityHeaderCheck {
            header: h.to_string(),
            present,
            value: if val.is_empty() && h == "x-frame-options" && has_csp_frame {
                "Covered by CSP frame-ancestors".into()
            } else {
                val.chars().take(120).collect()
            },
            note: note.to_string(),
        });
    }
    let grade = match score {
        95..=100 => "A+",
        85..=94 => "A",
        70..=84 => "B",
        55..=69 => "C",
        35..=54 => "D",
        _ => "F",
    }
    .to_string();
    SecurityHeadersAudit { grade, score, checks }
}

/// Single technology detection record in Tech Stack v2 with parsed version and multi-signal evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedTechV2 {
    pub name: String,
    pub category: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub confidence: u8,
    pub evidence: Vec<String>,
}

/// Enhanced Tech Stack v2 report combining DOM/JS/Meta signals with HTTP response headers,
/// cookie fingerprints, Wappalyzer-style implication expansion, and security header grading.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TechStackV2Report {
    pub url: String,
    pub total: usize,
    pub technologies: Vec<DetectedTechV2>,
    pub security_headers: SecurityHeadersAudit,
}

#[must_use]
pub fn detect_tech_stack_v2(
    dom_raw: &Value,
    response_headers: &BTreeMap<String, String>,
    cookie_names: &[String],
) -> TechStackV2Report {
    let base: TechStackReport = detect_tech_stack(dom_raw);
    let mut by_name: BTreeMap<String, DetectedTechV2> = BTreeMap::new();
    for t in base.technologies {
        let conf = match t.confidence.as_str() {
            "high" => 100,
            "medium" => 75,
            _ => 50,
        };
        let ev = if t.evidence.is_empty() {
            Vec::new()
        } else {
            vec![t.evidence]
        };
        by_name.insert(
            t.name.to_ascii_lowercase(),
            DetectedTechV2 {
                name: t.name,
                category: t.category,
                version: None,
                confidence: conf,
                evidence: ev,
            },
        );
    }

    fn upsert_tech(
        by_name: &mut BTreeMap<String, DetectedTechV2>,
        name: &str,
        cat: &str,
        conf: u8,
        ev: String,
        ver: Option<String>,
    ) {
        let key = name.to_ascii_lowercase();
        let entry = by_name.entry(key).or_insert_with(|| DetectedTechV2 {
            name: name.to_string(),
            category: cat.to_string(),
            version: ver.clone(),
            confidence: conf,
            evidence: Vec::new(),
        });
        entry.confidence = entry.confidence.max(conf);
        if entry.version.is_none() {
            entry.version = ver;
        }
        if !entry.evidence.contains(&ev) && entry.evidence.len() < 4 {
            entry.evidence.push(ev);
        }
    }

    // Parse `<meta name="generator">` version strings (e.g., "MediaWiki 1.44.0", "WordPress 6.7.1", "Hugo 0.140.2")
    if let Some(gen_raw) = dom_raw.get("generator").and_then(Value::as_str) {
        let g = gen_raw.trim();
        let g_lc = g.to_ascii_lowercase();
        for &(needle, name, cat) in &[
            ("mediawiki", "MediaWiki", "Wiki / CMS"),
            ("wordpress", "WordPress", "CMS"),
            ("hugo", "Hugo", "Static Site"),
            ("drupal", "Drupal", "CMS"),
            ("ghost", "Ghost", "CMS"),
            ("docusaurus", "Docusaurus", "Docs"),
        ] {
            if g_lc.contains(needle) {
                let ver = extract_header_version(g, needle);
                upsert_tech(
                    &mut by_name,
                    name,
                    cat,
                    100,
                    format!("meta:generator({g})"),
                    ver,
                );
            }
        }
    }

    // Match HTTP response headers
    for (hk, hv) in response_headers {
        let hk_lc = hk.trim().to_ascii_lowercase();
        let hv_lc = hv.trim().to_ascii_lowercase();
        for rule in HEADER_TECH_RULES {
            if hk_lc == rule.header_lc
                && (rule.needle_lc.is_empty() || hv_lc.contains(rule.needle_lc))
            {
                let ver = extract_header_version(hv, rule.needle_lc);
                upsert_tech(
                    &mut by_name,
                    rule.name,
                    rule.category,
                    rule.confidence,
                    format!("header:{hk}"),
                    ver,
                );
                for &imp in rule.implies {
                    upsert_tech(
                        &mut by_name,
                        imp,
                        "Runtime / Platform",
                        80,
                        format!("implied-by:{}", rule.name),
                        None,
                    );
                }
            }
        }
    }

    // Match cookie names (names only — never values!)
    for cname in cookie_names {
        let lc = cname.trim().to_ascii_lowercase();
        for &(needle, name, cat, cookie_implies) in COOKIE_TECH_RULES {
            if lc == needle || lc.starts_with(needle) {
                upsert_tech(&mut by_name, name, cat, 90, format!("cookie:{cname}"), None);
                for &imp in cookie_implies {
                    upsert_tech(
                        &mut by_name,
                        imp,
                        "Runtime / Platform",
                        80,
                        format!("implied-by:{name}"),
                        None,
                    );
                }
            }
        }
    }

    // Expand implication graph deterministically (single pass + fixpoint)
    let snapshot: Vec<String> = by_name.keys().cloned().collect();
    for det in snapshot {
        for &(src, implied_list) in TECH_IMPLIES_TABLE {
            if det == src {
                for &(imp_name, imp_cat) in implied_list {
                    upsert_tech(
                        &mut by_name,
                        imp_name,
                        imp_cat,
                        80,
                        format!("implied-by:{src}"),
                        None,
                    );
                }
            }
        }
    }

    let mut technologies: Vec<DetectedTechV2> = by_name.into_values().collect();
    technologies.sort_by(|a, b| {
        a.category
            .cmp(&b.category)
            .then_with(|| b.confidence.cmp(&a.confidence))
            .then_with(|| a.name.cmp(&b.name))
    });
    let total = technologies.len();
    let security_headers = audit_security_headers(response_headers);

    TechStackV2Report {
        url: base.url,
        total,
        technologies,
        security_headers,
    }
}

fn extract_header_version(header_val: &str, needle_lc: &str) -> Option<String> {
    if needle_lc.is_empty() {
        return None;
    }
    let lc = header_val.to_ascii_lowercase();
    let idx = lc.find(needle_lc)?;
    let rest = &header_val[idx + needle_lc.len()..];
    let after_sep = rest.trim_start_matches(['/', ' ', '-']);
    let mut ver = String::new();
    for b in after_sep.bytes() {
        if b.is_ascii_digit() || b == b'.' {
            ver.push(b as char);
        } else {
            break;
        }
    }
    let clean = ver.trim_matches('.');
    (clean.contains('.') && clean.len() <= 16).then(|| clean.to_string())
}

// ─── 2. SERP Pixel Width, Structured Data Validator, Core Web Vitals & SEO Pro ───

/// Deterministic proportional glyph pixel-width estimator for Google SERP previews
/// (title renders ~20px Arial, description ~14px Arial; desktop cutoffs ~580px / ~920px).
#[must_use]
pub fn estimate_serp_pixel_width(text: &str, font_px: f64) -> u32 {
    let mut units = 0.0_f64;
    for ch in text.chars() {
        let w = match ch {
            'i' | 'l' | 'I' | '!' | '|' | '.' | ',' | ':' | ';' | '\'' => 0.28,
            'f' | 'j' | 'r' | 't' | '(' | ')' | '[' | ']' | '/' | '\\' | ' ' => 0.34,
            'm' | 'w' | 'M' | 'W' | '@' | '%' => 0.86,
            'A'..='Z' => 0.68,
            '0'..='9' => 0.56,
            _ if ch.is_ascii() => 0.54,
            _ => 0.92, // CJK / wide emoji
        };
        units += w;
    }
    (units * font_px).round() as u32
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaEntityAudit {
    pub schema_type: String,
    pub format: String,
    pub valid: bool,
    pub missing_required: Vec<String>,
    pub properties_count: usize,
}

/// Declarative required Schema.org properties per `@type` (zero if/else ladders).
const SCHEMA_REQUIRED_PROPS: &[(&str, &[&str])] = &[
    ("article", &["headline", "author"]),
    ("newsarticle", &["headline", "datePublished"]),
    ("blogposting", &["headline", "author"]),
    ("product", &["name", "offers"]),
    ("faqpage", &["mainEntity"]),
    ("breadcrumblist", &["itemListElement"]),
    ("organization", &["name"]),
    ("website", &["name", "url"]),
    ("recipe", &["name", "recipeIngredient"]),
    ("event", &["name", "startDate", "location"]),
    ("videoobject", &["name", "thumbnailUrl", "uploadDate"]),
    ("softwareapplication", &["name"]),
];

fn validate_schema_object(obj: &serde_json::Map<String, Value>, out: &mut Vec<SchemaEntityAudit>) {
    if out.len() >= 40 {
        return;
    }
    if let Some(Value::Array(graph)) = obj.get("@graph") {
        for node in graph {
            if let Some(m) = node.as_object() {
                validate_schema_object(m, out);
            }
        }
    }
    if let Some(ty_val) = obj.get("@type") {
        let ty = match ty_val {
            Value::String(s) => s.clone(),
            Value::Array(a) => a
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", "),
            _ => String::new(),
        };
        if !ty.is_empty() {
            let ty_lc = ty.split(',').next().unwrap_or("").trim().to_ascii_lowercase();
            let req = SCHEMA_REQUIRED_PROPS
                .iter()
                .find(|&&(k, _)| k == ty_lc)
                .map(|&(_, r)| r)
                .unwrap_or(&[]);
            let missing: Vec<String> = req
                .iter()
                .filter(|&&prop| !obj.contains_key(prop))
                .map(|&p| p.to_string())
                .collect();
            out.push(SchemaEntityAudit {
                schema_type: ty,
                format: "json-ld".into(),
                valid: missing.is_empty(),
                missing_required: missing,
                properties_count: obj.len(),
            });
        }
    }
}

/// Validates an array of raw JSON-LD strings extracted from `<script type="application/ld+json">`.
#[must_use]
pub fn validate_json_ld_blocks(blocks: &[String]) -> Vec<SchemaEntityAudit> {
    let mut out = Vec::new();
    for raw in blocks.iter().take(24) {
        match serde_json::from_str::<Value>(raw.trim()) {
            Ok(Value::Object(map)) => validate_schema_object(&map, &mut out),
            Ok(Value::Array(arr)) => {
                for item in arr {
                    if let Some(map) = item.as_object() {
                        validate_schema_object(map, &mut out);
                    }
                }
            }
            _ => {
                out.push(SchemaEntityAudit {
                    schema_type: "ParseError".into(),
                    format: "json-ld".into(),
                    valid: false,
                    missing_required: vec!["Invalid JSON syntax".into()],
                    properties_count: 0,
                });
            }
        }
    }
    out
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CoreWebVitalsReport {
    pub ttfb_ms: Option<f64>,
    pub fcp_ms: Option<f64>,
    pub lcp_ms: Option<f64>,
    pub cls: Option<f64>,
    pub ttfb_rating: String,
    pub fcp_rating: String,
    pub lcp_rating: String,
    pub cls_rating: String,
}

#[must_use]
pub fn grade_core_web_vitals(raw: &Value) -> CoreWebVitalsReport {
    let rate = |val: Option<f64>, good: f64, poor: f64| -> String {
        match val {
            None => "n/a".into(),
            Some(v) if v <= good => "good".into(),
            Some(v) if v <= poor => "needs_improvement".into(),
            Some(_) => "poor".into(),
        }
    };
    let ttfb = raw.get("ttfb").and_then(Value::as_f64);
    let fcp = raw.get("fcp").and_then(Value::as_f64);
    let lcp = raw.get("lcp").and_then(Value::as_f64);
    let cls = raw.get("cls").and_then(Value::as_f64);
    CoreWebVitalsReport {
        ttfb_ms: ttfb,
        fcp_ms: fcp,
        lcp_ms: lcp,
        cls,
        ttfb_rating: rate(ttfb, 800.0, 1800.0),
        fcp_rating: rate(fcp, 1800.0, 3000.0),
        lcp_rating: rate(lcp, 2500.0, 4000.0),
        cls_rating: rate(cls, 0.1, 0.25),
    }
}

// ─── 3. Pure-Rust Keyword Density (1–4-gram), Prominence & Flesch-Kincaid Readability ───

/// Strictly sorted English stop-word table for O(log N) binary-search filtering.
const STOP_WORDS: &[&str] = &[
    "a", "about", "above", "after", "again", "all", "am", "an", "and", "any", "are", "as", "at",
    "be", "because", "been", "before", "being", "below", "between", "both", "but", "by", "can",
    "could", "did", "do", "does", "doing", "down", "during", "each", "few", "for", "from", "get",
    "had", "has", "have", "having", "he", "her", "here", "hers", "him", "his", "how", "i", "if",
    "in", "into", "is", "it", "its", "just", "me", "more", "most", "my", "no", "nor", "not", "now",
    "of", "off", "on", "once", "only", "or", "other", "our", "out", "over", "own", "same", "she",
    "should", "so", "some", "such", "than", "that", "the", "their", "them", "then", "there",
    "these", "they", "this", "those", "through", "to", "too", "under", "until", "up", "very",
    "was", "we", "were", "what", "when", "where", "which", "while", "who", "whom", "why", "will",
    "with", "would", "you", "your",
];

fn is_stop_word(w: &str) -> bool {
    STOP_WORDS.binary_search(&w).is_ok()
}

fn tokenize_words(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in raw.chars() {
        if ch.is_alphanumeric() || (ch == '-' && !cur.is_empty()) {
            cur.push(ch.to_ascii_lowercase());
        } else if !cur.is_empty() {
            let trimmed = cur.trim_matches('-');
            if trimmed.len() >= 2 {
                out.push(trimmed.to_string());
            }
            cur.clear();
        }
    }
    let trimmed = cur.trim_matches('-');
    if trimmed.len() >= 2 {
        out.push(trimmed.to_string());
    }
    out
}

fn count_syllables_en(word: &str) -> u32 {
    let bytes = word.as_bytes();
    if bytes.len() <= 3 {
        return 1;
    }
    let is_vowel = |b: u8| matches!(b.to_ascii_lowercase(), b'a' | b'e' | b'i' | b'o' | b'u' | b'y');
    let mut count = 0u32;
    let mut prev_v = false;
    for &b in bytes {
        let v = is_vowel(b);
        if v && !prev_v {
            count += 1;
        }
        prev_v = v;
    }
    if bytes.last().is_some_and(|&b| b.eq_ignore_ascii_case(&b'e')) && count > 1 {
        count -= 1;
    }
    count.max(1)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeywordPhraseStat {
    pub phrase: String,
    pub ngram: u8,
    pub count: usize,
    pub density_pct: f64,
    pub prominence: f64,
    pub in_title: bool,
    pub in_h1: bool,
    pub in_url: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct KeywordReadabilityReport {
    pub word_count: usize,
    pub sentence_count: usize,
    pub reading_time_mins: u32,
    pub flesch_reading_ease: f64,
    pub flesch_kincaid_grade: f64,
    pub readability_label: String,
    pub unigrams: Vec<KeywordPhraseStat>,
    pub bigrams: Vec<KeywordPhraseStat>,
    pub trigrams: Vec<KeywordPhraseStat>,
}

/// Strictly sorted boilerplate / URL / unit noise tokens excluded from SEO keyword phrases.
const KEYWORD_NOISE_TOKENS: &[&str] = &[
    "com", "css", "gif", "htm", "html", "http", "https", "jpg", "js", "md", "net", "org", "pdf",
    "php", "png", "px", "svg", "webp", "www",
];

fn is_keyword_noise(w: &str) -> bool {
    if is_stop_word(w) || KEYWORD_NOISE_TOKENS.binary_search(&w).is_ok() {
        return true;
    }
    // Reject pure numbers or compact metric counters like `16`, `3k`, `24px`, `2026`.
    let bytes = w.as_bytes();
    if bytes.first().is_some_and(u8::is_ascii_digit) {
        return true;
    }
    false
}

/// Computes SEOquake / Keywords Everywhere-style 1-gram, 2-gram, 3-gram keyword density &
/// prominence + Flesch-Kincaid Readability locally in pure Rust.
#[must_use]
pub fn analyze_keywords_and_readability(
    body_text: &str,
    title: &str,
    h1: &str,
    url: &str,
) -> KeywordReadabilityReport {
    let words = tokenize_words(body_text);
    let word_count = words.len();
    let punct_sentences = body_text
        .chars()
        .filter(|&c| matches!(c, '.' | '!' | '?'))
        .count();
    let line_blocks = body_text
        .lines()
        .filter(|l| l.split_whitespace().count() >= 4)
        .count();
    let sentence_count = punct_sentences.max(line_blocks / 2).max(1);
    let syllables: u64 = words.iter().map(|w| u64::from(count_syllables_en(w))).sum();
    let w_f = (word_count.max(1)) as f64;
    let s_f = sentence_count as f64;
    let syl_f = syllables.max(1) as f64;

    let fre = (206.835 - 1.015 * (w_f / s_f) - 84.6 * (syl_f / w_f)).clamp(0.0, 100.0);
    let fk_grade = (0.39 * (w_f / s_f) + 11.8 * (syl_f / w_f) - 15.59).clamp(0.0, 20.0);
    let readability_label = match fre as u32 {
        80..=100 => "Very Easy",
        65..=79 => "Easy / Conversational",
        50..=64 => "Standard",
        30..=49 => "Technical / Difficult",
        _ => "Academic / Dense",
    }
    .to_string();

    let title_lc = title.to_ascii_lowercase();
    let h1_lc = h1.to_ascii_lowercase();
    let url_lc = url.to_ascii_lowercase();

    let extract_ngrams = |n: usize| -> Vec<KeywordPhraseStat> {
        let mut counts: HashMap<String, usize> = HashMap::new();
        if words.len() >= n {
            for win in words.windows(n) {
                if is_keyword_noise(&win[0]) || is_keyword_noise(&win[n - 1]) {
                    continue;
                }
                if win.iter().any(|w| w.as_bytes().first().is_some_and(u8::is_ascii_digit)) {
                    continue;
                }
                let phrase = win.join(" ");
                *counts.entry(phrase).or_insert(0) += 1;
            }
        }
        let mut items: Vec<KeywordPhraseStat> = counts
            .into_iter()
            .filter(|(_, c)| *c >= if n == 1 { 2 } else { 2 } || word_count < 60)
            .map(|(phrase, count)| {
                let in_title = title_lc.contains(&phrase);
                let in_h1 = h1_lc.contains(&phrase);
                let in_url = url_lc.contains(&phrase.replace(' ', "-")) || url_lc.contains(&phrase);
                let density = ((count as f64 * n as f64 / w_f) * 10000.0).round() / 100.0;
                let prominence = (count as f64)
                    + if in_title { 4.0 } else { 0.0 }
                    + if in_h1 { 3.0 } else { 0.0 }
                    + if in_url { 2.5 } else { 0.0 };
                KeywordPhraseStat {
                    phrase,
                    ngram: n as u8,
                    count,
                    density_pct: density,
                    prominence: (prominence * 10.0).round() / 10.0,
                    in_title,
                    in_h1,
                    in_url,
                }
            })
            .collect();
        items.sort_by(|a, b| {
            b.prominence
                .partial_cmp(&a.prominence)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.count.cmp(&a.count))
                .then_with(|| a.phrase.cmp(&b.phrase))
        });
        items.truncate(15);
        items
    };

    KeywordReadabilityReport {
        word_count,
        sentence_count,
        reading_time_mins: ((word_count as f64) / 225.0).ceil().max(1.0) as u32,
        flesch_reading_ease: (fre * 10.0).round() / 10.0,
        flesch_kincaid_grade: (fk_grade * 10.0).round() / 10.0,
        readability_label,
        unigrams: extract_ngrams(1),
        bigrams: extract_ngrams(2),
        trigrams: extract_ngrams(3),
    }
}

// ─── 4. Redirect Path & HTTP Hop Chain Analyzer (Ayima Redirect Path) ───

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedirectHop {
    pub index: usize,
    pub url: String,
    pub status: u16,
    pub hop_kind: String, // "http_301" | "http_302" | "meta_refresh" | "final" | "error"
    pub location: Option<String>,
    pub headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedirectChainReport {
    pub start_url: String,
    pub final_url: String,
    pub final_status: u16,
    pub total_hops: usize,
    pub has_loop: bool,
    pub warnings: Vec<String>,
    pub hops: Vec<RedirectHop>,
    pub security_headers: SecurityHeadersAudit,
}

/// Resolves a relative or absolute HTTP `Location` (or `<meta refresh>`) redirect target against
/// `base_url` deterministically without external URL crates or regex.
#[must_use]
pub fn resolve_redirect_location(base_url: &str, location: &str) -> Option<String> {
    let loc = location.trim();
    if loc.is_empty() {
        return None;
    }
    if loc.starts_with("https://") || loc.starts_with("http://") {
        return Some(loc.to_string());
    }
    let (scheme, rest) = base_url.split_once("://")?;
    let origin_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..origin_end];
    if let Some(proto_rel) = loc.strip_prefix("//") {
        return Some(format!("{scheme}://{proto_rel}"));
    }
    if loc.starts_with('/') {
        return Some(format!("{scheme}://{authority}{loc}"));
    }
    if loc.starts_with('?') {
        let base_no_q = base_url.split(['?', '#']).next().unwrap_or(base_url);
        return Some(format!("{base_no_q}{loc}"));
    }
    let path_part = &rest[origin_end..];
    let path_no_q = path_part.split(['?', '#']).next().unwrap_or("/");
    let dir = match path_no_q.rfind('/') {
        Some(idx) => &path_no_q[..=idx],
        None => "/",
    };
    Some(format!("{scheme}://{authority}{dir}{loc}"))
}

/// Deterministic zero-regex parser extracting a client-side `<meta http-equiv="refresh" content="...;url=...">`
/// redirect URL from an HTML `<head>` prefix (case-insensitive ASCII scan).
#[must_use]
pub fn extract_meta_refresh_target(html_prefix: &str) -> Option<String> {
    let slice = match html_prefix.len() > 16_384 {
        true => html_prefix.get(..16_384).unwrap_or(html_prefix),
        false => html_prefix,
    };
    let lc = slice.to_ascii_lowercase();
    let mut pos = 0usize;
    while let Some(rel) = lc[pos..].find("<meta") {
        let tag_start = pos + rel;
        let Some(end_rel) = lc[tag_start..].find('>') else {
            break;
        };
        let tag_lc = &lc[tag_start..=tag_start + end_rel];
        let tag_orig = &slice[tag_start..=tag_start + end_rel];
        pos = tag_start + end_rel + 1;
        if !tag_lc.contains("http-equiv") || !tag_lc.contains("refresh") {
            continue;
        }
        let Some(c_idx) = tag_lc.find("content") else {
            continue;
        };
        let after_c = tag_orig[c_idx + 7..].trim_start();
        let Some(after_eq) = after_c.strip_prefix('=') else {
            continue;
        };
        let after_eq = after_eq.trim_start();
        let content_val = if let Some(rest) = after_eq.strip_prefix('"') {
            rest.split('"').next().unwrap_or("")
        } else if let Some(rest) = after_eq.strip_prefix('\'') {
            rest.split('\'').next().unwrap_or("")
        } else {
            after_eq.split([' ', '>']).next().unwrap_or("")
        };
        let content_lc = content_val.to_ascii_lowercase();
        if let Some(u_idx) = content_lc.find("url=") {
            let target = content_val[u_idx + 4..]
                .trim()
                .trim_matches(['"', '\'', ' ']);
            if !target.is_empty() {
                return Some(target.to_string());
            }
        }
    }
    None
}

/// RFC 9309 `robots.txt` audit report (Detailed SEO / Ahrefs SEO Toolbar parity).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RobotsTxtAudit {
    pub robots_url: String,
    pub found: bool,
    pub http_status: u16,
    pub target_path: String,
    pub allowed: bool,
    pub matched_rule: String,
    pub sitemaps: Vec<String>,
    pub crawl_delay: Option<String>,
    pub rule_count: usize,
}

/// Deterministic zero-regex RFC 9309 `robots.txt` evaluator matching `User-agent: *` (and
/// `Googlebot` fallback) rules by longest-prefix match against `target_path`.
#[must_use]
pub fn analyze_robots_txt(
    robots_url: &str,
    http_status: u16,
    body: &str,
    target_path: &str,
) -> RobotsTxtAudit {
    let path = if target_path.starts_with('/') {
        target_path.to_string()
    } else {
        format!("/{target_path}")
    };
    if http_status == 0 || http_status >= 400 || body.trim().is_empty() {
        return RobotsTxtAudit {
            robots_url: robots_url.to_string(),
            found: false,
            http_status,
            target_path: path,
            allowed: true,
            matched_rule: "No robots.txt — all paths allowed by default".into(),
            sitemaps: Vec::new(),
            crawl_delay: None,
            rule_count: 0,
        };
    }

    let mut sitemaps: Vec<String> = Vec::new();
    let mut crawl_delay: Option<String> = None;
    let mut in_star_group = false;
    let mut saw_rule_in_group = false;
    let mut best_len = 0usize;
    let mut best_allow = true;
    let mut best_rule = "Allowed (no matching Disallow rule)".to_string();
    let mut rule_count = 0usize;

    for raw_line in body.lines().take(2000) {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        let Some((k_raw, v_raw)) = line.split_once(':') else {
            continue;
        };
        let key = k_raw.trim().to_ascii_lowercase();
        let val = v_raw.trim();
        match key.as_str() {
            "user-agent" => {
                if saw_rule_in_group {
                    in_star_group = false;
                    saw_rule_in_group = false;
                }
                if val == "*" || val.eq_ignore_ascii_case("googlebot") {
                    in_star_group = true;
                }
            }
            "sitemap" => {
                if !val.is_empty() && !sitemaps.contains(&val.to_string()) && sitemaps.len() < 20 {
                    sitemaps.push(val.to_string());
                }
            }
            "crawl-delay" if in_star_group => {
                saw_rule_in_group = true;
                if crawl_delay.is_none() && !val.is_empty() {
                    crawl_delay = Some(val.to_string());
                }
            }
            "allow" | "disallow" if in_star_group => {
                saw_rule_in_group = true;
                rule_count += 1;
                if val.is_empty() {
                    continue;
                }
                let prefix = val.trim_end_matches('$');
                let end_anchor = val.ends_with('$');
                let matched = match prefix.split_once('*') {
                    Some((head, tail)) => path.starts_with(head) && path.contains(tail),
                    None if end_anchor => path == prefix,
                    None => path.starts_with(prefix),
                };
                if matched && val.len() >= best_len {
                    let is_allow = key == "allow";
                    if val.len() > best_len || is_allow {
                        best_len = val.len();
                        best_allow = is_allow;
                        best_rule = format!("{}: {}", if is_allow { "Allow" } else { "Disallow" }, val);
                    }
                }
            }
            _ => {}
        }
    }

    RobotsTxtAudit {
        robots_url: robots_url.to_string(),
        found: true,
        http_status,
        target_path: path,
        allowed: best_allow,
        matched_rule: best_rule,
        sitemaps,
        crawl_delay,
        rule_count,
    }
}

/// Combines the base SEO probe (`WEB_STUDIO_SEO_PROBE_JS`) and SEO Pro probe
/// (`WEB_STUDIO_SEO_PRO_PROBE_JS`) plus optional redirect-chain data into one unified JSON
/// report shared by DevTools UI, AI agents (`BrowserManager::seo_audit_pro`), and CLI.
#[must_use]
pub fn build_seo_pro_report(
    base_raw: &Value,
    pro_raw: &Value,
    redirects: Option<&RedirectChainReport>,
) -> Value {
    let base = analyze_seo_signals(base_raw);
    let title = pro_raw
        .get("title")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(&base.title);
    let description = pro_raw
        .get("description")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(&base.description);
    let url = pro_raw
        .get("url")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(&base.url);
    let h1 = pro_raw
        .get("h1")
        .and_then(Value::as_str)
        .unwrap_or_else(|| {
            base.headings
                .iter()
                .find(|h| h.level == 1)
                .map(|h| h.text.as_str())
                .unwrap_or("")
        });
    let body_text = pro_raw.get("bodyText").and_then(Value::as_str).unwrap_or("");

    let title_px = estimate_serp_pixel_width(title, 20.0);
    let description_px = estimate_serp_pixel_width(description, 14.0);
    let json_ld_raw: Vec<String> = pro_raw
        .get("jsonLd")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    let schemas = validate_json_ld_blocks(&json_ld_raw);
    let cwv = grade_core_web_vitals(pro_raw.get("cwv").unwrap_or(&Value::Null));
    let keywords = analyze_keywords_and_readability(body_text, title, h1, url);

    let mut merged = serde_json::to_value(&base).unwrap_or_else(|_| json!({}));
    let x_robots = redirects
        .and_then(|r| r.hops.last())
        .and_then(|h| {
            h.headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("x-robots-tag"))
                .map(|(_, v)| v.clone())
        })
        .unwrap_or_default();
    let meta_noindex = base.robots.to_ascii_lowercase().contains("noindex");
    let hdr_noindex = x_robots.to_ascii_lowercase().contains("noindex");
    let canonical_mismatch = !base.canonical.is_empty()
        && !url.is_empty()
        && base.canonical.trim_end_matches('/') != url.trim_end_matches('/');
    let (indexable, indexability_status) = if meta_noindex {
        (false, "Noindex (meta robots)")
    } else if hdr_noindex {
        (false, "Noindex (X-Robots-Tag header)")
    } else if canonical_mismatch {
        (false, "Canonicalized to another URL")
    } else {
        (true, "Indexable")
    };
    if let Some(obj) = merged.as_object_mut() {
        obj.insert(
            "indexability".into(),
            json!({
                "indexable": indexable,
                "status": indexability_status,
                "x_robots_tag": x_robots,
                "canonical_mismatch": canonical_mismatch,
            }),
        );
        obj.insert(
            "serp_preview".into(),
            json!({
                "title_px": title_px,
                "title_max_px": 580,
                "title_truncated": title_px > 580,
                "description_px": description_px,
                "description_max_px": 920,
                "description_truncated": description_px > 920,
            }),
        );
        obj.insert("schemas".into(), json!(schemas));
        obj.insert("cwv".into(), json!(cwv));
        obj.insert("keywords".into(), json!(keywords));
        obj.insert(
            "page_links".into(),
            pro_raw
                .get("pageLinks")
                .cloned()
                .unwrap_or_else(|| json!([])),
        );
        obj.insert(
            "hreflangs".into(),
            pro_raw
                .get("hreflangs")
                .cloned()
                .unwrap_or_else(|| json!([])),
        );
        obj.insert(
            "meta_refresh".into(),
            pro_raw
                .get("metaRefresh")
                .cloned()
                .unwrap_or_else(|| json!("")),
        );
        obj.insert(
            "link_stats".into(),
            pro_raw
                .get("linkStats")
                .cloned()
                .unwrap_or_else(|| json!({})),
        );
        obj.insert(
            "people_also_ask".into(),
            pro_raw.get("paa").cloned().unwrap_or_else(|| json!([])),
        );
        if let Some(rc) = redirects {
            obj.insert("redirects".into(), json!(rc));
        }
    }
    merged
}

/// Evaluates a traced hop list into an Ayima Redirect Path-style diagnostic report.
#[must_use]
pub fn analyze_redirect_chain(start_url: &str, hops: Vec<RedirectHop>) -> RedirectChainReport {
    let mut warnings = Vec::new();
    let mut seen = HashSet::new();
    let mut has_loop = false;

    for h in &hops {
        let key = h.url.trim().to_ascii_lowercase();
        if !seen.insert(key) {
            has_loop = true;
            warnings.push(format!("Redirect loop detected at `{}`.", h.url));
        }
        if matches!(h.status, 302 | 307) {
            warnings.push(format!(
                "Hop {} uses temporary HTTP {} (prefer 301/308 for permanent SEO equity).",
                h.index, h.status
            ));
        }
        if h.hop_kind == "meta_refresh" {
            warnings.push(format!("Hop {} uses client-side <meta refresh> redirect.", h.index));
        }
    }
    let redirect_count = hops.len().saturating_sub(1);
    if redirect_count > 1 {
        warnings.push(format!(
            "Multi-hop redirect chain ({redirect_count} redirects) — collapse directly to final URL."
        ));
    }
    let final_hop = hops.last();
    let final_url = final_hop
        .map(|h| h.url.clone())
        .unwrap_or_else(|| start_url.to_string());
    let final_status = final_hop.map(|h| h.status).unwrap_or(0);
    let security_headers = final_hop
        .map(|h| audit_security_headers(&h.headers))
        .unwrap_or_default();

    RedirectChainReport {
        start_url: start_url.to_string(),
        final_url,
        final_status,
        total_hops: hops.len(),
        has_loop,
        warnings,
        hops,
        security_headers,
    }
}

/// Extended DOM collector for SEO Pro: JSON-LD blocks, Hreflang, Core Web Vitals,
/// Link classification (internal/external/nofollow/sponsored/ugc), PAA/SERP questions, and body text.
pub const WEB_STUDIO_SEO_PRO_PROBE_JS: &str = r#"(function(){
  var jsonLd=[];
  document.querySelectorAll('script[type="application/ld+json"]').forEach(function(s){
    if(jsonLd.length<20&&s.textContent)jsonLd.push(s.textContent.trim().slice(0,16000));
  });
  var hreflangs=[];
  document.querySelectorAll('link[rel="alternate"][hreflang]').forEach(function(l){
    if(hreflangs.length<40)hreflangs.push({lang:l.getAttribute('hreflang')||'',href:l.getAttribute('href')||''});
  });
  var metaRefresh='';
  var mr=document.querySelector('meta[http-equiv="refresh" i]');
  if(mr)metaRefresh=mr.getAttribute('content')||'';
  var host=location.hostname.toLowerCase();
  var linkStats={internal:0,external:0,nofollow:0,sponsored:0,ugc:0};
  var pageLinks=[];
  var seenLink={};
  document.querySelectorAll('a[href]').forEach(function(a){
    var rel=(a.getAttribute('rel')||'').toLowerCase();
    if(rel.indexOf('nofollow')>=0)linkStats.nofollow++;
    if(rel.indexOf('sponsored')>=0)linkStats.sponsored++;
    if(rel.indexOf('ugc')>=0)linkStats.ugc++;
    try{
      var u=new URL(a.href,location.href);
      if(u.hostname.toLowerCase()===host)linkStats.internal++; else linkStats.external++;
      if((u.protocol==='http:'||u.protocol==='https:')&&!seenLink[u.href]&&pageLinks.length<30){
        seenLink[u.href]=1;
        pageLinks.push(u.href);
      }
    }catch(_){}
  });
  var nav=performance.getEntriesByType&&performance.getEntriesByType('navigation')[0];
  var paints=performance.getEntriesByType?performance.getEntriesByType('paint'):[];
  var fcp=null;
  paints.forEach(function(p){if(p.name==='first-contentful-paint')fcp=Math.round(p.startTime);});
  var lcp=null, cls=null;
  try{
    if(typeof PerformanceObserver!=='undefined'){
      var po1=new PerformanceObserver(function(){});
      po1.observe({type:'largest-contentful-paint',buffered:true});
      var lrecs=po1.takeRecords(); po1.disconnect();
      if(lrecs&&lrecs.length)lcp=Math.round(lrecs[lrecs.length-1].startTime);
    }
  }catch(_){}
  try{
    if(typeof PerformanceObserver!=='undefined'){
      var po2=new PerformanceObserver(function(){});
      po2.observe({type:'layout-shift',buffered:true});
      var crecs=po2.takeRecords(); po2.disconnect();
      if(crecs&&crecs.length){
        var csum=0;
        crecs.forEach(function(e){if(!e.hadRecentInput)csum+=Number(e.value||0);});
        cls=Math.round(csum*1000)/1000;
      } else { cls=0; }
    }
  }catch(_){}
  if(lcp===null){
    var lcpEntries=performance.getEntriesByType?performance.getEntriesByType('largest-contentful-paint'):[];
    if(lcpEntries&&lcpEntries.length)lcp=Math.round(lcpEntries[lcpEntries.length-1].startTime);
    else if(nav&&nav.domContentLoadedEventEnd>0)lcp=Math.round(nav.domContentLoadedEventEnd);
  }
  var ttfb=nav?Math.max(0,Math.round((nav.responseStart||0)-(nav.requestStart||0))):null;
  if(ttfb===0&&nav&&nav.responseStart>0)ttfb=Math.round(nav.responseStart);
  var paa=[];
  document.querySelectorAll('[data-q], .related-question-pair, [jsname="yEVEwb"]').forEach(function(el){
    var t=(el.getAttribute('data-q')||el.textContent||'').trim().split('\n')[0];
    if(t.length>8&&t.length<180&&paa.indexOf(t)<0&&paa.length<20)paa.push(t);
  });
  var h1=document.querySelector('h1');
  var metaDesc=document.querySelector('meta[name="description"]');
  return {
    url:location.href,
    title:document.title||'',
    description:metaDesc?(metaDesc.getAttribute('content')||''):'',
    h1:h1?(h1.textContent||'').trim():'',
    bodyText:(document.body?(document.body.innerText||''):'').slice(0,48000),
    jsonLd:jsonLd,
    hreflangs:hreflangs,
    metaRefresh:metaRefresh,
    linkStats:linkStats,
    pageLinks:pageLinks,
    cwv:{ttfb:ttfb,fcp:fcp,lcp:lcp,cls:cls},
    paa:paa
  };
})()"#;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stop_words_sorted_and_tech_v2_seo_pro_keywords_redirects_work() {
        for pair in STOP_WORDS.windows(2) {
            assert!(pair[0] < pair[1], "STOP_WORDS unsorted: {} >= {}", pair[0], pair[1]);
        }
        for pair in KEYWORD_NOISE_TOKENS.windows(2) {
            assert!(pair[0] < pair[1], "KEYWORD_NOISE_TOKENS unsorted: {} >= {}", pair[0], pair[1]);
        }
        let rb = analyze_robots_txt(
            "https://example.com/robots.txt",
            200,
            "User-agent: *\nDisallow: /private/\nAllow: /private/public\nSitemap: https://example.com/sitemap.xml\n",
            "/private/secret",
        );
        assert!(rb.found && !rb.allowed);
        assert_eq!(rb.sitemaps, vec!["https://example.com/sitemap.xml"]);
        let rb_allow = analyze_robots_txt(
            "https://example.com/robots.txt",
            200,
            "User-agent: *\nDisallow: /private/\nAllow: /private/public\n",
            "/private/public/doc",
        );
        assert!(rb_allow.allowed);

        // Tech Stack v2: HTTP headers + cookies + implies + security grade
        let mut hdrs = BTreeMap::new();
        hdrs.insert("Server".into(), "nginx/1.26.1".into());
        hdrs.insert("X-Nextjs-Cache".into(), "HIT".into());
        hdrs.insert("Strict-Transport-Security".into(), "max-age=31536000".into());
        hdrs.insert("Content-Security-Policy".into(), "default-src 'self'; frame-ancestors 'none'".into());
        hdrs.insert("X-Content-Type-Options".into(), "nosniff".into());
        hdrs.insert("Referrer-Policy".into(), "strict-origin".into());
        let dom_raw = json!({"url": "https://app.example.com", "scripts": [], "links": [], "metas": [], "globals": [], "htmlHints": []});
        let tech = detect_tech_stack_v2(&dom_raw, &hdrs, &["__cf_bm".into()]);
        assert!(tech.technologies.iter().any(|t| t.name == "Next.js"));
        assert!(tech.technologies.iter().any(|t| t.name == "React")); // implied!
        assert!(tech.technologies.iter().any(|t| t.name == "Nginx" && t.version.as_deref() == Some("1.26.1")));
        assert!(tech.technologies.iter().any(|t| t.name == "Cloudflare")); // from cookie!
        assert_eq!(tech.security_headers.grade, "A");

        // SERP pixel width & JSON-LD validation
        let px = estimate_serp_pixel_width("Zenko Browser — Fast AI-Native Rust Desktop Browser", 20.0);
        assert!(px > 350 && px < 700);
        let schemas = validate_json_ld_blocks(&[
            r#"{"@context":"https://schema.org","@type":"Product","name":"Zenko"}"#.into(),
            r#"{"@context":"https://schema.org","@type":"Article","headline":"Rust","author":"Aswin"}"#.into(),
        ]);
        assert_eq!(schemas.len(), 2);
        assert!(!schemas[0].valid); // missing "offers"
        assert!(schemas[1].valid);

        // Keywords & Flesch-Kincaid
        let kw = analyze_keywords_and_readability(
            "Rust browser engine builds fast native tools. Rust browser security protects user privacy. Native rust browser speed beats extensions.",
            "Rust Browser Engine",
            "Fast Native Rust Browser",
            "https://example.com/rust-browser",
        );
        assert!(kw.word_count >= 18);
        assert!(kw.bigrams.iter().any(|b| b.phrase == "rust browser" && b.in_title && b.in_h1 && b.in_url));

        // Redirect chain analysis
        let chain = analyze_redirect_chain(
            "http://example.com",
            vec![
                RedirectHop { index: 1, url: "http://example.com".into(), status: 302, hop_kind: "http_302".into(), location: Some("https://example.com".into()), headers: BTreeMap::new() },
                RedirectHop { index: 2, url: "https://example.com".into(), status: 301, hop_kind: "http_301".into(), location: Some("https://www.example.com/".into()), headers: BTreeMap::new() },
                RedirectHop { index: 3, url: "https://www.example.com/".into(), status: 200, hop_kind: "final".into(), location: None, headers: hdrs },
            ],
        );
        assert_eq!(chain.final_status, 200);
        assert!(chain.warnings.len() >= 2);
        assert_eq!(chain.security_headers.grade, "A");
    }
}
