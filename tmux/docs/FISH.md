# Fish integration

Verified on this machine: **Fish 4.6.0**, tmux 3.8, Fedora 45.

## What tmux does

- `default-shell /usr/bin/fish` and `default-command 'exec /usr/bin/fish'`
  (non-login, interactive). We deliberately do **not** use `fish -l`; login
  shells are only needed at the session boundary, not per pane.
- New windows/panes inherit the current pane's directory via explicit
  `-c "#{pane_current_path}"` (verified: a split created with `-c /usr`
  reports `/usr`).
- Fish is POSIX-incompatible, so **all helper scripts are bash or POSIX sh**
  with explicit `#!/usr/bin/env bash`; none are sourced by Fish.

## What Fish provides (managed by `bin/sync`)

The existing `~/.config/fish/config.fish` already handles most of this. To
keep tmux and Fish cooperating, ensure:

```fish
# Do not force TERM; tmux sets it to tmux-256color correctly.
# Ensure the clipboard tool is available:
if type -q wl-copy
    set -gx FISH_CLIPBOARD wl-copy
end
# Keep interactive-only work out of non-interactive shells (already guarded
# by `if status is-interactive`), so background/status helpers stay cheap.
```

Notes:
- Do **not** export a global `TERM` override in Fish; tmux manages it.
- Do **not** run prompt/init frameworks in non-interactive Fish; tmux never
  starts a login shell for helpers.
- Vi-mode: Fish's own key bindings are independent of tmux's prefix. `C-h/j/k/l`
  are intercepted by vim-tmux-navigator at the tmux level (root table), so they
  reach Fish only when no pane switch is possible; Fish line-editing bindings
  on other keys are unaffected.
- History: Fish history is per-user, shared across panes as usual.

## Shell startup cost

`new-window`/`split-window` measured ~8–14ms including Fish startup and the
benchmark harness. This is shell cost, not tmux cost (a minimal shell is
~5–7ms). Fish is the daily driver; the trade-off is intentional.

## Cross-config changes made by this repo

`bin/sync` manages `fish/` (`config.fish`, `conf.d/*.fish`, `functions/*.fish`,
`completions/*.fish`) as regular files deployed to `~/.config/fish/`, while
explicitly preserving `~/.config/fish/fish_variables` and
`~/.config/fish/user.fish` (protected by `BUILTIN_PRESERVED_PATTERNS`). The only
host expectations are that `/usr/bin/fish` exists and the clipboard provider
(`wl-copy` or `xsel`) is on `PATH` — both verified by `scripts/healthcheck`.