//! Every reader of a file that Decode is given, cards, a pattern's PDF or a QR code's PNG: any bytes
//! are read or refused, without a panic.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = mnemocode_embroidery::found::read_file(data);
    let _ = mnemocode::qr::read_png(data);
    let _ = mnemocode::qr::hidden::read_png(data);
});
