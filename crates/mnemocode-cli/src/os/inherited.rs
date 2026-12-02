//! Descriptors inherited from the program that started MnemoCode, closed at start (CORE-55, L5): a
//! socket or a file open for writing that a launcher leaks would carry anything written to it past
//! the isolation, and the strict check after it would refuse the secret. Only the standard streams
//! stay.

#![allow(
    unsafe_code,
    reason = "close, close_range and fcntl are system calls that Rust offers only through unsafe \
              foreign functions (RUST-07: the CLI's os module only)"
)]

use super::protect::Protection;

/// The first descriptor after the standard streams.
#[cfg(unix)]
const FIRST: u32 = 3;

/// Closes every descriptor from 3 on.
#[cfg(unix)]
pub(super) fn close(protection: &mut Protection) {
    if let Err(reason) = close_from_first() {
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
    close_each()
}

/// macOS has no close_range.
#[cfg(target_os = "macos")]
fn close_from_first() -> Result<(), String> {
    close_each()
}

/// Closes each descriptor from 3 up to the process's limit.
#[cfg(unix)]
fn close_each() -> Result<(), String> {
    // SAFETY: getdtablesize takes nothing and returns the descriptor table's size.
    let size = unsafe { libc::getdtablesize() };
    let last = u32::try_from(size).map_err(|_| "the descriptor table has no size".to_owned())?;
    for descriptor in FIRST..last {
        let Ok(descriptor) = i32::try_from(descriptor) else {
            break;
        };
        // SAFETY: fcntl F_GETFD takes an integer; -1 says the descriptor is not open.
        if unsafe { libc::fcntl(descriptor, libc::F_GETFD) } < 0 {
            continue;
        }
        // SAFETY: close takes an integer; one that is not open is refused with EBADF.
        unsafe { libc::close(descriptor) };
    }
    Ok(())
}
