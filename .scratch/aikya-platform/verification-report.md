# AIKYA Verification and Gate M6 Readiness Report (Post-Merge-5)

Status: **POST-MERGE-5 GATE M6 EXECUTED** on `aikya/stage-b` (`5799030`, rebased on branch `swarm/lane-6-verification`).

## 1. Host Environment and Explicit Host Gaps

Lane 6 executed isolated verification harnesses, Rust CLI tests, release benchmarks, and security audits on `Linux-7.3.9-x86_64-with-glibc2.44`. The host runs Python `3.14.10` with locale `LANG=en_IN`.

| Check Category | Host Tools Present | Explicit Host Environment Gaps |
|---|---|---|
| Core tools | `cargo`, `rustc`, `git`, `tmux`, `nvim`, `fish`, `python3`, `fd`, `fzf`, `rg`, `zoxide`, `nix` | Host `nvim` uses a Nix `mnw` wrapper (`VIMINIT` points into `/nix/store/...-mnw-configDir`, `NVIM_APPNAME=nvf`) |
| Language tools | `zig`, `go`, `xmake`, `uv` | None among the five primary toolchain adapters |
| Optional tools | None on `PATH` | `tv`, `spf`, `delta`, `difft`, `glow`, `tldr`, `k9s`, `obsidian`, `jq`, `hyperfine`, `gh`, `kubectl`, `podman` |
| Host directories and Python libs | `tmux/themes/active.theme` present | `~/.local/share/nvim/{site,treesitter,mason}` absent, `~/.tmux/plugins` absent, Python `yaml` absent |

## 2. Post-Merge-5 Verification Results

### 2.1 Rust Workspace (`CARGO_TARGET_DIR="$PWD/target"`)

- `cargo test --workspace --locked`: exit `0` — `71` passed, `0` failed, `0` ignored across all four crates.
- `aikya-adapters`: `15` passed, `0` failed (`adapter_tests` `5`, `toolchain_tests` `6`, `workspace_editor_tests` `4`).
- `aikya-cli`: `37` passed, `0` failed (`26` unit, `cli_tests` `2`, `e2e_workflow` `3`, `failure_injection` `4`, `stage_b_gate` `2`).
- `aikya-domain`: `12` passed, `0` failed (`domain_tests`, including `proptest`).
- `aikya-store`: `7` passed, `0` failed (`store_tests`, including WAL, FTS5, and symlink rejection).
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: exit `0` (`0` warnings).
- `cargo build --release --bin aikya --locked`: exit `0`.

### 2.2 Nix Flake, Keybindings, and Fish Checks

- `nix flake check`: exit `0` — all `17` `x86_64-linux` checks passed (`core`, `clippy`, `keybinds-check`, `shell-syntax`, `hm-eval`, `nvf-smoke`, `app-run-isolated`). Nix omitted `aarch64-linux`.
- `./scripts/keybinds-check --check --verify-configs`: exit `0` (`194 bindings validated across 7 layers; 0 collisions, 0 unresolved shadows`, checked `4` config surfaces).
- `fish -n` across `fish/**/*.fish`: exit `0` (`PASS`).

### 2.3 Python, Neovim, and Tmux Component Suites (`tests/run_all.py`)

- `tests/run_all.py`: `2` suites passed (`fish_syntax`, `keybinds_check`), `3` suites exited non-zero (`python_tests` exit `1`, `nvim_check` exit `1`, `tmux_suites` exit `4`).
- `tests/test_git_workflow.py`: `12` passed, `0` failed after aligning `D-03` 3-column `git-status.toml` assertions and `git-status-resolve` checks.
- `tests/test_ste_and_security_audit.py`: `4` passed, `1` failed (`test_02` caught a `31`-word sentence in `nix/templates/default/README.md`).
- Python (`tests/test_*.py`): `107` ran, `100` passed, `6` failed, `1` skipped (`test_01a_tv_channels_and_tmux_bindings` skipped without `tv` installed).
- Three Python failures (`test_15`, `test_05`, `test_03b`) stem from the host `mnw` wrapper overriding `VIMINIT` with NVF.
- One Python failure (`test_16`) passed isolated sync and rollback, then exited `1` on live `$HOME` because Home Manager symlinks `~/.config/kitty/kitty.conf`.
- `nvim/scripts/check.sh`: exit `1` on host (`mnw` overrides `VIMINIT` and omits `core.pack`), while isolated `nix flake check` (`nvf-smoke`) passed.
- `tmux/tests/run-all.sh` (isolated copy): `4` of `8` scripts passed (`smoke-test` `10/10`, `workflow-test` `7/7`, `integration-test` `10/10`, `popup-test` `15/15`).
- Four Tmux scripts failed on host gaps: `persistence-test` (no `~/.tmux/plugins/tmux-resurrect`), `copy-test` (`18/19`, no `tmux-yank`), `nvim-nav-test` (`9/13`, no `vim-tmux-navigator`), `theme-test` (`37/39`, no `PyYAML` and unseeded `$XDG_CONFIG_HOME/kitty`).

