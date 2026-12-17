# 11: End-to-end validation suite, benchmark report, and release documentation

**What to build:** Perform full end-to-end verification across the completed AIKYA environment, benchmark post-integration performance against Phase 0 baselines, confirm zero keybinding collisions, finalize user and maintainer documentation, and validate clean `--dry-run`, `--apply`, and `--rollback` operation via `sync`.

**Blocked by:** 10: Unified dark/light Rosé Pine theme switching across all layers

**Status:** resolved

- [x] Isolated end-to-end test suite passes all 15 required scenarios (Kitty attach/bypass, project & worktree isolation, Television & Superfile routing, special filenames/symlinks, language tooling, Git workflows, Obsidian/notes routing, missing-tool fallback, close/restore, failure recovery, SSH isolation) without touching active user sessions
- [x] Centralized keybinding conflict validator exits cleanly with zero unresolved collisions and produces an accurate generated keybinding reference
- [x] Performance benchmark report compares Fish startup, Neovim startup, Tmux launch, workspace switching, discovery, and routing against Phase 0 baselines using `hyperfine` with zero unapproved regressions
- [x] Final documentation set (`PROJECT.md`, `KEYBINDS.md`, `WORKFLOWS.md`, `CHANGELOG.md`, `ROLLBACK.md`, troubleshooting guide, security/portability assessment, known limitations) is free of stale paths or broken references, and `sync` `--dry-run` / `--apply` / `--rollback` pass cleanly in isolated and live checks

## Comments

Verified on 2026-12-09:
- **End-to-end & full suite (`python3 tests/run_all.py`):** `ALL AIKYA SUITES PASSED` — `python_tests` (`Ran 95 tests in 72.300s`, `OK`, including all 17 tests in `tests/test_e2e.py` covering the 15 scenarios, security guards, and `sync` lifecycle), `fish_syntax` (`fish -n`, PASS), `keybinds_check` (PASS), `nvim_check` (PASS), and `tmux_suites` (8/8 suites, 100% PASS) under strictly isolated `$HOME`, `$XDG_*`, `TMUX_TMPDIR`, and private `tmux -L` sockets.
- **Keybinding validator & generator (`python3 scripts/keybinds-check --check --verify-configs --generate KEYBINDS.md`):** `OK (192 bindings validated across 7 layers; 0 collisions, 0 unresolved shadows)` and `KEYBINDS.md` regenerated cleanly.
- **Benchmarks (`scripts/bench-aikya` + `docs/benchmarks.md`):** Measured via `hyperfine 1.20.0` in isolated `$HOME`/`TMUX_TMPDIR`/`tmux -L` against Phase 0 baselines (`fish` 146.0 ms isolated cold theme-init vs 111.6 ms Phase 0 with all 4 `conf.d/aikya-*.fish` totaling 5.9 ms; `nvim --headless +qa` 22.7 ms vs 22.1 ms; `tmux` cold 39.2 ms vs 30.5 ms; `sessionizer --startup` 31.6 ms vs 31.5 ms; `fd` 5.6 ms vs 10.3 ms; `tv list-channels` 6.1 ms vs 4.5 ms; `sessionizer --refresh` 24.5 ms vs 40.1 ms; `probe-pid` 13.4 ms vs 15.0 ms; `editor-rpc.lua` 7.4 ms; `display-popup` 41.9 ms), and verified `0` `#(...)` statusline subprocess interpolations.
- **Retirement & sync checks:** Retired `integration/` cleanly; updated `PROJECT.md`, `KEYBINDS.md`, `WORKFLOWS.md`, `CHANGELOG.md`, `ROLLBACK.md`, `tmux/docs/{ARCHITECTURE,KEYBINDINGS,TUI,WORKFLOWS}.md`, and added `docs/{troubleshooting,security-portability,known-limitations,benchmarks}.md`. `python3 bin/sync --dry-run` on live `$HOME` exited `0` (read-only, zero mutations).
