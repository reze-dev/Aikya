#!/usr/bin/env bash
# _theme-env.sh · load generated palette for fzf/bat. Sourced by helper
# scripts. Safe no-op if theme-gen has not run yet.
_cache="${XDG_CACHE_HOME:-$HOME/.cache}/tmux"
if [[ -f "$_cache/palette.env" ]]; then
  # shellcheck source=/dev/null
  . "$_cache/palette.env"
  FZF_DEFAULT_OPTS="--color=fg:$FG,bg:$BG,hl:$ACCENT,fg+:$FG,bg+:$SURFACE2,hl+:$ACCENT2,info:$WARNING,prompt:$ACCENT,pointer:$ERROR,marker:$SUCCESS,spinner:$ACCENT2,header:$MUTED,border:$BORDER,label:$ACCENT,query:$FG"
  export FZF_DEFAULT_OPTS
  # Only select the bat theme if it was actually installed into bat's dir.
  _batdir="${XDG_CONFIG_HOME:-$HOME/.config}/bat"
  if [[ -f "$_batdir/themes/tmux-$TMUX_THEME_VARIANT.tmTheme" ]]; then
    export BAT_THEME="tmux-$TMUX_THEME_VARIANT"
  fi
fi