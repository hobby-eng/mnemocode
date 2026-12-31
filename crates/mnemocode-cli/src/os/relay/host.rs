//! The parent's side of the relay (relay.rs): it starts the worker before it isolates itself,
//! answers each of its calls with the os module's own function, under the rules on writes, enters
//! its own isolation where the command asks for it, and, when the worker stops, gives the terminal
//! modes and screen back and removes what was made for nothing.

use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::AtomicBool;

use secret_protection_core::{
    self as spc, CallEnd, PathPlace, TerminalFilter, TerminalStream, Worker, WorkerError,
    path_place,
};
use zeroize::Zeroizing;

use super::super::console;
use super::super::files::{self, FileError, Filling};
use super::super::prepared::{self, Left};
use super::super::protect::{self, Needs, Protection, View};
use super::super::{screen, signals};
use super::calls::{self, EXIT, FOLDER_FILE, FOLDER_FOLDER, FOLDER_WRITTEN, PUBLISH_FOLDER, Start};
use super::wire::{In, Out, malformed};

/// The largest call the parent takes from its worker: the largest file it saves, with room.
pub(super) const MOST_CALL: usize = 128 * 1024 * 1024;

/// The kinds of file a worker may make: those MnemoCode writes, each by its extension, so that a
/// worker taken over cannot plant a script, a program or a file without an extension that a tool
/// runs (a git hook, `.gitconfig`, `.ssh\config`) where something would run it.
const FILE_KINDS: [&str; 6] = ["txt", "pdf", "png", "jpg", "jpeg", "age"];

/// How a command run in a worker ended.
#[derive(Debug)]
pub(crate) enum WorkerEnd {
    /// The worker's exit status; it showed its own messages. What stayed of what was made for the
    /// command is removed here too, whatever the worker did, and named.
    Exited {
        status: u8,
        left: Vec<PathBuf>,
        unused: Vec<Left>,
    },
    /// The person, or the system, asked again for the command's end while the worker had not
    /// ended it: the worker was ended, and what stayed of what was made for the command.
    Cancelled {
        left: Vec<PathBuf>,
        unused: Vec<Left>,
    },
    /// The worker could not be started as safely as it must: why, in the person's words.
    NotStarted(String),
    /// The worker stopped, or asked for something the relay never does: why, and what stayed of
    /// what was made for the command (staging folders, prepared files and folders).
    Stopped {
        reason: String,
        left: Vec<PathBuf>,
        unused: Vec<Left>,
    },
}

/// The worker and what the parent holds for it.
pub(super) struct Relay<'a> {
    worker: Worker,
    protection: &'a mut Protection,
    /// The keys of the terminal, while the worker reads them.
    pub(super) keys: Option<console::KeySession>,
    /// What the worker writes to the console, passed on as the program writes it.
    screen: Shown,
}

/// How a run of calls ended.
enum Served {
    /// The worker's exit status.
    Exit(u8),
    /// The end of a folder's writing, with how it went.
    Written(Result<(), FileError>),
}

/// Starts the worker and answers its calls until it ends.
pub(super) fn run(protection: &mut Protection, start: &Start) -> WorkerEnd {
    protection.before_worker();
    let worker = match Worker::start(protect::options(), &required()) {
        Ok(worker) => worker,
        Err(error) => return WorkerEnd::NotStarted(not_started(&error)),
    };
    protection.worker_started(worker.isolation(), worker.channels());
    let mut relay = Relay {
        worker,
        protection,
        keys: None,
        // One private screen where both streams reach the same terminal, else one each.
        screen: Shown::new(console::output_on_screen()),
    };
    let ended = relay.serve(Out::default().put(start), None);
    // The terminal as it was, where a worker that stopped left its keys hidden.
    relay.keys = None;
    relay.give_back_screen();
    // The console keeps showing sequences until main has written its last messages; main gives its
    // modes back after them.
    let reason = match ended {
        Ok(Served::Exit(status)) => {
            let _ended = relay.worker.end();
            return WorkerEnd::Exited {
                status,
                left: files::remove_left(),
                unused: prepared::remove_unused(),
            };
        }
        Ok(Served::Written(_)) => malformed().to_string(),
        Err(error) if error.kind() == io::ErrorKind::Interrupted && signals::asked_again() => {
            drop(relay);
            return WorkerEnd::Cancelled {
                left: files::remove_left(),
                unused: prepared::remove_unused(),
            };
        }
        Err(error) => error.to_string(),
    };
    drop(relay);
    WorkerEnd::Stopped {
        reason,
        left: files::remove_left(),
        unused: prepared::remove_unused(),
    }
}

