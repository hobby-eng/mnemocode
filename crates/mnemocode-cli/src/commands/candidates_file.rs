//! Saves a recovery's candidates as a list for the Discovery Scanner (docs/CANDIDATES.md); record N
//! is candidate N on the screen. The list holds real seed phrases, so it is encrypted to the
//! Scanner's key or under a passphrase, and left plain only on explicit request.

use std::fmt;
use std::path::Path;

use mnemocode::candidates::age::{EncryptionError, Recipient};
use mnemocode::candidates::format::{ListError, check_list_passphrase};
use mnemocode::candidates::gate::Gate;
use mnemocode::candidates::list::PhraseList;
use mnemocode::candidates::protection::{
    MIN_LIST_PASSPHRASE_LENGTH, Protection, parse_list_passphrase,
};
use mnemocode::candidates::writer::{ListOutcome, NO_CANDIDATE_TO_SAVE, WriteError, Writer};
use mnemocode::refusal::Refusal;
use mnemocode::search::plan::counted;
use mnemocode::secret::{SecretBytes, SecretText};

use super::asking::secret_until;
use super::given::PATH_LIMIT;
use super::output_questions::{forget_names, output_file};
use super::saving::{ResultName, save_output};
use crate::args::{Parsed, is_on, option_label, value};
use crate::gate::Stop;
use crate::input::{read_input_path, secret_ask};
use crate::os::{self, SystemRandom};
use crate::output::{check_new_file, discard_renamed, resolved, shown_path};
use crate::terminal::{
    Choice, Chosen, LineQuestion, ListQuestion, NoticeKind, ask_line, choose, lasting_warning,
    notice, on_private_screen, saved,
};

/// How any search is narrowed when its candidates are more than a list holds.
const NARROW_ANY_SEARCH: &str = "narrow the search, or give the wallet's fingerprint";
/// What the passphrase of a list is, for the questions.
const LIST_PASSPHRASE_ROLE: &str =
    "candidate list encryption passphrase (not the BIP39 passphrase)";

/// How a candidate list is protected; each needs --candidates-file.
const CANDIDATE_PROTECTION_OPTIONS: [&str; 4] = [
    "candidates-key",
    "candidates-key-file",
    "candidates-passphrase-file",
    "plaintext-candidates",
];

/// The refusals of a candidate list's options.
#[derive(Debug)]
enum CandidatesError {
    OneProtection,
    NoProtection,
    NoFile,
    NoPassphrase,
}

impl fmt::Display for CandidatesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OneProtection => {
                "Choose one protection for the candidates: the Scanner's key, a passphrase, or none."
            }
            Self::NoProtection => {
                "Protect the candidates with --candidates-key (the Scanner's age1 key), --candidates-key-file or --candidates-passphrase-file; --plaintext-candidates writes them without encryption."
            }
            Self::NoFile => "Give --candidates-file to save candidates.",
            Self::NoPassphrase => {
                "Give the passphrase for the candidates with --candidates-passphrase-file."
            }
        })
    }
}

impl std::error::Error for CandidatesError {}

impl Refusal for CandidatesError {
    fn code(&self) -> &'static str {
        match self {
            Self::OneProtection => {
                "cli.candidates-file.choose-one-protection-candidates-scanner-s-key-passphrase"
            }
            Self::NoProtection => {
                "cli.candidates-file.protect-candidates-candidates-key-scanner-s-age1-key"
            }
            Self::NoFile => "cli.candidates-file.give-candidates-file-save-candidates",
            Self::NoPassphrase => {
                "cli.candidates-file.give-passphrase-candidates-candidates-passphrase-file"
            }
        }
    }
}

/// The checks of the options of a list, which read no key and no passphrase, before its file is made:
/// one protection beside --candidates-file, unless the private screen asks for a passphrase.
pub(crate) fn check(parsed: &Parsed) -> Result<(), Stop> {
    let protections = CANDIDATE_PROTECTION_OPTIONS
        .iter()
        .filter(|key| parsed.contains_key(**key))
        .count();
    let refusal = match (value(parsed, "candidates-file"), protections) {
        (None, 1..) => CandidatesError::NoFile,
        (Some(_), 0) if !is_on(parsed, "ask-secrets") => CandidatesError::NoProtection,
        (Some(_), 2..) => CandidatesError::OneProtection,
        _ => return Ok(()),
    };
    Err(refusal.into())
}

