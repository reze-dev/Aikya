use thiserror::Error;

/// Canonical error type for zero-I/O domain operations.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DomainError {
    #[error("unsupported schema version {found}; expected {expected}")]
    UnsupportedSchemaVersion { expected: u32, found: u32 },

    #[error("invalid manifest field `{field}`: {reason}")]
    InvalidManifest { field: String, reason: String },

    #[error("manifest parse error: {0}")]
    ManifestParse(String),

    #[error("template parse error: {0}")]
    TemplateParse(String),

    #[error("invalid template `{template}`: {reason}")]
    InvalidTemplate { template: String, reason: String },

    #[error("unknown template `{0}`")]
    UnknownTemplate(String),

    #[error("unknown phase `{0}`")]
    UnknownPhase(String),

    #[error("unknown transition `{0}` from phase `{1}`")]
    UnknownTransition(String, String),

    #[error("lifecycle gate blocked transition `{transition}`: {reasons:?}")]
    GateBlocked {
        transition: String,
        reasons: Vec<String>,
    },

    #[error("work item `{0}` cannot depend on itself")]
    SelfDependency(String),

    #[error("dependency cycle detected: {0}")]
    DependencyCycle(String),

    #[error("invalid state transition on `{entity}` from `{from}` to `{to}`")]
    InvalidStateTransition {
        entity: String,
        from: String,
        to: String,
    },

    #[error("validation error: {0}")]
    Validation(String),
}

pub type DomainResult<T> = Result<T, DomainError>;
