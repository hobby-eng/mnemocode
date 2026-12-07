//! Secrets in memory (ADR 0003): owners that hold a secret in one buffer reserved at its final
//! size, locked where the system allows, never grown and wiped on drop; the zeroing allocator,
//! which wipes copies made by dependencies and the WebAssembly glue; and the stack scrub the
//! binding runs after each secret call. Owners have no `Display` and print `[<Label>: redacted]`.
//! Bytes, text and typed values lie in secret-protection-core's buffers, large ones included:
//! natively pages of their own, on Linux the kernel's secret memory where it gives it, else locked
//! pages where the lock budget allows, out of core dumps and child processes where the system
//! allows; in WebAssembly the heap, wiped. The zeroing allocator is that crate's too.

mod normalization;
mod pages;
mod pool;
mod storage;

use std::fmt;
use std::ops::{Deref, DerefMut};

use secret_protection_core::Secret;
use zeroize::{Zeroize, Zeroizing};

pub(crate) use storage::SecretU16s;
pub use storage::SecretVec;

pub(crate) use normalization::Nfkd;
pub use pages::any_lock_refused;
pub use secret_protection_core::ZeroingAllocator;

use crate::refusal::Refusal;

/// The bytes of the stack that [`scrub_stack`] overwrites. The `wasm` gate measures every
/// self-check row on each build and refuses one that reaches this size (ARCHITECTURE.md §6): on
/// 2026-12-07, with reed-solomon-core 0.4.0, the deepest went 72,808 bytes down; with 0.3.0 the
/// hidden QR reader went some 149 KiB down, where its clearing of 128 KiB below its frame ended.
pub const STACK_SCRUB_BYTES: usize = 256 * 1024;

/// A secret did not fit the buffer reserved for it: the reserved size was computed too small.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapacityExceeded;

impl fmt::Display for CapacityExceeded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("A secret did not fit the memory reserved for it.")
    }
}

impl std::error::Error for CapacityExceeded {}

impl Refusal for CapacityExceeded {
    fn code(&self) -> &'static str {
        "core.secret.capacity-exceeded"
    }
}

/// The system did not give the memory a secret needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoMemory;

impl fmt::Display for NoMemory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("The system did not give the memory this secret needs.")
    }
}

impl std::error::Error for NoMemory {}

/// Writes a secret into the buffer of a [`SecretBytes`] being built, never past its reserved size,
/// so that the buffer never moves and leaves no copy behind.
pub struct Filler<'a> {
    secret: &'a mut Secret,
}

impl Filler<'_> {
    /// Appends `bytes`; refused, with nothing appended, when they do not fit.
    pub fn extend(&mut self, bytes: &[u8]) -> Result<(), CapacityExceeded> {
        self.secret.push(bytes).map_err(|_| CapacityExceeded)
    }

    /// Appends one byte; refused when the buffer is full.
    pub fn push(&mut self, byte: u8) -> Result<(), CapacityExceeded> {
        self.extend(&[byte])
    }

    /// The bytes written so far, to read back while filling.
    pub fn written(&self) -> &[u8] {
        self.secret.as_bytes()
    }

    /// How many more bytes fit.
    pub fn remaining(&self) -> usize {
        self.secret.capacity() - self.secret.as_bytes().len()
    }
}

/// Where the bytes of a [`SecretBytes`] lie.
enum Store {
    /// secret-protection-core's buffer: the kernel's secret memory or locked pages, as given.
    Kept(Secret),
    /// Large bytes for which the system gave no pages of their own: wiped when dropped, never
    /// locked.
    Large(Box<Zeroizing<Vec<u8>>>),
    /// Nothing: the buffer went to the next owner of its room as the owner was dropped.
    Gone,
}

impl Store {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Kept(secret) => secret.as_bytes(),
            Self::Large(bytes) => bytes,
            Self::Gone => &[],
        }
    }

    fn bytes_mut(&mut self) -> &mut [u8] {
        match self {
            Self::Kept(secret) => secret.as_mut_bytes(),
            Self::Large(bytes) => bytes,
            Self::Gone => &mut [],
        }
    }

    fn is_locked(&self) -> bool {
        match self {
            Self::Kept(secret) => secret.is_locked(),
            Self::Large(_) | Self::Gone => false,
        }
    }
}

