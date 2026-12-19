use std::collections::BTreeMap;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::sync::{Arc, Barrier};
use std::thread;

use aikya_domain::{
    builtin_template, Approval, ApprovalDecision, ApprovalTargetType, Deliverable,
    DeliverableStatus, DependencyKind, DomainError, Manifest, Milestone, MilestoneStatus, Priority,
    ToolchainKind, TransitionKind, WorkItem, WorkItemDependency, WorkItemKind, WorkItemStatus,
};
use aikya_store::{
    escape_fts5_query, format_rfc3339_utc, import_jsonl_into_store, import_jsonl_replace,
    parse_jsonl_records, parse_rfc3339_utc, ExportRecord, GlobalRegistry, JsonlExporter,
    MarkdownExporter, ProjectExporter, ProjectStore, RegisteredProject, StoreError,
};
use proptest::prelude::*;
use tempfile::tempdir;

#[test]
fn v1_migration_pragmas_fts5_audit_and_backup_work() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join(".aikya.db");
    let mut store = ProjectStore::open(&db_path).unwrap();

    let fk: i64 = store
        .connection()
        .query_row("PRAGMA foreign_keys;", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fk, 1);

    let jm: String = store
        .connection()
        .query_row("PRAGMA journal_mode;", [], |r| r.get(0))
        .unwrap();
    assert_eq!(jm.to_ascii_lowercase(), "wal");

    let bt: i64 = store
        .connection()
        .query_row("PRAGMA busy_timeout;", [], |r| r.get(0))
        .unwrap();
    assert_eq!(bt, 5000);

    let manifest = Manifest::new(
        "proj-1",
        "aikya",
        "AIKYA Platform",
        "software-v1",
        Some(ToolchainKind::Rust),
    )
    .unwrap();
    store
        .init_project(&manifest, &dir.path().to_string_lossy(), "tester", 1_700_000_100)
        .unwrap();

    // Verify RFC 3339 UTC TEXT timestamps and nullable init `from_phase`.
    let created_text: String = store
        .connection()
        .query_row("SELECT created_at FROM project_state WHERE id = 1", [], |r| r.get(0))
        .unwrap();
    assert!(created_text.ends_with('Z'));
    assert_eq!(parse_rfc3339_utc(&created_text).unwrap(), 1_700_000_100);

    let init_hist = store.list_lifecycle_history().unwrap();
    assert_eq!(init_hist.len(), 1);
    assert_eq!(init_hist[0].kind, TransitionKind::Init);
    assert_eq!(init_hist[0].from_phase, None);
    assert_eq!(init_hist[0].to_phase, "initiation");

    let ms = Milestone {
        id: "ms-1".into(),
        key: "M1".into(),
        title: "Stage A Foundation".into(),
        description: "Core workspace".into(),
        phase_id: Some("initiation".into()),
        status: MilestoneStatus::Active,
        due_at: None,
        created_at: 1_700_000_105,
        updated_at: 1_700_000_105,
    };
    store.create_milestone(&ms, "tester").unwrap();

    let item_a = WorkItem {
        id: "wi-1".into(),
        key: "REQ-01".into(),
        kind: WorkItemKind::Requirement,
        title: "Worktree canonical path identity".into(),
        description: "Resolve linked Git worktrees cleanly".into(),
        status: WorkItemStatus::Open,
        priority: Priority::P0,
        parent_id: None,
        milestone_id: Some("ms-1".into()),
        phase_id: Some("initiation".into()),
        assignee: None,
        labels: vec!["core".into()],
        created_at: 1_700_000_110,
        updated_at: 1_700_000_110,
        closed_at: None,
    };
    let item_b = WorkItem {
        id: "wi-2".into(),
        key: "TSK-01".into(),
        kind: WorkItemKind::Task,
        title: "Implement SQLite store".into(),
        description: "Write DDL v1 and FTS5 triggers for C++ / Rust".into(),
        status: WorkItemStatus::InProgress,
        priority: Priority::P1,
        parent_id: Some("wi-1".into()),
        milestone_id: Some("ms-1".into()),
        phase_id: Some("initiation".into()),
        assignee: Some("rust-core".into()),
        labels: vec!["sqlite".into()],
        created_at: 1_700_000_111,
        updated_at: 1_700_000_111,
        closed_at: None,
    };
    store.create_work_item(&item_a, "tester").unwrap();
    store.create_work_item(&item_b, "tester").unwrap();

    let fts_hits = store.search_work_items("worktrees").unwrap();
    assert_eq!(fts_hits.len(), 1);
    assert_eq!(fts_hits[0].key, "REQ-01");

    // Hyphenated keys, quotes, colons, operators, and punctuation must never trigger FTS5 syntax errors.
    let key_hits = store.search_work_items("REQ-01").unwrap();
    assert_eq!(key_hits.len(), 1);
    assert_eq!(key_hits[0].id, "wi-1");
    for tricky in [
        "\"unclosed",
        "foo:bar",
        "C++",
        "AND OR NOT NEAR",
        "a*b (test)",
        "---",
        "\"\"",
        "^+$@",
    ] {
        store.search_work_items(tricky).unwrap();
    }

    // Multiple same-second status transitions must never collide on audit_events.id.
    store
        .update_work_item_status("TSK-01", WorkItemStatus::InReview, "tester", None, 1_700_000_120)
        .unwrap();
    store
        .update_work_item_status("TSK-01", WorkItemStatus::Blocked, "tester", None, 1_700_000_120)
        .unwrap();
    store
        .update_work_item_status("TSK-01", WorkItemStatus::InProgress, "tester", None, 1_700_000_120)
        .unwrap();
    store
        .update_work_item_status(
            "TSK-01",
            WorkItemStatus::Done,
            "tester",
            Some("Completed"),
            1_700_000_120,
        )
        .unwrap();

    let progress = store.milestone_progress("M1").unwrap();
    assert_eq!(progress.total_items, 2);
    assert_eq!(progress.closed_items, 1);
    assert_eq!(progress.percent_complete, 50);

    // Cycle detection at store boundary.
    store
        .add_dependency(
            &WorkItemDependency {
                blocker_id: "wi-1".into(),
                blocked_id: "wi-2".into(),
                kind: DependencyKind::Blocks,
                created_at: 1_700_000_121,
            },
            "tester",
        )
        .unwrap();
    let cycle_err = store
        .add_dependency(
            &WorkItemDependency {
                blocker_id: "wi-2".into(),
                blocked_id: "wi-1".into(),
                kind: DependencyKind::Blocks,
                created_at: 1_700_000_122,
            },
            "tester",
        )
        .unwrap_err();
    assert!(matches!(
        cycle_err,
        StoreError::Domain(DomainError::DependencyCycle(_))
    ));

    // Append-only audit log enforcement via triggers.
    let audit_events = store.list_audit_events(None).unwrap();
    assert!(audit_events.len() >= 6);
    let update_err = store
        .connection()
        .execute("UPDATE audit_events SET action = 'tampered' WHERE seq = 1", [])
        .unwrap_err();
    assert!(update_err.to_string().contains("append-only"));
    let delete_err = store
        .connection()
        .execute("DELETE FROM audit_events WHERE seq = 1", [])
        .unwrap_err();
    assert!(delete_err.to_string().contains("append-only"));

    // Lifecycle transition gated by deliverable + approval in single transaction.
    let tpl = builtin_template("software-v1").unwrap();
    store
        .create_deliverable(
            &Deliverable {
                id: "del-1".into(),
                key: "project-charter".into(),
                title: "Charter".into(),
                description: "Approved project charter".into(),
                milestone_id: Some("ms-1".into()),
                phase_id: "initiation".into(),
                status: DeliverableStatus::Accepted,
                evidence_uri: Some("docs/charter.md".into()),
                evidence_sha256: None,
                created_at: 1_700_000_125,
                updated_at: 1_700_000_125,
            },
            "tester",
        )
        .unwrap();
    store
        .record_approval(&Approval {
            id: "app-1".into(),
            target_type: ApprovalTargetType::LifecycleTransition,
            target_id: "approve-initiation".into(),
            decision: ApprovalDecision::Approved,
            actor: "sponsor".into(),
            rationale: "Ready".into(),
            created_at: 1_700_000_126,
            decided_at: Some(1_700_000_126),
        })
        .unwrap();

    let hist = store
        .transition_lifecycle(
            &tpl,
            "approve-initiation",
            "hist-1",
            "sponsor",
            "Approved initiation",
            1_700_000_130,
        )
        .unwrap();
    assert_eq!(hist.to_phase, "requirements");
    assert_eq!(store.project_state().unwrap().current_phase, "requirements");

    // Integrity check and verified online backup with 0600 mode.
    let report = store.integrity_check().unwrap();
    assert!(report.integrity_ok);
    assert_eq!(report.foreign_key_violations, 0);

    let backup_dir = dir.path().join("backups");
    let backup_path = backup_dir.join("backup.db");
    let receipt = store.backup_to(&backup_path).unwrap();
    assert!(receipt.bytes > 0);
    assert!(receipt.integrity.integrity_ok);
    let bdir_mode = std::fs::metadata(&backup_dir).unwrap().permissions().mode() & 0o777;
    let bfile_mode = std::fs::metadata(&backup_path).unwrap().permissions().mode() & 0o777;
    assert_eq!(bdir_mode, 0o700);
    assert_eq!(bfile_mode, 0o600);
    let ro_report = ProjectStore::verify_backup_file(&backup_path).unwrap();
    assert!(ro_report.integrity_ok);

    // Deterministic JSONL export with line 1 export_header + Markdown renders.
    let jsonl = JsonlExporter.export_string(&store).unwrap();
    let jsonl2 = JsonlExporter.export_string(&store).unwrap();
    assert_eq!(jsonl, jsonl2);
    let first_line = jsonl.lines().next().unwrap();
    assert!(first_line.contains("\"record_type\":\"export_header\""));
    assert!(first_line.contains("\"schema_version\":1"));
    let parsed_recs = parse_jsonl_records(&jsonl).unwrap();
    assert!(matches!(parsed_recs[0], ExportRecord::ExportHeader(_)));

    let md = MarkdownExporter.export_string(&store).unwrap();
    assert!(md.contains("AIKYA Platform"));
    assert!(MarkdownExporter.render_status(&store).unwrap().contains("Recent Transitions"));
    assert!(MarkdownExporter.render_work_items(&store).unwrap().contains("Requirements"));
    assert!(MarkdownExporter.render_audit(&store).unwrap().contains("Approvals"));

    // Import into fresh store succeeds; re-importing without --replace refuses.
    let mut fresh = ProjectStore::open_in_memory().unwrap();
    fresh
        .init_project(&manifest, &dir.path().to_string_lossy(), "importer", 1_700_000_200)
        .unwrap();
    let imported = import_jsonl_into_store(&mut fresh, &jsonl, "importer").unwrap();
    assert_eq!(imported, 6);

    assert!(matches!(
        import_jsonl_into_store(&mut fresh, &jsonl, "importer"),
        Err(StoreError::Integrity(_))
    ));

    // --replace creates backup first and restores cleanly.
    let replace_backup = dir.path().join("pre-replace.db");
    let replace_res = import_jsonl_replace(&mut fresh, &jsonl, "importer", Some(&replace_backup)).unwrap();
    assert!(replace_backup.is_file());
    assert!(replace_res.integrity.integrity_ok);
    assert_eq!(replace_res.imported_records, 6);
}

