# aikya-git.fish · Native Git workflow keybinding & abbreviations (reclaimed from LazyGit)
#
# Modular drop-in under fish/conf.d/ (does not modify fish/config.fish).
# Safe when optional tools (git, delta, difft, tv) are absent.

if status is-interactive
    function aikya_git_workbench --description 'Open native AIKYA Git workbench (delta/difft/tv/nvim)'
        set -l wb ''
        if set -q TMUX_CONF; and test -x "$TMUX_CONF/scripts/git-workbench"
            set wb "$TMUX_CONF/scripts/git-workbench"
        else if test -x "$HOME/.config/tmux/scripts/git-workbench"
            set wb "$HOME/.config/tmux/scripts/git-workbench"
        end

        if test -n "$wb"
            command "$wb" $argv
        else if command -q tv
            if command -q git; and command git rev-parse --is-inside-work-tree >/dev/null 2>&1
                command tv git-status
            else
                command tv git-repos
            end
        else if command -q git
            if command git rev-parse --is-inside-work-tree >/dev/null 2>&1
                command git status -sb
            else
                printf 'aikya-git: not inside a Git repository\n' >&2
            end
        else
            printf 'aikya-git: git is not installed\n' >&2
        end
    end

    # Reclaim Ctrl-g from LazyGit in both default and insert modes.
    for mode in default insert
        bind -M $mode \cg 'aikya_git_workbench; commandline -f repaint'
    end

    # Native Git / difft / delta / tv abbreviations (existing personal abbrs win).
    # Zero auto-commit, push, force-push, or history rewrite abbreviations.
    if command -q git
        set -l git_abbrs \
            'gstat git status -sb' \
            'gwta git worktree add' \
            'gwtr git worktree remove'

        if command -q difft
            set -a git_abbrs \
                'gdft git dft' \
                'gdlog git dlog' \
                'gdshow git dshow' \
                'gdt git difftool'
        end

        if command -q tv
            set -a git_abbrs \
                'tvgs tv git-status' \
                'tvgd tv git-diff' \
                'tvgl tv git-log' \
                'tvgb tv git-branch' \
                'tvgst tv git-stash' \
                'tvgw tv git-worktree' \
                'tvgr tv git-repos'
        end

        for entry in $git_abbrs
            set -l parts (string split --max 1 ' ' -- "$entry")
            if not abbr --query "$parts[1]"
                abbr --add "$parts[1]" "$parts[2]"
            end
        end
    end
end
