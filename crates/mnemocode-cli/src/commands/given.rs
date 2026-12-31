//! What the commands are given (MnemoCode TS 0.1.0's `cli/input.ts`): the mode and the form of
//! codes from their options, and the phrase and the dates from options, files or questions on the
//! private screen. Each text input has its own limit, its longest canonical answer rounded up to a
//! power of two (PLAN.md, answer limits).

use std::fmt;
use std::path::Path;

use mnemocode::backup::record::Layout;
use mnemocode::backup::{Backup, BackupError};
use mnemocode::bip39::phrase::{Phrase, PhraseError, english_tokens};
use mnemocode::bip39::sizes::{WORD_COUNTS, word_counts_text};
use mnemocode::dates::answer::DatesAnswer;
use mnemocode::dates::{DATE_FORMAT_TEXT, Date, maximum_dates, parse_date};
use mnemocode::forms::hints::BIP39;
use mnemocode::forms::{Form, FormError};
use mnemocode::modes::{DateWords, Mode};
use mnemocode::recovery::reading::{
    BackupReading, ReadingError, ReadingRules, RepairReport, ShareKind, mode_conflict_of,
};
use mnemocode::refusal::Refusal;
use mnemocode::repair::{Redundancy, places_text};
use mnemocode::secret::{SecretText, SecretVec};
use mnemocode::text::numbers::WholeRange;
use mnemocode::text::words::list_in_words;
use zeroize::Zeroizing;

use crate::args::{Parsed, assert_asked_not_given, integer_option, is_on, value, values};
use crate::gate::Stop;
use crate::input::{
    Ask, Left, ask_until, pattern_legend, read_input_path, read_input_text, read_qr_bytes,
    secret_ask,
};
use crate::terminal::{
    Choice, Chosen, Lifetime, ListQuestion, NoticeKind, choose, keep_context, lasting_warning,
    notice_lines, terminal_available,
};

/// A phrase of 24 words of eight letters and the spaces between them: 215 bytes.
pub(crate) const PHRASE_LIMIT: usize = 256;

/// The last word Encode named for Original Seedshift codes, read from --last-word-file: its index;
/// none without the option. Refused where it is not one BIP39 word.
pub(crate) fn last_word_option(parsed: &Parsed) -> Result<Option<u16>, Stop> {
    if value(parsed, "last-word-file").is_none() {
        return Ok(None);
    }
    let text = text_input(
        parsed,
        "last-word",
        ("the last word", "The last-word file", "in a file"),
        PHRASE_LIMIT,
    )?;
    let words = mnemocode::bip39::phrase::english_tokens(text.as_str());
    let index = match words.as_slice() {
        [word] => mnemocode::bip39::table::index_of_english(word),
        _ => None,
    };
    match index.and_then(|index| u16::try_from(index).ok()) {
        Some(index) => Ok(Some(index)),
        None => Err(BackupError::LastWord.into()),
    }
}
/// Eight dates DD-MM-YYYY and the spaces between them: 87 bytes.
pub(crate) const DATES_LIMIT: usize = 128;
const _: () = assert!(24 * 8 + 23 <= PHRASE_LIMIT && 8 * 10 + 7 <= DATES_LIMIT);
/// What has no longest answer of its own: a path, a passphrase, or codes with their decoys.
pub(crate) const PATH_LIMIT: usize = 4096;
/// A pattern of forgotten words at the search's limit of combinations, two places holding all 2048
/// words and one holding four: 26,456 bytes.
pub(crate) const PATTERN_LIMIT: usize = 32 * 1024;
/// The one answer that holds a whole set of shares: 58,879 bytes.
pub(crate) const SHARE_SET_LIMIT: usize = 64 * 1024;
/// The options that give a seed phrase.
pub(crate) const PHRASE_SECRET_OPTIONS: [&str; 2] = ["mnemonic", "mnemonic-file"];
/// The question of a form when codes fit several.
const WHICH_FORMAT: &str = "The input fits more than one format. Which format was recorded?";
/// The option that gives dates, which --ask-secrets asks for on the private screen too.
pub(crate) const DATES_OPTION: &str = "date";
/// What a refusal of a file of the encoded seed phrase names it by.
pub(crate) const ENCODED_INPUT_FILE: &str = "The encoded input file";
/// The encoded seed phrase in the refusals of its source: what it is, its file, and where it may be.
pub(crate) const ENCODED_SOURCE: (&str, &str, &str) = (
    "the encoded input",
    ENCODED_INPUT_FILE,
    "in a file, in a QR image",
);
/// The seed phrase in the refusals of its source.
pub(crate) const PHRASE_SOURCE: (&str, &str, &str) =
    ("the mnemonic", "The mnemonic file", "in a file");
