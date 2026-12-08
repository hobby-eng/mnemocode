//! The command line at a terminal (the `pty` gate, docs/design/architect/GATES.md): a
//! pseudo-terminal drives the program as a person does, on the public test phrase only.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![cfg(unix)]
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test runs the program, times it and writes public inputs to a folder of its own"
)]

#[path = "common/terminal.rs"]
mod terminal;

#[path = "common/changed.rs"]
mod changed;

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use mnemocode::self_check::vectors::PUBLIC_UNICODE_CODES;
use terminal::{Session, Setting};

const PROGRAM: &str = env!("CARGO_BIN_EXE_mnemocode");
const PHRASE: &str =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const ENTER_PRIVATE_SCREEN: &str = "\x1b[?1049h";
const LEAVE_PRIVATE_SCREEN: &str = "\x1b[?1049l";
/// A file of the test's own folder, for `name`.
fn file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
}

/// The menu at its first question.
fn at_the_menu() -> Session {
    terminal::at_the_menu(PROGRAM)
}

/// `decode --ask-secrets` at its first question.
fn at_the_first_question() -> Session {
    let mut session = Session::start(PROGRAM, &["decode", "--ask-secrets"]);
    session.wait_for_answer_keys();
    session
}

#[test]
fn a_secret_command_runs_on_the_private_screen_and_clears_it() {
    let mut session = Session::start(
        PROGRAM,
        &[
            "encode",
            "--ask-secrets",
            "--mode",
            "direct",
            "--format",
            "unicode",
        ],
    );
    session.wait_for(ENTER_PRIVATE_SCREEN);
    session.wait_for_answer_keys();
    session.press(&format!("{PHRASE}\r"));
    // The result and the question under it are more than 24 rows: the result is shown first.
    session.wait_for("Enter done");
    session.press("\r");
    session.wait_for("Check the backup now?");
    session.press("2");
    session.wait_for("Press Enter to clear this screen.");
    session.press("\r");
    let (status, written) = session.end();
    assert_eq!(status, 0, "{written}");
    let left = written
        .rfind(LEAVE_PRIVATE_SCREEN)
        .expect("left the screen");
    assert!(written[left..].contains("The screen with the result was cleared."));
    assert!(!written[left..].contains("abandon"));
}

#[test]
fn a_result_sent_to_a_file_stays_off_the_screen() {
    let out = file("result.txt");
    let _absent = fs::remove_file(&out);
    let line = format!(
        "exec '{PROGRAM}' encode --ask-secrets --mode direct --format unicode --backup-check no > '{}'",
        out.display()
    );
    let mut session = Session::start("/bin/sh", &["-c", &line]);
    session.wait_for_answer_keys();
    session.press(&format!("{PHRASE}\r"));
    session.wait_for("Press Enter to clear this screen.");
    session.press("\r");
    let (status, written) = session.end();
    assert_eq!(status, 0, "{written}");
    assert!(!written.contains("7684"), "{written}");
    let saved = fs::read_to_string(&out).expect("the output");
    assert!(saved.contains("7684"), "{saved}");
}

#[test]
fn a_pipe_typed_as_a_file_name_is_refused_at_once() {
    // A named pipe that no program writes to: opening it to read would wait for ever, and hold
    // the question and Ctrl+C with it (AUD-039-API002).
    let pipe = file("no-writer.pipe");
    let _ = fs::remove_file(&pipe);
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.is_ok_and(|status| status.success()), "mkfifo");
    for (option, missing, prompt) in [
        ("--input-file", "missing.txt", "Enter the record file name:"),
        ("--qr-file", "missing.png", "Enter the QR code file name:"),
    ] {
        let missing = file(missing);
        let mut session = Session::start(
            PROGRAM,
            &[
                "decode",
                "--ask-secrets",
                "--mode",
                "direct",
                "--format",
                "unicode",
                option,
                missing.to_str().unwrap_or_default(),
            ],
        );
        session.wait_for("Read another file");
        session.press("1");
        session.wait_for(prompt);
        session.press(&format!("{}\r", pipe.display()));
        session.wait_for("could not be read");
        session.press("\x03");
        let (status, written) = session.end();
        assert_eq!(status, 130, "{written}");
    }
}

