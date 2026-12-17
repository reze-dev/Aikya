#!/usr/bin/env bash
# integration-test · multi-client attach + nested tmux, isolated sockets.
set -uo pipefail
unset TMUX TMUX_PANE TMUX_ORIGIN_PANE TMUX_PLUGIN_MANAGER_PATH
if [[ -z "${TERM:-}" || "${TERM:-}" == "dumb" ]]; then
  export TERM="xterm-256color"
fi
CONF="${TMUX_CONF:-$HOME/.config/tmux}"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TMP="$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/aikya-int.XXXXXX")"
mkdir -p "$TMP/tmx" && chmod 700 "$TMP/tmx"
export TMUX_TMPDIR="$TMP/tmx"
S="int_$$"; SO="out_$$"; SI="in_$$"
PASS=0; FAIL=0; PIDS=()
ok(){ echo "  ✓ $*"; PASS=$((PASS+1)); }
no(){ echo "  ✗ $*"; FAIL=$((FAIL+1)); }
cleanup(){
  for p in "${PIDS[@]:-}"; do kill "$p" 2>/dev/null || true; done
  tmux -L "$S" kill-server 2>/dev/null || true
  tmux -L "$SO" kill-server 2>/dev/null || true
  tmux -L "$SI" kill-server 2>/dev/null || true
  rm -rf "$TMP"
}
trap cleanup EXIT

echo "integration test (isolated sockets)"

# ---------- multi-client ----------
tmux -L "$S" -f "$CONF/tmux.conf" new-session -d -s shared -c /tmp
sleep 0.6
python3 "$HERE/attach_client.py" "$S" shared 12 >/dev/null 2>&1 & PIDS+=($!)
sleep 0.7
python3 "$HERE/attach_client.py" "$S" shared 12 >/dev/null 2>&1 & PIDS+=($!)
sleep 1.2
n="$(tmux -L "$S" list-clients 2>/dev/null | wc -l)"
[[ "$n" -ge 2 ]] && ok "two clients attached to one session ($n)" || no "expected 2 clients, got $n"
[[ "$(tmux -L "$S" show -gv window-size)" == "latest" ]] && ok "window-size latest" || no "window-size not latest"
# Both clients see the same session/window set.
[[ "$(tmux -L "$S" list-clients -F '#{client_session}' | sort -u)" == "shared" ]] && ok "clients share the session" || no "client sessions differ"

# ---------- nested tmux ----------
tmux -L "$SO" -f "$CONF/tmux.conf" new-session -d -s outer -c /tmp
tmux -L "$SI" -f "$CONF/tmux.conf" new-session -d -s inner -c /tmp
sleep 0.5
# Outer pane runs an inner tmux client (true nesting on a pane pty).
tmux -L "$SO" new-window -d -t outer -n nested "tmux -L $SI attach -t inner"
sleep 1.5
ni="$(tmux -L "$SI" list-clients 2>/dev/null | wc -l)"
[[ "$ni" -ge 1 ]] && ok "nested inner client attached ($ni)" || no "nested inner client missing ($ni)"
# Strong nesting proof: the inner client's tty is the outer pane's tty.
inner_tty="$(tmux -L "$SI" list-clients -F '#{client_tty}' 2>/dev/null | head -1)"
outer_tty="$(tmux -L "$SO" display-message -p -t outer:nested '#{pane_tty}' 2>/dev/null)"
[[ -n "$inner_tty" && "$inner_tty" == "$outer_tty" ]] \
  && ok "inner client runs inside outer pane ($inner_tty)" \
  || no "tty mismatch inner=$inner_tty outer=$outer_tty"

# Prefix forwarding binding exists in both servers (for nested control).
for srv in "$SO" "$SI"; do
  tmux -L "$srv" list-keys -T prefix C-Space 2>/dev/null | grep -q send-prefix \
    && ok "send-prefix bound on $srv" || no "send-prefix missing on $srv"
done

# Independence: killing the inner server must not affect the outer one.
tmux -L "$SI" kill-server 2>/dev/null
sleep 0.3
tmux -L "$SO" has-session -t outer 2>/dev/null && ok "outer survives inner server kill" || no "outer died with inner"
tmux -L "$SO" has-session -t "=inner" 2>/dev/null && no "inner leaked into outer" || ok "servers isolated"

# ---------- detach behaviour ----------
kill "${PIDS[0]}" 2>/dev/null || true
sleep 0.5
tmux -L "$S" has-session -t shared 2>/dev/null && ok "session persists after client detach" || no "session died on detach"

echo
echo "result: $PASS passed, $FAIL failed"
(( FAIL == 0 ))