//! The codes that a page of cards prints, kept in its file for reading back where a design file
//! keeps its swatches: XMP metadata (ISO 16684-1), in a PDF page's `Metadata` stream, a PNG's
//! `iTXt` chunk and a JPEG's APP1 segment. Each code is a swatch named as its card labels it
//! ("01 7684") in the card's colour; a share's swatch group is named after the reference its cards
//! print; every file of one backup or share has the same document ID. The count of the set is not
//! kept, as no card names it either.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fmt::{self, Write as _};

use mnemocode::secret::{SecretBytes, SecretText};
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

/// The keyword of a PNG `iTXt` chunk that holds XMP.
pub const PNG_KEYWORD: &str = "XML:com.adobe.xmp";
/// The JPEG application segment of XMP, APP1, and what its data starts with.
pub const JPEG_SEGMENT: u8 = 1;
const JPEG_SIGNATURE: &str = "http://ns.adobe.com/xap/1.0/\0";
/// The name of a backup's swatch group, and what a share's starts with before its reference.
const BACKUP_GROUP: &str = "Card colours";
const SHARE_GROUP: &str = "Series ";
const PACKET_START: &str = "<x:xmpmeta";
const PACKET_END: &str = "</x:xmpmeta>";
/// The most codes a page keeps, and the highest number of one: a sheet's cards, the most there are
/// (`sheet::MAX_SHEET_CARDS`, which templates.rs checks it against).
pub(crate) const MOST_PAGE_CODES: usize = 64;
/// The longest code: a colour's six hexadecimal digits.
const LONGEST_CODE: usize = 6;
/// The most codes read from one file: a sheet of every share of the largest set, 16 groups of 16.
pub const MOST_FILE_CODES: usize = 16 * 16 * MOST_PAGE_CODES;

/// The codes a page of cards prints, as its file keeps them.
#[derive(Clone, PartialEq, Eq)]
pub struct Kept {
    /// The same in every file of one backup or share, an `xmpMM:DocumentID`.
    pub document: String,
    /// The reference that a share's cards print; none for a backup.
    pub share: Option<String>,
    /// Each code its page prints, as its card labels it ("01 7684"), and the card's colour.
    pub swatches: Vec<(String, String)>,
}

impl std::fmt::Debug for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Kept(..)")
    }
}

/// The codes wiped when let go, where the zeroing allocator is not in use too (AUD-020-SEC002).
impl Drop for Kept {
    fn drop(&mut self) {
        for (label, colour) in &mut self.swatches {
            label.zeroize();
            colour.zeroize();
        }
    }
}

