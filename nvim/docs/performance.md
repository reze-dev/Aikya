# Performance and validation

## Method

Current steady-state measurements were collected on Linux (`7.3.6-300.fc45.x86_64`, Ryzen 7 4800H) using Neovim `v0.13.0-dev+2226-73d86db043` and LuaJIT against the live clean-slate bootstrapped environment (`~/.local/share/nvim`, `~/.cache/nvim`, `~/.local/state/nvim` wiped and auto-provisioned via `nvim ~/Projects/math/src/mathviz/heart.py`). Pre-overhaul `791ebcc` reference numbers below reflect the earlier isolated `/tmp/agy/test_projects/go_fixture` run on the same host with the same 45 pinned plugins; post-overhaul numbers reflect direct 100-run measurements on the final config (`NVIM_SKIP_MASON_INSTALL=1 NVIM_SKIP_AUTO_INSTALL=1`, `-i NONE`).

Each startup row represents **100 measured runs after 5 warmups** (`scripts/benchmark.py`). The harness reads Neovim’s `--- NVIM STARTED ---` marker in both headless and TUI sessions. The TUI runs use a 100×30 PTY and answer terminal queries. Process wall time includes launch, terminal negotiation for TUI runs, and exit. `--rss` captures GNU `time` peak resident memory in MiB. Feature rows measure **20 runs after 3 warmups** with `scripts/feature-benchmark.lua`. Cold filesystem caches were not dropped.

## Clean-slate bootstrap (cold zero state)

Starting with empty `~/.cache/nvim`, `~/.local/share/nvim`, and `~/.local/state/nvim` on `nvim ~/Projects/math/src/mathviz/heart.py` in a live PTY:
- **`9.8 s`**: 45 `vim.pack` plugins cloned and `blink.cmp` prebuilt Rust fuzzy `.so` ready
- **`10.6 s`**: `python` Tree-sitter parser built and immediately active (`foldmethod=expr`) in the open buffer
- **`14.4 s`**: All 15 downloaded core Tree-sitter parsers compiled (plus 7 bundled runtime parsers = 22 total) and `.core-bootstrapped` written
- **`25.7–27.18 s`**: `basedpyright` attached (`diags=2`), 14 Mason primary packages installed into `mason/bin` (`basedpyright`, `codelldb`, `debugpy`, `delve`, `gofumpt`, `goimports`, `goimports-reviser`, `golangci-lint`, `gomodifytags`, `gopls`, `iferr`, `impl`, `lua-language-server`, `stylua`), `mason/.primary-bootstrapped` written, and Base46 `rosepine.luac` cached

## 100-run startup and memory results

| Scenario | Config | Min | Mean | Median | P95 | P99 | Max | SD | Peak RSS mean |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Headless empty | Before (`791ebcc` ref) | 56.27 | 63.56 | 60.55 | 79.58 | 82.36 | 82.68 | 6.55 | 18.40 MiB |
| **Headless empty** | **After (final `vim.pack`)** | **15.29** | **19.27** | **16.69** | **26.30** | **26.76** | **37.45** | **4.39** | **12.93 MiB** |
| Headless directory (`.`) | Before (`791ebcc` ref) | 62.91 | 70.64 | 69.77 | 81.68 | 87.86 | 89.70 | 6.06 | 22.36 MiB |
| **Headless directory (`.`)** | **After (final `vim.pack`)** | **34.84** | **42.83** | **42.08** | **50.46** | **56.08** | **57.64** | **5.09** | **16.96 MiB** |
| **Headless `go-hello/main.go`** | **After (final `vim.pack`)** | **76.13** | **83.25** | **80.90** | **96.82** | **101.57** | **102.71** | **6.00** | **21.72 MiB** |
| **Headless `math/heart.py`** | **After (final `vim.pack`)** | **115.03** | **125.60** | **124.12** | **136.60** | **144.16** | **147.33** | **6.81** | **23.35 MiB** |
| TUI empty | Before (`791ebcc` ref) | 68.08 | 74.75 | 72.54 | 82.47 | 94.08 | 96.00 | 5.66 | 20.17 MiB |
| **TUI empty** | **After (final `vim.pack`)** | **22.33** | **27.94** | **27.68** | **33.87** | **35.00** | **36.26** | **4.65** | **16.68 MiB** |
| **TUI directory (`.`)** | **After (final `vim.pack`)** | **39.43** | **48.88** | **49.86** | **56.04** | **58.10** | **66.62** | **5.31** | **21.49 MiB** |
| **TUI `go-hello/main.go`** | **After (final `vim.pack`)** | **83.90** | **91.01** | **89.47** | **98.83** | **106.61** | **112.49** | **5.37** | **38.31 MiB** |
| **TUI `math/heart.py`** | **After (final `vim.pack`)** | **125.84** | **134.65** | **134.25** | **146.59** | **152.78** | **156.85** | **6.91** | **28.21 MiB** |

