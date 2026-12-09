//! The binary readers of SSKR shares: any bytes as a share's payload and as its transport, which
//! ends with its CRC-32, whole and split in two, and the shares that read joined into a set,
//! restored and combined, without a panic. A share that reads reads again from what it gives.
#![no_main]
#![expect(
    clippy::disallowed_types,
    reason = "libfuzzer-sys's fuzz_target! opens its crash file with std::fs::File, not the CLI"
)]

use libfuzzer_sys::fuzz_target;
use mnemocode::sskr::restore::ShareSet;
use mnemocode::sskr::share::Share;

fuzz_target!(|data: &[u8]| {
    let (first, second) = data.split_at(data.len() / 2);
    let mut read = Vec::new();
    for bytes in [data, first, second] {
        if let Ok(share) = Share::of_payload(bytes) {
            assert!(Share::of_payload(share.payload()).is_ok());
            read.push(share);
        }
        if let Ok(share) = Share::of_transport(bytes) {
            assert!(Share::of_transport(&share.transport()).is_ok());
            read.push(share);
        }
    }
    let texts: Vec<String> = read
        .iter()
        .map(|share| share.ur().as_str().to_owned())
        .collect();
    let _ = ShareSet::restore(&texts, None);
    let _ = ShareSet::combine(&texts, None);
});
