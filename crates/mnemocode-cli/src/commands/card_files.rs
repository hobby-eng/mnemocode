//! The files of backups found in a folder and the folders inside it: printed cards, which keep
//! their codes (`mnemocode_cards::printed`), cross-stitch patterns and QR code images. What they
//! hold is listed once each, a backup or a set of shares, a set as one entry whatever its files;
//! the person chooses where several are complete. Nothing is written.

use std::path::{Path, PathBuf};

use mnemocode::refusal::Refusal;
use mnemocode::secret::SecretText;
use mnemocode_embroidery::found::{Collector, FileKind, Item, MOST_DEPTH, MOST_FILES, STARTS};

use crate::commands::asking::ask_list;
use crate::gate::Stop;
use crate::input::{InputError, MAX_PATTERN_PDF_BYTES, local_folder, local_resolved};
use crate::os;
use crate::terminal::{Choice, Explanation};

/// The endings of the files read in a folder.
const ENDINGS: [&str; 4] = ["pdf", "png", "jpg", "jpeg"];

/// What is read: anything, sets of shares alone, or backups and shares of one kind of file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wanted {
    Any,
    Shares,
    Patterns,
    Qr,
    Cards,
}

impl Wanted {
    /// What --find names: all (the default), patterns, qr or cards; refused for any other value.
    pub(crate) fn of_option(parsed: &crate::args::Parsed) -> Result<Self, Stop> {
        Ok(
            match crate::args::choice_option(parsed, "find", &["all", "patterns", "qr", "cards"])? {
                Some("patterns") => Self::Patterns,
                Some("qr") => Self::Qr,
                Some("cards") => Self::Cards,
                _ => Self::Any,
            },
        )
    }

    /// The kind of file it is, where it names one.
    const fn kind(self) -> Option<FileKind> {
        match self {
            Self::Patterns => Some(FileKind::Pattern),
            Self::Qr => Some(FileKind::Qr),
            Self::Cards => Some(FileKind::Cards),
            Self::Any | Self::Shares => None,
        }
    }

    /// What it is, for a list that has none of it: "cross-stitch pattern".
    const fn name(self) -> &'static str {
        match self {
            Self::Patterns => "cross-stitch pattern",
            Self::Qr => "QR code",
            Self::Cards => "printed card",
            Self::Any | Self::Shares => "backup",
        }
    }
}

/// The codes of files that hold no whole share, a picture too damaged to read among them: a reader
/// of several files leaves such a file out, named, and counts the shares of the others.
pub(crate) const NOTHING_WHOLE: [&str; 3] =
    [NO_WHOLE_SHARE, PICTURE_HOLDS_NOTHING, FOLDER_HOLDS_NOTHING];
const NO_WHOLE_SHARE: &str = "cli.card-files.no-whole-share";
const PICTURE_HOLDS_NOTHING: &str = "cli.card-files.picture-holds-nothing";
const FOLDER_HOLDS_NOTHING: &str = "cli.card-files.folder-holds-nothing";

/// Why the files give nothing to read.
#[derive(Debug)]
pub(crate) enum CardsError {
    /// A file that cannot be read.
    File(Box<InputError>),
    /// The one backup or set they hold is not complete, as said.
    Incomplete(String),
    /// They hold shares, and none of them whole: "file" or "folder", and why.
    NoWholeShare(&'static str, String),
    /// They hold several complete backups or sets, listed.
    Several(String),
    /// They hold nothing of the kind asked for, named.
    NoneOfKind(&'static str),
    /// A picture named on its own that holds no backup or share.
    PictureHoldsNothing,
    /// A folder that holds no backup or share.
    FolderHoldsNothing,
    /// A picture named on its own, or a folder, where shares are asked for that holds something
    /// else: which of the two.
    HoldsNoShare(&'static str),
}

impl std::fmt::Display for CardsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::File(error) => error.fmt(f),
            Self::Incomplete(what) => write!(f, "The backup is not complete: {what}."),
            Self::NoWholeShare(what, why) => {
                write!(
                    f,
                    "This {what} holds no share that can be read whole: {why}."
                )
            }
            Self::Several(listed) => write!(
                f,
                "These files hold several backups: {listed}. Give the file of one, or a folder that holds only its files."
            ),
            Self::NoneOfKind(kind) => write!(
                f,
                "These files hold no {kind}: give another folder, or --find another kind."
            ),
            Self::PictureHoldsNothing => write!(
                f,
                "This picture holds no backup or share that MnemoCode reads: no cards, and no QR code that holds one, as a blank QR code holds nothing."
            ),
            Self::FolderHoldsNothing => {
                f.write_str("This folder holds no backup or share that MnemoCode reads.")
            }
            Self::HoldsNoShare(what) => write!(
                f,
                "This {what} holds no share: only shares are restored here; where it holds a backup, Decode reads it."
            ),
        }
    }
}

