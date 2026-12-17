use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::process::{ProcessRunner, ProcessSpec};

/// Availability and version provenance report for an external tool binary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCapability {
    pub name: String,
    pub role: String,
    pub available: bool,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub source: String,
}

/// Definition of a binary probe.
#[derive(Debug, Clone, Copy)]
pub struct ProbeSpec {
    pub binary: &'static str,
    pub role: &'static str,
    pub version_args: &'static [&'static str],
}

pub const DEFAULT_PROBES: &[ProbeSpec] = &[
    ProbeSpec { binary: "git", role: "core", version_args: &["--version"] },
    ProbeSpec { binary: "tmux", role: "core", version_args: &["-V"] },
    ProbeSpec { binary: "nvim", role: "core", version_args: &["--version"] },
    ProbeSpec { binary: "fish", role: "shell", version_args: &["--version"] },
    ProbeSpec { binary: "tv", role: "discovery", version_args: &["--version"] },
    ProbeSpec { binary: "fzf", role: "discovery", version_args: &["--version"] },
    ProbeSpec { binary: "fd", role: "discovery", version_args: &["--version"] },
    ProbeSpec { binary: "zoxide", role: "discovery", version_args: &["--version"] },
    ProbeSpec { binary: "cargo", role: "toolchain:rust", version_args: &["--version"] },
    ProbeSpec { binary: "zig", role: "toolchain:zig", version_args: &["version"] },
    ProbeSpec { binary: "go", role: "toolchain:go", version_args: &["version"] },
    ProbeSpec { binary: "xmake", role: "toolchain:cpp", version_args: &["--version"] },
    ProbeSpec { binary: "uv", role: "toolchain:python", version_args: &["--version"] },
    ProbeSpec { binary: "kubectl", role: "platform", version_args: &["version", "--client=true"] },
    ProbeSpec { binary: "oc", role: "platform", version_args: &["version", "--client"] },
    ProbeSpec { binary: "podman", role: "platform", version_args: &["--version"] },
    ProbeSpec { binary: "terraform", role: "platform", version_args: &["version"] },
    ProbeSpec { binary: "glow", role: "notes", version_args: &["--version"] },
    ProbeSpec { binary: "bat", role: "preview", version_args: &["--version"] },
    ProbeSpec { binary: "delta", role: "git", version_args: &["--version"] },
    ProbeSpec { binary: "spf", role: "files", version_args: &["--version"] },
];

/// Bounded capability detector probing PATH origins and version flags safely.
pub struct CapabilityDetector<'a> {
    runner: &'a dyn ProcessRunner,
}

impl<'a> CapabilityDetector<'a> {
    pub fn new(runner: &'a dyn ProcessRunner) -> Self {
        Self { runner }
    }

    pub fn probe_all(&self) -> Vec<ToolCapability> {
        DEFAULT_PROBES
            .iter()
            .map(|spec| self.probe_one(spec))
            .collect()
    }

    pub fn probe_one(&self, spec: &ProbeSpec) -> ToolCapability {
        let resolved = find_in_path(spec.binary);
        let Some(path) = resolved else {
            return ToolCapability {
                name: spec.binary.to_string(),
                role: spec.role.to_string(),
                available: false,
                path: None,
                version: None,
                source: "absent".to_string(),
            };
        };

        let proc_spec = ProcessSpec::new(path.as_os_str())
            .args(spec.version_args.iter().copied())
            .timeout(Some(Duration::from_millis(1500)));
        let version = match self.runner.run(&proc_spec) {
            Ok(out) if out.success() => {
                let text = out.stdout_lossy();
                let first_line = text
                    .lines()
                    .find(|l| !l.trim().is_empty())
                    .map(|l| l.trim().to_string());
                first_line
            }
            _ => None,
        };

        ToolCapability {
            name: spec.binary.to_string(),
            role: spec.role.to_string(),
            available: true,
            path: Some(path),
            version,
            source: "PATH".to_string(),
        }
    }
}

/// Find an executable file in `PATH` without spawning a shell.
pub fn find_in_path(binary: &str) -> Option<PathBuf> {
    if binary.contains('/') || binary.contains('\0') {
        let p = Path::new(binary);
        return is_executable_file(p).then(|| p.to_path_buf());
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}
