# C. Application inventory

The NixOS columns describe the audit shell on 2026-12-10. PATH refers to the shell that ran the audit. An absent command can exist elsewhere.

The executable paths use these prefixes.

| Prefix | Location and installation method |
|---|---|
| User profile | `/etc/profiles/per-user/<user>/bin`. Nix profile. The audit did not infer the declaration owner for every binary. |
| System profile | `/run/current-system/sw/bin`. NixOS system generation. |
| Store | Nix store. The current Codex invocation adds its own path entries. |
| Fedora | Historical path from the Phase 0 report. The report identifies distro RPMs, manual binaries, user tools, and later mise shims. |

The Fedora column gives historical evidence only. A dash in that column means the report supplied no usable version. [Fedora inventory](../../.scratch/aikya-unification/phase0-audit.md)

## Core

| Application or executable | NixOS version and executable | Fedora report version and executable |
|---|---|---|
| `kitty` | kitty 0.51.1 created by Kovid Goyal · User profile / kitty | `kitty 0.48.2` · `/usr/bin/kitty` |
| `tmux` | 3.8 · User profile / tmux | `tmux 3.8` · `/usr/bin/tmux` |
| `fish` | fish, version 4.9.3 · User profile / fish | `fish, version 4.9.3` · `/usr/bin/fish` |
| `nvim` | 0.12.7 (mnw wrapper) · System profile / nvim | `NVIM v0.13.0-dev+2253-9ac77ca701` · `/usr/bin/nvim` |
| `git` | git version 2.56.1 · User profile / git | `git version 2.56.1` · `/usr/bin/git` |

## Optional

| Application or executable | NixOS version and executable | Fedora report version and executable |
|---|---|---|
| `tv` | Absent from PATH | `television 0.15.9` · `/usr/local/bin/tv` |
| `fzf` | 0.75.0 (refs/tags/v0.75.0) · User profile / fzf | `0.75.0 (Fedora)` · `/usr/bin/fzf` |
| `zoxide` | zoxide 0.11.0 · User profile / zoxide | `zoxide 0.10.0` · `~/.local/bin/zoxide` |
| `spf` | Absent from PATH | `superfile version v1.6.1` · `/usr/bin/spf` |
| `starship` | starship 1.27.0 · User profile / starship | `starship 1.28.0` · `/usr/bin/starship` |
| `obsidian` | Absent from PATH | 1.15.1 · user Flatpak |
| `delta` | Absent from PATH | `delta 0.20.1` · `/usr/bin/delta` |
| `difft` | Absent from PATH | `Difftastic 0.69.0` · `/usr/bin/difft` |
| `glow` | Absent from PATH | `glow version v3.0.0` · `/usr/bin/glow` |
| `tldr` | Absent from PATH | `tealdeer 1.9.1` · `~/.local/bin/tldr` |
| `go` | 1.27.4 · System profile / go | `go1.27.4-X:nodwarf5 linux/amd64` · `/usr/bin/go` |
| `gopls` | Absent from PATH | — |
| `dlv` | Absent from PATH | 1.27.2 · RPM |
| `golangci-lint` | Absent from PATH | 2.15.0 · RPM |
| `uv` | uv 0.13.10 (x86_64-unknown-linux-gnu) · System profile / uv | `uv 0.13.10` · `/usr/bin/uv` |
| `ruff` | ruff 0.17.4 · System profile / ruff | — |
| `zig` | 0.17.1 · System profile / zig | `0.18.0` · `/usr/bin/zig` |
| `zls` | 0.17.0 · System profile / zls | — |
| `cmake` | Absent from PATH | 4.3.0 · RPM |
| `gdb` | Absent from PATH | — |
| `lldb` | Absent from PATH | — |
| `k9s` | Absent from PATH | `0.51.0` · `/usr/bin/k9s` |
| `podman` | Absent from PATH | `podman version 6.2.1` · `/usr/bin/podman` |
| `podman-compose` | Absent from PATH | Provider version pending · `/usr/bin/podman-compose` |
| `kubectl` | Absent from PATH | 1.37.3 · mise shim |
| `oc` | Absent from PATH | Absent from PATH |
| `helm` | Absent from PATH | 4.2.2 · RPM |
| `ansible` | Absent from PATH | 2.22.0 · RPM |
| `terraform` | Absent from PATH | 1.17.3 · mise shim |
| `tofu` | Absent from PATH | 1.12.3 · RPM |
| `posting` | Absent from PATH | `posting v2.11.1` (via `uv tool`) · `~/.local/bin/posting` |
| `harlequin` | Absent from PATH | `harlequin 2.18.0` (via `uv tool`) · `~/.local/bin/harlequin` |
| `btop` | 1.4.8 · System profile / btop | `btop version: 1.4.7` · `/usr/bin/btop` |
| `opencode` | Absent from PATH | `opencode v2.4.5` · `~/.opencode/bin/opencode` |
| `agy` | Absent from PATH | `1.5.26` · `~/.local/bin/agy` |
| `codex` | 0.174.0 (store) · Store / codex | `codex-cli 0.174.0` · `~/.local/bin/codex` |
| `nu` | Absent from PATH | 0.117.0 · `~/.local/bin/nu` |

