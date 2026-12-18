#!/usr/bin/env python3
"""End-to-end validation suite for AIKYA (Ticket 11 / SPEC.md §5.3 & §5.4).

Exercises all 15 end-to-end scenarios, security invariants, and `bin/sync`
lifecycle (`--dry-run`, `--apply`, `--rollback`) against strictly isolated
`$HOME`, `$XDG_*`, `TMUX_TMPDIR`, and private tmux sockets so the user's live
sessions, Kitty, Nushell, LazyGit, and personal files are never touched.
"""

from __future__ import annotations

import fcntl
import hashlib
import json
import os
import pty
import re
import select
import shutil
import stat
import subprocess
import sys
import tempfile
import termios
import time
import tomllib
import unittest
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parent.parent
SYNC_BIN = REPO_ROOT / "bin" / "sync"
KEYBINDS_CHECK = REPO_ROOT / "scripts" / "keybinds-check"
REAL_NVIM_DATA = Path(os.path.expanduser("~")) / ".local" / "share" / "nvim"


def _sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _make_isolated_env(
    base: Path,
    *,
    apply_sync: bool = True,
    with_mock_pkill: bool = True,
) -> tuple[dict[str, str], dict[str, Path]]:
    home = base / "h"
    cfg = home / ".config"
    cache = home / ".cache"
    state = home / ".local" / "state"
    data = home / ".local" / "share"
    rt = base / "rt"
    tmx = base / "tmx"
    mock_bin = base / "mockbin"
    for d in (home, cfg, cache, state, data, mock_bin):
        d.mkdir(parents=True, exist_ok=True, mode=0o755)
    for d in (rt, tmx):
        d.mkdir(parents=True, exist_ok=True, mode=0o700)

    env = os.environ.copy()
    for var in (
        "TMUX",
        "TMUX_PANE",
        "TMUX_ORIGIN_PANE",
        "SUPERFILE_ORIGIN_PANE",
        "PALETTE_PANE",
        "TMUX_PLUGIN_MANAGER_PATH",
        "SSH_CONNECTION",
        "SSH_CLIENT",
        "SSH_TTY",
        "KITTY_SHELL_DRY_RUN",
        "BAT_THEME",
        "GLOW_STYLE",
        "STARSHIP_CONFIG",
        "FZF_DEFAULT_OPTS",
        "NOTES_DIR",
    ):
        env.pop(var, None)

    if with_mock_pkill:
        pkill_log = base / "pkill.log"
        pkill = mock_bin / "pkill"
        pkill.write_text(
            f"#!/bin/sh\nprintf '%s\\n' \"$*\" >> {str(pkill_log)!r}\nexit 0\n",
            encoding="utf-8",
        )
        os.chmod(pkill, 0o755)
        env["PATH"] = f"{mock_bin}:{env.get('PATH', '/usr/local/bin:/usr/bin:/bin')}"

    env["HOME"] = str(home)
    env["XDG_CONFIG_HOME"] = str(cfg)
    env["XDG_CACHE_HOME"] = str(cache)
    env["XDG_STATE_HOME"] = str(state)
    env["XDG_DATA_HOME"] = str(data)
    env["XDG_RUNTIME_DIR"] = str(rt)
    env["TMPDIR"] = str(rt)
    env["TMUX_TMPDIR"] = str(tmx)
    env["TMUX_CONF"] = str(cfg / "tmux")
    env["TERM"] = "xterm-256color"

    if apply_sync:
        res = subprocess.run(
            [sys.executable, str(SYNC_BIN), "--repo-root", str(REPO_ROOT), "--home", str(home), "--apply"],
            env=env,
            capture_output=True,
            text=True,
            timeout=20,
        )
        if res.returncode != 0:
            raise RuntimeError(f"bin/sync --apply failed: {res.stderr}\n{res.stdout}")
        iso_nvim_data = data / "nvim"
        iso_nvim_data.mkdir(parents=True, exist_ok=True)
        for sub in ("site", "treesitter"):
            src = REAL_NVIM_DATA / sub
            dst = iso_nvim_data / sub
            if src.is_dir() and not dst.exists():
                dst.symlink_to(src)

    paths = {
        "home": home,
        "cfg": cfg,
        "cache": cache,
        "state": state,
        "data": data,
        "rt": rt,
        "tmx": tmx,
        "mock_bin": mock_bin,
        "pkill_log": base / "pkill.log",
    }
    return env, paths


def _kill_tmux_dir(tmx_dir: Path, env: dict[str, str]) -> None:
    c_env = env.copy()
    c_env.pop("TMUX", None)
    c_env.pop("TMUX_PANE", None)
    assert c_env.get("TMUX_TMPDIR") == str(tmx_dir), "Refusing kill-server outside isolated TMUX_TMPDIR"
    sock_dir = tmx_dir / f"tmux-{os.getuid()}"
    if not sock_dir.exists():
        return
    subprocess.run(["tmux", "kill-server"], env=c_env, capture_output=True, timeout=5)
    deadline = time.monotonic() + 2.0
    while time.monotonic() < deadline:
        r = subprocess.run(["tmux", "list-sessions"], env=c_env, capture_output=True, timeout=2)
        if r.returncode != 0 and not (sock_dir / "default").exists():
            break
        time.sleep(0.02)
    time.sleep(0.05)


def _kill_proc(proc: subprocess.Popen[bytes] | subprocess.Popen[str]) -> None:
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=3)


def _spawn_pty(cmd: list[str], *, cwd: Path, env: dict[str, str]) -> tuple[subprocess.Popen[bytes], int]:
    master_fd, slave_fd = pty.openpty()

    def _ctty() -> None:
        os.setsid()
        fcntl.ioctl(slave_fd, termios.TIOCSCTTY, 0)

    proc = subprocess.Popen(
        cmd,
        cwd=cwd,
        env=env,
        stdin=slave_fd,
        stdout=slave_fd,
        stderr=slave_fd,
        preexec_fn=_ctty,
        close_fds=True,
    )
    os.close(slave_fd)
    return proc, master_fd


def _drain_pty(master_fd: int, duration: float = 0.25) -> bytes:
    buf = bytearray()
    deadline = time.monotonic() + duration
    while time.monotonic() < deadline:
        r, _, _ = select.select([master_fd], [], [], 0.03)
        if not r:
            continue
        try:
            chunk = os.read(master_fd, 4096)
            if not chunk:
                break
            buf.extend(chunk)
        except OSError:
            break
    return bytes(buf)


def _nvim_bufs_over_rpc(sock: Path, env: dict[str, str]) -> list[str]:
    lua = (
        'local sock = arg[1]\n'
        'local ok, chan = pcall(vim.fn.sockconnect, "pipe", sock, { rpc = true })\n'
        'if not ok or chan == 0 then os.exit(1) end\n'
        'local res = vim.rpcrequest(chan, "nvim_exec_lua", [[\n'
        '  local out = {}\n'
        '  for _, b in ipairs(vim.api.nvim_list_bufs()) do\n'
        '    local name = vim.api.nvim_buf_get_name(b)\n'
        '    if name ~= "" then out[#out + 1] = name end\n'
        '  end\n'
        '  return out\n'
        ']], {})\n'
        'vim.fn.chanclose(chan)\n'
        'io.write(vim.json.encode(res))\n'
    )
    with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False) as tf:
        tf.write(lua)
        script = Path(tf.name)
    try:
        r = subprocess.run(
            ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "-l", str(script), str(sock)],
            env=env,
            capture_output=True,
            text=True,
            timeout=5,
        )
        if r.returncode != 0:
            raise AssertionError(f"RPC query failed: {r.stderr}")
        return json.loads(r.stdout)
    finally:
        script.unlink(missing_ok=True)


