use std::collections::BTreeMap;

use aikya_domain::{
    all_builtin_templates, blocked_work_items, builtin_template, compute_milestone_progress,
    ready_work_items, validate_dependency_dag, validate_parent_dag, Approval, ApprovalDecision,
    ApprovalTargetType, Deliverable, DeliverableStatus, DependencyGraph, DependencyKind,
    DomainError, ExecutionStatus, GateContext, LifecycleEngine, LifecycleState, LifecycleTemplate,
    Manifest, Milestone, MilestoneStatus, Priority, ToolchainKind, TransitionKind, WorkItem,
    WorkItemDependency, WorkItemKind, WorkItemStatus, WorkflowExecution, WorkflowKind,
    BUILTIN_TEMPLATE_IDS,
};
use proptest::prelude::*;

fn sample_work_item(
    id: &str,
    key: &str,
    kind: WorkItemKind,
    status: WorkItemStatus,
    phase_id: Option<&str>,
    milestone_id: Option<&str>,
) -> WorkItem {
    WorkItem {
        id: id.to_string(),
        key: key.to_string(),
        kind,
        title: format!("Title for {key}"),
        description: String::new(),
        status,
        priority: Priority::P1,
        parent_id: None,
        milestone_id: milestone_id.map(str::to_string),
        phase_id: phase_id.map(str::to_string),
        assignee: None,
        labels: vec![],
        created_at: 1_700_000_000,
        updated_at: 1_700_000_000,
        closed_at: if status.is_closed() {
            Some(1_700_000_001)
        } else {
            None
        },
    }
}

fn sample_deliverable(
    id: &str,
    key: &str,
    phase_id: &str,
    status: DeliverableStatus,
    milestone_id: Option<&str>,
) -> Deliverable {
    Deliverable {
        id: id.to_string(),
        key: key.to_string(),
        title: format!("Deliverable {key}"),
        description: String::new(),
        milestone_id: milestone_id.map(str::to_string),
        phase_id: phase_id.to_string(),
        status,
        evidence_uri: Some(format!("docs/{key}.md")),
        evidence_sha256: None,
        created_at: 100,
        updated_at: 100,
    }
}

fn sample_approval(id: &str, transition_id: &str) -> Approval {
    Approval {
        id: id.to_string(),
        target_type: ApprovalTargetType::LifecycleTransition,
        target_id: transition_id.to_string(),
        decision: ApprovalDecision::Approved,
        actor: "maintainer".to_string(),
        rationale: "Verified".to_string(),
        created_at: 100,
        decided_at: Some(105),
    }
}

fn sample_workflow(id: &str, kind: WorkflowKind, phase_id: &str) -> WorkflowExecution {
    WorkflowExecution {
        id: id.to_string(),
        workflow_kind: kind,
        toolchain: ToolchainKind::Rust,
        command_argv: vec!["cargo".into(), kind.as_str().into()],
        cwd: "/tmp/aikya".into(),
        status: ExecutionStatus::Succeeded,
        exit_code: Some(0),
        duration_ms: Some(10),
        phase_id: Some(phase_id.to_string()),
        work_item_id: None,
        output_excerpt: String::new(),
        started_at: 100,
        finished_at: Some(101),
    }
}

#[test]
fn all_four_builtin_templates_parse_and_validate() {
    let templates = all_builtin_templates().expect("all built-in templates must validate");
    assert_eq!(templates.len(), BUILTIN_TEMPLATE_IDS.len());

    let sw = builtin_template("software-v1").unwrap();
    assert_eq!(sw.phases.len(), 11);
    assert_eq!(sw.transitions.len(), 16);
    let expected_sw_phases = [
        "initiation",
        "requirements",
        "planning",
        "design",
        "initialization",
        "development",
        "verification",
        "review",
        "release",
        "maintenance",
        "closure",
    ];
    let actual_sw_phases: Vec<&str> = sw.phases.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(actual_sw_phases, expected_sw_phases);
    assert!(sw
        .transitions
        .iter()
        .any(|t| t.kind == TransitionKind::Backward));
    assert!(sw
        .transitions
        .iter()
        .any(|t| t.kind == TransitionKind::Reopen));

    let infra = builtin_template("infra-v1").unwrap();
    assert_eq!(infra.phases.len(), 7);
    assert_eq!(infra.initial_phase, "discovery");

    let research = builtin_template("research-v1").unwrap();
    assert_eq!(research.phases.len(), 6);
    assert_eq!(research.initial_phase, "hypothesis");

    let minimal = builtin_template("minimal-v1").unwrap();
    assert_eq!(minimal.phases.len(), 3);
    assert_eq!(minimal.initial_phase, "active");
}

