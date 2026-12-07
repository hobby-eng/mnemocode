//! `cargo xtask check`: the fast gates of CORE-43 (GATES.md, "check"), run before every commit and
//! by CI on every push: formatters, Clippy (this system, the other release targets and every wasm32
//! module set), the fuzz workspace's lockfile, rustdoc, the tests, the repository gates, the
//! WebAssembly files and the RustSec audit where its database is at hand.

use std::path::Path;
use std::process::Command;

use crate::{
    Failure, action_pins, code_rules, copies, markdown, notices, run_tool, toolchain_pins, wasm,
};

/// Clippy with `arguments`, warnings refused; a clippy.toml path that does not resolve, which
/// -D warnings lets pass, refused too.
pub(crate) fn clippy(root: &Path, arguments: &[&str]) -> Result<(), Failure> {
    let mut all = vec!["clippy", "--locked"];
    all.extend_from_slice(arguments);
    all.extend_from_slice(&["--", "-D", "warnings"]);
    let output = Command::new("cargo")
        .args(&all)
        .current_dir(root)
        .output()?;
    let text = String::from_utf8_lossy(&output.stderr);
    eprint!("{text}");
    if !output.status.success() {
        return Err(Failure(format!("cargo {} failed", all.join(" "))));
    }
    if text.contains("does not refer to a") {
        return Err(Failure(
            "clippy.toml names a path that does not resolve; fix it, or mark a platform-only one allow-invalid".to_owned(),
        ));
    }
    Ok(())
}

/// Clippy on the command line's fuzz entry points and on the fuzz targets, which exist only with
/// `--cfg fuzzing`, as cargo-fuzz builds them: in a target folder of their own, so that a break
/// shows before a tag's fuzz run and the other builds keep their cache (AUD-014).
fn fuzz_entry_points(root: &Path) -> Result<(), Failure> {
    let status = Command::new("cargo")
        .args([
            "clippy",
            "--locked",
            "-p",
            "mnemocode-cli",
            "--lib",
            "--",
            "-D",
            "warnings",
        ])
        .env("RUSTFLAGS", "--cfg fuzzing")
        .env("CARGO_TARGET_DIR", root.join("target").join("fuzzing-cfg"))
        .current_dir(root)
        .status()?;
    if !status.success() {
        return Err(Failure(
            "cargo clippy of the fuzz entry points (--cfg fuzzing) failed".to_owned(),
        ));
    }
    // The fuzz targets themselves, a workspace of their own (AUD-016-BLD004).
    let status = Command::new("cargo")
        .args([
            "clippy",
            "--locked",
            "--manifest-path",
            "fuzz/Cargo.toml",
            "--bins",
            "--",
            "-D",
            "warnings",
        ])
        .env("RUSTFLAGS", "--cfg fuzzing")
        .env("CARGO_TARGET_DIR", root.join("target").join("fuzzing-cfg"))
        .current_dir(root)
        .status()?;
    if !status.success() {
        return Err(Failure(
            "cargo clippy of the fuzz targets (--cfg fuzzing) failed".to_owned(),
        ));
    }
    Ok(())
}

/// The gates, each stopping the run at its first failure.
pub(crate) fn run(root: &Path) -> Result<(), Failure> {
    run_tool(root, "cargo", &["fmt", "--all", "--check"])?;
    run_tool(root, "dprint", &["check"])?;
    // The fuzz workspace's own lockfile, which only the tag's workflows build: a manifest change
    // that leaves it behind would stop the release at `cargo fetch --locked` (AUD-013).
    run_tool(
        root,
        "cargo",
        &["fetch", "--locked", "--manifest-path", "fuzz/Cargo.toml"],
    )?;
    clippy(root, &["--workspace", "--all-targets"])?;
    fuzz_entry_points(root)?;
    clippy(
        root,
        &[
            "--workspace",
            "--all-targets",
            "--target",
            "x86_64-pc-windows-gnu",
        ],
    )?;
    clippy(
        root,
        &[
            "--workspace",
            "--all-targets",
            "--target",
            "aarch64-apple-darwin",
        ],
    )?;
    clippy(
        root,
        &[
            "-p",
            "mnemocode-wasm",
            "--lib",
            "--target",
            "wasm32-unknown-unknown",
            "--all-features",
        ],
    )?;
    for module in wasm::binding_modules(root)? {
        clippy(
            root,
            &[
                "-p",
                "mnemocode-wasm",
                "--lib",
                "--target",
                "wasm32-unknown-unknown",
                "--no-default-features",
                "--features",
                &module,
            ],
        )?;
    }
    let status = Command::new("cargo")
        .args(["doc", "--locked", "--no-deps"])
        .env("RUSTDOCFLAGS", "-D warnings")
        .current_dir(root)
        .status()?;
    if !status.success() {
        return Err(Failure("cargo doc failed".to_owned()));
    }
    run_tool(root, "cargo", &["test", "--locked", "--workspace"])?;
    // Windows runs each secret command in a worker, and these runs take the same way here, through
    // every test of the command line (the CLI's os/relay.rs).
    if cfg!(target_os = "linux") {
        let status = Command::new("cargo")
            .args(["test", "--locked", "-p", "mnemocode-cli"])
            .env("MNEMOCODE_TEST_WORKER", "1")
            .current_dir(root)
            .status()?;
        if !status.success() {
            return Err(Failure(
                "cargo test of the command line in a worker failed".to_owned(),
            ));
        }
    }
    // The binding's modules are features off by default: their tests run with every one.
    run_tool(
        root,
        "cargo",
        &["test", "--locked", "-p", "mnemocode-wasm", "--all-features"],
    )?;
    code_rules::self_test(root)?;
    code_rules::run(root)?;
    copies::run(root, &["--self-test"])?;
    copies::run(root, &[])?;
    markdown::run(root)?;
    notices::run(root, true)?;
    action_pins::run(root, std::env::var_os("GITHUB_ACTIONS").is_none())?;
    toolchain_pins::run(root)?;
    wasm::build_all(root)?;
    wasm::verify(root)?;
    audit(root, false)?;
    println!("All checks passed.");
    Ok(())
}

/// Cargo.lock against the RustSec advisories. With `fetch` the database is fetched first; without,
/// the local copy is used, and its absence is said, not failed: CI's audit job always fetches it.
pub(crate) fn audit(root: &Path, fetch: bool) -> Result<(), Failure> {
    if fetch {
        return run_tool(root, "cargo", &["audit", "--deny", "warnings"]);
    }
    let home = std::env::var_os("CARGO_HOME").map(std::path::PathBuf::from);
    let database = home.map(|home| home.join("advisory-db"));
    if !database.is_some_and(|database| database.is_dir()) {
        println!("audit: no local RustSec database (cargo xtask audit fetches it); not run here.");
        return Ok(());
    }
    run_tool(
        root,
        "cargo",
        &["audit", "--no-fetch", "--stale", "--deny", "warnings"],
    )
}
