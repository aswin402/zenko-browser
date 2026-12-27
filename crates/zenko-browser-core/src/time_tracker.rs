//! Zero-polling, privacy-first local Tab Time Tracker & Focus Guard
//! (inspired by `lorddrago12/Tab-Time-Tracker`, built natively in pure Rust for humans & AI agents).
//!
//! - Tracks active focused browsing time per domain using event timestamps (zero 1-second polling).
//! - Never tracks private/incognito sessions or `zenko://` internal pages.
//! - Auto-categorizes domains via O(log N) binary search over declarative sorted tables in
//!   `registry.rs`, with retroactive user recategorization overrides.
//! - Enforces distraction block lists, daily domain quotas, Focus Sessions, and productive custom
//!   redirects synchronously inside WebKit's `decide-policy` before a page even downloads.

use crate::constants::{
    ZBROWSER_FOCUS_PAGE_URI, ZBROWSER_TIME_TRACKER_FILENAME, ZBROWSER_TIME_TRACKER_MAX_DAYS,
    ZBROWSER_TIME_TRACKER_MAX_SESSION_SLICE_SECS,
};
use crate::error::{BrowserError, Result};
use crate::registry::lookup_default_site_category;
use crate::vault::write_owner_only_atomic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Semantic browsing category used for productivity scoring and Focus Sessions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SiteCategory {
    Work,
    Dev,
    Learning,
    Social,
    Entertainment,
    News,
    Shopping,
    #[default]
    Other,
}

impl SiteCategory {
    pub const ALL: &'static [Self] = &[
        Self::Work,
        Self::Dev,
        Self::Learning,
        Self::Social,
        Self::Entertainment,
        Self::News,
        Self::Shopping,
        Self::Other,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::Dev => "dev",
            Self::Learning => "learning",
            Self::Social => "social",
            Self::Entertainment => "entertainment",
            Self::News => "news",
            Self::Shopping => "shopping",
            Self::Other => "other",
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Work => "Work",
            Self::Dev => "Dev",
            Self::Learning => "Learning",
            Self::Social => "Social",
            Self::Entertainment => "Entertainment",
            Self::News => "News",
            Self::Shopping => "Shopping",
            Self::Other => "Other",
        }
    }

    /// Productive categories contributing to the Productive Time Score.
    #[must_use]
    pub const fn is_productive(self) -> bool {
        matches!(self, Self::Work | Self::Dev | Self::Learning)
    }

    #[must_use]
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "work" => Self::Work,
            "dev" | "code" | "engineering" => Self::Dev,
            "learning" | "learn" | "study" | "docs" => Self::Learning,
            "social" => Self::Social,
            "entertainment" | "media" | "video" | "gaming" => Self::Entertainment,
            "news" => Self::News,
            "shopping" | "shop" => Self::Shopping,
            _ => Self::Other,
        }
    }
}

/// Time aggregation window for analytics reports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimePeriod {
    #[default]
    Today,
    Week,
    Month,
}

impl TimePeriod {
    #[must_use]
    pub const fn days(self) -> u64 {
        match self {
            Self::Today => 1,
            Self::Week => 7,
            Self::Month => 30,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Today => "today",
            Self::Week => "week",
            Self::Month => "month",
        }
    }

    #[must_use]
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "week" | "7d" => Self::Week,
            "month" | "30d" => Self::Month,
            _ => Self::Today,
        }
    }
}

/// Top-sites list sort order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeSortOrder {
    #[default]
    TimeDesc,
    AlphaAsc,
}

impl TimeSortOrder {
    #[must_use]
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "alpha" | "az" | "a-z" | "alpha_asc" => Self::AlphaAsc,
            _ => Self::TimeDesc,
        }
    }
}

/// Per-domain Focus Guard rule (hard block or daily time limit + optional productive redirect URL).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusBlockRule {
    pub domain: String,
    /// `0` means always blocked while enabled; `> 0` enforces a daily limit in seconds.
    #[serde(default)]
    pub daily_limit_secs: u64,
    /// Optional custom redirect target (e.g. `https://linear.app` or `zenko://home`).
    /// Empty defaults to `zenko://focus`.
    #[serde(default)]
    pub redirect_url: String,
    #[serde(default = "default_true_tt")]
    pub enabled: bool,
    /// Temporary unix-epoch timestamp until which this rule is snoozed.
    #[serde(default)]
    pub snoozed_until_unix: u64,
}

