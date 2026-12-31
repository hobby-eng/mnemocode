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

/// Codes of fewer words than --words says have lost some of them, and those left may pass as a
/// shorter phrase: they are refused (AUD-028-FUN006).
#[test]
fn codes_of_fewer_words_than_given_are_refused() {
    let dir = folder("words-differ");
    let codes = encoded(&dir);
    let twelve: Vec<&str> = codes.split_whitespace().take(12).collect();
    fs::write(dir.join("twelve.txt"), twelve.join(" ")).unwrap();
    assert_refused(
        &dir,
        &[
            "decode",
            "--input-file",
            "twelve.txt",
            "--mode",
            "direct",
            "--format",
            "unicode",
            "--words",
            "24",
        ],
        "These codes hold 12 words, not the 24 words given.",
    );
}

/// One list of 15 codes in 32 passes the checksum as another phrase: codes that agree with their
/// repair words are not read whole without a word said (AUD-028-FUN004).
#[test]
fn codes_that_end_with_repair_words_are_not_read_whole_without_an_option() {
    let dir = folder("repair-words-unsaid");
    let codes = encoded(&dir);
    let decode = ["decode", "--input-file", "codes.txt", "--mode", "direct"];
    let refusal = "The last 3 of these 15 codes are repair words. Add --words 12 to read the codes before them, or --words 15 to read all of them";
    assert_refused(&dir, &decode, refusal);
    assert_refused(&dir, &decode, "with --repair 3 --mode direct.");
    // The commands without --repair for these codes are told the same, and --words settles it.
    let recover = ["recover-date", "--input-file", "codes.txt"];
    assert_refused(&dir, &recover, refusal);
    let mut re_encode = vec!["re-encode", "--input-file", "codes.txt", "--recognised"];
    re_encode.extend([
        "--old-mode",
        "direct",
        "--mode",
        "direct",
        "--format",
        "colors",
    ]);
    assert_refused(&dir, &re_encode, refusal);
    re_encode.extend(["--words", "12"]);
    let output = run(&dir, &re_encode);
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    // The words said settle it, either way.
    let mut whole = decode.to_vec();
    whole.extend(["--words", "15"]);
    let output = run(&dir, &whole);
    assert!(output.status.success());
    let mut first = decode.to_vec();
    first.extend(["--words", "12"]);
    let output = run(&dir, &first);
    assert!(String::from_utf8_lossy(&output.stdout).contains(" about"));
    // One code read wrong is no agreement: the codes are read as they were.
    let changed = codes.replacen("5728", "7684", 1);
    assert_ne!(changed, codes);
    fs::write(dir.join("codes.txt"), changed).unwrap();
    assert!(run(&dir, &decode).status.success());
}
