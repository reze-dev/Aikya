# Project workflows

Use `Space t p` to run the tests under the current file's directory, or under the nearest Cargo manifest for Rust. Use `Space t a` for the project test scope. Both actions send results to Neotest's summary, output, and failure navigation. The statusline reports the test result for the current file, including when a project-wide run has both passing and failing files. When a task and a failed test each publish quickfix entries, use `:colder` and `:cnewer` to move between their lists.

Background test output leaves the source buffer in its current mode. Interactive project shells open ready for input. The terminal opened by `:Run` starts in Normal mode so you can read or navigate program output.

Concurrent tests in different files keep independent statusline results. If two scopes cover the same file, its statusline follows the more recently started run. Neotest streams available Go results while tests run and uses the complete output for the final results and quickfix entries.

## Go

Place the cursor inside a package-level type and use `Space G i` to generate interface methods. Enter a qualified interface such as `io.Reader`. The methods are inserted after the type declaration and stay in the buffer until you save.

Open any package in a `go.mod` module or `go.work` workspace. `gopls` owns completion, diagnostics, go-to-implementation (`gri`), and import organization; Conform formats with `goimports` followed by `gofumpt` or `gofmt`. Run `Space G l` or `:Lint` to check the saved Go package with `golangci-lint`. Both use the active build tags and publish diagnostics in the current buffer.

`Space G c` runs coverage for the current package with the active Go build tags. The percentage is available in `:copen`; `:BuildStop` cancels the run.

Run `:GoBuildTags tag1,tag2` (or clear with `:GoBuildTags clear`) to set tags for the active Go module or workspace. Active tags propagate into `gopls` (`-tags=...`), `:Build`, `:Run`, Neotest runs, and Delve launches. Neotest also uses the selected tag when matching test files to Go packages. `:Run` executes `go run .` from the buffer's package directory. Use `Space t t`, `t f`, `t a` for `neotest-golang`, and Delve (`F5` or `Space t d`) for package/file/test debugging.

## Python

Use `Space l p` in a Python buffer to pick the project's interpreter, or enter `:PythonInterpreter /path/to/venv/bin/python`. Basedpyright updates dependency completions in the current session. The same selection applies to `:Run`, pytest and debugging. In a wide window the statusline shows `py:<venv>` for the selected virtual environment, including one outside the project.

Use `:PythonInterpreter` to see the full path. Automatic discovery checks `UV_PROJECT_ENVIRONMENT`, the project's `.venv` and `venv`, the uv workspace's `.venv`, `VIRTUAL_ENV`, then system `python3`. Relative `UV_PROJECT_ENVIRONMENT` paths resolve from the uv workspace root.

- `:PythonInterpreter!` clears the current project's explicit selection, reruns environment discovery, and updates the attached Basedpyright client. Use it after replacing or moving a selected virtual environment.
- `:Run [args...]` runs the active script with arguments.
- `:Run -m <module> [args...]` executes a package module (`python -m <module> ...`) from project root.
- Ruff handles formatting (`ruff_format`), import organization (`ruff_organize_imports`), and supplemental linting separately from Basedpyright type checks, resolving the executable via `.venv/bin/ruff` -> `PATH` -> `mason/bin/ruff`.
- Debugging launches the target with its selected interpreter. For the adapter, Neovim first looks for `debugpy-adapter` on its PATH (including Mason). It then tries `python -m debugpy.adapter` in the selected environment and finally `uv run --no-sync --with debugpy python -m debugpy.adapter`.

## Rust

Rustaceanvim owns a single `rust-analyzer` client, Cargo workspace root detection (`core.project.root`), Clippy diagnostics, inlay hints, macro expansion (`Space r e`), Cargo runnables/testables/debuggables (`Space r r/t/D`), and `docs.rs` links (`Space r O`). `:Build` (`cargo build`), `:Build debug`, `:Build release`, `:Build check`, and `:Build clippy` execute asynchronously and route compiler errors to quickfix. Pass Cargo options directly with commands such as `:Build --features serde`, `:Build check --all-features`, and `:Build clippy --workspace`.

`:Run` launches Cargo from the nearest crate manifest. Pass application arguments with `:Run --verbose` or `:Run -- --verbose`. To pass options to Cargo itself, put them before the separator, as in `:Run --features serde -- --verbose`.

`lua/plugins/testing.lua` wraps `rustaceanvim.neotest.discover_positions` so transient empty responses while `rust-analyzer` reloads sysroot metadata (`Fetching`, `Roots Scanned`, `Building CrateGraph`, `Indexing`) retry briefly in `nio` rather than poisoning Neotest's tree cache with `parse_tree({})`.

## C, C++ and Zig

