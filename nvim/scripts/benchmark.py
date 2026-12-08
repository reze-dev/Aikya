#!/usr/bin/env python3
"""Measure Neovim's warm startup marker and process wall time in milliseconds."""
import argparse
import errno
import fcntl
import math
import os
import pty
import select
from pathlib import Path
import statistics
import struct
import subprocess
import termios
import tempfile
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--runs", type=int, default=100)
parser.add_argument("--warmups", type=int, default=5)
parser.add_argument("--cwd", type=Path, default=Path.cwd())
parser.add_argument("--config-home", type=Path)
parser.add_argument("--ui", action="store_true", help="run the native TUI in a 100x30 pseudoterminal")
parser.add_argument("--rss", action="store_true", help="record peak resident memory using GNU time")
parser.add_argument("--warm-completion-server", action="store_true",
                    help="send a successful gopls completion request before timing completion-result")
parser.add_argument("--feature", choices=("oil", "picker", "lsp", "completion", "completion-result",
                                          "completion-ranking", "debug-ui", "statusline", "harpoon"))
parser.add_argument("target", nargs="?")
args = parser.parse_args()
if args.runs < 1 or args.warmups < 0:
    parser.error("use at least one measured run and a nonnegative warmup count")

if args.feature and args.ui:
    parser.error("--feature requires headless Neovim")
if args.feature == "completion-result" and args.target:
    parser.error("completion-result creates its own Go fixture")
if args.warm_completion_server and args.feature != "completion-result":
    parser.error("--warm-completion-server requires --feature completion-result")
env = dict(os.environ, NVIM_SKIP_MASON_INSTALL="1", NVIM_SKIP_AUTO_INSTALL="1")
if args.feature:
    env["NVIM_BENCH_FEATURE"] = args.feature
    env["NVIM_BENCH_SCRIPT"] = str(Path(__file__).with_name("feature-benchmark.lua").resolve())
if args.config_home:
    env["XDG_CONFIG_HOME"] = str(args.config_home.resolve())

def run_tui(command):
    # Answer the terminal queries Neovim waits on before painting and exiting.
    replies = {
        b"\x1b[c": b"\x1b[?1;2c",
        b"\x1b[5n": b"\x1b[0n",
        b"\x1b]11;?\x07": b"\x1b]11;rgb:0000/0000/0000\x07",
    }
    master, slave = pty.openpty()
    try:
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 100, 0, 0))
        with subprocess.Popen(command, cwd=args.cwd, env=dict(env, TERM="xterm-256color"),
                              stdin=slave, stdout=slave, stderr=slave) as process:
            os.close(slave)
            slave = None
            output = bytearray()
            deadline = time.monotonic() + 30
            while time.monotonic() < deadline:
                if not select.select([master], [], [], deadline - time.monotonic())[0]:
                    break
                try:
                    chunk = os.read(master, 32768)
                    output.extend(chunk)
                    for query, answer in replies.items():
                        for _ in range(chunk.count(query)):
                            os.write(master, answer)
                except OSError as exc:
                    if exc.errno != errno.EIO:
                        raise
                    return process.wait(timeout=2), output.decode(errors="replace")
            process.kill()
            raise SystemExit("TUI startup timed out")
    finally:
        os.close(master)
        if slave is not None:
            os.close(slave)


