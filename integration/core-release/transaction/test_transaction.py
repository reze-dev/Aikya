#!/usr/bin/env python3
"""Isolated unit/acceptance suite for UDE-03C release transaction.

Modes:
  --mode synthetic      Deterministic frozen synthetic preimages (used when real
                        live ~/.config/{kitty,tmux} originals are inaccessible
                        in a sandbox).  Still uses the real pinned MANIFEST.json,
                        real routing-headless/kitty/sessionizer payloads, real
                        _theme-env.sh dependency, and real assemblers.
  --mode real-preimage  Copies exact real preimages from --source-home (default ~)
                        into disposable /tmp fixtures and drives the unmodified
                        production deploy_core.py CLI and REAL_POLICY.

Never modifies live files and never launches Kitty, Tmux, Nvim, SPF, or FZF.
"""

from __future__ import annotations

import argparse
import fcntl
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True

HERE = Path(__file__).resolve().parent
CORE_RELEASE_DIR = HERE.parent
DEPLOY_SCRIPT = HERE / "deploy_core.py"

if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import deploy_core  # noqa: E402

SYNTH_KITTY_PRE = (
    b"# synthetic frozen kitty.conf preimage\n"
    b"shell /usr/bin/fish\n"
    b'map kitty_mod+f12 launch --type=tab /usr/bin/fish -c "dev --pick"\n'
)
SYNTH_KEYMAPS_PRE = (
    b"# synthetic frozen keymaps.conf preimage\n"
    b"bind r source-file ~/.config/tmux/tmux.conf\n"
)
SYNTH_SESSIONIZER_PRE = (
    b"#!/usr/bin/env bash\n"
    b"# synthetic frozen sessionizer preimage\n"
    b"exit 0\n"
)

UNRELATED_SENTINELS = {
    ".config/fish/config.fish": (b"# unrelated fish config\n", 0o644),
    ".config/superfile/config.toml": (b"# unrelated superfile config\n", 0o644),
    ".config/kitty/current-theme.conf": (b"# unrelated kitty theme\n", 0o644),
    ".config/tmux/conf/unrelated.conf": (b"# unrelated tmux conf\n", 0o644),
    ".config/tmux/scripts/unrelated": (b"#!/usr/bin/env bash\nexit 0\n", 0o755),
}


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def tree_snapshot(root: Path) -> dict[str, tuple]:
    snap: dict[str, tuple] = {}
    for dirpath, dirnames, filenames in os.walk(root):
        current = Path(dirpath)
        for name in sorted(dirnames):
            path = current / name
            rel = str(path.relative_to(root))
            if path.is_symlink():
                snap[rel] = ("symlink", os.readlink(path))
            else:
                snap[rel] = ("dir", deploy_core.mode_of(path))
        for name in sorted(filenames):
            path = current / name
            rel = str(path.relative_to(root))
            if path.is_symlink():
                snap[rel] = ("symlink", os.readlink(path))
            else:
                snap[rel] = (
                    "file",
                    deploy_core.sha256_file(path),
                    deploy_core.mode_of(path),
                )
    return snap


def snapshot_source_targets(source_home: Path) -> dict[str, tuple]:
    snap: dict[str, tuple] = {}
    tracked = list(deploy_core.ORDER) + [deploy_core.DEPENDENCY_REL]
    for rel in tracked:
        target = source_home / rel
        if target.is_symlink():
            snap[rel] = ("symlink", os.readlink(target))
        elif os.path.lexists(target):
            snap[rel] = (
                "file",
                deploy_core.sha256_file(target),
                deploy_core.mode_of(target),
            )
        else:
            snap[rel] = ("absent",)
    return snap


