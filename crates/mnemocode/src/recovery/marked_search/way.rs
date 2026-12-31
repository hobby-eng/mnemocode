//! One way of the search of marked codes, prepared with its answers: its plan first, then its run,
//! which the host steps (MnemoCode TS 0.1.0's way classes of `core/missing-codes-search.ts`).

use std::rc::Rc;

use zeroize::Zeroizing;

use super::{
    MAX_LISTED, MarkedSearchError, MissingCodesFound, MissingCodesResult, MissingCodesRow,
    listed_row, listed_text, several_sets, texts,
};
use crate::backup::Backup;
use crate::bip32::{ExtendedKey, fingerprint_hex};
use crate::bip39::phrase::Phrase;
use crate::bip39::sizes::entropy_bytes;
use crate::dates::answer::DatesAnswer;
use crate::dates::{Date, Dates};
use crate::forms::Form;
use crate::modes::Mode;
use crate::modes::seedshift::Indexes;
use crate::recovery::date_search::{
    DateMatch, DateSearch, MatchLimits, PROBE_CHECKS, SearchPace, decoded_in_sample,
    decoding_sample, seconds_each, wallet_sample,
};
use crate::recovery::marked::{MAX_FOUND_CODES, MarkedCandidates, MissingCodes};
use crate::recovery::wallet_check::WalletCheck;
use crate::search::plan::{SearchPlan, counted};
use crate::search::{Progress, Search, SearchSize, Step};
use crate::wallet::evidence::FINGERPRINT_WARNING;

/// The phrases that `backup` gives with `dates` and that pass their own checksum.
fn phrases_of(backup: &Backup, dates: &[Date]) -> Result<Vec<Phrase>, MarkedSearchError> {
    let mut phrases = Vec::new();
    for result in backup.candidates(dates)? {
        if result.checksum_valid {
            phrases.push(Phrase::of_word_numbers(result.recovered.as_slice())?);
        }
    }
    Ok(phrases)
}

/// The phrases that the word indexes `codes`, written in `form` and `mode`, give with `dates`.
fn phrases_with(
    codes: &[u16],
    form: Form,
    mode: Mode,
    dates: &Dates,
) -> Result<Vec<Phrase>, MarkedSearchError> {
    let dates: Zeroizing<Vec<Date>> = Zeroizing::new(dates.iter().collect());
    phrases_of(&Backup::of(codes, form, mode)?, &dates)
}

/// The master fingerprint of `phrase` with an empty BIP39 passphrase.
fn fingerprint_of(phrase: &Phrase) -> Result<String, MarkedSearchError> {
    Ok(fingerprint_hex(
        ExtendedKey::of_phrase(phrase, "")?.fingerprint()?,
    ))
}

/// Adds `phrase`, which the wallet check passed, unless it is known: one phrase reached by several
/// sets of codes, or of codes and dates, is one wallet.
fn add_passed(phrases: &mut Vec<Phrase>, phrase: Phrase) {
    let text = phrase.text();
    if !phrases
        .iter()
        .any(|known| known.text().as_str() == text.as_str())
    {
        phrases.push(phrase);
    }
}

/// Whether `found` takes the place of `kept`, codes that passed before it, if any: Original
/// Seedshift codes with the last word its shift gave are one phrase, those with a last word that
/// keeps the checksum leave two, of which the person would have to choose.
fn tells_more(found: &Backup, kept: Option<&Backup>) -> bool {
    kept.is_none_or(|kept| kept.gives_several() && !found.gives_several())
}

/// What is known of the search of one way where its dates have forgotten digits.
#[derive(Debug)]
pub(super) struct WalletAndDates {
    pub(super) wallet: Rc<WalletCheck>,
    pub(super) dates: Rc<DatesAnswer>,
    /// The date search of the candidate at hand, with its codes.
    pub(super) current: Option<(DateSearch, Indexes)>,
    /// The first set of codes that matched, or the first that gives one phrase alone, and the match
    /// of its dates.
    pub(super) kept: Option<(Backup, DateMatch)>,
    /// Each phrase that the wallet check passed, once over the whole search.
    pub(super) phrases: Vec<Phrase>,
    /// How many sets of codes and dates passed.
    pub(super) sets: u64,
}

