//! The repair words' entries of the memory scan: the codes with their repair words, their record,
//! the codes read back through them and the backup checked with them.

use wasm_bindgen::JsValue;

use super::{Given, Met, SHARE_READER, js};
use crate::phrase::EncodedBackup;
use crate::recovery::{ReadBackup, check_backup};

/// The repair words of `backup`, in `form` and `mode`, of `phrase`: the codes with them, their
/// record, and the codes read back through them.
pub(super) fn repair_entries(
    backup: &EncodedBackup,
    (form, mode): (&str, &str),
    given: Given<'_>,
    met: &mut Met,
) {
    let phrase = given.phrase;
    if let Some(record) = met.ok("repair record", backup.repair_record(6.0))
        && let Some((_, codes)) = record.rsplit_once(':')
    {
        met.text(codes);
    }
    let Some(codes) = met.ok("repair codes", backup.repair_codes(3.0)) else {
        return;
    };
    met.text(&codes);
    let words = phrase.split_whitespace().count() as f64;
    let read = ReadBackup::repaired(js(&codes), js(mode), js(form), words, 3.0);
    if let Some(reading) = met.ok("repaired reading", read) {
        drop(reading);
        met.returned("drop of a decoding");
    }
    // The same codes with nothing said of the repair words.
    let read = ReadBackup::read(js(&codes), false, js(SHARE_READER), f64::NAN);
    if let Some(reading) = met.ok("unsaid reading", read) {
        met.ok("unsaid repair", reading.unsaid_repair(js(form)));
        met.ok("unsaid repair mode", reading.unsaid_repair_mode(js(form)));
        drop(reading);
        met.returned("drop of a decoding");
    }
    // The check of the backup written down with its repair words.
    let dates = || {
        if mode == "direct" {
            JsValue::UNDEFINED
        } else {
            js(given.dates)
        }
    };
    let checked = check_backup(
        js(phrase),
        js(form),
        js(mode),
        dates(),
        js(&codes),
        dates(),
        Some(3.0),
    );
    met.ok("check repair backup", checked);
}
