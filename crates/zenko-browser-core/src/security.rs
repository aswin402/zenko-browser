//! Pure-Rust, zero-regex browser security primitives shared across standalone human GUI
//! (`zenko-browser`) and AI-agent automation (`zenko-browser` / `BrowserManager`):
//! - Public-suffix-aware origin binding & anti-phishing credential matching
//! - AEAD-authenticated per-credential policy (`VaultCredentialPolicy`, stored inside `vault.enc`)
//! - Unbiased rejection-sampled CSPRNG strong password generator + entropy strength scorer
//! - IDN Punycode / mixed-script homograph spoof detector
//! - Dangerous executable/script download classifier
//! - Unicode Tag steganography & BiDi override prompt-injection stripper

use crate::constants::{ZBROWSER_PASSWORD_GEN_DEFAULT_LEN, ZBROWSER_VAULT_POLICY_KEY_PREFIX};
use crate::privacy::is_local_or_private_host;
use crate::vault::BrowserSecretStore;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

/// Strictly sorted multi-label public suffixes and shared multi-tenant hosting suffixes.
/// Credentials saved on `alice.github.io` MUST NEVER match `bob.github.io` or `github.io`.
pub const ZBROWSER_SHARED_PUBLIC_SUFFIXES: &[&str] = &[
    "ac.uk",
    "appspot.com",
    "azurewebsites.net",
    "blogspot.com",
    "cloudfront.net",
    "co.in",
    "co.jp",
    "co.kr",
    "co.nz",
    "co.uk",
    "co.za",
    "com.au",
    "com.br",
    "com.cn",
    "com.hk",
    "com.mx",
    "com.sg",
    "com.tr",
    "com.tw",
    "edu.au",
    "firebaseapp.com",
    "fly.dev",
    "github.io",
    "gitlab.io",
    "gov.uk",
    "herokuapp.com",
    "neocities.org",
    "netlify.app",
    "ngrok-free.app",
    "ngrok.io",
    "onrender.com",
    "org.au",
    "org.uk",
    "pages.dev",
    "railway.app",
    "repl.co",
    "s3.amazonaws.com",
    "surge.sh",
    "vercel.app",
    "web.app",
    "workers.dev",
];

/// Strictly sorted lowercase executable / script / installer download extensions that trigger
/// non-executable quarantine warnings (`0o600`, never `+x`).
pub const ZBROWSER_DANGEROUS_DOWNLOAD_EXTENSIONS: &[&str] = &[
    "apk",
    "appimage",
    "bat",
    "bin",
    "cmd",
    "com",
    "csh",
    "deb",
    "desktop",
    "dll",
    "dmg",
    "elf",
    "exe",
    "hta",
    "iso",
    "jar",
    "jse",
    "ksh",
    "lnk",
    "msi",
    "pkg",
    "ps1",
    "py",
    "reg",
    "rpm",
    "run",
    "scr",
    "sh",
    "so",
    "vbs",
    "wsf",
    "zsh",
];

/// Normalized browser origin extracted deterministically without regex.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalOrigin {
    pub scheme: String,
    pub host: String,
    pub port: Option<u16>,
    pub origin: String,
    pub registrable_domain: String,
    pub is_secure_context: bool,
    pub is_shared_host: bool,
}

/// Decision returned by strict origin-bound credential matching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OriginMatchDecision {
    /// Exact origin (`scheme://host[:port]`) match in a secure context.
    ExactOrigin,
    /// Same non-shared registrable domain (e.g. `accounts.github.com` <-> `github.com`) over HTTPS.
    SameRegistrableDomain,
    /// Denied with concrete, user- and agent-readable security reason.
    Denied(&'static str),
}

impl OriginMatchDecision {
    pub fn is_allowed(&self) -> bool {
        matches!(self, Self::ExactOrigin | Self::SameRegistrableDomain)
    }
}

