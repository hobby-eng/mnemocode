//! The command reference, docs/CLI_REFERENCE.md: each command with its usage, its options and its
//! examples, in short, as its help gives them. A test writes it from the help pages and fails where
//! the file differs, so that it never falls behind the program.

use super::pages::{COMMAND_HELP, TOPIC_HELP};
use super::{BUILT_INS, CommandHelp};

/// The reference, from the repository's root.
const REFERENCE: &str = "docs/CLI_REFERENCE.md";
/// What says to write it again.
const WRITE: &str = "MNEMOCODE_WRITE_REFERENCE";

/// The section of `name`, the command of `page`.
fn command_section(name: &str, page: &CommandHelp) -> String {
    let mut out = format!(
        "\n## `{name}`\n\n{}\n\n```text\nmnemocode {name} {}\n```\n",
        page.summary, page.usage
    );
    for group in page.groups {
        out.push_str(&format!("\n{}\n\n", group.heading));
        for option in group.options.concat() {
            let value = option
                .value
                .map_or_else(String::new, |value| format!(" <{value}>"));
            out.push_str(&format!("- `{}{value}`: {}\n", option.flag, option.summary));
        }
    }
    if !page.examples.is_empty() {
        out.push_str("\nExamples:\n\n```sh\n");
        for (command, what) in page.examples {
            out.push_str(&format!("# {what}\n{command}\n"));
        }
        out.push_str("```\n");
    }
    out
}

/// The whole reference.
fn reference() -> String {
    let mut out = String::from(
        "# Command reference\n\n\
         Each command of `mnemocode` with its usage, options and examples, in short; \
         `mnemocode <command> --help` says more. Written from the program's help by its test \
         (`MNEMOCODE_WRITE_REFERENCE=1 cargo test -p mnemocode-cli --lib command_reference`): \
         do not edit it by hand.\n\n## Commands\n\n",
    );
    for (name, page) in &COMMAND_HELP {
        out.push_str(&format!("- [`{name}`](#{name}): {}\n", page.summary));
    }
    for (name, summary, _) in &BUILT_INS {
        out.push_str(&format!("- `{name}`: {summary}\n"));
    }
    out.push_str("\nTopics, with `mnemocode help <topic>`:\n\n");
    for (name, topic) in &TOPIC_HELP {
        out.push_str(&format!("- `{name}`: {}\n", topic.summary));
    }
    for (name, page) in &COMMAND_HELP {
        out.push_str(&command_section(name, page));
    }
    out
}

/// The reference is the help pages' own; with MNEMOCODE_WRITE_REFERENCE set, it is written again.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "the test reads and writes the reference in the repository"
)]
fn the_command_reference_is_the_help() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(REFERENCE);
    let made = reference();
    if std::env::var_os(WRITE).is_some() {
        std::fs::write(&path, &made).expect("the reference written");
        return;
    }
    let written = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        written == made,
        "{REFERENCE} is not the program's help: run {WRITE}=1 cargo test -p mnemocode-cli --lib command_reference"
    );
}
