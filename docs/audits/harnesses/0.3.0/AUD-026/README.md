# AUD-026 verification entry points

[The audit](../../../0.3.0.md#aud-026) covers
d5300c8e4377532a80dee5bd30fa1d2fdc33ccc2 and
[CI run 48186581492](https://github.com/hobby-eng/mnemocode/actions/runs/48186581492).
Run the commands from the project checkout with its pinned toolchain.
The existing suites use public inputs.

```sh
cargo test --release --locked --workspace --lib
cargo test --release --locked -p mnemocode --test ts_shares
cargo test --release --locked -p mnemocode-cards --test exports the_table_at_the_end_of_a_pdf_says_where_each_object_lies
cargo test --release --locked -p mnemocode-cli --test stitch_terminal the_menu_s_decode_reads_the_phrase_from_a_pattern_s_pdf
```

The workspace tests cover GF(2) buffer capacity, the PDF private payload
boundary, the card collector's incomplete outcome, the directory path
bound and PDF output state. The focused tests check separate TS parity,
xref and terminal read-back behavior. Successful commands exit zero.
The [earlier mixed-group harness](../AUD-023/README.md) exercises the
retained split and restoration paths at all five entropy widths.

The local evidence under `docs/audits/AUD-026-evidence/` retains the exact
receipts and their source stamps. It also records the limitations of
acceptance after an I/O failure and in a real browser.
