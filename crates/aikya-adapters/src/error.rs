use aikya_domain::DomainError;
use thiserror::Error;

/// Error type for process execution, capability probes, and tool adapters.
#[derive(Debug, Error)]
pub enum AdapterError {
    #[error("domain error: {0}")]
    Domain(#[from] DomainError),

    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),

    #[error("invalid argument boundary: {0}")]
    InvalidArg(String),

    #[error("required capability `{0}` is unavailable")]
    CapabilityMissing(String),

    #[error("requested target not found: {0}")]
    NotFound(String),

    #[error("adapter command `{program}` failed with exit code {exit_code:?}: {stderr}")]
    CommandFailed {
        program: String,
        exit_code: Option<i32>,
        stderr: String,
    },

    #[error("command `{program}` timed out after {timeout_ms} ms")]
    Timeout { program: String, timeout_ms: u64 },

    #[error("policy or verification refusal: {0}")]
    PolicyRefusal(String),

    #[error("operation canceled by user")]
    UserCancelled,
}

pub type AdapterResult<T> = Result<T, AdapterError>;
