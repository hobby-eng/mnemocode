//! Hidden QR records through the real protected command line and normal recovery entry points.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "integration tests write public fixtures and run the protected CLI"
)]
mod common;
use common::{folder, read, run, saved};
use std::fs;
use std::path::Path;
use std::process::Command;

#[test]
fn a_separate_hidden_qr_keeps_the_exact_record_and_the_chosen_public_text() {
    let dir = folder("hidden-qr-exact");
    let text = "#000064 #1EAB91\npublic test Δ";
    fs::write(dir.join("record.txt"), text).unwrap();
    saved(
        &dir,
        &[
            "qr-hide",
            "--input-file",
            "record.txt",
            "--qr",
            "hidden.png",
            "--qr-text",
            "Public collection",
        ],
    );
    let png = read(&dir, "hidden.png");
    assert_eq!(
        mnemocode::qr::read_png(&png).unwrap().as_str(),
        "Public collection"
    );
    assert_eq!(
        mnemocode::qr::hidden::read_png(&png).unwrap().as_str(),
        text
    );
    saved(
        &dir,
        &[
            "qr-open",
            "--qr-file",
            "hidden.png",
            "--output",
            "opened.txt",
        ],
    );
    assert_eq!(read(&dir, "opened.txt"), text.as_bytes());
}

/// A record at "-" comes from standard input, whatever a folder or a file of that name is.
#[test]
fn a_record_from_standard_input_is_hidden_beside_a_folder_named_like_it() {
    let dir = folder("hidden-qr-dash");
    fs::create_dir(dir.join("-")).unwrap();
    let record = dir.join("record.txt");
    fs::write(&record, "public record").unwrap();
    let output = common::colour::plain(&mut Command::new(env!("CARGO_BIN_EXE_mnemocode")))
        .args(["qr-hide", "--input-file", "-", "--qr", "hidden.png"])
        .current_dir(&dir)
        .stdin(fs::File::open(&record).unwrap())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    let hidden = mnemocode::qr::hidden::read_png(&read(&dir, "hidden.png")).unwrap();
    assert_eq!(hidden.as_str(), "public record");
}

