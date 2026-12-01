//! Typed secrets: a fixed number of values in secret-protection-core's `SecretVec`, pages of
//! their own that it locks, keeps out of core dumps and child processes where the system allows,
//! on Linux in the kernel's secret memory where it gives it, and wipes with each value.

use std::ops::{Deref, DerefMut};
use zeroize::Zeroize;

/// Values that are secret, such as dates or word numbers, at most as many as the room made for
/// them: the room never grows and never moves. Each value is wiped and dropped in place; then a
/// room of a page or less is kept for the next owner of its size (pool.rs), any other given back.
/// Values a value owns elsewhere, as a `String`'s bytes, need a protected owner of their own.
/// `Debug` never shows the values.
pub struct SecretVec<T: Zeroize + 'static>(Option<secret_protection_core::SecretVec<T>>);

impl<T: Zeroize + 'static> SecretVec<T> {
    /// The values of `values`, moved into pages of their own with room for as many as the vector
    /// had, its spare room included; the vector's allocation is wiped before it is freed. How the
    /// caller made the values is its own.
    pub fn new(mut values: Vec<T>) -> Self {
        let mut kept = Self::with_capacity(values.capacity());
        for value in values.drain(..) {
            // The room holds every value; a refused one would be wiped by the push itself.
            let _held = kept.push(value).is_ok();
        }
        values.zeroize();
        kept
    }

    /// Room for `capacity` values, made and locked before any is put in, or a room of that size
    /// an earlier owner left, wiped; a lock the system refuses is recorded for the lock warning.
    pub fn with_capacity(capacity: usize) -> Self {
        let values =
            super::pool::take(capacity, |values: &secret_protection_core::SecretVec<T>| {
                values.is_locked()
            })
            .unwrap_or_else(|| {
                let new = || {
                    Ok::<_, std::convert::Infallible>(
                        secret_protection_core::SecretVec::with_capacity(capacity),
                    )
                };
                let Ok(values) =
                    super::pool::fresh(new, |values| capacity == 0 || values.is_locked());
                values
            });
        if capacity > 0 && !values.is_locked() {
            super::pages::record_refusal();
        }
        Self(Some(values))
    }

    /// Appends `value` within the room; a value refused for want of room is wiped.
    pub fn push(&mut self, value: T) -> Result<(), super::CapacityExceeded> {
        match &mut self.0 {
            Some(values) => values.push(value).map_err(|_| super::CapacityExceeded),
            None => Err(super::CapacityExceeded),
        }
    }

    /// Wipes and drops the values after the first `len`, keeping the room.
    pub fn truncate(&mut self, len: usize) {
        if let Some(values) = &mut self.0 {
            values.truncate(len);
        }
    }

    /// How many values the room holds.
    pub fn capacity(&self) -> usize {
        self.0.as_ref().map_or(0, |values| values.capacity())
    }

    /// Whether the system keeps the values' pages out of swap.
    pub fn is_locked(&self) -> bool {
        self.0.as_ref().is_some_and(|values| values.is_locked())
    }
}

impl<T: Zeroize + 'static> Drop for SecretVec<T> {
    /// Each value wiped and dropped; then a locked room of a page or less of plain values kept for
    /// the next owner of its size, any other given back, its pages wiped whole.
    fn drop(&mut self) {
        if let Some(mut values) = self.0.take() {
            values.truncate(0);
            if plain::<T>() && values.is_locked() {
                let capacity = values.capacity();
                let bytes = capacity.saturating_mul(size_of::<T>());
                super::pool::give(values, capacity, bytes);
            }
        }
    }
}

/// Whether a room of `T` holds nothing but the values' own bytes, all of which a wipe of the
/// values clears: no padding, and no pointer to memory of their own. Only such a room is kept,
/// wiped, for the next owner of its size, which would see the rest.
fn plain<T: 'static>() -> bool {
    use std::any::TypeId;
    [
        TypeId::of::<u8>(),
        TypeId::of::<u16>(),
        TypeId::of::<usize>(),
    ]
    .contains(&TypeId::of::<T>())
}

impl<T: Zeroize + Clone + 'static> Clone for SecretVec<T> {
    /// A copy with room for exactly its values.
    fn clone(&self) -> Self {
        let mut copy = Self::with_capacity(self.len());
        for value in self.iter() {
            let _held = copy.push(value.clone()).is_ok();
        }
        copy
    }
}

