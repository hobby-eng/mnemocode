#!/usr/bin/env bash
# miri-each.sh TARGET FLAGS: runs Miri (nightly-2026-11-13) on each library unit test of the repair
# words, the record and the forms by itself, for the target triple TARGET and with MIRIFLAGS=FLAGS,
# so that a test Miri cannot run (a system call of secret memory) leaves the others to run. Prints
# one line per test and a count of each outcome; exits 1 when any test shows undefined behaviour,
# 2 when no test was selected. Each test's output goes to tmp/aud013/miri-one.log in turn.
set -euo pipefail
cd -- "${0%/*}"
cd -- "$(git rev-parse --show-toplevel)"
target="$1"
export MIRIFLAGS="$2"
log="$PWD/../tmp/aud013/miri-one.log"
mkdir -p "$PWD/../tmp/aud013"
miri=(cargo +nightly-2026-11-13 miri test --locked --target "$target" -p mnemocode --lib)
listed() {
  "${miri[@]}" -- --list 2> /dev/null | sed -n 's/: test$//p' | grep -E '^(repair::|backup::record|forms::)' || true
}
mapfile -t tests < <(listed)
if [ "${#tests[@]}" -eq 0 ]; then
  echo "no test selected"
  exit 2
fi
undefined=0
passed=0
unsupported=0
failed=0
for test in "${tests[@]}"; do
  "${miri[@]}" -- --exact "$test" > "$log" 2>&1 || true
  if grep -q "Undefined Behavior" "$log"; then
    echo "$test: UNDEFINED-BEHAVIOUR"
    ((undefined += 1))
  elif grep -q "test result: ok. 1 passed" "$log"; then
    echo "$test: passed"
    ((passed += 1))
  elif grep -q "unsupported operation" "$log"; then
    printf '%s: unsupported: ' "$test"
    grep -m1 -o 'unsupported operation: [^.]*' "$log" || echo
    ((unsupported += 1))
  else
    echo "$test: failed"
    tail -20 "$log"
    ((failed += 1))
  fi
done
echo "target=$target flags=$MIRIFLAGS tests=${#tests[@]} passed=$passed unsupported=$unsupported failed=$failed undefined=$undefined"
[ "$undefined" -eq 0 ]
