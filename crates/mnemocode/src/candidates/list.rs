//! [`PhraseList`]: the phrases a search keeps for a candidate list, as the list's file holds them.

use crate::bip39::phrase::{Phrase, PhraseError};
use crate::secret::SecretBytes;

/// The phrases a search keeps for a candidate list: their entropies one after another in one
/// buffer, which doubles as they come, as the list's file holds them. A search keeps up to
/// 2^19 + 1 of them: an owner of its own for each, with pages of its own, would take a page each,
/// far past the lock budget and the memory cap.
#[derive(Debug, Default)]
pub struct PhraseList {
    bytes: Option<SecretBytes>,
    length: usize,
    count: usize,
}

impl PhraseList {
    /// No phrase yet.
    pub const fn new() -> Self {
        Self {
            bytes: None,
            length: 0,
            count: 0,
        }
    }

    /// Adds `phrase`; refused (`WordCount`) for one of another length than the first.
    pub fn push(&mut self, phrase: &Phrase) -> Result<(), PhraseError> {
        let entropy = phrase.entropy()?;
        self.push_entropy(&entropy)
    }

    /// Adds the phrases of `other`, in their order.
    pub fn append(&mut self, other: &Self) -> Result<(), PhraseError> {
        for entropy in other.entropies().chunks(other.length.max(1)) {
            self.push_entropy(entropy)?;
        }
        Ok(())
    }

    /// No phrase yet, with room made at once for `room` entropies of `length` bytes: a search that
    /// knows how many it keeps grows no buffer.
    pub fn with_room(length: usize, room: usize) -> Self {
        Self {
            bytes: (length > 0)
                .then(|| SecretBytes::zeroed("a list's entropies", length * room.max(1))),
            length,
            count: 0,
        }
    }

    /// Adds a phrase's `entropy`, of the length of the first.
    pub(crate) fn push_entropy(&mut self, entropy: &[u8]) -> Result<(), PhraseError> {
        if self.count == 0 {
            self.length = entropy.len();
        }
        if entropy.is_empty() || entropy.len() != self.length {
            return Err(PhraseError::WordCount);
        }
        let end = (self.count + 1) * self.length;
        let room = self.bytes.as_ref().map_or(0, |bytes| bytes.len());
        if end > room {
            // Room for 64 at first, then twice as much each time.
            let mut grown =
                SecretBytes::zeroed("a list's entropies", (2 * room).max(64 * self.length));
            if let Some(old) = &self.bytes {
                grown[..old.len()].copy_from_slice(old);
            }
            self.bytes = Some(grown);
        }
        if let Some(bytes) = &mut self.bytes {
            bytes[end - self.length..end].copy_from_slice(entropy);
        }
        self.count += 1;
        Ok(())
    }

    /// How many phrases it holds.
    pub const fn len(&self) -> usize {
        self.count
    }

    /// Whether it holds none.
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The bytes of each entropy, 16 to 32: of the first phrase, or as `with_room` set it; 0 for a
    /// new list that holds none.
    pub const fn entropy_length(&self) -> usize {
        self.length
    }

    /// The entropies, one after another, entry N for the Nth phrase.
    pub fn entropies(&self) -> &[u8] {
        self.bytes
            .as_ref()
            .and_then(|bytes| bytes.get(..self.count * self.length))
            .unwrap_or_default()
    }

    /// The phrases, one at a time, each in an owner of its own while it lives.
    pub fn phrases(&self) -> impl Iterator<Item = Result<Phrase, PhraseError>> + '_ {
        self.entropies()
            .chunks(self.length.max(1))
            .map(Phrase::of_entropy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWELVE: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
    const ZOO: &str = "zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo wrong";

    /// Phrases come back in their order, past the first growth, and an appended list follows;
    /// a phrase of another length is refused and leaves the list as it was.
    #[test]
    fn phrases_come_back_in_order_and_lengths_do_not_mix() {
        let mut list = PhraseList::new();
        assert!(list.is_empty());
        let first = Phrase::parse(TWELVE).unwrap();
        let second = Phrase::parse(ZOO).unwrap();
        for _ in 0..40 {
            list.push(&first).unwrap();
            list.push(&second).unwrap();
        }
        assert_eq!(list.len(), 80);
        assert_eq!(list.entropy_length(), 16);
        assert_eq!(list.entropies().len(), 80 * 16);
        let mut other = PhraseList::new();
        other.push(&second).unwrap();
        list.append(&other).unwrap();
        let texts: Vec<String> = list
            .phrases()
            .map(|phrase| phrase.unwrap().text().as_str().to_owned())
            .collect();
        assert_eq!(texts.len(), 81);
        assert_eq!(texts[0], TWELVE);
        assert_eq!(texts[79], ZOO);
        assert_eq!(texts[80], ZOO);
        let long = Phrase::parse(&format!("{}art", "abandon ".repeat(23))).unwrap();
        assert!(matches!(list.push(&long), Err(PhraseError::WordCount)));
        assert_eq!(list.len(), 81);
    }
}