- **Targets met:** Empty warm headless mean (**19.27 ms**, median **16.69 ms**, P95 **26.30 ms**) meets the **≤ 20 ms** stretch target (`-69.7%` vs `791ebcc` `63.56 ms`). Empty warm TUI mean (**27.94 ms**, P95 **33.87 ms**) beats both the **≤ 30 ms** preferred mean and **≤ 35 ms** P95 targets (`-62.6%` vs `791ebcc` `74.75 ms`). Headless peak RSS dropped **29.7%** (`18.40 → 12.93 MiB`), and `nvim .` TUI launches cleanly without `v:errmsg`.
- **Clean-slate bootstrap & Mason stay `0 ms` on warm boots:** `core.toolchain` and `mason.nvim` remain completely unloaded on empty warm startups (`scripts/verify-overhaul.lua`).

## Current worktree recheck

On the same Neovim nightly, 100 warm runs produced the following results. Directory runs opened this configuration checkout with `nvim .`.

| Scenario | Mean startup | P95 startup | Mean peak RSS |
| --- | ---: | ---: | ---: |
| Headless empty | 21.25 ms | 27.48 ms | 12.75 MiB |
| Headless directory | 43.60 ms | 50.45 ms | 16.74 MiB |
| TUI empty | 29.85 ms | 36.60 ms | 15.98 MiB |
| TUI directory | 51.02 ms | 57.65 ms | 21.69 MiB |

The empty headless run met both preferred startup targets and missed the 20 ms stretch mean. The empty TUI mean met the 30 ms target, while its P95 ran 1.60 ms above the 35 ms target. Separate 20-run first-use checks measured Oil at 40.39 ms mean and 45.33 ms P95, the picker at 18.06 ms mean and 19.68 ms P95, and statusline evaluation at 0.97 µs mean and 1.00 µs P95.

The startup profile showed the distribution's fzf Vim integration taking 2.05 ms in one headless trace. With Snacks already providing editor pickers, `init.lua` skips that integration. In two consecutive 100-run empty TUI samples, startup went from **30.74 ms mean and 35.79 ms P95** to **29.57 ms mean and 34.05 ms P95**. This change removes the distribution-provided `:FZF` command. The shell executable and its shell integrations remain available.

The final acceptance sample on the installed Neovim nightly measured **17.61 ms mean and 24.29 ms P95** for empty headless startup and **25.95 ms mean and 32.69 ms P95** for empty TUI startup. Both samples used 100 measured launches after five warmups. Mean peak RSS was **12.62 MiB** headless and **15.83 MiB** in the TUI. Opening a Go source file directly in the fixture project measured **72.38 ms mean and 82.02 ms P95** with the final idle preload in place.

### LSP startup and Blink initialization

