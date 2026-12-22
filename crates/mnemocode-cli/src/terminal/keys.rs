//! The keys typed at the terminal on standard input, read in raw mode while a question or a long
//! search reads them (MnemoCode TS 0.1.0's `terminal-keys.ts`, `key-sequences.ts` and
//! `TerminalKeys` of `terminal-input.ts`). Entering raw mode drops what was typed ahead, so that a
//! question is answered only by keys pressed after it shows. A signal wakes a read: an ending signal
//! is returned as such, and SIGTSTP from outside gives the terminal back, stops and takes it again.

use std::io;

use zeroize::Zeroize;

use crate::os::{self, KeySession, Signal};

/// Raw bytes that the questions act on.
pub(crate) mod key {
    pub(crate) const CTRL_A: u8 = 0x01;
    pub(crate) const CTRL_C: u8 = 0x03;
    pub(crate) const CTRL_D: u8 = 0x04;
    pub(crate) const CTRL_E: u8 = 0x05;
    pub(crate) const BACKSPACE: u8 = 0x08;
    pub(crate) const TAB: u8 = 0x09;
    pub(crate) const LINE_FEED: u8 = 0x0a;
    pub(crate) const CTRL_K: u8 = 0x0b;
    pub(crate) const CARRIAGE_RETURN: u8 = 0x0d;
    pub(crate) const CTRL_U: u8 = 0x15;
    pub(crate) const CTRL_W: u8 = 0x17;
    pub(crate) const CTRL_Z: u8 = 0x1a;
    pub(crate) const ESCAPE: u8 = 0x1b;
    pub(crate) const CTRL_BACKSLASH: u8 = 0x1c;
    pub(crate) const SPACE: u8 = 0x20;
    pub(crate) const DELETE: u8 = 0x7f;
    /// The final bytes of the arrows and of Home and End, after CSI or SS3 (xterm's ctlseqs).
    pub(crate) const ARROW_UP: u8 = b'A';
    pub(crate) const ARROW_DOWN: u8 = b'B';
    pub(crate) const ARROW_RIGHT: u8 = b'C';
    pub(crate) const ARROW_LEFT: u8 = b'D';
    pub(crate) const HOME: u8 = b'H';
    pub(crate) const END: u8 = b'F';
    pub(crate) const SEQUENCE_TILDE: u8 = b'~';
}

/// How long a lone Escape waits for the rest of an escape sequence (ncurses waits up to a second,
/// vim 100 ms).
pub(crate) const ESCAPE_DELAY_MS: u32 = 100;
/// How long the rest of a paste may take after one of its bytes: a line break followed this soon
/// is inside a paste.
pub(crate) const PASTE_GAP_MS: u32 = 20;
/// How long after an ignored Escape a [ or O may still start the rest of its sequence, which a slow
/// remote link delivered apart.
const LATE_SEQUENCE_MS: u32 = 1000;
/// The bytes after ESC that start a control sequence (CSI) or a single shift (SS3).
const CSI: u8 = b'[';
const SS3: u8 = b'O';
/// Longer than any key's sequence, such as ESC [ 2 4 ; 5 ~ (Ctrl+F12).
const MAX_KEY_SEQUENCE_BYTES: usize = 8;
/// The bytes read from the terminal at once.
const CHUNK: usize = 256;

/// Why a read of keys stopped: the input ended, a signal ended the command, or the terminal failed.
#[derive(Debug)]
pub(crate) enum Interrupted {
    /// An ending signal arrived.
    Signal(Signal),
    /// Reading the terminal failed.
    Failed(io::Error),
}

/// A session of keys on standard input's terminal, hidden (`os::KeySession`): the keys
/// read, those read but not yet used, and the bytes to read again first. Every byte is wiped once
/// used and when the session ends.
pub(crate) struct Keys {
    raw: Option<KeySession>,
    /// Why standard input gives no keys, as a terminal that could not be switched: every read fails
    /// with it, so that no key is read with the terminal showing it.
    refused: Option<(io::ErrorKind, String)>,
    /// Bytes from memory in place of the terminal: the fuzz target `keys` and the tests.
    #[cfg(any(test, fuzzing))]
    memory: Option<Bursts>,
    chunk: [u8; CHUNK],
    start: usize,
    end: usize,
    again: Vec<u8>,
    ended: bool,
    only_escape: bool,
}

