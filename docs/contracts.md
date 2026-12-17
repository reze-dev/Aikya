# AIKYA Shared Integration Contracts

> Canonical cross-tool contracts for AIKYA (`GLOSSARY.md` defines domain terms; `docs/adr/0001`–`0004` record architectural decisions). Every helper, hook, manifest, and test suite implements these interfaces without side-channel daemons or test-only shortcuts.

---

## 1. Session, Worktree & Managed Editor Socket Contract

### 1.1 Canonical Path & Tmux Session Identity (`tmux/scripts/sessionizer`)

- **Inputs:**
  - `sessionizer` (interactive `fzf` project picker)
  - `sessionizer --sessions` (switch existing Tmux sessions)
  - `sessionizer --recent` (cache mtime-ordered projects)
  - `sessionizer --refresh` (rebuild project cache atomically)
  - `sessionizer <path>` (create or attach session for `<path>`)
  - `sessionizer --startup <path>` (resolve and ensure session without attaching; print attach target on stdout)
  - `sessionizer --attach-existing <path>` (attach only if matching session exists)
  - `sessionizer --fallback` (create or attach shell-only **Runway**)
- **Canonicalization:** Every path resolves via `canon = realpath -e -- "$path"`. Non-existent or non-directory targets fail non-zero (`exit 1`) without creating a session.
- **Session Name (`session_name_for(canon)`):**
  - Format: `<sanitized_basename>-<hash6>`
  - `<sanitized_basename>` maps `.:` → `--` and any character outside `[A-Za-z0-9_-]` → `-` (fallback `proj` if empty).
  - `<hash6>` is the first 6 hex characters of a deterministic digest of the **full canonical path** `canon`.
  - Total name strictly matches `^[A-Za-z0-9_-]+$`.
- **Collision Refusal:** Before attaching or reusing an existing session `name`, `session_path_is(name, canon)` verifies `realpath -e "#{session_path}" == "$canon"`. If `name` exists for a different canonical path, `sessionizer` fails non-zero (`exit 1`) and refuses to attach.
- **Runway Session:** `runway-<hash6(realpath($HOME))>`, rooted at `$HOME`, shell-only; never auto-starts a **Managed Editor**.
- **Worktree Differentiation (`Worktree Identity`):**
  - Distinct Git worktrees occupy distinct canonical paths (`canon`), yielding distinct **Session Identity** names and distinct **Managed Editor** sockets.
  - Event-driven Tmux hooks (`git-branch --set` on `client-attached`, `client-detached`, `after-select-window`, `after-select-pane`, `window-linked`, `session-created`, and manual `Prefix G`) detect linked worktrees (`git rev-parse --git-dir` vs `--git-common-dir`) and store `@aikya_repo`, `@aikya_worktree`, and `@git_branch` on the session/window without periodic statusline subprocess polling.
- **Zoxide Integration:** `sessionizer` queries `zoxide query -l` strictly read-only, deduplicates entries against discovered project roots, and appends remaining frecent directories after project roots. It never mutates `~/.local/share/zoxide/db.zo`.
- **Exit Codes:** `0` on success or user cancellation (`Esc` in interactive picker with no selection); `1` on invalid path, hash collision, or Tmux failure; `2` on invalid CLI usage.

### 1.2 Private Runtime Root & `nvim-managed-*` Socket Layout (`_integration.sh`, `editor`, `editor-run`, `theme-switch`)

- **Runtime Root Resolution:**
  - Preferred root: `$XDG_RUNTIME_DIR/ak` when `XDG_RUNTIME_DIR` is non-empty, `-d && ! -L && -O`, and `${#XDG_RUNTIME_DIR} <= 55`.
  - **Length Guard & Fallback:** If `XDG_RUNTIME_DIR` is unset, invalid, or `${#XDG_RUNTIME_DIR} > 55`, fall back to `${TMPDIR:-/tmp}/ak-$(id -u)/ak`.
  - Root and parent `ak-$(id -u)` directories are created with `chmod 700` and verified `-d && ! -L && -O`.
  - Test harnesses MUST use short runtime directories (e.g., `tempfile.mkdtemp(prefix="ak-")`) so `sun_path` constraints are never violated.
