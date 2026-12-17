use std::fs;
use std::path::{Path, PathBuf};

use aikya_store::{import_jsonl_into_store, JsonlExporter, MarkdownExporter, ProjectExporter};
use clap::{Args, Subcommand, ValueEnum};

use crate::commands::{emit, load_manifest_for_root, open_project_store};
use crate::error::CliError;
use crate::output::{print_json, OutputMode};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ExportFormatArg {
    Jsonl,
    Markdown,
}

#[derive(Debug, Args)]
pub struct ExportArgs {
    #[arg(long, value_enum, default_value_t = ExportFormatArg::Jsonl, help = "Select export artifact format.")]
    pub format: ExportFormatArg,

    #[arg(long, value_name = "PATH", help = "Write export output to a file path.")]
    pub output: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct ImportArgs {
    #[arg(long, value_name = "PATH", help = "Path to a JSONL export file.")]
    pub input: PathBuf,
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
        #[arg(long, value_name = "PATH", help = "Destination path for the backup file.")]
        output: PathBuf,
    },
    #[command(about = "Verify SQLite integrity and foreign keys on the project database.")]
    Verify,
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
        #[arg(long, value_name = "PATH", help = "Override output directory path.")]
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
        ExportFormatArg::Markdown => MarkdownExporter.export_string(&store)?,
    };
    if let Some(out_path) = args.output {
        let dest = if out_path.is_absolute() {
            out_path
        } else {
            root.join(out_path)
        };
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&dest, &content)?;
        emit(&dest.to_string_lossy().into_owned(), mode, |p| {
            println!("Exported to {p}");
        })
    } else if mode == OutputMode::Json {
        print_json(&content)
    } else {
        print!("{content}");
        Ok(())
    }
}

pub fn handle_import(
    args: ImportArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let (_, mut store) = open_project_store(project_opt)?;
    let input = fs::read_to_string(&args.input)?;
    let count = import_jsonl_into_store(&mut store, &input, "cli")?;
    emit(&count, mode, |n| println!("Imported {n} records"))
}

pub fn handle_backup(
    args: BackupArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let (_, store) = open_project_store(project_opt)?;
    match args.command {
        BackupCommand::Create { output } => {
            let receipt = store.backup_to(&output)?;
            emit(&receipt, mode, |r| {
                println!(
                    "Backed up {} bytes to {}",
                    r.bytes,
                    r.destination.display()
                );
            })
        }
        BackupCommand::Verify => {
            let report = store.integrity_check()?;
            if !report.integrity_ok || report.foreign_key_violations > 0 {
                return Err(CliError::PolicyRefusal(format!(
                    "database integrity check failed: {:?}",
                    report.messages
                )));
            }
            emit(&report, mode, |r| {
                println!(
                    "integrity_ok={} fk_violations={}",
                    r.integrity_ok, r.foreign_key_violations
                );
            })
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
            let dir = output_dir.unwrap_or_else(|| root.join(&manifest.export.docs_dir));
            fs::create_dir_all(&dir)?;
            let summary = MarkdownExporter.export_string(&store)?;
            let out_file = dir.join("PROJECT.md");
            fs::write(&out_file, summary)?;
            emit(&out_file.to_string_lossy().into_owned(), mode, |p| {
                println!("Rendered {p}");
            })
        }
    }
}
