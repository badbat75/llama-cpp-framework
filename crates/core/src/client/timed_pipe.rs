//! A named pipe whose every wait has a bound (Windows): the observer's channel,
//! its server and its client (`ARCHITECTURE.md`, "The observer on Windows",
//! (2)). A blocking pipe handle has no timeout, so the handle is overlapped and
//! an operation that runs past the bound is cancelled.

use super::pipe::{pipe_owner, CLIENT_ACCESS, CLIENT_FLAGS};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, ErrorKind, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    LocalFree, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_BUSY,
    ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows_sys::Win32::Storage::FileSystem::{
    ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, WaitNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_UNLIMITED_INSTANCES,
};
use windows_sys::Win32::System::Threading::{CreateEventW, INFINITE};
use windows_sys::Win32::System::IO::{
    CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED,
};

/// The observer's pipe.
pub const OBSERVER_PIPE: &str = r"\\.\pipe\private-ai-observer";

/// The service SID of `NT SERVICE\private-ai-observer`, the pipe's owner
/// (`sc showsid private-ai-observer`).
pub const OBSERVER_SID: &str = "S-1-5-80-4143781525-3092790460-4138549847-653503625-1579326891";

/// Each pipe instance's buffers, either way: a frame of any size streams through.
const BUFFER: u32 = 64 * 1024;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain([0]).collect()
}

/// `bound` as a wait's milliseconds: never 0, which would not wait, nor
/// `INFINITE`.
fn millis(bound: Duration) -> u32 {
    u32::try_from(bound.as_millis())
        .unwrap_or(u32::MAX)
        .clamp(1, INFINITE - 1)
}

/// One end of a connection; each read and write is given the bound.
pub struct TimedPipe {
    file: File,
    /// Signalled when the one operation in flight ends.
    event: OwnedHandle,
    wait_ms: u32,
}

impl TimedPipe {
    fn new(file: File, bound: Duration) -> io::Result<TimedPipe> {
        // SAFETY: an unnamed manual-reset event, not signalled, no attributes.
        let event = unsafe { CreateEventW(null(), 1, 0, null()) };
        if event.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(TimedPipe {
            file,
            // SAFETY: a handle just created and owned by nothing else.
            event: unsafe { OwnedHandle::from_raw_handle(event as _) },
            wait_ms: millis(bound),
        })
    }

    /// Opens the pipe `name`, waiting at most `bound` for a free instance, and
    /// goes on only when its owner is the SID `owner`: any local user may make
    /// a pipe of a free name.
    pub fn connect(name: &str, owner: &str, bound: Duration) -> io::Result<TimedPipe> {
        let deadline = Instant::now() + bound;
        loop {
            let opened = std::fs::OpenOptions::new()
                .access_mode(CLIENT_ACCESS)
                .custom_flags(CLIENT_FLAGS | FILE_FLAG_OVERLAPPED)
                .open(name);
            match opened {
                // Checked before a byte is sent.
                Ok(file) if pipe_owner(&file).as_deref() == Some(owner) => {
                    return TimedPipe::new(file, bound);
                }
                Ok(_) => return Err(ErrorKind::PermissionDenied.into()),
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {}
                Err(e) => return Err(e),
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(ErrorKind::TimedOut.into());
            }
            // The open is retried whatever ends the wait, until the deadline.
            // SAFETY: a NUL-terminated name, alive for the call.
            unsafe { WaitNamedPipeW(wide(name).as_ptr(), millis(left)) };
        }
    }

    /// The bound of each read and write from here on.
    pub fn set_bound(&mut self, bound: Duration) {
        self.wait_ms = millis(bound);
    }

    /// Waits, within the bound, for the client to close: closing first would
    /// discard what it has not read yet.
    pub fn finish(mut self) {
        let _ = self.read(&mut [0; 1]);
    }

    /// Runs one operation to its end, or cancels it past `wait_ms`: nothing is
    /// in flight when this returns, so its buffers may go.
    fn run(
        &self,
        wait_ms: u32,
        start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32,
    ) -> io::Result<usize> {
        let handle = self.file.as_raw_handle() as HANDLE;
        let mut overlapped = OVERLAPPED {
            hEvent: self.event.as_raw_handle() as HANDLE,
            ..Default::default()
        };
        if start(handle, &mut overlapped) == 0 {
            let e = io::Error::last_os_error();
            if e.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
                return Err(e);
            }
        }
        let mut moved = 0u32;
        // SAFETY: the operation just started on this handle, and live locals.
        if unsafe { GetOverlappedResultEx(handle, &overlapped, &mut moved, wait_ms, 0) } != 0 {
            return Ok(moved as usize);
        }
        let e = io::Error::last_os_error();
        if e.raw_os_error() != Some(WAIT_TIMEOUT as i32) {
            return Err(e);
        }
        // SAFETY: as above; the wait below has no bound, a cancelled operation
        // ends at once.
        let done = unsafe {
            CancelIoEx(handle, &overlapped);
            GetOverlappedResult(handle, &overlapped, &mut moved, 1)
        };
        // It may have ended between the timeout and the cancel.
        if done != 0 {
            return Ok(moved as usize);
        }
        Err(ErrorKind::TimedOut.into())
    }
}

