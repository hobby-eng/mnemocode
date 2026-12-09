//! The command line's key reader and line editor: any bytes as key sequences, as edits of an
//! answer whose cursor and length must stay within it, and as a terminal's bytes in bursts, read
//! by the key reader, the line reader of hidden answers and the readers of escape sequences.
#![no_main]
#![expect(
    clippy::disallowed_types,
    reason = "libfuzzer-sys's fuzz_target! opens its crash file with std::fs::File, not the CLI"
)]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| mnemocode_cli::fuzzing::keys(data));
