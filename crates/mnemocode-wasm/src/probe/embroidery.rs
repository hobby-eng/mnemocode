//! The embroidery's entries of the memory scan: a public phrase, masked with its dates and then
//! itself, hidden in a pattern of a public picture, its legend and its PDF given out, and the legend
//! read back, typed and from the PDF, as a page does.

use mnemocode_embroidery::phrase::masked_entropy;
use mnemocode_embroidery::sample::gradient_png;
use wasm_bindgen::JsValue;

use super::{Given, Met, js};
use crate::embroidery::{
    StitchPattern, StitchShares, read_stitch_legend, read_stitch_pdf, read_stitch_share_legend,
};
use crate::files::{BackupFiles, read_backup_file};
use crate::host::phrase_and_dates;

/// Stitches across the pattern: few, since the gate interprets the WebAssembly, and enough for a
/// legend of the phrase.
const STITCHES_ACROSS: f64 = 120.0;

/// Calls the secret entries of the embroidery on `given`'s phrase and dates; where the walk is
/// telling, it says the masked phrase's entropy, which the legend holds.
pub(super) fn embroidery_entries(given: Given<'_>, met: &mut Met) {
    if met.telling {
        let masked = phrase_and_dates(given.phrase, given.dates)
            .ok()
            .and_then(|(phrase, dates)| masked_entropy(&phrase, &dates).ok());
        match masked {
            Some(entropy) => met.bytes(entropy.bytes()),
            None => met.failed("masked entropy"),
        }
    }
    let made = StitchPattern::new(
        js(given.phrase),
        js(given.dates),
        &gradient_png(),
        STITCHES_ACROSS,
        None,
    );
    let Some(pattern) = met.ok("stitch pattern", made) else {
        return;
    };
    let _word = met.gave("stitch original last word", pattern.original_last_word());
    let Some(legend) = met.ok("stitch legend", pattern.legend()) else {
        return;
    };
    met.text(&legend);
    if let Some(Some(read)) = met.ok("read stitch legend", read_stitch_legend(js(&legend))) {
        let record = met.gave("stitch record", read.record());
        met.text(&record);
    }
    let pdf = met.ok("stitch pdf", pattern.pdf(Some("linen-28".to_owned())));
    if let Some(pdf) = &pdf
        && let Some(Some(read)) = met.ok("read stitch pdf", read_stitch_pdf(pdf))
    {
        let record = met.gave("stitch pdf record", read.record());
        met.text(&record);
    }
    if let Some(pdf) = &pdf {
        file_entries(pdf, met);
    }
    share_entries(given, met);
    let direct = StitchPattern::new(
        js(given.phrase),
        js(""),
        &gradient_png(),
        STITCHES_ACROSS,
        Some("direct".to_owned()),
    );
    if let Some(pattern) = met.ok("stitch pattern of the phrase itself", direct)
        && let Some(legend) = met.ok("stitch legend of the phrase itself", pattern.legend())
    {
        met.text(&legend);
    }
}

/// The files part on a pattern's PDF, as a page reads a file picked: alone, and among the files of
/// a folder.
fn file_entries(pdf: &[u8], met: &mut Met) {
    if let Some(file) = met.ok("read backup file", read_backup_file(pdf)) {
        if let Some(Some(codes)) = met.ok("backup file codes", file.codes()) {
            met.text(&codes);
        }
        met.gave("backup file form", file.form());
        if met.gave("backup file words", file.words()).is_none() {
            met.failed("backup file words");
        }
    }
    let mut files = BackupFiles::new();
    met.ok(
        "add backup file",
        files.add(pdf, JsValue::from_str("patterns/pattern.pdf")),
    );
    // A root that is no text is refused, the files going with the object, and null is none
    // (AUD-020-SEC003).
    met.refused(
        "finish backup files with a number",
        BackupFiles::new().finish(JsValue::from_f64(1.0)),
    );
    met.ok(
        "finish backup files with null",
        BackupFiles::new().finish(JsValue::NULL),
    );
    let Some(found) = met.ok(
        "finish backup files",
        files.finish(JsValue::from_str("patterns")),
    ) else {
        return;
    };
    if let Some(Some(text)) = met.ok("found backup text", found.text(0.0)) {
        met.text(&text);
    }
}

/// Two shares of `given`'s phrase, each hidden in a pattern of the public picture, a legend and a
/// PDF given out.
fn share_entries(given: Given<'_>, met: &mut Met) {
    let made = StitchShares::new(
        js(given.phrase),
        js(given.dates),
        &gradient_png(),
        STITCHES_ACROSS,
        None,
        2.0,
        2.0,
    );
    let Some(shares) = met.ok("stitch shares", made) else {
        return;
    };
    let _word = met.gave(
        "stitch shares original last word",
        shares.original_last_word(),
    );
    if let Some(Some(legend)) = met.ok("stitch share legend", shares.legend(0.0)) {
        met.text(&legend);
        // The first pattern's legend reads back as share 1 of the set of 2, which the split made.
        match met.ok("read share legend", read_stitch_share_legend(js(&legend))) {
            Some(Some(read)) => {
                if read.member() != 1 || read.threshold() != 2 {
                    met.failed("share legend metadata");
                }
                let share = met.gave("share of a legend", read.share());
                met.text(&share);
            }
            Some(None) => met.failed("read share legend"),
            None => {}
        }
    }
    let pdfs: Vec<Vec<u8>> = [0.0, 1.0]
        .into_iter()
        .filter_map(|at| met.ok("stitch share pdf", shares.pdf(at, None)).flatten())
        .collect();
    // Both patterns picked as a folder's files give their set back, its shares as text.
    let mut files = BackupFiles::new();
    for (place, pdf) in pdfs.iter().enumerate() {
        let name = JsValue::from_str(&format!("shares/share-{place}.pdf"));
        met.ok("add share pattern file", files.add(pdf, name));
    }
    let Some(found) = met.ok(
        "finish share files",
        files.finish(JsValue::from_str("shares")),
    ) else {
        return;
    };
    if let Some(found_shares) = met.ok("found share set", found.shares(0.0)) {
        if found_shares.len() != 2 {
            met.failed("found share set");
        }
        met.shares(&found_shares);
    }
}
