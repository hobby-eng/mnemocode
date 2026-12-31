//! An encoded backup (MnemoCode TS 0.1.0's `core/encoded-backup.ts`,
//! CAP-PHRASE-FORMATS-ENCODED-BACKUP, -ENCODED-FINGERPRINT, -SHORTER-PHRASES,
//! -LAST-WORD-REPLACEMENT-READING): codes of a phrase in one form and one mode, checked once as
//! that mode writes them and held as word indexes that are wiped when dropped; written as codes, as
//! a [`record`] or as [`json`], and decoded with the dates.

pub mod json;
pub mod re_encoding;
pub mod record;

use std::fmt;

use zeroize::Zeroizing;

use crate::bip32::{Bip32Error, ExtendedKey};
use crate::bip39::phrase::Phrase;
use crate::bip39::sizes::{WORD_COUNTS, checksum_bits, is_word_count, word_counts_text};
use crate::dates::{Date, maximum_dates};
use crate::forms::{Form, FormError};
use crate::modes::seedshift::{self, Indexes, Masked, Unmasked};
use crate::modes::{DateWords, Mode, ModeError};
use crate::refusal::Refusal;
use crate::secret::SecretText;
use record::{RecordError, serialize_record};

/// The refusals of backups, word for word as TS 0.1.0 writes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackupError {
    /// Codes of a count no phrase has: the count, the form's unit.
    CodeCount(usize, &'static str),
    /// A form always masked, given without a mask.
    FormAlwaysMasked,
    /// Codes that give several phrases, decoded as one.
    GivesSeveral,
    /// A last word that does not fit the codes' own, given for codes that do not take one.
    LastWord,
    /// Another number of words given than the codes hold.
    WordsDiffer {
        /// The words given.
        given: usize,
        /// The words the codes hold.
        held: usize,
    },
    /// The form's refusal.
    Form(FormError),
    /// The mode's refusal.
    Mode(ModeError),
    /// The record's refusal.
    Record(RecordError),
}

impl fmt::Display for BackupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CodeCount(count, unit) => write!(f, "These are {count} {unit}; an encoded seed phrase has {}.", word_counts_text()),
            Self::FormAlwaysMasked => f.write_str("English words and word numbers are always masked: unmasked, they are the seed phrase itself. Choose a Seedshift, or Unicode codes or colors."),
            Self::GivesSeveral => f.write_str("These Original Seedshift codes can give two phrases: take their candidates."),
            Self::WordsDiffer { given, held } => write!(
                f,
                "These codes hold {held} words, not the {given} words given."
            ),
            Self::LastWord => f.write_str("This is not the last word that Encode named: it does not fit the last word of the backup."),
            Self::Form(error) => error.fmt(f),
            Self::Mode(error) => error.fmt(f),
            Self::Record(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for BackupError {}

impl Refusal for BackupError {
    fn code(&self) -> &'static str {
        match self {
            Self::CodeCount(..) => "core.encoded-backup.encoded-seed-phrase",
            Self::FormAlwaysMasked => "core.encoded-backup.form-always-masked",
            Self::GivesSeveral => "core.encoded-backup.codes-give-several-phrases",
            Self::LastWord => "core.encoded-backup.last-word-does-not-fit",
            Self::WordsDiffer { .. } => "core.encoded-backup.words-differ",
            Self::Form(error) => error.code(),
            Self::Mode(error) => error.code(),
            Self::Record(error) => error.code(),
        }
    }

    fn kind(&self) -> crate::refusal::RefusalKind {
        match self {
            Self::Form(error) => error.kind(),
            Self::Mode(error) => error.kind(),
            _ => crate::refusal::RefusalKind::Error,
        }
    }
}

impl From<FormError> for BackupError {
    fn from(error: FormError) -> Self {
        Self::Form(error)
    }
}

impl From<ModeError> for BackupError {
    fn from(error: ModeError) -> Self {
        Self::Mode(error)
    }
}

/// What encoding gave: the backup, the masked result, and with the Original Seedshift the last word
/// its shift gave, which a last word keeping the checksum replaced in the backup and which Decode
/// asks for to give back the phrase exactly.
pub struct Encoding {
    /// The backup.
    pub backup: Backup,
    /// The masked result written.
    pub masked: Masked,
    /// The Original Seedshift's own last word, an index.
    pub original_last_word: Option<u16>,
}

/// Redacted: it holds the codes and the word to remember.
impl fmt::Debug for Encoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        crate::secret::redacted(f, "an encoding")
    }
}

impl Encoding {
    /// The result written.
    pub const fn result(&self) -> &Masked {
        &self.masked
    }
}

/// An encoded backup.
#[derive(Debug)]
pub struct Backup {
    indexes: Indexes,
    form: Form,
    mode: Mode,
}