/// Where the person reads Shamir shares, for a share given in place of the codes.
pub(crate) const SHARE_READER: &str = "Restore a seed phrase from Shamir shares";
/// The menu's entry that decodes, which a seed phrase typed in place of a share is sent to.
pub(crate) const DECODE_ENTRY: &str = super::menu_entries::DECODE.label;
/// The word counts of --words, within which a count that is none is refused in words.
pub(crate) const WORD_COUNT_RANGE: WholeRange = WholeRange::new(12, 24);

/// The refusals of what a command is given, word for word as TS 0.1.0 writes them.
#[derive(Debug)]
pub(crate) enum GivenError {
    /// A text given both directly and in a file; what it is.
    BothSources(&'static str),
    /// A text given neither way; what it is, and where it may be.
    NoSource(&'static str, &'static str),
    /// A QR image together with text.
    OneEncodedSource,
    /// A count of words that no phrase has.
    WordCount,
    /// Codes that fit several forms, where nothing can ask.
    SeveralForms(String),
    /// What the record says against --format.
    FormConflict(String),
    /// What the record says against --mode.
    ModeConflict(String),
    /// A form that is none.
    Format,
    /// A mode that is none.
    Mode,
    /// --repair with a number other than 3 or 6.
    Repair,
    /// --repair that the record contradicts: the repair words the record names, none for MNC1.
    RepairConflict(Option<usize>),
    /// Codes too few or too many for repair words: how many there are.
    RepairCount(usize),
    /// Codes that hold another phrase than --words says before the repair words: the words given,
    /// the words held, and the repair words --repair names, either of which may be wrong.
    RepairWords {
        given: usize,
        held: usize,
        repair: usize,
    },
    /// Codes whose last ones are repair words, which no option says: the codes, the mode they agree
    /// with and the repair words. --words settles it in every command that reads a backup;
    /// --repair reads the old backup in none but Decode.
    RepairWordsUnsaid {
        codes: usize,
        mode: Mode,
        repair: usize,
    },
    /// The codes of printed cards, which end with decoys, without --words.
    CardWords,
    /// Codes marked with ? where every code is needed, as the library refuses them.
    Marks(String),
    /// More codes than a phrase has, as many as one with repair words, as the library refuses them.
    RepairCounted(String),
}

impl fmt::Display for GivenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BothSources(subject) => {
                write!(
                    f,
                    "Provide {subject} either as direct text or in a file, but not both."
                )
            }
            Self::NoSource(subject, sources) => {
                write!(f, "Provide {subject} {sources} or through --ask-secrets.")
            }
            Self::OneEncodedSource => {
                f.write_str("Choose one encoded input source: a QR image or a text file.")
            }
            Self::WordCount => {
                write!(f, "The mnemonic word count must be {}.", word_counts_text())
            }
            Self::SeveralForms(forms) => write!(
                f,
                "The input matches several formats ({forms}). Choose the recorded format explicitly."
            ),
            Self::FormConflict(conflict) | Self::ModeConflict(conflict) => f.write_str(conflict),
            Self::Format => write!(
                f,
                "The representation format must be one of: {}. Use the number or the name.",
                format_legend()
            ),
            Self::Mode => {
                let names: Vec<&str> = Mode::ALL.iter().map(|mode| mode.id()).collect();
                write!(
                    f,
                    "The transformation mode must be {}.",
                    list_in_words(&names, "or")
                )
            }
            Self::Repair => {
                f.write_str("--repair takes 3 or 6, the repair words the codes end with.")
            }
            Self::RepairConflict(Some(named)) => write!(
                f,
                "The record names {named} repair words; --repair says otherwise."
            ),
            Self::RepairConflict(None) => {
                f.write_str("An MNC1 record has no repair words; leave out --repair.")
            }
            Self::RepairCount(count) => write!(
                f,
                "These are {count} codes, which no seed phrase and these repair words make; mark an unreadable code with ? in its place."
            ),
            Self::Marks(refusal) => write!(
                f,
                "{refusal} decode --ask-secrets finds them; those of a backup with repair words decode fills in with --repair 3 or --repair 6."
            ),
            Self::RepairCounted(refusal) => write!(
                f,
                "{refusal} If the last 3 or 6 are repair words, decode corrects the codes by them, with --repair 3 or --repair 6."
            ),
            Self::RepairWords {
                given,
                held,
                repair,
            } => write!(
                f,
                "These codes hold {held} words before {repair} repair words, not the {given} words given."
            ),
            Self::RepairWordsUnsaid {
                codes,
                mode,
                repair,
            } => {
                write!(
                    f,
                    "The last {repair} of these {codes} codes are repair words. Add --words {} to read the codes before them",
                    codes.saturating_sub(*repair)
                )?;
                // 27 and 30 codes are no phrase's.
                if WORD_COUNTS.contains(codes) {
                    write!(
                        f,
                        ", or --words {codes} to read all of them as the codes of the seed phrase"
                    )?;
                }
                write!(
                    f,
                    ". Decode also corrects the codes by their repair words, with --repair {repair} --mode {}.",
                    mode.id()
                )
            }
            Self::CardWords => f.write_str(
                "The last printed cards hold codes that belong to nothing: add --words with the number of words of the seed phrase, which the sheet for heirs names.",
            ),
        }
    }
}

