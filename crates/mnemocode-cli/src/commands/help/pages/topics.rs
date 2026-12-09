//! The help topics (MnemoCode TS 0.1.0's `cli/help-pages.ts`).

use super::super::{TopicHelp, TopicSection};

pub(in super::super) const MODES: TopicHelp = TopicHelp {
    summary: "Transformation modes: direct, seedshift and seedshift-legacy",
    sections: &[
        TopicSection {
            heading: "Modes:",
            paragraphs: None,
            rows: Some(&[
                (
                    "direct",
                    "Writes the phrase in another form without changing it. No dates. Not in formats 1 and 2, which would be the phrase itself.",
                ),
                (
                    "seedshift",
                    "Masks the phrase with dates. The result is always a valid BIP39 phrase, and the same dates give the original back without a search. The default when --dates-file is given.",
                ),
                (
                    "seedshift-legacy",
                    "Masks the words as the original Seedshift program does. MnemoCode then writes a last word that passes the BIP39 checksum and names the original one to remember: Decode asks for it, and without it the codes give one or two phrases. Codes of the original program, whose last word fails the checksum, decode exactly.",
                ),
            ]),
        },
        TopicSection {
            heading: "How seedshift masks a phrase:",
            paragraphs: Some(&[
                "The phrase is cut into 11-bit pieces, one per word. Each piece is shifted by the year, month and day of the dates, oldest date first, repeated as often as needed, modulo 2048. The data bits of the last word are shifted modulo their range, and a new checksum is calculated.",
                "Every set of dates gives a valid phrase, so wrong dates give a wrong but valid phrase. To check a recovery, keep the fingerprint of the original phrase, or an address or a public key of the wallet.",
            ]),
            rows: None,
        },
    ],
    examples: Some(&[(
        "mnemocode encode --mode seedshift --ask-secrets --format 1",
        "Enter the phrase and its dates privately",
    )]),
    notes: None,
};

pub(in super::super) const FORMATS: TopicHelp = TopicHelp {
    summary: "The five forms a phrase can be written in (--format)",
    sections: &[TopicSection {
        heading: "Formats:",
        paragraphs: None,
        rows: Some(&[
            ("1  english", "English BIP39 words"),
            (
                "2  indexes",
                "The numbers of the words in the BIP39 list, 1 to 2048, as in Seedshift",
            ),
            (
                "3  unicode",
                "Four-digit Unicode codes of the words of the Traditional Chinese BIP39 list; only the codes are written, spaced or joined",
            ),
            (
                "4  colors-unicode",
                "The color codes of format 5, each written as two four-digit Private Use codes; all five lengths; plain text that needs no special font",
            ),
            (
                "5  colors",
                "Color codes such as #01AB63: 8 to 16 codes for 12 to 24 words, BIP39Colors-compatible for 12 and 24 words; MnemoCode also supports 15, 18 and 21. Separated or joined, in any order, but every code is needed",
            ),
        ]),
    }],
    examples: Some(&[
        (
            "printf '%s\\n' \"$TEST_PHRASE\" > test-phrase.txt",
            "Save the test phrase in a file",
        ),
        (
            "mnemocode encode --mode direct --mnemonic-file test-phrase.txt --format 3",
            "The test phrase as Unicode codes, on the private screen",
        ),
        (
            "mnemocode table --word abandon",
            "One word in formats 1 to 3",
        ),
    ]),
    notes: Some(&[
        "Every format is a representation, not encryption. For decode and recover-date the format is found automatically when exactly one fits; otherwise the terminal asks, and a script must pass --format. A record names its format: one that starts with MNC2, as the browser pages write codes with repair words, or with MNC1, as an earlier version saved them.",
        "A sixth form, the legend of a cross-stitch pattern, is made by stitch and read by decode without --format; see mnemocode stitch --help.",
    ]),
};

pub(in super::super) const CARDS: TopicHelp = TopicHelp {
    summary: "Printing the encoded phrase as cards or material samples",
    sections: &[
        TopicSection {
            heading: "What a card holds:",
            paragraphs: Some(&[
                "In formats 4 and 5 the phrase is a short list of color codes, in format 3 one Unicode code a word. A template places them into a familiar document, such as a print studio proposal with sample business cards. Each card shows one code: a color and its code, such as Ref. 01AB63, or a Unicode code in a color that only decorates it, the same color for the same code. The printed codes are the whole value: decode turns them back into the phrase.",
                "A set ends with a few random codes that belong to nothing: on a sheet at least one, so that every row is full and the cards are as large as the page allows; separate cards end with exactly one, after all real codes. No card says how many cards there are. The QR code holds only the real codes, and the sheet for heirs says how many words the phrase has: decode --words reads only the codes of so many words.",
                "The names, companies and contact details are a decoy that makes the cards look ordinary, invented at random unless given with --card-name and the other details. Like the images, they are not needed for recovery.",
                "Each file of the cards, a PDF, PNG or JPEG, also keeps the codes as named colour swatches in its design metadata (XMP), as files from design programs do. decode --input-file reads them from the file, or from a folder of such files, without typing.",
            ]),
            rows: None,
        },
        TopicSection {
            heading: "In the menu:",
            paragraphs: Some(&[
                "When printable cards are among the chosen outputs, the menu asks about the files: which kind of file, PDF, PNG or JPEG; how the cards are laid out, on A6, A5 or A4 sheets in one PDF or as images of the sheets, or as separate business cards of 90 x 50 mm, one file each in a new folder; for sheets, how they are turned, landscape, portrait or whichever fills the sheet best (at least three rows, the largest cards). The files go to the one folder of the task, under their usual names, numbered where a name is taken. Then it asks for the design, then the QR code: for sheets, none, an ordinary one or one with hidden data, printed on the sheets alone, on them and saved as a PNG file too, or only in a PNG file; for separate cards, which never carry one, none, an ordinary one or one with hidden data in a PNG file; it holds the codes of the backup without the extra cards. Last, for every way of saving, whether to type your own details; Enter on a detail keeps it random. Typed details that do not fit on the cards are refused at once, and the details are asked again with every other answer kept.",
            ]),
            rows: None,
        },
        TopicSection {
            heading: "Page sizes:",
            paragraphs: None,
            rows: Some(&[
                (
                    "a6",
                    "148 x 105 mm: one sheet with the whole collection (the default)",
                ),
                ("a5", "148 x 210 mm: one sheet"),
                ("a4", "210 x 297 mm: one sheet"),
                (
                    "business",
                    "90 x 50 mm: separate numbered cards, one per page or file",
                ),
            ]),
        },
        TopicSection {
            heading: "Separate cards:",
            paragraphs: Some(&[
                "Every card prints one code. Separate cards never carry a QR code. Every real card is needed to recover the phrase, and each reveals part of it; the last card is a decoy and may be left out. This is not Shamir sharing.",
            ]),
            rows: None,
        },
    ],
    examples: Some(&[
        ("mnemocode preview --list", "The installed designs"),
        (
            "mnemocode encode --mode seedshift --ask-secrets --format 5 --template business-it --pdf cards.pdf",
            "A real export; the phrase and the dates are asked on the private screen",
        ),
        ("mnemocode encode --help", "Every card option explained"),
    ]),
    notes: None,
};