impl Keys {
    /// The keys of standard input's terminal, hidden, dropping what was typed ahead.
    pub(crate) fn open() -> Self {
        let (raw, refused) = match KeySession::open() {
            Some(Ok(session)) => (Some(session), None),
            Some(Err(error)) => {
                // One session at a time: a second one, refused as busy, is the program's mistake.
                debug_assert_ne!(error.kind(), io::ErrorKind::ResourceBusy, "keys read twice");
                (None, Some((error.kind(), error.to_string())))
            }
            // Every question asks for a terminal first (input.rs, assert_terminal).
            None => {
                let reason = "standard input is no terminal".to_owned();
                (None, Some((io::ErrorKind::NotFound, reason)))
            }
        };
        Self::reading(raw, refused)
    }

    /// Keys that `bursts` send, as a terminal sends what is typed and pasted: the bytes of a burst
    /// at once, then a pause.
    #[cfg(any(test, fuzzing))]
    pub(super) fn of_bursts(bursts: Vec<Vec<u8>>) -> Self {
        let mut keys = Self::reading(None, None);
        keys.memory = Some(Bursts {
            bursts: bursts.into(),
            at: 0,
        });
        keys
    }

    fn reading(raw: Option<KeySession>, refused: Option<(io::ErrorKind, String)>) -> Self {
        Self {
            raw,
            refused,
            #[cfg(any(test, fuzzing))]
            memory: None,
            chunk: [0; CHUNK],
            start: 0,
            end: 0,
            again: Vec::with_capacity(MAX_KEY_SEQUENCE_BYTES * 2),
            ended: false,
            only_escape: false,
        }
    }

    /// Whether a byte is left to read, of memory's bursts too.
    #[cfg(any(test, fuzzing))]
    pub(super) fn has_more(&self) -> bool {
        !self.again.is_empty()
            || self.start < self.end
            || self.memory.as_ref().is_some_and(Bursts::has_more)
    }

    /// From now on only Escape goes back: q, Q and Ctrl+D are other keys.
    pub(crate) const fn only_escape_leaves(&mut self) {
        self.only_escape = true;
    }

    /// Whether raw mode is on: standard input is a terminal that was switched.
    pub(crate) fn is_raw(&self) -> bool {
        self.raw.is_some()
    }

    /// The next byte typed: a byte given back first, then one read; `None` at the end of the input.
    pub(crate) fn next(&mut self) -> Result<Option<u8>, Interrupted> {
        if !self.again.is_empty() {
            let byte = self.again.remove(0);
            return Ok(Some(byte));
        }
        if self.start == self.end {
            if self.ended {
                return Ok(None);
            }
            self.fill()?;
            if self.start == self.end {
                return Ok(None);
            }
        }
        let byte = self.chunk.get(self.start).copied();
        if let Some(slot) = self.chunk.get_mut(self.start) {
            *slot = 0;
        }
        self.start += 1;
        Ok(byte)
    }

