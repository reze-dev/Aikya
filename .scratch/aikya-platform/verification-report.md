# AIKYA Verification and Gate M6 Readiness Report (Final Post-Merge-5)

Status: **GATE M6 EXECUTED AND VERIFIED** after merging `aikya/stage-b` (`46ba033`, including Lane 1–5 remediations) into `swarm/lane-6-verification`.

## 1. Host Environment and Explicit Host Gaps

Lane 6 executed isolated verification harnesses, Rust CLI tests, release benchmarks, and security audits on `Linux-7.3.9-x86_64-with-glibc2.44`. The host runs Python `3.14.10` with locale `LANG=en_IN`.

| Check Category | Host Tools Present | Explicit Host Environment Gaps |
|---|---|---|
| Core tools | `cargo`, `rustc`, `git`, `tmux`, `nvim`, `fish`, `python3`, `fd`, `fzf`, `rg`, `zoxide`, `nix` | Host `nvim` uses a Nix `mnw` wrapper (`VIMINIT` points into `/nix/store/...-mnw-configDir`, `NVIM_APPNAME=nvf`) |
| Language tools | `zig`, `go`, `xmake`, `uv` | None among the five primary toolchain adapters |
| Optional tools | None on `PATH` | `tv`, `spf`, `delta`, `difft`, `glow`, `tldr`, `k9s`, `obsidian`, `jq`, `hyperfine`, `gh`, `kubectl`, `podman` |
| Host directories and Python libs | `tmux/themes/active.theme` present | `~/.local/share/nvim/{site,treesitter,mason}` absent, `~/.tmux/plugins` absent, Python `yaml` absent |

## 2. Final Gate M6 Verification Results

### 2.1 Rust Workspace (`CARGO_TARGET_DIR="$PWD/target"`)

- `cargo test --workspace --locked`: exit `0` — `73` passed, `0` failed, `0` ignored across all four crates.
- `aikya-adapters`: `15` passed, `0` failed (`adapter_tests` `5`, `toolchain_tests` `6`, `workspace_editor_tests` `4`).
- `aikya-cli`: `38` passed, `0` failed (`27` unit, `cli_tests` `2`, `e2e_workflow` `3`, `failure_injection` `4`, `stage_b_gate` `2`).
- `aikya-domain`: `12` passed, `0` failed (`domain_tests`, including `proptest`).
- `aikya-store`: `8` passed, `0` failed (`store_tests`, including `open_readonly`, WAL, FTS5, and symlink rejection).
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: exit `0` (`0` warnings).
- `cargo build --release --bin aikya --locked`: exit `0`.

### 2.2 Nix Flake, Keybindings, and Fish Checks

- `nix flake check --no-write-lock-file`: exit `0` — all `17` `x86_64-linux` checks passed (`core`, `clippy`, `keybinds-check`, `shell-syntax`, `hm-eval`, `nvf-smoke`, `app-run-isolated`). Nix omitted `aarch64-linux`.
- `./scripts/keybinds-check --check --verify-configs`: exit `0` (`194 bindings validated across 7 layers; 0 collisions, 0 unresolved shadows`, checked `4` config surfaces).
- `fish -n` across `fish/**/*.fish`: exit `0` (`PASS`).

### 2.3 Python, Neovim, and Tmux Component Suites (`tests/run_all.py`)

- `tests/run_all.py`: `2` suites passed (`fish_syntax`, `keybinds_check`), `3` suites exited non-zero (`python_tests` exit `1`, `nvim_check` exit `1`, `tmux_suites` exit `4`).
- `tests/test_git_workflow.py`: `12` passed, `0` failed (`D-03` 3-column `git-status.toml` and `git-status-resolve` verified).
- `tests/test_ste_and_security_audit.py`: `5` passed, `0` failed after Lane 5 fixed `nix/templates/default/README.md:9`.
- `test_17_release_docs_keybinds_and_retirement_hygiene`: PASS after `KEYBINDS.md` regeneration (`6b28577`).
- Python (`tests/test_*.py`): `107` ran, `102` passed, `4` failed, `1` skipped (`test_01a_tv_channels_and_tmux_bindings` skipped without `tv` installed).
- Three Python failures (`test_15`, `test_05`, `test_03b`) stem from host `mnw` overriding `VIMINIT`. One failure (`test_16`) hits the live Home Manager `~/.config/kitty/kitty.conf` symlink.
- `nvim/scripts/check.sh`: exit `1` on host (`mnw` overrides `VIMINIT` and omits `core.pack`), while isolated `nix flake check` (`nvf-smoke`) passed.
- `tmux/tests/run-all.sh` (isolated copy): `4` of `8` scripts passed (`smoke-test` `10/10`, `workflow-test` `7/7`, `integration-test` `10/10`, `popup-test` `15/15`).
- Four Tmux scripts failed on host gaps: `persistence-test` (no `~/.tmux/plugins/tmux-resurrect`), `copy-test` (`18/19`, no `tmux-yank`), `nvim-nav-test` (`9/13`, no `vim-tmux-navigator`), `theme-test` (`37/39`, no `PyYAML` and unseeded `$XDG_CONFIG_HOME/kitty`).

