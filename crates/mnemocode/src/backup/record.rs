//! The MNC1 record (MnemoCode TS 0.1.0's `record.ts`, CAP-PHRASE-FORMATS-RECORD):
//! `MNC1:<mode>:<form>:<codes>`, which names the mode and the form of the codes it holds; and the
//! MNC2 record of a backup with repair words, `MNC2:<mode>:<form>:<k>+<r>:<codes>`, which names the
//! words and the repair words too (docs/design/architect/adr/0013-repair-words.md). Writing takes
//! a mode and a form value, so an unsupported one cannot be written.

use std::fmt;

use crate::bip39::sizes::is_word_count;
use crate::forms::Form;
use crate::modes::Mode;
use crate::refusal::Refusal;
use crate::repair::Redundancy;
use crate::text::space::{trim, without_byte_order_mark};

/// The version of the record of a backup without repair words.
pub const RECORD_VERSION: u32 = 1;
/// The version of the record of a backup with repair words.
pub const REPAIR_RECORD_VERSION: u32 = 2;

/// The refusals of records, word for word as TS 0.1.0 writes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordError {
    /// A form that names none.
    Format,
    /// Codes that are only white space.
    EmptyPayload,
    /// A header that does not read.
    MalformedHeader,
    /// Another version: a newer one, as the header admits only versions from 1 up.
    Version,
    /// An MNC2 record whose words and repair words do not read as `<k>+<r>`, with a word count a
    /// phrase has and three or six repair words.
    Layout,
    /// An MNC2 record in a mode without repair words: the Original Seedshift's.
    RepairMode,
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Format => "Unsupported MnemoCode record format.",
            Self::EmptyPayload => "A MnemoCode record payload must not be empty.",
            Self::MalformedHeader => "Malformed MnemoCode record header.",
            // The version's digits stay out: they are typed text (CORE-24).
            Self::Version => "Unsupported MnemoCode record version. A newer MnemoCode reads it.",
            Self::Layout => "Malformed repair words in a MnemoCode record: they read as the words and the repair words, such as 12+3, with 12, 15, 18, 21 or 24 words and 3 or 6 repair words.",
            Self::RepairMode => "A MnemoCode record with repair words is written only in the modes direct and seedshift.",
        })
    }
}

impl std::error::Error for RecordError {}

impl Refusal for RecordError {
    fn code(&self) -> &'static str {
        match self {
            Self::Format => "record.unsupported-format",
            Self::EmptyPayload => "record.empty-payload",
            Self::MalformedHeader => "record.malformed-header",
            Self::Version => "record.unsupported-version",
            Self::Layout => "record.repair-layout",
            Self::RepairMode => "record.repair-mode",
        }
    }
}

/// The words and the repair words of a backup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// The words of the seed phrase, k.
    pub words: usize,
    /// The repair words after them, r.
    pub redundancy: Redundancy,
}

impl Layout {
    /// The layout `<k>+<r>` as an MNC2 record writes it: decimal numbers without a sign or leading
    /// zeros, a word count a phrase has and three or six repair words.
    pub fn parse(text: &str) -> Option<Self> {
        let (words, repair) = text.split_once('+')?;
        let number = |digits: &str| {
            let plain = !digits.is_empty()
                && !digits.starts_with('0')
                && digits.bytes().all(|byte| byte.is_ascii_digit());
            plain.then(|| digits.parse::<usize>().ok()).flatten()
        };
        let words = number(words).filter(|words| is_word_count(*words))?;
        let redundancy = Redundancy::of(number(repair)?)?;
        Some(Self { words, redundancy })
    }

    /// The codes of a backup of this layout: the words and the repair words.
    pub const fn codes(self) -> usize {
        self.words + self.redundancy.words()
    }
}

/// A record as it is read: its mode, its form, its words and repair words in MNC2, and its codes.
/// Its Debug shows the mode, form and layout only: the codes are the backup.
#[derive(PartialEq, Eq)]
pub struct Record<'a> {
    /// The mode the codes were written in.
    pub mode: Mode,
    /// The form the codes are written in.
    pub form: Form,
    /// In an MNC2 record, the words and the repair words.
    pub repair: Option<Layout>,
    /// The codes, as written.
    pub payload: &'a str,
}

impl fmt::Debug for Record<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Record")
            .field("mode", &self.mode)
            .field("form", &self.form)
            .field("repair", &self.repair)
            .field("payload", &format_args!("[codes: redacted]"))
            .finish()
    }
}

