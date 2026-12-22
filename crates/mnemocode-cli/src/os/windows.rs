//! What MnemoCode itself does on Windows (protections.md): the calls that tell a file made for the
//! results by its handle and remove it through it. The folders of the results, the place a path
//! names, the low integrity level, crash reports without the heap, the DLL search, the job's memory
//! limit and the other policies are secret-protection-core's.

#![allow(
    unsafe_code,
    reason = "the kernel32 calls are system calls that Rust offers only through unsafe foreign \
              functions (RUST-07: the CLI's os module only)"
)]

use std::io;
use std::ptr;

use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationByHandleW;

/// The flag of a volume that keeps access lists and integrity labels (winnt.h).
const FILE_PERSISTENT_ACLS: u32 = 0x8;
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