fn default_true_tt() -> bool {
    true
}

/// Active Deep Focus session state blocking distracting categories until `ends_at_unix`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusSessionState {
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub started_at_unix: u64,
    #[serde(default)]
    pub ends_at_unix: u64,
    #[serde(default)]
    pub block_categories: Vec<SiteCategory>,
    #[serde(default)]
    pub redirect_url: String,
}

impl FocusSessionState {
    #[must_use]
    pub fn is_active_at(&self, now_unix: u64) -> bool {
        self.active && (self.ends_at_unix == 0 || now_unix < self.ends_at_unix)
    }

    #[must_use]
    pub fn remaining_secs(&self, now_unix: u64) -> u64 {
        if !self.is_active_at(now_unix) || self.ends_at_unix == 0 {
            return 0;
        }
        self.ends_at_unix.saturating_sub(now_unix)
    }
}

/// Persistent `0o600` local store for Tab Time Tracker & Focus Guard (`browser_time_tracker.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeTrackerStore {
    #[serde(default = "default_true_tt")]
    pub tracking_enabled: bool,
    /// `YYYY-MM-DD` -> `(normalized_domain -> active_seconds)`.
    #[serde(default)]
    pub daily: BTreeMap<String, BTreeMap<String, u64>>,
    /// Per-domain user category overrides (retroactively applied to all analytics views).
    #[serde(default)]
    pub category_overrides: BTreeMap<String, SiteCategory>,
    /// Explicit distraction block / daily quota rules.
    #[serde(default)]
    pub block_rules: Vec<FocusBlockRule>,
    /// Active timed Focus Session state.
    #[serde(default)]
    pub focus_session: FocusSessionState,
}

impl Default for TimeTrackerStore {
    fn default() -> Self {
        Self {
            tracking_enabled: true,
            daily: BTreeMap::new(),
            category_overrides: BTreeMap::new(),
            block_rules: Vec::new(),
            focus_session: FocusSessionState::default(),
        }
    }
}

/// Zero-polling in-memory active-tab stopwatch updated only on focus/tab/nav events.
#[derive(Debug, Clone, Default)]
pub struct ActiveTabTimer {
    active_domain: Option<String>,
    started_at_unix: u64,
}

impl ActiveTabTimer {
    /// Transitions to a new focused domain (or `None` on blur/private/internal page),
    /// returning `(previous_domain, clamped_elapsed_secs)` when `>= 1` second accumulated.
    pub fn switch_domain(&mut self, next_domain: Option<String>, now_unix: u64) -> Option<(String, u64)> {
        let normalized_next = next_domain
            .as_deref()
            .map(normalize_tracker_domain)
            .filter(|d| !d.is_empty());
        if self.active_domain == normalized_next {
            if self.active_domain.is_some() && self.started_at_unix == 0 {
                self.started_at_unix = now_unix;
            }
            return None;
        }
        let flushed = self.flush_internal(now_unix);
        self.active_domain = normalized_next;
        self.started_at_unix = match self.active_domain.is_some() {
            true => now_unix,
            false => 0,
        };
        flushed
    }

    /// Flushes elapsed time for the currently active domain while keeping the timer running.
    pub fn checkpoint(&mut self, now_unix: u64) -> Option<(String, u64)> {
        let flushed = self.flush_internal(now_unix);
        if self.active_domain.is_some() {
            self.started_at_unix = now_unix;
        }
        flushed
    }

    /// Pauses tracking (e.g. window unfocused, idle, or shutdown) and returns any accumulated slice.
    pub fn pause(&mut self, now_unix: u64) -> Option<(String, u64)> {
        let flushed = self.flush_internal(now_unix);
        self.active_domain = None;
        self.started_at_unix = 0;
        flushed
    }

    fn flush_internal(&self, now_unix: u64) -> Option<(String, u64)> {
        let dom = self.active_domain.as_ref()?;
        if self.started_at_unix == 0 || now_unix <= self.started_at_unix {
            return None;
        }
        let elapsed = now_unix
            .saturating_sub(self.started_at_unix)
            .min(ZBROWSER_TIME_TRACKER_MAX_SESSION_SLICE_SECS);
        (elapsed > 0).then(|| (dom.clone(), elapsed))
    }
}

