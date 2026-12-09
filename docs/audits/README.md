# Audit index

Audits of the Rust MnemoCode, numbered in this repository. The audits of the TypeScript version,
AUD-001 to AUD-038, stay with it in [mnemocode_typescript](https://github.com/hobby-eng/mnemocode_typescript/tree/main/docs/audits).

One record per version holds every audit of that version: the audits in order, the register of every finding with its last disposition, and each audit's report. Each record has a JSON twin in [json](json/), and the scripts the audits ran are in [harnesses](harnesses/), by version and audit. Each audit's own evidence (`AUD-NNN-evidence/`) stays local and is not committed.

Reports keep the paths of the day they were written: an `AUD-NNN-<date>.md` report and its JSON are now a section of its version's record and a round of its JSON, `<version>.json` is now `json/<version>.json`, and `AUD-NNN-harnesses/` is now `harnesses/<version>/AUD-NNN/`.

| Audit | Version | Completed (UTC) | Reviewed commit | Audit verdict | Findings now |
| --- | --- | --- | --- | --- | --- |
| [AUD-001](0.2.0.md#aud-001) | [0.2.0](0.2.0.md) | 2026-11-02 | `b677647` | NOT RECORDED | 14 fixed and verified, 1 deferred |
| [AUD-002](0.2.0.md#aud-002) | [0.2.0](0.2.0.md) | 2026-11-06 | `b22affc` | NOT RECORDED | All 5 fixed, by its own report |
| [AUD-003](0.2.0.md#aud-003) | [0.2.0](0.2.0.md) | 2026-11-06 | `b22affc` | NOT RECORDED | All 7 fixed, by its own report |
| [AUD-004](0.2.0.md#aud-004) | [0.2.0](0.2.0.md) | 2026-11-07 | `b22affc` | NOT RECORDED | All 3 fixed, by its own report |
| [AUD-005](0.2.0.md#aud-005) | [0.2.0](0.2.0.md) | 2026-11-09 | `b22affc` | NOT RECORDED | 24 of 25 verified, 1 fixed, by its own report |
| [AUD-006](0.2.0.md#aud-006) | [0.2.0](0.2.0.md) | 2026-11-09 | `b22affc` | NOT RECORDED | All 11 verified, by its own report |
| [AUD-007](0.2.0.md#aud-007) | [0.2.0](0.2.0.md) | 2026-11-16 | `4760919` | HOLD | 19 fixed (17 verified), 1 accepted |
| [AUD-008](0.2.0.md#aud-008) | [0.2.0](0.2.0.md) | 2026-11-17 | `19addd5` | HOLD | All 34 fixed; 32 verified |
| [AUD-009](0.2.0.md#aud-009) | [0.2.0](0.2.0.md) | 2026-11-17 | `19addd5` | HOLD | All 4 fixed; 3 verified |
| [AUD-010](0.2.0.md#aud-010) | [0.2.0](0.2.0.md) | 2026-11-18 | `19addd5` | HOLD | No findings |
| [AUD-011](0.3.0.md#aud-011) | [0.3.0](0.3.0.md) | 2026-11-26 | `10d1e31` | INCOMPLETE | 20 verified, 10 fixed, 1 deferred |
| [AUD-012](0.3.0.md#aud-012) | [0.3.0](0.3.0.md) | 2026-11-26 | `c15c964` | FAIL | 7 verified, 13 fixed |
| [AUD-013](0.3.0.md#aud-013) | [0.3.0](0.3.0.md) | 2026-12-02 | `ab36967` | FAIL | 12 verified, 8 fixed |
| [AUD-014](0.3.0.md#aud-014) | [0.3.0](0.3.0.md) | 2026-12-02 | `135b265` | INCOMPLETE | 1 verified |
| [AUD-015](0.3.0.md#aud-015) | [0.3.0](0.3.0.md) | 2026-12-02 | `55e8e8e` | FAIL | 5 verified, 2 fixed |
| [AUD-016](0.3.0.md#aud-016) | [0.3.0](0.3.0.md) | 2026-12-07 | `3d6a9c6` | FAIL | 10 verified, 2 fixed |
| [AUD-017](0.3.0.md#aud-017) | [0.3.0](0.3.0.md) | 2026-12-08 | `dfd2bcc` | FAIL | 7 verified, 8 fixed, 3 open |
| [AUD-018](0.3.0.md#aud-018) | [0.3.0](0.3.0.md) | 2026-12-08 | `9b7b0cf` | FAIL | 11 new, 2 carried forward, 4 release-blocking |
| [AUD-019](0.3.0.md#aud-019) | [0.3.0](0.3.0.md) | 2026-12-08 | `a371493` | FAIL | 9 verified, 5 fixed |
| [AUD-020](0.3.0.md#aud-020) | [0.3.0](0.3.0.md) | 2026-12-08 | `61bd8cd` | FAIL | 7 verified, 2 fixed, 2 open (BLD001 blocks release) |
| [AUD-021](0.3.0.md#aud-021) | [0.3.0](0.3.0.md) | 2026-12-08 | `d045649` | FAIL | No findings of its own; AUD-020's taken up again |
| [AUD-022](0.3.0.md#aud-022) | [0.3.0](0.3.0.md) | 2026-12-08 | `2996363` | FAIL | 9 low, AUD-020-BLD001 remains release-blocking |
| [AUD-023](0.3.0.md#aud-023) | [0.3.0](0.3.0.md) | 2026-12-08 | `7ad26b8` | FAIL | 1 new medium, 5 new low. AUD-023-FUN001 and AUD-020-BLD001 block release. |
| [AUD-024](0.3.0.md#aud-024) | [0.3.0](0.3.0.md) | 2026-12-08 | `c0c954e` | FAIL | 2 new medium, 4 new low. AUD-024-FUN001, AUD-024-FUN002 and AUD-020-BLD001 block release. |
| [AUD-025](0.3.0.md#aud-025) | [0.3.0](0.3.0.md) | 2026-12-08 | `1c373e8` | FAIL | Ordinary V2. AUD-020-BLD001 and AUD-024-FUN001 remain release-blocking. AUD-024-FUN002 not executed. AUD-025-DOC001 is low. |
| [AUD-026](0.3.0.md#aud-026) | [0.3.0](0.3.0.md) | 2026-12-09 | `d5300c8` | FAIL | 1 new medium, 2 new low. AUD-026-FUN001 and AUD-020-BLD001 block release. |
| [AUD-027](0.3.0.md#aud-027) | [0.3.0](0.3.0.md) | 2026-12-09 | `23fa530` | FAIL | 2 verified, 2 fixed. AUD-020-BLD001 remains release-blocking. |

A report's own verdict describes the snapshot it reviewed; each record's register gives every finding's last disposition. 0.2.0 was released from `02c903c`; 0.3.0 is not released.
