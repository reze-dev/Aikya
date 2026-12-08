#!/usr/bin/env -S python3 -B
"""Acquire a controlling PTY + window size for fzf, run a command, and emit exit marker."""

from __future__ import annotations

import fcntl
import os
import struct
import subprocess
import sys
import termios


def main(argv: list[str]) -> int:
    if len(argv) < 2:
        sys.stderr.write("usage: tty_exec.py CMD [ARG...]\n")
        return 2

    if os.isatty(0):
        try:
            fcntl.ioctl(0, termios.TIOCSCTTY, 0)
        except OSError:
            pass
        try:
            winsize = struct.pack("HHHH", 24, 100, 0, 0)
            fcntl.ioctl(0, termios.TIOCSWINSZ, winsize)
        except OSError:
            pass

    proc = subprocess.run(argv[1:], check=False)
    sys.stdout.write(f"\n__PALETTE_EXIT__:rc={proc.returncode}\n")
    sys.stdout.flush()
    return proc.returncode


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
