//! The lock budget that a test sets for the program it runs, through the shell's `ulimit` (Linux).

#![allow(dead_code, reason = "each test file takes what it needs")]

use std::process::Command;

/// Whether this system lets a process set its lock budget to `kib` KiB: a hard limit below it
/// does not.
pub(crate) fn lock_budget_can_be_set(kib: u32) -> bool {
    Command::new("sh")
        .args(["-c", &format!("ulimit -l {kib}")])
        .status()
        .is_ok_and(|status| status.success())
}

/// The shell's words that set the lock budget to `kib` KiB, then run the program `$0` with the
/// words after it.
pub(crate) fn with_lock_budget(kib: u32) -> String {
    format!("ulimit -l {kib} && exec \"$0\" \"$@\"")
}
