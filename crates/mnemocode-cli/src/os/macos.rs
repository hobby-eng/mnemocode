//! What MnemoCode itself does on macOS at start (protections.md): it gives up its controlling
//! terminal, through which code in the process could type commands into the terminal (TIOCSTI),
//! which the sandbox does not refuse. Core dumps, the debugger and the sandbox are
//! secret-protection-core's, at its isolation.

#![allow(
    unsafe_code,
    reason = "open, ioctl and close are system calls that Rust offers only through unsafe foreign \
              functions (RUST-07: the CLI's os module only)"
)]

use super::protect::Protection;

/// No controlling terminal (`M-NO-TERMINAL`), read back; where it stays, no secret is asked.
pub(super) fn start(protection: &mut Protection) {
    match leave_terminal() {
        Ok(()) => protection.hold("no controlling terminal"),
        Err(reason) => protection.refuse(format!(
            "MnemoCode stops before any secret: it could not give up its controlling terminal \
             ({reason}), through which code in it could type commands into the terminal. Start it \
             from a shell prompt."
        )),
    }
}

/// Gives up the controlling terminal and checks that /dev/tty no longer opens. The terminal stays
/// on the standard streams; a process that leads its session cannot give it up.
fn leave_terminal() -> Result<(), String> {
    let Some(terminal) = open_terminal()? else {
        return Ok(());
    };
    // SAFETY: TIOCNOTTY takes no argument and acts on the process, not on memory.
    let left = unsafe { libc::ioctl(terminal, libc::TIOCNOTTY) } == 0;
    let error = errno();
    // SAFETY: closes the descriptor opened above, used no more.
    unsafe { libc::close(terminal) };
    if !left {
        return Err(if error == libc::EINVAL {
            "it was started as the first program of its terminal".to_owned()
        } else {
            format!("error {error}")
        });
    }
    match open_terminal()? {
        None => Ok(()),
        Some(again) => {
            // SAFETY: closes the descriptor just opened, used no more.
            unsafe { libc::close(again) };
            Err("/dev/tty still opens".to_owned())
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
