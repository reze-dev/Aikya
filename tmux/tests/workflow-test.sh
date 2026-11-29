#!/usr/bin/env bash
# workflow-test · unit checks for session identity + workspace idempotency.
set -uo pipefail
CONF="${TMUX_CONF:-$HOME/.config/tmux}"
PASS=0; FAIL=0
ok(){ echo "  ✓ $*"; PASS=$((PASS+1)); }
no(){ echo "  ✗ $*"; FAIL=$((FAIL+1)); }

echo "workflow test"

# Load sessionizer functions without running main.
# shellcheck disable=SC1090
source "$CONF/scripts/sessionizer" 2>/dev/null

# 1. Stable, filesystem-safe names.
n1="$(session_name_for /home/a/work/api)"
n2="$(session_name_for /home/b/personal/api)"
[[ "$n1" == "$n2" ]] && no "same-basename projects collide ($n1)" || ok "distinct names for duplicate basenames"
[[ "$n1" =~ ^[A-Za-z0-9_-]+$ ]] && ok "name is tmux-safe ($n1)" || no "unsafe name ($n1)"

# 2. Deterministic.
[[ "$(session_name_for /home/a/work/api)" == "$n1" ]] && ok "deterministic" || no "non-deterministic"

# 3. Paths with spaces / unicode.
n3="$(session_name_for "/tmp/My Project/日本語")"
[[ -n "$n3" && "$n3" != *" "* && "$n3" != *"/"* ]] && ok "spaces/unicode handled ($n3)" || no "spaces/unicode ($n3)"

# 4. Symlink resolves to same canonical session.
mkdir -p /tmp/wf_real && ln -sfn /tmp/wf_real /tmp/wf_link
a="$(session_name_for "$(realpath /tmp/wf_real)")"
b="$(session_name_for "$(realpath /tmp/wf_link)")"
[[ "$a" == "$b" ]] && ok "symlink canonicalized" || no "symlink mismatch"

# 5. Workspace idempotency on isolated socket.
SOCK="wf_$$"
trap 'tmux -L "$SOCK" kill-server 2>/dev/null || true; rm -rf /tmp/wf_real /tmp/wf_link' EXIT
tmux -L "$SOCK" -f "$CONF/tmux.conf" new-session -d -s wf -c /tmp
TMUX_CONF="$CONF" tmux -L "$SOCK" run-shell -b "TMUX_CONF=$CONF $CONF/scripts/workspace rust /tmp" 2>/dev/null
sleep 0.6
c1="$(tmux -L "$SOCK" list-windows -t wf -F '#W' | grep -c .)"
TMUX_CONF="$CONF" tmux -L "$SOCK" run-shell -b "TMUX_CONF=$CONF $CONF/scripts/workspace rust /tmp" 2>/dev/null
sleep 0.6
c2="$(tmux -L "$SOCK" list-windows -t wf -F '#W' | grep -c .)"
[[ "$c1" == "$c2" ]] && ok "workspace idempotent ($c1 windows)" || no "workspace duplicated ($c1 -> $c2)"
tmux -L "$SOCK" list-windows -t wf -F '#W' | grep -qx "nvim" && ok "layout windows created" || no "layout windows missing"

echo
echo "result: $PASS passed, $FAIL failed"
(( FAIL == 0 ))