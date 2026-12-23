//! The Win32 side of the models folder a save names (ARCHITECTURE.md NS6w):
//! the folder is opened once, never through a final link, and read on that
//! handle. Nothing is written and no rights are set.

use super::remove_by_handle::final_path;
use super::{service_rights, FolderDisk, FolderFacts};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::ptr::null_mut;
use windows_sys::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetVolumeInformationByHandleW, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, READ_CONTROL,
};
use windows_sys::Win32::System::SystemServices::FILE_PERSISTENT_ACLS;
use windows_sys::Win32::System::WindowsProgramming::DRIVE_FIXED;

/// The folders of the local file system.
pub struct NtfsFolder;

impl FolderDisk for NtfsFolder {
    type Handle = File;

    fn is_fixed_drive(&self, folder: &str) -> bool {
        let Some(drive) = folder.get(..2) else {
            return false;
        };
        let root: Vec<u16> = format!("{drive}\\\0").encode_utf16().collect();
        // SAFETY: `root` is NUL-terminated and outlives the call.
        unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_FIXED }
    }

    fn open(&self, folder: &str) -> io::Result<(File, FolderFacts)> {
        let file = OpenOptions::new()
            .access_mode(READ_CONTROL | FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(folder)?;
        let attributes = file.metadata()?.file_attributes();
        let reparse = attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
        let final_path = if reparse {
            // The handle is the link's own: its target is read, not followed,
            // only for the refusal to name it.
            std::fs::read_link(folder)
                .ok()
                .and_then(|target| target.into_os_string().into_string().ok())
        } else {
            final_path(&file)
        };
        let mut flags = 0u32;
        // SAFETY: the handle is open for the life of `file`; only the flags are
        // asked back.
        let done = unsafe {
            GetVolumeInformationByHandleW(
                file.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                &mut flags,
                null_mut(),
                0,
            )
        };
        let facts = FolderFacts {
            folder: attributes & FILE_ATTRIBUTE_DIRECTORY != 0,
            reparse,
            final_path,
            persistent_acls: done != 0 && flags & FILE_PERSISTENT_ACLS != 0,
        };
        Ok((file, facts))
    }

    fn services_may_read(&self, handle: &File) -> io::Result<bool> {
        service_rights::services_may_read(handle)
    }
}

#[cfg(test)]
#[path = "models_folder_tests.rs"]
mod tests;
