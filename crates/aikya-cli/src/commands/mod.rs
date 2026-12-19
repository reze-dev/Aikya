pub mod completion;
pub mod dashboard;
pub mod doctor;
pub mod editor;
pub mod export;
pub mod init;
pub mod lifecycle;
pub mod pm;
pub mod project;
pub mod run;
pub mod template;
pub mod work;
pub mod workspace;

use std::fs;
use std::path::{Path, PathBuf};

use aikya_domain::{Manifest, WorkItemKind};
use aikya_store::{ProjectStore, SCHEMA_VERSION};
use serde::Serialize;

use crate::cli::{Cli, Commands, ConfigArgs, ConfigCommand, KeybindingsArgs, KeybindingsCommand, ThemeArgs, ThemeCommand};
use crate::error::CliError;
use crate::output::{print_json, OutputMode};

pub const MANIFEST_FILENAME: &str = ".aikya.toml";
pub const DB_FILENAME: &str = ".aikya.db";

#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use crate::commands::init::tests::{
    env_lock as test_env_lock, ScopedEnv as TestScopedEnv,
};

pub fn dispatch(cli: Cli) -> Result<(), CliError> {
    if cli.json && cli.tsv {
        return Err(CliError::InvalidArgs(
            "cannot combine --json and --tsv output flags".to_string(),
        ));
    }

    let mode = if cli.json {
        OutputMode::Json
    } else if cli.tsv {
        OutputMode::Tsv
    } else if cli.quiet {
        OutputMode::Quiet
    } else {
        OutputMode::Human
    };

    match cli.command {
        Commands::Init(args) => init::handle(args, cli.project.as_deref(), mode),
        Commands::Project(args) => project::handle(args, cli.project.as_deref(), mode),
        Commands::Lifecycle(args) => lifecycle::handle(args, cli.project.as_deref(), mode),
        Commands::Template(args) => template::handle(args, mode),
        Commands::Requirement(args) => {
            pm::handle_simple_work_item(args, WorkItemKind::Requirement, cli.project.as_deref(), mode)
        }
        Commands::Issue(args) => pm::handle_issue(args, cli.project.as_deref(), mode),
        Commands::Task(args) => pm::handle_task(args, cli.project.as_deref(), mode),
        Commands::Milestone(args) => pm::handle_milestone(args, cli.project.as_deref(), mode),
        Commands::Deliverable(args) => pm::handle_deliverable(args, cli.project.as_deref(), mode),
        Commands::Approval(args) => pm::handle_approval(args, cli.project.as_deref(), mode),
        Commands::Work(args) => work::handle(args, cli.project.as_deref(), mode),
        Commands::Run(args) => run::handle(args, cli.project.as_deref(), mode),
        Commands::Workspace(args) => workspace::handle(args, cli.project.as_deref(), cli.yes, mode),
        Commands::Editor(args) => editor::handle(args, mode),
        Commands::Dashboard(args) => dashboard::handle(args, cli.project.as_deref(), mode),
        Commands::Export(args) => export::handle_export(args, cli.project.as_deref(), mode),
        Commands::Import(args) => export::handle_import(args, cli.project.as_deref(), mode),
        Commands::Backup(args) => export::handle_backup(args, cli.project.as_deref(), mode),
        Commands::Doc(args) => export::handle_doc(args, cli.project.as_deref(), mode),
        Commands::Doctor(args) => doctor::handle(args, cli.project.as_deref(), mode),
        Commands::Config(args) => {
            handle_config(args, cli.project.as_deref(), cli.config.as_deref(), mode)
        }
        Commands::Theme(args) => handle_theme(args, mode),
        Commands::Keybindings(args) => handle_keybindings(args, cli.project.as_deref(), mode),
        Commands::Completion(args) => completion::handle(args),
        Commands::Version => handle_version(mode),
    }
}

pub(crate) fn resolve_project_root(explicit: Option<&Path>) -> Result<PathBuf, CliError> {
    if let Some(p) = explicit {
        return fs::canonicalize(p).map_err(Into::into);
    }
    let cwd = std::env::current_dir()?;
    let mut cur = cwd.as_path();
    loop {
        if cur.join(MANIFEST_FILENAME).is_file() || cur.join(DB_FILENAME).is_file() {
            return Ok(cur.to_path_buf());
        }
        match cur.parent() {
            Some(parent) => cur = parent,
            None => return Ok(cwd),
        }
    }
}

pub(crate) fn open_project_store(explicit: Option<&Path>) -> Result<(PathBuf, ProjectStore), CliError> {
    let root = resolve_project_root(explicit)?;
    let db_path = root.join(DB_FILENAME);
    if !db_path.is_file() {
        return Err(CliError::NotFound(format!(
            "project database not found at {}; run `aikya init` first",
            db_path.display()
        )));
    }
    let store = ProjectStore::open(&db_path)?;
    Ok((root, store))
}

