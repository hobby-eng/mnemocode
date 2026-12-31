//! The search of codes marked with ?: how the right codes are told (the encoded fingerprint, the
//! wallet, or listing every candidate when few), each way's size and time before it starts, and
//! what it found. The rules are here so the command line and a page search alike; the host steps it
//! (ADR 0005). Its messages never repeat a code or a phrase.

mod way;

use std::fmt;
use std::rc::Rc;

use super::date_search::DateSearchError;
use super::marked::MissingCodes;
use super::wallet_check::WalletCheck;
use crate::backup::{Backup, BackupError};
use crate::bip32::Bip32Error;
use crate::bip39::phrase::{Phrase, PhraseError};
use crate::dates::answer::DatesAnswer;
use crate::dates::{Date, Dates};
use crate::modes::ModeError;
use crate::modes::seedshift::Unmasked;
use crate::refusal::{Refusal, RefusalKind};
use crate::search::plan::{CORRECT_WRITTEN_COPY, counted};
use crate::secret::SecretText;
use crate::wallet::evidence::{EvidenceError, parse_master_fingerprint};
pub use way::WaySearch;
use way::{Test, WalletAndDates};
use zeroize::Zeroizing;

/// Candidates few enough to be listed for the person to compare.
const MAX_LISTED: u64 = 16;

/// How the right codes are told, in the order a host offers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// The encoded fingerprint that Encode showed.
    Encoded,
    /// The wallet, after the dates.
    Wallet,
    /// Every candidate, for the person to compare.
    List,
}

impl Way {
    /// Every way, in the order a host offers them.
    pub const ALL: [Self; 3] = [Self::Encoded, Self::Wallet, Self::List];

    /// The way's name in a list of choices.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Encoded => "Encoded fingerprint",
            Self::Wallet => "The wallet",
            Self::List => "List every candidate",
        }
    }

    /// What the way needs or does, for codes that were `masked` or not.
    pub const fn note(self, masked: bool) -> &'static str {
        match self {
            Self::Encoded => "the one Encode showed; no dates needed",
            Self::Wallet if masked => "its fingerprint or an address, after the dates",
            Self::Wallet => "its fingerprint or an address",
            Self::List => "compare them yourself",
        }
    }

    /// Whether the way is offered, where it fits, for codes that were `masked` or not: without
    /// Seedshift the encoded fingerprint is the wallet's own, which the wallet way takes.
    const fn offered(self, masked: bool) -> bool {
        match self {
            Self::Encoded => masked,
            Self::Wallet | Self::List => true,
        }
    }
}

/// The texts that every host shows as they are.
pub mod texts {
    use super::CORRECT_WRITTEN_COPY;

    /// How the right codes are told, as a question.
    pub const QUESTION: &str = "How can MnemoCode tell the right codes?";
    /// That many are left.
    pub const MANY: &str = "A fingerprint or an address tells the right codes among them.";
    /// That no codes fit a fingerprint.
    pub const NONE_BY_FINGERPRINT: &str = "No codes fit this fingerprint: check it, and the codes.";
    /// That no codes fit a wallet.
    pub const NONE_BY_WALLET: &str =
        "No codes give this wallet: check the dates, the wallet and the codes.";
    /// That no codes give a phrase to list.
    pub const NONE_TO_LIST: &str = "No codes give a seed phrase with a valid checksum: check the codes, and the dates if they were masked.";
    /// That the written copy is to be corrected.
    pub const CORRECT: &str = CORRECT_WRITTEN_COPY;
    /// What the lines of a list say.
    pub const LIST: &str = "Each line: the codes, the seed phrase they give, and its fingerprint with an empty BIP39 passphrase. Compare the fingerprint with your wallet.";
}

/// What a host says of a find whose phrase `others` other sets of codes and dates give too: the
/// codes and dates found need not be those written.
pub fn found_among_others(others: u64) -> String {
    format!(
        "{} of codes and dates give this phrase; those found are one of them, so keep the dates you used.",
        counted(others + 1, "set")
    )
}

/// The code of [`MarkedSearchError::ListOverflow`], by which a host that lists asks for another way.
pub const LIST_OVERFLOW: &str = "core.missing-codes-search.list-overflow";

