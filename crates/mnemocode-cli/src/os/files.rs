//! Files: a read stays within its limit and lands in a locked buffer; every result is published by
//! secret-protection-core as a new private file or folder that never replaces anything, staged
//! first, or written into what was made for it before the seed phrase (prepared.rs).

#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "files are opened, read, written and removed here, in the os module, and nowhere else"
)]

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

use mnemocode::random::Random;
use mnemocode::secret::SecretBytes;
use mnemocode::text::limits::InputTooLarge;
use secret_protection_core::{self as spc, PublishError, SaveOptions, StagedFolder};

use super::random::SystemRandom;

mod error;
mod filling;

pub(crate) use error::FileError;
pub(crate) use filling::Filling;
// In a worker the files are the parent's, which runs each public call here (relay.rs).
use super::relay::{in_parent, parent, remote};

/// `path` made absolute against `current` and its `.` and `..` removed by their names, as
/// Node.js's `path.resolve` does; links are not followed.
pub(crate) fn resolve(path: &Path, current: Option<&Path>) -> PathBuf {
    let joined = match current {
        Some(current) if path.is_relative() => current.join(path),
        _ => path.to_path_buf(),
    };
    let mut resolved = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if resolved.parent().is_some() {
                    resolved.pop();
                }
            }
            other => resolved.push(other),
        }
    }
    resolved
}

/// What is at a path: nothing, a folder, or something else; a link is not followed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    /// Nothing.
    None,
    /// A folder.
    Folder,
    /// A file, a link or anything else.
    Other,
}

/// What is at `path`; a failure to look, other than nothing there, is the file system's own.
pub(crate) fn entry_at(path: &Path) -> io::Result<Entry> {
    in_parent!(parent::entry_at(path.to_path_buf()));
    match fs::symlink_metadata(path) {
        Ok(found) if found.is_dir() => Ok(Entry::Folder),
        Ok(_) => Ok(Entry::Other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Entry::None),
        Err(error) => Err(error),
    }
}

/// `path` with its links resolved, which must exist.
pub(crate) fn real_path(path: &Path) -> io::Result<PathBuf> {
    in_parent!(parent::real_path(path.to_path_buf()));
    fs::canonicalize(path)
}

/// What a look at a file to read says of it, a link followed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileLook {
    /// Nothing there: no such name, or a name under a file.
    Nothing,
    /// A folder.
    Folder,
    /// Something else that is no ordinary file.
    NoFile,
    /// An ordinary file: its size, and whether this program may read it.
    File { bytes: u64, readable: bool },
}

/// What is at `path`, without reading it; any other failure leaves that unknown.
pub(crate) fn look_at_file(path: &Path) -> io::Result<FileLook> {
    in_parent!(parent::look_at_file(path.to_path_buf()));
    let found = match fs::metadata(path) {
        Ok(found) => found,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(FileLook::Nothing);
        }
        Err(error) => return Err(error),
    };
    Ok(if found.is_dir() {
        FileLook::Folder
    } else if !found.is_file() {
        FileLook::NoFile
    } else {
        FileLook::File {
            bytes: found.len(),
            readable: fs::File::open(path).is_ok(),
        }
    })
}

/// The most entries of one folder looked at for a listing, of any kind (AUD-027-FUN002).
pub(crate) const MOST_ENTRIES: usize = 65_536;