The first source-file profile attributed about 10 ms to loading Blink from LSP setup. Neovim now advertises the same completion capabilities before initializing the UI. In 100 warm TUI launches per scenario, Go source startup went from **91.79 ms mean and 101.45 ms P95** to **71.65 ms and 78.62 ms**. Python source startup went from **133.99 ms mean and 143.65 ms P95** to **116.99 ms and 129.00 ms**.

With gopls warmed and Blink cold, the headless first-completion mean rose from **61.94 ms** to **76.29 ms** over 20 runs per configuration. In the interactive UI, Blink now initializes at the first `SafeState` with a completion-capable server on the active buffer. A native TUI check observed Blink ready before Insert, then displayed and accepted the first Go candidate. The first Insert or command-line input can still initialize Blink when the editor has had no chance to preload it.

### First source-file read

The first regular file open used to load nvim-lint, indent-blankline and todo-comments during `BufReadPost`. The package loader replayed that event, running existing read hooks twice. Loading those plugins during `BufReadPre` makes their handlers available for the first natural event. The smoke test counts one read callback and checks indent guides, TODO highlights and Ruff’s first-read diagnostic when Ruff is installed. New named files initialize lint on `BufNewFile`. A fresh Python buffer also received a Ruff diagnostic on its first save.

Each row comes from 100 warm native TUI launches after five warmups. The copies used the same plugin revisions and existing data. Run `python3 scripts/benchmark.py --ui --rss --cwd /path/to/project /path/to/project/source.file` to reproduce the measurement.

| File and plugin load event | Mean startup | P95 startup | Mean wall | Mean peak RSS |
| --- | ---: | ---: | ---: | ---: |
| Python `heart.py`, `BufReadPost` | 138.57 ms | 147.65 ms | 221.23 ms | 28.28 MiB |
| Python `heart.py`, `BufReadPre` | 138.01 ms | 145.90 ms | 217.94 ms | 27.80 MiB |
| Go `main.go`, `BufReadPost` | 99.90 ms | 107.04 ms | 170.18 ms | 25.92 MiB |
| Go `main.go`, `BufReadPre` | 98.52 ms | 107.23 ms | 168.55 ms | 25.91 MiB |

The benchmark shows a small change in startup time. The verified improvement is that opening the first file runs existing read hooks once.

### First filetype setup

The loader now replays only the augroups declared by a newly loaded filetype plugin. Existing user `FileType` hooks ran once in the Go, Python, Rust, C++ and CSS fixtures. The tests also covered first-buffer LSP, Go generators, comment settings and color highlighting.

Two isolated copies shared the same plugin revisions and data. The baseline copy omitted the `filetype_replay` declarations, which restores full-event replay. Each row uses 100 warm native TUI launches after five warmups.

| File and replay scope | Mean startup | P95 startup | Mean wall |
| --- | ---: | ---: | ---: |
| Python `heart.py`, full event | 137.81 ms | 147.75 ms | 217.18 ms |
| Python `heart.py`, declared groups | 135.84 ms | 145.31 ms | 213.61 ms |
| Go `main.go`, full event | 98.97 ms | 106.70 ms | 169.38 ms |
| Go `main.go`, declared groups | 92.44 ms | 100.70 ms | 162.22 ms |

## Process wall time (ms)

| Scenario | Mean wall | P95 wall |
| --- | ---: | ---: |
| Headless empty | **23.97** | **32.10** |
| Headless `.` | **49.07** | **60.69** |
| Headless `go-hello/main.go` | **132.34** | **147.85** |
| Headless `math/heart.py` | **182.88** | **198.01** |
| TUI empty | **60.20** | **84.84** |
| TUI `.` | **103.50** | **114.03** |
| TUI `go-hello/main.go` | **184.96** | **198.06** |
| TUI `math/heart.py` | **235.18** | **249.75** |

## First-use feature latency (20 runs, 3 warmups)

Measured against the clean-bootstrapped environment (`go-hello/main.go` for LSP):

