//! A list chosen with the arrow keys or an entry's key, a digit or a letter (MnemoCode TS 0.1.0's
//! `cli/terminal-choice.ts`, CAP-CLI-QUESTIONS), drawn on standard error: the question stands
//! apart, wrapped, with a warning above it and its explanation below; once it is answered, the
//! question and its list are replaced by one line, its label and the chosen entry.

use std::fmt::Display;
use std::sync::{Mutex, MutexGuard, PoisonError};

use mnemocode::secret::SecretText;
use mnemocode::text::space::trim;
use mnemocode::text::utf8::not_utf8_text;
use mnemocode::text::words::list_in_words;

use super::answer::{Hints, answer_end_row};
use super::keys::{Interrupted, Key, Keys, read_key};
use super::line::{LineOptions, LineOutcome, read_line};
use super::page::{before_question, keep_readable};
use super::{
    ANSWER_LABEL_WIDTH, Channel, ERASE_BELOW, NoticeKind, TEXT_WIDTH, beside_mark, columns,
    cursor_up, error_line, error_raw, fact_line, notice_lines, output_rows, paint, question_ended,
    rows, shown_width, step_begin, style,
};

/// Marker, number and the gaps before a label: "› 1  ".
const LABEL_INDENT: usize = 5;
/// The spaces between a label, padded to the longest one, and its grey note.
const NOTE_GAP: &str = "  ";
/// The entries that a digit chooses at once.
const DIGIT_PLACES: usize = 9;
/// Indents of an explanation and of its links under "More:".
const TEXT_INDENT: &str = "  ";
const LINK_INDENT: &str = "    ";

/// The key that chooses an entry at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shortcut {
    /// The digit of its place in the list, the first nine.
    Place,
    /// A key of its own, a digit or a lower-case letter, or none.
    Own(Option<char>),
}

/// One entry of a list.
#[derive(Clone, Debug)]
pub(crate) struct Choice<T> {
    pub(crate) label: String,
    /// Grey text after the label.
    pub(crate) note: Option<String>,
    /// A grey second line under the note, such as an example.
    pub(crate) example: Option<String>,
    pub(crate) shortcut: Shortcut,
    pub(crate) value: T,
    /// Visible but skipped by navigation and shortcuts when false.
    pub(crate) enabled: bool,
}

impl<T> Choice<T> {
    /// An entry of `label` without a note.
    pub(crate) fn new(label: &str, value: T) -> Self {
        Self {
            label: label.to_owned(),
            note: None,
            example: None,
            shortcut: Shortcut::Place,
            enabled: true,
            value,
        }
    }

    /// An entry of `label` with its grey `note`.
    pub(crate) fn noted(label: &str, note: &str, value: T) -> Self {
        Self {
            label: label.to_owned(),
            note: Some(note.to_owned()),
            example: None,
            shortcut: Shortcut::Place,
            enabled: true,
            value,
        }
    }

    /// The key that chooses it at `place`.
    fn shortcut_at(&self, place: usize) -> Option<char> {
        match self.shortcut {
            Shortcut::Place if place < DIGIT_PLACES => char::from_digit(place as u32 + 1, 10),
            Shortcut::Place => None,
            Shortcut::Own(key) => key,
        }
    }
}

/// Text shown between a question and its entries: short lines, and links under "More:".
#[derive(Clone, Debug, Default)]
pub(crate) struct Explanation {
    pub(crate) lines: Vec<String>,
    pub(crate) more: Vec<String>,
}

/// How a list is asked.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ListQuestion<'a> {
    pub(crate) question: &'a str,
    /// The label of the answer in the line it leaves.
    pub(crate) label: &'a str,
    /// What Escape does, for the key hint.
    pub(crate) quit: &'a str,
    pub(crate) explanation: Option<&'a Explanation>,
}

/// What a list gave.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Chosen<T> {
    /// The value of the entry chosen.
    One(T),
    /// Escape.
    Back,
    /// Ctrl+C.
    Cancelled,
}

/// Starts drawing a question below `warned`: a blank line first, unless the step's screen was just
/// drawn anew or the menu's heading is right above, which end with one already. The blank lines
/// written, 0 or 1.
fn start_question(warned: &[String]) -> usize {
    let lead = usize::from(!step_begin() && !right_under_heading());
    error_raw(&"\n".repeat(lead));
    for line in warned {
        error_line(line);
    }
    lead
}

/// The rows that `lines` take now; a line may hold line breaks.
pub(crate) fn rows_of(lines: &[String]) -> usize {
    lines
        .iter()
        .flat_map(|line| line.split('\n'))
        .map(output_rows)
        .sum()
}

