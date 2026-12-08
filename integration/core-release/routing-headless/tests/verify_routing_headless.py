#!/usr/bin/env -S python3 -B
"""Focused bounded acceptance check for UDE-ROUTING-HEADLESS.

Exercises:
- Manifest digest/mode/provenance verification against frozen routing and
  qualified headless-probe inputs.
- Static syntax checks and development-tree path isolation.
- Detached assembled staging via assemble-keymaps.py into a disposable HOME.
- Negative probe checks (missing socket, wrong socket, stalled socket, missing
  helper, missing timeout deadline, malformed ANSI/non-numeric response).
- Detached private Tmux server with two managed Neovim panes (TERM=xterm-256color),
  editor reuse/readiness, local fallback, and real FZF `palette file` Escape
  cancellation + exact trailing-LF selection via qualified PtyDriver.

Explicit limitation:
- Exercises direct `palette file` invocation; does NOT exercise the Tmux
  `Prefix .` popup binding or Superfile (`spf`) popup routing.
"""

from __future__ import annotations

import ast
import hashlib
import json
import os
import shutil
import socket
import stat
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

sys.dont_write_bytecode = True

TESTS_DIR = Path(__file__).resolve().parent
CANDIDATE_ROOT = TESTS_DIR.parent
CORE_RELEASE_DIR = CANDIDATE_ROOT.parent
FROZEN_ROUTING_DIR = CORE_RELEASE_DIR / "routing"
VERIFICATION_DIR = CORE_RELEASE_DIR / "verification"
MANIFEST_PATH = CANDIDATE_ROOT / "MANIFEST.json"
TTY_EXEC = TESTS_DIR / "tty_exec.py"
NVIM_QUERY_LUA = TESTS_DIR / "nvim_query.lua"

if str(VERIFICATION_DIR) not in sys.path:
    sys.path.insert(0, str(VERIFICATION_DIR))

from pty_driver import DriverSpec, OutcomeStatus, PtyDriver  # noqa: E402


class InfraFailure(RuntimeError):
    """Infrastructure/fixture error distinguishable from product regressions."""


def _sha256_file(path: Path) -> str:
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
            text=True,
            capture_output=True,
            timeout=timeout_s,
            check=False,
        )
    except subprocess.TimeoutExpired as exc:
        raise InfraFailure(f"command timed out after {timeout_s}s: {cmd!r}") from exc


def _parse_kv(stdout: str) -> dict[str, str]:
    parsed: dict[str, str] = {}
    for line in stdout.splitlines():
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
        raise InfraFailure(
            f"nvim_query buffers failed on {sock}: rc={res.returncode} out={res.stdout!r} err={res.stderr.strip()}"
        )
    return [str(x) for x in json.loads(res.stdout.strip())]


def _query_nvim_current_buf(sock: str, env: dict[str, str]) -> str:
    res = _run(
        ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "-l", str(NVIM_QUERY_LUA), sock, "current"],
        env=env,
        timeout_s=5.0,
    )
    if res.returncode != 0 or not res.stdout.strip():
        raise InfraFailure(
            f"nvim_query current failed on {sock}: rc={res.returncode} out={res.stdout!r} err={res.stderr.strip()}"
        )
    return str(json.loads(res.stdout.strip()))