clangd reads project-specific compiler flags from a compilation database, `compile_flags.txt`, or `.clangd`. Without project flags, it uses fallback settings.
- **CMake:** `:Build configure [preset]` creates `build/` with `-DCMAKE_EXPORT_COMPILE_COMMANDS=ON -DCMAKE_BUILD_TYPE=Debug` (selecting `-G Ninja` automatically when `ninja` is available) or runs `cmake --preset <preset>`. `:Build`, `:Build debug`, `:Build release`, and `:Build preset [name]` (with `vim.ui.select` when omitted) build targets asynchronously. Debug and Release use `build/debug` and `build/release` by default and automatically configure a missing tree before building it. Set `b:cmake_build_dir` to use a custom build tree. After `:Build configure <preset>`, plain `:Build` and executable discovery use the build tree reported by CMake, including a custom `binaryDir`. Preset configuration requests a compilation database by default and respects the preset’s own export setting. When a configure exports a database in a custom tree, Neovim can link it at the project root for clangd and rediscover the tree after restart. Existing databases and root-level `compile_flags.txt` take precedence.
- **Make and Ninja** run the default target with `:Build`. Pass project-defined targets with `:Build <target> [target...]`.
- A configure that makes the first compilation database available restarts the clangd clients serving that project. Open source buffers reattach, and Blink can retry an empty completion query if you start typing before the server is ready. Subsequent changes to an existing database use clangd’s normal revalidation. [clangd compilation command discovery](https://clangd.llvm.org/design/compile-commands)
- **Zig** uses `zig build` for `:Build` and `:Build debug`, and selects `ReleaseSafe` for `:Build release`.
- **Execution:** `:Run` auto-discovers built project executables, runs a single binary immediately or prompts via `vim.ui.select`, and accepts `:Run path/to/exe [args...]`. Command-line completion suggests project-relative executable paths from the same discovery used by the run and DAP pickers. CMake discovery checks nested output directories in recognized build trees and skips CMake’s internal and dependency directories.
- **Debugging & Tests:** CodeLLDB is primary (including **Load Core Dump**), with native `gdb -q --interpreter=dap` (`Launch Binary (GDB)`) as an explicit configuration and automatic primary fallback. `Space t t`/`t f` run `neotest-gtest` once executables are linked (`:ConfigureGtestAll` / `:ConfigureGtest`).

## Infrastructure and platform tooling

`lua/languages/infrastructure.lua` routes files without `.env` overrides or duplicate YAML LSP attachment:
- Dedicated filetypes: `systemd` (`.service`, `.socket`, `.timer`, `.target`, `.mount`, `.automount`, `.swap`, `.path`, `.slice`, `.scope`, `.container`, `/systemd/*.conf`), `dockerfile` (`Dockerfile*`, `Containerfile*`), `gitconfig` (`.gitconfig`, `git/config`), `terraform` (`.tf`), `terraform-vars` (`.tfvars`), `hcl` (`docker-bake.hcl`), `groovy` (`Jenkinsfile`). Terraform language tooling runs on `.tf` and `.tfvars` buffers.
- Run `terraform init` in the module directory to install its providers and make their schemas available to `terraform-ls`. From a saved `.tf` buffer, `:Build validate` runs in that file’s module directory and puts its diagnostics in quickfix. Format-on-save uses `terraform fmt`.
- YAML separation: `yaml.docker-compose`, `helm` (`Chart.yaml` `templates/`), `yaml.helm-values` (`Chart.yaml` `values*.yaml`), `yaml.ansible` (`ansible.cfg`, `.ansible-lint`, `roles`, `group_vars`, `host_vars`), and plain `yaml` (`k8s`/`kubernetes` Kubernetes schemas + SchemaStore + GitHub Actions/GitLab CI). `yamlls` runs exclusively on plain `yaml` buffers, leaving Ansible, Helm, and Compose to their dedicated servers.
- The Ansible language server uses the same workspace markers as filetype detection. A playbook and its role tasks share the project workspace even when the project relies on a `roles/` directory without an `ansible.cfg`.
- For an OpenShift resource, put a schema for the project’s API version next to the manifest and add `# yaml-language-server: $schema=./route.schema.json` at the top. The path is relative to the manifest. [YAML language server schema associations](https://github.com/redhat-developer/yaml-language-server#associating-schemas)

Fish checks buffer text for syntax errors, including unsaved edits. `fish_indent` handles formatting on save and through `:Format`. [Fish command options](https://fishshell.com/docs/current/cmds/fish.html)

Set the project dialect in `.sqlfluff` or the project's SQLFluff settings in `pyproject.toml`. SQLFluff linting and formatting use the edited file's path for nested settings and `.sqlfluffignore`, while taking the tool from a project Python environment when available. `:checkhealth ide` opened from a SQL file reports the selected executable. [SQLFluff configuration](https://docs.sqlfluff.com/en/stable/configuration/) [SQLFluff lint options](https://docs.sqlfluff.com/en/stable/reference/cli/lint.html)

## JavaScript and TypeScript

Open a file in a Node project after installing its dependencies. TypeScript 7 and later use the workspace's native `tsc` language server. Older projects use `typescript-language-server` with their TypeScript installation. Both provide Blink completion and update imports when you rename a source file in Oil. [TypeScript 7 release](https://devblogs.microsoft.com/typescript/announcing-typescript-7-0/) [TypeScript Language Server](https://github.com/typescript-language-server/typescript-language-server)

## Tasks and themes

- Define project tasks as JSON argument vectors in `<project_root>/.nvim-tasks.json`. Run them with `:Task <name>` (tab-completed) or `Space c k` (`:Tasks` picker). On Unix, `:BuildStop` signals the current job's process group and waits one second before force-stopping a group that is still running. You can open the picker from a subdirectory of a task-only project. The selected task runs in the project where the picker opened.
- `evil-lualine` renders per-project `BUILD` / `BUILD OK` / `BUILD FAILED` and `TEST` / `TEST OK` / `TEST FAILED` / `TEST SKIPPED` indicators, `H:<n>` Harpoon slot, LSP progress, and context labels (`OIL`, `TERM`, `DAP`, `QUICKFIX`, `HELP`).
- Use `Space u t` (`:NvChadTheme`) to live-preview Base46 themes (restoring the previous theme cleanly on `<Esc>`) or `:Base46Compile` to recompile `.luac` caches.
