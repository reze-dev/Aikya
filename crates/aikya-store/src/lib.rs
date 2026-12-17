//! Synchronous SQLite store, v1 migrations, FTS5 search, audit log, backup, and cross-project registry.

pub mod error;
pub mod export;
pub mod migrations;
pub mod project_store;
pub mod registry;

pub use error::{StoreError, StoreResult};
pub use export::{
    import_jsonl_into_store, parse_jsonl_records, ExportFormat, ExportRecord, JsonlExporter,
    MarkdownExporter, ProjectExporter,
};
pub use migrations::SCHEMA_VERSION;
pub use project_store::{unix_now, BackupReceipt, IntegrityReport, ProjectStore};
pub use registry::{GlobalRegistry, RegisteredProject};