#[test]
fn ctrl_c_cancels_and_leaves_the_private_screen() {
    let mut session = at_the_first_question();
    session.press("\x03");
    let (status, written) = session.end();
    assert_eq!(status, 130, "{written}");
    assert!(written.contains(LEAVE_PRIVATE_SCREEN), "{written}");
    assert!(written.contains("Cancelled."), "{written}");
}

#[test]
fn each_signal_ends_with_its_shell_status() {
    for (signal, expected) in [("INT", 130), ("QUIT", 130), ("TERM", 143), ("HUP", 129)] {
        let session = at_the_first_question();
        session.signal(signal);
        let (status, written) = session.end_after(&format!("SIG{signal}"));
        assert_eq!(status, expected, "{signal}: {written}");
        assert!(
            written.contains(LEAVE_PRIVATE_SCREEN),
            "{signal}: {written}"
        );
    }
}

#[test]
fn an_abort_leaves_the_private_screen() {
    let session = at_the_first_question();
    // On macOS the first program of a session runs its command in a copy, which shows the screen.
    if cfg!(target_os = "macos") {
        session.signal_child("ABRT");
    } else {
        session.signal("ABRT");
    }
    let (status, written) = session.end();
    assert_ne!(status, 0, "{written}");
    // An abort drops nothing: its handler clears and leaves the screen and shows the cursor.
    assert!(
        written.contains("\x1b[2J\x1b[H\x1b[?1049l\x1b[?25h"),
        "{written}"
    );
}

/// An abort between the private screen's mark and the write that enters or leaves it still leaves
/// it: the mark covers every moment the screen may be up. The tests' builds abort at the step that
/// `MNEMOCODE_TEST_ABORT_AT` names; the last switch of the screen written is a leave.
#[test]
fn an_abort_at_either_edge_of_the_private_screen_leaves_it() {
    // A worker marks no screen, its parent leaves it, and the worker gets none of the test's
    // variables (MNEMOCODE_TEST_WORKER, as os/env.rs reads it): the run without one checks this.
    if std::env::var_os("MNEMOCODE_TEST_WORKER").is_some_and(|value| value == "1") {
        return;
    }
    for point in ["enter", "leave"] {
        let abort_at = format!("MNEMOCODE_TEST_ABORT_AT={point}");
        let mut session = Session::start("env", &[&abort_at, PROGRAM, "decode", "--ask-secrets"]);
        if point == "leave" {
            session.wait_for_answer_keys();
            session.press("\x03");
        }
        let (status, written) = session.end();
        assert_ne!(status, 0, "{point}: {written:?}");
        let entered = written.rfind("\x1b[?1049h");
        let left = written.rfind("\x1b[?1049l");
        assert!(
            left.is_some_and(|left| entered.is_none_or(|entered| left > entered)),
            "{point}: {written:?}"
        );
    }
}

/// A switch of the private screen that the terminal refuses is not taken for done: a refused enter
/// ends the command before any secret is asked, and a refused leave is said, with no summary, and
/// the command's end leaves the screen from its mark. The tests' builds take the switch that
/// `MNEMOCODE_TEST_REFUSE_SWITCH` names as refused (AUD-017-SEC001).
#[test]
fn a_refused_switch_of_the_private_screen_is_not_taken_for_done() {
    // A worker gets none of the test's variables, as in the test of an abort above.
    if std::env::var_os("MNEMOCODE_TEST_WORKER").is_some_and(|value| value == "1") {
        return;
    }
    let refused = "MNEMOCODE_TEST_REFUSE_SWITCH=enter";
    let session = Session::start("env", &[refused, PROGRAM, "decode", "--ask-secrets"]);
    let (status, written) = session.end();
    assert_eq!(status, 1, "{written:?}");
    assert!(
        written.contains("The terminal did not take the switch"),
        "{written:?}"
    );
    // No question came: its keys say how to cancel.
    assert!(!written.contains(" to cancel"), "{written:?}");
    let refused = "MNEMOCODE_TEST_REFUSE_SWITCH=leave";
    let arguments = [
        refused,
        PROGRAM,
        "encode",
        "--ask-secrets",
        "--mode",
        "direct",
        "--format",
        "unicode",
        "--backup-check",
        "no",
    ];
    let mut session = Session::start("env", &arguments);
    session.wait_for_answer_keys();
    session.press(&format!("{PHRASE}\r"));
    session.wait_for("Press Enter to clear this screen.");
    session.press("\r");
    let (status, written) = session.end();
    assert_eq!(status, 1, "{written:?}");
    let entered = written
        .rfind(ENTER_PRIVATE_SCREEN)
        .expect("entered the screen");
    let left = written
        .rfind("\x1b[2J\x1b[H\x1b[?1049l\x1b[?25h")
        .expect("left the screen at the end");
    assert!(left > entered, "{written:?}");
    assert!(written[left..].contains("The terminal did not take the switch"));
    assert!(!written.contains("The screen with the result was cleared."));
}