/// A question as it is drawn: in bold, wrapped to TEXT_WIDTH.
fn shown_question(question: &str) -> String {
    beside_mark("", 0, question, &|line| {
        paint(Channel::Error, style::STRONG, line)
    })
    .join("\n")
}

/// `text` cut to `room` characters with "…" at the end, so that it cannot wrap the line.
fn shortened(text: &str, room: usize) -> String {
    if text.chars().count() <= room {
        return text.to_owned();
    }
    let kept: String = text.chars().take(room.saturating_sub(1)).collect();
    format!("{kept}…")
}

/// The width of the longest label of `choices`.
fn label_width<T>(choices: &[Choice<T>]) -> usize {
    choices
        .iter()
        .map(|choice| choice.label.chars().count())
        .max()
        .unwrap_or(0)
}

/// The characters that a note or an example has beside the longest label within TEXT_WIDTH; a
/// longer one is cut, which a list of the program must never need.
pub(crate) fn notes_room<T>(choices: &[Choice<T>]) -> usize {
    TEXT_WIDTH.saturating_sub(LABEL_INDENT + label_width(choices) + NOTE_GAP.len())
}

/// The lines of a list; the chosen entry has a cyan marker and a bold label. Every entry takes the
/// same rows, so that none runs into the next: its note whole on one row, and where an
/// entry of the list has an example on a second row, every entry has one, empty where it has none.
fn list_lines<T>(choices: &[Choice<T>], selected: usize) -> Vec<String> {
    let channel = Channel::Error;
    let width = label_width(choices);
    let room = notes_room(choices);
    let beside = " ".repeat(LABEL_INDENT + width + NOTE_GAP.len());
    let examples = choices.iter().any(|choice| choice.example.is_some());
    choices
        .iter()
        .enumerate()
        .flat_map(|(index, choice)| {
            let key = choice
                .shortcut_at(index)
                .map_or_else(|| " ".to_owned(), |key| key.to_string());
            let number = paint(channel, style::MUTED, &key);
            let chosen = index == selected;
            let marker = if chosen {
                paint(channel, style::ACCENT, "›")
            } else {
                " ".to_owned()
            };
            let label = shown_label(choice, chosen);
            // Whole on one row, never wrapped beside the labels.
            let first = match choice.note.as_deref() {
                None => format!("{marker} {number}  {label}"),
                Some(note) => format!(
                    "{marker} {number}  {label}{}{NOTE_GAP}{}",
                    " ".repeat(width - choice.label.chars().count()),
                    paint(channel, style::MUTED, note)
                ),
            };
            let mut rows = vec![first];
            if let Some(example) = &choice.example {
                let shown = paint(channel, style::MUTED, &shortened(example, room));
                rows.push(format!("{beside}{shown}"));
            } else if examples {
                rows.push(String::new());
            }
            rows
        })
        .collect()
}

/// The label of an entry: grey where it cannot be chosen, bold where it is selected.
fn shown_label<T>(choice: &Choice<T>, chosen: bool) -> String {
    let channel = Channel::Error;
    if !choice.enabled {
        paint(channel, style::MUTED, &choice.label)
    } else if chosen {
        paint(channel, style::STRONG, &choice.label)
    } else {
        choice.label.clone()
    }
}

/// The digits of a list in words: "1 to 9", or "7, 8, 9 or 0" where the entries that ask for a
/// secret are left out.
fn digits_in_words(digits: &[u32]) -> String {
    let lowest = digits.iter().copied().min().unwrap_or(0);
    let highest = digits.iter().copied().max().unwrap_or(0);
    if digits.len() == 1 {
        lowest.to_string()
    } else if digits.len() as u32 == highest - lowest + 1 {
        format!("{lowest} to {highest}")
    } else {
        list_in_words(digits, "or")
    }
}

/// The keys that choose entries at once, in words: "0 to 9 or s"; the digits as a range where
/// they run without a gap.
fn shortcuts_in_words(keys: &[char]) -> String {
    let digits: Vec<u32> = keys.iter().filter_map(|key| key.to_digit(10)).collect();
    let mut parts: Vec<String> = Vec::new();
    if !digits.is_empty() {
        parts.push(digits_in_words(&digits));
    }
    parts.extend(
        keys.iter()
            .filter(|key| !key.is_ascii_digit())
            .map(char::to_string),
    );
    list_in_words(&parts, "or")
}

fn choice_shortcuts<T>(choices: &[Choice<T>]) -> Vec<char> {
    choices
        .iter()
        .enumerate()
        .filter(|(_, choice)| choice.enabled)
        .filter_map(|(place, choice)| choice.shortcut_at(place))
        .collect()
}

