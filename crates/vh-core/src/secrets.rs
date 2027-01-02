//! Linux OS Keyring (`libsecret-1` Secret Service) `SecretStore` with instant
//! non-blocking headless fallback to `EnvOrMemorySecretStore` (Issue #14).
//!
//! Security & Headless CI Invariants:
//! 1. API keys are NEVER written to SQLite (`app_settings`, `polish_profiles`, etc.),
//!    WAL journals, or plaintext files in `config_dir`.
//! 2. When `DBUS_SESSION_BUS_ADDRESS` is unset, points to a missing socket, has no
//!    active `org.freedesktop.secrets` owner, or has a locked default collection,
//!    operations fall back cleanly in < 1 ms without ever popping an unlock dialog.

#[cfg(vh_has_libsecret)]
use std::ffi::{CStr, CString};
#[cfg(vh_has_libsecret)]
use std::os::raw::{c_char, c_int};
use std::path::Path;
use std::sync::Arc;

use crate::calendar::EnvOrMemorySecretStore;
use crate::error::{VhError, VhResult};
use crate::llm::canonical_provider_id;
use crate::service::VhService;
use crate::traits::SecretStore;

#[cfg(vh_has_libsecret)]
extern "C" {
    fn vh_libsecret_is_ready() -> c_int;
    fn vh_libsecret_get(key: *const c_char, out_val: *mut *mut c_char) -> c_int;
    fn vh_libsecret_set(key: *const c_char, label: *const c_char, value: *const c_char) -> c_int;
    fn vh_libsecret_delete(key: *const c_char) -> c_int;
    fn vh_libsecret_free_str(ptr: *mut c_char);
}

/// Returns the canonical `SecretStore` key name for an LLM provider's API key:
/// `vh.llm.<provider_id>.api_key`.
pub fn llm_provider_secret_key(provider_id: &str) -> String {
    let canonical = canonical_provider_id(provider_id);
    format!("vh.llm.{canonical}.api_key")
}

/// Optional standard environment variable aliases checked ONLY when `allow_env_fallback` is true.
pub fn provider_env_var_aliases(provider_id: &str) -> &'static [&'static str] {
    match canonical_provider_id(provider_id).as_str() {
        "anthropic" => &["ANTHROPIC_API_KEY"],
        "openai" => &["OPENAI_API_KEY"],
        "gemini" => &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        "openrouter" => &["OPENROUTER_API_KEY"],
        "deepseek" => &["DEEPSEEK_API_KEY"],
        "qwen" => &["DASHSCOPE_API_KEY", "QWEN_API_KEY"],
        "kimi" => &["MOONSHOT_API_KEY", "KIMI_API_KEY"],
        "glm" => &["ZHIPU_API_KEY", "GLM_API_KEY"],
        "minimax" => &["MINIMAX_API_KEY"],
        "local_openai" => &["VH_LOCAL_OPENAI_API_KEY"],
        _ => &[],
    }
}

/// Fast zero-blocking check on `DBUS_SESSION_BUS_ADDRESS` and `VH_DISABLE_OS_KEYRING`
/// before touching GIO / `libsecret-1`.
pub fn has_dbus_session_bus_guard() -> bool {
    if let Ok(disabled) = std::env::var("VH_DISABLE_OS_KEYRING") {
        let trimmed = disabled.trim();
        if trimmed == "1" || trimmed.eq_ignore_ascii_case("true") {
            return false;
        }
    }

    let Ok(addr) = std::env::var("DBUS_SESSION_BUS_ADDRESS") else {
        return false;
    };
    let trimmed = addr.trim();
    if trimmed.is_empty() {
        return false;
    }

    // If unix:path=/run/user/.../bus is specified, verify the socket exists on disk
    for part in trimmed.split([';', ',']) {
        if let Some(rest) = part.strip_prefix("unix:path=").or_else(|| part.strip_prefix("path=")) {
            let sock_path = rest.split(',').next().unwrap_or("").trim();
            if !sock_path.is_empty() && !Path::new(sock_path).exists() {
                return false;
            }
        }
    }

    true
}

