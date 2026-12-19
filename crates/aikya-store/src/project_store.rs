use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use aikya_domain::{
    blocked_work_items, compute_milestone_progress, ready_work_items, validate_dependency_dag,
    validate_parent_dag, Approval, ApprovalDecision, ApprovalTargetType, AuditEvent, Deliverable,
    DeliverableStatus, DependencyKind, DomainError, ExecutionStatus, GateContext, LifecycleEngine,
    LifecycleHistoryEntry, LifecycleMigrationPlan, LifecycleState, LifecycleTemplate, Manifest,
    Milestone, MilestoneProgress, MilestoneStatus, Priority, ToolchainKind, TransitionKind,
    WorkItem, WorkItemDependency, WorkItemKind, WorkItemStatus, WorkflowExecution, WorkflowKind,
};
use rusqlite::{
    params, Connection, OpenFlags, OptionalExtension, Row, Transaction, TransactionBehavior,
};
use serde::{Deserialize, Serialize};

use crate::error::{StoreError, StoreResult};
use crate::migrations::{
    apply_v1_migrations, configure_connection, ensure_private_dir, format_compact_utc,
    format_rfc3339_utc, read_opt_timestamp, read_timestamp, set_file_mode_0600, verify_no_symlink,
    SCHEMA_VERSION,
};
use crate::registry::GlobalRegistry;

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
        verify_no_symlink(&path)?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
                verify_no_symlink(parent)?;
            }
        }
        let mut conn = Connection::open(&path)?;
        set_file_mode_0600(&path)?;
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

    /// Open an existing `.aikya.db` read-only for low-latency status queries.
    pub fn open_readonly(path: impl AsRef<Path>) -> StoreResult<Self> {
        let path = path.as_ref().to_path_buf();
        verify_no_symlink(&path)?;
        if !path.is_file() {
            return Err(StoreError::NotFound(format!(
                "project database `{}` does not exist",
                path.display()
            )));
        }
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(&path, flags)?;
        conn.execute_batch(
            "PRAGMA busy_timeout = 5000; PRAGMA foreign_keys = ON; PRAGMA query_only = ON;",
        )?;
        let applied: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version = ?1",
                [SCHEMA_VERSION],
                |row| row.get(0),
            )
            .map_err(|_| {
                StoreError::Integrity(format!(
                    "database `{}` lacks v{SCHEMA_VERSION} schema_migrations",
                    path.display()
                ))
            })?;
        if applied == 0 {
            return Err(StoreError::Integrity(format!(
                "database `{}` lacks v{SCHEMA_VERSION} schema migration",
                path.display()
            )));
        }
        Ok(Self {
            conn,
            path: Some(path),
        })
    }

    /// Open an existing SQLite file read-only and verify integrity without mutating bytes.
    pub fn verify_backup_file(path: impl AsRef<Path>) -> StoreResult<IntegrityReport> {
        let path = path.as_ref();
        verify_no_symlink(path)?;
        if !path.is_file() {
            return Err(StoreError::NotFound(format!(
                "backup file `{}` does not exist",
                path.display()
            )));
        }
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(path, flags)?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;")?;
        run_integrity_check(&conn)
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    pub(crate) fn connection_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    pub(crate) fn swap_in_memory_connection(&mut self, conn: Connection) {
        self.conn = conn;
    }

    pub(crate) fn replace_file_from_staged(&mut self, staged_path: &Path) -> StoreResult<IntegrityReport> {
        let Some(db_path) = self.path.clone() else {
            return Err(StoreError::Invalid(
                "cannot replace file on an in-memory store".to_string(),
            ));
        };
        let dummy = Connection::open_in_memory()?;
        let old_conn = std::mem::replace(&mut self.conn, dummy);
        drop(old_conn);

        for suffix in ["-wal", "-shm"] {
            let sidecar = PathBuf::from(format!("{}{}", db_path.display(), suffix));
            if sidecar.exists() {
                let _ = fs::remove_file(sidecar);
            }
        }
        fs::rename(staged_path, &db_path)?;
        set_file_mode_0600(&db_path)?;

        let reopened = Connection::open(&db_path)?;
        configure_connection(&reopened, true)?;
        self.conn = reopened;
        self.integrity_check()
    }

    /// Initialize `project_state`, `lifecycle_history`, and `audit_events` in one transaction.
    pub fn init_project(
        &mut self,
        manifest: &Manifest,
        root_path: &str,
        actor: &str,
        timestamp: i64,
    ) -> StoreResult<LifecycleState> {
        manifest.validate()?;
        let initial_phase = manifest.resolved_initial_phase()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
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

        let ts_str = format_rfc3339_utc(timestamp);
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
                ts_str,
                ts_str
            ],
        )?;

        let init_hist_id = format!("lh-init-{timestamp}-{}", next_audit_seq(&tx)?);
        tx.execute(
            "INSERT INTO lifecycle_history (
                id, transition_id, kind, from_phase, to_phase, template_id, template_version,
                actor, rationale, approval_id, created_at
             ) VALUES (?1, ?2, ?3, NULL, ?4, ?5, ?6, ?7, ?8, NULL, ?9)",
            params![
                init_hist_id,
                "init",
                TransitionKind::Init.as_str(),
                initial_phase,
                manifest.lifecycle.template,
                manifest.lifecycle.template_version as i64,
                actor,
                "Initialize project lifecycle",
                ts_str
            ],
        )?;

        let event = AuditEvent::new(
            next_audit_event_id(&tx, "init", timestamp)?,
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
        query_project_state(&self.conn)
    }

    /// Check whether the store contains non-initial domain records.
    pub fn has_domain_records(&self) -> StoreResult<bool> {
        let count: i64 = self.conn.query_row(
            "SELECT
                (SELECT COUNT(*) FROM milestones) +
                (SELECT COUNT(*) FROM work_items) +
                (SELECT COUNT(*) FROM work_item_dependencies) +
                (SELECT COUNT(*) FROM deliverables) +
                (SELECT COUNT(*) FROM workflow_executions) +
                (SELECT COUNT(*) FROM approvals) +
                (SELECT COUNT(*) FROM lifecycle_history WHERE kind <> 'init')",
            [],
            |row| row.get(0),
        )?;
        Ok(count > 0)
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
        self.transition_lifecycle_inner(
            None,
            template,
            transition_id,
            history_id,
            actor,
            rationale,
            timestamp,
        )
    }

    /// Evaluate and execute a lifecycle transition after verifying manifest template pin.
    #[allow(clippy::too_many_arguments)]
    pub fn transition_lifecycle_pinned(
        &mut self,
        manifest: &Manifest,
        template: &LifecycleTemplate,
        transition_id: &str,
        history_id: &str,
        actor: &str,
        rationale: &str,
        timestamp: i64,
    ) -> StoreResult<LifecycleHistoryEntry> {
        self.transition_lifecycle_inner(
            Some(manifest),
            template,
            transition_id,
            history_id,
            actor,
            rationale,
            timestamp,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn transition_lifecycle_inner(
        &mut self,
        manifest: Option<&Manifest>,
        template: &LifecycleTemplate,
        transition_id: &str,
        history_id: &str,
        actor: &str,
        rationale: &str,
        timestamp: i64,
    ) -> StoreResult<LifecycleHistoryEntry> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut state = query_project_state(&tx)?;
        if let Some(m) = manifest {
            LifecycleEngine::verify_template_pin(m, &state)?;
        }

        let items = query_work_items(&tx, None, None)?;
        let deliverables = query_deliverables(&tx, None)?;
        let approvals = query_approvals(&tx)?;
        let workflows = query_workflow_executions(&tx)?;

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

        tx.execute(
            "UPDATE project_state SET current_phase = ?1, updated_at = ?2 WHERE id = 1",
            params![state.current_phase, format_rfc3339_utc(state.updated_at)],
        )?;
        insert_lifecycle_history(&tx, &entry)?;
        let event = AuditEvent::new(
            next_audit_event_id(&tx, "tr", timestamp)?,
            timestamp,
            actor,
            "lifecycle.transition",
            "project_state",
            &state.project_id,
            entry.from_phase.clone(),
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

    /// Execute an explicit lifecycle template or version migration inside one transaction.
    #[allow(clippy::too_many_arguments)]
    pub fn migrate_lifecycle(
        &mut self,
        from_template: Option<&LifecycleTemplate>,
        to_template: &LifecycleTemplate,
        phase_map: &BTreeMap<String, String>,
        actor: &str,
        rationale: &str,
        timestamp: i64,
    ) -> StoreResult<(LifecycleMigrationPlan, LifecycleHistoryEntry)> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut state = query_project_state(&tx)?;
        let plan =
            LifecycleEngine::plan_migration(from_template, to_template, &state, phase_map)?;
        let seq = next_audit_seq(&tx)?;
        let hist_id = format!("lh-mig-{timestamp}-{seq}");
        let entry = LifecycleEngine::apply_migration(
            &plan,
            &mut state,
            hist_id,
            actor,
            rationale,
            timestamp,
        )?;

        let ts_str = format_rfc3339_utc(timestamp);
        tx.execute(
            "UPDATE project_state
             SET template_id = ?1, template_version = ?2, current_phase = ?3, updated_at = ?4
             WHERE id = 1",
            params![
                state.template_id,
                state.template_version as i64,
                state.current_phase,
                ts_str
            ],
        )?;

        for (old_phase, new_phase) in &plan.phase_mappings {
            if old_phase != new_phase {
                tx.execute(
                    "UPDATE work_items SET phase_id = ?1, updated_at = ?2 WHERE phase_id = ?3",
                    params![new_phase, ts_str, old_phase],
                )?;
                tx.execute(
                    "UPDATE milestones SET phase_id = ?1, updated_at = ?2 WHERE phase_id = ?3",
                    params![new_phase, ts_str, old_phase],
                )?;
                tx.execute(
                    "UPDATE deliverables SET phase_id = ?1, updated_at = ?2 WHERE phase_id = ?3",
                    params![new_phase, ts_str, old_phase],
                )?;
                tx.execute(
                    "UPDATE workflow_executions SET phase_id = ?1 WHERE phase_id = ?2",
                    params![new_phase, old_phase],
                )?;
            }
        }

        insert_lifecycle_history(&tx, &entry)?;
        let event = AuditEvent::new(
            next_audit_event_id(&tx, "mig", timestamp)?,
            timestamp,
            actor,
            "lifecycle.migrate",
            "project_state",
            &state.project_id,
            Some(format!("{}@{}:{}", plan.from_template_id, plan.from_template_version, plan.from_phase)),
            Some(format!("{}@{}:{}", plan.to_template_id, plan.to_template_version, plan.to_phase)),
            Some(rationale.to_string()),
            serde_json::to_string(&plan)?,
        );
        insert_audit_event(&tx, &event)?;
        tx.commit()?;
        Ok((plan, entry))
    }

    pub fn list_lifecycle_history(&self) -> StoreResult<Vec<LifecycleHistoryEntry>> {
        query_lifecycle_history(&self.conn)
    }

    /// Insert a new work item and matching audit event atomically.
    pub fn create_work_item(&mut self, item: &WorkItem, actor: &str) -> StoreResult<()> {
        item.validate()?;
        let labels_json = serde_json::to_string(&item.labels)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(ref pid) = item.parent_id {
            if query_work_item_optional(&tx, pid)?.is_none() {
                return Err(StoreError::NotFound(format!("parent work_item `{pid}`")));
            }
        }
        if let Some(ref mid) = item.milestone_id {
            if query_milestone_optional(&tx, mid)?.is_none() {
                return Err(StoreError::NotFound(format!("milestone `{mid}`")));
            }
        }
        let existing_items = query_work_items(&tx, None, None)?;
        validate_parent_dag(&existing_items, Some(item))?;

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
        let event = AuditEvent::new(
            next_audit_event_id(&tx, "wi-create", item.created_at)?,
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

    /// Update mutable fields on an existing work item while preserving DAG invariants.
    pub fn update_work_item(&mut self, updated: &WorkItem, actor: &str) -> StoreResult<WorkItem> {
        updated.validate()?;
        let labels_json = serde_json::to_string(&updated.labels)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let prev = query_work_item_optional(&tx, &updated.id)?
            .ok_or_else(|| StoreError::NotFound(format!("work_item `{}`", updated.id)))?;
        if let Some(ref pid) = updated.parent_id {
            if query_work_item_optional(&tx, pid)?.is_none() {
                return Err(StoreError::NotFound(format!("parent work_item `{pid}`")));
            }
        }
        if let Some(ref mid) = updated.milestone_id {
            if query_milestone_optional(&tx, mid)?.is_none() {
                return Err(StoreError::NotFound(format!("milestone `{mid}`")));
            }
        }
        let existing_items = query_work_items(&tx, None, None)?;
        validate_parent_dag(&existing_items, Some(updated))?;

        tx.execute(
            "UPDATE work_items
             SET title = ?1, description = ?2, priority = ?3, parent_id = ?4,
                 milestone_id = ?5, phase_id = ?6, assignee = ?7, labels_json = ?8, updated_at = ?9
             WHERE id = ?10",
            params![
                updated.title,
                updated.description,
                updated.priority.as_str(),
                updated.parent_id,
                updated.milestone_id,
                updated.phase_id,
                updated.assignee,
                labels_json,
                format_rfc3339_utc(updated.updated_at),
                updated.id
            ],
        )?;
        let event = AuditEvent::new(
            next_audit_event_id(&tx, "wi-edit", updated.updated_at)?,
            updated.updated_at,
            actor,
            "work_item.update",
            updated.kind.as_str(),
            &updated.id,
            Some(prev.title),
            Some(updated.title.clone()),
            None,
            serde_json::json!({ "key": updated.key }).to_string(),
        );
        insert_audit_event(&tx, &event)?;
        tx.commit()?;
        self.get_work_item(&updated.id)
    }

    pub fn get_work_item(&self, id_or_key: &str) -> StoreResult<WorkItem> {
        query_work_item_optional(&self.conn, id_or_key)?
            .ok_or_else(|| StoreError::NotFound(format!("work_item `{id_or_key}`")))
    }

    pub fn list_work_items(
        &self,
        kind_filter: Option<WorkItemKind>,
        status_filter: Option<WorkItemStatus>,
    ) -> StoreResult<Vec<WorkItem>> {
        query_work_items(&self.conn, kind_filter, status_filter)
    }

    pub fn update_work_item_status(
        &mut self,
        id_or_key: &str,
        next_status: WorkItemStatus,
        actor: &str,
        rationale: Option<&str>,
        timestamp: i64,
    ) -> StoreResult<WorkItem> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut item = query_work_item_optional(&tx, id_or_key)?
            .ok_or_else(|| StoreError::NotFound(format!("work_item `{id_or_key}`")))?;
        let previous = item.status.to_string();
        item.transition_status_with_rationale(next_status, rationale, timestamp)?;

        tx.execute(
            "UPDATE work_items SET status = ?1, updated_at = ?2, closed_at = ?3 WHERE id = ?4",
            params![
                item.status.as_str(),
                format_rfc3339_utc(item.updated_at),
                item.closed_at.map(format_rfc3339_utc),
                item.id
            ],
        )?;
        let event = AuditEvent::new(
            next_audit_event_id(&tx, "wi-upd", timestamp)?,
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

    /// Full-text search across work item keys, titles, and descriptions via safe FTS5 queries.
    pub fn search_work_items(&self, query: &str) -> StoreResult<Vec<WorkItem>> {
        let Some(escaped) = escape_fts5_query(query) else {
            return Ok(Vec::new());
        };
        let mut stmt = self.conn.prepare(
            "SELECT w.id, w.key, w.kind, w.title, w.description, w.status, w.priority,
                    w.parent_id, w.milestone_id, w.phase_id, w.assignee, w.labels_json,
                    w.created_at, w.updated_at, w.closed_at
             FROM work_items w
             JOIN work_items_fts f ON w.rowid = f.rowid
             WHERE work_items_fts MATCH ?1
             ORDER BY bm25(work_items_fts), w.key ASC",
        )?;
        let rows = stmt.query_map([escaped], map_work_item)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Return `open` work items whose blocking predecessors are all closed.
    pub fn ready_work_items(&self) -> StoreResult<Vec<WorkItem>> {
        let items = self.list_work_items(None, None)?;
        let deps = self.list_dependencies()?;
        Ok(ready_work_items(&items, &deps)
            .into_iter()
            .cloned()
            .collect())
    }

    /// Return explicitly blocked items or open items with unclosed blocking predecessors.
    pub fn blocked_work_items(&self) -> StoreResult<Vec<WorkItem>> {
        let items = self.list_work_items(None, None)?;
        let deps = self.list_dependencies()?;
        Ok(blocked_work_items(&items, &deps)
            .into_iter()
            .cloned()
            .collect())
    }

    /// Insert a work-item dependency edge after validating strict DAG acyclicity inside the transaction.
    pub fn add_dependency(
        &mut self,
        dep: &WorkItemDependency,
        actor: &str,
    ) -> StoreResult<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if query_work_item_optional(&tx, &dep.blocker_id)?.is_none() {
            return Err(StoreError::NotFound(format!(
                "work_item `{}`",
                dep.blocker_id
            )));
        }
        if query_work_item_optional(&tx, &dep.blocked_id)?.is_none() {
            return Err(StoreError::NotFound(format!(
                "work_item `{}`",
                dep.blocked_id
            )));
        }
        let existing = load_dependencies_in_tx(&tx)?;
        validate_dependency_dag(&existing, Some(dep))?;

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
        let event = AuditEvent::new(
            next_audit_event_id(&tx, "dep-add", dep.created_at)?,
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

    /// Remove a work-item dependency edge inside a single transaction.
    pub fn remove_dependency(
        &mut self,
        blocker_id: &str,
        blocked_id: &str,
        kind: DependencyKind,
        actor: &str,
        timestamp: i64,
    ) -> StoreResult<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let deleted = tx.execute(
            "DELETE FROM work_item_dependencies
             WHERE blocker_id = ?1 AND blocked_id = ?2 AND kind = ?3",
            params![blocker_id, blocked_id, kind.as_str()],
        )?;
        if deleted == 0 {
            return Err(StoreError::NotFound(format!(
                "dependency `{blocker_id}` -> `{blocked_id}` ({kind})"
            )));
        }
        let event = AuditEvent::new(
            next_audit_event_id(&tx, "dep-rm", timestamp)?,
            timestamp,
            actor,
            "work_item_dependency.remove",
            "work_item_dependency",
            format!("{blocker_id}:{blocked_id}"),
            Some(kind.to_string()),
            None,
            None,
            serde_json::json!({
                "blocker_id": blocker_id,
                "blocked_id": blocked_id,
                "kind": kind.as_str(),
            })
            .to_string(),
        );
        insert_audit_event(&tx, &event)?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_dependencies(&self) -> StoreResult<Vec<WorkItemDependency>> {
        query_dependencies(&self.conn)
    }

    pub fn create_milestone(&mut self, milestone: &Milestone, actor: &str) -> StoreResult<()> {
        milestone.validate()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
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
                milestone.due_at.map(format_rfc3339_utc),
                format_rfc3339_utc(milestone.created_at),
                format_rfc3339_utc(milestone.updated_at)
            ],
        )?;
        let event = AuditEvent::new(
            next_audit_event_id(&tx, "ms-create", milestone.created_at)?,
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

    pub fn get_milestone(&self, id_or_key: &str) -> StoreResult<Milestone> {
        query_milestone_optional(&self.conn, id_or_key)?
            .ok_or_else(|| StoreError::NotFound(format!("milestone `{id_or_key}`")))
    }

    pub fn list_milestones(&self) -> StoreResult<Vec<Milestone>> {
        query_milestones(&self.conn)
    }

    pub fn update_milestone_status(
        &mut self,
        id_or_key: &str,
        next_status: MilestoneStatus,
        actor: &str,
        rationale: Option<&str>,
        timestamp: i64,
    ) -> StoreResult<Milestone> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut ms = query_milestone_optional(&tx, id_or_key)?
            .ok_or_else(|| StoreError::NotFound(format!("milestone `{id_or_key}`")))?;
        let prev = ms.status.to_string();
        let items = query_work_items(&tx, None, None)?;
        let deliverables = query_deliverables(&tx, None)?;
        let progress = compute_milestone_progress(&ms.id, &items, &deliverables);
        ms.transition_status(next_status, Some(&progress), timestamp)?;

        tx.execute(
            "UPDATE milestones SET status = ?1, updated_at = ?2 WHERE id = ?3",
            params![ms.status.as_str(), format_rfc3339_utc(ms.updated_at), ms.id],
        )?;
        let event = AuditEvent::new(
            next_audit_event_id(&tx, "ms-upd", timestamp)?,
            timestamp,
            actor,
            "milestone.status_change",
            "milestone",
            &ms.id,
            Some(prev),
            Some(ms.status.to_string()),
            rationale.map(str::to_string),
            serde_json::json!({ "key": ms.key }).to_string(),
        );
        insert_audit_event(&tx, &event)?;
        tx.commit()?;
        Ok(ms)
    }

    pub fn milestone_progress(&self, milestone_id_or_key: &str) -> StoreResult<MilestoneProgress> {
        let ms = self.get_milestone(milestone_id_or_key)?;
        let items = self.list_work_items(None, None)?;
        let deliverables = self.list_deliverables(None)?;
        Ok(compute_milestone_progress(&ms.id, &items, &deliverables))
    }

    pub fn create_deliverable(&mut self, deliv: &Deliverable, actor: &str) -> StoreResult<()> {
        deliv.validate()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(ref mid) = deliv.milestone_id {
            if query_milestone_optional(&tx, mid)?.is_none() {
                return Err(StoreError::NotFound(format!("milestone `{mid}`")));
            }
        }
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
        let event = AuditEvent::new(
            next_audit_event_id(&tx, "deliv-create", deliv.created_at)?,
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

    pub fn get_deliverable(&self, id_or_key: &str) -> StoreResult<Deliverable> {
        query_deliverable_optional(&self.conn, id_or_key)?
            .ok_or_else(|| StoreError::NotFound(format!("deliverable `{id_or_key}`")))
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
        self.update_deliverable_status_checked(
            id_or_key,
            next_status,
            evidence_uri,
            evidence_sha256,
            actor,
            rationale,
            false,
            timestamp,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_deliverable_status_checked(
        &mut self,
        id_or_key: &str,
        next_status: DeliverableStatus,
        evidence_uri: Option<String>,
        evidence_sha256: Option<String>,
        actor: &str,
        rationale: Option<&str>,
        require_evidence: bool,
        timestamp: i64,
    ) -> StoreResult<Deliverable> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut deliv = query_deliverable_optional(&tx, id_or_key)?
            .ok_or_else(|| StoreError::NotFound(format!("deliverable `{id_or_key}`")))?;
        let prev = deliv.status.to_string();
        deliv.transition_status_checked(
            next_status,
            evidence_uri,
            evidence_sha256,
            rationale,
            require_evidence,
            timestamp,
        )?;

        tx.execute(
            "UPDATE deliverables
             SET status = ?1, evidence_uri = ?2, evidence_sha256 = ?3, updated_at = ?4
             WHERE id = ?5",
            params![
                deliv.status.as_str(),
                deliv.evidence_uri.as_deref().unwrap_or(""),
                deliv.evidence_sha256.as_deref().unwrap_or(""),
                format_rfc3339_utc(deliv.updated_at),
                deliv.id
            ],
        )?;
        let event = AuditEvent::new(
            next_audit_event_id(&tx, "deliv-upd", timestamp)?,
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
        query_deliverables(&self.conn, phase_id)
    }

    pub fn record_workflow_execution(
        &mut self,
        exec: &WorkflowExecution,
        actor: &str,
    ) -> StoreResult<()> {
        exec.validate()?;
        let argv_json = serde_json::to_string(&exec.command_argv)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing_status: Option<String> = tx
            .query_row(
                "SELECT status FROM workflow_executions WHERE id = ?1",
                [&exec.id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(prev) = existing_status {
            let parsed = ExecutionStatus::parse(&prev)?;
            if parsed.is_terminal() {
                return Err(StoreError::Domain(DomainError::InvalidStateTransition {
                    entity: format!("workflow_execution:{}", exec.id),
                    from: prev,
                    to: exec.status.to_string(),
                }));
            }
        }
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
                format_rfc3339_utc(exec.started_at),
                exec.finished_at.map(format_rfc3339_utc)
            ],
        )?;
        let ts = exec.finished_at.unwrap_or(exec.started_at);
        let event = AuditEvent::new(
            next_audit_event_id(&tx, "wf", ts)?,
            ts,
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
        query_workflow_executions(&self.conn)
    }

    pub fn record_approval(&mut self, approval: &Approval) -> StoreResult<()> {
        approval.validate()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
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
                format_rfc3339_utc(approval.created_at),
                approval.decided_at.map(format_rfc3339_utc)
            ],
        )?;
        let ts = approval.decided_at.unwrap_or(approval.created_at);
        let event = AuditEvent::new(
            next_audit_event_id(&tx, "app", ts)?,
            ts,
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

    pub fn get_approval(&self, id: &str) -> StoreResult<Approval> {
        query_approval_optional(&self.conn, id)?
            .ok_or_else(|| StoreError::NotFound(format!("approval `{id}`")))
    }

    /// Transition an existing approval (`Pending -> Approved|Rejected` or `Approved -> Revoked`).
    pub fn decide_approval(
        &mut self,
        id: &str,
        decision: ApprovalDecision,
        actor: &str,
        rationale: &str,
        timestamp: i64,
    ) -> StoreResult<Approval> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut approval = query_approval_optional(&tx, id)?
            .ok_or_else(|| StoreError::NotFound(format!("approval `{id}`")))?;
        let prev = approval.decision.to_string();
        approval.decide(decision, actor.to_string(), rationale.to_string(), timestamp)?;

        tx.execute(
            "UPDATE approvals
             SET decision = ?1, actor = ?2, rationale = ?3, decided_at = ?4
             WHERE id = ?5",
            params![
                approval.decision.as_str(),
                approval.actor,
                approval.rationale,
                approval.decided_at.map(format_rfc3339_utc),
                approval.id
            ],
        )?;
        let event = AuditEvent::new(
            next_audit_event_id(&tx, "app-dec", timestamp)?,
            timestamp,
            actor,
            "approval.decide",
            approval.target_type.as_str(),
            &approval.target_id,
            Some(prev),
            Some(approval.decision.to_string()),
            Some(approval.rationale.clone()),
            serde_json::json!({ "approval_id": approval.id }).to_string(),
        );
        insert_audit_event(&tx, &event)?;
        tx.commit()?;
        Ok(approval)
    }

    pub fn list_approvals(&self) -> StoreResult<Vec<Approval>> {
        query_approvals(&self.conn)
    }

    pub fn list_audit_events(&self, limit: Option<usize>) -> StoreResult<Vec<AuditEvent>> {
        query_audit_events(&self.conn, limit)
    }

    /// Run SQLite `PRAGMA integrity_check` and `PRAGMA foreign_key_check`.
    pub fn integrity_check(&self) -> StoreResult<IntegrityReport> {
        run_integrity_check(&self.conn)
    }

    /// Compute the default XDG state backup destination `<slug>-<UTC>.db`.
    pub fn default_backup_path(&self, timestamp: i64) -> StoreResult<PathBuf> {
        let slug = match self.project_state() {
            Ok(state) => state.slug,
            Err(_) => "project".to_string(),
        };
        Ok(GlobalRegistry::default_backups_dir()
            .join(format!("{slug}-{}.db", format_compact_utc(timestamp))))
    }

    /// Perform an online SQLite backup to `dest`, enforce `0600` mode, and verify integrity.
    pub fn backup_to(&self, dest: impl AsRef<Path>) -> StoreResult<BackupReceipt> {
        let dest = dest.as_ref().to_path_buf();
        verify_no_symlink(&dest)?;
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                ensure_private_dir(parent)?;
            }
        }
        let mut dst_conn = Connection::open(&dest)?;
        let backup = rusqlite::backup::Backup::new(&self.conn, &mut dst_conn)?;
        backup.run_to_completion(64, std::time::Duration::from_millis(5), None)?;
        drop(backup);
        configure_connection(&dst_conn, false)?;
        let integrity = run_integrity_check(&dst_conn)?;
        drop(dst_conn);
        if !integrity.integrity_ok || integrity.foreign_key_violations > 0 {
            let _ = fs::remove_file(&dest);
            return Err(StoreError::Integrity(format!(
                "backup verification failed: {:?}",
                integrity
            )));
        }
        set_file_mode_0600(&dest)?;
        let bytes = fs::metadata(&dest)?.len();
        Ok(BackupReceipt {
            destination: dest,
            bytes,
            integrity,
        })
    }

    /// Restore a verified SQLite backup file atomically over this store's database file.
    pub fn restore_from_backup(&mut self, backup_path: impl AsRef<Path>) -> StoreResult<IntegrityReport> {
        let backup_path = backup_path.as_ref();
        let report = Self::verify_backup_file(backup_path)?;
        if !report.integrity_ok || report.foreign_key_violations > 0 {
            return Err(StoreError::Integrity(format!(
                "cannot restore corrupted backup `{}`",
                backup_path.display()
            )));
        }
        let Some(db_path) = self.path.clone() else {
            return Err(StoreError::Invalid(
                "cannot restore backup onto an in-memory store".to_string(),
            ));
        };
        let bytes = fs::read(backup_path)?;
        let staging = db_path.with_extension("db.restore.tmp");
        verify_no_symlink(&staging)?;
        fs::write(&staging, bytes)?;
        set_file_mode_0600(&staging)?;

        // Replace live connection safely by closing first, swapping file, and reopening.
        let dummy = Connection::open_in_memory()?;
        let old_conn = std::mem::replace(&mut self.conn, dummy);
        drop(old_conn);

        for suffix in ["-wal", "-shm"] {
            let sidecar = PathBuf::from(format!("{}{}", db_path.display(), suffix));
            if sidecar.exists() {
                let _ = fs::remove_file(sidecar);
            }
        }
        fs::rename(&staging, &db_path)?;
        set_file_mode_0600(&db_path)?;

        let reopened = Connection::open(&db_path)?;
        configure_connection(&reopened, true)?;
        self.conn = reopened;
        self.integrity_check()
    }
}

/// Escape user FTS5 search text into quoted literal tokens to avoid syntax errors.
pub fn escape_fts5_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split(|c: char| c.is_whitespace() || c == '\0' || c.is_control())
        .filter(|tok| tok.chars().any(|c| c.is_alphanumeric() || c == '_'))
        .map(|tok| {
            let escaped = tok.replace('"', "\"\"");
            format!("\"{escaped}\"")
        })
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" "))
    }
}

pub(crate) fn run_integrity_check(conn: &Connection) -> StoreResult<IntegrityReport> {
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

pub(crate) fn next_audit_seq(conn: &Connection) -> StoreResult<i64> {
    let seq: i64 = conn.query_row(
        "SELECT COALESCE(MAX(seq), 0) + 1 FROM audit_events",
        [],
        |row| row.get(0),
    )?;
    Ok(seq)
}

pub(crate) fn next_audit_event_id(
    conn: &Connection,
    tag: &str,
    timestamp: i64,
) -> StoreResult<String> {
    let seq = next_audit_seq(conn)?;
    Ok(format!("evt-{tag}-{timestamp}-{seq}"))
}

pub(crate) fn insert_audit_event(tx: &Transaction<'_>, event: &AuditEvent) -> StoreResult<()> {
    tx.execute(
        "INSERT INTO audit_events (
            id, occurred_at, actor, action, entity_type, entity_id,
            from_state, to_state, rationale, payload_json
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            event.id,
            format_rfc3339_utc(event.occurred_at),
            event.actor,
            event.action,
            event.entity_type,
            event.entity_id,
            event.from_state,
            event.to_state,
            event.rationale.as_deref().unwrap_or(""),
            event.payload_json
        ],
    )?;
    Ok(())
}

pub(crate) fn insert_lifecycle_history(
    tx: &Transaction<'_>,
    entry: &LifecycleHistoryEntry,
) -> StoreResult<()> {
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
            format_rfc3339_utc(entry.created_at)
        ],
    )?;
    Ok(())
}

pub(crate) fn query_project_state(conn: &Connection) -> StoreResult<LifecycleState> {
    conn.query_row(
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
                created_at: read_timestamp(row, 7)?,
                updated_at: read_timestamp(row, 8)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| StoreError::NotFound("project_state".to_string()))
}

pub(crate) fn query_lifecycle_history(conn: &Connection) -> StoreResult<Vec<LifecycleHistoryEntry>> {
    let mut stmt = conn.prepare(
        "SELECT id, transition_id, kind, from_phase, to_phase, template_id,
                template_version, actor, rationale, approval_id, created_at
         FROM lifecycle_history ORDER BY created_at ASC, id ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        let kind_str: String = row.get(2)?;
        let kind = TransitionKind::parse(&kind_str).map_err(domain_to_sql_err)?;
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
            created_at: read_timestamp(row, 10)?,
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

fn query_work_item_optional(conn: &Connection, id_or_key: &str) -> StoreResult<Option<WorkItem>> {
    conn.query_row(
        "SELECT id, key, kind, title, description, status, priority, parent_id,
                milestone_id, phase_id, assignee, labels_json, created_at, updated_at, closed_at
         FROM work_items WHERE id = ?1 OR key = ?1",
        [id_or_key],
        map_work_item,
    )
    .optional()
    .map_err(Into::into)
}

pub(crate) fn query_work_items(
    conn: &Connection,
    kind_filter: Option<WorkItemKind>,
    status_filter: Option<WorkItemStatus>,
) -> StoreResult<Vec<WorkItem>> {
    let mut stmt = conn.prepare(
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

fn load_dependencies_in_tx(tx: &Transaction<'_>) -> StoreResult<Vec<WorkItemDependency>> {
    query_dependencies(tx)
}

pub(crate) fn query_dependencies(conn: &Connection) -> StoreResult<Vec<WorkItemDependency>> {
    let mut stmt = conn.prepare(
        "SELECT blocker_id, blocked_id, kind, created_at
         FROM work_item_dependencies
         ORDER BY created_at ASC, blocker_id ASC, blocked_id ASC",
    )?;
    let rows = stmt.query_map([], map_dependency)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

fn query_milestone_optional(conn: &Connection, id_or_key: &str) -> StoreResult<Option<Milestone>> {
    conn.query_row(
        "SELECT id, key, title, description, phase_id, status, due_at, created_at, updated_at
         FROM milestones WHERE id = ?1 OR key = ?1",
        [id_or_key],
        map_milestone,
    )
    .optional()
    .map_err(Into::into)
}

pub(crate) fn query_milestones(conn: &Connection) -> StoreResult<Vec<Milestone>> {
    let mut stmt = conn.prepare(
        "SELECT id, key, title, description, phase_id, status, due_at, created_at, updated_at
         FROM milestones ORDER BY created_at ASC, key ASC",
    )?;
    let rows = stmt.query_map([], map_milestone)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

fn query_deliverable_optional(
    conn: &Connection,
    id_or_key: &str,
) -> StoreResult<Option<Deliverable>> {
    conn.query_row(
        "SELECT id, key, title, description, milestone_id, phase_id, status,
                evidence_uri, evidence_sha256, created_at, updated_at
         FROM deliverables WHERE id = ?1 OR key = ?1",
        [id_or_key],
        map_deliverable,
    )
    .optional()
    .map_err(Into::into)
}

pub(crate) fn query_deliverables(
    conn: &Connection,
    phase_id: Option<&str>,
) -> StoreResult<Vec<Deliverable>> {
    let mut stmt = conn.prepare(
        "SELECT id, key, title, description, milestone_id, phase_id, status,
                evidence_uri, evidence_sha256, created_at, updated_at
         FROM deliverables
         WHERE (?1 IS NULL OR phase_id = ?1)
         ORDER BY created_at ASC, key ASC",
    )?;
    let rows = stmt.query_map([phase_id], map_deliverable)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

pub(crate) fn query_workflow_executions(conn: &Connection) -> StoreResult<Vec<WorkflowExecution>> {
    let mut stmt = conn.prepare(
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
            rusqlite::Error::FromSqlConversionFailure(3, rusqlite::types::Type::Text, Box::new(e))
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
            started_at: read_timestamp(row, 11)?,
            finished_at: read_opt_timestamp(row, 12)?,
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

fn query_approval_optional(conn: &Connection, id: &str) -> StoreResult<Option<Approval>> {
    conn.query_row(
        "SELECT id, target_type, target_id, decision, actor, rationale, created_at, decided_at
         FROM approvals WHERE id = ?1",
        [id],
        map_approval,
    )
    .optional()
    .map_err(Into::into)
}

pub(crate) fn query_approvals(conn: &Connection) -> StoreResult<Vec<Approval>> {
    let mut stmt = conn.prepare(
        "SELECT id, target_type, target_id, decision, actor, rationale, created_at, decided_at
         FROM approvals ORDER BY created_at ASC, id ASC",
    )?;
    let rows = stmt.query_map([], map_approval)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

pub(crate) fn query_audit_events(
    conn: &Connection,
    limit: Option<usize>,
) -> StoreResult<Vec<AuditEvent>> {
    let sql = if limit.is_some() {
        "SELECT seq, id, occurred_at, actor, action, entity_type, entity_id,
                from_state, to_state, rationale, payload_json
         FROM audit_events ORDER BY seq DESC LIMIT ?1"
    } else {
        "SELECT seq, id, occurred_at, actor, action, entity_type, entity_id,
                from_state, to_state, rationale, payload_json
         FROM audit_events ORDER BY seq ASC"
    };
    let mut stmt = conn.prepare(sql)?;
    let mut map_row = |row: &Row<'_>| {
        let raw_rationale: Option<String> = row.get(9)?;
        let rationale = raw_rationale.filter(|s| !s.is_empty());
        Ok(AuditEvent {
            seq: row.get(0)?,
            id: row.get(1)?,
            occurred_at: read_timestamp(row, 2)?,
            actor: row.get(3)?,
            action: row.get(4)?,
            entity_type: row.get(5)?,
            entity_id: row.get(6)?,
            from_state: row.get(7)?,
            to_state: row.get(8)?,
            rationale,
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

fn map_dependency(row: &Row<'_>) -> rusqlite::Result<WorkItemDependency> {
    let kind_str: String = row.get(2)?;
    let kind = DependencyKind::parse(&kind_str).map_err(domain_to_sql_err)?;
    Ok(WorkItemDependency {
        blocker_id: row.get(0)?,
        blocked_id: row.get(1)?,
        kind,
        created_at: read_timestamp(row, 3)?,
    })
}

fn map_milestone(row: &Row<'_>) -> rusqlite::Result<Milestone> {
    let status_str: String = row.get(5)?;
    let status = MilestoneStatus::parse(&status_str).map_err(domain_to_sql_err)?;
    Ok(Milestone {
        id: row.get(0)?,
        key: row.get(1)?,
        title: row.get(2)?,
        description: row.get(3)?,
        phase_id: row.get(4)?,
        status,
        due_at: read_opt_timestamp(row, 6)?,
        created_at: read_timestamp(row, 7)?,
        updated_at: read_timestamp(row, 8)?,
    })
}

fn map_deliverable(row: &Row<'_>) -> rusqlite::Result<Deliverable> {
    let status_str: String = row.get(6)?;
    let status = DeliverableStatus::parse(&status_str).map_err(domain_to_sql_err)?;
    let uri: Option<String> = row.get(7)?;
    let sha: Option<String> = row.get(8)?;
    Ok(Deliverable {
        id: row.get(0)?,
        key: row.get(1)?,
        title: row.get(2)?,
        description: row.get(3)?,
        milestone_id: row.get(4)?,
        phase_id: row.get(5)?,
        status,
        evidence_uri: uri.filter(|s| !s.is_empty()),
        evidence_sha256: sha.filter(|s| !s.is_empty()),
        created_at: read_timestamp(row, 9)?,
        updated_at: read_timestamp(row, 10)?,
    })
}

fn map_approval(row: &Row<'_>) -> rusqlite::Result<Approval> {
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
        created_at: read_timestamp(row, 6)?,
        decided_at: read_opt_timestamp(row, 7)?,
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
        created_at: read_timestamp(row, 12)?,
        updated_at: read_timestamp(row, 13)?,
        closed_at: read_opt_timestamp(row, 14)?,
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
