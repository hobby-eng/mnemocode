//! The protections of a process that handles secrets (protections.md). secret-protection-core's
//! isolation is the main one, at its strongest: core dumps, other programs reading the memory,
//! sockets, file changes and the rest. MnemoCode adds only what that crate does not do:
//!
//! - [`Protection::start`], first in `main`: descriptors inherited from the launcher closed, and
//!   on macOS the controlling terminal given up;
//! - [`Protection::restrict`], or [`Protection::rule_writes`] where the answers name the folders:
//!   the isolation, entered once before any secret, with the memory cap, granting only the new
//!   folders made for the outputs. Every protection the system can give is required, and nothing may be open but the
//!   program's own descriptors; otherwise no secret is asked or read. Just before it, the system is
//!   asked for a hold against going to sleep, so that hibernation writes no image of its memory to
//!   a disk; on Linux a Ctrl+C that comes as a signal can end it before the command cleaned up.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use secret_protection_core as spc;
use spc::{Isolation, OpenChannels, Options, Outcome};

// A worker's protection is its parent's, which holds the console and the files (relay.rs).
use super::relay::{in_parent, parent, remote};

/// What a command needs beyond reading: the new folders it saves into, made before the seed phrase
/// is read (os::prepared). Empty for a command that saves nothing or saves only reserved files.
#[derive(Clone, Debug, Default)]
pub(crate) struct Needs {
    /// The folders beneath which the command writes, resolved.
    pub(crate) folders: Vec<PathBuf>,
    /// Whether the answers on its private screen name the folders: the isolation waits for them.
    pub(crate) answers_name_folders: bool,
}

/// What protects a worker's parent, as the worker shows it (relay.rs): the texts of its report and
/// whether its isolation was entered.
#[derive(Clone, Debug, Default)]
pub(crate) struct View {
    pub(crate) refused: Option<String>,
    pub(crate) summary: String,
    pub(crate) report: String,
    pub(crate) start_report: String,
    pub(crate) isolation_report: String,
    pub(crate) entered: bool,
}

/// The folders beneath which the isolation lets this process write, once it is entered.
static RULED: Mutex<Option<Vec<PathBuf>>> = Mutex::new(None);

/// Whether the isolation was entered and held: until then no secret may be read.
static ISOLATED: AtomicBool = AtomicBool::new(false);

/// Whether this process reads only the public test data of the self-test, which takes no secret.
static PUBLIC_ONLY: AtomicBool = AtomicBool::new(false);

/// Marks this process as the self-test's: its rows read public test data through the readers of
/// secrets before it isolates itself, which it does last, to report the isolation.
pub(crate) fn public_test_data_only() {
    PUBLIC_ONLY.store(true, Ordering::SeqCst);
}

/// Whether a secret may be read now: only once the isolation holds. Every reader of a secret asks,
/// so that a way to a secret that comes before the isolation stops instead of reading it. Unit
/// tests and the self-test read public data only.
pub(crate) fn may_read_secret() -> bool {
    cfg!(test) || ISOLATED.load(Ordering::SeqCst) || PUBLIC_ONLY.load(Ordering::SeqCst)
}

