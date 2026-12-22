//! The rules of text that every part shares (TS `src/core/`): white space as typed text and
//! ECMAScript take it, strict UTF-8, whole numbers typed in a range, the words of running text and
//! of places, codes as text, bytes as hexadecimal, pieces of one width, the names of byte limits,
//! and the cells text takes on a terminal. Each lives in one submodule and is written once
//! (CORE-10); the front ends call these instead of writing their own.

/// Text from outside, and a name the system gives, as each may be shown: secret-protection-core's
/// rule, the one every part uses.
pub use secret_protection_core::{displayable, displayable_os};

pub mod codes;
pub mod hex;
pub mod limits;
pub mod numbers;
pub mod pieces;
pub mod space;
pub mod utf8;
pub mod widths;
pub mod words;
