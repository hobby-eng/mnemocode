//! What MnemoCode itself does on Windows (protections.md): a low integrity label on each folder
//! made for the outputs, where alone the isolated parent, lowered to low integrity, may make files;
//! and the check that a path the worker names lies on a local drive. Crash reports without the
//! heap, the DLL search, the job's memory limit and the other policies are
//! secret-protection-core's, at its isolation.

#![allow(
    unsafe_code,
    reason = "the kernel32 calls are system calls that Rust offers only through unsafe foreign \
              functions (RUST-07: the CLI's os module only)"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "the os module reads the environment and resolves the paths it checks (CORE-09)"
)]

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::ptr;

use windows_sys::Win32::Foundation::{ERROR_INVALID_DATA, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1, SE_FILE_OBJECT,
    SetNamedSecurityInfoW,
};
use windows_sys::Win32::Security::{
    ACL, GetSecurityDescriptorSacl, LABEL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetVolumeInformationByHandleW, GetVolumeInformationW, GetVolumePathNameW,
};
use windows_sys::Win32::System::WindowsProgramming::{
    DRIVE_CDROM, DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOVABLE,
};

/// Labels the new folder `path` low integrity, inherited by what is made in it (`OICI`), with no
/// writing up: the isolation lowers the parent to low integrity, which may make files only where
/// such a label allows, as Landlock grants the new folders on Linux. A low process of the account
/// may change what lies there. Whether it labelled: a drive that keeps no access lists (FAT32,
/// exFAT) takes no label, and every account's programs outside a sandbox may read and change what
/// lies there.
pub(super) fn label_low(path: &Path) -> io::Result<bool> {
    if !keeps_labels(path)? {
        return Ok(false);
    }
    let label: Vec<u16> = "S:(ML;OICI;NW;;;LW)".encode_utf16().chain([0]).collect();
    let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
    // SAFETY: the string is NUL-terminated and lives for the call, which writes a descriptor that
    // LocalFree frees below.
    let made = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            label.as_ptr(),
            SDDL_REVISION_1,
            &raw mut descriptor,
            ptr::null_mut(),
        )
    };
    if made == 0 {
        return Err(io::Error::last_os_error());
    }
    let (mut present, mut defaulted) = (0, 0);
    let mut sacl: *mut ACL = ptr::null_mut();
    // SAFETY: the descriptor came from the call above; the outputs live for the call.
    let found = unsafe {
        GetSecurityDescriptorSacl(
            descriptor,
            &raw mut present,
            &raw mut sacl,
            &raw mut defaulted,
        )
    } != 0
        && present != 0;
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let status = if found {
        // SAFETY: the name is NUL-terminated; the SACL lies in the descriptor, freed only below.
        unsafe {
            SetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                LABEL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
                sacl,
            )
        }
    } else {
        ERROR_INVALID_DATA
    };
    // SAFETY: frees the descriptor ConvertStringSecurityDescriptorToSecurityDescriptorW gave, once.
    unsafe { LocalFree(descriptor) };
    if status == 0 {
        Ok(true)
    } else {
        Err(io::Error::from_raw_os_error(
            i32::try_from(status).unwrap_or(i32::MAX),
        ))
    }
}

/// The flag of a volume that keeps access lists and integrity labels (winnt.h).
const FILE_PERSISTENT_ACLS: u32 = 0x8;
/// The longest volume path GetVolumePathNameW writes here, its NUL included.
const VOLUME_PATH_UNITS: u32 = 261;

/// Whether the volume of `path` keeps access lists and labels. NTFS and ReFS do; FAT and exFAT
/// keep none, and integrity levels do not apply there, so a low process writes as any other.
fn keeps_labels(path: &Path) -> io::Result<bool> {
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut root = [0_u16; VOLUME_PATH_UNITS as usize];
    // SAFETY: the name is NUL-terminated; the buffer holds VOLUME_PATH_UNITS units for the call.
    if unsafe { GetVolumePathNameW(name.as_ptr(), root.as_mut_ptr(), VOLUME_PATH_UNITS) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut flags = 0_u32;
    // SAFETY: the call above NUL-terminated the root; only the flags are written, into a live u32.
    let read = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            ptr::null_mut(),
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            &raw mut flags,
            ptr::null_mut(),
            0,
        )
    };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(flags & FILE_PERSISTENT_ACLS != 0)
}

