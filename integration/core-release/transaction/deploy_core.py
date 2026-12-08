#!/usr/bin/env python3
"""Narrow, user-level deploy/rollback transaction for the UDE-03 core release.

Manages exactly 16 target paths under an absolute HOME and guards
.config/tmux/scripts/_theme-env.sh as an unchanged read-only dependency:

  Helpers/fragments/scripts (installed first):
    .config/tmux/scripts/_integration.sh
    .config/tmux/scripts/editor-pid.lua
    .config/tmux/scripts/editor-rpc.lua
    .config/tmux/scripts/probe-pid
    .config/tmux/scripts/editor-run
    .config/tmux/scripts/editor
    .config/tmux/scripts/palette
    .config/tmux/scripts/spf-editor
    .config/tmux/scripts/spf-route
    .config/fish/functions/palette.fish
    .config/tmux/scripts/sessionizer
    .config/tmux/routing/keymaps-ude03.conf
    .config/tmux/conf/keymaps.conf
    .config/kitty/kitty-shell
    .config/kitty/ude03-kitty.conf
  Entry (installed last; restored first on rollback):
    .config/kitty/kitty.conf

Defaults to a dry run.  Actual mutations require --apply and hold an
exclusive single-writer flock under .local/state/ude-core/transaction.lock.
Routing-headless artifacts are read exclusively from the pinned manifest at
integration/core-release/routing-headless/MANIFEST.json.
"""

from __future__ import annotations

import argparse
import fcntl
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import uuid
from contextlib import contextmanager
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Iterator

REPO_ROOT = Path(__file__).resolve().parents[3]
CORE_RELEASE_DIR = REPO_ROOT / "integration" / "core-release"
ROUTING_DIR = CORE_RELEASE_DIR / "routing-headless"
PINNED_MANIFEST_PATH = ROUTING_DIR / "MANIFEST.json"
PINNED_MANIFEST_SHA = "9f1bd07256d423396bc7327da42d6e10b5e7c79b1efe368e9f9f7c037de6aab6"

ASSEMBLE_KITTY_PATH = CORE_RELEASE_DIR / "assemble-kitty.py"
ASSEMBLE_KITTY_SHA = "7a9ea0de938d8f373070816ba8ccb84d39f72f1a32b84950a7c45ec44ccc7897"
ASSEMBLE_KEYMAPS_REL = "assemble-keymaps.py"
ASSEMBLE_KEYMAPS_SHA = "6ea72f861ab8406f450e255b7669d819327fd8813d34f88d59d3132580fd0c19"

DEPENDENCY_REL = ".config/tmux/scripts/_theme-env.sh"
DEPENDENCY_SHA = "e9142a4ef08b107ddcd9eb3c71b828ecce4699d518be1028ec93f26ca5db2e34"
DEPENDENCY_MODE = 0o755

STATE_REL = Path(".local/state/ude-core")
BACKUP_REL = STATE_REL / "backups"
LOCK_REL = STATE_REL / "transaction.lock"
BACKUP_ID_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,199}$")

ORDER = (
    ".config/tmux/scripts/_integration.sh",
    ".config/tmux/scripts/editor-pid.lua",
    ".config/tmux/scripts/editor-rpc.lua",
    ".config/tmux/scripts/probe-pid",
    ".config/tmux/scripts/editor-run",
    ".config/tmux/scripts/editor",
    ".config/tmux/scripts/palette",
    ".config/tmux/scripts/spf-editor",
    ".config/tmux/scripts/spf-route",
    ".config/fish/functions/palette.fish",
    ".config/tmux/scripts/sessionizer",
    ".config/tmux/routing/keymaps-ude03.conf",
    ".config/tmux/conf/keymaps.conf",
    ".config/kitty/kitty-shell",
    ".config/kitty/ude03-kitty.conf",
    ".config/kitty/kitty.conf",
)

# Fixed mapping from manifest entry path -> live target path under HOME.
MANIFEST_TARGET_MAP = {
    "tmux/scripts/_integration.sh": ".config/tmux/scripts/_integration.sh",
    "tmux/scripts/editor-pid.lua": ".config/tmux/scripts/editor-pid.lua",
    "tmux/scripts/editor-rpc.lua": ".config/tmux/scripts/editor-rpc.lua",
    "tmux/scripts/probe-pid": ".config/tmux/scripts/probe-pid",
    "tmux/scripts/editor-run": ".config/tmux/scripts/editor-run",
    "tmux/scripts/editor": ".config/tmux/scripts/editor",
    "tmux/scripts/palette": ".config/tmux/scripts/palette",
    "tmux/scripts/spf-editor": ".config/tmux/scripts/spf-editor",
    "tmux/scripts/spf-route": ".config/tmux/scripts/spf-route",
    "fish/functions/palette.fish": ".config/fish/functions/palette.fish",
    "tmux/routing/keymaps-ude03.conf": ".config/tmux/routing/keymaps-ude03.conf",
}

