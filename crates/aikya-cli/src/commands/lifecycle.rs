use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use aikya_domain::{
    builtin_template, Deliverable, GateContext, LifecycleEngine, LifecycleState, LifecycleTemplate,
    Manifest, TransitionKind, TransitionRule,
};
use aikya_store::{
    atomic_write_bytes, format_rfc3339_utc, unix_now, GlobalRegistry, ProjectStore,
    RegisteredProject,
};
use clap::{Args, Subcommand};
use serde::Serialize;

use crate::commands::{load_manifest_for_root, open_project_store, DB_FILENAME, MANIFEST_FILENAME};
use crate::error::CliError;
use crate::output::{print_json, OutputMode};

static UNIQUE_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Args)]
pub struct LifecycleArgs {
    #[command(subcommand)]
    pub command: LifecycleCommand,
}

#[derive(Debug, Subcommand)]
pub enum LifecycleCommand {
    #[command(about = "Show the active phase and available transitions.")]
    Status,
    #[command(about = "Show details and gates for the current lifecycle phase.")]
    Show,
    #[command(about = "List all phases in the active lifecycle template.")]
    Phases,
    #[command(about = "List transitions from the current phase or full template.")]
    Transitions {
        #[arg(long, help = "Include transitions for every template phase.")]
        all: bool,
    },
    #[command(about = "Evaluate gate readiness for a named lifecycle transition.")]
    Check {
        #[arg(help = "Specify the transition identifier to evaluate.")]
        transition_id: String,
        #[arg(long, help = "Supply a rationale for backward or reopen checks.")]
        rationale: Option<String>,
    },
    #[command(about = "Apply a lifecycle transition after all gates pass.")]
    Advance {
        #[arg(help = "Specify the transition identifier to apply.")]
        transition_id: String,
        #[arg(long, default_value = "cli", help = "Specify the actor for the audit record.")]
        actor: String,
        #[arg(long, help = "Provide a reason for the transition.")]
        rationale: Option<String>,
    },
    #[command(about = "Move the project backward to an earlier lifecycle phase.")]
    Rollback {
        #[arg(help = "Specify the backward transition identifier.")]
        transition_id: Option<String>,
        #[arg(long, help = "Specify the target phase identifier.")]
        to: Option<String>,
        #[arg(long, default_value = "cli", help = "Specify the actor for the audit record.")]
        actor: String,
        #[arg(long, default_value = "", help = "Provide a required rollback rationale.")]
        rationale: String,
    },
    #[command(about = "Reopen a terminal project into an active lifecycle phase.")]
    Reopen {
        #[arg(help = "Specify the reopen transition identifier.")]
        transition_id: Option<String>,
        #[arg(long, help = "Specify the target phase identifier.")]
        to: Option<String>,
        #[arg(long, default_value = "cli", help = "Specify the actor for the audit record.")]
        actor: String,
        #[arg(long, default_value = "", help = "Provide a required reopen rationale.")]
        rationale: String,
    },
    #[command(about = "Migrate a project explicitly to another lifecycle template version.")]
    Migrate {
        #[arg(long, value_name = "SPEC", help = "Specify target template as id@version or TOML path.")]
        to: Option<String>,
        #[arg(long, value_name = "ID", help = "Specify target template identifier.")]
        template: Option<String>,
        #[arg(long, value_name = "VERSION", help = "Specify target template version number.")]
        template_version: Option<u32>,
        #[arg(long, value_name = "PATH", help = "Load target template from a TOML file.")]
        template_file: Option<PathBuf>,
        #[arg(long = "map", value_name = "OLD=NEW", help = "Map a source phase identifier to a target phase.")]
        maps: Vec<String>,
        #[arg(long, help = "Preview migration mapping without changing project files.")]
        dry_run: bool,
        #[arg(long, default_value = "cli", help = "Specify the actor for the audit record.")]
        actor: String,
        #[arg(long, default_value = "Explicit template migration", help = "Provide a migration rationale.")]
        rationale: String,
    },
    #[command(about = "Show recorded lifecycle transitions and migrations in order.")]
    History,
}

