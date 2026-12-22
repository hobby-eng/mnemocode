//! Phrases as BIP39 takes them: tokens, word count and places are MnemoCode's; checksum and entropy
//! come from the bip39 crate, with no BIP39 code of our own. A [`Phrase`] is checked once, so later
//! steps never check it again; its words are in a locked buffer wiped on drop. Word numbers and
//! Unicode codes are read here too.

use std::fmt;
use zeroize::Zeroizing;

use bip39::{Language, Mnemonic};
use zeroize::Zeroize;

use super::sizes::{
    WORD_NUMBER_DIGITS, WORD_NUMBER_RANGE, check_word_count, entropy_bytes, is_word_count,
    last_word_entropy_bits, word_counts_text,
};
use super::table::{english, index_of_english, index_of_number, index_of_unicode};
use crate::refusal::Refusal;
use crate::secret::SecretText;
use crate::text::codes::{UNICODE_CODE_DIGITS, complete_hex_units};
use crate::text::space::tokens;

/// The refusals of phrases and word numbers, word for word as TS 0.1.0 writes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhraseError {
    /// The checksum fails.
    Checksum,
    /// A count of words that BIP39 does not have.
    WordCount,
    /// A word that is not English BIP39, at its position from 1.
    UnknownWord(usize),
    /// Word numbers written together.
    RunTogether,
    /// A word number of other characters than decimal digits.
    NotDecimal,
    /// A word number outside 1 through 2,048.
    NotWordNumber,
    /// Text that is not whole Unicode codes.
    UnicodeCodes,
    /// A Unicode code that is no word's, at its place from 1.
    UnicodeNotWord(usize),
    /// A ? among the words where the exact old final word is needed.
    QuestionMark,
    /// A count of word indexes that no phrase has.
    Sizes(super::sizes::SizesError),
    /// The system did not give the memory of a passphrase's normalized text.
    NoMemory,
}

impl fmt::Display for PhraseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Checksum => f.write_str("These words fail the BIP39 checksum: check each word and their order."),
            Self::WordCount => write!(f, "Enter {} English BIP39 words.", word_counts_text()),
            Self::UnknownWord(position) => write!(f, "Unknown English BIP39 word at position {position}."),
            Self::RunTogether => f.write_str(
                "Word numbers run together cannot be told apart: write them apart, separated by spaces.",
            ),
            Self::NotDecimal => {
                write!(f, "Indexes must be decimal integers from {}.", WORD_NUMBER_RANGE.through())
            }
            Self::NotWordNumber => write!(
                f,
                "Indexes use Seedshift-compatible numbering from {}.",
                WORD_NUMBER_RANGE.through()
            ),
            Self::UnicodeCodes => f.write_str(
                "Unicode codes have four hexadecimal digits each, separated by spaces or joined.",
            ),
            Self::UnicodeNotWord(place) => write!(f, "The Unicode code at place {place} is not a BIP39 word."),
            Self::QuestionMark => f.write_str("This mode needs the exact old final word: ? stands for no word here."),
            Self::Sizes(error) => error.fmt(f),
            Self::NoMemory => crate::secret::NoMemory.fmt(f),
        }
    }
}

impl std::error::Error for PhraseError {}

impl Refusal for PhraseError {
    fn code(&self) -> &'static str {
        match self {
            Self::Checksum => "core.words.words-fail-bip39-checksum-check-each-word-their",
            Self::WordCount => "core.words.enter-english-bip39-words",
            Self::UnknownWord(_) => "core.words.unknown-english-bip39-word-at-position",
            Self::RunTogether => "core.words.word-numbers-run-together",
            Self::NotDecimal => "core.words.indexes-decimal-integers-from",
            Self::NotWordNumber => "core.words.indexes-use-seedshift-compatible-numbering-from",
            Self::UnicodeCodes => {
                "core.words.unicode-codes-four-hexadecimal-digits-each-separated-by"
            }
            Self::UnicodeNotWord(_) => "core.words.unicode-code-not-bip39-word",
            Self::QuestionMark => "core.words.mode-exact-old-final-word-stands-no-word",
            Self::Sizes(error) => error.code(),
            Self::NoMemory => "core.words.no-memory",
        }
    }
}

impl From<super::sizes::SizesError> for PhraseError {
    fn from(error: super::sizes::SizesError) -> Self {
        Self::Sizes(error)
    }
}

