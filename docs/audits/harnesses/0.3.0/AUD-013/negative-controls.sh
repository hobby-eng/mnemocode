#!/usr/bin/env bash
# negative-controls.sh: breaks fuzz/Cargo.lock in two ways and checks that the gate's steps refuse
# each: a bc-crypto taken from crates.io (code-rules, deps part) and a stale entry (cargo fetch
# --locked). It runs only on a lockfile with no change beside the commit, one run at a time (flock),
# and writes the committed file back on every exit, a signal's too; after a kill,
# `git checkout -- fuzz/Cargo.lock` does. Exits 1 when a control is not refused or the file differs.
set -euo pipefail
cd -- "${0%/*}"
cd -- "$(git rev-parse --show-toplevel)"
if ! git diff --quiet HEAD -- fuzz/Cargo.lock; then
  echo "fuzz/Cargo.lock differs from the commit: commit or set aside that change first"
  exit 1
fi
exec 9> "$(git rev-parse --git-dir)/negative-controls.lock"
if ! flock -n 9; then
  echo "another run of negative-controls.sh is in progress"
  exit 1
fi
out="$(mktemp)"
restore() {
  git show HEAD:fuzz/Cargo.lock > fuzz/Cargo.lock
}
trap 'restore; rm -f "$out"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
failed=0
# 1. bc-crypto with a registry source.
sed -i '/^name = "bc-crypto"$/{n;s/^version = "0.14.0"$/version = "0.14.0"\nsource = "registry+https:\/\/github.com\/rust-lang\/crates.io-index"/}' fuzz/Cargo.lock
if git diff --quiet HEAD -- fuzz/Cargo.lock; then
  echo "control 1 not applied"
  failed=1
elif cargo xtask code-rules > "$out" 2>&1 || ! grep -q 'fuzz/Cargo.lock.*bc-crypto' "$out"; then
  echo "FAILED: code-rules did not refuse the registry bc-crypto in fuzz/Cargo.lock"
  failed=1
else
  echo "refused: code-rules refuses a registry bc-crypto in fuzz/Cargo.lock:"
  grep 'fuzz/Cargo.lock.*bc-crypto' "$out"
fi
restore
# 2. A stale entry: the library's dependency on secret-protection-core left out.
sed -i '/^name = "mnemocode"$/,/^$/{/^ "secret-protection-core",$/d}' fuzz/Cargo.lock
if git diff --quiet HEAD -- fuzz/Cargo.lock; then
  echo "control 2 not applied"
  failed=1
elif cargo fetch --locked --manifest-path fuzz/Cargo.toml > "$out" 2>&1 || ! grep -q 'because --locked was passed' "$out"; then
  echo "FAILED: cargo fetch --locked did not refuse the stale fuzz/Cargo.lock"
  failed=1
else
  echo "refused: cargo fetch --locked refuses a stale fuzz/Cargo.lock:"
  grep 'because --locked was passed' "$out"
fi
restore
if ! git diff --quiet HEAD -- fuzz/Cargo.lock; then
  echo "fuzz/Cargo.lock did not come back"
  exit 1
fi
echo "fuzz/Cargo.lock restored"
exit "$failed"
