# Daily workflow in Kitty, Fish, tmux and Neovim

## Open a project

Open Kitty and run this at the Fish prompt to try one of your projects.

```fish
dev ~/Projects/go-hello
```

On the first visit, tmux opens Neovim's dashboard in window 1 (`nvim`) and a Fish prompt in window 2 (`shell`). Both start in the directory you chose. Later visits resume the active window, even if you left a test or server running. Each directory has its own session. Symlinks to the same directory share a session.

| From Fish | Action |
| --- | --- |
| `dev` | Open the current directory. Run it from the project root to keep one session per project. |
| `dev DIRECTORY` | Open a specific directory. Use Tab to complete the path. |
| `dev --pick` | Type part of a directory name, use the preview to identify it, then press Enter. Esc cancels. |
| `dev --sessions` | Choose a running session. |
| `dev --refresh` | Rebuild the directory list after adding a project. |
| `dev --guide` | Open this guide. Press `q` to close it. |

**Kitty shortcut.** Press `Ctrl+Shift+F12` to start the picker in a new tab. Detaching from that tab closes it and leaves the project running in tmux. When you start with `dev` at a Fish prompt, detaching returns you to that prompt. Reload Kitty once with `Ctrl+Shift+F5` if it was already open when these settings were installed. In an existing tmux server, use `prefix r` to reload the bindings.

## Edit, test, review and resume

Here **prefix** means press and release `Ctrl+Space` (or `Ctrl+b`), then press the listed key. Inside Neovim, sequences beginning with `Space` are Normal-mode mappings.

1. **Edit.** Press `f` on the dashboard, or `Space f f` in Normal mode, to find a file. Use `Space f g` to search its contents across the project. Save with `Space w`.
2. **Test.** Press `Space t t` in a supported test to run the nearest case. For a long-running command, press `prefix 2` and run it in Fish. For example, run `go test ./...` in the Go project. Press `prefix 1` to return to the editor.
3. **Review.** Press `prefix g` for the native Git workbench (`git-workbench` using `delta`, `difft`, and `tv` channels) in the current pane's directory. Press `q` / `Esc` to return.
4. **Switch projects.** Press `prefix f` to pick a project or `prefix S` to choose an open session. The first project's processes keep running.
5. **Leave and resume.** Press `prefix d` to detach. Run the same `dev DIRECTORY` later to resume. Live sessions last for the lifetime of the tmux server. After a reboot, start the project again and use `Space q s` to restore a saved Neovim session.

## Shortcuts worth keeping handy

| Action | Keys |
| --- | --- |
| Open a temporary Fish prompt in this pane's directory | `prefix t`, then `exit` to close |
| Place a persistent shell beside or below the editor | `prefix %` for side by side, `prefix "` for top and bottom |
| Move between editor splits and tmux panes | `Ctrl+h/j/k/l` in Normal mode. For tmux panes directly use `prefix h/j/k/l`. |
| Zoom the current pane, then restore the layout | `prefix z` |
| Send Neovim its existing `Ctrl+Space` completion key | Press `Ctrl+Space` twice in Insert mode. tmux forwards the second press. |
| Copy tmux scrollback and paste it | `prefix [`, move to the start, `v` to select, move, `Enter` to copy. Paste with `prefix ]`. |
| Look up a binding | `prefix ?` for tmux. In Neovim press `Space` and wait, or use `Space f k`. |

## Add windows for a larger project

Press `prefix w` in a project pane and choose General, Go, Python, Rust, C/C++, Zig, Infra or Monitor. The layout adds missing named windows in that pane's directory. For example, Go adds `run`, `test`, `logs` and `git` alongside your editor. Select one by its number in the status bar. Run build, test and deployment commands yourself when needed. The Monitor preset starts btop.

The project picker scans `~/Projects`, common source directories and `~/.config`, and caches results for one hour. To limit discovery to your projects, set `set -Ux TMUX_PROJECT_DIRS "$HOME/Projects"` in Fish and run `dev --refresh`. An explicit `dev DIRECTORY` works anywhere.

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
- `scripts/theme-gen <variant>` emits `$XDG_CACHE_HOME/aikya/theme/` adapters
  (`palette.fish`, `fzf.{sh,fish}`, `starship.toml`, `delta.gitconfig`,
  `glow-style.json`, and downstream themes). See `tmux/docs/TUI.md` for live-reload
  support per app.