## Supporting utility

| Application or executable | NixOS version and executable | Fedora report version and executable |
|---|---|---|
| `bat` | bat 0.27.0 · User profile / bat | `bat 0.26.1` · `/usr/bin/bat` |
| `fd` | fd 10.5.2 · User profile / fd | `fd 10.5.2` · `/usr/bin/fd` |
| `rg` | ripgrep 16.0.0 · Store / rg | `ripgrep 15.2.0` · `/usr/bin/rg` |
| `eza` | 0.23.5 · User profile / eza | `v0.23.5 [+git]` · `/usr/bin/eza` |
| `jq` | Absent from PATH | `jq-1.8.2` · `/usr/bin/jq` |
| `sd` | Unverified | `sd 1.0.0` · `~/.local/bin/sd` |
| `choose` | Unverified | `choose 1.3.7` · `~/.local/bin/choose` |
| `yq` | Unverified | `mikefarah yq v4.53.3` · `/usr/bin/yq` |
| `mlr` | Unverified | `mlr 6.13.0` · `/usr/bin/mlr` |
| `python3` | Python 3.14.10 · System profile / python3 | `Python 3.15.2` · `/usr/bin/python3` |
| `gofumpt` | Absent from PATH | — |
| `clangd` | clangd version 21.1.8 · System profile / clangd | `23.1.6 (Fedora 23.1.6-1.fc45)` · `/usr/bin/clangd` |
| `clang-tidy` | 21.1.8 (store) · System profile / clang-tidy | `LLVM 23.1.6` · `/usr/bin/clang-tidy` |
| `clang-format` | clang-format version 21.1.8 · System profile / clang-format | `23.1.6 (Fedora 23.1.6-1.fc45)` · `/usr/bin/clang-format` |
| `make` | Absent from PATH | `GNU Make 4.4.1` · `/usr/bin/make` |
| `ctest` | Absent from PATH | — |
| `ninja` | Absent from PATH | — |
| `lua` | Absent from PATH | — |
| `lua-language-server` | Absent from PATH | — |
| `shellcheck` | Absent from PATH | — |
| `shfmt` | Absent from PATH | — |
| `bash-language-server` | Absent from PATH | — |
| `yamllint` | Absent from PATH | — |
| `yamlfmt` | Absent from PATH | — |
| `yaml-language-server` | Absent from PATH | — |
| `vscode-json-language-server` | Absent from PATH | — |
| `taplo` | Absent from PATH | — |
| `terraform-ls` | Absent from PATH | — |
| `docker-language-server` | Absent from PATH | — |
| `just` | just 1.59.0 · System profile / just | `just 1.59.0` · `/usr/bin/just` |
| `watchexec` | Unverified | `watchexec 2.8.0 +pid1` · `~/.local/bin/watchexec` |
| `perf` | Unverified | `7.3.8-300.fc45.x86_64` · `/usr/bin/perf` |
| `ctags` | Unverified | `Universal Ctags 6.2.1` · `/usr/bin/ctags` |
| `tree-sitter` | Unverified | `tree-sitter 0.26.11` · `/usr/bin/tree-sitter` |
| `curl` | 8.23.0 · System profile / curl | `curl 8.21.0` · `/usr/bin/curl` |
| `dig` | Absent from PATH | — |
| `ip` | 7.3.0 (store) · System profile / ip | — |
| `ss` | ss utility, iproute2-7.3.0 · System profile / ss | — |
| `sqlite3` | Absent from PATH | — |
| `psql` | Absent from PATH | — |
| `hyperfine` | Absent from PATH | `hyperfine 1.20.0` · `/usr/bin/hyperfine` |
| `wl-copy` | wl-clipboard 2.3.0 · System profile / wl-copy | — |
| `xclip` | Absent from PATH | — |
| `dust` | Unverified | `Dust 1.2.8` · `/usr/bin/dust` |
| `duf` | Unverified | `duf (built from source)` · `/usr/bin/duf` |
| `procs` | Unverified | `procs 0.14.12` · `~/.local/bin/procs` |
| `ouch` | Unverified | `ouch 0.8.2` · `/usr/bin/ouch` |
| `bandwhich` | Unverified | `bandwhich 0.23.1` · `/usr/bin/bandwhich` |
| `gping` | Absent from PATH | `gping 1.21.0` · `/usr/bin/gping` |
| `doggo` | Unverified | installed (no `--version` output) · `~/.local/bin/doggo` |
| `mtr` | Unverified | `mtr 0.96` · `/usr/bin/mtr` |
| `lazyjournal` | Unverified | `0.8.8` · `~/.local/bin/lazyjournal` |

