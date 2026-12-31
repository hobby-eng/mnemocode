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

/// The public phrase's codes in direct Unicode with three repair words, as Encode writes them, for
/// the test `name`.
fn codes(name: &str) -> String {
    let dir = common::folder(&format!("repair-terminal-{name}"));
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
    let codes = codes("option");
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

/// The places that the repair words replaced and filled, and what was left to check the result with,
/// are still told once the result is cleared: a direct backup shows its phrase with no question
/// between, which cleared them unread (AUD-029-UI004).
#[test]
fn what_the_repair_words_did_is_told_once_the_result_is_cleared() {
    let codes = codes("told");
    let mut damaged: Vec<&str> = codes.split_whitespace().collect();
    damaged[1] = damaged[14];
    damaged[4] = "?";
    let args = [
        "decode",
        "--ask-secrets",
        "--mode",
        "direct",
        "--format",
        "unicode",
        "--repair",
        "3",
    ];
    let mut session = typed(&args, &damaged.join(" "));
    session.resize(60, 100);
    session.wait_for("12. about");
    let left = session.left_after_clearing();
    for told in [
        "the code at place 2.",
        "the code at place 5.",
        "Read 14 of 15 codes",
    ] {
        assert!(left.contains(told), "{left}");
    }
}

/// A wallet given for complete codes is compared with the phrase they give, and a wallet that is
/// another's is a warning that stays (AUD-029-UI001).
#[test]
fn a_wallet_given_for_complete_codes_is_compared_with_their_phrase() {
    let codes = codes("wallet");
    let codes: Vec<&str> = codes.split_whitespace().take(12).collect();
    let decoded = |fingerprint: &str| {
        let args = [
            "decode",
            "--ask-secrets",
            "--mode",
            "direct",
            "--format",
            "unicode",
            "--master-fingerprint",
            fingerprint,
        ];
        let mut session = typed(&args, &codes.join(" "));
        session.resize(60, 100);
        session.wait_for("12. about");
        session
    };
    let mut session = decoded("73c5da0a");
    session.wait_for("matches the master fingerprint given");
    assert!(
        !session
            .left_after_clearing()
            .contains("Nothing shown here matches")
    );
    let left = decoded("73c5da0b").left_after_clearing();
    let mismatch = "Nothing shown here matches the master fingerprint given";
    assert!(left.contains(mismatch), "{left}");
}

/// Marked codes that the encoded fingerprint found have met no wallet yet: one given besides is
/// compared with the phrase they decode to (AUD-029-UI001).
#[test]
fn codes_found_by_the_encoded_fingerprint_are_compared_with_the_wallet_given() {
    // The public phrase of the test below, masked with MnemoCode's Seedshift and 14-07-1789.
    let marked = "4FB5 758A 54E9 6E20 760B ? 649E 5FBD 5BE8 66FC 81DF 6C42";
    let decoded = |fingerprint: &str| {
        let args = [
            "decode",
            "--ask-secrets",
            "--mode",
            "seedshift",
            "--encoded-fingerprint",
            "ac2986f8",
            "--master-fingerprint",
            fingerprint,
        ];
        let mut session = typed(&args, marked);
        session.resize(60, 100);
        session.wait_for("Enter the dates that mask the seed phrase");
        session.wait_for_answer_keys();
        session.press("14-07-1789\r");
        session.wait_for("12. yellow");
        session
    };
    let mut session = decoded("b8688df1");
    session.wait_for("matches the master fingerprint given");
    session.left_after_clearing();
    let left = decoded("00000001").left_after_clearing();
    let mismatch = "Nothing shown here matches the master fingerprint given";
    assert!(left.contains(mismatch), "{left}");

    // Of the two phrases that Original Seedshift codes give, the wallet picks its own.
    let mut args = vec!["decode", "--ask-secrets", "--mode", "seedshift-legacy"];
    args.extend(["--encoded-fingerprint", "698b721a"]);
    args.extend(["--master-fingerprint", "b8688df1"]);
    let marked = "5370 758A 8870 68F1 760B 905E ? 5FBD 7ADF 5021 81DF 77EE";
    let mut session = typed(&args, marked);
    session.resize(60, 100);
    session.wait_for("Enter the dates that mask the seed phrase");
    session.wait_for_answer_keys();
    session.press("04-07-1776\r");
    session.wait_for("12. yellow");
    session.wait_for("matches the master fingerprint given");
    let left = session.left_after_clearing();
    assert!(!left.contains(mismatch), "{left}");
}

/// Of the two phrases that marked Original Seedshift codes give, the wallet that found the codes has
/// picked one: it alone is shown, and no last word is asked (AUD-029-FUN003).
#[test]
fn marked_codes_found_by_the_wallet_show_the_phrase_it_matched() {
    let dir = common::folder("repair-terminal-legacy");
    // A public vector of BIP39 and a date that give two phrases, only one of them the wallet's.
    let phrase = "legal winner thank year wave sausage worth useful legal winner thank yellow";
    std::fs::write(dir.join("legal.txt"), phrase).expect("a phrase");
    std::fs::write(dir.join("date.txt"), "04-07-1776\n").expect("a date");
    common::saved(
        &dir,
        &[
            "encode",
            "--mode",
            "seedshift-legacy",
            "--mnemonic-file",
            "legal.txt",
            "--dates-file",
            "date.txt",
            "--format",
            "unicode",
            "--output",
            "codes.txt",
        ],
    );
    // Without repair words the codes are saved run together.
    let codes = common::read(&dir, "codes.txt");
    let whole: Vec<&str> = codes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|code| std::str::from_utf8(code).expect("text"))
        .collect();
    let mut marked = whole.clone();
    marked[9] = "?";
    // Complete codes are answered by the wallet the same way.
    for typed_codes in [marked.join(" "), whole.join(" ")] {
        let args = [
            "decode",
            "--ask-secrets",
            "--mode",
            "seedshift-legacy",
            "--format",
            "unicode",
            "--master-fingerprint",
            "b8688df1",
        ];
        let mut session = typed(&args, &typed_codes);
        session.resize(60, 100);
        session.wait_for("Enter the dates that mask the seed phrase");
        session.wait_for_answer_keys();
        session.press("04-07-1776\r");
        session.wait_for("12. yellow");
        let written = session.written();
        assert!(!written.contains("The wallet tells which"), "{written}");
        assert!(!written.contains("last word"), "{written}");
        session.left_after_clearing();
    }
}