/// Aggregated per-site row in `TimeTrackerReport`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteTimeEntry {
    pub domain: String,
    pub seconds: u64,
    pub share_pct: u8,
    pub category: SiteCategory,
    pub today_seconds: u64,
    pub daily_limit_secs: u64,
    pub blocked: bool,
}

/// Aggregated per-category row in `TimeTrackerReport`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryTimeEntry {
    pub category: SiteCategory,
    pub label: String,
    pub seconds: u64,
    pub share_pct: u8,
    pub productive: bool,
}

/// Complete analytics report rendered by `zenko://settings`, `zenko://home` Focus widget, CLI, & AI agents.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeTrackerReport {
    pub period: TimePeriod,
    pub tracking_enabled: bool,
    pub total_secs: u64,
    pub prev_total_secs: u64,
    /// Signed percentage change vs previous equivalent period (e.g. `-12` or `+24`).
    pub delta_pct: i32,
    pub productive_secs: u64,
    pub productive_pct: u8,
    pub active_domains: usize,
    pub categories: Vec<CategoryTimeEntry>,
    pub top_sites: Vec<SiteTimeEntry>,
    pub block_rules: Vec<FocusBlockRule>,
    pub focus_session: FocusSessionState,
    pub focus_remaining_secs: u64,
}

/// Result of evaluating Focus Guard on an outbound top-level navigation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FocusDecision {
    Allow,
    Redirect {
        target_url: String,
        blocked_domain: String,
        reason: String,
        daily_spent_secs: u64,
        daily_limit_secs: u64,
    },
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Pure arithmetic Howard Hinnant civil-date conversion (`YYYY-MM-DD` UTC from unix seconds).
#[must_use]
pub fn utc_day_key_from_unix(unix_secs: u64) -> String {
    let z = (unix_secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = match mp < 10 {
        true => mp + 3,
        false => mp - 9,
    };
    let year = match m <= 2 {
        true => y + 1,
        false => y,
    };
    format!("{year:04}-{m:02}-{d:02}")
}

/// Normalizes a URL or raw host string into a clean lowercase bare hostname (`www.` stripped).
#[must_use]
pub fn normalize_tracker_domain(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("zenko://")
        || trimmed.starts_with("about:")
        || trimmed.starts_with("data:")
        || trimmed.starts_with("blob:")
        || trimmed.starts_with("file:")
    {
        return String::new();
    }
    let after_scheme = match trimmed.split_once("://") {
        Some((scheme, rest)) => {
            if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
                return String::new();
            }
            rest
        }
        None => trimmed,
    };
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = match host_port.starts_with('[') {
        true => host_port
            .split(']')
            .next()
            .unwrap_or("")
            .trim_start_matches('['),
        false => host_port.split(':').next().unwrap_or(host_port),
    };
    let lower = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let stripped = lower.strip_prefix("www.").unwrap_or(&lower);
    if stripped.is_empty()
        || stripped.len() > 253
        || !stripped
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'))
    {
        return String::new();
    }
    stripped.to_string()
}

/// Resolves the effective category for a domain: user override first (supporting subdomain match),
/// then O(log N) binary-search lookup in `ZBROWSER_SITE_CATEGORY_RULES`.
#[must_use]
pub fn categorize_domain(store: &TimeTrackerStore, domain: &str) -> SiteCategory {
    let norm = normalize_tracker_domain(domain);
    if norm.is_empty() {
        return SiteCategory::Other;
    }
    // Check exact & parent-suffix user overrides first
    let mut cursor = norm.as_str();
    loop {
        if let Some(&cat) = store.category_overrides.get(cursor) {
            return cat;
        }
        match cursor.split_once('.') {
            Some((_, rest)) if rest.contains('.') => cursor = rest,
            _ => break,
        }
    }
    // Fall back to declarative sorted table in `registry.rs`
    let mut cursor = norm.as_str();
    loop {
        if let Some(cat) = lookup_default_site_category(cursor) {
            return cat;
        }
        match cursor.split_once('.') {
            Some((_, rest)) if rest.contains('.') => cursor = rest,
            _ => break,
        }
    }
    SiteCategory::Other
}

