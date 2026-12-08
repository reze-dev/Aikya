# Keybindings

`Space` is the leader. Each suffix below follows `Space` unless shown standalone or marked buffer-local. Press `Space` and wait (300 ms) for Which-key, press `Space ?` for buffer-local maps, or search active bindings with `Space f k`.

## Find, explore, Harpoon and buffers

| Keys after Space | Action |
| --- | --- |
| `ff` (`pf`), `fg` (`pg`), `fG` | Find files, live grep, tracked Git files in project |
| `fb`, `fr`, `fp` (`pp`), `fj`, `fm` | Buffers, recent files, switch project, jumps, marks |
| `f/`, `fw`, `fh`, `fc`, `fk` | Buffer lines, word under cursor, help, commands, keymaps |
| `fd`, `fs`, `fS` | Diagnostics, document symbols, workspace symbols |
| `ft`, `fT` | TODO list (Trouble), TODO/FIX/FIXME (quickfix) |
| `Space` | Resume last Snacks picker |
| `e`, `E`, `fe` (`pe`), `fR` | Oil current dir, Oil float, Oil project root, Oil via SSH |
| `a` / `ha`, `hh`, `hr`, `hf` | Add Harpoon mark, toggle menu, remove mark, pick marked file |
| `1`–`5`, `h1`–`h9` | Select Harpoon slot (statusline shows active `H:<n>`) |
| `bd`, `bD` | Close buffer keeping splits, force close buffer keeping splits |
| `bp`, `bx`, `br`, `bl` | Pin buffer, close others, close right, close left |
| `qs` (`ss`), `ql` (`sl`), `qd` (`sd`) | Restore session, restore last session, stop saving session |
| `w`, `qw`, `qq`, `Q`, `L` | Save, close split, quit window, confirm quit all, `vim.pack` status |
| `\|`, `-` | Vertical split, horizontal split |

Standalone navigation: `-` opens Oil on parent directory, `Ctrl-e` toggles Harpoon menu, `[h` / `]h` step Harpoon marks, `[b` / `]b` cycle Bufferline, `H` / `L` call `:bprevious` / `:bnext`, `Ctrl-h/j/k/l` move across Neovim splits and tmux panes, and `Ctrl-Arrow` resizes splits.

