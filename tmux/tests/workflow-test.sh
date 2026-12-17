#!/usr/bin/env bash
# workflow-test · unit checks for session identity + workspace idempotency.
set -uo pipefail
unset TMUX TMUX_PANE TMUX_ORIGIN_PANE TMUX_PLUGIN_MANAGER_PATH
CONF="${TMUX_CONF:-$HOME/.config/tmux}"
TMP="$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/aikya-wf.XXXXXX")"
mkdir -p "$TMP/tmx" && chmod 700 "$TMP/tmx"
export TMUX_TMPDIR="$TMP/tmx"
SOCK="wf_$$"
cleanup(){ tmux -L "$SOCK" kill-server 2>/dev/null || true; rm -rf "$TMP"; }
trap cleanup EXIT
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
mkdir -p "$TMP/wf_real" && ln -sfn "$TMP/wf_real" "$TMP/wf_link"
a="$(session_name_for "$(realpath "$TMP/wf_real")")"
b="$(session_name_for "$(realpath "$TMP/wf_link")")"
[[ "$a" == "$b" ]] && ok "symlink canonicalized" || no "symlink mismatch"

# 5. Workspace idempotency on isolated socket.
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