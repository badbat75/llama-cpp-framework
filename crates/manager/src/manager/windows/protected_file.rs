//! The file a secret is created in under a protected DACL (`ARCHITECTURE.md`
//! "(9) M5"): `hf.ini` is made with `SECRET_FILE_SDDL`, so the read its folder
//! gives its services does not reach it. Win32 glue, type-checked on Linux and
//! run only on Windows.

use super::pipe_server::Descriptor;
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::FromRawHandle;
use std::path::Path;
use windows_sys::Win32::Foundation::{GENERIC_WRITE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReplaceFileW, CREATE_NEW, FILE_ATTRIBUTE_NORMAL,
};

/// A new file at `path` (it must not exist) under the security descriptor
/// `sddl`, opened for writing. Never a file that is there already.
pub fn create_new(path: &Path, sddl: &str) -> io::Result<File> {
    let descriptor = Descriptor::from_sddl(sddl)?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    let name: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: a NUL-terminated name; the attributes and the descriptor they
    // point at live until the call returns.
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_WRITE,
            0,
            &attributes,
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a fresh handle that nothing else owns.
    Ok(unsafe { File::from_raw_handle(handle) })
}

/// Replaces the file `target` with the file `tmp`, keeping the attributes and
/// the DACL of `target` (NS5b): Microsoft's `ReplaceFileW` "not only copies
/// the new file data, but also preserves the following attributes of the
/// original file: ... DACLs"
/// (learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew),
/// so `bff.ini` keeps the MSI's DACL when the manager rewrites it. An error
/// when either file is missing, and the target is never created: a missing
/// `target` is the caller's to create (with [`create_new`]). The two files
/// must live on the same volume, as the API requires.
pub fn replace_existing(tmp: &Path, target: &Path) -> io::Result<()> {
    let replaced = wide(target);
    let replacement = wide(tmp);
    // SAFETY: both names are NUL-terminated and live across the call; the
    // backup name and the reserved parts are null.
    let ok = unsafe {
        ReplaceFileW(
            replaced.as_ptr(),
            replacement.as_ptr(),
            std::ptr::null(),
            0,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// A NUL-terminated wide string of `path`, as the Win32 calls take it.
fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}
