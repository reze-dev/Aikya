#!/usr/bin/env python3
"""Independent multi-step PTY readiness driver for popup and TUI verification.

Implements bounded monotonic deadlines, ANSI-normalized screen matching with
monotonically advancing scan positions, optional state predicates, owned
process-group cleanup, and sanitized bounded diagnostics.
"""

from __future__ import annotations

import errno
import fcntl
import os
import pty
import re
import selectors
import signal
import struct
import subprocess
import termios
import time
from dataclasses import dataclass
from enum import Enum
from typing import Callable, Mapping, Sequence


class MultiPtyStatus(str, Enum):
    OK = "ok"
    CHILD_STARTUP_ERROR = "child_startup_error"
    STEP_EOF_BEFORE_READY = "step_eof_before_ready"
    TIMEOUT = "timeout"
    UNEXPECTED_EXIT = "unexpected_exit"


@dataclass(frozen=True)
class StepSpec:
    """One readiness-gated interactive step."""

    name: str
    wait_pattern: str | None = None
    wait_predicate: Callable[[], bool] | None = None
    send_bytes: bytes = b""
    strip_ansi: bool = True


@dataclass(frozen=True)
class MultiPtyResult:
    status: MultiPtyStatus
    failed_step: str | None
    detail: str
    returncode: int | None
    elapsed_s: float
    completed_steps: tuple[str, ...]
    diagnostic_output: str


_CSI_RE = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
_OSC_RE = re.compile(r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)")
_CHARSET_RE = re.compile(r"\x1b\([A-Za-z0-9]")


def normalize_terminal_text(raw: bytes) -> str:
    """Normalize PTY terminal bytes into searchable plain text without ANSI escapes."""
    text = raw.decode("utf-8", errors="replace")
    text = _OSC_RE.sub(" ", text)
    text = _CSI_RE.sub(" ", text)
    text = _CHARSET_RE.sub("", text)
    out_chars: list[str] = []
    for ch in text:
        code = ord(ch)
        if ch in ("\n", "\t"):
            out_chars.append(ch)
        elif ch == "\r":
            continue
        elif code < 0x20 or code == 0x7F:
            out_chars.append(" ")
        else:
            out_chars.append(ch)
    return "".join(out_chars)


def sanitize_diagnostic(raw: bytes, max_chars: int = 2000) -> str:
    """Return bounded, control-safe diagnostic text for failure reporting."""
    norm = normalize_terminal_text(raw)
    lines = [ln.rstrip() for ln in norm.splitlines() if ln.strip()]
    joined = "\n".join(lines)
    if len(joined) > max_chars:
        prefix = "...[truncated]\n"
        keep = max(0, max_chars - len(prefix))
        joined = prefix + joined[-keep:]
    return joined


def _stop_owned_pgid(proc: subprocess.Popen[bytes]) -> None:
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


