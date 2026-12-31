//! Repair words (an MNC2 record, docs/design/architect/adr/0013-repair-words.md): r words that a
//! Reed–Solomon code over GF(2^11) adds to the k words a backup stores, one word a symbol, so that a
//! few wrong or unreadable codes are put right without a search. The code is reed-solomon-core's
//! code by points: word i of the stored phrase at point i, the profile 256·m + k (m = 1 for
//! `direct`, 2 for `seedshift`) at point 1024, never written and supplied by the reader, and repair
//! word j at point 2047 − j. Any k + 1 of these symbols give the others; the profile makes a reading
//! in the wrong mode one wrong symbol, which the code finds where it has room.

use std::fmt;

use reed_solomon_core::{Code, CodeError, Correction, Field};

use crate::bip39::sizes::is_word_count;
use crate::modes::Mode;
use crate::refusal::Refusal;
use crate::secret::SecretVec;

/// The point of the profile, the symbol a reader supplies.
const PROFILE_POINT: u16 = 1024;
/// The point of repair word 0; repair word j lies at this point minus j.
const LAST_POINT: u16 = 2047;

/// How many repair words a record carries: three put right one wrong code and one unreadable, or
/// three unreadable; six, up to three wrong, six unreadable, or a mix where twice the wrong and once
/// the unreadable come to six at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Redundancy {
    /// Three repair words.
    Three,
    /// Six repair words.
    Six,
}

impl Redundancy {
    /// The number of repair words.
    pub const fn words(self) -> usize {
        match self {
            Self::Three => 3,
            Self::Six => 6,
        }
    }

    /// The redundancy of `words` repair words, where a record may carry that many.
    pub const fn of(words: usize) -> Option<Self> {
        match words {
            3 => Some(Self::Three),
            6 => Some(Self::Six),
            _ => None,
        }
    }
}

/// Why repair words could not be written or read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepairError {
    /// A mode without repair words: the Original Seedshift's.
    Mode,
    /// A word count no phrase has.
    WordCount,
    /// A number of repair words other than 3 or 6.
    Count,
    /// A form whose codes take no repair words: colors.
    Form,
    /// Not as many codes as the words and the repair words.
    Places {
        /// The codes given.
        given: usize,
        /// The words and the repair words.
        expected: usize,
    },
    /// Fewer readable codes than the phrase has words.
    TooFewReadable {
        /// The readable codes.
        read: usize,
        /// The words of the phrase.
        needed: usize,
    },
    /// No list of words within the code's reach agrees with the codes.
    Unresolved,
    /// The candidate agrees with another mode: the codes were perhaps written in it.
    OtherMode {
        /// The mode the candidate agrees with.
        mode: Mode,
        /// The places replaced besides, from 0, which make it more than a wrong mode.
        replaced: Vec<usize>,
    },
    /// The system gave no memory for the code's work.
    Memory,
}

impl fmt::Display for RepairError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mode => f.write_str(
                "Repair words are written only in the modes direct and seedshift; the Original Seedshift has none.",
            ),
            Self::WordCount => f.write_str("Repair words go with 12, 15, 18, 21 or 24 words."),
            Self::Count => f.write_str("Repair words are 3 or 6."),
            Self::Form => {
                f.write_str("Repair words go with the forms english, indexes and unicode.")
            }
            Self::Places { given, expected } => write!(
                f,
                "These are {given} codes; with the repair words the backup has {expected}. Mark an unreadable code with ? in its place."
            ),
            Self::TooFewReadable { read, needed } => write!(
                f,
                "Only {read} codes can be read; at least {needed}, as many as the seed phrase has words, are needed."
            ),
            Self::Unresolved => f.write_str(
                "The codes do not agree with any seed phrase within the repair words' reach: too many are wrong or unreadable, or the number of words, the repair words or the mode is not the one written.",
            ),
            Self::OtherMode { mode, replaced } if replaced.is_empty() => write!(
                f,
                "The codes agree with the mode {}: check in which mode the backup was made.",
                mode.id()
            ),
            Self::OtherMode { mode, replaced } => write!(
                f,
                "The codes agree with the mode {} if the codes at places {} are also replaced: check in which mode the backup was made, and those codes.",
                mode.id(),
                places_text(replaced)
            ),
            Self::Memory => f.write_str("The system gave no memory for the repair words."),
        }
    }
}

