//! Zero-Knowledge Autonomous Agent Env System, Hash-Chained Vault Audit Log, and
//! Pure-Rust Bitwarden JSON / KeePassXC CSV Importers.
//!
//! Design goals:
//! - **100% Autonomous (Zero Human-in-the-Loop Popups):** Pre-authorized `AutonomousBlind`
//!   handles resolve in <1ms inside Rust for high-throughput 100-form automation while keeping
//!   the AI agent completely blind to plaintext values.
//! - **Zero-Knowledge Handles (`{{env:ALIAS}}`, `$ZENKO_ENV_ALIAS`, `env://ALIAS`):**
//!   Agents only ever see the handle manifest (`alias`, `kind`, `allowed_origins`, `policy`),
//!   never raw secrets.
//! - **Encrypted at Rest:** Every env handle secret is stored inside `BrowserVault` (`vault.enc`
//!   + per-item HKDF/AAD `browser_vault_v2.enc`).
//! - **Tamper-Evident Audit Log:** Append-only SHA-256 hash-chained `browser_vault_audit.jsonl`
//!   recording every resolve/fill/deny event without EVER logging a secret value.

use crate::constants::{
    ZBROWSER_VAULT_AUDIT_FILENAME, ZBROWSER_VAULT_AUDIT_MAX_ENTRIES, ZBROWSER_VAULT_ENV_KEY_PREFIX,
    ZBROWSER_VAULT_TOTP_KEY_PREFIX,
};
use crate::crypto::{generate_live_totp, parse_totp_spec, sha256_hex};
use crate::error::{BrowserError, Result};
use crate::history::current_utc_rfc3339;
use crate::security::{UriMatchMode, canonical_origin, match_credential_uri};
use crate::vault::{BrowserSecretStore, BrowserVault, write_owner_only_atomic};
use serde::{Deserialize, Serialize};
use std::path::Path;
use zeroize::Zeroizing;

fn default_true_env() -> bool {
    true
}

/// Determines whether autonomous AI agents may blindly inject a credential/env handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AgentAccessPolicy {
    /// Human-only: AI agents are strictly forbidden from touching this secret.
    #[default]
    HumanOnly,
    /// Pre-authorized autonomous blind fill: AI agents can fill forms at full speed with zero
    /// popups while never receiving plaintext values (DOM sealed + screenshots masked).
    AutonomousBlind,
}

impl AgentAccessPolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::HumanOnly => "human_only",
            Self::AutonomousBlind => "autonomous_blind",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "autonomous_blind" | "autonomous" | "agent" | "allow" | "allowed" | "true" => {
                Self::AutonomousBlind
            }
            _ => Self::HumanOnly,
        }
    }
}

/// Semantic category of an Agent Env Handle (controls masking, TOTP generation, & field sealing).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EnvSecretKind {
    #[default]
    Password,
    Email,
    Username,
    Totp,
    ApiKey,
    Phone,
    Address,
    Custom,
}

impl EnvSecretKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Email => "email",
            Self::Username => "username",
            Self::Totp => "totp",
            Self::ApiKey => "api_key",
            Self::Phone => "phone",
            Self::Address => "address",
            Self::Custom => "custom",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "email" | "mail" => Self::Email,
            "username" | "user" | "login" => Self::Username,
            "totp" | "otp" | "2fa" | "mfa" => Self::Totp,
            "api_key" | "apikey" | "token" | "secret" => Self::ApiKey,
            "phone" | "tel" => Self::Phone,
            "address" => Self::Address,
            "custom" | "text" => Self::Custom,
            _ => Self::Password,
        }
    }

    pub fn mask_label(self) -> &'static str {
        match self {
            Self::Password => "[MASKED:PASSWORD]",
            Self::Email => "[MASKED:EMAIL]",
            Self::Username => "[MASKED:USERNAME]",
            Self::Totp => "[MASKED:OTP]",
            Self::ApiKey => "[MASKED:SECRET]",
            Self::Phone => "[MASKED:PHONE]",
            Self::Address => "[MASKED:ADDRESS]",
            Self::Custom => "[MASKED:ENV]",
        }
    }
}

/// Stored metadata for an encrypted Agent Env Handle (no raw secret stored in this struct).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentEnvHandleMeta {
    pub id: String,
    pub alias: String,
    pub kind: EnvSecretKind,
    /// Domain/origin allowlist. Use `["*"]` ONLY when the user explicitly opts in for reusable
    /// multi-site autonomous form profiles (e.g. test-signup email/phone/name across 100 sites).
    #[serde(default)]
    pub allowed_origins: Vec<String>,
    #[serde(default)]
    pub uri_match_mode: UriMatchMode,
    #[serde(default)]
    pub policy: AgentAccessPolicy,
    #[serde(default = "default_true_env")]
    pub require_https: bool,
    #[serde(default = "default_true_env")]
    pub mask_in_screenshots: bool,
    #[serde(default)]
    pub linked_login_id: Option<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub last_used_at: String,
    #[serde(default)]
    pub use_count: u64,
}

/// Safe public manifest item returned to AI agents (ZERO secret values ever exposed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentEnvManifestItem {
    pub alias: String,
    pub ref_syntax: String,
    pub kind: EnvSecretKind,
    pub allowed_origins: Vec<String>,
    pub uri_match_mode: UriMatchMode,
    pub policy: AgentAccessPolicy,
    pub mask_in_screenshots: bool,
    pub use_count: u64,
}