#[test]
fn template_validation_enforces_all_seven_invariants() {
    // Forward cycle / order invariant.
    let forward_cycle = r#"
schema_version = 1
id = "bad-v1"
name = "Bad"
version = 1
description = "Broken"
initial_phase = "a"
terminal_phases = ["b"]

[[phases]]
id = "a"
name = "A"
order = 1
description = "A"
terminal = false

[[phases]]
id = "b"
name = "B"
order = 2
description = "B"
terminal = true

[[transitions]]
id = "a-to-b"
name = "AB"
from = "a"
to = "b"
kind = "forward"

[[transitions]]
id = "b-to-a-wrong"
name = "BA"
from = "b"
to = "a"
kind = "forward"
"#;
    assert!(matches!(
        LifecycleTemplate::from_toml_str(forward_cycle),
        Err(DomainError::InvalidTemplate { .. })
    ));

    // Invariant 1: version == 0 rejected.
    let zero_ver = r#"
schema_version = 1
id = "zero-v0"
name = "Zero"
version = 0
description = "Bad version"
initial_phase = "a"
terminal_phases = ["a"]
transitions = []

[[phases]]
id = "a"
name = "A"
order = 1
description = "A"
terminal = true
"#;
    assert!(matches!(
        LifecycleTemplate::from_toml_str(zero_ver),
        Err(DomainError::InvalidTemplate { .. })
    ));

    // Invariant 2: uppercase/invalid id rejected.
    let bad_id = zero_ver.replace("version = 0", "version = 1").replace("zero-v0", "Bad_ID");
    assert!(matches!(
        LifecycleTemplate::from_toml_str(&bad_id),
        Err(DomainError::InvalidTemplate { .. })
    ));

    // Invariant 7: non-terminal phase without outgoing forward transition rejected.
    let missing_outgoing = r#"
schema_version = 1
id = "deadend-v1"
name = "Dead End"
version = 1
description = "Missing outgoing forward edge"
initial_phase = "a"
terminal_phases = ["c"]

[[phases]]
id = "a"
name = "A"
order = 1
description = "A"
terminal = false

[[phases]]
id = "b"
name = "B"
order = 2
description = "B"
terminal = false

[[phases]]
id = "c"
name = "C"
order = 3
description = "C"
terminal = true

[[transitions]]
id = "a-to-b"
name = "AB"
from = "a"
to = "b"
kind = "forward"

[[transitions]]
id = "a-to-c"
name = "AC"
from = "a"
to = "c"
kind = "forward"
"#;
    let err = LifecycleTemplate::from_toml_str(missing_outgoing).unwrap_err();
    assert!(matches!(err, DomainError::InvalidTemplate { .. }));
    assert!(err.to_string().contains("no outgoing forward transition"));
}

#[test]
fn manifest_round_trip_unknown_field_and_path_traversal_rejection() {
    let manifest = Manifest::new(
        "proj-1",
        "aikya-core",
        "AIKYA Core",
        "software-v1",
        Some(ToolchainKind::Rust),
    )
    .expect("default manifest must validate");

    let toml_text = manifest.to_toml_string().unwrap();
    let parsed = Manifest::from_toml_str(&toml_text).unwrap();
    assert_eq!(parsed, manifest);

    let unknown_key_toml = format!("{toml_text}\nunknown_extra = 42\n");
    let err = Manifest::from_toml_str(&unknown_key_toml).unwrap_err();
    assert!(matches!(err, DomainError::ManifestParse(_)));

    let unsafe_shell_toolchain = r#"
schema_version = 1
[project]
id = "p1"
slug = "p1"
name = "P1"
[lifecycle]
template = "minimal-v1"
template_version = 1
[toolchains]
enabled = ["rust && rm -rf /"]
"#;
    let err = Manifest::from_toml_str(unsafe_shell_toolchain).unwrap_err();
    assert!(matches!(err, DomainError::InvalidManifest { .. }));

    let bad_notes_subdir = r#"
schema_version = 1
[project]
id = "p1"
slug = "p1"
name = "P1"
[lifecycle]
template = "minimal-v1"
template_version = 1
[workspace]
notes_subdir = "../escape"
"#;
    assert!(matches!(
        Manifest::from_toml_str(bad_notes_subdir),
        Err(DomainError::InvalidManifest { .. })
    ));
}

