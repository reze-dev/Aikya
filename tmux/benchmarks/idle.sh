#!/usr/bin/env bash
# idle.sh · measure idle CPU and memory of an isolated tmux server.
# Samples the server process tree (server + pane shells) with no user input,
# once detached and once with a client attached. Never touches the live server.
#
# Usage: DUR=10 benchmarks/idle.sh
set -uo pipefail
CONF="${TMUX_CONF:-$HOME/.config/tmux}"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
S="idle_$$"
DUR="${DUR:-10}"
CPID=""
cleanup(){
  [[ -n "$CPID" ]] && kill "$CPID" 2>/dev/null || true
  tmux -L "$S" kill-server 2>/dev/null || true
}
trap cleanup EXIT

command -v python3 >/dev/null 2>&1 || { echo "python3 required" >&2; exit 1; }

tmux -L "$S" -f "$CONF/tmux.conf" new-session -d -s idle -c /tmp
tmux -L "$S" new-window -d -t idle -n shell -c /tmp
tmux -L "$S" split-window -d -t idle:shell -c /tmp
# Wait for background plugin loading to finish, then settle.
for _ in $(seq 60); do
  [[ "$(tmux -L "$S" show -gv @plugins_loaded 2>/dev/null)" == "1" ]] && break
  sleep 0.05
done
sleep 1
PID="$(tmux -L "$S" display -p '#{pid}')"
[[ -r "/proc/$PID/stat" ]] || { echo "cannot read server pid $PID" >&2; exit 1; }

measure(){
  python3 - "$PID" "$DUR" "$1" <<'PY'
import os, sys, time
root, dur, label = int(sys.argv[1]), float(sys.argv[2]), sys.argv[3]
hz = os.sysconf("SC_CLK_TCK")

def tree(r):
    ppid = {}
    for name in os.listdir("/proc"):
        if not name.isdigit():
            continue
        try:
            data = open(f"/proc/{name}/stat").read()
            rest = data[data.rfind(")")+2:].split()
            ppid[int(name)] = int(rest[1])
        except (OSError, IndexError, ValueError):
            pass
    kids = {}
    for pid, pp in ppid.items():
        kids.setdefault(pp, []).append(pid)
    out, stack = [], [r]
    while stack:
        p = stack.pop()
        out.append(p)
        stack.extend(kids.get(p, []))
    return out

def ticks(pid):
    try:
        data = open(f"/proc/{pid}/stat").read()
        rest = data[data.rfind(")")+2:].split()
        return int(rest[11]) + int(rest[12])
    except (OSError, IndexError, ValueError):
        return 0

def rss_kb(pid):
    try:
        for line in open(f"/proc/{pid}/status"):
            if line.startswith("VmRSS:"):
                return int(line.split()[1])
    except OSError:
        pass
    return 0

def threads(pid):
    try:
        for line in open(f"/proc/{pid}/status"):
            if line.startswith("Threads:"):
                return int(line.split()[1])
    except OSError:
        pass
    return 0

def snap():
    ps = tree(root)
    return sum(ticks(p) for p in ps), ps, sum(rss_kb(p) for p in ps), sum(threads(p) for p in ps)

t0, ps, _, _ = snap()
start = time.monotonic()
rss_max = 0
while time.monotonic() - start < dur:
    time.sleep(0.5)
    _, ps, rss, thr = snap()
    rss_max = max(rss_max, rss)
elapsed = time.monotonic() - start
t1, ps, rss, thr = snap()
rss_max = max(rss_max, rss)
cpu = (t1 - t0) / hz / elapsed * 100.0
print(f"{label:<12} {cpu:8.2f} {rss_max/1024:10.1f} {len(ps):6d} {thr:8d}")
PY
}

echo "idle benchmark · isolated socket, ${DUR}s sample"
echo "server pid $PID · status-interval $(tmux -L "$S" show -gv status-interval)s · window-size $(tmux -L "$S" show -gv window-size)"
printf '%-12s %8s %10s %6s %8s\n' scenario 'cpu%' 'rss_max_MB' procs threads
measure detached

python3 "$HERE/../tests/attach_client.py" "$S" idle $((DUR + 8)) >/dev/null 2>&1 &
CPID=$!
for _ in $(seq 40); do
  [[ "$(tmux -L "$S" list-clients 2>/dev/null | wc -l)" -ge 1 ]] && break
  sleep 0.05
done
sleep 1
measure attached
kill "$CPID" 2>/dev/null || true
CPID=""
echo
echo "note: CPU% = server-tree CPU ticks / elapsed; RSS = peak tree RSS."
