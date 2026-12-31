//! A candidate list (MnemoCode TS 0.1.0's `core/candidate-list.ts`, CAP-RECOVERY-CANDIDATE-LIST-
//! FORMAT): the MNCL bytes a search saves for the Discovery Scanner, every candidate's BIP39
//! entropy of one length, a BIP39 passphrase for all of them or one of each, a CRC-32, and zero
//! bytes to Padmé's length so that the size tells little of the count. The entropies and the
//! passphrases are held in locked buffers, wiped when dropped.

use std::fmt;

use super::admission::FileRefusal;
use crate::bip39::phrase::Phrase;
use crate::checksum::crc32;
use crate::refusal::{Refusal, RefusalKind};
use crate::search::plan::counting;
use crate::secret::{SecretBytes, SecretText};

/// The first bytes of every list.
const MAGIC: [u8; 4] = *b"MNCL";
/// The code of a list that cannot hold its candidates.
pub const TOO_MANY_FOR_LIST: &str = "core.candidate-list.too-many-for-list";
/// The format's version.
const VERSION: u8 = 1;
/// One passphrase for every candidate.
const GLOBAL_PASSPHRASE_FLAG: u8 = 0b01;
/// A passphrase field after every candidate.
const RECORD_PASSPHRASE_FLAG: u8 = 0b10;
/// The most candidates one list holds.
pub const MAX_CANDIDATE_RECORDS: usize = 1 << 19;
/// The longest passphrase, in UTF-8 bytes.
pub const MAX_PASSPHRASE_BYTES: usize = 256;
/// The candidates a search keeps: one more than a list holds, to tell that it overflowed.
pub const LIST_KEEP: usize = MAX_CANDIDATE_RECORDS + 1;

/// Whether one list holds `count` candidates.
#[must_use]
pub const fn candidate_list_holds(count: u64) -> bool {
    count <= MAX_CANDIDATE_RECORDS as u64
}
/// The entropy lengths of BIP39, in bytes.
const ENTROPY_LENGTHS: [usize; 5] = [16, 20, 24, 28, 32];
/// The header: magic, version, flags, entropy length and a 32-bit count.
const HEADER_BYTES: usize = MAGIC.len() + 3 + 4;
/// A passphrase's 16-bit length.
const LENGTH_BYTES: usize = 2;
/// The CRC-32 at the end of the content.
const CRC_BYTES: usize = 4;

/// The length Padmé pads `length` to: at most 12 % more, leaking O(log log) bits of it;
/// `usize::MAX` for a length so near it that the padded one would not fit (AUD-019-API002).
pub const fn padme_length(length: usize) -> usize {
    if length < 2 {
        return length;
    }
    let exponent = usize::BITS - 1 - length.leading_zeros();
    let exponent_bits = u32::BITS - 1 - exponent.leading_zeros() + 1;
    let step = 1_usize << (exponent - exponent_bits);
    match length.div_ceil(step).checked_mul(step) {
        Some(padded) => padded,
        None => usize::MAX,
    }
}

/// The largest list: every candidate at the longest entropy with the longest passphrase.
pub const MAX_CANDIDATE_LIST_BYTES: usize = padme_length(
    HEADER_BYTES
        + LENGTH_BYTES
        + MAX_PASSPHRASE_BYTES
        + MAX_CANDIDATE_RECORDS * (32 + LENGTH_BYTES + MAX_PASSPHRASE_BYTES)
        + CRC_BYTES,
);

/// The refusals of candidate lists, word for word as TS 0.1.0 writes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListError {
    /// A passphrase longer than [`MAX_PASSPHRASE_BYTES`]; what it is.
    PassphraseTooLong(String),
    /// No candidate, or more than a list holds.
    RecordCount,
    /// Entropies of more than one length, or of none of BIP39.
    EntropyLengths,
    /// The bytes end too soon.
    CutShort,
    /// A passphrase field of a wrong length.
    PassphraseLength,
    /// A passphrase field that is not UTF-8.
    PassphraseNotUtf8,
    /// Other first bytes.
    NotAList,
    /// Another version.
    Version(u8),
    /// Flags this version has not.
    UnknownFlags,
    /// An entropy length of none of BIP39.
    WrongEntropyLength,
    /// A record count of no list.
    WrongRecordCount,
    /// A CRC-32 that does not match.
    Damaged,
    /// Padding of another length or not zero.
    WrongPadding,
    /// A list larger than any.
    TooLarge,
    /// More candidates than a list holds: what to do instead.
    TooManyForList(String),
    /// A place past the list's last candidate: the binding's own refusal, as TS hands out an array.
    NoCandidate,
    /// The system did not give the memory for the candidates' passphrases or entropies.
    NoMemory,
}

