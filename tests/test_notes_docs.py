#!/usr/bin/env python3
"""Black-box acceptance tests for AIKYA Milestone 07:
- Managed glow/glow.yml and tealdeer/config.toml configs + sync.d/07-notes-docs.json
- Fish obsidian.fish Flatpak launcher (no native binary assumption)
- Prefix N (keymaps-notes.conf), notes-picker, and palette notes delegation:
  - $NOTES_DIR (default ~/Notes)
  - glow preview & fallback (bat / head / less / cat)
  - Enter -> managed Neovim RPC verbatim routing (spaces, Unicode, leading '-', quotes) + local fallback
  - Alt-g -> fullscreen glow pager (and less/cat fallback)
  - Alt-o -> Flatpak Obsidian URI launch (and graceful missing-flatpak error)
  - Vault wikilinks, contents, and file mtimes remain 100% untouched
- Television notes/docs/tldr cable channels & graceful missing-tool / missing-cache fallbacks
- Read-only app-launcher --list Docs integration check

All tests run in isolated temp directories with private TMUX_TMPDIR, explicit -L
tmux sockets, and env -u TMUX -u TMUX_PANE.
"""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parent.parent
SYNC_BIN = REPO_ROOT / "bin" / "sync"
MANIFEST_07 = REPO_ROOT / "sync.d" / "07-notes-docs.json"
GLOW_CFG = REPO_ROOT / "glow" / "glow.yml"
TLDR_CFG = REPO_ROOT / "tealdeer" / "config.toml"
TV_CFG = REPO_ROOT / "television" / "config.toml"
TV_CABLE = REPO_ROOT / "television" / "cable"
OBSIDIAN_FISH = REPO_ROOT / "fish" / "functions" / "obsidian.fish"

TMUX_DIR = REPO_ROOT / "tmux"
TMUX_CONF = TMUX_DIR / "tmux.conf"
SCRIPTS = TMUX_DIR / "scripts"
NOTES_PICKER = SCRIPTS / "notes-picker"
PALETTE = SCRIPTS / "palette"
EDITOR = SCRIPTS / "editor"
APP_LAUNCHER = SCRIPTS / "app-launcher"
KEYMAPS_NOTES = TMUX_DIR / "conf" / "keymaps-notes.conf"


def _isolated_env(base: Path) -> dict[str, str]:
    home = base / "h"
    cfg = home / ".config"
    cache = home / ".cache"
    state = home / ".local" / "state"
    tmx = base / "tmx"
    tmp = base / "tmp"
    for d in (home, cfg, cache, state, tmx, tmp):
        d.mkdir(mode=0o700, parents=True, exist_ok=True)

    env = os.environ.copy()
    for var in ("TMUX", "TMUX_PANE", "TMUX_ORIGIN_PANE", "PALETTE_PANE", "SUPERFILE_ORIGIN_PANE", "NOTES_DIR", "GLOW_STYLE"):
        env.pop(var, None)
    env["HOME"] = str(home)
    env["XDG_CONFIG_HOME"] = str(cfg)
    env["XDG_CACHE_HOME"] = str(cache)
    env["XDG_STATE_HOME"] = str(state)
    env["XDG_RUNTIME_DIR"] = str(tmp)
    env["TMPDIR"] = str(tmp)
    env["TMUX_TMPDIR"] = str(tmx)
    env["TMUX_CONF"] = str(TMUX_DIR)
    env["TERM"] = "xterm-256color"
    env["SESSIONIZER_NO_EDITOR"] = "1"
    return env


def _restricted_bin(dest: Path, tools: tuple[str, ...]) -> Path:
    dest.mkdir(parents=True, exist_ok=True)
    for tool in tools:
        src = shutil.which(tool)
        if src:
            link = dest / tool
            if not link.exists():
                link.symlink_to(src)
    return dest


def _kill_tmux_socket(socket_name: str, env: dict[str, str]) -> None:
    c_env = env.copy()
    c_env.pop("TMUX", None)
    c_env.pop("TMUX_PANE", None)
    subprocess.run(
        ["tmux", "-L", socket_name, "kill-server"],
        env=c_env,
        capture_output=True,
        timeout=5,
    )


def _snapshot_vault(root: Path) -> dict[str, tuple[str, int]]:
    snap: dict[str, tuple[str, int]] = {}
    for p in sorted(root.rglob("*")):
        if p.is_file() and not p.is_symlink():
            rel = p.relative_to(root).as_posix()
            digest = hashlib.sha256(p.read_bytes()).hexdigest()
            snap[rel] = (digest, p.stat().st_mtime_ns)
    return snap


