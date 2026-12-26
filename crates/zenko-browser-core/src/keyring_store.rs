//! Zero-external-dependency cross-platform OS Keyring wrapping for Zenko Vault:
//! - Linux: dynamic `libsecret-1.so.0` (`dlopen` -> Freedesktop Secret Service / GNOME Keyring /
//!   KWallet / KeePassXC Secret Service), with fallback to Linux kernel session/user keyring
//!   (`SYS_add_key` / `SYS_request_key` / `SYS_keyctl`).
//! - macOS: native macOS Keychain via `security`.
//! - Windows: native Win32 DPAPI (`CryptProtectData` / `CryptUnprotectData` in `crypt32.dll`).
//! - Fallback: owner-only `0600` file (or Argon2id-wrapped shield) when running in headless CI/containers.

use crate::constants::ZBROWSER_VAULT_DISABLE_KEYRING_ENV;
use crate::error::{BrowserError, Result};
use zeroize::Zeroizing;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyringBackendKind {
    FreedesktopSecretService,
    LinuxKernelKeyring,
    MacOsKeychain,
    WindowsDpapi,
    File0600Fallback,
}

impl KeyringBackendKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FreedesktopSecretService => "freedesktop_secret_service",
            Self::LinuxKernelKeyring => "linux_kernel_keyring",
            Self::MacOsKeychain => "macos_keychain",
            Self::WindowsDpapi => "windows_dpapi",
            Self::File0600Fallback => "file_0600",
        }
    }
}

fn keyring_disabled_by_env() -> bool {
    std::env::var(ZBROWSER_VAULT_DISABLE_KEYRING_ENV)
        .map(|v| {
            let t = v.trim();
            t == "1" || t.eq_ignore_ascii_case("true")
        })
        .unwrap_or(false)
}

/// Cross-platform OS keyring interface for storing/loading the Vault Master Wrapping Key
/// without leaving a plaintext key file beside `vault.enc`.
pub struct OsKeyringStore;

impl OsKeyringStore {
    pub fn probe_backend() -> KeyringBackendKind {
        if keyring_disabled_by_env() {
            return KeyringBackendKind::File0600Fallback;
        }
        #[cfg(target_os = "linux")]
        {
            if linux_secret_service::is_available() {
                return KeyringBackendKind::FreedesktopSecretService;
            }
            if linux_kernel_keyring::is_available() {
                return KeyringBackendKind::LinuxKernelKeyring;
            }
            KeyringBackendKind::File0600Fallback
        }
        #[cfg(target_os = "macos")]
        {
            KeyringBackendKind::MacOsKeychain
        }
        #[cfg(target_os = "windows")]
        {
            KeyringBackendKind::WindowsDpapi
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            KeyringBackendKind::File0600Fallback
        }
    }

    pub fn store_secret(service: &str, account: &str, secret: &str) -> Result<KeyringBackendKind> {
        if keyring_disabled_by_env() {
            return Err(BrowserError::Vault("OS keyring disabled by env".into()));
        }
        #[cfg(target_os = "linux")]
        {
            if linux_secret_service::store(service, account, secret).is_ok() {
                return Ok(KeyringBackendKind::FreedesktopSecretService);
            }
            if linux_kernel_keyring::store(service, account, secret).is_ok() {
                return Ok(KeyringBackendKind::LinuxKernelKeyring);
            }
            Err(BrowserError::Vault("no Linux OS keyring available".into()))
        }
        #[cfg(target_os = "macos")]
        {
            macos_keychain::store(service, account, secret)?;
            Ok(KeyringBackendKind::MacOsKeychain)
        }
        #[cfg(target_os = "windows")]
        {
            let _ = (service, account, secret);
            Err(BrowserError::Vault(
                "Windows DPAPI wraps blobs via protect_dpapi_blob".into(),
            ))
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            let _ = (service, account, secret);
            Err(BrowserError::Vault("unsupported OS keyring platform".into()))
        }
    }

