use std::fs;
use std::path::{Path, PathBuf};

use aikya_adapters::nvim::{EditorManageOptions, EditorOpenRequest, RuntimeRoot};
use aikya_adapters::tmux::CliTmuxAdapter;
use aikya_adapters::{
    find_in_path, AdapterError, CliGitAdapter, CliNeovimAdapter, GitAdapter, StdProcessRunner,
    TmuxAdapter,
};
use aikya_domain::{topological_order, DependencyKind, WorkItem, WorkItemStatus};
use aikya_store::unix_now;
use clap::{Args, Subcommand};
use serde::Serialize;

use crate::commands::{current_uid, emit, open_project_store, sanitize_slug};
use crate::error::CliError;
use crate::output::OutputMode;

#[derive(Debug, Args)]
pub struct WorkArgs {
    #[command(subcommand)]
    pub command: WorkCommand,
}

#[derive(Debug, Subcommand)]
pub enum WorkCommand {
    #[command(about = "List unblocked work items in dependency order.")]
    Queue,
    #[command(about = "Prepare worktree, workspace, editor, and start a work item.")]
    Start {
        #[arg(help = "Work item identifier or key.")]
        id_or_key: String,
        #[arg(long, value_name = "PATH", help = "Override dedicated Git worktree path.")]
        worktree: Option<PathBuf>,
        #[arg(long, help = "Override Git branch name for the worktree.")]
        branch: Option<String>,
        #[arg(long, help = "Skip creating or updating the Tmux workspace session.")]
        no_tmux: bool,
        #[arg(long, help = "Skip starting the Managed Editor inside Tmux.")]
        no_editor: bool,
        #[arg(long, help = "Print planned work setup without mutating state.")]
        dry_run: bool,
    },
    #[command(about = "Verify clean worktree state and mark a work item done.")]
    Finish {
        #[arg(help = "Work item identifier or key.")]
        id_or_key: String,
        #[arg(long, value_name = "PATH", help = "Explicit Git worktree path to check.")]
        worktree: Option<PathBuf>,
        #[arg(long, help = "Explicit Git branch name for locating the worktree.")]
        branch: Option<String>,
        #[arg(long, help = "Allow finishing when uncommitted files exist.")]
        allow_dirty: bool,
    },
    #[command(about = "Show work item, worktree, Tmux session, and editor status.")]
    Status {
        #[arg(help = "Optional work item identifier or key.")]
        id_or_key: Option<String>,
    },
    #[command(about = "Mark a work item as done.")]
    Done {
        #[arg(help = "Work item identifier or key.")]
        id_or_key: String,
    },
}

#[derive(Debug, Serialize)]
struct WorkStartResult {
    item: WorkItem,
    worktree_path: String,
    worktree_created: bool,
    branch: Option<String>,
    session_id: Option<String>,
    session_name: Option<String>,
    editor_socket: Option<String>,
    editor_mode: Option<String>,
    dry_run: bool,
}

#[derive(Debug, Serialize)]
struct WorkFinishResult {
    item: WorkItem,
    worktree_path: String,
    clean: bool,
    dirty_count: usize,
}

