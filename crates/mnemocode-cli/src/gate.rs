//! The gate before a command's first secret (protections.md decision 1): the isolation is entered
//! and checked, and a secret is refused where it did not hold or a step of the start failed;
//! anything else the system refused is reported as a warning on the private screen.

use std::fmt;

use mnemocode::refusal::Refusal;

use crate::args::{Parsed, is_on};
use crate::input::assert_terminal;
use crate::os::{Protection, Signal, unprotected_swap};
use crate::output::{report_renamed, warn_of_cloud_copies};
use crate::terminal::{
    Interrupted, NoticeKind, PrivateScreen, notice, printable, show_protection, warning_with_more,
};

/// How a command ended other than done: refused, cancelled by the person, or ended by a signal.
#[derive(Debug)]
pub(crate) enum Stop {
    /// A refusal, whose message is shown after "✗ Error:"; exit status 1. A question that asks
    /// again shows it above the question.
    Refused(Box<dyn Refusal>),
    /// A terminal that could not be read: shown as a refusal, but no question is asked again, as
    /// it would fail the same way.
    Unreadable(Box<dyn Refusal>),
    /// Ctrl+C at a question, Escape at a secret, or the end of the input: "Cancelled.", 130.
    Cancelled,
    /// An ending signal: 128 + the signal (130 and "Cancelled." for SIGINT and SIGQUIT).
    Signal(Signal),
}

impl<E: Refusal + 'static> From<E> for Stop {
    /// Every refusal comes this way, so what must end the command is told apart here, once: a
    /// terminal that failed, and a question a signal ended, which ends as that signal does.
    fn from(error: E) -> Self {
        match error.code() {
            crate::input::TERMINAL_FAILED => Self::Unreadable(Box::new(error)),
            crate::input::SIGNAL_ENDED => {
                crate::os::pending_signal().map_or(Self::Cancelled, Self::Signal)
            }
            _ => Self::Refused(Box::new(error)),
        }
    }
}

impl Stop {
    /// What a refusal says, for a question that shows it and asks again.
    pub(crate) fn message(&self) -> String {
        match self {
            Self::Refused(refusal) | Self::Unreadable(refusal) => refusal.to_string(),
            Self::Cancelled | Self::Signal(_) => String::new(),
        }
    }
}

impl From<Interrupted> for Stop {
    /// A terminal that could not be read ends the command with why, as at a typed answer.
    fn from(interrupted: Interrupted) -> Self {
        match interrupted {
            Interrupted::Signal(signal) => Self::Signal(signal),
            Interrupted::Failed(error) => {
                crate::input::InputError::Terminal(error.to_string()).into()
            }
        }
    }
}

/// A secret refused because a protection did not read back or the isolation did not hold.
#[derive(Debug)]
pub(crate) struct Unprotected(pub(crate) String);

impl fmt::Display for Unprotected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unprotected {}

impl Refusal for Unprotected {
    fn code(&self) -> &'static str {
        "cli.protection.unprotected"
    }
}

/// A secret result refused on a terminal that cannot show a private screen (`N-PRIVATE-SCREEN`).
#[derive(Debug)]
pub(crate) struct NoPrivateScreen;

impl fmt::Display for NoPrivateScreen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "This command shows a secret, and this terminal cannot show it on a private screen that is cleared afterwards. Save the result to a file instead, or run the command in another terminal.",
        )
    }
}

impl std::error::Error for NoPrivateScreen {}

impl Refusal for NoPrivateScreen {
    fn code(&self) -> &'static str {
        "cli.protection.private-screen-required"
    }
}

/// A switch of the private screen that the terminal refused: to it, before any secret was asked,
/// or from it, after which it may still show the result.
#[derive(Debug)]
pub(crate) struct ScreenNotSwitched {
    /// Whether the leave was refused, not the enter.
    leaving: bool,
    /// The system's words.
    reason: String,
}

impl fmt::Display for ScreenNotSwitched {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = printable(&self.reason);
        if self.leaving {
            write!(
                f,
                "The terminal did not take the switch back from the private screen ({reason}), which may still show the result. Close this terminal window."
            )
        } else {
            write!(
                f,
                "The terminal did not take the switch to a private screen ({reason}); nothing secret was asked. Run the command again in a new terminal window."
            )
        }
    }
}

impl std::error::Error for ScreenNotSwitched {}

impl Refusal for ScreenNotSwitched {
    fn code(&self) -> &'static str {
        if self.leaving {
            "cli.terminal.private-screen-not-left"
        } else {
            "cli.terminal.private-screen-not-switched"
        }
    }
}

/// The code of a refused leave of the private screen, which the command's end does not say again.
pub(crate) const SCREEN_NOT_LEFT: &str = "cli.terminal.private-screen-not-left";

/// What the command's end says when the terminal refused its last leave of the private screen
/// too, after the command's own message.
pub(crate) const SCREEN_STILL_PRIVATE: &str = "The terminal did not take the switch back from the private screen, which may still show what was there. Close this terminal window.";

