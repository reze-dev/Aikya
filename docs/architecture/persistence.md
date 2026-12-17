# Persistence Specification

This document defines local project storage, SQLite schema v1, cross-project indexing, export, backup, and Markdown rendering in `aikya-store`.

## Two-File Project Footprint

AIKYA keeps project metadata concise and non-intrusive by default. Only two files belong at the project root.

| File | Git Status | Owner | Role |
|---|---|---|---|
| `.aikya.toml` | Committed | Project author | Declares project identity, pinned template, and workspace defaults |
| `.aikya.db` | Gitignored | `aikya-store` | Stores mutable lifecycle, work-item, execution, and audit records |

Zero-clutter default: `aikya init` creates `.aikya.toml` and `.aikya.db` only. AIKYA never writes `.md`, `.jsonl`, or `.aikya-db` exports automatically during normal commands.

### Gitignore Hygiene

Ensure every project `.gitignore` ignores `.aikya.db`, `.aikya.db-wal`, and `.aikya.db-shm`. Do not ignore `.aikya.toml` or `.aikya-export.jsonl` if the team shares JSONL snapshots.

## SQLite Connection Configuration

`ProjectStore` opens `.aikya.db` synchronously via `rusqlite::Connection`. Apply these mandatory connection pragmas immediately on open before any query runs.

```sql
PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA busy_timeout = 5000;
```

- `foreign_keys = ON` prevents orphaned work items, deliverables, dependencies, or approvals.
- `journal_mode = WAL` supports safe concurrent reads from `dashboard` and Tmux popups alongside synchronous CLI writes.
- `busy_timeout = 5000` avoids spurious SQLite lock errors across concurrent tool invocations.
- Reject symlinked `.aikya.db` targets and symlinked parent components via `lstat` before opening SQLite.

## Normalized DDL v1 Schema

`ProjectStore::migrate_v1` applies schema version `1` inside one transaction if `schema_migrations` lacks version `1`.

