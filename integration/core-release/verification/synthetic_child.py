#!/usr/bin/env python3
"""Deterministic synthetic interactive child fixtures for PTY driver qualification."""

from __future__ import annotations

import argparse
import os
import select
import signal
import subprocess
import sys
import time


def _has_premature_stdin(wait_s: float) -> bool:
    """Confirm no input arrives before the readiness marker is emitted."""
    if wait_s <= 0:
        return False
    readable, _, _ = select.select([sys.stdin], [], [], wait_s)
    return bool(readable)


def _emit(line: str) -> None:
    sys.stdout.write(line + "\n")
    sys.stdout.flush()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Synthetic PTY test fixture")
    parser.add_argument(
        "--mode",
        required=True,
        choices=[
            "known_good",
            "wrong_outcome",
            "wrong_exit",
            "missing_readiness",
            "hang_before_readiness",
            "hang_after_readiness",
            "spawn_grandchild_and_hang",
            "noisy_ansi_good",
        ],
    )
    parser.add_argument("--pre-ready-delay", type=float, default=0.05)
    parser.add_argument("--post-input-delay", type=float, default=0.03)
    parser.add_argument("--hang-seconds", type=float, default=10.0)
    parser.add_argument("--pid-file", type=str, default="")
    args = parser.parse_args(argv)

    if args.mode == "missing_readiness":
        _emit("BOOTING:NO_MARKER_EMITTED")
        return 0

    if args.mode == "hang_before_readiness":
        _emit("BOOTING:STALLED_BEFORE_READY")
        time.sleep(args.hang_seconds)
        return 0

    if args.mode == "spawn_grandchild_and_hang":
        child = subprocess.Popen(
            [sys.executable, "-c", "import time; time.sleep(30)"],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        if args.pid_file:
            with open(args.pid_file, "w", encoding="utf-8") as fh:
                fh.write(f"{os.getpid()},{child.pid}\n")
        _emit("BOOTING:WITH_GRANDCHILD")
        try:
            time.sleep(args.hang_seconds)
        finally:
            if child.poll() is None:
                child.send_signal(signal.SIGTERM)
        return 0

    if _has_premature_stdin(args.pre_ready_delay):
        _emit("ERROR:PREMATURE_INPUT_BEFORE_READINESS")
        return 42

    if args.mode == "noisy_ansi_good":
        noise = ("NOISE_" + "X" * 120 + "\x1b[31mRED\x1b[0m\x07\x00\n") * 30
        sys.stdout.write(noise)
        sys.stdout.flush()

    _emit("READY:SYNTH_V1")

    line = sys.stdin.readline()
    if not line:
        _emit("ERROR:EOF_WAITING_INPUT")
        return 43
    payload = line.rstrip("\r\n")

    if args.mode == "hang_after_readiness":
        _emit(f"RECEIVED:{payload}")
        time.sleep(args.hang_seconds)
        return 0

    if args.post_input_delay > 0:
        time.sleep(args.post_input_delay)

    if args.mode == "wrong_outcome":
        _emit(f"OUTCOME:CORRUPT:{payload}")
        return 0

    if args.mode == "wrong_exit":
        if payload == "PING_TOKEN_42":
            _emit("OUTCOME:PONG_TOKEN_42")
            return 7
        _emit(f"OUTCOME:BAD_INPUT:{payload}")
        return 8

    # known_good and noisy_ansi_good
    if payload == "PING_TOKEN_42":
        _emit("OUTCOME:PONG_TOKEN_42")
        return 0

    _emit(f"OUTCOME:UNEXPECTED_INPUT:{payload}")
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
