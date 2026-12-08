//! Files: a read stays within its limit and lands in a locked buffer; every result is published as
//! a new private file or folder that never replaces anything. A file is staged beside its
//! destination, then hard-linked to its name, which fails where the name exists; without hard
//! links, an empty private file reserves the name first. Staging folders are recorded so that an
//! exit after a signal removes them ([`remove_left`]).

#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "files are opened, read, written and removed here, in the os module, and nowhere else"
)]

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use mnemocode::random::Random;
use mnemocode::secret::SecretBytes;
use mnemocode::text::limits::InputTooLarge;
// Renames never over something at the name (AlreadyExists); Unsupported where the file system
// cannot refuse a taken name so, and the files are then moved into a new folder.
use secret_protection_core::rename_new;

use super::random::SystemRandom;

mod error;

pub(crate) use error::FileError;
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

/// The ordinary files directly in `folder` whose names end in one of `endings`, in any case, sorted
/// by name: its subfolders and links are left out.
pub(crate) fn files_ending(folder: &Path, endings: &[&str]) -> io::Result<Vec<PathBuf>> {
    if remote() {
        let endings = endings.iter().map(|ending| (*ending).to_owned()).collect();
        return parent::files_ending(folder.to_path_buf(), endings);
    }
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let named = entry.path().extension().is_some_and(|ending| {
            endings
                .iter()
                .any(|wanted| ending.eq_ignore_ascii_case(wanted))
        });
        if named && entry.file_type()?.is_file() {
            found.push(entry.path());
        }
    }
    found.sort();
    Ok(found)
}

/// The folders directly in `folder`, sorted by name: its files and links are left out.
pub(crate) fn folders_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    in_parent!(parent::folders_in(folder.to_path_buf()));
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            found.push(entry.path());
        }
    }
    found.sort();
    Ok(found)
}

/// Whether this program may make a file in `folder`, its protections counted: tried with a private
/// folder that is removed at once, as a look at the permissions would not see them.
pub(crate) fn may_write(folder: &Path) -> bool {
    in_parent!(parent::may_write(folder.to_path_buf()));
    make_staging(&folder.join(".mnemocode-check-"))
        .is_ok_and(|staging| remove_staging(&staging, false).is_ok())
}

/// Makes `folder` with every missing folder above it, each private like the folders of exports, as
/// the preflight does for each output's parent before any secret (ARCHITECTURE.md §5).
pub(crate) fn make_folders(folder: &Path) -> io::Result<()> {
    in_parent!(parent::make_folders(folder.to_path_buf()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)
    }
    #[cfg(not(unix))]
    fs::create_dir_all(folder)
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

/// The staging folders and files not yet removed, and the output folders being filled, each with
/// the identity it was made with, noted once made; an exit at once removes them ([`remove_left`]).
static TEMPORARY: Mutex<Vec<(PathBuf, Identity)>> = Mutex::new(Vec::new());

/// What this program made, each path with the identity it was made with.
type MadeHere = Vec<(PathBuf, Option<Identity>)>;

/// The folder made before the seed phrase that a save fills in place, and what this program made
/// in it: what a failed or cancelled save removes, leaving what another program put there
/// (AUD-012-FUN004).
static FILLING: Mutex<Option<(PathBuf, MadeHere)>> = Mutex::new(None);

/// Records `path`, just made with the identity `made`, where it lies in the folder being filled.
fn made_while_filling(path: &Path, made: Option<Identity>) {
    if let Ok(mut filling) = FILLING.lock()
        && let Some((folder, list)) = filling.as_mut()
        && path.parent() == Some(folder.as_path())
    {
        list.push((path.to_path_buf(), made));
    }
}

/// Removes from `folder` what this program made in it, each while it is still the one made, and
/// nothing once `folder` is no longer the one made before the seed phrase.
fn remove_made(folder: &Path, made: &[(PathBuf, Option<Identity>)]) -> io::Result<()> {
    if !super::prepared::still_reserved(folder) {
        return Ok(());
    }
    for (path, identity) in made {
        if identity.is_some() && identity_of(path) == *identity {
            remove_any(path)?;
        }
    }
    Ok(())
}

/// What tells a file or folder from another one made at its path since: its device and inode on
/// Unix, its volume and file identifier on Windows (windows.rs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Identity(u64, u128);

/// The [`Identity`] of what lies at `path`, a link itself and not what it points to; none where it
/// cannot be read, which no cleanup takes for the one made (AUD-017-SEC006).
pub(super) fn identity_of(path: &Path) -> Option<Identity> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let metadata = fs::symlink_metadata(path).ok()?;
        Some(Identity(metadata.dev(), u128::from(metadata.ino())))
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use std::os::windows::io::AsHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        };
        // Attributes only, a folder too, and a link itself.
        let held = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .ok()?;
        let (volume, id) = super::windows::file_id(held.as_handle())?;
        Some(Identity(volume, id))
    }
}

