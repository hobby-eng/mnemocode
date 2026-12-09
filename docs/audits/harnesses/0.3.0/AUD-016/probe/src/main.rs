//! AUD-016's observational probe of the public API: how the Unicode form reads and places a
//! comma and U+0085, and whether `places_within` and `variants` panic on a zero-count unit and an
//! empty places slice. Public values only; it prints what it finds and exits 0, or 1 when the
//! public SSKR vector does not restore.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use mnemocode::candidates::list::PhraseList;
use mnemocode::forms::Form;
use mnemocode::recovery::shares::flow::PhrasesFound;
use mnemocode::recovery::shares::repair::variants;
use mnemocode::sskr::repair::places_within;
use mnemocode::sskr::restore::ShareSet;

/// The first share of the public SSKR vector.
const FIRST: &str = "ur:sskr/gowkaeaeadaetkdrcllgcawmgofzrogwmolfurssfwaatldazcwy";
/// The second share of the public SSKR vector.
const SECOND: &str = "ur:sskr/gowkaeaeadadrohemhlsgefpotadpsrdwfetjkktfrjyrfeehfeh";

/// Whether `call` panics.
fn panics(call: impl FnOnce()) -> bool {
    catch_unwind(AssertUnwindSafe(call)).is_err()
}

/// Prints each observation.
fn main() -> std::process::ExitCode {
    let read = Form::Unicode.read("7684,5728");
    let places = Form::Unicode.places("7684,5728");
    println!("unicode comma read: {}", read.is_ok());
    println!("unicode comma places refused: {}", places.is_err());
    let next = Form::Unicode.read("7684\u{85}5728");
    let next_places = Form::Unicode.places("7684\u{85}5728");
    println!("unicode NEL read refused: {}", next.is_err());
    println!("unicode NEL places accepted: {}", next_places.is_ok());
    println!(
        "places_within zero-count panic: {}",
        panics(|| {
            let _places = places_within(&[(0, 0), (1, 1)], 10);
        })
    );
    let Ok(set) = ShareSet::restore(&[FIRST, SECOND], None) else {
        eprintln!("the public SSKR vector did not restore");
        return std::process::ExitCode::FAILURE;
    };
    let found = PhrasesFound {
        phrases: Vec::new(),
        sets: vec![Rc::new(set)],
        matches: 0,
        listed: PhraseList::new(),
    };
    println!(
        "variants empty-places panic: {}",
        panics(|| {
            let _variants = variants(&found, &[], None);
        })
    );
    std::process::ExitCode::SUCCESS
}
