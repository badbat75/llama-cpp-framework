//! The Windows side of the manager (running llama-server as a service), its
//! decisions as OS-neutral functions so they are tested on every OS: the
//! named pipe's security descriptor, who may do what from the facts of the
//! client's token, the SCM service of each instance (name, account, command
//! line, start type), the SCM states and errors as the core's, the services
//! to create and delete for the instances on disk, and the instance's log
//! file. The Win32 calls that feed and use them are the `cfg(windows)` glue.

use super::remove_files::same_final;
use super::service::{os_key_random, Action, Authority, Caller, ServiceError, UnitState};
use pai_core::engine::Engine;
use pai_core::paths::WindowsStrataDirs;
use std::path::{Path, PathBuf};

#[cfg(windows)]
pub mod entry;
#[cfg(any(windows, test))]
pub mod environment;
#[cfg(windows)]
pub mod firewall;
#[cfg(windows)]
pub mod folders;
#[cfg(windows)]
mod job;
#[cfg(windows)]
pub mod logon;
#[cfg(windows)]
pub mod models_folder;
#[cfg(windows)]
mod pipe_server;
#[cfg(windows)]
pub mod privileges;
#[cfg(windows)]
pub mod protected_file;
#[cfg(windows)]
pub mod remove_by_handle;
#[cfg(windows)]
pub mod scm;
#[cfg(windows)]
mod service_rights;

/// What a models-folder save reads from the one handle it opens the folder with (NS6w).
#[derive(Debug, Clone)]
pub struct FolderFacts {
    /// The object is a folder.
    pub folder: bool,
    /// The object is itself a reparse point.
    pub reparse: bool,
    /// The fully resolved path, `\\?\` prefix allowed; None when it cannot be read.
    pub final_path: Option<String>,
    /// The volume keeps rights (`FILE_PERSISTENT_ACLS`).
    pub persistent_acls: bool,
}

/// The disk as a models-folder save asks it (NS6w).
pub trait FolderDisk {
    type Handle;
    /// Whether the path's drive is `DRIVE_FIXED`.
    fn is_fixed_drive(&self, folder: &str) -> bool;
    /// Opens the folder once, without following a final link.
    fn open(&self, folder: &str) -> std::io::Result<(Self::Handle, FolderFacts)>;
    /// Whether the services may list and read the opened folder.
    fn services_may_read(&self, handle: &Self::Handle) -> std::io::Result<bool>;
}

/// The checks of a models folder saved on Windows, in order (NS6w decision 2).
/// The text is judged before `disk` is asked anything: a share would make the
/// manager sign in to a machine the caller names.
pub fn judge_models_folder<D: FolderDisk>(
    value: &str,
    disk: &D,
) -> Result<(), pai_core::checks::Refusal> {
    let refusal = |key, more: Option<&str>| pai_core::checks::Refusal {
        key,
        values: std::iter::once(value)
            .chain(more)
            .map(str::to_string)
            .collect(),
    };
    let not_local = || refusal("node-models-dir-not-local", None);
    if value.trim() != value || value.contains([';', '#']) || value.chars().any(char::is_control) {
        return Err(refusal("node-models-dir-refused", None));
    }
    let typed = value.replace('/', "\\");
    if !drive_path(&typed)
        || typed[2..].contains(':')
        || typed.split('\\').any(|part| part == "..")
        || !disk.is_fixed_drive(value)
    {
        return Err(not_local());
    }
    let (handle, facts) = match disk.open(value) {
        Ok((handle, facts)) if facts.folder => (handle, facts),
        _ => return Err(refusal("node-models-dir-missing", None)),
    };
    // One trailing separator on each side: a drive root keeps its own.
    let ended = |path: &str| format!("{}\\", path.trim_end_matches('\\'));
    let real = facts
        .final_path
        .as_deref()
        .map(|path| path.strip_prefix(r"\\?\").unwrap_or(path))
        .filter(|path| drive_path(&ended(path)))
        .ok_or_else(not_local)?;
    if facts.reparse || !same_final(&ended(&typed), &ended(real)) {
        return Err(refusal("node-models-dir-link", Some(real)));
    }
    if !facts.persistent_acls {
        return Err(not_local());
    }
    if !matches!(disk.services_may_read(&handle), Ok(true)) {
        return Err(refusal("node-models-dir-services-no-read", None));
    }
    Ok(())
}

/// Whether `path` starts `X:\`.
fn drive_path(path: &str) -> bool {
    path.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && path.get(1..3) == Some(":\\")
}

/// The manager's own service, registered by the MSI.
pub const MANAGER_SERVICE: &str = "private-ai-manager";

/// The observer's service, `pai-manager observer`.
pub const OBSERVER_SERVICE: &str = "private-ai-observer";

/// The named pipe's security descriptor (SDDL): LocalSystem its owner, the
/// only one the client takes (`pai_core::client::pipe::check_pipe_owner`),
/// so only an account that may name it as owner creates the pipe; network
/// logons denied, SYSTEM and Administrators full access, interactive users
/// read and write data only (`pai_core::client::pipe::CLIENT_ACCESS`),
/// never `FILE_CREATE_PIPE_INSTANCE`. The last two ACEs give the same client
/// rights to `NT SERVICE\private-ai-bff` and `NT SERVICE\private-ai-gateway`,
/// by their service SIDs ([MS-LSAT] 3.1.1.1.2: fixed by the service's name);
/// their tokens are neither interactive nor an administrator's, so each may
/// ask the read-only calls and those the manager answers to it alone.
pub const PIPE_SDDL: &str = "O:SYD:P(D;;GA;;;NU)(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x12008b;;;IU)\
    (A;;0x12008b;;;S-1-5-80-4088784262-1422927641-1363593751-33154763-2531830098)\
    (A;;0x12008b;;;S-1-5-80-2204959170-1039471563-1536988270-1261409399-75162194)";

/// The security descriptor of the observer's pipe (`ARCHITECTURE.md`, "The
/// observer on Windows", (2)): `NT SERVICE\private-ai-observer` its owner, the
/// only one the bff takes, and the only account with full access; the bff's
/// account given the client's rights; nobody else.
pub const OBSERVER_PIPE_SDDL: &str =
    "O:S-1-5-80-4143781525-3092790460-4138549847-653503625-1579326891D:P(D;;GA;;;NU)\
    (A;;GA;;;S-1-5-80-4143781525-3092790460-4138549847-653503625-1579326891)\
    (A;;0x12008b;;;S-1-5-80-4088784262-1422927641-1363593751-33154763-2531830098)";

/// The protected DACL of the secret records (`hf.ini`, `ARCHITECTURE.md` "(9) M5";
/// `gateway-keys.ini`, "The gateway (R11"): SYSTEM and Administrators full
/// access, and no inherited ACE, so the read the folder `config\` gives its
/// services does not reach the record.
pub const SECRET_FILE_SDDL: &str = "D:P(A;;FA;;;SY)(A;;FA;;;BA)";

/// The DACL of `bff.ini` (NS5b): the MSI's own, the `BffIni` file's
/// `PermissionEx` in installer/private-ai-framework.wxs, so a file the
/// manager makes or replaces carries the rights the installer's file has:
/// protected, nothing inherited, SYSTEM and Administrators full control, and
/// Users (`BU`) and the services (`S-1-5-80-0`) read only. `pai web` reads
/// the address as a plain user, so the file's read is what it stands for;
/// the pinned test reads the MSI source itself, the two cannot drift.
pub const BFF_INI_SDDL: &str =
    "D:PAI(A;;FA;;;SY)(A;;FA;;;BA)(A;;0x1200a9;;;BU)(A;;0x1200a9;;;S-1-5-80-0)";

/// The service SID of `NT SERVICE\private-ai-bff`, the one [`PIPE_SDDL`]'s
/// service ACEs name first: the only caller `Authenticate` answers.
const BFF_SID: &str = pai_core::bff_cfg::SERVICE_SID;

/// The service SID of `NT SERVICE\private-ai-gateway` (GW2b2): the only caller
/// `GatewayConfig` answers.
const GATEWAY_SID: &str = pai_core::gateway_cfg::SERVICE_SID;

/// `CreateNamedPipeW`'s pipe mode: a byte stream, blocking, remote clients
/// rejected.
pub const PIPE_MODE: u32 = PIPE_REJECT_REMOTE_CLIENTS;

/// `PIPE_REJECT_REMOTE_CLIENTS` (`PIPE_TYPE_BYTE`, `PIPE_READMODE_BYTE` and
/// `PIPE_WAIT` are 0).
const PIPE_REJECT_REMOTE_CLIENTS: u32 = 0x0000_0008;

/// The Administrators alias, `S-1-5-32-544`.
pub const SID_ADMINISTRATORS: &str = "S-1-5-32-544";

/// LocalSystem, `S-1-5-18`.
pub const SID_LOCAL_SYSTEM: &str = "S-1-5-18";

/// The interactive logon group, `S-1-5-4`.
pub const SID_INTERACTIVE: &str = "S-1-5-4";

/// `SID_AND_ATTRIBUTES.Attributes`: enabled for access checks.
pub const SE_GROUP_ENABLED: u32 = 0x0000_0004;

/// `SID_AND_ATTRIBUTES.Attributes`: deny-only (a UAC-filtered admin token's
/// Administrators).
pub const SE_GROUP_USE_FOR_DENY_ONLY: u32 = 0x0000_0010;

/// One group of the client's token: its SID string and attributes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenGroup {
    pub sid: String,
    pub attributes: u32,
}

/// What the manager needs from the client's token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenFacts {
    /// The user's SID string: the [`Caller`].
    pub sid: String,
    /// The interactive group is in the token, enabled.
    pub interactive: bool,
    /// The Administrators group is in the token, enabled or deny-only.
    pub admin_member: bool,
    /// The local group `pai` is in the token, enabled.
    pub pai_member: bool,
    /// The local group `pai-automation` is in the token, enabled (AU4).
    pub automation_member: bool,
}

