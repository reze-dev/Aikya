# Security & RHEL 9/10 Portability Assessment

## 1. Deployment & Filesystem Safety (`bin/sync`)

- **No symlinks:** All `bin/sync` source reads, destination parent directory walks, and target writes enforce `O_NOFOLLOW` and `os.lstat` checks. Symlinked sources, parent directories, or destination targets fail closed (`exit 1`).
- **Root containment:** Refuses `HOME=/`, `/tmp`, `/var/tmp`, or a `$HOME` inside the AIKYA repository.
- **Private backup & lock state:** `~/.local/state/aikya/` and `~/.local/state/aikya/backups/<id>/` are enforced `0700`; concurrent runs are serialized with `flock` (`sync.lock`).
- **Atomic writes & fingerprint guard:** Files are staged via `mkstemp` + `fsync` + `chmod` + `os.replace`. `--rollback` refuses (`exit 1`) if a file's SHA-256 changed after installation so manual user edits are never clobbered.

## 2. Routing, Shell-Injection & Socket Security

- **Kitty & remote control:** `kitty/kitty.conf` enforces `allow_remote_control no`. Theme reloads use `pkill -USR1 -u "$(id -u)" -x kitty` rather than exposing a Kitty control socket.
- **Managed Neovim sockets:** Sockets live under `0700` `$XDG_RUNTIME_DIR/ak/ed/<key8>/nvim-managed-<id8>.sock` (falling back to `0700` `${TMPDIR:-/tmp}/ak-$(id -u)/ak` when `${#XDG_RUNTIME_DIR} > 55` to stay within Linux's 107-byte `sun_path` limit). Reuse requires all 6 `metadata_valid` checks, including `probe-pid` (`editor-pid.lua`) PID lineage verification via `/proc/*/status`.
- **Verbatim filenames:** `editor-rpc.lua` forwards paths as MessagePack string arguments to `nvim_exec_lua`, never interpolating filenames into shell strings or Ex commands. NUL-framed `realpath -mz` preserves spaces, Unicode, leading `-`, quotes, and trailing newlines.
- **Superfile `spf-cd`:** Never `source`s Superfile's `lastdir` file. Rejects symlinks and files `> 8192` bytes, parses with Python `shlex.split`, and accepts only `["cd", abs_dir]` where `os.path.isdir(abs_dir)` holds.
- **SSH host safety:** `tmux/ssh-window`, `palette ssh`, and `television/cable/ssh-hosts.toml` reject empty strings, globs (`*`, `?`, `[`, `]`), whitespace, and option-injection prefixes (`-`, `+`), and pass targets after `ssh --`.

## 3. Untrusted Repository & Destructive-Action Guards

- **Untrusted repositories:** `cd`, `sessionizer`, `workspace`, `tv`, `git-workbench`, and Neovim open never auto-execute `.envrc` (requires explicit `direnv allow`), `.venv/bin/activate*`, `Justfile`, `Makefile`, `.nvim-tasks.json`, or `.git/hooks/*`.
- **Read-only Git & DevOps defaults:** `git-workbench` (`Prefix g`), `tv` Git channels, and DevOps channels (`k8s`, `containers`, `systemd`, `journals`, `net-diag`, `api-db`) default to read-only inspection. Destructive Git actions (`discard`, `branch-delete`, `stash-drop`, `reset-hard`) require exact typed confirmation strings.

## 4. RHEL 9/10 (`tmux 3.2a+`) SSH Portability

- **Kitty SSH bypass:** `kitty/kitty-shell` detects `SSH_CONNECTION`, `SSH_CLIENT`, and `SSH_TTY` and drops directly to the login shell without auto-attaching a nested/remote Tmux session.
- **Tmux `3.2a+` compatibility:** `tmux/conf/options.conf` and `tmux/themes/{dark,light}.conf` guard `tmux 3.3+` (`allow-passthrough`, `popup-border-lines`) and `tmux 3.4+` (`menu-border-lines`, `menu-*style`, `copy-mode-*-style`) with `if-shell -F '#{>=:#{version},3.3}'` / `3.4`.
- **Zero local-tool assumptions on remote hosts:** `tmux/tmux.conf` and `tmux/conf/*` guard Fish, Neovim, `fd`, `fzf`, `bat`, and `tv` with `if-shell` / `command -v`, falling back cleanly to `$SHELL` / `/bin/bash` / `/bin/sh` and POSIX `find` when absent.
