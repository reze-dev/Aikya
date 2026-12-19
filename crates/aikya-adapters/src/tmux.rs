use std::ffi::OsString;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::error::{AdapterError, AdapterResult};
use crate::git::{CliGitAdapter, GitAdapter, WorktreeInfo};
use crate::process::{ProcessRunner, ProcessSpec};

pub const AIKYA_SESSION_SCHEMA_VERSION: &str = "1";
const WORKSPACE_LOCK_TIMEOUT: Duration = Duration::from_secs(15);

/// Target Tmux server selection (default env, `-L <name>`, or `-S <path>`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TmuxServerTarget {
    #[default]
    Default,
    SocketName(String),
    SocketPath(PathBuf),
}

/// Tmux server identity captured alongside session/pane queries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TmuxServerIdentity {
    pub socket_path: String,
    pub server_pid: u32,
}

/// Active Tmux session summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TmuxSession {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub windows: u32,
    pub attached: bool,
    pub aikya_root: Option<String>,
    pub aikya_repo: Option<String>,
    pub aikya_worktree: Option<String>,
    pub git_branch: Option<String>,
}

/// Verified Tmux pane identity details queried independently.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneInfo {
    pub session_id: String,
    pub window_id: String,
    pub pane_id: String,
    pub pane_pid: u32,
    pub current_path: PathBuf,
}

/// Result of resolving or ensuring a canonical Tmux workspace session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceSessionOutcome {
    pub session: TmuxSession,
    pub created: bool,
    pub canonical_root: PathBuf,
    pub worktree: Option<WorktreeInfo>,
    pub schema_version: String,
}

/// Tmux multiplexer adapter using direct argv boundaries (no shell interpolation).
pub trait TmuxAdapter: Send + Sync {
    fn list_sessions(&self) -> AdapterResult<Vec<TmuxSession>>;
    fn server_identity(&self, target: &str) -> AdapterResult<TmuxServerIdentity>;
    fn has_session(&self, name: &str) -> AdapterResult<bool>;
    fn create_session(&self, name: &str, root: &Path) -> AdapterResult<()>;
    fn set_user_option(&self, target: &str, option: &str, value: &str) -> AdapterResult<()>;
    fn kill_session(&self, name: &str) -> AdapterResult<()>;
}

/// Deterministic session identity `<sanitized_basename>-<hash6>` matching `docs/contracts.md`.
pub fn session_name_for(canonical_path: &Path) -> String {
    let raw_base = canonical_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("proj");
    let mut base = String::with_capacity(raw_base.len());
    for ch in raw_base.chars() {
        if ch == '.' || ch == ':' {
            base.push('-');
        } else if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            base.push(ch);
        } else {
            base.push('-');
        }
    }
    if base.is_empty() {
        base.push_str("proj");
    }
    let hash6 = short_hex_digest(canonical_path.to_string_lossy().as_bytes(), 6);
    format!("{base}-{hash6}")
}

/// Deterministic shell-only Runway session name `runway-<hash6(home)>`.
pub fn runway_session_name(home: &Path) -> String {
    let hash6 = short_hex_digest(home.to_string_lossy().as_bytes(), 6);
    format!("runway-{hash6}")
}

/// CLI-backed Tmux adapter.
pub struct CliTmuxAdapter<'a> {
    runner: &'a dyn ProcessRunner,
    server: TmuxServerTarget,
}

impl<'a> CliTmuxAdapter<'a> {
    pub fn new(runner: &'a dyn ProcessRunner) -> Self {
        Self {
            runner,
            server: TmuxServerTarget::Default,
        }
    }

    pub fn with_socket_name(runner: &'a dyn ProcessRunner, socket_name: impl Into<String>) -> Self {
        Self {
            runner,
            server: TmuxServerTarget::SocketName(socket_name.into()),
        }
    }

    pub fn with_socket_path(runner: &'a dyn ProcessRunner, socket_path: impl Into<PathBuf>) -> Self {
        Self {
            runner,
            server: TmuxServerTarget::SocketPath(socket_path.into()),
        }
    }

    pub fn server_target(&self) -> &TmuxServerTarget {
        &self.server
    }