fn shortcut_place<T>(choices: &[Choice<T>], key: Key) -> Option<usize> {
    let pressed = match key {
        Key::Digit(digit) => char::from(b'0' + digit),
        Key::Letter(letter) => char::from(letter),
        _ => return None,
    };
    (0..choices.len())
        .find(|&place| choices[place].enabled && choices[place].shortcut_at(place) == Some(pressed))
}

/// Moves to the entry above or below, a greyed one too, so that the arrows always move and its note
/// says why it cannot be chosen; it is never chosen or ticked.
fn next_choice<T>(choices: &[Choice<T>], selected: usize, key: Key) -> usize {
    let count = choices.len().max(1);
    if key == Key::Up {
        (selected + count - 1) % count
    } else {
        (selected + 1) % count
    }
}

fn back_from_list<T>(drawn: &[String], above: usize) -> Chosen<T> {
    redraw_from(rows_of(drawn) + above);
    question_ended();
    Chosen::Back
}

/// Shift+Tab at the first question of a command of the menu: the list is left as cancelled, for
/// the menu's question again.
fn to_menu_question_from_list<T>(drawn: &[String], above: usize) -> Chosen<T> {
    redraw_from(rows_of(drawn) + above);
    question_ended();
    super::go_back_a_step();
    Chosen::Cancelled
}

/// Escape in a task of the menu: the list is left as cancelled, for the main menu.
fn to_menu_from_list<T>(drawn: &[String], above: usize) -> Chosen<T> {
    redraw_from(rows_of(drawn) + above);
    question_ended();
    super::leave_to_menu();
    Chosen::Cancelled
}

fn draw_choices<T>(
    choices: &[Choice<T>],
    selected: usize,
    explanation: &[String],
    hint: &str,
    above: impl FnOnce() -> usize,
) -> Vec<String> {
    let mut lines = explanation.to_vec();
    lines.extend(list_lines(choices, selected));
    lines.push(String::new());
    lines.push(hint.to_owned());
    error_raw(&format!("{}\n", lines.join("\n")));
    reach_answers(above() + rows_of(&lines) + 1);
    lines
}

/// The keys of a list.
fn key_hint<T>(choices: &[Choice<T>], quit: &str) -> String {
    let keys = choice_shortcuts(choices);
    let range = if keys.len() > 1 {
        format!(" · {} at once", shortcuts_in_words(&keys))
    } else {
        String::new()
    };
    if super::steps_back() || super::back_to_menu_question() {
        return format!("↑ ↓ choose · Enter selects{range} · {}", super::STEP_KEYS);
    }
    format!("↑ ↓ choose · Enter selects{range} · Esc {quit}")
}

/// The lines of `explanation`: each indented and wrapped beside its indent, then the links under
/// "More:" and a blank line.
fn explanation_lines(explanation: Option<&Explanation>) -> Vec<String> {
    // A blank line keeps the question apart from its answers, with or without an explanation.
    let Some(explanation) = explanation else {
        return vec![String::new()];
    };
    let mut lines = Vec::new();
    for line in &explanation.lines {
        if line.is_empty() {
            lines.push(String::new());
        } else {
            lines.extend(beside_mark(TEXT_INDENT, TEXT_INDENT.len(), line, &|text| {
                text.to_owned()
            }));
        }
    }
    if !explanation.more.is_empty() {
        lines.push(String::new());
        let grey = |text: &str| paint(Channel::Error, style::MUTED, text);
        lines.push(format!("{TEXT_INDENT}{}", grey("More:")));
        lines.extend(
            explanation
                .more
                .iter()
                .map(|link| format!("{LINK_INDENT}{}", grey(link))),
        );
    }
    lines.push(String::new());
    lines
}

/// The rows of the blank line and `question` that start a question.
fn question_rows(question: &str) -> usize {
    1 + rows_of(&[question.to_owned()])
}

/// The rows that a list asked so takes while it waits, the row of the cursor among them.
pub(crate) fn list_rows<T>(asked: &ListQuestion<'_>, choices: &[Choice<T>]) -> usize {
    let mut lines = vec![String::new(), shown_question(asked.question)];
    lines.extend(explanation_lines(asked.explanation));
    lines.extend(list_lines(choices, 0));
    lines.push(String::new());
    lines.push(key_hint(choices, asked.quit));
    lines.push(String::new());
    rows_of(&lines)
}

/// Moves the cursor up `rows` rows to the start of the line and clears to the end of the screen.
fn redraw_from(rows: usize) {
    if rows > 0 {
        error_raw(&format!("{}\r{ERASE_BELOW}", cursor_up(rows)));
    }
}

