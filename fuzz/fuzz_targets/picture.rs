//! The reader of the picture a cross-stitch pattern is made from, its EXIF orientation included,
//! which the command line reads before its isolation: any bytes are read or refused, no panic.
#![no_main]
#![expect(
    clippy::disallowed_types,
    reason = "libfuzzer-sys's fuzz_target! opens its crash file with std::fs::File, not the CLI"
)]

use libfuzzer_sys::fuzz_target;
use mnemocode_embroidery::picture::{grid, upright_size};

fuzz_target!(|data: &[u8]| {
    if upright_size(data).is_ok() {
        let _ = grid(data, 40);
    }
});
