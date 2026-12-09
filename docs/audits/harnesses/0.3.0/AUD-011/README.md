# AUD-011 harnesses

The scripts that produced the local evidence of [AUD-011](../../../0.3.0.md#aud-011), a full audit (workspace audit guide, version 2) of MnemoCode at commit `10d1e318e4bd2da8c3d4eabebfcca9e36ebcc967` and of its remediation commit. Run them from any folder inside the repository; each writes into `docs/audits/AUD-011-evidence/`, which Git ignores.

| Script | What it does | Expected result |
| --- | --- | --- |
| `evidence.sh NAME [ENV=VALUE ...] -- COMMAND ...` | Runs the command from the repository root and keeps `NAME.log` and `NAME.command.json` (command, environment, UTC start and end, exit code, log SHA-256). | The command's own exit code. |
| `environment.sh` | Prints the tool versions and system facts the report records. | Exit 0. |
| `miri-each.sh` | Runs Miri (`nightly-2026-11-13`, `-Zmiri-strict-provenance`) on each library unit test of the repair words, the record and the forms by itself, so that a test Miri cannot run leaves the others to run. | One line per test: `passed`, `unsupported: ...` (a system call of the secret memory) or `UNDEFINED-BEHAVIOR`; no `UNDEFINED-BEHAVIOR` line. |
| `cargo run --offline --manifest-path docs/audits/harnesses/0.3.0/AUD-011/Cargo.toml --bin validate` | Validates the report's JSON against the workspace schema and its Rust profile, refuses duplicate keys, checks that every finding ID appears in both records and that neither names a machine-local path. | `report-validation.json` with `"valid": true`; exit 0. |

The workspace's heavy jobs run under `run-capped`, as the audit's did:

```sh
run-capped --time 150m -- docs/audits/harnesses/0.3.0/AUD-011/evidence.sh xtask-check -- cargo xtask check
run-capped --time 45m -- docs/audits/harnesses/0.3.0/AUD-011/evidence.sh miri-each -- docs/audits/harnesses/0.3.0/AUD-011/miri-each.sh
run-capped --time 10m -- cargo run --offline --manifest-path docs/audits/harnesses/0.3.0/AUD-011/Cargo.toml --bin validate
```

The fuzz targets of the remediation live in the repository's own `fuzz/`; the audit ran each for 30 seconds:

```sh
cargo +nightly-2026-11-13 fetch --locked --manifest-path fuzz/Cargo.toml
cargo +nightly-2026-11-13 fuzz run --fuzz-dir fuzz text -- -max_total_time=30
```

`validate` reads the report as it was filed, `AUD-011-2026-11-26.json` and `.md` in `docs/audits/`; it now stands in [0.3.0.md](../../../0.3.0.md#aud-011), and the tag `audits/0.3.0` holds the files as filed: `git show audits/0.3.0:docs/audits/AUD-011-2026-11-26.json > docs/audits/AUD-011-2026-11-26.json`, and the same for the `.md`.

Inputs: none beyond the repository; the RustSec database is the local copy in `$CARGO_HOME/advisory-db`, and Miri needs the `miri` component of `nightly-2026-11-13`.