/// The document ID of a set of cards whose codes, numbered as their cards label them, are
/// `numbered`: the same for every file of the set, another for any other set.
#[must_use]
pub fn document_id(numbered: &[impl AsRef<str>]) -> String {
    let mut hash = Sha256::new();
    for code in numbered {
        hash.update(code.as_ref().as_bytes());
        hash.update(b"\n");
    }
    let digest = hash.finalize();
    let hex: String = digest[..16].iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    });
    format!(
        "xmp.did:{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// The XMP packet of `kept`, as design programs write their swatches.
#[must_use]
pub fn xmp(kept: &Kept) -> SecretText {
    let group = kept.share.as_ref().map_or_else(
        || BACKUP_GROUP.to_owned(),
        |share| format!("{SHARE_GROUP}{share}"),
    );
    let mut text = String::with_capacity(1024 + kept.swatches.len() * 320);
    text.push_str("<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n");
    text.push_str("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n");
    text.push_str("  <rdf:Description rdf:about=\"\" xmlns:xmpMM=\"http://ns.adobe.com/xap/1.0/mm/\" xmlns:xmpTPg=\"http://ns.adobe.com/xap/1.0/t/pg/\" xmlns:xmpG=\"http://ns.adobe.com/xap/1.0/g/\">\n");
    let _ = writeln!(
        text,
        "   <xmpMM:DocumentID>{}</xmpMM:DocumentID>",
        Escaped(&kept.document)
    );
    text.push_str(
        "   <xmpTPg:SwatchGroups>\n    <rdf:Seq>\n     <rdf:li rdf:parseType=\"Resource\">\n",
    );
    let _ = writeln!(
        text,
        "      <xmpG:groupName>{}</xmpG:groupName>\n      <xmpG:groupType>0</xmpG:groupType>\n      <xmpG:Colorants>\n       <rdf:Seq>",
        Escaped(&group)
    );
    for (name, colour) in &kept.swatches {
        let [red, green, blue] = channels(colour);
        let _ = writeln!(
            text,
            "        <rdf:li rdf:parseType=\"Resource\"><xmpG:swatchName>{}</xmpG:swatchName><xmpG:mode>RGB</xmpG:mode><xmpG:type>PROCESS</xmpG:type><xmpG:red>{red}</xmpG:red><xmpG:green>{green}</xmpG:green><xmpG:blue>{blue}</xmpG:blue></rdf:li>",
            Escaped(name)
        );
    }
    text.push_str("       </rdf:Seq>\n      </xmpG:Colorants>\n     </rdf:li>\n    </rdf:Seq>\n   </xmpTPg:SwatchGroups>\n");
    text.push_str("  </rdf:Description>\n </rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>");
    SecretText::take("printed codes", text)
}

/// The data of a PNG `iTXt` chunk of `kept`: its keyword, uncompressed, without a language.
#[must_use]
pub fn png_chunk(kept: &Kept) -> SecretBytes {
    let packet = xmp(kept);
    let mut data = Vec::with_capacity(PNG_KEYWORD.len() + 5 + packet.len());
    data.extend_from_slice(PNG_KEYWORD.as_bytes());
    data.extend_from_slice(&[0, 0, 0, 0, 0]);
    data.extend_from_slice(packet.as_bytes());
    SecretBytes::large("printed codes", data)
}

/// The data of a JPEG APP1 segment of `kept`.
#[must_use]
pub fn jpeg_segment(kept: &Kept) -> SecretBytes {
    let packet = xmp(kept);
    let mut data = Vec::with_capacity(JPEG_SIGNATURE.len() + packet.len());
    data.extend_from_slice(JPEG_SIGNATURE.as_bytes());
    data.extend_from_slice(packet.as_bytes());
    SecretBytes::large("printed codes", data)
}

/// `text` as XML character data, written where it goes: a replaced copy of a code would stay on
/// the heap unwiped where the zeroing allocator is not in use (CORE-24).
struct Escaped<'a>(&'a str);

impl fmt::Display for Escaped<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for character in self.0.chars() {
            match character {
                '&' => f.write_str("&amp;")?,
                '<' => f.write_str("&lt;")?,
                '>' => f.write_str("&gt;")?,
                _ => f.write_char(character)?,
            }
        }
        Ok(())
    }
}

/// The red, green and blue of `#RRGGBB`, black where it is not one.
fn channels(colour: &str) -> [u8; 3] {
    let hex = colour.trim_start_matches('#');
    let channel = |at: usize| {
        hex.get(at..at + 2)
            .and_then(|digits| u8::from_str_radix(digits, 16).ok())
            .unwrap_or(0)
    };
    [channel(0), channel(2), channel(4)]
}

/// The codes of one page of cards read back from its file.
pub struct Page {
    /// The document ID of its set.
    pub document: String,
    /// The reference of its share; none for a backup's cards.
    pub share: Option<String>,
    /// Each code with its number: "7684", or a colour's "000064".
    pub codes: Vec<(usize, SecretText)>,
}

/// The pages of cards that `file`, a PDF, PNG or JPEG of this program's cards, keeps; none for any
/// other file, nor for one that keeps more codes than any export writes.
#[must_use]
pub fn pages_in(file: &[u8]) -> Vec<Page> {
    pages_within(file, MOST_FILE_CODES)
}

/// [`pages_in`] where the file may keep at most `most_codes` codes, as a folder's files share one
/// such bound: none past it, read no further than a page beyond (AUD-012-SEC005).
#[must_use]
pub fn pages_within(file: &[u8], most_codes: usize) -> Vec<Page> {
    pages_bounded(file, most_codes).unwrap_or_default()
}

/// [`pages_within`], none where the file keeps more than `most_codes` codes, told apart from a
/// file of no cards: a search that stops there is not whole (AUD-024-FUN001).
#[must_use]
pub fn pages_bounded(file: &[u8], most_codes: usize) -> Option<Vec<Page>> {
    let mut pages = Vec::new();
    let mut codes = 0;
    let mut from = 0;
    while let Some(start) = find(file, PACKET_START.as_bytes(), from) {
        let Some(end) = find(file, PACKET_END.as_bytes(), start) else {
            break;
        };
        from = end + PACKET_END.len();
        if let Ok(packet) = std::str::from_utf8(&file[start..from])
            && let Some(page) = page_of(packet)
        {
            codes += page.codes.len();
            if codes > most_codes {
                return None;
            }
            pages.push(page);
        }
    }
    Some(pages)
}

