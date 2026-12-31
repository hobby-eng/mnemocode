//! The number that a pattern's legend is counted in holds the whole entropy: the smaller blocks that it
//! leaves as it grows are wiped, also in a host that does not register the zeroing allocator (CORE-24,
//! AUD-029-SEC001). The reach is that of crates/mnemocode/tests/wipe_probe.rs: the path named here, in
//! freed blocks of up to 4,096 bytes.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#![cfg(target_endian = "little")]

#[path = "../../mnemocode/tests/common/freed_blocks.rs"]
mod freed_blocks;

use freed_blocks::{found_during, mark_bytes};
use mnemocode::bip39::phrase::Phrase;
use mnemocode::random::{Random, RandomError};
use mnemocode_embroidery::hide::hide;
use mnemocode_embroidery::phrase::unmasked_entropy;
use mnemocode_embroidery::picture::grid;
use mnemocode_embroidery::sample::gradient_png;

/// Knuth's linear congruential generator from a fixed seed: never a source of real keys.
struct Congruential(u64);

impl Random for Congruential {
    fn fill(&mut self, bytes: &mut [u8]) -> Result<(), RandomError> {
        bytes.fill_with(|| {
            let next = self.0.wrapping_mul(6_364_136_223_846_793_005);
            self.0 = next.wrapping_add(1_442_695_040_888_963_407);
            self.0.to_be_bytes()[0]
        });
        Ok(())
    }
}

#[test]
fn the_entropy_a_legend_holds_is_wiped_where_its_number_grows() {
    // A public fixture whose bytes differ and are far from the small numbers of a chart.
    let entropy: Vec<u8> = (0..16).map(|place| 0x31 + 11 * place).collect();
    let phrase = Phrase::of_entropy(&entropy).expect("a phrase");
    let grid = grid(&gradient_png(), 120).expect("a grid");
    let held = unmasked_entropy(&phrase).expect("its entropy");
    // The limbs of the number begin with the lowest bytes, which stand last in the entropy.
    let lowest_first: Vec<u8> = entropy.iter().rev().copied().collect();
    mark_bytes(&lowest_first);
    let hidden = || drop(hide(&grid, &held, &mut Congruential(9)).expect("a pattern"));
    assert_eq!(found_during(hidden), 0);
}
