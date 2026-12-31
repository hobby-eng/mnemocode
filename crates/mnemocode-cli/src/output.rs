//! Where a command saves, checked before the seed phrase is read: every output usable and apart
//! from the inputs, a taken name numbered, a cloud-synced folder warned of, and each missing parent
//! folder made now, so that Landlock can rule it (ARCHITECTURE.md §5).

use std::ffi::OsString;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use mnemocode::refusal::Refusal;

use crate::args::{
    FILE_OUTPUTS, FOLDER_OUTPUTS, Given, Parsed, is_on, option_label, value, values,
};
use crate::os::{self, Entry, FileError, FileLook, Needs};
use crate::terminal::{self, lasting_warning, printable, printable_path, warning_with_more};

/// The most numbered copies of one name.
pub(crate) const MAX_COPY_NUMBER: usize = 999;
/// The endings of the documents a command writes, which a new folder's name may not take.
const DOCUMENT_EXTENSIONS: [&str; 4] = ["pdf", "png", "jpg", "jpeg"];
/// The file inputs, which no output may overlap.
pub(crate) const FILE_INPUTS: [&str; 13] = [
    "mnemonic-file",
    "input-file",
    "share-file",
    "dates-file",
    "old-dates-file",
    "last-word-file",
    "share-qr",
    "candidates-key-file",
    "candidates-passphrase-file",
    "bip39-passphrase-file",
    "wif-file",
    "qr-file",
    "picture",
];

/// The file inputs that take a folder too, searched for backups or shares.
const FOLDER_INPUTS: [&str; 2] = ["input-file", "share-file"];

/// Why the outputs cannot be used.
#[derive(Debug)]
pub(crate) enum OutputError {
    /// An output given as "-" or blank.
    Unusable(&'static str),
    /// Every numbered name is taken.
    TooManyCopies(String),
    /// A new folder's name ends as a document does.
    FolderEnding(String),
    /// A folder cannot be made there.
    FolderUnwritable,
    /// A file stands where a folder should.
    FileForFolder,
    /// A folder stands where a file should.
    FolderForFile,
    /// Two outputs overlap.
    Overlapping(&'static str, &'static str),
    /// An output overlaps an input.
    OverlapsInput(&'static str, &'static str),
    /// The file system refused.
    File(FileError),
    /// A file output given as "-" or blank.
    NoFilePath,
    /// A file that must be new exists.
    FileExists,
    /// A file's folder is missing or may not be written.
    FileFolderUnwritable,
    /// A new name outside the folders that the rules on writes leave open: those folders.
    OutsideRuled(String),
    /// A new name where the rules on writes leave no folder open.
    WritesClosed,
    /// An output's place that cannot be told.
    NotResolved,
    /// An input that cannot be read, by its option's label.
    UnreadableInput(&'static str),
    /// A folder in the place of an input's file, by its option's label.
    FolderInput(&'static str),
    /// A result that standard output did not take: the system's words.
    ResultNotWritten(String),
    /// A file's folder is a file.
    FileFolderIsAFile,
}

impl std::fmt::Display for OutputError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unusable(label) => write!(
                f,
                "The {label} needs a path; - and empty paths are not accepted. Results always appear in the terminal."
            ),
            Self::TooManyCopies(path) => {
                write!(
                    f,
                    "{path} has too many numbered copies already. Choose another name."
                )
            }
            Self::FolderEnding(ending) => write!(
                f,
                "A new folder needs a name without .{ending}, which is the ending of a file; choose another name."
            ),
            Self::FolderUnwritable => f.write_str(
                "MnemoCode may not make a folder there; choose a folder you can write to.",
            ),
            Self::FileForFolder => f.write_str(
                "A file stands where a folder of this name should be; choose another name.",
            ),
            Self::FolderForFile => f.write_str(
                "A folder has this name; give the file another name, or a name inside that folder.",
            ),
            Self::Overlapping(left, right) => {
                write!(
                    f,
                    "The {left} and {right} must use separate, non-overlapping paths."
                )
            }
            Self::OverlapsInput(output, input) => {
                write!(f, "The {output} must not overlap the {input}.")
            }
            Self::File(error) => error.fmt(f),
            Self::NoFilePath => f.write_str(
                "File export requires a file path; - and empty paths are not accepted. Results always appear in the terminal.",
            ),
            Self::FileExists => {
                f.write_str("The output file already exists. Choose a new path.")
            }
            Self::FileFolderUnwritable => f.write_str(
                "The folder containing the output file must already exist and be writable.",
            ),
            Self::OutsideRuled(folders) => write!(
                f,
                "Files can be saved only in {folders} now: MnemoCode closed every other folder to writing before it asked for the seed phrase."
            ),
            Self::WritesClosed => f.write_str(
                "No other file can be saved now: MnemoCode closed every folder to writing before it asked for the seed phrase. To save files, start the task again.",
            ),
            Self::NotResolved => f.write_str("The output path could not be resolved safely."),
            Self::UnreadableInput(label) => write!(
                f,
                "The {label} could not be read. Check that the file exists and is readable."
            ),
            Self::FolderInput(label) => write!(f, "The {label} must be a regular file."),
            Self::ResultNotWritten(words) => write!(
                f,
                "The result could not be written to standard output: {words}."
            ),
            Self::FileFolderIsAFile => {
                f.write_str("The folder containing the output file is not a directory.")
            }
        }
    }
}