impl Relay<'_> {
    /// Sends `answer` and answers the calls that follow, until the worker exits, or, where it fills
    /// `folders`, until it ends the writing of the first of them. A first Ctrl+C is the worker's to
    /// act on, which asks for it between two steps of its work; a second one ends the wait, and the
    /// worker with it, with `Interrupted` (AUD-011-API002).
    fn serve(
        &mut self,
        mut answer: Out,
        mut folders: Option<&mut Vec<Filling<'_>>>,
    ) -> io::Result<Served> {
        loop {
            // Ended by a second signal alone.
            let never = AtomicBool::new(false);
            let call = match self
                .worker
                .call_cancellable_by_repeat(&answer.0, MOST_CALL, &never, None)?
            {
                CallEnd::Answered(call) => call,
                CallEnd::Cancelled => return Err(io::ErrorKind::Interrupted.into()),
            };
            let mut input = In::new(call.as_bytes());
            let tag: u8 = input.get()?;
            answer = match (tag, folders.as_deref_mut()) {
                (EXIT, None) => {
                    let status = input.get()?;
                    input.end()?;
                    return Ok(Served::Exit(status));
                }
                (FOLDER_WRITTEN, Some(_)) => {
                    let written = input.get()?;
                    input.end()?;
                    return Ok(Served::Written(written));
                }
                (FOLDER_FILE, Some(folders)) => {
                    let (number, name, bytes): (usize, String, Vec<u8>) = input.get()?;
                    input.end()?;
                    Out::default().put(&file_in(folders, number, &name, &bytes))
                }
                (FOLDER_FOLDER, Some(folders)) => {
                    let (number, name): (usize, String) = input.get()?;
                    input.end()?;
                    Out::default().put(&folder_in(folders, number, &name))
                }
                // A folder is published whole: none begins inside another.
                (PUBLISH_FOLDER, None) => self.publish_folder(&mut input)?,
                (EXIT | FOLDER_WRITTEN | FOLDER_FILE | FOLDER_FOLDER | PUBLISH_FOLDER, _) => {
                    return Err(malformed());
                }
                (tag, _) => calls::run(tag, &mut input, self)?,
            };
            // A terminal that took part of a write and refused the rest is given back as it is,
            // by the common path, and the worker is stopped (`Shown`).
            if self.screen.failed {
                return Err(io::Error::other(
                    "the terminal took no more of what the worker wrote",
                ));
            }
        }
    }

    /// Publishes the new folder the worker names: it takes the calls that fill it, and answers
    /// their end with the publication's result; a folder that cannot be begun is answered with its
    /// failure at once.
    fn publish_folder(&mut self, input: &mut In<'_>) -> io::Result<Out> {
        let (target, taken): (PathBuf, String) = input.get()?;
        input.end()?;
        if !self.may_fill(&target) {
            let refused: Result<(), FileError> = Err(FileError::System(refused()));
            return Ok(Out::default().put(&refused));
        }
        let mut broken = None;
        let published = files::publish_new_folder(&target, &taken, |folder| {
            let begun: Result<(), FileError> = Ok(());
            let mut folders = vec![folder.again()];
            match self.serve(Out::default().put(&begun), Some(&mut folders)) {
                Ok(Served::Written(written)) => written,
                Ok(Served::Exit(_)) => Err(FileError::System(malformed())),
                Err(error) => {
                    let failure =
                        FileError::System(io::Error::new(error.kind(), error.to_string()));
                    broken = Some(error);
                    Err(failure)
                }
            }
        });
        if let Some(error) = broken {
            return Err(error);
        }
        Ok(Out::default().put(&published))
    }

    /// Hides the terminal's keys for the worker, as [`console::KeySession::open`]; refused while they
    /// are, which only a worker taken over asks for.
    pub(super) fn open_keys(&mut self) -> Option<io::Result<()>> {
        if self.keys.is_some() {
            return Some(Err(io::ErrorKind::ResourceBusy.into()));
        }
        let opened = console::KeySession::open_for_worker()?;
        Some(opened.map(|keys| self.keys = Some(keys)))
    }

    /// What was typed, up to `capacity` bytes: waits for one character, then takes those that are
    /// there already, as of a paste.
    pub(super) fn read_keys(&mut self, capacity: usize) -> io::Result<Vec<u8>> {
        /// The bytes of the longest character.
        const CHARACTER: usize = 4;
        let keys = self.keys.as_mut().ok_or_else(refused)?;
        let mut buffer = vec![0; capacity.min(64 * 1024)];
        let mut read = keys.read(&mut buffer)?;
        while read > 0 && buffer.len() - read >= CHARACTER && keys.within(0) {
            match keys.read(&mut buffer[read..]) {
                Ok(more @ 1..) => read += more,
                // The end or a failure comes again at the next read.
                _ => break,
            }
        }
        buffer.truncate(read);
        Ok(buffer)
    }

    /// Writes what the worker sends to `stream`, its sequences filtered by secret-protection-core's
    /// `TerminalFilter`; never to standard input. A terminal that refuses a write takes nothing
    /// more of the worker's, and [`Relay::serve`] stops it (`Shown`).
    pub(super) fn show(&mut self, stream: console::Stream, bytes: &[u8]) -> io::Result<()> {
        let Some(filtered) = terminal_stream(stream) else {
            return Err(refused());
        };
        let terminal = console::is_terminal(stream);
        self.screen.show(filtered, terminal, bytes, |text| {
            console::write_text(stream, text)
        })
    }

    /// Clears and leaves the private screen where a worker that stopped left it up, before main's
    /// messages, and one that a worker taken over wrote for itself; a worker that ended well left
    /// nothing.
    fn give_back_screen(&mut self) {
        // A refusal is said by main.
        let _left = screen::leave_screen();
        for (stream, bytes) in self.screen.filter.left_up() {
            let text = str::from_utf8(bytes).unwrap_or_default();
            if console::write_text(console_stream(stream), text).is_ok() {
                self.screen.filter.given_back(stream);
            }
        }
    }

    /// Whether the worker may make an empty file or a new folder at `path`: anywhere local before
    /// the isolation, as the command does for its outputs; afterwards only beneath a folder made
    /// for them, as Landlock allows.
    pub(super) fn may_make(&self, path: &Path) -> bool {
        may_make(self.protection.entered(), path)
    }

    /// Whether the worker may write what it made into `path`: once the isolation held, not only
    /// was entered (AUD-023-SEC001), a reserved file or a path beneath a folder made for the
    /// outputs; a file's kind is checked by each call that makes one.
    pub(super) fn may_fill(&self, path: &Path) -> bool {
        may_fill(self.protection.isolation_held(), path)
    }

    /// Whether the worker may have the new folder of a task made in `chosen`: before the isolation;
    /// afterwards the one made there is given back and no other is made.
    pub(super) fn may_make_task(&self, chosen: &Path, name: &str) -> bool {
        may_make_task(self.protection.entered(), chosen, name)
    }

    /// What protects this process now.
    pub(super) fn view(&self) -> View {
        self.protection.view()
    }

    /// This process's isolation for `needs`, as the worker's command asks for it.
    pub(super) fn restrict(&mut self, needs: &Needs) -> View {
        self.protection.restrict(needs);
        self.view()
    }

    /// This process's isolation once the answers named `folders`.
    pub(super) fn rule_writes(&mut self, folders: &[PathBuf]) -> View {
        self.protection.rule_writes(folders);
        self.view()
    }
}

