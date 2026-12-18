use std::path::Path;

use aikya_domain::{ToolchainKind, WorkflowKind};

use crate::error::{AdapterError, AdapterResult};
use crate::process::ProcessSpec;
use crate::toolchains::{
    safe_package_name, task, validate_extra_args, validate_target_arg, ToolchainAction,
    ToolchainAdapter, ToolchainTask,
};

/// Detected passive C/C++ build system marker inside a project root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CppBackend {
    Xmake,
    Cmake,
    Meson,
    CompileCommandsOnly,
}

/// Provisional C/C++ toolchain adapter (`xmake` primary, with safe CMake and Meson detection).
#[derive(Debug, Default, Clone, Copy)]
pub struct CppAdapter;

impl CppAdapter {
    /// Identify the active C/C++ build system passively without running project files.
    pub fn detect_backend(root: &Path) -> Option<CppBackend> {
        if root.join("xmake.lua").is_file() {
            Some(CppBackend::Xmake)
        } else if root.join("CMakeLists.txt").is_file() {
            Some(CppBackend::Cmake)
        } else if root.join("meson.build").is_file() {
            Some(CppBackend::Meson)
        } else if root.join("compile_commands.json").is_file() {
            Some(CppBackend::CompileCommandsOnly)
        } else {
            None
        }
    }

    fn cmake_configured(root: &Path) -> bool {
        root.join("build").join("CMakeCache.txt").is_file()
    }

    fn meson_configured(root: &Path) -> bool {
        root.join("build").join("build.ninja").is_file()
    }
}

impl ToolchainAdapter for CppAdapter {
    fn kind(&self) -> ToolchainKind {
        ToolchainKind::Cpp
    }

