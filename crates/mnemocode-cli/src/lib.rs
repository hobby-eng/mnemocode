//! The `mnemocode` program: the command line and the start menu over the libraries; process
//! protections, terminal and files live in `os` (ARCHITECTURE.md §5). Its executable runs [`main`].
//!
//! Order of a run: inherited descriptors closed first; outputs checked and their folders made, then
//! the isolation with its memory cap, before the seed phrase is asked.

mod args;
mod commands;
#[cfg(fuzzing)]
#[doc(hidden)]
pub mod fuzzing;
mod gate;
mod input;
mod menu;
mod os;
mod output;
mod terminal;

use std::process::ExitCode;

use crate::commands::{Run, VERSION, help, self_test};
use crate::gate::{SCREEN_NOT_LEFT, SCREEN_STILL_PRIVATE, Stop};
use crate::os::{Environment, Protection};

/// Every block the program frees is wiped first, the copies dependencies make of a secret included.
#[global_allocator]
static ALLOCATOR: mnemocode::secret::ZeroingAllocator = mnemocode::secret::ZeroingAllocator;

/// The flags that ask for the version.
const VERSION_FLAGS: [&str; 2] = ["-V", "--version"];

/// A command name that names no command.
#[derive(Debug)]
struct NoSuchCommand;

impl std::fmt::Display for NoSuchCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("There is no such command. Run mnemocode --help to see the commands.")
    }
}

impl std::error::Error for NoSuchCommand {}

impl mnemocode::refusal::Refusal for NoSuchCommand {
    fn code(&self) -> &'static str {
        "cli.command-line.there-no-command-run-mnemocode-help-see-commands"
    }
}

/// Why a terminal that says TERM=dumb gets the help instead of the menu.
const TOO_DUMB_FOR_THE_MENU: &str =
    "The menu needs a terminal that can clear its screen; this one says TERM=dumb.";

/// The flags that ask for help.
const HELP_FLAGS: [&str; 2] = ["-h", "--help"];

/// The refusals of `help`.
#[derive(Debug)]
enum HelpError {
    OneName,
    NoSuchName(String),
}

impl std::fmt::Display for HelpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OneName => f.write_str("The help command takes one command or topic name."),
            Self::NoSuchName(names) => {
                write!(
                    f,
                    "There is no such command or topic. Choose one of: {names}."
                )
            }
        }
    }
}

impl std::error::Error for HelpError {}

impl mnemocode::refusal::Refusal for HelpError {
    fn code(&self) -> &'static str {
        match self {
            Self::OneName => "cli.command-line.help-command-takes-one-command-topic-name",
            Self::NoSuchName(_) => "cli.command-line.there-no-command-topic-choose-one",
        }
    }
}

/// Extra arguments after `version`.
#[derive(Debug)]
struct VersionArguments;

impl std::fmt::Display for VersionArguments {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("The version command does not accept additional arguments.")
    }
}

impl std::error::Error for VersionArguments {}

impl mnemocode::refusal::Refusal for VersionArguments {
    fn code(&self) -> &'static str {
        "cli.command-line.version-command-does-not-accept-additional-arguments"
    }
}