impl From<&AgentEnvHandleMeta> for AgentEnvManifestItem {
    fn from(m: &AgentEnvHandleMeta) -> Self {
        Self {
            alias: m.alias.clone(),
            ref_syntax: format!("{{{{env:{}}}}}", m.alias),
            kind: m.kind,
            allowed_origins: m.allowed_origins.clone(),
            uri_match_mode: m.uri_match_mode,
            policy: m.policy,
            mask_in_screenshots: m.mask_in_screenshots,
            use_count: m.use_count,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredEnvBundle {
    meta: AgentEnvHandleMeta,
    secret: String,
}

/// Validates and normalizes an env handle alias (`UPPER_SNAKE_CASE`, 2..=48 ASCII chars).
pub fn normalize_env_alias(raw: &str) -> Result<String> {
    let trimmed = raw
        .trim()
        .strip_prefix("ZENKO_ENV_")
        .or_else(|| raw.trim().strip_prefix("zenko_env_"))
        .unwrap_or(raw.trim());
    let mut out = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        match ch {
            'a'..='z' => out.push(ch.to_ascii_uppercase()),
            'A'..='Z' | '0'..='9' | '_' => out.push(ch),
            '-' | '.' | ' ' => out.push('_'),
            _ => {
                return Err(BrowserError::Tool(format!(
                    "invalid character `{ch}` in env alias `{raw}`"
                )));
            }
        }
    }
    let clean = out.trim_matches('_').to_string();
    if clean.len() < 2 || clean.len() > 48 || !clean.as_bytes()[0].is_ascii_alphabetic() {
        return Err(BrowserError::Tool(
            "env alias must start with a letter and be 2..=48 characters (e.g. `GOOGLE_PASS`)".into(),
        ));
    }
    Ok(clean)
}

/// Parses a single direct env handle reference without regex:
/// - `{{env:ALIAS}}`
/// - `env://ALIAS`
/// - `$ZENKO_ENV_ALIAS` or `${ZENKO_ENV_ALIAS}`
pub fn parse_exact_env_handle(raw: &str) -> Option<String> {
    let t = raw.trim();
    let inner = t
        .strip_prefix("{{env:")
        .and_then(|s| s.strip_suffix("}}"))
        .or_else(|| t.strip_prefix("env://"))
        .or_else(|| t.strip_prefix("${ZENKO_ENV_").and_then(|s| s.strip_suffix('}')))
        .or_else(|| t.strip_prefix("$ZENKO_ENV_"))?;
    normalize_env_alias(inner).ok()
}

/// Scans a text string for any embedded `{{env:ALIAS}}` or `$ZENKO_ENV_ALIAS` references
/// without regex, returning all unique referenced aliases in order.
pub fn extract_env_handle_aliases(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"{{env:") {
            if let Some(rel_end) = input[i + 6..].find("}}") {
                let candidate = &input[i + 6..i + 6 + rel_end];
                if let Ok(alias) = normalize_env_alias(candidate)
                    && !out.contains(&alias)
                {
                    out.push(alias);
                }
                i += 6 + rel_end + 2;
                continue;
            }
        } else if bytes[i..].starts_with(b"${ZENKO_ENV_") {
            if let Some(rel_end) = input[i + 12..].find('}') {
                let candidate = &input[i + 12..i + 12 + rel_end];
                if let Ok(alias) = normalize_env_alias(candidate)
                    && !out.contains(&alias)
                {
                    out.push(alias);
                }
                i += 12 + rel_end + 1;
                continue;
            }
        } else if bytes[i..].starts_with(b"$ZENKO_ENV_") {
            let start = i + 11;
            let mut end = start;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
            {
                end += 1;
            }
            if end > start
                && let Ok(alias) = normalize_env_alias(&input[start..end])
                && !out.contains(&alias)
            {
                out.push(alias);
            }
            i = end.max(i + 1);
            continue;
        }
        i += 1;
    }
    if out.is_empty()
        && let Some(exact) = parse_exact_env_handle(input)
    {
        out.push(exact);
    }
    out
}

pub fn vault_env_key(alias: &str) -> String {
    format!("{ZBROWSER_VAULT_ENV_KEY_PREFIX}{alias}")
}

pub fn vault_totp_key_for_login(login_id: &str) -> String {
    format!("{ZBROWSER_VAULT_TOTP_KEY_PREFIX}{login_id}")
}

fn env_index_key() -> &'static str {
    "zbrowser_env_index_v1"
}

/// Loads all stored Agent Env Handle metadata (NO secret values) from the encrypted vault.
pub fn list_agent_env_handles(vault: &dyn BrowserSecretStore) -> Vec<AgentEnvHandleMeta> {
    let Ok(Some(raw)) = vault.get_secret(env_index_key()) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<AgentEnvHandleMeta>>(raw.as_str()).unwrap_or_default()
}

/// Returns the AI-safe manifest of env handles (only `AutonomousBlind` handles when `for_agent == true`).
pub fn list_agent_env_manifest(
    vault: &dyn BrowserSecretStore,
    for_agent: bool,
) -> Vec<AgentEnvManifestItem> {
    list_agent_env_handles(vault)
        .iter()
        .filter(|m| !for_agent || m.policy == AgentAccessPolicy::AutonomousBlind)
        .map(AgentEnvManifestItem::from)
        .collect()
}

