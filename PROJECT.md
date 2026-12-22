# AIKYA — Unified Terminal-Native Development & Operations Environment

## Overview & Scope

**AIKYA** is a zero-daemon, terminal-native project lifecycle and developer workspace platform built on **NixOS** (reusable Nix Flake + Home Manager module + NVF parity), with `bin/sync` coexistence for **Fedora** and non-Nix Linux plus **RHEL 9/10** SSH portability (`tmux 3.2a+`). It combines a synchronous Rust CLI (`aikya`) and embedded per-project SQLite state (`.aikya.db`, WAL mode, `PRAGMA foreign_keys = ON`) with native CLI tools over Unix domain sockets, MessagePack RPC, Tmux hooks, and `SIGUSR1` — without background daemons or message brokers.

- **Primary deployment (NixOS):** Reusable flake (`flake.nix`) exporting `packages`, `apps`, `homeModules` / `homeManagerModules`, `nixosModules`, `nvfModules`, `overlays`, `devShells`, `templates`, and `checks`.
- **Secondary deployment (Fedora / non-Nix):** Regular-file atomic installation via `python3 bin/sync` (`--dry-run` default, `--apply`, `--rollback`) driven by modular `sync.d/*.json` manifests (`ADR-0006`).
- **Contracts & Architecture:** Formalized in [docs/architecture/](docs/architecture/domain-model.md), [docs/contracts.md](docs/contracts.md), [GLOSSARY.md](GLOSSARY.md), and [docs/adr/](docs/adr/).

## Managed Core Stack

| Layer | Source (`Aikya/`) | Target (`$HOME` / `~/.config`) | Responsibility |
|---|---|---|---|
| **Rust CLI (`aikya`)** | `crates/`, `templates/` | `packages.default` / `aikya` | Synchronous zero-daemon control plane: configurable lifecycle engine, work items, milestones, approvals, audit log (`.aikya.toml` + `.aikya.db`), 5 toolchain adapters (`cargo`, `zig`, `go`, `xmake`, `uv`), worktree/Tmux/Neovim routing, `doctor`, and `dashboard`. |
| **Nix Flake & NVF** | `flake.nix`, `nix/` | Home Manager / NixOS module | Host-agnostic flake packaging `aikya`, shell completions, companion CLI tools, Nix-bundled Tmux plugins, and NVF parity (`nix/nvf/`). |
| **Kitty** | `kitty/` | `~/.config/kitty/` | Terminal rendering, desktop clipboard, `SIGUSR1` live theme reload (`allow_remote_control no`), `kitty-shell` attach/runway entry, standalone Fish OS window (`Ctrl-Shift-F10`), project picker tab (`Ctrl-Shift-F12`). |
| **Tmux** | `tmux/` | `~/.config/tmux/` | Exclusive multiplexer: canonical session & worktree identity (`sessionizer`, `git-branch`), event-driven statusline, popups, layouts (`workspace`), `ssh-window`, `resurrect`/`continuum`, RHEL 9/10 `3.2a+` compatibility. |
| **Fish** | `fish/` | `~/.config/fish/` | Primary interactive shell (`4.x`), XDG/PATH ordering, `dev`/`palette`/`obsidian`/`spf` wrappers, `tv`/`fzf`/`zoxide` hooks, and modular `conf.d/aikya-*.fish` drop-ins. |
| **Neovim** | `nvim/` | `~/.config/nvim/` | Primary IDE (`0.13+`, native Lua + `vim.pack`), Base46 (`rosepine`/`rosepine-dawn`), Oil, Harpoon, Snacks pickers, LSP/Mason, DAP, Neotest, Conform, nvim-lint, gitsigns. |
| **Television (`tv`)** | `television/` | `~/.config/television/` | Contextual discovery & previews (`Ctrl-R`/`Ctrl-T` in Fish, `Prefix T` popup in Tmux) with custom `cable/*.toml` channels. |
| **Fzf** | `fish/config.fish`, `tmux/scripts/` | Embedded / `_theme-env.sh` | Lightweight selection primitive for `sessionizer`, `palette` (`Prefix .`), `app-launcher`, and Fish `Alt-C`. |
| **Zoxide** | `fish/config.fish`, `tmux/scripts/sessionizer` | `~/.local/share/zoxide/db.zo` | Frecency directory jumping (`cd`); strictly read-only `zoxide query -l` enriches `sessionizer` trailing entries. |
| **Superfile (`spf`)** | `superfile/` | `~/.config/superfile/` | Visual filesystem manager (`Prefix e` via `spf-route` → `spf-editor`; standalone Fish `spf-cd` directory sync). |
| **Starship** | `starship.toml` | `~/.config/starship.toml` | Left/right + transient shell prompt synced to active dark/light Rosé Pine palette. |
| **Git + Delta + Difft** | `git/` | `~/.gitconfig` | Native Git (`delta` default pager, `difft` via `git dft`/`difftool`, `rerere`, safe read-only defaults) including unmanaged `~/.gitconfig.local`. |
| **Bat / Glow / Tealdeer** | `bat/`, `glow/`, `tealdeer/` | `~/.config/{bat,glow,tealdeer}/` | Syntax-highlighted previews, `$NOTES_DIR` Markdown rendering, offline `tldr` cheatsheets. |
| **Btop / K9s** | `btop/`, `k9s/` | `~/.config/{btop,k9s}/` | Rosé Pine palette adapters (`aikya-active`), preserving user `btop.conf` and unmanaged `k9s/config.yaml`. |
| **Obsidian (Flatpak)** | `fish/functions/obsidian.fish`, `tmux/scripts/notes-picker` | Flatpak `md.obsidian.Obsidian`, `$NOTES_DIR` | Vault-preserving note discovery (`Prefix N`, `palette notes`, `tv notes`) opening in Neovim, `glow`, or Flatpak Obsidian. |

