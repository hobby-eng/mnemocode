#!/usr/bin/env bash
# asan.sh: the library packages' tests under AddressSanitizer (nightly-2026-11-13, std rebuilt with
# the sanitizer), in their own target folder tmp/aud013/target-asan, so that the gate's builds stay.
# ASAN_OPTIONS comes from the caller; the exit code is cargo's.
set -euo pipefail
cd -- "${0%/*}"
root="$(git rev-parse --show-toplevel)"
cd -- "$root"
export CARGO_TARGET_DIR="$root/../tmp/aud013/target-asan"
export RUSTFLAGS="-Zsanitizer=address"
export RUSTDOCFLAGS="-Zsanitizer=address"
cargo +nightly-2026-11-13 test --locked -Zbuild-std --target x86_64-unknown-linux-gnu \
  -p mnemocode -p mnemocode-cards -p mnemocode-embroidery --all-features --lib --tests