/// The line an answered question leaves: its label and the answer in cyan.
fn answer_line(label: &str, answer: &str) -> String {
    let shown = paint(Channel::Error, style::ACCENT, answer);
    fact_line(Channel::Error, label, &shown, ANSWER_LABEL_WIDTH)
}

/// The record of the answers on the screen: the lines written since it started, and how far down
/// it and the questions below it have reached, in rows from its first row to the cursor's. Where
/// that is more than the terminal has, the rows that went over its top edge are out of reach.
struct AnswerRecord {
    lines: Vec<(String, String)>,
    reached: usize,
    /// The menu heading directly above the record; zero after output from a command.
    heading_rows: usize,
    /// A width change makes the old heading's cursor position uncertain.
    heading_columns: usize,
    /// Whether the heading ends with a blank line, which the first question then needs not.
    heading_blank: bool,
}

static RECORD: Mutex<AnswerRecord> = Mutex::new(AnswerRecord {
    lines: Vec::new(),
    reached: 1,
    heading_rows: 0,
    heading_columns: 0,
    heading_blank: false,
});

/// The record; a poisoned lock holds labels and answers, which stay usable.
fn record() -> MutexGuard<'static, AnswerRecord> {
    RECORD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The lines of the record as the screen shows them.
fn shown_answers(lines: &[(String, String)]) -> Vec<String> {
    lines
        .iter()
        .map(|(label, answer)| answer_line(label, answer))
        .collect()
}

/// Starts the record on the row of the cursor, below what the screen shows already.
pub(crate) fn start_answer_record() {
    let mut record = record();
    record.lines.clear();
    record.reached = 1;
    record.heading_rows = 0;
    record.heading_columns = 0;
    record.heading_blank = false;
}

/// Whether a question comes right under a heading that ends with a blank line.
fn right_under_heading() -> bool {
    let record = record();
    record.heading_blank && record.lines.is_empty()
}

/// A place in the record, for [`redraw_answer_record`].
pub(crate) fn answer_mark() -> usize {
    record().lines.len()
}

/// Writes one line of the record: the `label` of a question and the `answer` given.
fn write_answer(label: &str, answer: &str) {
    error_line(&answer_line(label, answer));
    record().lines.push((label.to_owned(), answer.to_owned()));
    reach_answers(1);
}

/// Notes that the screen shows `below` rows under the record, the cursor's included.
fn reach_answers(below: usize) {
    let mut record = record();
    let reached = rows_of(&shown_answers(&record.lines)) + below;
    record.reached = record.reached.max(reached);
}

/// Replaces only the menu heading and keeps the first `keep` non-secret answers. If the old
/// heading has scrolled away or the terminal width changed, appends a new block instead: clearing
/// the whole main screen would erase the completed command's summary above the menu (CORE-39).
pub(crate) fn redraw_answer_record(heading: &[String], keep: usize) {
    let (old_rows, heading_rows, reached, heading_columns, kept) = {
        let mut record = record();
        let old_rows = rows_of(&shown_answers(&record.lines));
        record.lines.truncate(keep);
        (
            old_rows,
            record.heading_rows,
            record.reached,
            record.heading_columns,
            record.lines.clone(),
        )
    };
    if heading_rows > 0 && heading_columns == columns() && heading_rows + reached <= rows() {
        redraw_from(heading_rows + old_rows);
    }
    for line in heading {
        error_line(line);
    }
    for line in shown_answers(&kept) {
        error_line(&line);
    }
    let mut record = record();
    record.reached = rows_of(&shown_answers(&kept)) + 1;
    record.heading_rows = rows_of(heading);
    record.heading_columns = columns();
    record.heading_blank = heading.last().is_some_and(String::is_empty);
}

/// Asks `asked` with `warning` above it, and lets the person choose an entry with the arrow keys
/// and Enter, or at once with its digit. Only keys pressed for it answer it.
pub(crate) fn choose<T: Clone>(
    asked: &ListQuestion<'_>,
    warning: Option<&str>,
    choices: &[Choice<T>],
) -> Result<Chosen<T>, Interrupted> {
    let initial = chosen_before(asked.question).unwrap_or(0);
    choose_from(asked, warning, choices, initial)
}

/// The entries chosen in the menu's questions, by question, while it remembers them.
static CHOSEN: Mutex<Option<Vec<(String, usize)>>> = Mutex::new(None);

/// Starts or ends remembering the entries chosen, which the same question then shows selected:
/// after Shift+Tab, the answer given before is the one marked.
pub(crate) fn remember_choices(on: bool) {
    *CHOSEN.lock().unwrap_or_else(PoisonError::into_inner) = on.then(Vec::new);
}

