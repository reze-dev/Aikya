//! Synchronous SQLite store, v1 migrations, FTS5 search, audit log, backup, and cross-project registry.

pub mod error;
pub mod export;
pub mod migrations;
pub mod project_store;
pub mod registry;

pub use error::{StoreError, StoreResult};
pub use export::{
    import_jsonl_into_store, import_jsonl_replace, list_backup_files, parse_jsonl_records,
    validate_jsonl_for_import, ExportFormat, ExportHeader, ExportRecord, JsonSnapshotExporter,
    JsonlExporter, MarkdownExporter, ProjectExporter, ReplaceImportResult, ValidatedImportPlan,
};
pub use migrations::{
    atomic_write_bytes, format_rfc3339_utc, parse_rfc3339_utc, SCHEMA_VERSION,
};
pub use project_store::{escape_fts5_query, unix_now, BackupReceipt, IntegrityReport, ProjectStore};
pub use registry::{GlobalRegistry, RegisteredProject, RegisteredProjectStatus};
