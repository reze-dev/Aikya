# ━━ DevOps, API/DB, Monitoring & Optional AI CLI Helpers ━━━━━━━━━━━
# Thin context-preserving helpers complementing fish/config.fish section 15
# without duplicating existing DevOps abbreviations or auto-executing repo files.
#
# Contracts:
#   - Read-only inspection defaults across infra, API/DB, and diagnostics.
#   - Visibly displays active cluster/namespace/container/host context before
#     launching interactive infrastructure tools.
#   - Remote SSH stays plain (never injects Fish/Neovim/local configs).
#   - Optional AI CLI helpers never read or alter provider configs/credentials.

if status is-interactive
    function __aikya_tmux_script --description 'Resolve an executable helper script under TMUX_CONF or ~/.config/tmux'
        set -l rel "$argv[1]"
        set -l base "$HOME/.config/tmux"
        if set -q TMUX_CONF; and test -n "$TMUX_CONF"
            set base "$TMUX_CONF"
        end
        if test -x "$base/$rel"
            printf '%s\n' "$base/$rel"
            return 0
        end
        return 1
    end

    function infra-context --description 'Display active Kubernetes, Podman, SSH, and IaC context (read-only)'
        printf 'Active Infrastructure Context (read-only)\n'

        if command -q kubectl
            set -l kctx (command kubectl config current-context 2>/dev/null; or echo 'none')
            set -l kns (command kubectl config view --minify --output 'jsonpath={..namespace}' 2>/dev/null)
            test -n "$kns"; or set kns default
            printf '  k8s:     context=%s  namespace=%s  (kubectl)\n' "$kctx" "$kns"
        else if command -q oc
            set -l kctx (command oc config current-context 2>/dev/null; or echo 'none')
            printf '  k8s:     context=%s  (oc)\n' "$kctx"
        else
            printf '  k8s:     unavailable (kubectl/oc not installed)\n'
        end

        if command -q oc
            printf '  oc:      installed\n'
        else
            printf '  oc:      not installed (optional OpenShift CLI)\n'
        end

        if command -q podman
            set -l rootless (command podman info --format '{{.Host.Security.Rootless}}' 2>/dev/null; or echo 'unknown')
            set -l conns (command podman system connection list --format '{{.Name}}{{if .Default}}*{{end}}' 2>/dev/null | string join ' ')
            test -n "$conns"; or set conns local
            printf '  podman:  rootless=%s  connections=%s\n' "$rootless" "$conns"
        else if command -q docker
            set -l dctx (command docker context show 2>/dev/null; or echo 'default')
            printf '  docker:  context=%s\n' "$dctx"
        else
            printf '  podman:  unavailable (podman/docker not installed)\n'
        end

        if test -r "$HOME/.ssh/config"
            set -l host_count (command awk '
                {
                    line = $0; sub(/#.*/, "", line); gsub(/^[ \t]+|[ \t]+$/, "", line)
                    if (tolower(line) ~ /^host[ \t=]/) {
                        sub(/^[^ \t=]+[ \t=]+/, "", line)
                        n = split(line, a, /[ \t]+/)
                        for (i = 1; i <= n; i++) {
                            if (a[i] != "" && a[i] !~ /[*?!]/ && a[i] !~ /^[-+]/) c++
                        }
                    }
                }
                END { print c + 0 }
            ' "$HOME/.ssh/config" 2>/dev/null)
            printf '  ssh:     %s concrete host(s) in ~/.ssh/config (plain remote mode)\n' "$host_count"
        else
            printf '  ssh:     no readable ~/.ssh/config\n'
        end

        if test -d .terraform; or test -f terraform.tfstate
            if command -q tofu
                set -l ws (command tofu workspace show 2>/dev/null; or echo 'default')
                printf '  tofu:    workspace=%s\n' "$ws"
            else if command -q terraform
                set -l ws (command terraform workspace show 2>/dev/null; or echo 'default')
                printf '  tf:      workspace=%s\n' "$ws"
            end
        end
    end

    function k9s-ro --description 'Show active Kubernetes context/namespace and launch k9s in read-only mode'
        if not command -q k9s
            printf 'k9s-ro: k9s is not installed\n' >&2
            return 0
        end
        set -l ctx none
        if set -q AIKYA_K8S_CONTEXT; and test -n "$AIKYA_K8S_CONTEXT"
            set ctx "$AIKYA_K8S_CONTEXT"
        else if command -q kubectl
            set ctx (command kubectl config current-context 2>/dev/null; or echo 'none')
        else if command -q oc
            set ctx (command oc config current-context 2>/dev/null; or echo 'none')
        end
        set -l ns default
        if set -q AIKYA_K8S_NAMESPACE; and test -n "$AIKYA_K8S_NAMESPACE"
            set ns "$AIKYA_K8S_NAMESPACE"
        else if command -q oc; and not command -q kubectl
            set -l oc_ns (command oc project -q 2>/dev/null)
            test -n "$oc_ns"; and set ns "$oc_ns"
        else if command -q kubectl
            set -l cur_ns ''
            if test "$ctx" != 'none'
                set cur_ns (command kubectl config view --context "$ctx" --minify --output 'jsonpath={..namespace}' 2>/dev/null)
            else
                set cur_ns (command kubectl config view --minify --output 'jsonpath={..namespace}' 2>/dev/null)
            end
            test -n "$cur_ns"; and set ns "$cur_ns"
        end
        printf 'Kubernetes Context: %s | Namespace: %s | Mode: --readonly\n' "$ctx" "$ns"
        if test -n "$ctx" -a "$ctx" != 'none'
            command k9s --readonly --context "$ctx" -n "$ns" $argv
        else
            command k9s --readonly -n "$ns" $argv
        end
    end

    function podman-ro --description 'Show active Podman context and open container inspection TUI/status'
        if command -q podman
            set -l rootless (command podman info --format '{{.Host.Security.Rootless}}' 2>/dev/null; or echo 'unknown')
            set -l conns (command podman system connection list --format '{{.Name}}{{if .Default}}*{{end}}' 2>/dev/null | string join ' ')
            test -n "$conns"; or set conns local
            printf 'Podman Context: rootless=%s | connections=%s\n' "$rootless" "$conns"
        else if command -q docker
            printf 'Docker Context: %s\n' (command docker context show 2>/dev/null; or echo 'default')
        else
            printf 'podman-ro: podman/docker not installed\n' >&2
            return 0
        end

        if command -q lazydocker
            command lazydocker $argv
        else if command -q podman
            command podman ps -a
        else if command -q docker
            command docker ps -a
        end
    end

    function harlequin-ro --description 'Launch Harlequin SQL IDE in read-only mode'
        if not command -q harlequin
            printf 'harlequin-ro: harlequin is not installed\n' >&2
            return 0
        end
        printf 'Harlequin SQL IDE: --read-only\n'
        command harlequin --read-only $argv
    end

    function ssh-plain --description 'Open a plain remote SSH session without local config/tool injection'
        if test (count $argv) -gt 1
            printf 'Usage: ssh-plain [TARGET]\n' >&2
            return 2
        end
        set -l ssh_helper (__aikya_tmux_script 'ssh-window')
        if test $status -eq 0
            command bash "$ssh_helper" $argv
            return $status
        end
        if not command -q ssh
            printf 'ssh-plain: ssh is not installed\n' >&2
            return 1
        end
        set -l target ""
        if set -q argv[1]
            set target "$argv[1]"
        end
        if test -z "$target"
            read -P 'SSH destination (alias or user@host): ' target; or return 1
        end
        if test -z "$target"; or string match -qr '^-|^\\+|[[:space:]]' -- "$target"; or not string match -qr '^[A-Za-z0-9_][A-Za-z0-9._@:/-]*$' -- "$target"
            printf 'ssh-plain: invalid SSH destination\n' >&2
            return 1
        end
        command ssh -- "$target"
    end

    function ai-open --description 'Launch an optional AI CLI (opencode, agy, codex) in active project Tmux context'
        set -l launcher (__aikya_tmux_script 'scripts/ai-launch')
        if test $status -eq 0
            command bash "$launcher" $argv
            return $status
        end
        if test (count $argv) -lt 1
            printf 'Usage: ai-open <opencode|agy|codex> [OPTIONS]\n' >&2
            return 2
        end
        set -l tool "$argv[1]"
        switch "$tool"
            case --list
                for t in opencode agy codex
                    if command -q "$t"
                        printf '%s\tinstalled\t%s\n' "$t" (command -s "$t")
                    else
                        printf '%s\tmissing\t(optional AI CLI not installed)\n' "$t"
                    end
                end
            case opencode agy codex
                if not command -q "$tool"
                    printf 'ai-open: %s is not installed (optional AI CLI)\n' "$tool" >&2
                    return 0
                end
                if test (count $argv) -gt 1
                    command "$tool" $argv[2..-1]
                else
                    command "$tool"
                end
            case '*'
                printf 'ai-open: unsupported tool: %s\n' "$tool" >&2
                return 2
        end
    end

    function ai-capture --description 'Capture sanitized active Tmux pane output to $XDG_RUNTIME_DIR'
        set -l launcher (__aikya_tmux_script 'scripts/ai-launch')
        if test $status -ne 0
            printf 'ai-capture: ai-launch helper is unavailable\n' >&2
            return 1
        end
        command bash "$launcher" --capture $argv
    end

    if command -q tv
        for __entry in \
            'tvpd tv containers' \
            'tvk tv k8s' \
            'tvsys tv systemd' \
            'tvj tv journals' \
            'tvssh tv ssh-hosts' \
            'tvapi tv api-db' \
            'tvnet tv net-diag'
            set -l __parts (string split --max 1 ' ' -- "$__entry")
            if not abbr --query "$__parts[1]"
                abbr --add "$__parts[1]" "$__parts[2]"
            end
        end
    end
end
