#!/usr/bin/env python3
"""Independent interactive PTY driver using Python standard library only.

Designed for deterministic qualification of readiness-gated interactive workflows
with a single monotonic overall deadline, strict phase/outcome classification,
owned-process-group cleanup, and bounded sanitized diagnostics.
"""

from __future__ import annotations

import errno
import os
import pty
import re
import selectors
import signal
import subprocess
import time
from dataclasses import dataclass
from enum import Enum
from typing import Mapping, Sequence


class OutcomeStatus(str, Enum):
    """Distinct terminal classifications for a driver run."""

    OK = "ok"
    UNEXPECTED_OUTCOME = "unexpected_outcome"
    MISSING_READINESS = "missing_readiness"
    CHILD_STARTUP_ERROR = "child_startup_error"
    TIMEOUT = "timeout"


@dataclass(frozen=True)
class DriverSpec:
    """Parameters for a single readiness -> input -> outcome interaction."""

    command: Sequence[str]
    readiness_pattern: str | bytes
    input_data: str | bytes
    expect_pattern: str | bytes
    overall_timeout_s: float = 5.0
    reject_pattern: str | bytes | None = None
    expected_returncode: int | None = 0
    env: Mapping[str, str] | None = None
    cwd: str | None = None
    max_capture_bytes: int = 65536
    max_diagnostic_chars: int = 1500


@dataclass(frozen=True)
class DriverResult:
    """Structured result from running DriverSpec."""

    status: OutcomeStatus
    phase: str
    detail: str
    returncode: int | None
    elapsed_s: float
    readiness_seen: bool
    input_sent: bool
    matched_outcome: str | None
    diagnostic_output: str
    output_truncated: bool


_ANSI_CSI_RE = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
_ANSI_OSC_RE = re.compile(r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)")


def sanitize_diagnostic_text(raw: bytes, max_chars: int = 1500) -> str:
    """Decode, escape unsafe control characters, and bound diagnostic text."""
    text = raw.decode("utf-8", errors="replace")
    text = _ANSI_OSC_RE.sub("", text)
    text = _ANSI_CSI_RE.sub("", text)

    cleaned_chars: list[str] = []
    for ch in text:
        code = ord(ch)
        if ch in ("\n", "\t"):
            cleaned_chars.append(ch)
        elif ch == "\r":
            continue
        elif code < 0x20 or code == 0x7F:
            cleaned_chars.append(f"\\x{code:02x}")
        else:
            cleaned_chars.append(ch)

    cleaned = "".join(cleaned_chars)
    if len(cleaned) > max_chars:
        prefix = "...[truncated]\n"
        keep = max(0, max_chars - len(prefix))
        cleaned = prefix + cleaned[-keep:]
    return cleaned


def _compile_bytes_pattern(pattern: str | bytes) -> re.Pattern[bytes]:
    raw = pattern.encode("utf-8") if isinstance(pattern, str) else pattern
    return re.compile(raw)


def _stop_owned_process_group(proc: subprocess.Popen[bytes]) -> None:
    """Terminate only the driver-owned child process group cleanly."""
    if proc.poll() is not None:
        return

    pid = proc.pid
    use_pgid = False
    try:
        use_pgid = os.getpgid(pid) == pid
    except OSError:
        use_pgid = False

    try:
        if use_pgid:
            os.killpg(pid, signal.SIGTERM)
        else:
            proc.terminate()
    except OSError:
        pass

    try:
        proc.wait(timeout=0.25)
    except subprocess.TimeoutExpired:
        pass

    # Escalate to SIGKILL if leader or any member of the owned process group remains.
    try:
        if use_pgid:
            os.killpg(pid, signal.SIGKILL)
        elif proc.poll() is None:
            proc.kill()
    except OSError:
        pass

    try:
        proc.wait(timeout=1.0)
    except subprocess.TimeoutExpired:
        pass


