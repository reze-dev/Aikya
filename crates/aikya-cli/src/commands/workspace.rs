use std::fs;
use std::path::Path;

use aikya_adapters::{detect_toolchains, session_name_for, CliTmuxAdapter, StdProcessRunner, TmuxAdapter};
use clap::{Args, Subcommand};
use serde::Serialize;

use crate::commands::{emit, resolve_project_root};
use crate::error::CliError;
use crate::output::OutputMode;

#[derive(Debug, Args)]
pub struct WorkspaceArgs {
    #[command(subcommand)]
    pub command: WorkspaceCommand,
}

#[derive(Debug, Subcommand)]
pub enum WorkspaceCommand {
    #[command(about = "Resolve a root and ensure one Tmux workspace session.")]
    Open {
        #[arg(value_name = "PATH", help = "Target workspace directory.")]
        path: Option<std::path::PathBuf>,
        #[arg(long, help = "Dry-run target resolution without creating a session.")]
        dry_run: bool,
    },
    #[command(about = "List active Tmux sessions.")]
    List,
    #[command(about = "Detect workspace layout from project markers.")]
    Detect {
        #[arg(value_name = "PATH", help = "Directory to inspect.")]
        path: Option<std::path::PathBuf>,
    },
    #[command(about = "Close an existing managed Tmux session.")]
    Close {
        #[arg(help = "Tmux session name to close.")]
        session: String,
    },
}

pub fn handle(
    args: WorkspaceArgs,
    project_opt: Option<&Path>,
    yes: bool,
    mode: OutputMode,
) -> Result<(), CliError> {
    let runner = StdProcessRunner;
    let tmux = CliTmuxAdapter::new(&runner);
    match args.command {
        WorkspaceCommand::Open { path, dry_run } => {
            let target = path
                .or_else(|| project_opt.map(Path::to_path_buf))
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            let canon = fs::canonicalize(&target)?;
            let name = session_name_for(&canon);
            if !dry_run && !tmux.has_session(&name)? {
                tmux.create_session(&name, &canon)?;
            }
            #[derive(Serialize)]
            struct WsOpen {
                session_name: String,
                root: String,
                dry_run: bool,
            }
            let out = WsOpen {
                session_name: name,
                root: canon.to_string_lossy().into_owned(),
                dry_run,
            };
            emit(&out, mode, |o| {
                println!("session={} root={}", o.session_name, o.root)
            })
        }
        WorkspaceCommand::List => {
            let sessions = tmux.list_sessions()?;
            emit(&sessions, mode, |rows| {
                for s in rows {
                    println!("{}\t{}\t{}", s.id, s.name, s.path.display());
                }
            })
        }
        WorkspaceCommand::Detect { path } => {
            let root = resolve_project_root(path.as_deref().or(project_opt))?;
            let detected = detect_toolchains(&root);
            let layout = detected
                .first()
                .map(|t| t.as_str())
                .unwrap_or("general")
                .to_string();
            emit(&layout, mode, |l| println!("{l}"))
        }
        WorkspaceCommand::Close { session } => {
            if !yes {
                return Err(CliError::PolicyRefusal(
                    "pass --yes to confirm closing a Tmux session".to_string(),
                ));
            }
            tmux.kill_session(&session)?;
            emit(&session, mode, |s| println!("Closed session {s}"))
        }
    }
}
