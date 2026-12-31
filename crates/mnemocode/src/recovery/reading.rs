//! How a backup that a person types, pastes or loads is read before its dates: its MNC1 header, its
//! mode and form (from the record, the host or every form that fits), a share given in place of
//! codes, and then the codes. Front ends ask in between; the rules and their lines are here. Its
//! messages name places, counts, modes and forms, never a code.

use std::fmt;
use zeroize::Zeroizing;

use super::marked::{MarkedError, MissingCodes};
use crate::backup::record::{Layout, RecordError, parse_record};
use crate::backup::{Backup, BackupError};
use crate::bip39::sizes::{SizesError, WORD_NUMBER_RANGE, check_word_count};
use crate::forms::Form;
use crate::forms::detection::detect;
use crate::modes::Mode;
use crate::refusal::{Refusal, RefusalKind};
use crate::repair::{self, Redundancy, RepairError};
use crate::secret::{SecretText, SecretVec};
#[cfg(feature = "sskr")]
use crate::sskr::forms::read_share;
#[cfg(feature = "sskr")]
use crate::sskr::repair::reading::MarkedReading;
#[cfg(feature = "sskr")]
use crate::sskr::set::SetError;
#[cfg(feature = "sskr")]
use crate::sskr::typed::ShareInput;
use crate::text::codes::{code_tokens, with_joined_marks_hint};
#[cfg(feature = "sskr")]
use crate::text::space::trim;
use crate::text::words::places_named;

/// Why codes fit no form.
const FIT_NO_FORM: &str = "These codes fit no form of an encoded seed phrase";
/// Unknown bits of a marked share below which its solution settles that the text is a share: its
/// CRC-32 alone is 32 bits, and its version, length and layout add some 20 more.
#[cfg(feature = "sskr")]
const SURE_SHARE_UNKNOWN_BITS: usize = 32;

/// The refusals of a backup as given, word for word as TS 0.1.0 writes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadingError {
    /// A header that cannot be read.
    Record(RecordError),
    /// A record without Seedshift where only Seedshift will do.
    SeedshiftOnly,
    /// A Shamir share where an encoded seed phrase was asked for: the host's reader of shares.
    Share(String),
    /// Codes that the likely form reads, yet fit no form as a whole.
    FitNoForm,
    /// Marked codes that fit no form, with a hint where they are run together.
    MarkedFitNoForm(String),
    /// Codes that read but for those marked with ?, named by their places.
    Marked(String),
    /// An element that is no code of the form the others are in, at its place from 1.
    NotACode(Form, usize),
    /// A length of a phrase that none has.
    Sizes(SizesError),
    /// What the codes refuse.
    Backup(BackupError),
    /// More parts than a set has shares.
    #[cfg(feature = "sskr")]
    Set(SetError),
    /// What the repair words refuse.
    Repair(RepairError),
    /// Words of the phrase given that are not those the record names.
    RepairWords {
        /// The words given.
        given: usize,
        /// The words the record names.
        named: usize,
    },
}

impl fmt::Display for ReadingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Record(error) => error.fmt(f),
            Self::SeedshiftOnly => {
                f.write_str("Date recovery is available only for records created with Seedshift.")
            }
            Self::Share(reader) => write!(
                f,
                "This is a Shamir share, not an encoded seed phrase: {reader} reads it."
            ),
            Self::FitNoForm => write!(f, "{FIT_NO_FORM}."),
            Self::MarkedFitNoForm(message) => f.write_str(message),
            Self::Marked(places) => {
                write!(f, "{places}: marked with ?, and every code is needed here.")
            }
            Self::NotACode(form, place) => write!(
                f,
                "The code at place {place} is no {}: check it against the backup.",
                match form {
                    Form::Indexes => format!("word number from {}", WORD_NUMBER_RANGE.through()),
                    _ => "Unicode code of a word, four hexadecimal digits".to_owned(),
                }
            ),
            Self::Sizes(error) => error.fmt(f),
            Self::Backup(error) => error.fmt(f),
            #[cfg(feature = "sskr")]
            Self::Set(error) => error.fmt(f),
            Self::Repair(error) => error.fmt(f),
            Self::RepairWords { given, named } => write!(
                f,
                "The record holds {named} words and repair words after them, not {given} words."
            ),
        }
    }
}

