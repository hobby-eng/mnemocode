//! The split of a phrase into one group's shares, or into several groups: a backup is masked first
//! in its mode, the split's seed comes from the host's randomness (CORE-46), and every new split is
//! restored and each share checked before it is given out, so written shares always restore.

use std::fmt;

pub use super::engine::Group;
use super::engine::{EngineError, split as engine_split};
use super::restore::restore_complete;
use super::set::MIN_DIGEST_THRESHOLD;
use super::share::{MAX_GROUP_MEMBERS, MAX_GROUPS, Share};
use crate::bip39::phrase::{Phrase, PhraseError};
use crate::dates::Date;
use crate::modes::{Mode, ModeError};
use crate::random::Random;
use crate::refusal::Refusal;
use crate::secret::equal_bytes;
use crate::text::numbers::{TypedNumberRefused, WholeRange, typed_whole_number};

/// A split makes one group, of at most as many members as SSKR numbers.
pub const MAX_SHARES: usize = MAX_GROUP_MEMBERS;
/// The least threshold of a split: one whose shares keep a digest.
pub const MIN_THRESHOLD: usize = MIN_DIGEST_THRESHOLD;

/// The refusals of a split, word for word as TS 0.1.0 writes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SplitError {
    /// A threshold or a count SSKR does not split into.
    Threshold,
    /// Groups SSKR does not split into.
    Groups,
    /// A mode without shares, or dates it refuses.
    Mode(ModeError),
    /// A phrase whose entropy could not be read.
    Phrase(PhraseError),
    /// The engine refused, or the host's randomness failed.
    Engine(EngineError),
    /// Shares that do not give the phrase back.
    Unrestored,
}

impl fmt::Display for SplitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Threshold => write!(
                f,
                "A split needs a threshold from {MIN_THRESHOLD} to the number of shares, and at most {MAX_SHARES} shares: with a threshold of 1 no share would be checked."
            ),
            Self::Groups => write!(
                f,
                "A split into groups needs 1 to {MAX_GROUPS} groups and a group threshold from 1 to their number; each group 1 to {MAX_SHARES} shares and a threshold from 1 to its shares, 1 only for a group of one share."
            ),
            Self::Mode(error) => error.fmt(f),
            Self::Phrase(error) => error.fmt(f),
            Self::Engine(error) => error.fmt(f),
            Self::Unrestored => {
                f.write_str("SSKR generated shares did not reconstruct the source entropy.")
            }
        }
    }
}

impl std::error::Error for SplitError {}

impl Refusal for SplitError {
    fn code(&self) -> &'static str {
        match self {
            Self::Threshold => "sskr.split.split-threshold-from-number-shares-at-most-shares",
            Self::Groups => "sskr.split.groups",
            Self::Mode(error) => error.code(),
            Self::Phrase(error) => error.code(),
            Self::Engine(error) => error.code(),
            Self::Unrestored => {
                "sskr.split.sskr-generated-shares-did-not-reconstruct-source-entropy"
            }
        }
    }
}

/// Refuses a threshold and a count SSKR cannot split into: a threshold from [`MIN_THRESHOLD`] to
/// the count, and at most [`MAX_SHARES`] shares.
pub const fn check_threshold(threshold: usize, count: usize) -> Result<(), SplitError> {
    if threshold >= MIN_THRESHOLD && count >= threshold && count <= MAX_SHARES {
        Ok(())
    } else {
        Err(SplitError::Threshold)
    }
}

/// Refuses groups SSKR cannot split into (BCR-2020-011): 1 to [`MAX_GROUPS`] groups, a group
/// threshold from 1 to their number, and in each group 1 to [`MAX_SHARES`] shares and a threshold
/// from 1 to them, 1 only for a group of one share.
pub fn check_groups(group_threshold: usize, groups: &[Group]) -> Result<(), SplitError> {
    let fits = |group: &Group| {
        (1..=group.count).contains(&group.threshold)
            && group.count <= MAX_SHARES
            && (group.threshold > 1 || group.count == 1)
    };
    if (1..=MAX_GROUPS).contains(&groups.len())
        && (1..=groups.len()).contains(&group_threshold)
        && groups.iter().all(fits)
    {
        Ok(())
    } else {
        Err(SplitError::Groups)
    }
}

