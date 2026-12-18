use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{AdapterError, AdapterResult};
use crate::process::{ProcessRunner, ProcessSpec};
use crate::tmux::{CliTmuxAdapter, TmuxAdapter};

pub const MAX_XDG_RUNTIME_BYTES: usize = 55;
pub const MAX_SUN_PATH_BYTES: usize = 100;
const EDITOR_LOCK_TIMEOUT: Duration = Duration::from_secs(15);
const EDITOR_PROBE_TIMEOUT: Duration = Duration::from_secs(3);
const EDITOR_READY_POLLS: usize = 120;
const EDITOR_READY_STEP: Duration = Duration::from_millis(50);

static SOCKET_COUNTER: AtomicU64 = AtomicU64::new(0);

const PROBE_PID_LUA: &str = r#"
local sock = arg[1]
if not sock or sock == "" or #arg > 1 then
  io.stderr:write("editor-pid: expected exactly one socket path\n")
  os.exit(2)
end
local ok, chan = pcall(vim.fn.sockconnect, "pipe", sock, { rpc = true })
if not ok or type(chan) ~= "number" or chan <= 0 then
  io.stderr:write("editor-pid: cannot connect to " .. sock .. "\n")
  os.exit(1)
end
local rok, pid = pcall(vim.rpcrequest, chan, "nvim_exec_lua", "return vim.fn.getpid()", {})
pcall(vim.fn.chanclose, chan)
if not rok or type(pid) ~= "number" or pid <= 0 or pid ~= math.floor(pid) then
  io.stderr:write("editor-pid: invalid pid rpc response\n")
  os.exit(1)
end
io.stdout:write(string.format("%d\n", pid))
io.stdout:flush()
os.exit(0)
"#;

const OPEN_RPC_LUA: &str = r#"
local sock = arg[1]
local line = tonumber(arg[2]) or 0
local col = tonumber(arg[3]) or 0
if not sock or sock == "" then
  io.stderr:write("editor-rpc: missing socket path\n")
  os.exit(2)
