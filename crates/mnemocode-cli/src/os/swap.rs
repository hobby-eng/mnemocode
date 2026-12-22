//! Whether swap may write this program's memory to a disk unencrypted, as secret-protection-core
//! reads it: on Linux from /proc/swaps (`L-SWAP-CHECK`), where dm-crypt, also below LVM or RAID,
//! and zram without a backing device are safe; on macOS from what it reports of its swap
//! (`M-SWAP`); on Windows from the setting that encrypts the page file (`W-PAGEFILE`). What cannot
//! be read warns too: a warning too many is safe, a missing one is not. On Linux the program starts
//! again without swap where that is unencrypted (`L-NO-SWAP`); the warning then speaks of
//! hibernation, which still writes all memory, where the system may hibernate.

use std::path::PathBuf;
use std::sync::OnceLock;

use mnemocode::secret::SecretBytes;
use secret_protection_core::{
    SwapError, SwapState, displayable_os, hibernation_possible, restart_without_swap,
    swap_forbidden, swap_state, unencrypted_swap,
};

/// The variable that marks this program as started again, so that it is not started a third time.
const STARTED_AGAIN: &str = "MNEMOCODE_NO_SWAP";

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

/// The warning as first read, before the isolation where the command enters one, and a page of
/// secret memory, which keeps Linux from hibernating while the program runs, where it gives one.
static READ: OnceLock<(Option<String>, SecretBytes)> = OnceLock::new();

/// Starts the program again in a scope of the person's systemd that lets it use no swap, on Linux,
/// where swap may write its memory unencrypted: the first step of the process, which it replaces.
/// Where that cannot be done, the warning before the secret says what swap may take.
pub(crate) fn leave_swap() {
    if cfg!(target_os = "linux") && !matches!(swap_state(), Ok(SwapState::Off | SwapState::Safe)) {
        let _not_started_again = restart_without_swap(STARTED_AGAIN);
    }
}

/// The warning that comes before a secret, or `None` when there is no swap or all of it is safe.
pub(crate) fn unprotected_swap() -> Option<String> {
    // A worker reads no file of the system: its parent looks (relay.rs).
    if super::relay::remote() {
        return super::relay::parent::unprotected_swap();
    }
    READ.get_or_init(read).0.clone()
}

/// Reads the swap areas and the control group now, as secret-protection-core asks: the isolation
/// may refuse what they are read from (os/protect.rs calls this before entering it).
pub(super) fn read_before_isolation() {
    let _read = READ.get_or_init(read);
}

fn read() -> (Option<String>, SecretBytes) {
    let held = SecretBytes::copy_of("the page that keeps the system from hibernating", &[0]);
    let use_of_swap = match (swap_forbidden(), hibernation_possible()) {
        (false, _) => UseOfSwap::Memory,
        (true, Ok(false)) => UseOfSwap::None,
        (true, _) => UseOfSwap::Hibernation,
    };
    (warning(unencrypted_swap(), use_of_swap), held)
}

/// What the system may write of this process to the swap areas.
#[derive(Clone, Copy)]
enum UseOfSwap {
    /// Its memory, at any time.
    Memory,
    /// All memory, when the system hibernates; its control group lets the process use no swap.
    Hibernation,
    /// Nothing.
    None,
}

/// The warning for the areas `found` that may write memory unencrypted, where they are used so.
fn warning(found: Result<Vec<PathBuf>, SwapError>, used: UseOfSwap) -> Option<String> {
    let risk = match used {
        UseOfSwap::Memory => SWAP_RISK,
        UseOfSwap::Hibernation => HIBERNATION_RISK,
        UseOfSwap::None => return None,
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
        assert_eq!(warning(Ok(Vec::new()), UseOfSwap::Memory), None);
        assert_eq!(
            warning(Err(SwapError::Unsupported), UseOfSwap::Memory),
            None
        );
    }

    #[test]
    fn an_unreadable_table_warns() {
        assert_eq!(
            warning(Err(SwapError::Unreadable), UseOfSwap::Memory).as_deref(),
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
            warning(Ok(areas), UseOfSwap::Memory).as_deref(),
            Some(format!("{SWAP_RISK}: /swapfile, /dev/sda3\\u{{1b}}[2J").as_str())
        );
    }

    /// Where the control group forbids swap, the same areas still take memory in hibernation, and
    /// nothing where the system cannot hibernate.
    #[test]
    fn forbidden_swap_warns_of_hibernation_alone() {
        let area = || Ok(vec![PathBuf::from("/swapfile")]);
        assert_eq!(
            warning(area(), UseOfSwap::Hibernation).as_deref(),
            Some("Hibernation may write this memory to the disk unencrypted: /swapfile")
        );
        assert_eq!(warning(area(), UseOfSwap::None), None);
        assert_eq!(warning(Ok(Vec::new()), UseOfSwap::Hibernation), None);
    }
}