impl std::error::Error for ReadingError {}

impl Refusal for ReadingError {
    fn code(&self) -> &'static str {
        match self {
            Self::Record(error) => error.code(),
            Self::SeedshiftOnly => {
                "core.backup-reading.date-recovery-available-only-records-created-seedshift"
            }
            Self::Share(_) => "core.backup-reading.shamir-share-not-encoded-seed-phrase-reads",
            Self::FitNoForm => "core.backup-reading.codes-fit-no-form",
            Self::MarkedFitNoForm(_) => "core.backup-reading.marked-codes-fit-no-form",
            Self::Marked(_) => "core.backup-reading.codes-marked",
            Self::NotACode(..) => "core.backup-reading.not-a-code",
            Self::Sizes(error) => error.code(),
            Self::Backup(error) => error.code(),
            #[cfg(feature = "sskr")]
            Self::Set(error) => error.code(),
            Self::Repair(error) => error.code(),
            Self::RepairWords { .. } => "core.backup-reading.repair-words-differ",
        }
    }

    fn kind(&self) -> RefusalKind {
        match self {
            Self::Record(error) => error.kind(),
            Self::Sizes(error) => error.kind(),
            Self::Backup(error) => error.kind(),
            #[cfg(feature = "sskr")]
            Self::Set(error) => error.kind(),
            _ => RefusalKind::Error,
        }
    }
}

impl From<RecordError> for ReadingError {
    fn from(error: RecordError) -> Self {
        Self::Record(error)
    }
}

impl From<RepairError> for ReadingError {
    fn from(error: RepairError) -> Self {
        Self::Repair(error)
    }
}

impl From<BackupError> for ReadingError {
    fn from(error: BackupError) -> Self {
        Self::Backup(error)
    }
}

/// What a host reads a backup for.
#[derive(Clone, Copy, Debug)]
pub struct ReadingRules<'a> {
    /// Only a Seedshift backup will do, as for a search of forgotten date digits.
    pub seedshift_only: bool,
    /// Where the host reads Shamir shares, for the refusal of a share typed here.
    pub share_reader: &'a str,
    /// The words of the seed phrase, where the person gave them: only the codes of so many words
    /// from the start are read, as printed cards end with decoys.
    pub words: Option<usize>,
}

/// What a text given in place of an encoded seed phrase is: a Shamir share, or either a share or
/// the codes, which only the person can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareKind {
    /// A Shamir share.
    Share,
    /// A share or the codes.
    Either,
}

/// What the repair words of a backup did before its codes were read: the places they replaced and
/// filled, and what was left to check the candidate with (crate::repair).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepairReport {
    /// The words and the repair words.
    pub layout: Layout,
    /// The places replaced, from 0.
    pub replaced: Vec<usize>,
    /// The places filled, from 0.
    pub filled: Vec<usize>,
    /// The places read.
    pub read: usize,
    /// The places read beyond the words, less twice the places replaced.
    pub margin: isize,
}

/// One backup as given, before its codes are read: the text and its record header.
#[derive(Debug)]
pub struct BackupReading {
    record: Option<(Mode, Form)>,
    text: SecretText,
    words: Option<usize>,
    repair: Option<RepairReport>,
}

