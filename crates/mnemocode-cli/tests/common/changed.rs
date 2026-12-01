//! A copy of the program with one byte changed, as the tests of its self-test make it, run only
//! once the system lets it run.

#![cfg(test)]
#![allow(dead_code, reason = "each test file takes what it needs")]
#![expect(
    clippy::disallowed_methods,
    reason = "the test writes a copy of the program and runs it to see that it can run"
)]

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

/// Writes `program` to `copy` with the first byte of `found` in it made `byte`. A child that the
/// thread of another test forked while the copy was open for writing keeps it open until its own
/// exec, and running the copy meanwhile fails as busy (ETXTBSY): the copy is run until it can be.
pub(crate) fn changed_copy(program: &Path, found: &[u8], byte: u8, copy: &Path) {
    let mut build = fs::read(program).expect("the program");
    let at = build
        .windows(found.len())
        .position(|bytes| bytes == found)
        .expect("the bytes in the program");
    build[at] = byte;
    let _absent = fs::remove_file(copy);
    fs::copy(program, copy).expect("a copy");
    fs::write(copy, build).expect("the change");
    for _ in 0..200 {
        let ran = Command::new(copy)
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        match ran {
            Err(error) if error.kind() == ErrorKind::ExecutableFileBusy => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(error) => panic!("the copy does not run: {error}"),
            Ok(_) => return,
        }
    }
    panic!("the copy stays busy");
}
