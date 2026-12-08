//! Why a file could not be read or a result could not be published, in the person's words, with
//! the code of each refusal (files.rs).

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use mnemocode::refusal::Refusal;
use mnemocode::text::limits::InputTooLarge;
use secret_protection_core::displayable;

/// Why a file could not be read or a result could not be published.
#[derive(Debug)]
pub(crate) enum FileError {
    /// The file named, at the start of a sentence, is missing or cannot be read.
    Unreadable(&'static str),
    /// The regular file grew or shrank after its size was admitted.
    Changed(&'static str),
    /// The file named is a folder, a device or a pipe.
    NotRegular(&'static str),
    /// The file named, which holds no text, is a folder, a device or a pipe.
    NotAFile(&'static str),
    /// The file is longer than its limit.
    TooLarge(InputTooLarge),
    /// Something is at a new file's or folder's name already, said by the caller's message.
    Taken(String),
    /// A new folder's path is blank.
    BlankPath,
    /// The file system refused, in its own words.
    System(io::Error),
    /// The result was saved, but its staged copy stayed.
    LeftStagingCopy {
        /// The result saved.
        saved: PathBuf,
        /// The staged file or folder that stayed.
        staging: PathBuf,
    },
    /// The save failed, and its staged copy, which may hold part of it, stayed too.
    FailedSaveLeftCopy {
        /// The staged file or folder that stayed.
        staging: PathBuf,
        /// Why the save failed.
        cause: Box<FileError>,
    },
    /// The save failed, and the name it reserved stayed.
    FailedSaveLeftReservation {
        /// The reserved file or folder that stayed.
        reservation: PathBuf,
        /// Why the save failed.
        cause: Box<FileError>,
    },
    /// A step of the save that is not the file system's failed, in its own words.
    Step(Box<dyn Refusal + Send + Sync>),
    /// The file made for a save before the seed phrase was removed or replaced since.
    ReservationGone,
    /// A secret about to be read before the isolation held: a defect of the program.
    NotIsolated,
    /// More files and folders made for the results than any command makes.
    TooManyMade,
    /// What was just made for the results, whose identity the file system does not give: left.
    Unidentified(PathBuf),
}

/// A path for a message: control characters replaced (CAP-CLI-SAFE-DISPLAY-TEXT).
fn shown(path: &Path) -> String {
    displayable(&path.to_string_lossy()).into_owned()
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(what) => write!(
                f,
                "{what} could not be read. Check that the file exists and is readable."
            ),
            Self::Changed(what) => write!(
                f,
                "{what} changed size while being read. Choose a stable file copy and try again."
            ),
            Self::NotRegular(what) => write!(f, "{what} must be a regular text file."),
            Self::NotAFile(what) => write!(f, "{what} must be a regular file."),
            Self::TooLarge(error) => error.fmt(f),
            Self::Taken(message) => f.write_str(message),
            Self::BlankPath => f.write_str("A new folder needs a path; an empty one is refused."),
            Self::System(error) => error.fmt(f),
            Self::LeftStagingCopy { saved, staging } => write!(
                f,
                "Saved {}, but its private staged copy {}, which may still hold it, could not be removed: delete it.",
                shown(saved),
                shown(staging)
            ),
            Self::FailedSaveLeftCopy { staging, cause } => write!(
                f,
                "The save failed ({}), and its private staged copy {}, which may hold part of it, could not be removed: delete it.",
                clause(cause),
                shown(staging)
            ),
            Self::FailedSaveLeftReservation { reservation, cause } => write!(
                f,
                "The save failed ({}), and {}, reserved for it, could not be removed: delete it.",
                clause(cause),
                shown(reservation)
            ),
            Self::Step(error) => error.fmt(f),
            Self::ReservationGone => f.write_str(
                "The empty file made for it before the seed phrase was read was removed or replaced meanwhile.",
            ),
            Self::NotIsolated => f.write_str(
                "MnemoCode reads no secret before it has isolated itself, and it had not here: this is a defect of the program. Please report it.",
            ),
            Self::TooManyMade => f.write_str(
                "More files and folders were asked for the results than any command makes: this is a defect of the program. Please report it.",
            ),
            Self::Unidentified(path) => write!(
                f,
                "The file system gives no identity for {}, just made for the results, which its cleanup needs; it is left there: delete it if it is empty.",
                shown(path)
            ),
        }
    }
}

/// A failure's message as a clause inside another: without its final full stop, its first letter
/// lowered.
fn clause(error: &FileError) -> String {
    let text = error.to_string();
    let text = text.strip_suffix('.').unwrap_or(&text);
    mnemocode::text::words::lower_first(text)
}

impl std::error::Error for FileError {}

impl Refusal for FileError {
    fn code(&self) -> &'static str {
        match self {
            Self::Unreadable(_) => "cli.bounded-read.file-unreadable",
            Self::Changed(_) => "cli.bounded-read.file-changed",
            Self::NotRegular(_) => "cli.bounded-read.regular-file-required",
            Self::NotAFile(_) => "cli.bounded-read.not-a-file",
            Self::TooLarge(error) => error.code(),
            Self::Taken(_) => "export.private-file.absent-path-refused",
            Self::BlankPath => "export.private-file.new-folder-path-empty-one-refused",
            Self::System(_) => "cli.file-system",
            Self::LeftStagingCopy { .. } => "left-staging-copy",
            Self::FailedSaveLeftCopy { .. } => "failed-save-left-staging-copy",
            Self::FailedSaveLeftReservation { .. } => "failed-save-left-reservation",
            Self::Step(error) => error.code(),
            Self::ReservationGone => "cli.file-system.reservation-gone",
            Self::NotIsolated => "cli.file-system.not-isolated",
            Self::TooManyMade => "cli.file-system.too-many-made",
            Self::Unidentified(_) => "cli.file-system.made-without-identity",
        }
    }
}

impl From<io::Error> for FileError {
    fn from(error: io::Error) -> Self {
        Self::System(error)
    }
}
