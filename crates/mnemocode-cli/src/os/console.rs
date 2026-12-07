//! The standard descriptors, read and written without std's static buffers (never freed, so never
//! wiped), and the terminal's raw mode and size. Entering raw mode drops typed-ahead input, so a
//! key pressed before a question is never taken as its answer.

#![allow(
    unsafe_code,
    reason = "the descriptors and the terminal's modes are reached through system calls that Rust \
              offers only through unsafe foreign functions (RUST-07: the CLI's os module only)"
)]

use std::io;

use super::signals::suspend_by_default;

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

    /// Whether `first` and `second` are terminals and the same one: one terminal device.
    pub(crate) fn same_terminal(first: Stream, second: Stream) -> bool {
        let device = |stream| {
            let mut status = std::mem::MaybeUninit::<libc::stat>::uninit();
            // SAFETY: fstat writes the status of an open standard descriptor into the buffer.
            (unsafe { libc::fstat(descriptor(stream), status.as_mut_ptr()) } == 0).then(|| {
                // SAFETY: fstat succeeded, so it filled the buffer.
                let status = unsafe { status.assume_init() };
                (status.st_dev, status.st_rdev)
            })
        };
        is_terminal(first)
            && is_terminal(second)
            && device(first).is_some_and(|one| device(second) == Some(one))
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

    /// The terminal's modes before raw mode, restored on drop.
    pub(crate) struct Saved(libc::termios);

    /// The modes of the terminal on standard input; `None` when it is no terminal.
    fn modes_now() -> Option<libc::termios> {
        // SAFETY: a zeroed termios is a valid value that tcgetattr overwrites.
        let mut modes: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: tcgetattr writes the struct, which lives for the call.
        (unsafe { libc::tcgetattr(0, &raw mut modes) } == 0).then_some(modes)
    }

    /// Raw mode on standard input, dropping what was typed ahead; `None` when it is no terminal.
    pub(crate) fn enter_raw() -> Option<Saved> {
        let mut modes = modes_now()?;
        let saved = Saved(modes);
        modes.c_iflag &= !(libc::BRKINT | libc::ICRNL | libc::INPCK | libc::ISTRIP | libc::IXON);
        modes.c_oflag |= libc::ONLCR;
        modes.c_cflag |= libc::CS8;
        modes.c_lflag &= !(libc::ECHO | libc::ICANON | libc::IEXTEN | libc::ISIG);
        modes.c_cc[libc::VMIN] = 1;
        modes.c_cc[libc::VTIME] = 0;
        // SAFETY: tcsetattr reads the struct, which lives for the call.
        (unsafe { libc::tcsetattr(0, libc::TCSAFLUSH, &raw const modes) } == 0).then_some(saved)
    }

    /// Whether the echo that [`enter_no_echo`] turned off is still off, for an abort to give back.
    static ECHO_TAKEN: AtomicBool = AtomicBool::new(false);

    /// Restores the modes saved; the echo, where they have it, is back.
    pub(crate) fn leave_raw(saved: &Saved) {
        // SAFETY: tcsetattr reads the struct, which lives for the call.
        unsafe { libc::tcsetattr(0, libc::TCSANOW, &raw const saved.0) };
        if saved.0.c_lflag & libc::ECHO != 0 {
            ECHO_TAKEN.store(false, Ordering::SeqCst);
        }
    }

    /// Echo off on standard input, the rest as it was; the modes before, `None` when it is no
    /// terminal.
    pub(crate) fn enter_no_echo() -> Option<Saved> {
        let mut modes = modes_now()?;
        let saved = Saved(modes);
        // Marked before the switch, so that an abort just after it gives the echo back.
        ECHO_TAKEN.store(modes.c_lflag & libc::ECHO != 0, Ordering::SeqCst);
        modes.c_lflag &= !libc::ECHO;
        // SAFETY: tcsetattr reads the struct, which lives for the call.
        let switched = unsafe { libc::tcsetattr(0, libc::TCSANOW, &raw const modes) } == 0;
        if !switched {
            ECHO_TAKEN.store(false, Ordering::SeqCst);
        }
        switched.then_some(saved)
    }

    /// Turns back on the echo that [`enter_no_echo`] turned off and nothing gave back, with calls
    /// safe in a signal handler: the last step of an abort while the menu's command runs.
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

    /// Drops what was typed and not read.
    pub(crate) fn drop_typed_ahead() {
        // SAFETY: tcflush takes a descriptor and a queue selector.
        unsafe { libc::tcflush(0, libc::TCIFLUSH) };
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
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use windows_sys::Win32::Foundation::{ERROR_BROKEN_PIPE, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
    use windows_sys::Win32::System::Console::{
        CONSOLE_MODE, ENABLE_PROCESSED_OUTPUT, ENABLE_VIRTUAL_TERMINAL_INPUT,
        ENABLE_VIRTUAL_TERMINAL_PROCESSING, FlushConsoleInputBuffer, GetConsoleCP, GetConsoleMode,
        GetConsoleOutputCP, GetStdHandle, INPUT_RECORD, KEY_EVENT, ReadConsoleW, STD_ERROR_HANDLE,
        STD_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetConsoleCP, SetConsoleMode,
        SetConsoleOutputCP,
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

    /// Whether `first` and `second` are consoles and the same screen buffer. A console can have
    /// several buffers, and two handles of one buffer cannot be told from handles of two: only the
    /// same handle counts, and otherwise each stream keeps its own screen, the private one on
    /// standard error.
    pub(crate) fn same_terminal(first: Stream, second: Stream) -> bool {
        same_buffer(
            is_terminal(first).then(|| handle(first)),
            is_terminal(second).then(|| handle(second)),
        )
    }

    /// Whether two consoles' handles, `None` for a stream that is no console, are one handle.
    fn same_buffer(first: Option<HANDLE>, second: Option<HANDLE>) -> bool {
        matches!((first, second), (Some(one), Some(other)) if one == other)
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

    /// Whether a typed character arrives within `milliseconds`. The console has no wait for that
    /// alone: its queue also holds events that give no character, such as a key's release, so the
    /// queue is looked at every few milliseconds until the time is up (mhfe, hidden_input.rs).
    pub(crate) fn input_within(milliseconds: u32) -> io::Result<bool> {
        use windows_sys::Win32::System::Console::{INPUT_RECORD, KEY_EVENT, PeekConsoleInputW};
        use windows_sys::Win32::System::Threading::Sleep;
        const STEP_MS: u32 = 5;
        const EVENTS: usize = 32;
        if !is_terminal(Stream::Input) {
            return Ok(true);
        }
        let mut waited = 0;
        loop {
            // SAFETY: an all-zero INPUT_RECORD is a valid value that the call overwrites.
            let mut events: [INPUT_RECORD; EVENTS] = unsafe { std::mem::zeroed() };
            let mut count = 0_u32;
            // SAFETY: room for EVENTS records; peeking leaves the events in the queue.
            let peeked = unsafe {
                PeekConsoleInputW(
                    handle(Stream::Input),
                    events.as_mut_ptr(),
                    EVENTS as u32,
                    &mut count,
                )
            } != 0;
            let failure = (!peeked).then(io::Error::last_os_error);
            let typed = peeked
                && events
                    .iter()
                    .take(usize::try_from(count).unwrap_or(0))
                    .any(|event| {
                        // SAFETY: the union holds a key event when EventType says so.
                        u32::from(event.EventType) == KEY_EVENT
                            && unsafe {
                                event.Event.KeyEvent.bKeyDown != 0
                                    && event.Event.KeyEvent.uChar.UnicodeChar != 0
                            }
                    });
            // The copies hold what was typed: wiped before the next look or the answer, a failed
            // look's too.
            for event in &mut events {
                // SAFETY: a live record, overwritten whole with an all-zero one, a valid value;
                // volatile, so that the compiler keeps the write.
                unsafe { ptr::write_volatile(event, std::mem::zeroed()) };
            }
            std::sync::atomic::compiler_fence(Ordering::SeqCst);
            if let Some(failure) = failure {
                return Err(failure);
            }
            if typed {
                return Ok(true);
            }
            if waited >= milliseconds {
                return Ok(false);
            }
            // SAFETY: Sleep takes a duration only.
            unsafe { Sleep(STEP_MS) };
            waited += STEP_MS;
        }
    }

    /// The console's input mode before raw mode, restored on drop.
    pub(crate) struct Saved(CONSOLE_MODE);

    /// The most events read from the console's queue as raw mode begins, typed or pasted ahead:
    /// more refuses raw mode, and the question with it.
    const MOST_TYPED_AHEAD: usize = 16_384;
    /// The events read at once.
    const EVENTS_AT_ONCE: usize = 64;
    /// ReadConsoleInputExW's flag that returns at once, with no event where none waits (wincon.h).
    const CONSOLE_READ_NOWAIT: u16 = 0x0002;

    // ReadConsoleInputExW, which windows-sys does not name, from kernel32 as windows-sys links its
    // own functions.
    #[link(name = "kernel32.dll", kind = "raw-dylib", modifiers = "+verbatim")]
    unsafe extern "system" {
        fn ReadConsoleInputExW(
            input: HANDLE,
            buffer: *mut INPUT_RECORD,
            length: u32,
            read: *mut u32,
            flags: u16,
        ) -> i32;
    }

    /// Raw mode: keys as virtual-terminal input, no line editing, echo or Ctrl+C handling. What was
    /// typed ahead is read to the end of the queue, without waiting, and dropped: a Ctrl+C among
    /// it, a key where the mode before gave it as one, cancels (AUD-014-FUN001), even where the
    /// reading then fails, and one typed after it is the console's signal or a key that stays.
    /// Where the queue cannot be read to its end, raw mode is refused.
    pub(crate) fn enter_raw() -> Option<Saved> {
        let input = handle(Stream::Input);
        let mut mode = 0;
        // SAFETY: the call writes the mode, which lives for it.
        if unsafe { GetConsoleMode(input, &mut mode) } == 0 {
            return None;
        }
        let typed = drop_typed(|records| read_events(input, records));
        if typed.ctrl_c {
            super::super::signals::cancel();
        }
        if !typed.emptied {
            return None;
        }
        // SAFETY: the call takes the handle and a mode.
        if unsafe { SetConsoleMode(input, ENABLE_VIRTUAL_TERMINAL_INPUT) } == 0 {
            return None;
        }
        RAW_ON.store(true, Ordering::SeqCst);
        Some(Saved(mode))
    }

    /// What reading the keys typed ahead found.
    #[derive(Debug, PartialEq, Eq)]
    struct Typed {
        /// A Ctrl+C was among them.
        ctrl_c: bool,
        /// The queue was read to its end.
        emptied: bool,
    }

    /// The events read from the queue, wiped when dropped, whichever way the reading ends.
    struct Events([INPUT_RECORD; EVENTS_AT_ONCE]);

    impl Drop for Events {
        fn drop(&mut self) {
            for record in &mut self.0 {
                // SAFETY: a live record, overwritten whole with a valid one, volatile so that the
                // compiler keeps the write.
                unsafe { ptr::write_volatile(record, empty_record()) };
            }
            std::sync::atomic::compiler_fence(Ordering::SeqCst);
        }
    }

    /// Reads the queue with `read`, which fills a slice and gives how many it read, 0 where none
    /// waits, `None` where it fails, until it is empty, at most [`MOST_TYPED_AHEAD`] events.
    fn drop_typed(mut read: impl FnMut(&mut [INPUT_RECORD]) -> Option<usize>) -> Typed {
        let mut events = Events([empty_record(); EVENTS_AT_ONCE]);
        let mut typed = Typed {
            ctrl_c: false,
            emptied: false,
        };
        let mut seen = 0;
        loop {
            // One past the bound, so that a queue longer than it shows.
            let room = EVENTS_AT_ONCE.min(MOST_TYPED_AHEAD + 1 - seen);
            let Some(slice) = events.0.get_mut(..room) else {
                return typed;
            };
            match read(slice) {
                None => return typed,
                Some(0) => {
                    typed.emptied = true;
                    return typed;
                }
                Some(count) => {
                    let filled = events.0.get(..count.min(room)).unwrap_or_default();
                    typed.ctrl_c |= holds_ctrl_c(filled);
                    seen += count.min(room);
                    if seen > MOST_TYPED_AHEAD {
                        return typed;
                    }
                }
            }
        }
    }

    /// Up to `records.len()` events of the console's queue, taken from it at once; 0 where none
    /// waits.
    fn read_events(input: HANDLE, records: &mut [INPUT_RECORD]) -> Option<usize> {
        let length = u32::try_from(records.len()).unwrap_or(u32::MAX);
        let mut read = 0;
        // SAFETY: fills at most `length` records of the live slice and returns at once.
        let done = unsafe {
            ReadConsoleInputExW(
                input,
                records.as_mut_ptr(),
                length,
                &mut read,
                CONSOLE_READ_NOWAIT,
            )
        };
        if done == 0 {
            return None;
        }
        usize::try_from(read).ok()
    }

    /// Whether `records` hold a Ctrl+C pressed: a key event with the character U+0003, read in
    /// place.
    fn holds_ctrl_c(records: &[INPUT_RECORD]) -> bool {
        records.iter().any(|record| {
            u32::from(record.EventType) == KEY_EVENT && {
                // SAFETY: a key event's record holds a key's record.
                let key = unsafe { &record.Event.KeyEvent };
                // SAFETY: the character as UTF-16, which the W call writes.
                key.bKeyDown != 0 && unsafe { key.uChar.UnicodeChar } == 0x03
            }
        })
    }

    /// A record of no event: all zeros, which every field takes.
    const fn empty_record() -> INPUT_RECORD {
        // SAFETY: an all-zero INPUT_RECORD is a valid value of every field and of the union.
        unsafe { std::mem::zeroed() }
    }

    /// Restores the mode saved.
    pub(crate) fn leave_raw(saved: &Saved) {
        // SAFETY: the call takes the handle and a mode.
        unsafe { SetConsoleMode(handle(Stream::Input), saved.0) };
        RAW_ON.store(false, Ordering::SeqCst);
    }

    /// A Windows console shows no key before a program reads it: the mode is only kept, for a
    /// command that a signal stopped in raw mode.
    pub(crate) fn enter_no_echo() -> Option<Saved> {
        let mut mode = 0;
        // SAFETY: the call writes the mode, which lives for it.
        (unsafe { GetConsoleMode(handle(Stream::Input), &mut mode) } != 0).then_some(Saved(mode))
    }

    /// Drops what was typed and not read.
    pub(crate) fn drop_typed_ahead() {
        // SAFETY: the call takes the handle of the console's input.
        unsafe { FlushConsoleInputBuffer(handle(Stream::Input)) };
    }

    /// The console's code pages before this program, which belong to the console.
    static CODE_PAGES: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];
    /// The modes of standard output's and standard error's console before this program, each with
    /// [`KEPT`] once it is kept.
    static OUTPUT_MODES: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
    /// The mode of standard input's console before this program, with [`KEPT`] once it is kept.
    static INPUT_MODE: AtomicU64 = AtomicU64::new(0);
    /// Whether raw mode is on and not left: only then does the end give the input its mode, so
    /// that what another program in the console set meanwhile, such as a pager, stays.
    static RAW_ON: AtomicBool = AtomicBool::new(false);
    /// The mark of a kept mode, above its 32 bits.
    const KEPT: u64 = 1 << 32;

    /// Gives the console its code pages and output modes back, and its input mode where raw mode
    /// is still on, as after an abort.
    pub(crate) fn restore() {
        let [input, output] = &CODE_PAGES;
        let raw = RAW_ON.swap(false, Ordering::SeqCst);
        // SAFETY: the calls take code pages, handles and modes only; 0, none read, is refused and
        // changes nothing. Each is given back once: a second call finds 0 and changes nothing.
        unsafe {
            SetConsoleCP(input.swap(0, Ordering::SeqCst));
            SetConsoleOutputCP(output.swap(0, Ordering::SeqCst));
            for (stream, kept) in [Stream::Input, Stream::Output, Stream::Error]
                .into_iter()
                .zip([&INPUT_MODE, &OUTPUT_MODES[0], &OUTPUT_MODES[1]])
            {
                let mode = kept.swap(0, Ordering::SeqCst);
                if mode & KEPT != 0 && (stream != Stream::Input || raw) {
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
            // The input's mode, which raw reading changes, comes back at an end in raw mode.
            let mut mode = 0;
            if GetConsoleMode(handle(Stream::Input), &mut mode) != 0 {
                let first = KEPT | u64::from(mode);
                let _first =
                    INPUT_MODE.compare_exchange(0, first, Ordering::SeqCst, Ordering::SeqCst);
            }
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

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows_sys::Win32::System::Console::{
            INPUT_RECORD_0, KEY_EVENT_RECORD, KEY_EVENT_RECORD_0,
        };

        fn key(character: u16, down: bool) -> INPUT_RECORD {
            INPUT_RECORD {
                EventType: u16::try_from(KEY_EVENT).unwrap_or(1),
                Event: INPUT_RECORD_0 {
                    KeyEvent: KEY_EVENT_RECORD {
                        bKeyDown: i32::from(down),
                        wRepeatCount: 1,
                        wVirtualKeyCode: 0,
                        wVirtualScanCode: 0,
                        uChar: KEY_EVENT_RECORD_0 {
                            UnicodeChar: character,
                        },
                        dwControlKeyState: 0,
                    },
                },
            }
        }

        /// A queue given in reads of `batches`, then empty, or failing after them.
        fn queue(
            batches: Vec<Vec<INPUT_RECORD>>,
            fails: bool,
        ) -> impl FnMut(&mut [INPUT_RECORD]) -> Option<usize> {
            let mut left = batches.into_iter();
            move |records| match left.next() {
                Some(batch) => {
                    for (place, record) in records.iter_mut().zip(&batch) {
                        *place = *record;
                    }
                    Some(batch.len().min(records.len()))
                }
                None if fails => None,
                None => Some(0),
            }
        }

        const fn found(ctrl_c: bool, emptied: bool) -> Typed {
            Typed { ctrl_c, emptied }
        }

        // AUD-014-FUN001: a Ctrl+C read with the keys typed ahead, in any read, cancels, also
        // where a later read fails or the queue passes the bound; a released Ctrl+C or a queue
        // without one does not; a queue that empties while it is read is read to its end; a
        // failed read or a queue past the bound refuses raw mode.
        #[test]
        fn a_ctrl_c_typed_ahead_cancels_and_an_unread_queue_refuses() {
            let a = key(u16::from(b'a'), true);
            let pressed = key(0x03, true);
            let released = key(0x03, false);
            let read = |batches, fails| drop_typed(queue(batches, fails));
            assert_eq!(
                read(vec![vec![a, a], vec![pressed]], false),
                found(true, true)
            );
            assert_eq!(read(vec![vec![a, released]], false), found(false, true));
            assert_eq!(read(Vec::new(), false), found(false, true));
            assert_eq!(read(vec![vec![pressed]], true), found(true, false));
            assert_eq!(read(vec![vec![a]], true), found(false, false));
            // The bound: as many events as it allows, then an empty queue, pass; one more does not.
            let full = vec![a; EVENTS_AT_ONCE];
            let fills = MOST_TYPED_AHEAD / EVENTS_AT_ONCE;
            assert_eq!(read(vec![full.clone(); fills], false), found(false, true));
            let mut over = vec![full; fills];
            over.push(vec![pressed]);
            assert_eq!(read(over, false), found(true, false));
            let endless = |records: &mut [INPUT_RECORD]| Some(records.len());
            assert_eq!(drop_typed(endless), found(false, false));
        }

        /// Two streams share one screen only by one handle; another handle, or a stream that is
        /// no console, as standard output into a file, keeps its own.
        #[test]
        fn only_one_handle_is_one_screen_buffer() {
            let (one, other) = (
                ptr::without_provenance_mut(0x10),
                ptr::without_provenance_mut(0x14),
            );
            assert!(same_buffer(Some(one), Some(one)));
            assert!(!same_buffer(Some(one), Some(other)));
            assert!(!same_buffer(None, Some(one)));
            assert!(!same_buffer(None, None));
        }
    }
}

// In a worker each of these asks the parent, which owns the console (relay.rs).
use super::relay::{in_parent, parent, remote};

/// Writes all of `bytes` to `stream`.
pub(crate) fn write_all(stream: Stream, bytes: &[u8]) -> io::Result<()> {
    in_parent!(parent::write_all(stream, bytes.to_vec()));
    system::write_all(stream, bytes)
}

/// Reads what standard input has, up to `buffer`'s length; 0 at its end.
pub(crate) fn read_input(buffer: &mut [u8]) -> io::Result<usize> {
    if remote() {
        let read = parent::read_input(buffer.len())?;
        let length = read.len().min(buffer.len());
        buffer[..length].copy_from_slice(&read[..length]);
        return Ok(length);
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

/// Whether both streams are the same terminal.
pub(crate) fn same_terminal(first: Stream, second: Stream) -> bool {
    in_parent!(parent::same_terminal(first, second));
    system::same_terminal(first, second)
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

/// Runs `body` with the terminal's echo off, and gives the terminal back exactly as it was, also
/// after a command that a signal stopped while it read keys in raw mode. Without it the terminal
/// would show the keys typed for a command before its first question.
pub(crate) fn without_echo<T>(body: impl FnOnce() -> T) -> T {
    let saved = Saved::no_echo();
    let result = body();
    if let Some(saved) = &saved {
        saved.give_back(true);
    }
    result
}

/// Drops what was typed and not read: it answers no question.
pub(crate) fn drop_typed_ahead() {
    in_parent!(parent::drop_typed_ahead());
    system::drop_typed_ahead();
}

/// Terminal modes saved before a change: here, or held by the parent under a number.
enum Saved {
    Here(system::Saved),
    Parent(u32),
}

impl Saved {
    /// Raw mode, dropping what was typed ahead.
    fn raw() -> Option<Self> {
        if remote() {
            return parent::enter_raw().map(Self::Parent);
        }
        system::enter_raw().map(Self::Here)
    }

    /// The echo off.
    fn no_echo() -> Option<Self> {
        if remote() {
            return parent::enter_no_echo().map(Self::Parent);
        }
        system::enter_no_echo().map(Self::Here)
    }

    /// The modes saved, back; `last` where they are not needed again.
    fn give_back(&self, last: bool) {
        match self {
            Self::Here(saved) => system::leave_raw(saved),
            Self::Parent(number) => parent::leave_raw(*number, last),
        }
    }
}

/// SIGTSTP's default, or the handler while raw mode is on, where the console is.
fn suspend_by_default_there(default: bool) {
    in_parent!(parent::suspend_by_default(default));
    suspend_by_default(default);
}

/// The keys typed on the terminal of standard input while this lives, shown nowhere. On Unix
/// secret-protection-core's `HiddenInput`, with Ctrl+C, Ctrl+Z and Ctrl+\ as keys: it switches
/// the terminal, reads the switch back, drops what was typed before it, reads through checked
/// copies of the standard streams, and a signal handler can put it back
/// (`restore_terminal_on_signal`). On Windows raw mode, and in a worker raw mode through its
/// parent, which has the terminal: on Unix only the tests' worker, which takes Windows's way.
/// SIGTSTP from outside gets the handler while it lives, so that the terminal is given back first.
pub(crate) struct KeySession {
    keys: Session,
}

/// Where a key session's keys come from.
enum Session {
    /// secret-protection-core's reading of the terminal; `None` while paused for a suspension.
    #[cfg(unix)]
    Hidden(Option<secret_protection_core::HiddenInput>),
    /// Raw mode, the modes before it saved, here or in the parent.
    Raw(Saved),
}

/// Raw mode, here or in the parent: `None` where standard input is no terminal, and an error where
/// it is one that refused the switch, whose keys would show as they are typed (AUD-013).
fn raw_or_refused() -> Option<io::Result<Session>> {
    match Saved::raw() {
        Some(saved) => Some(Ok(Session::Raw(saved))),
        None if is_terminal(Stream::Input) => Some(Err(io::Error::other(
            "the terminal did not switch off its echo, so what is typed would show",
        ))),
        None => None,
    }
}

/// The hidden reading of the terminal, Ctrl+C a key.
#[cfg(unix)]
fn hidden() -> io::Result<secret_protection_core::HiddenInput> {
    secret_protection_core::HiddenInput::open(secret_protection_core::CtrlC::Key)
}

impl KeySession {
    /// The keys of standard input's terminal: `None` where standard input is no terminal, an error
    /// where it is one that could not be switched.
    pub(crate) fn open() -> Option<io::Result<Self>> {
        // SIGTSTP's handler comes before the switch, and goes again where none was made: a stop
        // between the two would leave the terminal hidden (AUD-013).
        suspend_by_default_there(false);
        let keys = Self::switched();
        if !matches!(keys, Some(Ok(_))) {
            suspend_by_default_there(true);
        }
        keys.map(|keys| keys.map(|keys| Self { keys }))
    }

    /// The terminal of standard input switched to give each key: `None` where it is no terminal.
    fn switched() -> Option<io::Result<Session>> {
        #[cfg(unix)]
        let keys = if remote() {
            raw_or_refused()?
        } else if is_terminal(Stream::Input) {
            hidden().map(|input| Session::Hidden(Some(input)))
        } else {
            return None;
        };
        #[cfg(not(unix))]
        let keys = raw_or_refused()?;
        Some(keys)
    }

    /// Reads what was typed into `buffer`, of at least 4 bytes: on Unix one character, as UTF-8,
    /// elsewhere what the terminal has; 0 at the end of the input. A signal ends the wait with
    /// `Interrupted`.
    pub(crate) fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match &mut self.keys {
            #[cfg(unix)]
            Session::Hidden(Some(input)) => {
                let character = match input.next_char() {
                    Ok(Some(character)) => character,
                    Ok(None) => return Ok(0),
                    // Bytes that are no UTF-8 come as one byte that is none either, as raw mode
                    // gave them: no key, and an answer refused as not UTF-8, the question kept.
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
            #[cfg(unix)]
            Session::Hidden(None) => Err(io::Error::other("the terminal could not be taken again")),
            Session::Raw(_) => read_input(buffer),
        }
    }

    /// Whether a key comes within `milliseconds`, without taking it.
    pub(crate) fn within(&mut self, milliseconds: u32) -> bool {
        match &mut self.keys {
            #[cfg(unix)]
            Session::Hidden(Some(input)) => input
                .key_within(std::time::Duration::from_millis(u64::from(milliseconds)))
                .unwrap_or(false),
            #[cfg(unix)]
            Session::Hidden(None) => false,
            Session::Raw(_) => input_within(milliseconds).unwrap_or(false),
        }
    }

    /// Gives the terminal back for a while, as before a suspension; [`KeySession::resume`] takes it
    /// again.
    pub(crate) fn pause(&mut self) {
        match &mut self.keys {
            #[cfg(unix)]
            Session::Hidden(input) => {
                if let Some(input) = input.take() {
                    let _restored = input.restore();
                }
            }
            Session::Raw(saved) => saved.give_back(false),
        }
    }

    /// Takes the terminal again after [`KeySession::pause`]; what was typed meanwhile answers
    /// nothing.
    pub(crate) fn resume(&mut self) {
        match &mut self.keys {
            #[cfg(unix)]
            Session::Hidden(input) => {
                if input.is_none() {
                    *input = hidden().ok();
                }
            }
            Session::Raw(_) => {
                if remote() {
                    return parent::resume_raw();
                }
                // The modes saved first stay the ones restored on drop; those read now are not
                // kept.
                let _now = system::enter_raw();
            }
        }
    }
}

impl Drop for KeySession {
    /// The terminal gets its settings back, then SIGTSTP its default: a stop between the two finds
    /// nothing hidden (AUD-013).
    fn drop(&mut self) {
        match &mut self.keys {
            Session::Raw(saved) => saved.give_back(true),
            #[cfg(unix)]
            Session::Hidden(input) => drop(input.take()),
        }
        suspend_by_default_there(true);
    }
}
