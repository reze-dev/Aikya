#!/usr/bin/env -S python3 -B
"""Deterministic, isolated end-to-end release-readiness verification suite (M3).

Covers:
1. `palette notes` (`NOTES_DIR` opt-in local-knowledge route):
   - Unset or missing `NOTES_DIR` exits 0 without opening a managed editor or
     scanning any external/home vault.
   - Disposable `NOTES_DIR` with spaced & Unicode `.md` files routes selected
     note verbatim to `sessA` managed Neovim, leaving note content/mtime and
     `sessB` untouched.
2. Superfile `Prefix e` popup metacharacter + leading-dash filename:
   - Real `routing-headless` `Prefix e` popup -> Superfile -> native `e` on
     `"$(touch PWNED); -dash'q\\n"` routes verbatim to `sessA` managed Neovim,
     `PWNED` is never created anywhere, `sessB` and global `EDITOR` untouched.
3. `routing-headless/assemble-keymaps.py` negative guard suite:
   - Drifted SHA, insecure mode (`0600`), symlink source, existing non-empty
     destination, destination outside staging root, and symlink destination
     all refuse with non-zero exit and zero unintended writes.
4. Clearly labeled UDE-03A core assembly/startup checks vs workspace-only checks:
   - UDE-03A core: `assemble-kitty.py --check-only` + isolated assembly,
     `kitty/kitty-shell` (`KITTY_SHELL_DRY_RUN=1`, explicit command, nested
     `TMUX`, `SSH_CONNECTION`, non-TTY, plain PTY startup), and `sessionizer`
     (`--startup` exact match vs same-dir different-name rejection,
     `--attach-existing`, `--fallback`).
   - Workspace-only (non-`deploy_core.py`): `tmux/scripts/spf-cd` (valid
     `cd '...'` parse, command-injection refusal, symlink refusal), `fish -n`
     on `fish/config.fish` & `fish/functions/{dev,palette}.fish`, plus
     `dev --help` in isolated `HOME`.
5. UDE-02, Rex/Rune read-only availability, hyperfine startup, & live preimages:
   - Isolated-HOME `nu --version` (`0.117.0`) and `starship prompt` with
     workspace `starship.toml`.
   - Read-only `rex --autostart=false -S unix://$REAL_XDG_RUNTIME_DIR/rex/server.sock ls`
     (if socket present) and `command -v rex-rune`.
   - Bounded `hyperfine` startup sanity check (`nvim`, `fish`, `starship`, `fzf`)
     under isolated XDG/HOME.
   - Read-only verification of live `~/.config/` preimages against
     `evidence/core-release-preflight.txt` and pinned `_theme-env.sh`.
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.dont_write_bytecode = True

READINESS_DIR = Path(__file__).resolve().parent
VERIFICATION_DIR = READINESS_DIR.parent
CORE_RELEASE_DIR = VERIFICATION_DIR.parent
REPO_ROOT = CORE_RELEASE_DIR.parents[1]
ROUTING_HEADLESS_DIR = CORE_RELEASE_DIR / "routing-headless"
POPUPS_DIR = VERIFICATION_DIR / "popups"

TTY_EXEC = ROUTING_HEADLESS_DIR / "tests" / "tty_exec.py"
NVIM_QUERY_LUA = ROUTING_HEADLESS_DIR / "tests" / "nvim_query.lua"

if str(VERIFICATION_DIR) not in sys.path:
    sys.path.insert(0, str(VERIFICATION_DIR))
if str(POPUPS_DIR) not in sys.path:
    sys.path.insert(0, str(POPUPS_DIR))

from multi_pty import MultiPtyStatus, MultiStepPtyDriver, StepSpec  # noqa: E402
from pty_driver import DriverSpec, OutcomeStatus, PtyDriver  # noqa: E402

PREFLIGHT_EVIDENCE = REPO_ROOT / "evidence" / "core-release-preflight.txt"
PINNED_THEME_ENV_SHA = "e9142a4ef08b107ddcd9eb3c71b828ecce4699d518be1028ec93f26ca5db2e34"
PINNED_THEME_ENV_MODE = 0o755


class InfraFailure(RuntimeError):
    """Setup or infrastructure failure distinct from product regressions."""


def _sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _run(
    cmd: list[str],
    env: dict[str, str],
    cwd: str | None = None,
    timeout_s: float = 10.0,
) -> subprocess.CompletedProcess[str]:
    try:
        return subprocess.run(
            cmd,
            env=env,
            cwd=cwd,
            stdin=subprocess.DEVNULL,
            text=True,
            capture_output=True,
            timeout=timeout_s,
            check=False,
        )
    except subprocess.TimeoutExpired as exc:
        raise InfraFailure(f"command timed out after {timeout_s}s: {cmd!r}") from exc


def _parse_kv(text: str) -> dict[str, str]:
    parsed: dict[str, str] = {}
    for line in text.splitlines():
        if "=" in line:
            k, v = line.split("=", 1)
            parsed[k.strip()] = v.strip()
    return parsed


def _query_nvim_buffers(sock: str, env: dict[str, str]) -> list[str]:
    res = _run(
        ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "-l", str(NVIM_QUERY_LUA), sock, "buffers"],
        env=env,
        timeout_s=5.0,
    )
    if res.returncode != 0 or not res.stdout.strip():
        raise InfraFailure(f"nvim_query buffers failed on {sock}: rc={res.returncode} err={res.stderr.strip()}")
    return [str(x) for x in json.loads(res.stdout.strip())]


def _query_nvim_current_buf(sock: str, env: dict[str, str]) -> str:
    res = _run(
        ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "-l", str(NVIM_QUERY_LUA), sock, "current"],
        env=env,
        timeout_s=5.0,
    )
    if res.returncode != 0 or not res.stdout.strip():
        raise InfraFailure(f"nvim_query current failed on {sock}: rc={res.returncode} err={res.stderr.strip()}")
    return str(json.loads(res.stdout.strip()))


def _tmux_has_descendant(ancestor_pid: int, target_comm: str) -> bool:
    parents: dict[int, int] = {}
    comms: dict[int, str] = {}
    for entry in os.scandir("/proc"):
        if not entry.name.isdigit():
            continue
        pid = int(entry.name)
        try:
            with open(f"/proc/{pid}/stat", "r", encoding="utf-8", errors="replace") as fh:
                stat_txt = fh.read()
            lp = stat_txt.find("(")
            rp = stat_txt.rfind(")")
            if lp == -1 or rp == -1:
                continue
            comm = stat_txt[lp + 1 : rp]
            rest = stat_txt[rp + 2 :].split()
            if len(rest) >= 2 and rest[0] != "Z":
                comms[pid] = comm
                parents[pid] = int(rest[1])
        except OSError:
            continue

    for pid, comm in comms.items():
        if comm != target_comm:
            continue
        cur = pid
        seen: set[int] = set()
        while cur > 1 and cur not in seen:
            if cur == ancestor_pid:
                return True
            seen.add(cur)
            cur = parents.get(cur, 0)
    return False


def _active_window_id(tmux_sock: Path, session: str, env: dict[str, str]) -> str:
    r = _run(["tmux", "-S", str(tmux_sock), "display-message", "-p", "-t", f"={session}:", "#{window_id}"], env=env)
    return r.stdout.strip()


def _collect_descendants(roots: list[int]) -> list[int]:
    children: dict[int, list[int]] = {}
    for entry in os.scandir("/proc"):
        if not entry.name.isdigit():
            continue
        pid = int(entry.name)
        try:
            with open(f"/proc/{pid}/stat", "r", encoding="utf-8", errors="replace") as fh:
                stat_txt = fh.read()
            rp = stat_txt.rfind(")")
            if rp == -1:
                continue
            rest = stat_txt[rp + 2 :].split()
            if len(rest) >= 2 and rest[0] != "Z":
                ppid = int(rest[1])
                children.setdefault(ppid, []).append(pid)
        except OSError:
            continue

    result: list[int] = []
    seen: set[int] = set()
    stack = [p for p in roots if p > 1]
    while stack:
        cur = stack.pop()
        if cur in seen:
            continue
        seen.add(cur)
        result.append(cur)
        stack.extend(children.get(cur, []))
    return result


def _cleanup_pids(pids: list[int], timeout_s: float = 2.0) -> None:
    """Ensure test-owned background processes (tmux servers, nvim instances) exit before rmtree."""
    import signal

    targets = _collect_descendants(pids)
    alive: list[int] = []
    for pid in targets:
        if pid <= 1:
            continue
        try:
            os.kill(pid, signal.SIGTERM)
            alive.append(pid)
        except OSError:
            pass

    deadline = time.monotonic() + timeout_s
    while alive and time.monotonic() < deadline:
        alive = [pid for pid in alive if os.path.exists(f"/proc/{pid}")]
        if alive:
            time.sleep(0.02)

    for pid in alive:
        try:
            os.kill(pid, signal.SIGKILL)
        except OSError:
            pass

    kill_deadline = time.monotonic() + 0.5
    while alive and time.monotonic() < kill_deadline:
        alive = [pid for pid in alive if os.path.exists(f"/proc/{pid}")]
        if alive:
            time.sleep(0.02)


def _base_isolated_env(home_dir: Path, xdg_data: Path, xdg_state: Path, xdg_cache: Path, runtime_dir: Path, tmux_tmpdir: Path) -> dict[str, str]:
    env = os.environ.copy()
    env["HOME"] = str(home_dir)
    env["TERM"] = "xterm-256color"
    env["XDG_CONFIG_HOME"] = str(home_dir / ".config")
    env["XDG_DATA_HOME"] = str(xdg_data)
    env["XDG_STATE_HOME"] = str(xdg_state)
    env["XDG_CACHE_HOME"] = str(xdg_cache)
    env["XDG_RUNTIME_DIR"] = str(runtime_dir)
    env["TMUX_TMPDIR"] = str(tmux_tmpdir)
    for var in (
        "TMUX",
        "TMUX_PANE",
        "PALETTE_PANE",
        "TMUX_ORIGIN_PANE",
        "SUPERFILE_ORIGIN_PANE",
        "NOTES_DIR",
        "SSH_CONNECTION",
        "SSH_CLIENT",
        "SSH_TTY",
    ):
        env.pop(var, None)
    return env


def _prepare_superfile_config(xdg_cfg: Path, xdg_data: Path, env: dict[str, str], cwd: Path) -> None:
    spf_cfg_dir = xdg_cfg / "superfile"
    spf_data_dir = xdg_data / "superfile"
    spf_cfg_dir.mkdir(parents=True, exist_ok=True, mode=0o700)
    spf_data_dir.mkdir(parents=True, exist_ok=True, mode=0o700)
    (spf_data_dir / "firstUseCheck").write_text("checked\n", encoding="utf-8")

    real_spf_cfg = Path.home() / ".config" / "superfile" / "config.toml"
    spf_cfg_out = spf_cfg_dir / "config.toml"
    if real_spf_cfg.is_file():
        raw_cfg = real_spf_cfg.read_text(encoding="utf-8")
    else:
        driver = MultiStepPtyDriver()
        boot_res = driver.run(
            ["spf", "--fix-config-file"],
            [StepSpec("spf_cfg_boot", wait_pattern=r"superfile|touch PWNED|wsA", send_bytes=b"q")],
            overall_timeout_s=6.0,
            env=env,
            cwd=str(cwd),
        )
        if boot_res.status != MultiPtyStatus.OK or not spf_cfg_out.is_file():
            raise InfraFailure(f"failed to generate superfile config: {boot_res.status.value} {boot_res.detail}")
        raw_cfg = spf_cfg_out.read_text(encoding="utf-8")

    lines: list[str] = []
    saw_update = False
    saw_editor = False
    for ln in raw_cfg.splitlines(keepends=True):
        if ln.lstrip().startswith("auto_check_update"):
            lines.append("auto_check_update = false\n")
            saw_update = True
        elif ln.lstrip().startswith("editor =") or ln.lstrip().startswith("editor="):
            lines.append('editor = ""\n')
            saw_editor = True
        else:
            lines.append(ln)
    if not saw_update:
        lines.append("auto_check_update = false\n")
    if not saw_editor:
        lines.append('editor = ""\n')
    spf_cfg_out.write_text("".join(lines), encoding="utf-8")


def _check_notes_and_spf_metachar(tmp_root: Path, record) -> None:
    home_dir = tmp_root / "rh_home"
    home_dir.mkdir(mode=0o700)
    staged_tmux_dir = home_dir / ".config" / "tmux"
    staged_fish_dir = home_dir / ".config" / "fish"
    shutil.copytree(ROUTING_HEADLESS_DIR / "tmux", staged_tmux_dir)
    shutil.copytree(ROUTING_HEADLESS_DIR / "fish", staged_fish_dir)

    xdg_cfg = home_dir / ".config"
    xdg_data = tmp_root / "rh_xdg_data"
    xdg_state = tmp_root / "rh_xdg_state"
    xdg_cache = tmp_root / "rh_xdg_cache"
    runtime_dir = tmp_root / "rh_rt"
    tmux_tmpdir = tmp_root / "rh_tmux"
    for d in (xdg_data, xdg_state, xdg_cache, runtime_dir, tmux_tmpdir):
        d.mkdir(mode=0o700)

    ws_a = tmp_root / "rh_wsA"
    ws_b = tmp_root / "rh_wsB"
    notes_dir = tmp_root / "rh_notes"
    driver_cwd = tmp_root / "rh_driver_cwd"
    for d in (ws_a, ws_b, notes_dir, driver_cwd):
        d.mkdir()

    # Keep ws_a containing ONLY the metachar + leading-dash + trailing-LF file
    # so Superfile cursor selection on native `e` is deterministic regardless of locale.
    metachar_name = "$(touch PWNED); -dash'q\n"
    spf_weird = ws_a / metachar_name
    spf_weird.write_text("spf-metachar-payload\n", encoding="utf-8")
    spf_expected = os.path.realpath(str(spf_weird))
    (ws_b / "sessb_only.txt").write_text("sessB-only\n", encoding="utf-8")

    note_file = notes_dir / "00 note αβγ.md"
    note_orig_text = "# Readiness Note\n\nPreserve content & mtime αβγ.\n"
    note_file.write_text(note_orig_text, encoding="utf-8")
    (notes_dir / "ignored.txt").write_text("non-markdown\n", encoding="utf-8")
    # Plant a decoy note under isolated HOME to prove unset/missing NOTES_DIR never scans HOME.
    decoy_vault = home_dir / "Vault"
    decoy_vault.mkdir()
    decoy_note = decoy_vault / "secret.md"
    decoy_note.write_text("do not scan home\n", encoding="utf-8")
    note_expected = os.path.realpath(str(note_file))
    note_orig_mtime_ns = note_file.stat().st_mtime_ns

    env = _base_isolated_env(home_dir, xdg_data, xdg_state, xdg_cache, runtime_dir, tmux_tmpdir)
    env["EDITOR"] = "nano"
    env["TMUX_CONF"] = str(staged_tmux_dir)

    _prepare_superfile_config(xdg_cfg, xdg_data, env, ws_a)

    tmux_sock = tmp_root / "rh_t.s"
    tmux_started = False
    tracked_pids: list[int] = []
    try:
        keymaps_out = staged_tmux_dir / "conf" / "keymaps.conf"
        asm_script = ROUTING_HEADLESS_DIR / "assemble-keymaps.py"
        real_keymaps_src = Path.home() / ".config" / "tmux" / "conf" / "keymaps.conf"
        if real_keymaps_src.is_file():
            asm_src = str(real_keymaps_src)
            asm_extra: list[str] = []
        else:
            synth_dir = tmp_root / "rh_synth_src" / "conf"
            synth_dir.mkdir(parents=True)
            synth_file = synth_dir / "keymaps.conf"
            synth_bytes = b"# synthetic preimage\nbind r source-file ~/.config/tmux/tmux.conf\n"
            synth_file.write_bytes(synth_bytes)
            synth_file.chmod(0o644)
            asm_src = str(synth_file)
            asm_extra = ["--expect-sha", hashlib.sha256(synth_bytes).hexdigest()]

        r_asm = _run(
            [
                sys.executable,
                "-B",
                str(asm_script),
                "--source",
                asm_src,
                *asm_extra,
                "--staging-root",
                str(home_dir),
                "--out",
                str(keymaps_out),
            ],
            env=env,
        )
        if r_asm.returncode != 0:
            raise InfraFailure(f"keymaps assembly failed: {r_asm.stderr.strip()}")

        s_a = _run(
            [
                "tmux",
                "-S",
                str(tmux_sock),
                "-f",
                "/dev/null",
                "new-session",
                "-d",
                "-s",
                "sessA",
                "-n",
                "shell",
                "-c",
                str(ws_a),
                "sh -c 'printf \"\\n\\n\\n\\n\\n__SESSA_READY__\\n\"; exec sh'",
            ],
            env=env,
        )
        if s_a.returncode != 0:
            raise InfraFailure(f"tmux sessA failed: {s_a.stderr.strip()}")
        tmux_started = True

        s_b = _run(
            [
                "tmux",
                "-S",
                str(tmux_sock),
                "new-session",
                "-d",
                "-s",
                "sessB",
                "-n",
                "shell",
                "-c",
                str(ws_b),
                "sh",
            ],
            env=env,
        )
        if s_b.returncode != 0:
            raise InfraFailure(f"tmux sessB failed: {s_b.stderr.strip()}")

        _run(["tmux", "-S", str(tmux_sock), "set-environment", "-g", "TMUX_CONF", str(staged_tmux_dir)], env=env)
        _run(["tmux", "-S", str(tmux_sock), "set-environment", "-g", "EDITOR", "nano"], env=env)
        r_src = _run(["tmux", "-S", str(tmux_sock), "source-file", str(keymaps_out)], env=env)
        if r_src.returncode != 0:
            raise InfraFailure(f"tmux source-file failed: {r_src.stderr.strip()}")

        tmux_env = _run(
            ["tmux", "-S", str(tmux_sock), "display-message", "-p", "-t", "=sessA:", "#{socket_path},#{pid},0"],
            env=env,
        ).stdout.strip()
        if not tmux_env:
            raise InfraFailure("failed to resolve private tmux TMUX env")
        env["TMUX"] = tmux_env
        tmux_server_pid = int(tmux_env.split(",")[1])
        tracked_pids.append(tmux_server_pid)

        pane_a = _run(["tmux", "display-message", "-p", "-t", "=sessA:", "#{pane_id}"], env=env).stdout.strip()
        staged_editor = staged_tmux_dir / "scripts" / "editor"
        staged_palette = staged_tmux_dir / "scripts" / "palette"

        ed_a = _run([str(staged_editor), "--create", "--session-name", "sessA", "--print-metadata"], env=env, timeout_s=10.0)
        ed_b = _run([str(staged_editor), "--create", "--session-name", "sessB", "--print-metadata"], env=env, timeout_s=10.0)
        if ed_a.returncode != 0 or ed_b.returncode != 0:
            raise InfraFailure(f"editor --create failed: ed_a={ed_a.returncode} ed_b={ed_b.returncode}")
        meta_a = _parse_kv(ed_a.stdout)
        meta_b = _parse_kv(ed_b.stdout)
        for pid_key in (meta_a.get("pid", ""), meta_b.get("pid", "")):
            if pid_key.isdigit():
                tracked_pids.append(int(pid_key))
        sock_a = meta_a["socket"]
        sock_b = meta_b["socket"]
        win_a_edit = meta_a["window_id"]

        _run(["tmux", "-S", str(tmux_sock), "select-window", "-t", "=sessA:shell"], env=env)
        win_a_shell = _active_window_id(tmux_sock, "sessA", env)

        # 1a. `palette notes` with NOTES_DIR unset -> exit 0, no editor opens, no vault scanned.
        pty = PtyDriver()
        multi = MultiStepPtyDriver()
        pty_env = env.copy()
        pty_env["PALETTE_PANE"] = pane_a
        pty_env.pop("NOTES_DIR", None)
        res_unset = multi.run(
            [sys.executable, "-B", str(TTY_EXEC), str(staged_palette), "notes"],
            [
                StepSpec("opt_in_msg", wait_pattern=r"notes are opt-in"),
                StepSpec("exit_marker", wait_pattern=r"__PALETTE_EXIT__:rc=0"),
            ],
            overall_timeout_s=6.0,
            env=pty_env,
            cwd=str(ws_a),
        )
        bufs_a_unset = _query_nvim_buffers(sock_a, env)
        bufs_b_unset = _query_nvim_buffers(sock_b, env)
        win_after_unset = _active_window_id(tmux_sock, "sessA", env)
        record(
            "palette_notes",
            "unset_notes_dir_noop",
            (
                res_unset.status == MultiPtyStatus.OK
                and bufs_a_unset == [""]
                and bufs_b_unset == [""]
                and win_after_unset == win_a_shell
            ),
            f"status={res_unset.status.value} bufsA={bufs_a_unset!r} bufsB={bufs_b_unset!r}",
        )

        # 1b. `palette notes` with missing NOTES_DIR -> exit 0, no editor opens.
        missing_env = pty_env.copy()
        missing_env["NOTES_DIR"] = str(tmp_root / "missing-vault-dir")
        res_missing = multi.run(
            [sys.executable, "-B", str(TTY_EXEC), str(staged_palette), "notes"],
            [
                StepSpec("opt_in_msg", wait_pattern=r"notes are opt-in"),
                StepSpec("exit_marker", wait_pattern=r"__PALETTE_EXIT__:rc=0"),
            ],
            overall_timeout_s=6.0,
            env=missing_env,
            cwd=str(ws_a),
        )
        bufs_a_miss = _query_nvim_buffers(sock_a, env)
        bufs_b_miss = _query_nvim_buffers(sock_b, env)
        record(
            "palette_notes",
            "missing_notes_dir_noop",
            (
                res_missing.status == MultiPtyStatus.OK
                and bufs_a_miss == [""]
                and bufs_b_miss == [""]
            ),
            f"status={res_missing.status.value} bufsA={bufs_a_miss!r} bufsB={bufs_b_miss!r}",
        )

        # 1c. `palette notes` with disposable temp NOTES_DIR -> verbatim route to sessA, note & sessB untouched.
        notes_env = pty_env.copy()
        notes_env["NOTES_DIR"] = str(notes_dir)
        res_sel = pty.run(
            DriverSpec(
                command=[sys.executable, "-B", str(TTY_EXEC), str(staged_palette), "notes"],
                readiness_pattern=rb"1/1",
                input_data=b"\r",
                expect_pattern=rb"__PALETTE_EXIT__:rc=0",
                reject_pattern=rb"palette: (?:editor failed|unknown mode|cannot|needs an interactive)",
                overall_timeout_s=8.0,
                env=notes_env,
                cwd=str(ws_a),
            )
        )
        cur_a_note = _query_nvim_current_buf(sock_a, env)
        bufs_a_note = _query_nvim_buffers(sock_a, env)
        bufs_b_note = _query_nvim_buffers(sock_b, env)
        win_after_note = _active_window_id(tmux_sock, "sessA", env)
        note_after_text = note_file.read_text(encoding="utf-8")
        note_after_mtime_ns = note_file.stat().st_mtime_ns
        record(
            "palette_notes",
            "select_spaced_unicode_note_verbatim_and_readonly",
            (
                res_sel.status == OutcomeStatus.OK
                and cur_a_note == note_expected
                and note_expected in bufs_a_note
                and win_after_note == win_a_edit
                and bufs_b_note == [""]
                and note_after_text == note_orig_text
                and note_after_mtime_ns == note_orig_mtime_ns
            ),
            (
                f"status={res_sel.status.value} curA={cur_a_note!r} winA={win_after_note!r}/{win_a_edit!r} "
                f"bufsB={bufs_b_note!r} content_eq={note_after_text == note_orig_text} "
                f"mtime_eq={note_after_mtime_ns == note_orig_mtime_ns}"
            ),
        )

        # 2. Superfile `Prefix e` popup with shell-metachar + leading-dash + trailing-LF filename.
        _run(["tmux", "-S", str(tmux_sock), "select-window", "-t", "=sessA:shell"], env=env)
        multi = MultiStepPtyDriver()
        attach_cmd = ["tmux", "-S", str(tmux_sock), "attach-session", "-t", "=sessA"]
        spf_res = multi.run(
            attach_cmd,
            [
                StepSpec("attached_sessA", wait_pattern=r"__SESSA_READY__", send_bytes=b"\x02e"),
                StepSpec("superfile_ready", wait_pattern=r"touch PWNED|-dash", send_bytes=b"e"),
                StepSpec(
                    "superfile_routed_to_editor",
                    wait_predicate=lambda: (
                        _active_window_id(tmux_sock, "sessA", env) == win_a_edit
                        and _query_nvim_current_buf(sock_a, env) == spf_expected
                    ),
                    send_bytes=b"q",
                ),
                StepSpec(
                    "superfile_closed",
                    wait_predicate=lambda: (
                        not _tmux_has_descendant(tmux_server_pid, "spf")
                        and not _tmux_has_descendant(tmux_server_pid, "spf-route")
                    ),
                    send_bytes=b"\x02d",
                ),
            ],
            overall_timeout_s=12.0,
            env=env,
            cwd=str(driver_cwd),
        )
        cur_a_spf = _query_nvim_current_buf(sock_a, env)
        bufs_a_spf = _query_nvim_buffers(sock_a, env)
        bufs_b_spf = _query_nvim_buffers(sock_b, env)
        win_after_spf = _active_window_id(tmux_sock, "sessA", env)
        global_ed = _run(["tmux", "-S", str(tmux_sock), "show-environment", "-g", "EDITOR"], env=env).stdout.strip()
        pwned_found = (
            list(tmp_root.rglob("PWNED"))
            + [p for p in (REPO_ROOT / "PWNED", Path.home() / "PWNED") if p.exists()]
        )
        record(
            "superfile_metachar",
            "prefix_e_metachar_leading_dash_no_exec_and_isolated",
            (
                spf_res.status == MultiPtyStatus.OK
                and cur_a_spf == spf_expected
                and spf_expected in bufs_a_spf
                and win_after_spf == win_a_edit
                and bufs_b_spf == [""]
                and not pwned_found
                and global_ed == "EDITOR=nano"
            ),
            (
                f"status={spf_res.status.value} failed_step={spf_res.failed_step} "
                f"curA={cur_a_spf!r} winA={win_after_spf!r}/{win_a_edit!r} "
                f"bufsB={bufs_b_spf!r} pwned={pwned_found!r} global_ed={global_ed!r}"
                + ("" if spf_res.status == MultiPtyStatus.OK else f" diag={spf_res.diagnostic_output!r}")
            ),
        )
    finally:
        descendants = _collect_descendants(tracked_pids)
        if tmux_started:
            _run(["tmux", "-S", str(tmux_sock), "kill-server"], env=env, timeout_s=5.0)
        _cleanup_pids(descendants)


def _check_assemble_keymaps_negative_guards(tmp_root: Path, record) -> None:
    asm_script = ROUTING_HEADLESS_DIR / "assemble-keymaps.py"
    neg_dir = tmp_root / "neg_keymaps"
    stage_dir = neg_dir / "stage"
    neg_dir.mkdir()
    stage_dir.mkdir()

    env = os.environ.copy()
    real_keymaps = Path.home() / ".config" / "tmux" / "conf" / "keymaps.conf"
    if real_keymaps.is_file():
        valid_src = real_keymaps
        expect_args: list[str] = []
    else:
        valid_src = neg_dir / "valid-keymaps.conf"
        valid_bytes = b"# synthetic preimage\nbind r source-file ~/.config/tmux/tmux.conf\n"
        valid_src.write_bytes(valid_bytes)
        valid_src.chmod(0o644)
        expect_args = ["--expect-sha", hashlib.sha256(valid_bytes).hexdigest()]

    # 1. Drifted source SHA.
    drifted_src = neg_dir / "drifted.conf"
    drifted_src.write_bytes(valid_src.read_bytes() + b"x")
    drifted_src.chmod(0o644)
    drifted_out = stage_dir / "drifted-out.conf"
    r_drift = _run(
        [
            sys.executable,
            "-B",
            str(asm_script),
            "--source",
            str(drifted_src),
            *expect_args,
            "--staging-root",
            str(stage_dir),
            "--out",
            str(drifted_out),
        ],
        env=env,
    )
    record(
        "keymaps_negative",
        "drifted_source_sha_refused",
        r_drift.returncode != 0 and not drifted_out.exists(),
        f"rc={r_drift.returncode} out_exists={drifted_out.exists()}",
    )

    # 2. Insecure / wrong source mode (0600 instead of 0644).
    bad_mode_src = neg_dir / "bad-mode.conf"
    bad_mode_src.write_bytes(valid_src.read_bytes())
    bad_mode_src.chmod(0o600)
    bad_mode_out = stage_dir / "mode-out.conf"
    r_mode = _run(
        [
            sys.executable,
            "-B",
            str(asm_script),
            "--source",
            str(bad_mode_src),
            *expect_args,
            "--staging-root",
            str(stage_dir),
            "--out",
            str(bad_mode_out),
        ],
        env=env,
    )
    record(
        "keymaps_negative",
        "insecure_mode_0600_refused",
        r_mode.returncode != 0 and not bad_mode_out.exists(),
        f"rc={r_mode.returncode} out_exists={bad_mode_out.exists()}",
    )

    # 3. Symlink source.
    link_src = neg_dir / "link-source.conf"
    os.symlink(valid_src, link_src)
    link_out = stage_dir / "link-src-out.conf"
    r_link_src = _run(
        [
            sys.executable,
            "-B",
            str(asm_script),
            "--source",
            str(link_src),
            *expect_args,
            "--staging-root",
            str(stage_dir),
            "--out",
            str(link_out),
        ],
        env=env,
    )
    record(
        "keymaps_negative",
        "symlink_source_refused",
        r_link_src.returncode != 0 and not link_out.exists(),
        f"rc={r_link_src.returncode} out_exists={link_out.exists()}",
    )

    # 4. Existing non-empty destination preserved.
    existing_out = stage_dir / "existing.conf"
    existing_out.write_text("SENTINEL_KEEP\n", encoding="utf-8")
    r_exist = _run(
        [
            sys.executable,
            "-B",
            str(asm_script),
            "--source",
            str(valid_src),
            *expect_args,
            "--staging-root",
            str(stage_dir),
            "--out",
            str(existing_out),
        ],
        env=env,
    )
    record(
        "keymaps_negative",
        "existing_nonempty_destination_refused",
        r_exist.returncode != 0 and existing_out.read_text(encoding="utf-8") == "SENTINEL_KEEP\n",
        f"rc={r_exist.returncode} content={existing_out.read_text(encoding='utf-8').strip()!r}",
    )

    # 5. Destination outside staging root.
    outside_out = neg_dir / "outside.conf"
    r_out = _run(
        [
            sys.executable,
            "-B",
            str(asm_script),
            "--source",
            str(valid_src),
            *expect_args,
            "--staging-root",
            str(stage_dir),
            "--out",
            str(outside_out),
        ],
        env=env,
    )
    record(
        "keymaps_negative",
        "outside_staging_root_refused",
        r_out.returncode != 0 and not outside_out.exists(),
        f"rc={r_out.returncode} out_exists={outside_out.exists()}",
    )

    # 6. Symlink destination.
    target_sentinel = neg_dir / "target-sentinel.conf"
    target_sentinel.write_text("DO_NOT_OVERWRITE\n", encoding="utf-8")
    dest_link = stage_dir / "dest-link.conf"
    os.symlink(target_sentinel, dest_link)
    r_dest_link = _run(
        [
            sys.executable,
            "-B",
            str(asm_script),
            "--source",
            str(valid_src),
            *expect_args,
            "--staging-root",
            str(stage_dir),
            "--out",
            str(dest_link),
        ],
        env=env,
    )
    record(
        "keymaps_negative",
        "symlink_destination_refused",
        r_dest_link.returncode != 0 and target_sentinel.read_text(encoding="utf-8") == "DO_NOT_OVERWRITE\n",
        f"rc={r_dest_link.returncode} target={target_sentinel.read_text(encoding='utf-8').strip()!r}",
    )


def _check_ude03a_core(tmp_root: Path, record) -> None:
    assemble_kitty = CORE_RELEASE_DIR / "assemble-kitty.py"
    kitty_shell = CORE_RELEASE_DIR / "kitty" / "kitty-shell"
    ude03_kitty_conf = CORE_RELEASE_DIR / "kitty" / "ude03-kitty.conf"
    core_sessionizer = CORE_RELEASE_DIR / "tmux" / "scripts" / "sessionizer"
    core_theme_env = CORE_RELEASE_DIR / "tmux" / "scripts" / "_theme-env.sh"

    home_dir = tmp_root / "ude03a_home"
    home_dir.mkdir(mode=0o700)
    xdg_data = tmp_root / "ude03a_data"
    xdg_state = tmp_root / "ude03a_state"
    xdg_cache = tmp_root / "ude03a_cache"
    runtime_dir = tmp_root / "ude03a_rt"
    tmux_tmpdir = tmp_root / "ude03a_tmux"
    for d in (xdg_data, xdg_state, xdg_cache, runtime_dir, tmux_tmpdir):
        d.mkdir(mode=0o700)

    staged_kitty_dir = home_dir / ".config" / "kitty"
    staged_tmux_scripts = home_dir / ".config" / "tmux" / "scripts"
    staged_kitty_dir.mkdir(parents=True)
    staged_tmux_scripts.mkdir(parents=True)

    shutil.copy2(ude03_kitty_conf, staged_kitty_dir / "ude03-kitty.conf")
    shutil.copy2(kitty_shell, staged_kitty_dir / "kitty-shell")
    (staged_kitty_dir / "kitty-shell").chmod(0o755)
    shutil.copy2(core_sessionizer, staged_tmux_scripts / "sessionizer")
    (staged_tmux_scripts / "sessionizer").chmod(0o755)
    shutil.copy2(core_theme_env, staged_tmux_scripts / "_theme-env.sh")
    (staged_tmux_scripts / "_theme-env.sh").chmod(0o755)

    env = _base_isolated_env(home_dir, xdg_data, xdg_state, xdg_cache, runtime_dir, tmux_tmpdir)
    env["TMUX_CONF"] = str(home_dir / ".config" / "tmux")
    env["SHELL"] = "/bin/sh"

    # 1. assemble-kitty.py --check-only + isolated assembly.
    real_kitty = Path.home() / ".config" / "kitty" / "kitty.conf"
    if real_kitty.is_file():
        kitty_src = str(real_kitty)
        kitty_extra: list[str] = []
        kitty_mode = "real_preimage"
    else:
        synth_kitty = tmp_root / "ude03a_synth_kitty.conf"
        synth_bytes = b"# synthetic kitty preimage\nshell /usr/bin/fish\n"
        synth_kitty.write_bytes(synth_bytes)
        synth_kitty.chmod(0o644)
        kitty_src = str(synth_kitty)
        kitty_extra = ["--expect-sha", hashlib.sha256(synth_bytes).hexdigest()]
        kitty_mode = "synthetic_sandbox"

    r_kchk = _run([sys.executable, "-B", str(assemble_kitty), "--source", kitty_src, *kitty_extra, "--check-only"], env=env)
    kitty_out = staged_kitty_dir / "kitty.conf"
    r_kasm = _run(
        [
            sys.executable,
            "-B",
            str(assemble_kitty),
            "--source",
            kitty_src,
            *kitty_extra,
            "--staging-root",
            str(staged_kitty_dir),
            "--out",
            str(kitty_out),
        ],
        env=env,
    )
    expected_kitty = Path(kitty_src).read_bytes()
    if not expected_kitty.endswith(b"\n"):
        expected_kitty += b"\n"
    expected_kitty += b"include ude03-kitty.conf\n"
    record(
        "ude03a_core",
        "assemble_kitty_check_and_isolated_render",
        (
            r_kchk.returncode == 0
            and r_kasm.returncode == 0
            and kitty_out.is_file()
            and kitty_out.read_bytes() == expected_kitty
            and stat.S_IMODE(kitty_out.stat().st_mode) == 0o644
        ),
        f"mode={kitty_mode} chk_rc={r_kchk.returncode} asm_rc={r_kasm.returncode}",
    )

    # 2. kitty-shell bypass & dry-run matrix.
    staged_kitty_shell = staged_kitty_dir / "kitty-shell"
    dry_env = env.copy()
    dry_env["KITTY_SHELL_DRY_RUN"] = "1"
    multi_pty = MultiStepPtyDriver()

    def _pty_dry_run(args: list[str], extra_env: dict[str, str], cwd: Path) -> tuple[bool, str]:
        run_env = dry_env.copy()
        run_env.update(extra_env)
        res = multi_pty.run(
            [str(staged_kitty_shell), *args],
            [StepSpec("dry_run_output", wait_pattern=r".+")],
            overall_timeout_s=5.0,
            expected_returncode=0,
            env=run_env,
            cwd=str(cwd),
        )
        return res.status == MultiPtyStatus.OK and res.returncode == 0, res.diagnostic_output.strip()

    ok_cmd, out_cmd = _pty_dry_run(["echo", "hi"], {}, home_dir)
    ok_tmux, out_tmux = _pty_dry_run([], {"TMUX": "/tmp/fake.sock,123,0"}, home_dir)
    ok_ssh, out_ssh = _pty_dry_run([], {"SSH_CONNECTION": "127.0.0.1 1234 127.0.0.1 22"}, home_dir)
    r_nontty = _run([str(staged_kitty_shell)], env=dry_env, cwd=str(home_dir))
    record(
        "ude03a_core",
        "kitty_shell_bypass_guards",
        (
            ok_cmd and out_cmd == "bypass"
            and ok_tmux and out_tmux == "bypass"
            and ok_ssh and out_ssh == "bypass"
            and r_nontty.returncode == 0 and r_nontty.stdout.strip() == "bypass"
        ),
        f"cmd={out_cmd!r} tmux={out_tmux!r} ssh={out_ssh!r} nontty={r_nontty.stdout.strip()!r}",
    )

    # 3. sessionizer (--startup, --attach-existing, --fallback) + plain PTY kitty-shell launch.
    proj_alpha = tmp_root / "ude03a_projects" / "alpha"
    wrong_dir = tmp_root / "ude03a_projects" / "wrong"
    proj_alpha.mkdir(parents=True)
    wrong_dir.mkdir(parents=True)

    staged_sess = staged_tmux_scripts / "sessionizer"
    tmux_sock = tmux_tmpdir / f"tmux-{os.getuid()}" / "default"
    tmux_sock.parent.mkdir(parents=True, mode=0o700)
    tmux_started = False
    ude03a_pids: list[int] = []

    def _session_name_for(path: Path) -> str:
        r = _run(
            ["bash", "-c", '. "$1" && session_name_for "$2"', "bash", str(staged_sess), str(path)],
            env=env,
        )
        if r.returncode != 0 or not r.stdout.strip():
            raise InfraFailure(f"session_name_for failed: {r.stderr.strip()}")
        return r.stdout.strip()

    try:
        alpha_real = Path(os.path.realpath(str(proj_alpha)))
        wrong_real = Path(os.path.realpath(str(wrong_dir)))
        alpha_name = _session_name_for(alpha_real)
        wrong_expected_name = _session_name_for(wrong_real)

        s_alpha = _run(
            [
                "tmux",
                "-f",
                "/dev/null",
                "new-session",
                "-d",
                "-s",
                alpha_name,
                "-n",
                "shell",
                "-c",
                str(alpha_real),
                "sh -c 'printf \"\\n__UDE03A_ALPHA_OK__\\n\"; exec sh'",
            ],
            env=env,
        )
        if s_alpha.returncode != 0:
            raise InfraFailure(f"ude03a tmux new-session alpha failed: {s_alpha.stderr.strip()}")
        tmux_started = True
        srv_pid_s = _run(["tmux", "-S", str(tmux_sock), "display-message", "-p", "#{pid}"], env=env).stdout.strip()
        if srv_pid_s.isdigit():
            ude03a_pids.append(int(srv_pid_s))

        s_wrong = _run(
            ["tmux", "new-session", "-d", "-s", "unrelated-other-name", "-n", "shell", "-c", str(wrong_real), "sh"],
            env=env,
        )
        if s_wrong.returncode != 0:
            raise InfraFailure(f"ude03a tmux new-session wrong failed: {s_wrong.stderr.strip()}")

        # --startup exact match recovery.
        r_start_alpha = _run([str(staged_sess), "--startup", str(alpha_real)], env=env)
        # --startup same-dir different-name rejection -> must return runway-<hash>, NOT unrelated-other-name.
        r_start_wrong = _run([str(staged_sess), "--startup", str(wrong_real)], env=env)
        # Plain PTY kitty-shell dry-run on alpha_real must also resolve alpha_name.
        ok_ks_alpha, out_ks_alpha = _pty_dry_run([], {}, alpha_real)

        startup_ok = (
            r_start_alpha.returncode == 0
            and r_start_alpha.stdout.strip() == alpha_name
            and r_start_wrong.returncode == 0
            and r_start_wrong.stdout.strip().startswith("runway-")
            and r_start_wrong.stdout.strip() != "unrelated-other-name"
            and r_start_wrong.stdout.strip() != wrong_expected_name
            and ok_ks_alpha
            and out_ks_alpha == alpha_name
        )
        record(
            "ude03a_core",
            "sessionizer_startup_exact_vs_mismatch_and_kitty_shell",
            startup_ok,
            (
                f"alpha={r_start_alpha.stdout.strip()!r}/{alpha_name!r} "
                f"wrong={r_start_wrong.stdout.strip()!r} kitty_shell={out_ks_alpha!r}"
            ),
        )

        # --attach-existing: reject same-dir different-name (rc=3), attach exact match.
        r_att_reject = _run([str(staged_sess), "--attach-existing", str(wrong_real)], env=env)
        multi = MultiStepPtyDriver()
        att_res = multi.run(
            [str(staged_sess), "--attach-existing", str(alpha_real)],
            [StepSpec("attached_alpha", wait_pattern=r"__UDE03A_ALPHA_OK__", send_bytes=b"\x02d")],
            overall_timeout_s=6.0,
            env=env,
        )
        record(
            "ude03a_core",
            "sessionizer_attach_existing_exact_and_reject",
            r_att_reject.returncode == 3 and att_res.status == MultiPtyStatus.OK,
            f"reject_rc={r_att_reject.returncode} attach_status={att_res.status.value}",
        )

        # --fallback: attaches shell-only runway session rooted at isolated HOME, zero nvim launched.
        fb_res = multi.run(
            [str(staged_sess), "--fallback"],
            [StepSpec("attached_runway", wait_pattern=r"runway-[0-9a-f]+|0:shell\*", send_bytes=b"\x02d")],
            overall_timeout_s=6.0,
            env=env,
        )
        runway_name = r_start_wrong.stdout.strip()
        runway_path = _run(
            ["tmux", "-S", str(tmux_sock), "display-message", "-p", "-t", f"={runway_name}:", "#{session_path}"],
            env=env,
        ).stdout.strip()
        runway_wins = _run(
            ["tmux", "-S", str(tmux_sock), "list-windows", "-t", f"={runway_name}", "-F", "#{window_name}"],
            env=env,
        ).stdout.splitlines()
        tmux_pid_str = _run(
            ["tmux", "-S", str(tmux_sock), "display-message", "-p", "#{pid}"],
            env=env,
        ).stdout.strip()
        has_nvim = _tmux_has_descendant(int(tmux_pid_str), "nvim") if tmux_pid_str.isdigit() else True
        record(
            "ude03a_core",
            "sessionizer_fallback_shell_only_runway",
            (
                fb_res.status == MultiPtyStatus.OK
                and os.path.realpath(runway_path) == os.path.realpath(str(home_dir))
                and runway_wins == ["shell"]
                and not has_nvim
            ),
            f"status={fb_res.status.value} runway={runway_name!r} wins={runway_wins!r} has_nvim={has_nvim}",
        )
    finally:
        descendants = _collect_descendants(ude03a_pids)
        if tmux_started:
            _run(["tmux", "-S", str(tmux_sock), "kill-server"], env=env, timeout_s=5.0)
        _cleanup_pids(descendants)


def _check_workspace_only(tmp_root: Path, record) -> None:
    # 1. tmux/scripts/spf-cd (valid cd '...' parse, command-injection refusal, symlink refusal).
    spf_cd = REPO_ROOT / "tmux" / "scripts" / "spf-cd"
    spf_dir = tmp_root / "ws_spf_cd"
    spf_dir.mkdir()
    target_dir = spf_dir / "target dir with spaces"
    target_dir.mkdir()
    env = _base_isolated_env(
        tmp_root / "ws_home",
        tmp_root / "ws_data",
        tmp_root / "ws_state",
        tmp_root / "ws_cache",
        tmp_root / "ws_rt",
        tmp_root / "ws_tmux",
    )
    for d in (
        Path(env["HOME"]),
        Path(env["XDG_DATA_HOME"]),
        Path(env["XDG_STATE_HOME"]),
        Path(env["XDG_CACHE_HOME"]),
        Path(env["XDG_RUNTIME_DIR"]),
        Path(env["TMUX_TMPDIR"]),
    ):
        d.mkdir(parents=True, exist_ok=True, mode=0o700)

    valid_lastdir = spf_dir / "valid_lastdir"
    valid_lastdir.write_text(f"cd '{target_dir}'\n", encoding="utf-8")
    r_valid = _run([str(spf_cd), str(valid_lastdir)], env=env, cwd=str(spf_dir))

    inj_1 = spf_dir / "inj1"
    inj_1.write_text(f"cd '{target_dir}'; touch '{spf_dir}/PWNED_SPFCD'\n", encoding="utf-8")
    r_inj1 = _run([str(spf_cd), str(inj_1)], env=env, cwd=str(spf_dir))

    inj_2 = spf_dir / "inj2"
    inj_2.write_text(f'cd "$(touch {spf_dir}/PWNED_SPFCD2)"\n', encoding="utf-8")
    r_inj2 = _run([str(spf_cd), str(inj_2)], env=env, cwd=str(spf_dir))

    sym_lastdir = spf_dir / "sym_lastdir"
    os.symlink(valid_lastdir, sym_lastdir)
    r_sym = _run([str(spf_cd), str(sym_lastdir)], env=env, cwd=str(spf_dir))

    record(
        "workspace_only",
        "spf_cd_parse_injection_and_symlink_guards",
        (
            r_valid.returncode == 0
            and r_valid.stdout == str(target_dir)
            and r_inj1.returncode != 0
            and r_inj2.returncode != 0
            and not (spf_dir / "PWNED_SPFCD").exists()
            and not (spf_dir / "PWNED_SPFCD2").exists()
            and r_sym.returncode == 0
            and r_sym.stdout == ""
        ),
        (
            f"valid=({r_valid.returncode},{r_valid.stdout!r}) "
            f"inj1_rc={r_inj1.returncode} inj2_rc={r_inj2.returncode} sym_out={r_sym.stdout!r}"
        ),
    )

    # 2. fish -n syntax checks on workspace fish/config.fish & fish/functions/{dev,palette}.fish.
    fish_files = [
        REPO_ROOT / "fish" / "config.fish",
        REPO_ROOT / "fish" / "functions" / "dev.fish",
        REPO_ROOT / "fish" / "functions" / "palette.fish",
    ]
    fish_bad: list[str] = []
    for fpath in fish_files:
        rf = _run(["fish", "-n", str(fpath)], env=env)
        if rf.returncode != 0:
            fish_bad.append(f"{fpath.name}:{rf.stderr.strip()}")
    record(
        "workspace_only",
        "fish_syntax_config_dev_palette",
        not fish_bad,
        f"checked={len(fish_files)} bad={fish_bad}",
    )

    # 3. `dev --help` in isolated HOME with copied workspace fish config.
    fish_cfg_dst = Path(env["HOME"]) / ".config" / "fish"
    shutil.copytree(REPO_ROOT / "fish", fish_cfg_dst)
    r_dev = _run(["fish", "-c", "dev --help"], env=env)
    record(
        "workspace_only",
        "fish_dev_help_isolated_home",
        (
            r_dev.returncode == 0
            and "dev [DIRECTORY]" in r_dev.stdout
            and "dev --pick" in r_dev.stdout
            and "dev --sessions" in r_dev.stdout
        ),
        f"rc={r_dev.returncode} lines={len(r_dev.stdout.splitlines())}",
    )


def _check_ude02_rex_perf_and_preimages(tmp_root: Path, real_xdg_runtime_dir: str | None, record) -> None:
    iso_home = tmp_root / "ude02_home"
    iso_cfg = iso_home / ".config"
    iso_data = tmp_root / "ude02_data"
    iso_state = tmp_root / "ude02_state"
    iso_cache = tmp_root / "ude02_cache"
    iso_rt = tmp_root / "ude02_rt"
    iso_tmux = tmp_root / "ude02_tmux"
    for d in (iso_home, iso_cfg, iso_data, iso_state, iso_cache, iso_rt, iso_tmux):
        d.mkdir(parents=True, mode=0o700)

    env = _base_isolated_env(iso_home, iso_data, iso_state, iso_cache, iso_rt, iso_tmux)

    # 1. UDE-02: nu --version == 0.117.0 & starship prompt render with workspace starship.toml.
    nu_bin = shutil.which("nu") or str(Path.home() / ".local" / "bin" / "nu")
    r_nu = _run([nu_bin, "--version"], env=env)
    star_env = env.copy()
    star_env["STARSHIP_CONFIG"] = str(REPO_ROOT / "starship.toml")
    star_env["STARSHIP_CACHE"] = str(iso_cache / "starship")
    r_star = _run(["starship", "prompt"], env=star_env, cwd=str(REPO_ROOT))
    record(
        "ude02",
        "nu_version_and_starship_render_isolated_home",
        r_nu.returncode == 0 and r_nu.stdout.strip() == "0.117.0" and r_star.returncode == 0 and bool(r_star.stdout.strip()),
        f"nu={r_nu.stdout.strip()!r} starship_rc={r_star.returncode} prompt_len={len(r_star.stdout)}",
    )

    # 2. Rex / Rune read-only availability.
    rex_rune_bin = shutil.which("rex-rune") or (str(Path.home() / ".local" / "bin" / "rex-rune") if (Path.home() / ".local" / "bin" / "rex-rune").is_file() else "")
    rex_rune_ok = bool(rex_rune_bin) and os.access(rex_rune_bin, os.X_OK)
    rt_base = real_xdg_runtime_dir or f"/run/user/{os.getuid()}"
    rex_sock = Path(rt_base) / "rex" / "server.sock"
    rex_bin = shutil.which("rex")
    if rex_sock.is_socket():
        r_rex = _run(
            [rex_bin or "rex", "--autostart=false", "-S", f"unix://{rex_sock}", "ls"],
            env=os.environ.copy(),
            timeout_s=5.0,
        )
        rex_ok = r_rex.returncode == 0
        rex_detail = f"sock=present rc={r_rex.returncode} out={r_rex.stdout.strip().splitlines()[:2]!r}"
    else:
        rex_ok = bool(rex_bin)
        rex_detail = f"sock=absent rex_bin={rex_bin!r} (no autostart)"

    record(
        "rex_rune",
        "readonly_availability_check",
        rex_rune_ok and rex_ok,
        f"rex_rune={rex_rune_bin!r} {rex_detail}",
    )

    # 3. Hyperfine startup check under isolated XDG/HOME.
    nvim_cfg_link = iso_cfg / "nvim"
    os.symlink(REPO_ROOT / "nvim", nvim_cfg_link)
    nvim_data_sub = iso_data / "nvim"
    nvim_data_sub.mkdir(parents=True)
    real_nvim_data = Path.home() / ".local" / "share" / "nvim"
    for sub in ("site", "mason", "treesitter"):
        src_sub = real_nvim_data / sub
        if src_sub.exists():
            os.symlink(src_sub, nvim_data_sub / sub)
    shutil.copytree(REPO_ROOT / "fish", iso_cfg / "fish")

    perf_json = tmp_root / "hyperfine.json"
    r_hf = _run(
        [
            "hyperfine",
            "--warmup",
            "2",
            "--runs",
            "5",
            "--export-json",
            str(perf_json),
            "nvim --headless +qa",
            "fish -c true",
            "starship prompt",
            "fzf --version",
        ],
        env=star_env,
        cwd=str(REPO_ROOT),
        timeout_s=20.0,
    )
    means: dict[str, float] = {}
    if r_hf.returncode == 0 and perf_json.is_file():
        data = json.loads(perf_json.read_text(encoding="utf-8"))
        for item in data.get("results", []):
            means[item["command"]] = round(float(item["mean"]) * 1000.0, 2)
    record(
        "performance",
        "hyperfine_isolated_startup_sanity",
        r_hf.returncode == 0 and len(means) == 4 and means.get("nvim --headless +qa", 9999.0) < 250.0,
        f"rc={r_hf.returncode} mean_ms={means}",
    )

    # 4. Live ~/.config/ preimage SHA-256 & mode check against evidence/core-release-preflight.txt + _theme-env.sh.
    preflight_text = PREFLIGHT_EVIDENCE.read_text(encoding="utf-8")
    expected_modes: dict[str, int] = {}
    for m in re.finditer(r"^(644|755)\s+regular file\s+(\S+)$", preflight_text, re.MULTILINE):
        expected_modes[m.group(2)] = int(m.group(1), 8)
    expected_shas: dict[str, str] = {}
    for m in re.finditer(r"^([0-9a-f]{64})\s+(\S+)$", preflight_text, re.MULTILINE):
        expected_shas[m.group(2)] = m.group(1)

    theme_env_path = str(Path.home() / ".config" / "tmux" / "scripts" / "_theme-env.sh")
    expected_modes[theme_env_path] = PINNED_THEME_ENV_MODE
    expected_shas[theme_env_path] = PINNED_THEME_ENV_SHA

    bad_preimages: list[str] = []
    for path_str, want_sha in expected_shas.items():
        p = Path(path_str)
        if p.is_symlink() or not p.is_file():
            bad_preimages.append(f"{p}:missing_or_symlink")
            continue
        got_mode = stat.S_IMODE(p.stat().st_mode)
        want_mode = expected_modes.get(path_str)
        got_sha = _sha256(p)
        if got_sha != want_sha or (want_mode is not None and got_mode != want_mode):
            bad_preimages.append(f"{p.name}:mode={got_mode:04o}/{want_mode:04o},sha={got_sha[:12]}/{want_sha[:12]}")

    record(
        "live_preimages",
        "all_six_live_preimages_match_preflight",
        len(expected_shas) == 6 and not bad_preimages,
        f"verified={len(expected_shas)} bad={bad_preimages}",
    )


def main() -> int:
    passed = 0
    failed = 0

    def record(category: str, name: str, ok: bool, detail: str) -> None:
        nonlocal passed, failed
        tag = "PASS" if ok else "FAIL"
        print(f"{tag}  [{category}] {name}: {detail}")
        if ok:
            passed += 1
        else:
            failed += 1

    for tool in ("tmux", "nvim", "fzf", "fd", "spf", "fish", "starship", "hyperfine", "bash", "timeout"):
        if shutil.which(tool) is None:
            print(f"FAIL  [infra] missing_tool: {tool}")
            return 2

    real_xdg_runtime_dir = os.environ.get("XDG_RUNTIME_DIR")
    tmp_root = Path(tempfile.mkdtemp(prefix="urr-"))
    os.chmod(tmp_root, 0o700)

    try:
        _check_notes_and_spf_metachar(tmp_root, record)
        _check_assemble_keymaps_negative_guards(tmp_root, record)
        _check_ude03a_core(tmp_root, record)
        _check_workspace_only(tmp_root, record)
        _check_ude02_rex_perf_and_preimages(tmp_root, real_xdg_runtime_dir, record)
    except InfraFailure as exc:
        record("infra", "suite_execution", False, str(exc))
    finally:
        shutil.rmtree(tmp_root, ignore_errors=True)

    print(f"SUMMARY: {passed} passed, {failed} failed")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