#[test]
fn lifecycle_migration_remaps_phases_and_writes_migration_history() {
    let mut store = ProjectStore::open_in_memory().unwrap();
    let manifest = Manifest::new("p1", "mig", "Mig", "minimal-v1", Some(ToolchainKind::Rust)).unwrap();
    store.init_project(&manifest, "/tmp/mig", "cli", 100).unwrap();

    let minimal = builtin_template("minimal-v1").unwrap();
    let sw = builtin_template("software-v1").unwrap();
    let mut map = BTreeMap::new();
    map.insert("active".to_string(), "development".to_string());

    let (plan, hist) = store
        .migrate_lifecycle(Some(&minimal), &sw, &map, "cli", "Adopt full lifecycle", 200)
        .unwrap();
    assert_eq!(plan.to_phase, "development");
    assert_eq!(hist.kind, TransitionKind::Migration);
    assert_eq!(hist.from_phase.as_deref(), Some("active"));
    assert_eq!(store.project_state().unwrap().template_id, "software-v1");
}

#[test]
fn symlinked_databases_are_refused() {
    let dir = tempdir().unwrap();
    let real_db = dir.path().join("real.db");
    let _store = ProjectStore::open(&real_db).unwrap();
    let link_db = dir.path().join("link.db");
    symlink(&real_db, &link_db).unwrap();

    let err = ProjectStore::open(&link_db).err().expect("symlink must be refused");
    assert!(matches!(err, StoreError::Integrity(_)));
}