pub fn handle(
    args: LifecycleArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let (root, mut store) = open_project_store(project_opt)?;
    let state = store.project_state()?;
    let manifest_opt = load_optional_manifest(&root)?;

    match args.command {
        LifecycleCommand::Status => {
            let tpl = load_template_for_state(&root, &state)?;
            let available: Vec<String> =
                LifecycleEngine::available_transitions(&tpl, &state.current_phase)?
                    .into_iter()
                    .map(|t| t.id.clone())
                    .collect();
            let pin_matches = manifest_opt
                .as_ref()
                .map(|m| LifecycleEngine::verify_template_pin(m, &state).is_ok())
                .unwrap_or(true);
            #[derive(Serialize)]
            struct StatusOut {
                current_phase: String,
                template: String,
                template_version: u32,
                pin_matches: bool,
                manifest_template: Option<String>,
                manifest_template_version: Option<u32>,
                available_transitions: Vec<String>,
            }
            let out = StatusOut {
                current_phase: state.current_phase,
                template: tpl.id,
                template_version: tpl.version,
                pin_matches,
                manifest_template: manifest_opt.as_ref().map(|m| m.lifecycle.template.clone()),
                manifest_template_version: manifest_opt.as_ref().map(|m| m.lifecycle.template_version),
                available_transitions: available,
            };
            emit_mode(
                &out,
                mode,
                |o| {
                    println!(
                        "phase={} template={}@{} pin_ok={} transitions={}",
                        o.current_phase,
                        o.template,
                        o.template_version,
                        o.pin_matches,
                        o.available_transitions.join(",")
                    );
                },
                |o| {
                    println!(
                        "{}\t{}\t{}\t{}\t{}",
                        o.current_phase,
                        o.template,
                        o.template_version,
                        o.pin_matches,
                        o.available_transitions.join(",")
                    );
                },
            )
        }
        LifecycleCommand::Show => {
            let tpl = load_template_for_state(&root, &state)?;
            let phase = tpl
                .phase(&state.current_phase)
                .cloned()
                .ok_or_else(|| aikya_domain::DomainError::UnknownPhase(state.current_phase.clone()))?;
            let deliverables = store.list_deliverables(Some(&state.current_phase))?;
            let open_items: Vec<String> = store
                .list_work_items(None, None)?
                .into_iter()
                .filter(|w| w.phase_id.as_deref() == Some(state.current_phase.as_str()) && !w.status.is_closed())
                .map(|w| w.key)
                .collect();
            let transitions: Vec<TransitionRule> =
                LifecycleEngine::available_transitions(&tpl, &state.current_phase)?
                    .into_iter()
                    .cloned()
                    .collect();
            #[derive(Serialize)]
            struct PhaseShowOut {
                template_id: String,
                template_version: u32,
                phase: aikya_domain::PhaseDefinition,
                deliverables: Vec<Deliverable>,
                open_items: Vec<String>,
                transitions: Vec<TransitionRule>,
            }
            let out = PhaseShowOut {
                template_id: tpl.id,
                template_version: tpl.version,
                phase,
                deliverables,
                open_items,
                transitions,
            };
            emit_mode(
                &out,
                mode,
                |o| {
                    println!(
                        "Phase {} ({}) in {} v{}",
                        o.phase.id, o.phase.name, o.template_id, o.template_version
                    );
                    println!("  description: {}", o.phase.description);
                    println!("  required_deliverables: {}", o.phase.required_deliverables.join(", "));
                    println!("  open_items: {}", o.open_items.join(", "));
                    for t in &o.transitions {
                        println!("  transition: {} ({} -> {}, {})", t.id, t.from, t.to, t.kind);
                    }
                },
                |o| {
                    println!(
                        "{}\t{}\t{}\t{}\t{}",
                        o.phase.order,
                        o.phase.id,
                        o.phase.name,
                        o.phase.terminal,
                        o.transitions.len()
                    );
                },
            )
        }
        LifecycleCommand::Phases => {
            let tpl = load_template_for_state(&root, &state)?;
            emit_mode(
                &tpl.phases,
                mode,
                |phases| {
                    for p in phases {
                        let marker = if p.id == state.current_phase { "*" } else { " " };
                        println!(
                            "{} {}. {} ({}) terminal={} deliverables={}",
                            marker,
                            p.order,
                            p.id,
                            p.name,
                            p.terminal,
                            p.required_deliverables.join(",")
                        );
                    }
                },
                |phases| {
                    for p in phases {
                        println!(
                            "{}\t{}\t{}\t{}\t{}",
                            p.order,
                            p.id,
                            p.name,
                            p.terminal,
                            p.required_deliverables.join(",")
                        );
                    }
                },
            )
        }
        LifecycleCommand::Transitions { all } => {
            let tpl = load_template_for_state(&root, &state)?;
            let rows: Vec<&TransitionRule> = if all {
                tpl.transitions.iter().collect()
            } else {
                LifecycleEngine::available_transitions(&tpl, &state.current_phase)?
            };
            emit_mode(
                &rows,
                mode,
                |list| {
                    for t in list {
                        println!(
                            "{}\t{} -> {}\t{}\tapproval={}\tworkflows={:?}",
                            t.id, t.from, t.to, t.kind, t.requires_approval, t.min_passed_workflows
                        );
                    }
                },
                |list| {
                    for t in list {
                        let wfs: Vec<&str> = t.min_passed_workflows.iter().map(|w| w.as_str()).collect();
                        println!(
                            "{}\t{}\t{}\t{}\t{}\t{}",
                            t.id,
                            t.from,
                            t.to,
                            t.kind,
                            t.requires_approval,
                            wfs.join(",")
                        );
                    }
                },
            )
        }
        LifecycleCommand::Check {
            transition_id,
            rationale,
        } => {
            let tpl = load_template_for_state(&root, &state)?;
            if let Some(ref m) = manifest_opt {
                LifecycleEngine::verify_template_pin(m, &state)?;
            }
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
            let eval = LifecycleEngine::evaluate_transition_with_rationale(
                &tpl,
                &state,
                &transition_id,
                &ctx,
                rationale.as_deref(),
            )?;
            emit_mode(
                &eval,
                mode,
                |e| {
                    println!(
                        "transition={} allowed={} reasons={}",
                        e.transition_id,
                        e.allowed,
                        e.blocking_reasons.join(" | ")
                    );
                },
                |e| {
                    println!(
                        "{}\t{}\t{}\t{}\t{}",
                        e.transition_id,
                        e.from_phase,
                        e.to_phase,
                        e.allowed,
                        sanitize_tsv(&e.blocking_reasons.join(" | "))
                    );
                },
            )
        }
        LifecycleCommand::Advance {
            transition_id,
            actor,
            rationale,
        } => {
            let tpl = load_template_for_state(&root, &state)?;
            if let Some(ref m) = manifest_opt {
                LifecycleEngine::verify_template_pin(m, &state)?;
            }
            let rule_kind = tpl
                .transitions
                .iter()
                .find(|t| t.id == transition_id)
                .map(|t| t.kind);
            let final_rationale = match (rule_kind, rationale) {
                (Some(TransitionKind::Backward | TransitionKind::Reopen), Some(r)) => r,
                (Some(TransitionKind::Backward | TransitionKind::Reopen), None) => String::new(),
                (_, Some(r)) => r,
                (_, None) => "Lifecycle transition".to_string(),
            };
            execute_transition(
                &root,
                &mut store,
                manifest_opt.as_ref(),
                &tpl,
                &transition_id,
                &actor,
                &final_rationale,
                mode,
            )
        }
        LifecycleCommand::Rollback {
            transition_id,
            to,
            actor,
            rationale,
        } => {
            let tpl = load_template_for_state(&root, &state)?;
            if let Some(ref m) = manifest_opt {
                LifecycleEngine::verify_template_pin(m, &state)?;
            }
            let chosen = select_transition_by_kind(
                &tpl,
                &state.current_phase,
                TransitionKind::Backward,
                transition_id.as_deref(),
                to.as_deref(),
            )?;
            execute_transition(
                &root,
                &mut store,
                manifest_opt.as_ref(),
                &tpl,
                &chosen,
                &actor,
                &rationale,
                mode,
            )
        }
        LifecycleCommand::Reopen {
            transition_id,
            to,
            actor,
            rationale,
        } => {
            let tpl = load_template_for_state(&root, &state)?;
            if let Some(ref m) = manifest_opt {
                LifecycleEngine::verify_template_pin(m, &state)?;
            }
            let chosen = select_transition_by_kind(
                &tpl,
                &state.current_phase,
                TransitionKind::Reopen,
                transition_id.as_deref(),
                to.as_deref(),
            )?;
            execute_transition(
                &root,
                &mut store,
                manifest_opt.as_ref(),
                &tpl,
                &chosen,
                &actor,
                &rationale,
                mode,
            )
        }
        LifecycleCommand::Migrate {
            to,
            template,
            template_version,
            template_file,
            maps,
            dry_run,
            actor,
            rationale,
        } => {
            let target_tpl = resolve_target_template(
                to.as_deref(),
                template.as_deref(),
                template_version,
                template_file.as_deref(),
            )?;
            let phase_map = parse_phase_mappings(&maps)?;
            let current_tpl = load_template_for_state(&root, &state).ok();
            let now = unix_now();

            if dry_run {
                let plan = LifecycleEngine::plan_migration(
                    current_tpl.as_ref(),
                    &target_tpl,
                    &state,
                    &phase_map,
                )?;
                return emit_mode(
                    &plan,
                    mode,
                    |p| {
                        println!(
                            "Dry run: {}@{} ({}) -> {}@{} ({})",
                            p.from_template_id,
                            p.from_template_version,
                            p.from_phase,
                            p.to_template_id,
                            p.to_template_version,
                            p.to_phase
                        );
                    },
                    |p| {
                        println!(
                            "{}\t{}\t{}\t{}\t{}\t{}",
                            p.from_template_id,
                            p.from_template_version,
                            p.from_phase,
                            p.to_template_id,
                            p.to_template_version,
                            p.to_phase
                        );
                    },
                );
            }

            let (plan, entry) = store.migrate_lifecycle(
                current_tpl.as_ref(),
                &target_tpl,
                &phase_map,
                &actor,
                &rationale,
                now,
            )?;

            if let Some(mut manifest) = manifest_opt {
                manifest.lifecycle.template = plan.to_template_id.clone();
                manifest.lifecycle.template_version = plan.to_template_version;
                let toml_text = manifest.to_toml_string()?;
                atomic_write_bytes(&root.join(MANIFEST_FILENAME), toml_text.as_bytes(), 0o644)?;
            }

            if let Ok(updated_state) = store.project_state() {
                sync_registry(&root, &updated_state, now);
            }

            #[derive(Serialize)]
            struct MigrateOut {
                plan: aikya_domain::LifecycleMigrationPlan,
                history: aikya_domain::LifecycleHistoryEntry,
            }
            let out = MigrateOut { plan, history: entry };
            emit_mode(
                &out,
                mode,
                |o| {
                    println!(
                        "Migrated {}@{} ({}) -> {}@{} ({})",
                        o.plan.from_template_id,
                        o.plan.from_template_version,
                        o.plan.from_phase,
                        o.plan.to_template_id,
                        o.plan.to_template_version,
                        o.plan.to_phase
                    );
                },
                |o| {
                    println!(
                        "{}\t{}\t{}\t{}\t{}\t{}",
                        o.plan.from_template_id,
                        o.plan.from_template_version,
                        o.plan.from_phase,
                        o.plan.to_template_id,
                        o.plan.to_template_version,
                        o.plan.to_phase
                    );
                },
            )
        }
        LifecycleCommand::History => {
            let hist = store.list_lifecycle_history()?;
            emit_mode(
                &hist,
                mode,
                |list| {
                    for h in list {
                        println!(
                            "{}\t{}\t{}\t{} -> {}\t{}",
                            format_rfc3339_utc(h.created_at),
                            h.kind,
                            h.transition_id,
                            h.from_phase.as_deref().unwrap_or("-"),
                            h.to_phase,
                            h.actor
                        );
                    }
                },
                |list| {
                    for h in list {
                        println!(
                            "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                            format_rfc3339_utc(h.created_at),
                            h.kind,
                            h.transition_id,
                            h.from_phase.as_deref().unwrap_or("-"),
                            h.to_phase,
                            h.actor,
                            sanitize_tsv(&h.rationale)
                        );
                    }
                },
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn execute_transition(
    root: &Path,
    store: &mut ProjectStore,
    manifest_opt: Option<&Manifest>,
    tpl: &LifecycleTemplate,
    transition_id: &str,
    actor: &str,
    rationale: &str,
    mode: OutputMode,
) -> Result<(), CliError> {
    let now = unix_now();
    let hist_id = next_unique_id("lh");
    let entry = match manifest_opt {
        Some(m) => {
            store.transition_lifecycle_pinned(m, tpl, transition_id, &hist_id, actor, rationale, now)?
        }
        None => store.transition_lifecycle(tpl, transition_id, &hist_id, actor, rationale, now)?,
    };
    if let Ok(updated_state) = store.project_state() {
        sync_registry(root, &updated_state, now);
    }
    emit_mode(
        &entry,
        mode,
        |e| {
            println!(
                "Transitioned {} -> {} ({})",
                e.from_phase.as_deref().unwrap_or("-"),
                e.to_phase,
                e.transition_id
            );
        },
        |e| {
            println!(
                "{}\t{}\t{}\t{}\t{}",
                e.transition_id,
                e.kind,
                e.from_phase.as_deref().unwrap_or("-"),
                e.to_phase,
                e.actor
            );
        },
    )
}

fn select_transition_by_kind(
    tpl: &LifecycleTemplate,
    current_phase: &str,
    kind: TransitionKind,
    explicit_id: Option<&str>,
    to_phase: Option<&str>,
) -> Result<String, CliError> {
    if let Some(id) = explicit_id {
        return Ok(id.to_string());
    }
    let candidates: Vec<&TransitionRule> = LifecycleEngine::available_transitions(tpl, current_phase)?
        .into_iter()
        .filter(|t| t.kind == kind)
        .filter(|t| to_phase.is_none_or(|target| t.to == target))
        .collect();
    match candidates.len() {
        0 => Err(CliError::NotFound(format!(
            "no `{kind}` transition exists from phase `{current_phase}`"
        ))),
        1 => Ok(candidates[0].id.clone()),
        _ => {
            let ids: Vec<&str> = candidates.iter().map(|c| c.id.as_str()).collect();
            Err(CliError::InvalidArgs(format!(
                "multiple `{kind}` transitions exist from `{current_phase}`: {}",
                ids.join(", ")
            )))
        }
    }
}

fn resolve_target_template(
    to_spec: Option<&str>,
    template: Option<&str>,
    template_version: Option<u32>,
    template_file: Option<&Path>,
) -> Result<LifecycleTemplate, CliError> {
    if let Some(path) = template_file {
        let raw = fs::read_to_string(path)?;
        return LifecycleTemplate::from_toml_str(&raw).map_err(Into::into);
    }
    if let Some(spec) = to_spec {
        let as_path = Path::new(spec);
        if as_path.is_file() {
            let raw = fs::read_to_string(as_path)?;
            return LifecycleTemplate::from_toml_str(&raw).map_err(Into::into);
        }
        let (id, ver) = match spec.split_once('@') {
            Some((id_part, ver_part)) => {
                let parsed: u32 = ver_part.parse().map_err(|_| {
                    CliError::InvalidArgs(format!("invalid template version `{ver_part}` in `{spec}`"))
                })?;
                (id_part, Some(parsed))
            }
            None => (spec, template_version),
        };
        let tpl = builtin_template(id)?;
        if let Some(expected_ver) = ver {
            if tpl.version != expected_ver {
                return Err(CliError::NotFound(format!(
                    "built-in template `{id}` has version {}, not {expected_ver}",
                    tpl.version
                )));
            }
        }
        return Ok(tpl);
    }
    if let Some(id) = template {
        let tpl = builtin_template(id)?;
        if let Some(expected_ver) = template_version {
            if tpl.version != expected_ver {
                return Err(CliError::NotFound(format!(
                    "built-in template `{id}` has version {}, not {expected_ver}",
                    tpl.version
                )));
            }
        }
        return Ok(tpl);
    }
    Err(CliError::InvalidArgs(
        "specify `--to <template>@<version>`, `--template <id>`, or `--template-file <path>`"
            .to_string(),
    ))
}

fn parse_phase_mappings(raw_maps: &[String]) -> Result<BTreeMap<String, String>, CliError> {
    let mut map = BTreeMap::new();
    for entry in raw_maps {
        let (old_p, new_p) = entry.split_once('=').ok_or_else(|| {
            CliError::InvalidArgs(format!("invalid phase mapping `{entry}`; expected old=new"))
        })?;
        let old_trimmed = old_p.trim();
        let new_trimmed = new_p.trim();
        if old_trimmed.is_empty() || new_trimmed.is_empty() {
            return Err(CliError::InvalidArgs(format!(
                "phase mapping `{entry}` must use non-empty identifiers"
            )));
        }
        map.insert(old_trimmed.to_string(), new_trimmed.to_string());
    }
    Ok(map)
}

fn load_optional_manifest(root: &Path) -> Result<Option<Manifest>, CliError> {
    let path = root.join(MANIFEST_FILENAME);
    if !path.is_file() {
        return Ok(None);
    }
    load_manifest_for_root(root, None).map(Some)
}

fn load_template_for_state(root: &Path, state: &LifecycleState) -> Result<LifecycleTemplate, CliError> {
    if let Ok(tpl) = builtin_template(&state.template_id) {
        if tpl.version == state.template_version {
            return Ok(tpl);
        }
    }
    let local_custom = root
        .join("templates")
        .join(format!("{}.toml", state.template_id));
    if local_custom.is_file() {
        let raw = fs::read_to_string(&local_custom)?;
        let tpl = LifecycleTemplate::from_toml_str(&raw)?;
        if tpl.id == state.template_id && tpl.version == state.template_version {
            return Ok(tpl);
        }
    }
    Err(aikya_domain::DomainError::UnknownTemplate(format!(
        "{}@{}",
        state.template_id, state.template_version
    ))
    .into())
}

fn sync_registry(root: &Path, state: &LifecycleState, now: i64) {
    if let Ok(mut reg) = GlobalRegistry::open_default() {
        let _ = reg.upsert(&RegisteredProject {
            project_id: state.project_id.clone(),
            slug: state.slug.clone(),
            name: state.name.clone(),
            root_path: root.to_string_lossy().into_owned(),
            manifest_path: root.join(MANIFEST_FILENAME).to_string_lossy().into_owned(),
            db_path: root.join(DB_FILENAME).to_string_lossy().into_owned(),
            template_id: state.template_id.clone(),
            template_version: state.template_version,
            current_phase: state.current_phase.clone(),
            last_opened_at: now,
            updated_at: now,
        });
    }
}

fn next_unique_id(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = UNIQUE_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    format!("{prefix}-{nanos}-{pid}-{seq}")
}

fn sanitize_tsv(value: &str) -> String {
    value.replace(['\t', '\n', '\r'], " ")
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
    use aikya_domain::{
        Approval, ApprovalDecision, ApprovalTargetType, Deliverable, DeliverableStatus, Manifest,
        ToolchainKind,
    };
    use tempfile::tempdir;

    fn setup_minimal_project() -> (tempfile::TempDir, PathBuf) {
        let dir = tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let manifest = Manifest::new(
            "proj-lc-test",
            "lc-test",
            "Lifecycle Test",
            "minimal-v1",
            Some(ToolchainKind::Rust),
        )
        .unwrap();
        fs::write(root.join(".aikya.toml"), manifest.to_toml_string().unwrap()).unwrap();
        let mut store = ProjectStore::open(root.join(".aikya.db")).unwrap();
        store
            .init_project(&manifest, &root.to_string_lossy(), "tester", 100)
            .unwrap();
        (dir, root)
    }

    #[test]
    fn phase_mapping_parser_validates_syntax() {
        let parsed = parse_phase_mappings(&["active=development".into(), "paused=design".into()])
            .expect("valid mapping parses");
        assert_eq!(parsed.get("active").map(String::as_str), Some("development"));
        assert!(parse_phase_mappings(&["missing-equals".into()]).is_err());
        assert!(parse_phase_mappings(&["=target".into()]).is_err());
    }

    #[test]
    fn unique_id_generator_does_not_collide_within_same_call_burst() {
        let a = next_unique_id("lh");
        let b = next_unique_id("lh");
        assert_ne!(a, b);
    }

    #[test]
    fn target_template_resolution_rejects_version_mismatch() {
        let err = resolve_target_template(Some("software-v1@99"), None, None, None).unwrap_err();
        assert_eq!(err.exit_code(), crate::error::ExitCode::NotFound);
    }

    #[test]
    fn lifecycle_subcommands_cover_status_rollback_reopen_migrate_and_pin_mismatch() {
        let _guard = crate::commands::test_env_lock()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let state_dir = tempdir().unwrap();
        let _xdg = crate::commands::TestScopedEnv::set("XDG_STATE_HOME", state_dir.path());
        let (_dir, root) = setup_minimal_project();

        for mode in [OutputMode::Human, OutputMode::Tsv, OutputMode::Quiet, OutputMode::Json] {
            handle(LifecycleArgs { command: LifecycleCommand::Status }, Some(&root), mode).unwrap();
            handle(LifecycleArgs { command: LifecycleCommand::Show }, Some(&root), mode).unwrap();
            handle(LifecycleArgs { command: LifecycleCommand::Phases }, Some(&root), mode).unwrap();
            handle(
                LifecycleArgs {
                    command: LifecycleCommand::Transitions { all: true },
                },
                Some(&root),
                mode,
            )
            .unwrap();
            handle(LifecycleArgs { command: LifecycleCommand::History }, Some(&root), mode).unwrap();
        }

        // Advance active -> paused.
        handle(
            LifecycleArgs {
                command: LifecycleCommand::Advance {
                    transition_id: "active-to-paused".into(),
                    actor: "cli".into(),
                    rationale: None,
                },
            },
            Some(&root),
            OutputMode::Quiet,
        )
        .unwrap();

        // Rollback without rationale must exit 6 (PolicyRefusal).
        let rb_err = handle(
            LifecycleArgs {
                command: LifecycleCommand::Rollback {
                    transition_id: None,
                    to: None,
                    actor: "cli".into(),
                    rationale: "  ".into(),
                },
            },
            Some(&root),
            OutputMode::Quiet,
        )
        .unwrap_err();
        assert_eq!(rb_err.exit_code(), crate::error::ExitCode::PolicyRefusal);

        handle(
            LifecycleArgs {
                command: LifecycleCommand::Rollback {
                    transition_id: None,
                    to: None,
                    actor: "cli".into(),
                    rationale: "Resume active".into(),
                },
            },
            Some(&root),
            OutputMode::Quiet,
        )
        .unwrap();

        // Complete minimal-v1 after delivering summary-note, then test reopen.
        let mut store = ProjectStore::open(root.join(".aikya.db")).unwrap();
        store
            .create_deliverable(
                &Deliverable {
                    id: "d-sum".into(),
                    key: "summary-note".into(),
                    title: "Summary".into(),
                    description: String::new(),
                    milestone_id: None,
                    phase_id: "active".into(),
                    status: DeliverableStatus::Accepted,
                    evidence_uri: Some("README.md".into()),
                    evidence_sha256: None,
                    created_at: 200,
                    updated_at: 200,
                },
                "cli",
            )
            .unwrap();
        drop(store);

        handle(
            LifecycleArgs {
                command: LifecycleCommand::Advance {
                    transition_id: "active-to-completed".into(),
                    actor: "cli".into(),
                    rationale: None,
                },
            },
            Some(&root),
            OutputMode::Quiet,
        )
        .unwrap();

        handle(
            LifecycleArgs {
                command: LifecycleCommand::Reopen {
                    transition_id: None,
                    to: None,
                    actor: "cli".into(),
                    rationale: "Add feature".into(),
                },
            },
            Some(&root),
            OutputMode::Quiet,
        )
        .unwrap();

        // Dry-run and live migrate minimal-v1 -> software-v1.
        handle(
            LifecycleArgs {
                command: LifecycleCommand::Migrate {
                    to: Some("software-v1@1".into()),
                    template: None,
                    template_version: None,
                    template_file: None,
                    maps: vec!["active=initiation".into()],
                    dry_run: true,
                    actor: "cli".into(),
                    rationale: "Upgrade".into(),
                },
            },
            Some(&root),
            OutputMode::Quiet,
        )
        .unwrap();

        handle(
            LifecycleArgs {
                command: LifecycleCommand::Migrate {
                    to: Some("software-v1@1".into()),
                    template: None,
                    template_version: None,
                    template_file: None,
                    maps: vec!["active=initiation".into()],
                    dry_run: false,
                    actor: "cli".into(),
                    rationale: "Upgrade".into(),
                },
            },
            Some(&root),
            OutputMode::Quiet,
        )
        .unwrap();
        let migrated_manifest = load_manifest_for_root(&root, None).unwrap();
        assert_eq!(migrated_manifest.lifecycle.template, "software-v1");

        // Introduce pin mismatch in .aikya.toml and verify advance refuses with exit 6.
        let mut drifted = migrated_manifest.clone();
        drifted.lifecycle.template = "minimal-v1".into();
        fs::write(root.join(".aikya.toml"), drifted.to_toml_string().unwrap()).unwrap();
        let mut store = ProjectStore::open(root.join(".aikya.db")).unwrap();
        store
            .record_approval(&Approval {
                id: "app-mig".into(),
                target_type: ApprovalTargetType::LifecycleTransition,
                target_id: "approve-initiation".into(),
                decision: ApprovalDecision::Approved,
                actor: "lead".into(),
                rationale: "ok".into(),
                created_at: 210,
                decided_at: Some(210),
            })
            .unwrap();
        drop(store);

        let pin_err = handle(
            LifecycleArgs {
                command: LifecycleCommand::Advance {
                    transition_id: "approve-initiation".into(),
                    actor: "cli".into(),
                    rationale: None,
                },
            },
            Some(&root),
            OutputMode::Quiet,
        )
        .unwrap_err();
        assert_eq!(pin_err.exit_code(), crate::error::ExitCode::PolicyRefusal);
    }
}
