# J–L. Migration, delivery, and validation

## J. Incremental migration

Use one owner for each configuration path. Keep the old entry points operational until their replacements pass the applicable tests.

| Step | Prerequisite and components | Action and expected result | Verify and roll back |
|---|---|---|---|
| J-01 Record the baseline | Fedora access, selected NixOS host, repo snapshot, and private fixtures. | Record effective paths, executable versions, plugin revisions, owners, and current user workflows. Record Fedora TV precedence and the active editor wrapper. | Compare path and owner maps. No activation occurs. |
| J-02 Stabilize the shell implementation | D-01 to D-04 fixtures reproduce the observed behavior. | Correct session recovery and typed file selection. Keep the names, useful keys, and user-facing fallback. | Run the fixtures on both hosts. Restore the previous helper package or restore the legacy backup ID if deployment fails. |
| J-03 Add the Rust package in parallel | Approved CLI and state contracts. | Build and run the core package explicitly. Leave Kitty, Fish, Tmux, and the editor on their current entry points. | Compare CLI output and shell helper behavior on the same fixture. Remove the test profile or point back at the old binary. |
| J-04 Pilot Home Manager on Fedora | Nix and standalone Home Manager already available. Backups of selected paths. | Build the generation. Pilot an alternate editor profile and private Tmux server. Transfer Fish or Kitty only after successful standalone operation. | Compare post-activation paths and read-only capabilities. Activate the prior generation. Restore backed-up files only after prior ownership returns. |
| J-05 Pilot Home Manager on NixOS | Existing consumer flake and enabled Home Manager integration. | Add the AIKYA module to one user. Keep the current Michi editor and an alternate AIKYA profile during comparison. | Test shell, desktop, and editor workflow parity. Reapply the previous Home Manager or NixOS generation. |
| J-06 Transfer integrations in groups | Workspace and editor behavior pass independently. | Transfer discovery, Git, notes, theme, toolchains, and platform features individually. Replace each old path after its tests pass. | Disable the feature and activate the prior generation on failure. Keep data owned by native applications. |
| J-07 Retire duplicate deployment paths | Both host pilots and documented rollback pass. | Stop using legacy sync for paths that Home Manager owns. Retain backup reading and recovery for previous installs. | Check every path owner and whether package-only operation still works. Keep a supported legacy release reference. |

### Fedora procedure

1. Record each selected executable, version, and configuration owner.
2. Save the legacy sync backup ID if one exists.
3. Save colliding user files in a private backup location.
4. Build the standalone Home Manager configuration.
5. Inspect the generated file paths for collisions.
6. Test the generation with a separate editor profile.
7. Test workspace commands on a private Tmux server.
8. Activate one verified feature group.
9. Check Kitty, clipboard, fonts, editor, and URI handling.
10. Record the resulting generation identifier.

If activation fails, apply the previous generation. If a legacy file must return, restore it after Home Manager releases the path. If a running Tmux process uses an old configuration, keep it alive until its user can detach safely.

For NixOS, use the same pilot sequence for the target user. Keep host graphics and desktop settings with the consumer. Apply a NixOS generation change only when system integration requires one.

## K. Dependency-aware roadmap

Estimates are engineer days. Several lanes can run independently after the relevant interfaces are stable. The plan keeps Phases 0–9. It moves basic checks into each phase and puts an early NVF pilot beside the core CLI work.