/// The folders that the isolation leaves open to writing; none before it is entered.
pub(crate) fn ruled_folders() -> Option<Vec<PathBuf>> {
    in_parent!(parent::ruled_folders());
    RULED.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// What protects this process, as read back: what holds, what the system did not give and why,
/// and the isolation once entered.
#[derive(Debug)]
pub(crate) struct Protection {
    held: Vec<String>,
    reasons: Vec<String>,
    /// The isolation, once entered.
    isolation: Option<Isolation>,
    /// Whether it granted folders for writing.
    granted: bool,
    /// Why no secret may be asked or read: a step of the start that failed, what the isolation could
    /// not confirm, or what was left open.
    refused: Option<String>,
    /// Why this process may ask no secret of its own while a copy of it may: on macOS, the first
    /// program of a session, which keeps its terminal.
    refused_as_leader: Option<String>,
    /// The isolation of the worker that runs the command, in its parent (relay.rs).
    worker: Option<Isolation>,
    /// The descriptors of the channel to that worker, which the strict check expects.
    worker_descriptors: Vec<i32>,
    /// What was open on Windows at the start of this process or, for a command with a worker, once
    /// the worker started: Windows opens handles in every process and shares writable memory with
    /// it, and the start of a worker opens more. Elsewhere nothing is open at the start.
    at_start: Option<OpenChannels>,
    /// The descriptor of the private screen's terminal, opened before the isolation.
    screen: Option<i32>,
    /// The hold that keeps the system from going to sleep while this process may hold a secret.
    awake: Option<spc::KeepAwake>,
    /// In a worker, what protects its parent, which holds the console and the files.
    parent: Option<View>,
}

impl Protection {
    /// A record of nothing applied, held or refused yet.
    fn empty() -> Self {
        Self {
            held: Vec::new(),
            reasons: Vec::new(),
            isolation: None,
            granted: false,
            refused: None,
            refused_as_leader: None,
            worker: None,
            worker_descriptors: Vec::new(),
            at_start: None,
            screen: None,
            awake: None,
            parent: None,
        }
    }

    /// Applies what does not depend on the command, inherited descriptors first: called by `main`
    /// before it reads its options or starts any thread.
    pub(crate) fn start() -> Self {
        let mut protection = Self::empty();
        // A worker's start was its parent's, and secret-protection-core isolated it already.
        if remote() {
            protection.adopt(parent::protection());
            return protection;
        }
        super::inherited::close(&mut protection);
        // Before the terminal is given up on macOS, by which it may have to be opened.
        protection.screen = super::screen::prepare_screen();
        #[cfg(target_os = "macos")]
        super::macos::start(&mut protection);
        // Without them an ending signal leaves the private screen, the terminal's settings and the
        // files made behind: no secret is asked.
        if !super::signals::handle_signals() {
            protection.refuse(
                "MnemoCode stops before any secret: the system did not take its handlers of \
                 Ctrl+C and of the signals that end it, which clear the screen and clean up."
                    .to_owned(),
            );
        }
        // After the handlers, for which Windows loads user32 and opens its themes.
        protection.at_start = open_at_start();
        protection
    }

    /// Enters the isolation once `needs` is known, before any secret; where the answers name the
    /// folders, [`Protection::rule_writes`] enters it once they are answered.
    pub(crate) fn restrict(&mut self, needs: &Needs) {
        if remote() {
            return self.adopt(parent::restrict(needs.clone()));
        }
        if !needs.answers_name_folders {
            self.isolate(&needs.folders);
        }
    }

    /// Enters the isolation once a command's answers named its folders: the first call only, as
    /// an isolation can only narrow an earlier one.
    pub(crate) fn rule_writes(&mut self, folders: &[PathBuf]) {
        if remote() {
            return self.adopt(parent::rule_writes(folders.to_vec()));
        }
        self.isolate(folders);
    }

    /// In a worker, takes what protects the parent: a secret may be read once the parent's
    /// isolation held, as the parent sees what is typed and saved.
    fn adopt(&mut self, view: View) {
        ISOLATED.store(view.entered && view.refused.is_none(), Ordering::SeqCst);
        self.parent = Some(view);
    }

    /// Whether the isolation was entered and held: nothing it needed was refused (AUD-023-SEC001).
    pub(crate) fn isolation_held(&self) -> bool {
        self.entered() && self.refused.is_none()
    }

    /// Whether the isolation was entered, whether it held or not.
    pub(crate) fn entered(&self) -> bool {
        self.parent
            .as_ref()
            .map_or(self.isolation.is_some(), |parent| parent.entered)
    }

    /// On Windows, checks what came since the start of this process before a worker starts, whose
    /// start opens more: [`Protection::worker_started`] then takes the list anew.
    pub(super) fn before_worker(&mut self) {
        if cfg!(windows) && self.refused.is_none() {
            self.check_channels();
        }
    }

    /// Records the isolation of the worker that runs this process's command, and the descriptors
    /// of its channel.
    pub(super) fn worker_started(&mut self, isolation: Isolation, descriptors: Vec<i32>) {
        self.worker = Some(isolation);
        self.worker_descriptors = descriptors;
        // Anew: the start of a worker opened more in this process.
        self.at_start = open_at_start();
    }

    /// What protects this process, for its worker to show.
    pub(crate) fn view(&self) -> View {
        View {
            refused: self.refusal(),
            summary: self.summary(),
            report: self.report(),
            start_report: self.start_report(),
            isolation_report: self.isolation_report(),
            entered: self.entered(),
        }
    }

    /// The isolation, granting `folders`, each made before by os::prepared; then the strict check
    /// of what it confirmed and of what is open.
    fn isolate(&mut self, folders: &[PathBuf]) {
        if self.isolation.is_some() {
            return;
        }
        // Read from /proc and /sys, which the isolation may refuse.
        super::swap::read_before_isolation();
        if spc::swap_forbidden() {
            self.hold("no swap");
        }
        // Before the isolation, which refuses the program that holds it on Linux.
        self.keep_awake();
        let required = own_required(!folders.is_empty());
        // With a worker, which only the tests start on Unix, another thread is there:
        // secret-protection-core's waiter of the worker. The layer and the filter go onto every
        // thread where the kernel can (Landlock's TSYNC), and the check counts the calling thread
        // alone: weaker than the process-wide check of a release, so the tests' worker path proves
        // the relay, not the Linux isolation, which the tests in one process prove.
        let checked = if self.worker.is_some() {
            super::prepared::with_folders(folders, enter_beside_worker).require(&required)
        } else {
            check(super::prepared::with_folders(folders, enter), &required)
        };
        let isolation = match checked {
            Ok(isolation) => isolation,
            Err(missing) => {
                self.refused = Some(isolation_refusal(&missing.missing, &missing.isolation));
                missing.isolation
            }
        };
        if self.refused.is_none() && cfg!(windows) {
            self.refused = windows_refusal(&isolation);
        }
        if self.refused.is_none() {
            self.check_channels();
        }
        ISOLATED.store(self.refused.is_none(), Ordering::SeqCst);
        *RULED.lock().unwrap_or_else(PoisonError::into_inner) = Some(folders.to_vec());
        self.granted = !folders.is_empty();
        self.isolation = Some(isolation);
    }

    /// Refuses the secret when something but the program's own descriptors is open after the
    /// isolation: a connection or a file opened before it would still carry what is written to it.
    /// Its own are what was made for the outputs, the channel to its worker, the private screen's
    /// terminal, what standard input is read through and the hold of sleep. Windows may leave a
    /// kind untold, as of a pipe another program reads meanwhile: where nothing else is open, the
    /// report says so and the command goes on.
    fn check_channels(&mut self) {
        let open = match spc::open_channels() {
            Ok(open) => open,
            Err(error) if error.kind() == io::ErrorKind::Unsupported => return,
            Err(error) => {
                self.refused = Some(format!(
                    "MnemoCode stops before any secret: it could not see what is open ({error})."
                ));
                return;
            }
        };
        let mut expected = vec![0, 1, 2];
        expected.extend(super::prepared::held_channels());
        expected.extend_from_slice(&self.worker_descriptors);
        expected.extend(self.screen);
        expected.extend(super::screen::screen_channel());
        expected.extend(super::console::input_channel());
        expected.extend(self.awake.as_ref().and_then(spc::KeepAwake::channel));
        let checked = match &self.at_start {
            Some(start) => open.only_since(start, &expected),
            None => open.only(&expected),
        };
        let Err(unexpected) = checked else {
            return;
        };
        let others = unexpected.channels.len() + unexpected.shared_mappings.len();
        if cfg!(windows) && others == 0 {
            self.lack("Windows did not tell what kind each open file is");
        } else if cfg!(windows) || unexpected.complete {
            self.refused = Some(channels_refusal(others));
        } else {
            self.refused = Some(
                "MnemoCode stops before any secret: the system did not let it see everything that \
                 is open, which could carry the secret away."
                    .to_owned(),
            );
        }
    }

    /// Why no secret may be asked: a step of the start that failed or an isolation that did not
    /// hold; `None` when a secret may be asked.
    pub(crate) fn refusal(&self) -> Option<String> {
        self.refusal_of_tasks()
            .or_else(|| self.refused_as_leader.clone())
    }

    /// Why no task may ask a secret, each in a copy of this program as the menu runs them: the
    /// refusal but for the first program of a session, whose copies give its terminal up.
    pub(crate) fn refusal_of_tasks(&self) -> Option<String> {
        if let Some(parent) = &self.parent {
            return parent.refused.clone();
        }
        self.refused.clone()
    }

    /// Refuses every secret of this run for `reason`: a step of the start that failed.
    pub(super) fn refuse(&mut self, reason: String) {
        self.refused = Some(reason);
    }

    /// Refuses every secret of this process for `reason`, as the first program of a session, while
    /// each task in a copy of it may still ask one.
    #[cfg_attr(
        all(not(target_os = "macos"), not(test)),
        expect(
            dead_code,
            reason = "only macOS's start finds a first program of a session that keeps its terminal"
        )
    )]
    pub(super) fn refuse_as_leader(&mut self, reason: String) {
        self.refused_as_leader = Some(reason);
    }

    /// What protects this process now, for the private screen: "inherited descriptors closed ·
    /// isolation: no core dumps, no new sockets, memory limited" and the like.
    pub(crate) fn summary(&self) -> String {
        if let Some(parent) = &self.parent {
            return parent.summary.clone();
        }
        let mut parts = self.held.clone();
        let held = self.isolation.as_ref().map(confirmed).unwrap_or_default();
        if !held.is_empty() {
            parts.push(format!("isolation: {}", held.join(", ")));
        }
        let worker = self.worker.as_ref().map(confirmed).unwrap_or_default();
        if !worker.is_empty() {
            parts.push(format!("worker: {}", worker.join(", ")));
        }
        parts.join(" · ")
    }

    /// What the system enforces for this run and what it could not.
    pub(crate) fn report(&self) -> String {
        if let Some(parent) = &self.parent {
            return parent.report.clone();
        }
        let held = self.summary();
        let mut text = if held.is_empty() {
            "nothing".to_owned()
        } else {
            held
        };
        if self.isolation.is_none() {
            text.push_str(" · ");
            text.push_str(WAITING);
        }
        let mut reasons = self.reasons.clone();
        reasons.extend(self.not_given());
        with_reasons(text, &reasons)
    }

    /// What the start of this process holds and what it could not, for the self-test.
    pub(crate) fn start_report(&self) -> String {
        if let Some(parent) = &self.parent {
            return parent.start_report.clone();
        }
        let text = if self.held.is_empty() {
            "nothing".to_owned()
        } else {
            self.held.join(" · ")
        };
        with_reasons(text, &self.reasons)
    }

    /// What the isolation holds and what it could not, for the self-test.
    pub(crate) fn isolation_report(&self) -> String {
        if let Some(parent) = &self.parent {
            return parent.isolation_report.clone();
        }
        let Some(isolation) = &self.isolation else {
            return WAITING.to_owned();
        };
        let held = confirmed(isolation);
        let text = if held.is_empty() {
            "nothing".to_owned()
        } else {
            held.join(", ")
        };
        with_reasons(text, &self.not_given())
    }

    /// The protections the isolation did not give that MnemoCode asks for, and why.
    fn not_given(&self) -> Vec<String> {
        let Some(isolation) = &self.isolation else {
            return Vec::new();
        };
        let required = own_required(self.granted);
        isolation
            .measures()
            .iter()
            .filter_map(|measure| {
                let label = measure.protection.to_string();
                match measure.outcome {
                    Outcome::Confirmed | Outcome::Unsupported => None,
                    Outcome::NotRequested if !required.contains(&measure.protection) => None,
                    Outcome::Refused if measure.protection == spc::Protection::NotAdministrator => {
                        Some("it runs as root or administrator".to_owned())
                    }
                    Outcome::Refused => Some(format!("{label}: refused")),
                    Outcome::Unknown => Some(format!("{label}: could not be confirmed")),
                    _ => Some(format!("{label}: not given")),
                }
            })
            .collect()
    }

    /// Asks the system for a hold against going to sleep, kept with this process, so that
    /// hibernation writes no image of its memory, with the secret, to a disk; where the system
    /// gives none, as outside a login session on Linux, the report says why. The report says it
    /// was taken, not that it lasts: on Linux its helper ends with a Ctrl+C that comes as a signal.
    /// The reason, which anyone on the system may read, names no secret and no time.
    fn keep_awake(&mut self) {
        match spc::KeepAwake::new("keeps its memory off the disk") {
            Ok(awake) => {
                self.hold("sleep hold taken");
                self.awake = Some(awake);
            }
            Err(error) => self.lack(format!(
                "no sleep hold: {}",
                spc::displayable(&error.to_string())
            )),
        }
    }

    /// Records `protection` as holding.
    pub(super) fn hold(&mut self, protection: impl Into<String>) {
        self.held.push(protection.into());
    }

    /// Records why a protection is not enforced.
    pub(super) fn lack(&mut self, reason: impl Into<String>) {
        let reason = reason.into();
        if !self.reasons.contains(&reason) {
            self.reasons.push(reason);
        }
    }
}