    /// Reads more of the terminal into the chunk, waking for signals.
    fn fill(&mut self) -> Result<(), Interrupted> {
        self.chunk.zeroize();
        self.start = 0;
        self.end = 0;
        loop {
            // A signal first: it ends the command, whatever the terminal.
            if let Some(signal) = os::pending_signal() {
                return Err(Interrupted::Signal(signal));
            }
            if let Some((kind, reason)) = &self.refused {
                return Err(Interrupted::Failed(io::Error::new(*kind, reason.clone())));
            }
            match self.read_chunk() {
                Ok(0) => {
                    self.ended = true;
                    return Ok(());
                }
                Ok(count) => {
                    self.end = count;
                    return Ok(());
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => self.suspend_if_asked(),
                Err(error) => return Err(Interrupted::Failed(error)),
            }
        }
    }

    /// Polls cancellation and suspension between work steps. Escape cancels only
    /// where the current operation's hint explicitly offers it.
    pub(crate) fn cancelled(&mut self, escape_cancels: bool) -> Result<bool, Interrupted> {
        if let Some(signal) = os::pending_signal() {
            return Err(Interrupted::Signal(signal));
        }
        self.suspend_if_asked();
        while self.is_raw() && self.more_within(0) {
            match self.next()? {
                Some(key::CTRL_C | key::CTRL_BACKSLASH) => return Ok(true),
                Some(key::ESCAPE) if escape_cancels && escape_key(self)? == Key::Back => {
                    return Ok(true);
                }
                Some(key::CTRL_Z) => self.suspend(),
                _ => {}
            }
        }
        Ok(false)
    }
    /// Stops for SIGTSTP when it arrived.
    pub(crate) fn suspend_if_asked(&mut self) {
        if os::suspend_requested() {
            self.suspend();
        }
    }

    /// Stops now: the terminal as the shell expects it, then hidden again once continued.
    pub(crate) fn suspend(&mut self) {
        if let Some(raw) = &mut self.raw {
            raw.pause();
        }
        os::suspend_now();
        if let Some(raw) = &mut self.raw {
            raw.resume();
        }
    }

    /// Whether another byte arrives within `milliseconds`, without taking it.
    pub(crate) fn more_within(&mut self, milliseconds: u32) -> bool {
        if !self.again.is_empty() || self.start < self.end {
            return true;
        }
        if self.ended {
            return false;
        }
        self.arrives_within(milliseconds)
    }

    /// Reads into the chunk what the terminal or memory holds.
    fn read_chunk(&mut self) -> io::Result<usize> {
        #[cfg(any(test, fuzzing))]
        if let Some(memory) = &mut self.memory {
            return Ok(memory.read(&mut self.chunk));
        }
        match &mut self.raw {
            Some(session) => session.read(&mut self.chunk),
            None => Err(io::ErrorKind::Unsupported.into()),
        }
    }

    /// Whether the terminal or memory has a byte within `milliseconds`; without a session at once, as
    /// the read then says why there is none.
    fn arrives_within(&mut self, milliseconds: u32) -> bool {
        #[cfg(any(test, fuzzing))]
        if let Some(memory) = &self.memory {
            return memory.within();
        }
        match &mut self.raw {
            Some(session) => session.within(milliseconds),
            None => true,
        }
    }

    /// Gives `bytes` back, to be read before any byte typed after them; then wipes them.
    pub(crate) fn give_back(&mut self, bytes: &mut Vec<u8>) {
        let mut joined = std::mem::take(bytes);
        joined.append(&mut self.again);
        self.again = joined;
        bytes.zeroize();
    }

    /// Drops the rest of what arrived, such as a paste longer than any answer: everything read and
    /// not used, and what the terminal holds until no byte has come for PASTE_GAP_MS. Whether
    /// Ctrl+C was among it.
    pub(crate) fn drop_rest_of_paste(&mut self) -> bool {
        let unused = self.chunk.get(self.start..self.end).unwrap_or_default();
        let mut cancelled = unused.contains(&key::CTRL_C) || self.again.contains(&key::CTRL_C);
        self.start = self.end;
        self.again.zeroize();
        while self.more_within(PASTE_GAP_MS) {
            match self.read_chunk() {
                Ok(count @ 1..) => {
                    let read = self.chunk.get(..count).unwrap_or_default();
                    cancelled |= read.contains(&key::CTRL_C);
                }
                _ => break,
            }
        }
        cancelled
    }
}

impl Drop for Keys {
    /// The rest of a paste goes with the keys, so that no shell reads it when the program ends;
    /// Ctrl+C among it still cancels.
    fn drop(&mut self) {
        if self.raw.is_some() && self.drop_rest_of_paste() {
            os::cancel();
        }
        self.chunk.zeroize();
        self.again.zeroize();
    }
}

/// Bytes in memory, read in bursts: the bytes of one follow each other at once, and no byte
/// follows the last of one in time.
#[cfg(any(test, fuzzing))]
struct Bursts {
    bursts: std::collections::VecDeque<Vec<u8>>,
    /// How much of the first burst was read.
    at: usize,
}

#[cfg(any(test, fuzzing))]
impl Bursts {
    /// Copies into `chunk` what is left of the burst being read, or of the next once it is read
    /// whole; 0 when none is left.
    fn read(&mut self, chunk: &mut [u8]) -> usize {
        while self
            .bursts
            .front()
            .is_some_and(|burst| self.at >= burst.len())
        {
            self.bursts.pop_front();
            self.at = 0;
        }
        let rest = self
            .bursts
            .front()
            .and_then(|burst| burst.get(self.at..))
            .unwrap_or_default();
        let count = rest.len().min(chunk.len());
        for (slot, byte) in chunk.iter_mut().zip(rest) {
            *slot = *byte;
        }
        self.at += count;
        count
    }

