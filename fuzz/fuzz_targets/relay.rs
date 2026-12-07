//! The command line's relay: any bytes as each call a worker may send its parent, which may have
//! been taken over, and as the answers a worker reads. Never a panic. What a worker writes to the
//! console goes through secret-protection-core's `TerminalFilter`, which that crate fuzzes.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| mnemocode_cli::fuzzing::relay(data));