/// The [`Identity`] of the file `file` holds, read through its handle: the one made, whatever its
/// name holds now (AUD-018-SEC002).
pub(super) fn identity_of_file(file: &File) -> Option<Identity> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let metadata = file.metadata().ok()?;
        Some(Identity(metadata.dev(), u128::from(metadata.ino())))
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsHandle;
        let (volume, id) = super::windows::file_id(file.as_handle())?;
        Some(Identity(volume, id))
    }
}

/// Records `path`, made with the identity `made`, for [`remove_left`]: noted only once it is made.
fn note(path: &Path, made: Identity) {
    if let Ok(mut temporary) = TEMPORARY.lock() {
        temporary.push((path.to_path_buf(), made));
    }
}

/// The identity `path` was noted with.
fn noted(path: &Path) -> Option<Identity> {
    let temporary = TEMPORARY.lock().ok()?;
    temporary
        .iter()
        .find(|(noted, _)| noted == path)
        .map(|(_, made)| *made)
}

fn forget(path: &Path) {
    if let Ok(mut temporary) = TEMPORARY.lock() {
        temporary.retain(|(noted, _)| noted != path);
    }
}

/// Removes at once every staging folder that its owner has not removed, and every output folder
/// still being filled while it is still the one made, for a process about to end; returns those
/// that could not be removed, which may still hold a private copy.
pub(crate) fn remove_left() -> Vec<PathBuf> {
    in_parent!(parent::remove_left());
    let Ok(mut temporary) = TEMPORARY.lock() else {
        return Vec::new();
    };
    let mut left = Vec::new();
    for (folder, made) in temporary.drain(..) {
        // Each is noted, once made, with the identity it was made with. One that can no longer be
        // told from another is left and named, as it may hold a copy of the result.
        let removable = match identity_of(&folder) {
            Some(now) if now == made => true,
            // Another's, made at its name since: left alone.
            Some(_) => continue,
            None => false,
        };
        if (!removable || remove_any(&folder).is_err()) && folder.exists() {
            left.push(folder);
        }
    }
    left
}

/// The characters of a staging folder's random suffix.
const SUFFIX: &[u8; 36] = b"abcdefghijklmnopqrstuvwxyz0123456789";