impl std::error::Error for OutputError {}

impl Refusal for OutputError {
    fn code(&self) -> &'static str {
        match self {
            Self::Unusable(_) => {
                "cli.output-paths.path-empty-paths-not-accepted-results-always-appear"
            }
            Self::TooManyCopies(_) => {
                "cli.output-paths.too-many-numbered-copies-already-choose-another-name"
            }
            Self::FolderEnding(_) => {
                "cli.output-paths.new-folder-name-without-which-ending-file-choose"
            }
            Self::FolderUnwritable => "cli.output-paths.folder-unwritable",
            Self::FileForFolder => {
                "cli.output-paths.file-stands-where-folder-name-should-choose-another"
            }
            Self::FolderForFile => {
                "cli.output-paths.folder-name-give-file-another-name-name-inside"
            }
            Self::Overlapping(..) => "cli.output-paths.use-separate-non-overlapping-paths",
            Self::OverlapsInput(..) => "cli.output-paths.not-overlap",
            Self::File(error) => error.code(),
            Self::NoFilePath => "cli.output-paths.file-export-requires-file-path-empty-paths-not",
            Self::FileExists => "cli.output-paths.output-file-already-exists-choose-new-path",
            Self::FileFolderUnwritable => "cli.output-paths.folder-unwritable-file",
            Self::OutsideRuled(_) => "cli.output-paths.outside-ruled-folders",
            Self::WritesClosed => "cli.output-paths.writes-closed",
            Self::NotResolved => "cli.output-paths.output-path-could-not-resolved-safely",
            Self::UnreadableInput(label) => FileError::Unreadable(label).code(),
            Self::FolderInput(label) => FileError::NotAFile(label).code(),
            Self::ResultNotWritten(_) => "cli.output-paths.result-not-written",
            Self::FileFolderIsAFile => "cli.output-paths.folder-file",
        }
    }
}

impl From<FileError> for OutputError {
    fn from(error: FileError) -> Self {
        Self::File(error)
    }
}

/// Whether `path` is no output path: blank, or "-".
fn unusable(path: &str) -> bool {
    path.trim().is_empty() || path == "-"
}

/// `path` of an option, made absolute against the folder the program started in.
pub(crate) fn resolved(path: &str) -> PathBuf {
    os::resolve(Path::new(path), terminal::environment().current.as_deref())
}

