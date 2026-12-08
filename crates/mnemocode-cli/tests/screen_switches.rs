//! The private screen's switches where they go wrong (the `pty` gate, as pty.rs): an abort between
//! the mark and the switch, and a switch the terminal refuses. Each run gives the tests' builds a
//! variable that asks for the abort or the refusal; the public test phrase only.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![cfg(unix)]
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
