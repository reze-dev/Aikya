use std::fs;
use std::path::{Path, PathBuf};

use aikya_domain::DEFAULT_EXPORT_JSONL_PATH;
use aikya_store::{
    atomic_write_bytes, import_jsonl_into_store, import_jsonl_replace, list_backup_files,
    unix_now, validate_jsonl_for_import, JsonSnapshotExporter, JsonlExporter, MarkdownExporter,
    ProjectExporter, ProjectStore,
};
use clap::{Args, Subcommand, ValueEnum};
use serde::Serialize;

use crate::commands::{load_manifest_for_root, open_project_store};
use crate::error::CliError;
use crate::output::{print_json, OutputMode};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ExportFormatArg {
    Jsonl,
    Json,
    Markdown,
}

impl ExportFormatArg {
    fn as_str(self) -> &'static str {
        match self {
            Self::Jsonl => "jsonl",
            Self::Json => "json",
            Self::Markdown => "markdown",
        }
    }
}

#[derive(Debug, Args)]
pub struct ExportArgs {
    #[arg(long, value_enum, default_value_t = ExportFormatArg::Jsonl, help = "Select export artifact format.")]
    pub format: ExportFormatArg,

    #[arg(long, visible_alias = "out", value_name = "PATH", help = "Write export output to a file path.")]
    pub output: Option<PathBuf>,

    #[arg(long, help = "Print raw export output to stdout instead of writing a file.")]
    pub stdout: bool,
}

#[derive(Debug, Args)]
pub struct ImportArgs {
    #[arg(value_name = "PATH", help = "Specify the JSONL export file path.")]
    pub path: Option<PathBuf>,

    #[arg(long, value_name = "PATH", help = "Specify the JSONL export file path via flag.")]
    pub input: Option<PathBuf>,

    #[arg(long, help = "Replace existing records after creating a verified backup.")]
    pub replace: bool,

    #[arg(long, help = "Validate import records and dependency edges without writing.")]
    pub dry_run: bool,

