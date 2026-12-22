//! The signals that end or suspend a command (ARCHITECTURE.md §5). Handlers set a flag, without
//! SA_RESTART, and on Unix an ending one also puts the hidden terminal back through
//! secret-protection-core's handler-safe restore; the key read then returns `Interrupted` and the
//! main thread does the cleanup, which is not async-signal-safe, then exits with 128 + the signal.
//! While keys are read SIGTSTP is caught the same way, so the terminal is given back before the
//! process stops ([`suspend_now`]).

#![allow(
    unsafe_code,
    reason = "signal handlers and the console handler are installed through system calls that Rust \
              offers only through unsafe foreign functions (RUST-07: the CLI's os module only)"
)]

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// A signal that ends the command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signal {
    /// SIGINT, or Ctrl+C or Ctrl+Break on Windows.
    Interrupt,
    /// SIGQUIT (Ctrl+\ outside raw mode).
    Quit,
    /// SIGTERM, or Windows's shutdown and logoff.
    Terminate,
    /// SIGHUP, or a closed console window.
    Hangup,
}

impl Signal {
    /// The exit status of a command that this signal ended: 128 + the signal's number, 130 for
    /// SIGINT and SIGQUIT alike (TS for SIGINT, mhfe for SIGQUIT).
    pub(crate) const fn exit_status(self) -> u8 {
        match self {
            Self::Interrupt | Self::Quit => 130,
            Self::Terminate => 143,
            Self::Hangup => 129,
        }
    }

    /// Whether the person cancelled ("Cancelled."), rather than the system ending the command.
    pub(crate) const fn is_cancel(self) -> bool {
        matches!(self, Self::Interrupt | Self::Quit)
    }

    const fn index(self) -> u8 {
        match self {
            Self::Interrupt => 1,
            Self::Quit => 2,
            Self::Terminate => 3,
            Self::Hangup => 4,
        }
    }

    const fn of_index(index: u8) -> Option<Self> {
        match index {
            1 => Some(Self::Interrupt),
            2 => Some(Self::Quit),
            3 => Some(Self::Terminate),
            4 => Some(Self::Hangup),
            _ => None,
        }
    }
}

/// The ending signals received, which a handler records with atomics alone.
struct Asked {
    /// The one to act on, as [`Signal::index`]; 0 for none.
    pending: AtomicU8,
    /// Whether a signal arrived while an earlier one was pending: the wait for a worker then ends
    /// (relay/host.rs), whatever it does (AUD-011-API002).
    again: AtomicBool,
}

impl Asked {
    const fn new() -> Self {
        Self {
            pending: AtomicU8::new(0),
            again: AtomicBool::new(false),
        }
    }

    /// Puts `to` in the place of `from`; whether `from` was there.
    fn replace(&self, from: u8, to: u8) -> bool {
        self.pending
            .compare_exchange(from, to, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }

    /// Records `signal`, keeping the first; whether it is the first.
    fn record(&self, signal: Signal) -> bool {
        self.replace(0, signal.index())
    }

    /// Records `signal` from the system. The first asks the command to end, which cleans up; one
    /// more, from a person who waits no longer or a console that closes, also ends the wait for a
    /// worker. One that ends the program takes the place of a cancel, which the menu forgets.
    fn receive(&self, signal: Signal) {
        if self.record(signal) {
            return;
        }
        self.again.store(true, Ordering::SeqCst);
        if !signal.is_cancel() {
            for cancel in [Signal::Interrupt, Signal::Quit] {
                let _replaced = self.replace(cancel.index(), signal.index());
            }
        }
    }

    /// Forgets a cancel; an ending signal stays.
    fn forget_cancel(&self) {
        for cancel in [Signal::Interrupt, Signal::Quit] {
            if self.replace(cancel.index(), 0) {
                self.again.store(false, Ordering::SeqCst);
            }
        }
    }

    fn pending(&self) -> Option<Signal> {
        Signal::of_index(self.pending.load(Ordering::SeqCst))
    }
}

/// The ending signals this process received.
static ASKED: Asked = Asked::new();
/// Whether SIGTSTP arrived and the command has not stopped for it yet.
static SUSPEND: AtomicBool = AtomicBool::new(false);
/// Whether the main thread finished its cleanup, for Windows's closed console.
static CLEANED: AtomicBool = AtomicBool::new(false);

/// Records `signal` from the system ([`Asked::receive`]).
fn receive(signal: Signal) {
    ASKED.receive(signal);
}

/// Whether a signal arrived again, for the wait for a worker to look at.
pub(super) const fn asked_again() -> &'static AtomicBool {
    &ASKED.again
}

