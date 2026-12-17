function dev --description 'Open or resume a tmux project workspace'
    set -l conf "$__fish_config_dir/../tmux"
    if set -q TMUX_CONF; and test -n "$TMUX_CONF"
        set conf "$TMUX_CONF"
    end
    set -l launcher "$conf/scripts/sessionizer"
    if test (count $argv) -gt 1
        echo 'Usage: dev [DIRECTORY | --pick | --list | --sessions | --refresh | --guide | --help]' >&2
        return 2
    end
    set -l arg ''
    if test (count $argv) -eq 1
        set arg "$argv[1]"
    end
    switch "$arg"
        case ''
            "$launcher" "$PWD"
        case --pick
            "$launcher" --pick
        case --list --sessions --refresh
            "$launcher" "$arg"
        case --guide
            command less -- "$conf/docs/WORKFLOWS.md"
        case --help -h
            printf '%s\n' 'dev [DIRECTORY]   Open or resume a project (default: current directory).' \
                'dev --pick        Find a project by name.' \
                'dev --list        List discovered projects and zoxide suggestions.' \
                'dev --sessions    Switch to a running session.' \
                'dev --refresh     Refresh the project picker after adding a project.' \
                'dev --guide       Read the workflow guide (q to close).'
        case '-*'
            echo "dev: unknown option $arg (see dev --help)" >&2
            return 2
        case '*'
            "$launcher" "$arg"
    end
end
