# Lifecycle Engine Specification

This document defines the data-driven TOML lifecycle template engine in `aikya-domain`. It covers template schema, standard templates, transition gates, reopen paths, and explicit version migration.

## Data-Driven TOML Template Engine

AIKYA ships four built-in templates under `templates/` and loads custom templates from TOML schema v1. Every template file passes pure structural validation before any project uses it.

```toml
schema_version = 1
id = "software-v1"
name = "Software Engineering Lifecycle"
version = 1
description = "Eleven-phase software delivery lifecycle with gates and reopen transitions."
initial_phase = "initiation"
terminal_phases = ["closure"]

[[phases]]
id = "initiation"
name = "Initiation"
order = 1
description = "Define project scope, ownership, and charter."
required_deliverables = ["project-charter"]
terminal = false

[[transitions]]
id = "approve-initiation"
name = "Approve Initiation"
from = "initiation"
to = "requirements"
kind = "forward"
requires_approval = true
approval_role = "maintainer"
required_deliverables = ["project-charter"]
required_work_items_closed = false
min_passed_workflows = []
description = "Advance from Initiation to Requirements."
```

### Template Structural Invariants

1. Verify `schema_version == 1` and `version >= 1`.
2. Verify `id` matches `^[a-z0-9][a-z0-9_-]{0,63}$`.
3. Verify every `phases[].id` is unique and non-empty.
4. Verify `initial_phase` exists in `phases`.
5. Verify every entry in `terminal_phases` exists in `phases` and has `terminal = true`.
6. Verify every `transitions[].id` is unique and references valid `from` and `to` phase identifiers.
7. Verify every non-terminal phase has at least one outgoing `forward` transition.

## Built-In Lifecycle Templates

### 1. `software-v1` (Eleven Phases)

`software-v1` models full software engineering delivery from initiation through closure.

```mermaid
flowchart LR
    P1["1. initiation"] --> P2["2. requirements"]
    P2 --> P3["3. planning"]
    P3 --> P4["4. design"]
    P4 --> P5["5. initialization"]
    P5 --> P6["6. development"]
    P6 --> P7["7. verification"]
    P7 --> P8["8. review"]
    P8 --> P9["9. release"]
    P9 --> P10["10. maintenance"]
    P10 --> P11["11. closure"]
    P7 -. backward .-> P6
    P8 -. backward .-> P6
    P8 -. backward .-> P4
    P10 -. backward .-> P6
    P11 -. reopen .-> P10
    P11 -. reopen .-> P1
```

| Order | Phase ID | Name | Required Deliverables | Terminal |
|---:|---|---|---|---:|
| 1 | `initiation` | Initiation | `project-charter` | `false` |
| 2 | `requirements` | Requirements | `requirements-spec` | `false` |
| 3 | `planning` | Planning | `delivery-plan` | `false` |
| 4 | `design` | Design | `architecture-spec` | `false` |
| 5 | `initialization` | Initialization | `workspace-baseline` | `false` |
| 6 | `development` | Development | `implementation-diff` | `false` |
| 7 | `verification` | Verification | `verification-report` | `false` |
| 8 | `review` | Review | `review-record` | `false` |
| 9 | `release` | Release | `release-manifest` | `false` |
| 10 | `maintenance` | Maintenance | `operations-log` | `false` |
| 11 | `closure` | Closure | `closure-summary` | `true` |

#### `software-v1` Named Transitions

| Transition ID | From | To | Kind | Approval | Min Workflows |
|---|---|---|---|---:|---|
| `approve-initiation` | `initiation` | `requirements` | `forward` | `true` | `[]` |
| `approve-requirements` | `requirements` | `planning` | `forward` | `true` | `[]` |
| `approve-planning` | `planning` | `design` | `forward` | `true` | `[]` |
| `approve-design` | `design` | `initialization` | `forward` | `true` | `[]` |
| `complete-initialization` | `initialization` | `development` | `forward` | `false` | `["check"]` |
| `submit-for-verification` | `development` | `verification` | `forward` | `false` | `["build", "test"]` |
| `submit-for-review` | `verification` | `review` | `forward` | `false` | `["test", "lint"]` |
| `approve-release` | `review` | `release` | `forward` | `true` | `["test", "lint"]` |
| `enter-maintenance` | `release` | `maintenance` | `forward` | `false` | `[]` |
| `close-project` | `maintenance` | `closure` | `forward` | `true` | `[]` |
| `rework-verification` | `verification` | `development` | `backward` | `false` | `[]` |
| `rework-review` | `review` | `development` | `backward` | `false` | `[]` |
| `redesign-from-review` | `review` | `design` | `backward` | `true` | `[]` |
| `hotfix-development` | `maintenance` | `development` | `backward` | `false` | `[]` |
| `reopen-maintenance` | `closure` | `maintenance` | `reopen` | `true` | `[]` |
| `reopen-initiation` | `closure` | `initiation` | `reopen` | `true` | `[]` |