- **Per-Session Editor Directory:**
  - `$session_dir = $root/ed/<key8>`, created and verified `chmod 700`, `-d && ! -L && -O`.
  - `key8` is the first 8 hex characters of `sha256("$server_pid|$server_socket|$session_id")`.
- **Unique Managed Socket Path:**
  - Format: `$session_dir/nvim-managed-<id8>.sock`, where `id8` is 8 hex characters derived from high-resolution timestamp, `$$`, and randomness.
  - Overhead beyond `$root` is 39 bytes (`/ed/<key8>/nvim-managed-<id8>.sock`).
  - **Hard `sun_path` Guard:** Enforce `${#sock} <= 100` bytes before launch; refuse and exit `1` if exceeded. Never reuse an existing socket path (`[[ ! -e "$sock" ]]`).
- **Metadata File (`$session_dir/meta`, mode `0600`, atomic write via `mktemp` + `mv -f`):**
  ```text
  version=1
  server_socket=<tmux socket_path>
  server_pid=<tmux server pid>
  session_id=<tmux $N>
  session_name=<session name>
  pane_id=<tmux %N>
  window_id=<tmux @N>
  socket=<full nvim-managed-*.sock path>
  pid=<pane nvim root pid>
  cwd=<canonical workspace path>
  created=<unix epoch seconds>
  ```
- **Concurrency Lock:** `flock -w 15` on `$session_dir/lock` (fd `9`) serializes concurrent `editor` create/reuse/focus operations for that session. Timeout returns non-zero (`exit 1`).

### 1.3 6-Point Reuse Validation (`metadata_valid`) & Create vs. Open Separation

An existing **Managed Editor** socket is eligible for reuse **if and only if all 6 checks pass**:

1. **Metadata integrity:** `$session_dir/meta` exists, is a regular non-symlink file (`-f && ! -L`), and every required key (`version`, `server_socket`, `server_pid`, `session_id`, `pane_id`, `window_id`, `socket`, `pid`) is non-empty.
2. **Server & session match:** `server_socket`, `server_pid`, and `session_id` match the explicit target Tmux server and session (`tmux display-message -p -t "$session_id" '#{socket_path}|#{pid}'`).
3. **Socket path & ownership:** `socket` matches `$session_dir/nvim-managed-*.sock` (plus transitional read-only match for legacy `$XDG_RUNTIME_DIR/integration/editor/*/nvim-*.sock` during upgrade), and satisfies `-S && -O && ! -L`.
4. **Live process cmdline:** `/proc/$m_pid/cmdline` exists and contains `nvim`, `--listen`, and `$m_sock`.
5. **Tmux pane & PID match:** Target pane `$m_pane` still belongs to `$session_id`, `$m_window`, and `#{pane_pid} == $m_pid`.
6. **Bounded headless RPC PID probe (`probe-pid` + `editor-pid.lua`):**
   - `probe-pid "$m_sock" 3` executes `timeout 3 nvim --headless -u NONE -i NONE -l editor-pid.lua "$m_sock" </dev/null`.
   - `editor-pid.lua` connects via `vim.fn.sockconnect("pipe", sock, { rpc = true })`, calls `nvim_exec_lua("return vim.fn.getpid()", {})`, closes the channel, and emits a base-10 positive integer `serving_pid` on stdout.
   - `serving_pid` must equal `$m_pid` or descend from `$m_pid` via `/proc/*/status` `PPid` traversal (`integration_pid_is_descendant`).