/// A new private staging folder whose name is `prefix` and six random characters, recorded until
/// [`remove_staging`].
fn make_staging(prefix: &Path) -> io::Result<PathBuf> {
    loop {
        let folder = random_name(prefix)?;
        match private_folder(&folder) {
            Ok(()) => {
                note(&folder, made_identity(&folder)?);
                return Ok(folder);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
}

/// The identity of the folder just made at `folder`, for its cleanup to tell it from another; one
/// that cannot be read is removed while empty, and the making fails.
fn made_identity(folder: &Path) -> io::Result<Identity> {
    identity_of(folder).ok_or_else(|| {
        let _removed = fs::remove_dir(folder);
        io::Error::other("the folder just made could not be told from another one at its name")
    })
}

/// Removes the staging `folder` with all it holds, or only when it is `empty`, while it is still
/// the one made, as noted; one that is not, or cannot be told from another, stays recorded and is
/// refused, for the caller to name it (AUD-018-SEC002).
fn remove_staging(folder: &Path, empty: bool) -> io::Result<()> {
    if fs::symlink_metadata(folder).is_err_and(|error| error.kind() == io::ErrorKind::NotFound) {
        forget(folder);
        return Ok(());
    }
    if identity_of(folder).is_none() || identity_of(folder) != noted(folder) {
        return Err(io::Error::other(
            "the staging folder is no longer the one made",
        ));
    }
    if empty {
        fs::remove_dir(folder)?;
    } else {
        fs::remove_dir_all(folder)?;
    }
    forget(folder);
    Ok(())
}

/// Removes the file or the folder, with all it holds, at `path`.
fn remove_any(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// `prefix` followed by six random characters.
fn random_name(prefix: &Path) -> io::Result<PathBuf> {
    let mut random = SystemRandom;
    let mut name = prefix.as_os_str().to_owned();
    for _ in 0..6 {
        let index = random
            .below(36)
            .map_err(|error| io::Error::other(error.to_string()))?;
        let at = usize::try_from(index).unwrap_or(0);
        name.push(char::from(SUFFIX.get(at).copied().unwrap_or(b'x')).to_string());
    }
    Ok(PathBuf::from(name))
}

/// A new private staged file beside its target, named `prefix` and six random characters, made
/// with create_new and noted with the identity its handle gives, until [`remove_own_file`]: only
/// what this process made is ever removed (AUD-018-SEC002). It lies in the folder of its target,
/// so that linking it there moves it between no folders, which a kernel's oldest Landlock refuses.
fn staged_file(prefix: &Path) -> Result<(PathBuf, File, Identity), FileError> {
    loop {
        let staged = random_name(prefix)?;
        match private_file(&staged) {
            Ok(file) => {
                let Some(made) = identity_of_file(&file) else {
                    // Made, but not to be told from another: removed through its handle where the
                    // system can, else left, and the save refused.
                    #[cfg(windows)]
                    {
                        use std::os::windows::io::AsHandle;
                        let _removed = super::windows::remove_on_close(file.as_handle());
                    }
                    return Err(FileError::FailedSaveLeftCopy {
                        staging: staged,
                        cause: Box::new(FileError::System(io::Error::other(
                            "the file system gives no identity for the staged copy",
                        ))),
                    });
                };
                note(&staged, made);
                return Ok((staged, file, made));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
}

/// Removes the staged file `file` made at `path` with the identity `made`: on Windows through its
/// handle, that file whatever is at the name now; on Unix by its name, only while that is still the
/// file made, which no descriptor can remove. One that stays is refused, for the caller to name it.
fn remove_own_file(file: File, path: &Path, made: Identity) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsHandle;
        let _by_handle = made;
        let removed = super::windows::remove_on_close(file.as_handle());
        drop(file);
        removed?;
    }
    #[cfg(not(windows))]
    {
        drop(file);
        if identity_of(path) != Some(made) {
            return Err(io::Error::other(
                "the staged copy is no longer the one made",
            ));
        }
        fs::remove_file(path)?;
    }
    forget(path);
    Ok(())
}

/// Removes the staged file after a save failed with `failure`; where it stays, the failure says so.
fn after_failed_file(file: File, staging: &Path, made: Identity, failure: FileError) -> FileError {
    match remove_own_file(file, staging, made) {
        Ok(()) => failure,
        Err(_) => FileError::FailedSaveLeftCopy {
            staging: staging.to_path_buf(),
            cause: Box::new(failure),
        },
    }
}

/// The system's temporary folder.
pub(crate) fn temporary_folder() -> PathBuf {
    std::env::temp_dir()
}

/// What `work` gives in a new private folder of the system's temporary folder, named from `prefix`
/// and removed afterwards; one that cannot be removed stays recorded for [`remove_left`].
pub(crate) fn in_temporary_folder<T>(prefix: &str, work: impl FnOnce(&Path) -> T) -> io::Result<T> {
    // The self-test's and the tests' own: a worker reads and writes no folder of its own.
    in_parent!(Err(io::ErrorKind::Unsupported.into()));
    let folder = make_staging(&temporary_folder().join(prefix))?;
    let result = work(&folder);
    let _recorded = remove_staging(&folder, false);
    Ok(result)
}

/// A new folder that only its owner may open where the file system keeps Unix permissions.
pub(crate) fn private_folder(path: &Path) -> io::Result<()> {
    in_parent!(parent::private_folder(path.to_path_buf()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(path)?;
    }
    #[cfg(not(unix))]
    fs::DirBuilder::new().create(path)?;
    made_while_filling(path, identity_of(path));
    Ok(())
}

/// A new file at `path` that only its owner may read; fails where something is there already.
pub(super) fn private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{DELETE, FILE_GENERIC_WRITE};
        // The right to remove a reserved file through its handle, not by its name (os::prepared).
        options.access_mode(FILE_GENERIC_WRITE | DELETE);
    }
    let file = options.open(path)?;
    made_while_filling(path, identity_of_file(&file));
    Ok(file)
}

/// Writes `bytes` as a new file at `path` that only its owner may read; fails where something is
/// there already.
pub(crate) fn new_private_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    in_parent!(parent::new_private_file(path.to_path_buf(), bytes.to_vec()));
    private_file(path)?.write_all(bytes)
}

/// Removes `staging` after a save failed with `failure`; where it stays, the failure says so.
fn after_failed_staging(staging: &Path, failure: FileError) -> FileError {
    match remove_staging(staging, false) {
        Ok(()) => failure,
        Err(_) => FileError::FailedSaveLeftCopy {
            staging: staging.to_path_buf(),
            cause: Box::new(failure),
        },
    }
}

/// Whether a link failed because the file system has no hard links, such as FAT and exFAT, or a
/// sandbox refuses them, as macOS's isolation does (EPERM) and others may (EACCES): the save then
/// makes the name and renames the staged file over it, in the same folder.
fn no_hard_links(error: &io::Error) -> bool {
    #[cfg(unix)]
    let codes = [
        libc::EPERM,
        libc::EACCES,
        libc::ENOTSUP,
        libc::EOPNOTSUPP,
        libc::ENOSYS,
    ];
    // ERROR_INVALID_FUNCTION and ERROR_NOT_SUPPORTED.
    #[cfg(windows)]
    let codes = [1, 50];
    error
        .raw_os_error()
        .is_some_and(|code| codes.contains(&code))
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
    if let Some(mut reserved) = super::prepared::reserved_file(path)? {
        let written = stop_if_signalled()
            .and_then(|()| write(&mut reserved))
            .and_then(|()| {
                if super::prepared::still_reserved(path) {
                    Ok(())
                } else {
                    Err(FileError::ReservationGone)
                }
            });
        super::prepared::mark_saved(path, written.is_ok());
        return written;
    }
    publish_staged_file(path, |file| {
        write(file)?;
        Ok(true)
    })
    .map(|_| ())
}

/// One publication and cleanup path for ordinary and authenticated file writers: `fill` writes the
/// staged file this process made, which is published under `path` without replacing anything.
fn publish_staged_file(
    path: &Path,
    fill: impl FnOnce(&mut File) -> Result<bool, FileError>,
) -> Result<bool, FileError> {
    let parent = path.parent().unwrap_or(Path::new("."));
    let (staging, mut file, made) = staged_file(&parent.join(".mnemocode-export-"))?;
    let proceed = match fill(&mut file) {
        Ok(proceed) => proceed,
        Err(failure) => return Err(after_failed_file(file, &staging, made, failure)),
    };
    if !proceed {
        remove_own_file(file, &staging, made)?;
        return Ok(false);
    }
    // Whether the staged file got a second name, the published one, beside its own.
    let published = stop_if_signalled().and_then(|()| match fs::hard_link(&staging, path) {
        Ok(()) => Ok(true),
        Err(error) if no_hard_links(&error) => match rename_new(&staging, path) {
            Ok(()) => Ok(false),
            Err(error) if error.kind() == io::ErrorKind::Unsupported => {
                over_reservation(&staging, path).map(|()| false)
            }
            Err(error) => Err(FileError::System(error)),
        },
        Err(error) => Err(FileError::System(error)),
    });
    let linked = match published {
        Ok(linked) => linked,
        Err(failure) => return Err(after_failed_file(file, &staging, made, failure)),
    };
    made_while_filling(path, Some(made));
    // A folder made for files before the seed phrase holds one now.
    super::prepared::mark_saved(parent, true);
    if !linked {
        // The staged file took the name itself: nothing is left at its own, and its handle now
        // holds the published file, which must not be removed through it.
        drop(file);
        forget(&staging);
        return Ok(true);
    }
    remove_own_file(file, &staging, made)
        .map(|()| true)
        .map_err(|_| FileError::LeftStagingCopy {
            saved: path.to_path_buf(),
            staging,
        })
}

/// Moves the staged `temporary` to `path` where neither a hard link nor a rename refuses a taken
/// name: an empty file made here with create_new reserves it, the rename takes it only while it is
/// still that file, and a failed rename removes it only then. A name swapped between that check and
/// the rename is not seen (SECURITY.md).
fn over_reservation(temporary: &Path, path: &Path) -> Result<(), FileError> {
    let held = private_file(path)?;
    // The identity of the empty file this process made, read through its handle.
    let made = identity_of_file(&held);
    drop(held);
    let still_own = || made.is_some() && identity_of(path) == made;
    if !still_own() {
        return Err(FileError::ReservationGone);
    }
    fs::rename(temporary, path).map_err(|renamed| {
        let failure = FileError::System(renamed);
        if !still_own() {
            return failure;
        }
        match fs::remove_file(path) {
            Ok(()) => failure,
            Err(_) => FileError::FailedSaveLeftReservation {
                reservation: path.to_path_buf(),
                cause: Box::new(failure),
            },
        }
    })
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

    /// Has `write` fill a private staging folder named from `prefix`, then publishes it.
    pub(crate) fn publish<T>(
        &self,
        prefix: &str,
        write: impl FnOnce(&Path) -> Result<T, FileError>,
    ) -> Result<T, FileError> {
        publish_new_folder(&self.target, prefix, &self.taken, write)
    }
}

/// Publishes a new private folder at `target`: `write` fills a staging folder beside it, made with
/// `prefix`; the final name is made once the contents are complete, refused with `taken` where
/// something took it meanwhile, and the files are moved in. On failure the staging folder and the
/// unchanged reservation are removed; one that stays is named.
pub(crate) fn publish_new_folder<T>(
    target: &Path,
    prefix: &str,
    taken: &str,
    write: impl FnOnce(&Path) -> Result<T, FileError>,
) -> Result<T, FileError> {
    in_parent!(super::relay::publish_folder(target, prefix, taken, write));
    publish_folder_if(target, prefix, taken, |path| {
        write(path).map(|value| (value, true))
    })
}

/// The shared publication/cleanup path also admits an expected cancellation.
fn publish_folder_if<T>(
    target: &Path,
    prefix: &str,
    taken: &str,
    write: impl FnOnce(&Path) -> Result<(T, bool), FileError>,
) -> Result<T, FileError> {
    if super::prepared::is_prepared_folder(target) {
        return fill_prepared_folder(target, write);
    }
    let parent = target.parent().unwrap_or(Path::new("."));
    make_folders(parent)?;
    let staging = make_staging(&parent.join(prefix))?;
    let mut reservation = None;
    let mut moved = Vec::new();
    let result = write(&staging).and_then(|(result, proceed)| {
        if !proceed {
            remove_staging(&staging, false)?;
            return Ok(result);
        }
        stop_if_signalled()?;
        // The staging folder takes the name, in the same folder, where the file system can refuse
        // a name that is taken: nothing moves between folders.
        match rename_new(&staging, target) {
            Ok(()) => {
                forget(&staging);
                return Ok(result);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(FileError::Taken(taken.to_owned()));
            }
            Err(error) if error.kind() != io::ErrorKind::Unsupported => return Err(error.into()),
            Err(_) => {}
        }
        match private_folder(target) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(FileError::Taken(taken.to_owned()));
            }
            Err(error) => return Err(error.into()),
        }
        let made = made_identity(target)?;
        note(target, made);
        reservation = Some(made);
        move_staged(&staging, target, &mut moved)?;
        forget(target);
        Ok(result)
    });
    let Err(failure) = result else {
        return result;
    };
    let failure = after_failed_staging(&staging, failure);
    let Some(made) = reservation else {
        return Err(failure);
    };
    forget(target);
    // Another's at the name is left alone. In this process's own, only what it moved in is
    // removed, each while it is still the one moved, then the folder, empty; what stays is named
    // (AUD-018-SEC002).
    if identity_of(target) != Some(made) || remove_moved(target, &moved) {
        return Err(failure);
    }
    Err(FileError::FailedSaveLeftReservation {
        reservation: target.to_path_buf(),
        cause: Box::new(failure),
    })
}

/// Moves every file of `staging` into `target`, each recorded in `moved` with its identity, then
/// removes `staging`: one that is not empty then fails the export.
fn move_staged(
    staging: &Path,
    target: &Path,
    moved: &mut Vec<(PathBuf, Identity)>,
) -> Result<(), FileError> {
    for entry in fs::read_dir(staging)? {
        let name = entry?.file_name();
        let from = staging.join(&name);
        let made = identity_of(&from)
            .ok_or_else(|| io::Error::other("a staged file could not be told from another"))?;
        let to = target.join(&name);
        fs::rename(&from, &to)?;
        moved.push((to, made));
    }
    Ok(remove_staging(staging, true)?)
}

/// Removes from `target` what [`move_staged`] moved in, each while it is still the one moved, then
/// `target` itself, empty; whether all went.
fn remove_moved(target: &Path, moved: &[(PathBuf, Identity)]) -> bool {
    let mut all = true;
    for (path, made) in moved {
        all &= identity_of(path) == Some(*made) && remove_any(path).is_ok();
    }
    all && fs::remove_dir(target).is_ok()
}

/// Fills `target`, a new private folder made before the seed phrase, in place: `write` writes into
/// it, so that nothing moves between folders, which a kernel's oldest Landlock refuses. What a
/// failed or cancelled save made is removed again, and only that; the folder stays for the end of
/// the command ([`super::prepared::remove_unused`]).
fn fill_prepared_folder<T>(
    target: &Path,
    write: impl FnOnce(&Path) -> Result<(T, bool), FileError>,
) -> Result<T, FileError> {
    if let Ok(mut filling) = FILLING.lock() {
        *filling = Some((target.to_path_buf(), Vec::new()));
    }
    let written = write(target);
    let made = FILLING
        .lock()
        .ok()
        .and_then(|mut filling| filling.take())
        .map_or_else(Vec::new, |(_, made)| made);
    let result = written.and_then(|(result, proceed)| {
        if proceed {
            stop_if_signalled()?;
            super::prepared::mark_saved(target, true);
        } else {
            remove_made(target, &made)?;
        }
        Ok(result)
    });
    result.map_err(|failure| match remove_made(target, &made) {
        Ok(()) => failure,
        Err(_) => FileError::FailedSaveLeftCopy {
            staging: target.to_path_buf(),
            cause: Box::new(failure),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mnemocode::refusal::Refusal;

    /// On Windows a file or folder made again at the name of one removed is told from it, as its
    /// creation time is not where NTFS gives a file made soon at a removed one's name its time
    /// (AUD-017-SEC006); what is not there has no identity.
    #[test]
    #[cfg(windows)]
    fn one_made_again_at_a_removed_ones_name_is_another() {
        in_temporary_folder("mnemocode-identity-", |folder| {
            let file = folder.join("reserved.txt");
            drop(private_file(&file).unwrap());
            let first = identity_of(&file).unwrap();
            assert_eq!(identity_of(&file), Some(first));
            fs::remove_file(&file).unwrap();
            assert_eq!(identity_of(&file), None);
            drop(private_file(&file).unwrap());
            assert_ne!(identity_of(&file), Some(first));
            let inner = folder.join("made");
            private_folder(&inner).unwrap();
            let made = made_identity(&inner).unwrap();
            fs::remove_dir(&inner).unwrap();
            private_folder(&inner).unwrap();
            assert_ne!(identity_of(&inner), Some(made));
        })
        .unwrap();
    }

    /// The names in `folder`, sorted.
    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// A save leaves its file and no staged copy; a cancelled or failed one leaves nothing; and a
    /// file another program put at the staged copy's name meanwhile is never removed in its place
    /// (AUD-018-SEC002).
    #[test]
    fn a_save_removes_only_the_staged_copy_it_made() {
        in_temporary_folder("mnemocode-staged-", |folder| {
            let saved = folder.join("codes.txt");
            publish_new_file(&saved, b"public test codes").unwrap();
            assert_eq!(names_in(folder), ["codes.txt"]);
            let cancelled = publish_staged_file(&folder.join("cancelled.txt"), |file| {
                file.write_all(b"public")?;
                Ok(false)
            });
            assert!(matches!(cancelled, Ok(false)));
            let failed: Result<(), FileError> =
                publish_written_file(&folder.join("failed.txt"), |file| {
                    file.write_all(b"public")?;
                    Err(FileError::System(io::Error::other(
                        "refused as the test asks",
                    )))
                });
            assert!(failed.is_err());
            assert_eq!(names_in(folder), ["codes.txt"]);
            // Another program replaces the staged copy at its name while it is filled.
            let replaced: Result<(), FileError> =
                publish_written_file(&folder.join("replaced.txt"), |_| {
                    let staged = names_in(folder)
                        .into_iter()
                        .find(|name| name.starts_with(".mnemocode-export-"))
                        .unwrap();
                    fs::remove_file(folder.join(&staged)).unwrap();
                    fs::write(folder.join(&staged), b"another program's").unwrap();
                    Err(FileError::System(io::Error::other(
                        "refused as the test asks",
                    )))
                });
            assert!(replaced.is_err());
            let staged = names_in(folder)
                .into_iter()
                .find(|name| name.starts_with(".mnemocode-export-"))
                .unwrap();
            assert_eq!(
                fs::read(folder.join(&staged)).unwrap(),
                b"another program's"
            );
            fs::remove_file(folder.join(staged)).unwrap();
        })
        .unwrap();
    }

    /// A staging folder that another program replaced at its name is not removed, and the removal
    /// is refused for the caller to name it; one still the one made is removed (AUD-018-SEC002).
    #[test]
    fn a_staging_folder_is_removed_only_while_it_is_the_one_made() {
        in_temporary_folder("mnemocode-swapped-", |folder| {
            let staging = make_staging(&folder.join(".mnemocode-test-")).unwrap();
            fs::remove_dir(&staging).unwrap();
            fs::create_dir(&staging).unwrap();
            fs::write(staging.join("another.txt"), b"another program's").unwrap();
            assert!(remove_staging(&staging, false).is_err());
            assert!(staging.join("another.txt").exists());
            forget(&staging);
            fs::remove_dir_all(&staging).unwrap();
            let own = make_staging(&folder.join(".mnemocode-test-")).unwrap();
            remove_staging(&own, false).unwrap();
            assert!(!own.exists());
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
            let failed: Result<(), FileError> =
                publish_new_folder(&target, ".mnemocode-cards-", "cards", |into| {
                    publish_new_file(&into.join("01.pdf"), b"public card")?;
                    fs::write(into.join("other.txt"), b"another program's").unwrap();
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

    // AUD-012-FUN005: the rename that publishes a file never replaces one at its name, nor does the
    // reservation where no such rename is offered.
    #[test]
    fn the_rename_of_a_save_never_replaces_a_taken_name() {
        in_temporary_folder("mnemocode-rename-", |folder| {
            let (staged, taken) = (folder.join("staged"), folder.join("taken"));
            fs::write(&staged, b"new").unwrap();
            fs::write(&taken, b"another program's").unwrap();
            assert_eq!(
                rename_new(&staged, &taken).unwrap_err().kind(),
                io::ErrorKind::AlreadyExists
            );
            assert!(over_reservation(&staged, &taken).is_err());
            assert_eq!(fs::read(&taken).unwrap(), b"another program's");
            let free = folder.join("free");
            over_reservation(&staged, &free).unwrap();
            assert_eq!(fs::read(&free).unwrap(), b"new");
            assert!(!staged.exists());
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
            staging: PathBuf::from("/out/.mnemocode-export-abc123"),
            cause: Box::new(FileError::Taken(
                "Something is at /out/a.pdf already.".to_owned(),
            )),
        };
        assert_eq!(
            failure.to_string(),
            "The save failed (something is at /out/a.pdf already), and its private staged copy \
             /out/.mnemocode-export-abc123, which may hold part of it, could not be removed: \
             delete it."
        );
        assert_eq!(failure.code(), "failed-save-left-staging-copy");
    }
}