PINNED_MANIFEST_SPECS = {
    "assemble-keymaps.py": (ASSEMBLE_KEYMAPS_SHA, 0o755),
    "tmux/routing/keymaps-ude03.conf": (
        "a1bac1550986ea8f760e7a8c0aad1cfe3ca9aab26d4c9ad6ee8ce2e589cc0e20",
        0o644,
    ),
    "fish/functions/palette.fish": (
        "0c15250f08c202d9904e0890ff959702be82ee05309beccafd1e666d872bcf74",
        0o644,
    ),
    "tmux/scripts/_integration.sh": (
        "f75fb48da5f6290680e8e998e0cf5458557cb4e1d3cc79cb4bfdcbfd6b0c093f",
        0o644,
    ),
    "tmux/scripts/editor": (
        "d1ee87eae13e0fcc0488b5fabcf19a0fa06a4725de4c5494421fffece0e9b4b2",
        0o755,
    ),
    "tmux/scripts/editor-rpc.lua": (
        "35eeeb49e515d368804160f9612942876a4bf3e9ae23c2fb013a2faac09d6505",
        0o644,
    ),
    "tmux/scripts/editor-run": (
        "e3e2339a6acb0ec1a295796ae9041b9d01c7d6e51503cacd294986ecc169ab94",
        0o755,
    ),
    "tmux/scripts/palette": (
        "5ba0de8cc704f15106e287449306b3f9491606326d8298eb331b3cc0601f32d5",
        0o755,
    ),
    "tmux/scripts/spf-editor": (
        "9741ed0e646f25ea5f1609cd3761a57f622e824621f59c0ca1437a3acf885cf2",
        0o755,
    ),
    "tmux/scripts/spf-route": (
        "bf7539e2158498f01287ae3ac8bfb84fb2461dddf8fda5d6652467e4c1725e92",
        0o755,
    ),
    "tmux/scripts/editor-pid.lua": (
        "f7be424fb5a0abb504e145e6f29e2fc9057d4ca6ffff04056ff2c9c53a16caa4",
        0o644,
    ),
    "tmux/scripts/probe-pid": (
        "8bf46c5327e388dbca214a91499ebdf5d8733db4cba4d6a55838812cb4715936",
        0o755,
    ),
}

NON_MANIFEST_CANDIDATES = {
    ".config/tmux/scripts/sessionizer": (
        CORE_RELEASE_DIR / "tmux" / "scripts" / "sessionizer",
        "c3b4b47b67a3d63399c2ff2965b16ac48ff8cb568893531a6a19a5f158f65fe1",
        0o755,
    ),
    ".config/kitty/kitty-shell": (
        CORE_RELEASE_DIR / "kitty" / "kitty-shell",
        "d512649311136e012219f797c02aefdafa733613d604cd51334785010bad5a06",
        0o755,
    ),
    ".config/kitty/ude03-kitty.conf": (
        CORE_RELEASE_DIR / "kitty" / "ude03-kitty.conf",
        "828135d1c8a72e0350d57b590156959d9b6c3d544ecd3cae939250f542fe56e9",
        0o644,
    ),
}

BACKUP_FILE_NAMES = {
    ".config/tmux/scripts/sessionizer": "sessionizer",
    ".config/tmux/conf/keymaps.conf": "keymaps.conf",
    ".config/kitty/kitty.conf": "kitty.conf",
}


@dataclass(frozen=True)
class PreimageSpec:
    """Expected initial state of a single managed target path."""

    state: str
    sha: str | None = None
    mode: int | None = None


@dataclass(frozen=True)
class ReleasePolicy:
    """Pinned hashes/modes enforced by the transaction.

    Production runs always use REAL_POLICY.  In-process test fixtures may
    supply a frozen synthetic policy only for the three preimage files and
    their two rendered outputs when real live preimages are inaccessible.
    """

    preimages: dict[str, PreimageSpec]
    rendered_keymaps_sha: str
    rendered_kitty_sha: str
    dependency_sha: str = DEPENDENCY_SHA
    dependency_mode: int = DEPENDENCY_MODE


REAL_POLICY = ReleasePolicy(
    preimages={
        **{rel: PreimageSpec(state="absent") for rel in ORDER},
        ".config/tmux/scripts/sessionizer": PreimageSpec(
            state="file",
            sha="f8d4820eaebc67284e5065ef772fa52bcf9c11621db4d87a022d3ce162cdc741",
            mode=0o755,
        ),
        ".config/tmux/conf/keymaps.conf": PreimageSpec(
            state="file",
            sha="ab10773af7f7aee725f2e158841d4441041436a358fffc6085f8d991d9aa1904",
            mode=0o644,
        ),
        ".config/kitty/kitty.conf": PreimageSpec(
            state="file",
            sha="df49724c486f094d54a0c56903b5cfb817d625ab6f43040b68dae4a97135886f",
            mode=0o644,
        ),
    },
    rendered_keymaps_sha="89acf13ebde06fca034f09b4112a5ecbba5f1384ebf8d41544fd066bee69c215",
    rendered_kitty_sha="b54b34f83c758d225db5bb6453e085506cc656d24482a80a1afa16428c8d3b61",
)


