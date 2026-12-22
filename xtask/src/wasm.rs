//! The WebAssembly file of each wallet-tools page (ADR 0007, ARCHITECTURE.md §9). `wasm build`
//! writes each page's files from wasm-profiles.json, the glue with `initSync` only and no builder's
//! directory in them; `wasm verify` checks hashes, glue, exports and imports in wasmi, and the
//! probe checks (`probe`).

mod probe;
pub(crate) mod reference;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::code_rules::deps::WASM_TARGET;
use crate::repository::{read, sha256};
use crate::{Failure, output_of, report};

/// The wasm-bindgen that the glue's removals are written for.
const WASM_BINDGEN: &str = "wasm-bindgen 0.2.130";

/// What the WebAssembly is built without: reference types, which Rust has on by default. With them
/// wasm-bindgen, since 0.2.130 also for a stripped file, would hold a page's objects in a table of
/// the instance and not in the glue, whose own table the checks here run (probe.rs).
const WITHOUT_REFERENCE_TYPES: &str = "-Ctarget-feature=-reference-types";
const MANIFEST: &str = "modules.json";
/// Hex digits of the build id: 64 bits, enough to tell builds apart.
const BUILD_ID_DIGITS: usize = 16;
/// Code that could reach the network or load a file by URL: none may remain in a page's glue.
const NETWORK_CODE: [&str; 7] = [
    "fetch(",
    "XMLHttpRequest",
    "WebSocket",
    "EventSource",
    "sendBeacon",
    "import.meta",
    "import(",
];
/// The release targets whose rustflags get the remapping, the computer's own among them.
const REMAPPED_TARGETS: [&str; 6] = [
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-pc-windows-gnu",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "wasm32-unknown-unknown",
];

/// One page's profile: the binding's browser-* modules and the library's unit features.
#[derive(Clone, Debug)]
pub(crate) struct Profile {
    pub(crate) modules: Vec<String>,
    pub(crate) units: Vec<String>,
}

impl Profile {
    /// The cargo features: its modules as browser-<module>, then its units.
    pub(crate) fn features(&self) -> Vec<String> {
        self.modules
            .iter()
            .map(|module| format!("browser-{module}"))
            .chain(self.units.iter().cloned())
            .collect()
    }
}

/// An edition and a page: lower-case words joined by hyphens, one slash between them.
fn valid_name(name: &str) -> bool {
    let word = |part: &str| {
        !part.is_empty()
            && part.split('-').all(|piece| {
                !piece.is_empty()
                    && piece
                        .bytes()
                        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            })
    };
    matches!(name.split_once('/'), Some((edition, page)) if word(edition) && word(page))
}

fn strings(value: &Value) -> Option<Vec<String>> {
    value.as_array().map(|items| {
        items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    })
}

/// Every profile of wasm-profiles.json, by name.
pub(crate) fn profiles(root: &Path) -> Result<Vec<(String, Profile)>, Failure> {
    let data = crate::repository::json(root, "wasm-profiles.json")?;
    let mut all = Vec::new();
    for (name, profile) in data["profiles"].as_object().into_iter().flatten() {
        if !valid_name(name) {
            return Err(Failure(format!(
                "wasm-profiles.json: bad profile name {name}"
            )));
        }
        let (Some(modules), Some(units)) =
            (strings(&profile["modules"]), strings(&profile["units"]))
        else {
            return Err(Failure(format!(
                "wasm-profiles.json: {name} needs modules and units"
            )));
        };
        all.push((name.clone(), Profile { modules, units }));
    }
    Ok(all)
}

/// The binding's browser-* features, as its manifest declares them.
pub(crate) fn binding_modules(root: &Path) -> Result<Vec<String>, Failure> {
    let manifest = read(root, "crates/mnemocode-wasm/Cargo.toml")?;
    let features = manifest.split("\n[features]\n").nth(1).unwrap_or_default();
    let features = features.split("\n[").next().unwrap_or_default();
    Ok(features
        .lines()
        .filter_map(|line| line.split_once('=').map(|(name, _)| name.trim()))
        .filter(|name| name.starts_with("browser-"))
        .map(str::to_owned)
        .collect())
}

