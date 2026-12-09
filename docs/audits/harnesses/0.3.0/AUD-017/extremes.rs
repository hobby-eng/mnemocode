//! Direct CLI checks of the maximum mnemonic, dates and SSKR thresholds.

use std::{fs, path::Path, process::Command};

use super::fixture_file;

pub(super) fn run(program: &Path, folder: &Path) {
    let phrase = format!("{}art", "abandon ".repeat(23));
    fs::write(folder.join("long-phrase.txt"), format!("{phrase}\n")).expect("public phrase");
    let dates =
        "01-01-0001 29-02-0004 01-03-1600 01-01-1900 29-02-2000 01-01-2026 31-12-9998 31-12-9999";
    fs::write(folder.join("dates.txt"), format!("{dates}\n")).expect("public dates");
    fs::write(
        folder.join("nine-dates.txt"),
        format!("{dates} 01-01-2027\n"),
    )
    .expect("too many dates");
    fs::write(folder.join("not-a-leap-day.txt"), "29-02-1900\n").expect("invalid public date");
    let run = |arguments: &[&str]| {
        Command::new(program)
            .current_dir(folder)
            .env("NO_COLOR", "1")
            .args(arguments)
            .output()
            .expect("run boundary check")
    };
    for file in ["nine-dates.txt", "not-a-leap-day.txt"] {
        let name = format!("{file}.output");
        let refused = run(&[
            "encode",
            "--mode",
            "seedshift",
            "--format",
            "unicode",
            "--mnemonic-file",
            "long-phrase.txt",
            "--dates-file",
            file,
            "--output",
            &name,
        ]);
        assert_eq!(refused.status.code(), Some(1));
        assert!(refused.stdout.is_empty());
        if let Ok(leftover) = fs::metadata(folder.join(name)) {
            assert_eq!(leftover.len(), 0);
            assert!(String::from_utf8_lossy(&refused.stderr).contains("The empty file"));
        }
        fs::write(folder.join(format!("{file}.stderr.log")), refused.stderr)
            .expect("date refusal evidence");
    }
    fixture_file(
        program,
        folder,
        &[
            "encode",
            "--mode",
            "seedshift",
            "--format",
            "unicode",
            "--mnemonic-file",
            "long-phrase.txt",
            "--dates-file",
            "dates.txt",
            "--output",
            "valid.txt",
        ],
    );
    let decoded = run(&[
        "decode",
        "--mode",
        "seedshift",
        "--format",
        "unicode",
        "--input-file",
        "valid.txt",
        "--dates-file",
        "dates.txt",
    ]);
    assert!(
        decoded.status.success(),
        "{}",
        String::from_utf8_lossy(&decoded.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&decoded.stdout).trim(), phrase);
    fs::write(folder.join("eight-dates.stderr.log"), decoded.stderr)
        .expect("date success evidence");
    fixture_file(
        program,
        folder,
        &[
            "sskr-split",
            "--mnemonic-file",
            "long-phrase.txt",
            "--threshold",
            "16",
            "--shares",
            "16",
            "--format",
            "ur",
            "--output",
            "shares-16.txt",
        ],
    );
    let shares = fs::read_to_string(folder.join("shares-16.txt")).expect("16 shares");
    let shares: Vec<&str> = shares
        .lines()
        .filter(|line| line.starts_with("ur:sskr/"))
        .collect();
    assert_eq!(shares.len(), 16);
    assert!(shares.iter().all(|share| share.len() == shares[0].len()));
    fs::write(folder.join("shares-15.txt"), shares[..15].join("\n")).expect("15 shares");
    let incomplete = run(&["sskr-combine", "--share-file", "shares-15.txt"]);
    assert_eq!(incomplete.status.code(), Some(1));
    assert!(incomplete.stdout.is_empty());
    fs::write(folder.join("shares-15.stderr.log"), incomplete.stderr)
        .expect("share refusal evidence");
    let restored = run(&["sskr-combine", "--share-file", "shares-16.txt"]);
    assert!(
        restored.status.success(),
        "{}",
        String::from_utf8_lossy(&restored.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&restored.stdout).lines().last(),
        Some(phrase.as_str())
    );
    fs::write(folder.join("shares-16.stdout.log"), restored.stdout).expect("share result evidence");
    fs::write(folder.join("shares-16.stderr.log"), restored.stderr)
        .expect("share success evidence");
}