pub fn handle(
    args: WorkArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let (project_root, mut store) = open_project_store(project_opt)?;
    let runner = StdProcessRunner;
    let git = CliGitAdapter::new(&runner);
    let tmux = CliTmuxAdapter::new(&runner);

    match args.command {
        WorkCommand::Queue => {
            let items = store.list_work_items(None, None)?;
            let deps = store.list_dependencies()?;
            let ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
            let order = topological_order(&ids, &deps)?;
            let ordered: Vec<WorkItem> = order
                .into_iter()
                .filter_map(|id| {
                    items
                        .iter()
                        .find(|i| i.id == id && !i.status.is_closed())
                        .cloned()
                })
                .collect();
            emit(&ordered, mode, |rows| {
                for i in rows {
                    println!("{}\t{}\t{}\t{}", i.key, i.kind, i.status, i.title);
                }
            })
        }
        WorkCommand::Start {
            id_or_key,
            worktree,
            branch,
            no_tmux,
            no_editor,
            dry_run,
        } => {
            let item = store.get_work_item(&id_or_key)?;
            let branch_name = branch.unwrap_or_else(|| default_branch_for_item(&item.key));
            let target_wt = worktree.unwrap_or_else(|| default_worktree_dir(&project_root, &item.key));
            let in_git = git.resolve_worktree(&project_root).is_ok();

            if dry_run {
                let res = WorkStartResult {
                    item,
                    worktree_path: if in_git {
                        target_wt.to_string_lossy().into_owned()
                    } else {
                        project_root.to_string_lossy().into_owned()
                    },
                    worktree_created: false,
                    branch: if in_git { Some(branch_name) } else { None },
                    session_id: None,
                    session_name: None,
                    editor_socket: None,
                    editor_mode: None,
                    dry_run: true,
                };
                return emit(&res, mode, |r| {
                    println!(
                        "dry-run start={} worktree={} branch={}",
                        r.item.key,
                        r.worktree_path,
                        r.branch.as_deref().unwrap_or("-")
                    )
                });
            }

            let (worktree_path, worktree_created, active_branch) = if in_git {
                let ensured = git.ensure_worktree(&project_root, &target_wt, &branch_name)?;
                (ensured.path, ensured.created, Some(ensured.branch))
            } else {
                (project_root.clone(), false, None)
            };

            let uid = current_uid();
            let xdg_runtime = non_empty_env_path("XDG_RUNTIME_DIR");
            let tmp_dir = non_empty_env_path("TMPDIR");
            let runtime = RuntimeRoot::resolve_live(uid, xdg_runtime.as_deref(), tmp_dir.as_deref());

            let mut session_id = None;
            let mut session_name = None;
            let mut editor_socket = None;
            let mut editor_mode = None;

            if !no_tmux && find_in_path("tmux").is_some() {
                let _ = runtime.ensure_dir(uid);
                match tmux.ensure_workspace_session(
                    &worktree_path,
                    Some(&git),
                    Some(&runtime.path),
                ) {
                    Ok(outcome) => {
                        session_id = Some(outcome.session.id.clone());
                        session_name = Some(outcome.session.name.clone());

                        if !no_editor && find_in_path("nvim").is_some() {
                            let nvim = CliNeovimAdapter::new(&runner);
                            match nvim.open_managed(
                                &tmux,
                                &EditorOpenRequest {
                                    files: Vec::new(),
                                    line: None,
                                    column: None,
                                    create_if_missing: true,
                                    origin_pane: None,
                                    session_name: Some(outcome.session.id.clone()),
                                },
                                &EditorManageOptions {
                                    focus: true,
                                    cwd: Some(worktree_path.clone()),
                                    allow_local_fallback: false,
                                    dry_run: false,
                                    uid,
                                    xdg_runtime_dir: xdg_runtime,
                                    tmp_dir,
                                },
                            ) {
                                Ok(ed_res) => {
                                    editor_socket =
                                        ed_res.socket.map(|p| p.to_string_lossy().into_owned());
                                    editor_mode = Some(ed_res.mode);
                                }
                                Err(AdapterError::CapabilityMissing(_)) => {}
                                Err(err) => {
                                    if mode != OutputMode::Json && mode != OutputMode::Quiet {
                                        eprintln!("warning: Managed Editor skipped: {err}");
                                    }
                                }
                            }
                        }
                    }
                    Err(AdapterError::CapabilityMissing(_)) => {}
                    Err(err @ AdapterError::PolicyRefusal(_)) => return Err(err.into()),
                    Err(err) => {
                        if mode != OutputMode::Json && mode != OutputMode::Quiet {
                            eprintln!("warning: Tmux session skipped: {err}");
                        }
                    }
                }
            }

            let updated = store.update_work_item_status(
                &item.id,
                WorkItemStatus::InProgress,
                "cli",
                Some("aikya work start"),
                unique_unix_timestamp(&store, &item.id),
            )?;

            let res = WorkStartResult {
                item: updated,
                worktree_path: worktree_path.to_string_lossy().into_owned(),
                worktree_created,
                branch: active_branch,
                session_id,
                session_name,
                editor_socket,
                editor_mode,
                dry_run: false,
            };
            emit(&res, mode, |r| {
                println!(
                    "Started {} worktree={} session={}",
                    r.item.key,
                    r.worktree_path,
                    r.session_name.as_deref().unwrap_or("-")
                )
            })
        }
        WorkCommand::Finish {
            id_or_key,
            worktree,
            branch,
            allow_dirty,
        } => {
            let item = store.get_work_item(&id_or_key)?;
            let branch_name = branch.unwrap_or_else(|| default_branch_for_item(&item.key));
            let wt_path = resolve_issue_worktree(&git, &project_root, &item.key, worktree.as_deref(), &branch_name);

            let mut dirty_count = 0usize;
            if git.resolve_worktree(&wt_path).is_ok() {
                let status = git.status_porcelain(&wt_path)?;
                dirty_count = status.len();
                if dirty_count > 0 && !allow_dirty {
                    return Err(CliError::PolicyRefusal(format!(
                        "worktree `{}` has {dirty_count} uncommitted or untracked paths",
                        wt_path.display()
                    )));
                }
            }

            let updated = store.update_work_item_status(
                &item.id,
                WorkItemStatus::Done,
                "cli",
                Some("aikya work finish"),
                unique_unix_timestamp(&store, &item.id),
            )?;
            let res = WorkFinishResult {
                item: updated,
                worktree_path: wt_path.to_string_lossy().into_owned(),
                clean: dirty_count == 0,
                dirty_count,
            };
            emit(&res, mode, |r| {
                println!(
                    "Finished {} worktree={} clean={}",
                    r.item.key, r.worktree_path, r.clean
                )
            })
        }
        WorkCommand::Status { id_or_key } => {
            let items = store.list_work_items(None, None)?;
            let deps = store.list_dependencies()?;
            let worktrees = git.list_worktrees(&project_root).unwrap_or_default();
            let sessions = tmux.list_sessions().unwrap_or_default();
            let uid = current_uid();
            let runtime = RuntimeRoot::resolve_live(
                uid,
                non_empty_env_path("XDG_RUNTIME_DIR").as_deref(),
                non_empty_env_path("TMPDIR").as_deref(),
            );
            let editors = CliNeovimAdapter::new(&runner).list_instances(&runtime, uid);

            if let Some(target) = id_or_key {
                let item = store.get_work_item(&target)?;
                let branch_name = default_branch_for_item(&item.key);
                let wt_path = resolve_issue_worktree(&git, &project_root, &item.key, None, &branch_name);
                let clean = git
                    .status_porcelain(&wt_path)
                    .map(|entries| entries.is_empty())
                    .ok();
                let blockers: Vec<String> = deps
                    .iter()
                    .filter(|d| d.blocked_id == item.id && d.kind == DependencyKind::Blocks)
                    .filter_map(|d| items.iter().find(|i| i.id == d.blocker_id && !i.status.is_closed()))
                    .map(|i| i.key.clone())
                    .collect();
                let matching_session = sessions.iter().find(|s| {
                    s.aikya_root
                        .as_deref()
                        .map(|r| Path::new(r) == wt_path)
                        .unwrap_or(false)
                });
                let matching_editor = matching_session.and_then(|sess| {
                    editors.iter().find(|e| {
                        e.verified
                            && e.meta
                                .as_ref()
                                .is_some_and(|m| m.session_id == sess.id)
                    })
                });

                #[derive(Serialize)]
                struct SingleWorkStatus<'a> {
                    item: WorkItem,
                    blockers: Vec<String>,
                    worktree_path: String,
                    worktree_clean: Option<bool>,
                    session_name: Option<&'a str>,
                    editor_socket: Option<String>,
                }
                let out = SingleWorkStatus {
                    item,
                    blockers,
                    worktree_path: wt_path.to_string_lossy().into_owned(),
                    worktree_clean: clean,
                    session_name: matching_session.map(|s| s.name.as_str()),
                    editor_socket: matching_editor
                        .and_then(|e| e.meta.as_ref())
                        .map(|m| m.socket.to_string_lossy().into_owned()),
                };
                return emit(&out, mode, |s| {
                    println!(
                        "{}\t{}\t{}\tworktree={}\tsession={}",
                        s.item.key,
                        s.item.status,
                        s.item.title,
                        s.worktree_path,
                        s.session_name.unwrap_or("-")
                    )
                });
            }

            let active: Vec<WorkItem> = items
                .iter()
                .filter(|i| i.status == WorkItemStatus::InProgress)
                .cloned()
                .collect();
            let open_count = items.iter().filter(|i| !i.status.is_closed()).count();

            #[derive(Serialize)]
            struct WorkOverview {
                project_root: String,
                in_progress: Vec<WorkItem>,
                open_items: usize,
                worktrees: usize,
                sessions: usize,
                verified_editors: usize,
            }
            let overview = WorkOverview {
                project_root: project_root.to_string_lossy().into_owned(),
                in_progress: active,
                open_items: open_count,
                worktrees: worktrees.len(),
                sessions: sessions.len(),
                verified_editors: editors.iter().filter(|e| e.verified).count(),
            };
            emit(&overview, mode, |o| {
                println!(
                    "in_progress={} open={} worktrees={} sessions={} editors={}",
                    o.in_progress.len(),
                    o.open_items,
                    o.worktrees,
                    o.sessions,
                    o.verified_editors
                );
                for item in &o.in_progress {
                    println!("  {}\t{}\t{}", item.key, item.status, item.title);
                }
            })
        }
        WorkCommand::Done { id_or_key } => {
            let item = store.get_work_item(&id_or_key)?;
            let updated = store.update_work_item_status(
                &item.id,
                WorkItemStatus::Done,
                "cli",
                None,
                unique_unix_timestamp(&store, &item.id),
            )?;
            emit(&updated, mode, |i| println!("Completed {}", i.key))
        }
    }
}

