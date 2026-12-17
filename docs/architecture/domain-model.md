# Domain Model Specification

This document defines the domain model for AIKYA in `aikya-domain`. It separates five state machines, specifies domain invariants, and enforces zero-I/O boundaries.

## Zero-I/O Crate Boundary

The `aikya-domain` crate executes pure business logic in memory. It never accesses filesystems, environment variables, system clocks, networks, or child processes.

- Forbidden dependencies in `aikya-domain`: `rusqlite`, `std::fs`, `std::process`, `std::net`, `tokio`, and `ratatui`.
- Permitted dependencies in `aikya-domain`: `serde`, `toml`, and `thiserror`.
- Time and actor inputs: callers pass RFC 3339 UTC timestamps and actor strings as explicit parameters.
- Serialization boundary: `aikya-domain` parses `.aikya.toml` and template TOML strings from `&str` inputs without reading disk paths.

```mermaid
flowchart LR
    CLI["aikya-cli"] --> STORE["aikya-store (SQLite)"]
    CLI --> ADAPTERS["aikya-adapters (Process and OS)"]
    STORE --> DOMAIN["aikya-domain (Zero I/O)"]
    ADAPTERS --> DOMAIN
```

## Five Separated State Machines

AIKYA forbids collapsing project lifecycle, work items, milestones, command runs, and audit approvals into one status field. Each dimension owns independent transitions and persistence rules.

| Dimension | Primary Types | Purpose | Owner Table |
|---|---|---|---|
| Lifecycle | `LifecycleState`, `PhaseId`, `TransitionId` | Tracks macro project phase inside a template | `project_state`, `lifecycle_history` |
| WorkItem | `WorkItem`, `WorkItemKind`, `WorkItemStatus` | Tracks engineering deliverables and DAG dependencies | `work_items`, `work_item_dependencies` |
| Milestone and Deliverable | `Milestone`, `Deliverable`, `MilestoneProgress` | Computes progress from linked items and evidence | `milestones`, `deliverables` |
| WorkflowExecution | `WorkflowExecution`, `WorkflowKind`, `ExecutionStatus` | Records synchronous toolchain runs and exit codes | `workflow_executions` |
| Approval and Audit | `Approval`, `ApprovalDecision`, `AuditEvent` | Enforces gate sign-off and append-only history | `approvals`, `audit_events` |

## 1. Lifecycle State Machine

The lifecycle state machine holds the active `template_id`, pinned `template_version`, and `current_phase`. Phase identifiers come exclusively from the active TOML template.

- `LifecycleState` records one singleton state per project workspace.
- Named transitions move `current_phase` along `forward`, `backward`, or `reopen` edges.
- `LifecycleEngine::evaluate_transition` returns a deterministic `LifecycleTransitionPlan` or a typed `DomainError`.
- Lifecycle state never mutates `WorkItem` or `Deliverable` statuses automatically.

## 2. WorkItem State Machine and Dependency DAG

`WorkItem` models five concrete engineering kinds (`WorkItemKind`) with one uniform six-state lifecycle (`WorkItemStatus`).

- Allowed `WorkItemKind` values: `requirement`, `epic`, `issue`, `task`, `defect`.
- Allowed `WorkItemStatus` values: `open`, `in_progress`, `blocked`, `in_review`, `done`, `cancelled`.
- Allowed `Priority` values: `p0`, `p1`, `p2`, `p3` (default `p2`).

```mermaid
stateDiagram-v2
    [*] --> open
    open --> in_progress
    open --> blocked
    open --> cancelled
    in_progress --> blocked
    in_progress --> in_review
    in_progress --> done
    in_progress --> open
    in_progress --> cancelled
    blocked --> open
    blocked --> in_progress
    blocked --> cancelled
    in_review --> done
    in_review --> in_progress
    in_review --> blocked
    in_review --> cancelled
    done --> open : reopen with rationale
    cancelled --> open : reopen with rationale
```

### WorkItem Transition and DAG Invariants

1. Require a non-empty `rationale` when reopening a `done` or `cancelled` item back to `open`.
2. Close `closed_at` only when entering `done` or `cancelled`, and clear `closed_at` on reopen.
3. Reject self-dependency edges where `blocker_id == blocked_id` with `DomainError::DependencyCycle`.
4. Run depth-first traversal over `blocks` edges in `DependencyGraph::validate_no_cycle` before inserting any edge.
5. Reject any dependency or `parent_id` edge that creates a cycle with `DomainError::DependencyCycle`.
6. Compute `work ready` items strictly as `open` items whose `blocks` predecessors are all `done` or `cancelled`.

## 3. Milestone and Deliverable State Machine

Milestones group work items and deliverables toward a verifiable target. Deliverables hold concrete artifacts and cryptographic evidence digests.

- Allowed `MilestoneStatus` values: `planned`, `active`, `completed`, `cancelled`.
- Allowed `DeliverableStatus` values: `pending`, `in_progress`, `submitted`, `accepted`, `rejected`.
- Allowed `Milestone` transitions: `planned -> active`, `active -> completed`, `active -> planned`, `planned|active -> cancelled`, and `completed|cancelled -> active`.
- Allowed `Deliverable` transitions: `pending` moves to `in_progress` or `submitted`. Next, `submitted` moves to `accepted` or `rejected`.
- Rejected or accepted deliverables return to `in_progress` or `submitted` when rework occurs.

