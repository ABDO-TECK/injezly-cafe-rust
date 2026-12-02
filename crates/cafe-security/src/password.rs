use crate::SecurityError;
use argon2::password_hash::{rand_core::OsRng, PasswordHash, SaltString};
use argon2::{Argon2, PasswordHasher, PasswordVerifier};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerifyOutcome {
    pub valid: bool,
    pub needs_rehash: bool,
}

pub fn hash_password(plain: &str) -> Result<String, SecurityError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(plain.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| SecurityError::PasswordHash(e.to_string()))
}

/// Verifies Argon2id hashes and transparently supports legacy Laravel `$2y$` bcrypt hashes.
pub fn verify_password(plain: &str, stored_hash: &str) -> Result<VerifyOutcome, SecurityError> {
    if stored_hash.starts_with("$argon2") {
        let parsed = PasswordHash::new(stored_hash)
            .map_err(|e| SecurityError::PasswordHash(e.to_string()))?;
        let valid = Argon2::default()
            .verify_password(plain.as_bytes(), &parsed)
            .is_ok();
        return Ok(VerifyOutcome {
            valid,
            needs_rehash: false,
        });
    }

    if stored_hash.starts_with("$2y$")
        || stored_hash.starts_with("$2a$")
        || stored_hash.starts_with("$2b$")
    {
        let valid = bcrypt::verify(plain, stored_hash).unwrap_or(false);
        return Ok(VerifyOutcome {
            valid,
            needs_rehash: valid,
        });
    }

    Ok(VerifyOutcome {
        valid: false,
        needs_rehash: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_verifies_argon2id() {
        let hash = hash_password("StrongPass#2026").expect("hash");
        assert!(hash.starts_with("$argon2id$"));

        let ok = verify_password("StrongPass#2026", &hash).expect("verify");
        assert_eq!(
            ok,
            VerifyOutcome {
                valid: true,
                needs_rehash: false,
            }
        );

        let bad = verify_password("WrongPass", &hash).expect("verify");
        assert_eq!(
            bad,
            VerifyOutcome {
                valid: false,
                needs_rehash: false,
            }
        );
    }

    #[test]
    fn verifies_legacy_laravel_2y_bcrypt_and_flags_rehash() {
        let legacy = bcrypt::hash("admin123", 4).expect("bcrypt hash");
        let legacy_2y = legacy.replacen("$2b$", "$2y$", 1);

        let outcome = verify_password("admin123", &legacy_2y).expect("verify");
        assert_eq!(
            outcome,
            VerifyOutcome {
                valid: true,
                needs_rehash: true,
            }
        );
    }
}
