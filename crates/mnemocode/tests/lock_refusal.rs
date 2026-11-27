//! The lock warning of an owner whose filling fails, in a test program of its own and one test:
//! the lock budget (RLIMIT_MEMLOCK) and the record of a refusal belong to the process.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]

use mnemocode::secret::{SecretBytes, any_lock_refused, probe_lock};

// AUD-012-SEC007: the system's refusal to lock is recorded before the filling, which may fail.
#[test]
fn a_refused_lock_is_told_where_the_filling_fails() {
    // Past the lock budget most systems grant, so that a system with one refuses it.
    const BYTES: usize = 64 << 20;
    let locks = probe_lock(BYTES);
    let filled = SecretBytes::build("Probe", BYTES, |_filler| Err::<(), _>("no bytes"));
    assert!(filled.is_err());
    assert_eq!(any_lock_refused(), !locks);
}
