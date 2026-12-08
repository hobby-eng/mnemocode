//! The library's working copies of word indexes, as wide as `usize` or as `u16`, of the shifts
//! the dates give, of the years of a date pattern, of the dates a search walks and of the words a
//! place allows are wiped where they end, also in a host that does not register the zeroing
//! allocator (CORE-24, AUD-013-SEC006, AUD-017-SEC004, AUD-018-SEC004).
//!
//! Its reach is narrow: the paths named here, with the values marked; blocks of `u16` or `usize`
//! alignment up to 4,096 bytes only, so not text, nor bytes such as a pattern's months and days;
//! nothing on the stack or in registers; and nothing that third-party code keeps. A path that
//! passes is not shown to leave no copy elsewhere.
//!
//! This test's global allocator looks at each block of `u16` or `usize` values that is freed
//! while a library path runs, before it gives the block back to the system's: the memory is still
//! the allocator's. It looks for the first values of the mark in order anywhere in the block, so
//! that the smaller blocks a growing vector leaves behind are found too. A copy left unwiped on
//! purpose is found: the positive control. Each byte is read by the processor through `asm!`, not
//! by Rust: a block may hold bytes that a typed write left uninitialized, such as the padding of a
//! value of the same alignment, which no Rust read may take, and the instruction gives a defined
//! byte whatever the memory held. The test runs where that instruction is written: x86-64 and
//! ARM64, little-endian (AUD-015-BLD004, AUD-017 review).

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#![cfg(target_endian = "little")]
#![allow(unsafe_code, reason = "the test's allocator reads the blocks it frees")]

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use common::CountingRandom;
use mnemocode::bip39::phrase::Phrase;
use mnemocode::bip39::table::english;
use mnemocode::dates::answer::DatesAnswer;
use mnemocode::dates::{Date, derive_shifts, parse_date_pattern};
use mnemocode::modes::Mode;
use mnemocode::modes::seedshift::{self, Indexes};
use mnemocode::recovery::date_search::decoding_sample;
use mnemocode::recovery::places::word_place_of;
use mnemocode::sskr::split::split_backup;

/// The words of the phrase looked for.
const WORDS: usize = 12;
/// The first values of the mark that a block must hold in order to count.
const PREFIX: usize = 4;
/// The largest block looked at: far above any copy of a phrase's values.
const MOST_BYTES: usize = 4096;

/// The values looked for, in their order.
static MARK: [AtomicUsize; WORDS] = [const { AtomicUsize::new(0) }; WORDS];
/// Whether freed blocks are looked at now.
static WATCHING: AtomicBool = AtomicBool::new(false);
/// The blocks looked at, and those that held the mark.
static LOOKED: AtomicUsize = AtomicUsize::new(0);
static FOUND: AtomicUsize = AtomicUsize::new(0);

/// The byte at `at`, read by the processor: defined whatever the memory holds.
///
/// # Safety
///
/// `at` lies in a block the caller owns.
#[cfg(target_arch = "x86_64")]
unsafe fn frozen(at: *const u8) -> u8 {
    let byte: u8;
    // SAFETY: one byte loaded from memory the caller owns; nothing else is touched.
    unsafe {
        std::arch::asm!(
            "mov {byte}, byte ptr [{at}]",
            at = in(reg) at,
            byte = out(reg_byte) byte,
            options(nostack, readonly, preserves_flags)
        );
    }
    byte
}

/// The byte at `at`, read by the processor: defined whatever the memory holds.
///
/// # Safety
///
/// `at` lies in a block the caller owns.
#[cfg(target_arch = "aarch64")]
unsafe fn frozen(at: *const u8) -> u8 {
    let byte: u32;
    // SAFETY: one byte loaded from memory the caller owns; nothing else is touched.
    unsafe {
        std::arch::asm!(
            "ldrb {byte:w}, [{at}]",
            at = in(reg) at,
            byte = out(reg) byte,
            options(nostack, readonly, preserves_flags)
        );
    }
    byte.to_le_bytes()[0]
}

/// Whether the block at `block`, of `size` bytes, read as values of `width` bytes, holds the
/// mark's first values in their order.
///
/// # Safety
///
/// The block is the caller's, `size` bytes long.
unsafe fn holds_mark(block: *const u8, size: usize, width: usize) -> bool {
    let value = |index: usize| {
        let mut bytes = [0_u8; 8];
        for (offset, byte) in bytes.iter_mut().take(width).enumerate() {
            // SAFETY: inside the block, which the caller owns.
            *byte = unsafe { frozen(block.add(index * width + offset)) };
        }
        u64::from_le_bytes(bytes)
    };
    let count = size / width;
    count >= PREFIX
        && (0..=count - PREFIX).any(|start| {
            (0..PREFIX).all(|step| {
                usize::try_from(value(start + step))
                    .is_ok_and(|found| found == MARK[step].load(Ordering::SeqCst))
            })
        })
}

/// The system's allocator, looking at the blocks of `u16` or `usize` values it frees.
struct Probe;

