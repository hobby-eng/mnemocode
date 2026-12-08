//! The second build of a release, from no cache, compared byte for byte with the release folder
//! (`cargo xtask reproducible`).

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use super::{
    CANONICAL_TARGETS, CHECKSUMS, RELEASE_FOLDER, checksum_line, executable_name, listed_files,
    version,
};
use crate::Failure;
use crate::repository::sha256;

/// What the canonical container makes for a release of `version`: each file, with the files the
/// checksum file of its job names, an executable with its notices or the pages' archive alone.
fn canonical_files(version: &str) -> Vec<(String, Vec<String>)> {
    let mut jobs: Vec<Vec<String>> = CANONICAL_TARGETS
        .iter()
        .map(|(target, system)| {
            vec![
                executable_name(target, system, version),
                format!("mnemocode-{version}-{system}-licenses.txt"),
            ]
        })
        .collect();
    jobs.push(vec![format!("mnemocode-{version}-wasm.tar")]);
    jobs.into_iter()
        .flat_map(|named| {
            let checksums = format!("{}.sha256", named[0]);
            let mut files: Vec<(String, Vec<String>)> = named
                .iter()
                .map(|file| (file.clone(), Vec::new()))
                .collect();
            files.push((checksums, named));
            files
        })
        .collect()
}

/// The names of the files in `folder`, sorted; none where it is missing.
fn names_in(folder: &Path) -> Result<Vec<String>, Failure> {
    if !folder.exists() {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)? {
        names.push(entry?.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    Ok(names)
}

/// What is wrong with the rebuilt files `made` and the release folder's `kept` against
/// `expected`, [`canonical_files`]: a file missing from either or one more in the rebuilt folder.
/// The release folder may hold more, such as the macOS files, and lack the checksum files of the
/// jobs, which SHA256SUMS takes over in a release.
fn inventory_problems(
    expected: &[(String, Vec<String>)],
    made: &[String],
    kept: &[String],
) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, named) in expected {
        if !made.contains(name) {
            problems.push(format!("{name} was not rebuilt."));
        }
        if named.is_empty() && !kept.contains(name) {
            problems.push(format!("{name} is not in {RELEASE_FOLDER}/."));
        }
    }
    for name in made {
        if !expected.iter().any(|(file, _)| file == name) {
            problems.push(format!("{name} was rebuilt, though no release holds it."));
        }
    }
    problems
}

/// Rebuilds the canonical files in the pinned container, without Docker's cache, from the bytes of
/// the commit checked out, no other file of the checkout (AUD-017-BLD004): `git archive` gives the
/// build its context through a pipe, so that nothing is unpacked that a failure could leave, and
/// both must succeed (AUD-018-BLD004). Checks that both folders hold every file a release of this
/// version takes, and the rebuilt one no other, then compares them byte for byte, each rebuilt
/// checksum file with the files it names, and the release folder's own checksum files and
/// SHA256SUMS, where it holds them, with what was rebuilt.
pub(crate) fn reproducible(root: &Path) -> Result<(), Failure> {
    let expected = canonical_files(&version(root)?);
    let rebuilt = root.join("dist/rebuilt");
    if rebuilt.exists() {
        fs::remove_dir_all(&rebuilt)?;
    }
    let mut archive = Command::new("git")
        .args(["archive", "--format=tar", "HEAD"])
        .current_dir(root)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| Failure(format!("git could not run: {error}")))?;
    let context = archive
        .stdout
        .take()
        .ok_or_else(|| Failure("git archive gave no output".to_owned()))?;
    let built = Command::new("docker")
        .args([
            "buildx",
            "build",
            "--no-cache",
            "--platform",
            "linux/amd64",
            "--target",
            "artifacts",
            "--output",
            "type=local,dest=dist/rebuilt",
            "-f",
            "packaging/Dockerfile.reproducible",
            "-",
        ])
        .current_dir(root)
        .stdin(Stdio::from(context))
        .status();
    let archived = archive
        .wait()
        .map_err(|error| Failure(format!("git archive did not end: {error}")))?;
    let built = built.map_err(|error| Failure(format!("docker could not run: {error}")))?;
    if !built.success() {
        return Err(Failure(format!("the canonical build failed ({built})")));
    }
    if !archived.success() {
        return Err(Failure(format!("git archive HEAD failed ({archived})")));
    }
    let release = root.join(RELEASE_FOLDER);
    let made = names_in(&rebuilt.join("release"))?;
    let problems = inventory_problems(&expected, &made, &names_in(&release)?);
    if !problems.is_empty() {
        return Err(Failure(problems.join(" ")));
    }
    let mut left_out = Vec::new();
    for (name, named) in &expected {
        let built = fs::read(rebuilt.join("release").join(name))?;
        if named.is_empty() {
            if fs::read(release.join(name))? != built {
                return Err(Failure(format!("{name} differs from the canonical build.")));
            }
            continue;
        }
        let mut sums = String::new();
        for file in named {
            sums.push_str(&checksum_line(&fs::read(release.join(file))?, file));
        }
        if built != sums.as_bytes() {
            return Err(Failure(format!(
                "{name} does not name the files' checksums."
            )));
        }
        // The release folder's own checksum file, where it holds one, is the rebuilt one.
        match fs::read(release.join(name)) {
            Ok(kept) if kept != built => {
                return Err(Failure(format!(
                    "{name} in {RELEASE_FOLDER}/ differs from the canonical one."
                )));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                left_out.push(name.clone());
            }
            Err(error) => return Err(error.into()),
        }
    }
    // SHA256SUMS, where the release folder holds it, gives each file a release holds its hash.
    let sums = release.join(CHECKSUMS);
    let summed = sums.exists();
    if summed {
        let listed = listed_files(&fs::read_to_string(&sums)?)?;
        let missing = unsummed(&expected, &listed, |name| {
            Ok(sha256(&fs::read(release.join(name))?))
        })?;
        if !missing.is_empty() {
            return Err(Failure(format!(
                "{CHECKSUMS} does not give these files their hashes: {}.",
                missing.join(", ")
            )));
        }
    }
    println!(
        "{} files equal, byte for byte, with the checksum files of their jobs.",
        expected.len()
    );
    if !left_out.is_empty() {
        println!(
            "Not in {RELEASE_FOLDER}/, so checked as rebuilt only: {}.",
            left_out.join(", ")
        );
    }
    if !summed {
        println!("No {CHECKSUMS} in {RELEASE_FOLDER}/: none checked.");
    }
    Ok(())
}

