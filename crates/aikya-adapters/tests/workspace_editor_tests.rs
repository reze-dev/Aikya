use std::fs;
use std::os::unix::fs as unix_fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use aikya_adapters::doctor::{
    collect_tool_reports, detect_deployment_mode, inspect_runtime_health, DeploymentMode,
    ToolHealthStatus, ToolTier,
};
use aikya_adapters::nvim::{
    cmdline_bytes_match_nvim_socket, sha256_hex, CliNeovimAdapter, EditorManageOptions,
    EditorOpenRequest, ManagedEditorMeta, RuntimeRoot,
};
use aikya_adapters::tmux::{session_name_for, CliTmuxAdapter, TmuxAdapter};
use aikya_adapters::{
    find_in_path, AdapterError, CliGitAdapter, GitAdapter, ProcessRunner, ProcessSpec,
    StdProcessRunner,
};
use tempfile::TempDir;

struct TmuxServerGuard {
    socket_name: String,
    _tmp_dir: TempDir,
}

impl TmuxServerGuard {
    fn new(label: &str) -> Self {
        let tmp_dir = tempfile::Builder::new()
            .prefix("ak-")
            .tempdir_in("/tmp")
            .unwrap();
        let socket_name = format!("aikya-test-{}-{label}", std::process::id());
        Self {
            socket_name,
            _tmp_dir: tmp_dir,
        }
    }

    fn root_dir(&self) -> &Path {
        self._tmp_dir.path()
    }

    fn adapter<'a>(&self, runner: &'a dyn ProcessRunner) -> CliTmuxAdapter<'a> {
        CliTmuxAdapter::with_socket_name(runner, &self.socket_name)
    }
}

impl Drop for TmuxServerGuard {
    fn drop(&mut self) {
        let _ = Command::new("tmux")
            .args(["-L", &self.socket_name, "kill-server"])
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .output();
    }
}

fn run_git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

fn init_committed_repo(dir: &Path) {
    run_git(dir, &["init", "-b", "main"]);
    run_git(dir, &["config", "user.email", "aikya@example.test"]);
    run_git(dir, &["config", "user.name", "AIKYA Test"]);
    fs::write(dir.join("README.md"), "# test\n").unwrap();
    run_git(dir, &["add", "README.md"]);
    run_git(dir, &["commit", "-m", "initial commit"]);
}

#[test]
fn git_worktree_subdir_symlink_unborn_and_porcelain_uall_work() {
    let tmp = tempfile::Builder::new().prefix("ak-git-").tempdir().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();

    let runner = StdProcessRunner;
    let git = CliGitAdapter::new(&runner);

    // Unborn repository (0 commits) still resolves root and branch cleanly.
    run_git(&repo, &["init", "-b", "main"]);
    let unborn = git.resolve_worktree(&repo).unwrap();
    assert_eq!(unborn.top_level, fs::canonicalize(&repo).unwrap());
    assert!(!unborn.is_linked_worktree);
    assert_eq!(unborn.branch.as_deref(), Some("main"));
    assert!(unborn.head_oid.is_none());

    // Commit and test nested subdirectory + symlink resolution (D-01).
    run_git(&repo, &["config", "user.email", "aikya@example.test"]);
    run_git(&repo, &["config", "user.name", "AIKYA Test"]);
    fs::write(repo.join("README.md"), "hello\n").unwrap();
    run_git(&repo, &["add", "README.md"]);
    run_git(&repo, &["commit", "-m", "init"]);

    let sub = repo.join("crates/nested/dir");
    fs::create_dir_all(&sub).unwrap();
    let sub_info = git.resolve_worktree(&sub).unwrap();
    assert_eq!(sub_info.top_level, fs::canonicalize(&repo).unwrap());
    assert!(!sub_info.is_linked_worktree);

    let sym = tmp.path().join("repo-sub-link");
    unix_fs::symlink(&sub, &sym).unwrap();
    let sym_info = git.resolve_worktree(&sym).unwrap();
    assert_eq!(sym_info.top_level, sub_info.top_level);
    assert_eq!(
        session_name_for(&sym_info.top_level),
        session_name_for(&sub_info.top_level)
    );

    // Linked worktree has distinct physical root and `is_linked_worktree == true`.
    let wt_path = tmp.path().join("wt-feat");
    let wt_res = git.ensure_worktree(&repo, &wt_path, "feat/test").unwrap();
    assert!(wt_res.created);
    let wt_sub = wt_path.join("crates/nested");
    fs::create_dir_all(&wt_sub).unwrap();
    let wt_info = git.resolve_worktree(&wt_sub).unwrap();
    assert_eq!(wt_info.top_level, fs::canonicalize(&wt_path).unwrap());
    assert_ne!(wt_info.top_level, sub_info.top_level);
    assert!(wt_info.is_linked_worktree);
    assert_eq!(wt_info.branch.as_deref(), Some("feat/test"));
    assert_ne!(
        session_name_for(&wt_info.top_level),
        session_name_for(&sub_info.top_level)
    );

    // Re-running ensure_worktree does not discard uncommitted files in the worktree.
    let dirty_file = wt_path.join("wip.txt");
    fs::write(&dirty_file, "keep me\n").unwrap();
    let wt_res2 = git.ensure_worktree(&repo, &wt_path, "feat/test").unwrap();
    assert!(!wt_res2.created);
    assert_eq!(fs::read_to_string(&dirty_file).unwrap(), "keep me\n");

    // Untracked files inside untracked subdirs + special characters (`-uall`, `D-03`, `D-04`).
    let untracked_dir = repo.join("untracked_sub");
    fs::create_dir_all(&untracked_dir).unwrap();
    let special_names = [
        "my file -> notes.md",
        "quotes 'single' \"double\".txt",
        "-leading-dash.txt",
        "日本語.txt",
        "trailing\n",
    ];
    for name in special_names {
        fs::write(untracked_dir.join(name), "x\n").unwrap();
    }
    let entries = git.status_porcelain(&repo).unwrap();
    for name in special_names {
        let expected = format!("untracked_sub/{name}");
        assert!(
            entries.iter().any(|e| e.path == expected),
            "missing exact status path {expected:?} in {entries:?}"
        );
    }
}