// A worker's signals are its parent's, which owns the console (relay.rs).
use super::console::Stream;
use super::relay::{in_parent, parent, remote};

/// The ending signal received, if any.
pub(crate) fn pending_signal() -> Option<Signal> {
    in_parent!(parent::pending_signal());
    ASKED.pending()
}

/// Records a Ctrl+C read among keys that nothing else will read.
pub(crate) fn cancel() {
    in_parent!(parent::cancel());
    let _first = ASKED.record(Signal::Interrupt);
}

/// Forgets a Ctrl+C that was meant for a command, which has ended: it cancels nothing here. An
/// ending signal stays. The menu's alone, never a worker's, which could so take back what the person
/// asks of its parent.
pub(crate) fn forget_cancel() {
    ASKED.forget_cancel();
}

/// The streams whose terminal shows the private screen now, a bit each ([`stream_bit`]): marked by
/// this process's private screen, and by a parent for its worker's (relay/host.rs). An abort drops
/// nothing, so its handler and the panic hook leave the screen from these (AUD-013).
static PRIVATE_SCREEN: AtomicU8 = AtomicU8::new(0);

/// What leaving a private screen writes where nothing else will: clear it, leave it, show the
/// cursor.
const LEAVE_NOW: &[u8] = b"\x1b[2J\x1b[H\x1b[?1049l\x1b[?25h";

const fn stream_bit(stream: Stream) -> u8 {
    match stream {
        Stream::Input => 0,
        Stream::Output => 1,
        Stream::Error => 2,
    }
}

/// Marks the private screen on `stream`'s terminal as shown or left. A worker's screen is its
/// parent's to leave, so a worker marks nothing.
pub(crate) fn mark_private_screen(stream: Stream, shown: bool) {
    if remote() {
        return;
    }
    let bit = stream_bit(stream);
    if shown {
        PRIVATE_SCREEN.fetch_or(bit, Ordering::SeqCst);
    } else {
        PRIVATE_SCREEN.fetch_and(!bit, Ordering::SeqCst);
    }
}

/// Clears and leaves each private screen still marked, once, with one write each and neither a
/// lock nor an allocation, so that a signal handler or a panic hook may call it; whether the
/// terminal took every leave whole.
pub(crate) fn leave_private_screen_now() -> bool {
    let shown = PRIVATE_SCREEN.swap(0, Ordering::SeqCst);
    let mut left = true;
    for stream in [Stream::Error, Stream::Output] {
        if shown & stream_bit(stream) != 0 {
            left &= system::write_once(stream, LEAVE_NOW);
        }
    }
    left
}

/// The command's last try at a private screen still marked, as [`leave_private_screen_now`]:
/// whether the terminal took it. The tests' builds take it as refused at "again".
pub(crate) fn leave_private_screen_at_end() -> bool {
    if switch_refused_in_tests("again") {
        return PRIVATE_SCREEN.swap(0, Ordering::SeqCst) == 0;
    }
    leave_private_screen_now()
}

/// Where a panic aborts, nothing is dropped: a panic hook leaves the private screen before the
/// message, which then shows on the main screen, and on Windows gives the console back.
/// secret-protection-core's hook, installed when keys are first read, runs before this one and
/// gives a Unix terminal its modes back.
pub(crate) fn leave_screen_on_panic() {
    if !cfg!(panic = "abort") {
        return;
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _left = leave_private_screen_now();
        system::give_back_console();
        previous(info);
    }));
}

