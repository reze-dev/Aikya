# AIKYA Deployment and Rollback Guide

AIKYA deploys on NixOS through its reusable flake (`flake.nix`) and on Fedora or non-Nix Linux through `python3 bin/sync` (`sync.d/*.json`).

## 1. NixOS Flake Activation and Rollback (Primary)

Record the current system generation before activating a new build:

```sh
sudo nix-env --list-generations --profile /nix/var/nix/profiles/system | tail -n 5
```

Test before switching, and roll back anytime to the previous generation:

```sh
# 1. Build without activating
sudo nixos-rebuild build --flake .#<host>

# 2. Activate temporarily (does not change the boot menu)
sudo nixos-rebuild test --flake .#<host>

# 3. Roll back to the previous generation
sudo nixos-rebuild switch --rollback

# 4. Commit a verified generation
sudo nixos-rebuild switch --flake .#<host>
```

Keep `home-manager.backupFileExtension = "aikya-bak";` enabled during initial cutover so existing regular files are backed up rather than overwritten. Mutable state (`.aikya.db`, `$XDG_STATE_HOME/aikya/`, Tmux state, and shell history) stays outside `/nix/store` and survives generation rollbacks.

## 2. Preview and Deploy on Fedora or Non-Nix Linux (`bin/sync`)

Every `bin/sync --apply` records an atomic preimage snapshot under `~/.local/state/aikya/backups/<backup_id>/` so changes can be inspected and reverted safely.

```sh
# Default mode: read-only dry-run (makes zero filesystem changes)
python3 bin/sync --dry-run

# Apply deployment (creates 0700 backup receipt under ~/.local/state/aikya/backups/)
python3 bin/sync --apply
```

### Preserved Personal & Excluded Paths
`bin/sync` never modifies, truncates, or deletes:
- `~/.config/fish/fish_variables`, `~/.config/fish/user.fish`
- `~/.gitconfig.local`
- Built-in `~/.config/superfile/theme/*` (outside `aikya-active.toml` and `tmux-{dark,light}.toml`)
- `~/.local/share/nvim/` and `~/.local/state/nvim/` runtime data
- `$NOTES_DIR` or existing `~/Notes` files
- Legacy `~/.local/state/ude-*` directories
- Excluded tool paths (`~/.config/nushell/`, `~/.local/bin/nu`, `~/.config/lazygit/`)

## 3. Roll Back a Deployment (`bin/sync`)

Close active editors or other configuration writers before rolling back. List available backup IDs in `~/.local/state/aikya/backups/`, then preview before applying:

```sh
# 1. Inspect available backups
ls -1 ~/.local/state/aikya/backups/

# 2. Preview rollback (verifies receipt and post-install SHA-256 fingerprint guard)
python3 bin/sync --rollback <backup_id> --dry-run

# 3. Apply rollback only after preview succeeds
python3 bin/sync --rollback <backup_id> --apply
```

### Post-Install Fingerprint Guard
If a managed file was edited on disk after `bin/sync --apply`, `--rollback` intentionally fails (`exit 1`) rather than overwriting your manual changes. Inspect the diff against `~/.local/state/aikya/backups/<backup_id>/preimages/`, merge what you want to keep, and handle that file manually.

## 4. Rolling Back Runtime Theme State

Switching themes (`theme-switch dark|light`) only updates generated cache files under `~/.cache/aikya/theme/`, `~/.local/state/nvim/base46-theme`, and the 6 `runtime_theme_state` files. To revert to dark mode without touching managed configs:

```sh
~/.config/tmux/scripts/theme-switch dark
```

## 5. Legacy Pre-Unification Backups

Pre-unification backup directories under `~/.local/state/ude-{core,dashboard,nvim,secondary}/` are preserved untouched by `bin/sync` for manual reference if needed.
