//! Reads one typed line in raw mode: every byte is data except the editing and control keys. A
//! visible answer is edited as in a shell, with hints and Tab completion for word lists. A line
//! break inside a paste may become one separator, so a paste of several lines is one answer.

#![expect(
    clippy::disallowed_methods,
    reason = "the time since an ignored Escape tells the rest of its key's sequence from text"
)]

use std::time::Instant;

use mnemocode::secret::SecretBytes;

use super::answer::{Hints, TypedAnswer, Unusable};
use super::keys::{
    ESCAPE_DELAY_MS, EditKey, Interrupted, Keys, PASTE_GAP_MS, edit_after_escape, key,
    may_be_late_sequence, read_late_sequence,
};

/// How a line is read.
pub(crate) struct LineOptions<'h> {
    /// Shows the answer as it is typed and lets the editing keys edit it; otherwise nothing shows.
    pub(crate) echo: bool,
    /// The longest answer in bytes: the question's own limit.
    pub(crate) limit: usize,
    /// Escape alone goes back, as in the menu; otherwise it does nothing.
    pub(crate) escape_goes_back: bool,
    /// Whether Shift+Tab ends the answer for the step before.
    pub(crate) previous: bool,
    /// The width of the prompt before the answer, which starts at the left edge.
    pub(crate) prompt_width: usize,
    /// What a line break inside a paste becomes: a space or ";"; without it the line ends there.
    pub(crate) pasted_line_break: Option<u8>,
    /// Hints for the word being typed, shown below a visible answer.
    pub(crate) hints: Option<&'h dyn Hints>,
}

/// What reading a line gave.
pub(crate) enum LineOutcome {
    /// The answer, valid UTF-8, in a locked buffer.
    Answer(SecretBytes),
    /// The input ended before anything was typed.
    Ended,
    /// Escape went back; the row of the cursor after the abandoned answer, counted from the
    /// prompt's first row, so that the caller erases what it wrapped onto.
    Back {
        /// The row of the cursor after it.
        row: usize,
    },
    /// Shift+Tab went to the step before; the row of the cursor, as for [`LineOutcome::Back`].
    Previous {
        /// The row of the cursor after it.
        row: usize,
    },
    /// Ctrl+C.
    Cancelled,
    /// The answer cannot be used, and its rest was dropped: asked again with this refusal; the row
    /// of the cursor after what was shown of it.
    Refused {
        /// Why it cannot be used.
        reason: Unusable,
        /// The row of the cursor after it.
        row: usize,
    },
}

/// Reads one line from `keys` as described at the top. A visible answer leaves the cursor just
/// after its end.
pub(crate) fn read_line(
    keys: &mut Keys,
    options: &LineOptions<'_>,
) -> Result<LineOutcome, Interrupted> {
    let mut answer = TypedAnswer::new(
        options.limit,
        options.echo,
        options.prompt_width,
        options.hints,
    );
    match edit(keys, options, &mut answer)? {
        Ok(Some(outcome)) => Ok(outcome),
        Ok(None) => match answer.take() {
            Ok(text) => Ok(LineOutcome::Answer(text)),
            Err(reason) => Ok(LineOutcome::Refused {
                reason,
                row: answer.row_from_prompt(),
            }),
        },
        Err(reason) => {
            if keys.drop_rest_of_paste() {
                return Ok(LineOutcome::Cancelled);
            }
            answer.move_to_end();
            Ok(LineOutcome::Refused {
                reason,
                row: answer.row_from_prompt(),
            })
        }
    }
}