impl std::error::Error for CardsError {}

impl Refusal for CardsError {
    fn code(&self) -> &'static str {
        match self {
            Self::File(error) => error.code(),
            Self::Incomplete(_) => "cli.card-files.incomplete",
            Self::NoWholeShare(..) => NO_WHOLE_SHARE,
            Self::Several(_) => "cli.card-files.several",
            Self::NoneOfKind(_) => "cli.card-files.none-of-kind",
            Self::PictureHoldsNothing => PICTURE_HOLDS_NOTHING,
            Self::FolderHoldsNothing => FOLDER_HOLDS_NOTHING,
            Self::HoldsNoShare(_) => "cli.card-files.holds-no-share",
        }
    }
}

impl From<InputError> for CardsError {
    fn from(error: InputError) -> Self {
        Self::File(Box::new(error))
    }
}

/// Whether the file at `path` starts as a PNG or a JPEG.
fn is_picture(path: &Path) -> bool {
    local_resolved(path).is_ok_and(|resolved| {
        STARTS[1..]
            .iter()
            .any(|start| os::file_starts_with(&resolved, start))
    })
}

/// Takes in the file at `path`, read only where it starts as a PDF, a PNG or a JPEG. One whose start
/// cannot be read is refused, not taken for a file of nothing: it may hold another backup, and
/// the one left would be taken alone (AUD-026-FUN001).
fn take_file(found: &mut Collector, path: &Path, in_folder: bool) -> Result<(), InputError> {
    let resolved = local_resolved(path)?;
    let longest = STARTS
        .iter()
        .map(|start| start.len())
        .max()
        .unwrap_or_default();
    let first = os::file_start(&resolved, longest).map_err(|error| {
        if in_folder {
            InputError::UnreadableInFolder(path.to_path_buf())
        } else {
            InputError::File(error)
        }
    })?;
    if !STARTS.iter().any(|start| first.starts_with(start)) {
        found.add_held(
            path.to_path_buf(),
            None,
            mnemocode_embroidery::found::Held::Nothing,
        );
        return Ok(());
    }
    let file = os::read_large_secret_file(&resolved, MAX_PATTERN_PDF_BYTES, "The file")?;
    found.add(path.to_path_buf(), &file);
    Ok(())
}

/// The files at `path`: the file itself, or those of a folder and of every folder inside it, up to
/// [`MOST_DEPTH`] down and [`MOST_FILES`] files and folders each in all.
fn files_at(path: &Path) -> Result<Vec<PathBuf>, InputError> {
    files_within(path, MOST_FILES)
}

/// [`files_at`] with `most` files and `most` folders in all: a folder of one more is refused before
/// any is read, as a backup beyond them would not be seen and one alone would be taken
/// (AUD-023-FUN001, AUD-024-API002).
fn files_within(path: &Path, most: usize) -> Result<Vec<PathBuf>, InputError> {
    let Some(folder) = local_folder(path) else {
        return Ok(vec![path.to_path_buf()]);
    };
    // A folder of too many entries, or Ctrl+C, ends the look as itself (AUD-027-FUN002).
    let unreadable = |error: std::io::Error| match error.kind() {
        std::io::ErrorKind::FileTooLarge => InputError::TooManyEntries(os::MOST_ENTRIES),
        std::io::ErrorKind::Interrupted => InputError::Signal,
        _ => InputError::File(os::FileError::Unreadable("The folder")),
    };
    let mut files = Vec::new();
    let mut folders = vec![(folder, 0)];
    // The folders inside the one given, as the limit is said (AUD-027-DOC001).
    let mut met = 0;
    while let Some((folder, depth)) = folders.pop() {
        let left = most - files.len();
        files.extend(os::files_ending(&folder, &ENDINGS, left).map_err(unreadable)?);
        if files.len() > most {
            return Err(InputError::TooManyFiles(most));
        }
        let inner = os::folders_in(&folder, most - met).map_err(unreadable)?;
        // Folders below the deepest read are refused, as files past the most are (CORE-53 review).
        if depth == MOST_DEPTH && !inner.is_empty() {
            return Err(InputError::TooDeep(MOST_DEPTH));
        }
        met += inner.len();
        if met > most {
            return Err(InputError::TooManyFolders(most));
        }
        folders.extend(inner.into_iter().rev().map(|inner| (inner, depth + 1)));
    }
    Ok(files)
}

