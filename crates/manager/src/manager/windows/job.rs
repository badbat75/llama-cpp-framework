//! The job object that holds every process of one instance (ARCHITECTURE.md,
//! "The gateway on Windows (GW8)", 8). It ends its processes when its last
//! handle closes, so a dead `pai-manager` takes the engine with it.

use super::InstanceJob;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::process::Child;
use std::ptr::{addr_of, null, null_mut};
use std::sync::Arc;
use windows_sys::Win32::Foundation::{GetLastError, ERROR_MORE_DATA, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicProcessIdList,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    TerminateJobObject, JOBOBJECT_BASIC_PROCESS_ID_LIST, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

/// One instance's job, shared with the threads that ask who is in it.
#[derive(Clone)]
pub struct Job(Arc<OwnedHandle>);

/// Puts `child`, spawned suspended, in a job of its own, then lets it run.
pub fn assign(child: &Child) -> io::Result<Job> {
    // SAFETY: no security attributes, so the handle is not inherited, and no name.
    let job = owned(unsafe { CreateJobObjectW(null(), null()) })?;
    let handle = job.as_raw_handle() as HANDLE;
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: a valid job handle, and the structure of this class with its size.
    check(unsafe {
        SetInformationJobObject(
            handle,
            JobObjectExtendedLimitInformation,
            addr_of!(limits).cast(),
            size_of_val(&limits) as u32,
        )
    })?;
    // SAFETY: a valid job handle and the child's own process handle.
    check(unsafe { AssignProcessToJobObject(handle, child.as_raw_handle() as HANDLE) })?;
    resume(child.id())?;
    Ok(Job(Arc::new(job)))
}

/// Resumes the threads of process `pid`: `Child` gives no handle on its main one.
fn resume(pid: u32) -> io::Result<()> {
    // SAFETY: no pointer arguments.
    let snapshot = owned(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) })?;
    let snapshot_handle = snapshot.as_raw_handle() as HANDLE;
    let mut entry = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    let mut resumed = false;
    // SAFETY: a valid snapshot, and an entry that states its size.
    let mut more = unsafe { Thread32First(snapshot_handle, &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == pid {
            // SAFETY: no pointer arguments.
            let thread =
                owned(unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) })?;
            // SAFETY: a valid thread handle with the suspend-resume right.
            if unsafe { ResumeThread(thread.as_raw_handle() as HANDLE) } == u32::MAX {
                return Err(io::Error::last_os_error());
            }
            resumed = true;
        }
        // SAFETY: as for the first.
        more = unsafe { Thread32Next(snapshot_handle, &mut entry) } != 0;
    }
    if resumed {
        Ok(())
    } else {
        Err(io::Error::from(io::ErrorKind::NotFound))
    }
}

impl InstanceJob for Job {
    fn terminate(&mut self) {
        // SAFETY: a valid job handle. A failure shows as a job that does not empty.
        unsafe { TerminateJobObject(self.0.as_raw_handle() as HANDLE, 1) };
    }

    fn processes(&mut self) -> Option<Vec<u32>> {
        let mut room = 64;
        // The list can outgrow the buffer between two calls.
        while room <= 1 << 16 {
            // `usize`s for the alignment; the first holds the two counts.
            let mut buffer = vec![0usize; room + 1];
            let list = buffer
                .as_mut_ptr()
                .cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>();
            // SAFETY: a valid job handle and a buffer of the size given.
            let done = unsafe {
                QueryInformationJobObject(
                    self.0.as_raw_handle() as HANDLE,
                    JobObjectBasicProcessIdList,
                    list.cast(),
                    size_of_val(buffer.as_slice()) as u32,
                    null_mut(),
                )
            };
            // SAFETY: read right after the call that failed.
            if done == 0 && unsafe { GetLastError() } != ERROR_MORE_DATA {
                return None;
            }
            // SAFETY: the buffer holds the header, then as many ids as it says are in it.
            let (assigned, ids) = unsafe {
                (
                    (*list).NumberOfAssignedProcesses,
                    std::slice::from_raw_parts(
                        addr_of!((*list).ProcessIdList).cast::<usize>(),
                        ((*list).NumberOfProcessIdsInList as usize).min(room),
                    ),
                )
            };
            if done != 0 && ids.len() >= assigned as usize {
                return Some(ids.iter().map(|&id| id as u32).collect());
            }
            room *= 4;
        }
        None
    }
}

/// The handle a call answered, or its error.
fn owned(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a handle just opened, owned by nothing else.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle.cast()) })
}

fn check(result: windows_sys::core::BOOL) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
