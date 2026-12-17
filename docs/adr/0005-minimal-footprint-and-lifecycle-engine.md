# ADR 0005: Minimal Two-File Project Footprint and Data-Driven Lifecycle Engine

Status: Accepted (2026-12-18)

## Context and Decision

AIKYA tracks project engineering state with a two-file per-project footprint and a zero-clutter repository default.

1. **Project Manifest** (`.aikya.toml`): A committed TOML file storing project metadata, pinned **Lifecycle Template** identity, declarative toolchain hints, and workspace settings.
2. **Project Database** (`.aikya.db`): A gitignored embedded SQLite database (`rusqlite`) enabling `PRAGMA journal_mode = WAL` and `PRAGMA foreign_keys = ON`.

Companion WAL files (`.aikya.db-wal` and `.aikya.db-shm`) remain gitignored beside `.aikya.db`.

AIKYA generates zero Markdown status files, JSON dumps, or tracking directories in repositories by default. Users produce **Export Artifact** files only through explicit `aikya export` (default `.aikya-export.jsonl`) or `aikya doc render` commands.

A user-level **Cross-Project Index** under `$XDG_STATE_HOME/aikya/` indexes known projects outside individual repository trees.

## Five Separated Domain State Dimensions

The `aikya-domain` and `aikya-store` crates isolate project state into five independent dimensions:

1. **Lifecycle**: Tracks the active **Lifecycle Phase** and transition log independently from individual item states.
2. **Work Item**: Tracks `requirement`, `epic`, `issue`, `task`, and `defect` entities alongside a cycle-checked **Dependency Graph** and FTS5 index.
3. **Milestone and Deliverable**: Computes **Milestone** progress from linked **Work Item** completion and verified **Deliverable** evidence.
4. **Workflow Execution**: Records invoked **Toolchain Adapter** names, argument vectors, working directories, exit codes, durations, and timestamps.
5. **Approval and Audit**: Records **Approval Gate** decisions and writes append-only **Audit Log** rows in the same SQLite **Transaction**.

## Data-Driven Versioned TOML Templates

Versioned **Lifecycle Template** files (`software-v1`, `infra-v1`, `research-v1`, `minimal-v1`) declare phases, named transitions, and **Lifecycle Gate** rules as TOML data.

The `software-v1` template models eleven phases: `initiation`, `requirements`, `planning`, `design`, `initialization`, `development`, `verification`, `review`, `release`, `maintenance`, and `closure`. Templates also define forward, backward, and reopen transitions with preconditions, required deliverables, and approval gates.

**Project Manifest** pins both template name and template version. Upgrading an existing project to a newer template version requires an explicit `aikya` migration command.

## Considered Options

- **Multi-file Markdown directories:** AIKYA rejects mutable `.scratch/` or `.aikya/` trees because scattered files clutter repositories and lack atomic transactions.
- **Central work-item database:** AIKYA rejects storing items only in one global database because exports and worktrees lose repository locality.
- **Two-file project footprint (chosen):** Repositories keep `.aikya.toml` and `.aikya.db`, while `$XDG_STATE_HOME/aikya/` serves cross-project queries.

## Consequences

- Pure domain logic in `aikya-domain` evaluates transitions, gates, and DAG cycle checks with zero I/O.
- Every state mutation commits an immutable **Audit Log** entry inside the same SQLite **Transaction**.
- `aikya backup` and `aikya doctor` verify database integrity through `PRAGMA integrity_check` without any resident server.
- Explicit export and render commands preserve repository cleanliness across worktrees and branches.