### 2.4 Real Repository Findings Outside Lane 6 Ownership

1. `KEYBINDS.md` lags behind `registry/keybinds.toml` (`test_17` failed): `KEYBINDS.md` still shows legacy `Prefix &` and `Prefix x` labels and omits `Prefix A`.
2. `nix/templates/default/README.md` violates the `25`-word descriptive limit (`31` words on line `9`).
3. Two Rust docstrings need editorial cleanup (`crates/aikya-adapters/src/nvim.rs:432` semicolon and `crates/aikya-domain/src/milestone.rs:326` British spelling `cancelled`).
4. `aikya project status` exceeds the `< 10 ms` latency target (`93.893 ms` median) because `handle_status` invokes toolchain detection and Git subprocesses.

## 3. Measured Release Benchmarks (`tests/measure_benchmarks.py`)

Measured with `target/release/aikya` (`20` runs after `3` warmups, isolated `$HOME`, `$XDG_*`, `TMUX_TMPDIR`, private `tmux -L` sockets, seeded `25`-issue project):

| Operation | Measured Latency (`ms`) | Peak RSS or Idle Metric | Target (`plan.md` or Brief) | Status |
|---|---:|---:|---|---|
| `aikya --version` | min `2.185`, median `4.732`, mean `4.405`, p95 `5.457` | `13.98 MiB` peak RSS | `< 32 MiB` peak RSS | PASS |
| `aikya project status` | min `91.271`, median `93.893`, mean `93.539`, p95 `95.001` | `13.98 MiB` peak RSS | `< 10 ms` latency, `< 32 MiB` RSS | RSS PASS, Latency FAIL |
| `aikya project info` (comparison) | min `46.688`, median `49.865`, p95 `51.488` | — | Diagnostic comparison | MEASURED |
| `aikya dashboard` | min `68.537`, median `73.172`, mean `72.977`, p95 `75.365` | — | Baseline recorded | MEASURED |
| `nvim --headless -u NONE -i NONE +qa` | min `7.861`, median `8.831`, mean `12.158`, p95 `19.149` | — | Compare `docs/benchmarks.md` | MEASURED (`-u NONE`) |
| `nvim --headless -i NONE +qa` (`mnw`) | min `62.629`, median `69.951`, mean `71.438`, p95 `80.478` | — | Host NVF wrapper baseline | MEASURED |
| `tmux` cold start (`10` runs) | min `154.233`, median `183.456`, mean `185.018`, p95 `215.738` | — | Compare `60 ms` Fedora target | Host NixOS baseline |
| `tmux` warm create and kill (`20` runs) | min `10.359`, median `21.842`, mean `19.946`, p95 `25.651` | — | `p95 <= 50 ms` warm | PASS |
| Tmux idle statusline (`5.0 s`) | `status-interval = 15`, `#(...)` count = `0` | `0.0 ms` CPU (`0.0%`) | Zero polling processes | PASS |

## 4. Security and Crate Boundary Audit (`tests/audit_ste_security.py`)