/// The remapping flags for the builder's directories, and [`WITHOUT_REFERENCE_TYPES`] for the
/// WebAssembly; refused where RUSTFLAGS would replace them.
pub(crate) fn remapped_rustflags(root: &Path) -> Result<Vec<(String, String)>, Failure> {
    if std::env::var_os("RUSTFLAGS").is_some()
        || std::env::var_os("CARGO_ENCODED_RUSTFLAGS").is_some()
    {
        return Err(Failure(
            "RUSTFLAGS or CARGO_ENCODED_RUSTFLAGS is set and would replace the remapping of the builder's directories; unset it for a release build".to_owned(),
        ));
    }
    let home = std::env::home_dir().unwrap_or_default();
    let cargo_home = std::env::var_os("CARGO_HOME").map_or_else(|| home.join(".cargo"), Into::into);
    let rustup_home =
        std::env::var_os("RUSTUP_HOME").map_or_else(|| home.join(".rustup"), Into::into);
    // rustc applies the last prefix that matches, so the repository comes first.
    let mut flags = String::new();
    for (directory, name) in [
        (root.to_path_buf(), "mnemocode"),
        (cargo_home, "cargo"),
        (rustup_home, "rustup"),
    ] {
        let text = directory.to_string_lossy().trim_end_matches('/').to_owned();
        if text.contains(char::is_whitespace) {
            return Err(Failure(format!(
                "Cannot remap a directory whose name has a space: {text}"
            )));
        }
        if !flags.is_empty() {
            flags.push(' ');
        }
        let _infallible = write!(flags, "--remap-path-prefix={text}={name}");
    }
    Ok(REMAPPED_TARGETS
        .iter()
        .map(|triple| {
            let variable = format!(
                "CARGO_TARGET_{}_RUSTFLAGS",
                triple.to_uppercase().replace('-', "_")
            );
            let current = std::env::var(&variable).unwrap_or_default();
            let flags = if *triple == WASM_TARGET {
                format!("{flags} {WITHOUT_REFERENCE_TYPES}")
            } else {
                flags.clone()
            };
            let value = if current.contains(&flags) {
                current
            } else if current.is_empty() {
                flags
            } else {
                format!("{current} {flags}")
            };
            (variable, value)
        })
        .collect())
}

/// What cargo says of the workspace.
pub(crate) fn metadata(root: &Path) -> Result<Value, Failure> {
    serde_json::from_str(&output_of(
        root,
        "cargo",
        &["metadata", "--locked", "--no-deps", "--format-version", "1"],
    )?)
    .map_err(|error| Failure(format!("cargo metadata: {error}")))
}

/// The folder that cargo builds into.
pub(crate) fn target_folder(root: &Path) -> Result<PathBuf, Failure> {
    let metadata = metadata(root)?;
    Ok(Path::new(metadata["target_directory"].as_str().unwrap_or("target")).to_path_buf())
}

/// Builds the file of the profile `name`.
pub(crate) fn build(root: &Path, name: &str) -> Result<(), Failure> {
    let profile = profiles(root)?
        .into_iter()
        .find(|(known, _)| known == name)
        .map(|(_, profile)| profile)
        .ok_or_else(|| Failure(format!("wasm-profiles.json has no profile {name}")))?;
    let found = output_of(root, "wasm-bindgen", &["--version"])?;
    if found.trim() != WASM_BINDGEN {
        return Err(Failure(format!(
            "Expected {WASM_BINDGEN}, found {}",
            found.trim()
        )));
    }
    let features = profile.features().join(",");
    let mut cargo = Command::new("cargo");
    cargo.current_dir(root).args([
        "rustc",
        "--locked",
        "--profile",
        "wasm",
        "-p",
        "mnemocode-wasm",
        "--lib",
        "--target",
        WASM_TARGET,
        "--no-default-features",
    ]);
    if !features.is_empty() {
        cargo.args(["--features", &features]);
    }
    cargo
        .args(["--crate-type", "cdylib"])
        .envs(remapped_rustflags(root)?);
    let status = cargo.status()?;
    if !status.success() {
        return Err(Failure(format!(
            "the WebAssembly of {name} did not build ({status})"
        )));
    }
    let target = target_folder(root)?;
    let out = root.join("dist/wasm").join(name);
    if out.exists() {
        std::fs::remove_dir_all(&out)?;
    }
    std::fs::create_dir_all(&out)?;
    let built = target.join(WASM_TARGET).join("wasm/mnemocode_wasm.wasm");
    let status = Command::new("wasm-bindgen")
        .arg(&built)
        .args(["--target", "web", "--out-name", "mnemocode", "--out-dir"])
        .arg(&out)
        .status()?;
    if !status.success() {
        return Err(Failure(format!(
            "wasm-bindgen failed for {name} ({status})"
        )));
    }
    let glue = out.join("mnemocode.js");
    let declarations = out.join("mnemocode.d.ts");
    std::fs::write(&glue, offline_glue(&std::fs::read_to_string(&glue)?)?)?;
    std::fs::write(
        &declarations,
        offline_declarations(&std::fs::read_to_string(&declarations)?)?,
    )?;
    // Nothing loads the file by the name wasm-bindgen gives it; its declarations are internals.
    std::fs::rename(out.join("mnemocode_bg.wasm"), out.join("mnemocode.wasm"))?;
    std::fs::remove_file(out.join("mnemocode_bg.wasm.d.ts"))?;
    write_manifest(root, &out, name, &profile)?;
    println!("Built dist/wasm/{name}");
    Ok(())
}

