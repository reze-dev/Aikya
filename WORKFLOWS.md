# AIKYA Workflows Guide

Daily operational workflows across Kitty, Tmux, Fish, Neovim, Television (`tv`), Fzf, Zoxide, Superfile, native Git (`delta` + `difft`), Obsidian/`glow`/`tldr`, language toolchains, DevOps diagnostics, and unified Rosé Pine dark/light theming.

- **Tmux `Prefix`:** `Ctrl-Space` (secondary: `Ctrl-b`), released before pressing the next key.
- **Neovim `<leader>`:** `Space` in Normal/Visual mode.
- **Keybindings Reference:** [KEYBINDS.md](KEYBINDS.md) (generated from `registry/keybinds.toml`).

---

## 1. Terminal Entry, Sessions & Multi-Worktree Isolation

### Kitty Startup & Bypass Rules
Kitty executes `~/.config/kitty/kitty-shell`:
1. **Ordinary local interactive launch:** Runs `sessionizer --startup "$PWD"`.
   - If `$PWD` matches an existing Tmux session (`session_name_for` + `session_path_is`), attaches to that exact session without auto-opening an editor.
   - Otherwise, attaches to the shell-only `runway-<hash6>` session rooted at `$HOME`.
2. **Automatic bypass to plain Fish (`/usr/bin/fish`):** Explicit commands (`kitty ... <cmd>`), non-TTY stdio, nested `$TMUX`, or SSH (`SSH_CONNECTION`, `SSH_CLIENT`, `SSH_TTY`).
3. **Kitty shortcuts:**
   - `Ctrl-Shift-F10`: Open a standalone interactive Fish OS window (`TMUX` unset).
   - `Ctrl-Shift-F12`: Open a new Kitty tab running `dev --pick`.

### Project & Worktree Sessions
- **From Fish (`dev`):** `dev` / `dev .` (current dir), `dev PATH`, `dev --pick` (interactive picker), `dev --sessions` (running sessions), `dev --refresh` (rebuild project cache), `dev --guide`.
- **From Tmux:**
  - `Prefix f`: Project picker (`sessionizer` popup). Project roots appear first (`[project]` / `[worktree]`), followed by deduplicated read-only `zoxide query -l` entries (`[zoxide]`).
  - `Prefix S`: Switch between running Tmux sessions.
  - `Prefix s`: Native Tmux session tree (`choose-tree -Zs`).
  - `Prefix d`: Detach without stopping Tmux or managed Neovim.
  - `Prefix G`: Manually refresh cached `@aikya_repo`, `@aikya_worktree`, and `@git_branch` statusline metadata (automatically refreshed on attach/detach/window/pane hooks with zero statusline polling).
  - `Prefix V`: Open the current pane's full joined scrollback (`scrollback-view`) inside a read-only Neovim popup (`less` fallback on minimal hosts) to search or yank large logs cleanly.
- **Multi-worktree isolation:** Linked Git worktrees resolve to distinct canonical paths, producing distinct Tmux session names, distinct `@aikya_worktree` badges, and separate `nvim-managed-*.sock` Neovim instances.
- **Terminal-native mouse & multi-page log selection:**
  - Wheel scrolling enters copy-mode at 2 lines/tick and only exits when scrolling back to `scroll_position == 0` with no active selection.
  - Mouse drag, double-click, and triple-click copy via `wl-copy` (OSC 52 fallback) using `copy-pipe-no-clear` (`@yank_with_mouse off`), preserving both your highlight and scroll position even if you release over the status bar or a pane border. Single left-click clears the highlight (keeping scrollback) or exits copy-mode at `scroll_position == 0`; plain right-click focuses without opening a menu (`Alt+Right-Click` keeps the Tmux menu).
  - **Multi-page range selection (`Alt+Left-Click`):** Drag (or `Alt+Click`) to set the start, scroll with the wheel or Tmux `>= 3.5` modal right-edge scrollbar, then `Alt+Click` the end to select and copy the full range without holding down left-click across pages.