| Phase | Objective and work | Prerequisites and deliverable | Acceptance, risk, and rollback |
|---|---|---|---|
| 0 Baseline | Record the repository, runtime tests, versions, ownership, rules, and measured timings. | Deliver this audit and gather remaining external evidence. | Reproduce D-01. Keep Fedora and NixOS evidence distinct. Risk is host mismatch. This phase has no deployment. |
| 1 Architecture | Approve schema, context, process contracts, workspace and editor ownership, and ADR change. | Phase 0 findings and user decisions. Deliver examples and contract fixtures. | Fixtures cover identities and failure behavior. Risk is premature API stability. Keep the contracts internal until tested. |
| 2 Corrections | Fix D-01 through D-04 and D-09 in currently used interfaces. Simplify destructive choices. | Phase 1 selection and target contracts. Deliver portable shell bridge and regression tests. | Existing interactive workflows pass. Risk is behavior drift. Keep older helpers deployable. |
| 3 Rust CLI | Implement context, Tmux, editor route, errors, and doctor. | Phase 1 and regression fixtures from Phase 2. Deliver the first command set. | REQ-01 through REQ-04. Risk is duplicate state. Keep CLI paths opt-in. |
| 4 Packaging | Build core, app, overlay, checks, and examples. | Stable Cargo lock and core CLI. Deliver a public-source-only build. | REQ-07. Risk is closure and PATH conflict. Retain development and prior packages. |
| 5 Declarative configuration | Add HM modules, NVF parity, theme generation, and key registry. | Phase 1 ownership, package interface from Phase 4. Start NVF parity independently after Phase 1. | REQ-08 and schema checks. Risk is parity loss. Use a separate editor profile and prior generation. |
| 6 Deployment | Run standalone Fedora and integrated NixOS pilots. Verify disabled features. | Packages, selected feature modules, backup and ownership maps. | REQ-07 and REQ-10. Risk is file collision. Use generation rollback and guarded backup restore. |
| 7 Workflow features | Add focused task, notes, Git, platform, and optional launch improvements. | Phases 3–6 contracts. Deliver each feature independently. | REQ-05 and REQ-06. Risk is optional dependency growth. Disable a feature per module. |
| 8 Validation | Run full host, GUI, performance, failure, and rollback gates. | All first-release features. Deliver versioned evidence. | REQ-08 through REQ-12. Risk is environment variance. Revert affected options or package pins. |
| 9 Release | Review source rights and privacy. Publish docs, changelog, examples, checks, and signed version record if the project uses signing. | Phase 8 release decision and approved publication. | A clean consumer builds known pins. Risk is a bad version. Keep the prior release addressable. |

Critical path is context contracts → workspace and editor corrections → Rust → package → module activation → platform and NVF acceptance → release. The NVF parity lane, documentation validation design, key mapping fixtures, and read-only platform fixtures can start after Phase 1. They join the critical path at the target deployment checks.

## L. Requirements and acceptance

The table defines release requirements. Proposal tables in the other documents contain design recommendations. Use the IDs below in test names and review evidence.

| ID | Condition and input | Required output or behavior | Verification |
|---|---|---|---|
| REQ-01 | A normal or linked Git worktree path, child path, or symlink in a local context. | Resolve the physical worktree root. Use separate identities for linked worktrees. | Unit and Git fixture tests. Equal IDs across aliases and unequal IDs across linked roots. |
| REQ-02 | 20 concurrent workspace requests for one root and requests for another root. | Exactly one managed session per root per server. A renamed session retains identity. | Private Tmux fixture. Count sessions and verify exact canonical paths. |
| REQ-03 | Valid, missing, or stale editor metadata and a file selection. | Use exactly one verified editor when available. Return exit 3 without implicit creation. Reject stale identity. | Private Tmux and real Neovim RPC. Count processes and compare buffer and cursor. |
| REQ-04 | Valid request, missing binary, malformed config, cancellation, and timeout. | Emit the defined exit status. Emit one JSON result on stdout when requested. Preserve interactive streams. | CLI integration and child-process tests. Parse stdout and assert exit status. |
| REQ-05 | Discovery under an untrusted project and a later explicit task request. | Discovery performs zero project commands. Execution uses the selected cwd and argv. | Static manifest fixture and harmless execution sentinel. |
| REQ-06 | Two infrastructure contexts and a change in the native default. | The request uses the selected target. Preview performs zero writes. Output distinguishes zero results from failure. | Stub argv tests and a local test cluster with read-only credentials. |
| REQ-07 | Clean source, locked dependencies, and minimal feature selections. | Build the core and evaluate the modules. Disabled optional programs are absent from the closure and enabled files. | `nix flake check` plus closure inspection. Start with x86-64. |
| REQ-08 | Existing Neovim fixture set and a clean NVF home. | Dashboard and mapped workflows pass. First launch works offline. Runtime installers perform zero downloads. | Headless and PTY parity tests plus manual GUI dashboard comparison. |
| REQ-09 | Local Kitty/Tmux and RHEL 9/10 SSH sessions. | Native remote shell and Tmux work without AIKYA. Local startup has zero unintended remote effects. | Launch from both target versions. Record package versions, terminal features, and argv. |
| REQ-10 | Existing regular files, Home Manager links, and mutable personal data. | Activation either succeeds for the selected paths or reports a collision. Rollback restores prior ownership and file contents. | Isolated Fedora and NixOS homes. Verify modes, links, and file hashes. |
| REQ-11 | New or changed persistent technical content. | Versioned automated check results and per-document manual review record exist. | Documentation fixture checks and independent Issue 9 review. |
| REQ-12 | Fixed fixture sizes, warm state, and no network. | Meet the proposed latency and process targets below after the baseline gate. | Produce raw samples and compare like-for-like builds. |
| REQ-13 | Package-only `nix run` and a pre-existing user configuration. | Help and explicit commands work. Configuration file hashes and ownership remain the same. | Isolated HOME test at package entry point. |
| REQ-14 | Optional AI launch or capture for a selected worktree. | Launch receives the chosen cwd and native argv. Capture writes only after explicit request. | Dummy program test. Verify existing provider and orchestration files are untouched. |
| REQ-15 | Both theme variants and supported local UI profiles. | Essential text remains legible. Runtime variant changes work through supported interfaces. | Contrast formulas and manual GUI checks. Check cold and live Neovim behavior. |

