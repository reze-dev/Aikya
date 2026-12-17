# AIKYA — Unified Development and Operations Environment

## 1. Mission & Role

Build **AIKYA**, a cohesive, terminal-native development and operations environment on Fedora Linux (COSMIC) by unifying existing tools into a single integrated system.

This is a **systems integration** project, not a superficial dotfiles tweak: applications must share consistent context propagation, navigation, keybindings, dark/light Rosé Pine aesthetics, lifecycle boundaries, and failure recovery.

**Many tools. One system. Zero friction.**

---

## 2. Scope, Toolset & Exclusions

### Core Stack
- **Kitty** — terminal rendering, local startup entry, graphics passthrough (`SIGUSR1` theme reload; `allow_remote_control no`).
- **Tmux** — exclusive multiplexer and workspace runtime (sessions, windows, panes, hooks, popups, menus, capture, resurrect/continuum).
- **Fish** — primary interactive shell (`4.x`), context-aware abbreviations, functions, completions.
- **Neovim** — primary IDE (`0.13+`, native Lua + `vim.pack`, Base46, lualine, Harpoon, Oil, LSP, DAP, Neotest, Conform, nvim-lint, gitsigns, Snacks).
- **Television (`tv`)** — rich contextual discovery with custom `cable/` channels and Rosé Pine styling (`Ctrl-R`/`Ctrl-T` in Fish, `Prefix T` in Tmux).
- **Fzf** — lightweight selection primitive for Tmux/shell integration scripts (`sessionizer`, `palette`, `app-launcher`, `fcd`/`fe`/`frg`).
- **Zoxide** — directory ranking integrated into Fish `cd`, `tv`, and `sessionizer` (`Prefix f` / `dev --pick`).
- **Superfile (`spf`)** — interactive filesystem browser (`spf-cd` on quit in standalone Fish; `Prefix e` popup via `spf-route` → `spf-editor` for verbatim file routing to Neovim + directory opening in current/new workspace).
- **Starship** — left/right + transient shell prompt synced to dark/light palette.
- **Git + Delta + Difftastic** — native version control (`delta` default pager synced to dark/light, `difft` on `git dft`/`difftool`, managed base `~/.gitconfig` including unmanaged `~/.gitconfig.local`).
- **Obsidian + Glow** — Flatpak Obsidian (`md.obsidian.Obsidian`) + `glow` Markdown preview/pager + Neovim editing over `NOTES_DIR` (default `~/Notes`, `Prefix N` / `palette notes` / `tv notes`).

### Supporting Utilities (Verify in Phase 0 Before Wiring)
Audit installed binaries, versions, shadowing, and existing configs before integrating:
- **Files, text & docs:** `bat`, `eza`, `rg`, `fd`, `sd`, `choose`, `jq`, `jaq`, `yq`, `mlr` (Miller), `dust`, `duf`, `procs`, `ouch`, `glow`, `tldr` (tealdeer), `fastfetch`.
- **Toolchains & tasks:** `cargo`/Rust (`rustup`), `uv`/Python, `go`/`golangci-lint`/`delve`, `clangd`/`cmake`/`clang-format`/`clang-tidy`, `zig`, `mise`, `direnv`, `just`, `make`, `watchexec`, `hyperfine`, `perf`, `ctags`, `tree-sitter`.
- **Platform, infra & diagnostics:** `podman`, `podman-compose`, `lazydocker`, `k9s`, `kubectl`/`oc`, `helm`, `terraform`/`tofu`, `ansible`, `posting`, `atac`, `harlequin`, `xh`, `curl`, `bandwhich`, `gping`, `trip` (Trippy), `doggo`, `mtr`, `btop`, `btm` (Bottom), `lazyjournal`, `ssh`.
- **AI CLI tools (optional):** `opencode`, `agy` (Antigravity CLI), `codex` — launchable in project Tmux context without altering configured models, credentials, or orchestration policies.

### Explicit Exclusions
- **No LazyGit:** Do not use or manage LazyGit (`lazygit/` config, `Prefix g`, Fish `Ctrl-g` / `gitui` / `lgit`, `Snacks.lazygit`, `theme-gen` LazyGit output). Reclaim `Prefix g` / `Ctrl-g` for native Git workflows (`git` + `tv` + `delta` + `difft` + `gitsigns`).
- **No Rex / Rune.**
- **No TUIOS, Zellij, GNU Screen, or alternative multiplexers.**
- **Nushell excluded from AIKYA core:** Prune `nushell/` and `integration/deploy-secondary.py` from `Aikya/`'s managed scope.
- **No Stow / symlinks:** Deploy regular files via a backup-safe `sync` CLI.
- **Non-destructive exclusion rule (§25):** Do **not** delete existing live user configs/binaries for excluded tools on disk (e.g. `~/.config/nushell`, `~/.local/bin/nu`, `~/.config/lazygit`).

---

## 3. Architectural Principles & Ownership Boundaries