    #[arg(long, value_name = "PATH", help = "Override backup file path before replacement.")]
    pub backup_out: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct BackupArgs {
    #[command(subcommand)]
    pub command: BackupCommand,
}

#[derive(Debug, Subcommand)]
pub enum BackupCommand {
    #[command(about = "Create and verify an online SQLite database backup.")]
    Create {
        #[arg(long, visible_alias = "out", value_name = "PATH", help = "Specify destination path for the backup file.")]
        output: Option<PathBuf>,
    },
    #[command(about = "Verify SQLite integrity and foreign keys on a database file.")]
    Verify {
        #[arg(value_name = "PATH", help = "Specify an optional backup file path to verify.")]
        path: Option<PathBuf>,
    },
    #[command(about = "List SQLite backup files under the state backup directory.")]
    List {
        #[arg(long, value_name = "DIR", help = "Override the backup directory to list.")]
        dir: Option<PathBuf>,
    },
    #[command(about = "Restore the project database from a verified SQLite backup.")]
    Restore {
        #[arg(value_name = "PATH", help = "Specify the SQLite backup file to restore.")]
        path: PathBuf,
        #[arg(long, help = "Skip safety backup before replacing the active database.")]
        no_safety_backup: bool,
    },
}

#[derive(Debug, Args)]
pub struct DocArgs {
    #[command(subcommand)]
    pub command: DocCommand,
}

#[derive(Debug, Subcommand)]
pub enum DocCommand {
    #[command(about = "Render Markdown summary artifacts into the configured directory.")]
    Render {
        #[arg(long, visible_alias = "out", value_name = "PATH", help = "Override output directory path.")]
        output_dir: Option<PathBuf>,
    },
}

pub fn handle_export(
    args: ExportArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let (root, store) = open_project_store(project_opt)?;
    let content = match args.format {
        ExportFormatArg::Jsonl => JsonlExporter.export_string(&store)?,
        ExportFormatArg::Json => JsonSnapshotExporter.export_string(&store)?,
        ExportFormatArg::Markdown => MarkdownExporter.export_string(&store)?,
    };

    let to_stdout = args.stdout
        || args
            .output
            .as_deref()
            .is_some_and(|p| p == Path::new("-"));

    if to_stdout {
        if mode == OutputMode::Json {
            return print_json(&content);
        }
        if mode != OutputMode::Quiet {
            print!("{content}");
        }
        return Ok(());
    }

    let manifest_opt = load_manifest_for_root(&root, None).ok();
    let default_rel = match args.format {
        ExportFormatArg::Jsonl => manifest_opt
            .as_ref()
            .map(|m| PathBuf::from(&m.export.jsonl_path))
            .unwrap_or_else(|| PathBuf::from(DEFAULT_EXPORT_JSONL_PATH)),
        ExportFormatArg::Json => PathBuf::from(".aikya-export.json"),
        ExportFormatArg::Markdown => manifest_opt
            .as_ref()
            .map(|m| PathBuf::from(&m.export.docs_dir).join("PROJECT.md"))
            .unwrap_or_else(|| PathBuf::from("docs/generated/PROJECT.md")),
    };
    let raw_dest = args.output.unwrap_or(default_rel);
    let dest = if raw_dest.is_absolute() {
        raw_dest
    } else {
        root.join(raw_dest)
    };

    atomic_write_bytes(&dest, content.as_bytes(), 0o644)?;

    #[derive(Serialize)]
    struct ExportOut {
        path: String,
        format: &'static str,
        bytes: usize,
        lines: usize,
    }
    let out = ExportOut {
        path: dest.to_string_lossy().into_owned(),
        format: args.format.as_str(),
        bytes: content.len(),
        lines: content.lines().count(),
    };
    emit_mode(
        &out,
        mode,
        |o| println!("Exported {} ({} bytes) to {}", o.format, o.bytes, o.path),
        |o| println!("{}\t{}\t{}\t{}", o.path, o.format, o.bytes, o.lines),
    )
}

pub fn handle_import(
    args: ImportArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let source_path = match (args.path, args.input) {
        (Some(p), None) => p,
        (None, Some(p)) => p,
        (Some(_), Some(_)) => {
            return Err(CliError::InvalidArgs(
                "specify either positional PATH or `--input PATH`, not both".to_string(),
            ));
        }
        (None, None) => {
            return Err(CliError::InvalidArgs(
                "specify an import file path".to_string(),
            ));
        }
    };
    if !source_path.is_file() {
        return Err(CliError::NotFound(format!(
            "import file `{}` does not exist",
            source_path.display()
        )));
    }
    let (root, mut store) = open_project_store(project_opt)?;
    let input = fs::read_to_string(&source_path)?;

    if args.dry_run {
        let plan = validate_jsonl_for_import(&input)?;
        let existing_records = store.has_domain_records()?;
        if existing_records && !args.replace {
            return Err(CliError::PolicyRefusal(
                "database contains existing domain records; pass `--replace` to overwrite"
                    .to_string(),
            ));
        }
        #[derive(Serialize)]
        struct ImportDryRunOut {
            valid: bool,
            replace: bool,
            existing_records: bool,
            entity_records: usize,
            lifecycle_history: usize,
            audit_events: usize,
        }
        let out = ImportDryRunOut {
            valid: true,
            replace: args.replace,
            existing_records,
            entity_records: plan.entity_count(),
            lifecycle_history: plan.lifecycle_history.len(),
            audit_events: plan.audit_events.len(),
        };
        return emit_mode(
            &out,
            mode,
            |o| {
                println!(
                    "Dry run valid: {} entity records (replace={})",
                    o.entity_records, o.replace
                );
            },
            |o| {
                println!(
                    "{}\t{}\t{}\t{}\t{}",
                    o.valid, o.replace, o.entity_records, o.lifecycle_history, o.audit_events
                );
            },
        );
    }

    if args.replace {
        let backup_dest = args.backup_out.map(|p| {
            if p.is_absolute() {
                p
            } else {
                root.join(p)
            }
        });
        let res = import_jsonl_replace(&mut store, &input, "cli", backup_dest.as_deref())?;
        return emit_mode(
            &res,
            mode,
            |r| {
                println!(
                    "Replaced database with {} records (backup: {})",
                    r.imported_records,
                    r.backup.destination.display()
                );
            },
            |r| {
                println!(
                    "{}\t{}\t{}",
                    r.imported_records,
                    r.backup.destination.display(),
                    r.integrity.integrity_ok
                );
            },
        );
    }

    let count = import_jsonl_into_store(&mut store, &input, "cli")?;
    #[derive(Serialize)]
    struct ImportOut {
        imported_records: usize,
        replace: bool,
    }
    let out = ImportOut {
        imported_records: count,
        replace: false,
    };
    emit_mode(
        &out,
        mode,
        |o| println!("Imported {} records", o.imported_records),
        |o| println!("{}\t{}", o.imported_records, o.replace),
    )
}

pub fn handle_backup(
    args: BackupArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    match args.command {
        BackupCommand::Create { output } => {
            let (root, store) = open_project_store(project_opt)?;
            let dest = match output {
                Some(p) if p.is_absolute() => p,
                Some(p) => root.join(p),
                None => store.default_backup_path(unix_now())?,
            };
            let receipt = store.backup_to(&dest)?;
            emit_mode(
                &receipt,
                mode,
                |r| {
                    println!(
                        "Backed up {} bytes to {}",
                        r.bytes,
                        r.destination.display()
                    );
                },
                |r| {
                    println!(
                        "{}\t{}\t{}\t{}",
                        r.destination.display(),
                        r.bytes,
                        r.integrity.integrity_ok,
                        r.integrity.foreign_key_violations
                    );
                },
            )
        }
        BackupCommand::Verify { path } => {
            let report = match path {
                Some(p) => ProjectStore::verify_backup_file(&p)?,
                None => {
                    let (_, store) = open_project_store(project_opt)?;
                    store.integrity_check()?
                }
            };
            if !report.integrity_ok || report.foreign_key_violations > 0 {
                return Err(CliError::PolicyRefusal(format!(
                    "database integrity check failed: {:?}",
                    report.messages
                )));
            }
            emit_mode(
                &report,
                mode,
                |r| {
                    println!(
                        "integrity_ok={} fk_violations={}",
                        r.integrity_ok, r.foreign_key_violations
                    );
                },
                |r| println!("{}\t{}", r.integrity_ok, r.foreign_key_violations),
            )
        }
        BackupCommand::List { dir } => {
            let files = list_backup_files(dir.as_deref())?;
            let entries: Vec<String> = files
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            emit_mode(
                &entries,
                mode,
                |list| {
                    for f in list {
                        println!("{f}");
                    }
                },
                |list| {
                    for f in list {
                        println!("{f}");
                    }
                },
            )
        }
        BackupCommand::Restore {
            path,
            no_safety_backup,
        } => {
            let (_, mut store) = open_project_store(project_opt)?;
            let safety_backup = if no_safety_backup {
                None
            } else {
                let bpath = store.default_backup_path(unix_now())?;
                Some(store.backup_to(&bpath)?.destination)
            };
            let report = store.restore_from_backup(&path)?;
            #[derive(Serialize)]
            struct RestoreOut {
                restored_from: String,
                safety_backup: Option<String>,
                integrity_ok: bool,
                foreign_key_violations: usize,
            }
            let out = RestoreOut {
                restored_from: path.to_string_lossy().into_owned(),
                safety_backup: safety_backup.map(|p| p.to_string_lossy().into_owned()),
                integrity_ok: report.integrity_ok,
                foreign_key_violations: report.foreign_key_violations,
            };
            emit_mode(
                &out,
                mode,
                |o| println!("Restored database from {}", o.restored_from),
                |o| {
                    println!(
                        "{}\t{}\t{}\t{}",
                        o.restored_from,
                        o.safety_backup.as_deref().unwrap_or("-"),
                        o.integrity_ok,
                        o.foreign_key_violations
                    );
                },
            )
        }
    }
}

pub fn handle_doc(
    args: DocArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let (root, store) = open_project_store(project_opt)?;
    let manifest = load_manifest_for_root(&root, None)?;
    match args.command {
        DocCommand::Render { output_dir } => {
            let dir = match output_dir {
                Some(p) if p.is_absolute() => p,
                Some(p) => root.join(p),
                None => root.join(&manifest.export.docs_dir),
            };
            fs::create_dir_all(&dir)?;

            let status_md = MarkdownExporter.render_status(&store)?;
            let work_items_md = MarkdownExporter.render_work_items(&store)?;
            let audit_md = MarkdownExporter.render_audit(&store)?;
            let project_md = MarkdownExporter.export_string(&store)?;

            let status_path = dir.join("status.md");
            let work_items_path = dir.join("work-items.md");
            let audit_path = dir.join("audit.md");
            let project_path = dir.join("PROJECT.md");

            atomic_write_bytes(&status_path, status_md.as_bytes(), 0o644)?;
            atomic_write_bytes(&work_items_path, work_items_md.as_bytes(), 0o644)?;
            atomic_write_bytes(&audit_path, audit_md.as_bytes(), 0o644)?;
            atomic_write_bytes(&project_path, project_md.as_bytes(), 0o644)?;

            #[derive(Serialize)]
            struct DocRenderOut {
                output_dir: String,
                files: Vec<String>,
            }
            let out = DocRenderOut {
                output_dir: dir.to_string_lossy().into_owned(),
                files: vec![
                    status_path.to_string_lossy().into_owned(),
                    work_items_path.to_string_lossy().into_owned(),
                    audit_path.to_string_lossy().into_owned(),
                    project_path.to_string_lossy().into_owned(),
                ],
            };
            emit_mode(
                &out,
                mode,
                |o| {
                    for f in &o.files {
                        println!("Rendered {f}");
                    }
                },
                |o| {
                    for f in &o.files {
                        println!("{f}");
                    }
                },
            )
        }
    }
}

fn emit_mode<T: Serialize, FH: FnOnce(&T), FT: FnOnce(&T)>(
    value: &T,
    mode: OutputMode,
    human: FH,
    tsv: FT,
) -> Result<(), CliError> {
    match mode {
        OutputMode::Json => print_json(value),
        OutputMode::Quiet => Ok(()),
        OutputMode::Tsv => {
            tsv(value);
            Ok(())
        }
        OutputMode::Human => {
            human(value);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aikya_domain::{Manifest, ToolchainKind, WorkItem, WorkItemKind, WorkItemStatus};
    use tempfile::tempdir;

    #[test]
    fn export_import_backup_and_doc_render_round_trip() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let manifest = Manifest::new(
            "proj-exp",
            "exp-proj",
            "Export Project",
            "minimal-v1",
            Some(ToolchainKind::Rust),
        )
        .unwrap();
        fs::write(root.join(".aikya.toml"), manifest.to_toml_string().unwrap()).unwrap();
        let mut store = ProjectStore::open(root.join(".aikya.db")).unwrap();
        store
            .init_project(&manifest, &root.to_string_lossy(), "tester", 100)
            .unwrap();
        store
            .create_work_item(
                &WorkItem {
                    id: "wi-1".into(),
                    key: "ISS-1".into(),
                    kind: WorkItemKind::Issue,
                    title: "Export test".into(),
                    description: String::new(),
                    status: WorkItemStatus::Open,
                    priority: aikya_domain::Priority::P1,
                    parent_id: None,
                    milestone_id: None,
                    phase_id: Some("active".into()),
                    assignee: None,
                    labels: vec![],
                    created_at: 101,
                    updated_at: 101,
                    closed_at: None,
                },
                "tester",
            )
            .unwrap();
        drop(store);

        // Default export creates .aikya-export.jsonl
        handle_export(
            ExportArgs {
                format: ExportFormatArg::Jsonl,
                output: None,
                stdout: false,
            },
            Some(root),
            OutputMode::Quiet,
        )
        .unwrap();
        assert!(root.join(".aikya-export.jsonl").is_file());

        // Doc render creates status.md, work-items.md, audit.md, and PROJECT.md
        handle_doc(
            DocArgs {
                command: DocCommand::Render { output_dir: None },
            },
            Some(root),
            OutputMode::Quiet,
        )
        .unwrap();
        assert!(root.join("docs/generated/status.md").is_file());
        assert!(root.join("docs/generated/work-items.md").is_file());
        assert!(root.join("docs/generated/audit.md").is_file());
        assert!(root.join("docs/generated/PROJECT.md").is_file());

        // Import without --replace refuses existing records with exit 6
        let err = handle_import(
            ImportArgs {
                path: Some(root.join(".aikya-export.jsonl")),
                input: None,
                replace: false,
                dry_run: false,
                backup_out: None,
            },
            Some(root),
            OutputMode::Quiet,
        )
        .unwrap_err();
        assert_eq!(err.exit_code(), crate::error::ExitCode::PolicyRefusal);

        // Import with --replace creates backup first and succeeds
        let backup_out = root.join("pre-replace.db");
        handle_import(
            ImportArgs {
                path: Some(root.join(".aikya-export.jsonl")),
                input: None,
                replace: true,
                dry_run: false,
                backup_out: Some(backup_out.clone()),
            },
            Some(root),
            OutputMode::Quiet,
        )
        .unwrap();
        assert!(backup_out.is_file());

        handle_backup(
            BackupArgs {
                command: BackupCommand::Verify {
                    path: Some(backup_out),
                },
            },
            Some(root),
            OutputMode::Quiet,
        )
        .unwrap();
    }
}