/// Bitwarden-style configurable URI match mode for per-credential and per-env-handle scope control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UriMatchMode {
    /// Same non-shared registrable domain (`eTLD+1`) or exact tenant host for shared suffixes.
    #[default]
    BaseDomain,
    /// Exact hostname + port match (`accounts.google.com` will NOT match `mail.google.com`).
    Host,
    /// Active URL must start with the saved URL prefix (origin + path prefix).
    StartsWith,
    /// Exact origin + path + query match (fragment ignored).
    Exact,
    /// Explicitly disabled — never autofills automatically.
    Never,
}

impl UriMatchMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BaseDomain => "base_domain",
            Self::Host => "host",
            Self::StartsWith => "starts_with",
            Self::Exact => "exact",
            Self::Never => "never",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "host" | "exact_host" => Self::Host,
            "starts_with" | "prefix" => Self::StartsWith,
            "exact" | "exact_url" => Self::Exact,
            "never" | "none" | "disabled" => Self::Never,
            _ => Self::BaseDomain,
        }
    }
}

/// AEAD-authenticated per-credential policy stored inside `vault.enc` under
/// `zbrowser_login_guard:<id>` so tampering with plaintext `browser_logins.json`
/// can never redirect a saved credential to an attacker domain or escalate AI agent access.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultCredentialPolicy {
    pub origin: String,
    pub registrable_domain: String,
    pub username: String,
    /// When `false` (default for human-captured GUI logins), AI agents (`BrowserManager`)
    /// are strictly forbidden from autofilling this credential — only the human can fill it.
    #[serde(default)]
    pub agent_autofill_allowed: bool,
    #[serde(default = "default_true_sec")]
    pub require_https: bool,
    #[serde(default)]
    pub uri_match_mode: UriMatchMode,
    #[serde(default)]
    pub has_totp: bool,
    #[serde(default)]
    pub env_alias: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub last_used_at: String,
    #[serde(default)]
    pub use_count: u64,
}

fn default_true_sec() -> bool {
    true
}

pub fn vault_policy_key_for_login(id: &str) -> String {
    format!("{ZBROWSER_VAULT_POLICY_KEY_PREFIX}{id}")
}

/// Reads an AEAD-authenticated `VaultCredentialPolicy` from `vault.enc`.
pub fn load_vault_credential_policy(
    vault: &dyn BrowserSecretStore,
    login_id: &str,
) -> Option<VaultCredentialPolicy> {
    let raw = vault
        .get_secret(&vault_policy_key_for_login(login_id))
        .ok()??;
    serde_json::from_str::<VaultCredentialPolicy>(raw.as_str()).ok()
}

/// Writes an AEAD-authenticated `VaultCredentialPolicy` into `vault.enc`.
pub fn save_vault_credential_policy(
    vault: &dyn BrowserSecretStore,
    login_id: &str,
    policy: &VaultCredentialPolicy,
) -> crate::Result<()> {
    let json = Zeroizing::new(serde_json::to_string(policy)?);
    vault.set_secret(&vault_policy_key_for_login(login_id), json.as_str())
}

/// Removes an AEAD-authenticated `VaultCredentialPolicy` from `vault.enc`.
pub fn remove_vault_credential_policy(vault: &dyn BrowserSecretStore, login_id: &str) -> bool {
    vault
        .remove_secret(&vault_policy_key_for_login(login_id))
        .unwrap_or(false)
}

/// Returns `true` if `host` is a loopback host (`localhost`, `127.0.0.1`, `[::1]`) where
/// local dev HTTP is treated as a secure context per W3C Secure Contexts spec.
pub fn is_loopback_host(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    h == "localhost"
        || h.ends_with(".localhost")
        || h == "127.0.0.1"
        || h == "[::1]"
        || h == "::1"
}

fn is_ip_literal(host: &str) -> bool {
    host.starts_with('[') || host.parse::<std::net::IpAddr>().is_ok()
}

