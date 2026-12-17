# Rust CLI Specification

This document defines the synchronous four-crate Rust workspace, minimal dependencies, core traits, and CLI commands. It also covers output formats, exit codes, and `D-01` through `D-17` resolutions.

## Four-Crate Synchronous Workspace

AIKYA builds a synchronous Rust workspace with the binary named `aikya`. Async runtimes, TUI rendering libraries, analytical engines, and agent orchestrators remain strictly excluded.

| Crate | Responsibility | Allowed I/O | Forbidden Dependencies |
|---|---|---|---|
| `aikya-domain` | Five state machines, `.aikya.toml` manifest, lifecycle templates, DAG cycle validation | Zero I/O | `rusqlite`, `std::fs`, `std::process`, `tokio`, `ratatui` |
| `aikya-store` | SQLite v1 DDL, FTS5 search, atomic audit writes, JSONL and Markdown export, `registry.db`, backup | Filesystem and SQLite | `tokio`, `ratatui`, `duckdb` |
| `aikya-adapters` | `ProcessRunner`, `CapabilityDetector`, 5 `ToolchainAdapter` structs, Git, Tmux, Neovim, Picker | Subprocesses and sockets | `tokio`, `ratatui`, shell `sh -c` |
| `aikya-cli` | `clap` binary `aikya`, formatting (`--json`, `--tsv`, `--quiet`), exit code mapping | CLI stdio and orchestration | `tokio`, `ratatui` |

### Minimal Dependency Policy

Restrict workspace dependencies to this pinned set plus standard library modules.

- CLI parsing and completions: `clap`, `clap_complete`.
- Serialization and TOML manifests: `serde`, `serde_json`, `toml`.
- Embedded persistence: `rusqlite` (configured cleanly for offline Nix builds and bundled fallback).
- Errors and XDG paths: `thiserror`, `anyhow`, `directories`.
- Atomic staging and tests: `tempfile`, `assert_cmd`, `proptest`.

## Core Trait and Adapter Interfaces

### 1. Safe Process Execution (`ProcessRunner`)

`ProcessRunner` executes external commands via explicit argument vectors (`std::process::Command`). It never constructs `sh -c` strings from paths, filenames, or user input.

```rust
pub struct ProcessSpec {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    pub env_clear: bool,
    pub env_overrides: Vec<(OsString, OsString)>,
    pub timeout: Option<Duration>,
}

pub trait ProcessRunner {
    fn run(&self, spec: &ProcessSpec) -> Result<ProcessOutput, AdapterError>;
    fn run_interactive(&self, spec: &ProcessSpec) -> Result<i32, AdapterError>;
}
```

- `StdProcessRunner` enforces explicit working directories, bounded timeouts, and process termination on deadline expiration.
- Path arguments containing spaces, leading `-`, quotes, Unicode, or trailing newlines pass verbatim as `OsString` entries.

### 2. Toolchain Discovery (`ToolchainAdapter`)

`ToolchainAdapter` replaces brittle shell scripts in `television/cable/tasks.toml` with static marker detection and typed commands (`D-08`).

```rust
pub enum ToolchainKind { Rust, Zig, Go, Cpp, Python }
pub enum ToolchainAction { Build, Test, Lint, Format, Check, Doc, Run }

pub trait ToolchainAdapter {
    fn kind(&self) -> ToolchainKind;
    fn detect(&self, project_root: &Path) -> bool;
    fn is_provisional(&self) -> bool;
    fn discover_actions(&self, project_root: &Path, caps: &CapabilityReport) -> Vec<ToolchainCommand>;
    fn command_for(&self, project_root: &Path, action: ToolchainAction, extra_args: &[OsString]) -> Result<ProcessSpec, AdapterError>;
}
```

| Language | Adapter Struct | Primary Tool | Detection Markers | Status |
|---|---|---|---|---|
| Rust | `RustToolchainAdapter` | `cargo` | `Cargo.toml` | Stable |
| Zig | `ZigToolchainAdapter` | `zig` | `build.zig`, `build.zig.zon` | Stable |
| Go | `GoToolchainAdapter` | `go` | `go.mod`, `go.work` | Stable |
| C / C++ | `CppToolchainAdapter` | `xmake` | `xmake.lua`, `CMakeLists.txt`, `meson.build`, `compile_commands.json` | Provisional (`xmake` default) |
| Python | `PythonToolchainAdapter` | `uv` | `pyproject.toml`, `uv.lock`, `requirements.txt` | Stable |

- Never auto-run `.envrc`, `.venv/bin/activate*`, `Justfile`, `Makefile`, or `.nvim-tasks.json` during passive detection (`Untrusted Repository` rule).
- `CppToolchainAdapter::is_provisional()` returns `true`. It uses `xmake` when `xmake.lua` exists and detects CMake or Meson markers without emitting incomplete commands.

