use std::path::Path;
use std::time::Duration;

use aikya_adapters::{
    adapter_for, detect_toolchains, discover_all_tasks, parse_status_porcelain_z,
    parse_worktree_porcelain_z, runway_session_name, session_name_for, CapabilityDetector,
    CliGitAdapter, CliTmuxAdapter, GitAdapter, MockProcessRunner, ProcessRunner, ProcessSpec,
    RuntimeRoot, StdProcessRunner, TmuxAdapter, ToolchainAction, MAX_SUN_PATH_BYTES,
};
use aikya_domain::ToolchainKind;
use tempfile::tempdir;

#[test]
fn process_spec_rejects_nul_bytes_and_std_runner_runs_direct_argv() {
    let bad = ProcessSpec::new("git").arg("status\0--evil");
    assert!(bad.validate().is_err());

    let runner = StdProcessRunner;
    let spec = ProcessSpec::new("git").arg("--version");
    let out = runner.run(&spec).unwrap();
    assert!(out.success());
    assert!(out.stdout_lossy().contains("git version"));
}

#[test]
fn capability_detector_finds_host_tools() {
    let runner = StdProcessRunner;
    let detector = CapabilityDetector::new(&runner);
    let caps = detector.probe_all();
    let git_cap = caps.iter().find(|c| c.name == "git").unwrap();
    assert!(git_cap.available);
    assert!(git_cap.path.is_some());
}

#[test]
fn toolchain_adapters_detect_and_construct_safe_argv() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("Cargo.toml"), "[package]\nname='x'\n").unwrap();
    std::fs::write(dir.path().join("build.zig"), "").unwrap();
    std::fs::write(dir.path().join("go.mod"), "module x\n").unwrap();
    std::fs::write(dir.path().join("xmake.lua"), "").unwrap();
    std::fs::write(dir.path().join("pyproject.toml"), "[project]\nname='x'\n").unwrap();

    let detected = detect_toolchains(dir.path());
    assert_eq!(
        detected,
        vec![
            ToolchainKind::Rust,
            ToolchainKind::Zig,
            ToolchainKind::Go,
            ToolchainKind::Cpp,
            ToolchainKind::Python,
        ]
    );

    let tasks = discover_all_tasks(dir.path()).unwrap();
    assert!(tasks.iter().any(|t| t.id == "rust:test"));
    assert!(tasks.iter().any(|t| t.id == "zig:test"));
    assert!(tasks.iter().any(|t| t.id == "go:test"));
    assert!(tasks.iter().any(|t| t.id == "cpp:build"));
    assert!(tasks.iter().any(|t| t.id == "python:test"));

    let rust = adapter_for(ToolchainKind::Rust).unwrap();
    assert_eq!(rust.primary_binary(), "cargo");
    let spec = rust
        .build_command(dir.path(), ToolchainAction::Test, Some("aikya-domain"), &[])
        .unwrap();
    assert_eq!(spec.argv_strings(), vec!["cargo", "test", "-p", "aikya-domain"]);

    let cpp = adapter_for(ToolchainKind::Cpp).unwrap();
    assert_eq!(cpp.primary_binary(), "xmake");

    // Reject option-like target names.
    assert!(rust
        .build_command(dir.path(), ToolchainAction::Test, Some("--evil"), &[])
        .is_err());
}

#[test]
fn git_porcelain_z_preserves_arrow_and_spaces_verbatim() {
    let raw = b" M docs/my file -> notes.md\0R  new name.txt\0old name.txt\0";
    let entries = parse_status_porcelain_z(raw);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].path, "docs/my file -> notes.md");
    assert_eq!(entries[1].path, "new name.txt");
    assert_eq!(entries[1].orig_path.as_deref(), Some("old name.txt"));

    let wt_raw = b"worktree /tmp/repo\0HEAD abc123\0branch refs/heads/main\0\0";
    let wts = parse_worktree_porcelain_z(wt_raw);
    assert_eq!(wts.len(), 1);
    assert_eq!(wts[0].branch.as_deref(), Some("main"));

    let mock = MockProcessRunner::new();
    mock.push_ok(b"/tmp/repo\n.git\n.git\nmain\n".to_vec());
    mock.push_ok(b"deadbeef\n".to_vec());
    let git = CliGitAdapter::new(&mock);
    let info = git.resolve_worktree(Path::new("/tmp/repo")).unwrap();
    assert!(!info.is_linked_worktree);
    assert_eq!(info.branch.as_deref(), Some("main"));
    assert_eq!(info.head_oid.as_deref(), Some("deadbeef"));
}

#[test]
fn tmux_and_runtime_root_contracts_match_spec() {
    let name = session_name_for(Path::new("/home/user/my.proj:v1"));
    assert!(name.starts_with("my-proj-v1-"));
    let runway = runway_session_name(Path::new("/home/user"));
    assert!(runway.starts_with("runway-"));

    let mock = MockProcessRunner::new();
    mock.push_ok(
        "$1\x1eaikya-123456\x1e/tmp/aikya\x1e2\x1e1\x1e/tmp/aikya\x1eaikya\x1emain\x1emain\n"
            .as_bytes()
            .to_vec(),
    );
    let tmux = CliTmuxAdapter::new(&mock);
    let sessions = tmux.list_sessions().unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].name, "aikya-123456");
    assert_eq!(sessions[0].git_branch.as_deref(), Some("main"));

    let long_xdg = Path::new("/run/user/very_long_directory_name_exceeding_fifty_five_bytes_limit");
    let root = RuntimeRoot::resolve(1000, Some(long_xdg), Some(Path::new("/tmp")));
    assert_eq!(root.path, Path::new("/tmp/ak-1000/ak"));

    let ok_sock = root.path.join("ed/12345678/nvim-managed-abcdef01.sock");
    assert!(ok_sock.to_string_lossy().len() <= MAX_SUN_PATH_BYTES);
    assert!(root.validate_socket_path(&ok_sock).is_ok());

    let long_sock_str = "/tmp/".repeat(30);
    let too_long_sock = Path::new(&long_sock_str);
    assert!(root.validate_socket_path(too_long_sock).is_err());

    let _ = Duration::from_millis(1);
}
