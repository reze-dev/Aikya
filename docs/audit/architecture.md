# H. Rust CLI specification

## Ownership

Tmux owns workspace state. Neovim owns buffers and editor state. Git owns repository state. Fish owns interactive shell functions and directory changes. Nix generates configuration and supplies runtime programs. Rust resolves context, validates requests, calls the native applications, and reports their results.

Use one synchronous Rust process per command. Use Television or Fzf for interactive selection. Keep APIs across applications small. Use native commands for operations that have no AIKYA context to transfer.

## Command contract

Global options are `--config PATH`, `--json` where supported, and `--no-interactive`. Require an explicit selector flag to start a picker. Use `--` before positional paths that can start with a hyphen.

| Command | Behavior and output | Release |
|---|---|---|
| `aikya workspace open [PATH] [--pick] [--attach] [--editor]` | Resolve the root and ensure one workspace. Return its ID and creation status. Attach or create an editor only on explicit request. | First |
| `aikya workspace list` | Report managed sessions and roots from the selected server. List works when the server is absent and returns an empty list. | First |
| `aikya workspace switch [ID] [--pick]` | Select an existing workspace. Switch a known Tmux client, or attach from an interactive terminal. | First |
| `aikya workspace close ID` | Close a validated managed session after confirmation. Require `--yes` in noninteractive mode. Keep the result and any editor refusal visible. | After first |
| `aikya workspace restore` | Expose the native restoration action through its existing binding initially. Add a command only if the same action works on both targets. | Conditional |
| `aikya project resolve [PATH]` | Report project root, source of resolution, and Git worktree identity if present. | First |
| `aikya editor open [--pane ID] [--line N] [--column N] [--create] -- PATH...` | Route to the verified editor. Resolve paths from caller context. Apply a line and column only to one path. Return editor identity and count. | First |
| `aikya discover projects [--refresh]` | Emit candidate records for a selector. Add file discovery only if it needs common routing and typed data. | After first |
| `aikya task list`, `aikya task run ID -- ARGS...` | Resolve a declared native action and environment. List never runs build files. Run requires an explicit request. | After first |
| `aikya note open PATH` | Resolve an approved vault and pass the exact encoded URI to the configured handler. Keep note creation native initially. | After first |
| `aikya config validate` | Validate schema and selected paths. Report errors without activation. | First |
| `aikya theme set dark\|light`, `aikya theme get` | Change or read the variant when managed theme support is enabled. Report any failed adapter. | After first |
| `aikya keybindings` | Display the generated registry. Use the existing native reference popup for interaction. | After first |
| `aikya doctor` | Report executable origins, versions, capabilities, configuration health, and safe hints. Network and GUI probes require separate explicit tests. | First |
| `aikya version`, `aikya completion fish` | Report build version and supported config versions. Emit Fish completion. | First |
| `aikya git` | Omit from the public CLI. Keep native Git, the read-only workbench, and editor actions. | Decision |

Keep a packaged internal Kitty entry point. It may select one known workspace or the Runway with no picker. It returns to Fish on expected missing-capability errors. Keep an internal adapter for Shell, TV, or Superfile context transfer.

Use a separate explicit blocking editor adapter if Git needs one. Preserve Git’s requirement to wait until the edit is complete. Keep the regular editor command asynchronous once RPC accepts the request.

## Project identity and context

1. Resolve a relative path from the explicit working directory or Origin Pane.
2. Resolve symlinks for existing directory paths.
3. In a Git worktree, use its top-level directory.
4. Outside Git, use the nearest recognized project marker under an approved discovery root.
5. For an explicit directory without a marker, permit a directory workspace.
6. For an automatic startup without a project match, select the Runway.

Query Git with an explicit cwd. Use Git directory and common directory data to distinguish linked worktrees. Use the canonical root as the identity within one Tmux server. Store its identity and schema version in session user options.