impl Read for TimedPipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = u32::try_from(buf.len()).unwrap_or(u32::MAX);
        let read = self.run(self.wait_ms, |handle, overlapped| {
            // SAFETY: a buffer of at least `len` bytes; `run` returns once the
            // operation is over.
            unsafe { ReadFile(handle, buf.as_mut_ptr(), len, null_mut(), overlapped) }
        });
        match read {
            // The other end closed.
            Err(e) if e.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) => Ok(0),
            read => read,
        }
    }
}

impl Write for TimedPipe {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let len = u32::try_from(buf.len()).unwrap_or(u32::MAX);
        self.run(self.wait_ms, |handle, overlapped| {
            // SAFETY: as in `read`.
            unsafe { WriteFile(handle, buf.as_ptr(), len, null_mut(), overlapped) }
        })
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The server's end: the pipe `name` under the descriptor `sddl`, this machine's
/// clients only.
pub struct Listener {
    name: Vec<u16>,
    descriptor: Descriptor,
    /// The instance the next client opens: one is always there, so a client
    /// finds the name while another is served.
    next: File,
}

impl Listener {
    /// Fails when another process serves the name already, or when this account
    /// may not make a pipe of the owner `sddl` names.
    pub fn bind(name: &str, sddl: &str) -> io::Result<Listener> {
        let name = wide(name);
        let descriptor = Descriptor::from_sddl(sddl)?;
        let next = instance(&name, &descriptor, FILE_FLAG_FIRST_PIPE_INSTANCE)?;
        Ok(Listener {
            name,
            descriptor,
            next,
        })
    }

    /// The next client, however long it takes; its reads and writes are given
    /// `bound`. One that has gone already is a pipe whose read ends at once.
    pub fn accept(&mut self, bound: Duration) -> io::Result<TimedPipe> {
        let waiting = TimedPipe::new(self.next.try_clone()?, bound)?;
        let connected = waiting.run(INFINITE, |handle, overlapped| {
            // SAFETY: a pipe instance's handle; `run` waits for the end.
            unsafe { ConnectNamedPipe(handle, overlapped) }
        });
        if let Err(e) = connected {
            let code = e.raw_os_error().unwrap_or_default() as u32;
            // The client came, or came and went, before the call.
            if code != ERROR_PIPE_CONNECTED && code != ERROR_NO_DATA {
                return Err(e);
            }
        }
        self.next = instance(&self.name, &self.descriptor, 0)?;
        Ok(waiting)
    }
}

/// A new instance of the pipe.
fn instance(name: &[u16], descriptor: &Descriptor, first: u32) -> io::Result<File> {
    let attributes = descriptor.attributes();
    // SAFETY: a NUL-terminated name, attributes valid for the call. The mode's
    // other bits are 0: a byte stream.
    let h = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | first,
            PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            BUFFER,
            BUFFER,
            0,
            &attributes,
        )
    };
    if h == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a handle just created and owned by nothing else.
    Ok(unsafe { File::from_raw_handle(h as _) })
}

/// A security descriptor from SDDL, freed when dropped.
pub struct Descriptor(PSECURITY_DESCRIPTOR);

// SAFETY: an allocation only read after it is made; its drop frees it once.
unsafe impl Send for Descriptor {}
// SAFETY: as above, shared or not.
unsafe impl Sync for Descriptor {}

impl Descriptor {
    /// The attributes of a call that makes an object under this descriptor,
    /// its handle not inherited; for no longer than the descriptor lives.
    pub fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0,
            bInheritHandle: 0,
        }
    }

    pub fn from_sddl(sddl: &str) -> io::Result<Descriptor> {
        let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: a NUL-terminated string; the size is not wanted.
        let made = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide(sddl).as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Descriptor(descriptor))
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: allocated by the conversion, freed once.
        unsafe { LocalFree(self.0) };
    }
}

#[cfg(test)]
#[path = "timed_pipe_tests.rs"]
mod tests;