**Create vs. Open Separation (`tmux/scripts/editor`):**
- **Explicit target resolution:** Target comes strictly from `--session-name`, `--pane` (requiring `TMUX`), or trusted `$TMUX`/`$TMUX_PANE`. Never query an implicit active pane (`display-message` without `-t`).
- **`--create` callers** (`Prefix E`, explicit workspace startup): may spawn a new `edit` window via `editor-run` when `metadata_valid` fails, passing initial paths in a `0600` NUL-delimited `$session_dir/request.XXXXXX` file (deleted by `editor-run` before `exec nvim --listen "$sock"`), and polling up to 6s (`120 * 0.05s`) until metadata + `probe-pid` confirm readiness.
- **Non-`--create` file-opening callers** (`palette`, `spf-editor`, `tv` actions): reuse a verified managed socket via `editor-rpc.lua`, or when no verified socket is live fall back to local `nvim -- "$@"`. They MUST NEVER create a new `edit` Tmux window.
- **Stale/crashed recovery:** If `metadata_valid` fails on any of the 6 points, reuse is denied without unlinking unrelated sockets; `--create` allocates a fresh `nvim-managed-<id8>.sock` and atomically replaces `meta`.
- **Exit Codes (`editor`, `editor-run`, `probe-pid`, `editor-pid.lua`, `editor-rpc.lua`):**
  - `0`: operation succeeded (or `--dry-run` printed route plan).
  - `1`: target missing, lock timeout, RPC connection failure, probe failure/timeout, `sun_path > 100`, or readiness timeout.
  - `2`: invalid CLI arguments, missing required flags, or invalid timeout/socket syntax.

### 1.4 Verbatim Path Safety

All file-routing boundaries MUST preserve filenames containing spaces, Unicode, symlinks (where valid file targets are opened), quotes, leading `-`, and embedded or trailing `\n`:
- Path normalization uses NUL-framed `realpath -mz -- "$p"` (`IFS= read -r -d ''`), never unframed `$(realpath ...)` command substitution which strips trailing `\n`.
- Request queues (`$session_dir/request.XXXXXX`) use NUL (`\0`) record delimiters.
- Remote forwarding uses `editor-rpc.lua` (`nvim_exec_lua` with typed MessagePack string array arguments), never `--remote`, shell `eval`, or Ex-command string interpolation. `editor-rpc.lua` loads buffers via `vim.fn.bufadd` / `vim.fn.bufload` and preserves an existing modified buffer without discarding edits.
- Local fallback invokes `exec nvim -- "${files[@]}"` so leading `-` filenames are never parsed as flags.

---

## 2. Superfile Contracts (`spf-cd`, `spf-route`, `spf-editor`)

### 2.1 Standalone Fish `spf` Wrapper & `spf-cd`

- **Config prerequisite:** `superfile/config.toml` sets `cd_on_quit = true`.
- **Fish wrapper contract (`fish/config.fish`):**
  1. Queries `lastdir_file = spf path-list --lastdir-file` and records `stat -c %Y` (`before`) if present.
  2. Executes `command spf $argv` and captures exit status `$result`.
  3. Checks `stat -c %Y` (`after`); only if `after` is non-empty and `after != before` invokes `~/.config/tmux/scripts/spf-cd "$lastdir_file"`.
  4. Never executes `source` or `eval` on `$lastdir_file`; only executes `cd -- "$newdir"` if `spf-cd` outputs an existing directory. Returns `$result`.
- **`tmux/scripts/spf-cd [LASTDIR_FILE]`:**
  - **Inputs:** Optional path argument; if omitted, calls `spf path-list --lastdir-file`.
  - **Validation:**
    - Path must be absolute (`/*`), regular file (`-f`), non-symlink (`! -L`), and `<= 8192` bytes. (If `spf` is absent or file is missing/symlink/oversized, exits `0` with empty stdout.)
    - Reads file bytes and parses via Python `shlex.split(raw.strip())`: accepts **only** an exact 2-element list `["cd", abs_dir]` where `abs_dir.startswith("/")` and `os.path.isdir(abs_dir)` is true.
  - **Outputs & Exit Codes:**
    - Valid `cd <abs_dir>`: writes exact `abs_dir` to stdout (no trailing shell syntax), exits `0`.
    - Missing/non-regular/symlink/oversized file or missing `spf`: empty stdout, exits `0`.
    - Malformed `shlex` syntax, multi-statement/command-injection payload, relative path, or non-existent directory: empty stdout, exits `2`.

