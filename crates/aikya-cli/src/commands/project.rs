use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use aikya_adapters::project::{find_project_root, load_manifest, reject_symlink, resolve_project};
use aikya_adapters::toolchains::ToolchainAvailability;
use aikya_adapters::{
    detect_toolchains, session_name_for, CliGitAdapter, GitAdapter, StdProcessRunner,
};
use aikya_domain::{builtin_template, ToolchainKind};
use aikya_store::{
    unix_now, GlobalRegistry, IntegrityReport, ProjectStore, RegisteredProject, StoreError,
};
use clap::{Args, Subcommand};
use serde::Serialize;

use crate::commands::{emit, DB_FILENAME, MANIFEST_FILENAME};
use crate::error::CliError;
use crate::output::OutputMode;

const GITIGNORE_REQUIRED_ENTRIES: &[&str] = &[".aikya.db", ".aikya.db-wal", ".aikya.db-shm"];

static CLOSE_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Args)]
pub struct ProjectArgs {
    #[command(subcommand)]
    pub command: ProjectCommand,
}

#[derive(Debug, Subcommand)]
pub enum ProjectCommand {
    #[command(about = "Show project status, phase, and work item counts.")]
    Status,
    #[command(about = "Inspect project root, markers, toolchains, and untrusted files.")]
    Inspect {
        #[arg(value_name = "PATH", help = "Directory path to inspect.")]
        path: Option<PathBuf>,
    },
    #[command(about = "Validate project manifest, database integrity, and gitignore hygiene.")]
    Validate {
        #[arg(value_name = "PATH", help = "Project directory path to validate.")]
        path: Option<PathBuf>,
    },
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
    #[command(about = "Transition the project into its terminal lifecycle phase.")]
    Close {
        #[arg(long, default_value = "cli", help = "Actor recorded on the audit event.")]
        actor: String,
        #[arg(long, default_value = "Close project", help = "Reason recorded on closure.")]
        rationale: String,
        #[arg(long, help = "Remove project from cross-project registry after closure.")]
        unregister: bool,
    },
}

pub fn handle(
    args: ProjectArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    match args.command {
        ProjectCommand::Status => handle_status(project_opt, mode),
        ProjectCommand::Inspect { path } => handle_inspect(path, project_opt, mode),
        ProjectCommand::Validate { path } => handle_validate(path, project_opt, mode),
        ProjectCommand::Resolve { path } => handle_resolve(path, project_opt, mode),
        ProjectCommand::List => handle_list(mode),
        ProjectCommand::Info => handle_info(project_opt, mode),
        ProjectCommand::Register => handle_register(project_opt, mode),
        ProjectCommand::Remove { id_or_slug } => handle_remove(id_or_slug, mode),
        ProjectCommand::Close {
            actor,
            rationale,
            unregister,
        } => handle_close(project_opt, actor, rationale, unregister, mode),
    }
}

fn handle_status(project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
    let (root, store) = open_readonly_store_from(project_opt)?;
    let state = store.project_state()?;
    let items = store.list_work_items(None, None)?;
    let open_items = items.iter().filter(|i| !i.status.is_closed()).count();
    let milestones = store.list_milestones()?;
    let workflows = store.list_workflow_executions()?;
    let toolchains = detect_toolchains(&root);
    let (branch, is_linked_worktree) = resolve_git_status_fast(&root);

    #[derive(Serialize)]
    struct StatusResult {
        project_id: String,
        slug: String,
        name: String,
        root: String,
        template: String,
        template_version: u32,
        current_phase: String,
        open_work_items: usize,
        total_work_items: usize,
        milestones: usize,
        workflow_executions: usize,
        toolchains: Vec<ToolchainKind>,
        branch: Option<String>,
        is_linked_worktree: bool,
    }

    let res = StatusResult {
        project_id: state.project_id,
        slug: state.slug,
        name: state.name,
        root: root.to_string_lossy().into_owned(),
        template: state.template_id,
        template_version: state.template_version,
        current_phase: state.current_phase,
        open_work_items: open_items,
        total_work_items: items.len(),
        milestones: milestones.len(),
        workflow_executions: workflows.len(),
        toolchains,
        branch,
        is_linked_worktree,
    };
    emit(&res, mode, |r| {
        if mode == OutputMode::Tsv {
            println!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                r.slug,
                r.current_phase,
                r.template,
                r.open_work_items,
                r.total_work_items,
                r.milestones,
                r.root
            );
        } else {
            println!(
                "{} ({}) phase={} template={} v{} open_items={}/{} milestones={} root={}",
                r.name,
                r.slug,
                r.current_phase,
                r.template,
                r.template_version,
                r.open_work_items,
                r.total_work_items,
                r.milestones,
                r.root
            );
        }
    })
}

