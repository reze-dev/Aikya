#!/usr/bin/env bash
# theme-test · validate generated adapters (fzf, bat, btop) + determinism.
set -uo pipefail
CONF="${TMUX_CONF:-$HOME/.config/tmux}"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/tmux"
PASS=0; FAIL=0
ok(){ echo "  ✓ $*"; PASS=$((PASS+1)); }
no(){ echo "  ✗ $*"; FAIL=$((FAIL+1)); }

echo "theme adapter test"

bash "$CONF/scripts/theme-gen" dark >/dev/null
for f in palette.env adapters/fzf.sh adapters/fzf.fish "adapters/tmux-dark.tmTheme" adapters/btop.theme; do
  [[ -s "$CACHE/$f" ]] && ok "generated $f" || no "missing $f"
done

# fzf adapter must be sourceable and set FZF_DEFAULT_OPTS.
opts="$(bash -c ". '$CACHE/adapters/fzf.sh'; printf '%s' \"\$FZF_DEFAULT_OPTS\"")"
[[ "$opts" == *"--color="* ]] && ok "fzf adapter sets --color" || no "fzf adapter invalid"
[[ "$opts" == *"#c4a7e7"* ]] && ok "fzf adapter uses palette accent" || no "fzf palette missing"

# bat adapter must be recognized when bat is installed.
if command -v bat >/dev/null 2>&1; then
  bat --list-themes 2>/dev/null | grep -qx "tmux-dark" && ok "bat recognizes tmux-dark" || no "bat theme not registered"
  printf 'x\n' | bat --theme tmux-dark --style plain --color always >/dev/null 2>&1 \
    && ok "bat renders with tmux-dark" || no "bat render failed"
else
  echo "  - bat not installed; adapter generated but not registered"
fi

# Determinism: same input -> identical bytes.
bash "$CONF/scripts/theme-gen" dark >/dev/null
sum1="$(cksum "$CACHE/adapters/fzf.sh" "$CACHE/adapters/tmux-dark.tmTheme" | awk '{print $1":"$2}')"
bash "$CONF/scripts/theme-gen" dark >/dev/null
sum2="$(cksum "$CACHE/adapters/fzf.sh" "$CACHE/adapters/tmux-dark.tmTheme" | awk '{print $1":"$2}')"
[[ "$sum1" == "$sum2" ]] && ok "deterministic output" || no "non-deterministic output"

# Light variant switches the palette.
bash "$CONF/scripts/theme-gen" light >/dev/null
grep -q "TMUX_THEME_VARIANT=light" "$CACHE/palette.env" && ok "light variant emitted" || no "light variant missing"
grep -q "#faf4ed" "$CACHE/palette.env" && ok "light background present" || no "light bg missing"
bash "$CONF/scripts/theme-gen" dark >/dev/null

echo
echo "result: $PASS passed, $FAIL failed"
(( FAIL == 0 ))