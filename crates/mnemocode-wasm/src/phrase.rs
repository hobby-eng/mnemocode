//! The phrase part for a page (`browser-phrase`): a seed phrase encoded as a backup in one form and
//! mode, the form that typed text most likely is, the master fingerprint of a phrase, and the
//! part's self-check. The phrase, the dates and the passphrase cross as text, as the page holds
//! them, in `JsValue`s that Rust reads (ARCHITECTURE.md §6); the copies are wiped once an entry
//! returns, and the stack after it.

use mnemocode::backup::record::{Layout, serialize_repair_record};
use mnemocode::backup::{Backup, Encoding};
use mnemocode::bip32::{ExtendedKey, fingerprint_hex};
use mnemocode::bip39::phrase::Phrase;
use mnemocode::bip39::table::english;
use mnemocode::checks::Part;
use mnemocode::forms::Form;
use mnemocode::modes::Mode;
use mnemocode::repair::{Redundancy, RepairError, repair_words};
use wasm_bindgen::prelude::*;

use crate::host::{after_secret, name, optional_text, phrase_and_dates, refused, self_check, text};

/// A seed phrase encoded as a backup: its codes and its record, which hold the phrase masked or in
/// another form, and both fingerprints. The page frees it once the codes are shown or saved.
#[wasm_bindgen]
pub struct EncodedBackup {
    // Keep the large result below the scrubbed entry frame; unused enum payload bytes
    // must not travel through wasm-bindgen's by-value return and destructor frames.
    encoding: Box<Encoding>,
    original: String,
}

impl EncodedBackup {
    /// The codes with `repair` repair words after them, and the layout.
    fn with_repair(&self, repair: f64) -> Result<(String, Layout), JsValue> {
        let backup = &self.encoding.backup;
        let redundancy = Redundancy::of(crate::host::place(repair))
            .ok_or_else(|| refused(&RepairError::Count))?;
        let words = repair_words(backup.indexes(), backup.mode(), redundancy)
            .map_err(|refusal| refused(&refusal))?;
        let all: Vec<u16> = backup
            .indexes()
            .iter()
            .chain(words.iter())
            .copied()
            .collect();
        let all = mnemocode::secret::SecretVec::new(all);
        let codes = backup
            .form()
            .word_codes(&all)
            .ok_or_else(|| refused(&RepairError::Form))?;
        let layout = Layout {
            words: backup.words(),
            redundancy,
        };
        Ok((codes.as_str().to_owned(), layout))
    }

    /// [`EncodedBackup::encode`] of the text read: the form and the mode refused first.
    fn encode_text(form: &str, mode: &str, phrase: &str, dates: &str) -> Result<Self, JsValue> {
        let form = Form::named(form).map_err(|refusal| refused(&refusal))?;
        let mode = Mode::named(mode).map_err(|refusal| refused(&refusal))?;
        Backup::check_encodable(mode, Some(form)).map_err(|refusal| refused(&refusal))?;
        let (phrase, dates) = phrase_and_dates(phrase, dates)?;
        let encoding = Box::new(
            Backup::encode(&phrase, &dates, form, mode).map_err(|refusal| refused(&refusal))?,
        );
        let original = ExtendedKey::of_phrase(&phrase, "")
            .and_then(|key| key.fingerprint())
            .map_err(|refusal| refused(&refusal))?;
        Ok(Self {
            encoding,
            original: fingerprint_hex(original),
        })
    }
}

#[wasm_bindgen]
impl EncodedBackup {
    /// `phrase` encoded in `form` (its name, as `--format` takes it) with `mode` and `dates`, the
    /// dates typed as a line of them (undefined: none); the Original Seedshift's codes end with a
    /// last word that keeps the checksum. Refused as the library refuses the phrase, the dates, the
    /// form and the mode, and for a phrase or dates that are not text.
    pub fn encode(
        phrase: JsValue,
        dates: JsValue,
        form: JsValue,
        mode: JsValue,
    ) -> Result<EncodedBackup, JsValue> {
        after_secret(|| {
            Self::encode_text(
                &name(&form),
                &name(&mode),
                &text(&phrase)?,
                &optional_text(&dates)?,
            )
        })
    }

    /// The codes, as the form writes them.
    pub fn codes(&self) -> Result<String, JsValue> {
        after_secret(|| {
            self.encoding
                .backup
                .text()
                .map(|codes| codes.as_str().to_owned())
                .map_err(|refusal| refused(&refusal))
        })
    }

    /// The MNC1 record, which names the mode and the form.
    pub fn record(&self) -> Result<String, JsValue> {
        after_secret(|| {
            self.encoding
                .backup
                .record()
                .map(|record| record.as_str().to_owned())
                .map_err(|refusal| refused(&refusal))
        })
    }

