//! Shares given to the commands from several files and folders: single images and cards kept apart, a
//! damaged share beside whole ones, files that hold nothing, and a picture of several QR codes.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![expect(
    clippy::disallowed_methods,
    reason = "the test moves and damages the public files that a command wrote for it"
)]

mod common;

use std::fs;
use std::path::Path;

use common::{PHRASE, SHARES, assert_refused, folder, names, read, run, saved};
use mnemocode::self_check::vectors::PUBLIC_MNEMONIC;

/// The public phrase split 2 of 3 without Seedshift, with `more` options.
fn split(folder: &Path, more: &[&str]) {
    let split = [
        "sskr-split",
        "--mnemonic-file",
        PHRASE,
        "--mode",
        "direct",
        "--threshold",
        "2",
        "--shares",
        "3",
    ];
    saved(folder, &[&split[..], more].concat());
}

/// The public phrase split 2 of 3 on separate cards: the folder of each share, by its number.
fn split_on_cards(folder: &Path) -> [String; 3] {
    split(
        folder,
        &[
            "--format",
            "colors",
            "--page-size",
            "business",
            "--cards-dir",
            "cards",
        ],
    );
    // The folders are named after the set and the share: "collection-….-1-2".
    let shares = names(&folder.join("cards"));
    ["-1-1", "-1-2", "-1-3"].map(|number| {
        let name = shares.iter().find(|name| name.ends_with(number)).unwrap();
        format!("cards/{name}")
    })
}

/// `command` over `files`, each with --share-file, and `more` options.
fn over<'a>(command: &'a str, files: &[&'a str], more: &[&'a str]) -> Vec<&'a str> {
    let given = files.iter().flat_map(|file| ["--share-file", *file]);
    [command]
        .into_iter()
        .chain(given)
        .chain(more.iter().copied())
        .collect()
}

/// Restores the public phrase from `files`: what the command said beside it.
#[track_caller]
fn restored(folder: &Path, files: &[&str]) -> String {
    let output = run(folder, &over("sskr-combine", files, &[]));
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    let phrase = String::from_utf8_lossy(&output.stdout);
    assert!(phrase.contains(PUBLIC_MNEMONIC), "{said}");
    said
}

