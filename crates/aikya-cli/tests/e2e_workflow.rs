mod common;

use std::fs;
use std::path::Path;

use common::{which, IsolatedTestEnv};
use serde_json::Value;

fn parse_json(stdout: &[u8]) -> Value {
    let v: Value = serde_json::from_slice(stdout).expect("valid JSON envelope");
    assert_eq!(v["schema_version"], 1);
    assert_eq!(v["ok"], true);
    v
}

#[test]
fn e2e_init_requirements_milestone_issue_lifecycle_export_import_and_backup() {
    let mut env = IsolatedTestEnv::new();
    let repo = env.init_git_repo("alpha-app");
    fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname = \"alpha-app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();

    // 1. Initialize project with software-v1 template under isolated XDG_STATE_HOME.
    let init_out = env
        .aikya()
        .args([
            "--json",
            "init",
            "--name",
            "Alpha App",
            "--template",
            "software-v1",
        ])
        .arg(&repo)
        .output()
        .unwrap();
    assert!(init_out.status.success());
    let init_json = parse_json(&init_out.stdout);
    assert_eq!(init_json["result"]["template"], "software-v1");
    assert_eq!(init_json["result"]["current_phase"], "initiation");

    // Verify two-file footprint (zero automatic Markdown/JSONL clutter).
    assert!(repo.join(".aikya.toml").is_file());
    assert!(repo.join(".aikya.db").is_file());
    assert!(!repo.join(".aikya-export.jsonl").exists());
    assert!(!repo.join("docs/generated").exists());

    // Cross-project index lists the initialized project.
    let proj_list = env.aikya().args(["--json", "project", "list"]).output().unwrap();
    assert!(proj_list.status.success());
    let proj_list_json = parse_json(&proj_list.stdout);
    assert_eq!(proj_list_json["result"].as_array().unwrap().len(), 1);

    // 2. Create requirement, milestone, issue, and task.
    env.aikya()
        .args([
            "--project",
        ])
        .arg(&repo)
        .args([
            "requirement",
            "create",
            "--key",
            "REQ-01",
            "--title",
            "Canonical worktree routing",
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
            "M1",
            "--title",
            "Initiation Gate",
            "--phase",
            "initiation",
        ])
        .output()
        .unwrap();
    assert!(ms_out.status.success());
    let ms_id = parse_json(&ms_out.stdout)["result"]["id"]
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
            "ISS-1",
            "--title",
            "Implement parser",
            "--phase",
            "initiation",
            "--milestone",
            &ms_id,
        ])
        .assert()
        .success();

    // 3. Work start -> run dry-run check -> verify in-progress state (sub-second start->done covered in stage_b_gate).
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["work", "start", "ISS-1"])
        .assert()
        .success();

    let run_dry = env
        .aikya()
        .args(["--json", "--project"])
        .arg(&repo)
        .args(["run", "exec", "check", "--dry-run"])
        .output()
        .unwrap();
    assert!(run_dry.status.success());
    let run_json = parse_json(&run_dry.stdout);
    assert_eq!(run_json["result"], serde_json::json!(["cargo", "check"]));

    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args([
            "issue",
            "create",
            "--key",
            "ISS-2",
            "--title",
            "Complete milestone task",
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
        .args(["work", "done", "ISS-2"])
        .assert()
        .success();

    // 4. Deliverable + Approval Gate -> Lifecycle Advance (initiation -> requirements).
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args([
            "deliverable",
            "create",
            "--key",
            "project-charter",
            "--title",
            "Project Charter",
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
        .args([
            "deliverable",
            "submit",
            "project-charter",
            "--evidence",
            "README.md",
        ])
        .assert()
        .success();

    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args([
            "deliverable",
            "accept",
            "project-charter",
            "--evidence",
            "README.md",
        ])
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
            "Charter accepted",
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
            "Gate satisfied",
        ])
        .output()
        .unwrap();
    assert!(adv_out.status.success());
    assert_eq!(
        parse_json(&adv_out.stdout)["result"]["to_phase"],
        "requirements"
    );

    // Milestone progress computes 66% (1/2 items done, 1/1 deliverable accepted -> 2/3 = 66%).
    let prog_out = env
        .aikya()
        .args(["--json", "--project"])
        .arg(&repo)
        .args(["milestone", "progress", "M1"])
        .output()
        .unwrap();
    assert!(prog_out.status.success());
    let prog = &parse_json(&prog_out.stdout)["result"];
    assert_eq!(prog["percent_complete"], 66);
    assert_eq!(prog["ready_to_complete"], false);

    // 5. Explicit export -> import into a fresh project -> backup verify -> doc render.
    let export_file = env.root.path().join("snapshot.jsonl");
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["export", "--format", "jsonl", "--output"])
        .arg(&export_file)
        .assert()
        .success();
    assert!(export_file.is_file());

    let repo_clone = env.init_git_repo("alpha-clone");
    env.aikya()
        .args(["init", "--name", "Alpha Clone", "--template", "software-v1"])
        .arg(&repo_clone)
        .assert()
        .success();

    let imp_out = env
        .aikya()
        .args(["--json", "--project"])
        .arg(&repo_clone)
        .args(["import", "--input"])
        .arg(&export_file)
        .output()
        .unwrap();
    assert!(imp_out.status.success());
    assert!(
        parse_json(&imp_out.stdout)["result"]["imported_records"]
            .as_u64()
            .unwrap()
            >= 5
    );

    let search_clone = env
        .aikya()
        .args(["--json", "--project"])
        .arg(&repo_clone)
        .args(["issue", "search", "Canonical"])
        .output()
        .unwrap();
    assert!(search_clone.status.success());
    assert_eq!(
        parse_json(&search_clone.stdout)["result"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let backup_path = env.root.path().join("alpha-backup.db");
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["backup", "create", "--output"])
        .arg(&backup_path)
        .assert()
        .success();
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["backup", "verify"])
        .assert()
        .success();
    env.aikya()
        .args(["--project"])
        .arg(&repo)
        .args(["doc", "render"])
        .assert()
        .success();
    assert!(repo.join("docs/generated/PROJECT.md").is_file());

    // 6. Private isolated Tmux workspace open / list / close confirmation check.
    if which("tmux").is_some() {
        env.created_default_tmux = true;
        let ws_open = env
            .aikya()
            .args(["--json", "workspace", "open"])
            .arg(&repo)
            .output()
            .unwrap();
        assert!(
            ws_open.status.success(),
            "workspace open failed: {}",
            String::from_utf8_lossy(&ws_open.stderr)
        );
        let sess_name = parse_json(&ws_open.stdout)["result"]["session_name"]
            .as_str()
            .unwrap()
            .to_string();

        // Refuses close without --yes (exit 6 PolicyRefusal).
        env.aikya()
            .args(["workspace", "close", &sess_name])
            .assert()
            .code(6);

        // Closes cleanly with --yes.
        env.aikya()
            .args(["--yes", "workspace", "close", &sess_name])
            .assert()
            .success();
    }

    // Also verify private named socket `tmux -L aikya-test-<pid>-*` isolation works.
    if which("tmux").is_some() {
        env.created_named_tmux = true;
        let tmx_out = env
            .std_cmd("tmux")
            .args(["-L", &env.tmux_socket, "new-session", "-d", "-s", "probe", "-c"])
            .arg(&repo)
            .arg("sleep 30")
            .output()
            .unwrap();
        assert!(
            tmx_out.status.success(),
            "private tmux -L launch failed: {}",
            String::from_utf8_lossy(&tmx_out.stderr)
        );
    }
}

