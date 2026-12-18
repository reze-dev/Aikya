use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use aikya_domain::{
    compute_milestone_progress, validate_dependency_dag, validate_parent_dag, Approval,
    AuditEvent, Deliverable, DependencyKind, DomainError, LifecycleHistoryEntry, LifecycleState,
    Milestone, TransitionKind, WorkItem, WorkItemDependency, WorkItemKind, WorkflowExecution,
    WorkflowKind,
};
use rusqlite::{params, Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::error::{StoreError, StoreResult};
use crate::migrations::{
    apply_v1_migrations, configure_connection, format_rfc3339_utc, set_file_mode_0600,
    verify_no_symlink,
};
use crate::project_store::{
    insert_audit_event, insert_lifecycle_history, next_audit_event_id, query_approvals,
    query_deliverables, query_dependencies, query_milestones, query_project_state,
    query_work_items, query_workflow_executions, run_integrity_check, unix_now, BackupReceipt,
    IntegrityReport, ProjectStore,
};

/// Output serialization formats supported for explicit export artifacts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Jsonl,
    Json,
    Markdown,
}

/// First-line metadata header emitted in `.aikya-export.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportHeader {
    pub record_type: String,
    pub schema_version: u32,
    pub project_id: String,
    pub exported_at: String,
}

/// Typed record wrapper emitted in `.aikya-export.jsonl`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "record_type", content = "data", rename_all = "snake_case")]
pub enum ExportRecord {
    ExportHeader(ExportHeader),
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

/// Summary returned after replacing database contents from a validated JSONL snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplaceImportResult {
    pub imported_records: usize,
    pub backup: BackupReceipt,
    pub integrity: IntegrityReport,
}

/// Validated in-memory snapshot parsed from JSONL before touching SQLite.
#[derive(Debug, Clone)]
pub struct ValidatedImportPlan {
    pub header: Option<ExportHeader>,
    pub project_state: Option<LifecycleState>,
    pub lifecycle_history: Vec<LifecycleHistoryEntry>,
    pub milestones: Vec<Milestone>,
    pub work_items: Vec<WorkItem>,
    pub dependencies: Vec<WorkItemDependency>,
    pub deliverables: Vec<Deliverable>,
    pub workflow_executions: Vec<WorkflowExecution>,
    pub approvals: Vec<Approval>,
    pub audit_events: Vec<AuditEvent>,
}

impl ValidatedImportPlan {
    /// Count mutable domain entities (excluding metadata header, project state, and audit logs).
    pub fn entity_count(&self) -> usize {
        self.milestones.len()
            + self.work_items.len()
            + self.dependencies.len()
            + self.deliverables.len()
            + self.workflow_executions.len()
            + self.approvals.len()
    }
}

/// Contract for exporting project state out of `.aikya.db` without background clutter.
pub trait ProjectExporter {
    fn export_string(&self, store: &ProjectStore) -> StoreResult<String>;
}

/// Deterministic JSONL exporter for `.aikya-export.jsonl`.
pub struct JsonlExporter;

