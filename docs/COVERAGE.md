# Test coverage

The Linux x86-64 run of 0.3.0 on 2026-12-09 covered **71.05%** of the measured source lines of
MnemoCode's own crates (41,472 of 58,368). The libraries are covered as before; the command-line
program's figure is low because a command that reads a secret closes its own file access before it
ends, and then cannot write the counters of what it ran.

## Measurement

Rust 1.100.1 and cargo-llvm-cov 0.9.1 measured commit `66336237af8d9cda8193a3ffd088bafbf8a5b51d`
(tree `a69038c640bd4deed2676a65e8ea4b9a95085d3f`), before the release and one fix of how a refused
search of shares counts its combinations, with the tests of `cargo xtask check`:
`cargo test --locked --workspace --no-fail-fast`, then
`cargo test --locked -p mnemocode-wasm --all-features --no-fail-fast`, then the command-line tests
again with `MNEMOCODE_TEST_WORKER=1`. 552 profiles were merged.

The workspace run passed 857 tests and the worker run 260, with 14 and 5 marked ignored, and the
WebAssembly binding's run 16. One test failed in each of the workspace and worker runs,
`every_command_writes_what_ts_writes`, for the measurement alone: it compares what each command
writes on standard error byte for byte, and a command that could not write its profile adds the
profiler's message to it. It passes without the measurement, as in CI.

| Crate                  | Files | Covered lines | Measured lines | Coverage |
| ---------------------- | ----: | ------------: | -------------: | -------: |
| `mnemocode`            |   109 |        20,211 |         22,077 |   91.55% |
| `mnemocode-cards`      |    25 |         6,039 |          6,370 |   94.80% |
| `mnemocode-embroidery` |    16 |         4,062 |          4,473 |   90.81% |
| `mnemocode-cli`        |    81 |        10,293 |         21,264 |   48.41% |
| `mnemocode-wasm`       |    18 |           867 |          4,184 |   20.72% |
| Total                  |   249 |        41,472 |         58,368 |   71.05% |

The 0.2.0 run, before the program's protections came from secret-protection-core, covered 81.07%,
the command-line program 71.12% of its lines.

## Scope and exclusions

The percentage counts the lines of `crates/*/src` compiled for Linux x86-64. Test files are outside
it, and so are the vendored SSKR engine (`vendor/`), `shims/` and the maintainer tasks (`xtask/`).
Code for macOS and Windows is not compiled into this measurement; CI runs the workspace's tests on
both systems without measuring them.

A profile is written when a process ends. One written continuously, as 0.2.0's was, stays open for
the whole run, and the isolation stops a command that has a file open before its secret, so every
command that reads one would stop. A command that has isolated itself cannot write its profile at
its end, so what it ran after its isolation is not counted: most of the command-line program's
uncounted lines are of that kind. Measuring them is on the [roadmap](ROADMAP.md#test-coverage).

The WebAssembly binding's figure is low because a native test cannot cross into JavaScript: most of
its entries run only as WebAssembly, which `cargo xtask wasm verify` and its probe load in the wasmi
interpreter. This measurement does not count them, and no test runs the generated JavaScript glue
in a real browser.

## Reproduce on Linux

From the repository root, in bash, with the pinned toolchain:

```sh
export CARGO_TARGET_DIR="$PWD/target/coverage"
source <(cargo llvm-cov show-env --sh)
export LLVM_PROFILE_FILE="$CARGO_TARGET_DIR/mnemocode-%p.profraw"
cargo llvm-cov clean --workspace
cargo test --locked --workspace --no-fail-fast
cargo test --locked -p mnemocode-wasm --all-features --no-fail-fast
MNEMOCODE_TEST_WORKER=1 cargo test --locked -p mnemocode-cli --no-fail-fast
cargo llvm-cov report --ignore-filename-regex '(^|/)(vendor|shims|xtask)/' --summary-only
```

`%p` gives each process its own profile, written when the process ends.
