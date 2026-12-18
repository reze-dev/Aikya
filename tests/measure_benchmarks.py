#!/usr/bin/env python3
"""Repeatable isolated performance and idle-resource measurement harness for AIKYA.

Measures real wall-clock latencies (min, median, mean, p95, max), CLI peak RSS
(`resource.getrusage(RUSAGE_CHILDREN)` / `/proc`), Neovim headless startup,
and isolated Tmux cold/warm/statusline/idle-CPU overhead without touching any
live user configuration or Tmux server.
"""

from __future__ import annotations

import argparse
import json
import math
import os
import re
import resource
import shutil
import statistics
import subprocess
import tempfile
import time
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parent.parent


def _percentile(sorted_vals: list[float], pct: float) -> float:
    if not sorted_vals:
        return 0.0
    k = (len(sorted_vals) - 1) * (pct / 100.0)
    f = math.floor(k)
    c = math.ceil(k)
    if f == c:
        return sorted_vals[int(k)]
    return sorted_vals[f] * (c - k) + sorted_vals[c] * (k - f)


def _bench_cmd(
    cmd: list[str],
    *,
    cwd: Path,
    env: dict[str, str],
    warmup: int = 3,
    runs: int = 20,
    allow_nonzero: bool = False,
) -> dict[str, Any]:
    for _ in range(warmup):
        p = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True)
        if p.returncode != 0 and not allow_nonzero:
            return {
                "ok": False,
                "exit_code": p.returncode,
                "stderr": p.stderr.strip(),
            }

    samples_ms: list[float] = []
    last_rc = 0
    for _ in range(runs):
        t0 = time.perf_counter_ns()
        p = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True)
        t1 = time.perf_counter_ns()
        last_rc = p.returncode
        if p.returncode != 0 and not allow_nonzero:
            return {
                "ok": False,
                "exit_code": p.returncode,
                "stderr": p.stderr.strip(),
            }
        samples_ms.append((t1 - t0) / 1_000_000.0)

    samples_ms.sort()
    return {
        "ok": True,
        "runs": runs,
        "warmup": warmup,
        "exit_code": last_rc,
        "min_ms": round(samples_ms[0], 3),
        "median_ms": round(statistics.median(samples_ms), 3),
        "mean_ms": round(statistics.fmean(samples_ms), 3),
        "p95_ms": round(_percentile(samples_ms, 95.0), 3),
        "max_ms": round(samples_ms[-1], 3),
    }


def _measure_peak_rss_mib(cmd: list[str], *, cwd: Path, env: dict[str, str]) -> float | None:
    # Run inside a short Python child so RUSAGE_CHILDREN reflects only that command.
    probe = subprocess.run(
        [
            "python3",
            "-c",
            (
                "import resource, subprocess, sys; "
                "p = subprocess.run(sys.argv[1:], capture_output=True); "
                "ru = resource.getrusage(resource.RUSAGE_CHILDREN); "
                "print(f'{p.returncode},{ru.ru_maxrss}')"
            ),
            *cmd,
        ],
        cwd=cwd,
        env=env,
        capture_output=True,
        text=True,
        check=True,
    )
    _, maxrss_kb_str = probe.stdout.strip().split(",", 1)
    return round(int(maxrss_kb_str) / 1024.0, 2)


def _proc_cpu_ticks(pid: int) -> int | None:
    try:
        stat_txt = Path(f"/proc/{pid}/stat").read_text(encoding="utf-8")
    except OSError:
        return None
    rparen = stat_txt.rfind(")")
    if rparen == -1:
        return None
    fields = stat_txt[rparen + 2 :].split()
    # fields[11]=utime, fields[12]=stime (0-indexed after comm + state? wait: field 3=state is fields[0])
    # /proc/pid/stat: 1=pid, 2=comm, 3=state(fields[0]), ..., 14=utime(fields[11]), 15=stime(fields[12])
    return int(fields[11]) + int(fields[12])


