# Nix Packaging Specification

This document defines the independent AIKYA Nix flake, offline Cargo build contract, and Home Manager profiles. It also covers NVF parity, the NixOS bridge, and `bin/sync` coexistence.

## Independent Flake Structure and Outputs

AIKYA ships an independent `flake.nix` at the repository root. It supports clean-source offline builds on Linux x86-64 and expands to AArch64 after native verification.

| Flake Output | Purpose | Consumers |
|---|---|---|
| `packages.${system}.core` | Builds `aikya` CLI and packaged shell and Lua helpers | Standalone `nix profile`, Home Manager, NixOS |
| `packages.${system}.default` | Alias to `packages.${system}.core` | Default `nix build` and `nix run` |
| `apps.${system}.default` | Runs the `aikya` executable | `nix run . -- doctor` |
| `overlays.default` | Exposes `pkgs.aikya` through one `callPackage` recipe | External NixOS or Home Manager flakes |
| `homeManagerModules.default` | Provides `programs.aikya` options and profile presets | NixOS Home Manager and Fedora standalone Home Manager |
| `nixosModules.default` | Bridges `programs.aikya.users.<name>` onto Home Manager | NixOS hosts using `home-manager.nixosModules` |
| `devShells.${system}.default` | Supplies Rust, Cargo, `clippy`, `rustfmt`, `sqlite`, and check scripts | Local repository contributors |
| `templates.default` | Example consuming flake with profile and user paths | Downstream users |
| `checks.${system}` | Runs `cargo test`, `keybinds-check`, schema eval, and NVF smoke checks | CI and `nix flake check` (`D-13`) |

## Offline Cargo Build Contract (`cargoLock.lockFile`)

Build `packages.${system}.core` using `pkgs.rustPlatform.buildRustPackage` with a committed `Cargo.lock` and zero network access during compilation (`D-13`).

```nix
rustPlatform.buildRustPackage {
  pname = "aikya";
  version = "0.1.0";
  src = lib.cleanSource ./.;
  cargoLock.lockFile = ./Cargo.lock;
  nativeBuildInputs = [ pkgs.installShellFiles pkgs.pkg-config ];
  buildInputs = [ pkgs.sqlite ];
  postInstall = ''
    installShellCompletion --cmd aikya \
      --fish <($out/bin/aikya completion fish) \
      --bash <($out/bin/aikya completion bash)
  '';
}
```

- Pin every Cargo dependency in `Cargo.lock` so `nix build` and `nix flake check` run offline inside the Nix sandbox.
- Configure `rusqlite` cleanly so Nix builds link system `pkgs.sqlite` while non-Nix Cargo builds can enable `bundled` if needed.
- Stage runtime scripts, layout templates, and Lua RPC helpers in `$out/share/aikya/` with stable sibling file paths (`D-05`).
- Avoid mutating global `PATH` inside wrapped tools so project `cargo`, `zig`, `go`, `xmake`, and `uv` toolchains remain project-controlled.

## Home Manager Module and Profiles

All configuration generation gates behind `programs.aikya.enable = false` by default. Disabled modules emit zero files and add zero packages (`REQ-07`).

### Four Built-In Profiles

| Profile | Enabled Defaults | Intended Host |
|---|---|---|
| `minimal` | `aikya` CLI, Tmux, Fish, `Keybinding Registry` reference | Headless servers, SSH targets, minimal workstations |
| `dev` | `minimal` plus NVF Neovim, Git, `delta`, `fzf`, `zoxide`, selected toolchains | Primary software engineering workstations |
| `platform` | `minimal` plus read-only infra CLI wrappers (`kubectl`, `helm`, `k9s`, `btop`), context channels | Platform and SRE workstations |
| `full` | `dev` and `platform` plus Kitty, `tv`, `spf`, Starship, `glow`, `bat`, theme switch, notes | Complete graphical Linux desktop |

### Option Groups (`programs.aikya.*`)