def _nvim_list_bufs_over_rpc(sock: Path, env: dict[str, str]) -> list[str]:
    lua = (
        'local sock = arg[1]\n'
        'local ok, chan = pcall(vim.fn.sockconnect, "pipe", sock, { rpc = true })\n'
        'if not ok or chan == 0 then os.exit(1) end\n'
        'local res = vim.rpcrequest(chan, "nvim_exec_lua", [[\n'
        '  local out = {}\n'
        '  for _, b in ipairs(vim.api.nvim_list_bufs()) do\n'
        '    local name = vim.api.nvim_buf_get_name(b)\n'
        '    if name ~= "" then\n'
        '      out[#out + 1] = name\n'
        '    end\n'
        '  end\n'
        '  return out\n'
        ']], {})\n'
        'vim.fn.chanclose(chan)\n'
        'io.stdout:write(vim.json.encode(res))\n'
    )
    with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False, encoding="utf-8") as tf:
        tf.write(lua)
        script = Path(tf.name)
    try:
        r = subprocess.run(
            ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "-l", str(script), str(sock)],
            env=env,
            capture_output=True,
            text=True,
            check=True,
            timeout=5,
        )
        return json.loads(r.stdout)
    finally:
        script.unlink(missing_ok=True)


def _write_fzf_stub(stub_dir: Path, action: str, pick_index: int = 0, pick_pattern: str = "") -> Path:
    """Create a deterministic fzf stub supporting --read0 --print0 --expect."""
    fzf_stub = stub_dir / "fzf"
    fzf_stub.write_text(
        f"""#!{sys.executable}
import sys
data = sys.stdin.buffer.read()
items = [x.decode("utf-8", errors="surrogateescape") for x in data.split(b"\\0") if x]
if not items:
    sys.exit(1)
chosen = items[{pick_index}]
pattern = {pick_pattern!r}
if pattern:
    for it in items:
        if pattern in it:
            chosen = it
            break
out = ({action!r}.encode("utf-8") + b"\\0" + chosen.encode("utf-8", errors="surrogateescape") + b"\\0")
sys.stdout.buffer.write(out)
""",
        encoding="utf-8",
    )
    os.chmod(fzf_stub, 0o755)
    return fzf_stub


def _write_flatpak_stub(stub_dir: Path, log_path: Path, *, installed: bool = True) -> Path:
    stub = stub_dir / "flatpak"
    rc_info = 0 if installed else 1
    stub.write_text(
        f"""#!{sys.executable}
import json, sys
args = sys.argv[1:]
if len(args) >= 2 and args[0] == "info" and args[1] == "md.obsidian.Obsidian":
    sys.exit({rc_info})
with open({str(log_path)!r}, "w", encoding="utf-8") as fh:
    json.dump(args, fh)
sys.exit(0)
""",
        encoding="utf-8",
    )
    os.chmod(stub, 0o755)
    return stub


