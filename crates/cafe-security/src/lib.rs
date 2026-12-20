pub mod activation;
pub mod anchors;
pub mod backup;
pub mod clock;
pub mod hardware;
pub mod license;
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
    #[error("backup encryption/verification failed: {0}")]
    BackupCrypto(String),
}
