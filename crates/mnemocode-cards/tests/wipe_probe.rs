//! What the cards of a backup are made from, the colors joined and read back, the word numbers they
//! stand for and the codes kept as text in an image file, is wiped where it ends, also in a host that
//! does not register the zeroing allocator (CORE-24, AUD-029-SEC001). The reach is that of
//! crates/mnemocode/tests/wipe_probe.rs: the paths named here, in freed blocks of up to 4,096 bytes.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#![cfg(target_endian = "little")]

mod common;
#[path = "../../mnemocode/tests/common/freed_blocks.rs"]
mod freed_blocks;

use common::{PHRASE, last_choices};
use freed_blocks::{found_during, mark, mark_text};
use mnemocode::backup::Backup;
use mnemocode::bip39::phrase::Phrase;
use mnemocode::forms::Form;
use mnemocode::modes::Mode;
use mnemocode_cards::content::backup_card_content;
use mnemocode_cards::export::{CardJob, render_cards};
use mnemocode_cards::raster::{ImageFormat, page_image};
use mnemocode_cards::settings::CardSettings;
use mnemocode_cards::templates::{CardDrawing, select_template};

#[test]
fn the_codes_of_cards_are_wiped_where_they_end() {
    // The phrase of the counting entropy 00 01 … 0f, a public fixture: no code stands twice.
    let entropy: Vec<u8> = (0..16).collect();
    let phrase = Phrase::of_entropy(&entropy).expect("the counting phrase");
    assert_ne!(phrase.text().as_str(), PHRASE);
    let indexes: Vec<usize> = (0..12)
        .map(|place| phrase.index(place).expect("a word"))
        .collect();
    let backup = Backup::encode(&phrase, &[], Form::Colors, Mode::Direct)
        .expect("a backup")
        .backup;
    let colors = backup.text().expect("its colors");
    let settings = CardSettings {
        card_qr: true,
        ..CardSettings::default()
    };
    let cards = backup_card_content(&backup, settings, None).expect("the cards");
    // The colors of the whole backup in one text, and the word numbers read back from them.
    let checked = || cards.check().expect("codes that agree");
    mark_text(colors.as_str());
    assert_eq!(found_during(checked), 0, "the colors joined");
    mark(&indexes);
    assert_eq!(found_during(checked), 0, "the word numbers");
    let drawing = CardDrawing::new();
    let job = CardJob {
        template: select_template(None).expect("a design"),
        cards,
    };
    let pages = render_cards(&drawing, &mut last_choices(), &[job]).expect("the pages");
    let kept = pages.iter().find(|page| page.kept.is_some());
    let page = kept.expect("a page that keeps its codes");
    // The first color printed on it, without the # that a design's own colors share.
    mark_text(&colors.as_str()[1..7]);
    for format in [ImageFormat::Png, ImageFormat::Jpg] {
        let drawn = || drop(page_image(&drawing.font, page, format).expect("an image"));
        assert_eq!(found_during(drawn), 0, "{format:?}");
    }
}