/// The page that an XMP `packet` of this program's cards keeps; none for any other packet. The
/// document ID and a share's reference are taken only in the forms this program writes: they are
/// shown in lists and handed to pages, so no other file's text reaches a terminal (CORE-55).
fn page_of(packet: &str) -> Option<Page> {
    let document = element(packet, "xmpMM:DocumentID", 0)?.0;
    if !is_document_id(document) {
        return None;
    }
    let group = element(packet, "xmpG:groupName", 0)?.0;
    let share = match group.strip_prefix(SHARE_GROUP) {
        Some(reference) if is_share_reference(reference) => Some(reference.to_owned()),
        None if group == BACKUP_GROUP => None,
        _ => return None,
    };
    let document = document.to_owned();
    let mut codes = Vec::new();
    let mut from = 0;
    // A page is refused at the first code past what a sheet holds, before it is kept.
    while let Some((name, end)) = element(packet, "xmpG:swatchName", from) {
        from = end;
        let (number, code) = name.split_once(' ')?;
        let number: usize = number.parse().ok()?;
        if codes.len() == MOST_PAGE_CODES
            || !(1..=MOST_PAGE_CODES).contains(&number)
            || !(1..=LONGEST_CODE).contains(&code.len())
            || !code.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return None;
        }
        codes.push((number, SecretText::copy_of("printed codes", code)));
    }
    (!codes.is_empty()).then_some(Page {
        document,
        share,
        codes,
    })
}

/// Whether `text` is a document ID as [`document_id`] writes it: `xmp.did:` and 32 lower-case
/// hexadecimal digits in groups of 8, 4, 4, 4 and 12.
fn is_document_id(text: &str) -> bool {
    let lower_hex = |part: &str| {
        part.bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    };
    text.strip_prefix("xmp.did:").is_some_and(|hex| {
        hex.split('-').map(str::len).eq([8, 4, 4, 4, 12]) && hex.split('-').all(lower_hex)
    })
}

/// Whether `text` is a share's reference as the cards print it (`export::share_reference`): the
/// set's four upper-case hexadecimal digits, then its group and its member, each 1 to 16.
fn is_share_reference(text: &str) -> bool {
    let place = |part: &str| {
        !part.starts_with('0')
            && part.bytes().all(|byte| byte.is_ascii_digit())
            && part
                .parse::<u8>()
                .is_ok_and(|number| (1..=16).contains(&number))
    };
    // Held to the longest reference first, and taken part by part, so that no long text is split
    // whole (AUD-019-SEC002).
    if text.len() > "FFFF-16-16".len() {
        return false;
    }
    let mut parts = text.split('-');
    matches!((parts.next(), parts.next(), parts.next(), parts.next()),
        (Some(set), Some(group), Some(member), None)
        if set.len() == 4
            && set.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'A'..=b'F'))
            && place(group)
            && place(member))
}

/// The text of the first element `name` in `text` from `from`, and where it ends.
fn element<'a>(text: &'a str, name: &str, from: usize) -> Option<(&'a str, usize)> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = text.get(from..)?.find(&open)? + from + open.len();
    let end = text.get(start..)?.find(&close)? + start;
    Some((&text[start..end], end + close.len()))
}

/// Where `needle` first stands in `haystack` from `from`; the PDF reader's search too.
pub(crate) fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    haystack
        .get(from..)?
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|at| from + at)
}

/// Why the codes of cards do not make a backup or a share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrintedError {
    /// No card of this number was given.
    Missing(usize),
    /// Two files print different codes under this number.
    Different(usize),
    /// A line is no numbered code.
    Unreadable,
}

impl std::fmt::Display for PrintedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing(number) => write!(f, "card {number:02} is missing"),
            Self::Different(number) => {
                write!(f, "card {number:02} prints different codes in two files")
            }
            Self::Unreadable => f.write_str("the codes a card file keeps cannot be read"),
        }
    }
}

impl std::error::Error for PrintedError {}

impl mnemocode::refusal::Refusal for PrintedError {
    fn code(&self) -> &'static str {
        match self {
            Self::Missing(_) => "export.printed-codes.missing-card",
            Self::Different(_) => "export.printed-codes.different-codes",
            Self::Unreadable => "export.printed-codes.unreadable",
        }
    }
}