#[test]
fn encode_and_decode_use_hidden_qr_without_changing_the_backup() {
    let dir = folder("hidden-qr-backup");
    saved(
        &dir,
        &[
            "encode",
            "--mode",
            "direct",
            "--mnemonic-file",
            common::PHRASE,
            "--format",
            "unicode",
            "--qr",
            "hidden.png",
            "--qr-hidden",
            "--qr-text",
            "Design study",
        ],
    );
    let image = read(&dir, "hidden.png");
    assert_eq!(
        mnemocode::qr::read_png(&image).unwrap().as_str(),
        "Design study"
    );
    let output = run(
        &dir,
        &[
            "decode",
            "--mode",
            "direct",
            "--format",
            "unicode",
            "--qr-file",
            "hidden.png",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("abandon"));
}
#[test]
fn an_oversized_record_is_refused_before_any_image_is_saved() {
    let dir = folder("hidden-qr-limit");
    fs::write(dir.join("record.txt"), "x".repeat(2400)).unwrap();
    common::assert_refused(
        &dir,
        &[
            "qr-hide",
            "--input-file",
            "record.txt",
            "--qr",
            "hidden.png",
        ],
        "do not fit",
    );
}

#[test]
fn a_pdf_sidecar_and_share_qrs_use_the_same_hidden_format() {
    let dir = folder("hidden-qr-pdf-shares");
    saved(
        &dir,
        &[
            "encode",
            "--mode",
            "direct",
            "--mnemonic-file",
            common::PHRASE,
            "--format",
            "unicode",
            "--pdf",
            "cards.pdf",
            "--page-size",
            "a5",
            "--qr-hidden",
            "--card-qr-png",
            "--card-name",
            "Public Test",
        ],
    );
    let image = read(&dir, "cards-qr.png");
    assert!(
        mnemocode::qr::read_png(&image)
            .unwrap()
            .as_str()
            .contains("FN:Public Test")
    );
    assert!(
        !mnemocode::qr::hidden::read_png(&image)
            .unwrap()
            .as_str()
            .is_empty()
    );
    saved(
        &dir,
        &[
            "sskr-export",
            "--share-file",
            common::SHARES,
            "--format",
            "ur",
            "--qr-dir",
            "shares",
            "--qr-hidden",
            "--qr-text",
            "Public shares study",
        ],
    );
    let image = read(&dir, "shares/share-1-qr.png");
    assert_eq!(
        mnemocode::qr::read_png(&image).unwrap().as_str(),
        "Public shares study"
    );
    assert_eq!(
        mnemocode::qr::hidden::read_png(&image).unwrap().as_str(),
        common::PUBLIC_SHARES[0]
    );
}

#[test]
fn public_text_without_hidden_mode_is_refused_by_encode_and_re_encode() {
    let dir = folder("hidden-qr-validation");
    for command in ["encode", "re-encode"] {
        common::assert_refused(
            &dir,
            &[command, "--qr", "refused.png", "--qr-text", "Public note"],
            "--qr-hidden with --qr-text",
        );
        // The text goes only into a QR image of its own: with none asked for it would be dropped
        // in silence (AUD-028-UI006).
        common::assert_refused(
            &dir,
            &[command, "--qr-hidden", "--qr-text", "Public note"],
            "--qr or --qr-dir with --qr-text",
        );
    }
}

/// A picture named on its own whose QR code is blank is refused as a picture that holds nothing,
/// not read as the text of a file (AUD-019-FUN004).
#[test]
fn a_blank_qr_code_named_on_its_own_is_said_to_hold_nothing() {
    let dir = folder("blank-qr");
    let blank = mnemocode::qr::png("   ").expect("a blank QR code");
    fs::write(dir.join("blank.png"), &*blank).unwrap();
    let output = run(
        &dir,
        &["decode", "--input-file", "blank.png", "--mode", "direct"],
    );
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{said}");
    assert!(
        said.contains("This picture holds no backup or share"),
        "{said}"
    );
    assert!(!said.contains("UTF-8"), "{said}");
}

/// Saves backup.png in `dir`, the QR code of a public phrase.
fn save_backup_qr(dir: &Path) {
    let phrase = format!("{} about", ["abandon"; 11].join(" "));
    let qr = mnemocode::qr::png(&phrase).expect("a QR code");
    fs::write(dir.join("backup.png"), &*qr).unwrap();
}

/// A QR code of a backup given where shares are asked for is said to hold no share,
/// where it was said to hold nothing (AUD-019-FUN004).
#[test]
fn a_backup_s_qr_code_given_as_a_share_is_said_to_hold_no_share() {
    let dir = folder("backup-qr-as-share");
    save_backup_qr(&dir);
    let output = run(&dir, &["sskr-combine", "--share-file", "backup.png"]);
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{said}");
    assert!(said.contains("This picture holds no share"), "{said}");
    // So is a folder that holds that backup, and one that holds nothing is said to hold nothing.
    fs::create_dir(dir.join("backups")).unwrap();
    fs::rename(dir.join("backup.png"), dir.join("backups/backup.png")).unwrap();
    fs::create_dir(dir.join("empty")).unwrap();
    for (arguments, refusal) in [
        (
            ["sskr-combine", "--share-file", "backups"],
            "This folder holds no share",
        ),
        (
            ["sskr-combine", "--share-file", "empty"],
            "This folder holds no backup or share",
        ),
        (
            ["decode", "--input-file", "empty"],
            "This folder holds no backup or share",
        ),
    ] {
        let output = run(&dir, &arguments);
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{said}");
        assert!(said.contains(refusal), "{said}");
    }
}

/// --find is checked also where a QR image is given, which no folder is searched for.
#[test]
fn a_kind_that_find_does_not_know_is_refused_beside_a_qr_image() {
    let dir = folder("find-unknown");
    save_backup_qr(&dir);
    let decode = ["decode", "--qr-file", "backup.png", "--mode", "direct"];
    assert!(run(&dir, &decode).status.success());
    let output = run(&dir, &[&decode[..], &["--find", "nonsense"]].concat());
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{said}");
    assert!(said.contains("--find must be"), "{said}");
}
