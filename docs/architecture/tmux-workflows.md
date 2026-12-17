# Tmux Workflows Specification

This document defines Tmux `Prefix + A` workflows and `tv` fallback behavior. It also specifies worktree routing, `Managed Editor` checks, and `Keybinding Registry` alignment.

## Architecture Principles

Tmux remains the exclusive workspace runtime. AIKYA uses native Tmux `display-menu` and `display-popup` primitives plus external `tv` and `fzf` pickers.

- No `ratatui`: AIKYA excludes custom terminal UI frameworks and event loops.
- Zero background polling: status updates rely on event-driven hooks (`tmux/conf/hooks.conf`) and explicit user actions.
- Untrusted Repository safety: opening sessions, popups, or layouts never auto-executes `.envrc`, `.venv/bin/activate*`, `Justfile`, `Makefile`, or `.nvim-tasks.json`.
- Untouched AI launcher: `tmux/scripts/ai-launch` keeps its standalone provider boundary and never alters provider configs. Pane capture remains opt-in under `Runtime Root`.

## `Prefix + A` Tmux Menu and Popup Flows

Bind `Prefix + A` (`C-Space A` or `C-b A`) in `tmux/conf/keymaps.conf` to open the AIKYA `display-menu`. Existing `Prefix + a` continues to open the application launcher popup.

```mermaid
flowchart TD
    PA["Prefix + A (display-menu)"] --> M1["s: Project Status (display-popup)"]
    PA --> M2["w: Work Items Ready (tv or fzf popup)"]
    PA --> M3["l: Lifecycle Advance (display-popup)"]
    PA --> M4["t: Run Toolchain Task (tv or fzf popup)"]
    PA --> M5["m: Milestones and Deliverables (display-popup)"]
    PA --> M6["e: Focus or Create Managed Editor"]
    PA --> M7["g: Native Git Workbench (Prefix + g)"]
    PA --> M8["d: Workstation Dashboard (Prefix + D)"]
```

### Menu Entry Routing

Every `Prefix + A` command captures `TMUX_ORIGIN_PANE=#{pane_id}` before launching `display-popup`. It never guesses a focus target inside the popup.

| Menu Key | Label | Target Command | Fallback Behavior |
|---|---|---|---|
| `s` | Project status | `aikya dashboard` inside `display-popup` | Prints plain text summary without external pickers |
| `w` | Ready work items | `aikya work ready --tsv` piped to `tv` | Falls back to `fzf`, then numbered `/dev/tty` menu |
| `l` | Lifecycle status and advance | `aikya lifecycle status` inside `display-popup` | Prompts transition confirmation via `/dev/tty` |
| `t` | Toolchain tasks | `aikya task discover --tsv` piped to `tv` | Falls back to `fzf`, executes via `aikya run` |
| `m` | Milestones and deliverables | `aikya milestone list` inside `display-popup` | Displays text table directly |
| `e` | Managed Editor | `aikya editor open --create --focus --pane #{pane_id}` | Focuses or starts dedicated `edit` window |
| `g` | Git workbench | `tmux/scripts/git-workbench` inside `display-popup` | Uses `fzf` or numbered menu when `tv` is absent |
| `d` | Workstation dashboard | `tmux/scripts/dashboard` inside `display-popup` | Prompts Enter to close when `fzf` is absent |

## Television (`tv`) With Automatic `fzf` Fallback

`PickerAdapter` and shell wrappers select interactive pickers in deterministic fallback order without crashing when optional binaries are missing.

1. Check `command -v tv` (or `PickerAdapter::detect`).
2. If `tv` exists and stdio connects to a TTY, invoke `tv` with `--config-file` and `--cable-dir`.
3. If `tv` is absent on `PATH`, invoke `fzf` with NUL-delimited `--read0 --print0` framing where records hold filenames.
4. If both tools are absent, display a numbered `/dev/tty` menu or exit `0` with a notice.

## Worktree and Managed Editor Routing (`D-01` Through `D-05`)

### Canonical Session Identity and Worktree Isolation (`D-01`)

1. Resolve target paths with NUL-framed `realpath -mz` or Rust `fs::canonicalize`.
2. In Git repositories, resolve the worktree root via `git rev-parse --show-toplevel`. Subdirectories map to that root (`D-01`).
3. Query `#{session_id}` and `#{session_path}` in separate fields or avoid tab-delimited format strings vulnerable to non-UTF-8 locale mangling (`D-01`).
4. Derive `Session Identity` as `<sanitized_basename>-<hash6>` from the full canonical path.
5. If an existing session holds that name with a different canonical path, refuse and exit `6`.
6. Tag linked Git worktrees via event hooks with `@aikya_repo`, `@aikya_worktree`, and `@git_branch` (`Worktree Identity`).
7. When automatic Kitty startup finds no matching project session, attach the shell-only `Runway` (`runway-<hash6(realpath($HOME))>`).

