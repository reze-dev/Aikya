#!/usr/bin/env bash
# run-all · run every isolated-socket test suite. Never touches live servers.
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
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