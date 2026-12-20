use crate::hardware::HardwareFingerprint;
use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::Path;

pub const ANCHOR_FILENAME: &str = ".lic_anchor";
const ANCHOR_MAGIC: &[u8; 4] = b"INJA";
const NONCE_LEN: usize = 12;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalLicenseAnchor {
    pub machine_code: String,
    pub trial_started_unix: Option<i64>,
    pub max_seen_utc: i64,
    #[serde(default)]
    pub used_key_ids: Vec<u32>,
    #[serde(default)]
    pub active_plan: String,
    #[serde(default)]
    pub active_expires_unix: Option<i64>,
}

impl LocalLicenseAnchor {
    pub fn merge(a: LocalLicenseAnchor, b: LocalLicenseAnchor) -> LocalLicenseAnchor {
        let trial_started_unix = match (a.trial_started_unix, b.trial_started_unix) {
            (Some(x), Some(y)) => Some(x.min(y)),
            (Some(x), None) => Some(x),
            (None, Some(y)) => Some(y),
            (None, None) => None,
        };
        let max_seen_utc = a.max_seen_utc.max(b.max_seen_utc);
        let mut keys = BTreeSet::new();
        for k in a.used_key_ids.into_iter().chain(b.used_key_ids) {
            keys.insert(k);
        }
        let (active_plan, active_expires_unix) = if a.max_seen_utc >= b.max_seen_utc {
            (a.active_plan, a.active_expires_unix)
        } else {
            (b.active_plan, b.active_expires_unix)
        };
        LocalLicenseAnchor {
            machine_code: if !a.machine_code.is_empty() {
                a.machine_code
            } else {
                b.machine_code
            },
            trial_started_unix,
            max_seen_utc,
            used_key_ids: keys.into_iter().collect(),
            active_plan,
            active_expires_unix,
        }
    }
}

fn derive_anchor_key(hw_digest: &[u8; 32]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"INJEZLY-ANCHOR-V2|");
    hasher.update(hw_digest);
    let out = hasher.finalize();
    let mut key = [0u8; 32];
    key.copy_from_slice(&out);
    key
}

pub fn encrypt_anchor(anchor: &LocalLicenseAnchor, hw_digest: &[u8; 32]) -> Option<Vec<u8>> {
    let plaintext = serde_json::to_vec(anchor).ok()?;
    let key = derive_anchor_key(hw_digest);
    let cipher = Aes256Gcm::new_from_slice(&key).ok()?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce_bytes);
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_ref())
        .ok()?;
    let mut out = Vec::with_capacity(4 + NONCE_LEN + ct.len());
    out.extend_from_slice(ANCHOR_MAGIC);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ct);
    Some(out)
}

pub fn decrypt_anchor(blob: &[u8], hw_digest: &[u8; 32]) -> Option<LocalLicenseAnchor> {
    if blob.len() <= 4 + NONCE_LEN || &blob[..4] != ANCHOR_MAGIC {
        return None;
    }
    let nonce_bytes = &blob[4..4 + NONCE_LEN];
    let ct = &blob[4 + NONCE_LEN..];
    let key = derive_anchor_key(hw_digest);
    let cipher = Aes256Gcm::new_from_slice(&key).ok()?;
    let pt = cipher.decrypt(Nonce::from_slice(nonce_bytes), ct).ok()?;
    serde_json::from_slice(&pt).ok()
}

#[cfg(windows)]
mod win_dpapi {
    use std::ptr;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_BINARY, REG_OPTION_NON_VOLATILE,
    };

    const SUBKEY: &str = "Software\\InjezlyCafe\0";
    const VALUE_NAME: &str = "AnchorV2\0";

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn dpapi_protect(data: &[u8]) -> Option<Vec<u8>> {
        let input = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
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
        if ok == 0 || output.pbData.is_null() {
            return None;
        }
        let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
        let res = slice.to_vec();
        unsafe {
            LocalFree(output.pbData as _);
        }
        Some(res)
    }

    fn dpapi_unprotect(data: &[u8]) -> Option<Vec<u8>> {
        let input = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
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
        if ok == 0 || output.pbData.is_null() {
            return None;
        }
        let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
        let res = slice.to_vec();
        unsafe {
            LocalFree(output.pbData as _);
        }
        Some(res)
    }

    pub fn read_registry_anchor() -> Option<Vec<u8>> {
        let subkey = to_wide_null(SUBKEY);
        let value = to_wide_null(VALUE_NAME);
        let mut hkey: HKEY = ptr::null_mut();
        let rc =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
        if rc != 0 || hkey.is_null() {
            return None;
        }
        let mut reg_type: u32 = 0;
        let mut len: u32 = 0;
        let rc1 = unsafe {
            RegQueryValueExW(
                hkey,
                value.as_ptr(),
                ptr::null_mut(),
                &mut reg_type,
                ptr::null_mut(),
                &mut len,
            )
        };
        if rc1 != 0 || reg_type != REG_BINARY || len == 0 || len > 65536 {
            unsafe {
                RegCloseKey(hkey);
            }
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        let rc2 = unsafe {
            RegQueryValueExW(
                hkey,
                value.as_ptr(),
                ptr::null_mut(),
                &mut reg_type,
                buf.as_mut_ptr(),
                &mut len,
            )
        };
        unsafe {
            RegCloseKey(hkey);
        }
        if rc2 != 0 {
            return None;
        }
        buf.truncate(len as usize);
        dpapi_unprotect(&buf)
    }

    pub fn write_registry_anchor(payload: &[u8]) {
        let Some(protected) = dpapi_protect(payload) else {
            return;
        };
        let subkey = to_wide_null(SUBKEY);
        let value = to_wide_null(VALUE_NAME);
        let mut hkey: HKEY = ptr::null_mut();
        let rc = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                ptr::null_mut(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                ptr::null(),
                &mut hkey,
                ptr::null_mut(),
            )
        };
        if rc != 0 || hkey.is_null() {
            return;
        }
        let _ = unsafe {
            RegSetValueExW(
                hkey,
                value.as_ptr(),
                0,
                REG_BINARY,
                protected.as_ptr(),
                protected.len() as u32,
            )
        };
        unsafe {
            RegCloseKey(hkey);
        }
    }

    pub fn set_file_hidden(path: &std::path::Path) {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN};
        let wide: Vec<u16> = OsStr::new(path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            SetFileAttributesW(wide.as_ptr(), FILE_ATTRIBUTE_HIDDEN);
        }
    }
}