end
local paths = {}
for i = 4, #arg do
  paths[#paths + 1] = arg[i]
end
if #paths == 0 then
  os.exit(0)
end
local ok, chan = pcall(vim.fn.sockconnect, "pipe", sock, { rpc = true })
if not ok or type(chan) ~= "number" or chan <= 0 then
  io.stderr:write("editor-rpc: cannot connect to " .. sock .. "\n")
  os.exit(1)
end
local remote = [[
local paths, line, col = ...
local count = 0
local first = nil
for _, p in ipairs(paths) do
  local b = vim.fn.bufadd(p)
  pcall(vim.fn.bufload, b)
  if first == nil then first = b end
  count = count + 1
end
if first ~= nil then
  local cur = vim.api.nvim_get_current_buf()
  local modified = vim.api.nvim_get_option_value("modified", { buf = cur })
  if cur == first or not modified then
    if cur ~= first then
      pcall(vim.api.nvim_set_current_buf, first)
    end
    if (line > 0 or col > 0) and #paths == 1 then
      local line_count = vim.api.nvim_buf_line_count(first)
      local target_line = line > 0 and math.min(line, math.max(1, line_count)) or 1
      local text = vim.api.nvim_buf_get_lines(first, target_line - 1, target_line, false)[1] or ""
      local target_col = col > 0 and math.min(#text, col - 1) or 0
      pcall(vim.api.nvim_win_set_cursor, 0, { target_line, target_col })
    end
  end
end
return count
]]
local rok, res = pcall(vim.rpcrequest, chan, "nvim_exec_lua", remote, { paths, line, col })
pcall(vim.fn.chanclose, chan)
if not rok then
  io.stderr:write("editor-rpc: rpc failed: " .. tostring(res) .. "\n")
  os.exit(1)
end
os.exit(0)
"#;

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

    /// Resolve runtime root checking live directory, non-symlink, and owner constraints (`contracts.md` §1.2).
    pub fn resolve_live(uid: u32, xdg_runtime_dir: Option<&Path>, tmp_dir: Option<&Path>) -> Self {
        if let Some(xdg) = xdg_runtime_dir {
            if is_valid_runtime_parent(xdg, uid) && os_path_byte_len(xdg) <= MAX_XDG_RUNTIME_BYTES
            {
                return Self {
                    path: xdg.join("ak"),
                };
            }
        }
        let base_tmp = tmp_dir
            .filter(|p| {
                os_path_byte_len(p) <= MAX_XDG_RUNTIME_BYTES && is_valid_runtime_parent(p, uid)
            })
            .unwrap_or_else(|| Path::new("/tmp"));
        Self {
            path: base_tmp.join(format!("ak-{uid}")).join("ak"),
        }
    }

    pub fn validate_socket_path(&self, socket_path: &Path) -> AdapterResult<()> {
        let len = os_path_byte_len(socket_path);
        if len > MAX_SUN_PATH_BYTES {
            return Err(AdapterError::PolicyRefusal(format!(
                "socket path exceeds {MAX_SUN_PATH_BYTES} bytes ({len})"
            )));
        }
        Ok(())
    }

    /// Compute the deterministic per-session directory `$root/ed/<key8>` using SHA-256.
    pub fn session_dir(&self, server_socket: &str, server_pid: u32, session_id: &str) -> PathBuf {
        let key_input = format!("{server_pid}|{server_socket}|{session_id}");
        let digest = sha256_hex(key_input.as_bytes());
        self.path.join("ed").join(&digest[..8])
    }

    /// Ensure mode-0700 non-symlink owned runtime directories exist up to `$root/ed`.
    pub fn ensure_dir(&self, uid: u32) -> AdapterResult<()> {
        if let Some(parent) = self.path.parent() {
            let is_ak_uid = parent
                .file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|n| n == format!("ak-{uid}"));
            if is_ak_uid {
                ensure_private_dir(parent, uid)?;
            } else {
                verify_existing_dir_safe(parent, uid, false)?;
            }
        }
        ensure_private_dir(&self.path, uid)?;
        ensure_private_dir(&self.path.join("ed"), uid)?;
        Ok(())
    }

    /// Ensure `$root/ed/<key8>` exists with mode `0700`, non-symlink, owned by `uid`.
    pub fn ensure_session_dir(
        &self,
        uid: u32,
        server_socket: &str,
        server_pid: u32,
        session_id: &str,
    ) -> AdapterResult<PathBuf> {
        self.ensure_dir(uid)?;
        let dir = self.session_dir(server_socket, server_pid, session_id);
        ensure_private_dir(&dir, uid)?;
        Ok(dir)
    }

    /// Allocate a fresh never-reused `$session_dir/nvim-managed-<id8>.sock` within `sun_path <= 100`.
    pub fn unique_socket_path(&self, session_dir: &Path) -> AdapterResult<PathBuf> {
        for _ in 0..16 {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let seq = SOCKET_COUNTER.fetch_add(1, Ordering::Relaxed);
            let seed = format!("{nanos}-{}-{seq}", std::process::id());
            let id8 = &sha256_hex(seed.as_bytes())[..8];
            let sock = session_dir.join(format!("nvim-managed-{id8}.sock"));
            self.validate_socket_path(&sock)?;
            if fs::symlink_metadata(&sock).is_err() {
                return Ok(sock);
            }
        }
        Err(AdapterError::PolicyRefusal(
            "unable to allocate unique Managed Editor socket path".to_string(),
        ))
    }

    /// Acquire exclusive `flock` (`15s` timeout) on `$session_dir/lock`.
    pub fn lock_session(&self, session_dir: &Path, uid: u32) -> AdapterResult<SessionLockGuard> {
        verify_existing_dir_safe(session_dir, uid, true)?;
        let lock_path = session_dir.join("lock");
        let pre_meta = match fs::symlink_metadata(&lock_path) {
            Ok(m) => {
                if m.file_type().is_symlink() || !m.is_file() {
                    return Err(AdapterError::PolicyRefusal(format!(
                        "unsafe lock path `{}`",
                        lock_path.display()
                    )));
                }
                if meta_uid(&m) != uid {
                    return Err(AdapterError::PolicyRefusal(format!(
                        "lock file `{}` is not owned by uid {uid}",
                        lock_path.display()
                    )));
                }
                Some(m)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(AdapterError::Io(e)),
        };

        let mut opts = OpenOptions::new();
        opts.create(true).truncate(false).read(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let file = opts.open(&lock_path)?;
        let opened_meta = file.metadata()?;
        if !opened_meta.is_file() || meta_uid(&opened_meta) != uid {
            return Err(AdapterError::PolicyRefusal(format!(
                "unsafe opened lock file `{}`",
                lock_path.display()
            )));
        }
        if let Some(prev) = pre_meta {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if prev.dev() != opened_meta.dev() || prev.ino() != opened_meta.ino() {
                    return Err(AdapterError::PolicyRefusal(format!(
                        "lock file `{}` changed during open",
                        lock_path.display()
                    )));
                }
            }
            let _ = prev;
        }

        let started = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(SessionLockGuard { file }),
                Err(std::fs::TryLockError::WouldBlock) => {
                    if started.elapsed() >= EDITOR_LOCK_TIMEOUT {
                        return Err(AdapterError::Timeout {
                            program: "flock".to_string(),
                            timeout_ms: EDITOR_LOCK_TIMEOUT.as_millis() as u64,
                        });
                    }
                    thread::sleep(Duration::from_millis(15));
                }
                Err(std::fs::TryLockError::Error(err)) => return Err(AdapterError::Io(err)),
            }
        }
    }
}

/// RAII exclusive `flock` guard for Managed Editor session serialization.
pub struct SessionLockGuard {
    file: File,
}