def run_benchmarks(
    *,
    aikya_bin: Path,
    runs: int = 20,
    tmux_idle_secs: float = 5.0,
) -> dict[str, Any]:
    results: dict[str, Any] = {
        "aikya_binary": str(aikya_bin),
        "runs": runs,
        "cli": {},
        "neovim": {},
        "tmux": {},
    }

    with tempfile.TemporaryDirectory(prefix="ak-bench-") as td:
        base = Path(td)
        home = base / "h"
        cfg = home / ".config"
        cache = home / ".cache"
        state = home / ".local" / "state"
        data = home / ".local" / "share"
        rt = base / "rt"
        tmx = base / "tmx"
        repo = base / "proj"
        for d in (home, cfg, cache, state, data, repo):
            d.mkdir(parents=True, exist_ok=True, mode=0o755)
        for d in (rt, tmx):
            d.mkdir(parents=True, exist_ok=True, mode=0o700)

        env = os.environ.copy()
        for v in (
            "TMUX",
            "TMUX_PANE",
            "TMUX_ORIGIN_PANE",
            "SUPERFILE_ORIGIN_PANE",
            "PALETTE_PANE",
            "TMUX_PLUGIN_MANAGER_PATH",
        ):
            env.pop(v, None)
        env.update(
            {
                "HOME": str(home),
                "XDG_CONFIG_HOME": str(cfg),
                "XDG_CACHE_HOME": str(cache),
                "XDG_STATE_HOME": str(state),
                "XDG_DATA_HOME": str(data),
                "XDG_RUNTIME_DIR": str(rt),
                "TMPDIR": str(rt),
                "TMUX_TMPDIR": str(tmx),
                "TERM": "xterm-256color",
            }
        )

        # Initialize isolated project + seed 50 issues for realistic status/RSS baseline.
        subprocess.run(["git", "init", "-q", "-b", "main", str(repo)], env=env, check=True)
        subprocess.run(
            [str(aikya_bin), "init", "--name", "Bench", "--template", "software-v1", str(repo)],
            env=env,
            capture_output=True,
            check=True,
        )
        for i in range(25):
            subprocess.run(
                [
                    str(aikya_bin),
                    "--project",
                    str(repo),
                    "issue",
                    "create",
                    "--key",
                    f"BN-{i:03d}",
                    "--title",
                    f"Benchmark item {i}",
                ],
                env=env,
                capture_output=True,
                check=True,
            )

        # 1. CLI measurements
        results["cli"]["version"] = _bench_cmd(
            [str(aikya_bin), "--version"], cwd=repo, env=env, runs=runs
        )
        results["cli"]["version_peak_rss_mib"] = _measure_peak_rss_mib(
            [str(aikya_bin), "--version"], cwd=repo, env=env
        )

        # Check if `aikya project status` exists (Stage B Lane 2) else measure `project info`.
        status_probe = subprocess.run(
            [str(aikya_bin), "--project", str(repo), "project", "status"],
            env=env,
            capture_output=True,
            text=True,
        )
        if status_probe.returncode == 0:
            results["cli"]["project_status"] = _bench_cmd(
                [str(aikya_bin), "--project", str(repo), "project", "status"],
                cwd=repo,
                env=env,
                runs=runs,
            )
            results["cli"]["project_status_peak_rss_mib"] = _measure_peak_rss_mib(
                [str(aikya_bin), "--project", str(repo), "project", "status"],
                cwd=repo,
                env=env,
            )
        else:
            results["cli"]["project_status"] = {
                "ok": False,
                "note": "subcommand `project status` absent on pre-M5 baseline; measured `project info` instead",
                "exit_code": status_probe.returncode,
            }
            results["cli"]["project_info"] = _bench_cmd(
                [str(aikya_bin), "--project", str(repo), "project", "info"],
                cwd=repo,
                env=env,
                runs=runs,
            )
            results["cli"]["project_info_peak_rss_mib"] = _measure_peak_rss_mib(
                [str(aikya_bin), "--project", str(repo), "project", "info"],
                cwd=repo,
                env=env,
            )

        results["cli"]["dashboard"] = _bench_cmd(
            [str(aikya_bin), "--project", str(repo), "dashboard"],
            cwd=repo,
            env=env,
            runs=runs,
        )

        # 2. Neovim startup
        if shutil.which("nvim"):
            results["neovim"]["headless_u_none"] = _bench_cmd(
                ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "+qa"],
                cwd=repo,
                env=env,
                runs=runs,
            )
            # Also measure default `nvim --headless +qa` (mnw wrapper on NixOS, or isolated XDG nvim on Fedora).
            results["neovim"]["headless_default_wrapper"] = _bench_cmd(
                ["nvim", "--headless", "-i", "NONE", "+qa"],
                cwd=repo,
                env=env,
                runs=runs,
                allow_nonzero=True,
            )
        else:
            results["neovim"]["error"] = "nvim binary not installed"

        # 3. Tmux cold/warm/statusline/idle CPU
        if shutil.which("tmux"):
            tmux_conf = REPO_ROOT / "tmux" / "tmux.conf"
            tmx_env = {**env, "TMUX_CONF": str(REPO_ROOT / "tmux")}
            sock_cold = f"ak-bench-cold-{os.getpid()}"
            sock_idle = f"ak-bench-idle-{os.getpid()}"

            try:
                # Cold server start + teardown samples (distinct socket per iteration to avoid server-exit race)
                cold_samples: list[float] = []
                for idx in range(min(runs, 10)):
                    cold_sock = f"{sock_cold}-{idx}"
                    t0 = time.perf_counter_ns()
                    p = subprocess.run(
                        [
                            "tmux",
                            "-L",
                            cold_sock,
                            "-f",
                            str(tmux_conf),
                            "new-session",
                            "-d",
                            "-s",
                            "bench",
                            "sleep 5",
                        ],
                        env=tmx_env,
                        capture_output=True,
                        text=True,
                    )
                    t1 = time.perf_counter_ns()
                    subprocess.run(
                        ["tmux", "-L", cold_sock, "kill-server"],
                        env=tmx_env,
                        capture_output=True,
                    )
                    if p.returncode == 0:
                        cold_samples.append((t1 - t0) / 1_000_000.0)
                cold_samples.sort()
                results["tmux"]["cold_start"] = {
                    "runs": len(cold_samples),
                    "min_ms": round(cold_samples[0], 3) if cold_samples else None,
                    "median_ms": round(statistics.median(cold_samples), 3) if cold_samples else None,
                    "mean_ms": round(statistics.fmean(cold_samples), 3) if cold_samples else None,
                    "p95_ms": round(_percentile(cold_samples, 95.0), 3) if cold_samples else None,
                }

                # Persistent idle server for warm session create/kill, statusline poll check, and idle CPU
                subprocess.run(
                    [
                        "tmux",
                        "-L",
                        sock_idle,
                        "-f",
                        str(tmux_conf),
                        "new-session",
                        "-d",
                        "-s",
                        "anchor",
                        "-c",
                        str(repo),
                        "sleep 60",
                    ],
                    env=tmx_env,
                    check=True,
                    capture_output=True,
                )

                warm_samples: list[float] = []
                for idx in range(runs):
                    sname = f"w{idx}"
                    t0 = time.perf_counter_ns()
                    subprocess.run(
                        ["tmux", "-L", sock_idle, "new-session", "-d", "-s", sname, "sleep 5"],
                        env=tmx_env,
                        check=True,
                        capture_output=True,
                    )
                    subprocess.run(
                        ["tmux", "-L", sock_idle, "kill-session", "-t", f"={sname}"],
                        env=tmx_env,
                        check=True,
                        capture_output=True,
                    )
                    t1 = time.perf_counter_ns()
                    warm_samples.append((t1 - t0) / 1_000_000.0)
                warm_samples.sort()
                results["tmux"]["warm_create_kill"] = {
                    "runs": len(warm_samples),
                    "min_ms": round(warm_samples[0], 3),
                    "median_ms": round(statistics.median(warm_samples), 3),
                    "mean_ms": round(statistics.fmean(warm_samples), 3),
                    "p95_ms": round(_percentile(warm_samples, 95.0), 3),
                }

                # Let transient session-created hooks settle before sampling pure idle server CPU.
                time.sleep(0.5)

                # Inspect statusline options for periodic #(...) shell polling
                sl = subprocess.run(
                    ["tmux", "-L", sock_idle, "show-options", "-gv", "status-left"],
                    env=tmx_env,
                    capture_output=True,
                    text=True,
                    check=True,
                ).stdout.strip()
                sr = subprocess.run(
                    ["tmux", "-L", sock_idle, "show-options", "-gv", "status-right"],
                    env=tmx_env,
                    capture_output=True,
                    text=True,
                    check=True,
                ).stdout.strip()
                s_int = subprocess.run(
                    ["tmux", "-L", sock_idle, "show-options", "-gv", "status-interval"],
                    env=tmx_env,
                    capture_output=True,
                    text=True,
                    check=True,
                ).stdout.strip()
                srv_pid = int(
                    subprocess.run(
                        ["tmux", "-L", sock_idle, "display-message", "-p", "#{pid}"],
                        env=tmx_env,
                        capture_output=True,
                        text=True,
                        check=True,
                    ).stdout.strip()
                )
                subproc_hits = re.findall(r"#\([^)]+\)", sl + "\n" + sr)

                # Measure server CPU ticks over tmux_idle_secs
                clk_tck = os.sysconf("SC_CLK_TCK")
                ticks_before = _proc_cpu_ticks(srv_pid)
                time.sleep(tmux_idle_secs)
                ticks_after = _proc_cpu_ticks(srv_pid)
                cpu_ms = None
                cpu_pct = None
                if ticks_before is not None and ticks_after is not None:
                    delta_ticks = max(0, ticks_after - ticks_before)
                    cpu_ms = round((delta_ticks / clk_tck) * 1000.0, 3)
                    cpu_pct = round(((delta_ticks / clk_tck) / tmux_idle_secs) * 100.0, 4)

                results["tmux"]["statusline"] = {
                    "status_interval": s_int,
                    "shell_interpolations_found": len(subproc_hits),
                    "interpolations": subproc_hits,
                }
                results["tmux"]["idle_cpu"] = {
                    "window_secs": tmux_idle_secs,
                    "server_pid": srv_pid,
                    "cpu_ms": cpu_ms,
                    "cpu_percent": cpu_pct,
                }
            finally:
                subprocess.run(["tmux", "-L", sock_cold, "kill-server"], env=tmx_env, capture_output=True)
                subprocess.run(["tmux", "-L", sock_idle, "kill-server"], env=tmx_env, capture_output=True)
        else:
            results["tmux"]["error"] = "tmux binary not installed"

    return results


def main() -> int:
    parser = argparse.ArgumentParser(description="Measure isolated AIKYA performance benchmarks.")
    parser.add_argument(
        "--bin",
        type=Path,
        default=REPO_ROOT / "target" / "release" / "aikya",
        help="Path to aikya binary (defaults to target/release/aikya).",
    )
    parser.add_argument("--runs", type=int, default=20, help="Measured iterations per benchmark.")
    parser.add_argument("--idle-secs", type=float, default=5.0, help="Tmux idle CPU sampling window in seconds.")
    parser.add_argument("--json", type=Path, default=None, help="Optional JSON output file.")
    args = parser.parse_args()

    if not args.bin.is_file():
        print(f"error: aikya binary not found at {args.bin}", file=sys.stderr)
        return 1

    report = run_benchmarks(aikya_bin=args.bin, runs=args.runs, tmux_idle_secs=args.idle_secs)
    if args.json is not None:
        args.json.parent.mkdir(parents=True, exist_ok=True)
        args.json.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
