use std::path::PathBuf;

use aikya_adapters::{
    runway_session_name, CliNeovimAdapter, EditorOpenRequest, NeovimAdapter, RuntimeRoot,
    StdProcessRunner,
};
use clap::{Args, Subcommand};
use serde::Serialize;

use crate::commands::{current_uid, emit};
use crate::error::CliError;
use crate::output::OutputMode;

#[derive(Debug, Args)]
pub struct EditorArgs {
    #[command(subcommand)]
    pub command: EditorCommand,
}

#[derive(Debug, Subcommand)]
pub enum EditorCommand {
    #[command(about = "Route files to a verified Managed Editor or local Neovim.")]
    Open {
        #[arg(long, help = "Explicit Origin Pane identifier.")]
        pane: Option<String>,
        #[arg(long, help = "Target line number for a single file.")]
        line: Option<u32>,
        #[arg(long, help = "Target column number for a single file.")]
        column: Option<u32>,
        #[arg(long, help = "Permit creating a Managed Editor window when missing.")]
        create: bool,
        #[arg(long, help = "Print route plan without spawning Neovim.")]
        dry_run: bool,
        #[arg(required = true, help = "Files to open.")]
        files: Vec<PathBuf>,
    },
    #[command(about = "Inspect Runtime Root and socket path constraints.")]
    Status,
}

pub fn handle(args: EditorArgs, mode: OutputMode) -> Result<(), CliError> {
    match args.command {
        EditorCommand::Open {
            pane,
            line,
            column,
            create,
            dry_run,
            files,
        } => {
            let req = EditorOpenRequest {
                files,
                line,
                column,
                create_if_missing: create,
                origin_pane: pane,
                session_name: None,
            };
            if dry_run {
                #[derive(Serialize)]
                struct Plan {
                    files: usize,
                    create: bool,
                }
                return emit(
                    &Plan {
                        files: req.files.len(),
                        create: req.create_if_missing,
                    },
                    mode,
                    |p| println!("dry-run: files={} create={}", p.files, p.create),
                );
            }
            let runner = StdProcessRunner;
            let nvim = CliNeovimAdapter::new(&runner);
            let res = nvim.open_files(None, &req)?;
            emit(&res, mode, |r| {
                println!("mode={} files={}", r.mode, r.files_opened)
            })
        }
        EditorCommand::Status => {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/tmp"));
            let xdg = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
            let uid = current_uid();
            let root = RuntimeRoot::resolve(uid, xdg.as_deref(), None);
            #[derive(Serialize)]
            struct EditorStatus {
                runtime_root: String,
                runway_session: String,
            }
            let status = EditorStatus {
                runtime_root: root.path.to_string_lossy().into_owned(),
                runway_session: runway_session_name(&home),
            };
            emit(&status, mode, |s| {
                println!("runtime_root={} runway={}", s.runtime_root, s.runway_session);
            })
        }
    }
}
