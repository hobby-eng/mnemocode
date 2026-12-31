//! Where the commands save and what they read, against MnemoCode TS 0.1.0 run side by side: the
//! outputs apart from each other and from the inputs by where they really lie, a taken name
//! numbered before that is checked, the limit of each text input, and a standard output that nobody
//! reads. The program runs on public inputs, in a folder of each test's own.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test writes the public inputs of a command to the folder that it runs in"
)]

mod common;

use std::fs;
use std::process::{Command, Stdio};

use common::{DATES, PHRASE, SHARES, assert_refused, folder, full, outputs, run, saved};
#[cfg(unix)]
use common::{names, read};

/// A backup that saves its record, with `more` options.
fn encode<'a>(more: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "encode",
        "--mnemonic-file",
        PHRASE,
        "--mode",
        "direct",
        "--format",
        "3",
    ];
    args.extend_from_slice(more);
    args
}

// Linux only: the file systems of macOS refuse a name that is no UTF-8 (EILSEQ), so no folder
// there can have one.
#[cfg(target_os = "linux")]
#[test]
fn a_start_folder_whose_name_is_no_text_is_refused() {
    use std::os::unix::ffi::OsStrExt as _;
    let parent = folder("start-no-text");
    let folder = parent.join(std::ffi::OsStr::from_bytes(b"w\xff"));
    fs::create_dir_all(&folder).expect("the folder");
    let mut command = Command::new(env!("CARGO_BIN_EXE_mnemocode"));
    command
        .args(["encode", "--output", "out.txt"])
        .current_dir(&folder);
    let _refused = common::colour::refused(&mut command, "is not Unicode text");
    // Nothing was made in it, nor a lossy copy of its name beside it.
    assert!(names(&folder).is_empty(), "{:?}", names(&folder));
    assert_eq!(outputs(&parent).len(), 1, "{:?}", outputs(&parent));
}

#[cfg(unix)]
#[test]
fn an_argument_that_is_no_text_is_refused_by_its_place() {
    use std::os::unix::ffi::OsStrExt as _;
    let folder = folder("argument-no-text");
    let before = names(&folder);
    let mut command = Command::new(env!("CARGO_BIN_EXE_mnemocode"));
    command
        .args(["encode", "--output"])
        .arg(std::ffi::OsStr::from_bytes(b"out\xff.txt"))
        .current_dir(&folder);
    let _refused = common::colour::refused(&mut command, "Argument 3 is not Unicode text");
    // Neither the name nor a lossy copy of it was made.
    assert_eq!(names(&folder), before);
}

#[test]
fn a_number_given_to_a_taken_name_is_checked_against_the_other_outputs() {
    let folder = folder("numbered-into-output");
    fs::write(folder.join("a.txt"), "taken").expect("a file");
    assert_refused(
        &folder,
        &encode(&["--output", "a.txt", "--qr", "a_1.txt"]),
        "The output record file and QR output file must use separate, non-overlapping paths.",
    );
    fs::create_dir(folder.join("c")).expect("a folder");
    assert_refused(
        &folder,
        &[
            "preview",
            "--template",
            "1",
            "--cards-dir",
            "c",
            "--images-dir",
            "c-1",
        ],
        "must use separate, non-overlapping paths.",
    );
}

#[test]
fn an_output_named_like_its_own_input_is_refused_and_not_numbered() {
    let folder = folder("own-input");
    assert_refused(
        &folder,
        &encode(&["--output", PHRASE]),
        "The output record file must not overlap the mnemonic file.",
    );
}

#[cfg(unix)]
#[test]
fn outputs_and_inputs_overlap_by_where_they_lie_through_a_link() {
    use std::os::unix::fs::symlink;
    let folder = folder("through-a-link");
    fs::create_dir_all(folder.join("real/sub")).expect("a folder");
    symlink("real", folder.join("link")).expect("a link");
    assert_refused(
        &folder,
        &encode(&["--output", "real/sub/a.txt", "--qr", "link/sub/a.txt"]),
        "The output record file and QR output file must use separate, non-overlapping paths.",
    );
    symlink(PHRASE, folder.join("phrase-link.txt")).expect("a link");
    assert_refused(
        &folder,
        &[
            "encode",
            "--mnemonic-file",
            "phrase-link.txt",
            "--mode",
            "direct",
            "--format",
            "3",
            "--output",
            PHRASE,
        ],
        "The output record file must not overlap the mnemonic file.",
    );
}

