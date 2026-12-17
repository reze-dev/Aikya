# ━━ Language Toolchain Coordination ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
# Coordinates mise, direnv, uv, rustup, go, cmake, and zig PATH ordering
# without duplicate PATH entries or slow unconditional startup subprocesses.
#
# Security:
#   - Relies strictly on direnv's explicit `direnv allow` trust model.
#   - NEVER auto-sources .venv/bin/activate.fish or untrusted repo scripts on cd.
#   - NEVER auto-executes .envrc, Justfile, Makefile, or .nvim-tasks.json.

set -q XDG_DATA_HOME; or set -gx XDG_DATA_HOME "$HOME/.local/share"
set -q CARGO_HOME; or set -gx CARGO_HOME "$HOME/.cargo"
set -q CARGO_INSTALL_ROOT; or set -gx CARGO_INSTALL_ROOT "$HOME/.local"

# Build deterministic, deduplicated toolchain PATH without invoking `go env`
# or other slow subprocesses during shell startup.
set -l __aikya_tc_dirs \
    "$HOME/.local/bin" \
    "$CARGO_INSTALL_ROOT/bin" \
    "$CARGO_HOME/bin" \
    "$XDG_DATA_HOME/mise/shims"

if set -q GOBIN; and test -n "$GOBIN"
    set -a __aikya_tc_dirs "$GOBIN"
else if set -q GOPATH; and test -n "$GOPATH"
    for __gp in (string split ':' -- "$GOPATH")
        if test -n "$__gp"
            set -a __aikya_tc_dirs "$__gp/bin"
        end
    end
else
    set -a __aikya_tc_dirs "$HOME/go/bin"
end

if set -q UV_TOOL_BIN_DIR; and test -n "$UV_TOOL_BIN_DIR"
    set -a __aikya_tc_dirs "$UV_TOOL_BIN_DIR"
end

# Append existing directories once, and deduplicate any existing PATH entries
# while preserving precedence order.
for __dir in $__aikya_tc_dirs
    if test -d "$__dir"
        fish_add_path --path --append "$__dir"
    end
end

set -l __dedup_path
for __p in $PATH
    if not contains -- "$__p" $__dedup_path
        set -a __dedup_path "$__p"
    end
end
set -gx PATH $__dedup_path

if status is-interactive
    # Zig workflow abbreviations (non-clobbering)
    if command -q zig
        for __entry in \
            'zb zig build' \
            'zbr zig build -Doptimize=ReleaseSafe' \
            'zr zig build run' \
            'zt zig build test' \
            'zf zig fmt .' \
            'zdoc zig build -femit-docs'
            set -l __parts (string split --max 1 ' ' -- "$__entry")
            if not abbr --query "$__parts[1]"
                abbr --add "$__parts[1]" "$__parts[2]"
            end
        end
    end

    if command -q tv
        if not abbr --query tvt
            abbr --add tvt 'tv tasks'
        end

        function tasks --description 'Discover project tasks safely via tv without auto-executing'
            set -l cmd (command tv tasks 2>/dev/null)
            if test -n "$cmd"
                if isatty stdout
                    commandline -r -- "$cmd"
                    commandline -f repaint
                else
                    printf '%s\n' "$cmd"
                end
            end
        end
    end

    function toolchain-info --description 'Inspect detected project manifest and active toolchain paths (read-only)'
        set -l manifest none
        if test -f Cargo.toml
            set manifest 'rust (Cargo.toml)'
        else if test -f go.mod; or test -f go.work
            set manifest 'go (go.mod/go.work)'
        else if test -f pyproject.toml; or test -f uv.lock; or test -f requirements.txt
            set manifest 'python (pyproject.toml/uv)'
        else if test -f CMakeLists.txt; or test -f meson.build
            set manifest 'cpp (CMake/Meson)'
        else if test -f build.zig; or test -f build.zig.zon
            set manifest 'zig (build.zig)'
        else if test -f terraform.tfstate; or test -f Chart.yaml; or test -f kustomization.yaml; or test -f ansible.cfg
            set manifest 'infra'
        end
        printf 'manifest: %s\n' "$manifest"
        for __tool in mise direnv uv rustup cargo go zig cmake clangd golangci-lint dlv just
            set -l __bin (command -s $__tool 2>/dev/null)
            if test -n "$__bin"
                printf '  %-14s %s\n' "$__tool" "$__bin"
            end
        end
    end
end