/// Saves or updates an encrypted Agent Env Handle inside `vault` (and mirrors into `VaultV2Store`
/// per-item HKDF/AAD storage when `vault_v2` is provided).
#[allow(clippy::too_many_arguments)]
pub fn upsert_agent_env_handle(
    vault: &dyn BrowserSecretStore,
    vault_v2: Option<&BrowserVault>,
    raw_alias: &str,
    secret_value: &str,
    kind: EnvSecretKind,
    allowed_origins: Vec<String>,
    uri_match_mode: UriMatchMode,
    policy: AgentAccessPolicy,
    require_https: bool,
    mask_in_screenshots: bool,
    linked_login_id: Option<String>,
    notes: &str,
) -> Result<AgentEnvHandleMeta> {
    let alias = normalize_env_alias(raw_alias)?;
    if secret_value.is_empty() && linked_login_id.is_none() {
        return Err(BrowserError::Tool(
            "env handle requires a non-empty secret value or `linked_login_id`".into(),
        ));
    }
    if kind == EnvSecretKind::Totp && !secret_value.is_empty() {
        let _ = parse_totp_spec(secret_value)?;
    }
    let clean_origins: Vec<String> = allowed_origins
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .take(32)
        .collect();
    if clean_origins.is_empty() && policy == AgentAccessPolicy::AutonomousBlind {
        return Err(BrowserError::PolicyDenied(
            "AutonomousBlind env handle requires at least one allowed domain/origin (or explicit `*` for multi-site forms)".into(),
        ));
    }
    // High-privilege secrets (Password / Totp / ApiKey) MUST NEVER use wildcard `*`!
    if matches!(
        kind,
        EnvSecretKind::Password | EnvSecretKind::Totp | EnvSecretKind::ApiKey
    ) && clean_origins.iter().any(|o| o == "*")
    {
        return Err(BrowserError::PolicyDenied(
            "Password, TOTP, and API key env handles cannot use wildcard `*` — bind them to explicit domain(s)".into(),
        ));
    }

    let now = current_utc_rfc3339();
    let mut index = list_agent_env_handles(vault);
    let meta = if let Some(existing) = index.iter_mut().find(|m| m.alias == alias) {
        existing.kind = kind;
        existing.allowed_origins = clean_origins;
        existing.uri_match_mode = uri_match_mode;
        existing.policy = policy;
        existing.require_https = require_https;
        existing.mask_in_screenshots = mask_in_screenshots;
        existing.linked_login_id = linked_login_id;
        existing.notes = notes.trim().to_string();
        existing.updated_at = now;
        existing.clone()
    } else {
        let item = AgentEnvHandleMeta {
            id: format!("env_{}", crate::new_id()),
            alias: alias.clone(),
            kind,
            allowed_origins: clean_origins,
            uri_match_mode,
            policy,
            require_https,
            mask_in_screenshots,
            linked_login_id,
            notes: notes.trim().to_string(),
            created_at: now.clone(),
            updated_at: now,
            last_used_at: String::new(),
            use_count: 0,
        };
        index.push(item.clone());
        item
    };

    if !secret_value.is_empty() {
        vault.set_secret(&vault_env_key(&alias), secret_value)?;
    }
    let idx_json = Zeroizing::new(serde_json::to_string(&index)?);
    vault.set_secret(env_index_key(), idx_json.as_str())?;

    if let Some(v2) = vault_v2 {
        let bundle = StoredEnvBundle {
            meta: meta.clone(),
            secret: secret_value.to_string(),
        };
        let payload = Zeroizing::new(serde_json::to_vec(&bundle)?);
        let aad_tag = meta.allowed_origins.join(",");
        let _ = v2.set_v2_item(&meta.id, "agent_env", &aad_tag, &payload);
    }
    Ok(meta)
}

pub fn delete_agent_env_handle(
    vault: &dyn BrowserSecretStore,
    vault_v2: Option<&BrowserVault>,
    raw_alias: &str,
) -> Result<bool> {
    let alias = normalize_env_alias(raw_alias)?;
    let mut index = list_agent_env_handles(vault);
    let mut removed_id: Option<String> = None;
    index.retain(|m| {
        if m.alias == alias {
            removed_id = Some(m.id.clone());
            false
        } else {
            true
        }
    });
    let Some(id) = removed_id else {
        return Ok(false);
    };
    let _ = vault.remove_secret(&vault_env_key(&alias));
    if let Some(v2) = vault_v2 {
        let _ = v2.remove_v2_item(&id);
    }
    let idx_json = Zeroizing::new(serde_json::to_string(&index)?);
    vault.set_secret(env_index_key(), idx_json.as_str())?;
    Ok(true)
}

/// Output of resolving an input text or `{{env:ALIAS}}` reference strictly in-process.
pub struct ResolvedEnvInput {
    pub value: Zeroizing<String>,
    pub resolved_aliases: Vec<String>,
    pub should_seal: bool,
    pub mask_in_screenshots: bool,
    pub primary_kind: Option<EnvSecretKind>,
}

fn env_origin_allowed(meta: &AgentEnvHandleMeta, active_page_url: &str) -> Result<()> {
    let Some(active) = canonical_origin(active_page_url) else {
        return Err(BrowserError::PolicyDenied(format!(
            "cannot resolve env handle `{}`: active tab has no valid http(s) origin",
            meta.alias
        )));
    };
    if meta.require_https && !active.is_secure_context {
        return Err(BrowserError::PolicyDenied(format!(
            "blocked env handle `{}` on insecure plaintext HTTP origin `{}`",
            meta.alias, active.origin
        )));
    }
    for rule in &meta.allowed_origins {
        if rule == "*"
            && !matches!(
                meta.kind,
                EnvSecretKind::Password | EnvSecretKind::Totp | EnvSecretKind::ApiKey
            )
        {
            return Ok(());
        }
        if match_credential_uri(active_page_url, rule, meta.uri_match_mode, meta.require_https)
            .is_allowed()
        {
            return Ok(());
        }
    }
    Err(BrowserError::PolicyDenied(format!(
        "blocked env handle `{}` on unauthorized origin `{}` (allowed: {:?})",
        meta.alias, active.origin, meta.allowed_origins
    )))
}

