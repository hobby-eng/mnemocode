//! Whether the options name the secret that a command needs, told from the options alone, before its
//! outputs are made: a refusal then leaves no empty file behind (AUD-029-FUN007). What a file holds
//! is known only once it is read, after them.

use mnemocode::backup::re_encoding::ReEncodingError;
use mnemocode::modes::Mode;

use super::given::{ENCODED_SOURCE, GivenError, PHRASE_SOURCE};
use super::share_repair::{SHARE_SOURCE_OPTIONS, ShareSourceError};
use crate::args::{Parsed, is_on};
use crate::gate::Stop;

/// How many of `keys` are given; none counts where the private screen asks for the secret.
fn given(parsed: &Parsed, keys: &[&str]) -> Option<usize> {
    let count = keys.iter().filter(|key| parsed.contains_key(**key)).count();
    (!is_on(parsed, "ask-secrets")).then_some(count)
}

/// Refuses a command without a seed phrase.
pub(crate) fn check_phrase_source(parsed: &Parsed) -> Result<(), Stop> {
    if given(parsed, &["mnemonic", "mnemonic-file"]) == Some(0) {
        let (subject, _, sources) = PHRASE_SOURCE;
        return Err(GivenError::NoSource(subject, sources).into());
    }
    Ok(())
}

/// Refuses a command without an encoded seed phrase, or with a QR image beside a text.
pub(crate) fn check_encoded_source(parsed: &Parsed) -> Result<(), Stop> {
    let texts = given(parsed, &["input", "input-file"]);
    let images = given(parsed, &["qr-file"]);
    match (texts, images) {
        (Some(0), Some(0)) => {
            let (subject, _, sources) = ENCODED_SOURCE;
            Err(GivenError::NoSource(subject, sources).into())
        }
        (Some(1..), Some(1..)) => Err(GivenError::OneEncodedSource.into()),
        _ => Ok(()),
    }
}

/// Refuses a command without a share.
pub(crate) fn check_share_source(parsed: &Parsed) -> Result<(), Stop> {
    if given(parsed, &SHARE_SOURCE_OPTIONS) == Some(0) {
        return Err(ShareSourceError::NoShare.into());
    }
    Ok(())
}

/// Refuses a last word given where `mode` gives one phrase. A backup of the Original Seedshift may
/// give two once its codes prove valid, as the phrase that shares restore always is (AUD-029-FUN012).
pub(crate) fn check_last_word_taken(mode: Mode, given: bool) -> Result<(), Stop> {
    if given && !mode.for_valid_codes().gives_several() {
        return Err(ReEncodingError::LastWordNotTaken.into());
    }
    Ok(())
}
