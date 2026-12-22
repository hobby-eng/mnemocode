//! The signals that end or suspend a command (ARCHITECTURE.md §5), taken by secret-protection-core's
//! `StopHandling`: a handler records the first and the next, puts a hidden terminal back and stops
//! the private screen's writes. The key read then returns `Interrupted`, and the main thread cleans
//! up and exits with 128 + the signal. While keys are read SIGTSTP is taken the same way, so that
//! the terminal is given back before the process stops ([`suspend_now`]).

pub(crate) use secret_protection_core::StopSignal as Signal;
use secret_protection_core::{self as spc, StopHandling, Suspend};

use super::relay::{in_parent, parent, remote};

/// The exit status of a command that a cancel ended, by Ctrl+C or Ctrl+\ alike.
const CANCELLED: u8 = 130;

/// The exit status of a command that `signal` ended: 128 + the signal's number, but 130 for each
/// cancel, SIGQUIT's too (as mhfe).
pub(crate) fn exit_status(signal: Signal) -> u8 {
    if signal.is_cancel() {
        CANCELLED
    } else {
        signal.exit_status()
    }
}

/// Takes the signals; whether every handler reads back as set. A worker has none: its parent's
/// handlers take the signals. The tests' builds take them as refused where they ask to.
pub(crate) fn handle_signals() -> bool {
    remote()
        || !(cfg!(debug_assertions) && super::env::test_refused_handlers())
            && StopHandling::new()
                .suspend(Suspend::RequestWhileHidden)
                .unblock_signals()
                .install()
                .is_ok()
}

/// The ending signal received, if any.
pub(crate) fn pending_signal() -> Option<Signal> {
    in_parent!(parent::pending_signal());
    spc::stop_signal()
}

/// Whether a signal came after [`pending_signal`]'s: the wait for a worker then ends, whatever it
/// does (AUD-011-API002).
pub(super) fn asked_again() -> bool {
    spc::repeated_stop_signal().is_some()
}

/// Records a Ctrl+C read among keys that nothing else will read.
pub(crate) fn cancel() {
    in_parent!(parent::cancel());
    if spc::stop_signal().is_none() {
        spc::record_cancel();
    }
}

/// Forgets a Ctrl+C that was meant for a command, which has ended: it cancels nothing here. An
/// ending signal stays. The menu's alone, never a worker's, which could so take back what the person
/// asks of its parent.
pub(crate) fn forget_cancel() {
    spc::forget_cancel();
}

/// Says that the cleanup after a signal is done, so that a waiting console handler lets Windows
/// close the console.
pub(crate) fn cleanup_done() {
    in_parent!(parent::cleanup_done());
    spc::cleanup_done();
}

/// Whether SIGTSTP asked the command to stop; the caller restores the terminal first, then calls
/// [`suspend_now`], and takes the terminal again once it returns.
pub(crate) fn suspend_requested() -> bool {
    in_parent!(parent::suspend_requested());
    spc::suspend_requested()
}

/// Stops the process until it is continued (Unix), then clears the request.
pub(crate) fn suspend_now() {
    in_parent!(parent::suspend_now());
    spc::suspend_now();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cancel_ends_with_130_and_another_signal_with_its_shell_status() {
        let all = [
            Signal::Interrupt,
            Signal::Quit,
            Signal::Terminate,
            Signal::Hangup,
        ];
        assert_eq!(all.map(exit_status), [130, 130, 143, 129]);
    }
}
