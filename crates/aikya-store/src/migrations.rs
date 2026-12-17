use rusqlite::Connection;

use crate::error::StoreResult;

pub const SCHEMA_VERSION: i64 = 1;

/// SQLite DDL v1 covering all five state machines, FTS5 search, and append-only audit triggers.
pub const V1_SCHEMA_DDL: &str = r#"
CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY,
    applied_at INTEGER NOT NULL,
    description TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS project_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    project_id TEXT NOT NULL,
    slug TEXT NOT NULL,
    name TEXT NOT NULL,
    root_path TEXT NOT NULL,
    template_id TEXT NOT NULL,
    template_version INTEGER NOT NULL,
    current_phase TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS lifecycle_history (
    id TEXT PRIMARY KEY,
    transition_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('forward', 'backward', 'reopen')),
    from_phase TEXT NOT NULL,
    to_phase TEXT NOT NULL,
    template_id TEXT NOT NULL,
    template_version INTEGER NOT NULL,
    actor TEXT NOT NULL,
    rationale TEXT NOT NULL,
    approval_id TEXT,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS milestones (
    id TEXT PRIMARY KEY,
    key TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    phase_id TEXT,
    status TEXT NOT NULL CHECK (status IN ('planned', 'active', 'completed', 'cancelled')),
    due_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS work_items (
    id TEXT PRIMARY KEY,
    key TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL CHECK (kind IN ('requirement', 'epic', 'issue', 'task', 'defect')),
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('open', 'in_progress', 'blocked', 'in_review', 'done', 'cancelled')),
    priority TEXT NOT NULL CHECK (priority IN ('p0', 'p1', 'p2', 'p3')),
    parent_id TEXT REFERENCES work_items(id) ON DELETE SET NULL,
    milestone_id TEXT REFERENCES milestones(id) ON DELETE SET NULL,
    phase_id TEXT,
    assignee TEXT,
    labels_json TEXT NOT NULL DEFAULT '[]',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    closed_at INTEGER
);

CREATE TABLE IF NOT EXISTS work_item_dependencies (
    blocker_id TEXT NOT NULL REFERENCES work_items(id) ON DELETE CASCADE,
    blocked_id TEXT NOT NULL REFERENCES work_items(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('blocks', 'relates')),
    created_at INTEGER NOT NULL,
    PRIMARY KEY (blocker_id, blocked_id, kind),
    CHECK (blocker_id <> blocked_id)
);

CREATE TABLE IF NOT EXISTS deliverables (
    id TEXT PRIMARY KEY,
    key TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    milestone_id TEXT REFERENCES milestones(id) ON DELETE SET NULL,
    phase_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'in_progress', 'submitted', 'accepted', 'rejected')),
    evidence_uri TEXT,
    evidence_sha256 TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS workflow_executions (
    id TEXT PRIMARY KEY,
    workflow_kind TEXT NOT NULL CHECK (workflow_kind IN ('build', 'test', 'lint', 'format', 'check', 'doc', 'run', 'custom')),
    toolchain TEXT NOT NULL,
    command_argv_json TEXT NOT NULL,
    cwd TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('running', 'succeeded', 'failed', 'timed_out', 'cancelled')),
    exit_code INTEGER,
    duration_ms INTEGER,
    phase_id TEXT,
    work_item_id TEXT REFERENCES work_items(id) ON DELETE SET NULL,
    output_excerpt TEXT NOT NULL DEFAULT '',
    started_at INTEGER NOT NULL,
    finished_at INTEGER
);

CREATE TABLE IF NOT EXISTS approvals (
    id TEXT PRIMARY KEY,
    target_type TEXT NOT NULL CHECK (target_type IN ('lifecycle_transition', 'deliverable', 'milestone', 'work_item', 'trust_policy')),
    target_id TEXT NOT NULL,
    decision TEXT NOT NULL CHECK (decision IN ('pending', 'approved', 'rejected', 'revoked')),
    actor TEXT NOT NULL,
    rationale TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    decided_at INTEGER
);

