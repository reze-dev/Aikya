# Changelog

## Unification Release — AIKYA (`2026-12-09`)

Completed the full 11-milestone unification of AIKYA into a single-source-of-truth repository deployed via `bin/sync`:

### Core Unification & Deployment (`M01`–`M03`)
- **Phase 0 Audit & R3 Dependencies:** Audited live configs, PATH shadowing (`/usr/local/bin/tv` shadowing `/usr/bin/tv`), keybinding collisions, and `hyperfine` baselines; installed available missing optional tools (`cmake`, `golangci-lint`, `dlv`, `kubectl`, `helm`, `terraform`, `tofu`, `ansible`) while leaving `oc` optional.
- **Contracts, ADRs & Keybinding Registry:** Authored `docs/contracts.md`, `GLOSSARY.md`, `docs/adr/0001`–`0004`, `registry/keybinds.toml`, and `scripts/keybinds-check` (validates 192 bindings across 7 layers with 0 collisions and generates `KEYBINDS.md`).
- **Backup-Safe `sync` CLI:** Implemented `bin/sync` (`--dry-run` default, `--apply`, `--rollback`) reading modular `sync.d/*.json` manifests with `O_NOFOLLOW` symlink refusal, `0700` backups, `flock` locking, post-install SHA-256 fingerprint guards, and drift-invariant `runtime_theme_state`.
- **Exclusion Cleanup & Retirement:** Removed `nushell/` and legacy `integration/` deployment scripts (`deploy_core`, secondary deployment helpers), eliminated all legacy external scratch paths, and ensured zero management of `LazyGit`, `Rex`/`Rune`, `TUIOS`, `Nushell`, or `Stow`.

### Runtime, Discovery, Toolchains & Theme (`M04`–`M10`)
- **Kitty & Tmux Runtime (`M04`):** Unified `kitty/kitty.conf` (`kitty-shell`, `Ctrl-Shift-F10` standalone Fish, `Ctrl-Shift-F12` `dev --pick`, `active-theme.conf`), worktree-aware `sessionizer` + `git-branch` hooks, and RHEL 9/10 (`tmux 3.2a+`) option guards + `ssh-window` isolation.
- **Discovery & Routing (`M05`):** Added `television/` config + core `cable/` channels, `Prefix T` (`tv-popup`), `@vim_navigator_pattern` pass-through for `tv`, compact `$XDG_RUNTIME_DIR/ak/ed/<key8>/nvim-managed-<id8>.sock` RPC routing (`probe-pid`, `editor-pid.lua`, `editor-rpc.lua`), `spf-cd` validation, and `spf-route` → `spf-editor` file & directory workspace actions.
- **Native Git (`M06`):** Added `git/gitconfig` (`delta`, `difft`, `rerere`, `~/.gitconfig.local` include), `tv` Git channels, `tmux/scripts/git-workbench` (`Prefix g`), `fish/conf.d/aikya-git.fish` (`Ctrl-g`), and native Snacks/gitsigns Neovim bindings.
- **Notes & Docs (`M07`):** Added `glow/glow.yml`, `tealdeer/config.toml`, `fish/functions/obsidian.fish`, `tmux/scripts/notes-picker` (`Prefix N`), and `tv` `notes`/`docs`/`tldr` channels with strict vault preservation.
- **Toolchains & Security (`M08`):** Added `zig` layout, nested git-root manifest detection in `workspace`, `tv tasks` channel, `fish/conf.d/aikya-toolchains.fish`, and untrusted-repository auto-execution guards across Fish, Tmux, `tv`, and Neovim.
- **DevOps & AI (`M09`):** Added `tv` `containers`/`k8s`/`systemd`/`journals`/`ssh-hosts`/`api-db`/`net-diag` channels, `tmux/scripts/ai-launch`, `fish/conf.d/aikya-devops.fish`, and hardened `app-launcher` & `ssh-hosts` input validation.
- **Unified Dark/Light Theme (`M10`):** Implemented synchronous `theme-switch dark|light` (`Prefix u`) propagating `rosepine` ↔ `rosepine-dawn` across Kitty (`SIGUSR1`), Tmux, Neovim (`base46-theme` + `theme-rpc.lua`), Fish, Fzf, Starship, Bat, Delta, Glow, Television, Superfile, Btop, and K9s with 0 `sync --dry-run` drift in both modes.

### Validation, Benchmarks & Release Docs (`M11`)
- Added 15-scenario black-box `tests/test_e2e.py`, repeatable isolated `scripts/bench-aikya` runner, updated `PROJECT.md`, `KEYBINDS.md`, `WORKFLOWS.md`, `ROLLBACK.md`, `tmux/docs/*.md`, and added `docs/{benchmarks,troubleshooting,security-portability,known-limitations}.md`.
