#!/usr/bin/env bash
# nvim-nav-test · end-to-end C-h/j/k/l routing between Neovim splits and
# tmux panes on an isolated socket. Requires nvim + the user's config.
set -uo pipefail
unset TMUX TMUX_PANE TMUX_ORIGIN_PANE TMUX_PLUGIN_MANAGER_PATH
CONF="${TMUX_CONF:-$HOME/.config/tmux}"
S="nv_$$"
TMP="$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/aikya-nav.XXXXXX")"
mkdir -p "$TMP/tmx" && chmod 700 "$TMP/tmx"
export TMUX_TMPDIR="$TMP/tmx"
PASS=0; FAIL=0
ok(){ echo "  ✓ $*"; PASS=$((PASS+1)); }
no(){ echo "  ✗ $*"; FAIL=$((FAIL+1)); }
cleanup(){ tmux -L "$S" kill-server 2>/dev/null || true; rm -rf "$TMP"; }
trap cleanup EXIT

command -v nvim >/dev/null 2>&1 || { echo "nvim not installed; skipping"; exit 0; }
echo "neovim split-navigation test (isolated socket)"

# --- tmux side: navigator bindings present in root table ---------------
tmux -L "$S" -f "$CONF/tmux.conf" new-session -d -s nav -c /tmp
# Plugins load in background (~120ms); wait for the navigator to bind.
for _ in $(seq 30); do
  tmux -L "$S" list-keys -T root C-h 2>/dev/null | grep -q "select-pane" && break
  sleep 0.1
done
for k in C-h C-j C-k C-l; do
  tmux -L "$S" list-keys -T root "$k" 2>/dev/null | grep -q "select-pane" \
    && ok "tmux root $k routes to select-pane" || no "tmux root $k missing"
done

# --- two panes: left = shell, right = target --------------------------
tmux -L "$S" split-window -h -t nav -c /tmp
sleep 0.3
LEFT="$(tmux -L "$S" list-panes -t nav -F '#{pane_id}' | head -1)"
RIGHT="$(tmux -L "$S" list-panes -t nav -F '#{pane_id}' | tail -1)"
LT="$(tmux -L "$S" display -p -t "$LEFT" '#{pane_tty}')"
PAT='(\S+/)?g?\.?(view|l?n?vim?x?|fzf|ssh)(diff)?(-wrapped)?'

# --- predicate: nvim matches, fish does not ---------------------------
tmux -L "$S" select-pane -t "$RIGHT"
tmux -L "$S" send-keys -t "$RIGHT" 'nvim' Enter
sleep 2.5
RT="$(tmux -L "$S" display -p -t "$RIGHT" '#{pane_tty}')"
ps -o state= -o comm= -t "$RT" 2>/dev/null | grep -iqE "^[^TXZ ]+ +$PAT$" \
  && ok "is_vim predicate matches nvim pane" || no "is_vim did not match nvim"
ps -o state= -o comm= -t "$LT" 2>/dev/null | grep -iqE "^[^TXZ ]+ +$PAT$" \
  && no "is_vim wrongly matched shell pane" || ok "is_vim does not match shell pane"
tmux -L "$S" send-keys -t "$RIGHT" Escape ':qa!' Enter
sleep 0.5

# --- nvim keymaps exist ----------------------------------------------
nvim --headless -c "lua local m={}; for _,k in ipairs(vim.api.nvim_get_keymap('n')) do local l=k.lhs:lower(); if l=='<c-h>' or l=='<c-j>' or l=='<c-k>' or l=='<c-l>' then m[#m+1]=l end end; vim.fn.writefile(m,'$TMP/kmaps')" -c 'qa!' 2>/dev/null
maps="$(tr '\n' ' ' <"$TMP/kmaps" 2>/dev/null)"
for k in '<c-h>' '<c-j>' '<c-k>' '<c-l>'; do
  [[ "$maps" == *"$k"* ]] && ok "nvim keymap $k present" || no "nvim keymap $k missing"
done

# --- edge case: nvim with one window forwards to tmux -----------------
tmux -L "$S" select-pane -t "$RIGHT"
tmux -L "$S" send-keys -t "$RIGHT" "nvim --headless -c 'lua vim.cmd(\"TmuxNavigateLeft\")' -c 'qa!'" Enter
sleep 3
after="$(tmux -L "$S" display -p '#{pane_id}')"
[[ "$after" == "$LEFT" ]] && ok "nvim edge → tmux moved pane ($RIGHT → $LEFT)" \
  || no "nvim edge did not move pane (active=$after)"

# --- internal case: nvim split moves inside, tmux stays ---------------
tmux -L "$S" select-pane -t "$RIGHT"
rm -f "$TMP/navout"
tmux -L "$S" send-keys -t "$RIGHT" "nvim --headless -c 'vsplit' -c 'wincmd l' -c 'lua local b=vim.fn.winnr(); vim.cmd(\"TmuxNavigateLeft\"); local a=vim.fn.winnr(); vim.fn.writefile({b..\",\"..a}, \"$TMP/navout\")' -c 'qa!'" Enter
sleep 3
stay="$(tmux -L "$S" display -p '#{pane_id}')"
winnrs="$(cat "$TMP/navout" 2>/dev/null || echo missing)"
[[ "$stay" == "$RIGHT" ]] && ok "nvim internal split did not move tmux pane" \
  || no "tmux pane moved on internal split ($stay)"
[[ "$winnrs" == "2,1" ]] && ok "nvim moved between splits (winnr 2→1)" \
  || no "nvim split move wrong ($winnrs)"

echo
echo "result: $PASS passed, $FAIL failed"
(( FAIL == 0 ))