CREATE TABLE IF NOT EXISTS audit_events (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    occurred_at INTEGER NOT NULL,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    from_state TEXT,
    to_state TEXT,
    rationale TEXT,
    payload_json TEXT NOT NULL DEFAULT '{}'
);

CREATE TRIGGER IF NOT EXISTS audit_events_no_update
BEFORE UPDATE ON audit_events
BEGIN
    SELECT RAISE(ABORT, 'audit_events is append-only');
END;

CREATE TRIGGER IF NOT EXISTS audit_events_no_delete
BEFORE DELETE ON audit_events
BEGIN
    SELECT RAISE(ABORT, 'audit_events is append-only');
END;

CREATE VIRTUAL TABLE IF NOT EXISTS work_items_fts USING fts5(
    key,
    title,
    description,
    content='work_items',
    content_rowid='rowid'
);

CREATE TRIGGER IF NOT EXISTS work_items_ai AFTER INSERT ON work_items BEGIN
    INSERT INTO work_items_fts(rowid, key, title, description)
    VALUES (new.rowid, new.key, new.title, new.description);
END;

CREATE TRIGGER IF NOT EXISTS work_items_ad AFTER DELETE ON work_items BEGIN
    INSERT INTO work_items_fts(work_items_fts, rowid, key, title, description)
    VALUES ('delete', old.rowid, old.key, old.title, old.description);
END;

CREATE TRIGGER IF NOT EXISTS work_items_au AFTER UPDATE ON work_items BEGIN
    INSERT INTO work_items_fts(work_items_fts, rowid, key, title, description)
    VALUES ('delete', old.rowid, old.key, old.title, old.description);
    INSERT INTO work_items_fts(rowid, key, title, description)
    VALUES (new.rowid, new.key, new.title, new.description);
END;

CREATE INDEX IF NOT EXISTS idx_work_items_kind_status ON work_items(kind, status);
CREATE INDEX IF NOT EXISTS idx_work_items_phase ON work_items(phase_id);
CREATE INDEX IF NOT EXISTS idx_work_items_milestone ON work_items(milestone_id);
CREATE INDEX IF NOT EXISTS idx_deliverables_phase ON deliverables(phase_id);
CREATE INDEX IF NOT EXISTS idx_approvals_target ON approvals(target_type, target_id);
CREATE INDEX IF NOT EXISTS idx_audit_events_entity ON audit_events(entity_type, entity_id);
"#;

pub const GLOBAL_REGISTRY_DDL: &str = r#"
CREATE TABLE IF NOT EXISTS registered_projects (
    project_id TEXT PRIMARY KEY,
    slug TEXT NOT NULL,
    name TEXT NOT NULL,
    root_path TEXT NOT NULL UNIQUE,
    manifest_path TEXT NOT NULL,
    db_path TEXT NOT NULL,
    template_id TEXT NOT NULL,
    template_version INTEGER NOT NULL,
    current_phase TEXT NOT NULL,
    last_opened_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
"#;

/// Configure connection PRAGMAs required by AIKYA persistence architecture.
pub fn configure_connection(conn: &Connection, file_backed: bool) -> StoreResult<()> {
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;")?;
    if file_backed {
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
    }
    Ok(())
}

/// Apply v1 schema migration atomically inside a single transaction.
pub fn apply_v1_migrations(conn: &mut Connection, now: i64) -> StoreResult<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(V1_SCHEMA_DDL)?;
    let existing: i64 = tx.query_row(
        "SELECT COUNT(*) FROM schema_migrations WHERE version = ?1",
        [SCHEMA_VERSION],
        |row| row.get(0),
    )?;
    if existing == 0 {
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at, description) VALUES (?1, ?2, ?3)",
            rusqlite::params![
                SCHEMA_VERSION,
                now,
                "Initial v1 schema across five state machines, FTS5, and append-only audit log"
            ],
        )?;
    }
    tx.commit()?;
    Ok(())
}
