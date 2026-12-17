use std::fmt::Write as _;

use aikya_domain::{
    Approval, AuditEvent, Deliverable, LifecycleHistoryEntry, LifecycleState, Milestone, WorkItem,
    WorkItemDependency, WorkflowExecution,
};
use serde::{Deserialize, Serialize};

use crate::error::StoreResult;
use crate::project_store::ProjectStore;

/// Output serialization formats supported for explicit export artifacts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Jsonl,
    Markdown,
}

/// Typed record wrapper emitted in `.aikya-export.jsonl`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "record_type", content = "data", rename_all = "snake_case")]
pub enum ExportRecord {
    ProjectState(LifecycleState),
    LifecycleHistory(LifecycleHistoryEntry),
    Milestone(Milestone),
    WorkItem(WorkItem),
    WorkItemDependency(WorkItemDependency),
    Deliverable(Deliverable),
    WorkflowExecution(WorkflowExecution),
    Approval(Approval),
    AuditEvent(AuditEvent),
}

/// Contract for exporting project state out of `.aikya.db` without background clutter.
pub trait ProjectExporter {
    fn export_string(&self, store: &ProjectStore) -> StoreResult<String>;
}

/// Deterministic JSONL exporter for `.aikya-export.jsonl`.
pub struct JsonlExporter;

impl ProjectExporter for JsonlExporter {
    fn export_string(&self, store: &ProjectStore) -> StoreResult<String> {
        let mut lines = Vec::new();
        let state = store.project_state()?;
        lines.push(serde_json::to_string(&ExportRecord::ProjectState(state))?);

        for entry in store.list_lifecycle_history()? {
            lines.push(serde_json::to_string(&ExportRecord::LifecycleHistory(entry))?);
        }
        for ms in store.list_milestones()? {
            lines.push(serde_json::to_string(&ExportRecord::Milestone(ms))?);
        }
        for item in store.list_work_items(None, None)? {
            lines.push(serde_json::to_string(&ExportRecord::WorkItem(item))?);
        }
        for dep in store.list_dependencies()? {
            lines.push(serde_json::to_string(&ExportRecord::WorkItemDependency(dep))?);
        }
        for deliv in store.list_deliverables(None)? {
            lines.push(serde_json::to_string(&ExportRecord::Deliverable(deliv))?);
        }
        for wf in store.list_workflow_executions()? {
            lines.push(serde_json::to_string(&ExportRecord::WorkflowExecution(wf))?);
        }
        for app in store.list_approvals()? {
            lines.push(serde_json::to_string(&ExportRecord::Approval(app))?);
        }
        for evt in store.list_audit_events(None)? {
            lines.push(serde_json::to_string(&ExportRecord::AuditEvent(evt))?);
        }
        Ok(lines.join("\n") + "\n")
    }
}

/// Deterministic Markdown renderer for `aikya export --format markdown` and `aikya doc render`.
pub struct MarkdownExporter;

impl ProjectExporter for MarkdownExporter {
    fn export_string(&self, store: &ProjectStore) -> StoreResult<String> {
        let state = store.project_state()?;
        let items = store.list_work_items(None, None)?;
        let milestones = store.list_milestones()?;
        let deliverables = store.list_deliverables(None)?;

        let mut out = String::new();
        let _ = writeln!(out, "# {} (`{}`)", state.name, state.slug);
        let _ = writeln!(out);
        let _ = writeln!(out, "- Template: `{}` v{}", state.template_id, state.template_version);
        let _ = writeln!(out, "- Current Phase: `{}`", state.current_phase);
        let _ = writeln!(out);

        let _ = writeln!(out, "## Milestones ({})", milestones.len());
        let _ = writeln!(out);
        for ms in &milestones {
            let progress = aikya_domain::compute_milestone_progress(&ms.id, &items, &deliverables);
            let _ = writeln!(
                out,
                "- `{}` **{}** [{}] — {}% complete ({}/{} items, {}/{} deliverables)",
                ms.key,
                ms.title,
                ms.status,
                progress.percent_complete,
                progress.closed_items,
                progress.total_items,
                progress.accepted_deliverables,
                progress.total_deliverables
            );
        }
        let _ = writeln!(out);

        let _ = writeln!(out, "## Work Items ({})", items.len());
        let _ = writeln!(out);
        for item in &items {
            let _ = writeln!(
                out,
                "- `{}` [{} | {} | {}] {}",
                item.key, item.kind, item.status, item.priority, item.title
            );
        }
        Ok(out)
    }
}

/// Parse JSONL export lines into typed records for `aikya import`.
pub fn parse_jsonl_records(input: &str) -> StoreResult<Vec<ExportRecord>> {
    let mut records = Vec::new();
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        records.push(serde_json::from_str::<ExportRecord>(trimmed)?);
    }
    Ok(records)
}

/// Import milestones, work items, dependencies, deliverables, workflows, and approvals from JSONL.
pub fn import_jsonl_into_store(
    store: &mut ProjectStore,
    input: &str,
    actor: &str,
) -> StoreResult<usize> {
    let records = parse_jsonl_records(input)?;
    let mut imported = 0usize;

    let existing_milestones = store.list_milestones()?;
    for rec in &records {
        if let ExportRecord::Milestone(ms) = rec {
            if !existing_milestones.iter().any(|m| m.id == ms.id) {
                store.create_milestone(ms, actor)?;
                imported += 1;
            }
        }
    }

    // Insert work items in parent-before-child passes so self-referential parent_id FKs succeed.
    let mut pending_items: Vec<&WorkItem> = records
        .iter()
        .filter_map(|r| match r {
            ExportRecord::WorkItem(item) if store.get_work_item(&item.id).is_err() => Some(item),
            _ => None,
        })
        .collect();
    while !pending_items.is_empty() {
        let mut next_pass = Vec::new();
        let mut progressed = false;
        for item in pending_items {
            let parent_ready = item
                .parent_id
                .as_deref()
                .map(|pid| store.get_work_item(pid).is_ok())
                .unwrap_or(true);
            if parent_ready {
                store.create_work_item(item, actor)?;
                imported += 1;
                progressed = true;
            } else {
                next_pass.push(item);
            }
        }
        if !progressed {
            for item in next_pass {
                store.create_work_item(item, actor)?;
                imported += 1;
            }
            break;
        }
        pending_items = next_pass;
    }

    let existing_deps = store.list_dependencies()?;
    for rec in &records {
        if let ExportRecord::WorkItemDependency(dep) = rec {
            if !existing_deps.iter().any(|e| {
                e.blocker_id == dep.blocker_id
                    && e.blocked_id == dep.blocked_id
                    && e.kind == dep.kind
            }) {
                store.add_dependency(dep, actor)?;
                imported += 1;
            }
        }
    }

    let existing_delivs = store.list_deliverables(None)?;
    for rec in &records {
        if let ExportRecord::Deliverable(deliv) = rec {
            if !existing_delivs.iter().any(|d| d.id == deliv.id) {
                store.create_deliverable(deliv, actor)?;
                imported += 1;
            }
        }
    }

    let existing_wfs = store.list_workflow_executions()?;
    for rec in &records {
        if let ExportRecord::WorkflowExecution(wf) = rec {
            if !existing_wfs.iter().any(|w| w.id == wf.id) {
                store.record_workflow_execution(wf, actor)?;
                imported += 1;
            }
        }
    }

    let existing_apps = store.list_approvals()?;
    for rec in &records {
        if let ExportRecord::Approval(app) = rec {
            if !existing_apps.iter().any(|a| a.id == app.id) {
                store.record_approval(app)?;
                imported += 1;
            }
        }
    }

    Ok(imported)
}