/// What a file read for an answer was: printed cards of MnemoCode, whose last codes are decoys,
/// with the words said for them; or another file, such as a QR code or a pattern, which holds all
/// its codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileRead {
    /// Printed cards, which hold no repair words: they print the backup's codes alone, the repair
    /// words written down apart (AUD-017-UI002).
    pub(crate) cards: bool,
    /// The words of the phrase whose cards were read, where the person said them there.
    pub(crate) words: Option<usize>,
}

/// The file read last, until the answer it was read for takes it.
static LAST_READ: std::sync::Mutex<Option<FileRead>> = std::sync::Mutex::new(None);

/// The file read last, taken: it goes with the one answer it was read for, so that no later answer
/// is cut by the words said for it (AUD-008-FUN004). None where none was read.
pub(crate) fn take_last_read() -> Option<FileRead> {
    LAST_READ
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
}

/// `read`, with the file of cards, QR codes or patterns it read, if any; what an earlier read left
/// is dropped first.
pub(crate) fn reading<T, E>(
    read: impl FnOnce() -> Result<T, E>,
) -> Result<(T, Option<FileRead>), E> {
    let _earlier = take_last_read();
    let value = read()?;
    Ok((value, take_last_read()))
}

/// Notes `read` as the file read last.
fn noted(read: FileRead) {
    *LAST_READ
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(read);
}

/// The text of `item`, taken to be read, noted with the `words` said for its cards; a damaged share
/// left out of it is told.
fn taken(item: &Item, words: Option<usize>) -> SecretText {
    if let Some(damage) = &item.warning {
        crate::terminal::lasting_note(
            &format!("{}: {damage}.", item.label),
            crate::terminal::NoticeKind::Warning,
        );
    }
    noted(FileRead {
        cards: item.cards.is_some(),
        words,
    });
    item.text()
}

/// Whether `item` is read: it is complete, or a set of too few whole shares. The restore counts
/// those over every file given and asks for more, as shares are kept in different places
/// (AUD-028-FUN005).
const fn is_read(item: &Item) -> bool {
    item.trouble.is_none() || item.short
}

/// How many words the phrase of the cards of `item` has, asked where it is a backup's cards and no
/// length is known yet, as its last cards are decoys; none otherwise.
fn ask_words_of(item: &Item, words_given: bool) -> Result<Option<usize>, Ended> {
    if item.cards.is_none() || words_given {
        return Ok(None);
    }
    ask_card_words().map(Some).map_err(Ended::Stopped)
}

/// How many words the phrase of printed cards has, as their last cards are decoys; back cancels.
pub(crate) fn ask_card_words() -> Result<usize, Stop> {
    let choices: Vec<Choice<usize>> = mnemocode::bip39::sizes::WORD_COUNTS
        .into_iter()
        .map(|words| {
            Choice::new(
                &crate::commands::menu_entries::phrase_words_answer(words),
                words,
            )
        })
        .collect();
    let explanation = Explanation {
        lines: vec!["The last cards hold codes that belong to nothing.".to_owned()],
        more: Vec::new(),
    };
    ask_list(
        crate::commands::menu_entries::PHRASE_WORDS_QUESTION,
        "Words",
        &choices,
        Some(&explanation),
    )?
    .ok_or(Stop::Cancelled)
}