/// The protections `isolation` confirmed, by their labels.
fn confirmed(isolation: &Isolation) -> Vec<String> {
    isolation
        .measures()
        .iter()
        .filter(|measure| measure.outcome == Outcome::Confirmed)
        .map(|measure| measure.protection.to_string())
        .collect()
}

/// `text` followed by "; not available: " and `reasons`, where there are any.
fn with_reasons(mut text: String, reasons: &[String]) -> String {
    if !reasons.is_empty() {
        text.push_str("; not available: ");
        text.push_str(&reasons.join("; "));
    }
    text
}

/// What the report says before the isolation of a command whose answers name its folders.
const WAITING: &str = "isolation once the answers name the folder, before any secret";

/// The isolation's options: every one that refuses something MnemoCode never does, and the memory
/// cap. The memory lock of the whole process is left out, as the system's lock quota would end a
/// card export. The controlling terminal is given up on macOS, where the sandbox does not refuse
/// typing into it; on Linux the filter refuses that, and the terminal stays for Ctrl+C and Ctrl+Z.
pub(super) const fn options() -> Options {
    let options = Options::new()
        .refuse_file_locks()
        .refuse_sendmsg()
        .signals_to_self_only()
        .refuse_dynamic_code()
        .microsoft_signed_only()
        .limit_memory(MEMORY_CAP_MIB);
    #[cfg(target_os = "macos")]
    let options = options.leave_terminal();
    options
}

