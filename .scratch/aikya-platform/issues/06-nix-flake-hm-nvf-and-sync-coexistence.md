# 06: Deliver Nix Flake, NVF Parity, Unified Theme Switching, and CI Checks

**Lane:** Lane 6 (Nix Flake, Home Manager, NVF, Themes, `bin/sync`, and CI)
**Blocked by:** None (Stage A locked architecture and `Cargo.lock` baseline)
**Status:** ready-for-agent
**Covers:** `D-05`, `D-06`, `D-07`, `D-13`, `D-15`, `REQ-07`, `REQ-08`, `REQ-10`, `REQ-11`, `REQ-13`, `REQ-15`

## Owned Files

Modify only these paths:

- `flake.nix`
- `flake.lock`
- `nix/**`
- `.github/**`
- `bin/sync`
- `sync.d/**`
- `tmux/scripts/theme-switch`
- `tmux/scripts/theme-gen`
- `tmux/scripts/theme-rpc.lua`
- `tmux/scripts/_theme-env.sh`
- `tmux/themes/**`
- `nvim/lua/core/theme.lua`
- `nvim/lua/core/pack.lua`
- `nvim/scripts/**`
- `fish/conf.d/aikya-theme.fish`
- `kitty/active-theme.conf`
- `kitty/rosepine-dark.conf`
- `kitty/rosepine-light.conf`
- `bat/**`
- `btop/**`
- `glow/**`
- `k9s/**`
- `starship.toml`
- `superfile/**`
- `television/config.toml`
- `television/themes/**`
- `git/**`
- `tests/run_all.py`
- `tests/test_sync.py`
- `tests/test_theme_switch.py`

Do not modify `crates/**`, `templates/**`, `kitty/kitty.conf`, `tmux/conf/**`, or `registry/keybinds.toml`.

## Scope and Requirements

1. Author `flake.nix` and `flake.lock` exposing `packages.${system}.core`, `default`, `apps.default`, `overlays.default`, `homeManagerModules.default`, `nixosModules.default`, `devShells.default`, `templates.default`, and `checks.${system}` ([nix-packaging.md](../../../docs/architecture/nix-packaging.md)).
2. Build `aikya` offline using `cargoLock.lockFile = ./Cargo.lock`. Install completions and stage runtime helpers under `$out/share/aikya/` (`D-05`, `D-13`).
3. Implement `homeManagerModules.default` with `programs.aikya.enable = false`, four profiles (`minimal`, `dev`, `platform`, `full`), and parameterized `shell.fish.package` (`D-15`, `REQ-07`).
4. Implement `nixosModules.default` forwarding `programs.aikya.users.<name>` to Home Manager without touching boot, graphics, or system login shells.
5. Implement NVF Neovim parity under `nix/`. Bundle Treesitter offline, disable runtime downloads, and add a consumer asset option for `nvim/assets/` (`R-05`, `REQ-08`).
6. Fix `D-07` in `theme-switch`, `theme-gen`, `theme-rpc.lua`, and `theme.lua`. Update `core.theme`, NVF `michi_theme`, Kitty, Tmux, and `Runtime Theme State` (`REQ-15`).
7. Fix `D-06` in `bin/sync` and `sync.d/*.json`. Seed `active.theme`, refuse Home Manager symlink collisions, and keep `--rollback` fingerprint guards (`REQ-10`).
8. Fix `D-13` in `tests/run_all.py`, `nvim/scripts/`, and `nix/checks/`. Separate offline checks from host plugins, network calls, and GUI probes.
9. Verify `nix run . -- doctor` works on isolated homes without altering pre-existing configuration hashes (`REQ-13`).

## Acceptance Criteria

- [ ] Run `nix build .#core` and `nix flake check` completely offline on Linux x86-64 with zero network fetches (`D-13`, `REQ-07`).
- [ ] Evaluate Home Manager with `programs.aikya.enable = false` confirming zero emitted files and zero added closure packages (`REQ-07`).
- [ ] Evaluate all four profiles (`minimal`, `dev`, `platform`, `full`) and assert parameterized `shell.fish.package` paths (`D-15`).
- [ ] Boot the packaged NVF Neovim profile offline in an isolated home verifying dashboard, LSP config, and zero runtime downloads (`REQ-08`).
- [ ] Verify `theme-switch dark` and `light` update `core.theme` and NVF live sockets while `bin/sync --dry-run` reports zero drift (`D-07`, `REQ-15`).
- [ ] Test Home Manager collision refusal, rollback, and Fedora `bin/sync --apply` and `--rollback` in disposable homes (`D-06`, `REQ-10`).
- [ ] Verify `nix run . -- --help` and `nix run . -- doctor` leave pre-existing user configuration hashes untouched (`REQ-13`).
- [ ] Run `python3 tests/run_all.py` offline suites plus `tests/test_sync.py` and `tests/test_theme_switch.py` with full passes (`D-13`).

## Comments

- Ready for Stage B Lane 6 execution.