/// Passes the signals that end this process on to `command` while it runs, the menu's command or
/// the copy of a session's first program, so that it cleans up and ends too; none after `None`.
pub(super) fn pass_signals_to(command: Option<u32>) {
    system::pass_signals_to(command);
}

/// Says that the cleanup after a signal is done, so that a waiting console handler lets Windows
/// close the console.
pub(crate) fn cleanup_done() {
    in_parent!(parent::cleanup_done());
    CLEANED.store(true, Ordering::SeqCst);
}

#[cfg(unix)]
mod system {
    use super::{ASKED, Ordering, SUSPEND, Signal, Stream, leave_private_screen_now, receive};
    use std::sync::atomic::AtomicI32;

    /// The command this process waits for, which its ending signals are passed to; 0 for none.
    static COMMAND: AtomicI32 = AtomicI32::new(0);
    /// How long an abort waits for the command it hung up, in steps of 10 ms: a command's cleanup
    /// is short. One still busy, such as with Argon2, ends on its own later, and where its group
    /// still has the terminal it may then put back the modes it found, without echo.
    const COMMAND_END_STEPS: u32 = 100;

    /// Records the command; a signal that came between its start and now, which its handler could
    /// not pass on, goes to it at once. Passed twice, a signal is kept once.
    pub(super) fn pass_signals_to(command: Option<u32>) {
        let id = command.and_then(|id| libc::pid_t::try_from(id).ok());
        COMMAND.store(id.unwrap_or(0), Ordering::SeqCst);
        if let Some(signal) = ASKED.pending() {
            pass_on(number_of(signal));
        }
    }

    /// The number of `signal`.
    const fn number_of(signal: Signal) -> libc::c_int {
        match signal {
            Signal::Interrupt => libc::SIGINT,
            Signal::Quit => libc::SIGQUIT,
            Signal::Terminate => libc::SIGTERM,
            Signal::Hangup => libc::SIGHUP,
        }
    }

    /// Sends `number` to the command this process waits for, where there is one; whether there
    /// was. The command's number stays its own until this process waits for its end, except in
    /// the few instructions between that wait and forgetting it, a window that only a system
    /// handing out every process number in that time could use.
    fn pass_on(number: libc::c_int) -> bool {
        let command = COMMAND.load(Ordering::SeqCst);
        if command > 0 {
            // SAFETY: kill takes a process and a signal number, and is safe in a handler.
            unsafe {
                libc::kill(command, number);
            }
        }
        command > 0
    }