/// The tokens of `text` as English words: NFKD and lower case, split at white space.
pub fn english_tokens(text: &str) -> Vec<String> {
    // The copies of what was typed are wiped once the tokens are taken; a lower-case form longer
    // than its text, which no English word has, may grow once inside the standard library. No memory
    // for the first ends the process, as it does for any string.
    let decomposed = SecretText::nfkd("Phrase words", text)
        .unwrap_or_else(|_| std::alloc::handle_alloc_error(std::alloc::Layout::for_value(text)));
    let normalized = zeroize::Zeroizing::new(decomposed.as_str().to_lowercase());
    tokens(&normalized).map(str::to_owned).collect()
}

/// A phrase that BIP39 accepts, checked once: its word indexes in a locked buffer.
pub struct Phrase {
    /// The indexes, two bytes each, little-endian.
    indexes: crate::secret::SecretBytes,
}

impl Phrase {
    /// The phrase that `text` writes in English words; refused for a count BIP39 does not have, a
    /// word that is not in its list (named by its position) and a failed checksum.
    pub fn parse(text: &str) -> Result<Self, PhraseError> {
        // The words and their indexes are wiped on every way out, a refusal's too.
        let words = zeroize::Zeroizing::new(canonical_words(text)?);
        let mut indexes = zeroize::Zeroizing::new(Vec::with_capacity(words.len()));
        for word in words.iter() {
            indexes.push(index_of_english(word).ok_or(PhraseError::Checksum)?);
        }
        Self::of_indexes(&indexes)
    }

    /// [`Phrase::of_indexes`] of word indexes as the backups keep them; the wider copy it takes is
    /// made at its size and wiped where it ends, with or without the zeroing allocator (CORE-24).
    pub fn of_word_numbers(indexes: &[u16]) -> Result<Self, PhraseError> {
        let wide: Zeroizing<Vec<usize>> =
            Zeroizing::new(indexes.iter().map(|&index| usize::from(index)).collect());
        Self::of_indexes(&wide)
    }

    /// The phrase of the word indexes `indexes`, from 0; refused for an index outside the
    /// dictionary or a failed checksum. Unknown indexes name their position, never their value.
    pub fn of_indexes(indexes: &[usize]) -> Result<Self, PhraseError> {
        check_word_count(indexes.len()).map_err(|_| PhraseError::WordCount)?;
        if let Some(place) = indexes.iter().position(|&index| index >= english().len()) {
            return Err(PhraseError::UnknownWord(place + 1));
        }
        let text = SecretText::build("a phrase", indexes.len() * 9, |filler| {
            for (place, index) in indexes.iter().enumerate() {
                if place > 0 {
                    filler.push(' ')?;
                }
                filler.push_str(english().get(*index).copied().unwrap_or_default())?;
            }
            Ok::<_, crate::secret::CapacityExceeded>(())
        })
        .map_err(|_| PhraseError::WordCount)?;
        Mnemonic::parse_in_normalized(Language::English, &text)
            .map_err(|_| PhraseError::Checksum)?;
        let bytes =
            crate::secret::SecretBytes::build("a phrase's indexes", indexes.len() * 2, |filler| {
                for index in indexes {
                    filler.extend(&u16::try_from(*index).unwrap_or(u16::MAX).to_le_bytes())?;
                }
                Ok::<_, crate::secret::CapacityExceeded>(())
            })
            .map_err(|_| PhraseError::WordCount)?;
        Ok(Self { indexes: bytes })
    }

    /// The phrase of BIP39 `entropy`, 16 to 32 bytes; refused for another length.
    pub fn of_entropy(entropy: &[u8]) -> Result<Self, PhraseError> {
        let mnemonic = Mnemonic::from_entropy_in(Language::English, entropy)
            .map_err(|_| PhraseError::WordCount)?;
        // Made at its size, three words for every four bytes: a vector that grew would leave its
        // smaller copies behind unwiped (AUD-017-SEC004).
        let mut indexes = Zeroizing::new(Vec::with_capacity(entropy.len() * 3 / 4));
        indexes.extend(mnemonic.word_indices());
        Self::of_indexes(&indexes)
    }

    /// A copy of it, in a locked buffer of its own.
    pub fn copy(&self) -> Self {
        Self {
            indexes: crate::secret::SecretBytes::copy_of("a phrase's indexes", &self.indexes),
        }
    }

    /// The number of words.
    pub fn len(&self) -> usize {
        self.indexes.len() / 2
    }

    /// Whether it has no words: never, a phrase has 12 or more.
    pub fn is_empty(&self) -> bool {
        self.indexes.is_empty()
    }

