use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::audit::{Approval, ApprovalDecision, ApprovalTargetType};
use crate::error::{DomainError, DomainResult};
use crate::manifest::Manifest;
use crate::milestone::{Deliverable, DeliverableStatus};
use crate::template::{LifecycleTemplate, TransitionKind, TransitionRule};
use crate::work_item::{WorkItem, WorkItemKind};
use crate::workflow::{ExecutionStatus, WorkflowExecution, WorkflowKind};

/// State Machine 1: Persisted project lifecycle position.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleState {
    pub project_id: String,
    pub slug: String,
    pub name: String,
    pub root_path: String,
    pub template_id: String,
    pub template_version: u32,
    pub current_phase: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// State Machine 1: Recorded lifecycle transition, init, or migration event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleHistoryEntry {
    pub id: String,
    pub transition_id: String,
    pub kind: TransitionKind,
    pub from_phase: Option<String>,
    pub to_phase: String,
    pub template_id: String,
    pub template_version: u32,
    pub actor: String,
    pub rationale: String,
    pub approval_id: Option<String>,
    pub created_at: i64,
}

/// Snapshot of domain evidence passed into the zero-I/O lifecycle gate checker.
#[derive(Debug, Clone, Default)]
pub struct GateContext<'a> {
    pub work_items: &'a [WorkItem],
    pub deliverables: &'a [Deliverable],
    pub approvals: &'a [Approval],
    pub workflows: &'a [WorkflowExecution],
}

/// Detailed outcome of evaluating transition preconditions and gates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateEvaluation {
    pub transition_id: String,
    pub from_phase: String,
    pub to_phase: String,
    pub kind: TransitionKind,
    pub allowed: bool,
    pub missing_deliverables: Vec<String>,
    pub missing_approval: bool,
    pub missing_rationale: bool,
    pub open_phase_items: Vec<String>,
    pub open_defects: Vec<String>,
    pub missing_workflows: Vec<WorkflowKind>,
    pub passed_workflows: u32,
    pub required_workflows: u32,
    pub approval_id: Option<String>,
    pub blocking_reasons: Vec<String>,
}

/// Alias aligning gate evaluation with `LifecycleTransitionPlan` terminology.
pub type LifecycleTransitionPlan = GateEvaluation;

/// Explicit migration plan between pinned template versions or templates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleMigrationPlan {
    pub from_template_id: String,
    pub from_template_version: u32,
    pub to_template_id: String,
    pub to_template_version: u32,
    pub from_phase: String,
    pub to_phase: String,
    pub phase_mappings: BTreeMap<String, String>,
}

/// Zero-I/O lifecycle transition and gate verification engine.
pub struct LifecycleEngine;

impl LifecycleEngine {
    /// Verify that the manifest template pin matches persisted project state.
    pub fn verify_template_pin(manifest: &Manifest, state: &LifecycleState) -> DomainResult<()> {
        if manifest.lifecycle.template != state.template_id
            || manifest.lifecycle.template_version != state.template_version
        {
            return Err(DomainError::GateBlocked {
                transition: "template-pin".to_string(),
                reasons: vec![format!(
                    "manifest pins `{}@{}` while database pins `{}@{}`; run `aikya lifecycle migrate`",
                    manifest.lifecycle.template,
                    manifest.lifecycle.template_version,
                    state.template_id,
                    state.template_version
                )],
            });
        }
        Ok(())
    }

