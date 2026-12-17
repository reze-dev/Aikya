# ADR 0006: Reusable Nix Flake and `bin/sync` Coexistence

Status: Accepted (2026-12-18)

## Context and Decision

AIKYA ships a reusable **Nix flake** (`flake.nix`) while retaining `bin/sync` for Fedora and non-Nix hosts.

The **Nix flake** exports `packages`, `apps`, `homeManagerModules`, `nixosModules`, `overlays`, `devShells`, `templates`, and `checks`. The Rust **Cargo workspace** builds offline through `rustPlatform.buildRustPackage` using the committed `Cargo.lock` lockfile.

The `homeManagerModules` output defines typed `programs.aikya` options across `minimal`, `development`, `platform`, and `full` profiles plus NVF Neovim parity. The `nixosModules` output bridges per-user options to Home Manager without altering host boot or desktop settings.

All mutable runtime state remains strictly outside the read-only **Nix store**.

## Coexistence and Single-Owner Path Boundaries

This decision refines ADR 0002 by adding Home Manager as a deployment owner on Nix-enabled systems. Every target configuration path keeps one exclusive owner, either Home Manager or `bin/sync`.

Because `bin/sync` checks `O_NOFOLLOW`, it refuses to overwrite targets that Home Manager manages through **Symbolic link** entries. Users on Fedora or NixOS migrate individual **Managed Layer** groups incrementally and retain **Backup Manifest** rollback for legacy targets.

## Mutable Runtime State Outside the Nix Store

The **Nix store** contains only immutable binaries, static configurations, and pinned editor closures. Mutable files stay in standard user directories:

- Per-project `.aikya.db`, `.aikya.db-wal`, and `.aikya.db-shm` files live inside local project directories.
- **Cross-Project Index** data and legacy **Backup Manifest** archives live under `$XDG_STATE_HOME/aikya/`.
- **Runtime Theme State** files live under `$XDG_CACHE_HOME/aikya/theme/`, `$XDG_STATE_HOME/nvim/base46-theme`, and the six writable theme allowlist paths.
- **Managed Editor** sockets and **File lock** files live under **Runtime Root** (`$XDG_RUNTIME_DIR/ak` or safe fallback).
- Personal files (`~/.gitconfig.local`, `user.fish`, `fish_variables`, `$NOTES_DIR`, Zoxide database) remain writable and unmanaged.

## NVF Neovim Parity

Home Manager modules configure NVF (`nvf`) with pinned plugins, Treesitter grammars, and language tools for offline startup with zero runtime downloads. The legacy `nvim/` profile remains intact for Fedora `bin/sync` deployments and side-by-side rollback checks.

## Considered Options

- **Nix-only deployment:** AIKYA rejects removing `bin/sync` because Fedora workstations without Nix and RHEL SSH targets need regular-file installation.
- **Nix wrapper around `bin/sync`:** AIKYA rejects wrapper-only packaging because NixOS users require typed options, clean **Closure** bounds, and NVF parity.
- **Coexisting Nix Flake and `bin/sync` (chosen):** Each host uses its native owner while sharing one CLI and external runtime state.

## Consequences

- Package-only execution via `nix run` leaves existing user configuration files untouched.
- Live `theme-switch` updates writable **Runtime Theme State** targets without conflicting with immutable **Nix store** configurations.
- `nix flake check` validates offline Cargo builds, module evaluation, NVF parity subsets, keybinding checks, and documentation rules.
