# Developer Environment Workflows

This guide documents the operational workflows across the integrated Fedora 45 COSMIC developer environment in `/home/asuna/Projects/Integration` and live `~/.config/`.

- **Tmux `Prefix`:** `Ctrl-Space` (secondary: `Ctrl-b`), released before pressing the next key.
- **Neovim `<leader>`:** `Space` in Normal/Visual mode (separate from Tmux `Prefix`).
- **Semantic palette:** Rosé Pine across Kitty, Tmux, Fish, Starship, Nushell, FZF, Superfile, and Neovim.
- **Related docs:** [PROJECT.md](PROJECT.md) · [KEYBINDS.md](KEYBINDS.md) · [EXECUTION.md](EXECUTION.md) · [VALIDATION.md](VALIDATION.md) · [ROLLBACK.md](ROLLBACK.md)

---

## 1. Environment Layers and Scope

| Component | Role in the environment | Active deployment state |
|---|---|---|
| **Kitty** (`0.48.2`) | Desktop terminal entry, OS windows/tabs, desktop clipboard | Live (`backup_id=20261207T175216Z-365b19b9`) |
| **Tmux** (`3.8`) | Session/window/pane ownership, project layouts, popup host, resurrect | Live (`backup_id=20261207T175216Z-365b19b9`) |
| **Fish** (`4.9.3`) | Default interactive shell, `dev` launcher, `palette` wrapper, DevOps abbrs | `palette.fish` live; held UDE-01 `fish/config.fish` (`spf-cd`) workspace-only |
| **Neovim** (`0.13.0-dev`) | Native Lua + `vim.pack` IDE, LSP, DAP, Neotest, Oil, Harpoon, Snacks | Live (`formatting.lua` Go lint fix synced; backup in `~/.local/state/ude-nvim/`) |
| **FZF** (`0.75.0`) | Shared command palette (`Prefix .`), shell directory/file/grep pickers | Live (`palette` + `sessionizer`) |
| **Superfile** (`1.6.1`) | Visual filesystem browser (`Prefix e`); native `e` routes to managed Neovim | Live (`spf-route` + `spf-editor`); held UDE-01 `superfile/config.toml` workspace-only |
| **Starship** (`1.27.0`) | Left/right Rosé Pine prompt and transient prompt in Fish & Nushell | Live (`backup_id=20261206T012320Z-96fa8b21`) |
| **Nushell** (`0.117.0`) | Opt-in structured data shell (`~/.local/bin/nu`) for JSON/CSV/YAML pipelines | Live (`backup_id=20261206T012320Z-96fa8b21`) |
| **Rex / Rune** (`1.0.1` / `0.16.4`) | Optional detached terminal workspace over existing local Unix socket | Personal service operational; no system changes |
| **Obsidian / Notes** | Optional local Markdown notes via `NOTES_DIR` (`Prefix .` → `notes`) | Obsidian not installed; strictly opt-in read-only |

---

## 2. Terminal Entry, Project Discovery, and Session Lifecycle

### Opening Kitty (Automatic vs. Standalone)
Kitty launches `~/.config/kitty/kitty-shell` (`ude03-kitty.conf`). Behavior depends on how it starts:

1. **Normal local interactive launch:** Runs `sessionizer --startup "$PWD"`.
   - If `$PWD` matches an existing Tmux session whose canonical path **and** derived name (`<sanitized-basename>-<6hex-cksum>`) both match, Kitty attaches to that session without auto-opening an editor.
   - Otherwise, it creates or attaches to the shell-only `HOME` runway session.
   - Detaching from Tmux (`Prefix d`) returns the window to a normal interactive Fish prompt instead of closing Kitty.
2. **Automatic bypass to plain Fish (`/usr/bin/fish`):**
   - Any explicit command (`kitty ... <cmd>`), non-TTY stdio, nested `TMUX`, or SSH (`SSH_CONNECTION`, `SSH_CLIENT`, `SSH_TTY`).
3. **Standalone Fish OS window (`TMUX` unset):**
   - Press **`Ctrl-Shift-F10`** in Kitty (`launch --type=os-window /usr/bin/fish`).
