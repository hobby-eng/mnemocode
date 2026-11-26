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
    assert!(report.contains("memory cap"), "{report}");
    for held in [
        "Isolation",
        "no new sockets",
        "no file changes",
        "no reading of the memory",
    ] {
        assert!(report.contains(held), "{held}: {report}");
    }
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
    let mut session = Session::start(PROGRAM, &["self-test"]);
    session.wait_for("no controlling terminal");
    session.wait_for("PASS");
    let (status, written) = session.end();
    assert_eq!(status, 0, "{written}");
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
