# AIKYA Phase 0 Audit & Baseline Report

- **Date:** 2026-12-08
- **Workspace:** `/home/asuna/Projects/Aikya`
- **Audit Mode:** Strictly read-only across `/home/asuna/Projects/Aikya` and `~/.config/`; benchmarks executed on isolated tmux sockets (`tmux -L ...`) and ephemeral temp dirs (cleaned up immediately). No secrets, private keys, passwords, tokens, or `.env` files were read or recorded.

---

## 1. Executive Summary & Architectural Risk Assessment

### Key Findings
1. **Repo vs Live Drift & Split-Brain Deployment:**
   - `/home/asuna/Projects/Aikya` and live `~/.config/` have diverged across `kitty`, `tmux`, `fish`, and `superfile`.
   - Live `~/.config/kitty/kitty.conf` runs `shell /usr/bin/fish` and includes `ude03-kitty.conf` (`shell $HOME/.config/kitty/kitty-shell` + `kitty_mod+f10` standalone Fish OS window), whereas repo `kitty/kitty.conf` sets `shell $HOME/.config/kitty/kitty-shell` directly and maps `kitty_mod+f10` to `dev --pick` (contradicting `ude03-kitty.conf` and `KEYBINDS.md`).
   - Live `~/.config/tmux` is its own git repo (`master`) with uncommitted modifications and untracked `integration/core-release/routing-headless/` files (`routing/keymaps-ude03.conf`, `scripts/spf-route`, `scripts/spf-editor`, `scripts/probe-pid`, `scripts/editor-pid.lua`, `scripts/palette`). Repo `tmux/scripts/` has `spf-cd` and `superfile-open` which do **not** exist in live `~/.config/tmux/scripts/`.
   - Live `~/.config/fish/config.fish` still executes unsafe `source "$lastdir"` for Superfile `cd_on_quit`, while repo `fish/config.fish` invokes `"$__fish_config_dir/../tmux/scripts/spf-cd"` (missing live!). Live `~/.config/superfile/config.toml` also lacks `cd_on_quit = true`.
   - Repo `fish/` is missing `fish/conf.d/rustup.fish` and `fish/completions/dev.fish` that exist live.
   - Repo lacks top-level managed configs for `git/` (`~/.gitconfig` is currently absent), `television/`, `bat/`, `glow/`, and `tealdeer/` (`tldr`).
2. **PATH Shadowing (`tv`):**
   - `/usr/local/bin/tv` (`8,827,280` bytes, unmanaged) shadows `/usr/bin/tv` (`8,630,224` bytes, Fedora RPM `television-0.15.9-1.fc45.x86_64`). Both currently report `television 0.15.9`, but an RPM update to `/usr/bin/tv` will remain shadowed until `/usr/local/bin/tv` is reconciled.
3. **Optional Packages (Pre-R3 Audit vs Post-R3 Gate):**
   - Initial Phase 0 audit identified 9 missing optional §2 tools: **Toolchains/tasks** (`golangci-lint`, `dlv`, `cmake`) and **Platform/infra** (`kubectl`, `oc`, `helm`, `terraform`, `tofu`, `ansible`).
   - **Post-R3 Gate:** 8 of 9 optional packages were installed and verified (`cmake 4.3.0`, `golangci-lint 2.15.0`, `dlv 1.27.2`, `helm v4.2.2`, `tofu v1.12.3`, `ansible core 2.22.0`, `kubectl v1.37.3`, `terraform v1.17.3`; see §7). Only `oc` (OpenShift CLI) is unavailable in standard Fedora/mise repositories and remains an optional graceful-fallback target.
4. **High-Impact Keybinding Collisions & Excluded-Tool Leftovers:**
   - **Tmux `C-h/j/k/l` (`vim-tmux-navigator`) vs Television (`tv`):** `@vim_navigator_pattern` does not include `tv`. When `tv` runs inside a Tmux pane (`Ctrl-r` / `Ctrl-t` in Fish), `C-j`/`C-k`/`C-h`/`C-l` (bound by `tv` for navigation/help/layout) are intercepted by Tmux pane switching.
   - **Tmux `C-l` vs Fish `C-l` (`clear`):** Shadowed inside Tmux (requires `Prefix C-l`).
   - **Tmux `Prefix C-Space` vs Neovim `<C-space>`:** Tmux intercepts `Ctrl-Space`, shadowing Neovim Treesitter incremental selection (`<C-space>` in Normal/Visual) and `blink.cmp` completion trigger (`<C-space>` in Insert) unless sent twice.
   - **Tmux `prefix2 C-b` vs Fish `C-b` & Neovim `blink.cmp <C-b>`:** Intercepted by Tmux as secondary prefix.
   - **Tmux `-T root` `S-Left`/`S-Right`/`M-H`/`M-L`/`M-Arrows` vs Superfile/Fish/Neovim:** Intercepted at root table in Tmux panes (e.g., Superfile `shift+left` panel switch).
   - **Tmux default `Prefix T`:** Tmux 3.8 binds `Prefix T` to `select-pane -T`; wiring `Prefix T` to Television must explicitly overwrite it.
   - **Excluded tools still wired in repo & live:** `Prefix g` (Tmux), `Ctrl-g` (Fish), `<leader>gg`/`<leader>gl` (Neovim `Snacks.lazygit`), `theme-gen` LazyGit adapter, `tui*`/`gitui`/`lgit` Fish aliases, `nushell/`, `integration/deploy-secondary.py`.