/// A saved file's or folder's `path` as a message names it: in full, from the root, so that it is
/// found wherever the program was started.
pub(crate) fn shown_path(path: &str) -> String {
    printable_path(&resolved(path))
}

/// Whether `child` is `parent` or lies inside it, by their resolved names.
fn within(parent: &Path, child: &Path) -> bool {
    child.starts_with(parent)
}

/// File copies use `_number` before their ending; folder copies retain `-number`.
pub(crate) fn numbered_name(path: &str, number: usize, folder: bool) -> String {
    let trimmed = path.trim_end_matches(['/', std::path::MAIN_SEPARATOR]);
    let name_start = trimmed
        .rfind(['/', std::path::MAIN_SEPARATOR])
        .map_or(0, |at| at + 1);
    let ending = if folder {
        None
    } else {
        trimmed[name_start..]
            .rfind('.')
            .filter(|&at| at > 0)
            .map(|at| name_start + at)
    };
    let separator = if folder { '-' } else { '_' };
    match ending {
        Some(at) => format!("{}{separator}{number}{}", &trimmed[..at], &trimmed[at..]),
        None => format!("{trimmed}{separator}{number}"),
    }
}

/// `path`, or where something is there its first numbered name that nothing takes.
pub(crate) fn first_free_name(path: &str) -> Result<String, OutputError> {
    free_name(path, false)
}

/// Re-resolves a file taken after preflight, retaining its original unsuffixed
/// request and checking the same input/output boundaries before another write.
pub(crate) fn renumber_collided_output(
    parsed: &mut Parsed,
    key: &str,
    path: &str,
) -> Result<String, OutputError> {
    let original = renamed()
        .iter()
        .find(|(used, _)| used == path)
        .map_or_else(|| path.to_owned(), |(_, given)| given.clone());
    let free = first_free_name(&original)?;
    let mut candidate = parsed.clone();
    candidate.insert(key.to_owned(), Given::One(free.clone()));
    validate_output_paths(&candidate)?;
    let mut records = renamed();
    records.retain(|(used, _)| used != path);
    if free != original {
        records.push((free.clone(), original));
    }
    parsed.insert(key.to_owned(), Given::One(free.clone()));
    Ok(free)
}

/// The first numbered name of `path` that nothing takes.
fn first_free_numbered(path: &str, folder: bool) -> Result<String, OutputError> {
    for number in 1..=MAX_COPY_NUMBER {
        let free = numbered_name(path, number, folder);
        if os::entry_at(&resolved(&free)).map_err(FileError::from)? == Entry::None {
            return Ok(free);
        }
    }
    Err(OutputError::TooManyCopies(printable(path)))
}

/// The outputs of a run that were numbered, the name used and the name given: one record for the
/// process, as a result that is not saved after all drops out of it wherever it is decided.
static RENAMED: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// The record of numbered names; a poisoned lock holds names, which stay usable.
fn renamed() -> MutexGuard<'static, Vec<(String, String)>> {
    RENAMED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// For a result at `path` that was not saved after all: its numbered name is not reported.
pub(crate) fn discard_renamed(path: &str) {
    renamed().retain(|(used, _)| used != path);
}

/// Says, once each is saved, which taken names were numbered.
pub(crate) fn report_renamed() {
    for (used, given) in renamed().drain(..) {
        lasting_warning(&format!(
            "{} already exists: saved as {} instead.",
            shown_path(&given),
            shown_path(&used)
        ));
    }
}

/// Refuses the output `key` given as no path.
pub(crate) fn check_usable(key: &str, path: &str) -> Result<(), OutputError> {
    if unusable(path) {
        return Err(OutputError::Unusable(option_label(key)));
    }
    Ok(())
}