/// A buffer of `length` zero bytes that an earlier owner left, wiped, if this thread keeps one
/// (pool.rs).
fn kept_zeros(length: usize) -> Option<Secret> {
    let mut secret = pool::take(length, Secret::is_locked)?;
    let zeros = [0_u8; 256];
    while secret.as_bytes().len() < length {
        let more = (length - secret.as_bytes().len()).min(zeros.len());
        if secret.push(&zeros[..more]).is_err() {
            break;
        }
    }
    (secret.as_bytes().len() == length).then_some(secret)
}

/// A new buffer from `make`, asked again once the pool gave its pages back where the system did
/// not lock it (`pool::fresh`).
fn fresh<E>(make: impl Fn() -> Result<Secret, E>) -> Result<Secret, E> {
    pool::fresh(make, |secret| secret.capacity() == 0 || secret.is_locked())
}

/// [`fresh`] for a buffer the system always gives.
fn fresh_always(make: impl Fn() -> Secret) -> Secret {
    let Ok(secret) = fresh(|| Ok::<_, std::convert::Infallible>(make()));
    secret
}

/// Bytes that are secret: entropy, a seed, a share, a typed line before it is read. The buffer is
/// reserved at its final size and locked before anything is written into it; the bytes may change
/// in place but never grow; on drop they are wiped, then a buffer of a page or less is kept for the
/// next owner of its room (pool.rs), any other given back.
pub struct SecretBytes {
    bytes: Store,
    label: &'static str,
}

impl SecretBytes {
    /// Records `secret` for the lock warning where the system did not lock it.
    fn note_lock(secret: &Secret) {
        if secret.capacity() > 0 && !secret.is_locked() {
            pages::record_refusal();
        }
    }

    /// The owner of `secret`; a buffer the system did not lock is recorded for the lock warning.
    fn kept(label: &'static str, secret: Secret) -> Self {
        Self::note_lock(&secret);
        Self {
            bytes: Store::Kept(secret),
            label,
        }
    }

