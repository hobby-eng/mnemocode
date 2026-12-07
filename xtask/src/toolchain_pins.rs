//! Gate `toolchain-pins`: the Rust of the canonical build (packaging/Dockerfile.reproducible) is
//! the one rust-toolchain.toml pins, with the targets its offline step builds, and the
//! wasm-bindgen CLI that the image and CI install is the version of the library in Cargo.toml and
//! the one the page build is written for (wasm.rs). A build in the image with another Rust fetches
//! it, and the offline step then lacks its targets. Only active lines count, comments left out:
//! the Rust and its targets are the arguments of the one rustup-init that installs it, and every
//! other pin is read from its one line.

use std::path::Path;

use crate::repository::read;
use crate::{Failure, report};

const DOCKERFILE: &str = "packaging/Dockerfile.reproducible";

/// The targets the image's offline build needs from its Rust.
const IMAGE_TARGETS: [&str; 3] = [
    "wasm32-unknown-unknown",
    "aarch64-unknown-linux-gnu",
    "x86_64-pc-windows-gnu",
];

/// The value of `key = "…"` on its own line of `text`, as in rust-toolchain.toml and Cargo.toml.
fn quoted_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let rest = line
            .trim()
            .strip_prefix(key)?
            .trim_start()
            .strip_prefix('=')?;
        let value = rest.trim().strip_prefix('"')?;
        value.split('"').next()
    })
}

/// The lines of `text` that act: none that a `#` or a `//` begins, as a comment.
fn active(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|line| {
        let line = line.trim_start();
        !line.starts_with('#') && !line.starts_with("//")
    })
}

/// The commands of a Dockerfile's active lines, a line that ends with `\` joined to the next and
/// each `&&` beginning a command, as words, without a leading `RUN`.
fn commands(text: &str) -> Vec<Vec<String>> {
    let mut joined = String::new();
    for line in active(text) {
        match line.trim_end().strip_suffix('\\') {
            Some(start) => joined.push_str(start),
            None => {
                joined.push_str(line);
                joined.push('\n');
            }
        }
        joined.push(' ');
    }
    joined
        .split(['\n', '&'])
        .map(|command| {
            let mut words: Vec<String> = command.split_whitespace().map(str::to_owned).collect();
            if words.first().is_some_and(|first| first == "RUN") {
                words.remove(0);
            }
            words
        })
        .filter(|words| !words.is_empty())
        .collect()
}

/// Each value that follows `flag` among `words`.
fn values_of<'a>(words: &'a [String], flag: &str) -> Vec<&'a str> {
    words
        .windows(2)
        .filter(|pair| pair.first().is_some_and(|word| word == flag))
        .filter_map(|pair| pair.get(1).map(String::as_str))
        .collect()
}

/// The problems of the image's rustup-init: one active install, of `channel`, with every target.
fn rustup_problems(docker: &str, channel: &str) -> Vec<String> {
    let installs: Vec<Vec<String>> = commands(docker)
        .into_iter()
        .filter(|words| {
            words
                .first()
                .is_some_and(|first| first.ends_with("rustup-init"))
                && words.iter().any(|word| word == "-y")
        })
        .collect();
    let [install] = installs.as_slice() else {
        return vec![format!(
            "{DOCKERFILE}: {} active rustup-init installs, where one must be",
            installs.len()
        )];
    };
    let mut found = Vec::new();
    if values_of(install, "--default-toolchain") != [channel] {
        found.push(format!(
            "{DOCKERFILE}: rustup-init installs not `--default-toolchain {channel}` alone"
        ));
    }
    let targets = values_of(install, "--target");
    for target in IMAGE_TARGETS {
        if !targets.contains(&target) {
            found.push(format!(
                "{DOCKERFILE}: rustup-init installs no `--target {target}`"
            ));
        }
    }
    found
}

/// What each file must say for the pins `channel` (Rust) and `bindgen` (wasm-bindgen, without its
/// `=`): the one active line that holds the key, which must hold the value.
fn expected(channel: &str, bindgen: &str) -> Vec<(&'static str, &'static str, String)> {
    vec![
        (
            DOCKERFILE,
            "rustc --version",
            format!("= \"rustc {channel}\""),
        ),
        (
            DOCKERFILE,
            "cargo install wasm-bindgen-cli",
            format!("--version {bindgen} --locked"),
        ),
        (
            DOCKERFILE,
            "wasm-bindgen --version",
            format!("= \"wasm-bindgen {bindgen}\""),
        ),
        (
            ".github/workflows/ci.yml",
            "cargo install wasm-bindgen-cli",
            format!("--version {bindgen} --locked"),
        ),
        (
            "xtask/src/wasm.rs",
            "const WASM_BINDGEN",
            format!("\"wasm-bindgen {bindgen}\";"),
        ),
    ]
}