impl ProjectExporter for JsonlExporter {
    fn export_string(&self, store: &ProjectStore) -> StoreResult<String> {
        let state = store.project_state()?;
        let header = ExportHeader {
            record_type: "export_header".to_string(),
            schema_version: 1,
            project_id: state.project_id.clone(),
            exported_at: format_rfc3339_utc(state.updated_at),
        };
        let mut lines = Vec::new();
        lines.push(serde_json::to_string(&header)?);
        lines.push(serde_json::to_string(&ExportRecord::ProjectState(state))?);

        let mut history = store.list_lifecycle_history()?;
        history.sort_by(|a, b| a.id.cmp(&b.id));
        for entry in history {
            lines.push(serde_json::to_string(&ExportRecord::LifecycleHistory(
                entry,
            ))?);
        }

        let mut milestones = store.list_milestones()?;
        milestones.sort_by(|a, b| a.id.cmp(&b.id));
        for ms in milestones {
            lines.push(serde_json::to_string(&ExportRecord::Milestone(ms))?);
        }

        let mut work_items = store.list_work_items(None, None)?;
        work_items.sort_by(|a, b| a.id.cmp(&b.id));
        for item in work_items {
            lines.push(serde_json::to_string(&ExportRecord::WorkItem(item))?);
        }

        let mut deps = store.list_dependencies()?;
        deps.sort_by(|a, b| {
            (&a.blocker_id, &a.blocked_id, a.kind).cmp(&(&b.blocker_id, &b.blocked_id, b.kind))
        });
        for dep in deps {
            lines.push(serde_json::to_string(&ExportRecord::WorkItemDependency(
                dep,
            ))?);
        }

        let mut deliverables = store.list_deliverables(None)?;
        deliverables.sort_by(|a, b| a.id.cmp(&b.id));
        for deliv in deliverables {
            lines.push(serde_json::to_string(&ExportRecord::Deliverable(deliv))?);
        }

        let mut workflows = store.list_workflow_executions()?;
        workflows.sort_by(|a, b| a.id.cmp(&b.id));
        for wf in workflows {
            lines.push(serde_json::to_string(&ExportRecord::WorkflowExecution(
                wf,
            ))?);
        }

        let mut approvals = store.list_approvals()?;
        approvals.sort_by(|a, b| a.id.cmp(&b.id));
        for app in approvals {
            lines.push(serde_json::to_string(&ExportRecord::Approval(app))?);
        }

        let mut audits = store.list_audit_events(None)?;
        audits.sort_by(|a, b| (a.seq, &a.id).cmp(&(b.seq, &b.id)));
        for evt in audits {
            lines.push(serde_json::to_string(&ExportRecord::AuditEvent(evt))?);
        }
        Ok(lines.join("\n") + "\n")
    }
}

/// Deterministic structured JSON snapshot exporter.
pub struct JsonSnapshotExporter;

impl ProjectExporter for JsonSnapshotExporter {
    fn export_string(&self, store: &ProjectStore) -> StoreResult<String> {
        let state = store.project_state()?;
        #[derive(Serialize)]
        struct Snapshot {
            schema_version: u32,
            exported_at: String,
            project_state: LifecycleState,
            lifecycle_history: Vec<LifecycleHistoryEntry>,
            milestones: Vec<Milestone>,
            work_items: Vec<WorkItem>,
            work_item_dependencies: Vec<WorkItemDependency>,
            deliverables: Vec<Deliverable>,
            workflow_executions: Vec<WorkflowExecution>,
            approvals: Vec<Approval>,
            audit_events: Vec<AuditEvent>,
        }
        let mut history = store.list_lifecycle_history()?;
        history.sort_by(|a, b| a.id.cmp(&b.id));
        let mut milestones = store.list_milestones()?;
        milestones.sort_by(|a, b| a.id.cmp(&b.id));
        let mut work_items = store.list_work_items(None, None)?;
        work_items.sort_by(|a, b| a.id.cmp(&b.id));
        let mut deps = store.list_dependencies()?;
        deps.sort_by(|a, b| {
            (&a.blocker_id, &a.blocked_id, a.kind).cmp(&(&b.blocker_id, &b.blocked_id, b.kind))
        });
        let mut deliverables = store.list_deliverables(None)?;
        deliverables.sort_by(|a, b| a.id.cmp(&b.id));
        let mut workflows = store.list_workflow_executions()?;
        workflows.sort_by(|a, b| a.id.cmp(&b.id));
        let mut approvals = store.list_approvals()?;
        approvals.sort_by(|a, b| a.id.cmp(&b.id));
        let mut audits = store.list_audit_events(None)?;
        audits.sort_by(|a, b| (a.seq, &a.id).cmp(&(b.seq, &b.id)));

        let snap = Snapshot {
            schema_version: 1,
            exported_at: format_rfc3339_utc(state.updated_at),
            project_state: state,
            lifecycle_history: history,
            milestones,
            work_items,
            work_item_dependencies: deps,
            deliverables,
            workflow_executions: workflows,
            approvals,
            audit_events: audits,
        };
        serde_json::to_string_pretty(&snap).map_err(Into::into)
    }
}

/// Deterministic Markdown renderer for `aikya export --format markdown` and `aikya doc render`.
pub struct MarkdownExporter;