/// Computes the public-suffix-aware registrable domain (`eTLD+1`) and whether `host` lives
/// under a shared multi-tenant suffix (`*.github.io`, `*.vercel.app`, `*.co.uk`, etc.).
pub fn registrable_domain(host: &str) -> (String, bool) {
    let clean = host
        .trim()
        .trim_matches('.')
        .to_ascii_lowercase();
    if clean.is_empty() || is_ip_literal(&clean) || !clean.contains('.') {
        return (clean, false);
    }
    let labels: Vec<&str> = clean.split('.').filter(|s| !s.is_empty()).collect();
    if labels.len() < 2 {
        return (clean, false);
    }
    // Check 3-label then 2-label suffix matches against strictly sorted table (`O(log N)`).
    if labels.len() >= 4 {
        let suf3 = format!(
            "{}.{}.{}",
            labels[labels.len() - 3],
            labels[labels.len() - 2],
            labels[labels.len() - 1]
        );
        if ZBROWSER_SHARED_PUBLIC_SUFFIXES
            .binary_search(&suf3.as_str())
            .is_ok()
        {
            return (format!("{}.{suf3}", labels[labels.len() - 4]), true);
        }
    }
    if labels.len() >= 3 {
        let suf2 = format!("{}.{}", labels[labels.len() - 2], labels[labels.len() - 1]);
        if ZBROWSER_SHARED_PUBLIC_SUFFIXES
            .binary_search(&suf2.as_str())
            .is_ok()
        {
            return (format!("{}.{suf2}", labels[labels.len() - 3]), true);
        }
    }
    // Check if the host ITSELF is a bare multi-label suffix (e.g. `co.uk` or `github.io`).
    if labels.len() == 2
        && ZBROWSER_SHARED_PUBLIC_SUFFIXES
            .binary_search(&clean.as_str())
            .is_ok()
    {
        return (clean, true);
    }
    let reg = format!("{}.{}", labels[labels.len() - 2], labels[labels.len() - 1]);
    (reg, false)
}

