#!/usr/bin/env bash
# Tool versions and system facts of the audit machine (run through run-capped --light).
set -euo pipefail
. /etc/os-release
first_line() {
  "$@" 2>&1 | head -1
}
echo "uname: $(uname -srvmo)"
echo "os: $PRETTY_NAME"
echo "glibc: $(ldd --version | head -1)"
rustc -Vv
cargo -V
rustup toolchain list
echo "nightly: $(rustc +nightly-2026-11-13 -V)"
for tool in audit deny fuzz llvm-cov semver-checks; do
  echo "cargo $tool: $(first_line cargo $tool --version)"
done
echo "miri: $(first_line cargo +nightly-2026-11-13 miri --version)"
echo "wasm-bindgen: $(first_line wasm-bindgen --version)"
echo "dprint: $(first_line $DPRINT --version)"
echo "yama ptrace_scope: $(cat /proc/sys/kernel/yama/ptrace_scope)"
echo "lsm: $(cat /sys/kernel/security/lsm)"
echo "page size: $(getconf PAGESIZE)"
echo "memlock: $(ulimit -l)"
echo "cpus: $(nproc)"
free -m | head -2