impl BackupReading {
    /// Reads the record header of `text`, if it has one, and refuses at once what no answer to a
    /// later question can mend: a header that cannot be read, a record without Seedshift where only
    /// Seedshift will do, a Shamir share where an encoded seed phrase was asked for, and rules
    /// whose `words` no phrase has.
    pub fn of(text: &str, rules: ReadingRules<'_>) -> Result<Self, ReadingError> {
        if let Some(words) = rules.words {
            check_word_count(words).map_err(ReadingError::Sizes)?;
        }
        let record = parse_record(text)?;
        if record
            .as_ref()
            .is_some_and(|record| !record.mode.masked() && rules.seedshift_only)
        {
            return Err(ReadingError::SeedshiftOnly);
        }
        if let Some(record) = &record
            && let Some(layout) = record.repair
        {
            if let Some(given) = rules.words.filter(|given| *given != layout.words) {
                return Err(ReadingError::RepairWords {
                    given,
                    named: layout.words,
                });
            }
            return Self::repaired(record.payload, record.mode, record.form, layout);
        }
        let payload = record.as_ref().map_or(text, |record| record.payload);
        // A share's own checksum makes a phrase's codes read as one only by a chance of about one
        // in four billion; a record header says it is no share.
        #[cfg(feature = "sskr")]
        if record.is_none() && read_share(payload).is_ok() {
            return Err(ReadingError::Share(rules.share_reader.to_owned()));
        }
        Ok(Self {
            record: record.map(|record| (record.mode, record.form)),
            text: SecretText::copy_of("a backup", payload),
            words: rules.words,
            repair: None,
        })
    }

    /// The codes `codes` of a backup with repair words, in `mode` and `form` and of `layout`, as
    /// the record or the person names them: put right by the repair words, then read as the codes
    /// of the words alone. A code that cannot be read is a ? in its place.
    pub fn repaired(
        codes: &str,
        mode: Mode,
        form: Form,
        layout: Layout,
    ) -> Result<Self, ReadingError> {
        let places = form.places(codes).map_err(BackupError::Form)?;
        let repaired = repair::read(&places, mode, layout.words, layout.redundancy)?;
        let text = form.codes(&repaired.stored).map_err(BackupError::Form)?;
        Ok(Self {
            record: Some((mode, form)),
            text,
            words: None,
            repair: Some(RepairReport {
                layout,
                replaced: repaired.replaced,
                filled: repaired.filled,
                read: repaired.read,
                margin: repaired.margin,
            }),
        })
    }

    /// What the repair words did, for a backup that has them.
    pub const fn repair(&self) -> Option<&RepairReport> {
        self.repair.as_ref()
    }

    /// The text of the codes in `form`: with the words of the phrase given, only the codes of so
    /// many words from the start; all of them otherwise. A working copy, wiped where it ends.
    fn payload_in(&self, form: Form) -> Zeroizing<String> {
        Zeroizing::new(match self.words {
            Some(words) => form.leading_codes(self.text.as_str(), words),
            None => self.text.as_str().to_owned(),
        })
    }

    /// The text in the record's form, or the form its characters most likely are.
    fn likely_payload(&self) -> Zeroizing<String> {
        let form = self
            .record
            .map_or_else(|| Form::likely(self.text.as_str()), |(_, form)| form);
        self.payload_in(form)
    }

    /// The forms that `found` finds the codes to fit, each tried on its own leading codes where the
    /// words of the phrase were given.
    fn fitting(&self, found: impl Fn(&str) -> Vec<Form>) -> Vec<Form> {
        if self.words.is_none() {
            return found(self.text.as_str());
        }
        Form::ALL
            .into_iter()
            .filter(|&form| found(&self.payload_in(form)).contains(&form))
            .collect()
    }

