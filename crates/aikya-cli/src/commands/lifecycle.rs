use std::path::Path;

use aikya_domain::{builtin_template, GateContext, LifecycleEngine};
use aikya_store::unix_now;
use clap::{Args, Subcommand};
use serde::Serialize;

use crate::commands::{emit, open_project_store};
use crate::error::CliError;
use crate::output::OutputMode;

#[derive(Debug, Args)]
pub struct LifecycleArgs {
    #[command(subcommand)]
    pub command: LifecycleCommand,
}

#[derive(Debug, Subcommand)]
pub enum LifecycleCommand {
    #[command(about = "Show current phase and available transitions.")]
    Status,
    #[command(about = "List phases defined by the active template.")]
    Phases,
    #[command(about = "Check gate readiness for a lifecycle transition.")]
    Check {
        #[arg(help = "Transition identifier to evaluate.")]
        transition_id: String,
    },
    #[command(about = "Execute a lifecycle transition after gate checks pass.")]
    Advance {
        #[arg(help = "Transition identifier to apply.")]
        transition_id: String,
        #[arg(long, default_value = "cli", help = "Actor recorded on the audit event.")]
        actor: String,
        #[arg(long, default_value = "Lifecycle transition", help = "Reason recorded on the transition.")]
        rationale: String,
    },
    #[command(about = "Show recorded lifecycle transition history.")]
    History,
}

pub fn handle(
    args: LifecycleArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let (_, mut store) = open_project_store(project_opt)?;
    let state = store.project_state()?;
    let tpl = builtin_template(&state.template_id)?;

    match args.command {
        LifecycleCommand::Status => {
            let available: Vec<_> =
                LifecycleEngine::available_transitions(&tpl, &state.current_phase)?
                    .into_iter()
                    .map(|t| t.id.clone())
                    .collect();
            #[derive(Serialize)]
            struct StatusOut {
                current_phase: String,
                template: String,
                available_transitions: Vec<String>,
            }
            let out = StatusOut {
                current_phase: state.current_phase,
                template: tpl.id,
                available_transitions: available,
            };
            emit(&out, mode, |o| {
                println!(
                    "phase={} template={} transitions={}",
                    o.current_phase,
                    o.template,
                    o.available_transitions.join(",")
                );
            })
        }
        LifecycleCommand::Phases => emit(&tpl.phases, mode, |phases| {
            for p in phases {
                println!("{}\t{}\t{}\tterminal={}", p.order, p.id, p.name, p.terminal);
            }
        }),
        LifecycleCommand::Check { transition_id } => {
            let items = store.list_work_items(None, None)?;
            let deliverables = store.list_deliverables(None)?;
            let approvals = store.list_approvals()?;
            let workflows = store.list_workflow_executions()?;
            let ctx = GateContext {
                work_items: &items,
                deliverables: &deliverables,
                approvals: &approvals,
                workflows: &workflows,
            };
            let eval =
                LifecycleEngine::evaluate_transition(&tpl, &state, &transition_id, &ctx)?;
            emit(&eval, mode, |e| {
                println!(
                    "transition={} allowed={} reasons={}",
                    e.transition_id,
                    e.allowed,
                    e.blocking_reasons.join("; ")
                );
            })
        }
        LifecycleCommand::Advance {
            transition_id,
            actor,
            rationale,
        } => {
            let now = unix_now();
            let entry = store.transition_lifecycle(
                &tpl,
                &transition_id,
                &format!("lh-{now}"),
                &actor,
                &rationale,
                now,
            )?;
            emit(&entry, mode, |e| {
                println!(
                    "Transitioned {} -> {} ({})",
                    e.from_phase, e.to_phase, e.transition_id
                );
            })
        }
        LifecycleCommand::History => {
            let hist = store.list_lifecycle_history()?;
            emit(&hist, mode, |list| {
                for h in list {
                    println!(
                        "{}\t{}\t{} -> {}\t{}",
                        h.created_at, h.transition_id, h.from_phase, h.to_phase, h.actor
                    );
                }
            })
        }
    }
}
