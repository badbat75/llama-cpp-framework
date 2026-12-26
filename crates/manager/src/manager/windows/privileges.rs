//! The restore and backup privileges on the calling thread (`ARCHITECTURE.md`, "The folder the
//! engine keeps to itself").

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{GetLastError, ERROR_NOT_ALL_ASSIGNED, HANDLE, LUID};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, ImpersonateSelf, LookupPrivilegeValueW, RevertToSelf,
    SecurityImpersonation, LUID_AND_ATTRIBUTES, SE_BACKUP_NAME, SE_PRIVILEGE_ENABLED,
    SE_RESTORE_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows_sys::Win32::System::Threading::{GetCurrentThread, OpenThreadToken};

/// Run `run` with both privileges on this thread, dropped when it returns, on every path. A
/// privilege that is not held is an error, and `run` is not called.
pub fn with_restore_and_backup<T>(run: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    // SAFETY: no preconditions; the thread gets its own copy of the process token.
    if unsafe { ImpersonateSelf(SecurityImpersonation) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let _reverted = Revert;
    enable()?;
    run()
}

/// Drops the thread's token, and with it the privileges.
struct Revert;

impl Drop for Revert {
    fn drop(&mut self) {
        // SAFETY: no preconditions.
        if unsafe { RevertToSelf() } == 0 {
            // Ending the process is the only way left to keep this thread from doing other
            // work with the privileges.
            std::process::abort();
        }
    }
}

/// `TOKEN_PRIVILEGES` with room for two entries.
#[repr(C)]
struct Two {
    count: u32,
    privileges: [LUID_AND_ATTRIBUTES; 2],
}

/// Enable both privileges in the thread's token.
fn enable() -> io::Result<()> {
    let mut token: HANDLE = null_mut();
    let access = TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY;
    // SAFETY: the current thread's pseudo handle; out-parameter for the token.
    if unsafe { OpenThreadToken(GetCurrentThread(), access, 1, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a token handle just opened, owned here.
    let token = unsafe { OwnedHandle::from_raw_handle(token as RawHandle) };
    let mut wanted = Two {
        count: 2,
        privileges: [LUID_AND_ATTRIBUTES {
            Luid: LUID {
                LowPart: 0,
                HighPart: 0,
            },
            Attributes: SE_PRIVILEGE_ENABLED,
        }; 2],
    };
    for (entry, name) in wanted
        .privileges
        .iter_mut()
        .zip([SE_RESTORE_NAME, SE_BACKUP_NAME])
    {
        // SAFETY: a constant nul-terminated name and a valid out pointer.
        if unsafe { LookupPrivilegeValueW(null(), name, &mut entry.Luid) } == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    // SAFETY: the token is open for adjusting; `Two` is a TOKEN_PRIVILEGES of `count` entries,
    // and no previous state is asked for.
    let adjusted = unsafe {
        AdjustTokenPrivileges(
            token.as_raw_handle() as HANDLE,
            0,
            (&raw const wanted).cast::<TOKEN_PRIVILEGES>(),
            0,
            null_mut(),
            null_mut(),
        )
    };
    // It succeeds with a privilege missing, and only the last error tells.
    // SAFETY: reads this thread's last error.
    if adjusted == 0 || unsafe { GetLastError() } == ERROR_NOT_ALL_ASSIGNED {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