| Operation | Unit | Min | Mean | Median | P95 | P99 | Max | SD |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Oil first directory entry | ms | 34.41 | 39.46 | 40.24 | 44.40 | 45.19 | 45.19 | 3.08 |
| Snacks file picker first item | ms | 15.23 | 17.43 | 17.54 | 19.68 | 19.85 | 19.85 | 1.40 |
| First LSP attach (`gopls`) | ms | 25.12 | 33.10 | 27.46 | 71.27 | 72.17 | 72.17 | 13.67 |
| DAP View open (`:DapViewOpen`) | ms | 85.01 | 96.29 | 95.30 | 104.58 | 106.11 | 106.11 | 5.61 |
| Statusline eval (500 cursor moves) | µs | 1.00 | 1.01 | 1.00 | 1.10 | 1.10 | 1.10 | 0.03 |

The current `python3 scripts/benchmark.py --feature completion` probe times a real `i` keystroke in an empty headless buffer until Blink has installed its Insert-mode mappings. In 20 runs after three warmups, the configured Rust-preferred setup averaged **52.54 ms** (P95 **55.43 ms**). An isolated configuration copy using Blink’s Lua matcher averaged **41.73 ms** (P95 **43.68 ms**). These figures measure setup latency. The typed Go completion probe below measures time until candidates appear.

### First LSP completion result

Run `python3 scripts/benchmark.py --feature completion-result --runs 20 --warmups 3` to measure the first Go LSP result in the Blink menu. The harness creates a temporary module, waits for gopls to attach, then submits Insert entry and the prefix `squ` in one input batch. It records when the menu shows the actual gopls result `square`. This includes LSP response time and polling at 10 ms intervals. A 20-run sample was **165.07 ms mean**, **165.03 ms median**, and **179.76 ms P95**. The mean split was **10.43 ms** from input to completion request, **143.25 ms** from request to the callback carrying the candidate, and **11.39 ms** from that callback to observing the candidate in the menu. The last interval includes the 10 ms polling cadence. Editor startup and LSP attachment are recorded separately by their respective probes.

Add `--warm-completion-server` to send an untimed completion request before typing. In 20 runs, the warmed first result averaged **61.82 ms** (P95 **70.78 ms**). The mean gopls round trip fell to **39.29 ms** while the input-to-request and reply-to-menu phases averaged **10.14 ms** and **12.39 ms**. The warmup runs before the startup marker in this mode, so use the dedicated startup benchmark for launch timing.

### Completion ranking

Run `python3 scripts/benchmark.py --feature completion-ranking --runs 20 --warmups 3` from the configuration root. For the Lua comparison, copy `init.lua`, `colors/`, `lua/`, and `nvim-pack-lock.json` to an isolated `<config-home>/nvim/`, set `fuzzy.implementation = "lua"` in that copy of `lua/plugins/completion.lua`, and pass `--config-home <config-home>`. The harness reports the backend Blink actually initialized.

Each process ranks 1,024 synthetic LSP and buffer candidates using eight queries. It warms the provider cache once, uses a temporary frecency database, and averages 200 ranking calls. The statistics below describe those per-process averages. The timed calls include candidate matching and sorting. LSP requests and menu rendering are outside this measurement.

| Backend | Mean per call | P95 of run averages |
| --- | ---: | ---: |
| Rust | 0.36 ms | 0.37 ms |
| Lua | 0.23 ms | 0.24 ms |

Both backends ranked the expected prefix first in this fixture. The configuration still prefers Rust for typo tolerance, nearby-word boosts, and ranking based on previously accepted suggestions. The Lua matcher remains available as a fallback.

## Root causes eliminated

