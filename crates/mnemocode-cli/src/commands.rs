//! The commands of the command line: each with the options it takes and whether it handles a
//! secret, which decides whether it runs behind the gate on its private screen (gate.rs). Each
//! command's module translates its options into library calls and their results into output.

pub(crate) mod asking;
mod backup_check;
pub(crate) mod backup_questions;
pub(crate) mod candidates_file;
pub(crate) mod card_files;
pub(crate) mod card_questions;
mod cards;
mod configure;
pub(crate) mod date_search;
pub(crate) mod decode;
pub(crate) mod encode;
pub(crate) mod encode_questions;
mod found;
pub(crate) mod given;
mod heir_sheet;
pub(crate) mod help;
pub(crate) mod hidden_qr;
mod marked_search;
pub(crate) mod menu_entries;
mod new_backup;
pub(crate) mod output_questions;
pub(crate) mod pattern_folder;
pub(crate) mod pattern_questions;
pub(crate) mod preview;
pub(crate) mod re_encode;
pub(crate) mod recover_date;
pub(crate) mod recover_word;
mod repair_questions;
mod restored_output;
mod saving;
mod searching;
pub(crate) mod self_test;
mod share_output;
mod share_repair;
mod sources;
pub(crate) mod sskr_combine;
pub(crate) mod sskr_export;
pub(crate) mod sskr_split;
pub(crate) mod stitch;
pub(crate) mod table;
mod wallet_options;
pub(crate) mod wallet_question;

use crate::args::{self, Parsed};
use crate::gate::Stop;
use crate::os::Protection;
use crate::output::resolved;

/// The version, as `mnemocode --version` prints it.
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What the command line must know of a command before it runs it.
pub(crate) struct Command {
    /// Its name.
    pub(crate) name: &'static str,
    /// What its private screen is headed with: the menu's name of the task.
    pub(crate) title: &'static str,
    /// The options it takes, by the groups they are kept in.
    pub(crate) options: &'static [&'static [&'static str]],
    /// Whether it takes or shows a secret: it then runs behind the gate, on the private screen.
    pub(crate) secret: bool,
    /// What runs it.
    pub(crate) run: Run,
    /// Whether the answers on its private screen may name the folders it saves into.
    pub(crate) asks_outputs: Option<fn(&Parsed) -> bool>,
    /// The checks of its own options that read no secret, run before its outputs are made, so that
    /// a mistyped option leaves no file behind; none where there are none to run early.
    pub(crate) check: Option<Check>,
}

/// A command's early checks of its options.
pub(crate) type Check = fn(&Parsed) -> Result<(), Stop>;

/// What runs a command.
#[derive(Clone, Copy)]
pub(crate) enum Run {
    /// A command that goes by its options.
    Options(fn(&Parsed) -> Result<(), Stop>),
    /// A command whose answers name the files it saves, which rules its writes before the seed
    /// phrase.
    Ruling(fn(&Parsed, &mut Protection) -> Result<(), Stop>),
    /// The self-test, which writes in a temporary folder and reports what protects the process.
    SelfTest(fn(&mut Protection) -> Result<(), Stop>),
}

/// Settings shared by creating a backup and creating a replacement backup.
const BACKUP_OPTIONS: &[&[&str]] = &[
    &encode::SHARED_OPTIONS,
    &encode::SSKR_ONLY_OPTIONS,
    &encode::OWN_OPTIONS,
    &sskr_split::ENCODE_PLAIN_ONLY_OPTIONS,
    &cards::CARD_OPTIONS,
];

/// Every command, in the order the help lists them.
pub(crate) const COMMANDS: [Command; 14] = [
    Command {
        name: "qr-open",

        title: "Read a hidden QR record",
        options: &[&hidden_qr::OPEN_OPTIONS],
        secret: true,
        run: Run::Options(hidden_qr::open),
        asks_outputs: None,
        check: Some(hidden_qr::check_open),
    },
    Command {
        name: "qr-hide",

        title: "Hide a record in a QR code",
        options: &[&hidden_qr::OPTIONS],
        secret: true,
        run: Run::Options(hidden_qr::run),
        asks_outputs: None,
        check: Some(hidden_qr::check),
    },
    Command {
        name: "encode",

        title: "Encode",
        options: &[&configure::OPTIONS],
        secret: true,
        run: Run::Ruling(encode::run),
        asks_outputs: Some(configure::asks_options),
        check: Some(encode::check),
    },
    Command {
        name: "decode",

        title: "Decode",
        options: &[&decode::OPTIONS],
        secret: true,
        run: Run::Options(decode::run),
        asks_outputs: None,
        check: None,
    },
    Command {
        name: "re-encode",

        title: "Re-encode",
        options: &[
            &re_encode::OLD_OPTIONS,
            &wallet_options::WALLET_EVIDENCE_OPTIONS,
        ],
        secret: true,
        run: Run::Ruling(re_encode::run),
        asks_outputs: Some(re_encode::asks_new_backup),
        check: Some(re_encode::check),
    },
    Command {
        name: "recover-date",

        title: "Recovery",
        options: &[&recover_date::OPTIONS],
        secret: true,
        run: Run::Options(recover_date::run),
        asks_outputs: None,
        check: Some(recover_date::check),
    },
    Command {
        name: "recover-word",

        title: "Recovery",
        options: &[&recover_word::OPTIONS],
        secret: true,
        run: Run::Ruling(recover_word::run),
        asks_outputs: Some(recover_word::offers_candidate_list),
        check: Some(recover_word::check),
    },
    Command {
        name: "sskr-combine",

        title: "Restore from shares",
        options: &[&sskr_combine::OPTIONS],
        secret: true,
        run: Run::Options(sskr_combine::run),
        asks_outputs: None,
        check: Some(sskr_combine::check),
    },
    Command {
        name: "sskr-export",

        title: "Restore from shares",
        options: &[
            &sskr_export::OPTIONS,
            &wallet_options::WALLET_EVIDENCE_OPTIONS,
            &cards::CARD_OPTIONS,
            &["card-layout"],
        ],
        secret: true,
        run: Run::Options(sskr_export::run),
        asks_outputs: None,
        check: Some(sskr_export::check),
    },
    Command {
        name: "sskr-split",

        title: "Split into shares",
        options: &[&sskr_split::OPTIONS, &cards::CARD_OPTIONS, &["card-layout"]],
        secret: true,
        run: Run::Options(sskr_split::run),
        asks_outputs: None,
        check: Some(sskr_split::check),
    },
    Command {
        name: "stitch",

        title: "Embroidery",
        options: &[&configure::OPTIONS, &stitch::OPTIONS],
        secret: true,
        run: Run::Ruling(stitch::run),
        asks_outputs: Some(configure::asks_options),
        check: Some(stitch::check),
    },
    Command {
        name: "preview",

        title: "Preview cards",
        options: &[&preview::OPTIONS],
        secret: false,
        run: Run::Options(preview::run),
        asks_outputs: None,
        check: None,
    },
    Command {
        name: "table",

        title: "Word lookup",
        options: &[&table::OPTIONS],
        secret: false,
        run: Run::Options(table::run),
        asks_outputs: None,
        check: None,
    },
    Command {
        name: "self-test",

        title: "Self-test",
        options: &[],
        secret: false,
        run: Run::SelfTest(self_test::run),
        asks_outputs: None,
        check: None,
    },
];

/// The command named `name`.
pub(crate) fn named(name: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|command| command.name == name)
}

