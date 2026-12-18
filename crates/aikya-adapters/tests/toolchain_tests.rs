use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::{Mutex, OnceLock};

use aikya_adapters::project::{
    canonicalize_physical, detect_markers, detect_untrusted_files, find_project_root, reject_symlink,
    resolve_project, resolve_project_with_runner,
};
use aikya_adapters::toolchains::{
    adapter_for, detect_toolchain_availability, detect_toolchains, discover_all_tasks,
    verify_actions_for, CppAdapter, CppBackend, GoAdapter, PythonAdapter, RustAdapter,
    ToolchainAction, ToolchainAdapter, ZigAdapter,
};
use aikya_adapters::{AdapterError, MockProcessRunner, ProcessRunner, StdProcessRunner};
use aikya_domain::{ToolchainKind, WorkflowKind};
use tempfile::tempdir;

fn env_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

struct ScopedEnv {
    key: &'static str,
    prev: Option<OsString>,
}

impl ScopedEnv {
    fn set(key: &'static str, val: &Path) -> Self {
        let prev = std::env::var_os(key);
        std::env::set_var(key, val);
        Self { key, prev }
    }
}

impl Drop for ScopedEnv {
    fn drop(&mut self) {
        match &self.prev {
            Some(v) => std::env::set_var(self.key, v),
            None => std::env::remove_var(self.key),
        }
    }
}

fn init_git_repo(dir: &Path) {
    let status = Command::new("git")
        .args(["init", "-q"])
        .arg(dir)
        .status()
        .expect("git init");
    assert!(status.success());

    let commit_status = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=AIKYA Test",
            "-c",
            "user.email=test@aikya.invalid",
            "-c",
            "core.hooksPath=/dev/null",
            "commit",
            "--allow-empty",
            "-qm",
            "init",
            "--no-gpg-sign",
        ])
        .status()
        .expect("git commit");
    assert!(commit_status.success());
}

#[test]
fn all_five_adapters_construct_init_and_action_argv_safely() {
    let dir = tempdir().unwrap();
    let proj = dir.path().join("my proj 日本語");
    fs::create_dir_all(&proj).unwrap();

    let rust = RustAdapter;
    let zig = ZigAdapter;
    let go = GoAdapter;
    let cpp = CppAdapter;
    let py = PythonAdapter;

    assert!(!rust.is_provisional());
    assert!(!zig.is_provisional());
    assert!(!go.is_provisional());
    assert!(cpp.is_provisional());
    assert!(!py.is_provisional());

    assert_eq!(
        rust.init_command(&proj, Some("Demo App")).unwrap().argv_strings(),
        vec!["cargo", "init", "--name", "demo-app"]
    );
    assert_eq!(
        zig.init_command(&proj, None).unwrap().argv_strings(),
        vec!["zig", "init"]
    );
    assert_eq!(
        go.init_command(&proj, Some("--bad-name")).unwrap().argv_strings(),
        vec!["go", "mod", "init", "bad-name"]
    );
    assert_eq!(
        cpp.init_command(&proj, Some("日本語")).unwrap().argv_strings(),
        vec!["xmake", "create", "-y", "-f", "-P", ".", "project"]
    );
    assert_eq!(
        py.init_command(&proj, Some("123app")).unwrap().argv_strings(),
        vec!["uv", "init", "--name", "p-123app"]
    );

    // Go run and doc target single package "." instead of "./...".
    assert_eq!(
        go.build_command(&proj, ToolchainAction::Run, None, &["--flag".to_string()])
            .unwrap()
            .argv_strings(),
        vec!["go", "run", ".", "--flag"]
    );
    assert_eq!(
        go.build_command(&proj, ToolchainAction::Doc, None, &[])
            .unwrap()
            .argv_strings(),
        vec!["go", "doc", "."]
    );

    // Verify all 7 actions succeed for non-provisional adapters and reject option-like targets / NUL.
    for kind in [
        ToolchainKind::Rust,
        ToolchainKind::Zig,
        ToolchainKind::Go,
        ToolchainKind::Python,
    ] {
        let adapter = adapter_for(kind).unwrap();
        for action in [
            ToolchainAction::Build,
            ToolchainAction::Test,
            ToolchainAction::Check,
            ToolchainAction::Lint,
            ToolchainAction::Format,
            ToolchainAction::Run,
            ToolchainAction::Doc,
        ] {
            let spec = adapter.build_command(&proj, action, None, &[]).unwrap();
            assert_eq!(spec.cwd.as_deref(), Some(proj.as_path()));
            assert!(adapter.build_command(&proj, action, Some("-evil"), &[]).is_err());
            assert!(adapter
                .build_command(&proj, action, None, &["bad\0arg".to_string()])
                .is_err());
        }
    }
}

