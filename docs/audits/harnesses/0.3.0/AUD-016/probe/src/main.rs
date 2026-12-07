use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use mnemocode::candidates::list::PhraseList;
use mnemocode::forms::Form;
use mnemocode::recovery::shares::flow::PhrasesFound;
use mnemocode::recovery::shares::repair::variants;
use mnemocode::sskr::repair::places_within;
use mnemocode::sskr::restore::ShareSet;

const FIRST: &str = "ur:sskr/gowkaeaeadaetkdrcllgcawmgofzrogwmolfurssfwaatldazcwy";
const SECOND: &str = "ur:sskr/gowkaeaeadadrohemhlsgefpotadpsrdwfetjkktfrjyrfeehfeh";

fn panics(call: impl FnOnce()) -> bool {
    catch_unwind(AssertUnwindSafe(call)).is_err()
}

fn main() {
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
            let _ = places_within(&[(0, 0), (1, 1)], 10);
        })
    );
    let set = ShareSet::restore(&[FIRST, SECOND], None).expect("public SSKR vector");
    let found = PhrasesFound {
        phrases: Vec::new(),
        sets: vec![Rc::new(set)],
        matches: 0,
        listed: PhraseList::new(),
    };
    println!(
        "variants empty-places panic: {}",
        panics(|| {
            let _ = variants(&found, &[], None);
        })
    );
}
