# Targets and audit notes

What an audit of MnemoCode needs beyond the workspace's audit guide, version 2, whose section 17, "Rust crates and native targets", applies here. The audit reconciles this file with `rust-toolchain.toml`, the workflows [ci.yml](../../.github/workflows/ci.yml), [release.yml](../../.github/workflows/release.yml), [fuzz.yml](../../.github/workflows/fuzz.yml) and [audit.yml](../../.github/workflows/audit.yml), `xtask/src/release.rs` and the [README](../../README.md), and reports a mismatch. A report records the SHA-256 of this file.

## Target matrix

Whether the project supports a target, whether a release audit must run it, and what CI does now stay apart. A result belongs to the report, never to this file. The command line ships for the five systems of a release; the library and the cards are built for the same targets and for WebAssembly.

| Target | Support | Release audit runs it | CI now | Runner and minimum cases |
| --- | --- | --- | --- | --- |
| `x86_64-unknown-linux-gnu` | Supported; a release file | Required | `cargo xtask check`: Clippy, the tests, the command line's tests again with every secret command in a worker (`MNEMOCODE_TEST_WORKER=1`), the WebAssembly files and their memory probe; release: the canonical container, a second build compared byte for byte, the executable run on its own | Native Linux. Isolation outcomes and the strict check, the census of open channels, folder grants, the relay in test mode, pseudo-terminals. Record the kernel, Landlock and Yama. |
| `aarch64-unknown-linux-gnu` | Supported; a release file | Required | Clippy and the tests on `ubuntu-24.04-arm`; release: the executable run on its own there | ARM64 Linux. The seccomp filter's AArch64 table, the page size it runs with. |
| `x86_64-pc-windows-gnu` | Supported; the Windows file of a release, linked with MinGW-w64 | Required | Clippy in `cargo xtask check` (from Linux) and on `windows-2025`; the tests on `windows-2025`, linked with the MinGW-w64 the runner image has; the imports checked against the KnownDLLs; release: the executable run on its own | Native Windows. The AppContainer worker and the relay: every secret command, the write rules, the console handed over, a worker that stops. The program file must grant S-1-15-2-2 read and run. |
| `x86_64-pc-windows-msvc` | Built and tested, for those who build from source with MSVC; no release file | Optional | Clippy and the tests on `windows-2025` | The cases of the GNU row. |
| `aarch64-apple-darwin` | Supported; a release file | Required | Clippy in `cargo xtask check` (from Linux) and on `macos-15`; the tests on `macos-15`, the program signed with the hardened runtime; release: built, signed and run on its own there | ARM64 macOS. The controlling terminal given up, a session's first program running its command in a copy of itself, the sandbox and its folder scope, 16 KiB pages. |
| `x86_64-apple-darwin` | Supported; a release file | Required | Clippy and the tests on `macos-15-intel`; release: built, signed and run on its own there | The cases of the ARM64 macOS row with 4 KiB pages. GitHub's list of hosted runners says how long an Intel macOS runner stays. |
| `wasm32-unknown-unknown` | Supported: the binding of multi-chain-wallet-tools' pages | Required | Clippy for every module set; `cargo xtask wasm build` and `wasm verify`: the files against their manifests, the exports, and the memory probe in wasmi with a non-zero count of entries and secrets | The probe's entries cover every secret entry of the binding, which the gate checks: each call of `after_secret` in the binding's files must run in the probe. The pages' own tests run in multi-chain-wallet-tools. |

The README's "Linux" is glibc on x86-64 and ARM64: musl, 32-bit and big-endian Linux, the BSDs, Android, iOS and WASI are neither built nor tested and stay out of support.

## Fuzzing and analysis budgets

- Ordinary audit: each fuzz target for 30 seconds on the auditor's machine, and the latest `fuzz.yml` run; Miri on the library's portable code (the repair words, the record, the forms) on the host.
- Release audit: each fuzz target for 90 seconds, as `release.yml` runs them before it publishes; the long campaign, 30 minutes a target, runs after the tag in `fuzz.yml`, which the release does not wait for. The audit records the latest such run, or that a target has had none yet; a crash is fixed in the next version, with its input as a regression test.

