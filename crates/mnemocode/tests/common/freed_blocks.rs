//! The global allocator of the tests that look for secrets left in freed memory. It looks at each
//! block of bytes, `u16`, `u32` or `usize` values that is freed while a library path runs, before it
//! gives the block back to the system's: the memory is still the allocator's. It looks for the first
//! values of the mark in order anywhere in the block, so that the smaller blocks a growing vector
//! leaves behind are found too. A copy left unwiped on purpose is found: the positive control. Each
//! byte is read by the processor through `asm!`, not by Rust: a block may hold bytes that a typed
//! write left uninitialized, such as the padding of a value of the same alignment, which no Rust
//! read may take, and the instruction gives a defined byte whatever the memory held. The tests run
//! where that instruction is written: x86-64 and ARM64, little-endian (AUD-015-BLD004, AUD-017
//! review).

#![allow(unsafe_code, reason = "the tests' allocator reads the blocks it frees")]
#![allow(dead_code, reason = "each test program uses its own part")]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// The words of the phrase looked for, and the most values of a mark.
pub(crate) const WORDS: usize = 12;
/// The first values of a mark of numbers that a block must hold in order to count.
const PREFIX: usize = 4;
/// The largest block looked at: far above any copy of a phrase's values.
const MOST_BYTES: usize = 4096;

/// The values looked for, in their order.
static MARK: [AtomicUsize; WORDS] = [const { AtomicUsize::new(0) }; WORDS];
/// How many of them a block must hold: [`PREFIX`], or a text mark's length.
static LENGTH: AtomicUsize = AtomicUsize::new(PREFIX);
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
    let length = LENGTH.load(Ordering::SeqCst);
    count >= length
        && (0..=count - length).any(|start| {
            (0..length).all(|step| {
                usize::try_from(value(start + step))
                    .is_ok_and(|found| found == MARK[step].load(Ordering::SeqCst))
            })
        })
}

/// The system's allocator, looking at the blocks of bytes, `u16`, `u32` or `usize` values it frees.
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
            // Limbs of a long number are looked at as bytes: a mark may begin anywhere in one.
            1 | 4 => Some(1),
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

/// How many freed blocks held the mark while `work` ran.
pub(crate) fn found_during(work: impl FnOnce()) -> usize {
    FOUND.store(0, Ordering::SeqCst);
    WATCHING.store(true, Ordering::SeqCst);
    work();
    WATCHING.store(false, Ordering::SeqCst);
    FOUND.load(Ordering::SeqCst)
}

/// How many freed blocks were looked at.
pub(crate) fn looked() -> usize {
    LOOKED.load(Ordering::SeqCst)
}

/// Sets the mark to `values`, in their order.
pub(crate) fn mark(values: &[usize]) {
    for (mark, &value) in MARK.iter().zip(values) {
        mark.store(value, Ordering::SeqCst);
    }
    LENGTH.store(PREFIX, Ordering::SeqCst);
}

/// Sets the mark to the first bytes of `unit`, as text, and leaves a copy as a control.
pub(crate) fn mark_text(unit: &str) {
    mark_bytes(unit.as_bytes());
}

/// Sets the mark to the first bytes of `unit` and leaves a copy as a control.
pub(crate) fn mark_bytes(unit: &[u8]) {
    for (mark, &byte) in MARK.iter().zip(unit) {
        mark.store(usize::from(byte), Ordering::SeqCst);
    }
    LENGTH.store(unit.len().min(WORDS), Ordering::SeqCst);
    let left = unit.to_owned();
    assert_eq!(found_during(|| drop(std::hint::black_box(left))), 1);
}
