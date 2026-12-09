//! Public fixtures for grouped SSKR at the five BIP39 entropy widths.
use mnemocode::bip39::phrase::Phrase;
use mnemocode::random::{Random, RandomError};
use mnemocode::sskr::keeping::{Packaging, share_keeping_note};
use mnemocode::sskr::restore::restore_complete;
use mnemocode::sskr::split::{Group, split_groups};

struct PublicFixture(u8);

impl Random for PublicFixture {
    fn fill(&mut self, bytes: &mut [u8]) -> Result<(), RandomError> {
        for byte in bytes {
            *byte = self.0;
            self.0 = self.0.wrapping_add(1);
        }
        Ok(())
    }
}

fn main() {
    let groups = [
        Group {
            threshold: 1,
            count: 1,
        },
        Group {
            threshold: 2,
            count: 3,
        },
    ];
    for size in [16, 20, 24, 28, 32] {
        let entropy = [0; 32];
        let entropy = &entropy[..size];
        let phrase = Phrase::of_entropy(entropy).expect("public BIP39 entropy");
        let shares = split_groups(&phrase, 1, &groups, &mut PublicFixture(0))
            .expect("permitted mixed topology");
        let singleton = restore_complete(&[&shares[0]], None).expect("a complete group");
        let higher =
            restore_complete(&[&shares[1], &shares[3]], None).expect("a complete two-member group");
        let all = restore_complete(&shares.iter().collect::<Vec<_>>(), None)
            .expect("complete groups with surplus shares");
        assert!(!singleton.digest_checked);
        assert!(higher.digest_checked && all.digest_checked);
        for restored in [singleton, higher, all] {
            assert_eq!(
                &*restored.phrase.entropy().expect("public entropy"),
                entropy
            );
        }
        let complete_note =
            share_keeping_note(&shares, Packaging::Files, false).expect("complete set note");
        assert!(complete_note.contains("any 1 of them needed"));
        assert!(complete_note.contains("group 2 needs 2 of its shares (3 here)"));
        let incomplete_note =
            share_keeping_note(&shares[1..2], Packaging::Files, false).expect("partial set note");
        assert!(incomplete_note.contains("fewer than needed"));
        assert!(incomplete_note.contains("group 1 has no share here"));
        println!("{size} bytes: all restores agree, singleton unchecked, full digest checked");
    }
}
