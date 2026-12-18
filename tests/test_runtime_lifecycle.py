#!/usr/bin/env python3
"""Black-box acceptance tests for AIKYA Milestone 04:
- Kitty startup & kitty-shell PTY attach/runway/bypass/detach lifecycle
- Multi-project & multi-worktree isolation (sessionizer + git-branch)
- Zoxide enrichment & read-only non-mutation
- RHEL 9/10 (tmux 3.2a+) version guards, minimal-PATH fallbacks, ssh-window validation,
  and Prefix u theme-switch wiring

All tests run against isolated HOME/XDG directories, short ak- runtime dirs,
and private tmux servers (TMUX_TMPDIR or tmux -L) cleaned up via addCleanup.
"""

from __future__ import annotations

import fcntl
import hashlib
import os
import pty
import re
import select
import shutil
import signal
import struct
import subprocess
import tempfile
import termios
import time
import unittest
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parent.parent
KITTY_CONF = REPO_ROOT / "kitty" / "kitty.conf"
KITTY_SHELL = REPO_ROOT / "kitty" / "kitty-shell"
TMUX_DIR = REPO_ROOT / "tmux"
TMUX_CONF = TMUX_DIR / "tmux.conf"
SESSIONIZER = TMUX_DIR / "scripts" / "sessionizer"
GIT_BRANCH = TMUX_DIR / "scripts" / "git-branch"
SSH_WINDOW = TMUX_DIR / "ssh-window"


def _sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _base_env(base: Path, *, tmux_tmpdir: Path | None = None) -> dict[str, str]:
    home = base / "home"
    cfg = home / ".config"
    cache = home / ".cache"
    state = home / ".local" / "state"
    for d in (home, cfg, cache, state):
        d.mkdir(parents=True, exist_ok=True)

    env = os.environ.copy()
    env.pop("TMUX", None)
    env.pop("TMUX_PANE", None)
    env.pop("SSH_CONNECTION", None)
    env.pop("SSH_CLIENT", None)
    env.pop("SSH_TTY", None)
    env.pop("KITTY_SHELL_DRY_RUN", None)
    env["HOME"] = str(home)
    env["XDG_CONFIG_HOME"] = str(cfg)
    env["XDG_CACHE_HOME"] = str(cache)
    env["XDG_STATE_HOME"] = str(state)
    env["TMUX_CONF"] = str(TMUX_DIR)
    env["TERM"] = "xterm-256color"
    env["SESSIONIZER_NO_EDITOR"] = "1"
    if tmux_tmpdir is None:
        tmux_tmpdir = base / "tmx"
    tmux_tmpdir.mkdir(parents=True, exist_ok=True)
    env["TMUX_TMPDIR"] = str(tmux_tmpdir)
    return env


def _spawn_pty_cmd(
    cmd: list[str],
    *,
    cwd: Path,
    env: dict[str, str],
) -> tuple[subprocess.Popen[bytes], int]:
    master_fd, slave_fd = pty.openpty()

    def _setup_ctty() -> None:
        os.setsid()
        fcntl.ioctl(slave_fd, termios.TIOCSCTTY, 0)

    proc = subprocess.Popen(
        cmd,
        cwd=cwd,
        env=env,
        stdin=slave_fd,
        stdout=slave_fd,
        stderr=slave_fd,
        preexec_fn=_setup_ctty,
        close_fds=True,
    )
    os.close(slave_fd)
    return proc, master_fd


def _drain_pty(master_fd: int, duration: float = 0.2) -> bytes:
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


def _terminate_isolated_processes(env: dict[str, str]) -> None:
    """Terminate lingering detached background processes scoped to an isolated test HOME/TMUX_TMPDIR."""
    uid = os.getuid()
    my_pid = os.getpid()
    markers: list[bytes] = []
    if env.get("HOME"):
        markers.append(f"HOME={env['HOME']}".encode("utf-8"))
    if env.get("TMUX_TMPDIR"):
        markers.append(f"TMUX_TMPDIR={env['TMUX_TMPDIR']}".encode("utf-8"))
    if not markers:
        return

    def _find_matching_pids() -> list[int]:
        found: list[int] = []
        try:
            proc_entries = os.listdir("/proc")
        except OSError:
            return found
        for entry in proc_entries:
            if not entry.isdigit():
                continue
            pid = int(entry)
            if pid == my_pid:
                continue
            p_dir = f"/proc/{pid}"
            try:
                if os.stat(p_dir).st_uid != uid:
                    continue
                with open(f"{p_dir}/environ", "rb") as fh:
                    raw = fh.read()
            except OSError:
                continue
            env_items = raw.split(b"\x00")
            if any(m in env_items for m in markers):
                found.append(pid)
        return found

    pids = _find_matching_pids()
    if not pids:
        return
    for pid in pids:
        try:
            os.kill(pid, signal.SIGTERM)
        except OSError:
            pass

    deadline = time.monotonic() + 1.0
    while time.monotonic() < deadline:
        pids = _find_matching_pids()
        if not pids:
            return
        time.sleep(0.02)

    for pid in _find_matching_pids():
        try:
            os.kill(pid, signal.SIGKILL)
        except OSError:
            pass
    time.sleep(0.05)