---

## 2. Discovery & Session-Aware Editor Routing

### Designated Managed Neovim (`Prefix E`)
- Each Tmux session owns at most one managed Neovim (`nvim-managed-<id8>.sock` under private `0700` `$XDG_RUNTIME_DIR/ak/ed/<key8>/`).
- `Prefix E` (`editor --create --focus --pane #{pane_id} --dashboard`) focuses an existing verified instance or spawns a new `edit` window.
- Every reuse verifies all 6 checks (`metadata_valid`), including `probe-pid` (`editor-pid.lua`) over MessagePack RPC.
- File-opening callers (`tv-popup`, `palette`, `spf-editor`, `git-workbench`, `notes-picker`) omit `--create`: they forward paths verbatim via `editor-rpc.lua` if a verified managed editor exists, or fall back to local `nvim -- "$@"`.

### Television (`Prefix T`) & Fzf (`Prefix .`)
- **Fish line editor:** `Ctrl-r` (`tv` shell history), `Ctrl-t` (`tv` smart autocomplete), `Alt-c` (`fzf` directory jump), `Shift-Tab` (`fzf` completion).
- **Tmux `Prefix T`:** Opens `tv-popup` in `#{pane_current_path}` with custom channels (`files`, `dirs`, `zoxide`, `projects`, `tmux-sessions`, `tmux-windows`, `code`, `tasks`, `git-*`, `notes`, `docs`, `tldr`, `containers`, `k8s`, `systemd`, `journals`, `ssh-hosts`, `api-db`, `net-diag`). `Ctrl-h/j/k/l` pass through cleanly to `tv` via `@vim_navigator_pattern`.
- **Tmux `Prefix .` (or Fish `palette [mode]`):** Lightweight Fzf command palette (`file`, `project`, `session`, `git`, `process`, `ssh`, `config`, `notes`).

### Superfile (`Prefix e` & Standalone `spf`)
- **Standalone Fish (`Ctrl-o` or `spf`):** Launches `spf` (`cd_on_quit = true`) and syncs `PWD` via `tmux/scripts/spf-cd` (strict `shlex` parser accepting only `cd <abs_dir>`, never `source`).
- **Tmux `Prefix e`:** Opens `spf-route` popup with `EDITOR` scoped exclusively to `spf` (`spf-editor`) and explicit `SUPERFILE_ORIGIN_PANE=#{pane_id}`:
  - Press `e` on a file: routes verbatim to the caller session's managed Neovim (or local `nvim`).
  - Press `E` on a directory: choose `current workspace` (new Tmux window), `new workspace` (`sessionizer`), or `cancel` without polluting the caller pane.
  - Inside Tmux, use `H` in Superfile for previous panel (`S-Left` is bound to Tmux `previous-window`).

---

## 3. Native Git Workflow (`Prefix g` / `Ctrl-g` / Neovim)

- **Configuration (`git/gitconfig`):** Configures `delta` as the default diff/log/show pager (synced to dark/light via `~/.cache/aikya/theme/delta.gitconfig`), `difft` via `git dft` / `git difftool`, `init.defaultBranch = main`, `rerere.enabled = true`, and includes unmanaged `~/.gitconfig.local`.
- **Tmux `Prefix g`:** Opens `git-workbench` (`display-popup`) defaulting to read-only inspection (`status`, `diff-tv`, `diff-delta`, `diff-difft`, `log`, `branches`, `worktrees`, `stashes`, `repos`). Selecting files in `git-status` / `git-diff` opens them in managed Neovim. Destructive actions (`discard`, `branch-delete`, `stash-drop`, `reset-hard`) require exact typed confirmation.
- **Fish `Ctrl-g` (`fish/conf.d/aikya-git.fish`):** Opens `tv` `git-status` / `git-diff` / `git-workbench` directly in the shell.
- **Neovim (`nvim/lua/plugins/{git,navigation}.lua`):** `gitsigns` (`]g`/`[g`, `<leader>gs/gr/gp/gb/gd`) and Snacks native Git pickers (`<leader>gt` status, `<leader>gc` commits, `<leader>gH` file history).

