//! Whether the options name the secret that a command needs, told from the options alone, before its
//! outputs are made: a refusal then leaves no empty file behind (AUD-029-FUN007). What a file holds
//! is known only once it is read, after them.

use mnemocode::backup::re_encoding::ReEncodingError;
use mnemocode::modes::Mode;

use super::given::{
    ENCODED_SOURCE, GivenError, PHRASE_SECRET_OPTIONS, PHRASE_SOURCE, assert_one_encoded_source,
};
use super::share_repair::{SHARE_SOURCE_OPTIONS, ShareSourceError};
use crate::args::{Parsed, assert_asked_not_given, is_on, values};
use crate::gate::Stop;

/// Whether none of `keys` is given and the private screen does not ask for the secret either.
fn none_given(parsed: &Parsed, keys: &[&str]) -> bool {
    !is_on(parsed, "ask-secrets") && !keys.iter().any(|key| parsed.contains_key(*key))
}

/// Refuses a command without a seed phrase, or with one beside the private screen.
pub(crate) fn check_phrase_source(parsed: &Parsed) -> Result<(), Stop> {
    assert_asked_not_given(parsed, &PHRASE_SECRET_OPTIONS)?;
    if none_given(parsed, &PHRASE_SECRET_OPTIONS) {
        let (subject, _, sources) = PHRASE_SOURCE;
        return Err(GivenError::NoSource(subject, sources).into());
    }
    Ok(())
}

/// Refuses a command without an encoded seed phrase, or with a QR image beside a text.
pub(crate) fn check_encoded_source(parsed: &Parsed) -> Result<(), Stop> {
    assert_one_encoded_source(parsed)?;
    if none_given(parsed, &["input", "input-file", "qr-file"]) {
        let (subject, _, sources) = ENCODED_SOURCE;
        return Err(GivenError::NoSource(subject, sources).into());
    }
    Ok(())
}

/// Refuses a command without a share, with one beside the private screen, or with two sources that
/// both read standard input.
pub(crate) fn check_share_source(parsed: &Parsed) -> Result<(), Stop> {
    assert_asked_not_given(parsed, &SHARE_SOURCE_OPTIONS)?;
    if none_given(parsed, &SHARE_SOURCE_OPTIONS) {
        return Err(ShareSourceError::NoShare.into());
    }
    let files = values(parsed, "share-file");
    if files.iter().filter(|path| **path == "-").count() > 1 {
        return Err(ShareSourceError::StandardInputOnce.into());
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