5. **Performance Baselines (`hyperfine`):**
   - `fish -i -c exit`: **111.6 ms ± 10.3 ms** (hotspot: `mise activate fish` 17.1 ms, `starship` 6.2 ms, `tv` 5.8 ms, `fzf` 4.8 ms, `zoxide` 4.7 ms, `go env` 4.0 ms, `direnv` 3.2 ms).
   - `nvim --headless +qa`: **22.1 ms ± 5.1 ms**.
   - `tmux` cold server + `new-session -d`: **30.5 ms ± 1.4 ms**; warm `new-session -d` + `kill-session`: **9.1 ms ± 0.2 ms**.

### Implementation Constraints & Acceptance Criteria for Downstream Phases
- **Non-destructive exclusions:** Keep `~/.config/nushell`, `~/.local/bin/nu`, `~/.config/lazygit`, `/usr/bin/lazygit`, `/usr/bin/rex`, `~/.local/bin/tuios`, and `~/.local/state/{ude-*,rex,rex-rune,lazygit}` untouched on disk.
- **No symlinks / Stow:** Deploy regular files via backup-safe `sync` CLI; preserve `fish_variables`, `user.fish`, `.gitconfig.local`, built-in `superfile/theme/*`, `~/.local/share/nvim/`, and `$NOTES_DIR` contents.
- **Missing-tool graceful fallback:** `oc` (unavailable in standard Fedora/mise repos) and all optional tools (especially on minimal RHEL 9/10 SSH hosts) must degrade cleanly without broken aliases, failed startup checks, or healthcheck errors.
- **Standalone `~/.config/tmux/.git`:** Migration to `Aikya/` single source of truth must account for `~/.config/tmux` currently being an independent git working tree with uncommitted state.

---

## 2. Task 1: Tool & Package Inventory (Initial Phase 0 Snapshot)

`PATH` observed:
`/home/asuna/.gemini/antigravity-cli/bin:/home/asuna/.local/share/mise/shims:/home/asuna/.local/bin:/home/asuna/.opencode/bin:/home/asuna/.cargo/bin:/usr/local/bin:/usr/bin`
*(Note: on Fedora, `/bin` is a UsrMerge symlink to `/usr/bin`, so `/bin/<cmd>` is not real shadowing. Real shadowing is flagged explicitly. Tools marked `MISSING` below prior to R3 installation are updated in §7 Post-R3 Optional Package Status.)*

### 2.1 Core Stack

| Tool | Status | Resolved Path | Version | Shadowing / Notes | Active Config Path(s) (Existence / Type / Mode) |
|---|---|---|---|---|---|
| `kitty` | Installed | `/usr/bin/kitty` | `kitty 0.48.2` | None | `~/.config/kitty/` dir `0755` (`kitty.conf`, `ude03-kitty.conf`, `kitty-shell`, `current-theme.conf`, `kitty.conf.bak`) |
| `tmux` | Installed | `/usr/bin/tmux` | `tmux 3.8` | None | `~/.config/tmux/` dir `0755` (own `.git`, `conf/`, `scripts/`, `routing/`, `themes/`, `layouts/`, `docs/`, `tests/`, `benchmarks/`); `~/.local/share/tmux/resurrect/` dir `0755` |
| `fish` | Installed | `/usr/bin/fish` | `fish, version 4.9.3` | None | `~/.config/fish/` dir `0755` (`config.fish`, `config.fish.bak`, `fish_variables`, `conf.d/`, `functions/`, `completions/`) |
| `nvim` | Installed | `/usr/bin/nvim` | `NVIM v0.13.0-dev+2253-9ac77ca701` | None | `~/.config/nvim/` dir `0755` (`init.lua`, `lua/`, `nvim-pack-lock.json`, `assets/`, `scripts/`, `docs/`); `~/.local/share/nvim/` dir `0755` |
| `tv` | Installed | `/usr/local/bin/tv` | `television 0.15.9` | **SHADOWED:** `/usr/local/bin/tv` (8,827,280 B) shadows `/usr/bin/tv` (8,630,224 B, RPM `television-0.15.9-1.fc45.x86_64`) | `~/.config/television/` dir `0755` (`config.toml`, empty `cable/` dir) |
| `fzf` | Installed | `/usr/bin/fzf` | `0.75.0 (Fedora)` | None | `~/.config/fzf` MISSING (env opts set in `fish/config.fish` / `_theme-env.sh`) |
| `zoxide` | Installed | `/home/asuna/.local/bin/zoxide` | `zoxide 0.10.0` | None | `~/.config/zoxide` MISSING; `~/.local/share/zoxide/db.zo` exists (`0755` dir) |
| `spf` | Installed | `/usr/bin/spf` | `superfile version v1.6.1` | None | `~/.config/superfile/` dir `0700` (`config.toml`, `hotkeys.toml`, `theme/` with `tmux-dark.toml`, `tmux-light.toml` + 23 built-ins) |
| `starship` | Installed | `/usr/bin/starship` | `starship 1.28.0` | None | `~/.config/starship.toml` regular file `0755` |
| `git` | Installed | `/usr/bin/git` | `git version 2.56.1` | None | `~/.gitconfig` MISSING; `~/.gitconfig.local` MISSING; `~/.config/git` MISSING |
| `delta` | Installed | `/usr/bin/delta` | `delta 0.20.1` | None | Configured via gitconfig (currently `~/.gitconfig` MISSING) |
| `difft` | Installed | `/usr/bin/difft` | `Difftastic 0.69.0` | None | Configured via gitconfig (currently `~/.gitconfig` MISSING) |
| `glow` | Installed | `/usr/bin/glow` | `glow version v3.0.0` | None | `~/.config/glow/` dir `0700` (`glow.yml`) |
| Obsidian (Flatpak) | Installed | `flatpak` (`md.obsidian.Obsidian`) | `1.15.1` (`stable`, `user`) | Flatpak user install | `~/Notes` MISSING |