#[test]
fn a_stopped_command_goes_on_where_it_was() {
    let mut session = at_the_first_question();
    session.signal("TSTP");
    thread::sleep(Duration::from_millis(200));
    session.signal("CONT");
    session.press("\x03");
    let (status, written) = session.end();
    assert_eq!(status, 130, "{written}");
}

#[test]
fn keys_typed_ahead_answer_nothing() {
    let mut session = Session::start(PROGRAM, &["decode", "--ask-secrets"]);
    session.press("typed ahead\r");
    session.wait_for_answer_keys();
    let screen = session.from;
    session.press("\x03");
    let (status, written) = session.end();
    assert_eq!(status, 130, "{written}");
    assert!(!written[screen..].contains("typed ahead"), "{written}");
}

#[test]
fn what_does_not_fit_is_shown_by_pages() {
    let shares = file("marked-shares.txt");
    let first = "1289 1955 1971 ? 1916 1373 1409 443 364 1511 219 537 945 1539 1030 1247 609 1655 1661 543 1665";
    let second = "1867 166 26 1886 920 572 1724 100 1966 612 795 29 1422 661 1840 1553 1660 1876 1908 1623 1409";
    fs::write(&shares, format!("{first};{second}")).expect("the shares");
    let mut session = Session::start(PROGRAM, &["sskr-export", "--ask-secrets"]);
    // A window lower than the repaired shares with their notes.
    session.resize(18, 80);
    session.wait_for_answer_keys();
    session.press(&format!("{}\r", shares.display()));
    session.wait_for("Page 1/2");
    session.press("\x1b[B");
    session.wait_for("Page 2/2");
    session.press("\r");
    session.wait_for("Press Enter to clear this screen.");
    session.press("\r");
    let (status, written) = session.end();
    assert_eq!(status, 0, "{written}");
}

#[test]
fn a_wrong_answer_in_any_script_is_asked_again() {
    for wrong in ["файл", "файл.txt", "的的的 的", "file:файл"] {
        let mut session = at_the_first_question();
        session.press(&format!("{wrong}\r"));
        session.wait_for_answer_keys();
        session.press("\x03");
        let (status, written) = session.end();
        assert_eq!(status, 130, "{wrong}: {written}");
    }
}

