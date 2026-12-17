use std::path::{Path, PathBuf};

use aikya_domain::{ToolchainKind, WorkflowKind};
use serde::{Deserialize, Serialize};

use crate::error::{AdapterError, AdapterResult};
use crate::process::ProcessSpec;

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
}

/// Unified language toolchain boundary (passive marker detection + safe argv construction).
pub trait ToolchainAdapter: Send + Sync {
    fn kind(&self) -> ToolchainKind;
    fn primary_binary(&self) -> &'static str;
    fn detect(&self, root: &Path) -> bool;
    fn discover_tasks(&self, root: &Path) -> AdapterResult<Vec<ToolchainTask>>;
    fn build_command(
        &self,
        root: &Path,
        action: ToolchainAction,
        target: Option<&str>,
        extra_args: &[String],
    ) -> AdapterResult<ProcessSpec>;
}

/// Rust toolchain adapter (`cargo`).
#[derive(Debug, Default, Clone, Copy)]
pub struct RustAdapter;

impl ToolchainAdapter for RustAdapter {
    fn kind(&self) -> ToolchainKind {
        ToolchainKind::Rust
    }

    fn primary_binary(&self) -> &'static str {
        "cargo"
    }

    fn detect(&self, root: &Path) -> bool {
        root.join("Cargo.toml").is_file()
    }

    fn discover_tasks(&self, root: &Path) -> AdapterResult<Vec<ToolchainTask>> {
        if !self.detect(root) {
            return Ok(Vec::new());
        }
        Ok(vec![
            task(root, ToolchainKind::Rust, "rust:check", "Cargo check", WorkflowKind::Check, &["cargo", "check", "--workspace"]),
            task(root, ToolchainKind::Rust, "rust:build", "Cargo build", WorkflowKind::Build, &["cargo", "build", "--workspace"]),
            task(root, ToolchainKind::Rust, "rust:test", "Cargo test", WorkflowKind::Test, &["cargo", "test", "--workspace"]),
            task(root, ToolchainKind::Rust, "rust:lint", "Cargo clippy", WorkflowKind::Lint, &["cargo", "clippy", "--workspace", "--all-targets"]),
            task(root, ToolchainKind::Rust, "rust:format", "Cargo fmt check", WorkflowKind::Format, &["cargo", "fmt", "--check"]),
        ])
    }

    fn build_command(
        &self,
        root: &Path,
        action: ToolchainAction,
        target: Option<&str>,
        extra_args: &[String],
    ) -> AdapterResult<ProcessSpec> {
        let mut spec = ProcessSpec::new("cargo").cwd(root);
        let sub = match action {
            ToolchainAction::Build => vec!["build"],
            ToolchainAction::Test => vec!["test"],
            ToolchainAction::Check => vec!["check"],
            ToolchainAction::Lint => vec!["clippy"],
            ToolchainAction::Format => vec!["fmt", "--check"],
            ToolchainAction::Run => vec!["run"],
            ToolchainAction::Doc => vec!["doc", "--no-deps"],
        };
        spec = spec.args(sub);
        if let Some(t) = target {
            validate_target_arg(t)?;
            if action == ToolchainAction::Run {
                spec = spec.args(["--bin", t]);
            } else {
                spec = spec.args(["-p", t]);
            }
        }
        if !extra_args.is_empty() {
            spec = spec.arg("--").args(extra_args);
        }
        spec.validate()?;
        Ok(spec)
    }
}

/// Zig toolchain adapter (`zig`).
#[derive(Debug, Default, Clone, Copy)]
pub struct ZigAdapter;

impl ToolchainAdapter for ZigAdapter {
    fn kind(&self) -> ToolchainKind {
        ToolchainKind::Zig
    }

