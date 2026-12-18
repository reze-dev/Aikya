use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use crate::error::{DomainError, DomainResult};

/// Discriminator for State Machine 2 work items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkItemKind {
    Requirement,
    Epic,
    Issue,
    Task,
    Defect,
}

impl WorkItemKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Requirement => "requirement",
            Self::Epic => "epic",
            Self::Issue => "issue",
            Self::Task => "task",
            Self::Defect => "defect",
        }
    }

    pub fn parse(value: &str) -> DomainResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "requirement" | "req" => Ok(Self::Requirement),
            "epic" => Ok(Self::Epic),
            "issue" => Ok(Self::Issue),
            "task" => Ok(Self::Task),
            "defect" | "bug" => Ok(Self::Defect),
            other => Err(DomainError::Validation(format!(
                "unknown work item kind `{other}`"
            ))),
        }
    }
}

impl fmt::Display for WorkItemKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Execution status within State Machine 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkItemStatus {
    Open,
    InProgress,
    Blocked,
    InReview,
    Done,
    Cancelled,
}

impl WorkItemStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::InProgress => "in_progress",
            Self::Blocked => "blocked",
            Self::InReview => "in_review",
            Self::Done => "done",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(value: &str) -> DomainResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "open" | "ready" | "draft" => Ok(Self::Open),
            "in_progress" | "active" => Ok(Self::InProgress),
            "blocked" => Ok(Self::Blocked),
            "in_review" | "review" => Ok(Self::InReview),
            "done" | "closed" => Ok(Self::Done),
            "cancelled" | "canceled" => Ok(Self::Cancelled),
            other => Err(DomainError::Validation(format!(
                "unknown work item status `{other}`"
            ))),
        }
    }

    pub fn is_closed(&self) -> bool {
        matches!(self, Self::Done | Self::Cancelled)
    }

    pub fn can_transition_to(&self, next: Self) -> bool {
        if *self == next {
            return true;
        }
        matches!(
            (self, next),
            (
                Self::Open,
                Self::InProgress | Self::Blocked | Self::InReview | Self::Done | Self::Cancelled,
            ) | (
                Self::InProgress,
                Self::Open | Self::Blocked | Self::InReview | Self::Done | Self::Cancelled,
            ) | (
                Self::Blocked,
                Self::Open | Self::InProgress | Self::Cancelled
            ) | (
                Self::InReview,
                Self::InProgress | Self::Blocked | Self::Done | Self::Cancelled
            ) | (Self::Done | Self::Cancelled, Self::Open | Self::InProgress)
        )
    }
}

impl fmt::Display for WorkItemStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Priority levels for work items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    P0,
    P1,
    #[default]
    P2,
    P3,
}

impl Priority {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::P0 => "p0",
            Self::P1 => "p1",
            Self::P2 => "p2",
            Self::P3 => "p3",
        }
    }

    pub fn parse(value: &str) -> DomainResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "p0" | "critical" => Ok(Self::P0),
            "p1" | "high" => Ok(Self::P1),
            "p2" | "medium" => Ok(Self::P2),
            "p3" | "low" => Ok(Self::P3),
            other => Err(DomainError::Validation(format!(
                "unknown priority `{other}`"
            ))),
        }
    }
}

impl fmt::Display for Priority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// State Machine 2: Work item entity across requirements, epics, issues, tasks, and defects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkItem {
    pub id: String,
    pub key: String,
    pub kind: WorkItemKind,
    pub title: String,
    pub description: String,
    pub status: WorkItemStatus,
    pub priority: Priority,
    pub parent_id: Option<String>,
    pub milestone_id: Option<String>,
    pub phase_id: Option<String>,
    pub assignee: Option<String>,
    pub labels: Vec<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub closed_at: Option<i64>,
}

impl WorkItem {
    pub fn validate(&self) -> DomainResult<()> {
        if self.id.trim().is_empty() {
            return Err(DomainError::Validation(
                "work item id must not be empty".to_string(),
            ));
        }
        if self.key.trim().is_empty() {
            return Err(DomainError::Validation(
                "work item key must not be empty".to_string(),
            ));
        }
        if self.title.trim().is_empty() {
            return Err(DomainError::Validation(
                "work item title must not be empty".to_string(),
            ));
        }
        if self.parent_id.as_deref() == Some(self.id.as_str()) {
            return Err(DomainError::SelfDependency(self.id.clone()));
        }
        Ok(())
    }

    pub fn transition_status(&mut self, next: WorkItemStatus, timestamp: i64) -> DomainResult<()> {
        self.transition_status_with_rationale(next, None, timestamp)
    }

