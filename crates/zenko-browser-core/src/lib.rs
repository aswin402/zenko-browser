//! `zenko-browser-core` — Zero-agent-dependency core constants, declarative registries,
//! types, configuration, deterministic secret redaction, and ChaCha20-Poly1305 `BrowserVault`
//! shared by standalone `zenko-browser`, `zenko-webkit`, `zenko-browser` (engine), and Zenko.

pub mod adblock;
pub mod agent_env;
pub mod bookmarks;
pub mod config;
pub mod constants;
pub mod crypto;
pub mod custom_studio;
pub mod error;
pub mod history;
pub mod home_widgets;
pub mod keyring_store;
pub mod local_cdn;
pub mod privacy;
pub mod redact;
pub mod registry;
pub mod security;
pub mod system_health;
pub mod time_tracker;
pub mod types;
pub mod vault;
pub mod web_studio;
pub mod workspaces;

pub use adblock::*;
pub use agent_env::*;
pub use bookmarks::*;
pub use config::*;
pub use constants::*;
pub use crypto::*;
pub use custom_studio::*;
pub use error::{BrowserError, Result};
pub use history::{
    current_utc_rfc3339, format_unix_secs_rfc3339, record_history_visit_with_timestamp,
    sanitize_history_url,
};
pub use home_widgets::*;
pub use keyring_store::*;
pub use local_cdn::*;
pub use privacy::*;
pub use redact::{sanitize_untrusted_markup, scrub_json, scrub_secrets};
pub use registry::*;
pub use security::*;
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