impl MarkdownExporter {
    /// Render `status.md` with project metadata, lifecycle phase, transitions, and latest workflows.
    pub fn render_status(&self, store: &ProjectStore) -> StoreResult<String> {
        let state = store.project_state()?;
        let history = store.list_lifecycle_history()?;
        let workflows = store.list_workflow_executions()?;

        let mut out = String::new();
        let _ = writeln!(out, "# {} Status (`{}`)", state.name, state.slug);
        let _ = writeln!(out);
        let _ = writeln!(out, "- Project ID: `{}`", state.project_id);
        let _ = writeln!(
            out,
            "- Template: `{}` v{}",
            state.template_id, state.template_version
        );
        let _ = writeln!(out, "- Current Phase: `{}`", state.current_phase);
        let _ = writeln!(
            out,
            "- Updated At: `{}`",
            format_rfc3339_utc(state.updated_at)
        );
        let _ = writeln!(out);

        let _ = writeln!(out, "## Recent Transitions ({})", history.len());
        let _ = writeln!(out);
        if history.is_empty() {
            let _ = writeln!(out, "- None recorded.");
        } else {
            for h in history.iter().rev().take(20) {
                let from = h.from_phase.as_deref().unwrap_or("-");
                let _ = writeln!(
                    out,
                    "- `{}` [{}] `{}` -> `{}` by `{}` ({})",
                    format_rfc3339_utc(h.created_at),
                    h.kind,
                    from,
                    h.to_phase,
                    h.actor,
                    h.transition_id
                );
            }
        }
        let _ = writeln!(out);

        let mut latest_by_kind: BTreeMap<String, &WorkflowExecution> = BTreeMap::new();
        for wf in &workflows {
            latest_by_kind.insert(wf.workflow_kind.as_str().to_string(), wf);
        }
        let _ = writeln!(
            out,
            "## Latest Workflow Execution Per Kind ({})",
            latest_by_kind.len()
        );
        let _ = writeln!(out);
        if latest_by_kind.is_empty() {
            let _ = writeln!(out, "- None recorded.");
        } else {
            for kind in [
                WorkflowKind::Build,
                WorkflowKind::Test,
                WorkflowKind::Lint,
                WorkflowKind::Format,
                WorkflowKind::Check,
                WorkflowKind::Doc,
                WorkflowKind::Run,
                WorkflowKind::Custom,
            ] {
                if let Some(wf) = latest_by_kind.get(kind.as_str()) {
                    let _ = writeln!(
                        out,
                        "- `{}` ({}) -> `{}` [exit={:?}] at `{}`",
                        wf.workflow_kind,
                        wf.toolchain,
                        wf.status,
                        wf.exit_code,
                        format_rfc3339_utc(wf.started_at)
                    );
                }
            }
        }
        Ok(out)
    }

