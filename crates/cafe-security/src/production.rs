use crate::SecurityError;
use subtle::ConstantTimeEq;

fn ct_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

pub fn assert_safe_production_config(
    is_production: bool,
    secret_key: &str,
    admin_default_password: Option<&str>,
) -> Result<(), SecurityError> {
    if !is_production {
        return Ok(());
    }

    let trimmed = secret_key.trim();
    if trimmed.is_empty()
        || trimmed.len() < 32
        || ct_eq(trimmed, "CHANGE_ME_TO_LONG_RANDOM")
        || ct_eq(trimmed, "replace-with-64-char-random-secret-in-production")
    {
        return Err(SecurityError::InsecureProductionConfig(
            "CAFE_SECRET_KEY must be a random secret of at least 32 characters in production"
                .to_string(),
        ));
    }

    if let Some(pwd) = admin_default_password {
        let p = pwd.trim();
        if ct_eq(p, "admin123") || ct_eq(p, "change-me-before-production") {
            return Err(SecurityError::InsecureProductionConfig(
                "ADMIN_DEFAULT_PASSWORD cannot use a built-in default in production".to_string(),
            ));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_default_secrets_in_production_and_allows_in_dev() {
        assert!(assert_safe_production_config(false, "short", Some("admin123")).is_ok());
        assert!(assert_safe_production_config(
            true,
            "CHANGE_ME_TO_LONG_RANDOM",
            Some("StrongPwd#2026")
        )
        .is_err());
        assert!(assert_safe_production_config(
            true,
            "this-is-a-very-strong-production-secret-key-64-chars-long-ok",
            Some("admin123")
        )
        .is_err());
        assert!(assert_safe_production_config(
            true,
            "this-is-a-very-strong-production-secret-key-64-chars-long-ok",
            Some("StrongUniqueAdminPwd#2026")
        )
        .is_ok());
    }
}
