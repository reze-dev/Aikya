use assert_cmd::Command;
use serde_json::Value;
use tempfile::tempdir;

#[test]
fn cli_init_lifecycle_issue_fts_backup_and_json_envelope_work() {
    let dir = tempdir().unwrap();
    let state_dir = tempdir().unwrap();

    // 1. aikya version --json
    let out = Command::cargo_bin("aikya")
        .unwrap()
        .args(["--json", "version"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["schema_version"], 1);
    assert_eq!(v["ok"], true);
    assert_eq!(v["result"]["manifest_schema_version"], 1);

    // 2. aikya init
    Command::cargo_bin("aikya")
        .unwrap()
        .env("XDG_STATE_HOME", state_dir.path())
        .args([
            "--json",
            "init",
            "--name",
            "Demo Project",
            "--template",
            "minimal-v1",
        ])
        .arg(dir.path())
        .assert()
        .success();

    assert!(dir.path().join(".aikya.toml").is_file());
    assert!(dir.path().join(".aikya.db").is_file());

    // 3. aikya config validate
    Command::cargo_bin("aikya")
        .unwrap()
        .args(["--project"])
        .arg(dir.path())
        .args(["config", "validate"])
        .assert()
        .success();

    // 4. Create issues + search via FTS5 + reject cycle with exit code 6
    Command::cargo_bin("aikya")
        .unwrap()
        .args(["--project"])
        .arg(dir.path())
        .args(["issue", "create", "--key", "ISS-1", "--title", "Parser alignment"])
        .assert()
        .success();

    Command::cargo_bin("aikya")
        .unwrap()
        .args(["--project"])
        .arg(dir.path())
        .args(["issue", "create", "--key", "ISS-2", "--title", "Storage audit"])
        .assert()
        .success();

    let search_out = Command::cargo_bin("aikya")
        .unwrap()
        .args(["--json", "--project"])
        .arg(dir.path())
        .args(["issue", "search", "Parser"])
        .output()
        .unwrap();
    assert!(search_out.status.success());
    let search_json: Value = serde_json::from_slice(&search_out.stdout).unwrap();
    assert_eq!(search_json["result"].as_array().unwrap().len(), 1);

    Command::cargo_bin("aikya")
        .unwrap()
        .args(["--project"])
        .arg(dir.path())
        .args(["issue", "depend", "ISS-1", "ISS-2"])
        .assert()
        .success();

    // Adding cycle ISS-2 -> ISS-1 must exit 6 (PolicyRefusal).
    Command::cargo_bin("aikya")
        .unwrap()
        .args(["--project"])
        .arg(dir.path())
        .args(["issue", "depend", "ISS-2", "ISS-1"])
        .assert()
        .code(6);

    // 5. Lifecycle gate failure returns exit 6 when open items exist.
    Command::cargo_bin("aikya")
        .unwrap()
        .args(["--project"])
        .arg(dir.path())
        .args(["lifecycle", "advance", "active-to-completed"])
        .assert()
        .code(6);

    // 6. Export JSONL and verify backup.
    let backup_file = dir.path().join("backup.db");
    Command::cargo_bin("aikya")
        .unwrap()
        .args(["--project"])
        .arg(dir.path())
        .args(["backup", "create", "--output"])
        .arg(&backup_file)
        .assert()
        .success();
    assert!(backup_file.is_file());

    // 7. Completions for fish and bash emit non-empty output.
    let fish = Command::cargo_bin("aikya")
        .unwrap()
        .args(["completion", "fish"])
        .output()
        .unwrap();
    assert!(fish.status.success());
    assert!(!fish.stdout.is_empty());

    let bash = Command::cargo_bin("aikya")
        .unwrap()
        .args(["completion", "bash"])
        .output()
        .unwrap();
    assert!(bash.status.success());
    assert!(!bash.stdout.is_empty());

    // 8. Templates, doctor, dashboard, export/doc render, and exit codes.
    let tpl_out = Command::cargo_bin("aikya")
        .unwrap()
        .args(["--json", "template", "show", "software-v1"])
        .output()
        .unwrap();
    assert!(tpl_out.status.success());
    let tpl_json: Value = serde_json::from_slice(&tpl_out.stdout).unwrap();
    assert_eq!(tpl_json["result"]["phases"].as_array().unwrap().len(), 11);

    Command::cargo_bin("aikya")
        .unwrap()
        .args(["--json", "--project"])
        .arg(dir.path())
        .args(["dashboard"])
        .assert()
        .success();

    Command::cargo_bin("aikya")
        .unwrap()
        .args(["--json", "--project"])
        .arg(dir.path())
        .args(["doctor"])
        .assert()
        .success();

    Command::cargo_bin("aikya")
        .unwrap()
        .args(["--project"])
        .arg(dir.path())
        .args(["doc", "render"])
        .assert()
        .success();
    assert!(dir.path().join("docs/generated/PROJECT.md").is_file());

    // Missing work item returns exit 3.
    Command::cargo_bin("aikya")
        .unwrap()
        .args(["--project"])
        .arg(dir.path())
        .args(["issue", "show", "NOPE-999"])
        .assert()
        .code(3);
}

#[test]
fn cli_help_strings_follow_ste_style_constraints() {
    let help = Command::cargo_bin("aikya")
        .unwrap()
        .arg("--help")
        .output()
        .unwrap();
    assert!(help.status.success());
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(!text.contains(';'), "CLI help must not contain semicolons");
    for contraction in ["don't", "can't", "won't", "isn't", "aren't", "doesn't"] {
        assert!(
            !text.to_ascii_lowercase().contains(contraction),
            "CLI help contains contraction `{contraction}`"
        );
    }
}
