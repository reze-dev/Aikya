# AIKYA Verification and Gate M6 Readiness Report (Pre-Merge-5 Baseline)

Status: **PRE-MERGE-5 DRAFT** (Executed on `aikya/stage-b` baseline `c5d2ea4`. Awaiting post-Merge-5 rebase for final Gate M6 execution).

## 1. Scope and Host Environment

Lane 6 ran isolated verification harnesses, Rust E2E tests, benchmark probes, and security scans on Linux x86-64. The host runs `Linux-7.3.9-x86_64-with-glibc2.44`, Python `3.14.10`, and locale `LANG=en_IN`.

| Check Category | Host Tools Present | Host Gaps Observed |
|---|---|---|
| Core tools | `cargo`, `rustc`, `git`, `tmux`, `nvim`, `fish`, `python3`, `fd`, `fzf`, `rg`, `zoxide`, `nix` | Host `nvim` uses a Nix `mnw` NVF wrapper (`VIMINIT` points into `/nix/store/...-mnw-configDir`, `NVIM_APPNAME=nvf`) |
| Language tools | `zig`, `go`, `xmake`, `uv` | None among the 5 primary adapters |
| Optional tools | None on `PATH` | `tv`, `spf`, `delta`, `difft`, `glow`, `tldr`, `k9s`, `obsidian`, `jq`, `hyperfine`, `gh`, `kubectl`, `podman` |
| Host config and Python libs | None in user directories | `~/.local/share/nvim/{site,treesitter,mason}` absent, `~/.tmux/plugins` absent, Python `yaml` absent, `tmux/themes/active.theme` absent on clean `c5d2ea4` |

## 2. Pre-Merge-5 Verification Results

### 2.1 Rust Workspace (`CARGO_TARGET_DIR="$PWD/target"`)

- `cargo test --workspace --locked`: exit `0` — `23` passed, `0` failed, `2` explicitly `#[ignore]`d (`stage_b_gate_m6_full_walkthrough_after_merge_5`, `stage_b_gate_m6_concurrent_wal_12_writers` awaiting Lanes 1–4 merges).
- `aikya-domain`: `7` passed, `0` failed (`domain_tests.rs`, including `proptest`).
- `aikya-store`: `2` passed, `0` failed (`store_tests.rs`).
- `aikya-adapters`: `5` passed, `0` failed (`adapter_tests.rs`).
- `aikya-cli`: `1` unit passed (`cli_tests`), `2` passed (`cli_tests.rs`), `3` passed (`e2e_workflow.rs`), `4` passed (`failure_injection.rs`), `0` run and `2` ignored (`stage_b_gate.rs`).
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: exit `0` (`0` warnings, `0` errors).

### 2.2 Python, Keybinding, Fish, Neovim, and Tmux Component Suites

- `./scripts/keybinds-check --check`: exit `0` (`193 bindings validated across 7 layers`, `0 collisions`, `0 unresolved shadows`).
- `fish -n` over `fish/**/*.fish`: exit `0` (`PASS`).
- `tests/test_ste_and_security_audit.py`: `5` passed, `0` failed.
- `tests/test_git_workflow.py` (`14` tests): `14` passed, `0` failed after NixOS clean-`PATH` fixture update.
- `tests/test_runtime_lifecycle.TestWorktreeAndZoxideIsolation.test_03` (`D-17`): passes against `zoxide 0.11` (`db.txt`).
- Full `python3 tests/run_all.py`: pre-M5 failures trace to unmerged Stage B defects and NixOS host gaps. Observed gaps include missing `tmux/themes/active.theme` (queued in `#35`), `D-01` Tmux tab mangling, and `D-06` Home Manager symlinks. Other gaps include `D-07` NVF themes, the host `mnw` wrapper overriding `VIMINIT`, missing `~/.tmux/plugins`, and missing `PyYAML`.

### 2.3 Pre-M5 Defects Discovered by Lane 6 Testing

