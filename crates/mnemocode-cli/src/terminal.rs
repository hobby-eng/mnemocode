//! Everything MnemoCode shows on a terminal, in the style of the bip_tools command-line tools: the
//! sixteen standard colours, text wrapped to 78 columns, and no colour off a terminal or with
//! TERM=dumb. Questions, progress and messages go to standard error; results to standard output.

mod answer;
mod choice;
mod hints;
mod keys;
mod line;
mod page;
mod private;
mod progress;
pub(crate) mod result;
mod screen_rows;

use std::path::Path;
use std::sync::OnceLock;

use mnemocode::text::widths::text_width;
use secret_protection_core::{displayable, displayable_os};

use crate::os::{self, Environment, Stream};

pub(crate) use answer::Hints;
pub(crate) use choice::{
    Choice, Chosen, Explanation, LineQuestion, ListQuestion, Shortcut, answer_mark, ask_line,
    choose, choose_from, choose_many, list_rows, notes_room, redraw_answer_record,
    remember_choices, rows_of, start_answer_record, type_hint, wait_for_enter,
    wait_for_enter_or_escape, write_prompt,
};
pub(crate) use hints::InputHints;
pub(crate) use keys::{Interrupted, Keys};
pub(crate) use line::{LineOptions, LineOutcome, read_line};
pub(crate) use private::{
    ANSWER_LABEL_WIDTH, CLOSING_ROWS, Lifetime, PrivateScreen, answer_accepted,
    clear_private_screen, end_warnings, keep_context, keep_result_from_start, leave_result,
    on_private_screen, question_ended, remember_warning, screen_title, set_progress,
    set_screen_title, show_result, showing_result, step_begin,
};
pub(crate) use progress::{ProgressLine, SEARCH_PROGRESS_SECONDS, seconds_of};

/// SGR codes of the shared palette. Bright black is the grey of most schemes; "dim" is too faint
/// in some.
pub(crate) mod style {
    /// Headings.
    pub(crate) const HEADING: &str = "1;36";
    /// Options and names to type.
    pub(crate) const ACCENT: &str = "36";
    /// What matters most.
    pub(crate) const STRONG: &str = "1";
    /// Labels and secondary text.
    pub(crate) const MUTED: &str = "90";
    /// A success's mark.
    pub(crate) const GOOD: &str = "1;32";
    /// A warning.
    pub(crate) const WARNING: &str = "1;33";
    /// An error's mark.
    pub(crate) const BAD: &str = "1;31";
}

/// The SGR sequence that ends a painted run.
const SGR_RESET: &str = "\x1b[0m";
/// Longest line of running text, so that messages read well in an 80-column terminal.
pub(crate) const TEXT_WIDTH: usize = 78;
/// The columns a tab moves on to the multiples of.
const TAB_STOP: usize = 8;
/// A notice's mark ("✓" or "!") and the space after it, before each of its lines.
const NOTICE_MARK_WIDTH: usize = 2;
/// The mark of an error on a terminal, as in `mhfe`.
const ERROR_MARK: &str = "✗ Error:";
/// The indent of a fact's label.
const FACT_INDENT: usize = 2;
/// The space between the column of a fact's label and its value.
const FACT_GAP: usize = 1;
/// The narrowest label column of a result, so that short labels line up as in `mhfe`.
const MIN_LABEL_WIDTH: usize = 10;

/// Clears the screen and moves to its top left (VT100). Written raw: NO_COLOR removes colours,
/// not these.
pub(crate) const CLEAR_SCREEN: &str = "\x1b[2J\x1b[H";
/// Clears from the cursor to the end of the screen.
pub(crate) const ERASE_BELOW: &str = "\x1b[J";
/// Switches to the alternate screen, clears it and moves to its top left.
pub(crate) const ENTER_ALTERNATE_SCREEN: &str = "\x1b[?1049h\x1b[2J\x1b[H";
/// Clears the alternate screen, then returns to the main screen; the clear comes first, so that
/// the words also vanish where there is no alternate screen.
pub(crate) const LEAVE_ALTERNATE_SCREEN: &str = "\x1b[2J\x1b[H\x1b[?1049l";
/// What a parent writes after a command that a signal ended: it enters the alternate screen first,
/// so that the clear lands there whether or not the command left it, and the main screen keeps the
/// command's last message.
pub(crate) const LEAVE_COMMAND_SCREEN: &str = "\x1b[?1049h\x1b[2J\x1b[H\x1b[?1049l";
/// Decodes `data` as key sequences, edits an answer with it and reads it as keys a terminal sends,
/// for the fuzz target `keys`.
#[cfg(fuzzing)]
pub(crate) fn read_any_keys(data: &[u8]) {
    keys::decode_any(data);
    answer::edit_any(data);
    line::read_any(data);
}

