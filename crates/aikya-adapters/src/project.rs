//! Canonical project root, manifest, and multi-language marker resolution (resolves D-08).

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use aikya_domain::{Manifest, ToolchainKind};
use serde::{Deserialize, Serialize};

use crate::error::{AdapterError, AdapterResult};
use crate::git::{CliGitAdapter, GitAdapter, WorktreeInfo};
use crate::process::{ProcessRunner, StdProcessRunner};
use crate::toolchains::{
    all_toolchain_adapters, detect_toolchain_availability, detect_toolchains, discover_all_tasks,
    ToolchainAvailability, ToolchainTask,
};

const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

const UNTRUSTED_FILE_CANDIDATES: &[&str] = &[
    ".envrc",
    ".venv",
    ".venv/bin/activate",
    ".venv/bin/activate.fish",
    "Justfile",
    "justfile",
    ".justfile",
    "Makefile",
    "makefile",
    "GNUmakefile",
    ".nvim-tasks.json",
];

/// Detected language manifest marker file inside a project root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkerMatch {
    pub toolchain: ToolchainKind,
    pub marker: String,
    pub path: PathBuf,
}

/// Unified passive project resolution across AIKYA manifests, Git worktrees, and language markers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectResolution {
    pub input_path: PathBuf,
    pub root: PathBuf,
    pub manifest_root: PathBuf,
    pub manifest_path: Option<PathBuf>,
    pub db_path: Option<PathBuf>,
    pub manifest: Option<Manifest>,
    pub manifest_error: Option<String>,
    pub worktree: Option<WorktreeInfo>,
    pub is_git: bool,
    pub toolchains: Vec<ToolchainKind>,
    pub availability: Vec<ToolchainAvailability>,
    pub markers: Vec<MarkerMatch>,
    pub tasks: Vec<ToolchainTask>,
    pub untrusted_files: Vec<String>,
}

/// Canonicalize `path` to its physical filesystem path, returning `NotFound` when absent.
pub fn canonicalize_physical(path: &Path) -> AdapterResult<PathBuf> {
    fs::canonicalize(path).map_err(|err| {
        if err.kind() == ErrorKind::NotFound {
            AdapterError::NotFound(format!("path does not exist: {}", path.display()))
        } else {
            AdapterError::Io(err)
        }
    })
}

/// Reject mutable project files that are symlinks (`lstat` check).
pub fn reject_symlink(path: &Path) -> AdapterResult<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(AdapterError::PolicyRefusal(format!(
            "refusing symlinked path: {}",
            path.display()
        ))),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(AdapterError::Io(err)),
    }
}

/// Load and validate `.aikya.toml` from `root` passively.
pub fn load_manifest(root: &Path) -> AdapterResult<Manifest> {
    let path = root.join(".aikya.toml");
    let meta = fs::symlink_metadata(&path).map_err(|err| {
        if err.kind() == ErrorKind::NotFound {
            AdapterError::NotFound(format!("project manifest not found at {}", path.display()))
        } else {
            AdapterError::Io(err)
        }
    })?;
    if meta.file_type().is_symlink() {
        return Err(AdapterError::PolicyRefusal(format!(
            "refusing symlinked manifest: {}",
            path.display()
        )));
    }
    if !meta.is_file() {
        return Err(AdapterError::NotFound(format!(
            "project manifest is not a file: {}",
            path.display()
        )));
    }
    if meta.len() > MAX_MANIFEST_BYTES {
        return Err(AdapterError::PolicyRefusal(format!(
            "manifest exceeds {} bytes: {}",
            MAX_MANIFEST_BYTES,
            path.display()
        )));
    }
    let content = fs::read_to_string(&path)?;
    Manifest::from_toml_str(&content).map_err(AdapterError::Domain)
}

/// Resolve canonical physical project root from `start` without executing repository automation.
pub fn find_project_root(start: &Path) -> AdapterResult<PathBuf> {
    let runner = StdProcessRunner;
    find_project_root_with_runner(start, &runner)
}

/// Resolve canonical physical project root using an explicit `ProcessRunner` for Git metadata.
pub fn find_project_root_with_runner(
    start: &Path,
    runner: &dyn ProcessRunner,
) -> AdapterResult<PathBuf> {
    let (root, _, _) = resolve_root_internal(start, runner)?;
    Ok(root)
}

