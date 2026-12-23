<p align="center">
  <img src="docs/assets/aikya-logo.jpg" alt="AIKYA logo" width="160" />
</p>

<h1 align="center">AIKYA</h1>

<p align="center">
  <strong>Zero-daemon, terminal-native project lifecycle and developer workspace platform.</strong><br />
  Built around a synchronous Rust CLI (<code>aikya</code>), embedded SQLite state, Tmux popups, and a reusable Nix Flake — with full <code>bin/sync</code> support for Fedora and non-Nix Linux.
</p>

AIKYA unifies project lifecycle tracking (requirements, milestones, issues, tasks, approvals, and audit history) with **Kitty**, **Tmux**, **Fish**, **Neovim / NVF**, **Television (`tv`)**, **Fzf**, **Zoxide**, **Superfile**, **Git (`delta` + `difft`)**, **Obsidian + `glow`**, and **Starship** under one Rosé Pine theme (dark and light).

---

## 1. Deploy or Roll Back

### Primary: NixOS Flake + Home Manager (as a NixOS Module)

Add AIKYA to your system `flake.nix` inputs (with `nixpkgs`, `home-manager`, and `nvf` follows), import `inputs.aikya.homeModules.default` in your user Home Manager module, and enable `programs.aikya`:

```nix
programs.aikya = {
  enable = true;
  profile = "full"; # installs aikya, tmux (+ plugins), tv, spf, delta, difft, glow, tldr, fd, rg, eza, jq, btop, kubectl, helm, k9s
  workspace.projectRoots = [ "~/Projects" ];
};
```

If your host flake already manages Neovim (`nvf`), Git, Kitty, Bat, Starship, or language toolchains, disable just those submodules (`editor.enable = false`, `git.enable = false`, `terminal.kitty.enable = false`, `theme.bat.enable = false`, `theme.starship.enable = false`, `toolchains.*.enable = false`). Companion CLI tools (`fd`, `ripgrep`, `eza`, `jq`, `delta`, `difftastic`, `tealdeer`) still install cleanly.

Roll back NixOS activations anytime with `sudo nixos-rebuild switch --rollback`.

### Try Without Installing (`nix run`)

```sh
nix run github:reze-dev/Aikya -- doctor
```

### Standalone Home Manager

Import `inputs.aikya.homeManagerModules.default` (or `homeModules.default`) into your `homeManagerConfiguration` modules list, then set `programs.aikya.enable = true;` and choose `profile = "minimal" | "dev" | "platform" | "full"`.

### Secondary: Fedora & Non-Nix Linux (`bin/sync`)

Nothing changes in `~/.config/` until you run `--apply`. Every deploy makes an automatic backup first.

```sh
# 1. Preview changes (read-only)
python3 bin/sync

# 2. Apply to ~/.config/
python3 bin/sync --apply

# 3. See backups or roll back if needed
python3 bin/sync --list-backups
python3 bin/sync --rollback <backup-id> --apply
```

**Your personal files are never overwritten:** `~/.gitconfig.local`, `~/.config/fish/user.fish`, `fish_variables`, `~/Notes`, and existing `nushell`/`lazygit` files stay untouched.

**Optional personal setup after deploying:**
- Put your Git `name` and `email` in `~/.gitconfig.local` (`git/gitconfig` includes it automatically).
- Notes default to `~/Notes` (override anytime with `NOTES_DIR`).

---

## 2. How It Works (The Short Version)

- **Kitty** automatically opens into Tmux on normal tabs, and drops to plain Fish for explicit commands, SSH, or `Ctrl-Shift-F10`.
- **Tmux** owns your project workspaces. Its **Prefix** key is **`Ctrl-Space`** (press and release, then press the next key).
- **One Neovim per project:** Press `Prefix E` to open or jump to your project's Neovim. Files you open from `tv` (`Prefix T`), Superfile (`Prefix e` → `e`), Git (`Prefix g`), or Notes (`Prefix N`) open inside that same project Neovim instead of spawning duplicates.
- **One theme toggle:** Press `Prefix u` to switch between **Rosé Pine (dark)** and **Rosé Pine Dawn (light)** across Kitty, Tmux, Neovim, Fish, Starship, Bat, Delta, Glow, Superfile, Television, Btop, and K9s.
- **Safe on remote RHEL servers:** SSH sessions stay plain and Tmux works on RHEL 9/10 (`tmux 3.2a+`) without assuming Fish, Neovim, or Rust tools exist remotely.

---

## 3. Daily Cheat Sheet

