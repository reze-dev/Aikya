use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::error::StoreResult;
use crate::migrations::{
    configure_connection, ensure_private_dir, format_rfc3339_utc, read_timestamp,
    set_file_mode_0600, verify_no_symlink, GLOBAL_REGISTRY_DDL,
};

/// Cross-project index entry stored in `$XDG_STATE_HOME/aikya/registry.db`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisteredProject {
    pub project_id: String,
    pub slug: String,
    pub name: String,
    pub root_path: String,
    pub manifest_path: String,
    pub db_path: String,
    pub template_id: String,
    pub template_version: u32,
    pub current_phase: String,
    pub last_opened_at: i64,
    pub updated_at: i64,
}

/// Registered project enriched with filesystem existence checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisteredProjectStatus {
    #[serde(flatten)]
    pub project: RegisteredProject,
    pub root_exists: bool,
    pub manifest_exists: bool,
    pub db_exists: bool,
    pub missing_root: bool,
}

/// Cross-project registry backed by `$XDG_STATE_HOME/aikya/registry.db`.
pub struct GlobalRegistry {
    conn: Connection,
    path: Option<PathBuf>,
}

impl GlobalRegistry {
    /// Resolve default `$XDG_STATE_HOME/aikya` state directory.
    pub fn default_state_dir() -> PathBuf {
        if let Ok(state_home) = std::env::var("XDG_STATE_HOME") {
            let trimmed = state_home.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("aikya");
            }
        }
        if let Some(dirs) = ProjectDirs::from("", "", "aikya") {
            if let Some(state_dir) = dirs.state_dir() {
                return state_dir.to_path_buf();
            }
            return dirs.data_local_dir().to_path_buf();
        }
        PathBuf::from(".aikya-state")
    }

    /// Resolve default `$XDG_STATE_HOME/aikya/registry.db` path.
    pub fn default_path() -> StoreResult<PathBuf> {
        Ok(Self::default_state_dir().join("registry.db"))
    }

    /// Resolve default `$XDG_STATE_HOME/aikya/backups/db` directory.
    pub fn default_backups_dir() -> PathBuf {
        Self::default_state_dir().join("backups").join("db")
    }

    pub fn open_default() -> StoreResult<Self> {
        let path = Self::default_path()?;
        Self::open(path)
    }

    pub fn open(path: impl AsRef<Path>) -> StoreResult<Self> {
        let path = path.as_ref().to_path_buf();
        verify_no_symlink(&path)?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                ensure_private_dir(parent)?;
            }
        }
        let mut conn = Connection::open(&path)?;
        set_file_mode_0600(&path)?;
        configure_connection(&conn, true)?;
        ensure_registry_schema(&mut conn)?;
        Ok(Self {
            conn,
            path: Some(path),
        })
    }

    pub fn open_in_memory() -> StoreResult<Self> {
        let mut conn = Connection::open_in_memory()?;
        configure_connection(&conn, false)?;
        ensure_registry_schema(&mut conn)?;
        Ok(Self { conn, path: None })
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn upsert(&mut self, entry: &RegisteredProject) -> StoreResult<()> {
        self.conn.execute(
            "INSERT INTO registered_projects (
                project_id, slug, name, root_path, manifest_path, db_path,
                template_id, template_version, current_phase, last_opened_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(project_id) DO UPDATE SET
                slug = excluded.slug,
                name = excluded.name,
                root_path = excluded.root_path,
                manifest_path = excluded.manifest_path,
                db_path = excluded.db_path,
                template_id = excluded.template_id,
                template_version = excluded.template_version,
                current_phase = excluded.current_phase,
                last_opened_at = excluded.last_opened_at,
                updated_at = excluded.updated_at",
            params![
                entry.project_id,
                entry.slug,
                entry.name,
                entry.root_path,
                entry.manifest_path,
                entry.db_path,
                entry.template_id,
                entry.template_version as i64,
                entry.current_phase,
                format_rfc3339_utc(entry.last_opened_at),
                format_rfc3339_utc(entry.updated_at)
            ],
        )?;
        Ok(())
    }

    pub fn list(&self) -> StoreResult<Vec<RegisteredProject>> {
        let mut stmt = self.conn.prepare(
            "SELECT project_id, slug, name, root_path, manifest_path, db_path,
                    template_id, template_version, current_phase, last_opened_at, updated_at
             FROM registered_projects ORDER BY last_opened_at DESC, slug ASC",
        )?;
        let rows = stmt.query_map([], map_registered_project)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// List registered projects and flag missing or moved roots without deleting rows.
    pub fn list_with_status(&self) -> StoreResult<Vec<RegisteredProjectStatus>> {
        let entries = self.list()?;
        Ok(entries
            .into_iter()
            .map(|project| {
                let root_exists = Path::new(&project.root_path).is_dir();
                let manifest_exists = Path::new(&project.manifest_path).is_file();
                let db_exists = Path::new(&project.db_path).is_file();
                RegisteredProjectStatus {
                    missing_root: !root_exists,
                    root_exists,
                    manifest_exists,
                    db_exists,
                    project,
                }
            })
            .collect())
    }

    pub fn find_by_root(&self, root_path: &str) -> StoreResult<Option<RegisteredProject>> {
        self.conn
            .query_row(
                "SELECT project_id, slug, name, root_path, manifest_path, db_path,
                        template_id, template_version, current_phase, last_opened_at, updated_at
                 FROM registered_projects WHERE root_path = ?1",
                [root_path],
                map_registered_project,
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn remove_by_id_or_slug(&mut self, id_or_slug: &str) -> StoreResult<usize> {
        let count = self.conn.execute(
            "DELETE FROM registered_projects WHERE project_id = ?1 OR slug = ?1",
            [id_or_slug],
        )?;
        Ok(count)
    }
}

fn ensure_registry_schema(conn: &mut Connection) -> StoreResult<()> {
    let has_table: Option<String> = conn
        .query_row(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'registered_projects'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    if has_table.is_some() {
        return Ok(());
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(GLOBAL_REGISTRY_DDL)?;
    tx.commit()?;
    Ok(())
}

fn map_registered_project(row: &Row<'_>) -> rusqlite::Result<RegisteredProject> {
    Ok(RegisteredProject {
        project_id: row.get(0)?,
        slug: row.get(1)?,
        name: row.get(2)?,
        root_path: row.get(3)?,
        manifest_path: row.get(4)?,
        db_path: row.get(5)?,
        template_id: row.get(6)?,
        template_version: row.get::<_, i64>(7)? as u32,
        current_phase: row.get(8)?,
        last_opened_at: read_timestamp(row, 9)?,
        updated_at: read_timestamp(row, 10)?,
    })
}