/// Whether the volume of the open file `handle` keeps access lists, asked of the handle.
pub(super) fn handle_keeps_labels(
    handle: std::os::windows::io::BorrowedHandle<'_>,
) -> io::Result<bool> {
    use std::os::windows::io::AsRawHandle;
    let mut flags = 0_u32;
    let (none, no_name) = (ptr::null_mut(), ptr::null_mut());
    let handle = handle.as_raw_handle();
    // SAFETY: a borrowed handle of an open file, live for the call; only the flags are written.
    let read = unsafe {
        GetVolumeInformationByHandleW(handle, no_name, 0, none, none, &raw mut flags, no_name, 0)
    };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(flags & FILE_PERSISTENT_ACLS != 0)
}

/// Whether `path`, made absolute against the current folder, lies on a local drive: never a share,
/// a device, a drive mapped to a share, or a name that Windows gives to a device.
pub(super) fn on_local_drive(path: &Path) -> bool {
    let Ok(full) = std::path::absolute(path) else {
        return false;
    };
    let mut parts = full.components();
    let letter = match parts.next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => letter,
            _ => return false,
        },
        _ => return false,
    };
    // No Win32 name holds a `?`: `\??\` begins an NT path, which CreateFileW opens as it is,
    // a share included, while absolute() reads it as a folder of the current drive. A `:` names
    // a stream of a file, or a device as in `LPT1:x`; MnemoCode writes neither.
    if parts.any(|part| {
        matches!(part, Component::Normal(name)
            if device_name(name) || name.to_string_lossy().contains(['?', '*', ':']))
    }) {
        return false;
    }
    let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: a NUL-terminated root path that lives for the call.
    let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
    matches!(
        kind,
        DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_CDROM | DRIVE_RAMDISK
    )
}

/// The Startup folders, whose items the shell opens at each logon: the user's beneath %APPDATA%
/// and everyone's beneath %ProgramData%, where Windows keeps them unless an administrator moved
/// them.
const STARTUP_FOLDERS: [(&str, &str); 2] = [
    ("APPDATA", r"Microsoft\Windows\Start Menu\Programs\Startup"),
    (
        "ProgramData",
        r"Microsoft\Windows\Start Menu\Programs\StartUp",
    ),
];

/// Whether `path` lies in a Startup folder, so that a worker has nothing made where the next logon
/// opens it (AUD-013). The environment is this process's, which a worker cannot change.
pub(super) fn in_startup_folder(path: &Path) -> bool {
    let folders: Vec<PathBuf> = STARTUP_FOLDERS
        .iter()
        .filter_map(|(variable, rest)| Some(Path::new(&std::env::var_os(variable)?).join(rest)))
        .collect();
    in_any_of(path, &folders)
}

/// Whether `path` lies in one of `folders`, each where it really is: links and short names
/// resolved from the nearest folder of each that exists, letters compared without case. A folder
/// that does not exist yet counts where it would be made.
fn in_any_of(path: &Path, folders: &[PathBuf]) -> bool {
    let Some(real) = real_location(path) else {
        return false;
    };
    let real = PathBuf::from(real.to_string_lossy().to_lowercase());
    // Whole names are compared, so that a separator at the end or a longer name decides nothing.
    folders
        .iter()
        .filter_map(|folder| real_location(folder))
        .any(|folder| real.starts_with(folder.to_string_lossy().to_lowercase()))
}

/// Where `path` really lies: its nearest folder that exists, resolved, and the rest of it after.
fn real_location(path: &Path) -> Option<PathBuf> {
    let full = win32_names(&std::path::absolute(path).ok()?);
    full.ancestors().find_map(|folder| {
        let real = std::fs::canonicalize(folder).ok()?;
        let rest = full.strip_prefix(folder).ok()?;
        // Joining an empty rest would end the path with a separator.
        Some(if rest.as_os_str().is_empty() {
            real
        } else {
            real.join(rest)
        })
    })
}