    pub fn load_secret(
        service: &str,
        account: &str,
    ) -> Result<Option<(Zeroizing<String>, KeyringBackendKind)>> {
        if keyring_disabled_by_env() {
            return Ok(None);
        }
        #[cfg(target_os = "linux")]
        {
            if let Ok(Some(val)) = linux_secret_service::load(service, account) {
                return Ok(Some((val, KeyringBackendKind::FreedesktopSecretService)));
            }
            if let Ok(Some(val)) = linux_kernel_keyring::load(service, account) {
                return Ok(Some((val, KeyringBackendKind::LinuxKernelKeyring)));
            }
            Ok(None)
        }
        #[cfg(target_os = "macos")]
        {
            match macos_keychain::load(service, account)? {
                Some(val) => Ok(Some((val, KeyringBackendKind::MacOsKeychain))),
                None => Ok(None),
            }
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            let _ = (service, account);
            Ok(None)
        }
    }

    pub fn delete_secret(service: &str, account: &str) -> bool {
        if keyring_disabled_by_env() {
            return false;
        }
        #[cfg(target_os = "linux")]
        {
            let a = linux_secret_service::delete(service, account);
            let b = linux_kernel_keyring::delete(service, account);
            a || b
        }
        #[cfg(target_os = "macos")]
        {
            macos_keychain::delete(service, account)
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            let _ = (service, account);
            false
        }
    }

    /// Windows DPAPI user-profile encryption (zero-key-file protection on Windows).
    #[cfg(windows)]
    pub fn protect_dpapi_blob(plaintext: &[u8]) -> Result<Vec<u8>> {
        windows_dpapi::protect(plaintext)
    }

    #[cfg(windows)]
    pub fn unprotect_dpapi_blob(ciphertext: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        windows_dpapi::unprotect(ciphertext)
    }
}

#[cfg(target_os = "linux")]
mod linux_secret_service {
    use super::*;
    use libc::{RTLD_LAZY, c_char, c_int, c_void, dlopen, dlsym};
    use std::ffi::{CStr, CString};
    use std::ptr;
    use std::sync::OnceLock;

    const SECRET_SCHEMA_NONE: c_int = 0;
    const SECRET_SCHEMA_ATTRIBUTE_STRING: c_int = 0;

    #[repr(C)]
    struct SecretSchemaAttribute {
        name: *const c_char,
        attr_type: c_int,
    }

    #[repr(C)]
    struct SecretSchema {
        name: *const c_char,
        flags: c_int,
        attributes: [SecretSchemaAttribute; 32],
        reserved: c_int,
        reserved1: *mut c_void,
        reserved2: *mut c_void,
        reserved3: *mut c_void,
        reserved4: *mut c_void,
        reserved5: *mut c_void,
        reserved6: *mut c_void,
        reserved7: *mut c_void,
    }

    struct LibSecretApi {
        store_sync: unsafe extern "C" fn(
            *const SecretSchema,
            *const c_char,
            *const c_char,
            *const c_char,
            *mut c_void,
            *mut *mut c_void,
            ...
        ) -> c_int,
        lookup_sync: unsafe extern "C" fn(
            *const SecretSchema,
            *mut c_void,
            *mut *mut c_void,
            ...
        ) -> *mut c_char,
        clear_sync: unsafe extern "C" fn(
            *const SecretSchema,
            *mut c_void,
            *mut *mut c_void,
            ...
        ) -> c_int,
        password_free: unsafe extern "C" fn(*mut c_char),
        error_free: Option<unsafe extern "C" fn(*mut c_void)>,
    }

    // SAFETY: Function pointers loaded from a process-lifetime `dlopen` handle are thread-safe.
    unsafe impl Send for LibSecretApi {}
    unsafe impl Sync for LibSecretApi {}

    static API: OnceLock<Option<LibSecretApi>> = OnceLock::new();

