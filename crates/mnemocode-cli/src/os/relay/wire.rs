//! How the parent and its worker write what they send each other (relay.rs): every value in
//! order, integers little-endian, lengths as u32, paths as the system's own strings. A message
//! that ends early or goes on past its last value is refused, never read on.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use mnemocode::refusal::Refusal;
use mnemocode::secret::SecretBytes;
use mnemocode::text::limits::InputTooLarge;

use super::super::console::Stream;
use super::super::env::Environment;
use super::super::files::{Entry, FileError, FileLook};
use super::super::prepared::Left;
use super::super::protect::{Needs, View};
use super::super::signals::Signal;

/// A message being written.
#[derive(Default)]
pub(super) struct Out(pub(super) Vec<u8>);

impl Out {
    /// `value`, written after what is there.
    pub(super) fn put(mut self, value: &impl Wire) -> Self {
        value.put(&mut self);
        self
    }

    fn bytes(&mut self, bytes: &[u8]) {
        len(bytes.len()).put(self);
        self.0.extend_from_slice(bytes);
    }
}

/// A message being read.
pub(super) struct In<'a> {
    bytes: &'a [u8],
    /// The most values a list may hold: [`MOST_ITEMS`] in what a parent reads from its worker.
    most_items: u32,
}

impl<'a> In<'a> {
    /// A worker's call, which its parent reads: what a worker sends cannot grow without end in
    /// its parent (AUD-012-SEC006).
    pub(super) const fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            most_items: MOST_ITEMS,
        }
    }

    /// The parent's request or answer, which its worker reads: bounded by its bytes only, as a
    /// folder listed in full may hold more names than a call takes.
    pub(super) const fn from_parent(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            most_items: u32::MAX,
        }
    }

    /// The next value.
    pub(super) fn get<T: Wire>(&mut self) -> io::Result<T> {
        T::get(self)
    }

    /// Checks that nothing follows the last value.
    pub(super) fn end(&self) -> io::Result<()> {
        if self.bytes.is_empty() {
            Ok(())
        } else {
            Err(malformed())
        }
    }

    fn take(&mut self, count: usize) -> io::Result<&'a [u8]> {
        if count > self.bytes.len() {
            return Err(malformed());
        }
        let (taken, rest) = self.bytes.split_at(count);
        self.bytes = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| malformed())
    }

    fn bytes(&mut self) -> io::Result<&'a [u8]> {
        let count = u32::get(self)?;
        self.take(usize::try_from(count).map_err(|_| malformed())?)
    }
}

/// The error of a message that does not read as one.
pub(super) fn malformed() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "the other process of MnemoCode sent a malformed message",
    )
}