    /// Transition work item status while requiring a rationale when reopening closed items.
    pub fn transition_status_with_rationale(
        &mut self,
        next: WorkItemStatus,
        rationale: Option<&str>,
        timestamp: i64,
    ) -> DomainResult<()> {
        if !self.status.can_transition_to(next) {
            return Err(DomainError::InvalidStateTransition {
                entity: format!("work_item:{}", self.key),
                from: self.status.to_string(),
                to: next.to_string(),
            });
        }
        let is_reopen = self.status.is_closed() && !next.is_closed();
        if is_reopen && rationale.is_none_or(|r| r.trim().is_empty()) {
            return Err(DomainError::InvalidStateTransition {
                entity: format!("work_item:{} (reopen requires non-empty rationale)", self.key),
                from: self.status.to_string(),
                to: next.to_string(),
            });
        }
        self.status = next;
        self.updated_at = timestamp;
        self.closed_at = if next.is_closed() {
            Some(timestamp)
        } else {
            None
        };
        Ok(())
    }
}

/// Edge semantics in the work-item dependency DAG.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DependencyKind {
    Blocks,
    Relates,
}

impl DependencyKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Blocks => "blocks",
            Self::Relates => "relates",
        }
    }

    pub fn parse(value: &str) -> DomainResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "blocks" => Ok(Self::Blocks),
            "relates" | "relates_to" => Ok(Self::Relates),
            other => Err(DomainError::Validation(format!(
                "unknown dependency kind `{other}`"
            ))),
        }
    }
}

impl fmt::Display for DependencyKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Directed dependency edge (`blocker_id` blocks `blocked_id`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkItemDependency {
    pub blocker_id: String,
    pub blocked_id: String,
    pub kind: DependencyKind,
    pub created_at: i64,
}

/// Pure DAG validator and topological sorter for work-item dependencies.
#[derive(Debug, Clone, Default)]
pub struct DependencyGraph {
    nodes: BTreeSet<String>,
    edges: Vec<WorkItemDependency>,
}

impl DependencyGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_edges(edges: Vec<WorkItemDependency>) -> DomainResult<Self> {
        let mut graph = Self::new();
        for edge in edges {
            graph.add_edge(edge)?;
        }
        Ok(graph)
    }

    pub fn add_node(&mut self, id: impl Into<String>) {
        self.nodes.insert(id.into());
    }

    pub fn edges(&self) -> &[WorkItemDependency] {
        &self.edges
    }

    /// Add a dependency edge while enforcing DAG acyclicity on `Blocks` edges and prohibiting self-loops.
    pub fn add_edge(&mut self, edge: WorkItemDependency) -> DomainResult<()> {
        validate_dependency_dag(&self.edges, Some(&edge))?;
        self.nodes.insert(edge.blocker_id.clone());
        self.nodes.insert(edge.blocked_id.clone());
        if !self.edges.iter().any(|e| {
            e.blocker_id == edge.blocker_id
                && e.blocked_id == edge.blocked_id
                && e.kind == edge.kind
        }) {
            self.edges.push(edge);
        }
        Ok(())
    }

    pub fn blockers_of(&self, blocked_id: &str) -> Vec<&str> {
        self.edges
            .iter()
            .filter(|e| e.blocked_id == blocked_id && e.kind == DependencyKind::Blocks)
            .map(|e| e.blocker_id.as_str())
            .collect()
    }

    pub fn blocked_by(&self, blocker_id: &str) -> Vec<&str> {
        self.edges
            .iter()
            .filter(|e| e.blocker_id == blocker_id && e.kind == DependencyKind::Blocks)
            .map(|e| e.blocked_id.as_str())
            .collect()
    }

    pub fn topological_order(&self) -> DomainResult<Vec<String>> {
        let node_list: Vec<String> = self.nodes.iter().cloned().collect();
        topological_order(&node_list, &self.edges)
    }
}