impl Drop for SessionLockGuard {
    fn drop(&mut self) {
        let _ = self.file.unlock();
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

impl ManagedEditorMeta {
    /// Parse `key=value` metadata strictly without executing shell content.
    pub fn parse_key_value(raw: &str) -> AdapterResult<Self> {
        let mut version: Option<u32> = None;
        let mut server_socket: Option<String> = None;
        let mut server_pid: Option<u32> = None;
        let mut session_id: Option<String> = None;
        let mut session_name: Option<String> = None;
        let mut pane_id: Option<String> = None;
        let mut window_id: Option<String> = None;
        let mut socket: Option<PathBuf> = None;
        let mut pid: Option<u32> = None;
        let mut cwd: Option<PathBuf> = None;
        let mut created: Option<i64> = None;

        for line in raw.lines() {
            let trimmed = line.trim_end_matches('\r');
            if trimmed.is_empty() {
                continue;
            }
            let Some((k, v)) = trimmed.split_once('=') else {
                return Err(AdapterError::PolicyRefusal(
                    "corrupt Managed Editor metadata line".to_string(),
                ));
            };
            match k {
                "version" => {
                    version = Some(v.parse::<u32>().map_err(|_| {
                        AdapterError::PolicyRefusal("corrupt metadata version".to_string())
                    })?);
                }
                "server_socket" => server_socket = non_empty_string(v),
                "server_pid" => {
                    server_pid = Some(v.parse::<u32>().map_err(|_| {
                        AdapterError::PolicyRefusal("corrupt metadata server_pid".to_string())
                    })?);
                }
                "session_id" => session_id = non_empty_string(v),
                "session_name" => session_name = non_empty_string(v),
                "pane_id" => pane_id = non_empty_string(v),
                "window_id" => window_id = non_empty_string(v),
                "socket" => socket = non_empty_string(v).map(PathBuf::from),
                "pid" => {
                    pid = Some(v.parse::<u32>().map_err(|_| {
                        AdapterError::PolicyRefusal("corrupt metadata pid".to_string())
                    })?);
                }
                "cwd" => cwd = non_empty_string(v).map(PathBuf::from),
                "created" => {
                    created = Some(v.parse::<i64>().map_err(|_| {
                        AdapterError::PolicyRefusal("corrupt metadata created timestamp".to_string())
                    })?);
                }
                _ => {}
            }
        }

        let ver = version.ok_or_else(|| {
            AdapterError::PolicyRefusal("missing Managed Editor metadata version".to_string())
        })?;
        if ver != 1 {
            return Err(AdapterError::PolicyRefusal(format!(
                "unsupported Managed Editor metadata version {ver}"
            )));
        }

        let spid = server_pid.filter(|&p| p > 0).ok_or_else(|| {
            AdapterError::PolicyRefusal("missing or invalid metadata server_pid".to_string())
        })?;
        let mpid = pid.filter(|&p| p > 0).ok_or_else(|| {
            AdapterError::PolicyRefusal("missing or invalid metadata pid".to_string())
        })?;

        Ok(Self {
            version: ver,
            server_socket: server_socket.ok_or_else(|| {
                AdapterError::PolicyRefusal("missing metadata server_socket".to_string())
            })?,
            server_pid: spid,
            session_id: session_id.ok_or_else(|| {
                AdapterError::PolicyRefusal("missing metadata session_id".to_string())
            })?,
            session_name: session_name.unwrap_or_default(),
            pane_id: pane_id.ok_or_else(|| {
                AdapterError::PolicyRefusal("missing metadata pane_id".to_string())
            })?,
            window_id: window_id.ok_or_else(|| {
                AdapterError::PolicyRefusal("missing metadata window_id".to_string())
            })?,
            socket: socket.ok_or_else(|| {
                AdapterError::PolicyRefusal("missing metadata socket".to_string())
            })?,
            pid: mpid,
            cwd: cwd.unwrap_or_else(|| PathBuf::from(".")),
            created: created.unwrap_or(0),
        })
    }

    pub fn to_key_value(&self) -> String {
        format!(
            "version={}\nserver_socket={}\nserver_pid={}\nsession_id={}\nsession_name={}\npane_id={}\nwindow_id={}\nsocket={}\npid={}\ncwd={}\ncreated={}\n",
            self.version,
            self.server_socket,
            self.server_pid,
            self.session_id,
            self.session_name,
            self.pane_id,
            self.window_id,
            self.socket.to_string_lossy(),
            self.pid,
            self.cwd.to_string_lossy(),
            self.created
        )
    }

    /// Read `$session_dir/meta` safely without following symlinks or accepting foreign owners. Return `None` when absent.
    pub fn read_verified(meta_path: &Path, uid: u32) -> AdapterResult<Option<Self>> {
        let lstat = match fs::symlink_metadata(meta_path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(AdapterError::Io(e)),
        };
        if lstat.file_type().is_symlink() || !lstat.is_file() {
            return Err(AdapterError::PolicyRefusal(format!(
                "refusing non-regular or symlinked metadata file `{}`",
                meta_path.display()
            )));
        }
        if meta_uid(&lstat) != uid {
            return Err(AdapterError::PolicyRefusal(format!(
                "metadata file `{}` is not owned by uid {uid}",
                meta_path.display()
            )));
        }

        let file = File::open(meta_path)?;
        let fstat = file.metadata()?;
        if !fstat.is_file() {
            return Err(AdapterError::PolicyRefusal(format!(
                "metadata file `{}` changed type on open",
                meta_path.display()
            )));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if lstat.dev() != fstat.dev() || lstat.ino() != fstat.ino() {
                return Err(AdapterError::PolicyRefusal(format!(
                    "metadata file `{}` changed during open",
                    meta_path.display()
                )));
            }
        }
        let raw = std::io::read_to_string(file)?;
        Ok(Some(Self::parse_key_value(&raw)?))
    }

    /// Atomically write mode-0600 metadata to `meta_path`.
    pub fn write_atomic(&self, meta_path: &Path) -> AdapterResult<()> {
        let parent = meta_path.parent().ok_or_else(|| {
            AdapterError::InvalidArg("metadata path must have a parent directory".to_string())
        })?;
        let seq = SOCKET_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp_path = parent.join(format!("meta.tmp.{}.{seq}", std::process::id()));
        let mut opts = OpenOptions::new();
        opts.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp_path)?;
        file.write_all(self.to_key_value().as_bytes())?;
        file.sync_all()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600));
        }
        fs::rename(&tmp_path, meta_path)?;
        Ok(())
    }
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

/// Extended options for CLI managed routing (`focus`, `cwd`, `fallback`, `dry_run`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EditorManageOptions {
    pub focus: bool,
    pub cwd: Option<PathBuf>,
    pub allow_local_fallback: bool,
    pub dry_run: bool,
    pub uid: u32,
    pub xdg_runtime_dir: Option<PathBuf>,
    pub tmp_dir: Option<PathBuf>,
}

/// Result of routing a file open request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorRouteResult {
    pub mode: String,
    pub socket: Option<PathBuf>,
    pub files_opened: usize,
}

