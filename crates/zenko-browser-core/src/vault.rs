//! ChaCha20-Poly1305 AEAD credential vault (`vault.enc` + `vault.key`) 100% on-disk
//! compatible with Zenko's `SecretVault`, plus the `BrowserSecretStore` trait so host
//! orchestrators (like Zenko) can pass their own `Arc<SecretVault>` directly into `BrowserManager`.

use crate::constants::{
    BROWSER_DIR_MODE_OWNER_ONLY, BROWSER_FILE_MODE_OWNER_ONLY, ZBROWSER_ARGON2_ITERATIONS,
    ZBROWSER_ARGON2_MEMORY_KIB, ZBROWSER_ARGON2_PARALLELISM, ZBROWSER_VAULT_KEYRING_ACCOUNT,
    ZBROWSER_VAULT_KEYRING_SERVICE, ZBROWSER_VAULT_SHIELD_FILENAME, ZBROWSER_VAULT_V2_FILENAME,
};
use crate::crypto::{
    Argon2Params, MlockedKey, aead_decrypt_with_aad, aead_encrypt_with_aad, argon2id_derive_32,
    harden_process_memory, hkdf_derive_item_key,
};
use crate::error::{BrowserError, Result};
use crate::keyring_store::{KeyringBackendKind, OsKeyringStore};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};
use zeroize::{Zeroize, Zeroizing};

/// Trait implemented by both standalone `BrowserVault` and Zenko's `SecretVault`.
pub trait BrowserSecretStore: Send + Sync {
    fn get_secret(&self, name: &str) -> Result<Option<Zeroizing<String>>>;
    fn set_secret(&self, name: &str, value: &str) -> Result<()>;
    fn remove_secret(&self, name: &str) -> Result<bool>;
    fn all_secret_values(&self) -> Vec<String>;
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct VaultEnvelope {
    version: u8,
    nonce_b64: String,
    ciphertext_b64: String,
}

/// Security audit snapshot of on-disk vault hygiene (`vault.enc`, `vault_shield.json`, OS keyring).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultHealthStatus {
    pub initialized: bool,
    pub permissions_hardened: bool,
    pub symlink_safe: bool,
    pub aead_verified: bool,
    pub secret_count: usize,
    #[serde(default)]
    pub key_backend: String,
    #[serde(default)]
    pub master_password_enabled: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub mlock_active: bool,
    #[serde(default)]
    pub metadata_encrypted: bool,
    #[serde(default)]
    pub auto_lock_mins: u32,
}

/// Key-protection mode persisted in `vault_shield.json` (two-tier Bitwarden/KeePassXC hierarchy).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum KeyProtectionMode {
    #[default]
    File0600,
    OsKeyring,
    MasterPassword,
}

impl KeyProtectionMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::File0600 => "file_0600",
            Self::OsKeyring => "os_keyring",
            Self::MasterPassword => "master_password",
        }
    }
}

/// Persisted two-tier Master Key shield metadata (`vault_shield.json`, `0600`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultShieldConfig {
    pub version: u8,
    pub mode: KeyProtectionMode,
    #[serde(default)]
    pub keyring_backend: String,
    #[serde(default)]
    pub keyring_account: String,
    #[serde(default)]
    pub dpapi_blob_b64: String,
    #[serde(default)]
    pub kdf_salt_b64: String,
    #[serde(default = "default_argon2_mem")]
    pub kdf_memory_kib: u32,
    #[serde(default = "default_argon2_iters")]
    pub kdf_iterations: u32,
    #[serde(default = "default_argon2_par")]
    pub kdf_parallelism: u32,
    #[serde(default)]
    pub wrapped_master_nonce_b64: String,
    #[serde(default)]
    pub wrapped_master_ct_b64: String,
    #[serde(default)]
    pub auto_lock_mins: u32,
}

fn default_argon2_mem() -> u32 {
    ZBROWSER_ARGON2_MEMORY_KIB
}
fn default_argon2_iters() -> u32 {
    ZBROWSER_ARGON2_ITERATIONS
}
fn default_argon2_par() -> u32 {
    ZBROWSER_ARGON2_PARALLELISM
}

const VAULT_SHIELD_AAD: &[u8] = b"zenko-vault-master-key-shield-v2";

/// Per-item HKDF-SHA256 + ChaCha20-Poly1305 AEAD envelope stored inside `browser_vault_v2.enc`.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct VaultV2Record {
    kind: String,
    aad_tag: String,
    nonce_b64: String,
    ciphertext_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct VaultV2File {
    version: u8,
    records: BTreeMap<String, VaultV2Record>,
}

struct UnlockedKeyCache {
    key: Option<MlockedKey>,
    last_used: Instant,
}

struct CachedVaultMap {
    file_len: u64,
    modified: Option<SystemTime>,
    map: BTreeMap<String, String>,
}

impl Drop for CachedVaultMap {
    fn drop(&mut self) {
        for v in self.map.values_mut() {
            v.zeroize();
        }
    }
}

