//! The hidden QR export choice, shared by phrase, share and arbitrary-record exports.
use super::resolved;
use super::saving::{ResultName, save_output};
use crate::args::{ArgsError, Parsed, is_on, value};
use crate::gate::Stop;
use crate::input::{InputError, read_input_text};
use crate::os;
use crate::output::shown_path;
use crate::terminal::saved;
use mnemocode::qr::{self, QrError};
use mnemocode::secret::SecretBytes;
use mnemocode::text::limits::InputTooLarge;
use mnemocode_cards::details::card_identity;
use mnemocode_cards::settings::CardProfile;

use crate::os::SystemRandom;

const DEFAULT_VISIBLE: &str = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Design collection\r\nEND:VCARD";
/// The options for wrapping an existing exact record without changing its encoding.
pub(crate) const OPEN_OPTIONS: [&str; 2] = ["qr-file", "output"];

pub(crate) const OPTIONS: [&str; 4] = ["input-file", "qr-text", "qr", "qr-hidden"];

/// The text that ordinary scanners show of a hidden QR code.
fn shown_text(parsed: &Parsed) -> &str {
    value(parsed, "qr-text").unwrap_or(DEFAULT_VISIBLE)
}

/// A plain QR, or an exact hidden record with the chosen public text.
pub(crate) fn image(parsed: &Parsed, record: &str) -> Result<SecretBytes, QrError> {
    if is_on(parsed, "qr-hidden") {
        qr::hidden::png(shown_text(parsed), record)
    } else {
        qr::png(record)
    }
}

/// The most bytes of a record that qr-hide reads.
const MOST_RECORD_BYTES: usize = 4096;
/// The record of qr-hide in its messages.
const RECORD: &str = "The hidden record";

/// The checks of qr-hide's options before its image is reserved. The record is secret and read
/// only later; its size, which its file tells, says already where it cannot fit beside the text.
pub(crate) fn check(parsed: &Parsed) -> Result<(), Stop> {
    let input = required(parsed)?;
    check_shown_text(parsed)?;
    if input == "-" {
        return Ok(());
    }
    let bytes = match os::look_at_file(&resolved(input)) {
        Ok(os::FileLook::File { bytes, .. }) => bytes,
        // As its read refuses it.
        Ok(os::FileLook::Folder) => {
            return Err(InputError::File(os::FileError::Unreadable(RECORD)).into());
        }
        _ => return Ok(()),
    };
    let bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
    if bytes == 0 {
        return Err(QrError::Empty.into());
    }
    if bytes > MOST_RECORD_BYTES {
        return Err(InputError::File(os::FileError::TooLarge(InputTooLarge::new(
            RECORD,
            MOST_RECORD_BYTES,
        )))
        .into());
    }
    if !qr::hidden::fits(shown_text(parsed).len(), bytes) {
        return Err(QrError::TooLarge.into());
    }
    Ok(())
}

/// Refuses an empty --qr-text, which no QR code can show, before any file is made.
fn check_shown_text(parsed: &Parsed) -> Result<(), Stop> {
    if shown_text(parsed).is_empty() {
        return Err(QrError::Empty.into());
    }
    Ok(())
}

/// The file of the record, where the image is named too: qr-hide needs both.
fn required(parsed: &Parsed) -> Result<&str, Stop> {
    let input = value(parsed, "input-file")
        .ok_or_else(|| ArgsError::Required("--input-file PATH".to_owned()))?;
    if value(parsed, "qr").is_none() {
        return Err(ArgsError::Required("--qr PATH".to_owned()).into());
    }
    Ok(input)
}

/// Wrap an already protected record or a SeedStitch legend in a separate QR image.
pub(crate) fn run(parsed: &Parsed) -> Result<(), Stop> {
    let input = required(parsed)?;
    let record = read_input_text(input, RECORD, MOST_RECORD_BYTES)?;
    let image = qr::hidden::png(shown_text(parsed), record.as_str())?;
    let at = save_output(
        &mut parsed.clone(),
        "qr",
        ResultName::one("The QR code"),
        |path| os::publish_new_file(&resolved(path), &image),
    )?;
    if let Some(path) = at {
        super::share_output::report_qr_verified(1);
        saved(&format!("Saved the QR code: {}", shown_path(&path)));
    }
    Ok(())
}

/// The options of a QR code image that hides the backup behind a business card that MnemoCode
/// invents, as cards invent their details: all that ordinary scanners show of it.
pub(crate) fn invented_card_options() -> Result<Vec<String>, Stop> {
    let card = card_identity(&mut SystemRandom, &CardProfile::default(), None)?.qr_contact();
    Ok(vec!["--qr-hidden".to_owned(), "--qr-text".to_owned(), card])
}

/// The image that qr-open reads, where the file of the record is named too: it needs both.
fn required_image(parsed: &Parsed) -> Result<&str, Stop> {
    let image =
        value(parsed, "qr-file").ok_or_else(|| ArgsError::Required("--qr-file PATH".to_owned()))?;
    if value(parsed, "output").is_none() {
        return Err(ArgsError::Required("--output PATH".to_owned()).into());
    }
    Ok(image)
}

/// The check of qr-open's options before its file is reserved.
pub(crate) fn check_open(parsed: &Parsed) -> Result<(), Stop> {
    required_image(parsed).map(|_| ())
}

/// Extract an exact record to a private file without interpreting its chosen representation.
pub(crate) fn open(parsed: &Parsed) -> Result<(), Stop> {
    let path = required_image(parsed)?;
    let file = crate::input::read_qr_bytes(&resolved(path), false)?;
    let record = qr::hidden::read_png(&file)?;
    let at = save_output(
        &mut parsed.clone(),
        "output",
        ResultName::one("The recovered record"),
        |path| os::publish_new_file(&resolved(path), record.as_bytes()),
    )?;
    if let Some(path) = at {
        saved(&format!(
            "Saved the recovered record: {}",
            shown_path(&path)
        ));
    }
    Ok(())
}

/// The outputs that hold a QR code image of their own.
const IMAGES: [&str; 2] = ["qr", "qr-dir"];
/// The outputs that print a QR code on their sheets.
const SHEETS: [&str; 3] = ["pdf", "images-dir", "cards-dir"];

/// Refuses options of a hidden QR code that would otherwise be ignored in silence; `on_sheets` says
/// whether the command's sheets print a QR code, as a cross-stitch pattern does not.
pub(crate) fn validate(parsed: &Parsed, on_sheets: bool) -> Result<(), Stop> {
    let named = |keys: &[&str]| keys.iter().any(|key| value(parsed, key).is_some());
    if value(parsed, "qr-text").is_some() && !is_on(parsed, "qr-hidden") {
        return Err(ArgsError::Required("--qr-hidden with --qr-text".to_owned()).into());
    }
    // The QR code of a sheet shows the contact printed on it, not this text.
    if value(parsed, "qr-text").is_some() && !named(&IMAGES) {
        return Err(ArgsError::Required("--qr or --qr-dir with --qr-text".to_owned()).into());
    }
    if is_on(parsed, "qr-hidden") && !named(&IMAGES) && !(on_sheets && named(&SHEETS)) {
        let wanted = if on_sheets {
            "a QR output destination"
        } else {
            "--qr or --qr-dir with --qr-hidden"
        };
        return Err(ArgsError::Required(wanted.to_owned()).into());
    }
    check_shown_text(parsed)
}
