//! The command line's relay: any bytes as each call a worker may send its parent, which may have
//! been taken over, as the answers a worker reads, and as what a worker writes to the console,
//! which the screen filter must pass so that a second filter passes it unchanged. Never a panic.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| mnemocode_cli::fuzzing::relay(data));
