#!/usr/bin/env python3
"""Black-box acceptance tests for AIKYA Milestone 03:
- bin/sync (--dry-run, --apply, --rollback, --force, --list-backups)
- runtime_theme_state drift invariance
- strict preservation of personal, runtime, and excluded files
- Notes dir creation rule
- symlink / containment safety
- repo unification & zero /tmp/opencode scratch path checks

All filesystem mutations occur strictly inside ephemeral tempfile directories.
"""

from __future__ import annotations

import json
import os
import re
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parent.parent
SYNC_BIN = REPO_ROOT / "bin" / "sync"
CORE_MANIFEST = REPO_ROOT / "sync.d" / "00-core.json"


def _make_isolated_env(base: Path, *, notes_dir: str | None = None) -> tuple[dict[str, str], dict[str, Path]]:
    home = base / "home"
    xdg_config = home / ".config"
    xdg_state = home / ".local" / "state"
    xdg_cache = home / ".cache"
    home.mkdir(mode=0o755, parents=True, exist_ok=True)
    # Only create home upfront; let sync create .config/.local/state when testing empty HOME,
    # or caller can pre-populate inside xdg_config/xdg_state.

    env = {
        "PATH": os.environ.get("PATH", "/usr/local/bin:/usr/bin:/bin"),
        "HOME": str(home),
        "XDG_CONFIG_HOME": str(xdg_config),
        "XDG_STATE_HOME": str(xdg_state),
        "XDG_CACHE_HOME": str(xdg_cache),
        "TERM": "xterm-256color",
    }
    if notes_dir is not None:
        env["NOTES_DIR"] = notes_dir

    paths = {
        "home": home,
        "xdg_config": xdg_config,
        "xdg_state": xdg_state,
        "xdg_cache": xdg_cache,
    }
    return env, paths


def _run_sync(args: list[str], env: dict[str, str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(SYNC_BIN), *args],
        cwd=REPO_ROOT,
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )


def _snapshot_tree(root: Path) -> dict[str, tuple[str, bytes | None, int]]:
    snap: dict[str, tuple[str, bytes | None, int]] = {}
    for dirpath, dirnames, filenames in os.walk(root, followlinks=False):
        dp = Path(dirpath)
        for name in sorted(dirnames) + sorted(filenames):
            p = dp / name
            rel = p.relative_to(root).as_posix()
            st = os.lstat(p)
            mode = stat.S_IMODE(st.st_mode)
            if stat.S_ISLNK(st.st_mode):
                snap[rel] = ("link", os.readlink(p).encode("utf-8"), mode)
            elif stat.S_ISDIR(st.st_mode):
                snap[rel] = ("dir", None, mode)
            else:
                snap[rel] = ("file", p.read_bytes(), mode)
    return snap


def _extract_backup_id(stdout: str) -> str:
    m = re.search(r"APPLIED backup_id=(\S+)", stdout)
    if not m:
        raise AssertionError(f"Could not find APPLIED backup_id in stdout:\n{stdout}")
    return m.group(1)