- **Native-first & minimal coupling:** Prefer native hooks, options, CLI flags, sockets, and scripts; introduce zero custom daemons, databases, or message brokers.
- **Ownership:**
  - **Kitty** owns terminal rendering and local terminal lifecycle (`kitty-shell` attach/fallback, standalone Fish OS window).
  - **Tmux** owns workspaces, sessions, windows, panes, hooks, popups, menus, capture, and session restoration.
  - **Fish** owns interactive shell execution, completions, and abbreviations without breaking standard POSIX/Unix command semantics.
  - **Neovim** owns editing, LSP, formatting, linting, testing, debugging, and editor-local Oil/Harpoon workflows.
  - **Television** owns rich contextual discovery with previews and actions; **Fzf** owns script selection plumbing; **Zoxide** owns directory frecency.
  - **Superfile** owns standalone filesystem browsing (distinct from editor-local Oil.nvim).
  - **Git** owns repository state; **Obsidian** owns personal knowledge vaults (preserving links/integrity; repo ADRs/docs stay in repo `docs/adr/`).
  - **AIKYA** owns cross-application integration contracts, unified theme propagation, keybinding conflict detection, and reproducible deployment/rollback.

---

## 4. Target Architecture & Key Integration Decisions

### A. Canonical Single Source of Truth (`Aikya/`)
- Reconcile top-level `Aikya/` with live `~/.config/` (absorbing `integration/core-release/` `ude03-kitty.conf`, `routing-headless/`, `sessionizer`, `fish/{completions,conf.d}`, and `superfile/hotkeys.toml`).
- Add repo-managed top-level configs for **`git/`**, **`television/`**, **`bat/`**, **`glow/`**, and **`tealdeer/` (`tldr`)** alongside `kitty/`, `tmux/`, `fish/`, `nvim/`, `starship.toml`, and `superfile/`.
- Consolidate validation into top-level `tests/`, eliminate `/tmp/opencode` scratch paths (use `$XDG_RUNTIME_DIR` or `/tmp/aikya-*`), update all docs (`PROJECT.md`, `KEYBINDS.md`, `WORKFLOWS.md`, `CHANGELOG.md`, `ROLLBACK.md`), and retire `integration/core-release/` + `integration/deploy-secondary.py` once replaced and verified.

### B. Unified Backup-Safe Sync CLI (No Symlinks / Stow)
- Provide a single idempotent `sync` CLI (`--dry-run` default, `--apply` to install regular files with timestamped backups under `~/.local/state/aikya/backups/` and `--rollback`).
- Leave legacy `~/.local/state/ude-*` backup dirs untouched on disk.
- **Never** overwrite personal/runtime state: `~/.config/fish/fish_variables`, `~/.config/fish/user.fish`, `~/.gitconfig.local`, `~/.config/superfile/theme/` built-ins, `~/.local/share/nvim/`, and `$NOTES_DIR` contents.
- Create an empty `~/Notes` directory if missing (when `NOTES_DIR` is unset).

### C. Cross-App Dark/Light Aesthetics (`rosepine` ↔ `rosepine-dawn`)
- Fix `Prefix u` in `tmux/conf/keymaps.conf` to call `theme-switch dark|light` instead of raw `source-file`.
- Propagate one semantic palette (derived from Base46 `rosepine` / `rosepine-dawn`) cleanly without clobbering `sync` checks:
  - **Kitty:** managed `active-theme.conf` + `SIGUSR1` live reload across running instances.
  - **Tmux:** `themes/{dark,light}.conf`, `themes/active.theme`, statusline/copy-mode/popup/menu polish without slow periodic subprocesses.
  - **Neovim:** `base46-theme` (`rosepine` ↔ `rosepine-dawn`) + live RPC push to active `nvim-managed-*` sockets in `$XDG_RUNTIME_DIR`.
  - **Shell & CLI/TUIs:** Fish (`FZF_DEFAULT_OPTS`, `BAT_THEME`, prompt/theme sync), Fzf, Television, Starship, Bat, Git/Delta, Glow, Superfile, Btop, K9s.

### D. Workspace Lifecycle, Worktrees & Routing
- **Worktrees & adaptive layouts:** Distinguish multiple Git worktrees cleanly across `sessionizer`, statusline/workspace identity, and Neovim; detect project manifests (`Cargo.toml`, `go.mod`, `pyproject.toml`, `CMakeLists.txt`, Terraform/K8s) for adaptive `Prefix w` layouts.
- **Discovery & Notes:**
  - `Prefix T` → `television` popup in `#{pane_current_path}` with custom `cable/` channels (`zoxide`, `tldr`, `glow`, `notes`, native `git`, `cargo`/`uv`/`go`/`just` tasks, containers/K8s, systemd/journals, SSH hosts, API tools).
  - `Prefix N` → Notes picker (`$NOTES_DIR` with `glow` preview → `Enter` managed Neovim, `Alt-g` `glow` pager, `Alt-o` Flatpak Obsidian).
  - `zoxide` frecent directories merged (deduplicated after project roots) into `sessionizer` (`Prefix f` / `dev --pick`).
