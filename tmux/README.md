# tmux Workstation

A modular, measured, Rose Pine–themed tmux configuration engineered as a
persistent project workspace and terminal-native development environment.

- **tmux 3.8** · Fedora 45 · cosmic-term (Wayland) · Fish 4 · Neovim (Base46)
- Prefix: `C-Space` (secondary `C-b`), vi copy-mode, native statusline
- Cold start **~31ms** (was ~102ms) · config reload **~28ms** (was ~105ms)
- No per-tick subprocesses in the statusline; git branch is event-cached

## Quick start

In Kitty, run `dev ~/Projects/go-hello` at the Fish prompt, or use
`Ctrl+Shift+F12` to pick a project. Read the daily workflow with
`dev --guide`. [Kitty, Fish, tmux and Neovim workflow](docs/WORKFLOWS.md)

```bash
# Config lives at ~/.config/tmux and is auto-loaded by tmux.
tmux                       # start / attach
# inside tmux:
#   prefix + f   project sessionizer (create or reuse a session)
#   prefix + w   workspace layout menu (general/go/python/rust/cpp/zig/infra/monitor)
#   prefix + a   searchable TUI app launcher
#   prefix + D   dashboard
#   prefix + ?   keybinding reference
#   prefix + r   reload config
```

Validate and inspect:

```bash
~/.config/tmux/scripts/healthcheck        # dependency + config diagnostics
~/.config/tmux/tests/run-all.sh           # all isolated-socket test suites
N=100 ~/.config/tmux/benchmarks/bench.sh ~/.config/tmux/tmux.conf local
```

### Test suites (all isolated sockets)

| Suite | Covers |
|-------|--------|
| `smoke-test` | config load, reload idempotency, prefix, cwd, themes |
| `workflow-test` | session identity/collisions/symlinks, workspace idempotency |
| `persistence-test` | resurrect save → kill → restore (names, layout, cwd, no replay) |
| `integration-test` | multi-client attach, nested tmux, server isolation |
| `copy-test` | copy-mode selection, Unicode/multiline buffers, OSC52 |
| `nvim-nav-test` | Neovim split ↔ tmux pane routing (C-h/j/k/l), edge vs internal |
| `popup-test` | display-popup execution, cwd, client/session safety |
| `theme-test` | fzf/bat/btop/k9s/television/superfile/delta/glow/starship adapters, determinism, no-clobber |

## Layout

```
~/.config/tmux/
├── tmux.conf            # entry point: explicit, ordered sourcing
├── conf/                # one responsibility per file
│   ├── core.conf        # server identity, shell, prefix, history
│   ├── terminal.conf    # TERM, truecolor, undercurl, OSC52, mouse
│   ├── options.conf     # copy-mode, passthrough policy, misc
│   ├── keymaps.conf     # prefix keymap + descriptions
│   ├── navigation.conf  # directional nav/resize, window cycling
│   ├── sessions.conf    # session lifecycle policy
│   ├── clipboard.conf   # copy-mode-vi + clipboard strategy
│   ├── statusline.conf  # native, low-overhead statusline
│   ├── hooks.conf       # event-driven cached state (git branch)
│   └── plugins.conf     # minimal plugin set, once-per-server load
├── themes/
│   ├── palette.conf     # semantic palette (documented source of truth)
│   ├── dark.conf        # Rose Pine
│   └── light.conf       # Rose Pine Dawn
├── scripts/             # small, auditable helpers (bash, strict mode)
├── layouts/             # declarative workspace layouts
├── benchmarks/bench.sh  # isolated-socket startup/reload benchmark
├── benchmarks/idle.sh   # idle CPU + RSS (detached/attached)
├── tests/               # run-all + 8 isolated-socket suites
├── docs/evidence/       # real ANSI terminal captures (dark/light)
└── docs/                # architecture, workflows, performance, etc.
```

## Design principles

1. **Correctness before optimization** — every option is explicit; nothing
   relies on `tmux-sensible` or hidden defaults.
2. **Measurement before claims** — see [docs/PERFORMANCE.md](docs/PERFORMANCE.md).
3. **Native before dependencies** — statusline is native formats; git branch
   is event-cached, not polled.
4. **Event-driven before polling** — hooks, not timers, update cached state.
5. **Project-aware, idempotent sessions** — stable path-hash identity.
6. **Operational safety** — no auto-run build/deploy commands; no automatic
   process replay; `allow-passthrough on` guarded for `tmux >= 3.3` (active
   pane forwards Kitty graphics while background panes stay blocked).

## Documentation

| Doc | Contents |
|-----|----------|
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | loading order, decisions, trade-offs |
| [docs/KEYBINDINGS.md](docs/KEYBINDINGS.md) | complete key reference |
| [docs/PERFORMANCE.md](docs/PERFORMANCE.md) | baseline vs final, methodology |
| [docs/PLUGINS.md](docs/PLUGINS.md) | plugin inventory + justification |
| [docs/WORKFLOWS.md](docs/WORKFLOWS.md) | sessions, workspaces, dev flows |
| [docs/REMOTE.md](docs/REMOTE.md) | SSH, nested tmux, clipboard |
| [docs/FISH.md](docs/FISH.md) | Fish shell integration |
| [docs/TERMINAL.md](docs/TERMINAL.md) | terminal capabilities & fallbacks |
| [docs/TUI.md](docs/TUI.md) | app ecosystem, launcher, dashboard, themes |
| [docs/evidence/](docs/evidence/) | real ANSI terminal captures (dark/light) |

## Rollback

The previous configuration is preserved as `tmux.conf.bak-YYYYMMDD`. To
restore: `cp tmux.conf.bak-* tmux.conf && tmux source-file ~/.config/tmux/tmux.conf`.
No live server was terminated during development; all tests/benchmarks used
isolated sockets (`tmux -L <name>`).