4. **Kitty project picker tab:**
   - Press **`Ctrl-Shift-F12`** in Kitty (`launch --type=tab /usr/bin/fish -c "dev --pick"`).

### Creating, Switching, and Managing Project Sessions
Project sessions use one deterministic name per canonical directory path (`session_name_for` in `sessionizer`) so identically named folders under different roots never collide. Explicit project opens start a `shell` window and (unless `SESSIONIZER_NO_EDITOR=1`) start a designated managed Neovim window via `editor --create`.

**From Fish (`dev` function):**
- `dev` or `dev .` — create or attach to a project session for the current directory.
- `dev DIRECTORY` — create or attach to a session for `DIRECTORY` (supports Tab completion).
- `dev --pick` — fuzzy-pick from cached projects (`$XDG_CACHE_HOME/tmux/projects.txt`, 1-hour TTL across `TMUX_PROJECT_DIRS`, default `~/Projects:~/dev:~/src:~/code:~/work:~/repos:~/.config`).
- `dev --sessions` — fuzzy-switch across running Tmux sessions with live window-list preview.
- `dev --refresh` — rebuild the project discovery cache after adding or moving directories.
- `dev --guide` — view `~/.config/tmux/docs/WORKFLOWS.md` in `less`.

**From inside Tmux:**
- **`Prefix f`** — open the `sessionizer` project picker popup (80%×80%).
- **`Prefix S`** — switch between running Tmux sessions (`sessionizer --sessions`, 70%×70%).
- **`Prefix s`** — native Tmux session/window tree (`choose-tree -Zs`).
- **`Prefix d`** — detach from Tmux (processes keep running in the background).
- **`Prefix R`** — rename current session.
- **`Prefix X`** — kill current session (confirmation prompt guarded).

### Window, Pane, and Seamless Navigation Workflows
- **Create windows & splits (inherits `#{pane_current_path}`):**
  - `Prefix c` new window · `Prefix C` new `"shell"` window · `Prefix "` horizontal split · `Prefix %` vertical split.
- **Move across Neovim splits and Tmux panes uniformly:**
  - **`Ctrl-h` / `Ctrl-j` / `Ctrl-k` / `Ctrl-l`** (`vim-tmux-navigator`): crosses seamlessly between Neovim splits and Tmux panes (paused when a Tmux pane is zoomed; saves modified Neovim buffers on switch).
  - **`Prefix h` / `j` / `k` / `l`**: explicit Tmux pane focus.
- **Resize panes & cycle windows without Prefix (root table):**
  - **`Alt-Left` / `Alt-Right` / `Alt-Up` / `Alt-Down`**: resize pane by 5 cells.
  - **`Shift-Left` / `Shift-Right`** or **`Alt-H` / `Alt-L`**: previous / next window.
- **Layout & pane management:**
  - `Prefix z` zoom pane · `Prefix o` rotate · `Prefix L` next layout · `Prefix Space` even-horizontal layout.
  - `Prefix b` break pane to window · `Prefix J` join pane to target · `Prefix {` / `}` swap pane up/down · `Prefix <` / `>` swap window left/right · `Prefix ,` rename window · `Prefix x` kill pane · `Prefix &` kill window.
  - `Prefix P` toggle `synchronize-panes` (displays warning banner).
- **Quick Tmux popups & tools:**
  - `Prefix g` `lazygit` · `Prefix m` `btop` · `Prefix t` scratch Fish shell · `Prefix a` app launcher · `Prefix D` dashboard · `Prefix v` visual playground · `Prefix O` SSH window (`ssh-window`) · `Prefix ?` keybinding reference (`keyref`) · `Prefix r` reload `tmux.conf`.

---

## 3. Session-Aware Editor Routing (Neovim + FZF Palette + Superfile)

Every Tmux session can own one designated managed Neovim window on a private mode-`0700` Unix socket inside `$XDG_RUNTIME_DIR` (`~/.config/tmux/scripts/editor`). Routing never guesses the active pane and never passes filenames through a shell string or Ex command.

