//! Every call the worker makes to the parent (relay.rs), written once: the worker's side asks with
//! the arguments and reads the answer; the parent's side runs the os module's own function, under
//! its rules on writes. A call that breaks a rule gets the refusal the system would give there.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;

use mnemocode::secret::SecretBytes;

use super::super::console::{self, Stream};
use super::super::env::Environment;
use super::super::files::{self, Entry, FileError, FileLook};
use super::super::prepared::{self, Left};
use super::super::protect::{Needs, View};
use super::super::signals::{self, Signal};
use super::host::{MOST_CALL, Relay, file_kind, local, refused_kind};
use super::wire::{In, Out, malformed};

/// The most files of a folder that a worker's listing gives, past one more: as many as a folder's
/// files that are read (AUD-024-API002).
const MOST_LISTED: usize = mnemocode_embroidery::found::MOST_FILES;

/// The worker's last call: its exit status.
pub(super) const EXIT: u8 = 0;
/// The worker's call that begins a new folder (target, prefix, taken): answered with the folder to
/// fill, or the failure; the calls that fill it follow, then [`FOLDER_WRITTEN`].
pub(super) const PUBLISH_FOLDER: u8 = 45;
/// The worker's call that ends the writing of that folder, with how it went; answered with the
/// publication's result.
pub(super) const FOLDER_WRITTEN: u8 = 46;

/// What the parent sends first: the arguments and the environment the command runs with.
pub(super) type Start = (Vec<OsString>, Environment);

macro_rules! calls {
    ($relay:ident; $(
        $(#[$doc:meta])*
        $tag:literal $name:ident($($arg:ident: $kind:ty),*) -> $result:ty $run:block
    )*) => {
        /// The worker's side of each call.
        pub(crate) mod remote {
            #[allow(clippy::wildcard_imports, reason = "the types of the table above")]
            use super::*;
            $(
                $(#[$doc])*
                pub(crate) fn $name($($arg: $kind),*) -> $result {
                    super::super::worker::ask($tag, &($($arg,)*))
                }
            )*
        }

        /// Runs the call `tag`, its arguments in `input`, for the worker; the answer to send.
        pub(super) fn run(tag: u8, input: &mut In<'_>, $relay: &mut Relay) -> io::Result<Out> {
            match tag {
                $($tag => {
                    let ($($arg,)*): ($($kind,)*) = input.get()?;
                    input.end()?;
                    let result: $result = $run;
                    Ok(Out::default().put(&result))
                })*
                _ => Err(malformed()),
            }
        }

        /// Reads the arguments of the call `tag` from `input` as [`run`] does, and runs nothing.
        #[cfg(any(test, fuzzing))]
        fn decode(tag: u8, input: &mut In<'_>) -> io::Result<()> {
            match tag {
                $($tag => {
                    let _arguments: ($($kind,)*) = input.get()?;
                    input.end()
                })*
                _ => Err(malformed()),
            }
        }

        /// The tag of every call.
        #[cfg(any(test, fuzzing))]
        const TAGS: &[u8] = &[$($tag),*];
    };
}

/// How long the parent waits for the worker's input at a time before it looks at the signals.
const SIGNAL_LOOK_MS: u32 = 100;

/// Waits until `within` says input waits, in steps of [`SIGNAL_LOOK_MS`], and ends with
/// `Interrupted` once `signalled`, an ending signal or a stop: the worker looked at the signals
/// before it asked for this read, so that one which came between would otherwise wait for the
/// next key. Looked at again once input waits, which narrows the window before the read to the
/// calls between; Unix only (the read below).
#[cfg_attr(
    all(not(unix), not(test)),
    expect(dead_code, reason = "Windows reads as before")
)]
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

/// Whether an ending signal or a stop (SIGTSTP) is recorded, which the worker answers.
#[cfg(unix)]
fn signalled() -> bool {
    signals::pending_signal().is_some() || signals::suspend_requested()
}

/// The refusal of a write that the rules do not allow, as the system's own.
fn refused() -> io::Error {
    io::Error::from(io::ErrorKind::PermissionDenied)
}