class TransactionError(Exception):
    """A guarded preflight, write, lock, or rollback check refused or failed."""


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        while True:
            chunk = handle.read(1024 * 1024)
            if not chunk:
                break
            digest.update(chunk)
    return digest.hexdigest()


def mode_of(path: Path) -> int:
    return stat.S_IMODE(os.lstat(path).st_mode)


def is_within(path: Path, root: Path) -> bool:
    try:
        return (
            os.path.commonpath([os.path.realpath(path), os.path.realpath(root)])
            == os.path.realpath(root)
        )
    except ValueError:
        return False


def fsync_dir(path: Path) -> None:
    try:
        fd = os.open(path, os.O_RDONLY)
    except OSError:
        return
    try:
        os.fsync(fd)
    except OSError:
        pass
    finally:
        os.close(fd)


def check_safe_dir_stat(path: Path, st: os.stat_result, label: str) -> None:
    if not stat.S_ISDIR(st.st_mode):
        raise TransactionError(f"{label} is not a directory: {path}")
    uid = os.geteuid()
    if st.st_uid != uid:
        raise TransactionError(
            f"refusing {label} owned by uid {st.st_uid} (expected {uid}): {path}"
        )
    mode = stat.S_IMODE(st.st_mode)
    if mode & 0o002:
        raise TransactionError(
            f"refusing world-writable {label} (mode {mode:04o}): {path}"
        )


def validate_home(raw: str) -> Path:
    expanded = Path(os.path.expanduser(raw))
    if not expanded.is_absolute():
        raise TransactionError("HOME must be an absolute path")
    home = Path(os.path.abspath(expanded))
    if home == Path("/"):
        raise TransactionError("refusing filesystem root as HOME")
    if home in (Path("/tmp"), Path("/var/tmp")):
        raise TransactionError(f"refusing shared temp directory as HOME: {home}")
    if is_within(home, REPO_ROOT):
        raise TransactionError(f"refusing HOME inside repository: {home}")
    if home.is_symlink():
        raise TransactionError(f"refusing symlinked HOME: {home}")
    try:
        st = os.lstat(home)
    except OSError as exc:
        raise TransactionError(f"HOME unavailable: {home}: {exc}") from exc
    check_safe_dir_stat(home, st, "HOME")
    return home


def check_parent_chain(home: Path, rel_parent: Path) -> None:
    current = home
    for part in rel_parent.parts:
        current = current / part
        if current.is_symlink():
            raise TransactionError(f"refusing symlinked parent: {current}")
        try:
            st = os.lstat(current)
        except FileNotFoundError:
            continue
        except OSError as exc:
            raise TransactionError(f"parent unavailable: {current}: {exc}") from exc
        check_safe_dir_stat(current, st, "parent directory")


def check_regular(path: Path, label: str) -> os.stat_result:
    if path.is_symlink():
        raise TransactionError(f"{label} is a symlink: {path}")
    try:
        st = os.lstat(path)
    except FileNotFoundError as exc:
        raise TransactionError(f"{label} is missing: {path}") from exc
    except OSError as exc:
        raise TransactionError(f"{label} unavailable: {path}: {exc}") from exc
    if not stat.S_ISREG(st.st_mode):
        raise TransactionError(f"{label} is not a regular file: {path}")
    return st


def check_file(path: Path, sha: str, mode: int, label: str) -> None:
    st = check_regular(path, label)
    actual = sha256_file(path)
    if actual != sha:
        raise TransactionError(
            f"{label} sha mismatch: {actual} != expected {sha} ({path})"
        )
    actual_mode = stat.S_IMODE(st.st_mode)
    if actual_mode != mode:
        raise TransactionError(
            f"{label} mode mismatch: {actual_mode:04o} != expected {mode:04o} ({path})"
        )


def check_repo_chain(path: Path) -> None:
    """Refuse symlinks anywhere inside integration/core-release."""
    rel = path.relative_to(CORE_RELEASE_DIR)
    current = CORE_RELEASE_DIR
    if current.is_symlink():
        raise TransactionError(f"refusing symlinked core-release root: {current}")
    for part in rel.parts:
        current = current / part
        if current.is_symlink():
            raise TransactionError(f"refusing symlinked source path: {current}")


def validate_dependency(home: Path, policy: ReleasePolicy) -> None:
    dep = home / DEPENDENCY_REL
    check_parent_chain(home, Path(DEPENDENCY_REL).parent)
    check_file(
        dep,
        policy.dependency_sha,
        policy.dependency_mode,
        f"dependency {DEPENDENCY_REL}",
    )


def validate_preimage(home: Path, rel: str, policy: ReleasePolicy) -> None:
    spec = policy.preimages[rel]
    target = home / rel
    check_parent_chain(home, Path(rel).parent)
    if spec.state == "file":
        assert spec.sha is not None and spec.mode is not None
        check_file(target, spec.sha, spec.mode, f"preimage {rel}")
    elif spec.state == "absent":
        if target.is_symlink() or os.path.lexists(target):
            raise TransactionError(f"preimage {rel} must be absent: {target}")
    else:
        raise TransactionError(f"unsupported preimage state for {rel}: {spec.state}")