Use a display name derived from the basename. If the name exists, compare its identity. Use a numeric suffix when another identity owns it. Use exact session IDs for subsequent operations. Recover a rename through the stored root metadata. Offer legacy adoption only when one derived name and canonical root match.

Capture the server socket, server PID, and Origin Pane together. If two clients match a request, require an explicit client selection. A pane ID can recur on another server. Treat the socket and server identity as part of every pane lookup.

Use native argv boundaries. For Tmux operations that support direct argv, use them. For a popup interface that accepts a shell command string, invoke a fixed packaged entry point. Pass request data as arguments or through an owner-only file. Test the actual Tmux version.

## Editor contract

An editor request contains the target context, a list of paths, and an optional 1-based line and column. Use the RPC API for buffer operations and window selection. Reuse the existing small Lua client initially. Use data arguments for paths and validate the coordinates. Evaluate a direct MessagePack implementation only after profiling demonstrates a need.

Check the private socket, owner, Tmux window, pane, and process identity before routing. Use an absolute socket path and owner-only parent permissions. If the editor is missing and creation is disabled, return exit 3. If the reported editor is alive but verification fails, keep its files in place and report exit 6.

For creation, lock the target workspace. Check its identity again inside the lock. Start one detached editor window. Wait at most two seconds for a verified socket. On timeout, report which window started. Preserve a usable shell session and avoid automatic duplicate starts.

Test the case where Neovim changes its current directory independently. Send resolved absolute paths. Keep Oil’s native actions within that editor.

## Output, errors, and cancellation

Use stdout for results. Use stderr for human diagnostics. JSON operations emit one object with `schema_version` and `result`, or one error object with a stable `code`. Do not write status messages into JSON output. Interactive attach and task commands can inherit stdin, stdout, and stderr. Reject incompatible JSON and interactive stream options.

| Exit | Meaning |
|---|---|
| 0 | Requested operation completed. An empty list is valid. |
| 2 | Invalid arguments or configuration. |
| 3 | Requested entity does not exist. |
| 4 | Required application or capability is unavailable. |
| 5 | Native adapter failed. Report its exit code and safe diagnostic data. |
| 6 | Conflict, unsafe state, verification refusal, or timeout. |
| 130 | User cancelled the operation. |

On picker cancellation, keep the origin unchanged. On SIGINT, stop waiting and forward the signal to an owned child when necessary. Preserve Tmux servers and unrelated editor processes. For monitored subprocesses, set a deadline, cap output, kill and reap owned children after timeout, and test process-group behavior. For streaming tasks, inherit the TTY or use native Tmux. Enable parallel capture only on request.

Use `PathBuf` and `OsString` at the process boundary. Accept paths with spaces, Unicode, and symlinks. Reject NUL input before execution. Preserve arbitrary Unix bytes inside native operations. For non-UTF-8 paths in JSON, use a tagged byte array with a separate escaped display value. Do not parse a display label as an identifier.

## Trust and process controls

Passive discovery can read project markers and supported Git metadata. Use fixed executable paths for managed roles. Use explicit cwd and a controlled environment for adapter probes. Clear inherited Git path overrides for context discovery unless the user selects their native context.

Disable external diff and text conversion for passive Git previews. Use read-only status options when supported. Avoid project commands, package downloads, authentication helpers, and remote requests during discovery. Preserve native profiles for an explicitly launched interactive command.

Accept local paths according to the operation. Resolve existing directories before identity comparisons. Check for an unsafe change between validation and use. Open mutable files with exclusive creation or safe existing-file flags. Check the parent directory as well as the file.

Refuse unsafe socket ownership, missing proof, and ambiguous targets. Require the same lock discipline for cleanup and creation. Treat tab, newline, and terminal controls as data. Normalize display text without modifying stored paths or byte identifiers.

Delete only temporary data that the current process owns. Limit runtime logs and avoid printing environment variables, credentials, authentication configuration, or complete process arguments. For interactive failures, show the selected application role and a short next action.

