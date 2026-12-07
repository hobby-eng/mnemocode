#!/usr/bin/env bash
# negative-controls.sh: checks that the gate's steps refuse a broken fuzz lockfile, and only reads
# the tracked one (AUD-015-BLD003): a bc-crypto from crates.io through the code-rules test on
# lockfiles it makes itself, and a stale entry through cargo fetch --locked on a copy in a folder of
# this run's own (Cargo's resolver.lockfile-path). Runs at the same time, killed runs included,
# leave fuzz/Cargo.lock as it was; each run checks its hash at the end. Exits 1 when a control is
# not refused or the tracked lockfile changed.
set -euo pipefail
cd -- "${0%/*}"
cd -- "$(git rev-parse --show-toplevel)"
before="$(sha256sum fuzz/Cargo.lock)"
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT
failed=0
# 1. bc-crypto with a registry source.
if cargo test --locked -p xtask a_lockfile_takes_bc_crypto_only_as_the_stand_in > "$scratch/out" 2>&1 &&
  grep -q 'test result: ok. 1 passed' "$scratch/out"; then
  echo "refused: code-rules refuses a registry bc-crypto in a lockfile"
else
  echo "FAILED: the code-rules test of a registry bc-crypto did not pass"
  cat "$scratch/out"
  failed=1
fi
# 2. A stale entry, in a copy: the library's dependency on secret-protection-core left out.
cp fuzz/Cargo.lock "$scratch/Cargo.lock"
sed -i '/^name = "mnemocode"$/,/^$/{/^ "secret-protection-core",$/d}' "$scratch/Cargo.lock"
if cmp -s fuzz/Cargo.lock "$scratch/Cargo.lock"; then
  echo "control 2 not applied"
  failed=1
elif cargo fetch --locked --manifest-path fuzz/Cargo.toml \
  --config "resolver.lockfile-path=\"$scratch/Cargo.lock\"" > "$scratch/out" 2>&1 ||
  ! grep -q 'because --locked was passed' "$scratch/out"; then
  echo "FAILED: cargo fetch --locked did not refuse the stale copy of fuzz/Cargo.lock"
  failed=1
else
  echo "refused: cargo fetch --locked refuses a stale copy of fuzz/Cargo.lock:"
  grep 'because --locked was passed' "$scratch/out"
fi
if [ "$(sha256sum fuzz/Cargo.lock)" != "$before" ]; then
  echo "fuzz/Cargo.lock changed during the run"
  exit 1
fi
echo "fuzz/Cargo.lock untouched"
exit "$failed"