impl std::error::Error for GivenError {}

impl Refusal for GivenError {
    fn code(&self) -> &'static str {
        match self {
            Self::BothSources(_) => "cli.input.provide-either-as-direct-text-file-but-not",
            Self::NoSource(..) => "cli.input.provide-as-direct-text-file-through-ask-secrets",
            Self::OneEncodedSource => "cli.input.choose-one-encoded-input-source-qr-image-direct",
            Self::WordCount => "cli.input.mnemonic-word-count",
            Self::SeveralForms(_) => {
                "cli.input.input-matches-several-formats-choose-recorded-format-explicitly"
            }
            Self::FormConflict(_) => "cli.input.backup-from-options-refused",
            Self::ModeConflict(_) => "cli.input.transform-mode-refused",
            Self::Format => "cli.input.representation-format-one-use-number-name",
            Self::Mode => "cli.input.transformation-mode",
            Self::Repair => "cli.input.repair-count",
            Self::RepairConflict(_) => "cli.input.repair-conflict",
            Self::RepairCount(_) => "cli.input.repair-codes",
            Self::RepairWords { .. } => "cli.input.repair-words-differ",
            Self::RepairWordsUnsaid { .. } => "cli.input.repair-words-unsaid",
            Self::CardWords => "cli.input.card-words",
            Self::Marks(_) => "cli.input.marked-codes",
            Self::RepairCounted(_) => "cli.input.repair-words-counted",
        }
    }
}

/// The number of a form for --format: its place in [`Form::ALL`], from 1.
pub(crate) fn format_number(form: Form) -> usize {
    Form::ALL.iter().position(|each| *each == form).unwrap_or(0) + 1
}