def _kill_private_tmux_tmpdir(tmux_tmpdir: Path, base_env: dict[str, str]) -> None:
    env = base_env.copy()
    env.pop("TMUX", None)
    env.pop("TMUX_PANE", None)
    assert env.get("TMUX_TMPDIR") == str(tmux_tmpdir), "Refusing kill-server without isolated TMUX_TMPDIR"
    assert tmux_tmpdir.is_dir(), "TMUX_TMPDIR must exist"
    assert "TMUX" not in env, "TMUX must not be set during isolated kill-server"
    sock_dir = tmux_tmpdir / f"tmux-{os.getuid()}"
    if sock_dir.exists():
        subprocess.run(["tmux", "kill-server"], env=env, capture_output=True, timeout=5)
        deadline = time.monotonic() + 1.5
        while time.monotonic() < deadline:
            if not any(sock_dir.iterdir()) if sock_dir.exists() else True:
                break
            time.sleep(0.02)
    _terminate_isolated_processes(env)


def _kill_private_tmux_socket(sock: str, base_env: dict[str, str]) -> None:
    env = base_env.copy()
    env.pop("TMUX", None)
    env.pop("TMUX_PANE", None)
    assert sock.startswith("ak-"), f"Refusing kill-server on non-test socket {sock!r}"
    assert "TMUX_TMPDIR" in env, "Refusing -L kill-server without isolated TMUX_TMPDIR"
    assert "TMUX" not in env, "TMUX must not be set during isolated kill-server"
    subprocess.run(
        ["tmux", "-L", sock, "kill-server"],
        env=env,
        capture_output=True,
        timeout=5,
    )
    _terminate_isolated_processes(env)