#[cfg(unix)]
#[test]
fn a_link_to_a_folder_is_a_folder_for_an_output() {
    use std::os::unix::fs::symlink;
    let folder = folder("link-to-folder");
    fs::create_dir(folder.join("real")).expect("a folder");
    symlink("real", folder.join("link")).expect("a link");
    saved(&folder, &encode(&["--output", "link/record.txt"]));
    saved(
        &folder,
        &["preview", "--template", "1", "--cards-dir", "link/new"],
    );
    assert_eq!(names(&folder.join("real")), ["new", "record.txt"]);
}

#[test]
fn a_missing_input_is_named_before_a_save_can_start() {
    let folder = folder("missing-input");
    assert_refused(
        &folder,
        &[
            "encode",
            "--mnemonic-file",
            "no-such-phrase.txt",
            "--mode",
            "direct",
            "--format",
            "3",
            "--output",
            "record.txt",
        ],
        "The mnemonic file could not be read. Check that the file exists and is readable.",
    );
}

#[test]
fn a_folder_takes_a_name_that_only_looks_like_a_document() {
    let folder = folder("folder-names");
    saved(
        &folder,
        &["preview", "--template", "8", "--images-dir", ".pdf"],
    );
    assert!(folder.join(".pdf").is_dir());
    fs::write(folder.join("taken.pdf"), "taken").expect("a file");
    let said = saved(
        &folder,
        &["preview", "--template", "1", "--cards-dir", "taken.pdf"],
    );
    assert!(folder.join("taken.pdf-1").is_dir(), "{said}");
    assert_refused(
        &folder,
        &["preview", "--template", "1", "--cards-dir", "cards.pdf"],
        "A new folder needs a name without .pdf",
    );
}

/// The look for a folder that is not there is the first error of the system in the process, after
/// which Windows holds a file of its own open: the check of what is open still lets the phrase in.
#[test]
fn a_backup_saves_into_folders_that_are_not_there_yet() {
    let folder = folder("new-parents");
    let sheet = [
        "encode",
        "--mnemonic-file",
        PHRASE,
        "--mode",
        "direct",
        "--format",
        "colors",
        "--pdf",
        "new/backups/a.pdf",
    ];
    saved(&folder, &sheet);
    let bytes = fs::read(folder.join("new/backups/a.pdf")).expect("the sheet");
    assert!(bytes.starts_with(b"%PDF-"));
}

#[cfg(unix)]
#[test]
fn a_file_option_reads_the_file_it_names() {
    let folder = folder("named-file");
    let phrase = read(&folder, PHRASE);
    fs::write(folder.join("a\\b.txt"), phrase).expect("a file");
    let other = "legal winner thank year wave sausage worth useful legal winner thank yellow\n";
    fs::write(folder.join("ab.txt"), other).expect("a file");
    let output = run(
        &folder,
        &[
            "encode",
            "--mnemonic-file",
            "a\\b.txt",
            "--mode",
            "direct",
            "--format",
            "3",
        ],
    );
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.contains("73c5da0a"), "{errors}");
}

#[test]
fn the_image_beside_a_sheet_is_named_as_a_path_is_written() {
    let folder = folder("qr-name");
    let said = saved(
        &folder,
        &encode(&["--pdf", "./c.pdf", "--card-qr", "--card-qr-png"]),
    );
    assert!(
        said.contains(&format!(
            "Saved the QR code of the sheet as an image: {}",
            full(&folder, "c-qr.png")
        )),
        "{said}"
    );
    assert_eq!(outputs(&folder), ["c-qr.png", "c.pdf"]);
}