    /// The index, from 0, of the word at `place`, from 0.
    pub fn index(&self, place: usize) -> Option<usize> {
        let bytes = self.indexes.as_chunks::<2>().0.get(place)?;
        Some(usize::from(u16::from_le_bytes([bytes[0], bytes[1]])))
    }

    /// Its words, as the English list writes them, joined by single spaces, in a locked buffer.
    pub fn text(&self) -> SecretText {
        let count = self.len();
        SecretText::build("a phrase", count * 9, |filler| {
            for place in 0..count {
                if place > 0 {
                    filler.push(' ')?;
                }
                filler.push_str(
                    english()
                        .get(self.index(place).unwrap_or(0))
                        .copied()
                        .unwrap_or_default(),
                )?;
            }
            Ok::<_, crate::secret::CapacityExceeded>(())
        })
        .unwrap_or_else(|_| SecretText::copy_of("a phrase", ""))
    }

    /// Its entropy, 16 to 32 bytes, in a locked buffer.
    pub fn entropy(&self) -> Result<crate::secret::SecretBytes, PhraseError> {
        let (mut bytes, length) = self.mnemonic()?.to_entropy_array();
        let entropy = crate::secret::SecretBytes::copy_of("a phrase's entropy", &bytes[..length]);
        bytes.zeroize();
        Ok(entropy)
    }

    /// The bip39 crate's mnemonic of the phrase, for its seed and entropy.
    pub(crate) fn mnemonic(&self) -> Result<Mnemonic, PhraseError> {
        Mnemonic::parse_in_normalized(Language::English, &self.text())
            .map_err(|_| PhraseError::Checksum)
    }
}

impl fmt::Debug for Phrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        crate::secret::redacted(f, "a phrase")
    }
}

/// The English words of `text`, NFKD and lower case; refused for a count BIP39 does not have and a
/// word that is not in its list, named by its position.
pub fn canonical_words(text: &str) -> Result<Vec<String>, PhraseError> {
    // Wiped where a refusal drops them.
    let mut words = zeroize::Zeroizing::new(english_tokens(text));
    if !is_word_count(words.len()) {
        return Err(PhraseError::WordCount);
    }
    for (position, word) in words.iter().enumerate() {
        if index_of_english(word).is_none() {
            return Err(PhraseError::UnknownWord(position + 1));
        }
    }
    Ok(std::mem::take(&mut *words))
}

/// Whether `token`, digits and ? for unread ones, is word numbers run together: more digits than
/// the highest word number has, and no word number with leading zeros.
pub fn run_together_numbers(token: &str) -> bool {
    !token.is_empty()
        && token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'?')
        && token.len() > WORD_NUMBER_DIGITS
        && index_of_number(token).is_none()
}

/// The index, from 0, of a word number of a phrase; refused why it is none.
pub fn word_index_of_number(token: &str) -> Result<usize, PhraseError> {
    if run_together_numbers(token) {
        return Err(PhraseError::RunTogether);
    }
    if token.is_empty() || !token.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(PhraseError::NotDecimal);
    }
    index_of_number(token).ok_or(PhraseError::NotWordNumber)
}

/// The indexes of Unicode codes, four hexadecimal digits each, written apart or joined; a refusal
/// names the place, never the code.
pub fn unicode_indexes_of(text: &str) -> Result<Vec<usize>, PhraseError> {
    // The codes, their upper-case copies and the indexes are wiped on every way out, and the
    // indexes made at their room.
    let codes = zeroize::Zeroizing::new(
        complete_hex_units(text, UNICODE_CODE_DIGITS).ok_or(PhraseError::UnicodeCodes)?,
    );
    let mut indexes = zeroize::Zeroizing::new(Vec::with_capacity(codes.len()));
    for (place, code) in codes.iter().enumerate() {
        let upper = zeroize::Zeroizing::new(code.to_uppercase());
        indexes.push(index_of_unicode(&upper).ok_or(PhraseError::UnicodeNotWord(place + 1))?);
    }
    Ok(std::mem::take(&mut *indexes))
}