def _verify_manifest_and_static(record) -> None:
    if not MANIFEST_PATH.is_file():
        record("manifest", "manifest_exists", False, f"missing {MANIFEST_PATH}")
        return
    manifest = json.loads(MANIFEST_PATH.read_text(encoding="utf-8"))
    entries = manifest.get("files", [])
    all_ok = True
    bad: list[str] = []

    for entry in entries:
        rel = entry["path"]
        dst = CANDIDATE_ROOT / rel
        if dst.is_symlink() or not dst.is_file():
            all_ok = False
            bad.append(f"{rel}:missing_or_symlink")
            continue
        mode = f"{stat.S_IMODE(dst.stat().st_mode):04o}"
        digest = _sha256_file(dst)
        if mode != entry["mode"] or digest != entry["sha256"]:
            all_ok = False
            bad.append(f"{rel}:mode={mode}/{entry['mode']} sha={digest[:12]}/{entry['sha256'][:12]}")
            continue
        if entry["provenance"] == "copied_unchanged":
            src = Path(CORE_RELEASE_DIR / entry["source"])
            if dst.read_bytes() != src.read_bytes():
                all_ok = False
                bad.append(f"{rel}:source_bytes_mismatch")
        elif entry["provenance"] == "allowlisted_diff":
            src = Path(CORE_RELEASE_DIR / entry["source"])
            orig_lines = src.read_text(encoding="utf-8").splitlines(keepends=True)
            cand_lines = dst.read_text(encoding="utf-8").splitlines(keepends=True)
            # Only integration_socket_nvim_pid (starting after line 122) may differ.
            if orig_lines[:122] != cand_lines[:122]:
                all_ok = False
                bad.append(f"{rel}:prefix_lines_1_122_changed")

    record(
        "manifest",
        "overlay_digests_modes_and_provenance",
        all_ok and len(entries) == 12,
        f"entries={len(entries)} bad={bad}" if not all_ok else f"verified {len(entries)} candidate files",
    )

    # Syntax checks and absence of development-tree paths in product files.
    base_env = os.environ.copy()
    bash_scripts = [
        CANDIDATE_ROOT / "tmux" / "scripts" / name
        for name in ("_integration.sh", "editor", "editor-run", "palette", "probe-pid", "spf-editor", "spf-route")
    ]
    syntax_bad: list[str] = []
    for sh_file in bash_scripts:
        r = _run(["bash", "-n", str(sh_file)], env=base_env, timeout_s=5.0)
        if r.returncode != 0:
            syntax_bad.append(f"{sh_file.name}:{r.stderr.strip()}")
    try:
        ast.parse((CANDIDATE_ROOT / "assemble-keymaps.py").read_text(encoding="utf-8"))
    except SyntaxError as exc:
        syntax_bad.append(f"assemble-keymaps.py:{exc}")

    if shutil.which("fish"):
        r_fish = _run(
            ["fish", "-n", str(CANDIDATE_ROOT / "fish" / "functions" / "palette.fish")],
            env=base_env,
            timeout_s=5.0,
        )
        if r_fish.returncode != 0:
            syntax_bad.append(f"palette.fish:{r_fish.stderr.strip()}")

    dev_refs: list[str] = []
    for entry in entries:
        p = CANDIDATE_ROOT / entry["path"]
        text = p.read_text(encoding="utf-8", errors="replace")
        if "/home/asuna/Projects/Integration" in text or "pty_expect" in text:
            dev_refs.append(entry["path"])

    record(
        "static",
        "syntax_and_no_dev_tree_refs",
        not syntax_bad and not dev_refs,
        f"syntax_bad={syntax_bad} dev_refs={dev_refs}",
    )


