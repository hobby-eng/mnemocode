//! `release appimage`: a Linux executable of a release as an AppImage (docs/RELEASING.md). The file
//! is a type 2 runtime pinned by SHA-256, then a squashfs of the executable as AppRun with its
//! desktop entry, made the same way on every run of one mksquashfs: owners, times and order fixed.
//! The release's second build does not repeat it: its bytes follow the runner's squashfs-tools and
//! are attested as built. The runtime makes no namespace, so the program's isolation and its strict
//! checks hold inside it.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::Failure;
use crate::release::{RELEASE_FOLDER, checksum_line, version};
use crate::repository::sha256;

/// The type 2 runtime of each Linux system of a release: release 20251108 of AppImage/type2-runtime,
/// by SHA-256; .github/workflows/release.yml names where each comes from.
const RUNTIMES: [(&str, &str); 2] = [
    (
        "linux-x64",
        "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d",
    ),
    (
        "linux-arm64",
        "00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444",
    ),
];

/// The systems that a release has an AppImage of.
pub(crate) fn systems() -> impl Iterator<Item = &'static str> {
    RUNTIMES.iter().map(|(system, _)| *system)
}

/// The file name of the AppImage of `system` in a release of `version`.
pub(crate) fn file_name(system: &str, version: &str) -> String {
    format!("mnemocode-{version}-{system}.AppImage")
}

/// The desktop entry beside AppRun: a terminal program.
const DESKTOP: &str = "[Desktop Entry]\nType=Application\nName=MnemoCode\nComment=Offline seed phrase encoding\nExec=mnemocode\nTerminal=true\nCategories=Utility;\n";

/// Writes the AppImage of the release's executable of `system` with the runtime at `runtime`, and
/// its checksum, in the release folder.
pub(crate) fn build(root: &Path, system: &str, runtime: &Path) -> Result<(), Failure> {
    let pinned = RUNTIMES
        .iter()
        .find(|(name, _)| *name == system)
        .map(|(_, hash)| *hash)
        .ok_or_else(|| Failure(format!("No AppImage is made for {system}.")))?;
    let mut bytes = fs::read(runtime)?;
    if sha256(&bytes) != pinned {
        return Err(Failure(format!(
            "The runtime for {system} is not the pinned one."
        )));
    }
    let version = version(root)?;
    let folder = root.join(RELEASE_FOLDER);
    let executable = folder.join(format!("mnemocode-{version}-{system}"));
    let stem = format!("mnemocode-{version}-{system}");
    let app_folder = folder.join(format!("{stem}.AppDir"));
    let squashfs = folder.join(format!("{stem}.squashfs"));
    // What an earlier run left is made again.
    let _gone = fs::remove_dir_all(&app_folder);
    let _gone = fs::remove_file(&squashfs);
    fs::create_dir_all(&app_folder)?;
    fs::copy(&executable, app_folder.join("AppRun"))?;
    fs::write(app_folder.join("mnemocode.desktop"), DESKTOP)?;
    executable_by_all(&app_folder.join("AppRun"))?;
    let made = Command::new("mksquashfs")
        .arg(&app_folder)
        .arg(&squashfs)
        .args([
            "-noappend",
            "-no-xattrs",
            "-all-root",
            "-all-time",
            "0",
            "-mkfs-time",
            "0",
            "-comp",
            "zstd",
            "-processors",
            "1",
            "-quiet",
        ])
        .status()?;
    if !made.success() {
        return Err(Failure(format!("mksquashfs failed for {system}.")));
    }
    bytes.extend(fs::read(&squashfs)?);
    fs::remove_dir_all(&app_folder)?;
    fs::remove_file(&squashfs)?;
    let name = file_name(system, &version);
    let image = folder.join(&name);
    fs::write(&image, &bytes)?;
    executable_by_all(&image)?;
    fs::write(
        folder.join(format!("{name}.sha256")),
        checksum_line(&bytes, &name),
    )?;
    println!("Built {RELEASE_FOLDER}/{name}");
    Ok(())
}

/// Lets everyone read and run the file at `path`, as an executable of a release.
fn executable_by_all(path: &Path) -> Result<(), Failure> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