fn handle_inspect(
    path: Option<PathBuf>,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let target = path
        .or_else(|| project_opt.map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let resolved = resolve_project(&target)?;

    #[derive(Serialize)]
    struct InspectMarker {
        toolchain: ToolchainKind,
        marker: String,
        path: String,
    }

    #[derive(Serialize)]
    struct InspectResult {
        input_path: String,
        root: String,
        manifest_root: String,
        initialized: bool,
        manifest_present: bool,
        db_present: bool,
        manifest_valid: bool,
        manifest_error: Option<String>,
        is_git: bool,
        is_linked_worktree: bool,
        branch: Option<String>,
        toolchains: Vec<ToolchainKind>,
        availability: Vec<ToolchainAvailability>,
        markers: Vec<InspectMarker>,
        tasks_count: usize,
        untrusted_files: Vec<String>,
        session_name: String,
    }

    let markers: Vec<InspectMarker> = resolved
        .markers
        .iter()
        .map(|m| InspectMarker {
            toolchain: m.toolchain,
            marker: m.marker.clone(),
            path: m.path.to_string_lossy().into_owned(),
        })
        .collect();
    let res = InspectResult {
        input_path: resolved.input_path.to_string_lossy().into_owned(),
        root: resolved.root.to_string_lossy().into_owned(),
        manifest_root: resolved.manifest_root.to_string_lossy().into_owned(),
        initialized: resolved.manifest_path.is_some() && resolved.db_path.is_some(),
        manifest_present: resolved.manifest_path.is_some(),
        db_present: resolved.db_path.is_some(),
        manifest_valid: resolved.manifest.is_some(),
        manifest_error: resolved.manifest_error,
        is_git: resolved.is_git,
        is_linked_worktree: resolved
            .worktree
            .as_ref()
            .is_some_and(|w| w.is_linked_worktree),
        branch: resolved.worktree.and_then(|w| w.branch),
        toolchains: resolved.toolchains,
        availability: resolved.availability,
        markers,
        tasks_count: resolved.tasks.len(),
        untrusted_files: resolved.untrusted_files,
        session_name: session_name_for(&resolved.root),
    };
    emit(&res, mode, |r| {
        let tc_list: Vec<&str> = r.toolchains.iter().map(|t| t.as_str()).collect();
        if mode == OutputMode::Tsv {
            println!(
                "{}\t{}\t{}\t{}\t{}\t{}",
                r.root,
                r.manifest_root,
                r.initialized,
                r.is_git,
                tc_list.join(","),
                r.tasks_count
            );
        } else {
            println!(
                "root={} manifest_root={} initialized={} git={} toolchains=[{}] tasks={} untrusted=[{}]",
                r.root,
                r.manifest_root,
                r.initialized,
                r.is_git,
                tc_list.join(","),
                r.tasks_count,
                r.untrusted_files.join(",")
            );
        }
    })
}

fn handle_validate(
    path: Option<PathBuf>,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let target = path
        .or_else(|| project_opt.map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let root = find_project_root(&target)?;

    let manifest = load_manifest(&root)?;
    let _ = builtin_template(&manifest.lifecycle.template)?;

    let db_path = root.join(DB_FILENAME);
    reject_symlink(&db_path)?;
    reject_symlink(&root.join(".aikya.db-wal"))?;
    reject_symlink(&root.join(".aikya.db-shm"))?;
    if !db_path.is_file() {
        return Err(CliError::NotFound(format!(
            "project database not found at {}, run `aikya init` first",
            db_path.display()
        )));
    }

    let store = open_readonly_with_recovery(&db_path)?;
    let state = store.project_state()?;
    if state.template_id != manifest.lifecycle.template
        || state.template_version != manifest.lifecycle.template_version
    {
        return Err(CliError::PolicyRefusal(format!(
            "template pin mismatch: manifest `{}` v{}, database `{}` v{}",
            manifest.lifecycle.template,
            manifest.lifecycle.template_version,
            state.template_id,
            state.template_version
        )));
    }

    let integrity = store.integrity_check()?;
    if !integrity.integrity_ok || integrity.foreign_key_violations > 0 {
        return Err(CliError::PolicyRefusal(format!(
            "database integrity check failed: {:?}",
            integrity.messages
        )));
    }

    let missing_gitignore = missing_gitignore_entries(&root)?;

    #[derive(Serialize)]
    struct ValidateResult {
        root: String,
        slug: String,
        template: String,
        template_version: u32,
        current_phase: String,
        integrity: IntegrityReport,
        gitignore_ok: bool,
        missing_gitignore_entries: Vec<String>,
    }

    let res = ValidateResult {
        root: root.to_string_lossy().into_owned(),
        slug: state.slug,
        template: state.template_id,
        template_version: state.template_version,
        current_phase: state.current_phase,
        integrity,
        gitignore_ok: missing_gitignore.is_empty(),
        missing_gitignore_entries: missing_gitignore,
    };
    emit(&res, mode, |r| {
        if mode == OutputMode::Tsv {
            println!(
                "{}\t{}\t{}\t{}\t{}",
                r.slug, r.template, r.integrity.integrity_ok, r.gitignore_ok, r.root
            );
        } else {
            println!(
                "Validated {} at {} [template={} v{}, phase={}, integrity_ok={}, gitignore_ok={}]",
                r.slug,
                r.root,
                r.template,
                r.template_version,
                r.current_phase,
                r.integrity.integrity_ok,
                r.gitignore_ok
            );
        }
    })
}

fn handle_resolve(
    path: Option<PathBuf>,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let target = path
        .or_else(|| project_opt.map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let resolved = resolve_project(&target)?;

    #[derive(Serialize)]
    struct ResolveResult {
        input_path: String,
        root: String,
        manifest_root: String,
        is_git: bool,
        is_linked_worktree: bool,
        branch: Option<String>,
        toolchains: Vec<ToolchainKind>,
        session_name: String,
        initialized: bool,
    }
    let res = ResolveResult {
        input_path: resolved.input_path.to_string_lossy().into_owned(),
        root: resolved.root.to_string_lossy().into_owned(),
        manifest_root: resolved.manifest_root.to_string_lossy().into_owned(),
        is_git: resolved.is_git,
        is_linked_worktree: resolved
            .worktree
            .as_ref()
            .is_some_and(|w| w.is_linked_worktree),
        branch: resolved.worktree.and_then(|w| w.branch),
        toolchains: resolved.toolchains,
        session_name: session_name_for(&resolved.root),
        initialized: resolved.manifest_path.is_some() && resolved.db_path.is_some(),
    };
    emit(&res, mode, |r| {
        if mode == OutputMode::Tsv {
            let tcs: Vec<&str> = r.toolchains.iter().map(|t| t.as_str()).collect();
            println!(
                "{}\t{}\t{}\t{}",
                r.root,
                r.session_name,
                r.branch.as_deref().unwrap_or("-"),
                tcs.join(",")
            );
        } else {
            println!(
                "root={}\tsession={}\tbranch={}",
                r.root,
                r.session_name,
                r.branch.as_deref().unwrap_or("-")
            );
        }
    })
}

fn handle_list(mode: OutputMode) -> Result<(), CliError> {
    let reg = GlobalRegistry::open_default()?;
    let entries = reg.list()?;

    #[derive(Serialize)]
    struct ListedProject {
        #[serde(flatten)]
        project: RegisteredProject,
        exists: bool,
        db_exists: bool,
    }

    let rows: Vec<ListedProject> = entries
        .into_iter()
        .map(|project| {
            let exists = Path::new(&project.root_path).is_dir();
            let db_exists = Path::new(&project.db_path).is_file();
            ListedProject {
                project,
                exists,
                db_exists,
            }
        })
        .collect();

    emit(&rows, mode, |list| {
        for p in list {
            let status = if p.exists && p.db_exists {
                "ok"
            } else {
                "missing"
            };
            if mode == OutputMode::Tsv {
                println!(
                    "{}\t{}\t{}\t{}\t{}",
                    p.project.slug,
                    p.project.current_phase,
                    p.project.template_id,
                    p.project.root_path,
                    status
                );
            } else {
                println!(
                    "{}\t{}\t{}\t{}\t[{}]",
                    p.project.slug,
                    p.project.current_phase,
                    p.project.template_id,
                    p.project.root_path,
                    status
                );
            }
        }
    })
}

fn handle_info(project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
    let (_, store) = open_readonly_store_from(project_opt)?;
    let state = store.project_state()?;
    emit(&state, mode, |s| {
        if mode == OutputMode::Tsv {
            println!(
                "{}\t{}\t{}\t{}\t{}\t{}",
                s.project_id, s.slug, s.name, s.current_phase, s.template_id, s.root_path
            );
        } else {
            println!(
                "{} ({}) phase={} template={} v{}",
                s.name, s.slug, s.current_phase, s.template_id, s.template_version
            );
        }
    })
}

fn handle_register(project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
    let (root, store) = open_store_from(project_opt)?;
    let state = store.project_state()?;
    let now = unix_now();
    let entry = RegisteredProject {
        project_id: state.project_id.clone(),
        slug: state.slug.clone(),
        name: state.name.clone(),
        root_path: root.to_string_lossy().into_owned(),
        manifest_path: root.join(MANIFEST_FILENAME).to_string_lossy().into_owned(),
        db_path: root.join(DB_FILENAME).to_string_lossy().into_owned(),
        template_id: state.template_id.clone(),
        template_version: state.template_version,
        current_phase: state.current_phase.clone(),
        last_opened_at: now,
        updated_at: now,
    };
    let mut reg = GlobalRegistry::open_default()?;
    if let Some(old) = reg.find_by_root(&entry.root_path)? {
        if old.project_id != entry.project_id {
            reg.remove_by_id_or_slug(&old.project_id)?;
        }
    }
    reg.upsert(&entry)?;
    emit(&entry, mode, |e| {
        if mode == OutputMode::Tsv {
            println!("{}\t{}\t{}", e.project_id, e.slug, e.root_path);
        } else {
            println!("Registered {} ({})", e.slug, e.root_path);
        }
    })
}

fn handle_remove(id_or_slug: String, mode: OutputMode) -> Result<(), CliError> {
    let mut reg = GlobalRegistry::open_default()?;
    let removed = reg.remove_by_id_or_slug(&id_or_slug)?;
    emit(&removed, mode, |n| {
        if mode == OutputMode::Tsv {
            println!("{n}");
        } else {
            println!("Removed {n} entries");
        }
    })
}

fn handle_close(
    project_opt: Option<&Path>,
    actor: String,
    rationale: String,
    unregister: bool,
    mode: OutputMode,
) -> Result<(), CliError> {
    let (root, mut store) = open_store_from(project_opt)?;
    let state = store.project_state()?;
    let tpl = builtin_template(&state.template_id)?;
    let now = unix_now();

    #[derive(Serialize)]
    struct CloseResult {
        project_id: String,
        slug: String,
        from_phase: String,
        to_phase: String,
        transition_id: Option<String>,
        already_closed: bool,
        unregistered: bool,
    }

    let already_terminal = tpl
        .phase(&state.current_phase)
        .is_some_and(|p| p.terminal);
    let res = if already_terminal {
        let unregistered = update_registry_on_close(&root, &state.current_phase, now, unregister);
        CloseResult {
            project_id: state.project_id,
            slug: state.slug,
            from_phase: state.current_phase.clone(),
            to_phase: state.current_phase,
            transition_id: None,
            already_closed: true,
            unregistered,
        }
    } else {
        let transition_id = tpl
            .transitions_from(&state.current_phase)
            .into_iter()
            .find(|tr| tpl.phase(&tr.to).is_some_and(|p| p.terminal))
            .map(|tr| tr.id.clone())
            .ok_or_else(|| {
                CliError::PolicyRefusal(format!(
                    "phase `{}` has no transition to a terminal phase",
                    state.current_phase
                ))
            })?;
        let hist_id = unique_history_id(now);
        let manifest = load_manifest(&root).ok();
        let entry = match manifest.as_ref() {
            Some(m) => store.transition_lifecycle_pinned(
                m,
                &tpl,
                &transition_id,
                &hist_id,
                &actor,
                &rationale,
                now,
            )?,
            None => store.transition_lifecycle(
                &tpl,
                &transition_id,
                &hist_id,
                &actor,
                &rationale,
                now,
            )?,
        };
        let unregistered = update_registry_on_close(&root, &entry.to_phase, now, unregister);
        CloseResult {
            project_id: state.project_id,
            slug: state.slug,
            from_phase: entry
                .from_phase
                .unwrap_or_else(|| state.current_phase.clone()),
            to_phase: entry.to_phase,
            transition_id: Some(entry.transition_id),
            already_closed: false,
            unregistered,
        }
    };

    emit(&res, mode, |r| {
        if mode == OutputMode::Tsv {
            println!(
                "{}\t{}\t{}\t{}\t{}",
                r.slug, r.from_phase, r.to_phase, r.already_closed, r.unregistered
            );
        } else if r.already_closed {
            println!("Project {} is already closed at `{}`", r.slug, r.to_phase);
        } else {
            println!(
                "Closed {} ({} -> {})",
                r.slug, r.from_phase, r.to_phase
            );
        }
    })
}

fn open_store_from(project_opt: Option<&Path>) -> Result<(PathBuf, ProjectStore), CliError> {
    let start = project_opt.unwrap_or_else(|| Path::new("."));
    let root = find_project_root(start)?;
    let db_path = root.join(DB_FILENAME);
    reject_symlink(&db_path)?;
    reject_symlink(&root.join(".aikya.db-wal"))?;
    reject_symlink(&root.join(".aikya.db-shm"))?;
    if !db_path.is_file() {
        return Err(CliError::NotFound(format!(
            "project database not found at {}, run `aikya init` first",
            db_path.display()
        )));
    }
    let store = ProjectStore::open(&db_path)?;
    Ok((root, store))
}

fn open_readonly_store_from(project_opt: Option<&Path>) -> Result<(PathBuf, ProjectStore), CliError> {
    let start = project_opt.unwrap_or_else(|| Path::new("."));
    let root = find_project_root(start)?;
    let db_path = root.join(DB_FILENAME);
    reject_symlink(&db_path)?;
    reject_symlink(&root.join(".aikya.db-wal"))?;
    reject_symlink(&root.join(".aikya.db-shm"))?;
    if !db_path.is_file() {
        return Err(CliError::NotFound(format!(
            "project database not found at {}, run `aikya init` first",
            db_path.display()
        )));
    }
    let store = open_readonly_with_recovery(&db_path)?;
    Ok((root, store))
}

fn open_readonly_with_recovery(db_path: &Path) -> Result<ProjectStore, CliError> {
    match ProjectStore::open_readonly(db_path) {
        Ok(store) => Ok(store),
        Err(StoreError::Sqlite(_)) => ProjectStore::open(db_path).map_err(Into::into),
        Err(err) => Err(err.into()),
    }
}

/// Resolve Git branch and linked-worktree state in-process when `.git` lives at `root`.
fn resolve_git_status_fast(root: &Path) -> (Option<String>, bool) {
    let dot_git = root.join(".git");
    if let Ok(meta) = fs::symlink_metadata(&dot_git) {
        if meta.is_dir() {
            return (read_git_head_branch(&dot_git), false);
        }
        if meta.is_file() {
            if let Ok(raw) = fs::read_to_string(&dot_git) {
                if let Some(gitdir_raw) = raw.lines().find_map(|l| l.trim().strip_prefix("gitdir:"))
                {
                    let gitdir_trimmed = gitdir_raw.trim();
                    let gitdir = if Path::new(gitdir_trimmed).is_absolute() {
                        PathBuf::from(gitdir_trimmed)
                    } else {
                        root.join(gitdir_trimmed)
                    };
                    let is_linked = gitdir.join("commondir").is_file();
                    return (read_git_head_branch(&gitdir), is_linked);
                }
            }
        }
    }
    let runner = StdProcessRunner;
    match CliGitAdapter::new(&runner).resolve_worktree(root) {
        Ok(wt) => (wt.branch, wt.is_linked_worktree),
        Err(_) => (None, false),
    }
}

fn read_git_head_branch(git_dir: &Path) -> Option<String> {
    let head = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let trimmed = head.trim();
    if let Some(symref) = trimmed.strip_prefix("ref:") {
        let ref_path = symref.trim();
        let branch = ref_path
            .strip_prefix("refs/heads/")
            .unwrap_or(ref_path)
            .trim();
        if branch.is_empty() {
            None
        } else {
            Some(branch.to_string())
        }
    } else {
        // Detached HEAD OID.
        None
    }
}

fn missing_gitignore_entries(root: &Path) -> Result<Vec<String>, CliError> {
    let path = root.join(".gitignore");
    if !path.is_file() {
        return Ok(GITIGNORE_REQUIRED_ENTRIES
            .iter()
            .map(|s| (*s).to_string())
            .collect());
    }
    let text = fs::read_to_string(&path)?;
    let present: BTreeSet<String> = text
        .lines()
        .map(|l| l.trim().trim_start_matches('/').to_string())
        .filter(|l| !l.is_empty())
        .collect();
    Ok(GITIGNORE_REQUIRED_ENTRIES
        .iter()
        .filter(|entry| !present.contains(**entry))
        .map(|entry| (*entry).to_string())
        .collect())
}

fn update_registry_on_close(
    root: &Path,
    new_phase: &str,
    now: i64,
    unregister: bool,
) -> bool {
    let root_str = root.to_string_lossy().into_owned();
    let Ok(mut reg) = GlobalRegistry::open_default() else {
        return false;
    };
    let Ok(Some(mut entry)) = reg.find_by_root(&root_str) else {
        return false;
    };
    if unregister {
        return reg.remove_by_id_or_slug(&entry.project_id).unwrap_or(0) > 0;
    }
    entry.current_phase = new_phase.to_string();
    entry.updated_at = now;
    let _ = reg.upsert(&entry);
    false
}

fn unique_history_id(now: i64) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let seq = CLOSE_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("lh-close-{now}-{nanos:09}-{}-{seq:06}", std::process::id())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Cli;
    use crate::commands::dispatch;
    use crate::commands::init::tests::{env_lock, ScopedEnv};
    use crate::commands::init::{handle as init_handle, InitArgs};
    use aikya_domain::{
        Deliverable, DeliverableStatus, Priority, WorkItem, WorkItemKind, WorkItemStatus,
    };
    use clap::Parser;
    use tempfile::tempdir;

    #[test]
    fn project_status_inspect_validate_list_and_close_work_end_to_end() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let base = tempdir().unwrap();
        let state_dir = tempdir().unwrap();
        let _xdg = ScopedEnv::set("XDG_STATE_HOME", state_dir.path());

        let repo = base.path().join("demo repo");
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::write(repo.join("Cargo.toml"), "[package]\nname='demo'\n").unwrap();
        fs::write(repo.join(".envrc"), "exit 99\n").unwrap();

        init_handle(
            InitArgs {
                path: Some(repo.clone()),
                name: Some("Demo Repo".to_string()),
                slug: Some("demo-repo".to_string()),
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

        // Status, Inspect, Validate, Resolve, Info, Register, List via CLI dispatch.
        for argv in [
            vec!["aikya", "--json", "--project", repo.join("src").to_str().unwrap(), "project", "status"],
            vec!["aikya", "--tsv", "--project", repo.join("src").to_str().unwrap(), "project", "validate"],
            vec!["aikya", "--json", "project", "inspect", repo.join("src").to_str().unwrap()],
            vec!["aikya", "--tsv", "project", "resolve", repo.join("src").to_str().unwrap()],
            vec!["aikya", "--quiet", "--project", repo.to_str().unwrap(), "project", "info"],
            vec!["aikya", "--quiet", "--project", repo.to_str().unwrap(), "project", "register"],
            vec!["aikya", "--tsv", "project", "list"],
        ] {
            let cli = Cli::try_parse_from(argv).unwrap();
            dispatch(cli).unwrap();
        }

        // Missing path in registry is flagged without crashing list.
        let ghost = base.path().join("ghost");
        fs::create_dir_all(&ghost).unwrap();
        init_handle(
            InitArgs {
                path: Some(ghost.clone()),
                name: None,
                slug: Some("ghost-proj".to_string()),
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
        fs::remove_dir_all(&ghost).unwrap();
        handle(
            ProjectArgs {
                command: ProjectCommand::List,
            },
            None,
            OutputMode::Quiet,
        )
        .unwrap();
        let reg = GlobalRegistry::open(state_dir.path().join("aikya/registry.db")).unwrap();
        assert!(reg
            .list()
            .unwrap()
            .iter()
            .any(|p| p.slug == "ghost-proj"));
        drop(reg);

        handle(
            ProjectArgs {
                command: ProjectCommand::Remove {
                    id_or_slug: "ghost-proj".to_string(),
                },
            },
            None,
            OutputMode::Quiet,
        )
        .unwrap();

        // Close fails with exit 6 if open work items or missing deliverables block transition.
        let mut store = ProjectStore::open(repo.join(".aikya.db")).unwrap();
        let now = unix_now();
        store
            .create_work_item(
                &WorkItem {
                    id: "wi-1".to_string(),
                    key: "WI-1".to_string(),
                    kind: WorkItemKind::Task,
                    title: "Open task".to_string(),
                    description: String::new(),
                    status: WorkItemStatus::Open,
                    priority: Priority::P2,
                    parent_id: None,
                    milestone_id: None,
                    phase_id: Some("active".to_string()),
                    assignee: None,
                    labels: vec![],
                    created_at: now,
                    updated_at: now,
                    closed_at: None,
                },
                "test",
            )
            .unwrap();
        drop(store);

        let err = handle(
            ProjectArgs {
                command: ProjectCommand::Close {
                    actor: "cli".to_string(),
                    rationale: "Done".to_string(),
                    unregister: false,
                },
            },
            Some(&repo),
            OutputMode::Quiet,
        )
        .unwrap_err();
        assert_eq!(err.exit_code().as_i32(), 6);

        // Close work item and accept required deliverable, then close succeeds.
        let mut store = ProjectStore::open(repo.join(".aikya.db")).unwrap();
        store
            .update_work_item_status("WI-1", WorkItemStatus::Done, "test", None, now + 1)
            .unwrap();
        store
            .create_deliverable(
                &Deliverable {
                    id: "del-1".to_string(),
                    key: "summary-note".to_string(),
                    title: "Summary note".to_string(),
                    description: String::new(),
                    milestone_id: None,
                    phase_id: "active".to_string(),
                    status: DeliverableStatus::Accepted,
                    evidence_uri: None,
                    evidence_sha256: None,
                    created_at: now + 1,
                    updated_at: now + 1,
                },
                "test",
            )
            .unwrap();
        drop(store);

        handle(
            ProjectArgs {
                command: ProjectCommand::Close {
                    actor: "cli".to_string(),
                    rationale: "Complete".to_string(),
                    unregister: false,
                },
            },
            Some(&repo),
            OutputMode::Quiet,
        )
        .unwrap();

        let store = ProjectStore::open(repo.join(".aikya.db")).unwrap();
        assert_eq!(store.project_state().unwrap().current_phase, "completed");
    }

    #[test]
    fn fast_git_status_handles_regular_linked_worktree_unborn_and_detached_head() {
        let base = tempdir().unwrap();

        // Regular repo with branch `main`.
        let reg = base.path().join("reg");
        fs::create_dir_all(reg.join(".git")).unwrap();
        fs::write(reg.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        assert_eq!(
            resolve_git_status_fast(&reg),
            (Some("main".to_string()), false)
        );

        // Detached HEAD returns None branch and false linked.
        fs::write(reg.join(".git/HEAD"), "0123456789abcdef\n").unwrap();
        assert_eq!(resolve_git_status_fast(&reg), (None, false));

        // Linked worktree file with gitdir + commondir.
        let wt = base.path().join("wt");
        let wt_gitdir = base.path().join("main/.git/worktrees/wt");
        fs::create_dir_all(&wt).unwrap();
        fs::create_dir_all(&wt_gitdir).unwrap();
        fs::write(wt.join(".git"), format!("gitdir: {}\n", wt_gitdir.display())).unwrap();
        fs::write(wt_gitdir.join("commondir"), "../..\n").unwrap();
        fs::write(wt_gitdir.join("HEAD"), "ref: refs/heads/feat/fast\n").unwrap();
        assert_eq!(
            resolve_git_status_fast(&wt),
            (Some("feat/fast".to_string()), true)
        );
    }

    #[test]
    fn project_validate_rejects_invalid_manifest_with_exit_2_and_missing_with_exit_3() {
        let dir = tempdir().unwrap();
        let missing_err = handle(
            ProjectArgs {
                command: ProjectCommand::Validate {
                    path: Some(dir.path().to_path_buf()),
                },
            },
            None,
            OutputMode::Quiet,
        )
        .unwrap_err();
        assert_eq!(missing_err.exit_code().as_i32(), 3);

        fs::write(dir.path().join(".aikya.toml"), "invalid = [toml").unwrap();
        let parse_err = handle(
            ProjectArgs {
                command: ProjectCommand::Validate {
                    path: Some(dir.path().to_path_buf()),
                },
            },
            None,
            OutputMode::Quiet,
        )
        .unwrap_err();
        assert_eq!(parse_err.exit_code().as_i32(), 2);
    }
}