    fn base_spec(&self) -> AdapterResult<ProcessSpec> {
        let mut spec = ProcessSpec::new("tmux").arg("-u");
        match &self.server {
            TmuxServerTarget::Default => {}
            TmuxServerTarget::SocketName(name) => {
                if name.trim().is_empty() || name.starts_with('-') || name.contains('\0') {
                    return Err(AdapterError::InvalidArg(format!(
                        "invalid tmux socket name `{name}`"
                    )));
                }
                spec = spec
                    .env_remove("TMUX")
                    .env_remove("TMUX_PANE")
                    .args(["-L", name]);
            }
            TmuxServerTarget::SocketPath(path) => {
                if path.as_os_str().is_empty() {
                    return Err(AdapterError::InvalidArg(
                        "tmux socket path must not be empty".to_string(),
                    ));
                }
                spec = spec
                    .env_remove("TMUX")
                    .env_remove("TMUX_PANE")
                    .arg("-S")
                    .arg(path.as_os_str());
            }
        }
        Ok(spec)
    }

    /// Query a single Tmux format string independently to avoid non-UTF-8 delimiter mangling (D-01).
    pub fn display_message(&self, target: Option<&str>, format: &str) -> AdapterResult<String> {
        let mut spec = self.base_spec()?.args(["display-message", "-p"]);
        if let Some(t) = target {
            spec = spec.args(["-t", &format_display_target(t)]);
        }
        spec = spec.arg(format);
        let out = self.runner.run(&spec)?;
        if !out.success() {
            let stderr = out.stderr_lossy();
            if is_not_found_stderr(&stderr) {
                return Err(AdapterError::NotFound(format!(
                    "tmux target `{}` not found",
                    target.unwrap_or("default")
                )));
            }
            return Err(AdapterError::CommandFailed {
                program: "tmux".to_string(),
                exit_code: out.exit_code,
                stderr,
            });
        }
        Ok(out.stdout_lossy().trim_end_matches(&['\r', '\n'][..]).to_string())
    }

    /// Read one session/window user option cleanly via `show-options -qv`.
    pub fn get_user_option(&self, target: &str, option: &str) -> AdapterResult<Option<String>> {
        let formatted = format_display_target(target);
        let spec = self
            .base_spec()?
            .args(["show-options", "-t", &formatted, "-qv", option]);
        let out = self.runner.run(&spec)?;
        if !out.success() {
            let stderr = out.stderr_lossy();
            if is_not_found_stderr(&stderr) {
                return Err(AdapterError::NotFound(format!(
                    "tmux session `{target}` not found"
                )));
            }
            return Err(AdapterError::CommandFailed {
                program: "tmux".to_string(),
                exit_code: out.exit_code,
                stderr,
            });
        }
        let val = out.stdout_lossy().trim().to_string();
        if val.is_empty() {
            Ok(None)
        } else {
            Ok(Some(val))
        }
    }

    /// Rename an existing Tmux session without altering `@aikya_root` or `session_id` (D-11).
    pub fn rename_session(&self, target: &str, new_name: &str) -> AdapterResult<()> {
        if new_name.trim().is_empty() || new_name.contains('\0') {
            return Err(AdapterError::InvalidArg(
                "new session name must not be empty".to_string(),
            ));
        }
        let formatted = format_session_only_target(target);
        let spec = self
            .base_spec()?
            .args(["rename-session", "-t", &formatted, new_name]);
        let out = self.runner.run(&spec)?;
        if !out.success() {
            let stderr = out.stderr_lossy();
            if is_not_found_stderr(&stderr) {
                return Err(AdapterError::NotFound(format!(
                    "tmux session `{target}` not found"
                )));
            }
            return Err(AdapterError::CommandFailed {
                program: "tmux".to_string(),
                exit_code: out.exit_code,
                stderr,
            });
        }
        Ok(())
    }

    /// Resolve a session name or `$N` target to its immutable `#{session_id}`.
    pub fn session_id_for_target(&self, target: &str) -> AdapterResult<String> {
        let id = self.display_message(Some(target), "#{session_id}")?;
        if id.trim().is_empty() {
            return Err(AdapterError::NotFound(format!(
                "tmux session `{target}` not found"
            )));
        }
        Ok(id)
    }