pub fn read_merged_external_anchors(
    data_dir: &Path,
    fp: &HardwareFingerprint,
) -> Option<LocalLicenseAnchor> {
    let mut merged: Option<LocalLicenseAnchor> = None;

    let file_path = data_dir.join(ANCHOR_FILENAME);
    if let Ok(bytes) = std::fs::read(&file_path) {
        if let Some(decoded) = decrypt_anchor(&bytes, &fp.hw_digest) {
            if decoded.machine_code == fp.machine_code {
                merged = Some(decoded);
            }
        }
    }

    #[cfg(windows)]
    {
        if let Some(bytes) = win_dpapi::read_registry_anchor() {
            if let Some(decoded) = decrypt_anchor(&bytes, &fp.hw_digest) {
                if decoded.machine_code == fp.machine_code {
                    merged = Some(match merged {
                        Some(prev) => LocalLicenseAnchor::merge(prev, decoded),
                        None => decoded,
                    });
                }
            }
        }
    }

    merged
}

pub fn write_external_anchors(
    data_dir: &Path,
    fp: &HardwareFingerprint,
    anchor: &LocalLicenseAnchor,
) {
    let merged = match read_merged_external_anchors(data_dir, fp) {
        Some(prev) => LocalLicenseAnchor::merge(prev, anchor.clone()),
        None => anchor.clone(),
    };
    let Some(blob) = encrypt_anchor(&merged, &fp.hw_digest) else {
        return;
    };

    let _ = std::fs::create_dir_all(data_dir);
    let file_path = data_dir.join(ANCHOR_FILENAME);
    let _ = std::fs::write(&file_path, &blob);

    #[cfg(windows)]
    {
        win_dpapi::set_file_hidden(&file_path);
        win_dpapi::write_registry_anchor(&blob);
    }
}

/// Resets `max_seen_utc` in external anchors after a verified one-time `CLK2-...` support unlock,
/// while preserving `trial_started_unix` and appending the consumed `unlock_key_id`.
pub fn reset_external_anchors_clock(
    data_dir: &Path,
    fp: &HardwareFingerprint,
    new_max_seen_utc: i64,
    unlock_key_id: u32,
) {
    let mut updated =
        read_merged_external_anchors(data_dir, fp).unwrap_or_else(|| LocalLicenseAnchor {
            machine_code: fp.machine_code.clone(),
            ..Default::default()
        });
    updated.machine_code = fp.machine_code.clone();
    updated.max_seen_utc = new_max_seen_utc;
    if !updated.used_key_ids.contains(&unlock_key_id) {
        updated.used_key_ids.push(unlock_key_id);
        updated.used_key_ids.sort_unstable();
    }
    let Some(blob) = encrypt_anchor(&updated, &fp.hw_digest) else {
        return;
    };
    let _ = std::fs::create_dir_all(data_dir);
    let file_path = data_dir.join(ANCHOR_FILENAME);
    let _ = std::fs::write(&file_path, &blob);
    #[cfg(windows)]
    {
        win_dpapi::set_file_hidden(&file_path);
        win_dpapi::write_registry_anchor(&blob);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_encrypt_decrypt_and_merge_preserves_earliest_trial_and_latest_time() {
        let digest = [42u8; 32];
        let a = LocalLicenseAnchor {
            machine_code: "MC-1111-2222-3333-4444".to_string(),
            trial_started_unix: Some(1_700_000_000),
            max_seen_utc: 1_700_100_000,
            used_key_ids: vec![1, 2],
            active_plan: "trial_14d".to_string(),
            active_expires_unix: Some(1_701_209_600),
        };
        let b = LocalLicenseAnchor {
            machine_code: "MC-1111-2222-3333-4444".to_string(),
            trial_started_unix: Some(1_700_500_000),
            max_seen_utc: 1_700_900_000,
            used_key_ids: vec![2, 3],
            active_plan: "1m".to_string(),
            active_expires_unix: Some(1_703_500_000),
        };
        let blob = encrypt_anchor(&a, &digest).expect("encrypt");
        let dec = decrypt_anchor(&blob, &digest).expect("decrypt");
        assert_eq!(dec, a);

        let wrong_digest = [7u8; 32];
        assert!(decrypt_anchor(&blob, &wrong_digest).is_none());

        let merged = LocalLicenseAnchor::merge(a, b);
        assert_eq!(merged.trial_started_unix, Some(1_700_000_000));
        assert_eq!(merged.max_seen_utc, 1_700_900_000);
        assert_eq!(merged.used_key_ids, vec![1, 2, 3]);
        assert_eq!(merged.active_plan, "1m");
    }
}
