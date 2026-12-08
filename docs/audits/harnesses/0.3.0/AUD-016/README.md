# AUD-016 release-audit harness

This folder records the audit-only probe of MnemoCode AUD-016, reviewed commit `3d6a9c6091b1847e86a0c96489fda8a547377533`, release-candidate phase. The verdict is **FAIL** because the exact commit's mandatory RustSec run reports RUSTSEC-2026-0649 and RUSTSEC-2026-0650. The later correction `18dcfe4d782de20f24852213e1591c16462bd18a` passes the corrected RustSec checks; it does not change the original candidate's verdict.

## Inputs and boundaries

- Use the workspace checkout at the reviewed commit and the workspace's pinned Rust 1.100.1, nightly-2026-11-13, cargo-fuzz 0.13.2, cargo-audit 0.23.0, wasm-bindgen 0.2.129 and JSON Schema tools.
- Use only the public SSKR strings and public Unicode values embedded in the probe. No real recovery material is needed or permitted.
- Full command lines, UTC times, exit codes, resource samples and log hashes are in local `tmp/mnemocode-aud-016/evidence/`. That folder is local evidence, not a committed release input.

## Public API and parser probe

From the repository root after integration:

```sh
CARGO_TARGET_DIR=../tmp/mnemocode-aud-016/probe-target \
  cargo run --locked --manifest-path docs/audits/harnesses/0.3.0/AUD-016/probe/Cargo.toml
```

On the reviewed source the probe exits 0 after recording evidence of the defects: Unicode comma input reads but its places form is refused, U+0085 has the opposite mismatch, `places_within` panics on a zero-count unit, and `variants` panics on an empty places slice. The panic text is expected in this observational probe. A corrected regression test should instead assert typed/defined behavior and fail on either panic.

On the fixed source the probe prints `true` for the comma read and the NEL refusal and `false` for the other four lines; the regression tests are in `crates/mnemocode`.

## Commands and report tools

The auditor recorded each command (log, UTC start and end, exit code, log SHA-256, whole-machine memory and thermal samples), assembled the report and validated it with three Python tools. They read only the local evidence below `tmp/mnemocode-aud-016/`, so they cannot run from a checkout alone, and the repository keeps no Python (TOOL-01). These bytes were in this folder up to commit `dfd2bccfbb1f437166c8994afa65e92364cab95b`, as the Git objects below. That commit is an ancestor of `main` while its history is not regrouped (`git merge-base --is-ancestor dfd2bcc main`); the tag `audits/0.3.0`, at `b149b6264b3dbccb0af47baf4f51d8b8e51aa34e`, does not hold it. The SHA-256 of each tool stands on its own, whatever ref holds the commit: a copy of the three lies beside the local evidence in `tmp/mnemocode-aud-016/repository-copies/`, and each copy or object can be checked against it.

| Tool | Git object | SHA-256 |
| --- | --- | --- |
| `run_command.py` | `2f0b1485371445353ca9c509f7c3a817c5645315` | `5c02acb6b1220ac7a869580f36d97f53afd85e749b868364fa03838577dac3a5` |
| `build_report.py` | `46fea8a1198882777c3a3bb6c5e6f08f7e5f5562` | `a06610eb3531d5ff6fc85078cfbd34d093cfdc6b457859fdae4d6708f5bdad05` |
| `validate_report.py` | `1f9bbfe771bdd4d0bf51076228b1256f977ee3f4` | `790c869de5af5cdc2aa80cad1c0f2ea5d4dcbea5662e596d3ede8f81abf0a6e9` |

To run them again, beside that local evidence: take each from the commit (`git show dfd2bcc:docs/audits/harnesses/0.3.0/AUD-016/<tool>.py`, or `git cat-file -p <Git object>`) or from the copies, check its SHA-256 (`sha256sum`), set `BIP_TOOLS_WORKSPACE` to the workspace, and run with Python 3 and the `jsonschema` and `referencing` packages: `run_command.py --label <label> --cwd <folder> -- <command>` for each command, then `build_report.py`, then `validate_report.py`, which exits non-zero on any failed check.

Heavy commands ran under `run-capped` with `CPU_HOT=90 CPU_COOL=85 ACPI_HOT=90 ACPI_COOL=85`. For this snapshot `cargo audit --no-fetch --deny warnings` exits 1 with the two named advisories and the fuzz lockfile's audit exits 0. Each fuzz target ran with `-max_total_time=30`, an external corpus and an external artifact prefix; nonfatal `slow-unit-*` files are not crash artifacts.

The validator checked the report pair against the shared schema, its Rust profile and the version schema, refused duplicate JSON keys (with a negative control), held the older rounds unchanged, and checked the findings against the register, the 40 coverage rows, the receipts' log hashes and the published text for local paths. It printed `"outcome": "passed"` beside the audit's verdict `"verdict": "FAIL"`.

The tools change no source, test, fixture, workflow, dependency, branch, tag, release or remote setting, and dispatch no CI.
