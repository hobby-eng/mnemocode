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

/// Where the filter is in what the worker sent to each stream.
#[derive(Default)]
pub(super) struct Screen {
    output: State,
    error: State,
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
    /// After 0xC2, which leads U+0080 to U+00BF in UTF-8.
    Lead,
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
}

/// Takes `byte` in `state`, passing on to `shown` what the console may have.
fn step(state: &mut State, byte: u8, shown: &mut Vec<u8>) {
    *state = match std::mem::take(state) {
        State::Text => text(byte, shown),
        State::Lead => match byte {
            // U+009B is CSI; U+0090, U+0098, U+009D to U+009F begin strings; the other C1
            // controls are dropped.
            0x9B => State::Csi(Vec::new()),
            0x90 | 0x98 | 0x9D..=0x9F => State::String,
            0x80..=0x9A | 0x9C => State::Text,
            _ => {
                shown.push(0xC2);
                text(byte, shown)
            }
        },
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

/// `byte` as text: printable bytes, tab, line feed, carriage return and backspace pass.
fn text(byte: u8, shown: &mut Vec<u8>) -> State {
    match byte {
        ESC => State::Escape,
        0xC2 => State::Lead,
        b'\t' | b'\n' | b'\r' | 0x08 => {
            shown.push(byte);
            State::Text
        }
        0x00..=0x1F | 0x7F => State::Text,
        _ => {
            shown.push(byte);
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
}
