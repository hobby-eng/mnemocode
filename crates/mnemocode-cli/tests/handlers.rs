//! A secret command stops before its secret where the system did not take its handlers of Ctrl+C
//! and of the signals that end it, which clear the screen and clean up: the tests' builds take each
//! handler as refused in turn (`MNEMOCODE_TEST_REFUSE_HANDLER`), as a launcher's policy could.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![expect(
    clippy::disallowed_types,
    reason = "the test runs the program with a variable of the tests' builds"
)]

mod common;

use std::process::{Command, Stdio};

/// The handlers the program installs at its start, by the names the tests' builds read.
const HANDLERS: &[&str] = if cfg!(windows) {
    &["console", "delivery"]
} else {
    &[
        "SIGABRT", "SIGINT", "SIGQUIT", "SIGTERM", "SIGHUP", "delivery",
    ]
};

#[test]
fn a_handler_the_system_does_not_take_stops_the_command_before_its_secret() {
    let folder = common::folder("handlers");
    let args = [
        "encode",
        "--mnemonic-file",
        common::PHRASE,
        "--mode",
        "direct",
        "--format",
        "unicode",
        "--output",
        "codes.txt",
    ];
    for handler in HANDLERS {
        let output = common::colour::plain(&mut Command::new(env!("CARGO_BIN_EXE_mnemocode")))
            .args(args)
            .env("MNEMOCODE_TEST_REFUSE_HANDLER", handler)
            .current_dir(&folder)
            .stdin(Stdio::null())
            .output()
            .expect("the program runs");
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{handler}: {errors}");
        assert!(
            errors.contains("did not take its handlers"),
            "{handler}: {errors}"
        );
        assert!(!folder.join("codes.txt").exists(), "{handler}");
    }
    // With every handler taken, the same command saves its codes.
    common::saved(&folder, &args);
    assert!(folder.join("codes.txt").exists());
}
