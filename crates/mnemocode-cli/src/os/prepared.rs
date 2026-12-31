//! What a command makes before the seed phrase so that its saves need no right to change the
//! folders they lie in (CORE-55): files reserved by name, new folders of outputs, and the new
//! folder of a task's files, all made, held and filled by secret-protection-core, whose isolation
//! grants the folders alone. What stays unused is removed when the command ends, or named where the
//! isolation keeps it.

#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "files are made and written here, in the os module, and nowhere else"
)]

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use secret_protection_core::{PublishError, ReservedFile, StagedFolder, WritableFolder};

use super::files::{FileError, SAVES, may_remain};

// In a worker what was made is the parent's, which runs each public call here (relay.rs).
use super::relay::{in_parent, parent};

/// Makes the new folder `path` for the isolation to grant: private, and on Windows labelled low
/// integrity, on a local drive and outside the Startup folders. One left by a refusal after it was
/// made counts against the bound (AUD-022-SEC004).
fn make(path: &Path) -> io::Result<WritableFolder> {
    WritableFolder::create(path).inspect_err(|error| {
        if error.kind() != io::ErrorKind::AlreadyExists && path.is_dir() {
            charge_left(path);
        }
    })
}

/// What was made for an output or a task; out of the record while a save fills it, which may ask
/// for the rest of the record.
#[derive(Debug)]
enum Made {
    /// A file reserved by name, empty and open for writing; none once a save filled it.
    File(Option<ReservedFile>),
    /// A new folder of an output; for QR images, the PDF they go with.
    Folder {
        beside: Option<PathBuf>,
        held: Option<WritableFolder>,
    },
    /// The new folder of a task's files, made in the folder that was chosen.
    Task {
        chosen: PathBuf,
        held: WritableFolder,
    },
}

/// One thing made, and whether a save used it.
#[derive(Debug)]
struct Prepared {
    path: PathBuf,
    made: Made,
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

/// Makes the folders `paths` above an output, or one a worker asks for, with `make`, which gives
/// those it made, counted against the same bounds as what is made for the results.
pub(super) fn make_above<T>(
    paths: &[&Path],
    make: impl FnOnce() -> io::Result<Vec<T>>,
) -> io::Result<Vec<T>> {
    let made = prepared();
    let bytes: usize = made.iter().map(Prepared::path_bytes).sum();
    above().made_within(made.len(), bytes, paths, make)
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

    /// Has `make` make `paths` where they fit beside `made` records of `bytes`, and counts them all
    /// where it made any.
    fn made_within<T>(
        &mut self,
        made: usize,
        bytes: usize,
        paths: &[&Path],
        make: impl FnOnce() -> io::Result<Vec<T>>,
    ) -> io::Result<Vec<T>> {
        let more = paths.iter().map(|path| path.as_os_str().len()).sum();
        // As many as `paths`, not one more.
        let made = made + self.made + paths.len().saturating_sub(1);
        if !has_room(made, bytes.saturating_add(self.bytes), more) {
            return Err(FileError::TooManyMade.into());
        }
        let done = make()?;
        if !done.is_empty() {
            paths.iter().for_each(|path| self.charge(path));
        }
        Ok(done)
    }
}

impl Prepared {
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

/// Records `made` at `path`, just made.
fn record(path: &Path, made: Made) {
    prepared().push(Prepared {
        path: path.to_path_buf(),
        made,
        used: false,
    });
}

/// Reserves the new file `path`: made empty and private, and held open, so that its save writes
/// into it when no folder is open to writing. Fails where something is there.
pub(crate) fn reserve_file(path: &Path) -> Result<(), FileError> {
    in_parent!(parent::reserve_file(path.to_path_buf()));
    room_for(&[path])?;
    let file = SAVES.reserve_file(path)?;
    record(path, Made::File(Some(file)));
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
            held: Some(held),
        },
    );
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
                );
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

/// What `take` takes out of the record of what was made at `path` and is not used yet.
fn taken<T>(path: &Path, take: impl Fn(&mut Made) -> Option<T>) -> Result<T, FileError> {
    prepared()
        .iter_mut()
        .filter(|entry| entry.path == path && !entry.used)
        .find_map(|entry| take(&mut entry.made))
        .ok_or(FileError::ReservationGone)
}

/// Puts what was made at `path` back into its record with `put`, `used` by a save or not.
fn put_back(path: &Path, used: bool, put: impl FnOnce(&mut Made)) {
    if let Some(entry) = prepared().iter_mut().find(|entry| entry.path == path) {
        put(&mut entry.made);
        entry.used |= used;
    }
}

