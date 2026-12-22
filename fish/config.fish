# ╭──────────────────────────────────────────────────────────────╮
# │  λ  F I S H  /  Developer & Infrastructure Workspace         │
# ╰──────────────────────────────────────────────────────────────╯
# Fish 4.x • Fedora • Starship • Superfile • Rosé Pine

# ━━ 01 / Environment & PATH ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
set -q XDG_CONFIG_HOME; or set -gx XDG_CONFIG_HOME "$HOME/.config"
set -q XDG_CACHE_HOME; or set -gx XDG_CACHE_HOME "$HOME/.cache"
set -q XDG_DATA_HOME; or set -gx XDG_DATA_HOME "$HOME/.local/share"
set -q XDG_STATE_HOME; or set -gx XDG_STATE_HOME "$HOME/.local/state"
set -q EDITOR; or set -gx EDITOR nvim
set -q VISUAL; or set -gx VISUAL "$EDITOR"
set -q SUDO_EDITOR; or set -gx SUDO_EDITOR "$EDITOR"
set -q CARGO_INSTALL_ROOT; or set -gx CARGO_INSTALL_ROOT "$HOME/.local"

if test -r "$HOME/.cargo/env.fish"
    source "$HOME/.cargo/env.fish"
end
fish_add_path --path "$HOME/.local/bin" "$HOME/.local/share/bin" \
    "$HOME/.cargo/bin" "$HOME/.local/share/coursier/bin" \
    "$HOME/.config/emacs/bin" "$XDG_DATA_HOME/mise/shims" \
    "$CARGO_INSTALL_ROOT/bin"

# Respect Go's installation destination; do not export GOPATH or GOBIN.
if command -q go
    set -l go_bin (go env GOBIN 2>/dev/null)
    if test -z "$go_bin"
        set -l go_paths (string split ':' -- (go env GOPATH 2>/dev/null))
        if set -q go_paths[1]; and test -n "$go_paths[1]"
            set go_bin "$go_paths[1]/bin"
        end
    end
    if test -n "$go_bin"
        fish_add_path --path "$go_bin"
    end
else
    fish_add_path --path "$HOME/go/bin"
end
if test -r "$XDG_CONFIG_HOME/ripgrep/config"
    set -q RIPGREP_CONFIG_PATH; or set -gx RIPGREP_CONFIG_PATH "$XDG_CONFIG_HOME/ripgrep/config"
end