/// Resolves a single env handle strictly against `active_page_url` and actor policy (`for_agent`).
/// Computes live RFC 6238 TOTP codes automatically when `kind == EnvSecretKind::Totp`.
pub fn resolve_single_env_handle(
    data_dir: &Path,
    vault: &dyn BrowserSecretStore,
    raw_alias: &str,
    active_page_url: &str,
    for_agent: bool,
) -> Result<(AgentEnvHandleMeta, Zeroizing<String>)> {
    let alias = normalize_env_alias(raw_alias)?;
    let mut index = list_agent_env_handles(vault);
    let Some(pos) = index.iter().position(|m| m.alias == alias) else {
        let _ = append_vault_audit_event(
            data_dir,
            if for_agent { "agent" } else { "human" },
            "env_resolve",
            &alias,
            active_page_url,
            "denied",
            "unknown env handle alias",
        );
        return Err(BrowserError::Tool(format!(
            "unknown env handle `{{{{env:{alias}}}}}` — create it in Settings -> Passwords & Vault -> Agent Env"
        )));
    };
    let meta = index[pos].clone();
    if for_agent && meta.policy != AgentAccessPolicy::AutonomousBlind {
        let _ = append_vault_audit_event(
            data_dir,
            "agent",
            "env_resolve",
            &alias,
            active_page_url,
            "denied",
            "handle is locked to Human-Only",
        );
        return Err(BrowserError::PolicyDenied(format!(
            "env handle `{alias}` is Human-Only — switch its policy to `autonomous_blind` in Settings -> Passwords & Vault to permit autonomous agent blind fill"
        )));
    }
    if let Err(err) = env_origin_allowed(&meta, active_page_url) {
        let _ = append_vault_audit_event(
            data_dir,
            if for_agent { "agent" } else { "human" },
            "env_resolve",
            &alias,
            active_page_url,
            "denied",
            &err.to_string(),
        );
        return Err(err);
    }

    let raw_secret = match vault.get_secret(&vault_env_key(&alias))? {
        Some(s) => s,
        None => {
            if let Some(ref lid) = meta.linked_login_id {
                let key = match meta.kind {
                    EnvSecretKind::Totp => vault_totp_key_for_login(lid),
                    _ => format!("{}{}", crate::constants::ZBROWSER_VAULT_LOGIN_KEY_PREFIX, lid),
                };
                vault.get_secret(&key)?.ok_or_else(|| {
                    BrowserError::Vault(format!("linked secret missing for env handle `{alias}`"))
                })?
            } else {
                return Err(BrowserError::Vault(format!(
                    "encrypted value missing for env handle `{alias}`"
                )));
            }
        }
    };

    let resolved = match meta.kind {
        EnvSecretKind::Totp => generate_live_totp(raw_secret.as_str())?.0,
        _ => raw_secret,
    };

    index[pos].use_count = index[pos].use_count.saturating_add(1);
    index[pos].last_used_at = current_utc_rfc3339();
    let updated_meta = index[pos].clone();
    if let Ok(idx_json) = serde_json::to_string(&index) {
        let _ = vault.set_secret(env_index_key(), &idx_json);
    }
    let _ = append_vault_audit_event(
        data_dir,
        if for_agent { "agent" } else { "human" },
        match meta.kind {
            EnvSecretKind::Totp => "totp_fill",
            _ => "env_fill",
        },
        &alias,
        active_page_url,
        "allowed",
        "origin & policy verified",
    );
    Ok((updated_meta, resolved))
}

/// Resolves any `{{env:ALIAS}}` / `$ZENKO_ENV_ALIAS` / `env://ALIAS` placeholders inside `input`
/// for browser form injection. If no env handle is referenced, passes `input` through untouched.
pub fn resolve_env_template_for_origin(
    data_dir: &Path,
    vault: &dyn BrowserSecretStore,
    input: &str,
    active_page_url: &str,
    for_agent: bool,
) -> Result<ResolvedEnvInput> {
    if let Some(exact_alias) = parse_exact_env_handle(input) {
        let (meta, secret) =
            resolve_single_env_handle(data_dir, vault, &exact_alias, active_page_url, for_agent)?;
        return Ok(ResolvedEnvInput {
            value: secret,
            resolved_aliases: vec![meta.alias],
            should_seal: true,
            mask_in_screenshots: meta.mask_in_screenshots,
            primary_kind: Some(meta.kind),
        });
    }
    let aliases = extract_env_handle_aliases(input);
    if aliases.is_empty() {
        return Ok(ResolvedEnvInput {
            value: Zeroizing::new(input.to_string()),
            resolved_aliases: Vec::new(),
            should_seal: false,
            mask_in_screenshots: false,
            primary_kind: None,
        });
    }
    let mut rendered = input.to_string();
    let mut resolved_aliases = Vec::new();
    let mut mask_any = false;
    let mut primary_kind = None;
    for alias in aliases {
        let (meta, secret) =
            resolve_single_env_handle(data_dir, vault, &alias, active_page_url, for_agent)?;
        let patterns = [
            format!("{{{{env:{alias}}}}}"),
            format!("${{ZENKO_ENV_{alias}}}"),
            format!("$ZENKO_ENV_{alias}"),
        ];
        for pat in &patterns {
            if rendered.contains(pat) {
                rendered = rendered.replace(pat, secret.as_str());
            }
        }
        if primary_kind.is_none() {
            primary_kind = Some(meta.kind);
        }
        mask_any |= meta.mask_in_screenshots;
        resolved_aliases.push(meta.alias);
    }
    Ok(ResolvedEnvInput {
        value: Zeroizing::new(rendered),
        resolved_aliases,
        should_seal: true,
        mask_in_screenshots: mask_any,
        primary_kind,
    })
}