/// Enters the isolation, granting `folders`. On Windows it lowers this process to low integrity: it
/// can no longer write into anything of a higher level, the account's files among them, and makes
/// its files in the folders granted, labelled low when they were made, and in the files reserved
/// before; other objects labelled low stay writable as their access lists allow.
fn enter(folders: &[&spc::WritableFolder]) -> Isolation {
    Isolation::enter_with_folders(options(), folders)
}

/// Enters the isolation granting `folders`, beside a worker's waiter thread; Windows's policies
/// bind every thread already.
fn enter_beside_worker(folders: &[&spc::WritableFolder]) -> Isolation {
    let options = options();
    #[cfg(unix)]
    let options = options.all_threads();
    Isolation::enter_with_folders(options, folders)
}

/// The strict check: on Linux every required protection for every thread.
#[cfg(target_os = "linux")]
fn check(isolation: Isolation, required: &[spc::Protection]) -> Result<Isolation, spc::Missing> {
    isolation.require_process_wide(required)
}

/// The strict check: macOS's sandbox and Windows's policies bind the whole process.
#[cfg(not(target_os = "linux"))]
fn check(isolation: Isolation, required: &[spc::Protection]) -> Result<Isolation, spc::Missing> {
    isolation.require(required)
}

/// What this process needs for a secret: [`required`], and on Windows that its own token reads low,
/// which keeps it from writing up to what the person's other programs own; [`windows_refusal`]
/// checks the rest there. No worker is admitted by its token alone (relay host).
fn own_required(folders: bool) -> Vec<spc::Protection> {
    let list = required(folders);
    #[cfg(windows)]
    let list = [list, vec![spc::Protection::PrimaryLowIntegrity]].concat();
    list
}

