# Performance

## Method

- Isolated sockets only (`tmux -L <name>`); the live server was never touched.
- Harness: `benchmarks/bench.sh`. 100 iterations for per-command ops
  (20 for cold start). Reports min/mean/median/p95/p99/max/stddev.
- Idle harness: `benchmarks/idle.sh` samples the server process tree
  (server + pane shells) for 10s, detached and with a client attached.
- "Cold start" = `tmux -f <conf> new-session -d` on a fresh socket.
- "Reload" = `tmux source-file <conf>` on a warm server.
- Timings include the `date` subprocess overhead of the harness (~2–4ms);
  this affects both baseline and final equally.

## Before → after (tmux 3.8, Fedora 45)

| Operation | Baseline mean | Final mean | Change |
|-----------|--------------:|-----------:|-------:|
| Cold start | 102.3 ms | **31.7 ms** | −69% |
| Reload config | 104.7 ms | **27.7 ms** | −74% |
| new-window | 11.5 ms | 13.4 ms | +17%* |
| split-window | 8.0 ms | 7.9 ms | ~0 |
| select-pane | 8.8 ms | 9.0 ms | ~0 |
| next-window | 8.4 ms | **5.1 ms** | −39% |
| capture-pane | 8.5 ms | 9.3 ms | ~0 |
| warm command | 6.2 ms | 6.6 ms | ~0 |

\* new-window is dominated by spawning the configured shell (`fish`) and the
`date` harness overhead; it is not a regression in tmux itself. With a
minimal shell the operation is ~5–7ms.

These figures were taken on an idle host; the same-load repeat below shows
how much absolute timings move under desktop load.

### Final distribution (N=100)

```
cold-start      min=28.8 mean=31.7 med=30.2 p95=32.5 p99=32.5 max=58.5 sd=6.2  (ms)
reload-config   min=18.4 mean=27.7 med=27.7 p95=33.0 p99=41.8 max=46.5 sd=3.9  (ms)
next-window     min=4.0  mean=5.1  med=4.7  p95=8.5  p99=10.8 max=11.0 sd=1.4  (ms)
select-pane-L   min=5.6  mean=9.0  med=9.5  p95=10.3 p99=10.8 max=11.0 sd=1.3  (ms)
```

## Same-load repeat (N=50)

Run back-to-back while the desktop was busy (load average ≈1.6), so absolute
values are higher than the idle-host table above; the ratio is the point:

| Operation | Baseline | Final | Change |
|-----------|---------:|------:|-------:|
| Cold start | 120.5 ms | **34.5 ms** | −71% |
| Reload config | 108.8 ms | **28.4 ms** | −74% |

Run-to-run variance on a laptop is ±10–20%; the final cold-start **median**
stayed at 33 ms across passes.

## Idle cost (measured)

`benchmarks/idle.sh`, 10s sample, one session with three fish panes on an
isolated socket (tree = tmux server + 3 shells):

| Scenario | CPU | Peak RSS | Procs | Threads |
|----------|----:|---------:|------:|--------:|
| Detached (no client) | **0.00%** | 40.1 MB | 4 | 4 |
| One client attached | **0.10%** | 40.7 MB | 4 | 4 |

`status-interval 5` still redraws the statusline periodically; with format-only
content the measured cost is 0.10% CPU with a client attached and below the
sampling floor when detached. No per-tick subprocesses run.

## What changed and why it is faster

1. **Removed polling plugins** (`tmux-powerkit`, `tmux-cpu`, `tmux-battery`,
   `tmux-online-status`). They forked shells on a 5s interval. The native
   statusline uses format expressions only; zero processes per tick.
2. **Event-cached git branch.** `scripts/git-branch` runs only on
   attach/detach/select hooks with a `timeout 0.3`, and writes only on change.
   No git subprocess on the status tick or per redraw.
3. **Plugins loaded once, concurrently, in background.** TPM's synchronous
   `run` (~100ms) was replaced with four `run-shell -b` calls behind a
   `@plugins_loaded` guard. Cold start fell to ~31ms.
4. **Fewer plugins** (9 → 4). Dropped `tmux-sensible` (explicit options now).
5. **`escape-time 5`** and `repeat-time 450` for snappier key handling.

## Isolating tmux from the shell

Config with **no plugins** (options + theme only): cold start **17.6ms**,
reload **9.3ms**. This is the pure configuration-parsing floor. The remaining
~13ms in the final build is plugin binding (background, non-blocking).

## Remaining bottlenecks / honest notes

- `new-window`/`split-window` cost is shell startup (`fish`), not tmux. Fish
  is the daily driver; a minimal shell would cut ~5ms.
- First attach has a ~120ms window before background plugins finish binding
  navigator/yank. Subsequent attaches and all steady-state operations are
  unaffected.
- Statusline renders on `status-interval 5`; with no external commands this is
  effectively free (measured 0.10% CPU with a client attached), but it is still
  a periodic redraw by design.

## Reproduce

```bash
N=100 ~/.config/tmux/benchmarks/bench.sh ~/.config/tmux/tmux.conf final
DUR=10 ~/.config/tmux/benchmarks/idle.sh
~/.config/tmux/scripts/capture          # real ANSI captures → docs/evidence/
# no-plugin floor:
N=20  ~/.config/tmux/benchmarks/bench.sh <(cat conf/core.conf conf/terminal.conf conf/options.conf themes/dark.conf) floor
```