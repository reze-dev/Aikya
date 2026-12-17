#!/usr/bin/env bash
# theme-test · validate generated adapters, determinism, theme-switch,
# zero LazyGit writes, and user-config preservation in an isolated sandbox.
set -uo pipefail
unset TMUX TMUX_PANE TMUX_ORIGIN_PANE TMUX_PLUGIN_MANAGER_PATH

CONF="${TMUX_CONF:-$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)}"
TMP="$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/aikya-theme.XXXXXX")"
PASS=0; FAIL=0
ok(){ echo "  ✓ $*"; PASS=$((PASS+1)); }
no(){ echo "  ✗ $*"; FAIL=$((FAIL+1)); }
cleanup(){ rm -rf "$TMP"; }
trap cleanup EXIT

export HOME="$TMP/home"
export XDG_CONFIG_HOME="$TMP/config"
export XDG_CACHE_HOME="$TMP/cache"
export XDG_STATE_HOME="$TMP/state"
export TMUX_TMPDIR="$TMP/tmx"
mkdir -p "$HOME" "$XDG_CONFIG_HOME/tmux/themes" "$XDG_CACHE_HOME" "$XDG_STATE_HOME" "$TMUX_TMPDIR"
chmod 700 "$TMUX_TMPDIR"
cp -a "$CONF/themes/"* "$XDG_CONFIG_HOME/tmux/themes/"
ln -s "$CONF/scripts" "$XDG_CONFIG_HOME/tmux/scripts"
TEST_CONF="$XDG_CONFIG_HOME/tmux"

# Provide mock pkill in PATH so we never signal any external kitty process.
MOCK_BIN="$TMP/mockbin"
mkdir -p "$MOCK_BIN"
cat >"$MOCK_BIN/pkill" <<'EOF'
#!/bin/sh
exit 0
EOF
chmod +x "$MOCK_BIN/pkill"
export PATH="$MOCK_BIN:$PATH"

CACHE="$XDG_CACHE_HOME/aikya/theme"
CFG="$XDG_CONFIG_HOME"

echo "theme adapter test (isolated)"

bash "$CONF/scripts/theme-gen" dark >/dev/null
for f in palette.env palette.fish fzf.sh fzf.fish starship.toml delta.gitconfig \
         glow-style.json tmux-dark.tmTheme tmux-light.tmTheme btop.theme \
         k9s-skin.yaml superfile-theme.toml television-theme.toml; do
  [[ -s "$CACHE/$f" ]] && ok "generated $f" || no "missing $f"
done

[[ ! -e "$CACHE/lazygit-theme.yml" && ! -e "$CFG/lazygit" ]] \
  && ok "no lazygit artifacts generated" || no "unexpected lazygit artifact created"

# fzf adapter must be sourceable and set FZF_DEFAULT_OPTS.
opts="$(bash -c ". '$CACHE/fzf.sh'; printf '%s' \"\$FZF_DEFAULT_OPTS\"")"
[[ "$opts" == *"--color="* ]] && ok "fzf adapter sets --color" || no "fzf adapter invalid"
[[ "$opts" == *"#c4a7e7"* ]] && ok "fzf adapter uses palette accent" || no "fzf palette missing"

# fish syntax check for generated palette.fish and fzf.fish.
if command -v fish >/dev/null 2>&1; then
  fish -n "$CACHE/palette.fish" "$CACHE/fzf.fish" 2>/dev/null \
    && ok "fish adapters pass fish -n" || no "fish adapter syntax error"
fi

# bat adapter must be recognized when bat is installed.
if command -v bat >/dev/null 2>&1; then
  bat --list-themes 2>/dev/null | grep -qx "tmux-dark" && ok "bat recognizes tmux-dark" || no "bat theme not registered"
  bat --list-themes 2>/dev/null | grep -qx "tmux-light" && ok "bat recognizes tmux-light" || no "bat light theme not registered"
  printf 'x\n' | bat --theme tmux-dark --style plain --color always >/dev/null 2>&1 \
    && ok "bat renders with tmux-dark" || no "bat render failed"
fi

# k9s skin schema, television theme schema, superfile theme schema, glow JSON.
python3 - "$CACHE" <<'PY'
import json, sys, tomllib, yaml
from pathlib import Path

cache = Path(sys.argv[1])
k = yaml.safe_load((cache / "k9s-skin.yaml").read_text())["k9s"]
for sec in ("body", "prompt", "info", "dialog", "frame", "title", "help", "views"):
    assert sec in k, f"missing k9s {sec}"

tv = tomllib.loads((cache / "television-theme.toml").read_text())
for key in ("background", "border_fg", "text_fg", "selection_bg", "match_fg", "channel_mode_bg"):
    assert key in tv and tv[key].startswith("#"), f"missing tv {key}"

spf = tomllib.loads((cache / "superfile-theme.toml").read_text())
for key in ("code_syntax_highlight", "full_screen_fg", "full_screen_bg", "file_panel_border_active"):
    assert key in spf, f"missing spf {key}"

