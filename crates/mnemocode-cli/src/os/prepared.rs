//! What a command makes before the seed phrase so that its saves need no right to change the
//! folders they lie in (CORE-55): files reserved by name and held open, new folders of outputs, and
//! the new folder of a task's files, made by secret-protection-core and held for its isolation,
//! which grants them alone. A save writes into what was made for it; what stays unused is removed
//! when the command ends, or named where the isolation keeps it.

#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "files are made, written and removed here, in the os module, and nowhere else"
)]

use std::fs::{self, File};
use std::io::{self, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::files::{FileError, Identity, identity_of, identity_of_file, may_remain, private_file};
#[cfg(target_os = "macos")]
use super::macos::owners_ignored;

// In a worker what was made is the parent's, which runs each public call here (relay.rs).
use super::relay::{in_parent, parent};

/// A folder made for the isolation to grant: secret-protection-core's, held open until then.
#[cfg(unix)]
pub(super) type Granted = secret_protection_core::WritableFolder;
/// Windows grants no folder: the folder is made with a low integrity label, which lets the isolated
/// parent make files in it (make), and nothing is held but whether its drive keeps access lists.
#[cfg(not(unix))]
#[derive(Debug)]
pub(super) struct Granted {
    keeps_access_lists: bool,
}

#[cfg(not(unix))]
impl Granted {
    /// Whether the folder has the access list of the folder above; on FAT32 and exFAT it has none,
    /// and every account's programs outside a sandbox may read and change what is saved in it.
    const fn is_private(&self) -> bool {
        self.keeps_access_lists
    }
}

/// Makes the new folder `path`, private, for the isolation to grant. One left by a refusal after it
/// was made counts against the bound (AUD-022-SEC004).
#[cfg(unix)]
fn make(path: &Path) -> io::Result<Granted> {
    secret_protection_core::WritableFolder::create(path).inspect_err(|error| {
        if error.kind() != io::ErrorKind::AlreadyExists && path.is_dir() {
            charge_left(path);
        }
    })
}

/// Makes the new folder `path`, with the access list of the folder above, labelled low integrity
/// for the isolated parent to make files in (windows.rs); on a drive that keeps no access lists it
/// has neither. A folder that cannot be labelled is left and named, as no name can prove it the one
/// made (AUD-020-SEC004).
#[cfg(windows)]
fn make(path: &Path) -> io::Result<Granted> {
    super::files::private_folder(path)?;
    super::windows::label_low(path)
        .map(|keeps_access_lists| Granted { keeps_access_lists })
        .map_err(|error| {
            charge_left(path);
            let shown = secret_protection_core::displayable(&path.to_string_lossy()).into_owned();
            io::Error::other(format!(
                "{error}; the new folder {shown} is left: delete it."
            ))
        })
}

/// What was made for an output or a task.
#[derive(Debug)]
enum Made {
    /// A file reserved by name, empty and open for writing.
    File(File),
    /// A new folder of an output; for QR images, the PDF they go with.
    Folder {
        beside: Option<PathBuf>,
        held: Granted,
    },
    /// The new folder of a task's files, made in the folder that was chosen.
    Task { chosen: PathBuf, held: Granted },
}

/// One thing made, with the identity it was made with and whether a save used it.
#[derive(Debug)]
struct Prepared {
    path: PathBuf,
    made: Made,
    identity: Identity,
    used: bool,
}

/// Everything made before the seed phrase in this process.
static PREPARED: Mutex<Vec<Prepared>> = Mutex::new(Vec::new());

/// The record; a poisoned lock holds what was made, which stays usable.
fn prepared() -> MutexGuard<'static, Vec<Prepared>> {
    PREPARED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The most numbered names tried for a task's folder.
const MOST_NUMBERED: usize = 999;

/// The most files and folders made for the results of one run, and the most bytes of their paths
/// together: far above what any command makes (a set of 256 shares with its images), so that a
/// worker taken over cannot make this process keep paths and open files without end (AUD-013).
const MOST_MADE: usize = 4096;
const MOST_MADE_PATH_BYTES: usize = 16 << 20;

/// The folders made above outputs and those a worker had made, which no cleanup removes but the
/// bounds count: how many, and the bytes of their paths (AUD-020-SEC005).
#[derive(Debug, Default)]
struct Above {
    made: usize,
    bytes: usize,
}

static ABOVE: Mutex<Above> = Mutex::new(Above { made: 0, bytes: 0 });

/// The folders made above outputs so far.
fn above() -> MutexGuard<'static, Above> {
    ABOVE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Refused where one more record that keeps `paths` would pass [`MOST_MADE`] or
/// [`MOST_MADE_PATH_BYTES`].
fn room_for(paths: &[&Path]) -> Result<(), FileError> {
    let made = prepared();
    let above = above();
    let bytes: usize = made.iter().map(Prepared::path_bytes).sum();
    let more = paths.iter().map(|path| path.as_os_str().len()).sum();
    if has_room(
        made.len() + above.made,
        bytes.saturating_add(above.bytes),
        more,
    ) {
        Ok(())
    } else {
        Err(FileError::TooManyMade)
    }
}

/// Makes the folder `path` above an output, or one a worker asks for, with `make`, counted against
/// the same bounds as what is made for the results.
pub(super) fn make_above(
    path: &Path,
    make: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let made = prepared();
    let bytes: usize = made.iter().map(Prepared::path_bytes).sum();
    above().made_within(made.len(), bytes, path, make)
}

/// Whether one more of `path` fits the bounds: a folder made only to look, before it is made
/// (AUD-022-SEC004).
pub(super) fn has_room_for(path: &Path) -> bool {
    room_for(&[path]).is_ok()
}

/// Counts `path`, made and left after a refusal, against the bounds, as it stays on the disk
/// (AUD-022-SEC004).
pub(super) fn charge_left(path: &Path) {
    above().charge(path);
}

impl Above {
    /// Counts `path`, made.
    fn charge(&mut self, path: &Path) {
        self.made += 1;
        self.bytes = self.bytes.saturating_add(path.as_os_str().len());
    }

    /// Makes `path` with `make` where it fits beside `made` records of `bytes`, and counts it.
    fn made_within(
        &mut self,
        made: usize,
        bytes: usize,
        path: &Path,
        make: impl FnOnce(&Path) -> io::Result<()>,
    ) -> io::Result<()> {
        let more = path.as_os_str().len();
        if !has_room(made + self.made, bytes.saturating_add(self.bytes), more) {
            return Err(io::Error::other(FileError::TooManyMade));
        }
        make(path)?;
        self.charge(path);
        Ok(())
    }
}

impl Prepared {
    /// Whether its path still holds the one made.
    fn still_made(&self) -> bool {
        identity_of(&self.path) == Some(self.identity)
    }

    /// The bytes of every path this record keeps: its own, and the PDF or the chosen folder.
    fn path_bytes(&self) -> usize {
        let other = match &self.made {
            Made::File(_) => None,
            Made::Folder { beside, .. } => beside.as_deref(),
            Made::Task { chosen, .. } => Some(chosen.as_path()),
        };
        self.path.as_os_str().len() + other.map_or(0, |path| path.as_os_str().len())
    }
}

/// Whether `made` files and folders, whose paths take `bytes`, leave room for one more of `more`.
const fn has_room(made: usize, bytes: usize, more: usize) -> bool {
    made < MOST_MADE && bytes.saturating_add(more) <= MOST_MADE_PATH_BYTES
}

/// Records `made` at `path`, just made, with its identity. One whose identity cannot be read is
/// refused now, before the secret: its save and its cleanup could not tell it from another one put
/// at its name (AUD-017 review). On Windows a file is removed through its handle; anything else is
/// left and named, as no name can prove it the one made (AUD-020-SEC004).
fn record(path: &Path, made: Made) -> Result<(), FileError> {
    // A file's identity read through the handle that made it, a folder's at once (AUD-018-SEC002).
    let identity = match &made {
        Made::File(file) => identity_of_file(file),
        Made::Folder { .. } | Made::Task { .. } => identity_of(path),
    };
    record_as(path, made, identity)
}

/// Records `made` at `path` with the `identity` read as it was made, as [`record`] does.
fn record_as(path: &Path, made: Made, identity: Option<Identity>) -> Result<(), FileError> {
    let Some(identity) = identity else {
        let cause = FileError::System(io::Error::other(
            "The file system gives no identity for what was made for the results, which its cleanup needs.",
        ));
        let removed = match &made {
            Made::File(file) => cfg!(windows) && remove_reserved(file, path),
            Made::Folder { .. } | Made::Task { .. } => false,
        };
        if removed {
            return Err(cause);
        }
        charge_left(path);
        return Err(FileError::Unidentified(path.to_path_buf()));
    };
    prepared().push(Prepared {
        path: path.to_path_buf(),
        identity,
        made,
        used: false,
    });
    Ok(())
}

/// Reserves the new file `path`: made empty and private, and held open, so that its save writes
/// into it when no folder is open to writing. Fails where something is there.
pub(crate) fn reserve_file(path: &Path) -> Result<(), FileError> {
    in_parent!(parent::reserve_file(path.to_path_buf()));
    room_for(&[path])?;
    let file = private_file(path)?;
    record(path, Made::File(file))?;
    Ok(())
}

/// Makes the new private folder `path` of an output; `beside` names the PDF whose QR images it
/// holds, where it holds them. Fails where something is there.
pub(crate) fn prepare_folder(path: &Path, beside: Option<&Path>) -> Result<(), FileError> {
    in_parent!(parent::prepare_folder(
        path.to_path_buf(),
        beside.map(Path::to_path_buf)
    ));
    let kept: Vec<&Path> = std::iter::once(path).chain(beside).collect();
    room_for(&kept)?;
    let held = make(path)?;
    record(
        path,
        Made::Folder {
            beside: beside.map(Path::to_path_buf),
            held,
        },
    )?;
    Ok(())
}

/// The new folder of the files of a task saved in `chosen`: `name`, or its first numbered name that
/// nothing takes, made now and private; the one made for `chosen` already, where there is one.
pub(crate) fn task_folder(chosen: &Path, name: &str) -> Result<PathBuf, FileError> {
    in_parent!(parent::task_folder(chosen.to_path_buf(), name.to_owned()));
    if let Some(made) = task_folder_in(chosen) {
        return Ok(made);
    }
    let [chosen_kept, longest] = task_kept(chosen, name);
    room_for(&[&chosen_kept, &longest])?;
    for number in 0..=MOST_NUMBERED {
        let folder = if number == 0 {
            chosen.join(name)
        } else {
            chosen.join(format!("{name}-{number}"))
        };
        match make(&folder) {
            Ok(held) => {
                record(
                    &folder,
                    Made::Task {
                        chosen: chosen.to_path_buf(),
                        held,
                    },
                )?;
                return Ok(folder);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(FileError::Taken(format!(
        "Every name from {name} to {name}-{MOST_NUMBERED} is taken in that folder; choose another folder."
    )))
}

/// What the record of a task's folder in `chosen` keeps at most: `chosen`, and the longest name
/// tried for the folder.
fn task_kept(chosen: &Path, name: &str) -> [PathBuf; 2] {
    [
        chosen.to_path_buf(),
        chosen.join(format!("{name}-{MOST_NUMBERED}")),
    ]
}

/// The folder made for the files of a task saved in `chosen`, where one was made.
pub(crate) fn task_folder_in(chosen: &Path) -> Option<PathBuf> {
    in_parent!(parent::task_folder_in(chosen.to_path_buf()));
    prepared().iter().find_map(|entry| match &entry.made {
        Made::Task {
            chosen: made_in, ..
        } if made_in == chosen => Some(entry.path.clone()),
        _ => None,
    })
}

/// Whether `path` is a file reserved for a save that has not written it yet.
pub(crate) fn is_reserved(path: &Path) -> bool {
    in_parent!(parent::is_reserved(path.to_path_buf()));
    prepared()
        .iter()
        .any(|entry| entry.path == path && !entry.used && matches!(entry.made, Made::File(_)))
}

/// Whether `path` is a new folder made for an output that no save has filled yet.
pub(crate) fn is_prepared_folder(path: &Path) -> bool {
    in_parent!(parent::is_prepared_folder(path.to_path_buf()));
    prepared()
        .iter()
        .any(|entry| entry.path == path && !entry.used && matches!(entry.made, Made::Folder { .. }))
}

/// Whether `path` is a folder made for an output or a task, or lies beneath one: where a worker
/// may write once the isolation holds (relay.rs), as Landlock lets this process.
pub(super) fn beneath_prepared(path: &Path) -> bool {
    prepared().iter().any(|entry| {
        matches!(entry.made, Made::Folder { .. } | Made::Task { .. })
            && path.starts_with(&entry.path)
    })
}

/// The folder made for the QR images that go with the PDF `pdf`, where one was made.
pub(crate) fn qr_folder_of(pdf: &Path) -> Option<PathBuf> {
    in_parent!(parent::qr_folder_of(pdf.to_path_buf()));
    prepared().iter().find_map(|entry| match &entry.made {
        Made::Folder {
            beside: Some(sheet),
            ..
        } if sheet == pdf => Some(entry.path.clone()),
        _ => None,
    })
}

/// The file reserved at `path`, emptied and rewound for a save to write into; none where no file
/// is reserved there. A reservation that another program removed or replaced since is refused, as
/// what is written into it would be at no name.
pub(super) fn reserved_file(path: &Path) -> Result<Option<File>, FileError> {
    let list = prepared();
    let Some(entry) = list
        .iter()
        .find(|entry| entry.path == path && !entry.used && matches!(entry.made, Made::File(_)))
    else {
        return Ok(None);
    };
    let Made::File(file) = &entry.made else {
        return Ok(None);
    };
    if !entry.still_made() {
        return Err(FileError::ReservationGone);
    }
    let mut copy = file.try_clone()?;
    copy.set_len(0)?;
    copy.seek(SeekFrom::Start(0))?;
    Ok(Some(copy))
}

/// Whether the file reserved or the folder made at `path` is still the one made, as checked again
/// once it is written, and before what a failed save made in a folder is removed.
pub(super) fn still_reserved(path: &Path) -> bool {
    prepared()
        .iter()
        .find(|entry| entry.path == path)
        .is_some_and(Prepared::still_made)
}

/// Records whether the save of `path` used what was made for it; a reserved file whose save failed
/// is emptied again.
pub(super) fn mark_saved(path: &Path, saved: bool) {
    let mut list = prepared();
    let Some(entry) = list.iter_mut().find(|entry| entry.path == path) else {
        return;
    };
    if saved {
        entry.used = true;
    } else if let Made::File(file) = &entry.made {
        // Emptied, so that no part of a result stays at the name; a failure to empty it is the
        // save's failure already.
        let _emptied = file.set_len(0);
    }
}

/// What `work` gives with the folders made at `folders`, for the isolation to grant them.
pub(super) fn with_folders<R>(folders: &[PathBuf], work: impl FnOnce(&[&Granted]) -> R) -> R {
    let list = prepared();
    let granted: Vec<&Granted> = list
        .iter()
        .filter(|entry| folders.contains(&entry.path))
        .filter_map(|entry| match &entry.made {
            Made::Folder { held, .. } | Made::Task { held, .. } => Some(held),
            Made::File(_) => None,
        })
        .collect();
    work(&granted)
}

/// The descriptors of what was made and is held open, which the strict check after the isolation
/// takes as the program's own: the reserved files and the folders granted.
#[cfg(unix)]
pub(super) fn held_descriptors() -> Vec<i32> {
    use std::os::fd::AsRawFd;
    prepared()
        .iter()
        .map(|entry| match &entry.made {
            Made::File(file) => file.as_raw_fd(),
            Made::Folder { held, .. } | Made::Task { held, .. } => held.as_raw_fd(),
        })
        .collect()
}

/// Windows lists no descriptors.
#[cfg(not(unix))]
pub(super) const fn held_descriptors() -> Vec<i32> {
    Vec::new()
}

/// The folders and reserved files made on a drive that keeps no private permissions (on Windows,
/// no access lists), where the drive's own access applies, for the person to be told.
pub(crate) fn not_private() -> Vec<PathBuf> {
    in_parent!(parent::not_private());
    prepared()
        .iter()
        .filter(|entry| match &entry.made {
            Made::Folder { held, .. } | Made::Task { held, .. } => !held.is_private(),
            Made::File(file) => !file_is_private(file),
        })
        .map(|entry| entry.path.clone())
        .collect()
}

/// Whether the reserved `file` kept the owner-only mode it was made with: a drive without Unix
/// modes gives it the mount's, and on macOS an external drive ignores owners. An access list it
/// took from its folder is not read (SECURITY.md).
#[cfg(unix)]
fn file_is_private(file: &File) -> bool {
    use std::os::fd::AsFd;
    use std::os::unix::fs::PermissionsExt;
    file.metadata()
        .is_ok_and(|status| status.permissions().mode() & 0o077 == 0)
        && !owners_ignored(file.as_fd())
}

/// Elsewhere a mount without owners shows in the mode.
#[cfg(all(unix, not(target_os = "macos")))]
const fn owners_ignored(_descriptor: std::os::fd::BorrowedFd<'_>) -> bool {
    false
}

/// Whether the drive of the reserved `file` keeps access lists, so that it has its folder's.
#[cfg(windows)]
fn file_is_private(file: &File) -> bool {
    use std::os::windows::io::AsHandle;
    super::windows::handle_keeps_labels(file.as_handle()).unwrap_or(false)
}

/// Whether the folder `path` holds nothing.
fn holds_nothing(path: &Path) -> bool {
    fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_none())
}

/// What stays of what was made before the seed phrase, which the rules on writes keep.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Left {
    /// A reserved file that no save wrote, empty.
    EmptyFile(PathBuf),
    /// A folder that no save filled, empty.
    EmptyFolder(PathBuf),
    /// An output's folder that a failed save left part of its files in, which is never removed:
    /// it may hold what a person wants to look at.
    PartlyFilled(PathBuf),
    /// A folder that could not be told the one made, or looked into: left, as it may be another's
    /// (AUD-022-SEC003).
    Unchecked(PathBuf),
    /// A file that could not be told the one made: left, and named a file (AUD-027-UI001).
    UncheckedFile(PathBuf),
}

/// Removes what was made before the seed phrase and stayed unused, for a command about to end: a
/// file reserved and not written, a folder that holds nothing. Returns what stays. Something that
/// another program put at the name since is left alone.
pub(crate) fn remove_unused() -> Vec<Left> {
    in_parent!(parent::remove_unused());
    remove_unused_within(|_| true)
}

/// Removes the unused file reserved as `file` at `path`, just checked as the one made; whether it
/// went. On Windows through the handle held since it was made: that file, whatever its name now,
/// never one another program put at the name between the check and the removal (AUD-017-SEC006).
/// Unix removes no file through a descriptor: there by its name.
fn remove_reserved(file: &File, path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsHandle;
        let _by_handle = path;
        super::windows::remove_on_close(file.as_handle()).is_ok()
    }
    #[cfg(not(windows))]
    {
        let _by_name = file;
        fs::remove_file(path).is_ok()
    }
}

/// [`remove_unused`] for what was made at a path that `within` takes; the rest stays recorded.
pub(super) fn remove_unused_within(within: impl Fn(&Path) -> bool) -> Vec<Left> {
    let taken: Vec<Prepared> = {
        let mut list = prepared();
        let (taken, kept) = std::mem::take(&mut *list)
            .into_iter()
            .partition(|entry| within(&entry.path));
        *list = kept;
        taken
    };
    let mut left = Vec::new();
    for entry in taken {
        // Another's at the name is left alone; one that can no longer be told from another is left
        // and named (AUD-017 review); one that is gone needs nothing.
        let removable = match identity_of(&entry.path) {
            Some(now) if now == entry.identity => true,
            None if may_remain(&entry.path) => false,
            _ => continue,
        };
        let path = entry.path.clone();
        match entry.made {
            Made::File(_) if entry.used => {}
            // Not told the one made: named, never removed nor called empty (AUD-022-SEC003).
            Made::File(_) if !removable => left.push(Left::UncheckedFile(entry.path)),
            _ if !removable => left.push(Left::Unchecked(entry.path)),
            Made::File(file) => {
                let removed = remove_reserved(&file, &entry.path);
                drop(file);
                if !removed && may_remain(&entry.path) {
                    left.push(Left::EmptyFile(entry.path));
                }
            }
            Made::Folder { .. } | Made::Task { .. } if holds_nothing(&entry.path) => {
                if fs::remove_dir(&entry.path).is_err() && may_remain(&entry.path) {
                    left.push(Left::EmptyFolder(entry.path));
                }
            }
            // Not to be looked into: named, never removed.
            Made::Folder { .. } | Made::Task { .. } if fs::read_dir(&entry.path).is_err() => {
                left.push(Left::Unchecked(entry.path));
            }
            Made::Folder { .. } if !entry.used => left.push(Left::PartlyFilled(entry.path)),
            _ => {}
        }
        // What stays, the results too, still counts against the bound until the process ends
        // (AUD-022-SEC004).
        if may_remain(&path) {
            charge_left(&path);
        }
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reserved file that another program replaced at its name is left to it, and one still at
    /// its name is removed; on Windows through the handle held (AUD-017-SEC006).
    #[test]
    fn a_reservation_replaced_at_its_name_is_left_to_the_new_file() {
        crate::os::in_temporary_folder("mnemocode-replaced-", |folder| {
            let path = folder.join("codes.txt");
            reserve_file(&path).unwrap();
            // Another program puts a file of its own at the name while the reservation is held.
            fs::remove_file(&path).unwrap();
            fs::write(&path, b"another program's").unwrap();
            assert!(remove_unused_within(|made| made.starts_with(folder)).is_empty());
            assert_eq!(fs::read(&path).unwrap(), b"another program's");
            let unused = folder.join("cards.pdf");
            reserve_file(&unused).unwrap();
            assert!(remove_unused_within(|made| made.starts_with(folder)).is_empty());
            assert!(!unused.exists());
        })
        .unwrap();
    }

    /// A folder made for the results whose identity cannot be read is left and named: no name can
    /// prove it the one made (AUD-020-SEC004).
    #[test]
    fn a_folder_without_an_identity_is_left_and_named() {
        crate::os::in_temporary_folder("mnemocode-unknown-", |folder| {
            let path = folder.join("qr");
            let held = make(&path).unwrap();
            let made = Made::Folder { beside: None, held };
            let before = above().made;
            let refused = record_as(&path, made, None).unwrap_err();
            // Left on the disk, it counts against the bounds (AUD-022-SEC004).
            assert!(above().made > before);
            assert!(
                matches!(&refused, FileError::Unidentified(left) if *left == path),
                "{refused}"
            );
            assert!(path.is_dir());
            assert!(!is_prepared_folder(&path));
        })
        .unwrap();
    }

    #[test]
    fn what_is_made_for_the_results_stays_within_its_bounds() {
        assert!(has_room(0, 0, 100));
        assert!(has_room(MOST_MADE - 1, 0, 100));
        assert!(!has_room(MOST_MADE, 0, 100));
        assert!(has_room(0, MOST_MADE_PATH_BYTES - 100, 100));
        assert!(!has_room(0, MOST_MADE_PATH_BYTES - 99, 100));
        assert!(!has_room(0, usize::MAX, 1));
    }

    /// What is made and left counts as much as what is made and kept (AUD-022-SEC004).
    #[test]
    fn what_is_left_counts_as_made() {
        let mut above = Above::default();
        above.charge(Path::new("/out/qr"));
        assert_eq!((above.made, above.bytes), (1, 7));
    }

    /// Each folder made above an output counts, and the one past the bound is refused before it is
    /// made (AUD-020-SEC005).
    #[test]
    fn folders_made_above_outputs_count_against_the_bound() {
        fn make(path: &Path) -> io::Result<()> {
            fs::create_dir(path)
        }
        crate::os::in_temporary_folder("mnemocode-above-", |folder| {
            let mut above = Above::default();
            above.made_within(0, 0, &folder.join("a"), make).unwrap();
            let nearly = MOST_MADE - 2;
            above
                .made_within(nearly, 0, &folder.join("a/b"), make)
                .unwrap();
            assert_eq!(above.made, 2);
            let refused = above
                .made_within(nearly, 0, &folder.join("a/b/c"), make)
                .unwrap_err();
            assert_eq!(refused.to_string(), FileError::TooManyMade.to_string());
            assert!(!folder.join("a/b/c").exists());
            assert_eq!(above.made, 2);
        })
        .unwrap();
    }

    #[test]
    fn the_pdf_named_beside_a_folder_counts_against_the_bound() {
        crate::os::in_temporary_folder("mnemocode-beside-", |folder| {
            let long = PathBuf::from("x".repeat(MOST_MADE_PATH_BYTES / 2));
            prepare_folder(&folder.join("a"), Some(&long)).unwrap();
            assert!(matches!(
                prepare_folder(&folder.join("b"), Some(&long)),
                Err(FileError::TooManyMade)
            ));
            assert!(!folder.join("b").exists());
            assert_eq!(
                remove_unused_within(|path| path.starts_with(folder)),
                Vec::new()
            );
        })
        .unwrap();
    }

    #[test]
    fn a_task_folder_counts_every_path_its_record_keeps() {
        crate::os::in_temporary_folder("mnemocode-task-kept-", |folder| {
            // Its first name taken, the folder gets a number.
            fs::create_dir(folder.join("task")).unwrap();
            let made = task_folder(folder, "task").unwrap();
            assert_eq!(made, folder.join("task-1"));
            let kept = prepared()
                .iter()
                .find(|record| record.path == made)
                .map(Prepared::path_bytes);
            // The record keeps the folder and the chosen one, no more than was counted before.
            let counted: usize = task_kept(folder, "task")
                .iter()
                .map(|path| path.as_os_str().len())
                .sum();
            assert_eq!(
                kept,
                Some(made.as_os_str().len() + folder.as_os_str().len())
            );
            assert!(kept.is_some_and(|kept| kept <= counted));
            assert_eq!(
                remove_unused_within(|path| path.starts_with(folder)),
                Vec::new()
            );
        })
        .unwrap();
    }

    #[test]
    fn a_reserved_file_is_written_once_and_an_unused_one_removed() {
        crate::os::in_temporary_folder("mnemocode-reserved-", |folder| {
            let kept = folder.join("notes.txt");
            let unused = folder.join("cards.pdf");
            reserve_file(&kept).unwrap();
            reserve_file(&unused).unwrap();
            // A name that is taken cannot be reserved again, by this program or another.
            assert!(reserve_file(&kept).is_err());
            assert!(is_reserved(&kept) && is_reserved(&unused));
            let mut file = reserved_file(&kept).unwrap().unwrap();
            std::io::Write::write_all(&mut file, b"public test record").unwrap();
            mark_saved(&kept, true);
            assert!(!is_reserved(&kept));
            let before = above().made;
            assert_eq!(
                remove_unused_within(|path| path.starts_with(folder)),
                Vec::new()
            );
            // The result kept still counts against the bounds (AUD-022-SEC004).
            assert!(above().made > before);
            assert_eq!(fs::read(&kept).unwrap(), b"public test record");
            assert!(!unused.exists());
        })
        .unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_reserved_file_open_to_others_is_named_for_a_warning() {
        use std::os::unix::fs::PermissionsExt;
        crate::os::in_temporary_folder("mnemocode-shared-", |folder| {
            let private = folder.join("phrase.txt");
            let shared = folder.join("cards.pdf");
            reserve_file(&private).unwrap();
            reserve_file(&shared).unwrap();
            // As a drive without Unix modes gives the mount's.
            fs::set_permissions(&shared, fs::Permissions::from_mode(0o644)).unwrap();
            let named: Vec<PathBuf> = not_private()
                .into_iter()
                .filter(|path| path.starts_with(folder))
                .collect();
            assert_eq!(named, std::slice::from_ref(&shared));
            let _removed = remove_unused_within(|path| path.starts_with(folder));
        })
        .unwrap();
    }

    #[test]
    fn a_task_folder_is_made_once_for_its_folder_and_numbered_where_taken() {
        crate::os::in_temporary_folder("mnemocode-task-", |folder| {
            fs::create_dir(folder.join("design-files")).unwrap();
            let made = task_folder(folder, "design-files").unwrap();
            assert_eq!(made, folder.join("design-files-1"));
            assert_eq!(task_folder(folder, "design-files").unwrap(), made);
            assert_eq!(task_folder_in(folder), Some(made.clone()));
            // Empty at the end, it is removed; the folder that was there before stays.
            assert_eq!(
                remove_unused_within(|path| path.starts_with(folder)),
                Vec::new()
            );
            assert!(!made.exists());
            assert!(folder.join("design-files").is_dir());
        })
        .unwrap();
    }
}