    /// Whether `text`, given in place of an encoded seed phrase, holds Shamir shares: a share where
    /// it reads only as one, either where it reads as both, none otherwise or with a record header.
    /// Marked text counts as a share where one share reading has a solution. A file or paste is
    /// split first, so later shares are not taken for decoy codes.
    #[cfg(feature = "sskr")]
    pub fn share_kind(text: &str) -> Result<Option<ShareKind>, ReadingError> {
        if parse_record(text)?.is_some() {
            return Ok(None);
        }
        // Copies of the text, wiped on every way out (AUD-019-SEC001).
        let parts =
            zeroize::Zeroizing::new(ShareInput::parts_of_text(text).map_err(ReadingError::Set)?);
        if parts.len() > 1 {
            let mut possible = None;
            for part in parts.iter() {
                match Self::share_kind(part)? {
                    Some(ShareKind::Share) => return Ok(Some(ShareKind::Share)),
                    kind => possible = possible.or(kind),
                }
            }
            return Ok(possible);
        }
        let part = parts.first().map_or(text, String::as_str);
        if read_share(part).is_ok() {
            return Ok(Some(ShareKind::Share));
        }
        if !MissingCodes::marked(part) {
            return Ok(None);
        }
        let Ok(readings) = MarkedReading::of(trim(part)) else {
            return Ok(None);
        };
        let unknown_bits: Vec<usize> = readings
            .iter()
            .filter_map(MarkedReading::space)
            .map(|space| space.unknown_bits())
            .collect();
        if unknown_bits.is_empty() {
            return Ok(None);
        }
        // A share's checksum and layout are more than 50 bits of rules: marks of up to 32 unknown
        // bits that still meet them leave no doubt, while text of another kind meets them by chance
        // only.
        if unknown_bits
            .iter()
            .any(|&bits| bits <= SURE_SHARE_UNKNOWN_BITS)
        {
            return Ok(Some(ShareKind::Share));
        }
        Ok(Some(if MissingCodes::forms(part).is_empty() {
            ShareKind::Share
        } else {
            ShareKind::Either
        }))
    }

    /// Whether the text has an MNC1 record header, which names the mode and the form.
    pub const fn has_record(&self) -> bool {
        self.record.is_some()
    }

    /// The mode of the codes: the record's, or `given` by the host; none when neither names it.
    pub fn mode(&self, given: Option<Mode>) -> Option<Mode> {
        self.record.map(|(mode, _)| mode).or(given)
    }

    /// The line that says that the record names another mode than `given`.
    pub fn mode_conflict(&self, given: Option<Mode>) -> Option<String> {
        mode_conflict_of(self.record.map(|(mode, _)| mode), given)
    }

    /// The line that says that the record holds codes of another form than `given`.
    pub fn form_conflict(&self, given: Option<Form>) -> Option<String> {
        form_conflict_of(self.record.map(|(_, form)| form), given)
    }

    /// The form that is named, before any is detected: the record's, which wins over `given`.
    fn named_form(&self, given: Option<Form>) -> Option<Form> {
        self.record.map(|(_, form)| form).or(given)
    }

    /// The forms that the codes may be in: the record's, or `given`, or every form that they fit,
    /// of which the host asks for one when there are several. Codes that fit no form are refused as
    /// [`BackupReading::told_by_place`] tells it, or as the form that most of them are in refuses
    /// them, naming places or the count only; codes that this form reads, but that fit no form as a
    /// whole, are refused as such. 27 and 30 codes that end with repair words are in the form they
    /// agree in, for [`BackupReading::unsaid_repair`] to tell.
    pub fn forms(&self, given: Option<Form>) -> Result<Vec<Form>, ReadingError> {
        if let Some(forms) = self.named_or_fitting(given, detect) {
            return Ok(forms);
        }
        let likely = self.likely_payload();
        let nearest = Form::nearest(&likely);
        if let Some(refusal) = refused_by_place(&likely, nearest) {
            return Err(refusal);
        }
        if matches!(self.unsaid_repair(nearest), Ok(Some(_))) {
            return Ok(vec![nearest]);
        }
        if self.marked() {
            return Err(self.marks_unread());
        }
        Backup::read(&likely, nearest, Mode::Direct)?;
        Err(ReadingError::FitNoForm)
    }

    /// Why the codes, which [`BackupReading::codes`] refuses in `form`, do not read, where some are
    /// marked with ? or one is no code of that form: named by their places; none otherwise.
    pub fn told_by_place(&self, form: Form) -> Option<ReadingError> {
        refused_by_place(&self.payload_in(form), form)
    }

    /// Whether `text`, given where the words of a seed phrase were asked for, is the codes of an
    /// encoded seed phrase in a form other than words: complete, or marked with ?. A host that
    /// reads words then says where codes are read instead.
    pub fn is_codes(text: &str) -> bool {
        let forms = if MissingCodes::marked(text) {
            MissingCodes::forms(text)
        } else {
            detect(text)
        };
        forms.iter().any(|form| !form.written_in_words())
    }