### Lifecycle of a Designated Managed Editor
1. **Create or focus (`Prefix E`):** Runs `editor --create --focus --pane #{pane_id} --dashboard`.
   - If a live, verified managed Neovim exists for that session (validated against `server_socket`, `server_pid`, `session_id`, `window_id`, `pane_id`, Unix socket, and `probe-pid` + `editor-pid.lua` RPC check), focuses its window.
   - Otherwise, spawns a new managed Neovim window in that session.
2. **Open files (`editor [--focus] [--pane PANE] -- FILE...`):**
   - Serializes per-session access under `flock`.
   - If the session metadata and headless PID probe verify the managed Neovim is alive, `editor-rpc.lua` forwards the canonical absolute pathnames as typed RPC arguments and focuses the editor window (when `--focus` is set).
   - If no managed editor exists (or the target is stale/missing), `editor` falls back safely to launching a local `nvim -- FILE...` **without** creating or hijacking any managed window.

### FZF Command Palette (`Prefix .` or Fish `palette [mode]`)
`Prefix .` opens an 85%×85% popup passing `PALETTE_PANE=#{pane_id}` (outside Tmux popups, Fish `palette` passes `TMUX_PANE` when `TMUX` is set). Canceling with `Esc` is a clean no-op.

| Mode (`palette <mode>`) | Behavior | Target / Output |
|---|---|---|
| `menu` (default) | Interactive FZF menu of all 8 modes | Dispatches selected mode |
| `file` | `fd --absolute-path --type f --hidden` + `bat` preview (multi-select) | Opens selected files in session-local managed Neovim |
| `project` | Runs `sessionizer` | Creates or attaches to project session |
| `session` | Runs `sessionizer --sessions` | Switches to running Tmux session |
| `git` | Read-only menu: `status`, `diff`, `staged`, `log`, `branch` | Displays read-only output in pager (`less -R`) |
| `process` | Top 60 processes sorted by CPU with `ps` preview | Displays read-only process details |
| `ssh` | Parses concrete non-wildcard `Host` aliases from `~/.ssh/config` (rejects leading `-`/`+`) | Connects via `ssh -- "$host"` |
| `config` | Picks from core config files (`kitty.conf`, `tmux.conf`, `config.fish`, `starship.toml`, `config.nu`, `init.lua`, `config.toml`, `WORKFLOWS.md`) | Opens selected config in managed Neovim |
| `notes` | Opt-in read-only scan of `$NOTES_DIR` (`*.md`) with `bat` preview (no-op if unset/missing) | Opens selected note in managed Neovim |

### Superfile Routing (`Prefix e`)
- Press **`Prefix e`** in Tmux to launch Superfile (`spf`) in an 85%×85% popup starting at the originating pane's directory, with `SUPERFILE_ORIGIN_PANE=#{pane_id}` and `EDITOR` scoped exclusively to the `spf` process (`spf-route` → `spf-editor`).
- Inside Superfile:
  - Press **`e`** on any file to forward its exact path (including spaces, Unicode, shell metacharacters, leading dashes, or trailing newlines) as argv into the originating session's designated Neovim (`editor --focus --pane ... -- "$1"`), falling back locally if no managed editor is running.
  - Press **`Enter`** to use Superfile's native default opener.
  - Press **`q`** to exit Superfile cleanly.

---

## 4. Neovim Core Editing, Navigation, and Diagnostics

### Dashboard & File Exploration
- **Dashboard (`Snacks.dashboard`):** `f` find files · `g` grep · `e` `:Oil` · `r` recent files · `p` projects · `s` restore session (`persistence.load()`) · `n` new buffer · `q` quit.
- **Oil file manager:**
  - `<leader>e` open parent dir · `<leader>E` floating Oil · `-` parent dir · `<leader>fe` / `<leader>pe` project root · `<leader>fR` remote browse (`oil-ssh://<host>/`).
  - Inside Oil: `<CR>` open · `<C-v>` vsplit · `<C-s>` hsplit · `<C-t>` tab · `<C-p>` preview · `g.` toggle hidden · `g\` toggle trash · `gx` external open · `` ` `` `:cd` · `~` `:tcd` · `q` / `<C-c>` close.
