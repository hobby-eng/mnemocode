//! The sheet for heirs on the command line (MnemoCode TS 0.1.0's `cli/heir-sheet.ts`,
//! CAP-CARDS-HEIR-SHEET-TEXT): its route through the start menu, its size, and saving it. The words
//! and the layout are the cards crate's; the route names the menu's entries, questions and answers,
//! and the one address it prints is the repository's, whose README leads to the guide for heirs.

use std::fmt;

use mnemocode::modes::Mode;
use mnemocode::refusal::Refusal;
use mnemocode_cards::heir::{
    HeirError, HeirRoute, HeirSheetFacts, HeirSheetSize, heir_sheet_text, render_heir_sheet,
};
use mnemocode_cards::pdf::document;
use mnemocode_cards::scene::UiFont;

use super::VERSION;
use super::backup_questions::{
    ENCODED_SEEDSHIFT_QUESTION, SHARE_SEEDSHIFT_QUESTION, encoded_seedshift_label,
    share_seedshift_label,
};
use super::menu_entries::{
    ALL_CODES_ANSWER, DECODE, PATTERN_SOURCE, PHRASE_WORDS_QUESTION, RESTORE, TYPED_SOURCE,
    phrase_words_answer, shown_entry,
};
use super::repair_questions::repair_answer;
use super::resolved;
use super::saving::{ResultName, save_output};
use crate::args::{Parsed, value};
use crate::gate::Stop;
use crate::os;
use crate::output::shown_path;
use crate::terminal::{README_URL, saved};

/// A size without a sheet.
#[derive(Debug)]
struct SizeWithoutSheet;

impl fmt::Display for SizeWithoutSheet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("--heir-sheet-size needs --heir-sheet.")
    }
}

impl std::error::Error for SizeWithoutSheet {}

impl Refusal for SizeWithoutSheet {
    fn code(&self) -> &'static str {
        "cli.heir-sheet.heir-sheet-size-heir-sheet"
    }
}

/// ", then `dates`" after what is typed, or nothing when no dates are asked.
fn then_dates(dates: Option<&str>) -> String {
    dates.map_or_else(String::new, |dates| format!(", then {dates}"))
}

/// The way through MnemoCode's start menu, as a double-click opens it.
struct MenuRoute;

impl HeirRoute for MenuRoute {
    fn subtitle(&self) -> String {
        format!("Made with MnemoCode {VERSION}, free and offline.")
    }

    fn address(&self) -> String {
        README_URL.to_owned()
    }

    fn start(&self) -> Vec<String> {
        vec![
            format!(
                "On a computer you trust, open {README_URL}, download MnemoCode under \"Releases\" and check it as the guide for heirs there says."
            ),
            "Go offline, then start MnemoCode by a double-click: it shows a menu.".to_owned(),
        ]
    }

    fn decode(&self, mode: Mode, words: usize, dates: Option<&str>) -> Vec<String> {
        vec![
            format!(
                "Choose \"{}\", then \"{TYPED_SOURCE}\". To \"{PHRASE_WORDS_QUESTION}\" answer \"{}\", and to \"{ENCODED_SEEDSHIFT_QUESTION}\" answer \"{}\".",
                shown_entry(DECODE),
                phrase_words_answer(words),
                encoded_seedshift_label(mode)
            ),
            format!(
                "Type the backup{}. MnemoCode shows the seed phrase.",
                then_dates(dates)
            ),
        ]
    }

    /// The number of words would cut the repair words off, as it cuts the decoys of printed cards.
    fn decode_repaired(
        &self,
        mode: Mode,
        words: usize,
        repair: usize,
        dates: Option<&str>,
    ) -> Vec<String> {
        vec![
            format!(
                "Choose \"{}\", then \"{TYPED_SOURCE}\". To \"{PHRASE_WORDS_QUESTION}\" answer \"{ALL_CODES_ANSWER}\", and to \"{ENCODED_SEEDSHIFT_QUESTION}\" answer \"{}\".",
                shown_entry(DECODE),
                encoded_seedshift_label(mode)
            ),
            format!(
                "Type the backup with its repair words, ? for a code you cannot read, and answer \"{}\"{}. MnemoCode shows the seed phrase.",
                repair_answer(words, repair),
                dates.map_or_else(String::new, |dates| format!(", then type {dates}"))
            ),
        ]
    }

    fn restore(&self, mode: Mode, threshold: usize, dates: Option<&str>) -> Vec<String> {
        vec![
            format!(
                "Choose \"{}\". To \"{SHARE_SEEDSHIFT_QUESTION}\" answer \"{}\".",
                shown_entry(RESTORE),
                share_seedshift_label(mode)
            ),
            format!(
                "Type any {threshold} shares, separated by \"{}\"{}. MnemoCode shows the seed phrase.",
                mnemocode::sskr::typed::SHARE_SEPARATOR,
                then_dates(dates)
            ),
        ]
    }

