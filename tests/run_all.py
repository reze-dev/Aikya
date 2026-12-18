#!/usr/bin/env python3
"""Unified AIKYA test entrypoint.

Discovers and runs all Python unit/integration suites (tests/test_*.py) plus
component verification gates (fish syntax check, keybinding conflict validator,
Neovim headless suite, isolated-socket Tmux test suites, and optional Cargo
workspace tests) without mutating live user configuration directories.

Explicitly probes and prints host prerequisites (missing optional binaries,
NixOS mnw/NVF wrapper detection, host Tmux plugins, and Python modules) so
environment-specific gaps are diagnosed transparently without masking failures.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent

CORE_TOOLS = (
    "cargo",
    "rustc",
    "git",
    "tmux",
    "nvim",
    "fish",
    "python3",
    "fd",
    "fzf",
    "rg",
    "zoxide",
    "nix",
)
OPTIONAL_TOOLS = (
    "tv",
    "spf",
    "delta",
    "difft",
    "glow",
    "tldr",
    "k9s",
    "obsidian",
    "jq",
    "hyperfine",
    "gh",
    "kubectl",
    "podman",
    "zig",
    "go",
    "xmake",
    "uv",
)


def _detect_nvim_mnw_wrapper(nvim_path: str | None) -> bool:
    if not nvim_path:
        return False
    try:
        head = Path(nvim_path).read_bytes()[:2048].decode("utf-8", errors="replace")
    except OSError:
        return False
    return "mnw-configDir" in head or ("VIMINIT=" in head and "NVIM_APPNAME='nvf'" in head)


def probe_host_environment() -> dict[str, object]:
    """Collect read-only host tool, plugin, and wrapper facts."""
    core = {tool: shutil.which(tool) for tool in CORE_TOOLS}
    optional = {tool: shutil.which(tool) for tool in OPTIONAL_TOOLS}
    nvim_is_mnw = _detect_nvim_mnw_wrapper(core.get("nvim"))

    real_home = Path.home()
    nvim_data = real_home / ".local" / "share" / "nvim"
    tmux_plugins_dir = real_home / ".tmux" / "plugins"

    missing_tmux_plugins = [
        p
        for p in ("tmux-resurrect", "tmux-yank", "vim-tmux-navigator")
        if not (tmux_plugins_dir / p).is_dir()
    ]
    missing_nvim_data = [
        sub
        for sub in ("site", "treesitter", "mason")
        if not (nvim_data / sub).is_dir()
    ]
    has_pyyaml = importlib.util.find_spec("yaml") is not None
    has_active_theme = (REPO_ROOT / "tmux" / "themes" / "active.theme").exists()

    return {
        "platform": platform.platform(),
        "python": sys.version.split()[0],
        "core_present": [k for k, v in core.items() if v],
        "core_missing": [k for k, v in core.items() if not v],
        "optional_present": [k for k, v in optional.items() if v],
        "optional_missing": [k for k, v in optional.items() if not v],
        "nvim_mnw_wrapper": nvim_is_mnw,
        "missing_nvim_data": missing_nvim_data,
        "missing_tmux_plugins": missing_tmux_plugins,
        "has_pyyaml": has_pyyaml,
        "has_repo_active_theme": has_active_theme,
    }


def print_host_probe(probe: dict[str, object]) -> None:
    print("=== Host Prerequisite Probe ===", flush=True)
    print(f"  platform: {probe['platform']} (python {probe['python']})", flush=True)
    print(f"  core present: {', '.join(probe['core_present']) or 'none'}", flush=True)
    if probe["core_missing"]:
        print(f"  core missing: {', '.join(probe['core_missing'])}", flush=True)
    print(
        f"  optional present: {', '.join(probe['optional_present']) or 'none'}",
        flush=True,
    )
    print(
        f"  optional missing: {', '.join(probe['optional_missing']) or 'none'}",
        flush=True,
    )
    print(
        f"  nvim mnw/NVF wrapper: {probe['nvim_mnw_wrapper']}; "
        f"missing ~/.local/share/nvim dirs: {', '.join(probe['missing_nvim_data']) or 'none'}",
        flush=True,
    )
    print(
        f"  missing ~/.tmux/plugins: {', '.join(probe['missing_tmux_plugins']) or 'none'}; "
        f"PyYAML installed: {probe['has_pyyaml']}; "
        f"tmux/themes/active.theme present: {probe['has_repo_active_theme']}",
        flush=True,
    )
    print("", flush=True)


def run_step(
    name: str,
    cmd: list[str],
    *,
    env: dict[str, str] | None = None,
    missing_reason: str | None = None,
) -> tuple[bool, int, str]:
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
    if ok:
        status = "PASS"
    elif missing_reason:
        status = f"FAIL (exit {proc.returncode}; host gaps: {missing_reason})"
    else:
        status = f"FAIL (exit {proc.returncode})"
    print(f"--- {name}: {status} ---\n", flush=True)
    return ok, proc.returncode, status


def run_tmux_suites(probe: dict[str, object]) -> tuple[bool, int, str]:
    missing_bits: list[str] = []
    if probe["missing_tmux_plugins"]:
        missing_bits.append(
            f"~/.tmux/plugins missing [{', '.join(probe['missing_tmux_plugins'])}]"
        )
    if not probe["has_pyyaml"]:
        missing_bits.append("python3 PyYAML missing")
    if probe["nvim_mnw_wrapper"]:
        missing_bits.append("nvim is Nix mnw wrapper")
    reason = "; ".join(missing_bits) if missing_bits else None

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
        # Copy repo tmux config into isolated XDG config so no test can mutate repo files
        iso_tmux_conf = xdg_cfg / "tmux"
        shutil.copytree(REPO_ROOT / "tmux", iso_tmux_conf, symlinks=True)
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
        env["TMUX_CONF"] = str(iso_tmux_conf)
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
            missing_reason=reason,
        )


def run_nvim_check(probe: dict[str, object]) -> tuple[bool, int, str]:
    missing_bits: list[str] = []
    if probe["nvim_mnw_wrapper"]:
        missing_bits.append("host nvim is Nix mnw/NVF wrapper overriding VIMINIT")
    if probe["missing_nvim_data"]:
        missing_bits.append(
            f"~/.local/share/nvim missing [{', '.join(probe['missing_nvim_data'])}]"
        )
    reason = "; ".join(missing_bits) if missing_bits else None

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
            missing_reason=reason,
        )


def run_fish_syntax() -> tuple[bool, int, str]:
    if not shutil.which("fish"):
        return False, 127, "FAIL (fish binary missing from PATH)"
    fish_files: list[str] = [str(REPO_ROOT / "fish" / "config.fish")]
    for sub in ("functions", "completions", "conf.d"):
        sub_dir = REPO_ROOT / "fish" / sub
        if sub_dir.is_dir():
            fish_files.extend(str(p) for p in sorted(sub_dir.glob("*.fish")))
    return run_step("fish syntax check (fish -n)", ["fish", "-n", *fish_files])


def run_cargo_workspace() -> tuple[bool, int, str]:
    if not shutil.which("cargo"):
        return False, 127, "FAIL (cargo binary missing from PATH)"
    env = os.environ.copy()
    env["CARGO_TARGET_DIR"] = str(REPO_ROOT / "target")
    return run_step(
        "cargo workspace tests (locked)",
        ["cargo", "test", "--workspace", "--locked"],
        env=env,
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Run unified AIKYA test suites.")
    parser.add_argument(
        "--unit-only",
        action="store_true",
        help="Run only tests/test_*.py unittest suites.",
    )
    parser.add_argument(
        "--with-cargo",
        action="store_true",
        help="Also run cargo test --workspace --locked.",
    )
    parser.add_argument(
        "--json",
        type=Path,
        default=None,
        help="Write machine-readable host probe and suite summary JSON to PATH.",
    )
    args = parser.parse_args(argv)

    probe = probe_host_environment()
    print_host_probe(probe)

    results: list[tuple[str, bool, int, str]] = []

    py_reason = None
    if not probe["has_repo_active_theme"]:
        py_reason = "repo tmux/themes/active.theme absent for bin/sync"
    ok, rc, st = run_step(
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
        missing_reason=py_reason,
    )
    results.append(("python_tests", ok, rc, st))

    if args.with_cargo:
        ok, rc, st = run_cargo_workspace()
        results.append(("cargo_tests", ok, rc, st))

    if not args.unit_only:
        ok, rc, st = run_fish_syntax()
        results.append(("fish_syntax", ok, rc, st))

        ok, rc, st = run_step(
            "keybinding conflict validator",
            [
                sys.executable,
                str(REPO_ROOT / "scripts" / "keybinds-check"),
                "--check",
            ],
        )
        results.append(("keybinds_check", ok, rc, st))

        ok, rc, st = run_nvim_check(probe)
        results.append(("nvim_check", ok, rc, st))

        ok, rc, st = run_tmux_suites(probe)
        results.append(("tmux_suites", ok, rc, st))

    failed = [name for name, ok, _, _ in results if not ok]
    print("=== Summary ===")
    for name, _, _, status in results:
        print(f"  {name}: {status}")

    if args.json is not None:
        payload = {
            "host_probe": probe,
            "suites": [
                {"name": name, "ok": ok, "exit_code": rc, "status": status}
                for name, ok, rc, status in results
            ],
        }
        args.json.parent.mkdir(parents=True, exist_ok=True)
        args.json.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")

    if failed:
        print(f"FAILED: {', '.join(failed)}")
        return 1
    print("ALL AIKYA SUITES PASSED")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