## Non-Managed / Excluded Tools & Preservation Guarantees

- **Explicitly excluded from AIKYA core management:** `LazyGit` (reclaimed `Prefix g` / `Ctrl-g` for native Git + `delta` + `difft` + `tv`), `Rex`/`Rune`, `TUIOS`, `Nushell`, and `Stow`/symlinks.
- **Preserved untouched on disk:** `bin/sync`, `theme-switch`, and all test suites never overwrite, truncate, or delete `~/.config/fish/fish_variables`, `~/.config/fish/user.fish`, `~/.gitconfig.local`, built-in `~/.config/superfile/theme/*`, `~/.local/share/nvim/`, `~/.local/state/nvim/` (except `base46-theme`), `$NOTES_DIR` contents, legacy `~/.local/state/ude-*`, or pre-existing user files under `~/.config/nushell/`, `~/.local/bin/nu`, or `~/.config/lazygit/`.

## Design Principles & Verification Gates

1. **Zero daemons & regular-file deployment:** `bin/sync` enforces `O_NOFOLLOW`, `0700` state/backup directories, `flock` single-writer locking, atomic `os.replace`, and post-install SHA-256 fingerprint guards on rollback.
2. **Untrusted repository safety:** Opening, `cd`'ing, or discovering projects never auto-executes `.envrc`, `.venv/bin/activate*`, `Justfile`, `Makefile`, `.nvim-tasks.json`, or `.git/hooks/*`.
3. **Read-only inspection defaults:** Git (`Prefix g`, `Ctrl-g`) and DevOps/infra channels (`k8s`, `containers`, `systemd`, `journals`, `ssh-hosts`) default to read-only inspection and require explicit confirmation for destructive actions.
4. **Unified verification:** Run `python3 tests/run_all.py` (unit, integration, 15-scenario E2E, `fish -n`, `scripts/keybinds-check --check`, Neovim headless suites, and isolated Tmux suites).

## Related Documentation

- [KEYBINDS.md](KEYBINDS.md) — Generated collision-checked keybinding reference
- [WORKFLOWS.md](WORKFLOWS.md) — End-to-end daily operational guide
- [CHANGELOG.md](CHANGELOG.md) — Unification history and release milestones
- [ROLLBACK.md](ROLLBACK.md) — Backup-safe deployment and rollback procedure
- [docs/contracts.md](docs/contracts.md) — Cross-tool integration contracts
- [docs/benchmarks.md](docs/benchmarks.md) — Post-integration `hyperfine` performance report
- [docs/security-portability.md](docs/security-portability.md) — Security posture & RHEL 9/10 portability assessment
- [docs/troubleshooting.md](docs/troubleshooting.md) — Diagnostics & recovery guide
- [docs/known-limitations.md](docs/known-limitations.md) — Documented scope boundaries & limitations
