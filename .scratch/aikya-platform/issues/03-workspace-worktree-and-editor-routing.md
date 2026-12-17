# 03: Implement Workspace, Worktree, and `Managed Editor` Routing Parity

**Lane:** Lane 3 (Workspace, Worktree, and `Managed Editor` Routing)
**Blocked by:** None (Stage A locked contracts and crate traits)
**Status:** ready-for-agent
**Covers:** `D-01`, `D-02`, `D-03`, `D-04`, `D-05`, `D-11`, `D-14`, `D-16`, `D-17`, `REQ-01`, `REQ-02`, `REQ-03`, `REQ-09`, `REQ-11`, `REQ-12`

## Owned Files

Modify only these paths:

- `crates/aikya-adapters/src/git.rs`
- `crates/aikya-adapters/src/tmux.rs`
- `crates/aikya-adapters/src/neovim.rs`
- `crates/aikya-adapters/tests/workspace_editor_tests.rs` (new file)
- `kitty/kitty-shell`
- `tmux/scripts/_integration.sh`
- `tmux/scripts/sessionizer`
- `tmux/scripts/workspace`
- `tmux/scripts/git-branch`
- `tmux/scripts/editor`
- `tmux/scripts/editor-run`
- `tmux/scripts/editor-rpc.lua`
- `tmux/scripts/probe-pid`
- `tmux/scripts/editor-pid.lua`
- `tmux/scripts/spf-cd`
- `tmux/scripts/spf-route`
- `tmux/scripts/spf-editor`
- `tmux/conf/hooks.conf`
- `tmux/conf/sessions.conf`
- `tmux/conf/statusline.conf`
- `fish/config.fish`
- `television/cable/code.toml`
- `television/cable/files.toml`
- `television/cable/git-status.toml`
- `tests/test_runtime_lifecycle.py`
- `tests/test_routing_discovery.py`

Do not modify `crates/aikya-adapters/src/{lib,error,process,capability,toolchain,picker}.rs`, `crates/aikya-cli/**`, `tmux/conf/keymaps.conf`, `tmux/scripts/git-workbench`, or Nix files.

## Scope and Requirements

1. Fix `D-01` across `kitty-shell`, `sessionizer`, `GitAdapter`, and `TmuxAdapter`. Query `#{session_id}` and `#{session_path}` independently to avoid locale mangling.
2. Resolve Git subdirectories to their physical worktree root before Tmux lookup (`D-01`, `REQ-01`).
3. Differentiate linked worktrees via `--show-toplevel`, `--git-dir`, and `--git-common-dir`. Keep distinct `Session Identity` and `Worktree Identity` tags (`REQ-01`, `REQ-02`).
4. Store canonical root options (`@aikya_root`, `@aikya_schema`) on sessions so native `rename-session` keeps identity intact (`D-11`, `REQ-02`).
5. Fix `D-02` in `NeovimAdapter`, `fish/config.fish` (`fe`, `frg`), and `code.toml`. Forward path, line, and column without `--create` (`REQ-03`).
6. Fix `D-03` in `GitAdapter` and `git-status.toml`. Parse `git status --porcelain=v1 -z -uall` NUL records using opaque integer IDs.
7. Fix `D-04` across `editor`, `editor-run`, `files.toml`, `code.toml`, `git-status.toml`, `spf-route`, and `spf-editor`. Replace path interpolation with `OsString` argv and NUL files.
8. Fix `D-05` in `NeovimAdapter`, `_integration.sh`, `editor`, and `workspace`. Require `flock` on creation and reuse inside mode-`0700` `Runtime Root` (`sun_path <= 100`).
9. Restrict symlink refusal to mutable runtime files so Nix store helper symlinks execute cleanly (`D-05`).
10. Fix `D-14` in `sessionizer`, `hooks.conf`, and `git-branch`. Use marker discovery, Zoxide ranking, and pane-scoped hooks with zero polling (`REQ-12`).
11. Fix `D-16` in `fish/config.fish`, `spf-cd`, and `spf-editor`. Keep `shlex.split` validation and prefer explicit directory prompts over global `lastdir` races.
12. Fix `D-17` in `tests/test_runtime_lifecycle.py`. Test public `zoxide query -l` order and unchanged directory checksums instead of assuming `db.zo`.

## Acceptance Criteria

- [ ] Run Kitty dry-run checks from root and subdirectory under `LANG=C` and `LANG=C.UTF-8` confirming one `Session Identity` (`D-01`, `REQ-01`).
- [ ] Run 20 concurrent workspace opens for one root and one worktree. Verify single-session creation and rename survival (`D-05`, `D-11`, `REQ-02`).
- [ ] Verify `Managed Editor` reuse, exit `3` without `--create`, stale exit `6`, and `fe`, `frg`, `code.toml` cursor positions (`D-02`, `REQ-03`).
- [ ] Verify `git-status.toml` and `GitAdapter` preserve ` -> `, quotes, spaces, Unicode, and leading `-` bytes (`D-03`, `D-04`).
- [ ] Verify trailing newlines pass verbatim through `editor` and `editor-rpc.lua` (`D-04`).
- [ ] Run `spf-cd`, `spf-route`, and `spf-editor` tests confirming injection refusal and directory prompt handling (`D-16`).
- [ ] Run `kitty/kitty-shell` under simulated `SSH_CONNECTION` confirming local Tmux bypass (`REQ-09`).
- [ ] Verify zero periodic Git subprocesses over 60 idle seconds (`D-14`, `REQ-12`).
- [ ] Run `cargo test -p aikya-adapters --test workspace_editor_tests`, `test_runtime_lifecycle.py`, `test_routing_discovery.py`, and `fish -n fish/config.fish` cleanly (`D-17`).

## Comments

- Ready for Stage B Lane 3 execution.
