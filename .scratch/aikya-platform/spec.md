# AIKYA Platform Stage B Specification

This specification defines the Stage B implementation plan for AIKYA on baseline commit `bb53b77`. It coordinates six parallel implementation lanes and one cross-lane verification gate.

## Platform Architecture Baseline

Stage A locks the architecture across four synchronous Rust crates, embedded SQLite storage, native Tmux workflows, and an independent Nix flake. AIKYA excludes Tokio, async runtimes, `ratatui`, DuckDB, and custom agent orchestrators.

| Component | Locked Scope | Canonical Contract |
|---|---|---|
| `aikya-domain` | Five state machines, `.aikya.toml` schema, template validation, DAG checks | Pure in-memory logic ([domain-model.md](../../docs/architecture/domain-model.md)) |
| `aikya-store` | SQLite v1 DDL, FTS5 search, atomic audit log, `registry.db`, export, backup | WAL mode and foreign keys ([persistence.md](../../docs/architecture/persistence.md)) |
| `aikya-adapters` | `ProcessRunner`, `CapabilityDetector`, five `ToolchainAdapter` types, Git, Tmux, Neovim, Picker | Argv only, zero `sh -c` ([rust-cli.md](../../docs/architecture/rust-cli.md)) |
| `aikya-cli` | `clap` binary `aikya` with 25 subcommands, JSON envelope, TSV output, exit codes | Synchronous CLI ([rust-cli.md](../../docs/architecture/rust-cli.md)) |
| Tmux workflows | `Prefix + A` menu, `tv` with `fzf` fallback, worktree and `Managed Editor` routing | Event hooks only ([tmux-workflows.md](../../docs/architecture/tmux-workflows.md)) |
| Nix packaging | `flake.nix`, Home Manager profiles, NVF parity, `bin/sync` coexistence | Single owner per path ([nix-packaging.md](../../docs/architecture/nix-packaging.md)) |

### Two-File Project Footprint and Five State Machines

AIKYA stores project configuration in committed `.aikya.toml` (`Project Manifest`) and mutable project state in gitignored `.aikya.db` (`Project Database`). A per-user `Cross-Project Index` lives at `$XDG_STATE_HOME/aikya/registry.db`.

AIKYA separates five independent state machines across `.aikya.db` tables:

1. **Lifecycle**: `project_state` and `lifecycle_history` track macro `Lifecycle Phase` transitions inside a pinned `Lifecycle Template`.
2. **WorkItem**: `work_items`, `work_item_dependencies`, and `work_items_fts` track requirements, epics, issues, tasks, defects, and DAG edges.
3. **Milestone and Deliverable**: `milestones` and `deliverables` compute progress from linked items and SHA-256 evidence digests.
4. **WorkflowExecution**: `workflow_executions` records command argv, toolchain, exit code, duration, and timestamps.
5. **Approval and Audit**: `approvals` and append-only `audit_events` enforce `Approval Gate` decisions in the same SQLite transaction.

### Locked Exit Code Table

| Exit Code | Constant | Meaning |
|---:|---|---|
| `0` | `SUCCESS` | Operation succeeded, dry run completed, or query returned zero items |
| `1` | `OPERATIONAL_ERROR` | SQLite, backup, or filesystem read or write failure |
| `2` | `INVALID_USAGE` | Invalid CLI arguments, `.aikya.toml`, or template schema |
| `3` | `NOT_FOUND` | Missing entity, missing path, missing workspace, or absent `Managed Editor` |
| `4` | `UNAVAILABLE` | Required external program or toolchain binary is missing |
| `5` | `ADAPTER_FAILED` | External command exited non-zero or Neovim RPC failed |
| `6` | `POLICY_REFUSED` | Failed `Lifecycle Gate`, DAG cycle, symlink refusal, collision, or timeout |
| `130` | `CANCELLED` | User canceled interactive prompt or sent `SIGINT` |

## Stage B Parallel Execution Graph

Stage B splits implementation across six isolated worker lanes after Stage A lands on `main`. Each lane owns disjoint files and converges on Ticket 07 for cross-lane verification.

```mermaid
flowchart LR
    SA["Stage A Contracts and Skeleton"] --> L1["Lane 1: Domain and Store"]
    SA --> L2["Lane 2: Process and Toolchains"]
    SA --> L3["Lane 3: Workspace and Editor Routing"]
    SA --> L4["Lane 4: CLI Command Surface"]
    SA --> L5["Lane 5: Tmux, Discovery, and Integrations"]
    SA --> L6["Lane 6: Nix Flake, NVF, Themes, and Sync"]
    L1 --> G7["Ticket 07: Integration and Verification Gate"]
    L2 --> G7
    L3 --> G7
    L4 --> G7
    L5 --> G7
    L6 --> G7
```

## Disjoint File Ownership Boundaries