impl std::error::Error for RepairError {}

impl Refusal for RepairError {
    fn code(&self) -> &'static str {
        match self {
            Self::Mode => "repair.mode",
            Self::WordCount => "repair.word-count",
            Self::Count => "repair.count",
            Self::Form => "repair.form",
            Self::Places { .. } => "repair.places",
            Self::TooFewReadable { .. } => "repair.too-few-readable",
            Self::Unresolved => "repair.unresolved",
            Self::OtherMode { .. } => "repair.other-mode",
            Self::Memory => "repair.memory",
        }
    }
}

/// Places counted from 1, as a person reads them: "2, 5 and 13".
pub fn places_text(places: &[usize]) -> String {
    let numbers: Vec<String> = places.iter().map(|place| (place + 1).to_string()).collect();
    match numbers.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// The code's failure that a valid request can still meet.
fn code_failure(error: CodeError) -> RepairError {
    match error {
        CodeError::Memory => RepairError::Memory,
        // Every other failure is a request this module never makes: points, lengths and symbols
        // are checked before.
        _ => RepairError::Unresolved,
    }
}

/// The profile of `mode` with `words` words: 256·m + k.
fn profile(mode: Mode, words: usize) -> Result<u16, RepairError> {
    let m = match mode {
        Mode::Direct => 1,
        Mode::Seedshift => 2,
        Mode::SeedshiftLegacy | Mode::SeedshiftLegacyValid => return Err(RepairError::Mode),
    };
    if !is_word_count(words) {
        return Err(RepairError::WordCount);
    }
    // At most 2·256 + 24, well inside the field.
    Ok(m * 256 + words as u16)
}

/// The mode a profile names with `words` words, where it names one.
fn mode_of(profile: u16, words: usize) -> Option<Mode> {
    if usize::from(profile & 0xFF) != words {
        return None;
    }
    match profile >> 8 {
        1 => Some(Mode::Direct),
        2 => Some(Mode::Seedshift),
        _ => None,
    }
}

/// The point of place `place` of a record of `words` words: the word's own for a word, 2047 − j for
/// repair word j.
fn point(place: usize, words: usize) -> u16 {
    if place < words {
        place as u16
    } else {
        LAST_POINT - (place - words) as u16
    }
}

/// The code of `words` words and the profile.
fn code(words: usize) -> Result<Code, RepairError> {
    Code::new(Field::Gf2048, words + 1).map_err(code_failure)
}

/// The repair words of the stored words `stored`, word indexes as the backup holds them (after the
/// dates in `seedshift`), for `mode`.
pub fn repair_words(
    stored: &[u16],
    mode: Mode,
    redundancy: Redundancy,
) -> Result<SecretVec<u16>, RepairError> {
    let words = stored.len();
    let profile = profile(mode, words)?;
    let mut bytes = SecretVec::new(vec![0_u8; 2 * (words + 1)]);
    for (place, index) in stored.iter().enumerate() {
        bytes[2 * place..2 * place + 2].copy_from_slice(&index.to_be_bytes());
    }
    bytes[2 * words..].copy_from_slice(&profile.to_be_bytes());
    let sources: Vec<(u16, &[u8])> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .enumerate()
        .map(|(place, symbol)| {
            let at = if place < words {
                place as u16
            } else {
                PROFILE_POINT
            };
            (at, symbol.as_slice())
        })
        .collect();
    let targets: Vec<u16> = (0..redundancy.words())
        .map(|j| LAST_POINT - j as u16)
        .collect();
    let made = code(words)?
        .rebuild(&sources, &targets)
        .map_err(code_failure)?;
    let mut repair = SecretVec::with_capacity(made.len());
    for symbol in &made {
        let index = u16::from_be_bytes([symbol[0], symbol[1]]);
        // Room for every repair word was taken above.
        let _kept = repair.push(index);
    }
    Ok(repair)
}

/// The mode and the repair words that `codes`, word indexes that nothing says to end with repair
/// words, agree with exactly; none where they agree with none. Other codes do so by a chance of
/// about one in 2^32 for three repair words.
pub fn agreeing(codes: &[u16]) -> Result<Option<(Mode, Redundancy)>, RepairError> {
    for redundancy in [Redundancy::Three, Redundancy::Six] {
        let Some((stored, written)) = codes
            .len()
            .checked_sub(redundancy.words())
            .filter(|words| is_word_count(*words))
            .and_then(|words| codes.split_at_checked(words))
        else {
            continue;
        };
        for mode in [Mode::Direct, Mode::Seedshift] {
            if repair_words(stored, mode, redundancy)?[..] == *written {
                return Ok(Some((mode, redundancy)));
            }
        }
    }
    Ok(None)
}

/// What a reading with repair words gave: the stored words, and what was done to have them.
pub struct Repaired {
    /// The k words the backup stores, word indexes.
    pub stored: SecretVec<u16>,
    /// The places replaced, from 0: their codes were read and are not those of the candidate.
    pub replaced: Vec<usize>,
    /// The places filled, from 0: their codes were unreadable.
    pub filled: Vec<usize>,
    /// The codes rebuilt for the places filled, in their order, repair words included.
    pub filled_codes: SecretVec<u16>,
    /// The places read, of the words and the repair words.
    pub read: usize,
    /// The places read beyond the words, less twice the places replaced: what was left to check the
    /// candidate with. Zero or less once it was spent on replacements.
    pub margin: isize,
}

/// Redacted: it holds the stored words.
impl fmt::Debug for Repaired {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Repaired")
            .field("replaced", &self.replaced)
            .field("filled", &self.filled)
            .field("read", &self.read)
            .field("margin", &self.margin)
            .finish_non_exhaustive()
    }
}