/// The entry chosen before at `question`, while the choices are remembered.
fn chosen_before(question: &str) -> Option<usize> {
    CHOSEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()?
        .iter()
        .find(|(asked, _)| asked == question)
        .map(|&(_, index)| index)
}

/// Remembers `index` as chosen at `question`, where the choices are remembered.
fn remember_chosen(question: &str, index: usize) {
    if let Some(chosen) = CHOSEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_mut()
    {
        chosen.retain(|(asked, _)| asked != question);
        chosen.push((question.to_owned(), index));
    }
}

/// [`choose`] with the entry at `initial` selected.
pub(crate) fn choose_from<T: Clone>(
    asked: &ListQuestion<'_>,
    warning: Option<&str>,
    choices: &[Choice<T>],
    initial: usize,
) -> Result<Chosen<T>, Interrupted> {
    let warned = warning.map_or_else(Vec::new, |text| notice_lines(text, NoticeKind::Warning));
    let hint = super::key_line(&key_hint(choices, asked.quit));
    let explanation = explanation_lines(asked.explanation);
    let question = shown_question(asked.question);
    let rows = list_rows(asked, choices) + rows_of(&warned);
    if !before_question(rows)? {
        return Ok(Chosen::Cancelled);
    }
    let lead = start_question(&warned);
    let mut keys = Keys::open();
    error_line(&question);
    let Some(mut selected) = choices
        .get(initial)
        .filter(|choice| choice.enabled)
        .map(|_| initial)
        .or_else(|| choices.iter().position(|choice| choice.enabled))
    else {
        return Ok(Chosen::Back);
    };
    // Counted at the width of each drawing: a resize moves the rows.
    let above = || rows_of(&warned) + question_rows(&question) + lead - 1;
    let draw = |selected| draw_choices(choices, selected, &explanation, &hint, above);
    let mut drawn = draw(selected);
    loop {
        // deliberate copy: Enter selects here but confirms a checklist; only the dispatch
        // skeleton remains separate. Key decoding, drawing and leaving behavior are shared.
        let index = match read_key(&mut keys)? {
            Key::Cancel => return Ok(Chosen::Cancelled),
            Key::Back if super::steps_back() || super::back_to_menu_question() => {
                return Ok(to_menu_from_list(&drawn, above()));
            }
            Key::Previous if super::back_to_menu_question() => {
                return Ok(to_menu_question_from_list(&drawn, above()));
            }
            Key::Back => return Ok(back_from_list(&drawn, above())),
            Key::Previous if super::steps_back() => return Ok(back_from_list(&drawn, above())),
            Key::Enter if choices[selected].enabled => selected,
            key @ (Key::Digit(_) | Key::Letter(_)) => {
                let Some(chosen) = shortcut_place(choices, key) else {
                    continue;
                };
                chosen
            }
            key @ (Key::Up | Key::Down) => {
                selected = next_choice(choices, selected, key);
                redraw_from(rows_of(&drawn));
                drawn = draw(selected);
                continue;
            }
            _ => continue,
        };
        redraw_from(rows_of(&drawn) + above());
        write_answer(asked.label, &choices[index].label);
        remember_chosen(asked.question, index);
        // The lines kept for this question go with its answer.
        question_ended();
        return Ok(Chosen::One(choices[index].value.clone()));
    }
}

/// The keys of a checklist.
fn checklist_hint<T>(choices: &[Choice<T>], quit: &str) -> String {
    let keys = choice_shortcuts(choices);
    let tick = if keys.is_empty() {
        String::new()
    } else {
        format!(" or {}", shortcuts_in_words(&keys))
    };
    if super::steps_back() || super::back_to_menu_question() {
        return format!(
            "↑ ↓ choose · Space{tick} ticks · Enter confirms · {}",
            super::STEP_KEYS
        );
    }
    format!("↑ ↓ choose · Space{tick} ticks · Enter confirms · Esc {quit}")
}

/// `choices` as a checklist shows them: "[x]" before each ticked label, "[ ]" before the others.
fn checklist_entries<T: Clone>(choices: &[Choice<T>], ticked: &[bool]) -> Vec<Choice<T>> {
    choices
        .iter()
        .zip(ticked)
        .map(|(choice, &on)| Choice {
            label: format!(
                "{} {}",
                if on && choice.enabled { "[x]" } else { "[ ]" },
                choice.label
            ),
            ..choice.clone()
        })
        .collect()
}