def validate_preimages(home: Path, policy: ReleasePolicy) -> None:
    for rel in ORDER:
        validate_preimage(home, rel, policy)


def load_pinned_manifest() -> dict[str, dict]:
    """Read and validate the exact pinned routing-headless MANIFEST.json."""
    check_repo_chain(PINNED_MANIFEST_PATH)
    check_regular(PINNED_MANIFEST_PATH, "pinned routing-headless manifest")
    manifest_bytes = PINNED_MANIFEST_PATH.read_bytes()
    actual_manifest_sha = sha256_bytes(manifest_bytes)
    if actual_manifest_sha != PINNED_MANIFEST_SHA:
        raise TransactionError(
            f"pinned manifest sha mismatch: {actual_manifest_sha} != {PINNED_MANIFEST_SHA}"
        )
    try:
        manifest = json.loads(manifest_bytes.decode("utf-8"))
    except (UnicodeDecodeError, ValueError) as exc:
        raise TransactionError(f"invalid pinned manifest JSON: {exc}") from exc

    if manifest.get("candidate") != "UDE-ROUTING-HEADLESS":
        raise TransactionError("pinned manifest candidate mismatch")
    entries = manifest.get("files")
    if not isinstance(entries, list) or len(entries) != len(PINNED_MANIFEST_SPECS):
        raise TransactionError("pinned manifest entry count mismatch")

    seen: set[str] = set()
    by_rel: dict[str, dict] = {}
    for entry in entries:
        if not isinstance(entry, dict):
            raise TransactionError("malformed entry in pinned manifest")
        rel = entry.get("path")
        if not isinstance(rel, str) or rel in seen or rel not in PINNED_MANIFEST_SPECS:
            raise TransactionError(f"unexpected path in pinned manifest: {rel!r}")
        seen.add(rel)

        expected_sha, expected_mode = PINNED_MANIFEST_SPECS[rel]
        if entry.get("sha256") != expected_sha:
            raise TransactionError(f"manifest sha mismatch for {rel}")
        try:
            mode_val = int(str(entry.get("mode", "")), 8)
        except ValueError as exc:
            raise TransactionError(f"invalid mode in manifest for {rel}") from exc
        if mode_val != expected_mode:
            raise TransactionError(f"manifest mode mismatch for {rel}")

        src_path = ROUTING_DIR / rel
        check_repo_chain(src_path)
        check_file(src_path, expected_sha, expected_mode, f"staged {rel}")
        by_rel[rel] = {
            "path": src_path,
            "sha": expected_sha,
            "mode": expected_mode,
        }

    if seen != set(PINNED_MANIFEST_SPECS):
        raise TransactionError("pinned manifest missing expected entries")
    return by_rel


def render_with_assembler(
    assembler: Path,
    assembler_sha: str,
    source: Path,
    expect_preimage_sha: str,
    expected_rendered_sha: str,
    out_name: str,
    label: str,
) -> bytes:
    check_repo_chain(assembler)
    check_file(assembler, assembler_sha, 0o755, f"assembler {assembler.name}")
    with tempfile.TemporaryDirectory(prefix="ude03c-stage-") as stage_dir:
        os.chmod(stage_dir, 0o700)
        out_path = Path(stage_dir) / out_name
        cmd = [
            sys.executable,
            "-B",
            str(assembler),
            "--source",
            str(source),
            "--expect-sha",
            expect_preimage_sha,
            "--staging-root",
            stage_dir,
            "--out",
            str(out_path),
        ]
        res = subprocess.run(cmd, text=True, capture_output=True, check=False)
        if res.returncode != 0:
            detail = (res.stderr or res.stdout).strip()
            raise TransactionError(f"{label} assembly failed: {detail}")
        check_file(out_path, expected_rendered_sha, 0o644, f"rendered {label}")
        return out_path.read_bytes()


