# Keybindings Reference

> Generated from `registry/keybinds.toml` by `scripts/keybinds-check --generate`.

- **Tmux Prefix:** `C-Space` (secondary: `C-b`)
- **Neovim Leader:** `Space`
- **Kitty Mod:** `ctrl+shift`

## Kitty

| Scope / Mode | Key | Action | Source |
|---|---|---|---|
| `global` | `kitty_mod+c` | Copy selection to desktop clipboard | `kitty/kitty.conf` |
| `global` | `kitty_mod+v` | Paste from desktop clipboard | `kitty/kitty.conf` |
| `global` | `kitty_mod+f10` | Launch standalone interactive Fish OS window (TMUX unset) | `kitty/kitty.conf` |
| `global` | `kitty_mod+f12` | Launch project picker tab (dev --pick) | `kitty/kitty.conf` |

## Tmux

| Scope / Mode | Key | Action | Source |
|---|---|---|---|
| `root` | `C-Space` | Tmux primary prefix | `tmux/conf/core.conf` |
| `root` | `C-b` | Tmux secondary prefix (prefix2) for nested/remote sessions | `tmux/conf/core.conf` |
| `root` | `C-h` | Navigate left across Neovim splits / tv / fzf / Tmux panes (vim-tmux-navigator) | `tmux/conf/plugins.conf` |
| `root` | `C-j` | Navigate down across Neovim splits / tv / fzf / Tmux panes (vim-tmux-navigator) | `tmux/conf/plugins.conf` |
| `root` | `C-k` | Navigate up across Neovim splits / tv / fzf / Tmux panes (vim-tmux-navigator) | `tmux/conf/plugins.conf` |
| `root` | `C-l` | Navigate right across Neovim splits / tv / fzf / Tmux panes (vim-tmux-navigator) | `tmux/conf/plugins.conf` |
| `root` | `M-Left` | Resize pane left by 5 cells | `tmux/conf/navigation.conf` |
| `root` | `M-Right` | Resize pane right by 5 cells | `tmux/conf/navigation.conf` |
| `root` | `M-Up` | Resize pane up by 5 cells | `tmux/conf/navigation.conf` |
| `root` | `M-Down` | Resize pane down by 5 cells | `tmux/conf/navigation.conf` |
| `root` | `S-Left` | Previous Tmux window | `tmux/conf/navigation.conf` |
| `root` | `S-Right` | Next Tmux window | `tmux/conf/navigation.conf` |
| `root` | `M-H` | Previous Tmux window | `tmux/conf/navigation.conf` |
| `root` | `M-L` | Next Tmux window | `tmux/conf/navigation.conf` |
| `prefix` | `Prefix C-Space` | Forward literal Ctrl-Space to active pane | `tmux/conf/core.conf` |
| `prefix` | `Prefix C-l` | Send Ctrl-l (clear) to active pane (vim-tmux-navigator runtime binding) | `tmux/conf/plugins.conf` |
| `prefix` | `Prefix "` | Split pane vertically (keep cwd) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix %` | Split pane horizontally (keep cwd) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix c` | New window (keep cwd) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix C` | New named shell window (keep cwd) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix f` | Project picker popup (sessionizer) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix S` | Session picker popup (sessionizer --sessions) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix s` | Native Tmux session tree (choose-tree -Zs) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix E` | Create or focus session managed Neovim (editor --create --focus) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix .` | Shared Fzf command palette popup (palette) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix T` | Television contextual discovery popup (tv-popup; replaces tmux select-pane -T) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix N` | Notes & Obsidian vault picker popup (notes-picker) | `tmux/conf/keymaps-notes.conf` |
| `prefix` | `Prefix g` | Native Git workbench display-popup (reclaimed from LazyGit) | `tmux/conf/keymaps-git.conf` |
| `prefix` | `Prefix e` | Superfile popup with scoped spf-editor routing (spf-route) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix h` | Select pane left | `tmux/conf/navigation.conf` |
| `prefix` | `Prefix j` | Select pane down | `tmux/conf/navigation.conf` |
| `prefix` | `Prefix k` | Select pane up | `tmux/conf/navigation.conf` |
| `prefix` | `Prefix l` | Select pane right | `tmux/conf/navigation.conf` |
| `prefix` | `Prefix n` | Next window | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix p` | Previous window | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix ,` | Rename current window | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix <` | Swap window left | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix >` | Swap window right | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix &` | Kill current window (with confirmation) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix x` | Kill current pane (with confirmation) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix z` | Toggle pane zoom | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix b` | Break pane into new window | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix J` | Join pane to target window | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix {` | Swap pane up | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix }` | Swap pane down | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix o` | Rotate panes | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix L` | Cycle next pane layout | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix Space` | Select even-horizontal pane layout | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix m` | System monitor popup (btop) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix O` | Open isolated SSH connection window (ssh-window) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix r` | Reload tmux configuration | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix R` | Rename current session | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix u` | Theme menu invoking theme-switch dark\|light | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix P` | Toggle synchronize-panes | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix a` | App launcher popup | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix A` | AIKYA workstation hub menu (dashboard, projects, issues, lifecycle, tasks, milestones, editor, git, doctor) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix D` | Workstation dashboard popup | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix t` | Scratch shell popup | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix v` | Visual playground popup | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix V` | View pane scrollback in Neovim popup | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix w` | Workspace layout menu | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix ?` | Keybinding reference popup | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix X` | Kill current session (with confirmation) | `tmux/conf/keymaps.conf` |
| `prefix` | `Prefix G` | Refresh cached git branch and worktree metadata | `tmux/conf/hooks.conf` |
| `prefix` | `Prefix I` | Install Tmux plugins (TPM) | `tmux/conf/plugins.conf` |
| `prefix` | `Prefix U` | Update Tmux plugins (TPM) | `tmux/conf/plugins.conf` |
| `prefix` | `Prefix y` | Copy line/selection to system clipboard (tmux-yank) | `tmux/conf/plugins.conf` |
| `prefix` | `Prefix Y` | Copy pane working directory to clipboard (tmux-yank) | `tmux/conf/plugins.conf` |
| `prefix` | `Prefix C-s` | Save Tmux sessions (tmux-resurrect) | `tmux/conf/plugins.conf` |
| `prefix` | `Prefix C-r` | Restore Tmux sessions (tmux-resurrect) | `tmux/conf/plugins.conf` |
| `prefix` | `Prefix [` | Enter copy-mode (vi) | `tmux/conf/clipboard.conf` |
| `prefix` | `Prefix ]` | Paste top Tmux buffer | `tmux/conf/clipboard.conf` |
| `copy-mode-vi` | `v` | Begin selection | `tmux/conf/clipboard.conf` |
| `copy-mode-vi` | `C-v` | Toggle rectangular selection | `tmux/conf/clipboard.conf` |
| `copy-mode-vi` | `y` | Copy selection and exit copy-mode | `tmux/conf/clipboard.conf` |
| `copy-mode-vi` | `Y` | Copy current line | `tmux/conf/clipboard.conf` |
| `copy-mode-vi` | `Enter` | Copy selection and exit copy-mode | `tmux/conf/clipboard.conf` |
| `copy-mode-vi` | `Esc` | Cancel copy-mode | `tmux/conf/clipboard.conf` |

## Fish

| Scope / Mode | Key | Action | Source |
|---|---|---|---|
| `default` | `C-o` | Launch Superfile with spf-cd directory sync | `fish/config.fish` |
| `insert` | `C-o` | Launch Superfile with spf-cd directory sync | `fish/config.fish` |
| `default` | `C-g` | Open native Git status/diff picker (reclaimed from LazyGit) | `fish/conf.d/aikya-git.fish` |
| `insert` | `C-g` | Open native Git status/diff picker (reclaimed from LazyGit) | `fish/conf.d/aikya-git.fish` |
| `default` | `C-x C-e` | Edit current command buffer in $EDITOR | `fish/config.fish` |
| `insert` | `C-x C-e` | Edit current command buffer in $EDITOR | `fish/config.fish` |
| `default` | `C-l` | Clear terminal screen | `fish/config.fish` |
| `insert` | `C-l` | Clear terminal screen | `fish/config.fish` |
| `insert` | `C-b` | Move cursor backward one character (Fish Emacs preset) | `fish/config.fish` |

## Fzf

| Scope / Mode | Key | Action | Source |
|---|---|---|---|
| `fish` | `M-c` | Fuzzy directory jump (fzf-cd-widget; Ctrl-R/Ctrl-T yielded to tv) | `fish/config.fish` |
| `fish` | `S-Tab` | Fuzzy completion trigger (fzf_complete) | `fish/config.fish` |
| `tui` | `C-j` | Move selection down | `fzf` |
| `tui` | `C-k` | Move selection up | `fzf` |
| `tui` | `Enter` | Confirm selection | `fzf` |
| `tui` | `Esc` | Cancel selection | `fzf` |

## Television (`tv`)

| Scope / Mode | Key | Action | Source |
|---|---|---|---|
| `fish` | `C-r` | Television shell history picker (tv_shell_history) | `television/config.toml` |
| `fish` | `C-t` | Television smart command autocomplete (tv_smart_autocomplete) | `television/config.toml` |
| `tui` | `Esc` | Quit Television | `television/config.toml` |
| `tui` | `C-c` | Quit Television | `television/config.toml` |
| `tui` | `Down` | Select next entry | `television/config.toml` |
| `tui` | `C-n` | Select next entry | `television/config.toml` |
| `tui` | `C-j` | Select next entry (passed through via @vim_navigator_pattern) | `television/config.toml` |
| `tui` | `Up` | Select previous entry | `television/config.toml` |
| `tui` | `C-p` | Select previous entry | `television/config.toml` |
| `tui` | `C-k` | Select previous entry (passed through via @vim_navigator_pattern) | `television/config.toml` |
| `tui` | `C-Up` | Select previous query history | `television/config.toml` |
| `tui` | `C-Down` | Select next query history | `television/config.toml` |
| `tui` | `Tab` | Toggle selection down | `television/config.toml` |
| `tui` | `S-Tab` | Toggle selection up | `television/config.toml` |
| `tui` | `Enter` | Confirm selection | `television/config.toml` |
| `tui` | `PageDown` | Scroll preview half-page down | `television/config.toml` |
| `tui` | `PageUp` | Scroll preview half-page up | `television/config.toml` |
| `tui` | `C-f` | Cycle preview panels | `television/config.toml` |
| `tui` | `C-y` | Copy entry to clipboard | `television/config.toml` |
| `tui` | `C-r` | Reload channel source | `television/config.toml` |
| `tui` | `C-s` | Cycle channel sources | `television/config.toml` |
| `tui` | `C-t` | Toggle remote-control channel switcher | `television/config.toml` |
| `tui` | `C-x` | Toggle channel action picker | `television/config.toml` |
| `tui` | `C-o` | Toggle preview panel | `television/config.toml` |
| `tui` | `C-h` | Toggle help panel (passed through via @vim_navigator_pattern) | `television/config.toml` |
| `tui` | `F12` | Toggle status bar | `television/config.toml` |
| `tui` | `C-l` | Toggle UI layout (passed through via @vim_navigator_pattern) | `television/config.toml` |

## Neovim

| Scope / Mode | Key | Action | Source |
|---|---|---|---|
| `n` | `C-h` | Navigate left across Neovim splits and Tmux panes | `nvim/lua/plugins/navigation.lua` |
| `n` | `C-j` | Navigate down across Neovim splits and Tmux panes | `nvim/lua/plugins/navigation.lua` |
| `n` | `C-k` | Navigate up across Neovim splits and Tmux panes | `nvim/lua/plugins/navigation.lua` |
| `n` | `C-l` | Navigate right across Neovim splits and Tmux panes | `nvim/lua/plugins/navigation.lua` |
| `n` | `<C-Up>` | Increase window height | `nvim/lua/core/keymaps.lua` |
| `n` | `<C-Down>` | Decrease window height | `nvim/lua/core/keymaps.lua` |
| `n` | `<C-Left>` | Decrease window width | `nvim/lua/core/keymaps.lua` |
| `n` | `<C-Right>` | Increase window width | `nvim/lua/core/keymaps.lua` |
| `n` | `<C-e>` | Toggle Harpoon quick menu | `nvim/lua/plugins/navigation.lua` |
| `n` | `<C-space>` | Start/expand Treesitter incremental selection | `nvim/lua/plugins/treesitter.lua` |
| `x` | `<C-space>` | Expand Treesitter incremental selection | `nvim/lua/plugins/treesitter.lua` |
| `i` | `<C-space>` | Trigger blink.cmp completion / toggle docs | `nvim/lua/plugins/completion.lua` |
| `i` | `<C-b>` | Scroll blink.cmp documentation backward | `nvim/lua/plugins/completion.lua` |
| `i` | `<C-f>` | Scroll blink.cmp documentation forward | `nvim/lua/plugins/completion.lua` |
| `i` | `<C-y>` | Accept completion item | `nvim/lua/plugins/completion.lua` |
| `n` | `<C-/>` | Toggle floating project terminal (Snacks) | `nvim/lua/plugins/navigation.lua` |
| `t` | `<Esc><Esc>` | Exit terminal mode to Normal mode | `nvim/lua/core/keymaps.lua` |
| `n` | `-` | Open Oil parent directory | `nvim/lua/plugins/navigation.lua` |
| `n` | `<S-h>` | Previous buffer | `nvim/lua/core/keymaps.lua` |
| `n` | `<S-l>` | Next buffer | `nvim/lua/core/keymaps.lua` |
| `n` | `<leader><leader>` | Resume last Snacks picker | `nvim/lua/plugins/navigation.lua` |
| `n` | `<leader>ff` | Find project files (Snacks) | `nvim/lua/plugins/navigation.lua` |
| `n` | `<leader>fg` | Live grep in project (Snacks) | `nvim/lua/plugins/navigation.lua` |
| `n` | `<leader>fG` | Find tracked Git files (Snacks) | `nvim/lua/plugins/navigation.lua` |
| `n` | `<leader>fb` | Find buffers (Snacks) | `nvim/lua/plugins/navigation.lua` |
| `n` | `<leader>fr` | Recent files (Snacks) | `nvim/lua/plugins/navigation.lua` |
| `n` | `<leader>fp` | Switch project (Snacks) | `nvim/lua/plugins/navigation.lua` |
| `n` | `<leader>e` | Open Oil file explorer | `nvim/lua/plugins/navigation.lua` |
| `n` | `<leader>E` | Open floating Oil file explorer | `nvim/lua/plugins/navigation.lua` |
| `n` | `<leader>a` | Add current file to Harpoon | `nvim/lua/plugins/navigation.lua` |
| `n` | `<leader>hf` | Find Harpoon marked files | `nvim/lua/plugins/navigation.lua` |
| `n` | `<leader>gc` | Git commits picker (Snacks; replaces LazyGit) | `nvim/lua/plugins/navigation.lua` |
| `n` | `<leader>gH` | Git file history picker (Snacks) | `nvim/lua/plugins/navigation.lua` |
| `n` | `<leader>gt` | Git status picker (Snacks) | `nvim/lua/plugins/navigation.lua` |
| `n` | `<leader>gs` | Stage Git hunk (gitsigns) | `nvim/lua/plugins/git.lua` |
| `n` | `<leader>gr` | Reset Git hunk (gitsigns) | `nvim/lua/plugins/git.lua` |
| `n` | `<leader>gp` | Preview Git hunk (gitsigns) | `nvim/lua/plugins/git.lua` |
| `n` | `<leader>gb` | Blame current line (gitsigns) | `nvim/lua/plugins/git.lua` |
| `n` | `<leader>gd` | Diff current file (gitsigns) | `nvim/lua/plugins/git.lua` |
| `n` | `<leader>cb` | Build project (:Build) | `nvim/lua/core/keymaps.lua` |
| `n` | `<leader>cR` | Run project (:Run) | `nvim/lua/core/keymaps.lua` |
| `n` | `<leader>ck` | Pick project task (:Tasks) | `nvim/lua/core/keymaps.lua` |
| `n` | `<leader>ut` | Choose Base46 theme (:NvChadTheme) | `nvim/lua/core/theme.lua` |
| `n` | `<leader>uu` | Toggle built-in Undotree | `nvim/lua/core/keymaps.lua` |
| `n` | `<leader>w` | Save buffer | `nvim/lua/core/keymaps.lua` |
| `n` | `<leader>qq` | Quit window | `nvim/lua/core/keymaps.lua` |
| `n` | `<leader>Q` | Quit all (confirm) | `nvim/lua/core/keymaps.lua` |

## Superfile (`spf`)

| Scope / Mode | Key | Action | Source |
|---|---|---|---|
| `global` | `enter` | Confirm / enter directory | `superfile/hotkeys.toml` |
| `global` | `Q` | Quit and emit lastdir (cd_on_quit) | `superfile/hotkeys.toml` |
| `global` | `q` | Quit Superfile | `superfile/hotkeys.toml` |
| `global` | `esc` | Quit Superfile | `superfile/hotkeys.toml` |
| `global` | `j` | Move down | `superfile/hotkeys.toml` |
| `global` | `k` | Move up | `superfile/hotkeys.toml` |
| `global` | `l` | Confirm / enter directory | `superfile/hotkeys.toml` |
| `global` | `tab` | Next file panel | `superfile/hotkeys.toml` |
| `global` | `L` | Next file panel | `superfile/hotkeys.toml` |
| `global` | `shift+left` | Previous file panel | `superfile/hotkeys.toml` |
| `global` | `H` | Previous file panel | `superfile/hotkeys.toml` |
| `global` | `e` | Open file in scoped spf-editor (routes to managed Neovim) | `superfile/hotkeys.toml` |
| `global` | `E` | Open directory via spf-editor (current workspace / new workspace / cancel) | `superfile/hotkeys.toml` |
| `global` | `.` | Toggle hidden dotfiles | `superfile/hotkeys.toml` |
| `global` | `?` | Open Superfile help menu | `superfile/hotkeys.toml` |
| `normal` | `h` | Go to parent directory | `superfile/hotkeys.toml` |
| `normal` | `/` | Open search bar | `superfile/hotkeys.toml` |
| `selection` | `shift+down` | Select item downward | `superfile/hotkeys.toml` |
| `selection` | `shift+up` | Select item upward | `superfile/hotkeys.toml` |
| `selection` | `A` | Select all items | `superfile/hotkeys.toml` |
| `typing` | `enter` | Confirm typing input | `superfile/hotkeys.toml` |
| `typing` | `ctrl+c` | Cancel typing input | `superfile/hotkeys.toml` |
| `typing` | `esc` | Cancel typing input | `superfile/hotkeys.toml` |

## Cross-Layer Routing & Workarounds

| Layer / Scope | Key | Policy | Details |
|---|---|---|---|
| `tmux:root` | `C-Space` | `tmux_intercepted` | Press C-Space twice (send-prefix) to forward Ctrl-Space to Neovim |
| `tmux:root` | `C-b` | `tmux_intercepted` | Primary prefix is C-Space; C-b kept for nested/remote muscle memory |
| `tmux:root` | `C-h` | `pass_through` | Passes through to: nvim, vim, view, tv, fzf, ssh |
| `tmux:root` | `C-j` | `pass_through` | Passes through to: nvim, vim, view, tv, fzf, ssh |
| `tmux:root` | `C-k` | `pass_through` | Passes through to: nvim, vim, view, tv, fzf, ssh |
| `tmux:root` | `C-l` | `pass_through` | Use Prefix C-l to clear Fish shell inside Tmux |
| `tmux:root` | `S-Left` | `tmux_intercepted` | Use H inside Superfile when running inside Tmux |
| `fish:default` | `C-l` | `tmux_intercepted` | Inside Tmux, use Prefix C-l (clear); bare C-l navigates panes |
| `fish:insert` | `C-l` | `tmux_intercepted` | Inside Tmux, use Prefix C-l (clear); bare C-l navigates panes |
| `fish:insert` | `C-b` | `tmux_intercepted` | C-b is Tmux prefix2; use Left arrow or double-press inside Tmux |
| `neovim:n` | `<C-space>` | `tmux_intercepted` | Press C-Space twice inside Tmux to send Ctrl-Space to Neovim |
| `neovim:x` | `<C-space>` | `tmux_intercepted` | Press C-Space twice inside Tmux to send Ctrl-Space to Neovim |
| `neovim:i` | `<C-space>` | `tmux_intercepted` | Press C-Space twice inside Tmux to send Ctrl-Space to Neovim |
| `neovim:i` | `<C-b>` | `tmux_intercepted` | C-b is Tmux prefix2; press twice or use C-f |
| `superfile:global` | `shift+left` | `tmux_intercepted` | Inside Tmux panes, use H to switch to the previous panel |