if status is-interactive
    # ━━ 02 / Interactive environment ━━━━━━━━━━━━━━━━━━━━━━━━━
    set -g fish_greeting
    set -gx COLORTERM truecolor
    set -gx DIRENV_LOG_FORMAT ''
    set -q PAGER; or set -gx PAGER less
    set -q LESS; or set -gx LESS '-R -F -X -i'
    if command -q bat
        set -q BAT_THEME; or set -gx BAT_THEME base16
        if command -q col
            set -q MANPAGER; or set -gx MANPAGER "sh -c 'col -bx | bat --language=man --style=plain --paging=always'"
            set -gx MANROFFOPT -c
        end
    end

    # ━━ 03 / Rosé Pine syntax & completion ━━━━━━━━━━━━━━━━━━━━
    set -g fish_color_normal e0def4
    set -g fish_color_command 9ccfd8 --bold
    set -g fish_color_keyword c4a7e7
    set -g fish_color_quote f6c177
    set -g fish_color_redirection c4a7e7
    set -g fish_color_end 908caa
    set -g fish_color_error eb6f92 --bold
    set -g fish_color_param e0def4
    set -g fish_color_option c4a7e7
    set -g fish_color_comment 6e6a86 --italics
    set -g fish_color_operator ebbcba
    set -g fish_color_escape ebbcba
    set -g fish_color_autosuggestion 6e6a86
    set -g fish_color_cancel eb6f92
    set -g fish_color_valid_path --underline
    set -g fish_color_cwd c4a7e7
    set -g fish_color_cwd_root eb6f92
    set -g fish_color_user 9ccfd8
    set -g fish_color_host 908caa
    set -g fish_color_host_remote f6c177
    set -g fish_color_status eb6f92
    set -g fish_color_selection e0def4 --background=403d52
    set -g fish_color_search_match f6c177 --background=403d52
    set -g fish_pager_color_progress 908caa
    set -g fish_pager_color_prefix 9ccfd8 --bold
    set -g fish_pager_color_completion e0def4
    set -g fish_pager_color_description 908caa
    set -g fish_pager_color_selected_background --background=26233a
    set -g fish_pager_color_selected_prefix c4a7e7 --bold
    set -g fish_pager_color_selected_completion e0def4
    set -g fish_pager_color_selected_description 9ccfd8

    # ━━ 04 / Starship ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
    # Existing starship.toml controls λ and the right-side directory.
    if command -q starship
        starship init fish | source
        function starship_transient_prompt_func
            starship module character
        end
        function starship_transient_rprompt_func
            printf ''
        end
        if functions -q enable_transience
            enable_transience
        end
    end

    # ━━ 05 / Navigation & runtime integrations ━━━━━━━━━━━━━━━
    if command -q zoxide
        zoxide init fish --cmd cd | source
    end
    if command -q mise
        mise activate fish | source
    end
    if command -q direnv
        direnv hook fish | source
    end

    # ━━ 06 / Fuzzy search & Television ━━━━━━━━━━━━━━━━━━━━━━━━
    if command -q fzf
        set -gx FZF_DEFAULT_OPTS (string join ' ' -- \
            '--height=65%' '--layout=reverse' '--border=rounded' \
            '--padding=1' '--margin=1' '--info=inline' '--cycle' \
            "--prompt='λ '" "--pointer='◆'" "--marker='✓'" \
            '--color=fg:#e0def4,bg:#191724,hl:#ebbcba' \
            '--color=fg+:#e0def4,bg+:#26233a,hl+:#ebbcba' \
            '--color=info:#908caa,prompt:#9ccfd8,pointer:#c4a7e7' \
            '--color=marker:#9ccfd8,spinner:#f6c177,header:#908caa' \
            '--color=border:#403d52,gutter:#191724')
        if command -q fd
            set -gx FZF_DEFAULT_COMMAND 'fd --type f --hidden --strip-cwd-prefix --exclude .git'
            set -gx FZF_ALT_C_COMMAND 'fd --type d --hidden --exclude .git'
            if not command -q tv
                set -gx FZF_CTRL_T_COMMAND "$FZF_DEFAULT_COMMAND"
            end
        end
        if command -q eza
            set -gx FZF_ALT_C_OPTS "--preview 'eza --tree --level=2 --color=always --icons=always -- {}' --preview-window=right,55%,border-rounded"
        end
        # Television owns Ctrl-R/Ctrl-T; fzf keeps Alt-C.
        if command -q tv
            set -lx FZF_CTRL_R_COMMAND ''
            set -lx FZF_CTRL_T_COMMAND ''
            fzf --fish | source
        else
            if command -q bat
                set -gx FZF_CTRL_T_OPTS "--preview 'bat --color=always --style=numbers --line-range=:300 -- {}' --preview-window=right,55%,border-rounded"
            end
            fzf --fish | source
        end
    end
    if command -q aikya
        aikya completion fish 2>/dev/null | source
    end

    if command -q tv
        tv init fish | source
        alias tvf 'tv files'
        alias tvd 'tv dirs'
        alias tvp 'tv projects'
        alias tvz 'tv zoxide'
        function tvc --description 'Search code via tv and open at line/column in Managed Neovim'
            set -l sel (command tv code $argv)
            test -n "$sel"; or return 0
            set -l first $sel[1]
            set -l conf "$HOME/.config/tmux"
            if set -q TMUX_CONF; and test -n "$TMUX_CONF"
                set conf "$TMUX_CONF"
            end
            if string match -qr '^[0-9]+$' -- "$first"; and not test -e "$first"; and test -x "$conf/scripts/aikya-tv"
                set -l parts (command "$conf/scripts/aikya-tv" code-resolve "$first" | string split0)
                if set -q parts[1]; and test -n "$parts[1]"
                    _aikya_route_editor --line "$parts[2]" --column "$parts[3]" -- "$parts[1]"
                    return $status
                end
            end
            if string match -rq '^(.+):([0-9]+):([0-9]+)$' -- "$first"
                set -l m (string match -r '^(.+):([0-9]+):([0-9]+)$' -- "$first")
                if test -f "$m[2]"
                    _aikya_route_editor --line "$m[3]" --column "$m[4]" -- "$m[2]"
                    return $status
                end
            end
            _aikya_route_editor -- $sel
        end
    end

    # ━━ 07 / Superfile ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
    # cd_on_quit is enabled in the managed config; Superfile writes a tiny
    # shell snippet to its lastdir file. Never source it: spf-cd validates the
    # exact `cd '<absolute path>'` shape and returns the directory as data.
    #
    # Limitation: Superfile exposes one global lastdir file, so two concurrent
    # instances share it. We only act when that file changed during this launch
    # (mtime scoping), which avoids acting on stale data from an earlier run.
    set -l __aikya_spf_bin (command -v spf 2>/dev/null; or command -v superfile 2>/dev/null)
    if test -n "$__aikya_spf_bin"
        function spf --description 'Superfile with safe directory synchronization'
            set -l spf_bin (command -v spf 2>/dev/null; or command -v superfile 2>/dev/null)
            if test -z "$spf_bin"
                echo "spf: superfile is not installed" >&2
                return 127
            end
            set -l lastdir_file (command "$spf_bin" path-list --lastdir-file 2>/dev/null)
            set -l before ''
            if test -n "$lastdir_file"; and test -f "$lastdir_file"
                set before (command stat -c %Y -- "$lastdir_file" 2>/dev/null)
            end
            command "$spf_bin" $argv
            set -l result $status
            if test -n "$lastdir_file"; and test -f "$lastdir_file"
                set -l after (command stat -c %Y -- "$lastdir_file" 2>/dev/null)
                if test -n "$after"; and test "$after" != "$before"
                    set -l spf_cd "$__fish_config_dir/../tmux/scripts/spf-cd"
                    if not test -x "$spf_cd"; and set -q TMUX_CONF; and test -x "$TMUX_CONF/scripts/spf-cd"
                        set spf_cd "$TMUX_CONF/scripts/spf-cd"
                    else if not test -x "$spf_cd"; and test -x "$HOME/.config/tmux/scripts/spf-cd"
                        set spf_cd "$HOME/.config/tmux/scripts/spf-cd"
                    end
                    if test -x "$spf_cd"
                        set -l newdir (command "$spf_cd" "$lastdir_file" 2>/dev/null | string collect)
                        if test -n "$newdir"; and test -d "$newdir"
                            cd -- "$newdir"
                        end
                    end
                end
            end
            return $result
        end
        alias fm spf
        alias files 'spf .'
    end

    # ━━ 08 / Modern Unix tools ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
    # Incompatible GNU commands remain available under their original names.
    if command -q eza
        alias ls 'eza --icons=auto --group-directories-first'
        alias l 'eza --icons=auto --group-directories-first'
        alias ll 'eza --long --header --git --icons=auto --group-directories-first'
        alias la 'eza --all --long --header --git --icons=auto --group-directories-first'
        alias lsa 'eza --all --icons=auto --group-directories-first'
        alias lt 'eza --tree --level=2 --icons=auto --group-directories-first'
        alias lta 'eza --tree --all --level=3 --icons=auto --ignore-glob=.git'
        alias lg 'eza --long --git --git-repos --icons=auto'
        alias lo 'eza --long --octal-permissions --icons=auto'
        alias lsize 'eza --long --sort=size --reverse --icons=auto'
        alias ltime 'eza --long --sort=modified --reverse --icons=auto'
        alias tree 'eza --tree --icons=auto --group-directories-first'
        alias rawls 'command ls'
    else
        alias l ls
        alias ll 'ls -lh'
        alias la 'ls -lah'
        alias lsa 'ls -a'
    end
    if command -q bat
        alias cat 'bat --paging=never --style=plain'
        alias ccat 'bat --paging=never --style=numbers,changes,header'
        alias view 'bat --paging=always'
        alias rawcat 'command cat'
    end
    if command -q rg
        alias rgrep 'rg --smart-case'
        alias rgi 'rg --ignore-case'
        alias rgf 'rg --files'
        alias rgh 'rg --hidden --glob=!.git'
        alias rgall 'rg --hidden --no-ignore --glob=!.git'
        alias rgc 'rg --count'
    end
    if command -q fd
        alias ff 'fd --type f'
        alias fdir 'fd --type d'
        alias fh 'fd --hidden --exclude .git'
        alias fa 'fd --hidden --no-ignore --exclude .git'
        alias fx 'fd --type x'
        alias fl 'fd --type l'
    end
    if command -q dust
        alias usage 'dust --depth 2'
        alias usageall 'dust --depth 4'
        alias usagefull dust
    end
    if command -q duf
        alias disks duf
        alias disk 'duf --only local'
        alias mounts 'duf --all'
    end
    if command -q btop
        alias top btop
    else if command -q btm
        alias top btm
    end
    if command -q btm
        alias monitor btm
    end
    if command -q procs
        alias psx procs
        alias pst 'procs --tree'
        alias pwatch 'procs --watch'
    end
    if command -q sd
        alias replace sd
    end
    if command -q choose
        alias columns choose
    end
    if command -q yq
        alias yaml yq
    end
    if command -q mlr
        alias csv 'mlr --csv'
        alias tsv 'mlr --tsv'
    end
    if command -q difft
        alias diffx difft
    end
    if command -q delta
        alias pretty-diff 'delta --side-by-side --line-numbers'
    end
    if command -q tldr
        alias helpme tldr
        alias tldr-update 'tldr --update'
    end
    if command -q glow
        alias md glow
        alias mdp 'glow --pager'
    end
    if command -q ouch
        alias extract 'ouch decompress'
        alias compress 'ouch compress'
        alias archive-list 'ouch list'
    end
    if command -q rsync
        alias syncfiles 'rsync -avh --info=progress2'
        alias syncdry 'rsync -avhn --info=progress2'
    end
    if command -q hyperfine
        alias bench 'hyperfine --warmup 3'
    end
    if command -q tokei
        alias loc tokei
    end
    if command -q just
        alias j just
        alias jl 'just --list'
    end
    if command -q watchexec
        alias wx 'watchexec --restart'
    end
    if command -q fastfetch
        alias sysinfo fastfetch
    end

    # ━━ 09 / Network diagnostics ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
    if command -q xh
        alias http xh
        alias https 'xh --https'
        alias headers 'xh --headers'
        alias httpverbose 'xh --verbose'
    end
    if command -q doggo
        alias dns doggo
    else if command -q dog
        alias dns dog
    end
    if command -q gping
        alias pingx gping
    end
    if command -q trip
        alias trace trip
    end
    if command -q bandwhich
        alias netusage 'sudo bandwhich'
    end
    if command -q ss
        alias ports 'ss -tulpen'
        alias listeners 'ss -tuln'
        alias connections 'ss -tunap'
        alias sockets 'ss -s'
    end
    if command -q ip
        alias interfaces 'ip -brief address'
        alias links 'ip -brief link'
        alias routes 'ip route'
        alias neighbours 'ip neighbour'
    end

    # ━━ 10 / Terminal interfaces ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
    if command -q lazydocker
        alias dockerui lazydocker
        alias ldocker lazydocker
    end
    if command -q lazyjournal
        alias logsui lazyjournal
    end
    if command -q k9s
        alias kubeui k9s
    end
    if command -q posting
        alias apiui posting
    end
    if command -q harlequin
        alias sqlui harlequin
    end
    if command -q atac
        alias restui atac
    end
    if command -q tmux
        alias tmux 'tmux -u'
        alias tm tmux
        alias tml 'tmux list-sessions'
        alias tma 'tmux attach -t'
        alias tmn 'tmux new-session -s'
    end

    # ━━ 11 / Fedora & system administration ━━━━━━━━━━━━━━━━━━
    if command -q dnf
        alias up 'sudo dnf upgrade --refresh'
        alias pkgsearch 'dnf search'
        alias pkginfo 'dnf info'
        alias pkginstall 'sudo dnf install'
        alias pkgremove 'sudo dnf remove'
        alias pkglist 'dnf list --installed'
        alias pkghistory 'dnf history'
        alias pkgrepos 'dnf repolist'
    end
    if command -q flatpak
        alias fp flatpak
        alias fpl 'flatpak list'
        alias fps 'flatpak search'
        alias fpi 'flatpak install'
        alias fpu 'flatpak update'
        alias fpr 'flatpak run'
        alias fpinfo 'flatpak info'
        alias fpremotes 'flatpak remotes'
    end
    if command -q systemctl
        alias sc systemctl
        alias scu 'systemctl --user'
        alias failed 'systemctl --failed'
        alias services 'systemctl list-units --type=service'
        alias timers 'systemctl list-timers --all'
        alias user-services 'systemctl --user list-units --type=service'
    end
    if command -q journalctl
        alias jc journalctl
        alias jcf 'journalctl --follow'
        alias jcb 'journalctl --boot'
        alias jce 'journalctl --boot --priority=err'
        alias jcw 'journalctl --boot --priority=warning'
        alias jcu 'journalctl --user'
        alias jcs 'journalctl --unit'
        alias jck 'journalctl --dmesg'
    end
    if command -q lsblk
        alias blockdevs 'lsblk -o NAME,SIZE,TYPE,FSTYPE,FSAVAIL,FSUSE%,MOUNTPOINTS'
        alias blockuuid 'lsblk -f'
    end
    if command -q lscpu
        alias cpuinfo lscpu
    end
    if command -q free
        alias meminfo 'free -h'
    end
    if command -q nvidia-smi
        alias gpuinfo nvidia-smi
        alias gpuwatch 'watch -n 1 nvidia-smi'
    end
    if command -q wl-copy
        alias copy wl-copy
    end
    if command -q wl-paste
        alias paste wl-paste
    end
    if command -q xdg-open
        alias open xdg-open
    end
    if command -q trash-put
        alias trash trash-put
    end

    if command -q jaq
        alias json jaq
        alias jsonfmt 'jaq .'
    else if command -q jq
        alias json jq
        alias jsonfmt 'jq .'
    end

    # ━━ 12 / Quality of life ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
    alias .. 'cd ..'
    alias ... 'cd ../..'
    alias .... 'cd ../../..'
    alias ..... 'cd ../../../..'
    alias cls clear
    alias path 'printf "%s\n" $PATH'
    alias reload 'exec fish'
    alias mkdirp 'mkdir -p'
    alias fishconfig '$EDITOR "$__fish_config_dir/config.fish"'
    alias starconfig '$EDITOR "$XDG_CONFIG_HOME/starship.toml"'
    alias nvimconfig '$EDITOR "$XDG_CONFIG_HOME/nvim"'
    alias gitconfig '$EDITOR "$HOME/.gitconfig"'
    if command -q hyperfine
        alias benchshell "hyperfine --warmup 5 --runs 30 'fish -ic exit'"
    end

    # ━━ 13 / Functions ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
    function mkcd --description 'Create and enter a directory'
        if test (count $argv) -ne 1
            printf 'Usage: mkcd DIRECTORY\n' >&2
            return 2
        end
        command mkdir -p -- "$argv[1]"; and cd -- "$argv[1]"
    end

    function take --description 'Create and enter a temporary workspace'
        set -l directory (command mktemp -d); or return $status
        cd -- "$directory"
    end

    function bak --description 'Create a non-destructive file backup'
        if not set -q argv[1]
            printf 'Usage: bak FILE...\n' >&2
            return 2
        end
        for file in $argv
            if not test -e "$file"; and not test -L "$file"
                printf 'bak: not found: %s\n' "$file" >&2
                return 1
            end
            set -l destination "$file.bak"
            if test -e "$destination"; or test -L "$destination"
                set destination "$file."(date +%Y%m%d-%H%M%S)".bak"
            end
            if test -e "$destination"; or test -L "$destination"
                printf 'bak: destination exists: %s\n' "$destination" >&2
                return 1
            end
            command cp -a -- "$file" "$destination"; or return $status
            set_color 9ccfd8
            printf '✓ '
            set_color normal
            printf '%s → %s\n' "$file" "$destination"
        end
    end

    function fish-profile --description 'Profile Fish startup'
        set -l profile (command mktemp -t fish-profile.XXXXXX); or return $status
        command fish --profile-startup="$profile" -ic exit
        printf 'Startup profile: %s\n\n' "$profile"
        command head -n 1 "$profile"
        command tail -n +2 "$profile" | command sort -nr -k2 | command head -n 30
    end

    if command -q git
        function groot --description 'Enter Git repository root'
            set -l root (command git rev-parse --show-toplevel); or return $status
            cd -- "$root"
        end
    end

    function _aikya_route_editor --description 'Route files verbatim to Managed Neovim or local nvim'
        set -l line ''
        set -l col ''
        set -l files
        set -l i 1
        set -l argc (count $argv)
        while test $i -le $argc
            switch $argv[$i]
                case --line
                    set i (math $i + 1)
                    if test $i -le $argc
                        set line "$argv[$i]"
                    end
                case --column
                    set i (math $i + 1)
                    if test $i -le $argc
                        set col "$argv[$i]"
                    end
                case --
                    if test $i -lt $argc
                        for j in (seq (math $i + 1) $argc)
                            set -a files $argv[$j]
                        end
                    end
                    break
                case '*'
                    set -a files $argv[$i]
            end
            set i (math $i + 1)
        end
        test (count $files) -gt 0; or return 0

        if command -q aikya
            set -l a_args editor open --focus
            if set -q TMUX_PANE; and string match -qr '^%[0-9]+$' -- "$TMUX_PANE"
                set -a a_args --pane "$TMUX_PANE"
            end
            if string match -qr '^[1-9][0-9]*$' -- "$line"
                set -a a_args --line "$line"
            end
            if string match -qr '^[1-9][0-9]*$' -- "$col"
                set -a a_args --column "$col"
            end
            set -l err_f (command mktemp 2>/dev/null)
            if test -n "$err_f"
                command aikya $a_args -- $files >/dev/null 2>"$err_f"
            else
                command aikya $a_args -- $files >/dev/null 2>/dev/null
            end
            set -l rc $status
            if test $rc -eq 0
                test -n "$err_f"; and command rm -f -- "$err_f"
                return 0
            else if test $rc -ne 3
                test -n "$err_f" -a -s "$err_f"; and command cat -- "$err_f" >&2
                test -n "$err_f"; and command rm -f -- "$err_f"
                return $rc
            end
            test -n "$err_f"; and command rm -f -- "$err_f"
        end

        set -l conf "$HOME/.config/tmux"
        if set -q TMUX_CONF; and test -n "$TMUX_CONF"
            set conf "$TMUX_CONF"
        end
        set -l helper "$conf/scripts/editor"
        if test -x "$helper"
            set -l e_args --focus
            if set -q TMUX_PANE; and string match -qr '^%[0-9]+$' -- "$TMUX_PANE"
                set -a e_args --pane "$TMUX_PANE"
            end
            if string match -qr '^[1-9][0-9]*$' -- "$line"
                set -a e_args --line "$line"
            end
            if string match -qr '^[1-9][0-9]*$' -- "$col"
                set -a e_args --column "$col"
            end
            command "$helper" $e_args -- $files
            return $status
        end

        if command -q nvim
            if test (count $files) -eq 1; and string match -qr '^[1-9][0-9]*$' -- "$line"
                set -l c 1
                if string match -qr '^[1-9][0-9]*$' -- "$col"
                    set c "$col"
                end
                command nvim "+call cursor($line,$c)" -- $files[1]
            else
                command nvim -- $files
            end
        else
            printf 'editor: neither aikya, editor helper, nor nvim is available\n' >&2
            return 1
        end
    end

    if command -q fd; and command -q fzf
        function fcd --description 'Fuzzy-select a directory'
            set -lx SHELL /bin/sh
            set -l dir (command fd --type d --hidden --exclude .git --print0 | command fzf --read0 --print0 | string split0)
            if set -q dir[1]
                cd -- "$dir[1]"
            end
        end
        if command -q nvim; or command -q aikya
            function fe --description 'Fuzzy-select files for Managed Neovim (or local nvim)'
                set -lx SHELL /bin/sh
                set -l opts --multi --read0 --print0
                if command -q bat
                    set -a opts --preview 'bat --color=always --style=numbers --line-range=:300 -- {}' --preview-window 'right,60%,border-rounded'
                end
                set -l files (command fd --type f --hidden --exclude .git --print0 | command fzf $opts | string split0)
                if set -q files[1]
                    _aikya_route_editor -- $files
                end
            end
        end
    end

    if command -q rg; and command -q fzf; and begin; command -q nvim; or command -q aikya; end
        function frg --description 'Live source search; open result at line/col in Managed Neovim'
            set -lx SHELL /bin/sh
            set -l query (string join ' ' -- $argv)
            set -l sep (printf '\t')
            set -l selection (command fzf --disabled --delimiter "$sep" --nth=1,2,4.. --query="$query" \
                --bind 'start:reload:rg --field-match-separator="\t" --line-number --column --no-heading --color=always --smart-case -- {q} || true' \
                --bind 'change:reload:rg --field-match-separator="\t" --line-number --column --no-heading --color=always --smart-case -- {q} || true' --ansi)
            if test -z "$selection"
                return 0
            end
            set -l fields (string split --max 3 "$sep" -- "$selection")
            if set -q fields[3]; and string match -qr '^[0-9]+$' -- "$fields[2]"; and string match -qr '^[0-9]+$' -- "$fields[3]"
                _aikya_route_editor --line "$fields[2]" --column "$fields[3]" -- "$fields[1]"
            end
        end
    end

    if command -q openssl
        function certinfo --description 'Inspect a local X.509 certificate'
            if test (count $argv) -ne 1
                printf 'Usage: certinfo CERTIFICATE\n' >&2
                return 2
            end
            command openssl x509 -in "$argv[1]" -noout -subject -issuer -dates -fingerprint -sha256 -ext subjectAltName
        end
        function tlsinfo --description 'Inspect a remote TLS certificate (not a trust check)'
            if test (count $argv) -lt 1; or test (count $argv) -gt 2
                printf 'Usage: tlsinfo HOST [PORT]\n' >&2
                return 2
            end
            set -l host "$argv[1]"
            set -l port 443
            if set -q argv[2]
                set port "$argv[2]"
            end
            set -l endpoint "$host:$port"
            if string match -q '*:*' -- "$host"
                set endpoint "[$host]:$port"
            end
            command openssl s_client -connect "$endpoint" -servername "$host" </dev/null 2>/dev/null | command openssl x509 -noout -subject -issuer -dates -fingerprint -sha256 -ext subjectAltName
        end
    end

    if command -q uv
        function venv --description 'Activate local Python virtual environment'
            if test -r .venv/bin/activate.fish
                source .venv/bin/activate.fish
            else
                printf 'No .venv found. Create one with uv venv.\n' >&2
                return 1
            end
        end
    end

    # ━━ 14 / Developer abbreviations ━━━━━━━━━━━━━━━━━━━━━━━━━
    # Existing personal abbreviations win; real commands stay in history.
    set -l abbreviations
    if command -q nvim
        set -a abbreviations \
            'v nvim' \
            'vim nvim' \
            'vi nvim' \
            'vv nvim .'
    end
    if command -q git
        set -a abbreviations \
            'g git' \
            'gs git status -sb' \
            'ga git add' \
            'gaa git add --all' \
            'gc git commit -m' \
            'gca git commit --amend' \
            'gp git push' \
            'gpl git pull --ff-only' \
            'gpr git pull --rebase' \
            'gf git fetch --all --prune' \
            'gd git diff' \
            'gds git diff --staged' \
            'gl git log --oneline --graph --decorate' \
            'gll git log --oneline --graph --decorate --all' \
            'gb git branch' \
            'gba git branch --all' \
            'gsw git switch' \
            'gsc git switch -c' \
            'gst git stash' \
            'gsl git stash list' \
            'gsp git stash pop' \
            'gsh git show' \
            'grv git remote -v' \
            'gcl git clone' \
            'gbl git blame' \
            'grb git rebase' \
            'grs git restore' \
            'gwt git worktree' \
            'gwl git worktree list'
    end
    if command -q cargo
        set -a abbreviations \
            'cr cargo run' \
            'crr cargo run --release' \
            'cb cargo build' \
            'cbr cargo build --release' \
            'cck cargo check' \
            'ct cargo test' \
            'cta cargo test --all-targets' \
            'ctw cargo test --workspace' \
            'cf cargo fmt --all' \
            'cfc cargo fmt --all --check' \
            'clp cargo clippy --all-targets --all-features' \
            'cu cargo update' \
            'ca cargo add' \
            'crm cargo remove' \
            'ci cargo install' \
            'cdoc cargo doc --open' \
            'ctree cargo tree' \
            'cbench cargo bench' \
            'cmeta cargo metadata --format-version=1'
    end
    if command -q cargo-nextest
        set -a abbreviations \
            'cnt cargo nextest run' \
            'cnta cargo nextest run --all-features'
    end
    if command -q cargo-watch
        set -a abbreviations \
            'cw cargo watch -x check' \
            'cwt cargo watch -x test'
    end
    if command -q cargo-binstall
        set -a abbreviations \
            'cbi cargo binstall'
    end
    if command -q cargo-audit
        set -a abbreviations \
            'cau cargo audit'
    end
    if command -q cargo-expand
        set -a abbreviations \
            'ce cargo expand'
    end
    if command -q go
        set -a abbreviations \
            'gor go run .' \
            'gob go build ./...' \
            'got go test ./...' \
            'gotv go test -v ./...' \
            'gotr go test -race ./...' \
            'gotc go test -cover ./...' \
            'gof go fmt ./...' \
            'gov go vet ./...' \
            'gom go mod tidy' \
            'gomi go mod init' \
            'gomd go mod download' \
            'gomg go mod graph' \
            'goi go install' \
            'goc go clean' \
            'goe go env' \
            'gobench go test -bench=. -benchmem ./...'
    end
    if command -q golangci-lint
        set -a abbreviations \
            'gol golangci-lint run'
    end
    if command -q air
        set -a abbreviations \
            'gow air'
    end
    if command -q uv
        set -a abbreviations \
            'uvr uv run' \
            'uva uv add' \
            'uvd uv add --dev' \
            'uvrm uv remove' \
            'uvs uv sync' \
            'uvi uv init' \
            'uvv uv venv' \
            'uvp uv pip' \
            'uvl uv lock' \
            'uvlu uv lock --upgrade' \
            'uvt uv tool' \
            'uvti uv tool install' \
            'uvtree uv tree' \
            'py uv run python' \
            'pyt uv run pytest' \
            'pytv uv run pytest -v' \
            'pyr uv run ruff check' \
            'pyf uv run ruff format' \
            'pym uv run mypy' \
            'pytype uv run ty check'
    else if command -q python3
        set -a abbreviations 'py python3'
    end
    if command -q cmake
        set -a abbreviations \
            'cmc cmake -S . -B build -G Ninja -DCMAKE_EXPORT_COMPILE_COMMANDS=ON' \
            'cmd cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Debug -DCMAKE_EXPORT_COMPILE_COMMANDS=ON' \
            'cmb cmake --build build --parallel' \
            'cmt ctest --test-dir build --output-on-failure' \
            'cmr cmake -S . -B build-release -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_EXPORT_COMPILE_COMMANDS=ON' \
            'cmbr cmake --build build-release --parallel' \
            'cmclean cmake --build build --target clean'
    end
    if command -q clang++
        set -a abbreviations \
            'cxx clang++ -std=c++23 -Wall -Wextra -Wpedantic' \
            'cxxd clang++ -std=c++23 -Wall -Wextra -Wpedantic -g -O0' \
            'cxxr clang++ -std=c++23 -Wall -Wextra -O3'
    end
    if command -q clang-format
        set -a abbreviations \
            'cppfmt clang-format -i'
    end
    if command -q clang-tidy
        set -a abbreviations \
            'cpplint clang-tidy'
    end

    # ━━ 15 / Infrastructure abbreviations ━━━━━━━━━━━━━━━━━━━━
    if command -q kubectl
        set -a abbreviations \
            'k kubectl' \
            'kg kubectl get' \
            'kgp kubectl get pods -o wide' \
            'kgpa kubectl get pods -A -o wide' \
            'kgs kubectl get services' \
            'kgd kubectl get deployments' \
            'kgds kubectl get daemonsets' \
            'kgsts kubectl get statefulsets' \
            'kgn kubectl get nodes -o wide' \
            'kgns kubectl get namespaces' \
            'kgi kubectl get ingress' \
            'kgpv kubectl get pv' \
            'kgpvc kubectl get pvc' \
            'kgsc kubectl get storageclass' \
            'kge kubectl get events --sort-by=.lastTimestamp' \
            'kga kubectl get all' \
            'kgaa kubectl get all -A' \
            'kd kubectl describe' \
            'kl kubectl logs' \
            'klf kubectl logs -f' \
            'klp kubectl logs --previous' \
            'ke kubectl exec -it' \
            'ka kubectl apply -f' \
            'kdf kubectl diff -f' \
            'kctx kubectl config current-context' \
            'kctxs kubectl config get-contexts' \
            'kpf kubectl port-forward' \
            'ktp kubectl top pods' \
            'ktn kubectl top nodes' \
            'krs kubectl rollout status' \
            'krh kubectl rollout history' \
            'kapi kubectl api-resources'
    end
    if command -q kubectx
        set -a abbreviations \
            'kx kubectx'
    end
    if command -q kubens
        set -a abbreviations \
            'kn kubens'
    end
    if command -q stern
        set -a abbreviations \
            'ksl stern'
    end
    if command -q oc
        set -a abbreviations \
            'o oc' \
            'og oc get' \
            'ogp oc get pods -o wide' \
            'ogpa oc get pods -A -o wide' \
            'ogn oc get nodes -o wide' \
            'ogns oc get namespaces' \
            'ogs oc get services' \
            'ogd oc get deployments' \
            'ogr oc get routes' \
            'ogco oc get clusteroperators' \
            'ogcv oc get clusterversion' \
            'ogmcp oc get machineconfigpools' \
            'ogmc oc get machineconfigs' \
            'ogcs oc get csv -A' \
            'ogsub oc get subscriptions -A' \
            'ogpv oc get pv' \
            'ogpvc oc get pvc' \
            'ogsc oc get storageclass' \
            'oge oc get events --sort-by=.lastTimestamp' \
            'ol oc logs' \
            'olf oc logs -f' \
            'olp oc logs --previous' \
            'od oc describe' \
            'opr oc project' \
            'oprs oc projects' \
            'orsh oc rsh' \
            'oe oc exec -it' \
            'oa oc apply -f' \
            'odf oc diff -f' \
            'ow oc whoami' \
            'oapi oc api-resources' \
            'oadn oc adm top nodes' \
            'oadp oc adm top pods'
    end
    if command -q podman
        set -a abbreviations \
            'pd podman' \
            'pdps podman ps' \
            'pdpa podman ps -a' \
            'pdi podman images' \
            'pdx podman exec -it' \
            'pdl podman logs -f' \
            'pdb podman build' \
            'pdc podman compose' \
            'pdcup podman compose up -d' \
            'pdcdown podman compose down' \
            'pdcl podman compose logs -f' \
            'pdvol podman volume ls' \
            'pdnet podman network ls' \
            'pdstat podman stats' \
            'pdinfo podman info' \
            'pddf podman system df' \
            'pdins podman inspect'
    end
    if command -q docker
        set -a abbreviations \
            'dk docker' \
            'dkps docker ps' \
            'dkpa docker ps -a' \
            'dki docker images' \
            'dkx docker exec -it' \
            'dkl docker logs -f' \
            'dkb docker build' \
            'dkc docker compose' \
            'dkup docker compose up -d' \
            'dkdown docker compose down' \
            'dkcl docker compose logs -f' \
            'dkvol docker volume ls' \
            'dknet docker network ls' \
            'dkstat docker stats' \
            'dkinfo docker info' \
            'dkdf docker system df' \
            'dkins docker inspect'
    end
    if command -q skopeo
        set -a abbreviations \
            'ski skopeo inspect' \
            'skc skopeo copy' \
            'skt skopeo list-tags'
    end
    if command -q buildah
        set -a abbreviations \
            'bh buildah' \
            'bhb buildah bud' \
            'bhi buildah images'
    end
    if command -q terraform
        set -a abbreviations \
            'tf terraform' \
            'tfi terraform init' \
            'tfp terraform plan' \
            'tfv terraform validate' \
            'tff terraform fmt -recursive' \
            'tffc terraform fmt -recursive -check' \
            'tfs terraform show' \
            'tfo terraform output' \
            'tfsl terraform state list' \
            'tfss terraform state show' \
            'tfw terraform workspace' \
            'tfwl terraform workspace list' \
            'tfpr terraform providers' \
            'tfg terraform graph'
    end
    if command -q tofu
        set -a abbreviations \
            'ot tofu' \
            'oti tofu init' \
            'otp tofu plan' \
            'otv tofu validate' \
            'otf tofu fmt -recursive' \
            'ots tofu show' \
            'oto tofu output' \
            'otsl tofu state list'
    end
    if command -q tflint
        set -a abbreviations \
            'tfl tflint --recursive'
    end
    if command -q terragrunt
        set -a abbreviations \
            'tg terragrunt'
    end
    if command -q ansible
        set -a abbreviations \
            'ans ansible' \
            'anp ansible-playbook' \
            'anpc ansible-playbook --check --diff' \
            'ani ansible-inventory' \
            'anil ansible-inventory --list' \
            'anig ansible-inventory --graph'
    end
    if command -q helm
        set -a abbreviations \
            'h helm' \
            'hl helm list -A' \
            'hr helm repo list' \
            'hru helm repo update' \
            'hs helm search repo' \
            'ht helm template' \
            'hv helm get values' \
            'hm helm get manifest' \
            'hh helm history' \
            'hli helm lint'
    end
    if command -q argocd
        set -a abbreviations \
            'argo argocd' \
            'argoal argocd app list' \
            'argoag argocd app get' \
            'argoad argocd app diff'
    end
    if command -q trivy
        set -a abbreviations \
            'scanimg trivy image' \
            'scanfs trivy fs' \
            'scanconf trivy config' \
            'scanrepo trivy repo'
    end
    if command -q syft
        set -a abbreviations \
            'sbom syft'
    end
    if command -q grype
        set -a abbreviations \
            'vulns grype'
    end
    if command -q cosign
        set -a abbreviations \
            'verifyimg cosign verify'
    end
    if command -q gh
        set -a abbreviations \
            'ghpr gh pr list' \
            'ghpv gh pr view' \
            'ghpc gh pr create' \
            'ghps gh pr status' \
            'ghil gh issue list' \
            'ghrl gh run list' \
            'ghrw gh run watch'
    end
    if command -q glab
        set -a abbreviations \
            'glm glab mr list' \
            'glmv glab mr view' \
            'glmc glab mr create' \
            'gli glab issue list' \
            'glci glab ci status' \
            'glcil glab ci list'
    end

    for entry in $abbreviations
        set -l parts (string split --max 1 ' ' -- "$entry")
        if not abbr --query "$parts[1]"
            abbr --add "$parts[1]" "$parts[2]"
        end
    end

    # ━━ 16 / Keybindings ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
    # Bind in default and insert maps for both Emacs and vi users.
    for mode in default insert
        if command -q spf
            bind -M $mode \co 'spf; commandline -f repaint'
        end
        bind -M $mode \cx\ce edit_command_buffer
        bind -M $mode \cl 'clear; commandline -f repaint'
    end
end

# ━━ 17 / Personal overrides ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
# Always last. Never managed by this configuration.
if test -r "$__fish_config_dir/user.fish"
    source "$__fish_config_dir/user.fish"
end
# ╰────────────────────────── λ EOF ─────────────────────────────╯
