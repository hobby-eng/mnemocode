//! The library's working copies of word indexes, as wide as `usize` or as `u16`, of the shifts
//! the dates give, of the years of a date pattern, of the dates a search walks, of the words a
//! place allows and of the codes of backups and shares as text are wiped where they end, also in a
//! host that does not register the zeroing allocator (CORE-24, AUD-013-SEC006, AUD-017-SEC004,
//! AUD-018-SEC004, AUD-028-SEC001).
//!
//! Its reach is narrow: the paths named here, with the values marked; blocks of bytes, `u16` or
//! `usize` alignment up to 4,096 bytes only; nothing on the stack or in registers; and nothing that
//! third-party code keeps. A path that passes is not shown to leave no copy elsewhere.
//! How the freed blocks are looked at: tests/common/freed_blocks.rs.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#![cfg(target_endian = "little")]

mod common;
#[path = "common/freed_blocks.rs"]
mod freed_blocks;

use common::CountingRandom;
use freed_blocks::{WORDS, found_during, looked, mark, mark_text};
use mnemocode::bip39::phrase::Phrase;
use mnemocode::bip39::table::{Lookup, english, lookup};
use mnemocode::dates::answer::DatesAnswer;
use mnemocode::dates::{Date, Dates, derive_shifts, parse_date_pattern};
use mnemocode::forms::Form;
use mnemocode::modes::Mode;
use mnemocode::modes::seedshift::{self, Indexes};
use mnemocode::recovery::backup_check::{EncodedBackupCheck, EncodedOriginal, WrittenBackup};
use mnemocode::recovery::date_search::decoding_sample;
use mnemocode::recovery::marked::MissingCodes;
use mnemocode::recovery::places::word_place_of;
use mnemocode::sskr::forms::{ShareFormat, read_share};
use mnemocode::sskr::joint::plan_joint_repair;
use mnemocode::sskr::repair::read_repairable_share;
use mnemocode::sskr::split::{split, split_backup};

/// A library path to run while freed blocks are looked at.
type Work<'a> = Box<dyn FnOnce() + 'a>;

