//! The repair words of the library (`repair`) against vectors/repair-words-v1.json, the vectors of
//! the design agreed with Codex, entry for entry, and the cases the file names.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]

mod common;

use mnemocode::modes::Mode;
use mnemocode::repair::{Redundancy, RepairError, read, repair_words};
use serde_json::Value;

const FILE: &str = include_str!("../../../vectors/repair-words-v1.json");

/// The word indexes of a list of hexadecimal numbers.
fn indexes(list: &Value) -> Vec<u16> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|hex| u16::from_str_radix(hex.as_str().unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn every_vector_of_the_file_is_what_the_library_writes() {
    let file: Value = serde_json::from_str(FILE).unwrap();
    let vectors = common::vectors_of(&file, 5);
    for vector in vectors {
        let stored = indexes(&vector["stored"]);
        for (key, mode) in [("direct", Mode::Direct), ("seedshift", Mode::Seedshift)] {
            if vector[key].is_null() {
                continue;
            }
            let expected = indexes(&vector[key]);
            assert_eq!(
                &*repair_words(&stored, mode, Redundancy::Six).unwrap(),
                expected
            );
            assert_eq!(
                &*repair_words(&stored, mode, Redundancy::Three).unwrap(),
                &expected[..3]
            );
            // Read back whole, each list gives its own phrase.
            let places: Vec<Option<u16>> =
                stored.iter().chain(&expected).copied().map(Some).collect();
            let repaired = read(&places, mode, stored.len(), Redundancy::Six).unwrap();
            assert_eq!(&*repaired.stored, stored.as_slice());
            assert!(repaired.replaced.is_empty() && repaired.filled.is_empty());
        }
    }
}

#[test]
fn the_cases_of_the_file_hold() {
    let file: Value = serde_json::from_str(FILE).unwrap();
    let first = &file["vectors"][0];
    let stored = indexes(&first["stored"]);
    let direct = indexes(&first["direct"]);
    let mut damaged: Vec<Option<u16>> = stored
        .iter()
        .chain(&direct[..3])
        .copied()
        .map(Some)
        .collect();
    damaged[2] = Some(0x155);
    damaged[13] = None;
    let repaired = read(&damaged, Mode::Direct, 12, Redundancy::Three).unwrap();
    assert_eq!((repaired.replaced, repaired.filled), (vec![2], vec![13]));
    // The repair word that could not be read is rebuilt as the file has it.
    assert_eq!(&*repaired.filled_codes, &[0x532]);
    assert_eq!(&*repaired.stored, stored.as_slice());
    let seedshift = indexes(&first["seedshift"]);
    let written: Vec<Option<u16>> = stored
        .iter()
        .chain(&seedshift[..3])
        .copied()
        .map(Some)
        .collect();
    assert!(matches!(
        read(&written, Mode::Direct, 12, Redundancy::Three),
        Err(RepairError::OtherMode {
            mode: Mode::Seedshift,
            ..
        })
    ));
}
