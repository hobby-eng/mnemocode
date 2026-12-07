//! The recovery of a set of shares as typed, complete or with marked and unreadable elements: up to
//! four lines of any text beside a public share of the published vectors, which takes the reading
//! past the checks of one share, restored, combined and planned for a joint repair, without a
//! panic.
#![no_main]
#![expect(
    clippy::disallowed_types,
    reason = "libfuzzer-sys's fuzz_target! opens its crash file with std::fs::File, not the CLI"
)]

use libfuzzer_sys::fuzz_target;
use mnemocode::sskr::joint::plan_joint_repair;
use mnemocode::sskr::restore::ShareSet;

/// A share of the public vectors of MnemoCode TS 0.1.0's tests.
const PUBLIC_SHARE: &str = "ur:sskr/goemjzaeadaejoinoyvotkwlptsskispvwbkbwjnamstlubnampf";

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let mut records = vec![PUBLIC_SHARE];
    records.extend(text.lines().take(4));
    let _ = ShareSet::restore(&records, None);
    let _ = ShareSet::combine(&records, None);
    let _ = plan_joint_repair(&records, None);
});