    /// Bytes that `fill` writes into a buffer of `capacity` bytes, locked first. A `fill` that fails
    /// leaves what it wrote to be wiped here; it never writes past `capacity`. The lock is recorded
    /// before the fill, so that a fill that fails still brings the lock warning.
    pub fn build<E>(
        label: &'static str,
        capacity: usize,
        fill: impl FnOnce(&mut Filler<'_>) -> Result<(), E>,
    ) -> Result<Self, E> {
        let mut secret = pool::take(capacity, Secret::is_locked)
            .unwrap_or_else(|| fresh_always(|| Secret::with_capacity(capacity)));
        Self::note_lock(&secret);
        fill(&mut Filler {
            secret: &mut secret,
        })?;
        Ok(Self {
            bytes: Store::Kept(secret),
            label,
        })
    }

    /// A copy of `bytes` in a buffer reserved at their size and locked before the copy is written.
    pub fn copy_of(label: &'static str, bytes: &[u8]) -> Self {
        let mut copy = Self::zeroed(label, bytes.len());
        copy.copy_from_slice(bytes);
        copy
    }

    /// `length` zero bytes, wiped when dropped, refused where the system does not give the memory:
    /// for a buffer whose size a person's answer sets. A buffer the system did not lock is
    /// recorded for the lock warning.
    pub fn try_zeroed(label: &'static str, length: usize) -> Result<Self, NoMemory> {
        let secret = match kept_zeros(length) {
            Some(secret) => secret,
            None => fresh(|| Secret::try_zeroed(length)).map_err(|_| NoMemory)?,
        };
        Ok(Self::kept(label, secret))
    }

    /// A copy of `bytes`, refused where the system does not give the memory.
    pub fn try_copy_of(label: &'static str, bytes: &[u8]) -> Result<Self, NoMemory> {
        let mut owner = Self::try_zeroed(label, bytes.len())?;
        owner.copy_from_slice(bytes);
        Ok(owner)
    }

    /// Bytes too large for the lock budget, such as a drawn page: moved into pages of their own,
    /// out of core dumps and child processes where the system allows and locked only where the
    /// budget holds them, the vector wiped; the lock warning does not speak of them. Where the
    /// system gives no such pages they stay where they are, wiped on drop, and so they do in
    /// WebAssembly, whose pages would be a second copy on the same heap.
    pub fn large(label: &'static str, bytes: Vec<u8>) -> Self {
        let bytes = Zeroizing::new(bytes);
        match Self::large_pages(bytes.len()) {
            Some(mut secret) => {
                secret.as_mut_bytes().copy_from_slice(&bytes);
                Self {
                    bytes: Store::Kept(secret),
                    label,
                }
            }
            None => Self {
                bytes: Store::Large(Box::new(bytes)),
                label,
            },
        }
    }

    /// `length` zero bytes too many for the lock budget, written in place afterwards, such as a
    /// file read back whole: kept as [`SecretBytes::large`] keeps its bytes, with no vector made
    /// first to copy from.
    pub fn large_zeroed(label: &'static str, length: usize) -> Self {
        let bytes = match Self::large_pages(length) {
            Some(secret) => Store::Kept(secret),
            None => Store::Large(Box::new(Zeroizing::new(vec![0; length]))),
        };
        Self { bytes, label }
    }

    /// Pages of their own for a large buffer; none where the system gives none, and none in
    /// WebAssembly, whose pages would be a second copy on the same heap.
    fn large_pages(length: usize) -> Option<Secret> {
        if cfg!(target_arch = "wasm32") {
            None
        } else {
            kept_zeros(length).or_else(|| Secret::try_zeroed(length).ok())
        }
    }

    /// `length` zero bytes in a locked buffer, for a secret written in place afterwards.
    pub fn zeroed(label: &'static str, length: usize) -> Self {
        let secret = kept_zeros(length).unwrap_or_else(|| fresh_always(|| Secret::zeroed(length)));
        Self::kept(label, secret)
    }

    /// Wipes the bytes, which are none after.
    fn wipe(&mut self) {
        match &mut self.bytes {
            Store::Kept(secret) => secret.truncate(0),
            Store::Large(bytes) => bytes.zeroize(),
            Store::Gone => {}
        }
    }

    /// Bytes reserved by this allocation, for a host's live-buffer budget.
    /// This may exceed the slice length for a large buffer supplied by a host.
    pub fn reserved_bytes(&self) -> usize {
        match &self.bytes {
            Store::Kept(secret) => secret.capacity(),
            Store::Large(bytes) => bytes.capacity(),
            Store::Gone => 0,
        }
    }

    /// Whether the operating system keeps these bytes out of swap.
    pub fn is_locked(&self) -> bool {
        self.bytes.is_locked()
    }

    /// The label the owner prints instead of its bytes.
    pub fn label(&self) -> &'static str {
        self.label
    }
}

impl Drop for SecretBytes {
    /// The bytes wiped; then a locked buffer of a page or less kept for the next owner of its room,
    /// any other given back.
    fn drop(&mut self) {
        if let Store::Kept(mut secret) = std::mem::replace(&mut self.bytes, Store::Gone) {
            secret.truncate(0);
            if secret.is_locked() {
                let capacity = secret.capacity();
                pool::give(secret, capacity, capacity);
            }
        }
    }
}

impl Deref for SecretBytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.bytes.bytes()
    }
}

impl DerefMut for SecretBytes {
    /// The bytes to change in place; as a slice they cannot grow out of their locked buffer.
    fn deref_mut(&mut self) -> &mut [u8] {
        self.bytes.bytes_mut()
    }
}

impl fmt::Debug for SecretBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        redacted(f, self.label)
    }
}

/// Text that is secret: a phrase, a passphrase, codes, dates as typed. Valid UTF-8, held in a
/// [`SecretBytes`], so it is reserved, locked, never grown and wiped alike.
pub struct SecretText {
    bytes: SecretBytes,
}