    /// Render `work-items.md` with milestones, deliverables, work item kinds, and dependency blockers.
    pub fn render_work_items(&self, store: &ProjectStore) -> StoreResult<String> {
        let state = store.project_state()?;
        let items = store.list_work_items(None, None)?;
        let deps = store.list_dependencies()?;
        let milestones = store.list_milestones()?;
        let deliverables = store.list_deliverables(None)?;

        let key_by_id: BTreeMap<&str, &str> = items
            .iter()
            .map(|i| (i.id.as_str(), i.key.as_str()))
            .collect();

        let mut out = String::new();
        let _ = writeln!(out, "# {} Work Items (`{}`)", state.name, state.slug);
        let _ = writeln!(out);

        let _ = writeln!(out, "## Milestones ({})", milestones.len());
        let _ = writeln!(out);
        for ms in &milestones {
            let progress = compute_milestone_progress(&ms.id, &items, &deliverables);
            let _ = writeln!(
                out,
                "- `{}` **{}** [{}] — {}% ({}/{} items, {}/{} deliverables, open_defects={})",
                ms.key,
                ms.title,
                ms.status,
                progress.percent_complete,
                progress.closed_items,
                progress.total_items,
                progress.accepted_deliverables,
                progress.total_deliverables,
                progress.open_defects
            );
        }
        let _ = writeln!(out);

        for (heading, kind) in [
            ("Requirements", WorkItemKind::Requirement),
            ("Epics", WorkItemKind::Epic),
            ("Issues", WorkItemKind::Issue),
            ("Tasks", WorkItemKind::Task),
            ("Defects", WorkItemKind::Defect),
        ] {
            let subset: Vec<&WorkItem> = items.iter().filter(|i| i.kind == kind).collect();
            let _ = writeln!(out, "## {heading} ({})", subset.len());
            let _ = writeln!(out);
            for item in subset {
                let blockers: Vec<&str> = deps
                    .iter()
                    .filter(|d| d.blocked_id == item.id && d.kind == DependencyKind::Blocks)
                    .filter_map(|d| key_by_id.get(d.blocker_id.as_str()).copied())
                    .collect();
                if blockers.is_empty() {
                    let _ = writeln!(
                        out,
                        "- `{}` [{} | {}] {}",
                        item.key, item.status, item.priority, item.title
                    );
                } else {
                    let _ = writeln!(
                        out,
                        "- `{}` [{} | {}] {} (blocked by: {})",
                        item.key,
                        item.status,
                        item.priority,
                        item.title,
                        blockers.join(", ")
                    );
                }
            }
            let _ = writeln!(out);
        }

        let _ = writeln!(out, "## Deliverables ({})", deliverables.len());
        let _ = writeln!(out);
        for d in &deliverables {
            let _ = writeln!(
                out,
                "- `{}` [{} | phase={}] {}",
                d.key, d.status, d.phase_id, d.title
            );
        }
        Ok(out)
    }

    /// Render `audit.md` with approval decisions and recent audit log records.
    pub fn render_audit(&self, store: &ProjectStore) -> StoreResult<String> {
        let state = store.project_state()?;
        let approvals = store.list_approvals()?;
        let audits = store.list_audit_events(None)?;

        let mut out = String::new();
        let _ = writeln!(out, "# {} Audit Log (`{}`)", state.name, state.slug);
        let _ = writeln!(out);

        let _ = writeln!(out, "## Approvals ({})", approvals.len());
        let _ = writeln!(out);
        for app in &approvals {
            let _ = writeln!(
                out,
                "- `{}` [{} -> {}] `{}` by `{}` at `{}`: {}",
                app.id,
                app.target_type,
                app.decision,
                app.target_id,
                app.actor,
                format_rfc3339_utc(app.decided_at.unwrap_or(app.created_at)),
                app.rationale
            );
        }
        let _ = writeln!(out);

        let _ = writeln!(out, "## Recent Audit Events ({})", audits.len());
        let _ = writeln!(out);
        for evt in audits.iter().rev().take(100) {
            let transition = match (&evt.from_state, &evt.to_state) {
                (Some(f), Some(t)) => format!(" ({f} -> {t})"),
                (None, Some(t)) => format!(" (-> {t})"),
                _ => String::new(),
            };
            let _ = writeln!(
                out,
                "- #{} `{}` `{}` on `{}:{}`{} by `{}`",
                evt.seq.unwrap_or(0),
                format_rfc3339_utc(evt.occurred_at),
                evt.action,
                evt.entity_type,
                evt.entity_id,
                transition,
                evt.actor
            );
        }
        Ok(out)
    }
}

impl ProjectExporter for MarkdownExporter {
    fn export_string(&self, store: &ProjectStore) -> StoreResult<String> {
        let state = store.project_state()?;
        let items = store.list_work_items(None, None)?;
        let milestones = store.list_milestones()?;
        let deliverables = store.list_deliverables(None)?;

        let mut out = String::new();
        let _ = writeln!(out, "# {} (`{}`)", state.name, state.slug);
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "- Template: `{}` v{}",
            state.template_id, state.template_version
        );
        let _ = writeln!(out, "- Current Phase: `{}`", state.current_phase);
        let _ = writeln!(out);

