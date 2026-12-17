# Terminal capabilities

## Observed stack (this machine)

| Layer | Value |
|-------|-------|
| OS | Fedora Linux 45 (COSMIC), kernel 7.3.6 |
| Session | Wayland (`XDG_SESSION_TYPE=wayland`, `WAYLAND_DISPLAY=wayland-1`) |
| Emulator | `cosmic-term` |
| Outer `TERM` | `xterm-256color` |
| `COLORTERM` | `truecolor` |
| tmux | 3.8 |
| tmux internal `TERM` | `tmux-256color` |
| Shell | Fish 4.6.0 |
| Editor | Neovim 0.13 (Base46) |

## Configured capabilities

- **True colour**: `terminal-overrides ",*256col*:Tc"` and `",xterm*:Tc"`.
  cosmic-term advertises truecolor; RGB passes through.
- **Undercurl / styled underline**: `Smulx` and `Setulc` overrides, used by
  Neovim LSP diagnostics.
- **Extended keys**: `terminal-features ",xterm*:extkeys"` so modified keys
  reach Neovim correctly.
- **OSC 52 clipboard**: `Ms` override + `set-clipboard on`; enables remote and
  nested copy without a local X/Wayland provider on the remote.
- **Mouse / focus / bracketed paste**: `mouse on`, `focus-events on`; paste is
  on by default in tmux 3.x.
- **Resizing**: `window-size latest`, `aggressive-resize on` for multiple
  clients of different sizes.

## Deliberate non-defaults

- `allow-passthrough on` (guarded for `tmux >= 3.3` in `conf/options.conf`) —
  lets the active pane forward Kitty graphics protocol sequences (e.g., Neovim
  dashboard PNG) while keeping background panes blocked; skipped on `tmux 3.2a`
  (RHEL 9) where the option is unavailable.
- No global `TERM` override is exported. We never set `TERM=xterm-256color`
  for applications; tmux provides `tmux-256color` internally.
- No terminfo overrides copied blindly from old configs beyond the justified
  `Tc`/`Smulx`/`Setulc`/`Ms`/`extkeys` entries.

## Graceful fallbacks

- Terminal without truecolor → tmux falls back to 256 colours; the palette is
  chosen from the 256-colour-safe range (Rose Pine values are standard).
- Remote host missing `tmux-256color` → copy terminfo
  (`infocmp -x tmux-256color | ssh host 'tic -x -'`) or set
  `default-terminal screen-256color` for that host only.
- No clipboard provider → OSC52 (if terminal supports it) or tmux buffers.
- No Nerd Font → icons degrade to glyph boxes; functionality is unaffected
  (all bindings are letters, not icons).

## Verification commands

```bash
echo "$TERM $COLORTERM"
tmux display-message -p '#{client_termname}'
tmux show -g default-terminal
infocmp tmux-256color | grep -E 'Tc|RGB|Smulx|Ms'
```

## Not assumed

- Sixel/Kitty graphics through cosmic-term are **not** assumed. Image previews
  use `chafa` Unicode blocks when installed; `allow-passthrough on` is guarded
  for `tmux >= 3.3` (active pane forwards Kitty graphics when supported by the
  outer terminal, and is skipped on `tmux 3.2a`).