/// Runs one command line, the arguments after `mnemocode`.
fn run_command_line(argv: &[String], protection: &mut Protection) -> Result<(), Stop> {
    args::assert_safe_material_argv(argv)?;
    let Some((command, rest)) = argv.split_first() else {
        // Started at a terminal, as by a double-click, MnemoCode shows its menu; a script or a pipe
        // gets the help. A terminal that says TERM=dumb cannot draw the menu.
        if terminal::terminal_available() {
            return menu::run(protection);
        }
        if terminal::terminals_attached() {
            terminal::hint(TOO_DUMB_FOR_THE_MENU);
        }
        help::print_usage();
        return Ok(());
    };
    let is_help = |argument: &str| HELP_FLAGS.contains(&argument);
    if is_help(command) {
        help::print_usage();
        return Ok(());
    }
    if command == "help" {
        if rest.len() > 1 {
            return Err(HelpError::OneName.into());
        }
        let Some(name) = rest.first() else {
            help::print_usage();
            return Ok(());
        };
        // `help --help` is the help of help.
        let name = if is_help(name) { "help" } else { name.as_str() };
        if !help::print_named_help(name) {
            return Err(HelpError::NoSuchName(help::help_names()).into());
        }
        return Ok(());
    }
    if VERSION_FLAGS.contains(&command.as_str()) || command == "version" {
        // `version --help`, as `-V --help`: the help of version.
        if let [only] = rest
            && is_help(only)
        {
            help::print_named_help("version");
            return Ok(());
        }
        if !rest.is_empty() {
            return Err(VersionArguments.into());
        }
        terminal::result_line(&format!("mnemocode {VERSION}"));
        return Ok(());
    }
    let page = help::page_of(command).ok_or(NoSuchCommand)?;
    // Help still accepts half-typed non-secret options; forbidden material flags are refused first.
    if rest.iter().any(|argument| is_help(argument)) {
        let detailed = rest.iter().any(|argument| argument == "--help");
        help::print_command_help(command, page, detailed);
        return Ok(());
    }
    let command = commands::named(command).ok_or(NoSuchCommand)?;
    let mut parsed = args::parse_arguments(rest)?;
    commands::check_options(command, &parsed)?;
    // The self-test isolates itself after its rows, which write in the temporary folder.
    if let Run::SelfTest(run) = command.run {
        return run(protection);
    }
    if command.name != "qr-hide" {
        commands::hidden_qr::validate(&parsed)?;
    }
    // A refusal that the start recorded, as for a copy without the hardened runtime on macOS,
    // stops a secret command before anything is made for its outputs, the folders that the
    // check of the outputs makes above them included.
    if command.secret
        && let Some(reason) = protection.refusal()
    {
        return Err(gate::Unprotected(reason).into());
    }
    // The known answers before anything is made for the outputs, the folders above them
    // included: a damaged build stops at once.
    self_test::assert_core()?;
    // Before the seed phrase is read: the outputs checked, each file reserved and each folder made,
    // the rest given up. A command whose answers name its outputs rules its writes once they are
    // answered.
    let checked = output::checked_outputs(&mut parsed)?;
    let answers_name_folders = command.asks_outputs.is_some_and(|asks| asks(&parsed));
    let mut needs = if command.secret && !answers_name_folders {
        // The command's own options first, so that a mistyped one leaves no file behind.
        if let Some(check) = command.check {
            check(&parsed)?;
        }
        let shares =
            matches!(command.name, "sskr-split" | "sskr-export") || args::is_on(&parsed, "sskr");
        output::make_outputs(&parsed, checked, shares)?
    } else {
        // Nothing secret is read, or the answers name the outputs later: as before.
        output::parents_of(checked)
    };
    needs.answers_name_folders = answers_name_folders;
    // The isolation is for the process that handles a secret; the others save into the folders they
    // name as before.
    if command.secret {
        protection.restrict(&needs);
    }
    let body = |protection: &mut Protection| match command.run {
        Run::Options(run) => run(&parsed),
        Run::Ruling(run) => run(&parsed, protection),
        Run::SelfTest(run) => run(protection),
    };
    if command.secret {
        return gate::run_secret(protection, &parsed, command.title, true, body);
    }
    body(protection)?;
    output::report_renamed();
    Ok(())
}

/// Runs the program: the command line of the process, or the menu without one, or the command of
/// the parent that started this process as its worker; its exit status.
pub fn main() -> ExitCode {
    // Where a panic aborts, the private screen is left before its message (os::signals).
    os::leave_screen_on_panic();
    // A worker that its parent started for a secret command: it runs the parent's command line,
    // every call of the os module made to the parent, and ends with it.
    if os::serve_as_worker(worker_main) {
        return ExitCode::SUCCESS;
    }
    // It installs the signal handlers too, and refuses every secret where one is not taken.
    let mut protection = Protection::start();
    terminal::init(Environment::read());
    let argv = match arguments().and_then(|argv| start_folder_is_text().map(|()| argv)) {
        Ok(argv) => argv,
        Err(refusal) => {
            terminal::failure(&refusal);
            os::restore();
            os::cleanup_done();
            return ExitCode::from(1);
        }
    };
    if os::wants_worker() && reads_secret(&argv) {
        // A damaged build stops here, before a worker starts from the same file.
        if let Err(stop) = self_test::assert_core() {
            if let Stop::Refused(refusal) | Stop::Unreadable(refusal) = stop {
                terminal::failure(&refusal.to_string());
            }
            os::restore();
            os::cleanup_done();
            return ExitCode::from(1);
        }
        return ExitCode::from(in_worker(&mut protection));
    }
    // The first program of a session on macOS keeps its terminal: a command runs in a copy of it,
    // as each command of the menu does.
    if os::leads_session() && !argv.is_empty() {
        return ExitCode::from(in_own_process(&argv));
    }
    ExitCode::from(run(&argv, &mut protection))
}

