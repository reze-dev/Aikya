#!/usr/bin/env -S python3 -B
"""Isolated popup & Superfile acceptance verifier for accepted routing-headless.

Covers:
1. Exact pinned SHA-256 & mode verification of routing-headless/MANIFEST.json
   including source_sha256 provenance verification of allowlisted _integration.sh.
2. Detached assembly into a disposable HOME/XDG/private-Tmux fixture.
3. Genuine attached Tmux client tests under MultiStepPtyDriver:
   - Prefix `.` -> FZF menu readiness -> `file` -> FZF `1/1` readiness -> Escape cancel (no open).
   - Prefix `.` -> FZF menu readiness -> `file` -> FZF `1/1` readiness -> Enter selection
     of a literal spaces/Unicode/trailing-LF filename -> managed Neovim buffer & focus,
     second session unchanged.
   - Prefix `e` -> Superfile (`spf`) readiness (firstUseCheck sentinel, auto_check_update=false)
     -> native `e` -> literal unusual filename delivered to intended managed Neovim & focus,
     second session unchanged, global/caller EDITOR=nano preserved.
4. Stale managed editor and missing `editor` helper local-only fallback via `spf-editor`.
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
import time
from pathlib import Path

sys.dont_write_bytecode = True

POPUPS_DIR = Path(__file__).resolve().parent
VERIFICATION_DIR = POPUPS_DIR.parent
CORE_RELEASE_DIR = VERIFICATION_DIR.parent
CANDIDATE_ROOT = CORE_RELEASE_DIR / "routing-headless"
MANIFEST_PATH = CANDIDATE_ROOT / "MANIFEST.json"
NVIM_QUERY_LUA = CANDIDATE_ROOT / "tests" / "nvim_query.lua"

if str(POPUPS_DIR) not in sys.path:
    sys.path.insert(0, str(POPUPS_DIR))

from multi_pty import MultiPtyStatus, MultiStepPtyDriver, StepSpec  # noqa: E402

# Pinned accepted routing-headless digests & allowlisted source_sha256.
PINNED_FILES: dict[str, dict[str, str]] = {
    "assemble-keymaps.py": {
        "mode": "0755",
        "sha256": "6ea72f861ab8406f450e255b7669d819327fd8813d34f88d59d3132580fd0c19",
    },
    "tmux/routing/keymaps-ude03.conf": {
        "mode": "0644",
        "sha256": "a1bac1550986ea8f760e7a8c0aad1cfe3ca9aab26d4c9ad6ee8ce2e589cc0e20",
    },
    "fish/functions/palette.fish": {
        "mode": "0644",
        "sha256": "0c15250f08c202d9904e0890ff959702be82ee05309beccafd1e666d872bcf74",
    },
    "tmux/scripts/_integration.sh": {
        "mode": "0644",
        "sha256": "f75fb48da5f6290680e8e998e0cf5458557cb4e1d3cc79cb4bfdcbfd6b0c093f",
        "source_sha256": "e711783ba05308e0d392c6b1ec1cb3ee6126f2d739a5472d4aa163c94d7635bb",
    },
    "tmux/scripts/editor": {
        "mode": "0755",
        "sha256": "d1ee87eae13e0fcc0488b5fabcf19a0fa06a4725de4c5494421fffece0e9b4b2",
    },
    "tmux/scripts/editor-rpc.lua": {
        "mode": "0644",
        "sha256": "35eeeb49e515d368804160f9612942876a4bf3e9ae23c2fb013a2faac09d6505",
    },
    "tmux/scripts/editor-run": {
        "mode": "0755",
        "sha256": "e3e2339a6acb0ec1a295796ae9041b9d01c7d6e51503cacd294986ecc169ab94",
    },
    "tmux/scripts/palette": {
        "mode": "0755",
        "sha256": "5ba0de8cc704f15106e287449306b3f9491606326d8298eb331b3cc0601f32d5",
    },
    "tmux/scripts/spf-editor": {
        "mode": "0755",
        "sha256": "9741ed0e646f25ea5f1609cd3761a57f622e824621f59c0ca1437a3acf885cf2",
    },
    "tmux/scripts/spf-route": {
        "mode": "0755",
        "sha256": "bf7539e2158498f01287ae3ac8bfb84fb2461dddf8fda5d6652467e4c1725e92",
    },
    "tmux/scripts/editor-pid.lua": {
        "mode": "0644",
        "sha256": "f7be424fb5a0abb504e145e6f29e2fc9057d4ca6ffff04056ff2c9c53a16caa4",
    },
    "tmux/scripts/probe-pid": {
        "mode": "0755",
        "sha256": "8bf46c5327e388dbca214a91499ebdf5d8733db4cba4d6a55838812cb4715936",
    },
}


class FixtureError(RuntimeError):
    """Setup or infrastructure error distinct from product routing failure."""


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
            text=True,
            capture_output=True,
            timeout=timeout_s,
            check=False,
        )
    except subprocess.TimeoutExpired as exc:
        raise FixtureError(f"command timed out after {timeout_s}s: {cmd!r}") from exc


def _parse_kv(text: str) -> dict[str, str]:
    out: dict[str, str] = {}
    for line in text.splitlines():
        if "=" in line:
            k, v = line.split("=", 1)
            out[k.strip()] = v.strip()
    return out


def _query_nvim_buffers(sock: str, env: dict[str, str]) -> list[str]:
    res = _run(
        ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "-l", str(NVIM_QUERY_LUA), sock, "buffers"],
        env=env,
        timeout_s=5.0,
    )
    if res.returncode != 0 or not res.stdout.strip():
        raise FixtureError(f"nvim_query buffers failed on {sock}: rc={res.returncode} err={res.stderr.strip()}")
    return [str(x) for x in json.loads(res.stdout.strip())]


def _query_nvim_current_buf(sock: str, env: dict[str, str]) -> str:
    res = _run(
        ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "-l", str(NVIM_QUERY_LUA), sock, "current"],
        env=env,
        timeout_s=5.0,
    )
    if res.returncode != 0 or not res.stdout.strip():
        raise FixtureError(f"nvim_query current failed on {sock}: rc={res.returncode} err={res.stderr.strip()}")
    return str(json.loads(res.stdout.strip()))


def _verify_pinned_artifacts(record) -> None:
    if not MANIFEST_PATH.is_file() or not NVIM_QUERY_LUA.is_file():
        record("manifest", "pinned_artifacts_present", False, "MANIFEST.json or nvim_query.lua missing")
        return

    manifest = json.loads(MANIFEST_PATH.read_text(encoding="utf-8"))
    manifest_map = {e["path"]: e for e in manifest.get("files", [])}
    bad: list[str] = []

    if set(manifest_map) != set(PINNED_FILES):
        bad.append(f"key_mismatch:{sorted(manifest_map)}!={sorted(PINNED_FILES)}")

    for rel, pinned in PINNED_FILES.items():
        path = CANDIDATE_ROOT / rel
        if path.is_symlink() or not path.is_file():
            bad.append(f"{rel}:missing_or_symlink")
            continue
        mode = f"{stat.S_IMODE(path.stat().st_mode):04o}"
        digest = _sha256(path)
        m_entry = manifest_map.get(rel, {})
        if mode != pinned["mode"] or digest != pinned["sha256"]:
            bad.append(f"{rel}:actual({mode},{digest[:12]})!=pinned({pinned['mode']},{pinned['sha256'][:12]})")
        if m_entry.get("mode") != pinned["mode"] or m_entry.get("sha256") != pinned["sha256"]:
            bad.append(f"{rel}:manifest_mismatch")
        if "source_sha256" in pinned:
            src_rel = m_entry.get("source", "")
            src_path = CORE_RELEASE_DIR / src_rel
            if m_entry.get("source_sha256") != pinned["source_sha256"]:
                bad.append(f"{rel}:manifest_source_sha_mismatch")
            elif not src_path.is_file() or _sha256(src_path) != pinned["source_sha256"]:
                bad.append(f"{rel}:actual_source_sha_mismatch")

    record(
        "manifest",
        "pinned_routing_headless_and_source_sha256",
        not bad,
        f"verified {len(PINNED_FILES)} files + source_sha256" if not bad else f"bad={bad}",
    )


def _tmux_has_descendant(ancestor_pid: int, target_comm: str) -> bool:
    """Return True if any /proc/<pid> with comm==target_comm descends from ancestor_pid."""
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


def _window_count(tmux_sock: Path, session: str, env: dict[str, str]) -> int:
    r = _run(["tmux", "-S", str(tmux_sock), "list-windows", "-t", f"={session}"], env=env)
    if r.returncode != 0:
        return -1
    return len([ln for ln in r.stdout.splitlines() if ln.strip()])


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

    for tool in ("tmux", "nvim", "fzf", "fd", "spf", "timeout", "bash"):
        if shutil.which(tool) is None:
            print(f"FAIL  [infra] missing_tool: {tool}")
            return 2

    _verify_pinned_artifacts(record)

    real_keymaps_src = Path.home() / ".config" / "tmux" / "conf" / "keymaps.conf"
    real_spf_cfg = Path.home() / ".config" / "superfile" / "config.toml"

    tmp_root = Path(tempfile.mkdtemp(prefix="urp-"))
    os.chmod(tmp_root, 0o700)
    tmux_sock = tmp_root / "t.s"
    tmux_started = False

    home_dir = tmp_root / "home"
    home_dir.mkdir(mode=0o700)
    staged_tmux_dir = home_dir / ".config" / "tmux"
    staged_fish_dir = home_dir / ".config" / "fish"
    shutil.copytree(CANDIDATE_ROOT / "tmux", staged_tmux_dir)
    shutil.copytree(CANDIDATE_ROOT / "fish", staged_fish_dir)

    xdg_cfg = home_dir / ".config"
    xdg_data = tmp_root / "xdg-data"
    xdg_state = tmp_root / "xdg-state"
    xdg_cache = tmp_root / "xdg-cache"
    runtime_dir = tmp_root / "rt"
    for d in (xdg_data, xdg_state, xdg_cache, runtime_dir):
        d.mkdir(mode=0o700)

    ws_a = tmp_root / "wsA"
    ws_b = tmp_root / "wsB"
    ws_a.mkdir()
    ws_b.mkdir()
    fzf_weird = ws_a / "space αβγ trailing\n"
    fzf_weird.write_text("fzf-popup-payload\n", encoding="utf-8")
    fzf_expected = os.path.realpath(str(fzf_weird))
    (ws_b / "sessb_only.txt").write_text("sessB-only\n", encoding="utf-8")

    env = os.environ.copy()
    env["HOME"] = str(home_dir)
    env["TERM"] = "xterm-256color"
    env["EDITOR"] = "nano"
    env["XDG_CONFIG_HOME"] = str(xdg_cfg)
    env["XDG_DATA_HOME"] = str(xdg_data)
    env["XDG_STATE_HOME"] = str(xdg_state)
    env["XDG_CACHE_HOME"] = str(xdg_cache)
    env["XDG_RUNTIME_DIR"] = str(runtime_dir)
    env["TMUX_CONF"] = str(staged_tmux_dir)
    env.pop("TMUX", None)
    env.pop("TMUX_PANE", None)
    env.pop("PALETTE_PANE", None)
    env.pop("TMUX_ORIGIN_PANE", None)
    env.pop("SUPERFILE_ORIGIN_PANE", None)

    driver = MultiStepPtyDriver()

    # Configure isolated Superfile fixture with firstUseCheck sentinel & auto_check_update=false.
    spf_cfg_dir = xdg_cfg / "superfile"
    spf_data_dir = xdg_data / "superfile"
    spf_cfg_dir.mkdir(parents=True, mode=0o700)
    spf_data_dir.mkdir(parents=True, mode=0o700)
    (spf_data_dir / "firstUseCheck").write_text("checked\n", encoding="utf-8")

    spf_cfg_out = spf_cfg_dir / "config.toml"
    if real_spf_cfg.is_file():
        raw_cfg = real_spf_cfg.read_text(encoding="utf-8")
        spf_mode = "real_superfile_config_copy"
    else:
        boot_res = driver.run(
            ["spf", "--fix-config-file"],
            [StepSpec("spf_cfg_boot", wait_pattern=r"space αβγ|wsA|superfile", send_bytes=b"q")],
            overall_timeout_s=6.0,
            env=env,
            cwd=str(ws_a),
        )
        if boot_res.status != MultiPtyStatus.OK or not spf_cfg_out.is_file():
            raise FixtureError(
                f"failed to generate v1.6.1 superfile config: {boot_res.status.value} {boot_res.detail}"
            )
        raw_cfg = spf_cfg_out.read_text(encoding="utf-8")
        spf_mode = "generated_v161_superfile_config_sandbox"

    lines = []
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

    spf_cfg_text = spf_cfg_out.read_text(encoding="utf-8")
    record(
        "fixture",
        "superfile_sentinel_and_update_disabled",
        (spf_data_dir / "firstUseCheck").is_file()
        and "auto_check_update = false" in spf_cfg_text
        and 'editor = ""' in spf_cfg_text,
        f"mode={spf_mode}",
    )

    try:
        # Assemble keymaps preimage into detached staged output.
        keymaps_out = staged_tmux_dir / "conf" / "keymaps.conf"
        asm_script = CANDIDATE_ROOT / "assemble-keymaps.py"
        if real_keymaps_src.is_file():
            asm_src = str(real_keymaps_src)
            asm_extra: list[str] = []
            asm_mode = "real_preimage"
        else:
            synth_dir = tmp_root / "synth-src" / "conf"
            synth_dir.mkdir(parents=True)
            synth_file = synth_dir / "keymaps.conf"
            synth_bytes = b"# synthetic preimage fixture\nbind r source-file ~/.config/tmux/tmux.conf\n"
            synth_file.write_bytes(synth_bytes)
            synth_file.chmod(0o644)
            asm_src = str(synth_file)
            asm_extra = ["--expect-sha", hashlib.sha256(synth_bytes).hexdigest()]
            asm_mode = "synthetic_preimage_sandbox"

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
        record(
            "fixture",
            "keymaps_assembly",
            r_asm.returncode == 0 and keymaps_out.is_file(),
            f"mode={asm_mode} rc={r_asm.returncode}",
        )

        # Start private Tmux server with sessA and sessB.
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
            raise FixtureError(f"tmux sessA failed: {s_a.stderr.strip()}")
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
            raise FixtureError(f"tmux sessB failed: {s_b.stderr.strip()}")

        _run(["tmux", "-S", str(tmux_sock), "set-environment", "-g", "TMUX_CONF", str(staged_tmux_dir)], env=env)
        _run(["tmux", "-S", str(tmux_sock), "set-environment", "-g", "EDITOR", "nano"], env=env)
        r_src = _run(["tmux", "-S", str(tmux_sock), "source-file", str(keymaps_out)], env=env)
        if r_src.returncode != 0:
            raise FixtureError(f"tmux source-file failed: {r_src.stderr.strip()}")

        tmux_env = _run(
            ["tmux", "-S", str(tmux_sock), "display-message", "-p", "-t", "=sessA:", "#{socket_path},#{pid},0"],
            env=env,
        ).stdout.strip()
        if not tmux_env:
            raise FixtureError("failed to resolve private tmux TMUX env")
        env["TMUX"] = tmux_env
        tmux_server_pid = int(tmux_env.split(",")[1])

        pane_a = _run(["tmux", "display-message", "-p", "-t", "=sessA:", "#{pane_id}"], env=env).stdout.strip()
        pane_b = _run(["tmux", "display-message", "-p", "-t", "=sessB:", "#{pane_id}"], env=env).stdout.strip()

        staged_editor = staged_tmux_dir / "scripts" / "editor"
        staged_spf_editor = staged_tmux_dir / "scripts" / "spf-editor"

        ed_a = _run([str(staged_editor), "--create", "--session-name", "sessA", "--print-metadata"], env=env, timeout_s=10.0)
        ed_b = _run([str(staged_editor), "--create", "--session-name", "sessB", "--print-metadata"], env=env, timeout_s=10.0)
        if ed_a.returncode != 0 or ed_b.returncode != 0:
            raise FixtureError(f"editor --create failed: ed_a={ed_a.returncode} ed_b={ed_b.returncode}")
        meta_a = _parse_kv(ed_a.stdout)
        meta_b = _parse_kv(ed_b.stdout)
        sock_a = meta_a["socket"]
        sock_b = meta_b["socket"]
        win_a_edit = meta_a["window_id"]

        _run(["tmux", "-S", str(tmux_sock), "select-window", "-t", "=sessA:shell"], env=env)
        win_a_shell = _active_window_id(tmux_sock, "sessA", env)

        record(
            "fixture",
            "private_tmux_and_two_managed_neovim",
            sock_a != sock_b and win_a_shell != win_a_edit,
            f"paneA={pane_a} winShell={win_a_shell} winEdit={win_a_edit} paneB={pane_b}",
        )

        attach_cmd = ["tmux", "-S", str(tmux_sock), "attach-session", "-t", "=sessA"]

        # 1. Genuine attached client: Prefix `.` -> menu -> file -> Escape cancel -> detach.
        cancel_res = driver.run(
            attach_cmd,
            [
                StepSpec("attached_sessA", wait_pattern=r"__SESSA_READY__", send_bytes=b"\x02."),
                StepSpec("fzf_menu_ready", wait_pattern=r"palette[\s\S]*8/8", send_bytes=b"\r"),
                StepSpec("fzf_file_ready", wait_pattern=r"file[\s\S]*1/1", send_bytes=b"\x1b"),
                StepSpec("popup_closed", wait_pattern=r"__SESSA_READY__", send_bytes=b"\x02d"),
            ],
            overall_timeout_s=12.0,
            env=env,
        )
        bufs_a_cancel = _query_nvim_buffers(sock_a, env)
        bufs_b_cancel = _query_nvim_buffers(sock_b, env)
        win_after_cancel = _active_window_id(tmux_sock, "sessA", env)
        record(
            "fzf_popup",
            "prefix_dot_menu_file_escape_cancel",
            (
                cancel_res.status == MultiPtyStatus.OK
                and bufs_a_cancel == [""]
                and bufs_b_cancel == [""]
                and win_after_cancel == win_a_shell
            ),
            (
                f"status={cancel_res.status.value} failed_step={cancel_res.failed_step} "
                f"elapsed={cancel_res.elapsed_s}s bufsA={bufs_a_cancel!r} winA={win_after_cancel!r}"
                + ("" if cancel_res.status == MultiPtyStatus.OK else f" diag={cancel_res.diagnostic_output!r}")
            ),
        )

        # 2. Genuine attached client: Prefix `.` -> menu -> file -> Enter selection -> detach.
        sel_res = driver.run(
            attach_cmd,
            [
                StepSpec("attached_sessA", wait_pattern=r"__SESSA_READY__", send_bytes=b"\x02."),
                StepSpec("fzf_menu_ready", wait_pattern=r"palette[\s\S]*8/8", send_bytes=b"\r"),
                StepSpec("fzf_file_ready", wait_pattern=r"file[\s\S]*1/1", send_bytes=b"\r"),
                StepSpec(
                    "routed_and_focused",
                    wait_predicate=lambda: (
                        _active_window_id(tmux_sock, "sessA", env) == win_a_edit
                        and _query_nvim_current_buf(sock_a, env) == fzf_expected
                    ),
                    send_bytes=b"",
                ),
                StepSpec(
                    "popup_closed_edit_visible",
                    wait_pattern=r"1:edit\*|1,1\s+All",
                    wait_predicate=lambda: not _tmux_has_descendant(tmux_server_pid, "palette"),
                    send_bytes=b"\x02d",
                ),
            ],
            overall_timeout_s=12.0,
            env=env,
        )
        cur_a_fzf = _query_nvim_current_buf(sock_a, env)
        bufs_b_fzf = _query_nvim_buffers(sock_b, env)
        win_after_fzf = _active_window_id(tmux_sock, "sessA", env)
        record(
            "fzf_popup",
            "prefix_dot_menu_file_select_trailing_lf",
            (
                sel_res.status == MultiPtyStatus.OK
                and cur_a_fzf == fzf_expected
                and win_after_fzf == win_a_edit
                and bufs_b_fzf == [""]
            ),
            (
                f"status={sel_res.status.value} failed_step={sel_res.failed_step} "
                f"elapsed={sel_res.elapsed_s}s curA={cur_a_fzf!r} winA={win_after_fzf!r} bufsB={bufs_b_fzf!r}"
                + ("" if sel_res.status == MultiPtyStatus.OK else f" diag={sel_res.diagnostic_output!r}")
            ),
        )

        # Create a distinct unusual file sorting first (`00-`) for Superfile native `e` and refocus shell.
        spf_weird = ws_a / "00-spf αβγ; 'semi' trailing\n"
        spf_weird.write_text("superfile-popup-payload\n", encoding="utf-8")
        spf_expected = os.path.realpath(str(spf_weird))
        _run(["tmux", "-S", str(tmux_sock), "select-window", "-t", "=sessA:shell"], env=env)

        # 3. Genuine attached client: Prefix `e` -> Superfile readiness -> native `e` -> quit -> detach.
        spf_res = driver.run(
            attach_cmd,
            [
                StepSpec("attached_sessA", wait_pattern=r"__SESSA_READY__", send_bytes=b"\x02e"),
                StepSpec("superfile_ready", wait_pattern=r"00-spf αβγ", send_bytes=b"e"),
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
                    wait_pattern=r"1:edit\*|1,1\s+All",
                    wait_predicate=lambda: (
                        not _tmux_has_descendant(tmux_server_pid, "spf")
                        and not _tmux_has_descendant(tmux_server_pid, "spf-route")
                    ),
                    send_bytes=b"\x02d",
                ),
            ],
            overall_timeout_s=12.0,
            env=env,
        )
        cur_a_spf = _query_nvim_current_buf(sock_a, env)
        bufs_b_spf = _query_nvim_buffers(sock_b, env)
        win_after_spf = _active_window_id(tmux_sock, "sessA", env)
        no_welcome = "Thank you again for using superfile" not in spf_res.diagnostic_output

        # Check global Tmux EDITOR and sessA shell EDITOR remain `nano`.
        global_ed = _run(["tmux", "-S", str(tmux_sock), "show-environment", "-g", "EDITOR"], env=env).stdout.strip()
        pane_ed = _run(
            ["tmux", "-S", str(tmux_sock), "display-message", "-p", "-t", pane_a, "#{pane_current_command}"],
            env=env,
        ).stdout.strip()
        _run(["tmux", "-S", str(tmux_sock), "send-keys", "-t", pane_a, "printf '__ED=%s__\\n' \"$EDITOR\"", "Enter"], env=env)
        shell_ed_ok = False
        ed_deadline = time.monotonic() + 2.0
        while time.monotonic() < ed_deadline:
            cap_r = _run(["tmux", "-S", str(tmux_sock), "capture-pane", "-p", "-t", pane_a], env=env)
            if "__ED=nano__" in cap_r.stdout:
                shell_ed_ok = True
                break
            time.sleep(0.05)

        record(
            "superfile_popup",
            "prefix_e_native_e_literal_delivery_and_env_scope",
            (
                spf_res.status == MultiPtyStatus.OK
                and no_welcome
                and cur_a_spf == spf_expected
                and win_after_spf == win_a_edit
                and bufs_b_spf == [""]
                and global_ed == "EDITOR=nano"
                and shell_ed_ok
            ),
            (
                f"status={spf_res.status.value} failed_step={spf_res.failed_step} no_welcome={no_welcome} "
                f"curA={cur_a_spf!r} winA={win_after_spf!r} bufsB={bufs_b_spf!r} "
                f"global_ed={global_ed!r} pane_cmd={pane_ed!r} shell_ed_ok={shell_ed_ok}"
                + ("" if spf_res.status == MultiPtyStatus.OK else f" diag={spf_res.diagnostic_output!r}")
            ),
        )

        # 4. Stale managed editor fallback via spf-editor (kill sessB Neovim -> local nvim only).
        pid_b = int(meta_b["pid"])
        try:
            os.kill(pid_b, 9)
        except OSError:
            pass
        stale_env = env.copy()
        stale_env["SUPERFILE_ORIGIN_PANE"] = pane_b
        stale_target = ws_b / "sessb_only.txt"
        stale_res = driver.run(
            [str(staged_spf_editor), str(stale_target)],
            [
                StepSpec("local_nvim_opened", wait_pattern=r"sessb_only\.txt", send_bytes=b"\x1b:qa!\r"),
            ],
            overall_timeout_s=8.0,
            env=stale_env,
        )
        win_count_b_stale = _window_count(tmux_sock, "sessB", env)
        record(
            "fallback",
            "spf_editor_stale_editor_local_only",
            stale_res.status == MultiPtyStatus.OK and win_count_b_stale == 1,
            f"status={stale_res.status.value} rc={stale_res.returncode} sessB_windows={win_count_b_stale}",
        )

        # 5. Missing `editor` helper fallback via spf-editor (remove scripts/editor in copy).
        no_ed_dir = tmp_root / "no-editor-conf"
        shutil.copytree(staged_tmux_dir, no_ed_dir)
        (no_ed_dir / "scripts" / "editor").unlink()
        miss_env = stale_env.copy()
        miss_env["TMUX_CONF"] = str(no_ed_dir)
        miss_res = driver.run(
            [str(no_ed_dir / "scripts" / "spf-editor"), str(stale_target)],
            [
                StepSpec("local_nvim_opened", wait_pattern=r"sessb_only\.txt", send_bytes=b"\x1b:qa!\r"),
            ],
            overall_timeout_s=8.0,
            env=miss_env,
        )
        win_count_b_miss = _window_count(tmux_sock, "sessB", env)
        record(
            "fallback",
            "spf_editor_missing_helper_local_only",
            miss_res.status == MultiPtyStatus.OK and win_count_b_miss == 1,
            f"status={miss_res.status.value} rc={miss_res.returncode} sessB_windows={win_count_b_miss}",
        )

    except FixtureError as exc:
        record("infra", "fixture_setup", False, str(exc))
    finally:
        if tmux_started:
            _run(["tmux", "-S", str(tmux_sock), "kill-server"], env=env, timeout_s=5.0)
        shutil.rmtree(tmp_root, ignore_errors=True)

    print(f"SUMMARY: {passed} passed, {failed} failed")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