Stage B workers edit only the paths assigned to their ticket. Lanes 1 through 6 never modify shared Cargo manifests, `crates/aikya-adapters/src/lib.rs`, or `crates/aikya-adapters/src/error.rs`.

| Ticket | Lane | Exclusive Owned Paths |
|---|---|---|
| [01-domain-and-store-engine](issues/01-domain-and-store-engine.md) | Lane 1 | `crates/aikya-domain/**`, `crates/aikya-store/**`, `templates/*.toml` |
| [02-adapters-process-and-toolchains](issues/02-adapters-process-and-toolchains.md) | Lane 2 | `crates/aikya-adapters/src/{process,capability,toolchain}.rs`, `crates/aikya-adapters/tests/toolchain_tests.rs`, `television/cable/tasks.toml`, `fish/conf.d/aikya-toolchains.fish`, `nvim/lua/core/{project,toolchain,build,run}.lua`, `tests/test_toolchains_security.py` |
| [03-workspace-worktree-and-editor-routing](issues/03-workspace-worktree-and-editor-routing.md) | Lane 3 | `crates/aikya-adapters/src/{git,tmux,neovim}.rs`, `crates/aikya-adapters/tests/workspace_editor_tests.rs`, `kitty/kitty-shell`, `tmux/scripts/{_integration.sh,sessionizer,workspace,git-branch,editor,editor-run,editor-rpc.lua,probe-pid,editor-pid.lua,spf-cd,spf-route,spf-editor}`, `tmux/conf/{hooks,sessions,statusline}.conf`, `fish/config.fish`, `television/cable/{code,files,git-status}.toml`, `tests/test_{runtime_lifecycle,routing_discovery}.py` |
| [04-cli-command-surface](issues/04-cli-command-surface.md) | Lane 4 | `crates/aikya-cli/**` |
| [05-tmux-workflows-discovery-and-integrations](issues/05-tmux-workflows-discovery-and-integrations.md) | Lane 5 | `crates/aikya-adapters/src/picker.rs`, `crates/aikya-adapters/tests/picker_tests.rs`, `kitty/kitty.conf`, `tmux/{tmux.conf,ssh-window}`, `tmux/conf/{core,clipboard,navigation,options,plugins,terminal,keymaps,keymaps-git,keymaps-notes}.conf`, `tmux/scripts/{tv-popup,palette,notes-picker,git-workbench,app-launcher,dashboard,keyref,healthcheck,scrollback-view,capture,playground,statusline-toggle}`, `television/cable/*.toml` (excluding Lane 2 and Lane 3 files), `fish/functions/{obsidian,dev,palette}.fish`, `fish/conf.d/aikya-{devops,git}.fish`, `nvim/lua/core/keymaps.lua`, `nvim/lua/plugins/git.lua`, `registry/keybinds.toml`, `KEYBINDS.md`, `scripts/keybinds-check`, `tests/test_{devops_ai,git_workflow,notes_docs,keybinds}.py`, `tmux/tests/**` |
| [06-nix-flake-hm-nvf-and-sync-coexistence](issues/06-nix-flake-hm-nvf-and-sync-coexistence.md) | Lane 6 | `flake.nix`, `flake.lock`, `nix/**`, `.github/**`, `bin/sync`, `sync.d/**`, `tmux/scripts/{theme-switch,theme-gen,theme-rpc.lua,_theme-env.sh}`, `tmux/themes/**`, `nvim/lua/core/{theme,pack}.lua`, `nvim/scripts/**`, `fish/conf.d/aikya-theme.fish`, `kitty/{active-theme.conf,rosepine-dark.conf,rosepine-light.conf}`, `bat/**`, `btop/**`, `glow/**`, `k9s/**`, `starship.toml`, `superfile/**`, `television/{config.toml,themes/**}`, `git/**`, `tests/{run_all.py,test_sync.py,test_theme_switch.py}` |
| [07-stage-b-cross-lane-integration-and-verification](issues/07-stage-b-cross-lane-integration-and-verification.md) | Gate | Cross-lane wiring if needed (`Cargo.toml`, `crates/aikya-adapters/src/{lib,error}.rs`, `crates/aikya-adapters/tests/adapter_tests.rs`), `tests/test_e2e.py`, `docs/standards/compliance.md`, `CHANGELOG.md`, `PROJECT.md`, `WORKFLOWS.md`, `ROLLBACK.md` |

## Audit Defect Mapping (`D-01` Through `D-17`)

Every audit defect from [the audit report](../../docs/audit/README.md) maps to an implementation lane and Gate 07 verification.