/// The README on GitHub, which a message at run time links to instead of explaining.
pub(crate) const README_URL: &str = "https://github.com/hobby-eng/mnemocode";

/// Moves the cursor up `lines` lines; nothing for none.
pub(crate) fn cursor_up(lines: usize) -> String {
    if lines > 0 {
        format!("\x1b[{lines}A")
    } else {
        String::new()
    }
}

/// Moves the cursor down `lines` lines; nothing for none.
pub(crate) fn cursor_down(lines: usize) -> String {
    if lines > 0 {
        format!("\x1b[{lines}B")
    } else {
        String::new()
    }
}

/// Moves the cursor right `columns` columns; nothing for none.
pub(crate) fn cursor_right(columns: usize) -> String {
    if columns > 0 {
        format!("\x1b[{columns}C")
    } else {
        String::new()
    }
}

/// What the terminal is, read once at start: the environment's colour rule and which streams are
/// terminals.
#[derive(Debug)]
struct Context {
    environment: Environment,
    input: bool,
    output: bool,
    error: bool,
    /// Whether standard output is the terminal of standard error, where the private screen is.
    output_private: bool,
    /// Whether standard error's console shows escape sequences, as it read back on Windows: the
    /// private screen and the questions need them.
    sequences: bool,
}

static CONTEXT: OnceLock<Context> = OnceLock::new();

/// Reads the environment and the streams once; `main` calls it at start.
pub(crate) fn init(environment: Environment) {
    let sequences = os::prepare();
    let _first = CONTEXT.set(Context {
        environment,
        input: os::is_terminal(Stream::Input),
        output: os::is_terminal(Stream::Output),
        error: os::is_terminal(Stream::Error),
        output_private: os::same_terminal(Stream::Output, Stream::Error),
        sequences,
    });
}

fn context() -> &'static Context {
    CONTEXT.get_or_init(|| Context {
        environment: Environment::default(),
        input: false,
        output: false,
        error: false,
        output_private: false,
        sequences: false,
    })
}

/// The environment read at start.
pub(crate) fn environment() -> &'static Environment {
    &context().environment
}

/// The folder MnemoCode started in, the answer Enter gives to a question of a folder; "." where it
/// is not known.
pub(crate) fn started_folder() -> String {
    environment().current.as_ref().map_or_else(
        || ".".to_owned(),
        |path| path.to_string_lossy().into_owned(),
    )
}

/// A stream that a result or a message is written to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Channel {
    /// Standard output.
    Output,
    /// Standard error.
    Error,
}

/// The stream that a result for the screen goes to: standard output, unless it is a terminal other
/// than the private screen's (AUD-007-SEC002), whose lines the screen could not clear; then the
/// private screen itself. A file or a pipe on standard output keeps its plain lines.
pub(crate) fn screen_channel(channel: Channel) -> Channel {
    let context = context();
    if channel == Channel::Output && context.output && context.error && !context.output_private {
        Channel::Error
    } else {
        channel
    }
}

/// Whether `channel` is a terminal that can move its cursor and rewrite a line: a terminal that is
/// not "dumb". Colour and a progress line that rewrites itself both ask it.
pub(crate) fn can_redraw(channel: Channel) -> bool {
    let context = context();
    let tty = match channel {
        Channel::Output => context.output,
        Channel::Error => context.error,
    };
    tty && !context.environment.dumb_terminal
}

/// Whether `channel` gets colour, as the Rust tools decide it: NO_COLOR turns it off,
/// CLICOLOR_FORCE turns it on, and otherwise only a terminal that is not "dumb" and has not set
/// CLICOLOR=0 gets it.
pub(crate) fn gets_color(channel: Channel) -> bool {
    let environment = &context().environment;
    if environment.no_color {
        return false;
    }
    if environment.force_color {
        return true;
    }
    can_redraw(channel) && !environment.clicolor_off
}