Inside Oil: `Enter` opens/descends, `-` opens parent, `_` opens cwd, `Ctrl-v` / `Ctrl-s` / `Ctrl-t` open vsplit / split / tab, `Ctrl-p` previews, `Ctrl-r` refreshes, `g.` toggles dotfiles, `gs` sorts, `gx` opens externally, `` g\ `` toggles trash, `` ` `` sets cwd, `~` sets tcd, `q` / `Ctrl-c` closes Oil, `g?` shows Oil help.

Inside Harpoon's quick menu: edit lines and `:w` to reorder or delete entries; press `Ctrl-v`, `Ctrl-s`, or `Ctrl-t` to open the highlighted mark in a vertical split, horizontal split, or tab.

If a marked file disappears outside Oil, Harpoon keeps its slot for inspection in the quick menu. Direct jumps warn that the file is missing, and the fuzzy picker omits it. A loaded buffer with unsaved edits remains accessible.

When Oil moves a marked file into another project, the original Harpoon slot follows the new path. The destination project's list stays independent.

`Space p p` and `Space f p` find projects from open buffers, recent files, and configured project search directories. Git repositories and projects with language manifests or `.nvim-tasks.json` are included. Enter restores the saved Persistence session for the selected project or opens its file picker. Unsaved edits from the previous project remain in their buffers.

## Code, LSP, build and tasks

| Keys | Action |
| --- | --- |
| `gd`, `gD`, `grr`, `gri`, `K` | Definition, declaration, references, implementation, hover |
| `Space D`, `Space li`, `Space lo` | Type definition, incoming calls, outgoing calls |
| `Space lt`, `Space lT`, `Space lk` | Subtypes, supertypes, signature help |
| `Space ca`, `Space cr` / `rn` / `F2`, `Space ll` | Code action, rename symbol, run codelens |
| `Space lh` / `ui`, `Space lwa`, `Space lwr`, `Space lwl` | Toggle inlay hints; add, remove or list workspace folders |
| `Space lp` (Python buffer) | Select project Python interpreter (`:PythonInterpreter`) |
| `Space ld` / `cd`, `[d` / `]d`, `[e` / `]e` | Line diagnostics, previous/next diagnostic, previous/next error |
| `Space xx`, `Space xX`, `Space xs`, `Space xl` | Diagnostics, buffer diagnostics, symbols, LSP references (Trouble) |
| `Space xL`, `Space xQ`, `[q` / `]q` | Location list, quickfix list (Trouble), quickfix traversal |
| `Space cb`, `Space cB`, `Space cR`, `Space ck` | Build (`:Build`), stop (`:BuildStop`), run (`:Run`), pick task (`:Tasks`) |
| `Space cf`, `Space cl`, `Space uf` | Format buffer/selection, lint (`:Lint`), toggle format-on-save |
| `Space cx`, `Space cX` | Swap parameter forward/backward (Tree-sitter) |

`[d`, `]d`, `[e`, and `]e` accept a count and preview their destination without moving focus out of the source window.

- **Go (`Space G`):** `t` test package, `f` test function, `c` coverage, `a` / `r` add/remove JSON struct tags in the current buffer, `i` implement interface, `e` `if err` boilerplate, `l` `golangci-lint`, `d` / `D` start/stop debug, `v` `go vet`, `g` `go generate`, `m` `go mod tidy`.
- **Rust (`Space r`):** `e` expand macro, `c` open `Cargo.toml`, `p` parent module, `d` render diagnostic, `r` runnables, `t` testables, `m` rebuild proc macros, `k` / `j` move item up/down, `a` code action, `h` hover actions, `J` join lines, `O` open docs.rs, `C` flyCheck (Clippy), `D` debuggables.
- **C/C++ (`Space c`):** `h` switch source/header, `t` type hierarchy, `m` memory usage, `s` symbol info, `A` view AST.

## Test, terminal and debug

| Keys after Space | Action |
| --- | --- |
| `tt`, `tf`, `tp`, `ta`, `tl` | Nearest test, current file, package directory or Rust crate, project root, rerun last |
| `td`, `tS`, `to`, `ts`, `tw`, `tO` | Debug nearest (DAP), stop, open output, summary, watch, output panel |
| `db` / `F9`, `dB`, `dx`, `dL` | Toggle breakpoint, conditional breakpoint, clear breakpoints, logpoint |
| `dc` / `F5`, `dC`, `di` / `F11`, `do` / `F10`, `dO` / `Shift-F11` | Continue/launch, run to cursor, step into, step over, step out |
| `dp`, `dr`, `dl`, `dt` | Pause, restart, run last session, terminate |
| `du`, `de`, `dw`, `dR` | Toggle DAP View, add expression/watch, hover inspect, toggle REPL |

`[T` / `]T` jump between failed Neotest cases. `Ctrl-/` toggles the floating project terminal. `Space th` and `Space tv` toggle horizontal and vertical project terminals. Each layout reopens its existing shell for the current project. `:PythonRepl` toggles a persistent interactive session using the selected project interpreter. In terminal mode, `Esc Esc` returns to Normal mode.

## Git, UI toggles and editing

| Keys | Action |
| --- | --- |
| `[g` / `]g`, `ih` | Previous/next git hunk, select hunk text object |
| `[x` / `]x` | Previous/next Git conflict marker in the current file |
| `Space gs` / `gr`, `gS` / `gR`, `gu` | Stage/reset hunk, stage/reset buffer, undo stage hunk |
| `Space gp`, `gb`, `gB`, `gd`, `gD` | Preview hunk, blame line, toggle inline blame, diff this, diff `~` |
| `Space gc`, `gH`, `gt`, `gg`, `gl` | Commits, file history, git status, Lazygit, Lazygit log. In commit and file history, Enter focuses the diff preview. |
| `Space ut`, `un`, `uh`, `up`, `uw` | Live Base46 theme picker, dismiss notifications, Hardtime, Precognition, trim-whitespace toggle |
| `Space uu` | Toggle Neovim 0.13 built-in `:Undotree` (`nvim.undotree`, lazy-loaded) |
| `Space snl`, `snh`, `sna`, `snd` | Last message, notification history, all messages, dismiss notifications |
| `Space nh` / `Esc`, `Space Ctrl-a` | Clear search highlight, select all |
| `Ctrl-d/u`, `n/N`, `J`, `Space p` / `Space d` (Visual) | Centered scroll/search, join lines keeping cursor, paste/delete while preserving registers |
| `J` / `K`, `<` / `>` (Visual) | Move selected lines, indent selection while keeping it selected |
| `ys`, `ds`, `cs`, `sf`, `sF`, `sh` | Surround (`mini.surround`) |
| `[f` / `]f`, `[c` / `]c`, `[a` / `]a`, `[F` / `]F`, `[C` / `]C` | Structural jumps (`mini.ai` / Tree-sitter textobjects) |
| `[t` / `]t`, `Ctrl-Space`, Visual `Backspace` | TODO jumps, incremental Treesitter selection |
| Visual/operator `s/S/R`, operator `r`, Cmdline `Ctrl-s` | Flash jump, Treesitter select, Treesitter search, remote Flash, toggle Flash search |

To resolve a merge conflict, open Lazygit with `Space g g`, select the conflicted file in the Files panel, and press Enter. In the merge panel, move between sides with `j` and `k` and choose the highlighted side with Space, or press `b` to keep both. Neovim reloads the resolved file when you return to its unmodified buffer. [Lazygit merge keybindings](https://github.com/jesseduffield/lazygit/blob/v0.66.3/docs/keybindings/Keybindings_en.md#main-panel-merging)

Visual `Space p` uses Neovim’s register-preserving put. It supports explicit registers, block replacement, and dot repeat.

`jk` exits Insert mode in editor buffers and stays literal in picker and input prompts. `Ctrl-Space` opens completion, selects the first suggestion when none is selected, or toggles documentation for the selection. `Ctrl-y` accepts the highlighted item or the first suggestion. `Enter` accepts an explicitly selected item and otherwise inserts a newline. `Tab` and `Shift-Tab` jump within active snippets or move through the menu. `Ctrl-j/k` always navigate the menu when it is open. Backspace refreshes completion for a corrected keyword. Undo removes an accepted completion while retaining the prefix you typed. Signature help opens after accepting a function completion when the server supplies it. `Ctrl-b/f` scroll docs, `Ctrl-e` hides completion when visible and otherwise copies the character from the line below, and `Alt-e` starts fast-wrap.

When completing a simple function or method name immediately before an existing argument list, Blink can use the language server's replacement range to change the name while retaining the arguments.

At the `:` prompt, use `Tab` and `Shift-Tab` to browse suggestions and `Ctrl-y` to accept one. The left and right arrows move the cursor through the command.
