#!/usr/bin/env bash
# copy-test · copy-mode, buffers, Unicode/multiline, clipboard config.
set -uo pipefail
unset TMUX TMUX_PANE TMUX_ORIGIN_PANE TMUX_PLUGIN_MANAGER_PATH
CONF="${TMUX_CONF:-$HOME/.config/tmux}"
TMP="$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/aikya-copy.XXXXXX")"
mkdir -p "$TMP/tmx" && chmod 700 "$TMP/tmx"
export TMUX_TMPDIR="$TMP/tmx"
S="cp_$$"
PASS=0; FAIL=0
ok(){ echo "  ✓ $*"; PASS=$((PASS+1)); }
no(){ echo "  ✗ $*"; FAIL=$((FAIL+1)); }
cleanup(){ tmux -L "$S" kill-server 2>/dev/null || true; rm -rf "$TMP"; }
trap cleanup EXIT

echo "copy / clipboard test"
tmux -L "$S" -f "$CONF/tmux.conf" new-session -d -s t -c /tmp
sleep 0.6

# 1. Unicode + multiline buffer roundtrip (exact bytes).
payload=$'line one ✓\n日本語 — ünïcode\nthird line'
tmux -L "$S" set-buffer -- "$payload"
got="$(tmux -L "$S" save-buffer - 2>/dev/null)"
[[ "$got" == "$payload" ]] && ok "unicode/multiline buffer roundtrip" || no "buffer roundtrip mismatch"

# 2. Copy-mode selection writes a tmux buffer.
tmux -L "$S" send-keys -t t 'printf "alpha\nbeta\ngamma\n"' Enter
sleep 0.5
tmux -L "$S" copy-mode -t t
tmux -L "$S" send-keys -t t -X history-top
tmux -L "$S" send-keys -t t -X begin-selection
tmux -L "$S" send-keys -t t -X end-of-line
tmux -L "$S" send-keys -t t -X copy-selection-and-cancel
sel="$(tmux -L "$S" show-buffer 2>/dev/null)"
[[ -n "$sel" ]] && ok "copy-mode selection produced a buffer" || no "copy-mode selection empty"

# 3. Configuration assertions.
[[ "$(tmux -L "$S" show -gv set-clipboard)" == "on" ]] && ok "set-clipboard on" || no "set-clipboard off"
tmux -L "$S" show -gv terminal-overrides | grep -q "Ms=" && ok "OSC52 (Ms) override present" || no "Ms override missing"
[[ "$(tmux -L "$S" show -gv mode-keys)" == "vi" ]] && ok "vi mode-keys" || no "mode-keys not vi"

# 4. Copy-mode-vi bindings exist (v, C-v, y).
for k in v C-v y; do
  tmux -L "$S" list-keys -T copy-mode-vi "$k" 2>/dev/null | grep -q . \
    && ok "copy-mode-vi $k bound" || no "copy-mode-vi $k missing"
done

# 5. System-clipboard path (yank) is bound; provider presence is reported.
tmux -L "$S" list-keys -T prefix y 2>/dev/null | grep -qi "yank\|wl-copy\|xsel\|clipboard" \
  && ok "prefix+y clipboard binding" || no "prefix+y missing"
if command -v wl-copy >/dev/null 2>&1; then ok "wl-copy provider available"; else echo "  - no wl-copy (OSC52/buffers still work)"; fi

# 6. Normal-terminal mouse & non-clearing drag bindings (even if tmux-yank loads).
[[ "$(tmux -L "$S" show -gv @yank_with_mouse 2>/dev/null)" == "off" ]] \
  && ok "@yank_with_mouse off" || no "@yank_with_mouse not off"
tmux -L "$S" list-keys -T copy-mode-vi MouseDragEnd1Pane 2>/dev/null | grep -q "copy-.*-no-clear" \
  && ok "MouseDragEnd1Pane keeps highlight & scroll" || no "MouseDragEnd1Pane clears/cancels copy-mode"
tmux -L "$S" list-keys -T copy-mode-vi MouseDragEnd1StatusDefault 2>/dev/null | grep -q "copy-.*-no-clear" \
  && ok "MouseDragEnd1StatusDefault copies on status release" || no "MouseDragEnd1StatusDefault missing"
for k in MouseDown1Pane M-MouseDown1Pane M-MouseUp1Pane DoubleClick1Pane TripleClick1Pane; do
  tmux -L "$S" list-keys -T copy-mode-vi "$k" 2>/dev/null | grep -q . \
    && ok "copy-mode-vi $k bound" || no "copy-mode-vi $k missing"
done
tmux -L "$S" list-keys -T prefix V 2>/dev/null | grep -q "scrollback-view" \
  && ok "prefix+V scrollback-view bound" || no "prefix+V scrollback-view missing"

echo
echo "result: $PASS passed, $FAIL failed"
(( FAIL == 0 ))