/// Parses an HTTP(S) URL into a normalized `CanonicalOrigin` without regex.
pub fn canonical_origin(raw_url: &str) -> Option<CanonicalOrigin> {
    let trimmed = raw_url.trim();
    let (scheme, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        ("https", r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        ("http", r)
    } else {
        return None;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('\\') || authority.contains('@') {
        return None;
    }
    let (host_raw, port_raw) = if authority.starts_with('[') {
        let close = authority.find(']')?;
        let h = &authority[..=close];
        let p = authority[close + 1..].strip_prefix(':');
        (h, p)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        (h, Some(p))
    } else {
        (authority, None)
    };
    let host = host_raw.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    let port = match port_raw {
        Some(p) if !p.is_empty() => {
            let parsed = p.parse::<u16>().ok()?;
            match (scheme, parsed) {
                ("https", 443) | ("http", 80) => None,
                (_, n) => Some(n),
            }
        }
        _ => None,
    };
    let origin = match port {
        Some(p) => format!("{scheme}://{host}:{p}"),
        None => format!("{scheme}://{host}"),
    };
    let is_secure_context = scheme == "https" || is_loopback_host(&host);
    let (reg, is_shared_host) = registrable_domain(&host);
    Some(CanonicalOrigin {
        scheme: scheme.to_string(),
        host,
        port,
        origin,
        registrable_domain: reg,
        is_secure_context,
        is_shared_host,
    })
}

/// Strict anti-phishing origin check before ANY saved credential is filled into a page.
pub fn is_credential_origin_match(
    active_page_url: &str,
    bound_origin_or_domain: &str,
    require_https: bool,
) -> OriginMatchDecision {
    let Some(active) = canonical_origin(active_page_url) else {
        return OriginMatchDecision::Denied("active page is not a valid http(s) origin");
    };
    if require_https && !active.is_secure_context {
        return OriginMatchDecision::Denied(
            "refused to autofill credentials on insecure plaintext HTTP page",
        );
    }
    let bound_clean = bound_origin_or_domain.trim();
    if bound_clean.is_empty() {
        return OriginMatchDecision::Denied("credential has empty bound origin");
    }
    let bound = if bound_clean.starts_with("http://") || bound_clean.starts_with("https://") {
        canonical_origin(bound_clean)
    } else {
        let scheme = match is_loopback_host(bound_clean) || is_local_or_private_host(bound_clean) {
            true => "http",
            false => "https",
        };
        canonical_origin(&format!("{scheme}://{bound_clean}"))
    };
    let Some(bound) = bound else {
        return OriginMatchDecision::Denied("credential has invalid bound origin");
    };

    // Reject if the bound entry itself is a bare public suffix (e.g. `co.uk`, `github.io`).
    if ZBROWSER_SHARED_PUBLIC_SUFFIXES
        .binary_search(&bound.host.as_str())
        .is_ok()
    {
        return OriginMatchDecision::Denied("credential bound to bare public suffix is forbidden");
    }

    // Exact origin match (same host & port; allow http->https upgrade on same host).
    if active.host == bound.host && active.port == bound.port {
        return OriginMatchDecision::ExactOrigin;
    }

    // For IP literals or shared multi-tenant hosts (`*.github.io`, `*.vercel.app`), require exact host match!
    if active.is_shared_host || bound.is_shared_host || is_ip_literal(&active.host) || is_ip_literal(&bound.host) {
        return OriginMatchDecision::Denied(
            "active host does not exactly match bound tenant/IP origin (anti-phishing guard)",
        );
    }

    // Non-shared domains: allow sibling/subdomain match ONLY within identical registrable domain & port.
    if active.port == bound.port
        && !active.registrable_domain.is_empty()
        && active.registrable_domain == bound.registrable_domain
    {
        return OriginMatchDecision::SameRegistrableDomain;
    }

    OriginMatchDecision::Denied(
        "active page domain does not match saved credential origin (anti-phishing guard)",
    )
}

/// Bitwarden-style URI match check supporting `BaseDomain`, `Host`, `StartsWith`, `Exact`, and `Never`
/// (with IDN homograph rejection and HTTPS enforcement).
pub fn match_credential_uri(
    active_page_url: &str,
    bound_origin_or_url: &str,
    mode: UriMatchMode,
    require_https: bool,
) -> OriginMatchDecision {
    if mode == UriMatchMode::Never {
        return OriginMatchDecision::Denied("credential URI match mode is set to Never");
    }
    let Some(active) = canonical_origin(active_page_url) else {
        return OriginMatchDecision::Denied("active page is not a valid http(s) origin");
    };
    if require_https && !active.is_secure_context {
        return OriginMatchDecision::Denied(
            "refused to autofill credentials on insecure plaintext HTTP page",
        );
    }
    if detect_idn_spoof(&active.host).suspicious {
        return OriginMatchDecision::Denied(
            "blocked autofill on suspicious IDN/punycode homograph domain",
        );
    }
    let base_decision = is_credential_origin_match(active_page_url, bound_origin_or_url, require_https);
    match mode {
        UriMatchMode::BaseDomain => base_decision,
        UriMatchMode::Host => match base_decision {
            OriginMatchDecision::ExactOrigin => OriginMatchDecision::ExactOrigin,
            OriginMatchDecision::SameRegistrableDomain => OriginMatchDecision::Denied(
                "URI match mode `host` requires exact hostname match",
            ),
            denied => denied,
        },
        UriMatchMode::StartsWith => {
            if base_decision != OriginMatchDecision::ExactOrigin {
                return OriginMatchDecision::Denied(
                    "URI match mode `starts_with` requires exact origin match",
                );
            }
            let a_clean = active_page_url.trim().split('#').next().unwrap_or("");
            let b_clean = bound_origin_or_url.trim().split('#').next().unwrap_or("");
            match a_clean.starts_with(b_clean) {
                true => OriginMatchDecision::ExactOrigin,
                false => OriginMatchDecision::Denied(
                    "active URL does not match required `starts_with` prefix",
                ),
            }
        }
        UriMatchMode::Exact => {
            if base_decision != OriginMatchDecision::ExactOrigin {
                return OriginMatchDecision::Denied(
                    "URI match mode `exact` requires exact origin match",
                );
            }
            let a_clean = active_page_url
                .trim()
                .split('#')
                .next()
                .unwrap_or("")
                .trim_end_matches('/');
            let b_clean = bound_origin_or_url
                .trim()
                .split('#')
                .next()
                .unwrap_or("")
                .trim_end_matches('/');
            match a_clean == b_clean {
                true => OriginMatchDecision::ExactOrigin,
                false => OriginMatchDecision::Denied(
                    "active URL does not exactly match bound credential URL",
                ),
            }
        }
        UriMatchMode::Never => OriginMatchDecision::Denied("credential URI match mode is Never"),
    }
}

/// Strips query strings and fragments before persisting a URL into `SavedLoginMeta.url`.
pub fn sanitize_credential_meta_url(raw_url: &str) -> String {
    let trimmed = raw_url.trim();
    let without_frag = trimmed.split('#').next().unwrap_or(trimmed);
    let without_query = without_frag.split('?').next().unwrap_or(without_frag);
    without_query.to_string()
}

/// Unbiased CSPRNG strong password generator (`Zeroizing<String>`, rejection-sampled, zero modulo bias).
/// Guarantees at least one uppercase, lowercase, digit, and safe symbol.
pub fn generate_strong_password(length: usize) -> Zeroizing<String> {
    const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    const LOWER: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
    const DIGIT: &[u8] = b"23456789";
    const SYMBOL: &[u8] = b"!@#$%^&*-_=+?";
    const ALL: &[u8] =
        b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%^&*-_=+?";

    let target_len = length.clamp(12, 64);
    let mut rng = rand::thread_rng();

    let mut pick_unbiased = |alphabet: &[u8]| -> u8 {
        let n = alphabet.len() as u16;
        let limit = (256u16 / n) * n;
        let mut buf = [0u8; 1];
        loop {
            rng.fill_bytes(&mut buf);
            if u16::from(buf[0]) < limit {
                return alphabet[(u16::from(buf[0]) % n) as usize];
            }
        }
    };

    let mut chars: Vec<u8> = Vec::with_capacity(target_len);
    chars.push(pick_unbiased(UPPER));
    chars.push(pick_unbiased(LOWER));
    chars.push(pick_unbiased(DIGIT));
    chars.push(pick_unbiased(SYMBOL));
    while chars.len() < target_len {
        chars.push(pick_unbiased(ALL));
    }

    // Fisher-Yates shuffle using unbiased rejection sampling
    let mut i = chars.len();
    while i > 1 {
        i -= 1;
        let bound = (i + 1) as u16;
        let limit = (256u16 / bound) * bound;
        let mut buf = [0u8; 1];
        let j = loop {
            rng.fill_bytes(&mut buf);
            if u16::from(buf[0]) < limit {
                break (u16::from(buf[0]) % bound) as usize;
            }
        };
        chars.swap(i, j);
    }

    let s = String::from_utf8(chars).unwrap_or_default();
    Zeroizing::new(s)
}

/// Default 20-character strong password helper.
pub fn generate_default_strong_password() -> Zeroizing<String> {
    generate_strong_password(ZBROWSER_PASSWORD_GEN_DEFAULT_LEN)
}

/// Deterministic password strength classification (pure arithmetic, zero external crates).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PasswordStrength {
    Weak,
    Fair,
    Strong,
    Excellent,
}

impl PasswordStrength {
    pub fn label(self) -> &'static str {
        match self {
            Self::Weak => "Weak",
            Self::Fair => "Fair",
            Self::Strong => "Strong",
            Self::Excellent => "Excellent",
        }
    }
}

