//! Whether swap may write this program's memory to a disk unencrypted (`L-SWAP-CHECK`), as
//! secret-protection-core reads /proc/swaps: an area is safe on dm-crypt, also below LVM or RAID,
//! on zram without a backing device, or as a swap file on such a device. A table that cannot be
//! read warns too: a warning too many is safe, a missing one is not. Where the process's control
//! group lets it use no swap, swap takes none of its memory, but hibernation still writes all of
//! it to such an area, so the warning speaks of hibernation instead.

use std::path::PathBuf;
use std::sync::OnceLock;

use mnemocode::text::display::safe_display;
use secret_protection_core::{SwapError, swap_forbidden, unencrypted_swap};

/// The start of the warning, for areas that are not encrypted or not known to be.
const SWAP_RISK: &str = "Swap may write this memory to the disk unencrypted";
/// The start of the warning where the process may not use swap.
const HIBERNATION_RISK: &str = "Hibernation may write this memory to the disk unencrypted";

/// The warning as first read, before the isolation where the command enters one.
static READ: OnceLock<Option<String>> = OnceLock::new();

/// The warning that comes before a secret, or `None` when there is no swap or all of it is safe.
pub(crate) fn unprotected_swap() -> Option<String> {
    // A worker reads no file of the system: its parent looks (relay.rs).
    if super::relay::remote() {
        return super::relay::parent::unprotected_swap();
    }
    READ.get_or_init(read).clone()
}

/// Reads the swap areas and the control group now, as secret-protection-core asks: from /proc
/// and /sys, which the isolation may refuse (os/protect.rs calls this before entering it).
pub(super) fn read_before_isolation() {
    let _read = READ.get_or_init(read);
}

fn read() -> Option<String> {
    warning(unencrypted_swap(), swap_forbidden())
}

/// The warning for what the check found: the areas that may write memory unencrypted, and
/// whether this process may use swap at all.
fn warning(found: Result<Vec<PathBuf>, SwapError>, forbidden: bool) -> Option<String> {
    let risk = if forbidden {
        HIBERNATION_RISK
    } else {
        SWAP_RISK
    };
    match found {
        Err(SwapError::Unsupported) => None,
        Err(_) => Some(format!("{risk}: MnemoCode cannot read /proc/swaps to tell")),
        Ok(risky) if risky.is_empty() => None,
        Ok(risky) => {
            let names: Vec<String> = risky
                .iter()
                .map(|area| safe_display(&area.to_string_lossy()))
                .collect();
            Some(format!("{risk}: {}", names.join(", ")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_or_unchecked_swap_gives_no_warning() {
        assert_eq!(warning(Ok(Vec::new()), false), None);
        assert_eq!(warning(Err(SwapError::Unsupported), false), None);
    }

    #[test]
    fn an_unreadable_table_warns() {
        assert_eq!(
            warning(Err(SwapError::Unreadable), false).as_deref(),
            Some(
                "Swap may write this memory to the disk unencrypted: MnemoCode cannot read /proc/swaps to tell"
            )
        );
    }

    #[test]
    fn each_area_is_named_and_shown_safely() {
        let areas = vec![
            PathBuf::from("/swapfile"),
            PathBuf::from("/dev/sda3\u{1b}[2J"),
        ];
        assert_eq!(
            warning(Ok(areas), false).as_deref(),
            Some(
                "Swap may write this memory to the disk unencrypted: /swapfile, /dev/sda3\u{fffd}[2J"
            )
        );
    }

    /// Where the control group forbids swap, the same areas still take memory in hibernation.
    #[test]
    fn forbidden_swap_warns_of_hibernation() {
        assert_eq!(
            warning(Ok(vec![PathBuf::from("/swapfile")]), true).as_deref(),
            Some("Hibernation may write this memory to the disk unencrypted: /swapfile")
        );
        assert_eq!(warning(Ok(Vec::new()), true), None);
    }
}
