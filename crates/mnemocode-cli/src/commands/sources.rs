//! Checks of the options that a command needs, told from the options alone.

use mnemocode::backup::re_encoding::ReEncodingError;
use mnemocode::modes::Mode;

use crate::gate::Stop;

/// Refuses a last word given where `mode` gives one phrase. A backup of the Original Seedshift may
/// give two once its codes prove valid, as the phrase that shares restore always is (AUD-029-FUN012).
pub(crate) fn check_last_word_taken(mode: Mode, given: bool) -> Result<(), Stop> {
    if given && !mode.for_valid_codes().gives_several() {
        return Err(ReEncodingError::LastWordNotTaken.into());
    }
    Ok(())
}
