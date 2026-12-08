#!/usr/bin/env python3
"""Render the UDE-03 Kitty release config from the real, unchanged preimage.

The only permitted transformation is: read the real config bytes once, verify
their SHA-256 and mode, then append exactly one relative include line for the
staged fragment. There is no config rewriting, merging, or replacement.

The output is only ever written into a caller-supplied disposable staging
root. The real live config, its directory, and the source file are refused as
destinations, and an existing destination is never overwritten.

Usage:
  assemble-kitty.py --staging-root DIR --out DIR/kitty.conf
  assemble-kitty.py --check-only
"""
from __future__ import annotations

import argparse
import hashlib
import os
import stat
import sys
from typing import NoReturn

HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_SOURCE = os.path.expanduser("~/.config/kitty/kitty.conf")
DEFAULT_SHA = "df49724c486f094d54a0c56903b5cfb817d625ab6f43040b68dae4a97135886f"
DEFAULT_MODE = 0o644
INCLUDE_NAME = "ude03-kitty.conf"
INCLUDE_LINE = f"include {INCLUDE_NAME}\n".encode()


def fail(message: str) -> NoReturn:
    print(f"assemble-kitty: {message}", file=sys.stderr)
    raise SystemExit(1)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def check_regular(path: str, label: str) -> os.stat_result:
    if os.path.islink(path):
        fail(f"{label} is a symlink, refusing: {path}")
    try:
        st = os.stat(path)
    except OSError as exc:
        fail(f"{label} unavailable: {path}: {exc}")
    if not stat.S_ISREG(st.st_mode):
        fail(f"{label} is not a regular file: {path}")
    return st


def is_within(path: str, root: str) -> bool:
    try:
        return os.path.commonpath([os.path.realpath(path), os.path.realpath(root)]) == os.path.realpath(root)
    except ValueError:
        return False


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", default=DEFAULT_SOURCE, help="real Kitty config (read-only)")
    parser.add_argument("--expect-sha", default=DEFAULT_SHA, help="required source SHA-256")
    parser.add_argument("--staging-root", help="disposable release staging root for --out")
    parser.add_argument("--out", help="rendered release config path inside --staging-root")
    parser.add_argument("--check-only", action="store_true", help="validate without writing")
    args = parser.parse_args()

    if not args.check_only and (not args.out or not args.staging_root):
        parser.error("--staging-root and --out are required unless --check-only is used")

    source = os.path.abspath(args.source)
    source_st = check_regular(source, "source")
    source_mode = stat.S_IMODE(source_st.st_mode)
    if source_mode != DEFAULT_MODE:
        fail(f"source mode is {source_mode:04o}, expected {DEFAULT_MODE:04o}: {source}")

    # Read once. The guard and the rendered bytes use this same buffer.
    with open(source, "rb") as handle:
        original = handle.read()
    actual_sha = sha256_bytes(original)
    if actual_sha != args.expect_sha:
        fail(f"source preimage mismatch: got {actual_sha}, expected {args.expect_sha}")
    if INCLUDE_LINE in original:
        fail(f"source already contains the release include: {INCLUDE_LINE.decode().strip()}")

    rendered = original if original.endswith(b"\n") else original + b"\n"
    rendered += INCLUDE_LINE
    if rendered.count(INCLUDE_LINE) != 1 or not rendered.endswith(INCLUDE_LINE):
        fail("rendered config does not end with exactly one release include")

    print(f"source={source}")
    print(f"source_sha256={actual_sha}")
    print(f"source_mode={source_mode:04o}")
    print(f"include={INCLUDE_LINE.decode().rstrip()}")
    print(f"rendered_bytes={len(rendered)}")
    print(f"rendered_sha256={sha256_bytes(rendered)}")

    if args.check_only:
        print("check_only=ok")
        return 0

    staging = os.path.abspath(args.staging_root)
    out = os.path.abspath(args.out)
    if not os.path.isdir(staging):
        fail(f"staging root is not a directory: {staging}")
    if not is_within(out, staging):
        fail(f"destination is outside the disposable staging root: {out}")
    source_dir = os.path.realpath(os.path.dirname(source))
    if is_within(staging, source_dir) or is_within(out, source_dir):
        fail(f"refusing to stage inside the source Kitty config directory: {source_dir}")
    if os.path.realpath(out) == os.path.realpath(source):
        fail(f"destination aliases the source preimage: {out}")
    if os.path.lexists(out):
        fail(f"destination already exists; refusing to overwrite: {out}")

    # O_EXCL plus O_NOFOLLOW: never overwrite and never follow a planted link.
    flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, "O_NOFOLLOW", 0)
    fd = os.open(out, flags, DEFAULT_MODE)
    try:
        with os.fdopen(fd, "wb") as handle:
            handle.write(rendered)
        os.chmod(out, DEFAULT_MODE)
    except BaseException:
        try:
            os.unlink(out)
        except OSError:
            pass
        raise

    out_st = os.stat(out)
    with open(out, "rb") as handle:
        out_sha = sha256_bytes(handle.read())
    if out_sha != sha256_bytes(rendered):
        fail(f"written destination does not match rendered bytes: {out}")
    print(f"staging_root={staging}")
    print(f"out={out}")
    print(f"out_sha256={out_sha}")
    print(f"out_mode={stat.S_IMODE(out_st.st_mode):04o}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
