# D–F. Integration and workflow analysis

The target workflow uses the current worktree, Origin Pane, and explicit user actions. A preview can read local data. A remote read needs a selected target.

## D. Integration matrix

Cost is the estimated implementation effort in engineer days. Costs overlap when rows use the same adapter.

| Applications | Current interface and context | Required change, failure behavior, and owner | Benefit and cost |
|---|---|---|---|
| Kitty → Tmux → Fish | Shell wrapper resolves the current directory. Kitty starts Fish directly on F10. | Resolve the project root and recover an exact session. Outside AIKYA, start the configured Fish. Preserve SSH bypass. Tmux owns attachment. | One launch. 1–2 days. |
| Fish / Tmux → project picker → Git | `dev`, `Prefix f`, and Cable projects select directory text. Git worktrees have distinct paths. | Pass a typed project selection. Use canonical paths. Treat the Git common directory as a grouping hint. Tmux owns session identity. | One action for project and worktree. 3 days. |
| Zoxide → Fish / project picker | Fish overrides `cd`. The sessionizer adds frecent paths. | Query Zoxide without writing its data from the picker. Keep a native directory change available. | Fewer repeated paths. 0.5 day. |
| TV / Fzf → Neovim | TV routes selected paths. Fish Fzf directly invokes Neovim. | Pass Origin Pane, path, and optional location. Use the verified Managed Editor. If absent, present the explicit create action. | One editor. 2 days. |
| Superfile → Fish / Tmux / Neovim | Scope `EDITOR` to the Tmux popup. Fish checks a shared last-directory file. | Keep native standalone browsing. Use the common adapter in Tmux. If a directory is selected, offer change, open workspace, or cancel. | Predictable return path. 1 day. |
| Oil → Neovim LSP | Editor-local file actions and rename callbacks. | Preserve these semantics. Leave Tmux and shell working directories alone. | No extra pane. NVF parity work. |
| Git → Television / Neovim / Delta | Cable previews status, history, and diff. Neovim stages hunks. | Use NUL records. Keep index changes with Git or its native editor plugin. Set worktree cwd explicitly. | Review changes in context. 2 days. |
| Fish / Tmux → Starship and status | Starship initializes in Fish. Tmux writes cached branch options. | Keep detailed prompt fields in Starship. Keep session and branch labels in Tmux. Use short refresh hooks. | Fewer subprocesses. 1 day. |
| Markdown → Glow / Obsidian / Neovim | Notes picker selects a file. Glow previews. Flatpak opens the URI. | Give the user a configured vault and editor choice. Report a missing URI handler. Obsidian owns its database and links. | One picker. 2 days. |
| Project environment → Fish / Neovim / tasks | Fish uses optional direnv and mise. Editor finds tools independently. | Select a documented project environment explicitly. Pass verified cwd and tool paths. Leave toolchain versions with project tooling. | Same tools across views. 3–5 days. |
| Tmux / Fish → infrastructure tools | Menu and Cable launch commands by PATH. Some previews query active contexts. | Pass context, namespace, connection, or host explicitly. Default to bounded local reads. Report denied access, timeout, and empty results separately. | Visible target. 2–4 days. |
| Tmux / Fish → AI engineering tools → Git/editor | Launcher passes cwd and native arguments. Review uses existing Git and editor tooling. | Select exact worktree. Keep output capture optional. Retain existing provider sessions and orchestration. | Fewer wrong-tree runs. 1–2 days. |

## E. End-to-end workflows

