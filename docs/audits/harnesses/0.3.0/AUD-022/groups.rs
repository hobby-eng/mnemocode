//! Public-input acceptance at the documented maximum SSKR group size.
use mnemocode::bip39::phrase::Phrase;
use mnemocode::random::{Random, RandomError};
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
    let entropy = [0; 32];
    let phrase = Phrase::of_entropy(&entropy).expect("a public BIP39 fixture");
    let groups = [Group {
        threshold: 2,
        count: 16,
    }; 16];
    let shares =
        split_groups(&phrase, 3, &groups, &mut PublicFixture(0)).expect("the maximum topology");
    assert_eq!(shares.len(), 256);
    for (place, share) in shares.iter().enumerate() {
        let info = share.info();
        assert_eq!(info.group_count, 16);
        assert_eq!(info.group_threshold, 3);
        assert_eq!(info.group_index, place / 16);
        assert_eq!(info.member_threshold, 2);
        assert_eq!(info.member_index, place % 16);
    }
    let quorum = [
        &shares[2],
        &shares[5],
        &shares[34],
        &shares[43],
        &shares[241],
        &shares[255],
    ];
    let restored = restore_complete(&quorum, None).expect("three nonconsecutive complete groups");
    assert_eq!(
        &*restored.phrase.entropy().expect("valid entropy"),
        &entropy
    );
    println!("16 groups, 256 ordered shares and a three-group quorum restored the public entropy");
}
