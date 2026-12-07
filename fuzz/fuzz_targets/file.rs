//! Every reader of a file that Decode is given, cards, a pattern's PDF or a QR code's PNG: any bytes
//! are read or refused, without a panic.
#![no_main]
#![expect(
    clippy::disallowed_types,
    reason = "libfuzzer-sys's fuzz_target! opens its crash file with std::fs::File, not the CLI"
)]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = mnemocode_embroidery::found::read_file(data);
    let _ = mnemocode::qr::read_png(data);
    let _ = mnemocode::qr::hidden::read_png(data);
});