## Test execution plan

| Test class | Environment and case | Acceptance or disposition |
|---|---|---|
| Rust unit | Root rules, byte paths, cache keys, schema, stable errors. | Deterministic and offline. Run in flake checks. |
| Rust integration | CLI child process calls and machine/human output. | Assert argv, cwd, output boundaries, and exit code. Run in flake checks. |
| Property-based | Optional generator for path encoding and Git record boundaries. | Round trip bytes and reject malformed records. Add when fixture coverage is insufficient. |
| Native adapter | Dedicated Tmux sockets, Neovim RPC, Git temp repositories, TV/Fzf PTYs, missing applications. | Count instances, verify native behavior, and test default/alternate sockets. Run in flake checks on builders that permit Unix sockets. |
| Config evaluation | Home Manager/NixOS option assertions, generated JSON, themes, and keys. | Check typed settings and invalid combinations. Run in flake checks. |
| Builds | Core closure, package app, and offline editor closure. | Verify executable, documentation, completion, and dependency set. Run in flake checks. |
| Home Manager activation | Disposable home with preserved regular files and symlink conflicts. | Verify dry-run, collision refusal, transfer, and rollback. Run in VM or isolated external job. |
| NixOS module | VM with two users and a base configuration. | AIKYA affects only enabled users. No required change to boot or desktop. |
| Fedora standalone | Actual Fedora VM, versioned Nix profile, host tools, Home Manager. | Validate installation and rollback without changing host RPM ownership. |
| End-to-end | User workflow tables with isolated GUI and PTY cases. | Run select/open/recovery cases. GUI for Kitty/Obsidian and clipboard. No production endpoints. |
| Failure recovery | Dead socket, PID reuse proof, partial file publication, missing binary, long path, and interrupt. | No duplicate state or leaked owned process. Return actionable status. |
| Security and trust | Passive repository open, process argument fixture, wrong owner and permissions, and read-only contexts. | No unintended command, network operation, or unsafe write. |
| Performance | Same host, versions, fixtures, cold and warm samples. | Report median and p95. Use a dedicated host for timing gates. |
| Portability | Fedora, NixOS, RHEL 9, RHEL 10, two terminal types, optional AArch64. | Record actual versions and skip reasons. Advertise only verified combinations. |
| Documentation | Pinned checks and manual STE review. | Run format and structure checks in flake checks. Require separate manual review. |

The earlier Python runner includes a configuration-dependent Neovim check and can use real host plugins. Separate those prerequisites before CI use. Use private HOME, XDG paths, Git config, socket paths, and a controlled PATH in every runtime test.

### Independent results

