# Audit index

Audits of the Rust MnemoCode, numbered in this repository. The audits of the TypeScript version,
AUD-001 to AUD-038, stay with it in [mnemocode_typescript](https://github.com/hobby-eng/mnemocode_typescript/tree/main/docs/audits).

Each version has one record: a Markdown file with every audit of the version in order, the
register of every finding with its last disposition, and each audit's report, and beside it a
JSON file with the same audits and register. The harnesses that made an audit's evidence stay
beside the records, each audit's in a folder of its own.

| Version | Audits | Record | Result |
| ------- | ------ | ------ | ------ |
| 0.2.0 | [AUD-001](0.2.0.md#aud-001), [AUD-007](0.2.0.md#aud-007), [AUD-008](0.2.0.md#aud-008), [AUD-009](0.2.0.md#aud-009) and [AUD-010](0.2.0.md#aud-010), 2026-11-02 to 2026-11-18 | [0.2.0.md](0.2.0.md), [JSON](0.2.0.json) | Released. 73 findings: 66 verified, 5 fixed, 1 deferred, 1 accepted; the fixes after AUD-010 are in `f371180`, which 0.2.0 contains. |
| 0.3.0 | [AUD-011](0.3.0.md#aud-011) to [AUD-015](0.3.0.md#aud-015), 2026-11-26 to 2026-12-02 | [0.3.0.md](0.3.0.md), [JSON](0.3.0.json) | Not released. AUD-013 FAIL and AUD-014 INCOMPLETE retain their original scope. AUD-015 FAIL: the exact-candidate Windows DLL gate, Windows Startup assertions and both macOS card-save suites fail; five Medium and two Low evidence/build/documentation findings remain open. |

A report's own verdict describes the snapshot it reviewed; each record's register gives every
finding's last disposition.