impl Backup {
    /// The backup of `indexes` in `form` and `mode`; refused for a count no phrase has and codes the
    /// mode cannot have written.
    pub fn of(indexes: &[u16], form: Form, mode: Mode) -> Result<Self, BackupError> {
        if !is_word_count(indexes.len()) {
            return Err(BackupError::CodeCount(indexes.len(), form.unit()));
        }
        let mode = mode.for_codes(indexes);
        let held = Indexes::new(indexes.to_vec());
        mode.check_codes(&held)?;
        Ok(Self {
            indexes: held,
            form,
            mode,
        })
    }

    /// The backup that `text` writes in `form` and `mode`.
    pub fn read(text: &str, form: Form, mode: Mode) -> Result<Self, BackupError> {
        let indexes = Indexes::new(form.read(text)?);
        Self::of(indexes.as_slice(), form, mode)
    }

    /// Refuses what no encoding allows: a form always masked without a mask.
    pub fn check_encodable(mode: Mode, form: Option<Form>) -> Result<(), BackupError> {
        if form.is_some_and(Form::always_masked) && !mode.masked() {
            return Err(BackupError::FormAlwaysMasked);
        }
        Ok(())
    }

    /// Encodes `phrase` with `dates` in `form` and `mode`.
    pub fn encode(
        phrase: &Phrase,
        dates: &[Date],
        form: Form,
        mode: Mode,
    ) -> Result<Encoding, BackupError> {
        Self::check_encodable(mode, Some(form))?;
        mode.check_date_count(dates.len(), false, DateWords::Codes)?;
        let masked = mode.encode(phrase, dates)?;
        let original_last_word =
            if matches!(mode, Mode::SeedshiftLegacy | Mode::SeedshiftLegacyValid) {
                seedshift::mask_legacy(phrase, dates)
                    .map_err(ModeError::from)?
                    .shifted
                    .as_slice()
                    .last()
                    .copied()
            } else {
                None
            };
        let backup = Self::of(masked.shifted.as_slice(), form, mode)?;
        Ok(Encoding {
            backup,
            masked,
            original_last_word,
        })
    }

    /// The same codes in another mode.
    pub fn with_mode(&self, mode: Mode) -> Result<Self, BackupError> {
        Self::of(self.indexes.as_slice(), self.form, mode)
    }

    /// Its mode.
    pub const fn mode(&self) -> Mode {
        self.mode
    }

    /// Its form.
    pub const fn form(&self) -> Form {
        self.form
    }

    /// Its word indexes.
    pub fn indexes(&self) -> &[u16] {
        self.indexes.as_slice()
    }

    /// Its word count.
    pub fn words(&self) -> usize {
        self.indexes.as_slice().len()
    }

    /// Whether complete dates still leave several phrases.
    pub const fn gives_several(&self) -> bool {
        self.mode.gives_several()
    }

    /// The encoded fingerprint: the master fingerprint of the codes read as a phrase, with no
    /// passphrase; none where they are no valid phrase, as the Original Seedshift's usually are not.
    /// Compared with the one encode showed, it shows a mistyped code before any date is typed.
    pub fn fingerprint(&self) -> Result<Option<[u8; 4]>, Bip32Error> {
        // In the direct mode the indexes are the phrase's: wiped where they end (CORE-24).
        let all: Zeroizing<Vec<usize>> = Zeroizing::new(
            self.indexes()
                .iter()
                .map(|&index| usize::from(index))
                .collect(),
        );
        let Ok(phrase) = Phrase::of_indexes(&all) else {
            return Ok(None);
        };
        Ok(Some(ExtendedKey::of_phrase(&phrase, "")?.fingerprint()?))
    }

    /// Its codes in its form.
    pub fn text(&self) -> Result<SecretText, BackupError> {
        Ok(self.form.codes(self.indexes())?)
    }

    /// Its record.
    pub fn record(&self) -> Result<SecretText, BackupError> {
        let record = serialize_record(self.mode, self.form, self.text()?.as_str());
        // Taken: the record's string is wiped once it is copied (CORE-24).
        Ok(SecretText::take(
            "record",
            record.map_err(BackupError::Record)?,
        ))
    }

    /// The phrase it holds under `dates`; refused where the mode gives several.
    pub fn decode(&self, dates: &[Date]) -> Result<Unmasked, BackupError> {
        if self.gives_several() {
            return Err(BackupError::GivesSeveral);
        }
        self.mode
            .undo(&self.indexes, dates)?
            .into_iter()
            .next()
            .ok_or(BackupError::GivesSeveral)
    }

    /// The phrase it holds under `dates` with `word` as the last word the Original Seedshift gave,
    /// which Encode named: refused unless the codes are the Original Seedshift's with a last word
    /// keeping the checksum, and the word differs from theirs only in the checksum bits.
    pub fn decode_with_last_word(
        &self,
        dates: &[Date],
        word: u16,
    ) -> Result<Unmasked, BackupError> {
        let codes = self.indexes();
        let free = checksum_bits(codes.len());
        let last = codes.last().copied().unwrap_or(0);
        if self.mode != Mode::SeedshiftLegacyValid || word >> free != last >> free {
            return Err(BackupError::LastWord);
        }
        let mut given = codes.to_vec();
        if let Some(place) = given.last_mut() {
            *place = word;
        }
        let given = Indexes::new(given);
        Ok(seedshift::unmask_legacy(&given, dates).map_err(ModeError::from)?)
    }

