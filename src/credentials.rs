//! Windows Credential Manager storage for optional Roblox login credentials.
//!
//! Secrets are stored as generic credentials in the current Windows user's
//! Credential Manager vault. They are never written to the Rejoiner config,
//! logs, or diagnostic reports.

use anyhow::{bail, Context, Result};
use std::{ffi::c_void, fmt, ptr};
use zeroize::{Zeroize, Zeroizing};

const CRED_TYPE_GENERIC: u32 = 1;
const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;
const ERROR_NOT_FOUND: i32 = 1168;
const MAX_CREDENTIAL_BLOB: usize = 2560;

#[repr(C)]
struct FileTime {
    low_date_time: u32,
    high_date_time: u32,
}

#[repr(C)]
struct CredentialW {
    flags: u32,
    credential_type: u32,
    target_name: *mut u16,
    comment: *mut u16,
    last_written: FileTime,
    credential_blob_size: u32,
    credential_blob: *mut u8,
    persist: u32,
    attribute_count: u32,
    attributes: *mut c_void,
    target_alias: *mut u16,
    user_name: *mut u16,
}

#[link(name = "Advapi32")]
extern "system" {
    fn CredWriteW(credential: *const CredentialW, flags: u32) -> i32;
    fn CredReadW(
        target_name: *const u16,
        credential_type: u32,
        flags: u32,
        credential: *mut *mut CredentialW,
    ) -> i32;
    fn CredDeleteW(target_name: *const u16, credential_type: u32, flags: u32) -> i32;
    fn CredFree(buffer: *mut c_void);
}

struct CredentialGuard(*mut CredentialW);

impl Drop for CredentialGuard {
    fn drop(&mut self) {
        // CredReadW allocates this structure; CredFree owns its release.
        unsafe { CredFree(self.0.cast()) };
    }
}

fn target_name(account: &str) -> Result<Vec<u16>> {
    let trimmed = account.trim();
    if trimmed.is_empty()
        || trimmed.len() > 80
        || trimmed.chars().any(char::is_control)
        || trimmed != account
    {
        bail!(
            "Account name must contain 1-80 printable characters without surrounding whitespace."
        );
    }
    Ok(format!("HohoRejoiner/Roblox/{trimmed}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect())
}

fn wide_string(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn read_wide(pointer: *const u16) -> Result<String> {
    if pointer.is_null() {
        bail!("Credential Manager returned an empty username.");
    }
    // Windows owns the pointer and guarantees a NUL-terminated UTF-16 string.
    let mut length = 0usize;
    unsafe {
        while length < 256 && *pointer.add(length) != 0 {
            length += 1;
        }
        if length == 256 {
            bail!("Credential Manager returned an invalid username.");
        }
        String::from_utf16(std::slice::from_raw_parts(pointer, length))
            .context("Credential Manager username is not valid UTF-16")
    }
}

fn read_credential(account: &str) -> Result<Option<CredentialGuard>> {
    let target = target_name(account)?;
    let mut raw = ptr::null_mut();
    // CredReadW writes an allocated credential pointer on success.
    let success = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) };
    if success == 0 {
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() == Some(ERROR_NOT_FOUND) {
            return Ok(None);
        }
        return Err(error).context("Could not read the Windows Credential Manager entry");
    }
    if raw.is_null() {
        bail!("Credential Manager returned a null credential.");
    }
    Ok(Some(CredentialGuard(raw)))
}

/// Save or replace an account's username and password in Windows Credential Manager.
pub fn set(account: &str, username: &str, password: Zeroizing<String>) -> Result<()> {
    if username.trim().is_empty() || username.len() > 256 || username.chars().any(char::is_control)
    {
        bail!("Roblox username must contain 1-256 printable characters.");
    }
    let target = target_name(account)?;
    let username_wide = wide_string(username);
    let mut password = password;
    let mut password_wide = Zeroizing::new(password.encode_utf16().collect::<Vec<u16>>());

    // Clear the original UTF-8 buffer as soon as its UTF-16 representation exists.
    password.as_mut().zeroize();

    let blob_size = password_wide
.        len()
.        .saturating_mul(std::mem::size_of::<u16>());
    if blob_size == 0 || blob_size > MAX_CREDENTIAL_BLOB {
        bail!("Password length is not supported by Windows Credential Manager.");
    }

    let credential = CredentialW {
        flags: 0,
        credential_type: CRED_TYPE_GENERIC,
        target_name: target.as_ptr() as *mut u16,
        comment: ptr::null_mut(),
        last_written: FileTime {
            low_date_time: 0,
            high_date_time: 0,
        },
        credential_blob_size: blob_size as u32,
        credential_blob: password_wide.as_mut_ptr().cast(),
        persist: CRED_PERSIST_LOCAL_MACHINE,
        attribute_count: 0,
        attributes: ptr::null_mut(),
        target_alias: ptr::null_mut(),
        user_name: username_wide.as_ptr() as *mut u16,
    };

    // CredWriteW copies the supplied data before returning. Zeroizing clears
    // the UTF-16 buffer on both success and every error path.
    let success = unsafe { CredWriteW(&credential, 0) };
    if success == 0 {
        return Err(std::io::Error::last_os_error())
            .context("Could not save credentials to Windows Credential Manager");
    }
    Ok(())
}
/// Return only whether a credential exists; never expose its contents.
pub fn status(account: &str) -> Result<bool> {
    Ok(read_credential(account)?.is_some())
}

/// Remove a saved credential. Removing a missing entry is treated as success.
pub fn remove(account: &str) -> Result<bool> {
    let target = target_name(account)?;
    let success = unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
    if success != 0 {
        return Ok(true);
    }
    let error = std::io::Error::last_os_error();
    if error.raw_os_error() == Some(ERROR_NOT_FOUND) {
        return Ok(false);
    }
    Err(error).context("Could not remove the Windows Credential Manager entry")
}

/// A password buffer that is zeroized when its owner is dropped.
pub struct SecretString(Zeroizing<String>);

impl SecretString {
    #[allow(dead_code)]
    pub fn expose_secret(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SecretString([REDACTED])")
    }
}

/// Credentials retrieved for a future user-controlled login-recovery flow.
#[allow(dead_code)]
pub struct RobloxCredentials {
    username: String,
    password: SecretString,
}

impl RobloxCredentials {
    #[allow(dead_code)]
    pub fn username(&self) -> &str {
        &self.username
    }

    #[allow(dead_code)]
    pub fn password(&self) -> &str {
        self.password.expose_secret()
    }
}

impl fmt::Debug for RobloxCredentials {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RobloxCredentials")
            .field("username", &"[REDACTED]")
            .field("password", &"[REDACTED]")
            .finish()
    }
}