/// Verified or stale Managed Editor instance discovered in `RuntimeRoot`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedEditorInstance {
    pub session_dir: PathBuf,
    pub verified: bool,
    pub serving_pid: Option<u32>,
    pub meta: Option<ManagedEditorMeta>,
    pub reason: Option<String>,
}

/// Managed Neovim RPC and process verification adapter.
pub trait NeovimAdapter: Send + Sync {
    fn probe_pid(&self, socket: &Path, timeout: Duration) -> AdapterResult<u32>;
    fn open_files(
        &self,
        meta: Option<&ManagedEditorMeta>,
        req: &EditorOpenRequest,
    ) -> AdapterResult<EditorRouteResult>;
}

/// CLI/RPC-backed Neovim adapter using headless `nvim_exec_lua` RPC and 6-point verification.
pub struct CliNeovimAdapter<'a> {
    runner: &'a dyn ProcessRunner,
}

impl<'a> CliNeovimAdapter<'a> {
    pub fn new(runner: &'a dyn ProcessRunner) -> Self {
        Self { runner }
    }

    /// Normalize open request paths preserving spaces, quotes, Unicode, leading `-`, and trailing `\n`.
    pub fn validate_request(req: &EditorOpenRequest, allow_empty_files: bool) -> AdapterResult<()> {
        if let Some(line) = req.line {
            if line == 0 {
                return Err(AdapterError::InvalidArg(
                    "--line must be a 1-based positive integer".to_string(),
                ));
            }
        }
        if let Some(col) = req.column {
            if col == 0 {
                return Err(AdapterError::InvalidArg(
                    "--column must be a 1-based positive integer".to_string(),
                ));
            }
        }
        if (req.line.is_some() || req.column.is_some()) && req.files.len() != 1 {
            return Err(AdapterError::InvalidArg(
                "--line and --column require exactly one file".to_string(),
            ));
        }
        if req.files.is_empty() && !allow_empty_files {
            return Err(AdapterError::InvalidArg(
                "at least one file path is required unless --create or --focus is set"
                    .to_string(),
            ));
        }
        for file in &req.files {
            if has_nul_bytes(file.as_os_str()) {
                return Err(AdapterError::InvalidArg(
                    "file path must not contain NUL bytes".to_string(),
                ));
            }
        }
        Ok(())
    }