| Workflow | Current actions and friction | Proposed actions and data transfer | Failure and acceptance test |
|---|---|---|---|
| Start, return, and recover | Start Kitty. It calls the shell wrapper. It can enter the Runway despite an open project session. Open the picker to recover manually. | Start Kitty from the project. Resolve the worktree root. Attach to its existing session. Outside known roots, attach to the Runway. | Start from root, child, and symlink. Verify the same session. Simulate a dead editor and verify the shell survives. |
| Discover and switch | Use `dev --pick`, `Prefix f`, `Prefix S`, or native `Prefix s`. The picker can contain many non-project directories. | Use `Prefix f` to open projects. Use `Prefix s` for active sessions. Show distinct worktrees with branch labels. | Two same-name directories, two linked worktrees, a moved root, and two clients. Verify that each resource has one owner. |
| Restore and close | Tmux persistence saves layout when plugins are loaded. Editor persistence has a separate local command. `Prefix X` confirms session close. | Restore the Tmux layout explicitly. Restore editor buffers with the existing editor action. Show workspace identity before closing it. Prefer detach for a temporary exit. | Kill only the fixture server. Restore layouts and cwd. Test modified buffers and cancelled close. Confirm no duplicate editor. |
| Find and open | TV, Fzf, Zoxide, Superfile, and Oil have different path behavior. Git and text search can open standalone Neovim. | Select in TV or Fzf. Send typed path and result position to the Managed Editor. Use Zoxide for the shell directory. Use Oil in the current editor. | Test nested cwd, spaces, Unicode, quotes, colon, multiple files, and missing socket. Verify intended buffer and cursor. |
| Git status and history | Use `Prefix g`, Fish shortcuts, or native Git. Interpret worktree, status, branch, history, and diff from different views. | Start from the resolved worktree. Preview status and history. Use existing Git integrations for hunk staging. Use Git for branch and stash changes. | Use a local two-worktree fixture. Test renamed files, staged and unstaged hunks, stash inspection, and detached HEAD. |
| Git conflict, rebase, and remote | Use native Git and editor commands. Current popup also provides destructive operations. | Inspect conflict markers, index, and branch first. Use native continue/abort and remote commands from the shell. Delegate Git editor operations to a blocking editor interface. | In a disposable repository, verify an editor wait blocks until completion. Test read-only local remote inspection and a local bare remote in future release checks. |
| Notes and docs | Use `Prefix N`, Glow, and the Flatpak launcher. Search for a vault file or project documentation by path. | Resolve the project’s configured vault subdirectory. Open the exact note with its encoded URI. Preview with Glow. Use native editor links for README, ADRs, journals, runbooks, and troubleshooting. | Two vaults, repeated note titles, an encoded path, and no URI handler. Check content and link hashes. |
| Agent launch and review | Start a provider CLI from a pane. Select a directory, supply project context, and review the Git tree. Reopen the tool after failure. | Open the correct worktree first. Launch the existing agent command in a named window. Use its normal project instructions and resume operation. Compare results by worktree and test record. | Use a dummy agent. Kill its child. Verify exit status, preserved Tmux session, test result, and zero access to provider configuration. |