### Kitty
| Key | What it does |
|---|---|
| `Ctrl-Shift-F12` | Open project picker in a new tab |
| `Ctrl-Shift-F10` | Open a plain standalone Fish window (outside Tmux) |

### Tmux (`Prefix` = `Ctrl-Space`)
| Key | What it does |
|---|---|
| `Prefix f` / `Prefix S` | Open project (incl. Zoxide dirs) / switch running session |
| `Prefix T` | Open **Television (`tv`)** search & channels |
| `Prefix .` | Quick Fzf command palette (`file`, `git`, `ssh`, `config`, `notes`, …) |
| `Prefix e` | Open **Superfile** popup (`e` opens file in Neovim, `E` opens folder as workspace) |
| `Prefix E` | Focus or start this session's Neovim |
| `Prefix g` | Native Git workbench (`status`, `delta`/`difft` diffs, `log`, `branches`, `worktrees`) |
| `Prefix N` | Browse Notes (`Enter` Neovim, `Alt-g` Glow, `Alt-o` Obsidian) |
| `Prefix V` | Open full pane scrollback logs in read-only Neovim (`q` to close) |
| `Prefix w` | Create language-aware project windows (Rust, Go, Python, C/C++, Zig, Infra) |
| `Ctrl-h/j/k/l` | Move smoothly between Neovim splits, `tv`/`fzf`, and Tmux panes |
| `Prefix c` / `"` / `%` / `z` | New window / split down / split right / zoom pane |
| `Prefix u` | Switch **dark ↔ light** theme everywhere |
| `Prefix a` / `m` / `O` / `d` | App launcher / `btop` / SSH window / detach |
| `Prefix ?` | Show full keybinding reference |

### Fish Shell
| Command / Key | What it does |
|---|---|
| `dev` / `dev --pick` / `dev --sessions` | Open current folder, pick a project, or switch Tmux sessions |
| `Ctrl-r` / `Ctrl-t` | `tv` command history / `tv` smart file & git autocomplete |
| `Alt-c` | `fzf` quick folder jump |
| `Ctrl-o` | Launch Superfile (`q`/`Q` syncs Fish's directory on quit) |
| `Ctrl-g` | Open native Git view |
| `obsidian` | Launch Flatpak Obsidian |
| `tv <channel>` | Browse `files`, `dirs`, `zoxide`, `projects`, `code`, `tasks`, `git-*`, `notes`, `docs`, `tldr`, `containers`, `k8s`, `systemd`, `journals`, `ssh-hosts`, `api-db`, `net-diag` |

### Neovim (`Leader` = `Space`)
| Key | What it does |
|---|---|
| `Space ff` / `Space fg` | Find files / live grep |
| `Space e` | Open Oil file browser |
| `Space a` / `Ctrl-e` | Pin file / open Harpoon list |
| `Space gt` / `Space gc` / `Space gs` | Git status / commits / stage hunk |
| `Space cb` / `Space ck` / `Space tt` | Build / tasks / run nearest test |

---

## 4. Handy Tips

- **Normal mouse & copying huge logs in Tmux:** Dragging, double-clicking, or triple-clicking copies straight to the clipboard without wiping your highlight or snapping back to the bottom; single-click clears the highlight (or exits copy-mode if you're already at the bottom). For multi-page logs, highlight the start (or `Alt+Click` at start), wheel-scroll or drag the right-edge scrollbar, then **`Alt+Click`** the end — or press **`Prefix V`** to browse/search/copy the full scrollback in Neovim.
- **Send `Ctrl-Space` to Neovim inside Tmux:** Press `Ctrl-Space` twice.
- **Clear screen in Fish inside Tmux:** Press `Prefix Ctrl-l` (since bare `Ctrl-l` navigates panes).
- **Previous panel in Superfile inside Tmux:** Press `H` (since `Shift-Left` switches Tmux windows).
- **Structural Git diffs:** Plain `git diff` uses `delta`; run `git dft` for `difftastic`.
- **Verify everything:** Run `python3 tests/run_all.py`.

---

## 5. Deep-Dive Docs (Only If You Need Them)

- Full key list: [KEYBINDS.md](KEYBINDS.md)
- Detailed workflows: [WORKFLOWS.md](WORKFLOWS.md)
- Rollback & backups: [ROLLBACK.md](ROLLBACK.md)
- Troubleshooting: [docs/troubleshooting.md](docs/troubleshooting.md)
- Technical overview & contracts: [PROJECT.md](PROJECT.md) · [docs/contracts.md](docs/contracts.md)
