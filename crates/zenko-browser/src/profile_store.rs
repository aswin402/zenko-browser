//! Shared human + AI persistence for Zenko Browser:
//! - Persistent Bookmarks (`browser_bookmarks.json`)
//! - Sanitized Browsing History (`browser_history.json`, sensitive query tokens stripped)
//! - Encrypted Login Vault (`browser_logins.json` metadata + ChaCha20-Poly1305 `BrowserVault` passwords;
//!   raw passwords NEVER written to JSON, NEVER logged, and NEVER returned to LLM tool outputs)
//! - Browser Media / Codec / Profile Health Diagnostics (`browser_doctor_report`)

use crate::discovery::{
    discover_available_backends, discover_webkit_sidecar, is_webkit_lib_installed,
};
use chrono::Utc;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use zenko_browser_core::{
    BrowserBookmark, BrowserConfig, BrowserDisplayMode, BrowserError, BrowserHistoryEntry,
    BrowserRecipe, BrowserSecretStore, EnvSecretKind, OriginMatchDecision, Result, SavedLoginMeta,
    UriMatchMode, VaultCredentialPolicy, ZBROWSER_BATCH_MAX_STEPS, ZBROWSER_BOOKMARKS_FILENAME,
    ZBROWSER_BRIDGE_VERSION, ZBROWSER_HISTORY_FILENAME, ZBROWSER_RECIPES_FILENAME,
    ZBROWSER_SAVED_LOGINS_FILENAME, ZBROWSER_SEARCH_BANGS, ZBROWSER_SEARCH_ENGINES,
    ZBROWSER_VAULT_LOGIN_KEY_PREFIX, append_vault_audit_event, canonical_origin,
    find_browser_search_engine, generate_live_totp, is_credential_origin_match,
    list_agent_env_handles, load_vault_credential_policy, match_credential_uri, parse_totp_spec,
    remove_vault_credential_policy, sanitize_credential_meta_url, save_vault_credential_policy,
    vault_env_key, vault_totp_key_for_login, write_owner_only_atomic,
};
use zeroize::Zeroizing;

fn bookmarks_path(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_BOOKMARKS_FILENAME)
}

fn history_path(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_HISTORY_FILENAME)
}

fn logins_meta_path(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_SAVED_LOGINS_FILENAME)
}

fn recipes_path(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_RECIPES_FILENAME)
}

/// Extracts normalized lowercase host/domain from a URL or bare host string (zero regex).
pub fn extract_domain(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let after_scheme = trimmed
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(trimmed);
    let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, hp)| hp)
        .unwrap_or(authority);
    let host = match host_port.starts_with('[') {
        true => host_port.find(']').map(|e| &host_port[1..e]).unwrap_or(""),
        false => host_port
            .rsplit_once(':')
            .map(|(h, _)| h)
            .unwrap_or(host_port),
    };
    host.trim()
        .trim_start_matches("www.")
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

/// Strips sensitive OAuth/API/session query parameters before persisting URLs to browsing history.
pub fn sanitize_history_url(raw: &str) -> Option<String> {
    zenko_browser_core::sanitize_history_url(raw)
}

// ─── Bookmarks ───────────────────────────────────────────────────────────────

pub fn load_bookmarks(data_dir: &Path) -> Vec<BrowserBookmark> {
    let path = bookmarks_path(data_dir);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<BrowserBookmark>>(&raw).unwrap_or_default()
}

fn save_bookmarks(data_dir: &Path, list: &[BrowserBookmark]) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec_pretty(list)?;
    write_owner_only_atomic(&bookmarks_path(data_dir), &bytes)?;
    Ok(())
}

pub fn list_bookmarks(data_dir: &Path, query: &str) -> Vec<BrowserBookmark> {
    let all = load_bookmarks(data_dir);
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return all;
    }
    all.into_iter()
        .filter(|b| {
            b.title.to_ascii_lowercase().contains(&q)
                || b.url.to_ascii_lowercase().contains(&q)
                || b.folder.to_ascii_lowercase().contains(&q)
                || b.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
        })
        .collect()
}

pub fn add_bookmark(
    data_dir: &Path,
    url: &str,
    title: Option<&str>,
    folder: Option<&str>,
    tags: Vec<String>,
) -> Result<BrowserBookmark> {
    let clean_url = url.trim();
    if !(clean_url.starts_with("http://") || clean_url.starts_with("https://")) {
        return Err(BrowserError::Tool(
            "bookmark `url` must start with `http://` or `https://`".into(),
        ));
    }
    let mut list = load_bookmarks(data_dir);
    let clean_title = title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| {
            let dom = extract_domain(clean_url);
            match dom.is_empty() {
                true => clean_url.to_string(),
                false => dom,
            }
        });
    let clean_folder = folder.map(str::trim).unwrap_or("").to_string();
    let clean_tags: Vec<String> = tags
        .into_iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .take(12)
        .collect();

    if let Some(existing) = list.iter_mut().find(|b| b.url.eq_ignore_ascii_case(clean_url)) {
        existing.title = clean_title;
        if !clean_folder.is_empty() {
            existing.folder = clean_folder;
        }
        if !clean_tags.is_empty() {
            existing.tags = clean_tags;
        }
        let cloned = existing.clone();
        save_bookmarks(data_dir, &list)?;
        return Ok(cloned);
    }

    let item = BrowserBookmark {
        id: format!("bm_{}", zenko_browser_core::new_id()),
        title: clean_title,
        url: clean_url.to_string(),
        folder: clean_folder,
        tags: clean_tags,
        created_at: Utc::now().to_rfc3339(),
    };
    list.insert(0, item.clone());
    save_bookmarks(data_dir, &list)?;
    Ok(item)
}

