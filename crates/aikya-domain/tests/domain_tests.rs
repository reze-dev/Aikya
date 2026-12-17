use aikya_domain::{
    all_builtin_templates, builtin_template, compute_milestone_progress, validate_dependency_dag,
    Approval, ApprovalDecision, ApprovalTargetType, Deliverable, DeliverableStatus,
    DependencyGraph, DependencyKind, DomainError, ExecutionStatus, GateContext, LifecycleEngine,
    LifecycleState, LifecycleTemplate, Manifest, Priority, ToolchainKind, TransitionKind, WorkItem,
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

#[test]
fn all_four_builtin_templates_parse_and_validate() {
    let templates = all_builtin_templates().expect("all built-in templates must validate");
    assert_eq!(templates.len(), BUILTIN_TEMPLATE_IDS.len());

    let sw = builtin_template("software-v1").unwrap();
    assert_eq!(sw.phases.len(), 11);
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
    assert!(sw.transitions.iter().any(|t| t.kind == TransitionKind::Backward));
    assert!(sw.transitions.iter().any(|t| t.kind == TransitionKind::Reopen));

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
fn invalid_forward_cycle_template_is_rejected() {
    let bad = r#"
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
    let err = LifecycleTemplate::from_toml_str(bad).unwrap_err();
    assert!(matches!(err, DomainError::InvalidTemplate { .. }));
}

#[test]
fn manifest_round_trip_and_unknown_field_rejection() {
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
}

#[test]
fn lifecycle_engine_enforces_deliverables_approvals_workflows_and_reopen() {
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

    // Blocked initially: missing project-charter deliverable and sponsor approval.
    let eval = LifecycleEngine::evaluate_transition(
        &sw,
        &state,
        "initiation-to-requirements",
        &GateContext::default(),
    )
    .unwrap();
    assert!(!eval.allowed);
    assert_eq!(eval.missing_deliverables, vec!["project-charter"]);
    assert!(eval.missing_approval);

    let deliv = Deliverable {
        id: "del-1".into(),
        key: "project-charter".into(),
        title: "Charter".into(),
        description: "Initial charter".into(),
        milestone_id: None,
        phase_id: "initiation".into(),
        status: DeliverableStatus::Accepted,
        evidence_uri: Some("docs/charter.md".into()),
        evidence_sha256: None,
        created_at: 100,
        updated_at: 110,
    };
    let approval = Approval {
        id: "app-1".into(),
        target_type: ApprovalTargetType::LifecycleTransition,
        target_id: "initiation-to-requirements".into(),
        decision: ApprovalDecision::Approved,
        actor: "lead".into(),
        rationale: "Scope clear".into(),
        created_at: 105,
        decided_at: Some(115),
    };
    let ctx = GateContext {
        deliverables: &[deliv],
        approvals: &[approval],
        ..GateContext::default()
    };

    let hist = LifecycleEngine::apply_transition(
        &sw,
        &mut state,
        "initiation-to-requirements",
        &ctx,
        "hist-1",
        "lead",
        "Approved charter",
        120,
    )
    .unwrap();
    assert_eq!(state.current_phase, "requirements");
    assert_eq!(hist.from_phase, "initiation");
    assert_eq!(hist.to_phase, "requirements");

    // Backward transition requires no deliverables or approvals.
    LifecycleEngine::apply_transition(
        &sw,
        &mut state,
        "requirements-back-to-initiation",
        &GateContext::default(),
        "hist-2",
        "lead",
        "Revise charter",
        130,
    )
    .unwrap();
    assert_eq!(state.current_phase, "initiation");

    // Workflow execution state machine check.
    let mut exec = WorkflowExecution {
        id: "wf-1".into(),
        workflow_kind: WorkflowKind::Test,
        toolchain: ToolchainKind::Rust,
        command_argv: vec!["cargo".into(), "test".into()],
        cwd: "/tmp/aikya".into(),
        status: ExecutionStatus::Running,
        exit_code: None,
        duration_ms: None,
        phase_id: Some("development".into()),
        work_item_id: None,
        output_excerpt: String::new(),
        started_at: 140,
        finished_at: None,
    };
    exec.complete(ExecutionStatus::Succeeded, Some(0), 25, 165, "ok".into())
        .unwrap();
    assert!(exec.status.is_terminal());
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

    // Cycle C -> A must fail.
    let cycle_err = graph
        .add_edge(WorkItemDependency {
            blocker_id: "C".into(),
            blocked_id: "A".into(),
            kind: DependencyKind::Blocks,
            created_at: 3,
        })
        .unwrap_err();
    assert!(matches!(cycle_err, DomainError::DependencyCycle(_)));

    // Self-loop must fail.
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
fn milestone_progress_computes_from_items_and_deliverables() {
    let items = vec![
        sample_work_item("1", "TSK-1", WorkItemKind::Task, WorkItemStatus::Done, None, Some("m1")),
        sample_work_item("2", "DEF-1", WorkItemKind::Defect, WorkItemStatus::Open, None, Some("m1")),
    ];
    let deliverables = vec![Deliverable {
        id: "d1".into(),
        key: "spec".into(),
        title: "Spec".into(),
        description: "".into(),
        milestone_id: Some("m1".into()),
        phase_id: "design".into(),
        status: DeliverableStatus::Accepted,
        evidence_uri: None,
        evidence_sha256: None,
        created_at: 1,
        updated_at: 2,
    }];
    let progress = compute_milestone_progress("m1", &items, &deliverables);
    assert_eq!(progress.total_items, 2);
    assert_eq!(progress.closed_items, 1);
    assert_eq!(progress.open_defects, 1);
    assert_eq!(progress.accepted_deliverables, 1);
    assert_eq!(progress.percent_complete, 66);
    assert!(!progress.ready_to_complete);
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
}