- **Sub-second `audit_events.id` collisions (`#37`)**: Consecutive CLI writes inside one second fail with `UNIQUE constraint failed: audit_events.id`. This affects `project_store.rs` (`lines 374, 594`) and timestamp IDs in `aikya-cli`. Lane 2 fixed CLI IDs in `0a3c08de`, and `@coordinator` queued Lanes 1 and 3 (`#40`, `#41`).
- **Concurrent SQLite WAL writer lock contention (`#38`)**: Twelve concurrent `aikya issue create` runs fail with `database is locked` despite `PRAGMA busy_timeout = 5000`. `migrations.rs:208` and `project_store.rs` use `BEGIN DEFERRED` instead of `BEGIN IMMEDIATE`. `ProjectStore::open` also runs write DDL on every open. Tracked by `@coordinator` for Lane 1 (`#40`).
- **Non-UTF-8 locale `git-branch` failure (`LANG=en_IN`)**: `tmux/scripts/git-branch` (`lines 16, 21`) prints `\t` in `tmux display-message -p`. Tmux 3.8 escapes `\t` to `_` under non-UTF-8 locales (`D-01`). That leaves `@aikya_repo` and `@aikya_worktree` empty on `test_02` and `test_05`.

## 3. Measured Performance Baseline (`tests/measure_benchmarks.py`)

Measured with optimized release binary (`target/release/aikya`, 20 measured runs after 3 warmups, isolated `$HOME`, `$XDG_*`, `TMUX_TMPDIR`, and private `tmux -L` sockets, seeded 25-issue project):

| Operation | Measured Latency (ms) | Peak RSS or Idle Metric | Target (`plan.md` or Brief) | Status |
|---|---|---|---|---|
| `aikya --version` | min `1.822`, median `2.344`, mean `2.567`, p95 `3.456`, max `3.493` | `13.87 MiB` peak RSS | `< 32 MiB` peak RSS | PASS |
| `aikya project info` (pre-M5 proxy for `project status`) | min `2.940`, median `5.934`, mean `5.393`, p95 `7.023`, max `7.128` | `14.03 MiB` peak RSS | `< 10 ms` target (`< 32 MiB` RSS) | PASS (`project status` pending Lane 2 merge) |
| `aikya dashboard` | min `13.686`, median `14.446`, mean `14.668`, p95 `15.884`, max `15.940` | — | Baseline recorded | MEASURED |
| `nvim --headless -u NONE -i NONE +qa` | min `8.146`, median `9.391`, mean `10.630`, p95 `17.143`, max `17.328` | — | Compare vs `docs/benchmarks.md` | MEASURED (bypassed config) |
| `nvim --headless -i NONE +qa` (host NixOS `mnw` NVF wrapper) | min `63.337`, median `72.124`, mean `73.067`, p95 `84.883`, max `90.252` | — | Compare post-M5 NVF parity | MEASURED (host wrapper) |
| `tmux -L ... -f tmux/tmux.conf new-session -d` (10 cold starts) | min `148.130`, median `198.512`, mean `204.960`, p95 `288.278` | — | Compare after Lane 4 merge | MEASURED |
| `tmux -L ... new-session` + `kill-session` (20 warm runs) | min `10.449`, median `32.405`, mean `29.610`, p95 `44.064` | — | p95 `<= 50 ms` warm | PASS |
| Tmux statusline and idle CPU (`5.0 s` window) | `status-interval = 15`, `#(...)` interpolations = `0` | `0.0 ms` CPU (`0.0%` over `5.0 s`) | `0` polling processes at idle | PASS |

## 4. Security and Crate Boundary Audit (`tests/audit_ste_security.py`)

