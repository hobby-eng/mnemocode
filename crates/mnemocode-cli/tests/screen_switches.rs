//! The private screen's switches where they go wrong (the `pty` gate, as pty.rs): an abort between
//! the mark and the switch, and a switch the terminal refuses. Each run gives the tests' builds a
//! variable that asks for the abort or the refusal; the public test phrase only.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![cfg(unix)]
// The variables work in the tests' builds only, so a release build skips these tests.
#![cfg(debug_assertions)]
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the shared pseudo-terminal harness starts the CLI and times its answers, and the \
              tests read whether their run takes the worker's way"
)]

#[path = "common/terminal.rs"]
mod terminal;

use terminal::Session;

const PROGRAM: &str = env!("CARGO_BIN_EXE_mnemocode");
const PHRASE: &str =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const ENTER_PRIVATE_SCREEN: &str = "\x1b[?1049h";
const LEAVE: &str = "\x1b[?1049l";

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

/// A switch of the private screen that the terminal refuses, whole or after part of it, is not
/// taken for done: a refused enter is left at once and ends the command before any secret is
/// asked, and a refused leave is said, with no summary, and the command's end leaves the screen
/// from its mark. The tests' builds take the switch that `MNEMOCODE_TEST_REFUSE_SWITCH` names as
/// refused, with "-partial" after half of it is written and "-after" after all of it (AUD-017-SEC001,
/// AUD-018-SEC003).
#[test]
fn a_refused_switch_of_the_private_screen_is_not_taken_for_done() {
    // A worker gets none of the test's variables, as in the test of an abort above.
    if std::env::var_os("MNEMOCODE_TEST_WORKER").is_some_and(|value| value == "1") {
        return;
    }
    for point in ["enter", "enter-partial", "enter-after"] {
        let refused = format!("MNEMOCODE_TEST_REFUSE_SWITCH={point}");
        let session = Session::start("env", &[&refused, PROGRAM, "decode", "--ask-secrets"]);
        let (status, written) = session.end();
        assert_eq!(status, 1, "{point}: {written:?}");
        assert!(
            written.contains("The terminal did not take the switch"),
            "{point}: {written:?}"
        );
        // No question came: its keys say how to cancel.
        assert!(!written.contains(" to cancel"), "{point}: {written:?}");
        // What part of the enter was written is followed by a leave.
        let part = written.find("\x1b[?10").unwrap_or(0);
        assert!(written[part..].contains(LEAVE), "{point}: {written:?}");
    }
    for point in ["leave", "leave-partial"] {
        let refused = format!("MNEMOCODE_TEST_REFUSE_SWITCH={point}");
        let arguments = [
            refused.as_str(),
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
        let session = Session::start("env", &arguments);
        let (status, written) = session.typed_and_cleared(PHRASE);
        assert_eq!(status, 1, "{point}: {written:?}");
        let entered = written
            .rfind(ENTER_PRIVATE_SCREEN)
            .expect("entered the screen");
        let left = written
            .rfind("\x1b[2J\x1b[H\x1b[?1049l\x1b[?25h")
            .expect("left the screen at the end");
        assert!(left > entered, "{point}: {written:?}");
        assert!(written[left..].contains("The terminal did not take the switch"));
        // The end's leave was taken: nothing more is said.
        assert!(!written.contains("which may still show what was there"));
        assert!(!written.contains("The screen with the result was cleared."));
    }
}

/// A leave of the private screen that the terminal refuses twice, at the switch and at the command's
/// end, is said after what ended the command, which it does not replace: a cancel, an ending
/// signal, or the refused leave itself, said once (AUD-018-SEC003).
#[test]
fn a_leave_refused_twice_is_said_after_how_the_command_ended() {
    // A worker gets none of the test's variables, as in the tests above.
    if std::env::var_os("MNEMOCODE_TEST_WORKER").is_some_and(|value| value == "1") {
        return;
    }
    const REFUSED: &str = "MNEMOCODE_TEST_REFUSE_SWITCH=leave,again";
    const STILL_PRIVATE: &str = "which may still show what was there";
    for (ending, status) in [("\x03", 130), ("TERM", 143)] {
        let mut session = Session::start("env", &[REFUSED, PROGRAM, "decode", "--ask-secrets"]);
        session.wait_for_answer_keys();
        if ending == "TERM" {
            session.signal(ending);
        } else {
            session.press(ending);
        }
        let (ended, written) = session.end();
        assert_eq!(ended, status, "{ending:?}: {written:?}");
        // Neither leave was written: the screen was entered last.
        let entered = written
            .rfind(ENTER_PRIVATE_SCREEN)
            .expect("entered the screen");
        assert!(
            !written[entered..].contains(LEAVE),
            "{ending:?}: {written:?}"
        );
        let said = written
            .find(STILL_PRIVATE)
            .expect("the leave refused is said");
        if status == 130 {
            let cancelled = written.rfind("Cancelled.").expect("the cancel is said");
            assert!(cancelled < said, "{written:?}");
        }
    }
    // An enter refused after the whole switch, whose leave is refused at once and at the end too:
    // the refused enter is said, and then that the screen may still be up (AUD-018 review).
    let refused = "MNEMOCODE_TEST_REFUSE_SWITCH=enter-after,leave,again";
    let session = Session::start("env", &[refused, PROGRAM, "decode", "--ask-secrets"]);
    let (status, written) = session.end();
    assert_eq!(status, 1, "{written:?}");
    let enter = written
        .find("The terminal did not take the switch to a private screen")
        .expect("the refused enter is said");
    let still = written
        .find(STILL_PRIVATE)
        .expect("the screen still up is said");
    assert!(enter < still, "{written:?}");
    // A command that succeeded ends on its refused leave, said once.
    let arguments = [
        REFUSED,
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
    let (status, written) = Session::start("env", &arguments).typed_and_cleared(PHRASE);
    assert_eq!(status, 1, "{written:?}");
    assert_eq!(
        written
            .matches("The terminal did not take the switch back")
            .count(),
        1,
        "{written:?}"
    );
}