## External dependency

| Application or executable | NixOS version and executable | Fedora report version and executable |
|---|---|---|
| `flatpak` | Absent from PATH | — |
| `rustc` | rustup proxy · System profile / rustc | `rustc 1.100.1` · `~/.cargo/bin/rustc` |
| `cargo` | rustup proxy · System profile / cargo | `cargo 1.100.1` · `~/.cargo/bin/cargo` |
| `rustup` | rustup 1.29.3 (1980-01-01) · System profile / rustup | `rustup 1.29.3` · `~/.cargo/bin/rustup` |
| `rust-analyzer` | rustup proxy · System profile / rust-analyzer | — |
| `gcc` | gcc (GCC) 16.2.0 · System profile / gcc | — |
| `g++` | g++ (GCC) 16.2.0 · System profile / g++ | — |
| `clang` | clang version 21.1.8 · System profile / clang | — |
| `ssh` | OpenSSH_10.6p2, OpenSSL 3.5.9 29 Sep 2026 · System profile / ssh | `OpenSSH_10.6p1` · `/usr/bin/ssh` |
| `systemctl` | systemd 262 (262.2) · System profile / systemctl | — |
| `journalctl` | systemd 262 (262.2) · System profile / journalctl | — |
| `nvidia-smi` | 620.73.04 (store) · System profile / nvidia-smi | — |
| `direnv` | 2.38.2 · User profile / direnv | `2.37.1` · `/usr/bin/direnv` |
| `mise` | Absent from PATH | `2026.11.14` · `~/.local/bin/mise` |
| `nix` | 2.35.6 (store) · System profile / nix | — |
| `home-manager` | Absent from PATH | — |
| `niri` | niri 26.04 (Nixpkgs) · User profile / niri | — |

## Redundant

| Application or executable | NixOS version and executable | Fedora report version and executable |
|---|---|---|
| `jaq` | Unverified | `jaq 3.2.0` · `~/.local/bin/jaq` |
| `docker` | Absent from PATH | — |
| `http` | Absent from PATH | — |
| `xh` | Absent from PATH | `xh 0.26.3` · `~/.local/bin/xh` |
| `atac` | Absent from PATH | `atac 0.24.0` · `/usr/bin/atac` |
| `btm` | Absent from PATH | `bottom 0.14.7` · `/usr/bin/btm` |
| `trip` | Absent from PATH | `trip 0.13.0` · `~/.local/bin/trip` |
| `lazydocker` | Unverified | `unversioned` (local build) · `~/.local/bin/lazydocker` |
| `fastfetch` | Unverified | `fastfetch 2.68.1 (x86_64)` · `/usr/bin/fastfetch` |

## Excluded

| Application or executable | NixOS version and executable | Fedora report version and executable |
|---|---|---|
| `rex` | Absent from PATH | 1.0.1 · `/usr/bin/rex` |
| `rune` | Absent from PATH | Absent from PATH |
| `tuios` | 0.13.3 (store) · System profile / tuios | 0.13.3 · `~/.local/bin/tuios` |
| `zellij` | Absent from PATH | Absent from PATH |
| `screen` | Absent from PATH | Absent from PATH |
| `lazygit` | Absent from PATH | 0.66.3 · `/usr/bin/lazygit` |
| `stow` | Unverified | Absent from PATH |
| `claude` | Absent from PATH | — |
| `gemini` | Absent from PATH | — |

## Active configurations and interfaces

