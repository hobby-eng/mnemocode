//! Whether the system refused to lock the pages of a secret: secret-protection-core gives every
//! owner pages of its own and says whether they were locked; [`any_lock_refused`] lets the command
//! line warn once.

use std::sync::atomic::{AtomicBool, Ordering};

/// Whether the system refused to lock a secret's pages since the program started.
static LOCK_REFUSED: AtomicBool = AtomicBool::new(false);

/// Whether the system refused to lock the pages of any secret so far, so that such a secret may
/// reach swap: the command line's lock warning (RUST-13).
pub fn any_lock_refused() -> bool {
    LOCK_REFUSED.load(Ordering::Relaxed)
}

/// Records that a secret's buffer could not be locked.
pub(super) fn record_refusal() {
    LOCK_REFUSED.store(true, Ordering::Relaxed);
}