/// Resolves a batch of input templates (e.g., all fields of a `fillForm` call) in a SINGLE
/// encrypted vault index read + single coalesced `use_count` flush (eliminating redundant disk
/// re-encryptions during high-throughput 100-form autonomous automation).
pub fn resolve_env_templates_batch_for_origin(
    data_dir: &Path,
    vault: &dyn BrowserSecretStore,
    inputs: &[String],
    active_page_url: &str,
    for_agent: bool,
) -> Result<Vec<ResolvedEnvInput>> {
    let mut index = list_agent_env_handles(vault);
    let mut index_dirty = false;
    let now = current_utc_rfc3339();
    let actor = if for_agent { "agent" } else { "human" };
    let mut results = Vec::with_capacity(inputs.len());

    let mut resolve_one = |raw_alias: &str| -> Result<(AgentEnvHandleMeta, Zeroizing<String>)> {
        let alias = normalize_env_alias(raw_alias)?;
        let Some(pos) = index.iter().position(|m| m.alias == alias) else {
            let _ = append_vault_audit_event(
                data_dir,
                actor,
                "env_resolve",
                &alias,
                active_page_url,
                "denied",
                "unknown env handle alias",
            );
            return Err(BrowserError::Tool(format!(
                "unknown env handle `{{{{env:{alias}}}}}` — create it in Settings -> Passwords & Vault -> Agent Env"
            )));
        };
        let meta = index[pos].clone();
        if for_agent && meta.policy != AgentAccessPolicy::AutonomousBlind {
            let _ = append_vault_audit_event(
                data_dir,
                "agent",
                "env_resolve",
                &alias,
                active_page_url,
                "denied",
                "handle is locked to Human-Only",
            );
            return Err(BrowserError::PolicyDenied(format!(
                "env handle `{alias}` is Human-Only — switch its policy to `autonomous_blind` in Settings -> Passwords & Vault to permit autonomous agent blind fill"
            )));
        }
        if let Err(err) = env_origin_allowed(&meta, active_page_url) {
            let _ = append_vault_audit_event(
                data_dir,
                actor,
                "env_resolve",
                &alias,
                active_page_url,
                "denied",
                &err.to_string(),
            );
            return Err(err);
        }
        let raw_secret = match vault.get_secret(&vault_env_key(&alias))? {
            Some(s) => s,
            None => {
                if let Some(ref lid) = meta.linked_login_id {
                    let key = match meta.kind {
                        EnvSecretKind::Totp => vault_totp_key_for_login(lid),
                        _ => format!(
                            "{}{}",
                            crate::constants::ZBROWSER_VAULT_LOGIN_KEY_PREFIX,
                            lid
                        ),
                    };
                    vault.get_secret(&key)?.ok_or_else(|| {
                        BrowserError::Vault(format!(
                            "linked secret missing for env handle `{alias}`"
                        ))
                    })?
                } else {
                    return Err(BrowserError::Vault(format!(
                        "encrypted value missing for env handle `{alias}`"
                    )));
                }
            }
        };
        let resolved = match meta.kind {
            EnvSecretKind::Totp => generate_live_totp(raw_secret.as_str())?.0,
            _ => raw_secret,
        };
        index[pos].use_count = index[pos].use_count.saturating_add(1);
        index[pos].last_used_at = now.clone();
        index_dirty = true;
        let updated_meta = index[pos].clone();
        let _ = append_vault_audit_event(
            data_dir,
            actor,
            match meta.kind {
                EnvSecretKind::Totp => "totp_fill",
                _ => "env_fill",
            },
            &alias,
            active_page_url,
            "allowed",
            "origin & policy verified",
        );
        Ok((updated_meta, resolved))
    };

    for input in inputs {
        if let Some(exact_alias) = parse_exact_env_handle(input) {
            let (meta, secret) = resolve_one(&exact_alias)?;
            results.push(ResolvedEnvInput {
                value: secret,
                resolved_aliases: vec![meta.alias],
                should_seal: true,
                mask_in_screenshots: meta.mask_in_screenshots,
                primary_kind: Some(meta.kind),
            });
            continue;
        }
        let aliases = extract_env_handle_aliases(input);
        if aliases.is_empty() {
            results.push(ResolvedEnvInput {
                value: Zeroizing::new(input.clone()),
                resolved_aliases: Vec::new(),
                should_seal: false,
                mask_in_screenshots: false,
                primary_kind: None,
            });
            continue;
        }
        let mut rendered = input.clone();
        let mut resolved_aliases = Vec::new();
        let mut mask_any = false;
        let mut primary_kind = None;
        for alias in aliases {
            let (meta, secret) = resolve_one(&alias)?;
            let patterns = [
                format!("{{{{env:{alias}}}}}"),
                format!("${{ZENKO_ENV_{alias}}}"),
                format!("$ZENKO_ENV_{alias}"),
            ];
            for pat in &patterns {
                if rendered.contains(pat) {
                    rendered = rendered.replace(pat, secret.as_str());
                }
            }
            if primary_kind.is_none() {
                primary_kind = Some(meta.kind);
            }
            mask_any |= meta.mask_in_screenshots;
            resolved_aliases.push(meta.alias);
        }
        results.push(ResolvedEnvInput {
            value: Zeroizing::new(rendered),
            resolved_aliases,
            should_seal: true,
            mask_in_screenshots: mask_any,
            primary_kind,
        });
    }

    if index_dirty && let Ok(idx_json) = serde_json::to_string(&index) {
        let _ = vault.set_secret(env_index_key(), &idx_json);
    }
    Ok(results)
}

/// Collects all non-empty vault secrets & known identity emails (for multi-encoding redaction and
/// pre-screenshot visual masking). NEVER expose this list to LLM outputs!
pub fn collect_all_vault_sensitive_values(
    vault: &dyn BrowserSecretStore,
    extra_usernames: &[String],
) -> Vec<String> {
    let mut out = vault.all_secret_values();
    for u in extra_usernames {
        let t = u.trim();
        if t.len() >= 5 && !out.iter().any(|x| x == t) {
            out.push(t.to_string());
        }
    }
    out
}