/// The record of the codes `payload`, trimmed, in `form` and `mode`; refused for codes that are
/// only white space.
pub fn serialize_record(mode: Mode, form: Form, payload: &str) -> Result<String, RecordError> {
    let codes = trim(payload);
    if codes.is_empty() {
        return Err(RecordError::EmptyPayload);
    }
    let header = format!("MNC{RECORD_VERSION}:{}:{}:", mode.id(), form.name());
    Ok(joined(&header, codes))
}

/// The record `header` then `codes`, in a string of their length at once: a growing one would leave
/// copies of the codes behind that nothing wipes (CORE-24).
fn joined(header: &str, codes: &str) -> String {
    let mut record = String::with_capacity(header.len() + codes.len());
    record.push_str(header);
    record.push_str(codes);
    record
}

/// The MNC2 record of the codes `payload`, trimmed, in `form` and `mode`, with the words and repair
/// words of `layout`; refused for codes that are only white space, a mode without repair words, a
/// form in colours and a word count no phrase has, which the reader would refuse.
pub fn serialize_repair_record(
    mode: Mode,
    form: Form,
    layout: Layout,
    payload: &str,
) -> Result<String, RecordError> {
    if !is_word_count(layout.words) {
        return Err(RecordError::Layout);
    }
    if !matches!(mode, Mode::Direct | Mode::Seedshift) {
        return Err(RecordError::RepairMode);
    }
    if form.written_in_colors() {
        return Err(RecordError::Format);
    }
    let codes = trim(payload);
    if codes.is_empty() {
        return Err(RecordError::EmptyPayload);
    }
    let header = format!(
        "MNC{REPAIR_RECORD_VERSION}:{}:{}:{}+{}:",
        mode.id(),
        form.name(),
        layout.words,
        layout.redundancy.words()
    );
    Ok(joined(&header, codes))
}

/// The record that `value` holds, without a byte order mark at its start and white space at its
/// ends; none for text that does not begin with MNC. Refused: a header that does not read
/// (`MNC<version>:<mode>:<form>:<codes>` with a mode that names one), another version, and a form
/// that names none, in this order.
pub fn parse_record(value: &str) -> Result<Option<Record<'_>>, RecordError> {
    let normalized = trim(without_byte_order_mark(value));
    let Some(rest) = normalized.strip_prefix("MNC") else {
        return Ok(None);
    };
    let mut parts = rest.splitn(4, ':');
    let (Some(version), Some(mode), Some(form), Some(payload)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(RecordError::MalformedHeader);
    };
    let name = |text: &str| {
        !text.is_empty()
            && text
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte == b'-')
    };
    let number = !version.starts_with('0')
        && !version.is_empty()
        && version.bytes().all(|byte| byte.is_ascii_digit());
    if !number || !name(mode) || !name(form) || payload.is_empty() {
        return Err(RecordError::MalformedHeader);
    }
    // 0.1.0 named the Original Seedshift with a valid last word apart; its codes tell it now.
    let mode = match mode {
        "seedshift-legacy-valid" => Mode::SeedshiftLegacy,
        named => Mode::named(named).map_err(|_| RecordError::MalformedHeader)?,
    };
    let version = version.parse::<u32>().ok();
    if version == Some(REPAIR_RECORD_VERSION) {
        return repair_record(mode, form, payload).map(Some);
    }
    if version != Some(RECORD_VERSION) {
        return Err(RecordError::Version);
    }
    let form = Form::named(form).map_err(|_| RecordError::Format)?;
    Ok(Some(Record {
        mode,
        form,
        repair: None,
        payload,
    }))
}