- **Harpoon 2 working set:**
  - `<leader>a` / `<leader>ha` add file · `<C-e>` / `<leader>hh` toggle menu · `<leader>hr` remove · `<leader>hf` picker · `[h` / `]h` step · `<leader>1..5` and `<leader>h1..9` jump to slot.
- **Snacks Pickers:**
  - `<leader>ff` / `<leader>pf` project files · `<leader>fg` / `<leader>pg` live grep · `<leader>f/` buffer lines · `<leader>fb` buffers · `<leader>fr` recent · `<leader>fw` word under cursor · `<leader>fG` git tracked files · `<leader>fp` / `<leader>pp` switch project.
  - `<leader>fs` document symbols · `<leader>fS` workspace symbols · `<leader>fd` diagnostics · `<leader>fj` jump list · `<leader>fk` keymaps · `<leader>fc` commands · `<leader>fm` marks · `<leader>fh` help · `<leader><leader>` resume last picker.
- **Editing, Buffers, Terminals, and Undo:**
  - `jk` exits Insert mode (stays literal `jk` in prompts/pickers) · `<Esc>` / `<leader>nh` clear search highlights.
  - `<leader>w` save · `<leader>qq` quit window · `<leader>Q` confirm quit all.
  - `<S-h>` / `<S-l>` prev/next buffer · `<leader>bd` / `<leader>bD` delete buffer keeping split · `<leader>|` vsplit · `<leader>-` hsplit · `<C-Arrows>` resize.
  - `<C-/>` floating project terminal · `<leader>th` bottom terminal · `<leader>tv` right terminal · `<Esc><Esc>` exit Terminal mode.
  - `<leader>uu` toggle built-in `Undotree` · `:DiffTool`, `:Cfilter`, `:Lfilter` lazy-loaded on demand.
  - `<leader>qs` / `<leader>ss` restore project session · `<leader>ql` / `<leader>sl` restore last session · `<leader>qd` / `<leader>sd` stop saving session.
  - `<leader>uh` toggle `hardtime.nvim` · `<leader>up` toggle `precognition.nvim` · `<leader>L` `:PackStatus`.

### LSP, Formatting, Linting, Trouble, and Git
- **LSP (buffer-local on `LspAttach`, capability-gated):**
  - `gd` definition · `gD` declaration · `grr` references · `gri` implementation · `<leader>D` type definition.
  - `K` hover · `<leader>lk` signature help · `<leader>ca` code action (`n`/`x`) · `<leader>cr` / `<leader>rn` / `<F2>` rename.
  - `<leader>li` / `<leader>lo` incoming/outgoing calls · `<leader>lt` / `<leader>lT` subtypes/supertypes · `<leader>ll` codelens · `<leader>lh` / `<leader>ui` toggle inlay hints.
  - **Tmux tip:** Because `Ctrl-Space` is Tmux's primary prefix, press **`Ctrl-Space` twice** in Insert mode to pass `<C-Space>` through to Neovim completion/Treesitter selection.
- **Diagnostics & TODOs:**
  - `Trouble`: `<leader>xx` workspace diagnostics · `<leader>xX` buffer diagnostics · `<leader>xs` symbols · `<leader>xl` LSP references · `<leader>xL` loclist · `<leader>xQ` qflist · `]q` / `[q` quickfix next/prev.
  - `todo-comments`: `]t` / `[t` jump next/prev TODO · `<leader>ft` `:TodoTrouble` · `<leader>fT` `:TodoQuickFix`.
- **Formatting & Linting (`conform.nvim` + `nvim-lint`):**
  - `<leader>cf` format buffer/selection · `<leader>uf` toggle buffer format-on-save · `<leader>cl` `:Lint` current buffer · `<leader>uw` toggle whitespace trim on save.
- **Git in Neovim (`gitsigns.nvim` + `Snacks.lazygit`):**
  - `]g` / `[g` next/prev hunk · `<leader>gs` stage hunk · `<leader>gr` reset hunk · `<leader>gu` undo stage · `<leader>gp` preview hunk · `<leader>gS` / `<leader>gR` stage/reset buffer · `<leader>gb` / `<leader>gB` blame · `<leader>gd` / `<leader>gD` diffthis · `ih` hunk textobject.
  - `<leader>gg` Lazygit · `<leader>gl` Lazygit log · `<leader>gt` git status picker · `<leader>gc` git commits · `<leader>gH` file history.

