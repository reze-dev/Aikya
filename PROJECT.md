# Unified Developer Environment

## Scope and baseline

This is a user-level integration on Fedora Linux 45 COSMIC. The workspace is not a Git repository. Its `tmux/` subtree and the live `~/.config/tmux` are separate Git working trees with the same five pre-existing edits. Live app configurations are regular files in `~/.config`, not Home Manager outputs or symlinks. This project does not manage the orchestration harness.

| Layer | Installed baseline | Responsibility |
|---|---|---|
| Kitty | 0.48.2 | OS window, font/rendering, desktop clipboard |
| Tmux | 3.8 | Session and window ownership, recovery, copy mode, popup entry points |
| Neovim | 0.13.0-dev | IDE, Oil, Harpoon, Base46, lualine, existing language tooling |
| Fish / Nushell | Fish 4.9.3; Nu not on baseline PATH | Fish for daily interactive work; Nu for structured data |
| FZF / Superfile | 0.75.0 / 1.6.1 | Selection versus broader filesystem management |
| Starship | 1.27.0 | Shell context and command status |
| Obsidian | Not installed; no known vault configured | Optional, explicit local vault only |
| Rex / Rune | 1.0.1 / 0.16.4 | Optional independent workspace over the existing personal Unix socket |

The baseline uses Rosé Pine across most terminal layers. Neovim is native Lua and `vim.pack`, not Nix/NVF. Kitty's existing MonoLisa and the installed JetBrainsMono Nerd Font can coexist. The baseline Tmux already has event-driven Git context, workspace layouts, vim-tmux-navigator, yank, and optional resurrect/continuum. Fish already has a large set of DevOps abbreviations; retain rather than duplicate them. Baseline test outputs are in [evidence/](evidence/).

## Design and acceptance gates

- **Local Kitty entry:** wrap ordinary interactive startup only. Recover exact existing project identity without creating an editor, otherwise enter a shared shell-only landing session. No nested or SSH auto-attach. Standalone and explicit command launches must keep working.
- **Tmux owns workspace state:** keep project creation explicit, preserve pane/window operations and navigation, and route discovery via FZF. Terminal closure must not kill the user workspace.
- **Editor routing is contextual:** designate only explicitly managed Neovim instances. Route files via a private local Unix socket tied to the calling Tmux session, validating pane and editor identity. Never infer another project's editor. Fall back safely on an absent or stale target without touching open editors. No global `EDITOR` or Neovim startup rewrite.
- **Data is not code:** picker output and filenames are argv/data, not shell or Ex text. Superfile directory handoff is parsed, not sourced. Notes remain unmodified until expressly selected or created by the user; no sync or external vault scanning.
- **Low overhead:** preserve the native prompt and theme baseline; add no startup network calls, plugins, or daemons. Compare like-for-like performance and distinguish automated checks from desktop observation.
- **Deployment:** verify candidate and live preimages, back up before touching live files, install helpers before Kitty activation, and preserve subsequent user edits on rollback. No system service, privilege, credentials, firewall, or package-manager changes for Rex.

Passing app-native checks and independent audit are required before deployment. See [EXECUTION.md](EXECUTION.md) for status, including incomplete gates.

## Release status

The independent secondary release (Nu 0.117.0 and Starship, `backup_id=20261206T012320Z-96fa8b21`) is **active**.

All planned releases in `/home/asuna/Projects/Integration` have completed verification and **live user-level deployment** (held UDE-01 workspace-only `fish/config.fish` / `superfile/config.toml` edits remain unapplied):

- **UDE-03A + UDE-03B (`routing-headless`) + UDE-03C (`deploy_core.py`)**: **Deployed live** (`backup_id=20261207T175216Z-365b19b9`, 16 allowlisted targets installed, `_theme-env.sh` preserved read-only, rollback dry-run verified `rc=0`). See [evidence/core-release-live-deploy.txt](evidence/core-release-live-deploy.txt).
- **M2 Neovim & Tmux**: Go lint fix in `nvim/lua/plugins/formatting.lua` **deployed live** to `~/.config/nvim/lua/plugins/formatting.lua` (original backed up to `~/.local/state/ude-nvim/backups/20261207T175216Z/formatting.lua`; `diff -rq ~/.config/nvim /home/asuna/Projects/Integration/nvim` empty). Live `sh ~/.config/nvim/scripts/check.sh` passed (`rc=0`), and isolated Neovim (`check-languages.sh`, `check-debug.sh`, `check-overhaul.sh`) and Tmux (8/8 suites, 106/106) suites passed.
- **M3 Release Readiness**: `verify_readiness.py` (22/22) verified opt-in `NOTES_DIR` palette routing, Superfile metacharacter safety, negative keymap assembly guards, UDE-03A startup/bypass behavior, workspace `spf-cd`/`fish` checks, UDE-02, Rex/Rune read-only availability, and startup performance.

See [EXECUTION.md](EXECUTION.md), [VALIDATION.md](VALIDATION.md), and [ROLLBACK.md](ROLLBACK.md).