        let _ = writeln!(out, "## Milestones ({})", milestones.len());
        let _ = writeln!(out);
        for ms in &milestones {
            let progress = compute_milestone_progress(&ms.id, &items, &deliverables);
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
    for (idx, line) in input.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let val: serde_json::Value = serde_json::from_str(trimmed).map_err(|e| {
            StoreError::Invalid(format!("invalid JSON on export line {}: {e}", idx + 1))
        })?;
        let is_flat_header = val
            .get("record_type")
            .and_then(|v| v.as_str())
            == Some("export_header")
            && val.get("data").is_none();
        if is_flat_header {
            let header: ExportHeader = serde_json::from_value(val)?;
            records.push(ExportRecord::ExportHeader(header));
        } else {
            records.push(serde_json::from_value::<ExportRecord>(val)?);
        }
    }
    Ok(records)
}

/// Parse and validate all JSONL records and DAG invariants before mutating SQLite.
pub fn validate_jsonl_for_import(input: &str) -> StoreResult<ValidatedImportPlan> {
    let records = parse_jsonl_records(input)?;
    if records.is_empty() {
        return Err(StoreError::Invalid("export input is empty".to_string()));
    }

    let mut header = None;
    let mut project_state = None;
    let mut lifecycle_history = Vec::new();
    let mut milestones = Vec::new();
    let mut work_items = Vec::new();
    let mut dependencies = Vec::new();
    let mut deliverables = Vec::new();
    let mut workflow_executions = Vec::new();
    let mut approvals = Vec::new();
    let mut audit_events = Vec::new();

    for rec in records {
        match rec {
            ExportRecord::ExportHeader(h) => {
                if h.schema_version != 1 {
                    return Err(StoreError::Domain(DomainError::UnsupportedSchemaVersion {
                        expected: 1,
                        found: h.schema_version,
                    }));
                }
                header = Some(h);
            }
            ExportRecord::ProjectState(st) => project_state = Some(st),
            ExportRecord::LifecycleHistory(h) => lifecycle_history.push(h),
            ExportRecord::Milestone(ms) => {
                ms.validate()?;
                milestones.push(ms);
            }
            ExportRecord::WorkItem(wi) => {
                wi.validate()?;
                work_items.push(wi);
            }
            ExportRecord::WorkItemDependency(dep) => dependencies.push(dep),
            ExportRecord::Deliverable(del) => {
                del.validate()?;
                deliverables.push(del);
            }
            ExportRecord::WorkflowExecution(wf) => {
                wf.validate()?;
                workflow_executions.push(wf);
            }
            ExportRecord::Approval(app) => {
                app.validate()?;
                approvals.push(app);
            }
            ExportRecord::AuditEvent(evt) => audit_events.push(evt),
        }
    }

    validate_dependency_dag(&dependencies, None)?;
    validate_parent_dag(&work_items, None)?;

    let mut ms_ids = BTreeSet::new();
    for m in &milestones {
        if !ms_ids.insert(m.id.as_str()) {
            return Err(StoreError::Invalid(format!(
                "duplicate milestone id `{}` in import",
                m.id
            )));
        }
    }
    let mut wi_ids = BTreeSet::new();
    for wi in &work_items {
        if !wi_ids.insert(wi.id.as_str()) {
            return Err(StoreError::Invalid(format!(
                "duplicate work_item id `{}` in import",
                wi.id
            )));
        }
    }
    for dep in &dependencies {
        if !wi_ids.is_empty()
            && (!wi_ids.contains(dep.blocker_id.as_str())
                || !wi_ids.contains(dep.blocked_id.as_str()))
        {
            return Err(StoreError::Invalid(format!(
                "dependency references missing work item `{}` -> `{}`",
                dep.blocker_id, dep.blocked_id
            )));
        }
    }

    Ok(ValidatedImportPlan {
        header,
        project_state,
        lifecycle_history,
        milestones,
        work_items,
        dependencies,
        deliverables,
        workflow_executions,
        approvals,
        audit_events,
    })
}