/// One backup or one set of shares that card files hold.
pub struct Found {
    /// The files it was read from, by their place in the list given.
    pub files: Vec<usize>,
    /// The set identifier of its shares, as their references print it; none for a backup.
    pub set: Option<String>,
    /// The backup, or each share.
    pub parts: Vec<Part>,
}

/// A backup, or a share of a set, as its cards hold it.
pub struct Part {
    /// The reference its cards print; none for a backup.
    pub share: Option<String>,
    /// Its codes as a person types them: in the order of their numbers, separated by spaces, a
    /// colour as #RRGGBB; or why they are not complete.
    pub codes: Result<SecretText, PrintedError>,
}

/// What the files read into `files`, a list of each file's pages, hold: each backup once, by its
/// document ID, and each set of shares once, by its identifier, in the order first found.
#[must_use]
pub fn found_in(files: &[Vec<Page>]) -> Vec<Found> {
    // Each part's reference, its codes by their number, and what is wrong.
    #[derive(Default)]
    struct Codes<'a> {
        share: Option<&'a str>,
        numbered: BTreeMap<usize, &'a str>,
        trouble: Option<PrintedError>,
    }
    // Each backup or set, with its parts by their document or share reference.
    struct Gathered<'a> {
        set: Option<String>,
        files: Vec<usize>,
        parts: BTreeMap<String, Codes<'a>>,
    }
    let mut gathered: Vec<Gathered<'_>> = Vec::new();
    // Where each backup or set lies in `gathered`, by its key.
    let mut places: BTreeMap<String, usize> = BTreeMap::new();
    for (file, pages) in files.iter().enumerate() {
        for page in pages {
            let set = page
                .share
                .as_ref()
                .map(|share| share.split('-').next().unwrap_or(share).to_owned());
            let key = set.clone().unwrap_or_else(|| page.document.clone());
            // A share's cards by their share and their export: two exports of one share, whose
            // decoys differ, are two copies of it, not a conflict.
            let part = page.share.as_ref().map_or_else(
                || page.document.clone(),
                |share| format!("{share} {}", page.document),
            );
            let at = *places.entry(key).or_insert_with(|| {
                gathered.push(Gathered {
                    set,
                    files: Vec::new(),
                    parts: BTreeMap::new(),
                });
                gathered.len() - 1
            });
            let found = &mut gathered[at];
            // Files come in their order: one is new to this backup or set unless it came last.
            if found.files.last() != Some(&file) {
                found.files.push(file);
            }
            let part = found.parts.entry(part).or_default();
            part.share = page.share.as_deref();
            for (number, code) in &page.codes {
                match part.numbered.entry(*number) {
                    Entry::Occupied(known) if *known.get() != code.as_str() => {
                        part.trouble.get_or_insert(PrintedError::Different(*number));
                    }
                    Entry::Occupied(_) => {}
                    Entry::Vacant(slot) => {
                        slot.insert(code.as_str());
                    }
                }
            }
        }
    }
    gathered
        .into_iter()
        .map(|found| Found {
            files: found.files,
            set: found.set,
            parts: found
                .parts
                .into_values()
                .map(|part| Part {
                    share: part.share.map(str::to_owned),
                    codes: match part.trouble {
                        Some(trouble) => Err(trouble),
                        None => in_order(&part.numbered),
                    },
                })
                .collect(),
        })
        .collect()
}

