#!/usr/bin/env python3
"""Unified AIKYA test entrypoint.

Discovers and runs all Python unit/integration suites (tests/test_*.py) plus
component verification gates (fish syntax check, keybinding conflict validator,
Neovim headless suite, and isolated-socket Tmux test suites) without mutating
live user configuration directories.
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent


def run_step(name: str, cmd: list[str], *, env: dict[str, str] | None = None) -> bool:
    print(f"=== {name} ===", flush=True)
    if env is None:
        step_env = os.environ.copy()
        step_env.pop("TMUX", None)
        step_env.pop("TMUX_PANE", None)
        step_env.pop("TMUX_ORIGIN_PANE", None)
        step_env.pop("TMUX_PLUGIN_MANAGER_PATH", None)
    else:
        step_env = env
    proc = subprocess.run(cmd, cwd=REPO_ROOT, env=step_env, check=False)
    ok = proc.returncode == 0
    status = "PASS" if ok else f"FAIL (exit {proc.returncode})"
    print(f"--- {name}: {status} ---\n", flush=True)
    return ok


def run_tmux_suites() -> bool:
    with tempfile.TemporaryDirectory(prefix="ak-tmux-test-") as tmp:
        tmp_path = Path(tmp)
        home = tmp_path / "home"
        xdg_cfg = tmp_path / "config"
        xdg_cache = tmp_path / "cache"
        xdg_state = tmp_path / "state"
        xdg_data = tmp_path / "data"
        tmx_dir = tmp_path / "tmx"
        for d in (home, xdg_cfg, xdg_cache, xdg_state, xdg_data / "nvim", tmx_dir):
            d.mkdir(parents=True, mode=0o700, exist_ok=True)
        # Allow nvim-nav-test.sh to read repo nvim config and plugins inside isolated XDG dirs
        (xdg_cfg / "nvim").symlink_to(REPO_ROOT / "nvim")
        real_nvim_data = Path.home() / ".local" / "share" / "nvim"
        for sub in ("site", "treesitter", "mason"):
            src = real_nvim_data / sub
            if src.is_dir():
                (xdg_data / "nvim" / sub).symlink_to(src)
        real_tmux_plugins = Path.home() / ".tmux" / "plugins"
        if real_tmux_plugins.is_dir():
            (home / ".tmux").mkdir(mode=0o700, exist_ok=True)
            (home / ".tmux" / "plugins").symlink_to(real_tmux_plugins)

        env = os.environ.copy()
        # Clear outer tmux client variables so isolated attach_client.py tests can attach
        # and no helper can ever contact a live user tmux socket.
        env.pop("TMUX", None)
        env.pop("TMUX_PANE", None)
        env.pop("TMUX_ORIGIN_PANE", None)
        env.pop("TMUX_PLUGIN_MANAGER_PATH", None)
        if env.get("TERM", "") in ("", "dumb"):
            env["TERM"] = "xterm-256color"
        env["HOME"] = str(home)
        env["TMUX_CONF"] = str(REPO_ROOT / "tmux")
        env["TMUX_RESURRECT_DIR"] = str(Path.home() / ".tmux/plugins/tmux-resurrect/scripts")
        env["TMUX_TMPDIR"] = str(tmx_dir)
        env["XDG_CONFIG_HOME"] = str(xdg_cfg)
        env["XDG_CACHE_HOME"] = str(xdg_cache)
        env["XDG_STATE_HOME"] = str(xdg_state)
        env["XDG_DATA_HOME"] = str(xdg_data)
        return run_step(
            "tmux component suites (isolated XDG + sockets)",
            ["bash", str(REPO_ROOT / "tmux" / "tests" / "run-all.sh")],
            env=env,
        )


def run_nvim_check() -> bool:
    with tempfile.TemporaryDirectory(prefix="ak-nvim-check-") as tmp:
        tmp_path = Path(tmp)
        xdg_cfg = tmp_path / "config"
        xdg_cache = tmp_path / "cache"
        xdg_cfg.mkdir(mode=0o700)
        xdg_cache.mkdir(mode=0o700)
        (xdg_cfg / "nvim").symlink_to(REPO_ROOT / "nvim")

        env = os.environ.copy()
        env.pop("TMUX", None)
        env.pop("TMUX_PANE", None)
        env.pop("TMUX_ORIGIN_PANE", None)
        env.pop("TMUX_PLUGIN_MANAGER_PATH", None)
        env["XDG_CONFIG_HOME"] = str(xdg_cfg)
        env["XDG_CACHE_HOME"] = str(xdg_cache)
        return run_step(
            "neovim headless suite",
            ["sh", str(REPO_ROOT / "nvim" / "scripts" / "check.sh")],
            env=env,
        )


def run_fish_syntax() -> bool:
    fish_files: list[str] = [str(REPO_ROOT / "fish" / "config.fish")]
    for sub in ("functions", "completions", "conf.d"):
        sub_dir = REPO_ROOT / "fish" / sub
        if sub_dir.is_dir():
            fish_files.extend(str(p) for p in sorted(sub_dir.glob("*.fish")))
    return run_step("fish syntax check (fish -n)", ["fish", "-n", *fish_files])


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Run unified AIKYA test suites.")
    parser.add_argument(
        "--unit-only",
        action="store_true",
        help="Run only tests/test_*.py unittest suites.",
    )
    args = parser.parse_args(argv)

    results: list[tuple[str, bool]] = []

    py_ok = run_step(
        "python test suites (tests/test_*.py)",
        [
            sys.executable,
            "-m",
            "unittest",
            "discover",
            "-s",
            str(REPO_ROOT / "tests"),
            "-p",
            "test_*.py",
            "-v",
        ],
    )
    results.append(("python_tests", py_ok))

    if not args.unit_only:
        results.append(("fish_syntax", run_fish_syntax()))
        results.append(
            (
                "keybinds_check",
                run_step(
                    "keybinding conflict validator",
                    [
                        sys.executable,
                        str(REPO_ROOT / "scripts" / "keybinds-check"),
                        "--check",
                    ],
                ),
            )
        )
        results.append(("nvim_check", run_nvim_check()))
        results.append(("tmux_suites", run_tmux_suites()))

    failed = [name for name, ok in results if not ok]
    print("=== Summary ===")
    for name, ok in results:
        print(f"  {name}: {'PASS' if ok else 'FAIL'}")
    if failed:
        print(f"FAILED: {', '.join(failed)}")
        return 1
    print("ALL AIKYA SUITES PASSED")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
