#!/usr/bin/env bash
# run-all · run every isolated-socket test suite. Never touches live servers.
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

unset TMUX TMUX_PANE TMUX_ORIGIN_PANE TMUX_PLUGIN_MANAGER_PATH
if [[ -z "${TERM:-}" || "${TERM:-}" == "dumb" ]]; then
  export TERM="xterm-256color"
fi
TMUX_TEST_TMP="$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/aikya-tmux-all.XXXXXX")"
mkdir -p "$TMUX_TEST_TMP/tmx" && chmod 700 "$TMUX_TEST_TMP/tmx"
export TMUX_TMPDIR="$TMUX_TEST_TMP/tmx"
trap 'rm -rf "$TMUX_TEST_TMP"' EXIT

fail=0
for t in smoke-test workflow-test persistence-test integration-test copy-test nvim-nav-test popup-test theme-test; do
  echo "══════════ $t ══════════"
  if bash "$HERE/$t.sh"; then :; else fail=$((fail+1)); fi
  echo
done
if (( fail == 0 )); then
  echo "ALL SUITES PASSED"
else
  echo "$fail suite(s) FAILED"
fi
exit "$fail"