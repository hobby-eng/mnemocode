#!/usr/bin/env bash
# clippy-targets.sh: Clippy, warnings refused, for the release-matrix targets that `cargo xtask
# check` does not lint: Linux ARM64, Windows MSVC and Intel macOS. Exits 1 when one fails.
set -euo pipefail
cd -- "${0%/*}"
cd -- "$(git rev-parse --show-toplevel)"
failed=0
for target in aarch64-unknown-linux-gnu x86_64-pc-windows-msvc x86_64-apple-darwin; do
  if cargo clippy --locked --workspace --all-targets --target "$target" -- -D warnings; then
    echo "passed: clippy $target"
  else
    echo "FAILED: clippy $target"
    failed=1
  fi
done
exit "$failed"