    /// Route files via `nvim_exec_lua` RPC or create/verify a Managed Editor in Tmux (`D-02`, `D-04`, `D-05`).
    pub fn open_managed(
        &self,
        tmux: &CliTmuxAdapter<'_>,
        req: &EditorOpenRequest,
        opts: &EditorManageOptions,
    ) -> AdapterResult<EditorRouteResult> {
        Self::validate_request(req, req.create_if_missing || opts.focus)?;
        let caller_cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let normalized_files: Vec<PathBuf> = req
            .files
            .iter()
            .map(|p| normalize_verbatim_path(&caller_cwd, p))
            .collect();
        let mut normalized_req = req.clone();
        normalized_req.files = normalized_files;

        let target = match resolve_tmux_target(tmux, req)? {
            Some(t) => t,
            None => {
                if req.create_if_missing {
                    return Err(AdapterError::InvalidArg(
                        "--create requires a tmux session target (--session-name, --pane, or $TMUX/$TMUX_PANE)"
                            .to_string(),
                    ));
                }
                if opts.dry_run {
                    return Ok(EditorRouteResult {
                        mode: if opts.allow_local_fallback {
                            "dry_run_local_fallback".to_string()
                        } else {
                            "dry_run_absent".to_string()
                        },
                        socket: None,
                        files_opened: normalized_req.files.len(),
                    });
                }
                if opts.allow_local_fallback {
                    return self.open_local_fallback(&normalized_req);
                }
                return Err(AdapterError::NotFound(
                    "Managed Editor is absent (no tmux session target); pass --create inside a session"
                        .to_string(),
                ));
            }
        };

        let server = tmux.server_identity(&target.session_id)?;
        let root = RuntimeRoot::resolve_live(
            opts.uid,
            opts.xdg_runtime_dir.as_deref(),
            opts.tmp_dir.as_deref(),
        );

        if opts.dry_run {
            let session_dir =
                root.session_dir(&server.socket_path, server.server_pid, &target.session_id);
            let meta_path = session_dir.join("meta");
            return match ManagedEditorMeta::read_verified(&meta_path, opts.uid) {
                Ok(Some(meta)) => {
                    match self.verify_metadata_6_points(
                        &meta,
                        &session_dir,
                        &server,
                        &target.session_id,
                        tmux,
                        opts.uid,
                    ) {
                        Ok(_) => Ok(EditorRouteResult {
                            mode: "dry_run_managed_rpc".to_string(),
                            socket: Some(meta.socket),
                            files_opened: normalized_req.files.len(),
                        }),
                        Err(_) if req.create_if_missing => Ok(EditorRouteResult {
                            mode: "dry_run_create".to_string(),
                            socket: Some(root.unique_socket_path(&session_dir)?),
                            files_opened: normalized_req.files.len(),
                        }),
                        Err(e) => Err(e),
                    }
                }
                Ok(None) if req.create_if_missing => Ok(EditorRouteResult {
                    mode: "dry_run_create".to_string(),
                    socket: Some(root.unique_socket_path(&session_dir)?),
                    files_opened: normalized_req.files.len(),
                }),
                Ok(None) => Ok(EditorRouteResult {
                    mode: if opts.allow_local_fallback {
                        "dry_run_local_fallback".to_string()
                    } else {
                        "dry_run_absent".to_string()
                    },
                    socket: None,
                    files_opened: normalized_req.files.len(),
                }),
                Err(e) => Err(e),
            };
        }

        let session_dir = root.ensure_session_dir(
            opts.uid,
            &server.socket_path,
            server.server_pid,
            &target.session_id,
        )?;
        let _lock = root.lock_session(&session_dir, opts.uid)?;
        let meta_path = session_dir.join("meta");

        let meta_res = ManagedEditorMeta::read_verified(&meta_path, opts.uid);
        let existing_problem: Option<AdapterError> = match meta_res {
            Ok(Some(meta)) => {
                match self.verify_metadata_6_points(
                    &meta,
                    &session_dir,
                    &server,
                    &target.session_id,
                    tmux,
                    opts.uid,
                ) {
                    Ok(_) => {
                        let res = if normalized_req.files.is_empty() {
                            EditorRouteResult {
                                mode: "managed_rpc".to_string(),
                                socket: Some(meta.socket.clone()),
                                files_opened: 0,
                            }
                        } else {
                            self.open_files(Some(&meta), &normalized_req)?
                        };
                        if opts.focus {
                            let _ = tmux.select_window(&meta.window_id);
                            let _ = tmux.select_pane(&meta.pane_id);
                        }
                        return Ok(res);
                    }
                    Err(err) => Some(err),
                }
            }
            Ok(None) => None,
            Err(err) => {
                // Symlink or ownership violations are NEVER overwritten, even with --create.
                let is_security_violation = fs::symlink_metadata(&meta_path)
                    .map(|m| m.file_type().is_symlink() || meta_uid(&m) != opts.uid)
                    .unwrap_or(false);
                if is_security_violation || !req.create_if_missing {
                    return Err(err);
                }
                Some(err)
            }
        };

        if !req.create_if_missing {
            if let Some(err) = existing_problem {
                return Err(err);
            }
            if opts.allow_local_fallback {
                return self.open_local_fallback(&normalized_req);
            }
            return Err(AdapterError::NotFound(
                "Managed Editor is not running for this session; pass --create to start one"
                    .to_string(),
            ));
        }

        // Resolve working directory for newly created Managed Editor window.
        let launch_cwd = if let Some(ref explicit_cwd) = opts.cwd {
            fs::canonicalize(explicit_cwd).unwrap_or_else(|_| explicit_cwd.clone())
        } else if let Some(ref pane_id) = target.target_pane {
            let pinfo = tmux.pane_info(pane_id)?;
            fs::canonicalize(&pinfo.current_path).unwrap_or(pinfo.current_path)
        } else {
            let spath = tmux.display_message(Some(&target.session_id), "#{session_path}")?;
            let sp = PathBuf::from(spath);
            fs::canonicalize(&sp).unwrap_or(sp)
        };

        let sock = root.unique_socket_path(&session_dir)?;
        let mut nvim_args: Vec<OsString> =
            vec![OsString::from("nvim"), OsString::from("--listen"), sock.as_os_str().to_os_string()];
        if !normalized_req.files.is_empty() {
            nvim_args.push(OsString::from("--"));
            for f in &normalized_req.files {
                nvim_args.push(f.as_os_str().to_os_string());
            }
        }

        let new_pane_id = tmux.new_window(&target.session_id, "edit", &launch_cwd, &nvim_args)?;
        let pane_info = tmux.pane_info(&new_pane_id)?;

        // Wait up to 6s (120 * 50ms) until the socket exists and probe-pid matches pane PID lineage.
        let mut verified = false;
        for _ in 0..EDITOR_READY_POLLS {
            if is_valid_socket_file(&sock, opts.uid) {
                if let Ok(serving_pid) = self.probe_pid(&sock, EDITOR_PROBE_TIMEOUT) {
                    if is_pid_descendant(serving_pid, pane_info.pane_pid) {
                        verified = true;
                        break;
                    }
                }
            }
            thread::sleep(EDITOR_READY_STEP);
        }
        if !verified {
            return Err(AdapterError::Timeout {
                program: format!("Managed Editor startup in window {}", pane_info.window_id),
                timeout_ms: (EDITOR_READY_POLLS as u64) * (EDITOR_READY_STEP.as_millis() as u64),
            });
        }

        let session_name = tmux
            .display_message(Some(&target.session_id), "#{session_name}")
            .unwrap_or_else(|_| target.session_id.clone());
        let created_ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        let meta = ManagedEditorMeta {
            version: 1,
            server_socket: server.socket_path,
            server_pid: server.server_pid,
            session_id: target.session_id,
            session_name,
            pane_id: pane_info.pane_id.clone(),
            window_id: pane_info.window_id.clone(),
            socket: sock.clone(),
            pid: pane_info.pane_pid,
            cwd: launch_cwd,
            created: created_ts,
        };
        meta.write_atomic(&meta_path)?;

        if (req.line.is_some() || req.column.is_some()) && !normalized_req.files.is_empty() {
            let _ = self.open_files(Some(&meta), &normalized_req)?;
        }
        if opts.focus {
            let _ = tmux.select_window(&pane_info.window_id);
            let _ = tmux.select_pane(&pane_info.pane_id);
        }

        Ok(EditorRouteResult {
            mode: "managed_created".to_string(),
            socket: Some(sock),
            files_opened: normalized_req.files.len(),
        })
    }

