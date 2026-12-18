use std::path::Path;

use aikya_domain::{ToolchainKind, WorkflowKind};

use crate::error::AdapterResult;
use crate::process::ProcessSpec;
use crate::toolchains::{
    task, validate_extra_args, validate_target_arg, ToolchainAction, ToolchainAdapter,
    ToolchainTask,
};

/// Zig toolchain adapter backed by `zig`.
#[derive(Debug, Default, Clone, Copy)]
pub struct ZigAdapter;

impl ToolchainAdapter for ZigAdapter {
    fn kind(&self) -> ToolchainKind {
        ToolchainKind::Zig
    }

    fn primary_binary(&self) -> &'static str {
        "zig"
    }

    fn markers(&self) -> &'static [&'static str] {
        &["build.zig", "build.zig.zon"]
    }

    fn detect(&self, root: &Path) -> bool {
        root.join("build.zig").is_file() || root.join("build.zig.zon").is_file()
    }

    fn discover_tasks(&self, root: &Path) -> AdapterResult<Vec<ToolchainTask>> {
        if !self.detect(root) {
            return Ok(Vec::new());
        }
        Ok(vec![
            task(
                root,
                ToolchainKind::Zig,
                "zig:build",
                "Zig build",
                WorkflowKind::Build,
                &["zig", "build"],
            ),
            task(
                root,
                ToolchainKind::Zig,
                "zig:test",
                "Zig build test",
                WorkflowKind::Test,
                &["zig", "build", "test"],
            ),
            task(
                root,
                ToolchainKind::Zig,
                "zig:check",
                "Zig build check",
                WorkflowKind::Check,
                &["zig", "build", "--summary", "none"],
            ),
            task(
                root,
                ToolchainKind::Zig,
                "zig:format",
                "Zig fmt check",
                WorkflowKind::Format,
                &["zig", "fmt", "--check", "."],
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
        let mut spec = ProcessSpec::new("zig").cwd(root);
        match action {
            ToolchainAction::Build => spec = spec.arg("build"),
            ToolchainAction::Test => spec = spec.args(["build", "test"]),
            ToolchainAction::Check | ToolchainAction::Lint => {
                spec = spec.args(["build", "--summary", "none"]);
            }
            ToolchainAction::Format => spec = spec.args(["fmt", "--check", "."]),
            ToolchainAction::Run => spec = spec.args(["build", "run"]),
            ToolchainAction::Doc => spec = spec.arg("build"),
        }
        if let Some(t) = target {
            validate_target_arg(t)?;
            spec = spec.arg(t);
        }
        if !extra_args.is_empty() {
            if action == ToolchainAction::Format {
                spec = spec.args(extra_args);
            } else {
                spec = spec.arg("--").args(extra_args);
            }
        }
        spec.validate()?;
        Ok(spec)
    }

    fn init_command(&self, root: &Path, _project_name: Option<&str>) -> AdapterResult<ProcessSpec> {
        let spec = ProcessSpec::new("zig").cwd(root).arg("init");
        spec.validate()?;
        Ok(spec)
    }
}
