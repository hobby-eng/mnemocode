//! The entries of the start menu as it shows them (MnemoCode TS 0.1.0's `cli/menu-entries.ts`),
//! each a key and a label. The menu lists them, and the messages and the sheet for heirs that send
//! a person to an entry name it from here, so that every text names an entry as the menu shows it.

/// A task's title after "MnemoCode ·", its explanation and the README section that describes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Guide {
    pub(crate) title: &'static str,
    pub(crate) description: &'static str,
    pub(crate) anchor: &'static str,
}

impl Guide {
    const fn new(title: &'static str, description: &'static str, anchor: &'static str) -> Self {
        Self {
            title,
            description,
            anchor,
        }
    }
}

pub(crate) const MENU_GUIDE: Guide = Guide::new(
    "Offline seed phrase encoding",
    "Choose a backup, recovery or lookup task. Everything is processed on this computer.",
    "menu",
);
pub(crate) const WORD_GUIDE: Guide = Guide::new(
    "Recovery · Forgotten word",
    "Find missing seed words and compare candidates with a known wallet reference.",
    "forgotten-word-recovery",
);
pub(crate) const CODE_GUIDE: Guide = Guide::new(
    "Recovery · Unreadable code",
    "Repair unreadable backup codes, with dates and a wallet check where needed.",
    "codes-that-cannot-be-read",
);
pub(crate) const DATE_GUIDE: Guide = Guide::new(
    "Recovery · Forgotten date digit",
    "Search missing date digits and check the recovered phrase against your wallet.",
    "date-recovery-helper",
);
pub(crate) const SHARE_GUIDE: Guide = Guide::new(
    "Recovery · Unreadable share code",
    "Repair unreadable share codes using the shares and any wallet reference you have.",
    "damaged-shares",
);

/// One entry of the start menu: the key that chooses it, a digit or a letter, and its label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MenuEntry {
    pub(crate) key: Option<char>,
    pub(crate) label: &'static str,
    pub(crate) guide: Guide,
}

const fn entry(
    key: char,
    label: &'static str,
    title: &'static str,
    description: &'static str,
    anchor: &'static str,
) -> MenuEntry {
    MenuEntry {
        key: Some(key),
        label,
        guide: Guide::new(title, description, anchor),
    }
}

pub(crate) const ENCODE: MenuEntry = entry(
    '1',
    "Encode your seed phrase",
    "Encode",
    "Make a backup in another form or a cross-stitch pattern, with dates, shares or cards.",
    "1-encode",
);
pub(crate) const RE_ENCODE: MenuEntry = entry(
    '2',
    "Re-encode a backup with other dates or in another form",
    "Re-encode",
    "Restore an existing backup, confirm the original phrase and make its replacement.",
    "2-re-encode",
);
pub(crate) const DECODE: MenuEntry = entry(
    '3',
    "Recover a seed phrase from a backup",
    "Decode",
    "Recover seed words from codes, cards, QR or a cross-stitch pattern.",
    "3-decode",
);
pub(crate) const SPLIT: MenuEntry = entry(
    '4',
    "Split a seed phrase into standard Shamir shares",
    "Split into shares",
    "Make standard Shamir shares and choose how many are needed to restore the phrase.",
    "4-split-into-shares",
);
pub(crate) const RESTORE: MenuEntry = entry(
    '5',
    "Restore a seed phrase from Shamir shares",
    "Restore from shares",
    "Combine enough shares and undo date masking if it was used.",
    "5-restore-from-shares",
);
pub(crate) const RECOVER: MenuEntry = entry(
    '6',
    "Find a forgotten word, code, date digit or share code",
    "Recovery",
    "Choose which recovery material is missing; keep every part you can still read.",
    "6-recovery",
);
pub(crate) const PREVIEW: MenuEntry = entry(
    '7',
    "Print sample cards with a random sample phrase",
    "Preview cards",
    "Try card designs with sample data before making your own backup.",
    "7-preview-cards",
);
pub(crate) const TABLE: MenuEntry = entry(
    '8',
    "Look up a seed word, its number or its Unicode code",
    "Word lookup",
    "Look up a word or export dictionaries and a guide for recovery without MnemoCode.",
    "8-word-lookup",
);
pub(crate) const SELF_TEST: MenuEntry = entry(
    '0',
    "Run the self-test",
    "Self-test",
    "Check this installation, including transformations, recovery, shares and drawing.",
    "0-self-test",
);
pub(crate) const HELP: MenuEntry = entry(
    's',
    "Show every command and option",
    "Commands and options",
    "Read the available commands and their options.",
    "s-help",
);
/// The last entry: q, which every list reads as going back, and Escape quit as well.
pub(crate) const QUIT: MenuEntry = entry('q', "Quit", "Quit", "Leave MnemoCode.", "quit");

/// The answer of the menu that types an encoded seed phrase in, which the sheet for heirs names.
pub(crate) const TYPED_SOURCE: &str = "Type or paste it";
/// The answer of the menu that reads a cross-stitch pattern's PDF, which the sheet for heirs names.
pub(crate) const PATTERN_SOURCE: &str = "In a cross-stitch pattern";
/// The question of how many words the typed codes stand for.
pub(crate) const PHRASE_WORDS_QUESTION: &str = "How many words does the seed phrase have?";

/// Its answer for codes that no decoys follow, repair words among them.
pub(crate) const ALL_CODES_ANSWER: &str = "All the codes I type";

/// The answer of that question for `words` words.
pub(crate) fn phrase_words_answer(words: usize) -> String {
    format!("{words} words")
}

/// An entry as the menu shows it, its key before its label: "3 Decode numbers, …".
pub(crate) fn shown_entry(entry: MenuEntry) -> String {
    match entry.key {
        Some(key) => format!("{key} {}", entry.label),
        None => entry.label.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_menu_and_recovery_guide_has_a_readme_destination() {
        let readme = include_str!("../../../../README.md");
        let guides = [
            MENU_GUIDE,
            ENCODE.guide,
            RE_ENCODE.guide,
            DECODE.guide,
            SPLIT.guide,
            RESTORE.guide,
            RECOVER.guide,
            PREVIEW.guide,
            TABLE.guide,
            SELF_TEST.guide,
            HELP.guide,
            QUIT.guide,
            WORD_GUIDE,
            CODE_GUIDE,
            DATE_GUIDE,
            SHARE_GUIDE,
        ];
        for guide in guides {
            let heading = readme
                .lines()
                .filter_map(|line| line.strip_prefix('#'))
                .map(|line| {
                    line.trim_start_matches('#')
                        .trim()
                        .to_ascii_lowercase()
                        .chars()
                        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == ' ' || *ch == '-')
                        .collect::<String>()
                        .replace(' ', "-")
                })
                .any(|anchor| anchor == guide.anchor);
            assert!(
                heading || readme.contains(&format!("id=\"{}\"", guide.anchor)),
                "{}",
                guide.anchor
            );
            assert!(!guide.description.is_empty());
        }
    }
}