#[test]
fn sigterm_during_a_save_leaves_no_staging_folder() {
    let folder = file("terminated");
    let _absent = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("a folder");
    let phrase = file("terminated-phrase.txt");
    fs::write(&phrase, PHRASE).expect("the phrase");
    let phrase = phrase.to_string_lossy().into_owned();
    let pdf = folder.join("cards.pdf").to_string_lossy().into_owned();
    let images = folder.join("images").to_string_lossy().into_owned();
    let mut session = Session::start(
        PROGRAM,
        &[
            "encode",
            "--mnemonic-file",
            &phrase,
            "--mode",
            "direct",
            "--format",
            "colors",
            "--pdf",
            &pdf,
            "--images-dir",
            &images,
        ],
    );
    session.wait_for("Saved PDF");
    session.signal("TERM");
    let (status, written) = session.end();
    assert_eq!(status, 143, "{written}");
    let left: Vec<String> = fs::read_dir(&folder)
        .expect("the folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.starts_with('.'))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn the_menu_runs_a_lookup_and_offers_another() {
    let mut session = at_the_menu();
    session.press("8");
    session.wait_for("What do you want to look up?");
    session.press("1");
    session.wait_for("Enter a word: ");
    session.press("abandon\r");
    session.wait_for("mnemocode table --word abandon");
    session.wait_for("Press Enter for another lookup");
    session.press("\x1b");
    exit_menu(session);
}

#[test]
fn the_menu_reads_an_address_as_every_coin_of_its_form_with_no_coin_asked() {
    let mut session = at_the_menu();
    session.press("6");
    session.wait_for("What is forgotten?");
    session.press("3");
    session.wait_for("Where is the encoded seed phrase?");
    session.press("2");
    session.wait_for("How many words");
    session.press("1");
    session.wait_for("Which Seedshift was used?");
    session.press("1");
    session.wait_for("How can MnemoCode recognise the wallet?");
    session.press("2");
    // A wrong EIP-55 checksum is the reason of the coins whose form the address has.
    session.wait_for("(one of the first receiving ones): ");
    session.press("0x9858efFD232B4033E47d90003D41EC34EcaEda94\r");
    session.wait_for("EIP-55 checksum");
    session.press("0x9858EfFD232B4033E47d90003D41EC34EcaEda94\r");
    session.wait_for("Compare with how many addresses");
    session.press("\r");
    session.wait_for("--coin-address 0x9858EfFD232B4033E47d90003D41EC34EcaEda94 --scan-gap 20");
    let written = cancelled_back_to_the_menu(session);
    assert!(!written.contains("Which coin"), "{written}");
}

/// What the program wrote, once the command that the menu started is cancelled at its first secret
/// question and the menu, back again, is left with q.
fn cancelled_back_to_the_menu(mut session: Session) -> String {
    // The command's own question, on its private screen.
    session.wait_for(ENTER_PRIVATE_SCREEN);
    session.wait_for_answer_keys();
    session.press("\x03");
    session.wait_for("Choose an action");
    session.press("q");
    let (status, written) = session.end();
    assert_eq!(status, 0, "{written}");
    written
}

#[test]
fn a_cancelled_command_comes_back_to_the_menu() {
    let mut session = at_the_menu();
    session.press("5");
    session.wait_for("Was Seedshift used");
    session.press("1");
    cancelled_back_to_the_menu(session);
}

#[test]
fn a_damaged_build_stops_before_any_question() {
    let damaged = file("damaged-mnemocode");
    changed::changed_copy(Path::new(PROGRAM), b"youthzebrazoo", b'e', &damaged);
    let program = damaged.to_string_lossy().into_owned();
    // Nothing is made for the outputs either, not even the missing folders above a file.
    let folder = file("damaged-outputs");
    let _absent = fs::remove_dir_all(&folder);
    let output = folder.join("2026").join("codes.txt");
    let output = output.to_string_lossy();
    let session = Session::start(&program, &["encode", "--ask-secrets", "--output", &output]);
    let (status, written) = session.end();
    assert_eq!(status, 1, "{written}");
    assert!(
        written.contains("MnemoCode core self-test failed."),
        "{written}"
    );
    assert!(!written.contains(ENTER_PRIVATE_SCREEN), "{written}");
    assert!(!folder.exists(), "{written}");
}

/// `args` at a terminal that says TERM=dumb.
fn on_a_dumb_terminal(args: &[&str]) -> (u32, String) {
    let setting = Setting {
        rows: 24,
        columns: 80,
        term: "dumb",
        folder: Path::new(env!("CARGO_TARGET_TMPDIR")),
    };
    Session::start_with(&setting, PROGRAM, args).end()
}

#[test]
fn a_secret_result_is_refused_at_a_terminal_that_says_dumb() {
    let phrase = file("dumb-phrase.txt");
    fs::write(&phrase, PHRASE).expect("a file");
    let phrase = phrase.to_string_lossy();
    let (status, written) = on_a_dumb_terminal(&[
        "encode",
        "--mnemonic-file",
        &phrase,
        "--mode",
        "direct",
        "--format",
        "3",
    ]);
    assert_eq!(status, 1, "{written}");
    assert!(
        written.contains("cannot show it on a private screen"),
        "{written}"
    );
    assert!(!written.contains("7684"), "{written}");
}

#[test]
fn a_secret_result_of_ask_secrets_is_refused_where_no_question_is_asked() {
    let record = file("dumb-asked-record.txt");
    fs::write(&record, PUBLIC_UNICODE_CODES.join(" ")).expect("a file");
    let record = record.to_string_lossy();
    let (status, written) = on_a_dumb_terminal(&[
        "decode",
        "--ask-secrets",
        "--input-file",
        &record,
        "--mode",
        "direct",
    ]);
    assert_eq!(status, 1, "{written}");
    assert!(
        written.contains("--ask-secrets needs a terminal that can clear its screen"),
        "{written}"
    );
    assert!(!written.contains("abandon"), "{written}");
}

#[test]
fn a_line_of_a_result_stays_off_a_terminal_that_has_no_private_screen() {
    let (phrase, out) = (file("error-phrase.txt"), file("error-result.txt"));
    fs::write(&phrase, PHRASE).expect("a file");
    let _absent = fs::remove_file(&out);
    let line = format!(
        "exec {PROGRAM} encode --mnemonic-file {} --mode direct --format 5 --cards </dev/null >{}",
        phrase.display(),
        out.display()
    );
    let (status, written) = Session::start("/bin/sh", &["-c", &line]).end();
    assert_eq!(status, 0, "{written}");
    assert!(!written.contains("#000064"), "{written}");
    let saved = fs::read_to_string(&out).expect("the result");
    assert_eq!(saved.matches("#000064").count(), 2, "{saved}");
    assert!(!saved.contains('\u{1b}'), "{saved}");
}

#[test]
fn re_encode_needs_its_terminal_before_its_first_question() {
    let (status, written) = on_a_dumb_terminal(&["re-encode", "--ask-secrets"]);
    assert_eq!(status, 1, "{written}");
    assert!(
        written.contains("--ask-secrets needs a terminal that can clear its screen"),
        "{written}"
    );
    assert!(!written.contains("Which form"), "{written}");
}

#[test]
fn re_encode_checks_what_is_given_before_its_first_question() {
    for (given, refusal) in [
        (
            vec!["--master-fingerprint", "zz"],
            "A master fingerprint must be eight hexadecimal characters.",
        ),
        (vec!["--old-mode", "nope"], "The old backup:"),
        (
            vec!["--bip39-passphrase-file", "no-such-file.txt"],
            "The BIP39 passphrase file could not be read.",
        ),
    ] {
        let mut args = vec!["re-encode", "--ask-secrets"];
        args.extend(given);
        let (status, written) = Session::start(PROGRAM, &args).end();
        assert_eq!(status, 1, "{written}");
        assert!(written.contains(refusal), "{written}");
        assert!(!written.contains("Which form"), "{written}");
    }
}

#[test]
fn menu_seedshift_dates_are_asked_after_the_settings_and_cancel_privately() {
    for version in ["1", "2"] {
        let mut session = at_the_menu();
        session.press("1");
        session.wait_for("Which form should the seed phrase take?");
        session.press("3");
        session.wait_for("Use Seedshift?");
        session.press(version);
        // Either Seedshift can be split: shares come next, and the dates only once every setting
        // is answered and the folders are closed to writing. Only MnemoCode Seedshift takes
        // repair words.
        shown_on_the_screen_only(&mut session, version == "1");
        session.wait_for("DD-MM-YYYY, separated by spaces):");
        session.wait_for(" back · ");
        let written = session.written();
        let (settings, dates) = (written.find("Add a QR code?"), written.find("DD-MM-YYYY"));
        assert!(settings < dates, "{written}");
        session.press("not-a-date\r");
        session.wait_for("DD-MM-YYYY, separated by spaces):");
        session.wait_for(" back · ");
        session.press("23-09-2026\r");
        session.wait_for("Enter the seed phrase");
        session.press("\x03");
        session.wait_for("Choose an action");
        session.press("q");
        let (status, written) = session.end();
        assert_eq!(status, 0, "{written}");
        let outside = written.rsplit("\x1b[?1049l").next().unwrap();
        assert!(!outside.contains("23-09-2026"), "{outside}");
    }
}

#[test]
fn share_creation_asks_its_dates_after_its_settings() {
    let mut session = at_the_menu();
    session.press("4");
    session.wait_for("Use Seedshift before splitting?");
    session.press("1");
    session.wait_for("How should each share be written?");
    session.wait_for(" back · ");
    assert!(!session.written().contains("DD-MM-YYYY"));
    session.press("\x1b");
    exit_menu(session);
}

#[test]
fn configure_rejects_conflicting_options_and_requires_private_input() {
    for arguments in [
        vec!["encode", "--configure"],
        vec!["encode", "--configure", "--ask-secrets", "--mode", "direct"],
        vec![
            "stitch",
            "--configure",
            "--ask-secrets",
            "--picture",
            "ignored.png",
        ],
    ] {
        let (status, written) = Session::start(PROGRAM, &arguments).end();
        assert_eq!(status, 1, "{written}");
        assert!(
            written.contains("Use --configure with --ask-secrets"),
            "{written}"
        );
        assert!(!written.contains("dates that mask"), "{written}");
    }
}

/// A new backup's settings after Seedshift: no repair words where `repair` says they are asked
/// (codes of one word each, not in the Original Seedshift), no shares, no sheet for heirs, and where
/// it is saved the screen only (printable cards, ticked by default, unticked), with no QR code.
fn shown_on_the_screen_only(session: &mut Session, repair: bool) {
    if repair {
        session.wait_for("Add repair words?");
        session.press("1");
    }
    session.wait_for("Split it into Shamir shares?");
    session.press("1");
    session.wait_for("Instructions for your heirs?");
    session.press("1");
    session.wait_for("Where should the result be saved?");
    session.press("2");
    session.press("\r");
    session.wait_for("Add a QR code?");
    session.press("1");
}

/// `re-encode --ask-secrets` at its second question, a form chosen.
fn at_the_second_question_of_a_new_backup() -> Session {
    let mut session = Session::start(PROGRAM, &["re-encode", "--ask-secrets"]);
    session.wait_for("Which form should the seed phrase take?");
    session.press("3");
    session.wait_for("Use Seedshift?");
    session
}

#[test]
fn escape_in_a_new_backup_goes_back_to_its_first_question_and_cancels_there() {
    let mut session = at_the_second_question_of_a_new_backup();
    session.press("\x1b");
    session.wait_for("Which form should the seed phrase take?");
    session.press("\x1b");
    let (status, written) = session.end();
    assert_eq!(status, 130, "{written}");
}

#[test]
fn the_old_backup_is_not_asked_under_the_heading_of_the_new_one() {
    let mut session = at_the_second_question_of_a_new_backup();
    session.press("3");
    shown_on_the_screen_only(&mut session, true);
    session.wait_for("Enter the encoded seed phrase, a record or the path of a text file:");
    let written = session.written();
    let last_page = written.rsplit("\x1b[2J").next().expect("a page");
    assert!(!last_page.contains("New backup"), "{last_page}");
    session.press("\x03");
    session.end();
}

/// The menu at the last question of a new color backup: where it is saved.
fn at_where_a_color_backup_is_saved() -> Session {
    terminal::at_where_a_color_backup_is_saved(PROGRAM)
}

#[test]
fn a_detail_of_a_card_is_taken_as_it_is_typed() {
    let mut session = at_where_a_color_backup_is_saved();
    // Printable cards, ticked by default after the record file.
    session.press("\r");
    session.wait_for("Which kind of file?");
    session.press("1");
    session.wait_for("How should the cards be laid out?");
    session.press("4");
    // The one folder of the task's files, asked the first time one is saved: Enter keeps the
    // folder the program started in.
    session.wait_for("Enter the folder for the files");
    session.press("\r");
    session.wait_for("Which card design?");
    session.press("5");
    session.wait_for("Add a QR code?");
    session.press("1");
    session.wait_for("Type your own details for the cards?");
    session.press("2");
    session.wait_for("Enter the name, in Latin letters");
    session.press("Alice Example\r");
    session.wait_for("Alice Example");
    session.wait_for("Enter the role");
    session.press("\x03");
    session.wait_for("Choose an action");
    session.press("q");
    let (status, written) = session.end();
    assert_eq!(status, 0, "{written}");
    assert!(
        !written.contains("no valid answer is that long"),
        "{written}"
    );
}

#[test]
fn an_ending_signal_stops_a_save_before_it_is_published() {
    let folder = file("stopped-preview");
    let _absent = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("a folder");
    let mut program = terminal::colour::plain(&mut std::process::Command::new(PROGRAM))
        .args(["preview", "--all", "--pdf", "cancel.pdf"])
        .current_dir(&folder)
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("the program runs");
    // Well inside the drawing of thirteen designs.
    thread::sleep(Duration::from_millis(500));
    let sent = std::process::Command::new("kill")
        .args(["-s", "INT", &program.id().to_string()])
        .status()
        .expect("kill runs");
    assert!(sent.success());
    let status = program.wait().expect("the program ends");
    assert_eq!(status.code(), Some(130));
    let left: Vec<_> = fs::read_dir(&folder).expect("a folder").collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_question_refuses_one_byte_past_its_limit_and_takes_an_answer_at_it() {
    // recover-word asks first whether a list may be kept, as its isolation comes before the words.
    let at_the_question = |args: &[&str], question: &str| {
        let mut session = Session::start(PROGRAM, args);
        if args[0] == "recover-word" {
            session.wait_for("Save a list of the candidates if too many fit to show?");
            session.press("1");
        }
        session.wait_for(question);
        session
    };
    for (args, question, limit) in [
        (
            vec!["decode", "--ask-secrets", "--mode", "direct"],
            "Enter the encoded seed phrase, a record or the path of a text file:",
            64 * 1024,
        ),
        (
            vec!["recover-word", "--ask-secrets"],
            "? for each forgotten word:",
            32 * 1024,
        ),
    ] {
        let mut past = at_the_question(&args, question);
        past.press(&"a".repeat(limit + 1));
        past.wait_for(&format!("An answer is longer than {limit} bytes"));
        past.press("\x03");
        past.end();
        let mut at = at_the_question(&args, question);
        at.press(&"a".repeat(limit));
        at.press("\r");
        // Asked again, for what the answer is and not for its length.
        at.wait_for(question);
        let written = at.written();
        assert!(
            !written.contains("no valid answer is that long"),
            "{written}"
        );
        at.press("\x03");
        at.end();
    }
}

#[test]
fn the_rest_of_a_paste_reaches_no_shell_when_a_prompt_ends_the_program() {
    let (phrase, left) = (file("paste-phrase.txt"), file("paste-left.txt"));
    fs::write(&phrase, PHRASE).expect("a file");
    let _absent = fs::remove_file(&left);
    let line = format!(
        "{PROGRAM} decode --mnemonic-file {} --input-file {} --mode direct; \
         stty -icanon min 0 time 5; dd of={} bs=1 count=4096 2>/dev/null; echo finished",
        phrase.display(),
        phrase.display(),
        left.display()
    );
    let line = line.replace(&format!("--mnemonic-file {} ", phrase.display()), "");
    let mut session = Session::start("/bin/sh", &["-c", &line]);
    // A window of today's usual size, where a result shows at once, not by pages.
    session.resize(60, 100);
    session.wait_for("Press Enter to clear this screen.");
    session.press(&format!("\r{}", "abandon ".repeat(60)));
    session.wait_for("finished");
    let (status, written) = session.end();
    assert_eq!(status, 0, "{written}");
    let left = fs::read(&left).expect("what the shell would read");
    assert!(left.is_empty(), "{}", String::from_utf8_lossy(&left));
}

#[test]
fn ctrl_c_typed_with_an_answer_still_cancels() {
    let mut session = at_the_menu();
    session.press("8\x03");
    let (status, written) = session.end();
    assert_eq!(status, 130, "{written}");
    assert!(written.contains("Cancelled."), "{written}");
}

/// Whether the program of `session` catches the stop signal, by the system's view of it.
#[cfg(target_os = "linux")]
fn catches_a_stop(session: &Session) -> bool {
    let status = fs::read_to_string(format!("/proc/{}/status", session.process()));
    let caught = status
        .expect("its status")
        .lines()
        .find_map(|line| line.strip_prefix("SigCgt:\t").map(str::to_owned))
        .expect("the signals it catches");
    let caught = u64::from_str_radix(&caught, 16).expect("a mask");
    caught & (1 << (libc::SIGTSTP - 1)) != 0
}

#[cfg(target_os = "linux")]
#[test]
fn a_stop_is_left_to_the_system_unless_raw_mode_has_a_terminal_to_restore() {
    let mut question = at_the_first_question();
    assert!(catches_a_stop(&question));
    question.press("\x03");
    question.end();
    let working = Session::start(PROGRAM, &["self-test"]);
    // The first row of the report is written when the checks are done: the process is at work.
    thread::sleep(Duration::from_millis(100));
    let caught = catches_a_stop(&working);
    working.signal("KILL");
    assert!(!caught);
}

/// `encode --sskr` on a terminal of `rows` and 60 columns at the pages of its result.
fn at_the_pages_of_shares(rows: u16) -> Session {
    let setting = Setting {
        rows,
        columns: 60,
        term: "xterm-256color",
        folder: Path::new(env!("CARGO_TARGET_TMPDIR")),
    };
    let args = [
        "encode",
        "--sskr",
        "--ask-secrets",
        "--mode",
        "direct",
        "--threshold",
        "3",
        "--shares",
        "5",
    ];
    let mut session = Session::start_with(&setting, PROGRAM, &args);
    session.wait_for_answer_keys();
    session.press(&format!("{PHRASE}\r"));
    session
}

#[test]
fn the_pages_of_a_result_are_drawn_again_at_a_new_size_without_a_key() {
    let mut session = at_the_pages_of_shares(12);
    session.wait_for("Page 1/");
    session.resize(9, 40);
    session.wait_for("Page 1/9");
    session.press("\x03");
    session.end();
}

#[test]
fn the_questions_under_an_encoded_result_keep_its_beginning() {
    let setting = Setting {
        rows: 24,
        columns: 80,
        term: "xterm-256color",
        folder: Path::new(env!("CARGO_TARGET_TMPDIR")),
    };
    let args = [
        "encode",
        "--ask-secrets",
        "--mode",
        "direct",
        "--format",
        "unicode",
    ];
    let mut session = Session::start_with(&setting, PROGRAM, &args);
    session.wait_for_answer_keys();
    let phrase = format!("{}art", "abandon ".repeat(23));
    session.press(&format!("{phrase}\r"));
    session.wait_for("Page 1/");
    session.press("\r");
    session.wait_for("Check the backup now?");
    let written = session.written();
    let page = written
        .rsplit("\x1b[2J")
        .next()
        .expect("the page under the pages");
    assert!(page.contains("Encoded result"), "{page}");
    session.press("\x03");
    session.end();
}

fn exit_menu(session: Session) {
    terminal::exit_menu(session);
}

// One choice of how a QR code shows its data, as --qr-hidden makes it for every QR code: with a
// QR code image ticked beside cards, the sheets follow the image's choice instead of asking again.
#[test]
fn cards_beside_a_qr_code_image_follow_its_hidden_choice() {
    let mut session = at_where_a_color_backup_is_saved();
    // Printable cards, ticked by default; the QR code is one question after the design: hidden
    // data on the sheets and as a PNG file, then the details whose contact a scanner shows.
    session.press("\r");
    session.wait_for("Which kind of file?");
    session.press("1");
    session.wait_for("How should the cards be laid out?");
    session.press("1");
    session.wait_for("How should the sheets be turned?");
    session.press("1");
    session.wait_for("Enter the folder for the files");
    session.press("\r");
    session.wait_for("Which card design?");
    session.press("1");
    session.wait_for("Add a QR code?");
    session.wait_for("7  With hidden data, PNG file only");
    session.press("6");
    session.wait_for("QR code     With hidden data, PDF + PNG file");
    session.wait_for("Type your own details for the cards?");
    session.press("\x03");
    session.wait_for("Choose an action");
    session.press("q");
    let (status, written) = session.end();
    assert_eq!(status, 0, "{written}");
}
