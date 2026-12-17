use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{AdapterError, AdapterResult};
use crate::process::{ProcessRunner, ProcessSpec};

pub const MAX_XDG_RUNTIME_BYTES: usize = 55;
pub const MAX_SUN_PATH_BYTES: usize = 100;

/// Private mode-0700 runtime root preserving `sun_path <= 100` bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeRoot {
    pub path: PathBuf,
}

impl RuntimeRoot {
    /// Resolve runtime root from `XDG_RUNTIME_DIR` (if <= 55 bytes) or `/tmp/ak-<uid>/ak`.
    pub fn resolve(uid: u32, xdg_runtime_dir: Option<&Path>, tmp_dir: Option<&Path>) -> Self {
        if let Some(xdg) = xdg_runtime_dir {
            let s = xdg.to_string_lossy();
            if !s.is_empty() && s.len() <= MAX_XDG_RUNTIME_BYTES {
                return Self {
                    path: xdg.join("ak"),
                };
            }
        }
        let base_tmp = tmp_dir
            .filter(|p| p.to_string_lossy().len() <= MAX_XDG_RUNTIME_BYTES)
            .unwrap_or_else(|| Path::new("/tmp"));
        Self {
            path: base_tmp.join(format!("ak-{uid}")).join("ak"),
        }
    }

    pub fn validate_socket_path(&self, socket_path: &Path) -> AdapterResult<()> {
        let len = socket_path.to_string_lossy().len();
        if len > MAX_SUN_PATH_BYTES {
            return Err(AdapterError::PolicyRefusal(format!(
                "socket path exceeds {MAX_SUN_PATH_BYTES} bytes ({len})"
            )));
        }
        Ok(())
    }
}

/// Persisted Managed Editor metadata record matching `docs/contracts.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedEditorMeta {
    pub version: u32,
    pub server_socket: String,
    pub server_pid: u32,
    pub session_id: String,
    pub session_name: String,
    pub pane_id: String,
    pub window_id: String,
    pub socket: PathBuf,
    pub pid: u32,
    pub cwd: PathBuf,
    pub created: i64,
}

/// Request to route files to a verified Managed Editor or local Neovim fallback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorOpenRequest {
    pub files: Vec<PathBuf>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub create_if_missing: bool,
    pub origin_pane: Option<String>,
    pub session_name: Option<String>,
}

/// Result of routing a file open request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorRouteResult {
    pub mode: String,
    pub socket: Option<PathBuf>,
    pub files_opened: usize,
}

/// Managed Neovim RPC and process verification adapter.
pub trait NeovimAdapter: Send + Sync {
    fn probe_pid(&self, socket: &Path, timeout: Duration) -> AdapterResult<u32>;
    fn open_files(&self, meta: Option<&ManagedEditorMeta>, req: &EditorOpenRequest) -> AdapterResult<EditorRouteResult>;
}

/// CLI/RPC-backed Neovim adapter using headless probe-pid and `--` argv boundary.
pub struct CliNeovimAdapter<'a> {
    runner: &'a dyn ProcessRunner,
}

impl<'a> CliNeovimAdapter<'a> {
    pub fn new(runner: &'a dyn ProcessRunner) -> Self {
        Self { runner }
    }
}

impl NeovimAdapter for CliNeovimAdapter<'_> {
    fn probe_pid(&self, socket: &Path, timeout: Duration) -> AdapterResult<u32> {
        let sock_str = socket.to_string_lossy().into_owned();
        let lua_expr = "local c = vim.fn.sockconnect('pipe', _A[1], { rpc = true }); if c <= 0 then os.exit(1) end; local p = vim.rpcrequest(c, 'nvim_exec_lua', 'return vim.fn.getpid()', {}); vim.fn.chanclose(c); print(p)";
        let spec = ProcessSpec::new("nvim")
            .args(["--headless", "-u", "NONE", "-i", "NONE", "-c"])
            .arg(format!("lua local _A={{...}}; {lua_expr}"))
            .arg("--")
            .arg(&sock_str)
            .timeout(Some(timeout));
        let out = self.runner.run(&spec)?;
        if !out.success() {
            return Err(AdapterError::CommandFailed {
                program: "nvim".to_string(),
                exit_code: out.exit_code,
                stderr: out.stderr_lossy(),
            });
        }
        out.stdout_lossy()
            .trim()
            .parse::<u32>()
            .map_err(|_| AdapterError::PolicyRefusal("invalid pid returned by nvim RPC probe".to_string()))
    }

    fn open_files(
        &self,
        meta: Option<&ManagedEditorMeta>,
        req: &EditorOpenRequest,
    ) -> AdapterResult<EditorRouteResult> {
        if let Some(m) = meta {
            if !m.socket.as_os_str().is_empty() {
                let mut spec = ProcessSpec::new("nvim")
                    .args(["--server", &m.socket.to_string_lossy(), "--remote-silent"]);
                for file in &req.files {
                    spec = spec.arg(file.as_os_str());
                }
                let out = self.runner.run(&spec)?;
                if !out.success() {
                    return Err(AdapterError::CommandFailed {
                        program: "nvim".to_string(),
                        exit_code: out.exit_code,
                        stderr: out.stderr_lossy(),
                    });
                }
                return Ok(EditorRouteResult {
                    mode: "managed_rpc".to_string(),
                    socket: Some(m.socket.clone()),
                    files_opened: req.files.len(),
                });
            }
        }

        if req.create_if_missing {
            return Err(AdapterError::NotFound(
                "no verified Managed Editor metadata available for --create".to_string(),
            ));
        }

        let mut spec = ProcessSpec::new("nvim").arg("--");
        for file in &req.files {
            spec = spec.arg(file.as_os_str());
        }
        let code = self.runner.run_interactive(&spec)?;
        if code != 0 {
            return Err(AdapterError::CommandFailed {
                program: "nvim".to_string(),
                exit_code: Some(code),
                stderr: String::new(),
            });
        }
        Ok(EditorRouteResult {
            mode: "local_fallback".to_string(),
            socket: None,
            files_opened: req.files.len(),
        })
    }
}
