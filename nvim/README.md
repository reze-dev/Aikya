# Neovim systems IDE

Neovim IDE for Go, Python, Rust, C and C++. Harpoon v2 holds the per-project working set, Oil.nvim handles filesystem operations, Snacks provides fuzzy search, terminals and notifications, and Base46 compiles unified LuaJIT bytecode themes shared with `evil-lualine` and `bufferline.nvim`.

## Setup

Use Neovim 0.13 nightly and Git. This configuration uses built-in `vim.pack`, native Lua function options, and `vim.hl.hl_op`. Place this checkout at `~/.config/nvim` or under a separate `NVIM_APPNAME`.

On first launch, Neovim's built-in `vim.pack` automatically clones all 45 locked plugins from [`nvim-pack-lock.json`](nvim-pack-lock.json) into `stdpath("data")/site/pack/core/opt/` and downloads the prebuilt `blink.cmp` Rust matcher binary (`PackChanged`). On first interactive UI startup, core Tree-sitter parsers (`nvim-treesitter`) and missing primary language tools via Mason (`basedpyright`, `gopls`, `delve`, `gofumpt`, `goimports`, `goimports-reviser`, `golangci-lint`, `gomodifytags`, `impl`, `iferr`, `codelldb`, `debugpy`, `lua-language-server`, `stylua`) bootstrap asynchronously in the background without slowing down subsequent warm starts (~19 ms headless / ~28 ms TUI). Host `PATH` and project virtualenvs still take precedence, so tools already in `PATH` (`ruff`, `rust-analyzer`, `clangd`, `clang-format`) are reused automatically. Use `:PackStatus`, `:PackUpdate`, `:PackRestore`, and `:PackClean` (`Space L` opens status) to manage plugins.

`:InstallParsers`, `:MasonToolsInstall`, and `:MasonInstall NAME` remain available anytime for optional/secondary stacks (YAML/Ansible/Helm/Terraform/TypeScript/HTML/CSS/JSON/Nix). See [the dependency guide](docs/dependencies.md) for tool names and installation boundaries.

Run `:checkhealth ide` to verify executable resolution, `mason/bin` count, `blink.cmp` Rust fuzzy library, Base46 bytecode cache health and language integrations, `:checkhealth vim.lsp` from a source buffer, and `:ConformInfo` for active formatters. Verification suites under `scripts/`:

- `./scripts/check.sh` (set `NVIM_SMOKE_OIL_LSP=1` for TypeScript Oil rename or `NVIM_SMOKE_TERRAFORM=1` for Terraform completion, formatting, and validation)
- `./scripts/check-overhaul.sh` (Base46 `.luac` cache & lazy boundaries, keymap uniqueness, infra LSP separation, Harpoon `H:<n>` + Oil statusline + theme switching, GDB DAP stepping/eval, Python `-m` + `.nvim-tasks.json`, graceful missing-tool behavior)
- `./scripts/check-languages.sh` (Go, Python, Rust, C/C++ LSP, completion, builds, Neotest and statusline indexing)
- `./scripts/check-debug.sh` (Delve, debugpy, CodeLLDB launch, test debugging, attach and core dump)
- `./scripts/check-projects.sh` (requires `PYTEST_VENV`, `GTEST_SOURCE`, `cmake` and `ninja`)

Set `NVIM_PLAIN_ICONS=1` when running without a Nerd Font. Press `Space u t` (`:NvChadTheme`) to live-preview and persist a Base46 theme, or `:Base46Compile` to rebuild bytecode caches.

## Makima dashboard

Run `nvim` without a file in Kitty 0.28 or newer. The static layout scales to the window, with live plugin and startup figures at the bottom. Click a menu row, press its displayed key, or select it with `j` and `k` and press Enter.

For Kitty inside tmux, set `set -g allow-passthrough on` in `tmux.conf`. Smaller windows and other terminals use the text dashboard. Set `NVIM_DASHBOARD_TEXT=1` to select it manually.

## Daily workflow

| Action | Key |
| --- | --- |
| Find files or grep text in project | `Space f f` / `Space p f`, `Space f g` / `Space p g` |
| Open parent directory, Oil float or project root | `-` / `Space E` / `Space f e` (`Space p e`) |
| Mark a file or toggle Harpoon menu | `Space a` / `Ctrl-e` |
| Jump to a Harpoon mark | `Space 1`–`5` or `Space h 1`–`9` |
| Select Python interpreter / toggle built-in Undotree | `Space l p` (Python) / `Space u u` |
| Build, stop, run project or pick `.nvim-tasks.json` task | `Space c b` / `Space c B` / `Space c R` / `Space c k` |
| Run nearest test, current file or debug nearest test | `Space t t` / `Space t f` / `Space t d` |
| Toggle breakpoint, launch debugger, toggle DAP View | `F9` (`Space d b`), `F5` (`Space d c`), `Space d u` |
| Toggle floating project terminal | `Ctrl-/` |

- [Architecture, trade-offs and plugin inventory](docs/architecture.md)
- [Keybinding reference](docs/keybindings.md)
- [Language and project workflows](docs/workflows.md)
- [Debugging](docs/debugging.md)
- [External dependencies and health checks](docs/dependencies.md)
- [Performance and validation](docs/performance.md)
