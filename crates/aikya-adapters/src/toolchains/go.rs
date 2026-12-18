use std::path::Path;

use aikya_domain::{ToolchainKind, WorkflowKind};

use crate::error::AdapterResult;
use crate::process::ProcessSpec;
use crate::toolchains::{
    safe_package_name, task, validate_extra_args, validate_target_arg, ToolchainAction,
    ToolchainAdapter, ToolchainTask,
};

/// Go toolchain adapter backed by `go` and `gofmt`.
#[derive(Debug, Default, Clone, Copy)]
pub struct GoAdapter;

impl ToolchainAdapter for GoAdapter {
    fn kind(&self) -> ToolchainKind {
        ToolchainKind::Go
    }

    fn primary_binary(&self) -> &'static str {
        "go"
    }

    fn markers(&self) -> &'static [&'static str] {
        &["go.mod", "go.work"]
    }

    fn detect(&self, root: &Path) -> bool {
        root.join("go.mod").is_file() || root.join("go.work").is_file()
    }

    fn discover_tasks(&self, root: &Path) -> AdapterResult<Vec<ToolchainTask>> {
        if !self.detect(root) {
            return Ok(Vec::new());
        }
        Ok(vec![
            task(
                root,
                ToolchainKind::Go,
                "go:build",
                "Go build",
                WorkflowKind::Build,
                &["go", "build", "./..."],
            ),
            task(
                root,
                ToolchainKind::Go,
                "go:test",
                "Go test",
                WorkflowKind::Test,
                &["go", "test", "./..."],
            ),
            task(
                root,
                ToolchainKind::Go,
                "go:lint",
                "Go vet",
                WorkflowKind::Lint,
                &["go", "vet", "./..."],
            ),
            task(
                root,
                ToolchainKind::Go,
                "go:format",
                "Go fmt check",
                WorkflowKind::Format,
                &["gofmt", "-l", "."],
            ),
            task(
                root,
                ToolchainKind::Go,
                "go:doc",
                "Go doc",
                WorkflowKind::Doc,
                &["go", "doc", "."],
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
        if action == ToolchainAction::Format {
            let pkg = target.unwrap_or(".");
            validate_target_arg(pkg)?;
            let mut spec = ProcessSpec::new("gofmt").cwd(root).args(["-l", pkg]);
            if !extra_args.is_empty() {
                spec = spec.args(extra_args);
            }
            spec.validate()?;
            return Ok(spec);
        }

        let mut spec = ProcessSpec::new("go").cwd(root);
        let (sub, default_pkg) = match action {
            ToolchainAction::Build => ("build", "./..."),
            ToolchainAction::Test => ("test", "./..."),
            ToolchainAction::Check | ToolchainAction::Lint => ("vet", "./..."),
            ToolchainAction::Run => ("run", "."),
            ToolchainAction::Doc => ("doc", "."),
            ToolchainAction::Format => unreachable!(),
        };
        spec = spec.arg(sub);
        let pkg = target.unwrap_or(default_pkg);
        validate_target_arg(pkg)?;
        if action == ToolchainAction::Run {
            spec = spec.arg(pkg);
            if !extra_args.is_empty() {
                spec = spec.args(extra_args);
            }
        } else {
            if !extra_args.is_empty() {
                spec = spec.args(extra_args);
            }
            spec = spec.arg(pkg);
        }
        spec.validate()?;
        Ok(spec)
    }

    fn init_command(&self, root: &Path, project_name: Option<&str>) -> AdapterResult<ProcessSpec> {
        let mod_name = safe_package_name(project_name, root);
        let spec = ProcessSpec::new("go")
            .cwd(root)
            .args(["mod", "init", &mod_name]);
        spec.validate()?;
        Ok(spec)
    }
}
