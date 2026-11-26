//! Descriptors inherited from the program that started MnemoCode, closed at start (CORE-55, L5): a
//! socket or a file open for writing that a launcher leaks would carry anything written to it past
//! the isolation, and the strict check after it would refuse the secret. Only the standard streams
//! stay. An AppImage's runtime hands over what the image needs: the read end of a pipe that keeps
//! its mount alive, the mount folder, or the image file itself when it runs extracted. Closing them
//! would unmount the image under the running program, so in an AppImage what is open only for
//! reading stays, as a pipe, a folder or a file, and the strict check names it; the rest is closed.

#![allow(
    unsafe_code,
    reason = "close, close_range, fstat and fcntl are system calls that Rust offers only through \
              unsafe foreign functions (RUST-07: the CLI's os module only)"
)]

#[cfg(unix)]
use std::sync::{Mutex, PoisonError};

use super::protect::Protection;

/// The first descriptor after the standard streams.
#[cfg(unix)]
const FIRST: u32 = 3;

/// The descriptors an AppImage's runtime handed over, kept open for reading.
#[cfg(unix)]
static KEPT: Mutex<Vec<i32>> = Mutex::new(Vec::new());

/// The descriptors kept from the launcher, which the strict check expects.
#[cfg(unix)]
pub(super) fn kept() -> Vec<i32> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Windows lists no handles here: those a launcher made inheritable stay open in the parent, which
/// the worker inherits nothing from (SECURITY.md).
#[cfg(not(unix))]
pub(super) const fn kept() -> Vec<i32> {
    Vec::new()
}

/// Closes every descriptor from 3 on; in an AppImage, every one but those open only for reading.
#[cfg(unix)]
pub(super) fn close(protection: &mut Protection) {
    let closed = if super::env::in_appimage() {
        close_writable()
    } else {
        close_from_first()
    };
    if let Err(reason) = closed {
        protection.lack(format!("inherited descriptors: {reason}"));
    }
}

/// Windows lists no handles here: those a launcher made inheritable stay open in the parent, which
/// the worker inherits nothing from (SECURITY.md).
#[cfg(not(unix))]
pub(super) const fn close(_protection: &mut Protection) {}

/// close_range, where the kernel has it (Linux 5.9).
#[cfg(target_os = "linux")]
fn close_from_first() -> Result<(), String> {
    // SAFETY: close_range takes integers only; no descriptor of this program is open yet beyond
    // the standard streams, so none that Rust holds is closed.
    if unsafe { libc::syscall(libc::SYS_close_range, FIRST, u32::MAX, 0) } == 0 {
        return Ok(());
    }
    close_each(|_| false)
}

/// macOS has no close_range.
#[cfg(target_os = "macos")]
fn close_from_first() -> Result<(), String> {
    close_each(|_| false)
}

/// Closes every descriptor from 3 on but a pipe, a folder or a file open only for reading, which
/// it records as kept: nothing can be written through those.
#[cfg(unix)]
fn close_writable() -> Result<(), String> {
    let mut kept = Vec::new();
    close_each(|descriptor| {
        let keep = read_only_pipe_folder_or_file(descriptor);
        if keep {
            kept.push(descriptor);
        }
        keep
    })?;
    *KEPT.lock().unwrap_or_else(PoisonError::into_inner) = kept;
    Ok(())
}

/// Whether `descriptor` is open only for reading, on a pipe, a folder or an ordinary file.
#[cfg(unix)]
fn read_only_pipe_folder_or_file(descriptor: i32) -> bool {
    // SAFETY: fcntl F_GETFL takes an integer and returns the descriptor's flags or -1.
    let flags = unsafe { libc::fcntl(descriptor, libc::F_GETFL) };
    if flags < 0 || flags & libc::O_ACCMODE != libc::O_RDONLY {
        return false;
    }
    let mut status = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: fstat writes the struct, which lives for the call, or fails.
    if unsafe { libc::fstat(descriptor, status.as_mut_ptr()) } != 0 {
        return false;
    }
    // SAFETY: fstat succeeded, so it wrote the whole struct.
    let kind = unsafe { status.assume_init() }.st_mode & libc::S_IFMT;
    matches!(kind, libc::S_IFIFO | libc::S_IFDIR | libc::S_IFREG)
}

/// Closes each descriptor from 3 up to the process's limit, but those that `keep` keeps.
#[cfg(unix)]
fn close_each(mut keep: impl FnMut(i32) -> bool) -> Result<(), String> {
    // SAFETY: getdtablesize takes nothing and returns the descriptor table's size.
    let size = unsafe { libc::getdtablesize() };
    let last = u32::try_from(size).map_err(|_| "the descriptor table has no size".to_owned())?;
    for descriptor in FIRST..last {
        let Ok(descriptor) = i32::try_from(descriptor) else {
            break;
        };
        // SAFETY: fcntl F_GETFD takes an integer; -1 says the descriptor is not open.
        if unsafe { libc::fcntl(descriptor, libc::F_GETFD) } < 0 || keep(descriptor) {
            continue;
        }
        // SAFETY: close takes an integer; one that is not open is refused with EBADF.
        unsafe { libc::close(descriptor) };
    }
    Ok(())
}
