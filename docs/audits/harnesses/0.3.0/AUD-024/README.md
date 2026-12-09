# AUD-024 verification entry points

[The audit](../../../0.3.0.md#aud-024) covers signed source
c0c954e7a9b793497813ed07d807eaf6546c84e5 and
[CI run 48177058969](https://github.com/hobby-eng/mnemocode/actions/runs/48177058969).
The test data in these existing suites is public. Run the commands from
the project checkout with the pinned Rust toolchain.

```sh
cargo test --release --locked --workspace --lib
cargo test --release --locked -p mnemocode --test ts_shares
cargo test --release --locked -p mnemocode-cards --test exports the_table_at_the_end_of_a_pdf_says_where_each_object_lies
cargo test --release --locked -p mnemocode-cli --test stitch_terminal the_menu_s_decode_reads_the_phrase_from_a_pattern_s_pdf
```

The library run covers the exact file-count boundary, PDF sink state
and parent isolation state. The three focused integration commands have
separate test summaries. The PDF tests generate a small number of files
and inspect xref positions and ordinary recovery read-back.

The earlier [mixed-group fixture](../AUD-023/README.md) remains useful
for the byte-identical split and restore paths. The local evidence hash
index binds original runtime logs and commit metadata under
`docs/audits/AUD-024-evidence/`.