/// Shares are kept in different places: images of single shares, each in a folder of its own,
/// restore the phrase together, one of them beside folders too deep to search for the rest of the
/// set. One alone is refused as too few shares and written again as one (AUD-028-FUN005).
#[test]
fn shares_from_files_of_different_folders_are_restored_together() {
    let folder = folder("shares-apart");
    split(&folder, &["--qr-dir", "images"]);
    for (place, name) in [(1, "first"), (2, "second")] {
        fs::create_dir(folder.join(name)).unwrap();
        let image = folder.join(format!("images/share-{place}-qr.png"));
        fs::rename(image, folder.join(name).join("share.png")).unwrap();
    }
    fs::create_dir_all(folder.join("second/1/2/3/4/5/6/7/8")).unwrap();
    let both = [
        "sskr-combine",
        "--share-file",
        "first/share.png",
        "--share-file",
        "second/share.png",
    ];
    let output = run(&folder, &both);
    let phrase = String::from_utf8_lossy(&output.stdout);
    assert!(
        phrase.contains(PUBLIC_MNEMONIC),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_refused(
        &folder,
        &both[..3],
        "One share is not enough: this set needs 2.",
    );
    let again = [
        "sskr-export",
        "--share-file",
        "second/share.png",
        "--output",
        "again.txt",
    ];
    saved(&folder, &again);
    assert!(read(&folder, "again.txt").starts_with(b"ur:sskr/"));
}

/// A folder that holds one whole share and one with a card lost gives its whole share, which counts
/// with another folder's; the damaged one is told. The damaged one named itself is refused
/// alone (AUD-028-FUN005).
#[test]
fn a_whole_share_beside_a_damaged_one_counts_with_another_folder() {
    let folder = folder("shares-damaged");
    let [first, second, third] = split_on_cards(&folder);
    fs::rename(folder.join(second), folder.join("other")).unwrap();
    fs::remove_file(folder.join(&first).join("03.pdf")).unwrap();
    let apart = [
        "sskr-combine",
        "--share-file",
        "cards",
        "--share-file",
        "other",
    ];
    let output = run(&folder, &apart);
    let said = String::from_utf8_lossy(&output.stderr);
    let phrase = String::from_utf8_lossy(&output.stdout);
    assert!(phrase.contains(PUBLIC_MNEMONIC), "{said}");
    assert!(said.contains("1 damaged: card 03 is missing"), "{said}");
    assert_refused(
        &folder,
        &apart[..3],
        "One share is not enough: this set needs 2.",
    );
    let card = format!("{first}/01.pdf");
    let damaged = ["sskr-combine", "--share-file", &card];
    let why = "This file holds no share that can be read whole: card 03 is missing.";
    assert_refused(&folder, &damaged, why);
    // Beside enough whole ones it is left out (AUD-029-FUN002).
    let third = format!("{third}/01.pdf");
    let (card, third) = (card.as_str(), third.as_str());
    for files in [[card, "other", third], ["other", third, card]] {
        let said = restored(&folder, &files);
        assert!(said.contains(&format!("is left out. {why}")), "{said}");
    }
}

/// So is a file too damaged to say what it held: an image without a readable code, given either way,
/// a pattern's PDF that lost its legend and an empty folder are named and left out beside enough
/// whole shares, wherever they stand. Alone each gives its own refusal (AUD-029-FUN002).
#[test]
fn a_file_too_damaged_to_read_is_left_out_beside_enough_whole_shares() {
    let folder = folder("shares-unreadable");
    split(&folder, &["--qr-dir", "images"]);
    for (share, place) in [(1, "first"), (3, "third")] {
        fs::create_dir(folder.join(place)).unwrap();
        let image = folder.join(format!("images/share-{share}-qr.png"));
        fs::rename(image, folder.join(place).join("share.png")).unwrap();
    }
    fs::create_dir(folder.join("empty")).unwrap();
    fs::write(folder.join("pattern.pdf"), b"%PDF-1.7\n%%EOF\n").unwrap();
    // Nothing of the code is left.
    let blank = side_by_side(&white(40), &white(40));
    fs::write(folder.join("blank.png"), blank).unwrap();
    let cases = [
        (
            "--share-file",
            "blank.png",
            "This picture holds no backup or share",
        ),
        ("--share-qr", "blank.png", "No readable QR code was found"),
        ("--share-file", "pattern.pdf", "This PDF keeps no legend"),
        (
            "--share-file",
            "empty",
            "This folder holds no backup or share",
        ),
    ];
    let whole = ["--share-file", "first", "--share-file", "third"];
    for (option, file, refusal) in cases {
        let damaged = [option, file];
        for given in [
            [&damaged[..], &whole].concat(),
            [&whole[..], &damaged].concat(),
        ] {
            for command in ["sskr-combine", "sskr-export"] {
                let output = run(&folder, &[&[command][..], &given].concat());
                let said = String::from_utf8_lossy(&output.stderr);
                assert!(output.status.success(), "{file}: {said}");
                assert_eq!(said.matches("is left out.").count(), 1, "{file}: {said}");
                assert!(said.contains(refusal), "{file}: {said}");
            }
        }
        assert_refused(
            &folder,
            &[&["sskr-combine"][..], &damaged].concat(),
            refusal,
        );
    }
    // A file that is not there is a mistake in the command, not a damaged share.
    let absent = over("sskr-combine", &["first", "third", "absent.png"], &[]);
    assert_refused(&folder, &absent, "The file could not be read.");
}

/// A white image of `side` pixels a side.
fn white(side: u32) -> Vec<u8> {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, side, side);
    encoder.set_color(png::ColorType::Grayscale);
    let mut writer = encoder.write_header().unwrap();
    let samples = usize::try_from(side * side).unwrap();
    writer.write_image_data(&vec![255; samples]).unwrap();
    writer.finish().unwrap();
    png
}

