//! Show that a threshold-one share keeps a working per-share CRC repair.
use mnemocode::bip39::phrase::Phrase;
use mnemocode::random::{Random, RandomError};
use mnemocode::sskr::joint::NoFitKind;
use mnemocode::sskr::restore::{CombineError, ShareSet};
use mnemocode::sskr::split::{Group, split_groups};
use mnemocode::sskr::typed::{EachRepair, ShareInput};

struct Counting(u8);

impl Random for Counting {
    fn fill(&mut self, bytes: &mut [u8]) -> Result<(), RandomError> {
        for byte in bytes {
            self.0 = self.0.wrapping_add(1);
            *byte = self.0;
        }
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let phrase = Phrase::parse(
        "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
    )?;
    let shares = split_groups(
        &phrase,
        1,
        &[Group {
            threshold: 1,
            count: 1,
        }],
        &mut Counting(0),
    )?;
    let written = shares[0].ur();
    let text = written.as_str();
    let at = text.len() - 8;
    let marked = format!("{}?{}", &text[..at], &text[at + 2..]);
    let refused = ShareSet::combine(&[marked.as_str()], None).unwrap_err();
    assert!(matches!(
        refused,
        CombineError::NoFit(NoFitKind::NoDigest, _)
    ));
    println!("Joint assessment: NoDigest");

    let mut input = ShareInput::new("Decode");
    input.add(&[marked.as_str()])?;
    match input.repair_each() {
        EachRepair::Repaired(shares) => {
            println!("Per-share CRC repair: {} share repaired", shares.len())
        }
        _ => return Err("the public per-share repair did not succeed".into()),
    }
    Ok(())
}
