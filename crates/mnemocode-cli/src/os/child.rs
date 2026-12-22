//! A command of the start menu in a process of its own, the same executable (N-FRESH-PROCESS): the
//! protections of a command are set before its first thread and read back before its first secret.
//! Its arguments hold no secret but the word that the menu's lookup passes to `table`, which
//! SECURITY.md names as no private question, and it reads and writes the terminal itself.

#![expect(
    clippy::disallowed_types,
    reason = "the one program that this one runs, itself, in the os module and nowhere else"
)]

use std::io;
use std::process::Command;

pub(crate) use secret_protection_core::CommandEnd;
use secret_protection_core::{own_program, run_passing_stop_signals};

/// What a shell reports for a process that a signal stopped: 128 plus the signal's number.
const SIGNAL_EXIT_BASE: i32 = 128;
/// The exit code of a cancelled command.
const CANCELLED: i32 = 130;

/// Runs this program again with `arguments`.
pub(crate) fn run_own_process(arguments: &[String]) -> io::Result<CommandEnd> {
    run_passing_stop_signals(
        Command::new(own_program()?)
            .args(arguments)
            .env(super::env::FOR_MENU, "1"),
    )
}

/// Runs this program again with its own arguments, as a child of this process: the command of the
/// first program of a session on macOS, which a child can isolate from the terminal.
pub(crate) fn run_own_command() -> io::Result<CommandEnd> {
    run_passing_stop_signals(Command::new(own_program()?).args(super::env::arguments()))
}

/// Whether the command ended in a way that the person did not ask for.
pub(crate) const fn stopped_unasked(end: CommandEnd) -> bool {
    end.killed() || (end.code() > SIGNAL_EXIT_BASE && end.code() != CANCELLED)
}

/// The signal or status that ended the command, by the name a person may look up.
pub(crate) fn end_reason(end: CommandEnd) -> String {
    if cfg!(windows) {
        // A crash's status, as Windows writes it: 0xC0000005.
        return format!("status {:#010X}", end.code());
    }
    let number = end.signal().unwrap_or(end.code() - SIGNAL_EXIT_BASE);
    name_of_signal(number).map_or_else(|| format!("signal {number}"), str::to_owned)
}

/// The reason in the system's words that a command could not be started, by its code where the
/// system has one that a person may look up.
pub(crate) fn start_failure(error: &io::Error) -> String {
    error
        .raw_os_error()
        .and_then(name_of_error)
        .map_or_else(|| error.to_string(), str::to_owned)
}

/// The name of the system error `number`.
#[cfg(unix)]
fn name_of_error(number: i32) -> Option<&'static str> {
    [
        (libc::EACCES, "EACCES"),
        (libc::EAGAIN, "EAGAIN"),
        (libc::EMFILE, "EMFILE"),
        (libc::ENOENT, "ENOENT"),
        (libc::ENOEXEC, "ENOEXEC"),
        (libc::ENOMEM, "ENOMEM"),
        (libc::EPERM, "EPERM"),
        (libc::ETXTBSY, "ETXTBSY"),
    ]
    .into_iter()
    .find(|(error, _)| *error == number)
    .map(|(_, name)| name)
}

/// Windows's errors have their own words.
#[cfg(windows)]
const fn name_of_error(_number: i32) -> Option<&'static str> {
    None
}

/// The name of the signal `number`, where the system has signals.
#[cfg(unix)]
fn name_of_signal(number: i32) -> Option<&'static str> {
    [
        (libc::SIGABRT, "SIGABRT"),
        (libc::SIGALRM, "SIGALRM"),
        (libc::SIGBUS, "SIGBUS"),
        (libc::SIGFPE, "SIGFPE"),
        (libc::SIGHUP, "SIGHUP"),
        (libc::SIGILL, "SIGILL"),
        (libc::SIGINT, "SIGINT"),
        (libc::SIGIO, "SIGIO"),
        (libc::SIGKILL, "SIGKILL"),
        (libc::SIGPIPE, "SIGPIPE"),
        (libc::SIGPROF, "SIGPROF"),
        (libc::SIGQUIT, "SIGQUIT"),
        (libc::SIGSEGV, "SIGSEGV"),
        (libc::SIGSYS, "SIGSYS"),
        (libc::SIGTERM, "SIGTERM"),
        (libc::SIGTRAP, "SIGTRAP"),
        (libc::SIGUSR1, "SIGUSR1"),
        (libc::SIGUSR2, "SIGUSR2"),
        (libc::SIGVTALRM, "SIGVTALRM"),
        (libc::SIGXCPU, "SIGXCPU"),
        (libc::SIGXFSZ, "SIGXFSZ"),
    ]
    .into_iter()
    .find(|(signal, _)| *signal == number)
    .map(|(_, name)| name)
}

/// Windows has no signals.
#[cfg(windows)]
const fn name_of_signal(_number: i32) -> Option<&'static str> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One test for every end, as one command at a time takes the signals of this process.
    #[cfg(unix)]
    #[test]
    fn a_command_is_told_by_how_it_ended() {
        for (script, stopped, reason) in [
            ("exit 1", false, None),
            ("exit 130", false, None),
            ("exit 143", true, Some("SIGTERM")),
            ("kill -TERM $$", true, Some("SIGTERM")),
            ("kill -ALRM $$", true, Some("SIGALRM")),
            ("exit 227", true, Some("signal 99")),
        ] {
            let ran = run_passing_stop_signals(Command::new("/bin/sh").args(["-c", script]));
            let end = ran.unwrap();
            assert_eq!(stopped_unasked(end), stopped, "{script}");
            if let Some(reason) = reason {
                assert_eq!(end_reason(end), reason, "{script}");
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_crash_is_told_by_its_status() {
        for (code, stopped) in [("1", false), ("130", false), ("-1073741819", true)] {
            let ran = run_passing_stop_signals(Command::new("cmd").args(["/c", "exit", code]));
            let end = ran.unwrap();
            assert_eq!(stopped_unasked(end), stopped, "{code}");
            if stopped {
                assert_eq!(end_reason(end), "status 0xC0000005");
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_start_goes_by_the_code_of_the_system() {
        let refused = io::Error::from_raw_os_error(libc::EACCES);
        assert_eq!(start_failure(&refused), "EACCES");
    }
}