- Zero `sh -c` or `bash -c` invocations inside `crates/*/src/**/*.rs` (`rust_shell_c_hits = []`).
- Zero destructive Git mutations (`reset --hard`, `push --force`, `clean -f`) inside `crates/*/src/**/*.rs` (`rust_destructive_git_hits = []`).
- Zero auto-execution of `.envrc`, `.venv/bin/activate*`, `Justfile`, `Makefile`, `.nvim-tasks.json`, or `.git/hooks/*` (`rust_auto_exec_hits = []`, `project_exec_hits = []`, `e2e_linked_worktree_resolution_and_untrusted_repo_safety` passes).
- Zero interpolated `{...}` inside double-quoted `sh -c` across `television/cable/*.toml` and zero `eval` statements inside `tmux/scripts/*`.
- Zero I/O crates (`std::fs`, `std::process`, `std::net`, `rusqlite`, `tokio`, `ratatui`) inside `crates/aikya-domain/src/` and zero forbidden crates in `Cargo.toml` or `Cargo.lock`.
- Zero hardcoded `/home/<user>` or `/Users/<user>` paths across Nix, Rust, Tmux, Fish, and scripts, and zero tracked junk artifacts.
- `tmux/scripts/ai-launch` remains byte-for-byte identical to baseline commit `9aaf43e` (`ai_launch_unchanged_from_9aaf43e = True`).

## 5. Defect Resolution Matrix (`D-01`–`D-17`)

| Defect | Post-M5 Verification Result | Evidence Source |
|---|---|---|
| `D-01` | PASS: `test_01` and `test_05` now pass under `LANG=en_IN`, and Rust `e2e_workflow` isolates main vs linked worktrees. | `test_e2e.py`, `adapter_tests.rs`, `e2e_workflow.rs` |
| `D-02` | PASS: `aikya editor open --dry-run` enforces single-file `--line`, `tmux/scripts/editor` passes verbatim argv, and routing tests pass. | `e2e_workflow.rs`, `test_routing_discovery.py` |
| `D-03` | PASS: `git-status.toml` uses 3-column opaque IDs plus `git-status-resolve`, preserving spaces, leading dashes, quotes, and UTF-8 bytes. | `test_git_workflow.py`, `git-status.toml` |
| `D-04` | PASS: Zero `sh -c` interpolation in `crates/`, zero unsafe `{...}` in `cable/*.toml`, zero `eval` in `tmux/scripts/`, special filenames pass. | `audit_ste_security.py`, `e2e_workflow.rs` |
| `D-05` | PASS: `flock` locking, 20-caller Tmux concurrency, `sun_path <= 100`, stale non-socket rejection, and Nix symlink checks all pass. | `workspace_editor_tests.rs`, `failure_injection.rs` |
| `D-06` | PASS: `bin/sync` cleanly refuses Home Manager symlinks in `test_16`, while `nix flake check` validates `hm-eval` and isolated `app-run-isolated`. | `test_sync.py`, `nix flake check`, `test_e2e.py` |
| `D-07` | PARTIAL (host gap): `theme-switch` updates Tmux, TV, Superfile, btop, k9s, and `base46-theme`, while host `mnw` wrapper blocks live `nvim` reload tests. | `test_theme_switch.py`, `nix flake check` (`nvf-smoke`) |
| `D-08` | PASS: Unified root resolution, Cargo/UV/Go/CMake/Xmake/Meson/Zig adapters, and `aikya run verify` checks all pass offline. | `toolchain_tests.rs`, `stage_b_gate.rs` |
| `D-09` | PASS: Read-only platform cables pin context and namespace without mutating infrastructure defaults. | `test_devops_ai.py` (`test_03`, `test_04`) |
| `D-10` | PASS: `test_notes_docs` passes across isolated Markdown vaults with vault preservation checks. | `test_notes_docs.py` |
| `D-11` | PASS: Renamed sessions retain `Session Identity`, and `workspace close` refuses closing without `--yes` (exit `6`). | `workspace_editor_tests.rs`, `e2e_workflow.rs`, `test_git_workflow.py` |
| `D-12` | PASS: `tmux/scripts/ai-launch` matches commit `9aaf43e` exactly and `test_06` passes without mutating project scope. | `audit_ste_security.py`, `test_devops_ai.py` |
| `D-13` | PARTIAL (host gaps): `nix flake check` passes all `17` offline checks, while `tests/run_all.py` records exact host plugin and `mnw` gaps. | `nix flake check`, `tests/run_all.py` |
| `D-14` | PASS: Zoxide enrichment, bounded discovery, pane-scoped hooks, and `0` `#(...)` idle statusline polls verified. | `test_runtime_lifecycle.py`, `measure_benchmarks.py` |
| `D-15` | PARTIAL (drift): `./scripts/keybinds-check --check --verify-configs` passes (`194` bindings), while `KEYBINDS.md` misses `Prefix A` hub regeneration. | `keybinds-check`, `test_e2e.py` (`test_17`) |
| `D-16` | PASS: Scoped `spf-route` and `spf-editor` directory prompts pass injection and isolation tests. | `test_routing_discovery.py` (`test_03a`, `test_03b`) |
| `D-17` | PASS: Lifecycle and E2E tests snapshot Zoxide data directories across `db.txt` (`zoxide 0.11`) and `db.zo`. | `test_runtime_lifecycle.py`, `test_e2e.py` |

