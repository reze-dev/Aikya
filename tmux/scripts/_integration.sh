#!/usr/bin/env bash
# _integration.sh · small shared primitives for the UDE integration helpers.
# Sourced by editor/palette/superfile-open. Keep this file dependency-free and
# side-effect free (definitions only).

# Private per-user runtime root. Prefer XDG_RUNTIME_DIR; fall back to a
# mode-0700 directory under TMPDIR. Never returns a symlinked or foreign dir.
integration_runtime_root() {
  local base
  if [[ -n "${XDG_RUNTIME_DIR:-}" && -d "$XDG_RUNTIME_DIR" && -O "$XDG_RUNTIME_DIR" ]]; then
    base="$XDG_RUNTIME_DIR/integration"
  else
    base="${TMPDIR:-/tmp}/integration-$(id -u)"
  fi
  [[ -d "$base" ]] || mkdir -p -m 700 -- "$base" 2>/dev/null || return 1
  [[ -d "$base" && ! -L "$base" && -O "$base" ]] || return 1
  chmod 700 -- "$base" 2>/dev/null || return 1
  printf '%s\n' "$base"
}

# Filesystem-safe fragment for names under the runtime dir.
integration_sanitize() {
  printf '%s' "${1:-}" | tr -c 'A-Za-z0-9_.-' '_'
}

# Set INTEGRATION_ABSPATH to an absolute, lexically-normalized path without
# requiring the target to exist. The result is read NUL-framed (`realpath -z`)
# so embedded and trailing newlines survive; command substitution would strip
# them and silently truncate a crafted filename.
integration_abspath_set() {
  local p="$1" out=""
  if [[ "$p" != /* ]]; then
    p="${PWD%/}/$p"
  fi
  if IFS= read -r -d '' out < <(realpath -mz -- "$p" 2>/dev/null); then
    INTEGRATION_ABSPATH="$out"
  elif out="$(realpath -m -- "$p" 2>/dev/null)"; then
    INTEGRATION_ABSPATH="$out"
  else
    INTEGRATION_ABSPATH="$p"
  fi
}

# Atomically replace a small text file.
integration_write_atomic() {
  local dest="$1" mode="${2:-600}" tmp
  tmp="$(mktemp "${dest}.tmp.XXXXXX")" || return 1
  cat >"$tmp" || { rm -f -- "$tmp"; return 1; }
  chmod "$mode" -- "$tmp" || { rm -f -- "$tmp"; return 1; }
  mv -f -- "$tmp" "$dest"
}

# Read simple key=value metadata without executing it.
integration_meta_get() {
  local file="$1" key="$2" line k v
  [[ -f "$file" && ! -L "$file" ]] || return 1
  while IFS= read -r line || [[ -n "$line" ]]; do
    [[ "$line" == *=* ]] || continue
    k="${line%%=*}"
    v="${line#*=}"
    if [[ "$k" == "$key" ]]; then
      printf '%s\n' "$v"
      return 0
    fi
  done <"$file"
  return 1
}

# True when a process exists and its command line contains every needle.
integration_pid_has_cmdline() {
  local pid="$1"; shift
  [[ "$pid" =~ ^[0-9]+$ ]] || return 1
  [[ -d "/proc/$pid" ]] || return 1
  local args needle
  args="$(tr '\0' '\n' <"/proc/$pid/cmdline" 2>/dev/null)" || return 1
  for needle in "$@"; do
    [[ "$args" == *"$needle"* ]] || return 1
  done
  return 0
}

# Stable short hex digest (first 16 chars).
integration_hash() {
  local input="${1:-}" out
  if command -v sha256sum >/dev/null 2>&1; then
    out="$(printf '%s' "$input" | sha256sum 2>/dev/null)"
    out="${out%% *}"
    printf '%s\n' "${out:0:16}"
  else
    out="$(printf '%s' "$input" | cksum 2>/dev/null | awk '{printf "%x", $1}')"
    printf '%s\n' "${out:0:16}"
  fi
}

# Generate a fresh socket path inside an existing private directory. Each
# designated editor launch gets its own socket; a name is never reused, so a
# stale metadata record can never cause us to unlink a socket that might still
# be served by a live Neovim. The name is kept short because Unix socket paths
# are limited to ~107 bytes.
integration_unique_socket() {
  local dir="${1:?directory required}" stamp
  stamp="$(date +%s%N 2>/dev/null || date +%s)-$$-${RANDOM}${RANDOM}"
  printf '%s/nvim-%s.sock\n' "${dir%/}" "$(integration_hash "$stamp")"
}

# True when $1 is $2 or descends from it. GNU/Linux /proc only. Used to tie a
# listening socket back to the nvim process tmux started in a pane: recent
# Neovim runs the TUI and an --embed server as parent/child, so equality is
# not enough.
integration_pid_is_descendant() {
  local pid="$1" ancestor="$2" cur ppid
  [[ "$pid" =~ ^[0-9]+$ && "$ancestor" =~ ^[0-9]+$ ]] || return 1
  cur="$pid"
  while [[ "$cur" =~ ^[0-9]+$ && "$cur" -gt 1 ]]; do
    [[ "$cur" == "$ancestor" ]] && return 0
    ppid="$(awk '/^PPid:/{print $2; exit}' "/proc/$cur/status" 2>/dev/null || true)"
    [[ "$ppid" =~ ^[0-9]+$ ]] || return 1
    cur="$ppid"
  done
  return 1
}

# Ask the Neovim listening on $1 who it is (getpid). Prints the pid only when
# the socket is live and answers within a short timeout. This is how we confirm
# a socket really serves the instance named in metadata instead of merely
# existing on disk.
integration_socket_nvim_pid() {
  local sock="$1" out timeout_bin
  [[ -S "$sock" ]] || return 1
  timeout_bin="$(command -v timeout 2>/dev/null || true)"
  if [[ -n "$timeout_bin" ]]; then
    out="$("$timeout_bin" 3 nvim --server "$sock" --remote-expr 'getpid()' 2>/dev/null)" || return 1
  else
    out="$(nvim --server "$sock" --remote-expr 'getpid()' 2>/dev/null)" || return 1
  fi
  out="${out//$'\r'/}"
  out="${out//$'\n'/}"
  [[ "$out" =~ ^[0-9]+$ ]] || return 1
  printf '%s\n' "$out"
}