impl SecretText {
    /// Text that `fill` writes into a buffer of `capacity` bytes, locked first.
    pub fn build<E>(
        label: &'static str,
        capacity: usize,
        fill: impl FnOnce(&mut TextFiller<'_, '_>) -> Result<(), E>,
    ) -> Result<Self, E> {
        let bytes = SecretBytes::build(label, capacity, |filler| fill(&mut TextFiller { filler }))?;
        Ok(Self { bytes })
    }

    /// A copy of `text` in a buffer reserved at its size and locked before the copy is written.
    pub fn copy_of(label: &'static str, text: &str) -> Self {
        Self {
            bytes: SecretBytes::copy_of(label, text.as_bytes()),
        }
    }

    /// Takes `text`: copied into a secret buffer, then the string wiped, its whole allocation, and
    /// dropped, also without the zeroing allocator. Copies the caller made earlier are its own.
    pub fn take(label: &'static str, text: String) -> Self {
        let text = Zeroizing::new(text);
        Self::copy_of(label, &text)
    }

    /// The bytes as text, in the same buffer and under the same lock; bytes that are not UTF-8 come
    /// back as they are, to be wiped when dropped.
    pub fn from_bytes(bytes: SecretBytes) -> Result<Self, SecretBytes> {
        if std::str::from_utf8(&bytes).is_ok() {
            Ok(Self { bytes })
        } else {
            Err(bytes)
        }
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        #[expect(
            clippy::expect_used,
            reason = "the bytes are checked as UTF-8 when the text is made and never change after"
        )]
        std::str::from_utf8(&self.bytes).expect("a secret text holds UTF-8")
    }

    /// Whether the operating system keeps the text out of swap.
    pub fn is_locked(&self) -> bool {
        self.bytes.is_locked()
    }
}

impl Clone for SecretText {
    fn clone(&self) -> Self {
        Self::copy_of(self.bytes.label, self.as_str())
    }
}
impl Zeroize for SecretText {
    /// Wipes the text, which is empty after.
    fn zeroize(&mut self) {
        self.bytes.wipe();
    }
}
impl AsRef<str> for SecretText {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}
impl std::borrow::Borrow<str> for SecretText {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}
impl<T: AsRef<str> + ?Sized> PartialEq<T> for SecretText {
    fn eq(&self, other: &T) -> bool {
        equal_bytes(self.as_bytes(), other.as_ref().as_bytes())
    }
}
impl Eq for SecretText {}

impl Deref for SecretText {
    type Target = str;

    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Debug for SecretText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        redacted(f, self.bytes.label)
    }
}

/// Writes text into the buffer of a [`SecretText`] being built, never past its reserved size.
pub struct TextFiller<'a, 'b> {
    filler: &'a mut Filler<'b>,
}

impl TextFiller<'_, '_> {
    /// Appends `text`; refused, with nothing appended, when it does not fit.
    pub fn push_str(&mut self, text: &str) -> Result<(), CapacityExceeded> {
        self.filler.extend(text.as_bytes())
    }

    /// Appends one character; refused when it does not fit.
    pub fn push(&mut self, character: char) -> Result<(), CapacityExceeded> {
        let mut buffer = [0; 4];
        let encoded = character.encode_utf8(&mut buffer);
        let pushed = self.push_str(encoded);
        buffer.zeroize();
        pushed
    }

    /// How many more bytes fit.
    pub fn remaining(&self) -> usize {
        self.filler.remaining()
    }
}

/// Whether this process can keep `bytes` bytes of a secret out of swap: a buffer of that size is
/// locked and released, nothing written into it. The command line's lock row probes the buffer of
/// its longest answer with it, so that a pass speaks for that buffer, not a smaller one.
pub fn probe_lock(bytes: usize) -> bool {
    // Reserved and released here, nothing written into it; a refusal is not recorded as one of a
    // secret's.
    bytes > 0 && Secret::locked(bytes).is_ok()
}

/// How every owner of a secret prints itself: `[<Label>: redacted]`.
pub fn redacted(f: &mut fmt::Formatter<'_>, label: &str) -> fmt::Result {
    write!(f, "[{label}: redacted]")
}

