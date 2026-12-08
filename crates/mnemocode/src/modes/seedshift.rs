//! Seedshift: each word moved by the shift its date gives it, modulo the 2,048 words.
//!
//! MnemoCode Seedshift moves the entropy, not the checksum, so the masked words keep a valid
//! checksum; the Original Seedshift moves each word number and need not keep it. Modular addition
//! stays reversible even where several dates give the same shifts.

use bip39::{Language, Mnemonic};
use zeroize::{Zeroize, Zeroizing};

use crate::bip39::phrase::{Phrase, PhraseError};
use crate::bip39::sizes::{
    DICTIONARY_SIZE, SizesError, check_word_count, check_word_indexes, last_word_entropy_bits,
};
use crate::dates::{Date, Dates, DatesError, Shifts, derive_shifts};
use crate::secret::SecretU16s;

/// Word indexes, from 0, locked where available and wiped when dropped.
#[derive(Clone, PartialEq, Eq)]
pub struct Indexes(SecretU16s);

impl Indexes {
    /// The indexes `values`; each below 2,048 is the caller's to check (`check`).
    pub fn new(values: Vec<u16>) -> Self {
        Self(SecretU16s::new(values))
    }

    /// The indexes.
    pub fn as_slice(&self) -> &[u16] {
        &self.0
    }

    /// The indexes, to change in place.
    pub(crate) fn as_mut_slice(&mut self) -> &mut [u16] {
        &mut self.0
    }

    /// Refuses a count that no phrase has and an index outside the lists.
    pub fn check(&self) -> Result<(), SizesError> {
        check_word_count(self.0.len())?;
        check_word_indexes(&self.0)
    }
}

impl std::fmt::Debug for Indexes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        crate::secret::redacted(f, "word indexes")
    }
}

/// Why a Seedshift was refused: by the phrase's sizes or by its dates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShiftError {
    /// The indexes are no phrase.
    Sizes(SizesError),
    /// The dates give no shifts.
    Dates(DatesError),
    /// The phrase could not be read.
    Phrase(PhraseError),
}

impl From<SizesError> for ShiftError {
    fn from(error: SizesError) -> Self {
        Self::Sizes(error)
    }
}

impl From<DatesError> for ShiftError {
    fn from(error: DatesError) -> Self {
        Self::Dates(error)
    }
}

impl From<PhraseError> for ShiftError {
    fn from(error: PhraseError) -> Self {
        Self::Phrase(error)
    }
}

/// Masks (+) or unmasks (−).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Mask,
    Unmask,
}

/// `value` moved by `shift` in `direction`, modulo `modulus`.
fn moved(value: u64, shift: u64, modulus: u64, direction: Direction) -> u64 {
    let shift = shift % modulus;
    match direction {
        Direction::Mask => (value + shift) % modulus,
        Direction::Unmask => (value + modulus - shift) % modulus,
    }
}

/// The Original Seedshift on word indexes.
fn shifted_indexes(indexes: &[u16], shifts: &[u16], direction: Direction) -> Vec<u16> {
    indexes
        .iter()
        .zip(shifts)
        .map(|(&index, &shift)| {
            let size = DICTIONARY_SIZE as u64;
            u16::try_from(moved(u64::from(index), u64::from(shift), size, direction)).unwrap_or(0)
        })
        .collect()
}

/// The entropy of a phrase of `indexes`, which must keep the checksum, as bytes.
fn entropy_of(indexes: &[u16]) -> Result<Vec<u8>, PhraseError> {
    let phrase = Phrase::of_word_numbers(indexes)?;
    let (bytes, length) = phrase.mnemonic()?.to_entropy_array();
    let entropy = bytes.get(..length).map(<[u8]>::to_vec).unwrap_or_default();
    let mut bytes = bytes;
    bytes.zeroize();
    Ok(entropy)
}

/// The word indexes of a phrase of `entropy`, whose checksum BIP39 computes.
fn indexes_of_entropy(entropy: &[u8]) -> Result<Vec<u16>, PhraseError> {
    let mnemonic = Mnemonic::from_entropy_in(Language::English, entropy)
        .map_err(|_| PhraseError::WordCount)?;
    // Made at its size, three words for every four bytes: a vector that grew would leave its
    // smaller copies behind unwiped (AUD-017-SEC004).
    let mut indexes = Vec::with_capacity(entropy.len() * 3 / 4);
    indexes.extend(
        mnemonic
            .word_indices()
            .map(|index| u16::try_from(index).unwrap_or(0)),
    );
    Ok(indexes)
}

