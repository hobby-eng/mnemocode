//! The examples of docs/CLI.md, run as a reader runs them: from its first public files on, each
//! command ends well and gives the public phrase back. A documented command that the program began
//! to refuse passed every other test (AUD-029-FUN012). Some fifty commands, most of them with cards
//! or a key derivation, so they run at release.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![cfg(unix)]
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test runs the guide's own shell lines on public files in a folder of its own"
)]

mod common;

use std::path::Path;
use std::process::{Command, Stdio};

use common::folder;
use mnemocode::self_check::vectors::PUBLIC_MNEMONIC;

/// What marks an example that needs a release, the network or a build, not the program alone.
const ELSEWHERE: [&str; 3] = ["gpg ", "gh attestation", "cargo xtask"];

/// The shell lines of the guide's examples in their order, a command broken over lines in one; one
/// that asks on the private screen left out.
fn examples() -> Vec<String> {
    include_str!("../../../docs/CLI.md")
        .split("```bash\n")
        .skip(1)
        .filter_map(|rest| Some(rest.split_once("\n```")?.0))
        .filter(|block| !ELSEWHERE.iter().any(|mark| block.contains(mark)))
        .flat_map(|block| {
            let block = block.replace("\\\n", " ");
            block.lines().map(str::to_owned).collect::<Vec<_>>()
        })
        .filter(|line| !line.contains("--ask-secrets"))
        .collect()
}

#[test]
#[ignore = "fifty commands, two minutes in a debug build: they run at release"]
fn every_example_of_the_command_line_guide_works() {
    let lines = examples();
    let restoring = [
        "mnemocode decode",
        "mnemocode sskr-combine",
        "mnemocode recover-",
    ];
    let restores = |line: &&String| restoring.iter().any(|command| line.starts_with(command));
    let count = lines.iter().filter(restores).count();
    assert!(count > 20, "{count}");
    // A mark before what each of them shows.
    let script: Vec<String> = lines
        .iter()
        .map(|line| {
            let mark = if restores(&line) { "echo NEXT; " } else { "" };
            format!("{mark}{line}")
        })
        .collect();
    let folder = folder("guide-commands");
    // The reader's own photograph.
    std::fs::write(
        folder.join("photo.jpg"),
        mnemocode_embroidery::sample::gradient_png(),
    )
    .unwrap();
    let program = Path::new(env!("CARGO_BIN_EXE_mnemocode"));
    let path = std::env::var("PATH").unwrap();
    let output = Command::new("bash")
        .args(["-euxo", "pipefail", "-c", &script.join("\n")])
        .env(
            "PATH",
            format!("{}:{path}", program.parent().unwrap().display()),
        )
        .current_dir(&folder)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    // Each command stands above what it says, the one that failed last.
    let said = String::from_utf8_lossy(&output.stderr);
    let end: Vec<&str> = said.lines().rev().take(12).collect();
    assert!(output.status.success(), "{end:#?}");
    let shown = String::from_utf8_lossy(&output.stdout);
    for (line, part) in lines
        .iter()
        .filter(restores)
        .zip(shown.split("NEXT").skip(1))
    {
        assert!(part.contains(PUBLIC_MNEMONIC), "{line}: {part}");
    }
}
