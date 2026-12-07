//! The private screen: a command that handles a secret runs on the alternate screen, each step
//! under its title with the warnings that still hold (CORE-39), and leaves only a summary behind.
//! Ctrl+C and signals leave it first, so that errors show on the main screen; an abort leaves it from
//! its mark (os::signals).

use std::sync::Mutex;

use crate::os;

use super::choice::wait_for_enter;
use super::keys::Interrupted;
use super::page::{close_page, open_page};
use super::{
    CLEAR_SCREEN, Channel, Chosen, ENTER_ALTERNATE_SCREEN, LEAVE_ALTERNATE_SCREEN, NoticeKind,
    error_line, error_raw, error_raw_checked, fact_line, heading_line, hint, more_line,
    notice_lines, terminal_available,
};

/// How long a step's context stays: until the next question ends, until the page ends (a result
/// clears the screen), or until the command ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lifetime {
    Question,
    Page,
    Command,
}

/// One line of the summary left on the main screen.
#[derive(Clone, Debug)]
struct SummaryLine {
    kind: NoticeKind,
    text: String,
    more: Option<String>,
}

/// The step screens of the one command on the private screen.
#[derive(Debug, Default)]
struct Steps {
    title: String,
    /// The steps of the task under the title, where it has them: those passed, the one asked and
    /// those to come.
    progress: Option<String>,
    startup_warnings: Vec<String>,
    context: Vec<(Vec<String>, Lifetime)>,
    begun: bool,
    warnings: Vec<String>,
    warnings_drawn: bool,
    showing_result: bool,
    /// Whether the questions under the result keep its first rows above them, not its last.
    from_start: bool,
    drawing_context: bool,
    summary: Vec<SummaryLine>,
}

static STEPS: Mutex<Option<Steps>> = Mutex::new(None);

fn with_steps<T>(work: impl FnOnce(&mut Option<Steps>) -> T) -> T {
    let mut guard = STEPS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    work(&mut guard)
}

/// Whether the private screen is shown now, so that a secret typed there may be shown too.
pub(crate) fn on_private_screen() -> bool {
    with_steps(|steps| steps.is_some())
}

/// Adds a line to the summary of the private screen, once; nothing without one.
pub(super) fn add_summary(kind: NoticeKind, text: &str, more: Option<&str>) {
    with_steps(|steps| {
        if let Some(steps) = steps
            && !steps.summary.iter().any(|line| line.text == text)
        {
            steps.summary.push(SummaryLine {
                kind,
                text: text.to_owned(),
                more: more.map(str::to_owned),
            });
        }
    });
}

/// Draws `lines` that the coming steps need beside them; on the private screen they are drawn
/// again on every step screen until `lifetime` ends, elsewhere once.
pub(crate) fn keep_context(lines: Vec<String>, lifetime: Lifetime) {
    for line in &lines {
        error_line(line);
    }
    with_steps(|steps| {
        if let Some(steps) = steps {
            steps.context.push((lines, lifetime));
        }
    });
}

/// Retains a warning for the step screens: one given before the first step is drawn on every
/// step; a later one with the others of its step on the next step screen.
pub(crate) fn remember_warning(warning: &str) {
    with_steps(|steps| {
        let Some(steps) = steps else {
            return;
        };
        if steps.drawing_context {
            return;
        }
        if !steps.begun {
            if !steps.startup_warnings.iter().any(|kept| kept == warning) {
                steps.startup_warnings.push(warning.to_owned());
            }
            return;
        }
        if steps.warnings_drawn {
            steps.warnings.clear();
            steps.warnings_drawn = false;
        }
        if !steps.warnings.iter().any(|kept| kept == warning) {
            steps.warnings.push(warning.to_owned());
        }
    });
}

/// Draws a new step screen on the private screen: the title, the kept context, then the retained
/// warnings. Whether one was drawn: nothing elsewhere or under a shown result.
pub(crate) fn step_begin() -> bool {
    let drawing = with_steps(|steps| {
        let steps = steps.as_mut()?;
        if steps.showing_result {
            return None;
        }
        steps.begun = true;
        let mut lines = vec![
            CLEAR_SCREEN.to_owned(),
            heading_line(Channel::Error, &steps.title),
        ];
        lines.extend(steps.progress.iter().cloned());
        lines.push(String::new());
        let heading_rows = lines.len();
        for (context, _) in &steps.context {
            lines.extend(context.iter().cloned());
        }
        let mut shown: Vec<&String> = Vec::new();
        for warning in steps.startup_warnings.iter().chain(&steps.warnings) {
            if !shown.contains(&warning) {
                shown.push(warning);
            }
        }
        for warning in shown {
            lines.extend(notice_lines(warning, NoticeKind::Warning));
        }
        steps.warnings_drawn = !steps.warnings.is_empty();
        // What is said under the heading stands apart from the question after it, by one blank
        // line, also where the context brings its own.
        if lines.len() > heading_rows {
            if let Some(last) = lines.last_mut() {
                last.truncate(last.trim_end_matches('\n').len());
            }
            lines.push(String::new());
        }
        Some(lines)
    });
    let Some(lines) = drawing else {
        return false;
    };
    let mut lines = lines.into_iter();
    if let Some(clear) = lines.next() {
        error_raw(&clear);
    }
    for line in lines {
        error_line(&line);
    }
    true
}

