mod common;

use std::fs;
use std::path::Path;
use std::thread;

use common::{which, IsolatedTestEnv};
use serde_json::Value;

fn parse_ok(stdout: &[u8]) -> Value {
    let parsed: Value = serde_json::from_slice(stdout).expect("valid JSON envelope");
    assert_eq!(parsed["schema_version"], 1);
    assert_eq!(parsed["ok"], true);
    parsed
}

fn seed_rust_crate(repo: &Path, name: &str) {
    fs::write(
        repo.join("Cargo.toml"),
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
    )
    .unwrap();
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(
        repo.join("src/lib.rs"),
        "pub fn add(a: i32, b: i32) -> i32 { a + b }\n#[cfg(test)] mod tests { #[test] fn ok() { assert_eq!(super::add(2, 3), 5); } }\n",
    )
    .unwrap();
}

/// Gate M6 post-Merge-5 Stage B end-to-end walkthrough test:
/// `init` -> `project status` -> requirements -> milestone -> issue -> `work start`
/// (worktree + Tmux + Managed Nvim / absent editor exit 3) -> `run verify` -> deliverable ->
/// approval gate -> `lifecycle advance` -> `export` / `import` -> `project close`.
#[test]
fn stage_b_gate_m6_full_walkthrough_after_merge_5() {
    let mut env = IsolatedTestEnv::new();
    let repo = env.init_git_repo("gate-m6");
    seed_rust_crate(&repo, "gate-m6");
    env.run_git(&repo, &["add", "Cargo.toml", "src/lib.rs"]);
    env.run_git(&repo, &["commit", "-m", "Add tiny Rust crate"]);

    env.aikya()
        .args([
            "--json",
            "init",
            "--name",
            "Gate M6",
            "--template",
            "software-v1",
        ])
        .arg(&repo)
        .assert()
        .success();

    let status_out = env
        .aikya()
        .args(["--json", "--project"])
        .arg(&repo)
        .args(["project", "status"])
        .output()
        .unwrap();
    assert!(status_out.status.success());
    let status_json = parse_ok(&status_out.stdout);
    assert_eq!(status_json["result"]["current_phase"], "initiation");

    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args([
            "requirement",
            "create",
            "--key",
            "REQ-M6",
            "--title",
            "Gate M6 end-to-end contract",
            "--priority",
            "p0",
            "--phase",
            "initiation",
        ])
        .assert()
        .success();

    let ms_out = env
        .aikya()
        .args(["--json", "--project"])
        .arg(&repo)
        .args([
            "milestone",
            "create",
            "--key",
            "M6",
            "--title",
            "Release Readiness",
            "--phase",
            "initiation",
        ])
        .output()
        .unwrap();
    assert!(ms_out.status.success());
    let ms_id = parse_ok(&ms_out.stdout)["result"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args([
            "issue",
            "create",
            "--key",
            "ISS-FAST",
            "--title",
            "Sub-second transition",
            "--phase",
            "initiation",
            "--milestone",
            &ms_id,
        ])
        .assert()
        .success();

    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["issue", "depend", "REQ-M6", "ISS-FAST", "--kind", "relates"])
        .assert()
        .success();

    let has_tmux = which("tmux").is_some();
    if has_tmux {
        env.created_default_tmux = true;
    }

    // Start work in worktree + private Tmux session (initially without Managed Editor to verify exit 3 contract).
    let start_no_ed = env
        .aikya()
        .args(["--json", "--project"])
        .arg(&repo)
        .args(["work", "start", "ISS-FAST", "--no-editor"])
        .output()
        .unwrap();
    assert!(
        start_no_ed.status.success(),
        "work start failed: {}",
        String::from_utf8_lossy(&start_no_ed.stderr)
    );
    let start_json = parse_ok(&start_no_ed.stdout);
    assert_eq!(start_json["result"]["worktree_created"], true);
    let wt_path = start_json["result"]["worktree_path"].as_str().unwrap();
    assert!(Path::new(wt_path).is_dir());

    if has_tmux {
        let sess_name = start_json["result"]["session_name"]
            .as_str()
            .expect("tmux session name returned")
            .to_string();
        // Absent Managed Editor without --create / --fallback MUST return exit 3 (NotFound).
        env.aikya()
            .args([
                "editor",
                "open",
                "--session-name",
                &sess_name,
                "--",
            ])
            .arg(repo.join("README.md"))
            .assert()
            .code(3);
    }

    // Second issue starts with full tmux + Managed Nvim wiring when host provides them.
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args([
            "issue",
            "create",
            "--key",
            "ISS-FULL",
            "--title",
            "Managed editor routing",
            "--phase",
            "initiation",
            "--milestone",
            &ms_id,
        ])
        .assert()
        .success();

    let start_full = env
        .aikya()
        .args(["--json", "--project"])
        .arg(&repo)
        .args(["work", "start", "ISS-FULL"])
        .output()
        .unwrap();
    assert!(
        start_full.status.success(),
        "full work start failed: {}",
        String::from_utf8_lossy(&start_full.stderr)
    );
    let start_full_json = parse_ok(&start_full.stdout);
    if has_tmux && which("nvim").is_some() {
        let sock_str = start_full_json["result"]["editor_socket"]
            .as_str()
            .expect("managed nvim socket allocated on work start");
        assert!(Path::new(sock_str).exists(), "missing nvim socket {sock_str}");
    }

    // Consecutive sub-second work_item transitions must not collide on audit_events.id.
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["work", "done", "ISS-FAST"])
        .assert()
        .success();
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["work", "done", "ISS-FULL"])
        .assert()
        .success();

    // Verify run executes checks/tests via safe Process Runner without network.
    let verify_out = env
        .aikya()
        .args(["--json", "--project"])
        .arg(&repo)
        .args(["run", "verify", "--work-item", "ISS-FULL"])
        .output()
        .unwrap();
    assert!(
        verify_out.status.success(),
        "run verify failed: {}",
        String::from_utf8_lossy(&verify_out.stderr)
    );
    let execs = parse_ok(&verify_out.stdout)["result"]["executions"]
        .as_array()
        .unwrap()
        .clone();
    assert!(!execs.is_empty());
    assert!(
        execs.iter().all(|e| e["status"] == "succeeded"),
        "expected all run verify executions to succeed, got: {execs:?}"
    );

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
            "--milestone",
            &ms_id,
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
        .args([
            "approval",
            "record",
            "--target-type",
            "lifecycle_transition",
            "--target-id",
            "approve-initiation",
            "--decision",
            "approved",
            "--actor",
            "maintainer",
            "--rationale",
            "Gate M6 initiation signed",
        ])
        .assert()
        .success();

    let adv_out = env
        .aikya()
        .args(["--json", "--project"])
        .arg(&repo)
        .args([
            "lifecycle",
            "advance",
            "approve-initiation",
            "--actor",
            "maintainer",
            "--rationale",
            "Advance initiation -> requirements",
        ])
        .output()
        .unwrap();
    assert!(adv_out.status.success());
    assert_eq!(parse_ok(&adv_out.stdout)["result"]["to_phase"], "requirements");

    // Export snapshot and import into a second repository cleanly.
    let snap = env.root.path().join("m6-export.jsonl");
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["export", "--format", "jsonl", "--output"])
        .arg(&snap)
        .assert()
        .success();

    let import_repo = env.init_git_repo("gate-m6-import");
    env.aikya()
        .args(["init", "--name", "Gate M6 Import", "--template", "software-v1"])
        .arg(&import_repo)
        .assert()
        .success();
    env.aikya()
        .args(["--project"])
        .arg(&import_repo)
        .args(["import", "--input"])
        .arg(&snap)
        .assert()
        .success();

    // Closing non-terminal `software-v1` phase without direct terminal transition is refused (exit 6).
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["project", "close"])
        .assert()
        .code(6);

    // Full `project close` workflow on `minimal-v1` (active -> completed after deliverable + closed work items).
    let close_repo = env.init_git_repo("gate-m6-close");
    env.aikya()
        .args(["init", "--name", "Gate M6 Close", "--template", "minimal-v1"])
        .arg(&close_repo)
        .assert()
        .success();
    env.aikya()
        .args(["--project"])
        .arg(&close_repo)
        .args(["issue", "create", "--key", "C-1", "--title", "Closeable task"])
        .assert()
        .success();
    env.aikya()
        .args(["--project"])
        .arg(&close_repo)
        .args(["work", "done", "C-1"])
        .assert()
        .success();
    env.aikya()
        .args(["--project"])
        .arg(&close_repo)
        .args([
            "deliverable",
            "create",
            "--key",
            "summary-note",
            "--title",
            "Closure Summary",
            "--phase",
            "active",
        ])
        .assert()
        .success();
    env.aikya()
        .args(["--project"])
        .arg(&close_repo)
        .args(["deliverable", "submit", "summary-note", "--evidence", "README.md"])
        .assert()
        .success();
    env.aikya()
        .args(["--project"])
        .arg(&close_repo)
        .args(["deliverable", "accept", "summary-note", "--evidence", "README.md"])
        .assert()
        .success();

    let close_out = env
        .aikya()
        .args(["--json", "--project"])
        .arg(&close_repo)
        .args(["project", "close"])
        .output()
        .unwrap();
    assert!(
        close_out.status.success(),
        "project close failed: {}",
        String::from_utf8_lossy(&close_out.stderr)
    );
    assert_eq!(parse_ok(&close_out.stdout)["result"]["to_phase"], "completed");
}

/// Gate M6 concurrent 12-writer SQLite WAL stress test.
/// Verifies `BEGIN IMMEDIATE` + `busy_timeout = 5000` serializes 12 concurrent CLI writers cleanly.
#[test]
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
