# AUD-013 and AUD-014 harnesses

The scripts that produced the local evidence of [AUD-013](../../../0.3.0.md#aud-013), the release audit (workspace audit guide, version 2) of the MnemoCode 0.3.0 candidate at commit `ab369675d460f4e3b07f1d3493ad88c50e119044`, and of [AUD-014](../../../0.3.0.md#aud-014), the same checks on the candidate with AUD-013's fixes. Run them from any folder inside the repository. Each run of `evidence.sh` writes into `docs/audits/AUD-013-evidence/`, or into `docs/audits/AUD-014-evidence/` with `AUDIT=AUD-014` set; Git ignores both.

| Script | What it does | Expected result |
| --- | --- | --- |
| `evidence.sh NAME [ENV=VALUE ...] -- COMMAND ...` | Runs the command from the repository root and keeps `NAME.log` and `NAME.command.json`: the command, its environment, UTC start and end, exit code and the log's SHA-256. | The command's own exit code. |
| `environment.sh` | Prints the tool versions and system facts the record gives. `DPRINT` names the dprint executable. | Exit 0. |
| `clippy-targets.sh` | Clippy with warnings refused, all targets, on the three release-matrix targets that `cargo xtask check` does not lint: Linux ARM64, Windows MSVC and Intel macOS. | One `passed:` line per target; exit 0. |
| `miri-each.sh TARGET FLAGS` | Miri (`nightly-2026-11-13`) on each library unit test of the repair words, the record and the forms by itself, for TARGET with `MIRIFLAGS=FLAGS`, so that a test Miri cannot run leaves the others to run. | One line per test, `passed` or `unsupported: …` (a system call of the secret memory), then the counts; no `UNDEFINED-BEHAVIOUR`; exit 0. Exit 1 on undefined behaviour, 2 when no test is selected. |
| `asan.sh` | The library crates' tests under AddressSanitizer (`nightly-2026-11-13`, the standard library rebuilt with it), in their own target folder `../tmp/aud013/target-asan`. `ASAN_OPTIONS` comes from the caller. | `cargo test`'s exit code; 0 with no AddressSanitizer report. |
| `fuzz-all.sh SECONDS` | Every target of `fuzz/` for SECONDS with `nightly-2026-11-13` and cargo-fuzz 0.13.2, as `release.yml` runs them, after `cargo fetch --locked`; a minimized copy of each corpus in `../tmp/aud013/fuzz-cmin`; checks that `fuzz/Cargo.lock` did not change. | The corpus sizes per target and `fuzz/Cargo.lock unchanged`; exit 0. Exit 1 on a crash, a failed fetch or a changed lockfile. |
| `negative-controls.sh` | Checks that the gate refuses a broken fuzz lockfile in two ways, a `bc-crypto` from crates.io and a stale entry, and only reads `fuzz/Cargo.lock`: the first through code-rules' test `a_lockfile_takes_bc_crypto_only_as_the_stand_in` on lockfiles it makes itself, the second through `cargo fetch --locked` on a copy in a temporary folder of the run's own (Cargo's `resolver.lockfile-path`). Runs at the same time, or killed, leave the tracked lockfile as it was; each checks its hash at the end (AUD-015-BLD003). Until 2026-12-07 it broke and restored the tracked file itself. | Two `refused:` lines and `fuzz/Cargo.lock untouched`; exit 0. |

The workspace runs heavy jobs under `run-capped`, as the audits did. `W` is the workspace's `workingspace` folder, which holds the pinned dprint:

```sh
run-capped --time 60m -- docs/audits/harnesses/0.3.0/AUD-013/evidence.sh xtask-check CARGO_BUILD_JOBS=8 "DPRINT_CACHE_DIR=$W/dprint/cache" "PATH=$W/dprint/0.63.0:$PATH" -- cargo xtask check
run-capped --time 60m -- docs/audits/harnesses/0.3.0/AUD-013/evidence.sh test-release -- cargo test --locked --release --workspace
run-capped --time 30m -- docs/audits/harnesses/0.3.0/AUD-013/evidence.sh clippy-targets -- docs/audits/harnesses/0.3.0/AUD-013/clippy-targets.sh
run-capped --time 60m -- docs/audits/harnesses/0.3.0/AUD-013/evidence.sh features -- cargo xtask features
run-capped --time 90m -- docs/audits/harnesses/0.3.0/AUD-013/evidence.sh miri-x86_64 -- docs/audits/harnesses/0.3.0/AUD-013/miri-each.sh x86_64-unknown-linux-gnu -Zmiri-strict-provenance
run-capped --time 90m -- docs/audits/harnesses/0.3.0/AUD-013/evidence.sh miri-tree-borrows -- docs/audits/harnesses/0.3.0/AUD-013/miri-each.sh x86_64-unknown-linux-gnu "-Zmiri-tree-borrows -Zmiri-strict-provenance"
run-capped --time 90m -- docs/audits/harnesses/0.3.0/AUD-013/evidence.sh miri-i686 -- docs/audits/harnesses/0.3.0/AUD-013/miri-each.sh i686-unknown-linux-gnu -Zmiri-strict-provenance
run-capped --time 90m -- docs/audits/harnesses/0.3.0/AUD-013/evidence.sh asan ASAN_OPTIONS=detect_leaks=0 -- docs/audits/harnesses/0.3.0/AUD-013/asan.sh
run-capped --time 60m -- docs/audits/harnesses/0.3.0/AUD-013/evidence.sh fuzz-all -- docs/audits/harnesses/0.3.0/AUD-013/fuzz-all.sh 90
run-capped --time 10m -- docs/audits/harnesses/0.3.0/AUD-013/evidence.sh negative-controls -- docs/audits/harnesses/0.3.0/AUD-013/negative-controls.sh
```

The supply-chain checks run each lockfile against the local RustSec database, without fetching it:

```sh
cargo audit --no-fetch --deny warnings --file Cargo.lock
cargo audit --no-fetch --deny warnings --file fuzz/Cargo.lock
cargo deny --locked check advisories bans sources
cargo deny --manifest-path fuzz/Cargo.toml --locked check advisories bans sources
```

Inputs: none beyond the repository and its pinned toolchains. The RustSec database is the local copy in `$CARGO_HOME/advisory-db`. Miri and AddressSanitizer need the `miri` and `rust-src` components of `nightly-2026-11-13`. The scripts keep their temporary files in the workspace's `tmp/aud013/`, beside the repository.
