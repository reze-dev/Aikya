# TUI ecosystem, launcher, dashboard, themes

## Installed / available (detected on this machine)

| Category | App | Status | Notes |
|----------|-----|:------:|-------|
| Git | `git` + `delta` + `difft` + `tv` | ✅ | `prefix g` (`git-workbench` native popup) |
| Files | `spf` (superfile) | ✅ | `prefix e` (`spf-route` → `spf-editor`) |
| Monitoring | `btop` | ✅ | `prefix m` |
| Kubernetes | `k9s` | ✅ | via launcher / `tv k8s` |
| Fuzzy | `fzf`, `fd`, `tv` | ✅ | `prefix T` (`tv`), `prefix .` (`palette`), `prefix f` (`sessionizer`) |
| Docs | `glow`, `tldr` | ✅ | `prefix N` (`notes-picker`), `tv docs`/`tldr`, launcher |
| System | `fastfetch`, `dust` | ✅ | dashboard / launcher |
| Containers | `lazydocker`, `podman` | ✅ | via launcher / `tv containers` |
| Nav | `zoxide` | ✅ | fish integration + deduplicated `sessionizer` trailing entries |
| Preview | `bat`, `eza`, `delta` | ✅ | fish/tools |

Optional tools (degrade cleanly if uninstalled): `nvtop`, `chafa`, `cava`,
`cbonsai`, `asciiquarium`, `cmatrix`, `tty-clock`, `presenterm`, `navi`, `oc`.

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
  `$XDG_CACHE_HOME/aikya/theme/` (`palette.fish`, `fzf.{sh,fish}`,
  `starship.toml`, `delta.gitconfig`, `glow-style.json`, and downstream themes).
- `scripts/theme-switch dark|light` — applies to the live server, persists
  selection to `themes/active.theme`, updates Kitty (`SIGUSR1`), Neovim
  (`base46-theme` + RPC), and downstream `runtime_theme_state` adapters without
  restarting sessions.

### Synchronizing with Neovim

Neovim writes its active Base46 theme to `$XDG_STATE_HOME/nvim/base46-theme`
(empty ⇒ `rosepine`). `theme-switch dark|light` writes that state file and
sends live Lua RPC (`theme-rpc.lua`) to verified `nvim-managed-*.sock` sockets.

### App theme adapters (implemented)

`scripts/theme-gen <variant>` emits deterministic adapters from the palette:

| App | Artifact | Applied |
|-----|----------|---------|
| tmux | `themes/active.theme` | live (`theme-switch`) |
| kitty | `active-theme.conf` | live (`SIGUSR1`) |
| fzf | `$XDG_CACHE_HOME/aikya/theme/fzf.{sh,fish}` | sourced by helpers & Fish prompt hook |
| starship | `$XDG_CACHE_HOME/aikya/theme/starship.toml` | `STARSHIP_CONFIG` via Fish prompt hook |
| bat | `bat/themes/tmux-{dark,light}.tmTheme` | `BAT_THEME` via Fish / `_theme-env.sh` |
| delta | `$XDG_CACHE_HOME/aikya/theme/delta.gitconfig` | included by `~/.gitconfig` |
| glow | `$XDG_CACHE_HOME/aikya/theme/glow-style.json` | `GLOW_STYLE` via Fish / `notes-picker` |
| btop | `~/.config/btop/themes/aikya-active.theme` | next launch (user `btop.conf` preserved) |
| k9s | `~/.config/k9s/skins/aikya-active.yaml` | `k9s/config.yaml` written only if absent or `# managed by aikya` |
| television | `~/.config/television/themes/aikya-active.toml` | static `config.toml` `theme = "aikya-active"` |
| superfile | `~/.config/superfile/theme/aikya-active.toml` | static `config.toml` `theme = "aikya-active"` (built-in themes preserved) |
| Neovim | `$XDG_STATE_HOME/nvim/base46-theme` + RPC | live on managed sockets (`theme-rpc.lua`) |

Unmanaged `k9s/config.yaml`, `btop.conf`, and built-in `superfile/theme/*`
files are never clobbered. `tests/test_theme_switch.py` and
`tmux/tests/theme-test.sh` enforce these guarantees in isolated `XDG` fixtures.

Interactive helpers (`sessionizer`, `app-launcher`, `keyref`, `playground`,
`dashboard`, `notes-picker`) source `scripts/_theme-env.sh`, which reads
`$XDG_CACHE_HOME/aikya/theme/` and exports `FZF_DEFAULT_OPTS` and `BAT_THEME`.
Fish automatically reloads theme variables via `fish/conf.d/aikya-theme.fish`.

All bundled TUI adapters are generated from the same palette without any
background theme daemon.

## Terminal graphics

- Outer terminal: cosmic-term on Wayland. Sixel/Kitty graphics are **not**
  assumed. On `tmux >= 3.3`, `conf/options.conf` enables
  `allow-passthrough on` (guarded via `#{>=:#{version},3.3}`) so the active
  pane can forward Kitty graphics protocol sequences (e.g., Neovim dashboard
  PNG) while keeping background panes blocked; on `tmux 3.2a` (RHEL 9), the
  option is skipped.
- For image previews in terminals without Kitty graphics support, `chafa` (if
  installed) renders Unicode/ANSI blocks that work through tmux without
  passthrough.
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