/// Resolve full passive project context: canonical root, worktree, manifest, markers, and tasks.
pub fn resolve_project(start: &Path) -> AdapterResult<ProjectResolution> {
    let runner = StdProcessRunner;
    resolve_project_with_runner(start, &runner)
}

/// Resolve full passive project context with an explicit `ProcessRunner`.
pub fn resolve_project_with_runner(
    start: &Path,
    runner: &dyn ProcessRunner,
) -> AdapterResult<ProjectResolution> {
    let (root, start_dir, worktree, fs_git_found) = resolve_root_and_worktree(start, runner)?;
    let is_git = worktree.is_some() || fs_git_found;

    let worktree = if let Some(wt) = worktree {
        Some(wt)
    } else if fs_git_found {
        CliGitAdapter::new(runner)
            .resolve_worktree(&root)
            .ok()
            .and_then(|mut wt| {
                let canon_top = fs::canonicalize(&wt.top_level).ok()?;
                wt.top_level = canon_top;
                Some(wt)
            })
    } else {
        None
    };

    let manifest_candidate = root.join(".aikya.toml");
    let manifest_path = manifest_candidate.is_file().then_some(manifest_candidate);
    let db_candidate = root.join(".aikya.db");
    let db_path = fs::symlink_metadata(&db_candidate)
        .is_ok()
        .then_some(db_candidate);

    let (manifest, manifest_error) = if manifest_path.is_some() {
        match load_manifest(&root) {
            Ok(m) => (Some(m), None),
            Err(e) => (None, Some(e.to_string())),
        }
    } else {
        (None, None)
    };

    let root_markers = detect_markers(&root);
    let manifest_root = if !root_markers.is_empty() {
        root.clone()
    } else {
        nearest_marker_dir(&start_dir, &root).unwrap_or_else(|| root.clone())
    };

    let markers = if manifest_root == root {
        root_markers
    } else {
        detect_markers(&manifest_root)
    };
    let toolchains = detect_toolchains(&manifest_root);
    let availability = detect_toolchain_availability(&manifest_root);
    let tasks = discover_all_tasks(&manifest_root)?;

    let mut untrusted_set = BTreeSet::new();
    for entry in detect_untrusted_files(&root) {
        untrusted_set.insert(entry);
    }
    if manifest_root != root {
        for entry in detect_untrusted_files(&manifest_root) {
            untrusted_set.insert(entry);
        }
    }

    Ok(ProjectResolution {
        input_path: start_dir,
        root,
        manifest_root,
        manifest_path,
        db_path,
        manifest,
        manifest_error,
        worktree,
        is_git,
        toolchains,
        availability,
        markers,
        tasks,
        untrusted_files: untrusted_set.into_iter().collect(),
    })
}

/// Detect all language manifest markers inside `dir` in deterministic toolchain order.
pub fn detect_markers(dir: &Path) -> Vec<MarkerMatch> {
    let mut matches = Vec::new();
    for adapter in all_toolchain_adapters() {
        for marker in adapter.markers() {
            let path = dir.join(marker);
            if path.is_file() {
                matches.push(MarkerMatch {
                    toolchain: adapter.kind(),
                    marker: (*marker).to_string(),
                    path,
                });
            }
        }
    }
    matches
}

/// Passively list untrusted automation files present under `dir` without reading or executing them.
pub fn detect_untrusted_files(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for rel in UNTRUSTED_FILE_CANDIDATES {
        let candidate = dir.join(rel);
        if fs::symlink_metadata(&candidate).is_ok() {
            found.push((*rel).to_string());
        }
    }
    found
}

fn resolve_root_internal(
    start: &Path,
    runner: &dyn ProcessRunner,
) -> AdapterResult<(PathBuf, PathBuf, Option<WorktreeInfo>)> {
    let (root, start_dir, worktree, _) = resolve_root_and_worktree(start, runner)?;
    Ok((root, start_dir, worktree))
}