fn ensure_owner_only_dir(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(BROWSER_DIR_MODE_OWNER_ONLY));
    }
    Ok(())
}

fn assert_not_symlink(path: &Path, label: &str) -> Result<()> {
    if let Ok(meta) = std::fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return Err(BrowserError::PolicyDenied(format!(
            "refusing symlinked {label} at `{}` (symlink attack protection)",
            path.display()
        )));
    }
    Ok(())
}

fn harden_file_mode_0600(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::symlink_metadata(path)
            && !meta.file_type().is_symlink()
            && (meta.permissions().mode() & 0o777) != BROWSER_FILE_MODE_OWNER_ONLY
        {
            let _ = std::fs::set_permissions(
                path,
                std::fs::Permissions::from_mode(BROWSER_FILE_MODE_OWNER_ONLY),
            );
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if path.exists()
            && let Some(path_str) = path.to_str()
            && let Ok(user) = std::env::var("USERNAME")
            && !user.trim().is_empty()
        {
            let grant = format!("{}:(F)", user.trim());
            let _ = std::process::Command::new("icacls")
                .args([path_str, "/inheritance:r", "/grant:r", &grant])
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    }
}

/// Standalone file-backed ChaCha20-Poly1305 encrypted secret vault (envelope v1 + v2 per-item
/// HKDF/AAD store, OS Keyring wrapping, optional Argon2id Master Password, and `mlock` RAM pinning).
pub struct BrowserVault {
    vault_path: PathBuf,
    key_path: PathBuf,
    shield_path: PathBuf,
    v2_path: PathBuf,
    write_lock: Mutex<()>,
    key_cache: Mutex<UnlockedKeyCache>,
    map_cache: Mutex<Option<CachedVaultMap>>,
}

fn keyring_account_for_dir(vault_path: &Path) -> String {
    let dir_tag = vault_path
        .parent()
        .map(|p| crate::crypto::sha256_hex(p.to_string_lossy().as_bytes()))
        .unwrap_or_else(|| "default".to_string());
    let short = &dir_tag[..dir_tag.len().min(16)];
    format!("{ZBROWSER_VAULT_KEYRING_ACCOUNT}:{short}")
}

fn secure_delete_file(path: &Path) {
    if !path.exists() {
        return;
    }
    if let Ok(meta) = std::fs::symlink_metadata(path)
        && !meta.file_type().is_symlink()
    {
        let len = (meta.len() as usize).min(65_536);
        if len > 0
            && let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(path)
        {
            let zeros = vec![0u8; len];
            let _ = f.write_all(&zeros);
            let _ = f.sync_all();
        }
        let _ = std::fs::remove_file(path);
    }
}

impl BrowserVault {
    pub fn open(vault_path: impl Into<PathBuf>, key_path: impl Into<PathBuf>) -> Self {
        let _ = harden_process_memory();
        let vault_path = vault_path.into();
        let key_path = key_path.into();
        let parent = vault_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        Self {
            shield_path: parent.join(ZBROWSER_VAULT_SHIELD_FILENAME),
            v2_path: parent.join(ZBROWSER_VAULT_V2_FILENAME),
            vault_path,
            key_path,
            write_lock: Mutex::new(()),
            key_cache: Mutex::new(UnlockedKeyCache {
                key: None,
                last_used: Instant::now(),
            }),
            map_cache: Mutex::new(None),
        }
    }

    pub fn shield_config(&self) -> Option<VaultShieldConfig> {
        if !self.shield_path.exists() {
            return None;
        }
        let _ = assert_not_symlink(&self.shield_path, "vault shield").ok()?;
        let raw = std::fs::read_to_string(&self.shield_path).ok()?;
        serde_json::from_str::<VaultShieldConfig>(&raw).ok()
    }

    fn load_cached_key(&self, auto_lock_mins: u32) -> Option<MlockedKey> {
        let mut cache = self.key_cache.lock().ok()?;
        if auto_lock_mins > 0
            && cache.key.is_some()
            && cache.last_used.elapsed() >= Duration::from_secs(u64::from(auto_lock_mins) * 60)
        {
            cache.key = None;
            return None;
        }
        if let Some(cloned) = cache.key.clone() {
            cache.last_used = Instant::now();
            return Some(cloned);
        }
        None
    }

    fn store_cached_key(&self, key: MlockedKey) {
        if let Ok(mut cache) = self.key_cache.lock() {
            cache.key = Some(key);
            cache.last_used = Instant::now();
        }
    }

    /// Immediately zeroes and unpins the in-RAM unlocked master key and decrypted map cache
    /// (effective when Master Password protection is active).
    pub fn lock(&self) {
        if let Ok(mut cache) = self.key_cache.lock() {
            cache.key = None;
        }
        if let Ok(mut mc) = self.map_cache.lock() {
            *mc = None;
        }
    }

    /// Returns `true` when Master Password protection is enabled and the vault is currently locked.
    pub fn is_locked(&self) -> bool {
        let Some(shield) = self.shield_config() else {
            return false;
        };
        if shield.mode != KeyProtectionMode::MasterPassword {
            return false;
        }
        self.load_cached_key(shield.auto_lock_mins).is_none()
    }

    fn load_key_from_disk_file(&self) -> Result<MlockedKey> {
        assert_not_symlink(&self.key_path, "vault key")?;
        harden_file_mode_0600(&self.key_path);
        let raw = Zeroizing::new(std::fs::read_to_string(&self.key_path).map_err(|e| {
            BrowserError::Vault(format!("vault key missing or unreadable: {e}"))
        })?);
        let bytes = Zeroizing::new(
            B64.decode(raw.trim())
                .map_err(|e| BrowserError::Vault(format!("corrupt vault key: {e}")))?,
        );
        MlockedKey::from_slice(&bytes)
    }

    fn load_key(&self) -> Result<MlockedKey> {
        if let Some(shield) = self.shield_config() {
            if let Some(cached) = self.load_cached_key(shield.auto_lock_mins) {
                return Ok(cached);
            }
            match shield.mode {
                KeyProtectionMode::MasterPassword => {
                    return Err(BrowserError::PolicyDenied(
                        "Zenko Vault is locked — unlock with Master Password in Settings -> Passwords & Vault".into(),
                    ));
                }
                KeyProtectionMode::OsKeyring => {
                    #[cfg(windows)]
                    if !shield.dpapi_blob_b64.is_empty() {
                        let blob = B64
                            .decode(shield.dpapi_blob_b64.trim())
                            .map_err(|e| BrowserError::Vault(format!("corrupt DPAPI blob: {e}")))?;
                        let pt = OsKeyringStore::unprotect_dpapi_blob(&blob)?;
                        let mk = MlockedKey::from_slice(&pt)?;
                        self.store_cached_key(mk.clone());
                        return Ok(mk);
                    }
                    let acc = if shield.keyring_account.is_empty() {
                        keyring_account_for_dir(&self.vault_path)
                    } else {
                        shield.keyring_account.clone()
                    };
                    if let Some((b64_key, _)) =
                        OsKeyringStore::load_secret(ZBROWSER_VAULT_KEYRING_SERVICE, &acc)?
                    {
                        let bytes = Zeroizing::new(
                            B64.decode(b64_key.trim())
                                .map_err(|e| BrowserError::Vault(format!("corrupt keyring key: {e}")))?,
                        );
                        let mk = MlockedKey::from_slice(&bytes)?;
                        self.store_cached_key(mk.clone());
                        return Ok(mk);
                    }
                    // Transparent fallback if key file still exists (e.g. headless container switch)
                    if self.key_path.exists() {
                        let mk = self.load_key_from_disk_file()?;
                        self.store_cached_key(mk.clone());
                        return Ok(mk);
                    }
                    return Err(BrowserError::Vault(
                        "OS keyring master key unavailable — ensure desktop keyring is unlocked".into(),
                    ));
                }
                KeyProtectionMode::File0600 => {}
            }
        }
        if let Some(cached) = self.load_cached_key(0) {
            return Ok(cached);
        }
        let mk = self.load_key_from_disk_file()?;
        self.store_cached_key(mk.clone());
        Ok(mk)
    }

    fn ensure_key(&self) -> Result<MlockedKey> {
        if let Ok(existing) = self.load_key() {
            return Ok(existing);
        }
        if self.shield_config().is_some_and(|s| s.mode == KeyProtectionMode::MasterPassword) {
            return Err(BrowserError::PolicyDenied(
                "Zenko Vault is locked — unlock with Master Password first".into(),
            ));
        }
        if let Some(parent) = self.key_path.parent() {
            ensure_owner_only_dir(parent)?;
        }
        assert_not_symlink(&self.key_path, "vault key")?;
        let mut raw_key = Zeroizing::new([0u8; 32]);
        rand::thread_rng().fill_bytes(&mut raw_key[..]);
        let encoded = Zeroizing::new(B64.encode(&raw_key[..]));
        write_owner_only_atomic(&self.key_path, encoded.as_bytes())?;
        let mk = MlockedKey::new(*raw_key);
        self.store_cached_key(mk.clone());
        Ok(mk)
    }

    /// Migrates the vault master key into the native OS Keyring (Freedesktop Secret Service,
    /// Linux kernel keyring, macOS Keychain, or Windows DPAPI) and securely wipes `vault.key`
    /// from disk so infostealers cannot read the key file beside `vault.enc`.
    pub fn enable_os_keyring_protection(&self) -> Result<KeyringBackendKind> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| BrowserError::Vault("vault lock poisoned".into()))?;
        let mk = self.ensure_key()?;
        let encoded = Zeroizing::new(B64.encode(mk.as_bytes()));
        let acc = keyring_account_for_dir(&self.vault_path);

        #[cfg(windows)]
        let (backend, dpapi_blob_b64) = {
            let blob = OsKeyringStore::protect_dpapi_blob(mk.as_bytes())?;
            (KeyringBackendKind::WindowsDpapi, B64.encode(&blob))
        };
        #[cfg(not(windows))]
        let (backend, dpapi_blob_b64) = {
            let b = OsKeyringStore::store_secret(ZBROWSER_VAULT_KEYRING_SERVICE, &acc, &encoded)?;
            (b, String::new())
        };

        let shield = VaultShieldConfig {
            version: 2,
            mode: KeyProtectionMode::OsKeyring,
            keyring_backend: backend.as_str().to_string(),
            keyring_account: acc,
            dpapi_blob_b64,
            kdf_salt_b64: String::new(),
            kdf_memory_kib: ZBROWSER_ARGON2_MEMORY_KIB,
            kdf_iterations: ZBROWSER_ARGON2_ITERATIONS,
            kdf_parallelism: ZBROWSER_ARGON2_PARALLELISM,
            wrapped_master_nonce_b64: String::new(),
            wrapped_master_ct_b64: String::new(),
            auto_lock_mins: 0,
        };
        let bytes = serde_json::to_vec_pretty(&shield)?;
        write_owner_only_atomic(&self.shield_path, &bytes)?;
        // Only remove disk `vault.key` once persistent OS Secret Service / Keychain / DPAPI holds it!
        if matches!(
            backend,
            KeyringBackendKind::FreedesktopSecretService
                | KeyringBackendKind::MacOsKeychain
                | KeyringBackendKind::WindowsDpapi
        ) {
            secure_delete_file(&self.key_path);
        }
        self.store_cached_key(mk);
        Ok(backend)
    }

    /// Protects the 256-bit vault Master Key with a user Master Password / PIN stretched via
    /// Bitwarden-grade **Argon2id v1.3**, removing plaintext `vault.key` from disk.
    pub fn set_master_password(
        &self,
        password: &str,
        auto_lock_mins: u32,
        params: Option<Argon2Params>,
    ) -> Result<()> {
        if password.len() < 6 {
            return Err(BrowserError::PolicyDenied(
                "Master Password must be at least 6 characters".into(),
            ));
        }
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| BrowserError::Vault("vault lock poisoned".into()))?;
        let mk = self.ensure_key()?;
        let kdf_params = params.unwrap_or_default();
        let mut salt = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut salt);
        let kek = argon2id_derive_32(password, &salt, kdf_params)?;
        let (nonce, ct) = aead_encrypt_with_aad(&kek, mk.as_bytes(), VAULT_SHIELD_AAD)?;

        let shield = VaultShieldConfig {
            version: 2,
            mode: KeyProtectionMode::MasterPassword,
            keyring_backend: "argon2id".to_string(),
            keyring_account: String::new(),
            dpapi_blob_b64: String::new(),
            kdf_salt_b64: B64.encode(salt),
            kdf_memory_kib: kdf_params.memory_kib,
            kdf_iterations: kdf_params.iterations,
            kdf_parallelism: kdf_params.parallelism,
            wrapped_master_nonce_b64: B64.encode(nonce),
            wrapped_master_ct_b64: B64.encode(ct),
            auto_lock_mins: auto_lock_mins.min(1440),
        };
        let bytes = serde_json::to_vec_pretty(&shield)?;
        write_owner_only_atomic(&self.shield_path, &bytes)?;
        let acc = keyring_account_for_dir(&self.vault_path);
        let _ = OsKeyringStore::delete_secret(ZBROWSER_VAULT_KEYRING_SERVICE, &acc);
        secure_delete_file(&self.key_path);
        self.store_cached_key(mk);
        Ok(())
    }

    /// Unlocks a Master-Password-protected vault via Argon2id v1.3, pinning the unwrapped
    /// 256-bit master key into `MlockedKey` physical RAM.
    pub fn unlock_with_password(&self, password: &str) -> Result<()> {
        let Some(shield) = self.shield_config() else {
            return Ok(());
        };
        if shield.mode != KeyProtectionMode::MasterPassword {
            let _ = self.load_key()?;
            return Ok(());
        }
        let salt = B64
            .decode(shield.kdf_salt_b64.trim())
            .map_err(|_| BrowserError::Vault("corrupt vault shield salt".into()))?;
        let nonce_vec = B64
            .decode(shield.wrapped_master_nonce_b64.trim())
            .map_err(|_| BrowserError::Vault("corrupt vault shield nonce".into()))?;
        if nonce_vec.len() != 12 {
            return Err(BrowserError::Vault("invalid vault shield nonce length".into()));
        }
        let mut nonce = [0u8; 12];
        nonce.copy_from_slice(&nonce_vec);
        let ct = B64
            .decode(shield.wrapped_master_ct_b64.trim())
            .map_err(|_| BrowserError::Vault("corrupt vault shield ciphertext".into()))?;
        let params = Argon2Params {
            memory_kib: shield.kdf_memory_kib.max(32),
            iterations: shield.kdf_iterations.max(1),
            parallelism: shield.kdf_parallelism.max(1),
        };
        let kek = argon2id_derive_32(password, &salt, params)?;
        let pt = aead_decrypt_with_aad(&kek, &nonce, &ct, VAULT_SHIELD_AAD)
            .map_err(|_| BrowserError::PolicyDenied("incorrect Master Password".into()))?;
        let mk = MlockedKey::from_slice(&pt)?;
        self.store_cached_key(mk);
        Ok(())
    }

    /// Updates the idle auto-lock timeout (in minutes, `0` = never) stored in `vault_shield.json`.
    pub fn set_auto_lock_mins(&self, mins: u32) -> Result<()> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| BrowserError::Vault("vault lock poisoned".into()))?;
        let Some(mut shield) = self.shield_config() else {
            return Ok(());
        };
        shield.auto_lock_mins = mins.min(1440);
        let bytes = serde_json::to_vec_pretty(&shield)?;
        write_owner_only_atomic(&self.shield_path, &bytes)
    }

    /// Removes Master Password protection (verifying `current_password` first) and restores
    /// automatic OS Keyring or `0600` file key wrapping for unattended autonomous operation.
    pub fn disable_master_password(&self, current_password: &str) -> Result<KeyringBackendKind> {
        self.unlock_with_password(current_password)?;
        if let Ok(backend) = self.enable_os_keyring_protection() {
            return Ok(backend);
        }
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| BrowserError::Vault("vault lock poisoned".into()))?;
        let mk = self.load_key()?;
        let encoded = Zeroizing::new(B64.encode(mk.as_bytes()));
        write_owner_only_atomic(&self.key_path, encoded.as_bytes())?;
        secure_delete_file(&self.shield_path);
        Ok(KeyringBackendKind::File0600Fallback)
    }

    // ─── Per-Item HKDF-SHA256 + AAD Encrypted Vault v2 (`browser_vault_v2.enc`) ──

    fn load_v2_file(&self) -> Result<VaultV2File> {
        assert_not_symlink(&self.v2_path, "vault v2 file")?;
        if !self.v2_path.exists() {
            return Ok(VaultV2File {
                version: 2,
                records: BTreeMap::new(),
            });
        }
        harden_file_mode_0600(&self.v2_path);
        let raw = std::fs::read_to_string(&self.v2_path)?;
        serde_json::from_str::<VaultV2File>(&raw)
            .map_err(|e| BrowserError::Vault(format!("corrupt vault v2 file: {e}")))
    }

    fn save_v2_file(&self, file: &VaultV2File) -> Result<()> {
        if let Some(parent) = self.v2_path.parent() {
            ensure_owner_only_dir(parent)?;
        }
        assert_not_symlink(&self.v2_path, "vault v2 file")?;
        let bytes = serde_json::to_vec_pretty(file)?;
        write_owner_only_atomic(&self.v2_path, &bytes)
    }

    /// Encrypts a structured item inside `browser_vault_v2.enc` using a unique per-item
    /// HKDF-SHA256 subkey and ChaCha20-Poly1305 AAD bound to `(item_id, kind, aad_tag)`.
    pub fn set_v2_item(
        &self,
        item_id: &str,
        kind: &str,
        aad_tag: &str,
        plaintext: &[u8],
    ) -> Result<()> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| BrowserError::Vault("vault lock poisoned".into()))?;
        let mk = self.ensure_key()?;
        let subkey = hkdf_derive_item_key(mk.as_bytes(), item_id, kind);
        let aad = format!("{item_id}|{kind}|{aad_tag}");
        let (nonce, ct) = aead_encrypt_with_aad(&subkey, plaintext, aad.as_bytes())?;
        let mut file = self.load_v2_file()?;
        file.version = 2;
        file.records.insert(
            item_id.to_string(),
            VaultV2Record {
                kind: kind.to_string(),
                aad_tag: aad_tag.to_string(),
                nonce_b64: B64.encode(nonce),
                ciphertext_b64: B64.encode(ct),
            },
        );
        self.save_v2_file(&file)
    }

    /// Decrypts a single per-item HKDF/AAD record from `browser_vault_v2.enc`.
    pub fn get_v2_item(&self, item_id: &str, expected_kind: &str) -> Result<Option<Zeroizing<Vec<u8>>>> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| BrowserError::Vault("vault lock poisoned".into()))?;
        let file = self.load_v2_file()?;
        let Some(rec) = file.records.get(item_id) else {
            return Ok(None);
        };
        if rec.kind != expected_kind {
            return Err(BrowserError::Vault("vault v2 item kind mismatch".into()));
        }
        let mk = self.load_key()?;
        let subkey = hkdf_derive_item_key(mk.as_bytes(), item_id, &rec.kind);
        let nonce_vec = B64
            .decode(&rec.nonce_b64)
            .map_err(|_| BrowserError::Vault("invalid v2 nonce".into()))?;
        if nonce_vec.len() != 12 {
            return Err(BrowserError::Vault("invalid v2 nonce length".into()));
        }
        let mut nonce = [0u8; 12];
        nonce.copy_from_slice(&nonce_vec);
        let ct = B64
            .decode(&rec.ciphertext_b64)
            .map_err(|_| BrowserError::Vault("invalid v2 ciphertext".into()))?;
        let aad = format!("{item_id}|{}|{}", rec.kind, rec.aad_tag);
        let pt = aead_decrypt_with_aad(&subkey, &nonce, &ct, aad.as_bytes())?;
        Ok(Some(pt))
    }

    /// Lists and decrypts all per-item HKDF/AAD records of `kind` from `browser_vault_v2.enc`.
    pub fn list_v2_items(&self, kind: &str) -> Result<Vec<(String, Zeroizing<Vec<u8>>)>> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| BrowserError::Vault("vault lock poisoned".into()))?;
        let file = self.load_v2_file()?;
        if file.records.is_empty() {
            return Ok(Vec::new());
        }
        let mk = self.load_key()?;
        let mut out = Vec::new();
        for (item_id, rec) in &file.records {
            if rec.kind != kind {
                continue;
            }
            let subkey = hkdf_derive_item_key(mk.as_bytes(), item_id, &rec.kind);
            let Ok(nonce_vec) = B64.decode(&rec.nonce_b64) else {
                continue;
            };
            if nonce_vec.len() != 12 {
                continue;
            }
            let mut nonce = [0u8; 12];
            nonce.copy_from_slice(&nonce_vec);
            let Ok(ct) = B64.decode(&rec.ciphertext_b64) else {
                continue;
            };
            let aad = format!("{item_id}|{}|{}", rec.kind, rec.aad_tag);
            if let Ok(pt) = aead_decrypt_with_aad(&subkey, &nonce, &ct, aad.as_bytes()) {
                out.push((item_id.clone(), pt));
            }
        }
        Ok(out)
    }

    pub fn remove_v2_item(&self, item_id: &str) -> Result<bool> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| BrowserError::Vault("vault lock poisoned".into()))?;
        let mut file = self.load_v2_file()?;
        let removed = file.records.remove(item_id).is_some();
        if removed {
            self.save_v2_file(&file)?;
        }
        Ok(removed)
    }

    fn file_stamp(&self) -> Option<(u64, Option<SystemTime>)> {
        let meta = std::fs::metadata(&self.vault_path).ok()?;
        Some((meta.len(), meta.modified().ok()))
    }

    fn load_map_uncached(&self) -> Result<BTreeMap<String, String>> {
        assert_not_symlink(&self.vault_path, "vault file")?;
        match self.vault_path.exists() {
            false => Ok(BTreeMap::new()),
            true => {
                harden_file_mode_0600(&self.vault_path);
                let key = self.load_key()?;
                let raw = std::fs::read_to_string(&self.vault_path)?;
                let env: VaultEnvelope = serde_json::from_str(&raw)
                    .map_err(|e| BrowserError::Vault(format!("corrupt vault file: {e}")))?;
                match env.version {
                    1 => {}
                    v => {
                        return Err(BrowserError::Vault(format!(
                            "unsupported vault envelope version: {v}"
                        )));
                    }
                }
                let nonce_bytes = B64
                    .decode(&env.nonce_b64)
                    .map_err(|e| BrowserError::Vault(format!("invalid nonce: {e}")))?;
                match nonce_bytes.len() {
                    12 => {}
                    _ => return Err(BrowserError::Vault("invalid nonce length".into())),
                }
                let ciphertext = B64
                    .decode(&env.ciphertext_b64)
                    .map_err(|e| BrowserError::Vault(format!("invalid ciphertext: {e}")))?;
                let cipher = ChaCha20Poly1305::new(Key::from_slice(key.as_bytes()));
                let plaintext = Zeroizing::new(
                    cipher
                        .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())
                        .map_err(|_| BrowserError::Vault("vault decryption failed".into()))?,
                );
                let parsed: BTreeMap<String, String> = serde_json::from_slice(&plaintext)
                    .map_err(|e| BrowserError::Vault(format!("invalid vault payload: {e}")))?;
                if let Some((file_len, modified)) = self.file_stamp()
                    && let Ok(mut mc) = self.map_cache.lock()
                {
                    *mc = Some(CachedVaultMap {
                        file_len,
                        modified,
                        map: parsed.clone(),
                    });
                }
                Ok(parsed)
            }
        }
    }

    fn load_map(&self) -> Result<BTreeMap<String, String>> {
        if self.is_locked() {
            if let Ok(mut mc) = self.map_cache.lock() {
                *mc = None;
            }
            return Err(BrowserError::PolicyDenied(
                "Zenko Vault is locked — unlock with Master Password in Settings -> Passwords & Vault".into(),
            ));
        }
        if let Some((file_len, modified)) = self.file_stamp()
            && let Ok(mc) = self.map_cache.lock()
            && let Some(ref cached) = *mc
            && cached.file_len == file_len
            && cached.modified == modified
        {
            return Ok(cached.map.clone());
        }
        self.load_map_uncached()
    }

    fn save_map(&self, map: &BTreeMap<String, String>) -> Result<()> {
        if let Some(parent) = self.vault_path.parent() {
            ensure_owner_only_dir(parent)?;
        }
        assert_not_symlink(&self.vault_path, "vault file")?;
        let key = self.ensure_key()?;
        let plaintext = Zeroizing::new(serde_json::to_vec(map)?);
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let cipher = ChaCha20Poly1305::new(Key::from_slice(key.as_bytes()));
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_ref())
            .map_err(|_| BrowserError::Vault("vault encryption failed".into()))?;
        let env = VaultEnvelope {
            version: 1,
            nonce_b64: B64.encode(nonce_bytes),
            ciphertext_b64: B64.encode(ciphertext),
        };
        let encoded = serde_json::to_vec_pretty(&env)?;
        write_owner_only_atomic(&self.vault_path, &encoded)?;
        if let Some((file_len, modified)) = self.file_stamp()
            && let Ok(mut mc) = self.map_cache.lock()
        {
            *mc = Some(CachedVaultMap {
                file_len,
                modified,
                map: map.clone(),
            });
        }
        Ok(())
    }

    pub fn set(&self, name: &str, value: &str) -> Result<()> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| BrowserError::Vault("vault lock poisoned".into()))?;
        let mut map = self.load_map()?;
        map.insert(name.to_string(), value.to_string());
        let res = self.save_map(&map);
        for v in map.values_mut() {
            v.zeroize();
        }
        res
    }

    pub fn get(&self, name: &str) -> Result<Option<Zeroizing<String>>> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| BrowserError::Vault("vault lock poisoned".into()))?;
        let mut map = self.load_map()?;
        let out = map.remove(name).map(Zeroizing::new);
        for v in map.values_mut() {
            v.zeroize();
        }
        Ok(out)
    }

    pub fn remove(&self, name: &str) -> Result<bool> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| BrowserError::Vault("vault lock poisoned".into()))?;
        let mut map = self.load_map()?;
        let removed = map.remove(name).is_some();
        let res = match removed {
            true => self.save_map(&map).map(|_| true),
            false => Ok(false),
        };
        for v in map.values_mut() {
            v.zeroize();
        }
        res
    }

    /// Runs a live integrity & permission audit on `vault.key`, `vault_shield.json`, `vault.enc`,
    /// and `browser_vault_v2.enc` without returning any secrets.
    pub fn health_check(&self) -> VaultHealthStatus {
        let symlink_safe = assert_not_symlink(&self.key_path, "vault key").is_ok()
            && assert_not_symlink(&self.vault_path, "vault file").is_ok()
            && assert_not_symlink(&self.shield_path, "vault shield").is_ok()
            && assert_not_symlink(&self.v2_path, "vault v2 file").is_ok();
        let shield = self.shield_config();
        let initialized = (self.vault_path.exists() || self.v2_path.exists())
            && (self.key_path.exists() || shield.is_some());
        let master_password_enabled = shield
            .as_ref()
            .is_some_and(|s| s.mode == KeyProtectionMode::MasterPassword);
        let auto_lock_mins = shield.as_ref().map(|s| s.auto_lock_mins).unwrap_or(0);
        let locked = self.is_locked();
        let key_backend = match shield.as_ref() {
            Some(s) if s.mode == KeyProtectionMode::MasterPassword => "argon2id".to_string(),
            Some(s) if !s.keyring_backend.is_empty() => s.keyring_backend.clone(),
            _ => "file_0600".to_string(),
        };
        let mlock_active = self
            .key_cache
            .lock()
            .ok()
            .and_then(|c| c.key.as_ref().map(|k| k.is_mlocked()))
            .unwrap_or(false);
        let metadata_encrypted = self.v2_path.exists();

        #[cfg(unix)]
        let permissions_hardened = {
            use std::os::unix::fs::PermissionsExt;
            let check = |p: &Path| {
                !p.exists()
                    || std::fs::symlink_metadata(p)
                        .map(|m| !m.file_type().is_symlink() && (m.permissions().mode() & 0o077) == 0)
                        .unwrap_or(false)
            };
            check(&self.key_path)
                && check(&self.vault_path)
                && check(&self.shield_path)
                && check(&self.v2_path)
        };
        #[cfg(not(unix))]
        let permissions_hardened = true;

        let (aead_verified, secret_count) = match (initialized, locked, self.write_lock.lock()) {
            (false, _, _) => (true, 0),
            (true, true, _) => (true, 0),
            (true, false, Ok(_guard)) => {
                let v1_res = self.load_map_uncached();
                let v2_count = self
                    .load_v2_file()
                    .map(|f| f.records.len())
                    .unwrap_or(0);
                match v1_res {
                    Ok(mut map) => {
                        let count = map.len() + v2_count;
                        for v in map.values_mut() {
                            v.zeroize();
                        }
                        (true, count)
                    }
                    Err(_) => (false, 0),
                }
            }
            (true, false, Err(_)) => (false, 0),
        };
        VaultHealthStatus {
            initialized,
            permissions_hardened,
            symlink_safe,
            aead_verified,
            secret_count,
            key_backend,
            master_password_enabled,
            locked,
            mlock_active,
            metadata_encrypted,
            auto_lock_mins,
        }
    }

    pub fn all_values(&self) -> Vec<String> {
        let Ok(_guard) = self.write_lock.lock() else {
            return Vec::new();
        };
        self.load_map()
            .map(|map| {
                map.into_iter()
                    .filter(|(k, v)| {
                        v.len() >= 6
                            && k != "zbrowser_env_index_v1"
                            && !k.starts_with("zbrowser_login_guard:")
                    })
                    .map(|(_, v)| v)
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl BrowserSecretStore for BrowserVault {
    fn get_secret(&self, name: &str) -> Result<Option<Zeroizing<String>>> {
        self.get(name)
    }

    fn set_secret(&self, name: &str, value: &str) -> Result<()> {
        self.set(name, value)
    }

    fn remove_secret(&self, name: &str) -> Result<bool> {
        self.remove(name)
    }

    fn all_secret_values(&self) -> Vec<String> {
        self.all_values()
    }
}

/// Replaces `target` with `tmp` atomically across Unix (`rename(2)`) and Windows
/// (`MoveFileExW` with `MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH`).
fn replace_file_atomic(tmp: &Path, target: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
        const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn MoveFileExW(
                lp_existing_file_name: *const u16,
                lp_new_file_name: *const u16,
                dw_flags: u32,
            ) -> i32;
        }
        let mut src: Vec<u16> = tmp.as_os_str().encode_wide().collect();
        src.push(0);
        let mut dst: Vec<u16> = target.as_os_str().encode_wide().collect();
        dst.push(0);
        // SAFETY: `src` and `dst` are valid NUL-terminated UTF-16 paths pointing to live buffers.
        let ok = unsafe {
            MoveFileExW(
                src.as_ptr(),
                dst.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok != 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(tmp, target)
    }
}

/// Atomically writes `bytes` into a unique sibling temp file created directly with owner-only
/// permissions and symlink protection (preventing world-readable TOCTOU or symlink hijack),
/// then replaces `target`.
pub fn write_owner_only_atomic(target: &Path, bytes: &[u8]) -> Result<()> {
    assert_not_symlink(target, "target file")?;
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("vault");
    let tmp = parent.join(format!(".{file_name}.{}.tmp", crate::new_id()));

    let write_res = (|| -> Result<()> {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(BROWSER_FILE_MODE_OWNER_ONLY);
        }
        let mut file = opts.open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }

    if let Err(err) = replace_file_atomic(&tmp, target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err.into());
    }
    #[cfg(windows)]
    harden_file_mode_0600(target);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_vault_roundtrips_chacha20_poly1305_envelope() {
        let dir = std::env::temp_dir().join(format!("zenko_bvault_test_{}", crate::new_id()));
        let vault = BrowserVault::open(dir.join("vault.enc"), dir.join("vault.key"));
        vault.set("zbrowser_login:test", "super-secret-pw").expect("set");
        let got = vault.get("zbrowser_login:test").expect("get");
        assert_eq!(got.as_deref().map(String::as_str), Some("super-secret-pw"));
        let health = vault.health_check();
        assert!(health.initialized && health.permissions_hardened && health.symlink_safe && health.aead_verified);
        assert_eq!(health.secret_count, 1);
        assert!(vault.remove("zbrowser_login:test").expect("remove"));
        assert!(vault.get("zbrowser_login:test").expect("get after remove").is_none());

        // Test Argon2id Master Password lock/unlock + per-item HKDF/AAD v2 store
        vault
            .set_v2_item("env_1", "agent_env", "https://github.com", b"ghp_secret_123456")
            .expect("v2 set");
        let fast_params = Argon2Params {
            memory_kib: 64,
            iterations: 1,
            parallelism: 1,
        };
        vault
            .set_master_password("correct-horse-battery", 15, Some(fast_params))
            .expect("set master pw");
        assert!(!dir.join("vault.key").exists(), "plaintext vault.key must be wiped");
        vault.lock();
        assert!(vault.is_locked());
        assert!(vault.get_v2_item("env_1", "agent_env").is_err());
        assert!(vault.unlock_with_password("wrong-password").is_err());
        vault
            .unlock_with_password("correct-horse-battery")
            .expect("unlock");
        assert!(!vault.is_locked());
        let dec = vault
            .get_v2_item("env_1", "agent_env")
            .expect("v2 get")
            .expect("present");
        assert_eq!(dec.as_slice(), b"ghp_secret_123456");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
