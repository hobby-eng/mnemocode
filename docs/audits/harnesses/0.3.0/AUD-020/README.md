# AUD-020 verification entry points

[The pre-tag report](../../../0.3.0.md#aud-020) covers the signed candidate
61bd8cd163ca1cd64a1f09dda40dac3da1c53b24. The retained evidence includes
the tracked source inventory, exact CI logs and test counts, release and
advisory receipts, independent review ledgers, and procedure hashes.

The five source-word regressions are the repository's existing Unix tests
in `crates/mnemocode-cli/tests/source_words.rs`. They can be selected with
`cargo test --release --locked -p mnemocode-cli --test source_words`.
The optimized library receipts select `--lib` for `mnemocode` and
`mnemocode-embroidery`. `cargo xtask verify-executable` covers a separate
locally linked binary with public working data and one PDF. The hosted
profile evidence belongs to [CI run 48067157821](https://github.com/hobby-eng/mnemocode/actions/runs/48067157821).

The metadata decision uses committed `Cargo.toml` and the presence of the
intended release note file, as in the tag-only check in
`.github/workflows/release.yml`. No tag action is needed to evaluate
those inputs. Fuzz, browser host, non-host distribution and tagged
artifact evidence are tracked separately in the audit matrix.