class MultiStepPtyDriver:
    """Executes an ordered sequence of readiness-gated PTY steps under one deadline."""

    def run(
        self,
        command: Sequence[str],
        steps: Sequence[StepSpec],
        *,
        overall_timeout_s: float = 12.0,
        expected_returncode: int | None = 0,
        env: Mapping[str, str] | None = None,
        cwd: str | None = None,
        rows: int = 36,
        cols: int = 120,
        max_capture_bytes: int = 262144,
    ) -> MultiPtyResult:
        start = time.monotonic()
        deadline = start + overall_timeout_s
        if not command:
            return MultiPtyResult(
                status=MultiPtyStatus.CHILD_STARTUP_ERROR,
                failed_step=None,
                detail="empty command",
                returncode=None,
                elapsed_s=0.0,
                completed_steps=(),
                diagnostic_output="",
            )

        master_fd: int | None = None
        slave_fd: int | None = None
        proc: subprocess.Popen[bytes] | None = None
        sel = selectors.DefaultSelector()

        buf = bytearray()
        pty_eof = False
        completed: list[str] = []

        def append_chunk(chunk: bytes) -> None:
            buf.extend(chunk)
            if len(buf) > max_capture_bytes:
                del buf[: len(buf) - max_capture_bytes]

        def drain_readable() -> None:
            nonlocal pty_eof
            if master_fd is None or pty_eof:
                return
            total = 0
            while total < 65536 and time.monotonic() < deadline:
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
                total += len(chunk)

        def write_all(data: bytes, step_name: str) -> MultiPtyResult | None:
            nonlocal pty_eof
            assert master_fd is not None
            offset = 0
            sel.modify(master_fd, selectors.EVENT_READ | selectors.EVENT_WRITE)
            try:
                while offset < len(data):
                    remaining = deadline - time.monotonic()
                    if remaining <= 0:
                        return MultiPtyResult(
                            status=MultiPtyStatus.TIMEOUT,
                            failed_step=step_name,
                            detail="overall deadline expired writing input",
                            returncode=proc.poll() if proc else None,
                            elapsed_s=round(time.monotonic() - start, 4),
                            completed_steps=tuple(completed),
                            diagnostic_output=sanitize_diagnostic(bytes(buf)),
                        )
                    events = sel.select(timeout=min(remaining, 0.03))
                    for _, mask in events:
                        if mask & selectors.EVENT_READ:
                            drain_readable()
                        if mask & selectors.EVENT_WRITE and offset < len(data):
                            try:
                                written = os.write(master_fd, data[offset:])
                                offset += written
                            except BlockingIOError:
                                pass
                            except OSError as exc:
                                if exc.errno in (errno.EIO, errno.EPIPE):
                                    pty_eof = True
                                    return MultiPtyResult(
                                        status=MultiPtyStatus.STEP_EOF_BEFORE_READY,
                                        failed_step=step_name,
                                        detail="PTY closed while writing step input",
                                        returncode=proc.poll() if proc else None,
                                        elapsed_s=round(time.monotonic() - start, 4),
                                        completed_steps=tuple(completed),
                                        diagnostic_output=sanitize_diagnostic(bytes(buf)),
                                    )
                                raise
                return None
            finally:
                if not pty_eof and master_fd is not None:
                    try:
                        sel.modify(master_fd, selectors.EVENT_READ)
                    except (KeyError, OSError):
                        pass

        try:
            master_fd, slave_fd = pty.openpty()
            os.set_blocking(master_fd, False)

            def _child_setup() -> None:
                os.setsid()
                fcntl.ioctl(slave_fd, termios.TIOCSCTTY, 0)
                fcntl.ioctl(slave_fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))

            try:
                proc = subprocess.Popen(
                    list(command),
                    stdin=slave_fd,
                    stdout=slave_fd,
                    stderr=slave_fd,
                    close_fds=True,
                    preexec_fn=_child_setup,
                    env=dict(env) if env is not None else None,
                    cwd=cwd,
                )
            except (OSError, subprocess.SubprocessError, ValueError) as exc:
                return MultiPtyResult(
                    status=MultiPtyStatus.CHILD_STARTUP_ERROR,
                    failed_step=None,
                    detail=f"failed to start child: {type(exc).__name__}: {exc}",
                    returncode=None,
                    elapsed_s=round(time.monotonic() - start, 4),
                    completed_steps=(),
                    diagnostic_output="",
                )
            finally:
                if slave_fd is not None:
                    os.close(slave_fd)
                    slave_fd = None

            sel.register(master_fd, selectors.EVENT_READ)
            raw_pos = 0

            for step in steps:
                pat = re.compile(step.wait_pattern) if step.wait_pattern is not None else None

                while True:
                    segment = bytes(buf[raw_pos:])
                    pat_ok = True
                    if pat is not None:
                        haystack = (
                            normalize_terminal_text(segment)
                            if step.strip_ansi
                            else segment.decode("utf-8", errors="replace")
                        )
                        pat_ok = pat.search(haystack) is not None

                    pred_ok = True
                    if pat_ok and step.wait_predicate is not None:
                        pred_ok = bool(step.wait_predicate())

                    if pat_ok and pred_ok:
                        raw_pos = len(buf)
                        break

                    if pty_eof:
                        return MultiPtyResult(
                            status=MultiPtyStatus.STEP_EOF_BEFORE_READY,
                            failed_step=step.name,
                            detail=f"child closed PTY before step readiness ({step.name})",
                            returncode=proc.poll(),
                            elapsed_s=round(time.monotonic() - start, 4),
                            completed_steps=tuple(completed),
                            diagnostic_output=sanitize_diagnostic(bytes(buf)),
                        )

                    remaining = deadline - time.monotonic()
                    if remaining <= 0:
                        return MultiPtyResult(
                            status=MultiPtyStatus.TIMEOUT,
                            failed_step=step.name,
                            detail=f"overall deadline expired waiting for step ({step.name})",
                            returncode=proc.poll(),
                            elapsed_s=round(time.monotonic() - start, 4),
                            completed_steps=tuple(completed),
                            diagnostic_output=sanitize_diagnostic(bytes(buf)),
                        )

                    events = sel.select(timeout=min(remaining, 0.03))
                    if events:
                        drain_readable()
                    elif proc.poll() is not None:
                        drain_readable()

                if step.send_bytes:
                    err_res = write_all(step.send_bytes, step.name)
                    if err_res is not None:
                        return err_res
                    raw_pos = len(buf)

                completed.append(step.name)

            if expected_returncode is not None:
                while proc.poll() is None:
                    remaining = deadline - time.monotonic()
                    if remaining <= 0:
                        return MultiPtyResult(
                            status=MultiPtyStatus.TIMEOUT,
                            failed_step="exit",
                            detail="overall deadline expired waiting for child exit",
                            returncode=None,
                            elapsed_s=round(time.monotonic() - start, 4),
                            completed_steps=tuple(completed),
                            diagnostic_output=sanitize_diagnostic(bytes(buf)),
                        )
                    if not pty_eof:
                        events = sel.select(timeout=min(remaining, 0.03))
                        if events:
                            drain_readable()
                    else:
                        try:
                            proc.wait(timeout=min(remaining, 0.03))
                        except subprocess.TimeoutExpired:
                            pass

                if not pty_eof:
                    drain_readable()

                if proc.returncode != expected_returncode:
                    return MultiPtyResult(
                        status=MultiPtyStatus.UNEXPECTED_EXIT,
                        failed_step="exit",
                        detail=f"rc={proc.returncode}, expected={expected_returncode}",
                        returncode=proc.returncode,
                        elapsed_s=round(time.monotonic() - start, 4),
                        completed_steps=tuple(completed),
                        diagnostic_output=sanitize_diagnostic(bytes(buf)),
                    )

            return MultiPtyResult(
                status=MultiPtyStatus.OK,
                failed_step=None,
                detail="all steps completed",
                returncode=proc.poll(),
                elapsed_s=round(time.monotonic() - start, 4),
                completed_steps=tuple(completed),
                diagnostic_output=sanitize_diagnostic(bytes(buf)),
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
                _stop_owned_pgid(proc)