```sql
CREATE TABLE IF NOT EXISTS schema_migrations (
    version     INTEGER PRIMARY KEY,
    applied_at  TEXT NOT NULL,
    description TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS project_state (
    id               INTEGER PRIMARY KEY CHECK (id = 1),
    project_id       TEXT NOT NULL,
    slug             TEXT NOT NULL,
    name             TEXT NOT NULL,
    root_path        TEXT NOT NULL,
    template_id      TEXT NOT NULL,
    template_version INTEGER NOT NULL,
    current_phase    TEXT NOT NULL,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS approvals (
    id          TEXT PRIMARY KEY,
    target_type TEXT NOT NULL CHECK (target_type IN (
        'lifecycle_transition', 'deliverable', 'milestone', 'work_item', 'trust_policy'
    )),
    target_id   TEXT NOT NULL,
    decision    TEXT NOT NULL CHECK (decision IN ('pending', 'approved', 'rejected', 'revoked')),
    actor       TEXT NOT NULL,
    rationale   TEXT NOT NULL DEFAULT '',
    created_at  TEXT NOT NULL,
    decided_at  TEXT
);

CREATE TABLE IF NOT EXISTS lifecycle_history (
    id               TEXT PRIMARY KEY,
    transition_id    TEXT NOT NULL,
    kind             TEXT NOT NULL CHECK (kind IN ('forward', 'backward', 'reopen', 'migration', 'init')),
    from_phase       TEXT,
    to_phase         TEXT NOT NULL,
    template_id      TEXT NOT NULL,
    template_version INTEGER NOT NULL,
    actor            TEXT NOT NULL,
    rationale        TEXT NOT NULL DEFAULT '',
    approval_id      TEXT REFERENCES approvals(id),
    created_at       TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS milestones (
    id          TEXT PRIMARY KEY,
    key         TEXT NOT NULL UNIQUE,
    title       TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    phase_id    TEXT,
    status      TEXT NOT NULL CHECK (status IN ('planned', 'active', 'completed', 'cancelled')),
    due_at      TEXT,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS work_items (
    id           TEXT PRIMARY KEY,
    key          TEXT NOT NULL UNIQUE,
    kind         TEXT NOT NULL CHECK (kind IN ('requirement', 'epic', 'issue', 'task', 'defect')),
    title        TEXT NOT NULL,
    description  TEXT NOT NULL DEFAULT '',
    status       TEXT NOT NULL CHECK (status IN ('open', 'in_progress', 'blocked', 'in_review', 'done', 'cancelled')),
    priority     TEXT NOT NULL DEFAULT 'p2' CHECK (priority IN ('p0', 'p1', 'p2', 'p3')),
    parent_id    TEXT REFERENCES work_items(id) ON DELETE SET NULL,
    milestone_id TEXT REFERENCES milestones(id) ON DELETE SET NULL,
    phase_id     TEXT,
    assignee     TEXT,
    labels_json  TEXT NOT NULL DEFAULT '[]',
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    closed_at    TEXT
);

CREATE TABLE IF NOT EXISTS work_item_dependencies (
    blocker_id TEXT NOT NULL REFERENCES work_items(id) ON DELETE CASCADE,
    blocked_id TEXT NOT NULL REFERENCES work_items(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL DEFAULT 'blocks' CHECK (kind IN ('blocks', 'relates')),
    created_at TEXT NOT NULL,
    PRIMARY KEY (blocker_id, blocked_id, kind),
    CHECK (blocker_id <> blocked_id)
);

CREATE TABLE IF NOT EXISTS deliverables (
    id              TEXT PRIMARY KEY,
    key             TEXT NOT NULL UNIQUE,
    title           TEXT NOT NULL,
    description     TEXT NOT NULL DEFAULT '',
    milestone_id    TEXT REFERENCES milestones(id) ON DELETE SET NULL,
    phase_id        TEXT NOT NULL,
    status          TEXT NOT NULL CHECK (status IN ('pending', 'in_progress', 'submitted', 'accepted', 'rejected')),
    evidence_uri    TEXT NOT NULL DEFAULT '',
    evidence_sha256 TEXT NOT NULL DEFAULT '',
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS workflow_executions (
    id                TEXT PRIMARY KEY,
    workflow_kind     TEXT NOT NULL CHECK (workflow_kind IN ('build', 'test', 'lint', 'format', 'check', 'doc', 'run', 'custom')),
    toolchain         TEXT NOT NULL,
    command_argv_json TEXT NOT NULL,
    cwd               TEXT NOT NULL,
    status            TEXT NOT NULL CHECK (status IN ('running', 'succeeded', 'failed', 'timed_out', 'cancelled')),
    exit_code         INTEGER,
    duration_ms       INTEGER,
    phase_id          TEXT,
    work_item_id      TEXT REFERENCES work_items(id) ON DELETE SET NULL,
    output_excerpt    TEXT NOT NULL DEFAULT '',
    started_at        TEXT NOT NULL,
    finished_at       TEXT
);
```

## Full-Text Search (FTS5)

AIKYA indexes `work_items` with an external-content FTS5 virtual table and synchronous SQLite triggers.

```sql
CREATE VIRTUAL TABLE IF NOT EXISTS work_items_fts USING fts5(
    key,
    title,
    description,
    content='work_items',
    content_rowid='rowid'
);

CREATE TRIGGER IF NOT EXISTS work_items_fts_ai AFTER INSERT ON work_items BEGIN
    INSERT INTO work_items_fts(rowid, key, title, description)
    VALUES (new.rowid, new.key, new.title, new.description);
END;

CREATE TRIGGER IF NOT EXISTS work_items_fts_ad AFTER DELETE ON work_items BEGIN
    INSERT INTO work_items_fts(work_items_fts, rowid, key, title, description)
    VALUES ('delete', old.rowid, old.key, old.title, old.description);
END;

CREATE TRIGGER IF NOT EXISTS work_items_fts_au AFTER UPDATE ON work_items BEGIN
    INSERT INTO work_items_fts(work_items_fts, rowid, key, title, description)
    VALUES ('delete', old.rowid, old.key, old.title, old.description);
    INSERT INTO work_items_fts(rowid, key, title, description)
    VALUES (new.rowid, new.key, new.title, new.description);
END;
```

`aikya work search <query>` escapes user search strings into literal phrase or prefix queries to prevent FTS5 syntax errors on punctuation.

## Atomic Single-Transaction Audit Log

Every state mutation writes its `audit_events` row inside the same `rusqlite::Transaction` as the domain update.