### 3. Workstation Adapters

- `CapabilityDetector`: probes installed workstation tools with bounded timeouts. Covered binaries include `git`, `tmux`, `nvim`, `fish`, `tv`, `fzf`, `zoxide`, and `spf`. It also probes `cargo`, `zig`, `go`, `xmake`, `uv`, `delta`, `difft`, `glow`, `btop`, `kubectl`, `oc`, `obsidian`, and `flatpak`.
- `GitAdapter`: computes canonical worktree root (`--show-toplevel`), linked worktree metadata (`--git-dir` vs `--git-common-dir`), and NUL-delimited `status --porcelain=v1 -z`.
- `TmuxAdapter`: computes deterministic `Session Identity` (`<sanitized_basename>-<hash6>`), verifies canonical path collisions, and manages `@aikya_repo`, `@aikya_worktree`, and `@git_branch` metadata.
- `NeovimAdapter`: enforces private `0700` `Runtime Root`, `flock` serialization, 6-point verification, and headless MessagePack RPC forwarding (`--create` separated from focus-only open).
- `PickerAdapter`: selects `tv` when present on `PATH` and falls back automatically to `fzf` or POSIX prompts when absent.

## CLI Command Surface and Global Flags

Global options apply before any subcommand: `--json`, `--tsv`, `--quiet`, `--config <PATH>`, `--project <PATH>`, `--no-interactive`, and `--yes`.

| Subcommand | Subactions / Arguments | Purpose |
|---|---|---|
| `init` | `[--template ID] [--name NAME] [--force]` | Create `.aikya.toml`, `.aikya.db`, and register project |
| `project` | `resolve [PATH]`, `info`, `list`, `register` | Resolve canonical project root and manage `registry.db` |
| `lifecycle` | `status`, `phases`, `transitions`, `advance`, `reopen`, `history`, `migrate` | Inspect and transition pinned lifecycle phases |
| `template` | `list`, `show <ID>`, `validate <PATH>` | Inspect or validate built-in and custom TOML templates |
| `requirement` | `add`, `list`, `show <ID>`, `update`, `transition` | Manage `requirement` work items |
| `issue` | `add`, `list`, `show <ID>`, `update`, `transition`, `link`, `unlink` | Manage `issue`, `epic`, and `defect` work items and DAG links |
| `task` | `add`, `list`, `show <ID>`, `update`, `transition`, `discover` | Manage `task` work items and discover toolchain actions |
| `milestone` | `add`, `list`, `show <ID>`, `status <ID>`, `transition` | Track milestones and computed progress |
| `deliverable` | `add`, `list`, `show <ID>`, `submit`, `accept`, `reject` | Track required phase deliverables and evidence digests |
| `approval` | `request`, `list`, `approve <ID>`, `reject <ID>`, `revoke <ID>` | Record explicit gate and trust decisions |
| `work` | `ready`, `blocked`, `search <QUERY>`, `graph [<ID>]`, `next` | Query unblocked DAG items and FTS5 index |
| `run` | `<KIND> [--toolchain K] [--work-item ID] [--dry-run] [-- ARGS...]` | Execute safe toolchain argv and record `WorkflowExecution` |
| `workspace` | `open`, `list`, `switch`, `close`, `layout`, `startup`, `runway` | Manage canonical Tmux `Session Identity` and layouts |
| `editor` | `open [--create] [--focus] [--pane ID] [--line N] [--column N] -- PATH...`, `probe` | Route files to verified `Managed Editor` or local fallback |
| `dashboard` | `[--compact]` | Render one-shot text or JSON workstation summary |
| `export` | `[--format jsonl|json] [--out PATH]` | Export deterministic `.aikya-export.jsonl` snapshot |
| `import` | `<PATH> [--replace] [--dry-run]` | Validate and restore JSONL snapshot atomically |
| `doc` | `render [--out DIR]` | Render explicit Markdown status, work-item, and audit summaries |
| `backup` | `create [--out PATH]`, `verify <PATH>`, `list`, `restore <PATH>` | Create and verify SQLite backups with `PRAGMA integrity_check` |
| `doctor` | `[--strict]` | Diagnose executables, permissions, sockets, and database health |
| `config` | `validate`, `show`, `path` | Validate user configuration and `.aikya.toml` |
| `theme` | `get`, `set <dark|light>` | Query or switch unified Rosé Pine theme state |
| `keybindings` | `list`, `check`, `render` | Inspect `Keybinding Registry` bindings across layers |
| `completion` | `<fish|bash|zsh>` | Emit shell completions from the `clap` graph |
| `version` | `[--verbose]` | Print build version and supported schema versions |

## Output Contracts and Exit Codes

### Output Streams and Envelopes