/// The word that the bytes of a file show of a part they must leave out (CORE-31): a module by a
/// text only it holds, a design by its id, a coin by the name its texts give it; a coin's id, such
/// as `tron` in the word `strong`, tells nothing.
fn word_of_part(part: &str) -> Option<&str> {
    match part {
        "cards" => Some("VECTOR STUDIO"),
        "sskr" => Some("ur:sskr/"),
        "coin-bitcoin" => Some("Bitcoin"),
        "coin-bitcoin-cash" => Some("Bitcoin Cash"),
        "coin-cosmos" => Some("Cosmos"),
        "coin-dash" => Some("Dash"),
        "coin-dogecoin" => Some("Dogecoin"),
        "coin-ethereum" => Some("Ethereum"),
        "coin-ethereum-classic" => Some("Ethereum Classic"),
        "coin-injective" => Some("Injective"),
        "coin-litecoin" => Some("Litecoin"),
        "coin-tron" => Some("Tron"),
        "coin-xrp" => Some("XRP"),
        "coin-zcash" => Some("Zcash"),
        _ => part.strip_prefix("template-"),
    }
}

/// Whether `bytes` hold `word`, apart from BIP32's key of every master key, which names Bitcoin in
/// every build.
fn holds_word(bytes: &[u8], word: &str) -> bool {
    bytes
        .windows(word.len())
        .enumerate()
        .any(|(at, window)| window == word.as_bytes() && !bytes[at..].starts_with(b"Bitcoin seed"))
}

/// The problems of the file `bytes` of the profile `name`: a word of a part that another profile
/// holds and it leaves out.
fn left_out_problems(
    name: &str,
    bytes: &[u8],
    profile: &Profile,
    all: &[(String, Profile)],
) -> Vec<String> {
    let parts = all
        .iter()
        .flat_map(|(_, other)| other.modules.iter().chain(&other.units));
    let mut seen: Vec<&String> = Vec::new();
    let mut problems = Vec::new();
    for part in parts {
        let held = profile.modules.contains(part) || profile.units.contains(part);
        if held || seen.contains(&part) {
            continue;
        }
        seen.push(part);
        if let Some(word) = word_of_part(part)
            && holds_word(bytes, word)
        {
            problems.push(format!(
                "{name}: holds {word} of {part}, which it leaves out"
            ));
        }
    }
    problems
}

/// Builds every profile's file.
pub(crate) fn build_all(root: &Path) -> Result<(), Failure> {
    let all = profiles(root)?;
    // A page of no profile that an earlier build left would be checked and packed as one.
    for name in stale_pages(root, &all)? {
        std::fs::remove_dir_all(root.join("dist/wasm").join(name))?;
    }
    for (name, _) in all {
        build(root, &name)?;
    }
    Ok(())
}

/// `text` without the part from `start` up to, not including, `end`; each found exactly once.
fn remove_section(text: &str, start: &str, end: &str) -> Result<String, Failure> {
    let from = text
        .find(start)
        .filter(|&from| text.matches(start).count() == 1 && text[from..].contains(end));
    let Some(from) = from else {
        return Err(Failure(format!(
            "glue: \"{}\" up to \"{}\" not found exactly once",
            start.trim(),
            end.trim()
        )));
    };
    let to = from + start.len() + text[from + start.len()..].find(end).unwrap_or(0);
    Ok(format!("{}{}", &text[..from], &text[to..]))
}

/// `text` with `find`, which must occur exactly once, replaced.
fn replace_once(text: &str, find: &str, replacement: &str) -> Result<String, Failure> {
    if text.matches(find).count() != 1 {
        return Err(Failure(format!(
            "glue: \"{}\" not found exactly once",
            find.trim()
        )));
    }
    Ok(text.replacen(find, replacement, 1))
}

/// The glue without the network loader and the asynchronous start, keeping initSync.
fn offline_glue(glue: &str) -> Result<String, Failure> {
    let async_export = "\nexport { initSync, __wbg_init as default };";
    let mut text = remove_section(glue, "\nasync function __wbg_load", "\nfunction initSync")?;
    text = remove_section(&text, "\nlet __wbg_init_promise;", async_export)?;
    text = replace_once(&text, async_export, "\nexport { initSync };")?;
    if text.contains("__wbg_init.__wbindgen_wasm_module = module;") {
        text = replace_once(
            &text,
            "__wbg_init.__wbindgen_wasm_module = module;",
            "initSync.__wbindgen_wasm_module = module;",
        )?;
    }
    if let Some(left) = network_code_in(&text) {
        return Err(Failure(format!("glue: network code left: {left}")));
    }
    let kept = functions_in(&text);
    if let Some(name) = functions_in(glue)
        .into_iter()
        .find(|name| !kept.contains(name) && names_word(&text, name))
    {
        return Err(Failure(format!(
            "glue: {name}, whose function was removed, is still referenced"
        )));
    }
    Ok(text)
}

/// Whether `character` may stand in a JavaScript name.
fn name_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == '$'
}

