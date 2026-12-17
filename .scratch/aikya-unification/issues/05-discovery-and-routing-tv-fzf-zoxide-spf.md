# 05: Discovery and routing across Television, Fzf, Zoxide, Superfile, and Neovim

**What to build:** Connect rich contextual discovery (`television`), lightweight script plumbing (`fzf`), frecent navigation (`zoxide`), interactive filesystem browsing (`superfile`), and session-local editing (`neovim`) into one cohesive routing workflow. Users can launch `tv` in Tmux (`Prefix T`) and Fish, preview results with `bat`/`eza`, route selected files verbatim from `tv` or Superfile into the session's designated managed Neovim instance, sync Fish `PWD` safely when quitting standalone Superfile (`spf-cd`), and open directories from Superfile into current or new Tmux workspaces.

**Blocked by:** 02: Shared integration contracts, ADRs, and keybinding conflict validator; 03: Canonical repo unification, exclusion cleanup, and backup-safe sync CLI; 04: Kitty and Tmux runtime, multi-worktree isolation, and RHEL SSH portability

**Status:** resolved

- [x] Managed Television configuration establishes custom channel conventions (`zoxide`, projects, files, code, Tmux sessions/windows) and a Tmux popup (`Prefix T`), complementing `fzf` (`sessionizer`, command palette, app launcher) without duplicate competing pickers
- [x] File selections from Television, command palette, and Superfile route verbatim (including spaces, Unicode, symlinks, leading dashes, and trailing newlines) into the caller session's verified managed Neovim socket, falling back safely to local Neovim when no managed editor exists
- [x] Quitting standalone Fish `spf` updates the shell directory safely via validated `cd` output (`spf-cd`), while Superfile inside Tmux supports opening directories in the current or a new project workspace without leaving stale caller-pane state
- [x] Isolated end-to-end routing and fallback tests verify multi-project isolation, worktree isolation, special filenames, missing-tool graceful degradation, and zero unintended Neovim startup regression

## Comments

- **Deliverables implemented:**
  - `television/config.toml` (`tv` 0.15.9, `Ctrl-R`/`Ctrl-T` shell integration while `fzf` keeps `Alt-C` and Tmux plumbing) and 7 custom `television/cable/` channels (`files`, `dirs`, `zoxide`, `projects`, `tmux-sessions`, `tmux-windows`, `code`) with `bat`/`eza`/`rg`/`fd`/`tmux`/`zoxide` previews and safe fallbacks.
  - Absorbed UDE-03 `routing-headless` into `tmux/scripts/{_integration.sh,editor,editor-run,editor-rpc.lua,editor-pid.lua,probe-pid,palette,spf-route,spf-editor}` plus `tmux/scripts/tv-popup` (`Prefix T`), retiring `tmux/scripts/superfile-open` and registering M05 targets in `sync.d/05-discovery.json`.
  - Compact managed Neovim socket path `$root/ed/<key8>/nvim-managed-<id8>.sock` with `<= 100`-byte `sun_path` enforcement and `0700` `/tmp/ak-<uid>/ak` fallback when `XDG_RUNTIME_DIR` exceeds 55 bytes, 6-point `metadata_valid` + `probe-pid` verification, and verbatim MessagePack RPC forwarding.
  - `spf-cd` validated standalone Fish directory sync (`fish/config.fish`) and `spf-route` -> `spf-editor` directory-open flow (`current workspace` new Tmux window, `new workspace` `sessionizer`, `cancel`, outside-Tmux `nvim`).
  - Updated `tmux/conf/keymaps.conf` (`Prefix T`, `Prefix e`, `Prefix E`, `Prefix .`, modular `keymaps-{git,notes}.conf` hooks) and `tmux/conf/plugins.conf` (`@vim_navigator_pattern` including `tv`).
- **Verification evidence:**
  - `tests/test_routing_discovery.py`: 8/8 passed.
  - `python3 tests/run_all.py --unit-only`: 39/39 passed.
  - `tv --config-file television/config.toml --cable-dir television/cable list-channels`, `scripts/keybinds-check --check --verify-configs`, `bin/sync --dry-run`, `bash -n`, `fish -n`, and isolated `tmux/tests/*.sh` passed.
