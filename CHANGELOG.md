# Changelog

## 2026-12-06 — candidate

- Recorded the Fedora workstation baseline, pre-existing Tmux working-tree modifications, and a pre-change Neovim Go lint smoke failure.
- Selected Rosé Pine and the existing tool boundaries rather than introducing another theme or editor distribution.
- Verified Rex CLI, Rune exact-session attachment, terminal output, and Rune detach on socket-only fixtures. Kept the already installed personal service unchanged.
- Staged core terminal/workspace and file-routing changes; those remain gated on behavior tests, independent audit, and recoverable deployment. See [EXECUTION.md](EXECUTION.md).

## Released: UDE-02

- Installed Nu 0.117.0 at user level. Fixed startup without a Cargo env file, switched deprecated syntax to the native API, and limited integration generation to interactive shells. `Alt-a` opens the abbreviation menu without using the Tmux prefix.
- Updated the Starship prompt with native Rosé Pine styles and removed its right-prompt clock duplication. Preserved other configured modules.
- Tested private backup, rollback, and late-edit protection; deployed only the three approved paths. The held core remains a candidate, not part of this release.

## Released: UDE-03 & Neovim `formatting.lua` Go lint fix (2026-12-07)

- Verified UDE-03A (Kitty fragment/shell/sessionizer assembly), `routing-headless` UDE-03B (headless `probe-pid` + `editor-pid.lua`, `palette`, `spf-route`, `spf-editor`, `editor`, `editor-rpc.lua`), and popup delivery (`verify_popups.py` 9/9) against real preimage copies in private fixtures.
- Completed independent UDE-03C transaction audit (`APPROVE`, 0 blocking findings) and re-verified `test_transaction.py` (130/0 `--mode real-preimage`, 128/0 `--mode synthetic`).
- Fixed the baseline Neovim Go lint failure in `nvim/lua/plugins/formatting.lua` (`ensure_mason_path()`, nil `args` reload recovery, `--allow-parallel-runners`, `go.work` root, comma-normalized `--build-tags=`).
- Passed all 4 isolated Neovim check suites (`check.sh`, `check-languages.sh`, `check-debug.sh`, `check-overhaul.sh`), isolated `tmux/tests/run-all.sh` (8/8 suites, 106/106), and `verify_readiness.py` (22/22).
- **Live deployment authorized and completed:** Installed UDE-03 Core (`backup_id=20261207T175216Z-365b19b9`, 16 allowlisted targets, `_theme-env.sh` and UDE-02 untouched, rollback dry-run `rc=0`) and backed up + updated `~/.config/nvim/lua/plugins/formatting.lua` (`diff -rq ~/.config/nvim /home/asuna/Projects/Integration/nvim` empty; live `check.sh` passed `rc=0`). See [evidence/core-release-live-deploy.txt](evidence/core-release-live-deploy.txt).

## Dashboard Rendering & Tmux Passthrough Fix (2026-12-08)

- Enabled `set -g allow-passthrough on` in `tmux/conf/options.conf` (workspace + live) and updated `nvim/lua/core/dashboard_image.lua` to re-check `#{client_termname}|#{allow-passthrough}` dynamically (250 ms TTL), clear Kitty image placements cleanly on `reset()`, and require `>= 68x21` image cells before displaying the PNG panel.
- Recompiled `nvim/lua/core/dashboard_art/*` via `nvim/scripts/compile-dashboard-art.py` using universal `U+2580` (`▀`) half-blocks + spaces and `U+2500..U+259F` `NEOVIM` block banners (eliminating Unicode 16 octants / `𜺏` fallback gaps and `□` glyphs in `cosmic-term` and narrow splits).
- Updated `nvim/lua/core/dashboard.lua` to collapse cleanly to a centered single-column layout when `width < 94` or `height < 24`, clamp `image_sections` stats/menu widths, and sync `cmdheight`/`ruler` across wide/narrow transitions.
- Verified with all 4 live Neovim check scripts, `benchmark.py` (15.25 ms startup mean), `tmux/tests/run-all.sh` (8/8 suites, 106/106), PTY Kitty+Tmux passthrough + resize tests, `test_transaction.py --mode synthetic` (128/0), and `verify_popups.py` (9/0). Backed up prior live files under `~/.local/state/ude-dashboard/backups/20261208T035000Z/`. See [evidence/dashboard-fix-check.txt](evidence/dashboard-fix-check.txt).