/// Whether questions can be asked: keys are read from a terminal on standard input and drawn on one
/// on standard error, which is not TERM=dumb and shows escape sequences. A console that did not
/// read back as showing them never gets the private screen, so a secret result is refused there.
pub(crate) fn terminal_available() -> bool {
    terminals_attached() && !context().environment.dumb_terminal && context().sequences
}

/// Whether standard input and standard error are terminals, whatever their type.
pub(crate) fn terminals_attached() -> bool {
    let context = context();
    context.input && context.error
}

/// Whether standard output is a terminal, whatever its type.
pub(crate) fn output_is_terminal() -> bool {
    context().output
}

/// Where a line of a secret result that goes to standard error is written: there, unless that is a
/// terminal with no private screen open, where the line would stay in the scrollback; then with the
/// rest of the result on standard output, which the gate has seen is no terminal.
pub(crate) fn secret_channel() -> Channel {
    if context().error && !private::on_private_screen() {
        Channel::Output
    } else {
        Channel::Error
    }
}

/// `text` in the style `code` when `channel` gets colour, otherwise unchanged.
pub(crate) fn paint(channel: Channel, code: &str, text: &str) -> String {
    if gets_color(channel) {
        format!("\x1b[{code}m{text}{SGR_RESET}")
    } else {
        text.to_owned()
    }
}

/// Outside text for display only: each control, separator and direction mark becomes U+FFFD.
pub(crate) fn printable(text: &str) -> String {
    displayable(text).into_owned()
}

/// A path for display only, as [`printable`]; each byte of it that is no UTF-8 is shown as its
/// number, so that two such names stay apart.
pub(crate) fn printable_path(path: &Path) -> String {
    displayable_os(path.as_os_str()).into_owned()
}

/// `text` without its colour codes.
pub(crate) fn without_style(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("\x1b[") {
        shown.push_str(rest.get(..at).unwrap_or_default());
        let after = rest.get(at + 2..).unwrap_or_default();
        let end = after.find('m').map_or(after.len(), |end| end + 1);
        rest = after.get(end..).unwrap_or_default();
    }
    shown.push_str(rest);
    shown
}

/// The cells that `text` shows on a terminal: its colour codes take none.
pub(crate) fn shown_width(text: &str) -> usize {
    text_width(&without_style(text))
}

/// Breaks `text` into lines of at most `width` cells at spaces; colour codes take no room, and a
/// word longer than `width` keeps a line of its own.
pub(crate) fn wrap_text(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut length = 0;
    for word in text.split(' ').filter(|word| !word.is_empty()) {
        let size = shown_width(word);
        if !line.is_empty() && length + 1 + size > width {
            lines.push(std::mem::take(&mut line));
        }
        if line.is_empty() {
            length = size;
        } else {
            length += 1 + size;
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// `text` wrapped to TEXT_WIDTH beside `mark`, which is `indent` cells wide with its space: the
/// mark before the first line, as many spaces before the others, each line in `style`. A text that
/// fits stays as it is, its spaces included, and a text without words still gets its mark.
pub(crate) fn beside_mark(
    mark: &str,
    indent: usize,
    text: &str,
    style: &dyn Fn(&str) -> String,
) -> Vec<String> {
    let width = TEXT_WIDTH.saturating_sub(indent);
    let mut lines = if shown_width(text) <= width {
        vec![text.to_owned()]
    } else {
        wrap_text(text, width)
    };
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let lead = if index == 0 {
                mark.to_owned()
            } else {
                " ".repeat(indent)
            };
            format!("{lead}{}", style(line))
        })
        .collect()
}

/// "MnemoCode · <title>": the heading of a result, a self-test or the menu.
pub(crate) fn heading_line(channel: Channel, title: &str) -> String {
    format!(
        "{} {} {}",
        paint(channel, style::HEADING, "MnemoCode"),
        paint(channel, style::MUTED, "·"),
        paint(channel, style::STRONG, title)
    )
}

/// A fact under a heading: its grey label in a column `width` wide, then its value, wrapped to
/// TEXT_WIDTH under its own column; several lines joined by line breaks.
pub(crate) fn fact_line(channel: Channel, label: &str, value: &str, width: usize) -> String {
    let label_width = text_width(label);
    let padded = format!("{label}{}", " ".repeat(width.saturating_sub(label_width)));
    let mark = format!(
        "{}{}{}",
        " ".repeat(FACT_INDENT),
        paint(channel, style::MUTED, &padded),
        " ".repeat(FACT_GAP)
    );
    // A label longer than its column pushes the value on.
    let indent = FACT_INDENT + width.max(label_width) + FACT_GAP;
    beside_mark(&mark, indent, value, &|line| line.to_owned()).join("\n")
}

/// `rows` as facts, each a grey label and its value, the labels in one column.
fn fact_lines<'a>(
    channel: Channel,
    rows: &'a [(&str, String)],
) -> impl Iterator<Item = String> + 'a {
    let width = rows
        .iter()
        .map(|(label, _)| text_width(label))
        .fold(MIN_LABEL_WIDTH, usize::max);
    rows.iter()
        .map(move |(label, value)| fact_line(channel, label, value, width))
}