### 2.2 Supporting Utilities — Files, Text & Docs

| Tool | Status | Resolved Path | Version | Config / Notes |
|---|---|---|---|---|
| `bat` | Installed | `/usr/bin/bat` | `bat 0.26.1` | `~/.config/bat/themes/{tmux-dark,tmux-light}.tmTheme` (`0755` dir); no `bat/config` file |
| `eza` | Installed | `/usr/bin/eza` | `v0.23.5 [+git]` | `~/.config/eza` MISSING |
| `rg` | Installed | `/usr/bin/rg` | `ripgrep 15.2.0` | `~/.config/ripgrep` MISSING |
| `fd` | Installed | `/usr/bin/fd` | `fd 10.5.2` | `~/.config/fd` MISSING |
| `sd` | Installed | `/home/asuna/.local/bin/sd` | `sd 1.0.0` | — |
| `choose` | Installed | `/home/asuna/.local/bin/choose` | `choose 1.3.7` | — |
| `jq` | Installed | `/usr/bin/jq` | `jq-1.8.2` | — |
| `jaq` | Installed | `/home/asuna/.local/bin/jaq` | `jaq 3.2.0` | — |
| `yq` | Installed | `/usr/bin/yq` | `mikefarah yq v4.53.3` | — |
| `mlr` | Installed | `/usr/bin/mlr` | `mlr 6.13.0` | — |
| `dust` | Installed | `/usr/bin/dust` | `Dust 1.2.8` | — |
| `duf` | Installed | `/usr/bin/duf` | `duf (built from source)` | — |
| `procs` | Installed | `/home/asuna/.local/bin/procs` | `procs 0.14.12` | — |
| `ouch` | Installed | `/usr/bin/ouch` | `ouch 0.8.2` | — |
| `tldr` | Installed | `/home/asuna/.local/bin/tldr` | `tealdeer 1.9.1` | `~/.config/tealdeer` MISSING; `~/.config/tldr` MISSING |
| `fastfetch` | Installed | `/usr/bin/fastfetch` | `fastfetch 2.68.1 (x86_64)` | `~/.config/fastfetch` MISSING |

### 2.3 Supporting Utilities — Toolchains & Tasks

| Tool | Status | Resolved Path | Version | Notes |
|---|---|---|---|---|
| `cargo` | Installed | `/home/asuna/.cargo/bin/cargo` | `cargo 1.100.1` | Symlink → `/home/asuna/.cargo/bin/rustup` |
| `rustc` | Installed | `/home/asuna/.cargo/bin/rustc` | `rustc 1.100.1` | Symlink → `/home/asuna/.cargo/bin/rustup` |
| `rustup` | Installed | `/home/asuna/.cargo/bin/rustup` | `rustup 1.29.3` | `fish/conf.d/rustup.fish` sources `~/.cargo/env.fish` |
| `uv` | Installed | `/usr/bin/uv` | `uv 0.13.10` | Manages `posting` & `harlequin` under `~/.local/share/uv/tools/` |
| `python3` | Installed | `/usr/bin/python3` | `Python 3.15.2` | Symlink → `/usr/bin/python3.15` |
| `go` | Installed | `/usr/bin/go` | `go1.27.4-X:nodwarf5 linux/amd64` | Symlink → `/usr/lib/golang/bin/go`; `~/go/bin` absent |
| `golangci-lint` | **MISSING (Pre-R3)** | — | — | Installed in R3 (`2.15.0`, see §7) |
| `dlv` | **MISSING (Pre-R3)** | — | — | Installed in R3 (`1.27.2`, see §7) |
| `clangd` | Installed | `/usr/bin/clangd` | `23.1.6 (Fedora 23.1.6-1.fc45)` | — |
| `cmake` | **MISSING (Pre-R3)** | — | — | Installed in R3 (`4.3.0`, see §7) |
| `clang-format` | Installed | `/usr/bin/clang-format` | `23.1.6 (Fedora 23.1.6-1.fc45)` | — |
| `clang-tidy` | Installed | `/usr/bin/clang-tidy` | `LLVM 23.1.6` | — |
| `zig` | Installed | `/usr/bin/zig` | `0.18.0` | — |
| `mise` | Installed | `/home/asuna/.local/bin/mise` | `2026.11.14` | `~/.config/mise` & `~/.local/share/mise/shims` absent pre-R3 (`mise` shims active post-R3) |
| `direnv` | Installed | `/usr/bin/direnv` | `2.37.1` | `~/.config/direnv` absent |
| `just` | Installed | `/usr/bin/just` | `just 1.59.0` | — |
| `make` | Installed | `/usr/bin/make` | `GNU Make 4.4.1` | — |
| `watchexec` | Installed | `/home/asuna/.local/bin/watchexec` | `watchexec 2.8.0 +pid1` | — |
| `hyperfine` | Installed | `/usr/bin/hyperfine` | `hyperfine 1.20.0` | — |
| `perf` | Installed | `/usr/bin/perf` | `7.3.8-300.fc45.x86_64` | — |
| `ctags` | Installed | `/usr/bin/ctags` | `Universal Ctags 6.2.1` | — |
| `tree-sitter` | Installed | `/usr/bin/tree-sitter` | `tree-sitter 0.26.11` | — |