calls! { relay;
    /// Writes `bytes` to `stream`.
    1 write_all(stream: Stream, bytes: Vec<u8>) -> io::Result<()> {
        relay.show(stream, &bytes)
    }
    /// Up to `capacity` bytes of standard input.
    2 read_input(capacity: usize) -> io::Result<Vec<u8>> {
        // The interruption is the read's answer: the worker sees the signal, the relay goes on.
        // On Windows the read itself passes over the events that are no key, which a look at
        // the queue would stop at: it reads as before. A read of nothing waits for nothing, and
        // input set not to wait is read at once, which then fails in the system's words.
        #[cfg(unix)]
        let waited = if capacity == 0 || !console::system::input_waits() {
            Ok(())
        } else {
            until_input_or_signal(console::system::input_within, signalled)
        };
        #[cfg(not(unix))]
        let waited = io::Result::Ok(());
        waited.and_then(|()| {
            let mut buffer = vec![0; capacity.min(64 * 1024)];
            if buffer.is_empty() {
                return Ok(buffer);
            }
            console::system::read_input(&mut buffer).map(|read| {
                buffer.truncate(read);
                buffer
            })
        })
    }
    /// Whether input comes within `milliseconds`.
    3 input_within(milliseconds: u32) -> io::Result<bool> {
        console::system::input_within(milliseconds)
    }
    /// Whether `stream` is a terminal.
    4 is_terminal(stream: Stream) -> bool {
        console::system::is_terminal(stream)
    }
    /// Whether both streams are the same terminal.
    5 same_terminal(first: Stream, second: Stream) -> bool {
        console::system::same_terminal(first, second)
    }
    /// The terminal's columns and rows.
    6 terminal_size() -> Option<(u16, u16)> {
        secret_protection_core::terminal_size()
    }
    /// Raw mode; the number of the modes saved, which the parent holds.
    7 enter_raw() -> Option<u32> {
        console::system::enter_raw().and_then(|saved| relay.hold_mode(saved))
    }
    /// Echo off; the number of the modes saved.
    8 enter_no_echo() -> Option<u32> {
        console::system::enter_no_echo().and_then(|saved| relay.hold_mode(saved))
    }
    /// The modes saved under `number` back; `forget` gives them up after.
    9 leave_raw(number: u32, forget: bool) -> () {
        relay.leave_mode(number, forget);
    }
    /// Raw mode again after a pause; the modes saved first stay the ones restored.
    14 resume_raw() -> () {
        let _now = console::system::enter_raw();
    }
    /// Drops what was typed ahead.
    10 drop_typed_ahead() -> () {
        console::system::drop_typed_ahead();
    }
    /// The console prepared for UTF-8 and escape sequences.
    11 prepare() -> bool {
        console::system::prepare()
    }
    /// The console as before [`prepare`]: given back by the parent itself after its last messages
    /// (main.rs), so that a worker cannot change the code page under the output filter (`TerminalFilter`).
    12 restore() -> () {}
    /// SIGTSTP's default, or the handler while raw mode is on.
    13 suspend_by_default(default: bool) -> () {
        signals::suspend_by_default(default);
    }
    /// The ending signal received.
    20 pending_signal() -> Option<Signal> {
        signals::pending_signal()
    }
    /// A Ctrl+C that the worker read among keys.
    21 cancel() -> () {
        signals::cancel();
    }
    /// A Ctrl+C meant for a command that ended, forgotten.
    22 forget_cancel() -> () {
        signals::forget_cancel();
    }
    /// The cleanup after a signal done.
    23 cleanup_done() -> () {
        signals::cleanup_done();
    }
    /// Whether SIGTSTP asked the command to stop.
    24 suspend_requested() -> bool {
        signals::suspend_requested()
    }
    /// Stops until continued.
    25 suspend_now() -> () {
        signals::suspend_now();
    }
    /// What is at `path`.
    30 entry_at(path: PathBuf) -> io::Result<Entry> {
        if local(&path) { files::entry_at(&path) } else { Err(refused()) }
    }
    /// `path` with its links resolved.
    31 real_path(path: PathBuf) -> io::Result<PathBuf> {
        if local(&path) { files::real_path(&path) } else { Err(refused()) }
    }
    /// What a look at the file `path` says.
    32 look_at_file(path: PathBuf) -> io::Result<FileLook> {
        if local(&path) { files::look_at_file(&path) } else { Err(refused()) }
    }
    /// The files of `folder` that end in one of `endings`.
    33 files_ending(folder: PathBuf, endings: Vec<String>, most: usize) -> io::Result<Vec<PathBuf>> {
        let endings: Vec<&str> = endings.iter().map(String::as_str).collect();
        if local(&folder) {
            files::files_ending(&folder, &endings, most.min(MOST_LISTED))
        } else {
            Err(refused())
        }
    }
    /// The folders in `folder`.
    34 folders_in(folder: PathBuf, most: usize) -> io::Result<Vec<PathBuf>> {
        if local(&folder) {
            files::folders_in(&folder, most.min(MOST_LISTED))
        } else {
            Err(refused())
        }
    }
    /// Whether a file may be made in `folder`.
    35 may_write(folder: PathBuf) -> bool {
        relay.may_make(&folder) && files::may_write(&folder)
    }
    /// `folder` with every folder above it made.
    36 make_folders(folder: PathBuf) -> io::Result<()> {
        if relay.may_make(&folder) { files::make_folders(&folder) } else { Err(refused()) }
    }
    /// A secret file read whole.
    37 read_secret_file(path: PathBuf, limit: usize, what: String, regular: bool)
        -> Result<SecretBytes, FileError> {
        let what = super::wire::label(&what);
        // No answer is larger than a call: a larger limit only lets the worker abort the parent.
        if local(&path) {
            files::read_secret_file(&path, limit.min(MOST_CALL), what, regular)
        } else {
            Err(FileError::Unreadable(what))
        }
    }
    /// A public file read whole.
    38 read_public_file(path: PathBuf, limit: usize, what: String) -> Result<Vec<u8>, FileError> {
        let what = super::wire::label(&what);
        if local(&path) {
            files::read_public_file(&path, limit.min(MOST_CALL), what)
        } else {
            Err(FileError::Unreadable(what))
        }
    }
    /// A large secret file read whole.
    39 read_large_secret_file(path: PathBuf, limit: usize, what: String)
        -> Result<SecretBytes, FileError> {
        let what = super::wire::label(&what);
        if local(&path) {
            files::read_large_secret_file(&path, limit.min(MOST_CALL), what)
        } else {
            Err(FileError::Unreadable(what))
        }
    }
    /// Whether the file `path` starts with `prefix`.
    40 file_starts_with(path: PathBuf, prefix: Vec<u8>) -> bool {
        local(&path) && files::file_starts_with(&path, &prefix)
    }
    /// The first bytes of the file `path`, at most 16.
    47 file_start(path: PathBuf, most: usize) -> Result<Vec<u8>, FileError> {
        if local(&path) {
            files::file_start(&path, most.min(16))
        } else {
            Err(FileError::Unreadable("The file"))
        }
    }
    /// The staging folders that stayed, removed where they can be.
    41 remove_left() -> Vec<PathBuf> {
        files::remove_left()
    }
    /// The new private folder `path`, counted with what is made for the results (AUD-020-SEC005).
    42 private_folder(path: PathBuf) -> io::Result<()> {
        if relay.may_make(&path) {
            prepared::make_above(&path, files::private_folder)
        } else {
            Err(refused())
        }
    }
    /// The new private file `path` holding `bytes`.
    43 new_private_file(path: PathBuf, bytes: Vec<u8>) -> io::Result<()> {
        if !file_kind(&path) {
            Err(refused_kind())
        } else if relay.may_fill(&path) {
            files::new_private_file(&path, &bytes)
        } else {
            Err(refused())
        }
    }
    /// `bytes` published as the new private file `path`.
    44 publish_new_file(path: PathBuf, bytes: Vec<u8>) -> Result<(), FileError> {
        if !file_kind(&path) {
            Err(FileError::System(refused_kind()))
        } else if relay.may_fill(&path) {
            files::publish_new_file(&path, &bytes)
        } else {
            Err(FileError::System(refused()))
        }
    }
    /// The new file `path` reserved.
    50 reserve_file(path: PathBuf) -> Result<(), FileError> {
        if !file_kind(&path) {
            Err(FileError::System(refused_kind()))
        } else if relay.may_make(&path) {
            prepared::reserve_file(&path)
        } else {
            Err(FileError::System(refused()))
        }
    }
    /// The new folder `path` of an output made.
    51 prepare_folder(path: PathBuf, beside: Option<PathBuf>) -> Result<(), FileError> {
        if relay.may_make(&path) {
            prepared::prepare_folder(&path, beside.as_deref())
        } else {
            Err(FileError::System(refused()))
        }
    }
    /// The new folder of a task's files in `chosen`.
    52 task_folder(chosen: PathBuf, name: String) -> Result<PathBuf, FileError> {
        if relay.may_make_task(&chosen, &name) {
            prepared::task_folder(&chosen, &name)
        } else {
            Err(FileError::System(refused()))
        }
    }
    /// The task folder made in `chosen`.
    53 task_folder_in(chosen: PathBuf) -> Option<PathBuf> {
        prepared::task_folder_in(&chosen)
    }
    /// Whether `path` is reserved and unwritten.
    54 is_reserved(path: PathBuf) -> bool {
        prepared::is_reserved(&path)
    }
    /// Whether `path` is a prepared folder not yet filled.
    55 is_prepared_folder(path: PathBuf) -> bool {
        prepared::is_prepared_folder(&path)
    }
    /// The folder of the QR images of the PDF `pdf`.
    56 qr_folder_of(pdf: PathBuf) -> Option<PathBuf> {
        prepared::qr_folder_of(&pdf)
    }
    /// The prepared folders and files others may reach.
    57 not_private() -> Vec<PathBuf> {
        prepared::not_private()
    }
    /// What was prepared and stayed unused, removed where it can be.
    58 remove_unused() -> Vec<Left> {
        prepared::remove_unused()
    }
    /// What protects the parent now.
    60 protection() -> View {
        relay.view()
    }
    /// The parent's isolation for `needs`.
    61 restrict(needs: Needs) -> View {
        relay.restrict(&needs)
    }
    /// The parent's isolation once the answers named `folders`.
    62 rule_writes(folders: Vec<PathBuf>) -> View {
        relay.rule_writes(&folders)
    }
    /// The folders that the parent's isolation leaves open to writing.
    63 ruled_folders() -> Option<Vec<PathBuf>> {
        super::super::protect::ruled_folders()
    }
    /// The swap areas that are not encrypted.
    70 unprotected_swap() -> Option<String> {
        super::super::swap::unprotected_swap()
    }
}