/// The private screen's title, where it is shown.
pub(crate) fn screen_title() -> Option<String> {
    with_steps(|steps| steps.as_ref().map(|steps| steps.title.clone()))
}

/// Titles the private screen `title`: the task and the way it goes, such as "Encode · Embroidery".
pub(crate) fn set_screen_title(title: &str) {
    with_steps(|steps| {
        if let Some(steps) = steps {
            title.clone_into(&mut steps.title);
        }
    });
}

/// Shows `progress`, the steps of the task, under the title of each step's screen; none removes it.
pub(crate) fn set_progress(progress: Option<String>) {
    with_steps(|steps| {
        if let Some(steps) = steps {
            steps.progress = progress;
        }
    });
}

/// A typed answer was accepted: the warnings of its step and the context kept for its question
/// end; the startup warnings remain.
pub(crate) fn answer_accepted() {
    with_steps(|steps| {
        if let Some(steps) = steps {
            steps.warnings.clear();
            steps.warnings_drawn = false;
            steps
                .context
                .retain(|(_, lifetime)| *lifetime != Lifetime::Question);
        }
    });
}

/// The warnings of the last step end: no later step screen shows them.
pub(crate) fn end_warnings() {
    with_steps(|steps| {
        if let Some(steps) = steps {
            steps.warnings.clear();
            steps.warnings_drawn = false;
        }
    });
}

/// Whether a result shows, which the questions after it are drawn under.
pub(crate) fn showing_result() -> bool {
    with_steps(|steps| steps.as_ref().is_some_and(|steps| steps.showing_result))
}

/// An answer under a result led to another step, which starts a new page: the result, its warnings
/// and the contexts of the page end. Without a result shown nothing changes.
pub(crate) fn leave_result() {
    with_steps(|steps| {
        if let Some(steps) = steps
            && steps.showing_result
        {
            steps.showing_result = false;
            steps.from_start = false;
            steps.warnings.clear();
            steps.warnings_drawn = false;
            steps
                .context
                .retain(|(_, lifetime)| *lifetime == Lifetime::Command);
        }
    });
}

/// A question ended, answered or left with Escape: the context kept for it ends.
pub(crate) fn question_ended() {
    with_steps(|steps| {
        if let Some(steps) = steps {
            steps
                .context
                .retain(|(_, lifetime)| *lifetime != Lifetime::Question);
        }
    });
}

/// A result shows, which the questions after it are drawn under.
pub(crate) fn show_result() {
    super::note_result_shown();
    with_steps(|steps| {
        if let Some(steps) = steps {
            steps.begun = true;
            steps.showing_result = true;
        }
    });
}

/// The result shown stays from its start above the questions after it, as an encoded backup does:
/// what it is comes first.
pub(crate) fn keep_result_from_start() {
    with_steps(|steps| {
        if let Some(steps) = steps {
            steps.from_start = true;
        }
    });
}

/// Whether the result shown stays from its start.
pub(super) fn result_stays_from_start() -> bool {
    with_steps(|steps| steps.as_ref().is_some_and(|steps| steps.from_start))
}

/// Clears the private screen before a result, so that it stands alone (CORE-39); whether it was.
pub(crate) fn clear_private_screen() -> bool {
    let cleared = with_steps(|steps| {
        let Some(steps) = steps else {
            return false;
        };
        steps.begun = true;
        steps.showing_result = false;
        steps.from_start = false;
        steps.warnings.clear();
        steps.warnings_drawn = false;
        steps
            .context
            .retain(|(_, lifetime)| *lifetime == Lifetime::Command);
        true
    });
    if cleared {
        error_raw(CLEAR_SCREEN);
    }
    cleared
}

/// Shows on the private screen what protects this process now: "Protection" and its summary.
pub(crate) fn show_protection(summary: &str) {
    if !on_private_screen() {
        return;
    }
    let line = format!(
        "{}\n",
        fact_line(Channel::Error, "Protection", summary, ANSWER_LABEL_WIDTH)
    );
    keep_context(vec![line], Lifetime::Question);
}

/// The label column of the answers and facts of the questions (terminal-choice.ts).
pub(crate) const ANSWER_LABEL_WIDTH: usize = 11;
/// What the private screen asks before it is cleared, after a blank line.
const CLEAR_PROMPT: &str = "Press Enter to clear this screen.";
/// The rows of that prompt and of the blank line above it.
pub(crate) const CLOSING_ROWS: usize = 2;
/// The last line of the summary of a command whose result was read and cleared.
const CLEARED: &str = "The screen with the result was cleared.";

