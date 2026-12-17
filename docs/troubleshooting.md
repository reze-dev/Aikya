# Troubleshooting Guide

## 1. Kitty Opens Plain Fish Instead of Attaching Tmux
- **Expected bypasses:** `kitty-shell` intentionally bypasses Tmux when invoked with an explicit command (`kitty ... <cmd>`), non-TTY stdio, nested `$TMUX`, SSH (`$SSH_CONNECTION`), or `Ctrl-Shift-F10` (standalone Fish OS window).
- **Check:** Run `KITTY_SHELL_DRY_RUN=1 ~/.config/kitty/kitty-shell` inside an interactive Kitty tab to see whether `attach:<session>` or `bypass:<reason>` is selected.
- **Check Tmux config:** Run `tmux -L test -f ~/.config/tmux/tmux.conf new-session -d -s check && tmux -L test kill-server` to verify zero config syntax errors.

## 2. Files Selected in `Prefix T` (`tv`), `Prefix e` (`spf`), or `Prefix .` (`palette`) Open a New `nvim` Instead of Routing
- **Cause:** Non-`--create` callers only route to an already-live, 6-point-verified managed Neovim instance for that Tmux session. If no managed editor exists yet (or it exited/crashed), they intentionally fall back to local `nvim` without spawning a window.
- **Fix:** Press `Prefix E` to create or focus the session's designated managed Neovim window, then retry.
- **Inspect metadata:** Run `~/.config/tmux/scripts/editor --print-metadata` inside the session, or test the socket with `~/.config/tmux/scripts/probe-pid <socket> 3`.

## 3. `Ctrl-h/j/k/l` Switches Tmux Panes Inside `tv` or `fzf`
- **Verify plugin option:** Run `tmux show-options -gv @vim_navigator_pattern` — it must include `tv` and `fzf` (`view|vim|nvim|fzf|tv|ssh`).
- **Reload config:** Press `Prefix r` inside Tmux (or run `python3 bin/sync --apply` if `~/.config/tmux/conf/plugins.conf` is out of date).

## 4. `Ctrl-Space` or `Ctrl-b` or `Shift-Left` Inside Tmux Apps
- **`Ctrl-Space` in Neovim:** Press `Ctrl-Space` twice (`send-prefix` forwards literal `C-Space`).
- **`Ctrl-l` in Fish:** Press `Prefix C-l` to clear the terminal inside Tmux.
- **`Shift-Left` in Superfile:** Use `H` inside Tmux (`S-Left` switches Tmux windows).

## 5. `bin/sync --rollback` Refuses Due to Fingerprint Mismatch
- **Cause:** One or more managed files were modified on disk after `bin/sync --apply`.
- **Fix:** Inspect the diff between the live file and `~/.local/state/aikya/backups/<backup_id>/preimages/`, back up or merge your edits, and restore manually if desired. Do not delete the backup manifest until verified.

## 6. Theme Did Not Update in Running Tools
- **Kitty:** Ensure Kitty was launched with `kitty.conf` (`allow_remote_control no`, `include active-theme.conf`). Running `~/.config/tmux/scripts/theme-switch dark|light` sends `SIGUSR1` to your `kitty` processes.
- **Fish / Starship / Bat / Glow:** `fish/conf.d/aikya-theme.fish` refreshes on the next prompt (`fish_prompt` hook) when `palette.fish` mtime changes. Press `Enter` once at an existing Fish prompt.
- **Btop / Superfile / Television:** Some TUIs only read theme files at startup; relaunch the TUI if it was already open.

## 7. `tv` Binary Shadowing Notice
- Phase 0 recorded `/usr/local/bin/tv` shadowing Fedora's `/usr/bin/tv` RPM (`television 0.15.9`). Both work identically with `television/config.toml`, but if an RPM upgrade to `/usr/bin/tv` appears ignored, check `which -a tv` and remove or update `/usr/local/bin/tv`.

## 8. Running Healthcheck & Full Verification
```sh
~/.config/tmux/scripts/healthcheck
python3 scripts/keybinds-check --check --verify-configs
python3 tests/run_all.py
```
