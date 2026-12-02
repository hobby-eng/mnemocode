//! The command line's key reader and line editor: any bytes as key sequences, and as edits of an
//! answer whose cursor and length must stay within it.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| mnemocode_cli::fuzzing::keys(data));