def prepare_candidates(home: Path, policy: ReleasePolicy) -> dict[str, dict]:
    """Validate all pinned sources and render keymaps.conf + kitty.conf."""
    manifest_entries = load_pinned_manifest()
    candidates: dict[str, dict] = {}

    for m_rel, target_rel in MANIFEST_TARGET_MAP.items():
        info = manifest_entries[m_rel]
        data = info["path"].read_bytes()
        if sha256_bytes(data) != info["sha"]:
            raise TransactionError(f"staged {target_rel} sha changed during read")
        candidates[target_rel] = {
            "data": data,
            "sha": info["sha"],
            "mode": info["mode"],
            "source": str(info["path"]),
        }

    for target_rel, (src_path, expected_sha, expected_mode) in NON_MANIFEST_CANDIDATES.items():
        check_repo_chain(src_path)
        check_file(src_path, expected_sha, expected_mode, f"staged {target_rel}")
        data = src_path.read_bytes()
        if sha256_bytes(data) != expected_sha:
            raise TransactionError(f"staged {target_rel} sha changed during read")
        candidates[target_rel] = {
            "data": data,
            "sha": expected_sha,
            "mode": expected_mode,
            "source": str(src_path),
        }

    keymaps_pre = policy.preimages[".config/tmux/conf/keymaps.conf"]
    assert keymaps_pre.sha is not None
    keymaps_bytes = render_with_assembler(
        assembler=manifest_entries[ASSEMBLE_KEYMAPS_REL]["path"],
        assembler_sha=ASSEMBLE_KEYMAPS_SHA,
        source=home / ".config/tmux/conf/keymaps.conf",
        expect_preimage_sha=keymaps_pre.sha,
        expected_rendered_sha=policy.rendered_keymaps_sha,
        out_name="keymaps.conf",
        label=".config/tmux/conf/keymaps.conf",
    )
    candidates[".config/tmux/conf/keymaps.conf"] = {
        "data": keymaps_bytes,
        "sha": policy.rendered_keymaps_sha,
        "mode": 0o644,
        "source": str(manifest_entries[ASSEMBLE_KEYMAPS_REL]["path"]),
    }

    kitty_pre = policy.preimages[".config/kitty/kitty.conf"]
    assert kitty_pre.sha is not None
    kitty_bytes = render_with_assembler(
        assembler=ASSEMBLE_KITTY_PATH,
        assembler_sha=ASSEMBLE_KITTY_SHA,
        source=home / ".config/kitty/kitty.conf",
        expect_preimage_sha=kitty_pre.sha,
        expected_rendered_sha=policy.rendered_kitty_sha,
        out_name="kitty.conf",
        label=".config/kitty/kitty.conf",
    )
    candidates[".config/kitty/kitty.conf"] = {
        "data": kitty_bytes,
        "sha": policy.rendered_kitty_sha,
        "mode": 0o644,
        "source": str(ASSEMBLE_KITTY_PATH),
    }

    if set(candidates) != set(ORDER):
        raise TransactionError("candidate set does not match managed target allowlist")
    return candidates


def _ensure_private_chain(home: Path, parts: tuple[str, ...]) -> Path:
    current = home
    private_parts = {"ude-core", "backups"}
    for part in parts:
        current = current / part
        if current.is_symlink():
            raise TransactionError(f"refusing symlinked state directory: {current}")
        if os.path.lexists(current):
            st = os.lstat(current)
            check_safe_dir_stat(current, st, "state directory")
        else:
            mode = 0o700 if part in private_parts else 0o755
            current.mkdir(mode=mode)
            os.chmod(current, mode)
        if part in private_parts:
            actual = mode_of(current)
            if actual & 0o077:
                raise TransactionError(
                    f"state directory is not private: {current} mode {actual:04o}"
                )
    return current


def ensure_state_dir(home: Path) -> Path:
    """Ensure private state directory exists under HOME without creating backups."""
    return _ensure_private_chain(home, STATE_REL.parts)


def ensure_state_dirs(home: Path) -> Path:
    """Ensure private state and backup directories exist under HOME."""
    return _ensure_private_chain(home, STATE_REL.parts + ("backups",))


@contextmanager
def single_writer_lock(home: Path) -> Iterator[None]:
    """Acquire an exclusive non-blocking lock so only one writer mutates HOME."""
    ensure_state_dir(home)
    lock_path = home / LOCK_REL
    if lock_path.is_symlink():
        raise TransactionError(f"refusing symlinked lock file: {lock_path}")
    flags = os.O_CREAT | os.O_RDWR | getattr(os, "O_NOFOLLOW", 0)
    fd = os.open(lock_path, flags, 0o600)
    try:
        st = os.fstat(fd)
        if not stat.S_ISREG(st.st_mode):
            raise TransactionError(f"lock path is not a regular file: {lock_path}")
        if st.st_uid != os.geteuid():
            raise TransactionError(f"lock file owned by unexpected uid: {lock_path}")
        if stat.S_IMODE(st.st_mode) & 0o077:
            os.fchmod(fd, 0o600)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError as exc:
            raise TransactionError(
                f"single-writer lock held by another process: {lock_path}"
            ) from exc
        try:
            yield
        finally:
            try:
                fcntl.flock(fd, fcntl.LOCK_UN)
            except OSError:
                pass
    finally:
        os.close(fd)


def ensure_dir_chain_for_file(home: Path, rel: str, created_dirs: list[str] | None = None) -> None:
    rel_parent = Path(rel).parent
    check_parent_chain(home, rel_parent)
    current = home
    for part in rel_parent.parts:
        current = current / part
        if current.is_symlink():
            raise TransactionError(f"refusing symlinked parent: {current}")
        if os.path.lexists(current):
            check_safe_dir_stat(current, os.lstat(current), "target parent")
        else:
            current.mkdir(mode=0o755)
            os.chmod(current, 0o755)
            fsync_dir(current.parent)
            if created_dirs is not None:
                created_dirs.append(str(current.relative_to(home)))