pub fn evaluate_password_strength(pw: &str) -> (PasswordStrength, u32) {
    let len = pw.chars().count();
    if len == 0 {
        return (PasswordStrength::Weak, 0);
    }
    let mut has_lower = false;
    let mut has_upper = false;
    let mut has_digit = false;
    let mut has_sym = false;
    let mut unique = [0u8; 128];
    let mut unique_count = 0usize;
    for ch in pw.chars() {
        match ch {
            'a'..='z' => has_lower = true,
            'A'..='Z' => has_upper = true,
            '0'..='9' => has_digit = true,
            _ => has_sym = true,
        }
        let code = ch as u32;
        if code < 128 {
            let slot = &mut unique[code as usize];
            if *slot == 0 {
                *slot = 1;
                unique_count += 1;
            }
        } else {
            unique_count += 1;
        }
    }
    let pool: f64 = (if has_lower { 26.0 } else { 0.0 })
        + (if has_upper { 26.0 } else { 0.0 })
        + (if has_digit { 10.0 } else { 0.0 })
        + (if has_sym { 32.0 } else { 0.0 });
    let diversity_ratio = (unique_count as f64 / (len as f64).max(1.0)).clamp(0.35, 1.0);
    let bits = ((len as f64) * pool.max(2.0).log2() * diversity_ratio).round() as u32;
    let tier = match (len, bits) {
        (0..=7, _) | (_, 0..=39) => PasswordStrength::Weak,
        (_, 40..=59) => PasswordStrength::Fair,
        (_, 60..=89) => PasswordStrength::Strong,
        _ => PasswordStrength::Excellent,
    };
    (tier, bits)
}

