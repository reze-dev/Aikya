use std::fs;
use std::path::{Path, PathBuf};

use aikya_adapters::detect_toolchains;
use aikya_domain::{Manifest, ToolchainKind};
use aikya_store::{unix_now, GlobalRegistry, ProjectStore, RegisteredProject};
use clap::Args;
use serde::Serialize;

use crate::commands::{
    emit, load_manifest_for_root, sanitize_slug, DB_FILENAME, MANIFEST_FILENAME,
};
use crate::error::CliError;
use crate::output::OutputMode;

#[derive(Debug, Args)]
pub struct InitArgs {
    #[arg(value_name = "PATH", help = "Target directory for project initialization.")]
    pub path: Option<PathBuf>,

    #[arg(long, help = "Assign project display name.")]
    pub name: Option<String>,

    #[arg(long, help = "Assign project slug identifier.")]
    pub slug: Option<String>,

    #[arg(long, default_value = "software-v1", help = "Select lifecycle template identifier.")]
    pub template: String,

    #[arg(long, help = "Set primary language toolchain identifier.")]
    pub toolchain: Option<String>,
}

pub fn handle(args: InitArgs, project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
    let target = args
        .path
        .or_else(|| project_opt.map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&target)?;
    let root = fs::canonicalize(&target)?;

    let dir_name = root
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("project");
    let name = args.name.unwrap_or_else(|| dir_name.to_string());
    let slug = args.slug.unwrap_or_else(|| sanitize_slug(&name));
    let detected = detect_toolchains(&root);
    let primary = match args.toolchain {
        Some(tc) => Some(ToolchainKind::parse(&tc)?),
        None => detected.first().copied(),
    };

    let now = unix_now();
    let project_id = format!("proj-{slug}-{now}");
    let manifest_path = root.join(MANIFEST_FILENAME);
    let manifest = if manifest_path.is_file() {
        load_manifest_for_root(&root, None)?
    } else {
        let m = Manifest::new(project_id, &slug, &name, &args.template, primary)?;
        fs::write(&manifest_path, m.to_toml_string()?)?;
        m
    };

    let db_path = root.join(DB_FILENAME);
    let mut store = ProjectStore::open(&db_path)?;
    let state = match store.project_state() {
        Ok(existing) => existing,
        Err(_) => store.init_project(&manifest, &root.to_string_lossy(), "cli", now)?,
    };

    if let Ok(mut reg) = GlobalRegistry::open_default() {
        let _ = reg.upsert(&RegisteredProject {
            project_id: state.project_id.clone(),
            slug: state.slug.clone(),
            name: state.name.clone(),
            root_path: root.to_string_lossy().into_owned(),
            manifest_path: manifest_path.to_string_lossy().into_owned(),
            db_path: db_path.to_string_lossy().into_owned(),
            template_id: state.template_id.clone(),
            template_version: state.template_version,
            current_phase: state.current_phase.clone(),
            last_opened_at: now,
            updated_at: now,
        });
    }

    #[derive(Serialize)]
    struct InitResult {
        project_id: String,
        slug: String,
        root: String,
        template: String,
        current_phase: String,
    }
    let res = InitResult {
        project_id: state.project_id,
        slug: state.slug,
        root: root.to_string_lossy().into_owned(),
        template: state.template_id,
        current_phase: state.current_phase,
    };
    emit(&res, mode, |r| {
        println!(
            "Initialized {} ({}) at {} [template={}, phase={}]",
            r.slug, r.project_id, r.root, r.template, r.current_phase
        );
    })
}