### 2.2 Tmux `Prefix e` (`spf-route` → `spf-editor`) & Directory-Open Flow

- **Popup binding (`tmux/conf/keymaps.conf`):** `Prefix e` captures `SUPERFILE_ORIGIN_PANE=#{pane_id}` and opens a sized `display-popup -E` running `spf-route`.
- **`tmux/scripts/spf-route [DIR]`:**
  - Resolves origin pane from `SUPERFILE_ORIGIN_PANE` (or `TMUX_ORIGIN_PANE`, or `TMUX_PANE` when `TMUX` is set); validates `^%[0-9]+$`.
  - Resolves starting directory from optional `[DIR]` (`-d` checked) or `tmux display-message -p -t "$pane" '#{pane_current_path}'`.
  - Requires `spf` on `PATH` and executable `$CONF/scripts/spf-editor` (exits `1` with stderr message if missing).
  - Exports `EDITOR` (`"$CONF/scripts/spf-editor"`, or `"spf-editor"` with `$CONF/scripts` prepended to `PATH` when `$CONF` contains whitespace) and `SUPERFILE_ORIGIN_PANE` **strictly on the `exec spf "$cwd"` child process**. The caller pane environment is never mutated.
- **`tmux/scripts/spf-editor PATH...`:**
  - Inside Tmux (`TMUX` non-empty): requires explicit `SUPERFILE_ORIGIN_PANE` (or `TMUX_ORIGIN_PANE`) matching `^%[0-9]+$`; refuses implicit active-pane guessing (`exit 2`). Outside Tmux: rejects a dangling `SUPERFILE_ORIGIN_PANE` (`exit 2`).
  - **File selection (`spf` `e`, non-directory `$1`):**
    - Invokes `exec "$CONF/scripts/editor" --focus --pane "$pane" -- "$@"` inside Tmux (or without `--pane` outside Tmux) — **never** `--create`.
    - If `editor` helper is missing/non-executable, falls back to `exec nvim -- "$@"`.
  - **Directory selection (`spf` `E` / `open_current_directory_with_editor`, `[[ -d "$1" ]]`):**
    - **Inside Tmux (validated `$pane` → `$session_id`):** prompts inside the popup via `fzf` (or a POSIX `/dev/tty` numbered prompt fallback if `fzf` is absent) with exactly 3 choices:
      1. `current workspace`: runs `tmux new-window -t "$session_id:" -c "$dir"` (never injects `cd` into a busy caller pane) and exits `0`.
      2. `new workspace`: runs `"$CONF/scripts/sessionizer" "$dir"` and exits `0`.
      3. `cancel` (`Esc` / `Ctrl-C` / selection `cancel`): performs no action and exits `0`.
    - **Outside Tmux (`TMUX` unset):** runs `exec nvim -- "$dir"` (Oil).
  - **Cleanup:** Popup exits `0` on completion or cancel with zero stale files or caller-pane environment mutations.

---

## 3. Unified Theme Switching Contract (`theme-switch dark|light`)

- **Palette Source of Truth:** Rosé Pine `rosepine` (`dark`) ↔ `rosepine-dawn` (`light`), defined in `tmux/themes/palette.conf` and generated deterministically by `tmux/scripts/theme-gen`.
- **CLI (`tmux/scripts/theme-switch dark|light`):**
  - **Inputs:** `dark` or `light` (invoked directly or via `Prefix u` menu).
  - **Exit Codes:** `0` on success; `2` on invalid/missing argument.
  - **Non-killing guarantee:** Never kills or restarts running Kitty, Tmux, Neovim, Fish, or user processes.