/// The new file `name` with `bytes` in the folder `number` of those the worker fills, of a kind it
/// may make.
fn file_in(
    folders: &[Filling<'_>],
    number: usize,
    name: &str,
    bytes: &[u8],
) -> Result<(), FileError> {
    if !file_kind(Path::new(name)) {
        return Err(FileError::System(refused_kind()));
    }
    let folder = folders.get(number).ok_or_else(refused)?;
    folder.file(name, bytes)
}

/// The new folder `name` in the folder `number` of those the worker fills, counted with what is
/// made for the results (AUD-020-SEC005); its own number.
fn folder_in(
    folders: &mut Vec<Filling<'_>>,
    number: usize,
    name: &str,
) -> Result<usize, FileError> {
    let folder = folders.get(number).ok_or_else(refused)?;
    let made = prepared::make_above(&[Path::new(name)], || Ok(vec![folder.folder(name)?]))?;
    folders.extend(made);
    Ok(folders.len() - 1)
}

/// [`Relay::may_make`] where the isolation was `entered` or not.
fn may_make(entered: bool, path: &Path) -> bool {
    takes_outputs(path) && (!entered || (plain(path) && prepared::beneath_prepared(path)))
}

/// [`Relay::may_make_task`] where the isolation was `entered` or not.
fn may_make_task(entered: bool, chosen: &Path, name: &str) -> bool {
    plain_name(name)
        && takes_outputs(chosen)
        && takes_outputs(&chosen.join(name))
        && (!entered || prepared::task_folder_in(chosen).is_some())
}

/// [`Relay::may_fill`] where the isolation `held` or not.
fn may_fill(held: bool, path: &Path) -> bool {
    held && takes_outputs(path)
        && (prepared::is_reserved(path) || (plain(path) && prepared::beneath_prepared(path)))
}

/// Whether the parent opens `path` for its worker. On Windows only a path on a local drive, through
/// its links: a share, a device or a drive mapped to a share would let this process's network carry
/// what the worker names, as a host name or a share's request. Elsewhere any.
pub(super) fn local(path: &Path) -> bool {
    matches!(
        path_place(path),
        PathPlace::LocalDrive | PathPlace::StartupFolder | PathPlace::Unsupported
    )
}

/// Whether the parent makes a file or folder at `path` for its worker: where it opens one, and
/// never where Windows opens each item at the next logon (AUD-013).
fn takes_outputs(path: &Path) -> bool {
    matches!(
        path_place(path),
        PathPlace::LocalDrive | PathPlace::Unsupported
    )
}

/// Whether a file named `path` is of a kind the worker may make ([`FILE_KINDS`]).
pub(super) fn file_kind(path: &Path) -> bool {
    path.extension().is_some_and(|kind| {
        FILE_KINDS
            .iter()
            .any(|known| kind.eq_ignore_ascii_case(known))
    })
}

/// Whether `name` is one plain name: not empty, no separator, no `.` or `..`, nothing absolute.
fn plain_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    ) && !name.contains(['/', '\\', ':'])
}

