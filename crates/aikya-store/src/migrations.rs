use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{types::Value, Connection, OptionalExtension, Row, TransactionBehavior};

use crate::error::{StoreError, StoreResult};

pub const SCHEMA_VERSION: i64 = 1;

static STAGING_SEQ: AtomicU64 = AtomicU64::new(0);

/// SQLite DDL v1 covering all five state machines, FTS5 search, and append-only audit triggers.
pub const V1_SCHEMA_DDL: &str = r#"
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

CREATE INDEX IF NOT EXISTS idx_work_items_kind_status ON work_items(kind, status);
CREATE INDEX IF NOT EXISTS idx_work_items_phase ON work_items(phase_id);
CREATE INDEX IF NOT EXISTS idx_work_items_milestone ON work_items(milestone_id);
CREATE INDEX IF NOT EXISTS idx_deliverables_phase ON deliverables(phase_id);
CREATE INDEX IF NOT EXISTS idx_approvals_target ON approvals(target_type, target_id);
CREATE INDEX IF NOT EXISTS idx_audit_events_entity ON audit_events(entity_type, entity_id);
"#;

pub const GLOBAL_REGISTRY_DDL: &str = r#"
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
"#;

/// Configure connection PRAGMAs required by AIKYA persistence architecture.
pub fn configure_connection(conn: &Connection, file_backed: bool) -> StoreResult<()> {
    conn.execute_batch("PRAGMA busy_timeout = 5000; PRAGMA foreign_keys = ON;")?;
    if file_backed {
        let mode: String = conn.query_row("PRAGMA journal_mode;", [], |r| r.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            conn.execute_batch("PRAGMA journal_mode = WAL;")?;
        }
        conn.execute_batch("PRAGMA synchronous = NORMAL;")?;
    }
    Ok(())
}

/// Apply v1 schema migration atomically inside one immediate transaction when absent.
pub fn apply_v1_migrations(conn: &mut Connection, now: i64) -> StoreResult<()> {
    let has_table: Option<String> = conn
        .query_row(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    if has_table.is_some() {
        let applied: i64 = conn.query_row(
            "SELECT COUNT(*) FROM schema_migrations WHERE version = ?1",
            [SCHEMA_VERSION],
            |row| row.get(0),
        )?;
        if applied > 0 {
            return Ok(());
        }
    }

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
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
                format_rfc3339_utc(now),
                "Initial v1 schema across five state machines, FTS5, and append-only audit log"
            ],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Format Unix epoch seconds into an RFC 3339 UTC timestamp string.
pub fn format_rfc3339_utc(epoch_secs: i64) -> String {
    let days = epoch_secs.div_euclid(86_400);
    let rem = epoch_secs.rem_euclid(86_400);
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Format Unix epoch seconds into a filename-safe UTC timestamp (`YYYYMMDDTHHMMSSZ`).
pub fn format_compact_utc(epoch_secs: i64) -> String {
    let days = epoch_secs.div_euclid(86_400);
    let rem = epoch_secs.rem_euclid(86_400);
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}{month:02}{day:02}T{hour:02}{minute:02}{second:02}Z")
}

/// Parse an RFC 3339 UTC timestamp string (or epoch integer string) into Unix epoch seconds.
pub fn parse_rfc3339_utc(input: &str) -> StoreResult<i64> {
    let trimmed = input.trim();
    if let Ok(epoch) = trimmed.parse::<i64>() {
        return Ok(epoch);
    }
    let body = trimmed
        .strip_suffix('Z')
        .or_else(|| trimmed.strip_suffix('z'))
        .or_else(|| trimmed.strip_suffix("+00:00"))
        .or_else(|| trimmed.strip_suffix("-00:00"))
        .ok_or_else(|| {
            StoreError::Invalid(format!("timestamp `{trimmed}` must use UTC `Z` suffix"))
        })?;
    let (date_part, time_part) = body
        .split_once('T')
        .or_else(|| body.split_once('t'))
        .ok_or_else(|| StoreError::Invalid(format!("invalid RFC 3339 timestamp `{trimmed}`")))?;
    let date_segs: Vec<&str> = date_part.split('-').collect();
    if date_segs.len() != 3 {
        return Err(StoreError::Invalid(format!(
            "invalid RFC 3339 date `{trimmed}`"
        )));
    }
    let year: i64 = date_segs[0]
        .parse()
        .map_err(|_| StoreError::Invalid(format!("invalid year in `{trimmed}`")))?;
    let month: u32 = date_segs[1]
        .parse()
        .map_err(|_| StoreError::Invalid(format!("invalid month in `{trimmed}`")))?;
    let day: u32 = date_segs[2]
        .parse()
        .map_err(|_| StoreError::Invalid(format!("invalid day in `{trimmed}`")))?;
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return Err(StoreError::Invalid(format!(
            "calendar date out of range in `{trimmed}`"
        )));
    }

    let time_no_frac = time_part.split('.').next().unwrap_or(time_part);
    let time_segs: Vec<&str> = time_no_frac.split(':').collect();
    if time_segs.len() != 3 {
        return Err(StoreError::Invalid(format!(
            "invalid RFC 3339 time `{trimmed}`"
        )));
    }
    let hour: i64 = time_segs[0]
        .parse()
        .map_err(|_| StoreError::Invalid(format!("invalid hour in `{trimmed}`")))?;
    let minute: i64 = time_segs[1]
        .parse()
        .map_err(|_| StoreError::Invalid(format!("invalid minute in `{trimmed}`")))?;
    let second: i64 = time_segs[2]
        .parse()
        .map_err(|_| StoreError::Invalid(format!("invalid second in `{trimmed}`")))?;
    if !(0..=23).contains(&hour) || !(0..=59).contains(&minute) || !(0..=59).contains(&second) {
        return Err(StoreError::Invalid(format!(
            "time out of range in `{trimmed}`"
        )));
    }

    let days = days_from_civil(year, month, day);
    Ok(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

pub(crate) fn read_timestamp(row: &Row<'_>, idx: usize) -> rusqlite::Result<i64> {
    match row.get::<_, Value>(idx)? {
        Value::Integer(n) => Ok(n),
        Value::Text(s) => parse_rfc3339_utc(&s).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(idx, rusqlite::types::Type::Text, Box::new(e))
        }),
        other => Err(rusqlite::Error::FromSqlConversionFailure(
            idx,
            other.data_type(),
            Box::new(StoreError::Invalid("unexpected SQLite timestamp type".into())),
        )),
    }
}

