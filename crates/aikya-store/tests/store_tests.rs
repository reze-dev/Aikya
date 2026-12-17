use aikya_domain::{
    builtin_template, Approval, ApprovalDecision, ApprovalTargetType, Deliverable,
    DeliverableStatus, DependencyKind, DomainError, Manifest, Milestone, MilestoneStatus, Priority,
    ToolchainKind, WorkItem, WorkItemDependency, WorkItemKind, WorkItemStatus,
};
use aikya_store::{
    import_jsonl_into_store, GlobalRegistry, JsonlExporter, MarkdownExporter, ProjectExporter,
    ProjectStore, RegisteredProject, StoreError,
};
use tempfile::tempdir;

#[test]
fn v1_migration_pragmas_fts5_audit_and_backup_work() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join(".aikya.db");
    let mut store = ProjectStore::open(&db_path).unwrap();

    // Verify PRAGMA foreign_keys = ON and journal_mode = WAL.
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

    let manifest = Manifest::new(
        "proj-1",
        "aikya",
        "AIKYA Platform",
        "software-v1",
        Some(ToolchainKind::Rust),
    )
    .unwrap();
    store
        .init_project(&manifest, &dir.path().to_string_lossy(), "tester", 100)
        .unwrap();

    // Create milestone and work items, verify FTS5 search.
    let ms = Milestone {
        id: "ms-1".into(),
        key: "M1".into(),
        title: "Stage A Foundation".into(),
        description: "Core workspace".into(),
        phase_id: Some("initiation".into()),
        status: MilestoneStatus::Active,
        due_at: None,
        created_at: 105,
        updated_at: 105,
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
        created_at: 110,
        updated_at: 110,
        closed_at: None,
    };
    let item_b = WorkItem {
        id: "wi-2".into(),
        key: "TSK-01".into(),
        kind: WorkItemKind::Task,
        title: "Implement SQLite store".into(),
        description: "Write DDL v1 and FTS5 triggers".into(),
        status: WorkItemStatus::InProgress,
        priority: Priority::P1,
        parent_id: Some("wi-1".into()),
        milestone_id: Some("ms-1".into()),
        phase_id: Some("initiation".into()),
        assignee: Some("rust-core".into()),
        labels: vec!["sqlite".into()],
        created_at: 111,
        updated_at: 111,
        closed_at: None,
    };
    store.create_work_item(&item_a, "tester").unwrap();
    store.create_work_item(&item_b, "tester").unwrap();

    let fts_hits = store.search_work_items("worktrees").unwrap();
    assert_eq!(fts_hits.len(), 1);
    assert_eq!(fts_hits[0].key, "REQ-01");

    // Update status and ensure FTS5 + audit_events stay consistent.
    store
        .update_work_item_status("TSK-01", WorkItemStatus::Done, "tester", Some("Completed"), 120)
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
                created_at: 121,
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
                created_at: 122,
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
    assert!(audit_events.len() >= 4);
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
                created_at: 125,
                updated_at: 125,
            },
            "tester",
        )
        .unwrap();
    store
        .record_approval(&Approval {
            id: "app-1".into(),
            target_type: ApprovalTargetType::LifecycleTransition,
            target_id: "initiation-to-requirements".into(),
            decision: ApprovalDecision::Approved,
            actor: "sponsor".into(),
            rationale: "Ready".into(),
            created_at: 126,
            decided_at: Some(126),
        })
        .unwrap();

    let hist = store
        .transition_lifecycle(
            &tpl,
            "initiation-to-requirements",
            "hist-1",
            "sponsor",
            "Approved initiation",
            130,
        )
        .unwrap();
    assert_eq!(hist.to_phase, "requirements");
    assert_eq!(store.project_state().unwrap().current_phase, "requirements");

    // Integrity check and verified online backup.
    let report = store.integrity_check().unwrap();
    assert!(report.integrity_ok);
    assert_eq!(report.foreign_key_violations, 0);

    let backup_path = dir.path().join("backup.db");
    let receipt = store.backup_to(&backup_path).unwrap();
    assert!(receipt.bytes > 0);
    assert!(receipt.integrity.integrity_ok);

    // JSONL and Markdown export + import into fresh store.
    let jsonl = JsonlExporter.export_string(&store).unwrap();
    assert!(jsonl.contains("REQ-01"));
    let md = MarkdownExporter.export_string(&store).unwrap();
    assert!(md.contains("AIKYA Platform"));

    let mut fresh = ProjectStore::open_in_memory().unwrap();
    fresh
        .init_project(&manifest, &dir.path().to_string_lossy(), "importer", 200)
        .unwrap();
    let imported = import_jsonl_into_store(&mut fresh, &jsonl, "importer").unwrap();
    assert_eq!(imported, 6); // 1 milestone + 2 work items + 1 dependency + 1 deliverable + 1 approval
}

#[test]
fn global_registry_tracks_projects() {
    let dir = tempdir().unwrap();
    let reg_path = dir.path().join("registry.db");
    let mut reg = GlobalRegistry::open(&reg_path).unwrap();

    let entry = RegisteredProject {
        project_id: "proj-1".into(),
        slug: "aikya".into(),
        name: "AIKYA".into(),
        root_path: "/tmp/aikya".into(),
        manifest_path: "/tmp/aikya/.aikya.toml".into(),
        db_path: "/tmp/aikya/.aikya.db".into(),
        template_id: "software-v1".into(),
        template_version: 1,
        current_phase: "initiation".into(),
        last_opened_at: 1_700_000_000,
        updated_at: 1_700_000_000,
    };
    reg.upsert(&entry).unwrap();
    assert_eq!(reg.list().unwrap().len(), 1);
    assert_eq!(
        reg.find_by_root("/tmp/aikya").unwrap().unwrap().slug,
        "aikya"
    );
    assert_eq!(reg.remove_by_id_or_slug("aikya").unwrap(), 1);
    assert!(reg.list().unwrap().is_empty());
}
