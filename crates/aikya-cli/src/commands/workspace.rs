use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use aikya_adapters::nvim::{EditorManageOptions, EditorOpenRequest, RuntimeRoot};
use aikya_adapters::tmux::{CliTmuxAdapter, TmuxSession};
use aikya_adapters::{
    detect_toolchains, session_name_for, CliGitAdapter, CliNeovimAdapter, GitAdapter,
    StdProcessRunner, TmuxAdapter,
};
use aikya_domain::ToolchainKind;
use clap::{Args, Subcommand};
use serde::Serialize;

use crate::commands::{current_uid, emit, load_manifest_for_root, resolve_project_root};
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
        path: Option<PathBuf>,
        #[arg(long, help = "Dry-run target resolution without creating a session.")]
        dry_run: bool,
        #[arg(long, help = "Attach or switch Tmux client to the workspace session.")]
        attach: bool,
        #[arg(long, help = "Start or focus the Managed Editor inside the session.")]
        editor: bool,
    },
    #[command(about = "List active Tmux sessions.")]
    List,
    #[command(about = "Switch or attach to an existing Tmux workspace session.")]
    Switch {
        #[arg(help = "Session identifier, session name, or workspace path.")]
        target: String,
        #[arg(long, help = "Print target session without attaching.")]
        dry_run: bool,
    },
    #[command(about = "Restore missing workspace layout windows without running repo scripts.")]
    Restore {
        #[arg(value_name = "PATH", help = "Target workspace directory.")]
        path: Option<PathBuf>,
        #[arg(long, help = "Explicit layout name such as general, rust, go, python, cpp, zig, or infra.")]
        layout: Option<String>,
        #[arg(long, help = "Print planned layout windows without modifying Tmux.")]
        dry_run: bool,
    },
    #[command(about = "Detect workspace layout from project markers.")]
    Detect {
        #[arg(value_name = "PATH", help = "Directory to inspect.")]
        path: Option<PathBuf>,
    },
    #[command(about = "Close an existing managed Tmux session.")]
    Close {
        #[arg(help = "Tmux session name, identifier, or root path to close.")]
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
    let git = CliGitAdapter::new(&runner);
    let ssh_session = is_ssh_session();

    match args.command {
        WorkspaceCommand::Open {
            path,
            dry_run,
            attach,
            editor,
        } => {
            let target = path
                .or_else(|| project_opt.map(Path::to_path_buf))
                .unwrap_or_else(|| PathBuf::from("."));
            let canon = fs::canonicalize(&target).map_err(|err| {
                if err.kind() == std::io::ErrorKind::NotFound {
                    CliError::NotFound(format!("path does not exist: {}", target.display()))
                } else {
                    CliError::Io(err)
                }
            })?;
            if !canon.is_dir() {
                return Err(CliError::InvalidArgs(format!(
                    "workspace target `{}` is not a directory",
                    canon.display()
                )));
            }

            let wt = git.resolve_worktree(&canon).ok();
            let resolved_root = wt
                .as_ref()
                .map(|w| fs::canonicalize(&w.top_level).unwrap_or_else(|_| w.top_level.clone()))
                .unwrap_or(canon);

            if dry_run {
                let name = session_name_for(&resolved_root);
                #[derive(Serialize)]
                struct WsOpenDry {
                    session_name: String,
                    root: String,
                    created: bool,
                    dry_run: bool,
                    is_linked_worktree: bool,
                    branch: Option<String>,
                    ssh_session: bool,
                    editor_socket: Option<String>,
                }
                let out = WsOpenDry {
                    session_name: name,
                    root: resolved_root.to_string_lossy().into_owned(),
                    created: false,
                    dry_run: true,
                    is_linked_worktree: wt.as_ref().is_some_and(|w| w.is_linked_worktree),
                    branch: wt.and_then(|w| w.branch),
                    ssh_session,
                    editor_socket: None,
                };
                return emit(&out, mode, |o| {
                    println!("session={} root={} dry_run=true", o.session_name, o.root)
                });
            }

            let uid = current_uid();
            let runtime = RuntimeRoot::resolve_live(
                uid,
                non_empty_env_path("XDG_RUNTIME_DIR").as_deref(),
                non_empty_env_path("TMPDIR").as_deref(),
            );
            let _ = runtime.ensure_dir(uid);
            let outcome = tmux.ensure_workspace_session(
                &resolved_root,
                Some(&git),
                Some(&runtime.path),
            )?;

            let mut editor_socket = None;
            if editor {
                let nvim = CliNeovimAdapter::new(&runner);
                let ed_res = nvim.open_managed(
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
                        cwd: Some(outcome.canonical_root.clone()),
                        allow_local_fallback: false,
                        dry_run: false,
                        uid,
                        xdg_runtime_dir: non_empty_env_path("XDG_RUNTIME_DIR"),
                        tmp_dir: non_empty_env_path("TMPDIR"),
                    },
                )?;
                editor_socket = ed_res.socket.map(|p| p.to_string_lossy().into_owned());
            }

            if attach {
                enforce_ssh_attach_guard(ssh_session, yes)?;
                let inside_tmux = std::env::var_os("TMUX").is_some_and(|v| !v.is_empty());
                tmux.switch_or_attach(&outcome.session.id, inside_tmux)?;
            }

            #[derive(Serialize)]
            struct WsOpen {
                session_id: String,
                session_name: String,
                root: String,
                created: bool,
                dry_run: bool,
                is_linked_worktree: bool,
                branch: Option<String>,
                ssh_session: bool,
                editor_socket: Option<String>,
            }
            let out = WsOpen {
                session_id: outcome.session.id,
                session_name: outcome.session.name,
                root: outcome.canonical_root.to_string_lossy().into_owned(),
                created: outcome.created,
                dry_run: false,
                is_linked_worktree: outcome
                    .worktree
                    .as_ref()
                    .is_some_and(|w| w.is_linked_worktree),
                branch: outcome.worktree.and_then(|w| w.branch),
                ssh_session,
                editor_socket,
            };
            emit(&out, mode, |o| {
                println!(
                    "session={} id={} root={} created={}",
                    o.session_name, o.session_id, o.root, o.created
                )
            })
        }
        WorkspaceCommand::List => {
            let sessions: Vec<TmuxSession> = tmux.list_sessions()?;
            emit(&sessions, mode, |rows| {
                for s in rows {
                    println!(
                        "{}\t{}\t{}\t{}",
                        s.id,
                        s.name,
                        s.path.display(),
                        s.aikya_root.as_deref().unwrap_or("-")
                    );
                }
            })
        }
        WorkspaceCommand::Switch { target, dry_run } => {
            let session = resolve_target_session(&tmux, &git, &target)?;
            if !dry_run {
                enforce_ssh_attach_guard(ssh_session, yes)?;
                let inside_tmux = std::env::var_os("TMUX").is_some_and(|v| !v.is_empty());
                tmux.switch_or_attach(&session.id, inside_tmux)?;
            }
            #[derive(Serialize)]
            struct WsSwitch {
                session_id: String,
                session_name: String,
                root: String,
                dry_run: bool,
                ssh_session: bool,
            }
            let out = WsSwitch {
                session_id: session.id,
                session_name: session.name,
                root: session
                    .aikya_root
                    .unwrap_or_else(|| session.path.to_string_lossy().into_owned()),
                dry_run,
                ssh_session,
            };
            emit(&out, mode, |o| {
                println!(
                    "switched={} id={} root={}",
                    o.session_name, o.session_id, o.root
                )
            })
        }
        WorkspaceCommand::Restore {
            path,
            layout,
            dry_run,
        } => {
            let root = resolve_physical_workspace_root(&git, path.as_deref().or(project_opt))?;
            let layout_name = resolve_layout_name(&root, layout.as_deref())?;
            let windows = load_layout_windows(&root, &layout_name);

            let mut session_id = None;
            let mut session_name = session_name_for(&root);
            let mut created_windows = Vec::new();

            if !dry_run {
                let uid = current_uid();
                let runtime = RuntimeRoot::resolve_live(
                    uid,
                    non_empty_env_path("XDG_RUNTIME_DIR").as_deref(),
                    non_empty_env_path("TMPDIR").as_deref(),
                );
                let _ = runtime.ensure_dir(uid);
                let outcome =
                    tmux.ensure_workspace_session(&root, Some(&git), Some(&runtime.path))?;
                session_id = Some(outcome.session.id.clone());
                session_name = outcome.session.name.clone();

                let existing_windows = tmux.list_windows(&outcome.session.id)?;
                for win in &windows {
                    if existing_windows.iter().any(|w| w == win) {
                        continue;
                    }
                    // Untrusted repository safety: create clean shell windows without running repo scripts.
                    let empty_argv: [OsString; 0] = [];
                    let _ = tmux.new_window(&outcome.session.id, win, &root, &empty_argv)?;
                    created_windows.push(win.clone());
                }
            }

            #[derive(Serialize)]
            struct WsRestore {
                root: String,
                layout: String,
                session_id: Option<String>,
                session_name: String,
                windows: Vec<String>,
                created_windows: Vec<String>,
                dry_run: bool,
            }
            let out = WsRestore {
                root: root.to_string_lossy().into_owned(),
                layout: layout_name,
                session_id,
                session_name,
                windows,
                created_windows,
                dry_run,
            };
            emit(&out, mode, |o| {
                println!(
                    "layout={} session={} windows={} created={}",
                    o.layout,
                    o.session_name,
                    o.windows.join(","),
                    o.created_windows.join(",")
                )
            })
        }
        WorkspaceCommand::Detect { path } => {
            let root = resolve_physical_workspace_root(&git, path.as_deref().or(project_opt))?;
            let layout = detect_layout_kind(&root);
            emit(&layout, mode, |l| println!("{l}"))
        }
        WorkspaceCommand::Close { session } => {
            if !yes {
                return Err(CliError::PolicyRefusal(
                    "pass --yes to confirm closing a Tmux session".to_string(),
                ));
            }
            let resolved = resolve_target_session(&tmux, &git, &session)?;
            tmux.kill_session(&resolved.id)?;
            #[derive(Serialize)]
            struct WsClose {
                session_id: String,
                session_name: String,
            }
            let out = WsClose {
                session_id: resolved.id,
                session_name: resolved.name,
            };
            emit(&out, mode, |c| {
                println!("Closed session {} ({})", c.session_name, c.session_id)
            })
        }
    }
}