/// `full` with each name as Windows takes it in a path that is not verbatim: without the periods
/// and spaces at its end, so that "Startup." and "Startup " name "Startup", even before it exists.
/// A verbatim path (`\\?\`) keeps its names as written, as Windows does.
fn win32_names(full: &Path) -> PathBuf {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::Component;
    let verbatim = match full.components().next() {
        Some(Component::Prefix(prefix)) => prefix.kind().is_verbatim(),
        _ => false,
    };
    if verbatim {
        return full.to_path_buf();
    }
    let mut names = PathBuf::new();
    for component in full.components() {
        let Component::Normal(name) = component else {
            names.push(component);
            continue;
        };
        let mut wide: Vec<u16> = name.encode_wide().collect();
        while wide
            .last()
            .is_some_and(|&unit| unit == u16::from(b'.') || unit == u16::from(b' '))
        {
            wide.pop();
        }
        // A name of periods and spaces alone is none at all.
        if !wide.is_empty() {
            names.push(std::ffi::OsString::from_wide(&wide));
        }
    }
    names
}

/// Whether `name` is a name Windows gives to a device, with or without an extension: CON, PRN,
/// AUX, NUL, CONIN$, CONOUT$, COM and LPT with a digit or a superscript one, two or three.
fn device_name(name: &OsStr) -> bool {
    let text = name.to_string_lossy().to_uppercase();
    let stem = text
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ');
    let numbered = |port: &str| {
        stem.strip_prefix(port).is_some_and(|rest| {
            let mut characters = rest.chars();
            matches!(
                (characters.next(), characters.next()),
                (Some('0'..='9' | '¹' | '²' | '³'), None)
            )
        })
    };
    matches!(stem, "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || numbered("COM")
        || numbered("LPT")
}

/// The volume serial number and the 128-bit identifier of what `handle` holds (`FILE_ID_INFO`),
/// as secret-protection-core tells its folders: no file made at its name since has them, as its
/// creation time may (NTFS keeps that of a file removed for one made at its name soon after). None
/// where the file system gives none: its cleanup then leaves it and names it (AUD-017-SEC006).
pub(super) fn file_id(handle: std::os::windows::io::BorrowedHandle<'_>) -> Option<(u64, u128)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ID_INFO, FileIdInfo, GetFileInformationByHandleEx,
    };
    let size = u32::try_from(size_of::<FILE_ID_INFO>()).ok()?;
    // SAFETY: an all-zero FILE_ID_INFO is valid; the call fills it.
    let mut information: FILE_ID_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: a live handle and a struct of the size given, which lives for the call.
    let read = unsafe {
        GetFileInformationByHandleEx(
            handle.as_raw_handle(),
            FileIdInfo,
            (&raw mut information).cast(),
            size,
        )
    };
    // Some file systems give every file the identifier 0, which tells none from another.
    let id = u128::from_le_bytes(information.FileId.Identifier);
    (read != 0 && id != 0).then_some((information.VolumeSerialNumber, id))
}

/// Marks the file `handle` holds to be removed as its last handle closes: that file, whatever name
/// it has now, never another that a program put at its name since, as a removal by name could
/// (AUD-017-SEC006). The handle needs the DELETE right.
pub(super) fn remove_on_close(handle: std::os::windows::io::BorrowedHandle<'_>) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_DISPOSITION_INFO, FileDispositionInfo, SetFileInformationByHandle,
    };
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: 1 };
    let size = u32::try_from(size_of::<FILE_DISPOSITION_INFO>()).map_err(io::Error::other)?;
    // SAFETY: a live handle and a struct of the size given, which lives for the call.
    let set = unsafe {
        SetFileInformationByHandle(
            handle.as_raw_handle(),
            FileDispositionInfo,
            (&raw const disposition).cast(),
            size,
        )
    };
    if set == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Whether the primary token of this process reads back at low integrity or below; none where it
