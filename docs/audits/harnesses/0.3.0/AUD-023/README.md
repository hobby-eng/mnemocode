# AUD-023 verification entry points

[The audit](../../../0.3.0.md#aud-023) covers signed source
7ad26b843b253948fa684cec3ebe365a7513b021 and
[CI run 48165747832](https://github.com/hobby-eng/mnemocode/actions/runs/48165747832).
The report names the ordinary and optimized test scopes, toolchain,
release checks and artifact limits. Detailed local receipts and SHA-256
inventory reside in the ignored AUD-023-evidence directory.

The public fixture mixed_groups.rs covers all five BIP39 entropy lengths.
It restores the same mixed SSKR backup from a singleton, a digest-bearing
group, and the full set. It also exercises the complete and incomplete
keeping-note cases. From the project checkout with the pinned toolchain:

    evidence=docs/audits/AUD-023-evidence
    mkdir -p "$evidence/group-consumer"
    cp docs/audits/harnesses/0.3.0/AUD-023/group-consumer.toml "$evidence/group-consumer/Cargo.toml"
    cp examples/library-consumer/Cargo.lock "$evidence/group-consumer/Cargo.lock"
    cargo run --release --locked --manifest-path "$evidence/group-consumer/Cargo.toml"

A successful run reports five entropy lengths and exits zero. The
fixture uses the locked, detached consumer graph and does not create any
rendered file. The broader local optimized library check is
cargo test --release --locked --workspace --lib.