/// A length as written: no buffer of this program comes near 4 GiB.
fn len(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

/// A value that the parent and the worker send each other.
pub(super) trait Wire: Sized {
    fn put(&self, out: &mut Out);
    fn get(input: &mut In<'_>) -> io::Result<Self>;
}

macro_rules! integers {
    ($($kind:ty),*) => {$(
        impl Wire for $kind {
            fn put(&self, out: &mut Out) {
                out.0.extend_from_slice(&self.to_le_bytes());
            }
            fn get(input: &mut In<'_>) -> io::Result<Self> {
                Ok(Self::from_le_bytes(input.array()?))
            }
        }
    )*};
}
integers!(u8, u16, u32, u64, i32);

impl Wire for usize {
    fn put(&self, out: &mut Out) {
        (*self as u64).put(out);
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        Self::try_from(u64::get(input)?).map_err(|_| malformed())
    }
}

impl Wire for bool {
    fn put(&self, out: &mut Out) {
        u8::from(*self).put(out);
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        match u8::get(input)? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(malformed()),
        }
    }
}

impl Wire for () {
    fn put(&self, _out: &mut Out) {}
    fn get(_input: &mut In<'_>) -> io::Result<Self> {
        Ok(())
    }
}

impl Wire for Vec<u8> {
    fn put(&self, out: &mut Out) {
        out.bytes(self);
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        Ok(input.bytes()?.to_vec())
    }
}

impl Wire for String {
    fn put(&self, out: &mut Out) {
        out.bytes(self.as_bytes());
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        Self::from_utf8(input.bytes()?.to_vec()).map_err(|_| malformed())
    }
}

#[cfg(unix)]
impl Wire for OsString {
    fn put(&self, out: &mut Out) {
        use std::os::unix::ffi::OsStrExt;
        out.bytes(self.as_bytes());
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        use std::os::unix::ffi::OsStrExt;
        Ok(std::ffi::OsStr::from_bytes(input.bytes()?).to_os_string())
    }
}

#[cfg(windows)]
impl Wire for OsString {
    fn put(&self, out: &mut Out) {
        use std::os::windows::ffi::OsStrExt;
        let units: Vec<u8> = self.encode_wide().flat_map(u16::to_le_bytes).collect();
        out.bytes(&units);
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        use std::os::windows::ffi::OsStringExt;
        let (pairs, rest) = input.bytes()?.as_chunks::<2>();
        if !rest.is_empty() {
            return Err(malformed());
        }
        let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
        Ok(Self::from_wide(&units))
    }
}

impl Wire for PathBuf {
    fn put(&self, out: &mut Out) {
        self.as_os_str().to_os_string().put(out);
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        OsString::get(input).map(Self::from)
    }
}

impl<T: Wire> Wire for Option<T> {
    fn put(&self, out: &mut Out) {
        self.is_some().put(out);
        if let Some(value) = self {
            value.put(out);
        }
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        Ok(if bool::get(input)? {
            Some(T::get(input)?)
        } else {
            None
        })
    }
}

impl<T: Wire, E: Wire> Wire for Result<T, E> {
    fn put(&self, out: &mut Out) {
        self.is_ok().put(out);
        match self {
            Ok(value) => value.put(out),
            Err(error) => error.put(out),
        }
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        Ok(if bool::get(input)? {
            Ok(T::get(input)?)
        } else {
            Err(E::get(input)?)
        })
    }
}

macro_rules! tuples {
    ($(($($name:ident),+)),*) => {$(
        impl<$($name: Wire),+> Wire for ($($name,)+) {
            #[allow(non_snake_case, reason = "the names of the tuple's types, one value each")]
            fn put(&self, out: &mut Out) {
                let ($($name,)+) = self;
                $($name.put(out);)+
            }
            fn get(input: &mut In<'_>) -> io::Result<Self> {
                Ok(($($name::get(input)?,)+))
            }
        }
    )*};
}
tuples!((A), (A, B), (A, B, C), (A, B, C, D), (A, B, C, D, E));

/// The most values of a list in a worker's call: far above what a call takes, and small enough
/// that the room they take decoded stays bounded.
const MOST_ITEMS: u32 = 65_536;

/// Lists: a count, then each value.
macro_rules! lists {
    ($($kind:ty),*) => {$(
        impl Wire for Vec<$kind> {
            fn put(&self, out: &mut Out) {
                len(self.len()).put(out);
                for value in self {
                    value.put(out);
                }
            }
            fn get(input: &mut In<'_>) -> io::Result<Self> {
                let count = u32::get(input)?;
                // Each value takes a byte at least: a count past what is left is malformed. A
                // value takes more room decoded than sent, so a worker's list is bounded too.
                if count > input.most_items || count as usize > input.bytes.len() {
                    return Err(malformed());
                }
                (0..count).map(|_| <$kind>::get(input)).collect()
            }
        }
    )*};
}
lists!(PathBuf, OsString, String, Left);

/// The kinds of system errors that keep their kind across the relay; any other reads as Other.
const KINDS: [io::ErrorKind; 21] = {
    use io::ErrorKind as K;
    [
        K::NotFound,
        K::PermissionDenied,
        K::AlreadyExists,
        K::Interrupted,
        K::WouldBlock,
        K::InvalidInput,
        K::InvalidData,
        K::TimedOut,
        K::UnexpectedEof,
        K::BrokenPipe,
        K::Unsupported,
        K::OutOfMemory,
        K::WriteZero,
        K::NotADirectory,
        K::IsADirectory,
        K::DirectoryNotEmpty,
        K::ReadOnlyFilesystem,
        K::CrossesDevices,
        K::StorageFull,
        K::FileTooLarge,
        K::InvalidFilename,
    ]
};

impl Wire for io::Error {
    fn put(&self, out: &mut Out) {
        let kind = KINDS.iter().position(|kind| *kind == self.kind());
        kind.map(|index| index as u8).put(out);
        self.raw_os_error().put(out);
        self.to_string().put(out);
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        let kind = Option::<u8>::get(input)?;
        let code = Option::<i32>::get(input)?;
        let message = String::get(input)?;
        // The same system on both sides: its code says the same there.
        if let Some(code) = code {
            return Ok(Self::from_raw_os_error(code));
        }
        let kind = kind
            .and_then(|index| KINDS.get(usize::from(index)).copied())
            .unwrap_or(io::ErrorKind::Other);
        Ok(Self::new(kind, message))
    }
}

/// The labels that came across the relay, kept for the life of the process: a message names its
/// subject with a `&'static str`, and the program's labels are few.
static LABELS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// The most labels kept, and the longest: the program's own are fewer and shorter, so that a worker
/// sending others cannot make its parent keep memory without end. Others read as [`OTHER_LABEL`].
const MOST_LABELS: usize = 256;
const LONGEST_LABEL: usize = 160;
const OTHER_LABEL: &str = "The file";

/// `text` as a label that lives as long as the program.
pub(super) fn label(text: &str) -> &'static str {
    let mut labels = LABELS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = labels.iter().find(|known| **known == text) {
        return known;
    }
    if labels.len() >= MOST_LABELS || text.len() > LONGEST_LABEL {
        return OTHER_LABEL;
    }
    let leaked: &'static str = Box::leak(text.to_owned().into_boxed_str());
    labels.push(leaked);
    leaked
}