    fn load_api() -> Option<&'static LibSecretApi> {
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
            return None;
        }
        API.get_or_init(|| unsafe {
            let lib_name = CString::new("libsecret-1.so.0").ok()?;
            let handle = dlopen(lib_name.as_ptr(), RTLD_LAZY);
            if handle.is_null() {
                return None;
            }
            let sym = |name: &str| -> Option<*mut c_void> {
                let c = CString::new(name).ok()?;
                let p = dlsym(handle, c.as_ptr());
                (!p.is_null()).then_some(p)
            };
            let store_sync = std::mem::transmute(sym("secret_password_store_sync")?);
            let lookup_sync = std::mem::transmute(sym("secret_password_lookup_sync")?);
            let clear_sync = std::mem::transmute(sym("secret_password_clear_sync")?);
            let password_free = std::mem::transmute(sym("secret_password_free")?);
            let error_free = sym("g_error_free").map(|p| std::mem::transmute(p));
            Some(LibSecretApi {
                store_sync,
                lookup_sync,
                clear_sync,
                password_free,
                error_free,
            })
        })
        .as_ref()
    }

    fn build_schema(
        schema_name: &CString,
        attr_service: &CString,
        attr_account: &CString,
    ) -> SecretSchema {
        let mut attrs = [const {
            SecretSchemaAttribute {
                name: ptr::null(),
                attr_type: 0,
            }
        }; 32];
        attrs[0] = SecretSchemaAttribute {
            name: attr_service.as_ptr(),
            attr_type: SECRET_SCHEMA_ATTRIBUTE_STRING,
        };
        attrs[1] = SecretSchemaAttribute {
            name: attr_account.as_ptr(),
            attr_type: SECRET_SCHEMA_ATTRIBUTE_STRING,
        };
        SecretSchema {
            name: schema_name.as_ptr(),
            flags: SECRET_SCHEMA_NONE,
            attributes: attrs,
            reserved: 0,
            reserved1: ptr::null_mut(),
            reserved2: ptr::null_mut(),
            reserved3: ptr::null_mut(),
            reserved4: ptr::null_mut(),
            reserved5: ptr::null_mut(),
            reserved6: ptr::null_mut(),
            reserved7: ptr::null_mut(),
        }
    }

    pub fn is_available() -> bool {
        load_api().is_some()
    }

    pub fn store(service: &str, account: &str, secret: &str) -> Result<()> {
        let api = load_api().ok_or_else(|| BrowserError::Vault("libsecret unavailable".into()))?;
        let schema_name = CString::new("ai.zenko.browser.vault.schema")
            .map_err(|_| BrowserError::Vault("invalid schema".into()))?;
        let k_srv = CString::new("service").map_err(|_| BrowserError::Vault("invalid key".into()))?;
        let k_acc = CString::new("account").map_err(|_| BrowserError::Vault("invalid key".into()))?;
        let v_srv = CString::new(service).map_err(|_| BrowserError::Vault("invalid service".into()))?;
        let v_acc = CString::new(account).map_err(|_| BrowserError::Vault("invalid account".into()))?;
        let label = CString::new("Zenko Browser Vault Master Key")
            .map_err(|_| BrowserError::Vault("invalid label".into()))?;
        let c_secret =
            CString::new(secret).map_err(|_| BrowserError::Vault("invalid secret".into()))?;
        let c_default_coll = CString::new("default")
            .map_err(|_| BrowserError::Vault("invalid collection".into()))?;
        let schema = build_schema(&schema_name, &k_srv, &k_acc);
        let mut err: *mut c_void = ptr::null_mut();
        let ok = unsafe {
            (api.store_sync)(
                &schema,
                c_default_coll.as_ptr(),
                label.as_ptr(),
                c_secret.as_ptr(),
                ptr::null_mut(),
                &mut err,
                k_srv.as_ptr(),
                v_srv.as_ptr(),
                k_acc.as_ptr(),
                v_acc.as_ptr(),
                ptr::null::<c_char>(),
            )
        };
        if !err.is_null() {
            if let Some(free_err) = api.error_free {
                unsafe { free_err(err) };
            }
            return Err(BrowserError::Vault("libsecret store failed".into()));
        }
        match ok != 0 {
            true => Ok(()),
            false => Err(BrowserError::Vault("libsecret store returned false".into())),
        }
    }

    pub fn load(service: &str, account: &str) -> Result<Option<Zeroizing<String>>> {
        let Some(api) = load_api() else {
            return Ok(None);
        };
        let schema_name = CString::new("ai.zenko.browser.vault.schema")
            .map_err(|_| BrowserError::Vault("invalid schema".into()))?;
        let k_srv = CString::new("service").map_err(|_| BrowserError::Vault("invalid key".into()))?;
        let k_acc = CString::new("account").map_err(|_| BrowserError::Vault("invalid key".into()))?;
        let v_srv = CString::new(service).map_err(|_| BrowserError::Vault("invalid service".into()))?;
        let v_acc = CString::new(account).map_err(|_| BrowserError::Vault("invalid account".into()))?;
        let schema = build_schema(&schema_name, &k_srv, &k_acc);
        let mut err: *mut c_void = ptr::null_mut();
        let ptr_pw = unsafe {
            (api.lookup_sync)(
                &schema,
                ptr::null_mut(),
                &mut err,
                k_srv.as_ptr(),
                v_srv.as_ptr(),
                k_acc.as_ptr(),
                v_acc.as_ptr(),
                ptr::null::<c_char>(),
            )
        };
        if !err.is_null() {
            if let Some(free_err) = api.error_free {
                unsafe { free_err(err) };
            }
            return Ok(None);
        }
        if ptr_pw.is_null() {
            return Ok(None);
        }
        let s = Zeroizing::new(unsafe { CStr::from_ptr(ptr_pw) }.to_string_lossy().into_owned());
        unsafe { (api.password_free)(ptr_pw) };
        Ok(Some(s))
    }

    pub fn delete(service: &str, account: &str) -> bool {
        let Some(api) = load_api() else {
            return false;
        };
        let (Ok(schema_name), Ok(k_srv), Ok(k_acc), Ok(v_srv), Ok(v_acc)) = (
            CString::new("ai.zenko.browser.vault.schema"),
            CString::new("service"),
            CString::new("account"),
            CString::new(service),
            CString::new(account),
        ) else {
            return false;
        };
        let schema = build_schema(&schema_name, &k_srv, &k_acc);
        let mut err: *mut c_void = ptr::null_mut();
        let ok = unsafe {
            (api.clear_sync)(
                &schema,
                ptr::null_mut(),
                &mut err,
                k_srv.as_ptr(),
                v_srv.as_ptr(),
                k_acc.as_ptr(),
                v_acc.as_ptr(),
                ptr::null::<c_char>(),
            )
        };
        if !err.is_null() {
            if let Some(free_err) = api.error_free {
                unsafe { free_err(err) };
            }
            return false;
        }
        ok != 0
    }
}

