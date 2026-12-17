# Keybindings

Prefix: **`C-Space`** (secondary: `C-b`). `prefix` = press then release, then key.
Directional nav: **`C-h/j/k/l`** (root, works in Neovim splits and tmux panes).

## Sessions
| Key | Action |
|-----|--------|
| `prefix f` | Project sessionizer (create or reuse) |
| `prefix S` | Switch session (fzf) |
| `prefix s` | Choose tree (sessions/windows/panes) |
| `prefix R` | Rename session |
| `prefix X` | Kill session (confirm) |
| `prefix $` | Rename session (tmux default) |

## Windows
| Key | Action |
|-----|--------|
| `prefix c` | New window (current dir) |
| `prefix C` | New named shell window (`shell`, current dir) |
| `prefix n` / `prefix p` | Next / previous window |
| `prefix ,` | Rename window |
| `prefix &` | Kill window (no prompt) |
| `prefix <` / `prefix >` | Swap window left / right |
| `prefix 1..9` | Select window by index |
| `S-Left` / `S-Right` | Previous / next window (root) |
| `M-H` / `M-L` | Previous / next window (root) |
| `prefix w` | Workspace layout menu |

## Panes
| Key | Action |
|-----|--------|
| `prefix %` | Split vertical (side by side) |
| `prefix "` | Split horizontal (top/bottom) |
| `prefix h/j/k/l` | Select pane left/down/up/right |
| `C-h/j/k/l` | Smart nav (Neovim splits ↔ tmux panes) |
| `prefix C-l` | Send Ctrl-l (clear) to active pane (`vim-tmux-navigator`) |
| `M-Left/Right/Up/Down` | Resize pane (root, repeatable) |
| `prefix z` | Toggle zoom |
| `prefix x` | Kill pane (no prompt) |
| `prefix b` | Break pane to window |
| `prefix J` | Join pane to target window |
| `prefix {` / `prefix }` | Swap pane up / down |
| `prefix o` | Rotate panes |
| `prefix L` | Next layout |
| `prefix Space` | Even-horizontal layout |
| `prefix P` | Toggle synchronize-panes (⚠ warning) |
| `prefix q` | Show pane numbers |

## Copy mode (vi)
| Key | Action |
|-----|--------|
| `prefix [` | Enter copy mode |
| `v` | Begin selection |
| `C-v` | Rectangle toggle |
| `y` / `Enter` | Copy selection and exit |
| `Y` | Copy line |
| `/` `?` `n` `N` | Search forward/back, next/prev |
| `prefix ]` | Paste buffer |
| `prefix =` | Choose buffer |
| `prefix y` | Copy selection to system clipboard (tmux-yank) |
| `prefix Y` | Copy pane working directory to clipboard (tmux-yank) |

## Git / tasks / discovery
| Key | Action |
|-----|--------|
| `prefix g` | Native Git workbench (`git-workbench` popup, read-only default) |
| `prefix G` | Refresh cached git branch & worktree metadata |
| `prefix T` | Television discovery (`tv-popup`) |
| `prefix N` | Notes & Obsidian picker (`notes-picker`) |
| `prefix .` | Shared FZF command palette (`palette`) |
| `prefix E` | Create/focus designated managed Neovim (`editor`) |
| `prefix e` | Superfile (`spf-route` popup with scoped `spf-editor`) |
| `prefix m` | btop (popup) |
| `prefix t` | Scratch shell (popup) |

## Apps / UI
| Key | Action |
|-----|--------|
| `prefix a` | App launcher (searchable) |
| `prefix D` | Dashboard |
| `prefix v` | Visual playground |
| `prefix u` | Theme menu (dark/light) |
| `prefix ?` | Keybinding reference |
| `prefix r` | Reload config |
| `prefix I` | Install plugins (TPM popup) |
| `prefix U` | Update plugins (TPM popup) |

## Nested / remote
| Key | Action |
|-----|--------|
| `prefix C-Space` | Send prefix to nested tmux |
| `prefix C-b` | Send secondary prefix (`send-prefix` default) |
| `prefix O` | Open isolated SSH connection window (`ssh-window`) |

## Notes
- `prefix+p` is **previous-window** (not paste); paste is native `prefix+]`.
- `prefix+b` is **break-pane** (not buffer); buffers are `prefix+=`.
- Prefix + arrow/mouse behaviour follows tmux defaults unless listed.
- Run `prefix ?` for a live, searchable dump from `tmux list-keys`.