    /// Waits a second at most for the command to end, with calls that are safe in a handler; one
    /// that ended is forgotten at once, so that no signal goes to its number after.
    fn wait_for_command_briefly() {
        let command = COMMAND.load(Ordering::SeqCst);
        for _ in 0..COMMAND_END_STEPS {
            let mut status = 0;
            // SAFETY: waitpid writes the status, which lives for the call; safe in a handler.
            let ended = unsafe { libc::waitpid(command, &raw mut status, libc::WNOHANG) };
            let interrupted = std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR);
            if ended > 0 {
                COMMAND.store(0, Ordering::SeqCst);
                return;
            }
            if ended < 0 && !interrupted {
                return;
            }
            // SAFETY: poll with no descriptor waits out its timeout; POSIX lists it as safe in a
            // handler.
            unsafe { libc::poll(std::ptr::null_mut(), 0, 10) };
        }
    }

    /// Runs `work` and puts errno back as it was, as code in a signal handler must: the code it cut
    /// short may be about to read it (secret-protection-core's way).
    fn keeping_errno(work: impl FnOnce()) {
        let place = errno_place();
        // SAFETY: the C library's place of this thread's errno, valid for the thread's life.
        let before = place.map(|place| unsafe { *place });
        work();
        if let (Some(place), Some(before)) = (place, before) {
            // SAFETY: as above.
            unsafe { *place = before };
        }
    }

    /// Where the C library keeps this thread's errno.
    #[cfg(target_os = "linux")]
    fn errno_place() -> Option<*mut libc::c_int> {
        // SAFETY: takes nothing and returns the calling thread's place.
        Some(unsafe { libc::__errno_location() })
    }

    #[cfg(target_vendor = "apple")]
    fn errno_place() -> Option<*mut libc::c_int> {
        // SAFETY: takes nothing and returns the calling thread's place.
        Some(unsafe { libc::__error() })
    }

    /// Other systems: errno stays as the work left it.
    #[cfg(not(any(target_os = "linux", target_vendor = "apple")))]
    const fn errno_place() -> Option<*mut libc::c_int> {
        None
    }

    /// Records the signal; an ending one also puts back the terminal that a key session hid, with
    /// secret-protection-core's handler-safe restore, so that the terminal shows what is typed
    /// even where the main thread is slow to leave. The main thread then ends the reading, which
    /// that restore makes `Interrupted`, and leaves the private screen. SIGTSTP keeps the terminal
    /// hidden: the session gives it back itself before it stops, and takes it again after.
    extern "C" fn on_signal(number: libc::c_int) {
        keeping_errno(|| {
            let ending = match number {
                libc::SIGINT => Signal::Interrupt,
                libc::SIGQUIT => Signal::Quit,
                libc::SIGTERM => Signal::Terminate,
                libc::SIGHUP => Signal::Hangup,
                libc::SIGTSTP => {
                    SUSPEND.store(true, Ordering::SeqCst);
                    return;
                }
                _ => return,
            };
            receive(ending);
            secret_protection_core::restore_terminal_on_signal();
            let _passed = pass_on(number);
        });
    }

    /// SIGABRT, which an abort raises: a panic in a build that aborts, an allocation the memory cap
    /// refuses, an overflowed stack. Nothing else runs then, so the handler leaves the private screen
    /// and puts the terminal back. It is taken off as it runs and raises the signal again, which
    /// then ends the process by its default as soon as the handler returns, whoever sent it.
    extern "C" fn on_abort(number: libc::c_int) {
        let _left = leave_private_screen_now();
        secret_protection_core::restore_terminal_on_signal();
        // The command loses this process as it would lose its terminal: it ends too, and puts back
        // the modes it found, with the echo that this process turned off; the echo comes back
        // once it has ended.
        if pass_on(libc::SIGHUP) {
            wait_for_command_briefly();
        }
        super::super::console::system::give_echo_back_now();
        // SAFETY: raise takes a signal number; blocked while its handler runs, it waits for it.
        unsafe {
            libc::raise(number);
        }
    }

    /// Nothing: secret-protection-core's panic hook gives the terminal its modes back.
    pub(super) const fn give_back_console() {}

    /// One write of `bytes` to `stream`, safe in a signal handler; what it does not take is lost.
    /// Whether it took them whole.
    pub(super) fn write_once(stream: Stream, bytes: &[u8]) -> bool {
        let descriptor = match stream {
            Stream::Output => libc::STDOUT_FILENO,
            Stream::Input | Stream::Error => libc::STDERR_FILENO,
        };
        // SAFETY: write reads at most `bytes.len()` bytes of the slice, which lives for the call.
        let written = unsafe { libc::write(descriptor, bytes.as_ptr().cast(), bytes.len()) };
        usize::try_from(written).is_ok_and(|written| written == bytes.len())
    }

    /// Sets `handler` for `signal` without SA_RESTART; whether it reads back as set.
    fn install(signal: libc::c_int, handler: libc::sighandler_t) -> bool {
        install_with(signal, handler, 0)
    }

    /// Sets `handler` for `signal` with `flags`; whether it reads back as set.
    fn install_with(signal: libc::c_int, handler: libc::sighandler_t, flags: libc::c_int) -> bool {
        // SAFETY: a zeroed sigaction is a valid empty one; sigaction reads the first structure and
        // writes the second during the call only.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = handler;
            action.sa_flags = flags;
            libc::sigemptyset(&raw mut action.sa_mask);
            let mut current: libc::sigaction = std::mem::zeroed();
            libc::sigaction(signal, &raw const action, std::ptr::null_mut()) == 0
                && libc::sigaction(signal, std::ptr::null(), &raw mut current) == 0
                && current.sa_sigaction == handler
        }
    }

    fn handler() -> libc::sighandler_t {
        on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t
    }

    /// The handlers of SIGINT, SIGQUIT, SIGTERM and SIGHUP, and SIGABRT's, once, which only cleans
    /// up; whether all read back.
    pub(super) fn handle_signals() -> bool {
        let on_abort = on_abort as extern "C" fn(libc::c_int) as libc::sighandler_t;
        let abort = !super::refused_in_tests("SIGABRT")
            && install_with(libc::SIGABRT, on_abort, libc::SA_RESETHAND);
        let ending = [
            (libc::SIGINT, "SIGINT"),
            (libc::SIGQUIT, "SIGQUIT"),
            (libc::SIGTERM, "SIGTERM"),
            (libc::SIGHUP, "SIGHUP"),
        ];
        // Every handler is installed, whether or not an earlier one was refused.
        let refused = ending
            .into_iter()
            .filter(|&(signal, name)| super::refused_in_tests(name) || !install(signal, handler()))
            .count();
        let [interrupt, quit, terminate, hangup] = ending.map(|(signal, _)| signal);
        let delivered = !super::refused_in_tests("delivery")
            && deliver(&[libc::SIGABRT, interrupt, quit, terminate, hangup]);
        abort && refused == 0 && delivered
    }

    /// Unblocks `signals` for this thread, whose mask the threads it starts take, as a launcher may
    /// have left them blocked and a blocked signal reaches no handler (AUD-017-SEC002); whether
    /// none reads back as blocked.
    pub(super) fn deliver(signals: &[libc::c_int]) -> bool {
        // SAFETY: a zeroed sigset_t is valid storage for sigemptyset, which fills it, and for
        // pthread_sigmask, which reads the first set and writes the second during the call only.
        unsafe {
            let mut wanted: libc::sigset_t = std::mem::zeroed();
            let mut now: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&raw mut wanted);
            for &signal in signals {
                libc::sigaddset(&raw mut wanted, signal);
            }
            libc::pthread_sigmask(libc::SIG_UNBLOCK, &raw const wanted, std::ptr::null_mut()) == 0
                && libc::pthread_sigmask(libc::SIG_BLOCK, std::ptr::null(), &raw mut now) == 0
                && signals
                    .iter()
                    .all(|&signal| libc::sigismember(&raw const now, signal) == 0)
        }
    }

    /// Gives SIGTSTP its default, or the handler that raw mode needs: nothing but raw mode has a
    /// terminal to restore before the process stops.
    pub(super) fn suspend_by_default(default: bool) {
        install(
            libc::SIGTSTP,
            if default { libc::SIG_DFL } else { handler() },
        );
    }

    /// Stops the process group as SIGTSTP's default would, so that a shell sees its job stopped
    /// whatever the pipe it stands in, and takes the handler again once continued. Once isolated
    /// a command may signal only itself: it stops alone, and the menu that started it stops the
    /// rest of the job (os::child).
    pub(super) fn stop() {
        install(libc::SIGTSTP, libc::SIG_DFL);
        // SAFETY: kill takes a process group, 0 for this one, and a signal number; raise takes a
        // signal number. Either stops the process until SIGCONT.
        unsafe {
            if libc::kill(0, libc::SIGTSTP) != 0 {
                libc::raise(libc::SIGTSTP);
            }
        }
        install(libc::SIGTSTP, handler());
    }
}

