#!/usr/bin/env bash
# smoke-test · validate config loads & core workflows on ISOLATED sockets.
# Never touches the live server. Exit 0 = pass.
set -uo pipefail
unset TMUX TMUX_PANE TMUX_ORIGIN_PANE TMUX_PLUGIN_MANAGER_PATH
CONF="${TMUX_CONF:-$HOME/.config/tmux}"
SOCK="smoke_$$"
TMP="$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/aikya-smoke.XXXXXX")"
mkdir -p "$TMP/tmx" && chmod 700 "$TMP/tmx"
export TMUX_TMPDIR="$TMP/tmx"
PASS=0; FAIL=0
ok(){ echo "  ✓ $*"; PASS=$((PASS+1)); }
no(){ echo "  ✗ $*"; FAIL=$((FAIL+1)); }
cleanup(){ tmux -L "$SOCK" kill-server 2>/dev/null || true; rm -rf "$TMP"; }
trap cleanup EXIT

echo "smoke test (isolated socket $SOCK)"

# 1. config loads without error
if tmux -L "$SOCK" -f "$CONF/tmux.conf" new-session -d -s t 2>"$TMP/smoke.err"; then
  ok "config loads"
else
  no "config failed to load"; cat "$TMP/smoke.err"; fi

# 2. reload is idempotent (no error, session survives)
if tmux -L "$SOCK" source-file "$CONF/tmux.conf" 2>"$TMP/smoke.err"; then
  ok "reload idempotent"
else no "reload error"; cat "$TMP/smoke.err"; fi

# 3. session persists across reload
tmux -L "$SOCK" has-session -t t 2>/dev/null && ok "session survives reload" || no "session lost"

# 4. prefix is C-Space
[[ "$(tmux -L "$SOCK" show -gv prefix)" == "C-Space" ]] && ok "prefix C-Space" || no "prefix wrong"

# 5. window/pane creation + cwd inheritance
tmux -L "$SOCK" new-window -d -c /tmp 2>/dev/null && ok "new-window" || no "new-window"
cwd="$(tmux -L "$SOCK" split-window -d -c /usr -P -F '#{pane_current_path}' 2>/dev/null)"
[[ "$cwd" == "/usr" ]] && ok "split-window + cwd ($cwd)" || no "split-window/cwd ($cwd)"

# 6. sessionizer binding present (popup command references sessionizer)
tmux -L "$SOCK" list-keys -T prefix 2>/dev/null | grep -q "sessionizer" && ok "sessionizer binding" || no "sessionizer binding"

# 7. git-branch script runs without error inside the isolated server
printf -v _gb_cmd '%q --set t.0' "$CONF/scripts/git-branch"
tmux -L "$SOCK" run-shell "$_gb_cmd" 2>/dev/null && ok "git-branch script" || no "git-branch script"

# 8. theme files source cleanly
tmux -L "$SOCK" source-file "$CONF/themes/light.conf" 2>/dev/null && ok "light theme" || no "light theme"
tmux -L "$SOCK" source-file "$CONF/themes/dark.conf" 2>/dev/null && ok "dark theme" || no "dark theme"

echo
echo "result: $PASS passed, $FAIL failed"
(( FAIL == 0 ))