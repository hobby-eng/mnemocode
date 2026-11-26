//! The parent's side of the relay (relay.rs): it starts the worker before it isolates itself,
//! answers each of its calls with the os module's own function, under the rules on writes, enters
//! its own isolation where the command asks for it, and, when the worker stops, gives the terminal
//! back and removes what was made for nothing.

use std::io;
use std::path::{Component, Path, PathBuf};

use secret_protection_core::{self as spc, Worker, WorkerError};

use super::super::console;
use super::super::files::{self, FileError};
use super::super::prepared::{self, Left};
use super::super::protect::{self, Needs, Protection, View};
use super::calls::{self, EXIT, FOLDER_WRITTEN, PUBLISH_FOLDER, Start};
use super::wire::{In, Out, malformed};

/// The largest call the parent takes from its worker: the largest file it saves, with room.
const MOST_CALL: usize = 128 * 1024 * 1024;

/// How a command run in a worker ended.
#[derive(Debug)]
pub(crate) enum WorkerEnd {
    /// The worker's exit status; it showed its own messages.
    Exited(u8),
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
    /// The terminal modes saved for the worker, by number; `None` once given back for good.
    modes: Vec<Option<console::system::Saved>>,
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
    };
    let ended = relay.serve(Out::default().put(start), false);
    relay.give_back_modes();
    let reason = match ended {
        Ok(Served::Exit(status)) => {
            let _ended = relay.worker.end();
            return WorkerEnd::Exited(status);
        }
        Ok(Served::Written(_)) => malformed().to_string(),
        Err(error) => error.to_string(),
    };
    drop(relay);
    console::system::restore();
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
                PUBLISH_FOLDER => self.publish_folder(&mut input)?,
                EXIT | FOLDER_WRITTEN => return Err(malformed()),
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
        if !self.may_fill(&target) {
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

    /// Holds `saved` for the worker; its number.
    pub(super) fn hold_mode(&mut self, saved: console::system::Saved) -> u32 {
        self.modes.push(Some(saved));
        u32::try_from(self.modes.len() - 1).unwrap_or(u32::MAX)
    }

    /// Gives back the modes saved under `number`; `forget` lets them go after.
    pub(super) fn leave_mode(&mut self, number: u32, forget: bool) {
        let Some(slot) = self.modes.get_mut(number as usize) else {
            return;
        };
        if let Some(saved) = slot {
            console::system::leave_raw(saved);
        }
        if forget {
            *slot = None;
        }
    }

    /// Gives back every mode still held, the first saved last, as a worker that stopped left them.
    fn give_back_modes(&mut self) {
        for saved in self.modes.drain(..).rev().flatten() {
            console::system::leave_raw(&saved);
        }
    }

    /// Whether the worker may make an empty file or a new folder at `path`: anywhere before the
    /// isolation, as the command does for its outputs; afterwards only beneath a folder made for
    /// them, as Landlock allows.
    pub(super) fn may_make(&self, path: &Path) -> bool {
        !self.protection.entered() || (plain(path) && prepared::beneath_prepared(path))
    }

    /// Whether the worker may write what it made into `path`: once the isolation was entered, a
    /// reserved file or a path beneath a folder made for the outputs.
    pub(super) fn may_fill(&self, path: &Path) -> bool {
        self.protection.entered()
            && (prepared::is_reserved(path) || (plain(path) && prepared::beneath_prepared(path)))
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

/// The descriptors open now, where the system lists them.
fn descriptors() -> Vec<i32> {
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
    let folder = super::super::child::own_program()
        .ok()
        .and_then(|program| program.parent().map(Path::to_path_buf))
        .map_or_else(
            || "the folder of mnemocode.exe".to_owned(),
            |folder| format!("\"{}\"", folder.display()),
        );
    format!(
        "Windows lets a sandboxed process run only a program in a folder it may read. Let it \
         read the folder of MnemoCode: icacls {folder} /grant *S-1-15-2-2:(OI)(CI)RX, or move \
         mnemocode.exe into Program Files."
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
