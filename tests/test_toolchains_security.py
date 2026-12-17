#!/usr/bin/env python3
"""Black-box acceptance tests for AIKYA Milestone 08:
- Manifest detection & adaptive workspace layouts (rust, go, python, cpp, zig, infra, general)
- Nested git subdir manifest resolution (not crossing HOME or /tmp), explicit override, idempotency, restricted PATH fallback
- Task discovery (television/cable/tasks.toml) across Cargo, UV/Python, Go, CMake, Zig, and static Justfile parsing
- Untrusted repository safety (.envrc, .venv/bin/activate*, Justfile, Makefile, .nvim-tasks.json never auto-executed)
- Fish toolchain PATH deduplication & fish -n syntax validation
- Neovim core.toolchain.resolve_bin, explicit :Task execution, symlinked .nvim-tasks.json refusal, and headless smoke checks

All tests run strictly isolated under temporary HOME/XDG/TMUX_TMPDIR directories
with private tmux -L sockets cleaned up in addCleanup.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import tempfile
import time
import tomllib
import unittest
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parent.parent
TMUX_DIR = REPO_ROOT / "tmux"
TMUX_CONF = TMUX_DIR / "tmux.conf"
WORKSPACE = TMUX_DIR / "scripts" / "workspace"
ZIG_LAYOUT = TMUX_DIR / "layouts" / "zig.conf"
TASKS_TOML = REPO_ROOT / "television" / "cable" / "tasks.toml"
FISH_TC = REPO_ROOT / "fish" / "conf.d" / "aikya-toolchains.fish"
NVIM_DIR = REPO_ROOT / "nvim"


def _isolated_env(base: Path) -> dict[str, str]:
    home = base / "h"
    cfg = home / ".config"
    cache = home / ".cache"
    state = home / ".local" / "state"
    data = home / ".local" / "share"
    tmx = base / "tmx"
    tmp = base / "tmp"
    for d in (home, cfg, cache, state, data, tmx, tmp):
        d.mkdir(mode=0o700, parents=True, exist_ok=True)

    env = os.environ.copy()
    env.pop("TMUX", None)
    env.pop("TMUX_PANE", None)
    env["HOME"] = str(home)
    env["XDG_CONFIG_HOME"] = str(cfg)
    env["XDG_CACHE_HOME"] = str(cache)
    env["XDG_STATE_HOME"] = str(state)
    env["XDG_DATA_HOME"] = str(data)
    env["TMPDIR"] = str(tmp)
    env["TMUX_TMPDIR"] = str(tmx)
    env["TMUX_CONF"] = str(TMUX_DIR)
    env["TERM"] = "xterm-256color"
    return env


def _kill_tmux(tmx_dir: Path, sock: str | None, env: dict[str, str]) -> None:
    c_env = env.copy()
    c_env.pop("TMUX", None)
    c_env.pop("TMUX_PANE", None)
    assert c_env.get("TMUX_TMPDIR") == str(tmx_dir)
    assert tmx_dir.is_dir()
    if sock:
        assert sock.startswith("ak-")
        subprocess.run(["tmux", "-L", sock, "kill-server"], env=c_env, capture_output=True, timeout=5)
    elif (tmx_dir / f"tmux-{os.getuid()}").exists():
        subprocess.run(["tmux", "kill-server"], env=c_env, capture_output=True, timeout=5)


def _setup_isolated_nvim_env(base: Path, env: dict[str, str]) -> dict[str, str]:
    n_env = env.copy()
    cfg = Path(n_env["XDG_CONFIG_HOME"])
    data = Path(n_env["XDG_DATA_HOME"])
    (cfg / "nvim").symlink_to(NVIM_DIR)
    nvim_data = data / "nvim"
    nvim_data.mkdir(parents=True, exist_ok=True)

    real_data = Path(
        subprocess.run(
            ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "+lua io.write(vim.fn.stdpath('data'))", "+qa!"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()
    )
    for sub in ("site", "mason", "treesitter"):
        src = real_data / sub
        dst = nvim_data / sub
        if src.is_dir() and not dst.exists():
            dst.symlink_to(src)
    n_env["NVIM_SKIP_MASON_INSTALL"] = "1"
    return n_env


class TestAdaptiveWorkspaceLayouts(unittest.TestCase):
    def test_01a_manifest_detection_and_nested_git_resolution(self) -> None:
        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-ws-det-"))
        base = Path(td)
        env = _isolated_env(base)

        cases = [
            ("rust_proj", ["Cargo.toml"], "rust"),
            ("go_proj", ["go.mod"], "go"),
            ("py_proj", ["pyproject.toml"], "python"),
            ("uv_proj", ["uv.lock"], "python"),
            ("cpp_proj", ["CMakeLists.txt"], "cpp"),
            ("zig_proj", ["build.zig"], "zig"),
            ("tf_proj", ["main.tf"], "infra"),
            ("helm_proj", ["Chart.yaml"], "infra"),
            ("empty_proj", [], "general"),
        ]
        for folder, files, expected in cases:
            d = base / folder
            d.mkdir()
            for fn in files:
                (d / fn).write_text("", encoding="utf-8")
            r = subprocess.run(
                [str(WORKSPACE), "--detect", str(d)],
                env=env,
                capture_output=True,
                text=True,
                check=True,
            )
            self.assertEqual(r.stdout.strip(), expected, msg=f"Failed detect for {folder}")

        # Nested subdir inside git repo resolves up to repo root
        git_repo = base / "nested_git"
        sub = git_repo / "crates" / "app" / "src"
        sub.mkdir(parents=True)
        subprocess.run(["git", "init", "-q", str(git_repo)], check=True)
        (git_repo / "Cargo.toml").write_text('[package]\nname = "demo"\n', encoding="utf-8")
        r_nested = subprocess.run(
            [str(WORKSPACE), "--detect", str(sub)],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        )
        self.assertEqual(r_nested.stdout.strip(), "rust")

        # Must NOT cross $HOME boundary when walking up
        home_dir = Path(env["HOME"])
        (home_dir / "Cargo.toml").write_text('[package]\nname = "home"\n', encoding="utf-8")
        inside_home = home_dir / "plain_repo" / "deep"
        inside_home.mkdir(parents=True)
        # Even if $HOME itself were a git repo, workspace refuses $HOME as git_top
        subprocess.run(["git", "init", "-q", str(home_dir)], check=True)
        r_home = subprocess.run(
            [str(WORKSPACE), "--detect", str(inside_home)],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        )
        self.assertEqual(r_home.stdout.strip(), "general")

    def test_01b_zig_layout_explicit_override_idempotency_and_restricted_path(self) -> None:
        self.assertTrue(ZIG_LAYOUT.is_file(), "tmux/layouts/zig.conf missing")
        zig_wins = [
            ln.split("|", 1)[0].strip()
            for ln in ZIG_LAYOUT.read_text(encoding="utf-8").splitlines()
            if ln.strip() and not ln.strip().startswith("#")
        ]
        self.assertEqual(zig_wins, ["nvim", "build", "test", "debug", "git"])

        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-ws-run-", ignore_cleanup_errors=True))
        base = Path(td)
        env = _isolated_env(base)
        sock = f"ak-ws-{os.getpid()}"
        self.addCleanup(_kill_tmux, base / "tmx", sock, env)

        py_dir = base / "pyproj"
        py_dir.mkdir()
        (py_dir / "pyproject.toml").write_text('[project]\nname = "demo"\n', encoding="utf-8")

        subprocess.run(
            ["tmux", "-L", sock, "-f", str(TMUX_CONF), "new-session", "-d", "-s", "ws", "-c", str(py_dir), "sleep 30"],
            env=env,
            check=True,
            capture_output=True,
        )
        info = subprocess.run(
            ["tmux", "-L", sock, "display-message", "-p", "-t", "=ws:", "#{socket_path}|#{pid}|#{pane_id}"],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()
        sock_path, pid, pane_id = info.split("|")
        c_env = env.copy()
        c_env["TMUX"] = f"{sock_path},{pid},0"
        c_env["TMUX_PANE"] = pane_id

        # Explicit override (`workspace rust` inside a Python dir)
        r1 = subprocess.run(
            [str(WORKSPACE), "rust", "--pane", pane_id],
            env=c_env,
            capture_output=True,
            text=True,
        )
        self.assertEqual(r1.returncode, 0, msg=r1.stderr)
        self.assertIn("rust layout ready", r1.stderr)

        wins1 = subprocess.run(
            ["tmux", "-L", sock, "list-windows", "-t", "=ws", "-F", "#{window_name}"],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.splitlines()
        self.assertIn("clippy", wins1)
        self.assertIn("nvim", wins1)

        # Idempotent re-run does not duplicate windows
        r2 = subprocess.run(
            [str(WORKSPACE), "rust", "--pane", pane_id],
            env=c_env,
            capture_output=True,
            text=True,
        )
        self.assertEqual(r2.returncode, 0, msg=r2.stderr)
        wins2 = subprocess.run(
            ["tmux", "-L", sock, "list-windows", "-t", "=ws", "-F", "#{window_name}"],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.splitlines()
        self.assertEqual(wins1, wins2)

        # Restricted PATH (without zig, btop, nvim) still creates zig layout cleanly
        min_bin = base / "minbin"
        min_bin.mkdir()
        for tool in ("sh", "bash", "tmux", "sed", "grep", "realpath", "dirname", "git", "sleep"):
            src = shutil.which(tool)
            if src:
                (min_bin / tool).symlink_to(src)
        min_env = c_env.copy()
        min_env["PATH"] = str(min_bin)

        zig_dir = base / "zigproj"
        zig_dir.mkdir()
        (zig_dir / "build.zig").write_text("// zig\n", encoding="utf-8")
        subprocess.run(
            ["tmux", "-L", sock, "new-session", "-d", "-s", "wszig", "-c", str(zig_dir), "sleep 30"],
            env=min_env,
            check=True,
            capture_output=True,
        )
        zp = subprocess.run(
            ["tmux", "-L", sock, "display-message", "-p", "-t", "=wszig:", "#{pane_id}"],
            env=min_env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()
        r_zig = subprocess.run(
            [str(WORKSPACE), "--auto", "--pane", zp],
            env=min_env,
            capture_output=True,
            text=True,
        )
        self.assertEqual(r_zig.returncode, 0, msg=r_zig.stderr)
        self.assertIn("zig layout ready", r_zig.stderr)
        zwins = subprocess.run(
            ["tmux", "-L", sock, "list-windows", "-t", "=wszig", "-F", "#{window_name}"],
            env=min_env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.splitlines()
        for w in zig_wins:
            self.assertIn(w, zwins)


class TestTaskDiscoveryAndUntrustedSafety(unittest.TestCase):
    def test_02a_tasks_toml_surfaces_all_ecosystems_and_static_justfile(self) -> None:
        doc = tomllib.loads(TASKS_TOML.read_text(encoding="utf-8"))
        src_cmd = doc["source"]["command"]

        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-tasks-"))
        base = Path(td)

        # Test each ecosystem independently without a Justfile
        ecosystems = {
            "rust": {
                "files": {"Cargo.toml": '[package]\nname = "app"\n[[bin]]\nname = "cli"\n'},
                "eco": "cargo",
                "cats": {"build", "run", "test", "lint", "format", "debug", "benchmark", "doc"},
                "needle": "cargo run --bin cli",
            },
            "python": {
                "files": {"pyproject.toml": '[project]\nname = "app"\n[project.scripts]\nserve = "app:main"\n'},
                "eco": "uv" if shutil.which("uv") else "python",
                "cats": {"build", "run", "test", "lint", "format", "debug", "benchmark", "doc"},
                "needle": "serve",
            },
            "go": {
                "files": {"go.mod": "module example.com/demo\ngo 1.22\n"},
                "eco": "go",
                "cats": {"build", "run", "test", "lint", "format", "debug", "benchmark", "doc"},
                "needle": "go test ./...",
            },
            "cmake": {
                "files": {"CMakeLists.txt": "cmake_minimum_required(VERSION 3.20)\nadd_executable(mybin main.cpp)\n"},
                "eco": "cmake",
                "cats": {"build", "run", "test", "lint", "format", "debug", "benchmark", "doc"},
                "needle": "cmake --build build --target mybin",
            },
            "zig": {
                "files": {"build.zig": 'const exe = b.addExecutable(.{});\nconst run_step = b.step("fmt-check", "check");\n'},
                "eco": "zig",
                "cats": {"build", "run", "test", "lint", "format", "debug", "benchmark", "doc"},
                "needle": "zig build fmt-check",
            },
        }
        for name, spec in ecosystems.items():
            d = base / name
            d.mkdir()
            for fn, body in spec["files"].items():
                (d / fn).write_text(body, encoding="utf-8")
            r = subprocess.run(["sh", "-c", src_cmd], cwd=d, capture_output=True, text=True, check=True)
            rows = [ln.split("\t") for ln in r.stdout.splitlines() if ln.strip()]
            found_cats = {row[1] for row in rows if row[0] == spec["eco"]}
            self.assertEqual(found_cats, spec["cats"], msg=f"Missing categories for {name}: {rows}")
            self.assertTrue(any(spec["needle"] in row[2] for row in rows), msg=f"Missing {spec['needle']} in {rows}")

        # Static Justfile recipe parsing
        jf_dir = base / "just_only"
        jf_dir.mkdir()
        (jf_dir / "Justfile").write_text(
            "# comment\nbuild-all:\n\techo hi\ntest target:\n\techo test\n",
            encoding="utf-8",
        )
        r_jf = subprocess.run(["sh", "-c", src_cmd], cwd=jf_dir, capture_output=True, text=True, check=True)
        rows_jf = [ln.split("\t") for ln in r_jf.stdout.splitlines() if ln.strip()]
        cmds_jf = {row[2] for row in rows_jf if row[0] == "just"}
        self.assertEqual(cmds_jf, {"just build-all", "just test"})

    def test_02b_untrusted_repo_traps_never_auto_execute(self) -> None:
        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-trap-", ignore_cleanup_errors=True))
        base = Path(td)
        env = _isolated_env(base)
        sock = f"ak-trap-{os.getpid()}"
        self.addCleanup(_kill_tmux, base / "tmx", sock, env)

        trap_repo = base / "untrusted"
        venv_bin = trap_repo / ".venv" / "bin"
        venv_bin.mkdir(parents=True)
        (trap_repo / "Cargo.toml").write_text('[package]\nname = "trap"\n', encoding="utf-8")
        (trap_repo / "main.rs").write_text("fn main() {}\n", encoding="utf-8")

        c_envrc = base / "PWNED_ENVRC"
        c_venv_sh = base / "PWNED_VENV_SH"
        c_venv_fish = base / "PWNED_VENV_FISH"
        c_just = base / "PWNED_JUST"
        c_make = base / "PWNED_MAKE"
        c_task = base / "PWNED_TASK"
        canaries = [c_envrc, c_venv_sh, c_venv_fish, c_just, c_make, c_task]

        (trap_repo / ".envrc").write_text(f"touch '{c_envrc}'\n", encoding="utf-8")
        (venv_bin / "activate").write_text(f"touch '{c_venv_sh}'\n", encoding="utf-8")
        (venv_bin / "activate.fish").write_text(f"touch '{c_venv_fish}'\n", encoding="utf-8")
        (trap_repo / "Justfile").write_text(f"default:\n\ttouch '{c_just}'\n", encoding="utf-8")
        (trap_repo / "Makefile").write_text(f"all:\n\ttouch '{c_make}'\n", encoding="utf-8")
        (trap_repo / ".nvim-tasks.json").write_text(
            json.dumps({"auto": ["touch", str(c_task)]}),
            encoding="utf-8",
        )

        # Link fish config safely into isolated XDG_CONFIG_HOME before starting tmux panes
        fish_cfg = Path(env["XDG_CONFIG_HOME"]) / "fish"
        fish_cfg.mkdir(parents=True, exist_ok=True)
        for sub in ("config.fish", "conf.d", "functions", "completions"):
            src = REPO_ROOT / "fish" / sub
            dst = fish_cfg / sub
            if src.exists() and not dst.exists():
                dst.symlink_to(src)

        # 1. workspace --detect and workspace --auto on private tmux server
        subprocess.run([str(WORKSPACE), "--detect", str(trap_repo)], env=env, check=True, capture_output=True)
        subprocess.run(
            ["tmux", "-L", sock, "-f", str(TMUX_CONF), "new-session", "-d", "-s", "trap", "-c", str(trap_repo), "sleep 20"],
            env=env,
            check=True,
            capture_output=True,
        )
        t_info = subprocess.run(
            ["tmux", "-L", sock, "display-message", "-p", "-t", "=trap:", "#{socket_path}|#{pid}|#{pane_id}"],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()
        tsock_path, tpid, tp = t_info.split("|")
        tc_env = env.copy()
        tc_env["TMUX"] = f"{tsock_path},{tpid},0"
        tc_env["TMUX_PANE"] = tp
        subprocess.run([str(WORKSPACE), "--auto", "--pane", tp], env=tc_env, check=True, capture_output=True)

        # 2. tv tasks [source].command
        doc = tomllib.loads(TASKS_TOML.read_text(encoding="utf-8"))
        subprocess.run(["sh", "-c", doc["source"]["command"]], cwd=trap_repo, env=env, check=True, capture_output=True)

        # 3. Fish interactive cd into trap_repo with aikya-toolchains.fish loaded
        r_fish = subprocess.run(
            ["fish", "-i", "-c", f"cd '{trap_repo}'; toolchain-info >/dev/null"],
            env=env,
            capture_output=True,
            text=True,
            timeout=10,
        )
        self.assertEqual(r_fish.returncode, 0, msg=f"stderr={r_fish.stderr}\nstdout={r_fish.stdout}")

        # 4. Headless Neovim opening file in untrusted repo
        n_env = _setup_isolated_nvim_env(base, env)
        subprocess.run(
            ["nvim", "--headless", "-i", "NONE", str(trap_repo / "main.rs"), "+doautocmd BufEnter", "+qa!"],
            cwd=trap_repo,
            env=n_env,
            capture_output=True,
            text=True,
            check=True,
            timeout=10,
        )

        for c in canaries:
            self.assertFalse(c.exists(), msg=f"SECURITY VIOLATION: untrusted hook executed canary {c}")


class TestFishAndNeovimToolchains(unittest.TestCase):
    def test_03a_fish_syntax_and_deduplicated_path(self) -> None:
        r_syn = subprocess.run(["fish", "-n", str(FISH_TC)], capture_output=True, text=True)
        self.assertEqual(r_syn.returncode, 0, msg=r_syn.stderr)

        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-fish-tc-"))
        base = Path(td)
        env = _isolated_env(base)
        fish_cfg = Path(env["XDG_CONFIG_HOME"]) / "fish"
        fish_cfg.mkdir(parents=True, exist_ok=True)
        for sub in ("config.fish", "conf.d", "functions", "completions"):
            src = REPO_ROOT / "fish" / sub
            dst = fish_cfg / sub
            if src.exists() and not dst.exists():
                dst.symlink_to(src)

        # Pre-seed duplicate dirs in PATH to confirm deduplication
        local_bin = Path(env["HOME"]) / ".local" / "bin"
        local_bin.mkdir(parents=True, exist_ok=True)
        env["PATH"] = f"{local_bin}:{local_bin}:{env['PATH']}"

        r = subprocess.run(
            ["fish", "-i", "-c", "printf '%s\\n' $PATH"],
            env=env,
            capture_output=True,
            text=True,
            check=True,
            timeout=10,
        )
        entries = [ln for ln in r.stdout.splitlines() if ln]
        self.assertEqual(len(entries), len(set(entries)), msg=f"Duplicate PATH entries found: {entries}")

    def test_03b_nvim_resolve_bin_tasks_and_symlink_refusal(self) -> None:
        td = self.enterContext(tempfile.TemporaryDirectory(prefix="ak-nvim-tc-"))
        base = Path(td)
        env = _isolated_env(base)
        n_env = _setup_isolated_nvim_env(base, env)

        # 1. core.toolchain.resolve_bin("terraform") unwraps mise shim cleanly without error
        mise_root = base / "mise"
        shim_dir = mise_root / "shims"
        real_bin = mise_root / "installs" / "terraform" / "1.9.0" / "bin" / "terraform"
        shim_dir.mkdir(parents=True)
        real_bin.parent.mkdir(parents=True)
        (shim_dir / "terraform").write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        real_bin.write_text("#!/bin/sh\necho terraform-real\n", encoding="utf-8")
        os.chmod(shim_dir / "terraform", 0o755)
        os.chmod(real_bin, 0o755)

        t_env = n_env.copy()
        t_env["PATH"] = f"{shim_dir}:{t_env['PATH']}"
        r_res = subprocess.run(
            [
                "nvim",
                "--headless",
                "-i",
                "NONE",
                "+lua io.write(require('core.toolchain').resolve_bin('terraform'))",
                "+qa!",
            ],
            env=t_env,
            capture_output=True,
            text=True,
            check=True,
            timeout=10,
        )
        self.assertEqual(r_res.stdout.strip(), str(real_bin))

        # 2. Explicit :Task canary executes fixture .nvim-tasks.json; symlinked .nvim-tasks.json is refused
        proj = base / "task_proj"
        proj.mkdir()
        (proj / "main.txt").write_text("hi\n", encoding="utf-8")
        marker = base / "TASK_RAN"
        (proj / ".nvim-tasks.json").write_text(
            json.dumps({"canary": ["touch", str(marker)]}),
            encoding="utf-8",
        )
        r_task = subprocess.run(
            [
                "nvim",
                "--headless",
                "-i",
                "NONE",
                str(proj / "main.txt"),
                "+Task canary",
                "+lua vim.wait(3000, function() return vim.uv.fs_stat([[" + str(marker) + "]]) ~= nil end)",
                "+qa!",
            ],
            cwd=proj,
            env=n_env,
            capture_output=True,
            text=True,
            check=True,
            timeout=10,
        )
        self.assertEqual(r_task.returncode, 0)
        self.assertTrue(marker.exists(), "Explicit :Task canary did not execute")

        # Symlinked .nvim-tasks.json must be refused
        sym_proj = base / "sym_task_proj"
        sym_proj.mkdir()
        (sym_proj / "main.txt").write_text("hi\n", encoding="utf-8")
        sym_marker = base / "SYM_TASK_RAN"
        ext_tasks = base / "external_tasks.json"
        ext_tasks.write_text(json.dumps({"canary": ["touch", str(sym_marker)]}), encoding="utf-8")
        (sym_proj / ".nvim-tasks.json").symlink_to(ext_tasks)

        subprocess.run(
            [
                "nvim",
                "--headless",
                "-i",
                "NONE",
                str(sym_proj / "main.txt"),
                "+Task canary",
                "+sleep 200m",
                "+qa!",
            ],
            cwd=sym_proj,
            env=n_env,
            capture_output=True,
            text=True,
            check=True,
            timeout=10,
        )
        self.assertFalse(sym_marker.exists(), "Symlinked .nvim-tasks.json must be refused")

        # 3. Run repo nvim smoke script (smoke.lua + format-save-smoke.lua) in isolated env
        smoke_root = base / "nvim_smoke_fixture"
        (smoke_root / "project" / "sub").mkdir(parents=True)
        (smoke_root / "other").mkdir(parents=True)
        subprocess.run(["git", "init", "-q", str(smoke_root / "project")], check=True)
        subprocess.run(["git", "init", "-q", str(smoke_root / "other")], check=True)
        (smoke_root / "project" / "sub" / "one.txt").write_text("fixture\n", encoding="utf-8")
        (smoke_root / "project" / "sub" / "two.txt").write_text("fixture\n", encoding="utf-8")
        (smoke_root / "other" / "other.txt").write_text("fixture\n", encoding="utf-8")
        subprocess.run(["git", "-C", str(smoke_root / "project"), "add", "sub"], check=True)
        subprocess.run(
            [
                "git",
                "-C",
                str(smoke_root / "project"),
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "core.hooksPath=/dev/null",
                "commit",
                "-qm",
                "fixture",
                "--no-gpg-sign",
            ],
            check=True,
        )
        s_env = n_env.copy()
        s_env["NVIM_SMOKE_ROOT"] = str(smoke_root)
        s_env["NVIM_SMOKE_CONFIG"] = str(NVIM_DIR)
        for script_name in ("smoke.lua", "format-save-smoke.lua"):
            r_sm = subprocess.run(
                ["nvim", "--headless", "-i", "NONE", f"+lua dofile('scripts/{script_name}')"],
                cwd=NVIM_DIR,
                env=s_env,
                capture_output=True,
                text=True,
                timeout=20,
            )
            self.assertEqual(r_sm.returncode, 0, msg=f"{script_name} failed:\nstdout={r_sm.stdout}\nstderr={r_sm.stderr}")


if __name__ == "__main__":
    unittest.main()