/// Everything that the files at `path` hold, each backup or set once, and how many files hold
/// nothing MnemoCode reads.
fn items_at(path: &Path) -> Result<(Vec<Item>, usize), InputError> {
    let root = local_folder(path).unwrap_or_else(|| path.parent().unwrap_or(path).to_path_buf());
    // A file named on its own is read whatever its QR code holds, so that a refusal says what is
    // wrong; among a folder's files only what looks like a backup counts (AUD-017-FUN001).
    let in_folder = local_folder(path).is_some();
    let mut found = if in_folder {
        Collector::new()
    } else {
        Collector::of_one_file()
    };
    for file in files_at(path)? {
        take_file(&mut found, &file, in_folder)?;
    }
    // Cards past the codes that are read leave a search that is not whole: nothing is chosen
    // from it (AUD-024-FUN001).
    if found.incomplete() {
        return Err(InputError::TooManyCardCodes(
            mnemocode_cards::printed::MOST_FILE_CODES,
        ));
    }
    let other = found.other();
    Ok((found.finish(&root), other))
}

/// What is said of `other` files that hold nothing MnemoCode reads, such as a pattern saved by
/// another program; none where there are none.
fn other_files(other: usize) -> Option<String> {
    match other {
        0 => None,
        1 => Some("1 other file holds nothing that MnemoCode reads.".to_owned()),
        other => Some(format!(
            "{other} other files hold nothing that MnemoCode reads."
        )),
    }
}

/// `label`, such as "Cards of a backup", inside a sentence: its first letter small, unless the word
/// is written in capitals, as QR is.
fn in_a_sentence(label: &str) -> String {
    let mut letters = label.chars();
    match (letters.next(), letters.next()) {
        (Some(first), Some(second)) if !second.is_uppercase() => {
            format!("{}{}", first.to_lowercase(), &label[first.len_utf8()..])
        }
        _ => label.to_owned(),
    }
}

/// How reading the files ended without a text: refused, or the person left the choice.
enum Ended {
    Refused(CardsError),
    Stopped(Stop),
}

impl From<CardsError> for Ended {
    fn from(error: CardsError) -> Self {
        Self::Refused(error)
    }
}

impl From<InputError> for Ended {
    fn from(error: InputError) -> Self {
        Self::Refused(error.into())
    }
}

/// The backup of the files at `path` that an answer names: the codes of cards, a QR code or a
/// pattern found there, of the kind `wanted`, else a pattern's legend line; several complete
/// backups are refused.
pub(crate) fn answered_files(
    path: &Path,
    wanted: Wanted,
) -> Result<Option<SecretText>, InputError> {
    match card_codes_unasked(path, wanted).map_err(|error| InputError::Files(Box::new(error)))? {
        Some(codes) => Ok(Some(codes)),
        // A pattern holds all its codes, as a QR code does.
        None => crate::input::pattern_legend(path).inspect(|line| {
            if line.is_some() {
                noted(FileRead {
                    cards: false,
                    words: None,
                });
            }
        }),
    }
}

/// [`card_codes`] where nothing may be asked: several complete backups are refused.
///
/// # Errors
///
/// As [`card_codes`], [`CardsError::Several`] where several are complete.
pub(crate) fn card_codes_unasked(
    path: &Path,
    wanted: Wanted,
) -> Result<Option<SecretText>, CardsError> {
    match read(path, wanted, false, true) {
        Ok(text) => Ok(text),
        Err(Ended::Refused(error)) => Err(error),
        Err(Ended::Stopped(_)) => Ok(None),
    }
}

/// The text of the backup or set of shares at `path`, a file or a folder of files of backups, as a
/// person types it: a backup's, or its shares a line each, too few of them as well; none where it
/// holds nothing of `wanted`. Where several can be read, the person chooses one where `asking`.
///
/// # Errors
///
/// The files' refusals; [`CardsError::Incomplete`] where none can be read, and
/// [`CardsError::Several`] where several can and none is asked for; Escape and Shift+Tab at the
/// choice as [`Stop::Cancelled`].
pub(crate) fn card_codes(
    path: &Path,
    wanted: Wanted,
    (asking, words_given): (bool, bool),
) -> Result<Option<SecretText>, Stop> {
    match read(path, wanted, asking, words_given) {
        Ok(text) => Ok(text),
        Err(Ended::Refused(error)) => Err(error.into()),
        Err(Ended::Stopped(stop)) => Err(stop),
    }
}

