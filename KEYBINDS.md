# Keybindings

The current baseline keeps workspace keys in Tmux, code keys in Neovim, and terminal presentation keys in Kitty. A Tmux **Prefix** is `Ctrl-Space` (secondary: `Ctrl-B`), followed by the next key. Neovim **Leader** is plain `Space` in normal mode. They are not the same chord.

## Currently active live controls

| Context | Key | Operation |
|---|---|---|
| Kitty | `Ctrl-Shift-C` / `Ctrl-Shift-V` | Desktop clipboard copy / paste |
| Kitty | `Ctrl-Shift-F12` | Project picker tab (`dev --pick`) |
| Tmux | `Prefix f` / `Prefix S` | Project picker / session picker |
| Tmux | `Prefix s` / `Prefix w` | Native session tree / workspace layouts |
| Tmux | `Prefix c`, `Prefix "`, `Prefix %` | New window, below split, side split; inherit pane directory |
| Tmux + Neovim | `Ctrl-h/j/k/l` | Navigate panes and editor splits with the existing navigator |
| Tmux | `Prefix h/j/k/l` | Move between Tmux panes explicitly |
| Tmux | `Prefix z`, `Prefix d` | Zoom pane, detach without ending the workspace |
| Tmux | `Prefix [`, then `v` and `y` | Enter copy mode, select and copy |
| Tmux | `Prefix ?` | Search the existing key reference |
| Neovim | `Space h f` | Find files marked in Harpoon |
| Neovim | `:Oil` | Editor-local file management |
| Superfile | `e` / `Enter` | Edit the selected file / open with the native default handler |
| Nushell | `Alt-a` | Open abbreviation menu (`Ctrl-Space` default completion retained; Tmux intercepts `Ctrl-Space` inside Tmux) |

Fish remains the default shell.

## Core release controls (now active live via `ude03-kitty.conf` + `keymaps-ude03.conf`)

The following bindings were deployed live under `backup_id=20261207T175216Z-365b19b9` (see [evidence/core-release-live-deploy.txt](evidence/core-release-live-deploy.txt)):

| Context | Key | Operation |
|---|---|---|
| Kitty | `Ctrl-Shift-F10` | Launch standalone interactive Fish OS window (`TMUX` unset) |
| Kitty | `Ctrl-Shift-F12` | Inherited project picker (`dev --pick`, preserved unchanged) |
| Tmux | `Prefix e` | Superfile popup (`spf-route`); native `e` routes selected files into session-local managed Neovim with scoped `EDITOR` |
| Tmux | `Prefix E` | Create or focus the session's designated managed Neovim instance (`editor --create --focus --pane #{pane_id} --dashboard`) |
| Tmux | `Prefix .` | Shared FZF command palette (`palette`: `file`, `project`, `session`, `git`, `process`, `ssh`, `config`, opt-in `notes` via `NOTES_DIR`) |