### 2. `infra-v1` (Seven Phases)

`infra-v1` models infrastructure and platform operations without software build assumptions.

| Order | Phase ID | Name | Forward Next | Backward / Reopen |
|---:|---|---|---|---|
| 1 | `discovery` | Discovery | `architecture` | `—` |
| 2 | `architecture` | Architecture | `provisioning` | `discovery` |
| 3 | `provisioning` | Provisioning | `hardening` | `architecture` |
| 4 | `hardening` | Hardening | `validation` | `provisioning` |
| 5 | `validation` | Validation | `operation` | `provisioning`, `hardening` |
| 6 | `operation` | Operation | `decommission` | `provisioning` |
| 7 | `decommission` | Decommission | `—` | `reopen -> operation` |

### 3. `research-v1` (Six Phases)

`research-v1` models exploratory spikes, prototypes, and technical investigations.

| Order | Phase ID | Name | Forward Next | Backward / Reopen |
|---:|---|---|---|---|
| 1 | `hypothesis` | Hypothesis | `exploration` | `—` |
| 2 | `exploration` | Exploration | `experiment` | `hypothesis` |
| 3 | `experiment` | Experiment | `analysis` | `exploration` |
| 4 | `analysis` | Analysis | `synthesis` | `experiment` |
| 5 | `synthesis` | Synthesis | `archived` | `experiment` |
| 6 | `archived` | Archived | `—` | `reopen -> hypothesis` |

### 4. `minimal-v1` (Three Phases)

`minimal-v1` models small utilities or scripts that need lightweight tracking.

| Order | Phase ID | Name | Forward Next | Backward / Reopen |
|---:|---|---|---|---|
| 1 | `active` | Active | `completed` | `paused` |
| 2 | `paused` | Paused | `active` | `active` |
| 3 | `completed` | Completed | `—` | `reopen -> active` |

## Gate and Precondition Evaluation

`LifecycleEngine::evaluate_transition` executes a pure check sequence using `LifecycleEvaluationContext`.

1. Verify that the requested `transition_id` exists in the pinned template.
2. Verify that `transition.from` equals `project_state.current_phase`.
3. If `transition.kind` is `backward` or `reopen`, require a non-empty `rationale` string.
4. For every key in `transition.required_deliverables`, verify a linked deliverable has status `accepted`.
5. If `transition.required_work_items_closed` is `true`, verify zero work items in `current_phase` remain outside `done` or `cancelled`.
6. For every workflow kind in `transition.min_passed_workflows`, verify a `WorkflowExecution` in `current_phase` holds `status = succeeded`.
7. If `transition.requires_approval` is `true`, verify an `approved` `Approval` record for `transition_id` or an inline approval decision.
8. Return a `LifecycleTransitionPlan` containing the target phase, transition metadata, and `AuditEvent` fields.

If any gate fails, `aikya lifecycle advance` returns exit code `6` with the exact failing precondition details.

## Backward and Reopen Transitions

AIKYA treats rework and post-closure reactivation as normal engineering events, never as hidden database edits.

- `backward` transitions move from a later phase (`verification`, `review`, `maintenance`) back to an earlier phase (`development`, `design`).
- `reopen` transitions move from a terminal phase (`closure`, `decommission`, `archived`, `completed`) into an active phase.
- Both `backward` and `reopen` transitions require a non-empty `rationale` recorded in `lifecycle_history` and `audit_events`.
- `aikya lifecycle history` displays all forward, backward, reopen, and migration events in chronological order.

## Version Pinning and Explicit Migration

Every project pins `lifecycle.template` and `lifecycle.template_version` in `.aikya.toml`. SQLite stores the active pin inside `project_state`.

### Mismatch Detection

1. Open `.aikya.toml` and read `lifecycle.template` and `lifecycle.template_version`.
2. Open `.aikya.db` and read `project_state.template_id` and `project_state.template_version`.
3. If the two pairs differ, permit read-only queries and refuse lifecycle advances with exit code `6`.
4. Instruct the user to run `aikya lifecycle migrate` explicitly.

### Explicit Migration Procedure

1. Run `aikya lifecycle migrate --to <template>@<version> --map <old>=<new> --dry-run` to preview phase mapping.
2. Verify that `current_phase` in `.aikya.db` maps cleanly to a phase in the target template.
3. Run `aikya lifecycle migrate --to <template>@<version> --map <old>=<new>` without `--dry-run`.
4. Inside one SQLite transaction, update `project_state`, insert a `migration` row into `lifecycle_history`, and append an `AuditEvent`.
5. After the database commit succeeds, update `lifecycle.template` and `lifecycle.template_version` in `.aikya.toml` atomically.