#[test]
fn working_copies_of_word_indexes_are_wiped_where_they_end() {
    // The phrase of the counting entropy 00 01 … 0f, a public fixture: indexes far from zero.
    let entropy: Vec<u8> = (0..16).collect();
    let phrase = Phrase::of_entropy(&entropy).expect("the counting phrase");
    let wide: Vec<usize> = (0..WORDS)
        .map(|place| phrase.index(place).expect("a word"))
        .collect();
    mark(&wide);
    let narrow: Vec<u16> = wide
        .iter()
        .map(|&index| u16::try_from(index).expect("a word index"))
        .collect();
    // The positive control: a copy dropped without a wipe is found.
    let unwiped = found_during(|| {
        let copy: Vec<usize> = narrow.iter().map(|&index| usize::from(index)).collect();
        drop(std::hint::black_box(copy));
    });
    assert_eq!(unwiped, 1);
    // The one way every library path takes to widen the indexes, and the paths through it.
    let paths: [(&str, Work<'_>); 4] = [
        (
            "Phrase::of_word_numbers",
            Box::new(|| drop(Phrase::of_word_numbers(&narrow).expect("a phrase"))),
        ),
        (
            "Mode::check_codes",
            Box::new(|| {
                Mode::Seedshift
                    .check_codes(&Indexes::new(narrow.clone()))
                    .expect("codes that keep the checksum");
            }),
        ),
        (
            "Mode::undo",
            Box::new(|| drop(Mode::Direct.undo(&Indexes::new(narrow.clone()), &[]))),
        ),
        (
            "split_backup",
            Box::new(|| {
                drop(split_backup(
                    &phrase,
                    Mode::Direct,
                    &[],
                    2,
                    3,
                    &mut CountingRandom(0),
                ));
            }),
        ),
    ];
    for (path, work) in paths {
        assert_eq!(found_during(work), 0, "{path}");
    }
    // The indexes as u16 too: a copy left is found, the Seedshift's own are not (AUD-017-SEC004).
    let dates = [
        Date::new(2001, 1, 2).expect("a date"),
        Date::new(2026, 9, 23).expect("a date"),
    ];
    assert_eq!(
        found_during(|| drop(std::hint::black_box(narrow.clone()))),
        1
    );
    let masked = || {
        drop(Mode::Seedshift.encode(&phrase, &dates));
        drop(Mode::SeedshiftLegacy.encode(&phrase, &dates));
    };
    assert_eq!(found_during(masked), 0, "Seedshift indexes");
    // Decoding gives the indexes back: the copies it makes on the way are wiped too.
    let shifted = Mode::Seedshift
        .encode(&phrase, &dates)
        .expect("encoded")
        .shifted;
    let decoded = || drop(Mode::Seedshift.undo(&shifted, &dates));
    assert_eq!(found_during(decoded), 0, "Seedshift decode");
    // Refused after the indexes were copied, for more dates than the phrase takes: wiped too.
    let too_many: Vec<Date> = (1..=5)
        .map(|day| Date::new(2001, 1, day).expect("a date"))
        .collect();
    let refused = || assert!(seedshift::mask(&phrase, &too_many).is_err());
    assert_eq!(found_during(refused), 0, "a refused Seedshift");
    // The shifts the dates give, the same way.
    let shifts = [2001, 1, 2, 2026, 9, 23, 2001, 1, 2, 2026, 9, 23];
    mark(&shifts.map(usize::from));
    let left: Vec<u16> = shifts.to_vec();
    assert_eq!(found_during(|| drop(std::hint::black_box(left))), 1);
    assert_eq!(
        found_during(|| drop(derive_shifts(&dates, WORDS))),
        0,
        "derive_shifts"
    );
    assert_eq!(found_during(masked), 0, "Seedshift shifts");
    dates_of_patterns_and_words_of_places(&phrase);
    codes_of_backups(&phrase, &narrow);
    codes_of_shares(&phrase);
    // A word looked up, as it is typed (AUD-028-SEC001).
    mark_text("abstract");
    let looked_up = || drop(lookup(Lookup::Word, " Abstract ").expect("a word"));
    assert_eq!(found_during(looked_up), 0, "a word looked up");
    assert!(looked() > 1);
}

/// `text` in units of `width` symbols, spaces and # left out.
fn units_of(text: &str, width: usize) -> Vec<String> {
    let symbols: Vec<char> = text
        .chars()
        .filter(|symbol| !matches!(symbol, ' ' | '#'))
        .collect();
    symbols
        .chunks(width)
        .map(|unit| unit.iter().collect())
        .collect()
}

/// The codes of a backup read with a mark among them and compared with what was written: a unit of
/// each form is looked for, as Color Unicode codes stand for colors on the way (AUD-028-SEC001).
/// Unicode codes are left out: each is compared with those of all words, so that finding one in
/// freed memory tells nothing.
fn codes_of_backups(phrase: &Phrase, indexes: &[u16]) {
    let forms = [(Form::ColorsUnicode, 4), (Form::Colors, 6)];
    let written = forms.map(|(form, width)| {
        let codes = form.codes(indexes).expect("codes");
        (form, units_of(codes.as_str(), width))
    });
    for (marked_form, units) in &written {
        mark_text(&units[2]);
        for (form, units) in &written {
            let typed = units.join(" ");
            let mut unread = units.clone();
            if let Some(last) = unread.last_mut() {
                *last = "?".to_owned();
            }
            let unread = unread.join(" ");
            let read = || drop(MissingCodes::read(&unread, *form, Mode::Direct).expect("marked"));
            assert_eq!(found_during(read), 0, "{marked_form:?}: {form:?} marked");
            let check = EncodedBackupCheck::new(EncodedOriginal {
                phrase: Phrase::of_word_numbers(indexes).expect("a phrase"),
                form: *form,
                mode: Mode::Direct,
                codes: Indexes::new(indexes.to_vec()),
                dates: Dates::new(&[]),
                repair: None,
            });
            let backup = WrittenBackup {
                backup: &typed,
                dates: None,
            };
            let compared = || drop(check.check(backup).expect("a check"));
            let found = found_during(compared);
            assert_eq!(found, 0, "{marked_form:?}: {form:?} checked");
        }
    }
    assert_eq!(phrase.text().as_str().split(' ').count(), WORDS);
}

/// Shares read, repaired alone and repaired together, in every format (AUD-028-SEC001).
fn codes_of_shares(phrase: &Phrase) {
    let shares = split(phrase, 2, 3, &mut CountingRandom(7)).expect("shares");
    for format in ShareFormat::ALL {
        let text = format.write(&shares[0]).as_str().to_owned();
        let other = format.write(&shares[1]).as_str().to_owned();
        let (units, marked) = match format {
            ShareFormat::Ur => {
                let end = text.len() - 8;
                let marked = format!("{}?{}", &text[..end], &text[end + 2..]);
                (vec![text[24..36].to_owned(); 3], marked)
            }
            // A number of a byte is too short to be told from another.
            ShareFormat::Indexes => continue,
            ShareFormat::Words => {
                let units: Vec<String> = text.split(' ').map(str::to_owned).collect();
                let mut marked = units.clone();
                marked[12] = "?".to_owned();
                (units, marked.join(" "))
            }
            _ => {
                let width = if format == ShareFormat::Colors { 6 } else { 4 };
                let units = units_of(&text, width);
                let mut marked = units.clone();
                marked[units.len() - 2] = "?".to_owned();
                (units, marked.join(" "))
            }
        };
        mark_text(&units[units.len() / 2]);
        let read = || drop(read_share(&text).expect("a share"));
        assert_eq!(found_during(read), 0, "{format:?} read");
        let alone = || drop(read_repairable_share(&marked));
        assert_eq!(found_during(alone), 0, "{format:?} repaired alone");
        let records = [marked.clone(), other];
        let together = || drop(plan_joint_repair(&records, None).expect("a plan"));
        assert_eq!(found_during(together), 0, "{format:?} repaired together");
    }
}

/// The years of a date pattern, the dates a search walks and the words a place allows, each with
/// a copy left as a control, on the way that ends well and on one refused part way
/// (AUD-018-SEC004). Run from the one test, as the mark is shared.
fn dates_of_patterns_and_words_of_places(phrase: &Phrase) {
    mark(&[2005, 2015, 2025, 2035]);
    let years: Vec<u16> = vec![2005, 2015, 2025, 2035];
    assert_eq!(found_during(|| drop(std::hint::black_box(years))), 1);
    let pattern = || drop(parse_date_pattern("??-??-20?5").expect("a pattern"));
    assert_eq!(found_during(pattern), 0, "a date pattern");
    // Refused once its parts are read: February has no day 31.
    let refused = || assert!(parse_date_pattern("31-02-20?5").is_err());
    assert_eq!(found_during(refused), 0, "a refused date pattern");
    // A date as u16 values: its year, then its month and its day.
    let january = |day: usize| 1 + (day << 8);
    mark(&[2005, january(1), 2005, january(2)]);
    let dates: Vec<Date> = (1..=4)
        .map(|day| Date::new(2005, 1, day).expect("a date"))
        .collect();
    assert_eq!(found_during(|| drop(std::hint::black_box(dates))), 1);
    let answer = DatesAnswer::parse("0?-01-2005 02-03-2004", Some(WORDS), true).expect("dates");
    let searched =
        || assert!(decoding_sample(Mode::Seedshift, &answer, WORDS).expect("a search") > 0);
    assert_eq!(found_during(searched), 0, "a date search");
    // The complete dates typed beside a pattern, as they are read.
    let month_and_day = |month: usize, day: usize| month + (day << 8);
    mark(&[2004, month_and_day(3, 2), 2007, month_and_day(6, 5)]);
    let typed = || {
        let line = "02-03-2004 05-06-2007 0?-01-2005";
        drop(DatesAnswer::parse(line, Some(WORDS), true).expect("dates"));
    };
    assert_eq!(found_during(typed), 0, "the typed dates");
    // The words of a place as typed, and refused at a later one.
    let indexes: Vec<usize> = (0..6)
        .map(|place| phrase.index(place).expect("a word"))
        .collect();
    mark(&indexes);
    let copy: Vec<u16> = indexes
        .iter()
        .map(|&index| u16::try_from(index).expect("a word index"))
        .collect();
    assert_eq!(found_during(|| drop(std::hint::black_box(copy))), 1);
    let typed: Vec<&str> = indexes.iter().map(|&index| english()[index]).collect();
    let alternatives = typed.join("|");
    let place = || drop(word_place_of(&alternatives, 1).expect("a place"));
    assert_eq!(found_during(place), 0, "a place's words");
    let unknown = format!("{alternatives}|notaword");
    let refused = || assert!(word_place_of(&unknown, 1).is_err());
    assert_eq!(found_during(refused), 0, "a refused place");
    // The words a prefix allows.
    let starting: Vec<usize> = (0..english().len())
        .filter(|&index| english()[index].starts_with("pr"))
        .collect();
    mark(&starting);
    let prefix = || drop(word_place_of("pr*", 1).expect("a prefix"));
    assert_eq!(found_during(prefix), 0, "a prefix's words");
}
