# 10: Unified dark/light Rosé Pine theme switching across all layers

**What to build:** Deliver cohesive dark (`rosepine`) and light (`rosepine-dawn`) visual theming driven from one shared Base46-aligned semantic palette. Running `theme-switch dark|light` (directly or via `Prefix u`) updates every active terminal, multiplexer, editor, shell, fuzzy finder, diff viewer, pager, and TUI adapter together without killing sessions, introducing background daemons, or creating false drift in `sync --dry-run`.

**Blocked by:** 04: Kitty and Tmux runtime, multi-worktree isolation, and RHEL SSH portability; 05: Discovery and routing across Television, Fzf, Zoxide, Superfile, and Neovim; 06: Native Git workflow with Delta, Difftastic, Television, Tmux, and Neovim; 07: Obsidian vault, Glow previews, and Tealdeer documentation workflows; 08: Language toolchains, adaptive workspace layouts, and untrusted-hook safety; 09: DevOps, API/DB, monitoring, and optional AI CLI workflows

**Status:** resolved

- [x] `Prefix u` invokes `theme-switch` cleanly and switches Kitty (`active-theme.conf` + `SIGUSR1` without enabling remote control sockets), Tmux, and Neovim (`base46-theme` state + live RPC to active managed sockets) synchronously
- [x] Downstream adapters and configs update cleanly for both dark and light variants across Fish, Fzf, Television, Starship, Bat (`bat` config + `tmTheme`), Git/`delta`, Glow, Superfile, Btop, and K9s without touching excluded tools
- [x] Running `sync --dry-run` reports clean state regardless of whether dark or light mode is currently active
- [x] Automated tests verify deterministic dark/light palette generation, live Tmux/Neovim/Kitty reload safety, and accessible contrast across both variants

## Comments

Verified Milestone 10 implementation:
- `tmux/scripts/theme-gen` deterministically emits all 13 Rosé Pine (`dark` / `light`) adapters under `${XDG_CACHE_HOME:-$HOME/.cache}/aikya/theme/` (`palette.env`, `palette.fish`, `fzf.sh`, `fzf.fish`, `starship.toml`, `delta.gitconfig`, `glow-style.json`, `tmux-dark.tmTheme`, `tmux-light.tmTheme`, `btop.theme`, `k9s-skin.yaml`, `superfile-theme.toml`, `television-theme.toml`) with zero LazyGit artifacts and without clobbering `sync`-managed files.
- `tmux/scripts/theme-switch` synchronously switches Tmux (`active.theme` + `tmux source-file`), Kitty (`active-theme.conf` + `pkill -USR1` with `allow_remote_control no`), Neovim (`base46-theme` + live MessagePack RPC via `tmux/scripts/theme-rpc.lua` across `probe-pid`-verified `nvim-managed-*.sock` sockets, refreshing `lualine`), and `runtime_theme_state` adapters for Television, Superfile, Btop, and K9s (preserving `btop.conf`, built-in `superfile/theme/*`, and unmanaged `k9s/config.yaml`).
- `tmux/themes/{dark,light}.conf` wrap 3.3+/3.4+ options (`popup-border-*`, `menu-*`, `copy-mode-*`) for RHEL 9 `tmux 3.2a` portability; `fish/conf.d/aikya-theme.fish` loads `palette.fish` & `fzf.fish` via a zero-subprocess `fish_prompt` hook; `sync.d/00-core.json` and `sync.d/10-theme.json` preserve `sync --dry-run` drift invariance across dark and light switches.
- Verification commands passed after final edits:
  - `python3 tests/run_all.py` -> `python_tests: PASS` (78 tests including `tests/test_theme_switch.py`), `fish_syntax: PASS`, `keybinds_check: PASS` (192 bindings, 0 collisions), `nvim_check: PASS`, `tmux_suites: PASS` (all 8 suites including 39 checks in `tmux/tests/theme-test.sh`).
  - `python3 bin/sync --dry-run` -> clean manifest load across `sync.d/*.json` with 0 target collisions.