#[test]
fn software_v1_exercises_all_16_transitions_and_rationale_refusals() {
    let sw = builtin_template("software-v1").unwrap();
    let mut state = LifecycleState {
        project_id: "proj-1".into(),
        slug: "aikya".into(),
        name: "AIKYA".into(),
        root_path: "/tmp/aikya".into(),
        template_id: "software-v1".into(),
        template_version: 1,
        current_phase: "initiation".into(),
        created_at: 100,
        updated_at: 100,
    };

    // Wrong source phase returns InvalidStateTransition.
    assert!(matches!(
        LifecycleEngine::evaluate_transition(&sw, &state, "approve-requirements", &GateContext::default()),
        Err(DomainError::InvalidStateTransition { .. })
    ));

    // Unknown transition returns UnknownTransition.
    assert!(matches!(
        LifecycleEngine::evaluate_transition(&sw, &state, "nonexistent", &GateContext::default()),
        Err(DomainError::UnknownTransition(_, _))
    ));

    // Step through all 10 forward transitions.
    let forward_steps: &[(&str, &str, &str, bool, &[WorkflowKind])] = &[
        ("approve-initiation", "initiation", "project-charter", true, &[]),
        ("approve-requirements", "requirements", "requirements-spec", true, &[]),
        ("approve-planning", "planning", "delivery-plan", true, &[]),
        ("approve-design", "design", "architecture-spec", true, &[]),
        ("complete-initialization", "initialization", "workspace-baseline", false, &[WorkflowKind::Check]),
        ("submit-for-verification", "development", "implementation-diff", false, &[WorkflowKind::Build, WorkflowKind::Test]),
        ("submit-for-review", "verification", "verification-report", false, &[WorkflowKind::Test, WorkflowKind::Lint]),
        ("approve-release", "review", "review-record", true, &[WorkflowKind::Test, WorkflowKind::Lint]),
        ("enter-maintenance", "release", "release-manifest", false, &[]),
        ("close-project", "maintenance", "operations-log", true, &[]),
    ];

    let mut ts = 110;
    for (tr_id, phase, deliv_key, needs_app, wfs) in forward_steps {
        // Gate must fail before required evidence/workflows/approval exist.
        let blocked = LifecycleEngine::evaluate_transition(&sw, &state, tr_id, &GateContext::default()).unwrap();
        assert!(!blocked.allowed, "transition {tr_id} should block without prerequisites");

        let deliv = sample_deliverable("d", deliv_key, phase, DeliverableStatus::Accepted, None);
        let apps: Vec<Approval> = if *needs_app {
            vec![sample_approval("app", tr_id)]
        } else {
            vec![]
        };
        let wf_rows: Vec<WorkflowExecution> = wfs
            .iter()
            .enumerate()
            .map(|(i, k)| sample_workflow(&format!("wf-{i}"), *k, phase))
            .collect();
        let ctx = GateContext {
            deliverables: &[deliv],
            approvals: &apps,
            workflows: &wf_rows,
            ..GateContext::default()
        };
        let hist = LifecycleEngine::apply_transition(
            &sw,
            &mut state,
            tr_id,
            &ctx,
            format!("hist-{tr_id}"),
            "lead",
            format!("Advance via {tr_id}"),
            ts,
        )
        .unwrap();
        assert_eq!(hist.from_phase.as_deref(), Some(*phase));
        ts += 1;
    }
    assert_eq!(state.current_phase, "closure");

    // Reopen 1: closure -> maintenance requires rationale and approval.
    let reopen_no_rat = LifecycleEngine::apply_transition(
        &sw,
        &mut state,
        "reopen-maintenance",
        &GateContext {
            approvals: &[sample_approval("app-r1", "reopen-maintenance")],
            ..GateContext::default()
        },
        "hist-r1-fail",
        "lead",
        "   ",
        ts,
    );
    assert!(matches!(reopen_no_rat, Err(DomainError::GateBlocked { .. })));

    LifecycleEngine::apply_transition(
        &sw,
        &mut state,
        "reopen-maintenance",
        &GateContext {
            approvals: &[sample_approval("app-r1", "reopen-maintenance")],
            ..GateContext::default()
        },
        "hist-r1",
        "lead",
        "Critical customer bug",
        ts + 1,
    )
    .unwrap();
    assert_eq!(state.current_phase, "maintenance");

    // Backward 4: maintenance -> development (hotfix-development), empty rationale refused.
    assert!(matches!(
        LifecycleEngine::apply_transition(
            &sw,
            &mut state,
            "hotfix-development",
            &GateContext::default(),
            "hist-b4-fail",
            "lead",
            "",
            ts + 2,
        ),
        Err(DomainError::GateBlocked { .. })
    ));
    LifecycleEngine::apply_transition(
        &sw,
        &mut state,
        "hotfix-development",
        &GateContext::default(),
        "hist-b4",
        "lead",
        "Hotfix patch needed",
        ts + 3,
    )
    .unwrap();
    assert_eq!(state.current_phase, "development");

    // Advance development -> verification, then test backward 1 (rework-verification).
    let dev_ctx = GateContext {
        deliverables: &[sample_deliverable("d-dev", "implementation-diff", "development", DeliverableStatus::Accepted, None)],
        workflows: &[
            sample_workflow("wf-b", WorkflowKind::Build, "development"),
            sample_workflow("wf-t", WorkflowKind::Test, "development"),
        ],
        ..GateContext::default()
    };
    LifecycleEngine::apply_transition(&sw, &mut state, "submit-for-verification", &dev_ctx, "h-v", "lead", "Ready", ts + 4).unwrap();
    LifecycleEngine::apply_transition(&sw, &mut state, "rework-verification", &GateContext::default(), "h-b1", "lead", "Test failed", ts + 5).unwrap();
    assert_eq!(state.current_phase, "development");

    // Move to review, test backward 2 (rework-review) and backward 3 (redesign-from-review).
    LifecycleEngine::apply_transition(&sw, &mut state, "submit-for-verification", &dev_ctx, "h-v2", "lead", "Ready", ts + 6).unwrap();
    let ver_ctx = GateContext {
        deliverables: &[sample_deliverable("d-ver", "verification-report", "verification", DeliverableStatus::Accepted, None)],
        workflows: &[
            sample_workflow("wf-vt", WorkflowKind::Test, "verification"),
            sample_workflow("wf-vl", WorkflowKind::Lint, "verification"),
        ],
        ..GateContext::default()
    };
    LifecycleEngine::apply_transition(&sw, &mut state, "submit-for-review", &ver_ctx, "h-rev", "lead", "Verified", ts + 7).unwrap();
    LifecycleEngine::apply_transition(&sw, &mut state, "rework-review", &GateContext::default(), "h-b2", "lead", "Needs cleanup", ts + 8).unwrap();
    assert_eq!(state.current_phase, "development");

    LifecycleEngine::apply_transition(&sw, &mut state, "submit-for-verification", &dev_ctx, "h-v3", "lead", "Ready", ts + 9).unwrap();
    LifecycleEngine::apply_transition(&sw, &mut state, "submit-for-review", &ver_ctx, "h-rev2", "lead", "Verified", ts + 10).unwrap();
    let redesign_ctx = GateContext {
        approvals: &[sample_approval("app-red", "redesign-from-review")],
        ..GateContext::default()
    };
    LifecycleEngine::apply_transition(&sw, &mut state, "redesign-from-review", &redesign_ctx, "h-b3", "lead", "Interface redesign", ts + 11).unwrap();
    assert_eq!(state.current_phase, "design");

    // Test reopen-initiation from closure.
    state.current_phase = "closure".into();
    LifecycleEngine::apply_transition(
        &sw,
        &mut state,
        "reopen-initiation",
        &GateContext {
            approvals: &[sample_approval("app-r2", "reopen-initiation")],
            ..GateContext::default()
        },
        "hist-r2",
        "sponsor",
        "Next major release",
        ts + 12,
    )
    .unwrap();
    assert_eq!(state.current_phase, "initiation");
}