#[test]
fn open_readonly_reads_initialized_db_and_rejects_unmigrated_or_symlinked_files() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join(".aikya.db");
    let mut store = ProjectStore::open(&db_path).unwrap();
    let manifest =
        Manifest::new("p-ro", "ro-demo", "RO Demo", "minimal-v1", Some(ToolchainKind::Rust))
            .unwrap();
    store
        .init_project(&manifest, &dir.path().to_string_lossy(), "cli", 100)
        .unwrap();
    drop(store);

    let ro = ProjectStore::open_readonly(&db_path).unwrap();
    let state = ro.project_state().unwrap();
    assert_eq!(state.slug, "ro-demo");
    assert_eq!(state.current_phase, "active");
    let query_only: i64 = ro
        .connection()
        .query_row("PRAGMA query_only;", [], |r| r.get(0))
        .unwrap();
    assert_eq!(query_only, 1);
    assert!(ro
        .connection()
        .execute("UPDATE project_state SET current_phase = 'paused' WHERE id = 1", [])
        .is_err());

    let missing = dir.path().join("missing.db");
    assert!(matches!(
        ProjectStore::open_readonly(&missing),
        Err(StoreError::NotFound(_))
    ));

    let unmigrated = dir.path().join("empty.db");
    let empty_conn = rusqlite::Connection::open(&unmigrated).unwrap();
    drop(empty_conn);
    assert!(matches!(
        ProjectStore::open_readonly(&unmigrated),
        Err(StoreError::Integrity(_))
    ));

    let link_db = dir.path().join("ro-link.db");
    symlink(&db_path, &link_db).unwrap();
    assert!(matches!(
        ProjectStore::open_readonly(&link_db),
        Err(StoreError::Integrity(_))
    ));
}

