# Audit index

Audits of the Rust MnemoCode, numbered in this repository. The audits of the TypeScript version,
AUD-001 to AUD-038, stay with it in [mnemocode_typescript](https://github.com/hobby-eng/mnemocode_typescript/tree/main/docs/audits). Each report has a Markdown and a JSON
record; the harnesses that made its evidence stay beside it.

| Report | Date | Scope | Result |
| ------ | ---- | ----- | ------ |
| [AUD-001](AUD-001-2026-11-02.md) | 2026-11-02 | Full scope of the port before 0.2.0, at `b677647`; fixes in `17da862` | No critical or high finding; 6 medium and 8 low verified fixed, 1 low deferred |
| [AUD-007](AUD-007-2026-11-16.md) | 2026-11-16 | 0.2.0 candidate at `4760919`, embroidery, QR, native and WASM release; fixes in `74b03e9`, coverage in `137cf8f` | Two release blockers; 17 findings verified fixed, 2 low fixed without their full check, 1 medium accepted. [JSON](AUD-007-2026-11-16.json) |
| [AUD-008](AUD-008-2026-11-17.md) | 2026-11-17 | 0.2.0 at `19addd5` plus recorded working-tree changes; recovery, file discovery, bindings, all current documentation and help | Hold: 34 new findings (12 medium, 22 low), 14 release blockers. Earlier DOC004 has a residual documentation gap. [JSON](AUD-008-2026-11-17.json) |
| [AUD-009](AUD-009-2026-11-17.md) | 2026-11-17 | AUD-008 remediation on `19addd5` plus working-tree diff `89b75c35` | 25 original findings verified, 5 source-fixed awaiting specific checks, 4 still open; 4 additional Low discovery/navigation defects. Current full source checks pass, but new binding acceptance remains incomplete. [JSON](AUD-009-2026-11-17.json) |
| [AUD-010](AUD-010-2026-11-18.md) | 2026-11-18 | AUD-009 fixes on `19addd5` plus working-tree diff `b181b946` | Seven of eight claimed fixes verified; Unicode export collision remains. Three older acceptance gaps remain. Fresh navigation checks pass; no full release acceptance. [JSON](AUD-010-2026-11-18.json) |
| [AUD-011](AUD-011-2026-11-26.md) | 2026-11-26 | Full scope after the switch to secret-protection-core, the Windows worker, repair words on reed-solomon-core and AppImages, at `10d1e31` | INCOMPLETE: 31 findings (2 high, 6 medium, 23 low), 29 fixed, 2 deferred; fixes in `571fd0b` to `c15c964` after nine CORE-53 reviews; the Linux gate, worker-mode suite, wasm probe, fuzz and Miri pass, Windows, macOS and Linux ARM64 runs wait for a push. [JSON](AUD-011-2026-11-26.json) |
| [AUD-012](AUD-012-2026-11-26.md) | 2026-11-26 | V2 ordinary audit of candidate `c15c964`, with prior report at `baab141` | FAIL. Written MNC2 verification can falsely report success. RustSec rejects two yanked verifier packages. 4 Medium and 16 Low findings. Foreign native and candidate browser verification remain pending. [JSON](AUD-012-2026-11-26.json) |
| [0.3.0](0.3.0.md) | 2026-12-02 | AUD-013 at `ab36967`, AUD-014 at `135b265`, and defensive V2 AUD-015 at `55e8e8e` | AUD-013 FAIL and AUD-014 INCOMPLETE retain their original scope. AUD-015 FAIL: the exact-candidate Windows DLL gate, Windows Startup assertions and both macOS card-save suites fail; five Medium and two Low evidence/build/documentation findings remain open. Fresh local core tests: 249 passed; release tests blocked by thermal pauses. Zero new PDFs; mass rendering and unsafe/mutating controls not replayed. Required matrix/dynamic/source-depth gaps remain explicit. [JSON](0.3.0.json) |

Current dispositions, fix identities and verification evidence are in the
[AUD-010 remediation register](AUD-010-2026-11-18.md#remediation-and-follow-up) and the
[remediation after AUD-010](AUD-010-2026-11-18.md#remediation-after-this-audit): the fixes are in
`f371180`, which 0.2.0 contains.
The current dispositions of AUD-011 and AUD-012 are in the
[0.3.0 findings register](0.3.0.md#findings-register).
Earlier report verdicts describe their original snapshots.