---

## 5. Language Workflows (Rust, Go, Python, C/C++)

### Step 1: Open Language Windows in Tmux (`Prefix w`)
Press **`Prefix w`** in a project pane to add missing named windows at the project path (no build/test/deploy commands auto-run):

| Layout (`Prefix w` choice) | Windows created |
|---|---|
| `general` | `nvim` (`nvim .`), `shell`, `build`, `test`, `git` |
| `rust` | `nvim` (`nvim .`), `build`, `test`, `clippy`, `git` |
| `go` | `nvim` (`nvim .`), `run`, `test`, `logs`, `git` |
| `python` | `nvim` (`nvim .`), `repl`, `test`, `logs`, `git` |
| `cpp` | `nvim` (`nvim .`), `cmake`, `build`, `debug`, `git` |
| `infra` | `nvim` (`nvim .`), `tf`, `k8s`, `ssh`, `logs`, `git` |
| `monitor` | `monitor` (`btop`), `logs`, `shell` |

### Step 2: Universal Neovim Build, Run, Test, and Debug Controls
- **Build & Run:** `<leader>cb` (`:Build`) · `<leader>cB` (`:BuildStop`) · `<leader>cR` (`:Run`) · `<leader>ck` (`:Tasks` from `.nvim-tasks.json`).
- **Neotest:** `<leader>tt` nearest · `<leader>tf` current file · `<leader>tp` package/crate · `<leader>ta` all project tests · `<leader>tw` watch · `<leader>td` debug nearest (DAP) · `<leader>ts` summary · `<leader>tl` rerun last · `<leader>to` / `<leader>tO` output / panel · `<leader>tS` stop · `]T` / `[T` failed tests.
- **DAP (`nvim-dap` + `nvim-dap-view`):**
  - `<F5>` / `<leader>dc` start/continue · `<F9>` / `<leader>db` toggle breakpoint · `<leader>dB` conditional · `<leader>dL` logpoint · `<leader>dx` clear breakpoints.
  - `<F10>` / `<leader>do` step over · `<F11>` / `<leader>di` step into · `<S-F11>` / `<leader>dO` step out · `<leader>dC` run to cursor · `<leader>dp` pause · `<leader>dr` restart · `<leader>dl` run last · `<leader>dt` terminate · `<leader>dR` REPL · `<leader>dw` hover inspect.

### Step 3: Language-Specific Tooling & Fish Abbreviations

#### Rust (`rustaceanvim` + `rust-analyzer` + `rustfmt` + CodeLLDB)
- **On save / LSP:** `rust-analyzer` runs `cargo clippy --no-deps` (`checkOnSave = true`), proc-macro expansion, and inlay hints; `conform` formats with `rustfmt`.
- **Neovim Rust mappings (`<leader>r*`):** `re` expand macro · `rc` open `Cargo.toml` · `rp` parent module · `rd` render diagnostic · `rr` runnables · `rt` testables · `rm` rebuild proc macros · `rk` / `rj` move item up/down · `ra` Rust code action · `rh` hover actions · `rJ` join lines · `rO` open `docs.rs` · `rC` flyCheck clippy · `rD` debuggables.
- **Fish abbreviations:** `cr` (`cargo run`), `crr` (`cargo run --release`), `cb`/`cbr` (`cargo build`), `cck` (`cargo check`), `ct`/`cta`/`ctw` (`cargo test`), `cf`/`cfc` (`cargo fmt --all`), `clp` (`cargo clippy --all-targets --all-features`), `cnt`/`cnta` (`cargo nextest run`), `cw`/`cwt` (`cargo watch`), `cau` (`cargo audit`), `ce` (`cargo expand`).