    /// Whether the burst being read has a byte left.
    fn within(&self) -> bool {
        self.bursts
            .front()
            .is_some_and(|burst| self.at < burst.len())
    }

    /// Whether any burst has a byte left.
    fn has_more(&self) -> bool {
        self.within() || self.bursts.iter().skip(1).any(|burst| !burst.is_empty())
    }
}

/// What followed an ESC that more bytes followed at once.
enum Escape {
    /// A whole sequence: its introducer, its parameter bytes and its final byte.
    Sequence {
        introducer: u8,
        parameters: String,
        last: u8,
    },
    /// A printable character, as Alt with that key sends it: no key of MnemoCode's.
    Alt,
    /// No key's sequence: the bytes to read again as typed, in order.
    None(Vec<u8>),
}

/// Reads what follows an ESC that more bytes followed at once: a key's sequence as ECMA-48 shapes
/// it, [ or O, parameter bytes and one final byte. One that stops short is no key, and its bytes
/// are given back so that each keeps its meaning.
fn read_escape(keys: &mut Keys) -> Result<Escape, Interrupted> {
    let Some(introducer) = keys.next()? else {
        return Ok(Escape::None(Vec::new()));
    };
    if introducer != CSI && introducer != SS3 {
        return Ok(if (0x20..=0x7e).contains(&introducer) {
            Escape::Alt
        } else {
            Escape::None(vec![introducer])
        });
    }
    let mut read = Vec::with_capacity(MAX_KEY_SEQUENCE_BYTES);
    while read.len() < MAX_KEY_SEQUENCE_BYTES {
        if !keys.more_within(ESCAPE_DELAY_MS) {
            break;
        }
        let Some(byte) = keys.next()? else {
            break;
        };
        read.push(byte);
        if (0x40..=0x7e).contains(&byte) {
            read.pop();
            let parameters = String::from_utf8_lossy(&read).into_owned();
            read.zeroize();
            return Ok(Escape::Sequence {
                introducer,
                parameters,
                last: byte,
            });
        }
        if !(0x30..=0x3f).contains(&byte) {
            break;
        }
    }
    Ok(Escape::None(read))
}

/// The keys of a visible answer that move the cursor or delete, read from their escape sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditKey {
    Left,
    Right,
    WordLeft,
    WordRight,
    Home,
    End,
    Delete,
    /// Shift+Tab, which edits nothing: the step before, in the menu's tasks.
    Previous,
    Other,
}

/// The final byte of Shift+Tab's sequence, ESC [ Z.
const BACK_TAB: u8 = b'Z';

/// Which editing key sent the sequence of `introducer`, `parameters` and `last`.
pub(crate) fn edit_key_of(introducer: u8, parameters: &str, last: u8) -> EditKey {
    if introducer == SS3 {
        return match last {
            key::ARROW_RIGHT => EditKey::Right,
            key::ARROW_LEFT => EditKey::Left,
            key::HOME => EditKey::Home,
            key::END => EditKey::End,
            _ => EditKey::Other,
        };
    }
    if last == BACK_TAB && parameters.is_empty() {
        return EditKey::Previous;
    }
    let mut parts = parameters.split(';');
    let code = parts.next().unwrap_or_default();
    // The xterm modifier numbers of Alt and Ctrl, as in ESC [ 1 ; 5 D for Ctrl+Left.
    let word = parts
        .next()
        .is_some_and(|modifier| modifier == "3" || modifier == "5");
    match last {
        key::ARROW_RIGHT if word => EditKey::WordRight,
        key::ARROW_RIGHT => EditKey::Right,
        key::ARROW_LEFT if word => EditKey::WordLeft,
        key::ARROW_LEFT => EditKey::Left,
        key::HOME => EditKey::Home,
        key::END => EditKey::End,
        key::SEQUENCE_TILDE => match code {
            "1" | "7" => EditKey::Home,
            "4" | "8" => EditKey::End,
            "3" => EditKey::Delete,
            _ => EditKey::Other,
        },
        _ => EditKey::Other,
    }
}

