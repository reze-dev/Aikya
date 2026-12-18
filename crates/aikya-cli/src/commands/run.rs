use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use aikya_adapters::project::{reject_symlink, resolve_project};
use aikya_adapters::toolchains::{verify_actions_for, ToolchainAvailability};
use aikya_adapters::{
    adapter_for, AdapterError, ProcessOutput, ProcessRunner, StdProcessRunner, ToolchainAction,
    ToolchainTask,
};
use aikya_domain::{ExecutionStatus, ToolchainKind, WorkflowExecution};
use aikya_store::{unix_now, ProjectStore};
use clap::{Args, Subcommand};
use serde::Serialize;

use crate::commands::{emit, DB_FILENAME};
use crate::error::CliError;
use crate::output::OutputMode;

static WF_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Args)]
pub struct RunArgs {
    #[command(subcommand)]
    pub command: RunCommand,
}

#[derive(Debug, Subcommand)]
pub enum RunCommand {
    #[command(about = "List passive toolchain tasks without running repository scripts.")]
    List {
        #[arg(long, help = "Filter discovered tasks by language toolchain.")]
        toolchain: Option<String>,
        #[arg(value_name = "PATH", help = "Directory path to inspect.")]
        path: Option<PathBuf>,
    },
    #[command(about = "Run a toolchain action via the safe Process Runner.")]
    Exec {
        #[arg(help = "Toolchain action such as check, build, test, lint, or format.")]
        action: String,
        #[arg(long, help = "Override detected language toolchain.")]
        toolchain: Option<String>,
        #[arg(long, help = "Specific package or target name.")]
        target: Option<String>,
        #[arg(long, help = "Link execution to a work item identifier or key.")]
        work_item: Option<String>,
        #[arg(long, help = "Dry-run command without executing a subprocess.")]
        dry_run: bool,
        #[arg(last = true, help = "Extra arguments passed after double hyphen.")]
        extra_args: Vec<String>,
    },
    #[command(about = "Run the build action for the resolved toolchain.")]
    Build {
        #[arg(long, help = "Override detected language toolchain.")]
        toolchain: Option<String>,
        #[arg(long, help = "Specific package or target name.")]
        target: Option<String>,
        #[arg(long, help = "Link execution to a work item identifier or key.")]
        work_item: Option<String>,
        #[arg(long, help = "Dry-run command without executing a subprocess.")]
        dry_run: bool,
        #[arg(last = true, help = "Extra arguments passed after double hyphen.")]
        extra_args: Vec<String>,
    },
    #[command(about = "Run the test action for the resolved toolchain.")]
    Test {
        #[arg(long, help = "Override detected language toolchain.")]
        toolchain: Option<String>,
        #[arg(long, help = "Specific package or target name.")]
        target: Option<String>,
        #[arg(long, help = "Link execution to a work item identifier or key.")]
        work_item: Option<String>,
        #[arg(long, help = "Dry-run command without executing a subprocess.")]
        dry_run: bool,
        #[arg(last = true, help = "Extra arguments passed after double hyphen.")]
        extra_args: Vec<String>,
    },
    #[command(about = "Run verification checks and tests for the resolved toolchain.")]
    Verify {
        #[arg(long, help = "Override detected language toolchain.")]
        toolchain: Option<String>,
        #[arg(long, help = "Specific package or target name.")]
        target: Option<String>,
        #[arg(long, help = "Link execution to a work item identifier or key.")]
        work_item: Option<String>,
        #[arg(long, help = "Dry-run commands without executing subprocesses.")]
        dry_run: bool,
        #[arg(last = true, help = "Extra arguments passed after double hyphen.")]
        extra_args: Vec<String>,
    },
    #[command(about = "List recorded workflow executions.")]
    History {
        #[arg(long, help = "Filter history by language toolchain.")]
        toolchain: Option<String>,
        #[arg(long, help = "Limit returned workflow execution entries.")]
        limit: Option<usize>,
    },
}