/// The rest of an MNC2 record after its mode and form: `<k>+<r>:<codes>`. Refused: a layout that
/// does not read or no codes after it, a mode without repair words, then a form that names none or
/// is written in colours.
fn repair_record<'a>(mode: Mode, form: &str, rest: &'a str) -> Result<Record<'a>, RecordError> {
    let (layout, payload) = rest.split_once(':').ok_or(RecordError::Layout)?;
    let layout = Layout::parse(layout).ok_or(RecordError::Layout)?;
    if payload.is_empty() {
        return Err(RecordError::MalformedHeader);
    }
    if !matches!(mode, Mode::Direct | Mode::Seedshift) {
        return Err(RecordError::RepairMode);
    }
    let form = Form::named(form).map_err(|_| RecordError::Format)?;
    if form.written_in_colors() {
        return Err(RecordError::Format);
    }
    Ok(Record {
        mode,
        form,
        repair: Some(layout),
        payload,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // AUD-007-SEC001: formatting a record for a log never shows its codes.
    #[test]
    fn a_record_hides_its_codes_from_debug() {
        let record = Record {
            mode: Mode::Seedshift,
            form: Form::Unicode,
            repair: None,
            payload: "7684 5512",
        };
        for shown in [format!("{record:?}"), format!("{record:#?}")] {
            assert!(
                !shown.contains("7684") && !shown.contains("5512"),
                "{shown}"
            );
            assert!(
                shown.contains("Seedshift") && shown.contains("Unicode"),
                "{shown}"
            );
        }
    }

    #[test]
    fn a_record_names_its_mode_and_form() {
        let record = serialize_record(Mode::Seedshift, Form::Unicode, " 7684 ").unwrap();
        assert_eq!(record, "MNC1:seedshift:unicode:7684");
        let text = format!("\u{feff}{record}\n");
        let parsed = parse_record(&text).unwrap().unwrap();
        assert_eq!(
            parsed,
            Record {
                mode: Mode::Seedshift,
                form: Form::Unicode,
                repair: None,
                payload: "7684"
            }
        );
        assert_eq!(
            serialize_record(Mode::Direct, Form::Indexes, " \n"),
            Err(RecordError::EmptyPayload)
        );
    }

    #[test]
    fn a_header_is_refused_in_order() {
        assert_eq!(parse_record("abandon"), Ok(None));
        assert_eq!(parse_record(" \u{feff}MNC1:direct:indexes:1"), Ok(None));
        assert_eq!(
            parse_record("MNC1:x:indexes:1"),
            Err(RecordError::MalformedHeader)
        );
        assert_eq!(
            parse_record("MNC01:direct:indexes:1"),
            Err(RecordError::MalformedHeader)
        );
        assert_eq!(
            parse_record("MNC1:direct:indexes:"),
            Err(RecordError::MalformedHeader)
        );
        assert_eq!(parse_record("MNC3:direct:x:1"), Err(RecordError::Version));
        assert_eq!(
            parse_record("MNC99999999999:direct:indexes:1"),
            Err(RecordError::Version)
        );
        assert_eq!(parse_record("MNC1:direct:x:1"), Err(RecordError::Format));
        assert_eq!(
            parse_record("MNC1:direct:indexes:1:2")
                .unwrap()
                .unwrap()
                .payload,
            "1:2"
        );
    }

    #[test]
    fn a_record_with_repair_words_names_its_layout() {
        let layout = Layout {
            words: 12,
            redundancy: Redundancy::Three,
        };
        let record = serialize_repair_record(Mode::Direct, Form::Indexes, layout, " 1 2 ").unwrap();
        assert_eq!(record, "MNC2:direct:indexes:12+3:1 2");
        let parsed = parse_record(&record).unwrap().unwrap();
        assert_eq!(parsed.repair, Some(layout));
        assert_eq!(parsed.payload, "1 2");
        assert_eq!(layout.codes(), 15);
        for (text, refused) in [
            ("MNC2:direct:indexes:12:1", RecordError::Layout),
            ("MNC2:direct:indexes:12+4:1", RecordError::Layout),
            ("MNC2:direct:indexes:13+3:1", RecordError::Layout),
            ("MNC2:direct:indexes:012+3:1", RecordError::Layout),
            ("MNC2:direct:indexes:12+3:", RecordError::MalformedHeader),
            (
                "MNC2:seedshift-legacy:indexes:12+3:1",
                RecordError::RepairMode,
            ),
            ("MNC2:direct:colors:12+3:1", RecordError::Format),
        ] {
            assert_eq!(parse_record(text), Err(refused), "{text}");
        }
        assert_eq!(
            serialize_repair_record(Mode::SeedshiftLegacy, Form::Indexes, layout, "1"),
            Err(RecordError::RepairMode)
        );
        assert_eq!(
            serialize_repair_record(Mode::Direct, Form::Colors, layout, "1"),
            Err(RecordError::Format)
        );
        // AUD-012-API001: the writer refuses what the reader refuses, every word count around those
        // a phrase has.
        for words in 0..=25 {
            let layout = Layout {
                words,
                redundancy: Redundancy::Three,
            };
            let written = serialize_repair_record(Mode::Direct, Form::Indexes, layout, "1");
            assert_eq!(written.is_ok(), is_word_count(words), "{words}");
            if let Ok(record) = written {
                assert_eq!(parse_record(&record).unwrap().unwrap().repair, Some(layout));
            }
        }
    }
}