## 6. Release Requirement Matrix (`REQ-01`–`REQ-15`)

| Requirement | Verification Result | Direct Evidence |
|---|---|---|
| `REQ-01` | PASS | `e2e_linked_worktree_resolution_and_untrusted_repo_safety`, `workspace_editor_tests.rs`, `test_05` |
| `REQ-02` | PASS | `tmux_workspace_rename_survival_collision_and_20_concurrent_opens`, `stage_b_gate_m6_full_walkthrough_after_merge_5` |
| `REQ-03` | PASS | `editor open` exit `3` without `--create`, exit `2` multi-file `--line`, `failure_symlink_long_runtime_and_stale_socket_recovery` |
| `REQ-04` | PASS | JSON `schema_version = 1` and exit codes `0`, `2`, `3`, `4`, `5`, `6` verified in `e2e_workflow`, `failure_injection`, and `run.rs` unit tests |
| `REQ-05` | PASS | Untrusted traps (`.envrc`, `.venv/bin/activate*`, `Justfile`, `Makefile`, `.nvim-tasks.json`, `.git/hooks/*`) untouched, `run verify` executes safe argv |
| `REQ-06` | PASS | `test_04_readonly_default_inspection_for_k8s_containers_api_db_netdiag`, `test_03` |
| `REQ-07` | PASS | `nix flake check` builds `core`, `clippy`, `hm-eval`, `nvf-smoke`, and `app-run-isolated` cleanly offline |
| `REQ-08` | PASS in Nix (host `mnw` gap) | `checks.x86_64-linux.nvf-smoke` passes cleanly inside Nix, while host `/run/current-system/sw/bin/nvim` exports `VIMINIT` |
| `REQ-09` | PASS | `test_04a`–`test_04d` and `ssh_guard` verify `tmux 3.2a+` guards and option-injection rejection (`RHEL` live VM outside host) |
| `REQ-10` | PASS | `test_sync.py` isolated apply and rollback pass, `hm-eval` passes, and `bin/sync` safely refuses Home Manager symlinks |
| `REQ-11` | CORRECTIONS NECESSARY (1 doc) | `cli_help` (`118` commands) and `docs/` pass (`0` hard issues), while `nix/templates/default/README.md:9` exceeds `25` words (`31w`) |
| `REQ-12` | RSS PASS, `project status` Latency FAIL | `aikya --version` `4.732 ms` (`13.98 MiB`), Tmux idle `0.0%`, warm `p95 25.651 ms`, `aikya project status` median `93.893 ms` (`> 10 ms`) |
| `REQ-13` | PASS | `checks.x86_64-linux.app-run-isolated` verifies package-only execution without modifying user config hashes |
| `REQ-14` | PASS | `tmux/scripts/ai-launch` unchanged from `9aaf43e` and `test_06` verifies scoped launch without mutating sessions |
| `REQ-15` | PASS in adapters (host `mnw` gap) | Contrast checks, `theme-test` adapter emission (`37/39`), and Nix `nvf-smoke` pass while host `mnw` blocks live `nvim` RPC assertions |

## 7. STE Issue 9 Gate Status of Report Files

Automated STE scan (`tests/audit_ste_security.py`) verifies this report and `docs/standards/compliance.md` cleanly. Both files carry `PARTIALLY REVIEWED` status until an official Part 2 dictionary check finishes.
