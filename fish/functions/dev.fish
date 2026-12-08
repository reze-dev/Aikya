function dev --description 'Open or resume a tmux project workspace'
    set -l launcher "$__fish_config_dir/../tmux/scripts/sessionizer"
    if test (count $argv) -gt 1
        echo 'Usage: dev [DIRECTORY | --pick | --sessions | --refresh | --guide | --help]' >&2
        return 2
    end
    switch "$argv[1]"
        case ''
            "$launcher" "$PWD"
        case --pick
            "$launcher"
        case --sessions --refresh
            "$launcher" "$argv[1]"
        case --guide
            command less -- "$__fish_config_dir/../tmux/docs/WORKFLOWS.md"
        case --help -h
            printf '%s\n' 'dev [DIRECTORY]   Open or resume a project (default: current directory).' \
                'dev --pick        Find a project by name.' \
                'dev --sessions    Switch to a running session.' \
                'dev --refresh     Refresh the project picker after adding a project.' \
                'dev --guide       Read the workflow guide (q to close).'
        case '-*'
            echo "dev: unknown option $argv[1] (see dev --help)" >&2
            return 2
        case '*'
            "$launcher" "$argv[1]"
    end
end