def build_synthetic_policy() -> tuple[deploy_core.ReleasePolicy, dict[str, tuple[bytes, int]]]:
    rendered_kitty = SYNTH_KITTY_PRE + b"include ude03-kitty.conf\n"
    rendered_keymaps = (
        SYNTH_KEYMAPS_PRE + b"source-file ~/.config/tmux/routing/keymaps-ude03.conf\n"
    )
    policy = deploy_core.ReleasePolicy(
        preimages={
            **{rel: deploy_core.PreimageSpec(state="absent") for rel in deploy_core.ORDER},
            ".config/tmux/scripts/sessionizer": deploy_core.PreimageSpec(
                state="file",
                sha=sha256_bytes(SYNTH_SESSIONIZER_PRE),
                mode=0o755,
            ),
            ".config/tmux/conf/keymaps.conf": deploy_core.PreimageSpec(
                state="file",
                sha=sha256_bytes(SYNTH_KEYMAPS_PRE),
                mode=0o644,
            ),
            ".config/kitty/kitty.conf": deploy_core.PreimageSpec(
                state="file",
                sha=sha256_bytes(SYNTH_KITTY_PRE),
                mode=0o644,
            ),
        },
        rendered_keymaps_sha=sha256_bytes(rendered_keymaps),
        rendered_kitty_sha=sha256_bytes(rendered_kitty),
    )
    dep_bytes = (CORE_RELEASE_DIR / "tmux" / "scripts" / "_theme-env.sh").read_bytes()
    if sha256_bytes(dep_bytes) != deploy_core.DEPENDENCY_SHA:
        raise RuntimeError("core-release _theme-env.sh does not match pinned dependency SHA")
    inputs = {
        ".config/kitty/kitty.conf": (SYNTH_KITTY_PRE, 0o644),
        ".config/tmux/conf/keymaps.conf": (SYNTH_KEYMAPS_PRE, 0o644),
        ".config/tmux/scripts/sessionizer": (SYNTH_SESSIONIZER_PRE, 0o755),
        deploy_core.DEPENDENCY_REL: (dep_bytes, 0o755),
    }
    return policy, inputs


def mkdir_safe(path: Path, mode: int = 0o755) -> None:
    missing: list[Path] = []
    cur = path
    while not cur.exists():
        missing.append(cur)
        cur = cur.parent
    for d in reversed(missing):
        d.mkdir(mode=mode)
        os.chmod(d, mode)


def populate_fixture(
    fixture_home: Path,
    mode: str,
    source_home: Path,
    synth_inputs: dict[str, tuple[bytes, int]] | None,
) -> None:
    os.chmod(fixture_home, 0o700)
    if mode == "real-preimage":
        copy_rels = [
            ".config/kitty/kitty.conf",
            ".config/tmux/conf/keymaps.conf",
            ".config/tmux/scripts/sessionizer",
            deploy_core.DEPENDENCY_REL,
        ]
        for rel in copy_rels:
            src = source_home / rel
            dst = fixture_home / rel
            mkdir_safe(dst.parent, 0o755)
            shutil.copyfile(src, dst)
            os.chmod(dst, deploy_core.mode_of(src))
    else:
        assert synth_inputs is not None
        for rel, (data, perm) in synth_inputs.items():
            dst = fixture_home / rel
            mkdir_safe(dst.parent, 0o755)
            dst.write_bytes(data)
            os.chmod(dst, perm)

    for rel, (data, perm) in UNRELATED_SENTINELS.items():
        dst = fixture_home / rel
        mkdir_safe(dst.parent, 0o755)
        dst.write_bytes(data)
        os.chmod(dst, perm)


