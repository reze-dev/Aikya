use std::fs;
use std::path::{Path, PathBuf};

use aikya_adapters::{detect_toolchains, session_name_for, CliGitAdapter, GitAdapter, StdProcessRunner};
use aikya_domain::ToolchainKind;
use aikya_store::{unix_now, GlobalRegistry, RegisteredProject};
use clap::{Args, Subcommand};
use serde::Serialize;

use crate::commands::{emit, open_project_store, DB_FILENAME, MANIFEST_FILENAME};
use crate::error::CliError;
use crate::output::OutputMode;

#[derive(Debug, Args)]
pub struct ProjectArgs {
    #[command(subcommand)]
    pub command: ProjectCommand,
}

#[derive(Debug, Subcommand)]
pub enum ProjectCommand {
    #[command(about = "Resolve project root and Git worktree identity.")]
    Resolve {
        #[arg(value_name = "PATH", help = "Directory path to resolve.")]
        path: Option<PathBuf>,
    },
    #[command(about = "List registered projects in the cross-project index.")]
    List,
    #[command(about = "Show current project state and manifest metadata.")]
    Info,
    #[command(about = "Register the current project in the cross-project index.")]
    Register,
    #[command(about = "Remove a project from the cross-project index.")]
    Remove {
        #[arg(help = "Project identifier or slug to remove.")]
        id_or_slug: String,
    },
}

pub fn handle(
    args: ProjectArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    match args.command {
        ProjectCommand::Resolve { path } => {
            let target = path
                .or_else(|| project_opt.map(Path::to_path_buf))
                .unwrap_or_else(|| PathBuf::from("."));
            let canon = fs::canonicalize(&target).map_err(|_| {
                CliError::NotFound(format!("path does not exist: {}", target.display()))
            })?;
            let runner = StdProcessRunner;
            let git = CliGitAdapter::new(&runner);
            let wt = git.resolve_worktree(&canon).ok();
            let resolved_root = wt
                .as_ref()
                .map(|w| w.top_level.clone())
                .unwrap_or_else(|| canon.clone());
            let toolchains = detect_toolchains(&resolved_root);

            #[derive(Serialize)]
            struct ResolveResult {
                input_path: String,
                root: String,
                is_git: bool,
                is_linked_worktree: bool,
                branch: Option<String>,
                toolchains: Vec<ToolchainKind>,
                session_name: String,
            }
            let res = ResolveResult {
                input_path: canon.to_string_lossy().into_owned(),
                root: resolved_root.to_string_lossy().into_owned(),
                is_git: wt.is_some(),
                is_linked_worktree: wt.as_ref().is_some_and(|w| w.is_linked_worktree),
                branch: wt.and_then(|w| w.branch),
                toolchains,
                session_name: session_name_for(&resolved_root),
            };
            emit(&res, mode, |r| {
                println!(
                    "root={}\tsession={}\tbranch={}",
                    r.root,
                    r.session_name,
                    r.branch.as_deref().unwrap_or("-")
                );
            })
        }
        ProjectCommand::List => {
            let reg = GlobalRegistry::open_default()?;
            let entries = reg.list()?;
            emit(&entries, mode, |list| {
                for p in list {
                    println!(
                        "{}\t{}\t{}\t{}",
                        p.slug, p.current_phase, p.template_id, p.root_path
                    );
                }
            })
        }
        ProjectCommand::Info => {
            let (_, store) = open_project_store(project_opt)?;
            let state = store.project_state()?;
            emit(&state, mode, |s| {
                println!(
                    "{} ({}) phase={} template={} v{}",
                    s.name, s.slug, s.current_phase, s.template_id, s.template_version
                );
            })
        }
        ProjectCommand::Register => {
            let (root, store) = open_project_store(project_opt)?;
            let state = store.project_state()?;
            let now = unix_now();
            let entry = RegisteredProject {
                project_id: state.project_id,
                slug: state.slug,
                name: state.name,
                root_path: root.to_string_lossy().into_owned(),
                manifest_path: root.join(MANIFEST_FILENAME).to_string_lossy().into_owned(),
                db_path: root.join(DB_FILENAME).to_string_lossy().into_owned(),
                template_id: state.template_id,
                template_version: state.template_version,
                current_phase: state.current_phase,
                last_opened_at: now,
                updated_at: now,
            };
            let mut reg = GlobalRegistry::open_default()?;
            reg.upsert(&entry)?;
            emit(&entry, mode, |e| {
                println!("Registered {} ({})", e.slug, e.root_path)
            })
        }
        ProjectCommand::Remove { id_or_slug } => {
            let mut reg = GlobalRegistry::open_default()?;
            let removed = reg.remove_by_id_or_slug(&id_or_slug)?;
            emit(&removed, mode, |n| println!("Removed {n} entries"))
        }
    }
}