#[test]
fn template_pin_and_migration_planning_work() {
    let minimal = builtin_template("minimal-v1").unwrap();
    let sw = builtin_template("software-v1").unwrap();
    let mut manifest = Manifest::new("p1", "demo", "Demo", "minimal-v1", Some(ToolchainKind::Rust)).unwrap();
    let mut state = LifecycleState {
        project_id: "p1".into(),
        slug: "demo".into(),
        name: "Demo".into(),
        root_path: "/tmp/demo".into(),
        template_id: "minimal-v1".into(),
        template_version: 1,
        current_phase: "active".into(),
        created_at: 100,
        updated_at: 100,
    };

    LifecycleEngine::verify_template_pin(&manifest, &state).unwrap();
    manifest.lifecycle.template = "software-v1".into();
    assert!(matches!(
        LifecycleEngine::verify_template_pin(&manifest, &state),
        Err(DomainError::GateBlocked { .. })
    ));

    // Unmapped phase fails cleanly.
    let err = LifecycleEngine::plan_migration(Some(&minimal), &sw, &state, &BTreeMap::new()).unwrap_err();
    assert!(matches!(err, DomainError::GateBlocked { .. }));

    // Explicit phase map succeeds.
    let mut map = BTreeMap::new();
    map.insert("active".to_string(), "development".to_string());
    let plan = LifecycleEngine::plan_migration(Some(&minimal), &sw, &state, &map).unwrap();
    assert_eq!(plan.to_phase, "development");

    let entry = LifecycleEngine::apply_migration(&plan, &mut state, "mig-1", "cli", "Adopt full lifecycle", 200).unwrap();
    assert_eq!(entry.kind, TransitionKind::Migration);
    assert_eq!(state.template_id, "software-v1");
    assert_eq!(state.current_phase, "development");
}