impl TokenFacts {
    /// The facts of a token of user `sid` with `groups` (`TokenUser`,
    /// `TokenGroups`); `pai` is the SID of the local group `pai`, None when
    /// it was not found. The group `pai-automation` is not looked up, so the
    /// token is not one of its members.
    pub fn from_groups(sid: &str, groups: &[TokenGroup], pai: Option<&str>) -> TokenFacts {
        TokenFacts::from_groups_with_automation(sid, groups, pai, None)
    }

    /// [`TokenFacts::from_groups`] with the SID of the local group
    /// `pai-automation`, None when it was not found (AU4).
    pub fn from_groups_with_automation(
        sid: &str,
        groups: &[TokenGroup],
        pai: Option<&str>,
        automation: Option<&str>,
    ) -> TokenFacts {
        let has = |wanted: &str, mask: u32| {
            groups
                .iter()
                .any(|g| g.sid == wanted && g.attributes & mask != 0)
        };
        // A group counts when it is enabled and not deny-only, as INTERACTIVE
        // does: a UAC-filtered token's Administrators is deny-only, and a
        // restricted token's `pai` is.
        let enabled = |wanted: &str| {
            groups.iter().any(|g| {
                g.sid == wanted
                    && g.attributes & SE_GROUP_ENABLED != 0
                    && g.attributes & SE_GROUP_USE_FOR_DENY_ONLY == 0
            })
        };
        TokenFacts {
            sid: sid.to_string(),
            interactive: enabled(SID_INTERACTIVE),
            admin_member: has(
                SID_ADMINISTRATORS,
                SE_GROUP_ENABLED | SE_GROUP_USE_FOR_DENY_ONLY,
            ),
            pai_member: pai.is_some_and(enabled),
            automation_member: automation.is_some_and(enabled),
        }
    }
}

/// The name of the local group of the unattended clients (AU4).
pub const AUTOMATION_GROUP: &str = "pai-automation";

/// The pipe's SDDL with an ACE for the group `pai-automation` when its SID
/// was found (AU4): the same client rights the interactive users' ACE gives
/// (`0x12008b`, `pai_core::client::pipe::CLIENT_ACCESS`, never
/// `FILE_CREATE_PIPE_INSTANCE`), after the `NU` deny. Without the SID the
/// base [`PIPE_SDDL`], and the group's tokens get only what the base ACEs
/// already give them.
pub fn pipe_sddl(automation: Option<&str>) -> String {
    match automation {
        Some(sid) => format!("{PIPE_SDDL}(A;;0x12008b;;;{sid})"),
        None => PIPE_SDDL.to_string(),
    }
}

/// Whether a caller with `facts` may do `action`: control is any interactive
/// user, an administrator, or a member of `pai` or of `pai-automation`;
/// configure a member of the local group `pai` (what `Authenticate` checks on
/// the web sign-in), plus LocalSystem, whose own token holds no group of the
/// machine; tune (ARCHITECTURE.md "Unattended clients") a member of either
/// group, plus LocalSystem.
pub fn allowed(facts: &TokenFacts, action: Action) -> bool {
    match action {
        Action::Control => {
            facts.interactive || facts.admin_member || facts.pai_member || facts.automation_member
        }
        Action::Configure => facts.pai_member || facts.sid == SID_LOCAL_SYSTEM,
        Action::Tune => {
            facts.pai_member || facts.automation_member || facts.sid == SID_LOCAL_SYSTEM
        }
    }
}

/// `SID_NAME_USE`: the account type `LookupAccountNameW` reports for the
/// name it found (values from the windows-sys source, meanings from
/// learn.microsoft.com/en-us/windows/win32/api/winnt/ne-winnt-sid_name_use).
/// Only [`SID_TYPE_ALIAS`], a local group (an alias), is an account `pai`
/// may be.
pub const SID_TYPE_USER: i32 = 1;
/// See [`SID_TYPE_USER`].
pub const SID_TYPE_GROUP: i32 = 2;
/// See [`SID_TYPE_USER`].
pub const SID_TYPE_DOMAIN: i32 = 3;
/// See [`SID_TYPE_USER`]: a local group.
pub const SID_TYPE_ALIAS: i32 = 4;
/// See [`SID_TYPE_USER`].
pub const SID_TYPE_WELL_KNOWN_GROUP: i32 = 5;
/// See [`SID_TYPE_USER`].
pub const SID_TYPE_DELETED_ACCOUNT: i32 = 6;
/// See [`SID_TYPE_USER`].
pub const SID_TYPE_INVALID: i32 = 7;
/// See [`SID_TYPE_USER`].
pub const SID_TYPE_UNKNOWN: i32 = 8;
/// See [`SID_TYPE_USER`].
pub const SID_TYPE_COMPUTER: i32 = 9;
/// See [`SID_TYPE_USER`].
pub const SID_TYPE_LABEL: i32 = 10;
/// See [`SID_TYPE_USER`].
pub const SID_TYPE_LOGON_SESSION: i32 = 11;

/// The SID string `sid` of the account `LookupAccountNameW` found for the
/// group's name, accepted only when that account is a local group of this
/// computer: its type `use_for` is [`SID_TYPE_ALIAS`] and the domain the
/// call reported, `domain`, is this computer's name `computer`, compared
/// case-insensitively as Windows compares names. None for anything else.
///
/// A bare name with no system named is searched on the local computer,
/// then the primary domain, then its trusted domains (`LookupAccountNameW`:
/// learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-lookupaccountnamew),
/// so when the machine has no local `pai` a domain group, a domain user, or
/// a group of a trusted domain answers the search. Their members are not
/// this machine's `pai`: taking their SID would hand `configure` to
/// accounts nobody added.
pub fn local_alias_sid<'a>(
    use_for: i32,
    domain: &str,
    computer: &str,
    sid: &'a str,
) -> Option<&'a str> {
    (use_for == SID_TYPE_ALIAS && domain.eq_ignore_ascii_case(computer)).then_some(sid)
}