    /// The form that the record or `given` names, or those that `fit` finds; none where none fits.
    fn named_or_fitting(
        &self,
        given: Option<Form>,
        fit: impl Fn(&str) -> Vec<Form>,
    ) -> Option<Vec<Form>> {
        if let Some(named) = self.named_form(given) {
            return Some(vec![named]);
        }
        let fitting = self.fitting(fit);
        (!fitting.is_empty()).then_some(fitting)
    }

    /// Whether the codes mark some that cannot be read, to be searched.
    pub fn marked(&self) -> bool {
        if self.record.is_none() && self.words.is_some() {
            // Hexadecimal Color Unicode also looks like word Unicode: a fitting form, rather than
            // that guess, decides which codes precede the decoys when no record names the form.
            let fitting = self.fitting(MissingCodes::forms);
            if !fitting.is_empty() {
                return fitting
                    .into_iter()
                    .any(|form| MissingCodes::marked(&self.payload_in(form)));
            }
        }
        MissingCodes::marked(&self.likely_payload())
    }

    /// The forms that the marked codes may be in: the record's, or `given`, or every form that they
    /// fit. Marked codes that fit no form are refused, with a hint where they are run together.
    pub fn marked_forms(&self, given: Option<Form>) -> Result<Vec<Form>, ReadingError> {
        if let Some(forms) = self.named_or_fitting(given, MissingCodes::forms) {
            return Ok(forms);
        }
        Err(self.marks_unread())
    }

    /// The refusal of marked codes that fit no form.
    fn marks_unread(&self) -> ReadingError {
        ReadingError::MarkedFitNoForm(with_joined_marks_hint(
            &format!("{FIT_NO_FORM}: mark each code that cannot be read with ?, in its place."),
            self.text.as_str(),
        ))
    }

    /// The marked codes in `form`, taken as not masked until the host gives their mode. Fewer than
    /// the words given are refused, as [`BackupReading::codes`] refuses them.
    pub fn missing_codes(&self, form: Form) -> Result<MissingCodes, MarkedError> {
        let codes = MissingCodes::read(&self.payload_in(form), form, Mode::Direct)?;
        match self.words {
            Some(given) if given != codes.word_count() => Err(MarkedError::WordsDiffer {
                given,
                held: codes.word_count(),
            }),
            _ => Ok(codes),
        }
    }

    /// The codes in `form`, held to the rules that need no mode: their count, that of the words
    /// given, and that each is a code of that form. The host then gives them their mode, which may
    /// find the checksum missing. Codes of fewer words than given have lost some, and those left
    /// may pass as another phrase.
    pub fn codes(&self, form: Form) -> Result<Backup, BackupError> {
        let backup = Backup::read(&self.payload_in(form), form, Mode::Direct)?;
        match self.words {
            Some(given) if given != backup.words() => Err(BackupError::WordsDiffer {
                given,
                held: backup.words(),
            }),
            _ => Ok(backup),
        }
    }

    /// The mode and the repair words that the codes in `form` agree with although neither a record
    /// nor the words of the phrase tell of any; none otherwise. A host asks before it reads all the
    /// codes as the phrase's: one of 32 such lists passes the checksum as another phrase.
    pub fn unsaid_repair(&self, form: Form) -> Result<Option<(Mode, Redundancy)>, ReadingError> {
        if self.record.is_some() || self.words.is_some() {
            return Ok(None);
        }
        // Colors have no code for each word, and no repair words.
        if matches!(form, Form::Colors | Form::ColorsUnicode) {
            return Ok(None);
        }
        if let Some(refusal) = self.told_by_place(form) {
            return Err(refusal);
        }
        // Read without their count: 24 words with three or six repair words are 27 or 30 codes,
        // which no phrase has.
        let codes = form.places(self.text.as_str()).map_err(BackupError::Form)?;
        let mut indexes = SecretVec::with_capacity(codes.len());
        for index in codes.iter().flatten() {
            // Room for every code was taken above.
            let _kept = indexes.push(*index);
        }
        Ok(repair::agreeing(&indexes)?)
    }
}