/// Edits `answer` until Enter (`None`), another end of the question, or a refusal while it arrives.
fn edit(
    keys: &mut Keys,
    options: &LineOptions<'_>,
    answer: &mut TypedAnswer<'_>,
) -> Result<Result<Option<LineOutcome>, Unusable>, Interrupted> {
    let echo = options.echo;
    let mut escape_ignored: Option<Instant> = None;
    loop {
        // Drawn once no key follows at once, so that a paste is hinted once, at its end.
        answer.hint_when(|| !keys.more_within(PASTE_GAP_MS));
        let Some(byte) = keys.next()? else {
            if answer.len() == 0 {
                return Ok(Ok(Some(LineOutcome::Ended)));
            }
            break;
        };
        let since = escape_ignored
            .take()
            .map(|at| u32::try_from(at.elapsed().as_millis()).unwrap_or(u32::MAX));
        let late = may_be_late_sequence(byte, since);
        let step = match byte {
            key::CARRIAGE_RETURN | key::LINE_FEED => {
                let Some(separator) = options.pasted_line_break else {
                    break;
                };
                if !keys.more_within(PASTE_GAP_MS) {
                    break;
                }
                // One separator for a run of line breaks, and none at the start or after one typed.
                if answer.cursor() > 0 && answer.before() != Some(separator) {
                    answer.insert(separator)
                } else {
                    Ok(())
                }
            }
            key::CTRL_C => return Ok(Ok(Some(LineOutcome::Cancelled))),
            key::CTRL_D if answer.len() == 0 => return Ok(Ok(Some(LineOutcome::Ended))),
            key::BACKSPACE | key::DELETE | key::CTRL_U => {
                answer.control(byte);
                Ok(())
            }
            key::ESCAPE if echo || options.escape_goes_back => {
                if !keys.more_within(ESCAPE_DELAY_MS) {
                    if options.escape_goes_back {
                        answer.move_to_end();
                        return Ok(Ok(Some(LineOutcome::Back {
                            row: answer.row_from_prompt(),
                        })));
                    }
                    escape_ignored = Some(Instant::now());
                    continue;
                }
                match edit_after_escape(keys)? {
                    Some(EditKey::Previous) if options.previous => {
                        answer.move_to_end();
                        return Ok(Ok(Some(LineOutcome::Previous {
                            row: answer.row_from_prompt(),
                        })));
                    }
                    Some(edit) => answer.edit(edit),
                    None => {}
                }
                Ok(())
            }
            _ if !echo => answer.insert(byte),
            _ if late => match read_late_sequence(keys, byte)? {
                Ok(edit) => {
                    answer.edit(edit);
                    Ok(())
                }
                Err(mut again) => {
                    let inserted = answer.insert(byte);
                    keys.give_back(&mut again);
                    inserted
                }
            },
            _ if answer.control(byte) => Ok(()),
            key::TAB => match answer.hints() {
                // Tab completes a word where words are hinted; a pasted Tab separates as a space.
                Some(hints) if !keys.more_within(PASTE_GAP_MS) => answer.complete(hints),
                _ => answer.insert(key::SPACE),
            },
            _ if byte >= key::SPACE => answer.insert(byte),
            // Any other control character is left out: shown, it would move the cursor.
            _ => Ok(()),
        };
        if let Err(reason) = step {
            return Ok(Err(reason));
        }
    }
    answer.move_to_end();
    Ok(Ok(None))
}

/// Reads `data` as a terminal sends keys, through every reader of keys: its first byte picks the
/// readers in turn, the rest are bursts, each a length byte and that many bytes. Nothing may panic,
/// and each reader takes a byte, so the reading ends (the fuzz target `keys`, and the test below).
#[cfg(any(test, fuzzing))]
pub(super) fn read_any(data: &[u8]) {
    let Some((&first, mut rest)) = data.split_first() else {
        return;
    };
    let mut bursts = Vec::new();
    while let Some((&length, after)) = rest.split_first() {
        let (burst, after) = after.split_at(usize::from(length).min(after.len()));
        bursts.push(burst.to_vec());
        rest = after;
    }
    let mut keys = Keys::of_bursts(bursts);
    if first & 0x80 != 0 {
        keys.only_escape_leaves();
    }
    let _ended = read_all(&mut keys, first);
}

/// Reads `keys` to their end, each time with the reader that the next `choice` picks.
#[cfg(any(test, fuzzing))]
fn read_all(keys: &mut Keys, mut choice: u8) -> Result<(), Interrupted> {
    while keys.has_more() {
        // Every value of a byte comes in turn, whichever it starts from.
        choice = choice.wrapping_mul(5).wrapping_add(1);
        match choice % 5 {
            0 => {
                let _key = super::keys::read_key(keys)?;
            }
            1 => {
                let options = LineOptions {
                    echo: false,
                    limit: usize::from(choice >> 3) + 1,
                    escape_goes_back: choice & 0x10 != 0,
                    previous: choice & 0x20 != 0,
                    prompt_width: 0,
                    pasted_line_break: [None, Some(key::SPACE), Some(b';')]
                        .get(usize::from(choice >> 6))
                        .copied()
                        .flatten(),
                    hints: None,
                };
                let _line = read_line(keys, &options)?;
            }
            2 => {
                // What follows an Escape, as a visible answer reads its editing keys.
                if keys.next()?.is_some() {
                    let _edit = edit_after_escape(keys)?;
                }
            }
            3 => {
                // A [ or O, or any byte, read as the start of a late sequence.
                if let Some(introducer) = keys.next()?
                    && let Err(mut again) = read_late_sequence(keys, introducer)?
                {
                    keys.give_back(&mut again);
                }
            }
            _ => {
                let _byte = keys.next()?;
                let _cancelled = keys.drop_rest_of_paste();
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // The fuzz target `keys` reads the same way; random bursts take every reader on every test run.
    #[test]
    fn any_keys_end_every_reader_without_a_panic() {
        let mut state = 0x2545_F491_4F6C_DD1D_u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        // The bytes of keys' sequences and of the keys that end or edit a line.
        let alphabet = b"\x1b[O0123456789;~ABCDFHZ\r\n\x03\x04\x08\x7fq a";
        let mut data = Vec::new();
        for _ in 0..3_000 {
            data.clear();
            data.push(next() as u8);
            // Bursts of up to 11 bytes: whole or cut sequences, keys and short pastes.
            for _ in 0..next() % 40 {
                let length = (next() % 12) as u8;
                data.push(length);
                data.extend((0..length).map(|_| {
                    // One byte in four is any byte; the others are keys' bytes.
                    let byte = next() as u8;
                    if byte.is_multiple_of(4) {
                        byte
                    } else {
                        alphabet[usize::from(byte) % alphabet.len()]
                    }
                }));
            }
            read_any(&data);
        }
    }
}