startup, wall, features, memory = [], [], [], []
ranking_backends = set()
completion_phases = {
    "input-to-request": [],
    "lsp-roundtrip": [],
    "reply-to-menu": [],
}
with tempfile.TemporaryDirectory(prefix="nvim-startup-") as tmp:
    profile = Path(tmp) / "startup.log"
    rss_output = Path(tmp) / "rss"
    command = ["nvim", "-i", "NONE", "--startuptime", str(profile)]
    run_cwd = args.cwd
    if args.feature == "harpoon":
        env["XDG_STATE_HOME"] = str(Path(tmp) / "state")
    if not args.ui:
        command.append("--headless")
    if args.target:
        command.append(args.target)
    if args.feature == "completion-result":
        run_cwd = Path(tmp) / "go"
        run_cwd.mkdir()
        (run_cwd / "go.mod").write_text("module example.com/completion\n\ngo 1.22\n")
        (run_cwd / "main.go").write_text(
            "package main\n\n"
            "// square returns its input squared.\n"
            "func square(x int) int { return x*x }\n"
            "func main() { _ = square(2) }\n"
        )
        env["XDG_STATE_HOME"] = str(Path(tmp) / "state")
        env["GOWORK"] = "off"
        env["NVIM_SMOKE_COMPLETION_MODE"] = "first-input"
        if args.warm_completion_server:
            env["NVIM_BENCH_WARM_COMPLETION_SERVER"] = "1"
        env["NVIM_BENCH_SCRIPT"] = str(Path(__file__).with_name("completion-smoke.lua").resolve())
        command.append("main.go")
    if args.feature:
        command.append('+lua dofile(vim.env.NVIM_BENCH_SCRIPT)')
    if args.rss:
        command = ["/usr/bin/time", "-f", "%M", "-o", str(rss_output), *command]
    if args.feature not in ("completion", "completion-result"):
        command.append(
            '+lua vim.schedule(function() vim.cmd("redraw"); vim.cmd(vim.v.errmsg == "" and "qa!" or "cquit 1") end)'
            if args.ui else "+qa!"
        )
    for index in range(args.warmups + args.runs):
        profile.unlink(missing_ok=True)
        started = time.perf_counter()
        if args.ui:
            code, error = run_tui(command)
            failed = code != 0
        else:
            run = subprocess.run(command, cwd=run_cwd, env=env, capture_output=True, text=True, timeout=30)
            code, error = run.returncode, run.stderr.strip()
            failed = code != 0 or bool(error)
        elapsed = (time.perf_counter() - started) * 1000
        if failed:
            raise SystemExit(f"startup error (exit {code}):\n{error[-4000:]}")
        markers = [line for line in profile.read_text().splitlines() if "--- NVIM STARTED ---" in line]
        if not markers:
            raise SystemExit("Neovim did not record a startup marker")
        marker = markers[-1]
        if args.feature == "completion-ranking":
            backend = next(line for line in run.stdout.splitlines() if line.startswith("IDE_BLINK_BACKEND="))
            ranking_backends.add(backend.split("=", 1)[1])
        if index >= args.warmups:
            startup.append(float(marker.split()[0]))
            wall.append(elapsed)
            if args.feature:
                line = next(line for line in run.stdout.splitlines() if line.startswith("IDE_FEATURE_MS="))
                sample = float(line.split("=")[1])
                features.append(sample * 1000 if args.feature == "statusline" else sample)
                if args.feature == "completion-result":
                    for name, samples in completion_phases.items():
                        prefix = f"IDE_{name.upper().replace('-', '_')}_MS="
                        phase = next(line for line in run.stdout.splitlines() if line.startswith(prefix))
                        samples.append(float(phase.removeprefix(prefix)))
            if args.rss:
                memory.append(int(rss_output.read_text()) / 1024)

if ranking_backends:
    if len(ranking_backends) != 1:
        raise SystemExit(f"Blink selected different backends across runs: {sorted(ranking_backends)}")
    print(f"Blink ranking backend: {next(iter(ranking_backends))}")

metrics = [("startup", startup, "ms"), ("wall", wall, "ms"),
           ("feature", features, "µs" if args.feature == "statusline" else "ms"), ("rss", memory, "MiB")]
metrics.extend((label, samples, "ms") for label, samples in completion_phases.items())
for label, samples, unit in metrics:
    if not samples:
        continue
    ordered = sorted(samples)
    p95 = ordered[math.ceil(.95 * len(ordered)) - 1]
    p99 = ordered[math.ceil(.99 * len(ordered)) - 1]
    print(f"{label:7} n={len(samples)} min={min(samples):.2f} mean={statistics.mean(samples):.2f} "
          f"median={statistics.median(samples):.2f} p95={p95:.2f} p99={p99:.2f} "
          f"max={max(samples):.2f} sd={statistics.pstdev(samples):.2f} {unit}")
