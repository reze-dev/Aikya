# AIKYA independent engineering audit

Date: 2026-12-10. Source baseline: Git `7ac0ea2` with the existing working tree changes.

## A. Executive summary

AIKYA has useful integration code and tests. The repository contains Hydrogen’s Fedora work. The current audit host runs NixOS 27.05. It has its own Home Manager generation and NVF wrapper.

Three defects take priority. Kitty can select the Runway when the correct project session exists. Several file actions bypass the Managed Editor. A Git picker can change the selected path during parsing. Fix these contracts before you transfer them to Rust.

Keep Tmux as the exclusive workspace runtime. Keep Fish, Neovim, and the existing dashboard. Use Rust for process boundaries and context resolution. Use Nix, Home Manager, and NVF for packages and configuration. Use native commands for project builds, Git changes, and infrastructure operations.

The supplied diagram gives the intended deployment structure. Its two layers correspond to the proposed configuration and runtime interfaces. The application boxes identify integrations. Their inclusion in a deployment depends on the selected features. [Architecture diagram](../../ΛIKYΛ%20Unified%20Engineering%20Architecture.png)

| Deliverable | Location |
|---|---|
| A, B, G, M, N | This document |
| C | [Application inventory](inventory.md) |
| D, E, F, input and appearance | [Workflow analysis](workflows.md) |
| H, I | [Architecture specification](architecture.md) |
| J, K, L, performance and tests | [Implementation plan](plan.md) |
| Documentation policy and terminology | [Documentation standard](documentation.md) |

## B. Current-state architecture

```mermaid
flowchart TD
    K[Kitty shell wrapper] --> T[Tmux server]
    F[Fish functions] --> S[Sessionizer and popup helpers]
    S --> T
    T --> E[Editor helper and Neovim RPC]
    P[Television, Fzf, Superfile] --> S
    Z[Zoxide directory ranking] --> S
    E --> N[Managed Editor]
    G[Git metadata] --> T
    R[Manifest sync] --> C[User configuration files]
    H[Home Manager on audit host] --> HC[Active NixOS configuration]
```

| Owner | Actual state and interface |
|---|---|
| Tmux | Server contains sessions, clients, panes, and user options. `sessionizer` derives a name from a canonical path. Git hooks write branch and worktree labels. Plugins can save layout and working directories. |
| Neovim | Shell helpers create an editor window and socket. They verify Tmux identifiers, Linux process data, and an RPC process ID. Editor files and session data have separate lifetimes. |
| Fish | Shell startup, key maps, completions, recent directory hooks, and application wrappers. Starship renders the prompt. Zoxide owns directory history. |
| Discovery tools | Television reads Cable definitions and can display previews. Fzf selects records in shell and Tmux workflows. Superfile owns its last-directory record. Oil owns editor-local file browsing. |
| Git and Obsidian | Git owns worktrees, refs, index, and operations. Obsidian owns vaults and links. Previews and routing helpers consume this data. |
| Deployment | `bin/sync` maps regular files from seven manifest fragments. It records backups, hashes, and a lock. Home Manager owns observed NixOS configuration links independently. |
| Themes | Base46 sets editor highlights. Rosé Pine supplies terminal variants. `theme-switch` generates mutable adapter files and attempts live reloads. |
| AI tools | Provider CLIs and the existing harness own their own configuration and sessions. `ai-launch` resolves a directory and opens a window, popup, or direct process. |

### Source and history

The five commits contain the initial Tmux workstation, SSH support, tests, terminal adapters, and the unified repository import. The audit began with 68 modified paths, 33 deleted paths, and 43 untracked status entries. Git can group an untracked directory into one entry.

The worktree removes the earlier `integration/core-release` installer, PTY drivers, and release checks. Its replacements include `bin/sync`, `sync.d`, Python tests, the registry, and the Cable files. The audit uses the working tree as the implementation source. A clean checkout of the recorded commit lacks these untracked deliverables.

