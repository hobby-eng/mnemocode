//! The standard streams, read and written through secret-protection-core without std's static
//! buffers (never freed, so never wiped), the keys of a terminal, which its `HiddenInput` reads and
//! which drops what was typed ahead, so that a key pressed before a question is never taken as its
//! answer, and the terminal around a command that this program runs.

#![expect(
    clippy::disallowed_methods,
    reason = "is_terminal asks std what a stream is; nothing passes through its buffers"
)]

use std::io::{self, IsTerminal, Read};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use secret_protection_core::{
    ControlSequences, CtrlC, HiddenEcho, HiddenInput, PrivateScreen, StandardInput, write_secret,
};

use super::signals;

/// One of the three standard streams.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stream {
    /// Standard input.
    Input,
    /// Standard output: results.
    Output,
    /// Standard error: questions, progress and messages.
    Error,
}

/// Writes `text` whole to standard output.
pub(crate) fn write_output(text: &str) -> io::Result<()> {
    write_text(Stream::Output, text)
}

/// Writes `text` whole to standard error.
pub(crate) fn write_error(text: &str) -> io::Result<()> {
    write_text(Stream::Error, text)
}

// In a worker each of these asks the parent, which owns the console (relay.rs).
use super::relay::{in_parent, parent, remote};

/// Writes `text` to `stream` whole, past std's buffer, which nothing wipes; on a Windows console as
/// UTF-16, whatever its code page.
pub(crate) fn write_text(stream: Stream, text: &str) -> io::Result<()> {
    in_parent!(parent::write_text(stream, text.as_bytes().to_vec()));
    match stream {
        Stream::Output => write_secret(text),
        Stream::Error => super::screen::write_error(text),
        Stream::Input => Err(io::ErrorKind::Unsupported.into()),
    }
}

/// Copies into `buffer` what the parent `read` for a worker, no more than it was asked for.
fn taken(read: &[u8], buffer: &mut [u8]) -> usize {
    let length = read.len().min(buffer.len());
    buffer[..length].copy_from_slice(&read[..length]);
    length
}

/// Standard input as secret-protection-core reads it, with no buffer; opened at the first read.
static INPUT: Mutex<Option<StandardInput>> = Mutex::new(None);

/// What standard input is read through, a descriptor of its own, for the check of what is open.
pub(super) fn input_channel() -> Option<i32> {
    let input = INPUT.lock().unwrap_or_else(PoisonError::into_inner);
    input.as_ref().and_then(StandardInput::channel)
}

/// Reads what standard input has, up to `buffer`'s length; 0 at its end. An ending signal ends the
/// read with `Interrupted`; after a stop asked for meanwhile (SIGTSTP) it goes on.
pub(crate) fn read_input(buffer: &mut [u8]) -> io::Result<usize> {
    if remote() {
        return Ok(taken(&parent::read_input(buffer.len())?, buffer));
    }
    let mut input = INPUT.lock().unwrap_or_else(PoisonError::into_inner);
    let input = match &mut *input {
        Some(input) => input,
        none => none.insert(StandardInput::open()?),
    };
    loop {
        match input.read(buffer) {
            Err(_) if signals::pending_signal().is_some() => {
                return Err(io::ErrorKind::Interrupted.into());
            }
            Err(_) if signals::suspend_requested() => signals::suspend_now(),
            read => return read,
        }
    }
}

/// Whether `stream` is a terminal.
pub(crate) fn is_terminal(stream: Stream) -> bool {
    in_parent!(parent::is_terminal(stream));
    match stream {
        Stream::Input => io::stdin().is_terminal(),
        Stream::Output => io::stdout().is_terminal(),
        Stream::Error => io::stderr().is_terminal(),
    }
}

/// Whether standard output shows on standard error's terminal, where the private screen is.
pub(crate) fn output_on_screen() -> bool {
    in_parent!(parent::output_on_screen());
    PrivateScreen::shows_output()
}

/// The terminal's columns and rows, where standard error is one.
pub(crate) fn terminal_size() -> Option<(u16, u16)> {
    in_parent!(parent::terminal_size());
    secret_protection_core::terminal_size()
}

/// The consoles of standard output and standard error while they carry out escape sequences, with
/// the modes to give back; a panic that aborts gives them back too.
static SEQUENCES: Mutex<Option<ControlSequences>> = Mutex::new(None);

/// Has the console carry out escape sequences, on Windows; elsewhere every terminal does. Whether
/// standard error's console does, which the private screen needs; one that is no console has no
/// screen to keep.
pub(crate) fn prepare() -> bool {
    in_parent!(parent::prepare());
    // A worker's start asks its parent again, whose console carries them out already.
    let mut sequences = SEQUENCES.lock().unwrap_or_else(PoisonError::into_inner);
    if sequences.is_none() {
        *sequences = ControlSequences::enable().ok();
    }
    cfg!(unix)
        || !is_terminal(Stream::Error)
        || (sequences.as_ref()).is_some_and(ControlSequences::on_stderr)
}

/// Gives the console the modes it had before [`prepare`].
pub(crate) fn restore() {
    in_parent!(parent::restore());
    let mut sequences = SEQUENCES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(sequences) = sequences.take() {
        let _restored = sequences.restore();
    }
}