/// Every protection this system can give that MnemoCode needs for a secret, in this process and in
/// its worker; `folders` where folders were granted.
pub(super) fn required(folders: bool) -> Vec<spc::Protection> {
    use spc::Protection as P;
    #[cfg(target_os = "linux")]
    let mut list = vec![
        P::NoCoreDumps,
        P::NoMemoryReading,
        P::NoNewSockets,
        P::NoFileChanges,
        P::FileLocksRefused,
        P::SendmsgRefused,
        P::SignalsToSelfOnly,
        P::NoNewPrograms,
        P::MemoryLimited,
    ];
    #[cfg(target_os = "macos")]
    let mut list = vec![
        P::NoCoreDumps,
        P::NoMemoryReading,
        P::NoNewSockets,
        P::NoFileChanges,
        P::NoControllingTerminal,
    ];
    #[cfg(windows)]
    let list = vec![
        P::NoMemoryReading,
        P::NoPlantedLibraries,
        P::DynamicCodeRefused,
        P::MicrosoftSignedOnly,
        P::NoNewPrograms,
        P::DesktopRestricted,
        P::MemoryLimited,
        P::NoHeapInReports,
    ];
    #[cfg(unix)]
    if folders {
        list.push(P::FolderWrites);
    }
    #[cfg(not(unix))]
    let _ = folders;
    list
}

