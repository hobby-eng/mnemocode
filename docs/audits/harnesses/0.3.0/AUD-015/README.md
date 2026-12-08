# AUD-015 V2 audit harness

This Rust-only tool records the ordinary full-scope defensive V2 audit of
`55e8e8e28dae9b3278bbebedfff9b6277d352053` with the exact workspace
`FULL_AUDIT_GUIDE_V2.md`, section 17 and this repository's `TARGETS.md`.
It does not fix product code, mutate product locks or generate PDFs. The audited
commit may be a version candidate, but that does not make this a release-level
audit: `auditKind` is `ordinary` and `releasePhase` is `null`. Observed failures
of mandatory candidate CI still block a release; tagged/artifact acceptance is not claimed.

Build from the repository root with the documented workspace Cargo/Rustup homes,
one Cargo worker and an on-disk workspace target directory:

```sh
CARGO_TARGET_DIR=../tmp/mnemocode-aud015-target cargo build --locked --offline --manifest-path docs/audits/harnesses/0.3.0/AUD-015/Cargo.toml
../tmp/mnemocode-aud015-target/debug/aud015-evidence capture
../tmp/mnemocode-aud015-target/debug/aud015-evidence run LABEL COMMAND ARGUMENTS
../tmp/mnemocode-aud015-target/debug/aud015-evidence report
```

`capture` refuses another HEAD, and a tracked file that differs from the commit in the
index or on disk, before and after it reads them, and freezes tracked hashes, exact Git tree
fingerprints, V2 procedure identities and all 40 check assignments; the report names the
untracked paths it found, where it said a clean tree until 2026-12-07 (AUD-016-BLD003). Since
2026-12-08 each hash is that of the commit's blob, read through `git cat-file`, and HEAD is
read again after the files, so that a checkout moved to another clean commit meanwhile is
refused (AUD-017-BLD005); the hashes of the issued report were read from the working tree. Since
2026-12-08 `source` also reads each file of its lexical unsafe and public inventories from the
commit's blob, and `run` records a digest of HEAD, `git status` and `git diff --binary HEAD` just
before and after its command, with `boundToSnapshot` true only where HEAD is the commit, no
tracked file differs from it and the digest did not change; untracked files are named by the
status, not hashed. The receipts of the issued report have neither (AUD-018 review of
AUD-017-BLD005). `run` refuses
existing evidence labels, captures original stdout/stderr and the actual exit
status, and samples whole-machine memory and relevant temperatures every two
seconds. Heavy commands additionally use the existing `run-capped`, with per-command
`CPU_HOT=90 CPU_COOL=85 ACPI_HOT=90 ACPI_COOL=85`; memory admission follows
current CORE-53. A timeout during thermal pause is incomplete, not a product failure.

Only the commands explicitly admitted in local `AUD-015-evidence/preflight.json`
are run. Blanket workspace tests, `xtask check`, `features`, all rendering galleries,
full CLI self-test, executable smoke, PDF-capable fuzz replays, the undefined
allocator scan and the lockfile-mutating negative controls are not replayed.
No historical run is counted as a new run. New PDF files and in-memory PDF renders
were reported as zero without a list of what the commands wrote; since 2026-12-08 the
receipts record them as not measured (`pdfGenerated: null`, AUD-017-BLD005), and the round's
`pdfWork` and its Markdown say so too: the validator takes a count no receipt measured as
unknown, never as zero. The issued AUD-015 round, written before, says zero.

`report` consumes the frozen baseline/version pair, adjudicated findings and source
review and appends AUD-015 to the version's report pair. Older rounds remain
semantically unchanged; final acceptance/validation is separate. All times are UTC.
Local original evidence stays ignored; only reports and this harness are intended
as audit deliverables. No branch, worktree, signing, release or CI dispatch is made.
