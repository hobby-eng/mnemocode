//! Every reader of typed or pasted text: phrases, codes, records, shares and typed share sets,
//! dates, legends and the line they decode to, wallet keys and addresses, word-search patterns, a
//! backup read as Decode reads it and a written backup checked. Nothing may panic, whatever the
//! text.
#![no_main]
#![expect(
    clippy::disallowed_types,
    reason = "libfuzzer-sys's fuzz_target! opens its crash file with std::fs::File, not the CLI"
)]

use libfuzzer_sys::fuzz_target;
use std::sync::OnceLock;

use mnemocode::backup::Backup;
use mnemocode::backup::record::{Layout, parse_record};
use mnemocode::bip39::phrase::Phrase;
use mnemocode::dates::Dates;
use mnemocode::dates::answer::DatesAnswer;
use mnemocode::forms::Form;
use mnemocode::forms::detection::detect;
use mnemocode::modes::Mode;
use mnemocode::recovery::marked::MissingCodes;
use mnemocode::recovery::backup_check::{
    EncodedBackupCheck, EncodedOriginal, WrittenBackup, WrittenCodes,
};
use mnemocode::recovery::places::{WordSearch, word_place_of};
use mnemocode::recovery::reading::{BackupReading, ReadingRules};
use mnemocode::repair::Redundancy;
use mnemocode::sskr::forms::read_share;
use mnemocode::sskr::repair::read_repairable_share;
use mnemocode::sskr::typed::ShareInput;
use mnemocode::wallet::coins::{COINS, parse_any};
use mnemocode::wallet::evidence::{
    KeyNetwork, bitcoin_address_on, parse_compressed_public_key, parse_extended_public_key,
    parse_master_fingerprint, wif_public_key,
};

const FORMS: [Form; 5] = [
    Form::English,
    Form::Indexes,
    Form::Unicode,
    Form::ColorsUnicode,
    Form::Colors,
];
const MODES: [Mode; 4] = [
    Mode::Direct,
    Mode::Seedshift,
    Mode::SeedshiftLegacy,
    Mode::SeedshiftLegacyValid,
];

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let _ = Phrase::parse(text);
    let _ = detect(text);
    let _ = parse_record(text);
    let _ = Form::of_places(text);
    for form in FORMS {
        let _ = form.read(text);
        let _ = form.places(text);
        for mode in MODES {
            let _ = Backup::read(text, form, mode);
            let _ = MissingCodes::read(text, form, mode);
        }
    }
    let _ = read_share(text);
    let _ = read_repairable_share(text);
    let _ = DatesAnswer::parse(text, Some(12), true);
    let _ = DatesAnswer::parse(text, None, false);
    let _ = parse_master_fingerprint(text);
    let _ = mnemocode_embroidery::legend::parse(text);
    // The wallet evidence a person types: keys and addresses of every coin of the build.
    let _ = parse_any(text);
    for coin in COINS {
        let _ = coin.parse(text);
    }
    for network in [KeyNetwork::Mainnet, KeyNetwork::Testnet] {
        let _ = parse_extended_public_key(text, network);
        let _ = wif_public_key(text, network);
        let _ = bitcoin_address_on(text, network);
    }
    let _ = parse_compressed_public_key(text);
    // The patterns of a word search, and a word's place.
    let _ = WordSearch::unknown_words(text);
    let _ = WordSearch::missing_word(text);
    for position in [0, 1, 11, 23, 24] {
        let _ = word_place_of(text, position);
    }
    // A backup read as Decode reads it.
    for (seedshift_only, words) in [
        (false, None),
        (false, Some(12)),
        (false, Some(24)),
        (true, None),
    ] {
        let rules = ReadingRules {
            seedshift_only,
            share_reader: "files",
            words,
        };
        let _ = BackupReading::of(text, rules);
    }
    // A legend line decoded into the record or the share it holds.
    let _ = mnemocode_embroidery::phrase::record_of_legend(text);
    let _ = mnemocode_embroidery::phrase::share_of_legend(text);
    // A backup as written down, read with and without repair words, and checked whole.
    for form in FORMS {
        for mode in MODES {
            let _ = WrittenCodes::read(text, form, mode);
        }
    }
    for (words, redundancy) in [(12, Redundancy::Three), (24, Redundancy::Six)] {
        let layout = Layout { words, redundancy };
        let _ = WrittenCodes::read_repaired(text, Form::English, Mode::Direct, layout);
    }
    let _ = written_check().check(WrittenBackup {
        backup: text,
        dates: Some(text),
    });
    // Shares typed one by one or pasted together.
    let _ = ShareInput::parts_of_text(text);
    let mut shares = ShareInput::new("decode");
    let _ = shares.shares_of_text(text, "The share");
    let _ = shares.shares_of_answer(text, false);
    let _ = shares.add(&[text]);
    let _ = shares.read_problem(0, text);
});

/// The check of the public phrase's backup in Direct, made once.
fn written_check() -> &'static EncodedBackupCheck {
    static CHECK: OnceLock<EncodedBackupCheck> = OnceLock::new();
    CHECK.get_or_init(|| {
        let phrase = Phrase::parse(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
        )
        .expect("the public phrase");
        let codes = Mode::Direct.encode(&phrase, &[]).expect("Direct").shifted;
        EncodedBackupCheck::new(EncodedOriginal {
            phrase,
            form: Form::English,
            mode: Mode::Direct,
            codes,
            dates: Dates::new(&[]),
            repair: None,
        })
    })
}