    /// Execute local interactive `nvim -- <files>` fallback with `--line`/`--column` if requested.
    pub fn open_local_fallback(&self, req: &EditorOpenRequest) -> AdapterResult<EditorRouteResult> {
        Self::validate_request(req, false)?;
        let mut spec = ProcessSpec::new("nvim").timeout(None);
        if req.line.is_some() || req.column.is_some() {
            let l = req.line.unwrap_or(1);
            let c = req.column.unwrap_or(1);
            spec = spec.args(["-c", &format!("call cursor({l}, {c})")]);
        }
        spec = spec.arg("--");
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

    /// Run all 6 verification checks on `meta` without mutating or deleting unrelated sockets (`D-05`).
    pub fn verify_metadata_6_points(
        &self,
        meta: &ManagedEditorMeta,
        session_dir: &Path,
        server: &crate::tmux::TmuxServerIdentity,
        session_id: &str,
        tmux: &CliTmuxAdapter<'_>,
        uid: u32,
    ) -> AdapterResult<u32> {
        // 1. Metadata integrity.
        if meta.version != 1
            || meta.server_socket.is_empty()
            || meta.server_pid == 0
            || meta.session_id.is_empty()
            || meta.pane_id.is_empty()
            || meta.window_id.is_empty()
            || meta.socket.as_os_str().is_empty()
            || meta.pid == 0
        {
            return Err(AdapterError::PolicyRefusal(
                "incomplete Managed Editor metadata".to_string(),
            ));
        }

        // 2. Server and session match.
        if meta.server_socket != server.socket_path
            || meta.server_pid != server.server_pid
            || meta.session_id != session_id
        {
            return Err(AdapterError::PolicyRefusal(
                "Managed Editor metadata does not match target Tmux server or session".to_string(),
            ));
        }

        // 3. Socket path location, sun_path, type, non-symlink, and ownership.
        if !is_expected_socket_path(&meta.socket, session_dir) {
            return Err(AdapterError::PolicyRefusal(format!(
                "Managed Editor socket `{}` is outside expected session directory",
                meta.socket.display()
            )));
        }
        if os_path_byte_len(&meta.socket) > MAX_SUN_PATH_BYTES {
            return Err(AdapterError::PolicyRefusal(format!(
                "socket path exceeds {MAX_SUN_PATH_BYTES} bytes"
            )));
        }
        if !is_valid_socket_file(&meta.socket, uid) {
            return Err(AdapterError::PolicyRefusal(format!(
                "Managed Editor socket `{}` is missing, symlinked, or has unsafe ownership",
                meta.socket.display()
            )));
        }

        // 4. Live process cmdline (`/proc/<pid>/cmdline`).
        if !proc_cmdline_matches_nvim_socket(meta.pid, &meta.socket) {
            return Err(AdapterError::PolicyRefusal(format!(
                "process {} is not an active nvim listening on `{}`",
                meta.pid,
                meta.socket.display()
            )));
        }

        // 5. Tmux pane & PID match.
        let pane_info = tmux.pane_info(&meta.pane_id).map_err(|_| {
            AdapterError::PolicyRefusal(format!(
                "Tmux pane `{}` no longer exists for Managed Editor",
                meta.pane_id
            ))
        })?;
        if pane_info.session_id != meta.session_id
            || pane_info.window_id != meta.window_id
            || pane_info.pane_pid != meta.pid
        {
            return Err(AdapterError::PolicyRefusal(format!(
                "Tmux pane `{}` identity or PID {} mismatch (expected {})",
                meta.pane_id, pane_info.pane_pid, meta.pid
            )));
        }

        // 6. Bounded headless RPC PID probe (`nvim_exec_lua` `getpid()`).
        let serving_pid = self
            .probe_pid(&meta.socket, EDITOR_PROBE_TIMEOUT)
            .map_err(|e| {
                AdapterError::PolicyRefusal(format!("Managed Editor RPC probe failed: {e}"))
            })?;
        if !is_pid_descendant(serving_pid, meta.pid) {
            return Err(AdapterError::PolicyRefusal(format!(
                "socket serving PID {serving_pid} does not descend from pane PID {}",
                meta.pid
            )));
        }

        Ok(serving_pid)
    }

    /// Inspect `$root/ed/*` read-only and verify active Managed Editor sockets.
    pub fn list_instances(&self, root: &RuntimeRoot, uid: u32) -> Vec<ManagedEditorInstance> {
        let ed_dir = root.path.join("ed");
        let Ok(entries) = fs::read_dir(&ed_dir) else {
            return Vec::new();
        };
        let mut instances = Vec::new();
        for entry in entries.flatten() {
            let session_dir = entry.path();
            let Ok(dmeta) = fs::symlink_metadata(&session_dir) else {
                continue;
            };
            if dmeta.file_type().is_symlink() || !dmeta.is_dir() {
                continue;
            }
            let meta_path = session_dir.join("meta");
            if fs::symlink_metadata(&meta_path).is_err() {
                continue;
            }
            match ManagedEditorMeta::read_verified(&meta_path, uid) {
                Err(err) => instances.push(ManagedEditorInstance {
                    session_dir,
                    verified: false,
                    serving_pid: None,
                    meta: None,
                    reason: Some(err.to_string()),
                }),
                Ok(None) => {}
                Ok(Some(meta)) => {
                    let tmux = CliTmuxAdapter::with_socket_path(self.runner, &meta.server_socket);
                    let verified = match tmux.server_identity(&meta.session_id) {
                        Ok(server) => self.verify_metadata_6_points(
                            &meta,
                            &session_dir,
                            &server,
                            &meta.session_id,
                            &tmux,
                            uid,
                        ),
                        Err(err) => Err(AdapterError::PolicyRefusal(err.to_string())),
                    };
                    match verified {
                        Ok(spid) => instances.push(ManagedEditorInstance {
                            session_dir,
                            verified: true,
                            serving_pid: Some(spid),
                            meta: Some(meta),
                            reason: None,
                        }),
                        Err(err) => instances.push(ManagedEditorInstance {
                            session_dir,
                            verified: false,
                            serving_pid: None,
                            meta: Some(meta),
                            reason: Some(err.to_string()),
                        }),
                    }
                }
            }
        }
        instances.sort_by(|a, b| a.session_dir.cmp(&b.session_dir));
        instances
    }
}

impl NeovimAdapter for CliNeovimAdapter<'_> {
    fn probe_pid(&self, socket: &Path, timeout: Duration) -> AdapterResult<u32> {
        if socket.as_os_str().is_empty() {
            return Err(AdapterError::InvalidArg(
                "socket path must not be empty".to_string(),
            ));
        }
        let spec = ProcessSpec::new("nvim")
            .args(["--headless", "-u", "NONE", "-i", "NONE", "-l", "-"])
            .arg(socket.as_os_str())
            .stdin(PROBE_PID_LUA.as_bytes().to_vec())
            .timeout(Some(timeout));
        let out = self.runner.run(&spec)?;
        if !out.success() {
            return Err(AdapterError::CommandFailed {
                program: "nvim".to_string(),
                exit_code: out.exit_code,
                stderr: out.stderr_lossy(),
            });
        }
        let pid = out
            .stdout_lossy()
            .trim()
            .parse::<u32>()
            .map_err(|_| {
                AdapterError::PolicyRefusal("invalid pid returned by nvim RPC probe".to_string())
            })?;
        if pid == 0 {
            return Err(AdapterError::PolicyRefusal(
                "nvim RPC probe returned zero pid".to_string(),
            ));
        }
        Ok(pid)
    }

