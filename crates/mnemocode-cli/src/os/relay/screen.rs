//! What the worker writes to the console, as the parent passes it on (relay.rs). Text and the
//! sequences the program itself writes pass (terminal.rs: styles, cursor moves, erasing, the
//! private screen); everything else a terminal acts on is dropped: OSC, which sets the clipboard
//! and the window title, DCS, APC, PM, SOS, the C1 controls, and sequences that make the terminal
//! answer into the input. A worker taken over can still show any text.

use super::super::console::Stream;

const ESC: u8 = 0x1b;
/// The final bytes of the CSI sequences the program writes.
const FINALS: &[u8] = b"mABCDGHJK";
/// The private modes it sets and resets: the private screen and the cursor.
const PRIVATE: [&[u8]; 2] = [b"?1049", b"?25"];
/// The longest CSI sequence passed on; a longer one is dropped.
const LONGEST: usize = 32;
/// Enters the private screen.
const ENTER_PRIVATE: &[u8] = b"\x1b[?1049h";
/// Leaves the private screen.
const LEAVE_PRIVATE: &[u8] = b"\x1b[?1049l";
/// Hides the cursor.
const HIDE_CURSOR: &[u8] = b"\x1b[?25l";
/// Shows the cursor.
const SHOW_CURSOR: &[u8] = b"\x1b[?25h";
/// Clears the private screen, then leaves it, as terminal.rs does.
const CLEAR_AND_LEAVE: &[u8] = b"\x1b[2J\x1b[H\x1b[?1049l";

/// Where the filter is in what the worker sent to each stream, and what the worker left set on
/// the console: the private screen and a hidden cursor, each with the stream that set it.
#[derive(Default)]
pub(super) struct Screen {
    output: State,
    error: State,
    private_screen: Option<Stream>,
    hidden_cursor: Option<Stream>,
}

/// The filter's place in a stream.
#[derive(Default)]
enum State {
    #[default]
    Text,
    /// After ESC.
    Escape,
    /// Inside a CSI sequence: its bytes after ESC [.
    Csi(Vec<u8>),
    /// Inside a CSI sequence longer than any the program writes, dropped up to its final byte.
    Overlong,
    /// Inside a string sequence, dropped up to its end.
    String,
    /// After ESC inside a string sequence: `\` ends it.
    StringEscape,
    /// Inside a UTF-8 sequence: its bytes so far and how many it takes.
    Utf8(Vec<u8>, usize),
}

impl Screen {
    /// What of `bytes`, written to `stream`, the console is given.
    pub(super) fn filter(&mut self, stream: Stream, bytes: &[u8]) -> Vec<u8> {
        let state = match stream {
            Stream::Error => &mut self.error,
            Stream::Input | Stream::Output => &mut self.output,
        };
        let mut shown = Vec::with_capacity(bytes.len());
        for &byte in bytes {
            step(state, byte, &mut shown);
        }
        // What passes holds whole sequences only, so the last of each pair tells what is set.
        note(
            &mut self.private_screen,
            stream,
            &shown,
            [ENTER_PRIVATE, LEAVE_PRIVATE],
        );
        note(
            &mut self.hidden_cursor,
            stream,
            &shown,
            [HIDE_CURSOR, SHOW_CURSOR],
        );
        shown
    }

    /// What gives the console back from a worker that stopped with the private screen up or the
    /// cursor hidden, each for the stream that set it: the screen cleared, so that a phrase shown
    /// there does not stay, and left; the cursor shown.
    pub(super) fn left_set(&mut self) -> Vec<(Stream, &'static [u8])> {
        let screen = self
            .private_screen
            .take()
            .map(|stream| (stream, CLEAR_AND_LEAVE));
        let cursor = self
            .hidden_cursor
            .take()
            .map(|stream| (stream, SHOW_CURSOR));
        screen.into_iter().chain(cursor).collect()
    }
}

/// Records in `mode` whether `shown`, written to `stream`, last set it or gave it back.
fn note(mode: &mut Option<Stream>, stream: Stream, shown: &[u8], [set, back]: [&[u8]; 2]) {
    let last = |sequence: &[u8]| {
        shown
            .windows(sequence.len())
            .rposition(|window| window == sequence)
    };
    match (last(set), last(back)) {
        (Some(on), Some(off)) if on > off => *mode = Some(stream),
        (Some(_), None) => *mode = Some(stream),
        (_, Some(_)) => *mode = None,
        (None, None) => {}
    }
}

/// Takes `byte` in `state`, passing on to `shown` what the console may have.
fn step(state: &mut State, byte: u8, shown: &mut Vec<u8>) {
    *state = match std::mem::take(state) {
        State::Text => text(byte, shown),
        State::Utf8(mut sequence, length) => {
            if !(0x80..=0xBF).contains(&byte) {
                // A sequence cut short is dropped, and the byte read as text.
                return *state = text(byte, shown);
            }
            sequence.push(byte);
            if sequence.len() < length {
                State::Utf8(sequence, length)
            } else {
                character(&sequence, shown)
            }
        }
        State::Escape => match byte {
            b'[' => State::Csi(Vec::new()),
            b']' | b'P' | b'X' | b'^' | b'_' => State::String,
            _ => State::Text,
        },
        State::Csi(mut body) => match byte {
            0x40..=0x7E => {
                if allowed(&body, byte) {
                    shown.extend_from_slice(&[ESC, b'[']);
                    shown.extend_from_slice(&body);
                    shown.push(byte);
                }
                State::Text
            }
            0x20..=0x3F if body.len() < LONGEST => {
                body.push(byte);
                State::Csi(body)
            }
            0x20..=0x3F => State::Overlong,
            ESC => State::Escape,
            _ => State::Text,
        },
        State::Overlong => match byte {
            0x20..=0x3F => State::Overlong,
            ESC => State::Escape,
            _ => State::Text,
        },
        State::String => match byte {
            0x07 => State::Text,
            ESC => State::StringEscape,
            _ => State::String,
        },
        State::StringEscape => {
            if byte == b'\\' {
                State::Text
            } else {
                State::String
            }
        }
    };
}