pub(crate) fn load_manifest_for_root(
    root: &Path,
    config_override: Option<&Path>,
) -> Result<Manifest, CliError> {
    let path = config_override
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.join(MANIFEST_FILENAME));
    if !path.is_file() {
        return Err(CliError::NotFound(format!(
            "project manifest not found at {}",
            path.display()
        )));
    }
    let content = fs::read_to_string(&path)?;
    Manifest::from_toml_str(&content).map_err(Into::into)
}

pub(crate) fn sanitize_slug(raw: &str) -> String {
    let slug: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    if slug.is_empty() {
        "project".to_string()
    } else {
        slug
    }
}

pub(crate) fn current_uid() -> u32 {
    if let Ok(status) = fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("Uid:") {
                if let Some(uid_str) = rest.split_whitespace().next() {
                    if let Ok(uid) = uid_str.parse::<u32>() {
                        return uid;
                    }
                }
            }
        }
    }
    0
}

pub(crate) fn emit<T: Serialize, F: FnOnce(&T)>(
    value: &T,
    mode: OutputMode,
    human: F,
) -> Result<(), CliError> {
    match mode {
        OutputMode::Json => print_json(value),
        OutputMode::Quiet => Ok(()),
        OutputMode::Human | OutputMode::Tsv => {
            human(value);
            Ok(())
        }
    }
}

fn handle_config(
    args: ConfigArgs,
    project_opt: Option<&Path>,
    config_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let root = resolve_project_root(project_opt)?;
    let path = config_opt
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.join(MANIFEST_FILENAME));
    match args.command {
        ConfigCommand::Path => emit(&path.to_string_lossy().into_owned(), mode, |p| println!("{p}")),
        ConfigCommand::Validate => {
            let m = load_manifest_for_root(&root, config_opt)?;
            emit(&m.project.slug, mode, |s| println!("Manifest `{s}` is valid."))
        }
        ConfigCommand::Show => {
            let m = load_manifest_for_root(&root, config_opt)?;
            emit(&m, mode, |manifest| {
                if let Ok(text) = manifest.to_toml_string() {
                    print!("{text}");
                }
            })
        }
    }
}

fn handle_theme(args: ThemeArgs, mode: OutputMode) -> Result<(), CliError> {
    let state_path = theme_state_file();
    match args.command {
        ThemeCommand::Get => {
            let current = fs::read_to_string(&state_path)
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| "dark".to_string());
            emit(&current, mode, |v| println!("{v}"))
        }
        ThemeCommand::Set { variant } => {
            if variant != "dark" && variant != "light" {
                return Err(CliError::InvalidArgs(format!(
                    "theme variant must be `dark` or `light`, got `{variant}`"
                )));
            }
            if let Some(parent) = state_path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&state_path, format!("{variant}\n"))?;
            emit(&variant, mode, |v| println!("Theme set to {v}"))
        }
    }
}

fn theme_state_file() -> PathBuf {
    if let Ok(state) = std::env::var("XDG_STATE_HOME") {
        if !state.trim().is_empty() {
            return PathBuf::from(state).join("aikya").join("theme-variant");
        }
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join(".local/state/aikya/theme-variant")
}

fn handle_keybindings(
    args: KeybindingsArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let root = resolve_project_root(project_opt)?;
    let reg_path = root.join("registry").join("keybinds.toml");
    let exists = reg_path.is_file();
    match args.command {
        KeybindingsCommand::Show | KeybindingsCommand::Check => {
            #[derive(Serialize)]
            struct KbInfo {
                registry_path: String,
                present: bool,
            }
            let info = KbInfo {
                registry_path: reg_path.to_string_lossy().into_owned(),
                present: exists,
            };
            emit(&info, mode, |i| {
                println!("{} (present={})", i.registry_path, i.present)
            })
        }
        KeybindingsCommand::List => {
            let layers = ["kitty", "tmux", "fish", "fzf", "television", "neovim", "superfile"];
            emit(&layers, mode, |ls| {
                for l in ls {
                    println!("{l}");
                }
            })
        }
    }
}

fn handle_version(mode: OutputMode) -> Result<(), CliError> {
    #[derive(Serialize)]
    struct VersionInfo {
        version: &'static str,
        manifest_schema_version: u32,
        db_schema_version: i64,
        builtin_templates: &'static [&'static str],
    }
    let info = VersionInfo {
        version: env!("CARGO_PKG_VERSION"),
        manifest_schema_version: aikya_domain::MANIFEST_SCHEMA_VERSION,
        db_schema_version: SCHEMA_VERSION,
        builtin_templates: aikya_domain::BUILTIN_TEMPLATE_IDS,
    };
    emit(&info, mode, |v| {
        println!(
            "aikya {} (manifest v{}, db v{}, templates: {})",
            v.version,
            v.manifest_schema_version,
            v.db_schema_version,
            v.builtin_templates.join(", ")
        );
    })
}