class TestKittyStartupAndBypass(unittest.TestCase):
    def test_01a_kitty_conf_directives_and_standalone_f10(self) -> None:
        text = KITTY_CONF.read_text(encoding="utf-8")
        active_lines = [
            ln.strip()
            for ln in text.splitlines()
            if ln.strip() and not ln.strip().startswith("#")
        ]
        self.assertIn("allow_remote_control no", active_lines)
        self.assertIn("shell $HOME/.config/kitty/kitty-shell", active_lines)
        self.assertIn("map kitty_mod+f10 launch --type=os-window /usr/bin/fish", active_lines)
        self.assertIn('map kitty_mod+f12 launch --type=tab /usr/bin/fish -c "dev --pick"', active_lines)
        self.assertNotIn("ude03-kitty.conf", text)

    def test_01b_kitty_shell_pty_attach_runway_and_session_survival(self) -> None:
        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-pty-", ignore_cleanup_errors=True))
        base = Path(td)
        tmx_dir = base / "tmx"
        env = _base_env(base, tmux_tmpdir=tmx_dir)
        self.addCleanup(_kill_private_tmux_tmpdir, tmx_dir, env)

        proj = base / "myproj"
        proj.mkdir()
        unknown_dir = base / "random-dir"
        unknown_dir.mkdir()

        # Pre-start a private tmux server with a project session matching `proj`
        r_name = subprocess.run(
            [
                "bash",
                "-c",
                f'. "{SESSIONIZER}" && session_name_for "$(realpath -e -- "{proj}")"',
            ],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        )
        proj_sess = r_name.stdout.strip()
        subprocess.run(
            ["tmux", "-f", str(TMUX_CONF), "new-session", "-d", "-s", proj_sess, "-c", str(proj), "-n", "shell"],
            env=env,
            check=True,
            capture_output=True,
        )

        # 1. Exact project cwd attaches in PTY without starting Neovim
        proc, mfd = _spawn_pty_cmd([str(KITTY_SHELL)], cwd=proj, env=env)
        try:
            attached = False
            deadline = time.monotonic() + 5.0
            while time.monotonic() < deadline:
                _drain_pty(mfd, 0.1)
                lc = subprocess.run(
                    ["tmux", "list-clients", "-F", "#{session_name}"],
                    env=env,
                    capture_output=True,
                    text=True,
                )
                if proj_sess in lc.stdout.splitlines():
                    attached = True
                    break
            self.assertTrue(attached, "kitty-shell failed to attach to matching project session in PTY")

            # Verify no Neovim/edit window was launched
            lw = subprocess.run(
                ["tmux", "list-windows", "-t", f"={proj_sess}", "-F", "#{window_name}"],
                env=env,
                capture_output=True,
                text=True,
                check=True,
            )
            self.assertEqual(lw.stdout.strip().splitlines(), ["shell"])

            # Detach via C-Space d (\x00d)
            os.write(mfd, b"\x00d")
            time.sleep(0.3)
            _drain_pty(mfd, 0.2)
        finally:
            os.close(mfd)
            proc.terminate()
            try:
                proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=3)

        # Session survives PTY detach & close
        hs = subprocess.run(
            ["tmux", "has-session", "-t", f"={proj_sess}"],
            env=env,
            capture_output=True,
        )
        self.assertEqual(hs.returncode, 0, "Project session should survive PTY detach/close")

        # 2. Unknown cwd enters runway-<hash6> shell-only session and survives PTY close
        proc2, mfd2 = _spawn_pty_cmd([str(KITTY_SHELL)], cwd=unknown_dir, env=env)
        runway_sess = ""
        try:
            deadline = time.monotonic() + 5.0
            while time.monotonic() < deadline:
                _drain_pty(mfd2, 0.1)
                lc = subprocess.run(
                    ["tmux", "list-clients", "-F", "#{session_name}"],
                    env=env,
                    capture_output=True,
                    text=True,
                )
                matches = [ln for ln in lc.stdout.splitlines() if ln.startswith("runway-")]
                if matches:
                    runway_sess = matches[0]
                    break
            self.assertRegex(runway_sess, r"^runway-[0-9a-f]{1,6}$")
            lw2 = subprocess.run(
                ["tmux", "list-windows", "-t", f"={runway_sess}", "-F", "#{window_name}"],
                env=env,
                capture_output=True,
                text=True,
                check=True,
            )
            self.assertEqual(lw2.stdout.strip().splitlines(), ["shell"])
        finally:
            # Close PTY abruptly to simulate terminal window close
            os.close(mfd2)
            proc2.terminate()
            try:
                proc2.wait(timeout=3)
            except subprocess.TimeoutExpired:
                proc2.kill()
                proc2.wait(timeout=3)

        hs2 = subprocess.run(
            ["tmux", "has-session", "-t", f"={runway_sess}"],
            env=env,
            capture_output=True,
        )
        self.assertEqual(hs2.returncode, 0, "Runway session should survive PTY close")

    def test_01c_kitty_shell_bypass_conditions(self) -> None:
        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-byp-", ignore_cleanup_errors=True))
        base = Path(td)
        tmx_dir = base / "tmx"
        env = _base_env(base, tmux_tmpdir=tmx_dir)
        self.addCleanup(_kill_private_tmux_tmpdir, tmx_dir, env)
        dry_env = env.copy()
        dry_env["KITTY_SHELL_DRY_RUN"] = "1"

        # 1. Explicit command argument bypasses via PTY
        proc1, mfd1 = _spawn_pty_cmd([str(KITTY_SHELL), "-c", "echo bypass_ok"], cwd=base, env=dry_env)
        out1 = bytearray()
        try:
            deadline = time.monotonic() + 3.0
            while time.monotonic() < deadline:
                chunk = _drain_pty(mfd1, 0.08)
                if chunk:
                    out1.extend(chunk)
                if proc1.poll() is not None:
                    out1.extend(_drain_pty(mfd1, 0.05))
                    break
        finally:
            os.close(mfd1)
            proc1.wait(timeout=3)
        self.assertEqual(proc1.returncode, 0)
        self.assertIn(b"bypass", bytes(out1))

        # 2. Non-TTY stdio bypasses cleanly (no PTY)
        r_nontty = subprocess.run(
            [str(KITTY_SHELL)],
            cwd=base,
            env=dry_env,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=5,
        )
        self.assertEqual(r_nontty.returncode, 0)
        self.assertEqual(r_nontty.stdout.strip(), "bypass")

        # 3. Nested $TMUX & $SSH_CONNECTION bypass cleanly in PTY
        for extra_key, extra_val in (
            ("TMUX", "/tmp/fake,123,0"),
            ("SSH_CONNECTION", "10.0.0.1 12345 10.0.0.2 22"),
        ):
            b_env = dry_env.copy()
            b_env[extra_key] = extra_val
            proc_b, mfd_b = _spawn_pty_cmd([str(KITTY_SHELL)], cwd=base, env=b_env)
            out_b = bytearray()
            try:
                deadline = time.monotonic() + 3.0
                while time.monotonic() < deadline:
                    chunk = _drain_pty(mfd_b, 0.08)
                    if chunk:
                        out_b.extend(chunk)
                    if proc_b.poll() is not None:
                        out_b.extend(_drain_pty(mfd_b, 0.05))
                        break
            finally:
                os.close(mfd_b)
                proc_b.wait(timeout=3)
            self.assertEqual(proc_b.returncode, 0)
            self.assertIn(b"bypass", bytes(out_b), msg=f"Failed bypass for {extra_key}")

        # Verify zero tmux server/sessions were created by any bypass path
        ls = subprocess.run(["tmux", "list-sessions"], env=env, capture_output=True, text=True)
        self.assertNotEqual(ls.returncode, 0)