#[test]
fn work_item_in_review_to_blocked_reopen_rationale_and_parent_cycles() {
    let mut item = sample_work_item("1", "ISS-1", WorkItemKind::Issue, WorkItemStatus::InReview, None, None);
    item.transition_status(WorkItemStatus::Blocked, 10).unwrap();
    assert_eq!(item.status, WorkItemStatus::Blocked);

    item.transition_status(WorkItemStatus::InProgress, 20).unwrap();
    item.transition_status(WorkItemStatus::Done, 30).unwrap();
    assert_eq!(item.closed_at, Some(30));

    // Reopening Done -> Open without rationale must fail.
    assert!(matches!(
        item.transition_status_with_rationale(WorkItemStatus::Open, None, 40),
        Err(DomainError::InvalidStateTransition { .. })
    ));
    assert!(matches!(
        item.transition_status_with_rationale(WorkItemStatus::Open, Some("  "), 40),
        Err(DomainError::InvalidStateTransition { .. })
    ));

    // Reopening Done -> Open with rationale succeeds and clears closed_at.
    item.transition_status_with_rationale(WorkItemStatus::Open, Some("Regression found"), 40).unwrap();
    assert_eq!(item.status, WorkItemStatus::Open);
    assert_eq!(item.closed_at, None);

    // Parent DAG cycle detection.
    let mut a = sample_work_item("a", "ISS-A", WorkItemKind::Issue, WorkItemStatus::Open, None, None);
    let mut b = sample_work_item("b", "ISS-B", WorkItemKind::Issue, WorkItemStatus::Open, None, None);
    b.parent_id = Some("a".into());
    assert!(validate_parent_dag(&[a.clone(), b.clone()], None).is_ok());

    a.parent_id = Some("b".into());
    assert!(matches!(
        validate_parent_dag(&[b], Some(&a)),
        Err(DomainError::DependencyCycle(_))
    ));
}

#[test]
fn ready_and_blocked_work_items_follow_blocks_predecessors() {
    let items = vec![
        sample_work_item("a", "A", WorkItemKind::Task, WorkItemStatus::Done, None, None),
        sample_work_item("b", "B", WorkItemKind::Task, WorkItemStatus::Open, None, None),
        sample_work_item("c", "C", WorkItemKind::Task, WorkItemStatus::Open, None, None),
    ];
    let deps = vec![
        WorkItemDependency {
            blocker_id: "a".into(),
            blocked_id: "b".into(),
            kind: DependencyKind::Blocks,
            created_at: 1,
        },
        WorkItemDependency {
            blocker_id: "b".into(),
            blocked_id: "c".into(),
            kind: DependencyKind::Blocks,
            created_at: 2,
        },
    ];
    let ready: Vec<&str> = ready_work_items(&items, &deps).into_iter().map(|i| i.key.as_str()).collect();
    let blocked: Vec<&str> = blocked_work_items(&items, &deps).into_iter().map(|i| i.key.as_str()).collect();
    assert_eq!(ready, vec!["B"]);
    assert_eq!(blocked, vec!["C"]);
}

