# 02: Shared integration contracts, ADRs, and keybinding conflict validator

**What to build:** Define the shared architectural rules and contracts so every integrated tool interoperates predictably with clear ownership boundaries, deterministic fallbacks, and zero keybinding collisions. Record key design choices as ADRs and provide an automated keybinding registry and conflict validator that checks bindings across all integrated applications and produces human-readable keybinding documentation.

**Blocked by:** 01: Phase 0 — System audit, keybinding audit, and performance baselines

**Status:** resolved

- [x] Shared integration contracts specify explicit inputs, outputs, exit codes, concurrency/locking, socket/pane validation, path safety (spaces, Unicode, symlinks, leading dashes), cleanup, and graceful fallback when optional tools are absent
- [x] Security and trust contracts cover untrusted repository hook/env refusal, non-destructive Git defaults, read-only infra defaults, and enterprise Linux SSH isolation
- [x] Architectural decision records document ownership boundaries, native-first / zero-daemon architecture, non-symlink deployment, and discovery tool division (`tv` vs `fzf` vs `zoxide`)
- [x] Centralized keybinding registry declares bindings across Kitty, Tmux, Fish, Fzf, Television, Neovim, and Superfile, fails validation on conflicting chords or shadowed sequences, and generates human-readable keybinding documentation

## Comments

- **Deliverables:**
  - `docs/contracts.md`: Formalized shared integration contracts for session/worktree identity, private `$XDG_RUNTIME_DIR/ak/ed/<key8>/nvim-managed-<id8>.sock` sockets (`<= 100` bytes `sun_path`, `flock -w 15`, 6-point `metadata_valid` + `probe-pid`), NUL-framed verbatim path safety, `spf-cd`/`spf-route` → `spf-editor` file & directory routing, `theme-switch dark|light` + `runtime_theme_state` drift invariance, backup-safe `sync` CLI, optional-tool fallback (`oc`), untrusted repo hook/env refusal, non-destructive Git/read-only infra defaults, and RHEL 9/10 `tmux 3.2a+` SSH isolation.
  - `GLOSSARY.md` and `docs/adr/{0001-ownership-and-zero-daemon,0002-non-symlink-sync,0003-discovery-division-tv-fzf-zoxide,0004-worktree-and-ssh-isolation}.md`: Canonical domain terminology and architectural decision records.
  - `registry/keybinds.toml` and `scripts/keybinds-check`: Collision-free 7-layer keybinding registry (`kitty`, `tmux`, `fish`, `fzf`, `television`, `neovim`, `superfile`) and validator/generator (`--check`, `--generate`, `--verify-configs`).
- **Verification:**
  - `scripts/keybinds-check --check` → exit `0` (`192` bindings validated across `7` layers; `0` collisions, `0` unresolved shadows).
  - `python3 -m unittest tests/test_keybinds.py` → `Ran 15 tests ... OK` (15/15 passing).
