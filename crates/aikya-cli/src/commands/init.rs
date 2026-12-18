use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use aikya_adapters::project::{canonicalize_physical, reject_symlink};
use aikya_adapters::toolchains::{adapter_for, safe_package_name};
use aikya_adapters::{detect_toolchains, AdapterError, ProcessRunner, StdProcessRunner};
use aikya_domain::{builtin_template, Manifest, ToolchainKind};
use aikya_store::{unix_now, GlobalRegistry, ProjectStore, RegisteredProject};
use clap::Args;
use serde::Serialize;

use crate::commands::{
    emit, load_manifest_for_root, sanitize_slug, DB_FILENAME, MANIFEST_FILENAME,
};
use crate::error::CliError;
use crate::output::OutputMode;

const GITIGNORE_REQUIRED_ENTRIES: &[&str] = &[".aikya.db", ".aikya.db-wal", ".aikya.db-shm"];

static ID_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Args)]
pub struct InitArgs {
    #[arg(value_name = "PATH", help = "Target directory for project initialization.")]
    pub path: Option<PathBuf>,

    #[arg(long, help = "Assign project display name.")]
    pub name: Option<String>,

    #[arg(long, help = "Assign project slug identifier.")]
    pub slug: Option<String>,

    #[arg(
        long,
        default_value = "software-v1",
        help = "Select lifecycle template identifier."
    )]
    pub template: String,

    #[arg(long, help = "Set primary language toolchain identifier.")]
    pub toolchain: Option<String>,

    #[arg(
        long = "lang",
        value_delimiter = ',',
        value_name = "LANGS",
        help = "Select or scaffold language toolchains."
    )]
    pub lang: Vec<String>,

    #[arg(
        long,
        help = "Skip language scaffolding when manifests are missing."
    )]
    pub no_scaffold: bool,

    #[arg(long, help = "Overwrite an existing project manifest.")]
    pub force: bool,
}

pub fn handle(args: InitArgs, project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
    let target = args
        .path
        .or_else(|| project_opt.map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&target)?;
    let root = canonicalize_physical(&target)?;

    let dir_name = root
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("project");
    let name = args.name.unwrap_or_else(|| dir_name.to_string());
    let slug = args.slug.unwrap_or_else(|| sanitize_slug(&name));

    // Validate template and requested toolchains before creating or modifying files.
    let _ = builtin_template(&args.template)?;
    let requested_langs = parse_lang_list(&args.lang)?;
    let explicit_primary = match args.toolchain {
        Some(tc) => Some(ToolchainKind::parse(&tc)?),
        None => requested_langs.first().copied(),
    };

    let now = unix_now();
    let project_id = format!("proj-{slug}-{}", unique_suffix(now));
    let preview_manifest =
        Manifest::new(project_id.clone(), &slug, &name, &args.template, explicit_primary)?;

    let manifest_path = root.join(MANIFEST_FILENAME);
    let db_path = root.join(DB_FILENAME);
    reject_symlink(&manifest_path)?;
    reject_symlink(&db_path)?;
    reject_symlink(&root.join(".aikya.db-wal"))?;
    reject_symlink(&root.join(".aikya.db-shm"))?;
    reject_symlink(&root.join(".gitignore"))?;

    // Delegate language scaffolding only when requested via --lang and manifest is missing.
    let mut scaffolded = Vec::new();
    if !args.no_scaffold && !requested_langs.is_empty() {
        let runner = StdProcessRunner;
        let pkg_name = safe_package_name(Some(&slug), &root);
        for kind in &requested_langs {
            let adapter = adapter_for(*kind)?;
            if !adapter.detect(&root) {
                let spec = adapter.init_command(&root, Some(&pkg_name))?;
                let out = runner.run(&spec)?;
                if !out.success() {
                    return Err(CliError::Adapter(AdapterError::CommandFailed {
                        program: spec.program.to_string_lossy().into_owned(),
                        exit_code: out.exit_code,
                        stderr: failure_excerpt(&out),
                    }));
                }
                scaffolded.push(*kind);
            }
        }
    }

    let detected = detect_toolchains(&root);
    let mut enabled_kinds = requested_langs.clone();
    for tc in &detected {
        if !enabled_kinds.contains(tc) {
            enabled_kinds.push(*tc);
        }
    }
    let primary = explicit_primary.or_else(|| enabled_kinds.first().copied());

    let manifest = if manifest_path.is_file() && !args.force {
        load_manifest_for_root(&root, None)?
    } else {
        let mut m = preview_manifest;
        m.toolchains.primary = primary;
        m.toolchains.enabled = enabled_kinds
            .iter()
            .map(|t| t.as_str().to_string())
            .collect();
        let rendered = m.to_toml_string()?;
        write_atomic(&manifest_path, rendered.as_bytes())?;
        m
    };

    let gitignore_updated = ensure_gitignore_entries(&root)?;

    let mut store = ProjectStore::open(&db_path)?;
    let state = match store.project_state() {
        Ok(existing) => existing,
        Err(_) => store.init_project(&manifest, &root.to_string_lossy(), "cli", now)?,
    };

    register_in_global_index(&root, &manifest_path, &db_path, &state, now);

    #[derive(Serialize)]
    struct InitResult {
        project_id: String,
        slug: String,
        root: String,
        template: String,
        current_phase: String,
        toolchains: Vec<ToolchainKind>,
        scaffolded: Vec<ToolchainKind>,
        gitignore_updated: bool,
    }
    let res = InitResult {
        project_id: state.project_id,
        slug: state.slug,
        root: root.to_string_lossy().into_owned(),
        template: state.template_id,
        current_phase: state.current_phase,
        toolchains: enabled_kinds,
        scaffolded,
        gitignore_updated,
    };
    emit(&res, mode, |r| {
        if mode == OutputMode::Tsv {
            println!(
                "{}\t{}\t{}\t{}\t{}",
                r.project_id, r.slug, r.template, r.current_phase, r.root
            );
        } else {
            println!(
                "Initialized {} ({}) at {} [template={}, phase={}]",
                r.slug, r.project_id, r.root, r.template, r.current_phase
            );
        }
    })
}