/// Whether `path` is absolute and names no `.` or `..`, so that the rules can judge where it is.
fn plain(path: &Path) -> bool {
    path.is_absolute()
        && path
            .components()
            .all(|part| !matches!(part, Component::CurDir | Component::ParentDir))
}

/// The refusal of a write that the rules do not allow, as the system's own.
fn refused() -> io::Error {
    io::Error::from(io::ErrorKind::PermissionDenied)
}

/// The refusal of a file of another kind than MnemoCode writes.
pub(super) fn refused_kind() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "MnemoCode's sandboxed process saves only .txt, .pdf, .png, .jpg, .jpeg and .age files.",
    )
}

/// What the worker's isolation must confirm: what this process's own does, with no folder to
/// write in, and on Windows its AppContainer: no network, and low integrity, which
/// secret-protection-core must confirm for the worker as a whole, where this process may rely on its
/// own primary token (os/protect.rs `windows_refusal`).
fn required() -> Vec<spc::Protection> {
    let list = protect::required(false);
    #[cfg(windows)]
    let list = [
        list,
        vec![spc::Protection::NoNewSockets, spc::Protection::LowIntegrity],
    ]
    .concat();
    list
}

/// Why the worker could not be started, and what helps.
fn not_started(error: &WorkerError) -> String {
    let start = "MnemoCode stops before any secret: the process that does the work could not be \
                 started in its sandbox";
    match error {
        WorkerError::Start(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            format!("{start}. {}", denied_start())
        }
        // Memory others may read, as in this process's own isolation: a tracer, or a sandbox.
        WorkerError::Missing(missing)
            if missing.missing.contains(&spc::Protection::NoMemoryReading) =>
        {
            let reading = missing.isolation.outcome(spc::Protection::NoMemoryReading);
            format!(
                "MnemoCode stops before any secret: {}",
                protect::memory_open(reading == spc::Outcome::Refused)
            )
        }
        WorkerError::Missing(missing) => {
            let labels: Vec<String> = missing.missing.iter().map(ToString::to_string).collect();
            format!("{start}: the system did not confirm {}.", labels.join(", "))
        }
        WorkerError::Unclean => format!("{start}: it did not start clean."),
        other => format!("{start} ({other})."),
    }
}

