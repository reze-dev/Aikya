use serde::{Deserialize, Serialize};
use std::fmt;

use crate::error::{DomainError, DomainResult};

/// Supported language toolchain adapters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolchainKind {
    Rust,
    Zig,
    Go,
    Cpp,
    Python,
    Generic,
}

impl ToolchainKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Zig => "zig",
            Self::Go => "go",
            Self::Cpp => "cpp",
            Self::Python => "python",
            Self::Generic => "generic",
        }
    }

    pub fn parse(value: &str) -> DomainResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "rust" => Ok(Self::Rust),
            "zig" => Ok(Self::Zig),
            "go" => Ok(Self::Go),
            "cpp" | "c++" | "c" => Ok(Self::Cpp),
            "python" | "py" => Ok(Self::Python),
            "generic" | "general" => Ok(Self::Generic),
            other => Err(DomainError::Validation(format!(
                "unsupported toolchain kind `{other}`"
            ))),
        }
    }
}

impl fmt::Display for ToolchainKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Classification of an executed workflow command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowKind {
    Build,
    Test,
    Lint,
    Format,
    Check,
    Doc,
    Run,
    Custom,
}

impl WorkflowKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Build => "build",
            Self::Test => "test",
            Self::Lint => "lint",
            Self::Format => "format",
            Self::Check => "check",
            Self::Doc => "doc",
            Self::Run => "run",
            Self::Custom => "custom",
        }
    }

    pub fn parse(value: &str) -> DomainResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "build" => Ok(Self::Build),
            "test" => Ok(Self::Test),
            "lint" => Ok(Self::Lint),
            "format" | "fmt" => Ok(Self::Format),
            "check" => Ok(Self::Check),
            "doc" => Ok(Self::Doc),
            "run" => Ok(Self::Run),
            "custom" => Ok(Self::Custom),
            other => Err(DomainError::Validation(format!(
                "unknown workflow kind `{other}`"
            ))),
        }
    }
}

impl fmt::Display for WorkflowKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Lifecycle status of a single workflow execution record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionStatus {
    Running,
    Succeeded,
    Failed,
    TimedOut,
    Cancelled,
}

impl ExecutionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::TimedOut => "timed_out",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(value: &str) -> DomainResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "running" => Ok(Self::Running),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "timed_out" => Ok(Self::TimedOut),
            "cancelled" | "canceled" => Ok(Self::Cancelled),
            other => Err(DomainError::Validation(format!(
                "unknown execution status `{other}`"
            ))),
        }
    }

    pub fn is_terminal(&self) -> bool {
        !matches!(self, Self::Running)
    }

    pub fn can_transition_to(&self, next: Self) -> bool {
        matches!(
            (self, next),
            (
                Self::Running,
                Self::Succeeded | Self::Failed | Self::TimedOut | Self::Cancelled
            )
        )
    }
}

impl fmt::Display for ExecutionStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// State Machine 4: WorkflowExecution entity capturing one synchronous command run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowExecution {
    pub id: String,
    pub workflow_kind: WorkflowKind,
    pub toolchain: ToolchainKind,
    pub command_argv: Vec<String>,
    pub cwd: String,
    pub status: ExecutionStatus,
    pub exit_code: Option<i32>,
    pub duration_ms: Option<u64>,
    pub phase_id: Option<String>,
    pub work_item_id: Option<String>,
    pub output_excerpt: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

impl WorkflowExecution {
    pub fn validate(&self) -> DomainResult<()> {
        if self.id.trim().is_empty() {
            return Err(DomainError::Validation(
                "workflow execution id must not be empty".to_string(),
            ));
        }
        if self.command_argv.is_empty() {
            return Err(DomainError::Validation(
                "workflow execution command_argv must not be empty".to_string(),
            ));
        }
        if self.command_argv.iter().any(|arg| arg.contains('\0')) {
            return Err(DomainError::Validation(
                "workflow execution argv must not contain NUL bytes".to_string(),
            ));
        }
        if self.cwd.trim().is_empty() || self.cwd.contains('\0') {
            return Err(DomainError::Validation(
                "workflow execution cwd must be non-empty and free of NUL bytes".to_string(),
            ));
        }
        if self.status.is_terminal() && self.finished_at.is_none() {
            return Err(DomainError::Validation(
                "terminal workflow execution must record finished_at timestamp".to_string(),
            ));
        }
        if self.status == ExecutionStatus::Running && self.finished_at.is_some() {
            return Err(DomainError::Validation(
                "running workflow execution must not record finished_at timestamp".to_string(),
            ));
        }
        Ok(())
    }

    pub fn complete(
        &mut self,
        status: ExecutionStatus,
        exit_code: Option<i32>,
        duration_ms: u64,
        finished_at: i64,
        output_excerpt: String,
    ) -> DomainResult<()> {
        if !status.is_terminal() || !self.status.can_transition_to(status) {
            return Err(DomainError::InvalidStateTransition {
                entity: format!("workflow_execution:{}", self.id),
                from: self.status.to_string(),
                to: status.to_string(),
            });
        }
        self.status = status;
        self.exit_code = exit_code;
        self.duration_ms = Some(duration_ms);
        self.finished_at = Some(finished_at);
        self.output_excerpt = output_excerpt;
        Ok(())
    }
}
