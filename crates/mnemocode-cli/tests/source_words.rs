//! The word count goes with the source it was said for (AUD-008-FUN004, AUD-019-FUN001): a file
//! read in place of the one the options name, or codes typed after it, is not cut by --words, and a
//! record that names its words is held to --words wherever it is named.

#![cfg(test)]
#![cfg(unix)]
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the pseudo-terminal harness drives Decode through its sources, and the test writes its files"
)]

mod common;
#[path = "common/terminal.rs"]
mod terminal;

use std::path::{Path, PathBuf};

use terminal::Session;

const PROGRAM: &str = env!("CARGO_BIN_EXE_mnemocode");
const QUESTION: &str = "Enter the encoded seed phrase, a record or the path of a text file:";
/// A 24-word phrase whose first 12 words are a phrase too: cut to 12 words, it would read as another
/// backup without a word of warning.
const PREFIXED: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon almost";

/// A folder `name` with [`PREFIXED`] encoded directly in Unicode codes, written as bare codes to
/// codes.txt; the folder and the codes.
fn prefixed_codes(name: &str) -> (PathBuf, String) {
    let dir = common::folder(name);
    std::fs::write(dir.join("prefixed.txt"), format!("{PREFIXED}\n")).expect("a phrase");
    common::saved(
        &dir,
        &[
            "encode",
            "--mode",
            "direct",
            "--mnemonic-file",
            "prefixed.txt",
            "--format",
            "unicode",
            "--output",
            "codes.txt",
        ],
    );
    let codes = String::from_utf8(common::read(&dir, "codes.txt")).expect("text");
    (dir, codes.trim().to_owned())
}

/// Decode at a terminal with --words `words`, started on a record file of `dir` that is not there:
/// at the choice of another file or typed codes.
fn after_a_missing_file(dir: &Path, words: &str) -> Session {
    let missing = dir.join("missing.txt");
    let mut session = Session::start(
        PROGRAM,
        &[
            "decode",
            "--ask-secrets",
            "--mode",
            "direct",
            "--format",
            "unicode",
            "--words",
            words,
            "--input-file",
            missing.to_str().unwrap_or_default(),
        ],
    );
    // A window of today's usual size, where a result shows at once, not by pages.
    session.resize(60, 100);
    session.wait_for("Read another file");
    session
}

/// The 24 codes read without repair words, the phrase shown to its last word with its own
/// fingerprint, as Decode gives it without a terminal; its first 12 words would give 73c5da0a.
fn read_whole(mut session: Session) {
    session.wait_for("Do these codes end with repair words?");
    session.press("1");
    session.wait_for("24. almost");
    session.wait_for("Original fingerprint c3fbc36d");
    ended(session);
}

/// The screen cleared and the command ended well.
fn ended(mut session: Session) {
    session.wait_for("Press Enter to clear this screen.");
    session.press("\r");
    let (status, written) = session.end();
    assert_eq!(status, 0, "{written}");
}

/// The 24 codes of another record file are read whole, not cut to the 12 words said for the first.
#[test]
fn a_file_read_in_place_of_the_first_is_not_cut_by_its_words() {
    let (dir, _) = prefixed_codes("source-words-record");
    let mut session = after_a_missing_file(&dir, "12");
    session.press("1");
    session.wait_for("Enter the record file name:");
    session.press(&format!("{}\r", dir.join("codes.txt").display()));
    read_whole(session);
}

/// The 24 codes typed in place of a file are read whole, not cut to the 12 words said for it.
#[test]
fn codes_typed_after_a_file_are_not_cut_by_its_words() {
    let (dir, codes) = prefixed_codes("source-words-typed");
    let mut session = after_a_missing_file(&dir, "12");
    session.press("2");
    session.wait_for(QUESTION);
    session.wait_for_answer_keys();
    session.press(&format!("{codes}\r"));
    read_whole(session);
}

/// Cards of a 12-word phrase, given after a file failed with 24 words said for it, at `question`
/// once the choice `next` is pressed: their own words are asked, as the 24 would take their decoys
/// too, and they are read as 12.
fn cards_after_a_missing_file(name: &str, (next, question): (&str, &str)) {
    let dir = common::folder(name);
    common::saved(
        &dir,
        &[
            "encode",
            "--mode",
            "direct",
            "--mnemonic-file",
            common::PHRASE,
            "--format",
            "unicode",
            "--pdf",
            "cards.pdf",
        ],
    );
    let mut session = after_a_missing_file(&dir, "24");
    session.press(next);
    session.wait_for(question);
    // The private question shows its keys before it reads; the visible one reads at once.
    if question == QUESTION {
        session.wait_for_answer_keys();
    }
    session.press(&format!("{}\r", dir.join("cards.pdf").display()));
    session.wait_for("How many words does the seed phrase have?");
    session.press("1");
    session.wait_for("12. about");
    ended(session);
}

#[test]
fn cards_read_in_place_of_the_first_file_have_their_words_asked() {
    cards_after_a_missing_file("source-words-cards", ("1", "Enter the record file name:"));
}

#[test]
fn cards_named_where_codes_are_typed_after_a_file_have_their_words_asked() {
    cards_after_a_missing_file("source-words-typed-cards", ("2", QUESTION));
}

/// A QR code of an MNC2 record named where codes are typed is held to --words, as with --qr-file:
/// the record of 12 words and 3 repair words is refused for 24 words, and the question comes again.
#[test]
fn a_record_named_where_codes_are_typed_is_held_to_the_words_given() {
    let dir = common::folder("source-words-mnc2");
    common::saved(
        &dir,
        &[
            "encode",
            "--mode",
            "direct",
            "--mnemonic-file",
            common::PHRASE,
            "--format",
            "unicode",
            "--repair",
            "3",
            "--output",
            "codes.txt",
        ],
    );
    let codes = String::from_utf8(common::read(&dir, "codes.txt")).expect("text");
    let record = format!("MNC2:direct:unicode:12+3:{}", codes.trim());
    let qr = mnemocode::qr::png(&record).expect("a QR code");
    std::fs::write(dir.join("backup.png"), &*qr).expect("the QR code");
    let mut session = Session::start(PROGRAM, &["decode", "--ask-secrets", "--words", "24"]);
    session.wait_for(QUESTION);
    session.wait_for_answer_keys();
    session.press(&format!("{}\r", dir.join("backup.png").display()));
    session.wait_for("The record holds 12 words and repair words after them, not 24 words.");
    session.wait_for(QUESTION);
    session.press("\x03");
    let (status, written) = session.end();
    assert_eq!(status, 130, "{written}");
}
