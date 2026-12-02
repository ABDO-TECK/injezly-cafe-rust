pub mod activation;
pub mod password;
pub mod production;
pub mod tokens;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum SecurityError {
    #[error("password hashing failed: {0}")]
    PasswordHash(String),
    #[error("insecure production configuration: {0}")]
    InsecureProductionConfig(String),
}