/// The Windows [`Authority`]: the facts of the connection served on this
/// thread, set by [`TokenAuthority::with_caller`]. Outside it, or for a
/// caller other than that connection's, nobody is authorized.
pub struct TokenAuthority;

thread_local! {
    /// The facts of the connection this thread serves.
    static CONNECTION: std::cell::RefCell<Option<TokenFacts>> = const { std::cell::RefCell::new(None) };
}

/// Clears this thread's connection when dropped, on return or unwind.
struct ClearConnection;

impl Drop for ClearConnection {
    fn drop(&mut self) {
        CONNECTION.with(|c| c.borrow_mut().take());
    }
}

impl TokenAuthority {
    /// Run `f` with the caller of `facts` (its SID) as this thread's
    /// connection, cleared again when `f` returns or panics.
    pub fn with_caller<T>(facts: TokenFacts, f: impl FnOnce(&Caller) -> T) -> T {
        let caller = Caller(facts.sid.clone());
        CONNECTION.with(|c| *c.borrow_mut() = Some(facts));
        let _clear = ClearConnection;
        f(&caller)
    }
}

/// The account name of the SID string `sid`: `DOMAIN\name`, or the name alone
/// when the account has no domain; None when the SID does not convert or no
/// account holds it (`ConvertStringSidToSidW`, `LookupAccountSidW`).
#[cfg(windows)]
fn account_of_sid(sid: &str) -> Option<String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::ConvertStringSidToSidW;
    use windows_sys::Win32::Security::{LookupAccountSidW, PSID, SID_NAME_USE};
    let wide: Vec<u16> = sid.encode_utf16().chain(std::iter::once(0)).collect();
    let mut psid: PSID = std::ptr::null_mut();
    // SAFETY: `wide` is NUL-terminated and outlives the call; on success `psid`
    // is a SID the system allocated, freed below.
    if unsafe { ConvertStringSidToSidW(wide.as_ptr(), &mut psid) } == 0 {
        return None;
    }
    let (mut name_len, mut domain_len, mut kind): (u32, u32, SID_NAME_USE) = (0, 0, 0);
    // SAFETY: with no buffers the call only reports the two lengths it needs.
    unsafe {
        LookupAccountSidW(
            std::ptr::null(),
            psid,
            std::ptr::null_mut(),
            &mut name_len,
            std::ptr::null_mut(),
            &mut domain_len,
            &mut kind,
        )
    };
    let mut name = vec![0u16; name_len as usize];
    let mut domain = vec![0u16; domain_len as usize];
    // SAFETY: each buffer has the length the first call reported; `psid` is live.
    let found = unsafe {
        LookupAccountSidW(
            std::ptr::null(),
            psid,
            name.as_mut_ptr(),
            &mut name_len,
            domain.as_mut_ptr(),
            &mut domain_len,
            &mut kind,
        )
    };
    // SAFETY: `psid` came from ConvertStringSidToSidW, which LocalFree frees.
    unsafe { LocalFree(psid) };
    if found == 0 {
        return None;
    }
    let name = String::from_utf16_lossy(&name[..name_len as usize]);
    let domain = String::from_utf16_lossy(&domain[..domain_len as usize]);
    Some(if domain.is_empty() {
        name
    } else {
        format!("{domain}\\{name}")
    })
}

impl Authority for TokenAuthority {
    /// The account of the caller's SID; None off Windows, where no SID exists.
    fn account_name(&self, caller: &Caller) -> Option<String> {
        #[cfg(windows)]
        {
            account_of_sid(&caller.0)
        }
        #[cfg(not(windows))]
        {
            let _ = caller;
            None
        }
    }

    /// Windows never prompts: the same answer as [`Self::is_authorized`].
    fn is_authorized_quietly(&self, caller: &Caller, action: Action) -> bool {
        self.is_authorized(caller, action)
    }

    fn is_authorized(&self, caller: &Caller, action: Action) -> bool {
        CONNECTION.with(|c| {
            c.borrow()
                .as_ref()
                .is_some_and(|facts| facts.sid == caller.0 && allowed(facts, action))
        })
    }

    /// The connection's own caller, whose SID is the gateway's service SID (GW2b2).
    fn is_gateway(&self, caller: &Caller) -> bool {
        CONNECTION.with(|c| {
            c.borrow()
                .as_ref()
                .is_some_and(|facts| facts.sid == caller.0 && facts.sid == GATEWAY_SID)
        })
    }

    /// The connection's own caller, whose SID is the bff's service SID.
    fn is_bff(&self, caller: &Caller) -> bool {
        CONNECTION.with(|c| {
            c.borrow()
                .as_ref()
                .is_some_and(|facts| facts.sid == caller.0 && facts.sid == BFF_SID)
        })
    }
}

/// The SCM service name of instance `id` (`llama.cpp_<id>`), None for an
/// invalid id.
pub fn service_name(engine: Engine, id: &str) -> Option<String> {
    pai_core::paths::valid_instance_id(id)
        .then(|| format!("{}{id}", engine.windows_service_prefix()))
}

/// The SCM name of every llama.cpp instance's service, before the id.
#[cfg(test)]
const SERVICE_PREFIX: &str = Engine::LlamaCpp.windows_service_prefix();

/// The instance id an SCM service name stands for, None when it is not one
/// of `engine`'s. Service names compare case-insensitively.
pub fn instance_of_service(engine: Engine, name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let id = lower.strip_prefix(engine.windows_service_prefix())?;
    pai_core::paths::valid_instance_id(id).then(|| id.to_string())
}

/// `SERVICE_WIN32_OWN_PROCESS`.
pub const SERVICE_WIN32_OWN_PROCESS: u32 = 0x0000_0010;
/// `SERVICE_DEMAND_START`.
pub const SERVICE_DEMAND_START: u32 = 0x0000_0003;
/// `SERVICE_AUTO_START`.
pub const SERVICE_AUTO_START: u32 = 0x0000_0002;

/// The SCM service of an instance, what `CreateServiceW` /
/// `ChangeServiceConfigW` are given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceSpec {
    pub name: String,
    pub display_name: String,
    pub executable: PathBuf,
    pub arguments: Vec<String>,
    /// `lpServiceStartName`: the virtual account, no password.
    pub account: String,
    pub service_type: u32,
    /// Given to `CreateServiceW` only: a new instance starts disabled.
    pub start_type: u32,
    /// The preshutdown timeout in milliseconds, the
    /// `SERVICE_CONFIG_PRESHUTDOWN_INFO`'s `dwPreshutdownTimeout`: how long
    /// the SCM leaves the service for the snapshot save of a reboot,
    /// [`PRESHUTDOWN_TIMEOUT`] in the SCM's unit.
    pub preshutdown_timeout_ms: u32,
}

/// The service of instance `id` run by `exe` (`pai-manager.exe`), None for an
/// invalid id.
pub fn service_spec(engine: Engine, id: &str, exe: &Path) -> Option<ServiceSpec> {
    let name = service_name(engine, id)?;
    let (title, arguments, preshutdown) = match engine {
        Engine::LlamaCpp => (
            "llama.cpp",
            vec!["run-instance".into(), id.into()],
            PRESHUTDOWN_TIMEOUT,
        ),
        Engine::Strata => (
            "Strata",
            vec!["run-instance".into(), "strata".into(), id.into()],
            STRATA_PRESHUTDOWN_TIMEOUT,
        ),
    };
    Some(ServiceSpec {
        display_name: format!("{title} server {id} (Private AI Framework)"),
        executable: exe.to_path_buf(),
        arguments,
        account: format!(r"NT SERVICE\{name}"),
        service_type: SERVICE_WIN32_OWN_PROCESS,
        start_type: boot_start_type(false),
        name,
        preshutdown_timeout_ms: preshutdown.as_millis() as u32,
    })
}

/// The service's command line as the SCM keeps it (`lpBinaryPathName`):
/// the executable quoted, then the arguments.
pub fn image_path(spec: &ServiceSpec) -> String {
    let mut line = format!("\"{}\"", spec.executable.display());
    for arg in &spec.arguments {
        line.push(' ');
        line.push_str(arg);
    }
    line
}

