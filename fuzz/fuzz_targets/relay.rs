//! The command line's relay: any bytes as each call a worker may send its parent, which may have
//! been taken over, and as the answers a worker reads. Each is refused or read, never a panic.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| mnemocode_cli::fuzzing::relay(data));