/// The places of `text` marked with ?, where all the others read and are as many as no phrase has, as
/// those with repair words may be; none for codes run together, whose marks cannot be counted.
fn unread_places(text: &str, form: Form) -> Option<String> {
    let codes = form.places(text).ok()?;
    let written = Zeroizing::new(code_tokens(text)).len();
    let marks = codes.iter().enumerate().filter(|(_, code)| code.is_none());
    let marks: Vec<usize> = marks.map(|(place, _)| place + 1).collect();
    (written == codes.len()).then(|| places_named(form.place_name(), &marks))
}

/// The refusal of the codes `text` in `form` that names places: those marked with ?, where all the
/// others read, or the first element that is no code of the form.
fn refused_by_place(text: &str, form: Form) -> Option<ReadingError> {
    if MissingCodes::marked(text) {
        let places = match MissingCodes::read(text, form, Mode::Direct) {
            Ok(codes) => Some(codes.places_text()),
            Err(_) => unread_places(text, form),
        };
        if let Some(places) = places {
            return Some(ReadingError::Marked(places));
        }
    }
    form.misread_place(text)
        .map(|place| ReadingError::NotACode(form, place))
}

/// The line that says that a record made with `recorded` was given another mode, `given`, or none
/// when either is missing or they agree.
pub fn mode_conflict_of(recorded: Option<Mode>, given: Option<Mode>) -> Option<String> {
    let (recorded, given) = (recorded?, given?);
    // The two ways of the Original Seedshift are one mode, as a record names it.
    (recorded.id() != given.id()).then(|| {
        format!(
            "The record was made with {}, not with {}.",
            recorded.name(),
            given.name()
        )
    })
}