/// Import validated JSONL records atomically into an empty or freshly initialized store.
pub fn import_jsonl_into_store(
    store: &mut ProjectStore,
    input: &str,
    actor: &str,
) -> StoreResult<usize> {
    let plan = validate_jsonl_for_import(input)?;
    if store.has_domain_records()? {
        return Err(StoreError::Integrity(
            "database contains existing domain records; use `--replace` to overwrite".to_string(),
        ));
    }

    let now = unix_now();
    let conn = store.connection_mut();
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if query_project_state(&tx).is_err() {
        if let Some(ref st) = plan.project_state {
            tx.execute(
                "INSERT INTO project_state (
                    id, project_id, slug, name, root_path, template_id, template_version,
                    current_phase, created_at, updated_at
                 ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    st.project_id,
                    st.slug,
                    st.name,
                    st.root_path,
                    st.template_id,
                    st.template_version as i64,
                    st.current_phase,
                    format_rfc3339_utc(st.created_at),
                    format_rfc3339_utc(st.updated_at)
                ],
            )?;
            let init_entry = LifecycleHistoryEntry {
                id: format!("lh-import-init-{now}"),
                transition_id: "init".to_string(),
                kind: TransitionKind::Init,
                from_phase: None,
                to_phase: st.current_phase.clone(),
                template_id: st.template_id.clone(),
                template_version: st.template_version,
                actor: actor.to_string(),
                rationale: "Initialize project from JSONL import".to_string(),
                approval_id: None,
                created_at: st.created_at,
            };
            insert_lifecycle_history(&tx, &init_entry)?;
        }
    }

    let imported = insert_plan_entities_in_tx(&tx, &plan, actor, now)?;
    let event = AuditEvent::new(
        next_audit_event_id(&tx, "import", now)?,
        now,
        actor,
        "store.import",
        "project_state",
        plan.project_state
            .as_ref()
            .map(|s| s.project_id.as_str())
            .unwrap_or("unknown"),
        None,
        Some(format!("{imported} records")),
        None,
        serde_json::json!({ "imported_records": imported }).to_string(),
    );
    insert_audit_event(&tx, &event)?;
    tx.commit()?;
    Ok(imported)
}

/// Create an integrity-checked backup and atomically replace store contents from JSONL.
pub fn import_jsonl_replace(
    store: &mut ProjectStore,
    input: &str,
    actor: &str,
    backup_dest: Option<&Path>,
) -> StoreResult<ReplaceImportResult> {
    let plan = validate_jsonl_for_import(input)?;
    let now = unix_now();
    let resolved_backup = match backup_dest {
        Some(p) => p.to_path_buf(),
        None => store.default_backup_path(now)?,
    };
    let backup = store.backup_to(&resolved_backup)?;

    let fallback_state = store.project_state().ok();
    let target_state = plan
        .project_state
        .clone()
        .or(fallback_state)
        .ok_or_else(|| {
            StoreError::Invalid("JSONL export lacks a project_state record".to_string())
        })?;

    if let Some(db_path) = store.path().map(Path::to_path_buf) {
        let staging = db_path.with_extension("db.import.tmp");
        verify_no_symlink(&staging)?;
        if staging.exists() {
            let _ = fs::remove_file(&staging);
        }
        let mut staged_conn = Connection::open(&staging)?;
        set_file_mode_0600(&staging)?;
        configure_connection(&staged_conn, false)?;
        apply_v1_migrations(&mut staged_conn, now)?;
        let imported_records = populate_replacement_db(&mut staged_conn, &target_state, &plan, actor, now)?;
        let integrity = run_integrity_check(&staged_conn)?;
        drop(staged_conn);
        if !integrity.integrity_ok || integrity.foreign_key_violations > 0 {
            let _ = fs::remove_file(&staging);
            return Err(StoreError::Integrity(
                "staged import database failed integrity verification".to_string(),
            ));
        }
        let final_integrity = store.replace_file_from_staged(&staging)?;
        Ok(ReplaceImportResult {
            imported_records,
            backup,
            integrity: final_integrity,
        })
    } else {
        let mut fresh_conn = Connection::open_in_memory()?;
        configure_connection(&fresh_conn, false)?;
        apply_v1_migrations(&mut fresh_conn, now)?;
        let imported_records = populate_replacement_db(&mut fresh_conn, &target_state, &plan, actor, now)?;
        let integrity = run_integrity_check(&fresh_conn)?;
        if !integrity.integrity_ok || integrity.foreign_key_violations > 0 {
            return Err(StoreError::Integrity(
                "replacement in-memory database failed integrity verification".to_string(),
            ));
        }
        store.swap_in_memory_connection(fresh_conn);
        Ok(ReplaceImportResult {
            imported_records,
            backup,
            integrity,
        })
    }
}

