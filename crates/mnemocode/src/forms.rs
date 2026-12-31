//! The forms codes are written in (MnemoCode TS 0.1.0's `core/encoded-form.ts`,
//! CAP-PHRASE-FORMATS-FORM-*): English words (1), word numbers (2), Unicode codes (3), colours (4)
//! and Color Unicode (5). Every form is written from the word indexes alone, so that no two forms
//! of one result can disagree, and read back by its own reader, whose refusals name the place of a
//! code, never the code.

pub mod colors;
pub mod detection;
pub mod hints;

use std::fmt;
use std::fmt::Write as _;

use zeroize::Zeroizing;

use crate::bip39::phrase::{
    PhraseError, canonical_words, english_tokens, unicode_indexes_of, word_index_of_number,
};
use crate::bip39::sizes::{SizesError, check_word_count, check_word_indexes};
use crate::bip39::table::{english, index_of_english, index_of_unicode, unicode_code};
use crate::refusal::Refusal;
use crate::secret::{SecretText, SecretVec};
use crate::text::codes::{UNICODE_CODE_DIGITS, code_tokens, compact_code, elements_fit, hex_units};
use crate::text::pieces::text_pieces;
use colors::{
    COLOR_UNICODE_POINTS_PER_COLOR, ColorsError, RGB_HEX_DIGITS, color_count, color_symbols_of,
    colors_to_indexes, colors_to_unicode, indexes_to_colors, is_color_unicode_symbol, parse_colors,
    typed_places_of_colors, unicode_to_colors,
};

/// A form of codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Form {
    /// English words: the phrase itself.
    English,
    /// Word numbers, from 1 through 2,048.
    Indexes,
    /// Unicode codes of the Traditional Chinese words.
    Unicode,
    /// Colours as Color Unicode.
    ColorsUnicode,
    /// Colours #RRGGBB.
    Colors,
}

/// Why codes could not be read or written in a form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormError {
    /// A value that names no form.
    Unsupported,
    /// Words or numbers that are no phrase.
    Phrase(PhraseError),
    /// Colours that are no phrase.
    Colors(ColorsError),
    /// Indexes that are no phrase.
    Sizes(SizesError),
    /// Joined codes that are no whole number of codes.
    Pieces(crate::text::pieces::PiecesError),
}

impl fmt::Display for FormError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => f.write_str("Unsupported encoded format."),
            Self::Phrase(error) => error.fmt(f),
            Self::Colors(error) => error.fmt(f),
            Self::Sizes(error) => error.fmt(f),
            Self::Pieces(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for FormError {}

impl Refusal for FormError {
    fn code(&self) -> &'static str {
        match self {
            Self::Unsupported => "core.encoded-form.unsupported-encoded-format",
            Self::Phrase(error) => error.code(),
            Self::Colors(error) => error.code(),
            Self::Sizes(error) => error.code(),
            Self::Pieces(error) => error.code(),
        }
    }

    fn kind(&self) -> crate::refusal::RefusalKind {
        match self {
            Self::Pieces(error) => error.kind(),
            _ => crate::refusal::RefusalKind::Error,
        }
    }
}

impl From<PhraseError> for FormError {
    fn from(error: PhraseError) -> Self {
        Self::Phrase(error)
    }
}

impl From<ColorsError> for FormError {
    fn from(error: ColorsError) -> Self {
        Self::Colors(error)
    }
}

impl From<SizesError> for FormError {
    fn from(error: SizesError) -> Self {
        Self::Sizes(error)
    }
}

/// The order in which the forms are guessed from typed text: the most telling characters first,
/// English words last, which every other text is taken for. A Private Use symbol says more than a
/// #, which separates Color Unicode symbols too, and colors never read text that holds one.
const LIKELY_ORDER: [Form; 5] = [
    Form::ColorsUnicode,
    Form::Colors,
    Form::Indexes,
    Form::Unicode,
    Form::English,
];

