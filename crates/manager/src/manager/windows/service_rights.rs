//! What the services themselves may do with an open object (ARCHITECTURE.md
//! NS6w): the access check of their identity, made of SIDs with no process and
//! no logon, against the security descriptor read from the handle.

use super::pipe_server::Descriptor;
use std::fs::File;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LUID};
use windows_sys::Win32::Security::Authorization::{
    AuthzAccessCheck, AuthzAddSidsToContext, AuthzFreeContext, AuthzFreeResourceManager,
    AuthzInitializeContextFromSid, AuthzInitializeResourceManager, ConvertStringSidToSidW,
    GetSecurityInfo, AUTHZ_ACCESS_REPLY, AUTHZ_ACCESS_REQUEST, AUTHZ_CLIENT_CONTEXT_HANDLE,
    AUTHZ_RESOURCE_MANAGER_HANDLE, AUTHZ_RM_FLAG_NO_AUDIT, AUTHZ_SKIP_TOKEN_GROUPS, SE_FILE_OBJECT,
};
use windows_sys::Win32::Security::{
    DACL_SECURITY_INFORMATION, GROUP_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, SID_AND_ATTRIBUTES,
};
use windows_sys::Win32::Storage::FileSystem::{DELETE, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ};
use windows_sys::Win32::System::SystemServices::SE_GROUP_ENABLED;

/// `NT SERVICE\ALL SERVICES`.
const ALL_SERVICES: &str = "S-1-5-80-0";

/// The groups a service's token carries besides [`ALL_SERVICES`]: Everyone,
/// Authenticated Users, `SERVICE`, `BUILTIN\Users`.
const GROUPS: [&str; 4] = ["S-1-1-0", "S-1-5-11", "S-1-5-6", "S-1-5-32-545"];

/// Whether the descriptor of the object `file` holds open grants the services
/// `DELETE` on that object; the parent's right to delete a child is not
/// counted. The handle needs `READ_CONTROL`.
pub fn services_may_delete(file: &File) -> io::Result<bool> {
    services_may(file, DELETE)
}

/// Whether it grants them to list and read the folder `file` holds open, the
/// read and execute of the MSI's SDDL.
pub fn services_may_read(file: &File) -> io::Result<bool> {
    services_may(file, FILE_GENERIC_READ | FILE_GENERIC_EXECUTE)
}

/// Whether it grants the services every right of `access`.
fn services_may(file: &File, access: u32) -> io::Result<bool> {
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: the handle is open for the life of `file`; only the descriptor is
    // asked back.
    let error = unsafe {
        GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    if error != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(error as i32));
    }
    // Both the descriptor and each SID are `LocalAlloc`ed: freed on drop.
    let descriptor = Descriptor(descriptor);
    let context = Context::of_the_services()?;

    let request = AUTHZ_ACCESS_REQUEST {
        DesiredAccess: access,
        ..AUTHZ_ACCESS_REQUEST::default()
    };
    let (mut granted, mut denied) = (0u32, 0u32);
    let mut reply = AUTHZ_ACCESS_REPLY {
        ResultListLength: 1,
        GrantedAccessMask: &mut granted,
        SaclEvaluationResults: null_mut(),
        Error: &mut denied,
    };
    // SAFETY: the context and the descriptor are live; the reply has room for
    // the one result it declares.
    let done = unsafe {
        AuthzAccessCheck(
            0,
            context.client,
            &request,
            null_mut(),
            descriptor.0,
            null(),
            0,
            &mut reply,
            null_mut(),
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(denied == ERROR_SUCCESS)
}

/// The Authz client context of the services, with its resource manager.
struct Context {
    manager: AUTHZ_RESOURCE_MANAGER_HANDLE,
    client: AUTHZ_CLIENT_CONTEXT_HANDLE,
}

impl Context {
    /// [`ALL_SERVICES`] alone, then [`GROUPS`] added to it.
    fn of_the_services() -> io::Result<Self> {
        let service = sid(ALL_SERVICES)?;
        let groups = GROUPS
            .iter()
            .map(|g| sid(g))
            .collect::<io::Result<Vec<_>>>()?;
        let attributes: Vec<SID_AND_ATTRIBUTES> = groups
            .iter()
            .map(|g| SID_AND_ATTRIBUTES {
                Sid: g.0,
                Attributes: SE_GROUP_ENABLED as u32,
            })
            .collect();
        // Dropped on every return below, freeing what was made so far.
        let mut context = Self {
            manager: null_mut(),
            client: null_mut(),
        };
        // SAFETY: no callbacks and no name; the handle is written on success.
        let done = unsafe {
            AuthzInitializeResourceManager(
                AUTHZ_RM_FLAG_NO_AUDIT,
                None,
                None,
                None,
                null(),
                &mut context.manager,
            )
        };
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut alone: AUTHZ_CLIENT_CONTEXT_HANDLE = null_mut();
        // SAFETY: the SID and the resource manager are live; no expiration and
        // no dynamic group arguments.
        let done = unsafe {
            AuthzInitializeContextFromSid(
                AUTHZ_SKIP_TOKEN_GROUPS,
                service.0,
                context.manager,
                null(),
                LUID {
                    LowPart: 0,
                    HighPart: 0,
                },
                null(),
                &mut alone,
            )
        };
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        context.client = alone;
        let mut with_groups: AUTHZ_CLIENT_CONTEXT_HANDLE = null_mut();
        // SAFETY: the context is live, and the array and the SIDs it points at
        // live across the call, its length passed with it.
        let done = unsafe {
            AuthzAddSidsToContext(
                alone,
                attributes.as_ptr(),
                attributes.len() as u32,
                null(),
                0,
                &mut with_groups,
            )
        };
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        context.client = with_groups;
        // SAFETY: the first context, replaced by the new one and freed once.
        unsafe { AuthzFreeContext(alone) };
        Ok(context)
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: each handle is null or was made above, and is freed once.
        unsafe {
            if !self.client.is_null() {
                AuthzFreeContext(self.client);
            }
            if !self.manager.is_null() {
                AuthzFreeResourceManager(self.manager);
            }
        }
    }
}

/// The SID the string `text` names.
fn sid(text: &str) -> io::Result<Descriptor> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let mut sid = null_mut();
    // SAFETY: `wide` is NUL-terminated and outlives the call; on success `sid`
    // is allocated by the system.
    if unsafe { ConvertStringSidToSidW(wide.as_ptr(), &mut sid) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Descriptor(sid))
}