// Strata's services and folders (ARCHITECTURE.md, "Strata on Windows", decisions 2 and 3).

/// What the start's sync does with one engine's record.
#[derive(Debug, PartialEq, Eq)]
pub enum RecordSync {
    Sync(Vec<String>),
    Report(std::io::ErrorKind),
    Nothing,
}

/// A record that cannot be read or names no instance plans nothing, so it deletes nothing.
/// llama.cpp's record is shipped, so that is reported; Strata's is there only once an instance
/// was made.
pub fn record_sync(engine: Engine, record: std::io::Result<Vec<String>>) -> RecordSync {
    use std::io::ErrorKind;
    match (engine, record) {
        (_, Ok(ids)) if !ids.is_empty() => RecordSync::Sync(ids),
        (Engine::Strata, Ok(_)) => RecordSync::Nothing,
        (Engine::Strata, Err(e)) if e.kind() == ErrorKind::NotFound => RecordSync::Nothing,
        (Engine::LlamaCpp, Ok(_)) => RecordSync::Report(ErrorKind::InvalidData),
        (_, Err(e)) => RecordSync::Report(e.kind()),
    }
}

/// What a machine root is made with, in one call (`ARCHITECTURE.md`, "Machine folders made
/// before ours"): owner SYSTEM and the installers' protected DACL.
pub const MACHINE_ROOT_SDDL: &str = "O:SYD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)";

/// The two accepted owners of a machine folder: SYSTEM and the Administrators.
const MACHINE_OWNERS: [&str; 2] = ["S-1-5-18", "S-1-5-32-544"];

/// The most a root's entry may give anybody else: read and execute.
const MACHINE_ROOT_READ: u32 = 0x1200a9;

/// A machine folder as the check reads it, from one handle that follows no link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineFolder {
    /// The owner's SID, as text.
    pub owner: String,
    /// A folder, and itself no link.
    pub real_folder: bool,
    /// The SID and the access mask of each entry that allows, the inherit-only ones included;
    /// None when what it allows cannot be told: it has no DACL, which allows everybody
    /// everything, or an entry that is neither a plain allow nor a plain deny.
    pub entries: Option<Vec<(String, u32)>>,
}

/// How a machine folder is judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineFolderKind {
    /// By its link, its owner and its entries.
    Root,
    /// By its link and its owner alone: its entries differ by design.
    Fixed,
}

/// Whether SYSTEM may use `folder`; the text of the refusal names it.
pub fn judge_machine_folder(
    folder: &Path,
    kind: MachineFolderKind,
    read: std::io::Result<MachineFolder>,
) -> Result<(), String> {
    use crate::strings::fill;
    let shown = folder.display();
    let read = read.map_err(|e| fill("manager-folder-unread", &[&shown, &e]))?;
    if !read.real_folder {
        // An administrator may have linked `models` on purpose: the text names the supported way.
        let key = if kind == MachineFolderKind::Fixed && folder.ends_with("models") {
            "manager-folder-models-link"
        } else {
            "manager-folder-link"
        };
        return Err(fill(key, &[&shown]));
    }
    if !MACHINE_OWNERS.contains(&read.owner.as_str()) {
        return Err(fill("manager-folder-owner", &[&shown, &read.owner]));
    }
    if kind == MachineFolderKind::Fixed {
        return Ok(());
    }
    let Some(entries) = read.entries else {
        return Err(fill("manager-folder-rights-unknown", &[&shown]));
    };
    let open = entries.iter().find(|(sid, mask)| {
        !MACHINE_OWNERS.contains(&sid.as_str()) && mask & !MACHINE_ROOT_READ != 0
    });
    match open {
        Some((sid, _)) => Err(fill("manager-folder-open", &[&shown, sid])),
        None => Ok(()),
    }
}

/// One of the two machine roots, and the fixed folders in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineRoot {
    pub root: PathBuf,
    pub fixed: Vec<PathBuf>,
}

/// The framework's root, which holds the manager's log, then the engine's.
pub fn machine_roots(program_data: &Path) -> Vec<MachineRoot> {
    let root = |name: &str, fixed: &[&str]| {
        let root = program_data.join(name);
        MachineRoot {
            fixed: fixed.iter().map(|folder| root.join(folder)).collect(),
            root,
        }
    };
    let framework = [
        "config", "logs", "models", "observer", "web", "gateway", "strata",
    ];
    vec![
        root("private-ai", &framework),
        root("llama.cpp", &["config", "logs", "models", "state"]),
    ]
}

/// Why the manager does not start.
#[derive(Debug, PartialEq, Eq)]
pub struct RootsRefused {
    pub reason: String,
    /// The framework's root is good, so the manager's log may be written.
    pub may_log: bool,
}

fn folder_missing(found: &std::io::Result<MachineFolder>) -> bool {
    let error = found.as_ref().err();
    error.is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

/// Judges the root `of`, read as `found`, then its fixed folders; a missing one of those is
/// nothing.
fn judge_machine_root(
    of: &MachineRoot,
    found: std::io::Result<MachineFolder>,
    read: &mut dyn FnMut(&Path) -> std::io::Result<MachineFolder>,
) -> Result<(), String> {
    judge_machine_folder(&of.root, MachineFolderKind::Root, found)?;
    for folder in &of.fixed {
        let found = read(folder);
        if !folder_missing(&found) {
            judge_machine_folder(folder, MachineFolderKind::Fixed, found)?;
        }
    }
    Ok(())
}

/// Judges `roots`, as [`machine_roots`] gives them. A missing root is made, then read and judged
/// like any other; a missing fixed folder is nothing.
pub fn check_machine_roots(
    roots: &[MachineRoot],
    read: &mut dyn FnMut(&Path) -> std::io::Result<MachineFolder>,
    make: &mut dyn FnMut(&Path) -> std::io::Result<()>,
) -> Result<(), RootsRefused> {
    let mut check = |of: &MachineRoot| {
        let mut found = read(&of.root);
        if folder_missing(&found) {
            make(&of.root).map_err(|e| {
                crate::strings::fill("manager-folder-not-made", &[&of.root.display(), &e])
            })?;
            // Missing still, somebody took it away: the judge refuses it as unreadable.
            found = read(&of.root);
        }
        judge_machine_root(of, found, read)
    };
    for (index, root) in roots.iter().enumerate() {
        // The first is the framework's: past it, the log may be written.
        check(root).map_err(|reason| RootsRefused {
            reason,
            may_log: index > 0,
        })?;
    }
    Ok(())
}

/// The protected DACLs of Strata's machine folders, inherited by what they hold: SYSTEM and
/// Administrators full; the services (`S-1-5-80-0`) read `config\` and `state\` and modify
/// `logs\`, which users read.
pub const STRATA_CONFIG_SDDL: &str =
    "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;S-1-5-80-0)";
pub const STRATA_LOGS_SDDL: &str = "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)\
    (A;OICI;0x1301bf;;;S-1-5-80-0)(A;OICI;0x1200a9;;;BU)";
pub const STRATA_STATE_SDDL: &str = STRATA_CONFIG_SDDL;

/// KF2: what a Strata instance's state folder gets just before its deletion: SYSTEM and
/// Administrators full, nobody else.
pub const STRATA_OPENING_SDDL: &str = "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)";

/// The DACL of `state\<id>\`: SYSTEM, Administrators, and modify for the instance's account
/// `sid` alone, as the render there names the program the server starts.
pub fn strata_instance_state_sddl(sid: &str) -> String {
    format!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1301bf;;;{sid})")
}

/// Set each folder's DACL through `secure`, which makes a missing one, when Strata is
/// `installed`; the folders that failed, the others still set.
pub fn secure_strata_folders(
    installed: bool,
    dirs: &WindowsStrataDirs,
    secure: &mut dyn FnMut(&Path, &str) -> std::io::Result<()>,
) -> Vec<(PathBuf, std::io::ErrorKind)> {
    if !installed {
        return Vec::new();
    }
    [
        (&dirs.config, STRATA_CONFIG_SDDL),
        (&dirs.logs, STRATA_LOGS_SDDL),
        (&dirs.state, STRATA_STATE_SDDL),
    ]
    .into_iter()
    .filter_map(|(path, sddl)| secure(path, sddl).err().map(|e| (path.clone(), e.kind())))
    .collect()
}