/// A part of a result under its heading: the heading in the colour of headings after a blank line,
/// then `rows`, each a grey label and its value.
pub(crate) fn part_lines(channel: Channel, title: &str, rows: &[(&str, String)]) -> Vec<String> {
    let mut lines = vec![String::new(), paint(channel, style::HEADING, title)];
    lines.extend(fact_lines(channel, rows));
    lines
}

/// The lines of a result: its heading after a blank line, then its facts as grey labels with their
/// values, like the summary of `mhfe`.
pub(crate) fn result_lines(channel: Channel, title: &str, rows: &[(&str, String)]) -> Vec<String> {
    let mut lines = vec![format!("\n{}", heading_line(channel, title))];
    lines.extend(fact_lines(channel, rows));
    lines
}

/// What a notice says: news, a success after a green ✓, or a warning after a yellow !.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoticeKind {
    /// News, grey.
    Info,
    /// A success after a green ✓.
    Success,
    /// A warning after a yellow !.
    Warning,
}

/// Running text as `channel` shows it: on a terminal wrapped to TEXT_WIDTH; for a file, a pipe or
/// TERM=dumb as it is, on one line.
pub(crate) fn running_lines(channel: Channel, text: &str) -> Vec<String> {
    if can_redraw(channel) {
        wrap_text(text, TEXT_WIDTH)
    } else {
        vec![text.to_owned()]
    }
}

/// Advice that can be read and passed over: wrapped on a terminal, grey wherever the stream gets
/// colour.
pub(crate) fn hint_lines(channel: Channel, message: &str) -> Vec<String> {
    running_lines(channel, message)
        .iter()
        .map(|line| paint(channel, style::MUTED, line))
        .collect()
}

/// A success or a warning after its mark, a warning in yellow, wrapped beside the mark.
pub(crate) fn marked_lines(channel: Channel, message: &str, warning: bool) -> Vec<String> {
    let (mark, code) = if warning {
        ("!", style::WARNING)
    } else {
        ("✓", style::GOOD)
    };
    let painted = move |line: &str| {
        if warning {
            paint(channel, code, line)
        } else {
            line.to_owned()
        }
    };
    beside_mark(
        &format!("{} ", paint(channel, code, mark)),
        NOTICE_MARK_WIDTH,
        message,
        &painted,
    )
}

/// The lines of a notice: for a file, a pipe or TERM=dumb the message as it is, news grey and a
/// warning yellow where CLICOLOR_FORCE gives colour; on a terminal news as a hint, a success or a
/// warning after its mark.
pub(crate) fn notice_lines(message: &str, kind: NoticeKind) -> Vec<String> {
    let channel = Channel::Error;
    match kind {
        NoticeKind::Info => hint_lines(channel, message),
        _ if can_redraw(channel) => marked_lines(channel, message, kind == NoticeKind::Warning),
        NoticeKind::Warning => vec![paint(channel, style::WARNING, message)],
        NoticeKind::Success => vec![message.to_owned()],
    }
}

/// A checked fact after a green ✓ (a yellow ! when not `good`), its value in bold.
pub(crate) fn status_line(label: &str, value: &str, good: bool) -> String {
    let channel = Channel::Error;
    let (mark, code) = if good {
        ("✓", style::GOOD)
    } else {
        ("!", style::WARNING)
    };
    // Each word of the value in bold, so that no line carries the bold over to the next.
    let bold: Vec<String> = value
        .split(' ')
        .map(|word| {
            if word.is_empty() {
                String::new()
            } else {
                paint(channel, style::STRONG, word)
            }
        })
        .collect();
    let text = format!("{label} {}", bold.join(" "));
    beside_mark(
        &format!("{} ", paint(channel, code, mark)),
        NOTICE_MARK_WIDTH,
        &text,
        &|line| line.to_owned(),
    )
    .join("\n")
}

