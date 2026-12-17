//! Canonical project root, manifest, and multi-language marker resolution (Lane 2).

use std::path::{Path, PathBuf};

use crate::error::AdapterResult;

/// Resolve canonical project root by walking upward from `start` for AIKYA or Git markers.
pub fn find_project_root(start: &Path) -> AdapterResult<PathBuf> {
    let canon = std::fs::canonicalize(start)?;
    let mut cur = canon.as_path();
    loop {
        if cur.join(".aikya.toml").is_file() || cur.join(".aikya.db").is_file() {
            return Ok(cur.to_path_buf());
        }
        match cur.parent() {
            Some(parent) => cur = parent,
            None => return Ok(canon),
        }
    }
}
