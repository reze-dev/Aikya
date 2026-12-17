#!/usr/bin/env bash
# persistence-test · isolated-socket tmux-resurrect save/restore.
# Verifies session names, window names, pane counts (layout) and working
# directories survive a server kill + restore. Never touches the live server.
set -uo pipefail
unset TMUX TMUX_PANE TMUX_ORIGIN_PANE TMUX_PLUGIN_MANAGER_PATH
CONF="${TMUX_CONF:-$HOME/.config/tmux}"
R="${TMUX_RESURRECT_DIR:-$HOME/.tmux/plugins/tmux-resurrect/scripts}"
STORE="$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/aikya-resurrect.XXXXXX")"
TMP_TMX="$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/aikya-pst-tmx.XXXXXX")"
chmod 700 "$TMP_TMX"
export TMUX_TMPDIR="$TMP_TMX"
S1="pst1_$$"; S2="pst2_$$"
PASS=0; FAIL=0
ok(){ echo "  ✓ $*"; PASS=$((PASS+1)); }
no(){ echo "  ✗ $*"; FAIL=$((FAIL+1)); }
cleanup(){ tmux -L "$S1" kill-server 2>/dev/null || true; tmux -L "$S2" kill-server 2>/dev/null || true; rm -rf "$STORE" "$TMP_TMX"; }
trap cleanup EXIT

echo "persistence test (isolated sockets)"
[[ -x "$R/save.sh" && -x "$R/restore.sh" ]] || { echo "  ✗ resurrect scripts not found at $R"; exit 1; }
mkdir -p "$STORE"

# --- build a workspace -------------------------------------------------
tmux -L "$S1" -f "$CONF/tmux.conf" new-session -d -s projA -c /tmp
sleep 0.6
tmux -L "$S1" new-window -d -t projA -n build -c /usr
tmux -L "$S1" new-window -d -t projA -n test  -c /var
# a split inside 'build' to exercise layout restoration
tmux -L "$S1" split-window -d -t projA:build -c /etc
tmux -L "$S1" set -g @resurrect-dir "$STORE"
sleep 0.2
before_windows="$(tmux -L "$S1" list-windows -t projA -F '#W')"
before_panes="$(tmux -L "$S1" list-panes -t projA:build -F x | wc -l)"
echo "  built: windows=[$(echo $before_windows)] build_panes=$before_panes"

# --- save --------------------------------------------------------------
tmux -L "$S1" run-shell "bash $R/save.sh quiet"
sleep 0.8
[[ -n "$(ls -A "$STORE"/tmux_resurrect_*.txt 2>/dev/null)" ]] && ok "snapshot written" || no "snapshot missing"

# --- simulate reboot: kill the server entirely -------------------------
tmux -L "$S1" kill-server 2>/dev/null
sleep 0.2
tmux -L "$S1" has-session -t projA 2>/dev/null && no "server survived kill" || ok "server killed (reboot simulated)"

# --- restore on a fresh server ----------------------------------------
tmux -L "$S2" -f "$CONF/tmux.conf" new-session -d -s bootstrap -c /
sleep 0.5
tmux -L "$S2" set -g @resurrect-dir "$STORE"
tmux -L "$S2" run-shell "bash $R/restore.sh"
sleep 1.5

# --- verify ------------------------------------------------------------
tmux -L "$S2" has-session -t "=projA" 2>/dev/null && ok "session name restored (projA)" || no "session projA missing"
after_windows="$(tmux -L "$S2" list-windows -t projA -F '#W' 2>/dev/null)"
[[ "$after_windows" == "$before_windows" ]] && ok "window names restored [$(echo $after_windows)]" || no "window names differ: [$after_windows]"
after_panes="$(tmux -L "$S2" list-panes -t projA:build -F x 2>/dev/null | wc -l)"
[[ "$after_panes" == "$before_panes" ]] && ok "pane layout restored (build=$after_panes panes)" || no "pane count $before_panes -> $after_panes"

cwd_build="$(tmux -L "$S2" display-message -p -t projA:build '#{pane_current_path}' 2>/dev/null)"
[[ "$cwd_build" == "/usr" ]] && ok "working directory restored (/usr)" || no "cwd wrong ($cwd_build)"
cwd_test="$(tmux -L "$S2" display-message -p -t projA:test '#{pane_current_path}' 2>/dev/null)"
[[ "$cwd_test" == "/var" ]] && ok "working directory restored (/var)" || no "cwd wrong ($cwd_test)"

# --- safety: no arbitrary command replay ------------------------------
# With @resurrect-capture-pane-contents off, restored panes must be shells,
# not re-executed user commands. 'build' should run the default shell.
cmd_build="$(tmux -L "$S2" display-message -p -t projA:build '#{pane_current_command}' 2>/dev/null)"
[[ "$cmd_build" == "fish" || "$cmd_build" == "bash" || "$cmd_build" == "sh" ]] \
  && ok "no command replay (build pane is '$cmd_build')" || no "unexpected replayed command ($cmd_build)"

echo
echo "result: $PASS passed, $FAIL failed"
(( FAIL == 0 ))