/// One card names its whole share: two shares named by one card each are two shares, for every
/// command that reads them (AUD-028-FUN010).
#[test]
fn two_shares_named_by_one_card_each_are_two_shares() {
    let folder = folder("shares-one-card");
    let [first, second, _] = split_on_cards(&folder);
    let cards = [first, second].map(|share| format!("{share}/01.pdf"));
    let cards = [cards[0].as_str(), cards[1].as_str()];
    restored(&folder, &cards);
    saved(
        &folder,
        &over("sskr-export", &cards, &["--output", "again.txt"]),
    );
    let again = String::from_utf8(read(&folder, "again.txt")).unwrap();
    assert_eq!(again.lines().count(), 2, "{again}");
}

/// A damaged share does not stop shares that are enough without it: it is told and passed over,
/// wherever it stands among them. Where the others are too few, the refusal still tells of it
/// (AUD-029-FUN002).
#[test]
fn a_damaged_share_beside_enough_whole_ones_is_told_and_passed_over() {
    let folder = folder("shares-damaged-extra");
    let [first, second, third] = split_on_cards(&folder);
    fs::remove_file(folder.join(&first).join("03.pdf")).unwrap();
    let damaged = "holds no share that can be read whole: card 03 is missing.";
    let (first, second, third) = (first.as_str(), second.as_str(), third.as_str());
    for files in [[first, second, third], [second, third, first]] {
        let said = restored(&folder, &files);
        assert_eq!(said.matches(damaged).count(), 1, "{said}");
    }
    let few = over("sskr-combine", &[first, second], &[]);
    assert_refused(&folder, &few, damaged);
    assert_refused(&folder, &few, "One share is not enough: this set needs 2.");
    // Alone it is the refusal itself, for the commands of codes too.
    assert_refused(&folder, &over("sskr-combine", &[first], &[]), damaged);
    assert_refused(&folder, &["decode", "--input-file", first], damaged);
}

/// The files of a folder that hold nothing readable are counted, also where the rest is read: one
/// of them may be the share that is missing (AUD-029-UI005).
#[test]
fn a_file_of_a_folder_that_holds_nothing_is_counted_beside_the_shares() {
    let folder = folder("shares-other-file");
    split(&folder, &["--qr-dir", "images"]);
    let said = restored(&folder, &["images"]);
    assert!(!said.contains("other file"), "{said}");
    let image = folder.join("images/share-2-qr.png");
    let half = fs::read(&image).unwrap();
    fs::write(&image, &half[..half.len() / 2]).unwrap();
    let said = restored(&folder, &["images"]);
    assert!(
        said.contains("1 other file holds nothing that MnemoCode reads."),
        "{said}"
    );
}

/// The two images side by side in one, as a photograph of two printed codes holds them.
fn side_by_side(left: &[u8], right: &[u8]) -> Vec<u8> {
    /// The rows of an image in grey, each `width` samples.
    fn rows(png: &[u8]) -> (usize, Vec<u8>) {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut pixels).unwrap();
        let samples = frame.color_type.samples();
        let grey = pixels.chunks_exact(samples).map(|pixel| pixel[0]).collect();
        (usize::try_from(frame.width).unwrap(), grey)
    }
    let (left, right) = (rows(left), rows(right));
    let height = left
        .1
        .len()
        .div_euclid(left.0)
        .max(right.1.len().div_euclid(right.0));
    let mut both = Vec::new();
    for row in 0..height {
        for (width, grey) in [&left, &right] {
            // White below the smaller of the two.
            let place = row * width;
            let line = grey.get(place..place + width);
            both.extend_from_slice(line.unwrap_or(&vec![255; *width]));
        }
    }
    let mut png = Vec::new();
    let width = u32::try_from(left.0 + right.0).unwrap();
    let mut encoder = png::Encoder::new(&mut png, width, u32::try_from(height).unwrap());
    encoder.set_color(png::ColorType::Grayscale);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&both).unwrap();
    writer.finish().unwrap();
    png
}

