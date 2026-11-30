#!/usr/bin/env bash
# theme-test · validate generated adapters (fzf, bat, btop, k9s, lazygit),
# determinism, variant switching, and user-config safety.
set -uo pipefail
CONF="${TMUX_CONF:-$HOME/.config/tmux}"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/tmux"
CFG="${XDG_CONFIG_HOME:-$HOME/.config}"
TMP="/tmp/opencode/theme-test-$$"
PASS=0; FAIL=0
ok(){ echo "  ✓ $*"; PASS=$((PASS+1)); }
no(){ echo "  ✗ $*"; FAIL=$((FAIL+1)); }
cleanup(){ rm -rf "$TMP"; }
trap cleanup EXIT

echo "theme adapter test"
mkdir -p "$TMP"

bash "$CONF/scripts/theme-gen" dark >/dev/null
for f in palette.env adapters/fzf.sh adapters/fzf.fish "adapters/tmux-dark.tmTheme" \
         adapters/btop.theme adapters/k9s-skin.yaml adapters/lazygit-theme.yml \
         adapters/superfile-theme.toml; do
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

# k9s skin schema + installed skin + config pointer.
python3 - "$CACHE/adapters/k9s-skin.yaml" <<'PY'
import sys, yaml
k = yaml.safe_load(open(sys.argv[1]))["k9s"]
for sec in ("body","prompt","info","dialog","frame","title","help","views"):
    assert sec in k, f"missing {sec}"
for sec in ("body","prompt","dialog","title","help"):
    assert "fgColor" in k[sec] and "bgColor" in k[sec], sec
assert "fgColor" in k["info"] and "sectionColor" in k["info"]
assert "border" in k["frame"] and "status" in k["frame"]
assert "table" in k["views"] and "yaml" in k["views"]
print("schema ok")
PY
[[ $? -eq 0 ]] && ok "k9s skin schema valid" || no "k9s skin schema invalid"
[[ -s "$CFG/k9s/skins/tmux-dark.yaml" ]] && ok "k9s skin installed" || no "k9s skin not installed"
grep -q "skin: tmux-dark" "$CFG/k9s/config.yaml" 2>/dev/null \
  && ok "k9s config selects tmux-dark" || no "k9s config not selecting skin"

# lazygit theme schema + installed config.
python3 - "$CACHE/adapters/lazygit-theme.yml" <<'PY'
import sys, yaml
t = yaml.safe_load(open(sys.argv[1]))["gui"]["theme"]
for key in ("activeBorderColor","inactiveBorderColor","optionsTextColor",
            "selectedLineBgColor","cherryPickedCommitBgColor","unstagedChangesColor",
            "defaultFgColor"):
    assert key in t, f"missing {key}"
assert t["activeBorderColor"][0].startswith("#")
print("schema ok")
PY
[[ $? -eq 0 ]] && ok "lazygit theme schema valid" || no "lazygit theme schema invalid"
grep -q "#c4a7e7" "$CFG/lazygit/config.yml" 2>/dev/null \
  && ok "lazygit config carries palette accent" || no "lazygit config missing accent"

# superfile theme schema + installed theme + managed config.
python3 - "$CACHE/adapters/superfile-theme.toml" <<'PY'
import sys, tomllib
t = tomllib.load(open(sys.argv[1], "rb"))
for key in ("code_syntax_highlight","full_screen_fg","full_screen_bg",
            "file_panel_bg","file_panel_border","file_panel_border_active",
            "sidebar_bg","sidebar_border_active","cursor","error",
            "help_menu_hotkey"):
    assert key in t, f"missing {key}"
assert t["full_screen_bg"].startswith("#")
print("schema ok")
PY
[[ $? -eq 0 ]] && ok "superfile theme schema valid" || no "superfile theme schema invalid"
[[ -s "$CFG/superfile/theme/tmux-dark.toml" ]] && ok "superfile theme installed" || no "superfile theme not installed"
grep -q 'theme = "tmux-dark"' "$CFG/superfile/config.toml" 2>/dev/null \
  && ok "superfile config selects tmux-dark" || no "superfile config not selecting theme"