/// How a way tells the right codes.
#[derive(Debug)]
pub(super) enum Test {
    Encoded {
        fingerprint: String,
    },
    Wallet {
        wallet: Rc<WalletCheck>,
        dates: Dates,
        /// Each phrase that the wallet check passed, once over the whole search.
        phrases: Vec<Phrase>,
    },
    WalletAndDates(Box<WalletAndDates>),
    List {
        dates: Dates,
    },
}

/// The date combinations that one turn of a candidate's date search tries at most.
const MOST_DATE_WORK: u32 = 1 << 16;

/// One way prepared with its answers: its plan first, then its run, which the host steps.
#[derive(Debug)]
pub struct WaySearch {
    codes: MissingCodes,
    candidates: MarkedCandidates,
    test: Test,
    max_found: u64,
    found: Vec<Backup>,
    passed: u64,
    count: u64,
    warning: Option<&'static str>,
    result: Option<MissingCodesResult>,
}

impl WaySearch {
    pub(super) fn new(codes: MissingCodes, test: Test, max_found: Option<u64>) -> Self {
        Self {
            candidates: codes.candidates(),
            codes,
            test,
            max_found: max_found.unwrap_or(MAX_FOUND_CODES),
            found: Vec::new(),
            passed: 0,
            count: 0,
            warning: None,
            result: None,
        }
    }

    /// Seconds of each candidate from the seconds a host timed of the sample's parts.
    fn seconds_each(&self, seconds: &[f64]) -> Result<f64, MarkedSearchError> {
        let word_count = self.codes.word_count();
        Ok(match &self.test {
            Test::Encoded { .. } => {
                seconds.first().copied().unwrap_or(0.0) / f64::from(PROBE_CHECKS)
            }
            Test::Wallet { .. } => {
                let per_check = seconds.first().copied().unwrap_or(0.0) / f64::from(PROBE_CHECKS);
                let decoding = seconds.get(1).copied().unwrap_or(0.0);
                decoding + self.codes.mode().checks_per_decoding(word_count)? * per_check
            }
            Test::WalletAndDates(way) => {
                let per_check = seconds.first().copied().unwrap_or(0.0) / f64::from(PROBE_CHECKS);
                let decoding = seconds.get(1).copied().unwrap_or(0.0);
                let decoded = decoded_in_sample(way.dates.combinations()) as f64;
                let pace = SearchPace {
                    per_check,
                    per_combination: decoding / decoded,
                };
                let checks = self.codes.mode().checks_per_combination(word_count)?;
                way.dates.combinations() as f64 * seconds_each(pace, checks)
            }
            Test::List { .. } => 0.0,
        })
    }

    /// The size of the search and about how long it takes here, from the seconds a host timed of
    /// each part of its sample; asked for first when it tries more than `limit`, the person's own
    /// limit, or without one takes longer than twelve hours.
    pub fn plan(
        &self,
        seconds: &[f64],
        limit: Option<u64>,
    ) -> Result<SearchPlan, MarkedSearchError> {
        let expected = self.codes.expected();
        let total = expected as f64 * self.seconds_each(seconds)?;
        Ok(match &self.test {
            Test::Encoded { .. } | Test::Wallet { .. } => {
                SearchPlan::new(counted(expected, "candidate"), expected, total, limit)
            }
            Test::WalletAndDates(way) => {
                let combinations = way.dates.combinations();
                let size = format!(
                    "{} with {} each",
                    counted(expected, "candidate"),
                    counted(combinations, "date combination")
                );
                // No candidate at all: nothing to try or time, and the run finds none at once.
                if self.codes.candidates().next_codes().is_none() {
                    return Ok(SearchPlan::new(size, 0, 0.0, limit));
                }
                SearchPlan::new(size, expected.saturating_mul(combinations), total, limit)
            }
            // Said as the list's rows; counted as the sets of codes that a limit of candidates
            // counts.
            Test::List { .. } => SearchPlan::new(listed_text(&self.codes)?, expected, 0.0, limit),
        })
    }