/// A picture that shows two QR codes gives both shares, by either option, one of a link beside them
/// left out; as the QR code of one backup it is refused, for it does not say which is meant. The same
/// code shown twice is one (AUD-029-UI006, AUD-029-FUN010).
#[test]
fn a_picture_of_two_qr_codes_gives_both_shares_and_is_no_single_backup() {
    let folder = folder("shares-one-picture");
    split(&folder, &["--qr-dir", "images"]);
    let codes = [1, 2].map(|share| read(&folder, &format!("images/share-{share}-qr.png")));
    fs::write(folder.join("both.png"), side_by_side(&codes[0], &codes[1])).unwrap();
    // In a folder of its own, where no other share of the set is found.
    fs::create_dir(folder.join("alone")).unwrap();
    let twice = side_by_side(&codes[0], &codes[0]);
    fs::write(folder.join("alone/twice.png"), twice).unwrap();
    restored(&folder, &["both.png"]);
    let link = mnemocode::qr::png("https://example.org/").unwrap();
    let three = side_by_side(&side_by_side(&codes[0], &link), &codes[1]);
    fs::write(folder.join("three.png"), three).unwrap();
    for image in ["both.png", "three.png"] {
        let output = run(&folder, &["sskr-combine", "--share-qr", image]);
        let phrase = String::from_utf8_lossy(&output.stdout);
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(phrase.contains(PUBLIC_MNEMONIC), "{image}: {said}");
    }
    assert_refused(
        &folder,
        &["decode", "--qr-file", "both.png"],
        "This picture holds several QR codes with different texts: give a picture of each one alone.",
    );
    let twice = over("sskr-combine", &["alone/twice.png"], &[]);
    assert_refused(
        &folder,
        &twice,
        "One share is not enough: this set needs 2.",
    );
    // The code of a backup beside one of a link: of the two only one is a backup.
    let codes = [
        "--mode",
        "direct",
        "--format",
        "unicode",
        "--qr",
        "backup.png",
    ];
    let encode = [&["encode", "--mnemonic-file", PHRASE][..], &codes].concat();
    saved(&folder, &encode);
    let backup = side_by_side(&link, &read(&folder, "backup.png"));
    fs::write(folder.join("alone/linked.png"), backup).unwrap();
    let output = run(&folder, &["decode", "--input-file", "alone/linked.png"]);
    let phrase = String::from_utf8_lossy(&output.stdout);
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(phrase.contains(PUBLIC_MNEMONIC), "{said}");
}

/// Shares do not tell whether their phrase was masked: restored without --mode, the phrase is called
/// neither original nor the wallet's, and a line says how it was read. With the mode nothing is
/// said (AUD-029-FUN001).
#[test]
fn shares_restored_without_a_mode_are_not_called_the_original_phrase() {
    let folder = folder("shares-unnamed-mode");
    let split = [
        "encode",
        "--sskr",
        "--mnemonic-file",
        PHRASE,
        "--mode",
        "seedshift",
        "--dates-file",
        common::DATES,
        "--threshold",
        "2",
        "--shares",
        "3",
        "--output",
        "masked.txt",
    ];
    saved(&folder, &split);
    let combine = over("sskr-combine", &["masked.txt"], &[]);
    let output = run(&folder, &combine);
    let shown = String::from_utf8_lossy(&output.stdout);
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(shown.contains("Seed phrase of these shares"), "{shown}");
    assert!(
        !shown.to_lowercase().contains("original seed phrase"),
        "{shown}"
    );
    assert!(
        said.contains("No mode was given for these shares: they are read as not masked."),
        "{said}"
    );
    let named = [
        &combine[..],
        &["--mode", "seedshift", "--dates-file", common::DATES],
    ]
    .concat();
    let output = run(&folder, &named);
    let shown = String::from_utf8_lossy(&output.stdout);
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(shown.contains(PUBLIC_MNEMONIC), "{said}");
    assert!(
        shown.contains("Original seed phrase, the wallet's"),
        "{shown}"
    );
    assert!(!said.contains("No mode was given"), "{said}");
    // A last word belongs to Original Seedshift codes alone: it is refused, not left out unsaid
    // (AUD-029-FUN005).
    fs::write(folder.join("last.txt"), "about\n").unwrap();
    for command in ["sskr-combine", "sskr-export"] {
        let last = over(command, &["masked.txt"], &["--last-word-file", "last.txt"]);
        assert_refused(
            &folder,
            &last,
            "This backup gives one seed phrase and takes no last word.",
        );
    }
}