For a new note, use Obsidian’s native new-note action or an explicit local file creation. An AIKYA action can supply the vault, relative path, and template name. The action must refuse existing targets unless the user explicitly opens them. [Obsidian URI](https://obsidian.md/help/uri)

### Development operations

Start with a native project creation command or the project’s documented procedure. Open the resulting directory with `dev`. Select the project environment before build or test.

The existing editor provides `:Build`, `:Run`, `:Tasks`, Neotest, and DAP. The task picker lists static commands with different coverage. Use the following native task policies. Enable project-specific operations only when the project declares the required tool and target.

| Language | Create, dependencies, and environment | Build, run, test, and debug | Format, lint, check, benchmark, profile, and docs | Verification |
|---|---|---|---|---|
| Rust | `cargo new`. Use the lock and project Rust toolchain. | Cargo build, run, and test. Preserve Rustaceanvim and configured DAP. Select an executable or test target. | Rustfmt, Clippy, Cargo check, Cargo bench, optional profiler, and Cargo doc. | Workspace with binary, example, and test. Confirm path and arguments for each action. |
| Go | `go mod init`. Use the module or workspace toolchain. Resolve dependencies on request. | `go build ./...`, target-specific run, Go tests, and Delve. Carry build tags through editor and command execution. | Gofmt, go vet, optional golangci-lint, native benchmark flags, Go pprof, and go doc. | Two modules, an optional build tag, and a test breakpoint. |
| Python | `uv init` where declared. Use the project lock or its documented environment. | Project packaging, script run, pytest, and debugpy or pdb. Use one interpreter identity. | Ruff when declared, pytest benchmark if installed, cProfile, and pydoc. | Locked project with a dependency and second interpreter. Check each editor tool uses the chosen environment. |
| C and C++ | Use the project’s existing Make, CMake, or other build definition. Honor CMake presets when present. | Configure or build with the project tool. Use the actual executable and test target. Debug with GDB or LLDB. | Use compile commands for clangd or clang-tidy. Apply clang-format explicitly. Use project benchmarks, optional perf, and project docs. | C and C++ fixtures with a build preset, compile database, and targets with arguments. |
| Zig | Use the installed version’s project initializer. Use the project build definition. | Run only defined `zig build` steps. Use the selected binary for debug. | Zig format, file-specific AST checks, and declared benchmark or docs steps. Use a native profiler when appropriate. | Fixture with and without a run step. Verify the picker shows only available actions. |
| Lua and shell | Use the repository’s interpreter or shell. | Run explicit Lua or shell targets. Retain existing tests. | Lua LS, configured Lua formatter, ShellCheck, and shfmt as available. | Shell fixtures must remain unexecuted during inspection. |
| YAML, JSON, TOML, HTML | Use project schemas and declared tools. | Use native validation or an explicit project preview. | Preserve schema-aware completion and configured LSP, lint, and formatting. | Open valid and invalid samples and verify expected diagnostics. |
| Terraform, Dockerfiles, Kubernetes | Resolve the project environment explicitly. Use local providers, schemas, or test fixtures. | Keep initialization, builds, and remote operations explicit. Use native validation and local test environments. | Use Terraform format and validate, Dockerfile lint when available, and applicable Kubernetes schemas. | Use fixture credentials and typed target. Assert that no network call occurs during file open. |

Use `Prefix w` when a layout helps. Open a task in the existing terminal view when possible. Keep the same task result visible in quickfix or a named Tmux window. Do not create a second pane for passive diagnostics.

### Platform operations

| Operation | Current tools and friction | Desired action and context | Acceptance test |
|---|---|---|---|
| SSH and servers | `ssh-window`, the SSH Cable, or native SSH. Local key bindings can look identical to remote bindings. | Select a host alias explicitly. Pass it as an argument. Use native SSH inside a clearly named window. Use remote POSIX shell or native Tmux. | Verify argv with a stub and a local SSH fixture. No local workspace helper runs remotely. |
| Containers, images, Compose | Podman and the container channel are historical Fedora capabilities. Some related clients are absent here. | Inspect connection, rootless status, containers, images, and Compose configuration. Use native Compose with a selected provider. Leave starts and stops to an explicit native command. | Stub two connections and a missing provider. Assert no writes. |
| Kubernetes and Helm | Cable and K9s exist in source. Current-context lookups can change after selection. | Pick a fixed context and namespace. Use read-only credentials. Show the target before resource reads. | Change default context between list and preview. Keep argv pinned to the selected context. |
| Systemd and journal | Cable calls system and journal tools. Permissions and user/service scope differ. | Label user versus system scope. Bound journal lines. Keep start, restart, and privileged commands native. | Stub both scopes and a permissions error. Never request elevation automatically. |
| Network, DNS, HTTP, APIs | Source offers local diagnostics and optional clients. A remote request can disclose context or affect service state. | Inspect `ip` and `ss` locally. Require a target for DNS, HTTP, or API requests. Display the method and redact authentication. | Use a loopback fixture. Verify no request on preview selection. |
| Database | Optional Harlequin launcher passes a read-only flag. A client switch can change the connected database. | Use a read-only account or file mode and a selected connection. Keep credentials external. | Try a write with fixture read-only credentials and expect denial. |
| Process, storage, GPU | Btop, native process and filesystem tools, optional hardware utility. | Use native reads. Show missing permissions or driver capability. Keep kill, mount, and device changes native. | Test missing GPU utility and permissions. Report availability without polling. |

### Enterprise Linux boundaries

Keep local Tmux even when a pane runs SSH. Do not infer remote shell state from the local pane path. Treat SSH environment variables as a conservative startup boundary. Explicit native SSH remains available.

On RHEL 9 and 10, use each host’s native tools. Permit plain shell and Tmux commands without Nix, Fish, Neovim, or AIKYA. If the terminal type is missing, use supported terminfo or a compatible terminal profile. Verify features on each actual RPM version.

## F. Quality-of-life register

Counts describe the indicated paths. Time improvements require a benchmark on the selected deployment.

| ID and priority | Current → proposed | Benefit | Mechanism, effort, and risk | Verification |
|---|---|---|---|---|
| Q-01 P1 | Launch and reselect → launch into the existing workspace | Removes one picker and a context change. | D-01, 1 day. Wrong target risk. | One session and one launch from root, child, or symlink. |
| Q-02 P1 | Search, open, find line → select and open at the result | Removes manual line navigation and an editor process. | Typed selection, 2 days. Path parsing risk. | Assert buffer path, line, and column. |
| Q-03 P2 | Read a directory name and type it → choose known project or recent directory | Fewer typed paths and scans. | Bounded discovery plus Zoxide, 2 days. Missed project risk. | Measure search on a large fixture. Provide manual path input. |
| Q-04 P2 | Open a new pane for each build → reuse the existing task view | Fewer panes and easier error review. | Project-aware argv, 3 days. Wrong target risk. | Two concurrent projects and one build log per chosen view. |
| Q-05 P2 | Determine context after launch → inspect the target before a command | Fewer wrong-context reads. | Pinned context, 2 days. Stale credentials risk. | Context-change fixture. |
| Q-06 P2 | Search vault directory then open → select a project note once | One picker and one preview. | Explicit vault mapping, 2 days. Duplicate note risk. | Duplicate titles and absent handler fixture. |
| Q-07 P2 | Find key docs manually → open contextual help from Tmux | Lower recall cost. | Generate reference from the registry, 1 day. Drift risk. | Compare displayed keys with runtime map. |
| Q-08 P3 | Search pane history across windows → opt-in capture of one agent pane | Faster review after failure. | Native capture, 1 day. Sensitive output risk. | Verify consent, permissions, and expiry. |

## Unified keybinding registry

The existing [TOML registry](../../registry/keybinds.toml) covers 193 declared bindings. The rows below extend the review with effective priority and fallback. The complete key list stays in that registry and its generated [reference](../../KEYBINDS.md).

| Action | Key / application | Scope and execution priority | Conflict and fallback |
|---|---|---|---|
| Launch terminal or file manager | Niri `Mod+T`, `Mod+E` | Desktop receives first. | Observed declarations only. Verify the effective keymap and compositor mode. |
| Standalone shell / project picker | Kitty `Ctrl+Shift+F10` / `Ctrl+Shift+F12` | Kitty consumes before Tmux. These are repository declarations. | Active NixOS Kitty uses a different config. Use a Kitty launch or `dev --pick` explicitly. |
| Copy and paste | Kitty `Ctrl+Shift+C/V` | Kitty clipboard. | Keep native keys. Probe clipboard between Kitty and Tmux. |
| Prefix | Tmux `C-Space`, secondary `C-b` | Tmux root table intercepts before child. | `C-Space C-Space` sends the prefix to Neovim. Confirm completion and Tree-sitter use. Test whether secondary removal helps before changing it. |
| Navigate panes | Tmux and Neovim `C-h/j/k/l` | Root table or navigator plugin. TV and editors need pass-through. | Fish `C-l` is intercepted. Use the prefix pass-through when loaded, or enter `clear`. Use prefix arrows for native pane movement. |
| Switch windows and panels | Tmux `S-Left/Right`, Superfile shifted arrows | Root Tmux table takes priority. | Superfile has letter alternatives. Verify popup and pane modes separately. |
| Copy scrollback / inspect it | Tmux copy mode, mouse, `Prefix V` | Tmux copy table. Kitty handles its own selection. | With Wayland use the configured clipboard helper. Otherwise use the Tmux buffer. Verify SSH clipboard policy separately. |
| History, completion, directory jump | Fish `C-r`, `C-t`, `Alt-c` | Fish mode maps and TV/Fzf init order. | TV owns history and completion when active. Fzf fallback needs a tested load order. Zoxide owns directory ranking. |
| File, project, and session selection | `Prefix T/f/S/s` | Tmux prefix table. | TV replaces native `Prefix T`. Use native session tree or explicit path if a picker is absent. |
| Open editor and Superfile | `Prefix E/e` | Tmux prefix table. | Case matters. Inside Superfile `e/E` are local actions. Open standalone on explicit choice. |
| Git, notes, theme, palette, help | `Prefix g/N/u/./?` | Tmux prefix table. | Native commands and generated key reference remain available. |
| Edit, test, build, and run | Neovim Space leader. `<leader>cb/cR/ck` for build, run, and tasks. | Neovim mode and buffer scope. | Space alone is separate from Ctrl+Space. Run native editor commands if a map is absent. |
| TV edit and preview | TV `Ctrl+e` on applicable channels. TV `Ctrl+o` toggles preview. | TV mode receives keys after outer routing. | Fish `Ctrl+o` is a different scope. Use shell file open or the preview toggle. |
| Fzf selection | Enter or Escape, with wrapper-specific actions | Inner selector owns keys. | Cancel returns to the origin. Test Alt sequences and bracketed paste on both targets. |

Add fields for semantic action, scope, priority, expected forwarding, fallback, and runtime source to the registry. Compare generated maps with Tmux `list-keys`, Fish bind output, and Neovim map inspection. Test Backspace/Ctrl+H, Ctrl+Space/NUL, Ctrl+I/Tab, Alt as Escape, Shift arrows, and clipboard transfer in PTYs and Kitty.

## Visual consistency

Kitty, Tmux, Fish, Starship, TV, Superfile, Btop, and K9s can use generated theme adapters. Bat uses a TextMate theme. Neovim uses Base46 and UI plugin highlights. Keep Base46’s editor-specific semantics and use the existing Rosé Pine variants as shared values where the roles agree.

Generate foreground, background, muted text, selection, accent, error, warning, info, and hint roles. Map each role to native formats. Keep borders, icons, dashboard art, and fine-grained diagnostics application-specific. Confirm glyph availability before enabling icon fonts. Obsidian and the desktop keep independent themes.

Check normal text contrast at 4.5:1 when it applies. Check selected text and diagnostic text against their actual backgrounds. Check contrast after remote terminal color reduction. Keep a text label for essential status. Change theme on request. Keep status hooks free of decorative periodic processes.
