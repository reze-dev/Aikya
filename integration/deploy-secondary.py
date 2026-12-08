#!/usr/bin/env python3
"""Narrow, user-level deploy/rollback for the UDE-02 secondary shell files.

Exactly three targets under an absolute HOME:

  .config/nushell/config.nu
  .config/starship.toml
  .local/bin/nu

The helper verifies frozen preimages and staged candidates, creates a private
timestamped backup, then replaces files atomically.  Rollback is explicit about
the backup ID and refuses if any target changed since installation.

Usage (defaults to a dry run):

  deploy-secondary.py --home "$HOME"                # preview install
  deploy-secondary.py --home "$HOME" --apply        # install
  deploy-secondary.py --home "$HOME" --rollback ID  # preview rollback
  deploy-secondary.py --home "$HOME" --rollback ID --apply
  deploy-secondary.py --self-test                   # isolated fixture smoke

No root, network, package manager, or changes outside the three targets and
the private backup directory are used.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import stat
import sys
import tempfile
import uuid
from datetime import datetime, timezone
from pathlib import Path

ORDER = (
    ".config/nushell/config.nu",
    ".config/starship.toml",
    ".local/bin/nu",
)

PREIMAGES = {
    ".config/nushell/config.nu": {
        "state": "file",
        "sha": "9e9b33444dd44f437a61141eab3142ac836435e3afd876ac4fb244930e297c3d",
        "mode": 0o755,
    },
    ".config/starship.toml": {
        "state": "file",
        "sha": "1afc137e7695e3c51a032841c67f2035a24ee173cc83e23f52674f287e6f5da7",
        "mode": 0o755,
    },
    ".local/bin/nu": {
        "state": "absent",
        "sha": None,
        "mode": None,
    },
}

STAGED = {
    ".config/nushell/config.nu": {
        "sha": "606cb7909dec35c2f980035117ca0f4311e568b401e6a480851ac76c9bec5694",
        "mode": 0o755,
    },
    ".config/starship.toml": {
        "sha": "fdc27947123689299d1d532cb772f8e043df6cbee6e9b69397cb5c0096d2ebde",
        "mode": 0o755,
    },
    ".local/bin/nu": {
        "sha": "2e8cf9091845a70f7132f932f11647fc0326322818e2cdc5ee88e2007b760db5",
        "mode": 0o755,
    },
}

NU_DEFAULT = "/tmp/opencode/ude-nu117.hGwLLQ/nu"
BACKUP_REL = Path(".local/state/ude-secondary/backups")
BACKUP_ID_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,199}$")


class DeployError(Exception):
    """A guarded operation refused or failed."""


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


def validate_home(raw: str) -> Path:
    expanded = Path(os.path.expanduser(raw))
    if not expanded.is_absolute():
        raise DeployError("HOME must be an absolute path")
    home = Path(os.path.abspath(expanded))
    if home.is_symlink():
        raise DeployError(f"HOME is a symlink: {home}")
    if not home.exists() or not home.is_dir():
        raise DeployError(f"HOME is not a directory: {home}")
    return home


def check_parent_chain(home: Path, rel_parent: Path) -> None:
    current = home
    for part in rel_parent.parts:
        current = current / part
        if current.is_symlink():
            raise DeployError(f"refusing symlinked parent: {current}")
        if current.exists() and not current.is_dir():
            raise DeployError(f"parent is not a directory: {current}")


def ensure_dir_chain(home: Path, rel_parent: Path, mode: int) -> None:
    check_parent_chain(home, rel_parent)
    current = home
    for part in rel_parent.parts:
        current = current / part
        if current.is_symlink():
            raise DeployError(f"refusing symlinked parent: {current}")
        if current.exists():
            if not current.is_dir():
                raise DeployError(f"parent is not a directory: {current}")
        else:
            current.mkdir(mode=mode)


def check_regular(path: Path, label: str) -> None:
    if path.is_symlink():
        raise DeployError(f"{label} is a symlink: {path}")
    try:
        st = os.lstat(path)
    except FileNotFoundError as exc:
        raise DeployError(f"{label} is missing: {path}") from exc
    if not stat.S_ISREG(st.st_mode):
        raise DeployError(f"{label} is not a regular file: {path}")


def check_file(path: Path, sha: str, mode: int, label: str) -> None:
    check_regular(path, label)
    actual = sha256_file(path)
    if actual != sha:
        raise DeployError(
            f"{label} sha mismatch: {actual} != expected {sha} ({path})"
        )
    actual_mode = mode_of(path)
    if actual_mode != mode:
        raise DeployError(
            f"{label} mode mismatch: {actual_mode:o} != expected {mode:o} ({path})"
        )


def validate_preimage(home: Path, rel: str) -> None:
    spec = PREIMAGES[rel]
    target = home / rel
    check_parent_chain(home, Path(rel).parent)
    if spec["state"] == "file":
        check_file(target, spec["sha"], spec["mode"], f"preimage {rel}")
    else:
        if os.path.lexists(target):
            raise DeployError(f"preimage {rel} must be absent: {target}")
        if target.is_symlink():
            raise DeployError(f"preimage {rel} is a symlink: {target}")


def validate_preimages(home: Path) -> None:
    for rel in ORDER:
        validate_preimage(home, rel)


def validate_sources(nu_source: str) -> dict[str, dict]:
    repo = Path(__file__).resolve().parent.parent
    paths = {
        ".config/nushell/config.nu": repo / "nushell/config.nu",
        ".config/starship.toml": repo / "starship.toml",
        ".local/bin/nu": Path(os.path.abspath(os.path.expanduser(nu_source))),
    }
    sources: dict[str, dict] = {}
    for rel in ORDER:
        path = paths[rel]
        spec = STAGED[rel]
        check_regular(path, f"staged {rel}")
        actual = sha256_file(path)
        if actual != spec["sha"]:
            raise DeployError(
                f"staged {rel} sha mismatch: {actual} != frozen {spec['sha']} ({path})"
            )
        if rel == ".local/bin/nu" and not os.access(path, os.X_OK):
            raise DeployError(f"staged Nu is not executable: {path}")
        sources[rel] = {"path": path, "sha": spec["sha"], "mode": spec["mode"]}
    return sources


def ensure_backup_dirs(home: Path) -> Path:
    current = home
    private_parts = {"ude-secondary", "backups"}
    for part in (".local", "state", "ude-secondary", "backups"):
        current = current / part
        if current.is_symlink():
            raise DeployError(f"refusing symlinked backup directory: {current}")
        if current.exists():
            if not current.is_dir():
                raise DeployError(f"backup path is not a directory: {current}")
        else:
            current.mkdir(mode=0o700)
        if part in private_parts:
            actual = mode_of(current)
            if actual & 0o077:
                raise DeployError(
                    f"backup directory is not private: {current} mode {actual:o}"
                )
    return home / BACKUP_REL


def atomic_copy(src: Path, dest: Path, mode: int, expected_sha: str) -> None:
    ensure_dir_chain_for_file(dest)
    fd, tmp_name = tempfile.mkstemp(prefix=".ude-secondary-", dir=str(dest.parent))
    tmp = Path(tmp_name)
    try:
        digest = hashlib.sha256()
        with os.fdopen(fd, "wb") as out, open(src, "rb") as inp:
            while True:
                chunk = inp.read(1024 * 1024)
                if not chunk:
                    break
                digest.update(chunk)
                out.write(chunk)
            out.flush()
            os.fsync(out.fileno())
        if digest.hexdigest() != expected_sha:
            raise DeployError(f"copied bytes do not match expected sha for {dest}")
        os.chmod(tmp, mode)
        os.replace(tmp, dest)
        fsync_dir(dest.parent)
    finally:
        if tmp.exists():
            tmp.unlink(missing_ok=True)


def atomic_write_bytes(dest: Path, data: bytes, mode: int) -> None:
    ensure_dir_chain_for_file(dest)
    fd, tmp_name = tempfile.mkstemp(prefix=".ude-secondary-", dir=str(dest.parent))
    tmp = Path(tmp_name)
    try:
        with os.fdopen(fd, "wb") as out:
            out.write(data)
            out.flush()
            os.fsync(out.fileno())
        os.chmod(tmp, mode)
        os.replace(tmp, dest)
        fsync_dir(dest.parent)
    finally:
        if tmp.exists():
            tmp.unlink(missing_ok=True)


def ensure_dir_chain_for_file(dest: Path) -> None:
    # Directories here have already passed the symlink/type preflight.  Create
    # any missing leaf parents only (for example .local/bin on first install).
    missing = []
    current = dest.parent
    while not current.exists():
        missing.append(current)
        current = current.parent
    if current.is_symlink() or not current.is_dir():
        raise DeployError(f"unusable destination parent: {current}")
    for directory in reversed(missing):
        if directory.is_symlink():
            raise DeployError(f"refusing symlinked parent: {directory}")
        directory.mkdir(mode=0o755)


def create_backup(home: Path, sources: dict[str, dict]) -> tuple[str, dict]:
    base = ensure_backup_dirs(home)
    for _ in range(20):
        backup_id = (
            datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
            + "-"
            + uuid.uuid4().hex[:8]
        )
        backup_dir = base / backup_id
        try:
            backup_dir.mkdir(mode=0o700)
            break
        except FileExistsError:
            continue
    else:
        raise DeployError("unable to allocate a unique backup ID")

    try:
        files = []
        for rel in ORDER:
            pre = PREIMAGES[rel]
            staged = sources[rel]
            target = home / rel
            item = {
                "path": rel,
                "pre_state": pre["state"],
                "pre_sha": pre["sha"],
                "pre_mode": pre["mode"],
                "installed_sha": staged["sha"],
                "installed_mode": staged["mode"],
                "backup": None,
            }
            if pre["state"] == "file":
                backup_name = target.name
                atomic_copy(
                    target, backup_dir / backup_name, 0o600, pre["sha"]
                )
                item["backup"] = backup_name
            files.append(item)

        manifest = {
            "version": 1,
            "id": backup_id,
            "created": datetime.now(timezone.utc).isoformat(),
            "home": str(home),
            "files": files,
        }
        payload = (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode()
        atomic_write_bytes(backup_dir / "manifest.json", payload, 0o600)
        os.chmod(backup_dir, 0o700)
        return backup_id, manifest
    except Exception:
        shutil.rmtree(backup_dir, ignore_errors=True)
        raise


def load_manifest(home: Path, backup_id: str) -> tuple[Path, dict]:
    if not BACKUP_ID_RE.fullmatch(backup_id):
        raise DeployError(f"invalid backup ID: {backup_id!r}")
    backup_dir = home / BACKUP_REL / backup_id
    check_parent_chain(home, BACKUP_REL)
    if backup_dir.is_symlink():
        raise DeployError(f"backup directory is a symlink: {backup_dir}")
    if not backup_dir.is_dir():
        raise DeployError(f"backup not found: {backup_dir}")
    manifest_path = backup_dir / "manifest.json"
    check_regular(manifest_path, "manifest")
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise DeployError(f"cannot read manifest: {exc}") from exc

    if manifest.get("version") != 1:
        raise DeployError("unsupported manifest version")
    if manifest.get("id") != backup_id:
        raise DeployError("manifest ID does not match directory")
    if manifest.get("home") != str(home):
        raise DeployError("manifest HOME does not match supplied HOME")

    files = manifest.get("files")
    if not isinstance(files, list) or len(files) != len(ORDER):
        raise DeployError("manifest does not describe exactly three files")
    seen = set()
    for item in files:
        rel = item.get("path")
        if rel not in PREIMAGES or rel in seen:
            raise DeployError(f"unexpected manifest path: {rel!r}")
        seen.add(rel)
    if seen != set(ORDER):
        raise DeployError("manifest paths do not match the allowlist")

    allowed = {"manifest.json"}
    for item in files:
        backup = item.get("backup")
        if backup is not None:
            if not isinstance(backup, str) or "/" in backup or backup in (".", ".."):
                raise DeployError(f"unsafe backup filename: {backup!r}")
            allowed.add(backup)
    for child in backup_dir.iterdir():
        if child.name not in allowed:
            raise DeployError(f"unexpected file in backup: {child}")
    return backup_dir, manifest


def check_installed(home: Path, manifest: dict) -> None:
    for item in manifest["files"]:
        rel = item["path"]
        target = home / rel
        check_parent_chain(home, Path(rel).parent)
        check_file(
            target,
            item["installed_sha"],
            item["installed_mode"],
            f"installed {rel}",
        )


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
            backup = item.get("backup")
            if not isinstance(backup, str):
                raise DeployError(f"missing backup file for {rel}")
            check_file(
                backup_dir / backup,
                item["pre_sha"],
                mode_of(backup_dir / backup),
                f"backup {rel}",
            )
        elif item["pre_state"] != "absent":
            raise DeployError(f"unsupported preimage state for {rel}")


def recover_installed(
    home: Path, backup_id: str, installed: list[str], sources: dict[str, dict]
) -> tuple[list[str], list[str]]:
    """Restore only targets this run actually replaced, in reverse order.

    A target is restored only while it still carries this transaction's
    installed bytes and mode.  A later edit is reported as a conflict and left
    untouched; Nu is removed only if this run installed it.
    """
    if not installed:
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
            conflicts.append(f"{rel}: not in manifest")
            continue
        target = home / rel
        staged = sources[rel]
        try:
            check_parent_chain(home, Path(rel).parent)
            if (
                target.is_symlink()
                or not target.is_file()
                or sha256_file(target) != staged["sha"]
                or mode_of(target) != staged["mode"]
            ):
                conflicts.append(f"{rel}: changed since this run wrote it")
                continue
        except Exception as exc:
            conflicts.append(f"{rel}: {exc}")
            continue

        try:
            if item["pre_state"] == "file":
                atomic_copy(
                    backup_dir / item["backup"],
                    target,
                    item["pre_mode"],
                    item["pre_sha"],
                )
                check_file(
                    target,
                    item["pre_sha"],
                    item["pre_mode"],
                    f"recovered {rel}",
                )
            else:
                target.unlink()
                if os.path.lexists(target):
                    raise DeployError(f"failed to remove {target}")
            recovered.append(rel)
        except Exception as exc:
            conflicts.append(f"{rel}: recovery failed: {exc}")
    return recovered, conflicts


def do_install(home: Path, nu_source: str, apply: bool) -> str | None:
    validate_preimages(home)
    sources = validate_sources(nu_source)

    if not apply:
        print(f"PLAN install home={home}")
        for rel in ORDER:
            target = home / rel
            spec = PREIMAGES[rel]
            if spec["state"] == "file":
                print(
                    f"  {rel}: {spec['sha']} mode {spec['mode']:o} -> "
                    f"{sources[rel]['sha']} mode {sources[rel]['mode']:o}"
                )
            else:
                print(
                    f"  {rel}: absent -> {sources[rel]['sha']} "
                    f"mode {sources[rel]['mode']:o}"
                )
            print(f"    target={target}")
        print(f"  backup: would create under {home / BACKUP_REL}/<timestamp-id>")
        print("DRY-RUN install: no files changed")
        return None

    backup_id, _manifest = create_backup(home, sources)
    installed: list[str] = []
    try:
        for rel in ORDER:
            target = home / rel
            ensure_dir_chain(home, Path(rel).parent, 0o755)
            # Recheck immediately before this target's replacement: another
            # edit may have arrived after the initial preflight or backup.
            validate_preimage(home, rel)
            atomic_copy(
                sources[rel]["path"], target, sources[rel]["mode"], sources[rel]["sha"]
            )
            # os.replace succeeded inside atomic_copy.  Record it before the
            # secondary verification so recovery covers this target.
            installed.append(rel)
            check_file(
                target,
                sources[rel]["sha"],
                sources[rel]["mode"],
                f"installed {rel}",
            )
        print(f"INSTALLED backup_id={backup_id}")
        for rel in ORDER:
            print(f"  {rel}: {sources[rel]['sha']} mode {sources[rel]['mode']:o}")
        return backup_id
    except Exception as exc:
        recovered, conflicts = recover_installed(home, backup_id, installed, sources)
        note = f"backup_id={backup_id}"
        if recovered:
            note += f"; recovered={','.join(recovered)}"
        if conflicts:
            note += f"; conflicts={','.join(conflicts)}"
        print(f"install failed: {note}", file=sys.stderr)
        raise DeployError(f"install failed: {exc}; {note}") from exc


def do_rollback(home: Path, backup_id: str, apply: bool) -> None:
    backup_dir, manifest = load_manifest(home, backup_id)
    check_rollback_inputs(home, backup_dir, manifest)

    if not apply:
        print(f"PLAN rollback home={home} backup_id={backup_id}")
        for item in manifest["files"]:
            if item["pre_state"] == "file":
                print(
                    f"  {item['path']}: {item['installed_sha']} -> "
                    f"{item['pre_sha']} mode {item['pre_mode']:o}"
                )
            else:
                print(f"  {item['path']}: remove installed file")
        print("DRY-RUN rollback: no files changed")
        return

    for item in manifest["files"]:
        target = home / item["path"]
        if item["pre_state"] == "file":
            atomic_copy(
                backup_dir / item["backup"],
                target,
                item["pre_mode"],
                item["pre_sha"],
            )
            check_file(
                target,
                item["pre_sha"],
                item["pre_mode"],
                f"restored {item['path']}",
            )
        else:
            target.unlink()
            if os.path.lexists(target):
                raise DeployError(f"failed to remove {target}")
    print(f"ROLLED_BACK backup_id={backup_id}")


def self_test() -> int:
    passes = 0
    failures: list[str] = []

    def check(condition: bool, label: str) -> None:
        nonlocal passes
        if condition:
            passes += 1
            print(f"PASS  {label}")
        else:
            failures.append(label)
            print(f"FAIL  {label}")

    def expect_refusal(func, label: str, needle: str = "") -> None:
        try:
            func()
        except DeployError as exc:
            if needle and needle not in str(exc):
                check(False, f"{label} (wrong error: {exc})")
            else:
                check(True, label)
        else:
            check(False, f"{label} (operation unexpectedly succeeded)")

    real_home = Path(os.path.abspath(os.path.expanduser("~")))
    live_before = snapshot_live(real_home)

    for rel, spec in PREIMAGES.items():
        target = real_home / rel
        if spec["state"] == "file":
            check(
                target.is_file()
                and not target.is_symlink()
                and sha256_file(target) == spec["sha"]
                and mode_of(target) == spec["mode"],
                f"live preimage {rel}",
            )
        else:
            check(not os.path.lexists(target), f"live preimage {rel} absent")

    base_tmp = Path("/tmp/opencode")
    if not base_tmp.is_dir():
        base_tmp = None
    fixtures = []
    try:
        fixture = Path(tempfile.mkdtemp(prefix="ude-secondary-selftest-", dir=base_tmp))
        fixtures.append(fixture)
        copy_preimages(real_home, fixture)
        sources = validate_sources(NU_DEFAULT)

        before = tree_snapshot(fixture)
        check(do_install(fixture, NU_DEFAULT, apply=False) is None, "dry-run exits")
        check(tree_snapshot(fixture) == before, "dry-run leaves fixture unchanged")
        check(not (fixture / BACKUP_REL).exists(), "dry-run creates no backup state")

        backup_id = do_install(fixture, NU_DEFAULT, apply=True)
        check(backup_id is not None, "install returns backup ID")
        assert backup_id is not None
        for rel in ORDER:
            target = fixture / rel
            check(
                target.is_file()
                and not target.is_symlink()
                and sha256_file(target) == STAGED[rel]["sha"],
                f"installed {rel} bytes",
            )
            check(mode_of(target) == STAGED[rel]["mode"], f"installed {rel} mode")

        backup_dir = fixture / BACKUP_REL / backup_id
        manifest_path = backup_dir / "manifest.json"
        check(mode_of(backup_dir) == 0o700, "backup directory mode 700")
        check(mode_of(manifest_path) == 0o600, "manifest mode 600")
        manifest = json.loads(manifest_path.read_text())
        check(len(manifest["files"]) == 3, "manifest has three files")
        for item in manifest["files"]:
            rel = item["path"]
            pre = PREIMAGES[rel]
            if pre["state"] == "file":
                backup = backup_dir / item["backup"]
                check(
                    backup.is_file()
                    and not backup.is_symlink()
                    and sha256_file(backup) == pre["sha"]
                    and mode_of(backup) == 0o600,
                    f"private backup {rel}",
                )
            else:
                check(item["backup"] is None, f"backup {rel} records absence")

        # A later user edit must make rollback refuse without touching the
        # other two installed files.
        edited_target = fixture / ORDER[0]
        with open(edited_target, "ab") as handle:
            handle.write(b"\n# user edit\n")
        edited_sha = sha256_file(edited_target)
        starship_sha = sha256_file(fixture / ORDER[1])
        nu_sha = sha256_file(fixture / ORDER[2])
        expect_refusal(
            lambda: do_rollback(fixture, backup_id, apply=True),
            "rollback refuses edited target",
            "refusing rollback",
        )
        check(sha256_file(edited_target) == edited_sha, "edited target untouched")
        check(
            sha256_file(fixture / ORDER[1]) == starship_sha,
            "rollback conflict leaves starship untouched",
        )
        check(
            sha256_file(fixture / ORDER[2]) == nu_sha,
            "rollback conflict leaves Nu untouched",
        )

        # Restore exact installed bytes, then rollback exactly.
        shutil.copyfile(sources[ORDER[0]]["path"], edited_target)
        os.chmod(edited_target, 0o755)
        do_rollback(fixture, backup_id, apply=True)
        for rel in (ORDER[0], ORDER[1]):
            target = fixture / rel
            check(
                target.is_file()
                and not target.is_symlink()
                and sha256_file(target) == PREIMAGES[rel]["sha"]
                and mode_of(target) == PREIMAGES[rel]["mode"],
                f"rollback restored {rel}",
            )
        check(not os.path.lexists(fixture / ORDER[2]), "rollback removed Nu")
        check(backup_dir.is_dir(), "backup retained after rollback")

        # Wrong preimage must fail before any backup or target mutation.
        fixture2 = Path(
            tempfile.mkdtemp(prefix="ude-secondary-wrong-", dir=base_tmp)
        )
        fixtures.append(fixture2)
        copy_preimages(real_home, fixture2)
        with open(fixture2 / ORDER[0], "ab") as handle:
            handle.write(b"tampered\n")
        before2 = tree_snapshot(fixture2)
        expect_refusal(
            lambda: do_install(fixture2, NU_DEFAULT, apply=True),
            "wrong preimage refused",
            "sha mismatch",
        )
        check(tree_snapshot(fixture2) == before2, "wrong preimage leaves targets unchanged")
        check(not (fixture2 / BACKUP_REL).exists(), "wrong preimage creates no backup")

        # Symlinked target must fail before any mutation.
        fixture3 = Path(
            tempfile.mkdtemp(prefix="ude-secondary-symlink-", dir=base_tmp)
        )
        fixtures.append(fixture3)
        copy_preimages(real_home, fixture3)
        external = fixture3 / "config-copy.nu"
        shutil.copyfile(fixture3 / ORDER[0], external)
        (fixture3 / ORDER[0]).unlink()
        os.symlink(external, fixture3 / ORDER[0])
        before3 = tree_snapshot(fixture3)
        expect_refusal(
            lambda: do_install(fixture3, NU_DEFAULT, apply=True),
            "symlinked preimage refused",
            "symlink",
        )
        check(tree_snapshot(fixture3) == before3, "symlink refusal leaves targets unchanged")
        check(not (fixture3 / BACKUP_REL).exists(), "symlink refusal creates no backup")

        # Fault injection 1: the first replacement fails before it replaces
        # anything, while a later edit appears in a target never written by
        # this run.  Recovery must not restore that never-written target.
        fixture4 = Path(
            tempfile.mkdtemp(prefix="ude-secondary-fault-never-", dir=base_tmp)
        )
        fixtures.append(fixture4)
        copy_preimages(real_home, fixture4)
        config4 = fixture4 / ORDER[0]
        starship4 = fixture4 / ORDER[1]
        original_atomic_copy = globals()["atomic_copy"]
        fault4 = {"fired": False}

        def atomic_fail_before_config(src, dest, mode, expected):
            if dest == config4 and not fault4["fired"]:
                fault4["fired"] = True
                with open(starship4, "ab") as handle:
                    handle.write(b"\n# later starship edit\n")
                raise OSError("injected before config replacement")
            return original_atomic_copy(src, dest, mode, expected)

        error4 = None
        globals()["atomic_copy"] = atomic_fail_before_config
        try:
            do_install(fixture4, NU_DEFAULT, apply=True)
        except DeployError as exc:
            error4 = str(exc)
        finally:
            globals()["atomic_copy"] = original_atomic_copy

        check(
            error4 is not None and "backup_id=" in error4,
            "first-target failure reports backup ID",
        )
        check(
            sha256_file(config4) == PREIMAGES[ORDER[0]]["sha"],
            "never-written config remains preimage",
        )
        check(
            sha256_file(starship4) != PREIMAGES[ORDER[1]]["sha"],
            "never-written later starship edit preserved",
        )
        check(
            not os.path.lexists(fixture4 / ORDER[2]),
            "never-installed Nu is not unlinked",
        )
        check(
            (fixture4 / BACKUP_REL).is_dir(),
            "backup retained after first-target failure",
        )

        # Fault injection 2: an earlier target was replaced, then a later edit
        # touches that already-written target before a subsequent failure.
        # Recovery must report the conflict and leave the edit intact.
        fixture5 = Path(
            tempfile.mkdtemp(prefix="ude-secondary-fault-written-", dir=base_tmp)
        )
        fixtures.append(fixture5)
        copy_preimages(real_home, fixture5)
        config5 = fixture5 / ORDER[0]
        starship5 = fixture5 / ORDER[1]
        fault5 = {"fired": False}

        def atomic_fail_after_config(src, dest, mode, expected):
            if dest == starship5 and not fault5["fired"]:
                fault5["fired"] = True
                with open(config5, "ab") as handle:
                    handle.write(b"\n# later config edit\n")
                raise OSError("injected after config replacement")
            return original_atomic_copy(src, dest, mode, expected)

        error5 = None
        globals()["atomic_copy"] = atomic_fail_after_config
        try:
            do_install(fixture5, NU_DEFAULT, apply=True)
        except DeployError as exc:
            error5 = str(exc)
        finally:
            globals()["atomic_copy"] = original_atomic_copy

        check(
            error5 is not None and "conflict" in error5.lower(),
            "already-written later edit reported as conflict",
        )
        check(
            sha256_file(config5) != PREIMAGES[ORDER[0]]["sha"],
            "already-written later config edit preserved",
        )
        check(
            sha256_file(starship5) == PREIMAGES[ORDER[1]]["sha"],
            "unwritten starship remains preimage",
        )
        check(
            not os.path.lexists(fixture5 / ORDER[2]),
            "Nu not unlinked after second-target failure",
        )
        check(
            (fixture5 / BACKUP_REL).is_dir(),
            "backup retained after second-target failure",
        )

        live_after = snapshot_live(real_home)
        check(live_after == live_before, "actual live files unchanged")
    finally:
        for path in fixtures:
            shutil.rmtree(path, ignore_errors=True)

    print(f"\nRESULT {passes} passed, {len(failures)} failed")
    if failures:
        for failure in failures:
            print(f"  FAILED: {failure}")
        return 1
    return 0


def copy_preimages(source_home: Path, target_home: Path) -> None:
    for rel, spec in PREIMAGES.items():
        target = target_home / rel
        if spec["state"] == "file":
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source_home / rel, target)
            os.chmod(target, spec["mode"])


def snapshot_live(home: Path) -> dict:
    snapshot = {}
    for rel, spec in PREIMAGES.items():
        target = home / rel
        if spec["state"] == "file":
            if target.is_symlink():
                snapshot[rel] = "symlink"
            elif target.is_file():
                snapshot[rel] = (sha256_file(target), mode_of(target))
            else:
                snapshot[rel] = "missing"
        else:
            snapshot[rel] = "present" if os.path.lexists(target) else "absent"
    return snapshot


def tree_snapshot(root: Path) -> dict:
    snapshot = {}
    for dirpath, dirnames, filenames in os.walk(root):
        current = Path(dirpath)
        for name in dirnames:
            path = current / name
            rel = str(path.relative_to(root))
            if path.is_symlink():
                snapshot[rel] = ("symlink", os.readlink(path))
            else:
                snapshot[rel] = ("dir", mode_of(path))
        for name in filenames:
            path = current / name
            rel = str(path.relative_to(root))
            if path.is_symlink():
                snapshot[rel] = ("symlink", os.readlink(path))
            else:
                snapshot[rel] = ("file", sha256_file(path), mode_of(path))
    return snapshot


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Deploy or roll back the three UDE-02 secondary-shell files."
    )
    parser.add_argument(
        "--home",
        default=str(Path.home()),
        help="absolute HOME whose three target files are managed",
    )
    parser.add_argument(
        "--apply",
        action="store_true",
        help="perform the install or rollback; without it the operation is a dry run",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="explicitly request a dry run (the default)",
    )
    parser.add_argument(
        "--rollback",
        metavar="BACKUP_ID",
        help="roll back the named backup instead of installing",
    )
    parser.add_argument(
        "--nu",
        default=NU_DEFAULT,
        help=f"staged Nushell binary (default: {NU_DEFAULT})",
    )
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="run the deterministic isolated fixture smoke test",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.self_test:
        return self_test()
    if args.apply and args.dry_run:
        print("error: --apply and --dry-run are mutually exclusive", file=sys.stderr)
        return 2
    try:
        home = validate_home(args.home)
        if args.rollback:
            do_rollback(home, args.rollback, apply=args.apply)
        else:
            do_install(home, args.nu, apply=args.apply)
        return 0
    except DeployError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
