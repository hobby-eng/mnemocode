//! Descriptors inherited from the program that started MnemoCode, all but the standard streams
//! closed at start by secret-protection-core's `close_inherited` (CORE-55, L5): one a launcher
//! leaks would carry what is written to it past the isolation. The table is read back after: a
//! descriptor still open, or one whose state cannot be read, refuses the secret.

#![allow(
    unsafe_code,
    reason = "close_inherited is unsafe: it closes descriptors that nothing may own yet (RUST-07: \
              the CLI's one unsafe call)"
)]

use secret_protection_core::{InheritedError, Keep, close_inherited};

use super::protect::Protection;

/// Closes every descriptor from 3 on.
pub(super) fn close(protection: &mut Protection) {
    // SAFETY: `main` calls `Protection::start`, and with it this, before any thread starts. What
    // runs first looks whether a parent started this process as its worker and, on Linux, whether
    // it is to start again without swap (`leave_swap`): each closes what it opened and waits for
    // the program it ran, so nothing owns a descriptor from 3 on.
    match unsafe { close_inherited(Keep::Nothing) } {
        Ok(_none_kept) => protection.hold("inherited descriptors closed"),
        // Where the system lists no descriptors, nothing is closed.
        Err(InheritedError::Unsupported) => {}
        Err(error) => protection.lack(format!("inherited descriptors: {error}")),
    }
}