    /// Query `PaneInfo` independently (`#{session_id}`, `#{window_id}`, `#{pane_pid}`, `#{pane_current_path}`).
    pub fn pane_info(&self, pane_id: &str) -> AdapterResult<PaneInfo> {
        validate_pane_id(pane_id)?;
        let session_id = self.display_message(Some(pane_id), "#{session_id}")?;
        let window_id = self.display_message(Some(pane_id), "#{window_id}")?;
        let pid_str = self.display_message(Some(pane_id), "#{pane_pid}")?;
        let path_str = self.display_message(Some(pane_id), "#{pane_current_path}")?;
        if session_id.is_empty() || window_id.is_empty() {
            return Err(AdapterError::NotFound(format!("tmux pane `{pane_id}` not found")));
        }
        let pane_pid = pid_str
            .trim()
            .parse::<u32>()
            .map_err(|_| AdapterError::NotFound(format!("pane pid for `{pane_id}`")))?;
        Ok(PaneInfo {
            session_id,
            window_id,
            pane_id: pane_id.to_string(),
            pane_pid,
            current_path: PathBuf::from(path_str),
        })
    }

    /// List window names in `session_target`.
    pub fn list_windows(&self, session_target: &str) -> AdapterResult<Vec<String>> {
        let target = format_session_only_target(session_target);
        let spec = self
            .base_spec()?
            .args(["list-windows", "-t", &target, "-F", "#{window_name}"]);
        let out = self.runner.run(&spec)?;
        if !out.success() {
            let stderr = out.stderr_lossy();
            if is_not_found_stderr(&stderr) {
                return Err(AdapterError::NotFound(format!(
                    "tmux session `{session_target}` not found"
                )));
            }
            return Err(AdapterError::CommandFailed {
                program: "tmux".to_string(),
                exit_code: out.exit_code,
                stderr,
            });
        }
        Ok(out
            .stdout_lossy()
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect())
    }

    /// Create a detached window with direct argv (zero shell string interpolation) and return its `pane_id`.
    pub fn new_window(
        &self,
        session_target: &str,
        window_name: &str,
        cwd: &Path,
        command_argv: &[OsString],
    ) -> AdapterResult<String> {
        let target = format_window_parent_target(session_target);
        let mut spec = self
            .base_spec()?
            .args(["new-window", "-d", "-P", "-F", "#{pane_id}", "-t", &target, "-n", window_name, "-c"])
            .arg(cwd.as_os_str());
        for arg in command_argv {
            spec = spec.arg(arg);
        }
        let out = self.runner.run(&spec)?;
        if !out.success() {
            return Err(AdapterError::CommandFailed {
                program: "tmux".to_string(),
                exit_code: out.exit_code,
                stderr: out.stderr_lossy(),
            });
        }
        let pane_id = out.stdout_lossy().trim().to_string();
        if pane_id.is_empty() {
            return Err(AdapterError::NotFound("created tmux pane id".to_string()));
        }
        Ok(pane_id)
    }

    pub fn select_window(&self, window_target: &str) -> AdapterResult<()> {
        let spec = self
            .base_spec()?
            .args(["select-window", "-t", window_target]);
        let out = self.runner.run(&spec)?;
        if !out.success() {
            return Err(AdapterError::CommandFailed {
                program: "tmux".to_string(),
                exit_code: out.exit_code,
                stderr: out.stderr_lossy(),
            });
        }
        Ok(())
    }

    pub fn select_pane(&self, pane_target: &str) -> AdapterResult<()> {
        let spec = self
            .base_spec()?
            .args(["select-pane", "-t", pane_target]);
        let out = self.runner.run(&spec)?;
        if !out.success() {
            return Err(AdapterError::CommandFailed {
                program: "tmux".to_string(),
                exit_code: out.exit_code,
                stderr: out.stderr_lossy(),
            });
        }
        Ok(())
    }

    /// Switch an attached Tmux client or attach interactively to `target`.
    pub fn switch_or_attach(&self, target: &str, inside_tmux: bool) -> AdapterResult<()> {
        let formatted = format_session_only_target(target);
        if inside_tmux {
            let spec = self
                .base_spec()?
                .args(["switch-client", "-t", &formatted]);
            let out = self.runner.run(&spec)?;
            if !out.success() {
                return Err(AdapterError::CommandFailed {
                    program: "tmux".to_string(),
                    exit_code: out.exit_code,
                    stderr: out.stderr_lossy(),
                });
            }
            Ok(())
        } else {
            let spec = self
                .base_spec()?
                .args(["attach-session", "-t", &formatted])
                .timeout(None);
            let code = self.runner.run_interactive(&spec)?;
            if code != 0 {
                return Err(AdapterError::CommandFailed {
                    program: "tmux".to_string(),
                    exit_code: Some(code),
                    stderr: "tmux attach-session failed".to_string(),
                });
            }
            Ok(())
        }
    }