/// Whether `left` and `right` hold the same bytes. Every byte is read, without stopping at the
/// first difference, so that the time does not tell where secret bytes differ.
pub fn equal_bytes(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let different = left
        .iter()
        .zip(right)
        .fold(0_u8, |different, (a, b)| different | (a ^ b));
    std::hint::black_box(different) == 0
}

/// Overwrites [`STACK_SCRUB_BYTES`] of the stack below the caller, where the calls it made left
/// copies that their owners never wiped (the bip39 crate's PBKDF2 pads, HMAC states and returned
/// arrays), with secret-protection-core's `clear_stack_bytes`, which stops above the stack's end.
/// Only what lies below the caller is reached: the work must run in a function that is never
/// inlined into it, as the binding's `after_secret` runs it (ARCHITECTURE.md §6). On WebAssembly
/// zeroize's `zeroize_stack` writes one array of zeros instead: that crate's clearing leaves the
/// bookkeeping of its own frames at its bottom, which the `wasm` gate would find past the scrub.
pub fn scrub_stack() {
    #[cfg(not(target_arch = "wasm32"))]
    secret_protection_core::clear_stack_bytes(STACK_SCRUB_BYTES);
    #[cfg(target_arch = "wasm32")]
    zeroize::zeroize_stack::<STACK_SCRUB_BYTES>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_owner_prints_only_its_label() {
        let bytes = SecretBytes::copy_of("Seed", b"secret");
        let text = SecretText::copy_of("Phrase", "abandon about");
        assert_eq!(format!("{bytes:?}"), "[Seed: redacted]");
        assert_eq!(format!("{text:?}"), "[Phrase: redacted]");
    }

    #[test]
    fn a_built_secret_keeps_its_reserved_buffer() {
        let built = SecretBytes::build("Entropy", 4, |filler| {
            filler.extend(&[1, 2])?;
            filler.push(3)?;
            assert_eq!(filler.written(), [1, 2, 3]);
            assert_eq!(filler.remaining(), 1);
            Ok::<_, CapacityExceeded>(())
        })
        .unwrap();
        assert_eq!(&*built, [1, 2, 3]);
    }

    #[test]
    fn a_secret_past_its_reserved_size_is_refused() {
        let refused = SecretBytes::build("Entropy", 2, |filler| filler.extend(&[1, 2, 3]));
        let error = refused.err().unwrap();
        assert_eq!(error.code(), "core.secret.capacity-exceeded");
        assert_eq!(
            error.to_string(),
            "A secret did not fit the memory reserved for it."
        );
        let text = SecretText::build("Phrase", 3, |filler| {
            filler.push_str("ab")?;
            filler.push('\u{00e9}')
        });
        assert!(text.is_err());
    }

    #[test]
    fn text_is_taken_from_utf8_bytes_only() {
        let bytes = SecretBytes::copy_of("Line", "word".as_bytes());
        assert_eq!(SecretText::from_bytes(bytes).unwrap().as_str(), "word");
        let invalid = SecretBytes::copy_of("Line", &[0xff, 0xfe]);
        assert_eq!(&*SecretText::from_bytes(invalid).unwrap_err(), [0xff, 0xfe]);
    }

    #[test]
    fn taken_text_moves_into_a_secret_buffer_and_clones_into_a_separate_owner() {
        let mut prepared = String::with_capacity(128);
        prepared.push_str("public fixture é");
        let pointer = prepared.as_ptr();
        let mut taken = SecretText::take("Fixture", prepared);
        // Copied into a buffer of secret-protection-core; the string's own was wiped when freed.
        assert_ne!(taken.as_bytes().as_ptr(), pointer);
        let kept = taken.as_bytes().as_ptr();
        let cloned = taken.clone();
        assert_eq!(cloned.as_str(), "public fixture é");
        assert_ne!(cloned.as_bytes().as_ptr(), kept);
        // Locked, or the refusal recorded for the warning; whether the budget held them depends
        // on the other tests of the process (tests/lock_probe.rs checks that alone).
        assert!(taken.is_locked() || any_lock_refused());
        assert!(cloned.is_locked() || any_lock_refused());
        taken.zeroize();
        assert_eq!(taken.as_str(), "");
        assert_eq!(cloned.as_str(), "public fixture é");
        assert_eq!(format!("{taken:?}"), "[Fixture: redacted]");
    }

    #[test]
    fn equal_bytes_compares_length_and_content() {
        assert!(equal_bytes(b"abc", b"abc"));
        assert!(!equal_bytes(b"abc", b"abd"));
        assert!(!equal_bytes(b"abc", b"ab"));
        assert!(equal_bytes(b"", b""));
    }

    #[test]
    fn zeroed_bytes_have_their_length_and_change_in_place() {
        let mut bytes = SecretBytes::zeroed("Seed", 3);
        bytes[1] = 7;
        assert_eq!(&*bytes, [0, 7, 0]);
        assert_eq!(bytes.label(), "Seed");
    }

    /// A drawn page of a few MiB leaves the vector it was drawn in for pages of its own: the
    /// bytes, their length and their room stay, and wiping them leaves none.
    #[test]
    fn a_large_buffer_moves_into_pages_of_its_own() {
        let page = vec![0x5a; 3 << 20];
        let drawn = page.as_ptr();
        let mut large = SecretBytes::large("a page image", page);
        assert_ne!(large.as_ptr(), drawn);
        assert_eq!(large.len(), 3 << 20);
        assert!(large.iter().all(|&byte| byte == 0x5a));
        assert_eq!(large.reserved_bytes(), 3 << 20);
        large.wipe();
        assert!(large.is_empty());
    }

    /// A small owner's buffer, dropped, comes to the next owner of its room wiped: bytes as zeros,
    /// typed values none, and a room of another size gets a buffer of its own.
    #[test]
    fn a_dropped_owner_leaves_its_buffer_wiped_to_the_next() {
        // Only a locked buffer is kept: where the system locks none, a new one may lie anywhere.
        let mut seed = SecretBytes::zeroed("a seed", 64);
        let kept = seed.is_locked();
        seed.fill(0x5a);
        let at = seed.as_ptr();
        drop(seed);
        let next = SecretBytes::try_zeroed("a seed", 64).unwrap();
        if kept {
            assert_eq!(next.as_ptr(), at);
        }
        assert!(next.iter().all(|&byte| byte == 0));
        let words = SecretVec::new(vec![7_u16; 12]);
        let kept = words.is_locked();
        let at = words.as_ptr();
        drop(words);
        let mut again = SecretVec::<u16>::with_capacity(12);
        if kept {
            assert_eq!(again.as_ptr(), at);
        }
        assert!(again.is_empty());
        again.push(1).unwrap();
        assert_eq!(&*again, [1]);
        let built = SecretBytes::build("a seed", 64, |filler| filler.extend(b"public"));
        drop(next);
        assert_eq!(&*built.unwrap(), b"public");
    }

    /// A large buffer written in place starts as zeros of its length in a room of that length.
    #[test]
    fn a_large_zeroed_buffer_is_zeros_of_its_length() {
        let mut file = SecretBytes::large_zeroed("a file read back", 3 << 20);
        assert_eq!(file.len(), 3 << 20);
        assert_eq!(file.reserved_bytes(), 3 << 20);
        assert!(file.iter().all(|&byte| byte == 0));
        file[7] = 1;
        assert_eq!(file[7], 1);
        assert_eq!(format!("{file:?}"), "[a file read back: redacted]");
    }

    /// A buffer whose size an answer sets is refused, not ended on, where the system gives no
    /// memory, and otherwise holds zeros of that length.
    #[test]
    fn a_buffer_an_answer_sizes_is_zeros_or_refused() {
        let zeros = SecretBytes::try_zeroed("an answer", 4096).unwrap();
        assert_eq!(zeros.len(), 4096);
        assert!(zeros.iter().all(|&byte| byte == 0));
        assert!(SecretBytes::try_zeroed("an answer", usize::MAX).is_err());
    }
}
