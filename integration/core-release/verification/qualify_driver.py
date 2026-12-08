#!/usr/bin/env -S python3 -B
"""Executable qualification suite for the independent PTY interactive driver."""

from __future__ import annotations

import os
import sys
import tempfile
import time
from pathlib import Path

sys.dont_write_bytecode = True

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

from pty_driver import DriverSpec, OutcomeStatus, PtyDriver  # noqa: E402

CHILD_SCRIPT = str(HERE / "synthetic_child.py")


def _child_cmd(mode: str, *extra: str) -> list[str]:
    return [sys.executable, "-B", CHILD_SCRIPT, "--mode", mode, *extra]


def _pid_exists(pid: int) -> bool:
    stat_path = Path(f"/proc/{pid}/stat")
    if stat_path.exists():
        try:
            stat_text = stat_path.read_text(encoding="utf-8", errors="replace")
            rparen = stat_text.rfind(")")
            if rparen != -1:
                state = stat_text[rparen + 2 : rparen + 3]
                if state in ("Z", "X"):
                    return False
        except OSError:
            return False
    try:
        os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False
    except PermissionError:
        return True


def main() -> int:
    driver = PtyDriver()
    passed = 0
    failed = 0

    def record(name: str, ok: bool, info: str) -> None:
        nonlocal passed, failed
        tag = "PASS" if ok else "FAIL"
        print(f"{tag}  {name}: {info}")
        if ok:
            passed += 1
        else:
            failed += 1

    # 1. Known-good deterministic child proves readiness gating, input delivery, and outcome.
    r1 = driver.run(
        DriverSpec(
            command=_child_cmd("known_good"),
            readiness_pattern=r"READY:SYNTH_V1",
            input_data="PING_TOKEN_42\n",
            expect_pattern=r"OUTCOME:PONG_TOKEN_42",
            overall_timeout_s=2.0,
        )
    )
    record(
        "known_good_interactive",
        (
            r1.status == OutcomeStatus.OK
            and r1.readiness_seen
            and r1.input_sent
            and r1.matched_outcome == "OUTCOME:PONG_TOKEN_42"
            and r1.returncode == 0
        ),
        f"status={r1.status.value} rc={r1.returncode} elapsed={r1.elapsed_s}s",
    )

    # 2a. Deliberately wrong outcome (output mismatch) is separated from infra failures.
    r2a = driver.run(
        DriverSpec(
            command=_child_cmd("wrong_outcome"),
            readiness_pattern=r"READY:SYNTH_V1",
            input_data="PING_TOKEN_42\n",
            expect_pattern=r"OUTCOME:PONG_TOKEN_42",
            reject_pattern=r"OUTCOME:CORRUPT:",
            overall_timeout_s=2.0,
        )
    )
    record(
        "wrong_outcome_distinguished",
        (
            r2a.status == OutcomeStatus.UNEXPECTED_OUTCOME
            and r2a.readiness_seen
            and r2a.input_sent
            and r2a.phase == "outcome"
        ),
        f"status={r2a.status.value} phase={r2a.phase} detail={r2a.detail!r}",
    )

    # 2b. Unexpected non-zero exit after matching text is also UNEXPECTED_OUTCOME.
    r2b = driver.run(
        DriverSpec(
            command=_child_cmd("wrong_exit"),
            readiness_pattern=r"READY:SYNTH_V1",
            input_data="PING_TOKEN_42\n",
            expect_pattern=r"OUTCOME:PONG_TOKEN_42",
            expected_returncode=0,
            overall_timeout_s=2.0,
        )
    )
    record(
        "wrong_exit_distinguished",
        (
            r2b.status == OutcomeStatus.UNEXPECTED_OUTCOME
            and r2b.readiness_seen
            and r2b.input_sent
            and r2b.phase == "exit"
            and r2b.returncode == 7
        ),
        f"status={r2b.status.value} phase={r2b.phase} rc={r2b.returncode}",
    )

    # 3. Missing readiness marker when child exits without emitting readiness.
    r3 = driver.run(
        DriverSpec(
            command=_child_cmd("missing_readiness"),
            readiness_pattern=r"READY:SYNTH_V1",
            input_data="PING_TOKEN_42\n",
            expect_pattern=r"OUTCOME:PONG_TOKEN_42",
            overall_timeout_s=2.0,
        )
    )
    record(
        "missing_readiness_distinguished",
        (
            r3.status == OutcomeStatus.MISSING_READINESS
            and not r3.readiness_seen
            and not r3.input_sent
            and r3.phase == "readiness"
        ),
        f"status={r3.status.value} phase={r3.phase} rc={r3.returncode}",
    )

    # 4. Child startup error when binary does not exist.
    r4 = driver.run(
        DriverSpec(
            command=["/nonexistent/ude_verify_missing_binary"],
            readiness_pattern=r"READY:SYNTH_V1",
            input_data="PING_TOKEN_42\n",
            expect_pattern=r"OUTCOME:PONG_TOKEN_42",
            overall_timeout_s=2.0,
        )
    )
    record(
        "child_startup_error_distinguished",
        (
            r4.status == OutcomeStatus.CHILD_STARTUP_ERROR
            and not r4.readiness_seen
            and not r4.input_sent
            and r4.elapsed_s < 0.5
        ),
        f"status={r4.status.value} elapsed={r4.elapsed_s}s detail={r4.detail!r}",
    )

    # 5a. Monotonic overall deadline timeout while waiting for readiness.
    r5a = driver.run(
        DriverSpec(
            command=_child_cmd("hang_before_readiness", "--hang-seconds", "10"),
            readiness_pattern=r"READY:SYNTH_V1",
            input_data="PING_TOKEN_42\n",
            expect_pattern=r"OUTCOME:PONG_TOKEN_42",
            overall_timeout_s=0.3,
        )
    )
    record(
        "timeout_before_readiness",
        (
            r5a.status == OutcomeStatus.TIMEOUT
            and r5a.phase == "readiness"
            and not r5a.readiness_seen
            and not r5a.input_sent
            and 0.25 <= r5a.elapsed_s < 1.5
        ),
        f"status={r5a.status.value} phase={r5a.phase} elapsed={r5a.elapsed_s}s",
    )

    # 5b. Monotonic overall deadline timeout waiting for outcome after readiness + input.
    r5b = driver.run(
        DriverSpec(
            command=_child_cmd("hang_after_readiness", "--hang-seconds", "10"),
            readiness_pattern=r"READY:SYNTH_V1",
            input_data="PING_TOKEN_42\n",
            expect_pattern=r"OUTCOME:PONG_TOKEN_42",
            overall_timeout_s=0.35,
        )
    )
    record(
        "timeout_after_readiness",
        (
            r5b.status == OutcomeStatus.TIMEOUT
            and r5b.phase == "outcome"
            and r5b.readiness_seen
            and r5b.input_sent
            and 0.25 <= r5b.elapsed_s < 1.5
        ),
        f"status={r5b.status.value} phase={r5b.phase} elapsed={r5b.elapsed_s}s",
    )

    # 6. Owned child + grandchild cleanup on timeout (without affecting parent runner).
    with tempfile.TemporaryDirectory(prefix="ude-verify-pgid-") as tmpdir:
        pid_file = os.path.join(tmpdir, "pids.txt")
        r6 = driver.run(
            DriverSpec(
                command=_child_cmd(
                    "spawn_grandchild_and_hang",
                    "--hang-seconds",
                    "10",
                    "--pid-file",
                    pid_file,
                ),
                readiness_pattern=r"READY:SYNTH_V1",
                input_data="PING_TOKEN_42\n",
                expect_pattern=r"OUTCOME:PONG_TOKEN_42",
                overall_timeout_s=0.4,
            )
        )
        time.sleep(0.05)
        pids_ok = False
        pid_info = "pid file missing"
        if os.path.exists(pid_file):
            raw_pids = Path(pid_file).read_text(encoding="utf-8").strip().split(",")
            child_pid, grand_pid = int(raw_pids[0]), int(raw_pids[1])
            child_alive = _pid_exists(child_pid)
            grand_alive = _pid_exists(grand_pid)
            self_alive = _pid_exists(os.getpid())
            pids_ok = (not child_alive) and (not grand_alive) and self_alive
            pid_info = (
                f"child_pid={child_pid}(alive={child_alive}) "
                f"grand_pid={grand_pid}(alive={grand_alive}) self_alive={self_alive}"
            )
        record(
            "owned_process_group_cleanup",
            r6.status == OutcomeStatus.TIMEOUT and pids_ok,
            f"status={r6.status.value} {pid_info}",
        )

    # 7. Bounded and sanitized diagnostic output on noisy ANSI/control child.
    r7 = driver.run(
        DriverSpec(
            command=_child_cmd("noisy_ansi_good"),
            readiness_pattern=r"READY:SYNTH_V1",
            input_data="PING_TOKEN_42\n",
            expect_pattern=r"OUTCOME:PONG_TOKEN_42",
            overall_timeout_s=2.0,
            max_diagnostic_chars=600,
        )
    )
    diag = r7.diagnostic_output
    diag_safe = (
        len(diag) <= 600
        and "\x1b" not in diag
        and "\x00" not in diag
        and "\x07" not in diag
        and "OUTCOME:PONG_TOKEN_42" in diag
    )
    record(
        "bounded_sanitized_diagnostics",
        r7.status == OutcomeStatus.OK and diag_safe,
        f"status={r7.status.value} diag_len={len(diag)}",
    )

    print(f"SUMMARY: {passed} passed, {failed} failed")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
