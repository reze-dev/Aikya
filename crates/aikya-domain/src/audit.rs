use serde::{Deserialize, Serialize};
use std::fmt;

use crate::error::{DomainError, DomainResult};

/// Target entity category governed by an approval record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalTargetType {
    LifecycleTransition,
    Deliverable,
    Milestone,
    WorkItem,
    TrustPolicy,
}

impl ApprovalTargetType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::LifecycleTransition => "lifecycle_transition",
            Self::Deliverable => "deliverable",
            Self::Milestone => "milestone",
            Self::WorkItem => "work_item",
            Self::TrustPolicy => "trust_policy",
        }
    }

    pub fn parse(value: &str) -> DomainResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "lifecycle_transition" | "transition" => Ok(Self::LifecycleTransition),
            "deliverable" => Ok(Self::Deliverable),
            "milestone" => Ok(Self::Milestone),
            "work_item" => Ok(Self::WorkItem),
            "trust_policy" | "trust" => Ok(Self::TrustPolicy),
            other => Err(DomainError::Validation(format!(
                "unknown approval target_type `{other}`"
            ))),
        }
    }
}

impl fmt::Display for ApprovalTargetType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Approval state within State Machine 5.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    Pending,
    Approved,
    Rejected,
    Revoked,
}

impl ApprovalDecision {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Revoked => "revoked",
        }
    }

    pub fn parse(value: &str) -> DomainResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "pending" => Ok(Self::Pending),
            "approved" => Ok(Self::Approved),
            "rejected" => Ok(Self::Rejected),
            "revoked" => Ok(Self::Revoked),
            other => Err(DomainError::Validation(format!(
                "unknown approval decision `{other}`"
            ))),
        }
    }

    pub fn can_transition_to(&self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Pending, Self::Approved | Self::Rejected) | (Self::Approved, Self::Revoked)
        )
    }
}

impl fmt::Display for ApprovalDecision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// State Machine 5: Explicit gate approval record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Approval {
    pub id: String,
    pub target_type: ApprovalTargetType,
    pub target_id: String,
    pub decision: ApprovalDecision,
    pub actor: String,
    pub rationale: String,
    pub created_at: i64,
    pub decided_at: Option<i64>,
}

impl Approval {
    /// Validate approval record fields and decision invariants.
    pub fn validate(&self) -> DomainResult<()> {
        if self.id.trim().is_empty() {
            return Err(DomainError::Validation(
                "approval id must not be empty".to_string(),
            ));
        }
        if self.target_id.trim().is_empty() {
            return Err(DomainError::Validation(
                "approval target_id must not be empty".to_string(),
            ));
        }
        if self.actor.trim().is_empty() {
            return Err(DomainError::Validation(
                "approval actor must not be empty".to_string(),
            ));
        }
        if self.decision != ApprovalDecision::Pending && self.decided_at.is_none() {
            return Err(DomainError::Validation(
                "decided approval must record decided_at timestamp".to_string(),
            ));
        }
        if matches!(
            self.decision,
            ApprovalDecision::Rejected | ApprovalDecision::Revoked
        ) && self.rationale.trim().is_empty()
        {
            return Err(DomainError::GateBlocked {
                transition: format!("approval:{}", self.id),
                reasons: vec!["rejection or revocation requires a non-empty rationale".to_string()],
            });
        }
        Ok(())
    }

    pub fn decide(
        &mut self,
        decision: ApprovalDecision,
        actor: String,
        rationale: String,
        decided_at: i64,
    ) -> DomainResult<()> {
        if !self.decision.can_transition_to(decision) {
            return Err(DomainError::InvalidStateTransition {
                entity: format!("approval:{}", self.id),
                from: self.decision.to_string(),
                to: decision.to_string(),
            });
        }
        if actor.trim().is_empty() {
            return Err(DomainError::Validation(
                "approval actor must not be empty".to_string(),
            ));
        }
        if matches!(
            decision,
            ApprovalDecision::Rejected | ApprovalDecision::Revoked
        ) && rationale.trim().is_empty()
        {
            return Err(DomainError::GateBlocked {
                transition: format!("approval:{}", self.id),
                reasons: vec!["rejection or revocation requires a non-empty rationale".to_string()],
            });
        }
        self.decision = decision;
        self.actor = actor;
        self.rationale = rationale;
        self.decided_at = Some(decided_at);
        Ok(())
    }
}

/// State Machine 5: Append-only immutable audit event written atomically with state mutations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEvent {
    pub seq: Option<i64>,
    pub id: String,
    pub occurred_at: i64,
    pub actor: String,
    pub action: String,
    pub entity_type: String,
    pub entity_id: String,
    pub from_state: Option<String>,
    pub to_state: Option<String>,
    pub rationale: Option<String>,
    pub payload_json: String,
}

impl AuditEvent {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        occurred_at: i64,
        actor: impl Into<String>,
        action: impl Into<String>,
        entity_type: impl Into<String>,
        entity_id: impl Into<String>,
        from_state: Option<String>,
        to_state: Option<String>,
        rationale: Option<String>,
        payload_json: impl Into<String>,
    ) -> Self {
        Self {
            seq: None,
            id: id.into(),
            occurred_at,
            actor: actor.into(),
            action: action.into(),
            entity_type: entity_type.into(),
            entity_id: entity_id.into(),
            from_state,
            to_state,
            rationale,
            payload_json: payload_json.into(),
        }
    }
}
