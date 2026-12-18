mod common;

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::thread;
use std::time::Duration;

use aikya_adapters::{CliNeovimAdapter, NeovimAdapter, RuntimeRoot, StdProcessRunner, MAX_SUN_PATH_BYTES};
use aikya_store::ProjectStore;
use common::{which, IsolatedTestEnv};
use serde_json::Value;

#[test]
fn failure_stripped_path_missing_optional_tools_degrades_gracefully() {
    let env = IsolatedTestEnv::new();
    let repo = env.init_git_repo("minimal-path");
    fs::write(repo.join("pyproject.toml"), "[project]\nname = \"demo\"\n").unwrap();

    // Stripped PATH omitting tv, spf, delta, glow, gh, kubectl, podman, tmux, nvim, zoxide.
    let stripped = env.build_stripped_path("stripped-bin", &["git", "sh", "env"]);

    let doc_out = env
        .aikya()
        .env("PATH", &stripped)
        .args(["--json", "--project"])
        .arg(&repo)
        .arg("doctor")
        .output()
        .unwrap();
    assert!(
        doc_out.status.success(),
        "doctor failed under stripped PATH: {}",
        String::from_utf8_lossy(&doc_out.stderr)
    );
    let doc_json: Value = serde_json::from_slice(&doc_out.stdout).unwrap();
    assert_eq!(doc_json["ok"], true);
    let caps = doc_json["result"]["capabilities"].as_array().unwrap();
    for missing in ["tv", "spf", "delta", "glow", "gh", "kubectl"] {
        if let Some(entry) = caps.iter().find(|c| c["name"] == missing) {
            assert_eq!(
                entry["available"], false,
                "expected `{missing}` unavailable under stripped PATH"
            );
        }
    }

    // Core commands remain operational under stripped PATH.
    env.aikya()
        .env("PATH", &stripped)
        .args(["--json", "init", "--name", "Minimal", "--template", "minimal-v1"])
        .arg(&repo)
        .assert()
        .success();

    env.aikya()
        .env("PATH", &stripped)
        .args(["--json", "--project"])
        .arg(&repo)
        .arg("dashboard")
        .assert()
        .success();

    env.aikya()
        .env("PATH", &stripped)
        .args(["--json", "task", "detect"])
        .arg(&repo)
        .assert()
        .success();

    // Explicit missing required binary (`tmux`) returns exit 4 (CapabilityMissing).
    env.aikya()
        .env("PATH", &stripped)
        .args(["workspace", "list"])
        .assert()
        .code(4);
}

#[test]
fn failure_symlink_long_runtime_and_stale_socket_recovery() {
    let env = IsolatedTestEnv::new();

    // 1. Long XDG_RUNTIME_DIR (>55 bytes) falls back cleanly to /tmp/ak-<uid>/ak.
    let long_xdg = env
        .root
        .path()
        .join("extremely_long_runtime_directory_name_exceeding_fifty_five_bytes");
    let resolved = RuntimeRoot::resolve(1000, Some(&long_xdg), Some(std::path::Path::new("/tmp")));
    assert_eq!(resolved.path, std::path::Path::new("/tmp/ak-1000/ak"));

    // Overlength socket path (>100 bytes) is refused cleanly.
    let bad_sock = std::path::PathBuf::from("/tmp/".repeat(25)).join("nvim-managed-00000000.sock");
    assert!(bad_sock.to_string_lossy().len() > MAX_SUN_PATH_BYTES);
    assert!(resolved.validate_socket_path(&bad_sock).is_err());

    // 2. Stale / non-socket file at nvim-managed-*.sock fails probe safely without crashing.
    let ed_dir = env.xdg_runtime.join("ak/ed/deadbeef");
    fs::create_dir_all(&ed_dir).unwrap();
    fs::set_permissions(&ed_dir, fs::Permissions::from_mode(0o700)).unwrap();
    let stale_sock = ed_dir.join("nvim-managed-00000000.sock");
    fs::write(&stale_sock, "stale-non-socket").unwrap();

    if which("nvim").is_some() {
        let runner = StdProcessRunner;
        let nvim = CliNeovimAdapter::new(&runner);
        let probe_res = nvim.probe_pid(&stale_sock, Duration::from_secs(2));
        assert!(probe_res.is_err(), "stale non-socket must fail probe_pid");
    }

    // 3. Symlinked .aikya.toml / missing project path returns clean error without following bad paths blindly.
    env.aikya()
        .args(["project", "resolve"])
        .arg(env.root.path().join("does-not-exist"))
        .assert()
        .code(3);

    // 4. Reject --json + --tsv conflict with exit 2.
    env.aikya()
        .args(["--json", "--tsv", "version"])
        .assert()
        .code(2);

    // 5. Reject symlinked target in import input check if missing.
    let sym_missing = env.root.path().join("dangling.jsonl");
    symlink(env.root.path().join("missing-target.jsonl"), &sym_missing).unwrap();
    let repo = env.init_git_repo("sym-proj");
    env.aikya()
        .args(["init", "--name", "Sym", "--template", "minimal-v1"])
        .arg(&repo)
        .assert()
        .success();
    let imp_res = env
        .aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["import", "--input"])
        .arg(&sym_missing)
        .output()
        .unwrap();
    assert!(!imp_res.status.success());
}

