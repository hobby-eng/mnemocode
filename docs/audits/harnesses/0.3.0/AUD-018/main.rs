//! Public backup format compatibility across the explicit QR and folder paths.

use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn run(program: &Path, folder: &Path) {
    let phrase = format!("{}art", "abandon ".repeat(23));
    fs::write(folder.join("public-24.txt"), format!("{phrase}\n")).expect("public phrase");
    fs::write(
        folder.join("public-dates.txt"),
        "01-01-2000 02-02-2001 03-03-2002 04-04-2003 05-05-2004 06-06-2005 07-07-2006 08-08-2007\n",
    )
    .expect("public dates");
    let run = |arguments: &[&str]| {
        Command::new(program)
            .args(arguments)
            .current_dir(folder)
            .env("NO_COLOR", "1")
            .output()
            .expect("MnemoCode runs")
    };
    let mut failures = 0;
    for (mode, kind) in [("ordinary", ""), ("hidden", "--qr-hidden")] {
        let image = format!("{mode}/backup.png");
        let mut args = vec![
            "encode",
            "--mnemonic-file",
            "public-24.txt",
            "--dates-file",
            "public-dates.txt",
            "--mode",
            "seedshift",
            "--format",
            "english",
            "--repair",
            "6",
            "--qr",
            &image,
        ];
        if !kind.is_empty() {
            args.push(kind);
        }
        let write = run(&args);
        receipt(folder, mode, "encode", &write);
        assert!(
            write.status.success(),
            "writing a compatible public fixture"
        );
        for (path, flag, entry) in [
            ("explicit", "--qr-file", &*image),
            ("folder", "--input-file", mode),
        ] {
            let mut args = vec![
                "decode",
                flag,
                entry,
                "--dates-file",
                "public-dates.txt",
                "--mode",
                "seedshift",
                "--format",
                "english",
                "--repair",
                "6",
            ];
            if path == "folder" {
                args.extend(["--find", "qr"]);
            }
            let read = run(&args);
            receipt(folder, mode, path, &read);
            let output = String::from_utf8_lossy(&read.stdout);
            let restored = read.status.success() && output.lines().any(|line| line == phrase);
            println!(
                "{mode} {path}: exit {:?}, exact restoration {restored}",
                read.status.code()
            );
            failures += usize::from(!restored);
        }
    }
    assert_eq!(
        failures, 0,
        "both explicit and discovery paths must restore both backups"
    );
}

fn receipt(folder: &Path, mode: &str, operation: &str, output: &Output) {
    let name = format!("{mode}-{operation}");
    fs::write(folder.join(format!("{name}.stdout")), &output.stdout).expect("stdout evidence");
    fs::write(folder.join(format!("{name}.stderr")), &output.stderr).expect("stderr evidence");
}

fn main() {
    let mut arguments = std::env::args_os().skip(1);
    let program = fs::canonicalize(arguments.next().expect("audited executable path"))
        .expect("audited executable exists");
    let folder = std::path::PathBuf::from(arguments.next().expect("new fixture folder path"));
    assert!(arguments.next().is_none(), "expected exactly two arguments");
    fs::create_dir(&folder).expect("fixture folder must be new and its parent must exist");
    let folder = fs::canonicalize(folder).expect("fixture folder exists");
    run(&program, &folder);
}
