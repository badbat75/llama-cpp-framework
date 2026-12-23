//! The Win32 side of the delete by handle (ARCHITECTURE.md CM9w): the object is
//! opened once for deletion, never through a final link, checked on that handle
//! and deleted by it.

use super::service_rights;
use crate::manager::remove_files::{same_final, Handles};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows_sys::Win32::Storage::FileSystem::{
    FileDispositionInfo, GetFinalPathNameByHandleW, SetFileInformationByHandle, DELETE,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_INFO,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_NAME_NORMALIZED,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, READ_CONTROL,
    VOLUME_NAME_DOS,
};

/// The handles of the local file system.
pub struct NtfsHandles;

impl Handles for NtfsHandles {
    /// The open object and whether it was asked for as a folder.
    type Handle = (File, bool);

    fn open(&self, path: &Path, dir: bool) -> io::Result<(File, bool)> {
        // A folder opens only with the backup semantics flag.
        let folder = if dir { FILE_FLAG_BACKUP_SEMANTICS } else { 0 };
        let file = OpenOptions::new()
            .access_mode(DELETE | READ_CONTROL | FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | folder)
            .open(path)?;
        Ok((file, dir))
    }

    fn is_at(&self, (file, dir): &(File, bool), path: &Path) -> bool {
        let Ok(meta) = file.metadata() else {
            return false;
        };
        let attributes = meta.file_attributes();
        if attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || (attributes & FILE_ATTRIBUTE_DIRECTORY != 0) != *dir
        {
            return false;
        }
        match (path.to_str(), final_path(file)) {
            (Some(asked), Some(found)) => same_final(asked, &found),
            _ => false,
        }
    }

    fn services_may_delete(&self, (file, _): &(File, bool)) -> io::Result<bool> {
        service_rights::services_may_delete(file)
    }

    fn mark_deleted(&self, (file, _): (File, bool)) -> io::Result<()> {
        let info = FILE_DISPOSITION_INFO { DeleteFile: true };
        // SAFETY: the handle is open for the life of `file`, and the pointer and
        // size describe `info`, the structure this information class takes.
        let done = unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle(),
                FileDispositionInfo,
                (&raw const info).cast(),
                size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        };
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        // The object goes as `file` closes, on return.
        Ok(())
    }
}

/// The fully resolved DOS path of the open object; `None` on any failure.
pub(super) fn final_path(file: &File) -> Option<String> {
    let mut buffer = vec![0u16; 512];
    loop {
        // SAFETY: the handle is open for the life of `file`, and the length
        // passed is the buffer's.
        let length = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                FILE_NAME_NORMALIZED | VOLUME_NAME_DOS,
            )
        } as usize;
        if length == 0 {
            return None;
        }
        // Too small a buffer answers the size needed, the null included.
        if length < buffer.len() {
            return String::from_utf16(&buffer[..length]).ok();
        }
        buffer.resize(length + 1, 0);
    }
}

#[cfg(test)]
#[path = "remove_by_handle_tests.rs"]
mod tests;
