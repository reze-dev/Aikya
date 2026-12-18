use std::fs;
use std::path::{Path, PathBuf};

use aikya_adapters::doctor::{
    collect_capabilities, collect_tool_reports, detect_deployment_mode, inspect_runtime_health,
    DeploymentReport, DoctorToolReport, RuntimeHealthReport, ToolHealthStatus,
};
use aikya_adapters::{AdapterError, StdProcessRunner, ToolCapability};
use aikya_store::{GlobalRegistry, IntegrityReport, ProjectStore};
use clap::Args;
use serde::Serialize;

use crate::commands::{current_uid, emit, resolve_project_root, DB_FILENAME};
use crate::error::CliError;
use crate::output::OutputMode;

#[derive(Debug, Default, Args)]
pub struct DoctorArgs {
    #[arg(long, help = "Exit non-zero when core tools or health checks fail.")]
    pub strict: bool,
}

#[derive(Debug, Serialize)]
pub struct RegistryHealthReport {
    pub path: String,
    pub exists: bool,
    pub is_symlink: bool,
    pub state_dir_mode_ok: bool,
    pub readable: bool,
    pub project_count: usize,
    pub missing_roots: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DoctorReport {
    pub root: String,
    pub healthy: bool,
    pub capabilities: Vec<ToolCapability>,
    pub tools: Vec<DoctorToolReport>,
    pub core_missing: Vec<String>,
    pub degraded_optional: Vec<String>,
    pub deployment: DeploymentReport,
    pub runtime: RuntimeHealthReport,
    pub registry: RegistryHealthReport,
    pub db_present: bool,
    pub db_symlink_violation: bool,
    pub db_integrity: Option<IntegrityReport>,
    pub db_error: Option<String>,
}

pub fn handle(
    args: DoctorArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let runner = StdProcessRunner;
    let capabilities = collect_capabilities(&runner);
    let tools = collect_tool_reports(&runner);

    let core_missing: Vec<String> = tools
        .iter()
        .filter(|t| t.status == ToolHealthStatus::MissingCore)
        .map(|t| t.name.clone())
        .collect();
    let degraded_optional: Vec<String> = tools
        .iter()
        .filter(|t| t.status == ToolHealthStatus::DegradedOptionalMissing)
        .map(|t| t.name.clone())
        .collect();

    let home = std::env::var_os("HOME").map(PathBuf::from);
    let xdg_config = non_empty_env_path("XDG_CONFIG_HOME");
    let xdg_state = non_empty_env_path("XDG_STATE_HOME");
    let xdg_runtime = non_empty_env_path("XDG_RUNTIME_DIR");
    let tmp_dir = non_empty_env_path("TMPDIR");
    let uid = current_uid();

    let deployment = detect_deployment_mode(
        home.as_deref(),
        xdg_config.as_deref(),
        xdg_state.as_deref(),
    );
    let runtime =
        inspect_runtime_health(&runner, uid, xdg_runtime.as_deref(), tmp_dir.as_deref());
    let registry = inspect_registry_readonly(uid);

    let root = resolve_project_root(project_opt)?;
    let db_path = root.join(DB_FILENAME);
    let (db_present, db_symlink_violation, db_integrity, db_error) =
        inspect_project_db_readonly(&db_path);

    let db_ok = !db_symlink_violation
        && db_error.is_none()
        && db_integrity
            .as_ref()
            .map(|r| r.integrity_ok && r.foreign_key_violations == 0)
            .unwrap_or(true);
    let runtime_ok = !runtime.is_symlink
        && runtime.owner_matches
        && runtime.sun_path_within_limit
        && runtime.stale_editors.is_empty();
    let registry_ok = !registry.is_symlink && (!registry.exists || registry.readable);
    let healthy = core_missing.is_empty() && db_ok && runtime_ok && registry_ok;

    let report = DoctorReport {
        root: root.to_string_lossy().into_owned(),
        healthy,
        capabilities,
        tools,
        core_missing: core_missing.clone(),
        degraded_optional,
        deployment,
        runtime,
        registry,
        db_present,
        db_symlink_violation,
        db_integrity,
        db_error,
    };

    emit(&report, mode, |r| {
        if mode == OutputMode::Tsv {
            for t in &r.tools {
                let tier = match t.tier {
                    aikya_adapters::doctor::ToolTier::Core => "core",
                    aikya_adapters::doctor::ToolTier::Optional => "optional",
                };
                let status = if t.available {
                    "ok"
                } else if tier == "core" {
                    "missing_core"
                } else {
                    "degraded_optional"
                };
                println!(
                    "{}\t{}\t{}\t{}\t{}",
                    t.name,
                    tier,
                    status,
                    t.origin,
                    t.version.as_deref().unwrap_or("-")
                );
            }
            return;
        }

        println!("AIKYA doctor ({})", r.root);
        println!("deployment: {:?}", r.deployment.mode);
        println!(
            "runtime_root: {} (exists={} symlink={} sun_path_ok={} active_editors={} stale_editors={})",
            r.runtime.path.display(),
            r.runtime.exists,
            r.runtime.is_symlink,
            r.runtime.sun_path_within_limit,
            r.runtime.active_editors.len(),
            r.runtime.stale_editors.len()
        );
        println!(
            "registry: {} (exists={} readable={} projects={} missing_roots={})",
            r.registry.path,
            r.registry.exists,
            r.registry.readable,
            r.registry.project_count,
            r.registry.missing_roots.len()
        );
        if let Some(ref integ) = r.db_integrity {
            println!(
                "project_db: integrity_ok={} fk_violations={}",
                integ.integrity_ok, integ.foreign_key_violations
            );
        } else if r.db_symlink_violation {
            println!("project_db: refused symlink database target");
        } else if let Some(ref err) = r.db_error {
            println!("project_db: error={err}");
        } else {
            println!("project_db: absent");
        }
        println!("tools:");
        for t in &r.tools {
            let state = match t.status {
                ToolHealthStatus::Present => t.version.as_deref().unwrap_or("present"),
                ToolHealthStatus::DegradedOptionalMissing => "missing (optional degraded)",
                ToolHealthStatus::MissingCore => "MISSING (core)",
            };
            println!(
                "  {:<12} {:<18} {:<11} {}",
                t.name, t.role, t.origin, state
            );
        }
    })?;

    if args.strict && !healthy {
        if !core_missing.is_empty() {
            return Err(CliError::Adapter(AdapterError::CapabilityMissing(
                core_missing.join(", "),
            )));
        }
        return Err(CliError::PolicyRefusal(
            "doctor strict checks detected health failures".to_string(),
        ));
    }

    Ok(())
}

fn inspect_project_db_readonly(
    db_path: &Path,
) -> (bool, bool, Option<IntegrityReport>, Option<String>) {
    let Ok(meta) = fs::symlink_metadata(db_path) else {
        return (false, false, None, None);
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        return (true, true, None, Some("project database is a symlink or non-regular file".to_string()));
    }
    match ProjectStore::open(db_path) {
        Ok(store) => match store.integrity_check() {
            Ok(rep) => (true, false, Some(rep), None),
            Err(e) => (true, false, None, Some(e.to_string())),
        },
        Err(e) => (true, false, None, Some(e.to_string())),
    }
}

fn inspect_registry_readonly(uid: u32) -> RegistryHealthReport {
    let reg_path = match GlobalRegistry::default_path() {
        Ok(p) => p,
        Err(e) => {
            return RegistryHealthReport {
                path: String::new(),
                exists: false,
                is_symlink: false,
                state_dir_mode_ok: false,
                readable: false,
                project_count: 0,
                missing_roots: Vec::new(),
                error: Some(e.to_string()),
            };
        }
    };
    let path_str = reg_path.to_string_lossy().into_owned();
    let state_dir_mode_ok = reg_path
        .parent()
        .and_then(|p| fs::symlink_metadata(p).ok())
        .map(|m| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::{MetadataExt, PermissionsExt};
                !m.file_type().is_symlink()
                    && m.is_dir()
                    && m.uid() == uid
                    && (m.permissions().mode() & 0o077 == 0)
            }
            #[cfg(not(unix))]
            {
                let _ = (m, uid);
                true
            }
        })
        .unwrap_or(true);

    let Ok(meta) = fs::symlink_metadata(&reg_path) else {
        return RegistryHealthReport {
            path: path_str,
            exists: false,
            is_symlink: false,
            state_dir_mode_ok,
            readable: false,
            project_count: 0,
            missing_roots: Vec::new(),
            error: None,
        };
    };

    if meta.file_type().is_symlink() || !meta.is_file() {
        return RegistryHealthReport {
            path: path_str,
            exists: true,
            is_symlink: true,
            state_dir_mode_ok,
            readable: false,
            project_count: 0,
            missing_roots: Vec::new(),
            error: Some("registry database is a symlink or non-regular file".to_string()),
        };
    }

    match GlobalRegistry::open(&reg_path).and_then(|reg| reg.list()) {
        Ok(entries) => {
            let missing_roots = entries
                .iter()
                .filter(|e| !Path::new(&e.root_path).exists())
                .map(|e| e.root_path.clone())
                .collect();
            RegistryHealthReport {
                path: path_str,
                exists: true,
                is_symlink: false,
                state_dir_mode_ok,
                readable: true,
                project_count: entries.len(),
                missing_roots,
                error: None,
            }
        }
        Err(e) => RegistryHealthReport {
            path: path_str,
            exists: true,
            is_symlink: false,
            state_dir_mode_ok,
            readable: false,
            project_count: 0,
            missing_roots: Vec::new(),
            error: Some(e.to_string()),
        },
    }
}

fn non_empty_env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{test_env_lock, TestScopedEnv};

    #[test]
    fn doctor_runs_non_mutating_on_plain_temp_dir() {
        let _guard = test_env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::Builder::new().prefix("ak-doc-cli-").tempdir().unwrap();
        let state = tmp.path().join("state");
        let cfg = tmp.path().join("cfg");
        let rt = tmp.path().join("rt");
        fs::create_dir_all(&state).unwrap();
        fs::create_dir_all(&cfg).unwrap();
        fs::create_dir_all(&rt).unwrap();
        let _home = TestScopedEnv::set("HOME", tmp.path());
        let _xdg_state = TestScopedEnv::set("XDG_STATE_HOME", &state);
        let _xdg_cfg = TestScopedEnv::set("XDG_CONFIG_HOME", &cfg);
        let _xdg_rt = TestScopedEnv::set("XDG_RUNTIME_DIR", &rt);
        handle(DoctorArgs { strict: false }, Some(tmp.path()), OutputMode::Quiet).unwrap();
        assert!(!tmp.path().join(".aikya.db").exists());
        assert!(!tmp.path().join(".aikya.toml").exists());
    }
}
