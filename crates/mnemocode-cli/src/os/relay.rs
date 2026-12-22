//! A secret command run in a worker (protections.md): on Windows, where a process cannot keep
//! itself off the network and off the files, the command runs in a second process that
//! secret-protection-core starts in an AppContainer without capabilities. That worker has no
//! console and may open no file of the person's: every call of the os module it makes goes to
//! this process, the parent, which runs it with its own console, files and signals, and lets the
//! worker write only into what was made for the outputs before the secret, as Landlock does on
//! Linux. Unix runs the command in its own process; the tests run it in a worker there too.

mod calls;
mod host;
mod wire;
mod worker;

pub(crate) use calls::remote as parent;
pub(crate) use host::WorkerEnd;
pub(crate) use worker::{file_in_folder, folder_in_folder, publish_folder};

use super::env::{self, Environment};
use super::protect::Protection;

/// In a worker, returns what the parent answers for `$call`: the first line of each public
/// function of the os module whose work the parent does.
macro_rules! in_parent {
    ($call:expr) => {
        if $crate::os::relay::remote() {
            return $call;
        }
    };
}
pub(super) use in_parent;

/// Reads `data` as every message a worker may send its parent and as the parent's answers, for the
/// fuzz target `relay`; the filter of what a worker writes to the console is secret-protection-core's,
/// which has a fuzz target of its own.
#[cfg(fuzzing)]
pub(crate) fn read_any_relayed(data: &[u8]) {
    calls::read_any_message(data);
}

/// Whether this process is a worker: every os call then goes to the parent.
pub(crate) fn remote() -> bool {
    worker::active()
}

/// Serves as the worker where the parent started this process as one: `run` runs the command line
/// the parent sent, and true comes back once the parent let it go. False in any other process.
pub(crate) fn serve_as_worker(run: fn() -> u8) -> bool {
    worker::serve(run)
}

/// Whether a command that reads a secret runs in a worker: always on Windows; on Unix only in the
/// tests' builds, where `MNEMOCODE_TEST_WORKER` asks for it.
pub(crate) fn wants_worker() -> bool {
    cfg!(windows) || (cfg!(debug_assertions) && env::test_worker())
}

/// Runs this process's command line in a worker; how it ended.
pub(crate) fn run_in_worker(protection: &mut Protection) -> WorkerEnd {
    host::run(protection, &(env::arguments(), Environment::read()))
}

/// The command line and the environment the parent sent, in a worker.
pub(super) fn sent() -> Option<&'static calls::Start> {
    worker::start()
}
