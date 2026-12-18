use std::path::Path;

use aikya_domain::{ToolchainKind, WorkflowKind};

use crate::error::AdapterResult;
use crate::process::ProcessSpec;
use crate::toolchains::{
    safe_package_name, task, validate_extra_args, validate_target_arg, ToolchainAction,
    ToolchainAdapter, ToolchainTask,
};

/// Rust toolchain adapter backed by `cargo`.
#[derive(Debug, Default, Clone, Copy)]
pub struct RustAdapter;

impl ToolchainAdapter for RustAdapter {
    fn kind(&self) -> ToolchainKind {
        ToolchainKind::Rust
    }

    fn primary_binary(&self) -> &'static str {
        "cargo"
    }

    fn markers(&self) -> &'static [&'static str] {
        &["Cargo.toml"]
    }

    fn detect(&self, root: &Path) -> bool {
        root.join("Cargo.toml").is_file()
    }

    fn discover_tasks(&self, root: &Path) -> AdapterResult<Vec<ToolchainTask>> {
        if !self.detect(root) {
            return Ok(Vec::new());
        }
        Ok(vec![
            task(
                root,
                ToolchainKind::Rust,
                "rust:check",
                "Cargo check",
                WorkflowKind::Check,
                &["cargo", "check", "--workspace"],
            ),
            task(
                root,
                ToolchainKind::Rust,
                "rust:build",
                "Cargo build",
                WorkflowKind::Build,
                &["cargo", "build", "--workspace"],
            ),
            task(
                root,
                ToolchainKind::Rust,
                "rust:test",
                "Cargo test",
                WorkflowKind::Test,
                &["cargo", "test", "--workspace"],
            ),
            task(
                root,
                ToolchainKind::Rust,
                "rust:lint",
                "Cargo clippy",
                WorkflowKind::Lint,
                &["cargo", "clippy", "--workspace", "--all-targets"],
            ),
            task(
                root,
                ToolchainKind::Rust,
                "rust:format",
                "Cargo fmt check",
                WorkflowKind::Format,
                &["cargo", "fmt", "--check"],
            ),
            task(
                root,
                ToolchainKind::Rust,
                "rust:doc",
                "Cargo doc",
                WorkflowKind::Doc,
                &["cargo", "doc", "--no-deps"],
            ),
        ])
    }

    fn build_command(
        &self,
        root: &Path,
        action: ToolchainAction,
        target: Option<&str>,
        extra_args: &[String],
    ) -> AdapterResult<ProcessSpec> {
        validate_extra_args(extra_args)?;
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

    fn init_command(&self, root: &Path, project_name: Option<&str>) -> AdapterResult<ProcessSpec> {
        let pkg = safe_package_name(project_name, root);
        let spec = ProcessSpec::new("cargo")
            .cwd(root)
            .args(["init", "--name", &pkg]);
        spec.validate()?;
        Ok(spec)
    }
}
