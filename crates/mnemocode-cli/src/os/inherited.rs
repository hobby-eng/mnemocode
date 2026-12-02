//! Descriptors inherited from the program that started MnemoCode, closed at start by
//! secret-protection-core's `close_inherited` (CORE-55, L5): a socket or a file open for writing
//! that a launcher leaks would carry anything written to it past the isolation, and the strict
//! check after it would refuse the secret. Only the standard streams stay. The table is read back
//! after the closing: a descriptor still open, or one whose state cannot be read, refuses the
//! secret.

#![allow(
    unsafe_code,
    reason = "close_inherited is unsafe: it closes descriptors that nothing may own yet (RUST-07: \
              the CLI's os module only)"
)]

use secret_protection_core::{InheritedError, Keep, close_inherited};

use super::protect::Protection;

/// Closes every descriptor from 3 on.
pub(super) fn close(protection: &mut Protection) {
    // SAFETY: `main` calls `Protection::start`, and with it this, before any thread starts or
    // anything opens a descriptor (what runs first sets a panic hook and reads the environment),
    // so nothing owns one from 3 on.
    match unsafe { close_inherited(Keep::Nothing) } {
        Ok(_none_kept) => protection.hold("inherited descriptors closed"),
        // Windows lists none: those a launcher made inheritable stay open in the parent, which the
        // worker inherits nothing from (SECURITY.md).
        Err(InheritedError::Unsupported) => {}
        Err(error) => protection.lack(format!("inherited descriptors: {error}")),
    }
}
