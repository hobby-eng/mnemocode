//! The worker's side of the relay (relay.rs). secret-protection-core's `serve` answers the parent's
//! requests; the first carries the command line, which runs on a thread of its own with every os
//! call made to the parent: each call goes out as the answer to the parent's last request, and the
//! parent's next request brings its answer.

#![expect(
    clippy::disallowed_methods,
    reason = "the command thread starts after secret-protection-core's serve isolated the worker \
              (ADR 0008), and a worker whose parent went away ends at once: it has no cleanup of \
              its own to run"
)]

use std::io;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Mutex, OnceLock, PoisonError};

use secret_protection_core::{self as spc, Secret};

use super::super::files::{FileError, Filling};
use super::calls::{EXIT, FOLDER_FILE, FOLDER_FOLDER, FOLDER_WRITTEN, PUBLISH_FOLDER, Start};
use super::wire::{In, Out, Wire};

/// The largest request the worker takes from the parent: the largest file it reads, with room.
const MOST_REQUEST: usize = 128 * 1024 * 1024;

/// The exit status of a worker whose parent went away: nothing can be shown or saved any more.
const PARENT_GONE: i32 = 70;

/// The handler's ends of the link: the command's calls come in, the parent's answers go out.
type Ends = (Receiver<Vec<u8>>, SyncSender<Vec<u8>>);

/// The command thread's end of the link: its calls go out, the answers come back.
struct Link {
    calls: SyncSender<Vec<u8>>,
    answers: Receiver<Vec<u8>>,
}

/// The link, once the parent's first request started the command.
static LINK: OnceLock<Mutex<Link>> = OnceLock::new();

/// The command line and the environment the parent sent.
static START: OnceLock<Start> = OnceLock::new();

/// Whether this process is a worker running a command.
pub(super) fn active() -> bool {
    LINK.get().is_some()
}

/// The command line and the environment the parent sent, in a worker.
pub(super) fn start() -> Option<&'static Start> {
    START.get()
}

/// Serves as the worker where the parent started this process as one: `run` runs the command
/// once the parent sent it; true then, whatever happened. False in any other process.
pub(super) fn serve(run: fn() -> u8) -> bool {
    let mut ends: Option<Ends> = None;
    spc::serve(MOST_REQUEST, move |request| {
        match &ends {
            None => ends = begin(request, run),
            Some((_, answers)) => {
                if answers.send(request.to_vec()).is_err() {
                    ends = None;
                }
            }
        }
        // The command thread ends with its exit status, sent as a call: a closed channel means it
        // ended otherwise.
        let call = ends
            .as_ref()
            .and_then(|(calls, _)| calls.recv().ok())
            .unwrap_or_else(|| Out::default().put(&EXIT).put(&1u8).0);
        reply(&call)
    })
}

/// Takes the parent's first request and starts the command thread; the ends the handler keeps.
fn begin(request: &[u8], run: fn() -> u8) -> Option<Ends> {
    let mut input = In::from_parent(request);
    let start: Start = input.get().ok()?;
    input.end().ok()?;
    START.set(start).ok()?;
    let (calls, calls_out) = mpsc::sync_channel(0);
    let (answers_in, answers) = mpsc::sync_channel(0);
    LINK.set(Mutex::new(Link {
        calls: calls.clone(),
        answers,
    }))
    .ok()?;
    std::thread::Builder::new()
        .name("command".to_owned())
        // As large as the main thread's on Linux: the command runs here instead.
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            let status = std::panic::catch_unwind(run).unwrap_or(101);
            let _sent = calls.send(Out::default().put(&EXIT).put(&status).0);
        })
        .ok()?;
    Some((calls_out, answers_in))
}

/// `bytes` as the reply secret-protection-core sends.
fn reply(bytes: &[u8]) -> Secret {
    let mut secret = Secret::with_capacity(bytes.len());
    // A buffer made for these bytes holds them.
    let _pushed = secret.push(bytes);
    secret
}

/// Sends `call` to the parent; its answer.
fn exchange(call: Vec<u8>) -> Vec<u8> {
    let Some(link) = LINK.get() else {
        parent_gone();
    };
    let link = link.lock().unwrap_or_else(PoisonError::into_inner);
    if link.calls.send(call).is_err() {
        parent_gone();
    }
    link.answers.recv().unwrap_or_else(|_| parent_gone())
}

/// Ends the worker: without its parent, nothing can be shown, read or saved, and the parent
/// cleans up what it made.
fn parent_gone() -> ! {
    std::process::exit(PARENT_GONE)
}

/// Asks the parent for the call `tag` with `arguments`; its answer. An answer that does not read
/// as one ends the worker, as a parent gone would.
pub(super) fn ask<A: Wire, R: Wire>(tag: u8, arguments: &A) -> R {
    let answer = exchange(Out::default().put(&tag).put(arguments).0);
    let mut input = In::from_parent(&answer);
    let read = input.get().and_then(|value| input.end().map(|()| value));
    read.unwrap_or_else(|_: io::Error| parent_gone())
}

/// [`super::super::files::publish_new_folder`] in a worker: the parent begins the folder `target`,
/// `write` fills it through the parent, and the parent publishes it.
pub(crate) fn publish_folder<T>(
    target: &Path,
    taken: &str,
    write: impl FnOnce(&Filling<'_>) -> Result<T, FileError>,
) -> Result<T, FileError> {
    let begun: Result<(), FileError> =
        ask(PUBLISH_FOLDER, &(target.to_path_buf(), taken.to_owned()));
    begun?;
    let written = write(&Filling::Parent(0));
    let (value, outcome) = match written {
        Ok(value) => (Some(value), Ok(())),
        Err(failure) => (None, Err(failure)),
    };
    let published: Result<(), FileError> = ask(FOLDER_WRITTEN, &outcome);
    published?;
    // A folder published was written: its value is there.
    value.ok_or_else(|| FileError::System(super::wire::malformed()))
}

/// The new file `name` with `bytes` in the folder that the parent fills under `number`.
pub(crate) fn file_in_folder(number: usize, name: &str, bytes: &[u8]) -> Result<(), FileError> {
    ask(FOLDER_FILE, &(number, name.to_owned(), bytes.to_vec()))
}

/// The new folder `name` in the folder that the parent fills under `number`; its own number.
pub(crate) fn folder_in_folder(number: usize, name: &str) -> Result<usize, FileError> {
    ask(FOLDER_FOLDER, &(number, name.to_owned()))
}
