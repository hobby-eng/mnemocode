//! What this process made among the files and folders, each with the identity it was made with,
//! and its removal only while it is still the one made: staging folders and files, and the output
//! folder a save fills (AUD-017-SEC006, AUD-018-SEC002).

#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "files are opened, read and removed here, in the os module, and nowhere else"
)]

#[cfg(windows)]
use std::fs::OpenOptions;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::super::relay::{in_parent, parent};

/// The staging folders and files not yet removed, and the output folders being filled, each with
/// the identity it was made with, noted once made; an exit at once removes them ([`remove_left`]).
pub(super) static TEMPORARY: Mutex<Vec<(PathBuf, Identity)>> = Mutex::new(Vec::new());

/// The folders just made whose identity could not be read, left: named when the program ends, as
/// a check that only asks whether a folder takes files says nothing of them (AUD-022-SEC003).
static UNIDENTIFIED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// The most folders kept so to be named: as many as a command may make.
const MOST_UNIDENTIFIED: usize = 4096;

/// A folder just made that could not be told from another one at its name, left there.
#[derive(Debug)]
pub(super) struct Unidentified(PathBuf);

impl std::fmt::Display for Unidentified {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let shown = secret_protection_core::displayable(&self.0.to_string_lossy()).into_owned();
        write!(
            f,
            "the folder just made, {shown}, could not be told from another one at its name; it is left: delete it if it is empty"
        )
    }
}

impl std::error::Error for Unidentified {}

