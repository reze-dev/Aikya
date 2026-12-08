function palette --description 'Open the shared workstation command palette'
    set -l helper "$__fish_config_dir/../tmux/scripts/palette"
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
