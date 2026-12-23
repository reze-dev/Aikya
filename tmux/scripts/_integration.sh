#!/usr/bin/env bash
# _integration.sh · shared primitives for AIKYA routing & editor helpers.
# Sourced by editor, editor-run, palette, spf-route, spf-editor, tv-popup.
# Keep this file dependency-free and side-effect free (definitions only).

# Private per-user runtime root. Prefer XDG_RUNTIME_DIR/ak when XDG_RUNTIME_DIR
# is valid and <= 55 bytes; otherwise fall back to a mode-0700 directory under
# ${TMPDIR:-/tmp}/ak-<uid>/ak so managed Unix sockets stay <= 100 bytes.
integration_runtime_root() {
  local uid base parent tmp
  uid="$(id -u)"
  if [[ -n "${XDG_RUNTIME_DIR:-}" && -d "$XDG_RUNTIME_DIR" && ! -L "$XDG_RUNTIME_DIR" && -O "$XDG_RUNTIME_DIR" && ${#XDG_RUNTIME_DIR} -le 55 ]]; then
    base="$XDG_RUNTIME_DIR/ak"
  else
    tmp="${TMPDIR:-/tmp}"
    tmp="${tmp%/}"
    if [[ -z "$tmp" || ! -d "$tmp" || -L "$tmp" || ${#tmp} -gt 55 ]]; then
      tmp="/tmp"
    fi
    parent="$tmp/ak-$uid"
    [[ -d "$parent" ]] || mkdir -p -m 700 -- "$parent" 2>/dev/null || return 1
    [[ -d "$parent" && ! -L "$parent" && -O "$parent" ]] || return 1
    chmod 700 -- "$parent" 2>/dev/null || return 1
    base="$parent/ak"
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

# Stable short hex digest (first 16 chars; 8-char prefix used for compact paths).
integration_hash() {
  local input="${1:-}" out
  if command -v sha256sum >/dev/null 2>&1; then
    out="$(printf '%s' "$input" | sha256sum 2>/dev/null)"
    out="${out%% *}"
    printf '%s\n' "${out:0:16}"
  else
    out="$(printf '%s' "$input" | cksum 2>/dev/null | awk '{printf "%08x", $1}')"
    printf '%s\n' "${out:0:16}"
  fi
}

# Generate a fresh compact socket path inside an existing private directory:
#   $dir/nvim-managed-<id8>.sock
# Each designated editor launch gets its own unique socket; a name is never
# reused, and total path length stays <= 100 bytes for Linux sun_path safety.
integration_unique_socket() {
  local dir="${1:?directory required}" stamp id8
  stamp="$(date +%s%N 2>/dev/null || date +%s)-$$-${RANDOM}${RANDOM}"
  id8="$(integration_hash "$stamp")"
  id8="${id8:0:8}"
  printf '%s/nvim-managed-%s.sock\n' "${dir%/}" "$id8"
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

# Ask the Neovim listening on $1 who it is (getpid). Delegates to the bounded
# headless RPC probe next to this file so controlling PTY descriptors cannot
# trigger TUI output, and fails closed on missing helpers, deadlines, or
# non-positive output.
integration_socket_nvim_pid() {
  local sock="${1:-}" script_dir probe_bin out
  [[ -n "$sock" && -S "$sock" && ! -L "$sock" ]] || return 1
  script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" 2>/dev/null && pwd)" || return 1
  probe_bin="$script_dir/probe-pid"
  [[ -x "$probe_bin" && ! -L "$probe_bin" ]] || return 1
  out="$("$probe_bin" "$sock" 3 2>/dev/null)" || return 1
  out="${out//$'\r'/}"
  out="${out//$'\n'/}"
  [[ "$out" =~ ^[1-9][0-9]*$ ]] || return 1
  printf '%s\n' "$out"
}

# Resolve the originating tmux pane when running inside a display-popup.
# Tmux does not format-expand #{pane_id} in display-popup's shell command or
# -e arguments, so fall back to display-message ONLY when AIKYA_IN_POPUP=1.
integration_popup_origin_pane() {
  local raw="${1:-}"
  if [[ "$raw" =~ ^%[0-9]+$ ]]; then
    printf '%s\n' "$raw"
    return 0
  fi
  if [[ "${AIKYA_IN_POPUP:-0}" == "1" && -n "${TMUX:-}" ]]; then
    local resolved
    resolved="$(tmux display-message -p '#{pane_id}' 2>/dev/null || true)"
    if [[ "$resolved" =~ ^%[0-9]+$ ]]; then
      printf '%s\n' "$resolved"
      return 0
    fi
  fi
  return 1
}

# Resolve the client tty for the active display-popup (only under AIKYA_IN_POPUP=1).
integration_popup_client_tty() {
  local raw="${AIKYA_POPUP_CLIENT:-}"
  if [[ "$raw" =~ ^/[^[:space:]]+$ && "$raw" != *'#{'* ]]; then
    printf '%s\n' "$raw"
    return 0
  fi
  if [[ "${AIKYA_IN_POPUP:-0}" == "1" && -n "${TMUX:-}" ]]; then
    local resolved
    resolved="$(tmux display-message -p '#{client_tty}' 2>/dev/null || true)"
    if [[ "$resolved" =~ ^/[^[:space:]]+$ && "$resolved" != *'#{'* ]]; then
      printf '%s\n' "$resolved"
      return 0
    fi
  fi
  return 1
}

# Close the active tmux display-popup when explicitly requested by a popup child
# (e.g., tv `[actions.edit]`). Only runs when AIKYA_IN_POPUP=1 so standalone
# terminal invocations never close an unrelated popup.
integration_close_popup() {
  [[ "${AIKYA_IN_POPUP:-0}" == "1" && -n "${TMUX:-}" ]] || return 0
  local client_tty=""
  client_tty="$(integration_popup_client_tty || true)"
  if [[ -n "$client_tty" ]]; then
    tmux display-popup -C -t "$client_tty" 2>/dev/null || true
  else
    tmux display-popup -C 2>/dev/null || true
  fi
}