pub fn handle(
    args: RunArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    match args.command {
        RunCommand::List { toolchain, path } => {
            handle_list(path, project_opt, toolchain, mode)
        }
        RunCommand::Exec {
            action,
            toolchain,
            target,
            work_item,
            dry_run,
            extra_args,
        } => {
            let act = ToolchainAction::parse(&action)?;
            handle_single_action(
                project_opt,
                act,
                toolchain,
                target,
                work_item,
                dry_run,
                extra_args,
                mode,
            )
        }
        RunCommand::Build {
            toolchain,
            target,
            work_item,
            dry_run,
            extra_args,
        } => handle_single_action(
            project_opt,
            ToolchainAction::Build,
            toolchain,
            target,
            work_item,
            dry_run,
            extra_args,
            mode,
        ),
        RunCommand::Test {
            toolchain,
            target,
            work_item,
            dry_run,
            extra_args,
        } => handle_single_action(
            project_opt,
            ToolchainAction::Test,
            toolchain,
            target,
            work_item,
            dry_run,
            extra_args,
            mode,
        ),
        RunCommand::Verify {
            toolchain,
            target,
            work_item,
            dry_run,
            extra_args,
        } => handle_verify(
            project_opt,
            toolchain,
            target,
            work_item,
            dry_run,
            extra_args,
            mode,
        ),
        RunCommand::History { toolchain, limit } => {
            handle_history(project_opt, toolchain, limit, mode)
        }
    }
}

