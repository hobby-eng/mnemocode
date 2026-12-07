# AUD-016 release-audit harness

This folder records the audit-only probes and report tools for MnemoCode AUD-016, reviewed commit `3d6a9c6091b1847e86a0c96489fda8a547377533`, release-candidate phase. The verdict is **FAIL** because the exact commit's mandatory RustSec run reports RUSTSEC-2026-0649 and RUSTSEC-2026-0650. The later correction `18dcfe4d782de20f24852213e1591c16462bd18a` passes the corrected RustSec checks; it does not change the original candidate's verdict.

## Inputs and boundaries

- Use the workspace checkout at the reviewed commit and the workspace's pinned Rust 1.100.1, nightly-2026-11-13, cargo-fuzz 0.13.2, cargo-audit 0.23.0, wasm-bindgen 0.2.129 and JSON Schema tools.
- Use only the public SSKR strings and public Unicode values embedded in the probe. No real recovery material is needed or permitted.
- Set `BIP_TOOLS_WORKSPACE` to the absolute workspace path. The tools write only below `tmp/mnemocode-aud-016/` there. Do not run them in a checkout used by another gate.
- The report assembler reads the local `snapshot.json`, `procedure-hashes.json`, command receipts and logs. The validator can check the retained report pair without local command logs; when receipts exist, their log hashes are checked too.
- Full command lines, UTC times, exit codes, resource samples and log hashes are in local `tmp/mnemocode-aud-016/evidence/`. That folder is local evidence, not a committed release input.

## Public API and parser probe

From the repository root after integration:

```sh
CARGO_TARGET_DIR=../tmp/mnemocode-aud-016/probe-target \
  cargo run --locked --manifest-path docs/audits/harnesses/0.3.0/AUD-016/probe/Cargo.toml
```

On the reviewed source the probe exits 0 after recording evidence of the defects: Unicode comma input reads but its places form is refused, U+0085 has the opposite mismatch, `places_within` panics on a zero-count unit, and `variants` panics on an empty places slice. The panic text is expected in this observational probe. A corrected regression test should instead assert typed/defined behavior and fail on either panic.

## Command recorder

`run_command.py` records a command's log, UTC start/end, exit code, log SHA-256 and whole-machine memory/thermal samples. Heavy commands must additionally use `run-capped` with `CPU_HOT=90 CPU_COOL=85 ACPI_HOT=90 ACPI_COOL=85`. Example:

```sh
export BIP_TOOLS_WORKSPACE=/home/user/Documents/bip_tools
python3 docs/audits/harnesses/0.3.0/AUD-016/run_command.py \
  --label rustsec-main --cwd "$BIP_TOOLS_WORKSPACE/mnemocode" -- \
  run-capped --mem 1G --time 3m -- cargo audit --no-fetch --deny warnings
```

For this historical snapshot the expected result is exit 1 with the two named advisories. The fuzz lock audit is expected to exit 0. Every fuzz target's exact recorded command is in its local `fuzz-TARGET.command.json`; each uses `-max_total_time=30`, an external corpus and an external artifact prefix. Nonfatal `slow-unit-*` files are not crash artifacts.

## Report assembly and validation

With the local evidence present:

```sh
python3 docs/audits/harnesses/0.3.0/AUD-016/build_report.py
python3 docs/audits/harnesses/0.3.0/AUD-016/validate_report.py
```

The assembler writes the standalone report and the updated version/index copies below `tmp/mnemocode-aud-016/reports/`. The validator returns nonzero on a schema violation, duplicate JSON key, changed older round, inconsistent finding disposition, invalid coverage/target outcome, missing report ID, privacy breach in the new section, or a receipt/log hash mismatch. A successful validation prints `"outcome": "passed"` while preserving the audit's product verdict `"verdict": "FAIL"`.

The tools do not modify production source, tests, fixtures, workflows, dependencies, branches, tags, releases or remote settings. They do not dispatch CI.