/// The image of the sheets' QR code is made only where the sheets print one; where it could not be,
/// the options are refused and nothing is left (AUD-028-FUN002).
#[test]
fn an_image_of_a_qr_code_that_no_sheet_prints_is_refused_and_leaves_nothing() {
    let folder = folder("qr-without-sheet");
    let shares = |more: &[&'static str]| -> Vec<&'static str> {
        let mut args = vec!["sskr-split", "--mnemonic-file", PHRASE, "--mode", "direct"];
        args.extend(["--threshold", "2", "--shares", "3", "--format", "colors"]);
        args.extend_from_slice(more);
        args
    };
    for args in [
        encode(&["--pdf", "a.pdf", "--card-qr-png"]),
        shares(&["--pdf", "a.pdf", "--card-qr-png"]),
        shares(&["--images-dir", "a", "--card-qr-png"]),
    ] {
        assert_refused(&folder, &args, "add --card-qr.");
    }
    for more in [
        &["--card-qr"][..],
        &["--card-qr", "--card-qr-png"],
        &["--qr-hidden"],
    ] {
        let mut args = encode(&["--cards-dir", "cards"]);
        args.extend_from_slice(more);
        assert_refused(&folder, &args, "Separate cards never carry a QR code");
    }
    assert!(outputs(&folder).is_empty(), "{:?}", outputs(&folder));
    // --qr names an image of its own, saved in place of the one beside the sheets.
    saved(
        &folder,
        &encode(&[
            "--pdf",
            "b.pdf",
            "--card-qr",
            "--card-qr-png",
            "--qr",
            "own.png",
        ]),
    );
    assert_eq!(outputs(&folder), ["b.pdf", "own.png"]);
}

#[test]
fn a_standard_output_that_nobody_reads_ends_a_command_as_done() {
    let folder = folder("closed-output");
    for args in [
        vec!["--version"],
        vec!["preview", "--list"],
        vec!["table", "--index", "1"],
    ] {
        let (reader, writer) = std::io::pipe().expect("a pipe");
        drop(reader);
        let output = common::colour::plain(&mut Command::new(env!("CARGO_BIN_EXE_mnemocode")))
            .args(&args)
            .current_dir(&folder)
            .stdin(Stdio::null())
            .stdout(writer)
            .stderr(Stdio::piped())
            .output()
            .expect("the program runs");
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        assert!(output.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn a_pattern_longer_than_a_phrase_is_searched() {
    let folder = folder("long-pattern");
    let places = ["abandon|ability|absorb|abstract"; 6].join(" ");
    let rest = "abandon ".repeat(17);
    fs::write(folder.join("pattern.txt"), format!("{places} {rest}art\n")).expect("a file");
    let output = run(
        &folder,
        &[
            "recover-word",
            "--mnemonic-file",
            "pattern.txt",
            "--master-fingerprint",
            "5436d724",
        ],
    );
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{errors}");
    assert!(errors.contains("Matched 1 of 14"), "{errors}");
}

/// An editor's byte order mark at the start of a passphrase file is no part of the passphrase, as
/// of no other text file: the wallet is found all the same (AUD-028-FUN003).
#[test]
fn a_byte_order_mark_is_no_part_of_a_passphrase_file() {
    let folder = folder("passphrase-mark");
    let phrase = "abandon ".repeat(11);
    fs::write(folder.join("one-forgotten.txt"), format!("{phrase}?\n")).expect("a file");
    for passphrase in ["TREZOR\n", "\u{feff}TREZOR\r\n"] {
        fs::write(folder.join("passphrase.txt"), passphrase).expect("a file");
        let output = run(
            &folder,
            &[
                "recover-word",
                "--mnemonic-file",
                "one-forgotten.txt",
                "--bip39-passphrase-file",
                "passphrase.txt",
                "--master-fingerprint",
                "b4e3f5ed",
            ],
        );
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(errors.contains("Matched 1 of "), "{passphrase:?}: {errors}");
    }
}

/// A candidate list that the command line names is saved into the file reserved for it before the
/// phrase was read, which a later check took for one that existed already and refused.
#[test]
fn a_candidate_list_named_on_the_command_line_is_saved() {
    let folder = folder("candidates-file");
    let phrase = "abandon ".repeat(11);
    fs::write(folder.join("one-forgotten.txt"), format!("{phrase}?\n")).expect("a file");
    let errors = saved(
        &folder,
        &[
            "recover-word",
            "--mnemonic-file",
            "one-forgotten.txt",
            "--candidates-file",
            "candidates.txt",
            "--plaintext-candidates",
        ],
    );
    let list = fs::read(folder.join("candidates.txt")).expect("the list");
    assert!(!list.is_empty(), "{errors}");
}

/// Expects `option` with a file of `limit` bytes past its limit, and no further, to be refused.
#[track_caller]
fn assert_limit(args: &[&str], option: &str, limit: usize, refusal: &str) {
    let folder = folder(&format!("limit{option}"));
    fs::write(folder.join("big.txt"), "a".repeat(limit + 1)).expect("a file");
    let mut given = args.to_vec();
    given.extend([option, "big.txt"]);
    assert_refused(&folder, &given, refusal);
    fs::write(folder.join("big.txt"), "a".repeat(limit)).expect("a file");
    let output = run(&folder, &given);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(!errors.contains("safety limit"), "{option}: {errors}");
}

#[test]
fn each_text_file_is_refused_one_byte_past_its_limit_and_not_at_it() {
    assert_limit(
        &["encode", "--mode", "direct", "--format", "3"],
        "--mnemonic-file",
        256,
        "The mnemonic file exceeds the 256 bytes safety limit.",
    );
    assert_limit(
        &["recover-word"],
        "--mnemonic-file",
        32 * 1024,
        "The mnemonic file exceeds the 32 KiB safety limit.",
    );
    assert_limit(
        &["decode", "--mode", "seedshift", "--input-file", DATES],
        "--dates-file",
        128,
        "The dates file exceeds the 128 bytes safety limit.",
    );
    assert_limit(
        &["recover-word", "--mnemonic-file", PHRASE],
        "--wif-file",
        64,
        "The WIF file exceeds the 64 bytes safety limit.",
    );
    assert_limit(
        &[
            "recover-word",
            "--mnemonic-file",
            PHRASE,
            "--master-fingerprint",
            "73c5da0a",
        ],
        "--bip39-passphrase-file",
        4096,
        "The BIP39 passphrase file exceeds the 4 KiB safety limit.",
    );
    assert_limit(
        &["sskr-combine"],
        "--share-file",
        64 * 1024,
        "exceeds the 64 KiB safety limit.",
    );
}

#[test]
fn of_several_wrong_card_options_the_one_ts_names_first_is_named() {
    let folder = folder("card-order");
    let cards = |more: &[&'static str]| {
        let mut args = vec![
            "encode",
            "--mnemonic-file",
            PHRASE,
            "--mode",
            "direct",
            "--format",
            "5",
        ];
        args.extend_from_slice(more);
        args
    };
    let name_refusal = "Card name must use Latin letters only";
    let unknown = "The card template is unknown or incompatible.";
    for (args, refusal) in [
        (
            cards(&["--cards-dir", "c", "--page-size", "a7", "--template", "99"]),
            unknown,
        ),
        (
            cards(&["--cards-dir", "c", "--orientation", "x", "--template", "99"]),
            unknown,
        ),
        (
            cards(&["--pdf", "o.pdf", "--card-name", "Иван", "--template", "99"]),
            name_refusal,
        ),
        (
            cards(&[
                "--pdf",
                "o.pdf",
                "--card-name",
                "Иван",
                "--orientation",
                "x",
            ]),
            name_refusal,
        ),
    ] {
        assert_refused(&folder, &args, refusal);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_result_that_standard_output_does_not_take_ends_the_command_with_its_reason() {
    let folder = folder("output-failure");
    let full = fs::File::create("/dev/full").expect("Linux has /dev/full");
    let failed = common::colour::plain(&mut Command::new(env!("CARGO_BIN_EXE_mnemocode")))
        .args(["table", "--all"])
        .current_dir(&folder)
        .stdin(Stdio::null())
        .stdout(full)
        .output()
        .expect("the program runs");
    assert_eq!(failed.status.code(), Some(1));
    let said = String::from_utf8_lossy(&failed.stderr);
    assert!(
        said.contains("The result could not be written to standard output"),
        "{said}"
    );
}

/// Wrong options are refused before the new files are made, so that none is left empty, by every
/// command that saves: the old backup's options of Re-encode, the recovery's of the export, and what
/// a QR code cannot hold (AUD-029-FUN007).
#[test]
fn a_wrong_option_leaves_no_empty_file_behind() {
    let folder = folder("early-refusals");
    saved(&folder, &encode(&["--output", "codes.txt"]));
    let before = outputs(&folder);
    let re_encode = [
        "re-encode",
        "--input-file",
        "codes.txt",
        "--mode",
        "direct",
        "--format",
        "colors",
        "--output",
        "new.txt",
    ];
    let fingerprint = ["--recognised", "--master-fingerprint", "73c5da0a"];
    let old: [(&[&str], &str); 4] = [
        (
            &[],
            "Say how the seed phrase of the old backup is confirmed",
        ),
        (
            &fingerprint,
            "two ways to confirm the seed phrase: give one.",
        ),
        (
            &["--recognised", "--old-mode", "bogus"],
            "The transformation mode must be",
        ),
        (
            &["--recognised", "--old-format", "9"],
            "The representation format must be",
        ),
    ];
    for (more, refusal) in old {
        assert_refused(&folder, &[&re_encode[..], more].concat(), refusal);
    }
    let export = ["sskr-export", "--share-file", SHARES, "--output", "new.txt"];
    let recovery: [(&[&str], &str); 7] = [
        (&["--mode", "bogus"], "The transformation mode must be"),
        (&["--mode", "seedshift"], "requires its original dates."),
        (&["--dates-file", DATES], "give the wallet too."),
        (
            &["--max-tries", "0"],
            "The share repair search limit value must be",
        ),
        (
            &["--max-candidates", "x"],
            "The candidate search limit value must be",
        ),
        (
            &["--master-fingerprint", "zz"],
            "must be eight hexadecimal characters.",
        ),
        (
            &["--network", "testnet"],
            "applies to a wallet given as an option",
        ),
    ];
    for (more, refusal) in recovery {
        assert_refused(&folder, &[&export[..], more].concat(), refusal);
    }
    let hide = ["qr-hide", "--input-file", "codes.txt", "--qr", "new.png"];
    assert_refused(
        &folder,
        &[&hide[..], &["--qr-text", ""]].concat(),
        "QR payload must not be empty.",
    );
    assert_refused(
        &folder,
        &encode(&["--qr", "new.png", "--qr-hidden", "--qr-text", ""]),
        "QR payload must not be empty.",
    );
    assert_eq!(outputs(&folder), before);
}

/// So are a secret that no option names, a folder in the place of its file and, for the old backup of
/// Re-encode, a count of words, dates and a last word that its mode does not take (AUD-029-FUN007).
#[test]
fn a_command_without_its_secret_leaves_no_empty_file_behind() {
    let folder = folder("early-sources");
    saved(&folder, &encode(&["--output", "codes.txt"]));
    fs::create_dir(folder.join("empty")).unwrap();
    let before = outputs(&folder);
    let no_phrase = "Provide the mnemonic in a file";
    let no_codes = "Provide the encoded input in a file, in a QR image";
    let no_share = "Provide at least one complete share";
    let one_source = "Choose one encoded input source";
    let cases = [
        (
            "encode --mode direct --format unicode --output new.txt",
            no_phrase,
        ),
        (
            "encode --mode direct --format unicode --mnemonic-file empty --output new.txt",
            "The mnemonic file must be a regular file.",
        ),
        (
            "sskr-split --threshold 2 --shares 3 --output new.txt",
            no_phrase,
        ),
        ("sskr-export --output new.txt", no_share),
        (
            "re-encode --recognised --mode direct --format unicode --output new.txt",
            no_codes,
        ),
        (
            "qr-hide --input-file empty --qr new.png",
            "could not be read. Check that the file exists and is readable.",
        ),
        ("qr-open --output new.txt", "--qr-file PATH"),
        (
            "encode --mode direct --format unicode --ask-secrets --mnemonic-file codes.txt --output new.txt",
            "--mnemonic-file",
        ),
        (
            "sskr-export --ask-secrets --share-file shares.txt --output new.txt",
            "--share-file",
        ),
        (
            "sskr-export --share-file - --share-file - --output new.txt",
            "Standard input can only be read once.",
        ),
        (
            "re-encode --ask-secrets --input-file codes.txt --qr-file codes.txt --mode direct --format unicode --output new.txt",
            one_source,
        ),
        (
            "recover-word --candidates-file new.age --plaintext-candidates",
            no_phrase,
        ),
        (
            "recover-date --candidates-file new.age --plaintext-candidates",
            no_codes,
        ),
        (
            "sskr-combine --candidates-file new.age --plaintext-candidates",
            no_share,
        ),
        (
            "sskr-combine --share-file shares.txt --candidates-file new.age",
            "Protect the candidates",
        ),
        (
            "recover-date --input-file codes.txt --candidates-file new.age --plaintext-candidates",
            "Provide dates, including at least one pattern",
        ),
    ];
    for (line, refusal) in cases {
        let args: Vec<&str> = line.split(' ').collect();
        assert_refused(&folder, &args, refusal);
    }
    let old = "re-encode --recognised --mode direct --format unicode --input-file codes.txt --output new.txt";
    let old_backup = [
        ("--words 13", "The mnemonic word count must be"),
        (
            "--old-mode direct --old-dates-file dates.txt",
            "Dates cannot be used in direct mode.",
        ),
        ("--old-mode seedshift", "requires at least one date."),
        (
            "--old-mode direct --last-word-file dates.txt",
            "takes no last word.",
        ),
    ];
    for (more, refusal) in old_backup {
        let line = format!("{old} {more}");
        let args: Vec<&str> = line.split(' ').collect();
        assert_refused(&folder, &args, refusal);
    }
    assert_eq!(outputs(&folder), before);
}

/// An option that would do nothing is refused, for shares and patterns as for the cards of a phrase:
/// a page size beside separate cards, a card's QR image without cards, and a hidden QR code where no
/// QR code is made (AUD-029-FUN006, AUD-029-FUN008, AUD-029-FUN009).
#[test]
fn an_option_without_anything_to_act_on_is_refused() {
    let folder = folder("idle-options");
    let cards = encode(&["--cards-dir", "cards", "--page-size", "a4"]);
    assert_refused(&folder, &cards, "Separate cards have the business size.");
    let split = [
        "sskr-split",
        "--mnemonic-file",
        PHRASE,
        "--threshold",
        "2",
        "--shares",
        "3",
        "--output",
        "new.txt",
        "--card-qr-png",
    ];
    let export = ["sskr-export", "--share-file", SHARES, "--card-qr-png"];
    for shares in [&split[..], &export] {
        assert_refused(&folder, shares, "Card settings require a PDF file");
    }
    fs::write(
        folder.join("picture.png"),
        mnemocode_embroidery::sample::gradient_png(),
    )
    .unwrap();
    let pattern = [
        "stitch",
        "--mnemonic-file",
        PHRASE,
        "--mode",
        "direct",
        "--picture",
        "picture.png",
        "--pdf",
        "pattern.pdf",
        "--qr-hidden",
    ];
    assert_refused(
        &folder,
        &pattern,
        "--qr or --qr-dir with --qr-hidden is required.",
    );
}
