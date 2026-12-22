//! The standard descriptors, read and written without std's static buffers (never freed, so never
//! wiped), the keys of a terminal, which secret-protection-core's `HiddenInput` reads and which
//! drops what was typed ahead, so that a key pressed before a question is never taken as its
//! answer, and the terminal around a command that this program runs.

#![allow(
    unsafe_code,
    reason = "the descriptors and the terminal's modes are reached through system calls that Rust \
              offers only through unsafe foreign functions (RUST-07: the CLI's os module only)"
)]

use std::io;
use std::time::Duration;

use secret_protection_core::{CtrlC, HiddenInput, PrivateScreen, TerminalState};

use super::signals::{self, suspend_by_default};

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

/// Writes all of `bytes` to standard output.
pub(crate) fn write_output(bytes: &[u8]) -> io::Result<()> {
    write_all(Stream::Output, bytes)
}

/// Writes all of `bytes` to standard error.
pub(crate) fn write_error(bytes: &[u8]) -> io::Result<()> {
    write_all(Stream::Error, bytes)
}

#[cfg(unix)]
pub(super) mod system {
    use super::{Stream, io};
    use std::io::IsTerminal;
    use std::os::fd::{BorrowedFd, RawFd};
    use std::sync::atomic::{AtomicBool, Ordering};

    /// The descriptor of `stream`.
    const fn descriptor(stream: Stream) -> RawFd {
        match stream {
            Stream::Input => 0,
            Stream::Output => 1,
            Stream::Error => 2,
        }
    }

    /// Whether `stream` is a terminal.
    pub(crate) fn is_terminal(stream: Stream) -> bool {
        // SAFETY: the standard descriptors stay open for the life of the process.
        unsafe { BorrowedFd::borrow_raw(descriptor(stream)) }.is_terminal()
    }

    /// Writes all of `bytes` to `stream`, again after an interruption by a signal.
    pub(crate) fn write_all(stream: Stream, mut bytes: &[u8]) -> io::Result<()> {
        while !bytes.is_empty() {
            // SAFETY: write reads at most `bytes.len()` bytes of the slice, which lives for the call.
            let written =
                unsafe { libc::write(descriptor(stream), bytes.as_ptr().cast(), bytes.len()) };
            match usize::try_from(written) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(count) => bytes = bytes.get(count..).unwrap_or_default(),
                Err(_) => {
                    let error = io::Error::last_os_error();
                    if error.kind() != io::ErrorKind::Interrupted {
                        return Err(error);
                    }
                }
            }
        }
        Ok(())
    }

    /// Reads what standard input has, up to `buffer`'s length; 0 at its end. A signal interrupts
    /// the read (`ErrorKind::Interrupted`), which is not tried again: the caller looks at the signal
    /// (ARCHITECTURE.md §5).
    pub(crate) fn read_input(buffer: &mut [u8]) -> io::Result<usize> {
        // SAFETY: read writes at most `buffer.len()` bytes into the slice, which lives for the call.
        let read = unsafe { libc::read(0, buffer.as_mut_ptr().cast(), buffer.len()) };
        usize::try_from(read).map_err(|_| io::Error::last_os_error())
    }

    /// Whether a read of standard input waits for input: not where it is set not to wait
    /// (O_NONBLOCK), whose read fails at once, nor where its settings cannot be read.
    pub(crate) fn input_waits() -> bool {
        // SAFETY: fcntl with F_GETFL reads the flags of a descriptor and changes nothing.
        let flags = unsafe { libc::fcntl(0, libc::F_GETFL) };
        flags >= 0 && flags & libc::O_NONBLOCK == 0
    }

    /// Whether a byte arrives on standard input within `milliseconds`. select, not poll: macOS's
    /// poll does not support terminals (mhfe, hidden_input.rs).
    pub(crate) fn input_within(milliseconds: u32) -> io::Result<bool> {
        // suseconds_t is i64 on Linux and i32 on macOS; the microseconds, below a million, fit both.
        let micros = i32::try_from(milliseconds % 1000 * 1000).unwrap_or(0);
        let tv_usec = libc::suseconds_t::from(micros);
        // SAFETY: an fd_set and a timeval on the stack that select may change, for standard
        // input only; all zero bytes are a valid fd_set.
        let ready = unsafe {
            let mut readable = std::mem::MaybeUninit::<libc::fd_set>::zeroed().assume_init();
            libc::FD_ZERO(&raw mut readable);
            libc::FD_SET(0, &raw mut readable);
            let mut timeout = libc::timeval {
                tv_sec: libc::time_t::from(milliseconds / 1000),
                tv_usec,
            };
            libc::select(
                1,
                &raw mut readable,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &raw mut timeout,
            )
        };
        match ready {
            -1 => {
                // A signal ends the wait without a byte; the caller reads its flags.
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    Ok(false)
                } else {
                    Err(error)
                }
            }
            count => Ok(count > 0),
        }
    }

    /// The modes of the terminal on standard input; `None` when it is no terminal.
    fn modes_now() -> Option<libc::termios> {
        // SAFETY: a zeroed termios is a valid value that tcgetattr overwrites.
        let mut modes: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: tcgetattr writes the struct, which lives for the call.
        (unsafe { libc::tcgetattr(0, &raw mut modes) } == 0).then_some(modes)
    }

    /// Whether the echo that [`take_echo`] turned off is still off, for an abort to give back.
    static ECHO_TAKEN: AtomicBool = AtomicBool::new(false);

    /// Echo off on standard input's terminal, the rest as it was.
    pub(crate) fn take_echo() {
        let Some(mut modes) = modes_now() else {
            return;
        };
        // Marked before the switch, so that an abort just after it gives the echo back.
        ECHO_TAKEN.store(modes.c_lflag & libc::ECHO != 0, Ordering::SeqCst);
        modes.c_lflag &= !libc::ECHO;
        // SAFETY: tcsetattr reads the struct, which lives for the call.
        if unsafe { libc::tcsetattr(0, libc::TCSANOW, &raw const modes) } != 0 {
            ECHO_TAKEN.store(false, Ordering::SeqCst);
        }
    }

    /// The settings from before [`take_echo`] are back, its echo with them.
    pub(crate) fn echo_is_back() {
        ECHO_TAKEN.store(false, Ordering::SeqCst);
    }

    /// Turns back on the echo that [`take_echo`] turned off and nothing gave back, with calls safe
    /// in a signal handler: the last step of an abort while the menu's command runs.
    pub(crate) fn give_echo_back_now() {
        if !ECHO_TAKEN.swap(false, Ordering::SeqCst) {
            return;
        }
        if let Some(mut modes) = modes_now() {
            modes.c_lflag |= libc::ECHO;
            // SAFETY: tcsetattr reads the struct, which lives for the call; safe in a handler.
            unsafe { libc::tcsetattr(0, libc::TCSANOW, &raw const modes) };
        }
    }

    /// Nothing to prepare on Unix: terminals read UTF-8 and show escape sequences.
    pub(crate) const fn prepare() -> bool {
        true
    }

    /// Nothing to give back on Unix.
    pub(crate) fn restore() {}
}