/// What helps when the system refused to start the worker.
#[cfg(windows)]
fn denied_start() -> String {
    // The program file alone: a grant on its folder would reach what is saved there later.
    let program = spc::own_program().map_or_else(
        |_| "mnemocode.exe".to_owned(),
        |program| format!("\"{}\"", program.display()),
    );
    format!(
        "Windows lets a sandboxed process run only a program it may read. Let it read this one \
         file: icacls {program} /grant *S-1-15-2-2:RX, or move mnemocode.exe into Program Files."
    )
}

/// What helps when the system refused to start the worker.
#[cfg(not(windows))]
fn denied_start() -> String {
    "Other programs of your account could attach to it while it starts. Run MnemoCode outside \
     any sandbox or container, or let programs watch only their own child processes: sudo sysctl \
     kernel.yama.ptrace_scope=1."
        .to_owned()
}

/// What the worker writes, through the filter, and whether a terminal stopped taking it: a write
/// that ended part way may leave a sequence or a character cut, so nothing more of the worker's
/// reaches either stream, and the screen is given back as the filter says. A file or a pipe that
/// refuses, as `| head` closes it, only answers the worker with its error, as before.
struct Shown {
    filter: TerminalFilter,
    failed: bool,
}

impl Shown {
    /// One private screen for both streams where they reach the same terminal, else one each.
    fn new(one_screen: bool) -> Self {
        let filter = if one_screen {
            TerminalFilter::one_screen()
        } else {
            TerminalFilter::new()
        };
        Self {
            filter,
            failed: false,
        }
    }

    /// Hands what the filter passes of `bytes` of `stream` to `write` in one text, as its pieces may
    /// end inside a character; `terminal` where the stream is one, whose error ends the worker's
    /// output.
    fn show(
        &mut self,
        stream: TerminalStream,
        terminal: bool,
        bytes: &[u8],
        write: impl FnOnce(&str) -> io::Result<()>,
    ) -> io::Result<()> {
        if self.failed {
            return Err(refused());
        }
        // Beside `bytes`, the few that the filter held of a sequence or a character split before.
        let mut passed = Zeroizing::new(Vec::with_capacity(bytes.len() + 64));
        self.filter
            .filter(stream, bytes, |piece| passed.extend_from_slice(piece));
        let written = match str::from_utf8(&passed) {
            Ok("") => Ok(()),
            Ok(text) => write(text),
            Err(_) => Err(malformed()),
        };
        self.filter.delivered(stream, written.is_ok());
        if written.is_err() && terminal {
            self.failed = true;
        }
        written
    }
}

