# 03: Canonical repo unification, exclusion cleanup, and backup-safe sync CLI

**What to build:** Make the project root the single canonical source of truth matching live configurations, remove excluded tooling from the project's managed scope without deleting live excluded user setups on disk, migrate verification tests into a unified layout without legacy scratch directories, retire the split overlay/secondary release directories, and deliver a backup-safe `sync` CLI (`--dry-run`, `--apply`, `--rollback`) using regular file copies rather than symlinks or Stow.

**Blocked by:** 01: Phase 0 — System audit, keybinding audit, and performance baselines; 02: Shared integration contracts, ADRs, and keybinding conflict validator

**Status:** resolved

- [x] Top-level project directories incorporate all active live configurations (startup shell integration, routing helpers, Fish completions/drop-ins, Superfile hotkeys) so no split overlay is needed
- [x] Excluded tools (`nushell`, `rex`/`rune`, `tuios`, `lazygit` bindings/configs) and legacy overlay/secondary release artifacts are removed from the project's managed scope while existing live user files for excluded tools remain untouched on disk
- [x] Unified `sync` CLI defaults to `--dry-run`, installs regular files cleanly on `--apply` with timestamped backups, supports `--rollback`, creates an empty default notes directory only when missing and unconfigured, and never overwrites personal/runtime state (`fish_variables`, personal Fish overrides, local Git identity include, built-in Superfile themes, Neovim data/state, or notes contents)
- [x] Migrated isolated tests pass against the unified repo structure with all `/tmp/opencode` scratch paths replaced cleanly

## Comments

- Implemented `bin/sync` (executable Python 3 CLI defaulting to `--dry-run`, supporting `--apply`, `--rollback`, `--force`, `--list-backups`, `O_NOFOLLOW` + `lstat` symlink refusal, unsafe `HOME`/`XDG_*` refusal, `flock` single-writer locking, `0700` timestamped backups with `manifest.json`, atomic writes, `runtime_theme_state` drift invariance, `~/Notes` creation when `NOTES_DIR` is unset and absent, personal/runtime/`ude-*` preservation, and post-install sha256 fingerprint guard) backed by modular `sync.d/00-core.json`.
- Reconciled top-level `fish/completions/dev.fish`, `fish/conf.d/rustup.fish`, and `superfile/hotkeys.toml` (with `cd_on_quit = true` verified in `superfile/config.toml`).
- Removed `nushell/` from repo (leaving `~/.config/nushell` and `~/.local/bin/nu` untouched), removed `tuios`/`lazygit`/hardcoded Antigravity tail from `fish/config.fish` (`fish -n` passes), and removed `lazygit` from `tmux/scripts/healthcheck`.
- Eliminated all `/tmp/opencode` paths across `tmux/tests/*.sh` and `tmux/scripts/capture` (`grep -rn '/tmp/opencode'` returns 0 hits in code/tests; all 8 isolated `tmux/tests/run-all.sh` suites pass).
- Added unified `tests/run_all.py`; verified `tests/test_sync.py` (8/8 passed), `python3 tests/run_all.py --unit-only` (23/23 passed), `scripts/keybinds-check --check` (0 collisions), and `./bin/sync --dry-run` on real `$HOME`.