#[cfg(windows)]
mod system {
    use super::{CLEANED, Ordering, Signal, Stream, receive};
    use windows_sys::Win32::System::Console::{
        CTRL_BREAK_EVENT, CTRL_C_EVENT, CTRL_CLOSE_EVENT, CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT,
        SetConsoleCtrlHandler,
    };
    use windows_sys::Win32::System::Threading::Sleep;
    use windows_sys::core::BOOL;

    /// Writes `bytes` to `stream`, from the panic hook: Windows's abort runs no handler. Whether it
    /// took them whole.
    pub(super) fn write_once(stream: Stream, bytes: &[u8]) -> bool {
        crate::os::console::system::write_all(stream, bytes).is_ok()
    }

    /// Gives the console its code pages and modes back, from the panic hook: with atomics only, so
    /// that a panic under any lock reaches it.
    pub(super) fn give_back_console() {
        crate::os::console::system::restore();
    }

    /// The system's time for a handler of a closed console, in milliseconds, less a margin.
    const CLOSE_WAIT_MS: u32 = 4_500;
    const STEP_MS: u32 = 50;

    unsafe extern "system" fn on_event(event: u32) -> BOOL {
        match event {
            CTRL_C_EVENT | CTRL_BREAK_EVENT => {
                receive(Signal::Interrupt);
                1
            }
            CTRL_CLOSE_EVENT | CTRL_LOGOFF_EVENT | CTRL_SHUTDOWN_EVENT => {
                receive(if event == CTRL_CLOSE_EVENT {
                    Signal::Hangup
                } else {
                    Signal::Terminate
                });
                let mut waited = 0;
                while !CLEANED.load(Ordering::SeqCst) && waited < CLOSE_WAIT_MS {
                    // SAFETY: Sleep takes a duration only.
                    unsafe { Sleep(STEP_MS) };
                    waited += STEP_MS;
                }
                1
            }
            _ => 0,
        }
    }