/// Why the secret is refused on Windows although this process's own token reads low: another thread
/// that runs at a higher level, or a folder of the results that is no longer the one made. Where
/// the threads cannot be listed, their level stays unknown: the token is what MnemoCode's threads
/// run with, as none impersonates another, so the command goes on and the report says so
/// (AUD-017-SEC003). A drive without access lists is told with its folder (prepared::not_private).
fn windows_refusal(isolation: &Isolation) -> Option<String> {
    use spc::Protection as P;
    let low = isolation.outcome(P::LowIntegrity);
    let missing = if !matches!(low, Outcome::Confirmed | Outcome::Unknown) {
        P::LowIntegrity
    } else if isolation.outcome(P::FolderWrites) == Outcome::Refused {
        P::FolderWrites
    } else {
        return None;
    };
    Some(isolation_refusal(&[missing], isolation))
}

/// Why the secret is refused when the isolation could not confirm `missing`: what that leaves open,
/// in the person's words, and what helps.
fn isolation_refusal(missing: &[spc::Protection], isolation: &Isolation) -> String {
    use spc::Protection as P;
    let mut text = String::from("MnemoCode stops before any secret: ");
    if missing.contains(&P::NoMemoryReading) {
        let traced = isolation.outcome(P::NoMemoryReading) == Outcome::Refused;
        text.push_str(memory_open(traced));
        return text;
    }
    let labels: Vec<String> = missing.iter().map(ToString::to_string).collect();
    text.push_str("the system did not confirm ");
    text.push_str(&labels.join(", "));
    text.push_str(". Without that, what it runs could keep or send the secret.");
    text
}

/// What leaves the memory open to other programs, and what helps: `traced` where the system saw a
/// debugger or a tracer, else what it could not rule out.
pub(super) fn memory_open(traced: bool) -> &'static str {
    if traced {
        return "a debugger or another program traces MnemoCode and could read its memory. Start it \
                without one.";
    }
    if cfg!(target_os = "macos") {
        "this copy of MnemoCode is not signed with the hardened runtime, which keeps other programs \
         out of its memory on macOS. Use the copy of a release, or sign this one: codesign --sign - \
         --force --options runtime followed by its path."
    } else if cfg!(windows) {
        "Windows did not confirm that other programs cannot read its memory."
    } else {
        "it runs in a sandbox or container (Flatpak, toolbox, distrobox), where other programs of \
         your account could read its memory. Run MnemoCode outside it."
    }
}

/// What is open now, on Windows; `None` elsewhere, and where Windows does not list it, which the
/// check then refuses.
fn open_at_start() -> Option<OpenChannels> {
    if cfg!(windows) {
        spc::open_channels().ok()
    } else {
        None
    }
}