#[cfg(target_os = "linux")]
mod linux_kernel_keyring {
    use super::*;
    use std::ffi::CString;
    use std::ptr;

    const KEY_SPEC_USER_KEYRING: libc::c_long = -4;
    const KEYCTL_READ: libc::c_long = 11;
    const KEYCTL_REVOKE: libc::c_long = 3;

    fn desc_for(service: &str, account: &str) -> String {
        format!("{service}:{account}")
    }

    pub fn is_available() -> bool {
        let Ok(c_type) = CString::new("user") else {
            return false;
        };
        let Ok(c_desc) = CString::new("ai.zenko.browser.vault:__probe__") else {
            return false;
        };
        let rc = unsafe {
            libc::syscall(
                libc::SYS_request_key,
                c_type.as_ptr(),
                c_desc.as_ptr(),
                ptr::null::<libc::c_char>(),
                KEY_SPEC_USER_KEYRING,
            )
        };
        if rc >= 0 {
            return true;
        }
        // `ENOKEY` means the kernel keyring subsystem IS available (key simply absent).
        // `ENOSYS` / `EPERM` means restricted container without keyctl support.
        std::io::Error::last_os_error().raw_os_error() == Some(libc::ENOKEY)
    }

    pub fn store(service: &str, account: &str, secret: &str) -> Result<()> {
        let c_type = CString::new("user").map_err(|_| BrowserError::Vault("invalid type".into()))?;
        let c_desc = CString::new(desc_for(service, account))
            .map_err(|_| BrowserError::Vault("invalid desc".into()))?;
        let payload = secret.as_bytes();
        let rc = unsafe {
            libc::syscall(
                libc::SYS_add_key,
                c_type.as_ptr(),
                c_desc.as_ptr(),
                payload.as_ptr(),
                payload.len(),
                KEY_SPEC_USER_KEYRING,
            )
        };
        match rc >= 0 {
            true => Ok(()),
            false => Err(BrowserError::Vault("linux kernel add_key failed".into())),
        }
    }

