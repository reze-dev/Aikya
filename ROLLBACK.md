# Rollback

## Deployed Nushell and Starship (UDE-02)

Backup ID: `20261206T012320Z-96fa8b21`  
Backup: `~/.local/state/ude-secondary/backups/20261206T012320Z-96fa8b21/`

Close editors or configuration synchronizers writing these files before rollback. From the project workspace:

```sh
# Preview: confirms the live files still match what was installed.
python3 integration/deploy-secondary.py --rollback 20261206T012320Z-96fa8b21

# Restore original Nu and Starship configuration bytes and modes; remove only the installed Nu binary.
python3 integration/deploy-secondary.py --rollback 20261206T012320Z-96fa8b21 --apply
```

If rollback reports a changed file, stop. Keep the backup and merge or copy specific settings manually after inspecting the change. Do not bypass the fingerprint guard. The rollback restores only the two original configs and original absence of `~/.local/bin/nu`. It does not touch history, generated integrations, sessions or services. Fixture rollback was performed and verified; live rollback was previewed, not applied.

## Held core (UDE-01)

No Kitty, Tmux, Fish, Superfile, or Neovim artifacts from UDE-01 were installed. There is nothing to roll back in the live core configuration; leave the five original Tmux worktree modifications intact. Do not copy the workspace trees wholesale over `~/.config`.

## Deployed core release (UDE-03)

Backup ID: `20261207T175216Z-365b19b9`  
Backup: `~/.local/state/ude-core/backups/20261207T175216Z-365b19b9/`

The 16-target UDE-03 core release was deployed live ([evidence/core-release-live-deploy.txt](evidence/core-release-live-deploy.txt)) and rollback preview (`--rollback 20261207T175216Z-365b19b9 --dry-run`) passed (`rc=0`). Close editors or configuration synchronizers writing these files before rollback. From the project workspace, with no other config writer active:

```sh
# Preview only; requires the installed files to match the receipt.
python3 -B integration/core-release/transaction/deploy_core.py --home "$HOME" --rollback 20261207T175216Z-365b19b9 --dry-run

# Only after the preview passes, apply the reverse-order restore.
python3 -B integration/core-release/transaction/deploy_core.py --home "$HOME" --rollback 20261207T175216Z-365b19b9 --apply
```

On conflict or interruption, retain the receipt and stop; do not force the restore. The transaction restores the original Kitty config, Tmux keymaps and sessionizer bytes and modes and removes only the 13 newly installed allowlisted paths. It does not reload applications, stop sessions, or roll back Nushell/Starship or Neovim.

## Deployed Neovim `formatting.lua` Go lint fix

Backup: `~/.local/state/ude-nvim/backups/20261207T175216Z/formatting.lua` (`sha256: 8dce168402c432dfd60f8402ea0e7fa74dffb4f6a7c716f0889040d7b1023121`)

To restore the previous live `formatting.lua` (or pull from your Neovim remote repository):

```sh
cp -p ~/.local/state/ude-nvim/backups/20261207T175216Z/formatting.lua ~/.config/nvim/lua/plugins/formatting.lua
```

## Deployed Dashboard & Tmux Passthrough Fix

Backup: `~/.local/state/ude-dashboard/backups/20261208T035000Z/`

To restore the previous live `tmux/conf/options.conf` and Neovim dashboard files (`dashboard.lua`, `dashboard_image.lua`, `dashboard_art/`, `compile-dashboard-art.py`):

```sh
bk="$HOME/.local/state/ude-dashboard/backups/20261208T035000Z"
cp -a "$bk/tmux/conf/options.conf" "$HOME/.config/tmux/conf/options.conf"
cp -a "$bk/nvim/lua/core/dashboard.lua" "$HOME/.config/nvim/lua/core/dashboard.lua"
cp -a "$bk/nvim/lua/core/dashboard_image.lua" "$HOME/.config/nvim/lua/core/dashboard_image.lua"
cp -a "$bk/nvim/scripts/compile-dashboard-art.py" "$HOME/.config/nvim/scripts/compile-dashboard-art.py"
rm -rf "$HOME/.config/nvim/lua/core/dashboard_art"
cp -a "$bk/nvim/lua/core/dashboard_art" "$HOME/.config/nvim/lua/core/dashboard_art"
```