### 2.4 Supporting Utilities — Platform, Infra & Diagnostics

| Tool | Status | Resolved Path | Version | Config / Notes |
|---|---|---|---|---|
| `podman` | Installed | `/usr/bin/podman` | `podman version 6.2.1` | — |
| `podman-compose` | Installed | `/usr/bin/podman-compose` | `podman version 6.2.1` | — |
| `lazydocker` | Installed | `/home/asuna/.local/bin/lazydocker` | `unversioned` (local build) | `~/.config/lazydocker` MISSING |
| `k9s` | Installed | `/usr/bin/k9s` | `0.51.0` | `~/.config/k9s/` dir `0700` (`config.yaml`, `skins/tmux-{dark,light}.yaml`) |
| `kubectl` | **MISSING (Pre-R3)** | — | — | Installed in R3 (`v1.37.3`, see §7) |
| `oc` | **MISSING** | — | — | Unavailable in standard Fedora/mise repos; graceful-fallback target (see §7) |
| `helm` | **MISSING (Pre-R3)** | — | — | Installed in R3 (`v4.2.2`, see §7) |
| `terraform` | **MISSING (Pre-R3)** | — | — | Installed in R3 (`v1.17.3`, see §7) |
| `tofu` | **MISSING (Pre-R3)** | — | — | Installed in R3 (`v1.12.3`, see §7) |
| `ansible` | **MISSING (Pre-R3)** | — | — | Installed in R3 (`core 2.22.0`, see §7) |
| `posting` | Installed | `/home/asuna/.local/bin/posting` | `posting v2.11.1` (via `uv tool`) | Symlink → `~/.local/share/uv/tools/posting/bin/posting`; `~/.config/posting` MISSING |
| `atac` | Installed | `/usr/bin/atac` | `atac 0.24.0` | `~/.config/atac` MISSING |
| `harlequin` | Installed | `/home/asuna/.local/bin/harlequin` | `harlequin 2.18.0` (via `uv tool`) | Symlink → `~/.local/share/uv/tools/harlequin/bin/harlequin`; `~/.config/harlequin` MISSING |
| `xh` | Installed | `/home/asuna/.local/bin/xh` | `xh 0.26.3` | — |
| `curl` | Installed | `/usr/bin/curl` | `curl 8.21.0` | — |
| `bandwhich` | Installed | `/usr/bin/bandwhich` | `bandwhich 0.23.1` | — |
| `gping` | Installed | `/usr/bin/gping` | `gping 1.21.0` | — |
| `trip` | Installed | `/home/asuna/.local/bin/trip` | `trip 0.13.0` | — |
| `doggo` | Installed | `/home/asuna/.local/bin/doggo` | installed (no `--version` output) | — |
| `mtr` | Installed | `/usr/bin/mtr` | `mtr 0.96` | — |
| `btop` | Installed | `/usr/bin/btop` | `btop version: 1.4.7` | `~/.config/btop/` dir `0755` (`btop.conf`, empty `themes/` dir) |
| `btm` | Installed | `/usr/bin/btm` | `bottom 0.14.7` | `~/.config/bottom` MISSING |
| `lazyjournal` | Installed | `/home/asuna/.local/bin/lazyjournal` | `0.8.8` | `~/.config/lazyjournal` MISSING |
| `ssh` | Installed | `/usr/bin/ssh` | `OpenSSH_10.6p1` | `~/.ssh/` dir `0700` (`known_hosts`, `known_hosts.old`; no private keys/config scanned) |

### 2.5 AI CLI Tools (Optional)

| Tool | Status | Resolved Path | Version | Config Dir (existence only) |
|---|---|---|---|---|
| `opencode` | Installed | `/home/asuna/.opencode/bin/opencode` | `opencode v2.4.5` | `~/.config/opencode/` dir `0755` |
| `agy` | Installed | `/home/asuna/.local/bin/agy` | `1.5.26` | `~/.gemini/antigravity-cli` |
| `codex` | Installed | `/home/asuna/.local/bin/codex` | `codex-cli 0.174.0` | Symlink → `~/.codex/packages/standalone/...`; `~/.codex/` dir `0755` |

### 2.6 Excluded Tools on Disk (Preserve Untouched)