class TestWorktreeAndZoxideIsolation(unittest.TestCase):
    def test_02_multi_worktree_isolation_metadata_and_collision_refusal(self) -> None:
        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-wt-", ignore_cleanup_errors=True))
        base = Path(td)
        tmx_dir = base / "tmx"
        env = _base_env(base, tmux_tmpdir=tmx_dir)
        self.addCleanup(_kill_private_tmux_tmpdir, tmx_dir, env)

        projects_dir = base / "Projects"
        projects_dir.mkdir()
        main_repo = projects_dir / "demo-repo"
        wt_feat = projects_dir / "demo-repo-feat"
        other_dir = base / "unrelated"
        other_dir.mkdir()

        git_env = env.copy()
        git_env["GIT_AUTHOR_NAME"] = "Test"
        git_env["GIT_AUTHOR_EMAIL"] = "test@example.com"
        git_env["GIT_COMMITTER_NAME"] = "Test"
        git_env["GIT_COMMITTER_EMAIL"] = "test@example.com"

        subprocess.run(["git", "init", "-b", "main", str(main_repo)], env=git_env, check=True, capture_output=True)
        (main_repo / "README.md").write_text("hi\n", encoding="utf-8")
        subprocess.run(["git", "-C", str(main_repo), "add", "README.md"], env=git_env, check=True, capture_output=True)
        subprocess.run(["git", "-C", str(main_repo), "commit", "-m", "init"], env=git_env, check=True, capture_output=True)
        subprocess.run(
            ["git", "-C", str(main_repo), "worktree", "add", "-b", "feat/wt", str(wt_feat)],
            env=git_env,
            check=True,
            capture_output=True,
        )

        # Start private tmux server cleanly
        subprocess.run(
            ["tmux", "-f", str(TMUX_CONF), "new-session", "-d", "-s", "init", "sleep 30"],
            env=env,
            check=True,
            capture_output=True,
        )

        # Resolve distinct session names via sessionizer --startup from each worktree
        s_main = subprocess.run(
            [
                "bash",
                "-c",
                f'. "{SESSIONIZER}" && ensure_session_shell "$(realpath -e -- "{main_repo}")" "$(session_name_for "$(realpath -e -- "{main_repo}")")" && session_name_for "$(realpath -e -- "{main_repo}")"',
            ],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()

        s_wt = subprocess.run(
            [
                "bash",
                "-c",
                f'. "{SESSIONIZER}" && ensure_session_shell "$(realpath -e -- "{wt_feat}")" "$(session_name_for "$(realpath -e -- "{wt_feat}")")" && session_name_for "$(realpath -e -- "{wt_feat}")"',
            ],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()

        self.assertNotEqual(s_main, s_wt, "Main repo and linked worktree must map to distinct tmux sessions")

        # Run git-branch --set for each session and inspect @aikya_repo, @aikya_worktree, @git_branch
        subprocess.run([str(GIT_BRANCH), "--set", f"{s_main}:"], env=env, check=True)
        subprocess.run([str(GIT_BRANCH), "--set", f"{s_wt}:"], env=env, check=True)

        def _opt(sess: str, name: str) -> str:
            sid = subprocess.run(
                ["tmux", "display-message", "-p", "-t", f"={sess}:", "#{session_id}"],
                env=env,
                capture_output=True,
                text=True,
                check=True,
            ).stdout.strip()
            return subprocess.run(
                ["tmux", "show-options", "-t", sid, "-qv", name],
                env=env,
                capture_output=True,
                text=True,
                check=True,
            ).stdout.strip()

        self.assertEqual(_opt(s_main, "@aikya_repo"), "demo-repo")
        self.assertEqual(_opt(s_main, "@aikya_worktree"), "")
        self.assertEqual(_opt(s_main, "@git_branch"), "main")

        self.assertEqual(_opt(s_wt, "@aikya_repo"), "demo-repo")
        self.assertEqual(_opt(s_wt, "@aikya_worktree"), "demo-repo-feat")
        self.assertEqual(_opt(s_wt, "@git_branch"), "feat/wt")

        # Verify sessionizer --list labels linked worktree [worktree] vs [project]
        list_env = env.copy()
        list_env["TMUX_PROJECT_DIRS"] = str(projects_dir)
        r_list = subprocess.run(
            [str(SESSIONIZER), "--list"],
            env=list_env,
            capture_output=True,
            text=True,
            check=True,
        )
        lines = r_list.stdout.splitlines()
        self.assertIn(f"[project]\t{main_repo.resolve()}", lines)
        self.assertIn(f"[worktree]\t{wt_feat.resolve()}", lines)

        # Collision refusal: kill s_wt, bind its reserved name to unrelated path, then run sessionizer <wt_feat>
        subprocess.run(["tmux", "kill-session", "-t", f"={s_wt}"], env=env, check=True)
        subprocess.run(
            ["tmux", "new-session", "-d", "-s", s_wt, "-c", str(other_dir), "sleep 30"],
            env=env,
            check=True,
            capture_output=True,
        )
        r_col = subprocess.run(
            [str(SESSIONIZER), "--no-editor", str(wt_feat)],
            env=env,
            capture_output=True,
            text=True,
        )
        self.assertNotEqual(r_col.returncode, 0)
        self.assertIn("collision", r_col.stderr.lower())

    def test_03_zoxide_enrichment_dedup_order_and_db_non_mutation(self) -> None:
        if not shutil.which("zoxide"):
            self.skipTest("zoxide binary not installed")

        with tempfile.TemporaryDirectory(prefix="ak-zo-") as td:
            base = Path(td)
            env = _base_env(base)
            zo_dir = base / "zo_data"
            zo_dir.mkdir(mode=0o700)
            env["_ZO_DATA_DIR"] = str(zo_dir)

            proj_root = base / "Projects"
            proj_a = proj_root / "alpha"
            frecent_only = base / "scratch_frecent"
            for d in (proj_a, frecent_only):
                d.mkdir(parents=True)

            subprocess.run(["zoxide", "add", str(proj_a)], env=env, check=True)
            subprocess.run(["zoxide", "add", str(frecent_only)], env=env, check=True)

            # D-17: snapshot actual zoxide data directory files rather than hardcoding private db.zo
            zo_files = sorted(p for p in zo_dir.rglob("*") if p.is_file())
            self.assertTrue(zo_files, f"Expected zoxide database file in {zo_dir}")
            before_snaps = {p.relative_to(zo_dir).as_posix(): _sha256(p) for p in zo_files}

            zo_query = subprocess.run(
                ["zoxide", "query", "-l"],
                env=env,
                capture_output=True,
                text=True,
                check=True,
            ).stdout.splitlines()
            self.assertIn(str(proj_a.resolve()), zo_query)
            self.assertIn(str(frecent_only.resolve()), zo_query)

            env["TMUX_PROJECT_DIRS"] = str(proj_root)
            r = subprocess.run(
                [str(SESSIONIZER), "--list"],
                env=env,
                capture_output=True,
                text=True,
                check=True,
            )
            lines = r.stdout.splitlines()

            proj_line = f"[project]\t{proj_a.resolve()}"
            zo_dup_line = f"[zoxide]\t{proj_a.resolve()}"
            zo_only_line = f"[zoxide]\t{frecent_only.resolve()}"

            self.assertIn(proj_line, lines)
            self.assertNotIn(zo_dup_line, lines, "Project root must be deduplicated out of [zoxide] entries")
            self.assertIn(zo_only_line, lines)
            self.assertLess(
                lines.index(proj_line),
                lines.index(zo_only_line),
                "Zoxide frecent dirs must appear after discovered project roots",
            )
            after_snaps = {
                p.relative_to(zo_dir).as_posix(): _sha256(p)
                for p in sorted(p for p in zo_dir.rglob("*") if p.is_file())
            }
            self.assertEqual(after_snaps, before_snaps, "sessionizer --list must not mutate zoxide data directory")


class TestRhelPortabilityAndSshIsolation(unittest.TestCase):
    def test_04a_tmux_config_loads_cleanly_and_has_version_guards(self) -> None:
        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-tmx-load-", ignore_cleanup_errors=True))
        base = Path(td)
        env = _base_env(base)
        sock = f"ak-p4-{os.getpid()}"
        self.addCleanup(_kill_private_tmux_socket, sock, env)

        r = subprocess.run(
            ["tmux", "-L", sock, "-f", str(TMUX_CONF), "new-session", "-d", "-s", "p4", "sleep 15"],
            env=env,
            capture_output=True,
            text=True,
        )
        self.assertEqual(r.returncode, 0, msg=f"stderr={r.stderr}\nstdout={r.stdout}")

        # Verify version guards exist in tmux config files for RHEL 9 (tmux 3.2a)
        tmux_conf_txt = TMUX_CONF.read_text(encoding="utf-8")
        term_txt = (TMUX_DIR / "conf" / "terminal.conf").read_text(encoding="utf-8")
        opts_txt = (TMUX_DIR / "conf" / "options.conf").read_text(encoding="utf-8")
        core_txt = (TMUX_DIR / "conf" / "core.conf").read_text(encoding="utf-8")
        keymaps_txt = (TMUX_DIR / "conf" / "keymaps.conf").read_text(encoding="utf-8")

        self.assertIn("#{>=:#{version},3.3}", term_txt)
        self.assertIn("popup-border-lines", term_txt)
        self.assertIn("#{>=:#{version},3.3}", opts_txt)
        self.assertIn("allow-passthrough", opts_txt)
        self.assertIn("#{>=:#{version},3.4}", opts_txt)
        for opt_name in ("menu-style", "menu-border-lines", "copy-mode-match-style"):
            self.assertIn(opt_name, opts_txt)
        self.assertIn("#{>=:#{version},3.4}", tmux_conf_txt)

        # Fish -> bash/sh fallback in core.conf & Prefix t
        self.assertIn("/bin/bash", core_txt)
        self.assertIn("/bin/sh", core_txt)
        t_line = next(ln for ln in keymaps_txt.splitlines() if '"Scratch shell"' in ln)
        self.assertIn("/bin/bash", t_line)
        self.assertIn("/bin/sh", t_line)

        # Prefix u invokes theme-switch rather than raw source-file
        u_block = "\n".join(
            ln for ln in keymaps_txt.splitlines() if "theme-switch" in ln or '"Theme menu"' in ln
        )
        self.assertIn("theme-switch", u_block)
        self.assertNotIn("source-file ${TMUX_CONF}/themes/", u_block)

    def test_04b_minimal_path_fallback_without_fish_fd_fzf_nvim(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-minpath-") as td:
            base = Path(td)
            env = _base_env(base)
            # Build a restricted bin directory containing ONLY POSIX core utils + tmux (no fish, fd, fzf, nvim)
            min_bin = base / "minbin"
            min_bin.mkdir()
            needed = (
                "sh",
                "bash",
                "tmux",
                "find",
                "realpath",
                "basename",
                "dirname",
                "cksum",
                "awk",
                "sort",
                "mktemp",
                "sed",
                "cat",
                "rm",
                "mv",
                "stat",
                "date",
                "mkdir",
                "tr",
                "grep",
                "cut",
                "ls",
                "head",
                "env",
            )
            for tool in needed:
                src = shutil.which(tool)
                if src:
                    (min_bin / tool).symlink_to(src)

            min_env = env.copy()
            min_env["PATH"] = str(min_bin)

            proj_root = base / "Projects"
            (proj_root / "minimal-proj").mkdir(parents=True)
            min_env["TMUX_PROJECT_DIRS"] = str(proj_root)

            # sessionizer --list falls back to POSIX find when fd is missing
            r_list = subprocess.run(
                [str(SESSIONIZER), "--list"],
                env=min_env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(r_list.returncode, 0, msg=r_list.stderr)
            self.assertIn(f"[project]\t{(proj_root / 'minimal-proj').resolve()}", r_list.stdout)

            # kitty-shell bypasses cleanly under SSH even with restricted PATH
            min_env["KITTY_SHELL_DRY_RUN"] = "1"
            min_env["SSH_CONNECTION"] = "192.0.2.1 1000 192.0.2.2 22"
            r_ks = subprocess.run(
                [str(KITTY_SHELL)],
                env=min_env,
                stdin=subprocess.DEVNULL,
                capture_output=True,
                text=True,
            )
            self.assertEqual(r_ks.returncode, 0, msg=r_ks.stderr)
            self.assertEqual(r_ks.stdout.strip(), "bypass")

    def test_04c_ssh_window_rejects_option_injection_and_invokes_double_dash(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-ssh-") as td:
            base = Path(td)
            env = _base_env(base)
            stub_bin = base / "stubbin"
            stub_bin.mkdir()
            log_file = base / "ssh_argv.log"
            ssh_stub = stub_bin / "ssh"
            ssh_stub.write_text(
                f'#!/usr/bin/env bash\nprintf "%s\\n" "$@" > "{log_file}"\n',
                encoding="utf-8",
            )
            os.chmod(ssh_stub, 0o755)
            env["PATH"] = f"{stub_bin}:{env['PATH']}"

            bad_targets = [
                "",
                "-oProxyCommand=id",
                "-v",
                "+host",
                "user host",
                "host*",
                "host?",
                "host[1]",
                "host;id",
                "host$(id)",
            ]
            for bad in bad_targets:
                r = subprocess.run(
                    [str(SSH_WINDOW), bad],
                    env=env,
                    capture_output=True,
                    text=True,
                )
                self.assertNotEqual(r.returncode, 0, msg=f"ssh-window accepted dangerous target {bad!r}")
                self.assertFalse(log_file.exists(), msg=f"ssh stub executed for rejected target {bad!r}")

            r_ok = subprocess.run(
                [str(SSH_WINDOW), "asuna@rhel9-prod.example.com"],
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(r_ok.returncode, 0, msg=r_ok.stderr)
            self.assertEqual(
                log_file.read_text(encoding="utf-8").splitlines(),
                ["--", "asuna@rhel9-prod.example.com"],
            )

    def test_04d_fish_startup_without_cargo_env_has_no_rustup_error(self) -> None:
        if not shutil.which("fish"):
            self.skipTest("fish binary not installed")

        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-fish-rustup-", ignore_cleanup_errors=True))
        base = Path(td)
        env = _base_env(base)
        home = Path(env["HOME"])
        env["XDG_DATA_HOME"] = str(home / ".local" / "share")
        (home / ".local" / "share").mkdir(parents=True, exist_ok=True)
        self.addCleanup(_terminate_isolated_processes, env)

        fish_cfg = Path(env["XDG_CONFIG_HOME"]) / "fish"
        (fish_cfg / "conf.d").mkdir(parents=True, exist_ok=True)
        shutil.copy2(REPO_ROOT / "fish" / "config.fish", fish_cfg / "config.fish")
        for f in (REPO_ROOT / "fish" / "conf.d").glob("*.fish"):
            shutil.copy2(f, fish_cfg / "conf.d" / f.name)

        self.assertFalse((home / ".cargo" / "env.fish").exists())
        r = subprocess.run(
            ["fish", "-ic", "exit"],
            cwd=home,
            env=env,
            capture_output=True,
            text=True,
            timeout=15,
        )
        self.assertEqual(r.returncode, 0, msg=f"stderr={r.stderr}\nstdout={r.stdout}")
        self.assertNotIn("rustup.fish", r.stderr)
        self.assertNotIn(".cargo/env.fish", r.stderr)
        self.assertNotIn("Error encountered while sourcing", r.stderr)

    def test_04e_tmux_normal_mouse_scroll_copy_and_alt_extend(self) -> None:
        if not shutil.which("tmux"):
            self.skipTest("tmux binary not installed")

        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-mouse-", ignore_cleanup_errors=True))
        base = Path(td)
        tmux_tmpdir = base / "tmx"
        tmux_tmpdir.mkdir(parents=True, exist_ok=True)
        os.chmod(tmux_tmpdir, 0o700)
        real_plugins = Path.home() / ".tmux" / "plugins"

        env = _base_env(base, tmux_tmpdir=tmux_tmpdir)
        home = Path(env["HOME"])
        cfg = Path(env["XDG_CONFIG_HOME"])
        os.symlink(TMUX_DIR, cfg / "tmux")
        env["TMUX_CONF"] = str(cfg / "tmux")
        if real_plugins.exists():
            (home / ".tmux").mkdir(parents=True, exist_ok=True)
            os.symlink(real_plugins, home / ".tmux" / "plugins")

        # Provide stub wl-copy so copy-pipe-no-clear is deterministic headlessly.
        stub_bin = base / "stubbin"
        stub_bin.mkdir()
        wl_log = base / "wl-copy.txt"
        wl_stub = stub_bin / "wl-copy"
        wl_stub.write_text(f'#!/usr/bin/env bash\ncat > "{wl_log}"\n', encoding="utf-8")
        os.chmod(wl_stub, 0o755)
        env["PATH"] = f"{stub_bin}:{env['PATH']}"

        self.addCleanup(_kill_private_tmux_tmpdir, tmux_tmpdir, env)

        master_fd, slave_fd = pty.openpty()
        self.addCleanup(lambda: os.close(master_fd) if master_fd >= 0 else None)
        fcntl.ioctl(slave_fd, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))

        def _setup_ctty() -> None:
            os.setsid()
            fcntl.ioctl(slave_fd, termios.TIOCSCTTY, 0)

        proc = subprocess.Popen(
            [
                "tmux",
                "-f",
                str(cfg / "tmux" / "tmux.conf"),
                "new-session",
                "-s",
                "mtest",
                "sh",
                "-c",
                'i=1; while [ $i -le 200 ]; do printf "LOG-%03d alpha beta gamma delta\\n" $i; i=$((i+1)); done; sleep 30',
            ],
            cwd=home,
            env=env,
            stdin=slave_fd,
            stdout=slave_fd,
            stderr=slave_fd,
            preexec_fn=_setup_ctty,
            close_fds=True,
        )
        os.close(slave_fd)
        self.addCleanup(lambda: (proc.terminate(), proc.wait(timeout=3)) if proc.poll() is None else None)

        def _q(fmt: str) -> str:
            r = subprocess.run(["tmux", "display-message", "-p", fmt], env=env, capture_output=True, text=True, timeout=5)
            return r.stdout.strip()

        def _opt(name: str) -> str:
            r = subprocess.run(["tmux", "show", "-gv", name], env=env, capture_output=True, text=True, timeout=5)
            return r.stdout.strip()

        time.sleep(0.9)  # allow async plugins.conf load to finish
        _drain_pty(master_fd, 0.2)
        if _q("#{pane_in_mode}") == "1":
            subprocess.run(["tmux", "send-keys", "-X", "cancel"], env=env, capture_output=True, timeout=5)

        self.assertEqual(_opt("@yank_with_mouse"), "off")
        ver_raw = subprocess.run(["tmux", "-V"], capture_output=True, text=True, timeout=5).stdout.strip()
        m_ver = re.search(r"(\d+)\.(\d+)", ver_raw)
        if m_ver and (int(m_ver.group(1)), int(m_ver.group(2))) >= (3, 5):
            self.assertEqual(_opt("pane-scrollbars"), "modal")

        # 1. WheelUp x10 enters copy-mode smoothly at 2 lines/tick (scroll=20).
        for _ in range(10):
            os.write(master_fd, b"\x1b[<64;10;10M")
            time.sleep(0.01)
        _drain_pty(master_fd, 0.15)
        self.assertEqual(_q("#{pane_in_mode}|#{scroll_position}"), "1|20")

        # 2. Drag rows 6..8 and release over bottom status bar (y=24) keeps selection & scroll.
        os.write(master_fd, b"\x1b[<0;1;6M")
        time.sleep(0.02)
        os.write(master_fd, b"\x1b[<32;20;8M")
        time.sleep(0.02)
        os.write(master_fd, b"\x1b[<0;40;24m")
        time.sleep(0.4)
        _drain_pty(master_fd, 0.15)
        self.assertEqual(_q("#{pane_in_mode}|#{selection_present}|#{scroll_position}"), "1|1|20")
        copied = wl_log.read_text(encoding="utf-8")
        self.assertGreater(len(copied.splitlines()), 1)
        self.assertIn("LOG-", copied)

        # 3. WheelDown to bottom while selection_present==1 keeps selection visible at scroll=0.
        for _ in range(15):
            os.write(master_fd, b"\x1b[<65;10;10M")
            time.sleep(0.01)
        _drain_pty(master_fd, 0.15)
        self.assertEqual(_q("#{pane_in_mode}|#{selection_present}|#{scroll_position}"), "1|1|0")

        # 4. Single Left-Click at scroll=0 exits copy-mode cleanly.
        os.write(master_fd, b"\x1b[<0;10;10M")
        time.sleep(0.02)
        os.write(master_fd, b"\x1b[<0;10;10m")
        time.sleep(0.4)
        _drain_pty(master_fd, 0.15)
        self.assertEqual(_q("#{pane_in_mode}"), "0")

        # 5. Triple-Click from normal mode selects whole line & stays highlighted.
        for _ in range(3):
            os.write(master_fd, b"\x1b[<0;10;10M")
            time.sleep(0.02)
            os.write(master_fd, b"\x1b[<0;10;10m")
            time.sleep(0.04)
        time.sleep(0.4)
        _drain_pty(master_fd, 0.15)
        self.assertEqual(_q("#{pane_in_mode}|#{selection_present}"), "1|1")
        self.assertTrue(wl_log.read_text(encoding="utf-8").startswith("LOG-"))

        # 6. WheelUp while selected then Single-Click clears highlight but stays scrolled up.
        for _ in range(8):
            os.write(master_fd, b"\x1b[<64;10;10M")
            time.sleep(0.01)
        _drain_pty(master_fd, 0.15)
        scrolled = int(_q("#{scroll_position}"))
        self.assertGreater(scrolled, 0)
        os.write(master_fd, b"\x1b[<0;20;10M")
        time.sleep(0.02)
        os.write(master_fd, b"\x1b[<0;20;10m")
        time.sleep(0.4)
        _drain_pty(master_fd, 0.15)
        self.assertEqual(_q("#{pane_in_mode}|#{selection_present}|#{scroll_position}"), f"1|0|{scrolled}")

        # 7. Small drag then Alt+Click extend across lines expands selection & re-copies.
        os.write(master_fd, b"\x1b[<0;1;4M")
        time.sleep(0.02)
        os.write(master_fd, b"\x1b[<32;10;4M")
        time.sleep(0.02)
        os.write(master_fd, b"\x1b[<0;10;4m")
        time.sleep(0.4)
        _drain_pty(master_fd, 0.15)
        before_len = len(wl_log.read_text(encoding="utf-8"))
        os.write(master_fd, b"\x1b[<8;20;16M")
        time.sleep(0.02)
        os.write(master_fd, b"\x1b[<8;20;16m")
        time.sleep(0.2)
        _drain_pty(master_fd, 0.15)
        after_len = len(wl_log.read_text(encoding="utf-8"))
        self.assertGreater(after_len, before_len + 100)

        # 8. Plain Right-Click suppresses tmux context menu.
        os.write(master_fd, b"\x1b[<2;10;10M")
        time.sleep(0.03)
        os.write(master_fd, b"\x1b[<2;10;10m")
        right_out = _drain_pty(master_fd, 0.15)
        self.assertNotIn(b"Swap Up", right_out)
        self.assertNotIn(b"Kill", right_out)

    def test_04f_scrollback_view_captures_joined_history_and_cleans_tmp(self) -> None:
        if not shutil.which("tmux"):
            self.skipTest("tmux binary not installed")

        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-sbv-", ignore_cleanup_errors=True))
        base = Path(td)
        tmux_tmpdir = base / "tmx"
        tmux_tmpdir.mkdir(parents=True, exist_ok=True)
        os.chmod(tmux_tmpdir, 0o700)
        runtime_dir = base / "runtime"
        runtime_dir.mkdir(parents=True, exist_ok=True)
        os.chmod(runtime_dir, 0o700)

        env = _base_env(base, tmux_tmpdir=tmux_tmpdir)
        home = Path(env["HOME"])
        cfg = Path(env["XDG_CONFIG_HOME"])
        os.symlink(TMUX_DIR, cfg / "tmux")
        env["TMUX_CONF"] = str(cfg / "tmux")
        env["XDG_RUNTIME_DIR"] = str(runtime_dir)

        # Force fallback to cat (minimal PATH without nvim or less) so output is captured deterministically.
        min_bin = base / "minbin"
        min_bin.mkdir()
        for tool in ("tmux", "bash", "sh", "mktemp", "chmod", "rm", "cat"):
            src = shutil.which(tool)
            if src:
                os.symlink(src, min_bin / tool)
        min_env = env.copy()
        min_env["PATH"] = str(min_bin)

        self.addCleanup(_kill_private_tmux_tmpdir, tmux_tmpdir, env)

        r_new = subprocess.run(
            [
                "tmux",
                "-f",
                str(cfg / "tmux" / "tmux.conf"),
                "new-session",
                "-d",
                "-s",
                "sbv",
                "-x",
                "40",
                "-y",
                "10",
                "sh",
                "-c",
                'printf "LONG_WRAPPED_ENTRY_0123456789_ABCDEFGHIJKLMNOPQRSTUVWXYZ_END\\n"; sleep 30',
            ],
            env=env,
            capture_output=True,
            text=True,
            timeout=10,
        )
        self.assertEqual(r_new.returncode, 0, msg=r_new.stderr)
        time.sleep(0.5)

        r_pane = subprocess.run(
            ["tmux", "display-message", "-t", "sbv:0.0", "-p", "#{pane_id}"],
            env=env,
            capture_output=True,
            text=True,
            timeout=5,
        )
        pane_id = r_pane.stdout.strip()
        self.assertRegex(pane_id, r"^%\d+$")

        r_sbv = subprocess.run(
            [str(TMUX_DIR / "scripts" / "scrollback-view"), "--pane", pane_id],
            env=min_env,
            capture_output=True,
            text=True,
            timeout=10,
        )
        self.assertEqual(r_sbv.returncode, 0, msg=r_sbv.stderr)
        self.assertIn("LONG_WRAPPED_ENTRY_0123456789_ABCDEFGHIJKLMNOPQRSTUVWXYZ_END", r_sbv.stdout)
        self.assertEqual(list(runtime_dir.glob("aikya-scrollback.*")), [])


if __name__ == "__main__":
    unittest.main()