/// Retrieve credentials into a short-lived secret wrapper.
/// The password buffer is zeroized when the returned value is dropped.
#[allow(dead_code)]
pub fn get(account: &str) -> Result<Option<RobloxCredentials>> {
    let Some(guard) = read_credential(account)? else {
        return Ok(None);
    };
    let credential = unsafe { &*guard.0 };
    if credential.credential_blob.is_null()
        || credential.credential_blob_size == 0
        || credential.credential_blob_size as usize > MAX_CREDENTIAL_BLOB
        || credential.credential_blob_size % 2 != 0
    {
        bail!("Stored credential has an invalid password blob.");
    }
    let username = read_wide(credential.user_name)?;
    // Credential Manager owns this source buffer until CredFree. Decode into a
    // zeroizing destination with enough capacity to avoid reallocation.
    let password_units = unsafe {
        std::slice::from_raw_parts(
            credential.credential_blob.cast::<u16>(),
            credential.credential_blob_size as usize / 2,
        )
    };
    let mut password = Zeroizing::new(String::with_capacity(password_units.len() * 3));
    for decoded in char::decode_utf16(password_units.iter().copied()) {
        password.push(decoded.context("Stored password is not valid UTF-16")?);
    }
    Ok(Some(RobloxCredentials {
        username,
        password: SecretString(password),
    }))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_names_are_namespaced_and_terminated() {
        let target = target_name("Alt Account").unwrap();
        assert_eq!(
            String::from_utf16(&target[..target.len() - 1]).unwrap(),
            "HohoRejoiner/Roblox/Alt Account"
        );
        assert_eq!(target.last(), Some(&0));
    }

    #[test]
    fn rejects_empty_or_control_character_account_names() {
        assert!(target_name("").is_err());
        assert!(target_name("bad\nname").is_err());
        assert!(target_name(" padded ").is_err());
    }

    #[test]
    fn secret_string_debug_is_redacted() {
        let secret = SecretString(Zeroizing::new("do-not-print-this".to_owned()));
        let debug = format!("{secret:?}");
        assert!(debug.contains("[REDACTED]"));
        assert!(!debug.contains("do-not-print-this"));
    }
    #[test]
    fn credential_manager_round_trip() {
        struct Cleanup(String);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = remove(&self.0);
            }
        }

        let account = format!("__HohoRejoinerTest_{}", std::process::id());
        let _cleanup = Cleanup(account.clone());
        let password = Zeroizing::new("test-only-password-π".to_owned());

        set(&account, "test-user", password).unwrap();
        assert!(status(&account).unwrap());

        let stored = get(&account).unwrap().unwrap();
        assert_eq!(stored.username(), "test-user");
        assert_eq!(stored.password(), "test-only-password-π");
        let debug = format!("{stored:?}");
        assert!(!debug.contains("test-only-password"));
        assert!(!debug.contains("test-user"));
        assert!(debug.contains("[REDACTED]"));

        assert!(remove(&account).unwrap());
        assert!(!status(&account).unwrap());
    }
}
