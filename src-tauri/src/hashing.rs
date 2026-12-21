//! Cryptographic helpers backed by Windows CNG (BCrypt): SHA-256 and random
//! UUID v4 generation. No custom cryptography is implemented here.

/// Lowercase hexadecimal SHA-256 of a byte slice.
pub fn sha256_hex(data: &[u8]) -> Result<String, String> {
    let digest = platform::sha256_stream(&[data])?;
    Ok(to_hex(&digest))
}

/// Lowercase hexadecimal SHA-256 of a file, read in 64 KiB chunks.
pub fn sha256_file(path: &std::path::Path) -> Result<String, String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(|error| format!("open file: {error}"))?;
    let mut buffer = vec![0u8; 64 * 1024];
    let mut ctx = platform::Sha256::new()?;
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("read file: {error}"))?;
        if read == 0 {
            break;
        }
        ctx.update(&buffer[..read])?;
    }
    Ok(to_hex(&ctx.finish()?))
}

/// Random UUID version 4 in the standard 8-4-4-4-12 format.
pub fn uuid_v4() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    platform::random_bytes(&mut bytes)?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = to_hex(&bytes);
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    ))
}

fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

#[cfg(target_os = "windows")]
mod platform {
    use std::ptr;

    use windows_sys::Win32::Security::Cryptography::{
        BCryptCloseAlgorithmProvider, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash,
        BCryptGenRandom, BCryptHashData, BCryptOpenAlgorithmProvider, BCRYPT_ALG_HANDLE,
        BCRYPT_HASH_HANDLE,
    };

    const SHA256_NAME: &[u16] = &[
        b'S' as u16,
        b'H' as u16,
        b'A' as u16,
        b'2' as u16,
        b'5' as u16,
        b'6' as u16,
        0,
    ];
    const USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;

    pub fn random_bytes(out: &mut [u8]) -> Result<(), String> {
        let ok = unsafe {
            BCryptGenRandom(
                ptr::null_mut(),
                out.as_mut_ptr(),
                out.len() as u32,
                USE_SYSTEM_PREFERRED_RNG,
            )
        };
        if ok < 0 {
            return Err("Windows could not generate random bytes.".into());
        }
        Ok(())
    }

    pub struct Sha256 {
        algorithm: BCRYPT_ALG_HANDLE,
        hash: BCRYPT_HASH_HANDLE,
    }

    impl Sha256 {
        pub fn new() -> Result<Self, String> {
            let mut algorithm: BCRYPT_ALG_HANDLE = ptr::null_mut();
            let status = unsafe {
                BCryptOpenAlgorithmProvider(
                    &mut algorithm,
                    SHA256_NAME.as_ptr(),
                    ptr::null(),
                    0,
                )
            };
            if status < 0 {
                return Err("Windows could not open the SHA-256 provider.".into());
            }
            let mut hash: BCRYPT_HASH_HANDLE = ptr::null_mut();
            let status = unsafe {
                BCryptCreateHash(algorithm, &mut hash, ptr::null_mut(), 0, ptr::null_mut(), 0, 0)
            };
            if status < 0 {
                unsafe { BCryptCloseAlgorithmProvider(algorithm, 0) };
                return Err("Windows could not start a SHA-256 hash.".into());
            }
            Ok(Self { algorithm, hash })
        }

        pub fn update(&mut self, data: &[u8]) -> Result<(), String> {
            let status = unsafe {
                BCryptHashData(
                    self.hash,
                    data.as_ptr() as *mut u8,
                    data.len() as u32,
                    0,
                )
            };
            if status < 0 {
                return Err("Windows could not hash the data.".into());
            }
            Ok(())
        }

        pub fn finish(self) -> Result<[u8; 32], String> {
            let mut out = [0u8; 32];
            let status = unsafe { BCryptFinishHash(self.hash, out.as_mut_ptr(), 32, 0) };
            if status < 0 {
                return Err("Windows could not finish the SHA-256 hash.".into());
            }
            Ok(out)
        }
    }

    impl Drop for Sha256 {
        fn drop(&mut self) {
            unsafe {
                if !self.hash.is_null() {
                    BCryptDestroyHash(self.hash);
                }
                if !self.algorithm.is_null() {
                    BCryptCloseAlgorithmProvider(self.algorithm, 0);
                }
            }
        }
    }

    pub fn sha256_stream(chunks: &[&[u8]]) -> Result<[u8; 32], String> {
        let mut ctx = Sha256::new()?;
        for chunk in chunks {
            ctx.update(chunk)?;
        }
        ctx.finish()
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    pub fn random_bytes(_out: &mut [u8]) -> Result<(), String> {
        Err("Cryptographic helpers are only available on Windows.".into())
    }
    pub struct Sha256;
    impl Sha256 {
        pub fn new() -> Result<Self, String> {
            Err("Cryptographic helpers are only available on Windows.".into())
        }
        pub fn update(&mut self, _data: &[u8]) -> Result<(), String> {
            Err("Cryptographic helpers are only available on Windows.".into())
        }
        pub fn finish(self) -> Result<[u8; 32], String> {
            Err("Cryptographic helpers are only available on Windows.".into())
        }
    }
    pub fn sha256_stream(_chunks: &[&[u8]]) -> Result<[u8; 32], String> {
        Err("Cryptographic helpers are only available on Windows.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(b"").unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc").unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn uuid_has_version_four_and_variant_bits() {
        let id = uuid_v4().unwrap();
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4");
        assert!(matches!(&id[19..20], "8" | "9" | "a" | "b"));
        assert_ne!(id, uuid_v4().unwrap());
    }
}
