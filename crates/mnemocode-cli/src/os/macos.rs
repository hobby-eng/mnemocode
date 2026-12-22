//! What MnemoCode itself does on macOS at start (protections.md): it gives up its controlling
//! terminal, through which code in the process could type commands into the terminal (TIOCSTI),
//! which the sandbox does not refuse. The first program of a session cannot give it up: there each
//! command runs in a copy of the program, which can (main.rs). A copy signed without the hardened
//! runtime asks for no secret. Both are asked of secret-protection-core here, before the first
//! question, and not at its isolation, which comes once outputs are made. It also tells a volume
//! that ignores owners, for an output file's warning.

#![allow(
    unsafe_code,
    reason = "fstatfs is a system call that Rust offers only through an unsafe foreign function \
              (RUST-07: the CLI's os module only)"
)]

use std::sync::atomic::{AtomicBool, Ordering};

use secret_protection_core::{TerminalKept, give_up_terminal, hardened_signature};

use super::protect::Protection;

/// Whether this process leads its session, which keeps its controlling terminal; one that leads a
/// session without a terminal has nothing to give up and runs its command itself.
static LEADS_SESSION: AtomicBool = AtomicBool::new(false);

/// No controlling terminal (`M-NO-TERMINAL`), read back; where it stays, no secret is asked here.
pub(super) fn start(protection: &mut Protection) {
    match give_up_terminal() {
        Ok(()) => protection.hold("no controlling terminal"),
        Err(TerminalKept::SessionLeader) => {
            LEADS_SESSION.store(true, Ordering::SeqCst);
            protection.refuse_as_leader(
                "MnemoCode asks for no secret in the first program of a session, which keeps its \
                 controlling terminal: it runs the command in a copy of itself."
                    .to_owned(),
            );
        }
        Err(kept) => protection.refuse(format!(
            "MnemoCode stops before any secret: it could not give up its controlling terminal \
             ({kept}), through which code in it could type commands into the terminal. Start it \
             from a shell prompt."
        )),
    }
    if hardened_signature() != Some(true) {
        protection.refuse(format!(
            "MnemoCode stops before any secret: {}",
            super::protect::memory_open(false)
        ));
    }
}

/// Whether this process leads its session, so that its command runs in a copy of it.
pub(super) fn leads_session() -> bool {
    LEADS_SESSION.load(Ordering::SeqCst)
}

/// Whether the volume of the open file `descriptor` is mounted to ignore owners and modes, as macOS
/// mounts external drives by default: there every account counts as the owner. Unknown counts as
/// ignored.
pub(super) fn owners_ignored(descriptor: std::os::fd::BorrowedFd<'_>) -> bool {
    use std::os::fd::AsRawFd;
    let mut volume = std::mem::MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: fstatfs takes a borrowed, open descriptor and fills the statfs when it succeeds.
    if unsafe { libc::fstatfs(descriptor.as_raw_fd(), volume.as_mut_ptr()) } != 0 {
        return true;
    }
    // SAFETY: filled by the call that just succeeded.
    let volume = unsafe { volume.assume_init() };
    volume.f_flags & libc::MNT_IGNORE_OWNERSHIP.cast_unsigned() != 0
}
