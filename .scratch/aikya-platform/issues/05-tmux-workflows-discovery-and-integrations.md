# 05: Implement Tmux `Prefix + A` Workflows, Picker Fallback, and Platform Integrations

**Lane:** Lane 5 (Tmux Workflows, Picker Fallback, Git, Notes, and Registry)
**Blocked by:** None (Stage A locked contracts and registry baseline)
**Status:** ready-for-agent
**Covers:** `D-04`, `D-09`, `D-10`, `D-11`, `D-12`, `D-15`, `REQ-06`, `REQ-09`, `REQ-11`, `REQ-14`

## Owned Files

Modify only these paths:

- `crates/aikya-adapters/src/picker.rs`
- `crates/aikya-adapters/tests/picker_tests.rs` (new file)
- `kitty/kitty.conf`
- `tmux/tmux.conf`
- `tmux/ssh-window`
- `tmux/conf/core.conf`
- `tmux/conf/clipboard.conf`
- `tmux/conf/navigation.conf`
- `tmux/conf/options.conf`
- `tmux/conf/plugins.conf`
- `tmux/conf/terminal.conf`
- `tmux/conf/keymaps.conf`
- `tmux/conf/keymaps-git.conf`
- `tmux/conf/keymaps-notes.conf`
- `tmux/scripts/tv-popup`
- `tmux/scripts/palette`
- `tmux/scripts/notes-picker`
- `tmux/scripts/git-workbench`
- `tmux/scripts/app-launcher`
- `tmux/scripts/dashboard`
- `tmux/scripts/keyref`
- `tmux/scripts/healthcheck`
- `tmux/scripts/scrollback-view`
- `tmux/scripts/capture`
- `tmux/scripts/playground`
- `tmux/scripts/statusline-toggle`
- `television/cable/*.toml` excluding `tasks.toml`, `code.toml`, `files.toml`, and `git-status.toml`
- `fish/functions/obsidian.fish`
- `fish/functions/dev.fish`
- `fish/functions/palette.fish`
- `fish/conf.d/aikya-devops.fish`
- `fish/conf.d/aikya-git.fish`
- `nvim/lua/core/keymaps.lua`
- `nvim/lua/plugins/git.lua`
- `registry/keybinds.toml`
- `KEYBINDS.md`
- `scripts/keybinds-check`
- `tests/test_devops_ai.py`
- `tests/test_git_workflow.py`
- `tests/test_notes_docs.py`
- `tests/test_keybinds.py`
- `tmux/tests/**`

Do not modify `tmux/scripts/ai-launch` (verify its untouched behavior via tests only), `crates/aikya-cli/**`, `fish/config.fish`, `television/cable/{tasks,code,files,git-status}.toml`, or Nix files.

## Scope and Requirements

1. Add `Prefix + A` (`display-menu`) in `tmux/conf/keymaps.conf`. Bind keys `s`, `w`, `l`, `t`, `m`, `e`, `g`, and `d` passing `TMUX_ORIGIN_PANE=#{pane_id}`.
2. Implement deterministic `tv` to `fzf` to `/dev/tty` numbered menu fallback across `PickerAdapter`, `tv-popup`, `palette`, and `Prefix + A` popups.
3. Fix `D-04` in `keymaps.conf`, `tv-popup`, `palette`, and `notes-picker`. Invoke fixed entry points with explicit `Origin Pane` and NUL data boundaries.
4. Fix `D-09` in `k8s.toml` and `aikya-devops.fish`. Pin selected `context` and `namespace` into preview argv and separate empty results from cluster errors (`REQ-06`).
5. Fix `D-10` in `notes-picker`, `obsidian.fish`, and `television/cable/notes.toml`: support configurable vault mappings and URI launchers while keeping notes read-only.
6. Fix `D-11` in `tmux/conf/keymaps.conf` (`x` and `&` confirmation prompts) and `tmux/scripts/git-workbench` (keep typed confirmations with zero LazyGit).
7. Keep `tmux/scripts/ai-launch` unmodified per `D-12` and verify opt-in `--capture` mode-`0600` files under `Runtime Root` (`REQ-14`).
8. Fix `D-15` in `kitty.conf`, `core.conf`, `registry/keybinds.toml`, and `KEYBINDS.md`. Replace `/usr/bin/fish` with portable Fish lookup and register `Prefix + A`.
9. Maintain `tmux 3.2a+` compatibility guards across `tmux/conf/*` and strict hostname validation in `tmux/ssh-window` (`REQ-09`).

## Acceptance Criteria

- [ ] Verify `Prefix + A` binds cleanly in Tmux, displays all eight menu items, and forwards `TMUX_ORIGIN_PANE` into popups.
- [ ] Run `PickerAdapter` and popup tests with `tv` present, `tv` absent (`fzf` fallback), and both absent (`/dev/tty` or safe exit `0`).
- [ ] Run `D-09` Kubernetes fixture changing default context after selection. Assert preview argv keeps the selected context and namespace (`REQ-06`).
- [ ] Verify `notes-picker` and `obsidian.fish` encode `obsidian://open` URIs for configured vaults without altering vault files (`D-10`).
- [ ] Verify `keymaps.conf` requires confirmation before killing panes or windows. Verify `git-workbench` keeps typed confirmation for destructive commands (`D-11`).
- [ ] Verify `tmux/scripts/ai-launch` matches baseline behavior with dummy binary tests and writes mode-`0600` captures only on `--capture` (`D-12`, `REQ-14`).
- [ ] Verify `scripts/keybinds-check --check` reports zero collisions after registering `Prefix + A` and regenerating `KEYBINDS.md` (`D-15`).
- [ ] Verify `tmux -f tmux/tmux.conf` syntax and `tmux 3.2a+` version guards plus `ssh-window` leading-hyphen rejection (`REQ-09`).
- [ ] Run `cargo test -p aikya-adapters --test picker_tests`, Python unit tests, and `bash tmux/tests/run-all.sh` cleanly.

## Comments

- Ready for Stage B Lane 5 execution.
