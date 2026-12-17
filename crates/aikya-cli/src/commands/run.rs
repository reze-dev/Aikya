use std::path::Path;

use aikya_adapters::{
    adapter_for, detect_toolchains, ProcessRunner, StdProcessRunner, ToolchainAction,
};
use aikya_domain::{ToolchainKind, WorkflowExecution};
use aikya_store::unix_now;
use clap::{Args, Subcommand};

use crate::commands::{emit, open_project_store, resolve_project_root};
use crate::error::CliError;
use crate::output::OutputMode;

#[derive(Debug, Args)]
pub struct RunArgs {
    #[command(subcommand)]
    pub command: RunCommand,
}

#[derive(Debug, Subcommand)]
pub enum RunCommand {
    #[command(about = "Run a toolchain action via the safe Process Runner.")]
    Exec {
        #[arg(help = "Toolchain action such as check, build, test, lint, or format.")]
        action: String,
        #[arg(long, help = "Override detected language toolchain.")]
        toolchain: Option<String>,
        #[arg(long, help = "Specific package or target name.")]
        target: Option<String>,
        #[arg(long, help = "Dry-run command without executing a subprocess.")]
        dry_run: bool,
        #[arg(last = true, help = "Extra arguments passed after double hyphen.")]
        extra_args: Vec<String>,
    },
    #[command(about = "List recorded workflow executions.")]
    History,
}

pub fn handle(
    args: RunArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let root = resolve_project_root(project_opt)?;
    match args.command {
        RunCommand::Exec {
            action,
            toolchain,
            target,
            dry_run,
            extra_args,
        } => {
            let tc = match toolchain {
                Some(t) => ToolchainKind::parse(&t)?,
                None => detect_toolchains(&root)
                    .into_iter()
                    .next()
                    .ok_or_else(|| CliError::NotFound("no language toolchain detected".to_string()))?,
            };
            let act = match action.trim().to_ascii_lowercase().as_str() {
                "build" => ToolchainAction::Build,
                "test" => ToolchainAction::Test,
                "check" => ToolchainAction::Check,
                "lint" => ToolchainAction::Lint,
                "format" | "fmt" => ToolchainAction::Format,
                "run" => ToolchainAction::Run,
                "doc" => ToolchainAction::Doc,
                other => return Err(CliError::InvalidArgs(format!("unknown action `{other}`"))),
            };
            let adapter = adapter_for(tc)?;
            let spec = adapter.build_command(&root, act, target.as_deref(), &extra_args)?;
            let argv = spec.argv_strings();
            if dry_run {
                return emit(&argv, mode, |a| println!("dry-run: {}", a.join(" ")));
            }

            let runner = StdProcessRunner;
            let started = unix_now();
            let out = runner.run(&spec)?;
            let finished = unix_now();
            let status = if out.success() {
                aikya_domain::ExecutionStatus::Succeeded
            } else {
                aikya_domain::ExecutionStatus::Failed
            };
            let exec = WorkflowExecution {
                id: format!("wf-{started}"),
                workflow_kind: act.as_workflow_kind(),
                toolchain: tc,
                command_argv: argv,
                cwd: root.to_string_lossy().into_owned(),
                status,
                exit_code: out.exit_code,
                duration_ms: Some(out.duration.as_millis() as u64),
                phase_id: None,
                work_item_id: None,
                output_excerpt: out.stdout_lossy().chars().take(512).collect(),
                started_at: started,
                finished_at: Some(finished),
            };
            if let Ok((_, mut store)) = open_project_store(Some(&root)) {
                let _ = store.record_workflow_execution(&exec, "cli");
            }
            emit(&exec, mode, |e| {
                println!(
                    "workflow={} status={} exit_code={:?}",
                    e.id, e.status, e.exit_code
                );
            })
        }
        RunCommand::History => {
            let (_, store) = open_project_store(Some(&root))?;
            let rows = store.list_workflow_executions()?;
            emit(&rows, mode, |list| {
                for w in list {
                    println!(
                        "{}\t{}\t{}\t{:?}",
                        w.id, w.toolchain, w.status, w.exit_code
                    );
                }
            })
        }
    }
}