1. **Plugin manager overhead & bootstrap script**: Replaced `lazy.nvim` + `scripts/bootstrap.sh` with Neovim 0.13's `vim.pack` (`lua/core/pack.lua`) using `load = function` deferred loading, static `require("plugins")`, gated `after/plugin` globbing, and a `vim.loader`-backed `package.loaders` fallback so warm startups keep plugins unloaded until triggered.
2. **Base46 runtime compilation (`11–15 ms`)**: Compiled active integrations and unified IDE highlights once into `stdpath("cache")/base46/<theme>.luac`; warm launches skip loading `base46` completely.
3. **Synchronous startup work**: Deferred `vim.opt.clipboard` via `vim.schedule`, defaulted `foldmethod = "manual"` (with direct Lua `vim.treesitter.foldexpr` / `vim.lsp.foldexpr` functions), deduplicated `PATH`, disabled unused built-in runtime plugins (`gzip`, `matchit`, `matchparen`, `netrw`, `rplugin`, `spellfile`, `tarPlugin`, `tutor`, `2html`, `zip`, `dir`, `net`), exposed `nvim.undotree`/`nvim.difftool`/`cfilter` lazily, and kept `mason.nvim`/`core.toolchain` unloaded until needed.
4. **LSP, lint & UI overhead**: Replaced `mason-lspconfig`, `noice.nvim`, `nvim-notify`, and `vim-illuminate` with native `vim.lsp`, `snacks.notifier`, and LSP `DocumentHighlight`; separated secondary LSP server activation from missing host binaries (`:checkhealth vim.lsp` shows zero warnings); cached `vim.b.ide_harpoon_index` and `vim.b.ide_python_venv` out of `evil-lualine` redraws.

## Reproduce and verify

```sh
# 100-run startup & RSS benchmark (repeat with --ui, ., main.go, heart.py)
python3 scripts/benchmark.py --runs 100 --warmups 5 --rss
python3 scripts/benchmark.py --ui --runs 100 --warmups 5 --rss

# Verification suites
./scripts/check.sh                   # Optional TypeScript checks described below
./scripts/check-overhaul.sh
./scripts/check-languages.sh         # Go, Python, Rust, C/C++ LSP, Blink, builds, Neotest
./scripts/check-debug.sh             # Delve, debugpy, CodeLLDB, test debugging, attach, core dump
```

The project suite also exercises pytest, CMake presets, CTest, and live GoogleTest debugging. To reproduce it, put CMake and Ninja on `PATH`, point `PYTEST_VENV` at a virtual environment containing pytest, and point `GTEST_SOURCE` at the root of a GoogleTest source checkout. The following invocation passed with pytest 9.2.0 and GoogleTest v1.17.0.

```sh
PYTEST_VENV=/path/to/pytest-venv GTEST_SOURCE=/path/to/googletest ./scripts/check-projects.sh
```

Put `terraform` and `terraform-ls` on `PATH` and run `NVIM_SMOKE_TERRAFORM=1 ./scripts/check.sh` to exercise the Random provider schema. The test initializes a temporary module with the backend disabled, accepts a provider-specific field in Blink, formats the file on save, and jumps to a validation error in the nested source file. This passed with Terraform 1.13.5, terraform-ls 0.39.1, and Random 3.7.2. A Terraform CLI configuration with a filesystem mirror also works for an offline run.

All five smoke suites passed on Neovim 0.13 nightly. Temporary tool directories enabled the optional TypeScript Oil rename, Compose completion and undo, JSON task schema, local OpenShift schema, Ansible workspace, and Helm navigation checks. The project suite also passed pytest, CMake/Ninja, and live GoogleTest debugging. The Base46 smoke check verified highlight links and the evil-lualine palette across 98 themes.

`check-overhaul.sh` runs a stdio LSP fixture that verifies local and hoisted Node server lookup, standalone Git project isolation, client reuse, and `PATH` fallback. A project-installed Compose server also passed the Blink snippet and undo check without its binary on `PATH`.