    /// The codes followed by `repair` repair words (3 or 6), apart: for the modes direct and
    /// seedshift and the forms english, indexes and unicode.
    #[wasm_bindgen(js_name = repairCodes)]
    pub fn repair_codes(&self, repair: f64) -> Result<String, JsValue> {
        after_secret(|| self.with_repair(repair).map(|(codes, _)| codes))
    }

    /// The MNC2 record of the codes and `repair` repair words, which names the mode, the form, the
    /// words and the repair words.
    #[wasm_bindgen(js_name = repairRecord)]
    pub fn repair_record(&self, repair: f64) -> Result<String, JsValue> {
        after_secret(|| {
            let (codes, layout) = self.with_repair(repair)?;
            let backup = &self.encoding.backup;
            serialize_repair_record(backup.mode(), backup.form(), layout, &codes)
                .map_err(|refusal| refused(&refusal))
        })
    }

    /// The master fingerprint of the original phrase, with an empty BIP39 passphrase.
    #[wasm_bindgen(getter, js_name = originalFingerprint)]
    pub fn original_fingerprint(&self) -> String {
        self.original.clone()
    }

    /// The master fingerprint of the codes read as a phrase.
    #[wasm_bindgen(js_name = encodedFingerprint)]
    pub fn encoded_fingerprint(&self) -> Result<Option<String>, JsValue> {
        after_secret(|| {
            let fingerprint = self
                .encoding
                .backup
                .fingerprint()
                .map_err(|refusal| refused(&refusal))?;
            Ok(fingerprint.map(fingerprint_hex))
        })
    }

    /// The Original Seedshift's own last word, which Decode asks for to give the phrase back
    /// exactly; undefined in any other mode.
    #[wasm_bindgen(js_name = originalLastWord)]
    pub fn original_last_word(&self) -> Option<String> {
        after_secret(|| {
            self.encoding
                .original_last_word
                .map(|index| english()[usize::from(index)].to_owned())
        })
    }
}

/// The form that typed `codes` most likely is, by its name; refused for codes that are not text.
#[wasm_bindgen(js_name = likelyForm)]
pub fn likely_form(codes: JsValue) -> Result<String, JsValue> {
    after_secret(|| Ok(Form::likely(&text(&codes)?).name().to_owned()))
}

/// The master fingerprint of the text read.
fn fingerprint_of(phrase: &str, passphrase: &str) -> Result<String, JsValue> {
    let phrase = Phrase::parse(phrase).map_err(|refusal| refused(&refusal))?;
    ExtendedKey::of_phrase(&phrase, passphrase)
        .and_then(|key| key.fingerprint())
        .map(fingerprint_hex)
        .map_err(|refusal| refused(&refusal))
}

/// The master fingerprint of `phrase` with the BIP39 `passphrase` (undefined: empty), eight
/// hexadecimal digits.
#[wasm_bindgen(js_name = masterFingerprint)]
pub fn master_fingerprint(phrase: JsValue, passphrase: JsValue) -> Result<String, JsValue> {
    after_secret(|| fingerprint_of(&text(&phrase)?, &optional_text(&passphrase)?))
}

/// The phrase part's known answers: the startup cases, or with `full` every case.
#[wasm_bindgen(js_name = selfCheckPhrase)]
pub fn self_check_phrase(full: bool) -> Result<(), JsValue> {
    self_check(Part::Phrase, full)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mnemocode::self_check::vectors::{PUBLIC_FINGERPRINT, PUBLIC_MNEMONIC, PUBLIC_UNICODE};

    #[test]
    fn a_phrase_is_encoded_and_fingerprinted_as_the_library_does() {
        let backup = EncodedBackup::encode_text("unicode", "direct", PUBLIC_MNEMONIC, "").unwrap();
        assert_eq!(backup.codes().unwrap(), PUBLIC_UNICODE);
        assert_eq!(backup.original_fingerprint(), PUBLIC_FINGERPRINT);
        assert_eq!(
            backup.encoded_fingerprint().unwrap().as_deref(),
            Some(PUBLIC_FINGERPRINT)
        );
        assert!(backup.record().unwrap().starts_with("MNC1:direct:unicode:"));
        assert_eq!(
            fingerprint_of(PUBLIC_MNEMONIC, "").unwrap(),
            PUBLIC_FINGERPRINT
        );
        // Dates as the command line reads a typed line: apart at commas too.
        let masked = EncodedBackup::encode_text(
            "unicode",
            "seedshift",
            PUBLIC_MNEMONIC,
            "01-02-2020, 03-04-2021",
        )
        .unwrap();
        assert_ne!(masked.codes().unwrap(), PUBLIC_UNICODE);
        assert!(self_check_phrase(false).is_ok());
    }
}