class TestConfigsAndSyncIntegration(unittest.TestCase):
    def test_01_glow_and_tealdeer_configs_valid(self) -> None:
        glow_txt = GLOW_CFG.read_text(encoding="utf-8")
        self.assertIn('style: "auto"', glow_txt)
        self.assertIn("pager: false", glow_txt)
        self.assertIn("width: 80", glow_txt)

        if shutil.which("glow"):
            r = subprocess.run(
                ["glow", "--config", str(GLOW_CFG), str(REPO_ROOT / "docs" / "contracts.md")],
                capture_output=True,
                text=True,
                timeout=10,
            )
            self.assertEqual(r.returncode, 0, msg=r.stderr)
            self.assertIn("AIKYA Shared Integration Contracts", r.stdout)

        tldr_doc = tomllib.loads(TLDR_CFG.read_text(encoding="utf-8"))
        self.assertIn("display", tldr_doc)
        self.assertIn("updates", tldr_doc)
        self.assertFalse(tldr_doc["updates"]["auto_update"])

        if shutil.which("tldr"):
            r_tldr = subprocess.run(
                ["tldr", "--config-path", str(TLDR_CFG), "--version"],
                capture_output=True,
                text=True,
                timeout=5,
            )
            self.assertEqual(r_tldr.returncode, 0, msg=r_tldr.stderr)

    def test_02_sync_manifest_and_vault_non_clobber(self) -> None:
        doc = json.loads(MANIFEST_07.read_text(encoding="utf-8"))
        self.assertEqual(doc["version"], 1)
        expected_sources = {
            "glow/glow.yml",
            "tealdeer/config.toml",
            "television/cable/notes.toml",
            "television/cable/docs.toml",
            "television/cable/tldr.toml",
            "tmux/scripts/notes-picker",
            "tmux/conf/keymaps-notes.conf",
            "fish/functions/obsidian.fish",
        }
        actual_sources = {item["source"] for item in doc["files"]}
        self.assertEqual(actual_sources, expected_sources)
        for item in doc["files"]:
            src = REPO_ROOT / item["source"]
            self.assertTrue(src.is_file() and not src.is_symlink(), msg=f"Invalid source: {src}")

        with tempfile.TemporaryDirectory(prefix="ak-nd-sync-") as td:
            base = Path(td)
            env = _isolated_env(base)
            home = Path(env["HOME"])

            # Pre-populate ~/Notes with personal wikilink note -> must never be touched
            notes = home / "Notes"
            notes.mkdir(parents=True)
            note_file = notes / "Vault Note.md"
            note_file.write_text("# Vault\nSee [[Target Note|alias]] and #tag\n", encoding="utf-8")
            before_snap = _snapshot_vault(notes)

            res = subprocess.run(
                [sys.executable, str(SYNC_BIN), "--apply"],
                cwd=REPO_ROOT,
                env=env,
                capture_output=True,
                text=True,
                timeout=30,
            )
            self.assertEqual(res.returncode, 0, msg=res.stderr)

            for item in doc["files"]:
                dest = home / item["target"]
                self.assertTrue(dest.is_file() and not dest.is_symlink(), msg=f"Not regular file: {dest}")
                self.assertEqual(stat.S_IMODE(dest.lstat().st_mode), int(item["mode"], 8))
                self.assertEqual(dest.read_bytes(), (REPO_ROOT / item["source"]).read_bytes())

            self.assertEqual(_snapshot_vault(notes), before_snap)

            # Rollback also leaves ~/Notes untouched
            bid = next(
                ln.split("backup_id=")[1].split()[0]
                for ln in res.stdout.splitlines()
                if "APPLIED backup_id=" in ln
            )
            rb = subprocess.run(
                [sys.executable, str(SYNC_BIN), "--rollback", bid, "--apply"],
                cwd=REPO_ROOT,
                env=env,
                capture_output=True,
                text=True,
                timeout=30,
            )
            self.assertEqual(rb.returncode, 0, msg=rb.stderr)
            self.assertEqual(_snapshot_vault(notes), before_snap)


class TestObsidianFishLauncher(unittest.TestCase):
    def test_03_obsidian_fish_syntax_and_flatpak_delegation(self) -> None:
        if not shutil.which("fish"):
            self.skipTest("fish not installed")

        syn = subprocess.run(["fish", "-n", str(OBSIDIAN_FISH)], capture_output=True, text=True, timeout=5)
        self.assertEqual(syn.returncode, 0, msg=syn.stderr)

        with tempfile.TemporaryDirectory(prefix="ak-nd-fish-") as td:
            base = Path(td)
            env = _isolated_env(base)
            stub_dir = base / "stubbin"
            stub_dir.mkdir()
            log_file = base / "flatpak_args.json"
            _write_flatpak_stub(stub_dir, log_file, installed=True)

            # 1. Delegates cleanly with mocked flatpak (no native obsidian binary)
            fish_env = env.copy()
            fish_env["PATH"] = f"{stub_dir}:{env['PATH']}"
            r_ok = subprocess.run(
                [
                    "fish",
                    "-c",
                    f"source {str(OBSIDIAN_FISH)!r}; obsidian 'obsidian://open?path=/tmp/my note.md' --extra",
                ],
                env=fish_env,
                capture_output=True,
                text=True,
                timeout=5,
            )
            self.assertEqual(r_ok.returncode, 0, msg=r_ok.stderr)
            self.assertEqual(
                json.loads(log_file.read_text(encoding="utf-8")),
                ["run", "md.obsidian.Obsidian", "obsidian://open?path=/tmp/my note.md", "--extra"],
            )

            # 2. Missing md.obsidian.Obsidian -> exit 127
            _write_flatpak_stub(stub_dir, log_file, installed=False)
            r_noapp = subprocess.run(
                ["fish", "-c", f"source {str(OBSIDIAN_FISH)!r}; obsidian"],
                env=fish_env,
                capture_output=True,
                text=True,
                timeout=5,
            )
            self.assertEqual(r_noapp.returncode, 127)
            self.assertIn("md.obsidian.Obsidian", r_noapp.stderr)

            # 3. Missing flatpak binary completely -> exit 127
            min_bin = _restricted_bin(base / "minbin", ("fish", "sh"))
            miss_env = env.copy()
            miss_env["PATH"] = str(min_bin)
            r_nofp = subprocess.run(
                ["fish", "-c", f"source {str(OBSIDIAN_FISH)!r}; obsidian"],
                env=miss_env,
                capture_output=True,
                text=True,
                timeout=5,
            )
            self.assertEqual(r_nofp.returncode, 127)
            self.assertIn("flatpak is not installed", r_nofp.stderr)


