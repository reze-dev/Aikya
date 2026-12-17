# 06: Native Git workflow with Delta, Difftastic, Television, Tmux, and Neovim

**What to build:** Replace all LazyGit-centric workflows with a comprehensive native Git experience spanning Git configuration, `delta`, `difftastic`, Fish abbreviations/functions, Television channels, Tmux menus/popups, and Neovim Git tooling. Users can inspect status, branches, commits, worktrees, stashes, and diffs seamlessly with readable side-by-side/structural diffs and explicit confirmation guards before destructive Git actions.

**Blocked by:** 02: Shared integration contracts, ADRs, and keybinding conflict validator; 03: Canonical repo unification, exclusion cleanup, and backup-safe sync CLI; 05: Discovery and routing across Television, Fzf, Zoxide, Superfile, and Neovim

**Status:** resolved

- [x] Managed base Git configuration configures `delta` as the default diff/log/show pager, `difft` (`Difftastic`) for structural AST diffs, sensible safe defaults (`init.defaultBranch = main`, `rerere`), and an unmanaged local identity include
- [x] Reclaimed Git shortcuts (`Prefix g` in Tmux and Fish `Ctrl-g`) and Television Git channels support browsing repositories, status, diffs, commits, branches, stashes, and worktrees with `delta` / `difft` previews and Neovim handoff
- [x] Neovim Git integration (hunk staging/preview, blame, diff views, Snacks Git pickers) operates cleanly without LazyGit bindings or dependencies
- [x] Automated tests verify read-only inspection defaults, worktree differentiation, zero auto-commit/push/rewrite behavior, and explicit confirmation guards on destructive actions

## Comments

- **Deliverables implemented & verified:**
  - `git/gitconfig` & `git/ignore`: configured `delta` (`core.pager`, `interactive.diffFilter`, side-by-side + line-numbers), `difft` (`diff.tool = difftastic`, `difftool.difftastic.cmd = "difft \"$LOCAL\" \"$REMOTE\""`, `git dft`/`dlog`/`dshow`), `init.defaultBranch = main`, `rerere.enabled = true`, `pull.ff = only`, `merge.conflictstyle = zdiff3`, and includes for `~/.cache/aikya/theme/delta.gitconfig` and unmanaged `~/.gitconfig.local`.
  - `television/cable/git-{status,diff,log,branch,stash,worktree,repos}.toml`: read-only inspection channels with Delta/Difft previews, `--end-of-options` / `--` path & ref safety, `[main]`/`[linked]` worktree differentiation, and `ctrl-e` managed Neovim handoff.
  - `tmux/scripts/git-workbench`, `tmux/conf/keymaps-git.conf`, & `tmux/conf/keymaps.conf`: removed obsolete LazyGit `Prefix g` binding from `tmux/conf/keymaps.conf`, wired `Prefix g` via `display-popup` in `tmux/conf/keymaps-git.conf`, verified read-only defaults, worktree banner differentiation, `fzf` fallback tab-delimited special-filename handling, managed Neovim routing, and explicit typed confirmation guards (`DISCARD`, `<branch>`, `DROP`, `RESET`) before any destructive Git action.
  - `fish/conf.d/aikya-git.fish`: reclaimed `Ctrl-g` in `default` and `insert` modes to `aikya_git_workbench` with safe `git`/`difft`/`tv` abbreviations.
  - `nvim/lua/plugins/{git,navigation}.lua` & `nvim/docs/{architecture,dependencies,keybindings}.md`: verified Gitsigns + Snacks Git pickers (`<leader>gt`, `<leader>gc`, `<leader>gH`, `<leader>gg`, `<leader>gl`) and purged remaining LazyGit references from `nvim/docs/*.md`.
  - `sync.d/06-git.json`: modular sync manifest covering all Ticket 06 regular files.
- **Verification evidence:**
  - `python3 -m unittest tests/test_git_workflow.py -v`: 10/10 passed.
  - `fish -n fish/conf.d/aikya-git.fish`: passed (exit 0).
  - `sh nvim/scripts/check.sh`: passed (all Neovim headless checks + 45 `vim.pack` lockfile checks + smoke suites passed).
  - `python3 scripts/keybinds-check --check`: `OK (192 bindings validated across 7 layers; 0 collisions, 0 unresolved shadows)`.
  - `python3 bin/sync --dry-run`: passed (exit 0; 12 Ticket 06 files resolved cleanly from `sync.d/06-git.json`).
  - Isolated `bash tmux/tests/popup-test.sh` (private `TMUX_TMPDIR`, `env -u TMUX -u TMUX_PANE`): `result: 15 passed, 0 failed` (`prefix g opens a popup`).
