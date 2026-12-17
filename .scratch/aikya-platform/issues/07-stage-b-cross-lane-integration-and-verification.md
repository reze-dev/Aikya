# 07: Stage B Cross-Lane Integration, Release Gate, and Host Verification

**Lane:** Integration and Verification Gate
**Blocked by:** 01, 02, 03, 04, 05, 06
**Status:** ready-for-agent
**Covers:** `D-01`..`D-17`, `REQ-01`..`REQ-15`

## Owned Files

Modify only these paths after merging Lanes 1 through 6:

- `Cargo.toml` (only if workspace alignment requires edits)
- `crates/aikya-adapters/src/lib.rs` (only if cross-lane exports require edits)
- `crates/aikya-adapters/src/error.rs` (only if cross-lane variants require edits)
- `crates/aikya-adapters/tests/adapter_tests.rs`
- `tests/test_e2e.py`
- `docs/standards/compliance.md`
- `PROJECT.md`
- `WORKFLOWS.md`
- `ROLLBACK.md`
- `CHANGELOG.md`

## Scope and Requirements

1. Integrate Stage B branches from Lanes 1 through 6 and resolve any cross-crate wiring without breaking lane invariants.
2. Verify all 17 audit defects (`D-01` through `D-17`) pass regression tests against the unified codebase.
3. Verify all 15 release requirements (`REQ-01` through `REQ-15`) across Rust unit, CLI integration, adapter, Nix, and E2E suites.
4. Measure cold and warm latencies and CLI peak RSS against targets in [plan.md](../../../docs/audit/plan.md) (`REQ-12`).
5. Run automated ASD-STE100 Issue 9 prose checks and update [compliance.md](../../../docs/standards/compliance.md) with honest review statuses (`REQ-11`).
6. Separate offline CI gates from external host checks. External checks cover Fedora, RHEL 9 and 10, GUI probes, and dictionary review.

## Acceptance Criteria

- [ ] Run `cargo check --workspace --all-targets`, `cargo test --workspace`, and `cargo clippy --workspace --all-targets -- -D warnings` with zero warnings.
- [ ] Run `scripts/keybinds-check --check` confirming zero collisions and zero unresolved shadows across all seven layers.
- [ ] Run `tests/run_all.py` and `tests/test_e2e.py` under isolated `$HOME` and private Tmux sockets (`REQ-01`..`REQ-06`, `REQ-14`).
- [ ] Run `nix flake check` and isolated Home Manager plus `bin/sync` rollback verification (`REQ-07`, `REQ-08`, `REQ-10`, `REQ-13`, `REQ-15`).
- [ ] Verify `git ls-files '*__pycache__*' '*.pyc' '*.aikya.db'` returns zero tracked files.
- [ ] Record measured Fish, Tmux, `Managed Editor`, and CLI peak RSS samples meeting `REQ-12` targets.
- [ ] Record ASD-STE100 Issue 9 check outputs and honest `PARTIALLY REVIEWED` or `REVIEW COMPLETE` statuses in [compliance.md](../../../docs/standards/compliance.md) (`REQ-11`).
- [ ] Record host verification for Fedora pilot, RHEL 9 and 10 SSH (`REQ-09`), and GUI Kitty and Obsidian probes.

## Comments

- Blocked until Tickets 01 through 06 land on the integration branch.