fn is_ssh_session() -> bool {
    ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"]
        .iter()
        .any(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty()))
}

fn enforce_ssh_attach_guard(ssh_session: bool, yes: bool) -> Result<(), CliError> {
    let inside_tmux = std::env::var_os("TMUX").is_some_and(|v| !v.is_empty());
    if ssh_session && !inside_tmux && !yes {
        return Err(CliError::PolicyRefusal(
            "SSH session detected. Pass --yes to confirm Tmux attach".to_string(),
        ));
    }
    Ok(())
}

fn resolve_target_session(
    tmux: &CliTmuxAdapter<'_>,
    git: &CliGitAdapter<'_>,
    query: &str,
) -> Result<TmuxSession, CliError> {
    if let Ok(found) = tmux.resolve_session(query) {
        return Ok(found);
    }
    let candidate = Path::new(query);
    if candidate.exists() {
        let canon = fs::canonicalize(candidate)?;
        let root = git
            .resolve_worktree(&canon)
            .map(|wt| fs::canonicalize(&wt.top_level).unwrap_or(wt.top_level))
            .unwrap_or(canon);
        let root_str = root.to_string_lossy();
        if let Ok(found) = tmux.resolve_session(&root_str) {
            return Ok(found);
        }
    }
    Err(CliError::NotFound(format!(
        "tmux workspace session `{query}` not found"
    )))
}