impl<T: Zeroize + PartialEq + 'static> PartialEq for SecretVec<T> {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl<T: Zeroize + Eq + 'static> Eq for SecretVec<T> {}

impl<T: Zeroize + 'static> Deref for SecretVec<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        self.0.as_deref().unwrap_or_default()
    }
}

impl<T: Zeroize + 'static> DerefMut for SecretVec<T> {
    fn deref_mut(&mut self) -> &mut [T] {
        self.0.as_deref_mut().unwrap_or_default()
    }
}

impl<T: Zeroize + 'static> std::fmt::Debug for SecretVec<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        super::redacted(f, "Secret values")
    }
}

/// Aligned word-index owners use the same typed storage as other small secrets.
pub(crate) type SecretU16s = SecretVec<u16>;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn word_owners_keep_values_alignment_spare_capacity_and_independent_clones() {
        let mut values = Vec::with_capacity(2_048);
        values.extend([0, 102, 2_047]);
        let owner = SecretU16s::new(values);
        let mut cloned = owner.clone();
        assert_eq!(&*owner, &*cloned);
        cloned[1] = 7;
        assert_eq!(owner[1], 102);
        assert_eq!(cloned[1], 7);
        assert_eq!(owner.capacity(), 2_048);
        // Locked, or the refusal recorded; tests/lock_probe.rs checks the lock alone.
        assert!(owner.is_locked() || super::super::any_lock_refused());
        assert!(cloned.is_locked() || super::super::any_lock_refused());
        drop(owner);
        assert_eq!(&*cloned, &[0, 7, 2_047]);
    }
    #[test]
    fn a_fixed_owner_wipes_rejected_and_retained_values_and_redacts_debug() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        struct Observed(u32, Arc<AtomicUsize>);
        impl Zeroize for Observed {
            fn zeroize(&mut self) {
                self.0.zeroize();
                assert_eq!(self.0, 0);
                self.1.fetch_add(1, Ordering::Relaxed);
            }
        }
        let retired = Arc::new(AtomicUsize::new(0));
        let mut owner = SecretVec::with_capacity(1);
        owner.push(Observed(0x24, retired.clone())).unwrap();
        assert!(owner.push(Observed(0x42, retired.clone())).is_err());
        assert_eq!(retired.load(Ordering::Relaxed), 1);
        assert_eq!(format!("{owner:?}"), "[Secret values: redacted]");
        assert_eq!(owner.len(), 1);
        drop(owner);
        assert_eq!(retired.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn truncating_wipes_removed_elements_before_drop_and_keeps_the_allocation() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        struct Observed(u8, Arc<AtomicUsize>);
        impl Zeroize for Observed {
            fn zeroize(&mut self) {
                self.0.zeroize();
                self.1.fetch_add(1, Ordering::Relaxed);
            }
        }
        impl Drop for Observed {
            fn drop(&mut self) {
                assert_eq!(self.0, 0);
            }
        }
        let wiped = Arc::new(AtomicUsize::new(0));
        let mut values = SecretVec::with_capacity(3);
        for value in [1, 2, 3] {
            values.push(Observed(value, wiped.clone())).unwrap();
        }
        let pointer = values.as_ptr();
        values.truncate(1);
        assert_eq!(wiped.load(Ordering::Relaxed), 2);
        assert_eq!(values.as_ptr(), pointer);
        assert_eq!(values[0].0, 1);
        values.truncate(9);
        assert_eq!(values.len(), 1);
        drop(values);
        assert_eq!(wiped.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn empty_and_all_dictionary_word_sets_remain_supported() {
        assert!(SecretU16s::new(Vec::new()).is_empty());
        let owner = SecretU16s::new((0..2_048).collect());
        assert_eq!(owner.len(), 2_048);
        assert_eq!(owner[2_047], 2_047);
    }

    /// Only a locked room of plain values goes to the next owner: one of values with a tag left
    /// as it was never does.
    #[test]
    fn only_a_locked_room_of_plain_values_is_kept() {
        use super::super::pool;
        use secret_protection_core::SecretVec as Room;
        drop(SecretVec::new(vec![Some(7_u16)]));
        assert!(pool::take::<Room<Option<u16>>>(1, |_| true).is_none());
        let words = SecretVec::new(vec![7_u16]);
        let locked = words.is_locked();
        drop(words);
        assert_eq!(
            pool::take::<Room<u16>>(1, Room::is_locked).is_some(),
            locked
        );
    }
}
