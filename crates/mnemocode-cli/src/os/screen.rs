//! The private screen of a command, secret-protection-core's `PrivateScreen`, one for the process:
//! what is written to standard error while it is up goes through it, so that a stop signal ends its
//! writes, and an abort leaves it. A worker's is its parent's, which has the terminal (relay.rs).

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use secret_protection_core::{PrivateScreen, stop_signal, write_secret_to_stderr};

use super::relay::{in_parent, parent, remote};

static SCREEN: Mutex<Option<PrivateScreen>> = Mutex::new(None);
/// Whether the terminal refused the leave of a private screen.
static NOT_LEFT: AtomicBool = AtomicBool::new(false);

fn screen() -> MutexGuard<'static, Option<PrivateScreen>> {
    SCREEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Opens the terminal again for the private screens entered after the isolation, which refuses
/// that; its descriptor, for the check of what is open. Where it cannot be opened, the enter says
/// why.
pub(super) fn prepare_screen() -> Option<i32> {
    PrivateScreen::prepare().ok().flatten()
}

/// What the private screen that is up writes through, a descriptor of its own beside the one that
/// [`prepare_screen`] opened, for the same check.
pub(super) fn screen_channel() -> Option<i32> {
    screen().as_ref().and_then(PrivateScreen::channel)
}

/// Enters the private screen; a terminal that refuses it is on its main screen again.
pub(crate) fn enter_screen() -> io::Result<()> {
    in_parent!(parent::enter_screen());
    refused_in_tests("enter")?;
    let entered = PrivateScreen::enter()?;
    *screen() = Some(entered);
    Ok(())
}

/// Clears and leaves the private screen, where one is up; a refusal, after a second try, is kept
/// for [`screen_not_left`].
pub(crate) fn leave_screen() -> io::Result<()> {
    let left = if remote() {
        parent::leave_screen()
    } else {
        leave()
    };
    if left.is_err() {
        NOT_LEFT.store(true, Ordering::SeqCst);
    }
    left
}

/// [`leave_screen`] for a worker, which says a refusal itself.
pub(super) fn leave() -> io::Result<()> {
    let Some(up) = screen().take() else {
        return Ok(());
    };
    up.leave()?;
    refused_in_tests("leave")
}

/// Whether the terminal refused a leave, so that it may still show the private screen.
pub(crate) fn screen_not_left() -> bool {
    NOT_LEFT.load(Ordering::SeqCst)
}

/// Clears the private screen that a killed command may have left up: it is entered again first, so
/// that the clearing lands there either way and the main screen keeps the command's last message.
pub(crate) fn clear_screen_of_command() {
    if let Ok(entered) = PrivateScreen::enter() {
        let _left = entered.leave();
    }
}

/// Writes `text` to standard error, on the private screen while one is up. One whose writes a stop
/// signal ended takes nothing more, and is cleared next: no failure of the terminal.
pub(super) fn write_error(text: &str) -> io::Result<()> {
    let up = screen();
    let Some(up) = up.as_ref() else {
        return write_secret_to_stderr(text);
    };
    match up.write(text) {
        Err(_) if stop_signal().is_some() => Ok(()),
        written => written,
    }
}

/// An error where the tests' builds are asked to take the switch at `point` ("enter", "leave") as
/// refused by the terminal (`MNEMOCODE_TEST_REFUSE_SWITCH`).
fn refused_in_tests(point: &str) -> io::Result<()> {
    if cfg!(debug_assertions) && super::env::test_refused_switch(point) {
        return Err(io::Error::other("refused as the tests ask"));
    }
    Ok(())
}
