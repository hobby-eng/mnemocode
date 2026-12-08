//! The library's working copies of word indexes, as wide as `usize` or as `u16`, and of the shifts
//! the dates give, are wiped where they end, also in a host that does not register the zeroing
//! allocator (CORE-24, AUD-013-SEC006, AUD-017-SEC004).
//!
//! This test's global allocator gives every block zeroed, so that each byte of a block is
//! initialized before anything is written to it, and as a block of a copy's size is freed it reads
//! it as `usize` or `u16` values and looks for the values marked, in their order. A copy left
//! unwiped on purpose is found: the positive control. The read is defined for the blocks that hold
//! such values, as the copies looked for do; another value of the same size with padding between
//! its fields would make it undefined (AUD-015-BLD004).

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![allow(unsafe_code, reason = "the test's allocator reads the blocks it frees")]

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use common::CountingRandom;
use mnemocode::bip39::phrase::Phrase;
use mnemocode::dates::{Date, derive_shifts};
use mnemocode::modes::Mode;
use mnemocode::modes::seedshift::{self, Indexes};
use mnemocode::sskr::split::split_backup;

/// The words of the phrase looked for.
const WORDS: usize = 12;

/// The phrase's indexes, in their order.
static MARK: [AtomicUsize; WORDS] = [const { AtomicUsize::new(0) }; WORDS];
/// Whether freed blocks are looked at now.
static WATCHING: AtomicBool = AtomicBool::new(false);
/// The blocks of the copy's size looked at, and those that held the indexes.
static LOOKED: AtomicUsize = AtomicUsize::new(0);
static FOUND: AtomicUsize = AtomicUsize::new(0);

/// The system's allocator, every block zeroed, looking at the blocks of the copy's size it frees.
struct Probe;

// SAFETY: every call goes to the system's allocator with the layout it was given; dealloc reads a
// block it still owns before it gives it back.
unsafe impl GlobalAlloc for Probe {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the layout is the caller's, as alloc_zeroed takes it.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as above.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        let marked = |values: &mut dyn Iterator<Item = usize>| {
            LOOKED.fetch_add(1, Ordering::SeqCst);
            if values
                .zip(&MARK)
                .all(|(value, mark)| value == mark.load(Ordering::SeqCst))
            {
                FOUND.fetch_add(1, Ordering::SeqCst);
            }
        };
        if WATCHING.load(Ordering::SeqCst) {
            if layout == Layout::new::<[usize; WORDS]>() {
                // SAFETY: the block is live, aligned for usize and WORDS of them long; it was
                // given zeroed, so each of its bytes is initialized (see the module's note).
                let values = unsafe { std::slice::from_raw_parts(block.cast::<usize>(), WORDS) };
                marked(&mut values.iter().copied());
            } else if layout == Layout::new::<[u16; WORDS]>() {
                // SAFETY: as above, for u16.
                let values = unsafe { std::slice::from_raw_parts(block.cast::<u16>(), WORDS) };
                marked(&mut values.iter().map(|&value| usize::from(value)));
            }
        }
        // SAFETY: the block and its layout are those System gave.
        unsafe { System.dealloc(block, layout) }
    }
}

#[global_allocator]
static PROBE: Probe = Probe;

/// A library path to run while freed blocks are looked at.
type Work<'a> = Box<dyn FnOnce() + 'a>;

/// How many freed blocks held the phrase's indexes while `work` ran.
fn found_during(work: impl FnOnce()) -> usize {
    FOUND.store(0, Ordering::SeqCst);
    WATCHING.store(true, Ordering::SeqCst);
    work();
    WATCHING.store(false, Ordering::SeqCst);
    FOUND.load(Ordering::SeqCst)
}

#[test]
fn working_copies_of_word_indexes_are_wiped_where_they_end() {
    // The phrase of the counting entropy 00 01 … 0f, a public fixture: indexes far from zero.
    let entropy: Vec<u8> = (0..16).collect();
    let phrase = Phrase::of_entropy(&entropy).expect("the counting phrase");
    let wide: Vec<usize> = (0..WORDS)
        .map(|place| phrase.index(place).expect("a word"))
        .collect();
    for (mark, &index) in MARK.iter().zip(&wide) {
        mark.store(index, Ordering::SeqCst);
    }
    let narrow: Vec<u16> = wide
        .iter()
        .map(|&index| u16::try_from(index).expect("a word index"))
        .collect();
    // The positive control: a copy dropped without a wipe is found.
    let unwiped = found_during(|| {
        let copy: Vec<usize> = narrow.iter().map(|&index| usize::from(index)).collect();
        drop(std::hint::black_box(copy));
    });
    assert_eq!(unwiped, 1);
    // The one way every library path takes to widen the indexes, and the paths through it.
    let paths: [(&str, Work<'_>); 4] = [
        (
            "Phrase::of_word_numbers",
            Box::new(|| drop(Phrase::of_word_numbers(&narrow).expect("a phrase"))),
        ),
        (
            "Mode::check_codes",
            Box::new(|| {
                Mode::Seedshift
                    .check_codes(&Indexes::new(narrow.clone()))
                    .expect("codes that keep the checksum");
            }),
        ),
        (
            "Mode::undo",
            Box::new(|| drop(Mode::Direct.undo(&Indexes::new(narrow.clone()), &[]))),
        ),
        (
            "split_backup",
            Box::new(|| {
                drop(split_backup(
                    &phrase,
                    Mode::Direct,
                    &[],
                    2,
                    3,
                    &mut CountingRandom(0),
                ));
            }),
        ),
    ];
    for (path, work) in paths {
        assert_eq!(found_during(work), 0, "{path}");
    }
    // The indexes as u16 too: a copy left is found, the Seedshift's own are not (AUD-017-SEC004).
    let dates = [
        Date::new(2001, 1, 2).expect("a date"),
        Date::new(2026, 9, 23).expect("a date"),
    ];
    assert_eq!(
        found_during(|| drop(std::hint::black_box(narrow.clone()))),
        1
    );
    let masked = || {
        drop(Mode::Seedshift.encode(&phrase, &dates));
        drop(Mode::SeedshiftLegacy.encode(&phrase, &dates));
    };
    assert_eq!(found_during(masked), 0, "Seedshift indexes");
    // Refused after the indexes were copied, for more dates than the phrase takes: wiped too.
    let too_many: Vec<Date> = (1..=5)
        .map(|day| Date::new(2001, 1, day).expect("a date"))
        .collect();
    let refused = || assert!(seedshift::mask(&phrase, &too_many).is_err());
    assert_eq!(found_during(refused), 0, "a refused Seedshift");
    // The shifts the dates give, the same way.
    let shifts = [2001, 1, 2, 2026, 9, 23, 2001, 1, 2, 2026, 9, 23];
    for (mark, &shift) in MARK.iter().zip(&shifts) {
        mark.store(usize::from(shift), Ordering::SeqCst);
    }
    let left: Vec<u16> = shifts.to_vec();
    assert_eq!(found_during(|| drop(std::hint::black_box(left))), 1);
    assert_eq!(
        found_during(|| drop(derive_shifts(&dates, WORDS))),
        0,
        "derive_shifts"
    );
    assert_eq!(found_during(masked), 0, "Seedshift shifts");
    assert!(LOOKED.load(Ordering::SeqCst) > 1);
}