### Private Runtime Root and 6-Point Reuse Verification (`D-02`, `D-04`, `D-05`)

1. If `$XDG_RUNTIME_DIR` is user-owned, non-symlink, mode `0700`, and at most 55 bytes, select `$XDG_RUNTIME_DIR/ak` as `Runtime Root`.
2. Otherwise, create `${TMPDIR:-/tmp}/ak-$(id -u)/ak` with mode `0700`.
3. Acquire a mandatory exclusive `flock` on `$session_dir/lock` before checking or creating a `Managed Editor` (`D-05`).
4. Verify all six `metadata_valid` requirements before reusing a socket:
   - Check that `meta` is a regular non-symlink file.
   - Check that Tmux server socket, PID, and session ID match the target.
   - Check that the owned non-symlink socket resides inside `ed/<key8>/`.
   - Check `/proc/<pid>/cmdline` for `nvim` and `--listen`.
   - Check that the Tmux pane still owns that PID.
   - Run headless `probe-pid` to verify RPC PID lineage.
5. Enforce socket path length at most `100` bytes before spawning Neovim (`sun_path` guard).
6. Never pass `--create` from file pickers (`tv`, `palette`, `git-workbench`, `notes-picker`, `spf-editor`, Fish `fe`, or `frg`).
7. If no verified `Managed Editor` exists, return exit code `3` or run local `nvim --` (`D-02`).
8. Forward paths verbatim via typed MessagePack arrays (`OsString` and `NUL` files). Include optional 1-based line and column values (`D-02`, `D-04`).

## Native Git Workbench (No LazyGit)

AIKYA excludes `lazygit` (`Excluded Tool`). It delivers Git workflows through `tmux/scripts/git-workbench`, `television/cable/git-*.toml`, and Neovim Gitsigns and Snacks pickers.

- Default views stay strictly read-only (`status`, `diff` via `delta` or `difft`, `log`, `branches`, `worktrees`, `stashes`).
- Status discovery uses `git status --porcelain=v1 -z -uall` and opaque integer record IDs instead of parsing ` -> ` text (`D-03`).
- File selection opens inside the verified `Managed Editor` without `--create`.
- Destructive actions (`discard`, `branch-delete`, `stash-drop`, `reset-hard`) require typing an exact confirmation string (`DISCARD`, branch name, `DROP`, `RESET`).

## Superfile, Notes, and Untouched `ai-launch` Boundaries

- **Superfile (`Prefix + e`)**: `spf-route` exports `EDITOR=spf-editor` strictly on the `spf` child process. `spf-editor` forwards files without `--create` and prompts `current workspace`, `new workspace`, or `cancel` for directories (`D-16`).
- **Standalone Fish `spf`**: validates Superfile `lastdir` strictly with `spf-cd` (`shlex.split` accepting only `["cd", abs_dir]`), never `source` or `eval`.
- **Notes (`Prefix + N`)**: `notes-picker` browses `$NOTES_DIR` read-only with `glow` previews and passes encoded `obsidian://open` URIs only on explicit selection (`D-10`).
- **AI Launch (`tmux/scripts/ai-launch`)**: remains untouched in provider selection, credentials, and orchestration. Pane capture (`--capture`) runs only on explicit user invocation and writes `0600` sanitized files inside `Runtime Root` (`D-12`).

## Keybinding Registry Alignment

Register `Prefix + A` in both `tmux/conf/keymaps.conf` and `registry/keybinds.toml` under `layer = "tmux"`, `scope = "prefix"`.

1. Verify that `A` is unbound under Tmux `prefix` and `root` tables in `registry/keybinds.toml`.
   Note: `A` appears only in Superfile `selection` scope.
2. Add the `Prefix + A` binding entry in `registry/keybinds.toml` pointing to `source = "tmux/conf/keymaps.conf"`.
3. Run `scripts/keybinds-check --check` to confirm zero collisions and zero unresolved shadows across all 7 layers (`D-15`).
4. Regenerate `KEYBINDS.md` via `scripts/keybinds-check --generate KEYBINDS.md` during Stage B integration.
5. Keep `tmux 3.2a+` compatibility guards in `tmux/conf/*` and `kitty/kitty-shell` SSH bypass active (`D-15`).
