#![allow(dead_code)]

use std::collections::HashSet;
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;
use std::sync::atomic::{AtomicU64, Ordering};

use assert_cmd::Command;
use tempfile::TempDir;

static SOCKET_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Isolated test harness providing ephemeral HOME, XDG directories,
/// short Runtime Root (`sun_path <= 100`), Git config isolation,
/// and private `TMUX_TMPDIR` / `tmux -L aikya-test-<pid>-<n>` cleanup.
pub struct IsolatedTestEnv {
    pub root: TempDir,
    pub home: PathBuf,
    pub xdg_config: PathBuf,
    pub xdg_cache: PathBuf,
    pub xdg_state: PathBuf,
    pub xdg_data: PathBuf,
    pub xdg_runtime: PathBuf,
    pub tmux_tmpdir: PathBuf,
    pub git_config_global: PathBuf,
    pub tmux_socket: String,
    pub created_default_tmux: bool,
    pub created_named_tmux: bool,
}

impl IsolatedTestEnv {
    pub fn new() -> Self {
        // Keep base path short under /tmp so `XDG_RUNTIME_DIR <= 55` and `sun_path <= 100`.
        let root = tempfile::Builder::new()
            .prefix("ak-")
            .tempdir_in("/tmp")
            .expect("create short /tmp/ak-* dir");
        let base = root.path().to_path_buf();
        let home = base.join("h");
        let xdg_config = home.join(".config");
        let xdg_cache = home.join(".cache");
        let xdg_state = home.join(".local/state");
        let xdg_data = home.join(".local/share");
        let xdg_runtime = base.join("rt");
        let tmux_tmpdir = base.join("tmx");
        let git_config_global = home.join(".gitconfig");

        for dir in [&home, &xdg_config, &xdg_cache, &xdg_state, &xdg_data] {
            fs::create_dir_all(dir).expect("create isolated home dir");
        }
        for dir in [&xdg_runtime, &tmux_tmpdir] {
            fs::create_dir_all(dir).expect("create isolated runtime dir");
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).expect("chmod 0700");
        }
        fs::write(&git_config_global, "").expect("write isolated gitconfig");

        let seq = SOCKET_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmux_socket = format!("aikya-test-{}-{seq}", std::process::id());

        Self {
            root,
            home,
            xdg_config,
            xdg_cache,
            xdg_state,
            xdg_data,
            xdg_runtime,
            tmux_tmpdir,
            git_config_global,
            tmux_socket,
            created_default_tmux: false,
            created_named_tmux: false,
        }
    }

    /// Return a `Command` targeting the `aikya` binary with full env isolation.
    pub fn aikya(&self) -> Command {
        let mut cmd = Command::cargo_bin("aikya").expect("locate aikya binary");
        self.apply_env_to_assert_cmd(&mut cmd);
        cmd
    }

    pub fn apply_env_to_assert_cmd(&self, cmd: &mut Command) {
        for var in [
            "TMUX",
            "TMUX_PANE",
            "TMUX_ORIGIN_PANE",
            "SUPERFILE_ORIGIN_PANE",
            "PALETTE_PANE",
            "TMUX_PLUGIN_MANAGER_PATH",
            "SSH_CONNECTION",
            "SSH_CLIENT",
            "SSH_TTY",
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
        ] {
            cmd.env_remove(var);
        }
        cmd.env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", &self.xdg_config)
            .env("XDG_CACHE_HOME", &self.xdg_cache)
            .env("XDG_STATE_HOME", &self.xdg_state)
            .env("XDG_DATA_HOME", &self.xdg_data)
            .env("XDG_RUNTIME_DIR", &self.xdg_runtime)
            .env("TMPDIR", &self.xdg_runtime)
            .env("TMUX_TMPDIR", &self.tmux_tmpdir)
            .env("GIT_CONFIG_GLOBAL", &self.git_config_global)
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env("TERM", "xterm-256color");
    }

    pub fn std_cmd(&self, program: &str) -> StdCommand {
        let mut cmd = StdCommand::new(program);
        for var in [
            "TMUX",
            "TMUX_PANE",
            "TMUX_ORIGIN_PANE",
            "SUPERFILE_ORIGIN_PANE",
            "PALETTE_PANE",
            "TMUX_PLUGIN_MANAGER_PATH",
            "SSH_CONNECTION",
            "SSH_CLIENT",
            "SSH_TTY",
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
        ] {
            cmd.env_remove(var);
        }
        cmd.env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", &self.xdg_config)
            .env("XDG_CACHE_HOME", &self.xdg_cache)
            .env("XDG_STATE_HOME", &self.xdg_state)
            .env("XDG_DATA_HOME", &self.xdg_data)
            .env("XDG_RUNTIME_DIR", &self.xdg_runtime)
            .env("TMPDIR", &self.xdg_runtime)
            .env("TMUX_TMPDIR", &self.tmux_tmpdir)
            .env("GIT_CONFIG_GLOBAL", &self.git_config_global)
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env("TERM", "xterm-256color");
        cmd
    }

    /// Initialize an isolated Git repository with one initial commit on `main`.
    pub fn init_git_repo(&self, name: &str) -> PathBuf {
        let repo = self.home.join("Projects").join(name);
        fs::create_dir_all(&repo).expect("create repo dir");

        self.run_git(&repo, &["init", "-b", "main"]);
        self.run_git(&repo, &["config", "user.name", "AIKYA Test"]);
        self.run_git(&repo, &["config", "user.email", "aikya-test@example.invalid"]);
        self.run_git(&repo, &["config", "commit.gpgsign", "false"]);
        fs::write(repo.join("README.md"), format!("# {name}\n")).expect("write readme");
        self.run_git(&repo, &["add", "README.md"]);
        self.run_git(&repo, &["commit", "-m", "initial commit"]);
        repo
    }

    pub fn run_git(&self, repo: &Path, args: &[&str]) -> String {
        let out = self
            .std_cmd("git")
            .arg("-C")
            .arg(repo)
            .args(args)
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Create a stripped PATH directory containing only explicitly listed host tools.
    pub fn build_stripped_path(&self, dir_name: &str, allowed_tools: &[&str]) -> PathBuf {
        let dest = self.root.path().join(dir_name);
        fs::create_dir_all(&dest).expect("create stripped bin dir");
        let allowed: HashSet<&str> = allowed_tools.iter().copied().collect();
        let host_path = env::var_os("PATH").unwrap_or_default();
        for dir in env::split_paths(&host_path) {
            if !dir.is_dir() {
                continue;
            }
            for tool in &allowed {
                let target = dest.join(tool);
                if target.exists() || target.is_symlink() {
                    continue;
                }
                let candidate = dir.join(tool);
                if candidate.is_file() {
                    let _ = std::os::unix::fs::symlink(&candidate, &target);
                }
            }
        }
        dest
    }
}

impl Drop for IsolatedTestEnv {
    fn drop(&mut self) {
        if self.created_named_tmux {
            let _ = self
                .std_cmd("tmux")
                .args(["-L", &self.tmux_socket, "kill-server"])
                .output();
        }
        if self.created_default_tmux {
            let _ = self.std_cmd("tmux").arg("kill-server").output();
        }
    }
}

pub fn which(tool: &str) -> Option<PathBuf> {
    let host_path = env::var_os("PATH")?;
    for dir in env::split_paths(&host_path) {
        let candidate = dir.join(tool);
        if candidate.is_file() {
            if let Ok(meta) = fs::metadata(&candidate) {
                if meta.permissions().mode() & 0o111 != 0 {
                    return Some(candidate);
                }
            }
        }
    }
    None
}