    /// Whether `codes`, a candidate, pass the way's test; for the date search of a candidate, none
    /// until it ended.
    fn passes(
        &mut self,
        codes: &Indexes,
        work: &mut u32,
    ) -> Result<Option<bool>, MarkedSearchError> {
        let (form, mode) = (self.codes.form(), self.codes.mode());
        match &mut self.test {
            Test::Encoded { fingerprint } => {
                let indexes: Zeroizing<Vec<usize>> = codes
                    .as_slice()
                    .iter()
                    .map(|&code| usize::from(code))
                    .collect::<Vec<usize>>()
                    .into();
                // Codes of the original Seedshift program need not keep the checksum: such a
                // filling has no fingerprint, so it is not the one.
                let matched = match Phrase::of_indexes(&indexes) {
                    Ok(phrase) => fingerprint_of(&phrase)? == *fingerprint,
                    Err(_) => false,
                };
                if matched {
                    self.warning = Some(FINGERPRINT_WARNING);
                }
                *work = work.saturating_sub(1);
                Ok(Some(matched))
            }
            Test::Wallet {
                wallet,
                dates,
                phrases,
            } => {
                *work = work.saturating_sub(1);
                let mut passed = false;
                for phrase in phrases_with(codes.as_slice(), form, mode, dates)? {
                    let answer = wallet.check(&phrase)?;
                    if answer.matched {
                        self.warning = self.warning.or(answer.warning);
                        add_passed(phrases, phrase);
                        passed = true;
                    }
                }
                Ok(Some(passed))
            }
            Test::List { dates } => {
                *work = work.saturating_sub(1);
                let phrases = phrases_with(codes.as_slice(), form, mode, dates)?;
                Ok(Some(!phrases.is_empty()))
            }
            Test::WalletAndDates(way) => way.step(codes, form, mode, work),
        }
    }

    /// The result of a search that ended.
    fn result_of(&mut self) -> Result<MissingCodesResult, MarkedSearchError> {
        let test = std::mem::replace(
            &mut self.test,
            Test::List {
                dates: Dates::new(&[]),
            },
        );
        match test {
            // Each set of codes that keeps the checksum is a phrase of its own.
            Test::Encoded { .. } => {
                Ok(self.found_one(texts::NONE_BY_FINGERPRINT, None, (self.passed, None)))
            }
            Test::Wallet {
                dates, mut phrases, ..
            } => {
                let told = (phrases.len() as u64, phrases.pop());
                Ok(self.found_one(texts::NONE_BY_WALLET, Some(dates), told))
            }
            Test::WalletAndDates(way) => Self::found_with_dates(*way),
            Test::List { dates } => self.rows(&dates),
        }
    }

    /// The set found, none, or several, as a result: several where the sets that passed give
    /// `phrases` phrases, 2 or more; `phrase` is the one that a wallet matched.
    fn found_one(
        &mut self,
        nothing: &'static str,
        dates: Option<Dates>,
        (phrases, phrase): (u64, Option<Phrase>),
    ) -> MissingCodesResult {
        // Counted by every set that passed, as the progress counts them, not by those kept.
        if phrases > 1 {
            return several_sets(self.passed, "codes");
        }
        let mut kept: Option<Backup> = None;
        for backup in self.found.drain(..) {
            if tells_more(&backup, kept.as_ref()) {
                kept = Some(backup);
            }
        }
        kept.map_or(MissingCodesResult::None(nothing), |backup| {
            MissingCodesResult::Found(Box::new(MissingCodesFound {
                backup,
                dates,
                found_dates: None,
                others: (self.passed > 1).then(|| self.passed - 1),
                warning: self.warning,
                phrase,
            }))
        })
    }