| Tool / Path | Status | Details |
|---|---|---|
| `lazygit` | Installed | `/usr/bin/lazygit` (`0.66.3`); `~/.config/lazygit/` (`config.yml`, `0755`); `~/.local/state/lazygit/` |
| `rex` | Installed | `/usr/bin/rex` (`rex 1.0.1`); `~/.config/rex` MISSING; `~/.local/state/rex/` & `rex-rune/` present |
| `rune` | MISSING | `rune` not in PATH (`rex-rune` may exist separately; not in core stack) |
| `tuios` | Installed | `/home/asuna/.local/bin/tuios` (`0.13.3`); `~/.config/tuios` MISSING |
| `nu` (Nushell) | Installed | `/home/asuna/.local/bin/nu` (`0.117.0`); `~/.config/nushell/` (`config.nu`, `history.txt`, `0755`) |
| `zellij` / `screen` / `stow` | MISSING | Not installed; `~/.config/zellij` MISSING |
| Legacy UDE state | Present | `~/.local/state/ude-core`, `ude-dashboard`, `ude-nvim`, `ude-secondary` (leave untouched) |

---

## 3. Dependency Graph & Integration Capability Matrix

### Current Integration State
- **Kitty → Tmux → Fish:**
  - Live Kitty delegates startup via `ude03-kitty.conf` → `~/.config/kitty/kitty-shell`. `kitty-shell` checks explicit args / non-TTY / `$TMUX` / `$SSH_*`, calls `sessionizer --startup "$PWD"`, attaches if matched, or falls back to `/usr/bin/fish`.
  - **Gap:** Repo `kitty/kitty.conf` contradicts `ude03-kitty.conf` on `kitty_mod+f10` (`dev --pick` vs standalone `/usr/bin/fish`).
- **Tmux ↔ Neovim (`editor`, `editor-run`, `editor-rpc.lua`, `probe-pid`):**
  - Live `~/.config/tmux/scripts/` uses `probe-pid` → `editor-pid.lua` (bounded headless RPC PID verification), `editor-rpc.lua`, `spf-route`, `spf-editor`.
  - **Broken/Diverged:** Repo `tmux/scripts/_integration.sh` uses older `nvim --server "$sock" --remote-expr 'getpid()'` instead of `probe-pid` + `editor-pid.lua` (which live uses!). Repo `tmux/scripts/` lacks `probe-pid`, `editor-pid.lua`, `spf-route`, `spf-editor`.
- **Tmux ↔ Superfile (`spf-route` / `spf-cd`):**
  - **Broken in both directions:** Repo `fish/config.fish` calls `~/.config/tmux/scripts/spf-cd` (which is **missing** in live `~/.config/tmux/scripts/`), while live `~/.config/fish/config.fish` runs unsafe `source "$lastdir"` and live `~/.config/superfile/config.toml` omits `cd_on_quit = true`.