```sql
CREATE TABLE IF NOT EXISTS audit_events (
    seq          INTEGER PRIMARY KEY AUTOINCREMENT,
    id           TEXT NOT NULL UNIQUE,
    occurred_at  TEXT NOT NULL,
    actor        TEXT NOT NULL,
    action       TEXT NOT NULL,
    entity_type  TEXT NOT NULL,
    entity_id    TEXT NOT NULL,
    from_state   TEXT,
    to_state     TEXT,
    rationale    TEXT NOT NULL DEFAULT '',
    payload_json TEXT NOT NULL DEFAULT '{}'
);

CREATE TRIGGER IF NOT EXISTS audit_events_no_update
BEFORE UPDATE ON audit_events BEGIN
    SELECT RAISE(ABORT, 'audit_events is append-only');
END;

CREATE TRIGGER IF NOT EXISTS audit_events_no_delete
BEFORE DELETE ON audit_events BEGIN
    SELECT RAISE(ABORT, 'audit_events is append-only');
END;
```

1. Open an immediate SQLite transaction before validating or mutating persistent entities.
2. Perform domain validation in `aikya-domain` against the transaction snapshot.
3. Execute the domain `INSERT` or `UPDATE` statements.
4. Insert one matching `audit_events` record in the same transaction.
5. Commit the transaction atomically so partial writes never occur.

## Cross-Project XDG State Registry

AIKYA maintains a per-user cross-project index at `$XDG_STATE_HOME/aikya/registry.db` (defaulting to `~/.local/state/aikya/registry.db`). That directory has mode `0700` and coexists with legacy `bin/sync` `backups/` and `sync.lock`.

```sql
CREATE TABLE IF NOT EXISTS registered_projects (
    project_id       TEXT PRIMARY KEY,
    slug             TEXT NOT NULL,
    name             TEXT NOT NULL,
    root_path        TEXT NOT NULL UNIQUE,
    manifest_path    TEXT NOT NULL,
    db_path          TEXT NOT NULL,
    template_id      TEXT NOT NULL,
    template_version INTEGER NOT NULL,
    current_phase    TEXT NOT NULL,
    last_opened_at   TEXT NOT NULL,
    updated_at       TEXT NOT NULL
);
```

- `aikya init` and `aikya project register` upsert the project entry into `registry.db` using its canonical `realpath` root.
- `aikya project list` queries `registry.db` and flags missing or moved `root_path` directories without deleting records automatically.

## JSONL Export, Import, and `aikya doc render`

### JSONL Snapshot (`.aikya-export.jsonl`)

`aikya export` writes deterministic newline-delimited JSON records to `.aikya-export.jsonl` or a specified `--out` path using atomic staging (`temp` + `fsync` + `rename`).

1. Emit line 1 as `{"record_type":"export_header","schema_version":1,"project_id":"...","exported_at":"..."}`.
2. Emit `project_state`, `lifecycle_history`, `milestone`, `work_item`, `work_item_dependency`, `deliverable`, `workflow_execution`, `approval`, and `audit_event` records sorted by primary key.
3. Validate every record and dependency DAG edge during `aikya import <path>` before writing to `.aikya.db`.
4. If `.aikya.db` contains existing records, refuse `aikya import` unless the user passes `--replace`.
5. Create an integrity-checked backup before executing `--replace`.

### Explicit Markdown Rendering (`aikya doc render`)

`aikya doc render` generates human-readable Markdown summaries only when invoked explicitly. It writes into `export.docs_dir` (default `docs/generated`) or `--out <DIR>`.

- `status.md`: project metadata, current lifecycle phase, recent transitions, and latest workflow execution per kind.
- `work-items.md`: requirements, epics, issues, tasks, defects, dependency blockers, and computed milestone progress.
- `audit.md`: chronological approval decisions and recent audit events.

## Backup and Integrity Verification

1. Run `aikya backup create` to copy `.aikya.db` via the SQLite online backup API (`rusqlite::backup::Backup`).
2. Store snapshots under `$XDG_STATE_HOME/aikya/backups/db/` as `<slug>-<timestamp>.db`. Use directory mode `0700` and file mode `0600`.
3. Run `PRAGMA integrity_check` on each new snapshot immediately. Reject any corrupted snapshot with exit code `1`.
4. Run `aikya backup verify <path>` or `aikya doctor` to execute `PRAGMA integrity_check` and `PRAGMA foreign_key_check` without mutating state.