    /// The result where codes and dates were found together: two phrases fit, which a fingerprint
    /// leaves only by chance, whether they differ in their codes or only in their dates; or one.
    fn found_with_dates(way: WalletAndDates) -> Result<MissingCodesResult, MarkedSearchError> {
        if way.phrases.len() > 1 {
            return Ok(several_sets(way.phrases.len() as u64, "codes and dates"));
        }
        let Some((backup, first)) = way.kept else {
            return Ok(MissingCodesResult::None(texts::NONE_BY_WALLET));
        };
        // The codes are decoded with every date, the known ones too: the guessed ones alone give
        // another phrase (AUD-012-FUN001). Checked here, so that no host decodes another wallet.
        let dates: Zeroizing<Vec<Date>> = Zeroizing::new(first.all_dates.iter().collect());
        let matched = first.phrase.text();
        let decoded = phrases_of(&backup, &dates)?;
        if !decoded
            .iter()
            .any(|phrase| phrase.text().as_str() == matched.as_str())
        {
            return Err(MarkedSearchError::OtherWallet);
        }
        Ok(MissingCodesResult::Found(Box::new(MissingCodesFound {
            backup,
            dates: Some(first.all_dates),
            found_dates: Some(first.dates),
            others: (way.sets > 1).then(|| way.sets - 1),
            warning: first.warning,
            phrase: Some(first.phrase),
        })))
    }

    /// The rows of a list; refused where more fit than it holds.
    fn rows(&self, dates: &Dates) -> Result<MissingCodesResult, MarkedSearchError> {
        // The expected count is an average; `passed` counts every set that gives a phrase, or
        // several.
        let overflow = MarkedSearchError::ListOverflow(if listed_row(&self.codes) == "phrase" {
            "phrases"
        } else {
            "candidates"
        });
        if self.passed > MAX_LISTED {
            return Err(overflow);
        }
        let dates: Zeroizing<Vec<Date>> = Zeroizing::new(dates.iter().collect());
        let mut rows = Vec::new();
        for backup in &self.found {
            for phrase in phrases_of(backup, &dates)? {
                // One set of Original Seedshift codes may decode to two phrases.
                if rows.len() as u64 == MAX_LISTED {
                    return Err(overflow);
                }
                let fingerprint = fingerprint_of(&phrase)?;
                rows.push(MissingCodesRow {
                    codes: backup.text()?,
                    phrase,
                    fingerprint,
                });
            }
        }
        Ok(if rows.is_empty() {
            MissingCodesResult::None(texts::NONE_TO_LIST)
        } else {
            MissingCodesResult::List(rows)
        })
    }

    /// The progress so far: `total` is about how many candidates the search checks.
    fn progress(&self) -> Progress {
        Progress {
            checked: self.count,
            total: Some(self.codes.expected()),
            found: self.passed,
            matched: self.passed,
        }
    }
}

impl WalletAndDates {
    /// Steps the date search of `codes`, a candidate: whether it passes once the search ended.
    fn step(
        &mut self,
        codes: &Indexes,
        form: Form,
        mode: Mode,
        work: &mut u32,
    ) -> Result<Option<bool>, MarkedSearchError> {
        let (mut search, of) = match self.current.take() {
            Some(running) => running,
            None => {
                let limits = MatchLimits {
                    max_shown: Some(1),
                    keep: Some(u64::from(u32::MAX)),
                };
                let search = DateSearch::new(
                    codes.clone(),
                    Rc::clone(&self.dates),
                    mode,
                    Some(Rc::clone(&self.wallet)),
                    limits,
                )?;
                (search, codes.clone())
            }
        };
        let turn = (*work).clamp(1, MOST_DATE_WORK);
        let step = search.step(turn)?;
        *work = work.saturating_sub(turn);
        if matches!(step, Step::Running(_)) {
            self.current = Some((search, of));
            return Ok(None);
        }
        let mut outcome = search.finish();
        self.sets += outcome.match_count;
        for phrase in outcome.kept.phrases() {
            let phrase = phrase.map_err(crate::recovery::date_search::DateSearchError::from)?;
            add_passed(&mut self.phrases, phrase);
        }
        let Some(found) = outcome.shown.pop() else {
            return Ok(Some(false));
        };
        let backup = Backup::of(codes.as_slice(), form, mode)?;
        if tells_more(&backup, self.kept.as_ref().map(|(kept, _)| kept)) {
            self.kept = Some((backup, found));
        }
        Ok(Some(true))
    }
}

impl Search for WaySearch {
    type Outcome = MissingCodesResult;
    type Error = MarkedSearchError;

