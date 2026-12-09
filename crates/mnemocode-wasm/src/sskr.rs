//! The shares part for a page (`browser-sskr`): a backup split into shares, shares restored and
//! checked, a share converted between forms or its QR code checked, and the part's self-check.
//! Secrets cross as `JsValue`s that Rust reads (ARCHITECTURE.md §6); returned shares are JS strings
//! the page drops soon after. A repair that needs a long search belongs to the recovery part.

use mnemocode::bip39::phrase::Phrase;
use mnemocode::checks::Part;
use mnemocode::modes::Mode;
use mnemocode::sskr::forms::{ShareFormat, check_share_qr, read_share};
use mnemocode::sskr::keeping::{Packaging, share_keeping_note};
use mnemocode::sskr::repair::report::{RepairReport, ReportLine};
use mnemocode::sskr::restore::ShareSet;
use mnemocode::sskr::share::{MAX_GROUPS, Share};
use mnemocode::sskr::split::{Group, SplitError, split_backup, split_groups};
use wasm_bindgen::prelude::*;

use crate::host::{
    BrowserRandom, after_secret, name, optional_text, phrase_and_dates, place, refused, self_check,
    text,
};

#[wasm_bindgen]
extern "C" {
    /// A page's `Uint32Array` of group numbers, read where it is: its length first, so that one
    /// past the bound is refused before any of it is copied (AUD-022-API001).
    #[wasm_bindgen(typescript_type = "Uint32Array")]
    pub type GroupNumbers;
    #[wasm_bindgen(method, structural, getter)]
    fn length(this: &GroupNumbers) -> u32;
    #[wasm_bindgen(method, structural, indexing_getter)]
    fn get(this: &GroupNumbers, index: u32) -> u32;
}

/// The numbers of `groups`, at most a threshold and a count for each of [`MAX_GROUPS`] groups;
/// none past them, none of them read.
fn group_numbers(length: u32, get: impl Fn(u32) -> u32) -> Option<Vec<u32>> {
    (usize::try_from(length).ok()? <= 2 * MAX_GROUPS).then(|| (0..length).map(get).collect())
}

/// The shares of one split, each written in one form, in member order.
#[wasm_bindgen]
pub struct SplitShares {
    shares: Vec<Share>,
    format: ShareFormat,
    masked: bool,
    original_last_word: Option<u16>,
}

impl SplitShares {
    /// [`SplitShares::split`] of the text read.
    fn split_text(
        phrase: &str,
        dates: &str,
        mode: &str,
        threshold: f64,
        count: f64,
        format: &str,
    ) -> Result<Self, JsValue> {
        let mode = Mode::named(mode).map_err(|refusal| refused(&refusal))?;
        let format = ShareFormat::named(format).map_err(|refusal| refused(&refusal))?;
        let (phrase, dates) = phrase_and_dates(phrase, dates)?;
        let split = split_backup(
            &phrase,
            mode,
            &dates,
            place(threshold),
            place(count),
            &mut BrowserRandom,
        )
        .map_err(|refusal| refused(&refusal))?;
        Ok(Self {
            shares: split.shares,
            format,
            masked: mode.masked(),
            original_last_word: split.original_last_word,
        })
    }

    /// [`SplitShares::split_groups`] of the text read.
    fn groups_of_text(
        phrase: &str,
        group_threshold: f64,
        groups: &[u32],
        format: &str,
    ) -> Result<Self, JsValue> {
        let format = ShareFormat::named(format).map_err(|refusal| refused(&refusal))?;
        // Bounded before anything is made of them (AUD-022-API001).
        let (pairs, odd) = groups.as_chunks::<2>();
        if pairs.is_empty() || pairs.len() > MAX_GROUPS || !odd.is_empty() {
            return Err(refused(&SplitError::Groups));
        }
        let groups: Vec<Group> = pairs
            .iter()
            .map(|&[threshold, count]| Group {
                threshold: place(f64::from(threshold)),
                count: place(f64::from(count)),
            })
            .collect();
        let phrase = Phrase::parse(phrase).map_err(|refusal| refused(&refusal))?;
        let shares = split_groups(&phrase, place(group_threshold), &groups, &mut BrowserRandom)
            .map_err(|refusal| refused(&refusal))?;
        Ok(Self {
            shares,
            format,
            masked: false,
            original_last_word: None,
        })
    }

    /// The note the shares are kept with, saved as `packaging`.
    fn keeping_note_of(&self, packaging: Packaging) -> Result<String, JsValue> {
        share_keeping_note(&self.shares, packaging, self.masked)
            .map_err(|refusal| refused(&refusal))
    }
}

