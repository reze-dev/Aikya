# ADR 0004: Worktree Differentiation and RHEL 9/10 SSH Isolation

Multiple Git worktrees of the same repository receive independent **Session Identity**, **Worktree Identity**, and **Managed Editor** sockets, while remote SSH sessions remain strictly isolated from local wrappers and compatible with minimal RHEL 9/10 (`tmux 3.2a+`) hosts.

## Considered Options

- **Repo-name session keying (`basename(git_common_dir)`):** rejected because opening two worktrees of the same repo would collide into a single Tmux session and route edits into the wrong checkout's Neovim instance.
- **Unconditional local Tmux/Fish assumption over SSH:** rejected because `kitty-shell` auto-attaching locally or `tmux.conf` using `3.3+`/`3.4+` options unconditionally breaks on RHEL 9 (`tmux 3.2a`) and hosts lacking `fish`, `nvim`, `tv`, or Rust tools.
- **Canonical-path worktree isolation + SSH boundary guards (chosen):** `sessionizer` hashes `realpath -e` for **Session Identity**, tags linked worktrees with event-driven `@aikya_repo`, `@aikya_worktree`, and `@git_branch` metadata, and refuses hash collisions against differing canonical paths; `kitty-shell` bypasses local Tmux auto-attach on `SSH_CONNECTION`/`SSH_CLIENT`/`SSH_TTY`; `tmux/conf/*` guards `tmux 3.3+`/`3.4+` options with `#{>=:#{version},...}` and falls back when `/usr/bin/fish` is absent; and `ssh-window`/`ssh_hosts` validate hostnames against leading `-`/`+` before calling `ssh --`.

## Consequences

- Concurrent work on separate branches of one repo stays isolated end-to-end across Tmux panes, statusline labels, and `nvim-managed-*` RPC sockets.
- Remote hosts never receive injected local Fish/Neovim configs, and `tmux` loads cleanly across both Fedora (`3.8`) and RHEL 9/10 (`3.2a+`).