- **Theme-Mode `sync --dry-run` Drift Invariance (Single Mechanism):**
  - Every `sync`-managed file under `~/.config/` and `~/.gitconfig` MUST be **byte-static** across `dark` and `light` switches. `theme-switch` and `theme-gen` MUST NEVER modify a `sync`-managed file in place.
  - Mutable/generated theme outputs live exclusively in:
    1. `${XDG_CACHE_HOME:-$HOME/.cache}/aikya/theme/` (`palette.env`, `palette.fish`, `fzf.sh`, `fzf.fish`, `starship.toml`, `delta.gitconfig`, `glow-style.json`)
    2. `${XDG_STATE_HOME:-$HOME/.local/state}/nvim/base46-theme`
    3. The fixed 6-file **`runtime_theme_state`** allowlist (seeded by `sync --apply` only when absent; excluded from `sync --dry-run` content-drift hashes):
       - `~/.config/kitty/active-theme.conf`
       - `~/.config/tmux/themes/active.theme`
       - `~/.config/television/themes/aikya-active.toml`
       - `~/.config/superfile/theme/aikya-active.toml`
       - `~/.config/btop/themes/aikya-active.theme`
       - `~/.config/k9s/skins/aikya-active.yaml`
- **Per-Tool Atomic Propagation:**
  1. **Kitty:** Static `kitty/kitty.conf` sets `allow_remote_control no` and `include active-theme.conf`. `theme-switch` atomically writes `rosepine-{dark,light}.conf` → `~/.config/kitty/active-theme.conf` and signals `pkill -USR1 -u "$(id -u)" -x kitty` (ignoring absence when Kitty is not running).
  2. **Tmux:** Static `tmux/tmux.conf` sources `themes/active.theme`. `theme-switch` atomically writes `source-file -q $CONF/themes/$variant.conf` to `themes/active.theme` and runs `tmux source-file "$CONF/themes/$variant.conf"`.
  3. **Neovim:** Writes `rosepine` or `rosepine-dawn` to `${XDG_STATE_HOME:-$HOME/.local/state}/nvim/base46-theme` and invokes Lua RPC `require("core.theme").apply("<variant>")` on every `probe-pid`-verified `$root/ed/*/nvim-managed-*.sock` socket.
  4. **Fish & Fzf:** `theme-gen` writes `$XDG_CACHE_HOME/aikya/theme/palette.{env,fish}` and `fzf.{sh,fish}`. Static `fish/conf.d/aikya-theme.fish` checks `palette.fish` mtime in `fish_prompt` (zero subprocesses when unchanged) to refresh `fish_color_*`, `FZF_DEFAULT_OPTS`, `BAT_THEME`, `GLOW_STYLE`, and `STARSHIP_CONFIG`.
  5. **Starship:** `theme-gen` writes `$XDG_CACHE_HOME/aikya/theme/starship.toml`; `aikya-theme.fish` points `STARSHIP_CONFIG` there (falling back to `~/.config/starship.toml`).
  6. **Git + Delta:** Static `git/gitconfig` includes `[include] path = ~/.cache/aikya/theme/delta.gitconfig`, regenerated by `theme-gen` with `[delta] light = false|true`.
  7. **Bat & Glow:** Static `bat/config` omits `--theme` and reads `BAT_THEME` (`tmux-dark`/`tmux-light` from `~/.config/bat/themes/`); static `glow/glow.yml` pairs with `GLOW_STYLE` (`$XDG_CACHE_HOME/aikya/theme/glow-style.json`, fallback `dark`/`light`).
  8. **Television & Superfile:** Static `television/config.toml` and `superfile/config.toml` set `theme = "aikya-active"`. `theme-switch` atomically updates `~/.config/television/themes/aikya-active.toml` and `~/.config/superfile/theme/aikya-active.toml` without touching built-in `superfile/theme/*`.
  9. **Btop & K9s:** `theme-switch` atomically writes `~/.config/btop/themes/aikya-active.theme` (preserving user `btop.conf`) and `~/.config/k9s/skins/aikya-active.yaml` (`k9s/config.yaml` marker-guarded, static `skin: aikya-active`).

---

## 4. Backup-Safe `sync` CLI Contract (`bin/sync`)

