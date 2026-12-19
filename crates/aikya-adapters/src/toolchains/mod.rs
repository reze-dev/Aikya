pub mod cpp;
pub mod go;
pub mod python;
pub mod rust;
pub mod zig;

use std::path::{Path, PathBuf};

use aikya_domain::{ToolchainKind, WorkflowKind};
use serde::{Deserialize, Serialize};

use crate::capability::find_in_path;
use crate::error::{AdapterError, AdapterResult};
use crate::process::ProcessSpec;

pub use cpp::{CppAdapter, CppBackend};
pub use go::GoAdapter;
pub use python::PythonAdapter;
pub use rust::RustAdapter;
pub use zig::ZigAdapter;

/// Declarative task discovered passively from project markers (zero command execution).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolchainTask {
    pub id: String,
    pub label: String,
    pub toolchain: ToolchainKind,
    pub workflow_kind: WorkflowKind,
    pub argv: Vec<String>,
    pub root: PathBuf,
}

/// Binary availability status for a language toolchain at a project root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolchainAvailability {
    pub kind: ToolchainKind,
    pub binary: String,
    pub available: bool,
    pub binary_path: Option<PathBuf>,
    pub provisional: bool,
}

/// Supported workflow actions mapped onto native toolchain argv.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolchainAction {
    Build,
    Test,
    Check,
    Lint,
    Format,
    Run,
    Doc,
}

impl ToolchainAction {
    pub fn as_workflow_kind(&self) -> WorkflowKind {
        match self {
            Self::Build => WorkflowKind::Build,
            Self::Test => WorkflowKind::Test,
            Self::Check => WorkflowKind::Check,
            Self::Lint => WorkflowKind::Lint,
            Self::Format => WorkflowKind::Format,
            Self::Run => WorkflowKind::Run,
            Self::Doc => WorkflowKind::Doc,
        }
    }

    pub fn parse(value: &str) -> AdapterResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "build" => Ok(Self::Build),
            "test" => Ok(Self::Test),
            "check" => Ok(Self::Check),
            "lint" => Ok(Self::Lint),
            "format" | "fmt" => Ok(Self::Format),
            "run" => Ok(Self::Run),
            "doc" => Ok(Self::Doc),
            other => Err(AdapterError::InvalidArg(format!(
                "unknown toolchain action `{other}`"
            ))),
        }
    }
}

/// Unified language toolchain boundary (passive marker detection and safe argv construction).
pub trait ToolchainAdapter: Send + Sync {
    fn kind(&self) -> ToolchainKind;
    fn primary_binary(&self) -> &'static str;
    fn markers(&self) -> &'static [&'static str];
    fn is_provisional(&self) -> bool {
        false
    }
    fn active_binary(&self, _root: &Path) -> &'static str {
        self.primary_binary()
    }
    fn detect(&self, root: &Path) -> bool;
    fn discover_tasks(&self, root: &Path) -> AdapterResult<Vec<ToolchainTask>>;
    fn build_command(
        &self,
        root: &Path,
        action: ToolchainAction,
        target: Option<&str>,
        extra_args: &[String],
    ) -> AdapterResult<ProcessSpec>;
    fn init_command(&self, root: &Path, project_name: Option<&str>) -> AdapterResult<ProcessSpec>;
    fn check_availability(&self, root: &Path) -> ToolchainAvailability {
        let bin = self.active_binary(root);
        let path = find_in_path(bin);
        ToolchainAvailability {
            kind: self.kind(),
            binary: bin.to_string(),
            available: path.is_some(),
            binary_path: path,
            provisional: self.is_provisional(),
        }
    }
}

/// Return all five language toolchain adapters in deterministic priority order.
pub fn all_toolchain_adapters() -> Vec<Box<dyn ToolchainAdapter>> {
    vec![
        Box::new(RustAdapter),
        Box::new(ZigAdapter),
        Box::new(GoAdapter),
        Box::new(CppAdapter),
        Box::new(PythonAdapter),
    ]
}

/// Look up the concrete adapter for a given `ToolchainKind`.
pub fn adapter_for(kind: ToolchainKind) -> AdapterResult<Box<dyn ToolchainAdapter>> {
    match kind {
        ToolchainKind::Rust => Ok(Box::new(RustAdapter)),
        ToolchainKind::Zig => Ok(Box::new(ZigAdapter)),
        ToolchainKind::Go => Ok(Box::new(GoAdapter)),
        ToolchainKind::Cpp => Ok(Box::new(CppAdapter)),
        ToolchainKind::Python => Ok(Box::new(PythonAdapter)),
        ToolchainKind::Generic => Err(AdapterError::InvalidArg(
            "generic toolchain has no language adapter".to_string(),
        )),
    }
}

