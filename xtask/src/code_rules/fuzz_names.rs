//! The fuzz targets the documents name: the `fuzz` row of GATES.md lists each `[[bin]]` of
//! fuzz/Cargo.toml and no other, and TARGETS.md says what each one reads (AUD-017-DOC001).

use std::collections::BTreeSet;
use std::path::Path;

use super::Problems;
use crate::Failure;
use crate::repository::read;

const GATES: &str = "docs/design/architect/GATES.md";
const TARGETS: &str = "docs/audits/TARGETS.md";

/// The names of the `[[bin]]` tables of a manifest.
fn bin_names(manifest: &str) -> BTreeSet<String> {
    manifest
        .split("[[bin]]")
        .skip(1)
        .filter_map(|table| {
            let line = table.lines().find(|line| line.starts_with("name = \""))?;
            Some(
                line.trim_start_matches("name = \"")
                    .trim_end_matches('"')
                    .to_owned(),
            )
        })
        .collect()
}

/// The names in back quotes of the first parenthesis of the `fuzz` row of `gates`.
fn gate_names(gates: &str) -> BTreeSet<String> {
    let row = gates
        .lines()
        .find(|line| line.starts_with("| `fuzz` "))
        .unwrap_or_default();
    let listed = row
        .split_once('(')
        .and_then(|(_, rest)| rest.split_once(')'))
        .map_or("", |(inside, _)| inside);
    listed
        .split(", ")
        .map(|name| name.trim_matches('`').to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

/// The names `gates` and `targets` miss or add, against `manifest`'s.
fn misnamed(manifest: &str, gates: &str, targets: &str) -> Vec<String> {
    let built = bin_names(manifest);
    let listed = gate_names(gates);
    let mut found = Vec::new();
    for name in built.difference(&listed) {
        found.push(format!("{GATES}: the fuzz row does not name `{name}`"));
    }
    for name in listed.difference(&built) {
        found.push(format!(
            "{GATES}: the fuzz row names `{name}`, which fuzz/Cargo.toml does not build"
        ));
    }
    for name in &built {
        if !targets.contains(&format!("`{name}` (")) {
            found.push(format!("{TARGETS}: no `{name}` (what it reads)"));
        }
    }
    found
}

pub(super) fn check(problems: &mut Problems, root: &Path) -> Result<(), Failure> {
    let found = misnamed(
        &read(root, "fuzz/Cargo.toml")?,
        &read(root, GATES)?,
        &read(root, TARGETS)?,
    );
    for message in found {
        problems.report("fuzz/Cargo.toml", 1, "DOC-06", &message);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A target left out of either document, or one named that is not built, is caught.
    #[test]
    fn the_documents_name_every_fuzz_target_and_no_other() {
        let manifest = "[[bin]]\nname = \"text\"\n\n[[bin]]\nname = \"joint\"\n";
        let gates = "| `fuzz` | every target (`text`, `joint`) for 90 seconds |\n";
        let targets = "`text` (typed text), `joint` (shares)";
        assert!(misnamed(manifest, gates, targets).is_empty());
        let short = "| `fuzz` | every target (`text`) for 90 seconds |\n";
        assert_eq!(misnamed(manifest, short, targets).len(), 1);
        let more = "| `fuzz` | every target (`text`, `joint`, `old`) for 90 seconds |\n";
        assert_eq!(misnamed(manifest, more, targets).len(), 1);
        assert_eq!(misnamed(manifest, gates, "`text` (typed text)").len(), 1);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let documents = misnamed(
            &std::fs::read_to_string(root.join("fuzz/Cargo.toml")).unwrap(),
            &std::fs::read_to_string(root.join(GATES)).unwrap(),
            &std::fs::read_to_string(root.join(TARGETS)).unwrap(),
        );
        assert_eq!(documents, Vec::<String>::new());
    }
}