// ─── Tamper-Evident SHA-256 Hash-Chained Audit Log ───────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultAuditEntry {
    pub ts: String,
    pub actor: String,
    pub op: String,
    pub target: String,
    pub origin: String,
    pub outcome: String,
    pub reason: String,
    pub prev_hash: String,
    pub entry_hash: String,
}

fn compute_audit_hash(
    ts: &str,
    actor: &str,
    op: &str,
    target: &str,
    origin: &str,
    outcome: &str,
    reason: &str,
    prev_hash: &str,
) -> String {
    let material = format!("{ts}|{actor}|{op}|{target}|{origin}|{outcome}|{reason}|{prev_hash}");
    sha256_hex(material.as_bytes())
}

pub fn load_vault_audit_log(data_dir: &Path, limit: usize) -> Vec<VaultAuditEntry> {
    let path = data_dir.join(ZBROWSER_VAULT_AUDIT_FILENAME);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut entries: Vec<VaultAuditEntry> = raw
        .lines()
        .filter_map(|line| serde_json::from_str::<VaultAuditEntry>(line).ok())
        .collect();
    if entries.len() > limit {
        let start = entries.len() - limit;
        entries = entries.split_off(start);
    }
    entries
}

/// Verifies the SHA-256 hash chain integrity of `browser_vault_audit.jsonl`.
pub fn verify_vault_audit_chain(entries: &[VaultAuditEntry]) -> bool {
    for (i, e) in entries.iter().enumerate() {
        if i > 0 && e.prev_hash != entries[i - 1].entry_hash {
            return false;
        }
        let expected = compute_audit_hash(
            &e.ts,
            &e.actor,
            &e.op,
            &e.target,
            &e.origin,
            &e.outcome,
            &e.reason,
            &e.prev_hash,
        );
        if e.entry_hash != expected {
            return false;
        }
    }
    true
}

struct AuditTailState {
    last_hash: String,
    line_count: usize,
    file_len: u64,
}

fn audit_tail_cache() -> &'static std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, AuditTailState>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, AuditTailState>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Appends a hash-chained non-secret audit record to `browser_vault_audit.jsonl` (`0600`)
/// using O(1) append-only writes with automatic bounded compaction, eliminating O(N^2)
/// full-file rewrites during high-volume autonomous form runs while preserving exact SHA-256 chain integrity.
pub fn append_vault_audit_event(
    data_dir: &Path,
    actor: &str,
    op: &str,
    target: &str,
    raw_origin: &str,
    outcome: &str,
    reason: &str,
) -> Result<()> {
    use std::io::Write;
    let origin = canonical_origin(raw_origin)
        .map(|c| c.origin)
        .unwrap_or_else(|| raw_origin.trim().chars().take(120).collect());
    let path = data_dir.join(ZBROWSER_VAULT_AUDIT_FILENAME);
    let ts = current_utc_rfc3339();
    let clean_reason: String = reason.trim().chars().take(160).collect();

    let Ok(mut cache) = audit_tail_cache().lock() else {
        return Ok(());
    };
    let disk_len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let can_fast_append = cache.get(&path).is_some_and(|st| {
        st.file_len == disk_len && st.line_count < ZBROWSER_VAULT_AUDIT_MAX_ENTRIES + 64
    });

    if can_fast_append && let Some(st) = cache.get_mut(&path) {
        let entry_hash = compute_audit_hash(
            &ts,
            actor,
            op,
            target,
            &origin,
            outcome,
            &clean_reason,
            &st.last_hash,
        );
        let entry = VaultAuditEntry {
            ts,
            actor: actor.to_string(),
            op: op.to_string(),
            target: target.to_string(),
            origin,
            outcome: outcome.to_string(),
            reason: clean_reason,
            prev_hash: st.last_hash.clone(),
            entry_hash: entry_hash.clone(),
        };
        let mut line = serde_json::to_string(&entry)?;
        line.push('\n');
        let mut open_opts = std::fs::OpenOptions::new();
        open_opts.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            open_opts.mode(crate::constants::BROWSER_FILE_MODE_OWNER_ONLY);
        }
        std::fs::create_dir_all(data_dir)?;
        let mut f = open_opts.open(&path)?;
        f.write_all(line.as_bytes())?;
        st.last_hash = entry_hash;
        st.line_count += 1;
        st.file_len += line.len() as u64;
        return Ok(());
    }

    let mut entries = load_vault_audit_log(data_dir, ZBROWSER_VAULT_AUDIT_MAX_ENTRIES);
    let prev_hash = entries
        .last()
        .map(|e| e.entry_hash.clone())
        .unwrap_or_else(|| "0".repeat(64));
    let entry_hash = compute_audit_hash(
        &ts,
        actor,
        op,
        target,
        &origin,
        outcome,
        &clean_reason,
        &prev_hash,
    );
    entries.push(VaultAuditEntry {
        ts,
        actor: actor.to_string(),
        op: op.to_string(),
        target: target.to_string(),
        origin,
        outcome: outcome.to_string(),
        reason: clean_reason,
        prev_hash,
        entry_hash: entry_hash.clone(),
    });
    if entries.len() > ZBROWSER_VAULT_AUDIT_MAX_ENTRIES {
        let drop_n = entries.len() - ZBROWSER_VAULT_AUDIT_MAX_ENTRIES;
        entries.drain(0..drop_n);
    }
    std::fs::create_dir_all(data_dir)?;
    let mut buf = String::with_capacity(entries.len() * 192);
    for e in &entries {
        if let Ok(line) = serde_json::to_string(e) {
            buf.push_str(&line);
            buf.push('\n');
        }
    }
    write_owner_only_atomic(&path, buf.as_bytes())?;
    cache.insert(
        path,
        AuditTailState {
            last_hash: entry_hash,
            line_count: entries.len(),
            file_len: buf.len() as u64,
        },
    );
    Ok(())
}

