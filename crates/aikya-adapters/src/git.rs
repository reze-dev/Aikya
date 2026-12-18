use std::ffi::OsStr;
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

impl WorktreeInfo {
    /// Derive the repository name from `common_dir` (matching `tmux/scripts/git-branch`).
    pub fn repo_name(&self) -> Option<String> {
        let base = self.common_dir.file_name().and_then(OsStr::to_str);
        if base == Some(".git") {
            return self
                .common_dir
                .parent()
                .and_then(|p| p.file_name())
                .map(|s| s.to_string_lossy().into_owned());
        }
        self.common_dir
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .or_else(|| {
                self.top_level
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
            })
    }

    /// Derive the linked worktree name when inside a secondary worktree.
    pub fn worktree_name(&self) -> Option<String> {
        if !self.is_linked_worktree {
            return None;
        }
        self.git_dir
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .or_else(|| {
                self.top_level
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
            })
    }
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

/// One file status record parsed verbatim from `git status --porcelain=v1 -z -uall` (fixes D-03).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitStatusEntry {
    pub index_status: char,
    pub worktree_status: char,
    pub path: String,
    pub orig_path: Option<String>,
}

/// Byte-preserving file status record for raw non-UTF-8 Unix filenames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawGitStatusEntry {
    pub index_status: u8,
    pub worktree_status: u8,
    pub path: Vec<u8>,
    pub orig_path: Option<Vec<u8>>,
}

/// Outcome of resolving or safely creating a linked Git worktree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeEnsureResult {
    pub path: PathBuf,
    pub branch: String,
    pub created: bool,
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

    /// Return true when the working tree and index contain zero changes or untracked files.
    pub fn is_clean(&self, root: &Path) -> AdapterResult<bool> {
        Ok(self.status_porcelain(root)?.is_empty())
    }

    /// Return raw byte-preserving status entries from `git status --porcelain=v1 -z -uall`.
    pub fn status_porcelain_raw(&self, root: &Path) -> AdapterResult<Vec<RawGitStatusEntry>> {
        let spec = self.base_spec(root).args([
            "-c",
            "core.quotepath=false",
            "status",
            "--porcelain=v1",
            "-z",
            "-uall",
        ]);
        let out = self.runner.run(&spec)?;
        if !out.success() {
            return Err(AdapterError::CommandFailed {
                program: "git".to_string(),
                exit_code: out.exit_code,
                stderr: out.stderr_lossy(),
            });
        }
        Ok(parse_status_porcelain_z_raw(&out.stdout))
    }

    /// Check whether local branch `refs/heads/<branch>` already exists.
    pub fn branch_exists(&self, root: &Path, branch: &str) -> AdapterResult<bool> {
        validate_branch_name(branch)?;
        let ref_name = format!("refs/heads/{branch}");
        let spec = self
            .base_spec(root)
            .args(["show-ref", "--verify", "--quiet", &ref_name]);
        let out = self.runner.run(&spec)?;
        if out.success() {
            return Ok(true);
        }
        if out.exit_code == Some(1) {
            return Ok(false);
        }
        Err(AdapterError::CommandFailed {
            program: "git".to_string(),
            exit_code: out.exit_code,
            stderr: out.stderr_lossy(),
        })
    }

    /// Resolve or create a linked Git worktree for `branch` without discarding or resetting state.
    pub fn ensure_worktree(
        &self,
        repo_path: &Path,
        worktree_path: &Path,
        branch: &str,
    ) -> AdapterResult<WorktreeEnsureResult> {
        validate_branch_name(branch)?;
        let info = self.resolve_worktree(repo_path)?;
        let repo_root = canon_or_self(&info.top_level);
        let existing = self.list_worktrees(&repo_root)?;

        if let Some(found) = existing
            .iter()
            .find(|entry| entry.branch.as_deref() == Some(branch))
        {
            return Ok(WorktreeEnsureResult {
                path: canon_or_self(&found.path),
                branch: branch.to_string(),
                created: false,
            });
        }

        if worktree_path.exists() {
            let canon_target = canon_or_self(worktree_path);
            if let Some(found) = existing
                .iter()
                .find(|entry| canon_or_self(&entry.path) == canon_target)
            {
                if let Some(ref existing_branch) = found.branch {
                    if existing_branch != branch {
                        return Err(AdapterError::PolicyRefusal(format!(
                            "worktree `{}` is already on branch `{existing_branch}`, expected `{branch}`",
                            canon_target.display()
                        )));
                    }
                }
                return Ok(WorktreeEnsureResult {
                    path: canon_target,
                    branch: branch.to_string(),
                    created: false,
                });
            }
            return Err(AdapterError::PolicyRefusal(format!(
                "path `{}` exists and is not a worktree for branch `{branch}`",
                canon_target.display()
            )));
        }

        if info.head_oid.is_none() {
            return Err(AdapterError::PolicyRefusal(
                "repository has no commits; create an initial commit before adding a worktree"
                    .to_string(),
            ));
        }

        if let Some(parent) = worktree_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }

        let wt_arg = worktree_path.as_os_str();
        let spec = if self.branch_exists(&repo_root, branch)? {
            self.base_spec(&repo_root)
                .args(["worktree", "add", "--"])
                .arg(wt_arg)
                .arg(branch)
        } else {
            self.base_spec(&repo_root)
                .args(["worktree", "add", "-b", branch, "--"])
                .arg(wt_arg)
        };
        let out = self.runner.run(&spec)?;
        if !out.success() {
            return Err(AdapterError::CommandFailed {
                program: "git".to_string(),
                exit_code: out.exit_code,
                stderr: out.stderr_lossy(),
            });
        }

        Ok(WorktreeEnsureResult {
            path: canon_or_self(worktree_path),
            branch: branch.to_string(),
            created: true,
        })
    }
}