impl fmt::Display for ListError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PassphraseTooLong(what) => {
                write!(f, "The {what} is longer than {MAX_PASSPHRASE_BYTES} bytes.")
            }
            Self::RecordCount => write!(
                f,
                "A candidate list holds 1 to {} records.",
                counting(MAX_CANDIDATE_RECORDS as u64)
            ),
            Self::EntropyLengths => {
                f.write_str("Every candidate must be BIP39 entropy of one length, 16 to 32 bytes.")
            }
            Self::CutShort => f.write_str("The candidate list is cut short."),
            Self::PassphraseLength => {
                f.write_str("A passphrase in the candidate list has a wrong length.")
            }
            Self::PassphraseNotUtf8 => {
                f.write_str("A passphrase in the candidate list is not valid UTF-8 text.")
            }
            Self::NotAList => f.write_str("This is not a MnemoCode candidate list."),
            Self::Version(version) => {
                write!(f, "Candidate list version {version} is not supported.")
            }
            Self::UnknownFlags => f.write_str("The candidate list has unknown flags."),
            Self::WrongEntropyLength => {
                f.write_str("The candidate list has a wrong entropy length.")
            }
            Self::WrongRecordCount => f.write_str("The candidate list has a wrong record count."),
            Self::Damaged => {
                f.write_str("The candidate list is damaged: its CRC-32 does not match.")
            }
            Self::WrongPadding => f.write_str("The candidate list has wrong padding."),
            Self::TooLarge => write!(
                f,
                "The plaintext candidate list exceeds the supported limit of {MAX_CANDIDATE_LIST_BYTES} bytes."
            ),
            Self::TooManyForList(advice) => write!(
                f,
                "More than {} candidates, more than one list holds: {advice}.",
                counting(MAX_CANDIDATE_RECORDS as u64)
            ),
            Self::NoMemory => {
                f.write_str("The system did not give the memory the candidate list needs.")
            }
            Self::NoCandidate => {
                f.write_str("The candidate list holds no candidate at this place.")
            }
        }
    }
}

impl std::error::Error for ListError {}

impl Refusal for ListError {
    fn code(&self) -> &'static str {
        match self {
            Self::PassphraseTooLong(_) => "core.candidate-list.longer-than-bytes",
            Self::RecordCount => "core.candidate-list.candidate-list-holds-1-records",
            Self::EntropyLengths => {
                "core.candidate-list.every-candidate-bip39-entropy-one-length-16-32"
            }
            Self::CutShort => "core.candidate-list.candidate-list-cut-short",
            Self::PassphraseLength => "core.candidate-list.passphrase-candidate-list-wrong-length",
            Self::PassphraseNotUtf8 => {
                "core.candidate-list.passphrase-candidate-list-not-valid-utf-8-text"
            }
            Self::NotAList => "core.candidate-list.not-mnemo-code-candidate-list",
            Self::Version(_) => "core.candidate-list.candidate-list-version-not-supported",
            Self::UnknownFlags => "core.candidate-list.candidate-list-unknown-flags",
            Self::WrongEntropyLength => "core.candidate-list.candidate-list-wrong-entropy-length",
            Self::WrongRecordCount => "core.candidate-list.candidate-list-wrong-record-count",
            Self::Damaged => "core.candidate-list.candidate-list-damaged-crc-32-does-not-match",
            Self::WrongPadding => "core.candidate-list.candidate-list-wrong-padding",
            Self::TooLarge => FileRefusal::PlaintextTooLarge.code(),
            Self::TooManyForList(_) => TOO_MANY_FOR_LIST,
            Self::NoCandidate => "core.candidate-list.no-candidate-at-place",
            Self::NoMemory => "core.candidate-list.no-memory",
        }
    }

    fn kind(&self) -> RefusalKind {
        match self {
            Self::NoCandidate => RefusalKind::Range,
            _ => RefusalKind::Error,
        }
    }
}

