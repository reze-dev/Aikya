# AIKYA

Canonical domain vocabulary for the AIKYA workstation environment: terminal, multiplexer, shell, editor, discovery, theming, and backup-safe deployment.

## Language

**Runway**:
A shell-only Tmux session rooted at `$HOME` (`runway-<hash6(realpath($HOME))>`) attached when a new terminal opens outside any known project directory; it never auto-starts a **Managed Editor**.
_Avoid_: fallback workspace, scratch session, home project

**Managed Editor**:
The single designated Neovim instance living inside a dedicated `edit` Tmux window for a **Session Identity**, listening on a unique Unix socket under the **Runtime Root** and validated by the 6-point metadata and `probe-pid` check before reuse.
_Avoid_: global editor, active-pane nvim, shared server

**Session Identity**:
The deterministic Tmux session name `<sanitized_basename>-<hash6>` derived from a canonical `realpath -e` directory path so identically named directories never collide.
_Avoid_: raw folder name, tmux session label

**Worktree Identity**:
Tmux session and window metadata (`@aikya_repo`, `@aikya_worktree`, `@git_branch`) distinguishing linked Git worktrees of the same repository alongside their distinct **Session Identity** and **Managed Editor** socket.
_Avoid_: repo-level session, branch-only tag

**Runtime Root**:
The private `0700` per-user directory (`${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}/ak-$(id -u)}/ak`, or the `0700` `/tmp/ak-$(id -u)/ak` fallback when `XDG_RUNTIME_DIR` exceeds 55 bytes) holding per-session editor directories (`ed/<key8>/`), `flock` locks, metadata, and `nvim-managed-<id8>.sock` sockets.
_Avoid_: `/tmp/opencode`, shared scratch dir

**Origin Pane**:
The explicit Tmux pane ID (`SUPERFILE_ORIGIN_PANE`, `TMUX_ORIGIN_PANE`, `PALETTE_PANE`, or `TMUX_PANE`) captured before opening a popup so routing helpers target the caller's session rather than guessing whichever pane is currently focused.
_Avoid_: current pane, active pane

**spf-cd**:
The read-only validator invoked by the standalone Fish `spf` wrapper to parse Superfile's `lastdir` file as data via `shlex.split` and emit an existing absolute directory without ever executing `source`.
_Avoid_: sourced lastdir, eval cd

**spf-route**:
The Tmux `Prefix e` popup wrapper that resolves the **Origin Pane** and scopes `EDITOR` to **spf-editor** strictly on the `spf` child process without mutating the caller pane environment.
_Avoid_: global `$EDITOR`, `superfile-open`

**spf-editor**:
The target receiver invoked by Superfile's `e` and `E` actions inside **spf-route**: it forwards files to a verified **Managed Editor** without `--create`, and prompts (`current workspace`, `new workspace`, `cancel`) for directories.
_Avoid_: direct nvim launcher

**Runtime Theme State**:
The fixed six-file allowlist of mutable theme targets (`active-theme.conf`, `active.theme`, and `aikya-active.*`) plus `$XDG_CACHE_HOME/aikya/theme/` and `$XDG_STATE_HOME/nvim/base46-theme`, kept outside **Backup Manifest** hash-drift checks so `theme-switch` never causes `sync --dry-run` drift.
_Avoid_: in-place config rewrite, symlinked theme

**Backup Manifest**:
The `manifest.json` receipt inside a `0700` timestamped directory under `~/.local/state/aikya/backups/<backup_id>/` recording file preimages, installed hashes, modes, and `created_dirs` for post-install guarded rollback.
_Avoid_: ad-hoc `.bak` files

**Managed Layer**:
An application configuration boundary (`kitty`, `tmux`, `fish`, `nvim`, `television`, `fzf`, `zoxide`, `superfile`, `starship`, `git`, `bat`, `glow`, `tealdeer`, `btop`/`k9s`, or `obsidian`) with single-source ownership in `Aikya/` and regular-file deployment via `sync`.
_Avoid_: Stow package, multi-owner config

**Excluded Tool**:
An external tool outside AIKYA's **Managed Layer** scope (`lazygit`, `rex`, `rune`, `tuios`, `zellij`, `screen`, `stow`, `nushell`) whose repository references are purged while any pre-existing user files or binaries on disk remain untouched.
_Avoid_: uninstalled binary, deleted user config

**Untrusted Repository**:
Any workspace directory opened via shell navigation, **Session Identity**, layout, or discovery whose local automation files (`.envrc`, `.venv`, `Justfile`, `Makefile`, `.nvim-tasks.json`, `.git/hooks`) must never auto-execute without explicit user action or trust approval.
_Avoid_: auto-activated workspace

**Keybinding Registry**:
The canonical TOML declaration (`registry/keybinds.toml`) across all seven **Managed Layer** input surfaces (`kitty`, `tmux`, `fish`, `fzf`, `television`, `neovim`, `superfile`), verified by `scripts/keybinds-check` for zero unresolved collisions or prefix shadowing.
_Avoid_: manual markdown table
