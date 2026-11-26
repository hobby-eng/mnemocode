#!/usr/bin/env bash
# Runs Miri on each library unit test of the repair words, the record and the forms by itself, so
# that a test Miri cannot run (a system call of the secret memory) leaves the others to run.
set -euo pipefail
cd -- "${0%/*}"
cd -- "$(git rev-parse --show-toplevel)"
export MIRIFLAGS="-Zmiri-strict-provenance"
tests="$(cargo +nightly-2026-11-13 miri test --locked -p mnemocode --lib -- --list 2> /dev/null | sed -n 's/: test$//p' | grep -E '^(repair::|backup::record|forms::)')"
undefined=0
while read -r test; do
  out="$(cargo +nightly-2026-11-13 miri test --locked -p mnemocode --lib -- --exact $test 2>&1 || true)"
  if grep -q "Undefined Behavior" <<< "$out"; then
    result="UNDEFINED-BEHAVIOR"
    undefined=1
  elif grep -q "test result: ok. 1 passed" <<< "$out"; then
    result="passed"
  elif grep -q "unsupported operation" <<< "$out"; then
    result="unsupported: $(grep -o 'foreign function [^ ]*' <<< $out | head -1 || true)"
  else
    result="failed"
  fi
  echo "$test: $result"
done <<< "$tests"
exit "$undefined"
