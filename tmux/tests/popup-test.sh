#!/usr/bin/env bash
# popup-test · display-popup execution, cwd inheritance, focus/session safety.
# Requires a client; a headless pty client is attached for the test.
set -uo pipefail
unset TMUX TMUX_PANE TMUX_ORIGIN_PANE TMUX_PLUGIN_MANAGER_PATH
if [[ -z "${TERM:-}" || "${TERM:-}" == "dumb" ]]; then
  export TERM="xterm-256color"
fi
CONF="${TMUX_CONF:-$HOME/.config/tmux}"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
S="pop_$$"
TMP="$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/aikya-popup.XXXXXX")"
mkdir -p "$TMP/tmx" && chmod 700 "$TMP/tmx"
export TMUX_TMPDIR="$TMP/tmx"
OUT="$TMP/popup-test"
PASS=0; FAIL=0; CPID=""
ok(){ echo "  ✓ $*"; PASS=$((PASS+1)); }
no(){ echo "  ✗ $*"; FAIL=$((FAIL+1)); }
cleanup(){ [[ -n "$CPID" ]] && kill "$CPID" 2>/dev/null || true; tmux -L "$S" kill-server 2>/dev/null || true; rm -rf "$TMP"; }
trap cleanup EXIT

echo "popup test (isolated socket)"

tmux -L "$S" -f "$CONF/tmux.conf" new-session -d -s pop -c /tmp
sleep 0.5
python3 "$HERE/attach_client.py" "$S" pop 20 >/dev/null 2>&1 & CPID=$!
sleep 1.2
n="$(tmux -L "$S" list-clients 2>/dev/null | wc -l)"
[[ "$n" -ge 1 ]] && ok "client attached ($n)" || { no "no client; popups need one"; echo; echo "result: $PASS passed, $FAIL failed"; exit 1; }

# 1. Popup runs a command and exits cleanly.
timeout 8 tmux -L "$S" display-popup -E -w 50% -h 50% "sh -c 'echo popup-ok > $OUT'"
rc=$?
[[ "$rc" -eq 0 ]] && ok "display-popup -E exit 0" || no "popup exit $rc"
[[ "$(cat "$OUT" 2>/dev/null)" == "popup-ok" ]] && ok "popup command executed" || no "popup command did not run"

# 2. Popup inherits the requested working directory.
timeout 8 tmux -L "$S" display-popup -E -d /usr "sh -c 'pwd > $OUT.cwd'"
[[ "$(cat "$OUT.cwd" 2>/dev/null)" == "/usr" ]] && ok "popup cwd inheritance (/usr)" || no "popup cwd wrong ($(cat "$OUT.cwd" 2>/dev/null))"

# 3. Popup does not kill the session or detach the client.
tmux -L "$S" has-session -t pop 2>/dev/null && ok "session survives popup" || no "session died"
[[ "$(tmux -L "$S" list-clients 2>/dev/null | wc -l)" -ge 1 ]] && ok "client still attached after popup" || no "client detached"

# 4. Interactive bindings use display-popup (and sized, not full-screen).
for k in f a D g e m t v; do
  b="$(tmux -L "$S" list-keys -T prefix "$k" 2>/dev/null)"
  [[ "$b" == *display-popup* ]] && ok "prefix $k opens a popup" || no "prefix $k not a popup"
done
tmux -L "$S" list-keys -T prefix a 2>/dev/null | grep -q '80%' && ok "launcher popup is sized (80%)" || no "launcher sizing missing"

echo
echo "result: $PASS passed, $FAIL failed"
(( FAIL == 0 ))