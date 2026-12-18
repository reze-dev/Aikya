//! Host capability, socket, and deployment diagnostics (Lane 3).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::capability::{find_in_path, CapabilityDetector, ProbeSpec, ToolCapability};
use crate::nvim::{CliNeovimAdapter, ManagedEditorInstance, RuntimeRoot, MAX_SUN_PATH_BYTES};
use crate::process::ProcessRunner;

const EXTRA_DOCTOR_PROBES: &[ProbeSpec] = &[ProbeSpec {
    binary: "gh",
    role: "platform",
    version_args: &["--version"],
}];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolTier {
    Core,
    Optional,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolHealthStatus {
    Present,
    DegradedOptionalMissing,
    MissingCore,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorToolReport {
    pub name: String,
    pub role: String,
    pub tier: ToolTier,
    pub status: ToolHealthStatus,
    pub available: bool,
    pub path: Option<PathBuf>,
    pub resolved_path: Option<PathBuf>,
    pub version: Option<String>,
    pub origin: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentMode {
    Nix,
    BinSync,
    Hybrid,
    Standalone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeploymentReport {
    pub mode: DeploymentMode,
    pub current_exe: Option<PathBuf>,
    pub nix_store_binary: bool,
    pub nix_managed_configs: Vec<PathBuf>,
    pub sync_backup_count: usize,
    pub sync_managed_configs: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeHealthReport {
    pub path: PathBuf,
    pub exists: bool,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub owner_matches: bool,
    pub mode_octal: Option<String>,
    pub sun_path_sample_bytes: usize,
    pub sun_path_within_limit: bool,
    pub active_editors: Vec<ManagedEditorInstance>,
    pub stale_editors: Vec<ManagedEditorInstance>,
}

/// Probe host capabilities (core + optional including `gh`) with origin classification without mutating state.
pub fn collect_capabilities(runner: &dyn ProcessRunner) -> Vec<ToolCapability> {
    let detector = CapabilityDetector::new(runner);
    let mut caps = detector.probe_all();
    for spec in EXTRA_DOCTOR_PROBES {
        caps.push(detector.probe_one(spec));
    }
    for cap in &mut caps {
        if let Some(ref p) = cap.path {
            cap.source = classify_binary_origin(p);
        }
    }
    caps
}

/// Probe all tools and classify core vs optional degraded tools cleanly.
pub fn collect_tool_reports(runner: &dyn ProcessRunner) -> Vec<DoctorToolReport> {
    collect_capabilities(runner)
        .into_iter()
        .map(|cap| {
            let tier = if cap.role == "core" {
                ToolTier::Core
            } else {
                ToolTier::Optional
            };
            let status = if cap.available {
                ToolHealthStatus::Present
            } else if tier == ToolTier::Core {
                ToolHealthStatus::MissingCore
            } else {
                ToolHealthStatus::DegradedOptionalMissing
            };
            let resolved_path = cap.path.as_deref().and_then(|p| fs::canonicalize(p).ok());
            DoctorToolReport {
                name: cap.name,
                role: cap.role,
                tier,
                status,
                available: cap.available,
                path: cap.path,
                resolved_path,
                version: cap.version,
                origin: cap.source,
            }
        })
        .collect()
}

/// Classify binary origin (`nix-store`, `nix-profile`, or `PATH`) without modifying files.
pub fn classify_binary_origin(path: &Path) -> String {
    if let Ok(canon) = fs::canonicalize(path) {
        if canon.starts_with("/nix/store") {
            return "nix-store".to_string();
        }
    }
    let path_str = path.to_string_lossy();
    if path_str.starts_with("/etc/profiles") || path_str.contains("/.nix-profile/") {
        return "nix-profile".to_string();
    }
    if path.starts_with("/nix/store") {
        return "nix-store".to_string();
    }
    "PATH".to_string()
}

/// Inspect `RuntimeRoot` and Managed Editor sockets read-only without creating directories.
pub fn inspect_runtime_health(
    runner: &dyn ProcessRunner,
    uid: u32,
    xdg_runtime_dir: Option<&Path>,
    tmp_dir: Option<&Path>,
) -> RuntimeHealthReport {
    let root = RuntimeRoot::resolve_live(uid, xdg_runtime_dir, tmp_dir);
    let sample_sock = root
        .path
        .join("ed")
        .join("00000000")
        .join("nvim-managed-00000000.sock");
    let sun_path_sample_bytes = path_byte_len(&sample_sock);
    let sun_path_within_limit = sun_path_sample_bytes <= MAX_SUN_PATH_BYTES;

    let (exists, is_dir, is_symlink, owner_matches, mode_octal) =
        match fs::symlink_metadata(&root.path) {
            Ok(meta) => {
                let is_symlink = meta.file_type().is_symlink();
                let is_dir = meta.is_dir();
                #[cfg(unix)]
                let (owner_matches, mode_octal) = {
                    use std::os::unix::fs::{MetadataExt, PermissionsExt};
                    (
                        meta.uid() == uid,
                        Some(format!("{:04o}", meta.permissions().mode() & 0o777)),
                    )
                };
                #[cfg(not(unix))]
                let (owner_matches, mode_octal) = (true, None);
                (true, is_dir, is_symlink, owner_matches, mode_octal)
            }
            Err(_) => (false, false, false, true, None),
        };

    let (active_editors, stale_editors) = if exists && is_dir && !is_symlink && owner_matches {
        let nvim = CliNeovimAdapter::new(runner);
        let all = nvim.list_instances(&root, uid);
        let mut active = Vec::new();
        let mut stale = Vec::new();
        for inst in all {
            if inst.verified {
                active.push(inst);
            } else {
                stale.push(inst);
            }
        }
        (active, stale)
    } else {
        (Vec::new(), Vec::new())
    };

    RuntimeHealthReport {
        path: root.path,
        exists,
        is_dir,
        is_symlink,
        owner_matches,
        mode_octal,
        sun_path_sample_bytes,
        sun_path_within_limit,
        active_editors,
        stale_editors,
    }
}

/// Detect active deployment mode (Nix Home Manager/NixOS vs `bin/sync`) strictly read-only.
pub fn detect_deployment_mode(
    home: Option<&Path>,
    xdg_config_home: Option<&Path>,
    xdg_state_home: Option<&Path>,
) -> DeploymentReport {
    let current_exe = std::env::current_exe().ok();
    let nix_store_binary = current_exe
        .as_deref()
        .and_then(|p| fs::canonicalize(p).ok())
        .is_some_and(|p| p.starts_with("/nix/store"))
        || find_in_path("aikya")
            .and_then(|p| fs::canonicalize(p).ok())
            .is_some_and(|p| p.starts_with("/nix/store"));

    let cfg_root = xdg_config_home
        .map(Path::to_path_buf)
        .or_else(|| home.map(|h| h.join(".config")));
    let state_root = xdg_state_home
        .map(Path::to_path_buf)
        .or_else(|| home.map(|h| h.join(".local/state")));

    let mut nix_managed_configs = Vec::new();
    let mut sync_managed_configs = Vec::new();
    if let Some(ref cfg) = cfg_root {
        let managed_candidates = [
            cfg.join("tmux/tmux.conf"),
            cfg.join("nvim/init.lua"),
            cfg.join("fish/config.fish"),
            cfg.join("television/config.toml"),
        ];
        for cand in managed_candidates {
            if let Ok(meta) = fs::symlink_metadata(&cand) {
                if meta.file_type().is_symlink() {
                    if let Ok(target) = fs::read_link(&cand) {
                        let resolved = fs::canonicalize(&cand).unwrap_or(target);
                        if resolved.starts_with("/nix/store") {
                            nix_managed_configs.push(cand);
                        }
                    }
                } else if meta.is_file() {
                    sync_managed_configs.push(cand);
                }
            }
        }
    }

    let mut sync_backup_count = 0usize;
    if let Some(ref state) = state_root {
        let backups_dir = state.join("aikya/backups");
        if let Ok(entries) = fs::read_dir(&backups_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.join("manifest.json").is_file() {
                    sync_backup_count += 1;
                }
            }
        }
    }

    let has_nix = nix_store_binary || !nix_managed_configs.is_empty();
    let has_sync = sync_backup_count > 0
        || (!sync_managed_configs.is_empty() && nix_managed_configs.is_empty());

    let mode = match (has_nix, has_sync) {
        (true, true) => DeploymentMode::Hybrid,
        (true, false) => DeploymentMode::Nix,
        (false, true) => DeploymentMode::BinSync,
        (false, false) => DeploymentMode::Standalone,
    };

    DeploymentReport {
        mode,
        current_exe,
        nix_store_binary,
        nix_managed_configs,
        sync_backup_count,
        sync_managed_configs,
    }
}

fn path_byte_len(path: &Path) -> usize {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().len()
    }
    #[cfg(not(unix))]
    {
        path.to_string_lossy().len()
    }
}