/// Reads `width` bits of `bytes` from bit `at`, the most significant first.
fn bits_at(bytes: &[u8], at: usize, width: usize) -> u64 {
    (0..width).fold(0, |value, offset| {
        let bit = at + offset;
        let set = bytes
            .get(bit / 8)
            .is_some_and(|byte| byte & (0x80 >> (bit % 8)) != 0);
        (value << 1) | u64::from(set)
    })
}

/// Writes the `width` low bits of `value` into `bytes` from bit `at`.
fn put_bits(bytes: &mut [u8], at: usize, width: usize, value: u64) {
    for offset in 0..width {
        let bit = at + offset;
        let set = (value >> (width - 1 - offset)) & 1 == 1;
        if let Some(byte) = bytes.get_mut(bit / 8) {
            if set {
                *byte |= 0x80 >> (bit % 8);
            } else {
                *byte &= !(0x80 >> (bit % 8));
            }
        }
    }
}

/// MnemoCode Seedshift on the entropy of a phrase of `word_count` words: each 11-bit chunk moved
/// modulo 2,048, the last word's entropy bits modulo their own range.
fn shifted_entropy(
    entropy: &[u8],
    shifts: &[u16],
    word_count: usize,
    direction: Direction,
) -> Vec<u8> {
    let mut out = vec![0_u8; entropy.len()];
    for (chunk, &shift) in shifts.iter().enumerate().take(word_count - 1) {
        let value = bits_at(entropy, chunk * 11, 11);
        put_bits(
            &mut out,
            chunk * 11,
            11,
            moved(value, u64::from(shift), DICTIONARY_SIZE as u64, direction),
        );
    }
    let tail_width = last_word_entropy_bits(word_count);
    let tail_at = (word_count - 1) * 11;
    let tail = bits_at(entropy, tail_at, tail_width);
    let last_shift = u64::from(shifts.get(word_count - 1).copied().unwrap_or(0));
    put_bits(
        &mut out,
        tail_at,
        tail_width,
        moved(tail, last_shift, 1 << tail_width, direction),
    );
    out
}

/// A masked record: the phrase's words, the masked indexes, the dates in calendar order and the
/// shift of each word.
pub struct Masked {
    /// The masked word indexes.
    pub shifted: Indexes,
    /// The dates, earliest first.
    pub dates: Dates,
    /// The shift of each word.
    pub shifts: Shifts,
}

/// Redacted: it holds the dates, which are part of the secret.
impl std::fmt::Debug for Masked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        crate::secret::redacted(f, "a masked record")
    }
}

/// The phrase's word indexes, wiped where they end, on every way out (AUD-017-SEC004).
fn phrase_indexes(phrase: &Phrase) -> Zeroizing<Vec<u16>> {
    let mut indexes = Zeroizing::new(Vec::with_capacity(phrase.len()));
    indexes.extend(
        (0..phrase.len()).map(|place| u16::try_from(phrase.index(place).unwrap_or(0)).unwrap_or(0)),
    );
    indexes
}

/// The dates in calendar order and the shifts they give a phrase of `word_count` words, both
/// wiped where they end.
fn dated(dates: &[Date], word_count: usize) -> Result<Dated, ShiftError> {
    check_word_count(word_count)?;
    let mut sorted = Zeroizing::new(dates.to_vec());
    sorted.sort_unstable();
    let shifts = derive_shifts(&sorted, word_count)?;
    Ok((sorted, shifts))
}

/// The dates in calendar order and their shifts, as [`dated`] gives them.
type Dated = (Zeroizing<Vec<Date>>, Zeroizing<Vec<u16>>);

/// The phrase's word indexes, and `dates` in calendar order with the shifts they give it, each
/// wiped where it ends: what both Seedshifts start from.
fn phrase_and_dates(
    phrase: &Phrase,
    dates: &[Date],
) -> Result<(Zeroizing<Vec<u16>>, Dated), ShiftError> {
    let indexes = phrase_indexes(phrase);
    let dated = dated(dates, indexes.len())?;
    Ok((indexes, dated))
}