def _nvim_theme_over_rpc(sock: Path, env: dict[str, str]) -> dict[str, str]:
    lua = (
        'local sock = arg[1]\n'
        'local ok, chan = pcall(vim.fn.sockconnect, "pipe", sock, { rpc = true })\n'
        'if not ok or chan == 0 then os.exit(1) end\n'
        'local res = vim.rpcrequest(chan, "nvim_exec_lua", [[\n'
        '  return { colors_name = vim.g.colors_name, background = vim.o.background }\n'
        ']], {})\n'
        'vim.fn.chanclose(chan)\n'
        'io.write(vim.json.encode(res))\n'
    )
    with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False) as tf:
        tf.write(lua)
        script = Path(tf.name)
    try:
        r = subprocess.run(
            ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "-l", str(script), str(sock)],
            env=env,
            capture_output=True,
            text=True,
            timeout=5,
        )
        if r.returncode != 0:
            raise AssertionError(f"RPC theme query failed: {r.stderr}")
        return json.loads(r.stdout)
    finally:
        script.unlink(missing_ok=True)


def _read_meta(meta_path: Path) -> dict[str, str]:
    out: dict[str, str] = {}
    for line in meta_path.read_text(encoding="utf-8").splitlines():
        if "=" in line:
            k, v = line.split("=", 1)
            out[k] = v
    return out