The Phase 0 report records Fedora’s earlier paths and versions. Issue comments document later checks and changes. The recorded checks give historical evidence. Use the current implementation and the independent tests to decide release readiness. [Phase 0 report](../../.scratch/aikya-unification/phase0-audit.md), [Milestone reports](../../.scratch/aikya-unification/issues), [Existing contracts](../contracts.md)

### Hydrogen integration review

| Milestone and code | Actual interface and failure behavior | Evidence and current status |
|---|---|---|
| 01 inventory and benchmark | Tool probes and historical startup measurements. Different home directories and tool versions affect comparisons. | Fedora results are historical. NixOS observations appear in the inventory. |
| 02 contracts and keys | Registry TOML enters a Python validator. It checks declared bindings and selected source patterns. It can generate a Markdown reference. | Current check reports 193 entries, seven layers, and zero unresolved conflicts. The active desktop and effective plugin maps need separate checks. |
| 03 deployment | Manifests plus HOME/XDG paths enter the sync CLI. Plans go to stdout. Apply writes preimages with a single-writer lock and guarded rollback. | Nine sync tests pass in temporary homes. Generated NixOS links require a different deployment owner. See D-06. |
| 04 startup and worktrees | Kitty runs the shell wrapper. The sessionizer prints a target or opens a session. Exact names and path checks protect separate worktrees. SSH variables bypass automatic attachment. | The private Tmux test reproduced D-01. Fedora’s earlier F10 conflict is corrected in the source. F12 opens the project selector. |
| 05 discovery and editor routing | TV/Fzf select paths. Popup helpers pass a pane ID. The Managed Editor uses a socket and process checks. Superfile wraps EDITOR for the child. | Stub and headless coverage exist. TV and Superfile were absent from this shell. See D-02 through D-05. |
| 06 Git | Tmux and Fish invoke a Git workbench. Cable reads status, logs, branches, stashes, and worktrees. Neovim provides hunk actions. | The fallback uses some NUL-delimited Git input. The TV status source uses formatted text. Destructive menu items require typed input. See D-03 and D-11. |
| 07 notes | A picker finds Markdown below a configured directory. Glow previews it. The Fish wrapper passes an Obsidian URI to Flatpak. | Tests cover stub URI calls and preserved files. GUI activation and the actual vault remain unverified. See D-10. |
| 08 toolchains | Fish alters PATH and reports tools. Tmux selects layouts from markers. Neovim resolves projects, tools, build commands, tests, and DAP. | Static task descriptions omit some required arguments and lack one shared root policy. Existing editor semantics merit preservation. See D-08. |
| 09 platform and AI | Cable starts native read commands and previews. The AI wrapper sets cwd and forwards arguments. The tests use command stubs. | Kubernetes context can drift between source and preview. AI output capture is outside the launch implementation. See D-09 and D-12. |
| 10 themes | Theme generator emits native file formats. Switch updates files and requests Tmux, Kitty, and Neovim reloads. | Formula checks cover contrast. Base46 runtime paths and reload entry points differ on NixOS. See D-07. |
| 11 validation | Python runner, Neovim scripts, Tmux suites, and benchmark scripts exercise the integration. | The runner includes host-dependent prerequisites. The NixOS run did not pass. See D-13 and the results in the implementation plan. |

## G. Technical debt register

Effort uses engineer days. Risk estimates apply to the proposed correction. A verified defect has source or runtime evidence. Each pending behavior has a test.