/// `numbered`, the codes of one backup or share by their numbers, in that order as a person types
/// them; refused where a number is missing.
fn in_order(numbered: &BTreeMap<usize, &str>) -> Result<SecretText, PrintedError> {
    for (place, number) in numbered.keys().enumerate() {
        if *number != place + 1 {
            return Err(PrintedError::Missing(place + 1));
        }
    }
    if numbered.is_empty() {
        return Err(PrintedError::Unreadable);
    }
    // One buffer of the whole length at once: a growing one would leave copies behind.
    let shown = |code: &str| code.len() + usize::from(code.len() == 6);
    let length = numbered.values().map(|code| shown(code) + 1).sum::<usize>() - 1;
    let mut text = SecretBytes::large_zeroed("printed codes", length);
    text.fill(b' ');
    let mut at = 0;
    for code in numbered.values() {
        if code.len() == 6 {
            text[at] = b'#';
            at += 1;
        }
        text[at..at + code.len()].copy_from_slice(code.as_bytes());
        at += code.len() + 1;
    }
    SecretText::from_bytes(text).map_err(|_| PrintedError::Unreadable)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pages read back from the metadata of a card with `document` and `share` written in it.
    fn read_back(document: &str, share: Option<&str>) -> Vec<Page> {
        let kept = Kept {
            document: document.to_owned(),
            share: share.map(str::to_owned),
            swatches: vec![("01 7684".to_owned(), "#000064".to_owned())],
        };
        pages_in(xmp(&kept).as_bytes())
    }

    // A file that names its set or its document in another form than this program writes is not
    // taken for cards: the set is shown in a list, and an escape sequence in it would reach the
    // terminal, such as OSC 52, which sets the clipboard.
    #[test]
    fn a_reference_or_a_document_in_another_form_is_not_taken() {
        let document = document_id(&["01 7684".to_owned()]);
        assert_eq!(read_back(&document, Some("4BBF-1-2")).len(), 1);
        assert_eq!(read_back(&document, Some("0A1F-16-16")).len(), 1);
        assert_eq!(read_back(&document, None).len(), 1);
        for reference in [
            "4BBF-1-2\u{1b}]52;c;ZWNobw==\u{7}",
            "\u{1b}[2J4BBF-1-2",
            "4bbf-1-2",
            "4BBF-0-2",
            "4BBF-1-17",
            "4BBF-01-2",
            "4BBF-1",
            "4BBF-1-2-3",
        ] {
            assert!(
                read_back(&document, Some(reference)).is_empty(),
                "{reference:?}"
            );
        }
        // A reference of many parts is refused by its length, never split whole (AUD-019-SEC002).
        assert!(!is_share_reference(&"4BBF-1-2".repeat(1000)));
        for other in [
            format!("{document}\u{1b}[2J"),
            document.to_uppercase(),
            "xmp.did:1234".to_owned(),
        ] {
            assert!(read_back(&other, None).is_empty(), "{other:?}");
        }
    }

    // AUD-012-SEC005: a page keeps no more codes than a sheet holds, numbered within it, each no
    // longer than a colour; a page past that is refused before its codes are kept.
    #[test]
    fn a_page_past_the_size_of_a_sheet_is_refused() {
        let document = document_id(&["01 7684".to_owned()]);
        let page = |swatches: Vec<(String, String)>| {
            let kept = Kept {
                document: document.clone(),
                share: None,
                swatches,
            };
            pages_in(xmp(&kept).as_bytes())
        };
        let codes = |count: usize, last: &str| {
            (1..=count)
                .map(|number| {
                    let code = if number == count { last } else { "7684" };
                    (format!("{number:02} {code}"), "#000064".to_owned())
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(page(codes(MOST_PAGE_CODES, "7684"))[0].codes.len(), 64);
        assert_eq!(page(codes(MOST_PAGE_CODES, "000064")).len(), 1);
        assert!(page(codes(MOST_PAGE_CODES + 1, "7684")).is_empty());
        assert!(page(codes(3, "0000064")).is_empty());
        let far = vec![("65 7684".to_owned(), "#000064".to_owned())];
        assert!(page(far).is_empty());
    }

    // A file keeps at most the codes its bound allows, MOST_FILE_CODES by itself: one page more,
    // and none of its pages is kept.
    #[test]
    fn a_file_past_its_codes_keeps_none() {
        let numbered: Vec<String> = (1..=MOST_PAGE_CODES)
            .map(|number| format!("{number:02} 7684"))
            .collect();
        let kept = Kept {
            document: document_id(&numbered),
            share: None,
            swatches: numbered
                .iter()
                .map(|code| (code.clone(), "#000064".to_owned()))
                .collect(),
        };
        let page = xmp(&kept);
        let file = [page.as_bytes(), page.as_bytes(), page.as_bytes()].concat();
        assert_eq!(pages_within(&file, 3 * MOST_PAGE_CODES).len(), 3);
        assert!(pages_within(&file, 3 * MOST_PAGE_CODES - 1).is_empty());
        assert!(pages_bounded(&file, 3 * MOST_PAGE_CODES - 1).is_none());
        assert!(pages_bounded(b"no cards", 0).is_some_and(|pages| pages.is_empty()));
        assert!(pages_within(&file, 0).is_empty());
        assert_eq!(MOST_FILE_CODES, 16 * 16 * MOST_PAGE_CODES);
    }
}