/// The refusals of a search of marked codes, word for word as TS 0.1.0 writes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkedSearchError {
    /// Dates with forgotten digits for codes that were not masked.
    NotMasked,
    /// More rows fit than a list holds, which the estimate allowed: its rows' name.
    ListOverflow(&'static str),
    /// A list of more candidates than it holds.
    TooManyToList(String),
    /// What the date search refuses.
    Dates(DateSearchError),
    /// What the backup refuses.
    Backup(BackupError),
    /// What the mode refuses.
    Mode(ModeError),
    /// What the wallet's evidence refuses.
    Wallet(EvidenceError),
    /// A phrase's keys that cannot be derived.
    Keys(Bip32Error),
    /// A phrase the codes gave that is no phrase.
    Phrase(PhraseError),
    /// Dates found that do not decode the codes to the phrase the wallet matched.
    OtherWallet,
}

impl fmt::Display for MarkedSearchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotMasked => f.write_str("Codes that were not masked have no dates to search."),
            Self::ListOverflow(rows) => write!(
                f,
                "More than {MAX_LISTED} {rows} fit these codes and dates. Narrow the codes or use a wallet check instead of listing them."
            ),
            Self::TooManyToList(message) => f.write_str(message),
            Self::Dates(error) => error.fmt(f),
            Self::Backup(error) => error.fmt(f),
            Self::Mode(error) => error.fmt(f),
            Self::Wallet(error) => error.fmt(f),
            Self::Keys(error) => error.fmt(f),
            Self::Phrase(error) => error.fmt(f),
            Self::OtherWallet => {
                f.write_str("The dates found do not decode the codes to the wallet that matched.")
            }
        }
    }
}

impl std::error::Error for MarkedSearchError {}

impl Refusal for MarkedSearchError {
    fn code(&self) -> &'static str {
        match self {
            Self::NotMasked => "core.missing-codes-search.codes-were-not-masked-no-dates-search",
            Self::ListOverflow(_) => LIST_OVERFLOW,
            Self::TooManyToList(_) => "core.missing-codes-search.operation-refused",
            Self::Dates(error) => error.code(),
            Self::Backup(error) => error.code(),
            Self::Mode(error) => error.code(),
            Self::Wallet(error) => error.code(),
            Self::Keys(error) => error.code(),
            Self::Phrase(error) => error.code(),
            Self::OtherWallet => {
                "core.missing-codes-search.dates-found-do-not-decode-codes-wallet-matched"
            }
        }
    }

    fn kind(&self) -> RefusalKind {
        match self {
            Self::Dates(error) => error.kind(),
            Self::Backup(error) => error.kind(),
            Self::Mode(error) => error.kind(),
            Self::Wallet(error) => error.kind(),
            Self::Keys(error) => error.kind(),
            Self::Phrase(error) => error.kind(),
            _ => RefusalKind::Error,
        }
    }
}

macro_rules! from_error {
    ($($source:ty => $variant:ident),+ $(,)?) => {
        $(impl From<$source> for MarkedSearchError {
            fn from(error: $source) -> Self {
                Self::$variant(error)
            }
        })+
    };
}

from_error! {
    DateSearchError => Dates,
    BackupError => Backup,
    ModeError => Mode,
    EvidenceError => Wallet,
    Bip32Error => Keys,
    PhraseError => Phrase,
}

/// Whether the sets of codes and the phrases they give differ in number: one set gives several, or
/// none, as Original Seedshift codes keep no checksum that would tell those of a phrase.
const fn counts_phrases(codes: &MissingCodes) -> bool {
    codes.mode().gives_several() || !codes.checksummed()
}

/// About how many rows a list of the candidates of `codes` has: one for each phrase they give. Of
/// Original Seedshift codes about one set in 2^checksum-bits gives a phrase by the last word that
/// the shift gave, and as many again by one that keeps the checksum (AUD-028-FUN007).
fn listed_rows(codes: &MissingCodes) -> Result<f64, ModeError> {
    let each = codes.mode().checks_per_decoding(codes.word_count())?;
    let ways = if codes.checksummed() { 1.0 } else { 2.0 };
    Ok(codes.expected() as f64 * each * ways)
}

