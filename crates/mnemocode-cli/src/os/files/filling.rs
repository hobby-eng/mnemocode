//! The new folder of an export while its save fills it (`publish_new_folder`): its writer names each
//! file and folder in it, and secret-protection-core makes them, private and never over anything.

use std::io::Write;

use secret_protection_core::StagedFolder;

use super::super::relay::{file_in_folder, folder_in_folder};
use super::FileError;

/// A folder being filled.
#[derive(Debug)]
pub(crate) enum Filling<'a> {
    /// The export's own.
    Here(&'a StagedFolder),
    /// One made in it.
    Made(StagedFolder),
    /// In a worker, the one its parent fills under this number (relay/host.rs): 0 is the export's.
    Parent(usize),
}

impl Filling<'_> {
    /// The new file `name` in the folder, which holds `bytes`, flushed to the disk.
    pub(crate) fn file(&self, name: &str, bytes: &[u8]) -> Result<(), FileError> {
        let folder = match self {
            Self::Here(folder) => *folder,
            Self::Made(folder) => folder,
            Self::Parent(number) => return file_in_folder(*number, name, bytes),
        };
        let mut file = folder.new_file(name)?;
        file.write_all(bytes)?;
        Ok(file.sync_all()?)
    }

    /// The new folder `name` in the folder, to be filled in turn.
    pub(crate) fn folder(&self, name: &str) -> Result<Filling<'static>, FileError> {
        let folder = match self {
            Self::Here(folder) => *folder,
            Self::Made(folder) => folder,
            Self::Parent(number) => return folder_in_folder(*number, name).map(Filling::Parent),
        };
        Ok(Filling::Made(folder.new_folder(name)?))
    }

    /// The same folder, borrowed.
    pub(crate) const fn again(&self) -> Filling<'_> {
        match self {
            Self::Here(folder) => Filling::Here(folder),
            Self::Made(folder) => Filling::Here(folder),
            Self::Parent(number) => Filling::Parent(*number),
        }
    }
}