/// The stored words of a record of `words` words and `redundancy` repair words in `mode`, from its
/// codes as word indexes, in place, `None` where a code is unreadable.
pub fn read(
    places: &[Option<u16>],
    mode: Mode,
    words: usize,
    redundancy: Redundancy,
) -> Result<Repaired, RepairError> {
    let profile = profile(mode, words)?;
    let expected = words + redundancy.words();
    if places.len() != expected {
        return Err(RepairError::Places {
            given: places.len(),
            expected,
        });
    }
    let readable: Vec<usize> = (0..expected)
        .filter(|place| places[*place].is_some())
        .collect();
    if readable.len() < words {
        return Err(RepairError::TooFewReadable {
            read: readable.len(),
            needed: words,
        });
    }
    // The readable codes, then the profile, two bytes a symbol.
    let mut bytes = SecretVec::new(vec![0_u8; 2 * (readable.len() + 1)]);
    for (slot, place) in readable.iter().enumerate() {
        let index = places[*place].unwrap_or_default();
        bytes[2 * slot..2 * slot + 2].copy_from_slice(&index.to_be_bytes());
    }
    let last = bytes.len() - 2;
    bytes[last..].copy_from_slice(&profile.to_be_bytes());
    let points: Vec<u16> = readable
        .iter()
        .map(|place| point(*place, words))
        .chain([PROFILE_POINT])
        .collect();
    let code = code(words)?;
    let correction = {
        let mut shards: Vec<(u16, &mut [u8])> = points
            .iter()
            .copied()
            .zip(
                bytes
                    .as_chunks_mut::<2>()
                    .0
                    .iter_mut()
                    .map(|symbol| symbol.as_mut_slice()),
            )
            .collect();
        code.correct(&mut shards).map_err(code_failure)?
    };
    let changed: Vec<usize> = match correction {
        Correction::Unchecked | Correction::Agrees => Vec::new(),
        Correction::Corrected(counts) => counts
            .iter()
            .enumerate()
            .filter(|(_, count)| **count > 0)
            .map(|(slot, _)| slot)
            .collect(),
        Correction::Unresolved { .. } => return Err(RepairError::Unresolved),
    };
    let profile_slot = readable.len();
    let replaced: Vec<usize> = changed
        .iter()
        .filter(|slot| **slot != profile_slot)
        .map(|slot| readable[*slot])
        .collect();
    if changed.contains(&profile_slot) {
        let found = u16::from_be_bytes([bytes[last], bytes[last + 1]]);
        return Err(match mode_of(found, words) {
            Some(other) if other != mode => RepairError::OtherMode {
                mode: other,
                replaced,
            },
            _ => RepairError::Unresolved,
        });
    }
    let filled: Vec<usize> = (0..expected)
        .filter(|place| places[*place].is_none())
        .collect();
    // Every place that could not be read is rebuilt, repair words included.
    let mut filled_codes = SecretVec::with_capacity(filled.len());
    let mut stored = SecretVec::with_capacity(words);
    {
        let symbols = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|symbol| symbol.as_slice());
        let shards: Vec<(u16, &[u8])> = points.iter().copied().zip(symbols).collect();
        let missing: Vec<u16> = filled.iter().map(|place| point(*place, words)).collect();
        let rebuilt = code.rebuild(&shards, &missing).map_err(code_failure)?;
        for symbol in &rebuilt {
            // Room for every place filled was taken above.
            let _kept = filled_codes.push(u16::from_be_bytes([symbol[0], symbol[1]]));
        }
        for place in 0..words {
            let index = match readable.iter().position(|read| *read == place) {
                Some(slot) => u16::from_be_bytes([bytes[2 * slot], bytes[2 * slot + 1]]),
                None => filled
                    .iter()
                    .position(|missing| *missing == place)
                    .and_then(|at| filled_codes.get(at).copied())
                    .unwrap_or_default(),
            };
            // Room for every word was taken above.
            let _kept = stored.push(index);
        }
    }
    let read = readable.len();
    let margin = read as isize - words as isize - 2 * replaced.len() as isize;
    Ok(Repaired {
        stored,
        replaced,
        filled,
        filled_codes,
        read,
        margin,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_count_or_form_of_repair_words_carries_its_code() {
        assert_eq!(RepairError::Count.code(), "repair.count");
        assert_eq!(RepairError::Count.to_string(), "Repair words are 3 or 6.");
        assert_eq!(RepairError::Form.code(), "repair.form");
        assert!(Redundancy::of(4).is_none() && Redundancy::of(0).is_none());
        assert_eq!(Redundancy::of(3).map(Redundancy::words), Some(3));
    }

    /// The vectors of the design agreed with Codex (msg/mnemocode-repair/007): the stored words,
    /// then the six repair words in `direct` and in `seedshift`, indexes in hex.
    const VECTORS: [(&[u16], [u16; 6], [u16; 6]); 4] = [
        (
            &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x003],
            [0x149, 0x532, 0x7A3, 0x25B, 0x1F8, 0x089],
            [0x0FB, 0x480, 0x611, 0x3E9, 0x218, 0x369],
        ),
        (
            &[
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x066,
            ],
            [0x62F, 0x7D1, 0x105, 0x5C0, 0x1AB, 0x5C1],
            [0x51A, 0x4E4, 0x230, 0x6F5, 0x29E, 0x6F4],
        ),
        (
            &[
                0x7FF, 0x7FF, 0x7FF, 0x7FF, 0x7FF, 0x7FF, 0x7FF, 0x7FF, 0x7FF, 0x7FF, 0x7FF, 0x7F5,
            ],
            [0x47B, 0x56E, 0x20D, 0x612, 0x00A, 0x72C],
            [0x5C9, 0x4DC, 0x3BF, 0x7A0, 0x3EA, 0x4CC],
        ),
        (
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
            [0x1A4, 0x3AC, 0x1E1, 0x5F7, 0x31E, 0x32C],
            [0x016, 0x21E, 0x053, 0x445, 0x0FE, 0x0CC],
        ),
    ];

    fn places(stored: &[u16], repair: &[u16]) -> Vec<Option<u16>> {
        stored.iter().chain(repair).copied().map(Some).collect()
    }

    #[test]
    fn repair_words_are_those_of_the_agreed_design() {
        for (stored, direct, seedshift) in VECTORS {
            assert_eq!(
                &*repair_words(stored, Mode::Direct, Redundancy::Six).unwrap(),
                &direct
            );
            assert_eq!(
                &*repair_words(stored, Mode::Seedshift, Redundancy::Six).unwrap(),
                &seedshift
            );
            // The first three are those of three repair words.
            assert_eq!(
                &*repair_words(stored, Mode::Direct, Redundancy::Three).unwrap(),
                &direct[..3]
            );
        }
    }

    /// Codes written with repair words are known as such in either mode; with one code changed, or
    /// of a phrase alone, they are not (AUD-028-FUN004).
    #[test]
    fn codes_that_agree_with_their_repair_words_are_known() {
        for (stored, direct, seedshift) in VECTORS {
            for (mode, repair) in [(Mode::Direct, direct), (Mode::Seedshift, seedshift)] {
                for redundancy in [Redundancy::Three, Redundancy::Six] {
                    let mut codes = [stored, &repair[..redundancy.words()]].concat();
                    assert_eq!(agreeing(&codes), Ok(Some((mode, redundancy))));
                    codes[0] ^= 1;
                    assert_eq!(agreeing(&codes), Ok(None));
                }
            }
            assert_eq!(agreeing(stored), Ok(None));
        }
        assert_eq!(agreeing(&[]), Ok(None));
    }

    #[test]
    fn a_wrong_code_and_an_unreadable_one_are_put_right_at_the_bound() {
        let (stored, direct, _) = VECTORS[0];
        let mut given = places(stored, &direct[..3]);
        given[2] = Some(0x155);
        given[13] = None;
        let repaired = read(&given, Mode::Direct, 12, Redundancy::Three).unwrap();
        assert_eq!(&*repaired.stored, stored);
        assert_eq!(repaired.replaced, [2]);
        assert_eq!(repaired.filled, [13]);
        assert_eq!((repaired.read, repaired.margin), (14, 0));
    }

    #[test]
    fn a_reading_in_the_wrong_mode_names_the_mode_that_agrees() {
        let (stored, _, seedshift) = VECTORS[0];
        let given = places(stored, &seedshift[..3]);
        assert_eq!(
            read(&given, Mode::Direct, 12, Redundancy::Three).unwrap_err(),
            RepairError::OtherMode {
                mode: Mode::Seedshift,
                replaced: Vec::new()
            }
        );
    }

    #[test]
    fn repeated_values_keep_the_distance_of_the_code() {
        let stored = [0x2DE; 12];
        let repair = repair_words(&stored, Mode::Direct, Redundancy::Six).unwrap();
        assert_eq!(&*repair, &[0x76A, 0x76A, 0x76A, 0x76A, 0x3D0, 0x3D0]);
        // Three wrong codes are still put right.
        let mut given = places(&stored, &repair);
        for place in [0, 5, 11] {
            given[place] = Some(0x001);
        }
        let repaired = read(&given, Mode::Direct, 12, Redundancy::Six).unwrap();
        assert_eq!(&*repaired.stored, &stored);
        assert_eq!(repaired.replaced, [0, 5, 11]);
    }

    #[test]
    fn a_reading_past_the_reach_or_short_of_codes_is_refused() {
        let (stored, direct, _) = VECTORS[3];
        let given = places(stored, &direct[..3]);
        assert!(matches!(
            read(&given[..14], Mode::Direct, 12, Redundancy::Three),
            Err(RepairError::Places {
                given: 14,
                expected: 15
            })
        ));
        let mut unreadable = given.clone();
        for place in [0, 1, 2, 3] {
            unreadable[place] = None;
        }
        assert_eq!(
            read(&unreadable, Mode::Direct, 12, Redundancy::Three).unwrap_err(),
            RepairError::TooFewReadable {
                read: 11,
                needed: 12
            }
        );
        let mut wrong = given;
        wrong[0] = Some(0x100);
        wrong[1] = Some(0x100);
        assert!(read(&wrong, Mode::Direct, 12, Redundancy::Three).is_err());
        assert_eq!(
            repair_words(stored, Mode::SeedshiftLegacy, Redundancy::Three).unwrap_err(),
            RepairError::Mode
        );
        assert_eq!(
            repair_words(&stored[..11], Mode::Direct, Redundancy::Three).unwrap_err(),
            RepairError::WordCount
        );
    }

    #[test]
    fn places_read_as_a_person_counts_them() {
        assert_eq!(places_text(&[1]), "2");
        assert_eq!(places_text(&[1, 4, 12]), "2, 5 and 13");
    }
}