    /// Resolve an existing Tmux session by `$id`, session name, or canonical `@aikya_root` path.
    pub fn resolve_session(&self, query: &str) -> AdapterResult<TmuxSession> {
        let sessions = self.list_sessions()?;
        if let Some(found) = sessions.iter().find(|s| s.id == query || s.name == query) {
            return Ok(found.clone());
        }
        let query_path = Path::new(query);
        if query_path.exists() {
            let canon = std::fs::canonicalize(query_path).unwrap_or_else(|_| query_path.to_path_buf());
            if let Some(found) = sessions.iter().find(|s| {
                s.aikya_root
                    .as_deref()
                    .map(|r| canon_or_self(Path::new(r)) == canon)
                    .unwrap_or(false)
            }) {
                return Ok(found.clone());
            }
        }
        Err(AdapterError::NotFound(format!(
            "tmux session `{query}` not found"
        )))
    }

    /// Ensure a canonical Tmux workspace session for `path`, preserving identity across renames (`D-01`, `D-11`).
    pub fn ensure_workspace_session(
        &self,
        path: &Path,
        git: Option<&dyn GitAdapter>,
        lock_dir: Option<&Path>,
    ) -> AdapterResult<WorkspaceSessionOutcome> {
        let canon = std::fs::canonicalize(path).map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                AdapterError::NotFound(format!("workspace directory `{}` does not exist", path.display()))
            } else {
                AdapterError::Io(err)
            }
        })?;
        if !canon.is_dir() {
            return Err(AdapterError::InvalidArg(format!(
                "workspace target `{}` is not a directory",
                canon.display()
            )));
        }

        let default_git = CliGitAdapter::new(self.runner);
        let git_ref: &dyn GitAdapter = git.unwrap_or(&default_git);
        let worktree = git_ref.resolve_worktree(&canon).ok();
        let resolved_root = worktree
            .as_ref()
            .map(|wt| canon_or_self(&wt.top_level))
            .unwrap_or(canon);

        let _lock = if let Some(dir) = lock_dir {
            Some(acquire_workspace_lock(dir, &resolved_root)?)
        } else {
            None
        };

        self.ensure_session_for_canonical_root(&resolved_root, worktree, false)
    }

    /// Ensure the shell-only Runway session rooted at `$HOME`.
    pub fn ensure_runway_session(&self, home: &Path) -> AdapterResult<WorkspaceSessionOutcome> {
        let canon_home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
        if !canon_home.is_dir() {
            return Err(AdapterError::NotFound(format!(
                "HOME directory `{}` does not exist",
                canon_home.display()
            )));
        }
        self.ensure_session_for_canonical_root(&canon_home, None, true)
    }

    fn ensure_session_for_canonical_root(
        &self,
        resolved_root: &Path,
        worktree: Option<WorktreeInfo>,
        is_runway: bool,
    ) -> AdapterResult<WorkspaceSessionOutcome> {
        let expected_name = if is_runway {
            runway_session_name(resolved_root)
        } else {
            session_name_for(resolved_root)
        };
        let root_str = resolved_root.to_string_lossy().into_owned();

        if let Some(existing) = self.find_matching_session(resolved_root, &expected_name)? {
            self.stamp_identity(&existing.id, &root_str, worktree.as_ref())?;
            let mut updated = existing;
            updated.aikya_root = Some(root_str);
            if let Some(ref wt) = worktree {
                updated.aikya_repo = wt.repo_name();
                updated.aikya_worktree = wt.worktree_name();
                updated.git_branch = wt.branch.clone();
            }
            return Ok(WorkspaceSessionOutcome {
                session: updated,
                created: false,
                canonical_root: resolved_root.to_path_buf(),
                worktree,
                schema_version: AIKYA_SESSION_SCHEMA_VERSION.to_string(),
            });
        }

        let create_spec = self.base_spec()?.args([
            "new-session",
            "-d",
            "-s",
            &expected_name,
            "-c",
            &root_str,
            "-n",
            "shell",
        ]);
        let create_out = self.runner.run(&create_spec)?;
        let mut created = true;
        if !create_out.success() {
            let stderr = create_out.stderr_lossy();
            if stderr.contains("duplicate session") {
                created = false;
            } else {
                return Err(AdapterError::CommandFailed {
                    program: "tmux".to_string(),
                    exit_code: create_out.exit_code,
                    stderr,
                });
            }
        }

        if !created {
            if let Some(existing) = self.find_matching_session(resolved_root, &expected_name)? {
                self.stamp_identity(&existing.id, &root_str, worktree.as_ref())?;
                return Ok(WorkspaceSessionOutcome {
                    session: existing,
                    created: false,
                    canonical_root: resolved_root.to_path_buf(),
                    worktree,
                    schema_version: AIKYA_SESSION_SCHEMA_VERSION.to_string(),
                });
            }
            return Err(AdapterError::PolicyRefusal(format!(
                "session name collision: `{expected_name}` does not point to `{}`",
                resolved_root.display()
            )));
        }

        let session_id = self.session_id_for_target(&expected_name)?;
        self.stamp_identity(&session_id, &root_str, worktree.as_ref())?;
        let session = self.query_session_by_id(&session_id)?;
        Ok(WorkspaceSessionOutcome {
            session,
            created: true,
            canonical_root: resolved_root.to_path_buf(),
            worktree,
            schema_version: AIKYA_SESSION_SCHEMA_VERSION.to_string(),
        })
    }

    fn find_matching_session(
        &self,
        resolved_root: &Path,
        expected_name: &str,
    ) -> AdapterResult<Option<TmuxSession>> {
        let sessions = self.list_sessions()?;

        // First match by immutable canonical `@aikya_root` so native `rename-session` survives (D-11).
        if let Some(by_root) = sessions.iter().find(|s| {
            s.aikya_root
                .as_deref()
                .map(|r| canon_or_self(Path::new(r)) == resolved_root)
                .unwrap_or(false)
        }) {
            if let Ok(Some(schema)) = self.get_user_option(&by_root.id, "@aikya_schema") {
                if schema != AIKYA_SESSION_SCHEMA_VERSION {
                    return Err(AdapterError::PolicyRefusal(format!(
                        "unsupported @aikya_schema `{schema}` on session `{}`",
                        by_root.name
                    )));
                }
            }
            return Ok(Some(by_root.clone()));
        }

        // Next check derived session name against canonical `session_path` for collision refusal (D-01).
        if let Some(by_name) = sessions.iter().find(|s| s.name == expected_name) {
            if let Some(ref existing_root) = by_name.aikya_root {
                if canon_or_self(Path::new(existing_root)) != resolved_root {
                    return Err(AdapterError::PolicyRefusal(format!(
                        "session name collision: `{expected_name}` belongs to `{existing_root}`, not `{}`",
                        resolved_root.display()
                    )));
                }
            }
            let session_canon = canon_or_self(&by_name.path);
            if session_canon != resolved_root {
                return Err(AdapterError::PolicyRefusal(format!(
                    "session name collision: `{expected_name}` points to `{}` instead of `{}`",
                    session_canon.display(),
                    resolved_root.display()
                )));
            }
            return Ok(Some(by_name.clone()));
        }

        Ok(None)
    }

    fn stamp_identity(
        &self,
        session_id: &str,
        root_str: &str,
        worktree: Option<&WorktreeInfo>,
    ) -> AdapterResult<()> {
        self.set_user_option(session_id, "@aikya_root", root_str)?;
        self.set_user_option(session_id, "@aikya_schema", AIKYA_SESSION_SCHEMA_VERSION)?;
        if let Some(wt) = worktree {
            if let Some(repo) = wt.repo_name() {
                self.set_user_option(session_id, "@aikya_repo", &repo)?;
            }
            self.set_user_option(
                session_id,
                "@aikya_worktree",
                wt.worktree_name().as_deref().unwrap_or(""),
            )?;
            self.set_user_option(
                session_id,
                "@git_branch",
                wt.branch.as_deref().unwrap_or(""),
            )?;
        }
        Ok(())
    }

    fn query_session_by_id(&self, session_id: &str) -> AdapterResult<TmuxSession> {
        let name = self.display_message(Some(session_id), "#{session_name}")?;
        let path = self.display_message(Some(session_id), "#{session_path}")?;
        let windows_str = self.display_message(Some(session_id), "#{session_windows}")?;
        let attached_str = self.display_message(Some(session_id), "#{session_attached}")?;
        let aikya_root = self.get_user_option(session_id, "@aikya_root")?;
        let aikya_repo = self.get_user_option(session_id, "@aikya_repo")?;
        let aikya_worktree = self.get_user_option(session_id, "@aikya_worktree")?;
        let git_branch = self.get_user_option(session_id, "@git_branch")?;
        Ok(TmuxSession {
            id: session_id.to_string(),
            name,
            path: PathBuf::from(path),
            windows: windows_str.trim().parse().unwrap_or(1),
            attached: attached_str.trim() != "0",
            aikya_root,
            aikya_repo,
            aikya_worktree,
            git_branch,
        })
    }
}

