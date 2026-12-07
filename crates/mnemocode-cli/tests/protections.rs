//! What protects a running command, read from outside it, and colour by the environment
//! (docs/design/architect/GATES.md, `pty`): the system's own view of the process, the program's
//! report of what held, and a tracer refused. The program runs on the public test phrase.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![cfg(unix)]
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test reads the system's view of the program, and runs the program"
)]

#[path = "common/terminal.rs"]
mod terminal;

#[path = "common/limits.rs"]
mod limits;

use std::process::{Command, Stdio};

use terminal::{Session, Setting};

const PROGRAM: &str = env!("CARGO_BIN_EXE_mnemocode");

/// The program with `args` and `environment`, its standard output as a pipe.
fn piped(args: &[&str], environment: &[(&str, &str)]) -> String {
    let output = terminal::colour::plain(&mut Command::new(PROGRAM))
        .args(args)
        .envs(environment.iter().copied())
        .stdin(Stdio::null())
        .output()
        .expect("the program runs");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[cfg(target_os = "linux")]
#[test]
fn the_system_sees_a_command_at_its_first_question_protected() {
    use std::fs;
    let mut session = Session::start(PROGRAM, &["decode", "--ask-secrets"]);
    session.wait_for_answer_keys();
    let process = session.process();
    let limits = fs::read_to_string(format!("/proc/{process}/limits")).expect("its limits");
    let core = limits
        .lines()
        .find(|line| line.starts_with("Max core file size"))
        .expect("the limit of core files");
    assert_eq!(core.split_whitespace().nth(4), Some("0"), "{core}");
    assert_eq!(core.split_whitespace().nth(5), Some("0"), "{core}");
    let status = fs::read_to_string(format!("/proc/{process}/status")).expect("its status");
    let field = |name: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .map(str::trim)
            .map(str::to_owned)
    };
    assert_eq!(field("TracerPid:").as_deref(), Some("0"), "{status}");
    assert_eq!(field("NoNewPrivs:").as_deref(), Some("1"), "{status}");
    assert_eq!(field("Seccomp:").as_deref(), Some("2"), "{status}");
    session.press("\x03");
    session.end();
}

#[cfg(target_os = "linux")]
#[test]
fn the_report_says_what_the_isolation_holds() {
    let report = piped(&["self-test"], &[]);
    assert!(report.contains("no core dumps"), "{report}");
    assert!(report.contains("inherited descriptors closed"), "{report}");
    for held in [
        "Isolation",
        "no new sockets",
        "no file changes",
        "no reading of the memory",
        "memory limited",
    ] {
        assert!(report.contains(held), "{held}: {report}");
    }
    // Taken where logind gives a hold, as in a login session; elsewhere the report says why not.
    assert!(
        report.contains("sleep hold taken") || report.contains("no sleep hold: "),
        "{report}"
    );
}

/// A copy signed without the hardened runtime refuses a secret command before anything is made for
/// its outputs, the missing folders above a file included, where it reserved them first.
#[cfg(target_os = "macos")]
#[test]
fn a_copy_without_the_hardened_runtime_makes_nothing_before_it_refuses() {
    use std::fs;
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("plain-copy");
    let _absent = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("a folder");
    let copy = folder.join("mnemocode");
    fs::copy(PROGRAM, &copy).expect("a copy");
    let signed = Command::new("codesign")
        .args(["--sign", "-", "--force"])
        .arg(&copy)
        .status();
    assert!(signed.is_ok_and(|status| status.success()), "codesign");
    let phrase = format!("{} about\n", ["abandon"; 11].join(" "));
    fs::write(folder.join("phrase.txt"), phrase).expect("the public phrase");
    let output = terminal::colour::plain(&mut Command::new(&copy))
        .args([
            "encode",
            "--mnemonic-file",
            "phrase.txt",
            "--mode",
            "direct",
            "--format",
            "unicode",
            "--output",
            "cards/2026/public.txt",
        ])
        .current_dir(&folder)
        .stdin(Stdio::null())
        .output()
        .expect("the copy runs");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{errors}");
    assert!(errors.contains("hardened runtime"), "{errors}");
    assert!(!folder.join("cards").exists(), "{errors}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_command_under_a_tracer_asks_for_no_secret() {
    // strace passes its environment on to the program.
    let traced = terminal::colour::plain(&mut Command::new("strace"))
        .args(["-f", "-o", "/dev/null", PROGRAM, "decode", "--ask-secrets"])
        .stdin(Stdio::null())
        .output();
    // Where no strace is installed there is nothing to trace with.
    let Ok(traced) = traced else {
        return;
    };
    let errors = String::from_utf8_lossy(&traced.stderr);
    if errors.contains("ptrace") {
        return;
    }
    assert_eq!(traced.status.code(), Some(1), "{errors}");
    assert!(errors.contains("traces MnemoCode"), "{errors}");
}

// M-NO-TERMINAL: a test's terminal makes the program the first of its session, which keeps the
// terminal; the command runs in a copy of the program, which gives the terminal up and says so.
#[cfg(target_os = "macos")]
#[test]
fn a_command_gives_up_its_controlling_terminal() {
    let session = Session::start(PROGRAM, &["self-test"]);
    let (status, written) = session.end();
    assert_eq!(status, 0, "{written}");
    // The report wraps its rows at the terminal's width: read as words, its colours left out.
    let mut shown = String::new();
    let mut rest = written.as_str();
    while let Some((before, after)) = rest.split_once("\x1b[") {
        shown.push_str(before);
        rest = after.split_once('m').map_or("", |(_, tail)| tail);
    }
    shown.push_str(rest);
    let words = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains("no controlling terminal"), "{words}");
    assert!(words.contains("✓ Passed:"), "{words}");
}

