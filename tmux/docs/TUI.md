# TUI ecosystem, launcher, dashboard, themes

## Installed / available (detected on this machine)

| Category | App | Status | Notes |
|----------|-----|:------:|-------|
| Git | `lazygit` | ✅ | `prefix g` |
| Files | `spf` (superfile) | ✅ | `prefix e` — **this is the file manager** (no yazi) |
| Monitoring | `btop` | ✅ | `prefix m` |
| Kubernetes | `k9s` | ✅ | via launcher |
| Fuzzy | `fzf`, `fd`, `tv` | ✅ | sessionizer + launcher |
| Docs | `glow`, `tldr` | ✅ | via launcher |
| System | `fastfetch`, `dust` | ✅ | dashboard / launcher |
| Containers | `lazydocker` | ✅ | via launcher |
| Nav | `zoxide` | ✅ | fish integration |
| Preview | `bat`, `eza`, `delta` | ✅ | fish/tools |

Not installed (optional): `nvtop`, `posting`, `chafa`, `cava`, `cbonsai`,
`asciiquarium`, `cmatrix`, `tty-clock`, `presenterm`, `navi`, `just` present.

The launcher hides anything not installed; nothing breaks when absent.

## App launcher

`prefix a` → `scripts/app-launcher`. fzf list with icon/category/description.
Availability is checked with `command -v` at launch (cheap, no app init).
Selection opens a floating popup in the current project directory.

Add an entry by editing the `APPS` array in `scripts/app-launcher`
(`name|icon|category|command|description`).

## Dashboard

`prefix D` → `scripts/dashboard`. fastfetch summary + sessions + recent
projects + quick keys. Optional; never auto-opens. No network calls. Enter
opens the sessionizer, Esc closes.

## Monitoring workspace

`prefix w` → `Monitor`, or `scripts/workspace monitor`. Composes btop + logs +
shell. Apps are started by you; nothing resource-heavy runs unless requested.

## Visual playground

`prefix v` → `scripts/playground`. Menu of installed visual apps; launches in a
popup; process ends when the popup closes (no hidden animations). Optional and
on-demand only.

## Theme architecture

- `themes/palette.conf` — semantic palette (dark/light hex table), the single
  documented source of truth.
- `themes/dark.conf` / `themes/light.conf` — complete tmux option sets matching
  Base46 `rosepine` / `rosepine-dawn`.
- `scripts/theme-gen <variant>` — deterministic emitter of
  `$XDG_CACHE_HOME/tmux/palette.env` for downstream adapters.
- `scripts/theme-switch dark|light` — applies to the live server, persists
  selection to `themes/active.theme`, no restart.

### Synchronizing with Neovim

Neovim writes its active Base46 theme to `$XDG_STATE_HOME/nvim/base46-theme`
(empty ⇒ `rosepine`). tmux does not launch Neovim to read colors; it uses the
matching static palette. If you switch Base46 to a different family, update
`themes/dark.conf`/`light.conf` (or extend `theme-gen`) — there is no circular
dependency.

### App theme adapters (implemented)

`scripts/theme-gen <variant>` emits deterministic adapters from the palette:

| App | Artifact | Applied |
|-----|----------|---------|
| tmux | native options | live (`theme-switch`) |
| fzf | `$XDG_CACHE_HOME/tmux/adapters/fzf.sh` + `.fish` | sourced by our fzf scripts; opt-in for your shell |
| bat | `adapters/tmux-<variant>.tmTheme` → `~/.config/bat/themes/` | `bat cache --build` runs automatically |
| btop | `adapters/btop.theme` | copy to `~/.config/btop/themes/` and select |
| k9s | `adapters/k9s-skin.yaml` → `~/.config/k9s/skins/tmux-<variant>.yaml` | `k9s.ui.skin` written when config is absent/ours; next launch |
| lazygit | `adapters/lazygit-theme.yml` → `~/.config/lazygit/config.yml` | written when config is absent/ours; next launch |
| superfile | `adapters/superfile-theme.toml` → `~/.config/superfile/theme/tmux-<variant>.toml` | `theme =` written when config is absent/ours; next launch |
| Neovim | Base46 (separate) | its own theme picker |

k9s, lazygit and superfile configs are only replaced when the file is absent
or begins with `# managed by tmux theme-gen`; an unmanaged user config is never
clobbered (theme files are still installed additively). `tests/theme-test.sh`
enforces this with a temporary `XDG_CONFIG_HOME`. The generated superfile
config sets `ignore_missing_fields = true`, superfile's supported way to run a
partial managed config.

Our interactive helpers (`sessionizer`, `app-launcher`, `keyref`,
`playground`, `dashboard`) source `scripts/_theme-env.sh`, which reads
`palette.env` and exports `FZF_DEFAULT_OPTS` (+ `BAT_THEME` when installed).
To theme fzf globally in Fish, add to `config.fish`:

```fish
test -f ~/.cache/tmux/adapters/fzf.fish; and source ~/.cache/tmux/adapters/fzf.fish
```

All bundled TUI adapters are generated from the same palette. Most TUIs
require a relaunch to pick up a new theme; tmux and our fzf popups switch live
and never kill running apps.

## Terminal graphics

- Outer terminal: cosmic-term on Wayland. Sixel/Kitty graphics are **not**
  assumed. `allow-passthrough` is **off** by default.
- For image previews, `chafa` (if installed) renders Unicode/ANSI blocks that
  work through tmux without passthrough. Enable passthrough per session only
  when a specific image protocol is verified:
  `tmux set -g allow-passthrough on` (session-local), then revert.
- Graceful fallback: text/Unicode listing when no image renderer is present.

## Adaptive behaviour

- Popups use percentage dimensions (`80%–90%`) so they fit laptop and
  ultrawide terminals.
- Statusline drops project/branch in compact mode (`scripts/statusline-toggle`).
- Window names truncate via tmux defaults; `renumber-windows on` keeps indices
  tight.
- Multiple clients: `window-size latest`, `aggressive-resize on`.

## Limitations

- Launcher previews are intentionally minimal (no per-app screenshots) to keep
  it instant.
- No background theme daemon; adapters are explicit.
- Visual apps require installation; the menus simply omit missing ones.
- `chafa`/`nvtop`/`posting` are not installed on this machine.