# Remote development & SSH

## Opening connections

`prefix` → use the existing `ssh-window` helper, or simply run `ssh` in any
pane. `scripts/ssh-window` (already present) prompts for a destination and
`exec`s `ssh -- "$destination"`, so OpenSSH resolves aliases, ports, users and
jump hosts from `~/.ssh/config` as usual. It rejects leading `-` and
whitespace to avoid option injection.

```bash
# ~/.ssh/config handles bastions/jump hosts; nothing is stored in tmux.
Host bastion
  HostName bastion.example.net
  User admin
Host prod-app
  HostName 10.0.0.20
  ProxyJump bastion
  # ForwardAgent is NOT enabled by us; opt in per-host only if you need it.
```

## Nested tmux (local → remote)

- The remote session uses its **own** tmux server. The local prefix does not
  reach it until forwarded.
- To send the local prefix through: `prefix C-Space` (we bind `send-prefix`).
- To send the secondary prefix: `prefix C-b`.
- Recommended: run tmux on the remote host too, attach, and use `C-Space` for
  the outer and the remote's own prefix for the inner. Keep prefixes distinct
  or use the pass-through above.

## Terminal capabilities across SSH

- Local `TERM` is `xterm-256color`, `COLORTERM=truecolor`, outer terminal
  cosmic-term. tmux internal `TERM` is `tmux-256color`.
- On hosts with limited terminfo, `tmux-256color` may be missing. Options:
  1. Copy the entry: `infocmp -x tmux-256color | ssh host 'tic -x -'`
  2. Or set `set -g default-terminal "screen-256color"` **per remote host**
     (do not change the global config).
- True color and undercurl are negotiated via `terminal-overrides`; older
  remote tmux that lacks RGB falls back to 256 colors gracefully.

## Clipboard over SSH

- Copying **inside remote tmux** → `tmux-yank` uses OSC52 if the remote has no
  display; the escape travels back through SSH to cosmic-term. No X/Wayland
  provider is required on the remote.
- `set-clipboard on` + the `Ms` override enable this path.
- If the outer terminal disables OSC52, copy falls back to tmux paste buffers
  (`prefix ]`). No secrets are written to disk.

## Identifying local vs remote

- The statusline right side shows `#H` (hostname). Inside a remote tmux it is
  the remote host; locally it is your machine. This is the authoritative
  indicator — tmux cannot inspect a process *inside* an SSH pane from the
  local server.
- The left side shows the session name and current pane directory.
- We intentionally do **not** parse `ssh` arguments or infer production vs
  non-production from names. A name containing "prod" is not a safety signal.

## Safety

- No passwords, keys, or tokens are stored in the tmux config.
- Host-key verification is untouched (OpenSSH defaults).
- Agent forwarding is never enabled automatically; opt in per host.
- Workspace `infra` layouts open shells only; they never run `ssh`, `kubectl`,
  `terraform`, or any mutation command on your behalf.
- Nested prefix forwarding is explicit (`prefix C-Space`), never automatic.

## Reconnection

- Local tmux keeps the SSH pane's process alive if the network blips only when
  the SSH client itself survives; use `ServerAliveInterval` in `~/.ssh/config`
  for robustness, and `mosh` where appropriate.
- For long-lived remote work, run tmux **on the remote host**; then a dropped
  connection only detaches the remote client and the remote session persists.
  Reattach with `ssh host -t tmux attach`.