/// A refusal of the other process, by its code and message.
#[derive(Debug)]
pub(super) struct Relayed {
    code: &'static str,
    message: String,
}

impl std::fmt::Display for Relayed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Relayed {}

impl Refusal for Relayed {
    fn code(&self) -> &'static str {
        self.code
    }
}

/// Secret bytes past this size are kept as a large file is (`SecretBytes::large_zeroed`): in pages
/// of their own, locked only while the budget holds them.
const LARGE_BYTES: usize = 1024 * 1024;

/// How deep a failure may name the failure under it.
const MOST_CAUSES: u8 = 4;

impl Wire for FileError {
    fn put(&self, out: &mut Out) {
        match self {
            Self::Unreadable(what) => (0u8, what.to_string()).put(out),
            Self::Changed(what) => (1u8, what.to_string()).put(out),
            Self::NotRegular(what) => (2u8, what.to_string()).put(out),
            Self::NotAFile(what) => (3u8, what.to_string()).put(out),
            Self::TooLarge(error) => (4u8, error.what().to_owned(), error.limit()).put(out),
            Self::Taken(message) => (5u8, message.clone()).put(out),
            Self::BlankPath => 6u8.put(out),
            Self::System(error) => {
                7u8.put(out);
                error.put(out);
            }
            Self::LeftStagingCopy { saved, staging } => {
                (8u8, saved.clone(), staging.clone()).put(out);
            }
            Self::FailedSaveLeftCopy { staging, cause } => {
                (9u8, staging.clone()).put(out);
                cause.put(out);
            }
            Self::FailedSaveLeftReservation { reservation, cause } => {
                (10u8, reservation.clone()).put(out);
                cause.put(out);
            }
            Self::Step(error) => (11u8, error.code().to_owned(), error.to_string()).put(out),
            Self::ReservationGone => 12u8.put(out),
            Self::NotIsolated => 13u8.put(out),
            Self::TooManyMade => 14u8.put(out),
            Self::Replaced(path) => (15u8, path.clone()).put(out),
        }
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        file_error(input, MOST_CAUSES)
    }
}

