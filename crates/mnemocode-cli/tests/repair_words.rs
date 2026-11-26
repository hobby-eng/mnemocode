//! Repair words through the real protected command line: Encode writes them after the codes, Decode
//! puts a wrong and an unreadable code right with them, reads an MNC2 record, and refuses what the
//! options contradict (docs/design/architect/adr/0013-repair-words.md).

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![expect(
    clippy::disallowed_methods,
    reason = "integration tests write public fixtures and run the protected CLI"
)]
mod common;
use common::{assert_refused, folder, read, run, saved};
use std::fs;

/// The public test phrase's codes in direct Unicode, as Encode writes them with three repair words.
fn encoded(dir: &std::path::Path) -> String {
    saved(
        dir,
        &[
            "encode",
            "--mode",
            "direct",
            "--mnemonic-file",
            common::PHRASE,
            "--format",
            "unicode",
            "--repair",
            "3",
            "--output",
            "codes.txt",
        ],
    );
    String::from_utf8(read(dir, "codes.txt")).unwrap()
}

#[test]
fn decode_puts_a_wrong_and_an_unreadable_code_right_with_the_repair_words() {
    let dir = folder("repair-words-decode");
    let codes = encoded(&dir);
    let mut written: Vec<&str> = codes.split_whitespace().collect();
    assert_eq!(written.len(), 15);
    // The second code read wrong, the last one unreadable.
    written[1] = if written[1] == "5728" { "7684" } else { "5728" };
    written[14] = "?";
    fs::write(dir.join("damaged.txt"), written.join(" ")).unwrap();
    let output = run(
        &dir,
        &[
            "decode",
            "--input-file",
            "damaged.txt",
            "--mode",
            "direct",
            "--format",
            "unicode",
            "--repair",
            "3",
        ],
    );
    let (out, err) = (
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(output.status.success(), "{err}");
    assert!(out.contains("abandon abandon abandon"), "{out}");
    assert!(
        err.contains("Replaced by the repair words: the code at place 2."),
        "{err}"
    );
    assert!(
        err.contains("Filled in by the repair words: the code at place 15."),
        "{err}"
    );
    assert!(err.contains("Read 14 of 15 codes"), "{err}");
    // The same codes in an MNC2 record need no options.
    fs::write(
        dir.join("record.txt"),
        format!("MNC2:direct:unicode:12+3:{}", written.join(" ")),
    )
    .unwrap();
    let record = run(&dir, &["decode", "--input-file", "record.txt"]);
    let shown = String::from_utf8_lossy(&record.stdout);
    assert!(record.status.success(), "{shown}");
    assert!(shown.contains("abandon abandon abandon"), "{shown}");
}

/// Encode of the public phrase in direct, with `extra` options.
fn encode<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "encode",
        "--mnemonic-file",
        common::PHRASE,
        "--mode",
        "direct",
    ];
    args.extend_from_slice(extra);
    args
}

#[test]
fn options_that_cannot_take_repair_words_are_refused() {
    let dir = folder("repair-words-refused");
    assert_refused(
        &dir,
        &encode(&["--format", "unicode", "--repair", "4"]),
        "--repair takes 3 or 6",
    );
    assert_refused(
        &dir,
        &encode(&["--format", "colors", "--repair", "3"]),
        "Repair words are written only in formats 1, 2 and 3",
    );
    // An MNC1 record has none.
    fs::write(dir.join("record.txt"), "MNC1:direct:unicode:7684").unwrap();
    assert_refused(
        &dir,
        &["decode", "--input-file", "record.txt", "--repair", "3"],
        "An MNC1 record has no repair words",
    );
}
