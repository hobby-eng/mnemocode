# MnemoCode QR compatibility replay

This Linux replay accompanies [AUD-018](../../../0.3.0.md#aud-018). It uses the public 256-bit all-zero BIP39 test vector and eight synthetic dates. The program writes an English Seedshift backup with six repair words as an ordinary QR and a hidden QR. It reads each PNG directly and through folder discovery, records the child output, and checks every result against the original public phrase.

Run from the MnemoCode repository with the project toolchain. Use the exact audited executable, or record the new executable's commit and SHA-256 for a fix verification. The fixture path must be new, with an existing parent.

```bash
replay=docs/audits/harnesses/0.3.0/AUD-018
output=docs/audits/AUD-018-evidence
mkdir -p "$output"
rustc --edition 2024 "$replay/main.rs" -o "$output/qr-compatibility"
sha256sum target/debug/mnemocode
run-capped --mem 750M --time 2m -- \
  "$output/qr-compatibility" target/debug/mnemocode "$output/qr-compatibility-fixtures"
```

Use a native shell where the program's normal Linux isolation applies. The reviewed executable SHA-256 was `0e709405c21a0a37c866ccd576c2414483bea0ff866b30998441faac8141910b`. At `9b7b0cfbf6f8718f025b4b42a57b8f92308e647e`, both direct restores exited zero and matched the public phrase. Both folder restores exited one. The replay returns zero once all four routes restore the same phrase.