/// Direct Linux `libsecret-1` Secret Service adapter guarded by `has_dbus_session_bus_guard()`
/// and `vh_libsecret_is_ready()`.
#[derive(Debug, Default, Clone, Copy)]
pub struct LibsecretKeyringStore;

impl LibsecretKeyringStore {
    pub fn new() -> Self {
        Self
    }

    pub fn is_available(&self) -> bool {
        if !has_dbus_session_bus_guard() {
            return false;
        }
        #[cfg(vh_has_libsecret)]
        {
            // SAFETY: vh_libsecret_is_ready performs a bounded 150 ms D-Bus check with no pointer args.
            unsafe { vh_libsecret_is_ready() == 1 }
        }
        #[cfg(not(vh_has_libsecret))]
        {
            false
        }
    }
}

impl SecretStore for LibsecretKeyringStore {
    fn get_secret(&self, key: &str) -> VhResult<Option<String>> {
        if !has_dbus_session_bus_guard() {
            return Ok(None);
        }
        #[cfg(vh_has_libsecret)]
        {
            let c_key = CString::new(key)
                .map_err(|_| VhError::Validation("Secret key contains interior NUL byte".into()))?;
            let mut out_ptr: *mut c_char = std::ptr::null_mut();
            // SAFETY: c_key is a valid NUL-terminated string; out_ptr receives malloc'd string on rc == 1.
            let rc = unsafe { vh_libsecret_get(c_key.as_ptr(), &mut out_ptr) };
            if rc < 0 {
                return Err(VhError::Provider(
                    "Linux Secret Service unavailable or locked".into(),
                ));
            }
            if rc == 0 || out_ptr.is_null() {
                return Ok(None);
            }
            // SAFETY: out_ptr was allocated via malloc in vh_libsecret_get and is NUL-terminated.
            let secret = unsafe {
                let s = CStr::from_ptr(out_ptr).to_string_lossy().into_owned();
                vh_libsecret_free_str(out_ptr);
                s
            };
            Ok(Some(secret))
        }
        #[cfg(not(vh_has_libsecret))]
        {
            let _ = key;
            Ok(None)
        }
    }

    fn set_secret(&self, key: &str, value: &str) -> VhResult<()> {
        if !has_dbus_session_bus_guard() {
            return Err(VhError::Provider(
                "No D-Bus session bus available for libsecret".into(),
            ));
        }
        #[cfg(vh_has_libsecret)]
        {
            let c_key = CString::new(key)
                .map_err(|_| VhError::Validation("Secret key contains interior NUL byte".into()))?;
            let label = format!("Voice Harness ({key})");
            let c_label = CString::new(label)
                .map_err(|_| VhError::Validation("Secret label contains interior NUL byte".into()))?;
            let c_val = CString::new(value).map_err(|_| {
                VhError::Validation("Secret value contains interior NUL byte".into())
            })?;
            // SAFETY: All three pointers are valid NUL-terminated CStrings.
            let rc =
                unsafe { vh_libsecret_set(c_key.as_ptr(), c_label.as_ptr(), c_val.as_ptr()) };
            if rc != 0 {
                return Err(VhError::Provider(
                    "Failed to store secret in Linux Secret Service".into(),
                ));
            }
            Ok(())
        }
        #[cfg(not(vh_has_libsecret))]
        {
            let _ = (key, value);
            Err(VhError::Provider(
                "Compiled without libsecret-1 support".into(),
            ))
        }
    }

    fn delete_secret(&self, key: &str) -> VhResult<()> {
        if !has_dbus_session_bus_guard() {
            return Ok(());
        }
        #[cfg(vh_has_libsecret)]
        {
            let c_key = CString::new(key)
                .map_err(|_| VhError::Validation("Secret key contains interior NUL byte".into()))?;
            // SAFETY: c_key is a valid NUL-terminated CString.
            let rc = unsafe { vh_libsecret_delete(c_key.as_ptr()) };
            if rc != 0 {
                return Err(VhError::Provider(
                    "Failed to clear secret from Linux Secret Service".into(),
                ));
            }
            Ok(())
        }
        #[cfg(not(vh_has_libsecret))]
        {
            let _ = key;
            Ok(())
        }
    }
}

