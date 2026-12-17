use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{AdapterError, AdapterResult};
use crate::process::{ProcessRunner, ProcessSpec};

/// Resolved repository and worktree identity metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeInfo {
    pub top_level: PathBuf,
    pub git_dir: PathBuf,
    pub common_dir: PathBuf,
    pub is_linked_worktree: bool,
    pub branch: Option<String>,
    pub head_oid: Option<String>,
}

/// One worktree entry from `git worktree list --porcelain -z`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitWorktreeEntry {
    pub path: PathBuf,
    pub head_oid: Option<String>,
    pub branch: Option<String>,
    pub bare: bool,
    pub detached: bool,
}

/// One file status record parsed verbatim from `git status --porcelain=v1 -z` (fixes D-03).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitStatusEntry {
    pub index_status: char,
    pub worktree_status: char,
    pub path: String,
    pub orig_path: Option<String>,
}

/// Git inspection and worktree identity adapter (passive read-only defaults).
pub trait GitAdapter: Send + Sync {
    fn resolve_worktree(&self, path: &Path) -> AdapterResult<WorktreeInfo>;
    fn list_worktrees(&self, root: &Path) -> AdapterResult<Vec<GitWorktreeEntry>>;
    fn status_porcelain(&self, root: &Path) -> AdapterResult<Vec<GitStatusEntry>>;
}

/// CLI-backed Git adapter executing via `ProcessRunner` with cleared override vars.
pub struct CliGitAdapter<'a> {
    runner: &'a dyn ProcessRunner,
}

impl<'a> CliGitAdapter<'a> {
    pub fn new(runner: &'a dyn ProcessRunner) -> Self {
        Self { runner }
    }

    fn base_spec(&self, cwd: &Path) -> ProcessSpec {
        ProcessSpec::new("git")
            .cwd(cwd)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .args(["-c", "core.fsmonitor=false"])
    }
}

impl GitAdapter for CliGitAdapter<'_> {
    fn resolve_worktree(&self, path: &Path) -> AdapterResult<WorktreeInfo> {
        let spec = self.base_spec(path).args([
            "rev-parse",
            "--show-toplevel",
            "--git-dir",
            "--git-common-dir",
            "--abbrev-ref",
            "HEAD",
        ]);
        let out = self.runner.run(&spec)?;
        if !out.success() {
            return Err(AdapterError::CommandFailed {
                program: "git".to_string(),
                exit_code: out.exit_code,
                stderr: out.stderr_lossy(),
            });
        }
        let text = out.stdout_lossy();
        let mut lines = text.lines();
        let top_str = lines
            .next()
            .ok_or_else(|| AdapterError::NotFound("git toplevel".to_string()))?;
        let git_dir_str = lines.next().unwrap_or(".git");
        let common_dir_str = lines.next().unwrap_or(git_dir_str);
        let branch_str = lines.next().map(str::trim).filter(|b| !b.is_empty() && *b != "HEAD");

        let top_level = PathBuf::from(top_str);
        let git_dir = resolve_rel(&top_level, git_dir_str);
        let common_dir = resolve_rel(&top_level, common_dir_str);
        let is_linked_worktree = git_dir != common_dir;

        let head_spec = self.base_spec(path).args(["rev-parse", "HEAD"]);
        let head_oid = self
            .runner
            .run(&head_spec)
            .ok()
            .filter(|o| o.success())
            .map(|o| o.stdout_lossy().trim().to_string())
            .filter(|s| !s.is_empty());

        Ok(WorktreeInfo {
            top_level,
            git_dir,
            common_dir,
            is_linked_worktree,
            branch: branch_str.map(str::to_string),
            head_oid,
        })
    }

    fn list_worktrees(&self, root: &Path) -> AdapterResult<Vec<GitWorktreeEntry>> {
        let spec = self
            .base_spec(root)
            .args(["worktree", "list", "--porcelain", "-z"]);
        let out = self.runner.run(&spec)?;
        if !out.success() {
            return Err(AdapterError::CommandFailed {
                program: "git".to_string(),
                exit_code: out.exit_code,
                stderr: out.stderr_lossy(),
            });
        }
        Ok(parse_worktree_porcelain_z(&out.stdout))
    }

    fn status_porcelain(&self, root: &Path) -> AdapterResult<Vec<GitStatusEntry>> {
        let spec = self
            .base_spec(root)
            .args(["-c", "core.quotepath=false", "status", "--porcelain=v1", "-z"]);
        let out = self.runner.run(&spec)?;
        if !out.success() {
            return Err(AdapterError::CommandFailed {
                program: "git".to_string(),
                exit_code: out.exit_code,
                stderr: out.stderr_lossy(),
            });
        }
        Ok(parse_status_porcelain_z(&out.stdout))
    }
}

fn resolve_rel(base: &Path, maybe_rel: &str) -> PathBuf {
    let p = Path::new(maybe_rel);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.join(p)
    }
}

/// Parse `git status --porcelain=v1 -z` preserving exact paths containing spaces or ` -> `.
pub fn parse_status_porcelain_z(bytes: &[u8]) -> Vec<GitStatusEntry> {
    let mut records = bytes.split(|&b| b == 0).peekable();
    let mut entries = Vec::new();
    while let Some(rec) = records.next() {
        if rec.len() < 4 || rec[2] != b' ' {
            continue;
        }
        let index_status = rec[0] as char;
        let worktree_status = rec[1] as char;
        let path = String::from_utf8_lossy(&rec[3..]).into_owned();
        let orig_path = if matches!(index_status, 'R' | 'C') {
            records
                .next()
                .map(|r| String::from_utf8_lossy(r).into_owned())
        } else {
            None
        };
        entries.push(GitStatusEntry {
            index_status,
            worktree_status,
            path,
            orig_path,
        });
    }
    entries
}

/// Parse `git worktree list --porcelain -z` records cleanly.
pub fn parse_worktree_porcelain_z(bytes: &[u8]) -> Vec<GitWorktreeEntry> {
    let mut entries = Vec::new();
    let mut current: Option<GitWorktreeEntry> = None;

    for raw in bytes.split(|&b| b == 0) {
        let field = String::from_utf8_lossy(raw);
        if field.is_empty() {
            if let Some(entry) = current.take() {
                entries.push(entry);
            }
            continue;
        }
        if let Some(path) = field.strip_prefix("worktree ") {
            if let Some(entry) = current.take() {
                entries.push(entry);
            }
            current = Some(GitWorktreeEntry {
                path: PathBuf::from(path),
                head_oid: None,
                branch: None,
                bare: false,
                detached: false,
            });
        } else if let Some(ref mut entry) = current {
            if let Some(head) = field.strip_prefix("HEAD ") {
                entry.head_oid = Some(head.to_string());
            } else if let Some(branch) = field.strip_prefix("branch ") {
                entry.branch = Some(
                    branch
                        .strip_prefix("refs/heads/")
                        .unwrap_or(branch)
                        .to_string(),
                );
            } else if field == "bare" {
                entry.bare = true;
            } else if field == "detached" {
                entry.detached = true;
            }
        }
    }
    if let Some(entry) = current {
        entries.push(entry);
    }
    entries
}