#[test]
fn cpp_adapter_fixes_d08_for_xmake_cmake_meson_and_compile_commands() {
    let base = tempdir().unwrap();

    // 1. CMake unconfigured: only emits complete configure command, no broken gdb/format/run.
    let cmake_dir = base.path().join("cmake_proj");
    fs::create_dir_all(&cmake_dir).unwrap();
    fs::write(cmake_dir.join("CMakeLists.txt"), "cmake_minimum_required(VERSION 3.20)\n").unwrap();
    assert_eq!(CppAdapter::detect_backend(&cmake_dir), Some(CppBackend::Cmake));
    assert_eq!(CppAdapter.active_binary(&cmake_dir), "cmake");

    let tasks = CppAdapter.discover_tasks(&cmake_dir).unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].id, "cpp:cmake:configure");
    assert_eq!(tasks[0].workflow_kind, WorkflowKind::Check);
    assert_eq!(tasks[0].argv, vec!["cmake", "-S", ".", "-B", "build"]);
    assert!(CppAdapter
        .build_command(&cmake_dir, ToolchainAction::Build, None, &[])
        .is_err());
    assert!(CppAdapter
        .build_command(&cmake_dir, ToolchainAction::Run, None, &[])
        .is_err());

    // Once configured (`build/CMakeCache.txt`), CMake exposes build and test.
    fs::create_dir_all(cmake_dir.join("build")).unwrap();
    fs::write(cmake_dir.join("build/CMakeCache.txt"), "").unwrap();
    let cfg_tasks = CppAdapter.discover_tasks(&cmake_dir).unwrap();
    assert_eq!(cfg_tasks.len(), 3);
    assert!(cfg_tasks.iter().any(|t| t.id == "cpp:cmake:build"));
    assert!(cfg_tasks.iter().any(|t| t.id == "cpp:cmake:test"));
    assert_eq!(
        CppAdapter
            .build_command(&cmake_dir, ToolchainAction::Build, Some("mybin"), &[])
            .unwrap()
            .argv_strings(),
        vec!["cmake", "--build", "build", "--target", "mybin"]
    );

    // 2. Meson unconfigured -> configured.
    let meson_dir = base.path().join("meson_proj");
    fs::create_dir_all(&meson_dir).unwrap();
    fs::write(meson_dir.join("meson.build"), "project('demo', 'cpp')\n").unwrap();
    assert_eq!(CppAdapter::detect_backend(&meson_dir), Some(CppBackend::Meson));
    assert_eq!(CppAdapter.active_binary(&meson_dir), "meson");
    let meson_tasks = CppAdapter.discover_tasks(&meson_dir).unwrap();
    assert_eq!(meson_tasks.len(), 1);
    assert_eq!(meson_tasks[0].id, "cpp:meson:setup");
    fs::create_dir_all(meson_dir.join("build")).unwrap();
    fs::write(meson_dir.join("build/build.ninja"), "").unwrap();
    let meson_cfg_tasks = CppAdapter.discover_tasks(&meson_dir).unwrap();
    assert!(meson_cfg_tasks.iter().any(|t| t.id == "cpp:meson:build"));
    assert!(meson_cfg_tasks.iter().any(|t| t.id == "cpp:meson:test"));

    // 3. compile_commands.json alone detects Cpp passively with zero fabricated commands.
    let cc_dir = base.path().join("cc_only");
    fs::create_dir_all(&cc_dir).unwrap();
    fs::write(cc_dir.join("compile_commands.json"), "[]\n").unwrap();
    assert!(CppAdapter.detect(&cc_dir));
    assert!(CppAdapter.discover_tasks(&cc_dir).unwrap().is_empty());
    assert!(verify_actions_for(ToolchainKind::Cpp, &cc_dir).is_empty());
}

