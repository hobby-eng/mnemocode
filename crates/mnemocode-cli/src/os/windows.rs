//! What MnemoCode itself does on Windows (protections.md): a job memory limit at start, read back;
//! a low integrity label on each folder made for the outputs, where alone the isolated parent,
//! lowered to low integrity, may make files; and the check that a path the worker names lies on a
//! local drive. Crash reports without the heap, the DLL search and the other policies are
//! secret-protection-core's, at its isolation.

#![allow(
    unsafe_code,
    reason = "the kernel32 calls are system calls that Rust offers only through unsafe foreign \
              functions (RUST-07: the CLI's os module only)"
)]

use std::ffi::OsStr;
use std::io;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, Prefix};
use std::ptr;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_INVALID_DATA, GetLastError, HANDLE, LocalFree,
};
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
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::Win32::System::WindowsProgramming::{
    DRIVE_CDROM, DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOVABLE,
};

use super::protect::{MEMORY_CAP_BYTES, Protection};

/// The memory cap.
pub(super) fn start(protection: &mut Protection) {
    protection.attempt("memory cap", |protection| {
        cap_memory()?;
        protection.hold(format!(
            "memory cap {} MiB",
            MEMORY_CAP_BYTES / (1024 * 1024)
        ));
        Ok(())
    });
}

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

/// Puts this process into a new job whose process-memory limit is the cap, and reads it back.
fn cap_memory() -> Result<(), String> {
    let cap = usize::try_from(MEMORY_CAP_BYTES).map_err(|_| "the cap is too large".to_owned())?;
    let size = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>())
        .map_err(|_| "the limit is too large".to_owned())?;
    // SAFETY: a zeroed limit structure is a valid empty one.
    let mut limit: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    limit.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY;
    limit.ProcessMemoryLimit = cap;
    // SAFETY: no attributes or name; the handle stays open for the life of the process, and the
    // job ends with it.
    let job: HANDLE = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
    if job.is_null() {
        return Err(format!("not created (error {})", last_error()));
    }
    // SAFETY: the structure and its size live for the calls; the handles are this process's.
    let result = unsafe {
        if SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const limit).cast(),
            size,
        ) == 0
        {
            Err(format!("its limit was refused (error {})", last_error()))
        } else if AssignProcessToJobObject(job, GetCurrentProcess()) == 0 {
            Err(format!(
                "this process could not join it (error {})",
                last_error()
            ))
        } else {
            read_job(job, cap, size)
        }
    };
    if result.is_err() {
        // SAFETY: the job's handle came from CreateJobObjectW and is closed once.
        unsafe { CloseHandle(job) };
    }
    result
}

/// Whether this process is in `job` and the job's process-memory limit is `cap`.
///
/// # Safety
///
/// `job` is a handle of a job object and `size` the size of its extended limit structure.
unsafe fn read_job(job: HANDLE, cap: usize, size: u32) -> Result<(), String> {
    let mut in_job = 0;
    // SAFETY: a zeroed limit structure is a valid empty one.
    let mut read: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the flag and the structure live for the calls, `size` is the structure's size.
    let joined = unsafe {
        IsProcessInJob(GetCurrentProcess(), job, &mut in_job) != 0
            && in_job != 0
            && QueryInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw mut read).cast(),
                size,
                ptr::null_mut(),
            ) != 0
    };
    let limited = read.BasicLimitInformation.LimitFlags & JOB_OBJECT_LIMIT_PROCESS_MEMORY != 0
        && read.ProcessMemoryLimit == cap;
    if joined && limited {
        Ok(())
    } else {
        Err("its limit could not be read back".to_owned())
    }
}

/// The error of the call just made.
fn last_error() -> u32 {
    // SAFETY: GetLastError reads the thread's last error only.
    unsafe { GetLastError() }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
