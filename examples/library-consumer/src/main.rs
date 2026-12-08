//! Restores the published SSKR vector through the library, as an application outside this
//! workspace builds it: exit 0 where the shares give the public test phrase, as the workspace's
//! own tests have them give it, and 1 otherwise.

use std::process::ExitCode;

use mnemocode::sskr::restore::ShareSet;

/// The two shares of the published vector (vectors/ts-0.1.0/recovery-v1.json).
const SHARES: [&str; 2] = [
    "ur:sskr/gowkaeaeadaetkdrcllgcawmgofzrogwmolfurssfwaatldazcwy",
    "ur:sskr/gowkaeaeadadrohemhlsgefpotadpsrdwfetjkktfrjyrfeehfeh",
];

/// The public test phrase they hold.
const PHRASE: &str =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

fn main() -> ExitCode {
    match ShareSet::restore(&SHARES, None) {
        Ok(set) if set.phrase().text().as_str() == PHRASE => {
            println!("the published shares give the public test phrase");
            ExitCode::SUCCESS
        }
        Ok(_) => {
            eprintln!("the published shares gave another phrase");
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("the published shares were refused: {error}");
            ExitCode::FAILURE
        }
    }
}