#[wasm_bindgen]
impl SplitShares {
    /// `phrase` masked in `mode` with `dates` (a typed line of them; undefined: none) and split
    /// into `count` shares, `threshold` of them needed, written in `format` (a share form's name);
    /// every new split is restored, each share checked, before it is given out.
    pub fn split(
        phrase: JsValue,
        dates: JsValue,
        mode: JsValue,
        threshold: f64,
        count: f64,
        format: JsValue,
    ) -> Result<SplitShares, JsValue> {
        after_secret(|| {
            Self::split_text(
                &text(&phrase)?,
                &optional_text(&dates)?,
                &name(&mode),
                threshold,
                count,
                &name(&format),
            )
        })
    }

    /// `phrase` itself split into groups, `group_threshold` of them needed: `groups` holds a
    /// threshold and a count for each group in turn, within SSKR's limits (up to 16 groups of up
    /// to 16 shares; a threshold of 1 only for a group of one share). Written in `format`, each
    /// group's shares in member order, the groups in order; restored and checked as `split`'s.
    /// `groups` is read in place, its length first: past 32 numbers it is refused before any is
    /// copied, and before the phrase is read.
    #[wasm_bindgen(js_name = splitGroups)]
    pub fn split_groups(
        phrase: JsValue,
        group_threshold: f64,
        groups: &GroupNumbers,
        format: JsValue,
    ) -> Result<SplitShares, JsValue> {
        let numbers = group_numbers(groups.length(), |index| groups.get(index));
        after_secret(|| {
            let numbers = numbers.ok_or_else(|| refused(&SplitError::Groups))?;
            Self::groups_of_text(&text(&phrase)?, group_threshold, &numbers, &name(&format))
        })
    }

    /// The shares, each written in the form chosen, in member order, a split into groups group by
    /// group.
    pub fn shares(&self) -> Vec<String> {
        after_secret(|| {
            self.shares
                .iter()
                .map(|share| self.format.write(share).as_str().to_owned())
                .collect()
        })
    }

    /// With the Original Seedshift, the English word the page shows the person to remember: the
    /// restore asks for it to give the phrase back exactly. Undefined in any other mode.
    #[wasm_bindgen(js_name = originalLastWord)]
    pub fn original_last_word(&self) -> Option<String> {
        after_secret(|| {
            self.original_last_word
                .map(|index| mnemocode::bip39::table::english()[usize::from(index)].to_owned())
        })
    }

    /// The note the shares are kept with, saved as `packaging` ("file", "folder", "files",
    /// "folders" or "pages").
    #[wasm_bindgen(js_name = keepingNote)]
    pub fn keeping_note(&self, packaging: JsValue) -> Result<String, JsValue> {
        let packaging = Packaging::named(&name(&packaging)).map_err(|refusal| refused(&refusal))?;
        // Under the scrub: the note compares the shares' payloads (AUD-017 review).
        after_secret(|| self.keeping_note_of(packaging))
    }
}

/// The phrase that shares restore, with what checked it and what a repair filled in.
#[wasm_bindgen]
pub struct RestoredShares(ShareSet);

/// The texts of `shares`, each a page's string.
fn texts(shares: &[JsValue]) -> Result<Vec<String>, JsValue> {
    shares.iter().map(text).collect()
}

#[wasm_bindgen]
impl RestoredShares {
    /// Restores the one phrase `shares` hold, each in any form, with elements marked with ? where
    /// unreadable; every share is checked against it. A repair that needs a long search, or that
    /// more than one phrase passes, is refused here; the assessment of marked shares runs at once,
    /// until the recovery binding steps it as a host steps a search.
    pub fn restore(shares: Vec<JsValue>) -> Result<RestoredShares, JsValue> {
        after_secret(|| {
            ShareSet::combine(&texts(&shares)?, None)
                .map(RestoredShares)
                .map_err(|refusal| refused(&refusal))
        })
    }

    /// The phrase the shares hold: for a Seedshift backup, the masked phrase.
    pub fn phrase(&self) -> String {
        after_secret(|| self.0.phrase().text().as_str().to_owned())
    }

    /// The shares, as read or repaired, each written in its own form, in the order given.
    pub fn shares(&self) -> Vec<String> {
        after_secret(|| {
            self.0
                .shares()
                .iter()
                .map(|share| share.format.write(&share.share).as_str().to_owned())
                .collect()
        })
    }

    /// Whether every share took part, every element is settled, and a digest checked the phrase.
    #[wasm_bindgen(getter)]
    pub fn checked(&self) -> bool {
        self.0.checked()
    }

    /// The warning for shares that took no part, or for a phrase no digest checked.
    #[wasm_bindgen(js_name = uncheckedNote)]
    pub fn unchecked_note(&self) -> Option<String> {
        self.0.unchecked_note(None)
    }

