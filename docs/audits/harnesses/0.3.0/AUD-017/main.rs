//! MnemoCode audit menu smoke. Only the repository's published public fixtures are used.
mod extremes;

use portable_pty::{Child, CommandBuilder, PtySize, native_pty_system};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PHRASE: &str =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const UNICODE: &str = "768476847684768476847684768476847684768476845728";
const FINGERPRINT: &str = "73c5da0a";
const DATE_PATTERN: &str = "?3-09-2026";
const MASKED: &str = "MNC1:seedshift:indexes:2027 10 24 2027 10 24 2027 10 24 2027 10 377";
const FIXTURE_RECIPIENT: &str = "age1fdc6vcx5w70ah6qtmyctutym56y4fhw82dhvjxyjqyqxea2g34hsvnn808";
const HOME: &str = "Choose an action";
const BACK_TO_MENU: &str = "Press Enter to return to the menu";
const CLEAR: &str = "Press Enter to clear this screen.";
const CODES: &str = "Enter the encoded seed phrase, a record or the path of a text file";
const SHARES: &str = "Enter the Shamir shares";
const SEEDSHIFT: &str = "Was Seedshift used when it was encoded?";
const SAVE_FOLDER: &str = "Enter the folder for the files";
const PAUSE: Duration = Duration::from_millis(35);
const WAIT: Duration = Duration::from_secs(15);

struct Menu {
    child: Box<dyn Child + Send + Sync>,
    input: Box<dyn Write + Send>,
    _terminal: Box<dyn portable_pty::MasterPty + Send>,
    collected: Arc<Mutex<Vec<u8>>>,
    from: usize,
    log: PathBuf,
}

impl Menu {
    fn open(program: &Path, folder: &Path, name: &str) -> Self {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 60,
                cols: 132,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("PTY");
        let mut command = CommandBuilder::new(program);
        command.cwd(folder);
        command.env("TERM", "xterm-256color");
        command.env("NO_COLOR", "1");
        for name in ["CLICOLOR_FORCE", "FORCE_COLOR", "CI"] {
            command.env_remove(name);
        }
        let child = pair.slave.spawn_command(command).expect("menu starts");
        drop(pair.slave);
        let input = pair.master.take_writer().expect("PTY input");
        let mut output = pair.master.try_clone_reader().expect("PTY output");
        let collected = Arc::new(Mutex::new(Vec::new()));
        let reader = Arc::clone(&collected);
        thread::spawn(move || {
            let mut bytes = [0; 8192];
            while let Ok(n) = output.read(&mut bytes) {
                if n == 0 {
                    break;
                }
                reader
                    .lock()
                    .expect("transcript")
                    .extend_from_slice(&bytes[..n]);
            }
        });
        let mut menu = Self {
            child,
            input,
            _terminal: pair.master,
            collected,
            from: 0,
            log: folder.join(format!("{name}.pty.log")),
        };
        menu.wait(HOME);
        menu
    }

    fn wait(&mut self, expected: &str) {
        self.wait_until(expected, WAIT);
    }

    fn wait_until(&mut self, expected: &str, interval: Duration) {
        let deadline = Instant::now() + interval;
        loop {
            let seen = self.collected.lock().expect("transcript");
            if let Some(index) = seen[self.from..]
                .windows(expected.len())
                .position(|part| part == expected.as_bytes())
            {
                self.from += index + expected.len();
                return;
            }
            drop(seen);
            assert!(
                Instant::now() < deadline,
                "missing {expected:?} in {}",
                self.log.display()
            );
            thread::sleep(PAUSE);
        }
    }

    fn press(&mut self, input: &str) {
        thread::sleep(PAUSE);
        self.input.write_all(input.as_bytes()).expect("send keys");
        self.input.flush().expect("flush keys");
    }

    fn go(&mut self, input: &str, expected: &str) {
        self.press(input);
        self.wait(expected);
    }

    fn text(&mut self, input: &str) {
        self.press(&format!("{input}\r"));
    }

    fn output(&self) -> String {
        String::from_utf8_lossy(&self.collected.lock().expect("transcript")).into_owned()
    }