/// Validate that adding `candidate` to `existing` preserves a strict DAG over `Blocks` edges.
pub fn validate_dependency_dag(
    existing: &[WorkItemDependency],
    candidate: Option<&WorkItemDependency>,
) -> DomainResult<()> {
    let mut adj: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut nodes: BTreeSet<&str> = BTreeSet::new();

    for edge in existing.iter().chain(candidate) {
        if edge.blocker_id.trim().is_empty() || edge.blocked_id.trim().is_empty() {
            return Err(DomainError::Validation(
                "dependency edge endpoints must not be empty".to_string(),
            ));
        }
        if edge.blocker_id == edge.blocked_id {
            return Err(DomainError::SelfDependency(edge.blocker_id.clone()));
        }
        if edge.kind == DependencyKind::Blocks {
            nodes.insert(edge.blocker_id.as_str());
            nodes.insert(edge.blocked_id.as_str());
            adj.entry(edge.blocker_id.as_str())
                .or_default()
                .insert(edge.blocked_id.as_str());
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Mark {
        Visiting,
        Visited,
    }

    fn dfs<'a>(
        node: &'a str,
        adj: &BTreeMap<&'a str, BTreeSet<&'a str>>,
        marks: &mut BTreeMap<&'a str, Mark>,
        stack: &mut Vec<&'a str>,
    ) -> Option<Vec<String>> {
        marks.insert(node, Mark::Visiting);
        stack.push(node);

        if let Some(neighbors) = adj.get(node) {
            for &next in neighbors {
                match marks.get(next) {
                    Some(Mark::Visiting) => {
                        let start = stack.iter().position(|&n| n == next).unwrap_or(0);
                        let mut cycle: Vec<String> =
                            stack[start..].iter().map(|s| (*s).to_string()).collect();
                        cycle.push(next.to_string());
                        return Some(cycle);
                    }
                    Some(Mark::Visited) => {}
                    None => {
                        if let Some(cycle) = dfs(next, adj, marks, stack) {
                            return Some(cycle);
                        }
                    }
                }
            }
        }

        stack.pop();
        marks.insert(node, Mark::Visited);
        None
    }

    let mut marks = BTreeMap::new();
    let mut stack = Vec::new();
    for node in nodes {
        if !marks.contains_key(node) {
            if let Some(cycle) = dfs(node, &adj, &mut marks, &mut stack) {
                return Err(DomainError::DependencyCycle(cycle.join(" -> ")));
            }
        }
    }
    Ok(())
}

/// Compute deterministic topological order where blockers precede blocked items.
pub fn topological_order(
    node_ids: &[String],
    edges: &[WorkItemDependency],
) -> DomainResult<Vec<String>> {
    validate_dependency_dag(edges, None)?;

    let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
    let mut blocked_map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for id in node_ids {
        in_degree.entry(id.clone()).or_insert(0);
    }
    for edge in edges {
        in_degree.entry(edge.blocker_id.clone()).or_insert(0);
        in_degree.entry(edge.blocked_id.clone()).or_insert(0);
        if edge.kind == DependencyKind::Blocks
            && blocked_map
                .entry(edge.blocker_id.clone())
                .or_default()
                .insert(edge.blocked_id.clone())
        {
            *in_degree.entry(edge.blocked_id.clone()).or_insert(0) += 1;
        }
    }

    let mut queue: VecDeque<String> = in_degree
        .iter()
        .filter(|(_, &deg)| deg == 0)
        .map(|(id, _)| id.clone())
        .collect();
    let mut ordered = Vec::with_capacity(in_degree.len());

    while let Some(current) = queue.pop_front() {
        ordered.push(current.clone());
        if let Some(children) = blocked_map.get(&current) {
            for child in children {
                if let Some(deg) = in_degree.get_mut(child) {
                    *deg -= 1;
                    if *deg == 0 {
                        queue.push_back(child.clone());
                    }
                }
            }
        }
    }

    Ok(ordered)
}

/// Validate that `parent_id` links across work items form an acyclic hierarchy.
pub fn validate_parent_dag(
    existing: &[WorkItem],
    candidate: Option<&WorkItem>,
) -> DomainResult<()> {
    let mut parents: BTreeMap<&str, Option<&str>> = BTreeMap::new();
    for item in existing {
        parents.insert(item.id.as_str(), item.parent_id.as_deref());
    }
    if let Some(cand) = candidate {
        parents.insert(cand.id.as_str(), cand.parent_id.as_deref());
    }

    for &start in parents.keys() {
        let mut seen = BTreeSet::new();
        let mut cur = start;
        seen.insert(cur);
        while let Some(Some(parent)) = parents.get(cur) {
            if !seen.insert(*parent) {
                return Err(DomainError::DependencyCycle(format!(
                    "parent cycle involving `{cur}` -> `{parent}`"
                )));
            }
            cur = parent;
        }
    }
    Ok(())
}

/// Return `open` items whose `blocks` predecessors are all `done` or `cancelled`.
pub fn ready_work_items<'a>(
    items: &'a [WorkItem],
    deps: &[WorkItemDependency],
) -> Vec<&'a WorkItem> {
    let status_by_id: BTreeMap<&str, WorkItemStatus> =
        items.iter().map(|i| (i.id.as_str(), i.status)).collect();

    items
        .iter()
        .filter(|item| item.status == WorkItemStatus::Open)
        .filter(|item| {
            deps.iter()
                .filter(|d| d.blocked_id == item.id && d.kind == DependencyKind::Blocks)
                .all(|d| {
                    status_by_id
                        .get(d.blocker_id.as_str())
                        .is_some_and(WorkItemStatus::is_closed)
                })
        })
        .collect()
}

/// Return items explicitly marked `blocked` or `open` with unclosed `blocks` predecessors.
pub fn blocked_work_items<'a>(
    items: &'a [WorkItem],
    deps: &[WorkItemDependency],
) -> Vec<&'a WorkItem> {
    let status_by_id: BTreeMap<&str, WorkItemStatus> =
        items.iter().map(|i| (i.id.as_str(), i.status)).collect();

    items
        .iter()
        .filter(|item| {
            if item.status == WorkItemStatus::Blocked {
                return true;
            }
            if item.status != WorkItemStatus::Open {
                return false;
            }
            deps.iter()
                .filter(|d| d.blocked_id == item.id && d.kind == DependencyKind::Blocks)
                .any(|d| {
                    status_by_id
                        .get(d.blocker_id.as_str())
                        .is_some_and(|s| !s.is_closed())
                })
        })
        .collect()
}