/// Asks `asked` as a checklist: the arrow keys move, Space or an entry's key ticks or clears
/// it, and Enter confirms the ticked entries, none being an answer too. `ticked` holds the
/// entries ticked at first.
pub(crate) fn choose_many<T: Clone>(
    asked: &ListQuestion<'_>,
    choices: &[Choice<T>],
    ticked: &[bool],
) -> Result<Chosen<Vec<T>>, Interrupted> {
    let mut ticked = ticked.to_vec();
    ticked.resize(choices.len(), false);
    let hint = super::key_line(&checklist_hint(choices, asked.quit));
    let explanation = explanation_lines(asked.explanation);
    let question = shown_question(asked.question);
    if !before_question(list_rows(asked, choices))? {
        return Ok(Chosen::Cancelled);
    }
    // A screen drawn anew has a blank line under its heading already.
    let lead = usize::from(!step_begin());
    let mut keys = Keys::open();
    error_raw(&"\n".repeat(lead));
    error_line(&question);
    let above = || question_rows(&question) + lead - 1;
    let draw = |selected, ticked: &[bool]| {
        draw_choices(
            &checklist_entries(choices, ticked),
            selected,
            &explanation,
            &hint,
            above,
        )
    };
    let Some(mut selected) = choices.iter().position(|choice| choice.enabled) else {
        return Ok(Chosen::Back);
    };
    let mut drawn = draw(selected, &ticked);
    loop {
        match read_key(&mut keys)? {
            Key::Cancel => return Ok(Chosen::Cancelled),
            Key::Back if super::steps_back() || super::back_to_menu_question() => {
                return Ok(to_menu_from_list(&drawn, above()));
            }
            Key::Previous if super::back_to_menu_question() => {
                return Ok(to_menu_question_from_list(&drawn, above()));
            }
            Key::Back => return Ok(back_from_list(&drawn, above())),
            Key::Previous if super::steps_back() => return Ok(back_from_list(&drawn, above())),
            Key::Enter => break,
            Key::Space if choices[selected].enabled => ticked[selected] = !ticked[selected],
            key @ (Key::Digit(_) | Key::Letter(_)) => {
                let Some(place) = shortcut_place(choices, key) else {
                    continue;
                };
                selected = place;
                ticked[place] = !ticked[place];
            }
            key @ (Key::Up | Key::Down) => selected = next_choice(choices, selected, key),
            _ => continue,
        }
        redraw_from(rows_of(&drawn));
        drawn = draw(selected, &ticked);
    }
    redraw_from(rows_of(&drawn) + above());
    let chosen: Vec<&Choice<T>> = choices
        .iter()
        .zip(&ticked)
        .filter_map(|(choice, &on)| (on && choice.enabled).then_some(choice))
        .collect();
    let answer = if chosen.is_empty() {
        "none".to_owned()
    } else {
        let labels: Vec<&str> = chosen.iter().map(|choice| choice.label.as_str()).collect();
        list_in_words(&labels, "and")
    };
    write_answer(asked.label, &answer);
    question_ended();
    Ok(Chosen::One(
        chosen
            .into_iter()
            .map(|choice| choice.value.clone())
            .collect(),
    ))
}

/// The line after an empty answer: what to type, and how the question is left instead.
pub(crate) fn type_hint(what: Option<&str>, leave: &str) -> String {
    let what = what.unwrap_or("an answer");
    let how = if leave == "stop" {
        "press Ctrl+C to stop"
    } else {
        "press Esc to go back"
    };
    format!("Type {what}, or {how}.")
}

/// How [`ask_line`] asks.
#[derive(Clone, Copy, Default)]
pub(crate) struct LineQuestion<'a> {
    /// What Enter alone takes, which the prompt names.
    pub(crate) fallback: Option<&'a str>,
    /// What Enter alone leaves out, which the prompt names; the answer is then empty.
    pub(crate) optional: Option<&'a str>,
    /// What to type, for the line after an empty answer.
    pub(crate) what: Option<&'a str>,
    /// What the question is for, above it.
    pub(crate) note: Option<&'a str>,
    /// Why the question is asked, above it, as a warning.
    pub(crate) warning: Option<&'a str>,
    /// The longest answer in bytes.
    pub(crate) limit: usize,
    /// Hints below the words being typed.
    pub(crate) hints: Option<&'a dyn Hints>,
}

/// What one asking of a line question gave.
enum LineStep {
    Answer(String),
    Back,
    Cancelled,
    Refused(String),
}