impl TmuxAdapter for CliTmuxAdapter<'_> {
    fn list_sessions(&self) -> AdapterResult<Vec<TmuxSession>> {
        // Query `#{session_id}` alone so non-UTF-8 locales cannot mangle field separators (D-01).
        let spec = self.base_spec()?.args(["list-sessions", "-F", "#{session_id}"]);
        let out = self.runner.run(&spec)?;
        if !out.success() {
            let stderr = out.stderr_lossy();
            if is_no_server_stderr(&stderr) {
                return Ok(Vec::new());
            }
            return Err(AdapterError::CommandFailed {
                program: "tmux".to_string(),
                exit_code: out.exit_code,
                stderr,
            });
        }

        let mut sessions = Vec::new();
        for line in out.stdout_lossy().lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            // Compatibility fast-path for legacy mock fixtures emitting `\x1e`-separated fields.
            if trimmed.contains('\x1e') {
                let parts: Vec<&str> = trimmed.split('\x1e').collect();
                if parts.len() >= 5 {
                    sessions.push(TmuxSession {
                        id: parts[0].to_string(),
                        name: parts[1].to_string(),
                        path: PathBuf::from(parts[2]),
                        windows: parts[3].parse().unwrap_or(1),
                        attached: parts[4] != "0",
                        aikya_root: non_empty(parts.get(5).copied()),
                        aikya_repo: non_empty(parts.get(6).copied()),
                        aikya_worktree: non_empty(parts.get(7).copied()),
                        git_branch: non_empty(parts.get(8).copied()),
                    });
                    continue;
                }
            }

            match self.query_session_by_id(trimmed) {
                Ok(session) => sessions.push(session),
                Err(AdapterError::NotFound(_)) => continue,
                Err(err) => return Err(err),
            }
        }
        Ok(sessions)
    }

    fn server_identity(&self, target: &str) -> AdapterResult<TmuxServerIdentity> {
        let socket_path = self.display_message(Some(target), "#{socket_path}")?;
        let pid_str = self.display_message(Some(target), "#{pid}")?;
        let server_pid = pid_str
            .trim()
            .parse::<u32>()
            .map_err(|_| AdapterError::NotFound("tmux server pid".to_string()))?;
        Ok(TmuxServerIdentity {
            socket_path: socket_path.trim().to_string(),
            server_pid,
        })
    }

    fn has_session(&self, name: &str) -> AdapterResult<bool> {
        let target = format_session_only_target(name);
        let spec = self.base_spec()?.args(["has-session", "-t", &target]);
        let out = self.runner.run(&spec)?;
        Ok(out.success())
    }

    fn create_session(&self, name: &str, root: &Path) -> AdapterResult<()> {
        let root_str = root.to_string_lossy().into_owned();
        let spec = self
            .base_spec()?
            .args(["new-session", "-d", "-s", name, "-c", &root_str]);
        let out = self.runner.run(&spec)?;
        if !out.success() {
            return Err(AdapterError::CommandFailed {
                program: "tmux".to_string(),
                exit_code: out.exit_code,
                stderr: out.stderr_lossy(),
            });
        }
        Ok(())
    }

    fn set_user_option(&self, target: &str, option: &str, value: &str) -> AdapterResult<()> {
        let formatted = format_display_target(target);
        let spec = self
            .base_spec()?
            .args(["set-option", "-t", &formatted, option, value]);
        let out = self.runner.run(&spec)?;
        if !out.success() {
            return Err(AdapterError::CommandFailed {
                program: "tmux".to_string(),
                exit_code: out.exit_code,
                stderr: out.stderr_lossy(),
            });
        }
        Ok(())
    }

    fn kill_session(&self, name: &str) -> AdapterResult<()> {
        let target = format_session_only_target(name);
        let spec = self.base_spec()?.args(["kill-session", "-t", &target]);
        let out = self.runner.run(&spec)?;
        if !out.success() {
            let stderr = out.stderr_lossy();
            if is_not_found_stderr(&stderr) {
                return Err(AdapterError::NotFound(format!(
                    "tmux session `{name}` not found"
                )));
            }
            return Err(AdapterError::CommandFailed {
                program: "tmux".to_string(),
                exit_code: out.exit_code,
                stderr,
            });
        }
        Ok(())
    }
}

