//! The reader of the picture a cross-stitch pattern is made from, its EXIF orientation included,
//! which the command line reads before its isolation: any bytes, or a PNG, a JPEG or a WebP file with
//! some bytes changed, are read or refused, no panic.
#![no_main]
#![expect(
    clippy::disallowed_types,
    reason = "libfuzzer-sys's fuzz_target! opens its crash file with std::fs::File, not the CLI"
)]

mod common;

use std::sync::LazyLock;

use libfuzzer_sys::fuzz_target;
use mnemocode_cards::raster::{ImageFormat, page_image};
use mnemocode_cards::scene::{Page, UiFont};
use mnemocode_embroidery::picture::{grid, upright_size};
use mnemocode_embroidery::sample::{gradient_png, narrow_png};

/// An EXIF block that turns the picture a quarter.
const TURNED: &[u8] = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";

/// A lossless WebP file of 40 by 60 pixels.
fn webp() -> Vec<u8> {
    let pixels: Vec<u8> = (0..40 * 60 * 3_u32)
        .map(|place| (place * 7 % 251) as u8)
        .collect();
    let mut file = Vec::new();
    let mut encoder = image_webp::WebPEncoder::new(&mut file);
    encoder.set_exif_metadata(TURNED.to_vec());
    encoder
        .encode(&pixels, 40, 60, image_webp::ColorType::Rgb8)
        .unwrap();
    file
}

/// Pictures that read rightly.
static FILES: LazyLock<Vec<Vec<u8>>> = LazyLock::new(|| {
    let page = Page::new(8.0, 5.0);
    let jpeg = page_image(&UiFont::load(), &page, ImageFormat::Jpg).unwrap();
    // The EXIF block first, as cameras write it: APP1, its length, its name.
    let mut turned = jpeg[..2].to_vec();
    turned.extend_from_slice(&[0xff, 0xe1, 0, (TURNED.len() + 8) as u8]);
    turned.extend_from_slice(b"Exif\0\0");
    turned.extend_from_slice(TURNED);
    turned.extend_from_slice(&jpeg[2..]);
    let files = vec![narrow_png(), gradient_png(), turned, webp()];
    for (number, file) in files.iter().enumerate() {
        assert!(grid(file, 40).is_ok(), "picture {number}");
    }
    files
});

fuzz_target!(|data: &[u8]| {
    let file = common::input(&FILES, data);
    if upright_size(&file).is_ok() {
        let _ = grid(&file, 40);
    }
});