grep -q '^ignore_missing_fields = true' "$CFG/superfile/config.toml" 2>/dev/null \
  && ok "superfile partial-config guard present" || no "superfile guard missing"

# Light variant switches every adapter.
bash "$CONF/scripts/theme-gen" light >/dev/null
grep -q "TMUX_THEME_VARIANT=light" "$CACHE/palette.env" && ok "light variant emitted" || no "light variant missing"
grep -q "#faf4ed" "$CACHE/palette.env" && ok "light background present" || no "light bg missing"
grep -q "skin: tmux-light" "$CFG/k9s/config.yaml" && ok "k9s switched to tmux-light" || no "k9s light switch failed"
grep -q "#907aa9" "$CFG/lazygit/config.yml" && ok "lazygit switched to light accent" || no "lazygit light switch failed"
grep -q 'theme = "tmux-light"' "$CFG/superfile/config.toml" && ok "superfile switched to tmux-light" || no "superfile light switch failed"
grep -q "#faf4ed" "$CFG/superfile/theme/tmux-light.toml" && ok "superfile light bg present" || no "superfile light bg missing"

# Determinism: same input -> identical bytes.
bash "$CONF/scripts/theme-gen" dark >/dev/null
sum1="$(cksum "$CACHE/adapters/fzf.sh" "$CACHE/adapters/tmux-dark.tmTheme" \
  "$CACHE/adapters/k9s-skin.yaml" "$CACHE/adapters/lazygit-theme.yml" \
  "$CACHE/adapters/superfile-theme.toml" | awk '{print $1":"$2}' | tr '\n' ' ')"
bash "$CONF/scripts/theme-gen" dark >/dev/null
sum2="$(cksum "$CACHE/adapters/fzf.sh" "$CACHE/adapters/tmux-dark.tmTheme" \
  "$CACHE/adapters/k9s-skin.yaml" "$CACHE/adapters/lazygit-theme.yml" \
  "$CACHE/adapters/superfile-theme.toml" | awk '{print $1":"$2}' | tr '\n' ' ')"
[[ "$sum1" == "$sum2" ]] && ok "deterministic output" || no "non-deterministic output"

# Safety: never clobber unmanaged user config; still install additive skins.
S="$TMP/safety"; mkdir -p "$S/config/k9s" "$S/config/lazygit" "$S/config/superfile" "$S/cache"
printf 'k9s:\n  ui:\n    skin: custom-skin\n' >"$S/config/k9s/config.yaml"
printf 'gui:\n  theme:\n    activeBorderColor:\n      - red\n' >"$S/config/lazygit/config.yml"
printf 'theme = "custom-theme"\n' >"$S/config/superfile/config.toml"
XDG_CONFIG_HOME="$S/config" XDG_CACHE_HOME="$S/cache" bash "$CONF/scripts/theme-gen" dark >/dev/null
grep -q "skin: custom-skin" "$S/config/k9s/config.yaml" \
  && ok "user k9s config preserved" || no "k9s user config clobbered"
grep -q "red" "$S/config/lazygit/config.yml" \
  && ok "user lazygit config preserved" || no "lazygit user config clobbered"
grep -q 'theme = "custom-theme"' "$S/config/superfile/config.toml" \
  && ok "user superfile config preserved" || no "superfile user config clobbered"
[[ -s "$S/config/k9s/skins/tmux-dark.yaml" ]] \
  && ok "skin still installed for unmanaged config" || no "skin not installed in safety run"
[[ -s "$S/config/superfile/theme/tmux-dark.toml" ]] \
  && ok "superfile theme still installed for unmanaged config" || no "superfile theme not installed in safety run"

echo
echo "result: $PASS passed, $FAIL failed"
(( FAIL == 0 ))