    fn primary_binary(&self) -> &'static str {
        "xmake"
    }

    fn active_binary(&self, root: &Path) -> &'static str {
        match Self::detect_backend(root) {
            Some(CppBackend::Cmake) => "cmake",
            Some(CppBackend::Meson) => "meson",
            Some(CppBackend::Xmake | CppBackend::CompileCommandsOnly) | None => "xmake",
        }
    }

    fn markers(&self) -> &'static [&'static str] {
        &[
            "xmake.lua",
            "CMakeLists.txt",
            "meson.build",
            "compile_commands.json",
        ]
    }

    fn is_provisional(&self) -> bool {
        true
    }

    fn detect(&self, root: &Path) -> bool {
        Self::detect_backend(root).is_some()
    }

    fn discover_tasks(&self, root: &Path) -> AdapterResult<Vec<ToolchainTask>> {
        match Self::detect_backend(root) {
            Some(CppBackend::Xmake) => Ok(vec![
                task(
                    root,
                    ToolchainKind::Cpp,
                    "cpp:build",
                    "Xmake build (provisional)",
                    WorkflowKind::Build,
                    &["xmake", "build"],
                ),
                task(
                    root,
                    ToolchainKind::Cpp,
                    "cpp:test",
                    "Xmake test (provisional)",
                    WorkflowKind::Test,
                    &["xmake", "test"],
                ),
                task(
                    root,
                    ToolchainKind::Cpp,
                    "cpp:check",
                    "Xmake check (provisional)",
                    WorkflowKind::Check,
                    &["xmake", "check"],
                ),
                task(
                    root,
                    ToolchainKind::Cpp,
                    "cpp:run",
                    "Xmake run (provisional)",
                    WorkflowKind::Run,
                    &["xmake", "run"],
                ),
            ]),
            Some(CppBackend::Cmake) => {
                // Only emit complete runnable CMake commands (fixes D-08 broken static strings).
                let mut tasks = vec![task(
                    root,
                    ToolchainKind::Cpp,
                    "cpp:cmake:configure",
                    "CMake configure",
                    WorkflowKind::Check,
                    &["cmake", "-S", ".", "-B", "build"],
                )];
                if Self::cmake_configured(root) {
                    tasks.push(task(
                        root,
                        ToolchainKind::Cpp,
                        "cpp:cmake:build",
                        "CMake build",
                        WorkflowKind::Build,
                        &["cmake", "--build", "build"],
                    ));
                    tasks.push(task(
                        root,
                        ToolchainKind::Cpp,
                        "cpp:cmake:test",
                        "CTest run",
                        WorkflowKind::Test,
                        &["ctest", "--test-dir", "build", "--output-on-failure"],
                    ));
                }
                Ok(tasks)
            }
            Some(CppBackend::Meson) => {
                let mut tasks = vec![task(
                    root,
                    ToolchainKind::Cpp,
                    "cpp:meson:setup",
                    "Meson setup",
                    WorkflowKind::Check,
                    &["meson", "setup", "build"],
                )];
                if Self::meson_configured(root) {
                    tasks.push(task(
                        root,
                        ToolchainKind::Cpp,
                        "cpp:meson:build",
                        "Meson compile",
                        WorkflowKind::Build,
                        &["meson", "compile", "-C", "build"],
                    ));
                    tasks.push(task(
                        root,
                        ToolchainKind::Cpp,
                        "cpp:meson:test",
                        "Meson test",
                        WorkflowKind::Test,
                        &["meson", "test", "-C", "build"],
                    ));
                }
                Ok(tasks)
            }
            Some(CppBackend::CompileCommandsOnly) | None => Ok(Vec::new()),
        }
    }

    fn build_command(
        &self,
        root: &Path,
        action: ToolchainAction,
        target: Option<&str>,
        extra_args: &[String],
    ) -> AdapterResult<ProcessSpec> {
        validate_extra_args(extra_args)?;
        if let Some(t) = target {
            validate_target_arg(t)?;
        }

        match Self::detect_backend(root) {
            Some(CppBackend::Cmake) => match action {
                ToolchainAction::Check => {
                    let mut spec = ProcessSpec::new("cmake")
                        .cwd(root)
                        .args(["-S", ".", "-B", "build"]);
                    if !extra_args.is_empty() {
                        spec = spec.args(extra_args);
                    }
                    spec.validate()?;
                    Ok(spec)
                }
                ToolchainAction::Build => {
                    if !Self::cmake_configured(root) {
                        return Err(AdapterError::NotFound(
                            "CMake build directory `build` is not configured. Run `check` first."
                                .to_string(),
                        ));
                    }
                    let mut spec = ProcessSpec::new("cmake")
                        .cwd(root)
                        .args(["--build", "build"]);
                    if let Some(t) = target {
                        spec = spec.args(["--target", t]);
                    }
                    if !extra_args.is_empty() {
                        spec = spec.arg("--").args(extra_args);
                    }
                    spec.validate()?;
                    Ok(spec)
                }
                ToolchainAction::Test => {
                    if !Self::cmake_configured(root) {
                        return Err(AdapterError::NotFound(
                            "CMake build directory `build` is not configured. Run `check` first."
                                .to_string(),
                        ));
                    }
                    let mut spec = ProcessSpec::new("ctest")
                        .cwd(root)
                        .args(["--test-dir", "build", "--output-on-failure"]);
                    if let Some(t) = target {
                        spec = spec.args(["-R", t]);
                    }
                    if !extra_args.is_empty() {
                        spec = spec.args(extra_args);
                    }
                    spec.validate()?;
                    Ok(spec)
                }
                ToolchainAction::Lint
                | ToolchainAction::Format
                | ToolchainAction::Run
                | ToolchainAction::Doc => Err(AdapterError::InvalidArg(format!(
                    "CMake adapter supports check, build, and test actions only, got `{}`",
                    action.as_workflow_kind()
                ))),
            },
            Some(CppBackend::Meson) => match action {
                ToolchainAction::Check => {
                    let mut spec = ProcessSpec::new("meson")
                        .cwd(root)
                        .args(["setup", "build"]);
                    if !extra_args.is_empty() {
                        spec = spec.args(extra_args);
                    }
                    spec.validate()?;
                    Ok(spec)
                }
                ToolchainAction::Build => {
                    if !Self::meson_configured(root) {
                        return Err(AdapterError::NotFound(
                            "Meson build directory `build` is not configured. Run `check` first."
                                .to_string(),
                        ));
                    }
                    let mut spec = ProcessSpec::new("meson")
                        .cwd(root)
                        .args(["compile", "-C", "build"]);
                    if let Some(t) = target {
                        spec = spec.arg(t);
                    }
                    if !extra_args.is_empty() {
                        spec = spec.args(extra_args);
                    }
                    spec.validate()?;
                    Ok(spec)
                }
                ToolchainAction::Test => {
                    if !Self::meson_configured(root) {
                        return Err(AdapterError::NotFound(
                            "Meson build directory `build` is not configured. Run `check` first."
                                .to_string(),
                        ));
                    }
                    let mut spec = ProcessSpec::new("meson")
                        .cwd(root)
                        .args(["test", "-C", "build"]);
                    if let Some(t) = target {
                        spec = spec.arg(t);
                    }
                    if !extra_args.is_empty() {
                        spec = spec.args(extra_args);
                    }
                    spec.validate()?;
                    Ok(spec)
                }
                ToolchainAction::Lint
                | ToolchainAction::Format
                | ToolchainAction::Run
                | ToolchainAction::Doc => Err(AdapterError::InvalidArg(format!(
                    "Meson adapter supports check, build, and test actions only, got `{}`",
                    action.as_workflow_kind()
                ))),
            },
            Some(CppBackend::CompileCommandsOnly) => Err(AdapterError::NotFound(
                "compile_commands.json alone defines no build command".to_string(),
            )),
            Some(CppBackend::Xmake) | None => {
                let sub = match action {
                    ToolchainAction::Build => "build",
                    ToolchainAction::Test => "test",
                    ToolchainAction::Check | ToolchainAction::Lint => "check",
                    ToolchainAction::Format => "format",
                    ToolchainAction::Run => "run",
                    ToolchainAction::Doc => {
                        return Err(AdapterError::InvalidArg(
                            "xmake adapter does not support `doc` action".to_string(),
                        ));
                    }
                };
                let mut spec = ProcessSpec::new("xmake").cwd(root).arg(sub);
                if let Some(t) = target {
                    spec = spec.arg(t);
                }
                if !extra_args.is_empty() {
                    spec = spec.arg("--").args(extra_args);
                }
                spec.validate()?;
                Ok(spec)
            }
        }
    }

    fn init_command(&self, root: &Path, project_name: Option<&str>) -> AdapterResult<ProcessSpec> {
        let target = safe_package_name(project_name, root);
        let spec = ProcessSpec::new("xmake")
            .cwd(root)
            .args(["create", "-y", "-f", "-P", ".", &target]);
        spec.validate()?;
        Ok(spec)
    }
}