/// Checks `VH_DISABLE_OS_KEYRING` guard used by all platform keyring adapters in headless CI.
fn os_keyring_explicitly_disabled() -> bool {
    if let Ok(disabled) = std::env::var("VH_DISABLE_OS_KEYRING") {
        let trimmed = disabled.trim();
        if trimmed == "1" || trimmed.eq_ignore_ascii_case("true") {
            return true;
        }
    }
    false
}

/// Rejects CR/LF, NUL, and other control characters before piping into `security -i`.
fn validate_macos_keychain_input(input: &str, field: &str) -> VhResult<()> {
    if input
        .chars()
        .any(|c| matches!(c, '\0' | '\r' | '\n') || c.is_control())
    {
        return Err(VhError::Validation(format!(
            "Secret {field} contains invalid control character"
        )));
    }
    Ok(())
}

/// macOS Keychain adapter invoking `/usr/bin/security -i` with stdin commands so secret values
/// never appear in process arguments (`ps`).
#[derive(Debug, Default, Clone, Copy)]
pub struct MacOsKeychainStore;

impl MacOsKeychainStore {
    pub fn new() -> Self {
        Self
    }

    pub fn is_available(&self) -> bool {
        cfg!(target_os = "macos")
            && !os_keyring_explicitly_disabled()
            && Path::new("/usr/bin/security").is_file()
    }
}

impl SecretStore for MacOsKeychainStore {
    fn get_secret(&self, key: &str) -> VhResult<Option<String>> {
        if !self.is_available() {
            return Ok(None);
        }
        let out = std::process::Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", "voice-harness", "-a", key, "-w"])
            .output()
            .map_err(|e| VhError::Provider(format!("macOS Keychain lookup failed: {e}")))?;
        if !out.status.success() {
            return Ok(None);
        }
        let val = String::from_utf8_lossy(&out.stdout).trim_end_matches(['\r', '\n']).to_string();
        Ok(if val.is_empty() { None } else { Some(val) })
    }

    fn set_secret(&self, key: &str, value: &str) -> VhResult<()> {
        if !self.is_available() {
            return Err(VhError::Provider("macOS Keychain unavailable".into()));
        }
        validate_macos_keychain_input(key, "key")?;
        validate_macos_keychain_input(value, "value")?;
        use std::io::Write;
        use std::process::Stdio;
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let cmd_line = format!(
            "add-generic-password -U -s \"voice-harness\" -a \"{}\" -w \"{}\"\n",
            esc(key),
            esc(value)
        );
        let mut child = std::process::Command::new("/usr/bin/security")
            .arg("-i")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| VhError::Provider(format!("Failed to invoke security -i: {e}")))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(cmd_line.as_bytes())?;
        }
        let status = child.wait()?;
        if !status.success() {
            return Err(VhError::Provider("macOS Keychain write failed".into()));
        }
        Ok(())
    }

    fn delete_secret(&self, key: &str) -> VhResult<()> {
        if !self.is_available() {
            return Ok(());
        }
        let _ = std::process::Command::new("/usr/bin/security")
            .args(["delete-generic-password", "-s", "voice-harness", "-a", key])
            .output();
        Ok(())
    }
}

/// Windows Credential Manager adapter (`CredReadW`/`CredWriteW`/`CredDeleteW`).
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsCredentialStore;

impl WindowsCredentialStore {
    pub fn new() -> Self {
        Self
    }

    pub fn is_available(&self) -> bool {
        cfg!(target_os = "windows") && !os_keyring_explicitly_disabled()
    }
}