/// Checks `parsed` against `command`'s options and its file sources.
pub(crate) fn check_options(command: &Command, parsed: &Parsed) -> Result<(), Stop> {
    let mut options: Vec<&str> = command.options.iter().copied().flatten().copied().collect();
    if matches!(command.name, "encode" | "re-encode") {
        options.extend(BACKUP_OPTIONS.iter().copied().flatten().copied());
    }
    // Re-encode takes its phrase from the old backup, never typed or read from a file.
    if command.name == "re-encode" {
        options.retain(|&option| !matches!(option, "mnemonic" | "mnemonic-file"));
    }
    args::assert_allowed(parsed, command.name, &options)?;
    if matches!(command.name, "encode" | "stitch") {
        configure::check_options(parsed)?;
    }
    args::assert_private_file_sources(parsed)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every option of every command has a name for the sentences that refuse it (AUD-028-UI001).
    #[test]
    fn each_option_of_each_command_is_named_in_sentences() {
        let own = COMMANDS.iter().flat_map(|command| command.options);
        for option in own.chain(BACKUP_OPTIONS).copied().flatten() {
            assert_ne!(args::option_label(option), "unknown option", "--{option}");
        }
    }

    /// Where a share is typed for the codes, every option of Decode goes on to the restore, has
    /// given the text already, or is said to be left out (AUD-028-UI006).
    #[test]
    fn each_option_of_decode_reaches_the_restore_or_is_said_left_out() {
        let read_already = ["find", "input", "input-file", "qr-file", "input-kind"];
        for option in decode::OPTIONS {
            let taken = sskr_combine::OPTIONS.contains(&option);
            let said = decode::NOT_FOR_SHARES.contains(&option);
            let read = read_already.contains(&option);
            assert_eq!(
                usize::from(taken) + usize::from(said) + usize::from(read),
                1,
                "--{option}"
            );
        }
        for option in decode::NOT_FOR_SHARES {
            assert!(decode::OPTIONS.contains(&option), "--{option}");
        }
    }
}