/// Every form with its number: "1 english, 2 indexes, …".
pub(crate) fn format_legend() -> String {
    Form::ALL
        .iter()
        .map(|form| format!("{} {}", format_number(*form), form.name()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The form `text` names, by its number or its name.
pub(crate) fn input_format(text: &str) -> Result<Form, GivenError> {
    Form::ALL
        .into_iter()
        .find(|form| text == form.name() || text == format_number(*form).to_string())
        .ok_or(GivenError::Format)
}

/// The form of --format, English words where it is not given.
pub(crate) fn encode_format(parsed: &Parsed) -> Result<Form, GivenError> {
    value(parsed, "format").map_or(Ok(Form::English), input_format)
}

/// The forms that print on cards, by their numbers, as a refusal names them: "3, 4 or 5".
pub(crate) fn card_format_numbers() -> String {
    let numbers: Vec<usize> = Form::ALL
        .iter()
        .filter(|form| form.has_cards())
        .map(|form| format_number(*form))
        .collect();
    list_in_words(&numbers, "or")
}

/// The forms written in colors, by their numbers, as the help and the messages name them.
pub(crate) fn color_format_numbers() -> String {
    let numbers: Vec<usize> = Form::ALL
        .iter()
        .filter(|form| form.written_in_colors())
        .map(|form| format_number(*form))
        .collect();
    list_in_words(&numbers, "and")
}

/// The form that --format names; none without it.
pub(crate) fn given_form(parsed: &Parsed) -> Result<Option<Form>, GivenError> {
    value(parsed, "format").map(input_format).transpose()
}

/// The mode that --mode names; none without it.
pub(crate) fn given_mode(parsed: &Parsed) -> Result<Option<Mode>, GivenError> {
    value(parsed, "mode")
        .map(|name| Mode::named(name).map_err(|_| GivenError::Mode))
        .transpose()
}

/// The mode of the codes: --mode, else `recorded`, the one their record names, else Seedshift
/// where dates are given and direct otherwise; refused where --mode differs from the record.
pub(crate) fn transform_mode(parsed: &Parsed, recorded: Option<Mode>) -> Result<Mode, GivenError> {
    let given = given_mode(parsed)?;
    if let Some(conflict) = mode_conflict_of(recorded, given) {
        return Err(GivenError::ModeConflict(conflict));
    }
    if let Some(mode) = given.or(recorded) {
        return Ok(mode);
    }
    let dated = !values(parsed, "date").is_empty() || value(parsed, "dates-file").is_some();
    Ok(if dated { Mode::Seedshift } else { Mode::Direct })
}

/// The words of the seed phrase that --words gives: of codes from printed cards, which end with
/// decoys, only those of so many words from the start are read. Cards chosen among the files found
/// have their words asked there, and kept with what was read (card_files::FileRead).
pub(crate) fn phrase_words(parsed: &Parsed) -> Result<Option<usize>, Stop> {
    if value(parsed, "words").is_none() {
        return Ok(None);
    }
    let words = integer_option(parsed, "words", WORD_COUNT_RANGE, None, None)? as usize;
    if !WORD_COUNTS.contains(&words) {
        return Err(GivenError::WordCount.into());
    }
    Ok(Some(words))
}

/// The encoded seed phrase of --input, --input-file or --qr-file, as given: a SeedStitch legend is
/// turned into what it stands for by the reader of the answer (stitch::text_of_legend).
pub(crate) fn encoded_input(parsed: &Parsed) -> Result<SecretText, Stop> {
    encoded_text(parsed, false)
}

/// A replacement source typed at a question admits regular files only.
pub(crate) fn encoded_input_from_question(parsed: &Parsed) -> Result<SecretText, Stop> {
    encoded_text(parsed, true)
}

/// The text of --input, --input-file or --qr-file, as given.
fn encoded_text(parsed: &Parsed, regular_only: bool) -> Result<SecretText, Stop> {
    // Checked for every source, though only a folder is searched by it.
    let wanted = super::card_files::Wanted::of_option(parsed)?;
    // Cards give the codes they keep, a file or a folder of them, in the order of their numbers.
    if let (None, Some(path), None) = (
        value(parsed, "input"),
        value(parsed, "input-file"),
        value(parsed, "qr-file"),
    ) && path != "-"
        && let Some(codes) = super::card_files::card_codes(
            Path::new(path),
            wanted,
            (
                is_on(parsed, "ask-secrets"),
                value(parsed, "words").is_some(),
            ),
        )?
    {
        return Ok(codes);
    }
    // A pattern's PDF gives the legend line it keeps; with a QR image as well, it is refused below
    // as any second source is.
    if let (None, Some(path), None) = (
        value(parsed, "input"),
        value(parsed, "input-file"),
        value(parsed, "qr-file"),
    ) && path != "-"
        && let Some(line) = pattern_legend(Path::new(path))?
    {
        return Ok(line);
    }
    let Some(path) = value(parsed, "qr-file") else {
        if regular_only
            && value(parsed, "input").is_none()
            && let Some(path) = value(parsed, "input-file")
        {
            return Ok(read_input_path(
                Path::new(path),
                ENCODED_INPUT_FILE,
                SHARE_SET_LIMIT,
                true,
            )?);
        }
        return text_input(parsed, "input", ENCODED_SOURCE, SHARE_SET_LIMIT);
    };
    if value(parsed, "input").is_some() || value(parsed, "input-file").is_some() {
        return Err(GivenError::OneEncodedSource.into());
    }
    read_qr_path(Path::new(path), regular_only)
}

/// The encoded seed phrase given with the options, read as the screen reads typed codes: a share,
/// a header that cannot be read or codes that fit no form are refused with the library's reason,
/// and a mode or form that the record contradicts too. `mode_known` is called with the mode as soon
/// as it is settled: a refusal by the mode comes before any by the form. Codes that fit several
/// forms are asked about on a terminal; anywhere else they end the command. Codes that are more than
/// the phrase's, decoys or repair words, are refused until an option says so: one of 32 such lists
/// passes the checksum as another phrase.
pub(crate) fn backup_from_options(
    parsed: &Parsed,
    seedshift_only: bool,
    mode_known: impl FnOnce(Mode) -> Result<(), Stop>,
) -> Result<Backup, Stop> {
    let (given, file) = super::card_files::reading(|| encoded_input(parsed))?;
    // A SeedStitch legend stands for the record of the masked phrase it holds, or for its share.
    let legend = super::stitch::text_of_legend(given.as_str())?;
    let from_legend = legend.is_some();
    let text = legend.unwrap_or(given);
    // A set of shares, from a text, a folder or a pattern's PDF, is refused as one share is.
    if BackupReading::share_kind(text.as_str())? == Some(ShareKind::Share) {
        return Err(ReadingError::Share(SHARE_READER.to_owned()).into());
    }
    let words = phrase_words(parsed)?.or(file.and_then(|read| read.words));
    let repair = repair_option(parsed)?;
    if words.is_none() && file.is_some_and(|read| read.cards) {
        return Err(GivenError::CardWords.into());
    }
    let reading = BackupReading::of(
        text.as_str(),
        ReadingRules {
            seedshift_only,
            share_reader: SHARE_READER,
            // The words of a backup with repair words come before the repair words, not last; a
            // legend holds its phrase alone, with no decoys to leave out.
            words: words.filter(|_| repair.is_none() && !from_legend),
        },
    )?;
    let unnamed = given_mode(parsed)?.is_none() && reading.mode(None).is_none();
    let reading = match (repair, reading.repair(), reading.has_record()) {
        // --words agrees with the words an MNC2 record names, with --repair or without.
        (_, Some(named), _) if words.is_some_and(|given| given != named.layout.words) => {
            return Err(ReadingError::RepairWords {
                given: words.unwrap_or_default(),
                named: named.layout.words,
            }
            .into());
        }
        (Some(given), Some(named), _) if given != named.layout.redundancy => {
            return Err(GivenError::RepairConflict(Some(named.layout.redundancy.words())).into());
        }
        (Some(_), None, true) => return Err(GivenError::RepairConflict(None).into()),
        (Some(redundancy), None, false) => repaired(parsed, text.as_str(), words, redundancy)?,
        _ => reading,
    };
    if let Some(report) = reading.repair() {
        report_repair(report);
    }
    let mode = transform_mode(parsed, reading.mode(None))?;
    mode_known(mode)?;
    let given = given_form(parsed)?;
    if let Some(conflict) = reading.form_conflict(given) {
        return Err(GivenError::FormConflict(conflict).into());
    }
    let with_hint = |error: ReadingError| with_hint(error, text.as_str());
    let fitting = reading.forms(given).map_err(with_hint)?;
    let mut form = fitting[0];
    // A record or --format names the form; only a detected one is announced.
    if !reading.has_record() && given.is_none() {
        if fitting.len() > 1 && !terminal_available() {
            let names: Vec<&str> = fitting.iter().map(|form| form.name()).collect();
            return Err(GivenError::SeveralForms(names.join(", ")).into());
        }
        form = detected_form(&fitting, "cancels")?.ok_or(Stop::Cancelled)?;
    }
    // Before their count is refused: 24 words with repair words are 27 or 30 codes.
    let unsaid = reading.unsaid_repair(form).ok().flatten();
    if let Some((mode, redundancy)) = unsaid {
        return Err(GivenError::RepairWordsUnsaid {
            codes: form.places(text.as_str())?.len(),
            mode,
            repair: redundancy.words(),
        }
        .into());
    }
    let backup = match reading.codes(form) {
        Ok(backup) => backup,
        Err(error) => {
            return Err(match reading.told_by_place(form) {
                Some(told) => with_hint(told),
                None => with_hint(error.into()),
            });
        }
    };
    if let Some(given) = words.filter(|given| from_legend && *given != backup.words()) {
        return Err(BackupError::WordsDiffer {
            given,
            held: backup.words(),
        }
        .into());
    }
    // Codes left over to check the repair with have checked the mode too, which it takes in; those
    // that a correction spent have checked nothing.
    let checked = reading.repair().is_some_and(|report| report.margin > 0);
    if !seedshift_only && unnamed && !checked {
        keep_context(
            notice_lines(&unnamed_mode_note("codes", mode), NoticeKind::Info),
            Lifetime::Question,
        );
    }
    Ok(backup.with_mode(mode)?)
}

/// What is said of `what`, codes or shares, read in `mode` that nothing named: another mode would
/// give another phrase, often with a valid checksum too.
pub(crate) fn unnamed_mode_note(what: &str, mode: Mode) -> String {
    if mode.masked() {
        format!(
            "No mode was given for these {what}: the dates are used with MnemoCode Seedshift. A backup made with the Original Seedshift needs the mode seedshift-legacy."
        )
    } else {
        format!(
            "No mode was given for these {what}: they are read as not masked. If Seedshift was used, this is the masked phrase (decoy), not the wallet's."
        )
    }
}

/// `error`, the refusal of the codes `text`, with the way on: where codes marked with ? are read,
/// and what repair words add where the codes are as many as a phrase's with 3 or 6 more.
fn with_hint(error: ReadingError, text: &str) -> Stop {
    let count = match &error {
        ReadingError::Marked(_) => return GivenError::Marks(error.to_string()).into(),
        ReadingError::Backup(BackupError::CodeCount(count, _)) => *count,
        ReadingError::Backup(BackupError::Form(FormError::Phrase(PhraseError::WordCount))) => {
            Zeroizing::new(english_tokens(text)).len()
        }
        _ => return error.into(),
    };
    let repaired = |repair: &usize| WORD_COUNTS.contains(&count.saturating_sub(*repair));
    if ![3, 6].iter().any(repaired) {
        return error.into();
    }
    // Words of such a count may be right but for one, which their count hides.
    let error = match unknown_word(text) {
        Some(unknown) if !matches!(error, ReadingError::Backup(BackupError::CodeCount(..))) => {
            ReadingError::Backup(BackupError::Form(FormError::Phrase(unknown)))
        }
        _ => error,
    };
    GivenError::RepairCounted(error.to_string()).into()
}

/// The refusal of the first word of `text` that is no English BIP39 word; none where all are.
fn unknown_word(text: &str) -> Option<PhraseError> {
    let words = Zeroizing::new(english_tokens(text));
    let place = words
        .iter()
        .position(|word| mnemocode::bip39::table::index_of_english(word).is_none())?;
    Some(PhraseError::UnknownWord(place + 1))
}

/// The repair words that --repair names: 3 or 6.
pub(crate) fn repair_option(parsed: &Parsed) -> Result<Option<Redundancy>, GivenError> {
    let Some(text) = value(parsed, "repair") else {
        return Ok(None);
    };
    text.parse::<usize>()
        .ok()
        .and_then(Redundancy::of)
        .map(Some)
        .ok_or(GivenError::Repair)
}

/// The codes `text` without a record, ending with `redundancy` repair words, put right by them:
/// in the mode and the form the options name, or the one form whose codes they are; exactly the
/// words, --words where it is given, and the repair words.
fn repaired(
    parsed: &Parsed,
    text: &str,
    words: Option<usize>,
    redundancy: Redundancy,
) -> Result<BackupReading, Stop> {
    let mode = transform_mode(parsed, None)?;
    let form = given_form(parsed)?
        .or_else(|| Form::of_places(text))
        .unwrap_or_else(|| Form::likely(text));
    let layout = layout_given(text, form, words, redundancy)?;
    Ok(BackupReading::repaired(text, mode, form, layout)?)
}

/// The layout of the codes `text` in `form` that end with the `redundancy` repair words --repair
/// names: exactly the words, --words where it is given, and the repair words; refused where their
/// count fits no phrase or holds another than --words. The command line and the private screen read
/// --repair alike.
pub(crate) fn layout_given(
    text: &str,
    form: Form,
    words: Option<usize>,
    redundancy: Redundancy,
) -> Result<Layout, Stop> {
    let places = form.places(text)?.len();
    let held = places.saturating_sub(redundancy.words());
    if let Some(given) = words.filter(|given| *given != held && WORD_COUNTS.contains(&held)) {
        let repair = redundancy.words();
        return Err(GivenError::RepairWords {
            given,
            held,
            repair,
        }
        .into());
    }
    let words = words.unwrap_or(held);
    let layout = Layout { words, redundancy };
    if !WORD_COUNTS.contains(&words) || places != layout.codes() {
        return Err(GivenError::RepairCount(places).into());
    }
    Ok(layout)
}

/// What the repair words of a backup did: the places replaced and filled, and what was left to
/// check the result with, as a notice before the codes are read.
pub(crate) fn report_repair(report: &RepairReport) {
    let mut lines = Vec::new();
    if report.replaced.is_empty() && report.filled.is_empty() {
        lines.push("The repair words found every code as written.".to_owned());
    }
    let codes_at = |places: &[usize]| {
        let (codes, at) = if places.len() == 1 {
            ("code", "place")
        } else {
            ("codes", "places")
        };
        format!("the {codes} at {at} {}", places_text(places))
    };
    if !report.replaced.is_empty() {
        lines.push(format!(
            "Replaced by the repair words: {}.",
            codes_at(&report.replaced)
        ));
    }
    if !report.filled.is_empty() {
        lines.push(format!(
            "Filled in by the repair words: {}.",
            codes_at(&report.filled)
        ));
    }
    let codes = report.layout.codes();
    let check = if report.read == report.layout.words {
        "nothing was left to check the result with".to_owned()
    } else if report.margin <= 0 {
        "the margin of correction is spent: check the result another way".to_owned()
    } else {
        let (codes, were) = if report.margin == 1 {
            ("code", "was")
        } else {
            ("codes", "were")
        };
        format!(
            "{} {codes} {were} left to check the result with",
            report.margin
        )
    };
    lines.push(format!("Read {} of {codes} codes; {check}.", report.read));
    let damaged = !report.replaced.is_empty() || !report.filled.is_empty();
    for line in lines {
        if damaged {
            // The stored backup is to be put right: said in the summary too, once the result, which
            // stands alone, is cleared.
            lasting_warning(&line);
        } else {
            keep_context(notice_lines(&line, NoticeKind::Info), Lifetime::Question);
        }
    }
}

/// The form of codes that `fitting` forms read, as detected: the one, or the one the person picks,
/// each said in one line; none when the person leaves with Escape.
pub(crate) fn detected_form(fitting: &[Form], quit: &str) -> Result<Option<Form>, Stop> {
    let form = if let [form] = fitting {
        *form
    } else {
        let choices: Vec<Choice<Form>> = fitting
            .iter()
            .map(|form| Choice::new(form.name(), *form))
            .collect();
        let asked = ListQuestion {
            question: WHICH_FORMAT,
            label: "Format",
            quit,
            explanation: None,
        };
        match choose(&asked, None, &choices)? {
            Chosen::One(form) => form,
            Chosen::Back => return Ok(None),
            Chosen::Cancelled => return Err(Stop::Cancelled),
        }
    };
    keep_context(
        notice_lines(
            &format!("Read as {}.", super::stitch::read_from(form)),
            NoticeKind::Info,
        ),
        Lifetime::Question,
    );
    Ok(Some(form))
}

/// Refuses with --ask-secrets what it asks on the private screen: the codes and the dates.
pub(crate) fn assert_asked_encoded_input(parsed: &Parsed) -> Result<(), Stop> {
    Ok(assert_asked_not_given(
        parsed,
        &["input", DATES_OPTION, "dates-file"],
    )?)
}

/// Refuses a QR image beside the text of the codes.
pub(crate) fn assert_one_encoded_source(parsed: &Parsed) -> Result<(), Stop> {
    let text = value(parsed, "input").is_some() || value(parsed, "input-file").is_some();
    if value(parsed, "qr-file").is_some() && text {
        return Err(GivenError::OneEncodedSource.into());
    }
    Ok(())
}

/// The text of the QR code in the PNG file at `path`, read by the library's strict reader;
/// `regular_only` for a name typed at a question (read_qr_bytes).
pub(crate) fn read_qr_path(path: &Path, regular_only: bool) -> Result<SecretText, Stop> {
    Ok(mnemocode::qr::read_one_png(&read_qr_bytes(
        path,
        regular_only,
    )?)?)
}

/// The dates or date patterns of --date or --dates-file, as one answer.
pub(crate) fn date_input_text(parsed: &Parsed) -> Result<SecretText, Stop> {
    let direct = values(parsed, "date");
    let Some(path) = value(parsed, "dates-file") else {
        return Ok(SecretText::copy_of("the dates", &direct.join(" ")));
    };
    if !direct.is_empty() {
        return Err(GivenError::BothSources("the dates").into());
    }
    Ok(read_input_text(path, "The dates file", PATH_LIMIT)?)
}

/// The text of option `key` given directly or in its file (`<key>-file`), the file at most `limit`
/// bytes; `subject`, `file` and `sources` name it in a refusal.
pub(crate) fn text_input(
    parsed: &Parsed,
    key: &str,
    (subject, file, sources): (&'static str, &'static str, &'static str),
    limit: usize,
) -> Result<SecretText, Stop> {
    let direct = value(parsed, key);
    let path = value(parsed, &format!("{key}-file"));
    match (direct, path) {
        (Some(_), Some(_)) => Err(GivenError::BothSources(subject).into()),
        (None, None) => Err(GivenError::NoSource(subject, sources).into()),
        (Some(text), None) => Ok(SecretText::copy_of("a text option", text)),
        (None, Some(path)) => Ok(read_input_text(path, file, limit)?),
    }
}

/// The dates of --date, each read as a date, or of --dates-file, read as typed dates.
pub(crate) fn dates(parsed: &Parsed) -> Result<SecretVec<Date>, Stop> {
    let direct = values(parsed, "date");
    let Some(path) = value(parsed, "dates-file") else {
        return Ok(SecretVec::new(
            direct
                .iter()
                .map(|text| parse_date(text))
                .collect::<Result<Vec<_>, _>>()?,
        ));
    };
    if !direct.is_empty() {
        return Err(GivenError::BothSources("the dates").into());
    }
    let text = read_input_text(path, "The dates file", DATES_LIMIT)?;
    Ok(SecretVec::new(
        DatesAnswer::parse(&text, None, false)?
            .known()
            .iter()
            .collect(),
    ))
}

/// Refuses a count of dates `mode` does not take, unless they are asked later; a dates file counts
/// as one, as it is read only once the secret is.
pub(crate) fn check_date_input(parsed: &Parsed, mode: Mode, words: DateWords) -> Result<(), Stop> {
    if is_on(parsed, "ask-secrets") {
        return Ok(());
    }
    let count = if value(parsed, "dates-file").is_some() {
        1
    } else {
        values(parsed, "date").len()
    };
    Ok(mode.check_date_count(count, false, words)?)
}

/// "up to N, " for a seed phrase of `word_count` words; nothing when the count is not known yet.
pub(crate) fn most_dates(word_count: Option<usize>) -> String {
    word_count
        .filter(|words| words % 3 == 0 && (12..=24).contains(words))
        .map_or_else(String::new, |words| {
            format!("up to {}, ", maximum_dates(words))
        })
}

/// The question for the dates of a phrase of `word_count` words.
pub(crate) fn dates_prompt(word_count: Option<usize>) -> String {
    format!(
        "Enter the dates that mask the seed phrase ({}{DATE_FORMAT_TEXT}, separated by spaces):",
        most_dates(word_count)
    )
}

/// What a question gave: its answer, or that the person left.
pub(crate) type Asked<T> = Result<T, Left>;

/// Asks the seed phrase on the private screen, with the hints of the English words, until it is a
/// valid phrase.
pub(crate) fn ask_phrase() -> Result<Asked<Phrase>, Stop> {
    let ask = Ask {
        hints: Some(&*BIP39),
        ..secret_ask(
            "Enter the seed phrase (English BIP39 words):",
            "the words of the seed phrase",
            PHRASE_LIMIT,
        )
    };
    Ok(ask_until(&ask, true, Phrase::parse)?)
}

/// Asks the dates of a phrase of `word_count` words on the private screen.
fn ask_known_dates(word_count: Option<usize>) -> Result<Asked<SecretVec<Date>>, Stop> {
    let ask = secret_ask(&dates_prompt(word_count), "the dates", DATES_LIMIT);
    Ok(ask_until(&ask, true, |line| {
        DatesAnswer::parse(line, word_count, false)
            .map(|answer| SecretVec::new(answer.known().iter().collect()))
    })?)
}

/// Asks dates immediately after a protected Seedshift choice; direct mode needs none.
pub(crate) fn ask_encoding_dates(mode: Mode) -> Result<Option<SecretVec<Date>>, Stop> {
    if !mode.masked() {
        return Ok(Some(SecretVec::new(Vec::new())));
    }
    loop {
        let dates = match ask_known_dates(None)? {
            Ok(dates) => dates,
            // Shift+Tab in a task of the menu: back to the question before.
            Err(Left::Back) => return Ok(None),
            Err(Left::Cancelled) => return Err(Stop::Cancelled),
        };
        match mode.check_date_count(dates.len(), false, DateWords::Codes) {
            Ok(()) => return Ok(Some(dates)),
            Err(error) => {
                crate::terminal::notice(&error.to_string(), crate::terminal::NoticeKind::Warning)
            }
        }
    }
}

/// The phrase and the dates to encode: asked with --ask-secrets, from the options otherwise; the
/// count of dates refused where `mode` does not take it. A `known` phrase, which Re-encode decoded
/// and confirmed, is neither asked nor read: only its dates are.
pub(crate) fn phrase_and_dates(
    parsed: &Parsed,
    mode: Mode,
    words: DateWords,
    known: Option<&Phrase>,
    known_dates: Option<&[Date]>,
) -> Result<Asked<(Phrase, SecretVec<Date>)>, Stop> {
    let (phrase, dates) = if is_on(parsed, "ask-secrets") {
        assert_asked_not_given(parsed, &["mnemonic", "mnemonic-file", "date", "dates-file"])?;
        let phrase = match known
            .map(Phrase::copy)
            .map_or_else(ask_phrase, |phrase| Ok(Ok(phrase)))?
        {
            Ok(phrase) => phrase,
            Err(Left::Back) if crate::terminal::steps_back() => {
                crate::terminal::go_back_a_step();
                return Ok(Err(Left::Back));
            }
            Err(left) => return Ok(Err(left)),
        };
        // What follows the seed phrase has no step to go back to.
        crate::terminal::set_steps_back(false);
        let dates = if let Some(dates) =
            known_dates.filter(|dates| dates.len() <= maximum_dates(phrase.len()))
        {
            SecretVec::new(dates.to_vec())
        } else if mode.masked() {
            if known_dates.is_some() {
                crate::terminal::notice(
                    "Too many dates for this seed phrase. Enter fewer dates.",
                    crate::terminal::NoticeKind::Warning,
                );
            }
            match ask_known_dates(Some(phrase.len()))? {
                Ok(dates) => dates,
                Err(left) => return Ok(Err(left)),
            }
        } else {
            SecretVec::new(Vec::new())
        };
        (phrase, dates)
    } else {
        let phrase = match known {
            Some(phrase) => phrase.copy(),
            None => {
                let text = text_input(parsed, "mnemonic", PHRASE_SOURCE, PHRASE_LIMIT)?;
                Phrase::parse(&text)?
            }
        };
        (phrase, dates(parsed)?)
    };
    mode.check_date_count(dates.len(), false, words)?;
    Ok(Ok((phrase, dates)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn early_dates_are_reused_without_a_terminal_or_a_second_question() {
        let phrase = Phrase::parse("abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about").unwrap();
        let date = parse_date("23-09-2026").unwrap();
        let mut parsed = Parsed::new();
        parsed.insert("ask-secrets".to_owned(), crate::args::Given::On);
        let (_, dates) = phrase_and_dates(
            &parsed,
            Mode::Seedshift,
            DateWords::Codes,
            Some(&phrase),
            Some(&[date]),
        )
        .unwrap()
        .unwrap();
        assert_eq!(&*dates, &[date]);
        let (_, dates) = phrase_and_dates(
            &parsed,
            Mode::Direct,
            DateWords::Codes,
            Some(&phrase),
            Some(&[]),
        )
        .unwrap()
        .unwrap();
        assert!(dates.is_empty());
    }

    #[test]
    fn forms_go_by_number_or_name() {
        assert_eq!(
            format_legend(),
            "1 english, 2 indexes, 3 unicode, 4 colors-unicode, 5 colors"
        );
        assert_eq!(input_format("4").unwrap(), Form::ColorsUnicode);
        assert_eq!(input_format("colors").unwrap(), Form::Colors);
        assert!(input_format("6").is_err());
        assert_eq!(
            dates_prompt(Some(12)),
            "Enter the dates that mask the seed phrase (up to 4, DD-MM-YYYY, separated by spaces):"
        );
        assert_eq!(
            dates_prompt(None),
            "Enter the dates that mask the seed phrase (DD-MM-YYYY, separated by spaces):"
        );
    }
}