/// The problems of the pins, each naming the file and what it lacks.
fn problems(toolchain: &str, manifest: &str, read: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let Some(channel) = quoted_value(toolchain, "channel") else {
        return vec!["rust-toolchain.toml names no channel".to_owned()];
    };
    let Some(bindgen) = quoted_value(manifest, "wasm-bindgen") else {
        return vec!["Cargo.toml pins no wasm-bindgen".to_owned()];
    };
    let bindgen = bindgen.trim_start_matches('=');
    let mut found = match read(DOCKERFILE) {
        Some(docker) => rustup_problems(&docker, channel),
        None => vec![format!("{DOCKERFILE}: unreadable")],
    };
    found.extend(
        expected(channel, bindgen)
            .into_iter()
            .filter_map(|(file, key, value)| {
                let Some(text) = read(file) else {
                    return Some(format!("{file}: unreadable"));
                };
                let lines: Vec<&str> = active(&text).filter(|line| line.contains(key)).collect();
                match lines.as_slice() {
                    [line] if line.contains(&value) => None,
                    [_] => Some(format!("{file}: `{key}` without `{value}`")),
                    [] => Some(format!("{file}: no active line with `{key}`")),
                    _ => Some(format!("{file}: more than one active line with `{key}`")),
                }
            }),
    );
    found
}

/// Runs the gate.
pub(crate) fn run(root: &Path) -> Result<(), Failure> {
    let toolchain = read(root, "rust-toolchain.toml")?;
    let manifest = read(root, "Cargo.toml")?;
    let found = problems(&toolchain, &manifest, |file| read(root, file).ok());
    report(
        &found,
        "toolchain-pins: a pin disagrees with rust-toolchain.toml or Cargo.toml",
        "toolchain-pins: Rust and wasm-bindgen agree everywhere",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOOLCHAIN: &str = "[toolchain]\nchannel = \"1.100.1\"\n";
    const MANIFEST: &str = "serde = \"=1\"\nwasm-bindgen = \"=0.2.129\"\n";

    /// A Dockerfile in the shape of the image's: the download, the install with its targets, the
    /// CLI and the checks, one RUN.
    fn docker(rust: &str, targets: &str, bindgen: &str) -> String {
        format!(
            "# the toolchain\nRUN curl -o /tmp/rustup-init https://example.invalid/rustup-init \\\n    \
             && /tmp/rustup-init -y --profile minimal --default-toolchain {rust} \\\n         \
             {targets} \\\n    && cargo install wasm-bindgen-cli --version {bindgen} --locked \\\n    \
             && test \"$(rustc --version | cut -d ' ' -f 1-2)\" = \"rustc {rust}\" \\\n    \
             && test \"$(wasm-bindgen --version)\" = \"wasm-bindgen {bindgen}\"\n"
        )
    }

    const TARGETS: &str = "--target wasm32-unknown-unknown --target aarch64-unknown-linux-gnu \
                           --target x86_64-pc-windows-gnu";

    fn files(docker: String, bindgen: &str) -> impl Fn(&str) -> Option<String> {
        let ci = format!("run: cargo install wasm-bindgen-cli --version {bindgen} --locked\n");
        let wasm = format!("const WASM_BINDGEN: &str = \"wasm-bindgen {bindgen}\";\n");
        move |file| match file {
            DOCKERFILE => Some(docker.clone()),
            ".github/workflows/ci.yml" => Some(ci.clone()),
            "xtask/src/wasm.rs" => Some(wasm.clone()),
            _ => None,
        }
    }

    fn found(docker: String, bindgen: &str) -> Vec<String> {
        problems(TOOLCHAIN, MANIFEST, files(docker, bindgen))
    }

    #[test]
    fn pins_that_agree_pass() {
        let docker = docker("1.100.1", TARGETS, "0.2.129");
        assert_eq!(found(docker, "0.2.129"), Vec::<String>::new());
    }

    #[test]
    fn an_older_rust_in_the_image_is_named() {
        let problems = found(docker("1.99.1", TARGETS, "0.2.129"), "0.2.129");
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(
            problems
                .iter()
                .all(|problem| problem.starts_with("packaging/"))
        );
    }

    #[test]
    fn another_wasm_bindgen_anywhere_is_named() {
        let problems = found(docker("1.100.1", TARGETS, "0.2.130"), "0.2.130");
        assert_eq!(problems.len(), 4, "{problems:?}");
    }

    /// A right pin in a comment does not stand for a wrong one that acts; a target counts only as
    /// an argument of the install, whole: not with a suffix, and not in another command.
    #[test]
    fn only_the_install_s_own_arguments_count() {
        let commented = docker("1.99.1", TARGETS, "0.2.129")
            + "# && /tmp/rustup-init -y --default-toolchain 1.100.1\n";
        let problems = found(commented, "0.2.129");
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("not `--default-toolchain"))
        );
        let suffixed = TARGETS.replace("aarch64-unknown-linux-gnu", "aarch64-unknown-linux-gnux");
        let problems = found(docker("1.100.1", &suffixed, "0.2.129"), "0.2.129");
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("aarch64-unknown-linux-gnu`"),
            "{problems:?}"
        );
        let elsewhere = docker(
            "1.100.1",
            "--target wasm32-unknown-unknown --target aarch64-unknown-linux-gnu",
            "0.2.129",
        ) + "RUN cargo build --target x86_64-pc-windows-gnu\n";
        let problems = found(elsewhere, "0.2.129");
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("x86_64-pc-windows-gnu"),
            "{problems:?}"
        );
        let twice = docker("1.100.1", TARGETS, "0.2.129") + "RUN /tmp/rustup-init -y\n";
        let problems = found(twice, "0.2.129");
        assert!(
            problems[0].contains("2 active rustup-init installs"),
            "{problems:?}"
        );
    }
}