/// The MnemoCode Seedshift record of `phrase` under `dates`, whose masked words keep a valid
/// checksum.
pub fn mask(phrase: &Phrase, dates: &[Date]) -> Result<Masked, ShiftError> {
    let (indexes, (dates, shifts)) = phrase_and_dates(phrase, dates)?;
    let entropy = Zeroizing::new(entropy_of(&indexes)?);
    let moved_entropy = Zeroizing::new(shifted_entropy(
        &entropy,
        &shifts,
        indexes.len(),
        Direction::Mask,
    ));
    let shifted = indexes_of_entropy(&moved_entropy)?;
    Ok(masked(shifted, &dates, &shifts))
}

/// The Original Seedshift record of `phrase` under `dates`.
pub fn mask_legacy(phrase: &Phrase, dates: &[Date]) -> Result<Masked, ShiftError> {
    let (indexes, (dates, shifts)) = phrase_and_dates(phrase, dates)?;
    let shifted = shifted_indexes(&indexes, &shifts, Direction::Mask);
    Ok(masked(shifted, &dates, &shifts))
}

/// The record of the masked indexes `shifted`, kept with `dates` and `shifts`.
fn masked(shifted: Vec<u16>, dates: &[Date], shifts: &[u16]) -> Masked {
    Masked {
        shifted: Indexes::new(shifted),
        dates: Dates::new(dates),
        shifts: Shifts::new(shifts),
    }
}

/// The Original Seedshift's masked indexes with only the checksum bits of the last word replaced,
/// so that they keep a valid checksum while the entropy they show stays: what MnemoCode writes.
pub fn legacy_checksum_valid(shifted: &Indexes) -> Result<Indexes, ShiftError> {
    shifted.check()?;
    let word_count = shifted.0.len();
    let mut entropy = Zeroizing::new(vec![0_u8; crate::bip39::sizes::entropy_bytes(word_count)]);
    for (place, &index) in shifted.0.iter().enumerate() {
        let width = if place + 1 == word_count {
            last_word_entropy_bits(word_count)
        } else {
            11
        };
        let value = if place + 1 == word_count {
            u64::from(index) >> (11 - width)
        } else {
            u64::from(index)
        };
        put_bits(&mut entropy, place * 11, width, value);
    }
    let indexes = indexes_of_entropy(&entropy)?;
    Ok(Indexes::new(indexes))
}

/// What a decoder recovered: the phrase's indexes, the dates, the shifts, and whether the phrase
/// keeps its checksum.
pub struct Unmasked {
    /// The recovered word indexes.
    pub recovered: Indexes,
    /// The dates, earliest first.
    pub dates: Dates,
    /// The shift of each word.
    pub shifts: Shifts,
    /// Whether the recovered phrase keeps the BIP39 checksum.
    pub checksum_valid: bool,
}

/// Redacted: it holds the dates, which are part of the secret.
impl std::fmt::Debug for Unmasked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        crate::secret::redacted(f, "a decoded record")
    }
}

/// Whether the indexes keep the BIP39 checksum.
pub(crate) fn keeps_checksum(indexes: &[u16]) -> bool {
    Phrase::of_word_numbers(indexes).is_ok()
}

/// The phrase that [`mask`] masked into `indexes` under `dates`; the codes must keep the checksum.
pub fn unmask(indexes: &Indexes, dates: &[Date]) -> Result<Unmasked, ShiftError> {
    let (dates, shifts) = checked_and_dated(indexes, dates)?;
    let entropy = Zeroizing::new(entropy_of(&indexes.0)?);
    let moved_entropy = Zeroizing::new(shifted_entropy(
        &entropy,
        &shifts,
        indexes.0.len(),
        Direction::Unmask,
    ));
    let recovered = indexes_of_entropy(&moved_entropy)?;
    Ok(unmasked(recovered, &dates, &shifts))
}

/// `indexes`, refused where they are no phrase, and the dates in order with their shifts.
fn checked_and_dated(indexes: &Indexes, dates: &[Date]) -> Result<Dated, ShiftError> {
    indexes.check()?;
    dated(dates, indexes.0.len())
}