/// The word indexes, from 0 and in their order, that end a phrase of `prefix` (every word but the
/// last) with a valid checksum: one for each value of the entropy bits the last word holds, found
/// from the entropy rather than by checking 2,048 phrases.
pub fn valid_last_word_indexes(prefix: &[usize]) -> Result<Vec<usize>, PhraseError> {
    let word_count = prefix.len() + 1;
    check_word_count(word_count)?;
    // The known words' indexes, wiped where they end (CORE-24).
    let indexes: Zeroizing<Vec<u16>> = Zeroizing::new(
        prefix
            .iter()
            .map(|&index| u16::try_from(index).unwrap_or(u16::MAX))
            .collect(),
    );
    super::sizes::check_word_indexes(&indexes)?;
    let tail_bits = last_word_entropy_bits(word_count);
    let bytes = entropy_bytes(word_count);
    let mut found = Vec::with_capacity(1 << tail_bits);
    for tail in 0..(1_usize << tail_bits) {
        let mut entropy = [0_u8; 32];
        // The known words' 11 bits each, then the tail's bits.
        let mut bit = 0;
        let mut put = |value: usize, width: usize, entropy: &mut [u8; 32]| {
            for shift in (0..width).rev() {
                if (value >> shift) & 1 == 1 {
                    entropy[bit / 8] |= 0x80 >> (bit % 8);
                }
                bit += 1;
            }
        };
        for &index in prefix {
            put(index, 11, &mut entropy);
        }
        put(tail, tail_bits, &mut entropy);
        let mnemonic = Mnemonic::from_entropy_in(Language::English, &entropy[..bytes]);
        entropy.zeroize();
        let last = mnemonic
            .ok()
            .and_then(|mnemonic| mnemonic.word_indices().last())
            .ok_or(PhraseError::Checksum)?;
        found.push(last);
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABANDON: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

    #[test]
    fn a_phrase_is_checked_once_by_the_crate() {
        let phrase = Phrase::parse(&ABANDON.to_uppercase()).unwrap();
        assert_eq!(phrase.len(), 12);
        assert_eq!(&*phrase.text(), ABANDON);
        assert_eq!(format!("{phrase:?}"), "[a phrase: redacted]");
        let wrong = ABANDON.replace("about", "abandon");
        assert!(matches!(Phrase::parse(&wrong), Err(PhraseError::Checksum)));
        assert!(matches!(
            Phrase::parse("abandon zzz"),
            Err(PhraseError::WordCount)
        ));
        let unknown = ABANDON.replace("about", "aboutx");
        assert!(matches!(
            Phrase::parse(&unknown),
            Err(PhraseError::UnknownWord(12))
        ));
    }

    #[test]
    fn every_index_must_name_a_word_in_the_same_checked_phrase() {
        for count in super::super::sizes::WORD_COUNTS {
            let phrase = Phrase::of_entropy(&vec![0; entropy_bytes(count)]).unwrap();
            let valid: Vec<usize> = (0..count).map(|at| phrase.index(at).unwrap()).collect();
            assert_eq!(
                Phrase::of_indexes(&valid).unwrap().text().as_str(),
                phrase.text().as_str()
            );
            for place in 0..count {
                for invalid in [english().len(), usize::from(u16::MAX), usize::MAX] {
                    let mut indexes = valid.clone();
                    indexes[place] = invalid;
                    assert_eq!(
                        Phrase::of_indexes(&indexes).err(),
                        Some(PhraseError::UnknownWord(place + 1))
                    );
                }
            }
            for outside in [count, usize::MAX, 1 << (usize::BITS - 1)] {
                assert_eq!(phrase.index(outside), None);
            }
        }
        // Omitting twelve invalid words must not validate just the remaining twelve.
        let mut mixed = vec![0; 11];
        mixed.push(3);
        mixed.extend([2048; 12]);
        assert!(matches!(
            Phrase::of_indexes(&mixed),
            Err(PhraseError::UnknownWord(13))
        ));
    }

    #[test]
    fn the_valid_last_words_come_from_the_entropy() {
        let found = valid_last_word_indexes(&[0; 11]).unwrap();
        assert_eq!(found.len(), 128);
        assert_eq!(found.first().map(|&index| english()[index]), Some("about"));
    }

    #[test]
    fn word_numbers_and_codes_are_read_by_one_rule() {
        assert_eq!(word_index_of_number("2048"), Ok(2047));
        assert_eq!(word_index_of_number("12345"), Err(PhraseError::RunTogether));
        assert_eq!(word_index_of_number("0"), Err(PhraseError::NotWordNumber));
        assert_eq!(word_index_of_number("1a"), Err(PhraseError::NotDecimal));
        assert_eq!(unicode_indexes_of("7684 5728"), Ok(vec![0, 3]));
        assert_eq!(
            unicode_indexes_of("7684 0000"),
            Err(PhraseError::UnicodeNotWord(2))
        );
    }
}
