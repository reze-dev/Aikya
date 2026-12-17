use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use aikya_domain::{
    compute_milestone_progress, validate_dependency_dag, Approval, ApprovalDecision,
    ApprovalTargetType, AuditEvent, Deliverable, DeliverableStatus, DependencyKind,
    ExecutionStatus, GateContext, LifecycleEngine, LifecycleHistoryEntry, LifecycleState,
    LifecycleTemplate, Manifest, Milestone, MilestoneProgress, MilestoneStatus, Priority,
    ToolchainKind, TransitionKind, WorkItem, WorkItemDependency, WorkItemKind, WorkItemStatus,
    WorkflowExecution, WorkflowKind,
};
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};
use serde::{Deserialize, Serialize};

use crate::error::{StoreError, StoreResult};
use crate::migrations::{apply_v1_migrations, configure_connection};

/// Integrity report produced by `PRAGMA integrity_check` and `PRAGMA foreign_key_check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrityReport {
    pub integrity_ok: bool,
    pub messages: Vec<String>,
    pub foreign_key_violations: usize,
}

/// Receipt emitted after a verified online SQLite backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupReceipt {
    pub destination: PathBuf,
    pub bytes: u64,
    pub integrity: IntegrityReport,
}

/// Synchronous SQLite persistence store for one AIKYA project (`.aikya.db`).
pub struct ProjectStore {
    conn: Connection,
    path: Option<PathBuf>,
}