fn resolve_physical_workspace_root(
    git: &CliGitAdapter<'_>,
    explicit: Option<&Path>,
) -> Result<PathBuf, CliError> {
    let base = if let Some(p) = explicit {
        fs::canonicalize(p)?
    } else {
        resolve_project_root(None)?
    };
    if let Ok(wt) = git.resolve_worktree(&base) {
        return Ok(fs::canonicalize(&wt.top_level).unwrap_or(wt.top_level));
    }
    Ok(base)
}

fn detect_layout_kind(root: &Path) -> String {
    let detected = detect_toolchains(root);
    if let Some(first) = detected.first() {
        return match first {
            ToolchainKind::Rust => "rust",
            ToolchainKind::Zig => "zig",
            ToolchainKind::Go => "go",
            ToolchainKind::Cpp => "cpp",
            ToolchainKind::Python => "python",
            ToolchainKind::Generic => "general",
        }
        .to_string();
    }
    if has_infra_markers(root) {
        return "infra".to_string();
    }
    "general".to_string()
}

fn has_infra_markers(root: &Path) -> bool {
    const INFRA_FILES: &[&str] = &[
        "terraform.tfstate",
        "Chart.yaml",
        "kustomization.yaml",
        "kustomization.yml",
        "ansible.cfg",
    ];
    if INFRA_FILES.iter().any(|f| root.join(f).is_file()) {
        return true;
    }
    fs::read_dir(root)
        .ok()
        .map(|entries| {
            entries.flatten().any(|e| {
                e.path()
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext == "tf")
            })
        })
        .unwrap_or(false)
}

