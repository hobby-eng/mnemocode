//! What MnemoCode itself does on macOS at start (protections.md): it gives up its controlling
//! terminal, through which code in the process could type commands into the terminal (TIOCSTI),
//! which the sandbox does not refuse. The first program of a session cannot give it up: there each
//! command runs in a copy of the program, which can (main.rs). A copy signed without the hardened
//! runtime asks for no secret. Core dumps, the debugger and the sandbox are secret-protection-core's,
//! at its isolation. It also tells a volume that ignores owners, for an output file's warning.

#![allow(
    unsafe_code,
    reason = "open, ioctl, close, fstatfs and csops are system calls that Rust offers only through \
              unsafe foreign functions (RUST-07: the CLI's os module only)"
)]

use std::sync::atomic::{AtomicBool, Ordering};

use super::protect::Protection;

/// Whether this process leads its session, which keeps its controlling terminal.
static LEADS_SESSION: AtomicBool = AtomicBool::new(false);

/// CS_OPS_STATUS of sys/codesign.h, and two of the flags it reports: the hardened runtime, and
/// get-task-allow, which lets a debugger in anyway.
const CS_OPS_STATUS: u32 = 0;
const CS_RUNTIME: u32 = 0x0001_0000;
const CS_GET_TASK_ALLOW: u32 = 0x0000_0004;

unsafe extern "C" {
    /// The code signing state of process `pid` (sys/codesign.h).
    fn csops(pid: libc::pid_t, ops: u32, data: *mut libc::c_void, size: usize) -> libc::c_int;
}

/// Whether the signature keeps the user's other programs out of the memory: the hardened runtime
/// without get-task-allow, which the isolation requires. Asked at start, so that a copy without it
/// refuses before its first question, not after it made its outputs.
fn hardened() -> bool {
    let mut flags = 0_u32;
    // SAFETY: csops writes at most the four bytes of status into `flags`, which lives for the
    // call; getpid takes nothing.
    let read = unsafe {
        csops(
            libc::getpid(),
            CS_OPS_STATUS,
            (&raw mut flags).cast(),
            size_of::<u32>(),
        )
    } == 0;
    read && flags & CS_RUNTIME != 0 && flags & CS_GET_TASK_ALLOW == 0
}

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
    if !hardened() {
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