/// `byte` as text: printable ASCII, tab, line feed, carriage return and backspace pass; a byte
/// that begins a UTF-8 sequence waits for it; any other is dropped, a lone continuation byte too.
fn text(byte: u8, shown: &mut Vec<u8>) -> State {
    match byte {
        ESC => State::Escape,
        b'\t' | b'\n' | b'\r' | 0x08 | 0x20..=0x7E => {
            shown.push(byte);
            State::Text
        }
        0xC2..=0xDF => State::Utf8(vec![byte], 2),
        0xE0..=0xEF => State::Utf8(vec![byte], 3),
        0xF0..=0xF4 => State::Utf8(vec![byte], 4),
        _ => State::Text,
    }
}

/// A whole UTF-8 `sequence`: a character passes; U+009B begins a CSI sequence, U+0090, U+0098 and
/// U+009D to U+009F begin strings, and the other C1 controls are dropped; bytes that make no
/// character are dropped.
fn character(sequence: &[u8], shown: &mut Vec<u8>) -> State {
    let Some(character) = std::str::from_utf8(sequence)
        .ok()
        .and_then(|text| text.chars().next())
    else {
        return State::Text;
    };
    match u32::from(character) {
        0x9B => State::Csi(Vec::new()),
        0x90 | 0x98 | 0x9D..=0x9F => State::String,
        0x80..=0x9F => State::Text,
        _ => {
            shown.extend_from_slice(sequence);
            State::Text
        }
    }
}

/// Whether the CSI sequence of `body` and `last` is one the program writes.
fn allowed(body: &[u8], last: u8) -> bool {
    if body.starts_with(b"?") {
        return matches!(last, b'h' | b'l') && PRIVATE.contains(&body);
    }
    FINALS.contains(&last)
        && body
            .iter()
            .all(|byte| byte.is_ascii_digit() || *byte == b';')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(bytes: &[u8]) -> Vec<u8> {
        Screen::default().filter(Stream::Output, bytes)
    }

    #[test]
    fn what_the_program_writes_passes() {
        for written in [
            "plain text, é and 的\r\n\ttab".as_bytes(),
            b"\x1b[1;36mMnemoCode\x1b[0m",
            b"\x1b[48;2;10;20;30m \x1b[0m",
            b"\x1b[?1049h\x1b[2J\x1b[H\x1b[3A\x1b[2B\x1b[4C\x1b[J\x1b[2K\x1b[?1049l",
            b"\x1b[?25l\x1b[?25h",
        ] {
            assert_eq!(shown(written), written);
        }
    }

    #[test]
    fn what_a_terminal_would_act_on_is_dropped() {
        // The clipboard and the title, ended by BEL or ST; a query; a mode; C1 controls.
        assert_eq!(shown(b"a\x1b]52;c;cGhyYXNl\x07b"), b"ab");
        assert_eq!(shown(b"a\x1b]0;title\x1b\\b"), b"ab");
        assert_eq!(shown(b"a\x1bP1$qm\x1b\\b"), b"ab");
        assert_eq!(shown(b"a\x1b[6nb\x1b[cc\x1b[21td"), b"abcd");
        assert_eq!(shown(b"a\x1b[?2004hb\x1b[20hc"), b"abc");
        assert_eq!(shown("a\u{9d}52;c;x\u{7}b\u{9b}6nc".as_bytes()), b"abc");
        assert_eq!(shown(b"a\x07b\x00c\x7fd"), b"abcd");
        // A lead byte cut short, then a lone continuation byte, make no C1 control.
        assert_eq!(shown(b"a\xc2\x1bA\x9db"), b"ab");
        assert_eq!(shown(b"a\x9d\xe7\x9a\x84b"), "a的b".as_bytes());
        let long = [b"\x1b[".as_slice(), &[b'1'; 40], b"m"].concat();
        assert_eq!(shown(&long), b"");
    }

    #[test]
    fn a_sequence_split_between_writes_is_judged_whole() {
        let mut screen = Screen::default();
        let mut all = screen.filter(Stream::Output, b"a\x1b]52;c;");
        all.extend(screen.filter(Stream::Output, b"secret\x07b\x1b[1"));
        all.extend(screen.filter(Stream::Output, b"mc"));
        assert_eq!(all, b"ab\x1b[1mc");
        // The streams are apart.
        let mut screen = Screen::default();
        let _begun = screen.filter(Stream::Error, b"\x1b]0;");
        assert_eq!(screen.filter(Stream::Output, b"text"), b"text");
    }

    #[test]
    fn a_private_screen_left_up_is_cleared_and_left() {
        let mut screen = Screen::default();
        let _shown = screen.filter(Stream::Error, b"\x1b[?10");
        let _shown = screen.filter(Stream::Error, b"49h\x1b[2J\x1b[Hword word\x1b[?25l");
        assert_eq!(
            screen.left_set(),
            [
                (Stream::Error, CLEAR_AND_LEAVE),
                (Stream::Error, SHOW_CURSOR)
            ]
        );
        assert!(screen.left_set().is_empty());
        // A worker that gave both back leaves nothing to give back.
        let _shown = screen.filter(Stream::Error, b"\x1b[?1049h\x1b[?25l\x1b[?25h");
        let _shown = screen.filter(Stream::Output, b"\x1b[2J\x1b[H\x1b[?1049l");
        assert!(screen.left_set().is_empty());
    }
}