    /// Return all defined transitions originating from `current_phase`.
    pub fn available_transitions<'a>(
        template: &'a LifecycleTemplate,
        current_phase: &str,
    ) -> DomainResult<Vec<&'a TransitionRule>> {
        if template.phase(current_phase).is_none() {
            return Err(DomainError::UnknownPhase(current_phase.to_string()));
        }
        Ok(template.transitions_from(current_phase))
    }

    /// Evaluate gate readiness for `transition_id` without mutating state.
    pub fn evaluate_transition(
        template: &LifecycleTemplate,
        state: &LifecycleState,
        transition_id: &str,
        ctx: &GateContext<'_>,
    ) -> DomainResult<GateEvaluation> {
        Self::evaluate_transition_with_rationale(template, state, transition_id, ctx, None)
    }

    /// Evaluate gate readiness including optional transition rationale validation.
    pub fn evaluate_transition_with_rationale(
        template: &LifecycleTemplate,
        state: &LifecycleState,
        transition_id: &str,
        ctx: &GateContext<'_>,
        rationale: Option<&str>,
    ) -> DomainResult<GateEvaluation> {
        if state.template_id != template.id || state.template_version != template.version {
            return Err(DomainError::GateBlocked {
                transition: transition_id.to_string(),
                reasons: vec![format!(
                    "state pins template `{}@{}` while evaluator received `{}@{}`",
                    state.template_id, state.template_version, template.id, template.version
                )],
            });
        }

        let rule = template
            .transitions
            .iter()
            .find(|t| t.id == transition_id)
            .ok_or_else(|| {
                DomainError::UnknownTransition(
                    transition_id.to_string(),
                    state.current_phase.clone(),
                )
            })?;

        if rule.from != state.current_phase {
            return Err(DomainError::InvalidStateTransition {
                entity: format!("lifecycle:{}", state.slug),
                from: state.current_phase.clone(),
                to: rule.from.clone(),
            });
        }

        let mut blocking_reasons = Vec::new();
        let mut missing_rationale = false;
        if matches!(rule.kind, TransitionKind::Backward | TransitionKind::Reopen)
            && rationale.is_some_and(|r| r.trim().is_empty())
        {
            missing_rationale = true;
            blocking_reasons.push(format!(
                "transition `{}` requires a non-empty rationale",
                rule.id
            ));
        }

        // 1. Check required deliverables (merge phase + transition requirements).
        let mut required_deliv: BTreeSet<&str> = BTreeSet::new();
        if let Some(from_phase) = template.phase(&state.current_phase) {
            for d in &from_phase.required_deliverables {
                required_deliv.insert(d.as_str());
            }
        }
        for d in &rule.required_deliverables {
            required_deliv.insert(d.as_str());
        }

        let mut missing_deliverables = Vec::new();
        if rule.kind == TransitionKind::Forward {
            for req in required_deliv {
                let accepted = ctx.deliverables.iter().any(|d| {
                    d.key == req
                        && d.status == DeliverableStatus::Accepted
                        && d.phase_id == state.current_phase
                });
                if !accepted {
                    missing_deliverables.push(req.to_string());
                }
            }
            if !missing_deliverables.is_empty() {
                blocking_reasons.push(format!(
                    "required deliverables lack accepted status: {}",
                    missing_deliverables.join(", ")
                ));
            }
        }

        // 2. Check approval gate if required.
        let mut approval_id = None;
        let mut missing_approval = false;
        if rule.requires_approval {
            let latest_decided = ctx.approvals.iter().rfind(|a| {
                a.target_type == ApprovalTargetType::LifecycleTransition
                    && a.target_id == rule.id
                    && a.decision != ApprovalDecision::Pending
            });
            match latest_decided {
                Some(app) if app.decision == ApprovalDecision::Approved => {
                    approval_id = Some(app.id.clone());
                }
                _ => {
                    missing_approval = true;
                    blocking_reasons.push(format!(
                        "missing approved gate for transition `{}` (role `{}`)",
                        rule.id,
                        if rule.approval_role.is_empty() {
                            "any"
                        } else {
                            &rule.approval_role
                        }
                    ));
                }
            }
        }

        // 3. Check work item closure when required.
        let mut open_phase_items = Vec::new();
        let mut open_defects = Vec::new();
        if rule.required_work_items_closed && rule.kind == TransitionKind::Forward {
            for item in ctx.work_items {
                if !item.status.is_closed() {
                    if item.phase_id.as_deref() == Some(state.current_phase.as_str()) {
                        open_phase_items.push(item.key.clone());
                    }
                    if item.kind == WorkItemKind::Defect {
                        open_defects.push(item.key.clone());
                    }
                }
            }
            if !open_phase_items.is_empty() {
                blocking_reasons.push(format!(
                    "open work items remain in phase `{}`: {}",
                    state.current_phase,
                    open_phase_items.join(", ")
                ));
            }
            if !open_defects.is_empty() {
                blocking_reasons.push(format!(
                    "open defects remain: {}",
                    open_defects.join(", ")
                ));
            }
        }

        // 4. Check passed workflow runs by required workflow kind.
        let mut missing_workflows = Vec::new();
        let mut passed_workflows = 0u32;
        if rule.kind == TransitionKind::Forward {
            for &req_kind in &rule.min_passed_workflows {
                let has_passed = ctx.workflows.iter().any(|w| {
                    w.status == ExecutionStatus::Succeeded
                        && w.workflow_kind == req_kind
                        && w.phase_id.as_deref() == Some(state.current_phase.as_str())
                });
                if has_passed {
                    passed_workflows += 1;
                } else {
                    missing_workflows.push(req_kind);
                }
            }
            if !missing_workflows.is_empty() {
                let names: Vec<&str> = missing_workflows.iter().map(WorkflowKind::as_str).collect();
                blocking_reasons.push(format!(
                    "required workflows lack succeeded runs in phase `{}`: {}",
                    state.current_phase,
                    names.join(", ")
                ));
            }
        }

        Ok(GateEvaluation {
            transition_id: rule.id.clone(),
            from_phase: rule.from.clone(),
            to_phase: rule.to.clone(),
            kind: rule.kind,
            allowed: blocking_reasons.is_empty(),
            missing_deliverables,
            missing_approval,
            missing_rationale,
            open_phase_items,
            open_defects,
            missing_workflows,
            passed_workflows,
            required_workflows: rule.min_passed_workflows.len() as u32,
            approval_id,
            blocking_reasons,
        })
    }

    /// Execute a validated transition on `state` and produce a `LifecycleHistoryEntry`.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_transition(
        template: &LifecycleTemplate,
        state: &mut LifecycleState,
        transition_id: &str,
        ctx: &GateContext<'_>,
        event_id: impl Into<String>,
        actor: impl Into<String>,
        rationale: impl Into<String>,
        timestamp: i64,
    ) -> DomainResult<LifecycleHistoryEntry> {
        let rationale = rationale.into();
        let eval = Self::evaluate_transition_with_rationale(
            template,
            state,
            transition_id,
            ctx,
            Some(&rationale),
        )?;
        if !eval.allowed {
            return Err(DomainError::GateBlocked {
                transition: transition_id.to_string(),
                reasons: eval.blocking_reasons,
            });
        }
        state.current_phase = eval.to_phase.clone();
        state.updated_at = timestamp;
        Ok(LifecycleHistoryEntry {
            id: event_id.into(),
            transition_id: eval.transition_id,
            kind: eval.kind,
            from_phase: Some(eval.from_phase),
            to_phase: eval.to_phase,
            template_id: template.id.clone(),
            template_version: template.version,
            actor: actor.into(),
            rationale,
            approval_id: eval.approval_id,
            created_at: timestamp,
        })
    }

    /// Plan an explicit template or version migration without mutating state.
    pub fn plan_migration(
        from_template: Option<&LifecycleTemplate>,
        to_template: &LifecycleTemplate,
        state: &LifecycleState,
        phase_map: &BTreeMap<String, String>,
    ) -> DomainResult<LifecycleMigrationPlan> {
        to_template.validate()?;

        for (old_phase, new_phase) in phase_map {
            if let Some(ft) = from_template {
                if ft.phase(old_phase).is_none() {
                    return Err(DomainError::UnknownPhase(old_phase.clone()));
                }
            }
            if to_template.phase(new_phase).is_none() {
                return Err(DomainError::UnknownPhase(new_phase.clone()));
            }
        }

        let to_phase = if let Some(mapped) = phase_map.get(&state.current_phase) {
            mapped.clone()
        } else if to_template.phase(&state.current_phase).is_some() {
            state.current_phase.clone()
        } else {
            return Err(DomainError::GateBlocked {
                transition: format!("migrate-{}@{}", to_template.id, to_template.version),
                reasons: vec![format!(
                    "current phase `{}` has no match in `{}`; supply `--map {}=<phase>`",
                    state.current_phase, to_template.id, state.current_phase
                )],
            });
        };

        if state.template_id == to_template.id
            && state.template_version == to_template.version
            && state.current_phase == to_phase
        {
            return Err(DomainError::Validation(format!(
                "project already uses template `{}@{}` at phase `{}`",
                to_template.id, to_template.version, state.current_phase
            )));
        }

        let mut resolved_map = phase_map.clone();
        resolved_map
            .entry(state.current_phase.clone())
            .or_insert_with(|| to_phase.clone());

        Ok(LifecycleMigrationPlan {
            from_template_id: state.template_id.clone(),
            from_template_version: state.template_version,
            to_template_id: to_template.id.clone(),
            to_template_version: to_template.version,
            from_phase: state.current_phase.clone(),
            to_phase,
            phase_mappings: resolved_map,
        })
    }

    /// Apply a validated migration plan to `state` and build a history entry.
    pub fn apply_migration(
        plan: &LifecycleMigrationPlan,
        state: &mut LifecycleState,
        event_id: impl Into<String>,
        actor: impl Into<String>,
        rationale: impl Into<String>,
        timestamp: i64,
    ) -> DomainResult<LifecycleHistoryEntry> {
        let rationale = rationale.into();
        if rationale.trim().is_empty() {
            return Err(DomainError::GateBlocked {
                transition: format!("migrate-{}@{}", plan.to_template_id, plan.to_template_version),
                reasons: vec!["migration requires a non-empty rationale".to_string()],
            });
        }
        if state.template_id != plan.from_template_id
            || state.template_version != plan.from_template_version
            || state.current_phase != plan.from_phase
        {
            return Err(DomainError::InvalidStateTransition {
                entity: format!("lifecycle:{}", state.slug),
                from: format!(
                    "{}@{}@{}",
                    state.template_id, state.template_version, state.current_phase
                ),
                to: format!(
                    "{}@{}@{}",
                    plan.to_template_id, plan.to_template_version, plan.to_phase
                ),
            });
        }

        state.template_id = plan.to_template_id.clone();
        state.template_version = plan.to_template_version;
        state.current_phase = plan.to_phase.clone();
        state.updated_at = timestamp;

        Ok(LifecycleHistoryEntry {
            id: event_id.into(),
            transition_id: format!("migrate-{}@{}", plan.to_template_id, plan.to_template_version),
            kind: TransitionKind::Migration,
            from_phase: Some(plan.from_phase.clone()),
            to_phase: plan.to_phase.clone(),
            template_id: plan.to_template_id.clone(),
            template_version: plan.to_template_version,
            actor: actor.into(),
            rationale,
            approval_id: None,
            created_at: timestamp,
        })
    }
}
