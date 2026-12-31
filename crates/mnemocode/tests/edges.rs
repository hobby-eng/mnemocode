//! The edges of functions that otherwise only the command line's tests and the release's long
//! replays reach: a limit met exactly, a refusal beside its neighbour, a value of each kind.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]

use mnemocode::backup::Backup;
use mnemocode::backup::record::{RecordError, parse_record};
use mnemocode::bip39::phrase::{Phrase, valid_last_word_indexes};
use mnemocode::candidates::age::Recipient;
use mnemocode::candidates::format::{MAX_CANDIDATE_RECORDS, candidate_list_holds};
use mnemocode::dates::{
    Date, DatePattern, Dates, DatesError, check_keys, combination_count, parse_date,
    parse_date_pattern,
};
use mnemocode::forms::Form;
use mnemocode::modes::Mode;
use mnemocode::modes::seedshift::Indexes;
use mnemocode::recovery::backup_check::{
    EncodedBackupCheck, EncodedOriginal, FindingKind, WrittenBackup,
};
use mnemocode::recovery::places::entropy_of_words;
use mnemocode::repair::{Redundancy, RepairError, read, repair_words};
use mnemocode::secret::SecretText;
use mnemocode::sskr::set::is_recorded_quorum;

const TWELVE: &str =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

/// The entropy 0, 1, 2, … of a phrase whose words differ.
fn counting(bytes: u8) -> Vec<u8> {
    (0..bytes).collect()
}

fn indexes_of(phrase: &Phrase, words: usize) -> Vec<u16> {
    (0..words)
        .map(|place| phrase.index(place).unwrap() as u16)
        .collect()
}

#[test]
fn a_shorter_phrase_at_the_start_is_found_with_its_word_count() {
    // Twelve words followed by the three that make a phrase of fifteen of them.
    let twelve = indexes_of(&Phrase::parse(TWELVE).unwrap(), 12);
    let fifteen = valid_last_word_indexes(
        &twelve
            .iter()
            .map(|&index| usize::from(index))
            .chain([7, 11])
            .collect::<Vec<usize>>(),
    )
    .unwrap();
    let codes: Vec<u16> = twelve
        .iter()
        .copied()
        .chain([7, 11, fifteen[0] as u16])
        .collect();
    let backup = Backup::of(&codes, Form::Indexes, Mode::Direct).unwrap();
    let found = backup.shorter_phrases(&[]).unwrap();
    let counts: Vec<usize> = found.iter().map(|(words, _)| *words).collect();
    assert_eq!(counts, [12]);
    assert_eq!(found[0].1.recovered.as_slice(), twelve);
}