    fn open_files(
        &self,
        meta: Option<&ManagedEditorMeta>,
        req: &EditorOpenRequest,
    ) -> AdapterResult<EditorRouteResult> {
        Self::validate_request(req, meta.is_some() && req.create_if_missing)?;
        let Some(m) = meta else {
            return Err(AdapterError::NotFound(
                "no verified Managed Editor metadata available; pass --create to start one"
                    .to_string(),
            ));
        };
        if m.socket.as_os_str().is_empty() {
            return Err(AdapterError::PolicyRefusal(
                "Managed Editor metadata has empty socket path".to_string(),
            ));
        }

        if req.files.is_empty() {
            return Ok(EditorRouteResult {
                mode: "managed_rpc".to_string(),
                socket: Some(m.socket.clone()),
                files_opened: 0,
            });
        }

        let line_arg = req.line.unwrap_or(0).to_string();
        let col_arg = req.column.unwrap_or(0).to_string();
        let mut spec = ProcessSpec::new("nvim")
            .args(["--headless", "-u", "NONE", "-i", "NONE", "-l", "-"])
            .arg(m.socket.as_os_str())
            .arg(&line_arg)
            .arg(&col_arg)
            .stdin(OPEN_RPC_LUA.as_bytes().to_vec())
            .timeout(Some(Duration::from_secs(5)));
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
        Ok(EditorRouteResult {
            mode: "managed_rpc".to_string(),
            socket: Some(m.socket.clone()),
            files_opened: req.files.len(),
        })
    }
}

struct ResolvedTmuxTarget {
    session_id: String,
    target_pane: Option<String>,
}

fn resolve_tmux_target(
    tmux: &CliTmuxAdapter<'_>,
    req: &EditorOpenRequest,
) -> AdapterResult<Option<ResolvedTmuxTarget>> {
    if let Some(ref session_name) = req.session_name {
        let session_id = tmux.session_id_for_target(session_name)?;
        return Ok(Some(ResolvedTmuxTarget {
            session_id,
            target_pane: None,
        }));
    }
    if let Some(ref pane) = req.origin_pane {
        validate_pane_syntax(pane)?;
        let have_tmux_env = std::env::var_os("TMUX")
            .is_some_and(|v| !v.is_empty());
        if !have_tmux_env
            && matches!(tmux.server_target(), crate::tmux::TmuxServerTarget::Default)
        {
            return Err(AdapterError::InvalidArg(
                "--pane requires TMUX client environment".to_string(),
            ));
        }
        let info = tmux.pane_info(pane)?;
        return Ok(Some(ResolvedTmuxTarget {
            session_id: info.session_id,
            target_pane: Some(pane.clone()),
        }));
    }
    let tmux_env = std::env::var("TMUX").unwrap_or_default();
    let pane_env = std::env::var("TMUX_PANE").unwrap_or_default();
    if !tmux_env.is_empty() && !pane_env.is_empty() {
        validate_pane_syntax(&pane_env)?;
        let info = tmux.pane_info(&pane_env)?;
        return Ok(Some(ResolvedTmuxTarget {
            session_id: info.session_id,
            target_pane: Some(pane_env),
        }));
    }
    Ok(None)
}

fn validate_pane_syntax(pane: &str) -> AdapterResult<()> {
    let ok = pane
        .strip_prefix('%')
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()));
    if !ok {
        return Err(AdapterError::InvalidArg(format!(
            "invalid pane identifier `{pane}`"
        )));
    }
    Ok(())
}