    fn primary_binary(&self) -> &'static str {
        "zig"
    }

    fn detect(&self, root: &Path) -> bool {
        root.join("build.zig").is_file() || root.join("build.zig.zon").is_file()
    }

    fn discover_tasks(&self, root: &Path) -> AdapterResult<Vec<ToolchainTask>> {
        if !self.detect(root) {
            return Ok(Vec::new());
        }
        Ok(vec![
            task(root, ToolchainKind::Zig, "zig:build", "Zig build", WorkflowKind::Build, &["zig", "build"]),
            task(root, ToolchainKind::Zig, "zig:test", "Zig build test", WorkflowKind::Test, &["zig", "build", "test"]),
            task(root, ToolchainKind::Zig, "zig:format", "Zig fmt check", WorkflowKind::Format, &["zig", "fmt", "--check", "."]),
        ])
    }

    fn build_command(
        &self,
        root: &Path,
        action: ToolchainAction,
        target: Option<&str>,
        extra_args: &[String],
    ) -> AdapterResult<ProcessSpec> {
        let mut spec = ProcessSpec::new("zig").cwd(root);
        match action {
            ToolchainAction::Build => spec = spec.arg("build"),
            ToolchainAction::Test => spec = spec.args(["build", "test"]),
            ToolchainAction::Check => spec = spec.args(["build", "--summary", "none"]),
            ToolchainAction::Format => spec = spec.args(["fmt", "--check", "."]),
            ToolchainAction::Run => spec = spec.args(["build", "run"]),
            ToolchainAction::Lint | ToolchainAction::Doc => spec = spec.arg("build"),
        }
        if let Some(t) = target {
            validate_target_arg(t)?;
            spec = spec.arg(t);
        }
        if !extra_args.is_empty() {
            spec = spec.arg("--").args(extra_args);
        }
        spec.validate()?;
        Ok(spec)
    }
}

/// Go toolchain adapter (`go`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GoAdapter;

impl ToolchainAdapter for GoAdapter {
    fn kind(&self) -> ToolchainKind {
        ToolchainKind::Go
    }

    fn primary_binary(&self) -> &'static str {
        "go"
    }

    fn detect(&self, root: &Path) -> bool {
        root.join("go.mod").is_file() || root.join("go.work").is_file()
    }

    fn discover_tasks(&self, root: &Path) -> AdapterResult<Vec<ToolchainTask>> {
        if !self.detect(root) {
            return Ok(Vec::new());
        }
        Ok(vec![
            task(root, ToolchainKind::Go, "go:build", "Go build", WorkflowKind::Build, &["go", "build", "./..."]),
            task(root, ToolchainKind::Go, "go:test", "Go test", WorkflowKind::Test, &["go", "test", "./..."]),
            task(root, ToolchainKind::Go, "go:lint", "Go vet", WorkflowKind::Lint, &["go", "vet", "./..."]),
            task(root, ToolchainKind::Go, "go:format", "Go fmt check", WorkflowKind::Format, &["gofmt", "-l", "."]),
        ])
    }

    fn build_command(
        &self,
        root: &Path,
        action: ToolchainAction,
        target: Option<&str>,
        extra_args: &[String],
    ) -> AdapterResult<ProcessSpec> {
        if action == ToolchainAction::Format {
            let spec = ProcessSpec::new("gofmt").cwd(root).args(["-l", "."]);
            spec.validate()?;
            return Ok(spec);
        }
        let mut spec = ProcessSpec::new("go").cwd(root);
        let sub = match action {
            ToolchainAction::Build => "build",
            ToolchainAction::Test => "test",
            ToolchainAction::Check | ToolchainAction::Lint => "vet",
            ToolchainAction::Run => "run",
            ToolchainAction::Doc => "doc",
            ToolchainAction::Format => unreachable!(),
        };
        spec = spec.arg(sub);
        let pkg = target.unwrap_or("./...");
        validate_target_arg(pkg)?;
        spec = spec.arg(pkg);
        if !extra_args.is_empty() {
            spec = spec.args(extra_args);
        }
        spec.validate()?;
        Ok(spec)
    }
}

/// C/C++ toolchain adapter (`xmake` provisional, recognizing `xmake.lua`, `CMakeLists.txt`, `meson.build`).
#[derive(Debug, Default, Clone, Copy)]
pub struct CppAdapter;

impl ToolchainAdapter for CppAdapter {
    fn kind(&self) -> ToolchainKind {
        ToolchainKind::Cpp
    }