/// The functions `text` declares: `function name(`, `async function name(` among them.
fn functions_in(text: &str) -> Vec<&str> {
    text.match_indices("function ")
        .filter_map(|(at, found)| {
            let rest = &text[at + found.len()..];
            let end = rest
                .find(|c: char| !name_character(c))
                .unwrap_or(rest.len());
            (end > 0).then(|| &rest[..end])
        })
        .collect()
}

/// Whether `text` names `name` as a word of its own.
fn names_word(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        !before.is_some_and(name_character) && !after.is_some_and(name_character)
    })
}

/// The declarations without the documented asynchronous start, which ends the file.
fn offline_declarations(declarations: &str) -> Result<String, Failure> {
    let start = declarations
        .rfind("export default function __wbg_init")
        .ok_or_else(|| Failure("declarations: the asynchronous start was not found".to_owned()))?;
    let documentation = declarations[..start].rfind("\n/**").ok_or_else(|| {
        Failure("declarations: the asynchronous start's documentation was not found".to_owned())
    })?;
    let rest = declarations[start..].trim_end();
    if rest.lines().count() != 1 || !rest.ends_with(';') {
        return Err(Failure(
            "declarations: more follows the asynchronous start".to_owned(),
        ));
    }
    Ok(format!("{}\n", declarations[..documentation].trim_end()))
}

/// The first network code `text` holds, `fetch (` with a space included.
fn network_code_in(text: &str) -> Option<&'static str> {
    let squeezed: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" (", "(");
    NETWORK_CODE
        .into_iter()
        .find(|code| squeezed.contains(code))
}

/// The names of a page's files beside modules.json, sorted.
fn page_files(folder: &Path) -> Result<Vec<String>, Failure> {
    let mut names: Vec<String> = std::fs::read_dir(folder)?
        .filter_map(|entry| {
            entry
                .ok()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
        })
        .filter(|file| file != MANIFEST)
        .collect();
    names.sort();
    Ok(names)
}

/// modules.json beside a page's files: version, build id, profile and each file's SHA-256.
fn write_manifest(
    root: &Path,
    folder: &Path,
    name: &str,
    profile: &Profile,
) -> Result<(), Failure> {
    let manifest = expected_manifest(root, folder, name, profile)?;
    let text =
        serde_json::to_string_pretty(&manifest).map_err(|error| Failure(error.to_string()))?;
    std::fs::write(folder.join(MANIFEST), format!("{text}\n"))?;
    Ok(())
}

/// The files of a page, beside modules.json, in order.
const PAGE_FILES: [&str; 3] = ["mnemocode.d.ts", "mnemocode.js", "mnemocode.wasm"];

/// What is wrong with the folder of the page `name`: a folder on its way from dist that is a link
/// or no folder, a file other than a page's, one that is not a regular file, or a modules.json
/// other than the one its files and `profile` make, whatever field differs: version, build id,
/// profile, modules, units, files, or one more (AUD-017-BLD006). Nothing is read before the
/// folders and files are found to be what they should, so that no link is followed and no pipe
/// waited on, and the archive gets what was checked (AUD-018-BLD003).
fn manifest_problems(root: &Path, name: &str, profile: &Profile) -> Result<Vec<String>, Failure> {
    let mut folder = root.to_path_buf();
    let mut shown = String::new();
    for part in ["dist", "wasm"].into_iter().chain(name.split('/')) {
        folder.push(part);
        shown = if shown.is_empty() {
            part.to_owned()
        } else {
            format!("{shown}/{part}")
        };
        if !std::fs::symlink_metadata(&folder).is_ok_and(|found| found.is_dir()) {
            return Ok(vec![format!("{name}: {shown} is a link or no folder")]);
        }
    }
    let files = page_files(&folder)?;
    if files != PAGE_FILES {
        return Ok(vec![format!(
            "{name}: the folder holds {files:?}, a page {PAGE_FILES:?}"
        )]);
    }
    let irregular: Vec<String> = PAGE_FILES
        .into_iter()
        .chain([MANIFEST])
        .filter(|file| {
            !std::fs::symlink_metadata(folder.join(file)).is_ok_and(|found| found.is_file())
        })
        .map(|file| format!("{name}: {file} is not a regular file"))
        .collect();
    if !irregular.is_empty() {
        return Ok(irregular);
    }
    let manifest: Value = serde_json::from_str(&std::fs::read_to_string(folder.join(MANIFEST))?)
        .map_err(|error| Failure(format!("{name}: {MANIFEST}: {error}")))?;
    if manifest != expected_manifest(root, &folder, name, profile)? {
        return Ok(vec![format!(
            "{name}: {MANIFEST} is not the one its files and wasm-profiles.json make"
        )]);
    }
    Ok(Vec::new())
}

/// What a release archives of the page `name`, under dist/wasm: its folder, then its files in the
/// order of their names.
fn page_members(name: &str) -> Vec<String> {
    let mut files: Vec<&str> = PAGE_FILES.into_iter().chain([MANIFEST]).collect();
    files.sort_unstable();
    std::iter::once(name.to_owned())
        .chain(files.into_iter().map(|file| format!("{name}/{file}")))
        .collect()
}