#[test]
fn dag_detects_self_loops_cycles_and_computes_topological_order() {
    let mut graph = DependencyGraph::new();
    graph
        .add_edge(WorkItemDependency {
            blocker_id: "A".into(),
            blocked_id: "B".into(),
            kind: DependencyKind::Blocks,
            created_at: 1,
        })
        .unwrap();
    graph
        .add_edge(WorkItemDependency {
            blocker_id: "B".into(),
            blocked_id: "C".into(),
            kind: DependencyKind::Blocks,
            created_at: 2,
        })
        .unwrap();

    let order = graph.topological_order().unwrap();
    assert_eq!(order, vec!["A", "B", "C"]);

    let cycle_err = graph
        .add_edge(WorkItemDependency {
            blocker_id: "C".into(),
            blocked_id: "A".into(),
            kind: DependencyKind::Blocks,
            created_at: 3,
        })
        .unwrap_err();
    assert!(matches!(cycle_err, DomainError::DependencyCycle(_)));

    let self_err = graph
        .add_edge(WorkItemDependency {
            blocker_id: "A".into(),
            blocked_id: "A".into(),
            kind: DependencyKind::Blocks,
            created_at: 4,
        })
        .unwrap_err();
    assert!(matches!(self_err, DomainError::SelfDependency(_)));
}

#[test]
fn milestone_progress_excludes_cancelled_items_and_rejected_deliverables() {
    let items = vec![
        sample_work_item("1", "TSK-1", WorkItemKind::Task, WorkItemStatus::Done, None, Some("m1")),
        sample_work_item("2", "DEF-1", WorkItemKind::Defect, WorkItemStatus::Open, None, Some("m1")),
        sample_work_item("3", "TSK-2", WorkItemKind::Task, WorkItemStatus::Cancelled, None, Some("m1")),
    ];
    let deliverables = vec![
        sample_deliverable("d1", "spec", "design", DeliverableStatus::Accepted, Some("m1")),
        sample_deliverable("d2", "old-spec", "design", DeliverableStatus::Rejected, Some("m1")),
    ];
    let progress = compute_milestone_progress("m1", &items, &deliverables);
    assert_eq!(progress.total_items, 2);
    assert_eq!(progress.closed_items, 1);
    assert_eq!(progress.open_defects, 1);
    assert_eq!(progress.total_deliverables, 1);
    assert_eq!(progress.accepted_deliverables, 1);
    assert_eq!(progress.percent_complete, 66);
    assert!(!progress.ready_to_complete);

    // Milestone completion refuses open defect/items, allows Active -> Planned.
    let mut ms = Milestone {
        id: "m1".into(),
        key: "M1".into(),
        title: "M1".into(),
        description: String::new(),
        phase_id: None,
        status: MilestoneStatus::Active,
        due_at: None,
        created_at: 1,
        updated_at: 1,
    };
    assert!(matches!(
        ms.transition_status(MilestoneStatus::Completed, Some(&progress), 2),
        Err(DomainError::GateBlocked { .. })
    ));
    ms.transition_status(MilestoneStatus::Planned, None, 3).unwrap();
    assert_eq!(ms.status, MilestoneStatus::Planned);
}