---

## 4. Obsidian Vault, `glow` & `tealdeer` (`Prefix N`)

- **`Prefix N` (`notes-picker`) / `palette notes` / `tv notes`:** Scans `$NOTES_DIR` (default `~/Notes`) strictly read-only with `glow` Markdown previews, preserving all vault wikilinks and file mtimes.
  - `Enter`: open in managed Neovim (or local `nvim`).
  - `Alt-g`: open in fullscreen `glow` pager (`less` fallback).
  - `Alt-o`: open via Flatpak Obsidian (`obsidian://open?path=...`).
- **Fish `obsidian` (`fish/functions/obsidian.fish`):** Launches `flatpak run md.obsidian.Obsidian`.
- **Docs & Cheatsheets:** `tv docs` (`glow` preview) and `tv tldr` (`tealdeer` cheatsheets) degrade gracefully if tools or caches are absent.

---

## 5. Language Toolchains & Adaptive Layouts (`Prefix w`)

- **Tmux `Prefix w` (`workspace`):** Detects project manifests (`Cargo.toml` → `rust`, `go.mod`/`go.work` → `go`, `pyproject.toml`/`uv.lock` → `python`, `CMakeLists.txt`/`compile_commands.json` → `cpp`, `build.zig` → `zig`, Terraform/K8s → `infra`, plus `general` and `monitor`) and creates named windows at the project root **without** auto-running build, test, or deploy commands.
- **Task discovery (`tv tasks`):** Surfaces Cargo, UV/pytest, Go, CMake, Zig, and Just targets read-only without auto-executing untrusted `Justfile`, `Makefile`, `.envrc`, `.venv`, or `.nvim-tasks.json` files.
- **Neovim (`nvim/lua/core/{project,build,run,toolchain}.lua`):** `:Build` (`<leader>cb`), `:Run` (`<leader>cR`), `:Tasks` (`<leader>ck`), Neotest (`<leader>t*`), DAP (`<leader>d*`), and `conform.nvim`/`nvim-lint`.
- **Fish (`fish/conf.d/aikya-toolchains.fish`):** Deduplicated `mise`, `direnv` (requires explicit `direnv allow`), `uv`, `rustup`, `go` PATH setup and safe abbreviations.

---

## 6. DevOps, Diagnostics & Optional AI Launchers

- **Television channels:** `containers`, `k8s` (renders active `kubectl` context/namespace banner; treats `oc` as optional), `systemd`, `journals`, `ssh-hosts` (rejects `-`/`+`/globs, connects via `ssh --`), `api-db`, `net-diag`.
- **App Launcher (`Prefix a`):** Searches only installed tools (`command -v` checked) and opens in a project-scoped popup.
- **Optional AI Launchers (`tmux/scripts/ai-launch`):** Launches `opencode`, `agy`, or `codex` in the active project Tmux window/popup without modifying their configs, models, or credentials.

---

## 7. Unified Dark / Light Theme Switching (`Prefix u`)

- Press **`Prefix u`** or run `theme-switch dark|light`:
  - `rosepine` (dark) ↔ `rosepine-dawn` (light).
  - Live-reloads Kitty (`active-theme.conf` + `SIGUSR1`), Tmux (`themes/active.theme` + `source-file`), Neovim (`base46-theme` + live RPC `theme-rpc.lua`), Fish/Fzf/Bat/Glow/Starship/Delta (`$XDG_CACHE_HOME/aikya/theme/`), Television, Superfile, Btop (`aikya-active.theme`), and K9s (`aikya-active.yaml`).
  - Keeps all `bin/sync`-managed files static so `python3 bin/sync --dry-run` reports **0 drift** in both `dark` and `light` modes.