fn default_branch_for_item(key: &str) -> String {
    format!("work/{}", sanitize_slug(key))
}

fn default_worktree_dir(project_root: &Path, key: &str) -> PathBuf {
    let parent = project_root
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(project_root);
    let base_name = project_root
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("repo");
    parent
        .join(format!("{base_name}-worktrees"))
        .join(sanitize_slug(key))
}

fn resolve_issue_worktree(
    git: &CliGitAdapter<'_>,
    project_root: &Path,
    key: &str,
    explicit_worktree: Option<&Path>,
    branch_name: &str,
) -> PathBuf {
    if let Some(p) = explicit_worktree {
        return fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    }
    if let Ok(wts) = git.list_worktrees(project_root) {
        if let Some(found) = wts.iter().find(|w| w.branch.as_deref() == Some(branch_name)) {
            return fs::canonicalize(&found.path).unwrap_or_else(|_| found.path.clone());
        }
        let default_wt = default_worktree_dir(project_root, key);
        if default_wt.exists() {
            let canon = fs::canonicalize(&default_wt).unwrap_or(default_wt);
            if wts
                .iter()
                .any(|w| fs::canonicalize(&w.path).unwrap_or_else(|_| w.path.clone()) == canon)
            {
                return canon;
            }
        }
    }
    project_root.to_path_buf()
}