/// Refuses indexes that are no phrase.
fn phrase_indexes(indexes: &[u16]) -> Result<(), FormError> {
    check_word_count(indexes.len())?;
    check_word_indexes(indexes)?;
    Ok(())
}

impl Form {
    /// Every form, by its number 1 through 5.
    pub const ALL: [Self; 5] = [
        Self::English,
        Self::Indexes,
        Self::Unicode,
        Self::ColorsUnicode,
        Self::Colors,
    ];

    /// The record's and the command line's name of the form.
    pub const fn name(self) -> &'static str {
        match self {
            Self::English => "english",
            Self::Indexes => "indexes",
            Self::Unicode => "unicode",
            Self::ColorsUnicode => "colors-unicode",
            Self::Colors => "colors",
        }
    }

    /// The form of `name`; refused for any other value.
    pub fn named(name: &str) -> Result<Self, FormError> {
        Self::ALL
            .into_iter()
            .find(|form| form.name() == name)
            .ok_or(FormError::Unsupported)
    }

    /// The form typed text most likely is, judged by its characters.
    pub fn likely(text: &str) -> Self {
        LIKELY_ORDER
            .into_iter()
            .find(|form| form.looks(text))
            .unwrap_or(Self::English)
    }

    /// The form that text which fits no form as a whole was most likely written in, for its refusal:
    /// word numbers or Unicode codes where most of its elements are such codes, or where it is
    /// hexadecimal digits run together; otherwise [`Self::likely`].
    pub(crate) fn nearest(text: &str) -> Self {
        let tokens = Zeroizing::new(code_tokens(text));
        // An unread element says nothing of the form.
        let read = |token: &&String| token.as_str() != "?";
        let most = |fits: &dyn Fn(&str) -> bool| {
            let fitting = tokens.iter().filter(read).filter(|token| fits(token));
            2 * fitting.count() > tokens.iter().filter(read).count()
        };
        let joined = |token: &str| {
            token.len() > 2 * UNICODE_CODE_DIGITS
                && token.bytes().any(|byte| byte.is_ascii_digit())
                && token
                    .bytes()
                    .all(|byte| byte == b'?' || byte.is_ascii_hexdigit())
        };
        if most(&|token| word_index_of_number(token).is_ok()) {
            Self::Indexes
        } else if most(&|token| index_of_unicode(token).is_some() || joined(token)) {
            Self::Unicode
        } else {
            Self::likely(text)
        }
    }

    /// The place, from 1, of the first element of `text` that is no code of this form, where most
    /// are: word numbers and Unicode codes written apart, whose readers do not name it.
    pub(crate) fn misread_place(self, text: &str) -> Option<usize> {
        let tokens = Zeroizing::new(code_tokens(text));
        let fits = |token: &String| match self {
            // An unread element is no wrong one.
            _ if token == "?" => true,
            Self::Indexes => !matches!(
                word_index_of_number(token),
                Err(PhraseError::NotDecimal | PhraseError::NotWordNumber)
            ),
            // Longer ones are codes run together, which their reader counts out.
            Self::Unicode => token.len() > UNICODE_CODE_DIGITS || index_of_unicode(token).is_some(),
            _ => true,
        };
        let wrong = tokens.iter().filter(|token| !fits(token)).count();
        let first = tokens.iter().position(|token| !fits(token))?;
        (2 * wrong < tokens.len()).then_some(first + 1)
    }

    /// Whether typed text looks like this form, judged by its characters alone.
    fn looks(self, text: &str) -> bool {
        match self {
            Self::English => true,
            Self::Indexes => elements_fit(text, |token| {
                token.bytes().all(|byte| byte.is_ascii_digit())
            }),
            Self::Unicode => elements_fit(text, |token| {
                token
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'A'..=b'F').contains(&byte))
            }),
            Self::ColorsUnicode => text.chars().any(is_color_unicode_symbol),
            Self::Colors => text.contains('#'),
        }
    }

    /// The word indexes of `text`, codes in this form; refused as its reader refuses them.
    pub fn read(self, text: &str) -> Result<Vec<u16>, FormError> {
        // The working copies are wiped where they end, as without the zeroing allocator nothing
        // else wipes them (CORE-24); the indexes returned go to the caller's owner.
        let narrow = |indexes: Vec<usize>| {
            let indexes = Zeroizing::new(indexes);
            indexes
                .iter()
                .map(|&index| u16::try_from(index).unwrap_or(u16::MAX))
                .collect()
        };
        Ok(match self {
            Self::English => {
                let words = Zeroizing::new(canonical_words(text)?);
                // At the room of the words, so that no growth leaves indexes behind.
                let mut indexes = Vec::with_capacity(words.len());
                indexes.extend(words.iter().filter_map(|word| index_of_english(word)));
                narrow(indexes)
            }
            Self::Indexes => {
                let tokens = Zeroizing::new(code_tokens(text));
                let mut indexes = Zeroizing::new(Vec::with_capacity(tokens.len()));
                for token in tokens.iter() {
                    indexes.push(word_index_of_number(token)?);
                }
                narrow(std::mem::take(&mut *indexes))
            }
            Self::Unicode => narrow(unicode_indexes_of(text)?),
            Self::ColorsUnicode => colors_to_indexes(&Zeroizing::new(unicode_to_colors(text)?))?,
            Self::Colors => colors_to_indexes(&Zeroizing::new(parse_colors(text)?))?,
        })
    }

    /// The codes of `indexes` written in this form, in an owner of their own; indexes that are no
    /// phrase are refused.
    pub fn codes(self, indexes: &[u16]) -> Result<SecretText, FormError> {
        phrase_indexes(indexes)?;
        // Written into one wiped buffer of its room at once: the parts of a join, the words of a
        // list and the copies a growing string leaves behind would stay on the heap unwiped where
        // the zeroing allocator is not in use (CORE-24).
        let mut codes = Zeroizing::new(String::new());
        let push_apart = |codes: &mut String, code: &str| {
            if !codes.is_empty() {
                codes.push(' ');
            }
            codes.push_str(code);
        };
        match self {
            Self::English => {
                let words = indexes.iter().map(|&index| english()[usize::from(index)]);
                codes.reserve(words.clone().map(|word| word.len() + 1).sum());
                for word in words {
                    push_apart(&mut codes, word);
                }
            }
            Self::Indexes => {
                // A word's number is four digits at most, written straight into the buffer.
                codes.reserve(5 * indexes.len());
                for &index in indexes {
                    push_apart(&mut codes, "");
                    let _infallible = write!(codes, "{}", u32::from(index) + 1);
                }
            }
            Self::Unicode => {
                codes.reserve(4 * indexes.len());
                for &index in indexes {
                    codes.push_str(&Zeroizing::new(unicode_code(usize::from(index))));
                }
            }
            Self::ColorsUnicode => {
                let colors = Zeroizing::new(indexes_to_colors(indexes)?);
                *codes = colors_to_unicode(&colors)?;
            }
            Self::Colors => {
                let colors = Zeroizing::new(indexes_to_colors(indexes)?);
                codes.reserve(colors.iter().map(|color| color.len() + 1).sum());
                for color in colors.iter() {
                    push_apart(&mut codes, color);
                }
            }
        }
        Ok(SecretText::copy_of("codes", &codes))
    }

    /// The codes of `indexes`, one a word, apart in this form: those of a backup with repair words,
    /// which make no phrase. `None` for the forms in colours, whose codes are no words, and for an
    /// index the list does not have.
    pub fn word_codes(self, indexes: &[u16]) -> Option<SecretText> {
        if indexes
            .iter()
            .any(|index| usize::from(*index) >= english().len())
        {
            return None;
        }
        let word = |index: u16| {
            english()
                .get(usize::from(index))
                .copied()
                .unwrap_or_default()
        };
        let codes: zeroize::Zeroizing<Vec<String>> = zeroize::Zeroizing::new(match self {
            Self::English => indexes
                .iter()
                .map(|&index| word(index).to_owned())
                .collect(),
            Self::Indexes => indexes
                .iter()
                .map(|&index| (u32::from(index) + 1).to_string())
                .collect(),
            Self::Unicode => indexes
                .iter()
                .map(|&index| unicode_code(usize::from(index)))
                .collect(),
            Self::ColorsUnicode | Self::Colors => return None,
        });
        let joined = zeroize::Zeroizing::new(codes.join(" "));
        Some(SecretText::copy_of("codes", &joined))
    }

    /// The codes of `text` place by place, one a word, `None` for a `?` written in place of a code
    /// that cannot be read: the codes of a backup with repair words. Unicode codes may be run
    /// together, a `?` standing for a whole code. Refused for the forms in colours and for a code
    /// that is no word, named by its place.
    pub fn places(self, text: &str) -> Result<SecretVec<Option<u16>>, FormError> {
        // Split as the form's other readers split it; the working copies are wiped.
        let tokens: zeroize::Zeroizing<Vec<String>> = zeroize::Zeroizing::new(match self {
            Self::English => english_tokens(text),
            Self::Indexes => code_tokens(text),
            Self::Unicode => unicode_places(text)?,
            Self::ColorsUnicode | Self::Colors => return Err(FormError::Unsupported),
        });
        let mut places = SecretVec::with_capacity(tokens.len());
        for (place, token) in tokens.iter().enumerate() {
            let index = if token == "?" {
                None
            } else {
                let index = match self {
                    Self::English => {
                        index_of_english(token).ok_or(PhraseError::UnknownWord(place + 1))
                    }
                    Self::Indexes => word_index_of_number(token),
                    _ => index_of_unicode(token).ok_or(PhraseError::UnicodeNotWord(place + 1)),
                }
                .map_err(FormError::Phrase)?;
                Some(u16::try_from(index).unwrap_or(u16::MAX))
            };
            // Room for every place was taken above.
            let _kept = places.push(index);
        }
        Ok(places)
    }

    /// The form of one code a word that reads all of `text`, with `?` for codes that cannot be read:
    /// none where no such form reads it, or where every code is a `?`. Word numbers stop at 2048 and
    /// the Unicode codes of the Chinese list start at 4E00, so no two forms read the same codes.
    pub fn of_places(text: &str) -> Option<Self> {
        let mut fitting = [Self::English, Self::Indexes, Self::Unicode]
            .into_iter()
            .filter(|form| form.places(text).is_ok());
        let first = fitting.next()?;
        fitting.next().is_none().then_some(first)
    }

    /// What a place of a phrase is called in a message: a code where each code is a word, a word
    /// where the codes are colours.
    pub const fn place_name(self) -> &'static str {
        match self {
            Self::ColorsUnicode | Self::Colors => "Word",
            _ => "Code",
        }
    }

    /// How many elements a phrase of `words` words has in this form: one a word, or a colour.
    pub fn element_count(self, words: usize) -> usize {
        match self {
            Self::ColorsUnicode | Self::Colors => color_count(words),
            _ => words,
        }
    }

    /// The elements of a phrase of `words` words at the start of `text`, as text of this form: those
    /// of a backup printed on cards, before the decoys; text this form cannot split is given back.
    pub fn leading_codes(self, text: &str, words: usize) -> String {
        let count = self.element_count(words);
        let leading = match self {
            Self::English => Some(first_codes(english_tokens(text), count, "")),
            Self::Indexes => Some(first_codes(code_tokens(text), count, "")),
            Self::Unicode => hex_units(text, UNICODE_CODE_DIGITS, false)
                .map(|units| first_codes(units, count, "")),
            Self::ColorsUnicode => {
                let points = count * COLOR_UNICODE_POINTS_PER_COLOR;
                match color_symbols_of(text) {
                    Some(symbols) => {
                        let symbols = Zeroizing::new(symbols);
                        let mut leading = String::with_capacity(4 * points.min(symbols.len()));
                        leading.extend(symbols.iter().take(points));
                        Some(leading)
                    }
                    None => hex_units(text, UNICODE_CODE_DIGITS, false)
                        .map(|units| first_codes(units, points, "")),
                }
            }
            Self::Colors => {
                hex_units(text, RGB_HEX_DIGITS, false).map(|units| first_codes(units, count, "#"))
            }
        };
        leading.unwrap_or_else(|| text.to_owned())
    }

    /// The codes of `indexes` one by one, to compare and count: colors as they are written, others
    /// as the index from 0.
    pub fn elements(self, indexes: &[u16]) -> Result<Vec<String>, FormError> {
        phrase_indexes(indexes)?;
        Ok(match self {
            Self::ColorsUnicode => {
                let colors = Zeroizing::new(indexes_to_colors(indexes)?);
                let codes = Zeroizing::new(colors_to_unicode(&colors)?);
                owned(text_pieces(&codes, UNICODE_CODE_DIGITS).map_err(FormError::Pieces)?)
            }
            Self::Colors => indexes_to_colors(indexes)?,
            _ => indexes.iter().map(ToString::to_string).collect(),
        })
    }

    /// For each of the `count` codes of `text`, its place among the codes as typed: colours may be
    /// typed in any order; other forms take their codes in the order typed.
    pub fn typed_places(self, text: &str, count: usize) -> Result<Vec<usize>, FormError> {
        Ok(match self {
            Self::Colors => typed_places_of_colors(&Zeroizing::new(parse_colors(text)?))?,
            Self::ColorsUnicode => {
                typed_places_of_colors(&Zeroizing::new(unicode_to_colors(text)?))?
                    .into_iter()
                    .flat_map(|color| {
                        (0..COLOR_UNICODE_POINTS_PER_COLOR)
                            .map(move |point| color * COLOR_UNICODE_POINTS_PER_COLOR + point)
                    })
                    .collect()
            }
            _ => (0..count).collect(),
        })
    }

    /// What one code is called in a message.
    pub const fn one(self) -> &'static str {
        match self {
            Self::English => "word",
            Self::Indexes => "word number",
            _ => "code",
        }
    }

    /// What the codes are called in a message about their count.
    pub const fn unit(self) -> &'static str {
        match self {
            Self::English => "words",
            Self::Indexes => "word numbers",
            _ => "codes",
        }
    }

    /// The codes of joined text one by one, where the form writes them joined; none for a form
    /// whose codes are apart already. Joined text that is no whole number of codes is refused.
    pub fn apart_codes(self, text: &str) -> Result<Option<Vec<String>>, FormError> {
        match self {
            Self::Unicode | Self::ColorsUnicode => {
                text_pieces(&Zeroizing::new(compact_code(text)), UNICODE_CODE_DIGITS)
                    .map(|pieces| Some(owned(pieces)))
                    .map_err(FormError::Pieces)
            }
            _ => Ok(None),
        }
    }

    /// Whether its codes are colours, which the terminal shows as coloured cards.
    pub const fn written_in_colors(self) -> bool {
        matches!(self, Self::ColorsUnicode | Self::Colors)
    }

    /// Whether its codes are the English words of the phrase they are written from.
    pub const fn written_in_words(self) -> bool {
        matches!(self, Self::English)
    }

    /// Whether a phrase in it is always masked: words are the phrase itself, and anyone with the
    /// BIP39 list reads word numbers.
    pub const fn always_masked(self) -> bool {
        matches!(self, Self::English | Self::Indexes)
    }

    /// Whether it prints on colour cards.
    pub const fn has_cards(self) -> bool {
        !matches!(self, Self::English | Self::Indexes)
    }
}