/// The protection chosen with the options, checked; none when, on the private screen, a passphrase is asked
/// later.
fn protection_of(parsed: &Parsed, gate: &mut Gate) -> Result<Option<Protection>, Stop> {
    if let Some(key) = value(parsed, "candidates-key") {
        gate.ready()?;
        return Ok(Some(Protection::key(key)?));
    }
    if let Some(path) = value(parsed, "candidates-key-file") {
        gate.ready()?;
        let text = read_input_path(Path::new(path), "The Scanner's key file", PATH_LIMIT, false)?;
        return Ok(Some(Protection::key(&text)?));
    }
    if let Some(path) = value(parsed, "candidates-passphrase-file") {
        gate.ready()?;
        let text = read_input_path(Path::new(path), "The passphrase file", PATH_LIMIT, false)?;
        return Ok(Some(Protection::passphrase(&text)?));
    }
    Ok(is_on(parsed, "plaintext-candidates").then_some(Protection::None))
}

/// The answer, with `value`, that stops after a search that found more candidates than a list
/// holds: the list is not saved.
pub(crate) fn stop_without_list_answer<T>(value: T) -> Choice<T> {
    Choice::noted("Stop", "no list is saved", value)
}

/// How a list is to be encrypted.
#[derive(Clone, Copy)]
enum ListProtection {
    Key,
    Passphrase,
}

/// Asks where a candidate list goes, a file checked at once, and how it is encrypted: to the
/// Scanner's key, checked at once, or with a passphrase, which the command asks on its private
/// screen. The answers as the options of the command; none when the person goes back with Escape.
pub(crate) fn ask_candidate_list() -> Result<Option<Vec<String>>, Stop> {
    // The folder was chosen before the words, its new folder granted by the isolation.
    forget_names();
    let Some(path) = output_file("candidates.age")? else {
        return Ok(None);
    };
    let asked = ListQuestion {
        question: "How should the list be encrypted?",
        label: "Protect",
        quit: "goes back",
        explanation: None,
    };
    let choices = [
        Choice::noted(
            "The Scanner's key",
            "paste the age1 key the Scanner shows",
            ListProtection::Key,
        ),
        Choice::noted(
            "A passphrase",
            "asked next; for a list made in advance",
            ListProtection::Passphrase,
        ),
    ];
    let protection = match choose(&asked, None, &choices)? {
        Chosen::One(protection) => protection,
        Chosen::Back => return Ok(None),
        Chosen::Cancelled => return Err(Stop::Cancelled),
    };
    let mut options = vec!["--candidates-file".to_owned(), path];
    if matches!(protection, ListProtection::Key) {
        let how = LineQuestion {
            what: Some("the age1 key that the Scanner shows"),
            limit: PATH_LIMIT,
            ..LineQuestion::default()
        };
        let parse = |text: &str| Recipient::parse(text).map(|_| text.to_owned());
        match ask_line(option_label("candidates-key"), "Key", how, parse)? {
            Chosen::One(key) => options.extend(["--candidates-key".to_owned(), key]),
            Chosen::Back => return Ok(None),
            Chosen::Cancelled => return Err(Stop::Cancelled),
        }
    }
    Ok(Some(options))
}

/// The passphrase for a list, asked twice on the private screen until both agree.
fn ask_list_passphrase(gate: &mut Gate) -> Result<Protection, Stop> {
    if !on_private_screen() {
        return Err(CandidatesError::NoPassphrase.into());
    }
    gate.ready()?;
    let limit = PATH_LIMIT;
    let first_what = format!("a passphrase of at least {MIN_LIST_PASSPHRASE_LENGTH} characters");
    let first_ask = secret_ask(
        &format!("Enter the {LIST_PASSPHRASE_ROLE}:"),
        &first_what,
        limit,
    );
    let again_ask = secret_ask(
        &format!("Repeat the {LIST_PASSPHRASE_ROLE}:"),
        "the same passphrase again",
        limit,
    );
    loop {
        let first: SecretText = secret_until(&first_ask, parse_list_passphrase)?;
        let again: SecretText = secret_until(&again_ask, |answer: &str| {
            Ok::<_, EncryptionError>(SecretText::copy_of("a list's passphrase", answer))
        })?;
        if mnemocode::secret::equal_bytes(first.as_str().as_bytes(), again.as_str().as_bytes()) {
            return Ok(Protection::Passphrase(first));
        }
        // Either of the two may be the mistyped one, so both are asked again.
        notice(
            "The two passphrases differ: type both again.",
            NoticeKind::Warning,
        );
    }
}

/// The candidate list to save: where it goes and how it is protected, settled before any secret is
/// asked, and written once a search found its phrases. The protection may be asked later, once, on
/// the private screen, and every save then uses the same writer, which owns the list itself.
#[derive(Debug)]
pub(crate) struct CandidatesFile {
    /// The options of the command, whose other outputs another name is checked against.
    parsed: Parsed,
    path: String,
    protection: Option<Protection>,
    writer: Option<Writer>,
    gate: Gate,
}