/// The folders of pages under dist/wasm that no profile names, as an earlier build leaves.
fn stale_pages(root: &Path, all: &[(String, Profile)]) -> Result<Vec<String>, Failure> {
    let wasm = root.join("dist/wasm");
    let mut stale = Vec::new();
    if std::fs::symlink_metadata(&wasm).is_err() {
        return Ok(stale);
    }
    // Listed only through folders of their own, never through a link (AUD-018-BLD003).
    for folder in ["dist", "dist/wasm"] {
        if !std::fs::symlink_metadata(root.join(folder)).is_ok_and(|found| found.is_dir()) {
            return Err(Failure(format!("{folder} is a link or no folder")));
        }
    }
    for edition in std::fs::read_dir(&wasm)? {
        let edition = edition?;
        if !edition.file_type()?.is_dir() {
            continue;
        }
        for page in std::fs::read_dir(edition.path())? {
            let name = format!(
                "{}/{}",
                edition.file_name().to_string_lossy(),
                page?.file_name().to_string_lossy()
            );
            if !all.iter().any(|(known, _)| *known == name) {
                stale.push(name);
            }
        }
    }
    stale.sort();
    Ok(stale)
}

/// What a release packs of the pages, under dist/wasm: each page's folder and its files, each
/// checked as `verify` checks its folder; refused where one is not, or a folder of no profile lies
/// beside them. The test profiles' gates are left out.
pub(crate) fn verified_pages(root: &Path) -> Result<Vec<String>, Failure> {
    let all = profiles(root)?;
    let mut problems: Vec<String> = stale_pages(root, &all)?
        .into_iter()
        .map(|name| format!("dist/wasm/{name}: no profile names it"))
        .collect();
    let mut members = Vec::new();
    for (name, profile) in all.iter().filter(|(name, _)| !name.starts_with("test/")) {
        problems.extend(manifest_problems(root, name, profile)?);
        members.extend(page_members(name));
    }
    if problems.is_empty() {
        Ok(members)
    } else {
        Err(Failure(problems.join("; ")))
    }
}

/// modules.json as the files in `folder` and `profile` make it for the page `name`.
fn expected_manifest(
    root: &Path,
    folder: &Path,
    name: &str,
    profile: &Profile,
) -> Result<Value, Failure> {
    let workspace = read(root, "Cargo.toml")?;
    let version = workspace
        .split("[workspace.package]")
        .nth(1)
        .and_then(|section| {
            section
                .lines()
                .find_map(|line| line.strip_prefix("version = \""))
        })
        .and_then(|rest| rest.strip_suffix('"'))
        .ok_or_else(|| Failure("Cargo.toml: no workspace version".to_owned()))?;
    let mut files = serde_json::Map::new();
    let mut listing = String::new();
    for file in page_files(folder)? {
        let hash = sha256(&std::fs::read(folder.join(&file))?);
        let _infallible = writeln!(listing, "{hash}  {file}");
        files.insert(file, Value::from(hash));
    }
    let build_id: String = sha256(listing.as_bytes())
        .chars()
        .take(BUILD_ID_DIGITS)
        .collect();
    Ok(serde_json::json!({
        "version": version,
        "buildId": build_id,
        "profile": name,
        "modules": profile.modules,
        "units": profile.units,
        "files": files,
    }))
}

/// The directories of this computer that no shipped file may name.
fn builder_directories(root: &Path) -> Vec<String> {
    let home = std::env::home_dir().map(|home| home.to_string_lossy().into_owned());
    [
        Some(root.to_string_lossy().into_owned()),
        std::env::var("CARGO_HOME").ok(),
        std::env::var("RUSTUP_HOME").ok(),
        home,
    ]
    .into_iter()
    .flatten()
    .map(|directory| directory.trim_end_matches('/').to_owned())
    .filter(|directory| !directory.is_empty())
    .collect()
}

/// The names the glue exports: each `export function`, `class`, `const`, `let` or `var`, the name
/// of each item of an `export { … }` list, after its `as` where it is renamed, and `default`.
fn exports_of(glue: &str) -> Vec<String> {
    let mut names = Vec::new();
    for list in glue.split("export {").skip(1) {
        let items = list.split('}').next().unwrap_or_default();
        for item in items.split(',') {
            let name = item.rsplit(" as ").next().unwrap_or_default().trim();
            if !name.is_empty() {
                names.push(name.to_owned());
            }
        }
    }
    for line in glue.lines() {
        let Some(rest) = line.trim_start().strip_prefix("export ") else {
            continue;
        };
        if rest.starts_with("default") {
            names.push("default".to_owned());
            continue;
        }
        let rest = rest.strip_prefix("async ").unwrap_or(rest);
        let declared = [
            "function* ",
            "function ",
            "class ",
            "const ",
            "let ",
            "var ",
        ]
        .iter()
        .find_map(|keyword| rest.strip_prefix(keyword));
        if let Some(name) = declared
            .and_then(|rest| {
                rest.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
                    .next()
            })
            .filter(|name| !name.is_empty())
        {
            names.push(name.to_owned());
        }
    }
    names.sort();
    names
}