Set `NVIM_SMOKE_TSC_BIN` to the absolute path to a TypeScript 7 `tsc` and run `./scripts/check.sh` to verify member completion in Blink and the Oil rename workflow. Set `NVIM_SMOKE_OIL_LSP=1` with `typescript-language-server` and TypeScript 5 or 6 on `PATH` to verify both workflows with the legacy server. The stdio fixtures also check that both servers can coexist across workspaces, reuse a client for JavaScript and TypeScript in the same workspace, and respect nested Deno roots.

In four cold legacy TypeScript editor sessions, the LSP returned an empty completion list while loading the project. Blink retried the unchanged prefix when initialization finished, displayed the imported member, and accepted it with Ctrl-y. TypeScript 7 member completion also passed in the native terminal UI.

The Go overlap check in `check-languages.sh` waits for a live result from a still-running package, then withholds live output from a second package. It verifies that the second package still reports its passing subtest and independent parent failure, and that the first package publishes its own result when released.

The same suite delays a write in Neotest's integrated process capture. The first chunk previously reached disk before the remaining chunks were written in reverse order. With ordered writes, all 14 numbered chunks reached disk in arrival order. The Go test scope fixture passed in 20 additional runs with up to six editor sessions running concurrently.

The editor suite passed with Fish 4.9.3 and SQLFluff 4.5.0. It checked the Fish diagnostic location in unsaved text, formatting on save, and diagnostic clearing. SQL checks covered nested configuration, `.sqlfluffignore`, an invalid dialect, and tool selection from a project environment. Separate runs verified project-local Jinja macros and ordinary editing with Fish and SQLFluff unavailable.

## Known limitations