fn tracker_file(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_TIME_TRACKER_FILENAME)
}

/// Loads `browser_time_tracker.json` (returning clean defaults when absent).
pub fn load_time_tracker_store(data_dir: &Path) -> TimeTrackerStore {
    let Ok(raw) = std::fs::read_to_string(tracker_file(data_dir)) else {
        return TimeTrackerStore::default();
    };
    serde_json::from_str::<TimeTrackerStore>(&raw).unwrap_or_default()
}

/// Atomically persists `TimeTrackerStore` with `0o600` permissions and prunes days older than 90d.
pub fn save_time_tracker_store(data_dir: &Path, store: &mut TimeTrackerStore) -> Result<()> {
    while store.daily.len() > ZBROWSER_TIME_TRACKER_MAX_DAYS {
        if let Some(oldest) = store.daily.keys().next().cloned() {
            store.daily.remove(&oldest);
        } else {
            break;
        }
    }
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec_pretty(store)?;
    write_owner_only_atomic(&tracker_file(data_dir), &bytes)
}

/// Records `elapsed_secs` on `domain` for the UTC day of `now_unix` if tracking is enabled.
pub fn record_domain_time(
    data_dir: &Path,
    domain_or_url: &str,
    elapsed_secs: u64,
    now_unix: u64,
) -> Result<bool> {
    let clamped = elapsed_secs.min(ZBROWSER_TIME_TRACKER_MAX_SESSION_SLICE_SECS);
    let dom = normalize_tracker_domain(domain_or_url);
    if clamped == 0 || dom.is_empty() {
        return Ok(false);
    }
    let mut store = load_time_tracker_store(data_dir);
    if !store.tracking_enabled {
        return Ok(false);
    }
    let day = utc_day_key_from_unix(now_unix);
    let entry = store.daily.entry(day).or_default().entry(dom).or_insert(0);
    *entry = entry.saturating_add(clamped);
    save_time_tracker_store(data_dir, &mut store)?;
    Ok(true)
}

/// Persists a custom domain category override (retroactively affects all historical reports).
pub fn set_domain_category_override(
    data_dir: &Path,
    domain_or_url: &str,
    category: SiteCategory,
) -> Result<String> {
    let dom = normalize_tracker_domain(domain_or_url);
    if dom.is_empty() {
        return Err(BrowserError::Tool("invalid domain for recategorization".into()));
    }
    let mut store = load_time_tracker_store(data_dir);
    store.category_overrides.insert(dom.clone(), category);
    save_time_tracker_store(data_dir, &mut store)?;
    Ok(dom)
}

/// Toggles passive time tracking on or off.
pub fn set_time_tracking_enabled(data_dir: &Path, enabled: bool) -> Result<()> {
    let mut store = load_time_tracker_store(data_dir);
    store.tracking_enabled = enabled;
    save_time_tracker_store(data_dir, &mut store)
}

/// Upserts a Focus Guard block / daily quota rule with optional productive redirect URL.
pub fn upsert_focus_block_rule(
    data_dir: &Path,
    domain_or_url: &str,
    daily_limit_mins: u64,
    redirect_url: &str,
    enabled: bool,
) -> Result<FocusBlockRule> {
    let dom = normalize_tracker_domain(domain_or_url);
    if dom.is_empty() {
        return Err(BrowserError::Tool("invalid domain for focus block rule".into()));
    }
    let clean_redir = sanitize_focus_redirect_url(redirect_url);
    let rule = FocusBlockRule {
        domain: dom.clone(),
        daily_limit_secs: daily_limit_mins.saturating_mul(60),
        redirect_url: clean_redir,
        enabled,
        snoozed_until_unix: 0,
    };
    let mut store = load_time_tracker_store(data_dir);
    if let Some(existing) = store
        .block_rules
        .iter_mut()
        .find(|r| r.domain.eq_ignore_ascii_case(&dom))
    {
        existing.daily_limit_secs = rule.daily_limit_secs;
        existing.redirect_url = rule.redirect_url.clone();
        existing.enabled = rule.enabled;
        existing.snoozed_until_unix = 0;
    } else {
        store.block_rules.push(rule.clone());
    }
    save_time_tracker_store(data_dir, &mut store)?;
    Ok(rule)
}