impl SecretStore for WindowsCredentialStore {
    fn get_secret(&self, key: &str) -> VhResult<Option<String>> {
        if !self.is_available() {
            return Ok(None);
        }
        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::Security::Credentials::{
                CredFree, CredReadW, CREDENTIALW, CRED_TYPE_GENERIC,
            };
            let mut target: Vec<u16> = format!("voice-harness:{key}").encode_utf16().collect();
            target.push(0);
            let mut cred_ptr: *mut CREDENTIALW = std::ptr::null_mut();
            // SAFETY: `target` is NUL-terminated UTF-16; `cred_ptr` is freed via `CredFree` on success.
            let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred_ptr) };
            if ok == 0 || cred_ptr.is_null() {
                return Ok(None);
            }
            let result = unsafe {
                let cred = &*cred_ptr;
                let out = if !cred.CredentialBlob.is_null() && cred.CredentialBlobSize > 0 {
                    let slice = std::slice::from_raw_parts(
                        cred.CredentialBlob,
                        cred.CredentialBlobSize as usize,
                    );
                    let text = String::from_utf8_lossy(slice).into_owned();
                    if text.is_empty() {
                        None
                    } else {
                        Some(text)
                    }
                } else {
                    None
                };
                CredFree(cred_ptr.cast());
                out
            };
            Ok(result)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = key;
            Ok(None)
        }
    }

    fn set_secret(&self, key: &str, value: &str) -> VhResult<()> {
        if !self.is_available() {
            return Err(VhError::Provider("Windows Credential Manager unavailable".into()));
        }
        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::Security::Credentials::{
                CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
            };
            let mut target: Vec<u16> = format!("voice-harness:{key}").encode_utf16().collect();
            target.push(0);
            let mut user: Vec<u16> = "voice-harness".encode_utf16().collect();
            user.push(0);
            let mut blob = value.as_bytes().to_vec();
            let blob_len = u32::try_from(blob.len()).map_err(|_| {
                VhError::Validation("Secret value exceeds Windows Credential Manager size".into())
            })?;
            // SAFETY: All pointers remain valid for the duration of the synchronous `CredWriteW` call.
            let ok = unsafe {
                let mut cred: CREDENTIALW = std::mem::zeroed();
                cred.Type = CRED_TYPE_GENERIC;
                cred.TargetName = target.as_mut_ptr();
                cred.UserName = user.as_mut_ptr();
                cred.CredentialBlobSize = blob_len;
                cred.CredentialBlob = if blob.is_empty() {
                    std::ptr::null_mut()
                } else {
                    blob.as_mut_ptr()
                };
                cred.Persist = CRED_PERSIST_LOCAL_MACHINE;
                CredWriteW(&cred, 0)
            };
            if ok == 0 {
                return Err(VhError::Provider(
                    "Windows Credential Manager write failed".into(),
                ));
            }
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (key, value);
            Ok(())
        }
    }

    fn delete_secret(&self, key: &str) -> VhResult<()> {
        if !self.is_available() {
            return Ok(());
        }
        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::Security::Credentials::{CredDeleteW, CRED_TYPE_GENERIC};
            let mut target: Vec<u16> = format!("voice-harness:{key}").encode_utf16().collect();
            target.push(0);
            unsafe {
                let _ = CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0);
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = key;
        }
        Ok(())
    }
}

/// Default production `SecretStore` combining native OS keyring (`libsecret-1` on Linux,
/// Keychain on macOS, Credential Manager on Windows) with non-blocking fallback to
/// `EnvOrMemorySecretStore` in headless environments.
pub struct SystemSecretStore {
    inner: EnvOrMemorySecretStore,
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    keyring: Arc<LibsecretKeyringStore>,
    deleted_keys: std::sync::RwLock<std::collections::HashSet<String>>,
    allow_provider_env_aliases: bool,
}

impl Default for SystemSecretStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemSecretStore {
    pub fn new() -> Self {
        #[cfg(target_os = "macos")]
        let backing: Arc<dyn SecretStore> = Arc::new(MacOsKeychainStore::new());
        #[cfg(target_os = "windows")]
        let backing: Arc<dyn SecretStore> = Arc::new(WindowsCredentialStore::new());
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let keyring = Arc::new(LibsecretKeyringStore::new());
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let backing: Arc<dyn SecretStore> = keyring.clone();
        Self {
            inner: EnvOrMemorySecretStore::with_backing_store(backing, true),
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            keyring,
            deleted_keys: std::sync::RwLock::new(std::collections::HashSet::new()),
            allow_provider_env_aliases: true,
        }
    }