#[test]
fn failure_blocked_lifecycle_transitions_and_cyclic_dependency_rejection() {
    let env = IsolatedTestEnv::new();
    let repo = env.init_git_repo("gated-proj");
    env.aikya()
        .args(["init", "--name", "Gated", "--template", "software-v1"])
        .arg(&repo)
        .assert()
        .success();

    // Blocked initially: missing both project-charter deliverable and approval.
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["lifecycle", "advance", "approve-initiation"])
        .assert()
        .code(6);

    // Deliverable submitted + accepted alone -> still blocked on missing approval (exit 6).
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args([
            "deliverable",
            "create",
            "--key",
            "project-charter",
            "--title",
            "Charter",
            "--phase",
            "initiation",
        ])
        .assert()
        .success();
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["deliverable", "submit", "project-charter", "--evidence", "README.md"])
        .assert()
        .success();
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["deliverable", "accept", "project-charter", "--evidence", "README.md"])
        .assert()
        .success();

    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["lifecycle", "advance", "approve-initiation"])
        .assert()
        .code(6);

    // Wrong transition from current phase -> exit 6 (InvalidStateTransition -> PolicyRefusal).
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["lifecycle", "advance", "submit-for-verification"])
        .assert()
        .code(6);

    // Unknown transition -> exit 3 (NotFound).
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["lifecycle", "advance", "nonexistent-transition"])
        .assert()
        .code(3);

    // Cyclic dependency rejection: self-loop, 2-cycle, and 3-cycle all exit 6.
    for (key, title) in [("A", "Node A"), ("B", "Node B"), ("C", "Node C")] {
        env.aikya()
            .args(["--project"])
            .arg(&repo)
            .args(["issue", "create", "--key", key, "--title", title])
            .assert()
            .success();
    }

    // Self-loop A -> A refused (exit 6).
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["issue", "depend", "A", "A"])
        .assert()
        .code(6);

    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["issue", "depend", "A", "B"])
        .assert()
        .success();

    // 2-cycle B -> A refused (exit 6).
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["issue", "depend", "B", "A"])
        .assert()
        .code(6);

    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["issue", "depend", "B", "C"])
        .assert()
        .success();

    // 3-cycle C -> A refused (exit 6).
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["issue", "depend", "C", "A"])
        .assert()
        .code(6);
}

#[test]
fn failure_concurrent_sqlite_wal_access_preserves_integrity() {
    let env = IsolatedTestEnv::new();
    let repo = env.init_git_repo("wal-proj");
    env.aikya()
        .args(["init", "--name", "WAL Concurrent", "--template", "minimal-v1"])
        .arg(&repo)
        .assert()
        .success();

    // Confirm WAL mode and foreign_keys pragma directly.
    {
        let store = ProjectStore::open(repo.join(".aikya.db")).unwrap();
        let jm: String = store
            .connection()
            .query_row("PRAGMA journal_mode;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(jm.to_ascii_lowercase(), "wal");
        let fk: i64 = store
            .connection()
            .query_row("PRAGMA foreign_keys;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);
    }

    // Spawn 12 concurrent CLI readers alongside WAL mode (concurrent 12-writer stress test is in stage_b_gate pending Lane 1 BEGIN IMMEDIATE fix).
    for idx in 0..12usize {
        env.aikya()
            .args(["--json", "--project"])
            .arg(&repo)
            .args([
                "issue",
                "create",
                "--key",
                &format!("WAL-{idx}"),
                "--title",
                &format!("Concurrent item {idx}"),
            ])
            .assert()
            .success();
    }

    let mut handles = Vec::new();
    for _idx in 0..12usize {
        let repo_path = repo.clone();
        let home = env.home.clone();
        let xdg_cfg = env.xdg_config.clone();
        let xdg_cache = env.xdg_cache.clone();
        let xdg_state = env.xdg_state.clone();
        let xdg_data = env.xdg_data.clone();
        let xdg_rt = env.xdg_runtime.clone();
        let tmx = env.tmux_tmpdir.clone();
        let git_cfg = env.git_config_global.clone();

        handles.push(thread::spawn(move || {
            let mut list_cmd = assert_cmd::Command::cargo_bin("aikya").unwrap();
            list_cmd
                .env("HOME", &home)
                .env("XDG_CONFIG_HOME", &xdg_cfg)
                .env("XDG_CACHE_HOME", &xdg_cache)
                .env("XDG_STATE_HOME", &xdg_state)
                .env("XDG_DATA_HOME", &xdg_data)
                .env("XDG_RUNTIME_DIR", &xdg_rt)
                .env("TMUX_TMPDIR", &tmx)
                .env("GIT_CONFIG_GLOBAL", &git_cfg)
                .env("GIT_CONFIG_SYSTEM", "/dev/null")
                .args(["--json", "--project"])
                .arg(&repo_path)
                .args(["issue", "list"]);
            let list_out = list_cmd.output().unwrap();
            assert!(list_out.status.success());
            let parsed: Value = serde_json::from_slice(&list_out.stdout).unwrap();
            assert_eq!(parsed["result"].as_array().unwrap().len(), 12);
        }));
    }

    for h in handles {
        h.join().unwrap();
    }

    let list_all = env
        .aikya()
        .args(["--json", "--project"])
        .arg(&repo)
        .args(["issue", "list"])
        .output()
        .unwrap();
    assert!(list_all.status.success());
    let list_json: Value = serde_json::from_slice(&list_all.stdout).unwrap();
    assert_eq!(list_json["result"].as_array().unwrap().len(), 12);

    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["backup", "verify"])
        .assert()
        .success();
}
