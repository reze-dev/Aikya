# Architecture

## Loading order (explicit, predictable)

`tmux.conf` sources files in this order. Order is load-bearing: later files
may override earlier ones intentionally.

1. `conf/core.conf` — server identity, shell, prefix, indices, history
2. `conf/terminal.conf` — TERM, truecolor, undercurl, OSC52, mouse
3. `conf/options.conf` — copy-mode, passthrough policy
4. `themes/palette.conf` — semantic palette (documentation only)
5. `themes/active.theme` **or** `themes/dark.conf` — active colours
6. `conf/keymaps.conf` — prefix keymap
7. `conf/navigation.conf` — root-table nav/resize
8. `conf/sessions.conf` — session policy
9. `conf/clipboard.conf` — copy-mode-vi + clipboard
10. `conf/statusline.conf` — statusline formats
11. `conf/hooks.conf` — event-driven cached state
12. `conf/plugins.conf` — minimal plugins (loaded once, background)

### Why literal `~/.config/tmux` paths

`${TMUX_CONF}` is **not** expanded at config parse time for `source-file`
arguments. Using it there silently loads nothing (a failure mode we hit and
fixed). The entry file therefore uses literal `~/.config/tmux/...` source
paths and exports `TMUX_CONF` into the server environment for keypress-time
use (`display-popup ... ${TMUX_CONF}/scripts/...`) and helper scripts.

## Key decisions

### 1. Modular files, one responsibility each
**Problem:** a single 144-line file with mixed concerns, hidden defaults from
`tmux-sensible`, and a heavy statusline plugin.
**Change:** 10 focused files with an explicit order.
**Alternatives:** one big file (rejected: hard to audit), a framework
(rejected: unnecessary abstraction).
**Trade-off:** more files to open; mitigated by README + healthcheck.

### 2. Native statusline, no polling
**Problem:** `tmux-powerkit` + `tmux-cpu` + `tmux-battery` + `tmux-online-status`
spawned shell/processes on a 5s interval and duplicated Neovim's info.
**Change:** native `#{...}` formats; git branch cached in `@git_branch` and
refreshed only on low-frequency hooks (attach/detach/select) — never on the
5s tick, never per redraw.
**Trade-off:** branch can be stale for a moment after a checkout; `prefix+G`
forces a refresh.
**Measured:** reload 105ms → 28ms; idle process creation ~0 (see PERFORMANCE).

### 3. Plugins loaded once, in background
**Problem:** TPM's `run` sourced plugins synchronously every start (~100ms)
and on every reload.
**Change:** TPM is retained for install/update (`prefix+I`/`prefix+U`) only.
At runtime the four plugins are queued with `run-shell -b` behind a
`@plugins_loaded` guard. Server is attachable in ~30ms; bindings are ready
within ~120ms.
**Trade-off:** for ~120ms after the very first attach, navigator/yank keys may
not yet be bound. Reloads are idempotent and do not spawn duplicate continuum
save loops.
**Alternatives considered:** async whole-TPM (failed: background TPM loses
`TMUX` env and never bound plugins), lazy per-key loading (rejected: complexity).

### 4. One navigation implementation
Neovim already ships `christoomey/vim-tmux-navigator` with `<C-h/j/k/l>` and
`tmux_navigator_no_mappings=1`. tmux loads the matching plugin. We do **not**
add smart-splits or duplicate mappings. The plugin's `ps` check runs only on
a keypress (not polling), which is justified for correct editor/pane routing.
`prefix + h/j/k/l` still select panes directly.

### 5. Session identity by canonical path hash
**Problem:** two projects named `api` would collide as one session.
**Change:** `session_name_for()` = sanitized basename + 6-hex hash of the
`realpath`. Idempotent: existing session is switched to, never duplicated.
Symlinks are resolved, so a symlinked project maps to one canonical session.

### 6. Theme: semantic palette, two complete variants
tmux has no config-time variables, so `dark.conf`/`light.conf` are complete
and generated from the documented `palette.conf` table. `scripts/theme-gen`
emits `$XDG_CACHE_HOME/aikya/theme/` (`palette.fish`, `fzf.{sh,fish}`,
`starship.toml`, `delta.gitconfig`, `glow-style.json`, and downstream themes).
Switching uses `theme-switch dark|light` (atomically updates
`themes/active.theme` and reloads the live server; no restart, no session loss).

### 7. Safety posture
- `allow-passthrough` is enabled on `tmux >= 3.3` via version guard in
  `conf/options.conf` for Kitty graphics (`dashboard_image.lua`); RHEL 9
  `tmux 3.2a` skips it cleanly.
- `set-clipboard on` + OSC52 `Ms` override for trusted outer terminal.
- Workspace layouts never auto-run build/test/deploy/ssh commands.
- Continuum restore is **off**; restoration is explicit (`prefix` + resurrect
  key). Resurrect captures structure, not pane contents, and uses `session`
  strategy for Neovim (never replays arbitrary shell commands).
- `prefix+X` guards session kill; pane/window kills are prompt-free for speed.

## Option scope notes
- Global (`-g`): prefix, shell, terminal, statusline, most UX.
- Window (`-w`): pane-base-index, synchronize-panes, automatic-rename.
- Server (`-s`): escape-time.
- User options (`@`): `@git_branch`, `@plugins_loaded`, plugin config.

## Failure behaviour
- Missing plugin files: guarded by `if-shell '[ -f ... ]'`; tmux runs normally.
- Missing TPM: `prefix+I` shows an actionable message.
- Missing theme file: falls back to `dark.conf`.
- No clipboard provider: tmux buffers + OSC52 still work.
- `source-file -q` keeps a single bad optional file from breaking the server;
  `healthcheck` and `smoke-test.sh` surface real errors.