    /// Every phrase its codes and complete `dates` give.
    pub fn candidates(&self, dates: &[Date]) -> Result<Vec<Unmasked>, BackupError> {
        Ok(self.mode.undo(&self.indexes, dates)?)
    }

    /// The shorter phrases at its start that `dates` decode to a valid phrase, each with its word
    /// count; a start that takes fewer dates than given, or lacks the checksum its mode keeps, is
    /// left out, and any other refusal passes on.
    pub fn shorter_phrases(&self, dates: &[Date]) -> Result<Vec<(usize, Unmasked)>, BackupError> {
        if self.gives_several() {
            return Ok(Vec::new());
        }
        let mut found = Vec::new();
        // A start that takes fewer dates than given cannot have been written with them.
        let starts = WORD_COUNTS
            .into_iter()
            .filter(|&words| words < self.words() && dates.len() <= maximum_dates(words));
        for words in starts {
            let start = match Self::of(&self.indexes()[..words], self.form, self.mode) {
                Ok(start) => start,
                Err(BackupError::Mode(ModeError::MissingChecksum(_))) => continue,
                Err(error) => return Err(error),
            };
            // An Original Seedshift start written by Encode gives one or two phrases.
            let results = if start.gives_several() {
                start.candidates(dates)?
            } else {
                vec![start.decode(dates)?]
            };
            found.extend(
                results
                    .into_iter()
                    .filter(|result| result.checksum_valid)
                    .map(|result| (words, result)),
            );
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABANDON: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

    // AUD-008-SEC003: an encoding prints neither its codes nor the last word to remember.
    #[test]
    fn an_encoding_of_the_original_seedshift_prints_as_redacted() {
        let phrase = Phrase::parse(ABANDON).unwrap();
        let date = crate::dates::parse_date("23-09-2026").unwrap();
        let encoding =
            Backup::encode(&phrase, &[date], Form::Indexes, Mode::SeedshiftLegacy).unwrap();
        assert!(encoding.original_last_word.is_some());
        assert_eq!(format!("{encoding:?}"), "[an encoding: redacted]");
        assert_eq!(format!("{encoding:#?}"), "[an encoding: redacted]");
    }

    #[test]
    fn its_codes_and_its_record_stay_in_owners_that_print_as_redacted() {
        let phrase = Phrase::parse(ABANDON).unwrap();
        let encoding = Backup::encode(&phrase, &[], Form::Unicode, Mode::Direct).unwrap();
        let text = encoding.backup.text().unwrap();
        let record = encoding.backup.record().unwrap();
        assert!(text.as_str().starts_with("76847684"));
        let expected = format!("MNC1:direct:unicode:{}", text.as_str());
        assert_eq!(record.as_str(), expected);
        assert!(!format!("{text:?} {record:?}").contains("7684"));
    }

    #[test]
    fn a_backup_encodes_and_decodes_its_phrase() {
        let phrase = Phrase::parse(ABANDON).unwrap();
        let dates = [Date::new(2020, 5, 17).unwrap()];
        let encoding = Backup::encode(&phrase, &dates, Form::Unicode, Mode::Seedshift).unwrap();
        let read = Backup::read(
            encoding.backup.text().unwrap().as_str(),
            Form::Unicode,
            Mode::Seedshift,
        )
        .unwrap();
        let decoded = read.decode(&dates).unwrap();
        assert!(decoded.checksum_valid);
        assert_eq!(decoded.recovered.as_slice()[11], 3);
        assert!(
            read.record()
                .unwrap()
                .starts_with("MNC1:seedshift:unicode:")
        );
        assert!(read.fingerprint().unwrap().is_some());
        assert_eq!(
            Backup::encode(&phrase, &[], Form::English, Mode::Direct).err(),
            Some(BackupError::FormAlwaysMasked)
        );
    }

    #[test]
    fn shorter_starts_that_take_fewer_dates_are_left_out() {
        let words24 = format!("{} art", "abandon ".repeat(23).trim_end());
        let phrase = Phrase::parse(&words24).unwrap();
        let dates: Vec<Date> = (1..=6)
            .map(|day| Date::new(2000, 1, day).unwrap())
            .collect();
        let backup = Backup::encode(&phrase, &dates, Form::Indexes, Mode::SeedshiftLegacy)
            .unwrap()
            .backup;
        assert!(backup.shorter_phrases(&dates).is_ok());
    }

    #[test]
    fn the_direct_fingerprint_is_the_wallet_s() {
        let phrase = Phrase::parse(ABANDON).unwrap();
        let backup = Backup::encode(&phrase, &[], Form::Unicode, Mode::Direct)
            .unwrap()
            .backup;
        assert_eq!(
            backup.fingerprint().unwrap(),
            Some([0x73, 0xc5, 0xda, 0x0a])
        );
    }
}