/// Detect all matching language toolchains at `root` in deterministic priority order (fixes D-08).
pub fn detect_toolchains(root: &Path) -> Vec<ToolchainKind> {
    all_toolchain_adapters()
        .into_iter()
        .filter(|adapter| adapter.detect(root))
        .map(|adapter| adapter.kind())
        .collect()
}

/// Check binary availability for every detected toolchain at `root`.
pub fn detect_toolchain_availability(root: &Path) -> Vec<ToolchainAvailability> {
    all_toolchain_adapters()
        .into_iter()
        .filter(|adapter| adapter.detect(root))
        .map(|adapter| adapter.check_availability(root))
        .collect()
}

/// Discover all passive tasks across detected toolchains at `root`.
pub fn discover_all_tasks(root: &Path) -> AdapterResult<Vec<ToolchainTask>> {
    let mut tasks = Vec::new();
    for adapter in all_toolchain_adapters() {
        tasks.extend(adapter.discover_tasks(root)?);
    }
    Ok(tasks)
}

/// Return deterministic verification actions for a toolchain at `root`.
pub fn verify_actions_for(kind: ToolchainKind, root: &Path) -> Vec<ToolchainAction> {
    match kind {
        ToolchainKind::Rust => vec![ToolchainAction::Check, ToolchainAction::Test],
        ToolchainKind::Zig => vec![ToolchainAction::Check, ToolchainAction::Test],
        ToolchainKind::Go => vec![ToolchainAction::Lint, ToolchainAction::Test],
        ToolchainKind::Cpp => match CppAdapter::detect_backend(root) {
            Some(CppBackend::Xmake) => {
                vec![
                    ToolchainAction::Check,
                    ToolchainAction::Build,
                    ToolchainAction::Test,
                ]
            }
            Some(CppBackend::Cmake) => {
                if root.join("build").join("CMakeCache.txt").is_file() {
                    vec![ToolchainAction::Build, ToolchainAction::Test]
                } else {
                    vec![ToolchainAction::Check]
                }
            }
            Some(CppBackend::Meson) => {
                if root.join("build").join("build.ninja").is_file() {
                    vec![ToolchainAction::Build, ToolchainAction::Test]
                } else {
                    vec![ToolchainAction::Check]
                }
            }
            Some(CppBackend::CompileCommandsOnly) | None => Vec::new(),
        },
        ToolchainKind::Python => {
            if root.join("uv.lock").is_file() {
                vec![ToolchainAction::Check, ToolchainAction::Test]
            } else {
                vec![ToolchainAction::Test]
            }
        }
        ToolchainKind::Generic => Vec::new(),
    }
}

pub(crate) fn task(
    root: &Path,
    toolchain: ToolchainKind,
    id: &str,
    label: &str,
    workflow_kind: WorkflowKind,
    argv: &[&str],
) -> ToolchainTask {
    ToolchainTask {
        id: id.to_string(),
        label: label.to_string(),
        toolchain,
        workflow_kind,
        argv: argv.iter().map(|s| (*s).to_string()).collect(),
        root: root.to_path_buf(),
    }
}

pub(crate) fn validate_target_arg(target: &str) -> AdapterResult<()> {
    if target.is_empty() {
        return Err(AdapterError::InvalidArg(
            "target argument must not be empty".to_string(),
        ));
    }
    if target.contains('\0') {
        return Err(AdapterError::InvalidArg(
            "target argument must not contain NUL bytes".to_string(),
        ));
    }
    if target.starts_with('-') {
        return Err(AdapterError::InvalidArg(format!(
            "target `{target}` must not start with `-`"
        )));
    }
    Ok(())
}

pub(crate) fn validate_extra_args(extra_args: &[String]) -> AdapterResult<()> {
    for arg in extra_args {
        if arg.contains('\0') {
            return Err(AdapterError::InvalidArg(
                "extra argument must not contain NUL bytes".to_string(),
            ));
        }
    }
    Ok(())
}

/// Sanitize a project or directory name into a safe package/module identifier.
pub fn safe_package_name(raw: Option<&str>, root: &Path) -> String {
    let source = raw
        .filter(|s| !s.trim().is_empty())
        .or_else(|| root.file_name().and_then(|s| s.to_str()))
        .unwrap_or("project");
    let cleaned: String = source
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c| c == '-' || c == '_');
    if trimmed.is_empty() {
        "project".to_string()
    } else if !trimmed.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
        format!("p-{trimmed}")
    } else {
        trimmed.to_string()
    }
}