| Application | Observed NixOS ownership | Repository interface, dependencies, and limits |
|---|---|---|
| Niri | Home Manager link at `~/.config/niri/config.kdl`. | Desktop owns global shortcuts and graphical launches. AIKYA has no Niri module. Fedora report refers to COSMIC. Its active shortcuts remain unverified. |
| Kitty | Home Manager link at `~/.config/kitty/kitty.conf`. Uses `shell fish`, a Rosé Pine store include, and MonoLisa Medium. | Repo wrapper uses Bash, Fish, and Tmux. The standalone and project shortcuts use a Fedora-specific executable. |
| Tmux | No `~/.tmux.conf` or `~/.config/tmux` on the audit host. The effective system defaults and live client maps remain unverified. | Repo config sources its conf tree. Optional plugins supply navigation, copy, and layout persistence. Layouts use the native CLI. |
| Fish | Home Manager link at `~/.config/fish/config.fish`. Store paths initialize Zoxide, Starship, and direnv. | Repo `config.fish`, functions, completions, and `conf.d` have a different owner. Shell state remains in Fish’s user files. |
| Neovim | System NVF wrapper sets `NVIM_APPNAME=nvf` and sources a generated init. A regular legacy `~/.config/nvim/init.lua` exists. The system wrapper bypasses it. | Repo Neovim profile uses `vim.pack`, an independent lock, and runtime tool discovery. The Managed Editor uses Neovim’s Unix socket and Tmux. |
| Television and Fzf | TV and its config directory are absent. Fzf resolves from the user profile. | Repo TV uses a config file, Cable definitions, and shell previews. Fzf consumes argv, environment, and text or NUL-delimited records. Tests must cover their distinct modes. |
| Zoxide | Active Fish sources a store binary. The audit did not read its database. | Shell navigation records frecency. The sessionizer queries it. The optional dependency has a native fallback. |
| Superfile and Oil | No Superfile executable or config directory. Oil is an editor plugin declared by the editor stack. | Superfile uses user configuration, hotkeys, a global last-directory file, and an external editor. Oil has editor-local semantics and LSP file events. |
| Starship | Regular user `~/.config/starship.toml`. Active Fish invokes the Nix Starship. | Prompt renderer owns display only. Avoid a second polling layer for status. |
| Git, Delta, Difftastic | Home Manager link at `~/.config/git/config`. Neither diff viewer is on PATH. | Repo `git/gitconfig` and `git/ignore` configure native Git. Delta and Difftastic supplement diff presentation. Local identity, remotes, signing, and authentication remain user data. |
| Obsidian, Glow, Tealdeer | No executable on PATH. Glow and Tealdeer config directories are absent. Vault registration and contents remain unverified. | Flatpak, URI handling, Markdown files, and Tealdeer’s local cache support the historical Fedora workflow. `obsidian://` is the supported cross-app interface. |
| Bat and Btop | User Bat and system Btop resolve on PATH. Both config directories exist. Active config file ownership needs a path-by-path check. | Repo has Bat config and themes. It supplies only a Btop theme. Personal monitor preferences stay writable. |
| Kubernetes and containers | No clients or K9s config found on PATH/config scan. | Use client context and credentials outside AIKYA. K9s skin and config have separate ownership. Compose can use an external provider. |
| SSH and platform utilities | System packages. Audit excluded SSH config contents and infrastructure credentials. | Native SSH, Systemd, IP, DNS, HTTP, monitor, and database operations. AIKYA supplies selection or display only. |
| Language tools | Nix profiles provide a subset. The Rust tools are proxies. An isolated home could not resolve the selected Rust compiler. | Project locks, dev shells, direnv trust, and editor tool paths control versions. LSP, DAP, and test tools depend on the project language. |
| AI tools | Codex resolves from the invoking environment. Opencode and Antigravity-related directories exist. Their executable resolution is unverified outside this shell. | Repo launches three named provider clients. Provider config, model selection, credentials, and run history remain external. |
| Excluded and alternative tools | TUIOS resolves from the system profile. No other excluded executable resolved in this shell. | Preserve host installations. Implement no integration for Rex, Rune, TUIOS, Zellij, GNU Screen, or LazyGit. Nushell remains a standalone optional shell. |

## Precedence and redundant functions

- Hydrogen observed a manual `/usr/local/bin/tv` ahead of the Fedora RPM. Both then reported 0.15.9. Confirm the current Fedora paths before selecting a package.
- The checked NixOS PATH exposed one distinct executable per probed command after symlink resolution. Three Rust names are different entry points to one rustup executable.
- The active NVF wrapper and the legacy editor config constitute two possible configurations. The legacy config is inactive for the default NixOS wrapper.
- Use one API client, monitor, or container frontend per user workflow. Posting and ATAC overlap. Btop and Bottom overlap. Docker and Podman overlap for many local workflows.
- Keep TV for structured previews and Fzf for small selections. Keep native Oil and Superfile for their different editing and standalone contexts.
- The inventory can show available binaries and configuration paths. It cannot establish packages outside the sampled PATH, use of aliases under every shell, or Fedora’s current state.