/// Unicode codes of four hexadecimal digits, apart or run together, split by the separators of
/// every reader of codes, and `?` for a whole code that cannot be read; a code with ? among its
/// digits is refused. No codes at all are none.
fn unicode_places(text: &str) -> Result<Vec<String>, FormError> {
    if Zeroizing::new(code_tokens(text)).is_empty() {
        return Ok(Vec::new());
    }
    let mut units = Zeroizing::new(
        hex_units(text, UNICODE_CODE_DIGITS, true)
            .ok_or(FormError::Phrase(PhraseError::UnicodeCodes))?,
    );
    if units.iter().any(|unit| unit != "?" && unit.contains('?')) {
        return Err(FormError::Phrase(PhraseError::UnicodeCodes));
    }
    Ok(std::mem::take(&mut *units))
}

fn owned(pieces: Vec<&str>) -> Vec<String> {
    pieces.into_iter().map(str::to_owned).collect()
}

/// The first `count` of `units`, each after `mark`, apart: made at its exact room, as the tokens are
/// wiped and no growth leaves a copy of the codes behind (CORE-24).
fn first_codes(units: Vec<String>, count: usize, mark: &str) -> String {
    let units = Zeroizing::new(units);
    let taken = &units[..count.min(units.len())];
    let room = taken
        .iter()
        .map(|unit| mark.len() + unit.len() + 1)
        .sum::<usize>();
    let mut codes = String::with_capacity(room);
    for unit in taken {
        if !codes.is_empty() {
            codes.push(' ');
        }
        codes.push_str(mark);
        codes.push_str(unit);
    }
    codes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The places of Unicode codes split at the separators every reader of codes takes, commas,
    /// semicolons and ECMAScript's white space, and refuse what the plain reader refuses, such as
    /// U+0085; a ? stands for a whole code, and one among a code's digits is refused.
    #[test]
    fn unicode_places_split_as_the_plain_reader_does() {
        for text in [
            "7684,5728",
            "7684;5728",
            "7684 5728",
            "7684\u{3000}5728",
            "76845728",
        ] {
            let read = Form::Unicode.read(text).expect(text);
            let places = Form::Unicode.places(text).expect(text);
            let read: Vec<Option<u16>> = read.into_iter().map(Some).collect();
            assert_eq!(&*places, read.as_slice(), "{text}");
        }
        for text in ["7684\u{85}5728", "7684\u{a0}x5728", "768 4 5728x"] {
            assert!(Form::Unicode.read(text).is_err(), "{text}");
            assert!(Form::Unicode.places(text).is_err(), "{text}");
        }
        let marked = Form::Unicode.places("7684, ?; 5728").unwrap();
        assert_eq!(marked.len(), 3);
        assert_eq!(marked[1], None);
        assert_eq!(&*Form::Unicode.places("7684 ???? 5728").unwrap(), &*marked);
        assert!(Form::Unicode.places("76?4 5728").is_err());
        assert!(Form::Unicode.places(" ,; ").unwrap().is_empty());
    }

    #[test]
    fn codes_with_unreadable_places_name_their_one_form() {
        assert_eq!(Form::of_places("7684 ? 5728"), Some(Form::Unicode));
        assert_eq!(Form::of_places("1 ? 2048"), Some(Form::Indexes));
        assert_eq!(Form::of_places("abandon ? about"), Some(Form::English));
        assert_eq!(Form::of_places("? ?"), None);
        assert_eq!(Form::of_places("#1EAB91"), None);
        assert_eq!(
            &*Form::Unicode.places("7684?5728").unwrap(),
            &[Some(0), None, Some(3)]
        );
        // Lower-case codes, and an index the list does not have, which writes nothing.
        assert_eq!(
            &*Form::Unicode.places("7684 4e00").unwrap(),
            &[Some(0), Some(1)]
        );
        assert_eq!(Form::English.word_codes(&[0, 2048]), None);
    }

    /// Text that fits no form is refused in the form that more than half of its codes are in, an
    /// unread one left out, and by the place of its first wrong code where fewer than half are wrong.
    #[test]
    fn mistyped_codes_are_told_by_the_form_and_the_place() {
        for (text, form) in [
            ("1 2 x", Form::Indexes),
            ("1 x", Form::English),
            ("? ? ? 1 2 x", Form::Indexes),
            ("7684 5728 x", Form::Unicode),
            ("7684 x", Form::English),
            // Codes run together, one of a digit short or with an unread one, in either case.
            ("4e004e03????", Form::Unicode),
            ("4e004e034", Form::Unicode),
            // No more digits than two codes have, and letters alone, may be a word.
            ("4e004e0?", Form::English),
            ("deadbeef????", Form::English),
        ] {
            assert_eq!(Form::nearest(text), form, "{text}");
        }
        for (form, text, place) in [
            (Form::Indexes, "1 ? x 2 3", Some(3)),
            (Form::Indexes, "1 2 0 x 4", Some(3)),
            (Form::Indexes, "1 x", None),
            (Form::Indexes, "1 x 2 y", None),
            (Form::Unicode, "7684 5728 zzzz", Some(3)),
            (Form::Unicode, "7684 5728 zzzzz", None),
            (Form::Unicode, "7684 5728", None),
            (Form::Colors, "#000064 x #000064", None),
        ] {
            assert_eq!(form.misread_place(text), place, "{text}");
        }
    }

    /// Colors may be typed in any order, and each code is told where it was typed; the codes of other
    /// forms stand where they are typed.
    #[test]
    fn colors_typed_in_another_order_are_told_where_they_stand() {
        let indexes: Vec<u16> = (0..12).map(|word| word * 100).collect();
        let reversed = |text: &str, colors: usize| {
            let codes: Vec<char> = text.chars().filter(|code| !code.is_whitespace()).collect();
            let each = codes.len() / colors;
            let parts: Vec<String> = codes
                .chunks(each)
                .map(|part| part.iter().collect())
                .collect();
            parts.into_iter().rev().collect::<Vec<_>>().join(" ")
        };
        let colors = Form::Colors.elements(&indexes).unwrap();
        let count = colors.len();
        let text = reversed(&Form::Colors.codes(&indexes).unwrap(), count);
        let expected: Vec<usize> = (0..count).rev().collect();
        assert_eq!(Form::Colors.typed_places(&text, count), Ok(expected));
        // Two codes a color, which keep their order.
        let points = Form::ColorsUnicode.elements(&indexes).unwrap();
        assert_eq!(points.len(), 2 * count);
        let text = reversed(&Form::ColorsUnicode.codes(&indexes).unwrap(), count);
        let expected: Vec<usize> = (0..count)
            .rev()
            .flat_map(|color| [2 * color, 2 * color + 1])
            .collect();
        assert_eq!(
            Form::ColorsUnicode.typed_places(&text, points.len()),
            Ok(expected)
        );
        assert_eq!(Form::Indexes.typed_places("3 1", 2), Ok(vec![0, 1]));
    }

    #[test]
    fn symbols_with_a_hash_before_them_are_guessed_as_color_unicode() {
        assert_eq!(
            Form::likely("#\u{e000}\u{e000} #\u{e000}\u{e001}"),
            Form::ColorsUnicode
        );
        assert_eq!(Form::likely("#01AB63 #000000"), Form::Colors);
    }

    #[test]
    fn every_form_reads_back_what_it_writes() {
        let indexes: Vec<u16> = (0..12).map(|word| word * 100).collect();
        for form in Form::ALL {
            let text = form.codes(&indexes).unwrap();
            assert_eq!(form.read(&text).unwrap(), indexes, "{}", form.name());
        }
        assert_eq!(Form::named("pdf"), Err(FormError::Unsupported));
        assert_eq!(Form::likely("#000064"), Form::Colors);
        assert_eq!(Form::likely("12 15"), Form::Indexes);
        assert_eq!(Form::likely("abandon"), Form::English);
    }
}