/// cannot be read. secret-protection-core confirms low integrity for the whole process only where
/// it can also read every thread's token, which it cannot always do; this is the process's own
/// token, which a thread runs with unless it impersonates another, and MnemoCode's threads
/// impersonate none (AUD-017-SEC003).
pub(super) fn primary_is_low() -> Option<bool> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Security::{
        GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
        TOKEN_QUERY, TokenIntegrityLevel,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    /// SECURITY_MANDATORY_LOW_RID.
    const LOW_RID: u32 = 0x1000;
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: the pseudo handle of this process needs no closing; the call writes one handle.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
        return None;
    }
    // SAFETY: a handle the call opened, owned here and closed once when dropped.
    let token = unsafe { OwnedHandle::from_raw_handle(token.cast()) };
    // A TOKEN_MANDATORY_LABEL and the SID it points to, well within 128 bytes, aligned for it.
    let mut buffer = [0_u64; 16];
    let size = u32::try_from(size_of_val(&buffer)).ok()?;
    let mut length = 0_u32;
    // SAFETY: the call writes at most `size` bytes into the buffer, and the length it needed.
    let read = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenIntegrityLevel,
            buffer.as_mut_ptr().cast(),
            size,
            &raw mut length,
        )
    };
    if read == 0 {
        return None;
    }
    // SAFETY: the call filled a TOKEN_MANDATORY_LABEL at the buffer's start, whose SID lies in
    // the buffer too; its last sub-authority is the level.
    let rid = unsafe {
        let label = &*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>();
        let sid = label.Label.Sid;
        let last = u32::from(*GetSidSubAuthorityCount(sid)).checked_sub(1)?;
        *GetSidSubAuthority(sid, last)
    };
    Some(rid <= LOW_RID)
}
#[cfg(test)]
mod tests {
    use super::*;

    /// The process token's level reads back, whatever it is: the secret path holds the process to it
    /// where secret-protection-core cannot confirm low integrity for every thread (AUD-017-SEC003).
    #[test]
    fn the_process_token_level_reads_back() {
        assert!(primary_is_low().is_some());
    }

    #[test]
    fn a_worker_names_only_paths_on_local_drives() {
        // The system drive of Windows' runners.
        assert!(on_local_drive(Path::new(r"C:\Windows\a.txt")));
        assert!(on_local_drive(Path::new("relative.txt")));
        for remote in [
            r"\\attacker.example\share\x",
            r"\\?\UNC\attacker.example\share\x",
            r"\\.\C:\x",
            r"\\?\GLOBALROOT\Device\x",
            r"C:\NUL",
            r"C:\x\com1.txt",
            r"C:\x\CONOUT$",
            "C:\\x\\lpt\u{b9}",
            r"C:\x\aux .txt",
            r"\??\UNC\attacker.example\share\x.txt",
            r"\??\C:\x.txt",
            "/??/UNC/attacker.example/share/x.txt",
            r"C:\x\x.cmd:stream.txt",
            r"C:\x\LPT1:x.txt",
        ] {
            assert!(!on_local_drive(Path::new(remote)), "{remote}");
        }
    }

    #[test]
    fn nothing_is_made_where_a_logon_opens_it() {
        let root = std::env::temp_dir().join(format!("mnemocode-startup-{}", std::process::id()));
        let startup = root.join("Startup");
        std::fs::create_dir_all(&startup).unwrap();
        std::fs::create_dir_all(root.join("Other")).unwrap();
        let folders = [startup.clone()];
        assert!(in_any_of(&startup.join("a.pdf"), &folders));
        assert!(in_any_of(
            &root.join("STARTUP").join("x").join("a.pdf"),
            &folders
        ));
        assert!(in_any_of(
            &root.join("Other").join("..").join("Startup").join("a.pdf"),
            &folders
        ));
        assert!(!in_any_of(&root.join("Other").join("a.pdf"), &folders));
        assert!(!in_any_of(
            &root.join("Startup-old").join("a.pdf"),
            &folders
        ));
        // A name with periods or spaces at its end is the name without them (AUD-013-SEC005).
        for alias in ["Startup.", "Startup ", "Startup. .", "STARTUP.."] {
            assert!(
                in_any_of(&root.join(alias).join("a.pdf"), &folders),
                "{alias}"
            );
        }
        // A Startup folder that does not exist counts where it would be made, under any alias.
        let missing = root.join("Other").join("Startup");
        let folders = std::slice::from_ref(&missing);
        assert!(in_any_of(&missing, folders));
        assert!(in_any_of(&missing.join("a.pdf"), folders));
        for alias in ["Startup.", "Startup ", "startup.", "Startup.."] {
            let other = root.join("Other");
            assert!(
                in_any_of(&other.join(alias).join("a.pdf"), folders),
                "{alias}"
            );
            assert!(
                in_any_of(&other.join("..").join("Other").join(alias), folders),
                "{alias}"
            );
        }
        assert!(!in_any_of(
            &root.join("Other").join("Startups").join("a.pdf"),
            folders
        ));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