    fn size(&self) -> SearchSize {
        let expected = self.codes.expected();
        let (candidates, pace_parts) = match &self.test {
            Test::Encoded { .. } => (expected, 1),
            Test::Wallet { .. } => (expected, 2),
            Test::WalletAndDates(way) => (expected.saturating_mul(way.dates.combinations()), 2),
            Test::List { .. } => (expected, 0),
        };
        SearchSize {
            candidates,
            pace_parts,
        }
    }

    fn pace_sample(&self, part: u8) -> Result<(), MarkedSearchError> {
        let public = Phrase::of_entropy(&vec![0; entropy_bytes(self.codes.word_count())])?;
        match (&self.test, part) {
            (Test::Encoded { .. }, _) => {
                for _ in 0..PROBE_CHECKS {
                    std::hint::black_box(fingerprint_of(&public)?);
                }
            }
            (Test::Wallet { wallet, .. }, 0) => wallet_sample(wallet)?,
            (Test::Wallet { dates, .. }, _) => {
                let indexes: Vec<u16> = (0..public.len())
                    .map(|place| public.index(place).unwrap_or(0) as u16)
                    .collect();
                let backup = Backup::of(&indexes, self.codes.form(), self.codes.mode())?;
                let dates: Zeroizing<Vec<Date>> = Zeroizing::new(dates.iter().collect());
                std::hint::black_box(phrases_of(&backup, &dates)?);
            }
            (Test::WalletAndDates(way), 0) => wallet_sample(&way.wallet)?,
            (Test::WalletAndDates(way), _) => {
                let mode = self.codes.mode();
                std::hint::black_box(decoding_sample(mode, &way.dates, self.codes.word_count())?);
            }
            (Test::List { .. }, _) => {}
        }
        Ok(())
    }

    fn step(&mut self, work: u32) -> Result<Step, MarkedSearchError> {
        if self.result.is_some() {
            return Ok(Step::Done(self.progress()));
        }
        let mut left = work;
        loop {
            if left == 0 {
                return Ok(Step::Running(self.progress()));
            }
            // A candidate whose date search is under way goes on.
            let held = match &self.test {
                Test::WalletAndDates(way) => way.current.as_ref().map(|(_, codes)| codes.clone()),
                _ => None,
            };
            let codes = match held.or_else(|| self.candidates.next_codes()) {
                Some(codes) => codes,
                None => {
                    self.result = Some(self.result_of()?);
                    return Ok(Step::Done(self.progress()));
                }
            };
            let Some(passes) = self.passes(&codes, &mut left)? else {
                continue;
            };
            self.count += 1;
            if passes {
                self.passed += 1;
                if (self.found.len() as u64) < self.max_found {
                    let (form, mode) = (self.codes.form(), self.codes.mode());
                    self.found.push(Backup::of(codes.as_slice(), form, mode)?);
                }
            }
        }
    }

    fn finish(self) -> MissingCodesResult {
        self.result.unwrap_or(MissingCodesResult::Stopped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::self_check::vectors::PUBLIC_MNEMONIC;

    /// Of codes for one phrase those are kept that give it alone, whichever the search met first.
    #[test]
    fn codes_that_give_one_phrase_are_kept_before_those_that_give_two() {
        let phrase = Phrase::parse(PUBLIC_MNEMONIC).unwrap();
        let date = Date::new(2026, 9, 23).unwrap();
        let codes = Backup::encode(&phrase, &[date], Form::Unicode, Mode::SeedshiftLegacy);
        let encoding = codes.unwrap();
        // The last word written keeps the checksum; the one that the shift gave does not.
        let two = encoding.backup;
        let mut shifted = Zeroizing::new(two.indexes().to_vec());
        *shifted.last_mut().unwrap() = encoding.original_last_word.unwrap();
        let one = Backup::of(&shifted, Form::Unicode, Mode::SeedshiftLegacy).unwrap();
        assert!(two.gives_several() && !one.gives_several());
        assert!(tells_more(&one, None) && tells_more(&two, None));
        assert!(tells_more(&one, Some(&two)));
        assert!(!tells_more(&two, Some(&one)));
        assert!(!tells_more(&two, Some(&two)) && !tells_more(&one, Some(&one)));
    }
}