    /// The console handler; whether Windows took it.
    pub(super) fn handle_signals() -> bool {
        if super::refused_in_tests("console") {
            return false;
        }
        // SAFETY: the handler is a function of the program that lives for its whole run.
        let installed = unsafe { SetConsoleCtrlHandler(Some(on_event), 1) != 0 };
        // Ctrl+C reaches the handler again where the launcher left it off, as a process started in
        // a new group has it (AUD-017-SEC002).
        // SAFETY: no handler: the call only sets whether Ctrl+C is processed.
        let delivered =
            !super::refused_in_tests("delivery") && unsafe { SetConsoleCtrlHandler(None, 0) != 0 };
        installed && delivered
    }

    /// Nothing: the console's events reach every process attached to it.
    pub(super) const fn pass_signals_to(_command: Option<u32>) {}

    /// Windows has no stop signal.
    pub(super) fn stop() {}

    /// Windows has no stop signal.
    pub(super) fn suspend_by_default(_default: bool) {}
}

/// Installs the handlers; whether every one reads back as set. A worker has none: its parent's
/// handlers take the signals.
pub(crate) fn handle_signals() -> bool {
    remote() || system::handle_signals()
}

/// Aborts where the tests' builds are asked to at the step `point` ("enter", "leave") of the
/// private screen (`MNEMOCODE_TEST_ABORT_AT`): an abort between its mark and its write.
pub(crate) fn abort_in_tests(point: &str) {
    if cfg!(debug_assertions) {
        super::env::abort_if_asked(point);
    }
}

/// Whether the tests' builds are asked to take the private screen's switch at `point` ("enter",
/// "leave") as refused by the terminal (`MNEMOCODE_TEST_REFUSE_SWITCH`).
pub(crate) fn switch_refused_in_tests(point: &str) -> bool {
    cfg!(debug_assertions) && super::env::test_refused_switch(point)
}

/// Whether the tests' builds are asked to take the handler `name` ("SIGINT", "console") as
/// refused, as a launcher's policy could refuse it (`MNEMOCODE_TEST_REFUSE_HANDLER`).
fn refused_in_tests(name: &str) -> bool {
    cfg!(debug_assertions) && super::env::test_refused_handler(name)
}