| ID | Priority and component | Evidence and user impact | Cause and correction | Dependency, effort, risk, and test |
|---|---|---|---|---|
| D-01 | P1 Kitty/Tmux recovery, reproduced | Private Tmux 3.8 tests selected the Runway from an existing project root without a UTF-8 locale. With UTF-8, only the subdirectory fell back. | Without UTF-8, Tmux changed the tab separator to an underscore. In both locales, startup lookup used the exact cwd. Query IDs and paths separately. Resolve subdirectories to their project root. [Sessionizer](../../tmux/scripts/sessionizer#L67) | Tmux fixture. 0.5 day, low. Reopen Kitty from the project root and its subdirectory. Check one session ID across both launches. |
| D-02 | P1 file and editor context, verified in source | `fe` starts Neovim directly despite the existence of a Managed Editor. Code search discards the line and column. [Fish](../../fish/config.fish#L535), [Cable](../../television/cable/code.toml) | Two routing paths and a text-only selection contract. Use one context resolver. Carry path, line, column, and Origin Pane as fields. | Rust adapter or shell bridge. 2–4 days, medium. Run file, search, and fallback tests. Count editor processes. |
| D-03 | P1 Git selection data, verified in source | The status channel strips quotes and removes text through the last ` -> `. A valid filename containing that text can resolve to the wrong file. [Git status channel](../../television/cable/git-status.toml#L7) | It parses display output. Use Git porcelain with NUL separators and opaque picker IDs. Preserve the original bytes for the selected path. [Git status manual](https://git-scm.com/docs/git-status) | Shared picker contract. 2 days, medium. Compare selected paths byte for byte in a temporary repository. |
| D-04 | P1 command argument boundaries, review required | Tmux popup strings interpolate paths. Cable templates embed selected fields in shell strings. Correct escaping depends on the application and version. [Tmux bindings](../../tmux/conf/keymaps.conf#L16), [Files channel](../../television/cable/files.toml) | Multiple renderers share a string command boundary. Use fixed entry points and typed arguments. Treat preview data as input. The behavior of installed Fedora TV remains unverified. | Pinned version and adapter. 2–4 days, medium. Test literal spaces, quotes, Unicode, and option-like names with a harmless argv recorder. |
| D-05 | P1 editor concurrency and paths | Editor locking is conditional on `flock`. Some scripts reject symlink leaf files. This matters for direct Home Manager file links. [Editor lock](../../tmux/scripts/editor#L140), [Probe](../../tmux/scripts/_integration.sh#L144), [Layout](../../tmux/scripts/workspace#L177) | Package assumptions differ from runtime security checks. Require locks for creation. Package trusted helpers in one store tree. Keep symlink checks for mutable data. | Rust and package. 3–5 days, high. Test 20 callers, stale processes, long paths, and generated links. |
| D-06 | P1 deployment ownership, verified | Home Manager links own several active files. The sync tool checks and refuses symlink paths. The manifest assumes specific config destinations. [Sync](../../bin/sync), [ADR 0002](../adr/0002-non-symlink-sync.md) | Two deployment models. Use Home Manager for selected immutable paths. Advance the ADR before gradual cutover. Keep sync for legacy recovery. | Owner map. 2 days, high. Validate collision refusal, activation, and rollback with personal files present. |
| D-07 | P1 theme integration, verified in source | `theme-switch` selects the legacy editor state path. Its RPC calls `core.theme.apply`. The installed NVF wrapper uses `NVIM_APPNAME=nvf` and Michi’s `michi_theme`. [Theme switch](../../tmux/scripts/theme-switch#L101), [RPC](../../tmux/scripts/theme-rpc.lua) | Legacy and NVF have different state and commands. Use one theme variant owner and an explicit Neovim adapter. Kitty’s same-user broadcast also affects other Kitty instances. | NVF and theme option. 2–4 days, medium. Test cold start and live reload of two editors. Check unrelated Kitty instances. |
| D-08 | P1 tasks and environment | The CMake channel lists a build command as Run. It lists a directory as the GDB executable. Fish, Cable, and editor code use different detectors. [Tasks](../../television/cable/tasks.toml), [Editor root](../../nvim/lua/core/project.lua) | Display strings substitute for task data. Resolve roots once per action. Add only native commands with complete arguments. Keep trust and execution explicit. | Task schema and editor parity. 3–5 days, medium. Use mixed-language fixtures with missing targets and passive discovery sentinels. |
| D-09 | P1 infrastructure context | The Kubernetes source obtains a context and namespace. Preview commands use a namespace without the displayed context. It lists all namespaces by default and conflates failures with empty results. [Kubernetes channel](../../television/cable/k8s.toml) | A later call can use different credentials or context. Bind each request to a selected context and namespace. Use explicit all-namespaces and logs choices. | Adapter and test cluster. 2 days, medium. Change the default context after selection. Verify the original context in recorded argv. |
| D-10 | P2 notes discovery | The Fish wrapper uses the Flatpak app ID. Notes default to one directory. Available tests stub Flatpak. [Notes picker](../../tmux/scripts/notes-picker), [Fish launcher](../../fish/functions/obsidian.fish) | The platform launcher and project-to-vault mapping are implicit. Permit configured vault roots and a user-selected launcher. Keep existing paths and links. | Native URI check. 1–2 days, low. Inspect encoded URI calls and vault hashes. |
| D-11 | P1 workspace and Git operations | A native rename can break lookup by the derived session name. Tmux `x` and `&` kill without confirmation. Workbench offers typed hard reset, discard, stash drop, and force deletion. [Tmux maps](../../tmux/conf/keymaps.conf), [Git workbench](../../tmux/scripts/git-workbench#L650) | Display name doubles as identity. Reduce accidental termination. Keep native Git commands for destructive operations. | Workspace metadata. 2 days, medium. Rename and reopen. Verify a cancelled close leaves panes and buffers intact. |
| D-12 | P2 AI window and output | The launch helper accepts a tool, cwd, and argv. Its window and popup branches execute the tool. There is no output persistence in those branches. [AI launcher](../../tmux/scripts/ai-launch), [Issue 09](../../.scratch/aikya-unification/issues/09-devops-diagnostics-and-ai-cli-workflows.md) | Launch and audit capture are independent. Add opt-in bounded capture of a selected pane only if needed. Preserve the harness. | User capture consent. 1–2 days, medium. Use a dummy command and check file mode, retention, and cancellation. |
| D-13 | P1 verification and release | `tests/run_all.py` can link host plugins. `nvim/scripts/check.sh` can invoke Terraform init. The repo lacks Cargo and flake files. [Runner](../../tests/run_all.py#L39), [Editor checks](../../nvim/scripts/check.sh#L89) | Hidden prerequisites prevent reproducible release checks. Pin native tools and plugins. Divide offline, network, VM, and GUI checks by their prerequisites. | Flake and fixtures. 3–5 days, medium. Run clean-source evaluation and build checks. Run external gates on separate hosts. |
| D-14 | P2 discovery and status cost | Project scan classifies every discovered directory as a project. The recent picker reverses a sorted path list. Tmux hooks call Git on several UI events. [Sessionizer](../../tmux/scripts/sessionizer), [Hooks](../../tmux/conf/hooks.conf#L11) | The directory cache has no project rule or recency source. Use bounded marker discovery and Zoxide ranking. Refresh Git only on applicable events and bind updates to a pane ID. | CLI context. 2 days, low. Measure fixture size, process counts, and stale-branch recovery. |
| D-15 | P2 shell and key ownership | Repo Kitty binds F10/F12 to `/usr/bin/fish`. The audit host Fish lives on a Nix profile. Registry coverage excludes Niri. Tmux prefixes intercept editor and shell keys by design. [Kitty](../../kitty/kitty.conf#L3307), [Registry](../../registry/keybinds.toml) | Replace the fixed Fish path in generated configuration. Use recorded runtime maps and terminal tests to qualify changes. | HM package paths. 1–2 days, low. Run desktop and PTY cases in the workflow register. |
| D-16 | P2 Superfile last directory | Fish compares second-resolution modification times of one application-wide file. The repository already records the concurrent-launch limitation. [Fish](../../fish/config.fish#L159) | Two instances can use one record. Keep the data parser. Prefer an explicit directory action until a verified per-instance interface exists. | Installed version test. 1 day, low. Test same-second updates and overlapping instances. |
| D-17 | P2 Zoxide verification, reproduced | Zoxide 0.11.0 wrote `db.txt` in the temporary data directory. The lifecycle test asserts `db.zo`. The CLI query succeeded. [Test](../../tests/test_runtime_lifecycle.py#L546) | Test a stable interface and snapshot the actual data directory instead of selecting a private format. | Zoxide versioned fixture. 0.5 day, low. Assert query order and unchanged checksums. |

The audit established no P0 severity finding. D-04 needs a version-specific check. Elevate it if the application can execute a selection as a shell command without authorization.

### Supporting helper review

| Helper | Current result and failure behavior | Planning disposition |
|---|---|---|
| `workspace` and layouts | Read a fixed layout file. Create named windows under the selected session. Existing names suppress repeated creation. Most layouts start `nvim .` in a separate window. | Route the editor entry through the Managed Editor. Keep layout choices. Verify concurrent requests and partial failure recovery. [Workspace loader](../../tmux/scripts/workspace#L179) |
| `capture`, `scrollback-view` | Capture screen evidence or open selected pane history. Scrollback uses temporary files and local viewing. | Keep capture as a test and support tool. Make user capture explicit. Test mode, cancellation, and cleanup. |
| `dashboard`, `playground`, `keyref` | Separate native Tmux popups for workstation status, demonstration, and help. | Keep the key reference readily available. Retain demonstrations as optional. Identify the editor dashboard separately. |
| `healthcheck`, `statusline-toggle` | Bash health output and native Tmux option changes. Health depends on current PATH and file locations. | Map health observations to `doctor`. Keep visual toggle native. Preserve paths and useful error messages. |
| `_theme-env.sh` | Sources generated theme shell fragments from legacy and current cache paths. | Use one state owner and a data-only adapter. Validate source permissions before use during the transition. |
| `editor-run`, `probe-pid`, RPC Lua | Launch native Neovim and store editor proof. Probe with headless Neovim and verify against Tmux. | Retain until Rust adapters pass same-version reuse and failure tests. Reduce repeated probes only after measuring their cost. |

The installer and older verification scripts under `integration/` are historical. The working tree replaces them. Keep them available through Git history for evidence and recovery.


## M. Risk register

| ID | Risk | Control and recovery | Release gate |
|---|---|---|---|
| R-01 | Home Manager takes ownership of a modified personal file. | Inventory the paths. Back up collisions. Transfer one feature at a time. Reapply the prior generation if activation fails. | Legacy and prior-generation rollback exercise. |
| R-02 | Worktree routing uses a stale socket or different session. | Verify server, pane, root, and process. Serialize creation. Test stale data with two servers. | REQ-02 and REQ-03. |
| R-03 | A preview exposes credentials or invokes a network operation. | Keep previews local by default. Use read-only credentials and explicit context for infrastructure. Exclude raw config and secret output. | REQ-06 and runtime adapter checks. |
| R-04 | NVF loses a daily workflow or slows the editor. | Compare pinned plugin behavior and the dashboard in two terminals. Keep the old editor profile available. | REQ-08 and parity matrix. |
| R-05 | A private path, provider setting, or image without a distribution license enters the flake. | Review source and assets before publication. Keep personal inputs in the consuming flake. | Distribution file review and source fixture. |
| R-06 | RHEL changes in terminal capability or Tmux package version. | Use native fallback keys and commands. Record package provenance per RHEL test system. | REQ-09. |
| R-07 | Temporary directory or runtime file ownership is ambiguous. | Require an owner-only runtime directory. Use atomic publication and bounded locks. | Symlink, staleness, and interrupted-publication tests. |
| R-08 | Format checks give a false claim of STE compliance. | Require a separate dictionary and technical review. Record results by document. | REQ-11. |

## N. Open decisions and evidence gaps

- Approve the ownership transfer from legacy sync to Home Manager. The proposal supersedes ADR 0002 only for the paths that Home Manager takes.
- Confirm which dashboard assets may ship publicly. Preserve the dashboard code and behavior. Use a consumer asset option if distribution rights remain open.
- Select the first public Nixpkgs/Home Manager release combination after evaluation. Start with Linux x86-64. Add AArch64 release support after a native build and test pass.
- Verify the current Fedora deployment, real Television and Superfile behavior, and actual RHEL 9 and 10 hosts. The audit host has neither a Fedora session nor a RHEL session.
- Verify GUI behavior in Kitty and Obsidian on each target desktop. The current checks use source, command stubs, and PTYs.
- Choose approved vault roots, optional external clients, and capture retention only when you enable those features. Keep these values in the consumer configuration.
- Obtain a complete ASD-STE100 language and technical review of the report. The signed review remains pending.
