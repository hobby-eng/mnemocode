//! The sheet for heirs that Encode and Split save: its size, its name and its words.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]

mod common;

use common::{
    DATES, LONG_PHRASE, MOST_DATES, NEVER, PHRASE, assert_no_metadata, assert_refused, folder,
    full, page_sizes, printed_pages, read, saved,
};

/// A5, in whole millimetres, upright.
const A5: (u32, u32) = (148, 210);
/// A6, in whole millimetres, upright.
const A6: (u32, u32) = (105, 148);

#[test]
fn the_sheet_for_heirs_is_saved_beside_the_shares_in_a5_or_a6_and_never_over_a_file() {
    let folder = folder("heirs");
    let split = |path: &'static str, more: &[&'static str]| {
        let mut args = vec![
            "encode",
            "--sskr",
            "--mnemonic-file",
            PHRASE,
            "--dates-file",
            DATES,
            "--threshold",
            "3",
            "--shares",
            "5",
            "--heir-sheet",
            path,
        ];
        args.extend_from_slice(more);
        saved(&folder, &args)
    };
    let pages = |path: &str| page_sizes(&read(&folder, path));
    let errors = split("heirs.pdf", &[]);
    assert!(
        errors.contains(&format!(
            "Saved instructions for heirs: {}",
            full(&folder, "heirs.pdf")
        )),
        "{errors}"
    );
    // A5 unless --heir-sheet-size says otherwise, on both sides of one sheet.
    assert_eq!(pages("heirs.pdf"), [A5; 2]);
    assert_no_metadata(&read(&folder, "heirs.pdf"));
    split("heirs-a6.pdf", &["--heir-sheet-size", "a6"]);
    assert_eq!(pages("heirs-a6.pdf"), [A6; 2]);
    // sskr-split, the older name of encode --sskr, saves it as well.
    let older = [
        "sskr-split",
        "--mode",
        "seedshift",
        "--mnemonic-file",
        PHRASE,
        "--dates-file",
        DATES,
        "--threshold",
        "3",
        "--shares",
        "5",
        "--heir-sheet",
        "heirs-split.pdf",
    ];
    saved(&folder, &older);
    assert_eq!(pages("heirs-split.pdf"), [A5; 2]);
    // A taken name does not stop the command: the sheet is saved under a free one.
    let before = read(&folder, "heirs.pdf");
    let errors = split("heirs.pdf", &[]);
    assert!(
        errors.contains(&format!(
            "{} already exists: saved as {} instead.",
            full(&folder, "heirs.pdf"),
            full(&folder, "heirs_1.pdf")
        )),
        "{errors}"
    );
    assert_eq!(read(&folder, "heirs.pdf"), before);
    assert_eq!(pages("heirs_1.pdf"), [A5; 2]);
}

#[test]
fn the_sheet_for_heirs_leads_through_the_menu_in_its_own_words() {
    let folder = folder("heirs-route");
    let sheet = |args: &[&'static str], name: &'static str| {
        let mut args = args.to_vec();
        args.extend(["--dates-file", DATES, "--heir-sheet", name]);
        saved(&folder, &args);
        printed_pages(&folder.join(name)).map(|pages| pages.join(" "))
    };
    let split = [
        "encode",
        "--sskr",
        "--mnemonic-file",
        PHRASE,
        "--threshold",
        "3",
        "--shares",
        "5",
    ];
    let Some(shares) = sheet(&split, "shares.pdf") else {
        return;
    };
    let version = env!("CARGO_PKG_VERSION");
    assert!(
        shares.contains(&format!("Made with MnemoCode {version}, free and offline.")),
        "{shares}"
    );
    for words in [
        "Choose \"5 Restore a seed phrase from Shamir shares\".",
        "To \"Was Seedshift used before it was split?\" answer \"MnemoCode Seedshift\".",
        "Type any 3 shares, separated by \";\", then the secret dates as day-month-year (23-09-2026). MnemoCode shows the seed phrase.",
        "If a digit of a date is unclear, menu entry 6 tries every possibility.",
    ] {
        assert!(shares.contains(words), "{words}: {shares}");
    }
    // One address, the repository's, printed once; its README leads to the guide for heirs.
    assert_eq!(shares.matches("https://").count(), 1, "{shares}");
    assert!(
        shares.contains("https://github.com/hobby-eng/mnemocode,"),
        "{shares}"
    );
    let unicode = [
        "encode",
        "--mnemonic-file",
        LONG_PHRASE,
        "--format",
        "unicode",
    ];
    let codes = sheet(&unicode, "unicode.pdf").expect("Poppler reads every file");
    for words in [
        "Choose \"3 Recover a seed phrase from a backup\", then \"Type or paste it\".",
        "To \"How many words does the seed phrase have?\" answer \"24 words\"",
        "On printed cards its backup is the first 24 codes",
    ] {
        assert!(codes.contains(words), "{words}: {codes}");
    }
}

#[test]
fn the_longest_words_of_the_menu_route_fit_the_smallest_sheet() {
    let folder = folder("heirs-longest");
    let dated = |command: &[&'static str], sheet: &'static str| {
        let mut args: Vec<&str> = command.to_vec();
        args.extend(["--mnemonic-file", LONG_PHRASE, "--dates-file", MOST_DATES]);
        args.extend(["--heir-sheet", sheet, "--heir-sheet-size", "a6"]);
        saved(&folder, &args);
        assert_eq!(page_sizes(&read(&folder, sheet)), [A6; 2]);
    };
    // Colors say the most of a share: how they look, and how many cards are its own.
    let shares = [
        "encode",
        "--sskr",
        "--threshold",
        "16",
        "--shares",
        "16",
        "--share-format",
        "colors",
    ];
    dated(&shares, "shares.pdf");
    let legacy = ["encode", "--mode", "seedshift-legacy", "--format", "colors"];
    dated(&legacy, "legacy.pdf");
}

#[test]
fn a_sheet_for_heirs_that_cannot_be_made_is_refused_before_anything_is_written() {
    let folder = folder("heirs-refused");
    let phrase = ["encode", "--mnemonic-file", PHRASE, "--dates-file", DATES];
    let with = |more: &[&'static str]| [&phrase[..], more].concat();
    let unknown_size = with(&["--heir-sheet", NEVER, "--heir-sheet-size", "a4"]);
    assert_refused(&folder, &unknown_size, "must be a5 or a6");
    let no_sheet = with(&["--heir-sheet-size", "a6"]);
    assert_refused(&folder, &no_sheet, "--heir-sheet-size needs --heir-sheet");
}