#[test]
fn tmux_workspace_rename_survival_collision_and_20_concurrent_opens() {
    if find_in_path("tmux").is_none() {
        return;
    }

    let guard = TmuxServerGuard::new("ws");
    let proj = guard.root_dir().join("proj-main");
    let sub = proj.join("nested/sub");
    let other = guard.root_dir().join("other-dir");
    let rt_dir = guard.root_dir().join("rt");
    fs::create_dir_all(&sub).unwrap();
    fs::create_dir_all(&other).unwrap();
    fs::create_dir_all(&rt_dir).unwrap();
    init_committed_repo(&proj);

    let runner = StdProcessRunner;
    let tmux = guard.adapter(&runner);
    let git = CliGitAdapter::new(&runner);

    // 20 concurrent workspace opens for one root (via subdir & root) create exactly 1 session (REQ-02).
    let socket_name = Arc::new(guard.socket_name.clone());
    let proj_arc = Arc::new(proj.clone());
    let sub_arc = Arc::new(sub.clone());
    let rt_arc = Arc::new(rt_dir.clone());
    let mut handles = Vec::new();
    for i in 0..20 {
        let sname = Arc::clone(&socket_name);
        let target = if i % 2 == 0 {
            Arc::clone(&proj_arc)
        } else {
            Arc::clone(&sub_arc)
        };
        let rt = Arc::clone(&rt_arc);
        handles.push(thread::spawn(move || {
            let r = StdProcessRunner;
            let t = CliTmuxAdapter::with_socket_name(&r, sname.as_str());
            let g = CliGitAdapter::new(&r);
            t.ensure_workspace_session(&target, Some(&g), Some(&rt))
                .unwrap()
        }));
    }
    let mut outcomes = Vec::new();
    for h in handles {
        outcomes.push(h.join().unwrap());
    }
    let expected_id = outcomes[0].session.id.clone();
    assert!(outcomes.iter().all(|o| o.session.id == expected_id));
    let sessions = tmux.list_sessions().unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(
        sessions[0].aikya_root.as_deref(),
        Some(fs::canonicalize(&proj).unwrap().to_string_lossy().as_ref())
    );
    assert_eq!(
        tmux.get_user_option(&expected_id, "@aikya_schema")
            .unwrap()
            .as_deref(),
        Some("1")
    );

    // Native rename-session preserves canonical identity via `@aikya_root` (D-11).
    tmux.rename_session(&expected_id, "custom-renamed-ws").unwrap();
    let recovered = tmux
        .ensure_workspace_session(&sub, Some(&git), Some(&rt_dir))
        .unwrap();
    assert_eq!(recovered.session.id, expected_id);
    assert_eq!(recovered.session.name, "custom-renamed-ws");
    assert!(!recovered.created);
    assert_eq!(tmux.list_sessions().unwrap().len(), 1);

    // Collision refusal when reserved name points to a different directory (D-01, exit 6 PolicyRefusal).
    let reserved_other = session_name_for(&fs::canonicalize(&other).unwrap());
    tmux.create_session(&reserved_other, &proj).unwrap();
    let collision = tmux.ensure_workspace_session(&other, Some(&git), Some(&rt_dir));
    assert!(matches!(collision, Err(AdapterError::PolicyRefusal(_))));

    // Server identity query works independently without tab mangling.
    let srv_id = tmux.server_identity(&expected_id).unwrap();
    assert!(!srv_id.socket_path.is_empty());
    assert!(srv_id.server_pid > 0);
}