- Fish parsed each repository Fish file successfully with `fish -N -n`. Bash parsed 40 scripts. The audit parsed eight JSON files and 33 TOML files in the inspected configuration tree.
- The registry checker accepted 193 declarations in seven layers. It reported zero collisions and zero unresolved shadows.
- The nine sync tests passed with temporary home directories.
- The isolated Python runner executed 102 tests. It reported 64 passes, 15 failures, 22 errors, and one skip. Tmux socket creation returned `Operation not permitted` under the sandbox. Other failures included missing commands in restricted PATH and a Zoxide fixture database path mismatch. A fixture test with destructive branches exited 127 before it reached those branches.
- A narrowly scoped private Tmux test outside the sandbox reproduced D-01. In an environment without a UTF-8 locale, the Tmux response changed the tab to an underscore. Startup then selected the Runway. With `LANG=C.UTF-8`, the project root recovered its session. A subdirectory selected the Runway in both cases.
- The private lifecycle suite outside the sandbox passed 10 of 11 tests. Zoxide 0.11.0 wrote `db.txt`, while the test expected `db.zo`. Its stable CLI query worked.
- The full Neovim and Tmux component suites, the physical GUI, Fedora, and RHEL remain unverified. The Neovim suite includes optional network-dependent fixtures. The public package and modules do not exist yet.

### Measured performance

The table gives median and p95 in milliseconds from 20 runs after three warm-up runs. It uses the audit NixOS host, isolated user paths, and a temporary repository. The stock Tmux run included server creation and cleanup.

| Workload | Median | p95 |
|---|---:|---:|
| Fish interactive with `-N` | 8.88 | 10.32 |
| Fish interactive with repository XDG configuration | 92.62 | 111.43 |
| Neovim `-u NONE -i NONE` headless | 12.03 | 19.27 |
| Stock Tmux cold creation plus cleanup | 16.58 | 18.76 |
| Fd over 250 files | 7.02 | 8.04 |
| Git porcelain over 250 untracked files | 2.45 | 3.00 |
| Sessionizer refresh over one fixture root | 28.40 | 34.01 |

The Fish run used available host tools. It lacked TV and mise. The Neovim run measured the binary through the installed wrapper with explicit config bypass. Neither is a full Fedora configuration result.

Hydrogen reported Fish at 146.0 ms mean after integration, up from 111.6 ms. It reported configured Neovim at 22.7 ms mean and cold Tmux at 39.2 ms mean. Different home directories, versions, and statistics prevent a direct regression claim. [Historical benchmark](../benchmarks.md)

### Proposed performance targets

These values are acceptance targets, pending a same-host reference. Keep test parameters and samples with the release report. Use p95 for latency and peak or median for resources as indicated.

| Operation | Target and measurement |
|---|---|
| Fish interactive | p95 at most 120 ms on each pilot. Compare the same initialized PATH and profile. Track each startup child. |
| Configured Neovim | p95 at most 1.15 times the verified legacy profile on the same host. Time first dashboard and first completion separately. |
| Tmux creation and workspace selection | p95 at most 60 ms for cold session creation and 50 ms for warm selection. Separate server creation and picker wait. |
| Project and file discovery | p95 at most 100 ms for a warm 1,000-directory cache query and 250 ms for 10,000 local indexed candidates. |
| Editor routing and popup | p95 at most 100 ms for a warm verified RPC route and 150 ms to paint a popup. Exclude user input. |
| Git status and idle cost | p95 at most 40 ms for a 1,000-file fixture. Zero AIKYA periodic status processes over 60 idle seconds. |
| Evaluate, build, and activate | Record cold and warm wall time. Establish a first clean baseline and limit later median regression to 20% on the same builder. Separate fetching, build, and activation. |
| Runtime memory and background CPU | Zero persistent AIKYA process at idle. Measure host application RSS and CPU over 60 seconds. Keep CLI peak RSS below 32 MiB for a 10,000-record fixture. |

Measure the configured Neovim, popup, workspace selection, editor routing, Nix evaluation, build, activation, and idle resource use during the pilot. The audit has no independent measurements for those operations. Reduce repeated discovery and startup work before changing decorative behavior.