    /// What a repair filled in, share by share, then the notes on guesses and on correcting the
    /// written copy.
    #[wasm_bindgen(js_name = repairLines)]
    pub fn repair_lines(&self) -> Vec<String> {
        after_secret(|| {
            RepairReport::repair_lines(&self.0, None)
                .into_iter()
                .filter_map(|line| match line {
                    ReportLine::Warning(text)
                    | ReportLine::Notice(text)
                    | ReportLine::Hint(text) => Some(text),
                    ReportLine::Filled(text) => Some(text.as_str().to_owned()),
                    ReportLine::Status { .. } | ReportLine::More(_) => None,
                })
                .collect()
        })
    }

    /// Groups of the set that restore the phrase.
    #[wasm_bindgen(getter, js_name = groupThreshold)]
    pub fn group_threshold(&self) -> usize {
        self.0.group_threshold()
    }

    /// Words of the phrase.
    #[wasm_bindgen(getter, js_name = wordCount)]
    pub fn word_count(&self) -> usize {
        self.0.word_count()
    }
}

/// The form `share` is written in, by its name.
#[wasm_bindgen(js_name = shareForm)]
pub fn share_form(share: JsValue) -> Result<String, JsValue> {
    after_secret(|| {
        read_share(&text(&share)?)
            .map(|read| read.format.name().to_owned())
            .map_err(|refusal| refused(&refusal))
    })
}

/// `share`, in any form, written in `format`.
#[wasm_bindgen(js_name = writeShare)]
pub fn write_share(share: JsValue, format: JsValue) -> Result<String, JsValue> {
    after_secret(|| {
        let format = ShareFormat::named(&name(&format)).map_err(|refusal| refused(&refusal))?;
        read_share(&text(&share)?)
            .map(|read| format.write(&read.share).as_str().to_owned())
            .map_err(|refusal| refused(&refusal))
    })
}

/// Refuses a share QR code whose `payload` holds another share than the cards print: the share of
/// `colors` or, where the cards print them, of `labels` (undefined: the colors alone).
#[wasm_bindgen(js_name = checkShareQr)]
pub fn check_qr(colors: JsValue, payload: JsValue, labels: JsValue) -> Result<(), JsValue> {
    after_secret(|| {
        let labels = if labels.is_undefined() {
            None
        } else {
            Some(text(&labels)?)
        };
        check_share_qr(&text(&colors)?, &text(&payload)?, labels.as_deref())
            .map_err(|refusal| refused(&refusal))
    })
}

/// The shares part's known answers: the startup cases, or with `full` every case.
#[wasm_bindgen(js_name = selfCheckSskr)]
pub fn self_check_sskr(full: bool) -> Result<(), JsValue> {
    self_check(Part::Sskr, full)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mnemocode::self_check::vectors::{MASKED_DATE, PUBLIC_MNEMONIC};

    #[test]
    fn a_split_is_written_restored_and_kept() {
        let split = SplitShares::split_text(
            PUBLIC_MNEMONIC,
            MASKED_DATE,
            "seedshift",
            2.0,
            3.0,
            "colors",
        )
        .unwrap();
        let shares = split.shares();
        assert_eq!(shares.len(), 3);
        assert!(shares[0].starts_with('#'));
        let restored = ShareSet::combine(&shares[1..], None).unwrap();
        assert_ne!(restored.phrase().text().as_str(), PUBLIC_MNEMONIC);
        assert!(
            split
                .keeping_note_of(Packaging::Files)
                .unwrap()
                .starts_with("Any 2 of the 3 shares are enough to restore the masked phrase")
        );
        assert!(self_check_sskr(false).is_ok());
    }

    /// Group numbers past the bound are refused without one of them read; those within are read
    /// in order (AUD-022-API001).
    #[test]
    fn group_numbers_past_the_bound_are_not_read() {
        let read = std::cell::Cell::new(0);
        let get = |index| {
            read.set(read.get() + 1);
            index + 1
        };
        assert_eq!(group_numbers(33, get), None);
        assert_eq!(read.get(), 0);
        assert_eq!(group_numbers(4, get), Some(vec![1, 2, 3, 4]));
        assert_eq!(
            group_numbers(32, get).map(|numbers| numbers.len()),
            Some(32)
        );
    }

    /// A split into groups, as the Deriver's panel asks: two groups needed of 2 of 3 and 3 of 5,
    /// written as Bytewords and restored by enough shares of both.
    #[test]
    fn a_split_into_groups_is_written_and_restored() {
        let split =
            SplitShares::groups_of_text(PUBLIC_MNEMONIC, 2.0, &[2, 3, 3, 5], "words").unwrap();
        let shares = split.shares();
        assert_eq!(shares.len(), 8);
        assert!(!shares[0].starts_with("ur:"));
        let picked = [&shares[0], &shares[2], &shares[3], &shares[5], &shares[7]];
        let restored = ShareSet::combine(&picked, None).unwrap();
        assert_eq!(restored.phrase().text().as_str(), PUBLIC_MNEMONIC);
        assert!(
            split
                .keeping_note_of(Packaging::File)
                .unwrap()
                .starts_with("These shares belong to 2 groups")
        );
    }
}