/// Whether the pass over Strata's folders goes on into what `folder` holds. Not in `state\`:
/// each `state\<id>\` there has a DACL of its own, which that of `state\` must not replace.
pub fn walks_contents(dirs: &WindowsStrataDirs, folder: &Path) -> bool {
    folder != dirs.state
}

/// Whether the object found at the final path `child` is the entry `name` of the folder found
/// at the final path `parent`: ASCII case aside, both as `GetFinalPathNameByHandleW` answers,
/// prefix and all.
pub fn same_child(parent: &str, name: &str, child: &str) -> bool {
    child.eq_ignore_ascii_case(&format!(r"{}\{name}", parent.trim_end_matches('\\')))
}

/// The steps that ready a Strata instance's service.
pub trait StrataSteps {
    /// Create the service of `spec`; one already there is a success.
    fn create_service(&mut self, spec: &ServiceSpec) -> Result<(), ServiceError>;
    /// The SID of `account`, which resolves once its service exists.
    fn account_sid(&mut self, account: &str) -> Result<String, ServiceError>;
    /// Make the folder when missing and set its DACL.
    fn secure_folder(&mut self, path: &Path, sddl: &str) -> Result<(), ServiceError>;
}

/// The service of `spec`, then its state folder `state` for its account alone.
pub fn ready_strata_instance(
    spec: &ServiceSpec,
    state: &Path,
    steps: &mut dyn StrataSteps,
) -> Result<(), ServiceError> {
    steps.create_service(spec)?;
    let sid = steps.account_sid(&spec.account)?;
    steps.secure_folder(state, &strata_instance_state_sddl(&sid))
}

const SERVICE_STOPPED: u32 = 1;
const SERVICE_START_PENDING: u32 = 2;
const SERVICE_STOP_PENDING: u32 = 3;
const SERVICE_RUNNING: u32 = 4;
const SERVICE_CONTINUE_PENDING: u32 = 5;
const SERVICE_PAUSE_PENDING: u32 = 6;
const SERVICE_PAUSED: u32 = 7;
/// `dwWin32ExitCode` when `dwServiceSpecificExitCode` holds the code.
pub const ERROR_SERVICE_SPECIFIC_ERROR: u32 = 1066;
const ERROR_SERVICE_ALREADY_RUNNING: u32 = 1056;
const ERROR_SERVICE_DOES_NOT_EXIST: u32 = 1060;
const ERROR_SERVICE_NOT_ACTIVE: u32 = 1062;
/// `dwWin32ExitCode` of a service not started since the last boot.
const ERROR_SERVICE_NEVER_STARTED: u32 = 1077;

/// The core's state of a service from its `SERVICE_STATUS`.
pub fn unit_state(current_state: u32, win32_exit_code: u32, service_exit_code: u32) -> UnitState {
    match current_state {
        SERVICE_STOPPED => match (win32_exit_code, service_exit_code) {
            (0, _) | (ERROR_SERVICE_SPECIFIC_ERROR, 0) => UnitState::Inactive,
            // Created but never started since the boot: nothing failed.
            (ERROR_SERVICE_NEVER_STARTED, _) => UnitState::Inactive,
            _ => UnitState::Failed,
        },
        SERVICE_START_PENDING | SERVICE_CONTINUE_PENDING => UnitState::Activating,
        SERVICE_RUNNING | SERVICE_PAUSED => UnitState::Active,
        SERVICE_STOP_PENDING | SERVICE_PAUSE_PENDING => UnitState::Deactivating,
        _ => UnitState::Inactive,
    }
}

/// The core's state of an instance's service: activating while a restart of
/// it is pending, and while it runs without the mark of a ready engine
/// ([`SERVICE_ACCEPT_PARAMCHANGE`]).
pub fn instance_state(
    current_state: u32,
    controls_accepted: u32,
    win32_exit_code: u32,
    service_exit_code: u32,
    restart_pending: bool,
) -> UnitState {
    let loading =
        current_state == SERVICE_RUNNING && controls_accepted & SERVICE_ACCEPT_PARAMCHANGE == 0;
    if restart_pending || loading {
        UnitState::Activating
    } else {
        unit_state(current_state, win32_exit_code, service_exit_code)
    }
}

/// The `dwControlsAccepted` of an instance whose engine is ready: a running
/// one's ([`controls_accepted`]) and the mark.
pub fn ready_controls_accepted(running: bool) -> u32 {
    if running {
        controls_accepted(running) | SERVICE_ACCEPT_PARAMCHANGE
    } else {
        0
    }
}

/// How the wait for an engine's readiness ended.
#[derive(Debug, PartialEq, Eq)]
pub enum ReadyWait {
    Ready,
    ChildEnded,
    Deadline,
}

/// The wait for an engine's readiness: probe `ready` at once and then every
/// `WAIT_READY_INTERVAL`, until it is, the child ended, or
/// `WAIT_READY_DEADLINE` passed.
pub fn wait_for_ready(
    ready: &mut dyn FnMut() -> bool,
    child_ended: &mut dyn FnMut() -> bool,
    sleep: &mut dyn FnMut(std::time::Duration),
    elapsed: &mut dyn FnMut() -> std::time::Duration,
) -> ReadyWait {
    loop {
        if child_ended() {
            return ReadyWait::ChildEnded;
        }
        if ready() {
            return ReadyWait::Ready;
        }
        if elapsed() >= super::WAIT_READY_DEADLINE {
            return ReadyWait::Deadline;
        }
        sleep(super::WAIT_READY_INTERVAL);
    }
}

/// Whether the engine is ready: its health is, and every listener on its port
/// (`listener_owners`, their process ids) is a process of its job.
pub fn engine_ready(health: super::Health, listener_owners: &[u32], job: &[u32]) -> bool {
    health == super::Health::Ready
        && !listener_owners.is_empty()
        && listener_owners.iter().all(|owner| job.contains(owner))
}

/// Whether a `ControlService(STOP)` that failed with `code`, the service then
/// in `current_state`, found its stop already under way.
pub fn stop_already_under_way(code: u32, current_state: u32) -> bool {
    // ERROR_SERVICE_CANNOT_ACCEPT_CTRL, in SERVICE_STOPPED or
    // SERVICE_STOP_PENDING.
    code == 1061 && matches!(current_state, 1 | 3)
}

/// The job object holding every process of one instance.
pub trait InstanceJob {
    /// Ends every process in the job.
    fn terminate(&mut self);
    /// The process ids in the job; None when they cannot be read.
    fn processes(&mut self) -> Option<Vec<u32>>;
}

/// How long an ended job has to empty.
const JOB_EMPTY_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// The pause between two reads of an ended job.
const JOB_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// Ends the job and returns once no process is left in it, `pending` called
/// for each wait. False when it has not emptied within [`JOB_EMPTY_WAIT`].
pub fn end_job(
    job: &mut dyn InstanceJob,
    sleep: &mut dyn FnMut(std::time::Duration),
    pending: &mut dyn FnMut(),
) -> bool {
    job.terminate();
    let mut waited = std::time::Duration::ZERO;
    loop {
        // A list that cannot be read is not an empty one.
        if job.processes().is_some_and(|left| left.is_empty()) {
            return true;
        }
        if waited >= JOB_EMPTY_WAIT {
            return false;
        }
        pending();
        sleep(JOB_POLL);
        waited += JOB_POLL;
    }
}

/// The exit report of an instance whose job did not empty.
pub fn job_not_empty_report() -> (u32, u32) {
    (ERROR_SERVICE_SPECIFIC_ERROR, 2)
}

/// The exit report of an engine that was never ready and was not asked to
/// stop: ended at the bound, or gone by itself with code 0.
pub fn ready_deadline_report() -> (u32, u32) {
    (ERROR_SERVICE_SPECIFIC_ERROR, 1)
}