/// The files of `expected` that a release holds and that `listed`, SHA256SUMS read, does not give
/// the hash `hash_of` reads; the checksum files of the jobs are left out, as a release drops them
/// (AUD-018 review).
fn unsummed(
    expected: &[(String, Vec<String>)],
    listed: &[(String, String)],
    hash_of: impl Fn(&str) -> Result<String, Failure>,
) -> Result<Vec<String>, Failure> {
    let mut missing = Vec::new();
    for (name, _) in expected.iter().filter(|(_, named)| named.is_empty()) {
        if !listed.contains(&(name.clone(), hash_of(name)?)) {
            missing.push(name.clone());
        }
    }
    Ok(missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both folders must hold every canonical file and the rebuilt one no other; a file missing
    /// from both, or one more, is named (AUD-017-BLD004).
    #[test]
    fn the_rebuilt_files_are_the_release_inventory() {
        let expected = canonical_files("9.9.9");
        let names: Vec<String> = expected.iter().map(|(name, _)| name.clone()).collect();
        assert_eq!(names.len(), 11);
        assert!(names.contains(&"mnemocode-9.9.9-win-x64.exe.sha256".to_owned()));
        let kept: Vec<String> = expected
            .iter()
            .filter(|(_, named)| named.is_empty())
            .map(|(name, _)| name.clone())
            .collect();
        assert!(inventory_problems(&expected, &names, &kept).is_empty());
        let fewer = &names[1..];
        assert_eq!(inventory_problems(&expected, fewer, &kept[1..]).len(), 2);
        let mut more = names.clone();
        more.push("stale.bin".to_owned());
        assert_eq!(inventory_problems(&expected, &more, &kept).len(), 1);
        assert_eq!(inventory_problems(&expected, &[], &[]).len(), 11 + 7);
    }

    /// SHA256SUMS of a published release, which lists the seven files and none of the jobs'
    /// checksum files, passes; a file left out of it or given another hash is named.
    #[test]
    fn sha256sums_gives_each_released_file_its_hash() -> Result<(), Failure> {
        let expected = canonical_files("9.9.9");
        let hash_of = |name: &str| Ok(format!("hash of {name}"));
        let mut listed: Vec<(String, String)> = expected
            .iter()
            .filter(|(_, named)| named.is_empty())
            .map(|(name, _)| (name.clone(), format!("hash of {name}")))
            .collect();
        assert_eq!(listed.len(), 7);
        assert!(unsummed(&expected, &listed, hash_of)?.is_empty());
        let (first, _) = listed.remove(0);
        assert_eq!(
            unsummed(&expected, &listed, hash_of)?,
            std::slice::from_ref(&first)
        );
        listed.push((first.clone(), "another".to_owned()));
        assert_eq!(unsummed(&expected, &listed, hash_of)?, [first]);
        Ok(())
    }
}
