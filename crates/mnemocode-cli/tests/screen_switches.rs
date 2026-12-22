//! The private screen's switches that the terminal refuses (the `pty` gate, as pty.rs), as the tests'
//! builds take the one that `MNEMOCODE_TEST_REFUSE_SWITCH` names; the public test phrase only.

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

/// A switch of the private screen that the terminal refuses is not taken for done: a refused enter
/// ends the command before any secret is asked, and a refused leave is said once, with no summary,
/// after what ended the command, which it does not replace: a cancel or an ending signal
/// (AUD-017-SEC001, AUD-018-SEC003).
#[test]
fn a_refused_switch_of_the_private_screen_is_not_taken_for_done() {
    // A worker gets none of the test's variables (os/env.rs): the run without one checks this.
    if std::env::var_os("MNEMOCODE_TEST_WORKER").is_some_and(|value| value == "1") {
        return;
    }
    let refused = "MNEMOCODE_TEST_REFUSE_SWITCH=enter";
    let session = Session::start("env", &[refused, PROGRAM, "decode", "--ask-secrets"]);
    let (status, written) = session.end();
    assert_eq!(status, 1, "{written:?}");
    assert!(
        written.contains("The terminal did not take the switch to a private screen"),
        "{written:?}"
    );
    // No question came: its keys say how to cancel.
    assert!(!written.contains(" to cancel"), "{written:?}");

    const REFUSED: &str = "MNEMOCODE_TEST_REFUSE_SWITCH=leave";
    const NOT_LEFT: &str = "The terminal did not take the switch back";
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
        let said = written.find(NOT_LEFT).expect("the leave refused is said");
        if status == 130 {
            let cancelled = written.rfind("Cancelled.").expect("the cancel is said");
            assert!(cancelled < said, "{written:?}");
        }
    }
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
    assert_eq!(written.matches(NOT_LEFT).count(), 1, "{written:?}");
    assert!(!written.contains("The screen with the result was cleared."));
}