/// Whether something may still be at `path`: all but a look that says nothing is there, so that
/// one that cannot be looked at is named, not passed over (AUD-022-SEC003).
pub(in crate::os) fn may_remain(path: &Path) -> bool {
    !fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

/// Keeps the folder that `error` says was left, to be named when the program ends: for a check
/// whose refusal is not shown (AUD-022-SEC003).
pub(super) fn keep_unidentified(error: &io::Error) {
    if let Some(Unidentified(folder)) = error.get_ref().and_then(|inner| inner.downcast_ref())
        && let Ok(mut unknown) = UNIDENTIFIED.lock()
        && unknown.len() < MOST_UNIDENTIFIED
    {
        unknown.push(folder.clone());
    }
}

/// What this program made, each path with the identity it was made with.
pub(super) type MadeHere = Vec<(PathBuf, Option<Identity>)>;

/// The folder made before the seed phrase that a save fills in place, and what this program made
/// in it: what a failed or cancelled save removes, leaving what another program put there
/// (AUD-012-FUN004).
pub(super) static FILLING: Mutex<Option<(PathBuf, MadeHere)>> = Mutex::new(None);

/// Records `path`, just made with the identity `made`, where it lies in the folder being filled.
pub(super) fn made_while_filling(path: &Path, made: Option<Identity>) {
    if let Ok(mut filling) = FILLING.lock()
        && let Some((folder, list)) = filling.as_mut()
        && path.parent() == Some(folder.as_path())
    {
        list.push((path.to_path_buf(), made));
    }
}

/// Removes from `folder` what this program made in it, each while it is still the one made, and
/// nothing once `folder` is no longer the one made before the seed phrase.
pub(super) fn remove_made(folder: &Path, made: &[(PathBuf, Option<Identity>)]) -> io::Result<()> {
    if !super::super::prepared::still_reserved(folder) {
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
/// Unix, with its birth time where the file system keeps one, as a removed inode's number goes to
/// the next file made; its volume and file identifier on Windows (windows.rs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::os) struct Identity(u64, u128);

/// The [`Identity`] that Unix metadata gives: the inode above, the birth time in nanoseconds below,
/// 0 where the file system keeps none.
#[cfg(unix)]
fn unix_identity(metadata: &fs::Metadata) -> Identity {
    use std::os::unix::fs::MetadataExt;
    let born = metadata
        .created()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|since| u64::try_from(since.as_nanos()).ok())
        .unwrap_or(0);
    Identity(
        metadata.dev(),
        (u128::from(metadata.ino()) << 64) | u128::from(born),
    )
}

/// The [`Identity`] of what lies at `path`, a link itself and not what it points to; none where it
/// cannot be read, which no cleanup takes for the one made (AUD-017-SEC006).
pub(in crate::os) fn identity_of(path: &Path) -> Option<Identity> {
    #[cfg(unix)]
    {
        Some(unix_identity(&fs::symlink_metadata(path).ok()?))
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
        let (volume, id) = super::super::windows::file_id(held.as_handle())?;
        Some(Identity(volume, id))
    }
}

/// The [`Identity`] of the file `file` holds, read through its handle: the one made, whatever its
/// name holds now (AUD-018-SEC002).
pub(in crate::os) fn identity_of_file(file: &File) -> Option<Identity> {
    #[cfg(unix)]
    {
        Some(unix_identity(&file.metadata().ok()?))
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsHandle;
        let (volume, id) = super::super::windows::file_id(file.as_handle())?;
        Some(Identity(volume, id))
    }
}

/// Records `path`, made with the identity `made`, for [`remove_left`]: noted only once it is made.
pub(super) fn note(path: &Path, made: Identity) {
    if let Ok(mut temporary) = TEMPORARY.lock() {
        temporary.push((path.to_path_buf(), made));
    }
}

/// The identity `path` was noted with.
pub(super) fn noted(path: &Path) -> Option<Identity> {
    let temporary = TEMPORARY.lock().ok()?;
    temporary
        .iter()
        .find(|(noted, _)| noted == path)
        .map(|(_, made)| *made)
}

pub(super) fn forget(path: &Path) {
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
    let mut left: Vec<PathBuf> = UNIDENTIFIED
        .lock()
        .map(|mut unknown| {
            unknown
                .drain(..)
                .filter(|folder| may_remain(folder))
                .collect()
        })
        .unwrap_or_default();
    for (folder, made) in temporary.drain(..) {
        // Each is noted, once made, with the identity it was made with. One that can no longer be
        // told from another is left and named, as it may hold a copy of the result.
        let removable = match identity_of(&folder) {
            Some(now) if now == made => true,
            // Another's, made at its name since: left alone.
            Some(_) => continue,
            None => false,
        };
        if (!removable || remove_any(&folder).is_err()) && may_remain(&folder) {
            left.push(folder);
        }
    }
    left
}

/// The identity of the folder just made at `folder`, for its cleanup to tell it from another; where
/// it cannot be read the making fails and the folder is left and named, as no name can prove it the
/// one made (AUD-020-SEC004, AUD-021).
pub(super) fn made_identity(folder: &Path) -> io::Result<Identity> {
    made_identity_as(folder, identity_of(folder))
}

/// [`made_identity`] with the `identity` read at `folder`; one that is none is left, counted
/// against the bound of what a command makes (AUD-022-SEC004), and named by the refusal.
fn made_identity_as(folder: &Path, identity: Option<Identity>) -> io::Result<Identity> {
    identity.ok_or_else(|| {
        super::super::prepared::charge_left(folder);
        io::Error::other(Unidentified(folder.to_path_buf()))
    })
}

/// Removes the staging `folder` with all it holds, or only when it is `empty`, while it is still
/// the one made, as noted; one that is not, or cannot be told from another, stays recorded and is
/// refused, for the caller to name it (AUD-018-SEC002).
pub(super) fn remove_staging(folder: &Path, empty: bool) -> io::Result<()> {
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
pub(super) fn remove_any(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// Removes the staged file `file` made at `path` with the identity `made`: on Windows through its
/// handle, that file whatever is at the name now; on Unix by its name, only while that is still the
/// file made, which no descriptor can remove. One that stays is refused, for the caller to name it.
pub(super) fn remove_own_file(file: File, path: &Path, made: Identity) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsHandle;
        let _by_handle = made;
        let removed = super::super::windows::remove_on_close(file.as_handle());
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder just made whose identity cannot be read is left, named in the refusal, and kept
    /// to be named when the program ends (AUD-022-SEC003).
    #[test]
    fn a_folder_without_an_identity_is_kept_to_be_named() {
        crate::os::in_temporary_folder("mnemocode-unidentified-", |folder| {
            let made = folder.join("probe");
            fs::create_dir(&made).unwrap();
            let refused = made_identity_as(&made, None).unwrap_err();
            assert!(
                refused.to_string().contains(&*made.to_string_lossy()),
                "{refused}"
            );
            assert!(made.is_dir());
            keep_unidentified(&refused);
            let mut unknown = UNIDENTIFIED.lock().unwrap();
            assert!(unknown.contains(&made));
            unknown.retain(|left| *left != made);
        })
        .unwrap();
    }

    /// A path that cannot be looked at may still hold something, and is named; one that is gone
    /// is not (AUD-022-SEC003).
    #[cfg(unix)]
    #[test]
    fn a_path_that_cannot_be_looked_at_may_remain() {
        use std::os::unix::fs::PermissionsExt;
        crate::os::in_temporary_folder("mnemocode-may-remain-", |folder| {
            let closed = folder.join("closed");
            fs::create_dir(&closed).unwrap();
            assert!(!may_remain(&closed.join("gone")));
            fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
            // An account that reads past permissions, such as root, sees that it is gone.
            let looked = fs::symlink_metadata(closed.join("gone"));
            let expected = !looked.is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
            assert_eq!(may_remain(&closed.join("gone")), expected);
            assert!(!closed.join("gone").exists());
            fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).unwrap();
        })
        .unwrap();
    }
}
