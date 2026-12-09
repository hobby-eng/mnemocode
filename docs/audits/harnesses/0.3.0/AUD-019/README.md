# AUD-019 verification commands

The audit reviewed commit `a37149345da3fd9d2860289b28ee955bd12aecce` with Rust 1.100.1,
wasm-bindgen 0.2.129 and the pinned dprint plugins. Run the commands from the repository root
with the workspace toolchain, the existing resource limits and public fixtures only.
Use the [target matrix](../../../TARGETS.md) for native Windows, Linux and macOS jobs.

```sh
git rev-parse HEAD 'HEAD^{tree}'
git verify-commit HEAD
cargo xtask check
cargo test --release --locked -p mnemocode --lib
cargo audit --no-fetch --stale --deny warnings --file Cargo.lock
cargo audit --no-fetch --stale --deny warnings --file fuzz/Cargo.lock
cargo audit --no-fetch --stale --deny warnings --file examples/library-consumer/Cargo.lock
cargo deny --frozen --all-features --manifest-path Cargo.toml check --show-stats advisories bans sources
cargo deny --frozen --all-features --manifest-path fuzz/Cargo.toml check --show-stats advisories bans sources
cargo deny --frozen --all-features --manifest-path examples/library-consumer/Cargo.toml check --show-stats advisories bans sources
```

The normal successful command exit is zero. The advisory commands require a locally
available database. The audit used advisory database revision
`3fb8d8a3cefedbe6f98a6ecea0b2af55080e800b`. The signature check requires the public
release signer in the local allowed-signers file.

The optimized audit sample is the core library. The candidate's hosted debug suite
supplies the broader renderer and command evidence.

For the portable Miri cases, use the existing nightly and Miri sysroot.

```sh
MIRIFLAGS="-Zmiri-strict-provenance -Zmiri-tree-borrows" \
  cargo +nightly-2026-11-13 miri test --locked -p mnemocode --lib forms::detection::tests
```

Broader form and repair filters can reach the protected-allocation host call
`getrlimit`, which this Miri build reports as unsupported. The hosted native test
suites cover their normal allocations independently.

For fuzz verification, use cargo-fuzz 0.13.2 and build before starting the timed run.
Set `AUDIT_CORPUS` to an existing ignored directory containing only public input,
or an empty ignored directory. Run separately for each manifest target. Keep each local
run within 30 seconds.

```sh
cargo +nightly-2026-11-13 fetch --locked --manifest-path fuzz/Cargo.toml
cargo +nightly-2026-11-13 fuzz build --fuzz-dir fuzz --target x86_64-unknown-linux-gnu
timeout -k 1s 29s fuzz/target/x86_64-unknown-linux-gnu/release/text \
  -max_total_time=27 -artifact_prefix="$AUDIT_CORPUS/" "$AUDIT_CORPUS"
git diff --exit-code -- Cargo.lock fuzz/Cargo.lock examples/library-consumer/Cargo.lock
```

A completed libFuzzer run ends with an execution count and status zero. The audit
report distinguishes successful runs from incomplete builds and timed or refused local
attempts. The report’s local evidence directory contains exact command receipts and
logs. These verification commands use existing test and fuzz entry points.