## Platform properties

- Page sizes: 4 KiB on x86 Linux, Windows and Intel macOS, 16 KiB on Apple silicon, 4, 16 or 64 KiB on ARM64 Linux.
- Windows: each secret command runs in an AppContainer worker; the parent answers every call of the os module under the write rules of `os/relay/host.rs`.
- macOS: protection holds only for an executable signed with the hardened runtime and without `get-task-allow`; the release and CI sign it ad hoc.

## Tests

- The command line's tests start the built executable, many on a pseudo-terminal, which makes it the first program of its session.
- On Linux the gate runs the command line's tests twice: in one process, and with every secret command in a worker, which is the Windows path (debug builds only).
- The protection tests that read the system's view of the process are Linux's; macOS has the controlling-terminal test; Windows is covered by every secret command running in the worker.
- Each save that a command-line test checks through `saved()` (`tests/common/mod.rs`) asserts that no output was named as not private; on macOS and Windows a refused volume query would name every file there. Which outputs are named is tested only by a unit test of reserved files, on Linux and macOS, that changes a file's mode. No test shows the warning itself, and a FAT32 or exFAT drive on Windows or Linux and an external drive on macOS are not tested natively.

## Fuzzing, coverage and release

- Fuzz targets in `fuzz/`, with their own lockfile, which takes the bc-crypto stand-in as the program does and which `cargo xtask check` resolves with `--locked` and audit.yml checks against RustSec: `text` (typed and pasted text: phrases, codes, records, places, shares and share sets typed one by one, dates, a legend and the record or share it decodes to, wallet keys and addresses, word-search patterns, a backup read as Decode reads it and a written backup checked as Encode checks it), `file` (cards, a pattern's PDF, QR images), `candidates` (candidate lists, plain and in age), `picture` (the picture of a pattern with its EXIF orientation), `repair` (the repair words read in any layout, and written and read back), `shares` (the binary readers of SSKR shares, payload and transport, and the sets their shares make), `joint` (the recovery of shares as typed: complete, combined, and planned for a joint repair), `keys` and `relay` (below). The `file` and `picture` targets reach far only with seed files, which the repository does not yet keep.
- The command line is a library with a thin executable, whose fuzz entry points exist only in builds with `--cfg fuzzing`, so that two fuzz targets reach what lives in it: `keys` (the bytes of a terminal, in bursts with pauses between them, read by the key reader, the line reader of hidden answers and the readers of escape sequences, and the line editor's edits, whose cursor and length must stay within the answer) and `relay` (every call a worker may send its parent, which may have been taken over, and the parent's answers). What a worker writes to the console goes through secret-protection-core's `TerminalFilter`, which that crate fuzzes with a target of its own; the relay's use of it, a terminal that refuses part of a write included, is tested in `os/relay/host.rs`, and the command line's tests run every secret command through a worker on Linux (`MNEMOCODE_TEST_WORKER=1`). The relay target runs on Linux, where a path is read as Unix bytes; the Windows reading of a path is short and is not fuzzed. The line reader's drawing of a visible answer is not fuzzed. Randomized tests in `terminal/keys.rs`, `terminal/answer.rs`, `terminal/line.rs` and `os/relay/calls.rs` run the same readers on every test run, and the pty tests cover the sequences as a terminal sends them.
- Coverage: [the coverage report](../COVERAGE.md) gives the command; it covers Linux x86-64 only.
- `release.yml`, on a tag, runs `audit.yml` on both lockfiles, which the builds and the fuzzing wait for, `ci.yml`, the canonical and second builds, the slow gates, the fuzz targets and each executable on its own system before it publishes the draft and attests its files.

## Permanent gaps

A real Windows console under a person's hands, the macOS sandbox on volumes mounted to ignore owners, and the Intel macOS run if GitHub stops offering an Intel macOS runner.
