//! `zenko-browser-core` — Zero-agent-dependency core constants, declarative registries,
//! types, configuration, deterministic secret redaction, and ChaCha20-Poly1305 `BrowserVault`
//! shared by standalone `zenko-browser`, `zenko-webkit`, `zenko-browser` (engine), and Zenko.

pub mod a11y_audit;
pub mod adblock;
pub mod agent_env;
pub mod bookmarks;
pub mod canvas_tools;
pub mod config;
pub mod constants;
pub mod crypto;
pub mod custom_studio;
pub mod error;
pub mod history;
pub mod home_widgets;
pub mod json_studio;
pub mod keyring_store;
pub mod local_cdn;
pub mod privacy;
pub mod redact;
pub mod registry;
pub mod security;
pub mod seo_pro;
pub mod system_health;
pub mod time_tracker;
pub mod types;
pub mod vault;
pub mod web_studio;
pub mod workspaces;

pub use a11y_audit::*;
pub use adblock::*;
pub use agent_env::*;
pub use bookmarks::*;
pub use canvas_tools::*;
pub use config::*;
pub use constants::*;
pub use crypto::*;
pub use custom_studio::*;
pub use error::{BrowserError, Result};
pub use history::{
    build_history_graph_payload, clear_all_history, current_utc_rfc3339, delete_history_domain,
    delete_history_url, extract_search_query_from_url, format_unix_secs_rfc3339,
    load_history_entries, record_history_visit_with_referrer, record_history_visit_with_timestamp,
    sanitize_history_url,
};
pub use home_widgets::*;
pub use json_studio::*;
pub use keyring_store::*;
pub use local_cdn::*;
pub use privacy::*;
pub use redact::{sanitize_untrusted_markup, scrub_json, scrub_secrets};
pub use registry::*;
pub use security::*;
pub use seo_pro::*;
pub use system_health::*;
pub use time_tracker::*;
pub use types::*;
pub use vault::{
    BrowserSecretStore, BrowserVault, KeyProtectionMode, VaultHealthStatus, VaultShieldConfig,
    write_owner_only_atomic,
};
pub use web_studio::*;
pub use workspaces::*;

/// Generates a time-sortable lowercase ULID string.
pub fn new_id() -> String {
    ulid::Ulid::new().to_string()
}