fn parse_lang_list(raw: &[String]) -> Result<Vec<ToolchainKind>, CliError> {
    let mut parsed = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in raw {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            continue;
        }
        let kind = ToolchainKind::parse(trimmed)?;
        if kind == ToolchainKind::Generic {
            return Err(CliError::InvalidArgs(
                "flag --lang accepts rust, zig, go, cpp, or python".to_string(),
            ));
        }
        if seen.insert(kind.as_str()) {
            parsed.push(kind);
        }
    }
    Ok(parsed)
}

fn ensure_gitignore_entries(root: &Path) -> Result<bool, CliError> {
    let path = root.join(".gitignore");
    reject_symlink(&path)?;
    let existing = if path.is_file() {
        fs::read_to_string(&path)?
    } else {
        String::new()
    };

    let present: BTreeSet<String> = existing
        .lines()
        .map(|l| l.trim().trim_start_matches('/').to_string())
        .filter(|l| !l.is_empty())
        .collect();

    let missing: Vec<&str> = GITIGNORE_REQUIRED_ENTRIES
        .iter()
        .copied()
        .filter(|entry| !present.contains(*entry))
        .collect();

    if missing.is_empty() {
        return Ok(false);
    }

    let mut next = existing;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    for entry in missing {
        next.push_str(entry);
        next.push('\n');
    }
    write_atomic(&path, next.as_bytes())?;
    Ok(true)
}

fn write_atomic(dest: &Path, bytes: &[u8]) -> Result<(), CliError> {
    let parent = dest.parent().ok_or_else(|| {
        CliError::InvalidArgs(format!("path has no parent directory: {}", dest.display()))
    })?;
    let name = dest
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("aikya");
    let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{name}.tmp.{}.{seq}", std::process::id()));
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    if let Err(err) = fs::rename(&tmp, dest) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    Ok(())
}

fn register_in_global_index(
    root: &Path,
    manifest_path: &Path,
    db_path: &Path,
    state: &aikya_domain::LifecycleState,
    now: i64,
) {
    if let Ok(default_path) = GlobalRegistry::default_path() {
        if let Some(parent) = default_path.parent() {
            if reject_symlink(parent).is_ok() {
                let _ = fs::create_dir_all(parent);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
                }
            }
        }
    }
    if let Ok(mut reg) = GlobalRegistry::open_default() {
        let root_str = root.to_string_lossy().into_owned();
        if let Ok(Some(old)) = reg.find_by_root(&root_str) {
            if old.project_id != state.project_id {
                let _ = reg.remove_by_id_or_slug(&old.project_id);
            }
        }
        let _ = reg.upsert(&RegisteredProject {
            project_id: state.project_id.clone(),
            slug: state.slug.clone(),
            name: state.name.clone(),
            root_path: root_str,
            manifest_path: manifest_path.to_string_lossy().into_owned(),
            db_path: db_path.to_string_lossy().into_owned(),
            template_id: state.template_id.clone(),
            template_version: state.template_version,
            current_phase: state.current_phase.clone(),
            last_opened_at: now,
            updated_at: now,
        });
    }
}

fn unique_suffix(now: i64) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{now}-{nanos:09}-{}-{seq:06}", std::process::id())
}

