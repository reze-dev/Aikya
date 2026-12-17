#!/usr/bin/env bash
# _theme-env.sh · load generated palette for fzf/bat/glow. Sourced by helper
# scripts. Safe no-op if theme-gen has not run yet.
_aikya_cache="${XDG_CACHE_HOME:-$HOME/.cache}/aikya/theme"
_legacy_cache="${XDG_CACHE_HOME:-$HOME/.cache}/tmux"
_theme_cache_active=""
if [[ -f "$_legacy_cache/palette.env" && ( ! -f "$_aikya_cache/palette.env" || "$_legacy_cache/palette.env" -nt "$_aikya_cache/palette.env" ) ]]; then
  # shellcheck source=/dev/null
  . "$_legacy_cache/palette.env"
elif [[ -f "$_aikya_cache/palette.env" ]]; then
  # shellcheck source=/dev/null
  . "$_aikya_cache/palette.env"
  _theme_cache_active="$_aikya_cache"
fi

if [[ -n "${FG:-}" && -n "${BG:-}" ]]; then
  FZF_DEFAULT_OPTS="--color=fg:$FG,bg:$BG,hl:$ACCENT,fg+:$FG,bg+:$SURFACE2,hl+:$ACCENT2,info:$WARNING,prompt:$ACCENT,pointer:$ERROR,marker:$SUCCESS,spinner:$ACCENT2,header:$MUTED,border:$BORDER,label:$ACCENT,query:$FG"
  export FZF_DEFAULT_OPTS
  _variant="${AIKYA_THEME_VARIANT:-${TMUX_THEME_VARIANT:-dark}}"
  _batdir="${XDG_CONFIG_HOME:-$HOME/.config}/bat"
  if [[ -f "$_batdir/themes/tmux-$_variant.tmTheme" ]]; then
    export BAT_THEME="tmux-$_variant"
  fi
  if [[ -n "$_theme_cache_active" && -f "$_theme_cache_active/glow-style.json" ]]; then
    export GLOW_STYLE="$_theme_cache_active/glow-style.json"
  fi
fi
