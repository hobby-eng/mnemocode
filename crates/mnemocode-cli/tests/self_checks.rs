//! What the checks before a command catch in a program that changed after it was built: the
//! program runs on public inputs with one known answer of a copy of it changed.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![expect(
    clippy::disallowed_types,
    reason = "the test changes a copy of the program and starts it"
)]

mod common;

use std::process::Command;

use common::{SHARES, folder};

/// The first half of the secret of the official shares of BCR-2020-011, which only the engine's
/// cases compare: a release build compares the answer in two halves of 16 bytes, kept apart.
const ENGINE_ANSWER: &[u8] = b"7daa851251002874";

/// It has no worker there, and its isolation holds in its own process. On Linux and macOS
/// tests/protections.rs runs it.
#[cfg(windows)]
#[test]
fn the_self_test_ends_well_with_its_isolation() {
    let output = common::run(&folder("self-test"), &["self-test"]);
    let written = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{written}\n{errors}");
}

#[test]
fn a_changed_answer_of_the_share_engine_stops_a_share_command_before_it_reads_a_share() {
    let folder = folder("changed-engine-answer");
    let program = std::path::Path::new(env!("CARGO_BIN_EXE_mnemocode"));
    let changed = folder.join("changed-mnemocode");
    common::changed::changed_copy(program, ENGINE_ANSWER, b'8', &changed);
    let (_, written) = common::colour::refused(
        Command::new(&changed)
            .args(["sskr-combine", "--share-file", SHARES])
            .current_dir(&folder),
        "MnemoCode core self-test failed.",
    );
    assert!(written.is_empty(), "the shares were read");
}
