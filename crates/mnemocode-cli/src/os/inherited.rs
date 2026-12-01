//! Descriptors inherited from the program that started MnemoCode, closed at start by
//! secret-protection-core's `close_inherited` (CORE-55, L5): a socket or a file open for writing
//! that a launcher leaks would carry anything written to it past the isolation, and the strict
//! check after it would refuse the secret. Only the standard streams stay. An AppImage's runtime
//! hands over what the image needs: the read end of a pipe that keeps its mount alive, the mount
//! folder, or the image file itself when it runs extracted. Closing them would unmount the image
//! under the running program, so in an AppImage what is open only for reading stays, as a pipe, a
//! folder or a file, and the strict check names it; the rest is closed. The table is read back
//! after the closing: a descriptor still open, or one whose state cannot be read, refuses the
//! secret.

#![allow(
    unsafe_code,
    reason = "close_inherited is unsafe: it closes descriptors that nothing may own yet (RUST-07: \
              the CLI's os module only)"
)]

use std::sync::{Mutex, PoisonError};

use secret_protection_core::{InheritedError, Keep, close_inherited};

use super::protect::Protection;

/// The descriptors an AppImage's runtime handed over, kept open for reading.
static KEPT: Mutex<Vec<i32>> = Mutex::new(Vec::new());

/// The descriptors kept from the launcher, which the strict check expects. Windows lists none:
/// those a launcher made inheritable stay open in the parent, which the worker inherits nothing
/// from (SECURITY.md).
pub(super) fn kept() -> Vec<i32> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Closes every descriptor from 3 on; in an AppImage, every one but those open only for reading.
pub(super) fn close(protection: &mut Protection) {
    #[cfg(unix)]
    let keep = if super::env::in_appimage() {
        Keep::ReadOnly
    } else {
        Keep::Nothing
    };
    #[cfg(not(unix))]
    let keep = Keep::Nothing;
    // SAFETY: `Protection::start`, the first thing `main` does, calls this before any thread
    // starts or anything opens a descriptor, so nothing owns one from 3 on.
    match unsafe { close_inherited(keep) } {
        Ok(kept) => {
            *KEPT.lock().unwrap_or_else(PoisonError::into_inner) = kept;
            protection.hold("inherited descriptors closed");
        }
        // Windows: see `kept`.
        Err(InheritedError::Unsupported) => {}
        Err(error) => protection.lack(format!("inherited descriptors: {error}")),
    }
}