- **Television (`tv`) ↔ Fish / Tmux / Zoxide:**
  - `tv` is wired into Fish (`tv init fish`, owning `Ctrl-r`/`Ctrl-t` while suppressing fzf's `Ctrl-r`/`Ctrl-t`), **but**:
    - `~/.config/television/cable/` is completely **empty** (`[]`); no custom channels exist yet (`zoxide`, `tldr`, `glow`, `notes`, `git`, `cargo`/`uv`/`go`/`just`, `podman`/`k9s`, `ssh`, `systemd`).
    - `Prefix T` in Tmux is **not wired** yet (still Tmux default `select-pane -T`).
    - `tv` is **not** in `tmux` `@vim_navigator_pattern`.
- **Git + Delta + Difftastic:**
  - Binaries `git`, `delta`, `difft` are installed, **but** `~/.gitconfig` is MISSING and repo `Aikya/` has no `git/` config directory yet.
  - Native Git workflows are blocked by LazyGit placeholders (`Prefix g`, Fish `Ctrl-g`, Neovim `<leader>gg`/`<leader>gl`).
- **Obsidian + Glow + Notes:**
  - Flatpak Obsidian (`1.15.1`) and `glow` (`3.0.0`) are installed (`~/.config/glow/glow.yml` exists), **but** `~/Notes` is MISSING, `Prefix N` is unbound, and `palette notes` requires `NOTES_DIR` opt-in.
- **Theme Propagation (`theme-switch` / `theme-gen`):**
  - Live `Prefix u` calls raw `source-file themes/{dark,light}.conf` instead of `theme-switch dark|light`, bypassing `theme-gen`!
  - `theme-gen` currently writes adapters for `fzf`, `bat`, `btop`, `k9s`, `superfile`, and excluded `lazygit`, while missing unified live sync for **Kitty (`SIGUSR1`), Neovim (`base46-theme` + live RPC), Starship, Television, Delta, and Glow**.

---

## 4. Task 2: Repo vs Live Diff Summary

### Git Status
- **`/home/asuna/Projects/Aikya`:** Branch `main` (`7ac0ea2 Initialize Aikya root repository...`), clean except untracked `.scratch/`.
- **`~/.config/tmux`:** Independent git repo on branch `master` (`473b185`), **dirty** with:
  - Modified: `README.md`, `conf/keymaps.conf`, `conf/options.conf`, `docs/WORKFLOWS.md`, `scripts/sessionizer`, `scripts/workspace`
  - Untracked: `routing/`, `scripts/_integration.sh`, `scripts/editor`, `scripts/editor-pid.lua`, `scripts/editor-rpc.lua`, `scripts/editor-run`, `scripts/palette`, `scripts/probe-pid`, `scripts/spf-editor`, `scripts/spf-route`
- **`~/.config/nvim`:** Not a git repo (`.git` absent); files are **identical** to `Aikya/nvim/`.

### Per-Component Diff (`Aikya/` vs `~/.config/`)

| Component | Status | Exact Differences |
|---|---|---|
| `kitty/` vs `~/.config/kitty/` | **DIFFERS** | `kitty.conf` differs (repo sets `shell $HOME/.config/kitty/kitty-shell` & `kitty_mod+f10 -> dev --pick`; live sets `shell /usr/bin/fish` & `include ude03-kitty.conf`). Live-only: `ude03-kitty.conf`, `kitty.conf.bak`. |
| `tmux/` vs `~/.config/tmux/` | **DIFFERS** | `conf/keymaps.conf` differs (repo has `TMUX_ORIGIN_PANE`, `Prefix E`, `Prefix .`, `superfile-open`; live omits `TMUX_ORIGIN_PANE` on `f`/`S`, sets `e -> spf`, and sources `routing/keymaps-ude03.conf`). `scripts/_integration.sh` differs (live uses `probe-pid`; repo uses `nvim --server --remote-expr`). Live-only: `routing/`, `scripts/{editor-pid.lua,probe-pid,spf-editor,spf-route}`, `nvim.log`, `tmux.conf.bak-20261130`. Repo-only: `scripts/{spf-cd,superfile-open}`. |
| `fish/` vs `~/.config/fish/` | **DIFFERS** | `config.fish` differs (`spf` wrapper: repo uses `spf-cd`; live uses unsafe `source "$lastdir"`). Live-only: `completions/dev.fish`, `conf.d/rustup.fish`, `config.fish.bak`, `fish_variables`. (`functions/dev.fish` and `functions/palette.fish` are identical.) |
| `nvim/` vs `~/.config/nvim/` | **IDENTICAL** | Zero file diffs. |
| `superfile/` vs `~/.config/superfile/` | **DIFFERS** | `config.toml` differs (repo adds `cd_on_quit = true`; live omits it). Live-only: `hotkeys.toml`, `theme/` (25 theme files). |
| `starship.toml` vs `~/.config/starship.toml` | **IDENTICAL** | Identical contents (live permissions are `0755`). |
| `integration/core-release/` vs live `~/.config/` | **IDENTICAL** | All 15 deployed artifacts (`kitty-shell`, `ude03-kitty.conf`, `_theme-env.sh`, `sessionizer`, `keymaps-ude03.conf`, `palette.fish`, `_integration.sh`, `editor*`, `palette`, `probe-pid`, `spf-editor`, `spf-route`) are byte-for-byte identical to live `~/.config/`. |
| Managed configs missing from `Aikya/` | **ABSENT IN REPO** | `git/`, `television/`, `bat/`, `glow/`, `tealdeer/` (while `~/.config/{television,bat,glow}` already exist live). |

---

## 5. Task 3: Keybinding Audit

### 5.1 Active Keybinding Surfaces Audited
- **Kitty (`kitty/kitty.conf` + `ude03-kitty.conf`):** `kitty_mod` (`ctrl+shift`) + `f12` (picker tab `dev --pick`), `kitty_mod+f10` (OS window — `dev --pick` in repo vs `/usr/bin/fish` in live `ude03-kitty.conf`). Default Kitty `ctrl+shift+c/v` clipboard.
- **Tmux (`tmux list-keys -T root` and `-T prefix` on live config):**
  - Prefix: `C-Space` (`prefix2 C-b`).
  - `-T root`: `C-h/j/k/l` (`vim-tmux-navigator`), `M-Left/Right/Up/Down` (resize 5), `S-Left/Right` & `M-H/L` (prev/next window), mouse bindings.
  - `-T prefix`: `c`, `C`, `"`, `%`, `f`, `S`, `s`, `E`, `.`, `n`, `p`, `,`, `<`, `>`, `&`, `x`, `z`, `b`, `J`, `{`, `}`, `o`, `L`, `Space`, `g` (`lazygit`), `e` (`spf-route`), `m` (`btop`), `O` (`ssh-window`), `r`, `R`, `u` (raw theme menu), `P`, `a`, `D`, `t`, `v`, `w`, `?`, `X`, `G` (git-branch), `I`/`U` (TPM), `y`/`Y` (`tmux-yank`), `C-r`/`C-s` (`resurrect`), `C-l` (`send-keys C-l`), plus Tmux defaults (`T` `select-pane -T`, `0-9`, `[`, `]`, etc.).
- **Fish (`fish -i -c bind`):** `ctrl-r` (`tv_shell_history`), `ctrl-t` (`tv_smart_autocomplete`), `alt-c` (`fzf-cd-widget`), `shift-tab` (`fzf_complete`), `ctrl-o` (`spf`), `ctrl-g` (`lazygit`), `ctrl-x,ctrl-e` (`edit_command_buffer`), `ctrl-l` (`clear`), plus preset Emacs bindings (`ctrl-b`, `ctrl-f`, `ctrl-p`, `ctrl-n`, `ctrl-e`, `ctrl-u`, `ctrl-s`, `ctrl-d`, `ctrl-c`).
- **Neovim (`nvim/lua/core/keymaps.lua`, `core/lsp.lua`, `plugins/*.lua`):** `<leader>` = `Space` (normal/visual); `<C-h/j/k/l>` (`vim-tmux-navigator`), `<C-Up/Down/Left/Right>` (resize), `<C-e>` (Harpoon menu, Normal; hide blink.cmp, Insert), `<C-space>` (Treesitter select, Normal/Visual; blink.cmp trigger, Insert), `<C-b>`/`<C-f>`/`<C-j>`/`<C-k>`/`<C-y>` (blink.cmp, Insert), `<C-/>` / `<C-_>` (Snacks float terminal), `<leader>gg`/`gl` (Lazygit), `<leader>gc`/`gH`/`gt` (Snacks git), `<leader>g*` (gitsigns), `<leader>f*`/`p*`/`h*`/`d*`/`t*`/`c*`/`l*`/`u*`/`b*`/`q*`/`x*`/`s*`/`r*`/`G*`.
- **Superfile (`~/.config/superfile/hotkeys.toml`):** `e` (`open_file_with_editor`), `E` (`open_current_directory_with_editor`), `Q` (`cd_quit`), `q`/`esc` (`quit`), `j/k/h/l`, `shift+left`/`H` (prev panel), `tab`/`L` (next panel), `shift+down`/`J`, `shift+up`/`K`, `ctrl+n/r/c/x/d/v/w/a/e/p`.
- **Television (`~/.config/television/config.toml`):** In-TUI `ctrl-j`/`ctrl-k` (next/prev), `ctrl-h` (help), `ctrl-l` (layout), `ctrl-o` (preview), `ctrl-t` (remote control), `ctrl-x` (actions), `ctrl-y` (copy), `ctrl-r` (reload), `ctrl-s` (sources), `ctrl-f` (cycle previews), `f12` (status bar).

### 5.2 Collisions, Shadowed Sequences & Contradictions

| Key / Chord | Layers Involved | Severity | Details |
|---|---|---|---|
| `C-h / C-j / C-k / C-l` | Tmux `-T root` vs `tv` & Fish & `spf` | **HIGH** | `@vim_navigator_pattern` only forwards `view|vim|nvim|fzf|ssh`. Inside Tmux panes: (1) `tv` invoked via Fish `Ctrl-r`/`Ctrl-t` has `ctrl-j/k/h/l` **hijacked** by Tmux pane switching; (2) Fish `ctrl-l` (`clear`) is **shadowed** (requires `Prefix C-l`). |
| `Ctrl-Space` | Tmux `prefix` vs Neovim Treesitter & `blink.cmp` | **MEDIUM** | Tmux intercepts `Ctrl-Space`, shadowing Neovim `<C-space>` (Treesitter expand selection & `blink.cmp` complete) inside Tmux unless double-pressed (`send-prefix`). |
| `Ctrl-b` | Tmux `prefix2` vs Fish & Neovim `blink.cmp` | **MEDIUM** | `core.conf` sets `prefix2 C-b` (`unbind C-b` only removes `-T prefix C-b`), intercepting Fish `backward-char` and Neovim `<C-b>` scroll/page-up inside Tmux. |
| `S-Left / S-Right` | Tmux `-T root` vs Superfile & Fish/Neovim | **MEDIUM** | Tmux `-T root` intercepts `S-Left`/`S-Right` (`previous-window`/`next-window`), shadowing Superfile `previous_file_panel = ['shift+left', 'H']` inside Tmux panes (`H` remains usable). |
| `kitty_mod+f10` | Repo `kitty.conf` vs `ude03-kitty.conf` / `KEYBINDS.md` | **HIGH** | Repo `kitty/kitty.conf:3309` launches `dev --pick`, whereas live `ude03-kitty.conf:7` & `KEYBINDS.md:32` launch standalone `/usr/bin/fish` (`TMUX` unset). |
| `Prefix T` | Tmux 3.8 default vs `spec.md` §4D | **LOW (Planned)** | Tmux 3.8 binds `Prefix T` to `select-pane -T`; Television popup binding will intentionally overwrite it. |
| `ctrl-o` (in Fish vs `tv`) | Fish vs `tv` TUI | **INFO** | No runtime conflict (`ctrl-o` is Fish line-editor binding for `spf`, while inside `tv` TUI `ctrl-o` toggles preview). |

### 5.3 Excluded Tool Bindings / References to Prune (Milestones 03–11)
- **LazyGit:**
  - `tmux/conf/keymaps.conf:44` (`bind -N "Git (lazygit popup)" g ... lazygit`) & `tmux/conf/hooks.conf:18` comment
  - `fish/config.fish:341-344` (`gitui`, `lgit` aliases) & `fish/config.fish:1017-1019` (`bind -M $mode \cg 'lazygit; ...'`)
  - `nvim/lua/plugins/navigation.lua:319,364,365` (`Snacks.lazygit` enabled + `<leader>gg`, `<leader>gl`)
  - `tmux/scripts/theme-gen:249-282`, `tmux/tests/theme-test.sh`, `tmux/scripts/app-launcher:13-14`, `tmux/scripts/healthcheck:28`
- **Nushell / Rex / Rune / TUIOS:**
  - `nushell/config.nu` & `integration/deploy-secondary.py`
  - `fish/config.fish:371-378` (`tui*` aliases for `tuios`)
  - `tmux/scripts/palette:169` (`~/.config/nushell/config.nu` listed in config mode)
  - `PROJECT.md`, `KEYBINDS.md`, `WORKFLOWS.md`, `CHANGELOG.md`, `ROLLBACK.md`, `tmux/docs/*`, `nvim/docs/*` references to LazyGit, Nushell, Rex/Rune.

---

## 6. Task 4: Performance Baselines (`hyperfine`)

Measured with `hyperfine 1.20.0` (`--style basic`) on 2026-12-08.

| Workload | Command | Warmup / Runs | Mean ± σ | Min … Max |
|---|---|---|---|---|
| **Fish interactive startup** | `fish -i -c exit` | 5 / 30 | **111.6 ms ± 10.3 ms** | 94.1 ms … 130.4 ms |
| **Neovim headless startup** | `nvim --headless +qa` | 5 / 30 | **22.1 ms ± 5.1 ms** | 18.9 ms … 35.6 ms |
| **Tmux cold server + session** | `tmux -L <sock> -f ~/.config/tmux/tmux.conf new-session -d -s bench 'sleep 5'` | 3 / 20 | **30.5 ms ± 1.4 ms** | 28.3 ms … 34.6 ms |
| **Tmux warm session create/kill** | `tmux -L <sock> new-session -d -s test-s 'sleep 5' && tmux -L <sock> kill-session -t test-s` | 5 / 30 | **9.1 ms ± 0.2 ms** | 8.8 ms … 9.8 ms |
| **Project discovery (`fd`)** | `fd --absolute-path --type d --hidden --no-require-git ... --max-depth 5 . ~/Projects ~/.config` | 3 / 20 | **10.3 ms ± 1.0 ms** | 8.2 ms … 11.8 ms |
| **Sessionizer target resolution** | `TMUX= ~/.config/tmux/scripts/sessionizer --startup /home/asuna/Projects/Aikya` | 5 / 30 | **31.5 ms ± 2.1 ms** | 28.3 ms … 39.6 ms |
| **Sessionizer cache refresh** | `XDG_CACHE_HOME=<tmp> ~/.config/tmux/scripts/sessionizer --refresh` | 2 / 10 | **40.1 ms ± 1.3 ms** | 37.9 ms … 42.3 ms |
| **Television CLI (`-N`)** | `tv list-channels` | 5 / 30 | **4.5 ms ± 0.4 ms** | 3.7 ms … 5.2 ms |
| **Neovim RPC PID probe** | `~/.config/tmux/scripts/probe-pid <tmp-nvim.sock> 3` | 3 / 20 | **15.0 ms ± 3.2 ms** | 11.9 ms … 21.3 ms |

### Fish Startup Profile Breakdown (`fish --profile-startup`)
Total `config.fish` eval sum: **88.55 ms** (out of 111.6 ms total startup). Top subprocess/init contributors:
1. `mise activate fish | source`: **17.09 ms** (incl. `mise hook-env`: 7.38 ms)
2. `starship init fish | source`: **6.23 ms**
3. `tv init fish | source`: **5.77 ms**
4. `fzf --fish | source`: **4.82 ms**
5. `zoxide init fish --cmd cd | source`: **4.67 ms**
6. `go env GOBIN`: **4.02 ms** (runs even on non-interactive `fish` invocations!)
7. `direnv hook fish | source`: **3.23 ms**

---

## 7. Post-R3 Optional Package Status

Verified via `command -v` and `--version` / `version` after the R3 optional package installation gate:

| Tool | Status | Resolved Path | Verified Version | Notes |
|---|---|---|---|---|
| `cmake` | Installed | `/usr/bin/cmake` | `cmake version 4.3.0` | Fedora system package |
| `golangci-lint` | Installed | `/usr/bin/golangci-lint` | `2.15.0` (`built with go1.27.4-X:nodwarf5 from Fedora on 2026-11-19T00:00:00Z`) | Fedora system package |
| `dlv` | Installed | `/usr/bin/dlv` | `Delve Debugger Version: 1.27.2` | Fedora system package |
| `helm` | Installed | `/usr/bin/helm` | `v4.2.2+gb05881c` | Fedora system package |
| `tofu` | Installed | `/usr/bin/tofu` | `OpenTofu v1.12.3` | Fedora system package |
| `ansible` | Installed | `/usr/bin/ansible` | `ansible [core 2.22.0]` | Fedora system package |
| `kubectl` | Installed | `/home/asuna/.local/share/mise/shims/kubectl` | `v1.37.3` | Installed via `mise` shim |
| `terraform` | Installed | `/home/asuna/.local/share/mise/shims/terraform` | `Terraform v1.17.3` | Installed via `mise` shim |
| `oc` | **Unavailable** | — | — | Unavailable in standard Fedora/mise repositories; remains an optional graceful-fallback target |

### Notes for Downstream Milestones
- All 8 newly installed optional §2 packages (`cmake`, `golangci-lint`, `dlv`, `helm`, `tofu`, `ansible`, `kubectl`, `terraform`) are present on `PATH` and verified.
- `oc` (OpenShift CLI) is unavailable in standard Fedora/mise repositories and will remain an optional graceful-fallback target across `television/cable/`, `tmux/scripts/healthcheck`, and `tmux/layouts/infra.conf`.
- Downstream workflows must still guard optional binaries (`command -v` / conditional checks) so minimal hosts (e.g., RHEL 9/10 SSH targets) and environments without `oc` degrade cleanly with zero errors.
