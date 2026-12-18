use std::path::Path;

use aikya_domain::{ToolchainKind, WorkflowKind};

use crate::error::AdapterResult;
use crate::process::ProcessSpec;
use crate::toolchains::{
    safe_package_name, task, validate_extra_args, validate_target_arg, ToolchainAction,
    ToolchainAdapter, ToolchainTask,
};

/// Python toolchain adapter backed by `uv`.
#[derive(Debug, Default, Clone, Copy)]
pub struct PythonAdapter;

impl ToolchainAdapter for PythonAdapter {
    fn kind(&self) -> ToolchainKind {
        ToolchainKind::Python
    }

    fn primary_binary(&self) -> &'static str {
        "uv"
    }

    fn markers(&self) -> &'static [&'static str] {
        &["pyproject.toml", "uv.lock", "requirements.txt"]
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
        let mut tasks = Vec::new();
        if root.join("pyproject.toml").is_file() {
            tasks.push(task(
                root,
                ToolchainKind::Python,
                "python:build",
                "Uv build",
                WorkflowKind::Build,
                &["uv", "build"],
            ));
        }
        tasks.push(task(
            root,
            ToolchainKind::Python,
            "python:test",
            "Pytest via uv",
            WorkflowKind::Test,
            &["uv", "run", "pytest"],
        ));
        if root.join("uv.lock").is_file() {
            tasks.push(task(
                root,
                ToolchainKind::Python,
                "python:check",
                "Uv lock check",
                WorkflowKind::Check,
                &["uv", "lock", "--check"],
            ));
        }
        tasks.push(task(
            root,
            ToolchainKind::Python,
            "python:lint",
            "Ruff check via uv",
            WorkflowKind::Lint,
            &["uv", "run", "ruff", "check", "."],
        ));
        tasks.push(task(
            root,
            ToolchainKind::Python,
            "python:format",
            "Ruff format check via uv",
            WorkflowKind::Format,
            &["uv", "run", "ruff", "format", "--check", "."],
        ));
        Ok(tasks)
    }

    fn build_command(
        &self,
        root: &Path,
        action: ToolchainAction,
        target: Option<&str>,
        extra_args: &[String],
    ) -> AdapterResult<ProcessSpec> {
        validate_extra_args(extra_args)?;
        let mut spec = ProcessSpec::new("uv").cwd(root);
        match action {
            ToolchainAction::Build => spec = spec.arg("build"),
            ToolchainAction::Test => spec = spec.args(["run", "pytest"]),
            ToolchainAction::Check => spec = spec.args(["lock", "--check"]),
            ToolchainAction::Lint => spec = spec.args(["run", "ruff", "check", "."]),
            ToolchainAction::Format => {
                spec = spec.args(["run", "ruff", "format", "--check", "."]);
            }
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

    fn init_command(&self, root: &Path, project_name: Option<&str>) -> AdapterResult<ProcessSpec> {
        let pkg = safe_package_name(project_name, root);
        let spec = ProcessSpec::new("uv")
            .cwd(root)
            .args(["init", "--name", &pkg]);
        spec.validate()?;
        Ok(spec)
    }
}