/// A failure, with at most `depth` failures under it.
fn file_error(input: &mut In<'_>, depth: u8) -> io::Result<FileError> {
    let cause = |input: &mut In<'_>| -> io::Result<Box<FileError>> {
        let depth = depth.checked_sub(1).ok_or_else(malformed)?;
        file_error(input, depth).map(Box::new)
    };
    Ok(match u8::get(input)? {
        0 => FileError::Unreadable(label(&String::get(input)?)),
        1 => FileError::Changed(label(&String::get(input)?)),
        2 => FileError::NotRegular(label(&String::get(input)?)),
        3 => FileError::NotAFile(label(&String::get(input)?)),
        4 => {
            let (what, limit) = <(String, usize)>::get(input)?;
            FileError::TooLarge(InputTooLarge::new(label(&what), limit))
        }
        5 => FileError::Taken(String::get(input)?),
        6 => FileError::BlankPath,
        7 => FileError::System(io::Error::get(input)?),
        8 => {
            let (saved, staging) = <(PathBuf, PathBuf)>::get(input)?;
            FileError::LeftStagingCopy { saved, staging }
        }
        9 => FileError::FailedSaveLeftCopy {
            staging: PathBuf::get(input)?,
            cause: cause(input)?,
        },
        10 => FileError::FailedSaveLeftReservation {
            reservation: PathBuf::get(input)?,
            cause: cause(input)?,
        },
        11 => {
            let (code, message) = <(String, String)>::get(input)?;
            FileError::Step(Box::new(Relayed {
                code: label(&code),
                message,
            }))
        }
        12 => FileError::ReservationGone,
        13 => FileError::NotIsolated,
        14 => FileError::TooManyMade,
        15 => FileError::Replaced(PathBuf::get(input)?),
        _ => return Err(malformed()),
    })
}

impl Wire for SecretBytes {
    fn put(&self, out: &mut Out) {
        self.label().to_owned().put(out);
        out.bytes(self);
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        let what = label(&String::get(input)?);
        let bytes = input.bytes()?;
        // A file past the lock budget, such as a pattern's PDF, is kept as the parent read it
        // (read_large_secret_file), written straight into its own buffer.
        Ok(if bytes.len() > LARGE_BYTES {
            let mut large = Self::large_zeroed(what, bytes.len());
            large.copy_from_slice(bytes);
            large
        } else {
            Self::copy_of(what, bytes)
        })
    }
}

/// Enumerations written as one byte each.
macro_rules! tags {
    ($kind:ty { $($tag:literal => $variant:expr),+ $(,)? }) => {
        impl Wire for $kind {
            fn put(&self, out: &mut Out) {
                let tag: u8 = match *self { $(value if value == $variant => $tag,)+ _ => u8::MAX };
                tag.put(out);
            }
            fn get(input: &mut In<'_>) -> io::Result<Self> {
                match u8::get(input)? { $($tag => Ok($variant),)+ _ => Err(malformed()) }
            }
        }
    };
}
tags!(Stream { 0 => Stream::Input, 1 => Stream::Output, 2 => Stream::Error });
tags!(Entry { 0 => Entry::None, 1 => Entry::Folder, 2 => Entry::Other });
tags!(Signal {
    1 => Signal::Interrupt,
    2 => Signal::Quit,
    3 => Signal::Terminate,
    4 => Signal::Hangup,
});

