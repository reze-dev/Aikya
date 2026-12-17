#!/usr/bin/env python3
"""Black-box acceptance tests for AIKYA Milestone 05:
- Television (tv) config, 7+ cable channels, Tmux Prefix T & @vim_navigator_pattern, tv-popup routing & fallback
- Managed Neovim routing, compact sun_path <= 100 sockets, multi-project & multi-worktree isolation,
  verbatim special filenames (spaces, Unicode, leading dash, quotes, symlinks, create-on-open),
  local fallback without hijacking unrelated nvim, and 6-point metadata/probe-pid rejection
- Superfile spf-cd validation, spf-route child-only EDITOR scoping, spf-editor directory actions
- Neovim headless startup non-regression

All tests run strictly isolated under short ak- temp dirs, private TMUX_TMPDIR,
and env -u TMUX -u TMUX_PANE; every tmux server and headless nvim process is
cleaned up via addCleanup.
"""

from __future__ import annotations

import fcntl
import json
import os
import pty
import select
import shutil
import stat
import subprocess
import tempfile
import termios
import time
import unittest
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parent.parent
TMUX_DIR = REPO_ROOT / "tmux"
TMUX_CONF = TMUX_DIR / "tmux.conf"
SCRIPTS = TMUX_DIR / "scripts"
TV_CFG = REPO_ROOT / "television" / "config.toml"
TV_CABLE = REPO_ROOT / "television" / "cable"

EDITOR = SCRIPTS / "editor"
PROBE_PID = SCRIPTS / "probe-pid"
SESSIONIZER = SCRIPTS / "sessionizer"
SPF_CD = SCRIPTS / "spf-cd"
SPF_ROUTE = SCRIPTS / "spf-route"
SPF_EDITOR = SCRIPTS / "spf-editor"
TV_POPUP = SCRIPTS / "tv-popup"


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
    env.pop("TMUX", None)
    env.pop("TMUX_PANE", None)
    env.pop("TMUX_ORIGIN_PANE", None)
    env.pop("SUPERFILE_ORIGIN_PANE", None)
    env.pop("PALETTE_PANE", None)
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


def _kill_tmux(tmx_dir: Path, env: dict[str, str]) -> None:
    c_env = env.copy()
    c_env.pop("TMUX", None)
    c_env.pop("TMUX_PANE", None)
    assert c_env.get("TMUX_TMPDIR") == str(tmx_dir)
    assert tmx_dir.is_dir()
    sock_dir = tmx_dir / f"tmux-{os.getuid()}"
    if sock_dir.exists():
        subprocess.run(["tmux", "kill-server"], env=c_env, capture_output=True, timeout=5)
        deadline = time.monotonic() + 2.0
        while time.monotonic() < deadline:
            r = subprocess.run(["tmux", "list-sessions"], env=c_env, capture_output=True, timeout=2)
            if r.returncode != 0 and not (sock_dir / "default").exists():
                break
            time.sleep(0.02)
        time.sleep(0.08)


def _kill_proc(proc: subprocess.Popen[bytes] | subprocess.Popen[str]) -> None:
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=3)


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


