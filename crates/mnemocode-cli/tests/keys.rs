//! How the keys of a terminal are read (`os::KeySession`): a terminal that cannot be read ends a
//! command with its reason, and a byte that is no UTF-8 is no key. A pseudo-terminal drives the
//! program as a person does, on the public test phrase only.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![cfg(unix)]
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test runs the program on terminals of its own and times its answers"
)]

#[path = "common/terminal.rs"]
mod terminal;

use std::fs;
use std::thread;
use std::time::Duration;

const PROGRAM: &str = env!("CARGO_BIN_EXE_mnemocode");

/// A terminal whose input is set not to wait (O_NONBLOCK), which no hidden reading takes, ends a
/// command at once with its reason: re-encode too, whose first question is asked again after a
/// refusal, which could ask again without end.
#[test]
fn a_terminal_that_cannot_be_read_ends_the_command_with_why() {
    use std::os::unix::fs::OpenOptionsExt;
    use std::process::Command;
    use std::time::Instant;
    for command in ["decode", "re-encode"] {
        let pair = portable_pty::native_pty_system()
            .openpty(portable_pty::PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("a pseudo-terminal");
        let name = pair.master.tty_name().expect("its name");
        let open = |flags| {
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(flags)
                .open(&name)
                .expect("the terminal")
        };
        let input = open(libc::O_NONBLOCK | libc::O_NOCTTY);
        let output = open(libc::O_NOCTTY);
        let errors = output.try_clone().expect("the terminal");
        let seen = terminal::collect(pair.master.as_ref());
        let mut child = terminal::colour::plain(&mut Command::new(PROGRAM))
            .args([command, "--ask-secrets"])
            .env("TERM", "xterm-256color")
            .stdin(input)
            .stdout(output)
            .stderr(errors)
            .spawn()
            .expect("the program runs");
        let written = || String::from_utf8_lossy(&seen.lock().expect("the output")).into_owned();
        let deadline = Instant::now() + Duration::from_secs(60);
        let status = loop {
            if let Some(status) = child.try_wait().expect("the program") {
                break status;
            }
            if Instant::now() > deadline {
                let _killed = child.kill();
                let _ended = child.wait();
                panic!("{command} did not end: {}", written());
            }
            thread::sleep(Duration::from_millis(20));
        };
        thread::sleep(Duration::from_millis(200));
        assert_eq!(status.code(), Some(1), "{command}: {}", written());
        // The tests' worker (MNEMOCODE_TEST_WORKER, as os/env.rs reads it, in the tests' builds
        // only) reads through its parent's raw mode, as on Windows: the read itself fails there.
        let worker = cfg!(debug_assertions)
            && std::env::var_os("MNEMOCODE_TEST_WORKER").is_some_and(|value| value == "1");
        let reason = if worker { "os error 11" } else { "O_NONBLOCK" };
        assert!(written().contains(reason), "{command}: {}", written());
    }
}

/// A byte that is no UTF-8, as a terminal set to another encoding sends, is no key: the menu goes
/// on instead of cancelling.
#[test]
fn a_byte_that_is_no_utf8_is_no_key() {
    let mut session = terminal::at_the_menu(PROGRAM);
    session.press_bytes(&[0xFF]);
    session.press("8");
    session.wait_for("What do you want to look up?");
    session.press("\x1b");
    terminal::exit_menu(session);
}

/// A worker that no longer answers, here one that is stopped, waits for a first Ctrl+C as one that
/// works; a second one ends it, and the parent clears the screen and says that it was cancelled
/// (AUD-011-API002).
#[cfg(target_os = "linux")]
#[test]
fn a_second_signal_ends_a_worker_that_does_not_answer() {
    // Only where each secret command runs in the tests' worker (MNEMOCODE_TEST_WORKER, as os/env.rs
    // reads it, in the tests' builds only).
    let worker = std::env::var_os("MNEMOCODE_TEST_WORKER").is_some_and(|value| value == "1");
    if !(cfg!(debug_assertions) && worker) {
        return;
    }
    let mut session = terminal::Session::start(PROGRAM, &["decode", "--ask-secrets"]);
    session.wait_for_answer_keys();
    let program = session.process().to_string();
    let worker = session.child_of(&program);
    terminal::kill("STOP", &worker);
    // The parent hands the key on and waits for the worker's next call.
    session.press("a");
    thread::sleep(Duration::from_millis(200));
    session.signal("INT");
    thread::sleep(Duration::from_millis(500));
    assert!(terminal::alive(&program) && terminal::alive(&worker));
    session.signal("INT");
    let (status, written) = session.end();
    assert_eq!(status, 130, "{written}");
    assert!(written.contains("Cancelled."), "{written}");
    assert!(written.contains("\x1b[?1049l"), "{written}");
    // The isolated parent may signal no other process on Linux: its worker ends as it finds its
    // channel closed, once it runs again.
    terminal::kill("CONT", &worker);
    terminal::wait_gone(&worker);
}