    fn status(&mut self) -> u32 {
        let deadline = Instant::now() + WAIT;
        loop {
            if let Some(status) = self.child.try_wait().expect("process status") {
                return status.exit_code();
            }
            assert!(
                Instant::now() < deadline,
                "menu did not exit: {}",
                self.log.display()
            );
            thread::sleep(PAUSE);
        }
    }

    fn finish(mut self, private: bool) {
        self.go("\r", HOME);
        self.press("q");
        assert_eq!(self.status(), 0);
        if private {
            let output = self.output();
            let (before, after) = output
                .rsplit_once("\x1b[?1049l")
                .expect("leave alternate screen");
            assert!(
                before.contains("\x1b[?1049h"),
                "private result requires alternate screen"
            );
            assert!(
                !after.contains("abandon"),
                "the public mnemonic fixture crossed the private-screen boundary"
            );
        }
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        let _ = fs::write(&self.log, self.output());
    }
}

fn no_mask_new_unicode(menu: &mut Menu, record: bool) {
    menu.go("3", "Use Seedshift?");
    menu.go("3", "Add repair words?");
    menu.go("1", "Split it into Shamir shares?");
    menu.go("1", "Instructions for your heirs?");
    menu.go("1", "Where should the result be saved?");
    if record {
        menu.press("1");
    }
    menu.press("2");
    menu.go(
        "\r",
        if record {
            SAVE_FOLDER
        } else {
            "Add a QR code?"
        },
    );
    if record {
        menu.go("\r", "Add a QR code?");
    }
}

fn finish_backup(mut menu: Menu, expected: &str) {
    menu.wait(expected);
    menu.wait("Check the backup now?");
    menu.go("2", CLEAR);
    menu.finish(true);
}

fn encode(program: &Path, folder: &Path) {
    let mut menu = Menu::open(program, folder, "01-encode");
    menu.go("1", "Which form should the seed phrase take?");
    no_mask_new_unicode(&mut menu, true);
    menu.go("1", "Enter the seed phrase");
    menu.text(PHRASE);
    finish_backup(menu, UNICODE);
    let notes = fs::read_to_string(folder.join("design-files/notes.txt")).expect("Unicode record");
    assert_eq!(notes.split_whitespace().collect::<String>(), UNICODE);
}

fn re_encode(program: &Path, folder: &Path) {
    let mut menu = Menu::open(program, folder, "02-re-encode");
    menu.go("2", "Where is the encoded seed phrase?");
    menu.go("2", "How many words");
    menu.go("1", SEEDSHIFT);
    menu.go("1", "Which form should the seed phrase take?");
    no_mask_new_unicode(&mut menu, false);
    menu.go("1", CODES);
    menu.text(PHRASE);
    menu.wait("Is this the seed phrase to re-encode?");
    menu.press("1");
    finish_backup(menu, UNICODE);
}

fn decode(program: &Path, folder: &Path, route: &str, name: &str, input: &str) {
    let mut menu = Menu::open(program, folder, name);
    menu.go("3", "Where is the encoded seed phrase?");
    if route == "2" {
        menu.go(route, "How many words");
        menu.go("1", SEEDSHIFT);
        menu.go("1", CODES);
        menu.text(input);
    } else {
        let question = match route {
            "1" => "Enter the folder to look in",
            "3" => "Enter the record file name",
            "4" => "Enter the QR code file name",
            "5" => "Enter the folder of the patterns",
            "6" => "Enter the folder of the cards",
            _ => panic!("unknown Decode route"),
        };
        menu.go(route, question);
        menu.text(input);
        if route == "6" {
            menu.wait("How many words");
            menu.go("1", SEEDSHIFT);
            menu.go("1", "Do these codes end with repair words?");
            menu.wait("No                             15 words");
            menu.press("1");
        } else if route != "3" {
            menu.wait(SEEDSHIFT);
            menu.press("1");
        }
    }
    menu.wait("Recovered result");
    menu.wait(FINGERPRINT);
    menu.wait(CLEAR);
    assert!(menu.output().contains("about"));
    menu.finish(true);
}

