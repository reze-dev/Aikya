use std::fs;
use std::path::PathBuf;

use aikya_domain::{all_builtin_templates, builtin_template, LifecycleTemplate};
use clap::{Args, Subcommand};
use serde::Serialize;

use crate::commands::emit;
use crate::error::CliError;
use crate::output::OutputMode;

#[derive(Debug, Args)]
pub struct TemplateArgs {
    #[command(subcommand)]
    pub command: TemplateCommand,
}

#[derive(Debug, Subcommand)]
pub enum TemplateCommand {
    #[command(about = "List built-in lifecycle templates.")]
    List,
    #[command(about = "Show phases and transitions for a template.")]
    Show {
        #[arg(help = "Template identifier to display.")]
        id: String,
    },
    #[command(about = "Validate a lifecycle template TOML file.")]
    Validate {
        #[arg(help = "Path to the template TOML file.")]
        path: PathBuf,
    },
}

pub fn handle(args: TemplateArgs, mode: OutputMode) -> Result<(), CliError> {
    match args.command {
        TemplateCommand::List => {
            let list = all_builtin_templates()?;
            #[derive(Serialize)]
            struct TplSummary {
                id: String,
                version: u32,
                phases: usize,
                transitions: usize,
                description: String,
            }
            let summaries: Vec<TplSummary> = list
                .into_iter()
                .map(|t| TplSummary {
                    id: t.id,
                    version: t.version,
                    phases: t.phases.len(),
                    transitions: t.transitions.len(),
                    description: t.description,
                })
                .collect();
            emit(&summaries, mode, |rows| {
                for r in rows {
                    println!(
                        "{}\tv{}\t{} phases\t{}",
                        r.id, r.version, r.phases, r.description
                    );
                }
            })
        }
        TemplateCommand::Show { id } => {
            let tpl = builtin_template(&id)?;
            emit(&tpl, mode, |t| {
                println!(
                    "{} v{} ({} phases, initial={})",
                    t.id,
                    t.version,
                    t.phases.len(),
                    t.initial_phase
                );
                for p in &t.phases {
                    println!("  {}. {} ({})", p.order, p.id, p.name);
                }
            })
        }
        TemplateCommand::Validate { path } => {
            let raw = fs::read_to_string(&path)?;
            let tpl = LifecycleTemplate::from_toml_str(&raw)?;
            emit(&tpl.id, mode, |id| println!("Template `{id}` is valid."))
        }
    }
}
