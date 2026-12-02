//! A result as JSON (MnemoCode TS 0.1.0's `formatEncoded` with `json`,
//! CAP-PHRASE-FORMATS-JSON-OUTPUT): the dates, the shifts and the codes in English words, word
//! numbers and Unicode codes, every form written from the indexes, as `JSON.stringify` with an
//! indent of two writes it. Every value is ASCII digits, letters, hyphens or spaces, which JSON
//! takes without escapes, so no JSON writer is needed.

use std::fmt;

use zeroize::Zeroizing;

use crate::forms::{Form, FormError};
use crate::modes::seedshift::Masked;
use crate::secret::SecretText;

/// Counts what is written, for the room of the text written next.
struct Room(usize);

impl fmt::Write for Room {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.0 += text.len();
        Ok(())
    }
}

/// `items` as a JSON array of one value a line, at the depth of a key of the top object, each
/// written by `item`.
fn array<T>(
    out: &mut impl fmt::Write,
    items: impl IntoIterator<Item = T>,
    item: impl Fn(&mut dyn fmt::Write, T) -> fmt::Result,
) -> fmt::Result {
    let mut items = items.into_iter().peekable();
    if items.peek().is_none() {
        return out.write_str("[]");
    }
    out.write_str("[\n    ")?;
    for (at, value) in items.enumerate() {
        if at > 0 {
            out.write_str(",\n    ")?;
        }
        item(out, value)?;
    }
    out.write_str("\n  ]")
}

/// The JSON of `result` with its codes in `english` and `unicode`, written to `out`.
fn write_json(
    out: &mut impl fmt::Write,
    result: &Masked,
    english: &str,
    unicode: &str,
) -> fmt::Result {
    // Each value is written where it lies, so no list of them is kept (CORE-24).
    out.write_str("{\n  \"algorithm\": \"Seedshift-compatible date shift\",\n  \"dates\": ")?;
    array(out, result.dates.iter(), |out, date| {
        write!(out, "\"{date}\"")
    })?;
    out.write_str(",\n  \"shifts\": ")?;
    array(out, result.shifts.iter(), |out, shift| {
        write!(out, "{shift}")
    })?;
    out.write_str(",\n  \"english\": ")?;
    array(out, english.split(' '), |out, word| {
        write!(out, "\"{word}\"")
    })?;
    out.write_str(",\n  \"indexes\": ")?;
    array(out, result.shifted.as_slice(), |out, &index| {
        write!(out, "{}", u32::from(index) + 1)
    })?;
    write!(out, ",\n  \"unicodeCodePoints\": \"{unicode}\"\n}}")
}

/// The JSON of `result`; refused for indexes that are no phrase, as every form refuses them.
pub fn json(result: &Masked) -> Result<SecretText, FormError> {
    let indexes = result.shifted.as_slice();
    let english = Form::English.codes(indexes)?;
    let unicode = Form::Unicode.codes(indexes)?;
    // Measured, then written into one wiped buffer of that room: the parts of a join and the
    // copies a growing string leaves behind would stay on the heap unwiped where the zeroing
    // allocator is not in use (CORE-24).
    let mut room = Room(0);
    let _infallible = write_json(&mut room, result, english.as_str(), unicode.as_str());
    let mut text = Zeroizing::new(String::with_capacity(room.0));
    let _infallible = write_json(&mut *text, result, english.as_str(), unicode.as_str());
    Ok(SecretText::copy_of("json", &text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bip39::phrase::Phrase;
    use crate::modes::Mode;

    #[test]
    fn json_writes_every_form_from_the_indexes() {
        let phrase = Phrase::parse(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
        )
        .unwrap();
        let direct = Mode::Direct.encode(&phrase, &[]).unwrap();
        let text = json(&direct).unwrap();
        let text = text.as_str();
        assert!(text.starts_with("{\n  \"algorithm\": \"Seedshift-compatible date shift\",\n  \"dates\": [],\n  \"shifts\": [\n    0,\n"));
        assert!(text.ends_with("    \"about\"\n  ],\n  \"indexes\": [\n    1,\n    1,\n    1,\n    1,\n    1,\n    1,\n    1,\n    1,\n    1,\n    1,\n    1,\n    4\n  ],\n  \"unicodeCodePoints\": \"768476847684768476847684768476847684768476845728\"\n}"));
    }

    // The JSON written in one buffer is the JSON the joins wrote, byte for byte, with dates too.
    #[test]
    fn json_with_dates_is_written_as_before() {
        let phrase = Phrase::parse(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
        )
        .unwrap();
        let dates = [
            crate::dates::Date::new(2020, 1, 2).unwrap(),
            crate::dates::Date::new(1999, 12, 31).unwrap(),
        ];
        let shifted = Mode::Seedshift.encode(&phrase, &dates).unwrap();
        assert_eq!(
            json(&shifted).unwrap().as_str(),
            "{\n  \"algorithm\": \"Seedshift-compatible date shift\",\n  \"dates\": [\n    \"31-12-1999\",\n    \"02-01-2020\"\n  ],\n  \"shifts\": [\n    1999,\n    12,\n    31,\n    2020,\n    1,\n    2,\n    1999,\n    12,\n    31,\n    2020,\n    1,\n    2\n  ],\n  \"english\": [\n    \"wheat\",\n    \"account\",\n    \"advance\",\n    \"wish\",\n    \"ability\",\n    \"able\",\n    \"wheat\",\n    \"account\",\n    \"advance\",\n    \"wish\",\n    \"ability\",\n    \"affair\"\n  ],\n  \"indexes\": [\n    2000,\n    13,\n    32,\n    2021,\n    2,\n    3,\n    2000,\n    13,\n    32,\n    2021,\n    2,\n    35\n  ],\n  \"unicodeCodePoints\": \"99C170BA520676BA4E00662F99C170BA520676BA4E006703\"\n}"
        );
    }
}
