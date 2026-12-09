//! The repair words (docs/design/architect/adr/0013-repair-words.md). The first bytes choose the mode,
//! the words and the repair words; then any codes, a place unreadable where its high bit is set,
//! are read without a panic, and what comes back is a phrase's words. The same bytes as a phrase's
//! words, written with their repair words and read back untouched, give the words again.
#![no_main]
#![expect(
    clippy::disallowed_types,
    reason = "libfuzzer-sys's fuzz_target! opens its crash file with std::fs::File, not the CLI"
)]

use libfuzzer_sys::fuzz_target;
use mnemocode::modes::Mode;
use mnemocode::repair::{Redundancy, read, repair_words};

const WORDS: [usize; 5] = [12, 15, 18, 21, 24];

fuzz_target!(|data: &[u8]| {
    let [choice, rest @ ..] = data else {
        return;
    };
    let mode = if choice & 1 == 0 { Mode::Direct } else { Mode::Seedshift };
    let redundancy = if choice & 2 == 0 { Redundancy::Three } else { Redundancy::Six };
    let words = WORDS[usize::from(choice >> 2) % WORDS.len()];
    let symbols: Vec<u16> = rest
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_be_bytes(*pair))
        .collect();
    let places: Vec<Option<u16>> = symbols
        .iter()
        .map(|symbol| (symbol & 0x8000 == 0).then_some(symbol & 0x7FF))
        .collect();
    if let Ok(repaired) = read(&places, mode, words, redundancy) {
        assert_eq!(repaired.stored.len(), words);
        assert!(repaired.stored.iter().all(|index| *index < 2048));
    }
    if symbols.len() >= words {
        let stored: Vec<u16> = symbols[..words].iter().map(|symbol| symbol & 0x7FF).collect();
        let repair = repair_words(&stored, mode, redundancy).unwrap();
        let all: Vec<Option<u16>> = stored.iter().chain(repair.iter()).map(|index| Some(*index)).collect();
        let read = read(&all, mode, words, redundancy).unwrap();
        assert_eq!(&read.stored[..], &stored[..]);
        assert!(read.replaced.is_empty() && read.filled.is_empty());
    }
});
