# AUD-012 harness

The [AUD-012](../../../0.3.0.md#aud-012) layout probe checks the written-backup verifier and the reader of MnemoCode candidate `c15c9645d0025bbac050272841af8456ddb10a66`. Its only fixture is the first direct example in [the public repair-word vectors](../../../../../vectors/repair-words-v1.json).

From the repository root with the workspace's pinned Rust toolchain, build the library and the standalone probe. Use the workspace resource limits for the build.

```sh
cargo build --locked --offline -p mnemocode --lib
mkdir -p docs/audits/AUD-012-evidence
rustc --edition 2024 -D warnings docs/audits/harnesses/0.3.0/AUD-012/repair_layout.rs \
  --extern mnemocode=target/debug/libmnemocode.rlib \
  -L dependency=target/debug/deps -o docs/audits/AUD-012-evidence/repair-layout
docs/audits/AUD-012-evidence/repair-layout
```

An exit of 0 means the valid control passed, both readers rejected the malformed examples, and the public serializer rejected the invalid layout. The reviewed candidate exits 1 because two invalid headers falsely pass the verifier and serialization admits an unsupported word count. The audit repeated the same probe with two hash-recorded local debug rlibs. The exact artifact names and command records are retained under the ignored evidence directory.
