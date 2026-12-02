//! What the worker writes to the console, as the parent passes it on (relay.rs). Text and the
//! sequences the program itself writes pass (terminal.rs: styles, cursor moves, erasing, the
//! private screen); everything else a terminal acts on is dropped: OSC, which sets the clipboard
//! and the window title, DCS, APC, PM, SOS, the C1 controls, and sequences that make the terminal
//! answer into the input. A worker taken over can still show any text.

use super::super::console::Stream;

const ESC: u8 = 0x1b;
/// The final bytes of the CSI sequences the program writes.
const FINALS: &[u8] = b"mABCHJK";
/// The one private mode it sets and resets: the private screen.
const PRIVATE: &[u8] = b"?1049";
/// The longest CSI sequence passed on; a longer one is dropped.
const LONGEST: usize = 32;
/// Enters the private screen.
const ENTER_PRIVATE: &[u8] = b"\x1b[?1049h";
/// Leaves the private screen.
const LEAVE_PRIVATE: &[u8] = b"\x1b[?1049l";
/// Clears the private screen, then leaves it, as terminal.rs does.
const CLEAR_AND_LEAVE: &[u8] = b"\x1b[2J\x1b[H\x1b[?1049l";

/// Where the filter is in what the worker sent to each stream, and whether the private screen is up
/// on each stream's terminal, standard output's and standard error's, as what reached it set it.
#[derive(Default)]
pub(super) struct Screen {
    output: State,
    error: State,
    up: [bool; 2],
}

/// The place of `stream` in [`Screen::up`]; standard input takes no writes.
const fn slot(stream: Stream) -> usize {
    match stream {
        Stream::Error => 1,
        Stream::Input | Stream::Output => 0,
    }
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
        shown
    }

    /// Records what `shown`, passed on to `stream` whole where `whole`, did to its terminal's
    /// private screen. What passes holds whole sequences only, so the last one tells; a write that
    /// failed may have entered it, but is not trusted to have left it.
    pub(super) fn delivered(&mut self, stream: Stream, shown: &[u8], whole: bool) {
        let last = |sequence: &[u8]| {
            shown
                .windows(sequence.len())
                .rposition(|window| window == sequence)
        };
        // None sorts first: entered after the last leave, or with none, means up.
        let (entered, left) = (last(ENTER_PRIVATE), last(LEAVE_PRIVATE));
        let up = &mut self.up[slot(stream)];
        if entered > left || (!whole && entered.is_some()) {
            *up = true;
        } else if whole && left.is_some() {
            *up = false;
        }
    }

    /// The streams whose terminal a worker that stopped left with the private screen up, and what
    /// gives it back: the screen cleared, so that a phrase shown there does not stay, then left.
    pub(super) fn left_up(&self) -> Vec<(Stream, &'static [u8])> {
        [Stream::Output, Stream::Error]
            .into_iter()
            .filter(|stream| self.up[slot(*stream)])
            .map(|stream| (stream, CLEAR_AND_LEAVE))
            .collect()
    }

    /// Records that `stream`'s terminal was given back.
    pub(super) fn given_back(&mut self, stream: Stream) {
        self.up[slot(stream)] = false;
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
        return matches!(last, b'h' | b'l') && body == PRIVATE;
    }
    FINALS.contains(&last)
        && body
            .iter()
            .all(|byte| byte.is_ascii_digit() || *byte == b';')
}

/// Filters `data` as a worker's writes, cut and sent to the two streams as its first byte says.
/// What passes holds only what the program writes, so a new filter passes it unchanged, and a
/// screen given back is down. Nothing may panic (the fuzz target `relay`, and the test below).
#[cfg(any(test, fuzzing))]
pub(super) fn filter_any(data: &[u8]) {
    let Some((&first, rest)) = data.split_first() else {
        return;
    };
    let mut screen = Screen::default();
    let mut passed = [Vec::new(), Vec::new()];
    for (index, write) in rest.chunks(usize::from(first % 32) + 1).enumerate() {
        // Each write to the stream that a bit of the first byte picks; now and then one that failed.
        let stream = if (first >> (index % 8)) & 1 == 0 {
            Stream::Output
        } else {
            Stream::Error
        };
        let shown = screen.filter(stream, write);
        screen.delivered(stream, &shown, index % 3 != 0);
        if let Some(all) = passed.get_mut(slot(stream)) {
            all.extend_from_slice(&shown);
        }
    }
    for (stream, _leave) in screen.left_up() {
        screen.given_back(stream);
    }
    assert!(screen.left_up().is_empty(), "a screen given back stays up");
    for (stream, all) in [Stream::Output, Stream::Error].into_iter().zip(&passed) {
        let again = Screen::default().filter(stream, all);
        assert!(again == *all, "the filter let through what it drops");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The fuzz target `relay` filters the same way; random writes take it on every test run.
    #[test]
    fn what_passes_the_filter_passes_it_again() {
        let mut state = 0x9FB2_1C65_1E98_DF25_u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        // Sequences the program writes and those it drops, C1 controls and UTF-8.
        let alphabet = b"\x1b[]P_\\?1049hlmHJK;0123456789\x07\x9b\x9d\xc2\xe7\x9a\x84a\n";
        let mut data = Vec::new();
        for _ in 0..5_000 {
            data.clear();
            let length = next() % 200;
            data.extend((0..length).map(|_| match next() % 4 {
                0 => next() as u8,
                _ => alphabet[(next() % alphabet.len() as u64) as usize],
            }));
            filter_any(&data);
        }
    }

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
        assert_eq!(
            shown(b"a\x1b[6nb\x1b[cc\x1b[21td\x1b[2De\x1b[5Gf"),
            b"abcdef"
        );
        assert_eq!(shown(b"a\x1b[?2004hb\x1b[20hc\x1b[?25ld"), b"abcd");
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
        // What reaches a terminal, passed through the filter as host.rs passes it.
        let send = |screen: &mut Screen, stream, bytes: &[u8], whole| {
            let shown = screen.filter(stream, bytes);
            screen.delivered(stream, &shown, whole);
        };
        send(&mut screen, Stream::Error, b"\x1b[?10", true);
        send(
            &mut screen,
            Stream::Error,
            b"49h\x1b[2J\x1b[Hword word",
            true,
        );
        assert_eq!(screen.left_up(), [(Stream::Error, CLEAR_AND_LEAVE)]);
        screen.given_back(Stream::Error);
        assert!(screen.left_up().is_empty());
        // AUD-012-SEC003: a leave on standard output leaves standard error's screen up.
        send(&mut screen, Stream::Error, b"\x1b[?1049h", true);
        send(&mut screen, Stream::Output, b"\x1b[?1049l", true);
        assert_eq!(screen.left_up(), [(Stream::Error, CLEAR_AND_LEAVE)]);
        // A leave that did not reach the terminal is not trusted; a later one that did is.
        send(
            &mut screen,
            Stream::Error,
            b"\x1b[2J\x1b[H\x1b[?1049l",
            false,
        );
        assert_eq!(screen.left_up(), [(Stream::Error, CLEAR_AND_LEAVE)]);
        send(
            &mut screen,
            Stream::Error,
            b"\x1b[2J\x1b[H\x1b[?1049l",
            true,
        );
        assert!(screen.left_up().is_empty());
        // An enter that may have reached it is; a leave inside a string the filter drops is not.
        send(&mut screen, Stream::Error, b"\x1b[?1049hword", false);
        send(&mut screen, Stream::Error, b"\x1b]0;\x1b[?1049l\x07", true);
        assert_eq!(screen.left_up(), [(Stream::Error, CLEAR_AND_LEAVE)]);
    }
}