/// Normalize path lexically and physically on existing parents without stripping trailing `\n`.
pub fn normalize_verbatim_path(cwd: &Path, input: &Path) -> PathBuf {
    let joined = if input.is_absolute() {
        input.to_path_buf()
    } else {
        cwd.join(input)
    };
    if let Ok(canon) = fs::canonicalize(&joined) {
        return canon;
    }
    let lex = lexical_normalize(&joined);
    if let (Some(parent), Some(name)) = (lex.parent(), lex.file_name()) {
        if let Ok(canon_parent) = fs::canonicalize(parent) {
            return canon_parent.join(name);
        }
    }
    lex
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp);
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// Check if `pid` is `ancestor` or descends from `ancestor` via `/proc/*/status` `PPid`.
pub fn is_pid_descendant(pid: u32, ancestor: u32) -> bool {
    if pid <= 1 || ancestor <= 1 {
        return false;
    }
    let mut cur = pid;
    for _ in 0..64 {
        if cur == ancestor {
            return true;
        }
        let status_path = format!("/proc/{cur}/status");
        let Ok(text) = fs::read_to_string(status_path) else {
            return false;
        };
        let Some(ppid) = parse_proc_ppid(&text) else {
            return false;
        };
        if ppid <= 1 || ppid == cur {
            return false;
        }
        cur = ppid;
    }
    false
}

fn parse_proc_ppid(status_text: &str) -> Option<u32> {
    for line in status_text.lines() {
        if let Some(rest) = line.strip_prefix("PPid:") {
            return rest.trim().parse::<u32>().ok();
        }
    }
    None
}

/// Verify `/proc/<pid>/cmdline` contains `nvim`, `--listen`, and `socket`.
pub fn proc_cmdline_matches_nvim_socket(pid: u32, socket: &Path) -> bool {
    let cmdline_path = format!("/proc/{pid}/cmdline");
    let Ok(bytes) = fs::read(cmdline_path) else {
        return false;
    };
    cmdline_bytes_match_nvim_socket(&bytes, socket)
}

/// Pure testable helper for `/proc/<pid>/cmdline` NUL-separated token verification.
pub fn cmdline_bytes_match_nvim_socket(bytes: &[u8], socket: &Path) -> bool {
    let tokens: Vec<&[u8]> = bytes
        .split(|&b| b == 0)
        .filter(|tok| !tok.is_empty())
        .collect();
    if tokens.is_empty() {
        return false;
    }
    let argv0 = String::from_utf8_lossy(tokens[0]);
    let exe_name = Path::new(argv0.as_ref())
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or("");
    let has_nvim = matches!(exe_name, "nvim" | ".nvim-wrapped");
    let sock_bytes = os_str_bytes(socket.as_os_str());
    let has_listen_sock = tokens
        .windows(2)
        .any(|w| w[0] == b"--listen" && w[1] == sock_bytes)
        || tokens.iter().any(|&tok| {
            tok.strip_prefix(b"--listen=")
                .is_some_and(|rest| rest == sock_bytes)
        });
    has_nvim && has_listen_sock
}

fn is_expected_socket_path(sock: &Path, session_dir: &Path) -> bool {
    if sock.parent() == Some(session_dir) {
        if let Some(name) = sock.file_name().and_then(OsStr::to_str) {
            return (name.starts_with("nvim-managed-") || name.starts_with("nvim-"))
                && name.ends_with(".sock");
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_RUNTIME_DIR") {
        let legacy_prefix = PathBuf::from(xdg).join("integration").join("editor");
        if sock.starts_with(&legacy_prefix) {
            if let Some(name) = sock.file_name().and_then(OsStr::to_str) {
                return name.starts_with("nvim-") && name.ends_with(".sock");
            }
        }
    }
    false
}

fn is_valid_socket_file(path: &Path, uid: u32) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() || meta_uid(&meta) != uid {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        meta.file_type().is_socket()
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn is_valid_runtime_parent(path: &Path, uid: u32) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    !meta.file_type().is_symlink() && meta.is_dir() && meta_uid(&meta) == uid
}

fn verify_existing_dir_safe(path: &Path, uid: u32, check_mode_0700: bool) -> AdapterResult<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(AdapterError::PolicyRefusal(format!(
            "runtime directory `{}` must be a non-symlink directory",
            path.display()
        )));
    }
    if meta_uid(&meta) != uid {
        return Err(AdapterError::PolicyRefusal(format!(
            "runtime directory `{}` is not owned by uid {uid}",
            path.display()
        )));
    }
    #[cfg(unix)]
    if check_mode_0700 {
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode() & 0o777;
        if mode != 0o700 {
            fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
        }
    }
    let _ = check_mode_0700;
    Ok(())
}

fn ensure_private_dir(path: &Path, uid: u32) -> AdapterResult<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(AdapterError::PolicyRefusal(format!(
                    "refusing unsafe runtime path `{}` (symlink or non-directory)",
                    path.display()
                )));
            }
            if meta_uid(&meta) != uid {
                return Err(AdapterError::PolicyRefusal(format!(
                    "runtime directory `{}` is not owned by uid {uid}",
                    path.display()
                )));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(path)?;
        }
        Err(e) => return Err(AdapterError::Io(e)),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn meta_uid(meta: &fs::Metadata) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.uid()
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        0
    }
}

fn os_path_byte_len(path: &Path) -> usize {
    os_str_bytes(path.as_os_str()).len()
}

fn os_str_bytes(s: &OsStr) -> &[u8] {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        s.as_bytes()
    }
    #[cfg(not(unix))]
    {
        s.to_str().map(str::as_bytes).unwrap_or(&[])
    }
}

fn has_nul_bytes(s: &OsStr) -> bool {
    os_str_bytes(s).contains(&0)
}

fn non_empty_string(v: &str) -> Option<String> {
    let trimmed = v.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// FIPS 180-4 SHA-256 hex digest matching `sha256sum` for `session_dir` (`ed/<key8>`) parity.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}
