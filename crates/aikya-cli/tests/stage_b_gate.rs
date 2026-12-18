mod common;

use std::thread;

use common::IsolatedTestEnv;
use serde_json::Value;

/// Gate M6 post-Merge-5 Stage B end-to-end walkthrough test.
/// Marked `#[ignore]` pre-Merge-5 while Lanes 1-4 implement `project status`,
/// `project close`, `run verify`, `work start` (worktree + Tmux + Managed Nvim),
/// `editor open` exit 3 semantics, and same-second unique `audit_events.id` /
/// `lh-*` / `app-*` / `wf-*` generation. Un-ignore and execute upon post-M5 rebase.
#[test]
#[ignore = "Awaiting post-Merge-5 rebase for Lane 1-4 Stage B CLI surfaces and ID collision fix"]
fn stage_b_gate_m6_full_walkthrough_after_merge_5() {
    let env = IsolatedTestEnv::new();
    let repo = env.init_git_repo("gate-m6");
    std::fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname = \"gate-m6\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();

    env.aikya()
        .args(["--json", "init", "--name", "Gate M6", "--template", "software-v1"])
        .arg(&repo)
        .assert()
        .success();

    env.aikya()
        .args(["--json", "--project"])
        .arg(&repo)
        .args(["project", "status"])
        .assert()
        .success();

    // Consecutive sub-second work_item and deliverable transitions must not collide on audit_events.id.
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["issue", "create", "--key", "ISS-FAST", "--title", "Sub-second transition"])
        .assert()
        .success();
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["work", "start", "ISS-FAST"])
        .assert()
        .success();
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["work", "done", "ISS-FAST"])
        .assert()
        .success();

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
        .args(["--json", "--project"])
        .arg(&repo)
        .args(["run", "verify"])
        .assert()
        .success();

    env.aikya()
        .args(["--json", "--project"])
        .arg(&repo)
        .args(["project", "close"])
        .assert()
        .success();
}

/// Gate M6 concurrent 12-writer SQLite WAL stress test.
/// Marked `#[ignore]` pre-Merge-5 until Lane 1 switches `migrations.rs` and
/// `project_store.rs` from `BEGIN DEFERRED` to `BEGIN IMMEDIATE` so `busy_timeout = 5000`
/// serializes concurrent CLI writers cleanly.
#[test]
#[ignore = "Awaiting Lane 1 BEGIN IMMEDIATE WAL fix before Merge 1"]
fn stage_b_gate_m6_concurrent_wal_12_writers() {
    let env = IsolatedTestEnv::new();
    let repo = env.init_git_repo("wal-writers");
    env.aikya()
        .args(["init", "--name", "WAL Writers", "--template", "minimal-v1"])
        .arg(&repo)
        .assert()
        .success();

    let mut handles = Vec::new();
    for idx in 0..12usize {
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
            let mut create_cmd = assert_cmd::Command::cargo_bin("aikya").unwrap();
            create_cmd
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
                .args([
                    "issue",
                    "create",
                    "--key",
                    &format!("WALW-{idx}"),
                    "--title",
                    &format!("Concurrent writer {idx}"),
                ]);
            let out = create_cmd.output().unwrap();
            assert!(
                out.status.success(),
                "concurrent writer {idx} failed: stdout={} stderr={}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }));
    }

    for h in handles {
        h.join().unwrap();
    }

    let list_out = env
        .aikya()
        .args(["--json", "--project"])
        .arg(&repo)
        .args(["issue", "list"])
        .output()
        .unwrap();
    assert!(list_out.status.success());
    let parsed: Value = serde_json::from_slice(&list_out.stdout).unwrap();
    assert_eq!(parsed["result"].as_array().unwrap().len(), 12);

    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["backup", "verify"])
        .assert()
        .success();
}
