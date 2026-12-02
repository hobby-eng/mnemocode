//! What MnemoCode itself does on macOS at start (protections.md): it gives up its controlling
//! terminal, through which code in the process could type commands into the terminal (TIOCSTI),
//! which the sandbox does not refuse. The first program of a session cannot give it up: there each
//! command runs in a copy of the program, which can (main.rs). Core dumps, the
//! debugger and the sandbox are secret-protection-core's, at its isolation. It also tells a volume
//! that ignores owners, for the warning about an output file there.

#![allow(
    unsafe_code,
    reason = "open, ioctl, close and fstatfs are system calls that Rust offers only through unsafe \
              foreign functions (RUST-07: the CLI's os module only)"
)]

use std::sync::atomic::{AtomicBool, Ordering};

use super::protect::Protection;

/// Whether this process leads its session, which keeps its controlling terminal.
static LEADS_SESSION: AtomicBool = AtomicBool::new(false);

/// Why the controlling terminal stayed.
enum Kept {
    /// The process leads its session.
    Leader,
    /// Another failure, in words.
    Failed(String),
}

/// No controlling terminal (`M-NO-TERMINAL`), read back; where it stays, no secret is asked here.
pub(super) fn start(protection: &mut Protection) {
    match leave_terminal() {
        Ok(()) => protection.hold("no controlling terminal"),
        Err(Kept::Leader) => {
            LEADS_SESSION.store(true, Ordering::SeqCst);
            protection.refuse_as_leader(
                "MnemoCode asks for no secret in the first program of a session, which keeps its \
                 controlling terminal: it runs the command in a copy of itself."
                    .to_owned(),
            );
        }
        Err(Kept::Failed(reason)) => protection.refuse(format!(
            "MnemoCode stops before any secret: it could not give up its controlling terminal \
             ({reason}), through which code in it could type commands into the terminal. Start it \
             from a shell prompt."
        )),
    }
}

/// Whether this process leads its session, so that its command runs in a copy of it.
pub(super) fn leads_session() -> bool {
    LEADS_SESSION.load(Ordering::SeqCst)
}

/// Gives up the controlling terminal and checks that /dev/tty no longer opens. The terminal stays
/// on the standard streams; a process that leads its session cannot give it up.
fn leave_terminal() -> Result<(), Kept> {
    let Some(terminal) = open_terminal().map_err(Kept::Failed)? else {
        return Ok(());
    };
    // SAFETY: TIOCNOTTY takes no argument and acts on the process, not on memory.
    let left = unsafe { libc::ioctl(terminal, libc::TIOCNOTTY) } == 0;
    let error = errno();
    // SAFETY: closes the descriptor opened above, used no more.
    unsafe { libc::close(terminal) };
    if !left {
        return Err(if error == libc::EINVAL {
            Kept::Leader
        } else {
            Kept::Failed(format!("error {error}"))
        });
    }
    match open_terminal().map_err(Kept::Failed)? {
        None => Ok(()),
        Some(again) => {
            // SAFETY: closes the descriptor just opened, used no more.
            unsafe { libc::close(again) };
            Err(Kept::Failed("/dev/tty still opens".to_owned()))
        }
    }
}

/// The controlling terminal opened anew, or `None` where the process has none.
fn open_terminal() -> Result<Option<i32>, String> {
    // SAFETY: the path is a NUL-terminated literal; open takes flags only besides it.
    let descriptor = unsafe {
        libc::open(
            c"/dev/tty".as_ptr(),
            libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC,
        )
    };
    if descriptor >= 0 {
        return Ok(Some(descriptor));
    }
    match errno() {
        libc::ENXIO | libc::ENODEV => Ok(None),
        error => Err(format!("/dev/tty: error {error}")),
    }
}

/// errno of the call just made.
fn errno() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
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