    pub fn headless_isolated() -> Self {
        Self {
            inner: EnvOrMemorySecretStore::in_memory_only(),
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            keyring: Arc::new(LibsecretKeyringStore::new()),
            deleted_keys: std::sync::RwLock::new(std::collections::HashSet::new()),
            allow_provider_env_aliases: false,
        }
    }

    pub fn is_os_keyring_available(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            return MacOsKeychainStore::new().is_available();
        }
        #[cfg(target_os = "windows")]
        {
            return WindowsCredentialStore::new().is_available();
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            self.keyring.is_available()
        }
    }
}

impl SecretStore for SystemSecretStore {
    fn get_secret(&self, key: &str) -> VhResult<Option<String>> {
        let was_deleted = self
            .deleted_keys
            .read()
            .map_err(|_| VhError::Concurrency("SecretStore deleted_keys lock poisoned".into()))?
            .contains(key);
        if was_deleted {
            return Ok(None);
        }

        if let Some(found) = self.inner.get_secret(key)? {
            return Ok(Some(found));
        }

        if self.allow_provider_env_aliases {
            if let Some(provider_id) = key
                .strip_prefix("vh.llm.")
                .and_then(|rest| rest.strip_suffix(".api_key"))
            {
                for env_name in provider_env_var_aliases(provider_id) {
                    if let Ok(val) = std::env::var(env_name) {
                        let trimmed = val.trim();
                        if !trimmed.is_empty() {
                            return Ok(Some(trimmed.to_string()));
                        }
                    }
                }
            }
        }

        Ok(None)
    }

    fn set_secret(&self, key: &str, value: &str) -> VhResult<()> {
        self.deleted_keys
            .write()
            .map_err(|_| VhError::Concurrency("SecretStore deleted_keys lock poisoned".into()))?
            .remove(key);
        self.inner.set_secret(key, value)
    }

    fn delete_secret(&self, key: &str) -> VhResult<()> {
        self.deleted_keys
            .write()
            .map_err(|_| VhError::Concurrency("SecretStore deleted_keys lock poisoned".into()))?
            .insert(key.to_string());
        self.inner.delete_secret(key)
    }
}

impl VhService {
    /// Stores a provider's API key in `SecretStore` (`vh.llm.<provider_id>.api_key`).
    /// Never writes the key to SQLite or plaintext config files.
    pub fn set_llm_provider_api_key(&self, provider_id: &str, api_key: &str) -> VhResult<bool> {
        let trimmed = api_key.trim();
        if trimmed.is_empty() {
            return Err(VhError::Validation(
                "Provider API key cannot be empty".into(),
            ));
        }
        let secret_key = llm_provider_secret_key(provider_id);
        self.secret_store().set_secret(&secret_key, trimmed)?;
        self.has_llm_provider_api_key(provider_id)
    }

    /// Removes a provider's API key from `SecretStore`.
    pub fn clear_llm_provider_api_key(&self, provider_id: &str) -> VhResult<bool> {
        let secret_key = llm_provider_secret_key(provider_id);
        self.secret_store().delete_secret(&secret_key)?;
        self.has_llm_provider_api_key(provider_id)
    }

    /// Checks whether a non-empty API key is currently stored for `provider_id`
    /// without ever exposing or echoing the raw secret back to callers.
    pub fn has_llm_provider_api_key(&self, provider_id: &str) -> VhResult<bool> {
        let secret_key = llm_provider_secret_key(provider_id);
        Ok(self
            .secret_store()
            .get_secret(&secret_key)?
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false))
    }
}

#[cfg(test)]
mod tests {
    use super::validate_macos_keychain_input;

    #[test]
    fn macos_keychain_rejects_control_chars_and_accepts_normal_secrets() {
        assert!(validate_macos_keychain_input("vh.llm.openai.api_key", "key").is_ok());
        assert!(validate_macos_keychain_input("sk-proj_123\"\\abc", "value").is_ok());
        for bad in ["a\nb", "a\rb", "a\r\nb", "a\0b", "a\x1bb", "a\tb"] {
            assert!(validate_macos_keychain_input(bad, "key").is_err());
            assert!(validate_macos_keychain_input(bad, "value").is_err());
        }
    }
}