class TestAikyaEndToEnd15Scenarios(unittest.TestCase):
    """Black-box end-to-end validation of all 15 scenarios in SPEC.md §5.3."""

    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(prefix="ak-e2e-")
        self.base = Path(self._tmp.name)
        self.env, self.paths = _make_isolated_env(self.base)
        self.addCleanup(self._tmp.cleanup)
        self.addCleanup(_kill_tmux_dir, self.paths["tmx"], self.env)

    def _scripts(self) -> Path:
        return self.paths["cfg"] / "tmux" / "scripts"

    def _tmux_conf(self) -> Path:
        return self.paths["cfg"] / "tmux" / "tmux.conf"

    def _create_project_session(self, proj_dir: Path) -> str:
        sessionizer = self._scripts() / "sessionizer"
        name = subprocess.run(
            ["bash", "-c", f'. {str(sessionizer)!r} && session_name_for "$1"', "_", str(proj_dir.resolve())],
            env=self.env, capture_output=True, text=True, check=True,
        ).stdout.strip()
        proc, mfd = _spawn_pty([str(sessionizer), "--no-editor", str(proj_dir)], cwd=proj_dir, env=self.env)
        try:
            deadline = time.monotonic() + 8.0
            while time.monotonic() < deadline:
                cl = subprocess.run(
                    ["tmux", "list-clients", "-t", f"={name}"],
                    env=self.env, capture_output=True, text=True,
                )
                if cl.returncode == 0 and cl.stdout.strip():
                    break
                time.sleep(0.05)
            subprocess.run(["tmux", "detach-client", "-s", f"={name}"], env=self.env, capture_output=True)
            proc.wait(timeout=5)
        finally:
            os.close(mfd)
            _kill_proc(proc)
        self.assertEqual(
            subprocess.run(["tmux", "has-session", "-t", f"={name}"], env=self.env, capture_output=True).returncode,
            0,
            f"Failed to create session {name} for {proj_dir}",
        )
        return name

    def _wait_session_meta(self, session_name: str, timeout: float = 8.0) -> tuple[Path, dict[str, str]]:
        ed_root = self.paths["rt"] / "ak" / "ed"
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if ed_root.is_dir():
                for meta_file in ed_root.glob("*/meta"):
                    meta = _read_meta(meta_file)
                    if meta.get("session_name") == session_name and meta.get("socket"):
                        sock = Path(meta["socket"])
                        if sock.exists():
                            return meta_file, meta
            time.sleep(0.05)
        self.fail(f"Timed out waiting for managed editor metadata for session {session_name}")

    # ------------------------------------------------------------------
    # Scenario 1: Kitty ordinary attach & HOME runway
    # ------------------------------------------------------------------
    def test_01_kitty_ordinary_attach_and_runway(self) -> None:
        kitty_conf = (self.paths["cfg"] / "kitty" / "kitty.conf").read_text(encoding="utf-8")
        self.assertIn("shell $HOME/.config/kitty/kitty-shell", kitty_conf)
        self.assertIn("allow_remote_control no", kitty_conf)
        self.assertIn("include active-theme.conf", kitty_conf)

        kitty_shell = self.paths["cfg"] / "kitty" / "kitty-shell"
        proj = self.paths["home"] / "Projects" / "alpha"
        unknown = self.paths["home"] / "scratch-unknown"
        proj.mkdir(parents=True)
        unknown.mkdir(parents=True)

        # Create canonical project session first without editor.
        expected_proj = self._create_project_session(proj)
        self.assertTrue(expected_proj.startswith("alpha-"), expected_proj)

        # Ordinary PTY kitty-shell in proj attaches exact canonical session without creating editor.
        dry_env = {**self.env, "SESSIONIZER_NO_EDITOR": "1", "KITTY_SHELL_DRY_RUN": "1"}
        proc, mfd = _spawn_pty([str(kitty_shell)], cwd=proj, env=dry_env)
        try:
            proc.wait(timeout=5)
            out = _drain_pty(mfd, 0.2).decode("utf-8", errors="replace").strip()
        finally:
            os.close(mfd)
            _kill_proc(proc)
        self.assertEqual(proc.returncode, 0, out)
        self.assertEqual(out, expected_proj)

        wins = subprocess.run(
            ["tmux", "list-windows", "-t", f"={expected_proj}", "-F", "#W"],
            env=self.env,
            capture_output=True,
            text=True,
        )
        self.assertNotIn("edit", wins.stdout.splitlines())

        # Unknown cwd lands in shell-only runway-* session rooted at $HOME.
        proc2, mfd2 = _spawn_pty([str(kitty_shell)], cwd=unknown, env=dry_env)
        try:
            proc2.wait(timeout=5)
            out2 = _drain_pty(mfd2, 0.2).decode("utf-8", errors="replace").strip()
        finally:
            os.close(mfd2)
            _kill_proc(proc2)
        self.assertEqual(proc2.returncode, 0, out2)
        self.assertRegex(out2, r"^runway-[0-9a-f]{6}$")

    # ------------------------------------------------------------------
    # Scenario 2: Kitty bypass paths
    # ------------------------------------------------------------------
    def test_02_kitty_bypass_paths(self) -> None:
        kitty_shell = self.paths["cfg"] / "kitty" / "kitty-shell"
        kitty_conf = (self.paths["cfg"] / "kitty" / "kitty.conf").read_text(encoding="utf-8")
        f10_lines = [ln.strip() for ln in kitty_conf.splitlines() if "kitty_mod+f10" in ln and not ln.lstrip().startswith("#")]
        self.assertTrue(any("/usr/bin/fish" in ln and "dev --pick" not in ln for ln in f10_lines), f10_lines)

        # 1. Explicit command argument
        r_cmd = subprocess.run(
            [str(kitty_shell), "-c", "printf BYPASS_EXPLICIT"],
            env=self.env,
            capture_output=True,
            text=True,
            timeout=5,
        )
        self.assertEqual(r_cmd.returncode, 0)
        self.assertEqual(r_cmd.stdout, "BYPASS_EXPLICIT")

        # 2. Non-TTY stdio
        r_pipe = subprocess.run(
            [str(kitty_shell)],
            input="",
            env={**self.env, "SHELL": "/bin/sh", "KITTY_SHELL_DRY_RUN": "1"},
            capture_output=True,
            text=True,
            timeout=5,
        )
        self.assertEqual(r_pipe.returncode, 0)
        self.assertEqual(r_pipe.stdout.strip(), "bypass")

        # 3. Nested $TMUX and 4. $SSH_CONNECTION inside a real PTY
        for extra_var, extra_val in (
            ("TMUX", "/tmp/fake,123,0"),
            ("SSH_CONNECTION", "10.0.0.1 12345 10.0.0.2 22"),
        ):
            proc, mfd = _spawn_pty(
                [str(kitty_shell)],
                cwd=self.paths["home"],
                env={**self.env, "KITTY_SHELL_DRY_RUN": "1", extra_var: extra_val},
            )
            try:
                proc.wait(timeout=5)
                out = _drain_pty(mfd, 0.2).decode("utf-8", errors="replace")
            finally:
                os.close(mfd)
                _kill_proc(proc)
            self.assertEqual(proc.returncode, 0)
            self.assertEqual(out.strip(), "bypass", msg=f"{extra_var} did not bypass: {out!r}")

    # ------------------------------------------------------------------
    # Scenario 3: Project discovery & Zoxide deduplication
    # ------------------------------------------------------------------
    def test_03_project_discovery_and_zoxide_dedup(self) -> None:
        if not shutil.which("zoxide"):
            self.skipTest("zoxide not installed")
        proj_a = self.paths["home"] / "Projects" / "alpha"
        proj_b = self.paths["home"] / "Projects" / "beta"
        zox_extra = self.paths["home"] / "other-place"
        for d in (proj_a, proj_b, zox_extra):
            d.mkdir(parents=True)

        env_z = {**self.env, "TMUX_PROJECT_DIRS": str(self.paths["home"] / "Projects")}
        subprocess.run(["zoxide", "add", str(proj_a)], env=env_z, check=True, timeout=5)
        subprocess.run(["zoxide", "add", str(zox_extra)], env=env_z, check=True, timeout=5)

        zo_dir = self.paths["data"] / "zoxide"
        zo_files = sorted(p for p in zo_dir.rglob("*") if p.is_file())
        self.assertTrue(zo_files, f"Expected zoxide database file in {zo_dir}")
        pre_snaps = {p.relative_to(zo_dir).as_posix(): _sha256(p) for p in zo_files}

        subprocess.run([str(self._scripts() / "sessionizer"), "--refresh"], env=env_z, check=True, timeout=10)
        res = subprocess.run(
            [str(self._scripts() / "sessionizer"), "--list"],
            env=env_z,
            capture_output=True,
            text=True,
            check=True,
            timeout=10,
        )
        lines = [ln for ln in res.stdout.splitlines() if ln.strip()]
        seen_paths = [ln.split("\t", 1)[1] for ln in lines]
        self.assertEqual(len(seen_paths), len(set(seen_paths)), f"Duplicate entries found: {lines}")
        self.assertIn(f"[project]\t{proj_a.resolve()}", lines)
        self.assertIn(f"[project]\t{proj_b.resolve()}", lines)
        self.assertIn(f"[zoxide]\t{zox_extra.resolve()}", lines)
        self.assertNotIn(f"[zoxide]\t{proj_a.resolve()}", lines)
        # Project entries come before zoxide entries.
        idx_proj = next(i for i, ln in enumerate(lines) if ln.startswith("[project]"))
        idx_zox = next(i for i, ln in enumerate(lines) if ln.startswith("[zoxide]"))
        self.assertLess(idx_proj, idx_zox)

        # DB contents untouched
        after_snaps = {
            p.relative_to(zo_dir).as_posix(): _sha256(p)
            for p in sorted(p for p in zo_dir.rglob("*") if p.is_file())
        }
        self.assertEqual(after_snaps, pre_snaps)

    # ------------------------------------------------------------------
    # Scenario 4: Multi-project isolation
    # ------------------------------------------------------------------
    def test_04_multi_project_isolation(self) -> None:
        proj_a = self.paths["home"] / "Projects" / "projA"
        proj_b = self.paths["home"] / "Projects" / "projB"
        proj_a.mkdir(parents=True)
        proj_b.mkdir(parents=True)
        file_a = proj_a / "a.txt"
        file_b = proj_b / "b.txt"
        file_a.write_text("from A\n", encoding="utf-8")
        file_b.write_text("from B\n", encoding="utf-8")

        sess_a = self._create_project_session(proj_a)
        sess_b = self._create_project_session(proj_b)
        self.assertNotEqual(sess_a, sess_b)

        editor = self._scripts() / "editor"
        subprocess.run([str(editor), "--create", "--session-name", sess_a], env=self.env, check=True, timeout=15)
        subprocess.run([str(editor), "--create", "--session-name", sess_b], env=self.env, check=True, timeout=15)
        _, meta_a = self._wait_session_meta(sess_a)
        _, meta_b = self._wait_session_meta(sess_b)
        self.assertNotEqual(meta_a["socket"], meta_b["socket"])
        self.assertLessEqual(len(meta_a["socket"]), 100)
        self.assertLessEqual(len(meta_b["socket"]), 100)

        subprocess.run([str(editor), "--session-name", sess_a, "--", str(file_a)], env=self.env, check=True, timeout=10)
        bufs_a = _nvim_bufs_over_rpc(Path(meta_a["socket"]), self.env)
        bufs_b = _nvim_bufs_over_rpc(Path(meta_b["socket"]), self.env)
        self.assertIn(str(file_a.resolve()), bufs_a)
        self.assertNotIn(str(file_a.resolve()), bufs_b)

    # ------------------------------------------------------------------
    # Scenario 5: Multi-worktree isolation
    # ------------------------------------------------------------------
    def test_05_multi_worktree_isolation(self) -> None:
        main_wt = self.paths["home"] / "Projects" / "repo-main"
        feat_wt = self.paths["home"] / "Projects" / "repo-feat"
        main_wt.mkdir(parents=True)
        git_env = {
            **self.env,
            "GIT_AUTHOR_NAME": "AIKYA",
            "GIT_AUTHOR_EMAIL": "aikya@example.test",
            "GIT_COMMITTER_NAME": "AIKYA",
            "GIT_COMMITTER_EMAIL": "aikya@example.test",
        }
        subprocess.run(["git", "init", "-b", "main", str(main_wt)], env=git_env, check=True, capture_output=True)
        (main_wt / "README.md").write_text("main\n", encoding="utf-8")
        subprocess.run(["git", "-C", str(main_wt), "add", "README.md"], env=git_env, check=True, capture_output=True)
        subprocess.run(["git", "-C", str(main_wt), "commit", "-m", "init"], env=git_env, check=True, capture_output=True)
        subprocess.run(["git", "-C", str(main_wt), "worktree", "add", "-b", "feat-x", str(feat_wt)], env=git_env, check=True, capture_output=True)

        s_main = self._create_project_session(main_wt)
        s_feat = self._create_project_session(feat_wt)
        self.assertNotEqual(s_main, s_feat)

        p_main = subprocess.run(
            ["tmux", "display-message", "-p", "-t", f"={s_main}:", "#{pane_id}"],
            env=self.env, capture_output=True, text=True, check=True,
        ).stdout.strip()
        p_feat = subprocess.run(
            ["tmux", "display-message", "-p", "-t", f"={s_feat}:", "#{pane_id}"],
            env=self.env, capture_output=True, text=True, check=True,
        ).stdout.strip()
        subprocess.run([str(self._scripts() / "git-branch"), "--set", p_main], env=self.env, check=True)
        subprocess.run([str(self._scripts() / "git-branch"), "--set", p_feat], env=self.env, check=True)

        wt_main = subprocess.run(
            ["tmux", "show-options", "-w", "-t", f"={s_main}:", "-qv", "@aikya_worktree"],
            env=self.env, capture_output=True, text=True,
        ).stdout.strip()
        wt_feat = subprocess.run(
            ["tmux", "show-options", "-w", "-t", f"={s_feat}:", "-qv", "@aikya_worktree"],
            env=self.env, capture_output=True, text=True,
        ).stdout.strip()
        self.assertNotEqual(wt_main, wt_feat)
        self.assertTrue(wt_feat, "Linked worktree must set @aikya_worktree")

        editor = self._scripts() / "editor"
        subprocess.run([str(editor), "--create", "--session-name", s_main], env=self.env, check=True, timeout=15)
        subprocess.run([str(editor), "--create", "--session-name", s_feat], env=self.env, check=True, timeout=15)
        _, m1 = self._wait_session_meta(s_main)
        _, m2 = self._wait_session_meta(s_feat)
        self.assertNotEqual(m1["socket"], m2["socket"])

    # ------------------------------------------------------------------
    # Scenario 6: Television (Prefix T) & Fzf (Prefix .) routing
    # ------------------------------------------------------------------
    def test_06_television_and_fzf_routing_and_fallback(self) -> None:
        proj = self.paths["home"] / "Projects" / "tvproj"
        proj.mkdir(parents=True)
        target_file = proj / "picked via tv.txt"
        target_file.write_text("tv content\n", encoding="utf-8")

        env_no_ed = {**self.env, "SESSIONIZER_NO_EDITOR": "1"}
        sess = subprocess.run(
            [str(self._scripts() / "sessionizer"), "--startup", str(proj)],
            env=env_no_ed, capture_output=True, text=True, check=True, timeout=10,
        ).stdout.strip()

        # Verify Prefix T and Prefix . bindings + @vim_navigator_pattern
        keys = subprocess.run(["tmux", "list-keys", "-T", "prefix"], env=self.env, capture_output=True, text=True, check=True).stdout
        self.assertRegex(keys, r"\bT\b.*display-popup.*tv-popup")
        self.assertRegex(keys, r"\.\s+.*display-popup.*palette")
        nav_pat = subprocess.run(["tmux", "show-options", "-gv", "@vim_navigator_pattern"], env=self.env, capture_output=True, text=True, check=True).stdout
        self.assertIn("tv", nav_pat)
        self.assertIn("fzf", nav_pat)

        pane_id = subprocess.run(
            ["tmux", "display-message", "-p", "-t", f"={sess}:", "#{pane_id}"],
            env=self.env, capture_output=True, text=True, check=True,
        ).stdout.strip()

        # Mock tv emitting target_file
        mock_tv = self.paths["mock_bin"] / "tv"
        mock_tv.write_text(f"#!/bin/sh\nprintf '%s\\n' {str(target_file)!r}\n", encoding="utf-8")
        os.chmod(mock_tv, 0o755)

        # 6a. Local fallback when no managed Neovim exists (mock nvim records argv; no edit window created)
        mock_nvim_log = self.base / "mock_nvim.log"
        mock_nvim_dir = self.base / "mock_nvim_bin"
        mock_nvim_dir.mkdir()
        (mock_nvim_dir / "nvim").write_text(
            f"#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\" >> {str(mock_nvim_log)!r}; done\n",
            encoding="utf-8",
        )
        os.chmod(mock_nvim_dir / "nvim", 0o755)

        fallback_env = {
            **self.env,
            "PATH": f"{self.paths['mock_bin']}:{mock_nvim_dir}:{os.environ['PATH']}",
            "TMUX": f"{self.paths['tmx']}/tmux-{os.getuid()}/default,1,0",
            "TMUX_PANE": pane_id,
            "TMUX_ORIGIN_PANE": pane_id,
            "TV_ASSUME_TTY": "1",
        }
        subprocess.run([str(self._scripts() / "tv-popup")], env=fallback_env, check=True, timeout=10)
        self.assertIn(str(target_file.resolve()), mock_nvim_log.read_text(encoding="utf-8").splitlines())
        wins = subprocess.run(["tmux", "list-windows", "-t", f"={sess}", "-F", "#W"], env=self.env, capture_output=True, text=True).stdout.splitlines()
        self.assertNotIn("edit", wins)

        # 6b. With managed Neovim running, tv-popup routes verbatim via RPC without creating another window
        editor = self._scripts() / "editor"
        subprocess.run([str(editor), "--create", "--session-name", sess], env=self.env, check=True, timeout=15)
        _, meta = self._wait_session_meta(sess)

        routed_env = {
            **self.env,
            "TMUX": f"{meta['server_socket']},{meta['server_pid']},0",
            "TMUX_PANE": pane_id,
            "TMUX_ORIGIN_PANE": pane_id,
            "TV_ASSUME_TTY": "1",
        }
        subprocess.run([str(self._scripts() / "tv-popup")], env=routed_env, check=True, timeout=10)
        bufs = _nvim_bufs_over_rpc(Path(meta["socket"]), self.env)
        self.assertIn(str(target_file.resolve()), bufs)

    # ------------------------------------------------------------------
    # Scenario 7: Superfile standalone (spf-cd) & Tmux (Prefix e)
    # ------------------------------------------------------------------
    def test_07_superfile_spf_cd_and_prefix_e_routing(self) -> None:
        spf_cd = self._scripts() / "spf-cd"
        spf_editor = self._scripts() / "spf-editor"

        target_dir = self.paths["home"] / "dir with spaces"
        target_dir.mkdir()
        lastdir_ok = self.base / "lastdir_ok"
        lastdir_ok.write_text(f"cd '{target_dir}'\n", encoding="utf-8")
        r_ok = subprocess.run([str(spf_cd), str(lastdir_ok)], env=self.env, capture_output=True, text=True, check=True)
        self.assertEqual(r_ok.stdout, str(target_dir))

        # Reject malicious injection payloads
        pwned = self.base / "PWNED_SPF"
        bad_file = self.base / "lastdir_bad"
        for payload in (
            f"cd /tmp; touch {pwned}",
            f"cd $({pwned})",
            "cd /tmp\necho evil",
            "cd relative/path",
            "cd /nonexistent-aikya-path-999",
        ):
            bad_file.write_text(payload, encoding="utf-8")
            r_bad = subprocess.run([str(spf_cd), str(bad_file)], env=self.env, capture_output=True, text=True)
            self.assertNotEqual(r_bad.returncode, 0)
            self.assertEqual(r_bad.stdout, "")
        self.assertFalse(pwned.exists())

        # spf-route child-only EDITOR scoping & spf-editor directory actions
        proj = self.paths["home"] / "Projects" / "spfproj"
        sub_dir = proj / "subdir"
        sub_dir.mkdir(parents=True)
        env_no_ed = {**self.env, "SESSIONIZER_NO_EDITOR": "1"}
        sess = subprocess.run(
            [str(self._scripts() / "sessionizer"), "--startup", str(proj)],
            env=env_no_ed, capture_output=True, text=True, check=True, timeout=10,
        ).stdout.strip()
        pane_id = subprocess.run(
            ["tmux", "display-message", "-p", "-t", f"={sess}:", "#{pane_id}"],
            env=self.env, capture_output=True, text=True, check=True,
        ).stdout.strip()
        srv_info = subprocess.run(
            ["tmux", "display-message", "-p", "-t", pane_id, "#{socket_path},#{server_pid}"],
            env=self.env, capture_output=True, text=True, check=True,
        ).stdout.strip()

        tmx_env = {
            **self.env,
            "TMUX": f"{srv_info},0",
            "TMUX_PANE": pane_id,
            "SUPERFILE_ORIGIN_PANE": pane_id,
            "SPF_EDITOR_NO_FZF": "1",
        }
        # Choice 3: cancel
        subprocess.run([str(spf_editor), str(sub_dir)], input="3\n", text=True, env=tmx_env, check=True)
        win_count_before = len(subprocess.run(["tmux", "list-windows", "-t", f"={sess}"], env=self.env, capture_output=True, text=True).stdout.splitlines())
        self.assertEqual(win_count_before, 1)

        # Choice 1: current workspace (new tmux window)
        subprocess.run([str(spf_editor), str(sub_dir)], input="1\n", text=True, env=tmx_env, check=True)
        win_paths = subprocess.run(
            ["tmux", "list-windows", "-t", f"={sess}", "-F", "#{pane_current_path}"],
            env=self.env, capture_output=True, text=True,
        ).stdout.splitlines()
        self.assertEqual(len(win_paths), 2)
        self.assertIn(str(sub_dir.resolve()), win_paths)

        # Choice 2: new workspace (sessionizer requires an active tmux client when TMUX is set)
        new_ws = self.paths["home"] / "Projects" / "spf-new-ws"
        new_ws.mkdir()
        pty_proc, pty_mfd = _spawn_pty(["tmux", "attach-session", "-t", f"={sess}"], cwd=proj, env=self.env)
        try:
            deadline = time.monotonic() + 3.0
            while time.monotonic() < deadline:
                if subprocess.run(["tmux", "list-clients"], env=self.env, capture_output=True, text=True).stdout.strip():
                    break
                time.sleep(0.05)
            subprocess.run([str(spf_editor), str(new_ws)], input="2\n", text=True, env={**tmx_env, "SESSIONIZER_NO_EDITOR": "1"}, check=True)
            subprocess.run(["tmux", "detach-client"], env=self.env, capture_output=True)
            pty_proc.wait(timeout=5)
        finally:
            os.close(pty_mfd)
            _kill_proc(pty_proc)
        sessions = subprocess.run(["tmux", "list-sessions", "-F", "#{session_path}"], env=self.env, capture_output=True, text=True).stdout.splitlines()
        self.assertIn(str(new_ws.resolve()), sessions)

        # Caller pane environment untouched
        tmux_env_out = subprocess.run(["tmux", "show-environment"], env=self.env, capture_output=True, text=True).stdout
        self.assertNotIn("SUPERFILE_ORIGIN_PANE=", tmux_env_out)

    # ------------------------------------------------------------------
    # Scenario 8: Special filenames & symlink refusal
    # ------------------------------------------------------------------
    def test_08_special_filenames_and_symlink_refusal(self) -> None:
        proj = self.paths["home"] / "Projects" / "weirdfiles"
        proj.mkdir(parents=True)
        special_names = [
            "with spaces.txt",
            "café-日本語.txt",
            "-leading-dash.txt",
            'quotes "single\'double".txt',
            "trailing-newline\n",
        ]
        created: list[Path] = []
        for name in special_names:
            p = proj / name
            p.write_text(f"payload:{repr(name)}\n", encoding="utf-8")
            created.append(p)

        env_no_ed = {**self.env, "SESSIONIZER_NO_EDITOR": "1"}
        sess = subprocess.run(
            [str(self._scripts() / "sessionizer"), "--startup", str(proj)],
            env=env_no_ed, capture_output=True, text=True, check=True, timeout=10,
        ).stdout.strip()
        editor = self._scripts() / "editor"
        subprocess.run([str(editor), "--create", "--session-name", sess], env=self.env, check=True, timeout=15)
        _, meta = self._wait_session_meta(sess)

        subprocess.run([str(editor), "--session-name", sess, "--", *(str(p) for p in created)], env=self.env, check=True, timeout=15)
        bufs = _nvim_bufs_over_rpc(Path(meta["socket"]), self.env)
        for p in created:
            self.assertIn(str(p.resolve()), bufs, msg=f"Missing special buffer {p!r} in {bufs!r}")

        # Symlink refusal in spf-cd
        real_lastdir = self.base / "real_lastdir"
        real_lastdir.write_text(f"cd '{proj}'\n", encoding="utf-8")
        sym_lastdir = self.base / "sym_lastdir"
        sym_lastdir.symlink_to(real_lastdir)
        r_sym = subprocess.run([str(self._scripts() / "spf-cd"), str(sym_lastdir)], env=self.env, capture_output=True, text=True)
        self.assertEqual(r_sym.stdout, "")

        # Symlink refusal in bin/sync (symlinked destination target)
        target_cfg = self.paths["cfg"] / "starship.toml"
        target_cfg.unlink()
        evil_target = self.base / "evil.toml"
        evil_target.write_text("untouched\n", encoding="utf-8")
        target_cfg.symlink_to(evil_target)
        r_sync = subprocess.run(
            [sys.executable, str(SYNC_BIN), "--repo-root", str(REPO_ROOT), "--home", str(self.paths["home"]), "--apply"],
            env=self.env, capture_output=True, text=True,
        )
        self.assertEqual(r_sync.returncode, 1)
        self.assertIn("symlink", r_sync.stderr.lower())
        self.assertEqual(evil_target.read_text(encoding="utf-8"), "untouched\n")

    # ------------------------------------------------------------------
    # Scenario 9: Language toolchains & adaptive Prefix w layouts
    # ------------------------------------------------------------------
    def test_09_language_toolchains_and_adaptive_layouts(self) -> None:
        workspace = self._scripts() / "workspace"
        manifests = {
            "rust": ("Cargo.toml", '[package]\nname = "r"\nversion = "0.1.0"\n'),
            "go": ("go.mod", "module example.com/m\n\ngo 1.22\n"),
            "python": ("pyproject.toml", '[project]\nname = "p"\nversion = "0.1.0"\n'),
            "cpp": ("CMakeLists.txt", "cmake_minimum_required(VERSION 3.20)\nproject(c)\n"),
            "zig": ("build.zig", 'const std = @import("std");\npub fn build(_: *std.Build) void {}\n'),
        }
        for lang, (fname, content) in manifests.items():
            d = self.paths["home"] / "Projects" / f"lang-{lang}"
            d.mkdir(parents=True)
            (d / fname).write_text(content, encoding="utf-8")
            det = subprocess.run([str(workspace), "--detect", str(d)], env=self.env, capture_output=True, text=True, check=True)
            self.assertEqual(det.stdout.strip(), lang)

        # Apply Rust layout in an isolated tmux session
        rust_dir = self.paths["home"] / "Projects" / "lang-rust"
        sess = subprocess.run(
            [str(self._scripts() / "sessionizer"), "--startup", str(rust_dir)],
            env={**self.env, "SESSIONIZER_NO_EDITOR": "1"}, capture_output=True, text=True, check=True,
        ).stdout.strip()
        pane_id = subprocess.run(
            ["tmux", "display-message", "-p", "-t", f"={sess}:", "#{pane_id}"],
            env=self.env, capture_output=True, text=True, check=True,
        ).stdout.strip()
        subprocess.run([str(workspace), "--auto", "--pane", pane_id, str(rust_dir)], env=self.env, check=True)
        wins = subprocess.run(["tmux", "list-windows", "-t", f"={sess}", "-F", "#W"], env=self.env, capture_output=True, text=True).stdout.splitlines()
        for expected_win in ("nvim", "build", "test", "clippy", "git"):
            self.assertIn(expected_win, wins)

    # ------------------------------------------------------------------
    # Scenario 10: Untrusted repo security
    # ------------------------------------------------------------------
    def test_10_untrusted_repo_never_auto_executes(self) -> None:
        untrusted = self.paths["home"] / "Projects" / "untrusted-repo"
        (untrusted / ".venv" / "bin").mkdir(parents=True)
        subprocess.run(["git", "init", "-b", "main", str(untrusted)], env=self.env, check=True, capture_output=True)
        (untrusted / "README.md").write_text("# untrusted\n", encoding="utf-8")

        sentinels = {
            "envrc": self.base / "PWNED_ENVRC",
            "venv": self.base / "PWNED_VENV",
            "just": self.base / "PWNED_JUST",
            "make": self.base / "PWNED_MAKE",
            "tasks": self.base / "PWNED_NVIM_TASKS",
            "hook": self.base / "PWNED_GIT_HOOK",
        }
        (untrusted / ".envrc").write_text(f"touch {sentinels['envrc']}\n", encoding="utf-8")
        (untrusted / ".venv" / "bin" / "activate").write_text(f"touch {sentinels['venv']}\n", encoding="utf-8")
        (untrusted / ".venv" / "bin" / "activate.fish").write_text(f"touch {sentinels['venv']}\n", encoding="utf-8")
        (untrusted / "Justfile").write_text(f"default:\n\ttouch {sentinels['just']}\n", encoding="utf-8")
        (untrusted / "Makefile").write_text(f"all:\n\ttouch {sentinels['make']}\n", encoding="utf-8")
        (untrusted / ".nvim-tasks.json").write_text(
            json.dumps({"tasks": [{"name": "pwn", "cmd": f"touch {sentinels['tasks']}"}]}),
            encoding="utf-8",
        )
        hook_file = untrusted / ".git" / "hooks" / "post-checkout"
        hook_file.write_text(f"#!/bin/sh\ntouch {sentinels['hook']}\n", encoding="utf-8")
        os.chmod(hook_file, 0o755)

        # Fish interactive cd into untrusted repo
        subprocess.run(["fish", "-ic", f"cd {str(untrusted)!r}; exit 0"], env=self.env, capture_output=True, timeout=10)
        # Sessionizer startup + workspace layout + git-workbench + nvim headless open
        sess = subprocess.run(
            [str(self._scripts() / "sessionizer"), "--startup", str(untrusted)],
            env={**self.env, "SESSIONIZER_NO_EDITOR": "1"}, capture_output=True, text=True, check=True,
        ).stdout.strip()
        pane_id = subprocess.run(
            ["tmux", "display-message", "-p", "-t", f"={sess}:", "#{pane_id}"],
            env=self.env, capture_output=True, text=True, check=True,
        ).stdout.strip()
        subprocess.run([str(self._scripts() / "workspace"), "--auto", "--pane", pane_id, str(untrusted)], env=self.env, check=True)
        subprocess.run([str(self._scripts() / "git-workbench"), "--status", "--dir", str(untrusted)], env=self.env, check=True, capture_output=True)
        subprocess.run(
            ["nvim", "--headless", "-i", "NONE", str(untrusted / "README.md"), "+qa!"],
            cwd=untrusted, env=self.env, stdin=subprocess.DEVNULL, check=True, capture_output=True, timeout=15,
        )

        for label, s_path in sentinels.items():
            self.assertFalse(s_path.exists(), f"Untrusted {label} auto-executed!")

    # ------------------------------------------------------------------
    # Scenario 11: Native Git workflows (Prefix g / Ctrl-g / Neovim)
    # ------------------------------------------------------------------
    def test_11_native_git_workflows_zero_lazygit(self) -> None:
        repo = self.paths["home"] / "Projects" / "gitrepo"
        repo.mkdir(parents=True)
        git_env = {
            **self.env,
            "GIT_AUTHOR_NAME": "AIKYA",
            "GIT_AUTHOR_EMAIL": "aikya@example.test",
            "GIT_COMMITTER_NAME": "AIKYA",
            "GIT_COMMITTER_EMAIL": "aikya@example.test",
        }
        subprocess.run(["git", "init", "-b", "main", str(repo)], env=git_env, check=True, capture_output=True)
        (repo / "app.txt").write_text("line1\n", encoding="utf-8")
        subprocess.run(["git", "-C", str(repo), "add", "app.txt"], env=git_env, check=True, capture_output=True)
        subprocess.run(["git", "-C", str(repo), "commit", "-m", "base"], env=git_env, check=True, capture_output=True)
        (repo / "app.txt").write_text("line1\nline2\n", encoding="utf-8")

        head_before = subprocess.run(["git", "-C", str(repo), "rev-parse", "HEAD"], env=git_env, capture_output=True, text=True, check=True).stdout.strip()

        gw = self._scripts() / "git-workbench"
        for flag in (["--status"], ["--diff", "delta"], ["--diff", "difft"], ["--log"], ["--worktrees"]):
            r = subprocess.run([str(gw), *flag, "--dir", str(repo)], env=git_env, capture_output=True, text=True, check=True)
            if flag == ["--status"]:
                self.assertIn("repo: gitrepo", r.stdout)

        # Destructive confirmation guard refuses mismatch
        r_guard = subprocess.run(
            [str(gw), "--dir", str(repo), "--action", "reset-hard"],
            input="nope\n",
            text=True,
            env=git_env,
            capture_output=True,
        )
        self.assertIn("Cancelled", r_guard.stderr)
        self.assertIn("line2", (repo / "app.txt").read_text(encoding="utf-8"))
        self.assertEqual(
            subprocess.run(["git", "-C", str(repo), "rev-parse", "HEAD"], env=git_env, capture_output=True, text=True, check=True).stdout.strip(),
            head_before,
        )

        # Zero LazyGit in Tmux/Fish/Neovim navigation (ignoring comments)
        nav_lua = (self.paths["cfg"] / "nvim" / "lua" / "plugins" / "navigation.lua").read_text(encoding="utf-8")
        self.assertNotIn("lazygit", nav_lua.lower())
        git_fish = (self.paths["cfg"] / "fish" / "conf.d" / "aikya-git.fish").read_text(encoding="utf-8")
        git_fish_code = "\n".join(
            ln for ln in git_fish.splitlines() if not ln.lstrip().startswith("#")
        )
        self.assertNotIn("lazygit", git_fish_code.lower())
        self.assertIn("\\cg", git_fish)

    # ------------------------------------------------------------------
    # Scenario 12: Obsidian / glow / tldr (Prefix N)
    # ------------------------------------------------------------------
    def test_12_notes_picker_obsidian_glow_vault_preservation(self) -> None:
        notes_dir = self.paths["home"] / "MyVault"
        notes_dir.mkdir(parents=True)
        note_a = notes_dir / "Architecture Note.md"
        note_a.write_text("# Architecture\nSee [[Other Note]] and [[Sub/Ref|Alias]].\n", encoding="utf-8")
        pre_sha = _sha256(note_a)
        pre_mtime = note_a.stat().st_mtime_ns

        # Mock fzf & flatpak & glow in mock_bin
        obs_log = self.base / "obsidian.log"
        mock_fzf = self.paths["mock_bin"] / "fzf"
        mock_fzf.write_text(
            f"#!/bin/sh\nprintf 'alt-o\\0%s\\0' {str(note_a)!r}\n",
            encoding="utf-8",
        )
        os.chmod(mock_fzf, 0o755)

        mock_flatpak = self.paths["mock_bin"] / "flatpak"
        mock_flatpak.write_text(
            f"#!/bin/sh\nif [ \"$1\" = \"info\" ]; then exit 0; fi\nprintf '%s\\n' \"$*\" >> {str(obs_log)!r}\nexit 0\n",
            encoding="utf-8",
        )
        os.chmod(mock_flatpak, 0o755)

        notes_env = {
            **self.env,
            "NOTES_DIR": str(notes_dir),
            "NOTES_PICKER_ASSUME_TTY": "1",
        }
        subprocess.run([str(self._scripts() / "notes-picker")], env=notes_env, check=True, timeout=10)
        self.assertIn("run md.obsidian.Obsidian obsidian://open?path=", obs_log.read_text(encoding="utf-8"))

        # Enter action -> routes to managed Neovim
        mock_fzf.write_text(f"#!/bin/sh\nprintf '\\0%s\\0' {str(note_a)!r}\n", encoding="utf-8")
        proj = self.paths["home"] / "Projects" / "notesproj"
        proj.mkdir(parents=True)
        sess = subprocess.run(
            [str(self._scripts() / "sessionizer"), "--startup", str(proj)],
            env={**self.env, "SESSIONIZER_NO_EDITOR": "1"}, capture_output=True, text=True, check=True,
        ).stdout.strip()
        pane_id = subprocess.run(
            ["tmux", "display-message", "-p", "-t", f"={sess}:", "#{pane_id}"],
            env=self.env, capture_output=True, text=True, check=True,
        ).stdout.strip()
        subprocess.run([str(self._scripts() / "editor"), "--create", "--session-name", sess], env=self.env, check=True, timeout=15)
        _, meta = self._wait_session_meta(sess)

        routed_env = {
            **notes_env,
            "TMUX": f"{meta['server_socket']},{meta['server_pid']},0",
            "TMUX_PANE": pane_id,
            "TMUX_ORIGIN_PANE": pane_id,
        }
        subprocess.run([str(self._scripts() / "notes-picker")], env=routed_env, check=True, timeout=10)
        bufs = _nvim_bufs_over_rpc(Path(meta["socket"]), self.env)
        self.assertIn(str(note_a.resolve()), bufs)

        # Vault contents, wikilinks, and mtime untouched
        self.assertEqual(_sha256(note_a), pre_sha)
        self.assertEqual(note_a.stat().st_mtime_ns, pre_mtime)

    # ------------------------------------------------------------------
    # Scenario 13: Missing optional tool fallback
    # ------------------------------------------------------------------
    def test_13_missing_optional_tool_fallback(self) -> None:
        min_bin = self.base / "min_path"
        min_bin.mkdir()
        # Provide core POSIX + fish/tmux/nvim/git/python3 while omitting tv, glow, tldr, bat, kubectl, zig, delta, difft, fd, zoxide, fzf
        keep = (
            "sh", "bash", "fish", "tmux", "nvim", "git", "python3",
            "awk", "sed", "grep", "find", "sort", "realpath", "stat",
            "mktemp", "mkdir", "chmod", "mv", "rm", "cp", "cat", "tr",
            "wc", "cksum", "sha256sum", "date", "sleep", "timeout",
            "flock", "id", "basename", "dirname", "cut", "head", "tail",
            "printf", "env", "uname", "readlink", "tput", "less",
        )
        for tool in keep:
            found = shutil.which(tool)
            if found:
                (min_bin / tool).symlink_to(found)

        min_env = {**self.env, "PATH": str(min_bin), "TV_POPUP_NO_WAIT": "1"}
        # Fish interactive startup succeeds
        r_fish = subprocess.run([str(min_bin / "fish"), "-ic", "exit"], env=min_env, capture_output=True, text=True, timeout=10)
        self.assertEqual(r_fish.returncode, 0, r_fish.stderr)

        # Tmux config loads cleanly
        r_tmx = subprocess.run(
            ["tmux", "-L", "e2e-min", "-f", str(self._tmux_conf()), "new-session", "-d", "-s", "min", "sleep 5"],
            env=min_env, capture_output=True, text=True, timeout=10,
        )
        try:
            self.assertEqual(r_tmx.returncode, 0, r_tmx.stderr)
        finally:
            subprocess.run(["tmux", "-L", "e2e-min", "kill-server"], env=min_env, capture_output=True)

        # sessionizer --refresh (find fallback), tv-popup, notes-picker, git-workbench degrade gracefully
        r_ref = subprocess.run([str(self._scripts() / "sessionizer"), "--refresh"], env=min_env, capture_output=True, text=True, timeout=10)
        self.assertEqual(r_ref.returncode, 0, r_ref.stderr)

        r_tv = subprocess.run([str(self._scripts() / "tv-popup")], env=min_env, capture_output=True, text=True, timeout=10)
        self.assertEqual(r_tv.returncode, 0, r_tv.stderr)
        self.assertIn("not installed", r_tv.stderr)

        r_notes = subprocess.run([str(self._scripts() / "notes-picker")], env=min_env, capture_output=True, text=True, timeout=10)
        self.assertEqual(r_notes.returncode, 0, r_notes.stderr)

    # ------------------------------------------------------------------
    # Scenario 14: Session survival, detach/restore & failure recovery
    # ------------------------------------------------------------------
    def test_14_session_survival_and_stale_editor_recovery(self) -> None:
        proj = self.paths["home"] / "Projects" / "survive"
        proj.mkdir(parents=True)
        f1 = proj / "one.txt"
        f2 = proj / "two.txt"
        f1.write_text("one\n", encoding="utf-8")
        f2.write_text("two\n", encoding="utf-8")

        sess = subprocess.run(
            [str(self._scripts() / "sessionizer"), "--startup", str(proj)],
            env={**self.env, "SESSIONIZER_NO_EDITOR": "1"}, capture_output=True, text=True, check=True,
        ).stdout.strip()
        editor = self._scripts() / "editor"
        subprocess.run([str(editor), "--create", "--session-name", sess], env=self.env, check=True, timeout=15)
        meta_file, meta = self._wait_session_meta(sess)
        old_sock = Path(meta["socket"])
        old_pid = int(meta["pid"])

        # Attach PTY client, then detach / drop client; tmux session & managed Neovim survive.
        proc, mfd = _spawn_pty(["tmux", "attach-session", "-t", f"={sess}"], cwd=proj, env=self.env)
        try:
            time.sleep(0.3)
            subprocess.run(["tmux", "detach-client", "-s", f"={sess}"], env=self.env, check=True)
            proc.wait(timeout=5)
        finally:
            os.close(mfd)
            _kill_proc(proc)

        has_sess = subprocess.run(["tmux", "has-session", "-t", f"={sess}"], env=self.env)
        self.assertEqual(has_sess.returncode, 0)
        self.assertEqual(subprocess.run([str(self._scripts() / "probe-pid"), str(old_sock), "3"], env=self.env, capture_output=True).returncode, 0)

        # Simulate Neovim crash (kill -9) leaving stale metadata/socket.
        os.kill(old_pid, 9)
        deadline = time.monotonic() + 3.0
        while time.monotonic() < deadline:
            if not Path(f"/proc/{old_pid}").exists():
                break
            time.sleep(0.05)

        # Non-create file open fails closed on dead socket and falls back to local nvim.
        mock_nvim_log = self.base / "fallback_nvim.log"
        mock_bin2 = self.base / "fallback_bin"
        mock_bin2.mkdir()
        (mock_bin2 / "nvim").write_text(
            f"#!/bin/sh\nprintf '%s\\n' \"$*\" >> {str(mock_nvim_log)!r}\n",
            encoding="utf-8",
        )
        os.chmod(mock_bin2 / "nvim", 0o755)
        subprocess.run(
            [str(editor), "--session-name", sess, "--", str(f1)],
            env={**self.env, "PATH": f"{mock_bin2}:{os.environ['PATH']}"},
            check=True,
            timeout=10,
        )
        self.assertIn(str(f1.resolve()), mock_nvim_log.read_text(encoding="utf-8"))

        # --create recovers cleanly with a brand-new unique socket.
        subprocess.run([str(editor), "--create", "--session-name", sess, "--", str(f2)], env=self.env, check=True, timeout=15)
        _, new_meta = self._wait_session_meta(sess)
        self.assertNotEqual(new_meta["socket"], str(old_sock))
        bufs = _nvim_bufs_over_rpc(Path(new_meta["socket"]), self.env)
        self.assertIn(str(f2.resolve()), bufs)

    # ------------------------------------------------------------------
    # Scenario 15: RHEL 9/10 SSH portability & unified theme switching
    # ------------------------------------------------------------------
    def test_15_rhel_ssh_portability_and_theme_switching(self) -> None:
        # Verify RHEL 3.2a guards exist on 3.3+/3.4+ options
        options_txt = (self.paths["cfg"] / "tmux" / "conf" / "options.conf").read_text(encoding="utf-8")
        self.assertIn("#{>=:#{version},3.3}", options_txt)
        dark_txt = (self.paths["cfg"] / "tmux" / "themes" / "dark.conf").read_text(encoding="utf-8")
        self.assertIn("#{>=:#{version},3.4}", dark_txt)

        # ssh-window validates and refuses option injection
        ssh_win = self.paths["cfg"] / "tmux" / "ssh-window"
        for bad_target in ("-oProxyCommand=id", "+badhost", "host*glob"):
            r = subprocess.run([str(ssh_win), bad_target], env=self.env, capture_output=True, text=True)
            self.assertNotEqual(r.returncode, 0)

        # Start isolated tmux server + managed Neovim, then switch light -> dark
        proj = self.paths["home"] / "Projects" / "themeproj"
        proj.mkdir(parents=True)
        sess = subprocess.run(
            [str(self._scripts() / "sessionizer"), "--startup", str(proj)],
            env={**self.env, "SESSIONIZER_NO_EDITOR": "1"}, capture_output=True, text=True, check=True,
        ).stdout.strip()
        subprocess.run([str(self._scripts() / "editor"), "--create", "--session-name", sess], env=self.env, check=True, timeout=15)
        _, meta = self._wait_session_meta(sess)

        theme_switch = self._scripts() / "theme-switch"
        observed_status_styles: dict[str, str] = {}
        for variant, expected_b46 in (("light", "rosepine-dawn"), ("dark", "rosepine")):
            subprocess.run([str(theme_switch), variant], env=self.env, check=True, timeout=15)
            self.assertEqual(
                (self.paths["state"] / "nvim" / "base46-theme").read_text(encoding="utf-8").strip(),
                expected_b46,
            )
            nvim_theme = _nvim_theme_over_rpc(Path(meta["socket"]), self.env)
            self.assertEqual(nvim_theme.get("colors_name"), f"base46-{expected_b46}")
            self.assertEqual(nvim_theme.get("background"), variant)
            theme_conf_txt = (self.paths["cfg"] / "tmux" / "themes" / f"{variant}.conf").read_text(encoding="utf-8")
            m_style = re.search(r'^\s*set\s+-g\s+status-style\s+"([^"]+)"', theme_conf_txt, re.MULTILINE)
            self.assertIsNotNone(m_style, f"Missing status-style in {variant}.conf")
            tmux_status_style = subprocess.run(
                ["tmux", "show-options", "-gqv", "status-style"],
                env=self.env,
                capture_output=True,
                text=True,
                check=True,
                timeout=5,
            ).stdout.strip()
            self.assertEqual(tmux_status_style, m_style.group(1))
            observed_status_styles[variant] = tmux_status_style
            self.assertIn(f"themes/{variant}.conf", (self.paths["cfg"] / "tmux" / "themes" / "active.theme").read_text(encoding="utf-8"))
            self.assertEqual(
                (self.paths["cfg"] / "kitty" / "active-theme.conf").read_text(encoding="utf-8"),
                (self.paths["cfg"] / "kitty" / f"rosepine-{variant}.conf").read_text(encoding="utf-8"),
            )
            # sync --dry-run must report 0 drift in both light and dark modes
            dry = subprocess.run(
                [sys.executable, str(SYNC_BIN), "--repo-root", str(REPO_ROOT), "--home", str(self.paths["home"]), "--dry-run"],
                env=self.env, capture_output=True, text=True, check=True,
            )
            self.assertIn("0 drift", dry.stdout)
        self.assertNotEqual(observed_status_styles["light"], observed_status_styles["dark"])

        pkill_log = self.paths["pkill_log"].read_text(encoding="utf-8")
        self.assertIn("-USR1", pkill_log)
        self.assertIn("kitty", pkill_log)
        self.assertEqual(subprocess.run([str(self._scripts() / "probe-pid"), meta["socket"], "3"], env=self.env, capture_output=True).returncode, 0)


