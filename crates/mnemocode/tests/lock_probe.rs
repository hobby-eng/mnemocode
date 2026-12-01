//! The lock of each kind of owner against the lock probe, in a test program of its own and one
//! test: every secret has pages of its own, and other tests running at the same time would share
//! the lock budget (RLIMIT_MEMLOCK) with these.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]

use mnemocode::secret::{SecretBytes, SecretText, SecretVec, any_lock_refused, probe_lock};

#[test]
fn each_owner_locks_where_a_probe_of_its_size_does() {
    assert!(!probe_lock(0));
    // A small buffer locks wherever the system grants RLIMIT_MEMLOCK at all; an administrator or a
    // container may set it to 0, and then neither locks.
    let locks = probe_lock(4096);
    let bytes = SecretBytes::zeroed("Probe", 64);
    assert_eq!(bytes.is_locked(), locks);
    let built =
        SecretBytes::build("Probe", 64, |filler| filler.extend(b"public")).expect("the bytes fit");
    assert_eq!(built.is_locked(), locks);
    let text = SecretText::take("Probe", String::from("public fixture"));
    let copy = text.clone();
    assert_eq!(text.is_locked(), locks);
    assert_eq!(copy.is_locked(), locks);
    let words = SecretVec::new(vec![0_u16, 102, 2_047]);
    assert_eq!(words.is_locked(), locks);
    assert_eq!(words.clone().is_locked(), locks);
    // Every owner the system did not lock is recorded for the warning, and only then.
    assert_eq!(any_lock_refused(), !locks);
}