/// What `run-instance` reports as `dwWin32ExitCode` and
/// `dwServiceSpecificExitCode` when it stops: `requested` when the SCM asked
/// it to stop, `child` llama-server's exit code (None: it never ran).
pub fn exit_report(requested: bool, child: Option<i32>) -> (u32, u32) {
    match (requested, child) {
        (true, _) | (false, Some(0)) => (0, 0),
        // The code bit for bit: an NTSTATUS crash code is negative as i32.
        (false, Some(code)) => (ERROR_SERVICE_SPECIFIC_ERROR, code as u32),
        (false, None) => (ERROR_SERVICE_SPECIFIC_ERROR, 1),
    }
}

// ── Snapshots at the instance's own stop ───────────────────────────────
// `run-instance` writes the slot snapshots before it kills llama-server,
// on a Stop and on a Preshutdown. The values below and their meanings:
// SERVICE_STATUS (learn.microsoft.com/en-us/windows/win32/api/winsvc/ns-winsvc-service_status);
// the shutdown timings come from the HandlerEx Remarks
// (learn.microsoft.com/en-us/windows/win32/api/winsvc/nc-winsvc-lphandler_function_ex).

/// `dwControlsAccepted`: the service may be stopped.
pub const SERVICE_ACCEPT_STOP: u32 = 0x1;
/// `dwControlsAccepted`: the service is notified at system shutdown. Not
/// accepted: it is not the save path (see [`controls_accepted`]). The
/// shutdown bit is 0x4, 0x2 is the pause/continue bit, which no service
/// here takes.
pub const SERVICE_ACCEPT_SHUTDOWN: u32 = 0x4;
/// `dwControlsAccepted`: the service takes the parameter-change control;
/// on an instance, the mark that its engine is ready (GW8a).
pub const SERVICE_ACCEPT_PARAMCHANGE: u32 = 0x8;
/// `dwControlsAccepted`: the service takes part in the system shutdown
/// before the shutdown begins, on its own timeout.
pub const SERVICE_ACCEPT_PRESHUTDOWN: u32 = 0x100;
/// The control code for a stop.
pub const SERVICE_CONTROL_STOP: u32 = 0x1;
/// The control code for a status poll.
pub const SERVICE_CONTROL_INTERROGATE: u32 = 0x4;
/// The control code for the shutdown notification.
pub const SERVICE_CONTROL_SHUTDOWN: u32 = 0x5;
/// The control code for the pre-shutdown notification.
pub const SERVICE_CONTROL_PRESHUTDOWN: u32 = 0xF;

/// The `dwControlsAccepted` of an instance service: a running instance
/// accepts the Stop, and the Preshutdown that saves the snapshots of a
/// reboot. Plain shutdown is not accepted: the SCM gives it about 20 s
/// (HandlerEx Remarks), too short for a snapshot write, so the reboot
/// path is the preshutdown, bounded by the service's own timeout
/// ([`PRESHUTDOWN_TIMEOUT`]). A service that is not running accepts
/// nothing.
pub fn controls_accepted(running: bool) -> u32 {
    if running {
        SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_PRESHUTDOWN
    } else {
        0
    }
}

/// Whether control `control` ends the instance's run: the Stop, and the
/// Preshutdown of a system shutdown. An ended run must save the snapshots
/// before it kills llama-server.
pub fn ends_instance(control: u32) -> bool {
    control == SERVICE_CONTROL_STOP || control == SERVICE_CONTROL_PRESHUTDOWN
}

/// The `dwControlsAccepted` of the manager's own service: a running one
/// accepts the Stop and nothing else. The Preshutdown is the instances'
/// save path only ([`controls_accepted`]): a manager service that takes it
/// is stopped at a reboot, before or while the instances write their
/// snapshots. A service that is not running accepts nothing.
pub fn manager_controls_accepted(running: bool) -> u32 {
    if running {
        SERVICE_ACCEPT_STOP
    } else {
        0
    }
}

/// Whether control `control` ends the manager's own run: the Stop only, not
/// the Preshutdown that ends an instance ([`ends_instance`]).
pub fn ends_manager(control: u32) -> bool {
    control == SERVICE_CONTROL_STOP
}

/// The `dwWaitHint` announced while the save runs: the SCM may expect a
/// new checkpoint within every hint announced ([`stop_checkpoint`]).
pub const STOP_WAIT_HINT: std::time::Duration = std::time::Duration::from_secs(10);

/// The moment of a new checkpoint while the save runs: well inside the
/// announced hint ([`STOP_WAIT_HINT`]), so progress lands in time.
pub const STOP_TICK: std::time::Duration = std::time::Duration::from_secs(2);

/// The `dwCheckPoint` at tick `tick`: it must strictly grow, a value that
/// stands still reads as a service that stopped making progress.
pub fn stop_checkpoint(tick: u32) -> u32 {
    tick.saturating_add(1)
}

/// The preshutdown timeout (`SERVICE_CONFIG_PRESHUTDOWN_INFO`) of the
/// instance services: above the save's one budget
/// (`pai_core::slot_save::SAVE_BUDGET`), so llama-server keeps time to
/// exit after a save that runs to the end of its budget.
pub const PRESHUTDOWN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);

/// The preshutdown timeout of a Strata service: the largest `ShutdownTimeout` and the server's
/// own steps after the drain.
pub const STRATA_PRESHUTDOWN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(360);

/// The longest a Strata stop waits for its server: under the restart's wait and the preshutdown
/// timeout ([`STRATA_PRESHUTDOWN_TIMEOUT`]), so the kill lands before either gives up.
pub const STRATA_STOP_DEADLINE_MAX: std::time::Duration =
    std::time::Duration::from_secs(STRATA_PRESHUTDOWN_TIMEOUT.as_secs() - 15);

/// How long a restart's delayed start waits for the service to stop before
/// starting it again: the stop saves the snapshots first, so this must
/// outlast the save's one budget (`pai_core::slot_save::SAVE_BUDGET`) and
/// never be shorter than the preshutdown timeout ([`PRESHUTDOWN_TIMEOUT`])
/// that bounds the same save on the reboot path (ARCHITECTURE.md, "Budget").
pub const RESTART_STOP_WAIT: std::time::Duration = std::time::Duration::from_secs(300);