class TestNotesPickerAndPaletteDelegation(unittest.TestCase):
    def test_04_prefix_n_tmux_binding_isolated(self) -> None:
        if not shutil.which("tmux"):
            self.skipTest("tmux not installed")

        with tempfile.TemporaryDirectory(prefix="ak-nd-tmx-") as td:
            base = Path(td)
            env = _isolated_env(base)
            sock_name = f"ak-nd-{os.getpid()}"
            self.addCleanup(_kill_tmux_socket, sock_name, env)

            subprocess.run(
                ["tmux", "-L", sock_name, "-f", str(TMUX_CONF), "new-session", "-d", "-s", "notes", "sleep 20"],
                env=env,
                check=True,
                capture_output=True,
            )
            r = subprocess.run(
                ["tmux", "-L", sock_name, "list-keys", "-T", "prefix"],
                env=env,
                capture_output=True,
                text=True,
                check=True,
            )
            lines = [ln for ln in r.stdout.splitlines() if "notes-picker" in ln]
            self.assertEqual(len(lines), 1, msg=f"Expected Prefix N binding, got:\n{r.stdout}")
            self.assertIn(" N ", lines[0])
            self.assertIn("display-popup", lines[0])
            self.assertIn("TMUX_ORIGIN_PANE=#{pane_id}", lines[0])

    def test_05_vault_preservation_verbatim_routing_actions_and_palette_delegation(self) -> None:
        if not shutil.which("tmux") or not shutil.which("nvim"):
            self.skipTest("tmux or nvim not installed")

        with tempfile.TemporaryDirectory(prefix="ak-nd-pick-", ignore_cleanup_errors=True) as td:
            base = Path(td)
            env = _isolated_env(base)
            sock_name = f"ak-np-{os.getpid()}"
            self.addCleanup(_kill_tmux_socket, sock_name, env)

            vault = base / "vault"
            (vault / ".obsidian").mkdir(parents=True)
            (vault / ".git").mkdir(parents=True)
            (vault / ".trash").mkdir(parents=True)
            (vault / "adr").mkdir(parents=True)

            # Ignored metadata/trash files
            (vault / ".obsidian" / "workspace.md").write_text("# internal\n", encoding="utf-8")
            (vault / ".git" / "ignored.md").write_text("# git\n", encoding="utf-8")
            (vault / ".trash" / "old.md").write_text("# trash\n", encoding="utf-8")

            # Real vault notes with wikilinks and special filenames
            n_space = vault / "Project Plan.md"
            n_uni = vault / "日本語-café.md"
            n_dash = vault / "-dash-note.md"
            n_quote = vault / """note's "v1".md"""
            n_sub = vault / "adr" / "0001-decision.md"

            n_space.write_text("# Project Plan\nLink: [[日本語-café|Cafe]] #ops\n", encoding="utf-8")
            n_uni.write_text("# Café\nBack to [[Project Plan]]\n", encoding="utf-8")
            n_dash.write_text("# Dash Note\n[[adr/0001-decision]]\n", encoding="utf-8")
            n_quote.write_text("# Quoted\n[['target']]\n", encoding="utf-8")
            n_sub.write_text("# ADR 0001\nStatus: Accepted\n", encoding="utf-8")

            before_vault = _snapshot_vault(vault)

            # Start isolated tmux server + managed Neovim session
            subprocess.run(
                ["tmux", "-L", sock_name, "-f", str(TMUX_CONF), "new-session", "-d", "-s", "nv", "-c", str(vault), "sleep 40"],
                env=env,
                check=True,
                capture_output=True,
            )
            info = subprocess.run(
                ["tmux", "-L", sock_name, "display-message", "-p", "-t", "=nv:", "#{socket_path}|#{pid}|#{pane_id}"],
                env=env,
                capture_output=True,
                text=True,
                check=True,
            ).stdout.strip()
            sock_path, server_pid, pane_id = info.split("|")
            c_env = env.copy()
            c_env["TMUX"] = f"{sock_path},{server_pid},0"
            c_env["TMUX_PANE"] = pane_id
            c_env["TMUX_ORIGIN_PANE"] = pane_id
            c_env["NOTES_DIR"] = str(vault)
            c_env["NOTES_PICKER_ASSUME_TTY"] = "1"
            c_env["PALETTE_ASSUME_TTY"] = "1"

            subprocess.run(
                [str(EDITOR), "--create", "--session-name", "nv", "--cwd", str(vault)],
                env=c_env,
                check=True,
                capture_output=True,
            )
            meta_txt = subprocess.run(
                [str(EDITOR), "--print-metadata", "--session-name", "nv"],
                env=c_env,
                capture_output=True,
                text=True,
                check=True,
            ).stdout
            nvim_sock = Path(dict(ln.split("=", 1) for ln in meta_txt.splitlines() if "=" in ln)["socket"])

            stub_dir = base / "stubbin"
            stub_dir.mkdir()
            pick_env = c_env.copy()
            pick_env["PATH"] = f"{stub_dir}:{c_env['PATH']}"

            # 1. Verify fzf input skips .obsidian/.git/.trash and Enter routes special filenames verbatim via RPC
            seen_input = base / "seen_notes.txt"
            for target_name in ("Project Plan.md", "日本語-café.md", "-dash-note.md", """note's "v1".md"""):
                fzf_cap = stub_dir / "fzf"
                fzf_cap.write_text(
                    f"""#!/usr/bin/env python3
import sys
data = sys.stdin.buffer.read()
items = [x.decode("utf-8", errors="surrogateescape") for x in data.split(b"\\0") if x]
open({str(seen_input)!r}, "w", encoding="utf-8").write("\\n".join(items))
chosen = next(it for it in items if it.endswith({("/" + target_name)!r}))
sys.stdout.buffer.write(b"\\0" + chosen.encode("utf-8", errors="surrogateescape") + b"\\0")
""",
                    encoding="utf-8",
                )
                os.chmod(fzf_cap, 0o755)
                r_ent = subprocess.run([str(NOTES_PICKER)], env=pick_env, capture_output=True, text=True, timeout=15)
                self.assertEqual(r_ent.returncode, 0, msg=r_ent.stderr)

            listed = seen_input.read_text(encoding="utf-8").splitlines()
            self.assertEqual(len(listed), 5, msg=f"Expected 5 vault notes, got: {listed}")
            for bad in (".obsidian", ".git", ".trash"):
                self.assertFalse(any(bad in x for x in listed), msg=f"Leaked ignored path {bad}: {listed}")

            bufs = _nvim_list_bufs_over_rpc(nvim_sock, c_env)
            for expected_note in (n_space, n_uni, n_dash, n_quote):
                self.assertIn(str(expected_note.resolve()), bufs)

            # 2. Verify `palette notes` delegates to notes-picker and opens adr/0001-decision.md in managed Neovim
            _write_fzf_stub(stub_dir, "", pick_pattern="0001-decision.md")
            r_pal = subprocess.run([str(PALETTE), "notes"], env=pick_env, capture_output=True, text=True, timeout=15)
            self.assertEqual(r_pal.returncode, 0, msg=r_pal.stderr)
            bufs2 = _nvim_list_bufs_over_rpc(nvim_sock, c_env)
            self.assertIn(str(n_sub.resolve()), bufs2)

            # 3. Verify Alt-g launches glow -s light -p -- <note> when TMUX_THEME_VARIANT=light
            glow_log = base / "glow_argv.json"
            glow_stub = stub_dir / "glow"
            glow_stub.write_text(
                f"#!/usr/bin/env python3\nimport json, sys\nopen({str(glow_log)!r}, 'w').write(json.dumps(sys.argv[1:]))\n",
                encoding="utf-8",
            )
            os.chmod(glow_stub, 0o755)
            _write_fzf_stub(stub_dir, "alt-g", pick_pattern="-dash-note.md")
            theme_cache = Path(c_env["XDG_CACHE_HOME"]) / "tmux"
            theme_cache.mkdir(parents=True, exist_ok=True)
            (theme_cache / "palette.env").write_text(
                "TMUX_THEME_VARIANT=light\nFG=#575279\nBG=#faf4ed\nACCENT=#907aa9\nSURFACE2=#EADCCF\nACCENT2=#56949f\nWARNING=#ea9d34\nERROR=#b4637a\nSUCCESS=#286983\nMUTED=#908B9D\nBORDER=#b0acb9\n",
                encoding="utf-8",
            )
            r_glow = subprocess.run([str(NOTES_PICKER)], env=pick_env, capture_output=True, text=True, timeout=10)
            self.assertEqual(r_glow.returncode, 0, msg=r_glow.stderr)
            self.assertEqual(
                json.loads(glow_log.read_text(encoding="utf-8")),
                ["-s", "light", "-p", "--", str(n_dash.resolve())],
            )

            # 4. Verify Alt-o launches Flatpak Obsidian with obsidian://open?path=...
            fp_log = base / "fp_obsidian.json"
            _write_flatpak_stub(stub_dir, fp_log, installed=True)
            _write_fzf_stub(stub_dir, "alt-o", pick_pattern="Project Plan.md")
            r_obs = subprocess.run([str(NOTES_PICKER)], env=pick_env, capture_output=True, text=True, timeout=10)
            self.assertEqual(r_obs.returncode, 0, msg=r_obs.stderr)
            fp_args = json.loads(fp_log.read_text(encoding="utf-8"))
            self.assertEqual(fp_args[:2], ["run", "md.obsidian.Obsidian"])
            self.assertTrue(fp_args[2].startswith("obsidian://open?path="))
            self.assertIn("Project%20Plan.md", fp_args[2])

            # 5. Default ~/Notes when NOTES_DIR is unset + Alt-g less fallback when glow is missing
            default_notes = Path(c_env["HOME"]) / "Notes"
            default_notes.mkdir(parents=True)
            def_note = default_notes / "default.md"
            def_note.write_text("# Default ~/Notes\n[[Keep]]\n", encoding="utf-8")
            before_def = _snapshot_vault(default_notes)

            no_glow_bin = _restricted_bin(
                base / "noglowbin",
                ("sh", "bash", "find", "realpath", "mktemp", "chmod", "rm", "mkdir", "id", "tr", "sha256sum", "awk", "cat"),
            )
            less_log = base / "less_argv.json"
            less_stub = no_glow_bin / "less"
            less_stub.write_text(
                f"#!{sys.executable}\nimport json, sys\nopen({str(less_log)!r}, 'w').write(json.dumps(sys.argv[1:]))\n",
                encoding="utf-8",
            )
            os.chmod(less_stub, 0o755)
            _write_fzf_stub(no_glow_bin, "alt-g", pick_index=0)

            def_env = c_env.copy()
            def_env.pop("NOTES_DIR", None)
            def_env["PATH"] = str(no_glow_bin)
            r_def = subprocess.run([str(NOTES_PICKER)], env=def_env, capture_output=True, text=True, timeout=10)
            self.assertEqual(r_def.returncode, 0, msg=r_def.stderr)
            self.assertEqual(json.loads(less_log.read_text(encoding="utf-8")), ["--", str(def_note.resolve())])
            self.assertEqual(_snapshot_vault(default_notes), before_def)

            # Assert custom vault sha256 + mtime_ns untouched across all tests
            self.assertEqual(_snapshot_vault(vault), before_vault)

    def test_06_notes_picker_graceful_fallbacks(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-nd-fb-") as td:
            base = Path(td)
            env = _isolated_env(base)
            env["NOTES_PICKER_ASSUME_TTY"] = "1"

            # 1. Missing NOTES_DIR -> exit 0 with helpful note
            env["NOTES_DIR"] = str(base / "does-not-exist")
            r_missing = subprocess.run([str(NOTES_PICKER)], env=env, capture_output=True, text=True, timeout=5)
            self.assertEqual(r_missing.returncode, 0, msg=r_missing.stderr)
            self.assertIn("does not exist", r_missing.stderr)

            # 2. Empty NOTES_DIR (only .obsidian) -> exit 0
            empty_vault = base / "empty_vault"
            (empty_vault / ".obsidian").mkdir(parents=True)
            (empty_vault / ".obsidian" / "ignore.md").write_text("x\n", encoding="utf-8")
            env["NOTES_DIR"] = str(empty_vault)
            r_empty = subprocess.run([str(NOTES_PICKER)], env=env, capture_output=True, text=True, timeout=5)
            self.assertEqual(r_empty.returncode, 0, msg=r_empty.stderr)
            self.assertIn("no markdown notes", r_empty.stderr)

            # 3. Missing fzf -> exit 0 gracefully
            valid_vault = base / "valid_vault"
            valid_vault.mkdir()
            (valid_vault / "a.md").write_text("# A\n", encoding="utf-8")
            env["NOTES_DIR"] = str(valid_vault)
            no_fzf_bin = _restricted_bin(
                base / "nofzf",
                ("sh", "bash", "find", "realpath", "mktemp", "chmod", "rm", "mkdir", "id"),
            )
            no_fzf_env = env.copy()
            no_fzf_env["PATH"] = str(no_fzf_bin)
            r_nofzf = subprocess.run([str(NOTES_PICKER)], env=no_fzf_env, capture_output=True, text=True, timeout=5)
            self.assertEqual(r_nofzf.returncode, 0, msg=r_nofzf.stderr)
            self.assertIn("fzf is not installed", r_nofzf.stderr)

            # 4. Missing flatpak on Alt-o -> exit 1 with clear error, vault untouched
            _write_fzf_stub(no_fzf_bin, "alt-o", pick_index=0)
            r_no_fp = subprocess.run([str(NOTES_PICKER)], env=no_fzf_env, capture_output=True, text=True, timeout=5)
            self.assertEqual(r_no_fp.returncode, 1)
            self.assertIn("flatpak is not installed", r_no_fp.stderr)


class TestTelevisionNotesDocsTldrChannels(unittest.TestCase):
    def test_07_tv_channels_registered_and_valid_toml(self) -> None:
        for name in ("notes", "docs", "tldr"):
            doc = tomllib.loads((TV_CABLE / f"{name}.toml").read_text(encoding="utf-8"))
            self.assertEqual(doc["metadata"]["name"], name)
            self.assertIn("source", doc)
            self.assertIn("preview", doc)
            self.assertIn("actions", doc)

        if shutil.which("tv"):
            r = subprocess.run(
                ["tv", "--config-file", str(TV_CFG), "--cable-dir", str(TV_CABLE), "list-channels"],
                capture_output=True,
                text=True,
                check=True,
                timeout=10,
            )
            channels = {ln.strip() for ln in r.stdout.splitlines() if ln.strip()}
            self.assertTrue({"notes", "docs", "tldr"}.issubset(channels))

    def test_08_notes_and_docs_channel_commands_and_fallbacks(self) -> None:
        notes_doc = tomllib.loads((TV_CABLE / "notes.toml").read_text(encoding="utf-8"))
        docs_doc = tomllib.loads((TV_CABLE / "docs.toml").read_text(encoding="utf-8"))

        with tempfile.TemporaryDirectory(prefix="ak-nd-tv-") as td:
            base = Path(td)
            env = _isolated_env(base)

            # Notes channel: missing NOTES_DIR -> exits 0 cleanly with empty stdout
            env["NOTES_DIR"] = str(base / "missing-vault")
            r_miss = subprocess.run(
                ["sh", "-c", notes_doc["source"]["command"]],
                env=env,
                capture_output=True,
                text=True,
                timeout=5,
            )
            self.assertEqual(r_miss.returncode, 0, msg=r_miss.stderr)
            self.assertEqual(r_miss.stdout.strip(), "")

            # Notes channel with vault + find fallback (no fd, no glow)
            vault = base / "vault"
            (vault / ".obsidian").mkdir(parents=True)
            (vault / ".obsidian" / "cfg.md").write_text("skip\n", encoding="utf-8")
            n1 = vault / "runbook.md"
            n1.write_text("# Runbook\n[[Other]]\n", encoding="utf-8")
            snap = _snapshot_vault(vault)

            min_bin = _restricted_bin(base / "minbin", ("sh", "find", "sed", "head", "cat"))
            fb_env = env.copy()
            fb_env["PATH"] = str(min_bin)
            fb_env["NOTES_DIR"] = str(vault)
            r_notes = subprocess.run(
                ["sh", "-c", notes_doc["source"]["command"]],
                env=fb_env,
                capture_output=True,
                text=True,
                timeout=5,
            )
            self.assertEqual(r_notes.returncode, 0, msg=r_notes.stderr)
            self.assertEqual(r_notes.stdout.splitlines(), [str(n1)])

            preview_cmd = notes_doc["preview"]["command"].replace("{}", str(n1))
            r_prev = subprocess.run(["sh", "-c", preview_cmd], env=fb_env, capture_output=True, text=True, timeout=5)
            self.assertEqual(r_prev.returncode, 0, msg=r_prev.stderr)
            self.assertIn("# Runbook", r_prev.stdout)
            self.assertEqual(_snapshot_vault(vault), snap)

            # Docs channel: finds README, ADR, runbook.markdown, excludes .git / .venv / node_modules
            proj = base / "proj"
            (proj / "docs" / "adr").mkdir(parents=True)
            (proj / "docs" / "runbooks").mkdir(parents=True)
            (proj / ".git").mkdir()
            (proj / ".venv").mkdir()
            (proj / "README.md").write_text("# Project\n", encoding="utf-8")
            (proj / "docs" / "adr" / "0001.md").write_text("# ADR\n", encoding="utf-8")
            (proj / "docs" / "runbooks" / "ops.markdown").write_text("# Ops\n", encoding="utf-8")
            (proj / ".git" / "internal.md").write_text("no\n", encoding="utf-8")
            (proj / ".venv" / "pkg.md").write_text("no\n", encoding="utf-8")

            r_docs = subprocess.run(
                ["sh", "-c", docs_doc["source"]["command"]],
                cwd=proj,
                env=fb_env,
                capture_output=True,
                text=True,
                timeout=5,
            )
            self.assertEqual(r_docs.returncode, 0, msg=r_docs.stderr)
            found_docs = set(r_docs.stdout.splitlines())
            self.assertEqual(found_docs, {"README.md", "docs/adr/0001.md", "docs/runbooks/ops.markdown"})

    def test_09_tldr_channel_missing_tool_missing_cache_and_mocked_pages(self) -> None:
        tldr_doc = tomllib.loads((TV_CABLE / "tldr.toml").read_text(encoding="utf-8"))

        with tempfile.TemporaryDirectory(prefix="ak-nd-tldr-") as td:
            base = Path(td)
            env = _isolated_env(base)

            # 1. Missing tldr binary -> source empty (rc 0), preview explains missing tealdeer
            no_tldr_bin = _restricted_bin(base / "notldr", ("sh", "printf"))
            miss_env = env.copy()
            miss_env["PATH"] = str(no_tldr_bin)

            r_src = subprocess.run(["sh", "-c", tldr_doc["source"]["command"]], env=miss_env, capture_output=True, text=True, timeout=5)
            self.assertEqual(r_src.returncode, 0, msg=r_src.stderr)
            self.assertEqual(r_src.stdout.strip(), "")

            r_prev = subprocess.run(
                ["sh", "-c", tldr_doc["preview"]["command"].replace("{}", "git")],
                env=miss_env,
                capture_output=True,
                text=True,
                timeout=5,
            )
            self.assertEqual(r_prev.returncode, 0, msg=r_prev.stderr)
            self.assertIn("not installed", r_prev.stdout)

            # 2. Real tldr with empty/missing page cache -> source MUST NOT leak Note prose!
            if shutil.which("tldr"):
                r_real_empty = subprocess.run(
                    ["sh", "-c", tldr_doc["source"]["command"]],
                    env=env,
                    capture_output=True,
                    text=True,
                    timeout=5,
                )
                self.assertEqual(r_real_empty.returncode, 0, msg=r_real_empty.stderr)
                self.assertEqual(r_real_empty.stdout.strip(), "")

                r_real_prev = subprocess.run(
                    ["sh", "-c", tldr_doc["preview"]["command"].replace("{}", "git")],
                    env=env,
                    capture_output=True,
                    text=True,
                    timeout=5,
                )
                self.assertEqual(r_real_prev.returncode, 0, msg=r_real_prev.stderr)
                self.assertIn("tldr page unavailable for git", r_real_prev.stdout)

            # 3. Mocked tldr binary -> lists pages, previews page, invokes pager action
            stub_dir = base / "stubbin"
            stub_dir.mkdir()
            pager_log = base / "tldr_pager.json"
            tldr_stub = stub_dir / "tldr"
            tldr_stub.write_text(
                f"""#!/usr/bin/env python3
import json, sys
args = sys.argv[1:]
if "--list" in args:
    print("git\\nrg\\ntmux")
elif "--pager" in args:
    open({str(pager_log)!r}, "w").write(json.dumps(args))
else:
    print(f"cheatsheet for {{args[-1]}}")
""",
                encoding="utf-8",
            )
            os.chmod(tldr_stub, 0o755)
            mock_env = env.copy()
            mock_env["PATH"] = f"{stub_dir}:{env['PATH']}"

            r_msrc = subprocess.run(["sh", "-c", tldr_doc["source"]["command"]], env=mock_env, capture_output=True, text=True, timeout=5)
            self.assertEqual(r_msrc.returncode, 0, msg=r_msrc.stderr)
            self.assertEqual(r_msrc.stdout.splitlines(), ["git", "rg", "tmux"])

            r_mprev = subprocess.run(
                ["sh", "-c", tldr_doc["preview"]["command"].replace("{}", "rg")],
                env=mock_env,
                capture_output=True,
                text=True,
                timeout=5,
            )
            self.assertEqual(r_mprev.returncode, 0, msg=r_mprev.stderr)
            self.assertIn("cheatsheet for rg", r_mprev.stdout)

            r_mact = subprocess.run(
                ["sh", "-c", tldr_doc["actions"]["pager"]["command"].replace("{}", "rg")],
                env=mock_env,
                capture_output=True,
                text=True,
                timeout=5,
            )
            self.assertEqual(r_mact.returncode, 0, msg=r_mact.stderr)
            self.assertEqual(json.loads(pager_log.read_text(encoding="utf-8")), ["--pager", "--", "rg"])


class TestAppLauncherDocsInteroperability(unittest.TestCase):
    def test_10_app_launcher_exposes_glow_and_tldr_when_present(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-nd-app-") as td:
            base = Path(td)
            env = _isolated_env(base)
            stub_dir = _restricted_bin(
                base / "stubbin",
                ("sh", "bash", "cat", "chmod", "mkdir", "rm", "dirname", "pwd"),
            )
            for name in ("glow", "tldr"):
                tool = stub_dir / name
                tool.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
                os.chmod(tool, 0o755)

            app_env = env.copy()
            app_env["PATH"] = str(stub_dir)
            r = subprocess.run([str(APP_LAUNCHER), "--list", str(base)], env=app_env, capture_output=True, text=True, timeout=5)
            self.assertEqual(r.returncode, 0, msg=r.stderr)
            self.assertIn("glow  [Docs]", r.stdout)
            self.assertIn("tldr  [Docs]", r.stdout)


if __name__ == "__main__":
    unittest.main()