#[cfg(windows)]
pub(super) mod system {
    use super::{Stream, io};
    use std::io::IsTerminal;
    use std::os::windows::io::BorrowedHandle;
    use std::ptr;
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
    use windows_sys::Win32::Foundation::{ERROR_BROKEN_PIPE, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
    use windows_sys::Win32::System::Console::{
        ENABLE_PROCESSED_OUTPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleCP, GetConsoleMode,
        GetConsoleOutputCP, GetStdHandle, ReadConsoleW, STD_ERROR_HANDLE, STD_HANDLE,
        STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetConsoleCP, SetConsoleMode, SetConsoleOutputCP,
    };

    /// UTF-8's code page.
    const UTF8: u32 = 65001;

    fn handle(stream: Stream) -> HANDLE {
        let which: STD_HANDLE = match stream {
            Stream::Input => STD_INPUT_HANDLE,
            Stream::Output => STD_OUTPUT_HANDLE,
            Stream::Error => STD_ERROR_HANDLE,
        };
        // SAFETY: GetStdHandle takes a constant and returns the process's own handle.
        unsafe { GetStdHandle(which) }
    }

    /// Whether `stream` is a console.
    pub(crate) fn is_terminal(stream: Stream) -> bool {
        let handle = handle(stream);
        // SAFETY: a standard handle that GetStdHandle gives, neither null (none) nor
        // INVALID_HANDLE_VALUE (its failure), stays open for the life of the process.
        !handle.is_null()
            && handle != INVALID_HANDLE_VALUE
            && unsafe { BorrowedHandle::borrow_raw(handle) }.is_terminal()
    }

    /// Writes all of `bytes` to `stream`, as UTF-8 (`prepare` set the console's code page).
    pub(crate) fn write_all(stream: Stream, mut bytes: &[u8]) -> io::Result<()> {
        let handle = handle(stream);
        while !bytes.is_empty() {
            let chunk = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
            let mut written = 0;
            // SAFETY: WriteFile reads at most `chunk` bytes of the slice, which lives for the call.
            if unsafe { WriteFile(handle, bytes.as_ptr(), chunk, &mut written, ptr::null_mut()) }
                == 0
            {
                return Err(io::Error::last_os_error());
            }
            let count = usize::try_from(written).unwrap_or(0);
            if count == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            bytes = bytes.get(count..).unwrap_or_default();
        }
        Ok(())
    }

    /// Reads what standard input has as UTF-8, up to `buffer`'s length; 0 at its end. A console is
    /// read in UTF-16 (ReadConsoleW) and converted, a surrogate pair always whole.
    pub(crate) fn read_input(buffer: &mut [u8]) -> io::Result<usize> {
        let input = handle(Stream::Input);
        if !is_terminal(Stream::Input) {
            let mut read = 0;
            let length = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
            // SAFETY: ReadFile writes at most `length` bytes into the slice, which lives for the call.
            if unsafe {
                ReadFile(
                    input,
                    buffer.as_mut_ptr(),
                    length,
                    &mut read,
                    ptr::null_mut(),
                )
            } == 0
            {
                let error = io::Error::last_os_error();
                // The writer of a pipe closed it: the end of the input.
                if error.raw_os_error() == i32::try_from(ERROR_BROKEN_PIPE).ok() {
                    return Ok(0);
                }
                return Err(error);
            }
            return Ok(usize::try_from(read).unwrap_or(0));
        }
        // Each UTF-16 unit takes at most three bytes; one more unit completes a pair. The units
        // are typed keys, wiped on every way out (RUST-13).
        let mut units = zeroize::Zeroizing::new([0_u16; 64]);
        let wanted = (buffer.len() / 3).clamp(2, units.len() - 1);
        let mut read = 0;
        // SAFETY: ReadConsoleW writes at most `wanted` units into the array, which lives for the
        // call.
        if unsafe {
            ReadConsoleW(
                input,
                units.as_mut_ptr().cast(),
                u32::try_from(wanted).unwrap_or(2),
                &mut read,
                ptr::null(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut count = usize::try_from(read).unwrap_or(0);
        if count > 0
            && units
                .get(count - 1)
                .is_some_and(|unit| (0xD800..0xDC00).contains(unit))
            && count < units.len()
        {
            let mut more = 0;
            // SAFETY: one more unit, written into the array past the units read.
            if unsafe {
                ReadConsoleW(
                    input,
                    units.as_mut_ptr().add(count).cast(),
                    1,
                    &mut more,
                    ptr::null(),
                )
            } != 0
            {
                count += usize::try_from(more).unwrap_or(0);
            }
        }
        let mut written = 0;
        for character in char::decode_utf16(units.iter().take(count).copied()) {
            let character = character.unwrap_or(char::REPLACEMENT_CHARACTER);
            let mut encoded = zeroize::Zeroizing::new([0; 4]);
            let bytes = character.encode_utf8(&mut *encoded).as_bytes();
            let Some(target) = buffer.get_mut(written..written + bytes.len()) else {
                break;
            };
            target.copy_from_slice(bytes);
            written += bytes.len();
        }
        Ok(written)
    }

    /// Whether standard input has something to read: a pipe or a file, whose read is waited for. A
    /// console's keys are secret-protection-core's to look at ([`super::KeySession`]).
    pub(crate) fn input_within(_milliseconds: u32) -> io::Result<bool> {
        Ok(true)
    }

    /// A Windows console shows no key before a program reads it.
    pub(crate) const fn take_echo() {}

    /// Nothing was taken.
    pub(crate) const fn echo_is_back() {}

    /// Nothing was taken.
    pub(crate) const fn give_echo_back_now() {}

    /// The console's code pages before this program, which belong to the console.
    static CODE_PAGES: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];
    /// The modes of standard output's and standard error's console before this program, each with
    /// [`KEPT`] once it is kept.
    static OUTPUT_MODES: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
    /// The mark of a kept mode, above its 32 bits.
    const KEPT: u64 = 1 << 32;

    /// Gives the console its code pages and output modes back; a hidden reading's input mode is
    /// secret-protection-core's to give back, after an abort too.
    pub(crate) fn restore() {
        let [input, output] = &CODE_PAGES;
        // SAFETY: the calls take code pages, handles and modes only; 0, none read, is refused and
        // changes nothing. Each is given back once: a second call finds 0 and changes nothing.
        unsafe {
            SetConsoleCP(input.swap(0, Ordering::SeqCst));
            SetConsoleOutputCP(output.swap(0, Ordering::SeqCst));
            for (stream, kept) in [Stream::Output, Stream::Error]
                .into_iter()
                .zip(&OUTPUT_MODES)
            {
                let mode = kept.swap(0, Ordering::SeqCst);
                if mode & KEPT != 0 {
                    let mode = u32::try_from(mode & u64::from(u32::MAX)).unwrap_or_default();
                    SetConsoleMode(handle(stream), mode);
                }
            }
        }
    }

    /// UTF-8 in and out of the console, and escape sequences on its output; whether standard
    /// error's console, where the private screen is, reads back as showing them (one that is no
    /// console has no screen to keep). A console that does not is never given the private screen.
    pub(crate) fn prepare() -> bool {
        let mut shown = true;
        let [input, output] = &CODE_PAGES;
        // SAFETY: the calls take code pages, handles and modes only.
        unsafe {
            // The pages found first are kept until restore: a worker's start asks this process to
            // prepare its console again (os::relay), when it is in UTF-8 already.
            let _first =
                input.compare_exchange(0, GetConsoleCP(), Ordering::SeqCst, Ordering::SeqCst);
            let _first = output.compare_exchange(
                0,
                GetConsoleOutputCP(),
                Ordering::SeqCst,
                Ordering::SeqCst,
            );
            SetConsoleCP(UTF8);
            SetConsoleOutputCP(UTF8);
            // Both modes are read before either changes: standard output and standard error may be
            // one screen buffer, whose first change the second read would keep (AUD-013).
            let mut found = [None; 2];
            for ((stream, kept), found) in [Stream::Output, Stream::Error]
                .into_iter()
                .zip(&OUTPUT_MODES)
                .zip(&mut found)
            {
                let mut mode = 0;
                if GetConsoleMode(handle(stream), &mut mode) == 0 {
                    continue;
                }
                let first = KEPT | u64::from(mode);
                let _first = kept.compare_exchange(0, first, Ordering::SeqCst, Ordering::SeqCst);
                *found = Some(mode);
            }
            for (stream, mode) in [Stream::Output, Stream::Error].into_iter().zip(found) {
                let Some(mode) = mode else {
                    continue;
                };
                let wanted = mode | ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING;
                let mut now = 0;
                let confirmed = SetConsoleMode(handle(stream), wanted) != 0
                    && GetConsoleMode(handle(stream), &mut now) != 0
                    && now & wanted == wanted;
                if stream == Stream::Error && !confirmed {
                    shown = false;
                }
            }
        }
        shown
    }
}

// In a worker each of these asks the parent, which owns the console (relay.rs).
use super::relay::{in_parent, parent, remote};

/// Writes all of `bytes` to `stream`.
pub(crate) fn write_all(stream: Stream, bytes: &[u8]) -> io::Result<()> {
    in_parent!(parent::write_all(stream, bytes.to_vec()));
    system::write_all(stream, bytes)
}

/// Copies into `buffer` what the parent `read` for a worker, no more than it was asked for.
fn taken(read: &[u8], buffer: &mut [u8]) -> usize {
    let length = read.len().min(buffer.len());
    buffer[..length].copy_from_slice(&read[..length]);
    length
}

/// Reads what standard input has, up to `buffer`'s length; 0 at its end.
pub(crate) fn read_input(buffer: &mut [u8]) -> io::Result<usize> {
    if remote() {
        return Ok(taken(&parent::read_input(buffer.len())?, buffer));
    }
    system::read_input(buffer)
}

/// Whether standard input has something to read within `milliseconds`.
pub(crate) fn input_within(milliseconds: u32) -> io::Result<bool> {
    in_parent!(parent::input_within(milliseconds));
    system::input_within(milliseconds)
}

/// Whether `stream` is a terminal.
pub(crate) fn is_terminal(stream: Stream) -> bool {
    in_parent!(parent::is_terminal(stream));
    system::is_terminal(stream)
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

/// Prepares the console for UTF-8 and escape sequences, on Windows; nothing elsewhere. Whether
/// standard error's console shows the sequences, which the private screen needs.
pub(crate) fn prepare() -> bool {
    in_parent!(parent::prepare());
    system::prepare()
}

/// Gives the console what [`prepare`] changed back.
pub(crate) fn restore() {
    in_parent!(parent::restore());
    system::restore();
}

/// Runs `body`, a command of this program in its own process, with the terminal's echo off, and
/// gives the terminal back exactly as it was, also after a command that a signal stopped while it
/// read keys; what was typed and not read is dropped. Without it the terminal would show the keys
/// typed for the command before its first question. Never in a worker, which starts no command.
pub(crate) fn without_echo<T>(body: impl FnOnce() -> T) -> T {
    let saved = system::is_terminal(Stream::Input)
        .then(TerminalState::save)
        .and_then(Result::ok);
    if saved.is_some() {
        system::take_echo();
    }
    let result = body();
    match saved.map(|saved| saved.restore()) {
        Some(Ok(())) => system::echo_is_back(),
        Some(Err(_)) => system::give_echo_back_now(),
        None => {}
    }
    result
}

/// How long a read of the input waits at a time before it looks at the signals.
const SIGNAL_LOOK_MS: u32 = 100;

/// Waits until `within` says input waits, in steps of [`SIGNAL_LOOK_MS`], and ends with
/// `Interrupted` once `signalled`, an ending signal or a stop: one that came after the caller
/// looked at the signals, and before this read, would otherwise wait for the next key. Looked at
/// again once input waits, which narrows the window before the read to the calls between.
fn until_input_or_signal(
    mut within: impl FnMut(u32) -> io::Result<bool>,
    signalled: impl Fn() -> bool,
) -> io::Result<()> {
    loop {
        if signalled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if within(SIGNAL_LOOK_MS)? {
            return if signalled() {
                Err(io::ErrorKind::Interrupted.into())
            } else {
                Ok(())
            };
        }
    }
}

/// Whether an ending signal or a stop (SIGTSTP) is recorded, which the caller of a read answers.
fn signalled() -> bool {
    signals::pending_signal().is_some() || signals::suspend_requested()
}

/// Waits for standard input to have something to read, or for a signal; input set not to wait is
/// read at once, which then fails in the system's words. Windows waits in the read itself.
pub(super) fn wait_for_input() -> io::Result<()> {
    #[cfg(unix)]
    if system::input_waits() {
        return until_input_or_signal(system::input_within, signalled);
    }
    Ok(())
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
        if !system::is_terminal(Stream::Input) {
            return None;
        }
        // SIGTSTP's handler comes before the switch, and goes again where none was made: a stop
        // between the two would leave the terminal hidden (AUD-013).
        suspend_by_default(false);
        let keys = HiddenInput::open(ctrl_c);
        if keys.is_err() {
            suspend_by_default(true);
        }
        Some(keys.map(|input| Self {
            input: Some(input),
            ctrl_c,
        }))
    }

    /// Reads what was typed into `buffer`, of at least 4 bytes, as UTF-8: one character here, in a
    /// worker what the parent has; 0 at the end of the input. A signal ends the wait with
    /// `Interrupted`.
    pub(crate) fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if remote() {
            return Ok(taken(&parent::read_keys(buffer.len())?, buffer));
        }
        let input = self
            .input
            .as_mut()
            .ok_or_else(|| io::Error::other("the terminal could not be taken again"))?;
        until_input_or_signal(
            |milliseconds| input.key_within(Duration::from_millis(milliseconds.into())),
            signalled,
        )?;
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
    /// The terminal gets its settings back, then SIGTSTP its default: a stop between the two finds
    /// nothing hidden (AUD-013).
    fn drop(&mut self) {
        in_parent!(parent::close_keys());
        drop(self.input.take());
        suspend_by_default(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A signal recorded after the caller looked at the signals, while the read waits for its input,
    /// ends the wait at the next step instead of waiting for a key; input ends it at once.
    #[test]
    fn a_signal_between_the_look_and_the_read_ends_the_wait() {
        let steps = std::cell::Cell::new(0);
        let waited = until_input_or_signal(
            |milliseconds| {
                assert_eq!(milliseconds, SIGNAL_LOOK_MS);
                steps.set(steps.get() + 1);
                Ok(false)
            },
            || steps.get() == 2,
        );
        assert_eq!(
            waited.map_err(|error| error.kind()),
            Err(io::ErrorKind::Interrupted)
        );
        assert_eq!(steps.get(), 2);
        assert!(until_input_or_signal(|_| Ok(true), || false).is_ok());
        // A signal that comes as input arrives is answered before the read.
        let looks = std::cell::Cell::new(0);
        let late = until_input_or_signal(
            |_| Ok(true),
            || {
                looks.set(looks.get() + 1);
                looks.get() == 2
            },
        );
        assert_eq!(
            late.map_err(|error| error.kind()),
            Err(io::ErrorKind::Interrupted)
        );
        let broken = until_input_or_signal(|_| Err(io::ErrorKind::BrokenPipe.into()), || false);
        assert_eq!(
            broken.map_err(|error| error.kind()),
            Err(io::ErrorKind::BrokenPipe)
        );
    }
}