#[test]
fn concurrent_wal_opens_and_writes_do_not_fail_or_collide() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join(".aikya.db");
    let mut init_store = ProjectStore::open(&db_path).unwrap();
    let manifest = Manifest::new("p-conc", "conc", "Conc", "minimal-v1", Some(ToolchainKind::Rust)).unwrap();
    init_store.init_project(&manifest, &dir.path().to_string_lossy(), "cli", 100).unwrap();
    drop(init_store);

    let workers = 12usize;
    let barrier = Arc::new(Barrier::new(workers));
    let mut handles = Vec::with_capacity(workers);
    for i in 0..workers {
        let path = db_path.clone();
        let b = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            b.wait();
            let mut st = ProjectStore::open(&path).unwrap();
            let item = WorkItem {
                id: format!("wi-conc-{i}"),
                key: format!("CONC-{i}"),
                kind: WorkItemKind::Issue,
                title: format!("Concurrent issue {i}"),
                description: String::new(),
                status: WorkItemStatus::Open,
                priority: Priority::P2,
                parent_id: None,
                milestone_id: None,
                phase_id: Some("active".into()),
                assignee: None,
                labels: vec![],
                created_at: 1_700_000_500,
                updated_at: 1_700_000_500,
                closed_at: None,
            };
            st.create_work_item(&item, "worker").unwrap();
        }));
    }
    for h in handles {
        h.join().unwrap();
    }

    let verify = ProjectStore::open(&db_path).unwrap();
    assert_eq!(verify.list_work_items(None, None).unwrap().len(), workers);
    assert!(verify.integrity_check().unwrap().integrity_ok);
}