def _tmux_client_env(session: str, env: dict[str, str]) -> tuple[dict[str, str], str]:
    info = subprocess.run(
        [
            "tmux",
            "display-message",
            "-p",
            "-t",
            f"={session}:",
            "#{socket_path}|#{pid}|#{pane_id}",
        ],
        env=env,
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip()
    sock_path, pid, pane_id = info.split("|")
    c_env = env.copy()
    c_env["TMUX"] = f"{sock_path},{pid},0"
    c_env["TMUX_PANE"] = pane_id
    return c_env, pane_id


def _spawn_pty_cmd(cmd: list[str], *, cwd: Path, env: dict[str, str]) -> tuple[subprocess.Popen[bytes], int]:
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


def _drain_pty(master_fd: int, duration: float = 0.15) -> bytes:
    out = bytearray()
    deadline = time.monotonic() + duration
    while time.monotonic() < deadline:
        r, _, _ = select.select([master_fd], [], [], 0.03)
        if not r:
            continue
        try:
            chunk = os.read(master_fd, 4096)
            if not chunk:
                break
            out.extend(chunk)
        except OSError:
            break
    return bytes(out)


class TestTelevisionAndPopup(unittest.TestCase):
    def test_01a_tv_channels_and_tmux_bindings(self) -> None:
        if not shutil.which("tv"):
            self.skipTest("tv binary not installed")

        r = subprocess.run(
            [
                "tv",
                "--config-file",
                str(TV_CFG),
                "--cable-dir",
                str(TV_CABLE),
                "list-channels",
            ],
            capture_output=True,
            text=True,
            check=True,
            timeout=10,
        )
        channels = {ln.strip() for ln in r.stdout.splitlines() if ln.strip()}
        expected = {"files", "dirs", "zoxide", "projects", "tmux-sessions", "tmux-windows", "code"}
        self.assertTrue(expected.issubset(channels), msg=f"Missing channels: {expected - channels}")

        keymaps_txt = (TMUX_DIR / "conf" / "keymaps.conf").read_text(encoding="utf-8")
        plugins_txt = (TMUX_DIR / "conf" / "plugins.conf").read_text(encoding="utf-8")
        self.assertRegex(keymaps_txt, r'bind\s+-N\s+"[^"]+"\s+T\s+display-popup\b.*tv-popup')
        self.assertRegex(keymaps_txt, r'bind\s+-N\s+"[^"]+"\s+e\s+display-popup\b.*spf-route')
        self.assertRegex(keymaps_txt, r'bind\s+-N\s+"[^"]+"\s+E\s+run-shell\b.*editor --create')
        self.assertRegex(keymaps_txt, r'bind\s+-N\s+"[^"]+"\s+\.\s+display-popup\b.*palette')
        self.assertIn("@vim_navigator_pattern", plugins_txt)
        nav_line = next(ln for ln in plugins_txt.splitlines() if "@vim_navigator_pattern" in ln)
        self.assertIn("tv", nav_line)

    def test_01b_tv_popup_routes_files_switches_sessions_and_degrades_when_missing(self) -> None:
        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-tvp-", ignore_cleanup_errors=True))
        base = Path(td)
        env = _isolated_env(base)
        self.addCleanup(_kill_tmux, base / "tmx", env)

        proj_a = base / "projA"
        proj_b = base / "projB"
        proj_a.mkdir()
        proj_b.mkdir()
        target_file = proj_a / "picked file.txt"
        target_file.write_text("hello tv\n", encoding="utf-8")

        subprocess.run(
            ["tmux", "-f", str(TMUX_CONF), "new-session", "-d", "-s", "sessA", "-c", str(proj_a), "sleep 30"],
            env=env,
            check=True,
            capture_output=True,
        )
        subprocess.run(
            ["tmux", "new-session", "-d", "-s", "sessB", "-c", str(proj_b), "sleep 30"],
            env=env,
            check=True,
            capture_output=True,
        )

        # Create managed Neovim in sessA
        subprocess.run(
            [str(EDITOR), "--create", "--session-name", "sessA", "--cwd", str(proj_a)],
            env=env,
            check=True,
            capture_output=True,
        )
        meta_a = subprocess.run(
            [str(EDITOR), "--print-metadata", "--session-name", "sessA"],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        sock_a = Path(dict(ln.split("=", 1) for ln in meta_a.splitlines() if "=" in ln)["socket"])

        c_env, pane_a = _tmux_client_env("sessA", env)
        c_env["TMUX_ORIGIN_PANE"] = pane_a

        # Stub tv returning the selected file path
        stub_dir = base / "stubbin"
        stub_dir.mkdir()
        tv_stub = stub_dir / "tv"
        tv_stub.write_text(
            f'#!/usr/bin/env bash\nprintf "%s\\n" "{target_file}"\n',
            encoding="utf-8",
        )
        os.chmod(tv_stub, 0o755)

        tv_env = c_env.copy()
        tv_env["PATH"] = f"{stub_dir}:{c_env['PATH']}"
        tv_env["TV_ASSUME_TTY"] = "1"
        r_file = subprocess.run([str(TV_POPUP), "files"], env=tv_env, capture_output=True, text=True, timeout=10)
        self.assertEqual(r_file.returncode, 0, msg=r_file.stderr)
        bufs = _nvim_list_bufs_over_rpc(sock_a, env)
        self.assertIn(str(target_file.resolve()), bufs)

        # Stub tv returning tmux session name with an attached PTY client -> switches client to sessB
        proc, mfd = _spawn_pty_cmd(["tmux", "attach", "-t", "=sessA"], cwd=proj_a, env=env)
        try:
            deadline = time.monotonic() + 4.0
            attached = False
            while time.monotonic() < deadline:
                _drain_pty(mfd, 0.08)
                lc = subprocess.run(
                    ["tmux", "list-clients", "-F", "#{session_name}"],
                    env=env,
                    capture_output=True,
                    text=True,
                )
                if "sessA" in lc.stdout.splitlines():
                    attached = True
                    break
            self.assertTrue(attached)

            tv_stub.write_text('#!/usr/bin/env bash\nprintf "sessB\\n"\n', encoding="utf-8")
            r_sess = subprocess.run(
                [str(TV_POPUP), "tmux-sessions"],
                env=tv_env,
                capture_output=True,
                text=True,
                timeout=10,
            )
            self.assertEqual(r_sess.returncode, 0, msg=r_sess.stderr)
            lc2 = subprocess.run(
                ["tmux", "list-clients", "-F", "#{session_name}"],
                env=env,
                capture_output=True,
                text=True,
                check=True,
            )
            self.assertIn("sessB", lc2.stdout.splitlines())
        finally:
            os.close(mfd)
            _kill_proc(proc)

        # Missing tv on restricted PATH degrades gracefully with exit 0
        min_bin = base / "minbin"
        min_bin.mkdir()
        for tool in ("sh", "bash", "tmux", "cat", "chmod", "mkdir", "rm", "mktemp", "dirname", "id", "tr", "awk", "sha256sum", "realpath"):
            src = shutil.which(tool)
            if src:
                (min_bin / tool).symlink_to(src)
        miss_env = c_env.copy()
        miss_env["PATH"] = str(min_bin)
        miss_env["TV_POPUP_NO_WAIT"] = "1"
        r_miss = subprocess.run([str(TV_POPUP)], env=miss_env, capture_output=True, text=True, timeout=10)
        self.assertEqual(r_miss.returncode, 0, msg=r_miss.stderr)
        self.assertIn("not installed", r_miss.stderr.lower())


class TestManagedEditorAndRouting(unittest.TestCase):
    def test_02a_long_xdg_runtime_dir_fallback_and_compact_sun_path(self) -> None:
        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-longrt-", ignore_cleanup_errors=True))
        base = Path(td)
        env = _isolated_env(base)
        self.addCleanup(_kill_tmux, base / "tmx", env)

        # Create a >70-char XDG_RUNTIME_DIR
        long_rt = base / ("r" * 72)
        long_rt.mkdir(mode=0o700)
        env["XDG_RUNTIME_DIR"] = str(long_rt)

        proj = base / "proj"
        proj.mkdir()
        subprocess.run(
            ["tmux", "-f", str(TMUX_CONF), "new-session", "-d", "-s", "longrt", "-c", str(proj), "sleep 30"],
            env=env,
            check=True,
            capture_output=True,
        )
        r = subprocess.run(
            [str(EDITOR), "--create", "--print-metadata", "--session-name", "longrt", "--cwd", str(proj)],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        )
        meta = dict(ln.split("=", 1) for ln in r.stdout.splitlines() if "=" in ln)
        sock = meta["socket"]
        self.assertLessEqual(len(sock.encode("utf-8")), 100, msg=f"Socket exceeds sun_path 100B: {sock}")
        self.assertNotIn(str(long_rt), sock, "Must fall back off >55B XDG_RUNTIME_DIR")
        self.assertIn("/nvim-managed-", sock)
        self.assertTrue(Path(sock).is_socket())

    def test_02b_worktree_isolation_and_verbatim_special_filenames(self) -> None:
        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-iso-", ignore_cleanup_errors=True))
        base = Path(td)
        env = _isolated_env(base)
        self.addCleanup(_kill_tmux, base / "tmx", env)

        repo = base / "repo"
        wt_b = base / "repo-wt"
        git_env = env.copy()
        git_env["GIT_AUTHOR_NAME"] = "Test"
        git_env["GIT_AUTHOR_EMAIL"] = "t@e.com"
        git_env["GIT_COMMITTER_NAME"] = "Test"
        git_env["GIT_COMMITTER_EMAIL"] = "t@e.com"
        subprocess.run(["git", "init", "-b", "main", str(repo)], env=git_env, check=True, capture_output=True)
        (repo / "init.txt").write_text("init\n", encoding="utf-8")
        subprocess.run(["git", "-C", str(repo), "add", "init.txt"], env=git_env, check=True, capture_output=True)
        subprocess.run(["git", "-C", str(repo), "commit", "-m", "init"], env=git_env, check=True, capture_output=True)
        subprocess.run(
            ["git", "-C", str(repo), "worktree", "add", "-b", "feat", str(wt_b)],
            env=git_env,
            check=True,
            capture_output=True,
        )

        # Special filenames inside repo A
        f_space = repo / "hello world.txt"
        f_uni = repo / "日本語-café.txt"
        f_dash = repo / "-dashfile.txt"
        f_quote = repo / """a'b"c.txt"""
        f_real = repo / "real_target.txt"
        f_link = repo / "symlink_to_real.txt"
        f_missing = repo / "created-on-open.txt"
        for p in (f_space, f_uni, f_dash, f_quote, f_real):
            p.write_text(f"content:{p.name}\n", encoding="utf-8")
        f_link.symlink_to(f_real)

        subprocess.run(
            ["tmux", "-f", str(TMUX_CONF), "new-session", "-d", "-s", "wtA", "-c", str(repo), "sleep 40"],
            env=env,
            check=True,
            capture_output=True,
        )
        subprocess.run(
            ["tmux", "new-session", "-d", "-s", "wtB", "-c", str(wt_b), "sleep 40"],
            env=env,
            check=True,
            capture_output=True,
        )

        m_a = subprocess.run(
            [str(EDITOR), "--create", "--print-metadata", "--session-name", "wtA", "--cwd", str(repo)],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        m_b = subprocess.run(
            [str(EDITOR), "--create", "--print-metadata", "--session-name", "wtB", "--cwd", str(wt_b)],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        sock_a = Path(dict(ln.split("=", 1) for ln in m_a.splitlines() if "=" in ln)["socket"])
        sock_b = Path(dict(ln.split("=", 1) for ln in m_b.splitlines() if "=" in ln)["socket"])
        self.assertNotEqual(sock_a, sock_b)

        c_env_a, pane_a = _tmux_client_env("wtA", env)
        targets = [f_space, f_uni, f_dash, f_quote, f_link, f_missing]
        r_open = subprocess.run(
            [str(EDITOR), "--focus", "--pane", pane_a, "--", *[str(p) for p in targets]],
            env=c_env_a,
            capture_output=True,
            text=True,
            timeout=15,
        )
        self.assertEqual(r_open.returncode, 0, msg=r_open.stderr)

        bufs_a = _nvim_list_bufs_over_rpc(sock_a, env)
        bufs_b = _nvim_list_bufs_over_rpc(sock_b, env)

        expected_a = [
            str(f_space),
            str(f_uni),
            str(f_dash),
            str(f_quote),
            str(f_real),  # symlink canonicalized by realpath -mz
            str(f_missing),
        ]
        for want in expected_a:
            self.assertIn(want, bufs_a, msg=f"Missing {want!r} in wtA buffers: {bufs_a}")
            self.assertNotIn(want, bufs_b, msg=f"Cross-worktree leak of {want!r} into wtB: {bufs_b}")

    def test_02c_local_fallback_no_hijack_and_stale_metadata_rejected(self) -> None:
        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-fb-", ignore_cleanup_errors=True))
        base = Path(td)
        env = _isolated_env(base)
        self.addCleanup(_kill_tmux, base / "tmx", env)

        proj = base / "proj"
        proj.mkdir()
        sample = proj / "-leading-dash.txt"
        sample.write_text("local\n", encoding="utf-8")

        # Start an unrelated nvim listener that MUST NOT be hijacked
        unrelated_sock = base / "tmp" / "unrelated-nvim.sock"
        unrelated_proc = subprocess.Popen(
            ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "--listen", str(unrelated_sock)],
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        self.addCleanup(_kill_proc, unrelated_proc)
        for _ in range(40):
            if unrelated_sock.exists():
                break
            time.sleep(0.05)

        subprocess.run(
            ["tmux", "-f", str(TMUX_CONF), "new-session", "-d", "-s", "noed", "-c", str(proj), "sleep 30"],
            env=env,
            check=True,
            capture_output=True,
        )
        c_env, pane = _tmux_client_env("noed", env)

        # Without --create and no managed editor, editor & spf-editor fall back to local `nvim -- "$@"`.
        stub_dir = base / "stubbin"
        stub_dir.mkdir()
        argv_log = base / "local_nvim.argv"
        nvim_stub = stub_dir / "nvim"
        nvim_stub.write_text(
            f'#!/usr/bin/env bash\nprintf "%s\\n" "$@" > "{argv_log}"\n',
            encoding="utf-8",
        )
        os.chmod(nvim_stub, 0o755)
        fb_env = c_env.copy()
        fb_env["PATH"] = f"{stub_dir}:{c_env['PATH']}"

        r_ed = subprocess.run(
            [str(EDITOR), "--pane", pane, "--", str(sample)],
            env=fb_env,
            capture_output=True,
            text=True,
        )
        self.assertEqual(r_ed.returncode, 0, msg=r_ed.stderr)
        self.assertEqual(argv_log.read_text(encoding="utf-8").splitlines(), ["--", str(sample)])

        argv_log.unlink()
        fb_env["SUPERFILE_ORIGIN_PANE"] = pane
        r_spf = subprocess.run(
            [str(SPF_EDITOR), str(sample)],
            env=fb_env,
            capture_output=True,
            text=True,
        )
        self.assertEqual(r_spf.returncode, 0, msg=r_spf.stderr)
        self.assertEqual(argv_log.read_text(encoding="utf-8").splitlines(), ["--", str(sample)])
        self.assertEqual(_nvim_list_bufs_over_rpc(unrelated_sock, env), [])

        # Now test stale/tampered metadata rejection: create managed editor, tamper pid in meta -> dry-run must NOT reuse
        subprocess.run(
            [str(EDITOR), "--create", "--session-name", "noed", "--cwd", str(proj)],
            env=env,
            check=True,
            capture_output=True,
        )
        ed_dirs = list((base / "tmp" / "ak" / "ed").iterdir())
        self.assertEqual(len(ed_dirs), 1)
        meta_file = ed_dirs[0] / "meta"
        orig_meta = meta_file.read_text(encoding="utf-8")
        tampered = "\n".join(
            "pid=999999" if ln.startswith("pid=") else ln for ln in orig_meta.splitlines()
        ) + "\n"
        meta_file.write_text(tampered, encoding="utf-8")

        r_stale = subprocess.run(
            [str(EDITOR), "--dry-run", "--session-name", "noed", "--", str(sample)],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        )
        self.assertIn("action=local", r_stale.stdout)

        # probe-pid fails non-zero on missing socket
        r_probe = subprocess.run(
            [str(PROBE_PID), str(base / "tmp" / "missing.sock"), "1"],
            env=env,
            capture_output=True,
            text=True,
        )
        self.assertNotEqual(r_probe.returncode, 0)


class TestSuperfileRouting(unittest.TestCase):
    def test_03a_spf_cd_valid_and_injection_rejection(self) -> None:
        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-spfcd-"))
        base = Path(td)
        pwned = base / "PWNED"

        d_special = base / "dir with spaces 'quotes' 日本語"
        d_special.mkdir()

        # Valid cd snippet
        f_ok = base / "lastdir_ok"
        quoted = "'" + str(d_special).replace("'", "'\\''") + "'"
        f_ok.write_text(f"cd {quoted}\n", encoding="utf-8")
        r_ok = subprocess.run([str(SPF_CD), str(f_ok)], capture_output=True, text=True)
        self.assertEqual(r_ok.returncode, 0, msg=r_ok.stderr)
        self.assertEqual(r_ok.stdout, str(d_special))

        # Symlinked lastdir file -> ignored (empty stdout, rc 0)
        f_sym = base / "lastdir_sym"
        f_sym.symlink_to(f_ok)
        r_sym = subprocess.run([str(SPF_CD), str(f_sym)], capture_output=True, text=True)
        self.assertEqual(r_sym.returncode, 0)
        self.assertEqual(r_sym.stdout, "")

        # Oversized (>8192B) -> ignored (empty stdout, rc 0)
        f_big = base / "lastdir_big"
        f_big.write_text("cd '/tmp' #" + ("x" * 9000), encoding="utf-8")
        r_big = subprocess.run([str(SPF_CD), str(f_big)], capture_output=True, text=True)
        self.assertEqual(r_big.returncode, 0)
        self.assertEqual(r_big.stdout, "")

        # Injection payloads & non-existent dir -> rejected non-zero, PWNED never created
        payloads = [
            f"cd /tmp; touch {pwned}\n",
            f"touch {pwned}\n",
            f"cd /tmp\ntouch {pwned}\n",
            "cd relative/path\n",
            f"cd '{base / 'does-not-exist'}'\n",
        ]
        for idx, body in enumerate(payloads):
            f_bad = base / f"bad_{idx}"
            f_bad.write_text(body, encoding="utf-8")
            r_bad = subprocess.run([str(SPF_CD), str(f_bad)], capture_output=True, text=True)
            self.assertNotEqual(r_bad.returncode, 0, msg=f"Accepted malicious/invalid payload {body!r}")
            self.assertEqual(r_bad.stdout, "")
            self.assertFalse(pwned.exists(), msg=f"Payload executed: {body!r}")

    def test_03b_spf_route_scoping_and_spf_editor_directory_modes(self) -> None:
        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-spfr-", ignore_cleanup_errors=True))
        base = Path(td)
        env = _isolated_env(base)
        self.addCleanup(_kill_tmux, base / "tmx", env)

        proj_a = base / "projA"
        sub_dir = proj_a / "sub dir"
        proj_b = base / "projB"
        for d in (proj_a, sub_dir, proj_b):
            d.mkdir(parents=True)

        subprocess.run(
            ["tmux", "-f", str(TMUX_CONF), "new-session", "-d", "-s", "spfA", "-c", str(proj_a), "sleep 30"],
            env=env,
            check=True,
            capture_output=True,
        )
        c_env, pane_a = _tmux_client_env("spfA", env)

        # 1. spf-route scopes EDITOR and SUPERFILE_ORIGIN_PANE to child spf only
        stub_dir = base / "stubbin"
        stub_dir.mkdir()
        spf_log = base / "spf_child.json"
        spf_stub = stub_dir / "spf"
        spf_stub.write_text(
            "#!/usr/bin/env python3\n"
            "import json, os, sys\n"
            f"open({str(spf_log)!r}, 'w').write(json.dumps({{'editor': os.environ.get('EDITOR'), 'pane': os.environ.get('SUPERFILE_ORIGIN_PANE'), 'argv': sys.argv[1:]}}))\n",
            encoding="utf-8",
        )
        os.chmod(spf_stub, 0o755)
        route_env = c_env.copy()
        route_env["PATH"] = f"{stub_dir}:{c_env['PATH']}"
        route_env["SUPERFILE_ORIGIN_PANE"] = pane_a

        r_rt = subprocess.run([str(SPF_ROUTE)], env=route_env, capture_output=True, text=True, check=True)
        self.assertEqual(r_rt.returncode, 0)
        child_info = json.loads(spf_log.read_text(encoding="utf-8"))
        self.assertEqual(child_info["editor"], str(SPF_EDITOR))
        self.assertEqual(child_info["pane"], pane_a)
        self.assertEqual(child_info["argv"], [str(proj_a)])

        # Caller tmux server/session env must remain unpolluted
        show_env = subprocess.run(
            ["tmux", "show-environment", "-g"],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        self.assertNotIn("SUPERFILE_ORIGIN_PANE=", show_env)

        # 2. spf-editor directory mode: cancel (3) -> exit 0, no new window or session
        dir_env = c_env.copy()
        dir_env["SUPERFILE_ORIGIN_PANE"] = pane_a
        dir_env["SPF_EDITOR_NO_FZF"] = "1"
        r_cancel = subprocess.run(
            [str(SPF_EDITOR), str(sub_dir)],
            env=dir_env,
            input="3\n",
            capture_output=True,
            text=True,
        )
        self.assertEqual(r_cancel.returncode, 0, msg=r_cancel.stderr)
        wins_before = subprocess.run(
            ["tmux", "list-windows", "-t", "=spfA", "-F", "#{window_index}"],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.splitlines()
        self.assertEqual(len(wins_before), 1)

        # 3. spf-editor directory mode: current workspace (1) -> opens new window at sub_dir, caller pane cwd unchanged
        r_cur = subprocess.run(
            [str(SPF_EDITOR), str(sub_dir)],
            env=dir_env,
            input="1\n",
            capture_output=True,
            text=True,
        )
        self.assertEqual(r_cur.returncode, 0, msg=r_cur.stderr)
        win_paths = subprocess.run(
            ["tmux", "list-windows", "-t", "=spfA", "-F", "#{pane_current_path}"],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.splitlines()
        self.assertEqual(len(win_paths), 2)
        self.assertIn(str(sub_dir.resolve()), win_paths)
        caller_cwd = subprocess.run(
            ["tmux", "display-message", "-p", "-t", pane_a, "#{pane_current_path}"],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()
        self.assertEqual(caller_cwd, str(proj_a.resolve()))

        # 4. spf-editor directory mode: new workspace (2) -> creates/switches to projB session
        proc, mfd = _spawn_pty_cmd(["tmux", "attach", "-t", "=spfA"], cwd=proj_a, env=env)
        try:
            deadline = time.monotonic() + 4.0
            while time.monotonic() < deadline:
                _drain_pty(mfd, 0.08)
                lc = subprocess.run(
                    ["tmux", "list-clients", "-F", "#{session_name}"],
                    env=env,
                    capture_output=True,
                    text=True,
                )
                if "spfA" in lc.stdout.splitlines():
                    break
            r_new = subprocess.run(
                [str(SPF_EDITOR), str(proj_b)],
                env=dir_env,
                input="2\n",
                capture_output=True,
                text=True,
            )
            self.assertEqual(r_new.returncode, 0, msg=r_new.stderr)
            sess_list = subprocess.run(
                ["tmux", "list-sessions", "-F", "#{session_path}"],
                env=env,
                capture_output=True,
                text=True,
                check=True,
            ).stdout.splitlines()
            self.assertIn(str(proj_b.resolve()), sess_list)
        finally:
            os.close(mfd)
            _kill_proc(proc)


class TestNeovimStartupNonRegression(unittest.TestCase):
    def test_04_nvim_headless_startup_clean_and_fast(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-nvim-start-") as td:
            base = Path(td)
            home = base / "home"
            xdg_cfg = base / "config"
            xdg_data = base / "data"
            xdg_state = base / "state"
            xdg_cache = base / "cache"
            for d in (home, xdg_cfg, xdg_data / "nvim", xdg_state, xdg_cache):
                d.mkdir(mode=0o700, parents=True, exist_ok=True)
            (xdg_cfg / "nvim").symlink_to(REPO_ROOT / "nvim")
            real_nvim_data = Path.home() / ".local" / "share" / "nvim"
            for sub in ("site", "treesitter", "mason"):
                src = real_nvim_data / sub
                if src.is_dir():
                    (xdg_data / "nvim" / sub).symlink_to(src)

            env = os.environ.copy()
            env.pop("TMUX", None)
            env.pop("TMUX_PANE", None)
            env["HOME"] = str(home)
            env["XDG_CONFIG_HOME"] = str(xdg_cfg)
            env["XDG_DATA_HOME"] = str(xdg_data)
            env["XDG_STATE_HOME"] = str(xdg_state)
            env["XDG_CACHE_HOME"] = str(xdg_cache)

            # Run 3 warm iterations and ensure clean exit 0 and fast startup (< 250 ms median)
            subprocess.run(["nvim", "--headless", "+qa"], env=env, check=True, capture_output=True, timeout=5)
            timings: list[float] = []
            for _ in range(3):
                t0 = time.perf_counter()
                r = subprocess.run(["nvim", "--headless", "+qa"], env=env, capture_output=True, text=True, timeout=5)
                dt_ms = (time.perf_counter() - t0) * 1000.0
                self.assertEqual(r.returncode, 0, msg=r.stderr)
                self.assertEqual(r.stderr.strip(), "")
                timings.append(dt_ms)
            median_ms = sorted(timings)[1]
            self.assertLess(median_ms, 250.0, msg=f"Neovim headless startup regressed: {timings}")


if __name__ == "__main__":
    unittest.main()