- **Manifest Discovery:** Reads modular JSON fragments `sync.d/*.json` in sorted filename order.
- **Default Mode:** `--dry-run` (performs zero filesystem mutations; prints planned `create`, `update`, `unchanged`, `seed`, and `preserve` actions).
- **Flags:**
  - `--dry-run` (default; combinable with `--rollback <backup_id>`)
  - `--apply` (execute deployment or rollback)
  - `--rollback <backup_id>` (restore preimage state for `<backup_id>`)
- **Path, Symlink & Containment Safety:**
  - Refuses `HOME=/`, `/tmp`, `/var/tmp`, or `$HOME` located inside the AIKYA repo root.
  - Refuses symlinks (`O_NOFOLLOW` + explicit `lstat` chain checks) on every repo source file, every destination parent component below `$HOME`, and every destination target path.
  - Acquires exclusive single-writer `flock` on `~/.local/state/aikya/sync.lock` for `--apply` and `--rollback --apply`.
- **`--apply` Deployment Sequence:**
  1. Pre-validates all source files, parent directory chains, and `HOME` containment before writing anything.
  2. Creates private `0700` timestamped backup directory `~/.local/state/aikya/backups/<backup_id>/` containing preimage copies and `manifest.json` (`backup_id`, `created_at`, per-target `preimage` (`absent` or `file` + `sha256` + `mode`), `installed` (`sha256` + `mode`), and `created_dirs`).
  3. Installs each managed file atomically (`mkstemp` in target directory → write → `fsync` → `chmod` → `os.replace` → `fsync` parent dir).
  4. Seeds `runtime_theme_state` files **only when absent**; excludes them from `--dry-run` drift comparison.
  5. Creates empty `~/Notes` (`0755`) **only** when `NOTES_DIR` is unset and `~/Notes` does not exist.
- **Strict Non-Clobber & Preservation Rules:**
  - Never modifies, truncates, or deletes:
    - `~/.config/fish/fish_variables`, `~/.config/fish/user.fish`
    - `~/.gitconfig.local`
    - Built-in `~/.config/superfile/theme/*` (outside `aikya-active.toml` / `tmux-{dark,light}.toml`)
    - `~/.local/share/nvim/`, `~/.local/state/nvim/` (except `base46-theme` via `theme-switch`)
    - Existing `$NOTES_DIR` or `~/Notes` contents
    - Legacy `~/.local/state/ude-{core,dashboard,nvim,secondary}`
    - Excluded tool configs/binaries on disk (`~/.config/nushell/`, `~/.local/bin/nu`, `~/.config/lazygit/`, `/usr/bin/lazygit`, `/usr/bin/rex`, `~/.local/bin/tuios`)
- **`--rollback <backup_id>`:**
  - Verifies `manifest.json` integrity and checks the **post-install fingerprint guard**: if any installed file's current SHA-256 differs from `installed.sha256` (indicating user edits after `sync --apply`), `--rollback` refuses (`exit 1`) without clobbering user modifications.
  - Restores preimage bytes and modes (or removes newly created files and empty `created_dirs` in reverse depth order).
- **Exit Codes:**
  - `0`: `--dry-run` (with or without drift reported cleanly) or `--apply` / `--rollback` succeeded.
  - `1`: symlink violation, unsafe `HOME`, missing/corrupt backup manifest, post-install fingerprint mismatch, lock failure, or I/O error.
  - `2`: invalid CLI flags or arguments.

---

## 5. Graceful Degradation, Security, Untrusted Repo & RHEL 9/10 SSH Contracts

### 5.1 Graceful Fallback When Optional Tools Are Absent

- All shell startup files, Tmux scripts, `television/cable/*.toml` channels, layouts, and `healthcheck` MUST guard optional binaries (`command -v` / `command -q`) before use.
- **Explicit Phase 0 target (`oc`):** OpenShift CLI (`oc`) is unavailable in standard Fedora/mise repositories; `k8s` channels, `infra` layout, and `healthcheck` must treat `oc` as optional and fall back cleanly to `kubectl` or informative non-crashing notices.
- Minimal-`PATH` environments (missing `tv`, `glow`, `tldr`, `bat`, `kubectl`, `zig`, `delta`, `difft`, etc.) must still start Fish, Tmux, and Neovim cleanly (`exit 0`) with zero broken aliases or uncaught errors.