- Emit structured results on `stdout` and human diagnostics on `stderr`.
- Reject combining `--json` and `--tsv` with exit code `2`.
- Reject interactive attach or picker prompts when `--no-interactive` or `--json` is active unless the caller omits `--pick`.
- Wrap `--json` output in `{"schema_version": 1, "ok": true, "result": ...}` or `{"schema_version": 1, "ok": false, "error": {"code": "...", "exit_code": N, "message": "..."}}`.
- Represent non-UTF-8 Unix paths in JSON as `{"display": "...", "bytes_hex": "..."}` without losing raw bytes.

### Stable Exit Codes

| Exit Code | Constant Name | Meaning |
|---:|---|---|
| `0` | `SUCCESS` | Operation succeeded, `--dry-run` completed, or query returned empty list |
| `1` | `OPERATIONAL_ERROR` | Unexpected SQLite, backup, or filesystem I/O failure |
| `2` | `INVALID_USAGE` | Invalid CLI flags, invalid `.aikya.toml`, or invalid template schema |
| `3` | `NOT_FOUND` | Missing entity, missing path, missing workspace, or absent `Managed Editor` without `--create` |
| `4` | `UNAVAILABLE` | Required external program (`tmux`, `git`, `nvim`, or toolchain) is unavailable |
| `5` | `ADAPTER_FAILED` | External command exited non-zero or Neovim RPC failed |
| `6` | `POLICY_REFUSED` | Gate precondition failed, DAG cycle, symlink refusal, collision, timeout, or verification failure |
| `130` | `CANCELLED` | User canceled interactive prompt or sent `SIGINT` |

## Audit Defect Resolutions (`D-01` Through `D-17`)

| Defect | Root Cause in Legacy Shell | Architectural Resolution in Rust and Integration |
|---|---|---|
| `D-01` | Tab-delimited Tmux lookup failed on non-UTF-8 locales and nested subdirs hit `Runway` | Query `#{session_id}` and `#{session_path}` independently and resolve subdirs to Git or project root first |
| `D-02` | `fe`, `frg`, and `code.toml` bypassed `Managed Editor` and dropped line and column | Route all file opens through `aikya editor open --line N --column N --pane ID` without `--create` |
| `D-03` | `git-status.toml` parsed text and stripped ` -> ` prefixes | Read `git status --porcelain=v1 -z` NUL records and map opaque integer IDs to exact bytes |
| `D-04` | Tmux popups and Cable actions interpolated paths into shell strings | Pass `OsString` argv arrays via `ProcessRunner` and NUL-delimited `0600` request files |
| `D-05` | Conditional `flock` and overly broad leaf symlink checks failed on Nix store links | Require `flock` on creation and reuse, and restrict symlink rejection to mutable runtime state |
| `D-06` | `bin/sync` symlink checks conflicted with Home Manager links | Separate Nix Home Manager ownership from legacy Fedora `bin/sync` paths via [Nix Packaging](nix-packaging.md) |
| `D-07` | `theme-switch` targeted legacy Neovim path while NixOS used NVF `michi_theme` | Support explicit Neovim adapter target (`core.theme` and NVF bridge) and single variant state |
| `D-08` | Divergent root detectors and broken `tasks.toml` static CMake and GDB strings | Centralize marker detection and safe action discovery in `aikya-adapters` `ToolchainAdapter` |
| `D-09` | Kubernetes preview re-read mutable `current-context` separately from source | Pin selected `context` and `namespace` into preview argv and distinguish empty from unreachable |
| `D-10` | Implicit Flatpak Obsidian assumption and single `NOTES_DIR` default | Configure named vault roots and URI launcher in user config while keeping local notes read-only |
| `D-11` | Tmux rename broke name-based session lookup and prompt-free kills risked data | Key workspaces by canonical root metadata and guard destructive session and Git actions |
| `D-12` | AI launch windows lacked opt-in output capture persistence | Keep `tmux/scripts/ai-launch` untouched and preserve opt-in `--capture` under `Runtime Root` |
| `D-13` | `tests/run_all.py` relied on host plugins and lacked Cargo and Nix gates | Pin `Cargo.lock` and offline `flake.nix` checks separated from external network and GUI suites |
| `D-14` | Unfiltered directory scan and naive `tac` ordering slowed discovery | Bound marker discovery, rank recent roots via Zoxide and mtime, and scope Git hooks to pane IDs |
| `D-15` | Hardcoded `/usr/bin/fish` failed on Nix profiles | Parameterize shell binary path per module and verify all 7 layers in `Keybinding Registry` |
| `D-16` | Superfile shared `lastdir` file mtime raced under concurrent instances | Keep `spf-cd` strict `shlex.split` validation and prefer explicit `spf-editor` directory choices |
| `D-17` | Lifecycle test asserted internal Zoxide `db.zo` filename (Zoxide 0.11 wrote `db.txt`) | Test public `zoxide query -l` behavior and immutable directory checksums |