/// A list's candidates as a search keeps them: their entropies, one after another in one locked
/// buffer, a passphrase for all of them, and each one's where it has its own.
#[derive(Debug)]
pub struct CandidateList {
    entropies: SecretBytes,
    entropy_length: usize,
    passphrase: Option<SecretText>,
    own: Option<OwnPassphrases>,
}

/// The candidates' own passphrases, one after another in one owner, and where each lies in it: one
/// protected buffer however many candidates there are, as one each could take more mappings than
/// the system gives (AUD-019-API001).
struct OwnPassphrases {
    text: SecretText,
    /// Where each candidate's lies, from 0, and its length; 0 for none.
    spans: zeroize::Zeroizing<Vec<(usize, usize)>>,
}

/// Redacted: where the passphrases lie tells their lengths.
impl fmt::Debug for OwnPassphrases {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        crate::secret::redacted(f, "the candidates' passphrases")
    }
}

impl OwnPassphrases {
    /// The passphrases `each`, a candidate's or none, in one owner made to their whole size; none
    /// where no candidate has one; refused where the system does not give the memory.
    fn of(each: &[Option<&str>]) -> Result<Option<Self>, ListError> {
        if each.iter().all(|text| text.is_none_or(str::is_empty)) {
            return Ok(None);
        }
        let total = each.iter().flatten().map(|text| text.len()).sum();
        let mut bytes = SecretBytes::try_zeroed("the candidates' passphrases", total)
            .map_err(|_| ListError::NoMemory)?;
        let mut spans = zeroize::Zeroizing::new(with_room(each.len())?);
        let mut at = 0;
        for text in each {
            let text = text.unwrap_or("");
            bytes[at..at + text.len()].copy_from_slice(text.as_bytes());
            spans.push((at, text.len()));
            at += text.len();
        }
        let text = SecretText::from_bytes(bytes).map_err(|_| ListError::PassphraseNotUtf8)?;
        Ok(Some(Self { text, spans }))
    }

    /// The passphrase of the candidate `place`; none where it has none.
    fn get(&self, place: usize) -> Option<&str> {
        let &(start, length) = self.spans.get(place)?;
        (length > 0)
            .then(|| self.text.as_str().get(start..start + length))
            .flatten()
    }
}

/// Which passphrases a list holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListPassphrases {
    /// None.
    None,
    /// One for every candidate.
    List,
    /// One of each candidate's.
    Records,
}

/// `passphrase` held to the length of a list's; none for an empty one.
pub(super) fn checked_passphrase(
    passphrase: Option<&str>,
    what: &str,
) -> Result<Option<SecretText>, ListError> {
    match passphrase {
        None | Some("") => Ok(None),
        Some(text) if text.len() > MAX_PASSPHRASE_BYTES => {
            Err(ListError::PassphraseTooLong(what.to_owned()))
        }
        Some(text) => Ok(Some(SecretText::copy_of("a list's passphrase", text))),
    }
}

/// Refuses a BIP39 passphrase that a list could not hold.
pub fn check_list_passphrase(passphrase: &str) -> Result<(), ListError> {
    checked_passphrase(Some(passphrase), "BIP39 passphrase that the list stores").map(|_| ())
}

impl CandidateList {
    /// The list of `entropies`, each `entropy_length` bytes, the BIP39 `passphrase` of them all and
    /// `own`, each one's where it has its own; refused for no candidate or more than a list holds,
    /// entropies of other lengths, and a passphrase longer than a list takes; [`ListError::NoMemory`]
    /// where the system does not give the one buffer of the own passphrases.
    pub fn new(
        entropies: SecretBytes,
        entropy_length: usize,
        passphrase: Option<&str>,
        own: &[Option<&str>],
    ) -> Result<Self, ListError> {
        if !ENTROPY_LENGTHS.contains(&entropy_length)
            || !entropies.len().is_multiple_of(entropy_length)
        {
            return Err(ListError::EntropyLengths);
        }
        let count = entropies.len() / entropy_length;
        if count == 0 || count > MAX_CANDIDATE_RECORDS || (!own.is_empty() && own.len() != count) {
            return Err(ListError::RecordCount);
        }
        let passphrase = checked_passphrase(passphrase, "passphrase for all candidates")?;
        // Each held to a list's length first, then all copied into one owner.
        if let Some(place) = own
            .iter()
            .position(|text| text.is_some_and(|text| text.len() > MAX_PASSPHRASE_BYTES))
        {
            return Err(ListError::PassphraseTooLong(format!(
                "passphrase of candidate {}",
                place + 1
            )));
        }
        let own = OwnPassphrases::of(own)?;
        Ok(Self {
            entropies,
            entropy_length,
            passphrase,
            own,
        })
    }

