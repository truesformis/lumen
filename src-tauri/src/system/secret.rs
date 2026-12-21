//! Windows DPAPI protection for secrets stored in the local database.
//!
//! Values are encrypted with `CryptProtectData` in the current user's scope
//! and stored as `dpapi:<base64>`. Any process running as the same Windows
//! user can ask Windows to decrypt them; the raw database file alone does not
//! contain the plaintext key and copying the file to another account or PC
//! does not reveal it. This protects data at rest; it is not a substitute for
//! Windows account security.

use base64::{engine::general_purpose::STANDARD, Engine as _};

pub const PREFIX: &str = "dpapi:";

pub fn is_protected(value: &str) -> bool {
    value.starts_with(PREFIX)
}

#[cfg(target_os = "windows")]
mod platform {
    use std::ptr;

    use windows_sys::Win32::Foundation::{LocalFree, HLOCAL};
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    fn blobs(data: &[u8]) -> (CRYPT_INTEGER_BLOB, Vec<u8>) {
        // A mutable copy is kept by the caller so pbData stays valid.
        let mut copy = data.to_vec();
        let blob = CRYPT_INTEGER_BLOB {
            cbData: copy.len() as u32,
            pbData: copy.as_mut_ptr(),
        };
        (blob, copy)
    }

    unsafe fn take_output(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let bytes = if out.pbData.is_null() || out.cbData == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec()
        };
        if !out.pbData.is_null() {
            LocalFree(out.pbData as HLOCAL);
        }
        bytes
    }

    pub fn protect_bytes(plain: &[u8]) -> Result<Vec<u8>, String> {
        let (input, _keep) = blobs(plain);
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &input,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        drop(_keep);
        if ok == 0 {
            return Err("Windows could not protect the secret.".into());
        }
        let bytes = unsafe { take_output(output) };
        if bytes.is_empty() {
            return Err("Windows returned an empty protected secret.".into());
        }
        Ok(bytes)
    }

    pub fn unprotect_bytes(cipher: &[u8]) -> Result<Vec<u8>, String> {
        let (input, _keep) = blobs(cipher);
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        drop(_keep);
        if ok == 0 {
            return Err("Windows could not unlock the stored secret.".into());
        }
        let bytes = unsafe { take_output(output) };
        if bytes.is_empty() {
            return Err("Windows returned an empty secret.".into());
        }
        Ok(bytes)
    }
}

/// Encrypt a UTF-8 secret with Windows DPAPI and return `dpapi:<base64>`.
#[cfg(target_os = "windows")]
pub fn protect(plaintext: &str) -> Result<String, String> {
    let cipher = platform::protect_bytes(plaintext.as_bytes())?;
    Ok(format!("{PREFIX}{}", STANDARD.encode(cipher)))
}

#[cfg(not(target_os = "windows"))]
pub fn protect(_plaintext: &str) -> Result<String, String> {
    Err("Protected secret storage is only available on Windows.".into())
}

/// Decrypt a `dpapi:<base64>` value created by `protect`.
#[cfg(target_os = "windows")]
pub fn unprotect(value: &str) -> Result<String, String> {
    let body = value
        .strip_prefix(PREFIX)
        .ok_or_else(|| "The stored secret is not protected.".to_string())?;
    let cipher = STANDARD
        .decode(body)
        .map_err(|_| "The stored secret is not valid.".to_string())?;
    let plain = platform::unprotect_bytes(&cipher)?;
    String::from_utf8(plain).map_err(|_| "The stored secret is not valid text.".to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn unprotect(_value: &str) -> Result<String, String> {
    Err("Protected secret storage is only available on Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "windows")]
    fn roundtrips_with_dpapi_and_hides_plaintext() {
        let secret = "brave-test-key-12345";
        let protected = protect(secret).expect("protect");
        assert!(is_protected(&protected));
        assert!(!protected.contains(secret));
        assert_eq!(unprotect(&protected).unwrap(), secret);
    }

    #[test]
    fn rejects_non_protected_or_corrupt_values() {
        assert!(unprotect("plain-text").is_err());
        assert!(unprotect("dpapi:not-base64!!").is_err());
    }
}
