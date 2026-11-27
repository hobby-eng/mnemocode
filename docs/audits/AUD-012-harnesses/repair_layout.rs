//! Checks the agreement between written-backup verification and MNC2 restoration.

#![forbid(unsafe_code)]

use std::error::Error;
use std::process::ExitCode;

use mnemocode::backup::record::{Layout, serialize_repair_record};
use mnemocode::bip39::phrase::Phrase;
use mnemocode::dates::Dates;
use mnemocode::forms::Form;
use mnemocode::modes::Mode;
use mnemocode::recovery::backup_check::{
    BackupVerdict, EncodedBackupCheck, EncodedOriginal, WrittenBackup,
};
use mnemocode::recovery::reading::{BackupReading, ReadingRules};
use mnemocode::repair::Redundancy;

fn check(repair: Option<Redundancy>) -> Result<EncodedBackupCheck, Box<dyn Error>> {
    let phrase = Phrase::of_entropy(&[0; 16])?;
    let encoded = Mode::Direct.encode(&phrase, &[])?;
    Ok(EncodedBackupCheck::new(EncodedOriginal {
        phrase,
        form: Form::English,
        mode: Mode::Direct,
        codes: encoded.shifted,
        dates: Dates::new(&[]),
        repair,
    }))
}

fn same_decision(
    name: &str,
    check: &EncodedBackupCheck,
    backup: &str,
    expected: bool,
) -> Result<bool, Box<dyn Error>> {
    let verdict = check
        .check(WrittenBackup {
            backup,
            dates: None,
        })?
        .verdict;
    let read = BackupReading::of(
        backup,
        ReadingRules {
            seedshift_only: false,
            share_reader: "Restore",
            words: None,
        },
    )
    .is_ok();
    println!("{name}: check={verdict:?}, read={read}, expected={expected}");
    Ok(read == expected && (verdict == BackupVerdict::Restores) == expected)
}

fn main() -> Result<ExitCode, Box<dyn Error>> {
    // The first public direct vector in vectors/repair-words-v1.json uses zero entropy.
    let words = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3];
    let with_repair = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0x149, 0x532, 0x7a3];
    let plain = Form::English.codes(&words)?;
    let repaired = Form::English
        .word_codes(&with_repair)
        .ok_or("public vector does not fit the words form")?;
    let with_parity = check(Some(Redundancy::Three))?;
    let without_parity = check(None)?;
    let mut pass = true;
    for (name, check, header, codes, expected) in [
        (
            "public MNC2 control",
            &with_parity,
            "MNC2:direct:english:12+3",
            repaired.as_str(),
            true,
        ),
        (
            "mismatched repair count",
            &with_parity,
            "MNC2:direct:english:12+6",
            repaired.as_str(),
            false,
        ),
        (
            "missing declared repair words",
            &without_parity,
            "MNC2:direct:english:12+3",
            plain.as_str(),
            false,
        ),
    ] {
        pass &= same_decision(name, check, &format!("{header}:{codes}"), expected)?;
    }
    let invalid_layout = Layout {
        words: 13,
        redundancy: Redundancy::Three,
    };
    let wrote_invalid = serialize_repair_record(
        Mode::Direct,
        Form::English,
        invalid_layout,
        repaired.as_str(),
    )
    .is_ok();
    println!("invalid layout serialized: {wrote_invalid}");
    pass &= !wrote_invalid;
    Ok(if pass {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
