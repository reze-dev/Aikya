# AIKYA Performance Benchmarks

Post-integration benchmarks executed with `scripts/bench-aikya` using `hyperfine 1.20.0` under a strictly isolated `$HOME`, `$XDG_*`, `TMUX_TMPDIR`, and private `tmux -L` sockets on Fedora Linux 45 (`tmux 3.8`, `fish 4.9.3`, `nvim 0.13.0-dev`, `tv 0.15.9`), compared against Phase 0 baselines (`2026-12-08`).

## 1. Benchmark Comparison vs. Phase 0 Baselines

| Workload | Phase 0 Baseline (Mean ± σ) | Post-Integration (Mean ± σ) | Min … Max | Delta | Notes |
|---|---:|---:|---:|---:|---|
| **Fish interactive startup** (`fish -ic exit`) | `111.6 ms ± 10.3 ms` | `146.0 ms ± 10.3 ms` | `130.2 ms … 165.2 ms` | `+34.4 ms` | Isolated fresh `$HOME` runs `fish_config theme choose default --no-override` (`14.4 ms`); all 4 `conf.d/aikya-*.fish` drop-ins combined take `5.9 ms`. |
| **Neovim headless startup** (`nvim --headless +qa`) | `22.1 ms ± 5.1 ms` | `22.7 ms ± 7.0 ms` | `17.2 ms … 40.1 ms` | `+0.6 ms (+2.6%)` | Zero regression (`+0.6 ms` within σ). |
| **Tmux cold config load** (`tmux -L bench-cold -f ... new-session -d`) | `30.5 ms ± 1.4 ms` | `39.2 ms ± 5.9 ms` | `32.6 ms … 52.8 ms` | `+8.7 ms` | Reflects RHEL `3.2a` `if-shell -F` version guards and modular `keymaps-{git,notes}.conf` loads under active desktop load. |
| **Tmux warm session create/kill** | `9.1 ms ± 0.2 ms` | `14.2 ms ± 0.8 ms` | `12.2 ms … 15.5 ms` | `+5.1 ms` | Background hooks (`git-branch --set` on `session-created`) execute asynchronously without blocking client input. |
| **Workspace switching / `sessionizer --startup`** | `31.5 ms ± 2.1 ms` | `31.6 ms ± 1.9 ms` | `28.4 ms … 35.2 ms` | `+0.1 ms (+0.4%)` | Identical to Phase 0 baseline. |
| **Project discovery (`fd --max-depth 5`)** | `10.3 ms ± 1.0 ms` | `5.6 ms ± 0.5 ms` | `4.9 ms … 6.4 ms` | `-4.7 ms (-45.8%)` | Measured on isolated `$HOME/Projects` + deployed `~/.config/` tree. |
| **Television (`tv list-channels`)** | `4.5 ms ± 0.4 ms` | `6.1 ms ± 0.4 ms` | `5.6 ms … 7.0 ms` | `+1.6 ms` | Loads 25 custom AIKYA `cable/*.toml` channels in `6.1 ms`. |
| **`sessionizer --refresh`** | `40.1 ms ± 1.3 ms` | `24.5 ms ± 2.1 ms` | `22.1 ms … 28.5 ms` | `-15.6 ms (-38.8%)` | Measured on isolated `$HOME/Projects` + deployed `~/.config/` tree. |
| **Neovim RPC PID probe (`probe-pid`)** | `15.0 ms ± 3.2 ms` | `13.4 ms ± 2.7 ms` | `10.8 ms … 20.7 ms` | `-1.6 ms (-11.0%)` | Bounded 3s headless MessagePack RPC verification. |
| **Editor RPC routing (`editor-rpc.lua`)** | N/A (new) | `7.4 ms ± 4.1 ms` | `4.3 ms … 14.8 ms` | baseline | Direct headless `nvim_exec_lua` buffer handoff. |
| **Tmux popup launch (`display-popup -E ... true`)** | N/A (new) | `41.9 ms ± 7.9 ms` | `31.8 ms … 60.6 ms` | baseline | Real attached PTY client popup spawn and teardown. |

## 2. Statusline Subprocess Polling Verification

Verified programmatically in `scripts/bench-aikya` against a live isolated Tmux server:
- `status-interval`: `15`
- `status-left`: `#[align=left] 󰆍 #S #[default]#{?client_prefix,#[fg=#c4a7e7]  PREFIX ,}#{?pane_synchronized,#[fg=#eb6f92]  SYNC ,}#{?window_zoomed_flag,#[fg=#9ccfd8]  ZOOM ,}#[fg=#6e6a86]#{b:pane_current_path} `
- `status-right`: `#[fg=#6e6a86]#H #[default]#{?@aikya_worktree,#[fg=#9ccfd8] 󰙅 #{@aikya_worktree} ,}#{?@git_branch,#[fg=#c4a7e7]  #{@git_branch} ,}#[fg=#908caa] %H:%M #[default]`
- **`#(...)` periodic shell interpolations found:** **`0`**

All Git branch and worktree metadata (`@aikya_repo`, `@aikya_worktree`, `@git_branch`) is refreshed solely by low-frequency event hooks (`client-attached`, `client-detached`, `client-session-changed`, `after-select-window`, `after-select-pane`, `window-linked`, `session-created`, and manual `Prefix G`) in `tmux/conf/hooks.conf`.

## 3. Reproducing

```sh
# Full repeatable isolated run
scripts/bench-aikya

# Quick sanity check
scripts/bench-aikya --quick
```