fn resolve_root_and_worktree(
    start: &Path,
    runner: &dyn ProcessRunner,
) -> AdapterResult<(PathBuf, PathBuf, Option<WorktreeInfo>, bool)> {
    let canon_input = canonicalize_physical(start)?;
    let start_dir = if canon_input.is_file() {
        canon_input
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or(canon_input)
    } else {
        canon_input
    };

    let boundaries = ancestor_boundaries();
    let ancestors = bounded_ancestors(&start_dir, &boundaries);

    // 1. Nearest AIKYA manifest or database marker wins.
    let aikya_root = ancestors
        .iter()
        .find(|dir| has_aikya_marker(dir))
        .cloned()
        .or_else(|| has_aikya_marker(&start_dir).then(|| start_dir.clone()));

    // 2. Git worktree root within forbidden ancestor boundaries (`$HOME`, `/tmp`, `/`).
    // If an AIKYA marker was already found, skip spawning `git` unless worktree metadata is needed.
    let fs_git_root = ancestors.iter().find(|dir| dir.join(".git").exists()).cloned();
    if let Some(root) = aikya_root {
        return Ok((root, start_dir, None, fs_git_root.is_some()));
    }
    let worktree = if fs_git_root.is_some() {
        CliGitAdapter::new(runner)
            .resolve_worktree(&start_dir)
            .ok()
            .and_then(|mut wt| {
                let canon_top = fs::canonicalize(&wt.top_level).ok()?;
                if is_boundary(&canon_top, &boundaries) || !start_dir.starts_with(&canon_top) {
                    return None;
                }
                wt.top_level = canon_top;
                Some(wt)
            })
    } else {
        None
    };
    let git_root = worktree
        .as_ref()
        .map(|w| w.top_level.clone())
        .or_else(|| fs_git_root.clone());

    if let Some(root) = git_root {
        return Ok((root, start_dir, worktree, true));
    }

    // 3. Language manifest root when outside AIKYA and Git repositories.
    if let Some(manifest_root) = resolve_non_git_manifest_root(&ancestors) {
        return Ok((manifest_root, start_dir, None, false));
    }

    Ok((start_dir.clone(), start_dir, None, false))
}

fn has_aikya_marker(dir: &Path) -> bool {
    dir.join(".aikya.toml").is_file() || fs::symlink_metadata(dir.join(".aikya.db")).is_ok()
}

fn ancestor_boundaries() -> Vec<PathBuf> {
    let mut bounds = vec![PathBuf::from("/")];
    let tmp = PathBuf::from("/tmp");
    bounds.push(fs::canonicalize(&tmp).unwrap_or(tmp));
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(home);
        bounds.push(fs::canonicalize(&p).unwrap_or(p));
    }
    if let Some(tmpdir) = std::env::var_os("TMPDIR").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(tmpdir);
        bounds.push(fs::canonicalize(&p).unwrap_or(p));
    }
    bounds
}

fn is_boundary(path: &Path, boundaries: &[PathBuf]) -> bool {
    boundaries.iter().any(|b| b == path)
}

fn bounded_ancestors(start_dir: &Path, boundaries: &[PathBuf]) -> Vec<PathBuf> {
    let mut list = Vec::new();
    let mut cur = Some(start_dir);
    while let Some(dir) = cur {
        if is_boundary(dir, boundaries) {
            break;
        }
        list.push(dir.to_path_buf());
        cur = dir.parent();
    }
    list
}

fn nearest_marker_dir(start_dir: &Path, root: &Path) -> Option<PathBuf> {
    let mut cur = Some(start_dir);
    while let Some(dir) = cur {
        if has_any_toolchain_marker(dir) {
            return Some(dir.to_path_buf());
        }
        if dir == root {
            break;
        }
        cur = dir.parent();
    }
    None
}

fn resolve_non_git_manifest_root(ancestors: &[PathBuf]) -> Option<PathBuf> {
    let nearest = ancestors.iter().find(|dir| has_any_toolchain_marker(dir))?.clone();

    // Check for parent workspace manifests (`go.work` or Cargo `[workspace]`).
    if nearest.join("go.mod").is_file() {
        if let Some(go_work_dir) = ancestors.iter().rev().find(|d| d.join("go.work").is_file()) {
            return Some(go_work_dir.clone());
        }
    }
    if nearest.join("Cargo.toml").is_file() {
        for dir in ancestors.iter().rev() {
            let cargo_toml = dir.join("Cargo.toml");
            if cargo_toml.is_file() {
                if let Ok(text) = fs::read_to_string(&cargo_toml) {
                    if text.contains("[workspace]") {
                        return Some(dir.clone());
                    }
                }
            }
        }
    }
    Some(nearest)
}

fn has_any_toolchain_marker(dir: &Path) -> bool {
    all_toolchain_adapters().iter().any(|a| a.detect(dir))
}
