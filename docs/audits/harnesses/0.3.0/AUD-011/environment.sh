#!/usr/bin/env bash
# Tool versions and system facts of the audit machine.
set -euo pipefail
. /etc/os-release
echo "uname: $(uname -a)"
echo "os: $PRETTY_NAME"
rustc -Vv
cargo -V
rustup -V 2> /dev/null | head -1
rustup toolchain list
echo "nightly: $(rustup run nightly-2026-11-13 rustc -V 2>&1 | head -1)"
for tool in audit deny fuzz llvm-cov semver-checks; do
  echo "cargo $tool: $(cargo $tool --version 2>&1 | head -1)"
done
echo "miri: $(cargo +nightly-2026-11-13 miri --version 2>&1 | head -1)"
echo "wasm-bindgen: $(wasm-bindgen --version 2>&1)"
echo "node: $(node --version 2>&1)"
echo "dprint: $(dprint --version 2>&1)"
echo "yama ptrace_scope: $(cat /proc/sys/kernel/yama/ptrace_scope)"
echo "lsm: $(cat /sys/kernel/security/lsm 2> /dev/null || true)"
echo "page size: $(getconf PAGESIZE)"
echo "cpus: $(nproc)"
free -g | head -2