impl Wire for FileLook {
    fn put(&self, out: &mut Out) {
        match *self {
            Self::Nothing => 0u8.put(out),
            Self::Folder => 1u8.put(out),
            Self::NoFile => 2u8.put(out),
            Self::File { bytes, readable } => (3u8, bytes, readable).put(out),
        }
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        Ok(match u8::get(input)? {
            0 => Self::Nothing,
            1 => Self::Folder,
            2 => Self::NoFile,
            3 => {
                let (bytes, readable) = <(u64, bool)>::get(input)?;
                Self::File { bytes, readable }
            }
            _ => return Err(malformed()),
        })
    }
}

impl Wire for Left {
    fn put(&self, out: &mut Out) {
        let (tag, path) = match self {
            Self::EmptyFile(path) => (0u8, path),
            Self::EmptyFolder(path) => (1u8, path),
            Self::PartlyFilled(path) => (2u8, path),
            Self::Unchecked(path) => (3u8, path),
            Self::UncheckedFile(path) => (4u8, path),
        };
        (tag, path.clone()).put(out);
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        let (tag, path) = <(u8, PathBuf)>::get(input)?;
        Ok(match tag {
            0 => Self::EmptyFile(path),
            1 => Self::EmptyFolder(path),
            2 => Self::PartlyFilled(path),
            3 => Self::Unchecked(path),
            4 => Self::UncheckedFile(path),
            _ => return Err(malformed()),
        })
    }
}

impl Wire for Environment {
    fn put(&self, out: &mut Out) {
        (
            self.no_color,
            self.force_color,
            self.clicolor_off,
            self.dumb_terminal,
        )
            .put(out);
        (
            self.home.clone(),
            self.onedrive.clone(),
            self.current.clone(),
            self.for_menu,
        )
            .put(out);
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        let (no_color, force_color, clicolor_off, dumb_terminal) = input.get()?;
        let (home, onedrive, current, for_menu) = input.get()?;
        Ok(Self {
            no_color,
            force_color,
            clicolor_off,
            dumb_terminal,
            home,
            onedrive,
            current,
            for_menu,
        })
    }
}

impl Wire for Needs {
    fn put(&self, out: &mut Out) {
        (self.folders.clone(), self.answers_name_folders).put(out);
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        let (folders, answers_name_folders) = input.get()?;
        Ok(Self {
            folders,
            answers_name_folders,
        })
    }
}

