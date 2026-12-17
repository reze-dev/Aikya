function palette --description 'Open the shared workstation command palette'
    set -l helper "$__fish_config_dir/../tmux/scripts/palette"
    if not test -x "$helper"; and set -q TMUX_CONF; and test -x "$TMUX_CONF/scripts/palette"
        set helper "$TMUX_CONF/scripts/palette"
    else if not test -x "$helper"; and test -x "$HOME/.config/tmux/scripts/palette"
        set helper "$HOME/.config/tmux/scripts/palette"
    end
    if not test -x "$helper"
        echo 'palette: helper is not installed or not executable' >&2
        return 127
    end
    # Pass the explicit origin pane when a real tmux client set TMUX_PANE.
    if set -q TMUX; and set -q TMUX_PANE
        set -lx PALETTE_PANE $TMUX_PANE
    end
    command "$helper" $argv
end