- `enable` (`bool`, default `false`) and `profile` (`enum [ "minimal" "dev" "platform" "full" ]`, default `"minimal"`).
- `package` (`package`, default `pkgs.aikya`) and `shell.fish.package` (parameterized Fish binary path replacing hardcoded `/usr/bin/fish`, fixing `D-15`).
- `workspace.tmux.enable`, `workspace.projectRoots`, `workspace.maxDepth`, and `workspace.startup`.
- `editor.enable`, `editor.package`, and `editor.appName` (default `"aikya-nvim"` for pilot isolation).
- `discovery.television.enable`, `discovery.fzf.enable`, and `discovery.zoxide.enable`.
- `theme.variant` (`"dark" | "light"`), `theme.switch.enable`, and `keybindings.enable`.
- `notes.enable`, `notes.vaults`, `notes.projects`, and `notes.launcher`.
- `toolchains` (`rust`, `zig`, `go`, `cpp`, `python` typed toggles) and `platform` toggles.
- `ai.launch.enable` (`bool`, default `false`). It exposes existing `ai-launch` without modifying provider configs.

## NVF Neovim Parity

On NixOS, AIKYA packages Neovim through NVF (`NVIM_APPNAME=nvf`). It avoids runtime `vim.pack` and Mason downloads (`D-07`, `D-13`).

1. Pin the NVF flake input revision in `flake.lock` and map `nvim/` options to typed NVF modules.
2. Bundle Treesitter grammars and queries in Nix. Disable runtime parser and Mason installs on immutable hosts (`REQ-08`).
3. Preserve core workflows: Snacks, Oil, Blink, Harpoon, Gitsigns, Neotest, DAP, `:Build`, `:Run`, `:Tasks`, and dashboard.
4. Bridge `theme-switch` and `aikya theme set` to call `core.theme.apply` and NVF `michi_theme` (`D-07`).
5. Keep `~/.config/nvim/init.lua` untouched when piloting `editor.appName = "aikya-nvim"` so rollback remains instant.

## NixOS Module Bridge

`nixosModules.default` connects system-level user declarations to Home Manager without touching boot loaders, graphics drivers, or system shells.

```nix
{
  imports = [
    home-manager.nixosModules.home-manager
    aikya.nixosModules.default
  ];
  programs.aikya.users.engineer = {
    enable = true;
    profile = "dev";
  };
}
```

- Verify that the consumer configuration imports `home-manager` before evaluating `programs.aikya.users`.
- Forward each user attribute set strictly to `home-manager.users.<name>.programs.aikya`.
- Leave compositor (`niri`), desktop portals, and Flatpak runtimes to the consumer flake.

## Zero Mutable State in Nix Store

Nix store paths under `/nix/store` remain read-only and world-readable. AIKYA keeps every mutable runtime, database, cache, and personal file outside `/nix/store`.

| Mutable State | Runtime Location | Owner |
|---|---|---|
| Project database | `<project_root>/.aikya.db` | `aikya-store` |
| Cross-project index | `$XDG_STATE_HOME/aikya/registry.db` | `aikya-store` |
| `Runtime Root` sockets | `$XDG_RUNTIME_DIR/ak/` or `/tmp/ak-<uid>/ak/` (`0700`) | `aikya-adapters` and Tmux helpers |
| `Runtime Theme State` | `$XDG_CACHE_HOME/aikya/theme/`, `$XDG_STATE_HOME/nvim/base46-theme`, and 6 allowlist files | `theme-switch` and `aikya theme set` |
| Zoxide and Fish state | `$XDG_DATA_HOME/zoxide/`, `~/.config/fish/fish_variables`, `user.fish` | Zoxide and Fish |
| Notes and backups | `$NOTES_DIR` or `~/Notes`, `$XDG_STATE_HOME/aikya/backups/` | User, `bin/sync`, and `aikya backup` |

## Coexistence With `bin/sync` on Fedora (`D-06`)

AIKYA enforces a strict single-owner rule per file path so Home Manager and `bin/sync` never fight over the same target (`D-06`).

- On **NixOS**, Home Manager owns all declarative files under `~/.config/`, and `bin/sync` stays inactive on Home Manager paths (`D-06`).
- On **Fedora**, users can install `aikya` via `nix profile install` (`REQ-13`) while `bin/sync` continues deploying regular files from `sync.d/*.json`.

### Fedora Migration Procedure

1. Back up colliding regular files before Fedora migration.
2. Disable matching `sync.d/` fragments and activate Home Manager one feature group at a time (`J-04`).
3. Keep host Kitty, Flatpak Obsidian, system SSH, kernel, and RPM login shells under Fedora OS ownership during rollout.
4. Retain `bin/sync --rollback <backup_id>` with its SHA-256 fingerprint guard for recovering pre-migration Fedora files.