/// What was recovered, with whether it keeps the checksum.
fn unmasked(recovered: Vec<u16>, dates: &[Date], shifts: &[u16]) -> Unmasked {
    let checksum_valid = keeps_checksum(&recovered);
    Unmasked {
        recovered: Indexes::new(recovered),
        dates: Dates::new(dates),
        shifts: Shifts::new(shifts),
        checksum_valid,
    }
}

/// The phrase of an Original Seedshift record, whose masked words need not keep the checksum.
pub fn unmask_legacy(indexes: &Indexes, dates: &[Date]) -> Result<Unmasked, ShiftError> {
    let (dates, shifts) = checked_and_dated(indexes, dates)?;
    let recovered = shifted_indexes(&indexes.0, &shifts, Direction::Unmask);
    Ok(unmasked(recovered, &dates, &shifts))
}

/// Every phrase that Original Seedshift codes whose last word keeps the checksum may hold under
/// `dates`: that word keeps the masked entropy bits, so each value of its checksum bits is tried and
/// the phrases that keep their own checksum stay, one or two.
pub fn unmask_legacy_matching(
    indexes: &Indexes,
    dates: &[Date],
) -> Result<Vec<Unmasked>, ShiftError> {
    let (dates, shifts) = checked_and_dated(indexes, dates)?;
    let mut tried = Zeroizing::new(indexes.as_slice().to_vec());
    let last = tried.len() - 1;
    let free = 11 - last_word_entropy_bits(tried.len());
    let kept = tried[last] >> free << free;
    let mut found = Vec::new();
    for low in 0..1_u16 << free {
        tried[last] = kept | low;
        let mut recovered = shifted_indexes(&tried, &shifts, Direction::Unmask);
        if keeps_checksum(&recovered) {
            found.push(unmasked(recovered, &dates, &shifts));
        } else {
            recovered.zeroize();
        }
    }
    Ok(found)
}

/// The indexes of a record written without date shifting: the words themselves.
pub fn direct(indexes: &Indexes) -> Result<Unmasked, ShiftError> {
    indexes.check()?;
    let checksum_valid = keeps_checksum(&indexes.0);
    Ok(Unmasked {
        recovered: indexes.clone(),
        dates: Dates::new(&[]),
        shifts: Shifts::new(&vec![0; indexes.0.len()]),
        checksum_valid,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABANDON: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

    #[test]
    fn seedshift_masks_and_unmasks_keeping_the_checksum() {
        let phrase = Phrase::parse(ABANDON).unwrap();
        let dates = [Date::new(2001, 2, 3).unwrap()];
        let masked = mask(&phrase, &dates).unwrap();
        assert!(keeps_checksum(masked.shifted.as_slice()));
        let back = unmask(&masked.shifted, &dates).unwrap();
        assert!(back.checksum_valid);
        let original = phrase_indexes(&phrase);
        assert_eq!(back.recovered.as_slice(), original.as_slice());
    }

    #[test]
    fn the_original_seedshift_moves_word_numbers() {
        let phrase = Phrase::parse(ABANDON).unwrap();
        let dates = [Date::new(2001, 2, 3).unwrap()];
        let masked = mask_legacy(&phrase, &dates).unwrap();
        assert_eq!(masked.shifted.as_slice()[0], 2001);
        assert_eq!(masked.shifted.as_slice()[1], 2);
        let back = unmask_legacy(&masked.shifted, &dates).unwrap();
        assert_eq!(
            back.recovered.as_slice(),
            phrase_indexes(&phrase).as_slice()
        );
    }

    #[test]
    fn a_matching_last_word_leaves_the_phrase_among_one_or_two() {
        let phrase = Phrase::parse(ABANDON).unwrap();
        for day in 1..=28 {
            let dates = [Date::new(1990, 6, day).unwrap()];
            let written =
                legacy_checksum_valid(&mask_legacy(&phrase, &dates).unwrap().shifted).unwrap();
            let found = unmask_legacy_matching(&written, &dates).unwrap();
            assert!((1..=2).contains(&found.len()));
            assert!(
                found
                    .iter()
                    .any(|one| one.recovered.as_slice() == phrase_indexes(&phrase).as_slice())
            );
        }
    }
}