/// Result of IDN homograph / punycode spoof inspection on a host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdnSpoofReport {
    pub suspicious: bool,
    pub reason: Option<String>,
}

/// Detects `xn--` punycode IDN labels or non-ASCII / mixed-script confusable characters in a host.
pub fn detect_idn_spoof(host: &str) -> IdnSpoofReport {
    let clean = host.trim().trim_matches('.').to_ascii_lowercase();
    if clean.is_empty() {
        return IdnSpoofReport {
            suspicious: false,
            reason: None,
        };
    }
    if clean.split('.').any(|lbl| lbl.starts_with("xn--")) {
        return IdnSpoofReport {
            suspicious: true,
            reason: Some(format!(
                "Internationalized Punycode domain ({clean}) — verify against lookalike spoofing"
            )),
        };
    }
    let mut has_ascii_alpha = false;
    let mut has_non_ascii = false;
    for ch in clean.chars() {
        if ch.is_ascii_alphabetic() {
            has_ascii_alpha = true;
        } else if !ch.is_ascii() {
            has_non_ascii = true;
        }
    }
    if has_non_ascii && has_ascii_alpha {
        return IdnSpoofReport {
            suspicious: true,
            reason: Some(format!(
                "Mixed-script domain ({clean}) — potential homograph spoof"
            )),
        };
    }
    IdnSpoofReport {
        suspicious: false,
        reason: None,
    }
}

/// Download file risk classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadRisk {
    Safe,
    ExecutableWarning,
}

/// Classifies a sanitized download filename using `O(log N)` binary search over known executable
/// and script extensions (also catches double-extension disguises like `invoice.pdf.sh`).
pub fn classify_download_filename(filename: &str) -> DownloadRisk {
    let lower = filename.trim().to_ascii_lowercase();
    let Some((_, ext)) = lower.rsplit_once('.') else {
        return DownloadRisk::Safe;
    };
    match ZBROWSER_DANGEROUS_DOWNLOAD_EXTENSIONS.binary_search(&ext) {
        Ok(_) => DownloadRisk::ExecutableWarning,
        Err(_) => DownloadRisk::Safe,
    }
}