/// Runs the command line `argv` in a copy of this program, which can give up the terminal that the
/// first program of a session keeps (os/macos.rs); its exit status. The signals of the keys reach
/// both, and a signal that ends this process is passed on to the copy. As the menu runs its
/// commands, the terminal's modes come back after the copy, and a copy that a signal ended leaves
/// no private screen behind.
fn in_own_process(argv: &[String]) -> u8 {
    let ended = os::without_echo(|| {
        os::drop_typed_ahead();
        let ended = os::run_own_command();
        os::drop_typed_ahead();
        ended
    });
    match ended {
        Ok(end) if !end.stopped() => u8::try_from(end.code).unwrap_or(1),
        // A signal that ends this process went on to the copy, which cleaned up and ended, or
        // killed it before it set its handlers, which ends it as the signal asked.
        Ok(end) if !end.killed && os::pending_signal().is_some() => {
            u8::try_from(end.code).unwrap_or(1)
        }
        Ok(end) if end.ending_signal().is_some() => u8::try_from(end.code).unwrap_or(1),
        Ok(end) => {
            if end.killed && reads_secret(argv) && terminal::terminal_available() {
                terminal::error_raw(terminal::LEAVE_COMMAND_SCREEN);
            }
            terminal::failure(&format!(
                "The command stopped unexpectedly ({}).",
                end.reason()
            ));
            u8::try_from(end.code).unwrap_or(1)
        }
        Err(error) => {
            terminal::failure(&format!(
                "The command could not be started ({}).",
                os::start_failure(&error)
            ));
            1
        }
    }
}

/// The command line of the worker: the parent's, with its environment and its protection.
fn worker_main() -> u8 {
    let mut protection = Protection::start();
    terminal::init(Environment::read());
    match arguments() {
        Ok(argv) => run(&argv, &mut protection),
        Err(refusal) => {
            terminal::failure(&refusal);
            1
        }
    }
}

/// Refused where the path of the folder MnemoCode started in is no Unicode text: every answer and
/// path below it is text, which a lossy copy of that path would turn into another folder.
fn start_folder_is_text() -> Result<(), String> {
    let folder = terminal::environment().current.as_deref();
    if folder.is_some_and(|folder| folder.to_str().is_none()) {
        return Err("The path of the folder MnemoCode was started in is not Unicode text: start it from another folder.".to_owned());
    }
    Ok(())
}

/// The arguments after the program's name, as text; refused by its place, never by its bytes,
/// where one is no Unicode text, which a lossy reading would turn into another name (AUD-013).
fn arguments() -> Result<Vec<String>, String> {
    os::arguments()
        .into_iter()
        .enumerate()
        .map(|(place, argument)| {
            argument.into_string().map_err(|_| {
                format!(
                    "Argument {} is not Unicode text: MnemoCode takes its options and the names of files and folders as text. Rename the file or folder, or give another name.",
                    place + 1
                )
            })
        })
        .collect()
}

/// Whether `argv` runs a command that reads a secret, not its help.
fn reads_secret(argv: &[String]) -> bool {
    let Some((name, rest)) = argv.split_first() else {
        return false;
    };
    commands::named(name).is_some_and(|command| command.secret)
        && !rest
            .iter()
            .any(|argument| HELP_FLAGS.contains(&argument.as_str()))
}

/// The exit status of a worker whose command panicked (relay/worker.rs).
const PANICKED: u8 = 101;

/// Runs the command line in a worker; the exit status. The worker shows its own messages; this
/// process says only why a worker did not start or stopped, and what stayed.
fn in_worker(protection: &mut Protection) -> u8 {
    let end = os::run_in_worker(protection);
    // A private screen the worker left, whose leave the terminal refused, is still marked: tried
    // once more, before the messages, as run() does; refused again, it is said here: the worker's
    // own message of the refused leave never reaches the terminal, as the relay passes nothing more
    // of its after a write the terminal refused (relay/host.rs).
    let restored = os::leave_private_screen_at_end();
    let mut status = match end {
        // What stayed of what was made is removed and named here too, whatever the worker did.
        os::WorkerEnd::Exited {
            status,
            left,
            unused,
        } => {
            if status == PANICKED {
                terminal::failure(
                    "The process that did the work stopped on a defect of the program. Please report it.",
                );
            }
            report_left(left, unused);
            status
        }
        os::WorkerEnd::Cancelled { left, unused } => {
            let signal = os::pending_signal();
            if signal.is_none_or(os::Signal::is_cancel) {
                terminal::cancelled();
            }
            report_left(left, unused);
            signal.map_or(130, os::Signal::exit_status)
        }
        os::WorkerEnd::NotStarted(reason) => {
            terminal::failure(&reason);
            1
        }
        os::WorkerEnd::Stopped {
            reason,
            left,
            unused,
        } => {
            terminal::failure(&format!(
                "The process that did the work stopped before it was done ({}).",
                terminal::printable(&reason)
            ));
            report_left(left, unused);
            1
        }
    };
    if !restored {
        terminal::failure(SCREEN_STILL_PRIVATE);
        if status == 0 {
            status = 1;
        }
    }
    // The console is given back here only, after every message (relay/host.rs leaves it).
    os::restore();
    os::cleanup_done();
    status
}

