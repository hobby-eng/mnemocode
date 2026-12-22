//! The operating system as the command line meets it: the process protections
//! (docs/design/platform/protections.md, ARCHITECTURE.md §5), the standard descriptors and the
//! terminal's modes, the signals, the files, the environment and the system's random source. Every
//! unsafe call and every std item that clippy.toml keeps out of the other modules lives here.

mod child;
mod console;
mod env;
mod files;
mod inherited;
mod prepared;
mod protect;
mod random;
mod relay;
mod screen;
mod signals;
mod swap;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

/// Whether this process keeps a controlling terminal it cannot give up, as the first program of a
/// session on macOS: a command then runs in a copy of it (main.rs).
pub(crate) fn leads_session() -> bool {
    #[cfg(target_os = "macos")]
    return macos::leads_session();
    #[cfg(not(target_os = "macos"))]
    false
}

pub(crate) use child::{
    CommandEnd, end_reason, run_own_command, run_own_process, start_failure, stopped_unasked,
};
pub(crate) use console::{
    KeySession, Stream, input_within, is_terminal, output_on_screen, prepare, read_input, restore,
    terminal_size, without_echo, write_error, write_output,
};
pub(crate) use env::{Environment, arguments};
pub(crate) use files::{
    Entry, FileError, FileLook, Folder, MOST_ENTRIES, entry_at, file_start, file_starts_with,
    files_ending, folders_in, in_temporary_folder, look_at_file, make_folders, may_write,
    new_private_file as write_new_private_file, private_folder as make_private_folder,
    publish_new_file, publish_written_file, read_bounded, read_large_secret_file, read_public_file,
    read_secret_file, real_path, remove_left, resolve, stop_if_signalled,
};
pub(crate) use prepared::{
    Left as LeftPrepared, is_prepared_folder, is_reserved, not_private, prepare_folder,
    qr_folder_of, remove_unused, reserve_file, task_folder, task_folder_in,
};
pub(crate) use protect::{
    Needs, Protection, may_read_secret, public_test_data_only, ruled_folders,
};
pub(crate) use random::SystemRandom;
#[cfg(fuzzing)]
pub(crate) use relay::read_any_relayed;
pub(crate) use relay::{WorkerEnd, run_in_worker, serve_as_worker, wants_worker};
pub(crate) use screen::{clear_screen_of_command, enter_screen, leave_screen, screen_not_left};
pub(crate) use signals::{
    Signal, cancel, cleanup_done, exit_status, forget_cancel, pending_signal, suspend_now,
    suspend_requested,
};
pub(crate) use swap::unprotected_swap;
