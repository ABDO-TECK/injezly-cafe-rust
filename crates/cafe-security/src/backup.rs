use crate::SecurityError;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::password_hash::rand_core::{OsRng, RngCore};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

const BACKUP_MAGIC: &[u8; 8] = b"INJZBK01";
const SECRET_PREFIX: &str = "INJZSEC1:";
const NONCE_LEN: usize = 12;

pub fn derive_backup_key(secret: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(secret.as_bytes());
    hasher.update(b"|injezly-backup-v1");
    let digest = hasher.finalize();
    let mut key = [0u8; 32];
    key.copy_from_slice(&digest);
    key
}

fn derive_secret_key(master: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(master.as_bytes());
    hasher.update(b"|injezly-secret-v1");
    let digest = hasher.finalize();
    let mut key = [0u8; 32];
    key.copy_from_slice(&digest);
    key
}

pub fn encrypt_secret_string(
    plaintext: &str,
    master_secret: &str,
) -> Result<String, SecurityError> {
    let key = derive_secret_key(master_secret);
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|e| SecurityError::BackupCrypto(format!("cipher init failed: {e}")))?;

    let mut nonce_bytes = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(nonce, plaintext.as_bytes())
        .map_err(|e| SecurityError::BackupCrypto(format!("secret encrypt failed: {e}")))?;

    let mut combined = Vec::with_capacity(NONCE_LEN + ciphertext.len());
    combined.extend_from_slice(&nonce_bytes);
    combined.extend_from_slice(&ciphertext);
    Ok(format!("{SECRET_PREFIX}{}", hex::encode(combined)))
}

pub fn decrypt_secret_string(encoded: &str, master_secret: &str) -> Result<String, SecurityError> {
    let hex_body = encoded
        .trim()
        .strip_prefix(SECRET_PREFIX)
        .ok_or_else(|| SecurityError::BackupCrypto("ترويسة السر المشفّر غير صالحة".to_string()))?;
    let raw = hex::decode(hex_body)
        .map_err(|_| SecurityError::BackupCrypto("تعذر فك ترميز السر المشفّر".to_string()))?;
    if raw.len() <= NONCE_LEN {
        return Err(SecurityError::BackupCrypto(
            "السر المشفّر غير مكتمل أو تالف".to_string(),
        ));
    }

    let nonce = Nonce::from_slice(&raw[..NONCE_LEN]);
    let ciphertext = &raw[NONCE_LEN..];
    let key = derive_secret_key(master_secret);
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|e| SecurityError::BackupCrypto(format!("cipher init failed: {e}")))?;
    let pt = cipher.decrypt(nonce, ciphertext).map_err(|_| {
        SecurityError::BackupCrypto("فشل فك تشفير السر أو تغيّر مفتاح التشفير".to_string())
    })?;
    String::from_utf8(pt)
        .map_err(|_| SecurityError::BackupCrypto("السر المفكوك ليس نصاً صالحاً".to_string()))
}

pub fn mask_secret_preview(raw: &str) -> String {
    let trimmed = raw.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() < 8 {
        return "••••••".to_string();
    }
    let prefix: String = chars[..4].iter().collect();
    let suffix: String = chars[chars.len() - 3..].iter().collect();
    format!("{prefix}••••{suffix}")
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

pub fn verify_sha256_constant_time(data: &[u8], expected_hex: &str) -> bool {
    let actual = sha256_hex(data);
    let normalized = expected_hex.trim().to_ascii_lowercase();
    actual.len() == normalized.len() && bool::from(actual.as_bytes().ct_eq(normalized.as_bytes()))
}

pub fn encrypt_backup_payload(plaintext: &[u8], secret: &str) -> Result<Vec<u8>, SecurityError> {
    let key = derive_backup_key(secret);
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|e| SecurityError::BackupCrypto(format!("cipher init failed: {e}")))?;

    let mut nonce_bytes = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|e| SecurityError::BackupCrypto(format!("encrypt failed: {e}")))?;

    let mut out = Vec::with_capacity(BACKUP_MAGIC.len() + NONCE_LEN + ciphertext.len());
    out.extend_from_slice(BACKUP_MAGIC);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