/// Reads `bytes` as each call a worker may send and as the parent's own three, then as answers a
/// worker reads: refused or read, never a panic (the fuzz target `relay`, and the test below).
#[cfg(any(test, fuzzing))]
pub(super) fn read_any_message(bytes: &[u8]) {
    for tag in TAGS {
        let _read = decode(*tag, &mut In::new(bytes));
    }
    let _exit: io::Result<u8> = In::new(bytes).get();
    let _folder: io::Result<(PathBuf, String, String)> = In::new(bytes).get();
    let _written: io::Result<Result<(), FileError>> = In::new(bytes).get();
    let _listing: io::Result<io::Result<Vec<PathBuf>>> = In::from_parent(bytes).get();
    let _saved: io::Result<Result<(), FileError>> = In::from_parent(bytes).get();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every call has a tag of its own, none of the three that the parent reads apart: a call at
    /// one of those would be read as the other and refused as malformed.
    #[test]
    fn every_call_has_a_tag_of_its_own() {
        let mut seen = std::collections::BTreeSet::from([EXIT, PUBLISH_FOLDER, FOLDER_WRITTEN]);
        for tag in TAGS {
            assert!(seen.insert(*tag), "the tag {tag} is taken twice");
        }
    }

    /// A signal recorded after the worker looked at the signals, while the parent waits for its
    /// input, ends the wait at the next step instead of waiting for a key; input ends it at once.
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

    /// A fixed run of pseudo-random numbers (xorshift), the same on every run.
    struct Numbers(u64);

    impl Numbers {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, end: u64) -> usize {
            usize::try_from(self.next() % end).unwrap_or(0)
        }
    }

    // RUST-18: the parent reads every call from a worker that may have been taken over.
    #[test]
    fn any_bytes_from_the_worker_are_refused_or_read() {
        let mut numbers = Numbers(0x9e37_79b9_7f4a_7c15);
        let sent = [
            Out::default().put(&(Stream::Output, vec![1u8, 2, 3])).0,
            Out::default()
                .put(&(
                    PathBuf::from("/a/b"),
                    64usize,
                    String::from("The file"),
                    true,
                ))
                .0,
            Out::default()
                .put(&(vec![PathBuf::from("/a"), PathBuf::from("/b")],))
                .0,
            Out::default()
                .put(&(PathBuf::from("/a"), Some(PathBuf::from("/b"))))
                .0,
            Out::default()
                .put(&Err::<(), FileError>(FileError::FailedSaveLeftCopy {
                    staging: PathBuf::from("/s"),
                    cause: Box::new(FileError::BlankPath),
                }))
                .0,
        ];
        for _ in 0..20_000 {
            let length = numbers.below(48);
            let random: Vec<u8> = (0..length).map(|_| numbers.next() as u8).collect();
            read_any_message(&random);
            let mut changed = sent[numbers.below(sent.len() as u64)].clone();
            match numbers.below(3) {
                0 => changed.truncate(numbers.below(changed.len() as u64 + 1)),
                1 => changed.push(numbers.next() as u8),
                _ => {
                    let place = numbers.below(changed.len() as u64);
                    changed[place] ^= 1 << numbers.below(8);
                }
            }
            read_any_message(&changed);
        }
        // Lengths and counts at their largest ask for nothing they do not hold.
        for tag in TAGS {
            let mut huge = vec![*tag];
            huge.extend_from_slice(&[0xff; 16]);
            let _read = decode(*tag, &mut In::new(&huge[1..]));
        }
    }
}