/// The record a restart's delayed start hands to the log of who acted when
/// the start fails: the action, the instance and the failure, every name
/// written with Rust's `{:?}` quoting, so nothing a name carries can forge
/// a second record. The manager's own records of who acted
/// (`manager/service.rs`) are the same shape, without caller and principal:
/// the delayed thread carries no request. Its own action name,
/// `restart_start`: the manager has already recorded the `restart` call it
/// answered, so a delayed start that fails must not read as a second
/// restart of the same instance.
pub fn restart_failure_line(id: &str, detail: &str) -> String {
    format!(r#"action="restart_start" target={id:?} outcome={detail:?}"#)
}

/// The restarts asked of the SCM, per instance, so a stop of an instance is
/// not undone by a restart of it that is still waiting to start it again.
/// One generation per instance: [`RestartGate::begin`] opens a restart,
/// [`RestartGate::cancel`] (a stop) makes every restart of that instance
/// stale, and the delayed start of a restart calls
/// [`RestartGate::is_current`] with the generation it was given, before it
/// starts the service. A restart is pending from its begin until
/// [`RestartGate::finish`] or a cancel. Held as an `Arc` by the SCM glue, so the manager's
/// calls and the thread of a delayed start ask the same generations.
#[derive(Default)]
pub struct RestartGate {
    /// The generation of each id, and whether its restart is pending.
    generations: std::sync::Mutex<std::collections::HashMap<String, (u64, bool)>>,
}

impl RestartGate {
    /// A restart of instance `id` begins: the id's generation goes up, and
    /// the new one is returned for the delayed start to ask about later.
    pub fn begin(&self, id: &str) -> u64 {
        self.bump(id, true)
    }

    /// Instance `id` was stopped: its generation goes up, so every restart
    /// of it that is still waiting is no longer current.
    pub fn cancel(&self, id: &str) {
        self.bump(id, false);
    }

    /// Whether `generation` is still the current generation of instance
    /// `id`: only a current restart may start the service again. An id with
    /// no generation was never restarted, so nothing is current for it.
    pub fn is_current(&self, id: &str, generation: u64) -> bool {
        self.generations()
            .get(id)
            .is_some_and(|(current, _)| *current == generation)
    }

    /// The delayed start of restart `generation` is over: its start was
    /// asked, or it never will be. A newer restart's wait goes on.
    pub fn finish(&self, id: &str, generation: u64) {
        if let Some((current, pending)) = self.generations().get_mut(id) {
            if *current == generation {
                *pending = false;
            }
        }
    }

    /// Whether a restart of `id` is between its stop and its start.
    pub fn is_pending(&self, id: &str) -> bool {
        self.generations()
            .get(id)
            .is_some_and(|(_, pending)| *pending)
    }

    /// The id's generation, one higher than it was.
    fn bump(&self, id: &str, pending: bool) -> u64 {
        let mut generations = self.generations();
        let next = generations.get(id).map_or(0, |(current, _)| *current) + 1;
        generations.insert(id.to_string(), (next, pending));
        next
    }

    /// The generations. A panic that poisoned the lock is taken over: the
    /// map holds plain values and keeps no invariant to break, and a gate that
    /// refuses to answer would leave a restart hanging on a stop that is
    /// already over.
    fn generations(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, (u64, bool)>> {
        self.generations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The snapshot target of the arguments `run-instance` spawned
/// llama-server with (`Command::get_args`): the port and the folder of
/// the running engine, through `pai_core::slot_save::slot_target`. The
/// read is lossy: an `OsString` may hold bytes that are not UTF-8, and
/// the replacement character stands for them.
pub fn instance_save_target(
    args: &[std::ffi::OsString],
) -> Option<(pai_core::http::Endpoint, PathBuf)> {
    let args: Vec<String> = args
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    pai_core::slot_save::slot_target(&args)
}

/// An SCM failure of instance `id`'s service as the core's error: the
/// service name, the Win32 error's name and its code. Protocol data, not
/// user text.
pub fn scm_error(id: &str, code: u32) -> ServiceError {
    engine_scm_error(Engine::LlamaCpp, id, code)
}

/// [`scm_error`] for the service of `engine`.
pub fn engine_scm_error(engine: Engine, id: &str, code: u32) -> ServiceError {
    ServiceError(format!(
        "{}{id}: {}",
        engine.windows_service_prefix(),
        win32_error(code)
    ))
}

/// A failure of the SCM itself (opening it, listing its services), tied to
/// no instance: the Win32 error as `scm_error` names it.
pub fn scm_wide_error(code: u32) -> ServiceError {
    ServiceError(format!("service control manager: {}", win32_error(code)))
}

/// The Win32 error `code` by its name and code, or its bare code.
fn win32_error(code: u32) -> String {
    let name = match code {
        5 => "ERROR_ACCESS_DENIED",
        1053 => "ERROR_SERVICE_REQUEST_TIMEOUT",
        1058 => "ERROR_SERVICE_DISABLED",
        ERROR_SERVICE_DOES_NOT_EXIST => "ERROR_SERVICE_DOES_NOT_EXIST",
        1064 => "ERROR_EXCEPTION_IN_SERVICE",
        1069 => "ERROR_SERVICE_LOGON_FAILED",
        1072 => "ERROR_SERVICE_MARKED_FOR_DELETE",
        _ => return format!("Win32 error {code}"),
    };
    format!("{name} ({code})")
}

/// What `scm::ScmService::sync` could not do: the SCM itself, or one
/// instance's service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncFailure {
    Scm(ServiceError),
    Instance(String, ServiceError),
}

/// `StartService` failed with `code`: already running is a success.
pub fn start_failure(id: &str, code: u32) -> Result<(), ServiceError> {
    match code {
        ERROR_SERVICE_ALREADY_RUNNING => Ok(()),
        _ => Err(scm_error(id, code)),
    }
}

/// `ControlService(STOP)` or opening the service failed with `code`: not
/// running, or no service at all, is a success.
pub fn stop_failure(id: &str, code: u32) -> Result<(), ServiceError> {
    match code {
        ERROR_SERVICE_NOT_ACTIVE | ERROR_SERVICE_DOES_NOT_EXIST => Ok(()),
        _ => Err(scm_error(id, code)),
    }
}

/// Opening or querying the service failed with `code`: no service reads as
/// inactive, as a unit systemd has not loaded.
pub fn status_failure(id: &str, code: u32) -> Result<UnitState, ServiceError> {
    match code {
        ERROR_SERVICE_DOES_NOT_EXIST => Ok(UnitState::Inactive),
        _ => Err(scm_error(id, code)),
    }
}

/// The start type (`dwStartType`) that makes an instance's service start
/// when the system starts, or not.
pub fn boot_start_type(enabled: bool) -> u32 {
    if enabled {
        SERVICE_AUTO_START
    } else {
        SERVICE_DEMAND_START
    }
}

/// The record of the instance services that started with the system when
/// `uninstall-services` deleted them (a repair or an upgrade of the framework,
/// whose new manager creates them again): the start type is nowhere else, so
/// without it every update would switch the start at boot off. In the engine's
/// `config\`, which users cannot write.
pub fn boot_record() -> PathBuf {
    pai_core::paths::engine_config_dir().join("instances.boot")
}

fn boot_recorded(record: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(record).unwrap_or_default();
    text.lines().map(str::to_string).collect()
}

/// Write the names `kept` as the record; none takes the file away.
fn write_boot(record: &Path, kept: &[String]) -> std::io::Result<()> {
    if kept.is_empty() {
        return std::fs::remove_file(record);
    }
    std::fs::write(record, kept.join("\n"))
}

/// Record whether each service of `instances` starts with the system, as
/// `enabled` answers. One that does not answer keeps what the record said of
/// it, and so does one not in `instances`: a second removal, with the services
/// gone, forgets nothing. Every failure is in the answer.
pub fn remember_boot(
    record: &Path,
    instances: &[(Engine, String)],
    mut enabled: impl FnMut(Engine, &str) -> Result<bool, ServiceError>,
) -> Result<(), Vec<ServiceError>> {
    let before = boot_recorded(record);
    let mut kept = before.clone();
    let mut failures = Vec::new();
    for (engine, id) in instances {
        let Some(name) = service_name(*engine, id) else {
            continue;
        };
        match enabled(*engine, id) {
            Ok(true) if !kept.contains(&name) => kept.push(name),
            Ok(true) => {}
            Ok(false) => kept.retain(|other| *other != name),
            Err(e) => failures.push(e),
        }
    }
    if kept != before {
        if let Err(e) = write_boot(record, &kept) {
            failures.push(ServiceError(e.to_string()));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures)
    }
}

/// [`remember_boot`] of `uninstall-services`, which runs as SYSTEM: only on an engine's `root`
/// the manager's start would accept, None where the machine's roots are not looked at. On a
/// refused one the record is left alone and the reason is the answer; a missing one holds no
/// record and is not made.
pub fn remember_boot_on(
    root: Option<&MachineRoot>,
    read: &mut dyn FnMut(&Path) -> std::io::Result<MachineFolder>,
    record: &Path,
    instances: &[(Engine, String)],
    enabled: impl FnMut(Engine, &str) -> Result<bool, ServiceError>,
) -> Result<(), Vec<ServiceError>> {
    if let Some(root) = root {
        let found = read(&root.root);
        if folder_missing(&found) {
            return Ok(());
        }
        judge_machine_root(root, found, read).map_err(|reason| vec![ServiceError(reason)])?;
    }
    remember_boot(record, instances, enabled)
}

/// Whether the service `name` is recorded: it is created automatic.
pub fn boot_remembered(record: &Path, name: &str) -> bool {
    boot_recorded(record).iter().any(|kept| kept == name)
}

/// Take `name` off the record, once its service is back: a later change of its
/// start at boot is not undone by an old record.
pub fn forget_boot(record: &Path, name: &str) -> std::io::Result<()> {
    let mut kept = boot_recorded(record);
    let before = kept.len();
    kept.retain(|other| other != name);
    if kept.len() == before {
        return Ok(());
    }
    write_boot(record, &kept)
}

/// Whether a service of start type `start_type` starts when the system
/// starts.
pub fn boot_enabled_of(start_type: u32) -> bool {
    start_type == SERVICE_AUTO_START
}

/// The SCM changes that match the services to the instances on disk.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServicePlan {
    /// Instances with no service: create it.
    pub create: Vec<String>,
    /// Instances with a service: apply the spec again (the install
    /// directory may have moved).
    pub keep: Vec<String>,
    /// Services of ours with no instance: stop and delete them.
    pub delete: Vec<String>,
}

/// The plan for `instances` (ids on disk) against `services` (every SCM
/// service name); services that are not ours are left alone.
pub fn service_plan(engine: Engine, instances: &[String], services: &[String]) -> ServicePlan {
    let ours: Vec<String> = services
        .iter()
        .filter_map(|s| instance_of_service(engine, s))
        .collect();
    let mut plan = ServicePlan::default();
    for id in instances {
        if !pai_core::paths::valid_instance_id(id) {
            continue;
        }
        if ours.contains(id) {
            plan.keep.push(id.clone());
        } else {
            plan.create.push(id.clone());
        }
    }
    for id in ours {
        if !instances.contains(&id) && !plan.delete.contains(&id) {
            plan.delete.push(id);
        }
    }
    plan
}

/// Where the previous run's log of `log` is kept (`<stem>.previous.log`).
pub fn previous_log(log: &Path) -> PathBuf {
    let stem = log.file_stem().unwrap_or_default().to_string_lossy();
    log.with_file_name(format!("{stem}.previous.log"))
}

/// Open `log` for a new run of the instance: its directory created, a
/// non-empty log of the run before moved to [`previous_log`] (replacing
/// the older one), then an empty file. A failure leaves both files as they
/// were.
pub fn open_instance_log(log: &Path) -> std::io::Result<std::fs::File> {
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if std::fs::metadata(log).is_ok_and(|m| m.len() > 0) {
        std::fs::rename(log, previous_log(log))?;
    }
    std::fs::File::create(log)
}

// The launch and stop of a Strata instance (ARCHITECTURE.md, "Strata on Windows", decisions 4 and 6).

/// How long a restart's delayed start waits for the service of `engine` to stop.
pub fn restart_stop_wait(engine: Engine) -> std::time::Duration {
    match engine {
        Engine::LlamaCpp => RESTART_STOP_WAIT,
        Engine::Strata => STRATA_PRESHUTDOWN_TIMEOUT,
    }
}

/// The command of a Strata instance's server, from its rendered launch: standard input is the pipe
/// that owns it, and `--owner-fd` needs a key, new at each launch and in the environment alone.
pub fn strata_command(
    launch: &pai_core::strata_cfg::WindowsLaunch,
) -> std::io::Result<std::process::Command> {
    let key = os_key_random()().ok_or_else(|| std::io::Error::from(std::io::ErrorKind::Other))?;
    let key: String = key.iter().map(|b| format!("{b:02x}")).collect();
    let mut cmd = std::process::Command::new(&launch.program);
    cmd.args(&launch.args)
        .current_dir(&launch.cwd)
        .stdin(std::process::Stdio::piped());
    for (name, value) in &launch.env {
        cmd.env(name, value);
    }
    for name in &launch.env_remove {
        cmd.env_remove(name);
    }
    cmd.env("STRATA_OWNER_ATTEST_KEY", key);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    Ok(cmd)
}

/// The server process a Strata service holds by the pipe on its standard input.
pub trait StrataChild {
    /// Closes the pipe: the server drains and ends.
    fn close_pipe(&mut self);
    /// Waits up to `pause` for the child: its exit code once it ended.
    fn wait(&mut self, pause: std::time::Duration) -> Option<Option<i32>>;
    /// Ends the child, reaps it and answers its exit code.
    fn kill(&mut self) -> Option<i32>;
}

impl StrataChild for std::process::Child {
    fn close_pipe(&mut self) {
        drop(self.stdin.take());
    }

    fn wait(&mut self, pause: std::time::Duration) -> Option<Option<i32>> {
        let until = std::time::Instant::now() + pause;
        loop {
            if let Ok(Some(exit)) = self.try_wait() {
                return Some(exit.code());
            }
            let left = until.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return None;
            }
            std::thread::sleep(left.min(std::time::Duration::from_millis(50)));
        }
    }

    fn kill(&mut self) -> Option<i32> {
        // The server's job object ends its engine; `/t` ends whatever else it started.
        // By its absolute path: the service must never run a `taskkill` the search path finds.
        #[cfg(windows)]
        if let Some(root) = std::env::var_os("SystemRoot") {
            let taskkill = PathBuf::from(root).join("System32").join("taskkill.exe");
            let pid = self.id().to_string();
            let _ = pai_core::proc::run_hidden(&taskkill, ["/f", "/t", "/pid", &pid]);
        }
        let _ = std::process::Child::kill(self);
        std::process::Child::wait(self)
            .ok()
            .and_then(|exit| exit.code())
    }
}

/// How long the stop waits for the server before ending it: the drain, then the server's own steps,
/// up to [`STRATA_STOP_DEADLINE_MAX`].
pub fn strata_stop_deadline(shutdown_timeout: Option<i32>) -> std::time::Duration {
    let drain = shutdown_timeout.unwrap_or(pai_core::strata_cfg::DEFAULT_SHUTDOWN_TIMEOUT);
    std::time::Duration::from_secs(u64::from(drain.max(0).unsigned_abs()) + 60)
        .min(STRATA_STOP_DEADLINE_MAX)
}

/// Stops the server: the pipe closed, then waited for up to `deadline` with a checkpoint for each
/// wait, ended past it. Answers its exit code.
pub fn strata_stop(
    child: &mut dyn StrataChild,
    deadline: std::time::Duration,
    checkpoint: &mut dyn FnMut(u32),
) -> Option<i32> {
    child.close_pipe();
    let mut waited = std::time::Duration::ZERO;
    let mut tick = 0u32;
    while waited < deadline {
        let pause = STOP_TICK.min(deadline - waited);
        checkpoint(stop_checkpoint(tick));
        if let Some(code) = child.wait(pause) {
            return code;
        }
        waited += pause;
        tick += 1;
    }
    child.kill()
}

/// The longest piece of a line [`copy_stamped`] holds before writing it.
const STAMPED_PIECE: usize = 32 * 1024;

/// Copies an engine's output to its log, each line after the stamp of the moment
/// its end was read (`ARCHITECTURE.md`, "The observer on Windows", (5b)); a
/// longer line than [`STAMPED_PIECE`] is written in pieces, each a line. A line
/// that cannot be written is dropped and the reading goes on, to the end: a
/// closed pipe would make the engine's prints fail.
pub fn copy_stamped(
    from: &mut dyn std::io::Read,
    to: &mut dyn std::io::Write,
    now: &mut dyn FnMut() -> u64,
) {
    let mut write = |line: &mut Vec<u8>| {
        let stamp = pai_core::file_log::stamp_text(now()).unwrap_or_default();
        let mut stamped = format!("{stamp} ").into_bytes();
        stamped.append(line);
        stamped.push(b'\n');
        let _ = to.write_all(&stamped);
    };
    let mut buffer = [0; 4096];
    let mut line = Vec::new();
    loop {
        let read = match from.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        for &byte in &buffer[..read] {
            if byte == b'\n' {
                write(&mut line);
                continue;
            }
            if line.len() == STAMPED_PIECE {
                write(&mut line);
            }
            line.push(byte);
        }
    }
    if !line.is_empty() {
        write(&mut line);
    }
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