def run_cli(args: list[str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, "-B", str(DEPLOY_SCRIPT), *args],
        text=True,
        capture_output=True,
        check=False,
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--mode",
        choices=("synthetic", "real-preimage"),
        required=True,
        help="synthetic frozen inputs vs copied real preimages",
    )
    parser.add_argument(
        "--source-home",
        default=str(Path.home()),
        help="source HOME for real-preimage mode (read-only)",
    )
    args = parser.parse_args(argv)

    source_home = Path(os.path.abspath(os.path.expanduser(args.source_home)))
    passes = 0
    failures: list[str] = []

    def check(cond: bool, label: str, detail: str = "") -> None:
        nonlocal passes
        if cond:
            passes += 1
            print(f"PASS  {label}")
        else:
            msg = f"{label}: {detail}" if detail else label
            failures.append(msg)
            print(f"FAIL  {msg}")

    def expect_refusal(func, label: str, needle: str = "") -> None:
        try:
            func()
        except deploy_core.TransactionError as exc:
            if needle and needle.lower() not in str(exc).lower():
                check(False, label, f"wrong error {exc!r}, expected {needle!r}")
            else:
                check(True, label)
        else:
            check(False, label, "unexpectedly succeeded")

    if args.mode == "real-preimage":
        print(f"MODE: real_preimages (read-only source_home={source_home})")
        policy = deploy_core.REAL_POLICY
        synth_inputs = None
        try:
            deploy_core.validate_dependency(source_home, policy)
            deploy_core.validate_preimages(source_home, policy)
            check(True, "real source_home preimages and dependency verified")
        except deploy_core.TransactionError as exc:
            check(False, "real source_home preimages and dependency verified", str(exc))
            print(f"\nRESULT {passes} passed, {len(failures)} failed")
            return 1
        live_before = snapshot_source_targets(source_home)
    else:
        print("MODE: synthetic_frozen_inputs (real live preimages inaccessible in sandbox)")
        policy, synth_inputs = build_synthetic_policy()
        live_before = snapshot_source_targets(source_home)

    fixtures: list[Path] = []
    try:
        def new_fixture(tag: str) -> Path:
            fx = Path(tempfile.mkdtemp(prefix=f"ude03c-{tag}-"))
            fixtures.append(fx)
            populate_fixture(fx, args.mode, source_home, synth_inputs)
            return fx

        # 1. Dry-run, apply, order, exact outputs, private receipt, unrelated preservation.
        fx1 = new_fixture("happy")
        expected_cands = deploy_core.prepare_candidates(fx1, policy)
        before1 = tree_snapshot(fx1)

        if args.mode == "real-preimage":
            r_dry = run_cli(["--home", str(fx1)])
            check(r_dry.returncode == 0 and "DRY-RUN install" in r_dry.stdout, "CLI dry-run succeeds")
        else:
            # Also verify unmodified CLI & REAL_POLICY reject synthetic preimages.
            r_real_refuse = run_cli(["--home", str(fx1)])
            check(
                r_real_refuse.returncode == 2 and "sha mismatch" in r_real_refuse.stderr,
                "production CLI refuses synthetic preimages",
            )
            check(
                deploy_core.do_install(fx1, apply=False, policy=policy) is None,
                "synthetic dry-run returns None",
            )

        check(tree_snapshot(fx1) == before1, "dry-run leaves fixture unchanged")
        check(
            not (fx1 / deploy_core.STATE_REL).exists(),
            "dry-run creates no private state dir",
        )

        # Trace exact write order by wrapping atomic_write_bytes.
        orig_atomic = deploy_core.atomic_write_bytes
        write_trace: list[str] = []

        def traced_write(dest: Path, data: bytes, mode: int, expected_sha: str) -> None:
            if dest.is_relative_to(fx1) and str(dest.relative_to(fx1)) in deploy_core.ORDER:
                write_trace.append(str(dest.relative_to(fx1)))
            orig_atomic(dest, data, mode, expected_sha)

        deploy_core.atomic_write_bytes = traced_write
        try:
            if args.mode == "real-preimage":
                # Drive real CLI in a separate fixture and traced in-process here.
                backup_id = deploy_core.do_install(fx1, apply=True, policy=policy)
            else:
                backup_id = deploy_core.do_install(fx1, apply=True, policy=policy)
        finally:
            deploy_core.atomic_write_bytes = orig_atomic

        check(backup_id is not None, "apply returns backup_id")
        assert backup_id is not None
        check(
            write_trace == list(deploy_core.ORDER),
            "install order writes helpers/fragments first and kitty.conf last",
            f"got {write_trace}",
        )
        check(
            write_trace[-1] == ".config/kitty/kitty.conf",
            "kitty.conf written strictly last",
        )
        check(
            write_trace.index(".config/tmux/routing/keymaps-ude03.conf")
            < write_trace.index(".config/tmux/conf/keymaps.conf"),
            "tmux fragment written before keymaps.conf",
        )

        for rel in deploy_core.ORDER:
            target = fx1 / rel
            check(
                target.is_file()
                and not target.is_symlink()
                and deploy_core.sha256_file(target) == expected_cands[rel]["sha"]
                and deploy_core.mode_of(target) == expected_cands[rel]["mode"],
                f"installed {rel} exact sha+mode",
            )

        check(
            deploy_core.sha256_file(fx1 / deploy_core.DEPENDENCY_REL)
            == deploy_core.DEPENDENCY_SHA
            and deploy_core.mode_of(fx1 / deploy_core.DEPENDENCY_REL) == 0o755,
            "_theme-env.sh dependency unchanged",
        )
        for rel, (data, perm) in UNRELATED_SENTINELS.items():
            p = fx1 / rel
            check(
                deploy_core.sha256_file(p) == sha256_bytes(data)
                and deploy_core.mode_of(p) == perm,
                f"unrelated file untouched: {rel}",
            )

        backup_dir = fx1 / deploy_core.BACKUP_REL / backup_id
        manifest_path = backup_dir / "manifest.json"
        check(deploy_core.mode_of(fx1 / deploy_core.STATE_REL) == 0o700, "state dir mode 700")
        check(deploy_core.mode_of(fx1 / deploy_core.BACKUP_REL) == 0o700, "backups dir mode 700")
        check(deploy_core.mode_of(backup_dir) == 0o700, "backup_id dir mode 700")
        check(deploy_core.mode_of(manifest_path) == 0o600, "receipt manifest mode 600")
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        check(len(manifest["files"]) == 16, "receipt records all 16 targets")
        for item in manifest["files"]:
            rel = item["path"]
            pre = policy.preimages[rel]
            if pre.state == "file":
                bfile = backup_dir / item["backup"]
                check(
                    bfile.is_file()
                    and not bfile.is_symlink()
                    and deploy_core.sha256_file(bfile) == pre.sha
                    and deploy_core.mode_of(bfile) == 0o600,
                    f"private backup exact preimage: {rel}",
                )
            else:
                check(item["backup"] is None, f"receipt records absence: {rel}")

        # 2. Rollback refusal on later edit (entry AND helper), plus backup tamper refusal.
        kitty_target = fx1 / ".config/kitty/kitty.conf"
        with open(kitty_target, "ab") as h:
            h.write(b"\n# user edit\n")
        edited_kitty_sha = deploy_core.sha256_file(kitty_target)
        r_rb_refuse = run_cli(["--home", str(fx1), "--rollback", backup_id, "--apply"])
        check(
            r_rb_refuse.returncode == 2 and "refusing rollback" in r_rb_refuse.stderr,
            "CLI rollback refuses edited kitty.conf",
        )
        check(
            deploy_core.sha256_file(kitty_target) == edited_kitty_sha,
            "refused rollback leaves edited kitty.conf untouched",
        )
        check(
            deploy_core.sha256_file(fx1 / ".config/tmux/scripts/editor")
            == expected_cands[".config/tmux/scripts/editor"]["sha"],
            "refused rollback leaves other installed targets untouched",
        )

        # Restore kitty.conf installed bytes, then test helper edit refusal.
        kitty_target.write_bytes(expected_cands[".config/kitty/kitty.conf"]["data"])
        os.chmod(kitty_target, 0o644)
        palette_target = fx1 / ".config/fish/functions/palette.fish"
        with open(palette_target, "ab") as h:
            h.write(b"\n# helper edit\n")
        expect_refusal(
            lambda: deploy_core.do_rollback(fx1, backup_id, apply=True),
            "rollback refuses edited helper palette.fish",
            "refusing rollback",
        )
        palette_target.write_bytes(expected_cands[".config/fish/functions/palette.fish"]["data"])
        os.chmod(palette_target, 0o644)

        # Test invalid backup ID and extra file in backup_dir refusal.
        expect_refusal(
            lambda: deploy_core.do_rollback(fx1, "../escape", apply=True),
            "rollback refuses path-traversal backup ID",
            "invalid backup id",
        )
        stray = backup_dir / "stray.txt"
        stray.write_text("stray", encoding="utf-8")
        expect_refusal(
            lambda: deploy_core.do_rollback(fx1, backup_id, apply=True),
            "rollback refuses unexpected file in backup dir",
            "unexpected file",
        )
        stray.unlink()

        # CLI rollback dry-run, then traced rollback apply (verify reverse order!).
        r_rb_dry = run_cli(["--home", str(fx1), "--rollback", backup_id, "--dry-run"])
        check(
            r_rb_dry.returncode == 0 and "DRY-RUN rollback" in r_rb_dry.stdout,
            "CLI rollback dry-run succeeds",
        )

        rb_trace: list[str] = []
        orig_atomic2 = deploy_core.atomic_write_bytes

        def traced_rb_write(dest: Path, data: bytes, mode: int, expected_sha: str) -> None:
            if dest.is_relative_to(fx1) and str(dest.relative_to(fx1)) in deploy_core.ORDER:
                rb_trace.append(f"restore:{dest.relative_to(fx1)}")
            orig_atomic2(dest, data, mode, expected_sha)

        deploy_core.atomic_write_bytes = traced_rb_write
        try:
            deploy_core.do_rollback(fx1, backup_id, apply=True)
        finally:
            deploy_core.atomic_write_bytes = orig_atomic2

        check(
            rb_trace
            == [
                "restore:.config/kitty/kitty.conf",
                "restore:.config/tmux/conf/keymaps.conf",
                "restore:.config/tmux/scripts/sessionizer",
            ],
            "rollback restores modified files in reverse order (kitty.conf first)",
            f"got {rb_trace}",
        )
        for rel in deploy_core.ORDER:
            pre = policy.preimages[rel]
            p = fx1 / rel
            if pre.state == "file":
                assert pre.sha is not None and pre.mode is not None
                check(
                    p.is_file()
                    and not p.is_symlink()
                    and deploy_core.sha256_file(p) == pre.sha
                    and deploy_core.mode_of(p) == pre.mode,
                    f"rollback restored preimage: {rel}",
                )
            else:
                check(not os.path.lexists(p), f"rollback removed added file: {rel}")
        check(
            not os.path.lexists(fx1 / ".config/tmux/routing"),
            "rollback removed empty newly-created routing dir",
        )
        check(backup_dir.is_dir(), "backup retained after rollback")
        for rel, (data, perm) in UNRELATED_SENTINELS.items():
            check(
                deploy_core.sha256_file(fx1 / rel) == sha256_bytes(data),
                f"unrelated file preserved after rollback: {rel}",
            )

        # In real-preimage mode, also verify full CLI apply + CLI rollback round-trip.
        if args.mode == "real-preimage":
            fx_cli = new_fixture("realcli")
            r_app = run_cli(["--home", str(fx_cli), "--apply"])
            check(r_app.returncode == 0 and "INSTALLED backup_id=" in r_app.stdout, "real CLI --apply succeeds")
            bid_line = [ln for ln in r_app.stdout.splitlines() if ln.startswith("INSTALLED backup_id=")][0]
            cli_bid = bid_line.split("=", 1)[1].strip()
            r_rb = run_cli(["--home", str(fx_cli), "--rollback", cli_bid, "--apply"])
            check(r_rb.returncode == 0 and "ROLLED_BACK" in r_rb.stdout, "real CLI --rollback --apply succeeds")

        # 3. Preflight refusals: drift, non-absent, dependency drift, symlinks, unsafe dirs.
        fx_drift = new_fixture("drift")
        with open(fx_drift / ".config/tmux/conf/keymaps.conf", "ab") as h:
            h.write(b"# drift\n")
        before_d = tree_snapshot(fx_drift)
        expect_refusal(
            lambda: deploy_core.do_install(fx_drift, apply=True, policy=policy),
            "drifted keymaps preimage refused",
            "sha mismatch",
        )
        check(tree_snapshot(fx_drift) == before_d, "drift refusal leaves fixture unchanged")

        fx_mode = new_fixture("mode")
        os.chmod(fx_mode / ".config/tmux/scripts/sessionizer", 0o644)
        expect_refusal(
            lambda: deploy_core.do_install(fx_mode, apply=True, policy=policy),
            "wrong sessionizer preimage mode refused",
            "mode mismatch",
        )

        fx_present = new_fixture("present")
        (fx_present / ".config/kitty/kitty-shell").write_text("existing\n", encoding="utf-8")
        expect_refusal(
            lambda: deploy_core.do_install(fx_present, apply=True, policy=policy),
            "non-absent kitty-shell refused",
            "must be absent",
        )

        fx_dangle = new_fixture("dangle")
        os.symlink("/nonexistent/target", fx_dangle / ".config/tmux/scripts/editor")
        expect_refusal(
            lambda: deploy_core.do_install(fx_dangle, apply=True, policy=policy),
            "dangling symlink at absent target refused",
            "must be absent",
        )

        fx_dep = new_fixture("dep")
        with open(fx_dep / deploy_core.DEPENDENCY_REL, "ab") as h:
            h.write(b"# drifted dep\n")
        expect_refusal(
            lambda: deploy_core.do_install(fx_dep, apply=True, policy=policy),
            "drifted _theme-env.sh dependency refused",
            "dependency",
        )

        fx_sym = new_fixture("symparent")
        real_tmux = fx_sym / ".config/tmux-real"
        (fx_sym / ".config/tmux").rename(real_tmux)
        os.symlink(real_tmux, fx_sym / ".config/tmux")
        expect_refusal(
            lambda: deploy_core.do_install(fx_sym, apply=True, policy=policy),
            "symlinked parent .config/tmux refused",
            "symlinked parent",
        )

        fx_unsafe = new_fixture("unsafe")
        os.chmod(fx_unsafe / ".config/kitty", 0o777)
        expect_refusal(
            lambda: deploy_core.do_install(fx_unsafe, apply=True, policy=policy),
            "world-writable .config/kitty refused",
            "world-writable",
        )
        os.chmod(fx_unsafe / ".config/kitty", 0o755)
        os.chmod(fx_unsafe, 0o777)
        expect_refusal(
            lambda: deploy_core.validate_home(str(fx_unsafe)),
            "world-writable HOME refused",
            "world-writable",
        )
        os.chmod(fx_unsafe, 0o700)
        mkdir_safe(fx_unsafe / ".local/state", 0o755)
        (fx_unsafe / ".local/state/ude-core").mkdir()
        os.chmod(fx_unsafe / ".local/state/ude-core", 0o755)
        expect_refusal(
            lambda: deploy_core.ensure_state_dirs(fx_unsafe),
            "non-private state dir (0755) refused",
            "not private",
        )
        os.chmod(fx_unsafe / ".local/state/ude-core", 0o700)

        fx_sym_target = new_fixture("symtarget")
        ext_kitty = fx_sym_target / "kitty-ext.conf"
        shutil.copyfile(fx_sym_target / ".config/kitty/kitty.conf", ext_kitty)
        (fx_sym_target / ".config/kitty/kitty.conf").unlink()
        os.symlink(ext_kitty, fx_sym_target / ".config/kitty/kitty.conf")
        expect_refusal(
            lambda: deploy_core.do_install(fx_sym_target, apply=True, policy=policy),
            "symlinked target kitty.conf refused",
            "symlink",
        )

        r_excl = run_cli(["--home", str(fx_unsafe), "--apply", "--dry-run"])
        check(
            r_excl.returncode == 2 and "mutually exclusive" in r_excl.stderr,
            "CLI refuses --apply together with --dry-run",
        )
        expect_refusal(
            lambda: deploy_core.validate_home("/"),
            "root directory / refused as HOME",
            "root",
        )
        expect_refusal(
            lambda: deploy_core.validate_home("/tmp"),
            "shared /tmp refused as HOME",
            "shared temp",
        )
        expect_refusal(
            lambda: deploy_core.validate_home(str(CORE_RELEASE_DIR)),
            "repository directory refused as HOME",
            "inside repository",
        )

        # Pinned manifest tamper refusal.
        orig_pin_sha = deploy_core.PINNED_MANIFEST_SHA
        deploy_core.PINNED_MANIFEST_SHA = "0" * 64
        try:
            expect_refusal(
                lambda: deploy_core.load_pinned_manifest(),
                "manifest SHA mismatch refused",
                "pinned manifest sha mismatch",
            )
        finally:
            deploy_core.PINNED_MANIFEST_SHA = orig_pin_sha

        # 4. Single-writer lock enforcement.
        fx_lock = new_fixture("lock")
        state_dir = fx_lock / deploy_core.STATE_REL
        mkdir_safe(fx_lock / ".local/state", 0o755)
        state_dir.mkdir(mode=0o700)
        os.chmod(state_dir, 0o700)
        lock_file = fx_lock / deploy_core.LOCK_REL
        lfd = os.open(lock_file, os.O_CREAT | os.O_RDWR, 0o600)
        try:
            fcntl.flock(lfd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            expect_refusal(
                lambda: deploy_core.do_install(fx_lock, apply=True, policy=policy),
                "concurrent writer refused by single-writer lock",
                "single-writer lock",
            )
            check(
                not (fx_lock / deploy_core.BACKUP_REL).exists(),
                "lock refusal creates no backup",
            )
        finally:
            fcntl.flock(lfd, fcntl.LOCK_UN)
            os.close(lfd)

        # 5. Fault injection 1: fail before first target write while later target edited.
        fx_f1 = new_fixture("fault1")
        orig_aw1 = deploy_core.atomic_write_bytes
        first_target = fx_f1 / deploy_core.ORDER[0]
        kitty_f1 = fx_f1 / ".config/kitty/kitty.conf"
        fired1 = {"done": False}

        def fail_before_first(dest: Path, data: bytes, mode: int, expected_sha: str) -> None:
            if dest == first_target and not fired1["done"]:
                fired1["done"] = True
                with open(kitty_f1, "ab") as h:
                    h.write(b"\n# intervening kitty edit\n")
                raise OSError("injected before first write")
            orig_aw1(dest, data, mode, expected_sha)

        deploy_core.atomic_write_bytes = fail_before_first
        err1 = ""
        try:
            deploy_core.do_install(fx_f1, apply=True, policy=policy)
        except deploy_core.TransactionError as exc:
            err1 = str(exc)
        finally:
            deploy_core.atomic_write_bytes = orig_aw1

        check("backup_id=" in err1, "fault1 error reports backup_id")
        check(
            not os.path.lexists(first_target),
            "fault1 never-written first target remains absent",
        )
        check(
            deploy_core.sha256_file(kitty_f1) != policy.preimages[".config/kitty/kitty.conf"].sha,
            "fault1 preserves intervening edit in never-written kitty.conf",
        )

        # 6. Fault injection 2: fail midway at keymaps.conf; intervening edit on
        # already-written palette.fish AND never-written kitty.conf.
        fx_f2 = new_fixture("fault2")
        orig_aw2 = deploy_core.atomic_write_bytes
        keymaps_f2 = fx_f2 / ".config/tmux/conf/keymaps.conf"
        palette_f2 = fx_f2 / ".config/fish/functions/palette.fish"
        kitty_f2 = fx_f2 / ".config/kitty/kitty.conf"
        fired2 = {"done": False}

        def fail_at_keymaps(dest: Path, data: bytes, mode: int, expected_sha: str) -> None:
            if dest == keymaps_f2 and not fired2["done"]:
                fired2["done"] = True
                with open(palette_f2, "ab") as h:
                    h.write(b"\n# later user edit in palette.fish\n")
                with open(kitty_f2, "ab") as h:
                    h.write(b"\n# later user edit in never-written kitty.conf\n")
                raise OSError("injected at keymaps.conf")
            orig_aw2(dest, data, mode, expected_sha)

        deploy_core.atomic_write_bytes = fail_at_keymaps
        err2 = ""
        try:
            deploy_core.do_install(fx_f2, apply=True, policy=policy)
        except deploy_core.TransactionError as exc:
            err2 = str(exc)
        finally:
            deploy_core.atomic_write_bytes = orig_aw2

        check(
            "conflicts=.config/fish/functions/palette.fish: changed since this run wrote it" in err2,
            "fault2 reports conflict on edited already-written palette.fish",
            err2,
        )
        check(
            palette_f2.is_file() and b"# later user edit in palette.fish" in palette_f2.read_bytes(),
            "fault2 preserves intervening edit in palette.fish",
        )
        check(
            b"# later user edit in never-written kitty.conf" in kitty_f2.read_bytes(),
            "fault2 preserves intervening edit in never-written kitty.conf",
        )
        check(
            deploy_core.sha256_file(fx_f2 / ".config/tmux/scripts/sessionizer")
            == policy.preimages[".config/tmux/scripts/sessionizer"].sha,
            "fault2 reverts unchanged already-written sessionizer",
        )
        check(
            not os.path.lexists(fx_f2 / ".config/tmux/routing/keymaps-ude03.conf"),
            "fault2 removes unchanged already-written keymaps-ude03.conf",
        )
        check(
            not os.path.lexists(fx_f2 / ".config/tmux/scripts/_integration.sh"),
            "fault2 removes unchanged already-written _integration.sh",
        )

        # 7. Fault injection 3: fail at very last target kitty.conf; all 15 earlier
        # targets must revert/remove cleanly in reverse order.
        fx_f3 = new_fixture("fault3")
        orig_aw3 = deploy_core.atomic_write_bytes
        kitty_f3 = fx_f3 / ".config/kitty/kitty.conf"
        fired3 = {"done": False}

        def fail_at_kitty(dest: Path, data: bytes, mode: int, expected_sha: str) -> None:
            if dest == kitty_f3 and not fired3["done"]:
                fired3["done"] = True
                raise OSError("injected at final kitty.conf")
            orig_aw3(dest, data, mode, expected_sha)

        deploy_core.atomic_write_bytes = fail_at_kitty
        err3 = ""
        try:
            deploy_core.do_install(fx_f3, apply=True, policy=policy)
        except deploy_core.TransactionError as exc:
            err3 = str(exc)
        finally:
            deploy_core.atomic_write_bytes = orig_aw3

        check(
            "recovered=" in err3 and "conflicts=" not in err3,
            "fault3 recovers all 15 written targets without conflicts",
            err3,
        )
        for rel in deploy_core.ORDER:
            pre = policy.preimages[rel]
            p = fx_f3 / rel
            if pre.state == "file":
                assert pre.sha is not None and pre.mode is not None
                check(
                    p.is_file()
                    and deploy_core.sha256_file(p) == pre.sha
                    and deploy_core.mode_of(p) == pre.mode,
                    f"fault3 restored {rel}",
                )
            else:
                check(not os.path.lexists(p), f"fault3 removed {rel}")
        check(
            deploy_core.sha256_file(fx_f3 / deploy_core.DEPENDENCY_REL)
            == deploy_core.DEPENDENCY_SHA,
            "fault3 leaves _theme-env.sh untouched",
        )

        live_after = snapshot_source_targets(source_home)
        check(live_after == live_before, "source_home targets completely untouched")
    finally:
        for fx in fixtures:
            shutil.rmtree(fx, ignore_errors=True)

    print(f"\nRESULT {passes} passed, {len(failures)} failed")
    if failures:
        for f in failures:
            print(f"  FAILED: {f}")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
