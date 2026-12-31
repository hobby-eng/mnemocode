//! Shares given on the private screen: whether their phrase was masked is asked where no option says
//! it, one card names its whole share, and what was left out of a folder is still told once the
//! result is cleared.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![cfg(unix)]
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the pseudo-terminal harness starts the CLI, and the test damages the files it wrote"
)]

mod common;
#[path = "common/terminal.rs"]
mod terminal;

use std::fs;
use std::path::Path;

use mnemocode::self_check::vectors::PUBLIC_MNEMONIC;
use terminal::Session;

const PROGRAM: &str = env!("CARGO_BIN_EXE_mnemocode");
const QUESTION: &str = "Enter the Shamir shares, or the path of a file or folder";
const MORE: &str = "Enter more shares, or the path of a file or folder";
const SEEDSHIFT: &str = "Was Seedshift used before it was split?";
/// The public phrase split 2 of 3 in `mode`, with `more` options.
fn split(folder: &Path, mode: &[&str], more: &[&str]) {
    let split = [
        "sskr-split",
        "--mnemonic-file",
        common::PHRASE,
        "--threshold",
        "2",
        "--shares",
        "3",
        "--mode",
    ];
    common::saved(folder, &[&split[..], mode, more].concat());
}

/// Restore from shares on the private screen with `more` options, in a window that shows a result at
/// once, not by pages.
fn restore(more: &[&str]) -> Session {
    let args = [&["sskr-combine", "--ask-secrets"][..], more].concat();
    let session = Session::start(PROGRAM, &args);
    session.resize(60, 100);
    session
}

/// `path` typed at `question`, for the first shares or more.
fn typed(session: &mut Session, question: &str, path: &Path) {
    session.wait_for(question);
    session.wait_for_answer_keys();
    session.press(&format!("{}\r", path.display()));
}

/// Shares do not tell whether their phrase was masked: without --mode it is asked before them, and
/// the dates after. With --mode it is not (AUD-029-FUN001).
#[test]
fn a_restore_without_a_mode_asks_whether_seedshift_was_used() {
    let folder = common::folder("share-terminal-mode");
    let shares = ["--output", "masked.txt"];
    split(
        &folder,
        &["seedshift", "--dates-file", common::DATES],
        &shares,
    );
    let dates = String::from_utf8(common::read(&folder, common::DATES)).expect("the dates");
    let answered = |mut session: Session| {
        typed(&mut session, QUESTION, &folder.join("masked.txt"));
        session.wait_for("Enter the dates that mask the seed phrase");
        session.wait_for_answer_keys();
        session.press(&format!(
            "{}\r",
            dates.split_whitespace().collect::<Vec<_>>().join(" ")
        ));
        session.wait_for(PUBLIC_MNEMONIC);
        session.left_after_clearing();
    };
    let mut session = restore(&[]);
    session.wait_for(SEEDSHIFT);
    session.press("2");
    answered(session);
    let session = restore(&["--mode", "seedshift"]);
    assert!(!session.written().contains(SEEDSHIFT));
    answered(session);
}

/// Files of a folder that were left out, a damaged image among them, are named on the main screen
/// too: with nothing to ask between, the result would clear the note unread (AUD-029-UI005).
#[test]
fn what_a_folder_left_out_is_told_once_the_result_is_cleared() {
    let folder = common::folder("share-terminal-other");
    split(&folder, &["direct"], &["--qr-dir", "images"]);
    let image = folder.join("images/share-2-qr.png");
    let whole = fs::read(&image).expect("an image");
    fs::write(&image, &whole[..whole.len() / 2]).expect("half of it");
    let mut session = restore(&["--mode", "direct"]);
    typed(&mut session, QUESTION, &folder.join("images"));
    session.wait_for(PUBLIC_MNEMONIC);
    let left = session.left_after_clearing();
    assert!(
        left.contains("1 other file holds nothing that MnemoCode reads."),
        "{left}"
    );
}

/// One card typed stands for its whole share, and the next one completes the set
/// (AUD-028-FUN010).
#[test]
fn a_card_of_each_share_is_enough_on_the_private_screen() {
    let folder = common::folder("share-terminal-cards");
    let cards = [
        "--format",
        "colors",
        "--page-size",
        "business",
        "--cards-dir",
        "cards",
    ];
    split(&folder, &["direct"], &cards);
    let shares = common::names(&folder.join("cards"));
    let card = |number: &str| {
        let share = shares.iter().find(|name| name.ends_with(number));
        folder
            .join("cards")
            .join(share.expect("a share"))
            .join("01.pdf")
    };
    let mut session = restore(&["--mode", "direct"]);
    typed(&mut session, QUESTION, &card("-1-1"));
    typed(&mut session, MORE, &card("-1-2"));
    session.wait_for(PUBLIC_MNEMONIC);
    session.left_after_clearing();
}