/// Runs `body`, a command of this program in its own process, with the terminal's echo off, and
/// gives the terminal back exactly as it was, also after a command that a signal stopped while it
/// read keys; what was typed and not read is dropped. Without it the terminal would show the keys
/// typed for the command before its first question. Never in a worker, which starts no command.
pub(crate) fn without_echo<T>(body: impl FnOnce() -> T) -> T {
    // No terminal, no echo to turn off.
    let hidden = HiddenEcho::hide();
    let result = body();
    if let Ok(hidden) = hidden {
        let _restored = hidden.restore();
    }
    result
}

/// The keys typed on the terminal of standard input while this lives, shown nowhere:
/// secret-protection-core's `HiddenInput`, with Ctrl+Z, Ctrl+\ and, but for a worker's keys, Ctrl+C
/// as keys. It switches the
/// terminal, reads the switch back, drops what was typed before it, and a signal handler can put
/// it back (`restore_terminal_on_signal`). A worker's keys are its parent's, which has the
/// terminal. SIGTSTP from outside gets the handler while it lives, so that the terminal is given
/// back first.
pub(crate) struct KeySession {
    /// This process's reading of the terminal: `None` while paused for a suspension, and in a
    /// worker, whose parent holds the session (relay/host.rs).
    input: Option<HiddenInput>,
    /// What Ctrl+C is here.
    ctrl_c: CtrlC,
}

impl KeySession {
    /// The keys of standard input's terminal: `None` where standard input is no terminal, an error
    /// where it is one that could not be switched, whose keys would show as they are typed
    /// (AUD-013).
    pub(crate) fn open() -> Option<io::Result<Self>> {
        if remote() {
            let opened = parent::open_keys()?;
            let ctrl_c = CtrlC::Key;
            return Some(opened.map(|()| Self {
                input: None,
                ctrl_c,
            }));
        }
        Self::open_with(CtrlC::Key)
    }

    /// As [`KeySession::open`], in the parent for its worker: Ctrl+C is a signal, which reaches the
    /// parent also while the worker, busy or no longer answering, reads no key (AUD-011-API002).
    pub(crate) fn open_for_worker() -> Option<io::Result<Self>> {
        Self::open_with(CtrlC::Signal)
    }

    fn open_with(ctrl_c: CtrlC) -> Option<io::Result<Self>> {
        if !is_terminal(Stream::Input) {
            return None;
        }
        Some(HiddenInput::open(ctrl_c).map(|input| Self {
            input: Some(input),
            ctrl_c,
        }))
    }

    /// Reads what was typed into `buffer`, of at least 4 bytes, as UTF-8: one character here, in a
    /// worker what the parent has; 0 at the end of the input. An ending signal and Ctrl+Z from
    /// outside end the wait with `Interrupted`, also one that came before it.
    pub(crate) fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if remote() {
            return Ok(taken(&parent::read_keys(buffer.len())?, buffer));
        }
        let input = self
            .input
            .as_mut()
            .ok_or_else(|| io::Error::other("the terminal could not be taken again"))?;
        let character = match input.next_char() {
            Ok(Some(character)) => character,
            Ok(None) => return Ok(0),
            // Bytes that are no UTF-8 come as one byte that is none either: no key, and an answer
            // refused as not UTF-8, the question kept.
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                let slot = buffer.first_mut().ok_or(error)?;
                *slot = 0xFF;
                return Ok(1);
            }
            Err(error) => return Err(error),
        };
        let mut bytes = [0; 4];
        let length = character.encode_utf8(&mut bytes).len();
        let read = buffer.get_mut(..length).map(|slot| {
            slot.copy_from_slice(&bytes[..length]);
            length
        });
        zeroize::Zeroize::zeroize(&mut bytes);
        read.ok_or_else(|| io::Error::other("no room for a character"))
    }

    /// Whether a key comes within `milliseconds`, without taking it.
    pub(crate) fn within(&mut self, milliseconds: u32) -> bool {
        in_parent!(parent::keys_within(milliseconds));
        let wait = Duration::from_millis(milliseconds.into());
        self.input
            .as_mut()
            .is_some_and(|input| input.key_within(wait).unwrap_or(false))
    }

    /// Gives the terminal back for a while, as before a suspension; [`KeySession::resume`] takes it
    /// again.
    pub(crate) fn pause(&mut self) {
        in_parent!(parent::pause_keys());
        if let Some(input) = self.input.take() {
            let _restored = input.restore();
        }
    }

    /// Takes the terminal again after [`KeySession::pause`]; what was typed meanwhile answers
    /// nothing.
    pub(crate) fn resume(&mut self) {
        in_parent!(parent::resume_keys());
        if self.input.is_none() {
            self.input = HiddenInput::open(self.ctrl_c).ok();
        }
    }
}

impl Drop for KeySession {
    /// The terminal gets its settings back; a stop asked for too late for a read to see is made
    /// then.
    fn drop(&mut self) {
        in_parent!(parent::close_keys());
        drop(self.input.take());
        if signals::suspend_requested() {
            signals::suspend_now();
        }
    }
}