/// Gives SIGTSTP its default, or, while raw mode is on, the handler.
pub(super) fn suspend_by_default(default: bool) {
    system::suspend_by_default(default);
}

/// Whether SIGTSTP asked the command to stop; the caller restores the terminal first, then calls
/// [`suspend_now`], and takes the terminal again once it returns.
pub(crate) fn suspend_requested() -> bool {
    in_parent!(parent::suspend_requested());
    SUSPEND.load(Ordering::SeqCst)
}

/// Stops the whole job of this process, as for a command of the menu that stopped alone.
#[cfg(unix)]
pub(super) fn stop_job() {
    system::stop();
}

/// Stops the process until it is continued (Unix), then clears the request.
pub(crate) fn suspend_now() {
    in_parent!(parent::suspend_now());
    SUSPEND.store(false, Ordering::SeqCst);
    system::stop();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_signal_has_its_shell_status() {
        assert_eq!(Signal::Interrupt.exit_status(), 130);
        assert_eq!(Signal::Quit.exit_status(), 130);
        assert_eq!(Signal::Terminate.exit_status(), 143);
        assert_eq!(Signal::Hangup.exit_status(), 129);
        assert!(Signal::Quit.is_cancel() && !Signal::Hangup.is_cancel());
        for signal in [
            Signal::Interrupt,
            Signal::Quit,
            Signal::Terminate,
            Signal::Hangup,
        ] {
            assert_eq!(Signal::of_index(signal.index()), Some(signal));
        }
    }

    /// A second signal ends the wait for a worker; one that ends the program stays when the menu
    /// forgets a cancel, also where the cancel came first.
    #[test]
    fn a_second_signal_asks_again_and_an_ending_one_outlives_a_cancel() {
        let asked = Asked::new();
        asked.receive(Signal::Interrupt);
        assert!(!asked.again.load(Ordering::SeqCst));
        asked.receive(Signal::Quit);
        assert!(asked.again.load(Ordering::SeqCst));
        assert_eq!(asked.pending(), Some(Signal::Interrupt));
        asked.forget_cancel();
        assert_eq!(asked.pending(), None);
        assert!(!asked.again.load(Ordering::SeqCst));

        asked.receive(Signal::Interrupt);
        asked.receive(Signal::Terminate);
        asked.forget_cancel();
        assert_eq!(asked.pending(), Some(Signal::Terminate));
        asked.receive(Signal::Hangup);
        assert_eq!(asked.pending(), Some(Signal::Terminate));
    }

    /// Signals a launcher left blocked are unblocked and read back so, on a thread of the test's
    /// own, whose mask no other test shares (AUD-017-SEC002).
    #[cfg(unix)]
    #[test]
    fn signals_left_blocked_are_delivered_again() {
        #![expect(
            clippy::disallowed_methods,
            reason = "a thread of the test's own, so that the mask it changes is no other test's"
        )]
        let seen = std::thread::spawn(|| {
            let signals = [libc::SIGHUP, libc::SIGINT];
            // SAFETY: as in deliver: zeroed sets filled by sigemptyset, read by the calls only.
            let blocked = || unsafe {
                let mut now: libc::sigset_t = std::mem::zeroed();
                libc::pthread_sigmask(libc::SIG_BLOCK, std::ptr::null(), &raw mut now);
                signals.map(|signal| libc::sigismember(&raw const now, signal) == 1)
            };
            // SAFETY: as above.
            unsafe {
                let mut set: libc::sigset_t = std::mem::zeroed();
                libc::sigemptyset(&raw mut set);
                for signal in signals {
                    libc::sigaddset(&raw mut set, signal);
                }
                libc::pthread_sigmask(libc::SIG_BLOCK, &raw const set, std::ptr::null_mut());
            }
            let left = blocked();
            let delivered = system::deliver(&signals);
            (left, delivered, blocked())
        })
        .join()
        .unwrap();
        assert_eq!(seen, ([true, true], true, [false, false]));
    }
}