#[test]
fn managed_editor_lifecycle_rpc_line_col_stale_exit6_and_absent_exit3() {
    if find_in_path("tmux").is_none() || find_in_path("nvim").is_none() {
        return;
    }

    let guard = TmuxServerGuard::new("ed");
    let proj = guard.root_dir().join("proj");
    let xdg_rt = guard.root_dir().join("xr");
    fs::create_dir_all(&proj).unwrap();
    fs::create_dir_all(&xdg_rt).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&xdg_rt, fs::Permissions::from_mode(0o700)).unwrap();
    }
    init_committed_repo(&proj);

    let f_multi = proj.join("multi line.txt");
    fs::write(&f_multi, "alpha\nbeta\n0123456789\n").unwrap();
    let f_dash = proj.join("-leading-dash.txt");
    fs::write(&f_dash, "dash\n").unwrap();
    let f_quote = proj.join("q'\"uote 日本語.txt");
    fs::write(&f_quote, "quote\n").unwrap();
    let f_nl = proj.join("trail\n");
    fs::write(&f_nl, "nl\n").unwrap();

    let runner = StdProcessRunner;
    let tmux = guard.adapter(&runner);
    let git = CliGitAdapter::new(&runner);
    let nvim = CliNeovimAdapter::new(&runner);
    let uid = current_test_uid();

    let ws = tmux
        .ensure_workspace_session(&proj, Some(&git), Some(&xdg_rt))
        .unwrap();

    let base_opts = EditorManageOptions {
        focus: true,
        cwd: Some(proj.clone()),
        allow_local_fallback: false,
        dry_run: false,
        uid,
        xdg_runtime_dir: Some(xdg_rt.clone()),
        tmp_dir: Some(guard.root_dir().to_path_buf()),
    };

    // 1. Absent Managed Editor without --create returns NotFound (exit 3).
    let absent = nvim.open_managed(
        &tmux,
        &EditorOpenRequest {
            files: vec![f_multi.clone()],
            line: None,
            column: None,
            create_if_missing: false,
            origin_pane: None,
            session_name: Some(ws.session.id.clone()),
        },
        &base_opts,
    );
    assert!(matches!(absent, Err(AdapterError::NotFound(_))));

    // 2. Concurrent --create calls serialize via `flock` and spawn exactly 1 Managed Editor.
    let sock_name_arc = Arc::new(guard.socket_name.clone());
    let sess_id_arc = Arc::new(ws.session.id.clone());
    let proj_arc = Arc::new(proj.clone());
    let xdg_arc = Arc::new(xdg_rt.clone());
    let tmp_arc = Arc::new(guard.root_dir().to_path_buf());
    let mut create_threads = Vec::new();
    for _ in 0..5 {
        let sn = Arc::clone(&sock_name_arc);
        let sid = Arc::clone(&sess_id_arc);
        let pr = Arc::clone(&proj_arc);
        let xr = Arc::clone(&xdg_arc);
        let td = Arc::clone(&tmp_arc);
        create_threads.push(thread::spawn(move || {
            let r = StdProcessRunner;
            let t = CliTmuxAdapter::with_socket_name(&r, sn.as_str());
            let n = CliNeovimAdapter::new(&r);
            n.open_managed(
                &t,
                &EditorOpenRequest {
                    files: Vec::new(),
                    line: None,
                    column: None,
                    create_if_missing: true,
                    origin_pane: None,
                    session_name: Some(sid.to_string()),
                },
                &EditorManageOptions {
                    focus: true,
                    cwd: Some(pr.to_path_buf()),
                    allow_local_fallback: false,
                    dry_run: false,
                    uid,
                    xdg_runtime_dir: Some(xr.to_path_buf()),
                    tmp_dir: Some(td.to_path_buf()),
                },
            )
            .unwrap()
        }));
    }
    let mut create_results = Vec::new();
    for th in create_threads {
        create_results.push(th.join().unwrap());
    }
    let sock_path = create_results[0].socket.clone().unwrap();
    assert!(create_results
        .iter()
        .all(|r| r.socket.as_ref() == Some(&sock_path)));
    assert_eq!(tmux.list_windows(&ws.session.id).unwrap().iter().filter(|w| *w == "edit").count(), 1);

    let root = RuntimeRoot::resolve_live(uid, Some(&xdg_rt), Some(guard.root_dir()));
    let instances = nvim.list_instances(&root, uid);
    assert_eq!(instances.len(), 1);
    assert!(instances[0].verified);

    // 3. Forward single file with `--line 3 --column 5` via `nvim_exec_lua` RPC.
    let rpc_line = nvim
        .open_managed(
            &tmux,
            &EditorOpenRequest {
                files: vec![f_multi.clone()],
                line: Some(3),
                column: Some(5),
                create_if_missing: false,
                origin_pane: None,
                session_name: Some(ws.session.id.clone()),
            },
            &base_opts,
        )
        .unwrap();
    assert_eq!(rpc_line.mode, "managed_rpc");
    let cursor_out = query_nvim_cursor(&runner, &sock_path);
    assert_eq!(cursor_out, format!("{}|3|4", fs::canonicalize(&f_multi).unwrap().display()));

    // 4. Forward special filenames (spaces, quotes, Unicode, leading `-`, trailing `\n`).
    let rpc_special = nvim
        .open_managed(
            &tmux,
            &EditorOpenRequest {
                files: vec![f_dash.clone(), f_quote.clone(), f_nl.clone()],
                line: None,
                column: None,
                create_if_missing: false,
                origin_pane: None,
                session_name: Some(ws.session.id.clone()),
            },
            &base_opts,
        )
        .unwrap();
    assert_eq!(rpc_special.files_opened, 3);
    let loaded_bufs = query_nvim_buf_names(&runner, &sock_path);
    for expected in [&f_dash, &f_quote, &f_nl] {
        let canon = fs::canonicalize(expected).unwrap();
        let s = canon.to_string_lossy();
        assert!(
            loaded_bufs.iter().any(|b| b == s.as_ref()),
            "buffer {s:?} missing in {loaded_bufs:?}"
        );
    }

    // 5. Reject --line with multiple files (exit 2 InvalidArg).
    let bad_multi = nvim.open_managed(
        &tmux,
        &EditorOpenRequest {
            files: vec![f_dash.clone(), f_quote.clone()],
            line: Some(2),
            column: None,
            create_if_missing: false,
            origin_pane: None,
            session_name: Some(ws.session.id.clone()),
        },
        &base_opts,
    );
    assert!(matches!(bad_multi, Err(AdapterError::InvalidArg(_))));

    // 6. Stale metadata tampering returns PolicyRefusal (exit 6) without --create.
    let server = tmux.server_identity(&ws.session.id).unwrap();
    let session_dir = root.session_dir(&server.socket_path, server.server_pid, &ws.session.id);
    let meta_path = session_dir.join("meta");
    let orig_meta = fs::read_to_string(&meta_path).unwrap();
    let tampered = orig_meta
        .lines()
        .map(|l| if l.starts_with("pid=") { "pid=999999" } else { l })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(&meta_path, &tampered).unwrap();

    let stale_res = nvim.open_managed(
        &tmux,
        &EditorOpenRequest {
            files: vec![f_multi.clone()],
            line: None,
            column: None,
            create_if_missing: false,
            origin_pane: None,
            session_name: Some(ws.session.id.clone()),
        },
        &base_opts,
    );
    assert!(matches!(stale_res, Err(AdapterError::PolicyRefusal(_))));
    assert!(sock_path.exists());

    // 7. Symlinked metadata is refused with PolicyRefusal EVEN when --create is set (D-05).
    fs::remove_file(&meta_path).unwrap();
    unix_fs::symlink(&f_multi, &meta_path).unwrap();
    let sym_res = nvim.open_managed(
        &tmux,
        &EditorOpenRequest {
            files: vec![f_multi],
            line: None,
            column: None,
            create_if_missing: true,
            origin_pane: None,
            session_name: Some(ws.session.id),
        },
        &base_opts,
    );
    assert!(matches!(sym_res, Err(AdapterError::PolicyRefusal(_))));
}

