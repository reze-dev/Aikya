use std::path::Path;

use aikya_adapters::{doctor::collect_capabilities, StdProcessRunner};
use clap::Args;
use serde::Serialize;

use crate::commands::{emit, open_project_store, resolve_project_root};
use crate::error::CliError;
use crate::output::OutputMode;

#[derive(Debug, Default, Args)]
pub struct DoctorArgs {}

pub fn handle(
    _args: DoctorArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let runner = StdProcessRunner;
    let capabilities = collect_capabilities(&runner);
    let root = resolve_project_root(project_opt)?;
    let db_integrity = open_project_store(Some(&root))
        .ok()
        .and_then(|(_, store)| store.integrity_check().ok());

    #[derive(Serialize)]
    struct DoctorReport {
        root: String,
        capabilities: Vec<aikya_adapters::ToolCapability>,
        db_integrity: Option<aikya_store::IntegrityReport>,
    }
    let report = DoctorReport {
        root: root.to_string_lossy().into_owned(),
        capabilities,
        db_integrity,
    };
    emit(&report, mode, |r| {
        println!("AIKYA doctor ({})", r.root);
        for cap in &r.capabilities {
            println!(
                "  {:<12} {:<18} {}",
                cap.name,
                cap.role,
                if cap.available {
                    cap.version.as_deref().unwrap_or("present")
                } else {
                    "missing"
                }
            );
        }
    })
}
