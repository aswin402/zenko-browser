//! ChaCha20-Poly1305 AEAD credential vault (`vault.enc` + `vault.key`) 100% on-disk
//! compatible with Zenko's `SecretVault`, plus the `BrowserSecretStore` trait so host
//! orchestrators (like Zenko) can pass their own `Arc<SecretVault>` directly into `BrowserManager`.

use crate::constants::{BROWSER_DIR_MODE_OWNER_ONLY, BROWSER_FILE_MODE_OWNER_ONLY};
use crate::error::{BrowserError, Result};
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

/// Security audit snapshot of on-disk vault hygiene (`vault.enc` + `vault.key`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultHealthStatus {
    pub initialized: bool,
    pub permissions_hardened: bool,
    pub symlink_safe: bool,
    pub aead_verified: bool,
    pub secret_count: usize,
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
}

/// Standalone file-backed ChaCha20-Poly1305 encrypted secret vault (envelope v1).
pub struct BrowserVault {
    vault_path: PathBuf,
    key_path: PathBuf,
    write_lock: Mutex<()>,
}

impl BrowserVault {
    pub fn open(vault_path: impl Into<PathBuf>, key_path: impl Into<PathBuf>) -> Self {
        Self {
            vault_path: vault_path.into(),
            key_path: key_path.into(),
            write_lock: Mutex::new(()),
        }
    }

    fn load_key(&self) -> Result<Zeroizing<[u8; 32]>> {
        assert_not_symlink(&self.key_path, "vault key")?;
        harden_file_mode_0600(&self.key_path);
        let raw = Zeroizing::new(std::fs::read_to_string(&self.key_path).map_err(|e| {
            BrowserError::Vault(format!("vault key missing or unreadable: {e}"))
        })?);
        let bytes = Zeroizing::new(
            B64.decode(raw.trim())
                .map_err(|e| BrowserError::Vault(format!("corrupt vault key: {e}")))?,
        );
        match bytes.len() {
            32 => {
                let mut key = Zeroizing::new([0u8; 32]);
                key.copy_from_slice(&bytes);
                Ok(key)
            }
            _ => Err(BrowserError::Vault("invalid vault key length".into())),
        }
    }

    fn ensure_key(&self) -> Result<Zeroizing<[u8; 32]>> {
        match self.key_path.exists() {
            true => self.load_key(),
            false => {
                if let Some(parent) = self.key_path.parent() {
                    ensure_owner_only_dir(parent)?;
                }
                assert_not_symlink(&self.key_path, "vault key")?;
                let mut key = Zeroizing::new([0u8; 32]);
                rand::thread_rng().fill_bytes(&mut key[..]);
                let encoded = Zeroizing::new(B64.encode(&key[..]));
                write_owner_only_atomic(&self.key_path, encoded.as_bytes())?;
                Ok(key)
            }
        }
    }

    fn load_map(&self) -> Result<BTreeMap<String, String>> {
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
                let cipher = ChaCha20Poly1305::new(Key::from_slice(&key[..]));
                let plaintext = Zeroizing::new(
                    cipher
                        .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())
                        .map_err(|_| BrowserError::Vault("vault decryption failed".into()))?,
                );
                serde_json::from_slice(&plaintext)
                    .map_err(|e| BrowserError::Vault(format!("invalid vault payload: {e}")))
            }
        }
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
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&key[..]));
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_ref())
            .map_err(|_| BrowserError::Vault("vault encryption failed".into()))?;
        let env = VaultEnvelope {
            version: 1,
            nonce_b64: B64.encode(nonce_bytes),
            ciphertext_b64: B64.encode(ciphertext),
        };
        let encoded = serde_json::to_vec_pretty(&env)?;
        write_owner_only_atomic(&self.vault_path, &encoded)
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

    /// Runs a live integrity & permission audit on `vault.key` and `vault.enc` without returning secrets.
    pub fn health_check(&self) -> VaultHealthStatus {
        let symlink_safe = assert_not_symlink(&self.key_path, "vault key").is_ok()
            && assert_not_symlink(&self.vault_path, "vault file").is_ok();
        let initialized = self.vault_path.exists() && self.key_path.exists();
        #[cfg(unix)]
        let permissions_hardened = {
            use std::os::unix::fs::PermissionsExt;
            let check = |p: &Path| {
                !p.exists()
                    || std::fs::symlink_metadata(p)
                        .map(|m| !m.file_type().is_symlink() && (m.permissions().mode() & 0o077) == 0)
                        .unwrap_or(false)
            };
            check(&self.key_path) && check(&self.vault_path)
        };
        #[cfg(not(unix))]
        let permissions_hardened = true;

        let (aead_verified, secret_count) = match (initialized, self.write_lock.lock()) {
            (false, _) => (true, 0),
            (true, Ok(_guard)) => match self.load_map() {
                Ok(mut map) => {
                    let count = map.len();
                    for v in map.values_mut() {
                        v.zeroize();
                    }
                    (true, count)
                }
                Err(_) => (false, 0),
            },
            (true, Err(_)) => (false, 0),
        };
        VaultHealthStatus {
            initialized,
            permissions_hardened,
            symlink_safe,
            aead_verified,
            secret_count,
        }
    }

    pub fn all_values(&self) -> Vec<String> {
        let Ok(_guard) = self.write_lock.lock() else {
            return Vec::new();
        };
        self.load_map()
            .map(|map| map.into_values().filter(|v| v.len() >= 6).collect())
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

/// Atomically writes `bytes` into a unique sibling temp file created directly with `0o600`
/// permissions and symlink protection (preventing world-readable TOCTOU or symlink hijack),
/// then renames into `target`.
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

    if let Err(err) = std::fs::rename(&tmp, target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err.into());
    }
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
        let _ = std::fs::remove_dir_all(&dir);
    }
}