/// Why the secret is refused when `open` connections, files or shared memory of something else are
/// open after the isolation.
fn channels_refusal(open: usize) -> String {
    if cfg!(windows) {
        return format!(
            "MnemoCode stops before any secret: something else opened {open} connection, file or \
             shared memory in its process, which could carry the secret away. Start MnemoCode \
             again."
        );
    }
    format!(
        "MnemoCode stops before any secret: {open} connection, file or shared memory was opened \
         before it and stays open, and could carry the secret away. Start MnemoCode again from a \
         terminal."
    )
}

/// The memory cap of a command's process in MiB (decision 5), set by the isolation on Linux and
/// Windows: the heaviest measured peak plus a quarter, rounded up to 64 MiB. The heaviest are the
/// largest encrypted candidate list (293 MiB resident, `os::linux` tests) and the card export of 16
/// shares (147 MiB).
pub(super) const MEMORY_CAP_MIB: u32 = 768;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_refused_only_for_the_start_or_the_isolation() {
        let mut protection = Protection::empty();
        protection.lack("inherited descriptors: not read");
        assert_eq!(protection.refusal(), None);
        let missing = [spc::Protection::NoNewSockets];
        protection.refused = Some(isolation_refusal(&missing, &Isolation::default()));
        assert!(
            protection
                .refusal()
                .is_some_and(|text| text.contains("no new sockets"))
        );
    }

    /// Before the isolation, after it held and after it was refused: only the second holds.
    #[test]
    fn the_isolation_holds_only_when_entered_and_not_refused() {
        let mut protection = Protection::empty();
        assert!(!protection.isolation_held());
        protection.isolation = Some(Isolation::default());
        assert!(protection.entered() && protection.isolation_held());
        protection.refused = Some("no new sockets".to_owned());
        assert!(protection.entered() && !protection.isolation_held());
    }

    #[test]
    fn the_first_program_of_a_session_refuses_its_own_secrets_and_not_its_tasks() {
        let mut protection = Protection::empty();
        protection.refuse_as_leader("leads its session".to_owned());
        assert_eq!(protection.refusal().as_deref(), Some("leads its session"));
        assert_eq!(protection.refusal_of_tasks(), None);
        protection.refused = Some("a step of the start failed".to_owned());
        assert_eq!(
            protection.refusal_of_tasks().as_deref(),
            Some("a step of the start failed")
        );
        assert_eq!(
            protection.refusal().as_deref(),
            Some("a step of the start failed")
        );
    }

    #[test]
    fn memory_open_to_other_programs_names_what_helps() {
        let missing = [
            spc::Protection::NoNewSockets,
            spc::Protection::NoMemoryReading,
        ];
        // An empty report reads every outcome as not offered: not a tracer seen.
        let text = isolation_refusal(&missing, &Isolation::default());
        #[cfg(target_os = "linux")]
        assert!(text.contains("container"), "{text}");
        #[cfg(target_os = "macos")]
        assert!(text.contains("hardened runtime"), "{text}");
        assert!(!text.contains("traces"), "{text}");
        assert!(memory_open(true).contains("traces MnemoCode"));
    }

    #[test]
    fn the_report_says_the_isolation_waits_for_the_folder() {
        let mut protection = Protection::empty();
        protection.hold("inherited descriptors closed");
        assert_eq!(
            protection.report(),
            format!("inherited descriptors closed · {WAITING}")
        );
    }

    /// Windows lowers this process to low integrity: its own token must read low, while no worker is
    /// admitted by that; a level that was not lowered stops the secret (AUD-017-SEC003).
    #[test]
    fn a_level_not_lowered_stops_the_secret() {
        let low = spc::Protection::PrimaryLowIntegrity;
        assert_eq!(own_required(false).contains(&low), cfg!(windows));
        assert!(!required(false).contains(&low));
        // An empty report reads every outcome as not offered.
        let refused = windows_refusal(&Isolation::default());
        assert!(refused.is_some_and(|text| text.contains("low integrity")));
    }

    #[test]
    fn the_memory_cap_is_required_where_the_isolation_sets_it() {
        let required = required(false);
        #[cfg(any(target_os = "linux", windows))]
        assert!(required.contains(&spc::Protection::MemoryLimited));
        #[cfg(target_os = "macos")]
        assert!(!required.contains(&spc::Protection::MemoryLimited));
    }
}
