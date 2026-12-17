# AIKYA Deployment & Rollback Guide

AIKYA deploys regular files from this repository into `$HOME` and `$XDG_CONFIG_HOME` using `python3 bin/sync` (`sync.d/*.json`). Every `--apply` records an atomic preimage snapshot under `~/.local/state/aikya/backups/<backup_id>/` so changes can be inspected and reverted safely.

## 1. Preview & Deploy (`bin/sync`)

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

## 2. Roll Back a Deployment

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

## 3. Rolling Back Runtime Theme State

Switching themes (`theme-switch dark|light`) only updates generated cache files under `~/.cache/aikya/theme/`, `~/.local/state/nvim/base46-theme`, and the 6 `runtime_theme_state` files. To revert to dark mode without touching managed configs:

```sh
~/.config/tmux/scripts/theme-switch dark
```

## 4. Legacy Pre-Unification Backups

Pre-unification backup directories under `~/.local/state/ude-{core,dashboard,nvim,secondary}/` are preserved untouched by `bin/sync` for manual reference if needed.