#[test]
fn a_date_pattern_allows_a_date_only_by_all_its_parts() {
    let pattern = parse_date_pattern("0?-09-2026").unwrap();
    assert_eq!(pattern.days(), [1, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert!(pattern.allows(2026, 9, 3));
    assert!(!pattern.allows(2025, 9, 3));
    assert!(!pattern.allows(2026, 8, 3));
    assert!(!pattern.allows(2026, 9, 13));
}

#[test]
fn one_key_for_other_dates_is_refused_and_a_limit_met_exactly_is_not() {
    let make = |years: &[u16], months: &[u8], days: &[u8]| {
        DatePattern::new("key", years, months, days).unwrap()
    };
    let first = make(&[2026], &[9], &[1, 2]);
    assert_eq!(
        check_keys(&[first.clone(), make(&[2026], &[9], &[2, 1])]),
        Ok(())
    );
    for other in [
        make(&[2025], &[9], &[1, 2]),
        make(&[2026], &[8], &[1, 2]),
        make(&[2026], &[9], &[1, 3]),
    ] {
        let refused = check_keys(&[first.clone(), other]);
        assert_eq!(refused, Err(DatesError::KeyConflict));
    }
    // Ten days: ten combinations.
    let ten = parse_date_pattern("1?-09-2026").unwrap();
    for (stop, count) in [(9, 10), (10, 10), (11, 10)] {
        let counted = combination_count(std::slice::from_ref(&ten), Some(stop));
        assert_eq!(counted, Ok(count), "{stop}");
    }
    let twice = combination_count(&[ten.clone(), ten], Some(100));
    assert_eq!(twice, Ok(55), "two dates of one pattern in one order only");
}

#[test]
fn owners_of_dates_and_words_say_whether_they_are_empty() {
    let date: Date = parse_date("23-09-2026").unwrap();
    assert!(Dates::new(&[]).is_empty());
    assert!(!Dates::new(&[date]).is_empty());
    let shifted = Mode::Seedshift
        .encode(&Phrase::parse(TWELVE).unwrap(), &[date])
        .unwrap();
    assert_eq!(shifted.shifts.len(), 12);
    assert!(!shifted.shifts.is_empty());
    let text = SecretText::copy_of("a text", "abandon");
    assert!(text == *"abandon");
    assert!(text != *"about");
}

#[test]
fn each_mode_warns_of_wrong_dates_and_counts_its_checks() {
    assert_eq!(Mode::Direct.wrong_date_warning(), None);
    let seedshift = Mode::Seedshift.wrong_date_warning().unwrap();
    assert!(seedshift.starts_with("Wrong dates can still give a valid seed phrase."));
    let legacy = Mode::SeedshiftLegacy.wrong_date_warning().unwrap();
    assert!(legacy.starts_with("Wrong dates may fail the checksum"));
    for (mode, words, decoding, combination) in [
        (Mode::Direct, 12, 1.0, 0.0),
        (Mode::Seedshift, 12, 1.0, 1.0),
        (Mode::SeedshiftLegacy, 12, 1.0 / 16.0, 1.0 / 16.0),
        (Mode::SeedshiftLegacy, 24, 1.0 / 256.0, 1.0 / 256.0),
        (Mode::SeedshiftLegacyValid, 24, 1.0, 1.0),
    ] {
        assert_eq!(mode.checks_per_decoding(words), Ok(decoding), "{mode:?}");
        assert_eq!(
            mode.checks_per_combination(words),
            Ok(combination),
            "{mode:?}"
        );
    }
}

#[test]
fn repair_words_fill_as_many_places_as_there_are_and_name_a_direct_backup() {
    assert_eq!(Redundancy::of(3), Some(Redundancy::Three));
    assert_eq!(Redundancy::of(6), Some(Redundancy::Six));
    assert_eq!(Redundancy::of(4), None);
    let words = indexes_of(&Phrase::of_entropy(&counting(16)).unwrap(), 12);
    let made = repair_words(&words, Mode::Direct, Redundancy::Six).unwrap();
    let all: Vec<Option<u16>> = words
        .iter()
        .chain(made.iter())
        .map(|&code| Some(code))
        .collect();
    // Six unread, two words and four repair words: twelve are left, as many as are needed.
    let mut places = all.clone();
    for place in [2, 9, 12, 13, 15, 17] {
        places[place] = None;
    }
    let found = read(&places, Mode::Direct, 12, Redundancy::Six).unwrap();
    assert_eq!(found.stored[..], words[..]);
    assert_eq!(found.filled, [2, 9, 12, 13, 15, 17]);
    assert_eq!((found.read, found.margin), (12, 0));
    // One place more is refused.
    places[0] = None;
    let refused = read(&places, Mode::Direct, 12, Redundancy::Six).err();
    assert_eq!(
        refused,
        Some(RepairError::TooFewReadable {
            read: 11,
            needed: 12
        })
    );
    // Read as masked, a direct backup names its mode, with the wrong code where there is one.
    for (wrong, message) in [
        (None, "The codes agree with the mode direct: check"),
        (
            Some(4),
            "The codes agree with the mode direct if the codes at places 5 are",
        ),
    ] {
        let mut places = all.clone();
        if let Some(place) = wrong {
            places[place] = places[place].map(|code| code ^ 1);
        }
        let refused = read(&places, Mode::Seedshift, 12, Redundancy::Six)
            .err()
            .unwrap();
        assert!(refused.to_string().starts_with(message), "{refused}");
    }
}

#[test]
fn a_record_with_a_bad_version_number_is_malformed_and_a_newer_one_is_told() {
    for header in ["MNC0", "MNC01", "MNC", "MNCx", "MNC1x"] {
        let read = parse_record(&format!("{header}:direct:english:abandon")).err();
        assert_eq!(read, Some(RecordError::MalformedHeader), "{header}");
    }
    let newer = parse_record("MNC9:direct:english:abandon").err();
    assert_eq!(newer, Some(RecordError::Version));
    for text in [
        "MNC1::english:abandon",
        "MNC1:direct::abandon",
        "MNC1:direct:english:",
    ] {
        let read = parse_record(text).err();
        assert_eq!(read, Some(RecordError::MalformedHeader), "{text}");
    }
}

#[test]
fn the_last_words_of_a_phrase_are_those_whose_checksum_holds() {
    for (bytes, words) in [(16, 12), (32, 24)] {
        let phrase = Phrase::of_entropy(&counting(bytes)).unwrap();
        let mut indexes: Vec<usize> = (0..words)
            .map(|place| phrase.index(place).unwrap())
            .collect();
        let right = indexes.pop().unwrap();
        let naive: Vec<usize> = (0..2048)
            .filter(|&last| {
                let mut whole = indexes.clone();
                whole.push(last);
                Phrase::of_indexes(&whole).is_ok()
            })
            .collect();
        assert_eq!(valid_last_word_indexes(&indexes).unwrap(), naive);
        assert!(naive.contains(&right));
        // The first index past the list is named by its place.
        indexes.push(2048);
        assert!(Phrase::of_indexes(&indexes).is_err());
        let entropy = entropy_of_words(&indexes_of(&phrase, words)).unwrap();
        assert_eq!(entropy[..], counting(bytes)[..]);
    }
}

#[test]
fn a_backup_that_gives_another_phrase_than_the_result_is_found() {
    let check = |shown: &str| {
        let kept = Phrase::parse(TWELVE).unwrap();
        let codes = indexes_of(&kept, 12);
        let check = EncodedBackupCheck::new(EncodedOriginal {
            phrase: Phrase::parse(shown).unwrap(),
            form: Form::English,
            mode: Mode::Direct,
            codes: Indexes::new(codes),
            dates: Dates::new(&[]),
            repair: None,
        });
        let written = WrittenBackup {
            backup: TWELVE,
            dates: None,
        };
        let result = check.check(written).unwrap();
        result.finding.map(|finding| finding.kind)
    };
    assert_eq!(check(TWELVE), None);
    let zoo = "zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo wrong";
    assert_eq!(check(zoo), Some(FindingKind::OtherPhrase));
}

#[test]
fn a_list_holds_its_most_candidates_and_a_key_of_another_alphabet_is_refused() {
    let most = MAX_CANDIDATE_RECORDS as u64;
    assert!(candidate_list_holds(most));
    assert!(!candidate_list_holds(most + 1));
    // The key of the published tests of age; then with a letter Bech32 has not.
    let key = "age1zvkyg2lqzraa2lnjvqej32nkuu0ues2s82hzrye869xeexvn73equnujwj";
    assert!(Recipient::parse(key).is_ok());
    assert!(Recipient::parse(&key.to_uppercase()).is_ok());
    assert!(Recipient::parse(&key.replace("zvk", "bvk")).is_err());
    assert!(Recipient::parse(&key[..61]).is_err());
}

#[test]
fn a_group_asks_for_no_more_shares_than_it_has() {
    assert!(is_recorded_quorum(1, 1) && is_recorded_quorum(16, 16));
    assert!(!is_recorded_quorum(0, 1) && !is_recorded_quorum(3, 2));
    assert!(!is_recorded_quorum(2, 17));
}
