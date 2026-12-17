use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::StoreResult;
use crate::migrations::{configure_connection, GLOBAL_REGISTRY_DDL};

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

/// Cross-project registry backed by `$XDG_STATE_HOME/aikya/registry.db`.
pub struct GlobalRegistry {
    conn: Connection,
    path: Option<PathBuf>,
}

impl GlobalRegistry {
    /// Resolve default `$XDG_STATE_HOME/aikya/registry.db` path.
    pub fn default_path() -> StoreResult<PathBuf> {
        if let Ok(state_home) = std::env::var("XDG_STATE_HOME") {
            let trimmed = state_home.trim();
            if !trimmed.is_empty() {
                return Ok(PathBuf::from(trimmed).join("aikya").join("registry.db"));
            }
        }
        if let Some(dirs) = ProjectDirs::from("", "", "aikya") {
            if let Some(state_dir) = dirs.state_dir() {
                return Ok(state_dir.join("registry.db"));
            }
            return Ok(dirs.data_local_dir().join("registry.db"));
        }
        Ok(PathBuf::from(".aikya-state").join("registry.db"))
    }

    pub fn open_default() -> StoreResult<Self> {
        let path = Self::default_path()?;
        Self::open(path)
    }

    pub fn open(path: impl AsRef<Path>) -> StoreResult<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(&path)?;
        configure_connection(&conn, true)?;
        conn.execute_batch(GLOBAL_REGISTRY_DDL)?;
        Ok(Self {
            conn,
            path: Some(path),
        })
    }

    pub fn open_in_memory() -> StoreResult<Self> {
        let conn = Connection::open_in_memory()?;
        configure_connection(&conn, false)?;
        conn.execute_batch(GLOBAL_REGISTRY_DDL)?;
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
                entry.last_opened_at,
                entry.updated_at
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
        let rows = stmt.query_map([], |row| {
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
                last_opened_at: row.get(9)?,
                updated_at: row.get(10)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn find_by_root(&self, root_path: &str) -> StoreResult<Option<RegisteredProject>> {
        self.conn
            .query_row(
                "SELECT project_id, slug, name, root_path, manifest_path, db_path,
                        template_id, template_version, current_phase, last_opened_at, updated_at
                 FROM registered_projects WHERE root_path = ?1",
                [root_path],
                |row| {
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
                        last_opened_at: row.get(9)?,
                        updated_at: row.get(10)?,
                    })
                },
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
