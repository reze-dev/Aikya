use serde::{Deserialize, Serialize};
use std::fmt;

use crate::error::{DomainError, DomainResult};
use crate::work_item::{WorkItem, WorkItemKind};

/// State Machine 3: Milestone progression state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MilestoneStatus {
    Planned,
    Active,
    Completed,
    Cancelled,
}

impl MilestoneStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Active => "active",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(value: &str) -> DomainResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "planned" => Ok(Self::Planned),
            "active" => Ok(Self::Active),
            "completed" | "complete" => Ok(Self::Completed),
            "cancelled" | "canceled" => Ok(Self::Cancelled),
            other => Err(DomainError::Validation(format!(
                "unknown milestone status `{other}`"
            ))),
        }
    }

    pub fn can_transition_to(&self, next: Self) -> bool {
        if *self == next {
            return true;
        }
        matches!(
            (self, next),
            (Self::Planned, Self::Active | Self::Cancelled)
                | (Self::Active, Self::Completed | Self::Cancelled)
                | (Self::Completed | Self::Cancelled, Self::Active)
        )
    }
}

impl fmt::Display for MilestoneStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Milestone entity grouping linked work items and deliverables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Milestone {
    pub id: String,
    pub key: String,
    pub title: String,
    pub description: String,
    pub phase_id: Option<String>,
    pub status: MilestoneStatus,
    pub due_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Acceptance status of a deliverable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliverableStatus {
    Pending,
    InProgress,
    Submitted,
    Accepted,
    Rejected,
}

impl DeliverableStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InProgress => "in_progress",
            Self::Submitted => "submitted",
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
        }
    }

    pub fn parse(value: &str) -> DomainResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "pending" => Ok(Self::Pending),
            "in_progress" => Ok(Self::InProgress),
            "submitted" => Ok(Self::Submitted),
            "accepted" | "verified" => Ok(Self::Accepted),
            "rejected" => Ok(Self::Rejected),
            other => Err(DomainError::Validation(format!(
                "unknown deliverable status `{other}`"
            ))),
        }
    }

    pub fn can_transition_to(&self, next: Self) -> bool {
        if *self == next {
            return true;
        }
        matches!(
            (self, next),
            (
                Self::Pending,
                Self::InProgress | Self::Submitted | Self::Accepted
            ) | (
                Self::InProgress,
                Self::Submitted | Self::Accepted | Self::Rejected
            ) | (
                Self::Submitted,
                Self::Accepted | Self::Rejected | Self::InProgress
            ) | (Self::Rejected, Self::InProgress | Self::Submitted)
                | (Self::Accepted, Self::Rejected)
        )
    }
}

impl fmt::Display for DeliverableStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Deliverable entity attached to a phase and optional milestone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deliverable {
    pub id: String,
    pub key: String,
    pub title: String,
    pub description: String,
    pub milestone_id: Option<String>,
    pub phase_id: String,
    pub status: DeliverableStatus,
    pub evidence_uri: Option<String>,
    pub evidence_sha256: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Deliverable {
    pub fn transition_status(
        &mut self,
        next: DeliverableStatus,
        evidence_uri: Option<String>,
        evidence_sha256: Option<String>,
        timestamp: i64,
    ) -> DomainResult<()> {
        if !self.status.can_transition_to(next) {
            return Err(DomainError::InvalidStateTransition {
                entity: format!("deliverable:{}", self.key),
                from: self.status.to_string(),
                to: next.to_string(),
            });
        }
        if let Some(uri) = evidence_uri {
            self.evidence_uri = Some(uri);
        }
        if let Some(sha) = evidence_sha256 {
            self.evidence_sha256 = Some(sha);
        }
        self.status = next;
        self.updated_at = timestamp;
        Ok(())
    }
}

/// Computed milestone progress derived exclusively from linked work items and deliverables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MilestoneProgress {
    pub milestone_id: String,
    pub total_items: usize,
    pub closed_items: usize,
    pub open_defects: usize,
    pub total_deliverables: usize,
    pub accepted_deliverables: usize,
    pub percent_complete: u8,
    pub ready_to_complete: bool,
}

/// Compute milestone completion state without storing duplicated progress counters.
pub fn compute_milestone_progress(
    milestone_id: &str,
    items: &[WorkItem],
    deliverables: &[Deliverable],
) -> MilestoneProgress {
    let linked_items: Vec<&WorkItem> = items
        .iter()
        .filter(|i| i.milestone_id.as_deref() == Some(milestone_id))
        .collect();
    let linked_deliverables: Vec<&Deliverable> = deliverables
        .iter()
        .filter(|d| d.milestone_id.as_deref() == Some(milestone_id))
        .collect();

    let total_items = linked_items.len();
    let closed_items = linked_items.iter().filter(|i| i.status.is_closed()).count();
    let open_defects = linked_items
        .iter()
        .filter(|i| i.kind == WorkItemKind::Defect && !i.status.is_closed())
        .count();
    let total_deliverables = linked_deliverables.len();
    let accepted_deliverables = linked_deliverables
        .iter()
        .filter(|d| d.status == DeliverableStatus::Accepted)
        .count();

    let total_units = total_items + total_deliverables;
    let done_units = closed_items + accepted_deliverables;
    let percent_complete = (done_units * 100)
        .checked_div(total_units)
        .unwrap_or(0) as u8;

    let ready_to_complete = total_units > 0 && done_units == total_units && open_defects == 0;

    MilestoneProgress {
        milestone_id: milestone_id.to_string(),
        total_items,
        closed_items,
        open_defects,
        total_deliverables,
        accepted_deliverables,
        percent_complete,
        ready_to_complete,
    }
}