/// The same for the form of the codes.
pub fn form_conflict_of(recorded: Option<Form>, given: Option<Form>) -> Option<String> {
    let (recorded, given) = (recorded?, given?);
    (recorded != given).then(|| {
        format!(
            "The record holds {} codes, not {}.",
            recorded.name(),
            given.name()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::record::serialize_record;

    const TWELVE: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
    const RULES: ReadingRules<'static> = ReadingRules {
        seedshift_only: false,
        share_reader: "the Shares tab",
        words: None,
    };

    #[test]
    fn a_record_names_its_mode_and_form() {
        let record = serialize_record(Mode::Seedshift, Form::English, TWELVE).unwrap();
        let reading = BackupReading::of(&record, RULES).unwrap();
        assert!(reading.has_record());
        assert_eq!(reading.mode(Some(Mode::Direct)), Some(Mode::Seedshift));
        assert_eq!(reading.forms(Some(Form::Colors)).unwrap(), [Form::English]);
        assert!(reading.mode_conflict(Some(Mode::Direct)).is_some());
        assert_eq!(reading.mode_conflict(Some(Mode::Seedshift)), None);
        assert_eq!(
            reading.form_conflict(Some(Form::Colors)).as_deref(),
            Some("The record holds english codes, not colors.")
        );
    }

    /// Codes that fit no form are refused by the place of the first that is marked or is no code of
    /// the form the others are in, never as unknown English words; codes run together with marks,
    /// whose places cannot be told, are said how to mark (AUD-029-UI002).
    #[test]
    fn codes_that_fit_no_form_are_refused_by_place() {
        let stored = Form::English.read(TWELVE).unwrap();
        let refused = |form: Form, place: usize, code: &str| {
            // Colors have no code for each word alone.
            let written = form.word_codes(&stored);
            let written = written.unwrap_or_else(|| form.codes(&stored).unwrap());
            let mut codes: Vec<&str> = written.as_str().split(' ').collect();
            codes[place] = code;
            let text = codes.join(" ");
            let reading = BackupReading::of(&text, RULES).unwrap();
            let refusal = reading.forms(None).unwrap_err();
            assert_eq!(reading.told_by_place(form), Some(refusal.clone()));
            refusal
        };
        let marks = [
            (Form::Unicode, "Code 5: marked"),
            (Form::Indexes, "Code 5: marked"),
            // A color stands for parts of two words, which are named.
            (Form::Colors, "Words 7 and 8: marked"),
        ];
        for (form, told) in marks {
            let marked = refused(form, 4, "?");
            assert_eq!(marked.code(), "core.backup-reading.codes-marked");
            assert!(marked.to_string().starts_with(told), "{marked}");
        }
        for form in [Form::Unicode, Form::Indexes] {
            let wrong = refused(form, 4, "zz9");
            assert_eq!(wrong.code(), "core.backup-reading.not-a-code");
            assert!(wrong.to_string().contains("at place 5 "), "{wrong}");
        }
        let unicode = Form::Unicode.word_codes(&stored).unwrap();
        let joined = unicode
            .as_str()
            .replace(' ', "")
            .replacen("5728", "????", 1);
        let reading = BackupReading::of(&joined, RULES).unwrap();
        let refusal = reading.forms(None).unwrap_err();
        assert!(matches!(refusal, ReadingError::MarkedFitNoForm(_)));
        assert!(refusal.to_string().contains("write the codes apart"));
    }

    /// 27 and 30 codes are no phrase's, and yet are known to end with repair words; the count itself
    /// is refused only where they agree with none (AUD-029-UI003).
    #[test]
    fn codes_past_a_phrase_s_count_are_known_by_their_repair_words() {
        use crate::repair::{Redundancy, repair_words};
        let phrase = crate::self_check::vectors::PUBLIC_MNEMONIC_24;
        let stored = Form::English.read(phrase).unwrap();
        for redundancy in [Redundancy::Three, Redundancy::Six] {
            for form in [Form::English, Form::Unicode, Form::Indexes] {
                let repair = repair_words(&stored, Mode::Direct, redundancy).unwrap();
                let mut all: Vec<u16> = stored.iter().chain(repair.iter()).copied().collect();
                let codes = form.word_codes(&all).unwrap();
                let reading = BackupReading::of(codes.as_str(), RULES).unwrap();
                assert_eq!(reading.forms(None).unwrap(), [form]);
                let unsaid = reading.unsaid_repair(form);
                assert_eq!(unsaid, Ok(Some((Mode::Direct, redundancy))));
                // One that is marked is named as such, as in a phrase's count.
                let mut marked: Vec<&str> = codes.as_str().split(' ').collect();
                marked[4] = "?";
                let reading = BackupReading::of(&marked.join(" "), RULES).unwrap();
                let refusal = reading.forms(None).unwrap_err();
                assert_eq!(
                    refusal.code(),
                    "core.backup-reading.codes-marked",
                    "{form:?}"
                );
                all[0] += 1;
                let codes = form.word_codes(&all).unwrap();
                let reading = BackupReading::of(codes.as_str(), RULES).unwrap();
                assert_eq!(reading.unsaid_repair(form), Ok(None));
                assert!(matches!(
                    reading.forms(None).unwrap_err(),
                    ReadingError::Backup(BackupError::CodeCount(..) | BackupError::Form(_))
                ));
            }
        }
    }

    #[test]
    fn a_record_with_repair_words_is_put_right_before_it_is_read() {
        use crate::backup::record::serialize_repair_record;
        use crate::repair::{Redundancy, repair_words};
        let stored = Form::English.read(TWELVE).unwrap();
        let layout = Layout {
            words: 12,
            redundancy: Redundancy::Three,
        };
        let repair = repair_words(&stored, Mode::Direct, layout.redundancy).unwrap();
        let all: Vec<u16> = stored.iter().chain(repair.iter()).copied().collect();
        let codes = Form::Unicode.word_codes(&all).unwrap();
        let record =
            serialize_repair_record(Mode::Direct, Form::Unicode, layout, codes.as_str()).unwrap();
        // The second code read wrong and the last one unreadable.
        let mut written: Vec<&str> = record.split(' ').collect();
        let wrong = if written[1] == "5728" { "7684" } else { "5728" };
        written[1] = wrong;
        let last = written.len() - 1;
        written[last] = "?";
        let damaged = written.join(" ");
        let reading = BackupReading::of(&damaged, RULES).unwrap();
        let report = reading.repair().unwrap();
        assert_eq!(
            (report.replaced.as_slice(), report.filled.as_slice()),
            (&[1][..], &[14][..])
        );
        assert_eq!((report.read, report.margin), (14, 0));
        let expected = Form::Unicode.codes(&stored).unwrap();
        assert_eq!(reading.text.as_str(), expected.as_str());
        assert_eq!(reading.mode(None), Some(Mode::Direct));
        // The codes without their record: known to end with repair words until a word is said
        // (AUD-028-FUN004).
        let (_, codes) = record.rsplit_once(':').unwrap();
        let reading = BackupReading::of(codes, RULES).unwrap();
        let unsaid = reading.unsaid_repair(Form::Unicode);
        assert_eq!(unsaid, Ok(Some((Mode::Direct, Redundancy::Three))));
        for words in [12, 15] {
            let rules = ReadingRules {
                words: Some(words),
                ..RULES
            };
            let reading = BackupReading::of(codes, rules).unwrap();
            assert_eq!(reading.unsaid_repair(Form::Unicode), Ok(None));
        }
        // The words given must be the record's.
        let rules = ReadingRules {
            words: Some(15),
            ..RULES
        };
        assert_eq!(
            BackupReading::of(&record, rules).unwrap_err(),
            ReadingError::RepairWords {
                given: 15,
                named: 12
            }
        );
    }

    #[test]
    fn a_record_without_seedshift_is_refused_where_only_seedshift_will_do() {
        let record = serialize_record(Mode::Direct, Form::English, TWELVE).unwrap();
        let rules = ReadingRules {
            seedshift_only: true,
            ..RULES
        };
        assert_eq!(
            BackupReading::of(&record, rules).unwrap_err(),
            ReadingError::SeedshiftOnly
        );
    }

    /// The words given are those of the codes, or of the first of them: codes of fewer words are not
    /// read as a shorter phrase (AUD-028-FUN006).
    #[test]
    fn codes_of_fewer_words_than_given_are_refused() {
        let marked = TWELVE.replace("about", "?");
        for (words, fits) in [(12, true), (15, false), (24, false)] {
            let rules = ReadingRules {
                words: Some(words),
                ..RULES
            };
            let differ = BackupError::WordsDiffer {
                given: words,
                held: 12,
            };
            let reading = BackupReading::of(TWELVE, rules).unwrap();
            assert_eq!(
                reading.codes(Form::English).map(|codes| codes.words()),
                if fits { Ok(12) } else { Err(differ) }
            );
            let reading = BackupReading::of(&marked, rules).unwrap();
            let refused = reading.missing_codes(Form::English).err();
            assert_eq!(
                refused.map(|error| error.code()),
                (!fits).then_some("core.missing-codes.words-differ")
            );
        }
    }

    #[test]
    fn codes_that_fit_no_form_say_why() {
        let reading = BackupReading::of("abandon", RULES).unwrap();
        assert!(reading.forms(None).is_err());
        let reading = BackupReading::of("# # #", RULES).unwrap();
        assert_eq!(
            reading.marked_forms(None).unwrap_err().code(),
            "core.backup-reading.marked-codes-fit-no-form"
        );
    }

    #[test]
    fn marked_words_are_told_from_complete_ones() {
        let marked = TWELVE.replace("about", "?");
        let reading = BackupReading::of(&marked, RULES).unwrap();
        assert!(reading.marked());
        assert!(reading.marked_forms(None).unwrap().contains(&Form::English));
        assert!(!BackupReading::of(TWELVE, RULES).unwrap().marked());
    }

    #[test]
    fn codes_are_told_from_words() {
        assert!(BackupReading::is_codes(&["1"; 12].join(" ")));
        assert!(!BackupReading::is_codes(TWELVE));
    }
}