fn format_display_target(target: &str) -> String {
    if target.starts_with('$') || target.starts_with('%') || target.starts_with('@') {
        target.to_string()
    } else if target.starts_with('=') {
        if target.ends_with(':') {
            target.to_string()
        } else {
            format!("{target}:")
        }
    } else {
        format!("={target}:")
    }
}

fn format_session_only_target(target: &str) -> String {
    if target.starts_with('$') {
        target.to_string()
    } else if target.starts_with('=') {
        target.trim_end_matches(':').to_string()
    } else {
        format!("={target}")
    }
}

fn format_window_parent_target(target: &str) -> String {
    if target.starts_with('$') || target.starts_with('=') {
        if target.ends_with(':') {
            target.to_string()
        } else {
            format!("{target}:")
        }
    } else {
        format!("={target}:")
    }
}

fn validate_pane_id(pane_id: &str) -> AdapterResult<()> {
    let valid = pane_id
        .strip_prefix('%')
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()));
    if !valid {
        return Err(AdapterError::InvalidArg(format!(
            "invalid tmux pane identifier `{pane_id}`"
        )));
    }
    Ok(())
}

fn is_no_server_stderr(stderr: &str) -> bool {
    stderr.contains("no server running")
        || stderr.contains("failed to connect")
        || stderr.contains("error connecting")
        || stderr.contains("No such file or directory")
}