impl CandidatesFile {
    /// The candidates file given, and its protection, checked before any secret is asked.
    pub(crate) fn of(parsed: &Parsed) -> Result<Option<Self>, Stop> {
        check(parsed)?;
        let Some(path) = value(parsed, "candidates-file") else {
            return Ok(None);
        };
        // A file that the outputs reserved before the secret was checked then and is this command's
        // own (lib.rs), where the isolation may no longer let its folder be looked at for
        // writing; any other must be new.
        if !os::is_reserved(&resolved(path)) {
            check_new_file(path, false)?;
        }
        let mut gate = Gate::new();
        let protection = protection_of(parsed, &mut gate)?;
        Ok(Some(Self {
            parsed: parsed.clone(),
            path: path.to_owned(),
            protection,
            writer: None,
            gate,
        }))
    }

    /// Refuses, before any question, a BIP39 passphrase that a list could not hold: otherwise this
    /// would show only after the secrets were typed.
    pub(crate) fn check_listable(passphrase: &str) -> Result<(), ListError> {
        check_list_passphrase(passphrase)
    }

    /// Settles what the list needs before a search can take long: the passphrase, asked twice on
    /// the private screen when no file gave it, and the BIP39 passphrase that the list would hold.
    /// A short passphrase, or two that differ, is asked again without a limit, so that it does not
    /// lose a finished search; only Ctrl+C leaves.
    pub(crate) fn prepare(&mut self, passphrase: &str) -> Result<(), Stop> {
        if self
            .writer
            .as_ref()
            .is_some_and(|writer| writer.uses_passphrase(passphrase))
        {
            return Ok(());
        }
        Self::check_listable(passphrase)?;
        self.writer = Some(match self.writer.take() {
            Some(writer) => writer.with_passphrase(passphrase)?,
            None => {
                let protection = match self.protection.take() {
                    Some(protection) => protection,
                    None => ask_list_passphrase(&mut self.gate)?,
                };
                Writer::new(protection, passphrase)?
            }
        });
        Ok(())
    }

    /// For a list that is not saved after all, such as one of more candidates than a list holds:
    /// says so, and the numbered name it was given is not reported.
    pub(crate) fn discard(&self) {
        discard_renamed(&self.path);
        lasting_warning("No list was saved; no file was written.");
    }

    /// After a search that found no candidate: nothing is saved, which is said.
    pub(crate) fn save_nothing(&self) {
        discard_renamed(&self.path);
        lasting_warning(NO_CANDIDATE_TO_SAVE);
    }

    /// Saves `phrases`, English BIP39 phrases in their order, with `passphrase` for all.
    pub(crate) fn save_phrases(
        &mut self,
        phrases: &PhraseList,
        passphrase: &str,
    ) -> Result<(), Stop> {
        self.written(passphrase, |writer, gate| {
            writer.write_list(phrases, gate, &mut SystemRandom)
        })
    }

    /// Saves the BIP39 `entropies` of the candidates, each `length` bytes.
    pub(crate) fn save_entropies(
        &mut self,
        entropies: SecretBytes,
        length: usize,
        passphrase: &str,
    ) -> Result<(), Stop> {
        self.written(passphrase, |writer, gate| {
            writer.write(entropies, length, gate, &mut SystemRandom)
        })
    }

    /// Saves what `write` makes with the writer that `passphrase` needs, where a list is saved.
    fn written(
        &mut self,
        passphrase: &str,
        write: impl FnOnce(&Writer, &mut Gate) -> Result<ListOutcome, WriteError>,
    ) -> Result<(), Stop> {
        self.prepare(passphrase)?;
        let Some(writer) = &self.writer else {
            return Ok(());
        };
        let outcome = write(writer, &mut self.gate)?;
        self.save(outcome)
    }

    /// Saves what the writer made.
    fn save(&mut self, outcome: ListOutcome) -> Result<(), Stop> {
        let list = match outcome {
            ListOutcome::Empty => {
                self.save_nothing();
                return Ok(());
            }
            // The searches refuse a list before this; here only a fault of MnemoCode would be.
            ListOutcome::Full => {
                return Err(ListError::TooManyForList(NARROW_ANY_SEARCH.to_owned()).into());
            }
            ListOutcome::List(list) => list,
        };
        // A save that fails on the private screen is offered again, under another name, or skipped,
        // and the candidates stay on the screen.
        let saved_at = save_output(
            &mut self.parsed,
            "candidates-file",
            ResultName::one("The candidate list"),
            |path| os::publish_new_file(&super::resolved(path), &list.bytes),
        )?;
        let Some(path) = saved_at else {
            return Ok(());
        };
        saved(&format!(
            "Saved {}, {}: {} (record N is candidate N).",
            counted(list.records as u64, "candidate phrase"),
            list.description,
            shown_path(&path)
        ));
        lasting_warning(if list.encrypted {
            "Delete the file once the wallet is found."
        } else {
            "This file holds real seed phrases without encryption: keep it offline, and delete it once the wallet is found."
        });
        Ok(())
    }
}