#[test]
fn doctor_probes_and_runtime_checks_do_not_mutate_state_and_support_nix_symlinks() {
    let tmp = tempfile::Builder::new().prefix("ak-doc-").tempdir().unwrap();
    let home = tmp.path().join("home");
    let cfg = home.join(".config");
    let state = home.join(".local/state");
    let rt = tmp.path().join("rt");
    fs::create_dir_all(&cfg).unwrap();
    fs::create_dir_all(&state).unwrap();
    fs::create_dir_all(&rt).unwrap();

    // Non-existent RuntimeRoot directory must remain absent after inspect_runtime_health.
    let runner = StdProcessRunner;
    let uid = current_test_uid();
    let rt_health = inspect_runtime_health(&runner, uid, Some(&rt), Some(tmp.path()));
    assert!(!rt_health.exists);
    assert!(!rt.join("ak").exists());
    assert!(rt_health.sun_path_within_limit);

    // Deployment mode detects bin/sync backups cleanly without mutating state.
    let backup_dir = state.join("aikya/backups/20261218-0001");
    fs::create_dir_all(&backup_dir).unwrap();
    fs::write(backup_dir.join("manifest.json"), "{}").unwrap();
    let dep_sync = detect_deployment_mode(Some(&home), Some(&cfg), Some(&state));
    assert!(matches!(
        dep_sync.mode,
        DeploymentMode::BinSync | DeploymentMode::Hybrid
    ));
    assert_eq!(dep_sync.sync_backup_count, 1);

    // Tool reports classify core vs optional tools including `gh`.
    let tools = collect_tool_reports(&runner);
    assert!(tools
        .iter()
        .any(|t| t.name == "git" && t.tier == ToolTier::Core && t.available));
    assert!(tools
        .iter()
        .any(|t| t.name == "gh" && t.tier == ToolTier::Optional));
    for t in &tools {
        if !t.available && t.tier == ToolTier::Optional {
            assert_eq!(t.status, ToolHealthStatus::DegradedOptionalMissing);
        }
    }

    // Nix wrapper symlinked binaries (.nvim-wrapped / /nix/store/.../nvim) match cmdline check.
    let sock = PathBuf::from("/tmp/ak-1000/ak/ed/12345678/nvim-managed-abcdef01.sock");
    let nix_cmdline = b"/nix/store/abc-neovim/bin/.nvim-wrapped\0--listen\0/tmp/ak-1000/ak/ed/12345678/nvim-managed-abcdef01.sock\0";
    assert!(cmdline_bytes_match_nvim_socket(nix_cmdline, &sock));

    // SHA-256 vector parity check for session_dir key8.
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let _ = ManagedEditorMeta::parse_key_value;
}

