# 09: DevOps, API/DB, monitoring, and optional AI CLI workflows

**What to build:** Integrate audited platform engineering, infrastructure, API/database, monitoring, and optional AI CLI workflows across Tmux, Fish, and Television while enforcing read-only inspection defaults and clear active-context visibility. Users can inspect containers, Kubernetes workloads, systemd services/journals, SSH hosts, HTTP/API tools, databases, and system monitors with graceful fallbacks, and launch installed AI CLIs (`opencode`, `agy`, `codex`) cleanly in the active project's Tmux context without modifying provider models, credentials, or policies.

**Blocked by:** 02: Shared integration contracts, ADRs, and keybinding conflict validator; 03: Canonical repo unification, exclusion cleanup, and backup-safe sync CLI; 05: Discovery and routing across Television, Fzf, Zoxide, Superfile, and Neovim

**Status:** resolved

- [x] Verified platform utilities (Podman/containers, Kubernetes/`k9s`, systemd/journals/`lazyjournal`, `btop`/`bottom`, API/DB clients, network diagnostics) are exposed through Fish, Tmux, and Television channels without installing missing tools or duplicating redundant wrappers
- [x] Infrastructure and SSH workflows default strictly to read-only inspection, display active cluster/namespace/container/host context visibly before any mutating command, and keep remote RHEL SSH sessions plain without injecting local dependencies
- [x] Installed AI CLI tools (`opencode`, `agy`, `codex`) gain optional project-scoped Tmux workspace/window launchers and output-capture support without touching configured models, credentials, or orchestration rules
- [x] Automated tests verify missing-utility graceful degradation, read-only default channels, and SSH host parsing safety

## Comments

### Verification Summary — 2026-12-09
- Audited and hardened Ticket 09 deliverables across `television/cable/{containers,k8s,systemd,journals,ssh-hosts,api-db,net-diag}.toml`, `tmux/scripts/{app-launcher,ai-launch}`, `fish/conf.d/aikya-devops.fish`, and `sync.d/09-devops.json`:
  - `tmux/scripts/app-launcher`: zero excluded tool references (`lazygit`, `gitui`, `rex`, `rune`, `tuios`, `nushell`); checks `ssh` availability for `ssh-window`, displays active Kubernetes context/namespace (with `kubectl`/`oc` fallback) before `k9s --readonly`, shows Podman/Docker context before `lazydocker`, defaults `harlequin` to `--read-only`, and delegates `opencode`/`agy`/`codex` to `ai-launch`.
  - `television/cable/*.toml`: TOML-validated read-only inspection defaults across all 7 cables (`oc` fallback added to `k8s.toml` Helm source; `ssh-hosts.toml` strictly rejects `-`/`+`/wildcards/whitespace in source, preview, and connect fallback).
  - `tmux/scripts/ai-launch`: project-scoped `--window`/`--popup` launch and ANSI/OSC-sanitized `--capture` under `$XDG_RUNTIME_DIR/ak/ai-captures/` (0600, symlink/non-regular destination refusal) without touching `~/.config/opencode`, `~/.codex`, or `~/.gemini`.
  - `fish/conf.d/aikya-devops.fish`: non-conflicting `tv*` abbreviations complementing `fish/config.fish` §15, read-only helpers (`infra-context`, `k9s-ro`, `podman-ro`, `harlequin-ro`, `ssh-plain`, `ai-open`, `ai-capture`), and clean fallback on missing tools.
- Verification commands passed:
  - `python3 -m unittest tests/test_devops_ai.py -v` -> `Ran 7 tests in 1.620s` (`OK`)
  - `fish -n fish/conf.d/aikya-devops.fish` -> exit `0`
  - `fish -n fish/config.fish fish/functions/*.fish fish/completions/*.fish fish/conf.d/*.fish` -> exit `0`
  - `python3 scripts/keybinds-check --check` -> `keybinds-check: OK (192 bindings validated across 7 layers; 0 collisions, 0 unresolved shadows)`