/// The edit key of an escape sequence typed in an answer, or the bytes to read again.
pub(crate) fn edit_after_escape(keys: &mut Keys) -> Result<Option<EditKey>, Interrupted> {
    match read_escape(keys)? {
        Escape::Sequence {
            introducer,
            parameters,
            last,
        } => Ok(Some(edit_key_of(introducer, &parameters, last))),
        Escape::Alt => Ok(None),
        Escape::None(mut again) => {
            keys.give_back(&mut again);
            Ok(None)
        }
    }
}

/// Whether `byte`, read `since_ignored` ms after an ignored Escape, may start the rest of its
/// sequence.
pub(crate) fn may_be_late_sequence(byte: u8, since_ignored: Option<u32>) -> bool {
    (byte == CSI || byte == SS3) && since_ignored.is_some_and(|ms| ms <= LATE_SEQUENCE_MS)
}

/// Reads the bytes after `introducer`, a [ or O typed soon after an ignored Escape: a key's whole
/// sequence, which nothing follows at once, gives the key; anything else gives back the bytes read
/// after the introducer, to be read as typed.
pub(crate) fn read_late_sequence(
    keys: &mut Keys,
    introducer: u8,
) -> Result<Result<EditKey, Vec<u8>>, Interrupted> {
    let finals: &[u8] = if introducer == CSI {
        b"ABCDEFGHPQRSZ~"
    } else {
        b"ABCDFHPQRS"
    };
    let mut rest = Vec::with_capacity(MAX_KEY_SEQUENCE_BYTES);
    while rest.len() < MAX_KEY_SEQUENCE_BYTES && keys.more_within(PASTE_GAP_MS) {
        let Some(byte) = keys.next()? else {
            break;
        };
        rest.push(byte);
        if finals.contains(&byte) {
            if keys.more_within(PASTE_GAP_MS) {
                break;
            }
            rest.pop();
            let parameters = String::from_utf8_lossy(&rest).into_owned();
            rest.zeroize();
            return Ok(Ok(edit_key_of(introducer, &parameters, byte)));
        }
        if introducer != CSI || !(0x30..=0x3f).contains(&byte) {
            break;
        }
    }
    Ok(Err(rest))
}

/// A key as the questions read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Enter,
    /// Escape, q, Q, Ctrl+D or the end of the input: back.
    Back,
    /// Shift+Tab: the step before, in the menu's tasks.
    Previous,
    /// Ctrl+C.
    Cancel,
    Digit(u8),
    /// A letter, in lower case, that a list entry may take as its key (q is Back).
    Letter(u8),
    /// The space bar, which ticks an entry of a checklist.
    Space,
    Other,
}

/// Reads one key: the arrows, Page Up and Down, Home and End however a terminal sends them, Enter,
/// a digit or a letter, Escape alone (and q, Q, Ctrl+D or the end of the input) back, Ctrl+C
/// cancel. Every other key's sequence is read to its end and ignored; bytes after an ESC that are
/// no key's sequence are read again as keys.
pub(crate) fn read_key(keys: &mut Keys) -> Result<Key, Interrupted> {
    let Some(byte) = keys.next()? else {
        return Ok(Key::Back);
    };
    Ok(match byte {
        key::CTRL_C => Key::Cancel,
        key::CARRIAGE_RETURN | key::LINE_FEED => Key::Enter,
        b'0'..=b'9' => Key::Digit(byte - b'0'),
        b'q' | b'Q' | key::CTRL_D if !keys.only_escape => Key::Back,
        b'a'..=b'z' | b'A'..=b'Z' => Key::Letter(byte.to_ascii_lowercase()),
        b' ' => Key::Space,
        key::ESCAPE => escape_key(keys)?,
        _ => Key::Other,
    })
}

// Questions and busy work share the same lone-Escape timing and sequence parser.
fn escape_key(keys: &mut Keys) -> Result<Key, Interrupted> {
    if !keys.more_within(ESCAPE_DELAY_MS) {
        return Ok(Key::Back);
    }
    Ok(match read_escape(keys)? {
        Escape::None(mut again) => {
            keys.give_back(&mut again);
            Key::Other
        }
        Escape::Alt => Key::Other,
        Escape::Sequence {
            introducer,
            parameters,
            last,
        } => sequence_key(introducer, &parameters, last),
    })
}

