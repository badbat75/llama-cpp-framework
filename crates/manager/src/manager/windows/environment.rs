//! The variables that name the machine's folders, in a process of the system account.

use crate::manager::firewall::RULES;
use crate::manager::ManagerCommand;
use crate::strings;
use std::ffi::{OsStr, OsString};
#[cfg(windows)]
use {
    super::pipe_server::{sid_string, token_info},
    super::scm::from_wide,
    std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    std::ptr::null_mut,
    windows_sys::Win32::Foundation::HANDLE,
    windows_sys::Win32::Security::{TokenUser, TOKEN_QUERY, TOKEN_USER},
    windows_sys::Win32::System::Com::CoTaskMemFree,
    windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW,
    windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken},
    windows_sys::Win32::UI::Shell::{FOLDERID_ProgramData, SHGetKnownFolderPath},
};

/// The data root of the tests (`pai_core::paths`).
const DATA_ROOT_VAR: &str = "PRIVATE_AI_DATA_ROOT";

/// What [`own_environment`] asks of Windows and of its own process.
pub trait Machine {
    /// Windows' own folder, such as `C:\Windows`.
    fn windows_folder(&self) -> std::io::Result<String>;
    /// The known folder of the machine's program data. Windows builds it from this process'
    /// `SystemDrive`.
    fn program_data(&self) -> std::io::Result<String>;
    fn var(&self, name: &str) -> Option<OsString>;
    fn set(&mut self, name: &str, value: &OsStr);
    fn remove(&mut self, name: &str);
}

/// This process, and what Windows answers it.
#[cfg(windows)]
pub struct ThisProcess;

#[cfg(windows)]
impl Machine for ThisProcess {
    /// Not `GetWindowsDirectoryW`, which may answer a folder of the user's own.
    fn windows_folder(&self) -> std::io::Result<String> {
        // SAFETY: a size query: no buffer.
        let size = unsafe { GetSystemWindowsDirectoryW(null_mut(), 0) };
        let mut buffer = vec![0u16; size as usize];
        // SAFETY: a buffer of `size` characters.
        let len = unsafe { GetSystemWindowsDirectoryW(buffer.as_mut_ptr(), size) } as usize;
        if len == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let folder = buffer.get(..len).ok_or(std::io::ErrorKind::InvalidData)?;
        String::from_utf16(folder).map_err(std::io::Error::other)
    }

    fn program_data(&self) -> std::io::Result<String> {
        let mut path: *mut u16 = null_mut();
        // SAFETY: a known folder's id, no token (this process' account), out-parameter for the path.
        let result =
            unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramData, 0, null_mut(), &mut path) };
        let folder = if result >= 0 {
            // SAFETY: a NUL-terminated string the call allocated.
            Ok(unsafe { from_wide(path) })
        } else {
            Err(std::io::Error::from_raw_os_error(result))
        };
        // SAFETY: freed once, as SHGetKnownFolderPath asks on failure too; null is allowed.
        unsafe { CoTaskMemFree(path.cast()) };
        folder
    }

    fn var(&self, name: &str) -> Option<OsString> {
        std::env::var_os(name)
    }

    fn set(&mut self, name: &str, value: &OsStr) {
        std::env::set_var(name, value);
    }

    fn remove(&mut self, name: &str) {
        std::env::remove_var(name);
    }
}

/// Before `command` runs as the system account (`system`): the variables that name Windows'
/// folders are set from Windows' own answers, and the test's data root is not used. Any other
/// account keeps its environment. The error is why the command must not run.
pub fn own_environment(
    system: bool,
    command: &ManagerCommand,
    machine: &mut dyn Machine,
) -> Result<(), String> {
    if !system {
        return Ok(());
    }
    if let Some(root) = machine.var(DATA_ROOT_VAR) {
        // A refused uninstall would leave the services behind.
        if *command != ManagerCommand::UninstallServices {
            return Err(strings::fill(
                "manager-environment-data-root",
                &[&DATA_ROOT_VAR, &root.to_string_lossy()],
            ));
        }
        machine.remove(DATA_ROOT_VAR);
    }
    let unanswered = |e: std::io::Error| strings::fill("manager-environment-windows-folder", &[&e]);
    let windows = machine.windows_folder().map_err(unanswered)?;
    machine.set("SystemDrive", drive_of(&windows)?.as_ref());
    machine.set("SystemRoot", windows.as_ref());
    machine.set("windir", windows.as_ref());
    // Only now: the answer is built from `SystemDrive`.
    let data = machine
        .program_data()
        .map_err(|e| strings::fill("manager-environment-program-data", &[&e]))?;
    drive_of(&data)?;
    machine.set("ProgramData", data.as_ref());
    machine.set("ALLUSERSPROFILE", data.as_ref());
    Ok(())
}

/// The work of `uninstall-services`; each step answers what it could not do, in words.
pub trait Uninstall {
    /// Runs a program of Windows' own folder.
    fn close_firewall(&mut self) -> Vec<String>;
    /// Writes under the machine's program data.
    fn remember_boot(&mut self) -> Vec<String>;
    /// Asks the SCM alone.
    fn delete_services(&mut self) -> Vec<String>;
}

/// Everything `uninstall-services` could not do. With an `environment` that could not be set
/// ([`own_environment`]) its reason comes first, then what is left out: only the services are
/// deleted.
pub fn uninstall(environment: Result<(), String>, work: &mut dyn Uninstall) -> Vec<String> {
    let mut failures = match environment {
        Ok(()) => {
            let mut failures = work.close_firewall();
            failures.extend(work.remember_boot());
            failures
        }
        Err(reason) => {
            let rules = RULES.join(", ");
            let left = strings::fill("manager-uninstall-services-left", &[&rules]);
            vec![reason, left]
        }
    };
    failures.extend(work.delete_services());
    failures
}

/// The drive of a folder Windows names, such as `C:`; an error when it names none, as an empty
/// answer does. Read as text: `Path` knows a drive on Windows alone.
fn drive_of(folder: &str) -> Result<&str, String> {
    match folder.as_bytes() {
        [letter, b':', b'\\', ..] if letter.is_ascii_alphabetic() => Ok(&folder[..2]),
        _ => Err(strings::fill("manager-environment-no-drive", &[&folder])),
    }
}

/// [`own_environment`] of this process, whose account its token names.
#[cfg(windows)]
pub fn of_this_process(command: &ManagerCommand) -> Result<(), String> {
    let system = is_system().map_err(|e| strings::fill("manager-environment-account", &[&e]))?;
    own_environment(system, command, &mut ThisProcess)
}

/// Whether this process runs as the system account.
#[cfg(windows)]
fn is_system() -> std::io::Result<bool> {
    let mut token: HANDLE = null_mut();
    // SAFETY: the process' pseudo-handle; out-parameter for the token.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: a token handle just opened, owned here.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    let user =
        token_info(token.as_raw_handle(), TokenUser).ok_or_else(std::io::Error::last_os_error)?;
    // SAFETY: the buffer holds a TOKEN_USER, aligned (u64s), with the SID it points to.
    let sid = sid_string(unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid })
        .ok_or_else(std::io::Error::last_os_error)?;
    Ok(sid == "S-1-5-18")
}

#[cfg(test)]
#[path = "environment_tests.rs"]
mod tests;