/// An error after "✗ Error:" on a terminal, wrapped beside the mark; or after "mnemocode:" on one
/// line for a file, a pipe or TERM=dumb. The mark is red wherever the stream gets colour.
pub(crate) fn failure_line(message: &str) -> String {
    let channel = Channel::Error;
    let text = printable(message);
    if !can_redraw(channel) {
        return format!("{} {text}", paint(channel, style::BAD, "mnemocode:"));
    }
    beside_mark(
        &format!("{} ", paint(channel, style::BAD, ERROR_MARK)),
        ERROR_MARK.chars().count() + 1,
        &text,
        &|line| line.to_owned(),
    )
    .join("\n")
}

/// Writes `text` and a line break to standard error; a failure to write there has nowhere to go.
pub(crate) fn error_line(text: &str) {
    let mut bytes = String::with_capacity(text.len() + 1);
    bytes.push_str(text);
    bytes.push('\n');
    error_raw(&bytes);
}

/// Writes `text` to standard error as it is.
pub(crate) fn error_raw(text: &str) {
    let _ignored = error_raw_checked(text);
}

/// [`error_raw`], its failure given back: for the switches of the private screen, which must not
/// be taken for done when the terminal refused them.
pub(crate) fn error_raw_checked(text: &str) -> std::io::Result<()> {
    page::record_written(text);
    os::write_error(text.as_bytes())
}

/// Writes `text` to standard error, outside the page of the private screen.
fn error_raw_unrecorded(text: &str) {
    let _ignored = os::write_error(text.as_bytes());
}

/// The first failure to write standard output. The command ends with it (`output_failure`), so that
/// a result that a full disk did not take is never taken for written (CORE-22; TS 0.1.0 dropped it).
static OUTPUT_FAILURE: OnceLock<std::io::Error> = OnceLock::new();

/// Writes `text` and a line break to standard output: a line of a result, which a script reads.
pub(crate) fn result_line(text: &str) {
    let mut bytes = String::with_capacity(text.len() + 1);
    bytes.push_str(text);
    bytes.push('\n');
    if context().output {
        page::record_written(&bytes);
    }
    result_raw(&bytes);
}

/// Writes `text` to standard output as it is, keeping the first failure.
pub(crate) fn result_raw(text: &str) {
    if let Err(error) = os::write_output(text.as_bytes()) {
        let _first = OUTPUT_FAILURE.set(error);
    }
}

/// The first failure to write standard output, if one happened.
pub(crate) fn output_failure() -> Option<&'static std::io::Error> {
    OUTPUT_FAILURE.get()
}

/// Advice that can be read and passed over: grey, wrapped.
pub(crate) fn hint(message: &str) {
    for line in hint_lines(Channel::Error, message) {
        error_line(&line);
    }
}

/// A grey note about a result's data, a blank line apart from the data above it on a terminal.
pub(crate) fn result_hint(message: &str) {
    if can_redraw(Channel::Error) {
        error_line("");
    }
    hint(message);
}

/// A notice on standard error; a warning is remembered for the step screens.
pub(crate) fn notice(message: &str, kind: NoticeKind) {
    if kind == NoticeKind::Warning {
        remember_warning(message);
    }
    for line in notice_lines(message, kind) {
        error_line(&line);
    }
}

/// A result saved, after a green ✓; after a private screen it stays in the summary.
pub(crate) fn saved(message: &str) {
    private::add_summary(NoticeKind::Success, message, None);
    // Each file saved after the first stands apart on a terminal, its path easy to read.
    if can_redraw(Channel::Error) && SAVED_LAST.swap(true, std::sync::atomic::Ordering::Relaxed) {
        error_line("");
    }
    notice(message, NoticeKind::Success);
}

/// Whether a file saved was named since the last heading of a result.
static SAVED_LAST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A heading of a result was written: the next file saved is the first under it.
pub(crate) fn heading_written() {
    SAVED_LAST.store(false, std::sync::atomic::Ordering::Relaxed);
}

/// A warning that still holds once the command has ended; after a private screen it stays in the
/// summary, so it never holds a secret.
pub(crate) fn lasting_warning(message: &str) {
    private::add_summary(NoticeKind::Warning, message, None);
    notice(message, NoticeKind::Warning);
}