#### Go (`gopls` + `go.nvim` + `golangci-lint` + `delve` + `neotest-golang`)
- **Formatting & Linting:** `conform` chains `goimports-reviser`/`goimports` and `gofumpt`/`gofmt`; `nvim-lint` runs `golangci-lint run --allow-parallel-runners` with Mason PATH resolution, `go.mod`/`go.work` root detection, and active build-tag forwarding.
- **Neovim Go mappings (`<leader>G*`):** `Gt` `:GoTest` · `Gf` `:GoTestFunc` · `Gc` `:Build coverage` · `Ga` / `Gr` add/remove JSON struct tags · `Gi` implement interface · `Ge` `:GoIfErr` · `Gl` `:Lint` · `Gd` / `GD` start/stop Delve debugger · `Gv` `:GoVet` · `Gg` `:GoGenerate` · `Gm` `:GoModTidy`.
- **Fish abbreviations:** `gor` (`go run .`), `gob` (`go build ./...`), `got` / `gotv` / `gotr` / `gotc` (`go test` / `-v` / `-race` / `-cover`), `gof` (`go fmt ./...`), `gov` (`go vet ./...`), `gom` (`go mod tidy`), `gol` (`golangci-lint run`), `gow` (`air`).

#### Python (`basedpyright` + `ruff` + `uv` + `debugpy` + `neotest-python`)
- **Interpreter & REPL:** `<leader>lp` picks the project Python interpreter (resolves `.venv` / `uv`); `:PythonRepl` toggles the project REPL; `:Run` supports `-m module` or file execution.
- **Formatting, Linting & Debug:** `conform` + `nvim-lint` run `ruff`; `nvim-dap-python` attaches via local `debugpy` or `uv run --no-sync --with debugpy`.
- **Fish helpers & abbreviations:** `venv` activates `.venv/bin/activate.fish`; `uvr`, `uva`, `uvd`, `uvrm`, `uvs`, `uvi`, `uvv`, `uvp`, `uvl`, `uvlu`, `uvt`, `uvti`, `uvtree`, `py` (`uv run python`), `pyt` / `pytv` (`uv run pytest`), `pyr` (`uv run ruff check`), `pyf` (`uv run ruff format`), `pym` (`uv run mypy`), `pytype` (`uv run ty check`).

#### C / C++ (`clangd --clang-tidy` + `clangd_extensions` + `clang-format` + CodeLLDB + `neotest-gtest`)
- **Analysis & Formatting:** `clangd` owns diagnostics (`--clang-tidy`); `conform` runs `clang-format`; `:Run` auto-completes compiled executables in the project tree.
- **Neovim Clangd mappings (`<leader>c*`):** `ch` switch source/header · `ct` type hierarchy · `cm` memory usage · `cs` symbol info · `cA` view AST.
- **Fish abbreviations:** `cmc` / `cmd` / `cmr` (`cmake -S . -B build -G Ninja -DCMAKE_EXPORT_COMPILE_COMMANDS=ON` in default/Debug/Release), `cmb` / `cmbr` (`cmake --build ... --parallel`), `cmt` (`ctest --test-dir build --output-on-failure`), `cmclean`, `cxx` / `cxxd` / `cxxr` (`clang++ -std=c++23`), `cppfmt` (`clang-format -i`), `cpplint` (`clang-tidy`).

---

## 6. Shell, Structured Data, and DevOps Workflows

### Fish Interactive Tools & Helpers
- **Prompt & directory integrations:** Starship (with transient prompt), `zoxide` (`cd`), `mise`, `direnv`, `fzf` (`Alt-C` directory jump), and `tv` (`Ctrl-R` history, `Ctrl-T` files, `tvf`, `tvd`).
- **Fish shell keybindings (`default` and `insert` modes):** `Ctrl-o` `spf` · `Ctrl-g` `lazygit` · `Ctrl-x Ctrl-e` edit command buffer · `Ctrl-l` clear.
- **Built-in Fish utility functions:** `mkcd`, `take`, `bak FILE...` (non-destructive `.bak` copy), `groot` (git top-level), `fcd` (fuzzy `cd`), `fe` (fuzzy multi-open in `nvim`), `frg` (live `rg` + `fzf` jump to `file:line:col` in `nvim`), `certinfo FILE` / `tlsinfo HOST [PORT]`, `fish-profile`.
- **Modern Unix aliases (original commands remain under `rawls`/`rawcat`/standard names):** `eza` (`ls`, `ll`, `la`, `lt`, `lta`, `lg`), `bat` (`cat`, `ccat`, `view`), `rg` (`rgrep`, `rgf`, `rgh`), `fd` (`ff`, `fdir`, `fh`), `dust` (`usage`), `duf` (`disks`), `btop` (`top`), `procs` (`psx`, `pst`), `difft` (`diffx`), `delta` (`pretty-diff`), `jaq`/`jq` (`json`, `jsonfmt`), `yq` (`yaml`), `mlr` (`csv`, `tsv`), `xh` (`http`, `https`), `hyperfine` (`bench`), `just` (`j`, `jl`), `watchexec` (`wx`), `wl-copy`/`wl-paste` (`copy`/`paste`), `trash-put` (`trash`).

