# Workflows

## Sessions are project workspaces

- `prefix f` opens the **sessionizer**: fuzzy project discovery via `fd`
  (respects `.gitignore`, depth-limited, skips `node_modules`, `target`,
  `.venv`, caches, etc.), cached at `$XDG_CACHE_HOME/tmux/projects.txt`
  (TTL 1h, override `TMUX_PROJECT_CACHE_TTL`, roots via `TMUX_PROJECT_DIRS`).
- Selecting a project **creates or reuses** a session. Reuse is idempotent.
- Session name = sanitized basename + short hash of the canonical path, so
  `~/work/api` and `~/personal/api` are distinct sessions.
- Symlinks resolve to one canonical session.
- Works inside and outside tmux (switch-client vs attach).

```bash
scripts/sessionizer                # pick a project
scripts/sessionizer --sessions     # switch existing sessions
scripts/sessionizer --recent       # recent projects
scripts/sessionizer --refresh      # rebuild cache
scripts/sessionizer /path/to/proj  # open a specific dir
```

### Cleanup
Sessions are never auto-destroyed while processes run. Remove explicitly:
`prefix X` (confirm) or `tmux kill-session -t <name>`. To close only empty
sessions: `tmux list-sessions -F '#{session_name} #{session_windows}'` and
review before killing.

## Workspaces / layouts

`prefix w` opens the layout menu for the current pane's directory. Layouts are
declarative files in `layouts/`:

```
name | optional-command
```

`scripts/workspace <kind> [path]` opens only missing windows (idempotent),
with the project cwd, and **never auto-runs** build/test/deploy/ssh. Commands
shown in layouts are hints; you run them yourself in the created shell.

Kinds: `general`, `go`, `python`, `rust`, `cpp`, `infra`, `monitor`.

```bash
scripts/workspace go ~/src/service
scripts/workspace monitor            # btop + logs + shell
```

### Language notes
- **Go:** `run`/`test` windows; run `go test ./...`, `dlv` manually.
- **Python:** `repl`/`test`; use `uv run python`, `uv run pytest` (never the
  global interpreter).
- **Rust:** `build`/`test`/`clippy`; `cargo build/test/clippy` manually.
- **C/C++:** `cmake`/`build`/`debug`; `cmake -B build -G Ninja`, `ninja -C build`.
- **Infra:** `tf`/`k8s`/`ssh`/`logs`; no mutation commands are executed.

## Representative development flow

1. `prefix f` → pick project → session created/reused.
2. `prefix w` → `general` (or language) layout.
3. In `nvim`, `C-h/j/k/l` moves across editor splits and tmux panes.
4. Run build/test in their windows; inspect output.
5. `prefix g` → lazygit popup for staging/commits.
6. `prefix S` → switch project; the old session and its processes persist.
7. Detach (`prefix d`); reattach later and everything is still live.

## Persistence

- **Live processes persist** as long as the tmux server runs (normal tmux).
- **Structural restore** (after reboot/server restart): resurrect.
  - Save: `prefix + C-s` (resurrect default) or `scripts/…` via TPM.
  - Restore: `prefix + C-r`.
  - Continuum autosaves structure every 15 min.
  - Restore is **explicit** (`@continuum-restore off`); no surprise command
    replay. Pane contents are not captured. Neovim restores via its own
    `persistence.nvim` (`<leader>qs`), not by replaying shell commands.
- Storage: `~/.local/share/tmux/resurrect/`.

### What restoration cannot do
It cannot reconstruct arbitrary process state, in-memory data, or running
servers. It restores names, layout, and working directories. Treat it as
workspace scaffolding, not process checkpointing.

## Theme workflow

- `prefix u` → dark/light. Or `scripts/theme-switch dark|light`.
- Applies to the live server; sessions and processes are untouched.
- Selection persists in `themes/active.theme`.
- `scripts/theme-gen <variant>` emits `$XDG_CACHE_HOME/tmux/palette.env` for
  app adapters. See docs/TUI.md for live-reload support per app.