/// A checked fact after its mark (status_line), on standard error.
pub(crate) fn status(label: &str, value: &str, good: bool) {
    error_line(&status_line(label, value, good));
}

/// The address of a README section, by its heading's anchor.
pub(crate) fn readme_link(anchor: &str) -> String {
    format!("{README_URL}#{anchor}")
}

/// The grey "More:" line that points to the README section explaining the message above it; not
/// wrapped, so that a link stays whole.
pub(crate) fn more_line(anchor: &str) -> String {
    paint(
        Channel::Error,
        style::MUTED,
        &format!("More: {}", readme_link(anchor)),
    )
}

/// A warning and the README section that explains it, kept on every later step screen of the
/// command and in the summary, so it is given only about what holds for the rest of the command.
pub(crate) fn warning_with_more(message: &str, anchor: &str) {
    private::add_summary(NoticeKind::Warning, message, Some(anchor));
    let mut lines = notice_lines(message, NoticeKind::Warning);
    lines.push(more_line(anchor));
    keep_context(lines, private::Lifetime::Command);
}

/// An error after a red "✗ Error:", as `mhfe` writes it.
pub(crate) fn failure(message: &str) {
    error_line(&failure_line(message));
}

/// What a stopped command says, and its exit status: "Cancelled.", 130.
pub(crate) const CANCELLED_MESSAGE: &str = "Cancelled.";

/// Shows a slow step on the private screen; scripts keep their output.
pub(crate) fn work(message: &str) {
    if on_private_screen() {
        step_begin();
        hint(message);
    }
}

/// A separate keyboard hint; only the key is highlighted.
pub(crate) fn escape_hint(action: &str) -> String {
    format!(
        "{}{}{}",
        paint(Channel::Error, style::MUTED, "Press "),
        paint(Channel::Error, style::WARNING, "Esc"),
        paint(Channel::Error, style::MUTED, &format!(" to {action}"))
    )
}