/// Refuses a new name outside the folders that the rules on writes leave open, naming them: the
/// system would refuse the save, whatever else may be said of the folder.
pub(crate) fn check_ruled(path: &str) -> Result<(), OutputError> {
    let Some(ruled) = os::ruled_folders() else {
        return Ok(());
    };
    let target = resolved(path);
    if ruled.iter().any(|folder| target.starts_with(folder)) {
        return Ok(());
    }
    if ruled.is_empty() {
        return Err(OutputError::WritesClosed);
    }
    let names: Vec<String> = ruled
        .iter()
        .map(|folder| terminal::printable_path(folder))
        .collect();
    Err(OutputError::OutsideRuled(names.join(", ")))
}

/// The nearest of `folder` and the folders above it that exists, its links resolved, and the names
/// below it that do not exist yet, from the top; none when one cannot be looked at.
fn nearest_existing(folder: &Path) -> Option<(PathBuf, Vec<OsString>)> {
    let mut missing = Vec::new();
    let mut ancestor = folder;
    loop {
        match os::real_path(ancestor) {
            Ok(real) => {
                missing.reverse();
                return Some((real, missing));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                missing.push(ancestor.file_name()?.to_owned());
                ancestor = ancestor.parent()?;
            }
            Err(_) => return None,
        }
    }
}

/// Where the output `path` lands, the links of the folders that exist resolved.
fn effective_output_path(path: &str) -> Result<PathBuf, OutputError> {
    let absolute = resolved(path);
    let parent = absolute.parent().unwrap_or(&absolute);
    let (mut real, missing) = nearest_existing(parent).ok_or(OutputError::NotResolved)?;
    real.extend(missing);
    real.extend(absolute.file_name());
    Ok(real)
}