- **Superfile (`spf`):**
  - Standalone Fish `spf` uses safe `spf-cd` (deployed path `~/.config/tmux/scripts/spf-cd`) to sync shell `PWD` on quit.
  - Tmux `Prefix e` (`spf-route` → `spf-editor`) routes selected files (`e`) verbatim (spaces, Unicode, leading `-`, trailing LF) to session-local managed Neovim, and supports opening directories in the current or a new Tmux workspace without leaving stale state in the caller pane.
- **Keybinding registry & conflict checker:** Centralized registry covering Kitty, Tmux, Fish, Fzf, Television, Neovim, and Superfile that validates against collisions and generates `KEYBINDS.md`.

### E. Security, Untrusted Hooks & Enterprise Linux Portability
- **Untrusted repos:** Never auto-execute untrusted project hooks or environment files (`direnv`, `.nvim-tasks.json`, `just`, `.venv`).
- **Native Git safety:** Never auto-commit, push, force-push, reset, discard, or rewrite user changes; confirm destructive operations.
- **Platform/Infra:** Read-only inspection defaults; show active K8s/Podman/SSH context clearly before mutating actions.
- **RHEL 9/10 SSH portability:** Tmux remains independently usable; never assume Fish, Neovim, or Rust tools exist on remote servers; SSH bypasses local-only Kitty/Tmux startup hooks cleanly and never deploys configs to remote hosts.

---

## 5. Phased Execution Plan (with Independent Verification)

Execute incrementally; do not advance past a phase with an unresolved critical defect or failing gate:

- **Phase 0 — Discovery, Audit & Baseline:** Audit every §2 utility (versions, paths, shadowing, active configs), build dependency/capability matrix, audit keybinding conflicts, benchmark Fish/Neovim/Tmux/discovery/routing baselines with `hyperfine`, and record baseline report.
- **Phase 1 — Architecture, Contracts & Keybinding Registry:** Write shared integration contracts (`docs/contracts.md`), `docs/adr/` decisions, centralized keybinding registry + conflict validator, and architecture doc updates.
- **Phase 2 — Foundational Runtime (Kitty, Tmux, Fish, Sync Skeleton):** Reconcile top-level `kitty/`, `tmux/`, `fish/`, adaptive workspace/worktree metadata, Tmux visual overhaul, RHEL/SSH portability guards, and base `sync` CLI.
- **Phase 3 — Discovery, Editor & Filesystem Routing:** Unify `television` + `cable/` channels, `fzf` plumbing, `zoxide` integration, Neovim managed instance/worktree routing, `spf-cd` + `spf-route` file & directory actions, and `Prefix T`.
- **Phase 4 — Language Toolchains & Task Workflows:** Coordinate `cargo`, `uv`, `go`, `cmake`/`clangd`, `zig` (if installed), `mise`, `direnv`, `just`, adaptive `Prefix w` layouts, and untrusted-hook safety.
- **Phase 5 — Native Git & Obsidian Knowledge Workflows:** Implement managed `gitconfig` + `delta` + `difft` + `.gitconfig.local`, native Git `Prefix g` / `tv` / Fish / Neovim workflows (zero LazyGit), `~/Notes` + Flatpak Obsidian + `glow` + `Prefix N` + `tldr` workflows.
- **Phase 6 — DevOps, API, DB, Monitoring & AI CLI Integration:** Integrate verified platform utilities (`podman`, `lazydocker`, `k9s`, `lazyjournal`, `btop`/`bottom`, `posting`/`atac`, `harlequin`, `xh`, network diagnostics) with read-only defaults & visible context, plus optional AI CLI workspace launchers (`opencode`, `agy`, `codex`).
- **Phase 7 — Unified Aesthetics:** Wire `theme-switch dark|light` (`rosepine` ↔ `rosepine-dawn`) across Kitty (`SIGUSR1`), Tmux, Neovim (`base46-theme` + live RPC), Fish, Fzf, Television, Starship, Bat, Delta, Glow, Superfile, Btop, and K9s.
- **Phase 8 — End-to-End Validation, Security & Performance:** Run unified `tests/` (isolated `$HOME`, `$XDG_*`, private Tmux servers) covering all 15 required scenarios (startup attach, routing, multi-project & worktree isolation, spaces/Unicode/symlinks, SSH isolation, fallback on missing optional tools, keybinding conflict check, security checks, `hyperfine` regression check).
- **Phase 9 — Documentation, Rollback & Release:** Finalize `PROJECT.md`, `KEYBINDS.md`, `WORKFLOWS.md`, `CHANGELOG.md`, `ROLLBACK.md`, troubleshooting guide, known limitations, retire `integration/core-release/` + `integration/deploy-secondary.py`, and verify `--dry-run` / `--apply` / `--rollback` cleanly.

---

## 6. Agent Team Operating Rules (`/teamwork`)

When executing with **`/teamwork`**:
- **Phase 0 first:** Complete discovery, audit, and baseline measurements with read-only researchers before editing live or repo configs.
- **Bounded ownership & independent verification:** Implementers make scoped edits per module/phase; an independent reviewer/verifier checks contracts, tests, keybinding conflicts, security, and performance rather than trusting self-assessment.
- **Escalation:** Escalate only genuine blockers, destructive/live-apply approvals, or architectural trade-offs requiring user decision.