// ─── Pure-Rust Bitwarden JSON & KeePassXC CSV Importers ──────────────────────

/// Parsed login ready to import into Zenko's encrypted vault (always defaults to `HumanOnly`).
#[derive(Debug, Clone)]
pub struct ImportedVaultLogin {
    pub url: String,
    pub username: String,
    pub password: Zeroizing<String>,
    pub label: String,
    pub totp: Option<Zeroizing<String>>,
    pub uri_match_mode: UriMatchMode,
}

/// Parses an unencrypted Bitwarden JSON export (`{ "items": [ { "type": 1, "login": ... } ] }`).
pub fn parse_bitwarden_json_export(raw_json: &str) -> Result<Vec<ImportedVaultLogin>> {
    let root: serde_json::Value = serde_json::from_str(raw_json)
        .map_err(|e| BrowserError::Tool(format!("invalid Bitwarden JSON export: {e}")))?;
    let items = root
        .get("items")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| BrowserError::Tool("Bitwarden JSON missing `items` array".into()))?;
    let mut out = Vec::new();
    for item in items {
        // Bitwarden type 1 == Login
        if item.get("type").and_then(serde_json::Value::as_u64) != Some(1) {
            continue;
        }
        let Some(login) = item.get("login").and_then(serde_json::Value::as_object) else {
            continue;
        };
        let username = login
            .get("username")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let password = login
            .get("password")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string();
        if username.is_empty() || password.is_empty() {
            continue;
        }
        let first_uri = login
            .get("uris")
            .and_then(serde_json::Value::as_array)
            .and_then(|arr| arr.first());
        let url = first_uri
            .and_then(|u| u.get("uri"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            continue;
        }
        let uri_match_mode = match first_uri.and_then(|u| u.get("match")).and_then(|v| v.as_u64()) {
            Some(1) => UriMatchMode::Host,
            Some(2) => UriMatchMode::StartsWith,
            Some(3) => UriMatchMode::Exact,
            Some(5) => UriMatchMode::Never,
            _ => UriMatchMode::BaseDomain,
        };
        let totp = login
            .get("totp")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && parse_totp_spec(s).is_ok())
            .map(|s| Zeroizing::new(s.to_string()));
        let label = item
            .get("name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        out.push(ImportedVaultLogin {
            url,
            username,
            password: Zeroizing::new(password),
            label,
            totp,
            uri_match_mode,
        });
    }
    Ok(out)
}

/// Deterministic zero-regex RFC 4180 CSV row parser for KeePassXC / Chromium / Firefox exports.
fn parse_csv_rows(raw: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        match (in_quotes, ch) {
            (true, '"') => {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            }
            (true, other) => field.push(other),
            (false, '"') => in_quotes = true,
            (false, ',') => {
                row.push(std::mem::take(&mut field));
            }
            (false, '\r') => {}
            (false, '\n') => {
                row.push(std::mem::take(&mut field));
                if row.iter().any(|c| !c.trim().is_empty()) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
            }
            (false, other) => field.push(other),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        if row.iter().any(|c| !c.trim().is_empty()) {
            rows.push(row);
        }
    }
    rows
}