class PtyDriver:
    """Executes one interactive PTY session under a single monotonic deadline."""

    def run(self, spec: DriverSpec) -> DriverResult:
        start = time.monotonic()
        if spec.overall_timeout_s <= 0:
            raise ValueError("overall_timeout_s must be positive")
        if not spec.command:
            return DriverResult(
                status=OutcomeStatus.CHILD_STARTUP_ERROR,
                phase="startup",
                detail="empty command",
                returncode=None,
                elapsed_s=0.0,
                readiness_seen=False,
                input_sent=False,
                matched_outcome=None,
                diagnostic_output="",
                output_truncated=False,
            )

        deadline = start + spec.overall_timeout_s
        readiness_re = _compile_bytes_pattern(spec.readiness_pattern)
        expect_re = _compile_bytes_pattern(spec.expect_pattern)
        reject_re = (
            _compile_bytes_pattern(spec.reject_pattern)
            if spec.reject_pattern is not None
            else None
        )
        input_bytes = (
            spec.input_data.encode("utf-8")
            if isinstance(spec.input_data, str)
            else spec.input_data
        )

        master_fd: int | None = None
        slave_fd: int | None = None
        proc: subprocess.Popen[bytes] | None = None
        sel = selectors.DefaultSelector()

        buf = bytearray()
        truncated = False
        scan_pos = 0
        pty_eof = False
        readiness_seen = False
        input_sent = False
        matched_outcome: str | None = None

        def append_chunk(chunk: bytes) -> None:
            nonlocal truncated, scan_pos
            buf.extend(chunk)
            if len(buf) > spec.max_capture_bytes:
                excess = len(buf) - spec.max_capture_bytes
                del buf[:excess]
                scan_pos = max(0, scan_pos - excess)
                truncated = True

        def drain_readable() -> None:
            nonlocal pty_eof
            if master_fd is None or pty_eof:
                return
            total_read = 0
            while total_read < 65536 and time.monotonic() < deadline:
                try:
                    chunk = os.read(master_fd, 4096)
                except BlockingIOError:
                    break
                except OSError as exc:
                    if exc.errno in (errno.EIO, errno.EBADF):
                        pty_eof = True
                        break
                    raise
                if not chunk:
                    pty_eof = True
                    break
                append_chunk(chunk)
                total_read += len(chunk)

        def make_result(
            status: OutcomeStatus,
            phase: str,
            detail: str,
            returncode: int | None,
        ) -> DriverResult:
            return DriverResult(
                status=status,
                phase=phase,
                detail=detail,
                returncode=returncode,
                elapsed_s=round(time.monotonic() - start, 6),
                readiness_seen=readiness_seen,
                input_sent=input_sent,
                matched_outcome=matched_outcome,
                diagnostic_output=sanitize_diagnostic_text(
                    bytes(buf), max_chars=spec.max_diagnostic_chars
                ),
                output_truncated=truncated,
            )

        try:
            master_fd, slave_fd = pty.openpty()
            os.set_blocking(master_fd, False)

            try:
                proc = subprocess.Popen(
                    list(spec.command),
                    stdin=slave_fd,
                    stdout=slave_fd,
                    stderr=slave_fd,
                    close_fds=True,
                    start_new_session=True,
                    env=dict(spec.env) if spec.env is not None else None,
                    cwd=spec.cwd,
                )
            except (OSError, subprocess.SubprocessError, ValueError) as exc:
                return make_result(
                    OutcomeStatus.CHILD_STARTUP_ERROR,
                    "startup",
                    f"failed to start child: {type(exc).__name__}: {exc}",
                    None,
                )
            finally:
                if slave_fd is not None:
                    os.close(slave_fd)
                    slave_fd = None

            sel.register(master_fd, selectors.EVENT_READ)

            # Phase 1: Wait for readiness marker.
            while not readiness_seen:
                match = readiness_re.search(buf, scan_pos)
                if match is not None:
                    readiness_seen = True
                    scan_pos = match.end()
                    break

                if pty_eof:
                    rc = _bounded_wait_exit(proc, deadline)
                    return make_result(
                        OutcomeStatus.MISSING_READINESS,
                        "readiness",
                        "child closed PTY before emitting readiness marker",
                        rc,
                    )

                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    return make_result(
                        OutcomeStatus.TIMEOUT,
                        "readiness",
                        "overall deadline expired waiting for readiness marker",
                        proc.poll(),
                    )

                events = sel.select(timeout=min(remaining, 0.05))
                if events:
                    drain_readable()
                elif proc.poll() is not None:
                    drain_readable()

            # Phase 2: Deliver input after readiness.
            if input_bytes:
                sel.modify(master_fd, selectors.EVENT_READ | selectors.EVENT_WRITE)
                offset = 0
                while offset < len(input_bytes):
                    remaining = deadline - time.monotonic()
                    if remaining <= 0:
                        return make_result(
                            OutcomeStatus.TIMEOUT,
                            "input",
                            "overall deadline expired while sending input",
                            proc.poll(),
                        )
                    events = sel.select(timeout=min(remaining, 0.05))
                    for _, mask in events:
                        if mask & selectors.EVENT_READ:
                            drain_readable()
                        if mask & selectors.EVENT_WRITE and offset < len(input_bytes):
                            try:
                                written = os.write(master_fd, input_bytes[offset:])
                                offset += written
                            except BlockingIOError:
                                pass
                            except OSError as exc:
                                if exc.errno in (errno.EIO, errno.EPIPE):
                                    pty_eof = True
                                    rc = _bounded_wait_exit(proc, deadline)
                                    return make_result(
                                        OutcomeStatus.UNEXPECTED_OUTCOME,
                                        "input",
                                        "child closed PTY during input delivery",
                                        rc,
                                    )
                                raise
                    if pty_eof and offset < len(input_bytes):
                        rc = _bounded_wait_exit(proc, deadline)
                        return make_result(
                            OutcomeStatus.UNEXPECTED_OUTCOME,
                            "input",
                            "child reached EOF before accepting full input",
                            rc,
                        )
                sel.modify(master_fd, selectors.EVENT_READ)
            input_sent = True

            # Phase 3: Wait for expected outcome (or detect reject/EOF mismatch).
            while True:
                if reject_re is not None:
                    rej = reject_re.search(buf, scan_pos)
                    if rej is not None:
                        rc = _bounded_wait_exit(proc, deadline)
                        return make_result(
                            OutcomeStatus.UNEXPECTED_OUTCOME,
                            "outcome",
                            "observed rejected outcome pattern",
                            rc,
                        )

                exp = expect_re.search(buf, scan_pos)
                if exp is not None:
                    matched_outcome = exp.group(0).decode("utf-8", errors="replace")
                    break

                if pty_eof:
                    rc = _bounded_wait_exit(proc, deadline)
                    return make_result(
                        OutcomeStatus.UNEXPECTED_OUTCOME,
                        "outcome",
                        "child closed PTY after input without expected outcome",
                        rc,
                    )

                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    return make_result(
                        OutcomeStatus.TIMEOUT,
                        "outcome",
                        "overall deadline expired waiting for expected outcome",
                        proc.poll(),
                    )

                events = sel.select(timeout=min(remaining, 0.05))
                if events:
                    drain_readable()
                elif proc.poll() is not None:
                    drain_readable()

            # Phase 4: Verify expected exit code if specified.
            if spec.expected_returncode is not None:
                while proc.poll() is None:
                    remaining = deadline - time.monotonic()
                    if remaining <= 0:
                        return make_result(
                            OutcomeStatus.TIMEOUT,
                            "exit",
                            "overall deadline expired waiting for child exit",
                            None,
                        )
                    if not pty_eof:
                        events = sel.select(timeout=min(remaining, 0.05))
                        if events:
                            drain_readable()
                    else:
                        try:
                            proc.wait(timeout=min(remaining, 0.05))
                        except subprocess.TimeoutExpired:
                            pass

                if not pty_eof:
                    drain_readable()

                if proc.returncode != spec.expected_returncode:
                    return make_result(
                        OutcomeStatus.UNEXPECTED_OUTCOME,
                        "exit",
                        (
                            f"unexpected exit status {proc.returncode}, "
                            f"expected {spec.expected_returncode}"
                        ),
                        proc.returncode,
                    )

            return make_result(
                OutcomeStatus.OK,
                "complete",
                "readiness, input delivery, and expected outcome verified",
                proc.poll(),
            )
        finally:
            try:
                sel.close()
            except OSError:
                pass
            if master_fd is not None:
                try:
                    os.close(master_fd)
                except OSError:
                    pass
            if slave_fd is not None:
                try:
                    os.close(slave_fd)
                except OSError:
                    pass
            if proc is not None:
                _stop_owned_process_group(proc)


def _bounded_wait_exit(proc: subprocess.Popen[bytes], deadline: float) -> int | None:
    """Wait for an already-exiting child without exceeding deadline or 0.2s."""
    if proc.poll() is not None:
        return proc.returncode
    wait_for = max(0.0, min(0.2, deadline - time.monotonic()))
    if wait_for <= 0:
        return proc.poll()
    try:
        return proc.wait(timeout=wait_for)
    except subprocess.TimeoutExpired:
        return proc.poll()