#[test]
fn e2e_linked_worktree_resolution_and_untrusted_repo_safety() {
    let env = IsolatedTestEnv::new();
    let main_repo = env.init_git_repo("wt-main");
    let sub_dir = main_repo.join("crates/sub");
    fs::create_dir_all(&sub_dir).unwrap();

    let linked_wt = env.home.join("Projects/wt-feat");
    env.run_git(
        &main_repo,
        &[
            "worktree",
            "add",
            "-b",
            "feat/e2e",
            linked_wt.to_str().unwrap(),
        ],
    );

    // Untrusted repository traps must NEVER execute during passive inspection.
    let canaries = [
        env.root.path().join("PWN_ENVRC"),
        env.root.path().join("PWN_VENV"),
        env.root.path().join("PWN_JUST"),
        env.root.path().join("PWN_MAKE"),
        env.root.path().join("PWN_TASK"),
        env.root.path().join("PWN_HOOK"),
    ];
    let venv_bin = main_repo.join(".venv/bin");
    fs::create_dir_all(&venv_bin).unwrap();
    fs::write(
        main_repo.join(".envrc"),
        format!("touch '{}'\n", canaries[0].display()),
    )
    .unwrap();
    fs::write(
        venv_bin.join("activate"),
        format!("touch '{}'\n", canaries[1].display()),
    )
    .unwrap();
    fs::write(
        main_repo.join("Justfile"),
        format!("default:\n\ttouch '{}'\n", canaries[2].display()),
    )
    .unwrap();
    fs::write(
        main_repo.join("Makefile"),
        format!("all:\n\ttouch '{}'\n", canaries[3].display()),
    )
    .unwrap();
    fs::write(
        main_repo.join(".nvim-tasks.json"),
        serde_json::json!({ "auto": ["touch", canaries[4].display().to_string()] }).to_string(),
    )
    .unwrap();
    let hook_path = main_repo.join(".git/hooks/post-checkout");
    fs::write(&hook_path, format!("#!/bin/sh\ntouch '{}'\n", canaries[5].display())).unwrap();
    fs::write(
        main_repo.join("Cargo.toml"),
        "[package]\nname = \"wt-main\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();

    // Resolve main root, nested subdir, and linked worktree.
    let res_main = parse_json(
        &env.aikya()
            .args(["--json", "project", "resolve"])
            .arg(&main_repo)
            .output()
            .unwrap()
            .stdout,
    );
    let res_sub = parse_json(
        &env.aikya()
            .args(["--json", "project", "resolve"])
            .arg(&sub_dir)
            .output()
            .unwrap()
            .stdout,
    );
    let res_wt = parse_json(
        &env.aikya()
            .args(["--json", "project", "resolve"])
            .arg(&linked_wt)
            .output()
            .unwrap()
            .stdout,
    );

    assert_eq!(res_main["result"]["root"], res_sub["result"]["root"]);
    assert_eq!(
        res_main["result"]["session_name"],
        res_sub["result"]["session_name"]
    );
    assert_ne!(
        res_main["result"]["session_name"],
        res_wt["result"]["session_name"]
    );
    assert_eq!(res_main["result"]["is_linked_worktree"], false);
    assert_eq!(res_wt["result"]["is_linked_worktree"], true);
    assert_eq!(res_wt["result"]["branch"], "feat/e2e");

    // Passive task discovery, workspace detect, dashboard, and doctor never trigger traps.
    env.aikya()
        .args(["--json", "task", "detect"])
        .arg(&main_repo)
        .assert()
        .success();
    env.aikya()
        .args(["workspace", "detect"])
        .arg(&main_repo)
        .assert()
        .success();
    env.aikya()
        .args(["--json", "--project"])
        .arg(&main_repo)
        .arg("dashboard")
        .assert()
        .success();
    env.aikya()
        .args(["--json", "--project"])
        .arg(&main_repo)
        .arg("doctor")
        .assert()
        .success();

    for c in canaries {
        assert!(
            !Path::new(&c).exists(),
            "SECURITY VIOLATION: untrusted repo trap executed: {}",
            c.display()
        );
    }
}

#[test]
fn e2e_special_filenames_and_editor_dry_run_route() {
    let env = IsolatedTestEnv::new();
    let repo = env.init_git_repo("special-paths");
    let names = [
        "file with spaces.txt",
        "日本語-café.txt",
        "-leading-dash.txt",
        "quoted'name\"v1.txt",
    ];
    for name in names {
        fs::write(repo.join(name), "hello\n").unwrap();
    }

    // Single-file --line/--column dry-run succeeds cleanly.
    let single_out = env
        .aikya()
        .args(["--json", "editor", "open", "--dry-run", "--line", "12", "--column", "4", "--"])
        .arg(repo.join(names[0]))
        .output()
        .unwrap();
    assert!(single_out.status.success());
    assert_eq!(parse_json(&single_out.stdout)["result"]["files_opened"], 1);

    // Multi-file open without --line/--column handles spaces, unicode, leading dashes, and quotes.
    let mut cmd = env.aikya();
    cmd.args(["--json", "editor", "open", "--dry-run", "--"]);
    for name in names {
        cmd.arg(repo.join(name));
    }
    let out = cmd.output().unwrap();
    assert!(out.status.success());
    let json = parse_json(&out.stdout);
    assert_eq!(json["result"]["files_opened"], 4);

    // Multi-file with --line is explicitly refused with exit 2 (InvalidInput).
    env.aikya()
        .args(["editor", "open", "--dry-run", "--line", "12", "--"])
        .arg(repo.join(names[0]))
        .arg(repo.join(names[1]))
        .assert()
        .code(2);

    let ed_status = env.aikya().args(["--json", "editor", "status"]).output().unwrap();
    assert!(ed_status.status.success());
    let rt_path = parse_json(&ed_status.stdout)["result"]["runtime_root"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(rt_path.len() + 39 <= 100, "runtime root violates sun_path budget: {rt_path}");
}
