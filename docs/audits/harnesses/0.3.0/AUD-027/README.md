# AUD-027 verification entry points

[The audit](../../../0.3.0.md#aud-027) covers
23fa530867e96562fd201aa3b9d78528199e8b71 and
[CI run 48207389926](https://github.com/hobby-eng/mnemocode/actions/runs/48207389926).
Run commands from the project checkout with its pinned toolchain. Only public
vectors and the public twelve-word test phrase are used.

```sh
cargo test --release --locked --workspace --lib
cargo test --release --locked -p mnemocode --test ts_shares
cargo test --release --locked -p mnemocode-wasm --all-features
cargo test --release --locked -p mnemocode-cards --test exports the_table_at_the_end_of_a_pdf_says_where_each_object_lies
cargo test --release --locked -p mnemocode-cli --test stitch_terminal the_menu_s_decode_reads_the_phrase_from_a_pattern_s_pdf
cargo xtask wasm build test/probe
cargo xtask wasm verify
cargo xtask release build x86_64-unknown-linux-gnu
cargo xtask verify-executable dist/release/mnemocode-0.2.0-linux-x64
```

The threshold-one probe creates a one-of-one set, marks one UR payload pair,
observes the joint `NoDigest` assessment and then repairs the same share through
its own CRC. The mismatch between that successful primitive and the export path
is AUD-027-FUN001.

```sh
cargo run --locked --manifest-path docs/audits/harnesses/0.3.0/AUD-027/threshold-one/Cargo.toml
```

Expected output:

```text
Joint assessment: NoDigest
Per-share CRC repair: 1 share repaired
```

The fuzz targets run for 30 seconds each, with public corpus inputs and separate
artifact directories. For example:

```sh
cargo +nightly-2026-11-13 fuzz run --fuzz-dir fuzz --target x86_64-unknown-linux-gnu shares -- -max_total_time=30
cargo +nightly-2026-11-13 fuzz run --fuzz-dir fuzz --target x86_64-unknown-linux-gnu joint -- -max_total_time=30
```

The local evidence retains every command receipt, including initial harness
mistakes, resource stops and the focused rerun. It also records the unexecuted
release-only canonical, long-fuzz and browser acceptance work.