/// The names the glue reads from the instance's exports: `wasm.<name>`.
fn wasm_names_in(glue: &str) -> Vec<&str> {
    glue.match_indices("wasm.")
        .filter(|(at, _)| {
            glue[..*at].chars().next_back().is_none_or(|before| {
                !before.is_alphanumeric() && before != '_' && before != '$' && before != '.'
            })
        })
        .filter_map(|(at, found)| {
            let rest = &glue[at + found.len()..];
            let end = rest
                .find(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
                .unwrap_or(rest.len());
            (end > 0).then(|| &rest[..end])
        })
        .collect()
}

/// What `initSync` would meet in a page, checked in wasmi without a JavaScript engine: an import
/// of the file that the glue does not give, an export the glue reads that the file lacks, and a
/// start that traps. Each import is a stub that traps, so a start that calls the page fails too.
fn instance_problems(bytes: &[u8], glue: &str) -> Result<Vec<String>, Failure> {
    let wasm_error = |error: wasmi::Error| Failure(format!("wasmi: {error}"));
    let engine = wasmi::Engine::default();
    let module = wasmi::Module::new(&engine, bytes).map_err(wasm_error)?;
    let mut problems = Vec::new();
    let mut linker = wasmi::Linker::<()>::new(&engine);
    for import in module.imports() {
        let (namespace, name) = (import.module().to_owned(), import.name().to_owned());
        if !glue.contains(&format!("{name}: function(")) {
            problems.push(format!("the glue gives no import {namespace}.{name}"));
        }
        let wasmi::ExternType::Func(ty) = import.ty() else {
            problems.push(format!(
                "{namespace}.{name} is no function the glue can give"
            ));
            continue;
        };
        let called = format!("{namespace}.{name} was called while the file started");
        linker
            .func_new(&namespace, &name, ty.clone(), move |_, _, _| {
                Err(wasmi::Error::new(called.clone()))
            })
            .map_err(|error| Failure(format!("wasmi: {error}")))?;
    }
    for name in wasm_names_in(glue) {
        if module.get_export(name).is_none() {
            problems.push(format!(
                "the glue reads wasm.{name}, which the file does not export"
            ));
        }
    }
    let mut store = wasmi::Store::new(&engine, ());
    match linker.instantiate_and_start(&mut store, &module) {
        Err(error) => problems.push(format!("the file does not start in wasmi: {error}")),
        Ok(instance) => {
            if let Ok(start) = instance.get_typed_func::<(), ()>(&store, "__wbindgen_start")
                && let Err(error) = start.call(&mut store, ())
            {
                problems.push(format!("__wbindgen_start traps: {error}"));
            }
        }
    }
    Ok(problems)
}

/// Checks one profile's folder; whether its files were found to be what they should be, and so
/// could be read.
fn verify_profile(
    root: &Path,
    name: &str,
    profile: &Profile,
    exports: &Value,
    problems: &mut Vec<String>,
) -> Result<bool, Failure> {
    let folder = root.join("dist/wasm").join(name);
    // A page whose folders or files are not what they should be is named and read no further
    // (AUD-018-BLD003).
    let found = manifest_problems(root, name, profile)?;
    if !found.is_empty() {
        problems.extend(found);
        return Ok(false);
    }
    let glue = std::fs::read_to_string(folder.join("mnemocode.js"))?;
    if let Some(code) = network_code_in(&glue) {
        problems.push(format!("{name}: the glue holds network code ({code})"));
    }
    let bytes = std::fs::read(folder.join("mnemocode.wasm"))?;
    for directory in builder_directories(root) {
        if bytes
            .windows(directory.len())
            .any(|window| window == directory.as_bytes())
        {
            problems.push(format!(
                "{name}: mnemocode.wasm names the builder directory {directory}"
            ));
        }
    }
    let mut expected: Vec<String> = profile
        .modules
        .iter()
        .chain(&profile.units)
        .flat_map(|part| strings(&exports[part.as_str()]).unwrap_or_default())
        .chain(["initSync".to_owned()])
        .collect();
    expected.sort();
    let found = exports_of(&glue);
    if found != expected {
        problems.push(format!(
            "{name}: exports {found:?}, its modules give {expected:?}"
        ));
    }
    let probe = profile.modules.iter().any(|module| module == "probe");
    if probe && !name.starts_with("test/") {
        problems.push(format!(
            "{name}: a page's file may not take the probe module"
        ));
    }
    for problem in instance_problems(&bytes, &glue)? {
        problems.push(format!("{name}: {problem}"));
    }
    if profile.modules.iter().any(|module| module == "phrase") {
        for problem in probe::backup_abi_problems(&bytes, &glue)? {
            problems.push(format!("{name}: {problem}"));
        }
    }
    if probe {
        for problem in probe::problems(&bytes, &glue)? {
            problems.push(format!("{name}: {problem}"));
        }
    }
    Ok(true)
}

/// The gate's checks of every page's built files.
pub(crate) fn verify(root: &Path) -> Result<(), Failure> {
    let all = profiles(root)?;
    let exports = crate::repository::json(root, "wasm-profiles.json")?["exports"].clone();
    let mut problems = Vec::new();
    // The probe scan is the only check that the allocator and after_secret wipe anything until each
    // module's entries arrive: a test profile must take the probe module.
    let probed = all.iter().any(|(name, profile)| {
        name.starts_with("test/") && profile.modules.iter().any(|module| module == "probe")
    });
    if !probed {
        problems.push("no test profile takes the probe module (wasm-profiles.json)".to_owned());
    }
    for name in stale_pages(root, &all)? {
        problems.push(format!("dist/wasm/{name}: no profile names it"));
    }
    for (name, profile) in &all {
        // A page refused before its files were read is not read here either (AUD-018-BLD003).
        if !verify_profile(root, name, profile, &exports, &mut problems)? {
            continue;
        }
        let wasm = std::fs::read(root.join("dist/wasm").join(name).join("mnemocode.wasm"))?;
        problems.extend(left_out_problems(name, &wasm, profile, &all));
    }
    // The reference is written from the page that takes every module, where it is built.
    if all.iter().any(|(name, _)| name == reference::PROFILE) {
        problems.extend(reference::problems(root));
    }
    report(
        &problems,
        "wasm: the page files have problems",
        &format!("wasm: {} page files checked", all.len()),
    )
}

/// Direct actual-ABI control for an already built profile with the phrase module.
pub(crate) fn diagnose_backup_abi(root: &Path, name: &str) -> Result<(), Failure> {
    let folder = if Path::new(name).is_absolute() {
        PathBuf::from(name)
    } else {
        let all = profiles(root)?;
        if !all.iter().any(|(known, profile)| {
            known == name && profile.modules.iter().any(|module| module == "phrase")
        }) {
            return Err(Failure(
                "the ABI check needs a profile with the phrase module".to_owned(),
            ));
        }
        root.join("dist/wasm").join(name)
    };
    let bytes = std::fs::read(folder.join("mnemocode.wasm"))?;
    let glue = std::fs::read_to_string(folder.join("mnemocode.js"))?;
    let problems = probe::backup_abi_problems(&bytes, &glue)?;
    report(
        &problems,
        "exported ABI retains entropy",
        "ABI controls passed; full verification was not run",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Requires the current test/probe build; runs the secret-lifetime acceptance scan."]
    fn secret_probe_artifact_matches_its_declared_exports_and_starts() {
        check_profile_artifact("test/probe");
    }

    fn check_profile_artifact(name: &str) {
        let root = crate::root();
        let all = profiles(&root).unwrap();
        let (_, profile) = all.iter().find(|(found, _)| found == name).unwrap();
        let exports = crate::repository::json(&root, "wasm-profiles.json").unwrap();
        let mut problems = Vec::new();
        assert!(verify_profile(&root, name, profile, &exports["exports"], &mut problems).unwrap());
        assert!(problems.is_empty(), "{problems:#?}");
    }

    /// A new folder `name` of the temporary folder with a workspace version and a page edition/page
    /// whose files hold their own names; the folder and the page's.
    fn page_root(name: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("mnemocode-{name}-{}", std::process::id()));
        let _fresh = std::fs::remove_dir_all(&root);
        let page = root.join("dist/wasm/edition/page");
        std::fs::create_dir_all(&page).unwrap();
        std::fs::write(
            root.join("Cargo.toml"),
            "[workspace.package]\nversion = \"9.9.9\"\n",
        )
        .unwrap();
        for file in PAGE_FILES {
            std::fs::write(page.join(file), file).unwrap();
        }
        (root, page)
    }

    /// A page's modules.json is taken only as its files and profile make it: a field changed, a
    /// file more, or a page of no profile beside it is named (AUD-017-BLD006).
    #[test]
    fn a_page_is_checked_against_the_manifest_it_makes() {
        let (root, page) = page_root("pages");
        let profile = Profile {
            modules: vec!["phrase".to_owned()],
            units: Vec::new(),
        };
        write_manifest(&root, &page, "edition/page", &profile).unwrap();
        assert!(
            manifest_problems(&root, "edition/page", &profile)
                .unwrap()
                .is_empty()
        );
        let other = Profile {
            modules: vec!["phrase".to_owned()],
            units: vec!["wif".to_owned()],
        };
        assert_eq!(
            manifest_problems(&root, "edition/page", &other)
                .unwrap()
                .len(),
            1
        );
        std::fs::write(page.join("old.js"), "").unwrap();
        assert_eq!(
            manifest_problems(&root, "edition/page", &profile)
                .unwrap()
                .len(),
            1
        );
        std::fs::remove_file(page.join("old.js")).unwrap();
        // A link on the way to a page, or in place of one of its files, is named before anything
        // is read through it (AUD-018-BLD003).
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(&page, root.join("dist/wasm/edition/linked")).unwrap();
            assert_eq!(
                manifest_problems(&root, "edition/linked", &profile).unwrap(),
                ["edition/linked: dist/wasm/edition/linked is a link or no folder"]
            );
            std::fs::remove_file(root.join("dist/wasm/edition/linked")).unwrap();
            std::fs::rename(page.join(MANIFEST), root.join(MANIFEST)).unwrap();
            symlink(root.join(MANIFEST), page.join(MANIFEST)).unwrap();
            assert_eq!(
                manifest_problems(&root, "edition/page", &profile).unwrap(),
                ["edition/page: modules.json is not a regular file"]
            );
            std::fs::remove_file(page.join(MANIFEST)).unwrap();
            std::fs::rename(root.join(MANIFEST), page.join(MANIFEST)).unwrap();
        }
        assert_eq!(
            page_members("edition/page"),
            [
                "edition/page",
                "edition/page/mnemocode.d.ts",
                "edition/page/mnemocode.js",
                "edition/page/mnemocode.wasm",
                "edition/page/modules.json",
            ]
        );
        std::fs::create_dir_all(root.join("dist/wasm/edition/gone")).unwrap();
        let all = vec![("edition/page".to_owned(), profile)];
        assert_eq!(stale_pages(&root, &all).unwrap(), ["edition/gone"]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The commands themselves, `wasm verify` and the pages a release packs, read no page file that
    /// the checks refused, and list no page through a linked dist (AUD-018-BLD003).
    #[cfg(unix)]
    #[test]
    fn the_commands_read_no_page_they_refused() {
        let (root, page) = page_root("commands");
        std::fs::write(
            root.join("wasm-profiles.json"),
            r#"{"profiles": {"edition/page": {"modules": ["phrase"], "units": []}, "test/probe": {"modules": ["probe"], "units": []}}, "exports": {}}"#,
        )
        .unwrap();
        // The WebAssembly file is a folder, which a read would fail on: the refusal that comes as
        // a problem of the list shows that it was not read.
        std::fs::remove_file(page.join("mnemocode.wasm")).unwrap();
        std::fs::create_dir(page.join("mnemocode.wasm")).unwrap();
        assert_eq!(
            verify(&root).unwrap_err().0,
            "wasm: the page files have problems"
        );
        let packed = verified_pages(&root).unwrap_err().0;
        assert!(
            packed.contains("mnemocode.wasm is not a regular file"),
            "{packed}"
        );
        std::fs::rename(root.join("dist"), root.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(root.join("elsewhere"), root.join("dist")).unwrap();
        for refused in [verify(&root), verified_pages(&root).map(|_| ())] {
            assert_eq!(refused.unwrap_err().0, "dist is a link or no folder");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn page_names_are_an_edition_and_a_page() {
        assert!(valid_name("multi-chain/key-derivation"));
        assert!(!valid_name("multi-chain"));
        assert!(!valid_name("Multi/page"));
        assert!(!valid_name("a//b"));
    }

    #[test]
    fn every_export_of_the_glue_is_read() {
        let glue = "export function a(x) {}\nexport class B {}\nexport const C = Object.freeze({});\nexport let d;\nexport { e, f as g };\nexport { initSync, __wbg_init as default };\n";
        assert_eq!(
            exports_of(glue),
            ["B", "C", "a", "d", "default", "e", "g", "initSync"]
        );
    }

    #[test]
    fn the_glue_names_of_the_instance_are_read() {
        let glue = "const ret = wasm.probeFreed(ptr0, len0);\nwasm.__wbindgen_start();\ninitSync.__wbindgen_wasm_module = module;\nmywasm.x();\n";
        assert_eq!(wasm_names_in(glue), ["probeFreed", "__wbindgen_start"]);
        assert!(names_word("f(); g()", "g"));
        assert!(!names_word("gg()", "g"));
        assert_eq!(
            functions_in("async function __wbg_load(m) {}\nfunction initSync(module) {"),
            ["__wbg_load", "initSync"]
        );
    }

    #[test]
    fn a_left_out_coin_shows_by_its_name_but_not_by_the_key_of_bip32() {
        assert!(holds_word(b"not valid for Bitcoin mainnet", "Bitcoin"));
        assert!(!holds_word(b"key: Bitcoin seed.", "Bitcoin"));
        assert!(holds_word(b"Bitcoin seed and Bitcoin network", "Bitcoin"));
        assert_eq!(word_of_part("coin-tron"), Some("Tron"));
        assert!(!holds_word(b"the word strong", "Tron"));
    }

    #[test]
    fn network_code_is_found_with_spaces_too() {
        assert_eq!(network_code_in("const r = fetch (url);"), Some("fetch("));
        assert_eq!(network_code_in("export { initSync };"), None);
    }
}
