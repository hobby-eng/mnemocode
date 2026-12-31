//! The readers of candidate lists: the list's format, and age with the published test identity. Any
//! bytes, or a list or an age file with some bytes changed; a list that is read is written the same.
#![no_main]
#![expect(
    clippy::disallowed_types,
    reason = "libfuzzer-sys's fuzz_target! opens its crash file with std::fs::File, not the CLI"
)]

mod common;

use std::sync::LazyLock;

use libfuzzer_sys::fuzz_target;
use mnemocode::candidates::age::{Identity, Opener, Recipient, To, decrypt, encrypt};
use mnemocode::candidates::format::CandidateList;
use mnemocode::random::{Random, RandomError};
use mnemocode::secret::SecretBytes;

/// The test identity of age's own documentation: public, opens nothing of anyone's.
const TEST_IDENTITY: &str =
    "AGE-SECRET-KEY-1GFPYYSJZGFPYYSJZGFPYYSJZGFPYYSJZGFPYYSJZGFPYYSJZGFPQ4EGAEX";

/// The same byte always.
struct Same;

impl Random for Same {
    fn fill(&mut self, bytes: &mut [u8]) -> Result<(), RandomError> {
        bytes.fill(7);
        Ok(())
    }
}

/// Files that read rightly: a list of one passphrase, one with a passphrase for each, and the first
/// encrypted for the test identity.
static FILES: LazyLock<Vec<Vec<u8>>> = LazyLock::new(|| {
    let list = |own: &[Option<&str>]| {
        let entropies = SecretBytes::large("test entropies", (0..48).collect());
        CandidateList::new(entropies, 16, Some("all"), own)
            .unwrap()
            .encode()
    };
    let plain = list(&[]);
    let identity = Identity::parse(TEST_IDENTITY).unwrap();
    let locked = encrypt(&plain, To::Recipient(&identity.recipient()), &mut Same).unwrap();
    vec![
        plain.to_vec(),
        list(&[Some("one"), None, Some("three")]).to_vec(),
        locked.to_vec(),
    ]
});

fuzz_target!(|data: &[u8]| {
    let file = common::input(&FILES, data);
    if let Ok(list) = CandidateList::decode(&file) {
        for place in 0..list.count().min(4) {
            let _ = list.candidate(place);
        }
        assert_eq!(&list.encode()[..], &file[..]);
    }
    if let Ok(identity) = Identity::parse(TEST_IDENTITY) {
        let _ = decrypt(&file, Opener::Identity(&identity));
    }
    if let Ok(text) = std::str::from_utf8(&file) {
        let _ = Identity::parse(text);
        let _ = Recipient::parse(text);
    }
});