fn populate_replacement_db(
    conn: &mut Connection,
    target_state: &LifecycleState,
    plan: &ValidatedImportPlan,
    actor: &str,
    now: i64,
) -> StoreResult<usize> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO project_state (
            id, project_id, slug, name, root_path, template_id, template_version,
            current_phase, created_at, updated_at
         ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            target_state.project_id,
            target_state.slug,
            target_state.name,
            target_state.root_path,
            target_state.template_id,
            target_state.template_version as i64,
            target_state.current_phase,
            format_rfc3339_utc(target_state.created_at),
            format_rfc3339_utc(now)
        ],
    )?;

    let imported_entities = insert_plan_entities_in_tx(&tx, plan, actor, now)?;

    // Insert approvals before lifecycle_history if referenced, already handled above.
    for entry in &plan.lifecycle_history {
        insert_lifecycle_history(&tx, entry)?;
    }

    for evt in &plan.audit_events {
        insert_audit_event(&tx, evt)?;
    }

    let replace_evt = AuditEvent::new(
        next_audit_event_id(&tx, "import-replace", now)?,
        now,
        actor,
        "store.import_replace",
        "project_state",
        &target_state.project_id,
        None,
        Some(format!("{imported_entities} records")),
        Some("Replace project database from validated JSONL export".to_string()),
        serde_json::json!({ "imported_records": imported_entities }).to_string(),
    );
    insert_audit_event(&tx, &replace_evt)?;
    tx.commit()?;
    Ok(imported_entities)
}