/// Removes a Focus Guard block rule by domain.
pub fn remove_focus_block_rule(data_dir: &Path, domain_or_url: &str) -> Result<bool> {
    let dom = normalize_tracker_domain(domain_or_url);
    let mut store = load_time_tracker_store(data_dir);
    let before = store.block_rules.len();
    store
        .block_rules
        .retain(|r| !r.domain.eq_ignore_ascii_case(&dom));
    let removed = store.block_rules.len() != before;
    if removed {
        save_time_tracker_store(data_dir, &mut store)?;
    }
    Ok(removed)
}

/// Temporarily snoozes a blocked domain for `minutes` (clamped `1..=60`).
pub fn snooze_focus_domain(
    data_dir: &Path,
    domain_or_url: &str,
    minutes: u64,
    now_unix: u64,
) -> Result<u64> {
    let dom = normalize_tracker_domain(domain_or_url);
    if dom.is_empty() {
        return Err(BrowserError::Tool("invalid domain for snooze".into()));
    }
    let until = now_unix.saturating_add(minutes.clamp(1, 60).saturating_mul(60));
    let mut store = load_time_tracker_store(data_dir);
    if let Some(rule) = store
        .block_rules
        .iter_mut()
        .find(|r| domain_matches_rule(&dom, &r.domain))
    {
        rule.snoozed_until_unix = until;
    } else {
        // Snoozing a domain blocked only by an active Focus Session adds a temporary snoozed pass rule.
        store.block_rules.push(FocusBlockRule {
            domain: dom,
            daily_limit_secs: 0,
            redirect_url: String::new(),
            enabled: false,
            snoozed_until_unix: until,
        });
    }
    save_time_tracker_store(data_dir, &mut store)?;
    Ok(until)
}

/// Starts a timed Focus Session blocking distracting categories (defaults to `Social` + `Entertainment`).
pub fn start_focus_session(
    data_dir: &Path,
    duration_mins: u64,
    label: &str,
    categories: Vec<SiteCategory>,
    redirect_url: &str,
    now_unix: u64,
) -> Result<FocusSessionState> {
    let mins = duration_mins.clamp(1, 480);
    let cats = match categories.is_empty() {
        true => vec![SiteCategory::Social, SiteCategory::Entertainment],
        false => categories,
    };
    let session = FocusSessionState {
        active: true,
        label: match label.trim() {
            "" => "Deep Focus".to_string(),
            l => l.to_string(),
        },
        started_at_unix: now_unix,
        ends_at_unix: now_unix.saturating_add(mins.saturating_mul(60)),
        block_categories: cats,
        redirect_url: sanitize_focus_redirect_url(redirect_url),
    };
    let mut store = load_time_tracker_store(data_dir);
    store.focus_session = session.clone();
    save_time_tracker_store(data_dir, &mut store)?;
    Ok(session)
}

/// Stops any active Focus Session immediately.
pub fn stop_focus_session(data_dir: &Path) -> Result<()> {
    let mut store = load_time_tracker_store(data_dir);
    store.focus_session.active = false;
    store.focus_session.ends_at_unix = 0;
    save_time_tracker_store(data_dir, &mut store)
}

/// Clears recorded time history (optionally preserving block rules & category overrides).
pub fn clear_time_tracker_history(data_dir: &Path, clear_rules: bool) -> Result<()> {
    let mut store = load_time_tracker_store(data_dir);
    store.daily.clear();
    if clear_rules {
        store.category_overrides.clear();
        store.block_rules.clear();
        store.focus_session = FocusSessionState::default();
    }
    save_time_tracker_store(data_dir, &mut store)
}

/// Exports the full local time tracker dataset as pretty JSON for backup or external analysis.
pub fn export_time_tracker_json(data_dir: &Path) -> Result<String> {
    let store = load_time_tracker_store(data_dir);
    Ok(serde_json::to_string_pretty(&store)?)
}

fn sanitize_focus_redirect_url(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    if t.starts_with("https://") || t.starts_with("http://") || t.starts_with("zenko://") {
        return t.to_string();
    }
    if !t.contains(char::is_whitespace) && t.contains('.') {
        return format!("https://{t}");
    }
    String::new()
}