/// Parses KeePassXC / Bitwarden / Chrome / Firefox CSV password exports deterministically.
pub fn parse_password_csv_export(raw_csv: &str) -> Result<Vec<ImportedVaultLogin>> {
    let rows = parse_csv_rows(raw_csv);
    let Some(header) = rows.first() else {
        return Ok(Vec::new());
    };
    let find_col = |names: &[&str]| -> Option<usize> {
        header.iter().position(|h| {
            let low = h.trim().to_ascii_lowercase();
            names.iter().any(|n| low == *n)
        })
    };
    let url_col = find_col(&["url", "login_uri", "origin", "website"]);
    let user_col = find_col(&["username", "login_username", "user", "email"]);
    let pass_col = find_col(&["password", "login_password", "pass"]);
    let title_col = find_col(&["title", "name", "label"]);
    let totp_col = find_col(&["totp", "login_totp", "otp"]);

    let (Some(uc), Some(usr_c), Some(pw_c)) = (url_col, user_col, pass_col) else {
        return Err(BrowserError::Tool(
            "CSV export must include `url`, `username`, and `password` header columns".into(),
        ));
    };
    let mut out = Vec::new();
    for r in rows.iter().skip(1) {
        let raw_url = r.get(uc).map(String::as_str).unwrap_or("").trim();
        let url = if raw_url.starts_with("https://") || raw_url.starts_with("http://") {
            raw_url.to_string()
        } else if !raw_url.is_empty() && raw_url.contains('.') {
            format!("https://{raw_url}")
        } else {
            continue;
        };
        let username = r.get(usr_c).map(String::as_str).unwrap_or("").trim().to_string();
        let password = r.get(pw_c).map(String::as_str).unwrap_or("").to_string();
        if username.is_empty() || password.is_empty() {
            continue;
        }
        let label = title_col
            .and_then(|c| r.get(c))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let totp = totp_col
            .and_then(|c| r.get(c))
            .map(|s| s.trim())
            .filter(|s| !s.is_empty() && parse_totp_spec(s).is_ok())
            .map(|s| Zeroizing::new(s.to_string()));
        out.push(ImportedVaultLogin {
            url,
            username,
            password: Zeroizing::new(password),
            label,
            totp,
            uri_match_mode: UriMatchMode::BaseDomain,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autonomous_env_handles_enforce_origin_policy_totp_and_audit_chain() {
        let dir = std::env::temp_dir().join(format!("zenko_env_test_{}", crate::new_id()));
        let vault = BrowserVault::open(dir.join("vault.enc"), dir.join("vault.key"));

        // Wildcard on Password MUST be rejected!
        assert!(
            upsert_agent_env_handle(
                &vault,
                Some(&vault),
                "BAD_PASS",
                "s3cr3t!",
                EnvSecretKind::Password,
                vec!["*".into()],
                UriMatchMode::BaseDomain,
                AgentAccessPolicy::AutonomousBlind,
                true,
                true,
                None,
                "",
            )
            .is_err()
        );

        // Domain-scoped autonomous password + TOTP + multi-site autonomous email
        upsert_agent_env_handle(
            &vault,
            Some(&vault),
            "google_pass",
            "MyGoogleS3cret#99",
            EnvSecretKind::Password,
            vec!["https://accounts.google.com".into()],
            UriMatchMode::Host,
            AgentAccessPolicy::AutonomousBlind,
            true,
            true,
            None,
            "Google account",
        )
        .expect("save google_pass");

        upsert_agent_env_handle(
            &vault,
            Some(&vault),
            "GOOGLE_TOTP",
            "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ",
            EnvSecretKind::Totp,
            vec!["https://accounts.google.com".into()],
            UriMatchMode::Host,
            AgentAccessPolicy::AutonomousBlind,
            true,
            true,
            None,
            "2FA",
        )
        .expect("save totp");

        upsert_agent_env_handle(
            &vault,
            Some(&vault),
            "HUMAN_BANK_PASS",
            "BankSecret42!",
            EnvSecretKind::Password,
            vec!["https://bank.example.com".into()],
            UriMatchMode::Host,
            AgentAccessPolicy::HumanOnly,
            true,
            true,
            None,
            "",
        )
        .expect("save human bank");

        // Manifest for AI agent hides HumanOnly handles and NEVER contains secrets!
        let manifest = list_agent_env_manifest(&vault, true);
        assert_eq!(manifest.len(), 2);
        let manifest_json = serde_json::to_string(&manifest).expect("json");
        assert!(!manifest_json.contains("MyGoogleS3cret"));
        assert!(!manifest_json.contains("GEZDGNBV"));
        assert!(!manifest_json.contains("HUMAN_BANK_PASS"));

        // Autonomous blind resolve succeeds on exact host, fails on phishing & sibling host!
        let res = resolve_env_template_for_origin(
            &dir,
            &vault,
            "{{env:GOOGLE_PASS}}",
            "https://accounts.google.com/v3/signin",
            true,
        )
        .expect("resolve on accounts.google.com");
        assert_eq!(res.value.as_str(), "MyGoogleS3cret#99");
        assert!(res.should_seal);

        // `UriMatchMode::Host` blocks `mail.google.com` even on same registrable domain!
        assert!(
            resolve_env_template_for_origin(
                &dir,
                &vault,
                "{{env:GOOGLE_PASS}}",
                "https://mail.google.com/",
                true,
            )
            .is_err()
        );
        // HumanOnly handle blocked for AI agent, allowed for human!
        assert!(
            resolve_env_template_for_origin(
                &dir,
                &vault,
                "$ZENKO_ENV_HUMAN_BANK_PASS",
                "https://bank.example.com/login",
                true,
            )
            .is_err()
        );
        assert!(
            resolve_env_template_for_origin(
                &dir,
                &vault,
                "$ZENKO_ENV_HUMAN_BANK_PASS",
                "https://bank.example.com/login",
                false,
            )
            .is_ok()
        );

        // Live TOTP resolves to 6 digits!
        let totp_res = resolve_env_template_for_origin(
            &dir,
            &vault,
            "{{env:GOOGLE_TOTP}}",
            "https://accounts.google.com/signin/challenge/totp",
            true,
        )
        .expect("resolve totp");
        assert_eq!(totp_res.value.len(), 6);
        assert!(totp_res.value.chars().all(|c| c.is_ascii_digit()));

        // Hash-chained audit log is tamper-evident & contains zero raw secrets!
        let audit = load_vault_audit_log(&dir, 50);
        assert!(audit.len() >= 4);
        assert!(verify_vault_audit_chain(&audit));
        let audit_raw = serde_json::to_string(&audit).expect("audit json");
        assert!(!audit_raw.contains("MyGoogleS3cret"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bitwarden_json_and_keepass_csv_importers_parse_cleanly() {
        let bw = r#"{
            "items": [
                {
                    "type": 1,
                    "name": "GitHub",
                    "login": {
                        "username": "aswin",
                        "password": "StrongPassword123!",
                        "totp": "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ",
                        "uris": [{"uri": "https://github.com/login", "match": 1}]
                    }
                }
            ]
        }"#;
        let parsed_bw = parse_bitwarden_json_export(bw).expect("bw");
        assert_eq!(parsed_bw.len(), 1);
        assert_eq!(parsed_bw[0].uri_match_mode, UriMatchMode::Host);
        assert!(parsed_bw[0].totp.is_some());

        let csv = "Title,Username,Password,URL,TOTP\n\"Work, Portal\",alice@co.com,\"P@ss\"\"word\",https://portal.co.com,\n";
        let parsed_csv = parse_password_csv_export(csv).expect("csv");
        assert_eq!(parsed_csv.len(), 1);
        assert_eq!(parsed_csv[0].label, "Work, Portal");
        assert_eq!(parsed_csv[0].password.as_str(), "P@ss\"word");
    }
}
