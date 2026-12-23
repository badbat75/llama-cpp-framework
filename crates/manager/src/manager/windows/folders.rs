//! The protected DACL of a folder the manager owns (`ARCHITECTURE.md`, "Strata on Windows",
//! decision 2), set on the folder and on what it already holds, each object by its own handle.
//! Win32 glue, type-checked on Linux and run only on Windows.
//!
//! The manager is LocalSystem and an instance's account may write inside its state folder, so
//! no reparse point is followed, an object found elsewhere than in the folder it was listed in
//! is left alone, and so is a file with a second hard link. The DACL is set by
//! `SetKernelObjectSecurity`, which propagates nothing by itself.

use super::pipe_server::Descriptor;
use super::remove_by_handle::final_path;
use super::same_child;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows_sys::Win32::Foundation::ERROR_ALREADY_EXISTS;
use windows_sys::Win32::Security::{
    SetKernelObjectSecurity, DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
    SECURITY_ATTRIBUTES,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, READ_CONTROL, WRITE_DAC,
};

/// How deep below the folder the pass goes; Strata's own trees are a few folders deep, and an
/// instance's account can make them as deep as it likes.
const MAX_DEPTH: u32 = 32;

/// Make the folder `path` when it is missing, under `sddl`, and give it and what it holds that
/// DACL. An entry that fails does not stop the pass; the first failure is the answer.
pub fn secure_folder(path: &Path, sddl: &str) -> io::Result<()> {
    let descriptor = Descriptor::from_sddl(sddl)?;
    let at = secure_alone(path, &descriptor)?;
    let mut failed = None;
    contents(path, &at, &descriptor, 0, &mut failed);
    failed.map_or(Ok(()), Err)
}

/// [`secure_folder`] for the folder itself, what it holds left as it is.
pub fn secure_folder_alone(path: &Path, sddl: &str) -> io::Result<()> {
    secure_alone(path, &Descriptor::from_sddl(sddl)?).map(drop)
}

/// The folder made and given `descriptor`; its final path.
fn secure_alone(path: &Path, descriptor: &Descriptor) -> io::Result<String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    make(path, descriptor)?;
    let (folder, info) = open(path)?;
    let attributes = info.dwFileAttributes;
    if attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 || attributes & FILE_ATTRIBUTE_DIRECTORY == 0
    {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    set(&folder, descriptor)?;
    final_path(&folder).ok_or_else(io::Error::last_os_error)
}

/// The DACL on what the folder `path`, found at `at`, holds; `failed` keeps the first failure.
fn contents(
    path: &Path,
    at: &str,
    descriptor: &Descriptor,
    depth: u32,
    failed: &mut Option<io::Error>,
) {
    let entries = match std::fs::read_dir(path) {
        Ok(entries) => entries,
        Err(e) => return note(failed, path, e),
    };
    for entry in entries {
        match entry {
            Ok(entry) => {
                let child = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                match held(&child, at, &name, descriptor) {
                    Ok(Some(_)) if depth == MAX_DEPTH => {
                        note(failed, &child, io::ErrorKind::Unsupported.into())
                    }
                    Ok(Some(found)) => contents(&child, &found, descriptor, depth + 1, failed),
                    Ok(None) => {}
                    Err(e) => note(failed, &child, e),
                }
            }
            Err(e) => note(failed, path, e),
        }
    }
}

/// The DACL on the entry `child`, `name` in the folder found at `at`; its final path when it is
/// a folder to go into.
fn held(child: &Path, at: &str, name: &str, descriptor: &Descriptor) -> io::Result<Option<String>> {
    let (file, info) = match open(child) {
        // Gone since the listing: a running instance's file.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        opened => opened?,
    };
    let attributes = info.dwFileAttributes;
    let folder = attributes & FILE_ATTRIBUTE_DIRECTORY != 0;
    if attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 || (!folder && info.nNumberOfLinks > 1) {
        return Ok(None);
    }
    let Some(found) = final_path(&file).filter(|found| same_child(at, name, found)) else {
        return Ok(None);
    };
    set(&file, descriptor)?;
    Ok(folder.then_some(found))
}

fn note(failed: &mut Option<io::Error>, path: &Path, e: io::Error) {
    failed.get_or_insert_with(|| io::Error::new(e.kind(), format!("{}: {e}", path.display())));
}

/// Create the folder under `descriptor`; one already there is left to [`set`].
fn make(path: &Path, descriptor: &Descriptor) -> io::Result<()> {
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
    if unsafe { CreateDirectoryW(name.as_ptr(), &attributes) } != 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(ERROR_ALREADY_EXISTS as i32) {
        return Ok(());
    }
    Err(error)
}

/// The object at `path` itself, never a final link's target, opened to set its DACL, and what
/// it is. No data access is asked, so a file a server holds open is opened too.
fn open(path: &Path) -> io::Result<(File, BY_HANDLE_FILE_INFORMATION)> {
    let file = OpenOptions::new()
        .access_mode(READ_CONTROL | WRITE_DAC | FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open for the life of `file`; `info` is the out structure.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((file, info))
}

/// The protected DACL of `descriptor` on the open object.
fn set(file: &File, descriptor: &Descriptor) -> io::Result<()> {
    // SAFETY: the handle is open with `WRITE_DAC` for the life of `file`, and the descriptor
    // lives across the call.
    let done = unsafe {
        SetKernelObjectSecurity(
            file.as_raw_handle(),
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            descriptor.0,
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
