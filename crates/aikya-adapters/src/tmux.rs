use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{AdapterError, AdapterResult};
use crate::process::{ProcessRunner, ProcessSpec};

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
}

impl<'a> CliTmuxAdapter<'a> {
    pub fn new(runner: &'a dyn ProcessRunner) -> Self {
        Self { runner }
    }
}

impl TmuxAdapter for CliTmuxAdapter<'_> {
    fn list_sessions(&self) -> AdapterResult<Vec<TmuxSession>> {
        // Use ASCII Record Separator (\x1e) instead of tab so non-UTF8 locales cannot rewrite delimiters (D-01).
        let fmt = "#{session_id}\x1e#{session_name}\x1e#{session_path}\x1e#{session_windows}\x1e#{session_attached}\x1e#{@aikya_root}\x1e#{@aikya_repo}\x1e#{@aikya_worktree}\x1e#{@git_branch}";
        let spec = ProcessSpec::new("tmux").args(["list-sessions", "-F", fmt]);
        let out = self.runner.run(&spec)?;
        if !out.success() {
            let stderr = out.stderr_lossy();
            if stderr.contains("no server running") || stderr.contains("failed to connect") {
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
            if line.trim().is_empty() {
                continue;
            }
            let parts: Vec<&str> = line.split('\x1e').collect();
            if parts.len() < 5 {
                continue;
            }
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
        }
        Ok(sessions)
    }

    fn server_identity(&self, target: &str) -> AdapterResult<TmuxServerIdentity> {
        let spec = ProcessSpec::new("tmux").args([
            "display-message",
            "-p",
            "-t",
            target,
            "#{socket_path}\x1e#{pid}",
        ]);
        let out = self.runner.run(&spec)?;
        if !out.success() {
            return Err(AdapterError::CommandFailed {
                program: "tmux".to_string(),
                exit_code: out.exit_code,
                stderr: out.stderr_lossy(),
            });
        }
        let text = out.stdout_lossy();
        let trimmed = text.trim();
        let (socket_path, pid_str) = trimmed
            .split_once('\x1e')
            .ok_or_else(|| AdapterError::NotFound("tmux server identity".to_string()))?;
        let server_pid = pid_str
            .parse::<u32>()
            .map_err(|_| AdapterError::NotFound("tmux server pid".to_string()))?;
        Ok(TmuxServerIdentity {
            socket_path: socket_path.to_string(),
            server_pid,
        })
    }

    fn has_session(&self, name: &str) -> AdapterResult<bool> {
        let target = format!("={name}");
        let spec = ProcessSpec::new("tmux").args(["has-session", "-t", &target]);
        let out = self.runner.run(&spec)?;
        Ok(out.success())
    }

    fn create_session(&self, name: &str, root: &Path) -> AdapterResult<()> {
        let root_str = root.to_string_lossy().into_owned();
        let spec = ProcessSpec::new("tmux").args(["new-session", "-d", "-s", name, "-c", &root_str]);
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
        let spec = ProcessSpec::new("tmux").args(["set-option", "-t", target, option, value]);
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
        let target = format!("={name}");
        let spec = ProcessSpec::new("tmux").args(["kill-session", "-t", &target]);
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
}

fn non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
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
