//! The entry points of the fuzz targets of `fuzz/`: the readers of what a person types and of what
//! a worker sends, which live in this crate (RUST-18). Built only with `--cfg fuzzing`, which
//! cargo-fuzz sets. Nothing they reach may panic.

/// Reads `data` as key sequences, as answers it edits and as the bytes of a terminal that the key
/// reader and the line reader take.
pub fn keys(data: &[u8]) {
    crate::terminal::read_any_keys(data);
}

/// Reads `data` as every message a worker may send its parent, as the parent's answers and as what
/// a worker writes to the console.
pub fn relay(data: &[u8]) {
    crate::os::read_any_relayed(data);
}