impl ProjectStore {
    /// Open or create a file-backed `.aikya.db` with WAL and foreign keys enabled.
    pub fn open(path: impl AsRef<Path>) -> StoreResult<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let mut conn = Connection::open(&path)?;
        configure_connection(&conn, true)?;
        apply_v1_migrations(&mut conn, unix_now())?;
        Ok(Self {
            conn,
            path: Some(path),
        })
    }

    /// Open an isolated in-memory project store for unit and integration tests.
    pub fn open_in_memory() -> StoreResult<Self> {
        let mut conn = Connection::open_in_memory()?;
        configure_connection(&conn, false)?;
        apply_v1_migrations(&mut conn, unix_now())?;
        Ok(Self { conn, path: None })
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Initialize `project_state` and append the founding audit event in a single transaction.
    pub fn init_project(
        &mut self,
        manifest: &Manifest,
        root_path: &str,
        actor: &str,
        timestamp: i64,
    ) -> StoreResult<LifecycleState> {
        manifest.validate()?;
        let initial_phase = manifest.resolved_initial_phase()?;
        let tx = self.conn.transaction()?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT project_id FROM project_state WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if existing.is_some() {
            return Err(StoreError::Invalid(
                "project_state is already initialized".to_string(),
            ));
        }

        tx.execute(
            "INSERT INTO project_state (
                id, project_id, slug, name, root_path, template_id, template_version,
                current_phase, created_at, updated_at
             ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                manifest.project.id,
                manifest.project.slug,
                manifest.project.name,
                root_path,
                manifest.lifecycle.template,
                manifest.lifecycle.template_version as i64,
                initial_phase,
                timestamp,
                timestamp
            ],
        )?;

        let event = AuditEvent::new(
            format!("evt-init-{timestamp}"),
            timestamp,
            actor,
            "project.init",
            "project_state",
            &manifest.project.id,
            None,
            Some(initial_phase.clone()),
            Some("Initialize project database".to_string()),
            serde_json::json!({
                "template": manifest.lifecycle.template,
                "template_version": manifest.lifecycle.template_version,
            })
            .to_string(),
        );
        insert_audit_event(&tx, &event)?;
        tx.commit()?;

        self.project_state()
    }

    pub fn project_state(&self) -> StoreResult<LifecycleState> {
        self.conn
            .query_row(
                "SELECT project_id, slug, name, root_path, template_id, template_version,
                        current_phase, created_at, updated_at
                 FROM project_state WHERE id = 1",
                [],
                |row| {
                    Ok(LifecycleState {
                        project_id: row.get(0)?,
                        slug: row.get(1)?,
                        name: row.get(2)?,
                        root_path: row.get(3)?,
                        template_id: row.get(4)?,
                        template_version: row.get::<_, i64>(5)? as u32,
                        current_phase: row.get(6)?,
                        created_at: row.get(7)?,
                        updated_at: row.get(8)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound("project_state".to_string()))
    }

    /// Evaluate and execute a lifecycle transition with atomic history and audit writes.
    #[allow(clippy::too_many_arguments)]
    pub fn transition_lifecycle(
        &mut self,
        template: &LifecycleTemplate,
        transition_id: &str,
        history_id: &str,
        actor: &str,
        rationale: &str,
        timestamp: i64,
    ) -> StoreResult<LifecycleHistoryEntry> {
        let mut state = self.project_state()?;
        let items = self.list_work_items(None, None)?;
        let deliverables = self.list_deliverables(None)?;
        let approvals = self.list_approvals()?;
        let workflows = self.list_workflow_executions()?;

        let ctx = GateContext {
            work_items: &items,
            deliverables: &deliverables,
            approvals: &approvals,
            workflows: &workflows,
        };
        let entry = LifecycleEngine::apply_transition(
            template,
            &mut state,
            transition_id,
            &ctx,
            history_id,
            actor,
            rationale,
            timestamp,
        )?;

        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE project_state SET current_phase = ?1, updated_at = ?2 WHERE id = 1",
            params![state.current_phase, state.updated_at],
        )?;
        tx.execute(
            "INSERT INTO lifecycle_history (
                id, transition_id, kind, from_phase, to_phase, template_id, template_version,
                actor, rationale, approval_id, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                entry.id,
                entry.transition_id,
                entry.kind.as_str(),
                entry.from_phase,
                entry.to_phase,
                entry.template_id,
                entry.template_version as i64,
                entry.actor,
                entry.rationale,
                entry.approval_id,
                entry.created_at
            ],
        )?;
        let event = AuditEvent::new(
            format!("evt-tr-{}", entry.id),
            timestamp,
            actor,
            "lifecycle.transition",
            "project_state",
            &state.project_id,
            Some(entry.from_phase.clone()),
            Some(entry.to_phase.clone()),
            Some(rationale.to_string()),
            serde_json::json!({
                "transition_id": entry.transition_id,
                "kind": entry.kind.as_str(),
                "approval_id": entry.approval_id,
            })
            .to_string(),
        );
        insert_audit_event(&tx, &event)?;
        tx.commit()?;
        Ok(entry)
    }

    pub fn list_lifecycle_history(&self) -> StoreResult<Vec<LifecycleHistoryEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, transition_id, kind, from_phase, to_phase, template_id,
                    template_version, actor, rationale, approval_id, created_at
             FROM lifecycle_history ORDER BY created_at ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let kind_str: String = row.get(2)?;
            let kind = match kind_str.as_str() {
                "forward" => TransitionKind::Forward,
                "backward" => TransitionKind::Backward,
                _ => TransitionKind::Reopen,
            };
            Ok(LifecycleHistoryEntry {
                id: row.get(0)?,
                transition_id: row.get(1)?,
                kind,
                from_phase: row.get(3)?,
                to_phase: row.get(4)?,
                template_id: row.get(5)?,
                template_version: row.get::<_, i64>(6)? as u32,
                actor: row.get(7)?,
                rationale: row.get(8)?,
                approval_id: row.get(9)?,
                created_at: row.get(10)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Insert a new work item and matching audit event atomically.
    pub fn create_work_item(&mut self, item: &WorkItem, actor: &str) -> StoreResult<()> {
        item.validate()?;
        let labels_json = serde_json::to_string(&item.labels)?;
        let tx = self.conn.transaction()?;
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
                item.created_at,
                item.updated_at,
                item.closed_at
            ],
        )?;
        let event = AuditEvent::new(
            format!("evt-wi-create-{}", item.id),
            item.created_at,
            actor,
            "work_item.create",
            item.kind.as_str(),
            &item.id,
            None,
            Some(item.status.to_string()),
            None,
            serde_json::json!({ "key": item.key, "title": item.title }).to_string(),
        );
        insert_audit_event(&tx, &event)?;
        tx.commit()?;
        Ok(())
    }

    pub fn get_work_item(&self, id_or_key: &str) -> StoreResult<WorkItem> {
        self.conn
            .query_row(
                "SELECT id, key, kind, title, description, status, priority, parent_id,
                        milestone_id, phase_id, assignee, labels_json, created_at, updated_at, closed_at
                 FROM work_items WHERE id = ?1 OR key = ?1",
                [id_or_key],
                map_work_item,
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("work_item `{id_or_key}`")))
    }

    pub fn list_work_items(
        &self,
        kind_filter: Option<WorkItemKind>,
        status_filter: Option<WorkItemStatus>,
    ) -> StoreResult<Vec<WorkItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, key, kind, title, description, status, priority, parent_id,
                    milestone_id, phase_id, assignee, labels_json, created_at, updated_at, closed_at
             FROM work_items
             WHERE (?1 IS NULL OR kind = ?1)
               AND (?2 IS NULL OR status = ?2)
             ORDER BY created_at ASC, key ASC",
        )?;
        let kind_str = kind_filter.map(|k| k.as_str().to_string());
        let status_str = status_filter.map(|s| s.as_str().to_string());
        let rows = stmt.query_map(params![kind_str, status_str], map_work_item)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn update_work_item_status(
        &mut self,
        id_or_key: &str,
        next_status: WorkItemStatus,
        actor: &str,
        rationale: Option<&str>,
        timestamp: i64,
    ) -> StoreResult<WorkItem> {
        let mut item = self.get_work_item(id_or_key)?;
        let previous = item.status.to_string();
        item.transition_status(next_status, timestamp)?;

        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE work_items SET status = ?1, updated_at = ?2, closed_at = ?3 WHERE id = ?4",
            params![
                item.status.as_str(),
                item.updated_at,
                item.closed_at,
                item.id
            ],
        )?;
        let event = AuditEvent::new(
            format!("evt-wi-upd-{}-{timestamp}", item.id),
            timestamp,
            actor,
            "work_item.status_change",
            item.kind.as_str(),
            &item.id,
            Some(previous),
            Some(item.status.to_string()),
            rationale.map(str::to_string),
            serde_json::json!({ "key": item.key }).to_string(),
        );
        insert_audit_event(&tx, &event)?;
        tx.commit()?;
        Ok(item)
    }

    /// Full-text search across work item keys, titles, and descriptions via FTS5.
    pub fn search_work_items(&self, query: &str) -> StoreResult<Vec<WorkItem>> {
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        let mut stmt = self.conn.prepare(
            "SELECT w.id, w.key, w.kind, w.title, w.description, w.status, w.priority,
                    w.parent_id, w.milestone_id, w.phase_id, w.assignee, w.labels_json,
                    w.created_at, w.updated_at, w.closed_at
             FROM work_items w
             JOIN work_items_fts f ON w.rowid = f.rowid
             WHERE work_items_fts MATCH ?1
             ORDER BY bm25(work_items_fts), w.key ASC",
        )?;
        let rows = stmt.query_map([query], map_work_item)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Insert a work-item dependency edge after validating strict DAG acyclicity inside the transaction.
    pub fn add_dependency(
        &mut self,
        dep: &WorkItemDependency,
        actor: &str,
    ) -> StoreResult<()> {
        let tx = self.conn.transaction()?;
        let existing = load_dependencies_in_tx(&tx)?;
        validate_dependency_dag(&existing, Some(dep))?;

        tx.execute(
            "INSERT INTO work_item_dependencies (blocker_id, blocked_id, kind, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                dep.blocker_id,
                dep.blocked_id,
                dep.kind.as_str(),
                dep.created_at
            ],
        )?;
        let event = AuditEvent::new(
            format!("evt-dep-{}-{}-{}", dep.blocker_id, dep.blocked_id, dep.created_at),
            dep.created_at,
            actor,
            "work_item_dependency.add",
            "work_item_dependency",
            format!("{}:{}", dep.blocker_id, dep.blocked_id),
            None,
            Some(dep.kind.to_string()),
            None,
            serde_json::to_string(dep)?,
        );
        insert_audit_event(&tx, &event)?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_dependencies(&self) -> StoreResult<Vec<WorkItemDependency>> {
        let mut stmt = self.conn.prepare(
            "SELECT blocker_id, blocked_id, kind, created_at
             FROM work_item_dependencies ORDER BY created_at ASC, blocker_id ASC, blocked_id ASC",
        )?;
        let rows = stmt.query_map([], map_dependency)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn create_milestone(&mut self, milestone: &Milestone, actor: &str) -> StoreResult<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO milestones (
                id, key, title, description, phase_id, status, due_at, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                milestone.id,
                milestone.key,
                milestone.title,
                milestone.description,
                milestone.phase_id,
                milestone.status.as_str(),
                milestone.due_at,
                milestone.created_at,
                milestone.updated_at
            ],
        )?;
        let event = AuditEvent::new(
            format!("evt-ms-create-{}", milestone.id),
            milestone.created_at,
            actor,
            "milestone.create",
            "milestone",
            &milestone.id,
            None,
            Some(milestone.status.to_string()),
            None,
            serde_json::json!({ "key": milestone.key, "title": milestone.title }).to_string(),
        );
        insert_audit_event(&tx, &event)?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_milestones(&self) -> StoreResult<Vec<Milestone>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, key, title, description, phase_id, status, due_at, created_at, updated_at
             FROM milestones ORDER BY created_at ASC, key ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let status_str: String = row.get(5)?;
            let status = MilestoneStatus::parse(&status_str).map_err(domain_to_sql_err)?;
            Ok(Milestone {
                id: row.get(0)?,
                key: row.get(1)?,
                title: row.get(2)?,
                description: row.get(3)?,
                phase_id: row.get(4)?,
                status,
                due_at: row.get(6)?,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn milestone_progress(&self, milestone_id_or_key: &str) -> StoreResult<MilestoneProgress> {
        let ms = self
            .list_milestones()?
            .into_iter()
            .find(|m| m.id == milestone_id_or_key || m.key == milestone_id_or_key)
            .ok_or_else(|| StoreError::NotFound(format!("milestone `{milestone_id_or_key}`")))?;
        let items = self.list_work_items(None, None)?;
        let deliverables = self.list_deliverables(None)?;
        Ok(compute_milestone_progress(&ms.id, &items, &deliverables))
    }

    pub fn create_deliverable(&mut self, deliv: &Deliverable, actor: &str) -> StoreResult<()> {
        let tx = self.conn.transaction()?;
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
                deliv.evidence_uri,
                deliv.evidence_sha256,
                deliv.created_at,
                deliv.updated_at
            ],
        )?;
        let event = AuditEvent::new(
            format!("evt-deliv-create-{}", deliv.id),
            deliv.created_at,
            actor,
            "deliverable.create",
            "deliverable",
            &deliv.id,
            None,
            Some(deliv.status.to_string()),
            None,
            serde_json::json!({ "key": deliv.key, "phase_id": deliv.phase_id }).to_string(),
        );
        insert_audit_event(&tx, &event)?;
        tx.commit()?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_deliverable_status(
        &mut self,
        id_or_key: &str,
        next_status: DeliverableStatus,
        evidence_uri: Option<String>,
        evidence_sha256: Option<String>,
        actor: &str,
        rationale: Option<&str>,
        timestamp: i64,
    ) -> StoreResult<Deliverable> {
        let mut deliv = self
            .list_deliverables(None)?
            .into_iter()
            .find(|d| d.id == id_or_key || d.key == id_or_key)
            .ok_or_else(|| StoreError::NotFound(format!("deliverable `{id_or_key}`")))?;
        let prev = deliv.status.to_string();
        deliv.transition_status(next_status, evidence_uri, evidence_sha256, timestamp)?;

        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE deliverables
             SET status = ?1, evidence_uri = ?2, evidence_sha256 = ?3, updated_at = ?4
             WHERE id = ?5",
            params![
                deliv.status.as_str(),
                deliv.evidence_uri,
                deliv.evidence_sha256,
                deliv.updated_at,
                deliv.id
            ],
        )?;
        let event = AuditEvent::new(
            format!("evt-deliv-upd-{}-{timestamp}", deliv.id),
            timestamp,
            actor,
            "deliverable.status_change",
            "deliverable",
            &deliv.id,
            Some(prev),
            Some(deliv.status.to_string()),
            rationale.map(str::to_string),
            serde_json::json!({ "key": deliv.key }).to_string(),
        );
        insert_audit_event(&tx, &event)?;
        tx.commit()?;
        Ok(deliv)
    }

    pub fn list_deliverables(&self, phase_id: Option<&str>) -> StoreResult<Vec<Deliverable>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, key, title, description, milestone_id, phase_id, status,
                    evidence_uri, evidence_sha256, created_at, updated_at
             FROM deliverables
             WHERE (?1 IS NULL OR phase_id = ?1)
             ORDER BY created_at ASC, key ASC",
        )?;
        let rows = stmt.query_map([phase_id], |row| {
            let status_str: String = row.get(6)?;
            let status = DeliverableStatus::parse(&status_str).map_err(domain_to_sql_err)?;
            Ok(Deliverable {
                id: row.get(0)?,
                key: row.get(1)?,
                title: row.get(2)?,
                description: row.get(3)?,
                milestone_id: row.get(4)?,
                phase_id: row.get(5)?,
                status,
                evidence_uri: row.get(7)?,
                evidence_sha256: row.get(8)?,
                created_at: row.get(9)?,
                updated_at: row.get(10)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn record_workflow_execution(
        &mut self,
        exec: &WorkflowExecution,
        actor: &str,
    ) -> StoreResult<()> {
        exec.validate()?;
        let argv_json = serde_json::to_string(&exec.command_argv)?;
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO workflow_executions (
                id, workflow_kind, toolchain, command_argv_json, cwd, status,
                exit_code, duration_ms, phase_id, work_item_id, output_excerpt,
                started_at, finished_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                exec.id,
                exec.workflow_kind.as_str(),
                exec.toolchain.as_str(),
                argv_json,
                exec.cwd,
                exec.status.as_str(),
                exec.exit_code,
                exec.duration_ms.map(|d| d as i64),
                exec.phase_id,
                exec.work_item_id,
                exec.output_excerpt,
                exec.started_at,
                exec.finished_at
            ],
        )?;
        let event = AuditEvent::new(
            format!("evt-wf-{}", exec.id),
            exec.finished_at.unwrap_or(exec.started_at),
            actor,
            "workflow_execution.record",
            "workflow_execution",
            &exec.id,
            None,
            Some(exec.status.to_string()),
            None,
            serde_json::json!({
                "kind": exec.workflow_kind.as_str(),
                "toolchain": exec.toolchain.as_str(),
                "exit_code": exec.exit_code,
            })
            .to_string(),
        );
        insert_audit_event(&tx, &event)?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_workflow_executions(&self) -> StoreResult<Vec<WorkflowExecution>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, workflow_kind, toolchain, command_argv_json, cwd, status,
                    exit_code, duration_ms, phase_id, work_item_id, output_excerpt,
                    started_at, finished_at
             FROM workflow_executions ORDER BY started_at ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let kind_str: String = row.get(1)?;
            let tc_str: String = row.get(2)?;
            let argv_json: String = row.get(3)?;
            let status_str: String = row.get(5)?;
            let workflow_kind = WorkflowKind::parse(&kind_str).map_err(domain_to_sql_err)?;
            let toolchain = ToolchainKind::parse(&tc_str).map_err(domain_to_sql_err)?;
            let status = ExecutionStatus::parse(&status_str).map_err(domain_to_sql_err)?;
            let command_argv: Vec<String> = serde_json::from_str(&argv_json).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    3,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?;
            Ok(WorkflowExecution {
                id: row.get(0)?,
                workflow_kind,
                toolchain,
                command_argv,
                cwd: row.get(4)?,
                status,
                exit_code: row.get(6)?,
                duration_ms: row.get::<_, Option<i64>>(7)?.map(|d| d as u64),
                phase_id: row.get(8)?,
                work_item_id: row.get(9)?,
                output_excerpt: row.get(10)?,
                started_at: row.get(11)?,
                finished_at: row.get(12)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn record_approval(&mut self, approval: &Approval) -> StoreResult<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO approvals (
                id, target_type, target_id, decision, actor, rationale, created_at, decided_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                approval.id,
                approval.target_type.as_str(),
                approval.target_id,
                approval.decision.as_str(),
                approval.actor,
                approval.rationale,
                approval.created_at,
                approval.decided_at
            ],
        )?;
        let event = AuditEvent::new(
            format!("evt-app-{}", approval.id),
            approval.decided_at.unwrap_or(approval.created_at),
            &approval.actor,
            "approval.record",
            approval.target_type.as_str(),
            &approval.target_id,
            None,
            Some(approval.decision.to_string()),
            Some(approval.rationale.clone()),
            serde_json::json!({ "approval_id": approval.id }).to_string(),
        );
        insert_audit_event(&tx, &event)?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_approvals(&self) -> StoreResult<Vec<Approval>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, target_type, target_id, decision, actor, rationale, created_at, decided_at
             FROM approvals ORDER BY created_at ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let tt_str: String = row.get(1)?;
            let dec_str: String = row.get(3)?;
            let target_type = ApprovalTargetType::parse(&tt_str).map_err(domain_to_sql_err)?;
            let decision = ApprovalDecision::parse(&dec_str).map_err(domain_to_sql_err)?;
            Ok(Approval {
                id: row.get(0)?,
                target_type,
                target_id: row.get(2)?,
                decision,
                actor: row.get(4)?,
                rationale: row.get(5)?,
                created_at: row.get(6)?,
                decided_at: row.get(7)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn list_audit_events(&self, limit: Option<usize>) -> StoreResult<Vec<AuditEvent>> {
        let sql = if limit.is_some() {
            "SELECT seq, id, occurred_at, actor, action, entity_type, entity_id,
                    from_state, to_state, rationale, payload_json
             FROM audit_events ORDER BY seq DESC LIMIT ?1"
        } else {
            "SELECT seq, id, occurred_at, actor, action, entity_type, entity_id,
                    from_state, to_state, rationale, payload_json
             FROM audit_events ORDER BY seq ASC"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let mut map_row = |row: &Row<'_>| {
            Ok(AuditEvent {
                seq: row.get(0)?,
                id: row.get(1)?,
                occurred_at: row.get(2)?,
                actor: row.get(3)?,
                action: row.get(4)?,
                entity_type: row.get(5)?,
                entity_id: row.get(6)?,
                from_state: row.get(7)?,
                to_state: row.get(8)?,
                rationale: row.get(9)?,
                payload_json: row.get(10)?,
            })
        };
        let rows = if let Some(n) = limit {
            stmt.query_map([n as i64], &mut map_row)?
                .collect::<Result<Vec<_>, _>>()?
        } else {
            stmt.query_map([], &mut map_row)?
                .collect::<Result<Vec<_>, _>>()?
        };
        Ok(rows)
    }

    /// Run SQLite `PRAGMA integrity_check` and `PRAGMA foreign_key_check`.
    pub fn integrity_check(&self) -> StoreResult<IntegrityReport> {
        run_integrity_check(&self.conn)
    }

    /// Perform an online SQLite backup to `dest` and verify the backup integrity.
    pub fn backup_to(&self, dest: impl AsRef<Path>) -> StoreResult<BackupReceipt> {
        let dest = dest.as_ref().to_path_buf();
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let mut dst_conn = Connection::open(&dest)?;
        let backup = rusqlite::backup::Backup::new(&self.conn, &mut dst_conn)?;
        backup.run_to_completion(64, std::time::Duration::from_millis(5), None)?;
        drop(backup);
        configure_connection(&dst_conn, true)?;
        let integrity = run_integrity_check(&dst_conn)?;
        if !integrity.integrity_ok || integrity.foreign_key_violations > 0 {
            return Err(StoreError::Integrity(format!(
                "backup verification failed: {:?}",
                integrity
            )));
        }
        drop(dst_conn);
        let bytes = std::fs::metadata(&dest)?.len();
        Ok(BackupReceipt {
            destination: dest,
            bytes,
            integrity,
        })
    }
}

fn run_integrity_check(conn: &Connection) -> StoreResult<IntegrityReport> {
    let mut stmt = conn.prepare("PRAGMA integrity_check;")?;
    let messages: Vec<String> = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    let integrity_ok = messages.len() == 1 && messages[0].eq_ignore_ascii_case("ok");

    let mut fk_stmt = conn.prepare("PRAGMA foreign_key_check;")?;
    let fk_rows = fk_stmt.query_map([], |_row| Ok(()))?;
    let foreign_key_violations = fk_rows.count();

    Ok(IntegrityReport {
        integrity_ok,
        messages,
        foreign_key_violations,
    })
}

fn insert_audit_event(tx: &Transaction<'_>, event: &AuditEvent) -> StoreResult<()> {
    tx.execute(
        "INSERT INTO audit_events (
            id, occurred_at, actor, action, entity_type, entity_id,
            from_state, to_state, rationale, payload_json
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            event.id,
            event.occurred_at,
            event.actor,
            event.action,
            event.entity_type,
            event.entity_id,
            event.from_state,
            event.to_state,
            event.rationale,
            event.payload_json
        ],
    )?;
    Ok(())
}

fn load_dependencies_in_tx(tx: &Transaction<'_>) -> StoreResult<Vec<WorkItemDependency>> {
    let mut stmt = tx.prepare(
        "SELECT blocker_id, blocked_id, kind, created_at FROM work_item_dependencies",
    )?;
    let rows = stmt.query_map([], map_dependency)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

fn map_dependency(row: &Row<'_>) -> rusqlite::Result<WorkItemDependency> {
    let kind_str: String = row.get(2)?;
    let kind = DependencyKind::parse(&kind_str).map_err(domain_to_sql_err)?;
    Ok(WorkItemDependency {
        blocker_id: row.get(0)?,
        blocked_id: row.get(1)?,
        kind,
        created_at: row.get(3)?,
    })
}

fn map_work_item(row: &Row<'_>) -> rusqlite::Result<WorkItem> {
    let kind_str: String = row.get(2)?;
    let status_str: String = row.get(5)?;
    let priority_str: String = row.get(6)?;
    let labels_json: String = row.get(11)?;

    let kind = WorkItemKind::parse(&kind_str).map_err(domain_to_sql_err)?;
    let status = WorkItemStatus::parse(&status_str).map_err(domain_to_sql_err)?;
    let priority = Priority::parse(&priority_str).map_err(domain_to_sql_err)?;
    let labels: Vec<String> = serde_json::from_str(&labels_json).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(11, rusqlite::types::Type::Text, Box::new(e))
    })?;

    Ok(WorkItem {
        id: row.get(0)?,
        key: row.get(1)?,
        kind,
        title: row.get(3)?,
        description: row.get(4)?,
        status,
        priority,
        parent_id: row.get(7)?,
        milestone_id: row.get(8)?,
        phase_id: row.get(9)?,
        assignee: row.get(10)?,
        labels,
        created_at: row.get(12)?,
        updated_at: row.get(13)?,
        closed_at: row.get(14)?,
    })
}

fn domain_to_sql_err(err: aikya_domain::DomainError) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(err))
}

pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
