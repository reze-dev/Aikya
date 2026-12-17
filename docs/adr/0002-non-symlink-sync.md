# ADR 0002: Non-Symlink Regular-File Deployment via Backup-Safe `sync`

`bin/sync` deploys **Managed Layer** configurations as regular files using `O_NOFOLLOW` symlink checks, atomic replacement (`mkstemp` + `fsync` + `chmod` + `os.replace` + directory `fsync`), and `0700` timestamped preimage backups rather than symlinks or GNU Stow.

## Considered Options

- **GNU Stow / symlink farms:** rejected because symlinks silently leak partial live edits back into the git tree, break when targets or parents are symlinks on locked-down hosts, cannot guard post-install local edits on rollback, and fail to distinguish static managed configs from **Runtime Theme State**.
- **Regular-file `sync` with modular `sync.d/*.json` manifests (chosen):** defaults to `--dry-run`, isolates per-milestone manifests (`sync.d/*.json`), verifies `HOME` containment and symlink absence on every path component, preserves personal files (`fish_variables`, `user.fish`, `.gitconfig.local`, built-in `superfile/theme/*`, `~/.local/share/nvim/`, `$NOTES_DIR`), and enforces a post-install fingerprint guard during `--rollback`.

## Consequences

- Downstream milestones register files by adding disjoint `sync.d/<NN>-*.json` fragments without merge conflicts.
- `theme-switch dark|light` writes only to `${XDG_CACHE_HOME:-$HOME/.cache}/aikya/theme/`, `${XDG_STATE_HOME:-$HOME/.local/state}/nvim/base46-theme`, and the six-entry **Runtime Theme State** allowlist so `sync --dry-run` reports zero drift in both `dark` and `light` modes.