### DevOps Abbreviations in Fish (Inspection-First)
Always verify cluster/cloud context before running mutating commands:
- **Kubernetes / OpenShift:** `k`/`kg`/`kgp`/`kgpa`/`kgs`/`kgd`/`kgn`/`kd`/`kl`/`klf`/`klp`/`ke`/`ka`/`kdf`/`kctx`/`kctxs`/`kpf`/`ktp`/`ktn`/`krs`/`krh`, `kx` (`kubectx`), `kn` (`kubens`), `ksl` (`stern`), plus `oc` (`ogp`, `ogn`, `ol`, `od`, `opr`, `ow`, etc.) and `k9s` (`kubeui`).
- **Containers & Supply Chain:** `podman` (`pd`, `pdps`, `pdpa`, `pdi`, `pdx`, `pdl`, `pdb`, `pdc`, `pdcup`, `pdcdown`, `pdcl`), `docker` (`dk`, `dkps`, `dkpa`, `dki`, `dkx`, `dkl`, `dkb`, `dkc`, `dkup`, `dkdown`, `dkcl`), `lazydocker` (`dockerui`), `skopeo` (`ski`, `skc`, `skt`), `buildah` (`bh`, `bhb`, `bhi`), `trivy` (`scanimg`, `scanfs`, `scanconf`, `scanrepo`), `syft` (`sbom`), `grype` (`vulns`), `cosign` (`verifyimg`).
- **IaC, GitOps & Services:** `terraform` (`tf`, `tfi`, `tfp`, `tfv`, `tff`, `tffc`, `tfs`, `tfo`, `tfsl`, `tfss`, `tfw`), `tofu` (`ot`, `oti`, `otp`, `otv`, `otf`, `ots`, `oto`, `otsl`), `tflint` (`tfl`), `terragrunt` (`tg`), `ansible` (`ans`, `anp`, `anpc`, `ani`, `anil`, `anig`), `helm` (`h`, `hl`, `hr`, `hru`, `hs`, `ht`, `hv`, `hm`, `hh`, `hli`), `argocd` (`argo`, `argoal`, `argoag`, `argoad`), `gh`/`glab` (`ghpr`, `ghpv`, `ghrl`, `ghrw`, `glm`, `glci`), `systemctl`/`journalctl` (`sc`, `scu`, `failed`, `services`, `timers`, `jc`, `jcf`, `jcb`, `jce`, `jcw`, `jcu`, `jcs`, `jck`), `lazyjournal` (`logsui`).

