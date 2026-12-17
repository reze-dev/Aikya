# AIKYA unified dark/light Rosé Pine theme integration for Fish.
#
# Loaded in conf.d/ before config.fish (protecting BAT_THEME before config.fish
# sets its fallback), and refreshes fish_color_*, FZF_DEFAULT_OPTS, BAT_THEME,
# GLOW_STYLE, and STARSHIP_CONFIG via a zero-subprocess fish_prompt hook.

function __aikya_theme_cache_dir
    if set -q XDG_CACHE_HOME; and test -n "$XDG_CACHE_HOME"
        printf '%s/aikya/theme\n' "$XDG_CACHE_HOME"
    else
        printf '%s/.cache/aikya/theme\n' "$HOME"
    end
end

function __aikya_theme_apply --argument-names cache_dir
    if test -r "$cache_dir/palette.fish"
        source "$cache_dir/palette.fish"
    end
    if test -r "$cache_dir/fzf.fish"
        source "$cache_dir/fzf.fish"
    end
end

# Preload exported env vars before config.fish runs (keeps BAT_THEME intact).
__aikya_theme_apply (__aikya_theme_cache_dir)

if status is-interactive
    function __aikya_theme_sync --on-event fish_prompt
        set -l cache_dir (__aikya_theme_cache_dir)
        set -l pfile "$cache_dir/palette.fish"
        test -r "$pfile"; or return 0

        # Zero-subprocess freshness check: mtime + first header line catches
        # same-second dark/light switches.
        set -l mtime (path mtime -- "$pfile" 2>/dev/null)
        set -l header ''
        read -l header <"$pfile" 2>/dev/null
        set -l sig "$mtime:$header"

        if not set -q _aikya_theme_sig; or test "$_aikya_theme_sig" != "$sig"
            set -g _aikya_theme_sig "$sig"
            __aikya_theme_apply "$cache_dir"
        end
    end
end
