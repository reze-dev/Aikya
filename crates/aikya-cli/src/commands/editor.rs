use std::fs;
use std::path::PathBuf;

use aikya_adapters::doctor::inspect_runtime_health;
use aikya_adapters::nvim::{
    CliNeovimAdapter, EditorManageOptions, EditorOpenRequest, ManagedEditorInstance, RuntimeRoot,
};
use aikya_adapters::tmux::CliTmuxAdapter;
use aikya_adapters::{runway_session_name, StdProcessRunner};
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
        #[arg(long, help = "Explicit target Tmux session name or identifier.")]
        session_name: Option<String>,
        #[arg(long, value_name = "PATH", help = "Working directory when creating a Managed Editor.")]
        cwd: Option<PathBuf>,
        #[arg(long, help = "Target line number for a single file.")]
        line: Option<u32>,
        #[arg(long, help = "Target column number for a single file.")]
        column: Option<u32>,
        #[arg(long, help = "Permit creating a Managed Editor window when missing.")]
        create: bool,
        #[arg(long, help = "Focus the Managed Editor window and pane after routing.")]
        focus: bool,
        #[arg(long, help = "Run local Neovim fallback if no Managed Editor exists.")]
        fallback: bool,
        #[arg(long, help = "Print route plan without spawning Neovim.")]
        dry_run: bool,
        #[arg(value_name = "PATH", help = "Files to open.")]
        files: Vec<PathBuf>,
    },
    #[command(about = "List verified active Managed Editor socket instances.")]
    Instances {
        #[arg(long, help = "Include stale or unverified Managed Editor entries.")]
        all: bool,
    },
    #[command(about = "Inspect Runtime Root and socket path constraints.")]
    Status,
}

pub fn handle(args: EditorArgs, mode: OutputMode) -> Result<(), CliError> {
    let runner = StdProcessRunner;
    let uid = current_uid();
    let xdg_runtime = non_empty_env_path("XDG_RUNTIME_DIR");
    let tmp_dir = non_empty_env_path("TMPDIR");

    match args.command {
        EditorCommand::Open {
            pane,
            session_name,
            cwd,
            line,
            column,
            create,
            focus,
            fallback,
            dry_run,
            files,
        } => {
            let req = EditorOpenRequest {
                files,
                line,
                column,
                create_if_missing: create,
                origin_pane: pane,
                session_name,
            };
            let opts = EditorManageOptions {
                focus,
                cwd,
                allow_local_fallback: fallback,
                dry_run,
                uid,
                xdg_runtime_dir: xdg_runtime,
                tmp_dir,
            };
            let tmux = CliTmuxAdapter::new(&runner);
            let nvim = CliNeovimAdapter::new(&runner);
            let res = nvim.open_managed(&tmux, &req, &opts)?;
            emit(&res, mode, |r| {
                println!(
                    "mode={} socket={} files={}",
                    r.mode,
                    r.socket
                        .as_ref()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "-".to_string()),
                    r.files_opened
                )
            })
        }
        EditorCommand::Instances { all } => {
            let root = RuntimeRoot::resolve_live(uid, xdg_runtime.as_deref(), tmp_dir.as_deref());
            let nvim = CliNeovimAdapter::new(&runner);
            let mut instances: Vec<ManagedEditorInstance> = nvim.list_instances(&root, uid);
            if !all {
                instances.retain(|inst| inst.verified);
            }
            emit(&instances, mode, |rows| {
                for inst in rows {
                    let sock = inst
                        .meta
                        .as_ref()
                        .map(|m| m.socket.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "-".to_string());
                    let sess = inst
                        .meta
                        .as_ref()
                        .map(|m| m.session_id.as_str())
                        .unwrap_or("-");
                    println!(
                        "{}\t{}\t{}\t{}",
                        if inst.verified { "verified" } else { "stale" },
                        sess,
                        inst.serving_pid.map(|p| p.to_string()).unwrap_or_else(|| "-".to_string()),
                        sock
                    );
                }
            })
        }
        EditorCommand::Status => {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/tmp"));
            let canon_home = fs::canonicalize(&home).unwrap_or(home);
            let health = inspect_runtime_health(
                &runner,
                uid,
                xdg_runtime.as_deref(),
                tmp_dir.as_deref(),
            );
            #[derive(Serialize)]
            struct EditorStatus {
                runtime_root: String,
                runway_session: String,
                exists: bool,
                is_symlink: bool,
                owner_matches: bool,
                mode_octal: Option<String>,
                sun_path_within_limit: bool,
                active_instances: usize,
                stale_instances: usize,
            }
            let status = EditorStatus {
                runtime_root: health.path.to_string_lossy().into_owned(),
                runway_session: runway_session_name(&canon_home),
                exists: health.exists,
                is_symlink: health.is_symlink,
                owner_matches: health.owner_matches,
                mode_octal: health.mode_octal,
                sun_path_within_limit: health.sun_path_within_limit,
                active_instances: health.active_editors.len(),
                stale_instances: health.stale_editors.len(),
            };
            emit(&status, mode, |s| {
                println!(
                    "runtime_root={} runway={} active={} stale={}",
                    s.runtime_root, s.runway_session, s.active_instances, s.stale_instances
                );
            })
        }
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
    fn editor_open_rejects_line_on_multiple_files_and_exit3_when_absent() {
        let _guard = test_env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::Builder::new().prefix("ak-ed-cli-").tempdir().unwrap();
        let rt = tmp.path().join("rt");
        fs::create_dir_all(&rt).unwrap();
        let _home = TestScopedEnv::set("HOME", tmp.path());
        let _xdg_rt = TestScopedEnv::set("XDG_RUNTIME_DIR", &rt);
        let multi_err = handle(
            EditorArgs {
                command: EditorCommand::Open {
                    pane: None,
                    session_name: None,
                    cwd: None,
                    line: Some(10),
                    column: None,
                    create: false,
                    focus: false,
                    fallback: false,
                    dry_run: true,
                    files: vec![PathBuf::from("a.rs"), PathBuf::from("b.rs")],
                },
            },
            OutputMode::Quiet,
        )
        .unwrap_err();
        assert_eq!(multi_err.exit_code().as_i32(), 2);

        if std::env::var_os("TMUX").is_none_or(|v| v.is_empty()) {
            let absent_err = handle(
                EditorArgs {
                    command: EditorCommand::Open {
                        pane: None,
                        session_name: None,
                        cwd: None,
                        line: None,
                        column: None,
                        create: false,
                        focus: false,
                        fallback: false,
                        dry_run: false,
                        files: vec![PathBuf::from("a.rs")],
                    },
                },
                OutputMode::Quiet,
            )
            .unwrap_err();
            assert_eq!(absent_err.exit_code().as_i32(), 3);
        }

        handle(
            EditorArgs {
                command: EditorCommand::Instances { all: true },
            },
            OutputMode::Quiet,
        )
        .unwrap();
        handle(
            EditorArgs {
                command: EditorCommand::Status,
            },
            OutputMode::Quiet,
        )
        .unwrap();
    }
}