/// Refuses outputs that overlap each other or an input, or an input that cannot be read, by where
/// they lie, their links resolved (validateOutputPaths).
pub(crate) fn validate_output_paths(parsed: &Parsed) -> Result<(), OutputError> {
    let outputs = outputs_of(parsed);
    for (key, path) in &outputs {
        check_usable(key, path)?;
    }
    let effective: Vec<(&'static str, PathBuf)> = outputs
        .iter()
        .map(|(key, path)| Ok((*key, effective_output_path(path)?)))
        .collect::<Result<_, OutputError>>()?;
    for (index, (left_key, left)) in effective.iter().enumerate() {
        for (right_key, right) in effective.iter().skip(index + 1) {
            if overlap(left, right) {
                return Err(OutputError::Overlapping(
                    option_label(left_key),
                    option_label(right_key),
                ));
            }
        }
        for key in FILE_INPUTS {
            for source in values(parsed, key) {
                if source == "-" {
                    continue;
                }
                let input = os::real_path(&resolved(source))
                    .map_err(|_| OutputError::UnreadableInput(option_label(key)))?;
                let folder = matches!(os::look_at_file(&input), Ok(FileLook::Folder));
                if folder && !FOLDER_INPUTS.contains(&key) {
                    return Err(OutputError::FolderInput(option_label(key)));
                }
                if overlap(left, &input) {
                    return Err(OutputError::OverlapsInput(
                        option_label(left_key),
                        option_label(key),
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Whether `left` and `right` are one place, or one lies in the other.
fn overlap(left: &Path, right: &Path) -> bool {
    within(left, right) || within(right, left)
}

/// Whether `parsed` names a file or a folder to save to.
pub(crate) fn saves_anything(parsed: &Parsed) -> bool {
    !outputs_of(parsed).is_empty()
}

/// The outputs that `parsed` names, each with its option.
fn outputs_of(parsed: &Parsed) -> Vec<(&'static str, String)> {
    FILE_OUTPUTS
        .iter()
        .chain(FOLDER_OUTPUTS.iter())
        .filter_map(|key| value(parsed, key).map(|path| (*key, path.to_owned())))
        .collect()
}

/// Gives each output whose name is taken its first free numbered name, in `parsed` (RenamedOutputs.
/// settle). A folder given for a file, and an input of the command itself, are left for the checks
/// that refuse them: a result named like its own input is a mistake, not a copy.
fn settle(parsed: &mut Parsed) -> Result<(), OutputError> {
    let real_or_resolved = |path: &str| {
        let absolute = resolved(path);
        os::real_path(&absolute).unwrap_or(absolute)
    };
    let inputs: Vec<PathBuf> = FILE_INPUTS
        .iter()
        .flat_map(|key| values(parsed, key))
        .filter(|source| *source != "-")
        .map(real_or_resolved)
        .collect();
    for (key, path) in outputs_of(parsed) {
        if unusable(&path) {
            continue;
        }
        let folder = FOLDER_OUTPUTS.contains(&key);
        let taken = os::entry_at(&resolved(&path)).map_err(FileError::from)?;
        if taken == Entry::None
            || (taken == Entry::Folder && !folder)
            || inputs.contains(&real_or_resolved(&path))
        {
            continue;
        }
        let free = first_free_numbered(&path, folder)?;
        renamed().push((free.clone(), path));
        parsed.insert(key.to_owned(), Given::One(free));
    }
    Ok(())
}

/// The name of the new folder that the files of a task asked on the private screen go into: it
/// says nothing of what they hold, as the files' own names do not.
pub(crate) const TASK_FOLDER: &str = "design-files";

/// The outputs of `parsed`, each with whether it is a folder and where it lands: a taken name
/// numbered, refusals as above, each missing parent folder made.
pub(crate) fn checked_outputs(parsed: &mut Parsed) -> Result<Vec<(bool, PathBuf)>, OutputError> {
    settle(parsed)?;
    validate_output_paths(parsed)?;
    let mut checked = Vec::new();
    for (key, path) in outputs_of(parsed) {
        let folder = FOLDER_OUTPUTS.contains(&key);
        if folder {
            check_folder_name(&path)?;
        }
        let target = resolved(&path);
        if !folder && os::entry_at(&target).map_err(FileError::from)? == Entry::Folder {
            return Err(OutputError::FolderForFile);
        }
        let parent = target.parent().map(Path::to_path_buf).unwrap_or_default();
        make_parent(&parent)?;
        if !os::may_write(&parent) {
            return Err(if folder {
                OutputError::FolderUnwritable
            } else {
                OutputError::FileFolderUnwritable
            });
        }
        checked.push((folder, target));
    }
    Ok(checked)
}

/// The preflight of the outputs that the command line names, before the seed phrase is asked or
/// read: each made now, a file reserved and held open, a folder made, so that the command needs the
/// right to write beneath its new folders alone and none beside them (CORE-55). The QR image that
/// goes with the PDF of one backup is reserved beside it; those of shares, named after the shares
/// that the secret makes (`shares`), go into a new folder named after the PDF. The program makes
/// the two steps apart (lib.rs); the tests take them together.
#[cfg(test)]
pub(crate) fn preflight(parsed: &mut Parsed, shares: bool) -> Result<Needs, OutputError> {
    let checked = checked_outputs(parsed)?;
    make_outputs(parsed, checked, shares)
}

/// The folders beneath which a command that reads no secret saves, its outputs `checked`: their
/// parent folders, where it stages and links them as before.
pub(crate) fn parents_of(checked: Vec<(bool, PathBuf)>) -> Needs {
    let mut needs = Needs::default();
    for (_, target) in checked {
        let parent = target.parent().map(Path::to_path_buf).unwrap_or_default();
        if !needs.folders.contains(&parent) {
            needs.folders.push(parent);
        }
    }
    needs
}

/// [`preflight`]'s second half, once the command's own options are checked: the outputs `checked`
/// made, each file reserved and each folder new.
pub(crate) fn make_outputs(
    parsed: &Parsed,
    checked: Vec<(bool, PathBuf)>,
    shares: bool,
) -> Result<Needs, OutputError> {
    let mut needs = Needs::default();
    for (folder, target) in checked {
        if folder {
            os::prepare_folder(&target, None)?;
            needs.folders.push(target);
        } else {
            os::reserve_file(&target)?;
        }
    }
    // --qr of one backup names an image of its own in place of the one beside the sheets.
    if is_on(parsed, "card-qr-png")
        && (shares || value(parsed, "qr").is_none())
        && let Some(pdf) = value(parsed, "pdf").map(str::to_owned)
    {
        if shares {
            let folder = resolved(&free_name(&qr_folder_name(&pdf), true)?);
            os::prepare_folder(&folder, Some(&resolved(&pdf)))?;
            needs.folders.push(folder);
        } else {
            let image = free_name(&qr_beside(&pdf, "").to_string_lossy(), false)?;
            os::reserve_file(&resolved(&image))?;
        }
    }
    Ok(needs)
}

/// The preflight of the outputs that the answers on the private screen name, all in the folder
/// chosen there: they go into a new folder of the task, made in it now ([`TASK_FOLDER`]), beneath
/// which alone the command may write (CORE-55); the files are staged and linked there as usual.
pub(crate) fn preflight_answered(parsed: &mut Parsed) -> Result<Needs, OutputError> {
    into_task_folder(parsed)?;
    Ok(parents_of(checked_outputs(parsed)?))
}

/// The new folder of a task's files in the folder `chosen`, made now, or the one made there before.
pub(crate) fn task_folder_in(chosen: &str) -> Result<PathBuf, OutputError> {
    Ok(os::task_folder(&resolved(chosen), TASK_FOLDER)?)
}

/// Puts each output of `parsed` into the new folder of the task made in its folder, the one made
/// there already where the answers come again after going back.
fn into_task_folder(parsed: &mut Parsed) -> Result<(), OutputError> {
    for (key, path) in outputs_of(parsed) {
        if unusable(&path) {
            continue;
        }
        let target = resolved(&path);
        let (Some(chosen), Some(name)) = (target.parent(), target.file_name()) else {
            continue;
        };
        let task = os::task_folder(chosen, TASK_FOLDER)?;
        let moved = task.join(name).to_string_lossy().into_owned();
        parsed.insert(key.to_owned(), Given::One(moved));
    }
    Ok(())
}

/// `path`, or where something is there its first numbered name that nothing takes.
fn free_name(path: &str, folder: bool) -> Result<String, OutputError> {
    if os::entry_at(&resolved(path)).map_err(FileError::from)? == Entry::None {
        return Ok(path.to_owned());
    }
    first_free_numbered(path, folder)
}

/// The image of the QR code that a sheet prints, beside the sheet `sheet` and named after it,
/// "cards.pdf" giving "cards-qr.png", with `suffix` before "-qr".
pub(crate) fn qr_beside(sheet: &str, suffix: &str) -> PathBuf {
    let path = Path::new(sheet);
    let name = path
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!("{name}{suffix}-qr.png"))
}

/// The new folder of the QR images of the shares that the sheet `sheet` prints, beside it and named
/// after it: "cards.pdf" giving "cards-qr-codes".
fn qr_folder_name(sheet: &str) -> String {
    let path = Path::new(sheet);
    let name = path
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!("{name}-qr-codes"))
        .to_string_lossy()
        .into_owned()
}

/// [`check_ruled`] for the folder of a task's files, asked again after going back: the folder that
/// the task's new folder was made in may be chosen again, as the files go into that new folder.
pub(crate) fn check_ruled_folder(path: &str) -> Result<(), OutputError> {
    let made = os::task_folder_in(&resolved(path));
    if made.is_some_and(|task| check_ruled(&task.to_string_lossy()).is_ok()) {
        return Ok(());
    }
    check_ruled(path)
}

/// Refuses a new file's name that cannot be saved: an unusable name, something there already, a
/// file for its folder, a folder that may not be written. Only looks; the save decides.
pub(crate) fn check_new_file(path: &str, may_exist: bool) -> Result<(), OutputError> {
    if unusable(path) {
        return Err(OutputError::NoFilePath);
    }
    let target = resolved(path);
    let taken = os::entry_at(&target).map_err(|error| {
        // A name under a file, or a folder that cannot be looked into.
        if error.kind() == io::ErrorKind::NotADirectory {
            OutputError::FileFolderIsAFile
        } else {
            OutputError::FileFolderUnwritable
        }
    })?;
    if taken != Entry::None && !may_exist {
        return Err(OutputError::FileExists);
    }
    if taken == Entry::Folder {
        return Err(OutputError::FolderForFile);
    }
    let parent = target.parent().unwrap_or(Path::new("."));
    match os::look_at_file(parent) {
        Ok(FileLook::Folder) if os::may_write(parent) => Ok(()),
        Ok(FileLook::File { .. } | FileLook::NoFile) => Err(OutputError::FileFolderIsAFile),
        _ => Err(OutputError::FileFolderUnwritable),
    }
}

/// Refuses a new folder's name that cannot be made: one that ends as a document does, a file on the
/// way, a folder above it that may not be written. The folders of its path that do not exist yet
/// are made with it, so the nearest that exists is checked.
pub(crate) fn check_new_folder(path: &str) -> Result<(), OutputError> {
    check_folder_name(path)?;
    let target = resolved(path);
    let parent = target.parent().unwrap_or(&target);
    let (existing, _) = nearest_existing(parent).ok_or(OutputError::FolderUnwritable)?;
    if os::entry_at(&existing).map_err(FileError::from)? == Entry::Other {
        return Err(OutputError::FileForFolder);
    }
    if os::may_write(&existing) {
        Ok(())
    } else {
        Err(OutputError::FolderUnwritable)
    }
}

/// Whether `left` and `right` are one place, or one lies in the other, by their resolved names.
pub(crate) fn paths_overlap(left: &str, right: &str) -> bool {
    overlap(&resolved(left), &resolved(right))
}

/// Warns of one output that a cloud service copies, as a name chosen after a failed save is.
pub(crate) fn warn_of_cloud_copy(path: &str) {
    if let Some(service) = cloud_service_of(&resolved(path)) {
        let message = format!(
            "{} keeps a copy of {}",
            printable(&service),
            shown_path(path)
        );
        warning_with_more(&message, "cloud-folders");
    }
}

/// Refuses a new folder's name that ends as a document does.
fn check_folder_name(path: &str) -> Result<(), OutputError> {
    let trimmed = path.trim_end_matches(['/', std::path::MAIN_SEPARATOR]);
    let name = Path::new(trimmed)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    // As Node's extname: a leading dot starts a name, it ends none.
    if let Some(ending) = Path::new(&name).extension() {
        let ending = ending.to_string_lossy().to_lowercase();
        if DOCUMENT_EXTENSIONS.contains(&ending.as_str()) {
            return Err(OutputError::FolderEnding(ending));
        }
    }
    Ok(())
}

/// Makes `folder` with every missing folder above it; refused where a file stands on the way or
/// the system refuses.
fn make_parent(folder: &Path) -> Result<(), OutputError> {
    let (existing, _) = nearest_existing(folder).ok_or(OutputError::FolderUnwritable)?;
    if os::entry_at(&existing).map_err(FileError::from)? == Entry::Other {
        return Err(OutputError::FileForFolder);
    }
    os::make_folders(folder).map_err(|_| OutputError::FolderUnwritable)
}

/// The cloud service that synchronises `path`, by the names services give their folders.
pub(crate) fn cloud_service_of(path: &Path) -> Option<String> {
    let environment = terminal::environment();
    if environment
        .onedrive
        .iter()
        .any(|folder| within(folder, path))
    {
        return Some("OneDrive".to_owned());
    }
    if let Some(home) = &environment.home {
        let storage = home.join("Library").join("CloudStorage");
        if let Ok(rest) = path.strip_prefix(&storage)
            && let Some(Component::Normal(provider)) = rest.components().next()
        {
            let provider = provider.to_string_lossy();
            return Some(known_service(&provider).map_or_else(
                || provider.split('-').next().unwrap_or_default().to_owned(),
                str::to_owned,
            ));
        }
    }
    // The folders above the file or new folder; its own name says nothing.
    let parents: Vec<String> = path
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .filter_map(|component| match component {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    parents
        .iter()
        .find_map(|folder| known_service(folder).map(str::to_owned))
}

/// The service a folder's name belongs to, compared without case.
fn known_service(folder: &str) -> Option<&'static str> {
    let name = folder.to_lowercase();
    let parenthesised = |prefix: &str| {
        name.strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || (rest.starts_with(" (") && rest.ends_with(')')))
    };
    if parenthesised("dropbox") {
        return Some("Dropbox");
    }
    if name == "onedrive" || name.starts_with("onedrive - ") {
        return Some("OneDrive");
    }
    if name == "google drive" || name == "my drive" || name.starts_with("googledrive-") {
        return Some("Google Drive");
    }
    if ["icloud drive", "mobile documents", "com~apple~clouddocs"].contains(&name.as_str())
        || name.starts_with("icloud~")
    {
        return Some("iCloud Drive");
    }
    if name == "yandex.disk" || name == "yandexdisk" {
        return Some("Yandex Disk");
    }
    if name == "nextcloud" || name == "owncloud" {
        return Some("Nextcloud");
    }
    if name == "mega" || name == "megasync" {
        return Some("MEGA");
    }
    if name == "pcloud drive" || name == "pclouddrive" {
        return Some("pCloud");
    }
    None
}

/// Warns, with a link to the README, of each output that a cloud service copies.
pub(crate) fn warn_of_cloud_copies(parsed: &Parsed) {
    for key in FILE_OUTPUTS.iter().chain(FOLDER_OUTPUTS.iter()) {
        if let Some(path) = value(parsed, key) {
            warn_of_cloud_copy(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taken_name_is_numbered_before_its_ending() {
        assert_eq!(numbered_name("out/cards.pdf", 2, false), "out/cards_2.pdf");
        assert_eq!(numbered_name("out/photo.jpg", 1, false), "out/photo_1.jpg");
        assert_eq!(numbered_name("out/music.mp3", 2, false), "out/music_2.mp3");
        assert_eq!(numbered_name("out/cards/", 1, true), "out/cards-1");
        assert_eq!(numbered_name(".hidden", 3, false), ".hidden_3");
    }

    #[test]
    fn cloud_folders_are_told_by_their_names() {
        assert_eq!(known_service("Dropbox (Personal)"), Some("Dropbox"));
        assert_eq!(known_service("OneDrive - Company"), Some("OneDrive"));
        assert_eq!(known_service("Documents"), None);
        assert_eq!(
            cloud_service_of(Path::new("/home/a/Dropbox/x/record.txt")).as_deref(),
            Some("Dropbox")
        );
    }

    #[test]
    fn a_folder_name_with_a_document_ending_is_refused() {
        assert!(
            matches!(check_folder_name("cards.pdf/"), Err(OutputError::FolderEnding(ending)) if ending == "pdf")
        );
        assert!(check_folder_name("cards").is_ok());
    }

    #[test]
    fn a_folder_named_as_an_output_file_is_refused_before_anything_is_made() {
        // The crate's own source folder: it exists, and nothing is written when it is refused.
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
        let mut parsed = Parsed::new();
        parsed.insert("output".to_owned(), Given::One(folder.to_owned()));
        let refusal = preflight(&mut parsed, false).err();
        assert!(matches!(refusal, Some(OutputError::FolderForFile)));
        assert_eq!(
            refusal.map(|refusal| refusal.to_string()).as_deref(),
            Some(
                "A folder has this name; give the file another name, or a name inside that folder."
            )
        );
    }
}
