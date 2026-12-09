//! AUD-014's probe (AUD-013-SEC006, LIB-SEC-01): counts the blocks each reader of the library frees
//! that still hold a mark of what it read, on public input made before and never freed, its results
//! wiped. A control frees a mark unwiped. Exit 0 when no case counts and the control does. A freed
//! block is searched with C's memmem: Rust reads none of its bytes, as padding it leaves undefined.

#![allow(
    unsafe_code,
    reason = "a global allocator, which looks into each block it frees, is unsafe to write"
)]
#![expect(
    clippy::unwrap_used,
    reason = "a measurement on public input: a reader that refuses it is the probe's own failure"
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};

use mnemocode::backup::re_encoding::last_word_index;
use mnemocode::bip39::phrase::Phrase;
use mnemocode::bip39::table::english;
use mnemocode::forms::Form;
use mnemocode::forms::colors::{colors_to_unicode, indexes_to_colors, unicode_to_colors};
use mnemocode::modes::Mode;
use mnemocode::recovery::marked::MissingCodes;
use mnemocode::recovery::places::WordSearch;
use mnemocode::self_check::vectors::{PUBLIC_MNEMONIC, PUBLIC_UNICODE_CODES};
use mnemocode::sskr::forms::byteword_units;
use zeroize::Zeroize;

const MOST_MARK: usize = 64;
static COUNTING: AtomicBool = AtomicBool::new(false);
static HITS: AtomicUsize = AtomicUsize::new(0);
static MARK_LENGTH: AtomicUsize = AtomicUsize::new(0);
static MARK: [AtomicU8; MOST_MARK] = [const { AtomicU8::new(0) }; MOST_MARK];

struct Probe;