- Zero `sh -c` or `bash -c` invocations inside `crates/*/src/**/*.rs` (`rust_shell_c_hits = []`).
- Zero destructive Git mutations (`reset --hard`, `push --force`, `clean -f`) inside `crates/*/src/**/*.rs` (`rust_destructive_git_hits = []`).
- Zero auto-execution of `.envrc`, `.venv/bin/activate*`, `Justfile`, `Makefile`, `.nvim-tasks.json`, or `.git/hooks/*` (`rust_auto_exec_hits = []` and `e2e_linked_worktree_resolution_and_untrusted_repo_safety` passes).
- Zero I/O crates (`std::fs`, `std::process`, `std::net`, `rusqlite`) inside `crates/aikya-domain/src/` (`domain_io_hits = []`).
- Zero forbidden dependencies (`tokio`, `async-std`, `smol`, `ratatui`, `tui`, `duckdb`) in `Cargo.toml` or `Cargo.lock`.
- Zero tracked `__pycache__`, `*.pyc`, or `*.aikya.db` artifacts in Git.
- Legacy shell and Cable `sh -c` sites (`television/cable/*.toml`, `tmux/scripts/app-launcher`, `tmux/scripts/sessionizer`) await Lane 4 `D-04` fixes and post-M5 re-audit.

## 5. Defect Matrix (`D-01`–`D-17`) Pre-Merge-5 Status

| Defect | Pre-M5 Observation | Gate M6 Target Evidence |
|---|---|---|
| `D-01` | Reproduced live (`test_01` returned `runway-3ea907` and `git-branch` left `@aikya_repo` empty under `LANG=en_IN`) | Post-M5 `test_01`, `test_05`, `test_runtime_lifecycle`, `aikya project resolve` |
| `D-02` | `aikya editor open --dry-run` verified in Rust E2E while Fish and Cable routing await Lanes 3 and 4 | Post-M5 `aikya editor open` and `test_routing_discovery` |
| `D-03` | `parse_status_porcelain_z` unit test passes in `aikya-adapters` while Cable `git-status.toml` awaits Lane 4 | Post-M5 `test_git_workflow` and `git-status.toml` NUL audit |
| `D-04` | Rust `ProcessRunner` verified `0` `sh -c` hits while Cable and popup fixes await Lane 4 | Post-M5 security grep across `tmux/`, `television/`, `crates/` |
| `D-05` | `RuntimeRoot` length and `sun_path <= 100` verified while `flock` and Nix link fixes await Lanes 3 and 5 | Post-M5 `stage_b_gate` and `workspace_editor_tests` |
| `D-06` | Reproduced live `test_16` Home Manager symlink refusal on `~/.config/kitty/kitty.conf` while HM coexistence awaits Lane 5 | Post-M5 `bin/sync` and `nix flake check` coexistence tests |
| `D-07` | Reproduced live `test_05` and `test_15` NVF `base46-rosepine` mismatch while NVF theme bridge awaits Lane 5 | Post-M5 `theme-switch` and NVF live reload tests |
| `D-08` | Rust `ToolchainAdapter` tests pass (`5/5`) while unified root and task fixes await Lane 2 merge | Post-M5 `toolchain_tests` and `aikya task detect` |
| `D-09` | Pending Lane 4 `k8s.toml` context and namespace pinning | Post-M5 `test_devops_ai` |
| `D-10` | `test_notes_docs` passes 9 of 9 under isolated vaults | Post-M5 `test_notes_docs` |
| `D-11` | `aikya workspace close` confirms `--yes` refusal (exit `6`) in `e2e_workflow` while rename metadata awaits Lane 3 | Post-M5 `aikya workspace` and `test_git_workflow` |
| `D-12` | `tmux/scripts/ai-launch` untouched and `test_06_ai_launch_missing_tools_and_tmux_project_scope_non_mutation` passes | Post-M5 `git diff` check on `ai-launch` and `test_devops_ai` |
| `D-13` | `tests/run_all.py` probes host gaps honestly while `flake.nix` offline checks await Lane 5 | Post-M5 `nix flake check` and `tests/run_all.py` |
| `D-14` | `test_03` Zoxide ordering passes while bounded discovery and pane-scoped hooks await Lane 3 | Post-M5 `test_runtime_lifecycle` and `aikya project` |
| `D-15` | `scripts/keybinds-check --check` passes (`193` bindings, `7` layers) while `Prefix + A` and Fish paths await Lanes 4 and 5 | Post-M5 `scripts/keybinds-check --check --verify-configs` |
| `D-16` | `test_03a_spf_cd_valid_and_injection_rejection` and `test_03b_spf_route_scoping_and_spf_editor_directory_modes` pass | Post-M5 `test_routing_discovery` |
| `D-17` | Fixed in `tests/test_runtime_lifecycle.py` and `tests/test_e2e.py` to snapshot data dirs instead of `db.zo` (`zoxide 0.11` passes) | Post-M5 `test_03_zoxide_enrichment_dedup_order_and_db_non_mutation` |