#[test]
fn project_resolution_handles_multi_lang_worktrees_symlinks_unicode_and_home_boundary() {
    let _guard = env_lock().lock().unwrap();
    let base = tempdir().unwrap();
    let fake_home = base.path().join("home");
    fs::create_dir_all(&fake_home).unwrap();
    let _home = ScopedEnv::set("HOME", &fake_home);

    // Put git + Cargo.toml inside fake $HOME to ensure upward walk never crosses $HOME.
    init_git_repo(&fake_home);
    fs::write(fake_home.join("Cargo.toml"), "[package]\nname='home'\n").unwrap();
    let plain_deep = fake_home.join("plain_repo/deep");
    fs::create_dir_all(&plain_deep).unwrap();
    let plain_res = resolve_project(&plain_deep).unwrap();
    assert_eq!(plain_res.root, canonicalize_physical(&plain_deep).unwrap());
    assert!(plain_res.toolchains.is_empty());
    assert!(!plain_res.is_git);

    // Create multi-language git repo with spaces and Unicode in path.
    let repo = base.path().join("multi repo 日本語");
    let sub = repo.join("crates/app/src");
    fs::create_dir_all(&sub).unwrap();
    init_git_repo(&repo);
    fs::write(repo.join("Cargo.toml"), "[package]\nname='app'\n").unwrap();
    fs::write(repo.join("build.zig.zon"), ".{}\n").unwrap();
    fs::write(repo.join("go.mod"), "module example.com/app\n").unwrap();
    fs::write(repo.join("CMakeLists.txt"), "project(app)\n").unwrap();
    fs::write(repo.join("uv.lock"), "").unwrap();

    // Symlinked directory resolves to the exact same physical root.
    let symlink_dir = base.path().join("repo-link");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&repo, &symlink_dir).unwrap();

    let from_sub = resolve_project(&sub).unwrap();
    let from_link = resolve_project(&symlink_dir.join("crates/app/src")).unwrap();
    assert_eq!(from_sub.root, canonicalize_physical(&repo).unwrap());
    assert_eq!(from_sub.root, from_link.root);
    assert!(from_sub.is_git);
    assert_eq!(
        from_sub.toolchains,
        vec![
            ToolchainKind::Rust,
            ToolchainKind::Zig,
            ToolchainKind::Go,
            ToolchainKind::Cpp,
            ToolchainKind::Python,
        ]
    );
    assert_eq!(detect_toolchains(&repo), from_sub.toolchains);
    assert!(!detect_markers(&repo).is_empty());

    // Linked git worktree resolves to its own distinct physical root and marks is_linked_worktree.
    let wt_dir = base.path().join("wt feat");
    let wt_status = Command::new("git")
        .current_dir(&repo)
        .args(["worktree", "add", "-b", "feat/lane2"])
        .arg(&wt_dir)
        .status()
        .expect("git worktree add");
    assert!(wt_status.success());

    let wt_sub = wt_dir.join("crates/app");
    fs::create_dir_all(&wt_sub).unwrap();
    let wt_res = resolve_project(&wt_sub).unwrap();
    assert_eq!(wt_res.root, canonicalize_physical(&wt_dir).unwrap());
    assert_ne!(wt_res.root, from_sub.root);
    assert!(wt_res.worktree.as_ref().unwrap().is_linked_worktree);
    assert_eq!(
        wt_res.worktree.as_ref().unwrap().branch.as_deref(),
        Some("feat/lane2")
    );

    // Non-existent path returns AdapterError::NotFound.
    let missing = find_project_root(&base.path().join("does-not-exist")).unwrap_err();
    assert!(matches!(missing, AdapterError::NotFound(_)));
}

#[test]
fn non_git_workspace_and_monorepo_subdir_resolution_work() {
    let _guard = env_lock().lock().unwrap();
    let base = tempdir().unwrap();

    // Non-git Cargo workspace root resolution.
    let ws = base.path().join("ws_no_git");
    let member_src = ws.join("crates/m1/src");
    fs::create_dir_all(&member_src).unwrap();
    fs::write(ws.join("Cargo.toml"), "[workspace]\nmembers=['crates/m1']\n").unwrap();
    fs::write(ws.join("crates/m1/Cargo.toml"), "[package]\nname='m1'\n").unwrap();
    assert_eq!(
        find_project_root(&member_src).unwrap(),
        canonicalize_physical(&ws).unwrap()
    );

    // Monorepo git root without root markers resolves subproject manifest_root cleanly.
    let mono = base.path().join("mono");
    let py_svc = mono.join("services/py/pkg");
    fs::create_dir_all(&py_svc).unwrap();
    init_git_repo(&mono);
    fs::write(
        mono.join("services/py/pyproject.toml"),
        "[project]\nname='svc'\n",
    )
    .unwrap();
    let mono_res = resolve_project(&py_svc).unwrap();
    assert_eq!(mono_res.root, canonicalize_physical(&mono).unwrap());
    assert_eq!(
        mono_res.manifest_root,
        canonicalize_physical(&mono.join("services/py")).unwrap()
    );
    assert_eq!(mono_res.toolchains, vec![ToolchainKind::Python]);
}

