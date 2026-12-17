# 01: Phase 0 — System audit, keybinding audit, and performance baselines

**What to build:** Establish an evidence-backed Phase 0 baseline before modifying any configurations so downstream architecture and implementation decisions rest on verified system facts. Audit all core and supporting utilities (binaries, versions, shadowing, active configs, integration interfaces), map existing capabilities and redundancies, check every active keybinding surface for conflicts, and record repeatable startup and interaction benchmarks.

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] Inventory of all installed core and supporting utilities records verified paths, versions, executable shadowing, and active configuration ownership without scanning secrets or private keys
- [x] Dependency graph and integration capability matrix identify broken, unused, duplicated, or missing links across Kitty, Tmux, Fish, Neovim, Television, Fzf, Zoxide, Superfile, Starship, Git, Obsidian, and supporting utilities
- [x] Keybinding audit documents all existing bindings across terminal, multiplexer, shell, fuzzy finders, file manager, and editor, flagging every collision or shadowed sequence
- [x] Performance baseline captures repeatable measurements (using `hyperfine` where applicable) for Fish startup, Neovim startup, Tmux session creation, workspace switching, discovery, file routing, and popup launch
- [x] Architectural risk assessment, implementation constraints, and acceptance criteria are recorded and verified from tool output before Phase 1 begins

## Comments

- **Report:** `.scratch/aikya-unification/phase0-audit.md` records the verified read-only Phase 0 tool inventory, repo-vs-live drift summary, dependency/capability matrix, keybinding collision audit, and `hyperfine` performance baselines.
- **`tv` PATH Shadowing:** `/usr/local/bin/tv` (`8,827,280` B, `television 0.15.9`) shadows Fedora RPM `/usr/bin/tv` (`8,630,224` B, `television-0.15.9-1.fc45.x86_64`); flagged for reconciliation so future RPM updates are not masked.
- **`hyperfine` Baselines (`hyperfine 1.20.0`, isolated sockets/temp dirs):**
  - `fish -i -c exit`: `111.6 ms ± 10.3 ms` (`config.fish` eval `88.55 ms`; top contributor `mise activate fish` `17.09 ms`)
  - `nvim --headless +qa`: `22.1 ms ± 5.1 ms`
  - `tmux` cold server + `new-session -d`: `30.5 ms ± 1.4 ms`; warm `new-session` + `kill-session`: `9.1 ms ± 0.2 ms`
  - `fd` project discovery: `10.3 ms ± 1.0 ms`; `sessionizer --startup`: `31.5 ms ± 2.1 ms`; `sessionizer --refresh`: `40.1 ms ± 1.3 ms`
  - `tv list-channels`: `4.5 ms ± 0.4 ms`; `probe-pid`: `15.0 ms ± 3.2 ms`
- **R3 Optional Package Gate (Post-Audit Verification):** 8 of 9 optional §2 packages installed and verified on `PATH`: `cmake 4.3.0` (`/usr/bin/cmake`), `golangci-lint 2.15.0` (`/usr/bin/golangci-lint`), `dlv 1.27.2` (`/usr/bin/dlv`), `helm v4.2.2+gb05881c` (`/usr/bin/helm`), `tofu v1.12.3` (`/usr/bin/tofu`), `ansible [core 2.22.0]` (`/usr/bin/ansible`), `kubectl v1.37.3` (`~/.local/share/mise/shims/kubectl`), and `terraform v1.17.3` (`~/.local/share/mise/shims/terraform`). `oc` is unavailable in standard Fedora/mise repositories and remains an optional graceful-fallback target.