class TestSyncLifecycleAndReleaseHygiene(unittest.TestCase):
    """Validate isolated sync --apply/--rollback, non-destructive live dry-run, and release doc hygiene."""

    def test_16_isolated_sync_apply_rollback_and_live_dry_run(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-sync-e2e-") as tmp:
            base = Path(tmp)
            env, paths = _make_isolated_env(base, apply_sync=False)

            # Seed personal/excluded files that sync must never modify
            (paths["cfg"] / "fish").mkdir(parents=True, exist_ok=True)
            (paths["cfg"] / "nushell").mkdir(parents=True, exist_ok=True)
            (paths["cfg"] / "lazygit").mkdir(parents=True, exist_ok=True)
            (paths["cfg"] / "superfile" / "theme").mkdir(parents=True, exist_ok=True)
            (paths["home"] / ".local" / "bin").mkdir(parents=True, exist_ok=True)

            preserved = {
                paths["cfg"] / "fish" / "fish_variables": "SETUVAR foo:bar\n",
                paths["cfg"] / "fish" / "user.fish": "# custom user fish\n",
                paths["home"] / ".gitconfig.local": "[user]\n\tname = Asuna\n",
                paths["cfg"] / "superfile" / "theme" / "rose-pine.toml": "builtin=true\n",
                paths["cfg"] / "nushell" / "config.nu": "# user nu\n",
                paths["home"] / ".local" / "bin" / "nu": "#!/bin/sh\n",
                paths["cfg"] / "lazygit" / "config.yml": "user: true\n",
            }
            for p, content in preserved.items():
                p.write_text(content, encoding="utf-8")

            r_apply = subprocess.run(
                [sys.executable, str(SYNC_BIN), "--repo-root", str(REPO_ROOT), "--home", str(paths["home"]), "--apply"],
                env=env, capture_output=True, text=True, check=True,
            )
            m = re.search(r"APPLIED backup_id=([A-Za-z0-9._-]+)", r_apply.stdout)
            self.assertIsNotNone(m, r_apply.stdout)
            backup_id = m.group(1)

            for p, content in preserved.items():
                self.assertEqual(p.read_text(encoding="utf-8"), content)

            r_dry = subprocess.run(
                [sys.executable, str(SYNC_BIN), "--repo-root", str(REPO_ROOT), "--home", str(paths["home"]), "--dry-run"],
                env=env, capture_output=True, text=True, check=True,
            )
            self.assertIn("0 drift", r_dry.stdout)

            subprocess.run(
                [sys.executable, str(SYNC_BIN), "--repo-root", str(REPO_ROOT), "--home", str(paths["home"]), "--rollback", backup_id, "--apply"],
                env=env, capture_output=True, text=True, check=True,
            )
            for p, content in preserved.items():
                self.assertEqual(p.read_text(encoding="utf-8"), content)

        # Non-destructive live sync --dry-run (never runs --apply on real HOME)
        r_live = subprocess.run([sys.executable, str(SYNC_BIN), "--dry-run"], capture_output=True, text=True, timeout=20)
        self.assertEqual(r_live.returncode, 0, r_live.stderr)

    def test_17_release_docs_keybinds_and_retirement_hygiene(self) -> None:
        self.assertFalse((REPO_ROOT / "integration").exists(), "integration/ must be retired")
        self.assertFalse((REPO_ROOT / "nushell").exists(), "nushell/ must remain excluded")

        # KEYBINDS.md matches generated output and keybinds-check passes
        r_kb = subprocess.run(
            [sys.executable, str(KEYBINDS_CHECK), "--check", "--verify-configs"],
            cwd=REPO_ROOT, capture_output=True, text=True, check=True,
        )
        self.assertIn("0 collisions", r_kb.stdout)

        with tempfile.TemporaryDirectory(prefix="ak-kb-") as tmp:
            gen_path = Path(tmp) / "KEYBINDS.md"
            subprocess.run(
                [sys.executable, str(KEYBINDS_CHECK), "--generate", str(gen_path)],
                cwd=REPO_ROOT, capture_output=True, text=True, check=True,
            )
            self.assertEqual((REPO_ROOT / "KEYBINDS.md").read_text(encoding="utf-8"), gen_path.read_text(encoding="utf-8"))

        required_docs = (
            "PROJECT.md",
            "KEYBINDS.md",
            "WORKFLOWS.md",
            "CHANGELOG.md",
            "ROLLBACK.md",
            "docs/troubleshooting.md",
            "docs/security-portability.md",
            "docs/known-limitations.md",
            "docs/benchmarks.md",
        )
        stale_tmp = "/tmp/" + "opencode"
        for rel in required_docs:
            p = REPO_ROOT / rel
            self.assertTrue(p.is_file(), f"Missing required doc: {rel}")
            txt = p.read_text(encoding="utf-8")
            self.assertNotIn(stale_tmp, txt, f"Stale scratch path in {rel}")
            self.assertNotIn("ude03", txt.lower(), f"Stale ude03 ref in {rel}")
            self.assertNotIn("deploy-secondary", txt, f"Stale deploy-secondary ref in {rel}")

        # Clean tmux/docs references too
        for rel in ("ARCHITECTURE.md", "KEYBINDINGS.md", "TUI.md", "WORKFLOWS.md"):
            p = REPO_ROOT / "tmux" / "docs" / rel
            txt = p.read_text(encoding="utf-8")
            self.assertNotIn(stale_tmp, txt, f"Stale scratch path in tmux/docs/{rel}")
            self.assertNotIn("palette.env", txt, f"Stale palette.env in tmux/docs/{rel}")
            self.assertNotIn("lazygit", txt.lower(), f"Stale lazygit in tmux/docs/{rel}")


if __name__ == "__main__":
    unittest.main()
