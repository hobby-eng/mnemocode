//! The menu's commands at a real terminal: each runs in a process of its own, which keeps a secret
//! on its own private screen; after one ends, by a signal the menu passes on or by an abort, no
//! secret stays on the screen and the command's last words do.

#![cfg(test)]
#![cfg(unix)]
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the harness starts the menu at a pseudo-terminal, signals its commands and times them"
)]

#[path = "common/terminal.rs"]
mod terminal;

use terminal::Session;

const PROGRAM: &str = env!("CARGO_BIN_EXE_mnemocode");
const PHRASE: &str =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const LEAVE_PRIVATE_SCREEN: &str = "\x1b[?1049l";

/// The menu's Decode of a phrase without Seedshift, at its first question.
fn at_decode_from_the_menu() -> Session {
    at_decode(Session::start(PROGRAM, &[]))
}

/// `session` at the menu's Decode of a phrase without Seedshift, at its first question.
fn at_decode(mut session: Session) -> Session {
    session.wait_for("Choose an action");
    session.press("3");
    session.wait_for("Where is the encoded seed phrase?");
    session.press("2");
    session.wait_for("How many words");
    session.press("1");
    session.wait_for("Was Seedshift used");
    session.press("1");
    session.wait_for("mnemocode decode --ask-secrets --mode direct");
    session.wait_for_answer_keys();
    session
}

#[test]
fn the_menu_leaves_a_secret_to_the_private_screen_of_its_command() {
    let mut session = at_decode_from_the_menu();
    session.press(&format!("{PHRASE}\r"));
    session.wait_for("Press Enter to clear this screen.");
    session.press("\r");
    session.wait_for("Choose an action");
    session.press("7");
    session.wait_for("Which card design?");
    session.press("\x1b");
    session.wait_for("Choose an action");
    // From Preview: Word lookup, Self-test, Help, Quit, then select Quit with Enter.
    session.press("\x1b[B\x1b[B\x1b[B\x1b[B\r");
    let (status, written) = session.end();
    assert_eq!(status, 0, "{written}");
    let outside = written.rsplit(LEAVE_PRIVATE_SCREEN).next().expect("a part");
    assert!(!outside.contains("abandon"), "{outside}");
    assert!(
        !outside.contains("\x1b[2J"),
        "the main-screen summary was cleared: {outside}"
    );
}

#[test]
fn the_menu_keeps_the_last_words_of_a_command_that_aborts() {
    let mut session = at_decode_from_the_menu();
    session.signal_child("ABRT");
    session.wait_for("The command stopped unexpectedly (SIGABRT).");
    let written = session.written();
    // The command left its screen itself; the menu clears only the alternate screen after it.
    let menu = written
        .rfind("\x1b[?1049h\x1b[2J\x1b[H\x1b[2J\x1b[H\x1b[?1049l")
        .expect("the menu's leave");
    let command = &written[..menu];
    let entered = command.rfind("\x1b[?1049h");
    let left = command.rfind("\x1b[2J\x1b[H\x1b[?1049l");
    assert!(entered.is_some() && left > entered, "{written}");
}

#[test]
fn the_menu_passes_an_ending_signal_on_to_its_command() {
    for (signal, status) in [("TERM", 143), ("HUP", 129)] {
        let session = at_decode_from_the_menu();
        session.signal(signal);
        let (ended, written) = session.end();
        assert_eq!(ended, status, "{signal}: {written}");
        // The command left its own screen, and nothing calls it stopped unexpectedly.
        assert!(
            written.contains(LEAVE_PRIVATE_SCREEN),
            "{signal}: {written}"
        );
        assert!(
            !written.contains("stopped unexpectedly"),
            "{signal}: {written}"
        );
    }
}

// Linux only: /proc names the menu's command the moment it exists.
#[cfg(target_os = "linux")]
#[test]
fn a_signal_as_the_menu_starts_its_command_ends_both_as_it_asks() {
    // TERM to the menu as soon as its command exists, which sets its handlers only a few
    // milliseconds later: the command is killed by the signal passed on, and both still end with
    // its status, and nothing is called stopped.
    for _ in 0..5 {
        let mut session = Session::start(PROGRAM, &[]);
        session.wait_for("Choose an action");
        session.press("3");
        session.wait_for("Where is the encoded seed phrase?");
        session.press("2");
        session.wait_for("How many words");
        session.press("1");
        session.wait_for("Was Seedshift used");
        let menu = session.process();
        let children = format!("/proc/{menu}/task/{menu}/children");
        session.press("1");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while std::fs::read_to_string(&children).is_ok_and(|text| text.trim().is_empty()) {
            assert!(std::time::Instant::now() < deadline, "no command");
        }
        session.signal("TERM");
        let (status, written) = session.end();
        assert_eq!(status, 143, "{written}");
        assert!(!written.contains("stopped unexpectedly"), "{written}");
    }
}

#[test]
fn a_cancelling_signal_to_the_menu_cancels_its_command_and_the_menu_asks_again() {
    for signal in ["INT", "QUIT"] {
        let session = at_decode_from_the_menu();
        session.signal(signal);
        // The menu shows its list again.
        terminal::exit_menu(session);
    }
}

#[test]
fn an_abort_of_the_menu_ends_its_command_and_gives_the_echo_back() {
    // A shell leads the session, as at a person's terminal, so the menu's end hangs up no command.
    let started = format!("{PROGRAM}; exec sleep 600");
    let session = at_decode(Session::start("sh", &["-c", &started]));
    let menu = session.child_of(&session.process().to_string());
    let command = session.child_of(&menu);
    terminal::kill("ABRT", &menu);
    terminal::wait_gone(&menu);
    // The menu hung its command up and waited for it; then it turned the echo on that the command
    // gave back off, as it found it.
    assert!(!terminal::alive(&command), "{}", session.written());
    assert!(session.echoes(), "{}", session.written());
}