    /// How many candidates it holds.
    pub fn count(&self) -> usize {
        self.entropies.len() / self.entropy_length
    }

    /// Which passphrases it holds.
    pub fn passphrases(&self) -> ListPassphrases {
        if self.own.is_some() {
            ListPassphrases::Records
        } else if self.passphrase.is_some() {
            ListPassphrases::List
        } else {
            ListPassphrases::None
        }
    }

    /// The candidate `place`, from 0: its phrase and its BIP39 passphrase; refused past the last.
    pub fn candidate(&self, place: usize) -> Result<(Phrase, &str), ListError> {
        if place >= self.count() {
            return Err(ListError::NoCandidate);
        }
        let start = place * self.entropy_length;
        let entropy = &self.entropies[start..start + self.entropy_length];
        let phrase = Phrase::of_entropy(entropy).map_err(|_| ListError::WrongEntropyLength)?;
        let own = self.own.as_ref().and_then(|own| own.get(place));
        let passphrase = own
            .or(self.passphrase.as_ref().map(SecretText::as_str))
            .unwrap_or("");
        Ok((phrase, passphrase))
    }

    /// The MNCL bytes of the list, in a locked buffer.
    pub fn encode(&self) -> SecretBytes {
        let per_record = self.own.is_some();
        let field =
            |text: Option<&SecretText>| text.map_or(0, |text| LENGTH_BYTES + text.as_str().len());
        let content = HEADER_BYTES
            + self.passphrase.as_ref().map_or(0, |text| field(Some(text)))
            + self.entropies.len()
            + self.own.as_ref().map_or(0, |own| {
                own.spans.len() * LENGTH_BYTES + own.text.as_str().len()
            });
        let total = padme_length(content + CRC_BYTES);
        let mut bytes = SecretBytes::zeroed("a candidate list", total);
        let mut at = 0;
        let mut put = |part: &[u8]| {
            bytes[at..at + part.len()].copy_from_slice(part);
            at += part.len();
        };
        put(&MAGIC);
        let flags = if self.passphrase.is_some() {
            GLOBAL_PASSPHRASE_FLAG
        } else {
            0
        } | if per_record {
            RECORD_PASSPHRASE_FLAG
        } else {
            0
        };
        put(&[
            VERSION,
            flags,
            u8::try_from(self.entropy_length).unwrap_or(0),
        ]);
        put(&u32::try_from(self.count()).unwrap_or(0).to_be_bytes());
        let text_field = |text: &str, put: &mut dyn FnMut(&[u8])| {
            put(&u16::try_from(text.len()).unwrap_or(0).to_be_bytes());
            put(text.as_bytes());
        };
        if let Some(passphrase) = &self.passphrase {
            text_field(passphrase.as_str(), &mut put);
        }
        for (place, entropy) in self.entropies.chunks(self.entropy_length).enumerate() {
            put(entropy);
            if per_record {
                text_field(
                    self.own
                        .as_ref()
                        .and_then(|own| own.get(place))
                        .unwrap_or(""),
                    &mut put,
                );
            }
        }
        let checksum = crc32(&bytes[..at]);
        bytes[at..at + CRC_BYTES].copy_from_slice(&checksum.to_be_bytes());
        bytes
    }