## 6. Release Requirement Matrix (`REQ-01`–`REQ-15`) Pre-Merge-5 Status

| Requirement | Pre-M5 Verified Evidence | Remaining Gate M6 Work |
|---|---|---|
| `REQ-01` | `e2e_linked_worktree_resolution_and_untrusted_repo_safety` (`aikya project resolve` separates main vs linked worktree) | Re-verify after Lane 3 merge |
| `REQ-02` | `aikya workspace open` and `--yes` close verified in `e2e_workflow` | Add 20-concurrent workspace stress check post-M5 |
| `REQ-03` | `failure_symlink_long_runtime_and_stale_socket_recovery` checks stale non-socket rejection and `sun_path <= 100` | Verify exit `3` without `--create` post-M3 |
| `REQ-04` | JSON envelope (`schema_version = 1`), exit codes `0`, `2`, `3`, `4`, `6` verified in `e2e_workflow` and `failure_injection` | Verify exit `5` and `SIGINT` exit `130` post-M5 |
| `REQ-05` | Untrusted traps (`.envrc`, `.venv/bin/activate`, `Justfile`, `Makefile`, `.nvim-tasks.json`, `.git/hooks/post-checkout`) verified untouched in `e2e_workflow` | Verify live `aikya run verify` post-M5 |
| `REQ-06` | `test_04_readonly_default_inspection_for_k8s_containers_api_db_netdiag` passes | Re-verify pinned `k8s` context post-M4 |
| `REQ-07` | Pending Lane 5 `flake.nix` merge | Run `nix flake check` and closure check |
| `REQ-08` | Host `mnw` NVF startup timed (`median 72.124 ms`) while `nvim/scripts/check.sh` hits host `mnw` `VIMINIT` override | Run NVF parity checks post-M5 |
| `REQ-09` | `test_04a`–`test_04d` pass (`tmux 3.2a+` guards, SSH bypass, option-injection rejection) | Record host and RHEL portability notes at Gate M6 |
| `REQ-10` | `test_sync.py` passes when `active.theme` exists while host Home Manager symlink refusal occurs on real `$HOME` | Verify HM and `bin/sync` coexistence post-M5 |
| `REQ-11` | `tests/test_ste_and_security_audit.py` (`5/5`) passes and `docs/standards/compliance.md` logs honest `PARTIALLY REVIEWED` states | Re-scan merged docs, CLI help, and this report at Gate M6 |
| `REQ-12` | `aikya --version` `p95 3.456 ms` (`13.87 MiB`), `project info` `p95 7.023 ms` (`14.03 MiB`), Tmux idle CPU `0.0%`, `#(...) = 0` | Re-measure `aikya project status` (`< 10 ms`) post-M5 |
| `REQ-13` | Pending Lane 5 `flake.nix` merge | Verify `nix run` non-mutation post-M5 |
| `REQ-14` | `test_06_ai_launch_missing_tools_and_tmux_project_scope_non_mutation` passes | Re-verify `ai-launch` untouched post-M5 |
| `REQ-15` | `test_01`–`test_04`, `test_06` in `test_theme_switch.py` pass WCAG AA contrast (`>= 4.5:1`) and drift invariance | Re-verify NVF live theme reload post-M5 |

## 7. Automated STE Issue 9 Audit of This Report

Pending post-Merge-5 final verification and automated STE scan (`tests/audit_ste_security.py`).