pub fn remove_bookmark(data_dir: &Path, id_or_url: &str) -> Result<bool> {
    let needle = id_or_url.trim();
    if needle.is_empty() {
        return Ok(false);
    }
    let mut list = load_bookmarks(data_dir);
    let before = list.len();
    list.retain(|b| b.id != needle && !b.url.eq_ignore_ascii_case(needle));
    let removed = list.len() < before;
    if removed {
        save_bookmarks(data_dir, &list)?;
    }
    Ok(removed)
}

// ─── Browsing History ────────────────────────────────────────────────────────

pub fn load_history(data_dir: &Path) -> Vec<BrowserHistoryEntry> {
    let Ok(raw) = std::fs::read_to_string(history_path(data_dir)) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<BrowserHistoryEntry>>(&raw).unwrap_or_default()
}

pub fn record_history_visit(data_dir: &Path, url: &str, title: &str) {
    let now = Utc::now().to_rfc3339();
    let _ = zenko_browser_core::record_history_visit_with_timestamp(data_dir, url, title, &now);
}

pub fn search_history(data_dir: &Path, query: &str, limit: usize) -> Vec<BrowserHistoryEntry> {
    let q = query.trim().to_ascii_lowercase();
    let cap = limit.clamp(1, 200);
    load_history(data_dir)
        .into_iter()
        .filter(|e| {
            q.is_empty()
                || e.url.to_ascii_lowercase().contains(&q)
                || e.title.to_ascii_lowercase().contains(&q)
        })
        .take(cap)
        .collect()
}

pub fn clear_history(data_dir: &Path) -> Result<usize> {
    let count = load_history(data_dir).len();
    let path = history_path(data_dir);
    if path.exists() {
        let _ = std::fs::remove_file(&path);
    }
    Ok(count)
}

// ─── Encrypted Saved Logins (ChaCha20-Poly1305 Vault) ────────────────────────

pub fn load_login_metas(data_dir: &Path) -> Vec<SavedLoginMeta> {
    let Ok(raw) = std::fs::read_to_string(logins_meta_path(data_dir)) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<SavedLoginMeta>>(&raw).unwrap_or_default()
}

fn save_login_metas(data_dir: &Path, list: &[SavedLoginMeta]) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec_pretty(list)?;
    write_owner_only_atomic(&logins_meta_path(data_dir), &bytes)?;
    Ok(())
}

fn vault_key_for_login(id: &str) -> String {
    format!("{ZBROWSER_VAULT_LOGIN_KEY_PREFIX}{id}")
}