    /// The list `bytes` hold; refused for any part out of the format, checked whole before any
    /// secret is copied out, and with [`ListError::NoMemory`] where the system does not give its
    /// buffers.
    pub fn decode(bytes: &[u8]) -> Result<Self, ListError> {
        if bytes.len() > MAX_CANDIDATE_LIST_BYTES {
            return Err(ListError::TooLarge);
        }
        let mut reader = Reader { bytes, at: 0 };
        if reader.take(MAGIC.len())? != MAGIC {
            return Err(ListError::NotAList);
        }
        let [version, flags, entropy_length] = reader.array()?;
        if version != VERSION {
            return Err(ListError::Version(version));
        }
        if flags & !(GLOBAL_PASSPHRASE_FLAG | RECORD_PASSPHRASE_FLAG) != 0 {
            return Err(ListError::UnknownFlags);
        }
        let entropy_length = usize::from(entropy_length);
        if !ENTROPY_LENGTHS.contains(&entropy_length) {
            return Err(ListError::WrongEntropyLength);
        }
        let count = usize::try_from(u32::from_be_bytes(reader.array()?)).unwrap_or(usize::MAX);
        if count == 0 || count > MAX_CANDIDATE_RECORDS {
            return Err(ListError::WrongRecordCount);
        }
        let passphrase = if flags & GLOBAL_PASSPHRASE_FLAG == 0 {
            None
        } else {
            reader.passphrase(1)?
        };
        // The whole list is checked, to its checksum and padding, before any secret is copied out of
        // it; then each kind goes into one owner, made where the system gives the memory
        // (AUD-019-API001).
        let mut records = with_room(count)?;
        for _ in 0..count {
            let entropy = reader.take(entropy_length)?;
            let own = if flags & RECORD_PASSPHRASE_FLAG == 0 {
                None
            } else {
                reader.passphrase(0)?
            };
            records.push((entropy, own));
        }
        let content = reader.at;
        if u32::from_be_bytes(reader.array()?) != crc32(&bytes[..content]) {
            return Err(ListError::Damaged);
        }
        if bytes.len() != padme_length(reader.at)
            || bytes[reader.at..].iter().any(|&byte| byte != 0)
        {
            return Err(ListError::WrongPadding);
        }
        let mut entropies = SecretBytes::try_zeroed("candidate entropies", count * entropy_length)
            .map_err(|_| ListError::NoMemory)?;
        for (place, (entropy, _)) in records.iter().enumerate() {
            entropies[place * entropy_length..(place + 1) * entropy_length]
                .copy_from_slice(entropy);
        }
        let mut own = with_room(count)?;
        own.extend(records.iter().map(|&(_, own)| own));
        let passphrase = match passphrase {
            Some(text) => {
                let bytes = SecretBytes::try_copy_of("a list's passphrase", text.as_bytes())
                    .map_err(|_| ListError::NoMemory)?;
                Some(SecretText::from_bytes(bytes).map_err(|_| ListError::PassphraseNotUtf8)?)
            }
            None => None,
        };
        Ok(Self {
            entropies,
            entropy_length,
            passphrase,
            own: OwnPassphrases::of(&own)?,
        })
    }
}

/// An empty list with room for `count` items, refused where the system does not give the memory.
fn with_room<T>(count: usize) -> Result<Vec<T>, ListError> {
    let mut list = Vec::new();
    list.try_reserve_exact(count)
        .map_err(|_| ListError::NoMemory)?;
    Ok(list)
}