/// Strips invisible Unicode prompt-injection steganography characters from untrusted web content:
/// - Unicode Tags block `U+E0000..=U+E007F` (hidden LLM instruction smuggling)
/// - BiDi override & isolate controls `U+202A..=U+202E`, `U+2066..=U+2069`, `U+061C`
/// - Zero-width smuggling characters `U+200B..=U+200F`, `U+2060..=U+2064`, `U+FEFF`
pub fn strip_invisible_prompt_injection_chars(input: &str) -> String {
    if input.is_ascii() {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let cp = ch as u32;
        let is_hidden_injection = matches!(
            cp,
            0xE0000..=0xE007F
                | 0x202A..=0x202E
                | 0x2066..=0x2069
                | 0x200B..=0x200F
                | 0x2060..=0x2064
                | 0x061C
                | 0xFEFF
        );
        if !is_hidden_injection {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn security_tables_are_strictly_sorted_for_binary_search() {
        assert!(
            ZBROWSER_SHARED_PUBLIC_SUFFIXES
                .windows(2)
                .all(|w| w[0] < w[1]),
            "ZBROWSER_SHARED_PUBLIC_SUFFIXES must be strictly sorted"
        );
        assert!(
            ZBROWSER_DANGEROUS_DOWNLOAD_EXTENSIONS
                .windows(2)
                .all(|w| w[0] < w[1]),
            "ZBROWSER_DANGEROUS_DOWNLOAD_EXTENSIONS must be strictly sorted"
        );
    }

    #[test]
    fn credential_origin_guard_blocks_phishing_http_and_shared_tenants() {
        // Exact HTTPS match allowed
        assert_eq!(
            is_credential_origin_match("https://github.com/login", "https://github.com", true),
            OriginMatchDecision::ExactOrigin
        );
        // Safe sibling subdomain on owned registrable domain allowed
        assert_eq!(
            is_credential_origin_match("https://accounts.google.com/signin", "google.com", true),
            OriginMatchDecision::SameRegistrableDomain
        );
        // Cross-domain phishing BLOCKED
        assert!(!is_credential_origin_match("https://evil-github.com/login", "github.com", true).is_allowed());
        // Plaintext HTTP on public domain BLOCKED
        assert!(!is_credential_origin_match("http://github.com/login", "github.com", true).is_allowed());
        // Localhost HTTP allowed as secure dev context
        assert_eq!(
            is_credential_origin_match("http://localhost:3000/login", "http://localhost:3000", true),
            OriginMatchDecision::ExactOrigin
        );
        // Shared multi-tenant hosts MUST NOT cross-match siblings!
        assert!(!is_credential_origin_match("https://evil.github.io/login", "alice.github.io", true).is_allowed());
        assert!(!is_credential_origin_match("https://evil.vercel.app/login", "myapp.vercel.app", true).is_allowed());
        assert_eq!(
            is_credential_origin_match("https://alice.github.io/app", "https://alice.github.io", true),
            OriginMatchDecision::ExactOrigin
        );
        // Bare public suffix NEVER matches
        assert!(!is_credential_origin_match("https://bank.co.uk/login", "co.uk", true).is_allowed());
    }

    #[test]
    fn strong_password_generator_meets_entropy_and_charset_invariants() {
        let pw = generate_default_strong_password();
        assert_eq!(pw.len(), ZBROWSER_PASSWORD_GEN_DEFAULT_LEN);
        assert!(pw.chars().any(|c| c.is_ascii_uppercase()));
        assert!(pw.chars().any(|c| c.is_ascii_lowercase()));
        assert!(pw.chars().any(|c| c.is_ascii_digit()));
        assert!(pw.chars().any(|c| !c.is_ascii_alphanumeric()));
        let (tier, bits) = evaluate_password_strength(&pw);
        assert!(matches!(tier, PasswordStrength::Strong | PasswordStrength::Excellent));
        assert!(bits >= 70);
    }

    #[test]
    fn idn_spoof_download_risk_and_unicode_tag_stripper_work_deterministically() {
        assert!(detect_idn_spoof("xn--pple-43d.com").suspicious);
        assert!(detect_idn_spoof("g\u{043e}ogle.com").suspicious);
        assert!(!detect_idn_spoof("github.com").suspicious);

        assert_eq!(classify_download_filename("invoice.pdf"), DownloadRisk::Safe);
        assert_eq!(classify_download_filename("invoice.pdf.sh"), DownloadRisk::ExecutableWarning);
        assert_eq!(classify_download_filename("setup.AppImage"), DownloadRisk::ExecutableWarning);

        let smuggled = format!("Hello{}\u{202E}World\u{200B}!", '\u{E0049}');
        assert_eq!(strip_invisible_prompt_injection_chars(&smuggled), "HelloWorld!");
    }
}