/// The leave of the private screen alone, no clearing: after an enter the terminal refused, when
/// nothing was shown there and the main screen should stay as it was.
const LEAVE_ONLY: &str = "\x1b[?1049l";

/// Writes `text`, the switch of the private screen at `point` ("enter", "leave"); the tests' builds
/// take it as refused where they ask to (os::signals).
fn switch(text: &str, point: &str) -> std::io::Result<()> {
    if os::switch_refused_in_tests(point) {
        return Err(std::io::Error::other("refused as the tests ask"));
    }
    // Half of the sequence taken, as by a terminal that takes part of a write.
    if os::switch_refused_in_tests(&format!("{point}-partial")) {
        error_raw_checked(text.get(..text.len() / 2).unwrap_or_default())?;
        return Err(std::io::Error::other("refused part way as the tests ask"));
    }
    // The whole sequence taken, then a short write, as by a terminal that switched and failed.
    if os::switch_refused_in_tests(&format!("{point}-after")) {
        error_raw_checked(text)?;
        return Err(std::io::Error::other(
            "refused after the switch as the tests ask",
        ));
    }
    error_raw_checked(text)
}

/// The private screen of one command while this lives: entered where a person answers and reads
/// at a terminal, left on drop, with the summary on the main screen.
pub(crate) struct PrivateScreen {
    active: bool,
    cleared: bool,
}

impl PrivateScreen {
    /// Enters the private screen titled `title` where a terminal can show it; otherwise nothing.
    /// A terminal that refuses the switch gives its error, for the command to end before it asks
    /// for a secret.
    pub(crate) fn enter(title: &str) -> std::io::Result<Self> {
        if !terminal_available() {
            return Ok(Self {
                active: false,
                cleared: false,
            });
        }
        // Marked for an abort, which drops nothing and leaves it from the mark (os::signals): before
        // the screen is entered, so that the mark covers every moment it may be up.
        os::mark_private_screen(os::Stream::Error, true);
        os::abort_in_tests("enter");
        if let Err(error) = switch(ENTER_ALTERNATE_SCREEN, "enter") {
            // A part of the switch may have been taken: left at once, the main screen as it was,
            // since nothing was shown on the private one; the mark is kept where that is refused
            // too, for the command's end to leave it.
            if switch(LEAVE_ONLY, "leave").is_ok() {
                os::mark_private_screen(os::Stream::Error, false);
            }
            return Err(error);
        }
        open_page();
        with_steps(|steps| {
            *steps = Some(Steps {
                title: title.to_owned(),
                ..Steps::default()
            });
        });
        Ok(Self {
            active: true,
            cleared: false,
        })
    }

    /// Whether the private screen is shown.
    pub(crate) fn is_active(&self) -> bool {
        self.active
    }

    /// After a result: waits for Enter, then the screen is left as cleared. Ctrl+C gives
    /// `Ok(false)`.
    pub(crate) fn wait_to_clear(&mut self) -> Result<bool, Interrupted> {
        if !self.active {
            return Ok(true);
        }
        error_raw("\n");
        if matches!(wait_for_enter(CLEAR_PROMPT)?, Chosen::Cancelled) {
            return Ok(false);
        }
        self.cleared = true;
        Ok(true)
    }

    /// Leaves the private screen, printing the summary on the main screen; done once. A terminal
    /// that refuses the leave gives its error, and no summary is written.
    pub(crate) fn leave(&mut self) -> std::io::Result<()> {
        if !self.active {
            return Ok(());
        }
        self.active = false;
        close_page();
        let steps = with_steps(Option::take);
        // Unmarked only once the leave is written: an abort in between, or the command's end after
        // a leave refused, leaves it again, which at worst clears the main screen too.
        switch(LEAVE_ALTERNATE_SCREEN, "leave")?;
        os::abort_in_tests("leave");
        os::mark_private_screen(os::Stream::Error, false);
        let Some(steps) = steps else {
            return Ok(());
        };
        if steps.summary.is_empty() && !self.cleared {
            return Ok(());
        }
        error_line(&format!("\n{}", heading_line(Channel::Error, &steps.title)));
        for line in &steps.summary {
            for shown in notice_lines(&line.text, line.kind) {
                error_line(&shown);
            }
            if let Some(anchor) = &line.more {
                error_line(&more_line(anchor));
            }
        }
        if self.cleared {
            hint(CLEARED);
        }
        Ok(())
    }
}

impl Drop for PrivateScreen {
    fn drop(&mut self) {
        // A leave refused here keeps the mark, for the command's end to leave the screen.
        let _left = self.leave();
    }
}
