//! Repair words typed on the private screen: --repair is read there as on the command line
//! (AUD-012-FUN002). It agrees with an MNC2 record, takes the place of the question for codes
//! without one, and a count it does not take is refused before the first question.

#![cfg(test)]
#![cfg(unix)]
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the shared pseudo-terminal harness starts the CLI and times its answers"
)]

mod common;
#[path = "common/terminal.rs"]
mod terminal;

use terminal::Session;

const PROGRAM: &str = env!("CARGO_BIN_EXE_mnemocode");
const QUESTION: &str = "Enter the encoded seed phrase, a record or the path of a text file:";

/// The public phrase's codes in direct Unicode with three repair words, as Encode writes them.
fn codes() -> String {
    let dir = common::folder("repair-terminal");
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
    String::from_utf8(common::read(&dir, "codes.txt"))
        .unwrap()
        .trim()
        .to_owned()
}

/// The answer typed at Decode's question, started with `args`, and the session there.
fn typed(args: &[&str], answer: &str) -> Session {
    let mut session = Session::start(PROGRAM, args);
    session.wait_for(QUESTION);
    session.wait_for_answer_keys();
    session.press(&format!("{answer}\r"));
    session
}

#[test]
fn the_repair_option_is_read_on_the_private_screen_too() {
    let codes = codes();
    // A record of three repair words, where --repair says six: refused, and asked again.
    let mut session = typed(
        &["decode", "--ask-secrets", "--repair", "6"],
        &format!("MNC2:direct:unicode:12+3:{codes}"),
    );
    session.wait_for("The record names 3 repair words; --repair says otherwise.");
    session.wait_for(QUESTION);
    session.press("\x03");
    let (status, written) = session.end();
    assert_eq!(status, 130, "{written}");
    // An MNC1 record takes none.
    let mut session = typed(
        &["decode", "--ask-secrets", "--repair", "3"],
        &format!("MNC1:direct:unicode:{codes}"),
    );
    session.wait_for("An MNC1 record has no repair words; leave out --repair.");
    session.press("\x03");
    let (status, written) = session.end();
    assert_eq!(status, 130, "{written}");
    // The codes alone with --repair 3: read through them, and no question about them is asked.
    let mut session = typed(
        &[
            "decode",
            "--ask-secrets",
            "--mode",
            "direct",
            "--format",
            "unicode",
            "--repair",
            "3",
        ],
        &codes,
    );
    session.wait_for("The repair words found every code as written.");
    session.press("\x03");
    let (_, written) = session.end();
    assert!(
        !written.contains("Do these codes end with repair words?"),
        "{written}"
    );
}

#[test]
fn a_repair_count_it_does_not_take_is_refused_at_once() {
    let mut session = Session::start(PROGRAM, &["decode", "--ask-secrets", "--repair", "4"]);
    session.wait_for("--repair takes 3 or 6, the repair words the codes end with.");
    let (status, written) = session.end();
    assert_ne!(status, 0, "{written}");
    assert!(!written.contains(QUESTION), "{written}");
}

/// Printed cards end with decoys and hold no repair words, which Encode refuses beside them: a
/// PDF of a 12-word phrase's cards, its decoys included, is read without the question of repair
/// words, whatever their count would allow (AUD-017-UI002).
#[test]
fn printed_cards_are_read_without_asking_for_repair_words() {
    let dir = common::folder("repair-terminal-cards");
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
    let pdf = dir.join("cards.pdf").to_string_lossy().into_owned();
    let mut session = typed(
        &[
            "decode",
            "--ask-secrets",
            "--mode",
            "direct",
            "--format",
            "unicode",
            "--words",
            "12",
        ],
        &pdf,
    );
    session.wait_for("Press Enter to clear this screen.");
    session.press("\r");
    let (status, written) = session.end();
    assert_eq!(status, 0, "{written}");
    assert!(
        !written.contains("Do these codes end with repair words?"),
        "{written}"
    );
}