/// The key of a whole escape sequence, for read_key.
fn sequence_key(introducer: u8, parameters: &str, last: u8) -> Key {
    if last == key::SEQUENCE_TILDE {
        match parameters {
            "5" => return Key::PageUp,
            "6" => return Key::PageDown,
            _ => {}
        }
    }
    match edit_key_of(introducer, parameters, last) {
        EditKey::Home => return Key::Home,
        EditKey::End => return Key::End,
        EditKey::Previous => return Key::Previous,
        _ => {}
    }
    // Only an arrow key without parameters counts.
    if !parameters.is_empty() {
        return Key::Other;
    }
    match last {
        key::ARROW_UP => Key::Up,
        key::ARROW_DOWN => Key::Down,
        _ => Key::Other,
    }
}

/// Decodes `data` as key sequences, apart at each 0: an introducer's choice, the parameters and the
/// last byte. Nothing may panic, whatever the bytes (the fuzz target `keys`, and the test below).
#[cfg(any(test, fuzzing))]
pub(super) fn decode_any(data: &[u8]) {
    for sequence in data.split(|&byte| byte == 0) {
        let [first, middle @ .., last] = sequence else {
            continue;
        };
        let introducer = [CSI, SS3, b'x'][usize::from(*first % 3)];
        let parameters: String = middle.iter().copied().map(char::from).collect();
        let _edit = edit_key_of(introducer, &parameters, *last);
        let _key = sequence_key(introducer, &parameters, *last);
        let _late = may_be_late_sequence(*last, Some(u32::from(*first)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_keys_are_read_as_terminals_send_them() {
        assert_eq!(edit_key_of(CSI, "1;5", key::ARROW_LEFT), EditKey::WordLeft);
        assert_eq!(edit_key_of(CSI, "", key::ARROW_RIGHT), EditKey::Right);
        assert_eq!(edit_key_of(CSI, "3", key::SEQUENCE_TILDE), EditKey::Delete);
        assert_eq!(edit_key_of(CSI, "7", key::SEQUENCE_TILDE), EditKey::Home);
        assert_eq!(edit_key_of(SS3, "", key::END), EditKey::End);
        assert_eq!(sequence_key(CSI, "5", key::SEQUENCE_TILDE), Key::PageUp);
        assert_eq!(sequence_key(CSI, "1;5", key::ARROW_UP), Key::Other);
        assert_eq!(sequence_key(SS3, "", key::ARROW_DOWN), Key::Down);
    }

    // The fuzz target `keys` runs the same decoding; random parameters and last bytes take it on
    // every test run too.
    #[test]
    fn any_sequence_decodes_to_a_key_without_a_panic() {
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut data = Vec::new();
        for _ in 0..200_000 {
            // The introducer's choice, parameters as a terminal sends them, and any last byte.
            data.clear();
            data.push(next() as u8);
            let length = (next() % 12) as usize;
            data.extend((0..length).map(|_| b"0123456789;:<=>?x\x7f"[(next() % 18) as usize]));
            data.push(next() as u8);
            decode_any(&data);
        }
    }

    #[test]
    fn keys_from_memory_pause_after_each_burst() {
        let mut keys = Keys::of_bursts(vec![b"\x1b[A".to_vec(), b"\x1b".to_vec(), b"[Bq".to_vec()]);
        assert_eq!(read_key(&mut keys).ok(), Some(Key::Up));
        // An Escape that nothing follows at once goes back; the bytes after the pause are keys.
        assert_eq!(read_key(&mut keys).ok(), Some(Key::Back));
        assert_eq!(read_key(&mut keys).ok(), Some(Key::Other));
        assert_eq!(read_key(&mut keys).ok(), Some(Key::Letter(b'b')));
        assert!(keys.has_more());
        assert_eq!(read_key(&mut keys).ok(), Some(Key::Back));
        assert!(!keys.has_more());
    }

    #[test]
    fn a_late_sequence_starts_only_with_its_introducer_soon_after() {
        assert!(may_be_late_sequence(b'[', Some(10)));
        assert!(!may_be_late_sequence(b'[', Some(2000)));
        assert!(!may_be_late_sequence(b'x', Some(10)));
        assert!(!may_be_late_sequence(b'O', None));
    }
}