    fn restore_patterns(&self, mode: Mode, threshold: usize, dates: Option<&str>) -> Vec<String> {
        vec![
            format!(
                "Choose \"{}\". To \"{SHARE_SEEDSHIFT_QUESTION}\" answer \"{}\".",
                shown_entry(RESTORE),
                share_seedshift_label(mode)
            ),
            format!(
                "Give the folder that holds the PDFs of any {threshold} patterns, copied into one folder, or type their legend lines, separated by \"{}\"{}. MnemoCode shows the seed phrase.",
                mnemocode::sskr::typed::SHARE_SEPARATOR,
                then_dates(dates)
            ),
        ]
    }

    fn read_pattern(&self, mode: Mode, dates: Option<&str>) -> Vec<String> {
        vec![
            format!(
                "Choose \"{}\", then \"{PATTERN_SOURCE}\" and give its PDF, or \"{TYPED_SOURCE}\" and type its legend line.",
                shown_entry(DECODE)
            ),
            format!(
                "To \"{ENCODED_SEEDSHIFT_QUESTION}\" answer \"{}\"{}. MnemoCode shows the seed phrase.",
                encoded_seedshift_label(mode),
                dates.map_or_else(String::new, |dates| format!(", then type {dates}"))
            ),
        ]
    }

    fn date_digit_help(&self) -> Option<String> {
        // Decode and Restore both take it where they ask for the dates; the menu's own entry for a
        // forgotten digit reads no shares.
        Some("If a digit of a date is unclear, type ? for it: every digit is tried.".to_owned())
    }
}

/// The size of the sheet; checked before any secret is asked.
fn sheet_size(parsed: &Parsed) -> Result<HeirSheetSize, HeirError> {
    HeirSheetSize::parse(value(parsed, "heir-sheet-size"))
}

/// Refuses a size without a sheet, or a size that does not exist.
pub(crate) fn validate_heir_sheet_options(parsed: &Parsed) -> Result<(), Stop> {
    if parsed.contains_key("heir-sheet-size") && !parsed.contains_key("heir-sheet") {
        return Err(SizeWithoutSheet.into());
    }
    sheet_size(parsed)?;
    Ok(())
}

/// Saves the sheet when --heir-sheet names a file, as every result is saved.
pub(crate) fn save_heir_sheet(parsed: &mut Parsed, facts: &HeirSheetFacts) -> Result<(), Stop> {
    let size = sheet_size(parsed)?;
    if !parsed.contains_key("heir-sheet") {
        return Ok(());
    }
    let font = UiFont::load();
    let name = ResultName::one("The sheet for heirs");
    let text = heir_sheet_text(&MenuRoute, facts)?;
    let pages = render_heir_sheet(&font, &text, size)?;
    let bytes = document(&font, &pages)?;
    let path = save_output(parsed, "heir-sheet", name, |path| {
        os::publish_new_file(&resolved(path), &bytes)
    })?;
    if let Some(path) = path {
        saved(&format!(
            "Saved instructions for heirs: {}",
            shown_path(&path)
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use mnemocode::forms::Form;
    use mnemocode_cards::heir::HeirBackup;

    use super::*;

    /// The steps for `backup` in `mode`, on sheets of both sizes.
    fn steps_of(backup: HeirBackup, mode: Mode) -> String {
        let facts = HeirSheetFacts {
            backup,
            mode,
            dates: if mode.masked() { 2 } else { 0 },
        };
        let text = heir_sheet_text(&MenuRoute, &facts).unwrap();
        for size in HeirSheetSize::ALL {
            render_heir_sheet(&UiFont::load(), &text, size).unwrap();
        }
        text.steps.join(" ")
    }

    /// The legend of a pattern does not name its mode, and the wrong answer gives another valid
    /// phrase: the sheet names the answer, on sheets of both sizes (AUD-028-UI003).
    #[test]
    fn the_route_of_a_pattern_names_the_answer_to_the_seedshift_question() {
        for (mode, answer) in [
            (Mode::Direct, "answer \"No\". MnemoCode"),
            (
                Mode::Seedshift,
                "answer \"MnemoCode Seedshift\", then type the secret dates",
            ),
            (
                Mode::SeedshiftLegacy,
                "answer \"Original Seedshift\", then type the secret dates",
            ),
        ] {
            let steps = steps_of(HeirBackup::Pattern { words: 24 }, mode);
            assert!(steps.contains(ENCODED_SEEDSHIFT_QUESTION), "{steps}");
            assert!(steps.contains(answer), "{steps}");
        }
    }

    /// The answer with the number of words is for printed cards and cuts the repair words off: a
    /// backup with them is led past it, on sheets of both sizes (AUD-028-UI002).
    #[test]
    fn the_route_of_a_backup_with_repair_words_keeps_them() {
        for (mode, form) in [
            (Mode::Direct, Form::Unicode),
            (Mode::Direct, Form::Indexes),
            (Mode::Seedshift, Form::English),
            (Mode::Seedshift, Form::Unicode),
        ] {
            for (words, repair) in [(12, 3), (24, 6)] {
                let backup = HeirBackup::Encoded {
                    form,
                    words,
                    repair,
                };
                let steps = steps_of(backup, mode);
                assert!(steps.contains("answer \"All the codes I type\""), "{steps}");
                let layout = format!("answer \"{words} words, then {repair} repair words\"");
                assert!(steps.contains(&layout), "{steps}");
                assert!(!steps.contains(&format!("\"{words} words\"")), "{steps}");
            }
        }
    }
}
