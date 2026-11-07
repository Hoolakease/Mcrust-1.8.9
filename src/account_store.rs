//! User-bound Windows DPAPI storage for IAS account refresh credentials.
use crate::auth::{RefreshCredential, Session};
use anyhow::Result;
use base64::Engine;
use std::path::Path;
#[derive(serde::Serialize, serde::Deserialize)]
struct Record {
    name: String,
    uuid: String,
    sealed: String,
}
pub fn save(path: &Path, sessions: &[Session]) -> Result<()> {
    let mut records = Vec::new();
    for session in sessions {
        if let Some(credential) = &session.credential {
            let secret = serde_json::to_vec(credential)?;
            let encrypted = protect(&secret, false)?;
            records.push(Record {
                name: session.name.clone(),
                uuid: session.uuid.clone(),
                sealed: base64::engine::general_purpose::STANDARD.encode(encrypted),
            });
        }
    }
    std::fs::write(path, serde_json::to_vec_pretty(&records)?)?;
    Ok(())
}
pub fn load(path: &Path) -> Result<Vec<Session>> {
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let records: Vec<Record> = serde_json::from_slice(&std::fs::read(path)?)?;
    records
        .into_iter()
        .map(|r| {
            let encrypted = base64::engine::general_purpose::STANDARD.decode(r.sealed)?;
            let secret = protect(&encrypted, true)?;
            let credential: RefreshCredential = serde_json::from_slice(&secret)?;
            Ok(Session::restored(r.name, r.uuid, credential))
        })
        .collect()
}
#[cfg(windows)]
fn protect(data: &[u8], decrypt: bool) -> Result<Vec<u8>> {
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len().try_into()?,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // DPAPI allocates output; it is copied and released with LocalFree once.
    unsafe {
        let ok = if decrypt {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        anyhow::ensure!(
            ok != 0,
            "Windows could not unlock the saved account for this user"
        );
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}
#[cfg(not(windows))]
fn protect(_data: &[u8], _decrypt: bool) -> Result<Vec<u8>> {
    anyhow::bail!("Persistent account encryption is currently available on Windows only")
}
#[cfg(all(test, windows))]
mod tests {
    use super::*;
    #[test]
    fn dpapi_round_trip() {
        let plain = b"non-secret test credential";
        let encrypted = protect(plain, false).unwrap();
        assert_ne!(encrypted, plain);
        assert_eq!(protect(&encrypted, true).unwrap(), plain);
    }
}