impl Wire for View {
    fn put(&self, out: &mut Out) {
        (
            self.refused.clone(),
            self.summary.clone(),
            self.report.clone(),
        )
            .put(out);
        (
            self.start_report.clone(),
            self.isolation_report.clone(),
            self.entered,
        )
            .put(out);
    }
    fn get(input: &mut In<'_>) -> io::Result<Self> {
        let (refused, summary, report) = input.get()?;
        let (start_report, isolation_report, entered) = input.get()?;
        Ok(Self {
            refused,
            summary,
            report,
            start_report,
            isolation_report,
            entered,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn again<T: Wire>(value: &T) -> T {
        let bytes = Out::default().put(value).0;
        let mut input = In::new(&bytes);
        let read = input.get().unwrap();
        input.end().unwrap();
        read
    }

    #[test]
    fn values_come_back_as_they_were_sent() {
        let path = PathBuf::from("folder/name.txt");
        assert_eq!(
            again(&(7u8, true, 70_000u32, path.clone())),
            (7, true, 70_000, path)
        );
        assert_eq!(again(&Some(String::from("é"))), Some(String::from("é")));
        assert_eq!(again(&vec![1u8, 2, 3]), vec![1, 2, 3]);
        assert_eq!(
            again(&FileLook::File {
                bytes: 5,
                readable: true
            }),
            FileLook::File {
                bytes: 5,
                readable: true
            }
        );
        assert_eq!(again(&Signal::Hangup), Signal::Hangup);
        let error = again(&io::Error::from(io::ErrorKind::AlreadyExists));
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    }

    #[test]
    fn failures_keep_their_kind_and_message() {
        let cause = FileError::TooLarge(InputTooLarge::new("The file", 64));
        let failure = FileError::FailedSaveLeftCopy {
            staging: PathBuf::from("staged"),
            cause: Box::new(cause),
        };
        let read = again(&failure);
        assert_eq!(read.to_string(), failure.to_string());
        assert_eq!(read.code(), failure.code());
    }

    /// Every value of `kind` reads back as itself, told from the others by its bytes and by what it
    /// shows; a tag past the last is malformed.
    fn told_apart<T: Wire + std::fmt::Debug>(values: &[T], last: u8) {
        let mut sent = Vec::new();
        for value in values {
            let bytes = Out::default().put(value).0;
            let read = again(value);
            assert_eq!(Out::default().put(&read).0, bytes, "{value:?}");
            assert_eq!(format!("{read:?}"), format!("{value:?}"));
            assert!(!sent.contains(&bytes), "{value:?}");
            sent.push(bytes);
        }
        // Zeros enough for any value that such a tag could name.
        let mut past = vec![0; 64];
        past[0] = last + 1;
        assert!(In::new(&past).get::<T>().is_err());
    }

    #[test]
    fn every_kind_of_failure_reads_back_as_itself() {
        let place = PathBuf::from("a folder/é");
        let failures = [
            FileError::Unreadable("The dates file"),
            FileError::Changed("The dates file"),
            FileError::NotRegular("The dates file"),
            FileError::NotAFile("The dates file"),
            FileError::TooLarge(InputTooLarge::new("The dates file", 64)),
            FileError::Taken("Something is there.".to_owned()),
            FileError::BlankPath,
            FileError::System(io::Error::from_raw_os_error(2)),
            FileError::LeftStagingCopy {
                saved: place.clone(),
                staging: PathBuf::from("staged"),
            },
            FileError::FailedSaveLeftCopy {
                staging: place.clone(),
                cause: Box::new(FileError::BlankPath),
            },
            FileError::FailedSaveLeftReservation {
                reservation: place.clone(),
                cause: Box::new(FileError::ReservationGone),
            },
            FileError::ReservationGone,
            FileError::NotIsolated,
            FileError::TooManyMade,
            FileError::Replaced(place),
        ];
        told_apart(&failures, 15);
        for failure in &failures {
            let read = again(failure);
            assert_eq!(read.to_string(), failure.to_string());
            assert_eq!(read.code(), failure.code());
        }
        // A step's refusal comes back by its code and message.
        let step = FileError::Step(Box::new(FileError::NotIsolated));
        let read = again(&step);
        assert_eq!(read.to_string(), step.to_string());
        assert_eq!(read.code(), step.code());
        // Failures under failures are read to a depth, which a worker cannot pass.
        let mut nested = FileError::BlankPath;
        for depth in 0..=MOST_CAUSES {
            let bytes = Out::default().put(&nested).0;
            assert!(In::new(&bytes).get::<FileError>().is_ok(), "{depth}");
            nested = FileError::FailedSaveLeftCopy {
                staging: PathBuf::new(),
                cause: Box::new(nested),
            };
        }
        let bytes = Out::default().put(&nested).0;
        assert!(In::new(&bytes).get::<FileError>().is_err());
    }

    #[test]
    fn every_look_and_every_thing_left_reads_back_as_itself() {
        let looks = [
            FileLook::Nothing,
            FileLook::Folder,
            FileLook::NoFile,
            FileLook::File {
                bytes: 5,
                readable: true,
            },
        ];
        told_apart(&looks, 3);
        let place = || PathBuf::from("made/for the save");
        let left = [
            Left::EmptyFile(place()),
            Left::EmptyFolder(place()),
            Left::PartlyFilled(place()),
            Left::Unchecked(place()),
            Left::UncheckedFile(place()),
        ];
        told_apart(&left, 4);
        told_apart(&[Entry::None, Entry::Folder, Entry::Other], 2);
        told_apart(&[Stream::Input, Stream::Output, Stream::Error], 2);
        let signals = [
            Signal::Interrupt,
            Signal::Quit,
            Signal::Terminate,
            Signal::Hangup,
        ];
        told_apart(&signals, 4);
        assert!(In::new(&[2]).get::<bool>().is_err());
    }

    #[test]
    fn the_environment_and_the_protection_read_back_field_by_field() {
        // One flag set at a time, so that no two can change places unseen.
        for set in 0..5 {
            let environment = Environment {
                no_color: set == 0,
                force_color: set == 1,
                clicolor_off: set == 2,
                dumb_terminal: set == 3,
                home: Some(PathBuf::from("home")),
                onedrive: vec![PathBuf::from("one"), PathBuf::from("two")],
                current: Some(PathBuf::from("current")),
                for_menu: set == 4,
            };
            let read = again(&environment);
            assert_eq!(format!("{read:?}"), format!("{environment:?}"));
        }
        for answers_name_folders in [false, true] {
            let needs = Needs {
                folders: vec![PathBuf::from("one"), PathBuf::from("two")],
                answers_name_folders,
            };
            assert_eq!(format!("{:?}", again(&needs)), format!("{needs:?}"));
        }
        let view = View {
            refused: Some("refused".to_owned()),
            summary: "summary".to_owned(),
            report: "report".to_owned(),
            start_report: "at the start".to_owned(),
            isolation_report: "isolated".to_owned(),
            entered: true,
        };
        assert_eq!(format!("{:?}", again(&view)), format!("{view:?}"));
    }

    #[test]
    fn a_secret_reads_back_whole_with_its_label_at_any_size() {
        for size in [0, 5, LARGE_BYTES, LARGE_BYTES + 1] {
            let bytes: Vec<u8> = (0..=u8::MAX).cycle().take(size).collect();
            let read = again(&SecretBytes::copy_of("a public file", &bytes));
            assert_eq!(read.label(), "a public file");
            assert!(*read == *bytes, "{size}");
        }
    }

    #[test]
    fn labels_sent_without_end_are_not_kept_without_end() {
        // Other tests fill the same table meanwhile: a label reads as itself or as the other one.
        for number in 0..2 * MOST_LABELS {
            let text = format!("label {number}");
            assert!([text.as_str(), OTHER_LABEL].contains(&label(&text)));
        }
        assert!(LABELS.lock().unwrap().len() <= MOST_LABELS);
        assert_eq!(label(&"x".repeat(LONGEST_LABEL + 1)), OTHER_LABEL);
    }

    #[test]
    fn a_short_or_long_message_is_refused() {
        let bytes = Out::default().put(&String::from("text")).0;
        assert!(In::new(&bytes[..3]).get::<String>().is_err());
        let mut input = In::new(&bytes);
        let _text: String = input.get().unwrap();
        assert!(input.end().is_ok());
        let longer = [bytes.as_slice(), &[0]].concat();
        let mut input = In::new(&longer);
        let _text: String = input.get().unwrap();
        assert!(input.end().is_err());
        // A count of values past what is left.
        let count = Out::default().put(&u32::MAX).0;
        assert!(In::new(&count).get::<Vec<PathBuf>>().is_err());
    }

    #[test]
    fn a_list_holds_at_most_its_bound_of_values() {
        let at_most: Vec<String> = vec![String::new(); MOST_ITEMS as usize];
        assert_eq!(again(&at_most).len(), at_most.len());
        // One more empty string: four bytes sent, twenty-four kept, refused before any is read.
        let past = Out::default()
            .put(&vec![String::new(); MOST_ITEMS as usize + 1])
            .0;
        assert!(In::new(&past).get::<Vec<String>>().is_err());
        // What the parent answers, such as a folder of many files, is bounded by its bytes only.
        let answered = In::from_parent(&past).get::<Vec<String>>().unwrap();
        assert_eq!(answered.len(), MOST_ITEMS as usize + 1);
    }
}