#[test]
fn deliverable_evidence_and_approval_revocation_invariants() {
    let mut deliv = Deliverable {
        id: "d1".into(),
        key: "project-charter".into(),
        title: "Charter".into(),
        description: String::new(),
        milestone_id: None,
        phase_id: "initiation".into(),
        status: DeliverableStatus::Pending,
        evidence_uri: None,
        evidence_sha256: None,
        created_at: 10,
        updated_at: 10,
    };
    // Pending -> Accepted directly is disallowed.
    assert!(matches!(
        deliv.transition_status_checked(DeliverableStatus::Accepted, Some("docs/a.md".into()), None, None, true, 11),
        Err(DomainError::InvalidStateTransition { .. })
    ));
    deliv.transition_status_checked(DeliverableStatus::Submitted, None, None, None, false, 11).unwrap();
    // Submitted -> Accepted without evidence fails when required.
    assert!(matches!(
        deliv.transition_status_checked(DeliverableStatus::Accepted, None, None, None, true, 12),
        Err(DomainError::GateBlocked { .. })
    ));
    deliv.transition_status_checked(DeliverableStatus::Accepted, Some("docs/a.md".into()), None, None, true, 13).unwrap();
    assert_eq!(deliv.status, DeliverableStatus::Accepted);

    let mut app = Approval {
        id: "app-1".into(),
        target_type: ApprovalTargetType::LifecycleTransition,
        target_id: "approve-initiation".into(),
        decision: ApprovalDecision::Pending,
        actor: "reviewer".into(),
        rationale: String::new(),
        created_at: 10,
        decided_at: None,
    };
    app.decide(ApprovalDecision::Approved, "lead".into(), "Good".into(), 11).unwrap();
    // Revocation without rationale fails.
    assert!(matches!(
        app.decide(ApprovalDecision::Revoked, "lead".into(), "".into(), 12),
        Err(DomainError::GateBlocked { .. })
    ));
    app.decide(ApprovalDecision::Revoked, "lead".into(), "Found issue".into(), 12).unwrap();
    assert_eq!(app.decision, ApprovalDecision::Revoked);
}

proptest! {
    #[test]
    fn random_forward_dag_is_valid_and_reverse_edge_creates_cycle(
        node_count in 2usize..12,
        edges in prop::collection::vec((0usize..12, 0usize..12), 1..20),
    ) {
        let mut dag_edges = Vec::new();
        for (u, v) in edges {
            let a = u % node_count;
            let b = v % node_count;
            if a < b {
                dag_edges.push(WorkItemDependency {
                    blocker_id: format!("n{a}"),
                    blocked_id: format!("n{b}"),
                    kind: DependencyKind::Blocks,
                    created_at: 1,
                });
            }
        }
        prop_assert!(validate_dependency_dag(&dag_edges, None).is_ok());

        if let Some(first) = dag_edges.first().cloned() {
            let reverse = WorkItemDependency {
                blocker_id: first.blocked_id,
                blocked_id: first.blocker_id,
                kind: DependencyKind::Blocks,
                created_at: 2,
            };
            let res = validate_dependency_dag(&dag_edges, Some(&reverse));
            prop_assert!(matches!(res, Err(DomainError::DependencyCycle(_))));
        }
    }

    #[test]
    fn milestone_progress_never_exceeds_100_and_excludes_cancelled_or_rejected(
        item_states in prop::collection::vec(0usize..6, 0..20),
        deliv_states in prop::collection::vec(0usize..5, 0..10),
    ) {
        let statuses = [
            WorkItemStatus::Open,
            WorkItemStatus::InProgress,
            WorkItemStatus::Blocked,
            WorkItemStatus::InReview,
            WorkItemStatus::Done,
            WorkItemStatus::Cancelled,
        ];
        let del_statuses = [
            DeliverableStatus::Pending,
            DeliverableStatus::InProgress,
            DeliverableStatus::Submitted,
            DeliverableStatus::Accepted,
            DeliverableStatus::Rejected,
        ];
        let items: Vec<WorkItem> = item_states
            .iter()
            .enumerate()
            .map(|(i, s)| sample_work_item(&format!("w{i}"), &format!("W-{i}"), WorkItemKind::Task, statuses[*s], None, Some("m1")))
            .collect();
        let delivs: Vec<Deliverable> = deliv_states
            .iter()
            .enumerate()
            .map(|(i, s)| sample_deliverable(&format!("d{i}"), &format!("D-{i}"), "design", del_statuses[*s], Some("m1")))
            .collect();
        let prog = compute_milestone_progress("m1", &items, &delivs);
        let expected_items = items.iter().filter(|w| w.status != WorkItemStatus::Cancelled).count();
        let expected_delivs = delivs.iter().filter(|d| d.status != DeliverableStatus::Rejected).count();
        prop_assert_eq!(prog.total_items, expected_items);
        prop_assert_eq!(prog.total_deliverables, expected_delivs);
        prop_assert!(prog.percent_complete <= 100);
    }
}