/// The bytes of a list, read from the start.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    /// The next `length` bytes; refused where the list ends before them.
    fn take(&mut self, length: usize) -> Result<&'a [u8], ListError> {
        let part = self
            .bytes
            .get(self.at..self.at + length)
            .ok_or(ListError::CutShort)?;
        self.at += length;
        Ok(part)
    }

    /// The next `N` bytes.
    fn array<const N: usize>(&mut self) -> Result<[u8; N], ListError> {
        self.take(N)?.try_into().map_err(|_| ListError::CutShort)
    }

    /// A passphrase field of at least `minimum` bytes, where it lies in the list; none for an empty
    /// one. Nothing is copied: the list is checked whole first.
    fn passphrase(&mut self, minimum: usize) -> Result<Option<&'a str>, ListError> {
        let length = usize::from(u16::from_be_bytes(self.array()?));
        if length < minimum || length > MAX_PASSPHRASE_BYTES {
            return Err(ListError::PassphraseLength);
        }
        if length == 0 {
            return Ok(None);
        }
        let text =
            std::str::from_utf8(self.take(length)?).map_err(|_| ListError::PassphraseNotUtf8)?;
        Ok(Some(text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padme_pads_by_a_few_percent() {
        assert_eq!(padme_length(2), 2);
        assert_eq!(padme_length(100), 104);
        assert_eq!(padme_length(1000), 1024);
        assert_eq!(padme_length(1025), 1088);
        // Near the largest length the padded one would not fit: the largest, not an overflow.
        assert_eq!(padme_length(usize::MAX - 1), usize::MAX);
    }

    #[test]
    fn a_list_comes_back_as_it_was_written() {
        let entropies = SecretBytes::copy_of("test entropies", &[0; 32]);
        let list = CandidateList::new(entropies, 16, Some("TREZOR"), &[None, Some("own")]).unwrap();
        let bytes = list.encode();
        assert_eq!(bytes.len(), padme_length(bytes.len()));
        let read = CandidateList::decode(&bytes).unwrap();
        assert_eq!(read.count(), 2);
        assert_eq!(read.passphrases(), ListPassphrases::Records);
        let (phrase, passphrase) = read.candidate(1).unwrap();
        assert_eq!(passphrase, "own");
        assert!(phrase.text().as_str().ends_with("about"));
        assert_eq!(read.candidate(0).unwrap().1, "TREZOR");
        let mut damaged = bytes.to_vec();
        damaged[20] ^= 1;
        assert_eq!(
            CandidateList::decode(&damaged).unwrap_err(),
            ListError::Damaged
        );
        assert_eq!(
            CandidateList::decode(b"MNCX").unwrap_err(),
            ListError::NotAList
        );
    }

    /// Many candidates of their own passphrases come back each with its own, all of them kept in
    /// one owner; a passphrase too long is named by its candidate (AUD-019-API001).
    #[test]
    fn many_own_passphrases_share_one_owner() {
        let count = 3000;
        let entropies = SecretBytes::copy_of("test entropies", &vec![0; 16 * count]);
        let texts: Vec<String> = (0..count).map(|place| format!("own {place}")).collect();
        let own: Vec<Option<&str>> = texts
            .iter()
            .enumerate()
            .map(|(place, text)| (place % 3 != 0).then_some(text.as_str()))
            .collect();
        let list = CandidateList::new(entropies, 16, Some("all"), &own).unwrap();
        let read = CandidateList::decode(&list.encode()).unwrap();
        // One owner for every own passphrase, with where each lies: not one owner each.
        assert_eq!(read.own.as_ref().map(|own| own.spans.len()), Some(count));
        for place in [0, 1, 2, 1500, count - 1] {
            let expected = own[place].unwrap_or("all");
            assert_eq!(read.candidate(place).unwrap().1, expected, "{place}");
        }
        let long = "x".repeat(MAX_PASSPHRASE_BYTES + 1);
        let entropies = SecretBytes::copy_of("test entropies", &[0; 32]);
        assert_eq!(
            CandidateList::new(entropies, 16, None, &[None, Some(&long)]).unwrap_err(),
            ListError::PassphraseTooLong("passphrase of candidate 2".to_owned())
        );
    }

    /// The largest passphrase is taken and read back, one byte more is refused, and the largest
    /// list is as long as the format makes it: 11 bytes of header, a passphrase of 256 for all, then
    /// 32 bytes and a passphrase of 256 for each of 524,288, and 4 of checksum, padded.
    #[test]
    fn the_limits_of_a_list_are_held_at_their_edge() {
        let longest = "x".repeat(MAX_PASSPHRASE_BYTES);
        let longer = "x".repeat(MAX_PASSPHRASE_BYTES + 1);
        assert_eq!(check_list_passphrase(&longest), Ok(()));
        assert_eq!(
            check_list_passphrase(&longer),
            Err(ListError::PassphraseTooLong(
                "BIP39 passphrase that the list stores".to_owned()
            ))
        );
        let entropies = SecretBytes::copy_of("test entropies", &[0; 32]);
        let list =
            CandidateList::new(entropies, 16, Some(&longest), &[None, Some(&longest)]).unwrap();
        let read = CandidateList::decode(&list.encode()).unwrap();
        for place in [0, 1] {
            assert_eq!(read.candidate(place).unwrap().1, longest);
        }
        assert_eq!(MAX_CANDIDATE_LIST_BYTES, 155_189_248);
        assert_eq!(
            CandidateList::decode(&vec![0; MAX_CANDIDATE_LIST_BYTES + 1]).unwrap_err(),
            ListError::TooLarge
        );
        assert_eq!(
            read.candidate(2).unwrap_err().kind(),
            RefusalKind::Range,
            "a place past the end"
        );
        let shown = format!("{:?}", read.own);
        assert!(!shown.contains("256"), "{shown}");
    }
}