/// What a row of a list of `codes` is: a candidate, a set of codes with its phrase, or a phrase
/// where the two differ in number.
const fn listed_row(codes: &MissingCodes) -> &'static str {
    if counts_phrases(codes) {
        "phrase"
    } else {
        "candidate"
    }
}

/// The rows of a list of `codes` in words, such as "24 phrases"; at least one, that of the backup.
fn listed_text(codes: &MissingCodes) -> Result<String, ModeError> {
    let rows = (listed_rows(codes)? as u64).max(codes.expected().min(1));
    Ok(counted(rows, listed_row(codes)))
}

/// Whether a list holds the rows that `codes` are estimated to give.
fn list_holds(codes: &MissingCodes) -> Result<bool, ModeError> {
    Ok(listed_rows(codes)? <= MAX_LISTED as f64)
}

/// Why a list cannot tell `codes`.
fn too_many_to_list(codes: &MissingCodes) -> Result<String, ModeError> {
    Ok(format!(
        "A list holds at most {MAX_LISTED} {}s; these codes give about {}.",
        listed_row(codes),
        listed_text(codes)?
    ))
}

/// Why `way` cannot tell `codes`; none where it can.
fn refusal_of(way: Way, codes: &MissingCodes) -> Result<Option<MarkedSearchError>, ModeError> {
    Ok(match way {
        Way::List if !list_holds(codes)? => {
            Some(MarkedSearchError::TooManyToList(too_many_to_list(codes)?))
        }
        _ => None,
    })
}

/// Refuses to prepare `way` for `codes` where it cannot tell them.
fn check_fits(way: Way, codes: &MissingCodes) -> Result<(), MarkedSearchError> {
    refusal_of(way, codes)?.map_or(Ok(()), Err)
}

/// A way offered for codes, with the words a host shows for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WayChoice {
    /// The way.
    pub way: Way,
    /// The way's name in a list of choices.
    pub label: &'static str,
    /// What the way needs or does, shown beside its label.
    pub note: &'static str,
}

/// One candidate of a listed search: the codes, the phrase they give, and its fingerprint.
#[derive(Debug)]
pub struct MissingCodesRow {
    /// The codes written in their form, as encode writes them.
    pub codes: SecretText,
    /// The seed phrase that they give with the dates; its checksum is valid.
    pub phrase: Phrase,
    /// The master fingerprint of the phrase with an empty BIP39 passphrase.
    pub fingerprint: String,
}

/// The one set of codes that fits, with the dates it was decoded with, found or known.
#[derive(Debug)]
pub struct MissingCodesFound {
    /// The codes found, complete.
    pub backup: Backup,
    /// The complete dates that the codes decode with, known or found; none where the way needed no
    /// dates, and empty where the codes were not masked.
    pub dates: Option<Dates>,
    /// The dates as found by a search of their forgotten digits, as DD-MM-YYYY joined by spaces.
    pub found_dates: Option<SecretText>,
    /// How many other sets of codes and dates give the same phrase, which no wallet tells apart.
    pub others: Option<u64>,
    /// What the wallet check said of the match, such as that a fingerprint is only a filter.
    pub warning: Option<&'static str>,
    /// The phrase that the wallet check matched; none where no wallet told the codes.
    pub phrase: Option<Phrase>,
}

impl MissingCodesFound {
    /// What the codes found decode to where the wallet matched: that phrase alone, of the two that
    /// Original Seedshift codes may give; none where no wallet told the codes.
    pub fn matched(&self) -> Result<Option<Unmasked>, BackupError> {
        let (Some(phrase), Some(dates)) = (&self.phrase, &self.dates) else {
            return Ok(None);
        };
        let dates: Zeroizing<Vec<Date>> = Zeroizing::new(dates.iter().collect());
        let matched = phrase.text();
        Ok(self.backup.candidates(&dates)?.into_iter().find(|decoded| {
            Phrase::of_word_numbers(decoded.recovered.as_slice())
                .is_ok_and(|phrase| phrase.text().as_str() == matched.as_str())
        }))
    }
}