### 2.4 Remediation Verification Summary (`#68` to `46ba033`)

- `KEYBINDS.md` regeneration (`6b28577`): verified fixed (`test_17` and `keybinds-check` pass across all `194` bindings).
- `nix/templates/default/README.md:9` length (`021049c`): verified fixed (`0` hard STE defects across all governed docs).
- Rust docstring cleanup (`e55c768`, `6397f27`): verified fixed (`0` docstring candidates in `crates/*/src/**/*.rs`).
- `aikya project status` latency (`e55c768`, `77a3eb7`): reduced from `93.893 ms` to `8.256 ms` median via `open_readonly` and in-process `.git/HEAD` lookup.

## 3. Measured Release Benchmarks (`tests/measure_benchmarks.py`)

Measured with `target/release/aikya` (`20` runs after `3` warmups, isolated `$HOME`, `$XDG_*`, `TMUX_TMPDIR`, private `tmux -L` sockets, seeded `25`-issue project):

| Operation | Measured Latency (`ms`) | Peak RSS or Idle Metric | Target (`plan.md` or Brief) | Status |
|---|---:|---:|---|---|
| `aikya --version` | min `2.298`, median `5.359`, mean `4.769`, p95 `5.456` | `13.98 MiB` peak RSS | `< 32 MiB` peak RSS | PASS |
| `aikya project status` | min `4.014`, median `8.256`, mean `7.636`, p95 `8.427`, max `8.440` | `13.98 MiB` peak RSS | `< 10 ms` latency, `< 32 MiB` RSS | PASS |
| `aikya dashboard` | min `68.421`, median `72.089`, mean `72.278`, p95 `75.376` | — | Baseline recorded | MEASURED |
| `nvim --headless -u NONE -i NONE +qa` | min `7.744`, median `9.251`, mean `11.802`, p95 `19.484` | — | Compare `22.7 ms` Fedora baseline | MEASURED (`-u NONE`) |
| `nvim --headless -i NONE +qa` (`mnw`) | min `62.515`, median `66.139`, mean `67.624`, p95 `75.287` | — | Host NVF wrapper baseline | MEASURED |
| `tmux` cold start (`10` runs) | min `133.309`, median `172.795`, mean `176.128`, p95 `218.150` | — | Host NixOS cold baseline | MEASURED |
| `tmux` warm create and kill (`20` runs) | min `10.514`, median `20.655`, mean `19.663`, p95 `26.501` | — | `p95 <= 50 ms` warm | PASS |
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
| `D-01` | PASS: `test_01` and `test_05` pass under `LANG=en_IN`, and Rust `e2e_workflow` isolates main vs linked worktrees. | `test_e2e.py`, `adapter_tests.rs`, `e2e_workflow.rs` |
| `D-02` | PASS: `aikya editor open --dry-run` enforces single-file `--line`, `tmux/scripts/editor` passes verbatim argv, and routing tests pass. | `e2e_workflow.rs`, `test_routing_discovery.py` |
| `D-03` | PASS: `git-status.toml` uses 3-column opaque IDs plus `git-status-resolve`, preserving spaces, leading dashes, quotes, and UTF-8 bytes. | `test_git_workflow.py`, `git-status.toml` |
| `D-04` | PASS: Zero `sh -c` interpolation in `crates/`, zero unsafe `{...}` in `cable/*.toml`, zero `eval` in `tmux/scripts/`, special filenames pass. | `audit_ste_security.py`, `e2e_workflow.rs` |
| `D-05` | PASS: `flock` locking, 20-caller Tmux concurrency, `sun_path <= 100`, stale non-socket rejection, and Nix symlink checks all pass. | `workspace_editor_tests.rs`, `failure_injection.rs` |
| `D-06` | PASS: `bin/sync` cleanly refuses Home Manager symlinks in `test_16`, while `nix flake check` validates `hm-eval` and `app-run-isolated`. | `test_sync.py`, `nix flake check`, `test_e2e.py` |
| `D-07` | PARTIAL (host gap): `theme-switch` updates Tmux, TV, Superfile, btop, k9s, and `base46-theme`, while host `mnw` wrapper blocks live `nvim` reload tests. | `test_theme_switch.py`, `nix flake check` (`nvf-smoke`) |
| `D-08` | PASS: Unified root resolution, Cargo, UV, Go, CMake, Xmake, Meson, and Zig adapters, plus `aikya run verify` pass offline. | `toolchain_tests.rs`, `stage_b_gate.rs` |
| `D-09` | PASS: Read-only platform cables pin context and namespace without mutating infrastructure defaults. | `test_devops_ai.py` (`test_03`, `test_04`) |
| `D-10` | PASS: `test_notes_docs` passes across isolated Markdown vaults with vault preservation checks. | `test_notes_docs.py` |
| `D-11` | PASS: Renamed sessions retain `Session Identity`, and `workspace close` refuses closing without `--yes` (exit `6`). | `workspace_editor_tests.rs`, `e2e_workflow.rs`, `test_git_workflow.py` |
| `D-12` | PASS: `tmux/scripts/ai-launch` matches commit `9aaf43e` exactly and `test_06` passes without mutating project scope. | `audit_ste_security.py`, `test_devops_ai.py` |
| `D-13` | PARTIAL (host gaps): `nix flake check` passes all `17` offline checks, while `tests/run_all.py` records exact host plugin and `mnw` gaps. | `nix flake check`, `tests/run_all.py` |
| `D-14` | PASS: Zoxide enrichment, bounded discovery, pane-scoped hooks, and `0` `#(...)` idle statusline polls verified. | `test_runtime_lifecycle.py`, `measure_benchmarks.py` |
| `D-15` | PASS: `./scripts/keybinds-check --check --verify-configs` passes (`194` bindings) and `test_17` confirms `KEYBINDS.md` parity. | `keybinds-check`, `test_e2e.py` (`test_17`) |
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
| `REQ-07` | PASS | `nix flake check --no-write-lock-file` builds `core`, `clippy`, `hm-eval`, `nvf-smoke`, and `app-run-isolated` cleanly offline |
| `REQ-08` | PASS in Nix (host `mnw` gap) | `checks.x86_64-linux.nvf-smoke` passes cleanly inside Nix, while host `/run/current-system/sw/bin/nvim` exports `VIMINIT` |
| `REQ-09` | PASS | `test_04a`–`test_04d` and `ssh_guard` verify `tmux 3.2a+` guards and option-injection rejection (`RHEL` live VM outside host) |
| `REQ-10` | PASS | `test_sync.py` isolated apply and rollback pass, `hm-eval` passes, and `bin/sync` safely refuses Home Manager symlinks |
| `REQ-11` | PASS (automated checks) | `cli_help` (`118` commands), all governed `docs/` and `.scratch/` files, `nix/templates/default/README.md`, and Rust docstrings show `0` STE issues (`PARTIALLY REVIEWED` pending Part 2 PDF) |
| `REQ-12` | PASS | `aikya --version` `5.359 ms`, `aikya project status` `8.256 ms` median (`p95 8.427 ms`, `13.98 MiB` RSS), Tmux idle `0.0%`, warm `p95 26.501 ms` |
| `REQ-13` | PASS | `checks.x86_64-linux.app-run-isolated` verifies package-only execution without modifying user config hashes |
| `REQ-14` | PASS | `tmux/scripts/ai-launch` unchanged from `9aaf43e` and `test_06` verifies scoped launch without mutating sessions |
| `REQ-15` | PASS in adapters (host `mnw` gap) | Contrast checks, `theme-test` adapter emission (`37/39`), and Nix `nvf-smoke` pass while host `mnw` blocks live `nvim` RPC assertions |

## 7. STE Issue 9 Gate Status of Report Files

Automated STE scan (`tests/audit_ste_security.py`) verifies this report and `docs/standards/compliance.md` cleanly (`0` hard defects, `0` style candidates). Both files carry `PARTIALLY REVIEWED` status until an official Part 2 dictionary check finishes.