/// The set of the one share that the file at `path` holds, `only`, with the shares found beside it;
/// none where they add nothing. A damaged share named is told as one of a folder is, and the
/// restore counts the whole ones over every file given (AUD-029-FUN002).
fn set_beside(path: &Path, only: &Item) -> Result<Option<Item>, Ended> {
    let (Some(parent), Some(set), true) = (path.parent(), &only.set, only.trouble.is_some()) else {
        return Ok(None);
    };
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let beside = match items_at(parent) {
        Ok((beside, _)) => beside,
        Err(InputError::Signal) => return Err(InputError::Signal.into()),
        // A folder that cannot be searched, such as a large one, keeps the share named itself.
        Err(error) => {
            crate::terminal::keep_context(
                crate::terminal::notice_lines(
                    &format!("The other shares were not looked for beside this file. {error}"),
                    crate::terminal::NoticeKind::Info,
                ),
                crate::terminal::Lifetime::Question,
            );
            return Ok(None);
        }
    };
    Ok(beside
        .into_iter()
        .find(|item| item.set.as_ref() == Some(set) && (is_read(item) || !only.short)))
}

/// [`card_codes`], its refusals kept apart from the person leaving the choice.
fn read(
    path: &Path,
    wanted: Wanted,
    asking: bool,
    words_given: bool,
) -> Result<Option<SecretText>, Ended> {
    let (all, other) = items_at(path)?;
    // Whether anything was found before the kind asked for is taken out of it.
    let held_any = !all.is_empty();
    let fits = |item: &Item| match wanted.kind() {
        None if wanted == Wanted::Shares => item.is_shares(),
        None => true,
        Some(kind) => item.kinds.contains(&kind),
    };
    // Nothing of the kind asked for: everything else found is offered, and said so.
    let none_of_kind = wanted != Wanted::Any && !all.iter().any(fits);
    // Without a question, nothing else is taken for the kind asked for.
    if none_of_kind && !asking && wanted != Wanted::Shares && !all.is_empty() {
        return Err(Ended::Refused(CardsError::NoneOfKind(wanted.name())));
    }
    let mut items: Vec<Item> = all
        .into_iter()
        .filter(|item| fits(item) || (none_of_kind && wanted != Wanted::Shares))
        .collect();
    if let ([only], None) = (items.as_slice(), local_folder(path))
        && let Some(more) = set_beside(path, only)?
    {
        items = vec![more];
    }
    let readable: Vec<&Item> = items.iter().filter(|item| is_read(item)).collect();
    match (items.len(), readable.as_slice()) {
        // A picture named on its own that holds nothing is refused here, not read as text, and one
        // that holds a backup where shares are asked for is said so; a PDF goes on, as a pattern's
        // legend gives its own refusal (AUD-019-FUN004).
        (0, _) if local_folder(path).is_none() && is_picture(path) => {
            Err(Ended::Refused(if held_any {
                CardsError::HoldsNoShare("picture")
            } else {
                CardsError::PictureHoldsNothing
            }))
        }
        (0, _) if local_folder(path).is_some() => Err(Ended::Refused(if held_any {
            CardsError::HoldsNoShare("folder")
        } else {
            CardsError::FolderHoldsNothing
        })),
        (0, _) => Ok(None),
        // One of the kind asked for is taken at once; one of another kind is offered, as the list
        // below offers several, and taken only when the person chooses it.
        (1, [only]) if !none_of_kind => {
            if asking {
                // What was taken is said on the next screen.
                let said = format!("Found {}: {}.", in_a_sentence(&only.label), only.note);
                crate::terminal::keep_context(
                    crate::terminal::notice_lines(&said, crate::terminal::NoticeKind::Info),
                    crate::terminal::Lifetime::Question,
                );
            }
            // A damaged file of the backup may be among those that hold nothing.
            if let Some(other) = other_files(other) {
                crate::terminal::lasting_note(&other, crate::terminal::NoticeKind::Info);
            }
            let words = if asking {
                ask_words_of(only, words_given)?
            } else {
                None
            };
            Ok(Some(taken(only, words)))
        }
        (_, []) => {
            let why = items
                .iter()
                .filter_map(|item| item.trouble.clone())
                .collect::<Vec<_>>()
                .join("; ");
            let none_whole = items
                .iter()
                .all(|item| item.is_shares() && item.shares().is_empty());
            Err(Ended::Refused(if none_whole {
                let folder = local_folder(path).is_some();
                CardsError::NoWholeShare(if folder { "folder" } else { "file" }, why)
            } else {
                CardsError::Incomplete(why)
            }))
        }
        _ if !asking => Err(Ended::Refused(CardsError::Several(
            items
                .iter()
                .map(|item| format!("{} ({})", item.label, item.note))
                .collect::<Vec<_>>()
                .join("; "),
        ))),
        _ => {
            let choices: Vec<Choice<usize>> = items
                .iter()
                .enumerate()
                .map(|(place, item)| Choice {
                    enabled: is_read(item),
                    ..Choice::noted(
                        &item.label,
                        item.trouble
                            .as_ref()
                            .filter(|_| !item.short)
                            .unwrap_or(&item.note),
                        place,
                    )
                })
                .collect();
            let mut found = format!(
                "Found in {} and the folders inside it.",
                crate::output::shown_path(&path.to_string_lossy())
            );
            if none_of_kind {
                found = format!("No {} was found. {found}", wanted.name());
            }
            if let Some(other) = other_files(other) {
                found = format!("{found} {other}");
            }
            let explanation = Explanation {
                lines: vec![found],
                more: Vec::new(),
            };
            match ask_list(
                "Which of them should be read?",
                "Backup",
                &choices,
                Some(&explanation),
            ) {
                Ok(Some(place)) => {
                    let words = ask_words_of(&items[place], words_given)?;
                    Ok(Some(taken(&items[place], words)))
                }
                Ok(None) => Err(Ended::Stopped(Stop::Cancelled)),
                Err(stop) => Err(Ended::Stopped(stop)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of the folder whose start cannot be read refuses the folder, as it may hold another
    /// backup; where the account reads past permissions, as root does, it is read (AUD-026-FUN001).
    #[cfg(unix)]
    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "the test writes the files of the folder it reads"
    )]
    fn a_file_that_cannot_be_read_refuses_the_folder() {
        use std::os::unix::fs::PermissionsExt;
        crate::os::in_temporary_folder("mnemocode-unread-", |folder| {
            let closed = folder.join("closed.png");
            std::fs::write(&closed, b"\x89PNG\r\n\x1a\n").unwrap();
            std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();
            let readable = std::fs::read(&closed).is_ok();
            let read = items_at(folder);
            std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o600)).unwrap();
            assert_eq!(
                matches!(read, Err(InputError::UnreadableInFolder(ref path)) if *path == closed),
                !readable
            );
        })
        .unwrap();
    }

    /// A folder of as many files as are read is read whole; one more is refused before any file is
    /// read, also below its first level (AUD-023-FUN001).
    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "the test writes the files of the folder it reads"
    )]
    fn a_folder_of_more_files_than_are_read_is_refused() {
        crate::os::in_temporary_folder("mnemocode-most-files-", |folder| {
            let inner = folder.join("inner");
            std::fs::create_dir(&inner).unwrap();
            for name in [
                folder.join("a.png"),
                folder.join("b.pdf"),
                inner.join("c.jpg"),
            ] {
                std::fs::write(name, b"").unwrap();
            }
            assert_eq!(files_within(folder, 3).unwrap().len(), 3);
            assert!(matches!(
                files_within(folder, 2),
                Err(InputError::TooManyFiles(2))
            ));
            // Folders as deep as are read pass; one level more is refused.
            let mut deepest = folder.join("deep");
            for _ in 0..=MOST_DEPTH {
                deepest = deepest.join("in");
            }
            std::fs::create_dir_all(&deepest).unwrap();
            assert!(matches!(
                files_within(&folder.join("deep"), 9),
                Err(InputError::TooDeep(MOST_DEPTH))
            ));
            assert!(files_within(&folder.join("deep").join("in"), 9).is_ok());
            // Folders past the most are refused, as files are (AUD-024-API002).
            let wide = folder.join("wide");
            for name in ["a", "b", "c"] {
                std::fs::create_dir_all(wide.join(name)).unwrap();
            }
            // The folders inside it count, the one given not (AUD-027-DOC001).
            assert!(files_within(&wide, 3).is_ok());
            assert!(matches!(
                files_within(&wide, 2),
                Err(InputError::TooManyFolders(2))
            ));
        })
        .unwrap();
    }
}
