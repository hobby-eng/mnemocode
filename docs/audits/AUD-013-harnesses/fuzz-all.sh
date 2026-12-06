#!/usr/bin/env bash
# fuzz-all.sh SECONDS: each fuzz target of fuzz/ for SECONDS with nightly-2026-11-13 and cargo-fuzz
# 0.13.2, as release.yml runs them; then a minimized copy of its corpus in tmp/aud013/fuzz-cmin and
# the corpus sizes before and after. The lockfile is fetched with --locked first and checked
# unchanged at the end. Exits non-zero on a crash, a failed fetch or a changed lockfile.
set -euo pipefail
cd -- "${0%/*}"
cd -- "$(git rev-parse --show-toplevel)"
seconds="$1"
copies="$PWD/../tmp/aud013/fuzz-cmin"
fuzz=(cargo +nightly-2026-11-13 fuzz)
on=(--fuzz-dir fuzz --target x86_64-unknown-linux-gnu)
# Prints LABEL, the number of files in FOLDER, then "files".
count_files() {
  printf '%s ' "$1"
  find "$2" -type f | wc -l | tr -d '\n'
  printf ' files\n'
}
read -r before _ < <(sha256sum fuzz/Cargo.lock)
cargo +nightly-2026-11-13 fetch --locked --manifest-path fuzz/Cargo.toml
mapfile -t targets < <("${fuzz[@]}" list --fuzz-dir fuzz)
for target in "${targets[@]}"; do
  corpus="fuzz/corpus/$target"
  artifacts="fuzz/artifacts/$target"
  copy="$copies/$target"
  mkdir -p "$corpus"
  count_files "== $target: corpus before" "$corpus"
  "${fuzz[@]}" run "${on[@]}" "$target" -- -max_total_time="$seconds" 2>&1 | grep -E 'Done [0-9]+ runs|DONE|ERROR|panicked|SUMMARY|crash-' || true
  if [ -d "$artifacts" ] && find "$artifacts" -mindepth 1 -print -quit | grep -q .; then
    echo "artifacts left for $target"
    ls -l "$artifacts"
    exit 1
  fi
  count_files "== $target: corpus after" "$corpus"
  rm -rf "$copy"
  mkdir -p "$copy"
  cp -r "$corpus/." "$copy/"
  "${fuzz[@]}" cmin "${on[@]}" "$target" "$copy" > /dev/null 2>&1
  count_files "== $target: minimized copy" "$copy"
done
read -r after _ < <(sha256sum fuzz/Cargo.lock)
if [ "$before" != "$after" ]; then
  echo "fuzz/Cargo.lock changed"
  exit 1
fi
echo "fuzz/Cargo.lock unchanged: $after"
