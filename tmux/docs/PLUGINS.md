# Plugins

Runtime loading is done once per server with `run-shell -b` (see
`conf/plugins.conf`). TPM is used for install/update only. Pinned/known-good
revisions are whatever is installed under `~/.tmux/plugins`; run
`prefix+U` to update explicitly.

| Plugin | Kept? | Why |
|--------|:----:|-----|
| `tmux-plugins/tmux-yank` | ✅ | System clipboard (Wayland `wl-copy`, X11 `xsel`, OSC52). Handles `prefix+y`, mouse copy. |
| `tmux-plugins/tmux-resurrect` | ✅ | Save/restore workspace **structure** (sessions/windows/layouts/cwd). `session` strategy for Neovim. |
| `tmux-plugins/tmux-continuum` | ✅ | Automatic structural save every 15 min. **Restore off** (explicit only). |
| `christoomey/vim-tmux-navigator` | ✅ | Authoritative `<C-h/j/k/l>` routing between Neovim splits and tmux panes; Neovim side already integrated. |
| `tmux-plugins/tmux-sensible` | ❌ | Dropped. Every option it sets is now explicit; avoids hidden overrides and ordering surprises. |
| `tmux-plugins/tmux-cpu` | ❌ | Replaced by native formats; forked a shell per interval. |
| `tmux-plugins/tmux-battery` | ❌ | Same; laptop battery is a per-second-changing value not worth a fork. Add a cached hook if needed. |
| `tmux-plugins/tmux-online-status` | ❌ | Network probe on a timer; violates "no periodic process spawning" and can hang offline. |
| `fabioluciano/tmux-powerkit` | ❌ | Heavy statusline framework with polling. Native statusline is faster and matches Base46. |
| `tmux-fzf` / `tmux-sessionx` | ❌ | Overlap with our sessionizer; one session manager only. |
| `tmux-thumbs` | ❌ | Not needed; copy-mode + yank covers the workflow. |
| `dracula/tmux` etc. | ❌ | Theme is native Rose Pine, synchronized with Base46. |

## Rules enforced

- No plugin installation/update during server startup.
- Missing plugin files are guarded; tmux remains fully usable.
- Plugins are loaded once (`@plugins_loaded`) so reloads don't duplicate
  hooks or background save loops.
- No unreviewed remote install scripts are executed.

## Adding a plugin

1. Add `set -g @plugin 'owner/repo'` to `conf/plugins.conf`.
2. Install with `prefix+I`.
3. Add a guarded `run-shell -b` load line in the once-per-server block.
4. Document it here with justification.
5. If it binds keys, audit against `docs/KEYBINDINGS.md`.