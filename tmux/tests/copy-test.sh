#!/usr/bin/env bash
# copy-test · copy-mode, buffers, Unicode/multiline, clipboard config.
set -uo pipefail
CONF="${TMUX_CONF:-$HOME/.config/tmux}"
S="cp_$$"
PASS=0; FAIL=0
ok(){ echo "  ✓ $*"; PASS=$((PASS+1)); }
no(){ echo "  ✗ $*"; FAIL=$((FAIL+1)); }
cleanup(){ tmux -L "$S" kill-server 2>/dev/null || true; }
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

echo
echo "result: $PASS passed, $FAIL failed"
(( FAIL == 0 ))