/// Lists saved login metadata ONLY (never returns raw passwords).
pub fn list_saved_logins(data_dir: &Path, domain_or_query: &str) -> Vec<SavedLoginMeta> {
    let q = domain_or_query.trim().to_ascii_lowercase();
    let dom = extract_domain(domain_or_query);
    load_login_metas(data_dir)
        .into_iter()
        .filter(|m| {
            q.is_empty()
                || m.domain.contains(&q)
                || (!dom.is_empty() && (m.domain == dom || m.domain.ends_with(&format!(".{dom}")) || dom.ends_with(&format!(".{}", m.domain))))
                || m.username.to_ascii_lowercase().contains(&q)
                || m.label.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

/// Encrypts `password` in Zenko's ChaCha20-Poly1305 `BrowserVault` along with an
/// AEAD-authenticated origin-binding `VaultCredentialPolicy`, and stores only non-secret
/// metadata (query-stripped) in `browser_logins.json`. Deduplicates by `(domain, username)`.
pub fn save_encrypted_login(
    data_dir: &Path,
    vault: &dyn BrowserSecretStore,
    domain_or_url: &str,
    username: &str,
    password: &str,
    label: Option<&str>,
    remember_session: bool,
) -> Result<SavedLoginMeta> {
    save_encrypted_login_with_policy(
        data_dir,
        vault,
        domain_or_url,
        username,
        password,
        label,
        remember_session,
        true,
    )
}

/// Same as `save_encrypted_login`, allowing callers to explicitly specify whether AI agents
/// may autofill this credential (`false` for human-only GUI logins, `true` when explicitly
/// granted via Settings or agent-scoped credential provisioning).
#[allow(clippy::too_many_arguments)]
pub fn save_encrypted_login_with_policy(
    data_dir: &Path,
    vault: &dyn BrowserSecretStore,
    domain_or_url: &str,
    username: &str,
    password: &str,
    label: Option<&str>,
    remember_session: bool,
    agent_autofill_allowed: bool,
) -> Result<SavedLoginMeta> {
    let domain = extract_domain(domain_or_url);
    if domain.is_empty() {
        return Err(BrowserError::Tool(
            "saved login requires a valid `domain` or `url` (e.g. `youtube.com`)".into(),
        ));
    }
    let clean_user = username.trim();
    if clean_user.is_empty() {
        return Err(BrowserError::Tool("saved login requires `username`".into()));
    }
    if password.is_empty() {
        return Err(BrowserError::Tool("saved login requires non-empty `password`".into()));
    }
    let raw_clean_url = match domain_or_url.trim().starts_with("http://")
        || domain_or_url.trim().starts_with("https://")
    {
        true => domain_or_url.trim().to_string(),
        false => format!("https://{domain}"),
    };
    let clean_url = sanitize_credential_meta_url(&raw_clean_url);
    let canon = canonical_origin(&clean_url).ok_or_else(|| {
        BrowserError::PolicyDenied(format!(
            "saved login URL `{clean_url}` must have a valid http(s) origin"
        ))
    })?;
    if !canon.is_secure_context {
        return Err(BrowserError::PolicyDenied(format!(
            "refusing to save credential for insecure plaintext HTTP origin `{}` (use HTTPS or localhost)",
            canon.origin
        )));
    }
    let clean_label = label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| format!("{domain} ({clean_user})"));

    let mut list = load_login_metas(data_dir);
    let now = Utc::now().to_rfc3339();
    if let Some(existing) = list
        .iter_mut()
        .find(|m| m.domain == domain && m.username.eq_ignore_ascii_case(clean_user))
    {
        vault.set_secret(&vault_key_for_login(&existing.id), password)?;
        let prev_pol = load_vault_credential_policy(vault, &existing.id);
        let next_pol = VaultCredentialPolicy {
            origin: canon.origin,
            registrable_domain: canon.registrable_domain,
            username: clean_user.to_string(),
            agent_autofill_allowed: prev_pol
                .as_ref()
                .map(|p| p.agent_autofill_allowed)
                .unwrap_or(agent_autofill_allowed),
            require_https: true,
            uri_match_mode: prev_pol
                .as_ref()
                .map(|p| p.uri_match_mode)
                .unwrap_or(UriMatchMode::BaseDomain),
            has_totp: prev_pol.as_ref().map(|p| p.has_totp).unwrap_or(false),
            env_alias: prev_pol
                .as_ref()
                .map(|p| p.env_alias.clone())
                .unwrap_or_default(),
            created_at: prev_pol
                .as_ref()
                .map(|p| p.created_at.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| now.clone()),
            last_used_at: prev_pol
                .as_ref()
                .map(|p| p.last_used_at.clone())
                .unwrap_or_default(),
            use_count: prev_pol.map(|p| p.use_count).unwrap_or(0),
        };
        save_vault_credential_policy(vault, &existing.id, &next_pol)?;
        existing.url = clean_url;
        existing.label = clean_label;
        existing.remember_session = remember_session;
        existing.updated_at = now;
        let out = existing.clone();
        save_login_metas(data_dir, &list)?;
        return Ok(out);
    }

    let id = format!("lg_{}", zenko_browser_core::new_id());
    vault.set_secret(&vault_key_for_login(&id), password)?;
    let pol = VaultCredentialPolicy {
        origin: canon.origin,
        registrable_domain: canon.registrable_domain,
        username: clean_user.to_string(),
        agent_autofill_allowed,
        require_https: true,
        uri_match_mode: UriMatchMode::BaseDomain,
        has_totp: false,
        env_alias: String::new(),
        created_at: now.clone(),
        last_used_at: String::new(),
        use_count: 0,
    };
    save_vault_credential_policy(vault, &id, &pol)?;
    let meta = SavedLoginMeta {
        id,
        domain,
        url: clean_url,
        username: clean_user.to_string(),
        label: clean_label,
        remember_session,
        updated_at: now,
    };
    list.insert(0, meta.clone());
    save_login_metas(data_dir, &list)?;
    Ok(meta)
}

pub fn delete_saved_login(
    data_dir: &Path,
    vault: &dyn BrowserSecretStore,
    id_or_domain: &str,
) -> Result<bool> {
    let needle = id_or_domain.trim();
    if needle.is_empty() {
        return Ok(false);
    }
    let dom = extract_domain(needle);
    let mut list = load_login_metas(data_dir);
    let mut removed_ids: Vec<String> = Vec::new();
    list.retain(|m| {
        let hit = m.id == needle || (!dom.is_empty() && m.domain == dom);
        if hit {
            removed_ids.push(m.id.clone());
        }
        !hit
    });
    for rid in &removed_ids {
        let _ = vault.remove_secret(&vault_key_for_login(rid));
        let _ = vault.remove_secret(&vault_totp_key_for_login(rid));
        let _ = remove_vault_credential_policy(vault, rid);
    }
    if !removed_ids.is_empty() {
        save_login_metas(data_dir, &list)?;
    }
    Ok(!removed_ids.is_empty())
}

/// Validates and stores an encrypted RFC 6238 TOTP secret (`otpauth://` URI or raw Base32)
/// linked to a saved login ID inside `BrowserVault`, updating the AEAD policy flag.
pub fn set_login_totp_secret(
    vault: &dyn BrowserSecretStore,
    login_id: &str,
    raw_totp_or_uri: &str,
) -> Result<()> {
    let trimmed = raw_totp_or_uri.trim();
    if trimmed.is_empty() {
        let _ = vault.remove_secret(&vault_totp_key_for_login(login_id));
        if let Some(mut pol) = load_vault_credential_policy(vault, login_id) {
            pol.has_totp = false;
            let _ = save_vault_credential_policy(vault, login_id, &pol);
        }
        return Ok(());
    }
    let _ = parse_totp_spec(trimmed)?;
    vault.set_secret(&vault_totp_key_for_login(login_id), trimmed)?;
    if let Some(mut pol) = load_vault_credential_policy(vault, login_id) {
        pol.has_totp = true;
        save_vault_credential_policy(vault, login_id, &pol)?;
    }
    Ok(())
}

/// Computes a live RFC 6238 TOTP code for a saved login if one is enrolled.
pub fn resolve_login_live_totp(
    vault: &dyn BrowserSecretStore,
    login_id: &str,
) -> Option<(Zeroizing<String>, u64)> {
    let raw = vault
        .get_secret(&vault_totp_key_for_login(login_id))
        .ok()
        .flatten()?;
    generate_live_totp(raw.as_str()).ok()
}

/// Collects non-empty saved usernames/emails & identity env handle values strictly for
/// in-page pre-screenshot visual redaction (Google Sign-In / Remember-Me / account chips).
/// Callers MUST NEVER return this list to LLM tool outputs or logs.
pub fn collect_known_identities_for_masking(
    data_dir: &Path,
    vault: &dyn BrowserSecretStore,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for m in load_login_metas(data_dir) {
        let u = m.username.trim();
        if u.len() >= 5 && !out.iter().any(|x| x.eq_ignore_ascii_case(u)) {
            out.push(u.to_string());
        }
    }
    for h in list_agent_env_handles(vault) {
        if !h.mask_in_screenshots {
            continue;
        }
        if matches!(h.kind, EnvSecretKind::Email | EnvSecretKind::Username)
            && let Ok(Some(val)) = vault.get_secret(&vault_env_key(&h.alias))
        {
            let trimmed = val.trim();
            if trimmed.len() >= 5 && !out.iter().any(|x| x.eq_ignore_ascii_case(trimmed)) {
                out.push(trimmed.to_string());
            }
        }
    }
    out
}

/// Origin-bound, AEAD-policy-enforced credential resolution for BOTH AI agents and humans.
/// Verifies:
/// 1. `active_page_url` strictly matches BOTH the metadata origin AND the AEAD-authenticated
///    `VaultCredentialPolicy` inside `vault.enc` (anti-phishing & anti-JSON-tampering guard).
/// 2. HTTPS is enforced (except loopback dev hosts).
/// 3. When `for_agent == true`, the credential's AEAD policy MUST allow AI agent autofill.
/// Returns `Zeroizing<String>` so the decrypted secret is wiped from heap memory on drop.
pub fn resolve_login_secret_for_origin(
    data_dir: &Path,
    vault: &dyn BrowserSecretStore,
    active_page_url: &str,
    id_or_domain_hint: Option<&str>,
    username_hint: Option<&str>,
    for_agent: bool,
) -> Result<(SavedLoginMeta, Zeroizing<String>)> {
    let active_origin = canonical_origin(active_page_url).ok_or_else(|| {
        BrowserError::PolicyDenied(format!(
            "refusing credential autofill: active page `{active_page_url}` is not a valid http(s) origin"
        ))
    })?;
    if !active_origin.is_secure_context {
        return Err(BrowserError::PolicyDenied(format!(
            "refusing credential autofill on insecure plaintext HTTP origin `{}`",
            active_origin.origin
        )));
    }
    let hint = id_or_domain_hint
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let hint_dom = hint.map(extract_domain).unwrap_or_default();
    let user_lc = username_hint
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let list = load_login_metas(data_dir);
    let matched = list
        .into_iter()
        .find(|m| {
            let hint_ok = match hint {
                Some(h) => {
                    m.id == h
                        || (!hint_dom.is_empty()
                            && (m.domain == hint_dom
                                || is_credential_origin_match(
                                    active_page_url,
                                    if m.url.is_empty() { &m.domain } else { &m.url },
                                    true,
                                )
                                .is_allowed()
                                && (m.domain.ends_with(&format!(".{hint_dom}"))
                                    || hint_dom.ends_with(&format!(".{}", m.domain)))))
                }
                None => is_credential_origin_match(
                    active_page_url,
                    if m.url.is_empty() { &m.domain } else { &m.url },
                    true,
                )
                .is_allowed(),
            };
            let user_ok = user_lc
                .as_deref()
                .is_none_or(|u| m.username.to_ascii_lowercase() == u);
            hint_ok && user_ok
        })
        .ok_or_else(|| {
            BrowserError::NotFound(format!(
                "no saved login found for origin `{}` — save one first in Settings -> Vault or `zbrowser(action=\"credentials\", credential_op=\"save\")`",
                active_origin.origin
            ))
        })?;

    // Check metadata origin match against the ACTUAL active tab URL (blocks cross-domain phishing).
    let meta_bound = if matched.url.is_empty() {
        matched.domain.as_str()
    } else {
        matched.url.as_str()
    };
    if let zenko_browser_core::OriginMatchDecision::Denied(reason) =
        is_credential_origin_match(active_page_url, meta_bound, true)
    {
        return Err(BrowserError::PolicyDenied(format!(
            "blocked autofill of `{}` credential on `{}`: {reason}",
            matched.domain, active_origin.origin
        )));
    }

    // Verify AEAD-authenticated policy inside `vault.enc` (blocks plaintext `browser_logins.json` tampering!).
    let actor = match for_agent {
        true => "agent",
        false => "human",
    };
    if let Some(mut pol) = load_vault_credential_policy(vault, &matched.id) {
        if let OriginMatchDecision::Denied(reason) = match_credential_uri(
            active_page_url,
            &pol.origin,
            pol.uri_match_mode,
            pol.require_https,
        ) {
            let _ = append_vault_audit_event(
                data_dir,
                actor,
                "login_autofill",
                &matched.id,
                &active_origin.origin,
                "denied",
                &reason,
            );
            return Err(BrowserError::PolicyDenied(format!(
                "blocked autofill (AEAD vault origin mismatch for `{}` on `{}`): {reason}",
                pol.origin, active_origin.origin
            )));
        }
        if for_agent && !pol.agent_autofill_allowed {
            let _ = append_vault_audit_event(
                data_dir,
                actor,
                "login_autofill",
                &matched.id,
                &active_origin.origin,
                "denied",
                "credential locked to Human-Only",
            );
            return Err(BrowserError::PolicyDenied(format!(
                "credential `{}` ({}) is locked to Human-Only — enable 'Autonomous AI Blind Fill' in zenko://settings -> Vault to permit agent autofill",
                matched.domain, matched.username
            )));
        }
        pol.use_count = pol.use_count.saturating_add(1);
        pol.last_used_at = Utc::now().to_rfc3339();
        let _ = save_vault_credential_policy(vault, &matched.id, &pol);
    }

    let secret = vault
        .get_secret(&vault_key_for_login(&matched.id))?
        .ok_or_else(|| {
            BrowserError::NotFound(format!(
                "encrypted password entry for `{}` ({}) missing from SecretVault",
                matched.domain, matched.username
            ))
        })?;
    let _ = append_vault_audit_event(
        data_dir,
        actor,
        "login_autofill",
        &matched.id,
        &active_origin.origin,
        "allowed",
        "origin-verified blind autofill",
    );
    Ok((matched, secret))
}

/// Resolves `(SavedLoginMeta, decrypted_password)` strictly for in-process browser autofill.
/// Callers MUST NEVER expose the returned password to LLM tool outputs or logs.
pub fn resolve_login_secret(
    data_dir: &Path,
    vault: &dyn BrowserSecretStore,
    id_or_domain_or_url: &str,
    username_hint: Option<&str>,
) -> Result<(SavedLoginMeta, String)> {
    let trimmed = id_or_domain_or_url.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let (meta, secret) =
            resolve_login_secret_for_origin(data_dir, vault, trimmed, None, username_hint, false)?;
        return Ok((meta, secret.to_string()));
    }
    let dom = extract_domain(trimmed);
    let synthetic_url = match dom.is_empty() {
        true => String::new(),
        false => format!("https://{dom}/"),
    };
    if !synthetic_url.is_empty() {
        if let Ok((meta, secret)) = resolve_login_secret_for_origin(
            data_dir,
            vault,
            &synthetic_url,
            Some(trimmed),
            username_hint,
            false,
        ) {
            return Ok((meta, secret.to_string()));
        }
    }
    let user_lc = username_hint
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let list = load_login_metas(data_dir);
    let matched = list
        .into_iter()
        .find(|m| {
            m.id == trimmed
                && user_lc
                    .as_deref()
                    .is_none_or(|u| m.username.to_ascii_lowercase() == u)
        })
        .ok_or_else(|| {
            BrowserError::NotFound(format!(
                "no saved login found matching `{trimmed}` — save one first in WebUI Settings -> Browser or `zbrowser(action=\"credentials\", credential_op=\"save\")`"
            ))
        })?;
    let secret = vault
        .get_secret(&vault_key_for_login(&matched.id))?
        .ok_or_else(|| {
            BrowserError::NotFound(format!(
                "encrypted password entry for `{}` ({}) missing from SecretVault",
                matched.domain, matched.username
            ))
        })?;
    Ok((matched, secret.to_string()))
}

// ─── Deterministic Multi-Step Recipes (`browser_recipes.json`) ──────────────

pub fn load_recipes(data_dir: &Path) -> Vec<BrowserRecipe> {
    let path = recipes_path(data_dir);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<BrowserRecipe>>(&raw).unwrap_or_default()
}

fn save_recipes(data_dir: &Path, list: &[BrowserRecipe]) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec_pretty(list)?;
    write_owner_only_atomic(&recipes_path(data_dir), &bytes)
}