fn resolve_layout_name(root: &Path, explicit: Option<&str>) -> Result<String, CliError> {
    let raw = if let Some(l) = explicit {
        l.to_string()
    } else if let Ok(manifest) = load_manifest_for_root(root, None) {
        let configured = manifest.workspace.layout.as_str();
        if configured == "auto" {
            detect_layout_kind(root)
        } else {
            configured.to_string()
        }
    } else {
        detect_layout_kind(root)
    };
    if raw.is_empty()
        || !raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(CliError::InvalidArgs(format!("invalid layout name `{raw}`")));
    }
    Ok(raw)
}

fn load_layout_windows(root: &Path, layout_name: &str) -> Vec<String> {
    let candidates = [
        non_empty_env_path("TMUX_CONF").map(|d| d.join("layouts").join(format!("{layout_name}.conf"))),
        non_empty_env_path("HOME")
            .map(|h| h.join(".config/tmux/layouts").join(format!("{layout_name}.conf"))),
        Some(root.join("tmux/layouts").join(format!("{layout_name}.conf"))),
    ];
    for maybe_path in candidates.into_iter().flatten() {
        if let Ok(meta) = fs::symlink_metadata(&maybe_path) {
            if !meta.file_type().is_symlink() && meta.is_file() {
                if let Ok(content) = fs::read_to_string(&maybe_path) {
                    let parsed: Vec<String> = content
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty() && !l.starts_with('#'))
                        .filter_map(|l| l.split('|').next().map(str::trim))
                        .filter(|name| !name.is_empty() && *name != "nvim")
                        .map(str::to_string)
                        .collect();
                    if !parsed.is_empty() {
                        return parsed;
                    }
                }
            }
        }
    }
    match layout_name {
        "rust" => vec!["build".into(), "test".into(), "clippy".into(), "git".into()],
        "go" => vec!["run".into(), "test".into(), "logs".into(), "git".into()],
        "python" => vec!["repl".into(), "test".into(), "logs".into(), "git".into()],
        "cpp" => vec!["cmake".into(), "build".into(), "debug".into(), "git".into()],
        "zig" => vec!["build".into(), "test".into(), "debug".into(), "git".into()],
        "infra" => vec!["tf".into(), "k8s".into(), "ssh".into(), "logs".into(), "git".into()],
        "monitor" => vec!["monitor".into(), "logs".into(), "shell".into()],
        _ => vec!["shell".into(), "build".into(), "test".into(), "git".into()],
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
    fn ssh_guard_refuses_unconfirmed_external_attach_and_allows_yes() {
        let _guard = test_env_lock().lock().unwrap_or_else(|e| e.into_inner());
        assert!(enforce_ssh_attach_guard(true, true).is_ok());
        if std::env::var_os("TMUX").is_none_or(|v| v.is_empty()) {
            assert!(matches!(
                enforce_ssh_attach_guard(true, false),
                Err(CliError::PolicyRefusal(_))
            ));
        }
        assert!(enforce_ssh_attach_guard(false, false).is_ok());
    }

    #[test]
    fn workspace_detect_and_restore_dry_run_do_not_execute_untrusted_files() {
        let _guard = test_env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::Builder::new().prefix("ak-ws-cli-").tempdir().unwrap();
        let _home = TestScopedEnv::set("HOME", tmp.path());
        let proj = tmp.path().join("rust-proj");
        let sub = proj.join("src");
        fs::create_dir_all(&sub).unwrap();
        fs::write(proj.join("Cargo.toml"), "[package]\nname='x'\nversion='0.1.0'\n").unwrap();
        fs::write(proj.join(".envrc"), "touch PWNED_ENVRC\n").unwrap();
        fs::write(proj.join("Makefile"), "all:\n\ttouch PWNED_MAKE\n").unwrap();

        let git_runner = StdProcessRunner;
        let git = CliGitAdapter::new(&git_runner);
        let root = resolve_physical_workspace_root(&git, Some(&sub)).unwrap();
        assert_eq!(detect_layout_kind(&root), "general");
        let proj_root = resolve_physical_workspace_root(&git, Some(&proj)).unwrap();
        assert_eq!(detect_layout_kind(&proj_root), "rust");
        let windows = load_layout_windows(&proj_root, "rust");
        assert!(windows.contains(&"build".to_string()));
        assert!(!proj.join("PWNED_ENVRC").exists());
        assert!(!proj.join("PWNED_MAKE").exists());
    }

    #[test]
    fn close_requires_yes_flag() {
        let _guard = test_env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let args = WorkspaceArgs {
            command: WorkspaceCommand::Close {
                session: "demo".to_string(),
            },
        };
        let err = handle(args, None, false, OutputMode::Json).unwrap_err();
        assert_eq!(err.exit_code().as_i32(), 6);
    }
}
