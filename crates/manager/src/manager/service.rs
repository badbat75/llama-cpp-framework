//! The OS-neutral core of `pai-manager` (running llama-server as a service):
//! the instances, their config files in `paths::engine_config_dir()` and
//! their services, behind two seams. [`ServiceControl`] starts, stops and
//! reports the unit of an instance (systemd's D-Bus API on
//! `llama.cpp@<id>.service` on Linux, the SCM on Windows once written);
//! [`Authority`] decides whether a caller may do an action (polkit `CheckAuthorization`
//! with the caller's bus name as subject on Linux). Reads, the instance list
//! and status need no authorization; everything that changes something does,
//! and a refused caller changes nothing. A guarded call may name a
//! [`Principal`] a trusted caller vouches for (the bff's signed-in user): the
//! manager checks the caller, the name and that account's membership of `pai`
//! itself, and runs the action without asking polkit, whose subject is the
//! caller and not the user.

use super::gateway::{engine_version, named_models, served_profiles, serves_text, ServedProfiles};
use crate::server_cfg::ServerConfig;
use pai_core::checks::FETCH_KEYS;
use pai_core::engine::Engine;
// The apply's digest (`pair_digest`): SHA-256 over the instance's rendered pair.
use sha2::{Digest as _, Sha256};
use std::net::IpAddr;

/// The render pass of a write, as the write sees it: the instances whose pair
/// the fit check refused, each with that check's keyed refusal, in id order. An
/// IO failure of a write is the write's own `Err` (`Manager::render_pass`).
type RenderPass = Result<Vec<(String, pai_core::checks::Refusal)>, ManagerError>;

/// A guarded action, one polkit action id each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Start, stop or restart an instance; read an instance file (it can
    /// hold a secret, `OpencodeApiKey`).
    Control,
    /// Write a config file.
    Configure,
    /// Write a model profile or an instance profile's model entries
    /// (ARCHITECTURE.md "Unattended clients").
    Tune,
}

impl Action {
    /// The polkit action id (agreed with the user).
    pub fn id(self) -> &'static str {
        match self {
            Action::Control => "org.privateai.manager.control",
            Action::Configure => "org.privateai.manager.configure",
            Action::Tune => "org.privateai.manager.tune",
        }
    }
}

/// Who asks: the caller's unique bus name on Linux (`:1.42`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller(pub String);

/// A user name a trusted caller vouches for: the signed-in user a guarded
/// call acts for. Never folded into [`Caller`], which stays the transport's
/// identity; the manager checks the name and the account behind it itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Principal(pub String);

/// The longest principal name the manager accepts: the bound of the caller
/// that vouches for one, the bff's own `MAX_USER_BYTES`
/// (`crates/bff/src/session.rs`).
const MAX_PRINCIPAL_BYTES: usize = 256;

/// Who asks for a guarded call: the transport's identity, and the principal
/// the caller vouches for. `principal` None is the caller's own call, exactly
/// as a desktop client makes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requester {
    pub caller: Caller,
    pub principal: Option<Principal>,
}

/// What a guarded core method takes: a [`Requester`], or a bare [`Caller`]
/// for a call with no principal. The transport faces send `&Requester`
/// (`Requester { caller, principal: None }` for the caller's own call); the
/// [`Caller`] bound is a request with no principal to send.
pub trait AsRequester {
    fn as_requester(&self) -> Requester;
}

impl AsRequester for Caller {
    fn as_requester(&self) -> Requester {
        Requester {
            caller: self.clone(),
            principal: None,
        }
    }
}

impl AsRequester for Requester {
    fn as_requester(&self) -> Requester {
        self.clone()
    }
}

/// Whether a caller may do an action. A failure of the check itself
/// (polkit unreachable) answers false.
pub trait Authority {
    fn is_authorized(&self, caller: &Caller, action: Action) -> bool;
    /// The same question asked without any interaction: one that would need
    /// a prompt (a polkit challenge) answers false.
    fn is_authorized_quietly(&self, caller: &Caller, action: Action) -> bool;
    /// Whether `caller` is the bff's own account (`private-ai-bff`), the
    /// only one [`Manager::authenticate`] answers. A failed lookup is false.
    fn is_bff(&self, caller: &Caller) -> bool;
    /// GW2b2: whether `caller` is the gateway's own account (`private-ai-gateway`),
    /// the only one `GatewayConfig` answers. A failed lookup is false.
    fn is_gateway(&self, caller: &Caller) -> bool;
    /// The account name a key made by `caller` records as its creator: the
    /// user name of its uid on Linux, the account of its SID on Windows
    /// (`DOMAIN\name`, or the name alone). `None` when it does not resolve, and
    /// the create is refused.
    fn account_name(&self, caller: &Caller) -> Option<String>;
}

/// A failure of the password check itself (PAM or `LogonUser` unusable), its
/// own message, which never holds the password. A wrong password or an
/// unknown user is no failure: `Ok(false)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordError(pub String);

/// The OS accounts: checks a user's password (PAM service `private-ai` on
/// Linux, `LogonUser` on Windows) and whether the user is an administrator.
/// A seam, so tests check no real password.
pub trait PasswordChecker {
    /// Whether `password` is `user`'s; an unknown user is `Ok(false)`.
    fn check(&self, user: &str, password: &str) -> Result<bool, PasswordError>;
    /// Whether `user` may configure: a member of the group `pai`, which the
    /// packages create (Linux: [`in_pai_group`] over the user's group names;
    /// Windows: the local group `pai`, looked up by name since its SID
    /// differs per machine).
    fn is_member(&self, user: &str) -> bool;
}

/// Whether a user in `groups` (their group names) may configure on Linux:
/// a member of `pai`.
pub fn in_pai_group(groups: &[String]) -> bool {
    groups.iter().any(|g| g == PAI_GROUP)
}

/// The group whose members may configure, on Linux and Windows.
pub(crate) const PAI_GROUP: &str = "pai";

/// The system's accounts: PAM and the user's groups on Linux
/// (`accounts.rs`), `LogonUserW` and the local groups on Windows
/// (`windows/logon.rs`). Checked in a real run, never by tests.
pub struct SystemPasswords;

impl PasswordChecker for SystemPasswords {
    #[cfg(target_os = "linux")]
    fn check(&self, user: &str, password: &str) -> Result<bool, PasswordError> {
        super::accounts::check_password(user, password)
    }
    #[cfg(target_os = "linux")]
    fn is_member(&self, user: &str) -> bool {
        in_pai_group(&super::accounts::group_names(user))
    }

    #[cfg(windows)]
    fn check(&self, user: &str, password: &str) -> Result<bool, PasswordError> {
        super::windows::logon::check_password(user, password)
    }
    #[cfg(windows)]
    fn is_member(&self, user: &str) -> bool {
        super::windows::logon::in_local_group(user, PAI_GROUP)
    }

    /// No sign-in where the manager does not run (macOS).
    #[cfg(not(any(target_os = "linux", windows)))]
    fn check(&self, _user: &str, _password: &str) -> Result<bool, PasswordError> {
        Err(PasswordError("no password check on this OS".to_string()))
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    fn is_member(&self, _user: &str) -> bool {
        false
    }
}

/// The state of an instance's unit, systemd's `ActiveState` names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitState {
    Active,
    Inactive,
    Failed,
    Activating,
    Deactivating,
}

/// NS2: the framework's own units, a closed list: no unit name comes from a caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Component {
    Bff,
    Gateway,
}

/// NS2: the seam over the framework's own units. `state` is `None` for a unit
/// the service manager does not have (`not-found`).
pub trait ComponentControl {
    fn restart(&self, component: Component) -> Result<(), ServiceError>;
    fn try_restart(&self, component: Component) -> Result<(), ServiceError>;
    fn state(&self, component: Component) -> Result<Option<UnitState>, ServiceError>;
    fn enabled(&self, component: Component) -> Result<bool, ServiceError>;
    fn set_enabled(&self, component: Component, on: bool) -> Result<(), ServiceError>;
    /// NS7a: the steps `set_gateway_enabled` runs, one seam call each (the
    /// manager's `reload` is not per component). The default answers "not
    /// implemented"; each service manager overrides the steps it can.
    fn reset_failed(&self, _: Component) -> Result<(), ServiceError> {
        Err(ServiceError("not implemented".into()))
    }
    fn enable(&self, _: Component) -> Result<(), ServiceError> {
        Err(ServiceError("not implemented".into()))
    }
    fn disable(&self, _: Component) -> Result<(), ServiceError> {
        Err(ServiceError("not implemented".into()))
    }
    fn start(&self, _: Component) -> Result<(), ServiceError> {
        Err(ServiceError("not implemented".into()))
    }
    fn stop(&self, _: Component) -> Result<(), ServiceError> {
        Err(ServiceError("not implemented".into()))
    }
    fn reload(&self) -> Result<(), ServiceError> {
        Err(ServiceError("not implemented".into()))
    }
}

/// The default component control until a service manager's own control is wired
/// (`Manager::new`'s default): the restarts and the enable refuse with "no
/// components", and the gateway's unit reads as present and inactive (NS7b), so an
/// unwired manager switches the gateway with no unit call.
pub struct NoComponents;

impl ComponentControl for NoComponents {
    fn restart(&self, _: Component) -> Result<(), ServiceError> {
        Err(ServiceError("no components".into()))
    }
    fn try_restart(&self, _: Component) -> Result<(), ServiceError> {
        Err(ServiceError("no components".into()))
    }
    /// NS7b: the unwired seam answers the gateway's unit as present and
    /// inactive, and its steps do nothing: a manager whose service manager's
    /// control is not wired (`Manager::new`'s default, what the transport
    /// contract tests build) switches the gateway with no unit call, and the
    /// switch answers ok. Every wired seam overrides every method.
    fn state(&self, _: Component) -> Result<Option<UnitState>, ServiceError> {
        Ok(Some(UnitState::Inactive))
    }
    fn enabled(&self, _: Component) -> Result<bool, ServiceError> {
        Ok(false)
    }
    fn set_enabled(&self, _: Component, _: bool) -> Result<(), ServiceError> {
        Err(ServiceError("no components".into()))
    }
    fn reset_failed(&self, _: Component) -> Result<(), ServiceError> {
        Ok(())
    }
    fn enable(&self, _: Component) -> Result<(), ServiceError> {
        Ok(())
    }
    fn disable(&self, _: Component) -> Result<(), ServiceError> {
        Ok(())
    }
    fn start(&self, _: Component) -> Result<(), ServiceError> {
        Ok(())
    }
    fn stop(&self, _: Component) -> Result<(), ServiceError> {
        Ok(())
    }
    fn reload(&self) -> Result<(), ServiceError> {
        Ok(())
    }
}

/// A failure of the service manager, its own message (systemd's D-Bus error
/// or, once written, the SCM's), not shown as user text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceError(pub String);

/// The service manager, an instance addressed by its id.
pub trait ServiceControl {
    fn start(&self, engine: Engine, id: &str) -> Result<(), ServiceError>;
    fn stop(&self, engine: Engine, id: &str) -> Result<(), ServiceError>;
    fn restart(&self, engine: Engine, id: &str) -> Result<(), ServiceError>;
    fn status(&self, engine: Engine, id: &str) -> Result<UnitState, ServiceError>;
    /// Whether the instance's unit starts when the system starts.
    fn boot_enabled(&self, engine: Engine, id: &str) -> Result<bool, ServiceError>;
    /// Make the instance's unit start when the system starts, or not.
    fn set_boot_enabled(&self, engine: Engine, id: &str, enabled: bool)
        -> Result<(), ServiceError>;
    /// Take the instance's unit away: the `wants/` link and the unit itself, so
    /// a later instance of the same id starts clean. An id with no unit is
    /// success (the step is idempotent, the record of the instances is written
    /// after it).
    fn remove(&self, _engine: Engine, _id: &str) -> Result<(), ServiceError> {
        Err(ServiceError("this service manager has no Remove".into()))
    }
    /// KF2: open the instance's state folder `state` to whoever is about to
    /// delete it, after its unit is gone.
    fn open_state(
        &self,
        _engine: Engine,
        _id: &str,
        _state: &std::path::Path,
    ) -> Result<(), ServiceError> {
        Ok(())
    }
    /// BLs3: the reason of the instance's failed run, `None` for a unit that
    /// is not failed. [`SystemdService`] (Linux) reads it from the unit and
    /// its journal; a service manager that cannot answer yet refuses.
    fn failure(
        &self,
        _engine: Engine,
        _id: &str,
    ) -> Result<Option<pai_core::unit_failure::FailureReason>, ServiceError> {
        Err(ServiceError(
            "this service manager has no failure read".into(),
        ))
    }
    /// The `InvocationID` of the unit's last run, so the reason of one run is
    /// read once. `None`: not known, nothing is cached.
    fn invocation(&self, _engine: Engine, _id: &str) -> Result<Option<String>, ServiceError> {
        Ok(None)
    }
}

/// Why the manager refused or failed an operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerError {
    /// The caller is not allowed this action; nothing was done.
    NotAuthorized,
    /// Not a valid instance id (`paths::valid_instance_id`).
    InvalidId,
    /// A valid id that is not a section of the record (`instances.ini`).
    NoInstance,
    /// Not one of the files the manager reads and writes ([`config_file`]).
    BadFileName,
    /// This host and port collide with the instance of this id.
    AddressInUse(String),
    /// The engine has no server profile of this name, so no
    /// `server@<name>.ini` to point an instance at.
    NoServerProfile(String),
    /// The pool has no instance profile of this name (`ARCHITECTURE.md`
    /// "Instance profiles").
    NoInstanceProfile(String),
    /// The server profile of this name is the one the instance of this id runs.
    ServerProfileInUse(String, String),
    /// A server profile with this name is already there: a create writes over
    /// nothing.
    ServerProfileExists(String),
    /// An instance profile with this name is already there: a create writes
    /// over nothing (`ARCHITECTURE.md` "Instance profiles").
    InstanceProfileExists(String),
    /// The instance profile of this name is the one the instance of this id
    /// runs.
    InstanceProfileInUse(String, String),
    /// This host name of the file being written does not resolve.
    UnresolvableHost(String),
    /// The service manager failed.
    Service(ServiceError),
    /// Reading or writing the file failed.
    Io(std::io::ErrorKind),
    /// The contents fail a check of `pai_core::checks`; nothing was written.
    Invalid(pai_core::checks::Refusal),
    /// A compare-and-swap write found the file no longer holding the text it
    /// was given to expect, or not there at all; nothing was written.
    Changed,
}

/// The error name and message `e` replies with, on every transport
/// (`org.privateai.Manager1.Error.<Kind>`). The message is protocol data, not
/// user text: the detail when the error has one (an instance id, a host, the
/// service manager's own message, the I/O error kind, a refusal's key and
/// values), else the kind's own name. The client shows its own text.
pub fn error_reply(e: &ManagerError) -> (String, String) {
    let kind = error_kind(e);
    let message = match e {
        ManagerError::AddressInUse(id) => id.clone(),
        ManagerError::NoServerProfile(name)
        | ManagerError::NoInstanceProfile(name)
        | ManagerError::ServerProfileExists(name)
        | ManagerError::InstanceProfileExists(name)
        | ManagerError::UnresolvableHost(name) => name.clone(),
        // The profile and the instance, split by the client at the separator
        // `Refusal::encode` uses.
        ManagerError::ServerProfileInUse(name, id)
        | ManagerError::InstanceProfileInUse(name, id) => {
            format!("{name}\u{1f}{id}")
        }
        ManagerError::Service(e) => e.0.clone(),
        ManagerError::Io(io) => io.to_string(),
        // `Refusal::encode`'s string: the client decodes it.
        ManagerError::Invalid(refusal) => refusal.encode(),
        ManagerError::NotAuthorized
        | ManagerError::InvalidId
        | ManagerError::NoInstance
        | ManagerError::BadFileName
        | ManagerError::Changed => kind.to_string(),
    };
    (format!("org.privateai.Manager1.Error.{kind}"), message)
}

/// The error's own kind name, the same word `error_reply` puts in the
/// transport's error name, and the one an action record writes (quoted) for a
/// failed guarded call.
fn error_kind(e: &ManagerError) -> &'static str {
    match e {
        ManagerError::NotAuthorized => "NotAuthorized",
        ManagerError::InvalidId => "InvalidId",
        ManagerError::NoInstance => "NoInstance",
        ManagerError::BadFileName => "BadFileName",
        ManagerError::AddressInUse(_) => "AddressInUse",
        ManagerError::NoServerProfile(_) => "NoServerProfile",
        ManagerError::NoInstanceProfile(_) => "NoInstanceProfile",
        ManagerError::ServerProfileInUse(_, _) => "ServerProfileInUse",
        ManagerError::ServerProfileExists(_) => "ServerProfileExists",
        ManagerError::InstanceProfileExists(_) => "InstanceProfileExists",
        ManagerError::InstanceProfileInUse(_, _) => "InstanceProfileInUse",
        ManagerError::UnresolvableHost(_) => "UnresolvableHost",
        ManagerError::Service(_) => "Service",
        ManagerError::Io(_) => "Io",
        ManagerError::Invalid(_) => "Invalid",
        ManagerError::Changed => "Changed",
    }
}

/// The record line of one call, rendered for [`ActionLog::record`]: the
/// `action` (the method's own name, or for a scheduled restart its own name),
/// the `target` (the instance id, file name or service name), the caller, the
/// principal (a bare `-` when absent), the account name the caller resolves to
/// (a bare `-` when it does not resolve) and `answer`'s outcome: `ok` when it
/// ran, `refused` for [`ManagerError::NotAuthorized`], the error's own name for
/// any other failure. Each name is written with Rust's `{:?}` quoting, so a
/// caller, a principal or an account name carrying a quote, a newline or a NUL
/// forges no second record. Never a password, never file contents: a write names
/// only the file it wrote. Rendered by [`Manager::record_action`] and by the
/// thread a listen write schedules the restart on
/// ([`Manager::schedule_component_restart`]), which records after the call has
/// answered.
fn action_line<T>(
    action: &str,
    target: &str,
    who: Option<&Requester>,
    answer: &Result<T, ManagerError>,
    account: Option<&str>,
) -> String {
    let quoted = |name: Option<&str>| match name {
        Some(name) => format!("{name:?}"),
        None => "-".to_string(),
    };
    let outcome = match answer {
        Ok(_) => "ok".to_string(),
        Err(ManagerError::NotAuthorized) => "refused".to_string(),
        Err(e) => format!("{:?}", error_kind(e)),
    };
    let caller = quoted(who.map(|who| who.caller.0.as_str()));
    let principal = quoted(
        who.and_then(|who| who.principal.as_ref())
            .map(|principal| principal.0.as_str()),
    );
    let account = quoted(account);
    format!(
        "action={action:?} target={target:?} caller={caller} principal={principal} account={account} outcome={outcome}"
    )
}

/// The lowercase name `Status` answers for a unit state.
pub fn state_name(state: UnitState) -> &'static str {
    match state {
        UnitState::Active => "active",
        UnitState::Inactive => "inactive",
        UnitState::Failed => "failed",
        UnitState::Activating => "activating",
        UnitState::Deactivating => "deactivating",
    }
}

/// The log of who acted: the manager renders one record per guarded call
/// (start, stop, restart, read_file, write_file, set_boot_enabled), done or
/// refused, and hands the whole line to this seam. The record names the
/// action, the target (instance id or file name), the caller, the principal
/// (`-` when none) and the outcome, with every name written with Rust's
/// `{:?}` quoting, so nothing a name carries can forge a second record.
/// Never a password, never file contents. The format is literal text, not
/// a strings-file text: administrators and scripts read the records, like
/// the comments written into the served files.
pub trait ActionLog {
    /// Write one whole record line.
    fn record(&self, line: &str);
}

/// A shared sink is a log: the entry hands the same sink to the manager and
/// to the service glue (an `Arc`, so a thread can own a handle to it), and
/// both record through it.
impl<T: ActionLog + ?Sized> ActionLog for std::sync::Arc<T> {
    fn record(&self, line: &str) {
        (**self).record(line)
    }
}

/// The log [`Manager::new`] starts with: records nothing. The service entry
/// installs the OS's writer (stderr on Linux, the appended file on Windows)
/// with [`Manager::with_log`]; the SCM glue starts with it too
/// (`ScmService::new`), its writer set by `ScmService::with_log`.
pub struct NoActionLog;

impl ActionLog for NoActionLog {
    fn record(&self, _line: &str) {}
}

/// The sink of the notices a read writes when no other is given: each notice
/// goes to stderr as one line, as the manager's other notices do.
pub struct StderrNotes;

impl ActionLog for StderrNotes {
    fn record(&self, line: &str) {
        eprintln!("{line}");
    }
}

/// A file of the system config directory the manager serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigFile {
    /// `server@<profile>.ini`, the profile name valid.
    ServerProfile(String),
    /// `models.ini`.
    Models,
    /// `models.ini.disabled`.
    ModelsDisabled,
    /// `model-profiles.ini`, the record of the model profiles' neutral keys (NB5), in the
    /// framework's config folder.
    ModelProfiles,
}

/// The file `name` names, a bare file name; None for any other name (a
/// path, `server.ini`, `settings.ini`, an invalid instance id).
pub fn config_file(name: &str) -> Option<ConfigFile> {
    match name {
        "models.ini" => Some(ConfigFile::Models),
        "models.ini.disabled" => Some(ConfigFile::ModelsDisabled),
        MODEL_PROFILES_FILE => Some(ConfigFile::ModelProfiles),
        _ => {
            let id = name.strip_prefix("server@")?.strip_suffix(".ini")?;
            crate::paths::valid_instance_id(id).then(|| ConfigFile::ServerProfile(id.to_string()))
        }
    }
}

/// `assignments.ini`: which model profiles each instance is given. The model
/// data model retired it (`ARCHITECTURE.md`, "Instance profiles"): the entry
/// sections of an instance profile are the model list. A client reads it and
/// never writes it. The record migration removes it with
/// [`MODELS_DISABLED_FILE`], once the record is migrated and the migration
/// reports no failure.
pub const ASSIGNMENTS_FILE: &str = "assignments.ini";

/// `models.ini.disabled`: the switched-off model profiles. The model data model
/// retired it: a profile switched off sits in `models.ini` with no instance
/// profile naming it. A client reads it and never writes it. The record
/// migration removes it with [`ASSIGNMENTS_FILE`], once the record is migrated
/// and the migration reports no failure.
pub const MODELS_DISABLED_FILE: &str = "models.ini.disabled";

/// `instances.ini`: what an instance is, one section per instance with its
/// `InstanceProfile` and the `Hostname` and `Port` it listens on. The manager
/// owns it, so a client reads it and never writes it.
pub const INSTANCES_FILE: &str = "instances.ini";

/// `model-tags.ini`: the tags of the model profiles, one section per profile id
/// with its `Tags` key (`ARCHITECTURE.md`, "Tags on model profiles"). The
/// manager owns it, so a client reads it and never writes it; llama-server
/// never reads it.
pub const MODEL_TAGS_FILE: &str = "model-tags.ini";

/// `model-profiles.ini`: the record of the model profiles, in `system_config_dir` (NB3).
pub const MODEL_PROFILES_FILE: &str = "model-profiles.ini";

/// `instance-profiles.ini`: the pool of instance profiles, one `[<p>]` section
/// each naming the server profile it runs, and one `[<p>/<m>]` section per
/// model profile the profile is given (`ARCHITECTURE.md`, "Instance profiles",
/// the placement and memory amendment). The manager owns it, so a client reads
/// it and never writes it.
pub const INSTANCE_PROFILES_FILE: &str = "instance-profiles.ini";

/// The suffix of the backup of a file the model data model migration moved,
/// carrying the release that had it as it stood: `models.ini.2.99.0`.
const BACKUP_SUFFIX: &str = ".2.99.0";

/// The engine this manager serves, the one every instance and every server
/// profile names: the only value `CreateServerProfile` and `DeleteServerProfile`
/// accept.
const ENGINE: &str = Engine::LlamaCpp.name();

/// The most draws one create of the id source of production answers: the same
/// bound the bff puts on its session-id source, so a source that cannot answer
/// stops instead of running on. The bound is per create, not per manager: a
/// node holds its record's ids, not a count of the draws since the service
/// started, and one exhausted draw must not stop every later create.
const ID_DRAW_MAX: usize = 64;

/// The id source of production: 4 of the OS's random bytes per draw, as std
/// has no stable random source (pai-bff's session ids draw the same way). The
/// draw cap is the create's, not this closure's: [`generated_id`] asks for at
/// most [`ID_DRAW_MAX`] draws and is refused when the source is spent. A call
/// that gets no bytes answers `None`, the way a spent source does.
pub(crate) fn os_random() -> impl Fn() -> Option<[u8; 4]> + Send + Sync {
    move || {
        let mut bytes = [0u8; 4];
        getrandom::fill(&mut bytes).ok().map(|()| bytes)
    }
}

/// The 32 secret bytes of an API key from the OS source (`getrandom`, the one
/// the id source uses). A call that gets no bytes answers `None`.
pub(crate) fn os_key_random() -> impl Fn() -> Option<[u8; 32]> + Send + Sync {
    move || {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).ok().map(|()| bytes)
    }
}

/// The `models_max` of the pool checks: the `load-on-startup` count is judged
/// per instance, against that instance's own `ModelsMax` and its own render,
/// so the pool has no cap of its own.
const NO_MODELS_MAX: Option<i32> = Some(i32::MAX);

/// NS5a: how long a `web.listen` write waits before the web service is
/// restarted (ARCHITECTURE.md "NS5 as designed on what NS4 built"): the save
/// answers within milliseconds, the bff's graceful stop and the answer's
/// journey to the browser happen inside the grace, and the restart comes after
/// it. A test chooses its own with [`Manager::with_component_grace`].
const COMPONENT_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

/// The group an instance file belongs to on Unix: the instances run as it
/// (the sysusers.d entry of the Linux package), so they read their file
/// while other users do not.
pub const INSTANCE_GROUP: &str = "private-ai";

/// The mode a served file is written with on Unix: 0640 for an instance
/// file (it can hold `OpencodeApiKey`), 0644 for the model profile files.
pub fn file_mode(file: &ConfigFile) -> u32 {
    match file {
        ConfigFile::ServerProfile(_) => 0o640,
        ConfigFile::Models | ConfigFile::ModelsDisabled | ConfigFile::ModelProfiles => 0o644,
    }
}

/// Gives a file the manager wrote its group, the owner unchanged (chown(2)
/// on Unix). A seam, so tests change no group and need no root.
pub trait FileGroup {
    /// Err `NotFound` when no group has this name.
    fn set_group(&self, path: &std::path::Path, group: &str) -> std::io::Result<()>;
}

/// The system's groups: the group looked up by name, then chown(2).
pub struct SystemGroup;

impl FileGroup for SystemGroup {
    #[cfg(unix)]
    fn set_group(&self, path: &std::path::Path, group: &str) -> std::io::Result<()> {
        // /etc/group's lines are `name:password:gid:members`.
        let groups = std::fs::read_to_string("/etc/group")?;
        let gid = groups
            .lines()
            .map(|line| line.split(':').collect::<Vec<_>>())
            .find(|fields| fields.len() >= 3 && fields[0] == group)
            .and_then(|fields| fields[2].parse::<u32>().ok())
            .ok_or(std::io::ErrorKind::NotFound)?;
        std::os::unix::fs::chown(path, None, Some(gid))
    }

    #[cfg(not(unix))]
    fn set_group(&self, _path: &std::path::Path, _group: &str) -> std::io::Result<()> {
        Ok(())
    }
}

/// The GPU memory a model profile's estimate is measured against: the node's
/// cards, each with its total. `None` when there is nothing to measure against
/// (no card, or a probe that failed), which skips the check (ARCHITECTURE.md
/// (b) 2). A seam, so a test answers any pool and runs no engine.
pub trait GpuTotals {
    fn gpus(&self) -> Option<Vec<pai_core::devices::Gpu>>;
    /// The node's compute devices as the probe's own lines, with the moment it
    /// ran: what a model profile distributes a model over, the CPU pseudo-device
    /// left out, the CUDA and Vulkan views of one card both kept, in the probe's
    /// order. `probed_at` `None` with no list when no probe answered, which is
    /// nothing to distribute and never an error.
    ///
    /// The reply also carries the host's inventory (R1, ARCHITECTURE.md (1) "The
    /// node inventory"): `ram_mib` and `cpu_threads`, read from the machine by
    /// the seam, the manager never reading it itself. A test hands the pair to
    /// its fake and so sees only figures it wrote: no test of the manager reads
    /// `/proc/meminfo`, `GlobalMemoryStatusEx` or the CPU count.
    fn devices(&self) -> pai_core::client::NodeDevices;
}

/// The node's GPU totals answered as nothing: no pool, so the memory check is
/// skipped, and no device list, so a page has nothing to distribute. The
/// default of [`Manager::new`], so a manager that wires no seam measures
/// nothing.
pub struct NoGpus;

impl GpuTotals for NoGpus {
    fn gpus(&self) -> Option<Vec<pai_core::devices::Gpu>> {
        None
    }
    fn devices(&self) -> pai_core::client::NodeDevices {
        // The host's inventory is read, not guessed, so a seam that reads
        // nothing answers 0 for both: no RAM to show, no thread to cap at.
        pai_core::client::NodeDevices {
            probed_at: None,
            ram_mib: 0,
            cpu_threads: 0,
            devices: Vec::new(),
        }
    }
}

/// The node's own facts the node-info read answers (AN3, `ARCHITECTURE.md`
/// "About and node info"): the operating system the host runs, the kernel's GPU
/// rows, and what the node's Vulkan read answered. The three readings are the
/// host's, so the manager itself opens no `os-release`, walks no `/sys` and
/// loads no Vulkan driver: a test hands its fake a fixture tree and a scripted
/// child, and a manager wired with no seam answers a hole and spawns nothing.
pub trait NodeFacts {
    /// The operating system: os-release's `NAME` and `VERSION_ID`, and the
    /// kernel's release (`uname(2)`), each `None` when the host answered none.
    fn os(&self) -> pai_core::host::OsInfo;
    /// The kernel's display devices, in bus id order, at most
    /// `pai_core::host::MAX_GPU_ROWS` of them.
    fn gpus(&self) -> Vec<pai_core::host::GpuDriver>;
    /// The node's Vulkan drivers as the child answered them, the answer kept
    /// for [`VULKAN_CACHE_SECONDS`].
    fn vulkan(&self) -> pai_core::vulkan::Probe;
}

/// The node's facts answered as nothing: no OS, no kernel row, and a Vulkan
/// read that gave nothing to trust. The default of [`Manager::new`], so a
/// manager that wires no seam spawns no child and answers a hole.
pub struct NoNodeFacts;

impl NodeFacts for NoNodeFacts {
    fn os(&self) -> pai_core::host::OsInfo {
        pai_core::host::OsInfo {
            name: None,
            version: None,
            kernel: None,
        }
    }
    fn gpus(&self) -> Vec<pai_core::host::GpuDriver> {
        Vec::new()
    }
    fn vulkan(&self) -> pai_core::vulkan::Probe {
        pai_core::vulkan::Probe {
            status: pai_core::vulkan::Status::Failed,
            devices: Vec::new(),
        }
    }
}

/// How long the engine probe of `--list-devices` is given before it is
/// killed (ARCHITECTURE.md (b) 2, "The GPUs").
pub const GPU_PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// One probe, as the cache keeps it: the modification time the exe had when it
/// ran, the Unix second it ran, and the device lines it printed.
type ProbeCache = (
    Option<std::time::SystemTime>,
    u64,
    Vec<pai_core::devices::DeviceOption>,
);

/// One probe's answer: the Unix second it ran and the device lines it printed.
/// `None` when it answered nothing, which is a probe that failed: a spawn that
/// could not start, a probe killed at the bound, a block that named no device.
type ProbeAnswer = Option<(u64, Vec<pai_core::devices::DeviceOption>)>;

/// The node's GPU totals from the engine's own probe: `--list-devices` run
/// against `exe` as the manager, killed after `timeout`, the block read once and
/// kept as the engine printed it, and a probe that failed not cached
/// (ARCHITECTURE.md (b) 2: a probe that timed out, spawned badly or named no
/// device is answered as nothing, which skips the memory check and leaves the
/// device page empty; a node that named only the CPU pseudo-device is answered
/// with its time and an empty list, and is not cached either, "As built" (c)).
pub struct ProbedGpus {
    exe: std::path::PathBuf,
    timeout: std::time::Duration,
    /// The device lines the last probe parsed, with the modification time the
    /// exe had then and the second it ran: an engine upgrade replaces the file,
    /// and the next call probes again. A probe that named no device, and one
    /// that named only the CPU pseudo-device ("As built" (c)), leave nothing
    /// here: the node is read again at the next call, so the fix of the engine
    /// or of a GPU backend is picked up.
    cached: std::sync::Mutex<Option<ProbeCache>>,
    /// How many probes ran, and the answer of the last of them, failure
    /// included: a reader that queued behind a probe takes that probe's answer
    /// ("As built" (d)), so no reader pays a second bound and queued readers
    /// never run one probe each.
    last: std::sync::Mutex<(u64, ProbeAnswer)>,
    /// Held across the probe, so the reads that arrive together run one of it:
    /// a cold probe starts a `llama-server` on the node, and two at once
    /// contend for the cards they are there to read.
    probing: std::sync::Mutex<()>,
}

impl ProbedGpus {
    /// The probe of `exe --list-devices`, killed after `timeout`. A test
    /// names a script and a short bound.
    pub fn new(exe: impl Into<std::path::PathBuf>, timeout: std::time::Duration) -> Self {
        Self {
            exe: exe.into(),
            timeout,
            cached: std::sync::Mutex::new(None),
            last: std::sync::Mutex::new((0, None)),
            probing: std::sync::Mutex::new(()),
        }
    }

    /// The probe of a real node: the exe the launch uses, under
    /// [`GPU_PROBE_TIMEOUT`].
    pub fn for_node() -> Self {
        Self::new(
            crate::paths::llama_server_exe().unwrap_or_default(),
            GPU_PROBE_TIMEOUT,
        )
    }

    /// The cached device lines, when there is a probe of this very `exe` to
    /// answer with: a poisoned lock is taken over, every write leaves the
    /// entry whole.
    fn cached(
        &self,
        mtime: Option<std::time::SystemTime>,
    ) -> Option<(u64, Vec<pai_core::devices::DeviceOption>)> {
        let (at, probed, devices) = self
            .cached
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()?;
        (at == mtime).then_some((probed, devices))
    }

    /// How many probes ran so far: read before taking [`Self::probing`] and
    /// compared, once it is held, with the counter of that moment. A bigger
    /// counter means a probe ran while the caller waited, and its answer is the
    /// caller's.
    fn attempts(&self) -> u64 {
        self.last.lock().unwrap_or_else(|e| e.into_inner()).0
    }

    /// The device lines of a probe, with the second it ran: the cache when the
    /// exe has not changed since it, else a probe run under [`Self::probing`],
    /// the cache read again first so the readers that queued behind it take its
    /// answer, and the answer of the probe that ran while the caller waited
    /// taken as it is, failure included ("As built" (d): a reader never waits
    /// past one bound and never runs a probe of its own behind a failed one).
    /// `None` when no probe answered: a spawn that failed, a probe killed at the
    /// bound, and a block that named no device, none of them cached.
    fn probe(&self) -> ProbeAnswer {
        let mtime = std::fs::metadata(&self.exe).and_then(|f| f.modified()).ok();
        if let Some(answer) = self.cached(mtime) {
            return Some(answer);
        }
        let seen = self.attempts();
        let _serial = self.probing.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(answer) = self.cached(mtime) {
            return Some(answer);
        }
        let (attempt, answered) = self.last.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if attempt > seen {
            return answered;
        }
        // The block is read out of stdout and stderr together (`proc`'s rule
        // for the llama-server probes), and the exit status is not asked: an
        // engine whose backend fails late exits non-zero with a block worth
        // reading. A block that names no device is a probe that failed.
        let parsed =
            pai_core::proc::run_hidden_probe_within(&self.exe, ["--list-devices"], self.timeout)
                .map(|out| pai_core::devices::parse(&pai_core::proc::combined_output(&out)))
                .unwrap_or_default();
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_secs())
            .unwrap_or_default();
        let answer = (!parsed.is_empty()).then_some((at, parsed));
        // A probe is kept only when it read a card of its own: a CPU-only node
        // answers its empty list with its time and is read again next time
        // ("As built" (c), the memory check's retry of 10b-3 restored), while a
        // partial failure (one backend down, one up) is kept until the exe
        // changes, because that node was read.
        if let Some((at, parsed)) = answer.clone() {
            if parsed.iter().any(|device| !device.is_cpu()) {
                *self.cached.lock().unwrap_or_else(|e| e.into_inner()) = Some((mtime, at, parsed));
            }
        }
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = (attempt + 1, answer.clone());
        answer
    }
}

/// The backend a device id stands for: the id with the digits the engine adds
/// to number the cards of one backend taken off its end, its case kept as
/// `device` names it (`ROCm0` is `ROCm`, `Vulkan1` is `Vulkan`).
fn backend_of_id(id: &str) -> String {
    id.trim_end_matches(|c: char| c.is_ascii_digit())
        .to_string()
}

impl GpuTotals for ProbedGpus {
    fn gpus(&self) -> Option<Vec<pai_core::devices::Gpu>> {
        let (_, parsed) = self.probe()?;
        // The pool is a reduction of the probe's lines: the CUDA and Vulkan
        // views of one card folded into it, the integrated graphics and the
        // CPU left out. A node the probe read with no card of its own has
        // nothing to measure against.
        let pool = pai_core::devices::gpu_pool(&parsed);
        (!pool.is_empty()).then_some(pool)
    }
    fn devices(&self) -> pai_core::client::NodeDevices {
        // The host's inventory is read here, once per call, whatever the probe
        // did: the RAM and the CPUs are the node's, not the engine's, so a
        // probe that died leaves them answered (R1).
        let (ram_mib, cpu_threads) = (pai_core::host::ram_mib(), pai_core::host::cpu_threads());
        let Some((probed_at, parsed)) = self.probe() else {
            return pai_core::client::NodeDevices {
                probed_at: None,
                ram_mib,
                cpu_threads,
                devices: Vec::new(),
            };
        };
        pai_core::client::NodeDevices {
            probed_at: Some(probed_at),
            ram_mib,
            cpu_threads,
            devices: parsed
                .iter()
                .filter(|device| !device.is_cpu())
                .map(|device| pai_core::client::DeviceInfo {
                    id: device.id.clone(),
                    name: device.name.clone(),
                    backend: backend_of_id(&device.id),
                    total_mib: device.total_mib,
                    free_mib: device.free_mib,
                })
                .collect(),
        }
    }
}

/// How long the Vulkan child is given before it is killed (ARCHITECTURE.md
/// "About and node info", AN2: the child's 8 s, under the bff's 10 s for the
/// whole node read).
pub const VULKAN_PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

/// How long one Vulkan answer is kept, success, `none` and `failed` alike: a
/// polled page spawns at most one child over the window, and a driver upgrade
/// shows within it (ARCHITECTURE.md "About and node info", "Cost and cache").
pub const VULKAN_CACHE_SECONDS: u64 = 600;

/// The subcommand the child is asked for: the hidden one of this same
/// executable, `pai-manager vulkan-probe`.
const VULKAN_PROBE_COMMAND: &str = "vulkan-probe";

/// The node's Vulkan drivers, read by a child of the manager's own executable
/// (`pai-manager vulkan-probe`), spawned under `run_hidden_probe_within`, its
/// document parsed by `pai_core::vulkan` and its answer kept for
/// [`VULKAN_CACHE_SECONDS`]. A child that hangs or dies is the child's, not the
/// manager's: the bound frees the caller and the answer is `Failed`. Callers
/// that arrive together share one run (the serial-probe pattern of
/// [`ProbedGpus`]).
pub struct VulkanProbe {
    exe: std::path::PathBuf,
    timeout: std::time::Duration,
    /// The answer of the last child, with the second `probe` was called at then:
    /// `None` while no child ran yet. The answer is kept whatever it is,
    /// `Failed` included: a hung ICD costs one child per window, not one per
    /// poll.
    cached: std::sync::Mutex<Option<(u64, pai_core::vulkan::Probe)>>,
    /// Held across the child, so the calls that arrive together run one of it:
    /// the child opens the loader and every ICD of the node, and two at once
    /// contend for the cards they are there to read.
    probing: std::sync::Mutex<()>,
}

impl VulkanProbe {
    /// A probe of `exe vulkan-probe`, killed after `timeout`: a test names a
    /// script and a short bound.
    pub fn new(exe: impl Into<std::path::PathBuf>, timeout: std::time::Duration) -> Self {
        Self {
            exe: exe.into(),
            timeout,
            cached: std::sync::Mutex::new(None),
            probing: std::sync::Mutex::new(()),
        }
    }

    /// The probe of a real node: this executable, under [`VULKAN_PROBE_TIMEOUT`].
    pub fn for_node() -> Self {
        Self::new(
            // The child is this same binary asked for its Vulkan drivers, so a
            // node carries its Vulkan with its manager and nothing is installed
            // beside it. A node where the path is unknown spawns no child, and
            // the read is `Failed` as any child that answers nothing.
            std::env::current_exe().unwrap_or_default(),
            VULKAN_PROBE_TIMEOUT,
        )
    }

    /// The node's Vulkan drivers as the child answered them: the cached answer
    /// when it is younger than [`VULKAN_CACHE_SECONDS`] of `now`, else one
    /// child run. `now` is the caller's clock (the unit `probed_at` uses), so a
    /// test moves the moment and runs no child.
    pub fn probe(&self, now: u64) -> pai_core::vulkan::Probe {
        // The window read off the serial lock first: a page polled inside it
        // takes the answer and never reaches a child.
        if let Some((ran_at, answer)) = self.kept() {
            if now.saturating_sub(ran_at) < VULKAN_CACHE_SECONDS {
                return answer;
            }
        }
        let _serial = self.probing.lock().unwrap_or_else(|e| e.into_inner());
        // The window read again with the lock held: the child that ran while
        // this caller waited for the lock is the caller's answer, one child for
        // every caller that queued behind it.
        if let Some((ran_at, answer)) = self.kept() {
            if now.saturating_sub(ran_at) < VULKAN_CACHE_SECONDS {
                return answer;
            }
        }
        // One run of the child: its document, read under the bound and capped by
        // `proc`, parsed by `pai_core::vulkan`. A child that cannot start, is
        // killed at the bound, dies on an ICD or prints text that is not the
        // document is `Failed`: the node's Vulkan is a hole in the page, never
        // an error the caller has to answer. The exit status is not asked: a
        // child that dies prints nothing, and an empty text is no document.
        let answer = match pai_core::proc::run_hidden_probe_within(
            &self.exe,
            [VULKAN_PROBE_COMMAND],
            self.timeout,
        ) {
            // The document is stdout alone: the child prints nothing else, and a
            // loader that logs does it on stderr, which is not part of it.
            Some(output) => pai_core::vulkan::parse(&String::from_utf8_lossy(&output.stdout)),
            None => pai_core::vulkan::Probe {
                status: pai_core::vulkan::Status::Failed,
                devices: Vec::new(),
            },
        };
        *self.cached.lock().unwrap_or_else(|e| e.into_inner()) = Some((now, answer.clone()));
        answer
    }

    /// The kept answer, whole: a poisoned lock is taken over, every write
    /// leaves the entry whole.
    fn kept(&self) -> Option<(u64, pai_core::vulkan::Probe)> {
        self.cached
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// The node's own facts, read from the host the manager runs on (AN3):
/// `pai_core::host` reads the operating system and the kernel's GPU rows, and
/// the Vulkan answer comes from the cached child of [`VulkanProbe`], so a page
/// polled inside the cache window spawns no child. A fact the host does not
/// answer is `None` and a child that answers nothing is `Failed`: the read
/// stays a hole in the page, never an error the caller has to answer.
pub struct HostNodeFacts {
    vulkan: VulkanProbe,
}

impl HostNodeFacts {
    /// The facts of this node: the Vulkan child is this executable, asked for
    /// its drivers under [`VULKAN_PROBE_TIMEOUT`].
    pub fn for_node() -> Self {
        Self {
            vulkan: VulkanProbe::for_node(),
        }
    }
}

impl NodeFacts for HostNodeFacts {
    fn os(&self) -> pai_core::host::OsInfo {
        // `/` is the real host: the root the fixture trees stand in place of.
        pai_core::host::os(std::path::Path::new("/"))
    }
    fn gpus(&self) -> Vec<pai_core::host::GpuDriver> {
        pai_core::host::gpu_drivers(std::path::Path::new("/"))
    }
    fn vulkan(&self) -> pai_core::vulkan::Probe {
        // The caller's clock, the same Unix second `probed_at` uses.
        self.vulkan.probe(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_secs())
                .unwrap_or_default(),
        )
    }
}

/// Replace `path` with `contents` atomically (a temp file beside it, synced,
/// then renamed over it). On Unix the temp file has `file_mode(file)` before
/// any byte is written and, for an instance file, its group set to
/// [`INSTANCE_GROUP`] through `group` before the rename. Any failure leaves
/// the old file as it was and no temp file.
pub fn write_served_file(
    path: &std::path::Path,
    file: &ConfigFile,
    contents: &str,
    group: &dyn FileGroup,
) -> std::io::Result<()> {
    let tmp = path.with_extension(
        path.extension()
            .map(|e| format!("{}.tmp", e.to_string_lossy()))
            .unwrap_or_else(|| "tmp".to_string()),
    );
    let write = || -> std::io::Result<()> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            options.mode(file_mode(file));
            let out = options.open(&tmp)?;
            // The umask can narrow the mode `open` gave, and a temp file
            // left over keeps its own: set it whole.
            out.set_permissions(std::fs::Permissions::from_mode(file_mode(file)))?;
            write_synced(out, contents)?;
            if let ConfigFile::ServerProfile(_) = file {
                group.set_group(&tmp, INSTANCE_GROUP)?;
            }
        }
        #[cfg(not(unix))]
        {
            let _ = (file, group);
            write_synced(options.open(&tmp)?, contents)?;
        }
        std::fs::rename(&tmp, path)
    };
    write().inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Write `contents` to `out` and flush them to the disk before the rename
/// (`pai_core::ini::atomic_write` says why).
fn write_synced(mut out: std::fs::File, contents: &str) -> std::io::Result<()> {
    std::io::Write::write_all(&mut out, contents.as_bytes())?;
    out.sync_all()
}

/// The two files of the Hugging Face record in the system config folder
/// (`ARCHITECTURE.md` "(9) M5"): the whole record, and the access token the
/// instances read.
const HF_INI_FILE: &str = "hf.ini";
const HF_TOKEN_FILE: &str = "hf-token";

/// The `hf.ini` text of a record, judged by the rules of `hf_account` first.
pub fn hf_record_text(record: &pai_core::hf_account::Record) -> Result<String, ManagerError> {
    record.render().map_err(|_| hf_token_invalid())
}

fn hf_token_invalid() -> ManagerError {
    ManagerError::Invalid(pai_core::checks::Refusal {
        key: "hf-token-invalid",
        values: Vec::new(),
    })
}

/// The record of the `hf.ini` text a transport passes on, judged by the rules
/// of `hf_account` after the gate. A refusal is `hf-token-invalid` with no
/// field named: a value could carry the token.
fn parse_hf_text(text: &str) -> Result<pai_core::hf_account::Record, ManagerError> {
    pai_core::hf_account::parse_record(text).map_err(|_| hf_token_invalid())
}

/// The `hf-token` text of a record: the access token and its expiry.
fn hf_token_text(record: &pai_core::hf_account::Record) -> String {
    format!(
        "[Hf]\nAccessToken = {}\nExpiresAt = {}\n",
        record.access.0, record.expires_at
    )
}

/// The stored record, `None` when there is none. A file that is not a record
/// is an I/O failure of its kind, never its text.
fn read_hf_record(
    path: &std::path::Path,
) -> Result<Option<pai_core::hf_account::Record>, ManagerError> {
    match std::fs::read_to_string(path) {
        Ok(text) => pai_core::hf_account::parse_record(&text)
            .map(Some)
            .map_err(|_| ManagerError::Io(std::io::ErrorKind::InvalidData)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ManagerError::Io(e.kind())),
    }
}

/// Writes the two files of the record: `hf-token` first (group `private-ai`,
/// 0640), then `hf.ini` (0600, the protected DACL on Windows). A failure stops
/// the pair where it is: the next set or refresh rewrites both. A failure of
/// the final `sync_dir` is reported with the pair in place: both renames are
/// done, only their durability is unknown.
fn write_hf_files(
    dir: &std::path::Path,
    record_text: &str,
    token_text: &str,
    group: &dyn FileGroup,
) -> Result<(), ManagerError> {
    let io = |e: std::io::Error| ManagerError::Io(e.kind());
    write_secret_file(
        &dir.join(HF_TOKEN_FILE),
        token_text,
        0o640,
        Some(INSTANCE_GROUP),
        None,
        group,
    )
    .map_err(io)?;
    write_secret_file(
        &dir.join(HF_INI_FILE),
        record_text,
        0o600,
        None,
        Some(crate::manager::windows::SECRET_FILE_SDDL),
        group,
    )
    .map_err(io)?;
    sync_dir(dir).map_err(io)
}

/// Removes `path`; a file that is not there is ok.
fn remove_if_present(path: &std::path::Path) -> Result<(), ManagerError> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(ManagerError::Io(e.kind())),
    }
}

/// Replace `path` with `contents` atomically, as [`write_served_file`] does,
/// but with the rights given: the temp file beside it is created at `mode`
/// (Unix) or under the `dacl` SDDL (Windows, `None` inheriting the folder's),
/// set whole, written and synced, given `group` before the rename. Any failure
/// leaves the old file as it was and no temp file.
pub(super) fn write_secret_file(
    path: &std::path::Path,
    contents: &str,
    mode: u32,
    group: Option<&str>,
    dacl: Option<&str>,
    file_group: &dyn FileGroup,
) -> std::io::Result<()> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!("{name}.tmp"));
    let write = || -> std::io::Result<()> {
        // A leftover temp file is replaced, never reused: its rights are not
        // the ones asked for.
        let _ = std::fs::remove_file(&tmp);
        write_synced(create_secret(&tmp, mode, dacl)?, contents)?;
        if let Some(group) = group {
            file_group.set_group(&tmp, group)?;
        }
        std::fs::rename(&tmp, path)
    };
    write().inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// A new file (never an existing one) with `mode` from its creation: the
/// umask can only narrow it, so the mode is set whole after the open.
#[cfg(unix)]
fn create_secret(
    path: &std::path::Path,
    mode: u32,
    _dacl: Option<&str>,
) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)?;
    out.set_permissions(std::fs::Permissions::from_mode(mode))?;
    Ok(out)
}

/// A new file, under the protected DACL when one is given (Windows).
#[cfg(not(unix))]
fn create_secret(
    path: &std::path::Path,
    _mode: u32,
    dacl: Option<&str>,
) -> std::io::Result<std::fs::File> {
    #[cfg(windows)]
    if let Some(sddl) = dacl {
        return crate::manager::windows::protected_file::create_new(path, sddl);
    }
    let _ = dacl;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

/// A host name the resolver could not turn into addresses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveError(pub String);

/// Turns a host name into its IP addresses. The real one is std's
/// `ToSocketAddrs`; tests use a fake and never touch DNS or /etc/hosts.
pub trait Resolver {
    fn resolve(&self, host: &str) -> Result<Vec<IpAddr>, ResolveError>;
}

/// The system's resolver, std's `ToSocketAddrs`: every address of `host`,
/// each once, in the order the system gave them.
pub struct SystemResolver;

impl Resolver for SystemResolver {
    fn resolve(&self, host: &str) -> Result<Vec<IpAddr>, ResolveError> {
        use std::net::ToSocketAddrs;
        let unresolved = || ResolveError(host.to_string());
        let mut ips: Vec<IpAddr> = Vec::new();
        for addr in (host, 0).to_socket_addrs().map_err(|_| unresolved())? {
            if !ips.contains(&addr.ip()) {
                ips.push(addr.ip());
            }
        }
        if ips.is_empty() {
            return Err(unresolved());
        }
        Ok(ips)
    }
}

/// What an instance binds: its port and the addresses of its `Hostname`
/// list, resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub port: i32,
    pub ips: Vec<IpAddr>,
}

/// The binding of `cfg`, defaults applied (`port_or_default`, the hosts of
/// `hostname_or_default`): a literal IP is itself, without asking the
/// resolver; a name is resolved. Err names the first host that does not
/// resolve.
pub fn binding(cfg: &ServerConfig, resolver: &impl Resolver) -> Result<Binding, String> {
    let mut ips = Vec::new();
    for host in crate::net_ifaces::parse_hosts(&cfg.hostname_or_default()) {
        match host.parse::<IpAddr>() {
            Ok(ip) => ips.push(ip),
            Err(_) => ips.extend(resolver.resolve(&host).map_err(|_| host.clone())?),
        }
    }
    Ok(Binding {
        port: cfg.port_or_default(),
        ips,
    })
}

/// Whether two bindings collide: the same port and a common address, an
/// unspecified address (`0.0.0.0` or `::`) colliding with every address,
/// IPv4 or IPv6, on that port.
pub fn addresses_collide(a: &Binding, b: &Binding) -> bool {
    let wildcard = |b: &Binding| b.ips.iter().any(IpAddr::is_unspecified);
    a.port == b.port && (wildcard(a) || wildcard(b) || a.ips.iter().any(|ip| b.ips.contains(ip)))
}

/// The manager: the operations the D-Bus service / named pipe expose. It is
/// shared by every caller at once: only writes run one at a time.
pub struct Manager<S: ServiceControl, A: Authority, R: Resolver> {
    pub(super) service: S,
    pub(super) authority: A,
    pub(super) resolver: R,
    /// Sets the group of a written instance file.
    pub(super) group: Box<dyn FileGroup + Send + Sync>,
    /// Checks the passwords [`Manager::authenticate`] is given.
    passwords: Box<dyn PasswordChecker + Send + Sync>,
    /// The GPU totals the memory check of a model profile measure against.
    gpus: Box<dyn GpuTotals + Send + Sync>,
    /// The node's own facts the node-info read answers (AN3).
    node: Box<dyn NodeFacts + Send + Sync>,
    /// NS2: the framework's own units. An `Arc`, so the thread a `web.listen`
    /// write schedules the restart on ([`Self::schedule_component_restart`])
    /// can hold a handle to it past the call.
    components: std::sync::Arc<dyn ComponentControl + Send + Sync>,
    /// Records every guarded call, done or refused, through [`ActionLog`]. An
    /// `Arc`, for the restart record of the thread above.
    pub(super) action_log: std::sync::Arc<dyn ActionLog + Send + Sync>,
    /// NS5a: how long the manager waits after a `web.listen` write before it
    /// restarts the web service ([`COMPONENT_GRACE`], a test lowers it with
    /// [`Self::with_component_grace`]).
    component_grace: std::time::Duration,
    /// NS5a: the probe a listen save judges its new address with: asked the
    /// address the save would listen at and the address the component holds
    /// now, it answers whether the address asked is free. The default is the
    /// real bind probe ([`real_bind_probe`]); a test injects one with
    /// [`Self::with_bind_probe`].
    bind_probe:
        Box<dyn Fn(std::net::SocketAddr, Option<std::net::SocketAddr>) -> bool + Send + Sync>,
    /// BL2: the machine's interfaces, the list every bind judgement and the
    /// `NodeInterfaces` read answers from ([`Self::with_interfaces`]); the
    /// daemon keeps the system's ([`pai_core::bind::system_interfaces`]).
    pub(super) interfaces: Box<dyn Fn() -> Vec<pai_core::bind::Raw> + Send + Sync>,
    /// NS6a: the probe a `node.models-dir` save judges its folder with: asked
    /// the folder, it answers whether the instance account can list and write
    /// it ([`super::models_dir_probe::ModelsDirProbe`]). The default runs the
    /// hidden `probe-models-dir` child as the instance account; a test injects
    /// a fake with [`Self::with_models_dir_probe`].
    models_dir_probe: Box<dyn super::models_dir_probe::ModelsDirProbe + Send + Sync>,
    /// The sink of the notices a read writes (a refused `[Node] ModelsDir`),
    /// the stderr sink [`StderrNotes`] unless [`Self::with_notes`] names another.
    pub(super) notes: Box<dyn ActionLog + Send + Sync>,
    /// The engine switcher and its clock ([`super::engine_sync`]).
    pub(super) switching: super::engine_sync::Switching,
    /// What the gateway's configuration reads have logged (GW2b2).
    pub(super) gateway_notes: std::sync::Mutex<super::gateway::Notes>,
    /// FW2: what the last read of the firewall's ports logged of a Strata file it could not read.
    #[cfg(any(windows, test))]
    strata_unreadable: std::sync::Mutex<Option<String>>,
    /// How many entries the models-folder listing visits before it stops and
    /// answers `truncated` ([`MODELS_WALK_MAX_ENTRIES`], lowered by
    /// [`Self::with_walk_max_entries`]).
    walk_max_entries: usize,
    /// The llama.cpp and Strata config folders the engine resolver ([`Self::instance_engine`],
    /// [`Self::model_engine`]) reads, handed by [`Self::with_engine_dirs`]; `None` reads the
    /// production folders. The record and pool reads do not use them yet.
    engine_dirs: Option<(std::path::PathBuf, std::path::PathBuf)>,
    /// The 4 random bytes of one id draw (UL1b, "Amendment: generated ids,
    /// instances named by label or engine:port"): `None` is the source running
    /// out, which refuses the create with no byte written. The default is the
    /// OS source ([`os_random`]); a test injects a scripted source through
    /// [`Self::with_id_random`], so a drawn id is known and a clash is
    /// reproducible.
    id_random: Box<dyn Fn() -> Option<[u8; 4]> + Send + Sync>,
    /// The 32 secret bytes of a new API key; `None` is the source running out,
    /// which refuses the create with nothing written. The default is the OS
    /// source ([`os_key_random`]); a test injects one with
    /// [`Self::with_key_random`].
    pub(super) key_random: Box<dyn Fn() -> Option<[u8; 32]> + Send + Sync>,
    /// Held by a write from its address check to its rename, so a check
    /// sees every write before it (and `write_served_file`'s one temp
    /// name per file is never shared). Taken only after the authorization:
    /// a caller polkit is still asking about holds up nobody.
    pub(super) writing: std::sync::Mutex<()>,
    /// Set when the re-key of the profile ids (M7) failed at the start, or when
    /// `start_up` found a migration that failed, so M8 skips itself on it
    /// ([`Self::rekey_failed`]).
    rekey_failed: std::sync::atomic::AtomicBool,
    /// The instances the last render pass found not converged, in the pass's
    /// order, each with the keyed fit check that stopped its pair. Memory only
    /// (`ARCHITECTURE.md` "Convergence": not converged is derived, recomputed at
    /// the manager's start and at every write, and a file would add a second
    /// truth): a read answers the rows this pass left, so it measures the pair
    /// against no card (IP3c review 8). Written by the pass, under the `writing`
    /// lock, and read by [`Self::convergence`].
    not_converged: std::sync::Mutex<Vec<(String, pai_core::checks::Refusal)>>,
    /// BLs4 (ARCHITECTURE.md, the BLs design, decision 4): the reason of a
    /// failed run, one entry per instance id, the last `(InvocationID, reason)`
    /// pair read for it, so a polled page costs one journal read per failed run
    /// and a new run reads its own journal. The map holds one entry per id and
    /// no more, an entry leaving with the instance (`remove_instance`). Memory
    /// only: the read is derived from the unit and its journal, a file would
    /// add a second truth. An entry is the journal's answer, `None` for a run
    /// whose journal gives no reason; a read that failed is not kept, so the
    /// next poll tries again.
    failure_cache: std::sync::Mutex<
        std::collections::HashMap<String, (String, Option<pai_core::unit_failure::FailureReason>)>,
    >,
    /// CM3 (ARCHITECTURE.md "An instance serves only its own model profiles"):
    /// the download child this manager runs its jobs with
    /// ([`super::download::DownloadChild`]); `None` until a daemon wires one
    /// with [`super::download::Manager::with_download_child`], which refuses
    /// [`super::download::Manager::start_download`] without it. Memory only:
    /// a job's state is derived, a file would add a second truth.
    #[cfg(not(windows))]
    pub(super) download_child: Option<std::sync::Arc<dyn super::download::DownloadChild>>,
    /// S8d2, tests only: the scan of a Strata model profile runs as the test process, with no
    /// privilege drop (`Manager::with_scan_as_self`); a daemon never sets it.
    #[cfg(test)]
    pub(super) scan_as_self: bool,
    /// S8d2, tests only: the bound of a scan in place of decision 8's 60 s.
    #[cfg(test)]
    pub(super) scan_bound: Option<std::time::Duration>,
    /// S8d3, tests only: the longest a prepare's child may stay silent in place of the 30 minutes.
    #[cfg(test)]
    pub(super) prepare_idle_bound: Option<std::time::Duration>,
    /// S8d4, tests only: the longest a cancelled prepare's leader may take to end after SIGTERM,
    /// in place of decision 6's 30 s.
    #[cfg(test)]
    pub(super) prepare_exit_bound: Option<std::time::Duration>,
    /// CM3: the download jobs, in the order they started, each with its state,
    /// its progress in bytes, the profile a done job created and the error of
    /// a failed one. Memory only, like [`Self::warnings`]: one job at a time
    /// on the node, and every job shares its own state behind an `Arc`.
    #[cfg(not(windows))]
    pub(super) download_jobs: std::sync::Mutex<Vec<super::download::Job>>,
    /// CM6n 1: the download job ids' source, a counter read and bumped under
    /// the `download_jobs` lock, formatted `dl{n:08x}` from 1, so a discarded
    /// job's id is never issued again. Unique for the manager's life; memory
    /// only, like the jobs.
    #[cfg(not(windows))]
    pub(super) next_job: std::sync::atomic::AtomicU64,
    /// CM6n 2: the folder a discard removes, run while the discard holds the
    /// `download_jobs` lock, so a concurrent start never sees the staging
    /// half removed; a test wires one with [`Self::with_staging_remover`], the
    /// default removes the folder itself.
    #[cfg(not(windows))]
    pub(super) staging_remover: super::download::StagingRemover,
    /// CM3b (ARCHITECTURE.md "An instance serves only its own model profiles",
    /// decision 8): the removal child this manager runs its file deletes with
    /// ([`super::remove_files::RemoveChild`]); `None` until a daemon wires one
    /// with [`Self::with_remove_child`], which refuses a delete that has files
    /// to remove without it. Memory only, like the download child.
    pub(super) remove_child: Option<std::sync::Arc<dyn super::remove_files::RemoveChild>>,
    /// CM5 (ARCHITECTURE.md "An instance serves only its own model profiles",
    /// decision 7): the adoption child this manager runs its cache adoptions
    /// with ([`super::adopt::AdoptChild`]); `None` until a daemon wires one
    /// with `with_adopt_child`, and the manager then plans and executes an
    /// adoption in-process (the tests). Memory only, like the removal child.
    #[cfg(not(windows))]
    pub(super) adopt_child: Option<std::sync::Arc<dyn super::adopt::AdoptChild>>,
}

impl<S: ServiceControl, A: Authority, R: Resolver> Manager<S, A, R> {
    pub fn new(service: S, authority: A, resolver: R) -> Self {
        Self {
            service,
            authority,
            resolver,
            group: Box::new(SystemGroup),
            passwords: Box::new(SystemPasswords),
            gpus: Box::new(NoGpus),
            node: Box::new(NoNodeFacts),
            components: std::sync::Arc::new(NoComponents),
            action_log: std::sync::Arc::new(NoActionLog),
            component_grace: COMPONENT_GRACE,
            bind_probe: Box::new(real_bind_probe),
            // BL2: the machine's own interfaces.
            interfaces: Box::new(pai_core::bind::system_interfaces),
            // NS6a: the models-folder probe runs the hidden child as the
            // instance account, the manager's own executable.
            models_dir_probe: Box::new(super::models_dir_probe::ModelsDirProbeSpawner::new(
                std::env::current_exe().unwrap_or_default(),
                INSTANCE_GROUP,
            )),
            notes: Box::new(StderrNotes),
            walk_max_entries: MODELS_WALK_MAX_ENTRIES,
            engine_dirs: None,
            // The id source of `CreateInstance`: the OS source, so a
            // built manager draws ids. A test injects a scripted one with
            // [`Self::with_id_random`].
            id_random: Box::new(os_random()),
            key_random: Box::new(os_key_random()),
            writing: std::sync::Mutex::new(()),
            rekey_failed: std::sync::atomic::AtomicBool::new(false),
            not_converged: std::sync::Mutex::new(Vec::new()),
            failure_cache: std::sync::Mutex::new(std::collections::HashMap::new()),
            gateway_notes: std::sync::Mutex::new(super::gateway::Notes::default()),
            #[cfg(any(windows, test))]
            strata_unreadable: std::sync::Mutex::new(None),
            switching: super::engine_sync::Switching::default(),
            #[cfg(not(windows))]
            download_child: None,
            #[cfg(test)]
            scan_as_self: false,
            #[cfg(test)]
            scan_bound: None,
            #[cfg(test)]
            prepare_idle_bound: None,
            #[cfg(test)]
            prepare_exit_bound: None,
            #[cfg(not(windows))]
            download_jobs: std::sync::Mutex::new(Vec::new()),
            #[cfg(not(windows))]
            next_job: std::sync::atomic::AtomicU64::new(1),
            #[cfg(not(windows))]
            staging_remover: Box::new(|path, _| std::fs::remove_dir_all(path)),
            remove_child: None,
            #[cfg(not(windows))]
            adopt_child: None,
        }
    }

    /// This manager with `group` setting the group of the instance files it
    /// writes, in place of [`SystemGroup`].
    pub fn with_group(mut self, group: impl FileGroup + Send + Sync + 'static) -> Self {
        self.group = Box::new(group);
        self
    }

    /// This manager with `passwords` checking the passwords, in place of
    /// [`SystemPasswords`].
    pub fn with_passwords(
        mut self,
        passwords: impl PasswordChecker + Send + Sync + 'static,
    ) -> Self {
        self.passwords = Box::new(passwords);
        self
    }

    /// This manager measuring the model profile memory check against the cards
    /// [`GpuTotals::gpus`] answers, in place of [`NoGpus`].
    pub fn with_gpus(mut self, gpus: impl GpuTotals + Send + Sync + 'static) -> Self {
        self.gpus = Box::new(gpus);
        self
    }

    /// This manager answering the node-info read (AN3) from `node`, in place of
    /// [`NoNodeFacts`].
    pub fn with_node_facts(mut self, node: impl NodeFacts + Send + Sync + 'static) -> Self {
        self.node = Box::new(node);
        self
    }

    /// NS2: this manager driving the framework's units through `components`.
    pub fn with_components(
        mut self,
        components: impl ComponentControl + Send + Sync + 'static,
    ) -> Self {
        self.components = std::sync::Arc::new(components);
        self
    }

    /// NS5a: this manager waiting `grace` after a `web.listen` write before it
    /// restarts the web service, in place of [`COMPONENT_GRACE`]. A test gives
    /// a long grace (the restart not yet reached when the save answers) or
    /// zero (the restart called once, on a thread of its own).
    pub fn with_component_grace(mut self, grace: std::time::Duration) -> Self {
        self.component_grace = grace;
        self
    }

    /// NS5a: this manager judging a listen save's new address with `probe`,
    /// instead of the real bind probe ([`real_bind_probe`]). The probe is asked
    /// the address the save would listen at (the new IP on port 0 when the
    /// component holds the port itself, [`probe_address`]) and the address the
    /// component holds now, and answers whether the address asked is free. A
    /// test's pins never bind a real port through it.
    pub fn with_bind_probe(
        mut self,
        probe: impl Fn(std::net::SocketAddr, Option<std::net::SocketAddr>) -> bool
            + Send
            + Sync
            + 'static,
    ) -> Self {
        self.bind_probe = Box::new(probe);
        self
    }

    /// BL2: this manager reading the machine's interfaces from `list`, in place
    /// of the system's ([`pai_core::bind::system_interfaces`]): `list` is asked
    /// at every bind judgement and every `NodeInterfaces` read.
    pub fn with_interfaces(
        mut self,
        list: impl Fn() -> Vec<pai_core::bind::Raw> + Send + Sync + 'static,
    ) -> Self {
        self.interfaces = Box::new(list);
        self
    }

    /// BL2: `NodeInterfaces`, the machine's interfaces with their classed
    /// addresses, in the order the interface list gives them. No right is
    /// asked: the list names the machine's own interfaces, nothing a caller
    /// may not read, so every caller is answered, the gateway's account among
    /// them (unlike [`Self::node_settings`], which refuses it).
    pub fn node_interfaces(
        &self,
        _who: &Caller,
    ) -> Result<Vec<pai_core::bind::NodeInterface>, ManagerError> {
        Ok(pai_core::bind::node_interfaces(&(self.interfaces)()))
    }

    /// BL2: the `expected` a caller sends with a `web.listen` or
    /// `gateway.listen` save: the revision of the file the save writes, a
    /// SHA-256 (lowercase hex) of the section's `Bind`, `Port` and `Listen`
    /// lines and nothing else ([`listen_revision`], BL2b D3), so a line
    /// outside those three (a comment, another key) moves no save; `""` when
    /// the file is missing. GQ2b: the one setting `gateway` answers the
    /// revision of its seven lines
    /// ([`pai_core::gateway_cfg::setting_revision`]). Every other setting's
    /// revision is the `""` its save judges against its own line.
    pub fn setting_revision(&self, name: &str) -> Result<String, ManagerError> {
        if name == pai_core::node_settings::GATEWAY {
            let path = crate::paths::system_config_dir().join("gateway.ini");
            return match std::fs::read_to_string(&path) {
                Ok(text) => Ok(pai_core::gateway_cfg::setting_revision(&text)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
                Err(e) => Err(ManagerError::Io(e.kind())),
            };
        }
        let (path, section) = match pai_core::node_settings::Setting::from_name(name) {
            Some(pai_core::node_settings::Setting::WebListen) => {
                (pai_core::bff_cfg::config_path(), "Bff")
            }
            Some(pai_core::node_settings::Setting::GatewayListen) => (
                crate::paths::system_config_dir().join("gateway.ini"),
                "Gateway",
            ),
            _ => return Ok(String::new()),
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok(listen_revision(&text, section)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(ManagerError::Io(e.kind())),
        }
    }

    /// BL2: the conversion of the earlier single listen addresses the
    /// manager's first start runs (decision 1 (b)): in `bff.ini` and
    /// `gateway.ini`, a `Listen` line of a file holding no `Bind` yet becomes
    /// the choice its address converts to (`127.0.0.1` to `localhost`, the
    /// wildcards to `all`, another literal to the interface holding it) with
    /// the same port. A file with no `Listen`, one already holding `Bind`, one
    /// whose address no interface holds, and a missing file are left alone, and
    /// a missing file is never created; a write that fails leaves the line, and
    /// the next start runs the conversion again. BL3: the instance record is
    /// converted the same way, section by section
    /// ([`Self::convert_instance_hosts_at_start`]).
    pub fn convert_listen_at_start(&self) {
        let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let interfaces = bind_interfaces(&(self.interfaces)());
        self.convert_listen_file(&pai_core::bff_cfg::config_path(), "Bff", &interfaces);
        self.convert_listen_file(
            &crate::paths::system_config_dir().join("gateway.ini"),
            "Gateway",
            &interfaces,
        );
        self.convert_instance_hosts_at_start(&interfaces);
    }

    /// One file of [`Self::convert_listen_at_start`]: the `Listen` line of a
    /// file holding no `Bind` yet, converted to the choice its address converts
    /// to over `interfaces`; anything else leaves the file as it is.
    fn convert_listen_file(
        &self,
        path: &std::path::Path,
        section: &str,
        interfaces: &[pai_core::bind::Interface],
    ) {
        let Ok(text) = std::fs::read_to_string(path) else {
            // Missing: never created.
            return;
        };
        if record_key(&text, section, "Bind").is_some() {
            // Converted already, by an earlier start or by a save.
            return;
        }
        let Some(listen) = record_key(&text, section, "Listen") else {
            return;
        };
        let Ok(addr) = listen.parse::<std::net::SocketAddr>() else {
            // A line the service itself refuses: nothing to convert.
            return;
        };
        let Some(bind) = pai_core::bind::from_listen(addr, interfaces) else {
            // No interface holds the address: the line stays.
            return;
        };
        let written = bind_form(&text, section, &bind, addr.port());
        if section == "Bff" {
            let _ = write_web_ini(path, &written);
        } else {
            let _ = super::rekey::write_whole(path, &written, None, super::rekey::POOL_MODE);
        }
    }

    /// BL3: the conversion of the earlier single addresses an instance record
    /// holds (decision 1 (b), the instances part): the `Hostname` of every
    /// section that holds no `Bind` yet becomes the choice its address converts
    /// to over `interfaces` (the same rule as the components' `Listen`:
    /// `127.0.0.1` to `localhost`, `0.0.0.0` and `[::]` to `all`, another
    /// literal to the interface holding it), the section's `Bind` set to it and
    /// its `Hostname` removed; the `Port` is kept. A section that already holds
    /// `Bind`, one whose `Hostname` is no single address literal, and one no
    /// interface holds are left as they are, and a record that cannot be read,
    /// that is missing, or that changes nothing is left alone: the next start
    /// runs the conversion again.
    fn convert_instance_hosts_at_start(&self, interfaces: &[pai_core::bind::Interface]) {
        let path = self.engine_dir(Engine::LlamaCpp).join(INSTANCES_FILE);
        let Ok(text) = std::fs::read_to_string(&path) else {
            // Missing: never created.
            return;
        };
        let mut out = text.clone();
        for section in pai_core::ini::parse_sections(&text) {
            if record_key(&out, &section.id, "Bind").is_some() {
                // A bind choice already: converted by an earlier start or by a
                // write.
                continue;
            }
            let Some(host) = record_key(&out, &section.id, "Hostname") else {
                continue;
            };
            let Some(ip) = host_ip(&host) else {
                // A list of hosts or a name: no single address to convert.
                continue;
            };
            let Some(bind) =
                pai_core::bind::from_listen(std::net::SocketAddr::new(ip, 0), interfaces)
            else {
                // No interface holds the address: the line stays.
                continue;
            };
            out = pai_core::ini::text::set_key(
                &out,
                &section.id,
                "Bind",
                &pai_core::bind::canonical(&bind),
            );
            out = pai_core::ini::text::remove_key(&out, &section.id, "Hostname");
        }
        if out == text {
            // Nothing to convert: no byte and no mtime moves.
            return;
        }
        let _ = write_served_file(&path, &ConfigFile::Models, &out, &*self.group);
    }

    /// NS6a: this manager judging a `node.models-dir` save's folder with
    /// `probe`, in place of the real child
    /// ([`super::models_dir_probe::ModelsDirProbeSpawner`]). A test wires a
    /// fake; the daemon keeps the default.
    pub fn with_models_dir_probe(
        mut self,
        probe: impl super::models_dir_probe::ModelsDirProbe + 'static,
    ) -> Self {
        self.models_dir_probe = Box::new(probe);
        self
    }

    /// GQ2b: the gateway's figures (ARCHITECTURE.md "Waiting for a place"):
    /// each figure's line in `gateway.ini`, the figure in use, the first
    /// refused line's reason and the section revision the `gateway` save
    /// judges ([`pai_core::gateway_cfg::figures`]). `None` while there is no
    /// `gateway.ini`. The gateway's own account is refused `NotAuthorized`
    /// before any file is read, as [`node_settings`] refuses it.
    pub fn gateway_figures(
        &self,
        who: &Caller,
    ) -> Result<Option<pai_core::node_settings::GatewayFigures>, ManagerError> {
        if self.authority.is_gateway(who) {
            return Err(ManagerError::NotAuthorized);
        }
        let path = crate::paths::system_config_dir().join("gateway.ini");
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(ManagerError::Io(e.kind())),
        };
        Ok(Some(pai_core::gateway_cfg::figures(&text)))
    }

    /// NS2: `NodeSettings`, no right asked, the gateway's account refused
    /// before any file or unit is read. Each setting answers the line its file
    /// holds, the value its reader uses and the keyed reason when the file's
    /// value is refused.
    pub fn node_settings(
        &self,
        who: &Caller,
    ) -> Result<pai_core::client::NodeSettingsReply, ManagerError> {
        use pai_core::client::{GatewayUnit, NodeSettingRow, NodeSettingsReply};
        if self.authority.is_gateway(who) {
            return Err(ManagerError::NotAuthorized);
        }
        let unit = self
            .components
            .state(Component::Gateway)
            .map_err(ManagerError::Service)?;
        let system = crate::paths::system_config_dir();
        let bff = read_setting_file(&system.join("bff.ini"));
        let gateway_file = read_setting_file(&system.join("gateway.ini"));
        let node = read_setting_file(&crate::paths::manager_ini());
        let installed = unit.is_some() && gateway_file.is_some();
        let interfaces = bind_interfaces(&(self.interfaces)());
        let mut settings = vec![listen_row(
            "web.listen",
            "Bff",
            "bff.ini",
            &bff,
            |text| pai_core::bff_cfg::parse_listen(text).map_err(|_| ()),
            pai_core::bff_cfg::DEFAULT_LISTEN,
            &interfaces,
        )];
        settings.push(if installed {
            listen_row(
                "gateway.listen",
                "Gateway",
                "gateway.ini",
                &gateway_file,
                |text| {
                    pai_core::gateway_cfg::parse(text)
                        .map(|config| config.listen)
                        .map_err(|_| ())
                },
                pai_core::gateway_cfg::DEFAULT_LISTEN,
                &interfaces,
            )
        } else {
            NodeSettingRow {
                name: "gateway.listen".into(),
                value: None,
                effective: None,
                reason: None,
                bind: None,
                port: None,
                legacy: None,
                revision: None,
                urls: Vec::new(),
            }
        });
        settings.extend(node_rows(&node));
        settings.push(session_idle_row(&bff));
        let (enabled, state) = match unit {
            Some(state) if installed => (
                self.components
                    .enabled(Component::Gateway)
                    .map_err(ManagerError::Service)?,
                state_name(state),
            ),
            _ => (false, state_name(UnitState::Inactive)),
        };
        // NK2: the `open` word, with the answer's own keyless rule (the one
        // function, `gateway_keys`), so the warning never disagrees with what
        // the gateway enforces. A record that exists but cannot be read is
        // unknown: it answers the warning, never failing the read.
        let open = if installed {
            match self.gateway_keys() {
                Ok((_, keyless)) => gateway_open(keyless, &gateway_file, &interfaces),
                Err(_) => "network",
            }
        } else {
            "no"
        };
        Ok(NodeSettingsReply {
            settings,
            gateway: GatewayUnit {
                installed,
                enabled,
                state: state.to_string(),
                open: open.to_string(),
            },
            gateway_source: "manager".into(),
            // GQ2c: the figures' read, the same one `gateway_figures` answers,
            // by the same `installed` rule as the `gateway.listen` row.
            gateway_row: if installed {
                gateway_file
                    .as_ref()
                    .and_then(|file| file.as_ref().ok())
                    .map(|text| pai_core::gateway_cfg::figures(text))
            } else {
                None
            },
        })
    }

    /// This manager recording every guarded call, done or refused, through
    /// `log`, in place of the silent [`NoActionLog`].
    pub fn with_log(mut self, log: impl ActionLog + Send + Sync + 'static) -> Self {
        self.action_log = std::sync::Arc::new(log);
        self
    }

    /// This manager writing the notices a read gives (a refused `[Node]
    /// ModelsDir`) to `notes`, in place of stderr ([`StderrNotes`]). Apart from
    /// the action log, which a read never writes.
    pub fn with_notes(mut self, notes: impl ActionLog + Send + Sync + 'static) -> Self {
        self.notes = Box::new(notes);
        self
    }

    /// This manager resolving an instance's or a model profile's engine from the llama.cpp and
    /// Strata config folders `llama` and `strata`, in place of the production folders
    /// ([`crate::paths::engine_config_dir_of`]): the manager's own reads and writes of those
    /// folders go through them. The launch-time resolvers that read through other global paths
    /// (`profile_file_of`, `assignment_files`, `engine_has_rocm`, `render_of_id` and
    /// `launch_render`) still read the production folders.
    pub fn with_engine_dirs(
        mut self,
        llama: std::path::PathBuf,
        strata: std::path::PathBuf,
    ) -> Self {
        self.engine_dirs = Some((llama, strata));
        self
    }

    /// The config folder of `engine`: the folders [`Self::with_engine_dirs`] handed, else the
    /// production ones.
    pub(super) fn engine_dir(&self, engine: Engine) -> std::path::PathBuf {
        match (&self.engine_dirs, engine) {
            (Some((llama, _)), Engine::LlamaCpp) => llama.clone(),
            (Some((_, strata)), Engine::Strata) => strata.clone(),
            (None, _) => crate::paths::engine_config_dir_of(engine),
        }
    }

    /// [`Self::engine_dir`] as the function the free helpers take.
    pub(super) fn dirs(&self) -> impl Fn(Engine) -> std::path::PathBuf + '_ {
        move |engine| self.engine_dir(engine)
    }

    /// The engine the instance `id` runs (S6c, `ARCHITECTURE.md`, "S6 decisions" 7): Strata when
    /// Strata's record holds a section of that id, llama.cpp otherwise, so an id the record does not
    /// hold reads as llama.cpp's, whose verbs refuse it as they always did.
    fn instance_engine(&self, id: &str) -> Result<Engine, ManagerError> {
        pai_core::engine::instance_engine_in(&|engine| self.engine_dir(engine), id)
            .map_err(|e| ManagerError::Io(e.kind()))
    }

    /// The engine model profile `id` belongs to (S7m4, `pai_core::engine::model_profile_engine`),
    /// read from the folders [`Self::with_engine_dirs`] handed.
    fn model_engine(&self, id: &str) -> Result<Engine, ManagerError> {
        pai_core::engine::model_profile_engine_in(&|engine| self.engine_dir(engine), id)
            .map_err(|e| ManagerError::Io(e.kind()))
    }

    /// The engine of the instance `id` a verb names, after the id rule: llama.cpp's instance is
    /// one of its record ([`existing_id`]); a Strata instance is one of Strata's record, found by
    /// [`Self::instance_engine`] alone.
    fn instance_known(&self, id: &str) -> Result<Engine, ManagerError> {
        valid_id(id)?;
        let engine = self.instance_engine(id)?;
        if engine == Engine::LlamaCpp {
            existing_id(id)?;
        }
        Ok(engine)
    }

    /// This manager stopping its models-folder listing after `entries` entries
    /// visited, in place of [`MODELS_WALK_MAX_ENTRIES`].
    pub fn with_walk_max_entries(mut self, entries: usize) -> Self {
        self.walk_max_entries = entries;
        self
    }

    /// This manager drawing the 4 bytes of a new id from `random` (a seeded
    /// fake in a test), in place of the OS source.
    pub fn with_id_random(
        mut self,
        random: impl Fn() -> Option<[u8; 4]> + Send + Sync + 'static,
    ) -> Self {
        self.id_random = Box::new(random);
        self
    }

    /// The 32 secret bytes of an API key drawn from `random` (a test's seeded
    /// source; the default is [`os_key_random`]).
    pub fn with_key_random(
        mut self,
        random: impl Fn() -> Option<[u8; 32]> + Send + Sync + 'static,
    ) -> Self {
        self.key_random = Box::new(random);
        self
    }

    /// This manager removing a discard's staging folder through `remover`, in
    /// place of removing the folder itself; the discard holds the jobs lock
    /// while the remover runs (CM6n 2), and `remover` sees it held. A test
    /// wires one; the daemon keeps the default.
    #[cfg(not(windows))]
    pub fn with_staging_remover(mut self, remover: super::download::StagingRemover) -> Self {
        self.staging_remover = remover;
        self
    }

    /// On Windows there is no job (the verbs answer `not-on-this-os`), so a
    /// wired remover is dropped there too (CM3 9, as `with_download_child`).
    #[cfg(windows)]
    pub fn with_staging_remover<Rem>(self, _remover: Rem) -> Self {
        self
    }

    pub fn service(&self) -> &S {
        &self.service
    }

    pub fn authority(&self) -> &A {
        &self.authority
    }

    pub fn resolver(&self) -> &R {
        &self.resolver
    }

    /// The instance ids, `paths::instance_ids()`.
    pub fn list_instances(&self) -> Vec<String> {
        crate::paths::instance_ids()
    }

    /// The unit state of instance `id`: a valid id is enough, so a unit whose
    /// file was deleted stays visible.
    pub fn status(&self, id: &str) -> Result<UnitState, ManagerError> {
        valid_id(id)?;
        self.service
            .status(self.instance_engine(id)?, id)
            .map_err(ManagerError::Service)
    }

    pub fn start<W: AsRequester>(&self, who: &W, id: &str) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Control)?;
            // CM5: the adoption of the cache folders runs before the service
            // manager is asked, so an instance never starts on a repository the
            // adoption was about to move. It never refuses the start.
            #[cfg(not(windows))]
            self.adopt_cache();
            self.start_unit(id)
        };
        let answer = run();
        self.record_action("start", id, Some(&who), &answer);
        answer
    }

    /// The checks of a start and the job, with no authorization and no cache adoption:
    /// [`Self::start`]'s, and the switcher's own.
    pub(super) fn start_unit(&self, id: &str) -> Result<(), ManagerError> {
        // The re-key check and the job are one step under `writing`: a
        // re-key writing its intent takes the lock too, so it cannot land
        // between them. The job only queues on Linux; on Windows it is the
        // SCM's start (no wait for the service to run), not a stop's wait.
        let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        self.rekeying_check(id)?;
        let engine = self.instance_engine(id)?;
        match engine {
            Engine::LlamaCpp => {
                existing_id(id)?;
                has_profiles(id)?;
            }
            Engine::Strata => {
                known_engine(engine.name())?;
                strata_judge_start(id)?;
            }
        }
        self.service
            .start(engine, id)
            .map_err(ManagerError::Service)
    }

    pub fn stop<W: AsRequester>(&self, who: &W, id: &str) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Control)?;
            valid_id(id)?;
            let engine = self.instance_engine(id)?;
            // Before the service is asked, so the switcher starts nothing against it.
            self.person_stopped(engine, id);
            self.service.stop(engine, id).map_err(ManagerError::Service)
        };
        let answer = run();
        self.record_action("stop", id, Some(&who), &answer);
        answer
    }

    pub fn restart<W: AsRequester>(&self, who: &W, id: &str) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Control)?;
            // CM5: the adoption of the cache folders runs before the service
            // manager is asked, so a restart never runs on a repository the
            // adoption was about to move. It never refuses the restart.
            #[cfg(not(windows))]
            self.adopt_cache();
            // The re-key check and the job are one step under `writing`: a
            // re-key writing its intent takes the lock too, so it cannot land
            // between them. The job only queues on Linux; on Windows it is the
            // SCM's start (no wait for the service to run), not a stop's wait.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            self.rekeying_check(id)?;
            let engine = self.instance_engine(id)?;
            match engine {
                Engine::LlamaCpp => {
                    existing_id(id)?;
                    has_profiles(id)?;
                }
                Engine::Strata => {
                    known_engine(engine.name())?;
                    strata_judge_start(id)?;
                }
            }
            self.service
                .restart(engine, id)
                .map_err(ManagerError::Service)
        };
        let answer = run();
        self.record_action("restart", id, Some(&who), &answer);
        answer
    }

    /// The contents of file `name`, None when it does not exist. An instance
    /// file needs the control authorization: no requester (a transport with
    /// no identity for the call) or a refused one is NotAuthorized, nothing
    /// read; the model profile files, [`ASSIGNMENTS_FILE`] and [`INSTANCES_FILE`]
    /// need none, and their
    /// text is read whole. A reader of an instance file who
    /// may not configure (asked without a prompt) gets `OpencodeApiKey`
    /// blanked ([`withhold_api_key`]). A request naming a principal is gated
    /// on that principal alone, whatever the file, and its read is never
    /// withheld: a member of `pai` may configure.
    pub fn read_file<W: AsRequester>(
        &self,
        who: Option<&W>,
        name: &str,
    ) -> Result<Option<pai_core::client::ManagerFile>, ManagerError> {
        let who = who.map(AsRequester::as_requester);
        let run = || -> Result<Option<pai_core::client::ManagerFile>, ManagerError> {
            // A request naming a principal is gated first, whatever the file:
            // the pair (the bff's account, a current member) is its only right.
            if let Some(who) = &who {
                self.gate_principal(who)?;
            }
            // [`ASSIGNMENTS_FILE`] and [`INSTANCES_FILE`] are served for
            // reading only: neither is a `ConfigFile`, so the gate below never
            // sees it and the write gate refuses it by name.
            let strata = strata_file(name);
            if strata.is_none() && config_file(name).is_none() && !read_only_file(name) {
                return Err(ManagerError::BadFileName);
            }
            let mut may_configure = true;
            let server = matches!(config_file(name), Some(ConfigFile::ServerProfile(_)))
                || strata
                    .as_deref()
                    .is_some_and(|file| file.starts_with("server@"));
            if server {
                match &who {
                    // Gated above: polkit is asked for neither action, and a
                    // member of `pai` may configure, so nothing is withheld.
                    Some(who) if who.principal.is_some() => {}
                    Some(who) => {
                        self.authorize(&who.caller, Action::Control)?;
                        may_configure = self
                            .authority
                            .is_authorized_quietly(&who.caller, Action::Configure);
                    }
                    None => return Err(ManagerError::NotAuthorized),
                }
            }
            let path = match &strata {
                // The tags are read where they are written: the node's one file on a tree
                // with the record.
                Some(file) if file == MODEL_TAGS_FILE => tags_file_in(&self.dirs(), Engine::Strata),
                Some(file) => self.engine_dir(Engine::Strata).join(file),
                None if name == MODEL_TAGS_FILE => tags_file_in(&self.dirs(), Engine::LlamaCpp),
                None => file_path(&self.dirs(), name)?,
            };
            match std::fs::read_to_string(path) {
                Ok(text) if may_configure => Ok(Some(pai_core::client::ManagerFile {
                    text,
                    withheld: false,
                })),
                Ok(text) => Ok(Some(withhold_api_key(&text))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(ManagerError::Io(e.kind())),
            }
        };
        let answer = run();
        self.record_action("read_file", name, who.as_ref(), &answer);
        answer
    }

    /// Replace file `name` atomically, creating the directory. A
    /// `server@<profile>.ini` is a server profile, not an instance: the
    /// instances are the sections of `instances.ini`, and no write of a file
    /// adds one. With `keep_api_key`, an instance file keeps the
    /// `OpencodeApiKey` its current file holds ([`keep_held_api_key`]); the
    /// checks run on the text written.
    pub fn write_file<W: AsRequester>(
        &self,
        who: &W,
        name: &str,
        contents: &str,
        keep_api_key: bool,
    ) -> Result<(), ManagerError> {
        self.write_guarded(who, name, "write_file", |file, engine| {
            refuse_strata_held(&self.dirs(), engine, file)?;
            judge_header_lines(file, engine, contents)?;
            if matches!(file, ConfigFile::ModelProfiles) {
                return self.save_record_file(contents).map(|_| ());
            }
            if engine == Engine::Strata {
                return self.check_and_write_strata(file, name, contents);
            }
            let kept;
            let contents = match file {
                ConfigFile::ServerProfile(_) if keep_api_key => {
                    // An unreadable file says nothing about the key: refused,
                    // since writing the text as sent could erase it.
                    let held = match std::fs::read_to_string(file_path(&self.dirs(), name)?) {
                        Ok(t) => crate::server_cfg::from_text(&t).opencode_api_key,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                        Err(e) => return Err(ManagerError::Io(e.kind())),
                    };
                    match held {
                        Some(key) => {
                            kept = keep_held_api_key(contents, &key);
                            kept.as_str()
                        }
                        None => contents,
                    }
                }
                _ => contents,
            };
            self.check_and_write(file, name, contents, MODEL_FILES_JUDGE, PLACEMENT_JUDGE)
                // The plain write answers nothing: its caller sent no read to
                // compare, so no client is waiting on the states of the render
                // (IP3c).
                .map(|_| ())
        })
    }

    /// Replace file `name` only while it still holds `expected`, the whole
    /// text its caller read, byte for byte: equal bytes run `write_file`'s
    /// checks and write, a file that is missing or holds other bytes is
    /// [`ManagerError::Changed`] with nothing written. No `keep_api_key`: the
    /// caller sent the file as it read it, key line included. The principal and
    /// right gates run first, as `write_file`'s, and the compare runs
    /// under the same `writing` lock as the write. The write answers the states
    /// it left ([`Affected`], IP3c): the page that saved a model, a server or an
    /// instance profile reads them to offer the restart.
    pub fn write_file_if<W: AsRequester>(
        &self,
        who: &W,
        name: &str,
        contents: &str,
        expected: &str,
    ) -> Result<Affected, ManagerError> {
        self.write_guarded(who, name, "write_file_if", |file, engine| {
            refuse_strata_held(&self.dirs(), engine, file)?;
            // The compare is the first thing under the lock, before any check
            // of `contents`: `expected` is the whole text the caller read, so
            // other bytes mean its read is stale and the write is refused.
            match std::fs::read_to_string(file_path(&self.dirs(), name)?) {
                Ok(text) if text == expected => {
                    judge_header_lines(file, engine, contents)?;
                    if matches!(file, ConfigFile::ModelProfiles) {
                        return self
                            .save_record_file(contents)
                            .and_then(|pass| Ok(self.affected_of(&pass, self.drift_running()?)));
                    }
                    if engine == Engine::Strata {
                        return self.strata_save(file, name, contents);
                    }
                    self.check_and_write(file, name, contents, MODEL_FILES_JUDGE, PLACEMENT_JUDGE)
                        // The compare-and-swap answers the states it left: its
                        // caller read the file and is waiting on the rows
                        // ([`Affected`], IP3c), read from the pass this write
                        // ran.
                        .and_then(|pass| Ok(self.affected_of(&pass, self.drift_running()?)))
                }
                Ok(_) => Err(ManagerError::Changed),
                // A file that is not there is the same refusal: the caller's
                // read has nothing to match. A read that failed for another
                // reason says nothing about the bytes, so it is refused as
                // `write_file`'s read of the held key is: writing blind could
                // replace text the caller never saw.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(ManagerError::Changed),
                Err(e) => Err(ManagerError::Io(e.kind())),
            }
        })
    }

    /// The shape every write of a served file has, the one `write_file` and
    /// `write_file_if` share: the gate of `who` (its principal first, polkit
    /// only for a call of the caller's own), asking `tune` for `models.ini`
    /// and `configure` for every other served file (ARCHITECTURE.md
    /// "Unattended clients"), the name, `body` with that file under the
    /// `writing` lock, and one action record under `action` for the whole
    /// call, done or refused. A refused gate or name reads nothing, so it
    /// writes nothing: the name is parsed, never read from disk, before the
    /// gate.
    fn write_guarded<W: AsRequester, F, T>(
        &self,
        who: &W,
        name: &str,
        action: &str,
        body: F,
    ) -> Result<T, ManagerError>
    where
        F: FnOnce(&ConfigFile, Engine) -> Result<T, ManagerError>,
    {
        let who = who.as_requester();
        let run = || -> Result<T, ManagerError> {
            let (engine, kind) = match config_file(name) {
                Some(file) => (Engine::LlamaCpp, Some(file)),
                None => (Engine::Strata, strata_config_file(name)),
            };
            let right = match &kind {
                Some(ConfigFile::Models) | Some(ConfigFile::ModelProfiles) => Action::Tune,
                _ => Action::Configure,
            };
            self.authorize_as(&who, right)?;
            let file = kind.ok_or(ManagerError::BadFileName)?;
            // Only the migration writes the first record (NB5).
            if matches!(file, ConfigFile::ModelProfiles) && !record_mode() {
                return Err(ManagerError::BadFileName);
            }
            // S7m3, decision 9: a Strata write needs the install's folder, so no file of
            // Strata's is created where the engine is not installed.
            if engine == Engine::Strata && crate::paths::strata_install_dir().is_none() {
                return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                    key: "not-on-this-os",
                    values: Vec::new(),
                }));
            }
            // The two files the model data model retires (`ARCHITECTURE.md`,
            // "Instance profiles"): the instance profiles and their entry
            // sections are the model list, and the record is the address, so
            // `assignments.ini` and the file of the switched-off model profiles
            // are read by nobody, and the manager's start removes them. A client
            // reads them and never writes them: `config_file` answers no served
            // file for `assignments.ini`, and the switched-off file is the
            // served file that is retired.
            if name == MODELS_DISABLED_FILE {
                return Err(ManagerError::BadFileName);
            }
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            body(&file, engine)
        };
        let answer = run();
        self.record_action(action, name, Some(&who), &answer);
        answer
    }

    /// The checks `contents` must pass for `file`, and the atomic write of it:
    /// [`check_contents`], the address check of an instance file, then the
    /// write, creating the directory, then the render of every instance from
    /// what is on disk now. Taken under the `writing` lock, by the body of
    /// [`Self::write_guarded`], so the compare of a compare-and-swap, the write
    /// it authorizes and the renders it causes are one atomic step.
    ///
    /// `judge_model_files` is [`MODEL_FILES_JUDGE`] for every write, and
    /// [`MODEL_FILES_SKIP`] for the create of a model profile, whose section is
    /// listed in no entry: the model file it names is judged when an entry lists
    /// it. `judge_placement` is [`PLACEMENT_JUDGE`] for the save of a pool, and
    /// [`PLACEMENT_SKIP`] for the create and the delete, which judge the
    /// section they write and leave the sections they do not.
    /// K1 (ARCHITECTURE.md "(11)", (b)): the projector rule on the sections of a
    /// pool write that change the pool on disk, the node's models folder the root
    /// of the derived paths.
    fn check_projectors(&self, contents: &str) -> Result<(), pai_core::checks::Refusal> {
        let old = std::fs::read_to_string(self.engine_dir(Engine::LlamaCpp).join("models.ini"))
            .unwrap_or_default();
        pai_core::checks::projector_binding_changes(
            contents,
            &old,
            std::path::Path::new(&self.models_dir()),
        )
    }

    fn check_and_write(
        &self,
        file: &ConfigFile,
        name: &str,
        contents: &str,
        judge_model_files: bool,
        judge_placement: bool,
    ) -> RenderPass {
        let kept;
        // NB5: on a tree with the record the forms hold no name and no neutral key: the neutral
        // rules come first, and the held names are the record's, not the form's.
        let migrated = matches!(file, ConfigFile::Models) && record_mode();
        if migrated {
            pai_core::model_pool::check_form(Engine::LlamaCpp, contents)
                .map_err(ManagerError::Invalid)?;
        }
        let contents = match file {
            ConfigFile::ServerProfile(_) => {
                kept = keep_held_names(&self.dirs(), file, name, contents)?;
                kept.as_str()
            }
            ConfigFile::Models if !migrated => {
                kept = keep_held_names(&self.dirs(), file, name, contents)?;
                kept.as_str()
            }
            ConfigFile::Models | ConfigFile::ModelsDisabled | ConfigFile::ModelProfiles => contents,
        };
        check_contents(
            &self.dirs(),
            file,
            contents,
            judge_model_files,
            judge_placement,
        )
        .map_err(ManagerError::Invalid)?;
        // CM4 rule 6: the download-key refusal (inside check_contents) comes
        // before the projector pair, so a save holding a download key is
        // refused that key, not the pair's judge.
        if matches!(file, ConfigFile::Models) {
            self.check_projectors(contents)
                .map_err(ManagerError::Invalid)?;
        }
        if let ConfigFile::ServerProfile(id) = file {
            self.check_address(id, contents)?;
        }
        let dir = self.engine_dir(Engine::LlamaCpp);
        let io = |e: std::io::Error| ManagerError::Io(e.kind());
        std::fs::create_dir_all(&dir).map_err(io)?;
        write_served_file(&dir.join(name), file, contents, &*self.group).map_err(io)?;
        // The write stands whatever the renders do: the render runs past a
        // failure, and the caller is told the first IO failure in id order. A
        // pair the fit check refused is not the write's failure: the save
        // landed, that instance kept its last good pair, and the rows report it
        // (IP3c). The pass's rows go to the caller: the save that ran this write
        // answers them, and renders nothing a second time.
        // A pool write drops the tags of the profiles it dropped, in this call;
        // a failed prune is the write's answer after the pool write landed.
        let pruned = match file {
            ConfigFile::Models => self.prune_model_tags(contents).map_err(io),
            _ => Ok(()),
        };
        let pass = self.render_pass();
        pruned.and(pass)
    }

    /// Strata's save of `strata/models.ini` or `strata/server@<id>.ini` (S7m3, ARCHITECTURE.md
    /// "Strata as the second engine", (8) decision 4): the checks and the write of
    /// [`Self::check_and_write_strata`], then the answer, the active Strata instances the save
    /// moved.
    fn strata_save(
        &self,
        file: &ConfigFile,
        name: &str,
        contents: &str,
    ) -> Result<Affected, ManagerError> {
        // Read before anything is written: a record that cannot be read refuses the save with
        // nothing written (S7m3.12), so no save lands that cannot name its running instances.
        read_record(&self.engine_dir(Engine::Strata).join(INSTANCES_FILE))
            .map_err(|e| ManagerError::Io(e.kind()))?;
        self.check_and_write_strata(file, name, contents)?;
        Ok(Affected {
            running: self.strata_running_touched()?,
            not_converged: Vec::new(),
        })
    }

    /// The checks of a Strata file write, then its atomic write (S7m3, decisions 4 and 9), under
    /// the `writing` lock its caller holds: `keep_held_names` first, as llama.cpp's save runs it;
    /// a server profile through `server_from_ini` against the installed backends; a pool through
    /// `models_file` against the pool on disk, then the prune of Strata's tags. No render: Strata
    /// has none (S6 decision 2).
    fn check_and_write_strata(
        &self,
        file: &ConfigFile,
        name: &str,
        contents: &str,
    ) -> Result<(), ManagerError> {
        let io = |e: std::io::Error| ManagerError::Io(e.kind());
        let migrated = matches!(file, ConfigFile::Models) && record_mode();
        if migrated {
            pai_core::model_pool::check_form(Engine::Strata, contents)
                .map_err(ManagerError::Invalid)?;
        }
        let kept = if migrated {
            contents.to_string()
        } else {
            keep_held_names(&self.dirs(), file, name, contents)?
        };
        let contents = kept.as_str();
        match file {
            ConfigFile::ServerProfile(_) => check_strata_server_text(contents)?,
            ConfigFile::Models => {
                let old = read_models_form_of(&self.dirs(), Engine::Strata)?;
                pai_core::strata_cfg::models_file(contents, &old).map_err(ManagerError::Invalid)?;
            }
            ConfigFile::ModelsDisabled | ConfigFile::ModelProfiles => {
                return Err(ManagerError::BadFileName)
            }
        }
        let dir = self.engine_dir(Engine::Strata);
        make_config_dir(&dir).map_err(io)?;
        write_served_file(
            &file_path(&self.dirs(), name)?,
            file,
            contents,
            &*self.group,
        )
        .map_err(io)?;
        if matches!(file, ConfigFile::Models) {
            self.prune_strata_tags(contents).map_err(io)?;
        }
        Ok(())
    }

    /// Drops from Strata's `model-tags.ini` the sections of the model profiles Strata's pool `pool`
    /// no longer holds (S7m3, decision 4). llama.cpp's record is not touched. A record with no
    /// orphan is not written. The caller holds the `writing` lock. It runs after the pool write, so
    /// a failure here leaves the new pool with stale tags; the next pool save prunes them.
    fn prune_strata_tags(&self, pool: &str) -> std::io::Result<()> {
        let path = tags_file_in(&self.dirs(), Engine::Strata);
        let record = read_record(&path)?;
        let pruned = pai_core::model_tags::prune(&record, &self.prune_basis(Engine::Strata, pool));
        if pruned == record {
            return Ok(());
        }
        write_served_file(&path, &ConfigFile::Models, &pruned, &*self.group)
    }

    /// The active Strata instances a save of Strata's file moved (`ARCHITECTURE.md` (10), "The
    /// drift read of a Strata row", item 5), in the record's order, read from the files the save
    /// left: those whose unit is Active and whose `applied` digest differs from the digest of the
    /// inputs now. `notConverged` has no Strata twin: Strata has no fit check.
    fn strata_running_touched(&self) -> Result<Vec<String>, ManagerError> {
        // The save has landed when this runs: an unreadable record lists no running instance, as
        // `strata_server_rows` reads it, never failing the answer.
        let record =
            read_record(&self.engine_dir(Engine::Strata).join(INSTANCES_FILE)).unwrap_or_default();
        let interfaces = bind_interfaces(&(self.interfaces)());
        Ok(pai_core::ini::parse_sections(&record)
            .into_iter()
            .map(|section| section.id)
            .filter(|id| {
                self.service
                    .status(Engine::Strata, id)
                    .is_ok_and(|state| state == UnitState::Active)
                    && strata_moved(id, &interfaces)
            })
            .collect())
    }

    /// Whether instance `id` starts when the system starts. No authorization,
    /// like `status`; a valid id that is not a section of the record
    /// (`instances.ini`) is NoInstance.
    pub fn boot_enabled(&self, id: &str) -> Result<bool, ManagerError> {
        let engine = self.instance_known(id)?;
        self.service
            .boot_enabled(engine, id)
            .map_err(ManagerError::Service)
    }

    /// NS7a: switch the gateway's unit on and off (ARCHITECTURE.md
    /// "SetGatewayEnabled"): the configure authorization first, a non-member
    /// and the gateway's own account refused with nothing called, then the
    /// unit's state, a unit the service manager does not have
    /// (`not-found`) refused `gateway-not-installed` for both directions.
    /// On: the failed state reset, the unit enabled, the manager reloaded,
    /// the unit started; off: the unit stopped, disabled, the manager
    /// reloaded. A failing step ends the sequence with the service
    /// manager's error; the one exception is systemd's `NoSuchUnit` for a
    /// unit it has unloaded (the reset then has nothing to reset), answered
    /// ok. Every call, done or refused, is one
    /// record of the action log, never a value. The `writing` lock, taken as
    /// [`Self::set_node_setting`] takes it, keeps an on and an off from
    /// interleaving their steps.
    pub fn set_gateway_enabled<W: AsRequester>(
        &self,
        who: &W,
        on: bool,
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            if self
                .components
                .state(Component::Gateway)
                .map_err(ManagerError::Service)?
                .is_none()
            {
                return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                    key: "gateway-not-installed",
                    values: vec![],
                }));
            }
            let step = |answer: Result<(), ServiceError>| answer.map_err(ManagerError::Service);
            if on {
                step(self.components.reset_failed(Component::Gateway))?;
                step(self.components.enable(Component::Gateway))?;
                step(self.components.reload())?;
                step(self.components.start(Component::Gateway))?;
            } else {
                step(self.components.stop(Component::Gateway))?;
                step(self.components.disable(Component::Gateway))?;
                step(self.components.reload())?;
            }
            Ok(())
        };
        let answer = run();
        self.record_action("set_gateway_enabled", "gateway", Some(&who), &answer);
        answer
    }

    /// NS4: writes one of the framework's own settings, `key` one of the
    /// closed list's names ([`pai_core::node_settings::Setting`]), `value` the
    /// new value (an empty one removes the line, the default then applying;
    /// the one exception is NS5a's `web.listen`, whose empty value writes the
    /// install's address) and `expected` the value the caller read (the file's
    /// own line, `""` for none): another value now is [`ManagerError::Changed`]
    /// with nothing written. `web.listen`, `gateway.listen`,
    /// `node.engine-ports`, `node.models-dir` and `web.session-idle` are the
    /// settings this manager writes, and GQ2b's one setting `gateway` ([`pai_core::node_settings::GATEWAY`],
    /// not in the closed list until its row joins `NodeSettings`): a
    /// `gateway.listen` save try-restarts an active gateway, an
    /// inactive one stays stopped, a `node.models-dir` save probes the folder
    /// as the instance account (NS6a), and a save whose value is the file's own
    /// line probes nothing (the component holds that address itself). Every
    /// call, done or refused, is one record of the action log, never the value.
    pub fn set_node_setting<W: AsRequester>(
        &self,
        who: &W,
        key: &str,
        value: &str,
        expected: &str,
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            // GQ2b: the one setting `gateway`, the address and the four figures
            // of `gateway.ini` in one save ([`Self::set_gateway`]).
            if key == pai_core::node_settings::GATEWAY {
                return self.set_gateway(value, expected);
            }
            match pai_core::node_settings::Setting::from_name(key) {
                Some(pai_core::node_settings::Setting::GatewayListen) => {
                    self.set_gateway_listen(value, expected)
                }
                Some(pai_core::node_settings::Setting::WebListen) => {
                    self.set_web_listen(&who, value, expected)
                }
                Some(pai_core::node_settings::Setting::EnginePorts) => {
                    self.set_engine_ports(value, expected)
                }
                Some(pai_core::node_settings::Setting::ModelsDir) => {
                    self.set_models_dir(value, expected)
                }
                Some(pai_core::node_settings::Setting::WebSessionIdle) => {
                    self.set_session_idle(value, expected)
                }
                // A name the closed list holds no: the key's refusal, nothing
                // written. A new setting of the list is a compile error here
                // until its arm is written.
                None => Err(one_value_refusal("node-setting-unknown", key)),
            }
        };
        let answer = run();
        self.record_action("set_node_setting", key, Some(&who), &answer);
        answer
    }

    /// The `gateway.listen` write of [`Self::set_node_setting`], under the
    /// `writing` lock: `gateway.ini` read, a new value judged with
    /// [`judge_component_listen`] (an address the node gives nowhere else,
    /// ARCHITECTURE.md "The checks of an address") and `expected` judged against
    /// the file's own line, the probe on the new address just before the one
    /// line is written over the file's text, and an active gateway
    /// try-restarted after it. No `gateway.ini` is `gateway-not-installed`, and
    /// no file is created for it. A value of the `{"bind", "port"}` form (BL2)
    /// runs [`Self::set_gateway_listen_choice`] instead.
    fn set_gateway_listen(&self, value: &str, expected: &str) -> Result<(), ManagerError> {
        let path = crate::paths::system_config_dir().join("gateway.ini");
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                    key: "gateway-not-installed",
                    values: vec![],
                }))
            }
            Err(e) => return Err(ManagerError::Io(e.kind())),
        };
        if value.starts_with('{') {
            return self.set_gateway_listen_choice(&text, &path, value, expected);
        }
        let current = listen_line(&text, "Gateway").unwrap_or_default();
        // The value's address is judged first, whatever the file now holds: a
        // value the node gives elsewhere is the refusal, not a stale comparison.
        // The file's own line judges nothing: the component holds that address
        // itself. The empty value removes the line and the default then
        // applies, so the default is judged as any value (NS4b), and nothing
        // is probed for it: the file's current line, if any, is the
        // component's own.
        let new_addr = if value.is_empty() {
            judge_component_listen(
                Component::Gateway,
                &pai_core::gateway_cfg::DEFAULT_LISTEN.to_string(),
            )?;
            None
        } else if value == current {
            None
        } else {
            Some(judge_component_listen(Component::Gateway, value)?)
        };
        // The revision (BL2, BL2b D3): the current `expected` is the section's
        // revision or one of the older forms (the file's text, its own `Listen`
        // line while it holds no `Bind`). Another value is `Changed`.
        if !listen_expected_current(&text, "Gateway", &current, expected) {
            return Err(ManagerError::Changed);
        }
        // The probe, before the write: bind the new address and close it at
        // once; a bind that fails is the address busy or not this machine's.
        // When the new port is the component's own (its effective address, the
        // file's line or its default when it has none), the new IP is probed
        // on port 0 instead: the port is held by the component itself, and on
        // Linux a listening 127.0.0.1:P makes a bind of 0.0.0.0:P fail (rule 5
        // of "The checks of an address").
        if let Some(addr) = new_addr {
            let held = pai_core::gateway_cfg::listen_at(&path);
            let probe = probe_address(addr, held);
            if !(self.bind_probe)(probe, held) {
                return Err(one_value_refusal("node-listen-unavailable", value));
            }
        }
        let mut written = pai_core::node_settings::apply(
            &text,
            pai_core::node_settings::Setting::GatewayListen,
            value,
        );
        // The literal form is the way back to an earlier single address (BL2):
        // the bind form's `Bind` and `Port` go with the `Listen` line, so the
        // file holds one address again and its reader reads it.
        written = pai_core::ini::text::remove_key(&written, "Gateway", "Bind");
        let written = pai_core::ini::text::remove_key(&written, "Gateway", "Port");
        super::rekey::write_whole(&path, &written, None, super::rekey::POOL_MODE)
            .map_err(|e| ManagerError::Io(e.kind()))?;
        if let Ok(Some(UnitState::Active)) = self.components.state(Component::Gateway) {
            self.components
                .try_restart(Component::Gateway)
                .map_err(ManagerError::Service)?;
        }
        Ok(())
    }

    /// The `web.listen` write of [`Self::set_node_setting`], under the
    /// `writing` lock (NS5a): `bff.ini` read (none, the text is empty, and the
    /// write creates the file), a new value judged with
    /// [`judge_component_listen`] (an address the node gives nowhere else,
    /// ARCHITECTURE.md "The checks of an address") and `expected` judged
    /// against the file's own line, the probe on the new address just before
    /// the one line is written over the file's text, and the web service
    /// restarted after a grace on a thread of its own
    /// ([`Self::schedule_component_restart`]), the save answering before it.
    /// An empty value writes the install's address
    /// ([`pai_core::bff_cfg::INSTALL_LISTEN`]), judged and probed as that
    /// value; a value equal to the file's line writes and restarts nothing (the
    /// component holds that address itself). A value of the `{"bind", "port"}`
    /// form (BL2) runs [`Self::set_web_listen_choice`] instead.
    fn set_web_listen(
        &self,
        who: &Requester,
        value: &str,
        expected: &str,
    ) -> Result<(), ManagerError> {
        let path = pai_core::bff_cfg::config_path();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(ManagerError::Io(e.kind())),
        };
        if value.starts_with('{') {
            return self.set_web_listen_choice(who, &text, &path, value, expected);
        }
        let current = listen_line(&text, "Bff").unwrap_or_default();
        // The value's address is judged first, whatever the file now holds: a
        // value the node gives elsewhere is the refusal, not a stale
        // comparison. An empty value is the install's address, not the line's
        // removal (the one setting whose empty value writes a line, NS5a), so
        // the install's address is what is judged, written and probed.
        let write_value = if value.is_empty() {
            pai_core::bff_cfg::INSTALL_LISTEN.to_string()
        } else {
            value.to_string()
        };
        let new_addr = judge_component_listen(Component::Bff, &write_value)?;
        // The revision (BL2, BL2b D3): the current `expected` is the section's
        // revision or one of the older forms (the file's text, its own `Listen`
        // line while it holds no `Bind`). Another value is `Changed`.
        if !listen_expected_current(&text, "Bff", &current, expected) {
            return Err(ManagerError::Changed);
        }
        if write_value == current {
            // The component holds that address itself: nothing written,
            // nothing restarted.
            return Ok(());
        }
        // The probe, before the write: as in `set_gateway_listen`, the new IP
        // on port 0 when the new port is the component's own, judged against
        // its effective address (the file's line, else its default).
        let held = pai_core::bff_cfg::listen_at(&path);
        let probe = probe_address(new_addr, held);
        if !(self.bind_probe)(probe, held) {
            return Err(one_value_refusal("node-listen-unavailable", &write_value));
        }
        let mut written = pai_core::node_settings::apply(
            &text,
            pai_core::node_settings::Setting::WebListen,
            &write_value,
        );
        // The literal form is the way back to an earlier single address (BL2):
        // the bind form's `Bind` and `Port` go with the `Listen` line, so the
        // file holds one address again and its reader reads it.
        written = pai_core::ini::text::remove_key(&written, "Bff", "Bind");
        let written = pai_core::ini::text::remove_key(&written, "Bff", "Port");
        std::fs::create_dir_all(crate::paths::system_config_dir())
            .map_err(|e| ManagerError::Io(e.kind()))?;
        write_web_ini(&path, &written).map_err(|e| ManagerError::Io(e.kind()))?;
        self.schedule_component_restart(who.clone(), Component::Bff);
        Ok(())
    }

    /// BL2: the `gateway.listen` save of a `{"bind", "port"}` choice, under
    /// the `writing` lock: [`Self::judge_listen_choice`] judges the value,
    /// [`Self::probe_bind_choice`] every address the choice resolves to, and
    /// the write removes `Listen` and sets `Bind` and `Port` over the file's
    /// text ([`bind_form`]); an active gateway is try-restarted after it, as
    /// the literal form's save is.
    fn set_gateway_listen_choice(
        &self,
        text: &str,
        path: &std::path::Path,
        value: &str,
        expected: &str,
    ) -> Result<(), ManagerError> {
        let current = listen_line(text, "Gateway").unwrap_or_default();
        let (bind, port) = self.judge_listen_choice(Component::Gateway, "Gateway", value, text)?;
        // The revision (BL2, BL2b D3): the current `expected` is the section's
        // revision or one of the older forms (the file's text, its own `Listen`
        // line while it holds no `Bind`). Another value is `Changed`.
        if !listen_expected_current(text, "Gateway", &current, expected) {
            return Err(ManagerError::Changed);
        }
        self.probe_bind_choice(&bind, port, pai_core::gateway_cfg::listen_at(path))?;
        let written = bind_form(text, "Gateway", &bind, port);
        super::rekey::write_whole(path, &written, None, super::rekey::POOL_MODE)
            .map_err(|e| ManagerError::Io(e.kind()))?;
        if let Ok(Some(UnitState::Active)) = self.components.state(Component::Gateway) {
            self.components
                .try_restart(Component::Gateway)
                .map_err(ManagerError::Service)?;
        }
        Ok(())
    }

    /// The `gateway` write of [`Self::set_node_setting`] (GQ2b, GW5c, GQ7b,
    /// ARCHITECTURE.md "Waiting for a place"), under the `writing` lock: the
    /// gateway's address, its five figures, the keepalive switch and its
    /// three figures, and the switching figures
    /// ([`pai_core::gateway_cfg::SWITCH_KEYS`]), in one save of
    /// `gateway.ini`. The value is a JSON
    /// object of `bind`, `port`, `inFlight`, `queueLength`, `queueWait`,
    /// `bodySize`, `affinityTtl`, `keepalive`, `keepaliveIdle`,
    /// `keepaliveInterval`, `keepaliveCount` and the switching members, every
    /// member optional: absent keeps the file's line, `null`
    /// removes it, a value sets it; `bind` and `port` come together or not at
    /// all. In order, nothing written before the last step: no `gateway.ini`
    /// is `gateway-not-installed`; the value's shape
    /// ([`parse_gateway_value`], the switch judged there); the address, when
    /// present and not the file's own choice, judged as
    /// [`Self::judge_listen_choice`] judges a choice;
    /// the eight figures present, in the table's order, each with its own
    /// judge ([`pai_core::gateway_cfg::judge_in_flight`] and its twins), the
    /// first refusal answering, then the switching figures in their table's
    /// order; `expected` against the section revision
    /// ([`pai_core::gateway_cfg::setting_revision`]); the address probe
    /// ([`Self::probe_bind_choice`]), only when the address changes; the
    /// edited text written whole, every other byte kept ([`bind_form`] for the
    /// address, [`pai_core::ini::text`] for the member lines); and, unless
    /// only switching figures changed
    /// ([`pai_core::gateway_cfg::needs_restart`]), one try-restart of an
    /// active gateway, an inactive one staying stopped to run
    /// the new settings at its next start. A value equal to the file's lines
    /// writes nothing and restarts nothing.
    fn set_gateway(&self, value: &str, expected: &str) -> Result<(), ManagerError> {
        let path = crate::paths::system_config_dir().join("gateway.ini");
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                    key: "gateway-not-installed",
                    values: vec![],
                }))
            }
            Err(e) => return Err(ManagerError::Io(e.kind())),
        };
        let value = parse_gateway_value(value)?;
        // The address, when present and not the file's own choice: the file's
        // own choice judges nothing, as the literal form's own line is
        // ([`Self::set_gateway_listen`]).
        let address = match &value.address {
            Some(Some((bind, port))) if !file_holds_choice(&text, bind, *port) => Some(
                self.judge_listen_pair(Component::Gateway, "Gateway", &text, bind, *port, || {
                    one_value_refusal("node-listen-invalid", &port.to_string())
                })?,
            ),
            _ => None,
        };
        // The eight figures, in the table's order: the first refusal answers,
        // its value the argument. The switch is judged at the parse
        // ([`parse_gateway_value`]), not here.
        let judges: [FigureEntry; 8] = [
            (value.in_flight, pai_core::gateway_cfg::judge_in_flight),
            (
                value.queue_length,
                pai_core::gateway_cfg::judge_queue_length,
            ),
            (value.queue_wait, pai_core::gateway_cfg::judge_queue_wait),
            (value.body_size, pai_core::gateway_cfg::judge_body_size),
            (
                value.affinity_ttl,
                pai_core::gateway_cfg::judge_affinity_ttl,
            ),
            (
                value.keepalive_idle,
                pai_core::gateway_cfg::judge_keepalive_idle,
            ),
            (
                value.keepalive_interval,
                pai_core::gateway_cfg::judge_keepalive_interval,
            ),
            (
                value.keepalive_count,
                pai_core::gateway_cfg::judge_keepalive_count,
            ),
        ];
        for (figure, judge) in judges {
            if let Some(Some(number)) = figure {
                judge(number).map_err(|key| {
                    ManagerError::Invalid(pai_core::checks::Refusal {
                        key,
                        values: vec![number.to_string()],
                    })
                })?;
            }
        }
        for (switch, held) in pai_core::gateway_cfg::SWITCH_KEYS.iter().zip(value.switch) {
            if let Some(Some(number)) = held {
                switch.judge(number).map_err(|key| {
                    ManagerError::Invalid(pai_core::checks::Refusal {
                        key,
                        values: switch.refusal_values(&number.to_string()),
                    })
                })?;
            }
        }
        // The revision: the section's setting lines as they are.
        if expected != pai_core::gateway_cfg::setting_revision(&text) {
            return Err(ManagerError::Changed);
        }
        // The probe, before the write, only when the address changes.
        if let Some((bind, port)) = &address {
            self.probe_bind_choice(bind, *port, pai_core::gateway_cfg::listen_at(&path))?;
        }
        // The write: `bind_form` for the address, the member lines set or
        // removed, every other byte kept. The figures as their numbers, the
        // switch (GQ7b) as its word `true` or `false`, in the table's order.
        let mut written = text.clone();
        if let Some((bind, port)) = &address {
            written = bind_form(&written, "Gateway", bind, *port);
        }
        if value.address == Some(None) {
            written = pai_core::ini::text::remove_key(&written, "Gateway", "Bind");
            written = pai_core::ini::text::remove_key(&written, "Gateway", "Port");
        }
        let line = |held: Option<Option<i64>>| held.map(|number| number.map(|n| n.to_string()));
        for (key, figure) in [
            ("InFlight", line(value.in_flight)),
            ("QueueLength", line(value.queue_length)),
            ("QueueWait", line(value.queue_wait)),
            ("BodySize", line(value.body_size)),
            ("AffinityTtl", line(value.affinity_ttl)),
            (
                "Keepalive",
                value.keepalive.map(|held| held.map(|b| b.to_string())),
            ),
            ("KeepaliveIdle", line(value.keepalive_idle)),
            ("KeepaliveInterval", line(value.keepalive_interval)),
            ("KeepaliveCount", line(value.keepalive_count)),
        ]
        .into_iter()
        .chain(
            pai_core::gateway_cfg::SWITCH_KEYS
                .iter()
                .zip(value.switch)
                .map(|(switch, held)| (switch.key, line(held))),
        ) {
            match figure {
                Some(Some(text)) => {
                    written = pai_core::ini::text::set_key(&written, "Gateway", key, &text);
                }
                Some(None) => {
                    written = pai_core::ini::text::remove_key(&written, "Gateway", key);
                }
                None => {}
            }
        }
        if written == text {
            // A value equal to the file's lines: nothing written, nothing
            // restarted.
            return Ok(());
        }
        super::rekey::write_whole(&path, &written, None, super::rekey::POOL_MODE)
            .map_err(|e| ManagerError::Io(e.kind()))?;
        if pai_core::gateway_cfg::needs_restart(&text, &written)
            && matches!(
                self.components.state(Component::Gateway),
                Ok(Some(UnitState::Active))
            )
        {
            self.components
                .try_restart(Component::Gateway)
                .map_err(ManagerError::Service)?;
        }
        Ok(())
    }

    /// BL2: the `web.listen` save of a `{"bind", "port"}` choice, under the
    /// `writing` lock: as [`Self::set_gateway_listen_choice`], the web service
    /// restarted after a grace on a thread of its own, as the literal form's
    /// save is ([`Self::schedule_component_restart`]), the save answering
    /// before it.
    fn set_web_listen_choice(
        &self,
        who: &Requester,
        text: &str,
        path: &std::path::Path,
        value: &str,
        expected: &str,
    ) -> Result<(), ManagerError> {
        let current = listen_line(text, "Bff").unwrap_or_default();
        let (bind, port) = self.judge_listen_choice(Component::Bff, "Bff", value, text)?;
        // The revision (BL2, BL2b D3): the current `expected` is the section's
        // revision or one of the older forms (the file's text, its own `Listen`
        // line while it holds no `Bind`). Another value is `Changed`.
        if !listen_expected_current(text, "Bff", &current, expected) {
            return Err(ManagerError::Changed);
        }
        self.probe_bind_choice(&bind, port, pai_core::bff_cfg::listen_at(path))?;
        let written = bind_form(text, "Bff", &bind, port);
        std::fs::create_dir_all(crate::paths::system_config_dir())
            .map_err(|e| ManagerError::Io(e.kind()))?;
        write_web_ini(path, &written).map_err(|e| ManagerError::Io(e.kind()))?;
        self.schedule_component_restart(who.clone(), Component::Bff);
        Ok(())
    }

    /// BL2: the choice a `{"bind", "port"}` listen value holds, judged: the
    /// value parsed (a value that is no object of a string `bind` and a number
    /// `port` is `node-listen-invalid`, the key of a listen save whose value is
    /// no address) and the pair judged by [`Self::judge_listen_pair`].
    fn judge_listen_choice(
        &self,
        component: Component,
        section: &str,
        value: &str,
        text: &str,
    ) -> Result<(pai_core::bind::Bind, u16), ManagerError> {
        let invalid = || one_value_refusal("node-listen-invalid", value);
        let parsed: serde_json::Value = serde_json::from_str(value).map_err(|_| invalid())?;
        let bind = parsed
            .get("bind")
            .and_then(|bind| bind.as_str())
            .ok_or_else(invalid)?;
        let port = parsed
            .get("port")
            .and_then(|port| port.as_u64())
            .ok_or_else(invalid)?;
        self.judge_listen_pair(component, section, text, bind, port, invalid)
    }

    /// BL2: the pair a listen choice names, judged (GQ2b's `gateway` save
    /// calls it with the address its value names): the port through
    /// [`judge_component_listen`] as a synthetic literal `0.0.0.0:<port>` (the
    /// same rules as any listen save's port: 1024 up, not in the engines'
    /// range, held by no other component or instance) and the bind through
    /// [`pai_core::checks::bind_value`] (its grammar, the machine's
    /// interfaces, and the names the file's stored `Bind` already holds: an
    /// unplugged NIC blocks no port change). `invalid` is the refusal of a
    /// port that is no port (one outside u16), the caller's own argument for
    /// it: BL5s (brief 66 P3) names the port, not the JSON value.
    fn judge_listen_pair(
        &self,
        component: Component,
        section: &str,
        text: &str,
        bind: &str,
        port: u64,
        invalid: impl FnOnce() -> ManagerError,
    ) -> Result<(pai_core::bind::Bind, u16), ManagerError> {
        // The port, judged as any listen save's port: the synthetic literal
        // carries it through the same rules. The refusal that is no address
        // (a port below 1024, one outside u16) names the port, not the
        // synthetic literal and not the JSON value (BL5s, brief 66 P3): the
        // page and the CLI show the arguments, and the address the synthetic
        // literal names is one the user never chose.
        judge_component_listen(component, &format!("0.0.0.0:{port}")).map_err(
            |error| match error {
                ManagerError::Invalid(refusal) if refusal.key == "node-listen-invalid" => {
                    ManagerError::Invalid(pai_core::checks::Refusal {
                        key: refusal.key,
                        values: vec![port.to_string()],
                    })
                }
                other => other,
            },
        )?;
        // The bind choice, against the machine's interfaces and the names the
        // file's stored `Bind` already holds.
        let stored = record_key(text, section, "Bind").unwrap_or_default();
        pai_core::checks::bind_value(bind, &stored, &bind_interfaces(&(self.interfaces)()))
            .map_err(ManagerError::Invalid)?;
        let choice = pai_core::bind::parse(bind).map_err(ManagerError::Invalid)?;
        Ok((choice, u16::try_from(port).map_err(|_| invalid())?))
    }

    /// BL2: the probe of a `{"bind", "port"}` choice: every address the choice
    /// resolves to over the machine's interfaces, probed on the new port (as
    /// the literal form probes, the new IP on port 0 when the component holds
    /// the port itself, [`probe_address`]); one busy address refuses the whole
    /// choice, `node-listen-unavailable` naming the port and not the JSON value
    /// (BL5s, brief 66 P3), and nothing is written.
    fn probe_bind_choice(
        &self,
        bind: &pai_core::bind::Bind,
        port: u16,
        held: Option<std::net::SocketAddr>,
    ) -> Result<(), ManagerError> {
        for addr in pai_core::bind::resolve(bind, &bind_interfaces(&(self.interfaces)())) {
            let probe = probe_address(std::net::SocketAddr::new(addr, port), held);
            if !(self.bind_probe)(probe, held) {
                return Err(one_value_refusal(
                    "node-listen-unavailable",
                    &port.to_string(),
                ));
            }
        }
        Ok(())
    }

    /// NS5a: the restart a listen write schedules: after [`COMPONENT_GRACE`]
    /// the component is restarted on a thread of its own, and the outcome is a
    /// second action record, because the call that asked for it has already
    /// been answered (ARCHITECTURE.md "NS5 as designed on what NS4 built").
    /// Two saves within the grace give two restarts; that does no harm (a
    /// `RestartUnit` `replace` replaces a queued job, and the new process reads
    /// the newest file), so nothing deduplicates them. A thread that cannot be
    /// spawned changes nothing: the file is already written, and the record of
    /// the write stands.
    fn schedule_component_restart(&self, who: Requester, component: Component) {
        let components = self.components.clone();
        let log = self.action_log.clone();
        let grace = self.component_grace;
        // The restart thread carries no authority, so the account name is
        // resolved here and moved in with the rest of the record's facts.
        let account = self.authority.account_name(&who.caller);
        let target = match component {
            Component::Bff => BFF_NAME,
            Component::Gateway => GATEWAY_NAME,
        };
        let _ = std::thread::Builder::new()
            .name("component-restart".to_string())
            .spawn(move || {
                if !grace.is_zero() {
                    std::thread::sleep(grace);
                }
                let answer = components.restart(component).map_err(ManagerError::Service);
                log.record(&action_line(
                    "restart_component",
                    target,
                    Some(&who),
                    &answer,
                    account.as_deref(),
                ));
            });
    }

    /// The `node.engine-ports` write of [`Self::set_node_setting`], under the
    /// `writing` lock: `manager.ini` read (none, the text is empty), the new
    /// value judged (a pair of ports from 1024, holding neither component's
    /// port; an empty one, the line's removal, judged on the default range the
    /// engines then take their ports from), `expected` judged against its own
    /// line and the one line written. Nothing restarts: the range is read at
    /// the next create.
    fn set_engine_ports(&self, value: &str, expected: &str) -> Result<(), ManagerError> {
        let path = crate::paths::manager_ini();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(ManagerError::Io(e.kind())),
        };
        let current = pai_core::node_config::node_key(&text, "EnginePorts")
            .unwrap_or("")
            .to_string();
        if value.contains(['\n', '\r']) {
            return Err(one_value_refusal("engine-ports-invalid", value));
        }
        let range = if value.is_empty() {
            pai_core::node_config::DEFAULT_ENGINE_PORTS
        } else {
            pai_core::node_config::engine_ports(&format!("[Node]\nEnginePorts = {value}\n"))
                .map_err(ManagerError::Invalid)?
        };
        let system = crate::paths::system_config_dir();
        let held = [
            (
                BFF_NAME,
                pai_core::bff_cfg::listen_at(&system.join("bff.ini"))
                    .map(|addr| addr.port())
                    .unwrap_or(0),
            ),
            (
                GATEWAY_NAME,
                pai_core::gateway_cfg::listen_at(&system.join("gateway.ini"))
                    .map(|addr| addr.port())
                    .unwrap_or(0),
            ),
        ];
        pai_core::checks::engine_ports_hold_component(&range, &held)
            .map_err(ManagerError::Invalid)?;
        if current != expected {
            return Err(ManagerError::Changed);
        }
        let written = pai_core::node_settings::apply(
            &text,
            pai_core::node_settings::Setting::EnginePorts,
            value,
        );
        std::fs::create_dir_all(&system).map_err(|e| ManagerError::Io(e.kind()))?;
        super::rekey::write_whole(&path, &written, None, super::rekey::POOL_MODE)
            .map_err(|e| ManagerError::Io(e.kind()))?;
        Ok(())
    }

    /// The `web.session-idle` write of [`Self::set_node_setting`], under the
    /// `writing` lock: the value judged (minutes in the range; empty removes the
    /// line), `expected` judged against `bff.ini`'s own line and the one line
    /// written. Nothing restarts: the web service reads the line at each use.
    fn set_session_idle(&self, value: &str, expected: &str) -> Result<(), ManagerError> {
        use pai_core::bff_cfg::{SESSION_IDLE_MAX, SESSION_IDLE_MIN};
        let range = SESSION_IDLE_MIN..=SESSION_IDLE_MAX;
        if !value.is_empty() && !value.parse().is_ok_and(|n| range.contains(&n)) {
            return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                key: "session-idle-invalid",
                values: vec![
                    value.to_string(),
                    SESSION_IDLE_MIN.to_string(),
                    SESSION_IDLE_MAX.to_string(),
                ],
            }));
        }
        let path = pai_core::bff_cfg::config_path();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(ManagerError::Io(e.kind())),
        };
        if session_idle_line(&text).unwrap_or_default() != expected {
            return Err(ManagerError::Changed);
        }
        let written = pai_core::node_settings::apply(
            &text,
            pai_core::node_settings::Setting::WebSessionIdle,
            value,
        );
        if written == text {
            return Ok(());
        }
        std::fs::create_dir_all(crate::paths::system_config_dir())
            .map_err(|e| ManagerError::Io(e.kind()))?;
        write_web_ini(&path, &written).map_err(|e| ManagerError::Io(e.kind()))
    }

    /// The `node.models-dir` write of [`Self::set_node_setting`], under the
    /// `writing` lock (NS6a, NS6w, ARCHITECTURE.md "NS6 as designed on what NS4,
    /// NS5 and CM built"): the checks in order, each refusal writing nothing.
    /// An empty value removes the line with no probe (the default folder then
    /// applies at the next use, the way back always open); the value is judged
    /// by [`pai_core::checks::node_models_dir`], on Windows by the probe alone,
    /// whose text rule comes before any disk call; no download runs, the check
    /// and the write under one holding of the jobs lock taken after `writing`
    /// (the design's lock order), so a job either started before (and is
    /// running: refused busy) or starts after the write (reading the new
    /// folder); the folder is probed for the instances before the write;
    /// `expected` is judged against the file's own line; and the one line is
    /// written, every other byte kept. Nothing restarts: the folder is read at
    /// each use.
    fn set_models_dir(&self, value: &str, expected: &str) -> Result<(), ManagerError> {
        let path = crate::paths::manager_ini();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(ManagerError::Io(e.kind())),
        };
        let current = pai_core::node_config::node_key(&text, "ModelsDir")
            .unwrap_or("")
            .to_string();
        // Rule 1: an empty value removes the line, the default folder then
        // applying at the next use. No check, no busy, no probe: removing the
        // setting is always possible, the way back. A running job keeps the
        // folder it started in, so none blocks it.
        if value.is_empty() {
            if current != expected {
                return Err(ManagerError::Changed);
            }
            let written = pai_core::node_settings::apply(
                &text,
                pai_core::node_settings::Setting::ModelsDir,
                "",
            );
            return write_manager_ini(&path, &written);
        }
        // Rule 2: the value's rule: absolute, no `;`, `#` or control
        // character, an existing folder.
        #[cfg(not(windows))]
        let folder = pai_core::checks::node_models_dir(value).map_err(ManagerError::Invalid)?;
        // On Windows nothing asks the disk before the probe has judged the
        // text ([`super::windows::judge_models_folder`]).
        #[cfg(windows)]
        let folder = std::path::PathBuf::from(value);
        // Rule 3: no download running. The check and the write happen under
        // one holding of the jobs lock, taken after `writing` (the design's
        // lock order), and `start_download` reads its folder under this same
        // lock: a job either started before (and is running: refused busy) or
        // starts after the write (and reads the new folder).
        // Windows has no download jobs.
        #[cfg(not(windows))]
        let _jobs = {
            let jobs = self.download_jobs.lock().unwrap_or_else(|e| e.into_inner());
            if super::download::any_job_running(&jobs) {
                return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                    key: "node-models-dir-busy",
                    values: Vec::new(),
                }));
            }
            jobs
        };
        // Rule 4: the folder the instances can use, probed before the write:
        // the probe's refusal is the answer.
        self.models_dir_probe
            .probe(&folder)
            .map_err(ManagerError::Invalid)?;
        // Rule 5: `expected` against the file's own line.
        if current != expected {
            return Err(ManagerError::Changed);
        }
        // Rule 6: the one line written, every other byte kept. The jobs lock
        // is held through the write, so no job starts in between.
        let written = pai_core::node_settings::apply(
            &text,
            pai_core::node_settings::Setting::ModelsDir,
            value,
        );
        write_manager_ini(&path, &written)
    }

    /// Make instance `id` start when the system starts, or not: the
    /// configure authorization, asked first (systemd's own enabling asks for
    /// an administrator); a refused caller changes nothing.
    pub fn set_boot_enabled<W: AsRequester>(
        &self,
        who: &W,
        id: &str,
        enabled: bool,
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            self.rekeying_check(id)?;
            let engine = self.instance_known(id)?;
            if enabled {
                let record = read_record(&self.engine_dir(engine).join(INSTANCES_FILE))
                    .map_err(|e| ManagerError::Io(e.kind()))?;
                if let Some(group) = record_key(&record, id, "ExclusiveGroup") {
                    self.group_boot_check(id, &group)?;
                }
            }
            self.service
                .set_boot_enabled(engine, id, enabled)
                .map_err(ManagerError::Service)
        };
        let answer = run();
        self.record_action("set_boot_enabled", id, Some(&who), &answer);
        answer
    }

    /// Writes a new model profile `profile` at the end of `models.ini`, the one
    /// pool, never over a name the pool holds in any letter case. The source is
    /// one of two: `values` names the model, with `model` alone or `hf-repo` and
    /// its optional `hf-file`, and becomes the section's own lines sorted by
    /// key; `from` names a profile of the pool, whose section's stay keys the
    /// new one takes under its own header, and takes with it the `values` that
    /// only override a line, the clone carrying its model with it. A key of the
    /// entry ([`pai_core::checks::PLACEMENT_KEYS`]) is left out of the copy: it
    /// belongs to the entry of the instance profile that lists the model, and a
    /// new profile is listed in none. Every check answers before a byte is
    /// written, in this order: a value that is blank, carries a control
    /// character, a space at an end or a comment marker, or a key that is no
    /// key of the INI (`model-profile-bad-text` and `comment-markers`, each
    /// naming the key), the shape of the source (`model-profile-bad-source`),
    /// the id rule (`invalid-model-profile-id`), a name the pool holds
    /// (`model-profile-name-taken`), a value naming a key of the entry
    /// (`pai_core::checks::PLACEMENT_KEYS`, `model-profile-placement-key`,
    /// naming the key), and a source that is no pool id
    /// (`no-model-profile-named`, naming the source). Nothing renders: the new
    /// profile is listed in no entry, so it joins no instance's render, and the
    /// write changes no render. The new section
    /// takes the line ending of the file it lands in, the CRLF of a file the
    /// install never wrote. Guarded as a write of a
    /// served file is: `tune` first, the `As` form answered only to the
    /// bff's account for a current member of `pai`, one record of the action log
    /// per call.
    pub fn create_model_profile<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
        from: &str,
        values: &[(String, String)],
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Tune)?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            self.write_model_profile(profile, None, from, values)
        };
        let answer = run();
        self.record_action("create_model_profile", profile, Some(&who), &answer);
        answer
    }

    /// The write the model creates share (N5), under the `writing` lock the
    /// caller holds: the values, the source and the id are judged before a file
    /// is read; a name, when given, is the `display-name` line of the new
    /// section and is judged by the name rule and unique among the display names
    /// of the pool's profiles, before anything is written. The rest is the
    /// create's: the section is written at the end of the pool, and nothing
    /// renders.
    fn write_model_profile(
        &self,
        profile: &str,
        name: Option<&str>,
        from: &str,
        values: &[(String, String)],
    ) -> Result<(), ManagerError> {
        let mut all = values.to_vec();
        if let Some(name) = name {
            all.push((
                pai_core::profile_ids::name_key(pai_core::profile_ids::Kind::Model).to_string(),
                name.to_string(),
            ));
        }
        let values = all.as_slice();
        for (key, value) in values {
            create_key_text(key).map_err(ManagerError::Invalid)?;
            pai_core::checks::model_value_text(key, value).map_err(ManagerError::Invalid)?;
        }
        if !create_source_shape(from, values) {
            let label = model_label(
                &read_models_pool_of(&self.dirs(), Engine::LlamaCpp).unwrap_or_default(),
                profile,
            );
            return Err(one_value_refusal("model-profile-bad-source", &label));
        }
        pai_core::checks::model_profile_id(profile).map_err(ManagerError::Invalid)?;
        let io = |e: std::io::Error| ManagerError::Io(e.kind());
        let dir = self.engine_dir(Engine::LlamaCpp);
        let pool = read_models_pool(&self.dirs())?;
        let holds = |text: &str| pai_core::ini::text::section_text(text, profile).is_some();
        if holds(&pool) {
            return Err(one_value_refusal(
                "model-profile-name-taken",
                &model_label(&models_view(Engine::LlamaCpp, &pool), profile),
            ));
        }
        if let Some(name) = name {
            use pai_core::profile_ids::{check_name, check_names_unique, display_name, Kind};
            check_name(Kind::Model, name).map_err(ManagerError::Invalid)?;
            let seen = read_models_pool_of(&self.dirs(), Engine::LlamaCpp)?;
            let others: Vec<String> = if record_mode() {
                self.all_model_names(None)?
            } else {
                pai_core::ini::parse_sections(&seen)
                    .into_iter()
                    .map(|section| {
                        display_name(
                            &pai_core::ini::section_keys(&seen, &section.id),
                            Kind::Model,
                            &section.id,
                        )
                    })
                    .collect()
            };
            check_names_unique(name, others).map_err(ManagerError::Invalid)?;
        }
        // A key of the entry among the values is refused here, before the
        // source is read: the new profile is listed in no entry, so such a
        // key would put a second source of where the weights go in the
        // pool, where the migration took it out of. A pick takes the three
        // keys of the model file only, so this reaches a clone's overrides.
        if let Some((key, _)) = values
            .iter()
            .find(|(key, _)| pai_core::checks::placement_key(key))
        {
            return Err(one_value_refusal("model-profile-placement-key", key));
        }
        // The section to write, at the end of the pool: the source's stay
        // lines under the new header, the call's keys after them. A clone
        // takes the line ending of the source's own text, the keys that of
        // the file being written, the CRLF of a file the install never
        // wrote.
        // NB5: on a tree with the record the name and the neutral keys go to the record, and the
        // form keeps the rest.
        let migrated = record_mode();
        let (neutral, form_values): (Vec<_>, Vec<_>) = if migrated {
            values
                .iter()
                .cloned()
                .partition(|(key, _)| pai_core::model_pool::NEUTRAL_KEYS.contains(&key.as_str()))
        } else {
            (Vec::new(), values.to_vec())
        };
        let values = form_values.as_slice();
        // A pool emptied by removing its last form takes the record's line ending, not the CRLF
        // of a file the install never wrote.
        let eol = if migrated && pool.is_empty() {
            pai_core::ini::detect_eol(&model_record())
        } else {
            pai_core::ini::detect_eol(&pool)
        };
        let mut section = String::new();
        if !from.is_empty() {
            let source = pai_core::ini::text::section_text(&pool, from)
                .ok_or_else(|| one_value_refusal("no-model-profile-named", from))?;
            let clone = cloned_section(&source, profile);
            section.push_str(&pai_core::profile_ids::drop_name_key(
                &clone,
                pai_core::profile_ids::Kind::Model,
            ));
        }
        if !values.is_empty() || (migrated && from.is_empty()) {
            if from.is_empty() {
                section.push_str(&format!("[{profile}]{eol}"));
            }
            let mut keys: Vec<&(String, String)> = values.iter().collect();
            keys.sort_by(|a, b| a.0.cmp(&b.0));
            for (key, value) in keys {
                section.push_str(&format!("{key} = {value}{eol}"));
            }
        }
        let mut after = pool;
        pai_core::ini::text::push_separator(&mut after, eol);
        after.push_str(&section);
        // The content checks of a pool write, then the write itself, and no
        // render: the new profile is listed in no entry, so it is in no
        // instance's render, and the write changes no render (its model
        // file, its devices and its memory are judged when an entry lists
        // it). A render pass here would rewrite renders this call has no
        // part in.
        // CM4 rule 6: the download-key refusal (inside check_contents) comes
        // before the projector pair, so a create holding a download key is
        // refused that key, not the pair's judge.
        if migrated {
            pai_core::model_pool::check_form(Engine::LlamaCpp, &after)
                .map_err(ManagerError::Invalid)?;
            for (key, value) in &neutral {
                pai_core::model_pool::check_value(Engine::LlamaCpp, key, value)
                    .map_err(ManagerError::Invalid)?;
            }
        }
        check_contents(
            &self.dirs(),
            &ConfigFile::Models,
            &after,
            MODEL_FILES_SKIP,
            PLACEMENT_SKIP,
        )
        .map_err(ManagerError::Invalid)?;
        self.check_projectors(&after)
            .map_err(ManagerError::Invalid)?;
        // The record first, then the form: a stop between the two leaves a profile on no engine.
        if migrated {
            self.write_model_record(&self.record_with_new(profile, from, &neutral)?)?;
        }
        std::fs::create_dir_all(&dir).map_err(&io)?;
        write_served_file(
            &dir.join("models.ini"),
            &ConfigFile::Models,
            &after,
            &*self.group,
        )
        .map_err(&io)?;
        // The tags (`ARCHITECTURE.md`, "Tags on model profiles", (8)): a clone
        // takes its source's, a new profile none, and the prune follows the
        // write in the same call.
        let record = read_model_tags(&self.dirs(), Engine::LlamaCpp)?;
        let tags = if from.is_empty() {
            Vec::new()
        } else {
            pai_core::model_tags::tags_of(&record, from)
        };
        let tagged = self
            .write_model_tags(
                Engine::LlamaCpp,
                &record,
                &pai_core::model_tags::set(&record, profile, &tags),
            )
            .map_err(&io);
        let pruned = self.prune_model_tags(&after).map_err(&io);
        tagged.and(pruned)
    }

    /// The sections of the tags a prune keeps (NB5): the pool's own text, and on a tree with the
    /// record also the other engine's form and the record, since the node's one tags file serves
    /// every profile.
    fn prune_basis(&self, engine: Engine, pool: &str) -> String {
        if !record_mode() {
            return pool.to_string();
        }
        let other = match engine {
            Engine::LlamaCpp => Engine::Strata,
            Engine::Strata => Engine::LlamaCpp,
        };
        let form = read_models_form_of(&self.dirs(), other).unwrap_or_default();
        format!("{pool}\n{form}\n{}", model_record())
    }

    /// The display name of every model profile of both engines (NB5, point 4), `except` apart:
    /// names are unique node-wide on a tree with the record.
    fn all_model_names(&self, except: Option<&str>) -> Result<Vec<String>, ManagerError> {
        use pai_core::profile_ids::{display_name, Kind};
        let mut names = Vec::new();
        for engine in [Engine::LlamaCpp, Engine::Strata] {
            let pool = read_models_pool_of(&self.dirs(), engine)?;
            for section in pai_core::ini::parse_sections(&pool) {
                if section.id == "*"
                    || except.is_some_and(|id| id.eq_ignore_ascii_case(&section.id))
                {
                    continue;
                }
                names.push(display_name(
                    &pai_core::ini::section_keys(&pool, &section.id),
                    Kind::Model,
                    &section.id,
                ));
            }
        }
        Ok(names)
    }

    /// Writes the record `text` (NB5), the framework's file in `system_config_dir`.
    fn write_model_record(&self, text: &str) -> Result<(), ManagerError> {
        let io = |e: std::io::Error| ManagerError::Io(e.kind());
        let path = crate::paths::model_profiles_ini();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        write_served_file(&path, &ConfigFile::ModelProfiles, text, &*self.group).map_err(io)
    }

    /// A whole-file save of the record by its name (NB5): judged by `check_record`, one section
    /// per id, the names of the profiles kept ([`Self::record_keeping_names`]), each value it
    /// changes judged by every engine that holds a form of that profile (llama.cpp's rules when
    /// none does yet), written, and every instance rendered again, since the neutral keys are
    /// part of the render.
    fn save_record_file(&self, contents: &str) -> RenderPass {
        pai_core::model_pool::check_record(contents).map_err(ManagerError::Invalid)?;
        let sections = pai_core::ini::parse_sections(contents);
        for (i, section) in sections.iter().enumerate() {
            if sections[..i]
                .iter()
                .any(|earlier| earlier.id.eq_ignore_ascii_case(&section.id))
            {
                return Err(one_value_refusal("model-profile-name-taken", &section.id));
            }
        }
        let held = read_record(&crate::paths::model_profiles_ini())
            .map_err(|e| ManagerError::Io(e.kind()))?;
        let contents = self.record_keeping_names(contents, &held)?;
        let contents = contents.as_str();
        let names: Vec<String> = pai_core::ini::parse_sections(contents)
            .into_iter()
            .filter_map(|section| section.keys.get("display-name").cloned())
            .collect();
        for (i, name) in names.iter().enumerate() {
            pai_core::profile_ids::check_name(pai_core::profile_ids::Kind::Model, name)
                .map_err(ManagerError::Invalid)?;
            pai_core::profile_ids::check_names_unique(name, names[..i].iter())
                .map_err(ManagerError::Invalid)?;
        }
        for section in pai_core::ini::parse_sections(contents) {
            let mut engines = self.form_engines(&section.id)?;
            if engines.is_empty() {
                engines.push(Engine::LlamaCpp);
            }
            let before = pai_core::ini::section_keys(&held, &section.id);
            for (key, value) in &section.keys {
                if before.iter().any(|(k, v)| k == key && v == value) {
                    continue;
                }
                for engine in &engines {
                    pai_core::model_pool::check_value(*engine, key, value)
                        .map_err(ManagerError::Invalid)?;
                }
            }
        }
        self.write_model_record(contents)?;
        self.render_pass()
    }

    /// The record text `contents` with the names of the record `held`: a profile is its form, so
    /// a section keeps its held name, one with a form and no held name takes none, and a named
    /// one with a form that the text drops keeps a section holding its name alone.
    fn record_keeping_names(&self, contents: &str, held: &str) -> Result<String, ManagerError> {
        const NAME: &str = "display-name";
        let names: Vec<(String, String)> = pai_core::ini::parse_sections(held)
            .into_iter()
            .filter_map(|mut section| {
                let name = section.keys.remove(NAME).filter(|name| !name.is_empty())?;
                Some((section.id, name))
            })
            .collect();
        let mut out = contents.to_string();
        for section in pai_core::ini::parse_sections(contents) {
            let id = &section.id;
            match names.iter().find(|(held, _)| held.eq_ignore_ascii_case(id)) {
                Some((_, name)) => out = pai_core::ini::text::set_key(&out, id, NAME, name),
                None if !self.form_engines(id)?.is_empty() => {
                    out = pai_core::ini::text::remove_key(&out, id, NAME);
                }
                None => {}
            }
        }
        let eol = pai_core::ini::detect_eol(if contents.is_empty() { held } else { contents });
        for (id, name) in &names {
            if pai_core::ini::text::section_text(&out, id).is_some()
                || self.form_engines(id)?.is_empty()
            {
                continue;
            }
            if !out.is_empty() {
                out = format!("{}{eol}{eol}", out.trim_end_matches(['\r', '\n']));
            }
            out.push_str(&format!("[{id}]{eol}{NAME} = {name}{eol}"));
        }
        Ok(out)
    }

    /// The engines whose pool holds a form of model profile `id`, llama.cpp first.
    fn form_engines(&self, id: &str) -> Result<Vec<Engine>, ManagerError> {
        let mut engines = Vec::new();
        for engine in [Engine::LlamaCpp, Engine::Strata] {
            let form = read_models_form_of(&self.dirs(), engine)?;
            if pai_core::ini::text::section_text(&form, id).is_some() {
                engines.push(engine);
            }
        }
        Ok(engines)
    }

    /// The record with the section of the new model profile `profile` appended (NB5): the neutral
    /// keys of the source `from`, when there is one, then the call's `neutral` ones over them.
    fn record_with_new(
        &self,
        profile: &str,
        from: &str,
        neutral: &[(String, String)],
    ) -> Result<String, ManagerError> {
        use pai_core::model_pool::NEUTRAL_KEYS;
        let record = read_record(&crate::paths::model_profiles_ini())
            .map_err(|e| ManagerError::Io(e.kind()))?;
        let mut keys: std::collections::BTreeMap<String, String> =
            pai_core::ini::parse_sections(&record)
                .into_iter()
                .find(|section| section.id.eq_ignore_ascii_case(from))
                .map(|section| section.keys)
                .unwrap_or_default();
        keys.remove("display-name");
        keys.retain(|key, _| NEUTRAL_KEYS.contains(&key.as_str()));
        keys.extend(neutral.iter().cloned());
        let mut section = format!("[{profile}]\n");
        for name in NEUTRAL_KEYS {
            if let Some(value) = keys.get(name) {
                section.push_str(&format!("{name} = {value}\n"));
            }
        }
        let mut after = record;
        // An id whose record section survived a removal of its forms starts afresh.
        while let Some(text) = pai_core::ini::text::delete_section(&after, profile) {
            after = text;
        }
        if !after.is_empty() {
            if !after.ends_with('\n') {
                after.push('\n');
            }
            after.push('\n');
        }
        after.push_str(&section);
        Ok(after)
    }

    /// Whether the node knows model profile `id` (NB5): a section of the record or of either
    /// engine's form, in any letter case. Answers the section's own spelling.
    fn known_model_profile(&self, id: &str) -> Result<Option<String>, ManagerError> {
        let record = read_record(&crate::paths::model_profiles_ini())
            .map_err(|e| ManagerError::Io(e.kind()))?;
        let mut texts = vec![record];
        for engine in [Engine::LlamaCpp, Engine::Strata] {
            texts.push(read_models_form_of(&self.dirs(), engine)?);
        }
        Ok(texts.iter().find_map(|text| {
            pai_core::ini::parse_sections(text)
                .into_iter()
                .map(|section| section.id)
                .find(|have| have.eq_ignore_ascii_case(id))
        }))
    }

    /// The holders of a Shadow of `profile` in `engine`'s instance profile pool, as the delete
    /// refuses them (`model-profile-assigned [label, holders]`), when `engine` holds a form.
    fn refuse_shadowed_form(&self, engine: Engine, profile: &str) -> Result<(), ManagerError> {
        let form = read_models_form_of(&self.dirs(), engine)?;
        if pai_core::ini::text::section_text(&form, profile).is_none() {
            return Ok(());
        }
        let profiles = match engine {
            Engine::Strata => strata_pool_text(&self.dirs())?,
            Engine::LlamaCpp => self.pool_text()?,
        };
        let holders = shadow_holders(&profiles, profile);
        if holders.is_empty() {
            return Ok(());
        }
        Err(ManagerError::Invalid(pai_core::checks::Refusal {
            key: "model-profile-assigned",
            values: vec![
                model_label(&models_view(engine, &form), profile),
                holders.join(", "),
            ],
        }))
    }

    /// Takes the form of `profile` out of `engine`'s pool (NB5): llama.cpp's through the save
    /// that re-renders, Strata's through its pool write. The caller holds `writing` and has
    /// judged the Shadows.
    fn remove_form_of(&self, engine: Engine, profile: &str) -> Result<Affected, ManagerError> {
        let mut after = read_models_form_of(&self.dirs(), engine)?;
        while let Some(text) = pai_core::ini::text::delete_section(&after, profile) {
            after = text;
        }
        match engine {
            Engine::Strata => {
                self.write_strata_pool(&after)?;
                Ok(Affected {
                    running: self.strata_running_touched()?,
                    not_converged: Vec::new(),
                })
            }
            Engine::LlamaCpp => self
                .check_and_write(
                    &ConfigFile::Models,
                    "models.ini",
                    &after,
                    MODEL_FILES_JUDGE,
                    PLACEMENT_SKIP,
                )
                .and_then(|pass| Ok(self.affected_of(&pass, self.drift_running()?))),
        }
    }

    /// NB5: the delete of a model profile on a tree with the record: the forms (llama.cpp's, then
    /// Strata's), then the record, then the node's tags prune, so a stop at any point leaves a
    /// profile the next delete finishes.
    fn delete_in_record_mode(&self, profile: &str) -> Result<Affected, ManagerError> {
        if profile.is_empty()
            || profile == "*"
            || !pai_core::checks::valid_model_profile_id(profile)
        {
            return Err(one_value_refusal("no-model-profile-named", profile));
        }
        let Some(spelled) = self.known_model_profile(profile)? else {
            return Err(one_value_refusal("no-model-profile-named", profile));
        };
        for engine in [Engine::LlamaCpp, Engine::Strata] {
            self.refuse_shadowed_form(engine, &spelled)?;
        }
        let mut affected = Affected {
            running: Vec::new(),
            not_converged: Vec::new(),
        };
        for engine in [Engine::LlamaCpp, Engine::Strata] {
            let form = read_models_form_of(&self.dirs(), engine)?;
            if pai_core::ini::text::section_text(&form, &spelled).is_none() {
                continue;
            }
            let done = self.remove_form_of(engine, &spelled)?;
            for id in done.running {
                if !affected.running.contains(&id) {
                    affected.running.push(id);
                }
            }
            affected.not_converged.extend(done.not_converged);
        }
        let record = read_record(&crate::paths::model_profiles_ini())
            .map_err(|e| ManagerError::Io(e.kind()))?;
        let mut after = record.clone();
        while let Some(text) = pai_core::ini::text::delete_section(&after, &spelled) {
            after = text;
        }
        if after != record {
            self.write_model_record(&after)?;
        }
        let llama = read_models_form_of(&self.dirs(), Engine::LlamaCpp)?;
        self.prune_model_tags(&llama)
            .map_err(|e| ManagerError::Io(e.kind()))?;
        Ok(affected)
    }

    /// NB5, the name of a model profile on a tree with the record: the record's `display-name`,
    /// the forms untouched.
    fn rename_in_record_mode(&self, model: &str, name: &str) -> Result<Affected, ManagerError> {
        use pai_core::profile_ids::{check_name, check_names_unique, Kind};
        let Some(spelled) = self.known_model_profile(model)? else {
            return Err(one_value_refusal("no-model-profile-named", model));
        };
        if !name.is_empty() {
            check_name(Kind::Model, name).map_err(ManagerError::Invalid)?;
            check_names_unique(name, self.all_model_names(Some(&spelled))?)
                .map_err(ManagerError::Invalid)?;
        }
        let record = read_record(&crate::paths::model_profiles_ini())
            .map_err(|e| ManagerError::Io(e.kind()))?;
        let mut after = record.clone();
        if pai_core::ini::text::section_text(&after, &spelled).is_none() {
            if !after.is_empty() {
                if !after.ends_with('\n') {
                    after.push('\n');
                }
                after.push('\n');
            }
            after.push_str(&format!("[{spelled}]\n"));
        }
        after = if name.is_empty() {
            pai_core::ini::text::remove_key(&after, &spelled, "display-name")
        } else {
            pai_core::ini::text::set_key(&after, &spelled, "display-name", name)
        };
        if after != record {
            self.write_model_record(&after)?;
        }
        Ok(Affected {
            running: self.strata_running_touched()?,
            not_converged: Vec::new(),
        })
    }

    /// The id of a new model profile (N5): drawn as [`Self::generated_id`] draws
    /// one, over the sections of `models.ini`, so a section the file holds is
    /// taken and drawn again. The caller holds the `writing` lock.
    pub(super) fn draw_model_profile_id(&self) -> Result<String, ManagerError> {
        self.draw_model_profile_id_also(|_| false)
    }

    /// [`Self::draw_model_profile_id`], also skipping every id `also` takes (the Strata prepare
    /// skips the Shadow ids its instance profile holds, S8d3).
    pub(super) fn draw_model_profile_id_also(
        &self,
        also: impl Fn(&str) -> bool,
    ) -> Result<String, ManagerError> {
        let pool = read_models_pool(&self.dirs())?;
        let profiles = self.pool_text()?;
        let strata_pool = read_models_pool_of(&self.dirs(), Engine::Strata)?;
        let strata_profiles = strata_pool_text(&self.dirs())?;
        self.draw_id(|id| {
            pai_core::ini::text::section_text(&pool, id).is_some()
                || profiles_hold(&profiles, id)
                || pai_core::ini::text::section_text(&strata_pool, id).is_some()
                || profiles_hold(&strata_profiles, id)
                || also(id)
        })
    }

    /// The write a finished download's job makes (CM3, decision 4): a model
    /// profile drawn over the pool's sections and written with the display name
    /// and the values the placement gives, as [`Self::create_model_profile_named`]
    /// writes one. No gate of its own: the job runs on the `configure` right its
    /// start asked, and a second polkit ask at the end of a gigabyte transfer
    /// would prompt again for a write the start already judged. The answer is
    /// the drawn id.
    #[cfg(not(windows))]
    pub(super) fn write_downloaded_profile(
        &self,
        name: &str,
        values: &[(String, String)],
    ) -> Result<String, ManagerError> {
        // A poisoned lock is taken over: it guards no data of its own.
        let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let drawn = self.draw_model_profile_id()?;
        self.write_model_profile(&drawn, Some(name), "", values)?;
        Ok(drawn)
    }

    /// Removes the model profile `profile` from the `models.ini` of its engine (llama.cpp's or
    /// Strata's, `model_engine`), only when no instance profile holds a Shadow of it. Every check
    /// answers before a byte is written, in this order: `tune` first; a no id, `*` or an id that
    /// breaks the id rule is `no-model-profile-named [profile]`, with no file read and no path
    /// built; the instance profiles' pool is read next, so a file that cannot be read is
    /// [`ManagerError::Io`], never the empty list of a node with no profile; a name `models.ini`
    /// has no section for is the same refusal; and a name some Shadow lists (its `same-as`), in any
    /// letter case, is `model-profile-assigned [label, holders]`, each holder an instance profile
    /// with the Shadow's name, `<instance profile> (<shadow name>)`, joined with `, ` in the
    /// pool's own order. The write takes every section of the id, repeated in any letter case,
    /// out of `models.ini`: through the content checks of a save for llama.cpp (a file whose last
    /// section is removed stands empty), as the Strata pool write for Strata. The answer is the
    /// apply's, the running instances the write left drifting. Guarded as a write of a served file
    /// is: the `As` form answered only to the bff's account for a current member of `pai`, the
    /// `writing` lock, one record of the action log per call.
    pub fn delete_model_profile<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
    ) -> Result<Affected, ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<Affected, ManagerError> {
            self.authorize_as(&who, Action::Tune)?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            if record_mode() {
                return self.delete_in_record_mode(profile);
            }
            let engine = self.model_engine(profile)?;
            let dir = self.engine_dir(engine);
            let on_disk = |name: &str| -> Result<String, ManagerError> {
                match std::fs::read_to_string(dir.join(name)) {
                    Ok(text) => Ok(text),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
                    Err(e) => Err(ManagerError::Io(e.kind())),
                }
            };
            // The id is judged before any file, and answers the pool's refusal
            // of its own: no id and `*` included, so no path is built from it.
            if profile.is_empty()
                || profile == "*"
                || !pai_core::checks::valid_model_profile_id(profile)
            {
                return Err(one_value_refusal("no-model-profile-named", profile));
            }
            // The entries are the ground of the refusal, so they are read before
            // the pool: their file unreadable is the read's own kind, never the
            // "unused" of an empty list.
            let profiles = if engine == Engine::Strata {
                strata_pool_text(&self.dirs())?
            } else {
                self.pool_text()?
            };
            let text = on_disk("models.ini")?;
            if pai_core::ini::text::section_text(&text, profile).is_none() {
                return Err(one_value_refusal("no-model-profile-named", profile));
            }
            let holders = shadow_holders(&profiles, profile);
            if !holders.is_empty() {
                return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                    key: "model-profile-assigned",
                    values: vec![
                        model_label(&models_view(engine, &text), profile),
                        holders.join(", "),
                    ],
                }));
            }
            let mut after = text;
            while let Some(text) = pai_core::ini::text::delete_section(&after, profile) {
                after = text;
            }
            if engine == Engine::Strata {
                self.write_strata_pool(&after)?;
                return Ok(Affected {
                    running: self.strata_running_touched()?,
                    not_converged: Vec::new(),
                });
            }
            self.check_and_write(
                &ConfigFile::Models,
                "models.ini",
                &after,
                MODEL_FILES_JUDGE,
                PLACEMENT_SKIP,
            )
            // The delete is a save that re-renders, so it answers the apply like
            // every one of them (IP4a): the running instances the write left
            // drifting, beside the rows of every instance whose pair the write
            // did not leave ([`Self::affected_of`]).
            .and_then(|pass| Ok(self.affected_of(&pass, self.drift_running()?)))
        };
        let answer = run();
        self.record_action("delete_model_profile", profile, Some(&who), &answer);
        answer
    }

    /// NB5: saves model profile `profile` on `engine`, the neutral `values` into the record and the
    /// engine's `form` keys into its pool in one `writing` hold, `revision` being the profile's
    /// text in that engine's view: other text is [`ManagerError::Changed`], nothing written. The
    /// refusals come before any byte (`checks::` of the record and the form, the engine's value
    /// rules); then the record is written, then the form, which re-renders for llama.cpp.
    pub fn update_model_profile<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
        engine: &str,
        values: &[(String, String)],
        form: &[(String, String)],
        revision: &str,
    ) -> Result<Affected, ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<Affected, ManagerError> {
            self.authorize_as(&who, Action::Tune)?;
            // The engine's name only: a form the engine's folder holds is the profile's business
            // whether or not the engine is installed.
            let engine = Engine::from_name(engine)
                .ok_or_else(|| one_value_refusal("unknown-engine", engine))?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            if profile.is_empty()
                || profile == "*"
                || !pai_core::checks::valid_model_profile_id(profile)
            {
                return Err(one_value_refusal("no-model-profile-named", profile));
            }
            let name_key = pai_core::profile_ids::name_key(pai_core::profile_ids::Kind::Model);
            if let Some((key, _)) = values
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name_key))
            {
                return Err(one_value_refusal("model-profile-name-key", key));
            }
            for (key, value) in values {
                create_key_text(key).map_err(ManagerError::Invalid)?;
                pai_core::checks::model_value_text(key, value).map_err(ManagerError::Invalid)?;
            }
            let record = read_record(&crate::paths::model_profiles_ini())
                .map_err(|e| ManagerError::Io(e.kind()))?;
            let pool = read_models_form_of(&self.dirs(), engine)?;
            if pai_core::ini::text::section_text(&pool, profile).is_none() {
                return Err(one_value_refusal("no-model-profile-named", profile));
            }
            let current = pai_core::ini::text::section_text(
                &pai_core::model_pool::view(engine, &record, &pool),
                profile,
            );
            if current.as_deref() != Some(revision) {
                return Err(ManagerError::Changed);
            }
            // The form: the section's keys as sent, edited in place (NB7, 02h D-a).
            for (key, value) in form {
                create_key_text(key).map_err(ManagerError::Invalid)?;
                pai_core::checks::model_value_text(key, value).map_err(ManagerError::Invalid)?;
            }
            let mut wanted: Vec<(String, String)> = form.to_vec();
            // A tree with no record (NB5, D5): only the migration writes the first one, so the
            // neutral values go into the form in the engine's spelling and no record is made.
            let migrated = record_mode();
            if !migrated {
                // The form of a tree with no record holds the name: a save keeps it.
                let held = pai_core::ini::parse_sections(&pool)
                    .into_iter()
                    .find(|section| section.id == profile)
                    .and_then(|section| section.keys.get(name_key).cloned());
                if let (Some(held), false) = (
                    held,
                    form.iter()
                        .any(|(key, _)| key.eq_ignore_ascii_case(name_key)),
                ) {
                    wanted.push((name_key.to_string(), held));
                }
                for (key, value) in values {
                    let Some(own) = pai_core::model_pool::engine_key(engine, key) else {
                        return Err(one_value_refusal("model-profile-engine-key", key));
                    };
                    wanted.push((own.to_string(), value.clone()));
                }
            }
            let after = section_edited_in_place(&pool, profile, &wanted);
            let mut next = record.clone();
            if migrated {
                pai_core::model_pool::check_form(engine, &after).map_err(ManagerError::Invalid)?;
                // The record: the neutral keys as sent, the name kept.
                if pai_core::ini::text::section_text(&next, profile).is_none() {
                    if !next.is_empty() {
                        if !next.ends_with('\n') {
                            next.push('\n');
                        }
                        next.push('\n');
                    }
                    next.push_str(&format!("[{profile}]\n"));
                }
                for key in pai_core::model_pool::NEUTRAL_KEYS {
                    if key != "display-name" && !values.iter().any(|(sent, _)| sent == key) {
                        next = pai_core::ini::text::remove_key(&next, profile, key);
                    }
                }
                for (key, value) in values {
                    next = pai_core::ini::text::set_key(&next, profile, key, value);
                }
                pai_core::model_pool::check_record(&next).map_err(ManagerError::Invalid)?;
            }
            // A neutral value an engine with a form of the profile refuses. With no record
            // llama.cpp's rules judge the form below, in its own spelling.
            for judge in self.form_engines(profile)? {
                if judge == Engine::LlamaCpp && !migrated {
                    continue;
                }
                for (key, value) in values {
                    pai_core::model_pool::check_value(judge, key, value)
                        .map_err(ManagerError::Invalid)?;
                }
            }
            match engine {
                Engine::Strata => {
                    let old = read_models_form_of(&self.dirs(), Engine::Strata)?;
                    pai_core::strata_cfg::models_file(&after, &old)
                        .map_err(ManagerError::Invalid)?;
                    self.check_strata_spec_added(profile, &old, &after)?;
                }
                Engine::LlamaCpp => {
                    check_contents(
                        &self.dirs(),
                        &ConfigFile::Models,
                        &after,
                        MODEL_FILES_JUDGE,
                        PLACEMENT_JUDGE,
                    )
                    .map_err(ManagerError::Invalid)?;
                    self.check_projectors(&after)
                        .map_err(ManagerError::Invalid)?;
                }
            }
            if migrated && next != record {
                self.write_model_record(&next)?;
            }
            match engine {
                Engine::Strata => {
                    self.write_strata_pool(&after)?;
                    Ok(Affected {
                        running: self.strata_running_touched()?,
                        not_converged: Vec::new(),
                    })
                }
                Engine::LlamaCpp => self
                    .check_and_write(
                        &ConfigFile::Models,
                        "models.ini",
                        &after,
                        MODEL_FILES_JUDGE,
                        PLACEMENT_JUDGE,
                    )
                    .and_then(|pass| Ok(self.affected_of(&pass, self.drift_running()?))),
            }
        };
        let answer = run();
        self.record_action("update_model_profile", profile, Some(&who), &answer);
        answer
    }

    /// NB5: removes the form of model profile `profile` on `engine`, refused
    /// `model-profile-assigned` while an instance profile of that engine holds a Shadow of it.
    /// The record and the other engine's form stay.
    pub fn remove_model_profile_form<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
        engine: &str,
    ) -> Result<Affected, ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<Affected, ManagerError> {
            self.authorize_as(&who, Action::Tune)?;
            // The engine's name only: a form the engine's folder holds is the profile's business
            // whether or not the engine is installed.
            let engine = Engine::from_name(engine)
                .ok_or_else(|| one_value_refusal("unknown-engine", engine))?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            let form = read_models_form_of(&self.dirs(), engine)?;
            if profile.is_empty()
                || profile == "*"
                || pai_core::ini::text::section_text(&form, profile).is_none()
            {
                return Err(one_value_refusal("no-model-profile-named", profile));
            }
            self.refuse_shadowed_form(engine, profile)?;
            self.remove_form_of(engine, profile)
        };
        let answer = run();
        self.record_action("remove_model_profile_form", profile, Some(&who), &answer);
        answer
    }

    /// Replaces the `Tags` key of the instance's own section of its engine's
    /// record (`instance_engine`, S6d2): the record's tags, which the web UI
    /// shows beside the tags of the server profile the instance points at. Guarded as a write of a served
    /// file is: the principal and the `configure` gate, the `writing` lock, and one
    /// action record for the whole call, done or refused. The rule is
    /// `pai_core::checks::tags_rule`, applied to the list before the record is
    /// read: a list it refuses leaves every file untouched.
    pub fn set_instance_tags<W: AsRequester>(
        &self,
        who: &W,
        instance: &str,
        tags: &[String],
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            valid_id(instance)?;
            pai_core::checks::tags_rule(tags).map_err(ManagerError::Invalid)?;
            let dir = self.engine_dir(self.instance_engine(instance)?);
            let io = |e: std::io::Error| ManagerError::Io(e.kind());
            let record = read_record(&dir.join(INSTANCES_FILE)).map_err(io)?;
            if !pai_core::ini::parse_sections(&record)
                .iter()
                .any(|section| section.id == instance)
            {
                return Err(ManagerError::NoInstance);
            }
            let text = pai_core::ini::text::set_key(&record, instance, "Tags", &tags.join(","));
            write_served_file(
                &dir.join(INSTANCES_FILE),
                &ConfigFile::Models,
                &text,
                &*self.group,
            )
            .map_err(io)
        };
        let answer = run();
        self.record_action("set_instance_tags", instance, Some(&who), &answer);
        answer
    }

    /// Replaces the tags of model profile `profile` in `model-tags.ini`: the
    /// record of MT1, guarded as `set_instance_tags` is (`ARCHITECTURE.md`
    /// "Tags on model profiles", (3)). The `As` form is the same method with a
    /// `Requester` that carries a principal. The rule runs on the list before
    /// the record is read; the id must be a section of `models.ini`, in any
    /// letter case, and the record's section is spelled as the pool spells it.
    /// No pool file and no render changes.
    pub fn set_model_profile_tags<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
        tags: &[String],
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            pai_core::checks::tags_rule(tags).map_err(ManagerError::Invalid)?;
            // `*` is the pool's global section, never a profile; an empty id is
            // valid to the rule, so it is refused here.
            if profile.is_empty()
                || profile == "*"
                || !pai_core::checks::valid_model_profile_id(profile)
            {
                return Err(one_value_refusal("no-model-profile-named", profile));
            }
            let (engine, spelled) = if record_mode() {
                match self.known_model_profile(profile)? {
                    Some(spelled) => (Engine::LlamaCpp, spelled),
                    None => return Err(one_value_refusal("no-model-profile-named", profile)),
                }
            } else {
                let engine = self.model_engine(profile)?;
                let pool = read_models_pool_of(&self.dirs(), engine)?;
                let Some(spelled) = pai_core::ini::parse_sections(&pool)
                    .into_iter()
                    .map(|section| section.id)
                    .find(|id| id.eq_ignore_ascii_case(profile))
                else {
                    return Err(one_value_refusal("no-model-profile-named", profile));
                };
                (engine, spelled)
            };
            let record = read_model_tags(&self.dirs(), engine)?;
            let next = pai_core::model_tags::set(&record, &spelled, tags);
            self.write_model_tags(engine, &record, &next)
                .map_err(|e| ManagerError::Io(e.kind()))
        };
        let answer = run();
        self.record_action("set_model_profile_tags", profile, Some(&who), &answer);
        answer
    }

    /// Writes `model-tags.ini` as `text` when `text` differs from `before`, the
    /// record as it stands (a record that is not there is empty). The file is
    /// written as the other served records are ([`write_served_file`]). The
    /// caller holds the `writing` lock.
    fn write_model_tags(&self, engine: Engine, before: &str, text: &str) -> std::io::Result<()> {
        if text == before {
            return Ok(());
        }
        let path = tags_file_in(&self.dirs(), engine);
        if let Some(dir) = path.parent() {
            make_config_dir(dir)?;
        }
        write_served_file(&path, &ConfigFile::Models, text, &*self.group)
    }

    /// Drops from `model-tags.ini` the sections of the model profiles `pool`
    /// (the text of `models.ini`) no longer holds: every pool write runs it in
    /// the same call (`ARCHITECTURE.md`, "Tags on model profiles", (1)). A
    /// record with no orphan is not written. The caller holds the `writing` lock.
    fn prune_model_tags(&self, pool: &str) -> std::io::Result<()> {
        let record = read_record(&tags_file_in(&self.dirs(), Engine::LlamaCpp))?;
        let basis = self.prune_basis(Engine::LlamaCpp, pool);
        self.write_model_tags(
            Engine::LlamaCpp,
            &record,
            &pai_core::model_tags::prune(&record, &basis),
        )
    }

    /// Sets the `ExclusiveGroup` key of the instance's section of its engine's record
    /// (`ARCHITECTURE.md`, "Switching engines"), a blank `group` removing it. Guarded as
    /// `set_instance_label` is. Joining a group refuses an instance enabled at boot while
    /// another member is (`exclusive-group-boot`); leaving is never refused.
    pub fn set_instance_group<W: AsRequester>(
        &self,
        who: &W,
        instance: &str,
        group: &str,
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            self.rekeying_check(instance)?;
            valid_id(instance)?;
            pai_core::checks::exclusive_group(group).map_err(ManagerError::Invalid)?;
            let group = group.trim_matches([' ', '\t']);
            let engine = self.instance_engine(instance)?;
            if !group.is_empty()
                && self
                    .service
                    .boot_enabled(engine, instance)
                    .map_err(ManagerError::Service)?
            {
                self.group_boot_check(instance, group)?;
            }
            self.set_record_key(engine, instance, "ExclusiveGroup", group)
        };
        let answer = run();
        self.record_action("set_instance_group", instance, Some(&who), &answer);
        answer
    }

    /// Makes the group of `instance` exactly `{instance}` and `with`, of either engine
    /// (`ARCHITECTURE.md`, "Instances that take turns, and the switch shown"): all judged
    /// under `writing` before any write, and a second record that cannot be written puts
    /// the first back.
    pub fn set_instance_turns<W: AsRequester>(
        &self,
        who: &W,
        instance: &str,
        with: &[String],
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let mut changed = Vec::new();
        let answer = self
            .authorize_as(&who, Action::Configure)
            .and_then(|()| self.write_turns(instance, with, &mut changed));
        let mut target = instance.to_string();
        for id in changed.iter().filter(|id| *id != instance) {
            target.push(',');
            target.push_str(id);
        }
        self.record_action("set_instance_turns", &target, Some(&who), &answer);
        answer
    }

    /// The body of [`Self::set_instance_turns`], `changed` the ids whose key was written.
    fn write_turns(
        &self,
        instance: &str,
        with: &[String],
        changed: &mut Vec<String>,
    ) -> Result<(), ManagerError> {
        let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        valid_id(instance)?;
        for id in with {
            valid_id(id)?;
        }
        let (llama, strata) = self.node_records_locked()?;
        let records = [(Engine::LlamaCpp, llama), (Engine::Strata, strata)];
        // Every instance with its engine and its group; llama.cpp's section wins a shared id.
        let mut groups: Vec<(String, Engine, Option<String>)> = Vec::new();
        for (engine, record) in &records {
            for section in pai_core::ini::parse_sections(record) {
                if !groups.iter().any(|g| g.0 == section.id) {
                    let group = record_key(record, &section.id, "ExclusiveGroup");
                    groups.push((section.id, *engine, group));
                }
            }
        }
        let find = |id: &str| groups.iter().find(|g| g.0 == id);
        let mut set: Vec<&str> = vec![instance];
        for id in with {
            if !set.contains(&id.as_str()) {
                set.push(id);
            }
        }
        if set.iter().any(|id| find(id).is_none()) {
            return Err(ManagerError::NoInstance);
        }
        let old = find(instance).and_then(|g| g.2.clone());
        let word = if with.is_empty() {
            None
        } else {
            // Whether every member of `word`'s group is in the new set.
            let within = |word: &str| {
                groups
                    .iter()
                    .all(|g| g.2.as_deref() != Some(word) || set.contains(&g.0.as_str()))
            };
            let borrowed = || {
                with.iter()
                    .filter_map(|id| find(id)?.2.clone())
                    .find(|word| within(word))
            };
            match old.clone().or_else(borrowed) {
                Some(word) => Some(word),
                None => {
                    let taken = |id: &str| {
                        let word = format!("turns-{id}");
                        groups.iter().any(|g| g.2.as_deref() == Some(word.as_str()))
                    };
                    Some(format!("turns-{}", self.draw_id(taken)?))
                }
            }
        };
        let mut edits: Vec<(&str, Engine, Option<&str>)> = Vec::new();
        for (id, engine, group) in &groups {
            let desired = if set.contains(&id.as_str()) {
                if with.is_empty() && id != instance {
                    continue;
                }
                word.as_deref()
            } else if !with.is_empty() && old.is_some() && *group == old {
                None
            } else {
                continue;
            };
            if group.as_deref() != desired {
                edits.push((id, *engine, desired));
            }
        }
        for (id, engine, _) in &edits {
            let record = records.iter().find(|r| r.0 == *engine);
            if let Some(refused) = record.and_then(|r| rekeying_refusal(&r.1, id)) {
                return Err(refused);
            }
        }
        if set.len() > 1 {
            let mut booted = Vec::new();
            for id in &set {
                let engine = find(id).map_or(Engine::LlamaCpp, |g| g.1);
                if self
                    .service
                    .boot_enabled(engine, id)
                    .map_err(ManagerError::Service)?
                {
                    booted.push((*id, engine));
                }
            }
            if booted.len() > 1 {
                // A labelled one first: its name says more than its port.
                let name = booted
                    .iter()
                    .filter(|b| b.0 != instance)
                    .filter_map(|(id, engine)| {
                        let record = &records.iter().find(|r| r.0 == *engine)?.1;
                        let labelled = record_key(record, id, "Label").is_some();
                        Some((!labelled, pai_core::ids::instance_display(record, id)))
                    })
                    .min_by_key(|named| named.0)
                    .map(|named| named.1);
                return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                    key: "exclusive-group-boot",
                    values: vec![name.unwrap_or_default(), word.unwrap_or_default()],
                }));
            }
        }
        // The records that change, each with the text to put back.
        let mut writes = Vec::new();
        for (engine, record) in &records {
            let mut text = record.clone();
            for (id, _, desired) in edits.iter().filter(|e| e.1 == *engine) {
                text = match desired {
                    Some(word) => pai_core::ini::text::set_key(&text, id, "ExclusiveGroup", word),
                    None => pai_core::ini::text::remove_key(&text, id, "ExclusiveGroup"),
                };
            }
            if text != *record {
                let path = self.engine_dir(*engine).join(INSTANCES_FILE);
                writes.push((path, text, record));
            }
        }
        let write = |path: &std::path::Path, text: &str| {
            write_served_file(path, &ConfigFile::Models, text, &*self.group)
        };
        for (n, (path, text, _)) in writes.iter().enumerate() {
            if let Err(failed) = write(path, text) {
                for (path, _, before) in &writes[..n] {
                    // The answer is the write that failed, not the putting back.
                    if let Err(e) = write(path, before) {
                        self.notes
                            .record(&super::turns_not_put_back_message(path, &e));
                    }
                }
                return Err(ManagerError::Io(failed.kind()));
            }
        }
        changed.extend(edits.iter().map(|e| e.0.to_string()));
        Ok(())
    }

    /// Marks the instance as one the gateway may start (`GatewayStart = true`), or removes
    /// the mark. Guarded as `set_instance_label` is.
    pub fn set_instance_gateway_start<W: AsRequester>(
        &self,
        who: &W,
        instance: &str,
        on: bool,
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            self.rekeying_check(instance)?;
            valid_id(instance)?;
            let engine = self.instance_engine(instance)?;
            let value = if on { "true" } else { "" };
            self.set_record_key(engine, instance, "GatewayStart", value)
        };
        let answer = run();
        self.record_action("set_instance_gateway_start", instance, Some(&who), &answer);
        answer
    }

    /// Writes `key` in the instance's section of `engine`'s record, an empty `value`
    /// removing it. The caller holds the `writing` lock.
    fn set_record_key(
        &self,
        engine: Engine,
        instance: &str,
        key: &str,
        value: &str,
    ) -> Result<(), ManagerError> {
        let io = |e: std::io::Error| ManagerError::Io(e.kind());
        let path = self.engine_dir(engine).join(INSTANCES_FILE);
        let record = read_record(&path).map_err(io)?;
        if !pai_core::ini::parse_sections(&record)
            .iter()
            .any(|section| section.id == instance)
        {
            return Err(ManagerError::NoInstance);
        }
        let text = if value.is_empty() {
            pai_core::ini::text::remove_key(&record, instance, key)
        } else {
            pai_core::ini::text::set_key(&record, instance, key, value)
        };
        write_served_file(&path, &ConfigFile::Models, &text, &*self.group).map_err(io)
    }

    /// Refuses when another member of `group`, of either engine, is enabled at boot. A
    /// member whose boot state cannot be read refuses too. The caller holds the `writing`
    /// lock.
    fn group_boot_check(&self, instance: &str, group: &str) -> Result<(), ManagerError> {
        let (llama, strata) = self.node_records_locked()?;
        for (engine, record) in [(Engine::LlamaCpp, llama), (Engine::Strata, strata)] {
            for section in pai_core::ini::parse_sections(&record) {
                if section.id == instance
                    || record_key(&record, &section.id, "ExclusiveGroup").as_deref() != Some(group)
                {
                    continue;
                }
                if self
                    .service
                    .boot_enabled(engine, &section.id)
                    .map_err(ManagerError::Service)?
                {
                    return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                        key: "exclusive-group-boot",
                        values: vec![
                            pai_core::ids::instance_display(&record, &section.id),
                            group.to_string(),
                        ],
                    }));
                }
            }
        }
        Ok(())
    }

    /// Replaces the `Label` key of the instance's own section of its engine's
    /// record (`instance_engine`, S6d2): the text the web UI shows beside the
    /// id (IL1). Guarded as
    /// `set_instance_tags` is: the principal and the `configure` gate, the
    /// `writing` lock, and one action record for the whole call, done or
    /// refused. The rule is `pai_core::checks::instance_label`, applied before
    /// the record is read; the text lands trimmed by that very rule, spaces
    /// and tabs at the ends and nothing else, and the empty text, after the
    /// trim, REMOVES the key (never an empty key), so the reader sees no label
    /// and the UI falls back to the engine and the port. A label equal to
    /// ANOTHER instance's, ignoring letter case, is refused
    /// `instance-label-taken` naming who holds it, in either engine's record
    /// (S6d2), judged under the write lock; the section being written, in
    /// both records, is never the one the rule compares against, so an
    /// instance changing the letter case of its own label relabels itself. The label is nothing the engine reads: a running
    /// instance is relabelled without a stop, and nothing is rendered.
    pub fn set_instance_label<W: AsRequester>(
        &self,
        who: &W,
        instance: &str,
        label: &str,
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            self.rekeying_check(instance)?;
            valid_id(instance)?;
            pai_core::checks::instance_label(label).map_err(ManagerError::Invalid)?;
            let label = label.trim_matches([' ', '\t']);
            let dir = self.engine_dir(self.instance_engine(instance)?);
            let io = |e: std::io::Error| ManagerError::Io(e.kind());
            let record = read_record(&dir.join(INSTANCES_FILE)).map_err(io)?;
            let sections = pai_core::ini::parse_sections(&record);
            if !sections.iter().any(|section| section.id == instance) {
                return Err(ManagerError::NoInstance);
            }
            // Unique on the node, ignoring letter case, in both engines' records (S6d2): two
            // rows with one name defeat the point of a name. Not judged against the fallback
            // text, nor against ids. The section being written, in both records, is never one of
            // the ones compared: an instance changing the letter case of its own label relabels
            // itself, it does not clash with the text it already carries, and that text stays
            // taken for every other instance.
            let (llama, strata) = self.node_records_locked()?;
            if !label.is_empty() {
                let taken = label.to_lowercase();
                for text in [&llama, &strata] {
                    if let Some(other) =
                        pai_core::ini::parse_sections(text)
                            .into_iter()
                            .find(|section| {
                                section.id != instance
                                    && section
                                        .keys
                                        .get("Label")
                                        .is_some_and(|held| held.trim().to_lowercase() == taken)
                            })
                    {
                        return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                            key: "instance-label-taken",
                            values: vec![label.to_string(), other.id],
                        }));
                    }
                }
            }
            let text = if label.is_empty() {
                pai_core::ini::text::remove_key(&record, instance, "Label")
            } else {
                pai_core::ini::text::set_key(&record, instance, "Label", label)
            };
            write_served_file(
                &dir.join(INSTANCES_FILE),
                &ConfigFile::Models,
                &text,
                &*self.group,
            )
            .map_err(io)
        };
        let answer = run();
        self.record_action("set_instance_label", instance, Some(&who), &answer);
        answer
    }

    /// Sets the name of server profile `profile` (N3): the `Name` line of its
    /// `[Server]` section, written in place. The rule is
    /// [`with_profile_name`], judged against the display name of every OTHER
    /// server profile file. Guarded as `set_instance_label` is: the principal
    /// and the `configure` gate, the `writing` lock, and one action record for
    /// the whole call, done or refused. A profile with no file is
    /// [`ManagerError::NoServerProfile`]. The file is the one of the folder
    /// that holds the id ([`server_profile_home`]), and the name is judged
    /// against that folder's profiles. Nothing is rendered: no instance
    /// reads the name, so no service is asked.
    pub fn set_server_profile_name<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
        name: &str,
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            let io = |e: std::io::Error| ManagerError::Io(e.kind());
            let no_profile = || ManagerError::NoServerProfile(profile.to_string());
            let home = server_profile_home(&self.dirs(), profile)?.ok_or_else(no_profile)?;
            let dir = self.engine_dir(home);
            let path = server_profile_path(&dir, profile).ok_or_else(no_profile)?;
            if std::fs::symlink_metadata(&path).is_err() {
                return Err(no_profile());
            }
            let others: Vec<_> = server_profile_keys(&dir)?
                .into_iter()
                .filter(|(id, _)| id != profile)
                .collect();
            let text = std::fs::read_to_string(&path).map_err(io)?;
            let text = with_profile_name(
                &text,
                "Server",
                pai_core::profile_ids::Kind::Server,
                name,
                others,
            )?;
            write_served_file(
                &path,
                &ConfigFile::ServerProfile(profile.to_string()),
                &text,
                &*self.group,
            )
            .map_err(io)
        };
        let answer = run();
        self.record_action("set_server_profile_name", profile, Some(&who), &answer);
        answer
    }

    /// Sets the name of model profile `model` (N3): the `display-name` key of
    /// its section of `models.ini`, written in place. The rule is
    /// [`with_profile_name`], judged against the display name of every OTHER
    /// model section; the section is found as the file spells it, in any letter
    /// case. Guarded as `set_instance_profile_name` is, one action record for
    /// the call. An id no model profile can have (empty, `*`, or outside the
    /// model id rule) and a model the file has no section for are the keyed
    /// refusal `no-model-profile-named`, the first answered before the file is
    /// read. The write is a save that re-renders.
    pub fn set_model_profile_name<W: AsRequester>(
        &self,
        who: &W,
        model: &str,
        name: &str,
    ) -> Result<Affected, ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<Affected, ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            // The id is judged before the file, as the delete judges it: no
            // `*` and no empty id, so the refusal names the model and no more.
            let valid = !model.is_empty() && model != "*";
            if !valid || !pai_core::checks::valid_model_profile_id(model) {
                return Err(one_value_refusal("no-model-profile-named", model));
            }
            if record_mode() {
                return self.rename_in_record_mode(model, name);
            }
            let engine = self.model_engine(model)?;
            let path = self.engine_dir(engine).join("models.ini");
            let text = match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(e) => return Err(ManagerError::Io(e.kind())),
            };
            // The section is the one the file spells, whatever the letter case
            // the caller sent, so it is never compared against itself.
            let sections = pai_core::ini::parse_sections(&text);
            let Some(section) = sections
                .iter()
                .find(|section| section.id.eq_ignore_ascii_case(model))
                .map(|section| section.id.clone())
            else {
                return Err(one_value_refusal("no-model-profile-named", model));
            };
            let others = sections
                .into_iter()
                .filter(|other| other.id != section)
                .map(|other| (other.id, other.keys.into_iter().collect()))
                .collect();
            let before = text.clone();
            let text = with_profile_name(
                &text,
                &section,
                pai_core::profile_ids::Kind::Model,
                name,
                others,
            )?;
            // The name is a save that re-renders: the render moves only the
            // header of this model in the instances listing it, and the answer
            // is the apply's, as every save answers it.
            // The name verb is the one write that changes a display name: the save's keep of the
            // held names would undo it, so the pool is written here after the save's own checks.
            if engine == Engine::Strata {
                pai_core::strata_cfg::models_file(&text, &before).map_err(ManagerError::Invalid)?;
                self.write_strata_pool(&text)?;
                return Ok(Affected {
                    running: self.strata_running_touched()?,
                    not_converged: Vec::new(),
                });
            }
            self.write_served("models.ini", &text)
                .and_then(|pass| Ok(self.affected_of(&pass, self.running_listing(model)?)))
        };
        let answer = run();
        self.record_action("set_model_profile_name", model, Some(&who), &answer);
        answer
    }

    /// The display names of every profile of the three kinds (N4): the rows
    /// `kind` (`server`, `model`, `instance`), `id` and `name`, the name the
    /// profile's name key holds or else its id ([`display_name`]). Servers come
    /// in id order, as [`Self::server_profiles`] lists them; models and
    /// instance profiles in their file's order. A model's `[*]` section and an
    /// instance profile's `<p>/<m>` entry sections are no profile. Gated as a
    /// quiet read of `models.ini`: `control`, asked of polkit quietly, nothing
    /// written, no action record.
    pub fn profile_names(
        &self,
        who: &Requester,
    ) -> Result<Vec<pai_core::client::ProfileName>, ManagerError> {
        self.authorize_quietly(who, Action::Control)?;
        let mut rows = Self::profile_names_of(
            Engine::LlamaCpp,
            &self.engine_dir(Engine::LlamaCpp),
            &self.pool_text()?,
        )?;
        // Strata's folder follows llama.cpp's; a profile of the kind and id llama.cpp's folder
        // holds is llama.cpp's row (ARCHITECTURE.md, "Strata as the second engine", (8) decision 2).
        let strata = Self::profile_names_of(
            Engine::Strata,
            &self.engine_dir(Engine::Strata),
            &strata_pool_text(&self.dirs())?,
        )?;
        let kept: Vec<pai_core::client::ProfileName> = strata
            .into_iter()
            .filter(|row| !rows.iter().any(|r| r.kind == row.kind && r.id == row.id))
            .collect();
        rows.extend(kept);
        Ok(rows)
    }

    /// The profile names of one engine's folder `dir`, with `pool` its instance profile pool: the
    /// servers in id order, then the model profiles and the instance profiles in their file's
    /// order ([`Self::profile_names`]).
    fn profile_names_of(
        engine: Engine,
        dir: &std::path::Path,
        pool: &str,
    ) -> Result<Vec<pai_core::client::ProfileName>, ManagerError> {
        use pai_core::profile_ids::{display_name, Kind};
        let named = |kind: &str, id: &str, keys: &[(String, String)], k: Kind| {
            pai_core::client::ProfileName {
                kind: kind.to_string(),
                id: id.to_string(),
                name: display_name(keys, k, id),
            }
        };
        // The server rows answer as `server_profiles` lists them: a folder that
        // cannot be read gives none, and a file that cannot be read names
        // itself (its id, no keys).
        let mut servers: Vec<(String, Vec<(String, String)>)> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .filter_map(|entry| {
                        let file = entry.file_name().to_string_lossy().into_owned();
                        let Some(ConfigFile::ServerProfile(id)) = config_file(&file) else {
                            return None;
                        };
                        let keys = std::fs::read_to_string(entry.path())
                            .map(|text| pai_core::ini::section_keys(&text, "Server"))
                            .unwrap_or_default();
                        Some((id, keys))
                    })
                    .collect()
            })
            .unwrap_or_default();
        servers.sort_by(|a, b| a.0.cmp(&b.0));
        let mut rows = Vec::new();
        for (id, keys) in &servers {
            rows.push(named("server", id, keys, Kind::Server));
        }
        let models = match std::fs::read_to_string(dir.join("models.ini")) {
            Ok(text) => models_view(engine, &text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => models_view(engine, ""),
            Err(e) => return Err(ManagerError::Io(e.kind())),
        };
        for section in pai_core::ini::parse_sections(&models) {
            if section.id == "*" {
                continue;
            }
            let keys: Vec<(String, String)> = section
                .keys
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            rows.push(named("model", &section.id, &keys, Kind::Model));
        }
        for section in pai_core::ini::parse_sections(pool) {
            if section.id.contains('/') {
                continue;
            }
            let keys: Vec<(String, String)> = section
                .keys
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            rows.push(named("instance", &section.id, &keys, Kind::InstanceProfile));
        }
        Ok(rows)
    }

    /// Sets the name of instance profile `profile` (N3): the `Name` line of its
    /// section of the pool, written in place. The rule is [`with_profile_name`],
    /// judged against the display name of every OTHER profile of the pool (the
    /// entry sections `[<p>/<m>]` are no profile). Guarded as
    /// `set_server_profile_name` is, one action record for the call. A profile
    /// the pool has no section for is [`ManagerError::NoInstanceProfile`]. The
    /// pool is written quietly: no instance's render moves.
    pub fn set_instance_profile_name<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
        name: &str,
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            // An entry id `<p>/<m>` names no instance profile: refused before
            // the pool is read, so nothing is looked up or written.
            if !crate::paths::valid_instance_id(profile) {
                return Err(ManagerError::NoInstanceProfile(profile.to_string()));
            }
            // The pool is the profile's own engine's (S7m5).
            let engine = profile_engine(profile)?;
            let pool =
                read_pool_of(&self.dirs(), engine).map_err(|e| ManagerError::Io(e.kind()))?;
            let sections = pai_core::ini::parse_sections(&pool);
            if !sections.iter().any(|section| section.id == profile) {
                return Err(ManagerError::NoInstanceProfile(profile.to_string()));
            }
            let others = sections
                .into_iter()
                .filter(|section| section.id != profile && !section.id.contains('/'))
                .map(|section| (section.id, section.keys.into_iter().collect()))
                .collect();
            let text = with_profile_name(
                &pool,
                profile,
                pai_core::profile_ids::Kind::InstanceProfile,
                name,
                others,
            )?;
            self.write_pool_quiet(engine, &text)
        };
        let answer = run();
        self.record_action("set_instance_profile_name", profile, Some(&who), &answer);
        answer
    }

    /// Writes a new server profile of the engine `engine`: `server@<profile>.ini`
    /// rendered from the server config's defaults with `port` (`None` leaves the
    /// file no `Port` key, so the default port answers), written as a save
    /// writes it ([`write_served_file`]: mode [`file_mode`], group
    /// [`INSTANCE_GROUP`]). Nothing is ever overwritten: any entry already at
    /// that name, a dangling link included (the check is
    /// [`std::fs::symlink_metadata`], so the link's target is never created), is
    /// [`ManagerError::ServerProfileExists`], and the bytes that are there stay.
    /// The new file is judged by no address and no cap: it binds nothing (the
    /// design of `check_address`: a profile no instance runs is judged against
    /// nothing) and loads no model. The check for an entry and the write are
    /// safe together because every manager write holds `writing`. Guarded as a
    /// write of a served file is: the principal and `configure` gates, the
    /// `writing` lock, and one action record for the whole call, done or
    /// refused, with the profile as its target.
    pub fn create_server_profile<W: AsRequester>(
        &self,
        who: &W,
        engine: &str,
        profile: &str,
        port: Option<u16>,
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            known_engine(engine)?;
            let kind = Engine::from_name(engine).unwrap_or(Engine::LlamaCpp);
            // A Strata server profile has no Port key (its address is the instance's):
            // a port given for one is refused, not dropped.
            if kind == Engine::Strata && port.is_some() {
                return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                    key: "server-unknown-key",
                    values: vec!["Port".to_string()],
                }));
            }
            self.write_new_server_profile(profile, None, NewServer::Fresh(port), kind)
        };
        let answer = run();
        self.record_action("create_server_profile", profile, Some(&who), &answer);
        answer
    }

    /// The create of a server profile whose id the manager draws (N5): the id
    /// is drawn by [`Self::draw_server_profile_id`] under the `writing` lock, and
    /// the profile is written with the name `name`, judged as
    /// [`write_new_server_profile`] judges it. A copy of the profile `from` is
    /// written when `from` is not empty, without its name, and with `name`; an
    /// empty `from` is a new profile. The answer is the id. One action record
    /// for the call, targeted at the drawn id once one is drawn. Guarded as the
    /// create and the copy it reuses are.
    pub fn create_server_profile_named<W: AsRequester>(
        &self,
        who: &W,
        engine: &str,
        name: &str,
        from: &str,
    ) -> Result<String, ManagerError> {
        let who = who.as_requester();
        let mut drawn = String::new();
        let mut run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            known_engine(engine)?;
            drawn = self.draw_server_profile_id()?;
            let source = if from.is_empty() {
                NewServer::Fresh(None)
            } else {
                NewServer::Copy(from)
            };
            let kind = Engine::from_name(engine).unwrap_or(Engine::LlamaCpp);
            self.write_new_server_profile(&drawn, Some(name), source, kind)
        };
        let answer = run().map(|()| drawn.clone());
        let action = if from.is_empty() {
            "create_server_profile"
        } else {
            "copy_server_profile"
        };
        self.record_action(action, &drawn, Some(&who), &answer);
        answer
    }

    /// The write the server creates share (N5): the target checks of the create
    /// in their order (the id rule, then no entry at the name, a dangling link
    /// included), then the name when one is given, judged before anything is
    /// written by the name rule and unique among the display names of the
    /// server profiles, then the content check a save runs on the text
    /// ([`check_contents`]'s server profile arm), then the file. A fresh
    /// file is the render the create writes; a copy is the bytes of `from`
    /// with its name key dropped, the source read as the copy reads it. The
    /// name, when given, is set as the name key. The caller holds the
    /// `writing` lock. The bytes are written as a save writes them
    /// ([`write_served_file`]).
    fn write_new_server_profile(
        &self,
        profile: &str,
        name: Option<&str>,
        source: NewServer<'_>,
        engine: Engine,
    ) -> Result<(), ManagerError> {
        use pai_core::profile_ids::{check_name, check_names_unique, display_name, Kind};
        let io = |e: std::io::Error| ManagerError::Io(e.kind());
        // The engine's folder (S6c: Strata's own for a Strata profile). The name rule
        // `config_file` applies to `server@<x>.ini`: no name builds a path outside it.
        let dir = self.engine_dir(engine);
        let path = server_profile_path(&dir, profile)
            .ok_or_else(|| one_value_refusal("server-profile-bad-id", profile))?;
        if std::fs::symlink_metadata(&path).is_ok() {
            return Err(ManagerError::ServerProfileExists(server_label_at(
                &path, profile,
            )));
        }
        if let Some(name) = name {
            check_name(Kind::Server, name).map_err(ManagerError::Invalid)?;
            let others = if dir.is_dir() {
                server_profile_keys(&dir)?
            } else {
                Vec::new()
            };
            let taken = others
                .iter()
                .map(|(id, keys)| display_name(keys, Kind::Server, id));
            check_names_unique(name, taken).map_err(ManagerError::Invalid)?;
        }
        let fresh = matches!(source, NewServer::Fresh(_));
        let text = match source {
            NewServer::Fresh(port) => {
                // A Strata profile has no port of its own (S6c; `create_server_profile`
                // refuses one): the llama.cpp render is for llama.cpp's files only.
                if engine == Engine::Strata {
                    STRATA_SERVER_TEMPLATE.to_string()
                } else {
                    let cfg = crate::server_cfg::ServerConfig {
                        port: port.map(i32::from),
                        ..Default::default()
                    };
                    crate::server_cfg::render_for(&cfg, true)
                }
            }
            NewServer::Copy(from) => {
                // A source name the rule refuses is a source with no file: the
                // delete answers it the same way.
                let source = server_profile_path(&dir, from)
                    .ok_or_else(|| ManagerError::NoServerProfile(from.to_string()))?;
                let bytes = std::fs::read(&source).map_err(|e| match e.kind() {
                    std::io::ErrorKind::NotFound => ManagerError::NoServerProfile(from.to_string()),
                    other => ManagerError::Io(other),
                })?;
                // The bytes are text: the served-file write takes a text, and a
                // source that stopped being text is not a served file.
                let text = String::from_utf8(bytes)
                    .map_err(|_| ManagerError::Io(std::io::ErrorKind::InvalidData))?;
                pai_core::profile_ids::drop_name_key(&text, Kind::Server)
            }
        };
        let text = match name {
            Some(name) => pai_core::ini::text::set_key(
                &text,
                "Server",
                pai_core::profile_ids::name_key(Kind::Server),
                name,
            ),
            None => text,
        };
        // The content check a save runs on a server profile (the
        // `ConfigFile::ServerProfile` arm of [`check_contents`]): text a save
        // refuses is refused here too, and nothing is written.
        match engine {
            // A fresh Strata profile names no Backend and the create cannot set one, so only
            // its values are checked; the backend rule waits for a save that names one.
            Engine::Strata if fresh => {
                pai_core::strata_cfg::server_values(&text)
                    .map(|_| ())
                    .map_err(ManagerError::Invalid)?;
            }
            Engine::Strata => check_strata_server_text(&text)?,
            Engine::LlamaCpp => {
                pai_core::checks::server_file(&text, "").map_err(ManagerError::Invalid)?;
            }
        }
        // The folder is made only once the text is accepted, so a refused create leaves none.
        if fresh {
            make_config_dir(&dir).map_err(io)?;
        }
        write_served_file(
            &path,
            &ConfigFile::ServerProfile(profile.to_string()),
            &text,
            &*self.group,
        )
        .map_err(io)
    }

    /// The id of a new server profile (N5): drawn as [`Self::generated_id`]
    /// draws one, over the ids of the kind, so a `server@<id>.ini` entry on
    /// disk, a dangling link included, is taken and drawn again. The caller
    /// holds the `writing` lock.
    fn draw_server_profile_id(&self) -> Result<String, ManagerError> {
        self.draw_id(|id| {
            crate::paths::instance_ini(id)
                .is_some_and(|path| std::fs::symlink_metadata(path).is_ok())
                || server_profile_path(&self.engine_dir(Engine::Strata), id)
                    .is_some_and(|path| std::fs::symlink_metadata(path).is_ok())
        })
    }

    /// The create of an instance profile whose id the manager draws (N5): the
    /// id is drawn by [`Self::draw_instance_profile_id`] under the `writing`
    /// lock and the profile is written with the name `name`, judged as
    /// [`Self::write_new_instance_profile`] judges it. A copy of the profile
    /// `from` is written when `from` is not empty, with the entries `carry`
    /// names when it gives a list, with every entry when it gives none, and
    /// without the source's name; an empty `from` is a new profile running
    /// `server_profile`, and a carry list takes the copy branch whatever
    /// `from` names, an empty `from` with one refused as the copy's source
    /// check answers it, nothing written. The answer is the id. One action
    /// record for the call, targeted at the drawn id once one is drawn.
    pub fn create_instance_profile_named<W: AsRequester>(
        &self,
        who: &W,
        name: &str,
        server_profile: &str,
        from: &str,
        carry: Option<&[&str]>,
    ) -> Result<String, ManagerError> {
        let who = who.as_requester();
        let mut drawn = String::new();
        let mut run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            drawn = self.draw_instance_profile_id()?;
            let (source, engine) = if from.is_empty() && carry.is_none() {
                (
                    NewInstance::Fresh { server_profile },
                    server_profile_engine(&self.dirs(), server_profile),
                )
            } else {
                (NewInstance::Copy { from, carry }, profile_engine(from)?)
            };
            self.write_new_instance_profile(&drawn, Some(name), source, engine)
        };
        let answer = run().map(|()| drawn.clone());
        let action = if from.is_empty() && carry.is_none() {
            "create_instance_profile"
        } else {
            "copy_instance_profile"
        };
        self.record_action(action, &drawn, Some(&who), &answer);
        answer
    }

    /// The write the instance creates share (N5): the id rule and the check
    /// that no profile of the pool has the id, then the name when one is given,
    /// judged before anything is written by the name rule and unique among the
    /// display names of the pool's profiles. A fresh profile is appended to the
    /// pool as the create appends it and renders the instances that run it (no
    /// instance runs a new profile, so the render is the create's); a copy is
    /// the source's own section and either all of its entries or the entries
    /// its carry list names, appended without a render.
    /// The name, when given, is set as the name key of the profile's section.
    /// The caller holds the `writing` lock.
    fn write_new_instance_profile(
        &self,
        profile: &str,
        name: Option<&str>,
        source: NewInstance<'_>,
        engine: Engine,
    ) -> Result<(), ManagerError> {
        use pai_core::profile_ids::{check_name, check_names_unique, display_name, Kind};
        if !crate::paths::valid_instance_id(profile) {
            return Err(one_value_refusal("instance-profile-bad-id", profile));
        }
        let text = read_pool_of(&self.dirs(), engine).map_err(|e| ManagerError::Io(e.kind()))?;
        let rows = profile_rows(&text);
        if rows.iter().any(|row| row.id == profile) {
            return Err(ManagerError::InstanceProfileExists(instance_label(
                &text, profile,
            )));
        }
        // The other engine's pool holds the id too: a profile id is node-wide (S7m5).
        let other = match engine {
            Engine::LlamaCpp => Engine::Strata,
            Engine::Strata => Engine::LlamaCpp,
        };
        let other_text =
            read_pool_of(&self.dirs(), other).map_err(|e| ManagerError::Io(e.kind()))?;
        if profiles_hold(&other_text, profile) {
            return Err(ManagerError::InstanceProfileExists(instance_label(
                &other_text,
                profile,
            )));
        }
        if let Some(name) = name {
            check_name(Kind::InstanceProfile, name).map_err(ManagerError::Invalid)?;
            let others = rows.iter().map(|row| {
                display_name(
                    &pai_core::ini::section_keys(&text, &row.id),
                    Kind::InstanceProfile,
                    &row.id,
                )
            });
            check_names_unique(name, others).map_err(ManagerError::Invalid)?;
        }
        let named = |next: String| match name {
            Some(name) => pai_core::ini::text::set_key(
                &next,
                profile,
                pai_core::profile_ids::name_key(Kind::InstanceProfile),
                name,
            ),
            None => next,
        };
        match source {
            NewInstance::Fresh { server_profile } => {
                let no_profile = || ManagerError::NoServerProfile(server_profile.to_string());
                let dir = self.engine_dir(engine);
                let path = server_profile_path(&dir, server_profile).ok_or_else(no_profile)?;
                if std::fs::symlink_metadata(&path).is_err() {
                    return Err(no_profile());
                }
                let next = pai_core::instance_profiles::add_profile(&text, profile, server_profile);
                self.write_pool_in(engine, &text, &named(next)).map(|_| ())
            }
            NewInstance::Copy { from, carry } => {
                let row = rows
                    .iter()
                    .find(|row| row.id == from)
                    .ok_or_else(|| ManagerError::NoInstanceProfile(from.to_string()))?;
                if carry == Some(&[]) {
                    return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                        key: "instance-profile-empty-carry",
                        values: Vec::new(),
                    }));
                }
                if let Some(carry) = carry {
                    for model in carry {
                        if !row.entries.iter().any(|entry| entry == model) {
                            return Err(two_value_refusal(
                                "no-instance-profile-model",
                                from,
                                model,
                            ));
                        }
                    }
                }
                // The source's own section and carried entries come from the pool
                // text read under this lock, and every read of the pool takes the
                // same lock, so no write moves that text. The profile's own section
                // comes first, then the carried entries in the source's order.
                let models = read_models_pool(&self.dirs())?;
                let strata_models = read_models_pool_of(&self.dirs(), Engine::Strata)?;
                let strata_profiles = strata_pool_text(&self.dirs())?;
                let mut next = text.clone();
                let own = pai_core::ini::text::section_text(&text, from)
                    .ok_or(ManagerError::NoInstanceProfile(from.to_string()))?;
                let own = pai_core::profile_ids::drop_name_key(
                    &renamed_section(&own, profile),
                    Kind::InstanceProfile,
                );
                next = append_pool_section(&next, &own);
                for entry in &row.entries {
                    if let Some(carry) = carry {
                        if !carry.contains(&entry.as_str()) {
                            continue;
                        }
                    }
                    let body = pai_core::ini::text::section_text(&text, &format!("{from}/{entry}"))
                        .ok_or(ManagerError::Io(std::io::ErrorKind::UnexpectedEof))?;
                    // Each copied Shadow takes an id of its own, node-wide: no
                    // id the pool or any profile holds, nor one drawn above.
                    let copied = self.draw_id(|id| {
                        profiles_hold(&next, id)
                            || pai_core::ini::text::section_text(&models, id).is_some()
                            || profiles_hold(&strata_profiles, id)
                            || pai_core::ini::text::section_text(&strata_models, id).is_some()
                    })?;
                    let name = format!("{profile}/{copied}");
                    next = append_pool_section(&next, &renamed_section(&body, &name));
                }
                // No render: the new profile runs no instance, and the instance
                // that runs the source keeps running it.
                self.write_pool_quiet(engine, &named(next))
            }
        }
    }

    /// The id of a new instance profile (N5): drawn as [`Self::generated_id`]
    /// draws one, over the profiles of the pool, so a profile the pool holds is
    /// taken and drawn again. It also skips the sections of `models.ini` (any
    /// letter case). The caller holds the `writing` lock.
    fn draw_instance_profile_id(&self) -> Result<String, ManagerError> {
        self.draw_id(self.instance_profile_id_taken()?)
    }

    /// The ids an instance profile of either engine may not take: the pools and the
    /// `models.ini` files of llama.cpp and of Strata, read under the `writing` lock
    /// (ids are unique across engines, `ARCHITECTURE.md`, "Strata as the second engine",
    /// (8) decision 1). The caller holds the lock.
    fn instance_profile_id_taken(&self) -> Result<impl Fn(&str) -> bool, ManagerError> {
        let profiles = self.pool_text()?;
        let models = read_models_pool(&self.dirs())?;
        let strata_profiles = strata_pool_text(&self.dirs())?;
        let strata_models = read_models_pool_of(&self.dirs(), Engine::Strata)?;
        Ok(move |id: &str| {
            profiles_hold(&profiles, id)
                || pai_core::ini::text::section_text(&models, id).is_some()
                || profiles_hold(&strata_profiles, id)
                || pai_core::ini::text::section_text(&strata_models, id).is_some()
        })
    }

    /// The create of a model profile in the engine `engine` names (S7m4, `ARCHITECTURE.md`,
    /// "Strata as the second engine", (8) decision 5). `llama.cpp` writes what
    /// [`Self::create_model_profile_named`] writes; `strata` writes `[<id>]` with the name into
    /// Strata's pool ([`Self::write_strata_model_profile`]); an engine this node does not serve,
    /// Strata without its version file included, is `unknown-engine`, judged before an id is drawn.
    /// Guarded as the llama.cpp create is: `tune` first, the `As` form for the bff's account, one
    /// action record per call. The answer is the drawn id.
    pub fn create_model_profile_in_engine<W: AsRequester>(
        &self,
        who: &W,
        engine: &str,
        name: &str,
        from: &str,
        values: &[(String, String)],
    ) -> Result<String, ManagerError> {
        let who = who.as_requester();
        let mut drawn = String::new();
        let mut run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Tune)?;
            known_engine(engine)?;
            // The name arrives as `name`, once: judged as create_model_profile_named judges it.
            let name_key = pai_core::profile_ids::name_key(pai_core::profile_ids::Kind::Model);
            if let Some((key, _)) = values
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name_key))
            {
                return Err(one_value_refusal("model-profile-name-key", key));
            }
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            match Engine::from_name(engine) {
                // A refused create draws no id: the values are judged before the draw.
                Some(Engine::Strata) => {
                    let all = self.judge_strata_model_profile(name, values)?;
                    drawn = self.draw_model_profile_id()?;
                    self.write_strata_model_profile(&drawn, from, &all)
                }
                _ => {
                    drawn = self.draw_model_profile_id()?;
                    self.write_model_profile(&drawn, Some(name), from, values)
                }
            }
        };
        let answer = run().map(|()| drawn.clone());
        self.record_action("create_model_profile", &drawn, Some(&who), &answer);
        answer
    }

    /// The judge of a Strata model profile create (S7m4, decision 5), under the `writing` lock its
    /// caller holds and before an id is drawn. Every value is judged by S5's model checks
    /// (`check_model_key`, `check_model_value`) after the text rules llama.cpp's create runs. The
    /// name takes llama.cpp's model profile name rule and is unique among Strata's display names. Returns the values with the name among them.
    pub(super) fn judge_strata_model_profile(
        &self,
        name: &str,
        values: &[(String, String)],
    ) -> Result<Vec<(String, String)>, ManagerError> {
        use pai_core::profile_ids::{check_name, check_names_unique, display_name, Kind};
        let mut all = values.to_vec();
        all.push((
            pai_core::profile_ids::name_key(Kind::Model).to_string(),
            name.to_string(),
        ));
        for (key, value) in &all {
            create_key_text(key).map_err(ManagerError::Invalid)?;
            pai_core::checks::model_value_text(key, value).map_err(ManagerError::Invalid)?;
            pai_core::strata_cfg::check_model_key(key).map_err(ManagerError::Invalid)?;
            pai_core::strata_cfg::check_model_value(key, value).map_err(ManagerError::Invalid)?;
        }
        let profile: std::collections::BTreeMap<String, String> = all.iter().cloned().collect();
        pai_core::strata_cfg::check_model_profile(&profile).map_err(ManagerError::Invalid)?;
        check_name(Kind::Model, name).map_err(ManagerError::Invalid)?;
        let pool = read_models_pool_of(&self.dirs(), Engine::Strata)?;
        let others: Vec<String> = if record_mode() {
            self.all_model_names(None)?
        } else {
            pai_core::ini::parse_sections(&pool)
                .into_iter()
                .map(|section| {
                    display_name(
                        &pai_core::ini::section_keys(&pool, &section.id),
                        Kind::Model,
                        &section.id,
                    )
                })
                .collect()
        };
        check_names_unique(name, others).map_err(ManagerError::Invalid)?;
        Ok(all)
    }

    /// The write of a Strata model profile create (S7m4, decision 5), after [`Self::judge_strata_model_profile`]
    /// and the id draw, under the `writing` lock its caller holds: the id must be a model profile id
    /// that Strata's pool does not hold, and a clone's source must be a Strata profile
    /// (`no-model-profile-named`, nothing written). The section goes at the end of the pool, a clone
    /// takes its source's tags as llama.cpp's clone does, and the prune runs with the pool write.
    pub(super) fn write_strata_model_profile(
        &self,
        profile: &str,
        from: &str,
        all: &[(String, String)],
    ) -> Result<(), ManagerError> {
        use pai_core::profile_ids::{drop_name_key, Kind};
        pai_core::checks::model_profile_id(profile).map_err(ManagerError::Invalid)?;
        let pool = read_models_form_of(&self.dirs(), Engine::Strata)?;
        if pai_core::ini::text::section_text(&pool, profile).is_some() {
            return Err(one_value_refusal(
                "model-profile-name-taken",
                &model_label(&pool, profile),
            ));
        }
        let migrated = record_mode();
        let (neutral, form_values): (Vec<_>, Vec<_>) = if migrated {
            all.iter()
                .cloned()
                .partition(|(key, _)| pai_core::model_pool::NEUTRAL_KEYS.contains(&key.as_str()))
        } else {
            (Vec::new(), all.to_vec())
        };
        let all = form_values.as_slice();
        let eol = pai_core::ini::detect_eol(&pool);
        let mut section = String::new();
        if from.is_empty() {
            section.push_str(&format!("[{profile}]{eol}"));
        } else {
            let source = pai_core::ini::text::section_text(&pool, from)
                .ok_or_else(|| one_value_refusal("no-model-profile-named", from))?;
            let mut clone = drop_name_key(&cloned_section(&source, profile), Kind::Model);
            // The call's keys replace the source's lines: a key is written once in the section.
            for (key, _) in all {
                clone = pai_core::ini::text::remove_key(&clone, profile, key);
            }
            section.push_str(&clone);
        }
        let mut keys: Vec<&(String, String)> = all.iter().collect();
        keys.sort_by(|a, b| a.0.cmp(&b.0));
        for (key, value) in keys {
            section.push_str(&format!("{key} = {value}{eol}"));
        }
        let mut after = pool;
        pai_core::ini::text::push_separator(&mut after, eol);
        after.push_str(&section);
        // A pool a later save would refuse is never written: the same parse the save runs.
        if let Err(e) = pai_core::ini::strict_sections(&after) {
            return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                key: "strata-pool-line",
                values: vec![e.section.to_string(), e.key.to_string()],
            }));
        }
        if migrated {
            pai_core::model_pool::check_form(Engine::Strata, &after)
                .map_err(ManagerError::Invalid)?;
            self.write_model_record(&self.record_with_new(profile, from, &neutral)?)?;
        }
        self.write_strata_pool(&after)?;
        let record = read_model_tags(&self.dirs(), Engine::Strata)?;
        let tags = if from.is_empty() {
            Vec::new()
        } else {
            pai_core::model_tags::tags_of(&record, from)
        };
        self.write_model_tags(
            Engine::Strata,
            &record,
            &pai_core::model_tags::set(&record, profile, &tags),
        )
        .map_err(|e| ManagerError::Io(e.kind()))
    }

    /// Writes Strata's `models.ini` as `text` and drops the tags of the profiles it no longer holds
    /// ([`Self::prune_strata_tags`]). The caller holds the `writing` lock.
    pub(super) fn write_strata_pool(&self, text: &str) -> Result<(), ManagerError> {
        let io = |e: std::io::Error| ManagerError::Io(e.kind());
        let dir = self.engine_dir(Engine::Strata);
        make_config_dir(&dir).map_err(io)?;
        write_served_file(
            &dir.join("models.ini"),
            &ConfigFile::Models,
            text,
            &*self.group,
        )
        .map_err(io)?;
        self.prune_strata_tags(text).map_err(io)
    }

    /// The create of a model profile whose id the manager draws (N5): the id is
    /// drawn by [`Self::draw_model_profile_id`] under the `writing` lock, and the
    /// profile is written with the display name `name`, judged as
    /// [`Self::write_model_profile`] judges it. A clone of the profile `from` is
    /// written when `from` is not empty (its values as the create takes them);
    /// the answer is the id. One action record for the call, targeted at the
    /// drawn id once one is drawn.
    pub fn create_model_profile_named<W: AsRequester>(
        &self,
        who: &W,
        name: &str,
        from: &str,
        values: &[(String, String)],
    ) -> Result<String, ManagerError> {
        self.create_model_profile_in_engine(who, "llama.cpp", name, from, values)
    }

    /// Removes the server profile `profile` of the engine `engine`, when no
    /// instance points at it. A name the id rule refuses and a name with no
    /// file answer [`ManagerError::NoServerProfile`] (the name first, so a bad
    /// name never looks at a file); the record is read with [`read_record`], so
    /// a record that is not there names no instance and a record that cannot be
    /// read is [`ManagerError::Io`] rather than "unused": a profile a running
    /// instance reads is never removed on a read failure. The first section
    /// naming it is [`ManagerError::ServerProfileInUse`], naming that instance,
    /// and the file stays. Guarded as a write of a served file is: the
    /// principal and `configure` gates, the `writing` lock, and one action
    /// record for the whole call, done or refused, with the profile as its
    /// target. `default` is no special case: in use it is refused like any
    /// other, and unused it serves nothing.
    pub fn delete_server_profile<W: AsRequester>(
        &self,
        who: &W,
        engine: &str,
        profile: &str,
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            known_engine(engine)?;
            let io = |e: std::io::Error| ManagerError::Io(e.kind());
            let no_profile = || ManagerError::NoServerProfile(profile.to_string());
            let kind = Engine::from_name(engine).unwrap_or(Engine::LlamaCpp);
            let dir = self.engine_dir(kind);
            let path = server_profile_path(&dir, profile).ok_or_else(no_profile)?;
            if std::fs::symlink_metadata(&path).is_err() {
                return Err(no_profile());
            }
            let record = read_record(&dir.join(INSTANCES_FILE)).map_err(io)?;
            let pool = read_pool_of(&self.dirs(), kind).map_err(io)?;
            if let Some(holder) = record_holder(&record, &pool, profile) {
                return Err(ManagerError::ServerProfileInUse(
                    server_label_at(&path, profile),
                    holder,
                ));
            }
            std::fs::remove_file(&path).map_err(io)
        };
        let answer = run();
        self.record_action("delete_server_profile", profile, Some(&who), &answer);
        answer
    }

    /// Copies the server profile `from` of the engine `engine` to a new
    /// profile `profile`, byte for byte but for its name key. Guarded as a write of a served
    /// file is. The id and target checks are the create's, in its order; the
    /// source's file is read whole and written through the same temp file and
    /// rename, so the copy lands complete. The API key line rides with the
    /// bytes: the manager never hands a key to a client, and a client that
    /// cannot read a file cannot read the copy. The name key does not ride: the
    /// copy has none, and its id names it. No render, no record, no unit
    /// and no state: an instance running on the source keeps running on it.
    pub fn copy_server_profile<W: AsRequester>(
        &self,
        who: &W,
        engine: &str,
        from: &str,
        profile: &str,
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            known_engine(engine)?;
            let kind = Engine::from_name(engine).unwrap_or(Engine::LlamaCpp);
            self.write_new_server_profile(profile, None, NewServer::Copy(from), kind)
        };
        let answer = run();
        self.record_action("copy_server_profile", profile, Some(&who), &answer);
        answer
    }

    // ── The instance profile verbs ────────────────────────────────────────
    // The pool of instance profiles, its entries, the instance's profile and
    // its address (`ARCHITECTURE.md` "Instance profiles", slice IP3). A write
    // of the pool or of the record is a write of a served file: the principal
    // gate and the right (`configure`, `tune` for a model entry), the
    // `writing` lock, one action record for the
    // whole call, and the render of every instance from what is on disk. The
    // two reads take the same lock, so the text a read hands back as its
    // revision is one no write is changing.

    /// The node's instance profiles, in the pool's own order: each one its id,
    /// the server profile its section names, and the model profiles its entry
    /// sections give it. The rows carry no revision: the pool is one text, so
    /// only [`Self::instance_profile`] answers it. A read: no action record, no
    /// service manager, no byte written.
    pub fn instance_profiles<W: AsRequester>(
        &self,
        who: &W,
    ) -> Result<Vec<pai_core::client::InstanceProfileInfo>, ManagerError> {
        let who = who.as_requester();
        self.authorize_as(&who, Action::Tune)?;
        let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let mut rows = profile_rows(&self.pool_text()?);
        let taken: Vec<String> = rows.iter().map(|row| row.id.clone()).collect();
        rows.extend(
            profile_rows(&strata_pool_text(&self.dirs())?)
                .into_iter()
                .filter(|row| !taken.contains(&row.id)),
        );
        Ok(rows)
    }

    /// The instance profile `profile`, with the text of `instance-profiles.ini`
    /// as its revision: the pair a page of the pool sends back to
    /// [`Self::set_instance_profile`], which refuses when the pool no longer
    /// holds it. A profile the pool has no section for is
    /// [`ManagerError::NoInstanceProfile`], naming it. A read, as
    /// [`Self::instance_profiles`].
    pub fn instance_profile<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
    ) -> Result<pai_core::client::InstanceProfileInfo, ManagerError> {
        let who = who.as_requester();
        self.authorize_as(&who, Action::Tune)?;
        let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let find = |text: &str| profile_rows(text).into_iter().find(|row| row.id == profile);
        // llama.cpp's pool first; Strata's pool answers the profile llama.cpp's does not hold.
        let text = self.pool_text()?;
        let (text, row) = match find(&text) {
            Some(row) => (text, row),
            None => {
                let strata = strata_pool_text(&self.dirs())?;
                let row = find(&strata)
                    .ok_or_else(|| ManagerError::NoInstanceProfile(profile.to_string()))?;
                (strata, row)
            }
        };
        Ok(pai_core::client::InstanceProfileInfo {
            revision: text,
            ..row
        })
    }

    /// Writes a new instance profile `profile` running the server profile
    /// `server_profile`: the section is appended in the pool's own shape
    /// ([`pai_core::instance_profiles::add_profile`]), every byte before it the
    /// file's. The checks answer first: an id the rule refuses is the keyed
    /// `instance-profile-bad-id`, a name the pool has is
    /// [`ManagerError::InstanceProfileExists`], a server profile the engine has
    /// no file for is [`ManagerError::NoServerProfile`]. The new profile is
    /// switched on and runs nothing: it writes no record, and no instance
    /// renders it.
    pub fn create_instance_profile<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
        server_profile: &str,
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            let engine = server_profile_engine(&self.dirs(), server_profile);
            self.write_new_instance_profile(
                profile,
                None,
                NewInstance::Fresh { server_profile },
                engine,
            )
        };
        let answer = run();
        self.record_action("create_instance_profile", profile, Some(&who), &answer);
        answer
    }

    /// Removes the instance profile `profile`, with its entry sections: the
    /// entry sections are cut out first, then the profile's own section, every
    /// other byte of the file the file's own. A profile the pool has no section
    /// for is [`ManagerError::NoInstanceProfile`]. A profile is in use, and is
    /// [`ManagerError::InstanceProfileInUse`] naming the profile and the
    /// instance, two ways: an instance's record section names it, or the profile
    /// carries the id of an instance the record has, the profile of that
    /// instance's own, and the refusal names the profile the instance runs
    /// today. A profile in use is removed by switching its instances away and
    /// removing them first. The record is never written.
    pub fn delete_instance_profile<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            let io = |e: std::io::Error| ManagerError::Io(e.kind());
            // The holder is read in the profile's own engine record (S7m5).
            let engine = profile_engine(profile)?;
            let text = read_pool_of(&self.dirs(), engine).map_err(io)?;
            let row = profile_rows(&text)
                .into_iter()
                .find(|row| row.id == profile)
                .ok_or_else(|| ManagerError::NoInstanceProfile(profile.to_string()))?;
            let record = record_of(&self.dirs(), engine)?;
            // In use, in each of the two ways a profile is in use: an instance's
            // record section names it, and the profile carries the id of an
            // instance the record has, the profile the migration gave that
            // instance of its own. The refusal names the profile and the
            // instance, so the page can point at the instance and at the profile
            // it really runs.
            if let Some(holder) = instance_profile_holder(&record, profile) {
                // UL1b: the holder is named by its display name, the label
                // else `<engine> :<port>` (`ARCHITECTURE.md`, "The display
                // name"): the page names the instance with the name it shows.
                return Err(ManagerError::InstanceProfileInUse(
                    instance_label(&text, profile),
                    pai_core::ids::instance_display(&record, &holder),
                ));
            }
            if let Some(owner) = instance_owning_profile(&record, profile) {
                let runs = match instance_profile_of(&record, &owner) {
                    Some(id) => instance_label(&text, &id),
                    None => match record_key(&record, &owner, "ServerProfile") {
                        Some(id) => server_label_on_disk(&id),
                        None => instance_label(&text, profile),
                    },
                };
                return Err(ManagerError::InstanceProfileInUse(
                    runs,
                    pai_core::ids::instance_display(&record, &owner),
                ));
            }
            // The entry sections first, then the profile's own: every section
            // cut here is one the parse of the text returned listed, and the
            // pool is not moving under the `writing` lock.
            let mut next = text.clone();
            for entry in &row.entries {
                next = cut_section(&next, &format!("{profile}/{entry}"))?;
            }
            let next = cut_section(&next, profile)?;
            self.write_pool_in(engine, &text, &next).map(|_| ())
        };
        let answer = run();
        self.record_action("delete_instance_profile", profile, Some(&who), &answer);
        answer
    }

    /// Copies the instance profile `from` to a new profile `profile`, with
    /// its entry sections. Guarded as a write of a served file is. The id
    /// and target checks are the create's, in its order; the source's own
    /// section is copied with its keys but its name, its header renamed, and each
    /// entry section is copied whole, raw, in the source's order: the entry's
    /// keys are its state, and a copy carries it. No render, no record, no
    /// unit and no state: the copy names no instance, and an instance running
    /// the source keeps running it.
    pub fn copy_instance_profile<W: AsRequester>(
        &self,
        who: &W,
        from: &str,
        profile: &str,
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            let engine = profile_engine(from)?;
            self.write_new_instance_profile(
                profile,
                None,
                NewInstance::Copy { from, carry: None },
                engine,
            )
        };
        let answer = run();
        self.record_action("copy_instance_profile", profile, Some(&who), &answer);
        answer
    }

    /// Copies the instance profile `from` to a new profile `profile`, carrying
    /// only the entries `carry` names. The carried sections cross byte for byte
    /// in the source's order, the source's name drops, and the source is
    /// untouched. Guarded as a copy is.
    pub fn copy_instance_profile_carrying<W: AsRequester>(
        &self,
        who: &W,
        from: &str,
        profile: &str,
        carry: &[&str],
    ) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            let engine = profile_engine(from)?;
            self.write_new_instance_profile(
                profile,
                None,
                NewInstance::Copy {
                    from,
                    carry: Some(carry),
                },
                engine,
            )
        };
        let answer = run();
        self.record_action("copy_instance_profile", profile, Some(&who), &answer);
        answer
    }

    /// Adds a Shadow of the model profile `original` to the instance profile
    /// `profile` (STEP 31, ARCHITECTURE.md "Shadows: a model profile is a
    /// template, each instance profile entry is a Shadow of it"): the entry
    /// `[<profile>/<id>]` with `same-as = <original>` and `display-name = <name>`,
    /// `<id>` drawn node-wide, and, when `from_profile` is not empty, the
    /// hardware keys of its entry `[<from_profile>/<from_entry>]`. The name is
    /// judged as a model profile id is (the charset, an empty name included) and
    /// is unique among the names of this profile's Shadows, ignoring case. The
    /// checks answer before a byte is written; the answer is the new id and the
    /// running instances of the profile whose pair the write moved (IP3c).
    pub fn add_instance_profile_shadow<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
        original: &str,
        name: &str,
        from_profile: &str,
        from_entry: &str,
    ) -> Result<(String, Vec<String>), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(String, Vec<String>), ManagerError> {
            self.authorize_as(&who, Action::Tune)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            // The profile's own engine decides: its pool, its original and its keys (S7m6).
            let engine = profile_engine(profile)?;
            let text =
                read_pool_of(&self.dirs(), engine).map_err(|e| ManagerError::Io(e.kind()))?;
            let row = profile_rows(&text)
                .into_iter()
                .find(|row| row.id == profile)
                .ok_or_else(|| ManagerError::NoInstanceProfile(profile.to_string()))?;
            let io = |e: std::io::Error| ManagerError::Io(e.kind());
            let models = match engine {
                Engine::LlamaCpp => {
                    read_record(&self.engine_dir(Engine::LlamaCpp).join("models.ini"))
                        .map_err(io)?
                }
                Engine::Strata => read_models_pool_of(&self.dirs(), Engine::Strata)?,
            };
            if !pool_names_exactly(&models, original) {
                return Err(one_value_refusal("no-model-profile-named", original));
            }
            pai_core::checks::model_profile_id(name).map_err(ManagerError::Invalid)?;
            let names = profile_shadow_names(&text, profile, None);
            pai_core::profile_ids::check_names_unique(name, names)
                .map_err(ManagerError::Invalid)?;
            // An entry named with no source profile has nothing to copy from: a
            // refusal, not the plain add.
            if from_profile.is_empty() && !from_entry.is_empty() {
                return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                    key: "instance-profile-source-missing",
                    values: vec![from_entry.to_string()],
                }));
            }
            // The hardware keys of the source entry, judged as a save judges
            // them before anything is written.
            let mut keys: Vec<(String, String)> = Vec::new();
            if !from_profile.is_empty() {
                let source = profile_rows(&text)
                    .into_iter()
                    .find(|row| row.id == from_profile)
                    .ok_or_else(|| ManagerError::NoInstanceProfile(from_profile.to_string()))?;
                // The source entry is named as the remove names one: its id, a
                // Shadow's name, or the model of one Shadow (STEP 31).
                let from_entry =
                    match pai_core::instance_profiles::resolve_entry(&text, &source.id, from_entry)
                    {
                        pai_core::instance_profiles::EntryMatch::One(entry) => entry,
                        pai_core::instance_profiles::EntryMatch::None => {
                            return Err(two_value_refusal(
                                "no-instance-profile-model",
                                from_profile,
                                from_entry,
                            ))
                        }
                        pai_core::instance_profiles::EntryMatch::Several(ids) => {
                            return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                                key: "instance-profile-model-several",
                                values: ids,
                            }))
                        }
                    };
                keys = pai_core::ini::section_keys(&text, &format!("{from_profile}/{from_entry}"))
                    .into_iter()
                    .filter(|(key, _)| !is_reserved_entry_key(key))
                    .collect();
                check_shadow_values(engine, &keys).map_err(ManagerError::Invalid)?;
            }
            let id = self.draw_id(self.instance_profile_id_taken()?)?;
            if engine == Engine::LlamaCpp {
                check_entry_device_bound(
                    &self.dirs(),
                    &text,
                    profile,
                    &id,
                    original,
                    &row.server_profile,
                    &keys,
                )
                .map_err(ManagerError::Invalid)?;
            }
            let section = format!("{profile}/{id}");
            let mut next = shadow_text(&text, profile, &id, original, name, engine);
            for (key, value) in &keys {
                next = pai_core::ini::text::set_key(&next, &section, key, value);
            }
            self.write_pool_in(engine, &text, &next)
                .and_then(|_| self.running_using_in(engine, profile))
                .map(|running| (id, running))
        };
        let answer = run();
        self.record_action("add_instance_profile_shadow", profile, Some(&who), &answer);
        answer
    }

    /// Takes the model profile `model` away from the instance profile
    /// `profile`: its entry section goes, every other byte of the file the
    /// file's own, and the answer is the running instances of the profile whose
    /// pair the write moved off the pair their launch recorded (IP3c). A profile
    /// the pool has no section for is
    /// [`ManagerError::NoInstanceProfile`]; an entry the profile does not list
    /// is the keyed `no-instance-profile-model`, naming the profile and the
    /// model. Every instance running the profile renders again, so the model
    /// leaves its render.
    pub fn remove_instance_profile_model<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
        model: &str,
    ) -> Result<Vec<String>, ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<Vec<String>, ManagerError> {
            self.authorize_as(&who, Action::Tune)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            // The profile's own engine decides: its pool (S7m6).
            let engine = profile_engine(profile)?;
            let text =
                read_pool_of(&self.dirs(), engine).map_err(|e| ManagerError::Io(e.kind()))?;
            if !profile_rows(&text).iter().any(|row| row.id == profile) {
                return Err(ManagerError::NoInstanceProfile(profile.to_string()));
            }
            // The argument names the entry: its id, a Shadow's name, or the model
            // of one Shadow (STEP 31); several Shadows of the model are refused.
            let entry = match pai_core::instance_profiles::resolve_entry(&text, profile, model) {
                pai_core::instance_profiles::EntryMatch::One(entry) => entry,
                pai_core::instance_profiles::EntryMatch::None => {
                    return Err(two_value_refusal(
                        "no-instance-profile-model",
                        profile,
                        model,
                    ))
                }
                pai_core::instance_profiles::EntryMatch::Several(ids) => {
                    return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                        key: "instance-profile-model-several",
                        values: ids,
                    }))
                }
            };
            let section = format!("{profile}/{entry}");
            let next = match pai_core::ini::text::delete_section(&text, &section) {
                Some(next) => next,
                // No entry of that model: the profile does not list it, so the
                // remove is refused on its own conflict.
                None => {
                    return Err(two_value_refusal(
                        "no-instance-profile-model",
                        profile,
                        model,
                    ))
                }
            };
            self.write_pool_in(engine, &text, &next)
                .and_then(|_| self.running_using_in(engine, profile))
        };
        let answer = run();
        self.record_action(
            "remove_instance_profile_model",
            profile,
            Some(&who),
            &answer,
        );
        answer
    }

    /// Switches the Shadow `shadow` of the instance profile `profile` on or off
    /// (`ARCHITECTURE.md` "Switching a Shadow off"): the line `enabled = false`
    /// of its entry is written or removed, nothing else of the pool moves. Right
    /// `tune`, as the entry save. A profile the pool has no section for is
    /// [`ManagerError::NoInstanceProfile`], a Shadow the profile does not list is
    /// the keyed `no-instance-profile-model`; the same state again writes nothing
    /// and answers empty. Otherwise the pool is written and the running instances
    /// that use `profile` are answered, as the entry save answers.
    pub fn set_instance_profile_shadow_enabled<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
        shadow: &str,
        enabled: bool,
    ) -> Result<Affected, ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<Affected, ManagerError> {
            self.authorize_as(&who, Action::Tune)?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            // The profile's own engine decides: its pool (S7m6).
            let engine = profile_engine(profile)?;
            let text =
                read_pool_of(&self.dirs(), engine).map_err(|e| ManagerError::Io(e.kind()))?;
            let row = profile_rows(&text)
                .into_iter()
                .find(|row| row.id == profile)
                .ok_or_else(|| ManagerError::NoInstanceProfile(profile.to_string()))?;
            if !row.entries.iter().any(|entry| entry == shadow) {
                return Err(two_value_refusal(
                    "no-instance-profile-model",
                    profile,
                    shadow,
                ));
            }
            let next =
                pai_core::instance_profiles::set_entry_enabled(&text, profile, shadow, enabled);
            if next == text {
                return Ok(Affected {
                    running: Vec::new(),
                    not_converged: Vec::new(),
                });
            }
            // Strata runs one model at a time: a second Shadow on is refused, nothing written (S7m6).
            if engine == Engine::Strata && enabled {
                pai_core::strata_cfg::check_one_model(shadows_on(&next, profile))
                    .map_err(ManagerError::Invalid)?;
                let keys = pai_core::ini::section_keys(&text, &format!("{profile}/{shadow}"));
                let original = keys
                    .iter()
                    .rfind(|(key, _)| {
                        key.eq_ignore_ascii_case(pai_core::instance_profiles::SAME_AS)
                    })
                    .map_or(shadow, |(_, value)| value);
                self.check_strata_serveable(original, false, &keys)?;
            }
            self.write_pool_in(engine, &text, &next).and_then(|pass| {
                Ok(self.affected_of(&pass, self.running_using_in(engine, profile)?))
            })
        };
        let answer = run();
        self.record_action(
            "set_instance_profile_shadow_enabled",
            &format!("{profile}/{shadow}"),
            Some(&who),
            &answer,
        );
        answer
    }

    /// A Strata model profile save that adds `spec` is refused while a configuration of the
    /// profile that is switched on could not start with it, naming that configuration.
    fn check_strata_spec_added(
        &self,
        profile: &str,
        before: &str,
        after: &str,
    ) -> Result<(), ManagerError> {
        let keys = |text: &str, section: &str| {
            pai_core::ini::section_keys(text, section)
                .into_iter()
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        let model = keys(after, profile);
        if !model.contains_key("spec") || keys(before, profile).contains_key("spec") {
            return Ok(());
        }
        let text =
            read_pool_of(&self.dirs(), Engine::Strata).map_err(|e| ManagerError::Io(e.kind()))?;
        for found in pai_core::instance_profiles::parse(&text) {
            for entry in found.entries.iter().filter(|entry| entry.enabled) {
                let original = entry.same_as.as_ref().unwrap_or(&entry.model);
                let shadow = entry.keys.iter().cloned().collect();
                if original == profile
                    && pai_core::strata_cfg::check_serveable(&model, &shadow).is_err()
                {
                    let name = match &entry.name {
                        Some(name) => name.clone(),
                        None => model_label(
                            &read_models_pool_of(&self.dirs(), Engine::Strata)?,
                            original,
                        ),
                    };
                    return Err(one_value_refusal("strata-spec-needs-prefill-in", &name));
                }
            }
        }
        Ok(())
    }

    /// A Strata entry save's merged keys (its original model profile `original`'s, then the sent
    /// ones) must be ones `strata serve` can start (`strata_cfg::check_serveable`); a save that
    /// `moved` the original also judges them against its shape and files
    /// (`strata_cfg::check_new_original`).
    fn check_strata_serveable(
        &self,
        original: &str,
        moved: bool,
        values: &[(String, String)],
    ) -> Result<(), ManagerError> {
        let pool = read_models_pool_of(&self.dirs(), Engine::Strata)?;
        let keys = |pairs: Vec<(String, String)>| {
            pairs
                .into_iter()
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        let model_keys = keys(pai_core::ini::section_keys(&pool, original));
        let shadow_keys = keys(values.to_vec());
        pai_core::strata_cfg::check_serveable(&model_keys, &shadow_keys)
            .map_err(ManagerError::Invalid)?;
        if moved {
            pai_core::strata_cfg::check_new_original(&model_keys, &shadow_keys)
                .map_err(ManagerError::Invalid)?;
        }
        Ok(())
    }

    /// Writes the keys of the entry `[profile/model]` of `instance-profiles.ini`
    /// as `values` sent them, and answers the running instances that use
    /// `profile`: the form checks of the moved keys ride this write
    /// (`ARCHITECTURE.md` "Instance profiles"), the fit of the render they move is
    /// every instance's own ("Convergence": the entry that stops one instance's
    /// render lands, and that instance keeps its last good pair). The entry holds
    /// exactly the keys sent, in the order they were sent: the keys it carried and
    /// are not sent are gone, the model profile's own keys, which the entry does
    /// not name, are not touched, and the entry stands directly under the
    /// profile's own section.
    ///
    /// Every check answers before a byte is written, in this order: a profile
    /// the pool has no section for is [`ManagerError::NoInstanceProfile`], a
    /// pool no longer holding `revision`, the text the caller read, is
    /// [`ManagerError::Changed`], an entry the profile does not list is the
    /// keyed `no-instance-profile-model` naming the profile and the model, a key
    /// that stays in the model profile is the keyed `model-profile-stay-key`
    /// naming it, a `device` the entry does not hold yet and that lies outside
    /// the `Devices` of the instance profile's server profile is the keyed
    /// `model-profile-device-outside` naming it (DV1b), and the value rules of
    /// the keys (`not-whole-number-in-range`, `tensor-split-format`,
    /// `override-no-device`, the enums and the numbers, [`pai_core::checks`]'s
    /// own). Guarded as every write of a served file is: `tune` first, the
    /// `As` form answered only to the bff's account for a current member of
    /// `pai`, one record of the action log per call.
    /// A `display-name` renames the Shadow (S34a): the first one is judged as a
    /// new Shadow's name is and takes the entry's name line, or a new line after
    /// `same-as`; a second one is refused `model-profile-stay-key`.
    /// A `same-as` moves the Shadow to another model profile, its other lines
    /// kept: the first one must name a model profile of the profile's engine
    /// exactly (`no-model-profile-named`), and every check that reads the
    /// original reads the new one; a second one is refused
    /// `model-profile-stay-key`, as is any on an entry that holds none.
    /// Answers [`Affected`], as every save that re-renders does: the running
    /// instances the write left drifting, beside the rows of every instance whose
    /// pair the write did not leave ([`Self::affected_of`], IP3c). The save names
    /// no instance (IP4): the entry belongs to the profile, the page's revision
    /// is the pool's text, and every instance running the profile renders again.
    pub fn set_instance_profile_model<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
        model: &str,
        values: &[(String, String)],
        revision: &str,
    ) -> Result<Affected, ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<Affected, ManagerError> {
            self.authorize_as(&who, Action::Tune)?;
            // Read before the lock: a model's header is up to 128 MiB a shard.
            // `revision` is the pool's text, or the save is refused below.
            let moe_floor = check_entry_moe_floor(&self.dirs(), revision, profile, model, values);
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            // The profile's own engine decides: its pool (S7m6).
            let engine = profile_engine(profile)?;
            let text =
                read_pool_of(&self.dirs(), engine).map_err(|e| ManagerError::Io(e.kind()))?;
            let row = profile_rows(&text)
                .into_iter()
                .find(|row| row.id == profile)
                .ok_or_else(|| ManagerError::NoInstanceProfile(profile.to_string()))?;
            if revision != text {
                return Err(ManagerError::Changed);
            }
            if !row.entries.iter().any(|entry| entry == model) {
                return Err(two_value_refusal(
                    "no-instance-profile-model",
                    profile,
                    model,
                ));
            }
            // A `display-name` renames the Shadow (S34a): the first one is
            // checked as a new Shadow's name is, against the other entries of
            // the profile, and the entry's own name, id and original are left
            // out of the check. A second one stays in the values and is refused
            // by `check_entry_values`.
            let name_at = values.iter().position(|(key, _)| {
                key.eq_ignore_ascii_case(pai_core::profile_ids::MODEL_NAME_KEY)
            });
            let renamed = name_at.map(|at| values[at].clone());
            if let Some((_, name)) = &renamed {
                pai_core::checks::model_profile_id(name).map_err(ManagerError::Invalid)?;
                let names = profile_shadow_names(&text, profile, Some(model));
                pai_core::profile_ids::check_names_unique(name, names)
                    .map_err(ManagerError::Invalid)?;
            }
            // A `same-as` moves a Shadow to another model profile: the first one
            // is taken out as the name is, on an entry that holds the line.
            // Of two hand-written lines the reader serves the last.
            let held = pai_core::ini::section_keys(&text, &format!("{profile}/{model}"))
                .into_iter()
                .rfind(|(key, _)| key.eq_ignore_ascii_case(pai_core::instance_profiles::SAME_AS))
                .map(|(_, value)| value);
            let same_at = values.iter().position(|(key, _)| {
                held.is_some() && key.eq_ignore_ascii_case(pai_core::instance_profiles::SAME_AS)
            });
            // The model profile the entry serves once saved: the one sent, else
            // its `same-as`, else its own id.
            let original = same_at
                .map(|at| values[at].1.clone())
                .or_else(|| held.clone())
                .unwrap_or_else(|| model.to_string());
            let moved = same_at.is_some() && held.as_ref() != Some(&original);
            if moved {
                let models = read_models_pool_of(&self.dirs(), engine)?;
                if !pool_names_exactly(&models, &original) {
                    return Err(one_value_refusal("no-model-profile-named", &original));
                }
            }
            let values: Vec<(String, String)> = values
                .iter()
                .enumerate()
                .filter(|(at, _)| Some(*at) != name_at && Some(*at) != same_at)
                .map(|(_, pair)| pair.clone())
                .collect();
            check_shadow_values(engine, &values).map_err(ManagerError::Invalid)?;
            if engine == Engine::Strata {
                let held = pai_core::ini::section_keys(&text, &format!("{profile}/{model}"));
                pai_core::strata_cfg::check_changed_whole_numbers(
                    &values.iter().cloned().collect(),
                    &held.into_iter().collect(),
                )
                .map_err(ManagerError::Invalid)?;
                self.check_strata_serveable(&original, moved, &values)?;
            }
            // DV1b: a NEW `device` outside the instance profile's server
            // profile's `Devices` refuses here, before a byte is written
            // (ARCHITECTURE.md "DV", decision 3).
            // The refusal names the model profile the entry serves once saved.
            if engine == Engine::LlamaCpp {
                check_entry_device_bound(
                    &self.dirs(),
                    &text,
                    profile,
                    model,
                    &original,
                    &row.server_profile,
                    &values,
                )
                .map_err(ManagerError::Invalid)?;
                moe_floor.map_err(ManagerError::Invalid)?;
            }
            // The entry as the page sent it, written whole: every key it
            // carried and is not sent is gone, and the entry holds exactly what
            // the page sent, in the order it sent it. A Shadow keeps its
            // `same-as` line, first (STEP 31), naming the sent model, else the
            // file's; its name is the sent one (S34a), else the file's.
            let mut reserved: Vec<(String, String)> =
                pai_core::ini::section_keys(&text, &format!("{profile}/{model}"))
                    .into_iter()
                    .filter(|(key, _)| is_reserved_entry_key(key))
                    .map(|(key, value)| match &renamed {
                        Some((_, name))
                            if key.eq_ignore_ascii_case(pai_core::profile_ids::MODEL_NAME_KEY) =>
                        {
                            (key, name.clone())
                        }
                        _ if moved
                            && key.eq_ignore_ascii_case(pai_core::instance_profiles::SAME_AS) =>
                        {
                            (key, original.clone())
                        }
                        _ => (key, value),
                    })
                    .collect();
            // An entry with no name line takes the sent one right after `same-as`.
            if let Some((_, name)) = &renamed {
                if !reserved
                    .iter()
                    .any(|(key, _)| key.eq_ignore_ascii_case(pai_core::profile_ids::MODEL_NAME_KEY))
                {
                    let at = reserved
                        .iter()
                        .position(|(key, _)| {
                            key.eq_ignore_ascii_case(pai_core::instance_profiles::SAME_AS)
                        })
                        .map_or(0, |at| at + 1);
                    reserved.insert(
                        at,
                        (
                            pai_core::profile_ids::MODEL_NAME_KEY.to_string(),
                            name.clone(),
                        ),
                    );
                }
            }
            let keys: Vec<(String, String)> = reserved.into_iter().chain(values).collect();
            let next = write_entry_section(&text, profile, model, &keys);
            // The entry's values re-render every instance whose profile names
            // the model: the answer is the running ones the write left drifting,
            // beside the rows the write's pass left (IP3c).
            self.write_pool_in(engine, &text, &next).and_then(|pass| {
                Ok(self.affected_of(&pass, self.running_using_in(engine, profile)?))
            })
        };
        let answer = run();
        self.record_action(
            "set_instance_profile_model",
            &format!("{profile}/{model}"),
            Some(&who),
            &answer,
        );
        answer
    }

    /// Points the instance profile `profile` at the server profile
    /// `server_profile`, and answers [`Affected`] as every save that re-renders
    /// does (IP4a): the running instances the switch left running a pair that is
    /// not the pair on disk, beside the rows of the instances whose render the
    /// switch stopped ([`Self::affected_of`], IP3c). The switch moves the ground
    /// of every entry of the profile at once, so every instance running it
    /// renders again, and the fit of each render is that instance's own
    /// (`ARCHITECTURE.md` "Convergence": a switch that takes a card an entry
    /// names away lands, and the instances whose render stops on the card keep
    /// their last good pair). A profile the pool has no section for is
    /// [`ManagerError::NoInstanceProfile`], a server profile the node has no
    /// file for is [`ManagerError::NoServerProfile`]. Before the pool is
    /// written, the address every instance whose record section names `profile`
    /// would launch with once the pool points it at `server_profile` is judged
    /// as the address write judges one ([`Self::set_instance_address`]): a host
    /// that does not resolve is [`ManagerError::UnresolvableHost`], a port the
    /// web service or the gateway holds is [`ManagerError::AddressInUse`]
    /// naming the service, an address another instance holds is
    /// [`ManagerError::AddressInUse`] naming who holds it, and the engine's
    /// port is [`ManagerError::AddressInUse`] naming the holder, each with
    /// nothing written. The switch carries no
    /// revision: it is one set-like change, refused on its own conflict.
    /// Guarded as every write of a served file is.
    pub fn set_instance_profile_server<W: AsRequester>(
        &self,
        who: &W,
        profile: &str,
        server_profile: &str,
    ) -> Result<Affected, ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<Affected, ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            // The profile's own engine decides: its pool and its server profile folder (S7m5).
            let engine = profile_engine(profile)?;
            let text =
                read_pool_of(&self.dirs(), engine).map_err(|e| ManagerError::Io(e.kind()))?;
            if !profile_rows(&text).iter().any(|row| row.id == profile) {
                return Err(ManagerError::NoInstanceProfile(profile.to_string()));
            }
            let no_profile = || ManagerError::NoServerProfile(server_profile.to_string());
            let dir = self.engine_dir(engine);
            let path = server_profile_path(&dir, server_profile).ok_or_else(no_profile)?;
            if std::fs::symlink_metadata(&path).is_err() {
                return Err(no_profile());
            }
            // The address every instance of the profile would launch with once
            // the pool points it at the new server profile: judged as the
            // address write judges one, before the pool is written, so a
            // refusal leaves the pool's bytes unchanged. A profile no instance
            // names is judged on nothing. Strata's record carries the address
            // (S6c), so llama.cpp alone is judged.
            let next =
                pai_core::ini::text::set_key(&text, profile, "ServerProfile", server_profile);
            if engine == Engine::LlamaCpp {
                let record = self.read_record_locked()?;
                for section in pai_core::ini::parse_sections(&record) {
                    if instance_profile_of(&record, &section.id).as_deref() == Some(profile) {
                        self.judge_switch(&record, &next, &section.id, profile)?;
                    }
                }
            }
            self.write_pool_in(engine, &text, &next).and_then(|pass| {
                let running = if engine == Engine::LlamaCpp {
                    self.drift_running_using_profile(profile)?
                } else {
                    self.strata_running_using_profile(profile)?
                };
                Ok(self.affected_of(&pass, running))
            })
        };
        let answer = run();
        self.record_action("set_instance_profile_server", profile, Some(&who), &answer);
        answer
    }

    /// Points the instance `instance` at the instance profile `profile`: the
    /// `InstanceProfile` key of its section of the record, every other key of
    /// the section and every other section kept. The checks answer in this
    /// order: an instance the record has no section for is
    /// [`ManagerError::NoInstance`], a profile the pool has no section for is
    /// [`ManagerError::NoInstanceProfile`], and a pool no longer holding
    /// `revision`, the text the caller read, is [`ManagerError::Changed`]. Then
    /// the address the instance would launch with under `profile` is judged as
    /// the address write judges one ([`Self::set_instance_address`]), a section
    /// with no `Port` key taking the new server profile's port: a host that
    /// does not resolve is [`ManagerError::UnresolvableHost`], a port the web
    /// service or the gateway holds is [`ManagerError::AddressInUse`] naming
    /// the service, an address another instance holds is
    /// [`ManagerError::AddressInUse`] naming who holds it, and the engine's
    /// port is [`ManagerError::AddressInUse`] naming the holder, each with
    /// nothing written. A profile naming no server profile, or one whose file
    /// cannot be read, is judged on nothing, as [`Self::check_binding`] skips
    /// such an instance. The pool is never written: the switch moves the
    /// record's pointer, and every instance renders again from what is on disk.
    pub fn set_instance_profile<W: AsRequester>(
        &self,
        who: &W,
        instance: &str,
        profile: &str,
        revision: &str,
    ) -> Result<Affected, ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<Affected, ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            // The instance's own engine decides: its record, and the pool it must name a profile of (S7m5).
            let engine = self.instance_engine(instance)?;
            let record = record_of(&self.dirs(), engine)?;
            if let Some(refused) = rekeying_refusal(&record, instance) {
                return Err(refused);
            }
            if !pai_core::ini::parse_sections(&record)
                .iter()
                .any(|section| section.id == instance)
            {
                return Err(ManagerError::NoInstance);
            }
            let pool =
                read_pool_of(&self.dirs(), engine).map_err(|e| ManagerError::Io(e.kind()))?;
            if !profile_rows(&pool).iter().any(|row| row.id == profile) {
                return Err(ManagerError::NoInstanceProfile(profile.to_string()));
            }
            if pool != revision {
                return Err(ManagerError::Changed);
            }
            if engine == Engine::LlamaCpp {
                self.judge_switch(&record, &pool, instance, profile)?;
            }
            let text =
                pai_core::ini::text::set_key(&record, instance, INSTANCE_PROFILE_KEY, profile);
            // The record carries the instance profile and the address of every
            // instance, so the write re-renders them all: the answer is the
            // states it left (IP3c), read from the pass it ran.
            self.write_record_in(engine, &text).and_then(|pass| {
                let running = if engine == Engine::LlamaCpp {
                    self.drift_running()?
                } else {
                    self.strata_active(vec![instance.to_string()])
                };
                Ok(self.affected_of(&pass, running))
            })
        };
        let answer = run();
        self.record_action("set_instance_profile", instance, Some(&who), &answer);
        answer
    }

    /// Judges the address the instance `instance` would launch with once the
    /// pool text `pool` points the instance profile `profile` at a server
    /// profile: that server profile's, with the record's own `Hostname` and
    /// `Port` over it (the switch moves the profile alone). Judged in the
    /// address write's order, the instance itself out of the walk: it moves its
    /// own profile. A profile with no readable server profile has no address to
    /// judge. The first refusal is the answer, nothing written by the judgment
    /// itself.
    fn judge_switch(
        &self,
        record: &str,
        pool: &str,
        instance: &str,
        profile: &str,
    ) -> Result<(), ManagerError> {
        if let Some(cfg) = switch_cfg(pool, instance, profile) {
            // The addresses the switched instance binds: its own `Bind` choice
            // resolved over the machine's interfaces when its section carries a
            // readable one (BL3b: the choice IS the address, so the profile's
            // `Hostname` behind it, resolvable or a wildcard, is not the
            // section's address), else the profile's with the record's own
            // `Hostname` over it, the way the launch binds.
            let mine = match record_key(record, instance, "Bind")
                .and_then(|text| pai_core::bind::parse(&text).ok())
            {
                Some(bind) => Binding {
                    port: cfg.port_or_default(),
                    ips: pai_core::bind::resolve(&bind, &bind_interfaces(&(self.interfaces)())),
                },
                None => binding(&cfg, &self.resolver).map_err(ManagerError::UnresolvableHost)?,
            };
            component_port_taken(u16::try_from(cfg.port_or_default()).ok())?;
            self.check_binding(&mine, |id| id == instance)?;
            if let Ok(given) = u16::try_from(cfg.port_or_default()) {
                self.port_taken_by_engine(record, instance, given)?;
            }
        }
        Ok(())
    }

    /// Sets the address of the instance `instance` to `host` and `port`: the
    /// record's `Hostname` and `Port` keys of its section, every other key of
    /// the section and every other section kept. The empty host removes the
    /// key, leaving the server profile's bind; the port travels as text, as
    /// every address text on the wire. The checks answer in this order: an
    /// instance the record has no section for is [`ManagerError::NoInstance`],
    /// a record no longer holding `revision` is [`ManagerError::Changed`], a
    /// port outside [`pai_core::checks::PORT`] is the keyed
    /// `not-whole-number-in-range`, a host carrying a control character is
    /// [`ManagerError::UnresolvableHost`], a port the web service or the gateway
    /// holds is [`ManagerError::AddressInUse`] naming the service whatever the
    /// address ([`component_port_taken`]), and an address another instance or
    /// the web service holds is [`ManagerError::AddressInUse`] naming who holds it
    /// ([`Self::check_binding`], the instance itself out of the walk: it moves
    /// its own address). The instance's render is written from what is on disk.
    pub fn set_instance_address<W: AsRequester>(
        &self,
        who: &W,
        instance: &str,
        host: &str,
        port: &str,
        revision: &str,
    ) -> Result<Affected, ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<Affected, ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            self.rekeying_check(instance)?;
            let engine = self.instance_engine(instance)?;
            let (llama, strata) = self.node_records_locked()?;
            let record = match engine {
                Engine::LlamaCpp => llama.clone(),
                Engine::Strata => strata.clone(),
            };
            if !pai_core::ini::parse_sections(&record)
                .iter()
                .any(|section| section.id == instance)
            {
                return Err(ManagerError::NoInstance);
            }
            if record != revision {
                return Err(ManagerError::Changed);
            }
            let port =
                pai_core::ini::parse_int_in(port, &pai_core::checks::PORT).ok_or_else(|| {
                    ManagerError::Invalid(pai_core::checks::Refusal {
                        key: "not-whole-number-in-range",
                        values: vec![
                            "Port".to_string(),
                            port.trim().to_string(),
                            pai_core::checks::PORT.start().to_string(),
                            pai_core::checks::PORT.end().to_string(),
                        ],
                    })
                })?;
            let host = host.trim();
            // A host is written as the record's `Hostname`, so a control
            // character in it forges a line of the file: it is no host of this
            // node, and the answer lands before anything is written.
            if host.chars().any(char::is_control) {
                return Err(ManagerError::UnresolvableHost(host.to_string()));
            }
            // The binding the instance would have after the write: its own
            // server profile's address, as `instance_cfg` reads it, with the
            // `Hostname` and `Port` this verb writes over it. An empty host
            // removes the record's key, leaving the profile's bind.
            let mut cfg = crate::server_cfg::from_text(
                &profile_file_in(&self.engine_dir(engine), instance)
                    .and_then(|file| std::fs::read_to_string(file).ok())
                    .unwrap_or_default(),
            );
            if !host.is_empty() {
                cfg.hostname = Some(host.to_string());
            }
            cfg.port = Some(port);
            let mine = binding(&cfg, &self.resolver).map_err(ManagerError::UnresolvableHost)?;
            component_port_taken(u16::try_from(port).ok())?;
            self.check_binding(&mine, |id| id == instance)?;
            // The port of an engine belongs to one instance of the node,
            // whatever the host (UL1b, "Amendment: generated ids",
            // "Uniqueness"): `check_binding` judges the whole address, and an
            // engine answers its one port on every address of the node. The
            // range check above bounds the port to what a socket carries, so a
            // port that does not convert is no address of this node.
            if let Ok(given) = u16::try_from(port) {
                self.port_taken_by_engine(&llama, instance, given)?;
            }
            let text = pai_core::ini::text::set_key(&record, instance, "Port", &port.to_string());
            let text = if host.is_empty() {
                pai_core::ini::text::remove_key(&text, instance, "Hostname")
            } else {
                pai_core::ini::text::set_key(&text, instance, "Hostname", host)
            };
            // BL3: the explicit address is the way back to a single address
            // (kept for scripts), so the section's bind choice and dynamic
            // flag go with it (ARCHITECTURE.md "Bind addresses as a choice,
            // and a dynamic port": `SetInstanceAddress` removes `Bind` and
            // `DynamicPort`).
            let text = pai_core::ini::text::remove_key(&text, instance, "Bind");
            let text = pai_core::ini::text::remove_key(&text, instance, "DynamicPort");
            let moved = address_keys(&record, instance) != address_keys(&text, instance);
            // The record carries the instance profile and the address of every
            // instance, so the write re-renders them all: the answer is the
            // states it left (IP3c), read from the pass it ran.
            self.write_record_in(engine, &text)
                .and_then(|pass| self.affected_of_record(engine, &pass, instance, moved))
        };
        let answer = run();
        self.record_action("set_instance_address", instance, Some(&who), &answer);
        answer
    }

    /// BL3: `SetInstanceBind`, an instance's bind choice and dynamic port
    /// (ARCHITECTURE.md "Bind addresses as a choice, and a dynamic port"): the
    /// address default's checks and write path with the bind check in place of
    /// the host. The same rights, revision (the record's text) and affected
    /// answer as [`Self::set_instance_address`]. The checks answer in this
    /// order: an instance the record has no section for is
    /// [`ManagerError::NoInstance`], a record no longer holding `revision` is
    /// [`ManagerError::Changed`], the bind through
    /// [`pai_core::checks::bind_value`] (its grammar, the machine's
    /// interfaces, the names the section's stored `Bind` already holds), the
    /// port by the dynamic rule ([`dynamic_draw`]) when `dynamic`, else as
    /// typed (`not-whole-number-in-range`), a port the web service or the
    /// gateway holds [`ManagerError::AddressInUse`] ([`component_port_taken`]),
    /// an address another instance or a component holds on the resolved
    /// addresses [`ManagerError::AddressInUse`] ([`Self::check_binding`], the
    /// instance itself out: it moves its own address), and the port another
    /// engine of the node holds [`ManagerError::AddressInUse`] naming the
    /// holder ([`Self::port_taken_by_engine`], UL1b). The write sets `Bind`
    /// (canonical), `Port` and `DynamicPort` (true when dynamic, removed
    /// otherwise) and removes the section's `Hostname`; every other byte of
    /// the record stays, and the render pass every write runs gives the
    /// instance the launch file carrying the choice.
    pub fn set_instance_bind<W: AsRequester>(
        &self,
        who: &W,
        instance: &str,
        bind: &str,
        port: &str,
        dynamic: bool,
        revision: &str,
    ) -> Result<Affected, ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<Affected, ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            self.rekeying_check(instance)?;
            let engine = self.instance_engine(instance)?;
            let (llama, strata) = self.node_records_locked()?;
            let record = match engine {
                Engine::LlamaCpp => llama.clone(),
                Engine::Strata => strata.clone(),
            };
            if !pai_core::ini::parse_sections(&record)
                .iter()
                .any(|section| section.id == instance)
            {
                return Err(ManagerError::NoInstance);
            }
            if record != revision {
                return Err(ManagerError::Changed);
            }
            // The bind choice, against the machine's interfaces and the names
            // the section's stored `Bind` already holds (an unplugged NIC
            // blocks no port change).
            let stored = record_key(&record, instance, "Bind").unwrap_or_default();
            pai_core::checks::bind_value(bind, &stored, &bind_interfaces(&(self.interfaces)()))
                .map_err(ManagerError::Invalid)?;
            let bind = pai_core::bind::parse(bind).map_err(ManagerError::Invalid)?;
            // The port: drawn by the dynamic rule when the flag is ticked (the
            // typed one is then no answer), else as typed; an explicit choice
            // with no typed port keeps the section's own port, a port the
            // caller never names moving no address.
            let (port, given) = if dynamic {
                let drawn = dynamic_draw(
                    &[&llama, &strata],
                    instance,
                    current_port(&record, instance),
                )?;
                (i32::from(drawn), Some(drawn))
            } else if port.trim().is_empty() {
                let kept = current_port(&record, instance).ok_or_else(|| {
                    ManagerError::Invalid(pai_core::checks::Refusal {
                        key: "not-whole-number-in-range",
                        values: vec![
                            "Port".to_string(),
                            String::new(),
                            pai_core::checks::PORT.start().to_string(),
                            pai_core::checks::PORT.end().to_string(),
                        ],
                    })
                })?;
                (i32::from(kept), Some(kept))
            } else {
                let port = pai_core::ini::parse_int_in(port, &pai_core::checks::PORT).ok_or_else(
                    || {
                        ManagerError::Invalid(pai_core::checks::Refusal {
                            key: "not-whole-number-in-range",
                            values: vec![
                                "Port".to_string(),
                                port.trim().to_string(),
                                pai_core::checks::PORT.start().to_string(),
                                pai_core::checks::PORT.end().to_string(),
                            ],
                        })
                    },
                )?;
                (port, u16::try_from(port).ok())
            };
            // The binding the instance would have after the write: the
            // choice resolved over the machine's interfaces, on the port.
            let mine = Binding {
                port,
                ips: pai_core::bind::resolve(&bind, &bind_interfaces(&(self.interfaces)())),
            };
            component_port_taken(given)?;
            self.check_binding(&mine, |id| id == instance)?;
            // The port of an engine belongs to one instance of the node,
            // whatever the host (UL1b): as `set_instance_address` judges it.
            if let Some(given) = given {
                self.port_taken_by_engine(&llama, instance, given)?;
            }
            let text = pai_core::ini::text::set_key(&record, instance, "Port", &port.to_string());
            let text = pai_core::ini::text::set_key(
                &text,
                instance,
                "Bind",
                &pai_core::bind::canonical(&bind),
            );
            // The dynamic flag: `true` when ticked, no line otherwise (the
            // row reads the flag alone, so an absent line and a `false`
            // read the same).
            let text = if dynamic {
                pai_core::ini::text::set_key(&text, instance, "DynamicPort", "true")
            } else {
                pai_core::ini::text::remove_key(&text, instance, "DynamicPort")
            };
            // A bind write removes the section's `Hostname`: the choice is
            // the address now.
            let text = pai_core::ini::text::remove_key(&text, instance, "Hostname");
            let moved = address_keys(&record, instance) != address_keys(&text, instance);
            self.write_record_in(engine, &text)
                .and_then(|pass| self.affected_of_record(engine, &pass, instance, moved))
        };
        let answer = run();
        self.record_action("set_instance_bind", instance, Some(&who), &answer);
        answer
    }

    /// The text of `instances.ini`, read as [`read_record`] does: a file that
    /// is not there reads as an empty one, and a read that fails for any other
    /// reason is the verb's own answer before anything is written. Taken under
    /// the `writing` lock, as every write of the record is.
    fn read_record_locked(&self) -> Result<String, ManagerError> {
        read_record(&self.engine_dir(Engine::LlamaCpp).join(INSTANCES_FILE))
            .map_err(|e| ManagerError::Io(e.kind()))
    }

    /// The texts of llama.cpp's `instances.ini` and Strata's, both read under the `writing` lock
    /// (S6d2): a verb acts on its instance's engine's record, and the node-wide checks walk both.
    fn node_records_locked(&self) -> Result<(String, String), ManagerError> {
        let strata = read_record(&self.engine_dir(Engine::Strata).join(INSTANCES_FILE))
            .map_err(|e| ManagerError::Io(e.kind()))?;
        Ok((self.read_record_locked()?, strata))
    }

    /// The state a write of `engine`'s record left (IP3c). llama.cpp's record renders the
    /// instances. Strata's has no render (S6 decision 2): the one instance `id` whose address
    /// moved (`moved`) is answered `running` when its unit is Active (S6d2), and nothing else.
    fn affected_of_record(
        &self,
        engine: Engine,
        pass: &[(String, pai_core::checks::Refusal)],
        id: &str,
        moved: bool,
    ) -> Result<Affected, ManagerError> {
        match engine {
            Engine::LlamaCpp => Ok(self.affected_of(pass, self.drift_running()?)),
            Engine::Strata => {
                // A status that cannot be read answers not Active, as `drift_running` reads it: the
                // save has landed, and a failed read of the unit must not turn it into an error.
                let active = self
                    .service
                    .status(Engine::Strata, id)
                    .is_ok_and(|state| state == UnitState::Active);
                Ok(Affected {
                    running: if moved && active {
                        vec![id.to_string()]
                    } else {
                        Vec::new()
                    },
                    not_converged: Vec::new(),
                })
            }
        }
    }

    /// The re-key refusal of `instance`, judged on the record as it stands. The
    /// caller holds the `writing` lock, so the check and its write are one step.
    fn rekeying_check(&self, instance: &str) -> Result<(), ManagerError> {
        match rekeying_refusal(&self.read_record_locked()?, instance) {
            Some(refused) => Err(refused),
            None => Ok(()),
        }
    }

    /// The text of `instance-profiles.ini`, as [`read_pool`] reads it.
    pub(super) fn pool_text(&self) -> Result<String, ManagerError> {
        read_pool(&self.dirs()).map_err(|e| ManagerError::Io(e.kind()))
    }

    /// The Strata instances of `ids` whose unit is active: the `running` answer of a Strata write
    /// (S7m5, `ARCHITECTURE.md`, "Strata as the second engine", (8) decision 4). Strata has no
    /// launch pair to compare, so the active units of the instances the write touched are the answer.
    fn strata_active(&self, ids: Vec<String>) -> Vec<String> {
        ids.into_iter()
            .filter(|id| {
                self.service
                    .status(Engine::Strata, id)
                    .is_ok_and(|state| state == UnitState::Active)
            })
            .collect()
    }

    /// The Strata instances whose record section runs `profile`, the active ones (S7m5, decision 4).
    fn strata_running_using_profile(&self, profile: &str) -> Result<Vec<String>, ManagerError> {
        let record = record_of(&self.dirs(), Engine::Strata)?;
        let ids = pai_core::ini::parse_sections(&record)
            .into_iter()
            .map(|section| section.id)
            .filter(|id| instance_profile_of(&record, id).as_deref() == Some(profile))
            .collect();
        Ok(self.strata_active(ids))
    }

    /// The running instances a write of `engine`'s pool for the instance profile `profile` answers
    /// (S7m6): llama.cpp's [`Self::drift_running_using_profile`], Strata's
    /// [`Self::strata_running_using_profile`] (decision 4).
    fn running_using_in(&self, engine: Engine, profile: &str) -> Result<Vec<String>, ManagerError> {
        match engine {
            Engine::LlamaCpp => self.drift_running_using_profile(profile),
            Engine::Strata => self.strata_running_using_profile(profile),
        }
    }

    /// The instances a write of the instance profile `profile` answers as
    /// `running` (IP3c, `ARCHITECTURE.md` "Convergence"): the ones of the record
    /// running that profile, in the record's own order, the write left running a
    /// pair that is not the pair their launch recorded. The compare comes BEFORE
    /// the state is asked, so a write asks the service manager for nothing past a
    /// pair that moved (the IP3c review): an instance that recorded no pair
    /// applied nothing, and one that stands on its record drifts by no
    /// definition. Call it after the write, on the pair the write left.
    fn drift_running_using_profile(&self, profile: &str) -> Result<Vec<String>, ManagerError> {
        let record = self.read_record_locked()?;
        Ok(pai_core::ini::parse_sections(&record)
            .into_iter()
            .map(|section| section.id)
            .filter(|id| instance_profile_of(&record, id).as_deref() == Some(profile))
            .filter(|id| self.pair_moved(id))
            .filter(|id| {
                self.service
                    .status(Engine::LlamaCpp, id)
                    .is_ok_and(|state| state == UnitState::Active)
            })
            .collect())
    }

    /// The active instances of this node whose instance profile lists the model
    /// `model` as an entry and whose launch pair has moved, as the other save
    /// answers do (`pair_moved`): the rename moves the header they render. Taken
    /// under the `writing` lock, after the write.
    fn running_listing(&self, model: &str) -> Result<Vec<String>, ManagerError> {
        let record = self.read_record_locked()?;
        let pool = match read_pool(&self.dirs()) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(ManagerError::Io(e.kind())),
        };
        let rows = profile_rows(&pool);
        Ok(pai_core::ini::parse_sections(&record)
            .into_iter()
            .map(|section| section.id)
            .filter(|id| {
                instance_profile_of(&record, id).is_some_and(|profile| {
                    rows.iter().any(|row| {
                        row.id == profile && row.entries.iter().any(|entry| entry == model)
                    })
                })
            })
            .filter(|id| self.pair_moved(id))
            .filter(|id| {
                self.service
                    .status(Engine::LlamaCpp, id)
                    .is_ok_and(|state| state == UnitState::Active)
            })
            .collect())
    }

    /// Writes the instance profile pool `text` and renders nothing: the
    /// served-file write on its own, for the one pool write that can change no
    /// instance's render, [`Self::copy_instance_profile`]: its new sections are
    /// a profile no instance runs.
    fn write_pool_quiet(&self, engine: Engine, text: &str) -> Result<(), ManagerError> {
        let io = |e: std::io::Error| ManagerError::Io(e.kind());
        let dir = self.engine_dir(engine);
        make_config_dir(&dir).map_err(io)?;
        write_served_file(
            &dir.join(INSTANCE_PROFILES_FILE),
            &ConfigFile::Models,
            text,
            &*self.group,
        )
        .map_err(io)
    }

    /// The pool write of a create by engine: llama.cpp's is [`Self::write_pool`]; Strata's pool
    /// is written as it is, and no render runs (Strata's render is its launch's, S6b).
    pub(super) fn write_pool_in(&self, engine: Engine, before: &str, text: &str) -> RenderPass {
        if engine == Engine::LlamaCpp {
            return self.write_pool(before, text);
        }
        if text == before {
            return Ok(Vec::new());
        }
        let io = |e: std::io::Error| ManagerError::Io(e.kind());
        let dir = self.engine_dir(engine);
        make_config_dir(&dir).map_err(io)?;
        write_served_file(
            &dir.join(INSTANCE_PROFILES_FILE),
            &ConfigFile::Models,
            text,
            &*self.group,
        )
        .map_err(io)?;
        Ok(Vec::new())
    }

    /// Writes the instance profile pool `text` over the text `before` the file
    /// holds, then renders every instance from what is on disk: the entry
    /// sections of a profile ARE its model list, so a pool write changes what
    /// the instances running it render. A text that did not change writes no
    /// byte and renders nothing. The write stands whatever the renders do, as
    /// [`Self::check_and_write`]'s does: the caller is told the first failure
    /// in id order.
    fn write_pool(&self, before: &str, text: &str) -> RenderPass {
        if text == before {
            return Ok(Vec::new());
        }
        self.write_served(INSTANCE_PROFILES_FILE, text)
    }

    /// Writes the record `instances.ini` whole, then renders every instance:
    /// the record carries the address an instance listens on and the instance
    /// profile it runs, so a record write changes what the instance renders.
    fn write_record(&self, text: &str) -> RenderPass {
        self.write_served(INSTANCES_FILE, text)
    }

    /// The record write of `engine` (S7m5): llama.cpp's is [`Self::write_record`]; Strata's record
    /// is written as it is, and no render runs, as [`Self::write_pool_in`] writes Strata's pool.
    fn write_record_in(&self, engine: Engine, text: &str) -> RenderPass {
        if engine == Engine::LlamaCpp {
            return self.write_record(text);
        }
        let io = |e: std::io::Error| ManagerError::Io(e.kind());
        let dir = self.engine_dir(engine);
        make_config_dir(&dir).map_err(io)?;
        write_served_file(
            &dir.join(INSTANCES_FILE),
            &ConfigFile::Models,
            text,
            &*self.group,
        )
        .map_err(io)?;
        Ok(Vec::new())
    }

    /// The write every served file of the engine's config directory shares:
    /// the directory made, the file written as [`write_served_file`] writes it,
    /// and the render of every instance after it.
    fn write_served(&self, name: &str, text: &str) -> RenderPass {
        let io = |e: std::io::Error| ManagerError::Io(e.kind());
        let dir = self.engine_dir(Engine::LlamaCpp);
        std::fs::create_dir_all(&dir).map_err(io)?;
        write_served_file(&dir.join(name), &ConfigFile::Models, text, &*self.group).map_err(io)?;
        let pruned = match name {
            "models.ini" => self.prune_model_tags(text).map_err(io),
            _ => Ok(()),
        };
        let pass = self.render_pass();
        pruned.and(pass)
    }

    /// Creates the instance `id` of the engine `engine`, running the server
    /// profile `server_profile`. Nothing is asked of the service manager: the
    /// Linux unit template and the Windows `sync` serve an id the record names,
    /// and a new id has no wants link, so it does not start at boot. Every
    /// check answers before a byte is written, in this order: the engine
    /// ([`known_engine`]), the id rule (a `../x` id writes and deletes nothing,
    /// so it is judged before any path is built), the record read with
    /// [`read_record`] (a record that cannot be read is [`ManagerError::Io`],
    /// never an empty one), a record section with the id (`instance-exists`),
    /// the pool read with [`read_pool`] and the instance profile: a name the
    /// pool has no section for is [`ManagerError::NoInstanceProfile`] (IP4b: the
    /// third name is an INSTANCE profile), and the server profile that
    /// profile's section names is judged as it was: a name the id rule refuses
    /// or one with no `server@<name>.ini` is [`ManagerError::NoServerProfile`], a
    /// profile a section of the record runs at the profile's own address is
    /// [`ManagerError::ServerProfileInUse`] naming that instance, and the
    /// profile's own address is judged against those instances and against the
    /// web service ([`Self::check_binding`]; the new instance is out of the walk
    /// because the record does not name it yet, and an instance with a
    /// `Hostname` or a `Port` in its section is out too, because it binds an
    /// address of its own: that is why any number of instances may run one
    /// instance profile, each on a port of its own), and the port the node
    /// proposes ([`proposed_port`]) from the range of `[Node] EnginePorts` in
    /// `manager.ini` (a value that is no range, `engine-ports-invalid`; a file
    /// that cannot be read, `Io`; both only when no port is named), a node
    /// holding every port of its range refused `no-free-port`; a port named
    /// that the web service or the gateway holds is `AddressInUse`, whatever
    /// the address, and one outside the range is made. Then, in this order: its render
    /// `models@<id>.ini`, of the pool as it is on
    /// disk; and the record last, naming the instance profile and
    /// carrying the `Port` proposed and no `Hostname`, so the profile's bind
    /// stands, and the render pass every write runs, which
    /// gives the new instance the `launch@<id>.ini` half of its pair beside the
    /// record's address (IP3c), a pair the pass cannot write being the create's
    /// own failure. The port is answered
    /// before any byte is written, and is the call's answer (IP4b), so the
    /// caller knows the address the instance is at without reading the record. A
    /// create that wrote the render and failed on the record leaves a file no
    /// instance reads, never an instance with no render. Guarded as a write of
    /// a served file is: the principal gate and `configure`, the `writing`
    /// lock, one action record for the whole call.
    pub fn create_instance<W: AsRequester>(
        &self,
        who: &W,
        engine: &str,
        id: &str,
        instance_profile: &str,
    ) -> Result<u16, ManagerError> {
        self.create_named(who, engine, id, instance_profile, "", "", "", false)
            .map(|(_, port)| port)
    }

    /// The create behind `CreateInstance` and its UL1b shape: the caller's `id`
    /// when it names one (`generate` off: the id is judged as every id of the
    /// record is, the empty text included), a drawn id when `generate` is on
    /// and the verb names none; the `label`, `hostname` and `port` of the UL1b
    /// verb, each empty for the rule of the create that takes none (no `Label`
    /// key, the server profile's bind, a port of the node's own). The answer is
    /// the id and the port.
    #[allow(clippy::too_many_arguments)]
    fn create_named<W: AsRequester>(
        &self,
        who: &W,
        engine: &str,
        id: &str,
        instance_profile: &str,
        label: &str,
        hostname: &str,
        port: &str,
        generate: bool,
    ) -> Result<(String, u16), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(String, u16), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            known_engine(engine)?;
            // S6c: a Strata create writes Strata's record, pool and server profiles, and its
            // launch is the unit's (S6b), so the llama.cpp render and binding checks stand aside.
            let kind = Engine::from_name(engine).unwrap_or(Engine::LlamaCpp);
            let strata = kind == Engine::Strata;
            let other = if strata {
                Engine::LlamaCpp
            } else {
                Engine::Strata
            };
            let io = |e: std::io::Error| ManagerError::Io(e.kind());
            let dir = self.engine_dir(kind);
            let record = read_record(&dir.join(INSTANCES_FILE)).map_err(io)?;
            // An id names one instance of the node, whatever its engine: the other engine's
            // record is read for the id and for the ports it holds.
            let other_record =
                read_record(&self.engine_dir(other).join(INSTANCES_FILE)).map_err(io)?;
            // UL1b: a create that names no id (`generate`) DRAWS one, so a
            // node's instances are named
            // by what they run, and the caller names one only to keep a name
            // of its own. The draw sits after every check that can refuse:
            // a refused create draws no id and writes no byte
            // (`ARCHITECTURE.md`, "Collisions"). A drawn id is no existing id
            // and passes every other rule the caller's must; the draw itself
            // runs under the `writing` lock this verb already holds, so two
            // creates that race cannot take one id.
            let drawn = generate;
            if !drawn && !crate::paths::valid_instance_id(id) {
                return Err(one_value_refusal("instance-bad-id", id));
            }
            // UL1b: the name the new verb is given, judged as `SetInstanceLabel`
            // judges a label: the form `<engine> :<port>` is refused, so the
            // fallback name of one instance is never taken for the label of
            // another, and one label stands for one instance on the node. The
            // new instance has no section yet, so no section is skipped.
            let label = label.trim_matches([' ', '\t']);
            if !label.is_empty() {
                pai_core::checks::instance_label(label).map_err(ManagerError::Invalid)?;
                if let Some(holder) = record_label_owner(&record, label)
                    .or_else(|| record_label_owner(&other_record, label))
                {
                    return Err(ManagerError::Invalid(pai_core::checks::Refusal {
                        key: "instance-label-taken",
                        values: vec![label.to_string(), holder],
                    }));
                }
            }
            if !drawn
                && [&record, &other_record].iter().any(|text| {
                    pai_core::ini::parse_sections(text)
                        .iter()
                        .any(|section| section.id == id)
                })
            {
                return Err(one_value_refusal("instance-exists", id));
            }
            // The third name is an INSTANCE profile (IP4b): the pool's section
            // for it names the server profile the instance runs, one step
            // behind. A name the pool has no section for, and a section naming
            // no server profile, leave the create with nothing to run.
            let pool = read_pool_of(&self.dirs(), kind).map_err(io)?;
            let found = pai_core::instance_profiles::parse(&pool)
                .into_iter()
                .find(|profile| profile.id == instance_profile)
                .ok_or_else(|| ManagerError::NoInstanceProfile(instance_profile.to_string()))?;
            let server_profile = found
                .server_profile
                .map(|name| name.trim().to_string())
                .filter(|name| !name.is_empty())
                .ok_or_else(|| {
                    ManagerError::NoServerProfile(instance_label(&pool, instance_profile))
                })?;
            let no_profile = || ManagerError::NoServerProfile(server_profile.clone());
            let path = server_profile_path(&dir, &server_profile).ok_or_else(no_profile)?;
            if std::fs::symlink_metadata(&path).is_err() {
                return Err(no_profile());
            }
            let contents = std::fs::read_to_string(&path).map_err(io)?;
            if strata {
                // S6c: the server profile is judged as the launch judges it, its backend among
                // the installed ones (`strata-backend-not-installed`), before anything is written.
                let install = crate::paths::strata_install_dir().ok_or_else(|| {
                    ManagerError::Invalid(pai_core::checks::Refusal {
                        key: "not-on-this-os",
                        values: Vec::new(),
                    })
                })?;
                let backends = crate::manager::strata_installed_backends(&install);
                let installed: Vec<&str> = backends.iter().map(String::as_str).collect();
                pai_core::strata_cfg::server_from_ini(&contents, &installed)
                    .map_err(ManagerError::Invalid)?;
            }
            // UL1b: the address the new verb is given, read as
            // `SetInstanceAddress` reads one: the host over the server profile's
            // bind (the empty text leaves the profile's host), the port as the
            // `Port` key's own check. An address of no host and no port is no
            // address: the create writes none, the instance binding its server
            // profile.
            let host = hostname.trim();
            let port_text = port.trim();
            if host.chars().any(char::is_control) {
                return Err(ManagerError::UnresolvableHost(host.to_string()));
            }
            let mut cfg = crate::server_cfg::from_text(&contents);
            if !host.is_empty() {
                cfg.hostname = Some(host.to_string());
            }
            let given = if port_text.is_empty() {
                None
            } else {
                let bad_port = || {
                    ManagerError::Invalid(pai_core::checks::Refusal {
                        key: "not-whole-number-in-range",
                        values: vec![
                            "Port".to_string(),
                            port_text.to_string(),
                            pai_core::checks::PORT.start().to_string(),
                            pai_core::checks::PORT.end().to_string(),
                        ],
                    })
                };
                let given = pai_core::ini::parse_int_in(port_text, &pai_core::checks::PORT)
                    .ok_or_else(bad_port)?;
                let given = u16::try_from(given).map_err(|_| bad_port())?;
                cfg.port = Some(i32::from(given));
                Some(given)
            };
            // The port of an engine belongs to one instance of the node on this
            // node, whatever the host (UL1b, "Uniqueness"): a port the caller
            // names that the engine already answers is refused naming the
            // holder, BEFORE the rules of the shared address. The port the
            // create proposes is a port no instance of the node binds, so the
            // rule is judged on it after the proposal below.
            if let Some(given) = given {
                self.port_taken_on_node(&[record.as_str(), other_record.as_str()], id, given)?;
            }
            if let Some(holder) = record_profile_owner(&record, &server_profile) {
                return Err(ManagerError::ServerProfileInUse(
                    server_label(&contents, &server_profile),
                    holder,
                ));
            }
            // S6c: a Strata bind is judged by its shape only: the interface may be down now, and
            // the launch waits for it, so no interface is looked up here.
            let mine = if strata {
                if !host.is_empty() {
                    pai_core::bind::parse(host).map_err(ManagerError::Invalid)?;
                }
                None
            } else {
                Some(binding(&cfg, &self.resolver).map_err(ManagerError::UnresolvableHost)?)
            };
            component_port_taken(given)?;
            // The profile's address is judged against the instances that bind
            // it, the ones taking their address from a server profile. An
            // instance with a `Hostname` or a `Port` in its record section binds
            // an address of its own, so it is out of the walk: instances share a
            // server profile by sitting on their own ports, which is why the
            // create proposes one.
            if let Some(mine) = &mine {
                self.check_binding(mine, |other| record_owns_address(&record, other))?;
            }
            // The port answered before any write: a node holding every port of
            // the range refuses, and the create leaves no file behind. The new
            // verb's port is the one the caller named, judged above; with none
            // named, the create proposes the node's lowest free one.
            let port = match given {
                Some(given) => given,
                None => {
                    let node = match std::fs::read_to_string(crate::paths::manager_ini()) {
                        Ok(text) => text,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                        Err(e) => return Err(io(e)),
                    };
                    let range = pai_core::node_config::engine_ports(&node)
                        .map_err(ManagerError::Invalid)?;
                    proposed_port(
                        &[(kind, record.as_str()), (other, other_record.as_str())],
                        range,
                    )?
                }
            };
            self.port_taken_on_node(&[record.as_str(), other_record.as_str()], id, port)?;
            // UL1b: the id, drawn after every check that can refuse, so a
            // refused create burns no draw and writes no byte. The draw runs
            // under the `writing` lock this verb holds, against the ids of the
            // record, so two creates that race cannot take one id.
            let id = if drawn {
                self.generated_id_among(&[record.as_str(), other_record.as_str()])?
            } else {
                id.to_string()
            };
            if !strata {
                let on_disk =
                    |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
                let render = pai_core::assign::render(
                    &models_view(Engine::LlamaCpp, &on_disk("models.ini")),
                    &on_disk("models.ini.disabled"),
                    None,
                );
                write_served_file(
                    &crate::paths::instance_models_in(&dir, &id).ok_or(ManagerError::InvalidId)?,
                    &ConfigFile::Models,
                    &render,
                    &*self.group,
                )
                .map_err(io)?;
            }
            // The record last, and appended: every byte of the file, the notes
            // of the other sections included, stays as it was. The new instance
            // is given an address of the node's own, never the address of the
            // server profile it runs, which several instances share: the first
            // port of the engines' range that no section of the record
            // holds, or the port the new verb named. `SetInstanceAddress` is the
            // verb that moves it later.
            //
            // The drawn create's section carries the keys its own verbs write:
            // the `Engine`, so the instance's name says what it runs and the
            // node knows which engine answers which port (UL1b); the `Hostname`
            // the caller named, the key `SetInstanceAddress` writes; and the
            // `Label`, only when one was given, so an instance with none reads
            // as the fallback `<engine> :<port>`. A create with a typed id
            // writes the record of the create that has always been: none of
            // these keys.
            let mut extras: Vec<(&str, String)> = Vec::new();
            // S6c: a Strata section always carries its engine (a section without it reads as
            // llama.cpp's), and names its address by `Bind`, the choice the launch reads.
            if drawn || strata {
                extras.push(("Engine", engine.to_string()));
            }
            if drawn {
                if !host.is_empty() && !strata {
                    extras.push(("Hostname", host.to_string()));
                }
                if !label.is_empty() {
                    extras.push(("Label", label.to_string()));
                }
            }
            // BL3: a create naming no address starts on the pair a new
            // instance is created with (decision 6 of ARCHITECTURE.md "Bind
            // addresses as a choice, and a dynamic port"): `Bind = localhost`
            // and `DynamicPort = true` beside the drawn `Port`, and no
            // `Hostname`. A create naming a host or a port stays explicit.
            if strata {
                let bind = if host.is_empty() { "localhost" } else { host };
                extras.push(("Bind", bind.to_string()));
                if host.is_empty() && port_text.is_empty() {
                    extras.push(("DynamicPort", "true".to_string()));
                }
            } else if host.is_empty() && port_text.is_empty() {
                extras.push(("Bind", "localhost".to_string()));
                extras.push(("DynamicPort", "true".to_string()));
            }
            append_record(
                &dir.join(INSTANCES_FILE),
                &record,
                &id,
                instance_profile,
                port,
                &extras,
            )
            .map_err(io)?;
            // The pair the new instance converges to (IP3c): the record names it
            // now, so the pass every write runs gives it both files, the launch
            // carrying the record's address. Every other instance's pair stands
            // and is left byte for byte; a pair the pass cannot write is the
            // create's own failure.
            // A Strata instance's render is the launch's (S6b): no llama.cpp pass runs for it.
            if !strata {
                let pass = self.render_all_locked();
                if let Some(err) = self.write_failure(&pass) {
                    return Err(err);
                }
            }
            Ok((id, port))
        };
        let answer = run();
        self.record_action("create_instance", id, Some(&who), &answer);
        answer
    }

    /// A new instance whose id the caller never types (UL1b, the new
    /// `CreateInstance` of "Amendment: generated ids", ARCHITECTURE.md
    /// "The id", "Collisions", "Uniqueness"): the same create, with the id
    /// drawn and the name and the address the caller gives. The manager draws
    /// 8 random lowercase hex digits from the injected source under the
    /// `writing` lock, against every id of the record, drawing again on a
    /// clash, so two concurrent creates cannot draw one id; `label` rides into
    /// the section's `Label` (judged by `checks::instance_label`, so the form
    /// `<engine> :<digits>` is refused and a label never reads as a fallback
    /// name); `hostname` is read as `set_instance_address` reads it; `port` as
    /// text, empty for the lowest free port of the node's range, and the port
    /// is unique per engine on this node whatever the host, a clash refused
    /// `AddressInUse` naming the holder by its DISPLAY name. The record section
    /// carries `Engine`, the `Port` and the `Label` when one was given; the
    /// answer is the new id and the port. Guarded as the create it replaces is:
    /// the principal gate, `configure`, the `writing` lock, one action record
    /// for the whole call.
    pub fn create_instance_generated<W: AsRequester>(
        &self,
        who: &W,
        engine: &str,
        instance_profile: &str,
        label: &str,
        hostname: &str,
        port: &str,
    ) -> Result<(String, u16), ManagerError> {
        self.create_named(
            who,
            engine,
            "",
            instance_profile,
            label,
            hostname,
            port,
            true,
        )
    }

    /// The id of a new instance whose caller named none: 8 random lowercase hex
    /// digits, drawn from `id_random` through [`pai_core::ids::generate_id`] and
    /// skipped while the record `record` holds the id it drew, as a section or
    /// as a `RekeyTo` or `RekeyFrom` value (`ARCHITECTURE.md`, "Collisions"; M8
    /// decision C). The caller holds the `writing` lock,
    /// so the record read is the record the id is written to, and two creates
    /// that race cannot take one id. A source that runs out is refused with no
    /// byte written: a node cannot name an instance it cannot draw a name for.
    #[cfg(test)]
    fn generated_id(&self, record: &str) -> Result<String, ManagerError> {
        let strata = read_record(&self.engine_dir(Engine::Strata).join(INSTANCES_FILE))
            .map_err(|e| ManagerError::Io(e.kind()))?;
        self.generated_id_among(&[record, strata.as_str()])
    }

    /// [`Self::generated_id`] over the records the caller names: a create walks both engines'
    /// records, whichever engine it creates for (S6c).
    fn generated_id_among(&self, records: &[&str]) -> Result<String, ManagerError> {
        self.draw_id(|id| {
            records
                .iter()
                .any(|record| super::rekey_instance::taken(record, id))
        })
    }

    /// The first id the source draws that `taken` does not name, at most
    /// [`ID_DRAW_MAX`] draws ([`pai_core::ids::generate_id`]); the caller holds
    /// the `writing` lock. A source that runs out is refused with no byte
    /// written.
    pub(super) fn draw_id(&self, taken: impl Fn(&str) -> bool) -> Result<String, ManagerError> {
        let mut draws = std::iter::from_fn(|| (self.id_random)()).take(ID_DRAW_MAX);
        pai_core::ids::generate_id(taken, &mut draws).ok_or_else(|| {
            ManagerError::Invalid(pai_core::checks::Refusal {
                key: "no-id-space",
                values: vec![ID_DRAW_MAX.to_string()],
            })
        })
    }

    /// UL1b's port rule (`ARCHITECTURE.md`, "Amendment: generated ids",
    /// "Uniqueness"): the port of an engine belongs to one instance of the node,
    /// whatever the host, so a port the `engine` already answers is refused
    /// [`ManagerError::AddressInUse`] naming the holder by its display name, the
    /// label else `<engine> :<port>` ([`pai_core::ids::instance_display`]): the
    /// name every address refusal of the manager gives, never an id the caller
    /// of the web never saw. The instance `id` whose address is judged is out of
    /// the walk: it holds the port for the reason the check is about. The walk
    /// is the sections of the record itself, not the ids a read of the file
    /// accepts: a port a section carries is held, whatever the section's shape,
    /// so a section whose profile reads as nothing still keeps its port out of
    /// the proposal. A section carrying no `Port` key binds the port of the
    /// llama.cpp server profile it runs (a Strata section's profile is not read
    /// here), and a section of no known engine binds no engine's port and is
    /// passed over.
    fn port_taken_by_engine(&self, record: &str, id: &str, port: u16) -> Result<(), ManagerError> {
        // The node's port rule is node-wide (`ARCHITECTURE.md`, "Strata as the
        // second engine", (1)): the record walked is this one and Strata's own.
        let strata = read_record(&self.engine_dir(Engine::Strata).join(INSTANCES_FILE))
            .map_err(|e| ManagerError::Io(e.kind()))?;
        self.port_taken_on_node(&[record, strata.as_str()], id, port)
    }

    /// The walk of [`Self::port_taken_by_engine`] over the records the caller names (S6c: a
    /// create walks both engines' records, whichever engine it creates for).
    fn port_taken_on_node(
        &self,
        records: &[&str],
        id: &str,
        port: u16,
    ) -> Result<(), ManagerError> {
        for &text in records {
            for section in pai_core::ini::parse_sections(text) {
                let other = section.id;
                if other == id {
                    continue;
                }
                // A section of an engine this node does not know binds no port.
                let section_engine = engine_of(text, &other);
                if Engine::from_name(&section_engine).is_none() {
                    continue;
                }
                // The profile fallback reads llama.cpp's folder, so it serves
                // only the llama.cpp sections.
                let held = match record_key(text, &other, "Port") {
                    Some(held) => held,
                    None if section_engine == ENGINE => match instance_cfg(&other) {
                        Some(cfg) => cfg.port_or_default().to_string(),
                        None => continue,
                    },
                    None => continue,
                };
                // A `Port` a hand edit wrote outside a port (0, 70000) holds
                // nothing, as a value that is no number at all does.
                let Some(held) = pai_core::ini::parse_int_in(&held, &pai_core::checks::PORT) else {
                    continue;
                };
                if u16::try_from(held) == Ok(port) {
                    return Err(ManagerError::AddressInUse(pai_core::ids::instance_display(
                        text, &other,
                    )));
                }
            }
        }
        Ok(())
    }

    /// Removes the instance `id`: its unit, the
    /// whole pair it renders (`models@<id>.ini` beside `launch@<id>.ini`) with
    /// the `applied` record its launch left, its default state folder
    /// `state/<id>` (a failure to remove it is [`ManagerError::Io`] with the
    /// record kept for a retry), and its record section, in that order, the
    /// record last (IP3c: the pair is ONE state, so the removal takes both of
    /// its files, and a recreation of the id starts with no record of the pair
    /// the old install applied). The server profile it runs, the pool, a state
    /// folder a profile's own `StateDir` names elsewhere and every other
    /// instance's pair stay. The checks answer before anything is removed:
    /// the id rule ([`ManagerError::InvalidId`], before any path), the record
    /// read with [`read_record`] (a record that cannot be read is
    /// [`ManagerError::Io`], one with no section of the id
    /// [`ManagerError::NoInstance`]), and
    /// the unit's state read from the service manager: anything but inactive or
    /// failed is `instance-running`, and a state that cannot be read is the
    /// service manager's own failure, never a state seen stopped. Every step is
    /// idempotent, so a remove that failed partway leaves the instance listed
    /// and stopped, and the next one finishes it. Guarded as a write of a
    /// served file is: the principal gate and `configure`, the `writing` lock,
    /// one action record for the whole call.
    pub fn remove_instance<W: AsRequester>(&self, who: &W, id: &str) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            // A poisoned lock is taken over: it guards no data of its own.
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            valid_id(id)?;
            let io = |e: std::io::Error| ManagerError::Io(e.kind());
            let engine = self.instance_engine(id)?;
            let dir = self.engine_dir(engine);
            let record = read_record(&dir.join(INSTANCES_FILE)).map_err(io)?;
            if let Some(refused) = rekeying_refusal(&record, id) {
                return Err(refused);
            }
            if !pai_core::ini::parse_sections(&record)
                .iter()
                .any(|section| section.id == id)
            {
                return Err(ManagerError::NoInstance);
            }
            let state = self
                .service
                .status(engine, id)
                .map_err(ManagerError::Service)?;
            if !matches!(state, UnitState::Inactive | UnitState::Failed) {
                // UL1b: the refusal names the instance by its display name, the
                // label else `<engine> :<port>`, never by an id the caller of
                // the web never saw (`ARCHITECTURE.md`, "The display name").
                return Err(one_value_refusal(
                    "instance-running",
                    &pai_core::ids::instance_display(&record, id),
                ));
            }
            self.service
                .remove(engine, id)
                .map_err(ManagerError::Service)?;
            // The record of what the last launch applied (IP3c), and for llama.cpp the whole
            // pair. A file missing is the removal already done. A Strata instance has no
            // llama.cpp pair: its render is the unit's, in the runtime folder. Then the
            // instance's default state folder, for both engines (the learnt expert profile,
            // the engine's cache, its log): a link in its place is unlinked, never followed,
            // and a profile's own `StateDir` elsewhere is never touched. A failure refuses the
            // removal with the record kept, as a pair file's does, so the next one finishes it.
            let mut pair = Vec::new();
            pair.extend(applied_file_of(engine, id));
            if engine == Engine::LlamaCpp {
                let dir = self.engine_dir(Engine::LlamaCpp);
                pair.push(
                    crate::paths::instance_models_in(&dir, id).ok_or(ManagerError::InvalidId)?,
                );
                pair.push(
                    crate::launch::instance_launch_ini_in(&dir, id)
                        .ok_or(ManagerError::InvalidId)?,
                );
                pair.push(serves_file(&dir, id));
            }
            for path in pair {
                match std::fs::remove_file(&path) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                    done => done.map_err(io),
                }?;
            }
            let state =
                crate::paths::instance_state_of(engine, id).ok_or(ManagerError::InvalidId)?;
            match std::fs::symlink_metadata(&state) {
                Ok(meta) if meta.is_dir() => {
                    // KF2: a Strata engine closes folders there to its account alone.
                    if engine == Engine::Strata {
                        self.service
                            .open_state(engine, id, &state)
                            .map_err(ManagerError::Service)?;
                    }
                    std::fs::remove_dir_all(&state)
                }
                Ok(_) => std::fs::remove_file(&state),
                Err(e) => Err(e),
            }
            .or_else(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Ok(()),
                _ => Err(e),
            })
            .map_err(io)?;
            pai_core::ini::delete_section(&dir.join(INSTANCES_FILE), id).map_err(io)?;
            // BLs4: the instance is gone, so the reason cached for it goes
            // with it: the map holds one entry per instance the record lists.
            self.failure_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(id);
            Ok(())
        };
        let answer = run();
        self.record_action("remove_instance", id, Some(&who), &answer);
        answer
    }

    /// BLs4 (ARCHITECTURE.md, the BLs design, decision 4): the reason of
    /// instance `id`'s failed run, for a caller with `control`. The gate is
    /// asked before anything is read, an id the grammar refuses is refused
    /// before the service manager is asked, and only a unit whose state is
    /// `Failed` reads the journal: any other state answers no reason. A
    /// journal that cannot be read answers no reason, not an error of the
    /// read.
    pub fn instance_failure<W: AsRequester>(
        &self,
        who: &W,
        id: &str,
    ) -> Result<Option<pai_core::unit_failure::FailureReason>, ManagerError> {
        let who = who.as_requester();
        self.authorize_as(&who, Action::Control)?;
        valid_id(id)?;
        let engine = self.instance_engine(id)?;
        match self
            .service
            .status(engine, id)
            .map_err(ManagerError::Service)?
        {
            UnitState::Failed => Ok(self.failure_read(engine, id)),
            _ => Ok(None),
        }
    }

    /// BLs5d (brief 67 SD.1, ARCHITECTURE.md, the BLs entry): the reason of
    /// instance `id`'s failed run with the run it belongs to, the invocation
    /// [`Self::failure_read`] keys the reason cache by, `None` when the
    /// service manager gives none (Windows today). The gate is
    /// [`Self::instance_failure`]'s: the same `control`, asked before
    /// anything is read, an id the grammar refuses refused before the service
    /// manager is asked, and only a unit whose state is `Failed` reads the
    /// journal: any other state answers no reason and no run.
    pub fn instance_failure_read<W: AsRequester>(
        &self,
        who: &W,
        id: &str,
    ) -> Result<Option<pai_core::unit_failure::FailureRead>, ManagerError> {
        let who = who.as_requester();
        self.authorize_as(&who, Action::Control)?;
        valid_id(id)?;
        let engine = self.instance_engine(id)?;
        match self
            .service
            .status(engine, id)
            .map_err(ManagerError::Service)?
        {
            UnitState::Failed => Ok(self.failure_read_with_run(engine, id)),
            _ => Ok(None),
        }
    }
    /// The reason of instance `id`'s failed run, read once per run: the
    /// service manager's `failure`, cached per instance id while the unit's run
    /// carries an `InvocationID`, so two polls of one run read the journal once
    /// and a new run reads its own. An `Err` of the read answers no reason and
    /// is not kept, so the next read tries again.
    fn failure_read(
        &self,
        engine: Engine,
        id: &str,
    ) -> Option<pai_core::unit_failure::FailureReason> {
        self.failure_read_with_run(engine, id)
            .map(|read| read.reason)
    }

    /// BLs5d: [`Self::failure_read`] with the run the reason was read for:
    /// the invocation the cache keys it by, `None` when the service manager
    /// gives none. A cache hit answers the same run as the first read, and a
    /// new run answers its own. A journal that gives no reason answers no
    /// read, as [`Self::failure_read`] answers no reason, and is kept the
    /// same way.
    fn failure_read_with_run(
        &self,
        engine: Engine,
        id: &str,
    ) -> Option<pai_core::unit_failure::FailureRead> {
        use pai_core::unit_failure::FailureRead;
        let invocation = self.service.invocation(engine, id).ok().flatten();
        if let Some(invocation) = &invocation {
            let cache = self.failure_cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((seen, reason)) = cache.get(id) {
                if seen == invocation {
                    return reason.clone().map(|reason| FailureRead {
                        reason,
                        run: Some(invocation.clone()),
                    });
                }
            }
        }
        let reason = match self.service.failure(engine, id) {
            Ok(reason) => reason,
            Err(_) => return None,
        };
        let run = match invocation {
            Some(invocation) => {
                self.failure_cache
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(id.to_string(), (invocation.clone(), reason.clone()));
                Some(invocation)
            }
            None => None,
        };
        reason.map(|reason| FailureRead { reason, run })
    }

    /// Whether the unit of instance `id` is Active; a state that does not read is not.
    fn is_active(&self, engine: Engine, id: &str) -> bool {
        self.service
            .status(engine, id)
            .is_ok_and(|state| state == UnitState::Active)
    }

    /// Every instance the record lists, in id order as `list_instances`
    /// answers it, each with the server profile its section names (the
    /// `ServerProfile` of the section, verbatim: the file the launch reads is
    /// `server@<name>.ini`), the port and the tags of that profile, and the
    /// tags of its own section. A
    /// section naming no profile answers no name; a profile whose file is not
    /// there answers port 0 and no profile tags: the web
    /// UI shows 0 as "no port", and a read of a missing file is not a failure
    /// that drops the list. Answered to any caller, as `list_instances`
    /// is: the tags are what the web UI shows, and the manager passes none of
    /// them to the engine. BLs4 (ARCHITECTURE.md, the BLs design, decision 4):
    /// the row carries no reason of a failed run: the list is answered to any
    /// caller, so it reads each row's unit state (PR1: the drift shows only
    /// while Active) but no run identity and no journal, and the reason
    /// travels only through the gated [`Self::instance_failure`].
    pub fn instances(&self) -> Vec<pai_core::client::InstanceInfo> {
        use pai_core::client::InstanceInfo;
        let dir = self.engine_dir(Engine::LlamaCpp);
        let record = read_record(&dir.join(INSTANCES_FILE)).unwrap_or_default();
        // BL5u: the machine's interfaces, the list the rows' choices resolve
        // over, read once for the whole list.
        let interfaces = bind_interfaces(&(self.interfaces)());
        let mut rows: Vec<InstanceInfo> = pai_core::ini::parse_sections(&record)
            .iter()
            .map(|section| {
                let (port, profile_tags) = match instance_cfg(&section.id) {
                    Some(cfg) => (u16::try_from(cfg.port_or_default()).unwrap_or(0), cfg.tags),
                    None => (0, Vec::new()),
                };
                let (converged, reason) = self.convergence(&section.id);
                InstanceInfo {
                    server_profile: crate::paths::instance_server_profile(&section.id),
                    profile_tags,
                    // The pair of the apply (IP3c): converged and its reason are
                    // the rows the last render pass left in memory, so the read
                    // measures the pair against no card (review 8). The drift is
                    // the pair on disk against the `applied` record its launch
                    // left (IP3c review 4), read only while the unit is Active
                    // (PR1): the file compare asks the GPU probe nothing.
                    converged,
                    reason: reason.map(|refusal| pai_core::client::NotConverged {
                        key: refusal.key.to_string(),
                        args: refusal.values,
                    }),
                    pending_restart: self.is_active(Engine::LlamaCpp, &section.id)
                        && self.pending_restart(&section.id),
                    ..instance_row(section, &record, &interfaces, ENGINE, port)
                }
            })
            .collect();
        rows.sort_by(|a, b| a.id.cmp(&b.id));
        // S6d1 (`ARCHITECTURE.md`, "S6d decisions" 1): Strata's record rows after llama.cpp's, in
        // id order. An id llama.cpp's record holds is llama.cpp's row only (the clash rule).
        let taken: Vec<String> = pai_core::ini::parse_sections(&record)
            .into_iter()
            .map(|section| section.id)
            .collect();
        let strata_dir = self.engine_dir(Engine::Strata);
        let strata = read_record(&strata_dir.join(INSTANCES_FILE)).unwrap_or_default();
        let mut strata_rows: Vec<InstanceInfo> = pai_core::ini::parse_sections(&strata)
            .iter()
            .filter(|section| {
                crate::paths::valid_instance_id(&section.id) && !taken.contains(&section.id)
            })
            .map(|section| {
                let port = section_port(section).unwrap_or(0);
                let server_profile = crate::paths::instance_server_profile_in(
                    &self.engine_dir(Engine::Strata),
                    &section.id,
                );
                InstanceInfo {
                    profile_tags: strata_profile_tags(&self.dirs(), server_profile.as_deref()),
                    server_profile,
                    pending_restart: self.is_active(Engine::Strata, &section.id)
                        && strata_pending_restart(&section.id, &interfaces),
                    ..instance_row(section, &strata, &interfaces, Engine::Strata.name(), port)
                }
            })
            .collect();
        strata_rows.sort_by(|a, b| a.id.cmp(&b.id));
        rows.extend(strata_rows);
        if let Some(switching) = self.shown_switch() {
            for row in &mut rows {
                if row.id == switching.target || switching.stopping.contains(&row.id) {
                    row.switching = Some(switching.clone());
                }
            }
        }
        rows
    }

    /// Every server profile the engine's directory holds: each
    /// `server@<id>.ini` whose name the id rule accepts, in id order, with the
    /// port and the tags of its `[Server]` section (the port as the record of
    /// the instance running the profile holds it, the address the migration
    /// moved out of the file, as `instances` reads it; no `Port` in the record
    /// and no `Port` in the file is `server_cfg::DEFAULT_PORT`) and the first
    /// section of `instances.ini` naming it, `None` when no section does: the
    /// profile serves nothing. A section naming a file that is not there is no
    /// row, the list being of files. Answered to any caller, as `instances` is:
    /// it names ports, tags and the unused profiles of a node, the class of data
    /// `instances` already gives for the used ones, and reads nothing past the
    /// `[Server]` keys, so a key the file holds stays behind a read of it.
    pub fn server_profiles(&self) -> Vec<pai_core::client::ServerProfileInfo> {
        use pai_core::client::ServerProfileInfo;
        let dir = self.engine_dir(Engine::LlamaCpp);
        let record = read_record(&dir.join(INSTANCES_FILE)).unwrap_or_default();
        let pool = read_pool_of(&self.dirs(), Engine::LlamaCpp).unwrap_or_default();
        let mut rows: Vec<ServerProfileInfo> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.flatten()
                    .filter_map(|entry| {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        let id = match config_file(&name) {
                            Some(ConfigFile::ServerProfile(id)) => id,
                            _ => return None,
                        };
                        // A file that cannot be read answers as `instances`
                        // answers a profile whose file is not there.
                        let cfg = std::fs::read_to_string(dir.join(&name))
                            .ok()
                            .map(|text| crate::server_cfg::from_text(&text));
                        let (port, tags) = match cfg {
                            Some(cfg) => (
                                u16::try_from(cfg.port.unwrap_or(crate::server_cfg::DEFAULT_PORT))
                                    .unwrap_or(0),
                                cfg.tags,
                            ),
                            None => (0, Vec::new()),
                        };
                        let instance = record_holder(&record, &pool, &id);
                        // The port as the record of the instance running the
                        // profile holds it: the migration moves the address
                        // into the record and takes it out of the profile file,
                        // so a list reading the file alone answers
                        // `server_cfg::DEFAULT_PORT` of a migrated install. A
                        // profile no instance uses, and a record carrying no
                        // `Port`, keep the file's own answer.
                        let port = instance
                            .as_deref()
                            .and_then(|holder| crate::paths::instance_address(holder).1)
                            .and_then(|port| u16::try_from(port).ok())
                            .unwrap_or(port);
                        Some(ServerProfileInfo {
                            id: id.clone(),
                            engine: ENGINE.to_string(),
                            port,
                            tags,
                            instance,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let taken: Vec<String> = rows.iter().map(|row| row.id.clone()).collect();
        rows.extend(strata_server_rows(&self.dirs(), &taken));
        rows.sort_by(|a, b| a.id.cmp(&b.id));
        rows
    }

    /// Writes the render of every instance and answers with the instances
    /// whose render did not land, in id order, each with the failure that
    /// stopped it: empty when every render landed. [`Self::rekey_instances`]
    /// hands the result to [`Self::report_render_failures`], so a render that
    /// failed is not silent.
    ///
    /// Every instance the record lists is rendered, an instance given no model
    /// profile included: its render is the pool's global section and no model
    /// profile section, the file a new instance assigned nothing is given
    /// (`ARCHITECTURE.md`, "Instance profiles", the placement and memory
    /// amendment).
    pub fn render_failures(&self) -> Vec<(String, ManagerError)> {
        self.render_locked()
    }

    /// The render of every instance under the `writing` lock a write holds, so
    /// it never mixes with one. Every instance is rendered against the pair on
    /// disk, its last good pair: sources that grew while the manager was away
    /// keep their bytes and are reported, a pair that stands is skipped, so a
    /// render over a tree that stands writes no byte and asks the GPUs for
    /// nothing (IP3c, IP2 review D1).
    fn render_locked(&self) -> Vec<(String, ManagerError)> {
        let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        self.render_all_locked()
    }

    /// One record per render that did not land, in the action log's own
    /// format: the action is `render`, the target is the instance, the caller,
    /// the principal and the account are the bare `-` (this is the manager
    /// acting for itself at its start, no one asked it), the outcome is the
    /// failure's kind name, quoted as a failed guarded call quotes it. The line
    /// goes to the log the service installed (on Linux stderr, which the unit
    /// sends to the journal; on Windows the service's log file). A log, like the
    /// action records: the manager's own words, not user text.
    pub fn report_render_failures(&self, failures: &[(String, ManagerError)]) {
        for (id, err) in failures {
            self.action_log.record(&format!(
                "action=\"render\" target={id:?} caller=- principal=- account=- outcome={:?}",
                error_kind(err)
            ));
        }
    }

    /// CM5 (ARCHITECTURE.md "An instance serves only its own model profiles",
    /// decision 7): the one-time adoption of the Hugging Face cache folders of
    /// ModelsDir. Each `models--<org>--<repo>` folder directly in the models
    /// folder, in name order, is planned and executed as the instance account
    /// through the wired child (in-process when none is wired, the tests), and
    /// the manager itself then checks the placement, rewrites the pool and
    /// writes the origin rows. A repository a busy instance's render names in
    /// an `hf-repo` line is skipped: its adoption waits for that instance's
    /// next Start. A refused, unresolved or unwritable repository is logged and
    /// the start proceeds; the adoption never refuses anything.
    #[cfg(not(windows))]
    fn adopt_cache(&self) {
        let models_dir = std::path::PathBuf::from(self.models_dir());
        let Ok(entries) = std::fs::read_dir(&models_dir) else {
            return;
        };
        let is_repo = |path: &std::path::Path| {
            path.is_dir()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        name.strip_prefix("models--")
                            .and_then(|rest| rest.split_once("--"))
                            .is_some()
                    })
        };
        let mut repos: Vec<std::path::PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|p| is_repo(p))
            .collect();
        repos.sort();
        if repos.is_empty() {
            // No cache folder: no service call, the pass is silent.
            return;
        }
        let named = self.repos_named_by_running();
        for repo_dir in repos {
            let folder = repo_dir
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            let Some((org, name)) = folder
                .strip_prefix("models--")
                .and_then(|rest| rest.split_once("--"))
            else {
                continue;
            };
            let repo = format!("{org}/{name}");
            if named.iter().any(|named| named == &repo) {
                continue;
            }
            self.adopt_one(&models_dir, &repo_dir, &repo);
        }
    }

    /// The repositories (`org/repo`) a busy instance's render
    /// (`models@<id>.ini` in the engine config dir) names in an `hf-repo` (or
    /// `hf-repo-draft`) line: busy is Active, Activating or Deactivating (CM5
    /// review S2), and their adoption waits, so a router never meets a moved
    /// file under an old preset. A record or a render that cannot be read
    /// names nothing.
    #[cfg(not(windows))]
    fn repos_named_by_running(&self) -> Vec<String> {
        let dir = self.engine_dir(Engine::LlamaCpp);
        let record = match std::fs::read_to_string(dir.join(INSTANCES_FILE)) {
            Ok(text) => text,
            Err(_) => return Vec::new(),
        };
        let mut out = Vec::new();
        for instance in pai_core::ini::parse_sections(&record) {
            let busy = self
                .service
                .status(Engine::LlamaCpp, &instance.id)
                .is_ok_and(|state| {
                    matches!(
                        state,
                        UnitState::Active | UnitState::Activating | UnitState::Deactivating
                    )
                });
            if !busy {
                continue;
            }
            let render =
                match std::fs::read_to_string(dir.join(format!("models@{}.ini", instance.id))) {
                    Ok(text) => text,
                    Err(_) => continue,
                };
            for section in pai_core::ini::parse_sections(&render) {
                for key in ["hf-repo", "hf-repo-draft"] {
                    if let Some(value) = section.keys.get(key) {
                        let named = value.split_once(':').unwrap_or((value, "")).0;
                        if !out.iter().any(|seen| seen == named) {
                            out.push(named.to_string());
                        }
                    }
                }
            }
        }
        out
    }

    /// The adoption of one repository: the child plans and executes it (the
    /// manager in-process when no child is wired), then the manager checks the
    /// placement ([`super::adopt::plan_writable`]), rewrites the pool through
    /// the served-file write and its `writing` lock, and writes the origin rows
    /// (decision 5): one per model file a rewritten section names, keyed by its
    /// path relative to ModelsDir. Before the child runs, every pool section
    /// naming the repository must resolve by the plan's files (CM5 review D4a):
    /// one that cannot refuses the repository whole and the child is not run.
    /// A refusal or a failed check is logged and the repository's sections stay
    /// whole.
    #[cfg(not(windows))]
    fn adopt_one(&self, models_dir: &std::path::Path, repo_dir: &std::path::Path, repo: &str) {
        let dir = self.engine_dir(Engine::LlamaCpp);
        // CM5 review D4a: over a dry plan made in-process (it mutates
        // nothing), every pool section naming the repository must resolve by
        // the placed files. The `writing` lock is held over the pool read
        // (CM5 review D3); the dry plan's own refusal is left to the child to
        // answer.
        let unresolvable = {
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            let pool = std::fs::read_to_string(dir.join("models.ini")).unwrap_or_default();
            match super::adopt::plan_repo(models_dir, repo_dir) {
                Ok(dry) => {
                    let (_, logged) = super::adopt::rewrite_sections(&pool, repo, &dry.placed);
                    logged
                }
                Err(_) => Vec::new(),
            }
        };
        if !unresolvable.is_empty() {
            eprintln!("{}", super::adopt::unresolved_note(repo, &unresolvable));
            return;
        }
        // The child runs outside the `writing` lock (CM5 review D3).
        let plan = match &self.adopt_child {
            Some(child) => child.run(models_dir, repo_dir),
            None => match super::adopt::plan_repo(models_dir, repo_dir) {
                Ok(plan) => super::adopt::execute(&plan).map(|()| plan),
                Err(e) => Err(e),
            },
        };
        let plan = match plan {
            Ok(plan) => plan,
            Err(refusal) => {
                eprintln!("{}", super::adopt::refusal_note(repo, &refusal));
                return;
            }
        };
        if !super::adopt::plan_writable(&plan, models_dir) {
            eprintln!("{}", super::adopt::placed_refused_note(repo));
            return;
        }
        // The pool read, the pool write and the origin rows all sit under the
        // `writing` lock (CM5 review D3).
        let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let before = std::fs::read_to_string(dir.join("models.ini")).unwrap_or_default();
        let (text, logged) = super::adopt::rewrite_sections(&before, repo, &plan.placed);
        if !logged.is_empty() {
            eprintln!("{}", super::adopt::unresolved_note(repo, &logged));
        }
        if text != before {
            if let Err(e) = self.write_served("models.ini", &text) {
                // The pool write failed: the repository is adopted, its
                // sections keep their download keys. The write's own reply
                // names the failure.
                eprintln!("{}", error_reply(&e).1);
            }
        }
        for section in pai_core::ini::parse_sections(&before) {
            let Some(hf_repo) = section.keys.get("hf-repo") else {
                continue;
            };
            let (named, tag) = hf_repo.split_once(':').unwrap_or((hf_repo, ""));
            if named != repo || logged.contains(&section.id) {
                continue;
            }
            let Some(model) = pai_core::ini::section_keys(&text, &section.id)
                .into_iter()
                .find(|(key, _)| key == "model")
                .map(|(_, value)| value)
            else {
                continue;
            };
            let rel = super::download::relative_to(std::path::Path::new(&model), models_dir);
            if !super::download::writable_result_text(&rel) {
                continue;
            }
            let row = super::download::origin_section(&rel, repo, tag, &plan.commit, &[]);
            let _ = pai_core::ini::replace_section(
                &dir.join(super::download::MODEL_ORIGINS_FILE),
                &rel,
                &row,
            );
        }
    }

    /// The manager's start, before any service answers: migrate the model
    /// data model of an install of the old files (`pai_core::migrate_model`,
    /// with its `<name>.2.99.0` backups, the writes in the crash-safe order
    /// and the stray `assignments.ini` rule), reporting what did not land,
    /// then convert the earlier single listen addresses of the framework's own
    /// two services and of the instance record (BL2, BL3,
    /// [`Self::convert_listen_at_start`]), then write the render of every
    /// instance and answer with the ones that did not land, for the caller to
    /// report as it logs (Linux `dbus::serve`, Windows `windows::entry`).
    pub fn start_up(&self) -> Vec<(String, ManagerError)> {
        let migrated = self.migrate_model();
        self.report_migrations(&migrated);
        // BL2, BL3: the one-time conversion of the earlier single listen
        // addresses, before any service answers with the file's address, and
        // after the migration: the migration moves the address into the
        // record (IP2), and the conversion converts what the record then
        // holds, so a first start of an old install converts it in the same
        // start and a second start of a converted install moves no byte.
        self.convert_listen_at_start();
        let renders = if migrated.is_empty() {
            self.rekey_profiles()
        } else {
            // The re-key does not run over a migration that failed: M8 skips too.
            self.rekey_failed
                .store(true, std::sync::atomic::Ordering::SeqCst);
            true
        };
        // STEP 31: today's entries become Shadows, before the render pass reads them.
        // Not over a failed migration or a failed re-key, whose ids the Shadows would
        // follow: those skip it, and only a migration that ran and failed holds the render.
        let shadows_ok = if !migrated.is_empty() || self.rekey_failed() {
            true
        } else {
            self.migrate_shadows()
        };
        // NB4: the model profile record, after the Shadows (they carry the served names) and
        // before the render pass; a stop is logged and the render reads the pools as they are.
        if neutral_migration_may_run(!migrated.is_empty(), self.rekey_failed(), shadows_ok) {
            self.migrate_neutral();
        }
        // CM5: the one-time adoption of the Hugging Face cache folders, before
        // the render pass so the pool it rewrites is what the renders read. A
        // refused or unresolved repository is logged and the start goes on.
        #[cfg(not(windows))]
        self.adopt_cache();
        // A failed Shadow migration renders nothing, as a failed re-key does: the
        // render would read a pool that still holds the entries it did not convert.
        if renders && shadows_ok {
            self.render_locked()
        } else {
            Vec::new()
        }
    }

    /// STEP 31 (`ARCHITECTURE.md`, "Migration of today's entries"): every entry
    /// `[<p>/<m>]` of the instance profile pool that names no original becomes the
    /// Shadow of `<m>` under a node-wide id, written in one write of the pool
    /// when the text changes; a second start finds nothing to convert and writes
    /// nothing. A failure is recorded and the start goes on; the answer is
    /// whether the migration succeeded.
    fn migrate_shadows(&self) -> bool {
        let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let migrated = self.pool_text().and_then(|text| {
            // The view: on a tree with the record the served names are there, not in the form.
            let models = read_models_pool_of(&self.dirs(), Engine::LlamaCpp)?;
            // A missing models.ini has no section to convert to: nothing to do.
            if pai_core::ini::parse_sections(&models).is_empty() {
                return Ok(());
            }
            let mut draws = std::iter::from_fn(|| (self.id_random)());
            let next = pai_core::instance_profiles::migrate_to_shadows(&text, &models, &mut draws)
                .ok_or(ManagerError::Invalid(pai_core::checks::Refusal {
                    key: "no-id-space",
                    values: vec![ID_DRAW_MAX.to_string()],
                }))?;
            if next == text {
                return Ok(());
            }
            self.write_pool_quiet(Engine::LlamaCpp, &next)
        });
        match migrated {
            Ok(()) => true,
            Err(error) => {
                self.action_log.record(&format!(
                    "action=\"migrate\" target={:?} caller=- principal=- account=- outcome={:?}",
                    "instance-profiles.ini", error
                ));
                false
            }
        }
    }

    /// NB4 (`ARCHITECTURE.md`, "Engine-neutral model profiles", point 10): split both engines'
    /// pools into the record `model-profiles.ini` and the forms, merge the tags into the node's
    /// file, re-stamp `applied`. Answers whether it ran or had nothing to do; false when it
    /// stopped (an id in both pools, a write that failed), the reason in the action log.
    pub(crate) fn migrate_neutral(&self) -> bool {
        let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let line = |target: &str, outcome: &str| {
            self.action_log.record(&format!(
                "action=\"migrate\" target={target:?} caller=- principal=- account=- outcome={outcome:?}"
            ));
        };
        match self.neutral_step() {
            Ok(lines) => {
                for outcome in lines {
                    line("model-profiles.ini", &outcome);
                }
                true
            }
            Err(outcome) => {
                line("models.ini", &outcome);
                false
            }
        }
    }

    /// The body of [`Self::migrate_neutral`], `writing` held: the lines to log, or why it stopped.
    fn neutral_step(&self) -> Result<Vec<String>, String> {
        use super::neutral;
        let engines = [Engine::LlamaCpp, Engine::Strata];
        let dirs = engines.map(|engine| self.engine_dir(engine));
        let read = |path: &std::path::Path| match std::fs::read_to_string(path) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {:?}", path.display(), e.kind())),
        };
        let record_path = crate::paths::model_profiles_ini();
        let node_tags_path = crate::paths::system_config_dir().join(MODEL_TAGS_FILE);
        let write = |path: &std::path::Path, text: &str| {
            let io = |e: std::io::Error| format!("{}: {:?}", path.display(), e.kind());
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(io)?;
            }
            write_served_file(path, &ConfigFile::Models, text, &*self.group).map_err(io)
        };
        let held = read(&record_path)?;
        let missing = held.is_none();
        let record = held.unwrap_or_default();
        let mut pools = [String::new(), String::new()];
        let mut shadows = [String::new(), String::new()];
        let mut tags: [Option<String>; 2] = [None, None];
        for i in 0..2 {
            pools[i] = read(&dirs[i].join("models.ini"))?.unwrap_or_default();
            shadows[i] = read(&dirs[i].join(INSTANCE_PROFILES_FILE))?.unwrap_or_default();
            tags[i] = read(&dirs[i].join(MODEL_TAGS_FILE))?;
        }
        let pooled = [pools[0].as_str(), pools[1].as_str()];
        if let (true, Some(id)) = (missing, neutral::id_in_both(pooled)) {
            return Err(format!("id {id} is in both pools"));
        }
        let plan = neutral::plan(&record, pooled, [&shadows[0], &shadows[1]])?;
        if plan.is_empty() && tags.iter().all(Option::is_none) {
            // The record is what says the tree is migrated: there even when empty.
            if missing {
                write(&record_path, "")?;
            }
            return Ok(Vec::new());
        }
        let node_tags = read(&node_tags_path)?.unwrap_or_default();
        let mut next_tags = node_tags.clone();
        for text in tags.iter().flatten() {
            for section in pai_core::ini::parse_sections(text) {
                if pai_core::ini::text::section_text(&next_tags, &section.id).is_some() {
                    continue;
                }
                let Some(body) = pai_core::ini::text::section_text(text, &section.id) else {
                    continue;
                };
                if !next_tags.is_empty() && !next_tags.ends_with('\n') {
                    next_tags.push('\n');
                }
                if !next_tags.is_empty() {
                    next_tags.push('\n');
                }
                next_tags.push_str(body.trim_end_matches(['\r', '\n']));
                next_tags.push('\n');
            }
        }
        let io = |what: &std::path::Path, e: std::io::Error| {
            format!("{}: {:?}", what.display(), e.kind())
        };
        // Backups first, once: a file already there is an earlier run's. Every file the step may
        // touch, when it exists.
        let node_dir = crate::paths::system_config_dir();
        let extra = [
            (node_dir.join(MODEL_TAGS_FILE), Some(&node_tags)),
            (node_dir.join("model-profiles.ini"), Some(&record)),
            (dirs[0].join(INSTANCE_PROFILES_FILE), Some(&shadows[0])),
            (dirs[1].join(INSTANCE_PROFILES_FILE), Some(&shadows[1])),
        ];
        for (path, text) in extra {
            let mut name = path.clone().into_os_string();
            name.push(".pre-neutral");
            let backup = std::path::PathBuf::from(name);
            if let (Some(text), true, false) = (text, path.exists(), backup.exists()) {
                write(&backup, text)?;
            }
        }
        for i in 0..2 {
            for (name, text) in [
                ("models.ini", Some(&pools[i])),
                (MODEL_TAGS_FILE, tags[i].as_ref()),
            ] {
                let backup = dirs[i].join(format!("{name}.pre-neutral"));
                if let (Some(text), false) = (text, backup.exists()) {
                    if name == "models.ini" && text.is_empty() && !dirs[i].join(name).exists() {
                        continue;
                    }
                    write(&backup, text)?;
                }
            }
        }
        // The `applied` digests that are the old render's, kept to re-stamp once the new render
        // is known.
        let dir = &dirs[0];
        let instances = std::fs::read_to_string(dir.join(INSTANCES_FILE)).unwrap_or_default();
        let ids: Vec<String> = pai_core::ini::parse_sections(&instances)
            .into_iter()
            .map(|section| section.id)
            .filter(|id| crate::paths::valid_instance_id(id))
            .collect();
        let standing: Vec<(String, String)> = ids
            .iter()
            .filter(|id| applied_stands(dir, id))
            .map(|id| {
                let old = std::fs::read_to_string(
                    crate::paths::instance_models_in(dir, id).unwrap_or_default(),
                )
                .unwrap_or_default();
                (id.clone(), old)
            })
            .collect();
        // The order: the Shadows' names, the record, the node's tags, the forms, the engine tags.
        for i in 0..2 {
            if let Some(text) = &plan.shadows[i] {
                self.write_pool_quiet(engines[i], text)
                    .map_err(|e| format!("{INSTANCE_PROFILES_FILE}: {e:?}"))?;
            }
        }
        if let Some(text) = &plan.record {
            write(&record_path, text)?;
        } else if missing {
            write(&record_path, &record)?;
        }
        if next_tags != node_tags {
            write(&node_tags_path, &next_tags)?;
        }
        for i in 0..2 {
            if let Some(text) = &plan.forms[i] {
                write(&dirs[i].join("models.ini"), text)?;
            }
        }
        for i in 0..2 {
            if tags[i].is_some() {
                std::fs::remove_file(dirs[i].join(MODEL_TAGS_FILE)).map_err(|e| io(&dirs[i], e))?;
            }
        }
        // Point 8: where the old render and the new one are the same preset, the digest of a
        // running instance that was the old render's becomes the new render's.
        for (id, old) in standing {
            let new = keep_blank_lines(&old, render_of_id(dir, &id, &instances));
            if !pai_core::assign::same_preset(&old, &new) {
                continue;
            }
            let launch = crate::launch::instance_launch_ini_in(dir, &id)
                .and_then(|path| std::fs::read(path).ok())
                .unwrap_or_default();
            let Some(file) = applied_file(&id) else {
                continue;
            };
            let Some(text) = read_applied(Engine::LlamaCpp, &id) else {
                continue;
            };
            let digest = digest_of(new.as_bytes(), &launch);
            let rest = text.split_once('\n').map_or("", |(_, rest)| rest);
            // A short write only reads as pending, cleared at the next start.
            let _ = restamp_applied(&file, &format!("{digest}\n{rest}"));
        }
        Ok(plan.log.iter().map(neutral::line).collect())
    }

    /// M8 (`ARCHITECTURE.md`, UL0 step 19): the re-key of the instances, run by
    /// the start after its name is owned, in a thread nothing joins. Every
    /// instance of the record under a non-generated id is moved to a generated
    /// one by `rekey_all` with the real seams: the service manager, the state
    /// folders under `paths::instance_state_dir`, the record and the pairs in the
    /// engine's config folder, and the logs of `paths::system_log_dir`. Holds
    /// `writing` only for the record and pair writes, never across a stop's wait.
    /// Failures are logged by `rekey_all` and answered here for the caller's own
    /// use. When the record changed, the render pass runs again so the rows it
    /// keeps (`not_converged`) name the ids the record holds now.
    pub fn rekey_instances(&self) -> Vec<(String, super::rekey_instance::RekeyInstanceError)> {
        use super::rekey_instance::{rekey_all, Env};
        let dir = self.engine_dir(Engine::LlamaCpp);
        let before = std::fs::read_to_string(dir.join(INSTANCES_FILE)).unwrap_or_default();
        let state_root = crate::paths::instance_state_dir();
        let logs_dir = crate::paths::system_log_dir();
        let strata_dir = crate::paths::engine_config_dir_of(Engine::Strata);
        let origin = std::time::Instant::now();
        let now = || origin.elapsed();
        let sleep = |d: std::time::Duration| std::thread::sleep(d);
        let render = |old: &str, new: &str| rekey_copy(&*self.group, &dir, old, new);
        let log = |line: &str| eprintln!("{line}");
        let env = Env {
            config_dir: &dir,
            strata_config_dir: &strata_dir,
            state_root: &state_root,
            logs_dir: &logs_dir,
            state_dir_user_set: &profile_sets_state_dir,
            service: &self.service,
            writing: &self.writing,
            now: &now,
            sleep: &sleep,
            render: &render,
            checkpoint: &|_| true,
            log: &log,
        };
        let draw = || {
            let mut draws = std::iter::from_fn(|| (self.id_random)()).take(ID_DRAW_MAX);
            pai_core::ids::generate_id(|_| false, &mut draws)
        };
        let failures = rekey_all(&env, &draw);
        let after = std::fs::read_to_string(dir.join(INSTANCES_FILE)).unwrap_or_default();
        if after != before {
            self.report_render_failures(&self.render_failures());
        }
        failures
    }

    /// Whether the re-key of the profile ids (M7) or a migration failed at the
    /// start, so M8 skips itself.
    pub fn rekey_failed(&self) -> bool {
        self.rekey_failed.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// M7 (`ARCHITECTURE.md`, "Amendment: UR2, F2c, F3b, F3c, F5 and UL0
    /// resliced", item 16): the re-key of the profile ids, under the `writing`
    /// lock, after the migration. A failure is reported as a migration failure
    /// on the file that failed, the log and the action record, and sets
    /// [`Self::rekey_failed`]; the rest of the start goes on. Answers whether the
    /// render pass may run: not after a failure that left the map on disk, so the
    /// instances keep the pair they converged on until the retry finishes.
    fn rekey_profiles(&self) -> bool {
        let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let dir = self.engine_dir(Engine::LlamaCpp);
        let node = crate::paths::manager_ini();
        match self.rekey_files(&dir, &node) {
            Ok(()) => true,
            Err(e) => {
                eprintln!("{}", e.log_line());
                let error = match &e.cause {
                    super::rekey::Cause::Io(io) => io.kind(),
                    super::rekey::Cause::Malformed(_) => std::io::ErrorKind::InvalidData,
                    super::rekey::Cause::NoIds => std::io::ErrorKind::Other,
                };
                let name = e
                    .path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                self.report_migrations(&[MigrationFailure { name, error }]);
                self.rekey_failed
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                !super::rekey::map_exists(&dir)
            }
        }
    }

    /// The steps of M7 over the pools in `dir` and the node file `node`: the
    /// backups (M2), the fill of `ModelsDir` (M3), the map (M1) and its apply
    /// (M4). A tree with no old name and no fill due is left alone; the fill
    /// also runs over a tree of ids that has a folder to fill from.
    fn rekey_files(
        &self,
        dir: &std::path::Path,
        node: &std::path::Path,
    ) -> Result<(), super::rekey::RekeyError> {
        use super::rekey::io_at;
        let renamed = super::rekey::pending(dir).map_err(io_at(dir))?;
        let old = crate::paths::instance_models_dir();
        let default = crate::paths::default_models_dir();
        if !renamed && !super::rekey::fill_due(dir, node, &old, &default).map_err(io_at(node))? {
            return Ok(());
        }
        if renamed {
            super::rekey::back_up(dir, node)?;
        }
        super::rekey::fill_models_dir(dir, node, &old, &default)?;
        if renamed {
            let mut draws = std::iter::from_fn(|| (self.id_random)()).take(ID_DRAW_MAX);
            let strata = self.engine_dir(Engine::Strata);
            let map = super::rekey::draw_map(dir, &strata, &mut draws)?;
            // A tree with the record keeps the model names there, so the pool takes none.
            let refused = super::rekey::rekey_record(
                &crate::paths::model_profiles_ini(),
                &crate::paths::system_config_dir().join(MODEL_TAGS_FILE),
                dir,
                &map,
            )?;
            let mut write = |path: &std::path::Path, text: &str| {
                super::rekey::write_rekeyed(path, text, &*self.group)
            };
            for (old, id) in refused.iter().flatten() {
                self.action_log.record(&format!(
                    "action=\"migrate\" target={:?} caller=- principal=- account=- outcome={:?}",
                    "model-profiles.ini",
                    format!("{old} not renamed to {id}, which is there: both kept")
                ));
            }
            super::rekey::apply_map_at(dir, &map, refused.is_none(), &mut write)?;
        }
        Ok(())
    }

    /// The model data model migration of [`pai_core::migrate_model`], taken
    /// under the `writing` lock a write holds, so no service answers between
    /// two of its writes and none reads a half-migrated file. Answers the
    /// failures, in the order they happened, empty when the start migrated the
    /// tree (a tree already migrated answers none).
    fn migrate_model(&self) -> Vec<MigrationFailure> {
        let _guard = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        self.migrate_model_files()
    }

    /// The migration over the engine's config folder: every file read once,
    /// [`pai_core::migrate_model`] answering the new texts, and every write
    /// through the manager's own writer, so a migrated file keeps the mode of
    /// the file it replaces and the group of an instance file. The writes go in
    /// the order `migrate_model` documents, and the two files the new shape has
    /// no place for go last, once the record is the migration's own. A read that
    /// fails stops the migration with the reason: the tree is left as it stands
    /// and the next start reads it again, and a tree that is already migrated
    /// answers the same bytes it has.
    fn migrate_model_files(&self) -> Vec<MigrationFailure> {
        let dir = self.engine_dir(Engine::LlamaCpp);
        let mut failures: Vec<MigrationFailure> = Vec::new();
        let Some(instances) = read_tree(&dir, INSTANCES_FILE, &mut failures) else {
            return failures;
        };
        let Some(assignments) = read_tree(&dir, ASSIGNMENTS_FILE, &mut failures) else {
            return failures;
        };
        let Some(models) = read_tree(&dir, "models.ini", &mut failures) else {
            return failures;
        };
        let Some(models_disabled) = read_tree(&dir, "models.ini.disabled", &mut failures) else {
            return failures;
        };
        let Some(instance_profiles) = read_tree(&dir, INSTANCE_PROFILES_FILE, &mut failures) else {
            return failures;
        };
        // Every server profile the instances run, read as it stands: the
        // migration answers each one with its address out. A profile whose file
        // is not there is left out: the migration creates no file.
        let mut server_profiles: std::collections::BTreeMap<String, String> =
            std::collections::BTreeMap::new();
        for name in server_profile_names() {
            let file = format!("server@{name}.ini");
            match std::fs::read_to_string(dir.join(&file)) {
                Ok(text) => {
                    server_profiles.insert(name, text);
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    failures.push(MigrationFailure {
                        name: file,
                        error: e.kind(),
                    });
                    return failures;
                }
            }
        }
        let old = pai_core::migrate_model::OldFiles {
            models,
            models_disabled,
            instance_profiles,
            assignments,
            instances,
            server_profiles,
        };
        let new = pai_core::migrate_model::migrate_model(&old);
        // The two files the new shape has no place for: the record the migration
        // wrote names an instance profile for every instance, so the address sits
        // in it and the pool is merged. A record with no section names no instance
        // and is migrated the same: a stray `assignments.ini` is a file nothing
        // reads.
        let retired: &[&str] = if record_is_migrated(&new.instances) {
            &[ASSIGNMENTS_FILE, "models.ini.disabled"]
        } else {
            &[]
        };
        // The backup of every file this start changes, written before any of
        // them is written, so the install's own text survives the migration.
        // Each one carries the text the start writes for it, and a file that
        // already holds it is no old-shape file: the migration is idempotent, so
        // a start of a migrated tree reads the new shape and answers the same
        // bytes, and `instance-profiles.ini` has no old text at all (IP2 review
        // D1). The two retired files are changed by being gone, so they are
        // listed with no text of theirs.
        let mut changes: Vec<(String, Option<&str>)> = vec![
            (
                INSTANCE_PROFILES_FILE.to_string(),
                Some(&new.instance_profiles),
            ),
            (INSTANCES_FILE.to_string(), Some(&new.instances)),
            ("models.ini".to_string(), Some(&new.models)),
        ];
        changes.extend(
            new.server_profiles
                .iter()
                .map(|(name, text)| (format!("server@{name}.ini"), Some(text.as_str()))),
        );
        changes.extend(retired.iter().map(|name| (name.to_string(), None)));
        for (name, text) in &changes {
            if let Err(e) = ensure_backup(&dir, name, *text, BACKUP_SUFFIX) {
                failures.push(MigrationFailure {
                    name: name.clone(),
                    error: e.kind(),
                });
            }
        }
        if failures.is_empty() {
            // The writes, in the order `migrate_model` documents: the pool of
            // instance profiles, the record, the merged pool of model profiles,
            // every server profile with the address out of it.
            write_migrated(
                &dir,
                &ConfigFile::Models,
                INSTANCE_PROFILES_FILE,
                &new.instance_profiles,
                &*self.group,
                &mut failures,
            );
            write_migrated(
                &dir,
                &ConfigFile::Models,
                INSTANCES_FILE,
                &new.instances,
                &*self.group,
                &mut failures,
            );
            let failed_before = failures.len();
            write_migrated(
                &dir,
                &ConfigFile::Models,
                "models.ini",
                &new.models,
                &*self.group,
                &mut failures,
            );
            // The pool the migration wrote drops the tags of the profiles it
            // dropped, as every pool write does, and only a pool that landed
            // is pruned (no record exists before MT1's tree, so this finds
            // nothing to drop on a first start).
            if failures.len() == failed_before {
                if let Err(e) = self.prune_model_tags(&new.models) {
                    failures.push(MigrationFailure {
                        name: MODEL_TAGS_FILE.to_string(),
                        error: e.kind(),
                    });
                }
            }
            for (name, text) in &new.server_profiles {
                write_migrated(
                    &dir,
                    &ConfigFile::ServerProfile(name.clone()),
                    &format!("server@{name}.ini"),
                    text,
                    &*self.group,
                    &mut failures,
                );
            }
        }
        // The removals, last: the record, the instance profiles and the pool are
        // written, so `assignments.ini` and `models.ini.disabled` are files
        // nothing reads. A file that is not there is already gone.
        if failures.is_empty() {
            for name in retired {
                match std::fs::remove_file(dir.join(name)) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => failures.push(MigrationFailure {
                        name: (*name).to_string(),
                        error: e.kind(),
                    }),
                }
            }
        }
        failures
    }

    /// One record for each migration failure that stopped the start, so a tree
    /// left half-migrated is not silent: the action is `migrate`, the target
    /// the file, the outcome the io kind. The manager acts for itself at its
    /// start, so caller, principal and account are the bare `-`, as with a
    /// render failure. A log, like the action records: the manager's own words,
    /// not user text.
    fn report_migrations(&self, failures: &[MigrationFailure]) {
        for failure in failures {
            self.action_log.record(&format!(
                "action=\"migrate\" target={:?} caller=- principal=- account=- outcome={:?}",
                failure.name, failure.error
            ));
        }
    }

    /// One record for a start that planned no services, in either of two
    /// cases: the instance record ([`INSTANCES_FILE`]) could not be read, or
    /// it read whole and named no instance (an empty one, one cut
    /// mid-header, one of comments). Both plan nothing, so nothing was
    /// synced: a sync against an empty list deletes the service of every
    /// instance, which a read that failed must never do, and a record that
    /// names none is treated like it. The action is `sync`, the target the
    /// record's name, the outcome the io kind the caller passes (a listing
    /// that read whole passes `InvalidData`, as no read failed); caller,
    /// principal and account are the bare `-` (the manager acting for itself
    /// at its start), as with a render failure. A log, like the action
    /// records: the manager's own words, not user text.
    pub fn sync_report(&self, why: &std::io::Error) {
        self.action_log.record(&format!(
            "action=\"sync\" target={INSTANCES_FILE:?} caller=- principal=- account=- outcome={:?}",
            why.kind()
        ));
    }

    /// The render of every instance, taken under the `writing` lock by
    /// [`Self::render_locked`] and by a write: a render is the pool as it
    /// is on disk, so it belongs with the write that changed it. One record
    /// comes back per instance whose pair did not land, in the record's order:
    /// the fit check that refused it (`ManagerError::Invalid`) or the IO error
    /// that stopped the write; a render that cannot be written does not stop
    /// the rest. The render writes the instance's pair, `models@<id>.ini` and
    /// `launch@<id>.ini`, together (`ARCHITECTURE.md` "Convergence: idempotent
    /// apply, drift and the last good render"): a pair whose text the pass does
    /// not change is not written, and an instance whose pair the fit check
    /// refused keeps the bytes it has, reported not converged with that
    /// check's reason. Each instance's fit checks measure the render against
    /// its pair on disk, the last good one (a fit failure writes neither file,
    /// so what stands on disk is the state the instance is running towards): a
    /// write's pass and the start's pass judge the same way, so a save that
    /// grows nothing over the pair that stands asks the GPU probe for nothing,
    /// and a render that grew past the pair while the manager was away keeps
    /// its bytes and is reported not converged. The pass's keyed refusals are
    /// kept in memory, the rows a read answers until the next pass measures the
    /// tree again (IP3c review 8).
    fn render_all_locked(&self) -> Vec<(String, ManagerError)> {
        let dir = self.engine_dir(Engine::LlamaCpp);
        let on_disk = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
        let io = |e: std::io::Error| ManagerError::Io(e.kind());
        let record = on_disk(INSTANCES_FILE);
        let names = models_view(Engine::LlamaCpp, &on_disk("models.ini"));
        // The shape of the record, which decides below whether a render that
        // already holds its text is rewritten.
        let migrated = record_is_migrated(&record);
        let mut failures = Vec::new();
        let served = served_profiles(&on_disk("instance-profiles.ini"), &names);
        // Who the pair of `id` is, beside it; a write that fails costs the
        // speed history its names and nothing else.
        let name_pair = |id: &str| {
            let profile = record_key(&record, id, "InstanceProfile").unwrap_or_default();
            if let Err(e) = write_serves(&dir, id, &profile, &served, &*self.group) {
                eprintln!("{}: {e}", serves_file(&dir, id).display());
            }
        };
        let ids: std::collections::BTreeSet<String> = pai_core::ini::parse_sections(&record)
            .into_iter()
            .map(|section| section.id)
            .filter(|id| crate::paths::valid_instance_id(id))
            .collect();
        for id in ids {
            let (path, launch_path) = match (
                crate::paths::instance_models_in(&dir, &id),
                crate::launch::instance_launch_ini_in(&dir, &id),
            ) {
                (Some(path), Some(launch_path)) => (path, launch_path),
                _ => continue,
            };
            // The pair the instance converges to, as its launch reads it. The
            // record naming no server profile the engine has a file for gives no
            // launch: the pass writes no launch file, and the launch reads the
            // profile itself, as it did before the first render.
            let mut models = render_of_id(&dir, &id, &record);
            if applied_stands(&dir, &id) {
                let held = std::fs::read_to_string(&path).unwrap_or_default();
                models = keep_blank_lines(&held, models);
            }
            let pair = (models, launch_render_in(&dir, &id));
            // A pair that already holds the text the pass gives stands where it
            // is: the start renders every instance every time, and a start of a
            // migrated install changes no byte and no mtime (IP2 review D1). The
            // launch file is part of the pair, so it is part of that rule. A
            // tree the migration has not written is rendered as the manager
            // always rendered it (IP2 review D4b).
            let same = pair_stands(&dir, &id, &pair);
            if migrated && same {
                name_pair(&id);
                continue;
            }
            // The fit checks of this one instance's pair: a render that does not
            // fit on this instance's cards keeps its bytes, and the instance is
            // not converged. The same write lands on the instance that fits
            // (IP3c: the fit checks are per instance, the checks of the entry
            // itself are the whole save's). `today` is the whole pair on disk,
            // the launch with the model list: the cards and the cap the pair
            // stands on are the ones its own launch names.
            let today = (
                std::fs::read_to_string(&path).unwrap_or_default(),
                std::fs::read_to_string(&launch_path).ok(),
            );
            if let Err(refusal) = self.pair_fit(&dir, &id, &pair, &today, &names) {
                failures.push((id, ManagerError::Invalid(refusal)));
                continue;
            }
            // A render holds model profile text alone, so it carries the model profile
            // file's mode and needs no group of its own. The launch is a server
            // config: it carries the server profile's mode and group, the mode
            // the instance's account can read.
            let written = write_served_file(&path, &ConfigFile::Models, &pair.0, &*self.group)
                .and_then(|_| match &pair.1 {
                    Some(launch) => write_served_file(
                        &launch_path,
                        &ConfigFile::ServerProfile(id.clone()),
                        launch,
                        &*self.group,
                    ),
                    None => Ok(()),
                });
            match written {
                Ok(()) => name_pair(&id),
                Err(e) => failures.push((id, io(e))),
            }
        }
        // The rows the reads answer until the next pass: this pass's keyed
        // refusals, in its order. An instance the pass skipped, its pair
        // already standing, is in no row, so the read says it converged
        // (IP3c review 8). The IO failures are not rows: the write's own
        // failure, as [`Self::write_failure`] reads them.
        *self.not_converged.lock().unwrap_or_else(|e| e.into_inner()) = failures
            .iter()
            .filter_map(|(id, err)| match err {
                ManagerError::Invalid(refusal) => Some((id.clone(), refusal.clone())),
                _ => None,
            })
            .collect();
        failures
    }

    /// The convergence of instance `id`: the keyed refusal the last render pass
    /// left for it, and `converged` when it left none. Read from memory, measured
    /// nowhere here (`ARCHITECTURE.md` "Convergence": not converged is derived,
    /// recomputed at the manager's start and at every write): the memory check
    /// runs the engine's probe, and the render of a not-converged instance is
    /// larger than the pair that stands, so a read that measured again would ask
    /// a card for every one of them (IP3c review 8). The pass writes the rows at
    /// the start and at every write, so a manager that starts again over the same
    /// tree answers the same rows before any read.
    fn convergence(&self, id: &str) -> (bool, Option<pai_core::checks::Refusal>) {
        let rows = self.not_converged.lock().unwrap_or_else(|e| e.into_inner());
        match rows.iter().find(|(row, _)| row == id) {
            Some((_, refusal)) => (false, Some(refusal.clone())),
            None => (true, None),
        }
    }

    /// Whether the pair instance `id` runs is not the pair on disk: its launch
    /// recorded the digest of the pair it started with in [`applied_file`], and
    /// the files digest differently. An instance with no record of what it
    /// applied runs a pair this install never recorded, so it drifts too, until
    /// its next start; an id with no readable pair drifts by no definition
    /// (`ARCHITECTURE.md` "Convergence", IP3c). The file fact alone, asking
    /// NOTHING of the service manager and ungated by the unit's state: the
    /// gateway and the writes' answers gate themselves. The row of
    /// [`Self::instances`] shows it only while the unit is Active (PR1).
    pub fn pending_restart(&self, id: &str) -> bool {
        match (
            applied_digest(id),
            pair_digest_in(&self.engine_dir(Engine::LlamaCpp), id),
        ) {
            (Some(applied), Some(pair)) => applied != pair,
            (None, Some(_)) => true,
            _ => false,
        }
    }

    /// Whether a write moved instance `id` off the pair its launch recorded: the
    /// two digests, with a record REQUIRED. An instance that never recorded a
    /// pair applied nothing, so no write moved it to a restart and its unit's
    /// state is worth no ask; the drift of [`Self::pending_restart`] is the
    /// wider reading of the same files, the row's (IP3c review 4).
    fn pair_moved(&self, id: &str) -> bool {
        match (
            applied_digest(id),
            pair_digest_in(&self.engine_dir(Engine::LlamaCpp), id),
        ) {
            (Some(applied), Some(pair)) => applied != pair,
            _ => false,
        }
    }

    /// The fit checks of instance `id`'s pair: the memory the render needs on
    /// the cards its launch names, the `load-on-startup` count of its model
    /// list against the `ModelsMax` of its launch, and the GPUs its model
    /// profiles name, all judged against the pair on disk (`today`). Each side
    /// is measured on ITS OWN cards and cap, the ones its launch carries: the
    /// pair on disk is the last good one, so it fits the cards it was rendered
    /// for, and a switch that narrows those cards, lowers that cap, or puts a
    /// named GPU outside is the news that stops the pair (`ARCHITECTURE.md`
    /// "Convergence", IP3c review: fit is judged against the pair on disk). The
    /// model files are not judged here: the save that moves them judges them,
    /// and an instance whose model file vanished is no reason to stop rendering
    /// it (the boot render converges a tree whose files are missing). A pair the
    /// pass leaves alone grows nothing and names nothing new, so it is judged on
    /// nothing.
    fn pair_fit(
        &self,
        dir: &std::path::Path,
        id: &str,
        pair: &(String, Option<String>),
        today: &(String, Option<String>),
        names: &str,
    ) -> Result<(), pai_core::checks::Refusal> {
        check_render_memory(
            &pair.0,
            &today.0,
            id,
            &*self.gpus,
            &pair_devices(dir, today, id),
            &pair_devices(dir, pair, id),
            names,
        )?;
        check_pair_startup_count(
            &pair.0,
            &today.0,
            pair_cap(dir, pair, id),
            pair_cap(dir, today, id),
            id,
        )?;
        check_pair_devices(
            &pair.0,
            &today.0,
            id,
            &pair_devices(dir, today, id),
            &pair_devices(dir, pair, id),
            names,
        )
    }

    /// The failures of a render pass that stop the write: an IO failure of a
    /// render, the first in id order. A pair the fit check refused is not the
    /// write's failure: the save landed, that instance kept its last good pair,
    /// and the answer names it (`Self::write_pool`).
    fn write_failure(&self, failures: &[(String, ManagerError)]) -> Option<ManagerError> {
        failures
            .iter()
            .map(|(_, err)| err)
            .find(|err| !matches!(err, ManagerError::Invalid(_)))
            .cloned()
    }

    /// The render pass: the instances whose pair the fit check refused, keyed
    /// and in id order, and the write's own failure when the write of a pair
    /// failed, the first in id order as a write always answered. Each
    /// instance's fit checks measure the render against its pair on disk
    /// ([`Self::render_all_locked`]).
    fn render_pass(&self) -> RenderPass {
        let pass = self.render_all_locked();
        match self.write_failure(&pass) {
            Some(err) => Err(err),
            None => Ok(pass
                .into_iter()
                .filter_map(|(id, err)| match err {
                    ManagerError::Invalid(refusal) => Some((id, refusal)),
                    _ => None,
                })
                .collect()),
        }
    }

    /// The instances of this node that are not converged: one row per instance
    /// whose pair the render refused, in id order (`ARCHITECTURE.md`
    /// "Convergence", IP3c). A write's answer carries them beside the running
    /// instances it moved, and the rows of `instances` carry the same keyed
    /// reason. Derived by a render pass over the files, never kept. The pass's
    /// own failure is the caller's, as a write's is: a pair that could not be
    /// read or written is not a pair that stands. Taken under the `writing` lock
    /// the caller holds, as every save is: a save's answer reads the rows the
    /// pass it just ran left, on the same thread.
    fn not_converged_locked(&self) -> Result<Vec<NotConverged>, ManagerError> {
        Ok(not_converged_of(&self.render_pass()?))
    }

    /// [`Self::drift_running`] beside the rows of [`Self::not_converged_locked`]:
    /// the answer of a save that re-renders ([`Affected`], IP3c). Taken under the
    /// `writing` lock, as every save is, so the rows speak of the pair the save's
    /// pass left. The stream and the bus answer it to every save that re-renders,
    /// the pool writes included.
    pub fn affected(&self) -> Result<Affected, ManagerError> {
        Ok(Affected {
            running: self.drift_running()?,
            not_converged: self.not_converged_locked()?,
        })
    }

    /// The answer of a save that re-renders, from the render pass the save
    /// itself ran (IP3c): the rows of that pass, beside `running`, the
    /// instances the save answers as moved. A save takes its rows from the pass
    /// it left the files with, never from a pass run again after it: the second
    /// pass renders what the first wrote and can disagree with it. The pass's own
    /// failure is the save's, as a write's is, so the rows arrive unwrapped.
    /// Taken under the `writing` lock, as every save is.
    fn affected_of(
        &self,
        failures: &[(String, pai_core::checks::Refusal)],
        running: Vec<String>,
    ) -> Affected {
        Affected {
            running,
            not_converged: not_converged_of(failures),
        }
    }

    /// The instances a save that re-renders answers as `running` (IP3c,
    /// `ARCHITECTURE.md` "Convergence"): the ones of this node that recorded the
    /// pair their launch started with, are up, and now run a pair that is not the
    /// pair on disk, in the record's order. The compare comes first: only an
    /// instance whose pair moved off its record is asked of the service manager,
    /// so a save that changed no pair touches no unit, and an instance that
    /// recorded no pair applied nothing, so no save moved it to a restart and its
    /// unit is asked for nothing (review 4). Exactly the instances the page offers
    /// a restart to, and the twin of
    /// [`Self::drift_running_using_profile`], which walks one profile. The
    /// rows beside them come from the render pass, read from the files the save
    /// left, never kept.
    fn drift_running(&self) -> Result<Vec<String>, ManagerError> {
        let record = self.read_record_locked()?;
        Ok(pai_core::ini::parse_sections(&record)
            .into_iter()
            .map(|section| section.id)
            .filter(|id| self.pair_moved(id))
            .filter(|id| {
                self.service
                    .status(Engine::LlamaCpp, id)
                    .is_ok_and(|state| state == UnitState::Active)
            })
            .collect())
    }

    /// The node's compute devices, from the engine's own probe, with the moment
    /// it ran: the list a model profile page distributes a model over. The
    /// host's inventory travels with it (`NodeDevices`'s `ram_mib` and
    /// `cpu_threads`, read from the machine by the seam, R1). A read,
    /// so it records no action, reaches no service manager and writes no file;
    /// the probe runs as the manager, which is why the right is asked before it.
    /// A call for the caller's own asks `control` of polkit WITHOUT interaction
    /// ([`Authority::is_authorized_quietly`], the way a read that can prompt for
    /// nothing is asked): a device list is worth no challenge over the user's own
    /// session, so a caller polkit would challenge is refused. A call naming a
    /// principal is the `As` form, gated on the pair alone, as every other `As`
    /// verb. Either refusal is [`ManagerError::NotAuthorized`] with the probe
    /// never run: a caller with no right must not make the manager spawn the
    /// engine.
    pub fn devices(&self, who: &Requester) -> Result<pai_core::client::NodeDevices, ManagerError> {
        self.authorize_quietly(who, Action::Control)?;
        Ok(self.gpus.devices())
    }

    /// The node's own info (AN3, `ARCHITECTURE.md` "About and node info"): its
    /// operating system and kernel, what its Vulkan read answered, and one row
    /// per GPU with the kernel's driver and the Vulkan one joined onto it. The
    /// gate is the gate of [`Self::devices`], because this read may spawn the
    /// Vulkan child: the caller's own read is `control` asked WITHOUT
    /// interaction, the `As` form is the bff's account vouching for a current
    /// member of `pai`, and every refusal is [`ManagerError::NotAuthorized`]
    /// with no child spawned and no host read: a caller with no right must not
    /// make the manager spawn the child. A read, so it records no action and
    /// reaches no service manager. The three parts are read in the page's
    /// order, the OS, the kernel's rows, the child's answer, and the join is
    /// the core's ([`pai_core::vulkan::join`]), so the director's node gets
    /// the same rows; a Vulkan read of `none` or `failed` joins nothing and
    /// keeps the kernel's rows, which is a hole in the page, never an error.
    pub fn node_info(
        &self,
        who: &Requester,
    ) -> Result<pai_core::client::NodeInfoReply, ManagerError> {
        self.authorize_quietly(who, Action::Control)?;
        let os = self.node.os();
        let kernel_rows = self.node.gpus();
        let probe = self.node.vulkan();
        let gpus = pai_core::vulkan::join(&kernel_rows, &probe);
        // No memory read moment (M7, ARCHITECTURE.md "Always running, and the
        // node's metrics"): the observer samples the node's live memory, and
        // the reply carries the node's facts only.
        Ok(pai_core::client::NodeInfoReply {
            os,
            vulkan: probe.status,
            gpus,
        })
    }

    /// M3 of "Choosing the model file on the web" (`ARCHITECTURE.md` (4) and
    /// "One models folder for every engine" (3)): the node's one models
    /// folder (`paths::default_models_dir()`) as the picker's file list. The
    /// gate is the gate of [`Self::devices`]: the caller's own read is
    /// `control` asked WITHOUT interaction, the `As` form is the bff's account
    /// vouching for a current member of `pai`, and every refusal is
    /// [`ManagerError::NotAuthorized`] with the folder never opened.
    ///
    ///
    /// The folder is opened only for a caller the gate lets through. A folder
    /// that is missing, is not a folder, or cannot be read answers no rows and
    /// the keyed `models-dir-unreadable` naming it, INSIDE a success: the
    /// picker shows an empty list with a text, the call does not fail. A
    /// folder below it that cannot be opened is skipped, its files simply
    /// absent. The walk is the folder's own ([`walk_models_dir`]), its bound of
    /// entries visited being this manager's [`Self::walk_max_entries`]: no
    /// service manager is reached, no file is written, no action recorded.
    pub fn model_files(
        &self,
        who: &Requester,
    ) -> Result<pai_core::client::ModelFilesReply, ManagerError> {
        self.authorize_quietly(who, Action::Control)?;
        Ok(walk_models_dir(
            &self.models_folder(),
            self.walk_max_entries,
        ))
    }

    /// The folder the models listing walks (F2a, ARCHITECTURE.md (7)): the
    /// node setting of `manager.ini` when it has `[Node] ModelsDir`, and the
    /// default folder when that value is refused, noted on each read; with no
    /// setting (no file, no key), the default folder.
    fn models_folder(&self) -> std::path::PathBuf {
        match node_models_dir() {
            None => crate::paths::default_models_dir(),
            Some(node) => {
                if let Some(reason) = &node.reason {
                    self.notes
                        .record(&crate::manager::models_dir_refused_message(&reason.value));
                }
                node.dir
            }
        }
    }

    /// The node's models folder as the setting of `manager.ini` gives it (F2b):
    /// the setting's folder, the default when it is refused or absent. A plain
    /// read, guarded by nothing, so it writes no notice: the listing's refusal
    /// notice is its caller's.
    pub fn models_dir(&self) -> String {
        node_models_dir().map_or_else(
            || crate::paths::default_models_dir().display().to_string(),
            |node| node.dir.display().to_string(),
        )
    }

    /// NB6: `model_info` of the form `profile` has on `engine`: llama.cpp's `model`, Strata's
    /// `native`. An engine the manager does not know is `unknown-engine`; one the profile has no
    /// form on is `no-model-profile-named`.
    pub fn model_info_of(
        &self,
        who: &Requester,
        profile: &str,
        engine: &str,
    ) -> Result<pai_core::client::ModelInfoReply, ManagerError> {
        self.authorize_quietly(who, Action::Control)?;
        let engine_id =
            Engine::from_name(engine).ok_or_else(|| one_value_refusal("unknown-engine", engine))?;
        self.model_info_in(profile, Some(engine_id))
    }

    /// L1 of "Layers, MoE and tensor placement on the web model profile page"
    /// (ARCHITECTURE.md (1)): the layer facts of ONE saved model profile, by
    /// its id. The gate is the gate of reading `models.ini`
    /// ([`Self::authorize_quietly`] with `control`): the caller's own read is
    /// polkit asked quietly, the `As` form is the bff's account vouching for a
    /// current member of `pai`, and every refusal reads nothing. The section is
    /// looked for in `models.ini`, else in `models.ini.disabled` (a switched-off
    /// profile has sliders too); no section, and `*`, answer the keyed
    /// `no-model-profile-named`. `model` resolves as `model_path` resolves it,
    /// against the instances' working directory, and the key the section lacks
    /// is the pool's `[*]` one, key by key, as `estimated_of` reads it. The
    /// outcomes are all a SUCCESS of the call, with `info` null and a keyed
    /// `reason` (the outcome table of the design); a shard set declaring more
    /// shards than [`MAX_MODEL_SHARDS`] is `model-info-unreadable` naming the
    /// model, judged from the name with no shard opened. The reader's own text
    /// never travels, so no byte of a file it refused reaches the reply.
    /// `info` carries the tensor list of 2j (J1) beside the counts: every
    /// tensor of every shard, each shard's tensors in data-offset order, shard
    /// after shard, cut at the first row past either bound,
    /// [`pai_core::gguf_shape::MAX_TENSOR_ROWS`] rows or
    /// [`pai_core::gguf_shape::MAX_TENSOR_LIST_BYTES`] of their JSON, with
    /// `tensors_truncated` saying the model has more than the list carries.
    pub fn model_info(
        &self,
        who: &Requester,
        profile: &str,
    ) -> Result<pai_core::client::ModelInfoReply, ManagerError> {
        self.authorize_quietly(who, Action::Control)?;
        self.model_info_in(profile, None)
    }

    /// [`Self::model_info`], looking only at the form on `only` when it is given.
    fn model_info_in(
        &self,
        profile: &str,
        only: Option<Engine>,
    ) -> Result<pai_core::client::ModelInfoReply, ManagerError> {
        use pai_core::client::{ModelInfoReply, Reason};
        let reason = |key: &str, args: Vec<String>| ModelInfoReply {
            model: None,
            info: None,
            reason: Some(Reason {
                key: key.into(),
                args,
            }),
        };
        let named = |name: &str| -> Vec<pai_core::ini::Section> {
            std::fs::read_to_string(self.engine_dir(Engine::LlamaCpp).join(name))
                .map(|text| pai_core::ini::parse_sections(&text))
                .unwrap_or_default()
        };
        // The section, in the pool that has it: the enabled file first, the
        // switched-off one next.
        let enabled = std::fs::read_to_string(self.engine_dir(Engine::LlamaCpp).join("models.ini"))
            .map(|text| pai_core::ini::parse_sections(&models_view(Engine::LlamaCpp, &text)))
            .unwrap_or_default();
        let disabled = named("models.ini.disabled");
        let llama_found = profile_section(&enabled, profile)
            .map(|s| (enabled.as_slice(), s))
            .or_else(|| profile_section(&disabled, profile).map(|s| (disabled.as_slice(), s)))
            .filter(|_| only != Some(Engine::Strata));
        // A Strata profile's file is its own `native`, used only when absolute;
        // no `[*]` cascade and no fetch keys on that side.
        if llama_found.is_none() && only != Some(Engine::LlamaCpp) {
            let strata_sections: Vec<pai_core::ini::Section> =
                std::fs::read_to_string(self.engine_dir(Engine::Strata).join("models.ini"))
                    .map(|text| pai_core::ini::parse_sections(&models_view(Engine::Strata, &text)))
                    .unwrap_or_default();
            if let Some(section) = profile_section(&strata_sections, profile) {
                let native = section
                    .keys
                    .get("native")
                    .map(|v| v.trim())
                    .filter(|v| !v.is_empty());
                let Some(native) = native else {
                    return Ok(reason("model-info-no-native", vec![profile.to_string()]));
                };
                if !std::path::Path::new(native).is_absolute() {
                    return Ok(reason("model-info-unreadable", vec![native.to_string()]));
                }
                // Strata does not run through llama.cpp: its architecture is not judged by
                // llama.cpp's list.
                let mut reply = read_model_facts(std::path::Path::new(native))?;
                if let Some(info) = reply.info.as_mut() {
                    info.architecture_known = None;
                }
                return Ok(reply);
            }
        }
        let (sections, section) = match llama_found {
            Some(found) => found,
            None => return Err(one_value_refusal("no-model-profile-named", profile)),
        };
        let own = |key: &str| {
            section
                .keys
                .get(key)
                .map(String::as_str)
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        };
        // A fetch key of the section names no file of the node: the answer is
        // "fetched", and no file is opened.
        if let Some(key) = FETCH_KEYS.iter().find(|key| own(key).is_some()) {
            return Ok(reason("model-info-fetched", vec![(*key).to_string()]));
        }
        // The section's own `model`, else the pool's `[*]` one: the cascade is
        // PER KEY, exactly as `estimated_of` resolves it.
        let global = sections.iter().find(|s| s.id == "*");
        let get = |key: &str| {
            own(key).or_else(|| {
                global
                    .as_ref()
                    .and_then(|g| g.keys.get(key))
                    .map(String::as_str)
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .map(str::to_owned)
            })
        };
        let Some(model) = get("model") else {
            return Ok(reason("model-profile-no-model", vec![profile.to_string()]));
        };
        let cwd = crate::launch::instance_current_dir(
            cfg!(windows),
            &crate::paths::data_root(),
            &crate::paths::instance_state_dir(),
        );
        read_model_facts(&model_path(&model, &cwd))
    }

    /// The gate of a read that may prompt for nothing: the principal gate first,
    /// then polkit asked quietly, and for a call that vouches for a user nothing
    /// of polkit at all (the pair is its right, and polkit's subject is the
    /// caller, never the user the caller vouches for).
    fn authorize_quietly(&self, who: &Requester, action: Action) -> Result<(), ManagerError> {
        self.gate_principal(who)?;
        if who.principal.is_some() {
            return Ok(());
        }
        // The gateway's account is refused before polkit is asked (GW2b2).
        if self.authority.is_gateway(&who.caller) {
            return Err(ManagerError::NotAuthorized);
        }
        if self.authority.is_authorized_quietly(&who.caller, action) {
            Ok(())
        } else {
            Err(ManagerError::NotAuthorized)
        }
    }

    /// Whether `password` is `user`'s, and whether that user may configure:
    /// (ok, can_configure). Answers only the bff's account
    /// ([`Authority::is_bff`]), anyone else NotAuthorized with nothing
    /// checked. An empty user or password, a wrong password and an unknown
    /// user are all (false, false).
    pub fn authenticate(
        &self,
        caller: &Caller,
        user: &str,
        password: &str,
    ) -> Result<(bool, bool), ManagerError> {
        if !self.authority.is_bff(caller) {
            return Err(ManagerError::NotAuthorized);
        }
        if user.is_empty() || password.is_empty() {
            return Ok((false, false));
        }
        match self.passwords.check(user, password) {
            Ok(true) => Ok((true, self.passwords.is_member(user))),
            Ok(false) => Ok((false, false)),
            Err(PasswordError(message)) => Err(ManagerError::Service(ServiceError(message))),
        }
    }

    /// `SetHfTokenAs` (`ARCHITECTURE.md` "(9) M5", M5b): the bff's account
    /// writes the signed-in user's record, `hf-token` first, then `hf.ini`.
    /// The principal gate ([`Self::hf_principal`]) runs first, then the
    /// record's rules; a record a rule refuses is refused whole, nothing
    /// written. One action record, done or refused.
    pub fn set_hf_token(&self, who: &Requester, record: &str) -> Result<(), ManagerError> {
        let run = || -> Result<(), ManagerError> {
            self.hf_principal(who)?;
            let record = parse_hf_text(record)?;
            let record_text = hf_record_text(&record)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            write_hf_files(
                &crate::paths::system_config_dir(),
                &record_text,
                &hf_token_text(&record),
                &*self.group,
            )
        };
        let answer = run();
        self.record_action("SetHfTokenAs", HF_INI_FILE, Some(who), &answer);
        answer
    }

    /// `ClearHfTokenAs`: removes both files, `hf-token` first; a file that is
    /// absent is ok. The same gate and log as [`Self::set_hf_token`].
    pub fn clear_hf_token(&self, who: &Requester) -> Result<(), ManagerError> {
        let run = || -> Result<(), ManagerError> {
            self.hf_principal(who)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            let dir = crate::paths::system_config_dir();
            remove_if_present(&dir.join(HF_TOKEN_FILE))?;
            remove_if_present(&dir.join(format!("{HF_TOKEN_FILE}.tmp")))?;
            remove_if_present(&dir.join(format!("{HF_INI_FILE}.tmp")))?;
            remove_if_present(&dir.join(HF_INI_FILE))?;
            sync_dir(&dir).map_err(|e| ManagerError::Io(e.kind()))
        };
        let answer = run();
        self.record_action("ClearHfTokenAs", HF_INI_FILE, Some(who), &answer);
        answer
    }

    /// `HfCredentials`: the bff's account reads the record, `None` when there
    /// is none. A read that succeeds logs nothing; a refused one writes its
    /// line, as every refused call does. The answer is a secret.
    pub fn hf_credentials(
        &self,
        caller: &Caller,
    ) -> Result<Option<pai_core::hf_account::Record>, ManagerError> {
        let run = || -> Result<Option<pai_core::hf_account::Record>, ManagerError> {
            if !self.authority.is_bff(caller) {
                return Err(ManagerError::NotAuthorized);
            }
            read_hf_record(&crate::paths::system_config_dir().join(HF_INI_FILE))
        };
        let answer = run();
        if answer.is_err() {
            let who = Requester {
                caller: caller.clone(),
                principal: None,
            };
            self.record_action("HfCredentials", HF_INI_FILE, Some(&who), &answer);
        }
        answer
    }

    /// `RefreshHfToken` (M5b): the bff's account replaces the tokens of the
    /// stored record when `expected`, the SHA-256 hex of its refresh token,
    /// is that refresh token's hash; otherwise, or with no record, `Changed`
    /// and nothing written. The account and client id stored stay: a refresh
    /// never changes whose record it is. The incoming record is judged whole
    /// first.
    pub fn refresh_hf_token(
        &self,
        caller: &Caller,
        expected: &str,
        record: &str,
    ) -> Result<(), ManagerError> {
        let who = Requester {
            caller: caller.clone(),
            principal: None,
        };
        let run = || -> Result<(), ManagerError> {
            if !self.authority.is_bff(caller) {
                return Err(ManagerError::NotAuthorized);
            }
            let record = parse_hf_text(record)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            let dir = crate::paths::system_config_dir();
            let stored = read_hf_record(&dir.join(HF_INI_FILE))?.ok_or(ManagerError::Changed)?;
            if hex(&Sha256::digest(stored.refresh.0.as_bytes())) != expected {
                return Err(ManagerError::Changed);
            }
            let next = pai_core::hf_account::Record {
                account: stored.account,
                client_id: stored.client_id,
                ..record
            };
            let record_text = hf_record_text(&next)?;
            write_hf_files(&dir, &record_text, &hf_token_text(&next), &*self.group)
        };
        let answer = run();
        self.record_action("RefreshHfToken", HF_INI_FILE, Some(&who), &answer);
        answer
    }

    /// The gate of the verbs that write the Hugging Face record: a principal
    /// the bff vouches for, judged by [`Self::check_principal`]. A call with
    /// no principal is refused: the record is the signed-in user's, never the
    /// caller's own.
    fn hf_principal(&self, who: &Requester) -> Result<(), ManagerError> {
        match &who.principal {
            Some(principal) => self.check_principal(&who.caller, principal),
            None => Err(ManagerError::NotAuthorized),
        }
    }

    /// The log of one guarded call: renders the record with [`action_line`] and
    /// hands the whole line to [`ActionLog::record`], once per call, done or
    /// refused. The record names the `action` (the method's own name), the
    /// `target` (the instance id or file name as it was asked for), the caller,
    /// the principal (a bare `-` when absent), the account name the caller
    /// resolves to (a bare `-` when it does not resolve) and `answer`'s outcome.
    /// Never a password, never file contents: a write names only the file it wrote.
    pub(super) fn record_action<T>(
        &self,
        action: &str,
        target: &str,
        who: Option<&Requester>,
        answer: &Result<T, ManagerError>,
    ) {
        let account = who.and_then(|who| self.authority.account_name(&who.caller));
        self.action_log.record(&action_line(
            action,
            target,
            who,
            answer,
            account.as_deref(),
        ));
    }

    fn authorize(&self, caller: &Caller, action: Action) -> Result<(), ManagerError> {
        // The gateway's account is refused before polkit or the token is asked (GW2b2).
        if self.authority.is_gateway(caller) {
            return Err(ManagerError::NotAuthorized);
        }
        if self.authority.is_authorized(caller, action) {
            Ok(())
        } else {
            Err(ManagerError::NotAuthorized)
        }
    }

    /// The gate of a guarded call: the principal gate first, then, for the
    /// caller's own call (`principal` None), polkit, exactly as today. A call
    /// naming a principal needs no right of the caller's at all (the bff keeps
    /// none: the right is the pair), so polkit is asked for nothing, not even
    /// about the action: polkit's subject is the caller, never the user the
    /// caller vouches for. Either refusal is [`ManagerError::NotAuthorized`]
    /// before any path is resolved, so a refused call reads and writes nothing.
    pub(super) fn authorize_as(&self, who: &Requester, action: Action) -> Result<(), ManagerError> {
        self.gate_principal(who)?;
        if who.principal.is_none() {
            return self.authorize(&who.caller, action);
        }
        Ok(())
    }

    /// [`Self::check_principal`] when `who` vouches for a user, nothing when
    /// the call is the caller's own. A request naming a principal is gated
    /// before its action, whatever that action needs: the model profile files are
    /// open to every caller, and a call naming a user the manager refuses is
    /// refused whole, never answered as the caller's own.
    fn gate_principal(&self, who: &Requester) -> Result<(), ManagerError> {
        match &who.principal {
            Some(principal) => self.check_principal(&who.caller, principal),
            None => Ok(()),
        }
    }

    /// The checks a call that names a principal passes before its action
    /// runs, in this order, each failure [`ManagerError::NotAuthorized`] with
    /// nothing done and the later check not asked:
    ///
    /// 1. the caller is the bff's account ([`Authority::is_bff`]), the only
    ///    one vouching for a user; a refusal is never downgraded to a call as
    ///    the caller's own,
    /// 2. the name is well formed ([`principal_name_is_well_formed`]),
    /// 3. the account behind the name is a member of `pai` at this call
    ///    ([`PasswordChecker::is_member`], the same lookup `authenticate`
    ///    uses): asked every call, never cached here, never taken from the
    ///    caller, so a member removed between two calls is refused at the
    ///    next one.
    fn check_principal(&self, caller: &Caller, principal: &Principal) -> Result<(), ManagerError> {
        if !self.authority.is_bff(caller) {
            return Err(ManagerError::NotAuthorized);
        }
        if !principal_name_is_well_formed(&principal.0) {
            return Err(ManagerError::NotAuthorized);
        }
        if !self.passwords.is_member(&principal.0) {
            return Err(ManagerError::NotAuthorized);
        }
        Ok(())
    }

    /// Refuse the save of the server profile `name` when an instance runs it
    /// and its address collides with the profile of another instance, or with
    /// the address the web service listens at: the refusal names the instance,
    /// the service is named as itself. A profile no instance runs binds
    /// nothing, so it is judged against nothing: two spare profiles, or a spare
    /// and one in use, share an address. Its own host is resolved all the
    /// same, before that judgment: a host of this text that does not resolve is
    /// its own refusal, spare profile or not. An instance whose section names
    /// no profile, or names one whose file cannot be read, is skipped: its
    /// launch refuses it, and a save is never judged on the defaults of a file
    /// that is not there. An instance that runs the profile but carries an
    /// address of its own, a `Hostname`, a `Port` or a `Bind` (BL3b), is no
    /// instance at the profile's address, so the save is judged on it too.
    fn check_address(&self, name: &str, contents: &str) -> Result<(), ManagerError> {
        let cfg = crate::server_cfg::from_text(contents);
        let mine = binding(&cfg, &self.resolver).map_err(ManagerError::UnresolvableHost)?;
        // The record is read before the in-use judgment: `profile_in_use` reads
        // the same file fail-soft, so an unreadable record would answer no
        // holder and let the save write past a check it never ran.
        let record = self.read_record_locked()?;
        if !profile_in_use(name) {
            return Ok(());
        }
        self.check_binding(&mine, |other| {
            crate::paths::instance_server_profile(other).as_deref() == Some(name)
                && !record_owns_address(&record, other)
        })
    }

    /// The address the instance `other` listens on, judged from its section of
    /// the record `record`: a `Bind` choice resolved over the machine's
    /// interfaces, on the port the section's `Port` (else the profile's) gives,
    /// because the choice IS the address (BL3b, "Bind addresses as a choice,
    /// and a dynamic port"): a section carrying a `Bind` is never judged on the
    /// profile's `Hostname` behind it. A `Bind` the grammar refuses falls back
    /// to the `Hostname` walk, as a section with no `Bind` does. `None` when
    /// the instance names no readable profile: its launch refuses it, and the
    /// check skips it, as it always has.
    fn instance_binding(&self, record: &str, other: &str) -> Option<Binding> {
        if let Some(text) = record_key(record, other, "Bind") {
            if let Ok(bind) = pai_core::bind::parse(&text) {
                let port = instance_cfg(other)?.port_or_default();
                return Some(Binding {
                    port,
                    ips: pai_core::bind::resolve(&bind, &bind_interfaces(&(self.interfaces)())),
                });
            }
        }
        let cfg = instance_cfg(other)?;
        binding(&cfg, &self.resolver).ok()
    }

    /// The address Strata's section `section` holds (S6d1, `ARCHITECTURE.md`, "S6d decisions" 5):
    /// its `Bind` resolved over the machine's interfaces on its `Port`. A section with no valid
    /// `Port` or no `Bind` the grammar accepts binds nothing.
    fn strata_binding(&self, section: &pai_core::ini::Section) -> Option<Binding> {
        let bind = pai_core::bind::parse(section.keys.get("Bind")?).ok()?;
        let port = section_port(section)?;
        Some(Binding {
            port: i32::from(port),
            ips: pai_core::bind::resolve(&bind, &bind_interfaces(&(self.interfaces)())),
        })
    }

    /// FW1: the ports each rule of the firewall opens, from the files as they
    /// stand: those of the web service, of the gateway and of every instance of
    /// either engine that listens on more than the loopback. An error is a file that could not be read: what
    /// it says is not known, so nothing is to be closed for it. A file of Strata's that could not
    /// be read leaves out Strata's rules alone.
    #[cfg(any(windows, test))]
    pub fn open_ports(
        &self,
    ) -> std::io::Result<std::collections::BTreeMap<&'static str, super::firewall::Ports>> {
        use super::firewall::{
            Ports, GATEWAY_RULE, INSTANCES_RULE, STRATA_CUDA_RULE, STRATA_HIP_RULE, WEB_RULE,
        };
        // No file is the default address, the loopback.
        let interfaces = bind_interfaces(&(self.interfaces)());
        let open = |set: Vec<std::net::SocketAddr>| -> Ports {
            let open = set.iter().filter(|addr| !addr.ip().is_loopback());
            open.map(std::net::SocketAddr::port).collect()
        };
        let text = read_record(&pai_core::bff_cfg::config_path())?;
        let web = pai_core::bff_cfg::listen_set_over(&text, &interfaces);
        let text = read_record(&crate::paths::system_config_dir().join("gateway.ini"))?;
        let gateway = pai_core::gateway_cfg::listen_set_over(&text, &interfaces);
        let record = read_record(&self.engine_dir(Engine::LlamaCpp).join(INSTANCES_FILE))?;
        let instances: Ports = pai_core::ini::parse_sections(&record)
            .iter()
            .filter(|s| crate::paths::valid_instance_id(&s.id))
            .filter_map(|s| self.instance_binding(&record, &s.id))
            .filter(|b| b.ips.iter().any(|ip| !ip.is_loopback()))
            .filter_map(|b| u16::try_from(b.port).ok())
            .collect();
        let mut rules = std::collections::BTreeMap::from([
            (WEB_RULE, open(web.unwrap_or_default())),
            (INSTANCES_RULE, instances),
            (GATEWAY_RULE, open(gateway.unwrap_or_default())),
        ]);
        let strata = self.strata_open_ports();
        self.note_strata_unreadable(strata.as_ref().err());
        if let Ok(mut strata) = strata {
            for (rule, backend) in [(STRATA_HIP_RULE, "hip"), (STRATA_CUDA_RULE, "cuda")] {
                rules.insert(rule, strata.remove(backend).unwrap_or_default());
            }
        }
        Ok(rules)
    }

    /// Logs why Strata's rules are left as they are when it begins or changes, and again only
    /// after the files read.
    #[cfg(any(windows, test))]
    fn note_strata_unreadable(&self, why: Option<&String>) {
        let mut noted = self
            .strata_unreadable
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(line) = why.filter(|line| noted.as_ref() != Some(line)) {
            self.action_log.record(line);
        }
        *noted = why.cloned();
    }

    /// FW2: the ports of Strata's instances that listen on more than the loopback, by the installed
    /// backend each one runs. An instance whose backend its launch would refuse opens nothing. An
    /// error is the log's line, which names the file that could not be read.
    #[cfg(any(windows, test))]
    fn strata_open_ports(
        &self,
    ) -> Result<std::collections::BTreeMap<String, super::firewall::Ports>, String> {
        use super::firewall::unreadable;
        let dir = self.engine_dir(Engine::Strata);
        let read = |name: &str| {
            let file = dir.join(name);
            read_record(&file).map_err(|e| unreadable(&file, &e))
        };
        let record = read(INSTANCES_FILE)?;
        let pool = read(INSTANCE_PROFILES_FILE)?;
        let profiles = pai_core::instance_profiles::parse(&pool);
        let backends = crate::paths::strata_install_dir()
            .map(|install| crate::manager::strata_installed_backends(&install))
            .unwrap_or_default();
        let installed: Vec<&str> = backends.iter().map(String::as_str).collect();
        let mut ports = std::collections::BTreeMap::<_, super::firewall::Ports>::new();
        for section in pai_core::ini::parse_sections(&record) {
            if !crate::paths::valid_instance_id(&section.id) {
                continue;
            }
            let beyond = |b: &Binding| b.ips.iter().any(|ip| !ip.is_loopback());
            let Some(port) = self
                .strata_binding(&section)
                .filter(beyond)
                .and_then(|b| u16::try_from(b.port).ok())
            else {
                continue;
            };
            let Some(file) = section
                .keys
                .get(INSTANCE_PROFILE_KEY)
                .and_then(|held| profiles.iter().find(|p| p.id == held.trim()))
                .and_then(|p| server_profile_path(&dir, p.server_profile.as_deref()?.trim()))
            else {
                continue;
            };
            let text = match std::fs::read_to_string(&file) {
                Ok(text) => text,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(unreadable(&file, &e)),
            };
            if let Ok(server) = pai_core::strata_cfg::server_from_ini(&text, &installed) {
                ports.entry(server.backend).or_default().insert(port);
            }
        }
        Ok(ports)
    }

    /// Refuse when the binding `mine` collides with the address of another
    /// instance: the walk every check of an address shares, the save of a
    /// server profile, the switch of an instance to another one, the write of
    /// an instance's address and the create of an instance. `skip`
    /// answers the instances to leave out of the walk, the ones that hold the
    /// address for the reason the check is about: the profile being saved, for
    /// a save, and the instance being switched, for a switch. An instance
    /// whose section names no profile, whose profile builds no path, or whose
    /// profile file cannot be read, is skipped too. The walk is
    /// [`crate::paths::instance_ids`], the ids a section of the record carries
    /// and the manager accepts: a section whose name is no instance id is
    /// never run (`launch::instance_command`'s `InvalidId`), so it holds no
    /// address. The holder is named by [`holder_display`]: its label; else, for
    /// a section carrying a `Bind` (BL3b), `<engine> :<port>` on the port it
    /// binds, never by an id the caller of the web never saw; else the display
    /// name of [`pai_core::ids::instance_display`]. The record is read once for
    /// the whole walk; one that cannot be read refuses the check with the read's
    /// error. Every caller holds the `writing` lock, so the read is
    /// [`Self::read_record_locked`]'s.
    fn check_binding<F>(&self, mine: &Binding, skip: F) -> Result<(), ManagerError>
    where
        F: Fn(&str) -> bool,
    {
        let record = self.read_record_locked()?;
        for other in crate::paths::instance_ids() {
            if skip(&other) {
                continue;
            }
            // The address the instance listens on: its `Bind` choice resolved
            // over the machine's interfaces when its section carries one, else
            // its server profile's with the record's `Hostname` and `Port` over
            // it, the way the launch binds (`ARCHITECTURE.md`, "Instance
            // profiles").
            let Some(theirs) = self.instance_binding(&record, &other) else {
                continue;
            };
            if addresses_collide(mine, &theirs) {
                return Err(ManagerError::AddressInUse(holder_display(
                    &record, &other, &theirs,
                )));
            }
        }
        // S6d1 (`ARCHITECTURE.md`, "S6d decisions" 5): Strata's sections hold their `Bind` on their
        // `Port` too; an id llama.cpp's record holds is llama.cpp's row, so its section holds nothing.
        // The `skip` answers the instance a check is about, out of this walk as out of the other.
        let strata = read_record(&self.engine_dir(Engine::Strata).join(INSTANCES_FILE))
            .map_err(|e| ManagerError::Io(e.kind()))?;
        let llama_ids = crate::paths::instance_ids();
        for section in pai_core::ini::parse_sections(&strata) {
            if skip(&section.id)
                || !crate::paths::valid_instance_id(&section.id)
                || llama_ids.contains(&section.id)
            {
                continue;
            }
            let Some(theirs) = self.strata_binding(&section) else {
                continue;
            };
            if addresses_collide(mine, &theirs) {
                return Err(ManagerError::AddressInUse(holder_display(
                    &strata,
                    &section.id,
                    &theirs,
                )));
            }
        }
        // The web service's address: no `bff.ini` is its default, a file that
        // cannot be read or names no address is an address nobody holds.
        if let Some(addr) = pai_core::bff_cfg::listen() {
            let theirs = Binding {
                port: addr.port() as i32,
                ips: vec![addr.ip()],
            };
            if addresses_collide(mine, &theirs) {
                return Err(ManagerError::AddressInUse(BFF_NAME.to_string()));
            }
        }
        // The gateway's address, from its own file, when its package holds one (GW2b2).
        if let Some(addr) = pai_core::gateway_cfg::listen() {
            let theirs = Binding {
                port: addr.port() as i32,
                ips: vec![addr.ip()],
            };
            if addresses_collide(mine, &theirs) {
                return Err(ManagerError::AddressInUse(GATEWAY_NAME.to_string()));
            }
        }
        Ok(())
    }
}

/// The name the clash checks give the instance `other` of the record `record`
/// when it holds the address `theirs` binds: its `Label` when set; else, for a
/// section carrying a `Bind` (BL3b), `<engine> :<port>` with the engine the
/// section's `Engine` names (`llama.cpp` when it names none) and the port the
/// section binds, the port of `theirs` (the section's own `Port` when it carries
/// one, else its profile's); else the display name of
/// [`pai_core::ids::instance_display`], a section with no `Bind` and no `Port`
/// being named by its id, as it always has.
fn holder_display(record: &str, other: &str, theirs: &Binding) -> String {
    if let Some(label) = record_key(record, other, "Label") {
        return label;
    }
    if record_key(record, other, "Bind").is_some() {
        return format!("{} :{}", engine_of(record, other), theirs.port);
    }
    pai_core::ids::instance_display(record, other)
}

/// How deep [`walk_models_dir`] descends below the models folder: a file in
/// the folder itself is at depth 0, one under six folders is at depth 6 and is
/// the deepest listed. The layout the picker reads is one category folder with
/// a tree of the download tool's under it.
const MODELS_WALK_MAX_DEPTH: usize = 6;

/// How many rows [`walk_models_dir`] lists before it stops and says so
/// (`truncated`): a folder of a model farm is no page of ten thousand rows.
const MODELS_WALK_MAX_FILES: usize = 5000;

/// How many entries [`walk_models_dir`] visits before it stops and says so
/// (`truncated`), counting every entry it looks at and not only the rows it
/// keeps: the service's account reads the tree, so a bound on the rows alone
/// leaves a huge tree of sidecars read in full on every request. A test lowers
/// it through [`Manager::with_walk_max_entries`].
const MODELS_WALK_MAX_ENTRIES: usize = 50_000;

/// The shard facts a `.gguf` name carries: the number of shards it declares (1
/// for a file whose name is no shard) and whether the file is the FIRST shard
/// (a single file is its own first). Both are read out of the name with no
/// shard opened, the way [`MAX_MODEL_SHARDS`] judges a shard set.
fn shards_of(name: &str) -> (u64, bool) {
    use pai_core::gguf_shape::split_shard_suffix;
    let one = || (1, true);
    // The extension is the shard suffix's own, matched any case as the scan
    // matches it, so a `.Gguf` shard is judged like a `.gguf` one.
    let Some(cut) = name.len().checked_sub(5) else {
        return one();
    };
    if !name.is_char_boundary(cut) || !name[cut..].eq_ignore_ascii_case(".gguf") {
        return one();
    }
    let stem = &name[..cut];
    // `split_shard_suffix` has read the index as five digits and the total as
    // five digits, so the total needs no second check.
    let Some((_, index)) = split_shard_suffix(stem) else {
        return one();
    };
    let Some((_, total)) = stem.rsplit_once("-of-") else {
        return one();
    };
    (total.parse().unwrap_or(1).max(1), index == "00001")
}

/// The `category` of a model file: the first subfolder of `path` under `dir`
/// (the GUI's `model_scan::Category::subdir` layout: `models`, `mmprojs`,
/// `mtps`, `dflashs`), `None` for a file that sits in `dir` itself.
fn models_category(dir: &std::path::Path, path: &std::path::Path) -> Option<String> {
    use std::path::Component;
    let mut parts = path.strip_prefix(dir).ok()?.components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(name)), Some(_)) => Some(name.to_string_lossy().into_owned()),
        _ => None,
    }
}

/// Every `.gguf` file under `dir`, as the picker's rows: a split model once,
/// as its first shard with the shard count its name declares, each row's
/// `category` the first subfolder under `dir`. Symlinked folders are not
/// followed (a linked folder is another folder's files, and the models folder
/// is the only one the caller has a right to), a folder whose name begins with
/// `.` is skipped (a download tool's staging area is no model), the descent
/// stops at [`MODELS_WALK_MAX_DEPTH`] folders, the entries visited at
/// `max_entries` (every entry the walk looks at, folders and files it keeps no
/// row of included, the bound's reason at [`MODELS_WALK_MAX_ENTRIES`]) and the
/// rows at [`MODELS_WALK_MAX_FILES`], `truncated` saying the last two. A folder
/// that is missing, is not a folder, or cannot be opened answers no rows and
/// the keyed `models-dir-unreadable` naming it; a folder below it that cannot
/// be opened is skipped, its files simply absent.
fn walk_models_dir(dir: &std::path::Path, max_entries: usize) -> pai_core::client::ModelFilesReply {
    let text = dir.to_string_lossy().into_owned();
    let mut out = pai_core::client::ModelFilesReply {
        dir: text.clone(),
        files: Vec::new(),
        truncated: false,
        error: None,
    };
    if !std::fs::metadata(dir).is_ok_and(|m| m.is_dir()) {
        out.error = Some(pai_core::client::Reason {
            key: "models-dir-unreadable".into(),
            args: vec![text],
        });
        return out;
    }
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    let mut visited = 0usize;
    while let Some((folder, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            // The bound counts the entries visited, so a tree the walk keeps no
            // row of spends it too: the reading is the service's own account.
            if visited == max_entries {
                out.truncated = true;
                return out;
            }
            visited += 1;
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if file_type.is_dir() {
                if depth == MODELS_WALK_MAX_DEPTH || name.starts_with('.') {
                    continue;
                }
                stack.push((entry.path(), depth + 1));
                continue;
            }
            // A symlink, a fifo or a device is no model file, and a file of
            // another extension is no model file, whatever its folder.
            if !file_type.is_file() || !name.to_lowercase().ends_with(".gguf") {
                continue;
            }
            // A split model is the first shard's row, so the row is the same
            // whichever shard the folder hands over first, and a set missing
            // its first shard, which no loader opens, is listed nowhere.
            let (shards, first) = shards_of(&name);
            if !first {
                continue;
            }
            if out.files.len() == MODELS_WALK_MAX_FILES {
                out.truncated = true;
                return out;
            }
            let path = entry.path();
            out.files.push(pai_core::client::ModelFileRow {
                path: path.to_string_lossy().into_owned(),
                size: entry.metadata().map(|m| m.len()).unwrap_or(0),
                shards,
                category: models_category(dir, &path),
            });
        }
    }
    out
}

use pai_core::bff_cfg::SERVICE_NAME as BFF_NAME;
use pai_core::gateway_cfg::SERVICE_NAME as GATEWAY_NAME;

/// A framework file's text for `NodeSettings`: `None` when there is no file, the
/// text otherwise; a file that cannot be read is `Some(Err)` so its rows say so.
type SettingFile = Option<Result<String, ()>>;

/// Reads `path` as a [`SettingFile`].
fn read_setting_file(path: &std::path::Path) -> SettingFile {
    match std::fs::read_to_string(path) {
        Ok(text) => Some(Ok(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => Some(Err(())),
    }
}

fn unreadable_reason(file: &str) -> pai_core::client::Reason {
    pai_core::client::Reason {
        key: "node-file-unreadable".into(),
        args: vec![file.to_string()],
    }
}

/// The value of `key` in `[section]` as the file writes it, the first line.
fn listen_line(text: &str, section: &str) -> Option<String> {
    pai_core::ini::parse_sections(text.strip_prefix('\u{feff}').unwrap_or(text))
        .into_iter()
        .filter(|s| s.id.eq_ignore_ascii_case(section))
        .find_map(|s| s.keys.get("Listen").cloned())
}

/// The revision of a component file's listen setting (BL2b D3): the SHA-256,
/// lowercase hex, of the section's `Bind`, `Port` and `Listen` lines and
/// nothing else, in that order, as `key=value` lines. A line outside the three
/// (a comment, another key) moves no revision; one of the three does.
fn listen_revision(text: &str, section: &str) -> String {
    let mut lines = String::new();
    for key in ["Bind", "Port", "Listen"] {
        if let Some(value) = record_key(text, section, key) {
            lines.push_str(key);
            lines.push('=');
            lines.push_str(&value);
            lines.push('\n');
        }
    }
    Sha256::digest(lines.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Whether a listen save's `expected` is current for the file `text` (BL2b
/// D3): the revision [`Manager::setting_revision`] answers
/// ([`listen_revision`]), or the file's whole text (the older form a caller
/// that read the file itself sends), or, while the file holds no `Bind`, the
/// section's own `Listen` line (the NS4 form). Anything else is stale.
fn listen_expected_current(text: &str, section: &str, current: &str, expected: &str) -> bool {
    expected == listen_revision(text, section)
        || expected == text
        || (record_key(text, section, "Bind").is_none() && expected == current)
}

/// The machine's interfaces as the judgement's list (BL2): every interface of
/// the read, the down ones included (a down interface still holds its name: a
/// choice naming it is refused `bind-no-address`, not `bind-interface-unknown`).
pub(super) fn bind_interfaces(raw: &[pai_core::bind::Raw]) -> Vec<pai_core::bind::Interface> {
    raw.iter()
        .map(|iface| pai_core::bind::Interface {
            name: iface.name.clone(),
            addrs: iface.addrs.clone(),
        })
        .collect()
}

/// The single IP a `Hostname` line holds (BL3): a literal, the IPv6 wildcard
/// in brackets (`[::]`, the way the record spells it) included. A list of
/// hosts, a name, or anything else is `None`: no single address to convert.
fn host_ip(host: &str) -> Option<IpAddr> {
    let host = host.trim();
    match host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        Some(inner) => inner.parse().ok(),
        None => host.parse().ok(),
    }
}

/// The row of instance `section` of `record` on `port`, every field the list reads from the
/// record and the section alone (BL5u, BL4, IP4b). The engine's own reads (the server profile,
/// its tags, the apply state) are set by the caller: a row takes them from `..` of this one.
fn instance_row(
    section: &pai_core::ini::Section,
    record: &str,
    interfaces: &[pai_core::bind::Interface],
    engine: &str,
    port: u16,
) -> pai_core::client::InstanceInfo {
    use pai_core::client::InstanceInfo;
    let list = |value: Option<&String>| {
        value
            .map(|v| {
                v.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default()
    };
    InstanceInfo {
        // BL5u: the urls the section's choice (or its earlier
        // `Hostname` literal) gives on the row's port.
        urls: instance_urls(section, port, interfaces),
        // The section's bind choice, canonical, `""` when the
        // section names none or names one the grammar refuses.
        bind: section
            .keys
            .get("Bind")
            .and_then(|v| pai_core::bind::parse(v).ok())
            .map(|bind| pai_core::bind::canonical(&bind))
            .unwrap_or_default(),
        // The section's dynamic port flag: its `DynamicPort` when
        // it reads true, false otherwise.
        dynamic_port: section
            .keys
            .get("DynamicPort")
            .and_then(|v| pai_core::ini::parse_bool(v))
            .unwrap_or(false),
        id: section.id.clone(),
        engine: engine.to_string(),
        server_profile: None,
        port,
        profile_tags: Vec::new(),
        instance_tags: list(section.keys.get("Tags")),
        // No `Label` key, or a blank one, is no label: the UI
        // falls back to the engine and the port of this row.
        label: section
            .keys
            .get("Label")
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty()),
        // A row with no apply of its own (Strata's, S6d1) is converged and has no drift.
        converged: true,
        reason: None,
        pending_restart: false,
        // The two fields appended to the row (IP4b): the instance
        // profile the section names, and the host its section sets.
        // A section with neither, as a migration of an older record
        // leaves them, answers none.
        instance_profile: instance_profile_of(record, &section.id),
        hostname: section
            .keys
            .get("Hostname")
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty()),
        display: pai_core::ids::instance_display(record, &section.id),
        group: record_key(record, &section.id, "ExclusiveGroup"),
        gateway_start: Some(
            record_key(record, &section.id, "GatewayStart").as_deref() == Some("true"),
        ),
        // Set by the caller from the switcher's copy.
        switching: None,
    }
}

/// The `Port` of a record section as a port number: `None` when the key is missing or out of
/// range (S6d1: a Strata section with no valid port binds nothing and lists port 0).
fn section_port(section: &pai_core::ini::Section) -> Option<u16> {
    section
        .keys
        .get("Port")
        .and_then(|s| s.trim().parse::<i32>().ok())
        .filter(|port| (1..=65535).contains(port))
        .and_then(|port| u16::try_from(port).ok())
}

/// The `[Server] Tags` of the server profile `profile` of Strata's folder (S6d1: a Strata row's
/// profile tags, read as `strata_server_rows` reads them). Empty when the name is none, builds no
/// path or its file cannot be read.
fn strata_profile_tags(dirs: EngineDirs<'_>, profile: Option<&str>) -> Vec<String> {
    let Some(name) = profile else {
        return Vec::new();
    };
    server_profile_path(&dirs(Engine::Strata), name)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| crate::server_cfg::from_text(&text).tags)
        .unwrap_or_default()
}

/// The urls an instance row gives (BL5u, brief 66 section 0 P2): the section's
/// `Bind` over today's interfaces on the row's port, or, holding none, the url
/// of its earlier `Hostname` literal: a wildcard (`::` or `0.0.0.0`) reads as
/// the choice `all`, another address its own url, the IPv6 one in brackets. A
/// section with no address gives no url, and neither does a row on port 0, its
/// server profile missing (a row the web UI shows as "no port").
fn instance_urls(
    section: &pai_core::ini::Section,
    port: u16,
    interfaces: &[pai_core::bind::Interface],
) -> Vec<String> {
    if port == 0 {
        return Vec::new();
    }
    if let Some(bind) = section
        .keys
        .get("Bind")
        .and_then(|bind| pai_core::bind::parse(bind).ok())
    {
        return pai_core::bind::urls(&bind, port, interfaces);
    }
    let Some(ip) = section.keys.get("Hostname").and_then(|host| host_ip(host)) else {
        return Vec::new();
    };
    if ip.is_unspecified() {
        return pai_core::bind::urls(&pai_core::bind::Bind::All, port, interfaces);
    }
    vec![pai_core::bind::url(ip, port)]
}

/// The bind form of a component's file (BL2): `Listen` removed, `Bind` and
/// `Port` set to the choice and its port, every other line kept; a file with no
/// section gets the section appended, as [`pai_core::node_settings::apply`]
/// does.
fn bind_form(text: &str, section: &str, bind: &pai_core::bind::Bind, port: u16) -> String {
    let mut out = pai_core::ini::text::remove_key(text, section, "Listen");
    if pai_core::ini::text::section_text(&out, section).is_none() {
        let eol = if out.is_empty() {
            "\n"
        } else {
            pai_core::ini::detect_eol(&out)
        };
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(eol);
        }
        out.push_str(eol);
        out.push_str(&format!(
            "[{section}]{eol}Bind = {bind}{eol}Port = {port}{eol}",
            bind = pai_core::bind::canonical(bind)
        ));
        return out;
    }
    out = pai_core::ini::text::set_key(&out, section, "Bind", &pai_core::bind::canonical(bind));
    pai_core::ini::text::set_key(&out, section, "Port", &port.to_string())
}

/// The one `gateway` setting's value as [`parse_gateway_value`] read it
/// (GQ2b, GQ7b): the address as a pair, the five figures, the keepalive
/// switch and its three figures and the switching figures, each member in one of three states: absent
/// (the file's line stays), `null` (the line goes) or a value. `address` is
/// `Some(Some(..))` when the value sets the pair, `Some(None)` when both
/// members are `null` (the pair's removal) and `None` when neither is in the
/// value.
struct GatewayValue {
    address: Option<Option<(String, u64)>>,
    in_flight: Option<Option<i64>>,
    queue_length: Option<Option<i64>>,
    queue_wait: Option<Option<i64>>,
    body_size: Option<Option<i64>>,
    affinity_ttl: Option<Option<i64>>,
    keepalive: Option<Option<bool>>,
    keepalive_idle: Option<Option<i64>>,
    keepalive_interval: Option<Option<i64>>,
    keepalive_count: Option<Option<i64>>,
    /// In the order of [`pai_core::gateway_cfg::SWITCH_KEYS`].
    switch: [Option<Option<i64>>; 9],
}

/// One figure of a [`GatewayValue`] beside the judge of its bounds
/// ([`pai_core::gateway_cfg::judge_in_flight`] and its twins, GQ2a): the
/// figure's member in its three states, and the judge the `gateway` save runs
/// against it.
type FigureEntry = (Option<Option<i64>>, fn(i64) -> Result<u32, &'static str>);

/// The `gateway` save's value read (GQ2b, GW5c, GQ7b): a JSON object of
/// `bind`, `port`, `inFlight`, `queueLength`, `queueWait`, `bodySize`,
/// `affinityTtl`, `keepalive`, `keepaliveIdle`, `keepaliveInterval`,
/// `keepaliveCount` and the switching members
/// ([`pai_core::gateway_cfg::SWITCH_KEYS`]), every member optional and no
/// other member: `bind` and
/// `port` together or not at all (a string `bind` and a whole `port` set
/// them, both `null` remove them), each figure a whole number setting its
/// line or `null` removing it, the switch a JSON boolean setting its line
/// (`true` or `false`) or `null` removing it. A non-object, a member outside
/// them, `bind` without its `port` or the other way round, a figure that is
/// no whole number, a keepalive that is no boolean and no field at all are
/// `gateway-setting-invalid`, nothing written; a figure inside i64 but past
/// its bounds is judged by the save, not here.
fn parse_gateway_value(value: &str) -> Result<GatewayValue, ManagerError> {
    let invalid = || one_value_refusal("gateway-setting-invalid", value);
    let parsed: serde_json::Value = serde_json::from_str(value).map_err(|_| invalid())?;
    let members = parsed.as_object().ok_or_else(invalid)?;
    let figure = |member: &serde_json::Value| -> Result<Option<i64>, ManagerError> {
        match member {
            serde_json::Value::Null => Ok(None),
            other => other.as_i64().map(Some).ok_or_else(invalid),
        }
    };
    // The switch (GQ7b): the JSON boolean, judged as the file's own
    // `Keepalive` line is ([`pai_core::gateway_cfg::judge_keepalive`]); a
    // JSON boolean is exactly `true` or `false`, the two words the judge
    // takes, so the judge only ever accepts it.
    let flag = |member: &serde_json::Value| -> Result<Option<bool>, ManagerError> {
        match member {
            serde_json::Value::Null => Ok(None),
            other => {
                let held = other.as_bool().ok_or_else(invalid)?;
                let word = held.to_string();
                pai_core::gateway_cfg::judge_keepalive(&word)
                    .map_err(|key| one_value_refusal(key, &word))?;
                Ok(Some(held))
            }
        }
    };
    let mut out = GatewayValue {
        address: None,
        in_flight: None,
        queue_length: None,
        queue_wait: None,
        body_size: None,
        affinity_ttl: None,
        keepalive: None,
        keepalive_idle: None,
        keepalive_interval: None,
        keepalive_count: None,
        switch: [None; 9],
    };
    let mut fields = 0;
    for (name, member) in members {
        fields += 1;
        match name.as_str() {
            "bind" | "port" => {}
            "inFlight" => out.in_flight = Some(figure(member)?),
            "queueLength" => out.queue_length = Some(figure(member)?),
            "queueWait" => out.queue_wait = Some(figure(member)?),
            "bodySize" => out.body_size = Some(figure(member)?),
            "affinityTtl" => out.affinity_ttl = Some(figure(member)?),
            "keepalive" => out.keepalive = Some(flag(member)?),
            "keepaliveIdle" => out.keepalive_idle = Some(figure(member)?),
            "keepaliveInterval" => out.keepalive_interval = Some(figure(member)?),
            "keepaliveCount" => out.keepalive_count = Some(figure(member)?),
            other => {
                let index = pai_core::gateway_cfg::SWITCH_KEYS
                    .iter()
                    .position(|switch| switch.member == other)
                    .ok_or_else(invalid)?;
                out.switch[index] = Some(figure(member)?);
            }
        }
    }
    // `bind` and `port` come together or not at all: the address is one
    // choice, as BL2 judges it.
    match (members.get("bind"), members.get("port")) {
        (None, None) => {}
        (Some(bind), Some(port)) if bind.is_null() && port.is_null() => {
            out.address = Some(None);
        }
        (Some(bind), Some(port)) => {
            let (Some(bind), Some(port)) = (bind.as_str(), port.as_u64()) else {
                return Err(invalid());
            };
            out.address = Some(Some((bind.to_string(), port)));
        }
        _ => return Err(invalid()),
    }
    if fields == 0 {
        return Err(invalid());
    }
    Ok(out)
}

/// Whether the file already holds the choice `bind` on `port` (GQ2b): its
/// `Bind` parses to the same choice and its `Port` is the same port. The
/// file's own choice judges nothing and is not probed, as the literal form's
/// own line is ([`Manager::set_gateway_listen`]).
fn file_holds_choice(text: &str, bind: &str, port: u64) -> bool {
    let held = record_key(text, "Gateway", "Bind")
        .and_then(|value| pai_core::bind::parse(&value).ok())
        .zip(record_key(text, "Gateway", "Port").and_then(|value| value.parse::<u64>().ok()));
    match (held, pai_core::bind::parse(bind).ok()) {
        (Some((held_bind, held_port)), Some(bind)) => held_bind == bind && held_port == port,
        _ => false,
    }
}

/// The row of a component's `Listen`: the file's line, the address its reader
/// uses (the default when the file is silent or absent) and the reason when the
/// file's value or the file itself is refused, plus the choice fields of BL5s
/// ([`listen_choice`]) over the machine's interfaces `interfaces`.
fn listen_row(
    name: &str,
    section: &str,
    file: &str,
    text: &SettingFile,
    parse: impl Fn(&str) -> Result<std::net::SocketAddr, ()>,
    default: std::net::SocketAddr,
    interfaces: &[pai_core::bind::Interface],
) -> pai_core::client::NodeSettingRow {
    use pai_core::client::NodeSettingRow;
    let row = |value, effective: Option<std::net::SocketAddr>, reason| NodeSettingRow {
        name: name.into(),
        value,
        effective: effective.map(|a| a.to_string()),
        reason,
        bind: None,
        port: None,
        legacy: None,
        revision: None,
        urls: Vec::new(),
    };
    match text {
        None => row(None, Some(default), None),
        Some(Err(())) => row(None, None, Some(unreadable_reason(file))),
        Some(Ok(text)) => {
            let value = listen_line(text, section);
            let base = match (parse(text), &value) {
                (Ok(addr), _) => row(value, Some(addr), None),
                (Err(()), Some(v)) if v.parse::<std::net::SocketAddr>().is_err() => row(
                    value.clone(),
                    None,
                    Some(pai_core::client::Reason {
                        key: "node-listen-invalid".into(),
                        args: vec![v.clone()],
                    }),
                ),
                (Err(()), _) => row(None, None, Some(unreadable_reason(file))),
            };
            let (bind, port, legacy, revision, urls) = listen_choice(text, section, interfaces);
            NodeSettingRow {
                bind,
                port,
                legacy,
                revision,
                urls,
                ..base
            }
        }
    }
}

/// NK2: the `open` word of the gateway unit (ARCHITECTURE.md "No key, no
/// header", point 3): `"no"` when the node is not keyless (a key exists, or
/// the record does not parse), `"loopback"` when it is keyless and every
/// address the gateway would open is a loopback one, `"network"` otherwise.
/// Unknown errs toward the warning: a file that cannot be read or does not
/// parse, a choice that resolves to no address, and any non-loopback address
/// answer `"network"`. The keyless rule is the answer's own
/// ([`Manager::gateway_keys`]); the addresses are the ones the gateway opens
/// ([`pai_core::gateway_cfg::listen_set_over`]), not the single-socket
/// reading the rows show.
fn gateway_open(
    keyless: bool,
    gateway_file: &SettingFile,
    interfaces: &[pai_core::bind::Interface],
) -> &'static str {
    if !keyless {
        return "no";
    }
    let text = match gateway_file {
        Some(Ok(text)) => text.as_str(),
        _ => return "network",
    };
    match pai_core::gateway_cfg::listen_set_over(text, interfaces) {
        Ok(addresses)
            if !addresses.is_empty() && addresses.iter().all(|a| a.ip().is_loopback()) =>
        {
            "loopback"
        }
        _ => "network",
    }
}

/// The choice fields of a listen row (BL5s): the canonical `bind` text, the
/// `port`, the earlier `Listen` literal as `legacy`, the section's `revision`
/// and the urls the choice gives. Named: the bare tuple trips
/// clippy::type_complexity.
type ListenChoice = (
    Option<String>,
    Option<u16>,
    Option<String>,
    Option<String>,
    Vec<String>,
);

/// The choice fields of a component's listen row (BL5s, ARCHITECTURE.md "(3)":
/// the `NodeSettings()` rows gain `bind`, `port`, `legacy`, `revision` and
/// `urls`): the file's `Bind` as its canonical text (when it parses), its
/// `Port` and, holding none, the `Listen` literal's port, the `Listen` literal
/// as `legacy` while the file holds no `Bind`, the section's revision when the
/// file holds a listen setting and `None` when it holds none (a file that holds
/// no listen setting carries no choice to send back), and the urls the choice
/// gives over `interfaces` (empty when the file holds no `Bind` or no port).
fn listen_choice(
    text: &str,
    section: &str,
    interfaces: &[pai_core::bind::Interface],
) -> ListenChoice {
    let bind_text = record_key(text, section, "Bind");
    let port_text = record_key(text, section, "Port");
    let listen_text = record_key(text, section, "Listen");
    let choice = bind_text
        .as_deref()
        .and_then(|bind| pai_core::bind::parse(bind).ok());
    let bind = choice.as_ref().map(pai_core::bind::canonical);
    let port = port_text
        .as_deref()
        .and_then(|port| port.parse().ok())
        .or_else(|| {
            listen_text
                .as_deref()
                .and_then(|listen| listen.parse::<std::net::SocketAddr>().ok())
                .map(|addr| addr.port())
        });
    let has_listen = listen_text.is_some();
    let legacy = if bind_text.is_none() {
        listen_text
    } else {
        None
    };
    let revision = (bind_text.is_some() || port_text.is_some() || has_listen)
        .then(|| listen_revision(text, section));
    let urls = match (&choice, port) {
        (Some(choice), Some(port)) => pai_core::bind::urls(choice, port, interfaces),
        _ => Vec::new(),
    };
    (bind, port, legacy, revision, urls)
}

/// The `[Bff] SessionIdle` line of a `bff.ini` text as written.
fn session_idle_line(text: &str) -> Option<String> {
    pai_core::ini::parse_sections(text.strip_prefix('\u{feff}').unwrap_or(text))
        .into_iter()
        .filter(|s| s.id.eq_ignore_ascii_case("Bff"))
        .find_map(|s| s.keys.get("SessionIdle").cloned())
}

/// The row of `bff.ini`'s `SessionIdle`: the line, the minutes in use and why
/// a refused line is not.
fn session_idle_row(file: &SettingFile) -> pai_core::client::NodeSettingRow {
    use pai_core::bff_cfg::{SESSION_IDLE, SESSION_IDLE_MAX, SESSION_IDLE_MIN};
    let text = match file {
        None => Ok(""),
        Some(Ok(text)) => Ok(text.as_str()),
        Some(Err(())) => Err(unreadable_reason("bff.ini")),
    };
    let (value, effective, reason) = match text {
        Err(reason) => (None, None, Some(reason)),
        Ok(text) => {
            let (minutes, reason) = match pai_core::bff_cfg::session_idle(text) {
                Ok(minutes) => (minutes, None),
                Err(given) => (
                    SESSION_IDLE,
                    Some(pai_core::client::Reason {
                        key: "session-idle-invalid".into(),
                        args: vec![
                            given,
                            SESSION_IDLE_MIN.to_string(),
                            SESSION_IDLE_MAX.to_string(),
                        ],
                    }),
                ),
            };
            (session_idle_line(text), Some(minutes.to_string()), reason)
        }
    };
    pai_core::client::NodeSettingRow {
        name: pai_core::node_settings::Setting::WebSessionIdle
            .name()
            .into(),
        value,
        effective,
        reason,
        bind: None,
        port: None,
        legacy: None,
        revision: None,
        urls: Vec::new(),
    }
}

/// The rows of `manager.ini`'s `EnginePorts` and `ModelsDir`.
fn node_rows(text: &SettingFile) -> [pai_core::client::NodeSettingRow; 2] {
    use pai_core::client::{NodeSettingRow, Reason};
    let (ports, dir) = ("node.engine-ports", "node.models-dir");
    let text = match text {
        None => Some(""),
        Some(Ok(text)) => Some(text.as_str()),
        Some(Err(())) => None,
    };
    let Some(text) = text else {
        let unreadable = |name: &str| NodeSettingRow {
            name: name.into(),
            value: None,
            effective: None,
            reason: Some(unreadable_reason("manager.ini")),
            bind: None,
            port: None,
            legacy: None,
            revision: None,
            urls: Vec::new(),
        };
        return [unreadable(ports), unreadable(dir)];
    };
    let line = |key| pai_core::node_config::node_key(text, key).map(str::to_string);
    let ports_row = match pai_core::node_config::engine_ports(text) {
        Ok(range) => NodeSettingRow {
            name: ports.into(),
            value: line("EnginePorts"),
            effective: Some(format!("{}-{}", range.start(), range.end())),
            reason: None,
            bind: None,
            port: None,
            legacy: None,
            revision: None,
            urls: Vec::new(),
        },
        Err(refusal) => NodeSettingRow {
            name: ports.into(),
            value: line("EnginePorts"),
            effective: None,
            reason: Some(Reason {
                key: refusal.key.into(),
                args: refusal.values,
            }),
            bind: None,
            port: None,
            legacy: None,
            revision: None,
            urls: Vec::new(),
        },
    };
    let resolved = pai_core::node_config::parse_models_dir(text);
    let dir_row = NodeSettingRow {
        name: dir.into(),
        value: line("ModelsDir"),
        effective: Some(resolved.dir.display().to_string()),
        reason: resolved.reason.map(|r| Reason {
            key: r.key.into(),
            args: vec![r.value],
        }),
        bind: None,
        port: None,
        legacy: None,
        revision: None,
        urls: Vec::new(),
    };
    [ports_row, dir_row]
}

/// The `[Node] ModelsDir` setting of `manager.ini`, read and parsed (F1/F2):
/// `None` when the file or the key is absent. Shared by the listing's folder
/// and the plain `ModelsDir` read, which differ only in the notice.
fn node_models_dir() -> Option<pai_core::node_config::NodeModelsDir> {
    std::fs::read_to_string(crate::paths::manager_ini())
        .ok()
        .and_then(|text| pai_core::node_config::models_dir_setting(&text))
}

/// The file of the server profile the instance `id` names:
/// `server@<profile>.ini`, `None` when the section names no profile.
/// Read from the record and the instance profile pool of the config folder `dir`.
pub(super) fn profile_file_in(dir: &std::path::Path, id: &str) -> Option<std::path::PathBuf> {
    server_profile_path(dir, &crate::paths::instance_server_profile_in(dir, id)?)
}

/// The address keys of section `id` of the record `text` (S6d2): its `Bind`, `Port` and
/// `Hostname`. Two records that differ in these moved the instance's address.
fn address_keys(text: &str, id: &str) -> [Option<String>; 3] {
    ["Bind", "Port", "Hostname"].map(|key| record_key(text, id, key))
}

/// The server config of the instance `id`, as its launch reads it: the text of
/// the server profile its instance profile names, with the `Hostname` and
/// `Port` of its section of the record over it (`ARCHITECTURE.md`, "Instance
/// profiles", where the model data model moved the address: the same
/// `launch::with_record_address` the launch reads). `None` when the
/// instance names no profile, names one that builds no path, or that file
/// cannot be read.
pub(super) fn instance_cfg(id: &str) -> Option<ServerConfig> {
    instance_cfg_in(&crate::paths::engine_config_dir(), id)
}

/// [`instance_cfg`] over the config folder `dir`.
fn instance_cfg_in(dir: &std::path::Path, id: &str) -> Option<ServerConfig> {
    let cfg =
        crate::server_cfg::from_text(&std::fs::read_to_string(profile_file_in(dir, id)?).ok()?);
    Some(crate::launch::with_record_address_in(cfg, dir, id))
}

/// The server config the instance `instance` would launch with once it runs
/// the instance profile `profile`: the text of the server profile the pool
/// text `pool` names for it, with the `Hostname` and `Port` of the instance's
/// record section over it, [`instance_cfg`]'s own composition with the new
/// profile's file in place of the current one's. `None` when the profile names
/// no server profile, one that builds no path, or that file cannot be read: an
/// address to judge nothing with, the way [`Manager::check_binding`] skips such
/// an instance.
fn switch_cfg(pool: &str, instance: &str, profile: &str) -> Option<ServerConfig> {
    let server = pai_core::instance_profiles::parse(pool)
        .into_iter()
        .find(|row| row.id == profile)
        .and_then(|row| row.server_profile)
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())?;
    let cfg = crate::server_cfg::from_text(
        &std::fs::read_to_string(crate::paths::instance_ini(&server)?).ok()?,
    );
    Some(crate::launch::with_record_address(cfg, instance))
}

/// The `[Server] Devices` of the server profile instance `id` names, as the
/// memory check measures the instance's cards: `""` when the section names no
/// profile, names one the engine has no file for, or that file cannot be read:
/// every card of the node, the measure of a profile that carries no `Devices`.
fn instance_devices(dir: &std::path::Path, id: &str) -> String {
    // A profile that cannot be read reads as every card, like a missing one.
    profile_file_in(dir, id)
        .and_then(|file| std::fs::read_to_string(file).ok())
        .map(|contents| crate::server_cfg::from_text(&contents).devices)
        .unwrap_or_default()
        .unwrap_or_default()
}

/// Whether any instance runs the server profile `name`: the profiles the
/// sections name are what binds an address and what caps a render.
fn profile_in_use(name: &str) -> bool {
    profile_holder(name).is_some()
}

/// The instance running the server profile `name`, when one does: the first
/// section of `instances.ini` that names it.
fn profile_holder(name: &str) -> Option<String> {
    crate::paths::instance_ids()
        .into_iter()
        .find(|id| crate::paths::instance_server_profile(id).as_deref() == Some(name))
}

/// `model-tags.ini` of `engine` as it stands, empty when there is none.
fn read_model_tags(dirs: EngineDirs<'_>, engine: Engine) -> Result<String, ManagerError> {
    read_record(&tags_file_in(dirs, engine)).map_err(|e| ManagerError::Io(e.kind()))
}

/// The text of the record file `path`: `instances.ini`, read whole so a write
/// of it keeps every other byte. A file that is not there reads as empty:
/// llama.cpp's MSI copies it at install, and an install that has not is a tree
/// with no instance.
pub(super) fn read_record(path: &std::path::Path) -> std::io::Result<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    }
}

/// Adds the section of the new instance to the record `path`, over the record
/// text `existing` that is there: the header, its instance profile and the
/// `Port` `port` it listens on, then the `extras` keys of the create's own
/// verbs (UL1b: `Engine`, `Hostname`, `Label`), appended after every byte, so
/// the notes of the other sections and the file's own spacing are untouched.
/// A record whose last line has no ending gets a line ending of the file's own
/// style first, so the section it ends with keeps the keys it names and the
/// new header starts a line of its own. A record the install never copied is
/// created by this. The section names no server profile and no `Hostname`
/// the create did not name: the instance profile is one step above the server
/// profile (IP4b), and the address comes from the `Port` alone.
fn append_record(
    path: &std::path::Path,
    existing: &str,
    id: &str,
    instance_profile: &str,
    port: u16,
    extras: &[(&str, String)],
) -> std::io::Result<()> {
    // The file's own line ending, so a CRLF file gets CRLF records; a new
    // (empty) file gets LF.
    let eol = if existing.is_empty() {
        "\n"
    } else {
        pai_core::ini::detect_eol(existing)
    };
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        // A record created here gets 0644 whole (the umask can narrow `open`'s mode), since the
        // observer's user reads it; an existing record keeps the mode an admin gave it.
        let created = !path.exists();
        options.mode(0o644);
        let mut record = options.open(path)?;
        if created {
            record.set_permissions(std::fs::Permissions::from_mode(0o644))?;
        }
        write_record_lines(
            &mut record,
            existing,
            eol,
            id,
            instance_profile,
            port,
            extras,
        )
    }
    #[cfg(not(unix))]
    {
        let mut record = options.open(path)?;
        write_record_lines(
            &mut record,
            existing,
            eol,
            id,
            instance_profile,
            port,
            extras,
        )
    }
}

/// Writes the section [`append_record`] adds to the open record `record`.
fn write_record_lines(
    record: &mut std::fs::File,
    existing: &str,
    eol: &str,
    id: &str,
    instance_profile: &str,
    port: u16,
    extras: &[(&str, String)],
) -> std::io::Result<()> {
    use std::io::Write;
    if !existing.is_empty() && !existing.ends_with('\n') {
        record.write_all(eol.as_bytes())?;
    }
    record.write_all(
        format!("[{id}]{eol}{INSTANCE_PROFILE_KEY} = {instance_profile}{eol}Port = {port}{eol}")
            .as_bytes(),
    )?;
    for (key, value) in extras {
        record.write_all(format!("{key} = {value}{eol}").as_bytes())?;
    }
    Ok(())
}

/// The port [`create_instance`](Manager::create_instance) gives a new instance:
/// the first port of `range` (the engines' range, `[Node] EnginePorts`) the
/// node holds nothing on. The ports the node holds are read from the record text `record` itself: every section's
/// `Port` key, and beside it the address of every instance the record names
/// with an id the manager accepts ([`crate::paths::instance_ids`]), read as its
/// launch reads it ([`instance_cfg`]: the server profile's, with the record's
/// `Hostname` and `Port` over it), so an instance whose section names no `Port`
/// holds its server profile's port, and the web service's own `Listen` port
/// ([`pai_core::bff_cfg::listen`]) and the gateway's
/// ([`pai_core::gateway_cfg::listen`]). The record's own sections are walked
/// because a port a section carries is held whatever the section can read as: a
/// section whose profile names no file has no config to read, and its `Port`
/// says the port it holds (`ARCHITECTURE.md`, "Amendment: generated ids",
/// "Uniqueness"). A port outside the range is no answer, so a node holding
/// every port of it is refused `no-free-port`, naming the two ends of the range
/// it walked; the walk never leaves `range`.
fn proposed_port(
    records: &[(Engine, &str)],
    mut range: std::ops::RangeInclusive<u16>,
) -> Result<u16, ManagerError> {
    let (first, last) = (*range.start(), *range.end());
    let mut held: Vec<u16> = Vec::new();
    for (engine, record) in records {
        for section in pai_core::ini::parse_sections(record) {
            if let Some(held_port) = record_key(record, &section.id, "Port") {
                // A `Port` a hand edit wrote outside a port (0, 70000) holds
                // nothing, as a value that is no number at all does.
                if let Some(port) = pai_core::ini::parse_int_in(&held_port, &pai_core::checks::PORT)
                {
                    if let Ok(port) = u16::try_from(port) {
                        held.push(port);
                    }
                }
            }
            // A llama.cpp section with no `Port` holds its server profile's port (the fallback
            // reads llama.cpp's folder, so it serves llama.cpp's record alone).
            if *engine == Engine::LlamaCpp {
                if let Some(cfg) = instance_cfg(&section.id) {
                    if let Ok(port) = u16::try_from(cfg.port_or_default()) {
                        held.push(port);
                    }
                }
            }
        }
    }
    if let Some(addr) = pai_core::bff_cfg::listen() {
        held.push(addr.port());
    }
    // The gateway's port is held too (GW2b2): a `gateway.ini` names it, none holds nothing.
    if let Some(addr) = pai_core::gateway_cfg::listen() {
        held.push(addr.port());
    }
    range.find(|port| !held.contains(port)).ok_or_else(|| {
        ManagerError::Invalid(pai_core::checks::Refusal {
            key: "no-free-port",
            values: vec![first.to_string(), last.to_string()],
        })
    })
}

/// The port the section `instance` of `record` holds now, as a socket's port:
/// `None` when it names none, or a value no port carries (a hand edit).
fn current_port(record: &str, instance: &str) -> Option<u16> {
    record_key(record, instance, "Port")
        .and_then(|text| pai_core::ini::parse_int_in(&text, &pai_core::checks::PORT))
        .and_then(|port| u16::try_from(port).ok())
}

/// The port a dynamic write draws (BL3, ARCHITECTURE.md "Bind addresses as a
/// choice, and a dynamic port", the dynamic rule of the address default,
/// unchanged): the instance's own port `current` when it lies in the engines'
/// range (`[Node] EnginePorts`, the default when `manager.ini` names none) and
/// no other section of `record` nor a component holds it, else the lowest free
/// port of the range, the instance's own section left out of the walk. The
/// ports the node holds are read as [`proposed_port`] reads them: every other
/// section's `Port` key and its config's port, and the web service's and the
/// gateway's. A range that moves leaves kept ports alone (the range is read at
/// the draw, never at a start); a node holding every port of it is refused
/// `no-free-port`, naming the two ends of the range it walked, and the caller
/// writes nothing.
fn dynamic_draw(
    records: &[&str],
    instance: &str,
    current: Option<u16>,
) -> Result<u16, ManagerError> {
    let node = match std::fs::read_to_string(crate::paths::manager_ini()) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(ManagerError::Io(e.kind())),
    };
    let mut range = pai_core::node_config::engine_ports(&node).map_err(ManagerError::Invalid)?;
    let mut held: Vec<u16> = Vec::new();
    for record in records {
        for section in pai_core::ini::parse_sections(record) {
            // The instance's own section is left out: it moves its own port.
            if section.id == instance {
                continue;
            }
            if let Some(held_port) = record_key(record, &section.id, "Port") {
                if let Some(port) = pai_core::ini::parse_int_in(&held_port, &pai_core::checks::PORT)
                {
                    if let Ok(port) = u16::try_from(port) {
                        held.push(port);
                    }
                }
            }
            if let Some(cfg) = instance_cfg(&section.id) {
                if let Ok(port) = u16::try_from(cfg.port_or_default()) {
                    held.push(port);
                }
            }
        }
    }
    if let Some(addr) = pai_core::bff_cfg::listen() {
        held.push(addr.port());
    }
    if let Some(addr) = pai_core::gateway_cfg::listen() {
        held.push(addr.port());
    }
    if let Some(port) = current {
        if range.contains(&port) && !held.contains(&port) {
            return Ok(port);
        }
    }
    let (first, last) = (*range.start(), *range.end());
    range.find(|port| !held.contains(port)).ok_or_else(|| {
        ManagerError::Invalid(pai_core::checks::Refusal {
            key: "no-free-port",
            values: vec![first.to_string(), last.to_string()],
        })
    })
}

/// A port a component of the framework holds, the web service's or the
/// gateway's, is refused whatever the address (ARCHITECTURE.md "Default TCP
/// ports"): [`ManagerError::AddressInUse`] naming the service. `None`, a port
/// that is no socket's, holds nothing.
fn component_port_taken(port: Option<u16>) -> Result<(), ManagerError> {
    let Some(port) = port else {
        return Ok(());
    };
    if pai_core::bff_cfg::listen().is_some_and(|addr| addr.port() == port) {
        return Err(ManagerError::AddressInUse(BFF_NAME.to_string()));
    }
    if pai_core::gateway_cfg::listen().is_some_and(|addr| addr.port() == port) {
        return Err(ManagerError::AddressInUse(GATEWAY_NAME.to_string()));
    }
    Ok(())
}

/// `engine` if this manager serves it: a known engine whose version file is
/// installed (`ARCHITECTURE.md`, "Strata as the second engine", (1)), else the
/// refusal naming the engine it was asked for.
fn known_engine(engine: &str) -> Result<(), ManagerError> {
    let installed = match Engine::from_name(engine) {
        Some(Engine::LlamaCpp) => true,
        Some(Engine::Strata) => pai_core::bff_cfg::versions_dir_of(Engine::Strata)
            .is_some_and(|dir| dir.join(Engine::Strata.package()).exists()),
        None => false,
    };
    if installed {
        Ok(())
    } else {
        Err(one_value_refusal("unknown-engine", engine))
    }
}

/// The values of a Shadow entry judged by its engine's rules (S7m6, decision 7): llama.cpp's
/// [`check_entry_values`]; Strata's `strata_cfg::entry_values`, one pair at a time so a repeated
/// key has each of its values judged. Both engines also judge every value by
/// `checks::model_value_text`.
fn check_shadow_values(
    engine: Engine,
    values: &[(String, String)],
) -> Result<(), pai_core::checks::Refusal> {
    match engine {
        Engine::LlamaCpp => {
            check_entry_values(values)?;
            values
                .iter()
                .try_for_each(|(key, value)| pai_core::checks::model_value_text(key, value))
        }
        Engine::Strata => values.iter().try_for_each(|(key, value)| {
            if key.eq_ignore_ascii_case(pai_core::profile_ids::MODEL_NAME_KEY) {
                return Err(pai_core::checks::Refusal {
                    key: "model-profile-stay-key",
                    values: vec![key.clone()],
                });
            }
            let one = std::collections::BTreeMap::from([(key.clone(), value.clone())]);
            pai_core::strata_cfg::entry_values(&one)
        }),
    }
}

/// The instance profile pool `text` with the Shadow `[<profile>/<id>]` of the model profile
/// `original`, named `name`, added at the end (STEP 31): `same-as` and `display-name` set. A
/// Strata Shadow added while another is on is written off (S7m6, decision 7), so the one-model
/// rule leaves the choice of which one serves to the user. The Shadow prepare (S8d3) adds its
/// Shadow through this same function.
pub(super) fn shadow_text(
    text: &str,
    profile: &str,
    id: &str,
    original: &str,
    name: &str,
    engine: Engine,
) -> String {
    let section = format!("{profile}/{id}");
    let mut next = pai_core::instance_profiles::add_entry(text, profile, id);
    next = pai_core::ini::text::set_key(
        &next,
        &section,
        pai_core::instance_profiles::SAME_AS,
        original,
    );
    next =
        pai_core::ini::text::set_key(&next, &section, pai_core::profile_ids::MODEL_NAME_KEY, name);
    if engine == Engine::Strata && shadows_on(text, profile) > 0 {
        next = pai_core::ini::text::set_key(
            &next,
            &section,
            pai_core::instance_profiles::ENABLED,
            "false",
        );
    }
    next
}

/// How many Shadows of the instance profile `profile` are on in `text` (S7m6, decision 7): an
/// entry without `enabled = false`.
pub(super) fn shadows_on(text: &str, profile: &str) -> usize {
    pai_core::instance_profiles::parse(text)
        .into_iter()
        .filter(|found| found.id == profile)
        .flat_map(|found| found.entries)
        .filter(|entry| entry.enabled)
        .count()
}

/// The engine the instance profile `profile` belongs to (S7m5, `pai_core::engine::instance_profile_engine`).
fn profile_engine(profile: &str) -> Result<Engine, ManagerError> {
    pai_core::engine::instance_profile_engine(profile).map_err(|e| ManagerError::Io(e.kind()))
}

/// The text of `instances.ini` in `engine`'s folder, as [`read_record`] reads llama.cpp's (S7m5).
fn record_of(dirs: EngineDirs<'_>, engine: Engine) -> Result<String, ManagerError> {
    read_record(&dirs(engine).join(INSTANCES_FILE)).map_err(|e| ManagerError::Io(e.kind()))
}

/// S6c: the start of a Strata instance judges its launch inputs before the service manager is
/// asked, with the keyed checks the launch makes (the one-model rule, the server profile's
/// backend). A file the launch reads and the start does not is the launch's to report: it passes
/// here, and the unit reports it.
fn strata_judge_start(id: &str) -> Result<(), ManagerError> {
    match crate::manager::strata_gather(id) {
        Err(crate::manager::StrataGatherError::Refused(refusal)) => {
            Err(ManagerError::Invalid(refusal))
        }
        Ok(_) | Err(crate::manager::StrataGatherError::Text(_)) => Ok(()),
    }
}

/// True when `from` and `values` are a source [`Manager::create_model_profile`]
/// can build a section from. A pick: `from` empty and `values` naming the model
/// with `model` alone, or `hf-repo` with `hf-file` beside it, no key twice, and
/// any other key a line of the new profile of its own (a key of the entry is
/// refused by its own rule). A clone: `from` a name, and `values` only lines
/// that override one of the clone's, so none of the three naming a model of its
/// own, none twice. Exactly one of the two sources, the empty pair and the pair
/// at once both refused. The shape answers before a value is read.
fn create_source_shape(from: &str, values: &[(String, String)]) -> bool {
    let mut seen = [false; 3];
    for (key, _) in values {
        let i = match key.as_str() {
            "model" => 0,
            "hf-repo" => 1,
            "hf-file" => 2,
            // A line of the new profile of its own, `temp` beside its model,
            // on a pick as on a clone: the page sends the model profile's keys.
            _ => continue,
        };
        // A pick takes each key once; a clone takes no key that names a model.
        if !from.is_empty() || seen[i] {
            return false;
        }
        seen[i] = true;
    }
    !from.is_empty() || ((seen[0] || seen[1]) && !(seen[0] && seen[1]))
}

/// The refusal of one key of a new model profile's source: the key is written
/// as the left side of a line, so a key that is empty, carries a control
/// character, white space, `=`, `[`, `]`, `;` or `#` is no key of the INI: it
/// forges a line, a comment marker or a whole section, out of the reach of the
/// name, id and source checks. It names the key, as a bad value does.
pub(super) fn create_key_text(key: &str) -> Result<(), pai_core::checks::Refusal> {
    if key.is_empty()
        || key.chars().any(|c| {
            c.is_control() || c.is_whitespace() || matches!(c, '=' | '[' | ']' | ';' | '#')
        })
    {
        return Err(pai_core::checks::Refusal {
            key: "model-profile-bad-text",
            values: vec![key.to_string()],
        });
    }
    Ok(())
}

/// The section the clone of `source` writes under the id `id`: the source's own
/// header replaced and every other line kept exactly as the file holds it,
/// comment lines included, the blank separator lines that end the section of
/// the middle of the file left out, and one line ending added at the end. The
/// line ending is the source's own, the one its header carries, so a clone of a
/// section of an LF file is an LF section. A key line of the entry is left out:
/// the placement and memory keys ([`pai_core::checks::PLACEMENT_KEYS`]) belong
/// to the entry of the instance profile that lists the model, and a clone is
/// listed in no entry, so copying one would put a second source of where the
/// weights go in the pool.
fn cloned_section(source: &str, id: &str) -> String {
    let eol = eol_of(source);
    let rest = match source.split_once('\n') {
        Some((_, rest)) => rest,
        None => "",
    };
    let mut lines: Vec<&str> = rest
        .split(eol)
        .filter(|line| !is_entry_key_line(line))
        .collect();
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        return format!("[{id}]{eol}");
    }
    format!("[{id}]{eol}{}{eol}", lines.join(eol))
}

/// Whether `line`, a line of a model profile section, is the key line of a key
/// of the entry ([`pai_core::checks::PLACEMENT_KEYS`]): its key, read as the INI
/// reads it, is one of them. A blank line, a comment and a line with no `=` are
/// no key line.
fn is_entry_key_line(line: &str) -> bool {
    let line = line.trim();
    if line.starts_with(';') || line.starts_with('#') {
        return false;
    }
    match line.split_once('=') {
        Some((key, _)) => pai_core::checks::placement_key(key.trim()),
        None => false,
    }
}

/// The line ending of `source`, a section's text taken from a file: the one its
/// header carries, CRLF when the text has no line ending at all.
fn eol_of(source: &str) -> &'static str {
    match source.split_once('\n') {
        Some((line, _)) if line.ends_with('\r') => "\r\n",
        Some(_) => "\n",
        None => "\r\n",
    }
}

/// The holders a `model-profile-assigned` refusal names for the model profile
/// `model`: each Shadow of it in the instance profile pool `pool`, as its
/// instance profile's label and the Shadow's name, in the pool's order.
pub(super) fn shadow_holders(pool: &str, model: &str) -> Vec<String> {
    shadows_of_model(pool, model)
        .iter()
        .map(|(id, _, name)| {
            let label = instance_label(pool, id);
            if name.is_empty() {
                label
            } else {
                format!("{label} ({name})")
            }
        })
        .collect()
}

/// The name a server profile shows, from the text of its file: the name key of
/// its `[Server]` section, else its id.
fn server_label(text: &str, id: &str) -> String {
    label(text, "Server", pai_core::profile_ids::Kind::Server, id)
}

/// [`server_label`] of the server profile `id` from its file `path`, in the
/// folder of its engine. A file that cannot be read gives the id: the read is
/// never a refusal of its own.
fn server_label_at(path: &std::path::Path, id: &str) -> String {
    server_label(&std::fs::read_to_string(path).unwrap_or_default(), id)
}

/// [`server_label_at`] of the server profile `id` in llama.cpp's folder.
fn server_label_on_disk(id: &str) -> String {
    match crate::paths::instance_ini(id) {
        Some(path) => server_label_at(&path, id),
        None => id.to_string(),
    }
}

/// The name an instance profile shows, from the text of the pool: the name key
/// of its section, else its id.
pub(super) fn instance_label(pool: &str, id: &str) -> String {
    label(pool, id, pai_core::profile_ids::Kind::InstanceProfile, id)
}

/// The name a model profile shows, from the text of `models.ini`: the name key
/// of its section, else its id.
pub(super) fn model_label(models: &str, id: &str) -> String {
    label(models, id, pai_core::profile_ids::Kind::Model, id)
}

/// The name of the profile `id` of `kind` in `text`, in its `section`: the name
/// key of the section, else the id (the one body of the three labels).
fn label(text: &str, section: &str, kind: pai_core::profile_ids::Kind, id: &str) -> String {
    pai_core::profile_ids::display_name(&pai_core::ini::section_keys(text, section), kind, id)
}

/// The refusal of a rule that carries one value: the key, and the name the
/// rule refused.
/// The refusal of a verb on an instance whose section holds a re-key of its id:
/// `RekeyTo` while the move is intended, `RekeyFrom` once it is committed (M8,
/// decision B). Named by the display name, `instance-rekeying`; `None` otherwise.
pub(super) fn rekeying_refusal(record: &str, instance: &str) -> Option<ManagerError> {
    let rekeying = pai_core::ini::parse_sections(record).iter().any(|section| {
        section.id == instance
            && (section.keys.contains_key("RekeyTo") || section.keys.contains_key("RekeyFrom"))
    });
    rekeying.then(|| {
        one_value_refusal(
            "instance-rekeying",
            &pai_core::ids::instance_display(record, instance),
        )
    })
}

/// The production bind probe (NS5a): bind the address it is asked and close it
/// at once; a bind that fails is the address busy or not this machine's. The
/// caller adjusts the port when the component holds it ([`probe_address`]), so
/// the probe binds what it is asked, nothing else. A test injects its own with
/// [`Manager::with_bind_probe`], so its pins bind no real port.
fn real_bind_probe(asked: std::net::SocketAddr, _held: Option<std::net::SocketAddr>) -> bool {
    std::net::TcpListener::bind(asked).is_ok()
}

/// The address the probe binds for a save to `asked`: when the component holds
/// `asked`'s port itself (`held`, its effective address, the file's line or its
/// default), the new IP is bound on port 0 instead, because on Linux a
/// listening 127.0.0.1:P makes a bind of 0.0.0.0:P fail (rule 5 of "The checks
/// of an address") and the port is the component's own.
fn probe_address(
    asked: std::net::SocketAddr,
    held: Option<std::net::SocketAddr>,
) -> std::net::SocketAddr {
    match held {
        Some(held) if held.port() == asked.port() => std::net::SocketAddr::new(asked.ip(), 0),
        _ => asked,
    }
}

/// The address a component's listen save proposes, judged with
/// [`pai_core::checks::component_listen`] against what the node gives elsewhere:
/// the engines' range (`[Node] EnginePorts` of `manager.ini`, the default when
/// it names none), the other component's port (its effective address: its
/// file's line, else its built-in default; the gateway's the reserved 23600
/// when there is no `gateway.ini`, NS5a) and the instances' ports
/// (`instances.ini`, every section's `Port`). A value that is no address, a
/// port inside the engines' range or one a component or instance holds, is the
/// refusal, nothing written.
fn judge_component_listen(
    component: Component,
    value: &str,
) -> Result<std::net::SocketAddr, ManagerError> {
    let system = crate::paths::system_config_dir();
    let node = match std::fs::read_to_string(crate::paths::manager_ini()) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(ManagerError::Io(e.kind())),
    };
    let engine_ports = pai_core::node_config::engine_ports(&node).map_err(ManagerError::Invalid)?;
    let other = match component {
        Component::Gateway => {
            let bff_port = pai_core::bff_cfg::listen_at(&system.join("bff.ini"))
                .map(|addr| addr.port())
                .unwrap_or(0);
            (BFF_NAME, bff_port)
        }
        Component::Bff => {
            // With no `gateway.ini` the gateway would listen at its default,
            // the reserved 23600, so the port is taken whatever the file
            // reads as (NS5a).
            let gateway_port = pai_core::gateway_cfg::listen_at(&system.join("gateway.ini"))
                .map(|addr| addr.port())
                .unwrap_or(pai_core::gateway_cfg::DEFAULT_LISTEN.port());
            (GATEWAY_NAME, gateway_port)
        }
    };
    let record = std::fs::read_to_string(crate::paths::instances_ini()).unwrap_or_default();
    let held = instance_ports(&record);
    let instances: Vec<(&str, u16)> = held.iter().map(|(id, port)| (id.as_str(), *port)).collect();
    let taken = pai_core::checks::ListenTaken {
        engine_ports,
        other,
        instances: &instances,
    };
    pai_core::checks::component_listen(value, &taken).map_err(|e| match e {
        pai_core::checks::ListenError::Refused(refusal) => ManagerError::Invalid(refusal),
        pai_core::checks::ListenError::InUse(holder) => {
            let name = if held.iter().any(|(id, _)| *id == holder) {
                pai_core::ids::instance_display(&record, &holder)
            } else {
                holder
            };
            ManagerError::AddressInUse(name)
        }
    })
}

/// The ports the record `record` holds, each named by its section's id: a port
/// a section carries is held whatever the section can read as (as
/// [`proposed_port`] reads them), so a component's address is judged against
/// them all. A `Port` outside a port holds nothing.
fn instance_ports(record: &str) -> Vec<(String, u16)> {
    pai_core::ini::parse_sections(record)
        .into_iter()
        .filter_map(|section| {
            let held = record_key(record, &section.id, "Port")?;
            let port = pai_core::ini::parse_int_in(&held, &pai_core::checks::PORT)?;
            u16::try_from(port).ok().map(|port| (section.id, port))
        })
        .collect()
}

/// NS5b: the write of `bff.ini`, the one file carrying its own DACL (the
/// MSI's, `windows::BFF_INI_SDDL`). On Windows an existing file is written
/// to a temp file and replaced through `ReplaceFileW`
/// (`windows::protected_file::replace_existing`), which keeps the replaced
/// file's DACL (Microsoft's ReplaceFileW page: it "preserves the following
/// attributes of the original file: ... DACLs",
/// learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew),
/// so `pai web` keeps its read for users; a missing file is created under
/// that SDDL (`windows::protected_file::create_new`). A failed temp write
/// leaves no temp behind, as `rekey::write_whole` removes its own. Elsewhere
/// the rename of `write_whole` keeps the file's mode and owner (Linux).
fn write_web_ini(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::io::Write;
        if !path.exists() {
            let mut out = crate::manager::windows::protected_file::create_new(
                path,
                crate::manager::windows::BFF_INI_SDDL,
            )?;
            out.write_all(text.as_bytes())?;
            return out.sync_all();
        }
        let mut tmp = std::ffi::OsString::from(path.as_os_str());
        tmp.push(".tmp");
        let tmp = std::path::PathBuf::from(tmp);
        let written = (|| -> std::io::Result<()> {
            let mut out = std::fs::File::create(&tmp)?;
            out.write_all(text.as_bytes())?;
            out.sync_all()?;
            drop(out);
            crate::manager::windows::protected_file::replace_existing(&tmp, path)
        })();
        if written.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        written
    }
    #[cfg(not(windows))]
    {
        super::rekey::write_whole(path, text, None, super::rekey::POOL_MODE)
    }
}

pub(super) fn one_value_refusal(key: &'static str, value: &str) -> ManagerError {
    ManagerError::Invalid(pai_core::checks::Refusal {
        key,
        values: vec![value.to_string()],
    })
}

/// `create_dir_all` of a config folder; on Windows Strata's is made under its DACL, and given
/// it again, from the first write on.
fn make_config_dir(dir: &std::path::Path) -> std::io::Result<()> {
    #[cfg(windows)]
    if pai_core::paths::recorded_strata_dirs().is_some_and(|dirs| dirs.config == dir) {
        return super::windows::folders::secure_folder(dir, super::windows::STRATA_CONFIG_SDDL);
    }
    std::fs::create_dir_all(dir)
}

/// Writes `manager.ini` whole (NS6a's models-folder save): the folder created
/// when missing, the file written in place at the pool's mode, as the other
/// settings' writes do.
fn write_manager_ini(path: &std::path::Path, text: &str) -> Result<(), ManagerError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| ManagerError::Io(e.kind()))?;
    }
    super::rekey::write_whole(path, text, None, super::rekey::POOL_MODE)
        .map_err(|e| ManagerError::Io(e.kind()))
}

/// The refusal of a rule that carries two: the key, and the two names the rule
/// refused, the pair an entry is (`no-instance-profile-model`).
fn two_value_refusal(key: &'static str, first: &str, second: &str) -> ManagerError {
    ManagerError::Invalid(pai_core::checks::Refusal {
        key,
        values: vec![first.to_string(), second.to_string()],
    })
}

/// The checks of the entry keys a save sends, the checks of the keys the model
/// profile gave up to the entry (`ARCHITECTURE.md` "Instance profiles", the
/// placement and memory amendment): rule 6 first (CM4), an entry holding a
/// download key is the keyed `model-profile-download-key`, naming it, then a
/// key that STAYS in the model profile is the keyed `model-profile-stay-key`,
/// naming it, and every value is judged by the rule of its key as the model
/// profile's own save judges it, the ranges of
/// [`pai_core::checks::MODEL_PROFILE_INT_KEYS`], the tensor rule, the tensor
/// rules' devices, the device lists, the floats, the enums and the pairs.
fn check_entry_values(values: &[(String, String)]) -> Result<(), pai_core::checks::Refusal> {
    pai_core::checks::download_key(|key| {
        values
            .iter()
            .find(|(sent, _)| sent == key)
            .map(|(_, value)| value.clone())
    })?;
    for (key, value) in values {
        if !pai_core::checks::placement_key(key) {
            return Err(pai_core::checks::Refusal {
                key: "model-profile-stay-key",
                values: vec![key.clone()],
            });
        }
        if let Some(range) = pai_core::checks::model_profile_int_range(key) {
            pai_core::checks::whole_number(key, value, &range)?;
        }
        if key == "tensor-split" {
            pai_core::checks::tensor_split(value)?;
        }
        if key == "override-tensor" {
            pai_core::checks::override_tensor(value, true)?;
        }
        if pai_core::checks::DEVICE_LIST_KEYS.contains(&key.as_str()) {
            pai_core::checks::device_list(key, value)?;
        }
    }
    pai_core::checks::model_profile_values(|key| {
        values
            .iter()
            .find(|(sent, _)| sent == key)
            .map(|(_, value)| value.clone())
    })?;
    // 95.9: a MoE cache above 0 under `split-mode = tensor` is refused, judged on
    // the values this save sends (the whole entry), never on the stored ones.
    let find = |key: &str| {
        values
            .iter()
            .find(|(sent, _)| sent == key)
            .map(|(_, value)| value.clone())
    };
    let moe = find("moe-cache-mib").and_then(|v| pai_core::ini::parse_int(&v));
    pai_core::checks::moe_cache_split(moe, &find("split-mode").unwrap_or_default())
}

/// DV1b: the entry save's device bound (ARCHITECTURE.md "DV: a server profile's
/// `Devices` overrides each model's `device` unseen", decision 3): a NEW
/// `device` value, one the entry section `[profile/model]` of `pool` does not
/// already hold as the reader sees it, is judged against the `Devices` of the
/// instance profile's own server profile `server_profile` with the render's
/// rule ([`pai_core::checks::devices_outside`] on the line
/// `device = <value>`): a name outside refuses `model-profile-device-outside`,
/// naming the model `named` (the model profile the entry serves), the instance
/// profile (its name, else its id), the key and the value, and the caller
/// writes nothing. The entry is `model`, the section it is judged in. An unchanged value is never
/// refused (a pin saved outside before DV1 lands until the saver changes it),
/// an entry that sends no `device` judges nothing, and a server profile that
/// names none, or whose file cannot be read, bounds nothing.
fn check_entry_device_bound(
    dirs: EngineDirs<'_>,
    pool: &str,
    profile: &str,
    model: &str,
    named: &str,
    server_profile: &str,
    values: &[(String, String)],
) -> Result<(), pai_core::checks::Refusal> {
    let Some(sent) = values
        .iter()
        .find(|(key, _)| key == "device")
        .map(|(_, value)| value.trim())
    else {
        return Ok(());
    };
    let current = pai_core::ini::section_keys(pool, &format!("{profile}/{model}"))
        .into_iter()
        .rev()
        .find(|(key, _)| key.eq_ignore_ascii_case("device"))
        .map(|(_, value)| value);
    if current.as_deref() == Some(sent) {
        return Ok(());
    }
    let devices = crate::paths::instance_ini(server_profile)
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|contents| crate::server_cfg::from_text(&contents).devices);
    let Some(devices) = devices else {
        return Ok(());
    };
    if let Some((key, device)) =
        pai_core::checks::devices_outside(&format!("device = {sent}"), &devices)
    {
        return Err(pai_core::checks::Refusal {
            key: "model-profile-device-outside",
            values: vec![
                model_label(
                    &read_models_pool_of(dirs, Engine::LlamaCpp).unwrap_or_default(),
                    named,
                ),
                instance_label(pool, profile),
                key,
                device,
            ],
        });
    }
    Ok(())
}

/// The entry save's MoE cache floor ([`pai_core::moe_cache::check_floor`]) on
/// the values sent, against the model file of the model profile the entry is of
/// (the `same-as` sent, else the held one, else its id). A Strata entry's file has no such header, and
/// its keys are none of the floor's.
/// Judged only when the model, or a key the floor depends on, differs from what the entry
/// section `[profile/model]` of `pool` holds, so a stored value below it does
/// not block a save of another key.
fn check_entry_moe_floor(
    dirs: EngineDirs<'_>,
    pool: &str,
    profile: &str,
    model: &str,
    values: &[(String, String)],
) -> Result<(), pai_core::checks::Refusal> {
    let sent = |key: &str| {
        values
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, value)| value.trim().to_string())
    };
    let stored = pai_core::ini::section_keys(pool, &format!("{profile}/{model}"));
    let held = |key: &str| {
        stored
            .iter()
            .rev()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, value)| value.trim().to_string())
    };
    let same_as = held(pai_core::instance_profiles::SAME_AS);
    let new = values
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(pai_core::instance_profiles::SAME_AS))
        .map(|(_, value)| value.clone());
    let moved = new.is_some() && new != same_as;
    if !moved
        && pai_core::moe_cache::DEPENDS_ON
            .iter()
            .all(|key| sent(key) == held(key))
    {
        return Ok(());
    }
    let original = new.or(same_as).unwrap_or_else(|| model.to_string());
    let models = read_models_pool_of(dirs, Engine::LlamaCpp).unwrap_or_default();
    let file = pai_core::ini::section_keys(&models, &original)
        .into_iter()
        .rev()
        .find(|(k, _)| k.eq_ignore_ascii_case("model"))
        .map(|(_, value)| value)
        .unwrap_or_default();
    pai_core::moe_cache::check_floor(
        sent("moe-cache-mib").and_then(|v| pai_core::ini::parse_int(&v)),
        &pai_core::moe_cache::Keys::from_get(sent),
        std::path::Path::new(&file),
    )
}

/// The pool text `text` with the entry `[profile/model]` written whole: its
/// header and `keys` in the order they were sent, standing directly under the
/// profile's own `[profile]` section, the blank line that separated the two
/// dropped (the entry is part of that section's list, not a section of its
/// own). Every other byte of the file is the file's own. The caller refuses an
/// entry the profile does not list, so the section is there.
fn write_entry_section(
    text: &str,
    profile: &str,
    model: &str,
    keys: &[(String, String)],
) -> String {
    let eol = pai_core::ini::detect_eol(text);
    let section = format!("{profile}/{model}");
    let body = match pai_core::ini::text::section_text(text, &section) {
        Some(body) => body,
        None => return text.to_string(),
    };
    let at = text.find(&body).unwrap_or(0);
    // The blank line goes only when the profile's own text runs up to here.
    let from = match pai_core::ini::text::section_text(text, profile) {
        Some(row) if text.find(&row).is_some_and(|start| start + row.len() == at) => {
            blank_lines_before(text, at)
        }
        _ => at,
    };
    let mut next = String::with_capacity(text.len());
    next.push_str(&text[..from]);
    next.push_str(&format!("[{section}]{eol}"));
    for (key, value) in keys {
        next.push_str(&format!("{key} = {value}{eol}"));
    }
    next.push_str(&text[at + body.len()..]);
    next
}

/// The offset of the section header at `at`, with the empty lines in front of
/// it dropped, in the file's own line endings.
fn blank_lines_before(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    let mut end = at;
    loop {
        if end >= 2 && bytes[end - 1] == b'\n' && bytes[end - 2] == b'\n' {
            end -= 1;
        } else if end >= 4
            && bytes[end - 1] == b'\n'
            && bytes[end - 2] == b'\r'
            && bytes[end - 3] == b'\n'
            && bytes[end - 4] == b'\r'
        {
            end -= 2;
        } else {
            return end;
        }
    }
}

/// The first section of the record text `text` that runs the server profile
/// `profile`: the instance running it, `None` when no section does. `pool` is the
/// instance profile pool of the same engine's folder. From the model data model a
/// section runs a profile one step behind, through its instance profile, so this
/// is the same rule the launch reads ([`section_server_profile`]).
fn record_holder(text: &str, pool: &str, profile: &str) -> Option<String> {
    let pool = pai_core::ini::parse_sections(pool);
    pai_core::ini::parse_sections(text)
        .into_iter()
        .find(|section| section_server_profile(section, &pool).as_deref() == Some(profile))
        .map(|section| section.id)
}

/// The server profile the record section `section` runs: the `ServerProfile` of its
/// instance profile's section of `pool` when it names an instance profile (a pool with
/// no such section names none), else its own `ServerProfile` key. The rule of
/// `paths::instance_server_profile`, over the texts of the engine the caller reads.
fn section_server_profile(
    section: &pai_core::ini::Section,
    pool: &[pai_core::ini::Section],
) -> Option<String> {
    let named = |keys: &std::collections::BTreeMap<String, String>, key: &str| {
        keys.get(key)
            .map(|s| s.trim().to_string())
            .filter(|name| !name.is_empty() && crate::paths::valid_instance_id(name))
    };
    match named(&section.keys, "InstanceProfile") {
        Some(profile) => {
            let pool_section = pool.iter().find(|s| s.id == profile)?;
            named(&pool_section.keys, "ServerProfile")
        }
        None => named(&section.keys, "ServerProfile"),
    }
}

/// Whether the section of the instance `id` in the record text `text` carries an
/// address of its own: a `Hostname`, a `Port` or a `Bind` key with a value (BL3b:
/// the bind choice IS the section's address). The migration
/// writes both out of the server profile, and [`proposed_port`] feeds the
/// `Port` of a new section, so such an instance binds an address nobody else
/// holds, and its server profile's address is not its address.
fn record_owns_address(text: &str, id: &str) -> bool {
    record_key(text, id, "Hostname").is_some()
        || record_key(text, id, "Port").is_some()
        || record_key(text, id, "Bind").is_some()
}

/// The engine the instance `id` runs, read from its section of the record text
/// `text`: the `Engine` key the create of UL1b writes. A section of the record
/// that predates it names none, and the fallback is the one engine of a node
/// (llama.cpp, the engine [`known_engine`] knows): the engine a server profile
/// of that shape runs.
fn engine_of(text: &str, id: &str) -> String {
    record_key(text, id, "Engine").unwrap_or_else(|| ENGINE.to_string())
}

/// The first section of the record text `text` that runs the server profile
/// `profile` AT the profile's own address: it names `profile` in its own
/// `ServerProfile` key and carries no address of its own. That is the instance
/// a create collides with: the record shape that binds the profile's
/// `Hostname` and `Port`, so a second instance of that shape would bind the very
/// same address. A section that runs a profile through its instance profile, or
/// carries a `Hostname`, a `Port` or a `Bind` of its own (BL3b), has an address
/// of its own, so
/// the profile is there to share: "any number of instances on one node may
/// share an instance profile or a server profile, and `AddressInUse` is judged
/// on the records alone" (`ARCHITECTURE.md`, "Instance profiles", the port
/// option P1).
fn record_profile_owner(text: &str, profile: &str) -> Option<String> {
    pai_core::ini::parse_sections(text)
        .into_iter()
        .find(|section| {
            let held = |key: &str| section.keys.get(key).is_some_and(|v| !v.trim().is_empty());
            section
                .keys
                .get("ServerProfile")
                .is_some_and(|name| name.trim() == profile)
                && !(held("Hostname") || held("Port") || held("Bind"))
        })
        .map(|section| section.id)
}

/// The first section of the record text `text` that carries the label `label`,
/// compared as [`Manager::set_instance_label`] compares a label: trimmed, and
/// ignoring letter case, so one label names one instance on the node. A create
/// of a new instance reads the record before its section exists, so the section
/// it is writing is never one of the ones found.
fn record_label_owner(text: &str, label: &str) -> Option<String> {
    let taken = label.trim().to_lowercase();
    pai_core::ini::parse_sections(text)
        .into_iter()
        .find(|section| {
            section
                .keys
                .get("Label")
                .is_some_and(|held| held.trim().to_lowercase() == taken)
        })
        .map(|section| section.id)
}

/// The `judge_model_files` of [`check_contents`] and [`Manager::check_and_write`]:
/// a write that judges the model files of the model profiles it puts in effect.
const MODEL_FILES_JUDGE: bool = true;
/// A write that leaves that check out: the create of a model profile, whose
/// profile is listed in no entry, names a model file judged when an entry lists
/// it and puts the profile in a render.
const MODEL_FILES_SKIP: bool = false;

/// The `judge_placement` of [`check_contents`] and [`Manager::check_and_write`]:
/// a write of `models.ini` that judges the whole pool for a placement or memory
/// key left in a model profile section, the key the migration moved into the
/// instance profile's entry: the save of the pool, which writes every section.
const PLACEMENT_JUDGE: bool = true;
/// A write that leaves that check out: the create of a model profile appends a
/// section it has judged key by key, and the delete takes a section out. A key
/// of a section neither verb writes is the node's own text, and the save that
/// writes that section is where it is judged.
const PLACEMENT_SKIP: bool = false;

/// The content checks of `file` for `contents`, against the files on disk: the
/// instance file against the Server rules, `models.ini` and
/// `models.ini.disabled` against the other model profile file, and both model
/// profile files for their model files: a model profile the write puts in
/// effect on an instance names files the node has, and a file that instance's
/// render is already missing is never re-judged; `judge_model_files` is
/// [`MODEL_FILES_SKIP`] where a write lands a profile that is switched off and
/// unassigned, whose file is judged at the switch-on or the assignment that
/// makes it render. Nothing of the fit is here (IP3c, `ARCHITECTURE.md`
/// "Convergence"): the memory the render needs, the GPUs its model profiles
/// name and its `load-on-startup` count are judged per instance, on the render
/// the pass writes ([`Manager::pair_fit`]), and the instance a check stops
/// keeps its last good pair. A refusal of what is here writes nothing.
fn check_contents(
    dirs: EngineDirs<'_>,
    file: &ConfigFile,
    contents: &str,
    judge_model_files: bool,
    judge_placement: bool,
) -> Result<(), pai_core::checks::Refusal> {
    use pai_core::checks;
    let dir = dirs(Engine::LlamaCpp);
    let on_disk = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
    // The pool the renders are made of once this write lands.
    let enabled = match file {
        ConfigFile::Models => contents.to_string(),
        _ => on_disk("models.ini"),
    };
    let disabled = match file {
        ConfigFile::ModelsDisabled => contents.to_string(),
        _ => on_disk("models.ini.disabled"),
    };
    match file {
        ConfigFile::ModelProfiles => pai_core::model_pool::check_record(contents),
        ConfigFile::ServerProfile(_) => {
            // The Server rules alone: no pool caps them any more, the
            // instance's render does, against the `ModelsMax` of this text.
            // This text caps a pool only where an instance runs it, so a
            // profile no instance names loads nothing and is judged on nothing.
            checks::server_file(contents, "")?;
            Ok(())
        }
        ConfigFile::Models => {
            let (old, off) = (on_disk("models.ini"), on_disk(MODELS_DISABLED_FILE));
            checks::models_file(contents, &old, &off, NO_MODELS_MAX)?;
            // A placement or memory key left in a model profile section lives in
            // the instance profile's entry section (`ARCHITECTURE.md`, "Instance
            // profiles", the placement and memory amendment): from the migration
            // on, a pool that carries one is a second source of truth for where
            // the weights go. A tree the migration has not written keeps its
            // keys in the pool, which is where they were. `judge_placement`
            // leaves the check out where the write does not touch the section
            // carrying the key.
            if judge_placement && record_is_migrated(&on_disk(INSTANCES_FILE)) {
                checks::model_profile_placement(contents)?;
            }
            checks::model_profile_ids_free(contents, &old, &off)?;
            // The model files the write puts in effect stay an intrinsic check of
            // the save (IP3c): the pool is what names a file, and a shard that is
            // not on the node is the news the save answers, on every instance that
            // renders the profile. The render the pass writes is never judged for
            // them (`pair_fit`): a node whose model folder loses a file while the
            // instance runs converges to the pair it has.
            if judge_model_files {
                check_model_files(
                    &dir,
                    &assignments_all(&dir),
                    &enabled,
                    &disabled,
                    &old,
                    &off,
                )?;
            }
            Ok(())
        }
        ConfigFile::ModelsDisabled => {
            let (old, enabled_file) = (on_disk("models.ini.disabled"), on_disk("models.ini"));
            checks::models_disabled_file(contents, &old, &enabled_file)?;
            checks::model_profile_ids_free(contents, &old, &enabled_file)?;
            // The model files, as the model profile pool's save judges them.
            if judge_model_files {
                check_model_files(
                    &dir,
                    &assignments_all(&dir),
                    &enabled,
                    &disabled,
                    &enabled_file,
                    &old,
                )?;
            }
            Ok(())
        }
    }
}

/// The GPUs of the render `render` against the cards instance `id` names
/// (`devices_today` the cards it has today, `devices_new` the ones it is about
/// to have): the first model profile naming a card outside, in the render's
/// order, that `today` did not already name outside refuses
/// (`model-profile-device-outside`, the check of L4). The render's own text is
/// judged, the way the apply writes it: from the migration on a render carries
/// the entry's placement keys, which no assignment row holds.
fn check_pair_devices(
    render: &str,
    today: &str,
    id: &str,
    devices_today: &str,
    devices_new: &str,
    names: &str,
) -> Result<(), pai_core::checks::Refusal> {
    let was = outside_devices(today, devices_today);
    if let Some((profile, key, device)) = outside_devices(render, devices_new)
        .into_iter()
        .find(|named| !was.contains(named))
    {
        return Err(pai_core::checks::Refusal {
            key: "model-profile-device-outside",
            values: vec![model_label(names, &profile), id.to_string(), key, device],
        });
    }
    Ok(())
}

/// Why one file of the model data model migration did not land: its name in the
/// engine's config folder, and the io kind of the read, the write or the delete
/// that stopped it.
struct MigrationFailure {
    name: String,
    error: std::io::ErrorKind,
}

/// The key every record section carries once the migration has written it: the
/// instance profile the instance runs. Its server profile is one step behind,
/// in that profile's section of `INSTANCE_PROFILES_FILE`.
const INSTANCE_PROFILE_KEY: &str = "InstanceProfile";

/// The instance profile the instance `id` runs: the `InstanceProfile` its
/// section of the record `record` names. A record the migration has not written
/// names none, and the instance is read the way it was before: its section of
/// `assignments.ini`, its `ServerProfile` key for the address.
fn instance_profile_of(record: &str, id: &str) -> Option<String> {
    record_key(record, id, INSTANCE_PROFILE_KEY)
}

/// The text of `models.ini`: a file really absent is an empty one, and any
/// other read failure answers its own kind, so a file that cannot be read is
/// never replaced with an empty one (N5).
pub(super) fn read_models_pool(dirs: EngineDirs<'_>) -> Result<String, ManagerError> {
    read_models_form_of(dirs, Engine::LlamaCpp)
}

/// The text of `models.ini` in `engine`'s folder, as [`read_models_pool`] reads llama.cpp's.
pub(super) fn read_models_pool_of(
    dirs: EngineDirs<'_>,
    engine: Engine,
) -> Result<String, ManagerError> {
    let form = read_models_form_of(dirs, engine)?;
    Ok(pai_core::model_pool::view(engine, &model_record(), &form))
}

/// The raw text of `models.ini` in `engine`'s folder, the form alone: what the writers read
/// and put back, so no neutral key is ever written into it (NB3).
pub(super) fn read_models_form_of(
    dirs: EngineDirs<'_>,
    engine: Engine,
) -> Result<String, ManagerError> {
    match std::fs::read_to_string(dirs(engine).join("models.ini")) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(ManagerError::Io(e.kind())),
    }
}

/// `text` with section `id` holding exactly the keys `wanted`, edited in place (NB7, 02h D-a): a
/// key the section holds with the same value keeps its line byte for byte, a changed one is
/// rewritten whole where it stands, a key not wanted loses its line, a new one is appended in
/// the order given, and every comment line stays.
fn section_edited_in_place(text: &str, id: &str, wanted: &[(String, String)]) -> String {
    let mut out = text.to_string();
    for (key, _) in pai_core::ini::section_keys(text, id) {
        if !wanted
            .iter()
            .any(|(sent, _)| sent.eq_ignore_ascii_case(&key))
        {
            out = pai_core::ini::text::remove_key(&out, id, &key);
        }
    }
    for (key, value) in wanted {
        out = pai_core::ini::text::set_key(&out, id, key, value);
    }
    out
}

/// The model profile record (`model-profiles.ini`, NB3): empty when the file is missing, or
/// unreadable (logged once), so a node with no record reads its pools as they are.
pub(super) fn model_record() -> String {
    static LOGGED: std::sync::Once = std::sync::Once::new();
    let path = crate::paths::model_profiles_ini();
    match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            LOGGED.call_once(|| eprintln!("model profile record {}: {e}", path.display()));
            String::new()
        }
    }
}

/// `form`, the raw text of an engine's `models.ini`, as the readers see it: the view with the
/// record's neutral keys joined in (NB3).
pub(super) fn models_view(engine: Engine, form: &str) -> String {
    pai_core::model_pool::view(engine, &model_record(), form)
}

/// Whether the node has the model profile record (NB5): the tree the neutral writers serve. A tree
/// with no record file keeps today's writes, the names in the form and the tags per engine.
pub(super) fn record_mode() -> bool {
    crate::paths::model_profiles_ini().exists()
}

/// The `model-tags.ini` of `engine`: the node's one file on a tree with the record, else the
/// engine folder's (NB5).
pub(super) fn tags_file_in(dirs: EngineDirs<'_>, engine: Engine) -> std::path::PathBuf {
    if record_mode() {
        crate::paths::system_config_dir().join(MODEL_TAGS_FILE)
    } else {
        dirs(engine).join(MODEL_TAGS_FILE)
    }
}

/// The text of Strata's `instance-profiles.ini`, as [`pool_text`] reads llama.cpp's.
pub(super) fn strata_pool_text(dirs: EngineDirs<'_>) -> Result<String, ManagerError> {
    read_pool_of(dirs, Engine::Strata).map_err(|e| ManagerError::Io(e.kind()))
}

/// The engine config folders, as [`Manager::dirs`] hands them to the free helpers.
type EngineDirs<'a> = &'a dyn Fn(Engine) -> std::path::PathBuf;

/// The file of Strata's folder that the served name `strata/<file>` names (`ARCHITECTURE.md`,
/// "Strata as the second engine", (8) decision 3): the four literal names `models.ini`,
/// `instances.ini`, `model-tags.ini` and `server@<id>.ini` for a valid id, and no other. The
/// file is built from the literal or the validated id, never from the name.
fn strata_file(name: &str) -> Option<String> {
    let file = name.strip_prefix("strata/")?;
    match file {
        "models.ini" | INSTANCES_FILE | MODEL_TAGS_FILE => Some(file.to_string()),
        _ => {
            let id = file.strip_prefix("server@")?.strip_suffix(".ini")?;
            crate::paths::valid_instance_id(id).then(|| format!("server@{id}.ini"))
        }
    }
}

/// The served file a Strata write names (S7m3, decision 3): `strata/models.ini` and
/// `strata/server@<id>.ini`. The record and the tags are read-only, so they answer `None`.
fn strata_config_file(name: &str) -> Option<ConfigFile> {
    let file = strata_file(name)?;
    if file == "models.ini" {
        return Some(ConfigFile::Models);
    }
    let id = file.strip_prefix("server@")?.strip_suffix(".ini")?;
    Some(ConfigFile::ServerProfile(id.to_string()))
}

/// The instance profile pool `instance-profiles.ini`, read as [`read_record`]
/// reads the record: a file the install has none of reads as an empty one, and
/// every other failure is the verb's own answer before anything is written.
/// Taken under the `writing` lock, as every write of the pool is.
fn read_pool(dirs: EngineDirs<'_>) -> std::io::Result<String> {
    read_pool_of(dirs, Engine::LlamaCpp)
}

/// The instance profile pool of `engine`'s folder, as [`read_pool`] reads llama.cpp's.
pub(super) fn read_pool_of(dirs: EngineDirs<'_>, engine: Engine) -> std::io::Result<String> {
    read_record(&dirs(engine).join(INSTANCE_PROFILES_FILE))
}

/// The engine whose folder holds the server profile `name`, for a verb that names no engine
/// (S6c). Both folders are looked at. An id in both is refused, not guessed at:
/// `ServerProfileExists` names the clash, since the id draw keeps ids unique across the two
/// folders (ARCHITECTURE.md, "Strata as the second engine", (8) decision 2), so such a file is
/// a manager-written state no verb should pick between. None when neither holds it.
fn server_profile_home(dirs: EngineDirs<'_>, name: &str) -> Result<Option<Engine>, ManagerError> {
    match (
        server_profile_held(dirs, Engine::LlamaCpp, name),
        server_profile_held(dirs, Engine::Strata, name),
    ) {
        (true, true) => Err(ManagerError::ServerProfileExists(name.to_string())),
        (true, false) => Ok(Some(Engine::LlamaCpp)),
        (false, true) => Ok(Some(Engine::Strata)),
        (false, false) => Ok(None),
    }
}

/// Whether the file of server profile `name` is in `engine`'s folder (a symlink counts).
fn server_profile_held(dirs: EngineDirs<'_>, engine: Engine, name: &str) -> bool {
    server_profile_path(&dirs(engine), name)
        .is_some_and(|path| std::fs::symlink_metadata(path).is_ok())
}

/// S6d1 (`ARCHITECTURE.md`, "S6d decisions" 4): an unprefixed `server@<id>.ini` write is refused
/// `ServerProfileExists` when Strata's folder holds the id, so nothing is written in either folder.
fn refuse_strata_held(
    dirs: EngineDirs<'_>,
    engine: Engine,
    file: &ConfigFile,
) -> Result<(), ManagerError> {
    match file {
        ConfigFile::ServerProfile(id)
            if engine == Engine::LlamaCpp && server_profile_held(dirs, Engine::Strata, id) =>
        {
            Err(ManagerError::ServerProfileExists(id.clone()))
        }
        _ => Ok(()),
    }
}

/// The engine whose folder holds the server profile `name` (S6c: a profile in Strata's folder
/// only is Strata's; llama.cpp's otherwise, as before).
fn server_profile_engine(dirs: EngineDirs<'_>, name: &str) -> Engine {
    let in_strata =
        server_profile_path(&dirs(Engine::Strata), name).is_some_and(|path| path.exists());
    let in_llama =
        server_profile_path(&dirs(Engine::LlamaCpp), name).is_some_and(|path| path.exists());
    if in_strata && !in_llama {
        Engine::Strata
    } else {
        Engine::LlamaCpp
    }
}

/// The server profile rows of Strata's folder whose id `taken` does not name: a llama.cpp profile
/// of the id wins a clash (ARCHITECTURE.md, "Strata as the second engine", (8) decision 2). Each
/// row takes its port and its instance from Strata's record, as llama.cpp's row takes them from
/// its own, and keeps its file's own port when no instance runs it. An unreadable record or pool
/// lists the row with no instance, as llama.cpp's list does: both reads default to empty.
fn strata_server_rows(
    dirs: EngineDirs<'_>,
    taken: &[String],
) -> Vec<pai_core::client::ServerProfileInfo> {
    let dir = dirs(Engine::Strata);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let record = read_record(&dir.join(INSTANCES_FILE)).unwrap_or_default();
    let pool = read_pool_of(dirs, Engine::Strata).unwrap_or_default();
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(ConfigFile::ServerProfile(id)) = config_file(&name) else {
                return None;
            };
            if taken.contains(&id) {
                return None;
            }
            let cfg = std::fs::read_to_string(dir.join(&name))
                .ok()
                .map(|text| crate::server_cfg::from_text(&text));
            let (port, tags) = match cfg {
                Some(cfg) => (
                    u16::try_from(cfg.port.unwrap_or(crate::server_cfg::DEFAULT_PORT)).unwrap_or(0),
                    cfg.tags,
                ),
                None => (0, Vec::new()),
            };
            let holder = strata_holder(&record, &pool, &id);
            let port = holder.as_ref().and_then(|(_, port)| *port).unwrap_or(port);
            Some(pai_core::client::ServerProfileInfo {
                id,
                engine: Engine::Strata.name().to_string(),
                port,
                tags,
                instance: holder.map(|(instance, _)| instance),
            })
        })
        .collect()
}

/// The instance of Strata's `record` that runs the server profile `profile`, with the port its
/// section gives: the first section whose `InstanceProfile` names a profile of `pool` that names
/// `profile` as its `ServerProfile`. The rule of `paths::instance_server_profile` and
/// `paths::instance_address`, over Strata's two texts.
fn strata_holder(record: &str, pool: &str, profile: &str) -> Option<(String, Option<u16>)> {
    let valid = |key: Option<&String>| {
        key.map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty() && crate::paths::valid_instance_id(name))
    };
    let pool = pai_core::ini::parse_sections(pool);
    pai_core::ini::parse_sections(record)
        .into_iter()
        .find_map(|section| {
            let instance_profile = valid(section.keys.get("InstanceProfile"))?;
            let server = pool
                .iter()
                .find(|p| p.id == instance_profile)
                .and_then(|p| valid(p.keys.get("ServerProfile")))?;
            if server != profile {
                return None;
            }
            let port = section
                .keys
                .get("Port")
                .and_then(|s| s.trim().parse::<i32>().ok())
                .filter(|port| (1..=65535).contains(port))
                .and_then(|port| u16::try_from(port).ok());
            Some((section.id, port))
        })
}

/// The server profile `name`'s file in the config folder `dir`, the id rule of
/// `paths::instance_ini` applied: no name builds a path outside the folder.
fn server_profile_path(dir: &std::path::Path, name: &str) -> Option<std::path::PathBuf> {
    crate::paths::valid_instance_id(name).then(|| dir.join(format!("server@{name}.ini")))
}

/// The server profiles of a directory: each one its id and the keys of its
/// `[Server]` section.
type ServerProfileKeys = Vec<(String, Vec<(String, String)>)>;

/// Every server profile file of `dir`: its id and the keys of its `[Server]`
/// section, in the directory's order. A file or folder that cannot be read is
/// an error here; the server name verb reads it so. `ProfileNames` reads the
/// same files tolerantly, in its own scan.
fn server_profile_keys(dir: &std::path::Path) -> Result<ServerProfileKeys, ManagerError> {
    let io = |e: std::io::Error| ManagerError::Io(e.kind());
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(io)?.flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        if let Some(ConfigFile::ServerProfile(id)) = config_file(&file) {
            // A dangling link has no target to read, so it holds no name; any
            // other read failure is the caller's.
            let text = match std::fs::read_to_string(entry.path()) {
                Ok(text) => text,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(io(e)),
            };
            out.push((id, pai_core::ini::section_keys(&text, "Server")));
        }
    }
    Ok(out)
}

/// What a new instance profile is written from (N5): a new section running
/// `server_profile`, or a copy of the profile `from` with every entry or the
/// entries `carry` names.
enum NewInstance<'a> {
    Fresh {
        server_profile: &'a str,
    },
    Copy {
        from: &'a str,
        carry: Option<&'a [&'a str]>,
    },
}

/// The check a Strata server profile text meets on a save, a create and a copy alike:
/// `strata_cfg::server_from_ini` with the backends installed on this node.
fn check_strata_server_text(contents: &str) -> Result<(), ManagerError> {
    let install = crate::paths::strata_install_dir().ok_or_else(|| {
        ManagerError::Invalid(pai_core::checks::Refusal {
            key: "not-on-this-os",
            values: Vec::new(),
        })
    })?;
    let backends = crate::manager::strata_installed_backends(&install);
    let installed: Vec<&str> = backends.iter().map(String::as_str).collect();
    pai_core::strata_cfg::server_from_ini(contents, &installed)
        .map(|_| ())
        .map_err(ManagerError::Invalid)
}

/// A fresh Strata server profile (S6c): its `[Server]` section with every key of
/// `strata_cfg` as a commented hint, no secret and no llama.cpp key, the form of
/// the framework's own files. The name key is set by the caller when one is given.
const STRATA_SERVER_TEMPLATE: &str = r#"[Server]
; Name = <name>  ; the name a user sees, else the id
; Backend = <hip or cuda>  ; the backend package to run
; Parallel = <n>  ; requests served at once
; ShutdownTimeout = <seconds>  ; the wait for a stop before the kill
; AllowedHosts = <host,host>  ; the hosts allowed to call the server
; AnswerRoom = <on or off>  ; room kept for the answer
; ReasoningCloseRetry = <on or off>  ; retry a reasoning block left open
; Tags = <tag,tag>  ; metadata for the web UI, never a flag
"#;

/// What a new server profile file is written from (N5): a fresh render with the
/// port the create gives, or the bytes of the source profile with its name key
/// dropped (the copy).
enum NewServer<'a> {
    Fresh(Option<u16>),
    Copy(&'a str),
}

/// `text` with `name` set as the name key of `kind` in `section` (N3): the
/// rule of `pai_core::profile_ids::check_name`, then the name unique among the
/// display names of `others`, every other profile of the kind as its id and
/// its keys. The name is written as given, by one `set_key`, in place. The
/// three name verbs share it; the model one checks its own id rule first.
fn with_profile_name(
    text: &str,
    section: &str,
    kind: pai_core::profile_ids::Kind,
    name: &str,
    others: Vec<(String, Vec<(String, String)>)>,
) -> Result<String, ManagerError> {
    use pai_core::profile_ids::{check_name, check_names_unique, display_name, name_key};
    check_name(kind, name).map_err(ManagerError::Invalid)?;
    let taken = others.iter().map(|(id, keys)| display_name(keys, kind, id));
    check_names_unique(name, taken).map_err(ManagerError::Invalid)?;
    Ok(pai_core::ini::text::set_key(
        text,
        section,
        name_key(kind),
        name,
    ))
}

/// The pool text `text` as the rows the manager answers: each profile its id,
/// the server profile its section names (blank when it names none), and the
/// model profiles of its entry sections, in the file's own order. The rows
/// carry no revision: [`Manager::instance_profile`] answers the text of the
/// whole file, the pair a page sends back to a switch.
pub(super) fn profile_rows(text: &str) -> Vec<pai_core::client::InstanceProfileInfo> {
    pai_core::instance_profiles::parse(text)
        .into_iter()
        .map(|profile| pai_core::client::InstanceProfileInfo {
            id: profile.id,
            server_profile: profile.server_profile.unwrap_or_default(),
            entries: profile
                .entries
                .into_iter()
                .map(|entry| entry.model)
                .collect(),
            revision: String::new(),
        })
        .collect()
}

/// The first instance whose record section runs the instance profile
/// `profile`: the holder that keeps a profile from being deleted. The record is
/// walked in its own order, so a profile two instances run is named with the
/// first of them.
fn instance_profile_holder(record: &str, profile: &str) -> Option<String> {
    pai_core::ini::parse_sections(record)
        .into_iter()
        .find(|section| {
            section
                .keys
                .get(INSTANCE_PROFILE_KEY)
                .is_some_and(|held| held.trim() == profile)
        })
        .map(|section| section.id)
}

/// The instance whose record section carries the id `profile`: the profile of
/// an instance's own, the one the migration wrote for every instance from its
/// id (`migrate_model`). It is that instance's profile in the strongest sense,
/// so a delete of it is refused while the instance is listed, and the refusal
/// names the profile the instance runs today, which is what the caller has to
/// know to finish the job.
fn instance_owning_profile(record: &str, profile: &str) -> Option<String> {
    pai_core::ini::parse_sections(record)
        .into_iter()
        .find(|section| section.id == profile)
        .map(|section| section.id)
}

/// The text `text` with the section `section` cut out, every other byte kept
/// ([`pai_core::ini::text::delete_section`]). Every section cut through here is
/// one the parse of the same text listed under the `writing` lock, so a `None`
/// is a file that moved under the lock: the verb's own answer, as a read
/// failure is.
fn cut_section(text: &str, section: &str) -> Result<String, ManagerError> {
    pai_core::ini::text::delete_section(text, section)
        .ok_or(ManagerError::Io(std::io::ErrorKind::NotFound))
}

/// The raw text of one section `section` (a header line and the lines after
/// it) appended to the pool text `text` at the end, in the pool's own shape:
/// a blank line, the section, the file's line ending.
fn append_pool_section(text: &str, section: &str) -> String {
    let eol = pai_core::ini::detect_eol(text);
    let mut out = text.trim_end().to_string();
    out.push_str(eol);
    out.push_str(eol);
    out.push_str(section.trim_end_matches(['\r', '\n']));
    out.push_str(eol);
    out
}

/// The raw text of a section `body` with its header line rewritten to
/// `[name]`, in the header line's own line ending: the keys, comments and
/// order after the header are the source's, byte for byte.
fn renamed_section(body: &str, name: &str) -> String {
    match body.split_once('\n') {
        Some((line, rest)) => {
            let eol = if line.ends_with('\r') { "\r\n" } else { "\n" };
            format!("[{name}]{eol}{rest}")
        }
        None => format!("[{name}]"),
    }
}

/// The key `key` of the section `section` of the text `text`, trimmed, `None`
/// when the section is absent, the key is absent, or its value is blank.
pub(super) fn record_key(text: &str, section: &str, key: &str) -> Option<String> {
    pai_core::ini::section_keys(text, section)
        .into_iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// The model profile ids of the entry sections of the instance profile
/// `profile`: its `[<profile>/<m>]` sections, in the file's own order. The entry
/// sections ARE the model list, so this is the list of model profiles the
/// instance is given, and an empty list is an instance given nothing.
fn entry_models(profiles: &str, profile: &str) -> Vec<String> {
    let head = format!("{profile}/");
    pai_core::ini::parse_sections(profiles)
        .into_iter()
        .filter_map(|section| section.id.strip_prefix(&head).map(|id| id.to_string()))
        .collect()
}

/// The text of instance `id`'s render `models@<id>.ini`, from the pool `pool`
/// and the instance profile `profile` of the pool of profiles `profiles`: the
/// entry sections are the model profiles the instance is given, each one the
/// pool's section with the entry's placement and memory keys over it
/// (`ARCHITECTURE.md`, "Instance profiles", the placement and memory
/// amendment). The render of a ROCm instance carries the load rule of
/// `ARCHITECTURE.md` "ROCm instances load models with `load-mode = none`"
/// (GT5a), added by [`with_rocm_load_mode`]. `devices` is the instance's server
/// profile's `Devices`, the GPU bound every model section's `device` carries
/// ([`with_devices`]).
#[cfg(test)]
fn render_instance(
    id: &str,
    pool: &str,
    profiles: &str,
    profile: &str,
    devices: Option<&str>,
) -> String {
    render_instance_in(
        &crate::paths::engine_config_dir(),
        id,
        pool,
        profiles,
        profile,
        devices,
    )
}

/// [`render_instance`] with the ROCm rule read over the config folder `dir`.
fn render_instance_in(
    dir: &std::path::Path,
    id: &str,
    pool: &str,
    profiles: &str,
    profile: &str,
    devices: Option<&str>,
) -> String {
    let rendered = pai_core::assign::render_profile(pool, profiles, profile);
    let rendered = with_rocm_load_mode(dir, id, rendered);
    with_devices(&rendered, devices)
}

/// DV1: the server profile's `Devices` is the GPUs every model of the instance
/// may use, and the GPUs of a model that names none (`ARCHITECTURE.md`, "DV: a
/// server profile's `Devices` overrides each model's `device` unseen"). The
/// router's launch carries no `--device` (the router overlays its own argv on
/// every model profile and would move each onto the profile's first GPU), so
/// the render writes the bound itself: every model section of `rendered` gets
/// exactly one `device` line, the model's own pin (its own or the `[*]` one)
/// when [`pai_core::checks::devices_outside`] leaves it inside `Devices` (DV1b:
/// the rule of the entry save's bound, so the two agree; a `none` pin stays)
/// and [`pai_core::checks::device_list`] takes its shape, else `Devices`
/// itself: the render fails closed on a malformed legacy pin the entry save's
/// shape rule refuses (an empty entry, `none` beside a GPU, values llama-server
/// rejects), rendering it as `Devices` rather than keeping it, as the old
/// `pin_inside` did. A pin outside the set (saved before this change) renders as
/// `Devices`, so the bound holds whatever the pool says.
/// `devices` unset or blank leaves the render unchanged, byte for byte:
/// llama.cpp keeps its own default.
fn with_devices(rendered: &str, devices: Option<&str>) -> String {
    let Some(devices) = devices.map(str::trim).filter(|devices| !devices.is_empty()) else {
        return rendered.to_string();
    };
    let sections = pai_core::ini::parse_sections(rendered);
    // The `[*]` device: the pin a model that names none falls back to.
    let global_device = sections
        .iter()
        .find(|section| section.id == "*")
        .and_then(section_device);
    let mut out = rendered.to_string();
    for section in &sections {
        if section.id == "*" {
            continue;
        }
        let pin = section_device(section).or_else(|| global_device.clone());
        let effective = match &pin {
            Some(pin)
                if pai_core::checks::devices_outside(&format!("device = {pin}"), devices)
                    .is_none()
                    && pai_core::checks::device_list("device", pin).is_ok() =>
            {
                pin.clone()
            }
            _ => devices.to_string(),
        };
        out = pai_core::ini::text::set_key(&out, &section.id, "device", &effective);
    }
    out
}

/// The `device` value of a parsed section, in any letter case, `None` when the
/// section names none.
fn section_device(section: &pai_core::ini::Section) -> Option<String> {
    section
        .keys
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("device"))
        .map(|(_, value)| value.clone())
}

/// The record is in the new shape: every section of it names its instance
/// profile, the key the migration wrote in place of `ServerProfile`.
/// `pai_core::migrate_model` answers the record and the instance profiles
/// unchanged from that point on; the manager reads the same rule as the
/// leave-ahead of `assignments.ini` and `models.ini.disabled`, the two files the
/// new shape has no place for: the address an instance listens on sits in the
/// record before any server profile gives it up, so the two go once the record
/// is the migration's own. A record with no section names no instance to move:
/// migrated, and a stray `assignments.ini` is a file nothing reads.
fn record_is_migrated(record: &str) -> bool {
    pai_core::ini::parse_sections(record)
        .iter()
        .all(|section| section.keys.contains_key(INSTANCE_PROFILE_KEY))
}

/// The backup of a file the migration changes, `<name>.2.99.0` of `<name>`,
/// written once: a backup that is already there is kept as it is, so the
/// install's own text survives every later start, and a file that is not there
/// needs no backup of its own. `new` is the text this start writes for the
/// file, `None` when the start takes the file away: a file that already holds
/// what the start writes is left where it is, so no start backs up the new
/// shape as the install's own text (IP2 review D1). The copy goes to a temp
/// name and is renamed into place, so a start that dies mid-copy leaves no
/// truncated backup for the next start to keep as the install's text, and a
/// copy that fails leaves no entry at all (IP2 review D3). `suffix` names the
/// backup (`.2.99.0` for the start's own, `.pre-uuid` for the re-key's); the
/// copy is flushed to the disk before the rename, as the re-key's files need.
pub(super) fn ensure_backup(
    dir: &std::path::Path,
    name: &str,
    new: Option<&str>,
    suffix: &str,
) -> std::io::Result<()> {
    let backup = dir.join(format!("{name}{suffix}"));
    if backup.exists() {
        return Ok(());
    }
    let live = dir.join(name);
    let text = match std::fs::read_to_string(&live) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if Some(text.as_str()) == new {
        return Ok(());
    }
    let tmp = dir.join(format!("{name}{suffix}.tmp"));
    copy_synced(&live, &tmp)
        .and_then(|_| std::fs::rename(&tmp, &backup))
        .and_then(|_| sync_dir(dir))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
}

/// `from` copied to `to` with its permission bits, flushed to the disk before it
/// returns: the rename that follows must not outlive the bytes.
fn copy_synced(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    let meta = std::fs::metadata(from)?;
    let mut out = create_as(to, Some(&meta), 0o644)?;
    std::io::copy(&mut std::fs::File::open(from)?, &mut out)?;
    out.sync_all()
}

/// Creates `to` for writing, truncating a temp file a crash left behind, with the
/// mode of `like`, or `default_mode` when there is none. The mode is set whole
/// after the open, so the umask cannot narrow it and the file is never wider
/// than `like`. Windows keeps no mode bits: the file is created as it is.
pub(super) fn create_as(
    to: &std::path::Path,
    like: Option<&std::fs::Metadata>,
    default_mode: u32,
) -> std::io::Result<std::fs::File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mode = like.map_or(default_mode, |meta| meta.permissions().mode() & 0o777);
        let out = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(mode)
            .open(to)?;
        out.set_permissions(std::fs::Permissions::from_mode(mode))?;
        Ok(out)
    }
    #[cfg(not(unix))]
    {
        let _ = (like, default_mode);
        std::fs::File::create(to)
    }
}

/// Flushes the directory entry of a rename in `dir` to the disk, so the rename
/// outlives a crash (unix). The directory cannot be fsynced on Windows, so this
/// does nothing there; nothing is claimed about the durability of a rename there.
pub(super) fn sync_dir(dir: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::fs::File::open(dir)?.sync_all()
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Ok(())
    }
}

/// The text of the file `name` of the engine's config folder, an empty text when
/// the file is missing. `None` when the read failed for any other reason, the
/// reason answered in `failures`: a tree that cannot be read is left as it
/// stands, and the start says so.
fn read_tree(
    dir: &std::path::Path,
    name: &str,
    failures: &mut Vec<MigrationFailure>,
) -> Option<String> {
    match std::fs::read_to_string(dir.join(name)) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(String::new()),
        Err(e) => {
            failures.push(MigrationFailure {
                name: name.to_string(),
                error: e.kind(),
            });
            None
        }
    }
}

/// One migrated file, written as a served file: the writer of
/// [`Manager::write_file`], so a migrated file keeps the mode of the file it
/// replaces, and the group of an instance file. A file whose bytes already
/// match is skipped: the migration is idempotent, so a start of a migrated
/// tree rewrites nothing, and a file the start does not change keeps its own
/// mtime (IP2 review D1). A write that failed is answered in `failures`, in
/// order with the rest.
fn write_migrated(
    dir: &std::path::Path,
    file: &ConfigFile,
    name: &str,
    text: &str,
    group: &dyn FileGroup,
    failures: &mut Vec<MigrationFailure>,
) {
    if std::fs::read_to_string(dir.join(name)).is_ok_and(|now| now == text) {
        return;
    }
    if let Err(e) = write_served_file(&dir.join(name), file, text, group) {
        failures.push(MigrationFailure {
            name: name.to_string(),
            error: e.kind(),
        });
    }
}

/// The server profile names the instances run, each one once, in name order:
/// the files the migration takes its address out of. The names are the rule the
/// launch reads (`paths::instance_server_profile`): the `ServerProfile` of the
/// record's own section while the record is unmigrated, and from the migration
/// on the `ServerProfile` of the instance profile the record names, so a tree
/// that stopped with the record written still names the profiles it has to
/// strip (IP2 review D4a).
fn server_profile_names() -> Vec<String> {
    let mut names: Vec<String> = pai_core::paths::instance_ids()
        .iter()
        .filter_map(|id| crate::paths::instance_server_profile(id))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The text of instance `id`'s render `models@<id>.ini`, from the pool pair and
/// the model list the instance is given: what the checks judge. From the model
/// data model the entry sections of the instance profile ARE that list, so
/// [`assignment_of`] reads the record and `instance-profiles.ini` and answers
/// them spelled as `assignments.ini` spelled them; before the migration that
/// file answers the instance's section as it stands. The render of a ROCm
/// instance carries the load rule of `ARCHITECTURE.md` "ROCm instances load
/// models with `load-mode = none`" (GT5a), added by [`with_rocm_load_mode`].
#[cfg(test)]
fn render_of(id: &str, enabled: &str, disabled: &str) -> String {
    render_of_in(&crate::paths::engine_config_dir(), id, enabled, disabled)
}

/// [`render_of`] over the config folder `dir`.
fn render_of_in(dir: &std::path::Path, id: &str, enabled: &str, disabled: &str) -> String {
    with_rocm_load_mode(
        dir,
        id,
        pai_core::assign::render(enabled, disabled, assignment_of(dir, id).as_deref()),
    )
}

/// The model list of instance `id`, spelled as `assignments.ini` spells it: a
/// `[<id>]` section with one `on` key per model profile the instance is given.
/// The entry sections of the instance profile the record names are that list
/// (`ARCHITECTURE.md`, "Instance profiles", the placement and memory
/// amendment), no entry included, which is an instance given nothing. A record
/// the migration has not written names no instance profile, and `assignments`
/// answers the instance's section as it stands; a record with no section for
/// `id` is an instance given nothing too.
fn assignment_text(record: &str, profiles: &str, assignments: &str, id: &str) -> Option<String> {
    if let Some(profile) = instance_profile_of(record, id) {
        let mut text = format!("[{id}]\n");
        for model in entry_models(profiles, &profile) {
            text.push_str(&format!("{model} = on\n"));
        }
        return Some(text);
    }
    pai_core::ini::text::section_text(assignments, id)
}

/// The three files the model lists are read from: the record, the instance
/// profile pool, and `assignments.ini`. A file that is not there is an empty one.
fn assignment_files(dir: &std::path::Path) -> (String, String, String) {
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
    (
        read(INSTANCES_FILE),
        read(INSTANCE_PROFILES_FILE),
        read(ASSIGNMENTS_FILE),
    )
}

/// [`assignment_text`] over the files of the config folder `dir`.
fn assignment_of(dir: &std::path::Path, id: &str) -> Option<String> {
    let (record, profiles, assignments) = assignment_files(dir);
    assignment_text(&record, &profiles, &assignments, id)
}

/// Every instance's model list as one `assignments.ini`: [`assignment_text`] for
/// each section of the record, in the record's own order. The checks that judge
/// every instance's render take the model list in this shape, so they read the
/// entry sections of the instance profiles from the migration on, and the file
/// itself before it.
fn assignments_all(dir: &std::path::Path) -> String {
    let (record, profiles, assignments) = assignment_files(dir);
    let mut text = String::new();
    for section in pai_core::ini::parse_sections(&record) {
        if let Some(assignment) = assignment_text(&record, &profiles, &assignments, &section.id) {
            text.push_str(&assignment);
        }
    }
    text
}

/// The render `text` of instance `id`, with `load-mode = none` in its `[*]`
/// section when that section carries no `load-mode` of its own
/// (`ARCHITECTURE.md` "ROCm instances load models with `load-mode = none`",
/// slice GT5a): on ROCm an mmapped model's weights are pinned by the runtime,
/// and `none` loads them without that. The line lives in the render alone: the
/// pool files are never written, so a profile moved to a non-ROCm instance
/// loses it and the pages keep showing the pool's own value. An explicit pool
/// `[*]` value is copied as it is, and a model section's own key is left
/// alone: llama-server puts a model section over `[*]`, and the launch passes
/// no `--load-mode` (`launch.rs` keeps the key per preset, so the command line
/// never overrides a profile's choice). Linux only: every other system's
/// render is unchanged.
#[cfg(target_os = "linux")]
fn with_rocm_load_mode(dir: &std::path::Path, id: &str, text: String) -> String {
    if !instance_is_rocm(dir, id) || render_has_load_mode(&text) {
        return text;
    }
    if pai_core::ini::text::section_text(&text, "*").is_some() {
        return pai_core::ini::text::set_key(&text, "*", "load-mode", "none");
    }
    // The pool has no `[*]`: the render opens one after its header line, where
    // the pool's own `[*]` sits when it has one, in the render's line ending
    // and with the blank line that separates two sections.
    let eol = pai_core::ini::detect_eol(&text);
    let head = text.find('\n').map(|i| i + 1).unwrap_or(text.len());
    format!(
        "{}[*]{eol}load-mode = none{eol}{eol}{}",
        &text[..head],
        &text[head..]
    )
}

/// The same render on the other systems, unchanged
/// (`ARCHITECTURE.md`, the section above): the rule is Linux's.
#[cfg(not(target_os = "linux"))]
fn with_rocm_load_mode(_dir: &std::path::Path, _id: &str, text: String) -> String {
    text
}

/// Whether the render `text` carries a `load-mode` in its `[*]` section: the
/// pool's own value, copied byte for byte by `pai_core::assign::render`, is
/// kept as it stands. A key in any letter case, the way the reader reads one.
#[cfg(target_os = "linux")]
fn render_has_load_mode(text: &str) -> bool {
    pai_core::ini::parse_sections(text)
        .into_iter()
        .find(|section| section.id == "*")
        .map(|section| {
            section
                .keys
                .iter()
                .any(|(key, _)| key.eq_ignore_ascii_case("load-mode"))
        })
        .unwrap_or(false)
}

/// Whether instance `id` is a ROCm instance (`ARCHITECTURE.md`, the section
/// above): its server profile's `Devices` names a device whose backend is
/// `rocm`, or leaves `Devices` unset (every card of the node, the reading of
/// [`instance_devices`]) while the engine's installed backends hold `rocm`.
/// `Devices = none` (a CPU-only profile) and a list of only Vulkan or CUDA
/// cards are not. The engine's own device probe is not asked: it spawns the
/// engine at every render, for an answer these two files already give.
#[cfg(target_os = "linux")]
fn instance_is_rocm(dir: &std::path::Path, id: &str) -> bool {
    let devices = instance_devices(dir, id);
    if devices.is_empty() {
        return engine_has_rocm(dir);
    }
    devices
        .split(',')
        .any(|device| pai_core::devices::backend_of(device) == "rocm")
}

/// Whether the engine installed on this node has a `rocm` runtime: the version
/// files of its package (`pai_core::versions::installed`, one `llama.cpp-<name>`
/// file per runtime), the same read the web UI's node page makes
/// ([`pai_core::bff_cfg::versions_dir`]). Where the install ships no such
/// folder (a tree build, and a test redirecting the data root) the files are
/// read beside the pool files.
#[cfg(target_os = "linux")]
fn engine_has_rocm(config: &std::path::Path) -> bool {
    let dir = pai_core::bff_cfg::versions_dir().unwrap_or_else(|| config.join("versions"));
    let runtimes = pai_core::bff_cfg::runtimes_dir();
    pai_core::versions::installed(&dir, runtimes.as_deref())
        .into_iter()
        .filter(|engine| engine.engine == "llama.cpp")
        .flat_map(|engine| engine.backends)
        .any(|backend| backend.name == "rocm")
}

/// Whether the pool `text` holds a model profile named `id` exactly, letter case
/// included; the global section `[*]` is none. This is the manager's own input rule for a Shadow's original: the
/// name an add stores verbatim as `same-as` must be the header as written. It
/// makes no claim about other readers, which find a section ignoring case.
fn pool_names_exactly(text: &str, id: &str) -> bool {
    pai_core::ini::parse_sections(text)
        .iter()
        .any(|section| section.id == id && id != "*")
}

/// Whether the instance profile pool `text` holds `id` as a profile or as the
/// id of an entry (a Shadow's id), ignoring letter case: the ids a draw of a
/// node-wide id skips.
fn profiles_hold(text: &str, id: &str) -> bool {
    pai_core::instance_profiles::parse(text)
        .iter()
        .any(|profile| {
            profile.id.eq_ignore_ascii_case(id)
                || profile
                    .entries
                    .iter()
                    .any(|entry| entry.model.eq_ignore_ascii_case(id))
        })
}

/// The names a new Shadow of the instance profile `profile` in `text` must not
/// take: its entries' ids, their originals and the Shadows' display names. The
/// entry `left_out` (a rename's own entry) is no name it must not take.
pub(super) fn profile_shadow_names(
    text: &str,
    profile: &str,
    left_out: Option<&str>,
) -> Vec<String> {
    pai_core::instance_profiles::parse(text)
        .into_iter()
        .filter(|found| found.id == profile)
        .flat_map(|found| found.entries)
        .filter(|entry| left_out != Some(entry.model.as_str()))
        .flat_map(|entry| {
            // A new Shadow's name is no entry id the profile holds nor an
            // original it holds (STEP 31 R3), beside the Shadows' names.
            [Some(entry.model), entry.same_as, entry.name]
                .into_iter()
                .flatten()
        })
        .collect()
}

/// The keys a Shadow's entry holds that a save never takes from the caller:
/// its `same-as` and its name.
fn is_reserved_entry_key(key: &str) -> bool {
    key.eq_ignore_ascii_case(pai_core::instance_profiles::SAME_AS)
        || key.eq_ignore_ascii_case(pai_core::instance_profiles::ENABLED)
        || pai_core::profile_ids::is_name_key(key)
}

/// The Shadows of the model profile `model` in the pool text `text`, as (instance
/// profile id, Shadow id, display name), in the pool's order.
pub(super) fn shadows_of_model(text: &str, model: &str) -> Vec<(String, String, String)> {
    pai_core::instance_profiles::parse(text)
        .into_iter()
        .flat_map(|profile| {
            let id = profile.id.clone();
            profile
                .entries
                .into_iter()
                .filter(|entry| {
                    entry
                        .same_as
                        .as_deref()
                        .is_some_and(|same| same.eq_ignore_ascii_case(model))
                })
                .map(move |entry| (id.clone(), entry.model, entry.name.unwrap_or_default()))
        })
        .collect()
}

/// The render of instance `id` over the record `record`: the entry sections of
/// the instance profile the record names, once the migration has written one,
/// and the pool pair cut by `assignments.ini` before that.
fn render_of_id(dir: &std::path::Path, id: &str, record: &str) -> String {
    let pool = models_view(
        Engine::LlamaCpp,
        &std::fs::read_to_string(dir.join("models.ini")).unwrap_or_default(),
    );
    match instance_profile_of(record, id) {
        Some(profile) => {
            // DV1: the instance's server profile's `Devices`, read as the
            // launch reads it: the file `paths::instance_server_profile`
            // resolves, its `[Server] Devices` as `server_cfg` reads it (a
            // blank or missing key is unset). The render writes it as every
            // model section's `device` bound ([`with_devices`]).
            let devices = profile_file_in(dir, id)
                .and_then(|file| std::fs::read_to_string(file).ok())
                .and_then(|contents| crate::server_cfg::from_text(&contents).devices);
            render_instance_in(
                dir,
                id,
                &pool,
                &std::fs::read_to_string(dir.join(INSTANCE_PROFILES_FILE)).unwrap_or_default(),
                &profile,
                devices.as_deref(),
            )
        }
        None => render_of_in(
            dir,
            id,
            &pool,
            &std::fs::read_to_string(dir.join(MODELS_DISABLED_FILE)).unwrap_or_default(),
        ),
    }
}

/// M8: whether the server profile of instance `id` sets `StateDir` itself, read
/// from the record and the profile files on disk: the re-key asks it before the
/// commit, while the section still holds `id`.
fn profile_sets_state_dir(id: &str) -> bool {
    crate::paths::instance_server_profile(id)
        .and_then(|name| crate::paths::instance_ini(&name))
        .and_then(|file| std::fs::read_to_string(file).ok())
        .is_some_and(|text| crate::server_cfg::from_text(&text).state_dir.is_some())
}

/// M8: copies the pair of instance `old` to `new` byte for byte, `models@` and
/// `launch@` each under the name its instance path gives. An old file that is
/// not there is not copied; a new one already there is rewritten with the old
/// bytes (a resumed run), the file written as [`write_served_file`] writes a
/// served file. Run under `writing` by `rekey_all`, so it takes no lock.
fn rekey_copy(
    group: &dyn FileGroup,
    dir: &std::path::Path,
    old: &str,
    new: &str,
) -> std::io::Result<()> {
    let pair = |id: &str| {
        let (Some(models), Some(launch)) = (
            crate::paths::instance_models_in(dir, id),
            crate::launch::instance_launch_ini_in(dir, id),
        ) else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "the instance id names no pair",
            ));
        };
        Ok([
            (models, ConfigFile::Models),
            (launch, ConfigFile::ServerProfile(id.to_string())),
        ])
    };
    for ((from, _), (to, file)) in pair(old)?.into_iter().zip(pair(new)?) {
        if !from.exists() {
            continue;
        }
        write_served_file(&to, &file, &std::fs::read_to_string(&from)?, group)?;
    }
    Ok(())
}

/// The text of `launch@<id>.ini`: the server config instance `id` launches
/// with, the profile its record resolves with the record's host and port over it
/// (`instance_cfg`, the same `launch::with_record_address` the launch reads, L1:
/// the launch and the render name the same address). BL3: the record's bind
/// choice rides the launch file as its `Bind` line, canonical, the one place
/// the choice is written outside the record (ARCHITECTURE.md "Bind addresses
/// as a choice, and a dynamic port": rendered only into the launch, never
/// into a server profile), so the launch resolves it into its `--host`
/// literals ([`pai_core::bind::llama_host`]) and the pair digest moves when
/// the choice or the port moves, never for the dynamic flag, which is no
/// launch byte. A record that cannot be read reads as an empty one, and a
/// section with no `Bind` renders as it always did. `None` when the record
/// names no profile, or names one the engine has no readable file for: the
/// pass writes no launch for that instance.
#[cfg(test)]
fn launch_render(id: &str) -> Option<String> {
    launch_render_in(&crate::paths::engine_config_dir(), id)
}

/// [`launch_render`] over the config folder `dir`.
fn launch_render_in(dir: &std::path::Path, id: &str) -> Option<String> {
    let text = crate::server_cfg::render_for(&instance_cfg_in(dir, id)?, true);
    let record = read_record(&dir.join(INSTANCES_FILE)).unwrap_or_default();
    match record_key(&record, id, "Bind") {
        Some(bind) => {
            // The canonical spelling of the choice; a value the grammar
            // refuses (a hand edit) rides as it stands, and the launch
            // resolves nothing from it.
            let canonical = pai_core::bind::parse(&bind)
                .map(|bind| pai_core::bind::canonical(&bind))
                .unwrap_or(bind);
            Some(pai_core::ini::text::set_key(
                &text, "Server", "Bind", &canonical,
            ))
        }
        None => Some(text),
    }
}

/// Whether the pair files of instance `id` are the ones its launch recorded in `applied`.
fn applied_stands(dir: &std::path::Path, id: &str) -> bool {
    applied_digest(id).is_some_and(|applied| pair_digest_in(dir, id) == Some(applied))
}

/// The models render to hold where the file reads `old` and the pass gives `new`: `old` when they
/// differ in blank lines alone. For a file [`applied_stands`] holds: the record is a digest of its
/// bytes, so rewriting them for a separator of the pool would read as a restart pending.
fn keep_blank_lines(old: &str, new: String) -> String {
    fn lines(text: &str) -> impl Iterator<Item = &str> {
        text.split_inclusive('\n')
            .filter(|line| !line.trim().is_empty())
    }
    if lines(old).eq(lines(&new)) {
        old.to_string()
    } else {
        new
    }
}

/// Whether the pair files of instance `id` already hold `pair` (the render and
/// the launch the pass gives): a pair that stands is written by no pass, changes
/// no byte and no mtime, and is the instance converged (IP3c). A launch with
/// nothing to write, and an id with no file of its own, put nothing of
/// themselves into the pair.
fn pair_stands(dir: &std::path::Path, id: &str, pair: &(String, Option<String>)) -> bool {
    let on_disk =
        |path: Option<std::path::PathBuf>| path.and_then(|path| std::fs::read_to_string(path).ok());
    let launch = on_disk(crate::launch::instance_launch_ini_in(dir, id));
    on_disk(crate::paths::instance_models_in(dir, id)).as_deref() == Some(pair.0.as_str())
        && match &pair.1 {
            Some(want) => launch.as_deref() == Some(want.as_str()),
            None => true,
        }
}

/// Whether the start may run [`Manager::migrate_neutral`]: not over a failed step 1, re-key or
/// Shadow migration, or the record would be keyed by names a later start changes.
fn neutral_migration_may_run(
    step1_failed: bool,
    rekey_failed: bool,
    shadows_migrated: bool,
) -> bool {
    !step1_failed && !rekey_failed && shadows_migrated
}

/// The re-stamp of an `applied` file, in place, never a rename: the instance's own account owns
/// the file and its folder, and the manager writes as root. So only a regular file that is there
/// is written, never through a link, and a FIFO is not waited for.
fn restamp_applied(file: &std::path::Path, text: &str) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write as _;
        let mut out = open_applied(file, nix::fcntl::OFlag::O_WRONLY)?;
        out.set_len(0)?;
        out.write_all(text.as_bytes())
    }
    #[cfg(not(unix))]
    {
        std::fs::write(file, text)
    }
}

/// `path` opened with `access`, when it is a regular file and no link; never blocks.
#[cfg(unix)]
fn open_applied(
    path: &std::path::Path,
    access: nix::fcntl::OFlag,
) -> std::io::Result<std::fs::File> {
    use nix::fcntl::{open, OFlag};
    let flags = access | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC;
    let file = std::fs::File::from(open(path, flags, nix::sys::stat::Mode::empty())?);
    if !file.metadata()?.is_file() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    Ok(file)
}

/// The file a launched instance records the pair it started with in: `applied`
/// in its own state folder, which the instance's account writes and the manager
/// reads (`ARCHITECTURE.md` "Convergence", IP3c).
pub const APPLIED_FILE: &str = "applied";

/// `applied` in the state folder of instance `id`. None for an invalid id.
pub fn applied_file(id: &str) -> Option<std::path::PathBuf> {
    crate::paths::valid_instance_id(id).then(|| {
        crate::paths::instance_state_dir()
            .join(id)
            .join(APPLIED_FILE)
    })
}

/// [`applied_file`] in the state folder of `engine`'s instance `id`.
pub fn applied_file_of(engine: pai_core::engine::Engine, id: &str) -> Option<std::path::PathBuf> {
    crate::paths::instance_state_of(engine, id).map(|state| state.join(APPLIED_FILE))
}

/// The text of an `applied` record: the digest on line 1, the host the engine is passed on line 2
/// and the port on line 3 (13f), the shape both engines' launches write.
pub(crate) fn applied_text(digest: &str, host: &str, port: &str) -> String {
    format!("{digest}\n{host}\n{port}\n")
}

/// The text of `applied` of instance `id`, opened without following a link: the file belongs to
/// the instance's own account, and the manager reads it as root. `None` on any miss.
pub(super) fn read_applied(engine: pai_core::engine::Engine, id: &str) -> Option<String> {
    let path = applied_file_of(engine, id)?;
    #[cfg(unix)]
    {
        read_capped(open_applied(&path, nix::fcntl::OFlag::O_RDONLY).ok()?)
    }
    #[cfg(not(unix))]
    {
        read_capped(std::fs::File::open(path).ok()?)
    }
}

/// The largest `applied` that is read, a longer one refused: it belongs to the
/// instance's account.
const APPLIED_MAX: u64 = 64 * 1024;

fn read_capped(file: std::fs::File) -> Option<String> {
    use std::io::Read as _;
    let mut text = String::new();
    file.take(APPLIED_MAX + 1).read_to_string(&mut text).ok()?;
    (text.len() as u64 <= APPLIED_MAX).then_some(text)
}

/// `serves@<id>.txt` in the engine's config folder `dir`: who the pair of
/// llama.cpp instance `id` is (DATA-MODEL.md). No part of the pair's digest,
/// and read by no engine.
pub(super) fn serves_file(dir: &std::path::Path, id: &str) -> std::path::PathBuf {
    dir.join(format!("serves@{id}.txt"))
}

/// Writes [`serves_file`] for the pair of `id` that is on disk, when its text
/// differs.
fn write_serves(
    dir: &std::path::Path,
    id: &str,
    profile: &str,
    served: &ServedProfiles,
    group: &dyn FileGroup,
) -> std::io::Result<()> {
    let Some(digest) = pair_digest_in(dir, id) else {
        return Ok(());
    };
    let read = |path: Option<std::path::PathBuf>| {
        path.and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default()
    };
    let text = serves_text(
        &digest,
        &read(crate::paths::instance_models_in(dir, id)),
        &read(crate::launch::instance_launch_ini_in(dir, id)),
        profile,
        served,
    );
    let file = serves_file(dir, id);
    if std::fs::read_to_string(&file).is_ok_and(|held| held == text) {
        return Ok(());
    }
    write_served_file(&file, &ConfigFile::Models, &text, group)
}

/// The digest of the inputs a start of Strata instance `id` would run with now
/// (`ARCHITECTURE.md` (10), "The drift read of a Strata row"): `inputs_digest` of what the launch's
/// own gather reads, the host resolved over `interfaces` as the launch resolves it, with no wait.
/// `None` when the gather misses (no install folder, a file that does not read, a backend not
/// installed, a `Bind` resolving to no address): a row the manager cannot judge.
pub(super) fn strata_inputs_now(
    id: &str,
    interfaces: &[pai_core::bind::Interface],
) -> Option<String> {
    use pai_core::{bind, strata_cfg};
    let gathered = super::strata_gather(id).ok()?;
    let choice = bind::parse(&gathered.bind_text).ok()?;
    strata_cfg::check_one_address(&gathered.bind_text, interfaces).ok()?;
    let host = bind::resolve(&choice, interfaces)
        .first()
        .map(ToString::to_string)?;
    let state = crate::paths::instance_state_of(Engine::Strata, id)?;
    Some(strata_cfg::inputs_digest(&strata_cfg::RunInputs {
        id,
        server: &gathered.server,
        host: &host,
        port: gathered.port,
        original_id: &gathered.original,
        profile: &gathered.profile,
        shadow: &gathered.shadow_keys,
        models: &gathered.models,
        install: &gathered.install,
        state: &state,
    }))
}

/// Whether a start of Strata instance `id` would run other inputs than the running engine started
/// with: the digest on line 1 of `applied` against [`strata_inputs_now`]. No `applied` reads true;
/// a gather that misses reads false. Ungated by the unit's state; the row of `instances()` shows it
/// only while the unit is Active (PR1).
fn strata_pending_restart(id: &str, interfaces: &[pai_core::bind::Interface]) -> bool {
    strata_inputs_now(id, interfaces).is_some_and(|now| {
        applied_digest_of(pai_core::engine::Engine::Strata, id).is_none_or(|applied| applied != now)
    })
}

/// [`strata_pending_restart`] with a record required: an instance that never recorded `applied`
/// applied nothing, so no write moved it.
fn strata_moved(id: &str, interfaces: &[pai_core::bind::Interface]) -> bool {
    strata_inputs_now(id, interfaces)
        .zip(applied_digest_of(pai_core::engine::Engine::Strata, id))
        .is_some_and(|(now, applied)| applied != now)
}

/// The digest of the pair instance `id` applies: the bytes of `models@<id>.ini`
/// followed by those of `launch@<id>.ini`, SHA-256 in lowercase hex. The shape
/// IP3d's reconcile digest keeps. None when either file cannot be read.
pub fn pair_digest(id: &str) -> Option<String> {
    pair_digest_in(&crate::paths::engine_config_dir(), id)
}

/// [`pair_digest`] over the config folder `dir`.
pub(super) fn pair_digest_in(dir: &std::path::Path, id: &str) -> Option<String> {
    let models = std::fs::read(crate::paths::instance_models_in(dir, id)?).ok()?;
    let launch = std::fs::read(crate::launch::instance_launch_ini_in(dir, id)?).unwrap_or_default();
    Some(digest_of(&models, &launch))
}

/// The digest of a pair: the models render's bytes then the launch's.
fn digest_of(models: &[u8], launch: &[u8]) -> String {
    let mut digest = Sha256::new();
    digest.update(models);
    digest.update(launch);
    hex(&digest.finalize())
}

/// The digest the last launch of instance `id` recorded, as lowercase hex:
/// the first line of `applied` only, the address lines beside it (13f) no
/// part of the digest, so a one-line file of an earlier install reads the
/// same. None when there is no record.
pub fn applied_digest(id: &str) -> Option<String> {
    applied_digest_of(pai_core::engine::Engine::LlamaCpp, id)
}

/// [`applied_digest`] of `engine`'s instance `id`.
pub(super) fn applied_digest_of(engine: pai_core::engine::Engine, id: &str) -> Option<String> {
    let text = read_applied(engine, id)?;
    let hex = text.lines().next()?.trim().to_ascii_lowercase();
    (!hex.is_empty()).then_some(hex)
}

/// The address the launch of instance `id` passes to the engine, read from
/// its launch render: the host and the port (13f). A `Bind` choice resolves
/// over the machine's interfaces, the launch's own resolution
/// (`pai_core::bind::machine_interfaces`), and the line is the first address
/// it resolves to; otherwise the section's first `Hostname` entry as written,
/// a literal or a name. The port is the render's `Port`, the drawn one for a
/// Dynamic port. `None` when the render cannot be read or holds no address:
/// the record keeps the digest alone ([`write_applied`]).
fn launched_address(dir: &std::path::Path, id: &str) -> Option<(String, String)> {
    let text = std::fs::read_to_string(crate::launch::instance_launch_ini_in(dir, id)?).ok()?;
    let host = match record_key(&text, "Server", "Bind") {
        Some(bind) => {
            let bind = pai_core::bind::parse(&bind).ok()?;
            pai_core::bind::resolve(&bind, &pai_core::bind::machine_interfaces())
                .first()
                .map(ToString::to_string)?
        }
        None => {
            let entry = record_key(&text, "Server", "Hostname")?;
            crate::net_ifaces::parse_hosts(&entry).into_iter().next()?
        }
    };
    let port = record_key(&text, "Server", "Port")?;
    Some((host, port))
}

/// Records the pair the launch of instance `id` starts with: the digest of its
/// rendered pair, and beside it the address the launch passes, the host on
/// line 2 and the port on line 3 (13f, `ARCHITECTURE.md` "The address of an
/// instance pending restart"), in `applied` under the instance's state folder.
/// The write is fail-soft twice over: a render that cannot be read or holds no
/// address keeps the record to the digest alone, one line logged, and the
/// launch reports a failure and starts anyway, because the file belongs to the
/// instance's own account, and a node where that account cannot write it has
/// no drift to report, which is no reason to refuse a launch (`ARCHITECTURE.md`
/// "Convergence", IP3c).
pub fn write_applied(id: &str) -> std::io::Result<()> {
    write_applied_in(&crate::paths::engine_config_dir(), id)
}

/// [`write_applied`], and the launch line of `ARCHITECTURE.md` (11)(a) to `out`.
pub fn announce_applied(id: &str, out: &mut dyn std::io::Write) -> std::io::Result<()> {
    say_line(out, &llama_launch(id));
    write_applied_in(&crate::paths::engine_config_dir(), id)
}

/// The launch line of the llama.cpp instance `id` for its log file, with the
/// time of the launch in microseconds: a file's lines carry none (`ARCHITECTURE.md`,
/// "The observer on Windows", (5)).
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn say_launch_at(id: &str, at_us: u64, out: &mut dyn std::io::Write) {
    let mut line = llama_launch(id);
    line["at"] = at_us.into();
    say_line(out, &line);
}

/// What the launch line of the llama.cpp instance `id` says.
fn llama_launch(id: &str) -> serde_json::Value {
    let dir = crate::paths::engine_config_dir();
    let models =
        pair_digest_in(&dir, id).map_or_else(String::new, |digest| served_lines(&dir, id, &digest));
    let render = crate::paths::instance_models_in(&dir, id)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default();
    launch_said(Engine::LlamaCpp, &models, |name| {
        pai_core::gateway_cfg::model_use(&render, name)
    })
}

/// [`write_strata_applied`], and the launch line of `ARCHITECTURE.md` (11)(a) to `out`.
pub fn announce_strata_applied(
    id: &str,
    digest: &str,
    host: &str,
    port: u16,
    model_line: &str,
    at_us: Option<u64>,
    out: &mut dyn std::io::Write,
) -> std::io::Result<()> {
    let mut line = launch_said(Engine::Strata, model_line, |_| "text");
    // Where the line goes to a file (Windows), whose lines carry no time of their own.
    if let Some(at_us) = at_us {
        line["at"] = at_us.into();
    }
    say_line(out, &line);
    write_strata_applied(id, digest, host, port, model_line)
}

/// The launch line: what the speeds' history needs to name the lines of this
/// run of the engine.
fn launch_said(
    engine: Engine,
    models: &str,
    usage: impl Fn(&str) -> &'static str,
) -> serde_json::Value {
    let models: Vec<serde_json::Value> = named_models(models)
        .into_iter()
        .map(|m| {
            serde_json::json!({"config": m.config, "settings": m.settings, "use": usage(&m.name),
                "name": m.name})
        })
        .collect();
    let mut line = serde_json::json!({"event": "launch", "models": models});
    if let Some(version) = engine_version(engine) {
        line["version"] = version.into();
    }
    line
}

/// A line that cannot be written is no reason to refuse a launch.
fn say_line(out: &mut dyn std::io::Write, line: &serde_json::Value) {
    let _ = writeln!(out, "{line}").and_then(|()| out.flush());
}

/// The `model` lines of `serves@<id>.txt` when it names the pair `digest`,
/// else nothing.
fn served_lines(dir: &std::path::Path, id: &str, digest: &str) -> String {
    let serves = std::fs::read_to_string(serves_file(dir, id)).unwrap_or_default();
    serves
        .split_once('\n')
        .filter(|(first, _)| *first == digest)
        .map_or_else(String::new, |(_, lines)| lines.to_string())
}

/// [`write_applied`] reading the pair from the config folder `dir`.
fn write_applied_in(dir: &std::path::Path, id: &str) -> std::io::Result<()> {
    let (file, digest) = applied_file(id)
        .zip(pair_digest_in(dir, id))
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))?;
    // What names this launch in the speeds' history: the engine's version, and
    // the models of the pair when `serves@` is of this very pair.
    let names = named(Engine::LlamaCpp, &served_lines(dir, id, &digest));
    let text = match launched_address(dir, id) {
        Some((host, port)) => applied_text(&digest, &host, &port) + &names,
        None => {
            eprintln!("{}", super::applied_no_address_note(id));
            // The address lines stay, empty, before the names.
            if names.is_empty() {
                digest
            } else {
                applied_text(&digest, "", "") + &names
            }
        }
    };
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&file, text)
}

/// Records what the launch of Strata instance `id` starts with, in `applied` under the instance's
/// state folder: the digest of the launch's inputs (`strata_cfg::inputs_digest`), the host and the
/// port the launch passes to the engine, as [`write_applied`] writes them for llama.cpp. The caller
/// logs a failure and starts the engine anyway.
pub fn write_strata_applied(
    id: &str,
    digest: &str,
    host: &str,
    port: u16,
    model_line: &str,
) -> std::io::Result<()> {
    let file = applied_file_of(pai_core::engine::Engine::Strata, id)
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))?;

    let text = applied_text(digest, host, &port.to_string()) + &named(Engine::Strata, model_line);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&file, text)
}

/// The lines `applied` holds after the address: the installed version of
/// `engine` and the `model` lines.
fn named(engine: Engine, models: &str) -> String {
    let version = engine_version(engine).map_or_else(String::new, |v| format!("version {v}\n"));
    version + models
}

/// The lowercase hex of the digest bytes, the shape every digest file carries.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// One instance a render pass refused: the instance, and the keyed check that
/// stopped its pair, with the arguments that check carried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotConverged {
    pub instance: String,
    pub key: String,
    pub args: Vec<String>,
}

/// What a save that re-renders answers (`ARCHITECTURE.md` "Convergence", IP3c):
/// the instances the save moved, and the instances it leaves not converged. The
/// first are the ones the page offers a restart to, the second the ones whose
/// pair the save's render refused, each with that refusal's key, beside them.
/// Both are derived from the files the save left, never kept, the way the rows
/// of `instances` are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Affected {
    pub running: Vec<String>,
    pub not_converged: Vec<NotConverged>,
}

/// The render pass's refusals as the answer's rows, in the pass's order.
fn not_converged_of(pass: &[(String, pai_core::checks::Refusal)]) -> Vec<NotConverged> {
    pass.iter()
        .map(|(id, refusal)| NotConverged {
            instance: id.clone(),
            key: refusal.key.to_string(),
            args: refusal.values.clone(),
        })
        .collect()
}

/// The (model profile, key, device) triples of the render `render` naming a GPU
/// outside the `Devices` value `devices`, in the render's order: every section
/// of the render's own, the `*` global section skipped, judged by
/// [`pai_core::checks::devices_outside`] on the section's device key lines, the
/// `override-tensor` rule line with them (J1, the key on the web), with the
/// render's `[*]` lines before them, the way llama.cpp cascades the global
/// section into every model profile.
fn outside_devices(render: &str, devices: &str) -> Vec<(String, String, String)> {
    let sections = pai_core::ini::parse_sections(render);
    let global = sections.iter().find(|section| section.id == "*");
    let mut out = Vec::new();
    for section in &sections {
        if section.id == "*" {
            continue;
        }
        // The cascaded line first and the section's own after it: the reader
        // keeps the last line of a key.
        let mut keys = String::new();
        let named = pai_core::checks::DEVICE_LIST_KEYS[1..]
            .iter()
            .copied()
            .chain(std::iter::once("override-tensor"));
        for key in named {
            for from in [global, Some(section)] {
                if let Some(value) = from
                    .and_then(|s| s.keys.get(key))
                    .map(String::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    keys.push_str(&format!("{key} = {value}\n"));
                }
            }
        }
        if let Some((key, device)) = pai_core::checks::devices_outside(&keys, devices) {
            out.push((section.id.clone(), key, device));
        }
    }
    out
}

/// The count `count` against `models_max`, as a check of instance `id`: the
/// check's own keyed refusal, with the instance it stopped named last.
fn startup_refusal(
    count: usize,
    models_max: Option<i32>,
    id: &str,
) -> Result<(), pai_core::checks::Refusal> {
    pai_core::checks::startup_count(count, models_max).map_err(|mut refusal| {
        refusal.values.push(id.to_string());
        refusal
    })
}

/// The `load-on-startup` count of the render `render` of instance `id`, grown
/// over the count of the render on disk (`today`), against the `ModelsMax` the
/// pair names (`cap`: the cap the launch carries, the pair on disk measured on
/// its own launch, `cap_today`). The count is one instance's own, its model
/// list and its cap, so it is a fit check of that instance and never a check of
/// the save (`ARCHITECTURE.md` "Convergence", IP3c review 7): the write that
/// grows one instance's list over that instance's cap lands, and the instance
/// that fits is written. The growth rule of every fit check: a render that
/// already stands over the cap is no news, so the save that shrinks it lands.
/// The count that SHRINKS is never news: a step down lands even when the list
/// it leaves is still over the cap, which is what the step rule always allowed.
/// The count that STANDS is news when the cap
/// is news: the pair on disk ran under no cap of its own (`cap_today` is none,
/// a first render, a profile whose key is commented) and the pair now names
/// one, which is what a switch to a capped profile brings. A save of the server
/// profile the instance runs, lowering the cap the pair stands under, is judged
/// on its growth only and so lands (the growth rule, the same one
/// `manager_checks_e2e` pins). A pair with no cap to be judged on now (no
/// launch and no readable server profile, the unlimited pool) is judged on
/// nothing.
fn check_pair_startup_count(
    render: &str,
    today: &str,
    cap: Option<i32>,
    cap_today: Option<i32>,
    id: &str,
) -> Result<(), pai_core::checks::Refusal> {
    let Some(cap) = cap else {
        return Ok(());
    };
    let count = pai_core::checks::startup_loads(render);
    let standing = pai_core::checks::startup_loads(today);
    if count < standing || (count == standing && cap_today.is_some()) {
        return Ok(());
    }
    startup_refusal(count, Some(cap), id)
}

/// The cards the pair `pair` names: the `Devices` of its launch text, the pair
/// being rendered and the pair on disk each measured on their own (IP3c). A
/// pair with no launch half, and a launch whose server profile the record
/// cannot be read for, name every card, as the launch and `instance_devices`
/// read them.
fn pair_devices(dir: &std::path::Path, pair: &(String, Option<String>), id: &str) -> String {
    match &pair.1 {
        Some(text) => crate::server_cfg::from_text(text)
            .devices
            .unwrap_or_default(),
        None => instance_devices(dir, id),
    }
}

/// The `ModelsMax` the pair `pair` names, as [`pair_devices`] reads its cards:
/// the cap the launch carries, `None` when the pair has no launch half and the
/// record names no readable server profile, or the key is commented (the
/// unlimited pool): the instance has nothing to be judged on.
fn pair_cap(dir: &std::path::Path, pair: &(String, Option<String>), id: &str) -> Option<i32> {
    match &pair.1 {
        Some(text) => crate::server_cfg::from_text(text).models_max,
        None => profile_file_in(dir, id)
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| crate::server_cfg::from_text(&text).models_max),
    }
}

/// The model files of every instance's render, in id order: the first render
/// naming a file the write ADDS refuses. `assignments`, `enabled` and
/// `disabled` are the record and the pool pair the write leaves; `old` and
/// `off` are the pool pair on disk, which with the record on disk (read by
/// `render_of`) is the render today.
fn check_model_files(
    dir: &std::path::Path,
    assignments: &str,
    enabled: &str,
    disabled: &str,
    old: &str,
    off: &str,
) -> Result<(), pai_core::checks::Refusal> {
    let names = format!("{}\n{disabled}", models_view(Engine::LlamaCpp, enabled));
    let record = std::fs::read_to_string(dir.join(INSTANCES_FILE)).unwrap_or_default();
    let ids: std::collections::BTreeSet<String> = pai_core::ini::parse_sections(&record)
        .into_iter()
        .map(|section| section.id)
        .filter(|id| crate::paths::valid_instance_id(id))
        .collect();
    for id in ids {
        check_model_files_of(
            assignments,
            &id,
            enabled,
            disabled,
            &render_of_in(dir, &id, &models_view(Engine::LlamaCpp, old), off),
            &names,
        )?;
    }
    Ok(())
}

/// A `model` value as the instance sees it: absolute as it stands, else under
/// `cwd`, the folder the instance inherits. The one resolution the GPU memory
/// check and `ModelInfo` share, so the sliders and the check read the same
/// file.
fn model_path(model: &str, cwd: &std::path::Path) -> std::path::PathBuf {
    let file = std::path::Path::new(model);
    if file.is_absolute() {
        file.to_path_buf()
    } else {
        cwd.join(file)
    }
}

/// The shard cap of [`Manager::model_info`]'s read: a split model whose name
/// declares more shards than this is refused as `model-info-unreadable` naming
/// the model, with no shard opened. The bound is the design's, "Bounds and
/// caching" in ARCHITECTURE.md.
const MAX_MODEL_SHARDS: usize = 256;

/// The facts of the model file at `path` (shards included), as `model_info`
/// answers them: every outcome a success, with `info` null and a keyed
/// `reason` when the file gives none.
fn read_model_facts(
    path: &std::path::Path,
) -> Result<pai_core::client::ModelInfoReply, ManagerError> {
    use pai_core::client::{ModelFacts, ModelInfoReply, Reason, TensorRow};
    let reason = |key: &str, args: Vec<String>| ModelInfoReply {
        model: None,
        info: None,
        reason: Some(Reason {
            key: key.into(),
            args,
        }),
    };
    // The shard set first, from the name alone: a split model declaring
    // more shards than [`MAX_MODEL_SHARDS`] is `unreadable`, naming the
    // model, and nothing past the first shard is opened. Then a shard that
    // is not there answers `missing` naming that shard, and a path that
    // names no regular file answers `unreadable`, before the reader turns
    // either into its own text.
    let shards = pai_core::gguf_shape::shard_set(path);
    if shards.len() > MAX_MODEL_SHARDS {
        return Ok(reason(
            "model-info-unreadable",
            vec![path.to_string_lossy().into_owned()],
        ));
    }
    for shard in shards {
        let named = shard.to_string_lossy().into_owned();
        match std::fs::metadata(&shard) {
            Err(_) => return Ok(reason("model-info-missing", vec![named])),
            Ok(meta) if !meta.is_file() => return Ok(reason("model-info-unreadable", vec![named])),
            Ok(_) => {}
        }
    }
    match pai_core::gguf_shape::read_shards(path) {
        Ok(shards) => {
            // The tensor list of 2j (J1): every tensor of every shard, each
            // shard's tensors in data-offset order, shard after shard, cut
            // at the first row past either bound, with the flag saying the
            // list is not the whole model.
            let (tensors, tensors_truncated) = match pai_core::gguf_shape::tensor_rows(&shards) {
                Ok(rows) => rows,
                Err(_) => {
                    return Ok(reason(
                        "model-info-unreadable",
                        vec![path.to_string_lossy().into_owned()],
                    ))
                }
            };
            match pai_core::gguf_shape::shape_of(&shards) {
                Ok(shape) => Ok(ModelInfoReply {
                    model: Some(path.to_string_lossy().into_owned()),
                    info: Some(ModelFacts {
                        mtp_heads: shape.mtp_heads,
                        architecture: architecture_name(&shape.arch).map(str::to_string),
                        architecture_known: architecture_name(&shape.arch)
                            .and_then(architecture_known_of),
                        block_count: shape.block_count,
                        moe: shape.moe,
                        expert_count: shape.expert_count,
                        expert_used: shape.expert_used_count,
                        tensors: tensors
                            .into_iter()
                            .map(|(name, bytes)| TensorRow { name, bytes })
                            .collect(),
                        tensors_truncated,
                    }),
                    reason: None,
                }),
                // The reader's text is dropped: the reply names the path,
                // never what the file's bytes spelled.
                Err(_) => Ok(reason(
                    "model-info-unreadable",
                    vec![path.to_string_lossy().into_owned()],
                )),
            }
        }
        // The reader's text is dropped: the reply names the path, never
        // what the file's bytes spelled.
        Err(_) => Ok(reason(
            "model-info-unreadable",
            vec![path.to_string_lossy().into_owned()],
        )),
    }
}

/// The architecture a reply relays and judges (LA3): the header's name trimmed, when it is
/// non-empty, at most 64 bytes and holds no control character; anything else is no name.
fn architecture_name(arch: &str) -> Option<&str> {
    let arch = arch.trim();
    (!arch.is_empty() && arch.len() <= 64 && !arch.chars().any(char::is_control)).then_some(arch)
}

/// Whether the installed llama.cpp lists `arch` (LA3): its list file read for this request;
/// `None` for no file or a list that says nothing.
fn architecture_known_of(arch: &str) -> Option<bool> {
    let text = std::fs::read_to_string(pai_core::paths::llama_architectures_file()?).ok()?;
    pai_core::engine::architecture_known(&text, arch)
}

/// The pool's section of the model profile `profile`, None when the pool has
/// none. `*` is the pool's global section, never a profile.
fn profile_section<'a>(
    sections: &'a [pai_core::ini::Section],
    profile: &str,
) -> Option<&'a pai_core::ini::Section> {
    sections.iter().find(|s| s.id == profile && s.id != "*")
}

/// The model files instance `id`'s render names, over the pool pair and the
/// assignment record `assignments`: the render the write is about to produce.
/// Every model profile in effect has a `model` whose every file (every shard
/// of a split one) is a regular file: the `metadata` call follows a symlink,
/// so a link to a file is that file, while a directory, a FIFO or a device is
/// a file that is not there. A value that is not absolute is looked for in
/// `launch::instance_current_dir`, the folder the router and its children
/// inherit, and the refusal names the path the check looked at, the resolved
/// one. The refusal is `model-profile-model-missing` with
/// `[model profile, instance, path]`. The check reads no server profile, so it
/// runs on an instance whose profile file is missing too: its launch is
/// refused for the profile, and a model file is a fact about the node.
///
/// The check refuses only a file the write ADDS: a (model profile, path) pair
/// that the instance's render today (`today`: the render of the pool pair and
/// the record on disk) is already missing is left alone, so a switch off, an
/// assignment removed, a `*` narrowed, or a save that touches only another
/// model profile, never fails on a file a model profile already in effect lost
/// (ARCHITECTURE.md (b), "Which writes run them"). The first missing pair of
/// the new render that is not missing today refuses, the instances answered in
/// id order.
fn check_model_files_of(
    assignments: &str,
    id: &str,
    enabled: &str,
    disabled: &str,
    today: &str,
    names: &str,
) -> Result<(), pai_core::checks::Refusal> {
    let assignment = pai_core::ini::text::section_text(assignments, id);
    let render = pai_core::assign::render(enabled, disabled, assignment.as_deref());
    let cwd = crate::launch::instance_current_dir(
        cfg!(windows),
        &crate::paths::data_root(),
        &crate::paths::instance_state_dir(),
    );
    let was = missing_model_files(today, &cwd);
    if let Some((profile, path)) = missing_model_files(&render, &cwd)
        .iter()
        .find(|pair| !was.contains(pair))
    {
        return Err(pai_core::checks::Refusal {
            key: "model-profile-model-missing",
            values: vec![model_label(names, profile), id.to_string(), path.clone()],
        });
    }
    Ok(())
}

/// The model files the render `render` names that are not on the node, as the
/// (model profile, path) pair of each, in the order the check looks at them:
/// the sections in the render's order, and for each the files of its `model`
/// value in the order [`pai_core::checks::model_files_of`] lists them, the
/// path the check looked at. A model profile carrying one of [`FETCH_KEYS`] is
/// skipped, the engine putting that file on the node itself.
fn missing_model_files(render: &str, cwd: &std::path::Path) -> Vec<(String, String)> {
    let mut missing = Vec::new();
    for section in pai_core::ini::parse_sections(render) {
        let get = |key: &str| section.keys.get(key).map(String::as_str);
        if FETCH_KEYS
            .iter()
            .any(|key| get(key).is_some_and(|v| !v.trim().is_empty()))
        {
            continue;
        }
        for file in pai_core::checks::model_files_of(get("model").unwrap_or_default()) {
            let path = model_path(&file, cwd);
            if !std::fs::metadata(&path).is_ok_and(|f| f.is_file()) {
                missing.push((section.id.clone(), path.to_string_lossy().into_owned()));
            }
        }
    }
    missing
}

// ── The model profile memory check (ARCHITECTURE.md step 10, item 13) ──────

/// The memory check of one instance's render `render`, named `id` in the
/// refusal, against the render that same instance has on disk (`today`): the
/// first model profile of `render`, in the render's order, that this pair
/// makes larger AND whose own estimate is over the usable GPU memory of the
/// cards the pair's launch names (`devices_new`; R3: `Devices`, every card
/// when the key is absent, nothing for `none` or a `Devices` whose ids the
/// probe does not know) refuses with `model-profile-over-memory` and
/// `[model profile, instance, needed MiB, available MiB]`, the need rounded up
/// to a MiB and the memory the node has rounded down to one
/// (ARCHITECTURE.md (b) 1, 2 and 3). The need is that one model profile's
/// estimate, never a sum over the render: two model profiles that each fit the
/// node land in one write.
///
/// A section grew when its estimate is larger than the estimate of the section
/// of the same id in `today` (0 when `today` has no such section, so the whole
/// of its need is this write's). A save of a key the estimate does not read, a
/// save that changes no byte, a switch off and an `[*]` that changes nothing
/// grow nothing, so a model profile that stands over the node's memory today
/// (GPUs swapped, a hand edit) is never refused by a write beside it.
///
/// The cards narrowing is news of its own: the pair on disk fits the cards its
/// own launch names (`devices_today`), so a pair that names fewer of them puts
/// a need that fits today over the memory the instance has, and a need that
/// fits the new memory is no news. Each side is measured on ITS OWN cards, the
/// pair being rendered on the ones its launch carries and the pair on disk on
/// the ones its launch carries (`ARCHITECTURE.md` "Convergence", IP3c review:
/// fit is judged against the pair on disk).
///
/// The estimates come from the files and the GPU totals from the seam
/// [`GpuTotals`], which runs a probe: both renders are estimated and the growth
/// found first, and the seam is asked only once a section has grown or the
/// cards narrowed. A node the seam answers no pool for, an empty pool
/// included, is measured on nothing, and so is an instance whose server profile
/// names no card the probe knows.
fn check_render_memory(
    render: &str,
    today: &str,
    id: &str,
    gpus: &dyn GpuTotals,
    devices_today: &str,
    devices_new: &str,
    names: &str,
) -> Result<(), pai_core::checks::Refusal> {
    let cwd = crate::launch::instance_current_dir(
        cfg!(windows),
        &crate::paths::data_root(),
        &crate::paths::instance_state_dir(),
    );
    let was = estimated_of(today, &cwd);
    // Today's estimate of the same model profile, by section id: a
    // byte-identical section estimates the same, so it is no growth.
    let baseline = |section: &str| {
        was.iter()
            .find(|was| was.id == section)
            .map(|was| was.bytes)
            .unwrap_or(0)
    };
    let need = estimated_of(render, &cwd);
    let grown: Vec<&Estimated> = need
        .iter()
        .filter(|need| need.bytes > baseline(&need.id))
        .collect();
    // The seam runs the probe, so it is asked only when there is something to
    // measure: a render with no estimate measures nothing on any card, and a
    // pair whose launch names the cards the pair on disk names measures nothing
    // when no section grew.
    if need.is_empty() || (grown.is_empty() && devices_today.trim() == devices_new.trim()) {
        return Ok(());
    }
    let Some(pool) = gpus.gpus() else {
        return Ok(());
    };
    let available = pai_core::devices::devices_usable(&pool, devices_new);
    if available == 0 {
        return Ok(());
    }
    let narrowed = pai_core::devices::devices_usable(&pool, devices_today) > available;
    let judged: Vec<&Estimated> = if narrowed {
        need.iter().collect()
    } else {
        grown
    };
    if let Some(need) = judged.into_iter().find(|need| need.bytes > available) {
        return Err(pai_core::checks::Refusal {
            key: "model-profile-over-memory",
            values: vec![
                model_label(names, &need.id),
                id.to_string(),
                (need.bytes.div_ceil(pai_core::gguf_shape::MIB)).to_string(),
                (available / pai_core::gguf_shape::MIB).to_string(),
            ],
        });
    }
    Ok(())
}

/// One model profile of a render that has an estimate.
struct Estimated {
    id: String,
    bytes: u64,
}

/// The estimate of every model profile the render `render` puts in effect, in
/// the render's order: a section of the render's own `[*]`, one with a
/// [`FETCH_KEYS`] key, one naming no `model`, and one whose `model` is not a
/// GGUF [`pai_core::gguf_shape::local_shape`] can read, have none. The four
/// keys are the section's own, else the `[*]` section's, llama.cpp cascading
/// the global section into every model profile; a `ctx-size` that is absent,
/// `0` or not an integer is the context the model was trained on, `REF_CTX`
/// when the header gives none, and a cache type that is absent is `f16`, the
/// engine's default. The `model` is resolved as in the model-file check:
/// absolute, else in `cwd`, the folder the instance inherits.
fn estimated_of(render: &str, cwd: &std::path::Path) -> Vec<Estimated> {
    let global = pai_core::ini::parse_sections(render)
        .into_iter()
        .find(|section| section.id == "*");
    let mut out = Vec::new();
    for section in pai_core::ini::parse_sections(render) {
        if section.id == "*" {
            continue;
        }
        let own = |key: &str| {
            section
                .keys
                .get(key)
                .map(String::as_str)
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        };
        // The section's own key, else the render's `[*]` one.
        let get = |key: &str| {
            own(key).or_else(|| {
                global
                    .as_ref()
                    .and_then(|g| g.keys.get(key))
                    .map(String::as_str)
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .map(str::to_owned)
            })
        };
        if FETCH_KEYS.iter().any(|key| own(key).is_some()) {
            continue;
        }
        let Some(model) = get("model") else {
            continue;
        };
        let path = model_path(&model, cwd);
        let Some(shape) = pai_core::gguf_shape::local_shape(&path).ok() else {
            continue;
        };
        // `0` is llama.cpp's "unset", and a value that is not a number leaves
        // the reading of the key to the launch: both are the context the model
        // was trained on, `REF_CTX` when the header gives none.
        let ctx = get("ctx-size")
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|ctx| *ctx != 0)
            .unwrap_or(shape.trained_ctx);
        let ctx = if ctx == 0 {
            pai_core::gguf_shape::REF_CTX
        } else {
            ctx
        };
        let full = pai_core::gguf_shape::full_gpu_bytes(
            &shape,
            ctx,
            get("cache-type-k").as_deref().unwrap_or("f16"),
            get("cache-type-v").as_deref().unwrap_or("f16"),
        );
        out.push(Estimated {
            id: section.id,
            bytes: full,
        });
    }
    out
}

/// `id` if it is a valid instance id.
fn valid_id(id: &str) -> Result<(), ManagerError> {
    if crate::paths::valid_instance_id(id) {
        Ok(())
    } else {
        Err(ManagerError::InvalidId)
    }
}

/// Refuse a start of the instance `id` when its render has no model profile to
/// load: the launch hands llama-server the render as `--models-preset`, and a
/// preset file naming no model profile starts a server with nothing to serve. A
/// render that is not there at all is the same refusal, the instance assigned no
/// model profile yet. `Stop` is never refused: an instance is always stoppable,
/// and a `Restart` refused here stops nothing.
fn has_profiles(id: &str) -> Result<(), ManagerError> {
    let path = crate::paths::instance_models(id).ok_or(ManagerError::InvalidId)?;
    if pai_core::launch::has_model_profiles_in(&path) {
        Ok(())
    } else {
        Err(one_value_refusal("instance-no-model-profiles", id))
    }
}

/// `id` if it is a valid id and a section of the record (`paths::instance_ids`).
/// The record is the instance, not a file named after the id: a section naming
/// a server profile whose `server@<profile>.ini` is missing IS an instance,
/// because the profile is read by the launch when the unit starts (its refusal
/// is `launch::instance_command`'s `NoConfig`); and a `server@<id>.ini` no
/// section names is no instance. An id that is not a valid instance id is
/// InvalidId, answered first.
fn existing_id(id: &str) -> Result<(), ManagerError> {
    valid_id(id)?;
    if crate::paths::instance_ids().iter().any(|name| name == id) {
        Ok(())
    } else {
        Err(ManagerError::NoInstance)
    }
}

/// Whether `name` is a user name the manager takes for a principal: 1 to
/// [`MAX_PRINCIPAL_BYTES`] bytes, with no control character. The name is
/// written whole where the manager records who acted, so it carries no NUL
/// and no line break that would read as a second record.
fn principal_name_is_well_formed(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_PRINCIPAL_BYTES && !name.chars().any(char::is_control)
}

/// The files of the machine's config a manager client may READ, and never
/// write: `assignments.ini` and `instances.ini` are both the manager's own
/// records, written only by the manager; each comes with the engine's
/// package where it is missing, and the manager is the one that keeps it
/// afterwards. A client reads either; a write of one is refused as a bad
/// name.
fn read_only_file(name: &str) -> bool {
    name == ASSIGNMENTS_FILE || name == INSTANCES_FILE || name == MODEL_TAGS_FILE
}

/// A whole-file write of llama.cpp's model profile pool or of the record holds no line that
/// starts with `[` and is no header: the names would be kept in a section ending there, and read
/// past it. Strata's pool has its own strict read.
fn judge_header_lines(
    file: &ConfigFile,
    engine: Engine,
    contents: &str,
) -> Result<(), ManagerError> {
    if engine == Engine::LlamaCpp && matches!(file, ConfigFile::Models | ConfigFile::ModelProfiles)
    {
        pai_core::checks::section_headers(contents).map_err(ManagerError::Invalid)?;
    }
    Ok(())
}

/// `contents` with the name key of `file`'s kind set as the file `name` on disk
/// holds it ([`pai_core::profile_ids::keep_names`]): a save does not rename a
/// profile, nor name one a file does not name. A file that is not there holds
/// no name; a read that fails for another reason refuses the save, since the
/// names cannot be told.
fn keep_held_names(
    dirs: EngineDirs<'_>,
    file: &ConfigFile,
    name: &str,
    contents: &str,
) -> Result<String, ManagerError> {
    let kind = match file {
        ConfigFile::ServerProfile(_) => pai_core::profile_ids::Kind::Server,
        _ => pai_core::profile_ids::Kind::Model,
    };
    match std::fs::read_to_string(file_path(dirs, name)?) {
        Ok(held) => Ok(pai_core::profile_ids::keep_names(contents, &held, kind)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(contents.to_string()),
        Err(e) => Err(ManagerError::Io(e.kind())),
    }
}

/// The path of served file `name` in the engine's config directory: a
/// `ConfigFile` and [`read_only_file`], nothing else.
fn file_path(dirs: EngineDirs<'_>, name: &str) -> Result<std::path::PathBuf, ManagerError> {
    if let Some(file) = strata_file(name) {
        return Ok(dirs(Engine::Strata).join(file));
    }
    if name == MODEL_PROFILES_FILE {
        return Ok(crate::paths::model_profiles_ini());
    }
    if config_file(name).is_none() && !read_only_file(name) {
        return Err(ManagerError::BadFileName);
    }
    Ok(dirs(Engine::LlamaCpp).join(name))
}

/// `text` with every `OpencodeApiKey` line that holds a value rewritten as
/// `OpencodeApiKey =` (its inline comment dropped with it, the line end
/// kept); comment lines and every other line as they were. `withheld` says
/// whether a value was blanked. The value is read as `pai_core::ini` reads
/// it: up to the first `;` or `#`, trimmed.
fn withhold_api_key(text: &str) -> pai_core::client::ManagerFile {
    const KEY: &str = "OpencodeApiKey";
    let mut withheld = false;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        let t = body.trim();
        let holds_value = !t.starts_with([';', '#'])
            && t.split_once('=').is_some_and(|(k, v)| {
                k.trim() == KEY && !v.split([';', '#']).next().unwrap_or("").trim().is_empty()
            });
        if holds_value {
            withheld = true;
            out.push_str(KEY);
            out.push_str(" =");
            out.push_str(&line[body.len()..]);
        } else {
            out.push_str(line);
        }
    }
    pai_core::client::ManagerFile {
        text: out,
        withheld,
    }
}

/// `contents` with every live `OpencodeApiKey` line (not a comment) set to
/// `OpencodeApiKey = <key>`, its line end kept; with no such line, one is
/// added inside `[Server]`, after its last key line (right after the header
/// when it has none), in the file's line end style; appended when there is
/// no `[Server]` (a client renders an unset key as a commented hint only).
fn keep_held_api_key(contents: &str, key: &str) -> String {
    const KEY: &str = "OpencodeApiKey";
    let mut found = false;
    let mut out = String::with_capacity(contents.len() + key.len());
    // Byte offset in `out` just past [Server]'s last key line, or its header.
    let mut insert_at = None;
    let mut in_server = false;
    let (mark, body) = pai_core::ini::split_bom(contents);
    out.push_str(mark);
    for line in body.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        let t = body.trim();
        let is_comment = t.starts_with([';', '#']);
        let is_key = !is_comment && t.split_once('=').is_some_and(|(k, _)| k.trim() == KEY);
        if is_key {
            found = true;
            out.push_str(&format!("{KEY} = {key}"));
            out.push_str(&line[body.len()..]);
        } else {
            out.push_str(line);
        }
        if let Some(name) = pai_core::ini::header_name(t) {
            in_server = name.eq_ignore_ascii_case("Server");
            if in_server {
                insert_at = Some(out.len());
            }
        } else if in_server && !is_comment && t.contains('=') {
            insert_at = Some(out.len());
        }
    }
    if !found {
        let eol = if contents.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let new_line = format!("{KEY} = {key}{eol}");
        match insert_at {
            Some(at) => {
                if !out[..at].ends_with('\n') {
                    out.insert_str(at, eol);
                    out.insert_str(at + eol.len(), &new_line);
                } else {
                    out.insert_str(at, &new_line);
                }
            }
            None => {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push_str(eol);
                }
                out.push_str(&new_line);
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
// The items the moved file declares at its top level: every
// caller names them here, as it always did.
#[cfg(test)]
pub(crate) use tests::*;