/// The filter's name for a standard stream that takes writes; none for standard input.
const fn terminal_stream(stream: console::Stream) -> Option<TerminalStream> {
    match stream {
        console::Stream::Output => Some(TerminalStream::Output),
        console::Stream::Error => Some(TerminalStream::Error),
        console::Stream::Input => None,
    }
}

/// The standard stream the filter names.
const fn console_stream(stream: TerminalStream) -> console::Stream {
    match stream {
        TerminalStream::Output => console::Stream::Output,
        TerminalStream::Error => console::Stream::Error,
    }
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::disallowed_methods,
        reason = "the test makes and removes a folder of its own for the rules to judge"
    )]

    use super::*;

    /// The worker asks for what this process does, each once, and on Windows for no network and
    /// low integrity too (AUD-017-SEC003).
    #[test]
    fn the_worker_asks_for_each_protection_once() {
        let list = required();
        let mut once = list.clone();
        once.sort_by_key(ToString::to_string);
        once.dedup();
        assert_eq!(once.len(), list.len(), "{list:?}");
        assert!(
            protect::required(false)
                .iter()
                .all(|own| list.contains(own))
        );
        assert_eq!(
            list.contains(&spc::Protection::NoNewSockets),
            cfg!(windows) || protect::required(false).contains(&spc::Protection::NoNewSockets)
        );
        // The worker must have low integrity confirmed whole on Windows, where this process may
        // read its own token (AUD-017-SEC003).
        assert_eq!(list.contains(&spc::Protection::LowIntegrity), cfg!(windows));
    }

    /// A terminal that refuses a write gets nothing more of the worker's on either stream, and the
    /// filter names the private screen to leave, as part of the write may have shown; a pipe that
    /// refuses answers with its error and still takes later writes.
    #[test]
    fn a_terminal_that_refused_a_write_takes_nothing_more() {
        let mut shown = Shown::new(true);
        // Longer than a piece of the filter's 256 bytes, which come in one text.
        let words = format!("\x1b[?1049h{}", "слово ".repeat(200));
        let mut given = String::new();
        let first = shown.show(TerminalStream::Error, true, words.as_bytes(), |text| {
            given.push_str(text);
            Err(io::Error::from(io::ErrorKind::WriteZero))
        });
        assert_eq!(given, words);
        assert!(first.is_err() && shown.failed);
        assert!(!shown.filter.left_up().is_empty());
        let mut later = 0;
        for stream in [TerminalStream::Output, TerminalStream::Error] {
            let again = shown.show(stream, true, b"more", |_| {
                later += 1;
                Ok(())
            });
            assert!(again.is_err());
        }
        assert_eq!(later, 0);

        let mut piped = Shown::new(false);
        let closed = piped.show(TerminalStream::Output, false, b"line\n", |_| {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        });
        assert!(closed.is_err() && !piped.failed);
        let mut taken = 0;
        let next = piped.show(TerminalStream::Output, false, b"line\n", |_| {
            taken += 1;
            Ok(())
        });
        assert!(next.is_ok() && taken == 1);
    }

    #[test]
    fn a_worker_makes_files_only_of_the_kinds_the_program_writes() {
        for made in [
            "codes.txt",
            "cards.PDF",
            "qr.png",
            "a.jpg",
            "b.jpeg",
            "list.age",
        ] {
            assert!(file_kind(Path::new(made)), "{made}");
        }
        for planted in [
            "update.cmd",
            "profile.ps1",
            "a.exe",
            "link.lnk",
            "x.cmd.",
            "x.cmd ",
            "x.txt:stream",
            "desktop.ini",
            "notes",
            ".gitconfig",
            "pre-commit",
        ] {
            assert!(!file_kind(Path::new(planted)), "{planted}");
        }
    }

    #[test]
    fn a_task_name_is_one_plain_name() {
        assert!(plain_name("design-files"));
        for name in ["", ".", "..", "a/b", r"a\b", "/abs", "C:x", "../up"] {
            assert!(!plain_name(name), "{name}");
        }
    }

    #[test]
    fn after_the_isolation_a_worker_writes_only_beneath_what_was_made() {
        let root =
            std::env::temp_dir().join(format!("mnemocode-relay-rules-{}", std::process::id()));
        let _gone = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let made = root.join("outputs");
        prepared::prepare_folder(&made, None).unwrap();
        let elsewhere = root.join("elsewhere.txt");
        // Before the isolation: made anywhere, filled nowhere.
        assert!(may_make(false, &elsewhere));
        assert!(!may_fill(false, &made.join("codes.txt")));
        // After it: made and filled beneath the folder alone, in plain absolute paths; the kind
        // of a file is checked by the call that makes it.
        assert!(may_make(true, &made.join("sub")));
        assert!(!may_make(true, &elsewhere));
        assert!(may_fill(true, &made.join("codes.txt")));
        assert!(may_fill(true, &made.join("qr.v2")));
        assert!(!may_fill(true, &made.join("..").join("elsewhere.txt")));
        assert!(!may_fill(true, Path::new("outputs/codes.txt")));
        assert!(!may_fill(true, &elsewhere));
        // The folder of a task: made anywhere before the isolation, by a plain name; after it only
        // given back where it was made.
        let task = "design-files";
        assert!(may_make_task(false, &root, task));
        assert!(!may_make_task(false, &root, "../design-files"));
        assert!(!may_make_task(true, &root, task));
        prepared::task_folder(&root, task).unwrap();
        assert!(may_make_task(true, &root, task));
        assert!(!may_make_task(true, &root, "../design-files"));
        assert!(!may_make_task(true, &made, task));
        // The record of what was made is the process's: other tests read it too, so it stays.
        let _gone = std::fs::remove_dir_all(&root);
    }

    /// The folder of an export and those a worker makes in it are filled by their number, with files
    /// of the kinds the program writes; another number and another kind are refused.
    #[test]
    fn a_worker_fills_only_the_folders_it_was_given() {
        let target =
            std::env::temp_dir().join(format!("mnemocode-relay-fills-{}", std::process::id()));
        let _gone = std::fs::remove_dir_all(&target);
        let denied = |result: Result<(), FileError>| {
            matches!(result, Err(FileError::System(error))
                if error.kind() == io::ErrorKind::PermissionDenied)
        };
        files::publish_new_folder(&target, "taken", |folder| {
            let mut folders = vec![folder.again()];
            file_in(&folders, 0, "codes.txt", b"public")?;
            assert!(denied(file_in(&folders, 0, "update.cmd", b"public")));
            assert!(denied(file_in(&folders, 1, "codes.txt", b"public")));
            assert_eq!(folder_in(&mut folders, 0, "share-1")?, 1);
            assert_eq!(folder_in(&mut folders, 1, "cards")?, 2);
            file_in(&folders, 2, "card.png", b"public")?;
            assert!(denied(folder_in(&mut folders, 3, "more").map(drop)));
            Ok(())
        })
        .unwrap();
        assert_eq!(std::fs::read(target.join("codes.txt")).unwrap(), b"public");
        assert!(
            target
                .join("share-1")
                .join("cards")
                .join("card.png")
                .is_file()
        );
        assert!(!target.join("update.cmd").exists() && !target.join("more").exists());
        std::fs::remove_dir_all(&target).unwrap();
    }

    /// A worker that the system refused to start is told apart from one that did not start clean,
    /// with what helps against the refusal alone.
    #[test]
    fn a_worker_that_did_not_start_says_what_helps() {
        let refused = not_started(&WorkerError::Start(refused()));
        assert!(refused.starts_with("MnemoCode stops before any secret:"));
        assert!(refused.ends_with(&denied_start()));
        assert!(denied_start().contains(if cfg!(windows) {
            "icacls"
        } else {
            "ptrace_scope"
        }));
        let missing = not_started(&WorkerError::Start(io::ErrorKind::NotFound.into()));
        assert!(!missing.contains(&denied_start()));
        assert!(not_started(&WorkerError::Unclean).ends_with("it did not start clean."));
    }

    #[cfg(windows)]
    #[test]
    fn a_worker_names_only_paths_on_local_drives() {
        // The system drive of Windows' runners.
        assert!(local(Path::new(r"C:\Windows\a.txt")));
        assert!(local(Path::new("relative.txt")));
        for remote in [
            r"\\attacker.example\share\x",
            r"\\?\UNC\attacker.example\share\x",
            r"\\.\C:\x",
            r"\\?\GLOBALROOT\Device\x",
            r"C:\NUL",
            r"C:\x\com1.txt",
            r"C:\x\CONOUT$",
            "C:\\x\\lpt\u{b9}",
            r"C:\x\aux .txt",
            r"\??\UNC\attacker.example\share\x.txt",
            r"\??\C:\x.txt",
            "/??/UNC/attacker.example/share/x.txt",
            r"C:\x\x.cmd:stream.txt",
            r"C:\x\LPT1:x.txt",
        ] {
            assert!(!local(Path::new(remote)), "{remote}");
            assert!(!may_make(false, Path::new(remote)), "{remote}");
        }
    }

    // NAT-08: before the isolation a worker may have files and folders made anywhere local, but
    // not in a Startup folder, whose items the next logon opens. The test makes nothing there.
    #[cfg(windows)]
    #[test]
    fn nothing_is_made_for_a_worker_where_a_logon_opens_it() {
        let appdata = std::env::var_os("APPDATA").unwrap();
        let startup = Path::new(&appdata).join(r"Microsoft\Windows\Start Menu\Programs\Startup");
        let elsewhere = std::env::temp_dir();
        assert!(may_make(false, &elsewhere.join("a.pdf")));
        assert!(may_make_task(false, &elsewhere, "design-files"));
        assert!(!may_make(false, &startup.join("a.pdf")));
        assert!(!may_make(false, &startup.join("folder").join("a.pdf")));
        assert!(!may_make_task(false, &startup, "design-files"));
        assert!(!may_make_task(false, &startup.join(".."), "Startup"));
    }

    // NAT-08 after the isolation: nothing is filled in a Startup folder, even beneath a folder made
    // for the outputs. It makes folders in APPDATA's Startup folder, so it runs on request alone,
    // APPDATA set to a folder inside the temporary one (AUD-014 P-5).
    #[cfg(windows)]
    #[test]
    #[ignore = "makes folders in APPDATA's Startup folder: run alone, APPDATA set inside %TEMP%"]
    fn nothing_is_filled_for_a_worker_where_a_logon_opens_it() {
        let appdata = std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap());
        assert!(
            appdata.starts_with(std::env::temp_dir()),
            "APPDATA is not redirected"
        );
        let startup = appdata.join(r"Microsoft\Windows\Start Menu\Programs\Startup");
        let elsewhere = appdata.join("elsewhere");
        std::fs::create_dir_all(&startup).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        prepared::prepare_folder(&startup.join("out"), None).unwrap();
        prepared::prepare_folder(&elsewhere.join("out"), None).unwrap();
        assert!(may_fill(true, &elsewhere.join("out").join("a.pdf")));
        assert!(!may_fill(true, &startup.join("out").join("a.pdf")));
    }
}