/// Whether the menu's task is asking: Escape leaves it for the main menu, and Shift+Tab goes back
/// to its step before.
static STEPS_BACK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Whether Escape left a task for the main menu, rather than Ctrl+C ending the program.
static TO_MENU: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Starts or ends a task of the menu, whose questions Shift+Tab steps back through.
pub(crate) fn set_steps_back(on: bool) {
    STEPS_BACK.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the questions asked now belong to a task of the menu.
pub(crate) fn steps_back() -> bool {
    STEPS_BACK.load(std::sync::atomic::Ordering::Relaxed)
}

/// Notes that Escape leaves the task for the main menu; the question then ends as cancelled.
pub(crate) fn leave_to_menu() {
    TO_MENU.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the task ended for the main menu, the note forgotten.
pub(crate) fn take_to_menu() -> bool {
    TO_MENU.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// Whether Shift+Tab at the seed phrase went back to the questions before it.
static STEP_BACK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Notes that the seed phrase went back a step; its question then ends as cancelled.
pub(crate) fn go_back_a_step() {
    STEP_BACK.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the seed phrase went back a step, the note forgotten.
pub(crate) fn take_step_back() -> bool {
    STEP_BACK.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// Whether this process has shown its result; until then, a command of the menu goes back to the
/// menu's question with Shift+Tab.
static RESULT_SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Notes that this process has shown its result.
pub(crate) fn note_result_shown() {
    RESULT_SHOWN.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Whether Shift+Tab here goes back to the question the menu asked before this command: at any of
/// its questions before its result, outside the steps of a task. What was typed in the command is
/// wiped as it ends.
pub(crate) fn back_to_menu_question() -> bool {
    for_menu() && !steps_back() && !RESULT_SHOWN.load(std::sync::atomic::Ordering::Relaxed)
}

/// The exit status of a command of the menu left with Shift+Tab, for the menu's question again.
pub(crate) const BACK_STATUS: u8 = 3;

/// The keys of a task of the menu, under its questions.
pub(crate) const STEP_KEYS: &str = "Shift+Tab back · Esc menu";
/// The key under a secret that a command of the menu asks with no question before it to go back to.
pub(crate) const MENU_KEY: &str = "Esc menu";

/// `text` in grey with the names of the keys in it in yellow, so that they stand out under a
/// question and under the pages of a result.
pub(crate) fn key_line(text: &str) -> String {
    let mut line = String::new();
    let mut rest = text;
    while let Some((at, key)) = [
        "Shift+Tab",
        "Esc",
        "Enter",
        "↑ ↓",
        "↑/PgUp",
        "↓/PgDn",
        "Home/End",
        "Ctrl+C",
    ]
    .iter()
    .filter_map(|key| rest.find(key).map(|at| (at, *key)))
    .min_by_key(|&(at, _)| at)
    {
        if at > 0 {
            line.push_str(&paint(Channel::Error, style::MUTED, &rest[..at]));
        }
        line.push_str(&paint(Channel::Error, style::WARNING, key));
        rest = &rest[at + key.len()..];
    }
    if !rest.is_empty() {
        line.push_str(&paint(Channel::Error, style::MUTED, rest));
    }
    line
}

/// Whether the menu started this command, which Escape returns to.
pub(crate) fn for_menu() -> bool {
    environment().for_menu
}

/// Says that the command was cancelled.
pub(crate) fn cancelled() {
    hint(CANCELLED_MESSAGE);
}

/// The terminal's width for wrapping a visible answer: 80 when it does not say.
pub(crate) fn columns() -> usize {
    os::terminal_size().map_or(80, |(columns, _)| usize::from(columns))
}

/// The terminal's height: a VT100's 24 rows when it does not say.
pub(crate) fn rows() -> usize {
    os::terminal_size().map_or(24, |(_, rows)| usize::from(rows))
}

/// The brightness above which a colour takes black text.
const LIGHT_LUMA: u32 = 150;

/// `colors`, written #rrggbb, each in true colour where `channel` shows colours: the colour itself
/// is the content here, so it is not the palette's.
pub(crate) fn color_cards(colors: &[String], channel: Channel) -> String {
    if !gets_color(channel) {
        return colors.join(" ");
    }
    let cards: Vec<String> = colors
        .iter()
        .map(|color| {
            let byte = |at: usize| {
                color
                    .get(at..at + 2)
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok())
                    .unwrap_or(0)
            };
            let (red, green, blue) = (byte(1), byte(3), byte(5));
            // BT.601 in thousandths, compared without rounding.
            let luma = 299 * u32::from(red) + 587 * u32::from(green) + 114 * u32::from(blue);
            let ink = if luma > LIGHT_LUMA * 1000 { "30" } else { "97" };
            format!("\x1b[48;2;{red};{green};{blue}m\x1b[{ink}m {color} \x1b[0m")
        })
        .collect();
    cards.join(" ")
}

/// The rows a line of standard output takes: each tab moves on to the next tab stop, then it wraps,
/// a wide character that does not fit at the end of a row going whole to the next.
pub(crate) fn output_rows(line: &str) -> usize {
    let columns = columns().max(1);
    let width = line
        .split('\t')
        .enumerate()
        .fold(0, |width, (place, part)| {
            let stop = if place == 0 {
                0
            } else {
                TAB_STOP - width % TAB_STOP
            };
            let plain = without_style(part);
            answer::placed_after(plain.as_bytes(), 0, plain.len(), width + stop, columns)
        });
    width.max(1).div_ceil(columns)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_wraps_at_spaces_and_a_long_word_keeps_its_line() {
        assert_eq!(wrap_text("one two three", 7), vec!["one two", "three"]);
        assert_eq!(wrap_text("abcdefghij x", 4), vec!["abcdefghij", "x"]);
        assert_eq!(wrap_text("  ", 4), Vec::<String>::new());
    }

    #[test]
    fn colour_codes_take_no_room() {
        assert_eq!(shown_width("\x1b[1;36mMnemoCode\x1b[0m"), 9);
        assert_eq!(shown_width("的在"), 4);
    }

    #[test]
    fn a_mark_leads_the_first_line_and_spaces_the_others() {
        let text = "word ".repeat(30);
        let lines = beside_mark("! ", 2, text.trim_end(), &|line| line.to_owned());
        assert!(lines.first().is_some_and(|line| line.starts_with("! word")));
        assert!(lines.get(1).is_some_and(|line| line.starts_with("  word")));
        assert!(lines.iter().all(|line| shown_width(line) <= TEXT_WIDTH));
        assert_eq!(
            beside_mark("! ", 2, "", &|line| line.to_owned()),
            vec!["! "]
        );
    }
}