### Computed Milestone Progress Invariant

`compute_milestone_progress` calculates `MilestoneProgress` dynamically from linked entities. Users never edit progress numbers manually.

- Count non-canceled linked `WorkItem` rows as work total, and count `done` rows as work complete.
- Count non-rejected linked `Deliverable` rows as deliverable total, and count `accepted` rows as deliverable complete.
- Compute `progress_percent` from `(work_complete + deliverable_complete) * 100 / (work_total + deliverable_total)`.
- Return `0` percent when total linked items and deliverables equal zero.
- If any linked deliverable lacks `accepted` status or an item remains open, reject milestone completion.
- If a gate requires evidence and `evidence_uri` is empty, reject `submitted -> accepted` transitions.

## 4. WorkflowExecution State Machine

`WorkflowExecution` captures each synchronous toolchain or task run executed through `aikya run` or `aikya task`.

- Allowed `WorkflowKind` values: `build`, `test`, `lint`, `format`, `check`, `doc`, `run`, `custom`.
- Allowed `ExecutionStatus` values: `running`, `succeeded`, `failed`, `timed_out`, `cancelled`.
- Stored command format: `command_argv` stores an explicit string vector, never a shell command string.
- Stored execution fields: `id`, `workflow_kind`, `toolchain`, `command_argv`, `cwd`, `status`, `exit_code`, `duration_ms`, `phase_id`, `work_item_id`, `started_at`, `finished_at`.
- Terminal immutability invariant: once a `WorkflowExecution` reaches `succeeded`, `failed`, `timed_out`, or `cancelled`, callers never update it again.

## 5. Approval and Audit State Machine

`Approval` records explicit authorization decisions for lifecycle transitions, deliverables, milestones, work items, or Untrusted Repository trust overrides.

- Allowed `ApprovalTargetType` values: `lifecycle_transition`, `deliverable`, `milestone`, `work_item`, `trust_policy`.
- Allowed `ApprovalDecision` values: `pending`, `approved`, `rejected`, `revoked`.
- `AuditEvent` fields: `seq`, `id`, `occurred_at`, `actor`, `action`, `entity_type`, `entity_id`, `from_state`, `to_state`, `rationale`, `payload_json`.
- Append-only invariant: `AuditEvent` records never change or delete after insertion.
- Atomic transaction invariant: every domain state change emits its matching `AuditEvent` inside the same database transaction.

## Committed Manifest Schema

`Manifest` defines the committed `.aikya.toml` project file with `#[serde(deny_unknown_fields)]`. It stores only declarative metadata and never stores executable shell commands, secrets, or machine-local absolute paths.

```toml
schema_version = 1

[project]
id = "01JEXAMPLE0000000000000001"
slug = "aikya"
name = "AIKYA"
description = "Workstation and lifecycle CLI."
default_branch = "main"

[lifecycle]
template = "software-v1"
template_version = 1
initial_phase = "initiation"

[toolchains]
primary = "rust"
enabled = ["rust", "python"]

[workspace]
layout = "auto"
notes_vault = ""
notes_subdir = ""

[export]
jsonl_path = ".aikya-export.jsonl"
docs_dir = "docs/generated"
```

### Manifest Validation Rules

1. Reject any `schema_version` other than `1` with `DomainError::UnsupportedSchemaVersion`.
2. Require `project.slug` to match `^[a-z0-9][a-z0-9_-]{0,63}$`.
3. Require `lifecycle.template_version >= 1` and a non-empty `lifecycle.template`.
4. Reject absolute paths or `..` traversal components in `export.jsonl_path`, `export.docs_dir`, and `workspace.notes_subdir`.
5. Validate `toolchains.primary` and `toolchains.enabled` against known toolchain identifiers (`rust`, `zig`, `go`, `cpp`, `python`).

## Typed Domain Errors

`DomainError` maps cleanly to stable CLI exit codes defined in [Rust CLI Specification](rust-cli.md).

| Error Variant | Trigger Condition | Exit Code |
|---|---|---:|
| `InvalidSchema` | Unknown `.aikya.toml` key, invalid slug, or malformed template TOML | 2 |
| `UnsupportedSchemaVersion` | `schema_version` does not equal `1` | 2 |
| `NotFound` | Missing phase, transition, work item, milestone, or deliverable | 3 |
| `InvalidTransition` | Disallowed state machine transition or wrong source phase | 6 |
| `GatePreconditionFailed` | Missing required deliverable, open blocking work item, or failed workflow | 6 |
| `ApprovalRequired` | Missing or unapproved `Approval` record for gated transition | 6 |
| `RationaleRequired` | Empty rationale on backward, reopen, or rejection transition | 6 |
| `DependencyCycle` | Self-loop or cyclic edge detected in `DependencyGraph` | 6 |
| `TemplateVersionMismatch` | `.aikya.toml` template or version differs from `.aikya.db` state | 6 |