fn insert_plan_entities_in_tx(
    tx: &rusqlite::Transaction<'_>,
    plan: &ValidatedImportPlan,
    _actor: &str,
    _now: i64,
) -> StoreResult<usize> {
    let mut imported = 0usize;

    let existing_milestones = query_milestones(tx)?;
    for ms in &plan.milestones {
        if !existing_milestones.iter().any(|m| m.id == ms.id) {
            tx.execute(
                "INSERT INTO milestones (
                    id, key, title, description, phase_id, status, due_at, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    ms.id,
                    ms.key,
                    ms.title,
                    ms.description,
                    ms.phase_id,
                    ms.status.as_str(),
                    ms.due_at.map(format_rfc3339_utc),
                    format_rfc3339_utc(ms.created_at),
                    format_rfc3339_utc(ms.updated_at)
                ],
            )?;
            imported += 1;
        }
    }

    let mut present_items: BTreeSet<String> = query_work_items(tx, None, None)?
        .into_iter()
        .map(|w| w.id)
        .collect();
    let mut pending_items: Vec<&WorkItem> = plan
        .work_items
        .iter()
        .filter(|w| !present_items.contains(&w.id))
        .collect();

    while !pending_items.is_empty() {
        let mut next_pass = Vec::new();
        let mut progressed = false;
        for item in pending_items {
            let parent_ready = item
                .parent_id
                .as_deref()
                .map(|pid| present_items.contains(pid))
                .unwrap_or(true);
            if parent_ready {
                let labels_json = serde_json::to_string(&item.labels)?;
                tx.execute(
                    "INSERT INTO work_items (
                        id, key, kind, title, description, status, priority,
                        parent_id, milestone_id, phase_id, assignee, labels_json,
                        created_at, updated_at, closed_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                    params![
                        item.id,
                        item.key,
                        item.kind.as_str(),
                        item.title,
                        item.description,
                        item.status.as_str(),
                        item.priority.as_str(),
                        item.parent_id,
                        item.milestone_id,
                        item.phase_id,
                        item.assignee,
                        labels_json,
                        format_rfc3339_utc(item.created_at),
                        format_rfc3339_utc(item.updated_at),
                        item.closed_at.map(format_rfc3339_utc)
                    ],
                )?;
                present_items.insert(item.id.clone());
                imported += 1;
                progressed = true;
            } else {
                next_pass.push(item);
            }
        }
        if !progressed {
            return Err(StoreError::Invalid(
                "cannot resolve parent work item references during import".to_string(),
            ));
        }
        pending_items = next_pass;
    }

    let all_items = query_work_items(tx, None, None)?;
    validate_parent_dag(&all_items, None)?;

    let existing_deps = query_dependencies(tx)?;
    let mut combined_deps = existing_deps.clone();
    for dep in &plan.dependencies {
        if !existing_deps.iter().any(|e| {
            e.blocker_id == dep.blocker_id
                && e.blocked_id == dep.blocked_id
                && e.kind == dep.kind
        }) {
            validate_dependency_dag(&combined_deps, Some(dep))?;
            tx.execute(
                "INSERT INTO work_item_dependencies (blocker_id, blocked_id, kind, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    dep.blocker_id,
                    dep.blocked_id,
                    dep.kind.as_str(),
                    format_rfc3339_utc(dep.created_at)
                ],
            )?;
            combined_deps.push(dep.clone());
            imported += 1;
        }
    }

    let existing_delivs = query_deliverables(tx, None)?;
    for deliv in &plan.deliverables {
        if !existing_delivs.iter().any(|d| d.id == deliv.id) {
            tx.execute(
                "INSERT INTO deliverables (
                    id, key, title, description, milestone_id, phase_id, status,
                    evidence_uri, evidence_sha256, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    deliv.id,
                    deliv.key,
                    deliv.title,
                    deliv.description,
                    deliv.milestone_id,
                    deliv.phase_id,
                    deliv.status.as_str(),
                    deliv.evidence_uri.as_deref().unwrap_or(""),
                    deliv.evidence_sha256.as_deref().unwrap_or(""),
                    format_rfc3339_utc(deliv.created_at),
                    format_rfc3339_utc(deliv.updated_at)
                ],
            )?;
            imported += 1;
        }
    }

    let existing_wfs = query_workflow_executions(tx)?;
    for wf in &plan.workflow_executions {
        if !existing_wfs.iter().any(|w| w.id == wf.id) {
            let argv_json = serde_json::to_string(&wf.command_argv)?;
            tx.execute(
                "INSERT INTO workflow_executions (
                    id, workflow_kind, toolchain, command_argv_json, cwd, status,
                    exit_code, duration_ms, phase_id, work_item_id, output_excerpt,
                    started_at, finished_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    wf.id,
                    wf.workflow_kind.as_str(),
                    wf.toolchain.as_str(),
                    argv_json,
                    wf.cwd,
                    wf.status.as_str(),
                    wf.exit_code,
                    wf.duration_ms.map(|d| d as i64),
                    wf.phase_id,
                    wf.work_item_id,
                    wf.output_excerpt,
                    format_rfc3339_utc(wf.started_at),
                    wf.finished_at.map(format_rfc3339_utc)
                ],
            )?;
            imported += 1;
        }
    }

    let existing_apps = query_approvals(tx)?;
    for app in &plan.approvals {
        if !existing_apps.iter().any(|a| a.id == app.id) {
            tx.execute(
                "INSERT INTO approvals (
                    id, target_type, target_id, decision, actor, rationale, created_at, decided_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    app.id,
                    app.target_type.as_str(),
                    app.target_id,
                    app.decision.as_str(),
                    app.actor,
                    app.rationale,
                    format_rfc3339_utc(app.created_at),
                    app.decided_at.map(format_rfc3339_utc)
                ],
            )?;
            imported += 1;
        }
    }

    Ok(imported)
}

/// List available SQLite backup snapshots under `$XDG_STATE_HOME/aikya/backups/db`.
pub fn list_backup_files(dir: Option<&Path>) -> StoreResult<Vec<PathBuf>> {
    let target = dir
        .map(Path::to_path_buf)
        .unwrap_or_else(crate::registry::GlobalRegistry::default_backups_dir);
    if !target.exists() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(target)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("db") {
            files.push(path);
        }
    }
    files.sort();
    files.reverse();
    Ok(files)
}
