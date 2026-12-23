# Changelog

## v0.1.0 (`2026-12-23`)

First release of the AIKYA project lifecycle platform on `main` (Stages A, B, and C):

### Rust CLI, Domain Engine & Embedded SQLite Store
- **Four-crate synchronous workspace (`crates/`):** `aikya-domain` (zero I/O), `aikya-store` (embedded `rusqlite` with WAL mode, `PRAGMA foreign_keys = ON`, atomic audit logs, FTS5 search, `open_readonly`, symlink refusal, JSONL/Markdown export/import, integrity-checked backups, and `$XDG_STATE_HOME/aikya/registry.db`), `aikya-adapters`, and `aikya-cli` (`--json`, `--tsv`, `--quiet`, documented exit codes, and `fish`/`bash`/`zsh` completions).
- **Minimal two-file project footprint:** `aikya init` creates only `.aikya.toml` (committed) and `.aikya.db` (auto-added to `.gitignore`).
- **Configurable lifecycle engine & 4 templates (`templates/`):** `software-v1.toml`, `infra-v1.toml`, `research-v1.toml`, and `minimal-v1.toml` with explicit transitions, gates, rationale checks, rollback/reopen support, DAG cycle detection, and computed milestone progress.
- **Five language toolchains:** `cargo`, `zig`, `go`, `xmake` (provisional behind `ToolchainAdapter`), and `uv` with unified project root and passive task discovery (`D-08`).
- **Measured Nix release latency on `Makima`:** `aikya --version` `6.378 ms` median (`p95 6.543 ms`) and `aikya project status` `8.260 ms` median (`p95 9.019 ms`).

### Nix Flake, Home Manager Module & NVF Parity
- **Reusable host-agnostic flake (`flake.nix`, `nix/`):** exports `packages`, `apps`, `homeModules` / `homeManagerModules`, `nixosModules`, `nvfModules`, `overlays`, `devShells`, `templates`, and `checks`.
- **Decoupled companion tooling (`451f670`):** added `tools.core.enable` (`fd`, `ripgrep`, `eza`, `jq`), `tools.tealdeer.enable`, and `git.difftastic.enable`; installs `pkgs.delta` even when `programs.aikya.git.enable = false` so host-owned Git, NVF, Kitty, Bat, Starship, and toolchains stay untouched.
- **Nix-bundled Tmux plugins:** `yank`, `resurrect`, `continuum`, and `vim-tmux-navigator` install declaratively via Home Manager.
- **Verified offline checks:** all `17` `x86_64-linux` flake check derivations build and pass (`aarch64-linux` omitted on `x86_64-linux`).

### Tmux Popups, Television, Superfile & Theme Fixes
- **AIKYA Hub (`Prefix + A`):** native `display-menu` + `display-popup` hub (`aikya-hub`, `aikya-tv`) and 4 new channels (`aikya-{issues,milestones,projects,tasks}.toml`).
- **Full-screen Neovim routing from popups (`2a7a0d9`):** `Prefix + T` and `Prefix + .` now resolve origin pane inside `display-popup` (`AIKYA_IN_POPUP=1`), open Neovim in a normal full-screen Tmux window (or focus an existing Managed Editor), and close the popup so Tmux prefix keys never trap inside Neovim.
- **Television + Fish compatibility (`2a7a0d9`):** added `shell = "bash"` to all `21` `[actions.*]` blocks across `television/cable/*.toml` (fixing `tv 0.15.9` falling back to Fish) and hardened `git-repos.toml` trailing-slash normalization and single-quoted heredoc escaping.
- **NixOS `superfile` fallback (`720d5d3`):** `capability.rs`, `fish/config.fish`, `spf-route`, `spf-cd`, and `healthcheck` fall back cleanly from `spf` to `superfile`.
- **Starship `theme-gen` fix (`507cb72`):** inserts `palette = ...` before the first `[table]` header, emits missing `[palettes.rose_pine]`, guards `STARSHIP_CONFIG` against empty files or `AIKYA_MANAGE_STARSHIP=0`, and sets `AIKYA_MANAGE_STARSHIP=0` when `theme.starship.enable = false`.

### Cleanup, Assets & Documentation
- **Assets & dashboard simplification (`451f670`, `dfe16de`, `b124352`):** removed unused root PNG, `nvim/assets/*.png`, generated `dashboard_art/*.lua`, `dashboard_image.lua`, and `compile-dashboard-art.py`; switched standalone `nvim/lua/core/dashboard.lua` to default `snacks.nvim` dashboard; added Rosé Pine logo at `docs/assets/aikya-logo.jpg`; updated `README.md`, `PROJECT.md`, `ROLLBACK.md`, and `docs/known-limitations.md` for NixOS primary deployment.
- **ADRs, architecture specs & standards:** amended `ADR-0001`, added `ADR-0005` and `ADR-0006`, created 6 specs under `docs/architecture/`, and created ASD-STE100 governance files under `docs/standards/` (`writing-policy.md`, `terminology.toml`, `compliance.md`).
- **Verification & audits:** added isolated Rust E2E/failure-injection/Gate-M6 tests, `tests/audit_ste_security.py`, `tests/measure_benchmarks.py`, `.scratch/aikya-platform/verification-report.md`, `.scratch/aikya-platform/dogfooding-log.md`, and `.scratch/aikya-platform/issues/08-v0.2-zero-python-runtime.md`.
- **Exclusions preserved:** zero daemons, zero async runtimes, zero `ratatui`/DuckDB/`zellij`/`lazygit`, and `tmux/scripts/ai-launch` remains byte-for-byte unchanged from `9aaf43e`.

---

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
