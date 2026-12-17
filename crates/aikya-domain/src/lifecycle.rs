use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use crate::audit::{Approval, ApprovalDecision, ApprovalTargetType};
use crate::error::{DomainError, DomainResult};
use crate::milestone::{Deliverable, DeliverableStatus};
use crate::template::{LifecycleTemplate, TransitionKind, TransitionRule};
use crate::work_item::{WorkItem, WorkItemKind};
use crate::workflow::{ExecutionStatus, WorkflowExecution};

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

/// State Machine 1: Recorded lifecycle transition event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleHistoryEntry {
    pub id: String,
    pub transition_id: String,
    pub kind: TransitionKind,
    pub from_phase: String,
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

/// Detailed outcome of evaluating a transition's preconditions and gates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateEvaluation {
    pub transition_id: String,
    pub from_phase: String,
    pub to_phase: String,
    pub kind: TransitionKind,
    pub allowed: bool,
    pub missing_deliverables: Vec<String>,
    pub missing_approval: bool,
    pub open_phase_items: Vec<String>,
    pub open_defects: Vec<String>,
    pub passed_workflows: u32,
    pub required_workflows: u32,
    pub approval_id: Option<String>,
    pub blocking_reasons: Vec<String>,
}

/// Zero-I/O lifecycle transition and gate verification engine.
pub struct LifecycleEngine;

impl LifecycleEngine {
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
        if state.template_id != template.id || state.template_version != template.version {
            return Err(DomainError::InvalidTemplate {
                template: template.id.clone(),
                reason: format!(
                    "state expects template `{}` v{}, got `{}` v{}",
                    state.template_id, state.template_version, template.id, template.version
                ),
            });
        }
        let rule = template
            .transitions
            .iter()
            .find(|t| t.id == transition_id && t.from == state.current_phase)
            .ok_or_else(|| {
                DomainError::UnknownTransition(
                    transition_id.to_string(),
                    state.current_phase.clone(),
                )
            })?;

        let mut blocking_reasons = Vec::new();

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
        // Only enforce deliverables for forward transitions.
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
                    "required deliverables not accepted: {}",
                    missing_deliverables.join(", ")
                ));
            }
        }

        // 2. Check approval gate if required.
        let mut approval_id = None;
        let mut missing_approval = false;
        if rule.requires_approval {
            let matching = ctx.approvals.iter().find(|a| {
                a.target_type == ApprovalTargetType::LifecycleTransition
                    && a.target_id == rule.id
                    && a.decision == ApprovalDecision::Approved
            });
            match matching {
                Some(app) => approval_id = Some(app.id.clone()),
                None => {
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
                    "open work items in phase `{}`: {}",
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

        // 4. Check passed workflow runs if required.
        let passed_workflows = ctx
            .workflows
            .iter()
            .filter(|w| {
                w.status == ExecutionStatus::Succeeded
                    && w.phase_id.as_deref() == Some(state.current_phase.as_str())
            })
            .count() as u32;
        if rule.kind == TransitionKind::Forward && passed_workflows < rule.min_passed_workflows {
            blocking_reasons.push(format!(
                "requires {} passed workflows in phase `{}`, found {}",
                rule.min_passed_workflows, state.current_phase, passed_workflows
            ));
        }

        Ok(GateEvaluation {
            transition_id: rule.id.clone(),
            from_phase: rule.from.clone(),
            to_phase: rule.to.clone(),
            kind: rule.kind,
            allowed: blocking_reasons.is_empty(),
            missing_deliverables,
            missing_approval,
            open_phase_items,
            open_defects,
            passed_workflows,
            required_workflows: rule.min_passed_workflows,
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
        let eval = Self::evaluate_transition(template, state, transition_id, ctx)?;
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
            from_phase: eval.from_phase,
            to_phase: eval.to_phase,
            template_id: template.id.clone(),
            template_version: template.version,
            actor: actor.into(),
            rationale: rationale.into(),
            approval_id: eval.approval_id,
            created_at: timestamp,
        })
    }
}