fn domain_matches_rule(domain: &str, rule_domain: &str) -> bool {
    let r = rule_domain.trim().to_ascii_lowercase();
    if r.is_empty() {
        return false;
    }
    domain == r
        || (domain.len() > r.len()
            && domain.ends_with(&r)
            && domain.as_bytes()[domain.len() - r.len() - 1] == b'.')
}

fn format_focus_page_target(domain: &str, reason: &str, spent: u64, limit: u64) -> String {
    let enc = |s: &str| -> String {
        let mut out = String::with_capacity(s.len());
        for b in s.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
                b' ' => out.push('+'),
                other => out.push_str(&format!("%{other:02X}")),
            }
        }
        out
    };
    format!(
        "{ZBROWSER_FOCUS_PAGE_URI}?domain={}&reason={}&spent={spent}&limit={limit}",
        enc(domain),
        enc(reason)
    )
}

/// Pure, synchronous Focus Guard policy evaluator called directly from WebKit `decide-policy`.
/// Never blocks internal `zenko://` pages or a rule's own redirect target (preventing loops).
#[must_use]
pub fn evaluate_focus_guard(
    store: &TimeTrackerStore,
    target_url: &str,
    now_unix: u64,
) -> FocusDecision {
    let dom = normalize_tracker_domain(target_url);
    if dom.is_empty() {
        return FocusDecision::Allow;
    }
    let today_key = utc_day_key_from_unix(now_unix);
    let spent_today = store
        .daily
        .get(&today_key)
        .map(|day| {
            day.iter()
                .filter(|(d, _)| domain_matches_rule(d, &dom) || domain_matches_rule(&dom, d))
                .map(|(_, &s)| s)
                .sum::<u64>()
        })
        .unwrap_or(0);

    // Check explicit per-domain rule first (including temporary snooze override)
    if let Some(rule) = store
        .block_rules
        .iter()
        .find(|r| domain_matches_rule(&dom, &r.domain))
    {
        if rule.snoozed_until_unix > now_unix {
            return FocusDecision::Allow;
        }
        if rule.enabled {
            let triggered = rule.daily_limit_secs == 0 || spent_today >= rule.daily_limit_secs;
            if triggered {
                let reason = match rule.daily_limit_secs {
                    0 => "Blocked by Focus Guard".to_string(),
                    lim => format!("Daily limit reached ({}m)", lim / 60),
                };
                let redir = match rule.redirect_url.trim() {
                    "" => format_focus_page_target(&dom, &reason, spent_today, rule.daily_limit_secs),
                    custom => {
                        if normalize_tracker_domain(custom) == dom {
                            format_focus_page_target(&dom, &reason, spent_today, rule.daily_limit_secs)
                        } else {
                            custom.to_string()
                        }
                    }
                };
                return FocusDecision::Redirect {
                    target_url: redir,
                    blocked_domain: dom,
                    reason,
                    daily_spent_secs: spent_today,
                    daily_limit_secs: rule.daily_limit_secs,
                };
            }
        }
    }

    // Check active timed Focus Session category block
    if store.focus_session.is_active_at(now_unix) {
        let cat = categorize_domain(store, &dom);
        if store.focus_session.block_categories.contains(&cat) {
            let reason = format!(
                "{} session ({} blocked)",
                store.focus_session.label,
                cat.label()
            );
            let redir = match store.focus_session.redirect_url.trim() {
                "" => format_focus_page_target(&dom, &reason, spent_today, 0),
                custom => {
                    if normalize_tracker_domain(custom) == dom {
                        format_focus_page_target(&dom, &reason, spent_today, 0)
                    } else {
                        custom.to_string()
                    }
                }
            };
            return FocusDecision::Redirect {
                target_url: redir,
                blocked_domain: dom,
                reason,
                daily_spent_secs: spent_today,
                daily_limit_secs: 0,
            };
        }
    }

    FocusDecision::Allow
}