#[test]
fn colour_follows_the_environment() {
    const STYLE: &str = "\x1b[";
    let args = ["table", "--word", "abandon"];
    assert!(!piped(&args, &[]).contains(STYLE));
    assert!(!piped(&["--help"], &[("NO_COLOR", "1"), ("CLICOLOR_FORCE", "1")]).contains(STYLE));
    assert!(piped(&["--help"], &[("CLICOLOR_FORCE", "1")]).contains(STYLE));
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let on = |term: &str| {
        let setting = Setting {
            rows: 24,
            columns: 80,
            term,
            folder,
        };
        Session::start_with(&setting, PROGRAM, &["--help"]).end().1
    };
    assert!(on("xterm-256color").contains(STYLE));
    assert!(!on("dumb").contains(STYLE));
}

// AUD-007-SEC004: a command that fails after it read its secret still says that memory was not
// locked; here no memory may be locked at all (ulimit -l 0).
#[cfg(target_os = "linux")]
#[test]
fn a_failed_command_still_reports_memory_it_could_not_lock() {
    let record = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("not-a-record.txt");
    std::fs::write(&record, "U+0001 U+0001 U+0001\n").expect("a file");
    let (errors, _) = terminal::colour::refused(
        Command::new("sh").args([
            "-c",
            "ulimit -l 0 && exec \"$0\" decode --input-file \"$1\" --mode direct --format unicode",
            PROGRAM,
            record.to_str().expect("a path"),
        ]),
        "did not lock all of this memory",
    );
    assert!(errors.contains("four hexadecimal digits"), "{errors}");
}

/// What a FIFO's reader sees of its writers: `Some(true)` while one holds it open, `Some(false)`
/// once none does (its end), `None` for data, which no writer here sends.
fn writer_holds(reader: &mut std::fs::File) -> Option<bool> {
    use std::io::{ErrorKind, Read};
    let mut byte = [0_u8; 1];
    match reader.read(&mut byte) {
        Ok(0) => Some(false),
        Err(error) if error.kind() == ErrorKind::WouldBlock => Some(true),
        _ => None,
    }
}

// A descriptor that a launcher leaves open for writing is closed before the first question
// (`close_inherited`, os/inherited.rs): the shell gives the program a FIFO's writing end as
// descriptor 7, and the test, which holds the reading end, sees the FIFO end while the program
// still waits for its answer. A program that keeps it, as `sleep` does, shows the FIFO held.
#[test]
fn a_descriptor_left_open_by_the_launcher_is_closed_before_the_first_question() {
    use std::os::unix::fs::OpenOptionsExt;
    use std::time::{Duration, Instant};
    let fifo = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("inherited-fifo");
    let _absent = std::fs::remove_file(&fifo);
    let made = Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo runs");
    assert!(made.success());
    let path = fifo.to_str().expect("a path");
    let mut reader = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(&fifo)
        .expect("the reading end");
    let leaked = "exec 7>\"$1\"; exec \"$0\"";
    // The control: a program that keeps every descriptor holds the FIFO.
    let mut keeper = Command::new("sh")
        .args(["-c", &format!("{leaked} 30"), "sleep", path])
        .spawn()
        .expect("sleep runs");
    let deadline = Instant::now() + Duration::from_secs(30);
    while writer_holds(&mut reader) != Some(true) {
        assert!(Instant::now() < deadline, "the shell never opened the FIFO");
        std::thread::sleep(Duration::from_millis(10));
    }
    keeper.kill().expect("sleep ends");
    keeper.wait().expect("sleep ended");
    assert_eq!(writer_holds(&mut reader), Some(false));
    let mut session = Session::start(
        "/bin/sh",
        &[
            "-c",
            &format!("{leaked} decode --ask-secrets"),
            PROGRAM,
            path,
        ],
    );
    session.wait_for_answer_keys();
    assert_eq!(writer_holds(&mut reader), Some(false));
    session.press("\x03");
    let (status, written) = session.end();
    assert_eq!(status, 130, "{written}");
}

// A search keeps its candidates well within the lock budget that Linux gives since 5.16: the
// 2,048 candidates of two forgotten words that it keeps and shows share their pages, where a page
// each took all of 8 MiB and warned that secrets may reach swap. Half of it, 4 MiB, holds them
// whichever way the kernel counts secret memory; a system whose hard limit is lower skips this.
#[cfg(target_os = "linux")]
#[test]
fn a_search_keeps_its_candidates_within_the_lock_budget() {
    if !limits::lock_budget_can_be_set(4096) {
        return;
    }
    let phrase = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("two-forgotten.txt");
    std::fs::write(
        &phrase,
        "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon ? ?\n",
    )
    .expect("a file");
    let output = terminal::colour::plain(&mut Command::new("sh"))
        .args([
            "-c",
            &limits::with_lock_budget(4096),
            PROGRAM,
            "recover-word",
            "--mnemonic-file",
            phrase.to_str().expect("a path"),
        ])
        .stdin(Stdio::null())
        .output()
        .expect("the program runs");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{errors}");
    assert!(
        !errors.contains("did not lock all of this memory"),
        "{errors}"
    );
}