/// One asking of [`ask_line`]'s question, `shown` as its prompt.
fn ask_line_once<E: Display>(
    shown: &str,
    label: &str,
    how: &LineQuestion<'_>,
    warning: Option<&str>,
    check: &mut impl FnMut(&str) -> Result<String, E>,
) -> Result<LineStep, Interrupted> {
    let prompt_width = shown_width(shown);
    let mut warned = how
        .note
        .map_or_else(Vec::new, |text| notice_lines(text, NoticeKind::Info));
    if let Some(text) = warning {
        // The note and the warning are said apart.
        if !warned.is_empty() {
            warned.push(String::new());
        }
        warned.extend(notice_lines(text, NoticeKind::Warning));
    }
    // A blank line keeps what is said above apart from the line typed into.
    if !warned.is_empty() {
        warned.push(String::new());
    }
    let mut above = vec![String::new()];
    above.extend(warned.iter().cloned());
    above.push(shown.to_owned());
    if !before_question(rows_of(&above))? {
        return Ok(LineStep::Cancelled);
    }
    let lead = start_question(&warned);
    let mut keys = Keys::open();
    write_prompt(shown);
    // The question's own hints, then the keys that leave it, as under every question.
    let keys_hint = super::InputHints::new(how.hints, false);
    let outcome = read_line(
        &mut keys,
        &LineOptions {
            echo: true,
            limit: how.limit,
            escape_goes_back: true,
            previous: super::steps_back(),
            prompt_width,
            pasted_line_break: None,
            hints: Some(&keys_hint),
        },
    )?;
    let end_of = |answer: &str| answer_end_row(prompt_width, answer, columns());
    let erase = |end_row: usize| {
        let rows = lead + rows_of(&warned) + end_row;
        reach_answers(rows + 1);
        redraw_from(rows);
    };
    let text = match outcome {
        LineOutcome::Cancelled => return Ok(LineStep::Cancelled),
        LineOutcome::Back { row } if super::steps_back() => {
            erase(row);
            super::leave_to_menu();
            return Ok(LineStep::Cancelled);
        }
        LineOutcome::Previous { row } | LineOutcome::Back { row } => {
            erase(row);
            return Ok(LineStep::Back);
        }
        LineOutcome::Ended => {
            erase(end_of(""));
            return Ok(LineStep::Back);
        }
        LineOutcome::Refused { reason, row } => {
            erase(row);
            return Ok(LineStep::Refused(reason.message()));
        }
        LineOutcome::Answer(bytes) => {
            let row = end_of(&String::from_utf8_lossy(&bytes));
            match SecretText::from_bytes(bytes) {
                Ok(text) => text,
                Err(_) => {
                    erase(row);
                    return Ok(LineStep::Refused(not_utf8_text("The answer")));
                }
            }
        }
    };
    erase(end_of(&text));
    let typed = trim(&text);
    let entered = if !typed.is_empty() {
        typed
    } else if let Some(left_out) = how.optional {
        write_answer(label, left_out);
        return Ok(LineStep::Answer(String::new()));
    } else if let Some(fallback) = how.fallback {
        fallback
    } else {
        return Ok(LineStep::Refused(type_hint(how.what, "back")));
    };
    Ok(match check(entered) {
        Ok(accepted) => {
            write_answer(label, &accepted);
            LineStep::Answer(accepted)
        }
        Err(reason) => LineStep::Refused(reason.to_string()),
    })
}

/// Asks for a visible answer, such as a file name, until `check` accepts it: Enter alone takes the
/// fallback or leaves out an optional answer, and asks again with a hint where there is neither.
/// The question goes once it is answered or left, and the answer becomes a line of the record of
/// answers under `label`.
pub(crate) fn ask_line<E: Display>(
    question: &str,
    label: &str,
    how: LineQuestion<'_>,
    mut check: impl FnMut(&str) -> Result<String, E>,
) -> Result<Chosen<String>, Interrupted> {
    let shown = match how.fallback.or(how.optional) {
        None => format!("{question}: "),
        Some(enter) => format!("{question} (Enter: {enter}): "),
    };
    let mut warning = how.warning.map(str::to_owned);
    loop {
        match ask_line_once(&shown, label, &how, warning.as_deref(), &mut check)? {
            LineStep::Back => {
                question_ended();
                return Ok(Chosen::Back);
            }
            LineStep::Answer(answer) => {
                question_ended();
                return Ok(Chosen::One(answer));
            }
            LineStep::Cancelled => return Ok(Chosen::Cancelled),
            LineStep::Refused(reason) => warning = Some(reason),
        }
    }
}

/// Writes `text` as a question asks it: strong, what stands in brackets muted.
pub(crate) fn write_prompt(text: &str) {
    let split = [" (", " ["]
        .iter()
        .filter_map(|opening| text.find(opening))
        .min()
        .unwrap_or(text.len());
    let (question, notes) = text.split_at(split);
    error_raw(&format!(
        "{}{}",
        paint(Channel::Error, style::STRONG, question),
        paint(Channel::Error, style::MUTED, notes)
    ));
}

