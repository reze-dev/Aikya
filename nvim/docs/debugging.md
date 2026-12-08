# Debugging

Open a source buffer, set a breakpoint with `F9` (`Space d b`), and start with `F5` (`Space d c`). DAP View (`1.3.0`) opens automatically with winbar controls and sections for `scopes`, `watches`, `breakpoints`, `threads`, `exceptions`, `repl` and `console`. The statusline shows `DEBUG` while an initialized session is active. Use `Space d e` to watch an expression, `Space d w` for hover inspection, `:DapViewWatch` to add a watch directly, and `Space d R` (`:DapToggleRepl`) for the REPL.

| Language | Launch capabilities | Adapter & fallback |
| --- | --- | --- |
| Go | Package, current file, package with arguments, test, test package, local process attach | `dlv` from `PATH` or Mason (`delve`) |
| Python | Active script, project configurations, `Space t d` for `pytest`, remote attach | `debugpy-adapter` from `PATH`/Mason, then the selected interpreter with `python -m debugpy.adapter`, then `uv run --no-sync --with debugpy`. An absolute script path or a script path relative to the launch configuration’s `cwd` determines the project interpreter even if another buffer is active. Module launches use the project containing the configured `cwd`. An explicit interpreter in the launch configuration takes precedence. |
| Rust | Smart binary picker, with arguments, process attach, Cargo debuggables (`Space r D`), `Space t d` test debug | CodeLLDB primary; native `gdb -q --interpreter=dap` (`gdb` config & fallback when CodeLLDB absent) |
| C / C++ / Zig | Smart binary picker, with arguments, process attach, **Load Core Dump** (CodeLLDB), `Space t d` GoogleTest | CodeLLDB primary; native `gdb -q --interpreter=dap` (`Launch Binary (GDB)` when GDB 14+ available, automatic primary fallback if CodeLLDB absent) |

Choose **Load Core Dump** from a C, C++ or Rust buffer with CodeLLDB installed and enter the core dump file path. Interactive prompts (`Breakpoint condition`, `Arguments`, `Path to core dump`, `Path to executable`) use `Snacks.input` asynchronously inside the UI and fall back cleanly to `vim.fn.input` in headless test harnesses.

The executable and core dump prompts resolve relative paths from the source buffer’s project root. You can also enter an absolute path.

Project configurations in `<project_root>/.vscode/launch.json` load automatically even when Neovim's working directory is a subdirectory. In those configurations, `${workspaceFolder}` and `${workspaceFolderBasename}` refer to the project that owns the launch file. Supported adapter types include `python`, `debugpy`, `go`, `delve`, `codelldb`, `lldb` and `gdb`. A Python launch defaults to the project root’s `.env`. Set `envFile` explicitly in the launch configuration to choose a different file.

## Verification

- Run `scripts/check-debug.sh` to execute Delve (Go), debugpy (Python), CodeLLDB (C & Rust), Neotest Go/Rust test debugging, live process attach/detach and core-dump evaluation (`value == 41`). The Python fixture checks that a logpoint prints both loop values, a conditional breakpoint stops only on the matching iteration, and `Space d C` runs to the selected line.
- Run `scripts/check-overhaul.sh` to verify native `gdb -i dap` launch, breakpoint hit, local variable evaluation (`x`), step over, and clean session termination on a compiled C binary.
- Use `:DapShowLog` and `:checkhealth ide` to diagnose adapter path or target-permission issues (such as `ptrace_scope` restrictions on attach).