/// The `count` shares of `phrase`, `threshold` of them needed, in member order, from a seed of
/// the host's `random`. They are restored before they are returned, every share checked, and must
/// give the phrase back.
pub fn split(
    phrase: &Phrase,
    threshold: usize,
    count: usize,
    random: &mut dyn Random,
) -> Result<Vec<Share>, SplitError> {
    check_threshold(threshold, count)?;
    split_groups(phrase, 1, &[Group { threshold, count }], random)
}

/// The shares of `phrase` split into `groups`, `group_threshold` of them needed, each group's in
/// member order and the groups in order, from a seed of the host's `random`; checked as [`split`]
/// checks its shares. Refuses what [`check_groups`] refuses.
pub fn split_groups(
    phrase: &Phrase,
    group_threshold: usize,
    groups: &[Group],
    random: &mut dyn Random,
) -> Result<Vec<Share>, SplitError> {
    check_groups(group_threshold, groups)?;
    let entropy = phrase.entropy().map_err(SplitError::Phrase)?;
    let payloads =
        engine_split(&entropy, group_threshold, groups, random).map_err(SplitError::Engine)?;
    let shares = payloads
        .iter()
        .map(|payload| Share::of_payload(payload))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| SplitError::Unrestored)?;
    let all: Vec<&Share> = shares.iter().collect();
    let restored = restore_complete(&all, None).map_err(|_| SplitError::Unrestored)?;
    let again = restored.phrase.entropy().map_err(SplitError::Phrase)?;
    if !equal_bytes(&again, &entropy) {
        return Err(SplitError::Unrestored);
    }
    Ok(shares)
}

/// A backup split into shares: the shares, the phrase they hold, and with the Original Seedshift
/// the last word its shift gave, which the person keeps to restore the phrase exactly.
pub struct BackupSplit {
    /// The shares, in member order.
    pub shares: Vec<Share>,
    /// The phrase the shares hold: the seed phrase itself, or its Seedshift mask.
    pub held: Phrase,
    /// The Original Seedshift's own last word, an index; none in any other mode.
    pub original_last_word: Option<u16>,
}

/// Redacted: the shares, the phrase and the last word are secret.
impl std::fmt::Debug for BackupSplit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        crate::secret::redacted(f, "a backup split")
    }
}

/// How many Shamir shares to make, and how many of them restore the seed phrase: a set that SSKR
/// would refuse cannot exist. A host offers the usual sets and builds one of the person's own from
/// two typed numbers, each refused with a line that says what fits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShareSetChoice {
    threshold: usize,
    count: usize,
}

impl ShareSetChoice {
    /// The usual sets, offered first; Other takes any that SSKR allows.
    pub const PRESETS: [Self; 6] = [
        Self {
            threshold: 2,
            count: 3,
        },
        Self {
            threshold: 2,
            count: 4,
        },
        Self {
            threshold: 3,
            count: 4,
        },
        Self {
            threshold: 3,
            count: 5,
        },
        Self {
            threshold: 4,
            count: 6,
        },
        Self {
            threshold: 5,
            count: 7,
        },
    ];

    /// `count` shares of which `threshold` restore the phrase; refused as a split refuses them.
    pub fn of(threshold: usize, count: usize) -> Result<Self, SplitError> {
        check_threshold(threshold, count)?;
        Ok(Self { threshold, count })
    }

    /// The number of shares in all, as typed; refused unless it is a number SSKR allows.
    pub fn typed_count(answer: &str) -> Result<usize, TypedNumberRefused> {
        let range = WholeRange::new(MIN_THRESHOLD as u64, MAX_SHARES as u64);
        let refusal = format!("Choose {MIN_THRESHOLD} to {MAX_SHARES} shares.");
        Ok(typed_whole_number(answer, range, Some(&refusal))? as usize)
    }

    /// How many of `count` shares restore the phrase, as typed; refused unless it fits `count`.
    pub fn typed_threshold(answer: &str, count: usize) -> Result<usize, TypedNumberRefused> {
        let range = WholeRange::new(MIN_THRESHOLD as u64, count as u64);
        let refusal =
            format!("Type a number from {MIN_THRESHOLD} to {count}, the number of shares.");
        Ok(typed_whole_number(answer, range, Some(&refusal))? as usize)
    }