/// What one way found.
#[derive(Debug)]
pub enum MissingCodesResult {
    /// One set of codes found.
    Found(Box<MissingCodesFound>),
    /// Every candidate, for the person to compare, a row for each phrase.
    List(Vec<MissingCodesRow>),
    /// No codes fit: what to check, as the way says it.
    None(&'static str),
    /// Several sets fit, which a fingerprint leaves only by chance: the wallet tells them apart.
    Several {
        /// How many sets of codes, or of codes and dates, fit: 2 or more.
        count: u64,
        /// That they fit and that the wallet tells which is the person's.
        message: String,
    },
    /// The host stopped the search: nothing found is told.
    Stopped,
}

/// That `count` sets of `what` fit, which the wallet tells apart.
fn several_sets(count: u64, what: &str) -> MissingCodesResult {
    MissingCodesResult::Several {
        count,
        message: format!(
            "{} of {what} fit; the wallet tells which is yours.",
            counted(count, "set")
        ),
    }
}

/// The search of codes marked with ?, for one set of codes.
#[derive(Clone, Debug)]
pub struct MissingCodesSearch {
    codes: MissingCodes,
}

impl MissingCodesSearch {
    /// The search of `codes`.
    pub const fn new(codes: MissingCodes) -> Self {
        Self { codes }
    }

    /// The codes.
    pub const fn codes(&self) -> &MissingCodes {
        &self.codes
    }

    /// The places of `codes` that cannot be read, as [`MissingCodes::places_text`] names them.
    pub fn places_text(codes: &MissingCodes) -> String {
        codes.places_text()
    }

    /// What cannot be read, and how many candidates that leaves.
    pub fn unreadable(&self) -> Result<String, ModeError> {
        let codes = &self.codes;
        // Where the phrases are not as many as the sets of codes, those too.
        let phrases = if counts_phrases(codes) {
            let gives = if codes.expected() == 1 {
                "gives"
            } else {
                "give"
            };
            format!(", which {gives} about {}", listed_text(codes)?)
        } else {
            String::new()
        };
        Ok(format!(
            "{} cannot be read: {}, about {}{phrases}.",
            Self::places_text(codes),
            counted(codes.combinations(), "combination"),
            counted(codes.expected(), "candidate")
        ))
    }

    /// Whether so many candidates are left that only a fingerprint or an address tells them.
    pub fn many(&self) -> Result<bool, ModeError> {
        Ok(!list_holds(&self.codes)?)
    }

    /// The ways offered for the codes, in order, each where it is offered and it fits.
    pub fn ways(&self) -> Result<Vec<WayChoice>, ModeError> {
        let masked = self.codes.mode().masked();
        let mut ways = Vec::new();
        for way in Way::ALL {
            if way.offered(masked) && refusal_of(way, &self.codes)?.is_none() {
                ways.push(WayChoice {
                    way,
                    label: way.label(),
                    note: way.note(masked),
                });
            }
        }
        Ok(ways)
    }

    /// Why `way` cannot tell these codes when the person names it ahead, as an option does; none
    /// when it can. An estimate is no bound: a listed run also checks its actual size.
    pub fn why_not(&self, way: Way) -> Result<Option<String>, ModeError> {
        Ok(refusal_of(way, &self.codes)?.map(|refusal| refusal.to_string()))
    }

    /// Whether the dates of these codes are needed: they were masked.
    pub const fn needs_dates(&self) -> bool {
        self.codes.mode().masked()
    }

    /// The codes whose own fingerprint is `fingerprint`, the encoded one that Encode showed.
    pub fn by_encoded_fingerprint(
        &self,
        fingerprint: &str,
    ) -> Result<WaySearch, MarkedSearchError> {
        check_fits(Way::Encoded, &self.codes)?;
        let fingerprint = parse_master_fingerprint(fingerprint)?;
        Ok(WaySearch::new(
            self.codes.clone(),
            Test::Encoded { fingerprint },
            None,
        ))
    }