def _verify_negative_probes(staged_tmux_dir: Path, tmp_root: Path, env: dict[str, str], record) -> None:
    integ_sh = staged_tmux_dir / "scripts" / "_integration.sh"
    probe_pid = staged_tmux_dir / "scripts" / "probe-pid"

    def call_integ_probe(sock_arg: str, custom_env: dict[str, str], sh_path: Path = integ_sh) -> subprocess.CompletedProcess[str]:
        return _run(
            [
                "bash",
                "-c",
                '. "$1" && integration_socket_nvim_pid "$2"',
                "bash",
                str(sh_path),
                sock_arg,
            ],
            env=custom_env,
            timeout_s=6.0,
        )

    # 1. Missing socket.
    r_miss = call_integ_probe(str(tmp_root / "no-such.sock"), env)
    record(
        "probe_negative",
        "missing_socket_rejected",
        r_miss.returncode != 0 and r_miss.stdout == "",
        f"rc={r_miss.returncode} stdout={r_miss.stdout!r}",
    )

    # 2. Wrong (non-Neovim) socket and stalled unresponsive socket.
    wrong_sock = tmp_root / "wrong.sock"
    stall_sock = tmp_root / "stall.sock"
    stop_ev = threading.Event()
    held: list[socket.socket] = []

    wrong_srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    wrong_srv.bind(str(wrong_sock))
    wrong_srv.listen(4)
    wrong_srv.settimeout(0.2)

    stall_srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    stall_srv.bind(str(stall_sock))
    stall_srv.listen(4)
    stall_srv.settimeout(0.2)

    def _serve_wrong() -> None:
        while not stop_ev.is_set():
            try:
                c, _ = wrong_srv.accept()
                c.close()
            except TimeoutError:
                continue
            except OSError:
                break

    def _serve_stall() -> None:
        while not stop_ev.is_set():
            try:
                c, _ = stall_srv.accept()
                held.append(c)
            except TimeoutError:
                continue
            except OSError:
                break

    t1 = threading.Thread(target=_serve_wrong, daemon=True)
    t2 = threading.Thread(target=_serve_stall, daemon=True)
    t1.start()
    t2.start()

    try:
        r_wrong = call_integ_probe(str(wrong_sock), env)
        record(
            "probe_negative",
            "wrong_socket_rejected",
            r_wrong.returncode != 0 and r_wrong.stdout == "",
            f"rc={r_wrong.returncode} stdout={r_wrong.stdout!r}",
        )

        t0 = time.monotonic()
        r_stall = call_integ_probe(str(stall_sock), env)
        elapsed_stall = round(time.monotonic() - t0, 3)
        record(
            "probe_negative",
            "stalled_socket_bounded_timeout",
            r_stall.returncode != 0 and r_stall.stdout == "" and elapsed_stall <= 4.5,
            f"rc={r_stall.returncode} elapsed={elapsed_stall}s stdout={r_stall.stdout!r}",
        )
    finally:
        stop_ev.set()
        for c in held:
            try:
                c.close()
            except OSError:
                pass
        wrong_srv.close()
        stall_srv.close()

    # 3. Missing helper (editor-pid.lua absent beside _integration.sh & probe-pid).
    no_helper_dir = tmp_root / "no-helper"
    no_helper_dir.mkdir()
    shutil.copy2(integ_sh, no_helper_dir / "_integration.sh")
    shutil.copy2(probe_pid, no_helper_dir / "probe-pid")
    dummy_sock = tmp_root / "dummy_srv.sock"
    dummy_srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    dummy_srv.bind(str(dummy_sock))
    dummy_srv.listen(1)
    try:
        r_no_lua = call_integ_probe(str(dummy_sock), env, sh_path=no_helper_dir / "_integration.sh")
        record(
            "probe_negative",
            "missing_helper_fails_closed",
            r_no_lua.returncode != 0 and r_no_lua.stdout == "",
            f"rc={r_no_lua.returncode} stdout={r_no_lua.stdout!r}",
        )

        # 4. Missing deadline tool (`timeout` absent from PATH) fails closed.
        no_timeout_bin = tmp_root / "no-timeout-bin"
        no_timeout_bin.mkdir()
        for cmd_name in ("bash", "nvim", "dirname", "pwd"):
            found = shutil.which(cmd_name)
            if found:
                os.symlink(found, no_timeout_bin / cmd_name)
        env_no_timeout = env.copy()
        env_no_timeout["PATH"] = str(no_timeout_bin)
        r_no_to = call_integ_probe(str(dummy_sock), env_no_timeout)
        record(
            "probe_negative",
            "missing_deadline_fails_closed",
            r_no_to.returncode != 0 and r_no_to.stdout == "",
            f"rc={r_no_to.returncode} stdout={r_no_to.stdout!r}",
        )

        # 5. Malformed output (ANSI escape bytes before digits) rejected without stripping.
        ansi_bin = tmp_root / "ansi-stub-bin"
        ansi_bin.mkdir()
        for cmd_name in ("bash", "timeout", "dirname", "pwd"):
            found = shutil.which(cmd_name)
            if found:
                os.symlink(found, ansi_bin / cmd_name)
        fake_nvim = ansi_bin / "nvim"
        fake_nvim.write_text("#!/usr/bin/env bash\nprintf '\\x1b[?1049h12345\\n'\n", encoding="utf-8")
        fake_nvim.chmod(0o755)
        env_ansi = env.copy()
        env_ansi["PATH"] = str(ansi_bin)
        r_ansi = call_integ_probe(str(dummy_sock), env_ansi)
        record(
            "probe_negative",
            "malformed_ansi_output_rejected",
            r_ansi.returncode != 0 and r_ansi.stdout == "",
            f"rc={r_ansi.returncode} stdout={r_ansi.stdout!r}",
        )
    finally:
        dummy_srv.close()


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

    for tool in ("fd", "fzf", "nvim", "tmux", "timeout", "bash"):
        if shutil.which(tool) is None:
            print(f"FAIL  [infra] missing_tool: {tool}")
            return 2

    _verify_manifest_and_static(record)

    tmp_root = Path(tempfile.mkdtemp(prefix="urh-"))
    os.chmod(tmp_root, 0o700)
    tmux_sock = tmp_root / "t.s"
    tmux_started = False

    home_dir = tmp_root / "home"
    home_dir.mkdir(mode=0o700)
    staged_tmux_dir = home_dir / ".config" / "tmux"
    staged_fish_dir = home_dir / ".config" / "fish"
    shutil.copytree(CANDIDATE_ROOT / "tmux", staged_tmux_dir)
    shutil.copytree(CANDIDATE_ROOT / "fish", staged_fish_dir)

    runtime_dir = tmp_root / "rt"
    runtime_dir.mkdir(mode=0o700)

    ws_a = tmp_root / "wsA"
    ws_b = tmp_root / "wsB"
    ws_a.mkdir()
    ws_b.mkdir()
    weird_file = ws_a / "space αβγ trailing\n"
    weird_file.write_text("ude-routing-headless-payload\n", encoding="utf-8")
    expected_abs = os.path.realpath(str(weird_file))
    (ws_b / "unrelated_b.txt").write_text("sessB-only\n", encoding="utf-8")

    real_keymaps_source = Path.home() / ".config" / "tmux" / "conf" / "keymaps.conf"

    env = os.environ.copy()
    env["HOME"] = str(home_dir)
    env["TERM"] = "xterm-256color"
    env["XDG_CONFIG_HOME"] = str(home_dir / ".config")
    env["XDG_DATA_HOME"] = str(tmp_root / "xdg-data")
    env["XDG_STATE_HOME"] = str(tmp_root / "xdg-state")
    env["XDG_RUNTIME_DIR"] = str(runtime_dir)
    env["TMUX_CONF"] = str(staged_tmux_dir)
    env.pop("TMUX", None)
    env.pop("TMUX_PANE", None)
    env.pop("PALETTE_PANE", None)
    env.pop("TMUX_ORIGIN_PANE", None)
    env.pop("SUPERFILE_ORIGIN_PANE", None)

    try:
        # Assemble keymaps preimage into detached staged output only.
        # Use real read-only keymaps.conf if accessible; otherwise use an isolated
        # synthetic preimage fixture inside tmp_root (e.g. when ~/.config is unmounted).
        keymaps_out = staged_tmux_dir / "conf" / "keymaps.conf"
        asm_script = CANDIDATE_ROOT / "assemble-keymaps.py"
        if real_keymaps_source.is_file():
            asm_source = str(real_keymaps_source)
            asm_extra: list[str] = []
            asm_mode = "real_preimage"
        else:
            synth_dir = tmp_root / "synth-src" / "conf"
            synth_dir.mkdir(parents=True)
            synth_src = synth_dir / "keymaps.conf"
            synth_bytes = b"# synthetic preimage fixture\nbind r source-file ~/.config/tmux/tmux.conf\n"
            synth_src.write_bytes(synth_bytes)
            synth_src.chmod(0o644)
            synth_sha = hashlib.sha256(synth_bytes).hexdigest()
            asm_source = str(synth_src)
            asm_extra = ["--expect-sha", synth_sha]
            asm_mode = "synthetic_preimage_sandbox_fallback"

        r_chk = _run(
            [sys.executable, "-B", str(asm_script), "--source", asm_source, *asm_extra, "--check-only"],
            env=env,
        )
        r_asm = _run(
            [
                sys.executable,
                "-B",
                str(asm_script),
                "--source",
                asm_source,
                *asm_extra,
                "--staging-root",
                str(home_dir),
                "--out",
                str(keymaps_out),
            ],
            env=env,
        )
        asm_ok = (
            r_chk.returncode == 0
            and r_asm.returncode == 0
            and keymaps_out.is_file()
            and keymaps_out.read_bytes().endswith(b"source-file ~/.config/tmux/routing/keymaps-ude03.conf\n")
        )
        record(
            "assembly",
            "detached_keymaps_assembly",
            asm_ok,
            (
                f"mode={asm_mode} chk={r_chk.returncode} asm={r_asm.returncode} out={keymaps_out}"
                + ("" if asm_ok else f" chk_err={r_chk.stderr.strip()} asm_err={r_asm.stderr.strip()}")
            ),
        )

        # Negative checks on the assembled probe.
        _verify_negative_probes(staged_tmux_dir, tmp_root, env, record)

        # Start isolated private Tmux server with TERM=xterm-256color and two sessions.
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
                "sh",
            ],
            env=env,
        )
        if s_a.returncode != 0:
            raise InfraFailure(f"tmux new-session sessA failed: {s_a.stderr.strip()}")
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
            raise InfraFailure(f"tmux new-session sessB failed: {s_b.stderr.strip()}")

        # Load assembled keymaps into the isolated private tmux server and verify bindings.
        _run(["tmux", "-S", str(tmux_sock), "set-environment", "-g", "TMUX_CONF", str(staged_tmux_dir)], env=env)
        r_src = _run(["tmux", "-S", str(tmux_sock), "source-file", str(keymaps_out)], env=env)
        r_keys = _run(["tmux", "-S", str(tmux_sock), "list-keys", "-T", "prefix"], env=env)
        keys_ok = (
            r_src.returncode == 0
            and "palette" in r_keys.stdout
            and "PALETTE_PANE=#{pane_id}" in r_keys.stdout
            and "editor --create --focus --pane #{pane_id}" in r_keys.stdout
        )
        record(
            "assembly",
            "private_tmux_loads_assembled_keymaps",
            keys_ok,
            f"source_rc={r_src.returncode} keys_rc={r_keys.returncode}",
        )

        tmux_env_val = _run(
            ["tmux", "-S", str(tmux_sock), "display-message", "-p", "-t", "=sessA:", "#{socket_path},#{pid},0"],
            env=env,
        ).stdout.strip()
        if not tmux_env_val:
            raise InfraFailure("failed to resolve private tmux TMUX env value")
        env["TMUX"] = tmux_env_val

        pane_a = _run(["tmux", "display-message", "-p", "-t", "=sessA:", "#{pane_id}"], env=env).stdout.strip()
        pane_b = _run(["tmux", "display-message", "-p", "-t", "=sessB:", "#{pane_id}"], env=env).stdout.strip()

        staged_editor = staged_tmux_dir / "scripts" / "editor"
        staged_palette = staged_tmux_dir / "scripts" / "palette"

        # Launch managed Neovim recipients in sessA and sessB.
        ed_a = _run([str(staged_editor), "--create", "--session-name", "sessA", "--print-metadata"], env=env, timeout_s=10.0)
        ed_b = _run([str(staged_editor), "--create", "--session-name", "sessB", "--print-metadata"], env=env, timeout_s=10.0)
        if ed_a.returncode != 0 or ed_b.returncode != 0:
            raise InfraFailure(f"editor --create failed: ed_a={ed_a.returncode}/{ed_a.stderr.strip()} ed_b={ed_b.returncode}/{ed_b.stderr.strip()}")
        meta_a = _parse_kv(ed_a.stdout)
        meta_b = _parse_kv(ed_b.stdout)
        sock_a = meta_a.get("socket", "")
        sock_b = meta_b.get("socket", "")
        record(
            "editor",
            "two_distinct_managed_neovim_ready",
            meta_a.get("state") == "started" and meta_b.get("state") == "started" and bool(sock_a) and bool(sock_b) and sock_a != sock_b,
            f"paneA={pane_a} sockA={sock_a} pidA={meta_a.get('pid')} | paneB={pane_b} sockB={sock_b} pidB={meta_b.get('pid')}",
        )

        # Verify reuse detection via headless probe + metadata_valid and local fallback outside tmux.
        r_reuse = _run([str(staged_editor), "--dry-run", "--session-name", "sessA"], env=env)
        reuse_kv = _parse_kv(r_reuse.stdout)
        record(
            "editor",
            "headless_reuse_verified",
            r_reuse.returncode == 0
            and reuse_kv.get("action") == "reuse"
            and reuse_kv.get("state") == "reused"
            and reuse_kv.get("socket") == sock_a
            and reuse_kv.get("pid") == meta_a.get("pid"),
            f"reuse={reuse_kv}",
        )

        env_no_tmux = env.copy()
        env_no_tmux.pop("TMUX", None)
        r_local = _run([str(staged_editor), "--dry-run", "--", str(weird_file)], env=env_no_tmux)
        local_kv = _parse_kv(r_local.stdout)
        record(
            "editor",
            "local_fallback_outside_tmux",
            r_local.returncode == 0 and local_kv.get("action") == "local" and local_kv.get("files") == "1",
            f"local={local_kv}",
        )

        # Focus back on sessA shell before interactive FZF tests.
        _run(["tmux", "select-window", "-t", "=sessA:shell"], env=env)

        driver = PtyDriver()
        pty_env = env.copy()
        pty_env["PALETTE_PANE"] = pane_a

        # Escape cancellation test.
        before_a = _query_nvim_buffers(sock_a, env)
        before_b = _query_nvim_buffers(sock_b, env)
        cancel_res = driver.run(
            DriverSpec(
                command=[sys.executable, "-B", str(TTY_EXEC), str(staged_palette), "file"],
                readiness_pattern=rb"1/1",
                input_data=b"\x1b",
                expect_pattern=rb"__PALETTE_EXIT__:rc=0",
                reject_pattern=rb"palette: (?:editor failed|unknown mode|cannot|needs an interactive)",
                overall_timeout_s=8.0,
                env=pty_env,
                cwd=str(ws_a),
            )
        )
        after_cancel_a = _query_nvim_buffers(sock_a, env)
        after_cancel_b = _query_nvim_buffers(sock_b, env)
        win_cancel_a = _run(["tmux", "display-message", "-p", "-t", "=sessA:", "#{window_id}"], env=env).stdout.strip()
        record(
            "fzf",
            "escape_cancel_pty_and_no_open",
            (
                cancel_res.status == OutcomeStatus.OK
                and after_cancel_a == before_a
                and after_cancel_b == before_b
                and expected_abs not in after_cancel_a
                and win_cancel_a != meta_a.get("window_id")
            ),
            f"pty={cancel_res.status.value} elapsed={cancel_res.elapsed_s}s afterA={after_cancel_a!r} winA={win_cancel_a!r}",
        )

        # Direct selection test of spaces + Unicode + trailing-LF file.
        sel_res = driver.run(
            DriverSpec(
                command=[sys.executable, "-B", str(TTY_EXEC), str(staged_palette), "file"],
                readiness_pattern=rb"1/1",
                input_data=b"\r",
                expect_pattern=rb"__PALETTE_EXIT__:rc=0",
                reject_pattern=rb"palette: (?:editor failed|unknown mode|cannot|needs an interactive)",
                overall_timeout_s=8.0,
                env=pty_env,
                cwd=str(ws_a),
            )
        )
        bufs_a = _query_nvim_buffers(sock_a, env)
        bufs_b = _query_nvim_buffers(sock_b, env)
        cur_a = _query_nvim_current_buf(sock_a, env)
        active_win_a = _run(["tmux", "display-message", "-p", "-t", "=sessA:", "#{window_id}"], env=env).stdout.strip()
        r_reuse_post = _run([str(staged_editor), "--dry-run", "--session-name", "sessA"], env=env)
        post_kv = _parse_kv(r_reuse_post.stdout)

        record(
            "fzf",
            "select_trailing_lf_delivered_and_focused",
            (
                sel_res.status == OutcomeStatus.OK
                and cur_a == expected_abs
                and expected_abs in bufs_a
                and active_win_a == meta_a.get("window_id")
                and post_kv.get("action") == "reuse"
                and post_kv.get("pid") == meta_a.get("pid")
            ),
            (
                f"pty={sel_res.status.value} elapsed={sel_res.elapsed_s}s "
                f"curA={cur_a!r} bufsA={bufs_a!r} expected={expected_abs!r} "
                f"winA={active_win_a!r}/{meta_a.get('window_id')!r} "
                f"post_reuse={post_kv.get('action')} pid={post_kv.get('pid')}/{meta_a.get('pid')}"
            ),
        )
        record(
            "fzf",
            "sessB_isolated_no_leak",
            expected_abs not in bufs_b and bufs_b == [""],
            f"bufsB={bufs_b!r}",
        )

    except InfraFailure as exc:
        record("infra", "fixture_execution", False, str(exc))
    finally:
        if tmux_started:
            _run(["tmux", "-S", str(tmux_sock), "kill-server"], env=env, timeout_s=5.0)
        shutil.rmtree(tmp_root, ignore_errors=True)

    print("LIMITATION: Direct `palette file` route exercised; Tmux `Prefix .` popup and Superfile (`spf`) routes were NOT tested.")
    print(f"SUMMARY: {passed} passed, {failed} failed")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
