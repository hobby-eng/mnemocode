//! Every reader of a file that Decode is given, cards, a pattern's PDF or a QR code's PNG: any bytes,
//! or one of these files with some bytes changed, are read or refused, without a panic.
#![no_main]
#![expect(
    clippy::disallowed_types,
    reason = "libfuzzer-sys's fuzz_target! opens its crash file with std::fs::File, not the CLI"
)]

mod common;

use std::sync::LazyLock;

use libfuzzer_sys::fuzz_target;
use mnemocode::bip39::phrase::Phrase;
use mnemocode::qr;
use mnemocode::random::{Random, RandomError};
use mnemocode_cards::pdf::document;
use mnemocode_cards::printed::Kept;
use mnemocode_cards::raster::{ImageFormat, page_image};
use mnemocode_cards::scene::{Page, UiFont};
use mnemocode_embroidery::chart::chart;
use mnemocode_embroidery::fabric::DEFAULT_FABRIC;
use mnemocode_embroidery::found::{Held, read_file};
use mnemocode_embroidery::hide::hide;
use mnemocode_embroidery::phrase::unmasked_entropy;
use mnemocode_embroidery::picture::grid;
use mnemocode_embroidery::sample::gradient_png;

/// BIP39's own test phrase and its codes in decimal numbers.
const PHRASE: &str =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const CODES: &str = "0001 0001 0001 0001 0001 0001 0001 0001 0001 0001 0001 0004";

/// Bytes that go up by three.
struct Steps(u8);

impl Random for Steps {
    fn fill(&mut self, bytes: &mut [u8]) -> Result<(), RandomError> {
        for byte in bytes {
            self.0 = self.0.wrapping_add(3);
            *byte = self.0;
        }
        Ok(())
    }
}

/// Files that read rightly: cards in a PDF, a PNG and a JPEG, a pattern's PDF, and a QR code, shown
/// and hidden.
static FILES: LazyLock<Vec<Vec<u8>>> = LazyLock::new(|| {
    let font = UiFont::load();
    let mut page = Page::new(8.0, 5.0);
    page.kept = Some(Kept {
        document: "xmp.did:00000000-0000-0000-0000-000000000000".to_owned(),
        share: None,
        swatches: CODES
            .split(' ')
            .enumerate()
            .map(|(place, code)| (format!("{:02} {code}", place + 1), "#336699".to_owned()))
            .collect(),
    });
    let entropy = unmasked_entropy(&Phrase::parse(PHRASE).unwrap()).unwrap();
    let picture = grid(&gradient_png(), 120).unwrap();
    let hidden = hide(&picture, &entropy, &mut Steps(0)).unwrap();
    let files = [
        document(&font, std::slice::from_ref(&page)).unwrap(),
        page_image(&font, &page, ImageFormat::Png).unwrap(),
        page_image(&font, &page, ImageFormat::Jpg).unwrap(),
        chart(&hidden, DEFAULT_FABRIC).unwrap(),
        qr::png(CODES).unwrap(),
        qr::hidden::png("https://example.org", CODES).unwrap(),
    ]
    .map(|file| file.to_vec());
    for (number, file) in files.iter().enumerate() {
        let (kind, held) = read_file(file);
        assert!(
            kind.is_some() && !matches!(held, Held::Nothing),
            "file {number}"
        );
    }
    files.to_vec()
});

fuzz_target!(|data: &[u8]| {
    let file = common::input(&FILES, data);
    let _ = read_file(&file);
    let _ = qr::read_png(&file);
    let _ = qr::hidden::read_png(&file);
    let _ = qr::read_one_png(&file);
});