    /// The codes whose phrase, with `dates`, matches the wallet. Dates with forgotten digits are
    /// searched for each candidate of the codes, so that codes and dates are found together;
    /// without dates the codes were not masked.
    pub fn by_wallet(
        &self,
        wallet: Rc<WalletCheck>,
        dates: Option<Rc<DatesAnswer>>,
    ) -> Result<WaySearch, MarkedSearchError> {
        check_fits(Way::Wallet, &self.codes)?;
        match dates {
            Some(dates) if dates.has_forgotten_digits() => {
                if !self.codes.mode().masked() {
                    return Err(MarkedSearchError::NotMasked);
                }
                Ok(WaySearch::new(
                    self.codes.clone(),
                    Test::WalletAndDates(Box::new(WalletAndDates {
                        wallet,
                        dates,
                        current: None,
                        kept: None,
                        phrases: Vec::new(),
                        sets: 0,
                    })),
                    Some(1),
                ))
            }
            dates => Ok(WaySearch::new(
                self.codes.clone(),
                Test::Wallet {
                    wallet,
                    dates: dates.map_or_else(|| Dates::new(&[]), |answer| answer.known().clone()),
                    phrases: Vec::new(),
                },
                None,
            )),
        }
    }

    /// Every candidate that gives a phrase with the complete `dates`, with that phrase and its
    /// fingerprint, at most 16 rows; [`texts::NONE_TO_LIST`] where none does. Refuses
    /// at once codes whose estimated rows exceed it; a run refuses too if the actual count does.
    pub fn listed(&self, dates: &Dates) -> Result<WaySearch, MarkedSearchError> {
        check_fits(Way::List, &self.codes)?;
        Ok(WaySearch::new(
            self.codes.clone(),
            Test::List {
                dates: dates.clone(),
            },
            Some(MAX_LISTED),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::{Date, parse_date};
    use crate::forms::Form;
    use crate::modes::Mode;
    use crate::search::{Search, Step};
    use crate::wallet::evidence::Evidence;

    const TWELVE: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

    fn run(mut search: WaySearch) -> MissingCodesResult {
        while let Step::Running(_) = search.step(32).unwrap() {}
        search.finish()
    }

    /// The public phrase's codes in `mode`, the words at `places`, from 0, marked with ?.
    fn marked(mode: Mode, dates: &[Date], places: &[usize]) -> MissingCodes {
        marked_of(TWELVE, mode, dates, places)
    }

    /// [`marked`] of another phrase.
    fn marked_of(text: &str, mode: Mode, dates: &[Date], places: &[usize]) -> MissingCodes {
        let phrase = Phrase::parse(text).unwrap();
        let shifted = mode.encode(&phrase, dates).unwrap().shifted;
        let mut words = Form::English
            .codes(shifted.as_slice())
            .unwrap()
            .split(' ')
            .map(str::to_owned)
            .collect::<Vec<String>>();
        for &place in places {
            words[place] = "?".to_owned();
        }
        MissingCodes::read(&words.join(" "), Form::English, mode).unwrap()
    }

    #[test]
    fn the_ways_follow_the_codes() {
        let date = parse_date("23-09-2026").unwrap();
        let masked_codes = MissingCodesSearch::new(marked(Mode::Seedshift, &[date], &[11]));
        let ways: Vec<Way> = masked_codes
            .ways()
            .unwrap()
            .iter()
            .map(|choice| choice.way)
            .collect();
        assert_eq!(ways, [Way::Encoded, Way::Wallet]);
        assert!(masked_codes.many().unwrap());
        let plain = MissingCodesSearch::new(marked(Mode::Direct, &[], &[11]));
        let ways: Vec<Way> = plain
            .ways()
            .unwrap()
            .iter()
            .map(|choice| choice.way)
            .collect();
        assert_eq!(ways, [Way::Wallet]);
        assert_eq!(
            plain.unreadable().unwrap(),
            "Code 12 cannot be read: 2,048 combinations, about 128 candidates."
        );
    }

    #[test]
    fn the_wallet_tells_the_codes() {
        let codes = MissingCodesSearch::new(marked(Mode::Direct, &[], &[11]));
        let wallet = WalletCheck::new(Evidence::master_fingerprint("73c5da0a").unwrap(), "");
        let result = run(codes.by_wallet(Rc::new(wallet), None).unwrap());
        let MissingCodesResult::Found(found) = result else {
            panic!("no codes found");
        };
        assert_eq!(found.backup.text().unwrap().as_str(), TWELVE);
        assert!(found.warning.is_some());
    }

    /// Where Original Seedshift codes give two phrases, the one the wallet matched is told; codes that
    /// no wallet told give none (AUD-029-FUN003).
    #[test]
    fn the_phrase_the_wallet_matched_is_told_from_the_other() {
        // Another public vector of BIP39: of "abandon … about" no date gives a second phrase.
        let legal = "legal winner thank year wave sausage worth useful legal winner thank yellow";
        let date = parse_date("04-07-1776").unwrap();
        let marked = marked_of(legal, Mode::SeedshiftLegacyValid, &[date], &[9]);
        let wallet = WalletCheck::new(Evidence::master_fingerprint("b8688df1").unwrap(), "");
        let dates = DatesAnswer::parse("04-07-1776", Some(12), true).unwrap();
        let search =
            MissingCodesSearch::new(marked).by_wallet(Rc::new(wallet), Some(Rc::new(dates)));
        let MissingCodesResult::Found(found) = run(search.unwrap()) else {
            panic!("no codes found");
        };
        assert_eq!(found.backup.candidates(&[date]).unwrap().len(), 2);
        let matched = found.matched().unwrap().expect("a phrase");
        let phrase = Phrase::of_word_numbers(matched.recovered.as_slice()).unwrap();
        assert_eq!(phrase.text().as_str(), legal);
        let untold = MissingCodesFound {
            phrase: None,
            ..*found
        };
        assert!(untold.matched().unwrap().is_none());
    }

    #[test]
    fn codes_and_dates_are_found_together() {
        let date = parse_date("23-09-2026").unwrap();
        let codes = MissingCodesSearch::new(marked(Mode::Seedshift, &[date], &[11]));
        let wallet = WalletCheck::new(Evidence::master_fingerprint("73c5da0a").unwrap(), "");
        let dates = DatesAnswer::parse("2?-09-2026", Some(12), true).unwrap();
        let search = codes
            .by_wallet(Rc::new(wallet), Some(Rc::new(dates)))
            .unwrap();
        let result = run(search);
        let MissingCodesResult::Found(found) = result else {
            panic!("no codes found");
        };
        assert_eq!(found.found_dates.unwrap().as_str(), "23-09-2026");
        assert!(found.dates.is_some());
    }

    // AUD-028-FUN001: with the last code marked, the last word that the shift gave and the one that
    // keeps the checksum give one phrase, the wallet's: it is found, by the codes that give it alone.
    #[test]
    fn one_phrase_of_two_sets_of_codes_is_found() {
        let date = parse_date("23-09-2026").unwrap();
        for typed in ["23-09-2026", "2?-09-2026"] {
            let codes = MissingCodesSearch::new(marked(Mode::SeedshiftLegacy, &[date], &[11]));
            let wallet = WalletCheck::new(Evidence::master_fingerprint("73c5da0a").unwrap(), "");
            let dates = DatesAnswer::parse(typed, Some(12), true).unwrap();
            let search = codes
                .by_wallet(Rc::new(wallet), Some(Rc::new(dates)))
                .unwrap();
            let MissingCodesResult::Found(found) = run(search) else {
                panic!("no codes found with {typed}");
            };
            assert_eq!(found.others, Some(1), "{typed}");
            let dates: Vec<Date> = found.dates.as_ref().unwrap().iter().collect();
            let phrase = found.backup.decode(&dates).unwrap();
            assert!(phrase.checksum_valid);
            assert_eq!(
                Form::English
                    .codes(phrase.recovered.as_slice())
                    .unwrap()
                    .as_str(),
                TWELVE,
                "{typed}"
            );
        }
    }

    /// The rows of a list are the sets of codes, or the phrases where a set gives several; each mode
    /// says how many its codes leave.
    #[test]
    fn a_list_is_counted_by_the_rows_it_will_have() {
        let last = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon a*";
        for (mode, each, phrases) in [
            (Mode::Direct, 1.0, false),
            (Mode::Seedshift, 1.0, false),
            (Mode::SeedshiftLegacy, 2.0 / 16.0, true),
            (Mode::SeedshiftLegacyValid, 1.0, true),
        ] {
            let codes = MissingCodes::read(last, Form::English, mode).unwrap();
            let rows = listed_rows(&codes).unwrap();
            assert_eq!(rows, codes.expected() as f64 * each, "{mode:?}");
            let told = MissingCodesSearch::new(codes).unreadable().unwrap();
            assert!(told.starts_with("Code 12 cannot be read: "), "{told}");
            assert_eq!(told.contains(", which give about "), phrases, "{told}");
        }
    }

    /// Original Seedshift codes keep no checksum: of the 100 sets that two unread digits leave, few
    /// give a phrase. The list holds those, the backup's own among them, and no other
    /// (AUD-028-FUN007).
    #[test]
    fn a_list_of_original_seedshift_codes_holds_the_sets_that_give_a_phrase() {
        let dates = [parse_date("23-09-2026").unwrap()];
        for bytes in [24, 32] {
            let entropy: Vec<u8> = (0..bytes).collect();
            let phrase = Phrase::of_entropy(&entropy).unwrap();
            let shifted = Mode::SeedshiftLegacy
                .encode(&phrase, &dates)
                .unwrap()
                .shifted;
            let codes = Form::Indexes.codes(shifted.as_slice()).unwrap();
            let mut numbers: Vec<String> = codes.split(' ').map(str::to_owned).collect();
            let at = numbers.iter().position(|number| number.len() == 4).unwrap();
            let read = numbers[at][..2].to_owned();
            let mut naive = Vec::new();
            for digits in 0..100 {
                numbers[at] = format!("{read}{digits:02}");
                let text = numbers.join(" ");
                let Ok(backup) = Backup::read(&text, Form::Indexes, Mode::SeedshiftLegacy) else {
                    continue;
                };
                for given in backup.candidates(&dates).unwrap() {
                    if given.checksum_valid {
                        let phrase = Phrase::of_word_numbers(given.recovered.as_slice()).unwrap();
                        naive.push(phrase.text().as_str().to_owned());
                    }
                }
            }
            numbers[at] = format!("{read}??");
            let marked = numbers.join(" ");
            let marked = MissingCodes::read(&marked, Form::Indexes, Mode::SeedshiftLegacy).unwrap();
            let search = MissingCodesSearch::new(marked);
            assert!(
                search
                    .ways()
                    .unwrap()
                    .iter()
                    .any(|way| way.way == Way::List)
            );
            let MissingCodesResult::List(rows) = run(search.listed(&Dates::new(&dates)).unwrap())
            else {
                panic!("no list");
            };
            let listed: Vec<String> = rows
                .iter()
                .map(|row| row.phrase.text().as_str().to_owned())
                .collect();
            assert_eq!(listed, naive);
            assert!(listed.contains(&phrase.text().as_str().to_owned()));
        }
    }

    /// Marks that leave no set of codes with a phrase are told as such, not as an empty list.
    #[test]
    fn a_list_without_a_phrase_says_so() {
        // No word that starts with "zo" keeps the checksum after these eleven.
        let codes = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon zo*";
        let codes = MissingCodes::read(codes, Form::English, Mode::Direct).unwrap();
        assert!(codes.candidates().next_codes().is_none());
        let search = MissingCodesSearch::new(codes);
        let result = run(search.listed(&Dates::new(&[])).unwrap());
        assert!(matches!(
            result,
            MissingCodesResult::None(texts::NONE_TO_LIST)
        ));
    }

    #[test]
    fn a_stopped_way_tells_nothing() {
        let codes = MissingCodesSearch::new(marked(Mode::Direct, &[], &[11]));
        let wallet = WalletCheck::new(Evidence::master_fingerprint("00000000").unwrap(), "");
        let mut search = codes.by_wallet(Rc::new(wallet), None).unwrap();
        assert!(matches!(search.step(4).unwrap(), Step::Running(_)));
        assert!(matches!(search.finish(), MissingCodesResult::Stopped));
    }

    #[test]
    fn no_list_holds_more_than_it_can() {
        let codes = MissingCodesSearch::new(marked(Mode::Direct, &[], &[11]));
        assert!(matches!(
            codes.listed(&Dates::new(&[])),
            Err(MarkedSearchError::TooManyToList(_))
        ));
        let few = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abo*";
        let few = MissingCodes::read(few, Form::English, Mode::Direct).unwrap();
        let codes = MissingCodesSearch::new(few);
        let MissingCodesResult::List(rows) = run(codes.listed(&Dates::new(&[])).unwrap()) else {
            panic!("no list");
        };
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].fingerprint, "73c5da0a");
    }
}