### 5.2 Untrusted Repository Safety

- Navigating into, picking, or opening an **Untrusted Repository** (`cd`, `sessionizer`, `workspace`, `tv`, `palette`, Neovim buffer/project open) MUST NEVER auto-execute:
  - `.envrc` (strictly requires explicit user `direnv allow`)
  - `.venv/bin/activate*` (never auto-sourced on directory entry)
  - `Justfile` recipes or `Makefile` targets
  - `.nvim-tasks.json` tasks (only executed on explicit `:Task <name>` / user selection in `:Tasks`, never on `BufEnter`/`DirChanged`/project open)
  - `.git/hooks/*` (never invoked automatically by AIKYA discovery or Git inspection pickers)
- `tmux/scripts/workspace` layouts open shells/empty panes without auto-running build, test, or deploy commands.

### 5.3 Non-Destructive Git & Read-Only Infra Defaults

- **Git (`Prefix g`, `Ctrl-g`, `tv` git channels, Neovim native Git pickers):**
  - Default views and pickers are strictly read-only (`git status`, `git diff`, `git log`, `git branch`, `git stash list`, `git worktree list`).
  - Destructive operations (`push --force`, `reset --hard`, checkout/discard changes, branch delete, stash drop) MUST NEVER be bound to single-key auto-actions; any destructive action requires explicit confirmation.
  - `git/gitconfig` configures safe defaults (`init.defaultBranch = main`, `rerere.enabled = true`, `delta` pager, `difft` via `git dft`/`difftool`, `[include] path = ~/.gitconfig.local`) with zero auto-commit, auto-push, or history rewrite.
- **Infra (`kubectl`/`oc`, `podman`, `terraform`/`tofu`, `k9s`, `lazyjournal`, `ssh`):**
  - Default actions are read-only inspection (`ps`, `logs`, `get`, `describe`, `journalctl`, `plan`/`show`).
  - Every infra layout/picker visibly renders the active cluster/namespace/context/host before any mutating command is offered.

### 5.4 RHEL 9/10 (`tmux 3.2a+`) Portability & SSH Isolation

- **Kitty SSH Bypass (`kitty/kitty-shell`):** Detects `SSH_CONNECTION`, `SSH_CLIENT`, or `SSH_TTY` (as well as explicit command arguments, non-TTY stdio, or nested `$TMUX`) and bypasses local Tmux auto-attach straight to the shell.
- **Tmux `3.2a+` Standalone Compatibility (`tmux/tmux.conf`, `tmux/conf/*`, `tmux/themes/*`):**
  - Never assumes `/usr/bin/fish`, `nvim`, `fd`, `fzf`, `bat`, `tv`, or Rust binaries exist on remote hosts; uses `if-shell` / `command -v` guards and falls back from `/usr/bin/fish` to `$SHELL` / `/bin/bash` / `/bin/sh` when Fish is absent.
  - Guards `tmux 3.3+` and `3.4+` options (`allow-passthrough`, `popup-border-lines`, `menu-border-lines`, `menu-style`, `menu-selected-style`, `menu-border-style`, `copy-mode-match-style`, `copy-mode-current-match-style`) using `if-shell -F '#{>=:#{version},3.3}'` / `'#{>=:#{version},3.4}'` so `tmux -f tmux.conf` loads with `exit 0` on RHEL 9 (`3.2a`) and RHEL 10 (`3.3+`/`3.4+`).
- **Remote SSH Execution (`tmux/ssh-window`, `palette ssh`, `tv` `ssh-hosts`):**
  - Never injects local `~/.config/` files or assumes Fish/Neovim on remote hosts.
  - Validates SSH hostnames/targets strictly: rejects empty strings, whitespace, shell metacharacters/globs (`*`, `?`, `[`, `]`), and hostnames starting with `-` or `+` (option injection), and always terminates SSH flags with `ssh -- "$target"`.
