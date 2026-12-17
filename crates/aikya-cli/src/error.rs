use aikya_adapters::AdapterError;
use aikya_domain::DomainError;
use aikya_store::StoreError;
use thiserror::Error;

/// Documented AIKYA CLI exit codes aligned with architecture specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ExitCode {
    Ok = 0,
    InternalError = 1,
    InvalidInput = 2,
    NotFound = 3,
    CapabilityMissing = 4,
    AdapterFailed = 5,
    PolicyRefusal = 6,
    UserCancelled = 130,
}

impl ExitCode {
    pub fn as_i32(self) -> i32 {
        self as i32
    }
}

/// Top-level CLI error mapping domain, store, and adapter failures to stable codes.
#[derive(Debug, Error)]
pub enum CliError {
    #[error("{0}")]
    Domain(#[from] DomainError),

    #[error("{0}")]
    Store(#[from] StoreError),

    #[error("{0}")]
    Adapter(#[from] AdapterError),

    #[error("{0}")]
    Io(#[from] std::io::Error),

    #[error("{0}")]
    InvalidArgs(String),

    #[error("{0}")]
    NotFound(String),

    #[error("{0}")]
    PolicyRefusal(String),
}

impl CliError {
    pub fn exit_code(&self) -> ExitCode {
        match self {
            Self::InvalidArgs(_) => ExitCode::InvalidInput,
            Self::NotFound(_) => ExitCode::NotFound,
            Self::PolicyRefusal(_) => ExitCode::PolicyRefusal,
            Self::Io(_) => ExitCode::InternalError,
            Self::Domain(err) => domain_exit_code(err),
            Self::Store(err) => match err {
                StoreError::Domain(d) => domain_exit_code(d),
                StoreError::NotFound(_) => ExitCode::NotFound,
                StoreError::Integrity(_) => ExitCode::PolicyRefusal,
                StoreError::Invalid(_) => ExitCode::InvalidInput,
                StoreError::Sqlite(_) | StoreError::Io(_) | StoreError::Json(_) => {
                    ExitCode::InternalError
                }
            },
            Self::Adapter(err) => match err {
                AdapterError::Domain(d) => domain_exit_code(d),
                AdapterError::InvalidArg(_) => ExitCode::InvalidInput,
                AdapterError::CapabilityMissing(_) => ExitCode::CapabilityMissing,
                AdapterError::NotFound(_) => ExitCode::NotFound,
                AdapterError::CommandFailed { .. } => ExitCode::AdapterFailed,
                AdapterError::Timeout { .. } | AdapterError::PolicyRefusal(_) => {
                    ExitCode::PolicyRefusal
                }
                AdapterError::UserCancelled => ExitCode::UserCancelled,
                AdapterError::Io(_) => ExitCode::InternalError,
            },
        }
    }

    pub fn code_str(&self) -> &'static str {
        match self.exit_code() {
            ExitCode::Ok => "ok",
            ExitCode::InternalError => "internal_error",
            ExitCode::InvalidInput => "invalid_input",
            ExitCode::NotFound => "not_found",
            ExitCode::CapabilityMissing => "capability_missing",
            ExitCode::AdapterFailed => "adapter_failed",
            ExitCode::PolicyRefusal => "policy_refusal",
            ExitCode::UserCancelled => "user_cancelled",
        }
    }
}

fn domain_exit_code(err: &DomainError) -> ExitCode {
    match err {
        DomainError::UnsupportedSchemaVersion { .. }
        | DomainError::InvalidManifest { .. }
        | DomainError::ManifestParse(_)
        | DomainError::TemplateParse(_)
        | DomainError::InvalidTemplate { .. }
        | DomainError::Validation(_) => ExitCode::InvalidInput,
        DomainError::UnknownTemplate(_)
        | DomainError::UnknownPhase(_)
        | DomainError::UnknownTransition(_, _) => ExitCode::NotFound,
        DomainError::GateBlocked { .. }
        | DomainError::SelfDependency(_)
        | DomainError::DependencyCycle(_)
        | DomainError::InvalidStateTransition { .. } => ExitCode::PolicyRefusal,
    }
}