Home Manager activation must validate ownership before writes. If an application needs writable config, define its file owner and update method. Keep backups private and preserve the preimage. Do not store credentials or mutable templates with sensitive values in a generated derivation.

## Package layout and internal interfaces

```text
Cargo.toml
Cargo.lock
src/
  main.rs
  cli.rs
  config.rs
  context.rs
  workspace.rs
  editor.rs
  process.rs
  error.rs
  adapters/
    tmux.rs
    git.rs
    neovim.rs
    selection.rs
tests/
  cli.rs
  fixtures/
nix/
  package.nix
  modules/
  checks/
  templates/
```

Use one binary crate. Keep adapters internal. Give `context` pure root rules and a tested Git adapter. Give `workspace` a Tmux interface for list, query, create, and attach. Give `editor` an interface for socket proof and open. Use a small internal process runner with argv, cwd, environment policy, and timeout. Only mock it where a deterministic child fixture is necessary.

| Dependency | Decision |
|---|---|
| `clap`, `clap_complete` | Use for parsing and Fish completion. Generate completion from the same command graph. |
| `serde`, `serde_json` | Use for versioned configuration and results. Use one JSON format from Nix to Rust. |
| `toml` | Defer to a release that parses TOML project manifests. Existing Cable TOML stays with TV. |
| `thiserror`, `anyhow` | Start with a small standard-library error enum. Add one if error conversions become repetitive. |
| `nix` crate | Use only the features required for file locks, identity, and signals if standard Rust at the selected version cannot provide them. |
| `tracing`, `directories` | Defer. Use stderr diagnostics and direct XDG lookup initially. |
| `tempfile` | Use for secure test fixtures. Add to runtime dependencies only if request files or atomic writes require its primitives. |
| `assert_cmd`, `proptest` | Start with standard integration test APIs and a fixed pathological path set. Add property tests for parsing boundary invariants if needed. |

Use neither Tokio nor an embedded scripting engine. Keep the existing Neovim-side Lua in its native environment.

## Runtime state

| Data | Owner, location, and lifetime | Access, recovery, and cleanup |
|---|---|---|
| Session membership and identity | Tmux server and session options. Server lifetime. | Query native Tmux. Serialize create/adopt by canonical root. Inspect state directly after a retry. |
| Editor lock and socket proof | AIKYA adapter. Private runtime directory below `XDG_RUNTIME_DIR`. Per workspace and server. | Verify ownership and permissions. Use a per-workspace lock. Remove stale records only after the process and server checks. |
| Runtime fallback | Owner-only directory created securely under a trusted local temporary parent. | Require an explicit shared runtime root if there is no suitable XDG directory and reuse is required. A per-invocation fallback supports commands without cross-process state. |
| Discovery cache | `$XDG_CACHE_HOME/aikya`. Disposable. | Key by roots and rules. Publish atomically. Drop stale records on explicit refresh or expiry. |
| Theme variant | `$XDG_STATE_HOME/aikya`. Retain across login. | Atomically replace one validated value. Generate mutable files under runtime or cache paths only where required. |
| Restore records | Tmux persistence plugin and Neovim session plugin. Native data paths. | Use existing restore and cleanup commands. Preserve previous records during deployment. |
| Fish, Zoxide, Git, notes, agent data | Native owners and locations. | Read only the fields necessary for the requested operation. Preserve existing ownership, content, and retention. |
| Optional agent capture | User-selected capture under runtime by default. | Directory mode 0700, file mode 0600. Set bounds and expiry. Export to persistent storage only on explicit request. |
| Legacy backups | Legacy sync under `$XDG_STATE_HOME/aikya/backups`. | Use the existing fingerprint guard. Keep the backup ID through cutover. |