- Native `gdb -i dap` requires GDB 14+; systems with older GDB require CodeLLDB for C/C++/Rust debugging and CodeLLDB remains required for core-dump attach (`target create -c`).
- First launch on an empty data/cache directory compiles Base46 `.luac` once (~10–15 ms) and runs background provisioning for plugins, core Treesitter parsers, `blink.cmp` `.so`, and missing primary Mason tools (~27 s wall time once) before steady-state sub-30 ms TUI startups.
- `:checkhealth vim.deprecated` passes after the editor plugins initialize, including Bufferline and Base46 theme changes. Across 89 processes in the five smoke suites, Neovim reported older URI helpers from Snacks, go.nvim, rustaceanvim and the DAP plugins, plus `vim.treesitter.get_captures_at_pos()` from Gitsigns and todo-comments. All five suites passed. The reported removal target for these APIs is Neovim 0.15. [Neovim deprecation reference](https://github.com/neovim/neovim/blob/master/runtime/doc/deprecated.txt)
- On cold Rust workspaces, upstream `rustaceanvim.neotest` relies on `rust-analyzer`'s `experimental/runnables`; the adapter wrapper waits cleanly while sysroot indexing finishes rather than failing test discovery.

## Terminal UI verification

Open a source file in your usual terminal and observe the mode at the left end of the statusline. Enter Insert, Visual and Replace modes, then open a shell with `Ctrl-/`. The label should follow the active mode, including Terminal. Press `Esc Esc` to check the transition back to Normal. Repeat with `NVIM_PLAIN_ICONS=1 nvim <file>` if your terminal lacks a Nerd Font. Both icon settings passed this check in a native Neovim TUI in tmux. The 20-run headless statusline probe with the mode label averaged **1.03 µs** per iteration at **1.20 µs** P95.

At 152 columns, a vertical split preserves project and LSP context in the global statusline. At 64 columns, a long filename gives up space while the mode, Harpoon index, diagnostics, and build and test states stay visible. A 20-run cursor-movement probe measured **0.99 µs** mean per iteration before the layout change and **1.07 µs** after. In a 64-column terminal with two splits, Blink displayed the wrapped Go documentation and accepted the completion. Diagnostic navigation and Oil passed in the same session, with both Nerd Font icons and plain labels.

To assess completion in your own projects, type a known member or function prefix, move the selection with `Ctrl-j/k`, read the documentation, and accept with `Ctrl-y`. In a second attempt, press Enter before selecting a suggestion and verify that it creates a newline. Try an importable symbol and a relative path as well. These checks exercise ranking and key timing with your real project dependencies and terminal key handling.

A native TUI session in tmux exercised Python from edit through test debugging. Basedpyright reported an unresolved call, Blink completed the imported function without changing its arguments, Ruff formatted it on save, and `Space c R` ran the script in the project environment. `Space t t` passed the nearest pytest test and left the source in Normal mode. `F9` and `Space t d` stopped at the assertion, DAP View showed a local watch, `F10` advanced to the next assertion, and `Space d t` closed the debug session and view.

The native C++ session completed and formatted a call after a clangd diagnostic, ran the CMake build and CTest task, and verified the program's output in the terminal. `F5` opened the launch picker. Selecting **Launch Binary (Smart Picker)** used the discovered CMake executable. The session stopped at the breakpoint, showed the expected local value in DAP View, stepped once, and closed cleanly.

For a C++ file opened before its first CMake configure, a compiler-defined member appeared in Blink about 80–340 ms after observing `BUILD OK` in two rounds of native TUI runs. The runs covered a custom preset directory, the default build directory and a cold Debug build. A comparison with the automatic restart disabled still showed the fallback members 2.5 seconds after configure. The project smoke test also checks reattachment for two open files and preserves the clangd client in a separate project.

Native Go and Rust sessions also recovered an unresolved call with Blink, preserved its arguments, formatted on save and cleared the diagnostic. Both used the build and run mappings, passed the nearest test with `Space t t`, and stayed in Normal mode. `Space t d` debugged the selected test with Delve or CodeLLDB. Both sessions verified a local watch, a step to the next line, and a clean exit from DAP View.

## Completion input follow-up

The editor smoke test verifies literal `J`, `K`, `<` and `>` in snippet placeholders and literal `jk` in picker prompts. It also checks counted diagnostic jumps, named-register paste on the final line, block replacement and dot repeat. In the native TUI, function-key expansion entered Select mode, `J` and `>` replaced the two placeholders, and typing `jk` in the file picker found the matching file.

The primary-language LSP fixtures also verify that Find References returns the declaration and call in Go, Python, Rust, and C++. The Go fixture checks that both Snacks symbol pickers find the declaration and that the buffer-local inlay-hint binding disables and restores hints.

The Go fixture types `squ` in Insert mode and waits for gopls and a local buffer word to appear together. Blink allows LSP and filesystem results to join the menu asynchronously. In one observed run the first menu appeared after 48.9 ms, and both LSP and buffer results were present after 163.6 ms. A separate run holds gopls responses until a buffer word appears and is selected, then verifies that the late LSP result preserves the selection and that Ctrl-y inserts the selected word. The test checks that the LSP result ranks first, `Ctrl-y` accepts it, and `Enter` inserts a newline when the menu has no selection. These timings cover typed input to the Blink menu in headless Neovim. The editor smoke suite also drives command-line and Select-mode input. It verifies that Enter runs the typed command when the menu is unselected, Ctrl-y inserts a file candidate, Tab and Shift-Tab move between snippet placeholders, and bracket pairing still works afterward. The Go fixture separately checks the documentation preview on selection and signature help after accepting a function. The documentation probe also passed in the native TUI under tmux. The native TUI also received Ctrl-Space through tmux, selected the first Go result, showed its documentation, and hid the documentation on the next press while keeping the menu open. A read of the live buffer confirmed that the typed prefix remained unchanged. The headless probe additionally switches between dark and light Base46 themes with the Blink menu and documentation open, then verifies the updated border color and preserved selection.

Python, Rust, and C++ fixtures also type `squ` in an existing call, select the LSP result from Blink's menu with Ctrl-j, and accept it with Ctrl-y. Each check verifies that the original argument list survives. After a completion preflight and Insert-mode setup, one headless suite run observed the LSP item after 112.2 ms with basedpyright, 272.4 ms with rust-analyzer, and 55.0 ms with clangd. These observations exclude server startup and initial indexing. The Rust fixture waits for rust-analyzer's workspace-ready notification because a cold server returned an empty completion response during workspace loading even after resolving the symbol's definition.

The Go fixture also accepts a completion in the middle of an existing identifier. It replaces `squoldName(2)` with `square(2)`, then checks that one undo restores the typed text. All four language fixtures compare the entire source line after acceptance and check undo.

The acceptance tests also delay completion resolution, then switch buffers or continue typing before delivery. Blink drops the stale edit on both the reply and timeout paths. The check verifies both buffers and confirms that Blink emits no acceptance event. The guard wraps the pinned Blink release's execution step so that ordinary completion can still resolve auto-imports. [Upstream wrong-buffer report](https://github.com/saghen/blink.cmp/issues/2655)

Delayed automatic parentheses now listen only for tokens from the original buffer and language server. Switching buffers or typing a pair before the token arrives preserves both buffers as they are. In the native TUI, a live gopls function token added one pair after accepting a suggestion without a function kind. One undo restored the typed prefix.

The language suite also negotiates UTF-8, UTF-16 and UTF-32 with a local LSP fixture. It types a multibyte prefix after the completion list is cached, confirms no additional completion request was sent, and checks the full line after acceptance and undo. The pinned Blink release needs a local offset correction for this case. [Upstream report](https://github.com/saghen/blink.cmp/issues/2650)

On Neovim `0.13.0-dev+2226-73d86db043`, 100 warm empty-buffer launches after five warmups averaged **18.43 ms** headless (P95 **25.41 ms**) and **27.47 ms** in the native TUI (P95 **34.05 ms**). The TUI numbers describe Neovim’s startup marker. Its process wall time, which also includes terminal negotiation and exit, averaged **58.26 ms**. Mean peak RSS was **12.59 MiB** headless and **15.96 MiB** in the TUI.

Ten first-input Go runs on the same build averaged **160.35 ms** to the first LSP result, with **138.65 ms** spent waiting for gopls. Sending one untimed request first reduced the mean to **62.62 ms**, including a **37.80 ms** gopls round trip. Input-to-request took about **10 ms** in both samples.

## Navigation and session follow-up

Run `python3 scripts/benchmark.py --feature harpoon --runs 20 --warmups 3` to measure warm marked-file navigation. The probe opens two marked buffers in a temporary project, validates both indexed mappings and their statusline marks, then alternates `Space h 1` and `Space h 2` for 100 jumps. It measures mapping dispatch and synchronous buffer-switch work in headless Neovim. The mean was **0.41 ms per jump** and the P95 of per-run averages was **0.44 ms**. Terminal redraw and cold file reads are outside this measurement.

The navigation smoke test checks Harpoon badge isolation across two loaded projects, scope selection from an Oil tab and a project terminal, and reorder through the quick menu. The restart fixture restores both file splits through Persistence and verifies the saved Harpoon order.

The project picker smoke test discovers non-Git projects from open buffers, recent files and manifests in a search directory. It verifies both the file-picker fallback and session restoration, including Harpoon marks, unsaved edits in two windows and a buffer-local working directory. In the native TUI, `Space p p` and Enter restored both windows of a saved Cargo project from a Go project with an unsaved buffer.

The Oil fixture creates a hidden file and directory, copies a marked file, and verifies the source mark remains intact. It checks hidden-file toggling, copied file contents in the preview, and the resulting horizontal and vertical split layouts. On Linux it also verifies relative symlink detection and checks that a confirmed deletion puts the original contents in the isolated fixture trash.

In a native TUI running in a 140×35 tmux pane, Enter moved focus into the diff preview in both Git commit history and file history. The fixture stayed on its original branch and retained its unstaged file contents.