def atomic_write_bytes(dest: Path, data: bytes, mode: int, expected_sha: str) -> None:
    if sha256_bytes(data) != expected_sha:
        raise TransactionError(f"data digest mismatch before writing {dest}")
    if dest.parent.is_symlink() or not dest.parent.is_dir():
        raise TransactionError(f"unsafe destination parent: {dest.parent}")
    fd, tmp_name = tempfile.mkstemp(prefix=".ude-core-", dir=str(dest.parent))
    tmp = Path(tmp_name)
    try:
        with os.fdopen(fd, "wb") as out:
            out.write(data)
            out.flush()
            os.fsync(out.fileno())
        if sha256_file(tmp) != expected_sha:
            raise TransactionError(f"staged bytes mismatch before replace: {dest}")
        os.chmod(tmp, mode)
        os.replace(tmp, dest)
        fsync_dir(dest.parent)
    finally:
        if os.path.lexists(tmp):
            tmp.unlink(missing_ok=True)


def create_backup(
    home: Path, candidates: dict[str, dict], policy: ReleasePolicy
) -> tuple[str, dict]:
    base = ensure_state_dirs(home)
    for _ in range(20):
        backup_id = (
            datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
            + "-"
            + uuid.uuid4().hex[:8]
        )
        backup_dir = base / backup_id
        try:
            backup_dir.mkdir(mode=0o700)
            os.chmod(backup_dir, 0o700)
            break
        except FileExistsError:
            continue
    else:
        raise TransactionError("unable to allocate a unique backup ID")

    try:
        files: list[dict] = []
        for rel in ORDER:
            pre = policy.preimages[rel]
            cand = candidates[rel]
            target = home / rel
            item = {
                "path": rel,
                "pre_state": pre.state,
                "pre_sha": pre.sha,
                "pre_mode": pre.mode,
                "installed_sha": cand["sha"],
                "installed_mode": cand["mode"],
                "backup": None,
            }
            if pre.state == "file":
                assert pre.sha is not None
                backup_name = BACKUP_FILE_NAMES[rel]
                pre_bytes = target.read_bytes()
                if sha256_bytes(pre_bytes) != pre.sha:
                    raise TransactionError(f"preimage {rel} changed while backing up")
                atomic_write_bytes(
                    backup_dir / backup_name, pre_bytes, 0o600, pre.sha
                )
                item["backup"] = backup_name
            files.append(item)

        manifest = {
            "version": 1,
            "id": backup_id,
            "created": datetime.now(timezone.utc).isoformat(),
            "home": str(home),
            "manifest_sha256": PINNED_MANIFEST_SHA,
            "dependency": {
                "path": DEPENDENCY_REL,
                "sha": policy.dependency_sha,
                "mode": policy.dependency_mode,
            },
            "created_dirs": [],
            "files": files,
        }
        payload = (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode("utf-8")
        atomic_write_bytes(
            backup_dir / "manifest.json", payload, 0o600, sha256_bytes(payload)
        )
        os.chmod(backup_dir, 0o700)
        fsync_dir(backup_dir)
        return backup_id, manifest
    except Exception:
        shutil.rmtree(backup_dir, ignore_errors=True)
        raise


def update_manifest_created_dirs(backup_dir: Path, manifest: dict, created_dirs: list[str]) -> None:
    if not created_dirs:
        return
    manifest["created_dirs"] = list(created_dirs)
    payload = (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode("utf-8")
    atomic_write_bytes(
        backup_dir / "manifest.json", payload, 0o600, sha256_bytes(payload)
    )


def load_manifest(home: Path, backup_id: str) -> tuple[Path, dict]:
    if not BACKUP_ID_RE.fullmatch(backup_id):
        raise TransactionError(f"invalid backup ID: {backup_id!r}")
    check_parent_chain(home, BACKUP_REL)
    for part in ("ude-core", "backups"):
        sub = home / STATE_REL if part == "ude-core" else home / BACKUP_REL
        if sub.is_symlink() or not sub.is_dir():
            raise TransactionError(f"invalid state directory: {sub}")
        if mode_of(sub) & 0o077:
            raise TransactionError(f"state directory is not private: {sub}")

    backup_dir = home / BACKUP_REL / backup_id
    if backup_dir.is_symlink():
        raise TransactionError(f"backup directory is a symlink: {backup_dir}")
    if not backup_dir.is_dir():
        raise TransactionError(f"backup not found: {backup_dir}")
    check_safe_dir_stat(backup_dir, os.lstat(backup_dir), "backup directory")
    if mode_of(backup_dir) & 0o077:
        raise TransactionError(f"backup directory is not private: {backup_dir}")

    manifest_path = backup_dir / "manifest.json"
    st = check_regular(manifest_path, "receipt manifest")
    if stat.S_IMODE(st.st_mode) & 0o077:
        raise TransactionError(f"receipt manifest is not private: {manifest_path}")
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise TransactionError(f"cannot read receipt manifest: {exc}") from exc

    if manifest.get("version") != 1:
        raise TransactionError("unsupported receipt manifest version")
    if manifest.get("id") != backup_id:
        raise TransactionError("receipt ID does not match directory")
    if manifest.get("home") != str(home):
        raise TransactionError("receipt HOME does not match supplied HOME")
    if manifest.get("manifest_sha256") != PINNED_MANIFEST_SHA:
        raise TransactionError("receipt routing-headless manifest SHA mismatch")

    files = manifest.get("files")
    if not isinstance(files, list) or [item.get("path") for item in files] != list(ORDER):
        raise TransactionError("receipt files do not match exact UDE-03 target order")

    allowed = {"manifest.json"}
    for item in files:
        rel = item["path"]
        pre_state = item.get("pre_state")
        backup = item.get("backup")
        if pre_state == "file":
            if backup != BACKUP_FILE_NAMES.get(rel):
                raise TransactionError(f"unexpected backup name for {rel}: {backup!r}")
            allowed.add(backup)
        elif pre_state == "absent":
            if backup is not None:
                raise TransactionError(f"absent preimage {rel} must not name a backup file")
        else:
            raise TransactionError(f"unsupported pre_state for {rel}: {pre_state!r}")

    for child in backup_dir.iterdir():
        if child.name not in allowed:
            raise TransactionError(f"unexpected file in backup directory: {child}")
    return backup_dir, manifest


def cleanup_created_dirs(home: Path, created_dirs: list[str]) -> None:
    for rel_dir in reversed(created_dirs):
        path = home / rel_dir
        if path.is_symlink() or not path.is_dir():
            continue
        try:
            path.rmdir()
            fsync_dir(path.parent)
        except OSError:
            pass


def recover_installed(
    home: Path,
    backup_id: str,
    installed: list[str],
    candidates: dict[str, dict],
    created_dirs: list[str],
) -> tuple[list[str], list[str]]:
    """Reverse-restore only targets actually written by this transaction run.

    Targets not yet written are never touched.  Written targets whose bytes or
    mode changed since this run wrote them are reported as conflicts and kept.
    """
    if not installed:
        cleanup_created_dirs(home, created_dirs)
        return [], []
    try:
        backup_dir, manifest = load_manifest(home, backup_id)
    except Exception as exc:
        return [], [f"manifest: {exc}"]

    by_path = {item["path"]: item for item in manifest["files"]}
    recovered: list[str] = []
    conflicts: list[str] = []
    for rel in reversed(installed):
        item = by_path.get(rel)
        if item is None:
            conflicts.append(f"{rel}: missing from receipt")
            continue
        target = home / rel
        cand = candidates[rel]
        try:
            check_parent_chain(home, Path(rel).parent)
            if (
                target.is_symlink()
                or not os.path.lexists(target)
                or not stat.S_ISREG(os.lstat(target).st_mode)
                or sha256_file(target) != cand["sha"]
                or mode_of(target) != cand["mode"]
            ):
                conflicts.append(f"{rel}: changed since this run wrote it")
                continue
        except Exception as exc:
            conflicts.append(f"{rel}: {exc}")
            continue

        try:
            if item["pre_state"] == "file":
                backup_file = backup_dir / item["backup"]
                check_regular(backup_file, f"backup {rel}")
                data = backup_file.read_bytes()
                atomic_write_bytes(target, data, item["pre_mode"], item["pre_sha"])
                check_file(target, item["pre_sha"], item["pre_mode"], f"recovered {rel}")
            else:
                target.unlink()
                if target.is_symlink() or os.path.lexists(target):
                    raise TransactionError(f"failed to remove {target}")
                fsync_dir(target.parent)
            recovered.append(rel)
        except Exception as exc:
            conflicts.append(f"{rel}: recovery failed: {exc}")

    if not conflicts:
        cleanup_created_dirs(home, created_dirs)
    return recovered, conflicts


def do_install(
    home: Path,
    apply: bool,
    policy: ReleasePolicy = REAL_POLICY,
) -> str | None:
    validate_dependency(home, policy)
    validate_preimages(home, policy)
    candidates = prepare_candidates(home, policy)

    if not apply:
        print(f"PLAN install home={home}")
        print(
            f"  dependency {DEPENDENCY_REL}: sha {policy.dependency_sha} "
            f"mode {policy.dependency_mode:04o} (unchanged)"
        )
        for rel in ORDER:
            pre = policy.preimages[rel]
            cand = candidates[rel]
            if pre.state == "file":
                assert pre.mode is not None
                print(
                    f"  {rel}: {pre.sha} mode {pre.mode:04o} -> "
                    f"{cand['sha']} mode {cand['mode']:04o}"
                )
            else:
                print(
                    f"  {rel}: absent -> {cand['sha']} mode {cand['mode']:04o}"
                )
        print(f"  backup: would create under {home / BACKUP_REL}/<timestamp-id>")
        print("DRY-RUN install: no files changed")
        return None

    with single_writer_lock(home):
        validate_dependency(home, policy)
        validate_preimages(home, policy)
        backup_id, manifest = create_backup(home, candidates, policy)
        backup_dir = home / BACKUP_REL / backup_id
        installed: list[str] = []
        created_dirs: list[str] = []
        try:
            for rel in ORDER:
                target = home / rel
                ensure_dir_chain_for_file(home, rel, created_dirs)
                validate_dependency(home, policy)
                validate_preimage(home, rel, policy)
                cand = candidates[rel]
                atomic_write_bytes(target, cand["data"], cand["mode"], cand["sha"])
                # Record immediately after atomic os.replace so recovery owns it.
                installed.append(rel)
                check_file(target, cand["sha"], cand["mode"], f"installed {rel}")
            update_manifest_created_dirs(backup_dir, manifest, created_dirs)
            validate_dependency(home, policy)
            print(f"INSTALLED backup_id={backup_id}")
            for rel in ORDER:
                print(
                    f"  {rel}: {candidates[rel]['sha']} mode {candidates[rel]['mode']:04o}"
                )
            return backup_id
        except Exception as exc:
            update_manifest_created_dirs(backup_dir, manifest, created_dirs)
            recovered, conflicts = recover_installed(
                home, backup_id, installed, candidates, created_dirs
            )
            note = f"backup_id={backup_id}"
            if recovered:
                note += f"; recovered={','.join(recovered)}"
            if conflicts:
                note += f"; conflicts={','.join(conflicts)}"
            print(f"install failed: {note}", file=sys.stderr)
            raise TransactionError(f"install failed: {exc}; {note}") from exc


def check_rollback_inputs(home: Path, backup_dir: Path, manifest: dict) -> None:
    for item in manifest["files"]:
        rel = item["path"]
        target = home / rel
        check_parent_chain(home, Path(rel).parent)
        check_file(
            target,
            item["installed_sha"],
            item["installed_mode"],
            f"installed {rel} (changed since install; refusing rollback)",
        )
        if item["pre_state"] == "file":
            backup_path = backup_dir / item["backup"]
            st = check_regular(backup_path, f"backup {rel}")
            if stat.S_IMODE(st.st_mode) & 0o077:
                raise TransactionError(f"backup file is not private: {backup_path}")
            check_file(
                backup_path,
                item["pre_sha"],
                stat.S_IMODE(st.st_mode),
                f"backup {rel}",
            )


def do_rollback(home: Path, backup_id: str, apply: bool) -> None:
    backup_dir, manifest = load_manifest(home, backup_id)
    check_rollback_inputs(home, backup_dir, manifest)

    if not apply:
        print(f"PLAN rollback home={home} backup_id={backup_id}")
        for item in reversed(manifest["files"]):
            if item["pre_state"] == "file":
                print(
                    f"  {item['path']}: {item['installed_sha']} -> "
                    f"{item['pre_sha']} mode {item['pre_mode']:04o}"
                )
            else:
                print(f"  {item['path']}: remove installed file")
        print("DRY-RUN rollback: no files changed")
        return

    with single_writer_lock(home):
        backup_dir, manifest = load_manifest(home, backup_id)
        check_rollback_inputs(home, backup_dir, manifest)
        for item in reversed(manifest["files"]):
            rel = item["path"]
            target = home / rel
            check_parent_chain(home, Path(rel).parent)
            check_file(
                target,
                item["installed_sha"],
                item["installed_mode"],
                f"installed {rel}",
            )
            if item["pre_state"] == "file":
                data = (backup_dir / item["backup"]).read_bytes()
                atomic_write_bytes(target, data, item["pre_mode"], item["pre_sha"])
                check_file(
                    target,
                    item["pre_sha"],
                    item["pre_mode"],
                    f"restored {rel}",
                )
            else:
                target.unlink()
                if target.is_symlink() or os.path.lexists(target):
                    raise TransactionError(f"failed to remove {target}")
                fsync_dir(target.parent)
        cleanup_created_dirs(home, manifest.get("created_dirs", []))
        print(f"ROLLED_BACK backup_id={backup_id}")


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Deploy or roll back the 16 UDE-03 core release files."
    )
    parser.add_argument(
        "--home",
        default=str(Path.home()),
        help="absolute HOME whose UDE-03 core paths are managed",
    )
    parser.add_argument(
        "--apply",
        action="store_true",
        help="perform the install or rollback under single-writer lock (default is dry-run)",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="explicitly request a dry run (the default)",
    )
    parser.add_argument(
        "--rollback",
        metavar="BACKUP_ID",
        help="roll back the named backup ID in reverse order",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.apply and args.dry_run:
        print("error: --apply and --dry-run are mutually exclusive", file=sys.stderr)
        return 2
    try:
        home = validate_home(args.home)
        if args.rollback:
            do_rollback(home, args.rollback, apply=args.apply)
        else:
            do_install(home, apply=args.apply, policy=REAL_POLICY)
        return 0
    except TransactionError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