// SAFETY: every call goes to the system's allocator with the layout it was given; dealloc reads a
// block it still owns before it gives it back.
unsafe impl GlobalAlloc for Probe {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // Zeroed, so that no earlier block's values, such as the control's, are found in a new one.
        // SAFETY: the layout is the caller's, as alloc_zeroed takes it.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        let width = match layout.align() {
            2 => Some(2),
            align if align == align_of::<usize>() => Some(size_of::<usize>()),
            _ => None,
        };
        if let Some(width) = width
            && WATCHING.load(Ordering::SeqCst)
            && layout.size() <= MOST_BYTES
            && layout.size().is_multiple_of(width)
        {
            LOOKED.fetch_add(1, Ordering::SeqCst);
            // SAFETY: the block is still this allocator's, of the layout's size.
            if unsafe { holds_mark(block, layout.size(), width) } {
                FOUND.fetch_add(1, Ordering::SeqCst);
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

/// How many freed blocks held the mark while `work` ran.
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
    // Decoding gives the indexes back: the copies it makes on the way are wiped too.
    let shifted = Mode::Seedshift
        .encode(&phrase, &dates)
        .expect("encoded")
        .shifted;
    let decoded = || drop(Mode::Seedshift.undo(&shifted, &dates));
    assert_eq!(found_during(decoded), 0, "Seedshift decode");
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
    dates_of_patterns_and_words_of_places(&phrase);
    assert!(LOOKED.load(Ordering::SeqCst) > 1);
}

/// Sets the mark to `values`, in their order.
fn mark(values: &[usize]) {
    for (mark, &value) in MARK.iter().zip(values) {
        mark.store(value, Ordering::SeqCst);
    }
}

/// The years of a date pattern, the dates a search walks and the words a place allows, each with
/// a copy left as a control, on the way that ends well and on one refused part way
/// (AUD-018-SEC004). Run from the one test, as the mark is shared.
fn dates_of_patterns_and_words_of_places(phrase: &Phrase) {
    mark(&[2005, 2015, 2025, 2035]);
    let years: Vec<u16> = vec![2005, 2015, 2025, 2035];
    assert_eq!(found_during(|| drop(std::hint::black_box(years))), 1);
    let pattern = || drop(parse_date_pattern("??-??-20?5").expect("a pattern"));
    assert_eq!(found_during(pattern), 0, "a date pattern");
    // Refused once its parts are read: February has no day 31.
    let refused = || assert!(parse_date_pattern("31-02-20?5").is_err());
    assert_eq!(found_during(refused), 0, "a refused date pattern");
    // A date as u16 values: its year, then its month and its day.
    let january = |day: usize| 1 + (day << 8);
    mark(&[2005, january(1), 2005, january(2)]);
    let dates: Vec<Date> = (1..=4)
        .map(|day| Date::new(2005, 1, day).expect("a date"))
        .collect();
    assert_eq!(found_during(|| drop(std::hint::black_box(dates))), 1);
    let answer = DatesAnswer::parse("0?-01-2005 02-03-2004", Some(WORDS), true).expect("dates");
    let searched =
        || assert!(decoding_sample(Mode::Seedshift, &answer, WORDS).expect("a search") > 0);
    assert_eq!(found_during(searched), 0, "a date search");
    // The complete dates typed beside a pattern, as they are read.
    let month_and_day = |month: usize, day: usize| month + (day << 8);
    mark(&[2004, month_and_day(3, 2), 2007, month_and_day(6, 5)]);
    let typed = || {
        let line = "02-03-2004 05-06-2007 0?-01-2005";
        drop(DatesAnswer::parse(line, Some(WORDS), true).expect("dates"));
    };
    assert_eq!(found_during(typed), 0, "the typed dates");
    // The words of a place as typed, and refused at a later one.
    let indexes: Vec<usize> = (0..6)
        .map(|place| phrase.index(place).expect("a word"))
        .collect();
    mark(&indexes);
    let copy: Vec<u16> = indexes
        .iter()
        .map(|&index| u16::try_from(index).expect("a word index"))
        .collect();
    assert_eq!(found_during(|| drop(std::hint::black_box(copy))), 1);
    let typed: Vec<&str> = indexes.iter().map(|&index| english()[index]).collect();
    let alternatives = typed.join("|");
    let place = || drop(word_place_of(&alternatives, 1).expect("a place"));
    assert_eq!(found_during(place), 0, "a place's words");
    let unknown = format!("{alternatives}|notaword");
    let refused = || assert!(word_place_of(&unknown, 1).is_err());
    assert_eq!(found_during(refused), 0, "a refused place");
    // The words a prefix allows.
    let starting: Vec<usize> = (0..english().len())
        .filter(|&index| english()[index].starts_with("pr"))
        .collect();
    mark(&starting);
    let prefix = || drop(word_place_of("pr*", 1).expect("a prefix"));
    assert_eq!(found_during(prefix), 0, "a prefix's words");
}