### Structured Data Pipelines in Nushell (`nu`)
Enter `nu` from Fish (`~/.local/bin/nu`, `0.117.0`) and `exit` to return:
- **Shortcuts & integrations:** **`Alt-a`** opens the abbreviation menu (`abbr_menu`; avoids Tmux's `Ctrl-Space` prefix); interactive startup auto-generates Starship, zoxide, FZF, and Television integrations (`regen-integrations`), enables `direnv` on `PWD` change, and sets Starship transient prompts.
- **Built-ins:** `ll [-a]` (sorted structured file table), `mkcd`, `bak`, plus aliases `v`/`vim`, `gs`/`ga`/`gc`/`gp`/`gl`/`gd`, `cat` (`bat`), `grep` (`rg`), `top` (`btop`), `df` (`duf`), `du` (`dust`, original saved as `nu-du`).
- **Example pipelines:**
  ```nu
  open data.json | get items | select name status
  open records.csv | sort-by status
  ps | sort-by cpu --reverse | first 10
  ^journalctl -o json -n 30 --no-pager | from json --objects | select MESSAGE
  ```

---

## 7. Clipboard, Themes, Persistence, Notes, and Rex / Rune

### Clipboard & Vi Copy-Mode (Tmux)
- **`Prefix [`** enters vi copy-mode: `v` character selection · `Ctrl-v` rectangle toggle · `y` or `Enter` copy selection and exit · `Y` copy line · `Esc` cancel.
- **Mouse drag** copies selection without clearing (`MouseDragEnd1Pane`).
- **`Prefix ]`** pastes buffer (`Prefix =` chooses buffer); **`Prefix y`** copies via `tmux-yank` (`wl-copy` / OSC 52).

### Theme Switching
- **`Prefix u`** opens the Tmux theme menu (`Rose Pine (dark)` / `Rose Pine Dawn (light)`), or run `~/.config/tmux/scripts/theme-switch dark|light`.
- Selection persists in `~/.config/tmux/themes/active.theme`, updates live Tmux without killing sessions, and regenerates `$XDG_CACHE_HOME/tmux/palette.env`.

### Session Persistence (After Reboot)
- Live processes survive terminal closure while the Tmux server runs, **not** a system reboot.
- **Tmux Resurrect & Continuum:**
  - Autosave structure every 15 minutes (`@continuum-restore off`, no automatic startup replay, pane contents not captured).
  - Manual save: **`Prefix Ctrl-s`** · Manual restore: **`Prefix Ctrl-r`** (storage: `~/.local/share/tmux/resurrect/`).
  - After restoring Tmux windows, restore Neovim buffers/splits explicitly inside Neovim with **`<leader>qs`**.

### Local Notes & Obsidian
- Edit project documentation directly as Markdown files in each repository.
- To browse a local Markdown vault via `Prefix .` → `notes` (read-only), export `NOTES_DIR=/path/to/vault` (no personal notes are scanned or modified unless `NOTES_DIR` is explicitly set and you open a selected note).
- Obsidian is not installed.

### Optional Rex / Rune Workspace
Connect explicitly to the existing personal local Unix socket without modifying PAM, credentials, or TCP/Tailscale listeners:

```fish
set endpoint unix://$XDG_RUNTIME_DIR/rex/server.sock
rex --autostart=false -S "$endpoint" ls
rex-rune --endpoint "$endpoint"
# Attach to an existing named session:
rex-rune --endpoint "$endpoint" --session NAME
```

Closing Rune detaches cleanly while leaving the Rex server session running. Verify server state with `rex --autostart=false server status`.

---

## 8. Verification and Rollback Maintenance

- **Isolated validation suites (safe to re-run post-deploy from `/home/asuna/Projects/Integration`):**
  - Routing & popup suites: `python3 -B integration/core-release/routing-headless/tests/verify_routing_headless.py` and `python3 -B integration/core-release/verification/popups/verify_popups.py`
  - Transaction safety (synthetic): `python3 -B integration/core-release/transaction/test_transaction.py --mode synthetic`
  - Neovim checks: `sh ~/.config/nvim/scripts/check.sh` (plus `check-languages.sh`, `check-debug.sh`, `check-overhaul.sh`)
  - Tmux checks: `bash tmux/tests/run-all.sh` (with isolated `TMUX_TMPDIR`)
  - *(Note: `verify_readiness.py` and `test_transaction.py --mode real-preimage` assert pre-deploy `~/.config/` preimages, so they apply before live activation or after rollback.)*
- **Live reload after config changes:**
  - Tmux: `Prefix r` (or `tmux source-file ~/.config/tmux/tmux.conf`)
  - Kitty: `Ctrl-Shift-F5` (or open a new Kitty OS window)
- **Rollback procedures:** See [ROLLBACK.md](ROLLBACK.md) for reversing UDE-03 (`backup_id=20261207T175216Z-365b19b9`), UDE-02 (`backup_id=20261206T012320Z-96fa8b21`), or `formatting.lua` (`~/.local/state/ude-nvim/backups/20261207T175216Z/formatting.lua`).