/// A file that is not there is a mistake in its name, not a damaged share: it is refused also beside
/// enough whole shares.
#[test]
fn a_file_that_is_not_there_is_refused_beside_enough_whole_shares() {
    let folder = folder("shares-absent");
    for args in [
        &[
            "sskr-combine",
            "--share-file",
            SHARES,
            "--share-file",
            "no.txt",
        ][..],
        &[
            "sskr-combine",
            "--share-file",
            SHARES,
            "--share-qr",
            "no.png",
        ],
    ] {
        assert_refused(
            &folder,
            args,
            "could not be read. Check that the file exists",
        );
    }
}

/// Where no file holds a whole share, each is named with what is wrong with it.
#[test]
fn files_without_a_whole_share_are_each_named() {
    let folder = folder("shares-none-whole");
    fs::write(folder.join("pattern.pdf"), b"%PDF-1.7\n%%EOF\n").unwrap();
    fs::create_dir(folder.join("empty")).unwrap();
    let args = [
        "sskr-combine",
        "--share-file",
        "pattern.pdf",
        "--share-file",
        "empty",
    ];
    assert_refused(&folder, &args, "Provide at least one complete share");
    assert_refused(
        &folder,
        &args,
        "pattern.pdf is left out. This PDF keeps no legend",
    );
    assert_refused(
        &folder,
        &args,
        "empty is left out. This folder holds no backup or share",
    );
}

/// The last word that Encode names for shares of the Original Seedshift is taken by both commands
/// that restore them, as docs/CLI.md shows it; a mode that gives one phrase refuses it
/// (AUD-029-FUN012).
#[test]
fn the_last_word_picks_the_phrase_of_original_seedshift_shares() {
    let folder = folder("shares-last-word");
    fs::write(folder.join("date.txt"), "23-09-2026\n").unwrap();
    let masked = ["--mode", "seedshift-legacy", "--dates-file", "date.txt"];
    let split = ["sskr-split", "--threshold", "2", "--shares", "3"];
    let output = ["--mnemonic-file", PHRASE, "--output", "split.txt"];
    saved(&folder, &[&split[..], &masked, &output].concat());
    // The word that the split names for this public phrase and date, as docs/CLI.md gives it.
    fs::write(folder.join("word.txt"), "addict\n").unwrap();
    let word = ["--last-word-file", "word.txt"];
    let options = [&masked[..], &word].concat();
    let output = run(&folder, &over("sskr-combine", &["split.txt"], &options));
    let phrase = String::from_utf8_lossy(&output.stdout);
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(phrase.contains(PUBLIC_MNEMONIC), "{said}");
    let export = ["--format", "ur", "--master-fingerprint", "73c5da0a"];
    let options = [&options[..], &export, &["--output", "again.txt"]].concat();
    saved(&folder, &over("sskr-export", &["split.txt"], &options));
    assert_refused(
        &folder,
        &over("sskr-combine", &["split.txt"], &word),
        "This backup gives one seed phrase and takes no last word.",
    );
    // A word that fits no phrase is not told as another wallet alone.
    fs::write(folder.join("word.txt"), "zoo\n").unwrap();
    let wallet = ["--master-fingerprint", "73c5da0a"];
    let options = [&masked[..], &word, &wallet].concat();
    assert_refused(
        &folder,
        &over("sskr-combine", &["split.txt"], &options),
        "does not match the wallet given. Check the last word too",
    );
}