/// Computes a full `Today` / `This Week` / `This Month` analytics report with period-over-period
/// comparison, productive time score, category breakdown, and sortable top sites.
#[must_use]
pub fn build_time_report(
    store: &TimeTrackerStore,
    period: TimePeriod,
    sort: TimeSortOrder,
    top_limit: usize,
    now_unix: u64,
) -> TimeTrackerReport {
    let days = period.days();
    let today_key = utc_day_key_from_unix(now_unix);
    let mut cur_totals: BTreeMap<String, u64> = BTreeMap::new();
    let mut prev_total_secs: u64 = 0;

    for offset in 0..days {
        let day_unix = now_unix.saturating_sub(offset.saturating_mul(86_400));
        let key = utc_day_key_from_unix(day_unix);
        if let Some(map) = store.daily.get(&key) {
            for (dom, &secs) in map {
                let entry = cur_totals.entry(dom.clone()).or_insert(0);
                *entry = entry.saturating_add(secs);
            }
        }
        let prev_unix = now_unix.saturating_sub((offset + days).saturating_mul(86_400));
        let prev_key = utc_day_key_from_unix(prev_unix);
        if let Some(map) = store.daily.get(&prev_key) {
            prev_total_secs = prev_total_secs.saturating_add(map.values().copied().sum::<u64>());
        }
    }

    let total_secs: u64 = cur_totals.values().copied().sum();
    let delta_pct = match prev_total_secs {
        0 => 0,
        prev => {
            let diff = total_secs as i128 - prev as i128;
            ((diff * 100) / prev as i128).clamp(-999, 999) as i32
        }
    };

    let mut cat_totals: BTreeMap<SiteCategory, u64> = BTreeMap::new();
    let mut productive_secs: u64 = 0;
    let today_map = store.daily.get(&today_key);
    let mut sites: Vec<SiteTimeEntry> = Vec::with_capacity(cur_totals.len());

    for (dom, secs) in &cur_totals {
        let cat = categorize_domain(store, dom);
        *cat_totals.entry(cat).or_insert(0) += *secs;
        if cat.is_productive() {
            productive_secs = productive_secs.saturating_add(*secs);
        }
        let share_pct = match total_secs {
            0 => 0,
            tot => ((secs.saturating_mul(100)) / tot).min(100) as u8,
        };
        let rule = store
            .block_rules
            .iter()
            .find(|r| r.enabled && domain_matches_rule(dom, &r.domain));
        sites.push(SiteTimeEntry {
            domain: dom.clone(),
            seconds: *secs,
            share_pct,
            category: cat,
            today_seconds: today_map.and_then(|m| m.get(dom)).copied().unwrap_or(0),
            daily_limit_secs: rule.map(|r| r.daily_limit_secs).unwrap_or(0),
            blocked: rule.is_some_and(|r| r.daily_limit_secs == 0),
        });
    }

    match sort {
        TimeSortOrder::TimeDesc => {
            sites.sort_by(|a, b| b.seconds.cmp(&a.seconds).then_with(|| a.domain.cmp(&b.domain)));
        }
        TimeSortOrder::AlphaAsc => {
            sites.sort_by(|a, b| a.domain.cmp(&b.domain));
        }
    }
    sites.truncate(top_limit.clamp(1, 50));

    let mut categories: Vec<CategoryTimeEntry> = cat_totals
        .into_iter()
        .map(|(cat, secs)| CategoryTimeEntry {
            category: cat,
            label: cat.label().to_string(),
            seconds: secs,
            share_pct: match total_secs {
                0 => 0,
                tot => ((secs.saturating_mul(100)) / tot).min(100) as u8,
            },
            productive: cat.is_productive(),
        })
        .collect();
    categories.sort_by(|a, b| b.seconds.cmp(&a.seconds));

    let productive_pct = match total_secs {
        0 => 0,
        tot => ((productive_secs.saturating_mul(100)) / tot).min(100) as u8,
    };

    let focus_remaining_secs = store.focus_session.remaining_secs(now_unix);
    let mut focus_session = store.focus_session.clone();
    if !focus_session.is_active_at(now_unix) {
        focus_session.active = false;
    }

    TimeTrackerReport {
        period,
        tracking_enabled: store.tracking_enabled,
        total_secs,
        prev_total_secs,
        delta_pct,
        productive_secs,
        productive_pct,
        active_domains: cur_totals.len(),
        categories,
        top_sites: sites,
        block_rules: store.block_rules.clone(),
        focus_session,
        focus_remaining_secs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_categorizes_computes_deltas_and_enforces_focus_guard() {
        let dir = std::env::temp_dir().join(format!("zenko_tt_{}", crate::new_id()));
        let now: u64 = 1_798_348_800; // 2026-12-27 UTC
        let yesterday = now - 86_400;

        assert_eq!(normalize_tracker_domain("https://www.GitHub.com/aswin402/zenko"), "github.com");
        assert_eq!(normalize_tracker_domain("zenko://settings"), "");

        // Zero-polling stopwatch clamps suspend spikes cleanly
        let mut timer = ActiveTabTimer::default();
        assert!(timer.switch_domain(Some("https://docs.rs/tokio".into()), now).is_none());
        let slice = timer
            .switch_domain(Some("https://youtube.com/watch?v=1".into()), now + 3600)
            .expect("flushed");
        assert_eq!(slice.0, "docs.rs");
        assert_eq!(slice.1, ZBROWSER_TIME_TRACKER_MAX_SESSION_SLICE_SECS);

        // Record multi-day activity
        record_domain_time(&dir, "https://github.com/aswin402", 600, now).expect("gh");
        record_domain_time(&dir, "https://docs.rs/serde", 300, now).expect("docs");
        record_domain_time(&dir, "https://www.youtube.com/watch?v=1", 300, now).expect("yt");
        record_domain_time(&dir, "https://github.com", 600, yesterday).expect("prev");

        let store = load_time_tracker_store(&dir);
        let rep = build_time_report(&store, TimePeriod::Today, TimeSortOrder::TimeDesc, 8, now);
        assert_eq!(rep.total_secs, 1200);
        assert_eq!(rep.prev_total_secs, 600);
        assert_eq!(rep.delta_pct, 100);
        assert_eq!(rep.productive_secs, 900);
        assert_eq!(rep.productive_pct, 75);
        assert_eq!(rep.top_sites[0].domain, "github.com");

        // Retroactive recategorization flips YouTube -> Learning (100% productive!)
        set_domain_category_override(&dir, "youtube.com", SiteCategory::Learning).expect("recat");
        let store2 = load_time_tracker_store(&dir);
        let rep2 = build_time_report(&store2, TimePeriod::Today, TimeSortOrder::AlphaAsc, 8, now);
        assert_eq!(rep2.productive_pct, 100);
        assert_eq!(rep2.top_sites[0].domain, "docs.rs");

        // Block list + daily limit + custom redirect + snooze
        upsert_focus_block_rule(&dir, "reddit.com", 0, "https://linear.app", true).expect("block");
        upsert_focus_block_rule(&dir, "youtube.com", 4, "", true).expect("quota");
        let store3 = load_time_tracker_store(&dir);
        match evaluate_focus_guard(&store3, "https://old.reddit.com/r/rust", now) {
            FocusDecision::Redirect { target_url, .. } => assert_eq!(target_url, "https://linear.app"),
            FocusDecision::Allow => panic!("expected reddit redirect"),
        }
        // YouTube has 300s >= 240s (4m) quota -> redirects to zenko://focus
        match evaluate_focus_guard(&store3, "https://www.youtube.com/", now) {
            FocusDecision::Redirect { target_url, .. } => {
                assert!(target_url.starts_with(ZBROWSER_FOCUS_PAGE_URI));
            }
            FocusDecision::Allow => panic!("expected youtube quota redirect"),
        }
        // Snooze allows access temporarily
        snooze_focus_domain(&dir, "reddit.com", 5, now).expect("snooze");
        let store4 = load_time_tracker_store(&dir);
        assert_eq!(
            evaluate_focus_guard(&store4, "https://www.reddit.com/", now + 60),
            FocusDecision::Allow
        );

        // Deep Focus Session blocks Social domains automatically
        start_focus_session(&dir, 25, "Coding Sprint", vec![SiteCategory::Social], "", now)
            .expect("session");
        let store5 = load_time_tracker_store(&dir);
        match evaluate_focus_guard(&store5, "https://x.com/home", now + 10) {
            FocusDecision::Redirect { target_url, .. } => {
                assert!(target_url.starts_with(ZBROWSER_FOCUS_PAGE_URI));
            }
            FocusDecision::Allow => panic!("expected focus session redirect"),
        }

        let exported = export_time_tracker_json(&dir).expect("export");
        assert!(exported.contains("github.com"));
        clear_time_tracker_history(&dir, false).expect("clear");
        let store6 = load_time_tracker_store(&dir);
        assert!(store6.daily.is_empty());
        assert!(!store6.block_rules.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