pub(crate) fn read_opt_timestamp(row: &Row<'_>, idx: usize) -> rusqlite::Result<Option<i64>> {
    match row.get::<_, Value>(idx)? {
        Value::Null => Ok(None),
        Value::Integer(n) => Ok(Some(n)),
        Value::Text(s) if s.trim().is_empty() => Ok(None),
        Value::Text(s) => parse_rfc3339_utc(&s).map(Some).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(idx, rusqlite::types::Type::Text, Box::new(e))
        }),
        other => Err(rusqlite::Error::FromSqlConversionFailure(
            idx,
            other.data_type(),
            Box::new(StoreError::Invalid("unexpected SQLite timestamp type".into())),
        )),
    }
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32)
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = month as i64;
    let d = day as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
            if leap { 29 } else { 28 }
        }
        _ => 0,
    }
}

/// Reject symlinked database targets and symlinked existing parent directories via `lstat`.
pub fn verify_no_symlink(path: &Path) -> StoreResult<()> {
    for ancestor in path.ancestors() {
        if ancestor.as_os_str().is_empty() || ancestor == Path::new("/") {
            continue;
        }
        if let Ok(meta) = fs::symlink_metadata(ancestor) {
            if meta.file_type().is_symlink() {
                return Err(StoreError::Integrity(format!(
                    "refuse symlink path component `{}`",
                    ancestor.display()
                )));
            }
        }
    }
    Ok(())
}

/// Create a directory hierarchy without symlinks and enforce mode `0700` on the leaf directory.
pub fn ensure_private_dir(dir: &Path) -> StoreResult<()> {
    if dir.as_os_str().is_empty() {
        return Ok(());
    }
    verify_no_symlink(dir)?;
    fs::create_dir_all(dir)?;
    verify_no_symlink(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

/// Set `0600` file permissions on a sensitive SQLite database or backup file.
pub fn set_file_mode_0600(path: &Path) -> StoreResult<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok(())
}

/// Write bytes atomically to `dest` via sibling staging file, `sync_all`, and rename.
pub fn atomic_write_bytes(dest: &Path, bytes: &[u8], mode: u32) -> StoreResult<()> {
    verify_no_symlink(dest)?;
    let parent = dest.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    verify_no_symlink(parent)?;

    let file_name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("aikya");
    let pid = std::process::id();
    let mut tmp_path: Option<PathBuf> = None;
    let mut file = None;
    for _ in 0..64 {
        let seq = STAGING_SEQ.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".{file_name}.tmp.{pid}.{seq}"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&candidate)
        {
            Ok(f) => {
                tmp_path = Some(candidate);
                file = Some(f);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    let tmp_path = tmp_path.ok_or_else(|| {
        StoreError::Io(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "exhausted atomic staging attempts",
        ))
    })?;
    let mut f = file.expect("staging file must exist");
    let write_res = (|| -> StoreResult<()> {
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    drop(f);
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp_path, dest) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.into());
    }
    Ok(())
}