#[test]
fn passive_discovery_never_executes_untrusted_sentinels_and_handles_missing_binaries() {
    let _guard = env_lock().lock().unwrap();
    let base = tempdir().unwrap();
    let empty_bin = base.path().join("empty-bin");
    fs::create_dir_all(&empty_bin).unwrap();
    let _path = ScopedEnv::set("PATH", &empty_bin);

    let repo = base.path().join("untrusted_repo");
    fs::create_dir_all(repo.join(".venv/bin")).unwrap();
    fs::create_dir_all(repo.join(".git/hooks")).unwrap();
    fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(repo.join("Cargo.toml"), "[package]\nname='trap'\n").unwrap();
    fs::write(repo.join("requirements.txt"), "pytest\n").unwrap();

    let canary = base.path().join("CANARY_RAN");
    let script = format!("#!/bin/sh\ntouch '{}'\n", canary.display());
    for trap_rel in [
        ".envrc",
        ".venv/bin/activate",
        ".venv/bin/activate.fish",
        "Justfile",
        "Makefile",
        ".git/hooks/pre-commit",
    ] {
        let p = repo.join(trap_rel);
        fs::write(&p, &script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o755));
        }
    }
    fs::write(
        repo.join(".nvim-tasks.json"),
        format!("{{\"auto\":[\"touch\",\"{}\"]}}", canary.display()),
    )
    .unwrap();

    // Passive resolution still succeeds even with git + cargo + uv absent from PATH.
    let res = resolve_project_with_runner(&repo, &MockProcessRunner::new()).unwrap();
    assert!(res.is_git);
    assert_eq!(res.toolchains, vec![ToolchainKind::Rust, ToolchainKind::Python]);
    assert!(!res.tasks.is_empty());
    assert!(res.untrusted_files.contains(&".envrc".to_string()));
    assert!(res.untrusted_files.contains(&"Justfile".to_string()));
    assert!(res.untrusted_files.contains(&"Makefile".to_string()));
    assert!(res.untrusted_files.contains(&".nvim-tasks.json".to_string()));
    assert_eq!(
        detect_untrusted_files(&repo).len(),
        res.untrusted_files.len()
    );

    // Missing binaries report available=false without error.
    let avail = detect_toolchain_availability(&repo);
    assert!(avail.iter().all(|a| !a.available));

    // Executing when binary is missing returns CapabilityMissing cleanly.
    let spec = RustAdapter
        .build_command(&repo, ToolchainAction::Check, None, &[])
        .unwrap();
    let err = StdProcessRunner.run(&spec).unwrap_err();
    assert!(matches!(err, AdapterError::CapabilityMissing(_)));

    // Zero untrusted sentinel scripts ran.
    assert!(!canary.exists());

    // Symlink refusal check.
    let target = base.path().join("real");
    fs::write(&target, "data").unwrap();
    let sym = repo.join(".aikya.db");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &sym).unwrap();
    assert!(matches!(
        reject_symlink(&sym).unwrap_err(),
        AdapterError::PolicyRefusal(_)
    ));

    let _ = discover_all_tasks(&repo).unwrap();
}

#[test]
fn init_scaffolding_delegates_cleanly_when_tools_are_installed() {
    let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
    let base = tempdir().unwrap();
    let runner = StdProcessRunner;

    let cases: &[(ToolchainKind, &str, &str)] = &[
        (ToolchainKind::Rust, "cargo", "Cargo.toml"),
        (ToolchainKind::Zig, "zig", "build.zig"),
        (ToolchainKind::Go, "go", "go.mod"),
        (ToolchainKind::Cpp, "xmake", "xmake.lua"),
        (ToolchainKind::Python, "uv", "pyproject.toml"),
    ];

    for (kind, bin, marker) in cases {
        if aikya_adapters::find_in_path(bin).is_none() {
            continue;
        }
        let proj = base.path().join(format!("scaffold {}", kind.as_str()));
        fs::create_dir_all(&proj).unwrap();
        let adapter = adapter_for(*kind).unwrap();
        assert!(!adapter.detect(&proj));
        let spec = adapter.init_command(&proj, Some("demo_proj")).unwrap();
        let out = runner.run(&spec).unwrap();
        assert!(
            out.success(),
            "{bin} init failed: stdout={} stderr={}",
            out.stdout_lossy(),
            out.stderr_lossy()
        );
        assert!(
            proj.join(marker).is_file(),
            "{bin} init did not create {marker}"
        );
        assert!(adapter.detect(&proj));
    }
}