/// What a save into something made before the seed phrase failed with.
fn failed(error: PublishError) -> FileError {
    match error {
        PublishError::Replaced(_) => FileError::ReservationGone,
        PublishError::LeftCopy { staging, cause } => FileError::FailedSaveLeftCopy {
            staging,
            cause: Box::new(failed(*cause)),
        },
        other => other.into(),
    }
}

/// Has `write` fill the file reserved at `path` and lets it go, as Windows opens it to no other
/// program while it is held; after a failure it is empty again, and another try may fill it.
pub(super) fn fill_file(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<(), FileError> {
    let mut held = taken(path, |made| match made {
        Made::File(held) => held.take(),
        Made::Folder { .. } | Made::Task { .. } => None,
    })?;
    let filled = held.fill(write);
    put_back(path, filled.is_ok(), |made| {
        *made = Made::File(filled.is_err().then_some(held));
    });
    filled.map(|_| ()).map_err(failed)
}

/// Has `write` fill the folder made for an output at `path`, in place; a failure removes what it
/// made there and leaves what another program put in (AUD-012-FUN004), and another try may fill it.
pub(super) fn fill_folder<T>(
    path: &Path,
    write: impl FnOnce(&StagedFolder) -> io::Result<T>,
) -> Result<T, FileError> {
    let mut folder = taken(path, |made| match made {
        Made::Folder { held, .. } => held.take(),
        Made::File(_) | Made::Task { .. } => None,
    })?;
    let filled = folder.fill(write);
    put_back(path, filled.is_ok(), |made| {
        if let Made::Folder { held, .. } = made {
            *held = Some(folder);
        }
    });
    filled.map_err(failed)
}

/// Records that a file was saved in the folder `path`, where that was made for the results.
pub(super) fn mark_used(path: &Path) {
    if let Some(entry) = prepared().iter_mut().find(|entry| entry.path == path) {
        entry.used = true;
    }
}

/// What `work` gives with the folders made at `folders`, for the isolation to grant them.
pub(super) fn with_folders<R>(
    folders: &[PathBuf],
    work: impl FnOnce(&[&WritableFolder]) -> R,
) -> R {
    let list = prepared();
    let granted: Vec<&WritableFolder> = list
        .iter()
        .filter(|entry| folders.contains(&entry.path))
        .filter_map(|entry| match &entry.made {
            Made::Folder { held, .. } => held.as_ref(),
            Made::Task { held, .. } => Some(held),
            Made::File(_) => None,
        })
        .collect();
    work(&granted)
}

/// The numbers of what was made and is held open, which the strict check after the isolation takes
/// as the program's own: the reserved files and the folders granted.
pub(super) fn held_channels() -> Vec<i32> {
    prepared()
        .iter()
        .filter_map(|entry| match &entry.made {
            Made::File(held) => held.as_ref().and_then(ReservedFile::channel),
            Made::Folder { held, .. } => held.as_ref().and_then(WritableFolder::channel),
            Made::Task { held, .. } => held.channel(),
        })
        .collect()
}

/// The folders and reserved files made on a drive that keeps no private permissions (on Windows,
/// no access lists), where the drive's own access applies, for the person to be told.
pub(crate) fn not_private() -> Vec<PathBuf> {
    in_parent!(parent::not_private());
    prepared()
        .iter()
        .filter(|entry| match &entry.made {
            Made::File(held) => held.as_ref().is_some_and(|held| !held.is_private()),
            Made::Folder { held, .. } => held.as_ref().is_some_and(|held| !held.is_private()),
            Made::Task { held, .. } => !held.is_private(),
        })
        .map(|entry| entry.path.clone())
        .collect()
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
    /// A folder that could not be looked into: left, as it may hold something (AUD-022-SEC003).
    Unchecked(PathBuf),
    /// A file that could not be looked at, or is not empty: left, and named a file
    /// (AUD-027-UI001).
    UncheckedFile(PathBuf),
}

/// Removes what was made before the seed phrase and stayed unused, for a command about to end: a
/// file reserved and not written, a folder that holds nothing. Returns what stays. Something that
/// another program put at the name since is left alone.
pub(crate) fn remove_unused() -> Vec<Left> {
    in_parent!(parent::remove_unused());
    remove_unused_within(|_| true)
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
        let Prepared { path, made, used } = entry;
        let kind = match &made {
            Made::File(_) => Kind::File,
            Made::Folder { .. } => Kind::Output,
            Made::Task { .. } => Kind::Task,
        };
        // Another's at the name is left alone, and one that is gone needs nothing.
        let removed = match made {
            _ if used => Ok(()),
            Made::File(held) => held.map_or(Ok(()), ReservedFile::remove),
            Made::Folder { held, .. } => held.map_or(Ok(()), WritableFolder::remove),
            Made::Task { held, .. } => held.remove(),
        };
        if let Err(error) = removed
            && !is_anothers(&error)
            && may_remain(&path)
        {
            left.extend(stays(&path, kind));
        }
        // What stays, the results too, still counts against the bound until the process ends
        // (AUD-022-SEC004).
        if may_remain(&path) {
            charge_left(&path);
        }
    }
    left
}

