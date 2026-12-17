# 04: Kitty and Tmux runtime, multi-worktree isolation, and RHEL SSH portability

**What to build:** Deliver the foundational terminal and workspace runtime across Kitty, Tmux, and Fish: predictable Kitty startup and standalone launch behavior, cohesive Base46-aligned Tmux visual polish without expensive polling, `zoxide`-enriched project discovery, clean differentiation of multiple Git worktrees, and enterprise Linux portability so Tmux and SSH workflows behave reliably on remote RHEL servers without assuming local tools.

**Blocked by:** 02: Shared integration contracts, ADRs, and keybinding conflict validator; 03: Canonical repo unification, exclusion cleanup, and backup-safe sync CLI

**Status:** resolved

- [x] Normal Kitty launch attaches to an exact matching project workspace or shell-only landing session without nesting, while explicit commands, non-TTY stdio, nested Tmux, SSH sessions, and the standalone Fish window bypass local workspace wrappers cleanly
- [x] Project discovery resolves canonical roots and multiple Git worktrees distinctly so each worktree maps to an isolated workspace and statusline/metadata reflect worktree and repository identity without spawning slow periodic subprocesses
- [x] Zoxide frecent directories appear cleanly (deduplicated after discovered project roots) in project session picking without corrupting zoxide's internal database
- [x] Tmux statusline, copy-mode, popup borders, and contextual menus reflect cohesive Base46-aligned styling and remain independently usable over SSH on minimal RHEL 9/10 hosts without requiring Fish, Neovim, or Rust utilities remotely
- [x] Isolated lifecycle and PTY tests verify startup, bypass, session survival, multi-project and multi-worktree isolation, and SSH isolation

## Comments

- Reconciled `kitty/kitty.conf` (absorbed `integration/core-release/kitty/ude03-kitty.conf` directly: `allow_remote_control no`, `shell $HOME/.config/kitty/kitty-shell`, `kitty_mod+f10` standalone `/usr/bin/fish` OS window, `kitty_mod+f12` `dev --pick` tab, preserving `include current-theme.conf`) and hardened `kitty/kitty-shell` shell/tmux fallbacks while keeping bypasses for explicit commands, non-TTY stdio, nested `$TMUX`, and `$SSH_CONNECTION`/`$SSH_CLIENT`/`$SSH_TTY`.
- Enhanced `tmux/scripts/sessionizer` and `fish/functions/dev.fish` with canonical path (`realpath -e`) session naming and collision refusal, Git linked-worktree differentiation (`--git-dir` vs `--git-common-dir`, `[worktree]` vs `[project]` labels in `--list`/`--pick`), read-only `zoxide query -l` enrichment (`[zoxide]`) deduplicated after discovered project roots without mutating zoxide's DB, and POSIX `find` fallback when `fd` is absent.
- Updated `tmux/scripts/git-branch`, `tmux/conf/hooks.conf`, `tmux/conf/statusline.conf`, and `tmux/scripts/statusline-toggle` to cache `@aikya_repo`, `@aikya_worktree`, and `@git_branch` per session/window via event-driven hooks (`status-interval 15`, zero periodic statusline subprocesses) with Base46 Rosé Pine styling.
- Added RHEL 9/10 (`tmux 3.2a+`) portability and SSH isolation across `tmux/tmux.conf`, `tmux/conf/{core,terminal,options,keymaps}.conf`, `tmux/scripts/{dashboard,healthcheck}`, and `tmux/ssh-window`: `#{>=:#{version},3.3}` / `#{>=:#{version},3.4}` guards (`allow-passthrough`, `popup-border-lines`, `menu-*`, `copy-mode-*`), `/usr/bin/fish` fallbacks to bash/sh, `Prefix u` invoking `theme-switch dark|light`, `Prefix t` POSIX shell fallback, and strict `ssh-window` validation rejecting leading `-`/`+`, whitespace, and shell globs before `ssh --`.
- Verified: `tests/test_runtime_lifecycle.py` (8/8 passed), `python3 tests/run_all.py --unit-only` (31/31 passed), isolated `bash tmux/tests/run-all.sh` (8/8 suites, 106/106 checks passed), `fish -n fish/functions/dev.fish`, and `scripts/keybinds-check --check`.