/// Waits for Enter after `message`: `Chosen::One(())`, or `Chosen::Back` for Escape. Only keys
/// pressed after the message shows count: a second Enter, pressed while a result was being worked
/// out, would otherwise clear the screen with the result before it was read.
pub(crate) fn wait_for_enter(message: &str) -> Result<Chosen<()>, Interrupted> {
    wait_after(message, Keys::open())
}

/// [`wait_for_enter`] where only Escape leaves: q or the rest of a paste meant for a command never
/// dismisses its result.
pub(crate) fn wait_for_enter_or_escape(message: &str) -> Result<Chosen<()>, Interrupted> {
    let mut keys = Keys::open();
    keys.only_escape_leaves();
    wait_after(message, keys)
}

/// Waits for Enter with `keys`.
fn wait_after(message: &str, mut keys: Keys) -> Result<Chosen<()>, Interrupted> {
    if !keep_readable(rows_of(&[message.to_owned()]), Some(&mut keys))? {
        return Ok(Chosen::Cancelled);
    }
    // A line that waits for a key looks like the key lines under the questions.
    error_raw(&super::key_line(message));
    loop {
        let key = read_key(&mut keys)?;
        if matches!(key, Key::Enter | Key::Back | Key::Cancel) {
            // The key itself was not shown.
            error_raw("\n");
        }
        match key {
            Key::Enter => return Ok(Chosen::One(())),
            Key::Back => return Ok(Chosen::Back),
            Key::Cancel => return Ok(Chosen::Cancelled),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_checklist_marks_ticked_entries_and_names_its_keys() {
        let choices = [
            Choice::new("A record file", 1),
            Choice::new("A QR code image", 2),
        ];
        let shown = checklist_entries(&choices, &[false, true]);
        assert_eq!(shown[0].label, "[ ] A record file");
        assert_eq!(shown[1].label, "[x] A QR code image");
        assert_eq!(shown[1].value, 2);
        assert_eq!(
            checklist_hint(&choices, "goes back"),
            "↑ ↓ choose · Space or 1 to 2 ticks · Enter confirms · Esc goes back"
        );
    }

    #[test]
    fn disabled_entries_keep_their_numbers_but_cannot_be_chosen() {
        let choices = [
            Choice {
                enabled: false,
                ..Choice::new("minimum", 1)
            },
            Choice::new("low", 2),
            Choice {
                enabled: false,
                ..Choice::new("balanced", 3)
            },
            Choice::new("high", 4),
        ];
        assert_eq!(shortcut_place(&choices, Key::Digit(1)), None);
        assert_eq!(shortcut_place(&choices, Key::Digit(3)), None);
        assert_eq!(shortcut_place(&choices, Key::Digit(4)), Some(3));
        // The arrows move onto a greyed entry too, which only its keys cannot choose.
        assert_eq!(next_choice(&choices, 1, Key::Down), 2);
        assert_eq!(next_choice(&choices, 3, Key::Down), 0);
        assert_eq!(next_choice(&choices, 1, Key::Up), 0);
        assert_eq!(next_choice(&choices, 0, Key::Up), 3);
        // A greyed entry is never shown ticked.
        let shown = checklist_entries(&choices, &[true, true, true, true]);
        assert_eq!(shown[0].label, "[ ] minimum");
        assert_eq!(shown[1].label, "[x] low");
        assert_eq!(choice_shortcuts(&choices), vec!['2', '4']);
        let shown = list_lines(&choices, 1).join("\n");
        assert!(shown.contains("minimum"));
        assert!(shown.contains("balanced"));
    }

    /// Every entry of a list takes the same rows: a long note stays on its row, and where one entry
    /// has an example, the others have an empty row in its place.
    #[test]
    fn every_entry_of_a_list_takes_the_same_rows() {
        let long = "a note far longer than the room that a list leaves beside its labels in a line";
        let choices = [
            Choice::noted("first", long, 1),
            Choice::noted("second", "short", 2),
        ];
        assert_eq!(list_lines(&choices, 0).len(), 2);
        let with_example = [
            Choice::noted("first", "short", 1),
            Choice {
                example: Some("1 2 3".to_owned()),
                ..Choice::noted("second", "short", 2)
            },
        ];
        let rows = list_lines(&with_example, 0);
        assert_eq!(rows.len(), 4);
        assert!(rows[1].is_empty());
    }

    #[test]
    fn shortcut_keys_join_a_digit_range_and_letters_in_words() {
        let menu = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0', 's', 'q'];
        assert_eq!(shortcuts_in_words(&menu), "0 to 9, s or q");
        assert_eq!(shortcuts_in_words(&['1', '2', '3']), "1 to 3");
        assert_eq!(shortcuts_in_words(&['1']), "1");
    }
}
