#!/usr/bin/env bash
# Benchmark harness for tmux using isolated sockets. Never touches live servers.
# Usage: bench.sh [config-file] [label]
set -euo pipefail
CONF="${1:-/dev/null}"
LABEL="${2:-baseline}"
SOCK="bench_$$"
N="${N:-100}"
TMP="$(mktemp -d)"
trap 'tmux -L "$SOCK" kill-server 2>/dev/null || true; rm -rf "$TMP"' EXIT

timeit() { # name, command...
  local name="$1"; shift
  local out="$TMP/$name"
  : >"$out"
  for ((i=0;i<N;i++)); do
    local s e
    s=$(date +%s.%N)
    "$@" >/dev/null 2>&1 || true
    e=$(date +%s.%N)
    awk -v a="$s" -v b="$e" 'BEGIN{printf "%.6f\n", b-a}' >>"$out"
  done
  summarize "$name" "$out"
}

summarize() {
  local name="$1" file="$2"
  sort -n "$file" | awk -v n="$name" '
    {a[NR]=$1; s+=$1; ss+=$1*$1}
    END{
      mean=s/NR; 
      for(i=1;i<=NR;i++){d=(a[i]-mean)^2; vs+=d}
      sd=sqrt(vs/NR);
      p95=a[int(NR*0.95)]; p99=a[int(NR*0.99)];
      printf "%-22s min=%.1fms mean=%.1fms med=%.1fms p95=%.1fms p99=%.1fms max=%.1fms sd=%.1fms\n", n, a[1]*1000, mean*1000, a[int(NR/2)]*1000, p95*1000, p99*1000, a[NR]*1000, sd*1000;
    }'
}

echo "### tmux benchmark ($LABEL) conf=$CONF N=$N tmux=$(tmux -V)"
tmux -L "$SOCK" -f "$CONF" new-session -d -s main 2>/dev/null || true
timeit "warm-attach-cmd" tmux -L "$SOCK" list-sessions
timeit "new-window" tmux -L "$SOCK" new-window -d
timeit "split-window" tmux -L "$SOCK" split-window -d
timeit "select-pane-L" tmux -L "$SOCK" select-pane -L
timeit "next-window" tmux -L "$SOCK" next-window
timeit "reload-config" tmux -L "$SOCK" source-file "$CONF"
timeit "capture-pane" tmux -L "$SOCK" capture-pane -p
# cold start
: >"$TMP/cold"
for ((i=0;i<20;i++)); do
  tmux -L "c$$" kill-server 2>/dev/null || true
  s=$(date +%s.%N); tmux -L "c$$" -f "$CONF" new-session -d -s s 2>/dev/null || true; e=$(date +%s.%N)
  awk -v a="$s" -v b="$e" 'BEGIN{printf "%.6f\n", b-a}' >>"$TMP/cold"
  tmux -L "c$$" kill-server 2>/dev/null || true
done
summarize "cold-start" "$TMP/cold"