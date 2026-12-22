# AIKYA Phase C3 Live Verification and Dogfooding Log

Date: `2026-12-22`. Host: `Makima` (`NixOS`, `x86_64-linux`, `flake`: `github:reze-dev/Aikya/b124352`).

## 1. Live Host Health Summary

- `which aikya`: `/etc/profiles/per-user/reze/bin/aikya` (`aikya 0.1.0`, wrapped from `/nix/store/hxw27xxwgrwxnkp2ykvfn0z7j1h71n15-aikya-0.1.0/bin/.aikya-wrapped`).
- `aikya doctor` and `aikya --json doctor`: exit `0`, `healthy: true`, `deployment: Nix`, `runtime_root: /run/user/1000/ak` (`sun_path_ok=true`, `56` bytes).
- Live tools present from Nix store: `git 2.56.1`, `tmux 3.8`, `nvim 0.13.0` (`~/Michi/modules/nvf`), `fish 4.9.3`, `tv 0.15.9`, `fzf 0.76.0`, `fd 10.5.2`, `zoxide 0.11.0`, `rg`, `eza`, `jq`, `cargo 1.100.1`, `zig 0.17.1`, `go 1.27.4`, `xmake 3.1.3`, `uv 0.13.13`, `kubectl 1.37.4`, `helm`, `k9s`, `glow 3.1.0`, `bat 0.27.0`, `delta 0.23.0`, `difft`, `tldr`, `superfile v1.6.0`.
- Optional tools absent and reported cleanly as degraded: `oc`, `podman`, `terraform`, `gh`.
- `aikya-keybinds-check --check --verify-configs`: exit `0` (`194 bindings validated across 7 layers`, `0` collisions, `0` unresolved shadows).
- `tv list-channels`: `33` channels live, including `aikya-issues`, `aikya-milestones`, `aikya-projects`, and `aikya-tasks`.
- Live `~/.config/tmux/tmux.conf` on private socket: `Prefix + A` (`aikya-hub`), `Prefix + E` (`editor`), and `Prefix + T` (`tv-popup`) are bound. Status line has `0` `#(...)` shell polls.
- Fish interactive check (`fish -i -c`): `fish-ok`, `dev-ok`, `palette-ok`, `PROMPT_FN=yes`, zero errors.
- Mutable state stays outside `/nix/store`:
  - `~/.config/tmux/themes/active.theme` (regular writable file, `-rw-r--r--`).
  - `~/.local/state/aikya/registry.db` (mode `0600` inside `0700` dir).
  - `~/.local/state/aikya/theme-variant` (regular writable file).

## 2. Measured Live Latencies

Measured on `Makima` with the live Nix-built `aikya 0.1.0` binary (`20` runs after `3` warmups in an isolated temp Git repository):

| Operation | Min (`ms`) | Median (`ms`) | Mean (`ms`) | p95 (`ms`) | Max (`ms`) | Target / Baseline | Result |
|---|---:|---:|---:|---:|---:|---|---|
| `aikya --version` | `2.295` | `4.942` | `4.256` | `5.888` | `5.899` | `< 10 ms` | PASS |
| `aikya project status` | `3.422` | `3.969` | `4.715` | `7.815` | `8.286` | `< 10 ms` | PASS |
| `aikya project inspect` | `24.609` | `25.058` | `25.256` | `26.216` | `27.970` | Recorded | MEASURED |
| `nvim --headless --startuptime ... +qa` (`Michi` NVF) | — | — | — | — | `186.090` | Distinct from `22.7 ms` Fedora standalone baseline in `docs/benchmarks.md` | MEASURED |

## 3. Automated Phase C3 Checklist Verification (Isolated Temp Fixtures)

| Check | Result | Evidence |
|---|---|---|
| Minimal footprint (`aikya init`) | PASS | Created only `.aikya.toml` and `.aikya.db`, added `.aikya.db` to `.gitignore` |
| Lifecycle, requirement, milestone, issue creation | PASS | `requirement create --key`, `milestone create --key`, `issue create --key`, and `lifecycle show` all exited `0` |
| Export, import, and SQLite integrity | PASS | `export --out` and `import` exited `0`, `PRAGMA integrity_check` returned `ok`, counts `work_items=2`, `milestones=1` |
| Zero auto-commit, push, or reset | PASS | Git `HEAD` stayed identical before and after all commands |
| Graceful degradation (`tv` stripped from `PATH`) | PASS | `aikya --json doctor` reported `healthy: true` with `tv.available = false` (`absent`) |
| SSH safety (`SSH_CONNECTION` set) | PASS | `aikya --json workspace list` exited `0` without launching local UI |

## 4. Real-World Bugs and UX Friction Found

1. **P2 — `superfile` vs `spf` binary name mismatch on NixOS:**
   - Nixpkgs `superfile v1.6.0` installs `/etc/profiles/per-user/reze/bin/superfile` without an `spf` symlink.
   - `aikya doctor`, `fish/config.fish:195`, `tmux/scripts/spf-route:30`, `tmux/scripts/spf-cd:16`, and `tmux/scripts/healthcheck:28` only look for `spf`.
   - Proposed fix: probe `spf` first and fall back to `superfile` across `doctor.rs`, Fish, and Tmux wrappers (plus add a regression test).
2. **P3 — Stale test entries in live `~/.local/state/aikya/registry.db`:**
   - `aikya --json doctor` reports `missing_roots`: `["/tmp/.tmpEPuHSs", "/tmp/.tmpoQEulo/failing rust"]` from an early `2026-12-18` test run.
   - Proposed action: inspect and prune stale entries (or add a `project prune` command).
3. **P3 — `rustup` default toolchain unset in fresh `$HOME`:**
   - Host `/run/current-system/sw/bin/cargo` is a `rustup` shim. When `HOME` has no `rustup` default toolchain, `aikya init --lang rust` forwards `rustup`'s error cleanly (`exit 1`).
4. **Open Decision — `xmake` for C/C++:**
   - `xmake 3.1.3` is installed on `Makima`. Keep vs defer decision remains pending after 48–72 hours of real-project dogfooding.

## 5. Manual 48–72 Hour Burn-In Checklist (User)

- [ ] Track one real repository (or AIKYA `v0.2` roadmap) with `aikya init`, `requirement`, `milestone`, `issue`, `aikya work start`, `aikya run verify`, `approval`, `aikya lifecycle advance`, and `aikya work finish`.
- [ ] Test interactive `Prefix + A` popup sizes across Dashboard, Project Switcher, Work Items, Lifecycle Gates, Tasks, Milestones, and Git Workbench.
- [ ] Open files containing spaces and Unicode characters from `tv` / Git / Notes into Managed Neovim without spawning duplicate sockets.
- [ ] Confirm Fish completions for `aikya` and prompt behavior in daily terminals.
- [ ] Decide whether to keep or defer `xmake` for C/C++.
- [ ] Sign off on Phase C3 so Phase C4 (`CHANGELOG.md`, `ROLLBACK.md` NixOS section, `docs/standards/compliance.md`, final gate, and `v0.1.0` tag) can begin.
