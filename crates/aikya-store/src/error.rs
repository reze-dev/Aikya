use aikya_domain::DomainError;
use thiserror::Error;

/// Error type for SQLite persistence, backup, export, and cross-project registry operations.
#[derive(Debug, Error)]
pub enum StoreError {
    #[error("domain error: {0}")]
    Domain(#[from] DomainError),

    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("entity not found: {0}")]
    NotFound(String),

    #[error("integrity check failed: {0}")]
    Integrity(String),

    #[error("invalid store operation: {0}")]
    Invalid(String),
}

pub type StoreResult<T> = Result<T, StoreError>;