    pub fn load(service: &str, account: &str) -> Result<Option<Zeroizing<String>>> {
        let c_type = CString::new("user").map_err(|_| BrowserError::Vault("invalid type".into()))?;
        let c_desc = CString::new(desc_for(service, account))
            .map_err(|_| BrowserError::Vault("invalid desc".into()))?;
        let serial = unsafe {
            libc::syscall(
                libc::SYS_request_key,
                c_type.as_ptr(),
                c_desc.as_ptr(),
                ptr::null::<libc::c_char>(),
                KEY_SPEC_USER_KEYRING,
            )
        };
        if serial < 0 {
            return Ok(None);
        }
        let mut buf = Zeroizing::new(vec![0u8; 256]);
        let n = unsafe { libc::syscall(libc::SYS_keyctl, KEYCTL_READ, serial, buf.as_mut_ptr(), buf.len()) };
        if n <= 0 || (n as usize) > buf.len() {
            return Ok(None);
        }
        let s = String::from_utf8(buf[..n as usize].to_vec())
            .map_err(|_| BrowserError::Vault("non-UTF8 key in kernel keyring".into()))?;
        Ok(Some(Zeroizing::new(s)))
    }

    pub fn delete(service: &str, account: &str) -> bool {
        let (Ok(c_type), Ok(c_desc)) = (CString::new("user"), CString::new(desc_for(service, account))) else {
            return false;
        };
        let serial = unsafe {
            libc::syscall(
                libc::SYS_request_key,
                c_type.as_ptr(),
                c_desc.as_ptr(),
                ptr::null::<libc::c_char>(),
                KEY_SPEC_USER_KEYRING,
            )
        };
        if serial < 0 {
            return false;
        }
        unsafe { libc::syscall(libc::SYS_keyctl, KEYCTL_REVOKE, serial) == 0 }
    }
}

#[cfg(target_os = "macos")]
mod macos_keychain {
    use super::*;
    use std::io::Write;
    use std::process::{Command, Stdio};

    pub fn store(service: &str, account: &str, secret: &str) -> Result<()> {
        // Use `security -i` interactive stdin so the secret NEVER appears in `ps` argv!
        let mut child = Command::new("security")
            .arg("-i")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            let cmd = format!(
                "add-generic-password -U -s \"{}\" -a \"{}\" -w \"{}\"\n",
                service.replace('"', ""),
                account.replace('"', ""),
                secret.replace('"', "")
            );
            let _ = stdin.write_all(cmd.as_bytes());
        }
        let status = child.wait()?;
        match status.success() {
            true => Ok(()),
            false => Err(BrowserError::Vault("macOS Keychain store failed".into())),
        }
    }

    pub fn load(service: &str, account: &str) -> Result<Option<Zeroizing<String>>> {
        let out = Command::new("security")
            .args(["find-generic-password", "-s", service, "-a", account, "-w"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()?;
        if !out.status.success() {
            return Ok(None);
        }
        let val = String::from_utf8_lossy(&out.stdout).trim().to_string();
        match val.is_empty() {
            true => Ok(None),
            false => Ok(Some(Zeroizing::new(val))),
        }
    }

    pub fn delete(service: &str, account: &str) -> bool {
        Command::new("security")
            .args(["delete-generic-password", "-s", service, "-a", account])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

#[cfg(windows)]
mod windows_dpapi {
    use super::*;
    use std::ptr;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut std::ffi::c_void,
            p_prompt_struct: *mut std::ffi::c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut std::ffi::c_void,
            p_prompt_struct: *mut std::ffi::c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(h_mem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    }

    pub fn protect(plaintext: &[u8]) -> Result<Vec<u8>> {
        let mut src = plaintext.to_vec();
        let in_blob = DataBlob {
            cb_data: src.len() as u32,
            pb_data: src.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return Err(BrowserError::Vault("Windows DPAPI CryptProtectData failed".into()));
        }
        let slice = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
        let out = slice.to_vec();
        unsafe { LocalFree(out_blob.pb_data as *mut std::ffi::c_void) };
        Ok(out)
    }

    pub fn unprotect(ciphertext: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        let mut src = ciphertext.to_vec();
        let in_blob = DataBlob {
            cb_data: src.len() as u32,
            pb_data: src.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return Err(BrowserError::Vault("Windows DPAPI CryptUnprotectData failed".into()));
        }
        let slice = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
        let out = Zeroizing::new(slice.to_vec());
        unsafe {
            std::ptr::write_bytes(out_blob.pb_data, 0, out_blob.cb_data as usize);
            LocalFree(out_blob.pb_data as *mut std::ffi::c_void);
        }
        Ok(out)
    }
}