| Defect | Summary | Primary Lane | Coordinated Lanes |
|---|---|---|---|
| `D-01` | Non-UTF-8 Tmux session recovery and subdirectory root lookup | Lane 3 | Gate 07 |
| `D-02` | `fe`, `frg`, and `code.toml` routing to `Managed Editor` with line and column | Lane 3 | Lane 4, Gate 07 |
| `D-03` | Git status NUL porcelain parsing with opaque IDs | Lane 3 | Gate 07 |
| `D-04` | Argv-only boundaries eliminating popup and Cable shell interpolation | Lane 3, Lane 5 | Lane 2, Gate 07 |
| `D-05` | Mandatory `flock` and mutable-only symlink checks compatible with Nix links | Lane 3 | Lane 6, Gate 07 |
| `D-06` | Single-owner Home Manager and legacy `bin/sync` coexistence | Lane 6 | Gate 07 |
| `D-07` | Unified `theme-switch` across legacy Neovim and NVF `michi_theme` | Lane 6 | Lane 4, Gate 07 |
| `D-08` | Unified root and task detection without broken CMake or GDB strings | Lane 2 | Lane 4, Gate 07 |
| `D-09` | Pinned Kubernetes context and namespace in source and preview argv | Lane 5 | Gate 07 |
| `D-10` | Configurable named notes vaults and URI launcher selection | Lane 5 | Gate 07 |
| `D-11` | Canonical root session identity across renames plus kill confirmations | Lane 3, Lane 5 | Gate 07 |
| `D-12` | Untouched `ai-launch` boundary plus opt-in sanitized capture under `Runtime Root` | Lane 5 | Gate 07 |
| `D-13` | Offline `Cargo.lock` and `flake.nix` checks separated from external host gates | Lane 6 | Gate 07 |
| `D-14` | Bounded project marker discovery, Zoxide ranking, and pane-scoped Git hooks | Lane 3 | Gate 07 |
| `D-15` | Parameterized Fish path in configs and seven-layer `Keybinding Registry` parity | Lane 5 | Lane 6, Gate 07 |
| `D-16` | Safe `spf-cd` validation and explicit `spf-editor` directory choices | Lane 3 | Gate 07 |
| `D-17` | Zoxide 0.11 query verification without private `db.zo` assumptions | Lane 3 | Gate 07 |

## Release Requirement Mapping (`REQ-01` Through `REQ-15`)

Every release requirement from [the implementation plan](../../docs/audit/plan.md) maps to owning implementation lanes and Gate 07 acceptance tests.

| Requirement | Verification Focus | Implementation Lanes | Gate |
|---|---|---|---|
| `REQ-01` | Canonical physical worktree root and separate linked worktree identities | Lane 1, Lane 3, Lane 4 | Gate 07 |
| `REQ-02` | Twenty concurrent workspace requests create one session per root and survive renames | Lane 3, Lane 4 | Gate 07 |
| `REQ-03` | Verified `Managed Editor` reuse, exit code `3` without `--create`, stale rejection | Lane 3, Lane 4 | Gate 07 |
| `REQ-04` | Stable exit codes, single JSON stdout envelope, interactive stream separation, SIGINT | Lane 1, Lane 2, Lane 4 | Gate 07 |
| `REQ-05` | Zero command execution on untrusted discovery plus explicit `aikya run` argv | Lane 2, Lane 4 | Gate 07 |
| `REQ-06` | Pinned infrastructure context, read-only preview, empty vs error distinction | Lane 5 | Gate 07 |
| `REQ-07` | Clean `nix flake check` and zero closure leakage when modules stay disabled | Lane 6 | Gate 07 |
| `REQ-08` | Cold offline NVF dashboard and workflow parity without runtime downloads | Lane 6 | Gate 07 |
| `REQ-09` | RHEL 9 and 10 SSH isolation and native Tmux operation without AIKYA | Lane 3, Lane 5 | Gate 07 |
| `REQ-10` | Home Manager collision refusal, generation rollback, and `bin/sync` rollback | Lane 6 | Gate 07 |
| `REQ-11` | ASD-STE100 Issue 9 prose checks, CLI help checks, and `compliance.md` log | Lanes 1–6 | Gate 07 |
| `REQ-12` | Latency targets, zero idle AIKYA processes, and CLI peak RSS under 32 MiB | Lane 3, Lane 4 | Gate 07 |
| `REQ-13` | `nix run` works without modifying existing user configuration hashes or owners | Lane 6 | Gate 07 |
| `REQ-14` | Explicit AI launch cwd and argv, opt-in capture, untouched provider configs | Lane 5 | Gate 07 |
| `REQ-15` | Dark and light Rosé Pine contrast, cold startup, and live Neovim reload | Lane 6 | Gate 07 |

## Writing and Triage Standard

All Stage B ticket updates and user-facing CLI strings follow ASD-STE100 Issue 9 per [writing-policy.md](../../docs/standards/writing-policy.md) and [terminology.toml](../../docs/standards/terminology.toml). All six implementation tickets start with `Status: ready-for-agent` and empty `## Comments` logs for Stage B workers.