    fn primary_binary(&self) -> &'static str {
        "xmake"
    }

    fn detect(&self, root: &Path) -> bool {
        root.join("xmake.lua").is_file()
            || root.join("CMakeLists.txt").is_file()
            || root.join("meson.build").is_file()
            || root.join("compile_commands.json").is_file()
    }

    fn discover_tasks(&self, root: &Path) -> AdapterResult<Vec<ToolchainTask>> {
        if !self.detect(root) {
            return Ok(Vec::new());
        }
        Ok(vec![
            task(root, ToolchainKind::Cpp, "cpp:build", "Xmake build (provisional)", WorkflowKind::Build, &["xmake", "build"]),
            task(root, ToolchainKind::Cpp, "cpp:test", "Xmake test (provisional)", WorkflowKind::Test, &["xmake", "test"]),
            task(root, ToolchainKind::Cpp, "cpp:check", "Xmake check (provisional)", WorkflowKind::Check, &["xmake", "check"]),
        ])
    }

    fn build_command(
        &self,
        root: &Path,
        action: ToolchainAction,
        target: Option<&str>,
        extra_args: &[String],
    ) -> AdapterResult<ProcessSpec> {
        let mut spec = ProcessSpec::new("xmake").cwd(root);
        let sub = match action {
            ToolchainAction::Build => "build",
            ToolchainAction::Test => "test",
            ToolchainAction::Check | ToolchainAction::Lint => "check",
            ToolchainAction::Format => "format",
            ToolchainAction::Run => "run",
            ToolchainAction::Doc => "build",
        };
        spec = spec.arg(sub);
        if let Some(t) = target {
            validate_target_arg(t)?;
            spec = spec.arg(t);
        }
        if !extra_args.is_empty() {
            spec = spec.arg("--").args(extra_args);
        }
        spec.validate()?;
        Ok(spec)
    }
}

/// Python toolchain adapter (`uv`).
#[derive(Debug, Default, Clone, Copy)]
pub struct PythonAdapter;

impl ToolchainAdapter for PythonAdapter {
    fn kind(&self) -> ToolchainKind {
        ToolchainKind::Python
    }

    fn primary_binary(&self) -> &'static str {
        "uv"
    }

    fn detect(&self, root: &Path) -> bool {
        root.join("pyproject.toml").is_file()
            || root.join("uv.lock").is_file()
            || root.join("requirements.txt").is_file()
    }

    fn discover_tasks(&self, root: &Path) -> AdapterResult<Vec<ToolchainTask>> {
        if !self.detect(root) {
            return Ok(Vec::new());
        }
        Ok(vec![
            task(root, ToolchainKind::Python, "python:test", "Pytest via uv", WorkflowKind::Test, &["uv", "run", "pytest"]),
            task(root, ToolchainKind::Python, "python:check", "Uv lock check", WorkflowKind::Check, &["uv", "lock", "--check"]),
            task(root, ToolchainKind::Python, "python:lint", "Ruff check via uv", WorkflowKind::Lint, &["uv", "run", "ruff", "check", "."]),
            task(root, ToolchainKind::Python, "python:format", "Ruff format check via uv", WorkflowKind::Format, &["uv", "run", "ruff", "format", "--check", "."]),
        ])
    }

    fn build_command(
        &self,
        root: &Path,
        action: ToolchainAction,
        target: Option<&str>,
        extra_args: &[String],
    ) -> AdapterResult<ProcessSpec> {
        let mut spec = ProcessSpec::new("uv").cwd(root);
        match action {
            ToolchainAction::Build => spec = spec.arg("build"),
            ToolchainAction::Test => spec = spec.args(["run", "pytest"]),
            ToolchainAction::Check => spec = spec.args(["lock", "--check"]),
            ToolchainAction::Lint => spec = spec.args(["run", "ruff", "check", "."]),
            ToolchainAction::Format => spec = spec.args(["run", "ruff", "format", "--check", "."]),
            ToolchainAction::Run => spec = spec.arg("run"),
            ToolchainAction::Doc => spec = spec.args(["run", "python", "-m", "pydoc"]),
        }
        if let Some(t) = target {
            validate_target_arg(t)?;
            spec = spec.arg(t);
        }
        if !extra_args.is_empty() {
            spec = spec.args(extra_args);
        }
        spec.validate()?;
        Ok(spec)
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

/// Unified root and toolchain detector (passive marker checks only, fixes D-08 drift).
pub fn detect_toolchains(root: &Path) -> Vec<ToolchainKind> {
    all_toolchain_adapters()
        .into_iter()
        .filter(|adapter| adapter.detect(root))
        .map(|adapter| adapter.kind())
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

fn task(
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

fn validate_target_arg(target: &str) -> AdapterResult<()> {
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
