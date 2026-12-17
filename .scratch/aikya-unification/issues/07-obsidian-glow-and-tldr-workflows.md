# 07: Obsidian vault, Glow previews, and Tealdeer documentation workflows

**What to build:** Integrate knowledge management and terminal documentation across Obsidian (Flatpak), `glow`, `tealdeer` (`tldr`), Television, command palette, Fish, and Neovim. Users can browse local/project Markdown docs and Obsidian vault notes with `glow` previews, launch notes into managed Neovim (`Enter`), fullscreen `glow` (`Alt-g`), or Flatpak Obsidian (`Alt-o`), and look up `tldr` command cheatsheets directly from Tmux or `tv` without altering vault links or adding external sync services.

**Blocked by:** 02: Shared integration contracts, ADRs, and keybinding conflict validator; 03: Canonical repo unification, exclusion cleanup, and backup-safe sync CLI; 05: Discovery and routing across Television, Fzf, Zoxide, Superfile, and Neovim

**Status:** resolved

- [x] Managed `glow` and `tealdeer` configs integrate cleanly with `sync`, and an `obsidian` Fish launcher delegates cleanly to Flatpak Obsidian without assuming native binary installation
- [x] Notes picker (`Prefix N`, command palette `notes`, and `tv` channel) reads configurable `NOTES_DIR` (`~/Notes` default), previews Markdown with `glow`, opens selected notes in managed Neovim (`Enter`), `glow` pager (`Alt-g`), or Obsidian (`Alt-o`), and preserves vault wikilinks and contents
- [x] Documentation discovery exposes `tldr` pages and local/project Markdown docs (runbooks, ADRs, READMEs) via Television channels, command palette, and app launcher
- [x] Isolated tests verify vault-preserving read/open behavior, missing-`NOTES_DIR` / missing-`glow` / missing-`tldr` graceful fallback, and exact filename routing

## Comments

Verified Milestone 07 deliverables and acceptance criteria on 2026-12-09:
- Audited and hardened `glow/glow.yml`, `tealdeer/config.toml`, `fish/functions/obsidian.fish`, `tmux/scripts/notes-picker`, `tmux/conf/keymaps-notes.conf`, `television/cable/{notes,docs,tldr}.toml`, `sync.d/07-notes-docs.json`, and read-only interoperability with `tmux/scripts/palette` and `tmux/scripts/app-launcher`.
  - `television/cable/tldr.toml`: guarded `tldr --list` and `tldr --color always` exit status before printing stdout so missing tealdeer page cache does not emit `Note:` prose into `tv`.
  - `television/cable/notes.toml` & `docs.toml`: aligned `~/` expansion for `$NOTES_DIR` and `GLOW_STYLE` propagation in `actions.glow`.
  - `tmux/scripts/notes-picker`: aligned `~` expansion, `-- . "$notes_dir"` for `fd`, and `-s "${AIKYA_GLOW_STYLE:-dark}"` in `open_glow`.
- Added isolated black-box acceptance suite `tests/test_notes_docs.py` (10 tests) covering `sync` regular-file deployment and `~/Notes` non-clobber, `obsidian.fish` Flatpak delegation & missing-binary handling, `Prefix N` isolated tmux binding, `notes-picker` & `palette notes` verbatim routing (`Enter` -> managed Neovim RPC, `Alt-g` -> `glow`/`less`, `Alt-o` -> `flatpak run md.obsidian.Obsidian`) with sha256 + `st_mtime_ns` vault preservation, `tv` `notes`/`docs`/`tldr` channels and missing-tool/missing-cache fallbacks, and `app-launcher --list` `[Docs]` entries.
- Verification commands run after final edits:
  - `python3 -m unittest tests/test_notes_docs.py -v` -> `Ran 10 tests in 1.837s` (`OK`)
  - `fish -n fish/functions/obsidian.fish` -> exit `0`
  - `python3 scripts/keybinds-check --check` -> `keybinds-check: OK (192 bindings validated across 7 layers; 0 collisions, 0 unresolved shadows)`