/// Runs the command line `argv`; the exit status, once its messages are shown.
fn run(argv: &[String], protection: &mut Protection) -> u8 {
    // An ending signal that arrived during the command ends it so, whatever it returned: a read
    // it interrupted reports nothing of its own.
    let ended = match (run_command_line(argv, protection), os::pending_signal()) {
        (Err(Stop::Signal(signal)), _) | (_, Some(signal)) => Err(Stop::Signal(signal)),
        (ended, None) => ended,
    };
    // A private screen whose leave the terminal refused is still marked: tried once more, before
    // the messages. Refused again, it is said after the command's own message, unless that
    // message already said it.
    let restored = os::leave_private_screen_at_end();
    let told = matches!(&ended, Err(Stop::Refused(refusal)) if refusal.code() == SCREEN_NOT_LEFT);
    let left = os::remove_left();
    let unused = os::remove_unused();
    let mut status = match ended {
        Ok(()) => 0,
        Err(Stop::Refused(refusal) | Stop::Unreadable(refusal)) => {
            terminal::failure(&refusal.to_string());
            1
        }
        // Shift+Tab at the first question of a command of the menu: its question comes again.
        Err(Stop::Cancelled) if terminal::take_step_back() => terminal::BACK_STATUS,
        Err(Stop::Cancelled) => {
            terminal::cancelled();
            130
        }
        Err(Stop::Signal(signal)) => {
            if signal.is_cancel() {
                terminal::cancelled();
            }
            signal.exit_status()
        }
    };
    // A result that standard output did not take ends a command that would have succeeded. A
    // closed pipe, such as `| head`, is the reader's choice: the command ends as done.
    if let (0, Some(error)) = (status, terminal::output_failure())
        && error.kind() != std::io::ErrorKind::BrokenPipe
    {
        terminal::failure(&output::OutputError::ResultNotWritten(error.to_string()).to_string());
        status = 1;
    }
    if !restored {
        if !told {
            terminal::failure(SCREEN_STILL_PRIVATE);
        }
        if status == 0 {
            status = 1;
        }
    }
    report_left(left, unused);
    os::restore();
    os::cleanup_done();
    status
}

/// What is said of something made for the results that could not be told the one made.
const UNCHECKED: &str =
    "could not be checked and was left as it is: look at it and delete it if it is the one made";

/// Names the staging folders that could not be removed, and what was made before the seed phrase
/// and stayed.
fn report_left(left: Vec<std::path::PathBuf>, unused: Vec<os::LeftPrepared>) {
    for folder in left {
        terminal::notice(
            &format!(
                "A private temporary folder, which may hold a copy of the export, could not be removed: {}. Delete it.",
                terminal::printable(&folder.to_string_lossy())
            ),
            terminal::NoticeKind::Warning,
        );
    }
    // What was made before the seed phrase and stayed unused, kept by the rules on writes.
    for left in unused {
        let (what, path, end) = match &left {
            os::LeftPrepared::EmptyFile(path) => ("The empty file", path, "could not be removed"),
            os::LeftPrepared::EmptyFolder(path) => {
                ("The empty folder", path, "could not be removed")
            }
            os::LeftPrepared::PartlyFilled(path) => {
                ("The folder", path, "holds part of a save that failed")
            }
            os::LeftPrepared::Unchecked(path) => ("The folder", path, UNCHECKED),
            os::LeftPrepared::UncheckedFile(path) => ("The file", path, UNCHECKED),
        };
        // Each but an unchecked one is the program's own, to be deleted.
        let advice = if matches!(
            left,
            os::LeftPrepared::Unchecked(_) | os::LeftPrepared::UncheckedFile(_)
        ) {
            ""
        } else {
            ": delete it"
        };
        terminal::notice(
            &format!(
                "{what} {}, made for the files before the seed phrase was read, {end}{advice}.",
                terminal::printable(&path.to_string_lossy())
            ),
            terminal::NoticeKind::Warning,
        );
    }
}
