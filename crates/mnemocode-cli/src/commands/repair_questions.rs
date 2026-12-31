//! The questions about repair words (docs/design/architect/adr/0013-repair-words.md): whether a new
//! backup gets them, and whether codes typed without a record end with them.

use mnemocode::backup::record::Layout;
use mnemocode::bip39::sizes::WORD_COUNTS;
use mnemocode::forms::Form;
use mnemocode::repair::Redundancy;

use super::asking::ask_list;
use crate::gate::Stop;
use crate::terminal::{Choice, Explanation, readme_link};

/// What stands greyed where repair words were chosen: shares do not take them.
pub(crate) const NOT_WITH_REPAIR: &str = "not with repair words";

/// Whether repair words follow the codes, and how many: `Some(None)` for none, none for back.
pub(crate) fn ask_repair() -> Result<Option<Option<Redundancy>>, Stop> {
    let choices = [
        Choice::noted("No", "the codes alone", None),
        Choice::noted(
            "3 repair words",
            "put right one wrong code and one unreadable, or three unreadable",
            Some(Redundancy::Three),
        ),
        Choice::noted(
            "6 repair words",
            "put right up to three wrong codes, or six unreadable",
            Some(Redundancy::Six),
        ),
    ];
    let explanation = Explanation {
        lines: vec![
            "Extra codes after the backup's own, made from them, so that Decode puts a few wrong or unreadable codes right. They are as secret as the codes, and Decode needs to be told they are there.".to_owned(),
        ],
        more: vec![readme_link("repair-words")],
    };
    ask_list("Add repair words?", "Repair", &choices, Some(&explanation))
}

/// The question of the repair words of typed codes, which the sheet for heirs names.
const REPAIR_QUESTION: &str = "Do these codes end with repair words?";

/// Its answer for codes of `words` words with `repair` repair words after them.
pub(crate) fn repair_answer(words: usize, repair: usize) -> String {
    format!("{words} words, then {repair} repair words")
}

/// Whether the codes `text` in `form` end with repair words, where their count allows it: the
/// layout chosen, `Some(None)` for none or where no layout fits, none for back. The person says
/// it: a count may fit a phrase alone and several layouts, and the program never picks one.
pub(crate) fn asked_layout(text: &str, form: Form) -> Result<Option<Option<Layout>>, Stop> {
    let Ok(places) = form.places(text) else {
        return Ok(Some(None));
    };
    let count = places.len();
    let layouts: Vec<Layout> = [Redundancy::Three, Redundancy::Six]
        .into_iter()
        .filter_map(|redundancy| {
            let words = count.checked_sub(redundancy.words())?;
            WORD_COUNTS
                .contains(&words)
                .then_some(Layout { words, redundancy })
        })
        .collect();
    if layouts.is_empty() {
        return Ok(Some(None));
    }
    let mut choices = Vec::new();
    if WORD_COUNTS.contains(&count) {
        choices.push(Choice::noted("No", &format!("{count} words"), None));
    }
    for layout in layouts {
        choices.push(Choice::new(
            &repair_answer(layout.words, layout.redundancy.words()),
            Some(layout),
        ));
    }
    let explanation = Explanation {
        lines: vec![
            "Repair words, made when the backup was encoded, put a few wrong or unreadable codes right. The backup does not say whether it has them.".to_owned(),
        ],
        more: vec![readme_link("repair-words")],
    };
    ask_list(REPAIR_QUESTION, "Repair", &choices, Some(&explanation))
}
