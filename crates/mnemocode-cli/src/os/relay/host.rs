//! The parent's side of the relay (relay.rs): it starts the worker before it isolates itself,
//! answers each of its calls with the os module's own function, under the rules on writes, enters
//! its own isolation where the command asks for it, and, when the worker stops, gives the terminal
//! modes and screen back and removes what was made for nothing.

use std::io;
use std::path::{Component, Path, PathBuf};

use secret_protection_core::{self as spc, Worker, WorkerError};

use super::super::console;
use super::super::files::{self, FileError};
use super::super::prepared::{self, Left};
use super::super::protect::{self, Needs, Protection, View};
use super::calls::{self, EXIT, FOLDER_WRITTEN, PUBLISH_FOLDER, Start};
use super::screen::Screen;
use super::wire::{In, Out, malformed};

/// The largest call the parent takes from its worker: the largest file it saves, with room.
pub(super) const MOST_CALL: usize = 128 * 1024 * 1024;

/// The most terminal modes the parent holds for its worker at once; the program nests two.
const MOST_MODES: usize = 64;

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
    /// The terminal modes saved for the worker, by number, each with when it was saved; `None` once
    /// given back for good.
    modes: Vec<Option<(u64, console::system::Saved)>>,
    /// How many modes were saved so far, the order of the next.
    saved: u64,
    /// What the worker writes to the console, passed on as the program writes it.
    screen: Screen,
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
    let before = descriptors();
    let worker = match Worker::start(protect::options(), &required()) {
        Ok(worker) => worker,
        Err(error) => return WorkerEnd::NotStarted(not_started(&error)),
    };
    let added = descriptors()
        .into_iter()
        .filter(|descriptor| !before.contains(descriptor))
        .collect();
    protection.worker_started(worker.isolation(), added);
    let mut relay = Relay {
        worker,
        protection,
        modes: Vec::new(),
        saved: 0,
        screen: Screen::default(),
    };
    let ended = relay.serve(Out::default().put(start), false);
    relay.give_back_modes();
    relay.give_back_screen();
    // The console keeps UTF-8 until main has written its last messages, which may name folders;
    // main gives the code pages back after them.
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
    /// Sends `answer` and answers the calls that follow, until the worker exits, or, `in_folder`,
    /// until it ends the writing of a folder.
    fn serve(&mut self, mut answer: Out, in_folder: bool) -> io::Result<Served> {
        loop {
            let call = self.worker.call(&answer.0, MOST_CALL)?;
            let mut input = In::new(call.as_bytes());
            let tag: u8 = input.get()?;
            answer = match tag {
                EXIT if !in_folder => {
                    let status = input.get()?;
                    input.end()?;
                    return Ok(Served::Exit(status));
                }
                FOLDER_WRITTEN if in_folder => {
                    let written = input.get()?;
                    input.end()?;
                    return Ok(Served::Written(written));
                }
                // A folder is published whole: none begins inside another.
                PUBLISH_FOLDER if !in_folder => self.publish_folder(&mut input)?,
                EXIT | FOLDER_WRITTEN | PUBLISH_FOLDER => return Err(malformed()),
                tag => calls::run(tag, &mut input, self)?,
            };
        }
    }

    /// Publishes the new folder the worker names: it answers with the folder to fill, takes the
    /// calls that fill it, and answers their end with the publication's result; a folder that
    /// cannot be begun is answered with its failure at once.
    fn publish_folder(&mut self, input: &mut In<'_>) -> io::Result<Out> {
        let (target, prefix, taken): (PathBuf, String, String) = input.get()?;
        input.end()?;
        // The staging folder is made beside the target, named from the prefix: one plain name.
        if !self.may_fill(&target) || !plain_name(&prefix) {
            let refused: Result<PathBuf, FileError> = Err(FileError::System(refused()));
            return Ok(Out::default().put(&refused));
        }
        let mut begun = false;
        let mut broken = None;
        let published = files::publish_new_folder(&target, &prefix, &taken, |staging| {
            begun = true;
            let to_fill: Result<PathBuf, FileError> = Ok(staging.to_path_buf());
            match self.serve(Out::default().put(&to_fill), true) {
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
        if begun {
            return Ok(Out::default().put(&published));
        }
        let not_begun: Result<PathBuf, FileError> = published.map(|()| PathBuf::new());
        Ok(Out::default().put(&not_begun))
    }

    /// Holds `saved` for the worker in a slot given back before, or a new one; its number, or none
    /// past the most held at once, the modes given back. The program holds two at most, so only a
    /// worker taken over meets the limit.
    pub(super) fn hold_mode(&mut self, saved: console::system::Saved) -> Option<u32> {
        let slot = match self.modes.iter().position(Option::is_none) {
            Some(free) => free,
            None if self.modes.len() < MOST_MODES => {
                self.modes.push(None);
                self.modes.len() - 1
            }
            None => {
                console::system::leave_raw(&saved);
                return None;
            }
        };
        let number = u32::try_from(slot).ok()?;
        self.saved += 1;
        self.modes[slot] = Some((self.saved, saved));
        Some(number)
    }

    /// Writes what the worker sends to `stream`, its sequences filtered (screen.rs); never to
    /// standard input.
    pub(super) fn show(&mut self, stream: console::Stream, bytes: &[u8]) -> io::Result<()> {
        if stream == console::Stream::Input {
            return Err(refused());
        }
        let shown = self.screen.filter(stream, bytes);
        let written = console::system::write_all(stream, &shown);
        self.screen.delivered(stream, &shown, written.is_ok());
        self.mark_screens();
        written
    }

    /// Marks each stream whose terminal the worker left on its private screen, so that this process
    /// leaves it even where it aborts itself (os::signals).
    fn mark_screens(&self) {
        let up = self.screen.left_up();
        for stream in [console::Stream::Output, console::Stream::Error] {
            crate::os::mark_private_screen(stream, up.iter().any(|(shown, _)| *shown == stream));
        }
    }

    /// Gives back the modes saved under `number`; `forget` lets them go after.
    pub(super) fn leave_mode(&mut self, number: u32, forget: bool) {
        let Some(slot) = self.modes.get_mut(number as usize) else {
            return;
        };
        if let Some((_, saved)) = slot {
            console::system::leave_raw(saved);
        }
        if forget {
            *slot = None;
        }
    }

    /// Gives back every mode still held, the first saved last, as a worker that stopped left them.
    fn give_back_modes(&mut self) {
        let mut held: Vec<(u64, console::system::Saved)> = self.modes.drain(..).flatten().collect();
        held.sort_by_key(|(order, _)| std::cmp::Reverse(*order));
        for (_, saved) in held {
            console::system::leave_raw(&saved);
        }
    }

    /// Clears and leaves the private screen where a worker that stopped left it up, before main's
    /// messages; a worker that ended well left nothing.
    fn give_back_screen(&mut self) {
        for (stream, bytes) in self.screen.left_up() {
            if console::system::write_all(stream, bytes).is_ok() {
                self.screen.given_back(stream);
            }
        }
        self.mark_screens();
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

/// [`Relay::may_make`] where the isolation was `entered` or not.
fn may_make(entered: bool, path: &Path) -> bool {
    local(path)
        && !opened_at_logon(path)
        && (!entered || (plain(path) && prepared::beneath_prepared(path)))
}

/// [`Relay::may_make_task`] where the isolation was `entered` or not.
fn may_make_task(entered: bool, chosen: &Path, name: &str) -> bool {
    plain_name(name)
        && local(&chosen.join(name))
        && !opened_at_logon(chosen)
        && !opened_at_logon(&chosen.join(name))
        && (!entered || prepared::task_folder_in(chosen).is_some())
}

/// Whether `path` lies where Windows opens each item at the next logon (AUD-013); nowhere elsewhere.
fn opened_at_logon(path: &Path) -> bool {
    #[cfg(windows)]
    return super::super::windows::in_startup_folder(path);
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

/// [`Relay::may_fill`] where the isolation `held` or not.
fn may_fill(held: bool, path: &Path) -> bool {
    held && local(path)
        && !opened_at_logon(path)
        && (prepared::is_reserved(path) || (plain(path) && prepared::beneath_prepared(path)))
}

/// Whether the parent opens `path` for its worker. On Windows only a path on a local drive: a share,
/// a device or a drive mapped to a share would let this process's network carry what the worker
/// names, as a host name or a share's request. Elsewhere any.
pub(super) fn local(path: &Path) -> bool {
    #[cfg(windows)]
    return super::super::windows::on_local_drive(path);
    #[cfg(not(windows))]
    {
        let _ = path;
        true
    }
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
/// write in, and on Windows its AppContainer: no network, low integrity.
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

/// The descriptors open now, where the system lists them and the strict check reads them: none on
/// Windows, whose census that check does not take (os/protect.rs).
fn descriptors() -> Vec<i32> {
    if cfg!(windows) {
        return Vec::new();
    }
    spc::open_channels()
        .map(|open| {
            open.channels
                .iter()
                .map(|channel| channel.descriptor)
                .collect()
        })
        .unwrap_or_default()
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
    let program = super::super::child::own_program().map_or_else(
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

#[cfg(test)]
mod tests {
    #![expect(
        clippy::disallowed_methods,
        reason = "the test makes and removes a folder of its own for the rules to judge"
    )]

    use super::*;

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
    fn a_staging_prefix_and_a_task_name_are_one_plain_name() {
        for name in [".mnemocode-images-", "design-files"] {
            assert!(plain_name(name), "{name}");
        }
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
        // The record of what was made is the process's: other tests read it too, so it stays.
        let _gone = std::fs::remove_dir_all(&root);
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
