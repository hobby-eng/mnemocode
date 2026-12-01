//! Small secret buffers kept, wiped, for the next owner of their room. A search makes owners for
//! each candidate it weighs, and pages of their own made and given back every time (a mapping of
//! the kernel's secret memory, its descriptor and its guard pages) cost many times the work
//! itself. Each thread keeps a few locked buffers of a page or less, and gives them back where a
//! new buffer finds the lock budget spent ([`clear`]); WebAssembly, whose buffers lie on the heap,
//! keeps none.

use std::any::{Any, TypeId};
use std::cell::RefCell;

/// The most bytes a kept buffer holds: one page.
const MOST_BYTES: usize = 4096;
/// The most buffers a thread keeps, whose pages stay locked while kept: 64 KiB, the lock budget
/// of a kernel before 5.16.
const MOST_KEPT: usize = 16;

/// A buffer kept, by its type and its room.
struct Kept {
    kind: TypeId,
    capacity: usize,
    buffer: Box<dyn Any>,
}

thread_local! {
    static KEPT: RefCell<Vec<Kept>> = const { RefCell::new(Vec::new()) };
}

/// A kept buffer of type `B` with room for `capacity` values, if this thread keeps one.
pub(super) fn take<B: 'static>(capacity: usize) -> Option<B> {
    if cfg!(target_arch = "wasm32") {
        return None;
    }
    KEPT.try_with(|kept| {
        let mut kept = kept.try_borrow_mut().ok()?;
        let at = kept
            .iter()
            .position(|one| one.kind == TypeId::of::<B>() && one.capacity == capacity)?;
        kept.swap_remove(at)
            .buffer
            .downcast::<B>()
            .ok()
            .map(|buffer| *buffer)
    })
    .ok()
    .flatten()
}

/// A new buffer from `make`: where the system did not lock it (`locked` says no) while this
/// thread keeps buffers, whose pages hold part of the lock budget, those are given back and `make`
/// is asked once more.
pub(super) fn fresh<B, E>(
    make: impl Fn() -> Result<B, E>,
    locked: impl Fn(&B) -> bool,
) -> Result<B, E> {
    let buffer = make()?;
    if !locked(&buffer) && clear() {
        drop(buffer);
        return make();
    }
    Ok(buffer)
}

/// Gives back every buffer this thread keeps, as their drops give pages back; whether there were
/// any.
pub(super) fn clear() -> bool {
    let kept = KEPT
        .try_with(|kept| {
            kept.try_borrow_mut()
                .map(|mut kept| std::mem::take(&mut *kept))
        })
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    !kept.is_empty()
}

/// Keeps `buffer`, which the caller wiped and the system locked, with room for `capacity` values
/// in `bytes` bytes, for the next owner of that room; a larger one, or one past the most kept, is
/// dropped as any is.
pub(super) fn give<B: 'static>(buffer: B, capacity: usize, bytes: usize) {
    if cfg!(target_arch = "wasm32") || bytes == 0 || bytes > MOST_BYTES {
        return;
    }
    let mut buffer = Some(buffer);
    // A thread that ends drops what it kept, and what is given then is dropped here.
    let _kept = KEPT.try_with(|kept| {
        if let Ok(mut kept) = kept.try_borrow_mut()
            && kept.len() < MOST_KEPT
            && let Some(buffer) = buffer.take()
        {
            kept.push(Kept {
                kind: TypeId::of::<B>(),
                capacity,
                buffer: Box::new(buffer),
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A buffer given back comes again for its room and type only, and a store keeps no more than
    /// its most.
    #[test]
    fn a_buffer_comes_again_for_its_room_and_type_only() {
        give(vec![0_u8; 0], 7, 7);
        assert_eq!(take::<Vec<u8>>(7), Some(Vec::new()));
        assert_eq!(take::<Vec<u8>>(7), None);
        give(vec![0_u8; 0], 7, 7);
        assert_eq!(take::<Vec<u16>>(7), None);
        assert_eq!(take::<Vec<u8>>(8), None);
        assert_eq!(take::<Vec<u8>>(7), Some(Vec::new()));
        give(vec![0_u8; 0], 9, MOST_BYTES + 1);
        assert_eq!(take::<Vec<u8>>(9), None);
        for _ in 0..MOST_KEPT + 4 {
            give(vec![0_u8; 0], 5, 5);
        }
        let mut taken = 0;
        while take::<Vec<u8>>(5).is_some() {
            taken += 1;
        }
        assert_eq!(taken, MOST_KEPT);
    }

    /// A buffer the system did not lock, made while buffers are kept, gives them back and is made
    /// again; with none kept it is taken as it is.
    #[test]
    fn an_unlocked_buffer_gives_the_kept_ones_back_and_is_made_again() {
        give(vec![0_u8; 0], 3, 3);
        let made = std::cell::Cell::new(0);
        let make = || {
            made.set(made.get() + 1);
            Ok::<_, ()>(made.get())
        };
        assert_eq!(fresh(make, |&count| count > 1), Ok(2));
        assert_eq!(take::<Vec<u8>>(3), None);
        assert_eq!(fresh(make, |_| false), Ok(3));
    }

    /// A clear gives every kept buffer back and says whether there was one.
    #[test]
    fn a_clear_gives_every_kept_buffer_back() {
        assert!(!clear());
        give(vec![1_u8; 3], 3, 3);
        give(vec![2_u16; 3], 3, 6);
        assert!(clear());
        assert_eq!(take::<Vec<u8>>(3), None);
        assert_eq!(take::<Vec<u16>>(3), None);
        assert!(!clear());
    }
}
