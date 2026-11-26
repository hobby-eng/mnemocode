//! The self-test row of repair words (crate::repair): the vectors of the design agreed with Codex,
//! computed apart by it, a wrong code and an unreadable one put right at the bound of three repair
//! words, and a reading in the wrong mode named as such.

use super::{Row, ok};
use crate::modes::Mode;
use crate::repair::{Redundancy, read, repair_words};
use crate::self_check::{CheckFailure, Tier, expect_refused, expect_same};

/// The stored words of the first vector, word indexes.
const STORED: [u16; 12] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x003];
/// Its six repair words in `direct` and in `seedshift`.
const DIRECT: [u16; 6] = [0x149, 0x532, 0x7A3, 0x25B, 0x1F8, 0x089];
const SEEDSHIFT: [u16; 6] = [0x0FB, 0x480, 0x611, 0x3E9, 0x218, 0x369];

/// The row.
pub(super) const ROW: Row = Row::new(
    "Repair words",
    "GF(2^11) words in direct and seedshift, a wrong and an unreadable code put right, a wrong mode",
    repair,
);

fn repair(_tier: Tier) -> Result<(), CheckFailure> {
    let direct = ok(repair_words(&STORED, Mode::Direct, Redundancy::Six))?;
    expect_same(&*direct, &DIRECT[..], "Repair words in direct")?;
    let seedshift = ok(repair_words(&STORED, Mode::Seedshift, Redundancy::Six))?;
    expect_same(&*seedshift, &SEEDSHIFT[..], "Repair words in seedshift")?;
    let places = |repair: &[u16]| -> Vec<Option<u16>> {
        STORED.iter().chain(repair).copied().map(Some).collect()
    };
    let mut damaged = places(&DIRECT[..3]);
    damaged[2] = Some(0x155);
    damaged[13] = None;
    let repaired = ok(read(&damaged, Mode::Direct, 12, Redundancy::Three))?;
    expect_same(&*repaired.stored, &STORED[..], "Repair at the bound")?;
    expect_same(
        &(repaired.replaced.as_slice(), repaired.filled.as_slice()),
        &(&[2][..], &[13][..]),
        "Places repaired",
    )?;
    expect_refused(
        read(
            &places(&SEEDSHIFT[..3]),
            Mode::Direct,
            12,
            Redundancy::Three,
        ),
        "repair.other-mode",
        "Repair words of another mode",
    )
}
