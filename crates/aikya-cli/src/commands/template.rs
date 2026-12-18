use std::fs;
use std::path::PathBuf;

use aikya_domain::{all_builtin_templates, builtin_template, LifecycleTemplate};
use clap::{Args, Subcommand};
use serde::Serialize;

use crate::error::CliError;
use crate::output::{print_json, OutputMode};

#[derive(Debug, Args)]
pub struct TemplateArgs {
    #[command(subcommand)]
    pub command: TemplateCommand,
}

#[derive(Debug, Subcommand)]
pub enum TemplateCommand {
    #[command(about = "List built-in lifecycle templates.")]
    List,
    #[command(about = "Show phases and transitions for a lifecycle template.")]
    Show {
        #[arg(help = "Specify the template identifier or TOML file path.")]
        id: String,
    },
    #[command(about = "Validate a lifecycle template TOML file against all invariants.")]
    Validate {
        #[arg(help = "Specify the path to the template TOML file.")]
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
            emit_mode(
                &summaries,
                mode,
                |rows| {
                    for r in rows {
                        println!(
                            "{}\tv{}\t{} phases\t{}",
                            r.id, r.version, r.phases, r.description
                        );
                    }
                },
                |rows| {
                    for r in rows {
                        println!(
                            "{}\t{}\t{}\t{}\t{}",
                            r.id,
                            r.version,
                            r.phases,
                            r.transitions,
                            r.description.replace(['\t', '\n', '\r'], " ")
                        );
                    }
                },
            )
        }
        TemplateCommand::Show { id } => {
            let path = PathBuf::from(&id);
            let tpl = if path.is_file() {
                let raw = fs::read_to_string(&path)?;
                LifecycleTemplate::from_toml_str(&raw)?
            } else {
                builtin_template(&id)?
            };
            emit_mode(
                &tpl,
                mode,
                |t| {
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
                    for tr in &t.transitions {
                        println!("  transition: {} [{} -> {}, {}]", tr.id, tr.from, tr.to, tr.kind);
                    }
                },
                |t| {
                    for p in &t.phases {
                        println!(
                            "{}\t{}\t{}\t{}\t{}\t{}",
                            t.id, t.version, p.order, p.id, p.name, p.terminal
                        );
                    }
                },
            )
        }
        TemplateCommand::Validate { path } => {
            let raw = fs::read_to_string(&path)?;
            let tpl = LifecycleTemplate::from_toml_str(&raw)?;
            #[derive(Serialize)]
            struct ValidatedOut {
                id: String,
                version: u32,
                phases: usize,
                transitions: usize,
                valid: bool,
            }
            let out = ValidatedOut {
                id: tpl.id,
                version: tpl.version,
                phases: tpl.phases.len(),
                transitions: tpl.transitions.len(),
                valid: true,
            };
            emit_mode(
                &out,
                mode,
                |o| println!("Template `{}` v{} is valid.", o.id, o.version),
                |o| println!("{}\t{}\t{}\t{}\t{}", o.id, o.version, o.phases, o.transitions, o.valid),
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

    #[test]
    fn template_list_and_show_succeed_in_all_output_modes() {
        for mode in [OutputMode::Human, OutputMode::Tsv, OutputMode::Quiet, OutputMode::Json] {
            handle(
                TemplateArgs {
                    command: TemplateCommand::List,
                },
                mode,
            )
            .unwrap();
            handle(
                TemplateArgs {
                    command: TemplateCommand::Show {
                        id: "software-v1".into(),
                    },
                },
                mode,
            )
            .unwrap();
        }
    }
}
