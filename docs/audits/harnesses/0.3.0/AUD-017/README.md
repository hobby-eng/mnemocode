# MnemoCode Linux menu audit probe

This replay accompanies AUD-017 on commit `dfd2bccfbb1f437166c8994afa65e92364cab95b`.
The standalone Rust probe drives the normal start menu under a pseudo-terminal. It uses the first public BIP39 vector, public values from `crates/mnemocode/src/self_check/vectors.rs` and the public candidate-recipient value from `vectors/candidates-v1.json`. A disposable two-of-three split uses live OS entropy and protects only that published test phrase. Generated files and transcripts stay under the supplied evidence directory.

Run it from the MnemoCode checkout. The first argument is the audited executable, the second an existing evidence directory. With no third argument it runs positive representative menu scenarios. Individual group names are `1`, `2`, `3`, `4-5`, `6a`, `6b`, `6c`, `7`, `8` and `s0`. Run `7-all` separately for the heavier render of all designs. The `extremes` group uses direct CLI operations to test the longest supported mnemonic, eight dates and the highest share threshold. The `ordinary-qr` group accepts the path to the executable built from `public_qr.rs` as its fourth argument. That group records the currently observed false-positive folder classification so a later fix can invert its expectation.

The retained wrapper was compiled with the available Rust 1.99.1 `portable-pty` and `png` artifacts in the local debug dependency directory. Use the dependency paths from your build when they differ. The application under test was built with its own Rust 1.100.1 toolchain.

```bash
probe=docs/audits/harnesses/0.3.0/AUD-017
evidence=docs/audits/AUD-017-evidence/menu-probe
mkdir -p "$evidence"
rustc +1.99.1 --edition 2024 -L dependency=target/debug/deps \
  --extern portable_pty=target/debug/deps/libportable_pty-067e7607dd9b77ea.rlib \
  "$probe/main.rs" -o "$evidence/menu-probe"
rustc +1.99.1 --edition 2024 -L dependency=target/debug/deps \
  --extern qrcodegen=target/debug/deps/libqrcodegen-cc76bab44ddc6351.rlib \
  --extern png=target/debug/deps/libpng-a301b2b48917fef0.rlib \
  "$probe/public_qr.rs" -o "$evidence/public-qr"
timeout --kill-after=5s 55s "$evidence/menu-probe" target/debug/mnemocode \
  "$evidence" ordinary-qr "$evidence/public-qr"
```

MnemoCode correctly refuses the protected routes in the Codex sandbox. Run the public fixture probe out of that sandbox so the application's native protections take effect. The heavier `s0` and `7-all` groups used the workspace's `run-capped` wrapper with 90 °C and 85 °C pause and resume settings. Preview All also used `nice -n 10 taskset -c 15` for one efficiency core on the audit laptop. Use an available equivalent core when the CPU layout differs. The `ordinary-qr` program only encodes the literal `https://example.org/contact` in a QR image and does not resolve or contact a network host.

Exit 0 means the selected assertions passed. An invalid group or failed assertion returns a nonzero status. The original pre-split replay source and raw transcripts are local evidence.

## Audited executable

The gate's `cards` integration binary embeds `target/debug/mnemocode` as `CARGO_BIN_EXE_mnemocode`. The executable shares inode `68042536` with `target/debug/build/mnemocode-cli/7751ceae39daba64/out/mnemocode`, a binary reused by the exact checkout's Cargo gate. SHA-256 `44ca1d44fea556e3ed7e10597caee498134454d15247891eeec01d311612588b`.

## Recorded routes

| Menu route | Checked result | Transcript directory suffix |
| --- | --- | --- |
| 1 Encode | Known direct Unicode representation and contents of the saved file | `1796688350133590617-55962` |
| 2 Re-encode | Original phrase confirmed, replacement Unicode representation produced | `1796688350133590617-55962` |
| 3 Decode | Original fingerprint from autodetect, typed material, a legacy MNC1 file, QR PNG, stitch PDF and a card PDF | `1796688703728433534-85274` |
| 4 Split | Three private UR shares and one record file with a 2-of-3 threshold | `1796688540619549666-70934` |
| 5 Restore | Exact original fingerprint from the generated share set | `1796688540619549666-70934` |
| 6a Word | Known position resolves `abo*`. An unknown position produces 1,509 candidate phrases as an encrypted Scanner list with mode 0600. | `1796688722209867627-86831` |
| 6b Code | One missing Unicode word code recovered with the exact original fingerprint | `1796688550234162070-71751` |
| 6c Date | The pattern `?3-09-2026` yields the original date against the known fingerprint | `1796688499128497307-67642` |
| 6d Share code | The last unreadable UR element is repaired to the original full share | `1796688540619549666-70934` |
| 7 Preview | A chosen design writes a valid PDF | `1796688298885919121-2` |
| 7 Preview All | The all-designs branch writes a valid PDF and reports 13 designs | `1796688990881565980-111010` |
| 8 Table | Word, 2048th index and Unicode lookups, all 2,048 rows, all four dictionaries, the manual guide and the full pack | `1796688354525355234-2` |
| 0 Self-test | Seven public vectors, 75 representation round trips and successful native isolation | `1796688779464370549-92917` |
| s Help and q Quit | Command summary is visible, then a return to the menu and exit zero | `1796688779464370549-92917` |
| Ordinary QR in folder | One valid QR decodes. Adding the unrelated QR makes the program report two backups and exit 1. | `1796688701088818886-85019` |
| Linux worker Encode | Exact public Unicode record via `MNEMOCODE_TEST_WORKER=1` | `1796688890988529101-102616` |
| Linux worker Split, Restore and Share code | The 2-of-3 split, restore from exactly two and single unreadable element repair completed through the Linux worker | `1796688894306438884-102833` |
| CLI extreme values | The 24-word public phrase round-trips with eight dates spanning 0001–9999 and through a 16-of-16 SSKR split. The ninth date, 29 February 1900 and 15 shares are refused. | `1796689155128471655-125934` |

Positive results on the private screen were acknowledged and cleared. The current probe checks that the public mnemonic's first word does not appear in the transcript after the alternate screen's final leave. Expected cue mismatches and deliberate input refusals remain in the evidence directories from probe development. Only the transcripts listed here establish the named results. Each report cell represents a named route with the listed fixture, with source inspection and the repository's test suite covering additional variations. The PTY captures and worker mode are Linux evidence.

For each refused dates file, the restricted native process reported an empty output reservation left by Linux filesystem isolation. The probe verifies that the path contained zero bytes and that standard output contained no result. The 15-share refusal emitted no phrase.
