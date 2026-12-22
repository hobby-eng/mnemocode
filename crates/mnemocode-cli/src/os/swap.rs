//! Whether swap may write this program's memory to a disk unencrypted, as secret-protection-core
//! reads it: on Linux from /proc/swaps (`L-SWAP-CHECK`), where dm-crypt, also below LVM or RAID,
//! and zram without a backing device are safe; on macOS from what it reports of its swap
//! (`M-SWAP`); on Windows from the setting that encrypts the page file (`W-PAGEFILE`). What cannot
//! be read warns too: a warning too many is safe, a missing one is not. Where a Linux control group
//! lets the process use no swap, the warning speaks of hibernation, which still writes all of it.

use std::path::PathBuf;
use std::sync::OnceLock;

use secret_protection_core::{SwapError, displayable_os, swap_forbidden, unencrypted_swap};

/// The start of the warning, for areas that are not encrypted or not known to be. Windows is asked
/// for its own setting only, so BitLocker, which encrypts the page file with its drive, is named.
const SWAP_RISK: &str = if cfg!(windows) {
    "The page file may keep this memory on the disk unencrypted, unless BitLocker encrypts the drive"
} else {
    "Swap may write this memory to the disk unencrypted"
};
/// Why the warning comes where nothing could be read.
const UNREADABLE: &str = if cfg!(windows) {
    "MnemoCode cannot read the setting that encrypts it"
} else if cfg!(target_os = "macos") {
    "MnemoCode cannot read what macOS says of its swap"
} else {
    "MnemoCode cannot read /proc/swaps to tell"
};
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

/// Reads the swap areas and the control group now, as secret-protection-core asks: the isolation
/// may refuse what they are read from (os/protect.rs calls this before entering it).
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
        Err(_) => Some(format!("{risk}: {UNREADABLE}")),
        Ok(risky) if risky.is_empty() => None,
        Ok(risky) => {
            let names: Vec<String> = risky
                .iter()
                .map(|area| displayable_os(area.as_os_str()).into_owned())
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
            Some(format!("{SWAP_RISK}: {UNREADABLE}").as_str())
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
            Some(format!("{SWAP_RISK}: /swapfile, /dev/sda3\\u{{1b}}[2J").as_str())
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