pub fn decrypt_backup_payload(encrypted: &[u8], secret: &str) -> Result<Vec<u8>, SecurityError> {
    let header_len = BACKUP_MAGIC.len() + NONCE_LEN;
    if encrypted.len() < header_len {
        return Err(SecurityError::BackupCrypto(
            "ملف النسخة الاحتياطية غير مكتمل أو تالف".to_string(),
        ));
    }

    if &encrypted[..BACKUP_MAGIC.len()] != BACKUP_MAGIC {
        return Err(SecurityError::BackupCrypto(
            "ترويسة ملف النسخة الاحتياطية غير صالحة".to_string(),
        ));
    }

    let nonce_start = BACKUP_MAGIC.len();
    let nonce_end = nonce_start + NONCE_LEN;
    let nonce = Nonce::from_slice(&encrypted[nonce_start..nonce_end]);
    let ciphertext = &encrypted[nonce_end..];

    let key = derive_backup_key(secret);
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|e| SecurityError::BackupCrypto(format!("cipher init failed: {e}")))?;

    cipher.decrypt(nonce, ciphertext).map_err(|_| {
        SecurityError::BackupCrypto(
            "فشل فك تشفير النسخة الاحتياطية أو تم العبث بمحتواها".to_string(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypts_and_decrypts_roundtrip_with_distinct_nonces() {
        let secret = "test-master-secret";
        let payload = br#"{"cafe":"injezly","total":150}"#;

        let enc_a = encrypt_backup_payload(payload, secret).expect("encrypt a");
        let enc_b = encrypt_backup_payload(payload, secret).expect("encrypt b");

        assert_ne!(enc_a, enc_b);
        assert!(enc_a.starts_with(BACKUP_MAGIC));

        let dec_a = decrypt_backup_payload(&enc_a, secret).expect("decrypt a");
        assert_eq!(dec_a, payload);
    }

    #[test]
    fn rejects_wrong_key_or_tampered_ciphertext() {
        let payload = br#"{"snapshot":true}"#;
        let mut encrypted = encrypt_backup_payload(payload, "correct-secret").expect("encrypt");

        assert!(decrypt_backup_payload(&encrypted, "wrong-secret").is_err());

        let last = encrypted.len() - 1;
        encrypted[last] ^= 0xFF;
        assert!(decrypt_backup_payload(&encrypted, "correct-secret").is_err());
    }

    #[test]
    fn sha256_constant_time_verification_works() {
        let data = b"injezly-backup-integrity";
        let hex_digest = sha256_hex(data);
        assert!(verify_sha256_constant_time(
            data,
            &hex_digest.to_uppercase()
        ));
        assert!(!verify_sha256_constant_time(b"tampered", &hex_digest));
    }

    #[test]
    fn secret_string_encrypt_decrypt_roundtrip_and_mask() {
        let master = "secret-master-key-xyz";
        let api_key = "AIzaSyExampleKeyValue123456";
        let enc_a = encrypt_secret_string(api_key, master).expect("encrypt a");
        let enc_b = encrypt_secret_string(api_key, master).expect("encrypt b");

        assert!(enc_a.starts_with(SECRET_PREFIX));
        assert_ne!(enc_a, enc_b);
        assert!(!enc_a.contains(api_key));

        let dec = decrypt_secret_string(&enc_a, master).expect("decrypt");
        assert_eq!(dec, api_key);
        assert!(decrypt_secret_string(&enc_a, "wrong-master").is_err());

        let mut tampered = enc_a.clone();
        let last = tampered.pop().expect("non empty");
        tampered.push(if last == '0' { '1' } else { '0' });
        assert!(decrypt_secret_string(&tampered, master).is_err());

        assert_eq!(mask_secret_preview(api_key), "AIza••••456");
        assert_eq!(mask_secret_preview("short"), "••••••");
    }
}