fn unique_unix_timestamp(store: &aikya_store::ProjectStore, item_id: &str) -> i64 {
    let mut ts = unix_now();
    if let Ok(events) = store.list_audit_events(None) {
        while events
            .iter()
            .any(|e| e.id == format!("evt-wi-upd-{item_id}-{ts}"))
        {
            ts += 1;
        }
    }
    ts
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
    use aikya_domain::{Manifest, Priority, WorkItemKind};
    use aikya_store::ProjectStore;
    use std::process::Command;

    fn git(repo: &Path, args: &[&str]) {
        let out = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(args)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn work_start_and_finish_manage_worktree_and_refuse_dirty_finish() {
        let _guard = test_env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::Builder::new().prefix("ak-work-").tempdir().unwrap();
        let state_dir = tmp.path().join("state");
        fs::create_dir_all(&state_dir).unwrap();
        let _xdg_state = TestScopedEnv::set("XDG_STATE_HOME", &state_dir);
        let repo = tmp.path().join("repo");
        fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-b", "main"]);
        git(&repo, &["config", "user.email", "aikya@example.test"]);
        git(&repo, &["config", "user.name", "AIKYA"]);
        fs::write(repo.join("README.md"), "# demo\n").unwrap();
        git(&repo, &["add", "README.md"]);
        git(&repo, &["commit", "-m", "init"]);

        let manifest = Manifest::new("proj-1", "demo", "Demo", "minimal-v1", None).unwrap();
        fs::write(repo.join(".aikya.toml"), manifest.to_toml_string().unwrap()).unwrap();
        git(&repo, &["add", ".aikya.toml"]);
        git(&repo, &["commit", "-m", "add manifest"]);

        let mut store = ProjectStore::open(repo.join(".aikya.db")).unwrap();
        store
            .init_project(&manifest, &repo.to_string_lossy(), "test", 100)
            .unwrap();
        store
            .create_work_item(
                &WorkItem {
                    id: "wi-1".to_string(),
                    key: "ISS-1".to_string(),
                    kind: WorkItemKind::Issue,
                    title: "Implement routing".to_string(),
                    description: String::new(),
                    status: WorkItemStatus::Open,
                    priority: Priority::P1,
                    parent_id: None,
                    milestone_id: None,
                    phase_id: None,
                    assignee: None,
                    labels: Vec::new(),
                    created_at: 100,
                    updated_at: 100,
                    closed_at: None,
                },
                "test",
            )
            .unwrap();

        let wt_dir = tmp.path().join("wt-iss-1");
        handle(
            WorkArgs {
                command: WorkCommand::Start {
                    id_or_key: "ISS-1".to_string(),
                    worktree: Some(wt_dir.clone()),
                    branch: None,
                    no_tmux: true,
                    no_editor: true,
                    dry_run: false,
                },
            },
            Some(&repo),
            OutputMode::Quiet,
        )
        .unwrap();
        assert!(wt_dir.is_dir());
        assert_eq!(
            store.get_work_item("ISS-1").unwrap().status,
            WorkItemStatus::InProgress
        );

        // Dirty file in dedicated worktree blocks `work finish` unless `--allow-dirty` is passed.
        fs::write(wt_dir.join("dirty.txt"), "uncommitted\n").unwrap();
        let dirty_err = handle(
            WorkArgs {
                command: WorkCommand::Finish {
                    id_or_key: "ISS-1".to_string(),
                    worktree: Some(wt_dir.clone()),
                    branch: None,
                    allow_dirty: false,
                },
            },
            Some(&repo),
            OutputMode::Quiet,
        )
        .unwrap_err();
        assert_eq!(dirty_err.exit_code().as_i32(), 6);

        // Clean worktree allows finish and marks item done.
        fs::remove_file(wt_dir.join("dirty.txt")).unwrap();
        handle(
            WorkArgs {
                command: WorkCommand::Finish {
                    id_or_key: "ISS-1".to_string(),
                    worktree: Some(wt_dir),
                    branch: None,
                    allow_dirty: false,
                },
            },
            Some(&repo),
            OutputMode::Quiet,
        )
        .unwrap();
        assert_eq!(
            store.get_work_item("ISS-1").unwrap().status,
            WorkItemStatus::Done
        );
    }
}