impl GitAdapter for CliGitAdapter<'_> {
    fn resolve_worktree(&self, path: &Path) -> AdapterResult<WorktreeInfo> {
        // When passed an existing file path, execute git from its containing directory.
        let git_cwd = match std::fs::metadata(path) {
            Ok(meta) if meta.is_file() => path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(path),
            _ => path,
        };

        let spec = self.base_spec(git_cwd).args([
            "rev-parse",
            "--show-toplevel",
            "--git-dir",
            "--git-common-dir",
            "--abbrev-ref",
            "HEAD",
        ]);
        let out = self.runner.run(&spec)?;
        let (top_str, git_dir_str, common_dir_str, branch_str) = if out.success() {
            let text = out.stdout_lossy();
            let mut lines = text.lines();
            let top = lines
                .next()
                .ok_or_else(|| AdapterError::NotFound("git toplevel".to_string()))?
                .to_string();
            let git_dir = lines.next().unwrap_or(".git").to_string();
            let common_dir = lines.next().unwrap_or(&git_dir).to_string();
            let branch = lines
                .next()
                .map(str::trim)
                .filter(|b| !b.is_empty() && *b != "HEAD")
                .map(str::to_string);
            (top, git_dir, common_dir, branch)
        } else {
            // Retry without `HEAD` so repositories with zero commits (unborn HEAD) resolve cleanly.
            let unborn_spec = self.base_spec(git_cwd).args([
                "rev-parse",
                "--show-toplevel",
                "--git-dir",
                "--git-common-dir",
            ]);
            let unborn_out = self.runner.run(&unborn_spec)?;
            if !unborn_out.success() {
                return Err(AdapterError::CommandFailed {
                    program: "git".to_string(),
                    exit_code: unborn_out.exit_code,
                    stderr: unborn_out.stderr_lossy(),
                });
            }
            let text = unborn_out.stdout_lossy();
            let mut lines = text.lines();
            let top = lines
                .next()
                .ok_or_else(|| AdapterError::NotFound("git toplevel".to_string()))?
                .to_string();
            let git_dir = lines.next().unwrap_or(".git").to_string();
            let common_dir = lines.next().unwrap_or(&git_dir).to_string();

            let sym_spec = self
                .base_spec(git_cwd)
                .args(["symbolic-ref", "--quiet", "--short", "HEAD"]);
            let branch = self
                .runner
                .run(&sym_spec)
                .ok()
                .filter(|o| o.success())
                .map(|o| o.stdout_lossy().trim().to_string())
                .filter(|s| !s.is_empty());
            (top, git_dir, common_dir, branch)
        };

        // `--git-dir` and `--git-common-dir` may be relative to `git_cwd` (not `top_level`).
        let top_level = canon_or_self(Path::new(&top_str));
        let git_dir = canon_or_self(&resolve_rel(git_cwd, &git_dir_str));
        let common_dir = canon_or_self(&resolve_rel(git_cwd, &common_dir_str));
        let is_linked_worktree = git_dir != common_dir;

        let head_spec = self.base_spec(git_cwd).args(["rev-parse", "HEAD"]);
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
            branch: branch_str,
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
        let spec = self.base_spec(root).args([
            "-c",
            "core.quotepath=false",
            "status",
            "--porcelain=v1",
            "-z",
            "-uall",
        ]);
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

fn canon_or_self(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn validate_branch_name(branch: &str) -> AdapterResult<()> {
    let trimmed = branch.trim();
    if trimmed.is_empty() || trimmed != branch {
        return Err(AdapterError::InvalidArg(
            "branch name must not be empty or have surrounding whitespace".to_string(),
        ));
    }
    if branch.contains('\0')
        || branch.starts_with('-')
        || branch.contains("..")
        || branch.chars().any(char::is_whitespace)
    {
        return Err(AdapterError::InvalidArg(format!(
            "invalid branch name `{branch}`"
        )));
    }
    Ok(())
}

/// Parse `git status --porcelain=v1 -z -uall` preserving raw bytes and ` -> ` in paths.
pub fn parse_status_porcelain_z_raw(bytes: &[u8]) -> Vec<RawGitStatusEntry> {
    let mut records = bytes.split(|&b| b == 0);
    let mut entries = Vec::new();
    while let Some(rec) = records.next() {
        if rec.len() < 4 || rec[2] != b' ' {
            continue;
        }
        let index_status = rec[0];
        let worktree_status = rec[1];
        let path = rec[3..].to_vec();
        let orig_path = if matches!(index_status, b'R' | b'C')
            || matches!(worktree_status, b'R' | b'C')
        {
            records.next().map(|r| r.to_vec())
        } else {
            None
        };
        entries.push(RawGitStatusEntry {
            index_status,
            worktree_status,
            path,
            orig_path,
        });
    }
    entries
}

/// Parse `git status --porcelain=v1 -z -uall` preserving exact paths containing spaces or ` -> `.
pub fn parse_status_porcelain_z(bytes: &[u8]) -> Vec<GitStatusEntry> {
    parse_status_porcelain_z_raw(bytes)
        .into_iter()
        .map(|raw| GitStatusEntry {
            index_status: raw.index_status as char,
            worktree_status: raw.worktree_status as char,
            path: String::from_utf8_lossy(&raw.path).into_owned(),
            orig_path: raw
                .orig_path
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned()),
        })
        .collect()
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