fn fixture_file(program: &Path, folder: &Path, arguments: &[&str]) {
    let output = Command::new(program)
        .current_dir(folder)
        .env("NO_COLOR", "1")
        .args(arguments)
        .output()
        .expect("run fixture generator");
    assert!(
        output.status.success(),
        "fixture {arguments:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn every_decode_source(program: &Path, folder: &Path) {
    let checkout = std::env::current_dir().expect("checkout");
    let picture = checkout.join("crates/mnemocode-cards/assets/images/business-it-v1.png");
    fs::write(folder.join("fixture-phrase.txt"), format!("{PHRASE}\n")).expect("public phrase");
    fs::write(
        folder.join("fixture-mnc1.txt"),
        format!("MNC1:direct:unicode:{UNICODE}\n"),
    )
    .expect("public record");
    fixture_file(
        program,
        folder,
        &[
            "encode",
            "--mnemonic-file",
            "fixture-phrase.txt",
            "--mode",
            "direct",
            "--format",
            "unicode",
            "--qr",
            "qr-source/fixture.png",
            "--pdf",
            "fixture-cards.pdf",
            "--template",
            "business-it",
        ],
    );
    fixture_file(
        program,
        folder,
        &[
            "stitch",
            "--mode",
            "direct",
            "--mnemonic-file",
            "fixture-phrase.txt",
            "--picture",
            picture.to_str().expect("picture path"),
            "--stitches-across",
            "125",
            "--pdf",
            "fixture-stitch.pdf",
        ],
    );
    for (route, name, input) in [
        ("1", "autodetect", folder.join("qr-source")),
        ("2", "typed", PathBuf::from(PHRASE)),
        ("3", "record", folder.join("fixture-mnc1.txt")),
        ("4", "qr", folder.join("qr-source/fixture.png")),
        ("5", "pattern", folder.join("fixture-stitch.pdf")),
        ("6", "cards", folder.join("fixture-cards.pdf")),
    ] {
        decode(
            program,
            folder,
            route,
            &format!("03-decode-{name}"),
            input.to_str().expect("fixture path"),
        );
        println!("3 Decode {name} OK");
    }
}

fn split(program: &Path, folder: &Path) -> PathBuf {
    let mut menu = Menu::open(program, folder, "04-split");
    menu.go("4", "Use Seedshift before splitting?");
    menu.go("3", "How should each share be written?");
    menu.go("2", "How many shares, and how many of them restore");
    menu.go("1", "Instructions for your heirs?");
    menu.go("1", "Where should the shares be saved?");
    menu.press("1");
    menu.go("\r", SAVE_FOLDER);
    menu.go("\r", "Add a QR code?");
    menu.go("1", "Enter the seed phrase");
    menu.text(PHRASE);
    finish_backup(menu, "ur:sskr/");
    let mut share_files = fs::read_dir(folder.join("design-files-1"))
        .expect("share output folder")
        .map(|entry| entry.expect("share file").path());
    let shares = share_files.next().expect("share file present");
    assert!(share_files.next().is_none());
    assert_eq!(
        fs::read_to_string(&shares)
            .expect("UR shares")
            .lines()
            .filter(|line| line.starts_with("ur:sskr/"))
            .count(),
        3
    );
    shares
}

fn restore(program: &Path, folder: &Path, shares: &Path) {
    let mut menu = Menu::open(program, folder, "05-restore");
    menu.go("5", "Was Seedshift used before it was split?");
    menu.go("1", SHARES);
    let shares = fs::read_to_string(shares).expect("split shares");
    let threshold = shares
        .lines()
        .filter(|line| line.starts_with("ur:sskr/"))
        .take(2)
        .collect::<Vec<_>>()
        .join(";");
    menu.text(&threshold);
    menu.wait("Original seed phrase");
    menu.wait(FINGERPRINT);
    menu.wait(CLEAR);
    menu.finish(true);
}

fn known_word(program: &Path, folder: &Path) {
    let mut menu = Menu::open(program, folder, "06a-word-known");
    menu.go("6", "What is forgotten?");
    menu.go("1", "Do you know where the forgotten words were?");
    menu.go("1", "Save the candidates for the Discovery Scanner?");
    menu.go(
        "1",
        "Save a list of the candidates if too many fit to show?",
    );
    menu.go("1", "Seed phrase or text file path");
    menu.text(&PHRASE.replace("about", "abo*"));
    menu.wait("Checksum-valid candidates");
    menu.wait("about");
    menu.wait(CLEAR);
    menu.finish(true);
}

fn missing_word(program: &Path, folder: &Path) {
    let mut menu = Menu::open(program, folder, "06a-word-unknown-place");
    menu.go("6", "What is forgotten?");
    menu.go("1", "Do you know where the forgotten words were?");
    menu.go("2", "Save the candidates for the Discovery Scanner?");
    menu.go("2", SAVE_FOLDER);
    menu.go("\r", "How should the list be encrypted?");
    menu.go("1", "Scanner key:");
    menu.text(FIXTURE_RECIPIENT);
    menu.wait("The words you have, in order, or text file path");
    menu.text(PHRASE.strip_suffix(" about").expect("missing word"));
    menu.wait("Checksum-valid candidates");
    menu.wait("candidates.age");
    menu.wait(CLEAR);
    menu.finish(true);
    let encrypted = fs::read(folder.join("candidates.age")).expect("candidate list saved");
    assert!(encrypted.starts_with(b"age-encryption.org/v1\n"));
    assert!(
        !encrypted
            .windows(PHRASE.len())
            .any(|part| part == PHRASE.as_bytes())
    );
}

fn backup_code(program: &Path, folder: &Path) {
    let mut menu = Menu::open(program, folder, "06b-encoded-code");
    menu.go("6", "What is forgotten?");
    menu.go("2", "How many words");
    menu.go("1", SEEDSHIFT);
    menu.go("1", CODES);
    menu.text(&format!(
        "MNC1:direct:unicode:{} ?",
        "7684 ".repeat(11).trim_end()
    ));
    menu.wait("How can MnemoCode tell the right codes?");
    menu.go("1", "How can MnemoCode recognise the wallet?");
    menu.go("1", "Enter the original fingerprint of the wallet");
    menu.text(FINGERPRINT);
    menu.wait("Recovered result");
    menu.wait(FINGERPRINT);
    menu.wait(CLEAR);
    menu.finish(true);
}

fn date_digit(program: &Path, folder: &Path) {
    let mut menu = Menu::open(program, folder, "06c-date");
    menu.go("6", "What is forgotten?");
    menu.go("3", "Where is the encoded seed phrase?");
    menu.go("2", "How many words");
    menu.go("1", "Which Seedshift was used?");
    menu.go("1", "How can MnemoCode recognise the wallet?");
    menu.go("1", "Enter the original fingerprint of the wallet");
    menu.text(FINGERPRINT);
    menu.wait(CODES);
    menu.text(MASKED);
    menu.wait("Enter the dates with ? for what is forgotten");
    menu.text(DATE_PATTERN);
    menu.wait("23-09-2026");
    menu.wait("matched the requested");
    menu.wait(CLEAR);
    menu.finish(true);
}

fn share_code(program: &Path, folder: &Path, shares: &Path) {
    let shares = fs::read_to_string(shares).expect("split shares");
    let first = shares
        .lines()
        .find(|line| line.starts_with("ur:sskr/"))
        .expect("first share");
    let modified = format!("{}?", &first[..first.len() - 2]);
    let mut menu = Menu::open(program, folder, "06d-share-code");
    menu.go("6", "What is forgotten?");
    menu.go("4", "How can MnemoCode recognise the wallet?");
    menu.go("3", SHARES);
    menu.text(&modified);
    menu.wait(first);
    menu.wait(CLEAR);
    menu.finish(true);
}

fn preview(program: &Path, folder: &Path, all: bool) {
    let name = if all {
        "07-preview-all"
    } else {
        "07-preview-one"
    };
    let mut menu = Menu::open(program, folder, name);
    menu.go("7", "Which card design?");
    menu.go(if all { "1" } else { "2" }, SAVE_FOLDER);
    menu.press("\r");
    let result = if all {
        "Saved preview PDF (13 templates)"
    } else {
        "Saved preview PDF (1 template)"
    };
    menu.wait_until(result, Duration::from_secs(150));
    menu.wait(BACK_TO_MENU);
    assert!(
        fs::read_dir(folder)
            .expect("preview folder")
            .flatten()
            .any(|file| {
                file.path()
                    .extension()
                    .is_some_and(|extension| extension == "pdf")
                    && fs::read(file.path())
                        .expect("preview PDF")
                        .starts_with(b"%PDF-")
            })
    );
    menu.finish(false);
}

fn lookup(program: &Path, folder: &Path, key: &str, prompt: &str, typed: &str, output: &str) {
    let mut menu = Menu::open(program, folder, &format!("08-lookup-{key}"));
    menu.go("8", "What do you want to look up?");
    menu.go(key, prompt);
    menu.text(typed);
    menu.wait("Word lookup");
    menu.wait(output);
    menu.wait("Press Enter for another lookup");
    menu.go("\x1b", HOME);
    menu.press("q");
    assert_eq!(menu.status(), 0);
}

fn table(program: &Path, folder: &Path) {
    lookup(program, folder, "1", "Enter a word:", "abandon", "7684");
    lookup(program, folder, "2", "Enter a word number:", "2048", "zoo");
    lookup(
        program,
        folder,
        "3",
        "Enter a Unicode code:",
        "7684",
        "abandon",
    );
    let mut menu = Menu::open(program, folder, "08-lookup-all");
    menu.go("8", "What do you want to look up?");
    menu.go("4", "Word table");
    menu.wait("2048");
    menu.wait("zoo");
    menu.wait(BACK_TO_MENU);
    menu.finish(false);
    for key in ["1", "2", "3", "4", "5", "6"] {
        let mut menu = Menu::open(program, folder, &format!("08-export-{key}"));
        menu.go("8", "What do you want to look up?");
        menu.go("5", "What should be exported?");
        menu.go(key, SAVE_FOLDER);
        menu.go("\r", "Saved");
        menu.wait(BACK_TO_MENU);
        menu.finish(false);
    }
    for (name, expected) in [
        ("bip39-english.txt", "abandon"),
        ("bip39-chinese.txt", "的"),
        ("bip39-unicode.txt", "7684"),
        ("bip39-mapping.txt", "abandon"),
        ("mnemocode-manual-recovery.md", "MnemoCode"),
    ] {
        let got = fs::read_to_string(folder.join(name)).expect("word list output");
        assert!(got.contains(expected), "expected {expected} in {name}");
        if name.ends_with(".txt") {
            assert_eq!(got.lines().count(), 2049);
        }
    }
    assert_eq!(
        fs::read_dir(folder.join("mnemocode-recovery-pack"))
            .expect("recovery pack")
            .count(),
        5
    );
}

fn help_and_self_test(program: &Path, folder: &Path) {
    let mut help = Menu::open(program, folder, "s-help-and-q-quit");
    help.go("s", "sskr-combine");
    help.wait("self-test");
    help.wait(BACK_TO_MENU);
    help.finish(false);
    let mut check = Menu::open(program, folder, "00-self-test");
    check.press("0");
    check.wait_until("representation round trips", Duration::from_secs(75));
    check.wait(BACK_TO_MENU);
    assert!(!check.output().contains("The self-test failed."));
    check.finish(false);
}

fn generic_qr_folder(program: &Path, folder: &Path, public_qr: &Path) {
    fs::write(folder.join("fixture-phrase.txt"), format!("{PHRASE}\n")).expect("public phrase");
    fixture_file(
        program,
        folder,
        &[
            "encode",
            "--mnemonic-file",
            "fixture-phrase.txt",
            "--mode",
            "direct",
            "--format",
            "unicode",
            "--qr",
            "qr-source/01-backup.png",
        ],
    );
    let read = || {
        Command::new(program)
            .current_dir(folder)
            .env("NO_COLOR", "1")
            .args([
                "decode",
                "--input-file",
                "qr-source",
                "--find",
                "qr",
                "--mode",
                "direct",
                "--format",
                "unicode",
            ])
            .output()
            .expect("run folder decode")
    };
    let good = read();
    assert!(
        good.status.success(),
        "{}",
        String::from_utf8_lossy(&good.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&good.stdout).trim(), PHRASE);
    let status = Command::new(public_qr)
        .arg(folder.join("qr-source/02-contact.png"))
        .status()
        .expect("public QR generator");
    assert!(status.success());
    let both = read();
    let error = String::from_utf8_lossy(&both.stderr);
    fs::write(folder.join("08-ordinary-qr-folder-stdout.log"), both.stdout)
        .expect("audit evidence");
    fs::write(
        folder.join("08-ordinary-qr-folder-stderr.log"),
        error.as_bytes(),
    )
    .expect("audit evidence");
    assert_eq!(both.status.code(), Some(1));
    assert!(
        error.contains("These files hold several backups"),
        "{error}"
    );
    assert!(error.contains("02-contact.png"), "{error}");
}

fn main() {
    let mut argv = std::env::args_os().skip(1);
    let program = fs::canonicalize(argv.next().expect("program")).expect("program exists");
    let parent = fs::canonicalize(argv.next().expect("evidence location"))
        .expect("evidence directory exists");
    let id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let folder = parent.join(format!("menu-{id}-{}", std::process::id()));
    fs::create_dir(&folder).expect("new output directory");
    println!("Evidence {}", folder.display());
    let selected = argv.next();
    let selected = selected.as_deref().and_then(|name| name.to_str());
    let groups = [
        "1",
        "2",
        "3",
        "4-5",
        "6a",
        "6b",
        "6c",
        "7",
        "7-all",
        "8",
        "s0",
        "ordinary-qr",
        "extremes",
    ];
    assert!(
        selected.is_none_or(|name| groups.contains(&name)),
        "unknown replay group"
    );
    let run = |kind| selected.is_none() || selected == Some(kind);
    if run("1") {
        encode(&program, &folder);
        println!("1 Encode OK");
    }
    if run("2") {
        re_encode(&program, &folder);
        println!("2 Re-encode OK");
    }
    if run("3") {
        every_decode_source(&program, &folder);
    }
    if run("4-5") {
        if !folder.join("design-files").exists() {
            fs::create_dir(folder.join("design-files")).expect("reserve first output folder");
        }
        let shares = split(&program, &folder);
        println!("4 Split OK");
        restore(&program, &folder, &shares);
        println!("5 Restore OK");
        share_code(&program, &folder, &shares);
        println!("6d Share code recovery OK");
    }
    if run("6a") {
        known_word(&program, &folder);
        missing_word(&program, &folder);
        println!("6a Both word recovery routes OK");
    }
    if run("6b") {
        backup_code(&program, &folder);
        println!("6b Encoded code recovery OK");
    }
    if run("6c") {
        date_digit(&program, &folder);
        println!("6c Date recovery OK");
    }
    if run("7") {
        preview(&program, &folder, false);
        println!("7 Preview OK");
    }
    if selected == Some("7-all") {
        preview(&program, &folder, true);
        println!("7 Preview All OK");
    }
    if run("8") {
        table(&program, &folder);
        println!("8 Table queries and every export OK");
    }
    if run("s0") {
        help_and_self_test(&program, &folder);
        println!("s Help, 0 Self-test, q Quit OK");
    }
    if selected == Some("ordinary-qr") {
        let generator = fs::canonicalize(argv.next().expect("public QR generator"))
            .expect("public QR generator exists");
        generic_qr_folder(&program, &folder, &generator);
        println!("Unrelated ordinary QR confirmed as false backup");
    }
    if selected == Some("extremes") {
        extremes::run(&program, &folder);
        println!("24-word phrase, eight dates including extreme years, and 16-of-16 shares OK");
    }
}