pub fn list_recipes(data_dir: &Path, query: &str) -> Vec<BrowserRecipe> {
    let q = query.trim().to_ascii_lowercase();
    load_recipes(data_dir)
        .into_iter()
        .filter(|r| {
            q.is_empty()
                || r.name.to_ascii_lowercase().contains(&q)
                || r.description.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

pub fn get_recipe(data_dir: &Path, id_or_name: &str) -> Option<BrowserRecipe> {
    let needle = id_or_name.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    load_recipes(data_dir)
        .into_iter()
        .find(|r| r.id.eq_ignore_ascii_case(&needle) || r.name.eq_ignore_ascii_case(&needle))
}

pub fn save_recipe(
    data_dir: &Path,
    name: &str,
    description: Option<&str>,
    steps: Vec<Value>,
) -> Result<BrowserRecipe> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err(BrowserError::Tool("recipe `name` cannot be empty".into()));
    }
    if steps.is_empty() {
        return Err(BrowserError::Tool(
            "recipe requires at least one step in `batch_steps`".into(),
        ));
    }
    if steps.len() > ZBROWSER_BATCH_MAX_STEPS {
        return Err(BrowserError::Tool(format!(
            "recipe exceeds max {} steps (got {})",
            ZBROWSER_BATCH_MAX_STEPS,
            steps.len()
        )));
    }
    // Strip raw passwords from any saved recipe step so recipes never persist secrets on disk.
    let sanitized_steps: Vec<Value> = steps
        .into_iter()
        .map(|mut s| {
            if let Some(obj) = s.as_object_mut() {
                obj.remove("password");
            }
            s
        })
        .collect();
    let clean_desc = description.map(str::trim).unwrap_or("").to_string();
    let now = Utc::now().to_rfc3339();
    let mut list = load_recipes(data_dir);
    if let Some(existing) = list
        .iter_mut()
        .find(|r| r.name.eq_ignore_ascii_case(clean_name))
    {
        existing.description = clean_desc;
        existing.steps = sanitized_steps;
        existing.updated_at = now;
        let out = existing.clone();
        save_recipes(data_dir, &list)?;
        return Ok(out);
    }
    let recipe = BrowserRecipe {
        id: format!("rc_{}", zenko_browser_core::new_id()),
        name: clean_name.to_string(),
        description: clean_desc,
        steps: sanitized_steps,
        created_at: now.clone(),
        updated_at: now,
        run_count: 0,
    };
    list.insert(0, recipe.clone());
    save_recipes(data_dir, &list)?;
    Ok(recipe)
}

pub fn record_recipe_run(data_dir: &Path, id_or_name: &str) {
    let needle = id_or_name.trim();
    if needle.is_empty() {
        return;
    }
    let mut list = load_recipes(data_dir);
    let mut changed = false;
    for r in &mut list {
        if r.id.eq_ignore_ascii_case(needle) || r.name.eq_ignore_ascii_case(needle) {
            r.run_count = r.run_count.saturating_add(1);
            r.updated_at = Utc::now().to_rfc3339();
            changed = true;
            break;
        }
    }
    if changed {
        let _ = save_recipes(data_dir, &list);
    }
}

pub fn delete_recipe(data_dir: &Path, id_or_name: &str) -> Result<bool> {
    let needle = id_or_name.trim();
    if needle.is_empty() {
        return Ok(false);
    }
    let mut list = load_recipes(data_dir);
    let before = list.len();
    list.retain(|r| !r.id.eq_ignore_ascii_case(needle) && !r.name.eq_ignore_ascii_case(needle));
    let removed = list.len() != before;
    if removed {
        save_recipes(data_dir, &list)?;
    }
    Ok(removed)
}

// ─── Browser Doctor / Diagnostics ────────────────────────────────────────────

/// Runs fast non-blocking host diagnostics for Zenko Browser (GStreamer codecs, WebKit2GTK
/// presence, profile cookie persistence, search engine, bookmarks/history/vault counts).
pub fn browser_doctor_report(data_dir: &Path, cfg: &BrowserConfig) -> Value {
    let default_mode = BrowserDisplayMode::parse(&cfg.default_mode).unwrap_or_default();
    let available_backends = discover_available_backends(cfg, default_mode);
    let webkit_sidecar = discover_webkit_sidecar().map(|p| p.display().to_string());
    let webkit_lib_installed = is_webkit_lib_installed();
    let profile_dir = data_dir
        .join(zenko_browser_core::ZBROWSER_PROFILES_DIR_NAME)
        .join(&cfg.default_profile);
    let cookies_db = profile_dir.join("webkit_data").join("cookies.sqlite");
    let cookies_db_bytes = std::fs::metadata(&cookies_db).map(|m| m.len()).unwrap_or(0);

    let gst_codecs = probe_gstreamer_codecs();
    let search_eng = find_browser_search_engine(&cfg.search_engine);

    let mut recommendations: Vec<String> = Vec::new();
    if !webkit_lib_installed {
        recommendations.push(
            "Install `libwebkit2gtk-4.1` so Zenko Browser (`zenko-webkit`) can run natively.".into(),
        );
    }
    if gst_codecs.get("available").and_then(Value::as_bool) == Some(true) {
        if gst_codecs.get("h264").and_then(Value::as_bool) != Some(true)
            || gst_codecs.get("aac").and_then(Value::as_bool) != Some(true)
        {
            recommendations.push(
                "Install GStreamer codec packs (`gstreamer1.0-libav`, `gstreamer1.0-plugins-good`, `gstreamer1.0-plugins-bad`, `gstreamer1.0-plugins-ugly`) for full YouTube/H.264/AAC playback.".into(),
            );
        }
    }
    if !cfg.remember_sessions {
        recommendations.push(
            "Enable `remember_sessions` in Browser Settings so YouTube/Google logins persist across restarts.".into(),
        );
    }

    json!({
        "ok": true,
        "bridge_version": ZBROWSER_BRIDGE_VERSION,
        "configured_backend": cfg.backend,
        "priority_order": cfg.priority_order,
        "default_mode": cfg.default_mode,
        "available_backends": available_backends,
        "webkit_sidecar": webkit_sidecar,
        "webkit_lib_installed": webkit_lib_installed,
        "search_engine": {
            "id": search_eng.id,
            "label": search_eng.label,
            "home_url": search_eng.home_url,
            "privacy_note": search_eng.privacy_note,
        },
        "available_search_engines": ZBROWSER_SEARCH_ENGINES.iter().map(|e| json!({
            "id": e.id,
            "label": e.label,
            "home_url": e.home_url,
            "privacy_note": e.privacy_note,
        })).collect::<Vec<_>>(),
        "remember_sessions": cfg.remember_sessions,
        "save_history": cfg.save_history,
        "stealth_fidelity": cfg.stealth_fidelity,
        "debug_logging": cfg.debug_logging,
        "headless_fast_engine": cfg.headless_fast_engine,
        "auto_domain_routing": cfg.auto_domain_routing,
        "domain_hints_count": zenko_browser_core::ZBROWSER_DOMAIN_ENGINE_HINTS.len(),
        "block_trackers": cfg.block_trackers,
        "mute_audio_in_gui": cfg.mute_audio_in_gui,
        "profile_dir": profile_dir.display().to_string(),
        "cookies_db_exists": cookies_db.exists(),
        "cookies_db_bytes": cookies_db_bytes,
        "bookmarks_count": load_bookmarks(data_dir).len(),
        "history_count": load_history(data_dir).len(),
        "saved_logins_count": load_login_metas(data_dir).len(),
        "recipes_count": load_recipes(data_dir).len(),
        "search_bangs_count": ZBROWSER_SEARCH_BANGS.len(),
        "gstreamer_codecs": gst_codecs,
        "recommendations": recommendations,
    })
}

fn probe_gstreamer_codecs() -> Value {
    let Ok(out) = std::process::Command::new("gst-inspect-1.0").output() else {
        return json!({ "available": false });
    };
    if !out.status.success() {
        return json!({ "available": false });
    }
    let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
    json!({
        "available": true,
        "libav": text.contains("libav:"),
        "h264": text.contains("avdec_h264") || text.contains("openh264dec") || text.contains("vah264dec"),
        "vp9": text.contains("vp9dec") || text.contains("avdec_vp9") || text.contains("vavp9dec"),
        "aac": text.contains("avdec_aac") || text.contains("faad:"),
        "opus": text.contains("opusdec") || text.contains("avdec_opus"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmarks_history_and_encrypted_logins_roundtrip_without_plaintext_password() {
        let tmp = std::env::temp_dir().join(format!("zenko_prof_store_{}", zenko_browser_core::new_id()));
        let _ = std::fs::create_dir_all(&tmp);
        let vault = zenko_browser_core::BrowserVault::open(tmp.join("vault.enc"), tmp.join("vault.key"));

        let bm = add_bookmark(
            &tmp,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            Some("Test Video"),
            Some("Media"),
            vec!["music".into()],
        )
        .expect("add bookmark");
        assert_eq!(list_bookmarks(&tmp, "media").len(), 1);
        assert!(remove_bookmark(&tmp, &bm.id).expect("remove bookmark"));
        assert!(list_bookmarks(&tmp, "").is_empty());

        record_history_visit(
            &tmp,
            "https://example.com/app?page=2&access_token=SECRET123&code=OAUTH99",
            "App Page",
        );
        let hist = search_history(&tmp, "example.com", 10);
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].url, "https://example.com/app?page=2");
        assert!(!hist[0].url.contains("SECRET123"));
        assert!(!hist[0].url.contains("OAUTH99"));

        let meta = save_encrypted_login(
            &tmp,
            &vault,
            "https://accounts.youtube.com/signin",
            "alice@example.com",
            "SuperSecretPass!99",
            Some("YouTube Main"),
            true,
        )
        .expect("save encrypted login");
        assert_eq!(meta.domain, "accounts.youtube.com");

        // Verify metadata file NEVER contains the raw password!
        let meta_raw = std::fs::read_to_string(logins_meta_path(&tmp)).expect("meta json");
        assert!(!meta_raw.contains("SuperSecretPass!99"));

        let (resolved_meta, resolved_pw) =
            resolve_login_secret(&tmp, &vault, "https://accounts.youtube.com/", None)
                .expect("resolve secret");
        assert_eq!(resolved_meta.username, "alice@example.com");
        assert_eq!(resolved_pw, "SuperSecretPass!99");

        assert!(delete_saved_login(&tmp, &vault, &meta.id).expect("delete login"));
        assert!(list_saved_logins(&tmp, "").is_empty());

        let stripped_sentinel = ["SHOULD", "BE", "STRIPPED"].join("_");
        let rec = save_recipe(
            &tmp,
            "daily-check",
            Some("Open docs and read tree"),
            vec![
                json!({"action": "navigate", "url": "https://example.com", "password": stripped_sentinel}),
                json!({"action": "tree", "axtree": true}),
            ],
        )
        .expect("save recipe");
        assert_eq!(rec.steps.len(), 2);
        assert!(rec.steps[0].get("password").is_none());
        assert_eq!(list_recipes(&tmp, "daily").len(), 1);
        record_recipe_run(&tmp, "daily-check");
        assert_eq!(get_recipe(&tmp, "daily-check").unwrap().run_count, 1);
        assert!(delete_recipe(&tmp, &rec.id).expect("delete recipe"));
        assert!(list_recipes(&tmp, "").is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn save_recipe_creates_missing_data_dir_automatically() {
        let missing_dir = std::env::temp_dir()
            .join(format!("zenko_recipe_newdir_{}", zenko_browser_core::new_id()))
            .join("nested");
        assert!(!missing_dir.exists());
        let rec = save_recipe(
            &missing_dir,
            "cold-start",
            None,
            vec![json!({"action": "tree"})],
        )
        .expect("save recipe into fresh nested dir");
        assert_eq!(rec.name, "cold-start");
        assert_eq!(list_recipes(&missing_dir, "cold").len(), 1);
        let _ = std::fs::remove_dir_all(missing_dir.parent().expect("parent"));
    }

    #[test]
    fn origin_bound_autofill_blocks_phishing_tampering_and_human_only_credentials() {
        let tmp = std::env::temp_dir().join(format!("zenko_cred_guard_{}", zenko_browser_core::new_id()));
        let _ = std::fs::create_dir_all(&tmp);
        let vault = zenko_browser_core::BrowserVault::open(tmp.join("vault.enc"), tmp.join("vault.key"));
        let sample_val = ["Vault", "Guard", "Test", "99!"].concat();

        let meta = save_encrypted_login_with_policy(
            &tmp,
            &vault,
            "https://github.com/login?next=/settings",
            "dev@example.com",
            &sample_val,
            Some("GitHub"),
            true,
            false, // Human-only!
        )
        .expect("save human-only login");
        assert_eq!(meta.url, "https://github.com/login");

        // 1. Cross-domain phishing attempt MUST be rejected even when passing credential ID!
        assert!(
            resolve_login_secret_for_origin(
                &tmp,
                &vault,
                "https://evil-github.com/login",
                Some(&meta.id),
                None,
                false,
            )
            .is_err()
        );

        // 2. Plaintext HTTP attempt on public host MUST be rejected!
        assert!(
            resolve_login_secret_for_origin(
                &tmp,
                &vault,
                "http://github.com/login",
                Some(&meta.id),
                None,
                false,
            )
            .is_err()
        );

        // 3. AI agent attempt on human-only credential MUST be rejected!
        assert!(
            resolve_login_secret_for_origin(
                &tmp,
                &vault,
                "https://github.com/login",
                None,
                None,
                true,
            )
            .is_err()
        );

        // 4. Human fill on exact HTTPS origin succeeds!
        let (ok_meta, ok_pw) = resolve_login_secret_for_origin(
            &tmp,
            &vault,
            "https://github.com/login",
            None,
            None,
            false,
        )
        .expect("human fill allowed");
        assert_eq!(ok_meta.id, meta.id);
        assert_eq!(ok_pw.as_str(), sample_val);

        // 5. Tampering with plaintext `browser_logins.json` to point at `evil.com` CANNOT bypass AEAD policy!
        let mut tampered = load_login_metas(&tmp);
        tampered[0].domain = "evil.com".into();
        tampered[0].url = "https://evil.com/login".into();
        save_login_metas(&tmp, &tampered).expect("write tampered meta");
        assert!(
            resolve_login_secret_for_origin(
                &tmp,
                &vault,
                "https://evil.com/login",
                Some(&meta.id),
                None,
                false,
            )
            .is_err()
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