Use absolute XDG paths. Reject an unsafe runtime override. Account for the Unix socket path limit before starting Neovim. [XDG specification](https://specifications.freedesktop.org/basedir/latest/index.html)

## Configuration schema

The package starts with an internal configuration when the user supplies no file. Home Manager can generate `$XDG_CONFIG_HOME/aikya/config.json`. An explicit `--config` overrides the default source. Read configuration once per process. Resolve paths in the consumer configuration.

```json
{
  "schema_version": 1,
  "workspace": {
    "project_roots": [],
    "max_depth": 4,
    "startup": "existing-or-runway",
    "restore": false
  },
  "features": {
    "editor": false,
    "television": false,
    "fzf": false,
    "notes": false,
    "platform": false,
    "theme_switch": false
  },
  "tools": {},
  "notes": { "vaults": {}, "projects": {} },
  "theme": { "default_variant": "dark" }
}
```

Validate the entire file before execution. Reject unknown keys and unsupported schema versions. Pin executable overrides to trusted user configuration. Pin Nix-managed roles to their store paths. Project data can label targets from a restricted schema. It cannot replace an executable path or set an arbitrary shell action.

Treat additive options as compatible only when older binaries can read the resulting document. Keep a generator compatibility option or increment the schema version for unknown fields. Test the newest reader against the previous released schema before removal.

# I. Nix architecture specification

## Flake outputs

| Output | Contract and dependencies |
|---|---|
| `packages.${system}.core` | Plain Rust CLI and minimal native helpers. One `callPackage` constructor. |
| `packages.${system}.default` | Alias to `core`. |
| `apps.${system}.default` | App entry for the core executable. `nix run` without arguments prints help. |
| `homeManagerModules.default` | Typed options and feature modules. Build the CLI from the consumer’s `pkgs` unless a package override is supplied. |
| `nixosModules.default` | Optional bridge to Home Manager’s NixOS module. Expose a user attribute set and apply the HM module to those users. Require the consumer to import Home Manager. |
| `overlays.default` | Expose `pkgs.aikya` through the same constructor. |
| `checks.${system}` | CLI tests, native adapter fixtures, schema and feature evaluation, NVF parity subset, and documentation checks. |
| `devShells.${system}.default` | Compiler, Cargo, formatter, linter, and test tools from the same Nixpkgs. Runtime packages work outside it. |
| `templates.default` | Portable example with consumer-supplied profile and user paths. |
| `lib` | Export pure profile and schema helpers after the first consumer use. Keep package internals private. |

Pin Nixpkgs, NVF, and the Home Manager revision used for checks. Set follow relationships for inputs with compatible Nixpkgs expectations. Verify compatibility before forcing any other follows. The NixOS and standalone examples import the consumer’s Home Manager instance.

Use `rustPlatform.buildRustPackage` with a committed `Cargo.lock` and `cargoLock.lockFile`. Prefer registry dependencies. Include git dependency hashes if a pinned git dependency becomes necessary. Keep native build dependencies empty until required. Run offline unit and integration tests. Install the binary, generated Fish completion, and a short manual page from the command graph or reviewed source.

Keep Git and Tmux in the core runtime where workspace functions require them. Package them by absolute path or a scoped wrapper. Resolve optional external tools through explicit overrides and a documented PATH fallback. Report path provenance in `doctor`. Read version flags from a capability table and keep their timeouts bounded. Avoid a global PATH mutation that changes the user’s Git editor or compiler.

Stage the transition scripts, Lua files, and layout files in one store tree with real sibling files. Make wrappers point at that tree. Keep mutable metadata separate. Initial implementation supports Linux x86-64. Test native Linux AArch64 before advertising it.

## Home Manager options

All integrations depend on `programs.aikya.enable`, which defaults to false. Profiles set defaults. Explicit options take precedence. Disabled modules must leave no application-specific files or package dependencies.

| Option group | Type and default after enable | Ownership and checks |
|---|---|---|
| `package`, `profile` | package from consumer pkgs. enum, `minimal`. | Validate platform and package selection. |
| `terminal.kitty.enable`, `shell.fish.enable`, `workspace.tmux.enable` | Bool, false, true, true. | Use native HM modules. Kitty auto-attach requires Tmux. Use a configured Fish package path. |
| `editor.enable`, `editor.package`, `editor.appName` | Bool, false. Optional package override. String, `aikya-nvim` for a pilot. | Use one NVF configuration and one package owner. Assert that no second editor module owns the same init path. |
| `discovery.television.enable`, `discovery.fzf.enable`, `discovery.zoxide.enable` | Bool, false by default. | Enable a Fish binding only with one declared owner. Keep Zoxide data writable. |
| `files.superfile.enable`, `git.enable`, `git.delta.enable` | Bool, false by default. | Use native HM settings where the locked module supports them. Keep personal Git configuration outside generated defaults. |
| `notes.enable`, `notes.vaults`, `notes.projects` | Bool, false. Attribute sets, empty. | Validate names, absolute local paths, and references. Keep all vault data outside the store. Use a URI launcher specified by the consumer. |
| `toolchains` and `platform` | Attribute sets of typed feature flags. Disabled by default. | Select tools individually. Keep credentials, drivers, and project locks with their owners. Verify each feature’s dependency closure. |
| `ai.launch.enable` | Bool, false. | Enable the existing launch interface only. Use consumer binaries, native configuration, and current orchestration. |
| `theme.variant`, `theme.switch.enable`, `keybindings.enable` | enum dark/light, dark. Bool, false and true respectively. | Require a writable state path for switching. Generate immutable selectors and variant files. |
| `workspace.projectRoots`, `maxDepth`, `startup` | List of absolute directory strings, empty. Bounded integer, 4. Enum, existing-or-runway. | Report missing roots as warnings. Reject relative paths and conflicting help bindings. |

Use Home Manager for Fish, Tmux, Kitty, Git, and other existing modules where their locked options preserve behavior. Add a small AIKYA module for cross-application generation. Use at most one producer for each path. Report conflicts before activation. Keep Superfile’s self-written files, Fish history, editor state, and notes writable.

| Profile | Features enabled by default |
|---|---|
| Minimal | Core CLI, Tmux, Fish, key reference. No graphical requirement. |
| Development | Minimal, NVF, Git, Fzf, Zoxide, optional per-language tools. |
| Platform engineering | Minimal, selected local read-only tools, and context-aware channels. Remote clients and credentials are explicit. |
| Full workstation | Development and platform options, Kitty, TV, Superfile, Starship, shared themes, and note integration. AI launch and provider tools remain explicit. |

## NVF parity

The host already uses NVF through `~/Michi/modules/nvf`. The inspected lock pins NVF to `00f737237fc93ad08225c7b0f7ac9a44eced8f0c`. The installed wrapper runs Neovim 0.12.7 with `NVIM_APPNAME=nvf`. The reported Fedora legacy build was 0.13 development. Test individual APIs and plugins before selecting the release version.

Michi provides a comparison implementation for dashboard, Base46, and IDE logic. Its performance module uses generated NVF section boundaries. Copy only portable code and assets with confirmed distribution rights. Treat generated wrapper internals as version-specific.

| Feature | NVF method | Extra configuration and proof |
|---|---|---|
| Options, leader, static maps, LSP | Typed options and keymap definitions. | Preserve mode, order, descriptions, and disabled defaults. Compare effective maps. |
| Blink, Oil, Snacks, Lualine, Which-key | Use available NVF modules and typed setup options at the chosen pin. | Preserve first key latency, Oil rename hooks, project picker behavior, and statusline indexing. |
| Treesitter and filetype routing | Use NVF parser packages and language options. | Package queries and grammars. Verify cold offline use and disable runtime installs. |
| Format and lint | Use available NVF options for tools and common plugin settings. | Keep selection logic for project formats and conditional checks. Michi’s tooling omits `hadolint`. Verify Dockerfile lint expectations. |
| LSP language parity | Use native NVF server and package options. | Preserve Go tags, Python interpreter selection, TS/Deno root rules, SQL, and infrastructure setup. Verify fixtures in each group. |
| Neotest and DAP | Use native modules at the pin for supported plugins and adapters. | Package missing adapters and DAP View if needed. Keep cross-plugin Go/Python context, debugger status, and test actions. |
| Dashboard, Base46, visual assets | Package the existing dashboard, art variants, and Base46 integration. | Keep project picker shortcuts, Kitty image fallback, and resize behavior. Bridge legacy and Michi theme choices through a common interface. |
| Build, run, project, and persistence | Keep native editor integration and typed per-language settings where supported. | Preserve quickfix output, task cancellation, Harpoon updates, persistence, and terminal handling. |
| Plugin and tool ownership | Nix pins plugins, parsers, and binary tools in the closure. | Port `core.pack` load calls and remove runtime bootstrap in the NVF profile. Retain the legacy profile for rollback. |

Examine the selected revision’s option tree before assigning names. Keep added Lua for behavior that typed options cannot preserve. Run headless tests and a GUI dashboard comparison. [NVF options](https://nvf.notashelf.dev/options), [NVF configuration](https://nvf.notashelf.dev/configuring.html)

## Consumption examples

These examples describe proposed interfaces. Use a real repository and pins after the first release. A package run reads its own configuration and may perform explicit workspace actions. It cannot install Home Manager files.

```sh
nix profile install github:OWNER/aikya
nix run github:OWNER/aikya -- doctor
nix run github:OWNER/aikya -- project resolve .
```

A consumer can build the package without Home Manager.

```nix
# In a consuming flake with nixpkgs and aikya inputs.
packages.x86_64-linux.default =
  aikya.packages.x86_64-linux.core;
```

Standalone Home Manager on Fedora can import the user module. The user supplies `pkgs`, `username`, and `homeDirectory` in the consuming flake.

```nix
homeConfigurations.workstation = home-manager.lib.homeManagerConfiguration {
  inherit pkgs;
  modules = [
    aikya.homeManagerModules.default
    {
      home = { inherit username homeDirectory; stateVersion = "26.11"; };
      targets.genericLinux.enable = true;
      programs.aikya = { enable = true; profile = "development"; };
    }
  ];
};
```

Use the existing Home Manager state version for an existing user. Build with `home-manager build --flake .#workstation`. Review the activation plan and collision list before a later switch.

On NixOS, the consumer can add the system bridge without changing boot, desktop, or system shell settings.

```nix
modules = [
  home-manager.nixosModules.home-manager
  aikya.nixosModules.default
  {
    home-manager.useGlobalPkgs = true;
    programs.aikya.users.engineer = {
      enable = true;
      profile = "development";
    };
    home-manager.users.engineer.home.stateVersion = "26.11";
  }
];
```

The proposed bridge maps the per-user settings to `home-manager.users.<name>.programs.aikya`. The consumer still defines the account. If the consumer already uses Home Manager, it can directly import the user module. System-wide changes require separate consumer options.

On Fedora, keep the kernel, drivers, compositor, host services, active login shell registration, system SSH, and Flatpak desktop applications under the existing system owner. Use Nix for the CLI and the selected managed tools. Prefer host Kitty for the first rollout if a Nix build needs a GPU compatibility wrapper. Test EGL, fonts, Wayland or X11, desktop URI handlers, and clipboard. Set Kitty’s shell by package path. Keep the login shell untouched through the migration.

Use the generic Linux graphics options in the selected Home Manager revision if a Nix graphical app needs host libraries. Test the host Kitty path first. [Home Manager GPU guide](https://github.com/nix-community/home-manager/blob/master/docs/manual/usage/gpu-non-nixos.md)

Manage store-backed configurations with Home Manager. Use a regular writable adapter file only if the application requires it. Avoid a permanent custom Fedora activation system. [Nixpkgs manual](https://nixos.org/manual/nixpkgs/stable/), [Home Manager](https://nix-community.github.io/home-manager/)