fn query_nvim_cursor(runner: &StdProcessRunner, sock: &Path) -> String {
    let lua = r#"
local c = vim.fn.sockconnect("pipe", arg[1], { rpc = true })
local res = vim.rpcrequest(c, "nvim_exec_lua", "local pos = vim.api.nvim_win_get_cursor(0); return vim.api.nvim_buf_get_name(0) .. '|' .. pos[1] .. '|' .. pos[2]", {})
vim.fn.chanclose(c)
io.stdout:write(res)
os.exit(0)
"#;
    let spec = ProcessSpec::new("nvim")
        .args(["--headless", "-u", "NONE", "-i", "NONE", "-l", "-"])
        .arg(sock.as_os_str())
        .stdin(lua.as_bytes().to_vec())
        .timeout(Some(Duration::from_secs(3)));
    let out = runner.run(&spec).unwrap();
    assert!(out.success(), "cursor query failed: {}", out.stderr_lossy());
    out.stdout_lossy().trim().to_string()
}

fn query_nvim_buf_names(runner: &StdProcessRunner, sock: &Path) -> Vec<String> {
    let lua = r#"
local c = vim.fn.sockconnect("pipe", arg[1], { rpc = true })
local res = vim.rpcrequest(c, "nvim_exec_lua", "local out={} for _,b in ipairs(vim.api.nvim_list_bufs()) do local n=vim.api.nvim_buf_get_name(b) if n~='' then out[#out+1]=n end end return out", {})
vim.fn.chanclose(c)
for _, v in ipairs(res) do
  io.stdout:write(v .. "\0")
end
os.exit(0)
"#;
    let spec = ProcessSpec::new("nvim")
        .args(["--headless", "-u", "NONE", "-i", "NONE", "-l", "-"])
        .arg(sock.as_os_str())
        .stdin(lua.as_bytes().to_vec())
        .timeout(Some(Duration::from_secs(3)));
    let out = runner.run(&spec).unwrap();
    assert!(out.success(), "buf query failed: {}", out.stderr_lossy());
    out.stdout
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect()
}

fn current_test_uid() -> u32 {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|txt| {
            txt.lines()
                .find_map(|l| l.strip_prefix("Uid:"))
                .and_then(|r| r.split_whitespace().next())
                .and_then(|s| s.parse::<u32>().ok())
        })
        .unwrap_or(0)
}
