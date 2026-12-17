# 01: Implement `aikya-domain` Lifecycle Engine and `aikya-store` Persistence

**Lane:** Lane 1 (`aikya-domain` and `aikya-store`)
**Blocked by:** None (Stage A locked contracts and crate traits)
**Status:** ready-for-agent
**Covers:** `REQ-01`, `REQ-04`, `REQ-11`

## Owned Files

Modify only these paths:

- `crates/aikya-domain/**`
- `crates/aikya-store/**`
- `templates/software-v1.toml`
- `templates/infra-v1.toml`
- `templates/research-v1.toml`
- `templates/minimal-v1.toml`

Do not modify root `Cargo.toml`, `Cargo.lock`, `crates/aikya-adapters/**`, `crates/aikya-cli/**`, shell scripts, or Nix files. Keep `aikya-domain` free of filesystem, process, clock, network, Tokio, `ratatui`, and SQLite dependencies.

## Scope and Requirements

1. Implement all five separated state machines in `aikya-domain` per [domain-model.md](../../../docs/architecture/domain-model.md).
2. Enforce `.aikya.toml` strict `deny_unknown_fields` parsing and serialization for `Project Manifest` schema version `1`.
3. Implement full `Lifecycle Template` validation across all seven structural invariants in [lifecycle-engine.md](../../../docs/architecture/lifecycle-engine.md).
4. Complete `software-v1.toml`, `infra-v1.toml`, `research-v1.toml`, and `minimal-v1.toml` with deliverables, gates, backward edges, and reopen edges.
5. Implement `LifecycleEngine::evaluate_transition`, version mismatch detection, and explicit `aikya lifecycle migrate` mapping plans.
6. Implement `DependencyGraph` cycle checks on `blocks` and `parent_id` edges plus `work ready` predecessor computation.
7. Implement `compute_milestone_progress` from linked `WorkItem` statuses and `Deliverable` evidence records.
8. Complete `aikya-store` SQLite v1 operations with `PRAGMA foreign_keys = ON`, `PRAGMA journal_mode = WAL`, and `PRAGMA busy_timeout = 5000`.
9. Escape user queries in `work_items_fts` FTS5 search so punctuation never triggers SQLite syntax errors.
10. Write every domain mutation and matching `AuditEvent` record inside one atomic `rusqlite::Transaction`.
11. Implement `GlobalRegistry` at `$XDG_STATE_HOME/aikya/registry.db` under a mode-`0700` directory, flagging missing project roots cleanly.
12. Implement deterministic `.aikya-export.jsonl` export, validated `--replace` import, `doc render` Markdown files, and online SQLite backup checks.

## Acceptance Criteria

- [ ] Verify `aikya-domain` compiles without `std::fs`, `std::process`, `std::net`, or `rusqlite` dependencies.
- [ ] Run unit tests covering all 16 transitions in `software-v1.toml` plus backward and reopen rationale refusals.
- [ ] Run `proptest` and unit tests confirming `DependencyGraph` rejects self-edges and multi-hop cycles with `DomainError::DependencyCycle`.
- [ ] Verify `LifecycleEngine` returns policy refusal errors when deliverables, closed items, passed workflows, or approvals fail.
- [ ] Verify `ProjectStore` writes domain rows and `audit_events` atomically and blocks `UPDATE` or `DELETE` on `audit_events`.
- [ ] Verify `work_items_fts` handles punctuation, quotes, and hyphens without SQLite FTS5 syntax failures.
- [ ] Verify deterministic `.aikya-export.jsonl` round trips through `aikya import` and `--replace` creates an integrity-checked backup first.
- [ ] Verify `aikya backup` passes `PRAGMA integrity_check` and `PRAGMA foreign_key_check` under mode `0600`.
- [ ] Run `cargo test -p aikya-domain -p aikya-store` cleanly.
- [ ] Run `cargo clippy -p aikya-domain -p aikya-store --all-targets -- -D warnings` with zero warnings.
- [ ] Verify all new public docstrings and error messages follow [writing-policy.md](../../../docs/standards/writing-policy.md).

## Comments

- Ready for Stage B Lane 1 execution.