#[test]
fn global_registry_tracks_projects_enforces_0700_and_flags_missing_roots() {
    let dir = tempdir().unwrap();
    let state_subdir = dir.path().join("aikya");
    let reg_path = state_subdir.join("registry.db");
    let mut reg = GlobalRegistry::open(&reg_path).unwrap();

    let dir_mode = std::fs::metadata(&state_subdir).unwrap().permissions().mode() & 0o777;
    assert_eq!(dir_mode, 0o700);

    let existing_root = dir.path().join("existing-proj");
    std::fs::create_dir_all(&existing_root).unwrap();
    let missing_root = dir.path().join("missing-proj");

    reg.upsert(&RegisteredProject {
        project_id: "proj-1".into(),
        slug: "aikya-ok".into(),
        name: "AIKYA Ok".into(),
        root_path: existing_root.to_string_lossy().into_owned(),
        manifest_path: existing_root.join(".aikya.toml").to_string_lossy().into_owned(),
        db_path: existing_root.join(".aikya.db").to_string_lossy().into_owned(),
        template_id: "software-v1".into(),
        template_version: 1,
        current_phase: "initiation".into(),
        last_opened_at: 1_700_000_000,
        updated_at: 1_700_000_000,
    })
    .unwrap();

    reg.upsert(&RegisteredProject {
        project_id: "proj-2".into(),
        slug: "aikya-gone".into(),
        name: "AIKYA Gone".into(),
        root_path: missing_root.to_string_lossy().into_owned(),
        manifest_path: missing_root.join(".aikya.toml").to_string_lossy().into_owned(),
        db_path: missing_root.join(".aikya.db").to_string_lossy().into_owned(),
        template_id: "minimal-v1".into(),
        template_version: 1,
        current_phase: "active".into(),
        last_opened_at: 1_700_000_001,
        updated_at: 1_700_000_001,
    })
    .unwrap();

    let statuses = reg.list_with_status().unwrap();
    assert_eq!(statuses.len(), 2);
    let gone = statuses.iter().find(|s| s.project.slug == "aikya-gone").unwrap();
    assert!(gone.missing_root);
    let ok = statuses.iter().find(|s| s.project.slug == "aikya-ok").unwrap();
    assert!(!ok.missing_root);
    assert_eq!(reg.list().unwrap().len(), 2);

    assert_eq!(reg.remove_by_id_or_slug("aikya-ok").unwrap(), 1);
    assert_eq!(reg.list().unwrap().len(), 1);
}

proptest! {
    #[test]
    fn rfc3339_utc_round_trips_for_valid_epochs(secs in -62_167_219_200i64..253_402_300_799i64) {
        let formatted = format_rfc3339_utc(secs);
        prop_assert!(formatted.ends_with('Z'));
        let parsed = parse_rfc3339_utc(&formatted).unwrap();
        prop_assert_eq!(parsed, secs);
    }

    #[test]
    fn fts5_search_never_errors_on_arbitrary_punctuation_strings(raw in ".*") {
        let store = ProjectStore::open_in_memory().unwrap();
        let _ = escape_fts5_query(&raw);
        let res = store.search_work_items(&raw);
        prop_assert!(res.is_ok());
    }
}