fn failure_excerpt(out: &aikya_adapters::ProcessOutput) -> String {
    let err = out.stderr_lossy();
    if !err.trim().is_empty() {
        err.trim().chars().take(512).collect()
    } else {
        out.stdout_lossy().trim().chars().take(512).collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::cli::Cli;
    use crate::commands::dispatch;
    use aikya_adapters::find_in_path;
    use clap::Parser;
    use std::ffi::OsString;
    use std::sync::{Mutex, OnceLock};
    use tempfile::tempdir;

    pub(crate) fn env_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    pub(crate) struct ScopedEnv {
        key: &'static str,
        prev: Option<OsString>,
    }

    impl ScopedEnv {
        pub(crate) fn set(key: &'static str, val: &Path) -> Self {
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

    #[test]
    fn gitignore_hygiene_adds_entries_once_without_duplicates() {
        let dir = tempdir().unwrap();
        let gi = dir.path().join(".gitignore");
        fs::write(&gi, "target/\n.aikya.db").unwrap();

        assert!(ensure_gitignore_entries(dir.path()).unwrap());
        let text = fs::read_to_string(&gi).unwrap();
        assert!(text.contains("target/\n.aikya.db\n"));
        assert!(text.contains(".aikya.db-wal\n"));
        assert!(text.contains(".aikya.db-shm\n"));

        // Second run is a no-op and preserves exact bytes.
        assert!(!ensure_gitignore_entries(dir.path()).unwrap());
        assert_eq!(fs::read_to_string(&gi).unwrap(), text);
    }

    #[test]
    fn init_rejects_symlinked_db_and_gitignore() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempdir().unwrap();
        let state_dir = tempdir().unwrap();
        let _xdg = ScopedEnv::set("XDG_STATE_HOME", state_dir.path());

        let evil = dir.path().join("target.txt");
        fs::write(&evil, "trap").unwrap();

        #[cfg(unix)]
        std::os::unix::fs::symlink(&evil, dir.path().join(".aikya.db")).unwrap();

        let args = InitArgs {
            path: Some(dir.path().to_path_buf()),
            name: Some("Symlink Trap".to_string()),
            slug: None,
            template: "minimal-v1".to_string(),
            toolchain: None,
            lang: vec![],
            no_scaffold: false,
            force: false,
        };
        let err = handle(args, None, OutputMode::Quiet).unwrap_err();
        assert_eq!(err.exit_code().as_i32(), 6);
    }

    #[test]
    fn init_handles_unicode_spaces_and_existing_manifests_without_scaffolding() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let base = tempdir().unwrap();
        let state_dir = tempdir().unwrap();
        let _xdg = ScopedEnv::set("XDG_STATE_HOME", state_dir.path());

        let proj = base.path().join("my proj 日本語");
        fs::create_dir_all(&proj).unwrap();
        fs::write(proj.join("Cargo.toml"), "[package]\nname='demo'\n").unwrap();
        fs::write(proj.join("pyproject.toml"), "[project]\nname='demo'\n").unwrap();

        let cli = Cli::try_parse_from([
            "aikya",
            "--tsv",
            "init",
            "--lang",
            "rust,python",
            "--template",
            "minimal-v1",
            proj.to_str().unwrap(),
        ])
        .unwrap();
        dispatch(cli).unwrap();

        let manifest = load_manifest_for_root(&proj, None).unwrap();
        assert_eq!(manifest.toolchains.primary, Some(ToolchainKind::Rust));
        assert_eq!(manifest.toolchains.enabled, vec!["rust", "python"]);
        assert!(proj.join(".aikya.db").is_file());
        let gi = fs::read_to_string(proj.join(".gitignore")).unwrap();
        assert!(gi.contains(".aikya.db\n"));
        assert!(gi.contains(".aikya.db-wal\n"));
        assert!(gi.contains(".aikya.db-shm\n"));

        let reg = GlobalRegistry::open(state_dir.path().join("aikya/registry.db")).unwrap();
        let entries = reg.list().unwrap();
        assert_eq!(entries.len(), 1);
    }

    #[test]
    fn init_scaffolds_requested_missing_languages_or_returns_exit_4_when_binary_missing() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let base = tempdir().unwrap();
        let state_dir = tempdir().unwrap();
        let _xdg = ScopedEnv::set("XDG_STATE_HOME", state_dir.path());
        let empty_path = base.path().join("empty-bin");
        fs::create_dir_all(&empty_path).unwrap();

        {
            let _path = ScopedEnv::set("PATH", &empty_path);
            let proj = base.path().join("missing-bin-proj");
            let args = InitArgs {
                path: Some(proj),
                name: None,
                slug: None,
                template: "minimal-v1".to_string(),
                toolchain: None,
                lang: vec!["rust".to_string()],
                no_scaffold: false,
                force: false,
            };
            let err = handle(args, None, OutputMode::Quiet).unwrap_err();
            assert_eq!(err.exit_code().as_i32(), 4);
        }

        if find_in_path("cargo").is_some() {
            let scaffold_proj = base.path().join("real cargo init");
            let args = InitArgs {
                path: Some(scaffold_proj.clone()),
                name: None,
                slug: None,
                template: "minimal-v1".to_string(),
                toolchain: None,
                lang: vec!["rust".to_string()],
                no_scaffold: false,
                force: false,
            };
            handle(args, None, OutputMode::Quiet).unwrap();
            assert!(scaffold_proj.join("Cargo.toml").is_file());
            assert!(scaffold_proj.join("src/main.rs").is_file());
            assert!(scaffold_proj.join(".aikya.toml").is_file());
            assert!(scaffold_proj.join(".aikya.db").is_file());
            let gi = fs::read_to_string(scaffold_proj.join(".gitignore")).unwrap();
            assert!(gi.contains(".aikya.db\n"));
            assert!(gi.contains(".aikya.db-wal\n"));
            assert!(gi.contains(".aikya.db-shm\n"));
        }
    }
}