// SAFETY: every call goes to the system's allocator with its own layout; dealloc only has the block
// it is given searched before passing it on.
unsafe impl GlobalAlloc for Probe {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's layout, passed on as it came; zeroed, so that a block holds no mark
        // left by an earlier one.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        if COUNTING.load(Ordering::SeqCst) && holds_mark(block, layout.size()) {
            HITS.fetch_add(1, Ordering::SeqCst);
        }
        // SAFETY: a block the system's allocator made with this layout, freed once.
        unsafe { System.dealloc(block, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Probe = Probe;

unsafe extern "C" {
    /// The C library's search for `needle` in `haystack`, which reads both as unsigned char.
    fn memmem(
        haystack: *const std::ffi::c_void,
        haystack_length: usize,
        needle: *const std::ffi::c_void,
        needle_length: usize,
    ) -> *mut std::ffi::c_void;
}

/// Whether the `size` bytes at `block` hold the mark, searched without allocating.
fn holds_mark(block: *const u8, size: usize) -> bool {
    let length = MARK_LENGTH.load(Ordering::SeqCst);
    if length == 0 || size < length {
        return false;
    }
    let mut mark = [0_u8; MOST_MARK];
    for (byte, slot) in mark.iter_mut().zip(&MARK) {
        *byte = slot.load(Ordering::SeqCst);
    }
    // SAFETY: the block, being freed, is still this allocator's for its `size` bytes, and the mark
    // holds `length` of its own. memmem reads them as unsigned char, which in C has a value for a
    // byte never written, so the padding Rust leaves undefined is read without undefined behaviour.
    let found = unsafe { memmem(block.cast(), size, mark.as_ptr().cast(), length) };
    !found.is_null()
}

/// The blocks that `case` frees holding `mark`.
fn count(mark: &[u8], case: impl FnOnce()) -> usize {
    assert!(mark.len() <= MOST_MARK);
    for (slot, byte) in MARK.iter().zip(mark) {
        slot.store(*byte, Ordering::SeqCst);
    }
    MARK_LENGTH.store(mark.len(), Ordering::SeqCst);
    HITS.store(0, Ordering::SeqCst);
    COUNTING.store(true, Ordering::SeqCst);
    case();
    COUNTING.store(false, Ordering::SeqCst);
    MARK_LENGTH.store(0, Ordering::SeqCst);
    HITS.load(Ordering::SeqCst)
}

/// A case: its name, the mark of what it reads, and the reading.
type Case<'a> = (&'a str, &'a [u8], Box<dyn FnOnce()>);

/// `text` kept for the life of the probe, never freed.
fn kept(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn main() -> ExitCode {
    // The public phrase: abandon eleven times, then about (word 3).
    let indexes: Vec<u16> = [0; 11].into_iter().chain([3]).collect();
    let colors = indexes_to_colors(&indexes).unwrap();
    let typed_colors = kept(colors.join(" "));
    let unspaced = kept(format!("{}{}", colors[0], colors[1]));
    let mut unicode = colors_to_unicode(&colors).unwrap();
    unicode.replace_range(unicode.len() - 8.., "F8FFF8FF");
    let bad_unicode = kept(unicode);
    let first_color = kept(colors[0].clone());
    let unicode_apart = kept(PUBLIC_UNICODE_CODES.join(" "));
    // Twenty-four words, the 3rd to the 8th of indexes 1001 to 1006; the 5th and 6th, 1003 and 1004,
    // as a host keeps two indexes side by side.
    let mut chosen = [0_usize; 24];
    for (place, index) in (2..8).zip(1001..) {
        chosen[place] = index;
    }
    let long = kept(
        chosen
            .iter()
            .map(|&index| english()[index])
            .collect::<Vec<_>>()
            .join(" "),
    );
    let side_by_side: Vec<u8> = [1003_usize, 1004]
        .iter()
        .flat_map(|index| index.to_le_bytes())
        .collect();
    // A word unknown at place 6; and one missing, eleven words; the last word typed in capitals.
    let unknown = kept(format!(
        "{} ? {} about",
        ["abandon"; 5].join(" "),
        ["abandon"; 5].join(" ")
    ));
    let missing = kept(format!("{} about", ["abandon"; 10].join(" ")));
    // The colours with the first unread, marked by the second's digits; the Color Unicode codes
    // apart with the first unread, marked by the third.
    let second_digits = kept(colors[1].trim_start_matches('#').to_owned());
    let marked_colors = kept(format!("? {}", colors[1..].join(" ")));
    let codes: Vec<String> = colors_to_unicode(&colors)
        .unwrap()
        .as_bytes()
        .chunks(4)
        .map(|code| String::from_utf8_lossy(code).into_owned())
        .collect();
    let third_code = kept(codes[2].clone());
    let marked_codes = kept(format!("? {}", codes[1..].join(" ")));

    let cases: [Case<'_>; 12] = [
        (
            "Form::Colors.read, colours with # and spaces",
            unspaced.as_bytes(),
            Box::new(move || Form::Colors.read(typed_colors).unwrap().zeroize()),
        ),
        (
            "Form::Unicode.read, codes apart",
            b"7684",
            Box::new(move || Form::Unicode.read(unicode_apart).unwrap().zeroize()),
        ),
        (
            "Form::English.leading_codes, 12 words",
            b"abandon abandon ab",
            Box::new(|| Form::English.leading_codes(PUBLIC_MNEMONIC, 12).zeroize()),
        ),
        (
            "Phrase::parse",
            b"abandon",
            Box::new(|| drop(Phrase::parse(PUBLIC_MNEMONIC).unwrap())),
        ),
        (
            "Form::English.read, 24 words",
            &side_by_side,
            Box::new(move || Form::English.read(long).unwrap().zeroize()),
        ),
        (
            "unicode_to_colors, a last pair above #FFFFFF",
            first_color.as_bytes(),
            Box::new(move || assert!(unicode_to_colors(bad_unicode).is_err())),
        ),
        (
            "WordSearch::unknown_words, a word unknown at place 6",
            b"about",
            Box::new(move || drop(WordSearch::unknown_words(unknown).unwrap())),
        ),
        (
            "WordSearch::missing_word, eleven words",
            b"about",
            Box::new(move || drop(WordSearch::missing_word(missing).unwrap())),
        ),
        (
            "last_word_index, in capitals",
            b"about",
            Box::new(|| assert_eq!(last_word_index("ABOUT").unwrap(), 3)),
        ),
        (
            "byteword_units, four Bytewords",
            b"able acid",
            Box::new(|| byteword_units("ABLE ACID ALSO APEX").zeroize()),
        ),
        (
            "MissingCodes::read, colours with the first unread",
            second_digits.as_bytes(),
            Box::new(move || {
                drop(MissingCodes::read(marked_colors, Form::Colors, Mode::Direct).unwrap())
            }),
        ),
        (
            "MissingCodes::read, Color Unicode codes with the first unread",
            third_code.as_bytes(),
            Box::new(move || {
                drop(MissingCodes::read(marked_codes, Form::ColorsUnicode, Mode::Direct).unwrap());
            }),
        ),
    ];
    let mut failed = false;
    for (name, mark, case) in cases {
        let hits = count(mark, case);
        println!("{hits:>3}  {name}");
        failed |= hits != 0;
    }
    // The control: a copy of a mark freed unwiped is counted.
    let control = count(b"abandon abandon ab", || {
        drop(std::hint::black_box(PUBLIC_MNEMONIC.to_owned()))
    });
    println!("{control:>3}  control: a copy freed unwiped");
    failed |= control == 0;
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
