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
    let mut recover = vec!["recover-date", "--input-file", "codes.txt"];
    recover.extend(["--mode", "seedshift", "--dates-file", common::DATES]);
    recover.extend(["--master-fingerprint", "73c5da0a"]);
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

/// 27 and 30 codes, 24 or 21 words with their repair words, are no phrase's count: where they agree
/// as such the refusal names the options that read them, and where a code is wrong it still names
/// --repair (AUD-029-UI003).
#[test]
fn codes_of_a_long_phrase_with_repair_words_are_told_how_to_be_read() {
    let dir = folder("repair-words-long");
    let dates = ["--dates-file", common::DATES];
    // Words and word numbers are always masked.
    let forms: [(&str, &str, &[&str]); 3] = [
        ("unicode", "direct", &[]),
        ("english", "seedshift", &dates),
        ("indexes", "seedshift", &dates),
    ];
    let layouts = [("3", 27), ("6", 30)];
    for ((form, mode, dates), (repair, count)) in
        forms.iter().flat_map(|form| layouts.map(|of| (*form, of)))
    {
        let output = format!("long-{form}-{repair}.txt");
        let encode = [
            "encode",
            "--mode",
            mode,
            "--mnemonic-file",
            common::LONG_PHRASE,
            "--format",
            form,
            "--repair",
            repair,
            "--output",
            &output,
        ];
        saved(&dir, &[&encode[..], dates].concat());
        let decode_of = |file| [&["decode", "--input-file", file, "--mode", mode], dates].concat();
        let decode = decode_of(&output);
        let refusal = format!(
            "The last {repair} of these {count} codes are repair words. Add --words 24 to read the codes before them. Decode also corrects the codes by their repair words, with --repair {repair} --mode {mode}."
        );
        assert_refused(&dir, &decode, &refusal);
        for more in [["--words", "24"], ["--repair", repair]] {
            let read_whole = run(&dir, &[&decode[..], &more].concat());
            let said = String::from_utf8_lossy(&read_whole.stderr);
            assert!(read_whole.status.success(), "{said}");
        }
        // One code read as another word's is no agreement, and no phrase has so many codes.
        let codes = String::from_utf8(read(&dir, &output)).unwrap();
        let mut codes: Vec<&str> = codes.split_whitespace().collect();
        assert_eq!(codes.len(), count);
        let first = codes[0];
        codes[0] = "?";
        fs::write(dir.join("marked.txt"), codes.join(" ")).unwrap();
        assert_refused(
            &dir,
            &decode_of("marked.txt"),
            "1: marked with ?, and every code is needed here.",
        );
        codes[0] = first;
        codes[0] = codes[count - 1];
        fs::write(dir.join("wrong.txt"), codes.join(" ")).unwrap();
        assert_refused(
            &dir,
            &decode_of("wrong.txt"),
            "If the last 3 or 6 are repair words, decode corrects the codes by them, with --repair 3 or --repair 6.",
        );
        // Commands without --repair are told of the command that has it, not of the option as theirs.
        let mut recover = vec!["recover-date", "--input-file", "wrong.txt"];
        recover.extend(["--mode", "seedshift", "--dates-file", common::DATES]);
        recover.extend(["--master-fingerprint", "73c5da0a"]);
        assert_refused(&dir, &recover, "decode corrects the codes by them");
        // A mistyped word is named, as among as many words as a phrase has.
        if form == "english" {
            codes[0] = first;
            codes[4] = "abuot";
            fs::write(dir.join("mistyped.txt"), codes.join(" ")).unwrap();
            let unknown = "Unknown English BIP39 word at position 5.";
            assert_refused(&dir, &decode_of("mistyped.txt"), unknown);
        }
    }
}

/// A code marked with ?, or one that is no code of the form the others are in, is named by its place
/// and never as an English word; where marks are read is said with it (AUD-029-UI002).
#[test]
fn an_unread_or_mistyped_code_is_named_by_its_place() {
    let dir = folder("repair-words-places");
    let forms = [
        ("unicode", "is no Unicode code of a word"),
        ("indexes", "is no word number from 1 through 2048"),
        ("english", "Unknown English BIP39 word at position 3."),
    ];
    for (form, wrong) in forms {
        let encode = [
            "encode",
            "--mode",
            "seedshift",
            "--mnemonic-file",
            common::PHRASE,
            "--dates-file",
            common::DATES,
            "--format",
            form,
            "--repair",
            "3",
            "--output",
            "codes.txt",
        ];
        let _absent = fs::remove_file(dir.join("codes.txt"));
        saved(&dir, &encode);
        let codes = String::from_utf8(read(&dir, "codes.txt")).unwrap();
        let written: Vec<&str> = codes.split_whitespace().take(12).collect();
        let read_as = |third: &str| {
            let mut codes = written.clone();
            codes[2] = third;
            fs::write(dir.join("changed.txt"), codes.join(" ")).unwrap();
        };
        let given = ["--input-file", "changed.txt", "--dates-file", common::DATES];
        let decode = [&["decode", "--mode", "seedshift"][..], &given].concat();
        read_as("?");
        assert_refused(
            &dir,
            &decode,
            "Code 3: marked with ?, and every code is needed here. decode --ask-secrets finds them",
        );
        // The same with the form named.
        let named = [&decode[..], &["--format", form]].concat();
        assert_refused(&dir, &named, "Code 3: marked with ?");
        read_as("56l0");
        assert_refused(&dir, &decode, wrong);
        if form != "english" {
            assert_refused(&dir, &decode, "The code at place 3");
        }
    }
}

/// Repair words tell a wrong mode only while a code is left to check with: read without --mode where
/// none is left, the codes are said to be read as not masked (AUD-029-FUN004).
#[test]
fn a_repair_with_nothing_left_to_check_says_that_no_mode_was_given() {
    let dir = folder("repair-words-unnamed");
    let encode = [
        "encode",
        "--mode",
        "seedshift",
        "--mnemonic-file",
        common::PHRASE,
        "--dates-file",
        common::DATES,
        "--format",
        "unicode",
        "--repair",
        "3",
        "--output",
        "codes.txt",
    ];
    saved(&dir, &encode);
    let codes = String::from_utf8(read(&dir, "codes.txt")).unwrap();
    let mut written: Vec<&str> = codes.split_whitespace().collect();
    let decode = ["decode", "--input-file", "damaged.txt", "--repair", "3"];
    let note = "No mode was given for these codes: they are read as not masked.";
    written[2] = "?";
    fs::write(dir.join("damaged.txt"), written.join(" ")).unwrap();
    assert_refused(&dir, &decode, "The codes agree with the mode seedshift");
    (written[5], written[11]) = ("?", "?");
    fs::write(dir.join("damaged.txt"), written.join(" ")).unwrap();
    let output = run(&dir, &decode);
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        said.contains("nothing was left to check the result with"),
        "{said}"
    );
    assert!(said.contains(note), "{said}");
    let named = [
        &decode[..],
        &["--mode", "seedshift", "--dates-file", common::DATES],
    ]
    .concat();
    let output = run(&dir, &named);
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && !said.contains(note), "{said}");
    // So does one code that the repair words replaced beside one unread: codes masked with Seedshift,
    // of which a mistyped one happens to agree as codes of the direct mode.
    let mistyped = "4FB5 758A 54E9 6E20 760B 81C2 7DB8 5FBD 5BE8 66FC 81DF 6C42 74E6 72E0 ?";
    fs::write(dir.join("damaged.txt"), mistyped).unwrap();
    let output = run(&dir, &decode);
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("the margin of correction is spent"), "{said}");
    assert!(said.contains(note), "{said}");
}