/// `entries` of a folder, ended with `FileTooLarge` past `most` and with `Interrupted` at a pending
/// signal, so that a folder of many other files neither holds the look without end nor keeps
/// Ctrl+C waiting (AUD-027-FUN002).
fn looked_at<T>(
    entries: impl Iterator<Item = io::Result<T>>,
    most: usize,
) -> impl Iterator<Item = io::Result<T>> {
    entries.enumerate().map(move |(seen, entry)| {
        if seen >= most {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        if seen % 256 == 0 && super::signals::pending_signal().is_some() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        entry
    })
}

/// The ordinary files directly in `folder` whose names end in one of `endings`, in any case, sorted
/// by name: its subfolders and links are left out. One more than `most` ends the look, unsorted,
/// so that the caller refuses a folder of more without a list of them all.
pub(crate) fn files_ending(
    folder: &Path,
    endings: &[&str],
    most: usize,
) -> io::Result<Vec<PathBuf>> {
    if remote() {
        let endings = endings.iter().map(|ending| (*ending).to_owned()).collect();
        return parent::files_ending(folder.to_path_buf(), endings, most);
    }
    let mut found = Vec::new();
    for entry in looked_at(fs::read_dir(folder)?, MOST_ENTRIES) {
        let entry = entry?;
        let named = entry.path().extension().is_some_and(|ending| {
            endings
                .iter()
                .any(|wanted| ending.eq_ignore_ascii_case(wanted))
        });
        if named && entry.file_type()?.is_file() {
            found.push(entry.path());
            // One more than `most` says there are more: none past it is looked for (AUD-024-API002).
            if found.len() > most {
                return Ok(found);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// The folders directly in `folder`, sorted by name: its files and links are left out. One more
/// than `most` ends the look, unsorted, as [`files_ending`] does (AUD-024-API002).
pub(crate) fn folders_in(folder: &Path, most: usize) -> io::Result<Vec<PathBuf>> {
    in_parent!(parent::folders_in(folder.to_path_buf(), most));
    let mut found = Vec::new();
    for entry in looked_at(fs::read_dir(folder)?, MOST_ENTRIES) {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            found.push(entry.path());
            if found.len() > most {
                return Ok(found);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// How every save of this program is made: also on a drive that keeps no access rights, which the
/// person is told of before the secret (gate.rs), and where the file system has neither hard links
/// nor a rename that refuses a taken name.
pub(super) const SAVES: SaveOptions = SaveOptions::new().allow_open_volume().reserve_name();

/// [`SAVES`] for a save at `path` or in the folder `path`. Beneath a folder made for the results the
/// oldest Landlock lets no name move between folders, and that folder is this user's alone: the
/// copy is staged beside its name there.
fn saves_at(path: &Path) -> SaveOptions {
    if super::prepared::beneath_prepared(path) {
        SAVES.stage_beside()
    } else {
        SAVES
    }
}

/// Whether this program may make a file in `folder`, its protections counted: tried with an empty
/// one that is removed at once, as a look at the permissions would not see them. One that could
/// not be removed counts against the bound of what a command makes (AUD-022-SEC004).
pub(crate) fn may_write(folder: &Path) -> bool {
    in_parent!(parent::may_write(folder.to_path_buf()));
    // Admitted before it is made, at the whole length of the name secret-protection-core gives it.
    if !super::prepared::has_room_for(&folder.join(".staging-0000000000000000")) {
        return false;
    }
    match saves_at(folder).try_folder(folder) {
        Ok(_) => true,
        Err(PublishError::LeftCopy { staging, .. }) => {
            super::prepared::charge_left(&staging);
            false
        }
        Err(_) => false,
    }
}

/// Makes `folder` with every missing folder above it, each private like the folders of exports, as
/// the preflight does for each output's parent before any secret (ARCHITECTURE.md §5). Each is
/// counted with what is made for the results, so a worker taken over makes no more than any
/// command does (AUD-020-SEC005); one there already counts nothing.
pub(crate) fn make_folders(folder: &Path) -> io::Result<()> {
    in_parent!(parent::make_folders(folder.to_path_buf()));
    let missing: Vec<&Path> = folder
        .ancestors()
        .take_while(|path| !path.as_os_str().is_empty() && !path.is_dir())
        .collect();
    super::prepared::make_above(&missing, || SAVES.make_folders(folder)).map(|_| ())
}

/// Whether something may still be at `path`: all but a look that says nothing is there, so that
/// one that cannot be looked at is named, not passed over (AUD-022-SEC003).
pub(super) fn may_remain(path: &Path) -> bool {
    !fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

/// Removes every staged file and folder that a save or [`may_write`] left, for a process about to
/// end, once no save is under way; those that stay, which may still hold a private copy.
pub(crate) fn remove_left() -> Vec<PathBuf> {
    in_parent!(parent::remove_left());
    spc::remove_left()
}

/// The file at `path`, read whole into a locked buffer, never more than `limit` bytes: one more is
/// refused as too large, naming `what`. A missing or unreadable file is refused as unreadable;
/// with `regular_only`, a folder, a device or a pipe is refused without waiting for a writer.
pub(crate) fn read_secret_file(
    path: &Path,
    limit: usize,
    what: &'static str,
    regular_only: bool,
) -> Result<SecretBytes, FileError> {
    if !super::protect::may_read_secret() {
        return Err(FileError::NotIsolated);
    }
    in_parent!(parent::read_secret_file(
        path.to_path_buf(),
        limit,
        what.to_owned(),
        regular_only
    ));
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    if regular_only {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let mut file = options
        .open(path)
        .map_err(|_| FileError::Unreadable(what))?;
    let metadata = file.metadata().map_err(|_| FileError::Unreadable(what))?;
    if regular_only && !metadata.is_file() {
        return Err(FileError::NotRegular(what));
    }
    let capacity = usize::try_from(metadata.len())
        .unwrap_or(limit)
        .min(limit)
        .saturating_add(1);
    read_bounded(&mut file, capacity, limit, what)
}

/// The regular file at `path`, which holds no secret, such as the picture of a pattern, read whole:
/// never more than `limit` bytes, refused as [`read_secret_file`] refuses; nothing of it is locked,
/// so that it takes none of the lock budget that the secrets need.
pub(crate) fn read_public_file(
    path: &Path,
    limit: usize,
    what: &'static str,
) -> Result<Vec<u8>, FileError> {
    in_parent!(parent::read_public_file(
        path.to_path_buf(),
        limit,
        what.to_owned()
    ));
    let file = open_regular(path, what)?;
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| FileError::Unreadable(what))?;
    if bytes.len() > limit {
        return Err(FileError::TooLarge(InputTooLarge::new(what, limit)));
    }
    Ok(bytes)
}

/// The regular file at `path` that holds a secret too large for the lock budget, such as a
/// pattern's PDF: read whole into a buffer of its size, never more than `limit` bytes, then kept
/// as such a file is written ([`SecretBytes::large`]): in pages of its own, locked only while the
/// budget holds it, and wiped when dropped.
pub(crate) fn read_large_secret_file(
    path: &Path,
    limit: usize,
    what: &'static str,
) -> Result<SecretBytes, FileError> {
    if !super::protect::may_read_secret() {
        return Err(FileError::NotIsolated);
    }
    in_parent!(parent::read_large_secret_file(
        path.to_path_buf(),
        limit,
        what.to_owned()
    ));
    let file = open_regular(path, what)?;
    let size = file
        .metadata()
        .map_err(|_| FileError::Unreadable(what))?
        .len();
    let size = usize::try_from(size)
        .ok()
        .filter(|n| *n <= limit)
        .ok_or_else(|| FileError::TooLarge(InputTooLarge::new(what, limit)))?;
    read_fixed_large(file, size, what)
}

fn read_fixed_large(
    mut reader: impl Read,
    size: usize,
    what: &'static str,
) -> Result<SecretBytes, FileError> {
    // A changing file must not double the admitted allocation before the next
    // budget check. Read only into this fixed owner, then probe EOF on the stack.
    let mut held = SecretBytes::large_zeroed(what, size);
    reader.read_exact(&mut held).map_err(|error| {
        if error.kind() == io::ErrorKind::UnexpectedEof {
            FileError::Changed(what)
        } else {
            FileError::Unreadable(what)
        }
    })?;
    let mut extra = zeroize::Zeroizing::new([0_u8; 1]);
    let count = loop {
        match reader.read(&mut *extra) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => break result.map_err(|_| FileError::Unreadable(what))?,
        }
    };
    // Even the sentinel may be a secret byte when a file grows.
    if count != 0 {
        return Err(FileError::Changed(what));
    }
    Ok(held)
}

/// Whether the regular file at `path` begins with `prefix`; reads no more than `prefix`'s length.
pub(crate) fn file_starts_with(path: &Path, prefix: &[u8]) -> bool {
    in_parent!(parent::file_starts_with(
        path.to_path_buf(),
        prefix.to_vec()
    ));
    let Ok(file) = open_regular(path, "The file") else {
        return false;
    };
    let mut start = Vec::with_capacity(prefix.len());
    file.take(prefix.len() as u64)
        .read_to_end(&mut start)
        .is_ok_and(|_| start == prefix)
}

/// The first `most` bytes of the regular file at `path`, fewer where it is shorter; refused where it
/// cannot be opened or read, told apart from a file that starts otherwise (AUD-026-FUN001).
pub(crate) fn file_start(path: &Path, most: usize) -> Result<Vec<u8>, FileError> {
    in_parent!(parent::file_start(path.to_path_buf(), most));
    let file = open_regular(path, "The file")?;
    let mut start = Vec::with_capacity(most);
    file.take(most as u64)
        .read_to_end(&mut start)
        .map_err(|_| FileError::Unreadable("The file"))?;
    Ok(start)
}

/// The regular file at `path`, opened to read without waiting on a pipe; `what` names it in a
/// refusal of something else at the path.
fn open_regular(path: &Path, what: &'static str) -> Result<File, FileError> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    // Windows opens no folder: what lies at the path then names the refusal, as Unix's open does.
    let file = options.open(path).map_err(|_| match fs::metadata(path) {
        Ok(metadata) if !metadata.is_file() => FileError::NotAFile(what),
        _ => FileError::Unreadable(what),
    })?;
    let metadata = file.metadata().map_err(|_| FileError::Unreadable(what))?;
    if !metadata.is_file() {
        return Err(FileError::NotAFile(what));
    }
    Ok(file)
}

/// What `reader` gives to its end, into a locked buffer of `capacity` bytes that grows to at most
/// `limit` + 1 by copying into a larger locked one: one byte past `limit` is refused as too large.
pub(crate) fn read_bounded(
    reader: &mut impl Read,
    capacity: usize,
    limit: usize,
    what: &'static str,
) -> Result<SecretBytes, FileError> {
    let mut held = SecretBytes::zeroed(what, capacity.clamp(1, limit.saturating_add(1)));
    let mut length = 0;
    loop {
        // An ending signal stops the read, and the command ends with it (main): seen before each
        // read, so also one that came between reads or before the first.
        if super::signals::pending_signal().is_some() {
            return Err(FileError::Unreadable(what));
        }
        if length == held.len() {
            if length > limit {
                return Err(FileError::TooLarge(InputTooLarge::new(what, limit)));
            }
            let larger_length = length.saturating_mul(2).clamp(1, limit.saturating_add(1));
            let mut larger = SecretBytes::zeroed(what, larger_length);
            if let (Some(target), Some(source)) = (larger.get_mut(..length), held.get(..length)) {
                target.copy_from_slice(source);
            }
            held = larger;
        }
        let Some(space) = held.get_mut(length..) else {
            break;
        };
        match reader.read(space) {
            Ok(0) => break,
            Ok(count) => length += count,
            // An ending signal is seen before the next read.
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return Err(FileError::Unreadable(what)),
        }
        if length > limit {
            return Err(FileError::TooLarge(InputTooLarge::new(what, limit)));
        }
    }
    let mut exact = SecretBytes::zeroed(what, length);
    if let Some(source) = held.get(..length) {
        exact.copy_from_slice(source);
    }
    Ok(exact)
}

/// The system's temporary folder.
pub(crate) fn temporary_folder() -> PathBuf {
    std::env::temp_dir()
}

/// What `work` gives in a new private folder of the system's temporary folder, named from `prefix`
/// and removed afterwards: the self-test's and the tests' own, which hold public examples alone.
pub(crate) fn in_temporary_folder<T>(prefix: &str, work: impl FnOnce(&Path) -> T) -> io::Result<T> {
    // A worker reads and writes no folder of its own.
    in_parent!(Err(io::ErrorKind::Unsupported.into()));
    let random = SystemRandom
        .below(u32::MAX)
        .map_err(|error| io::Error::other(error.to_string()))?;
    let folder = temporary_folder().join(format!("{prefix}{random:08x}"));
    spc::new_private_folder(&folder)?;
    let result = work(&folder);
    let _removed = fs::remove_dir_all(&folder);
    Ok(result)
}

/// Publishes `bytes` as a new private file at `path`, never replacing anything (the module's top).
pub(crate) fn publish_new_file(path: &Path, bytes: &[u8]) -> Result<(), FileError> {
    in_parent!(parent::publish_new_file(path.to_path_buf(), bytes.to_vec()));
    publish_written_file(path, |file| Ok(file.write_all(bytes)?))
}

/// Stops a save once an ending signal has come: the command ends with it (main), and nothing more
/// is drawn or published.
pub(crate) fn stop_if_signalled() -> Result<(), FileError> {
    if super::signals::pending_signal().is_some() {
        return Err(FileError::System(io::ErrorKind::Interrupted.into()));
    }
    Ok(())
}

/// Publishes the new private file at `path` that `write` fills, as a file too large for memory is
/// written: it fills the staged copy, and nothing is at `path` unless it succeeds. A file reserved
/// at `path` before the seed phrase is filled itself, as no folder may be written then.
pub(crate) fn publish_written_file(
    path: &Path,
    write: impl FnOnce(&mut dyn Write) -> Result<(), FileError>,
) -> Result<(), FileError> {
    // A worker writes the whole file in its memory, and the parent publishes it.
    if remote() {
        let mut bytes = zeroize::Zeroizing::new(Vec::new());
        write(&mut *bytes)?;
        return parent::publish_new_file(path.to_path_buf(), bytes.to_vec());
    }
    let write = |file: &mut File| write(file).map_err(io::Error::from);
    if super::prepared::is_reserved(path) {
        return super::prepared::fill_file(path, write);
    }
    saves_at(path).publish_file(path, write)?;
    // A folder made for files before the seed phrase holds one now.
    if let Some(parent) = path.parent() {
        super::prepared::mark_used(parent);
    }
    Ok(())
}

/// A new folder of an export, claimed before anything secret is read and published afterwards
/// under the same name.
#[derive(Debug)]
pub(crate) struct Folder {
    target: PathBuf,
    taken: String,
}

impl Folder {
    /// Claims `path`, resolved: refused with `taken` when something is there already, and when it
    /// is blank.
    pub(crate) fn claim(
        path: &Path,
        current: Option<&Path>,
        taken: String,
    ) -> Result<Self, FileError> {
        if path.as_os_str().to_string_lossy().trim().is_empty() {
            return Err(FileError::BlankPath);
        }
        let target = resolve(path, current);
        // The new folder that the command made for it before the seed phrase is its own.
        if super::prepared::is_prepared_folder(&target) {
            return Ok(Self { target, taken });
        }
        if entry_at(&target)? != Entry::None {
            return Err(FileError::Taken(taken));
        }
        Ok(Self { target, taken })
    }

    /// Has `write` fill the folder, then publishes it whole ([`publish_new_folder`]).
    pub(crate) fn publish<T>(
        &self,
        write: impl FnOnce(&Filling<'_>) -> Result<T, FileError>,
    ) -> Result<T, FileError> {
        publish_new_folder(&self.target, &self.taken, write)
    }
}

/// Publishes a new private folder at `target` that `write` fills: staged, and at its name only once
/// it is whole, refused with `taken` where something took the name meanwhile. One made for the
/// export before the seed phrase is filled itself, and a failure takes back what `write` made.
pub(crate) fn publish_new_folder<T>(
    target: &Path,
    taken: &str,
    write: impl FnOnce(&Filling<'_>) -> Result<T, FileError>,
) -> Result<T, FileError> {
    in_parent!(super::relay::publish_folder(target, taken, write));
    let write = |folder: &StagedFolder| write(&Filling::Here(folder)).map_err(io::Error::from);
    if super::prepared::is_prepared_folder(target) {
        return super::prepared::fill_folder(target, write);
    }
    if let Some(parent) = target.parent() {
        make_folders(parent)?;
    }
    match saves_at(target).publish_folder(target, write) {
        Ok((value, _)) => Ok(value),
        Err(PublishError::Taken(_)) => Err(FileError::Taken(taken.to_owned())),
        Err(failure) => Err(failure.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A listing ends past the most entries it looks at, of whatever kind (AUD-027-FUN002).
    #[test]
    fn a_listing_ends_past_the_most_entries_it_looks_at() {
        let entries = || (0..5).map(Ok::<_, io::Error>);
        let all: io::Result<Vec<_>> = looked_at(entries(), 5).collect();
        assert_eq!(all.unwrap(), [0, 1, 2, 3, 4]);
        let past: io::Result<Vec<_>> = looked_at(entries(), 3).collect();
        assert_eq!(past.unwrap_err().kind(), io::ErrorKind::FileTooLarge);
    }
    use mnemocode::refusal::Refusal;

    /// The names in `folder`, sorted.
    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// A path that cannot be looked at may still hold something, and is named; one that is gone
    /// is not (AUD-022-SEC003).
    #[cfg(unix)]
    #[test]
    fn a_path_that_cannot_be_looked_at_may_remain() {
        use std::os::unix::fs::PermissionsExt;
        in_temporary_folder("mnemocode-may-remain-", |folder| {
            let closed = folder.join("closed");
            fs::create_dir(&closed).unwrap();
            assert!(!may_remain(&closed.join("gone")));
            fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
            // An account that reads past permissions, such as root, sees that it is gone.
            let looked = fs::symlink_metadata(closed.join("gone"));
            let expected = !looked.is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
            assert_eq!(may_remain(&closed.join("gone")), expected);
            fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).unwrap();
        })
        .unwrap();
    }

    /// A thread that Landlock ABI 1 lets write beneath a task's folder alone, as Linux 5.13 to
    /// 5.18 do after the isolation, saves files and folders there and finds the folder writable.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_task_saves_files_and_folders_under_the_oldest_landlock() {
        use landlock::{
            ABI, Access, AccessFs, PathBeneath, Ruleset, RulesetAttr, RulesetCreatedAttr,
            RulesetStatus,
        };
        in_temporary_folder("mnemocode-landlock-1-", |folder| {
            let task = super::super::prepared::task_folder(folder, "design-files").unwrap();
            let within = task.clone();
            let saved = std::thread::spawn(move || {
                let rights = AccessFs::from_all(ABI::V1);
                let status = Ruleset::default()
                    .handle_access(rights)
                    .and_then(Ruleset::create)
                    .and_then(|rules| {
                        rules.add_rule(PathBeneath::new(File::open(&within).unwrap(), rights))
                    })
                    .and_then(|rules| rules.restrict_self())
                    .unwrap();
                if status.ruleset == RulesetStatus::NotEnforced {
                    return false;
                }
                assert!(may_write(&within));
                publish_new_file(&within.join("codes.txt"), b"public codes").unwrap();
                publish_new_folder(&within.join("qr-codes"), "taken", |qr| {
                    qr.file("1.png", b"public picture")
                })
                .unwrap();
                true
            });
            if saved.join().unwrap() {
                assert_eq!(names_in(&task), ["codes.txt", "qr-codes"]);
                assert_eq!(names_in(&task.join("qr-codes")), ["1.png"]);
            }
            fs::remove_dir_all(&task).unwrap();
            let _left =
                super::super::prepared::remove_unused_within(|path| path.starts_with(folder));
        })
        .unwrap();
    }

    /// A save leaves its file and no staged copy; a failed or cancelled one leaves nothing, gives its
    /// own failure, and never takes a name that is taken.
    #[test]
    fn a_save_leaves_its_file_alone_or_nothing() {
        in_temporary_folder("mnemocode-saves-", |folder| {
            let path = folder.join("codes.txt");
            let failed = publish_written_file(&path, |file| {
                file.write_all(b"half")?;
                Err(FileError::BlankPath)
            });
            assert!(matches!(failed, Err(FileError::BlankPath)), "{failed:?}");
            assert!(names_in(folder).is_empty());
            publish_new_file(&path, b"public codes").unwrap();
            assert_eq!(names_in(folder), ["codes.txt"]);
            let taken = publish_new_file(&path, b"others").unwrap_err();
            assert!(
                matches!(&taken, FileError::System(error)
                    if error.kind() == io::ErrorKind::AlreadyExists),
                "{taken:?}"
            );
            assert_eq!(fs::read(&path).unwrap(), b"public codes");
            assert!(may_write(folder) && !may_write(&folder.join("absent")));
            assert_eq!(names_in(folder), ["codes.txt"]);
        })
        .unwrap();
    }

    /// A folder is at its name only once it is whole, with the folders made in it; a failure leaves
    /// nothing, and a taken name is refused in the caller's words.
    #[test]
    fn a_folder_is_published_whole_or_not_at_all() {
        in_temporary_folder("mnemocode-folders-", |folder| {
            let target = folder.join("above").join("cards");
            let written = publish_new_folder(&target, "taken", |into| {
                into.file("01.pdf", b"public card")?;
                into.folder("share-1")?.file("02.pdf", b"another")?;
                assert!(!target.exists());
                Ok(2)
            });
            assert_eq!(written.unwrap(), 2);
            assert_eq!(names_in(&target), ["01.pdf", "share-1"]);
            assert_eq!(
                fs::read(target.join("share-1").join("02.pdf")).unwrap(),
                b"another"
            );
            let taken = publish_new_folder(&target, "taken", |_| Ok(())).unwrap_err();
            assert!(
                matches!(&taken, FileError::Taken(told) if told == "taken"),
                "{taken:?}"
            );
            let failed: Result<(), _> =
                publish_new_folder(&folder.join("failed"), "taken", |into| {
                    into.file("01.pdf", b"public card")?;
                    Err(FileError::BlankPath)
                });
            assert!(matches!(failed, Err(FileError::BlankPath)), "{failed:?}");
            assert_eq!(names_in(folder), ["above"]);
        })
        .unwrap();
    }

    // AUD-012-FUN004: a save into a folder made for it that fails removes what it made there, and
    // leaves what another program put there.
    #[test]
    fn a_failed_save_into_a_prepared_folder_leaves_what_others_put_there() {
        in_temporary_folder("mnemocode-filled-", |folder| {
            let target = folder.join("cards");
            super::super::prepared::prepare_folder(&target, None).unwrap();
            let failed: Result<(), FileError> = publish_new_folder(&target, "cards", |into| {
                into.file("01.pdf", b"public card")?;
                fs::write(target.join("other.txt"), b"another program's").unwrap();
                Err(FileError::System(io::ErrorKind::Other.into()))
            });
            assert!(failed.is_err());
            assert!(!target.join("01.pdf").exists());
            assert_eq!(
                fs::read(target.join("other.txt")).unwrap(),
                b"another program's"
            );
            let _kept =
                super::super::prepared::remove_unused_within(|path| path.starts_with(folder));
        })
        .unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_missing_folders_above_an_output_are_made_private() {
        use std::os::unix::fs::PermissionsExt;
        in_temporary_folder("mnemocode-parents-", |folder| {
            let deepest = folder.join("cards/2026");
            make_folders(&deepest).unwrap();
            for made in [folder.join("cards"), deepest.clone()] {
                let mode = fs::metadata(&made).unwrap().permissions().mode() & 0o777;
                assert_eq!(mode, 0o700, "{}", made.display());
            }
            // A folder that is there already is taken as it is.
            make_folders(&deepest).unwrap();
        })
        .unwrap();
    }

    #[test]
    fn paths_resolve_by_their_names() {
        let current = Path::new("/home/someone/work");
        assert_eq!(
            resolve(Path::new("../cards/./a.pdf"), Some(current)),
            PathBuf::from("/home/someone/cards/a.pdf")
        );
        assert_eq!(
            resolve(Path::new("/../x"), Some(current)),
            PathBuf::from("/x")
        );
    }

    #[test]
    fn a_read_never_takes_more_than_its_limit() {
        let mut short = &b"abc"[..];
        let read = read_bounded(&mut short, 1, 8, "The file");
        assert!(read.is_ok_and(|bytes| bytes.as_ref() == b"abc"));
        let mut long = &b"abcdefghij"[..];
        let refused = read_bounded(&mut long, 2, 8, "The file");
        assert!(matches!(refused, Err(FileError::TooLarge(_))));
        let mut exact = &b"abcdefgh"[..];
        assert!(read_bounded(&mut exact, 8, 8, "The file").is_ok_and(|bytes| bytes.len() == 8));
    }

    #[test]
    fn large_file_reads_never_grow_the_admitted_buffer() {
        let stable = read_fixed_large(&b"abc"[..], 3, "The public file").unwrap();
        assert_eq!(&*stable, b"abc");
        assert_eq!(stable.reserved_bytes(), 3);
        assert!(matches!(
            read_fixed_large(&b"abcd"[..], 3, "The public file"),
            Err(FileError::Changed(_))
        ));
        assert!(matches!(
            read_fixed_large(&b"ab"[..], 3, "The public file"),
            Err(FileError::Changed(_))
        ));
    }

    #[test]
    fn the_failures_of_a_save_name_what_stayed() {
        let failure = FileError::FailedSaveLeftCopy {
            staging: PathBuf::from("/out/.staging-0123456789012345"),
            cause: Box::new(FileError::Taken(
                "Something is at /out/a.pdf already.".to_owned(),
            )),
        };
        assert_eq!(
            failure.to_string(),
            "The save failed (something is at /out/a.pdf already), and its private staged copy \
             /out/.staging-0123456789012345, which may hold part of it, could not be removed: \
             delete it."
        );
        assert_eq!(failure.code(), "failed-save-left-staging-copy");
    }
}
