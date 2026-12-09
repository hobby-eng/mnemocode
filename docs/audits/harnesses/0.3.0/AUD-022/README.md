# AUD-022 verification entry points

[The pre-tag report](../../../0.3.0.md#aud-022) is bound to signed source
2996363600c5a79cbf2dc3e7f0cd4f06a13c3e0b. Its hosted evidence is
[CI run 48122370139](https://github.com/hobby-eng/mnemocode/actions/runs/48122370139).
Local logs, source inventory, receipt hashes and validated records are
retained in the ignored AUD-022-evidence directory.

The focused native checks use public checked-in fixtures. Run them
from the project checkout with the pinned workspace toolchain.

- cargo test --release --locked -p mnemocode --lib
- cargo test --release --locked -p mnemocode-embroidery --lib
- cargo test --release --locked -p mnemocode-cli --test source_words
- cargo +nightly-2026-11-13 test --locked --target x86_64-unknown-linux-gnu -p mnemocode --lib with RUSTFLAGS=-Zsanitizer=address
- cargo xtask verify-executable with the locally linked program and installed license companion. This creates one sample PDF.

The metadata result checks the committed workspace version and
nonempty v0.3.0 release notes. Both are mandatory on tag push and
both fail for the audited source. The Release workflow and browser
consumer apply to a versioned candidate, as detailed in the report.

## Maximum grouped split

The public fixture in groups.rs constructs sixteen groups of sixteen
shares and recovers the expected public entropy using a quorum from
three nonconsecutive groups. Its Cargo package uses the same locked
dependencies as the detached library consumer. From the checkout root,
prepare a manifest-only directory in the existing ignored audit evidence
and copy the consumer lockfile.

    evidence=docs/audits/AUD-022-evidence
    mkdir -p "$evidence/group-consumer"
    cp docs/audits/harnesses/0.3.0/AUD-022/group-consumer.toml "$evidence/group-consumer/Cargo.toml"
    cp examples/library-consumer/Cargo.lock "$evidence/group-consumer/Cargo.lock"
    cargo run --release --locked --manifest-path "$evidence/group-consumer/Cargo.toml"

The program exits zero after reporting 256 ordered shares and the
restored quorum. An assertion failure makes it exit nonzero.