glow = json.loads((cache / "glow-style.json").read_text())
assert glow["document"]["color"].startswith("#")
assert glow["heading"]["color"].startswith("#")

st = tomllib.loads((cache / "starship.toml").read_text())
assert st["palette"] == "rose_pine"
assert "rose_pine" in st["palettes"] and "rose_pine_dawn" in st["palettes"]
PY
[[ $? -eq 0 ]] && ok "adapter schemas valid (k9s/tv/superfile/glow/starship)" || no "adapter schema validation failed"

# theme-switch light updates runtime_theme_state + cache + base46-theme.
TMUX_CONF="$TEST_CONF" bash "$CONF/scripts/theme-switch" light >/dev/null
grep -q "TMUX_THEME_VARIANT=light" "$CACHE/palette.env" && ok "light variant emitted" || no "light variant missing"
grep -q "#faf4ed" "$CACHE/palette.env" && ok "light background present" || no "light bg missing"
grep -q 'palette = "rose_pine_dawn"' "$CACHE/starship.toml" && ok "starship light palette active" || no "starship light missing"
grep -q 'light = true' "$CACHE/delta.gitconfig" && ok "delta light=true active" || no "delta light missing"
grep -q "#faf4ed" "$CFG/kitty/active-theme.conf" && ok "kitty active-theme switched to light" || no "kitty light missing"
grep -q "light.conf" "$TEST_CONF/themes/active.theme" 2>/dev/null \
  && ok "tmux active.theme switched to light" || no "tmux light missing"
grep -q "#faf4ed" "$CFG/television/themes/aikya-active.toml" && ok "tv aikya-active switched to light" || no "tv light missing"
grep -q "#faf4ed" "$CFG/superfile/theme/aikya-active.toml" && ok "superfile aikya-active switched to light" || no "superfile light missing"
grep -q "#faf4ed" "$CFG/btop/themes/aikya-active.theme" && ok "btop aikya-active switched to light" || no "btop light missing"
grep -q "#faf4ed" "$CFG/k9s/skins/aikya-active.yaml" && ok "k9s aikya-active switched to light" || no "k9s light missing"
[[ "$(cat "$XDG_STATE_HOME/nvim/base46-theme" 2>/dev/null)" == "rosepine-dawn" ]] \
  && ok "nvim base46-theme switched to rosepine-dawn" || no "nvim base46-theme light missing"

# Determinism: same input -> identical bytes.
bash "$CONF/scripts/theme-gen" dark >/dev/null
sum1="$(cksum "$CACHE"/* | awk '{print $1":"$2}' | tr '\n' ' ')"
bash "$CONF/scripts/theme-gen" dark >/dev/null
sum2="$(cksum "$CACHE"/* | awk '{print $1":"$2}' | tr '\n' ' ')"
[[ "$sum1" == "$sum2" ]] && ok "deterministic output" || no "non-deterministic output"

# Safety: never clobber unmanaged user config (k9s, btop, lazygit, superfile built-ins).
S="$TMP/safety"
mkdir -p "$S/home" "$S/config/k9s" "$S/config/lazygit" "$S/config/superfile/theme" "$S/config/btop" "$S/config/tmux/themes" "$S/cache" "$S/state"
cp -a "$CONF/themes/"* "$S/config/tmux/themes/"
printf 'k9s:\n  ui:\n    skin: custom-skin\n' >"$S/config/k9s/config.yaml"
printf 'gui:\n  theme:\n    activeBorderColor:\n      - red\n' >"$S/config/lazygit/config.yml"
printf 'theme = "custom-theme"\n' >"$S/config/superfile/config.toml"
printf 'code_syntax_highlight = "0x96f"\n' >"$S/config/superfile/theme/0x96f.toml"
printf 'color_theme = "custom-btop"\n' >"$S/config/btop/btop.conf"

HOME="$S/home" XDG_CONFIG_HOME="$S/config" XDG_CACHE_HOME="$S/cache" XDG_STATE_HOME="$S/state" \
  TMUX_CONF="$S/config/tmux" bash "$CONF/scripts/theme-switch" dark >/dev/null

grep -q "skin: custom-skin" "$S/config/k9s/config.yaml" \
  && ok "user k9s config preserved" || no "k9s user config clobbered"
grep -q "red" "$S/config/lazygit/config.yml" \
  && ok "user lazygit config preserved" || no "lazygit user config clobbered"
grep -q 'theme = "custom-theme"' "$S/config/superfile/config.toml" \
  && ok "user superfile config preserved" || no "superfile user config clobbered"
grep -q '0x96f' "$S/config/superfile/theme/0x96f.toml" \
  && ok "built-in superfile theme preserved" || no "built-in superfile theme clobbered"
grep -q 'custom-btop' "$S/config/btop/btop.conf" \
  && ok "user btop.conf preserved" || no "user btop.conf clobbered"
[[ -s "$S/config/k9s/skins/aikya-active.yaml" ]] \
  && ok "k9s aikya-active skin installed alongside unmanaged config" || no "k9s skin missing"

echo
echo "result: $PASS passed, $FAIL failed"
(( FAIL == 0 ))