fn handle_list(
    path: Option<PathBuf>,
    project_opt: Option<&Path>,
    toolchain: Option<String>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let target = path
        .or_else(|| project_opt.map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let resolved = resolve_project(&target)?;
    let filter_tc = match toolchain {
        Some(t) => Some(ToolchainKind::parse(&t)?),
        None => None,
    };

    let tasks: Vec<ToolchainTask> = resolved
        .tasks
        .into_iter()
        .filter(|t| filter_tc.is_none_or(|f| t.toolchain == f))
        .collect();
    let availability: Vec<ToolchainAvailability> = resolved
        .availability
        .into_iter()
        .filter(|a| filter_tc.is_none_or(|f| a.kind == f))
        .collect();

    #[derive(Serialize)]
    struct ListOut {
        root: String,
        manifest_root: String,
        toolchains: Vec<ToolchainKind>,
        availability: Vec<ToolchainAvailability>,
        tasks: Vec<ToolchainTask>,
    }

    let out = ListOut {
        root: resolved.root.to_string_lossy().into_owned(),
        manifest_root: resolved.manifest_root.to_string_lossy().into_owned(),
        toolchains: resolved.toolchains,
        availability,
        tasks,
    };
    emit(&out, mode, |o| {
        for t in &o.tasks {
            if mode == OutputMode::Tsv {
                println!(
                    "{}\t{}\t{}\t{}\t{}",
                    t.id,
                    t.toolchain,
                    t.workflow_kind,
                    t.argv.join(" "),
                    t.label
                );
            } else {
                println!(
                    "{}\t[{}]\t{}\t{}",
                    t.id,
                    t.toolchain,
                    t.argv.join(" "),
                    t.label
                );
            }
        }
    })
}

#[allow(clippy::too_many_arguments)]
fn handle_single_action(
    project_opt: Option<&Path>,
    action: ToolchainAction,
    toolchain: Option<String>,
    target: Option<String>,
    work_item: Option<String>,
    dry_run: bool,
    extra_args: Vec<String>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let start = project_opt.unwrap_or_else(|| Path::new("."));
    let resolved = resolve_project(start)?;
    let tc = select_toolchain(&resolved, toolchain)?;
    let adapter = adapter_for(tc)?;
    let spec = adapter.build_command(
        &resolved.manifest_root,
        action,
        target.as_deref(),
        &extra_args,
    )?;
    let argv = spec.argv_strings();

    if dry_run {
        return emit(&argv, mode, |a| {
            if mode == OutputMode::Tsv {
                println!("{}", a.join(" "));
            } else {
                println!("dry-run: {}", a.join(" "));
            }
        });
    }

    let mut store = open_optional_store(&resolved.root)?;
    let (phase_id, work_item_id) = resolve_execution_links(store.as_ref(), work_item.as_deref())?;

    let runner = StdProcessRunner;
    let exec = execute_and_record(
        &runner,
        &spec,
        tc,
        action,
        &resolved.manifest_root,
        phase_id,
        work_item_id,
        store.as_mut(),
    )?;

    emit(&exec, mode, |e| {
        if mode == OutputMode::Tsv {
            println!(
                "{}\t{}\t{}\t{}\t{:?}",
                e.id, e.toolchain, e.workflow_kind, e.status, e.exit_code
            );
        } else {
            println!(
                "workflow={} status={} exit_code={:?}",
                e.id, e.status, e.exit_code
            );
        }
    })
}

fn handle_verify(
    project_opt: Option<&Path>,
    toolchain: Option<String>,
    target: Option<String>,
    work_item: Option<String>,
    dry_run: bool,
    extra_args: Vec<String>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let start = project_opt.unwrap_or_else(|| Path::new("."));
    let resolved = resolve_project(start)?;
    let tc = select_toolchain(&resolved, toolchain)?;
    let adapter = adapter_for(tc)?;
    let actions = verify_actions_for(tc, &resolved.manifest_root);
    if actions.is_empty() {
        return Err(CliError::NotFound(format!(
            "no verification commands available for `{tc}` in {}",
            resolved.manifest_root.display()
        )));
    }

    let mut specs = Vec::with_capacity(actions.len());
    let last_idx = actions.len() - 1;
    for (idx, act) in actions.iter().copied().enumerate() {
        let forward_extras = idx == last_idx;
        let step_target = if forward_extras {
            target.as_deref()
        } else {
            None
        };
        let step_args: &[String] = if forward_extras { &extra_args } else { &[] };
        let spec = adapter.build_command(&resolved.manifest_root, act, step_target, step_args)?;
        specs.push((act, spec));
    }

    if dry_run {
        #[derive(Serialize)]
        struct VerifyDryRun {
            toolchain: ToolchainKind,
            cwd: String,
            steps: Vec<Vec<String>>,
        }
        let steps: Vec<Vec<String>> = specs.iter().map(|(_, s)| s.argv_strings()).collect();
        let out = VerifyDryRun {
            toolchain: tc,
            cwd: resolved.manifest_root.to_string_lossy().into_owned(),
            steps,
        };
        return emit(&out, mode, |o| {
            for s in &o.steps {
                if mode == OutputMode::Tsv {
                    println!("{}\t{}", o.toolchain, s.join(" "));
                } else {
                    println!("dry-run [{}]: {}", o.toolchain, s.join(" "));
                }
            }
        });
    }

    let mut store = open_optional_store(&resolved.root)?;
    let (phase_id, work_item_id) = resolve_execution_links(store.as_ref(), work_item.as_deref())?;
    let runner = StdProcessRunner;
    let mut executions = Vec::with_capacity(specs.len());
    for (act, spec) in specs {
        let exec = execute_and_record(
            &runner,
            &spec,
            tc,
            act,
            &resolved.manifest_root,
            phase_id.clone(),
            work_item_id.clone(),
            store.as_mut(),
        )?;
        executions.push(exec);
    }

    #[derive(Serialize)]
    struct VerifyResult {
        toolchain: ToolchainKind,
        cwd: String,
        executions: Vec<WorkflowExecution>,
    }
    let out = VerifyResult {
        toolchain: tc,
        cwd: resolved.manifest_root.to_string_lossy().into_owned(),
        executions,
    };
    emit(&out, mode, |o| {
        for e in &o.executions {
            if mode == OutputMode::Tsv {
                println!(
                    "{}\t{}\t{}\t{}\t{:?}",
                    e.id, e.toolchain, e.workflow_kind, e.status, e.exit_code
                );
            } else {
                println!(
                    "workflow={} kind={} status={} exit_code={:?}",
                    e.id, e.workflow_kind, e.status, e.exit_code
                );
            }
        }
    })
}

fn handle_history(
    project_opt: Option<&Path>,
    toolchain: Option<String>,
    limit: Option<usize>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let start = project_opt.unwrap_or_else(|| Path::new("."));
    let resolved = resolve_project(start)?;
    let db_path = resolved.root.join(DB_FILENAME);
    reject_symlink(&db_path)?;
    if !db_path.is_file() {
        return Err(CliError::NotFound(format!(
            "project database not found at {}, run `aikya init` first",
            db_path.display()
        )));
    }
    let store = ProjectStore::open(&db_path)?;
    let filter_tc = match toolchain {
        Some(t) => Some(ToolchainKind::parse(&t)?),
        None => None,
    };

    let mut rows: Vec<WorkflowExecution> = store
        .list_workflow_executions()?
        .into_iter()
        .filter(|w| filter_tc.is_none_or(|f| w.toolchain == f))
        .collect();
    if let Some(n) = limit {
        if rows.len() > n {
            rows = rows.split_off(rows.len() - n);
        }
    }

    emit(&rows, mode, |list| {
        for w in list {
            println!(
                "{}\t{}\t{}\t{}\t{:?}",
                w.id, w.toolchain, w.workflow_kind, w.status, w.exit_code
            );
        }
    })
}

#[allow(clippy::too_many_arguments)]
fn execute_and_record(
    runner: &dyn ProcessRunner,
    spec: &aikya_adapters::ProcessSpec,
    toolchain: ToolchainKind,
    action: ToolchainAction,
    cwd: &Path,
    phase_id: Option<String>,
    work_item_id: Option<String>,
    mut store: Option<&mut ProjectStore>,
) -> Result<WorkflowExecution, CliError> {
    let argv = spec.argv_strings();
    let started = unix_now();
    let exec_id = unique_workflow_id(started);
    let cwd_str = cwd.to_string_lossy().into_owned();

    match runner.run(spec) {
        Ok(out) => {
            let finished = unix_now();
            let status = if out.success() {
                ExecutionStatus::Succeeded
            } else {
                ExecutionStatus::Failed
            };
            let exec = WorkflowExecution {
                id: exec_id,
                workflow_kind: action.as_workflow_kind(),
                toolchain,
                command_argv: argv,
                cwd: cwd_str,
                status,
                exit_code: out.exit_code,
                duration_ms: Some(out.duration.as_millis() as u64),
                phase_id,
                work_item_id,
                output_excerpt: combined_excerpt(&out),
                started_at: started,
                finished_at: Some(finished),
            };
            if let Some(ref mut s) = store {
                s.record_workflow_execution(&exec, "cli")?;
            }
            if !out.success() {
                return Err(CliError::Adapter(AdapterError::CommandFailed {
                    program: spec.program.to_string_lossy().into_owned(),
                    exit_code: out.exit_code,
                    stderr: combined_excerpt(&out),
                }));
            }
            Ok(exec)
        }
        Err(AdapterError::Timeout {
            program,
            timeout_ms,
        }) => {
            let finished = unix_now();
            let exec = WorkflowExecution {
                id: exec_id,
                workflow_kind: action.as_workflow_kind(),
                toolchain,
                command_argv: argv,
                cwd: cwd_str,
                status: ExecutionStatus::TimedOut,
                exit_code: None,
                duration_ms: Some(timeout_ms),
                phase_id,
                work_item_id,
                output_excerpt: format!("timed out after {timeout_ms} ms"),
                started_at: started,
                finished_at: Some(finished),
            };
            if let Some(ref mut s) = store {
                let _ = s.record_workflow_execution(&exec, "cli");
            }
            Err(CliError::Adapter(AdapterError::Timeout {
                program,
                timeout_ms,
            }))
        }
        Err(AdapterError::CapabilityMissing(bin)) => {
            let finished = unix_now();
            let exec = WorkflowExecution {
                id: exec_id,
                workflow_kind: action.as_workflow_kind(),
                toolchain,
                command_argv: argv,
                cwd: cwd_str,
                status: ExecutionStatus::Failed,
                exit_code: None,
                duration_ms: Some(0),
                phase_id,
                work_item_id,
                output_excerpt: format!("required capability `{bin}` is unavailable"),
                started_at: started,
                finished_at: Some(finished),
            };
            if let Some(ref mut s) = store {
                let _ = s.record_workflow_execution(&exec, "cli");
            }
            Err(CliError::Adapter(AdapterError::CapabilityMissing(bin)))
        }
        Err(err) => Err(CliError::Adapter(err)),
    }
}

fn select_toolchain(
    resolved: &aikya_adapters::project::ProjectResolution,
    override_tc: Option<String>,
) -> Result<ToolchainKind, CliError> {
    if let Some(t) = override_tc {
        return ToolchainKind::parse(&t).map_err(Into::into);
    }
    if let Some(ref manifest) = resolved.manifest {
        if let Some(primary) = manifest.toolchains.primary {
            if primary != ToolchainKind::Generic {
                return Ok(primary);
            }
        }
    }
    resolved
        .toolchains
        .first()
        .copied()
        .ok_or_else(|| CliError::NotFound("no language toolchain detected".to_string()))
}

fn open_optional_store(root: &Path) -> Result<Option<ProjectStore>, CliError> {
    let db_path = root.join(DB_FILENAME);
    reject_symlink(&db_path)?;
    reject_symlink(&root.join(".aikya.db-wal"))?;
    reject_symlink(&root.join(".aikya.db-shm"))?;
    if !db_path.is_file() {
        return Ok(None);
    }
    Ok(Some(ProjectStore::open(&db_path)?))
}

fn resolve_execution_links(
    store: Option<&ProjectStore>,
    work_item: Option<&str>,
) -> Result<(Option<String>, Option<String>), CliError> {
    let Some(s) = store else {
        if let Some(wi) = work_item {
            return Err(CliError::NotFound(format!(
                "cannot resolve work item `{wi}` without an initialized project database"
            )));
        }
        return Ok((None, None));
    };
    let phase_id = s.project_state().ok().map(|st| st.current_phase);
    let work_item_id = match work_item {
        Some(key) => Some(s.get_work_item(key)?.id),
        None => None,
    };
    Ok((phase_id, work_item_id))
}

fn combined_excerpt(out: &ProcessOutput) -> String {
    let stdout = out.stdout_lossy();
    let stderr = out.stderr_lossy();
    let combined = match (stdout.trim(), stderr.trim()) {
        ("", "") => String::new(),
        (s, "") => s.to_string(),
        ("", e) => e.to_string(),
        (s, e) => format!("{s}\n{e}"),
    };
    combined.chars().take(512).collect()
}

fn unique_workflow_id(now: i64) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let seq = WF_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("wf-{now}-{nanos:09}-{}-{seq:06}", std::process::id())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Cli;
    use crate::commands::dispatch;
    use crate::commands::init::tests::{env_lock, ScopedEnv};
    use crate::commands::init::{handle as init_handle, InitArgs};
    use clap::Parser;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn run_list_is_passive_against_untrusted_sentinels() {
        let dir = tempdir().unwrap();
        let canary = dir.path().join("PWNED");
        fs::write(dir.path().join("Cargo.toml"), "[package]\nname='x'\n").unwrap();
        fs::write(
            dir.path().join(".envrc"),
            format!("touch '{}'\n", canary.display()),
        )
        .unwrap();
        fs::write(
            dir.path().join("Justfile"),
            format!("default:\n\ttouch '{}'\n", canary.display()),
        )
        .unwrap();
        fs::write(
            dir.path().join("Makefile"),
            format!("all:\n\ttouch '{}'\n", canary.display()),
        )
        .unwrap();

        handle(
            RunArgs {
                command: RunCommand::List {
                    toolchain: None,
                    path: Some(dir.path().to_path_buf()),
                },
            },
            None,
            OutputMode::Quiet,
        )
        .unwrap();
        assert!(!canary.exists());
    }

    #[test]
    fn run_exec_returns_exit_4_when_binary_missing_and_records_failure() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let base = tempdir().unwrap();
        let state_dir = tempdir().unwrap();
        let _xdg = ScopedEnv::set("XDG_STATE_HOME", state_dir.path());
        let empty_bin = base.path().join("empty");
        fs::create_dir_all(&empty_bin).unwrap();
        let _path = ScopedEnv::set("PATH", &empty_bin);

        let proj = base.path().join("rust-missing");
        fs::create_dir_all(&proj).unwrap();
        fs::write(proj.join("Cargo.toml"), "[package]\nname='demo'\n").unwrap();

        init_handle(
            InitArgs {
                path: Some(proj.clone()),
                name: None,
                slug: None,
                template: "minimal-v1".to_string(),
                toolchain: None,
                lang: vec![],
                no_scaffold: true,
                force: false,
            },
            None,
            OutputMode::Quiet,
        )
        .unwrap();

        // Dry run works even with missing binary.
        let dry_cli = Cli::try_parse_from([
            "aikya",
            "--quiet",
            "--project",
            proj.to_str().unwrap(),
            "run",
            "build",
            "--dry-run",
        ])
        .unwrap();
        dispatch(dry_cli).unwrap();

        let err = handle(
            RunArgs {
                command: RunCommand::Build {
                    toolchain: None,
                    target: None,
                    work_item: None,
                    dry_run: false,
                    extra_args: vec![],
                },
            },
            Some(&proj),
            OutputMode::Quiet,
        )
        .unwrap_err();
        assert_eq!(err.exit_code().as_i32(), 4);

        let store = ProjectStore::open(proj.join(".aikya.db")).unwrap();
        let history = store.list_workflow_executions().unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].status, ExecutionStatus::Failed);
        assert_eq!(history[0].phase_id.as_deref(), Some("active"));
    }

    #[test]
    fn run_verify_records_executions_and_returns_exit_5_on_failing_command() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let base = tempdir().unwrap();
        let state_dir = tempdir().unwrap();
        let _xdg = ScopedEnv::set("XDG_STATE_HOME", state_dir.path());

        let proj = base.path().join("failing rust");
        fs::create_dir_all(proj.join("src")).unwrap();
        let _target_dir = ScopedEnv::set("CARGO_TARGET_DIR", &proj.join("target"));
        fs::write(
            proj.join("Cargo.toml"),
            "[package]\nname = \"failing-rust\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        fs::write(
            proj.join("src/lib.rs"),
            "#[cfg(test)]\nmod tests {\n    #[test]\n    fn fails() { assert_eq!(1, 2); }\n}\n",
        )
        .unwrap();

        init_handle(
            InitArgs {
                path: Some(proj.clone()),
                name: None,
                slug: None,
                template: "minimal-v1".to_string(),
                toolchain: None,
                lang: vec![],
                no_scaffold: true,
                force: false,
            },
            None,
            OutputMode::Quiet,
        )
        .unwrap();

        let err = handle(
            RunArgs {
                command: RunCommand::Verify {
                    toolchain: None,
                    target: None,
                    work_item: None,
                    dry_run: false,
                    extra_args: vec![],
                },
            },
            Some(&proj),
            OutputMode::Quiet,
        )
        .unwrap_err();
        assert_eq!(err.exit_code().as_i32(), 5);

        // Fix test and re-run verify + history in same second to confirm no ID collisions.
        fs::write(
            proj.join("src/lib.rs"),
            "#[cfg(test)]\nmod tests {\n    #[test]\n    fn passes() { assert_eq!(2, 2); }\n}\n",
        )
        .unwrap();
        let cli = Cli::try_parse_from([
            "aikya",
            "--json",
            "--project",
            proj.to_str().unwrap(),
            "run",
            "verify",
        ])
        .unwrap();
        dispatch(cli).unwrap();

        let hist_cli = Cli::try_parse_from([
            "aikya",
            "--tsv",
            "--project",
            proj.to_str().unwrap(),
            "run",
            "history",
            "--limit",
            "2",
        ])
        .unwrap();
        dispatch(hist_cli).unwrap();

        let store = ProjectStore::open(proj.join(".aikya.db")).unwrap();
        let history = store.list_workflow_executions().unwrap();
        assert_eq!(history.len(), 4);
        assert_eq!(history[0].workflow_kind, aikya_domain::WorkflowKind::Check);
        assert_eq!(history[0].status, ExecutionStatus::Succeeded);
        assert_eq!(history[1].workflow_kind, aikya_domain::WorkflowKind::Test);
        assert_eq!(history[1].status, ExecutionStatus::Failed);
        assert_eq!(history[2].status, ExecutionStatus::Succeeded);
        assert_eq!(history[3].status, ExecutionStatus::Succeeded);
        assert_eq!(history[3].phase_id.as_deref(), Some("active"));
    }
}
