//! A Windows service's standard error, which goes nowhere under the SCM, sent
//! to a log file (OW6b). On Linux the journal takes it.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::io::IntoRawHandle;
use std::path::Path;
use windows_sys::Win32::System::Console::{SetStdHandle, STD_ERROR_HANDLE};

/// The size from which a start moves the file to its `.previous.log`.
const CAP: u64 = 10 * 1024 * 1024;

/// Sends this process's standard error to `path` from here on. The folder is
/// the installer's, with its rights: one that is missing is not made.
pub fn redirect_stderr(path: &Path) -> io::Result<()> {
    let handle = open(path, CAP)?.into_raw_handle();
    // SAFETY: a handle just opened, given up above and never closed: it is the
    // process's standard error until it ends.
    if unsafe { SetStdHandle(STD_ERROR_HANDLE, handle as _) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// The file, appended to; one that holds `cap` bytes becomes the previous one.
fn open(path: &Path, cap: u64) -> io::Result<File> {
    if std::fs::metadata(path).is_ok_and(|meta| meta.len() >= cap) {
        // One that cannot be moved goes on growing.
        let _ = std::fs::rename(path, path.with_extension("previous.log"));
    }
    OpenOptions::new().create(true).append(true).open(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn ow6b_the_file_is_appended_to_and_a_full_one_is_moved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("web.log");
        for text in ["one\n", "two\n"] {
            open(&path, 8).unwrap().write_all(text.as_bytes()).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\ntwo\n");
        open(&path, 8).unwrap().write_all(b"three\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "three\n");
        let previous = dir.path().join("web.previous.log");
        assert_eq!(std::fs::read_to_string(previous).unwrap(), "one\ntwo\n");
    }

    #[test]
    fn ow6b_a_missing_folder_is_not_made() {
        let dir = tempfile::tempdir().unwrap();
        assert!(open(&dir.path().join("web").join("web.log"), 8).is_err());
        assert!(!dir.path().join("web").exists());
    }
}
