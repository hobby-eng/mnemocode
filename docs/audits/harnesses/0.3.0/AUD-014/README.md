# AUD-014 harnesses

What [AUD-014](../../../0.3.0.md#aud-014), the release audit's checks on the MnemoCode 0.3.0 candidate with AUD-013's fixes, ran beyond the scripts of [AUD-013's harnesses](../AUD-013/README.md), which it used again with `AUDIT=AUD-014`. Run them from the repository root.

| Harness | What it does | Expected result |
| --- | --- | --- |
| `wipe-probe/` | A program of its own, with its `Cargo.lock`, its own lints table and the workspace's bc-crypto stand-in, as the program builds the SSKR engine, not a member of the repository's workspace. Its global allocator looks into each block before it is freed. It runs twelve readers of the library on public input and counts the blocks they free that still hold a mark of what they read: colours typed with # and spaces, Unicode codes apart, the leading codes of 12 words, `Phrase::parse`, 24 English words read into their indexes, Color Unicode with a last pair above #FFFFFF, a word search with a word unknown and with one missing, the last word typed in capitals, four Bytewords, and colours and Color Unicode codes with one unread. The inputs are never freed and the results are wiped first. A control frees a mark unwiped. Each block is zeroed when made, and a freed one is searched with the C library's `memmem`, which reads bytes as unsigned char: Rust reads none of a block's bytes, so the padding of the values in it, which Rust leaves undefined, gives no undefined behaviour (AUD-015). | One line per case with its count, all 0, and the control's count of 1 or more; exit 0. Exit 1 when a case counts a block or the control counts none. Before AUD-014's fixes each case counted 1 to 33. |

```sh
run-capped --time 30m -- docs/audits/harnesses/0.3.0/AUD-013/evidence.sh wipe-probe CARGO_TARGET_DIR=../tmp/aud013/target-probe -- cargo run --locked --offline --release --manifest-path docs/audits/harnesses/0.3.0/AUD-014/wipe-probe/Cargo.toml
```

On Windows, a test of the command line that the suite skips checks that a worker fills nothing in a Startup folder after the isolation. It makes folders in the Startup folder of `APPDATA`, so it runs alone, with `APPDATA` set to a new folder inside `%TEMP%`, which it checks first. `--exact` takes the test's full name, its module path included; with the short name it would run no test and still pass, so the run counts only where exactly one test ran and passed (AUD-017-DOC002):

```powershell
$env:APPDATA = Join-Path $env:TEMP ("aud014-appdata-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $env:APPDATA | Out-Null
$test = "os::relay::host::tests::nothing_is_filled_for_a_worker_where_a_logon_opens_it"
$run = cargo test --locked -p mnemocode-cli --lib $test -- --exact --ignored 2>&1
$run
if (-not ($run -match "test result: ok\. 1 passed")) { throw "the Startup test did not run once and pass" }
```

Inputs: none beyond the repository. The probe keeps its build in the workspace's `tmp/aud013/target-probe`, beside the repository.

Its counts are not credited (AUD-015-BLD004): `memmem` reads a freed block whole, and a typed write may leave the padding of the value it writes undefined, so the search cannot show that every byte it reads was initialized, nor which values a block held. Its results above stay as they ran. Since 0.3.0, `crates/mnemocode/tests/wipe_probe.rs` checks the library's working copies of word indexes and of the shifts the dates give in the gate, with a copy left unwiped on purpose as its control: it looks at each freed block of `u16` or `usize` values before the block goes back to the system, for the first marked values in order anywhere in it, and reads each byte through an `asm!` load, which gives a defined byte whatever the memory held, so that no Rust read takes a byte a typed write left uninitialized (AUD-017 review).