    /// The fewest distinct shares that restore the phrase.
    #[must_use]
    pub const fn threshold(self) -> usize {
        self.threshold
    }

    /// The shares made.
    #[must_use]
    pub const fn count(self) -> usize {
        self.count
    }

    /// The set in a few words, such as "2 of 3".
    #[must_use]
    pub fn label(self) -> String {
        format!("{} of {}", self.threshold, self.count)
    }

    /// What the set means, such as "3 shares, any 2 restore it".
    #[must_use]
    pub fn note(self) -> String {
        format!("{} shares, any {} restore it", self.count, self.threshold)
    }
}

/// The shares of a backup: the phrase `phrase` makes in `mode` with `dates`, split as [`split`]
/// splits it. The command line and a page split a backup through it, so both put the same phrase
/// into the shares. Refuses a mode without shares and dates the mode refuses before the threshold.
pub fn split_backup(
    phrase: &Phrase,
    mode: Mode,
    dates: &[Date],
    threshold: usize,
    count: usize,
    random: &mut dyn Random,
) -> Result<BackupSplit, SplitError> {
    let masked = mode.encode(phrase, dates).map_err(SplitError::Mode)?;
    let held = Phrase::of_word_numbers(masked.shifted.as_slice()).map_err(SplitError::Phrase)?;
    let shares = split(&held, threshold, count, random)?;
    let original_last_word = if matches!(mode, Mode::SeedshiftLegacy | Mode::SeedshiftLegacyValid) {
        crate::modes::seedshift::mask_legacy(phrase, dates)
            .map_err(|error| SplitError::Mode(error.into()))?
            .shifted
            .as_slice()
            .last()
            .copied()
    } else {
        None
    };
    Ok(BackupSplit {
        shares,
        held,
        original_last_word,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::parse_date;
    use crate::random::NoRandomness;
    use crate::self_check::vectors::PUBLIC_MNEMONIC;
    use crate::sskr::testing::Counting;

    #[test]
    fn a_split_restores_its_phrase() {
        let phrase = Phrase::parse(PUBLIC_MNEMONIC).unwrap();
        let shares = split(&phrase, 2, 3, &mut Counting(0)).unwrap();
        assert_eq!(shares.len(), 3);
        assert!(
            shares
                .iter()
                .enumerate()
                .all(|(member, share)| share.info().member_index == member
                    && share.info().member_threshold == 2)
        );
        assert_eq!(
            split(&phrase, 1, 3, &mut Counting(0)).unwrap_err(),
            SplitError::Threshold
        );
        assert_eq!(
            split(&phrase, 2, 17, &mut Counting(0)).unwrap_err(),
            SplitError::Threshold
        );
        assert!(matches!(
            split(&phrase, 2, 3, &mut NoRandomness).unwrap_err(),
            SplitError::Engine(EngineError::Random(_))
        ));
    }

    /// The public test seed ff fe … e0 of the engine's regression vectors, never randomness.
    struct Falling;

    impl Random for Falling {
        fn fill(&mut self, bytes: &mut [u8]) -> Result<(), crate::random::RandomError> {
            for (byte, value) in bytes.iter_mut().zip((0..=255_u8).rev().cycle()) {
                *byte = value;
            }
            Ok(())
        }
    }

    const fn group(threshold: usize, count: usize) -> Group {
        Group { threshold, count }
    }

    /// The shares that wallet-tools' SSKR capsule 0.1.9, built from the TypeScript tree, makes of
    /// the entropy 00 01 … 0f with that seed into groups 2 of 3, 1 of 1 and 3 of 5, two needed
    /// (recorded 2026-12-08): a page can take this split in its place.
    const CAPSULE_SHARES: [&str; 9] = [
        "ur:sskr/goemjzbgadaerspererssowejewkaaoylefxlunejtrhhejlvlfy",
        "ur:sskr/goemjzbgadadspdkckptlyntmhlftkpatdzeeybgiddsttrdktro",
        "ur:sskr/goemjzbgadaogyoeyamuhkbtlncsldlyftcpvonnkonsmyyagtso",
        "ur:sskr/goemjzbgbeaeflihpkmhspcheycndschfhcmkelyvavefeismksa",
        "ur:sskr/goemjzbgcpaelycnwsfzdtmuwsmtzocphnsoolbkkgssvtmobdtb",
        "ur:sskr/goemjzbgcpadetdrhnfdfelkiahlckvssahydntomotbhkzegoiy",
        "ur:sskr/goemjzbgcpaoykrltysncpuobegucavoamjnswdrsnpecpsewdjn",
        "ur:sskr/goemjzbgcpaxgsrnhpskglsrnsmkyadeoxzsgrwydkryndpmqzut",
        "ur:sskr/goemjzbgcpaacafmhsaxhytdtsfnwtnnfdvsytpfwmeckbolkotn",
    ];
    const CAPSULE_FIRST_BYTEWORDS: &str = "tuna next keep gyro exam jazz brag acid able runs pose race runs solo wave jade work aqua obey love flux luau note jolt rich gems miss fuel liar";

    #[test]
    fn a_split_into_groups_is_the_one_the_capsule_makes() {
        let entropy: Vec<u8> = (0..16).collect();
        let phrase = Phrase::of_entropy(&entropy).unwrap();
        let groups = [group(2, 3), group(1, 1), group(3, 5)];
        let shares = split_groups(&phrase, 2, &groups, &mut Falling).unwrap();
        let urs: Vec<String> = shares
            .iter()
            .map(|share| share.ur().as_str().to_owned())
            .collect();
        assert_eq!(urs, CAPSULE_SHARES);
        let first = super::super::forms::ShareFormat::Words.write(&shares[0]);
        assert_eq!(first.as_str(), CAPSULE_FIRST_BYTEWORDS);
    }

    #[test]
    fn groups_outside_the_limits_of_sskr_are_refused() {
        let phrase = Phrase::parse(PUBLIC_MNEMONIC).unwrap();
        let refused = [
            (1, vec![]),
            (0, vec![group(2, 3)]),
            (2, vec![group(2, 3)]),
            (1, vec![group(1, 2)]),
            (1, vec![group(0, 0)]),
            (1, vec![group(3, 2)]),
            (1, vec![group(2, 17)]),
            (1, vec![group(1, 1); 17]),
        ];
        for (threshold, groups) in refused {
            assert_eq!(
                split_groups(&phrase, threshold, &groups, &mut Counting(0)).unwrap_err(),
                SplitError::Groups,
                "{threshold} of {groups:?}"
            );
        }
        // A group of one share, and sixteen of them all needed, are within them.
        assert_eq!(
            split_groups(&phrase, 1, &[group(1, 1)], &mut Counting(0))
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            split_groups(&phrase, 16, &[group(1, 1); 16], &mut Counting(0))
                .unwrap()
                .len(),
            16
        );
    }

    #[test]
    fn a_backup_is_masked_before_it_is_split() {
        let phrase = Phrase::parse(PUBLIC_MNEMONIC).unwrap();
        let date = parse_date("01-02-1990").unwrap();
        let backup =
            split_backup(&phrase, Mode::Seedshift, &[date], 2, 2, &mut Counting(9)).unwrap();
        assert_ne!(backup.held.text().as_str(), phrase.text().as_str());
        assert_eq!(backup.original_last_word, None);
        // Original Seedshift splits the phrase with a matching last word and names the original.
        let legacy = split_backup(
            &phrase,
            Mode::SeedshiftLegacy,
            &[date],
            2,
            2,
            &mut Counting(9),
        )
        .unwrap();
        assert!(Phrase::parse(legacy.held.text().as_str()).is_ok());
        assert!(legacy.original_last_word.is_some());
        // AUD-008-SEC003: neither the shares nor the word reach a Debug print.
        assert_eq!(format!("{legacy:?}"), "[a backup split: redacted]");
        assert_eq!(format!("{legacy:#?}"), "[a backup split: redacted]");
        let direct = split_backup(&phrase, Mode::Direct, &[], 2, 2, &mut Counting(9)).unwrap();
        assert_eq!(direct.held.text().as_str(), PUBLIC_MNEMONIC);
    }
}