/// After the isolation that a command's answers waited for: the secret refused where it did not
/// hold, else what protects the process shown.
pub(crate) fn isolated(protection: &Protection) -> Result<(), Stop> {
    if let Some(reason) = protection.refusal() {
        return Err(Unprotected(reason).into());
    }
    show_protection(&protection.report());
    warn_of_shared_outputs();
    Ok(())
}

/// Names each folder or file made for the results that others may reach: on a drive that keeps no
/// private permissions, and on macOS also a folder below one that lets others in.
fn warn_of_shared_outputs() {
    for made in crate::os::not_private() {
        notice(
            &format!(
                "{} is not private to your account: other accounts, or anyone who opens its drive, may read and change what is saved there.",
                printable(&made.to_string_lossy())
            ),
            NoticeKind::Warning,
        );
    }
}

/// The lock warning, given once where a secret's pages could not be locked.
const LOCK_WARNING: &str = "The system did not lock all of this memory: a secret may reach swap";

/// Runs `body`, a command that takes or shows a secret, behind the gate, its protections restricted:
/// a secret is refused or the private screen titled `title` opens, and `body` runs on it;
/// `shows_secret` for a command whose result is secret, refused on a terminal without a private
/// screen. The numbered outputs are reported once it is done.
pub(crate) fn run_secret(
    protection: &mut Protection,
    parsed: &Parsed,
    title: &str,
    shows_secret: bool,
    body: impl FnOnce(&mut Protection) -> Result<(), Stop>,
) -> Result<(), Stop> {
    if let Some(reason) = protection.refusal() {
        return Err(Unprotected(reason).into());
    }
    let mut screen = PrivateScreen::enter(title).map_err(|error| ScreenNotSwitched {
        leaving: false,
        reason: error.to_string(),
    })?;
    if shows_secret && !screen.is_active() && crate::terminal::output_is_terminal() {
        // --ask-secrets says what its questions need, as TS does.
        if is_on(parsed, "ask-secrets") {
            assert_terminal()?;
        }
        return Err(NoPrivateScreen.into());
    }
    show_protection(&protection.report());
    warn_of_shared_outputs();
    if let Some(swap) = unprotected_swap() {
        warning_with_more(&swap, "unencrypted-swap");
    }
    warn_of_cloud_copies(parsed);
    let done = body(protection);
    // The memory that could not be locked is told whether the work ended well or not (AUD-007-SEC004).
    if mnemocode::secret::any_lock_refused() {
        warning_with_more(LOCK_WARNING, "memory-lock");
    }
    let ended = done.and_then(|()| {
        report_renamed();
        if screen.wait_to_clear()? {
            Ok(())
        } else {
            Err(Stop::Cancelled)
        }
    });
    // Left on every way out, its refusal said where nothing else ended the command; otherwise the
    // mark has the command's end try again and say a second refusal. The drop only backs this up.
    let left = screen.leave();
    ended?;
    left.map_err(|error| ScreenNotSwitched {
        leaving: true,
        reason: error.to_string(),
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A terminal that could not be read ends the command with its reason, not as a cancel, and
    /// as no refusal a question asks again after, also where it failed under a typed answer.
    #[test]
    fn a_failed_terminal_ends_the_command_and_names_why() {
        let reason = "the terminal could not be switched";
        let stop = Stop::from(Interrupted::Failed(std::io::Error::other(reason)));
        assert!(matches!(stop, Stop::Unreadable(_)), "{stop:?}");
        assert_eq!(
            stop.message(),
            "The keys of this terminal cannot be read (the terminal could not be switched). Run the \
             command again in a new terminal window."
        );
        let typed = Stop::from(crate::input::InputError::Terminal(reason.to_owned()));
        assert!(matches!(typed, Stop::Unreadable(_)), "{typed:?}");
        let refused = Stop::from(crate::input::InputError::NotUtf8("not text".to_owned()));
        assert!(matches!(refused, Stop::Refused(_)), "{refused:?}");
        let signal = Stop::from(Interrupted::Signal(Signal::Terminate));
        assert!(matches!(signal, Stop::Signal(Signal::Terminate)));
    }

    /// A typed answer that a signal ended ends the command as the signal does, never as a
    /// refusal that a question shows and asks again after; with no signal recorded, as a cancel.
    #[test]
    fn a_question_a_signal_ended_is_no_refusal() {
        let stop = Stop::from(crate::input::InputError::Signal);
        assert!(
            matches!(stop, Stop::Cancelled | Stop::Signal(_)),
            "{stop:?}"
        );
    }

    /// Only a refused leave has the code that keeps the end from saying it again; the code is
    /// written out in `code` for code-rules, so the two must stay alike.
    #[test]
    fn only_a_refused_leave_has_the_code_the_end_looks_for() {
        let refused = |leaving| ScreenNotSwitched {
            leaving,
            reason: String::new(),
        };
        assert_eq!(refused(true).code(), SCREEN_NOT_LEFT);
        assert_ne!(refused(false).code(), SCREEN_NOT_LEFT);
    }
}
