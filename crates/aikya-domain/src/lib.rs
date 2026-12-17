//! Zero-I/O core domain model, manifest parser, template validator, and lifecycle engine.

pub mod audit;
pub mod error;
pub mod lifecycle;
pub mod manifest;
pub mod milestone;
pub mod template;
pub mod work_item;
pub mod workflow;

pub use audit::{Approval, ApprovalDecision, ApprovalTargetType, AuditEvent};
pub use error::{DomainError, DomainResult};
pub use lifecycle::{
    GateContext, GateEvaluation, LifecycleEngine, LifecycleHistoryEntry, LifecycleState,
};
pub use manifest::{
    ExportConfig, LifecycleConfig, Manifest, ProjectMeta, ToolchainsConfig, WorkspaceConfig,
    WorkspaceLayout, DEFAULT_EXPORT_DOCS_DIR, DEFAULT_EXPORT_JSONL_PATH, MANIFEST_SCHEMA_VERSION,
};
pub use milestone::{
    compute_milestone_progress, Deliverable, DeliverableStatus, Milestone, MilestoneProgress,
    MilestoneStatus,
};
pub use template::{
    all_builtin_templates, builtin_template, builtin_template_source, LifecycleTemplate,
    PhaseDefinition, TransitionKind, TransitionRule, BUILTIN_TEMPLATE_IDS, TEMPLATE_SCHEMA_VERSION,
};
pub use work_item::{
    topological_order, validate_dependency_dag, DependencyGraph, DependencyKind, Priority,
    WorkItem, WorkItemDependency, WorkItemKind, WorkItemStatus,
};
pub use workflow::{ExecutionStatus, ToolchainKind, WorkflowExecution, WorkflowKind};