/// Whether secret-protection-core left a folder because its path leads to another one now: the one
/// refusal of a removal that is not the system's.
fn is_anothers(error: &io::Error) -> bool {
    error.raw_os_error().is_none() && error.kind() == io::ErrorKind::Other
}

/// What was made, for the name of what stays of it.
enum Kind {
    File,
    Output,
    Task,
}

/// What was made as `kind` at `path`, unused and not to be removed, is named as: an output's folder
/// that holds something is what a failed save left, and a task's needs no word then.
fn stays(path: &Path, kind: Kind) -> Option<Left> {
    let named = path.to_path_buf();
    if matches!(kind, Kind::File) {
        return Some(match fs::symlink_metadata(path) {
            Ok(found) if found.is_file() && found.len() == 0 => Left::EmptyFile(named),
            _ => Left::UncheckedFile(named),
        });
    }
    match fs::read_dir(path).map(|mut entries| entries.next().is_none()) {
        Ok(true) => Some(Left::EmptyFolder(named)),
        Ok(false) => matches!(kind, Kind::Output).then_some(Left::PartlyFilled(named)),
        Err(_) => Some(Left::Unchecked(named)),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    /// A reserved file that another program replaced at its name is left to it, and one still at
    /// its name is removed; on Windows through the handle held (AUD-017-SEC006).
    #[test]
    fn a_reservation_replaced_at_its_name_is_left_to_the_new_file() {
        crate::os::in_temporary_folder("mnemocode-replaced-", |folder| {
            let path = folder.join("codes.txt");
            reserve_file(&path).unwrap();
            // Another program puts a file of its own at the name while the reservation is held,
            // which Windows refuses.
            let taken_away = fs::remove_file(&path);
            assert_eq!(taken_away.is_ok(), cfg!(unix), "{taken_away:?}");
            if taken_away.is_ok() {
                fs::write(&path, b"another program's").unwrap();
                assert!(remove_unused_within(|made| made.starts_with(folder)).is_empty());
                assert_eq!(fs::read(&path).unwrap(), b"another program's");
            }
            let unused = folder.join("cards.pdf");
            reserve_file(&unused).unwrap();
            assert!(remove_unused_within(|made| made.starts_with(folder)).is_empty());
            assert!(!unused.exists());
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
        crate::os::in_temporary_folder("mnemocode-above-", |folder| {
            let a = folder.join("a");
            let (b, c) = (a.join("b"), a.join("b").join("c"));
            let mut above = Above::default();
            let nearly = MOST_MADE - 2;
            let made = above
                .made_within(nearly, 0, &[&a, &b], || SAVES.make_folders(&b))
                .unwrap();
            assert_eq!(made, [a, b.clone()]);
            assert_eq!(above.made, 2);
            let refused = above
                .made_within(nearly, 0, &[&c], || SAVES.make_folders(&c))
                .unwrap_err();
            assert_eq!(refused.to_string(), FileError::TooManyMade.to_string());
            assert!(!c.exists());
            assert_eq!(above.made, 2);
            // One there already counts nothing.
            above
                .made_within(0, 0, &[], || SAVES.make_folders(&b))
                .unwrap();
            assert_eq!(above.made, 2);
            // The last one that the bound leaves room for is made.
            above
                .made_within(nearly - 1, 0, &[&c], || SAVES.make_folders(&c))
                .unwrap();
            assert!(c.exists());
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
            let failed = fill_file(&kept, |file| {
                file.write_all(b"half")?;
                Err(io::ErrorKind::StorageFull.into())
            });
            assert!(failed.is_err() && is_reserved(&kept));
            // Its length alone: Windows opens a file still held to nobody else.
            assert_eq!(fs::metadata(&kept).unwrap().len(), 0);
            fill_file(&kept, |file| file.write_all(b"public test record")).unwrap();
            assert!(!is_reserved(&kept));
            // Saved, it opens to other programs while this one still runs.
            assert_eq!(fs::read(&kept).unwrap(), b"public test record");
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