class TestSyncCli(unittest.TestCase):
    def test_01_default_dry_run_produces_zero_mutations_empty_and_populated(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-sync-dry-") as td:
            base = Path(td)
            env, paths = _make_isolated_env(base)
            before_empty = _snapshot_tree(paths["home"])

            res = _run_sync([], env)
            self.assertEqual(res.returncode, 0, msg=res.stderr)
            self.assertIn("dry-run: no changes made", res.stdout)
            self.assertEqual(_snapshot_tree(paths["home"]), before_empty)

            # Populate existing target + preserved file and verify zero mutations again
            (paths["xdg_config"] / "kitty").mkdir(parents=True)
            (paths["xdg_config"] / "kitty" / "kitty.conf").write_text("old kitty\n", encoding="utf-8")
            (paths["xdg_config"] / "fish").mkdir(parents=True)
            (paths["xdg_config"] / "fish" / "fish_variables").write_text("SET user_var:hi\n", encoding="utf-8")
            before_pop = _snapshot_tree(paths["home"])

            res2 = _run_sync(["--dry-run"], env)
            self.assertEqual(res2.returncode, 0, msg=res2.stderr)
            self.assertIn("dry-run: no changes made", res2.stdout)
            self.assertEqual(_snapshot_tree(paths["home"]), before_pop)

    def test_02_apply_regular_files_backup_manifest_and_idempotency(self) -> None:
        manifest_doc = json.loads(CORE_MANIFEST.read_text(encoding="utf-8"))
        managed_entries = manifest_doc["files"]
        theme_entries = manifest_doc["runtime_theme_state"]

        with tempfile.TemporaryDirectory(prefix="ak-sync-app-") as td:
            base = Path(td)
            env, paths = _make_isolated_env(base)

            # Pre-populate one target to test preimage backup
            starship_dest = paths["xdg_config"] / "starship.toml"
            starship_dest.parent.mkdir(parents=True, exist_ok=True)
            starship_dest.write_text("# pre-existing starship\n", encoding="utf-8")
            os.chmod(starship_dest, 0o640)

            res = _run_sync(["--apply"], env)
            self.assertEqual(res.returncode, 0, msg=f"stderr={res.stderr}\nstdout={res.stdout}")
            backup_id = _extract_backup_id(res.stdout)

            # Every installed managed + runtime_theme_state file must be a regular file (zero symlinks)
            for item in managed_entries + theme_entries:
                rel = item["target"]
                dest = paths["home"] / rel
                self.assertTrue(os.path.lexists(dest), msg=f"Missing deployed target: {rel}")
                st = os.lstat(dest)
                self.assertFalse(stat.S_ISLNK(st.st_mode), msg=f"Symlink found at {rel}")
                self.assertTrue(stat.S_ISREG(st.st_mode), msg=f"Not regular file at {rel}")
                expected_mode = int(item["mode"], 8)
                self.assertEqual(stat.S_IMODE(st.st_mode), expected_mode, msg=f"Mode mismatch for {rel}")
                src_bytes = (REPO_ROOT / item["source"]).read_bytes()
                self.assertEqual(dest.read_bytes(), src_bytes, msg=f"Content mismatch for {rel}")

            # Verify 0700 backup dir and 0600 manifest.json
            backups_root = paths["xdg_state"] / "aikya" / "backups"
            backup_dir = backups_root / backup_id
            self.assertTrue(backup_dir.is_dir())
            self.assertEqual(stat.S_IMODE(os.lstat(backup_dir).st_mode), 0o700)
            manifest_path = backup_dir / "manifest.json"
            self.assertTrue(manifest_path.is_file())
            self.assertEqual(stat.S_IMODE(os.lstat(manifest_path).st_mode), 0o600)

            saved = json.loads(manifest_path.read_text(encoding="utf-8"))
            self.assertEqual(saved["backup_id"], backup_id)
            starship_rec = next(r for r in saved["files"] if r["target"] == ".config/starship.toml")
            self.assertEqual(starship_rec["preimage"]["state"], "file")
            self.assertEqual(starship_rec["preimage"]["mode"], "0640")
            self.assertEqual(
                (backup_dir / starship_rec["preimage"]["backup"]).read_text(encoding="utf-8"),
                "# pre-existing starship\n",
            )

            # --list-backups reports the backup_id
            ls_res = _run_sync(["--list-backups"], env)
            self.assertEqual(ls_res.returncode, 0, msg=ls_res.stderr)
            self.assertIn(backup_id, ls_res.stdout)

            # Idempotent second --dry-run and --apply report 0 drift / 0 updates
            dry2 = _run_sync(["--dry-run"], env)
            self.assertEqual(dry2.returncode, 0, msg=dry2.stderr)
            self.assertIn("0 create, 0 update", dry2.stdout)
            self.assertIn("0 drift", dry2.stdout)

            app2 = _run_sync(["--apply"], env)
            self.assertEqual(app2.returncode, 0, msg=app2.stderr)
            self.assertIn("0 created, 0 updated, 0 seeded", app2.stdout)

    def test_03_runtime_theme_state_drift_invariance_and_seed_only_when_absent(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-sync-theme-") as td:
            base = Path(td)
            env, paths = _make_isolated_env(base)

            # Case A: active.theme absent -> seeded by --apply
            app1 = _run_sync(["--apply"], env)
            self.assertEqual(app1.returncode, 0, msg=app1.stderr)
            backup_id = _extract_backup_id(app1.stdout)
            active_theme = paths["xdg_config"] / "tmux" / "themes" / "active.theme"
            self.assertTrue(active_theme.is_file())

            # Simulate theme-switch light modifying active.theme
            light_payload = "source-file -q ~/.config/tmux/themes/light.conf\n"
            active_theme.write_text(light_payload, encoding="utf-8")

            # Must still report 0 drift on --dry-run
            dry = _run_sync(["--dry-run"], env)
            self.assertEqual(dry.returncode, 0, msg=dry.stderr)
            self.assertIn("runtime_theme_state", dry.stdout)
            self.assertIn("0 drift", dry.stdout)

            # Mutated runtime_theme_state must NOT trip rollback fingerprint guard
            rb_dry = _run_sync(["--rollback", backup_id], env)
            self.assertEqual(rb_dry.returncode, 0, msg=rb_dry.stderr)
            rb_app = _run_sync(["--rollback", backup_id, "--apply"], env)
            self.assertEqual(rb_app.returncode, 0, msg=rb_app.stderr)
            self.assertFalse(os.path.lexists(active_theme))

            # Case B: active.theme already present before --apply -> never overwritten
            env2, paths2 = _make_isolated_env(base / "case_b")
            existing_theme = paths2["xdg_config"] / "tmux" / "themes" / "active.theme"
            existing_theme.parent.mkdir(parents=True, exist_ok=True)
            custom_payload = "source-file -q ~/.config/tmux/themes/custom.conf\n"
            existing_theme.write_text(custom_payload, encoding="utf-8")

            app2 = _run_sync(["--apply"], env2)
            self.assertEqual(app2.returncode, 0, msg=app2.stderr)
            self.assertEqual(existing_theme.read_text(encoding="utf-8"), custom_payload)

    def test_04_strict_preservation_of_personal_runtime_and_excluded_files(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-sync-pres-") as td:
            base = Path(td)
            env, paths = _make_isolated_env(base)
            home = paths["home"]
            cfg = paths["xdg_config"]
            state = paths["xdg_state"]

            preserved_files: dict[Path, bytes] = {
                cfg / "fish" / "fish_variables": b"# fish universal vars\nSETUVAR foo:bar\n",
                cfg / "fish" / "user.fish": b"# personal user overrides\nalias mycmd='echo hi'\n",
                home / ".gitconfig.local": b"[user]\n\tname = Test User\n",
                cfg / "superfile" / "theme" / "0x96f.toml": b"# builtin superfile theme\ncode_syntax_highlight = '0x96f'\n",
                home / ".local" / "share" / "nvim" / "site" / "test": b"nvim-data-keep\n",
                state / "nvim" / "shada" / "main.shada": b"shada-binary-\x00\x01\x02",
                home / "Notes" / "existing.md": b"# Personal Note\nDo not touch.\n",
                state / "ude-core" / "receipt": b'{"backup_id":"legacy"}\n',
                cfg / "nushell" / "config.nu": b"# excluded nushell config\n",
                home / ".local" / "bin" / "nu": b"#!/bin/sh\necho nu\n",
                cfg / "lazygit" / "config.yml": b"gui:\n  nerdFontsVersion: '3'\n",
            }
            for p, content in preserved_files.items():
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_bytes(content)

            app = _run_sync(["--apply"], env)
            self.assertEqual(app.returncode, 0, msg=app.stderr)
            backup_id = _extract_backup_id(app.stdout)

            for p, expected in preserved_files.items():
                self.assertTrue(p.is_file(), msg=f"Preserved file deleted: {p}")
                self.assertEqual(p.read_bytes(), expected, msg=f"Preserved file modified by --apply: {p}")

            rb = _run_sync(["--rollback", backup_id, "--apply"], env)
            self.assertEqual(rb.returncode, 0, msg=rb.stderr)

            for p, expected in preserved_files.items():
                self.assertTrue(p.is_file(), msg=f"Preserved file deleted by --rollback: {p}")
                self.assertEqual(p.read_bytes(), expected, msg=f"Preserved file modified by --rollback: {p}")

    def test_05_notes_dir_creation_rule(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-sync-notes-") as td:
            base = Path(td)

            # Case 1: NOTES_DIR unset and ~/Notes absent -> creates empty ~/Notes
            env1, paths1 = _make_isolated_env(base / "unset")
            notes1 = paths1["home"] / "Notes"
            self.assertFalse(notes1.exists())
            dry1 = _run_sync(["--dry-run"], env1)
            self.assertEqual(dry1.returncode, 0, msg=dry1.stderr)
            self.assertFalse(notes1.exists(), "--dry-run must not create ~/Notes")

            app1 = _run_sync(["--apply"], env1)
            self.assertEqual(app1.returncode, 0, msg=app1.stderr)
            self.assertTrue(notes1.is_dir())
            self.assertEqual(list(notes1.iterdir()), [])
            backup_id1 = _extract_backup_id(app1.stdout)

            # Rollback removes empty newly created ~/Notes
            rb1 = _run_sync(["--rollback", backup_id1, "--apply"], env1)
            self.assertEqual(rb1.returncode, 0, msg=rb1.stderr)
            self.assertFalse(notes1.exists())

            # Case 2: NOTES_DIR set to custom path -> does NOT create ~/Notes
            custom_notes = str(base / "custom_vault")
            env2, paths2 = _make_isolated_env(base / "set", notes_dir=custom_notes)
            notes2 = paths2["home"] / "Notes"
            app2 = _run_sync(["--apply"], env2)
            self.assertEqual(app2.returncode, 0, msg=app2.stderr)
            self.assertFalse(notes2.exists(), "Must not create ~/Notes when NOTES_DIR is set")
            self.assertFalse(Path(custom_notes).exists())

    def test_06_rollback_dry_run_apply_and_fingerprint_guard(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-sync-rb-") as td:
            base = Path(td)
            env, paths = _make_isolated_env(base)
            home = paths["home"]
            cfg = paths["xdg_config"]

            # Pre-populate one file with distinct content and mode
            kitty_conf = cfg / "kitty" / "kitty.conf"
            kitty_conf.parent.mkdir(parents=True, exist_ok=True)
            kitty_conf.write_bytes(b"# original kitty conf\n")
            os.chmod(kitty_conf, 0o600)

            app = _run_sync(["--apply"], env)
            self.assertEqual(app.returncode, 0, msg=app.stderr)
            backup_id = _extract_backup_id(app.stdout)

            # Mutate an installed managed file post-apply
            starship_dest = cfg / "starship.toml"
            user_edit = b"# user local customization after sync\n"
            starship_dest.write_bytes(user_edit)

            # --rollback without --apply defaults to --dry-run, still enforces fingerprint guard
            rb_dry = _run_sync(["--rollback", backup_id], env)
            self.assertNotEqual(rb_dry.returncode, 0)
            self.assertIn("fingerprint mismatch", rb_dry.stderr)

            # --rollback --apply without --force must refuse and keep user edit intact
            rb_refused = _run_sync(["--rollback", backup_id, "--apply"], env)
            self.assertEqual(rb_refused.returncode, 1)
            self.assertIn("fingerprint mismatch", rb_refused.stderr)
            self.assertEqual(starship_dest.read_bytes(), user_edit)

            # --rollback --force (without --apply) is dry-run: previews restore without mutating
            rb_force_dry = _run_sync(["--rollback", backup_id, "--force"], env)
            self.assertEqual(rb_force_dry.returncode, 0, msg=rb_force_dry.stderr)
            self.assertIn("DRY-RUN rollback: no files changed", rb_force_dry.stdout)
            self.assertEqual(starship_dest.read_bytes(), user_edit)

            # --rollback --force --apply restores preimage and removes newly created files/dirs
            rb_force = _run_sync(["--rollback", backup_id, "--force", "--apply"], env)
            self.assertEqual(rb_force.returncode, 0, msg=rb_force.stderr)
            self.assertIn(f"ROLLED_BACK backup_id={backup_id}", rb_force.stdout)

            self.assertEqual(kitty_conf.read_bytes(), b"# original kitty conf\n")
            self.assertEqual(stat.S_IMODE(os.lstat(kitty_conf).st_mode), 0o600)
            self.assertFalse(os.path.lexists(starship_dest))
            self.assertFalse(os.path.lexists(cfg / "fish" / "config.fish"))
            self.assertFalse(os.path.lexists(cfg / "tmux" / "tmux.conf"))
            self.assertFalse(os.path.lexists(home / "Notes"))

    def test_07_security_symlink_and_unsafe_home_refusal(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-sync-sec-") as td:
            base = Path(td)

            # 1. Unsafe HOME: /, /tmp, /var/tmp, inside REPO_ROOT
            for unsafe_home in ("/", "/tmp", "/var/tmp", str(REPO_ROOT), str(REPO_ROOT / "tests")):
                env = {
                    "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
                    "HOME": unsafe_home,
                }
                res = _run_sync(["--dry-run", "--home", unsafe_home], env)
                self.assertEqual(res.returncode, 1, msg=f"Expected refusal for HOME={unsafe_home}")
                self.assertIn("refusing", res.stderr)

            # 2. Symlinked destination parent directory
            env_par, paths_par = _make_isolated_env(base / "sym_parent")
            real_target_dir = base / "external_dir"
            real_target_dir.mkdir()
            paths_par["xdg_config"].mkdir(parents=True)
            (paths_par["xdg_config"] / "fish").symlink_to(real_target_dir)

            res_par = _run_sync(["--apply"], env_par)
            self.assertEqual(res_par.returncode, 1)
            self.assertIn("symlinked", res_par.stderr)
            self.assertEqual(list(real_target_dir.iterdir()), [])

            # 3. Symlinked destination target file
            env_tgt, paths_tgt = _make_isolated_env(base / "sym_target")
            paths_tgt["xdg_config"].mkdir(parents=True)
            decoy = base / "decoy.toml"
            decoy.write_text("do-not-overwrite\n", encoding="utf-8")
            (paths_tgt["xdg_config"] / "starship.toml").symlink_to(decoy)

            res_tgt = _run_sync(["--apply"], env_tgt)
            self.assertEqual(res_tgt.returncode, 1)
            self.assertIn("symlinked", res_tgt.stderr)
            self.assertEqual(decoy.read_text(encoding="utf-8"), "do-not-overwrite\n")

            # 4. Symlinked source file inside synthetic repo root
            syn_repo = base / "syn_repo"
            (syn_repo / "sync.d").mkdir(parents=True)
            (syn_repo / "src").mkdir()
            secret_file = base / "secret.txt"
            secret_file.write_text("secret\n", encoding="utf-8")
            (syn_repo / "src" / "evil.conf").symlink_to(secret_file)
            (syn_repo / "sync.d" / "00-test.json").write_text(
                json.dumps(
                    {
                        "version": 1,
                        "files": [
                            {"source": "src/evil.conf", "target": ".config/evil.conf", "mode": "0644"}
                        ],
                    }
                ),
                encoding="utf-8",
            )
            env_src, _ = _make_isolated_env(base / "sym_source")
            res_src = _run_sync(["--repo-root", str(syn_repo), "--apply"], env_src)
            self.assertEqual(res_src.returncode, 1)
            self.assertIn("symlink", res_src.stderr)

    def test_09_custom_preserve_patterns_in_fragment(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-sync-cpres-") as td:
            base = Path(td)
            syn_repo = base / "syn_repo"
            (syn_repo / "sync.d").mkdir(parents=True)
            (syn_repo / "src").mkdir()
            (syn_repo / "src" / "app.conf").write_text("managed=1\n", encoding="utf-8")
            (syn_repo / "sync.d" / "00-base.json").write_text(
                json.dumps(
                    {
                        "version": 1,
                        "files": [
                            {"source": "src/app.conf", "target": ".config/app/app.conf", "mode": "0644"}
                        ],
                    }
                ),
                encoding="utf-8",
            )
            (syn_repo / "sync.d" / "10-custom.json").write_text(
                json.dumps(
                    {
                        "version": 1,
                        "files": [],
                        "preserve": [
                            ".config/custom-app/*",
                            ".custom-rc",
                        ],
                    }
                ),
                encoding="utf-8",
            )

            env, paths = _make_isolated_env(base / "target")
            custom_rc = paths["home"] / ".custom-rc"
            custom_rc.write_bytes(b"user-rc-keep\n")
            custom_app_file = paths["xdg_config"] / "custom-app" / "user.toml"
            custom_app_file.parent.mkdir(parents=True, exist_ok=True)
            custom_app_file.write_bytes(b"custom-toml-keep\n")

            dry = _run_sync(["--repo-root", str(syn_repo), "--dry-run"], env)
            self.assertEqual(dry.returncode, 0, msg=dry.stderr)
            preserve_lines = [ln for ln in dry.stdout.splitlines() if ln.lstrip().startswith("preserve ")]
            self.assertTrue(
                any(str(custom_rc) in ln for ln in preserve_lines),
                f"Expected custom preserved {custom_rc} in dry-run output:\n{dry.stdout}",
            )
            self.assertTrue(
                any(
                    str(custom_app_file) in ln or str(custom_app_file.parent) in ln
                    for ln in preserve_lines
                ),
                f"Expected custom preserved {custom_app_file} (or parent) in dry-run output:\n{dry.stdout}",
            )
            self.assertEqual(custom_rc.read_bytes(), b"user-rc-keep\n")
            self.assertEqual(custom_app_file.read_bytes(), b"custom-toml-keep\n")

            app = _run_sync(["--repo-root", str(syn_repo), "--apply"], env)
            self.assertEqual(app.returncode, 0, msg=app.stderr)
            backup_id = _extract_backup_id(app.stdout)
            self.assertTrue((paths["xdg_config"] / "app" / "app.conf").is_file())
            self.assertEqual(custom_rc.read_bytes(), b"user-rc-keep\n")
            self.assertEqual(custom_app_file.read_bytes(), b"custom-toml-keep\n")

            rb = _run_sync(["--repo-root", str(syn_repo), "--rollback", backup_id, "--apply"], env)
            self.assertEqual(rb.returncode, 0, msg=rb.stderr)
            self.assertEqual(custom_rc.read_bytes(), b"user-rc-keep\n")
            self.assertEqual(custom_app_file.read_bytes(), b"custom-toml-keep\n")

            # Attempting to overwrite a custom-preserved path via a manifest entry must be refused
            (syn_repo / "src" / "override.rc").write_text("overwrite!\n", encoding="utf-8")
            (syn_repo / "sync.d" / "20-conflict.json").write_text(
                json.dumps(
                    {
                        "version": 1,
                        "files": [
                            {"source": "src/override.rc", "target": ".custom-rc", "mode": "0644"}
                        ],
                    }
                ),
                encoding="utf-8",
            )
            conflict = _run_sync(["--repo-root", str(syn_repo), "--dry-run"], env)
            self.assertEqual(conflict.returncode, 1, msg=f"Expected refusal on custom preserved target:\n{conflict.stdout}")
            self.assertIn("protected", conflict.stderr)
            self.assertEqual(custom_rc.read_bytes(), b"user-rc-keep\n")


class TestRepoUnificationAndScratchPaths(unittest.TestCase):
    def test_08_unification_and_zero_tmp_opencode(self) -> None:
        self.assertFalse(
            (REPO_ROOT / "nushell").exists(),
            "Excluded directory nushell/ must not exist at repo root",
        )

        for rel in (
            "fish/completions/dev.fish",
            "fish/conf.d/rustup.fish",
            "superfile/hotkeys.toml",
            "superfile/config.toml",
            "tmux/scripts/spf-cd",
        ):
            self.assertTrue((REPO_ROOT / rel).is_file(), msg=f"Missing reconciled file: {rel}")

        spf_cfg = (REPO_ROOT / "superfile" / "config.toml").read_text(encoding="utf-8")
        self.assertIn("cd_on_quit = true", spf_cfg)

        # Ensure zero /tmp/opencode scratch path references remain in managed scripts/tests/bin
        scan_dirs = ("tmux/tests", "tmux/scripts", "tests", "bin")
        hits: list[str] = []
        needle = "/tmp/opencode"
        this_file = Path(__file__).resolve()
        for rel_dir in scan_dirs:
            d = REPO_ROOT / rel_dir
            if not d.is_dir():
                continue
            for p in sorted(d.rglob("*")):
                if not p.is_file() or p.resolve() == this_file:
                    continue
                if "__pycache__" in p.parts:
                    continue
                txt = p.read_text(encoding="utf-8", errors="ignore")
                if needle in txt:
                    hits.append(str(p.relative_to(REPO_ROOT)))
        self.assertEqual(hits, [], msg=f"Found legacy scratch path references in: {hits}")


if __name__ == "__main__":
    unittest.main()