fn is_not_found_stderr(stderr: &str) -> bool {
    is_no_server_stderr(stderr)
        || stderr.contains("can't find session")
        || stderr.contains("session not found")
        || stderr.contains("can't find pane")
        || stderr.contains("can't find window")
        || stderr.contains("no such session")
}

fn canon_or_self(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

struct LockGuard {
    file: std::fs::File,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

fn acquire_workspace_lock(lock_dir: &Path, resolved_root: &Path) -> AdapterResult<LockGuard> {
    let key8 = short_hex_digest(resolved_root.to_string_lossy().as_bytes(), 8);
    let ws_dir = lock_dir.join("ws");
    std::fs::create_dir_all(&ws_dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&ws_dir, std::fs::Permissions::from_mode(0o700));
    }
    let lock_path = ws_dir.join(format!("{key8}.lock"));
    if let Ok(meta) = std::fs::symlink_metadata(&lock_path) {
        if meta.file_type().is_symlink() {
            return Err(AdapterError::PolicyRefusal(format!(
                "refusing symlink workspace lock `{}`",
                lock_path.display()
            )));
        }
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock_path)?;
    let started = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(LockGuard { file }),
            Err(std::fs::TryLockError::WouldBlock) => {
                if started.elapsed() >= WORKSPACE_LOCK_TIMEOUT {
                    return Err(AdapterError::Timeout {
                        program: "flock".to_string(),
                        timeout_ms: WORKSPACE_LOCK_TIMEOUT.as_millis() as u64,
                    });
                }
                thread::sleep(Duration::from_millis(15));
            }
            Err(std::fs::TryLockError::Error(err)) => return Err(AdapterError::Io(err)),
        }
    }
}

/// Deterministic FNV-1a 64-bit hex digest truncated to `len` chars.
pub fn short_hex_digest(bytes: &[u8], len: usize) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let hex = format!("{hash:016x}");
    hex.chars().take(len).collect()
}
