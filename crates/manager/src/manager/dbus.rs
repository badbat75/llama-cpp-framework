//! The D-Bus face of `pai-manager` on Linux: interface
//! `org.privateai.Manager1` at `/org/privateai/Manager1` on the system bus,
//! over the core [`Manager`]. The caller of a method is its sender (the
//! unique bus name the bus stamps), handed to the core as a [`Requester`].
//! The guarded methods are served in their `As` form too, with the principal
//! the caller vouches for as their first argument (the manager answers a
//! principal for the bff's account alone); `Version` answers the framework
//! version and [`PROTOCOL`] to anybody. Every [`ManagerError`] replies as a
//! D-Bus error `org.privateai.Manager1.Error.<Kind>`.

use super::action_log::WriterLog;
use super::pipe::PROTOCOL;
pub use super::service::state_name;
// The id source of the entry's manager: 4 of the OS's bytes per draw, bounded.
use super::service::os_random;
use super::service::{
    Action, Affected, Authority, Caller, HostNodeFacts, Manager, ManagerError, Principal,
    ProbedGpus, Requester, Resolver, ServiceControl, ServiceError, SystemResolver, UnitState,
};
use pai_core::engine::Engine;
use pai_core::unit_failure::{failure_reason, wire_parts, FailureRead, FailureReason, UnitFailure};
use std::sync::Arc;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::OwnedObjectPath;

/// The well-known name the service owns on the system bus.
pub const BUS_NAME: &str = "org.privateai.Manager1";
/// The object the interface is served at.
pub const OBJECT_PATH: &str = "/org/privateai/Manager1";
/// The interface name.
pub const INTERFACE: &str = "org.privateai.Manager1";

/// The D-Bus error name and message `e` replies with.
pub fn error_reply(e: &ManagerError) -> (String, String) {
    use zbus::DBusError;
    let error = Error::from(e.clone());
    let message = error.description().unwrap_or_default().to_string();
    (error.name().to_string(), message)
}

/// The caller of a method call from its sender; a call without one is
/// refused before anything is asked or done.
pub fn caller(sender: Option<&str>) -> Result<Caller, ManagerError> {
    match sender {
        Some(name) if !name.is_empty() => Ok(Caller(name.to_string())),
        _ => Err(ManagerError::NotAuthorized),
    }
}

/// The error replies of the interface, `org.privateai.Manager1.Error.<Kind>`,
/// one per [`ManagerError`], the message carrying its detail.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.privateai.Manager1.Error")]
pub enum Error {
    NotAuthorized(String),
    InvalidId(String),
    NoInstance(String),
    BadFileName(String),
    AddressInUse(String),
    NoServerProfile(String),
    /// The pool has no instance profile of this name; its message is the
    /// name.
    NoInstanceProfile(String),
    /// The message is the profile and the instance, split at the separator
    /// `Refusal::encode` uses.
    ServerProfileInUse(String),
    /// A create found an entry already at the profile's name; its message is
    /// the profile.
    ServerProfileExists(String),
    /// A create found an entry already at the instance profile's name; its
    /// message is the profile.
    InstanceProfileExists(String),
    /// The message is the instance profile and the instance that runs it,
    /// split at the separator `Refusal::encode` uses.
    InstanceProfileInUse(String),
    UnresolvableHost(String),
    Service(String),
    Io(String),
    /// The message is `Refusal::encode`'s string: the client decodes it.
    Invalid(String),
    /// A compare-and-swap write found the file no longer holding the text it
    /// was given to expect; its message is the kind's own word.
    Changed(String),
}

/// The message is `service::error_reply`'s, the same on every transport.
impl From<ManagerError> for Error {
    fn from(e: ManagerError) -> Self {
        let (_, message) = super::service::error_reply(&e);
        match e {
            ManagerError::NotAuthorized => Error::NotAuthorized(message),
            ManagerError::InvalidId => Error::InvalidId(message),
            ManagerError::NoInstance => Error::NoInstance(message),
            ManagerError::BadFileName => Error::BadFileName(message),
            ManagerError::AddressInUse(_) => Error::AddressInUse(message),
            ManagerError::NoServerProfile(_) => Error::NoServerProfile(message),
            ManagerError::NoInstanceProfile(_) => Error::NoInstanceProfile(message),
            ManagerError::ServerProfileInUse(_, _) => Error::ServerProfileInUse(message),
            ManagerError::ServerProfileExists(_) => Error::ServerProfileExists(message),
            ManagerError::InstanceProfileExists(_) => Error::InstanceProfileExists(message),
            ManagerError::InstanceProfileInUse(_, _) => Error::InstanceProfileInUse(message),
            ManagerError::UnresolvableHost(_) => Error::UnresolvableHost(message),
            ManagerError::Service(_) => Error::Service(message),
            ManagerError::Io(_) => Error::Io(message),
            ManagerError::Invalid(_) => Error::Invalid(message),
            ManagerError::Changed => Error::Changed(message),
        }
    }
}

/// The served object: the core, shared with whoever else holds it. zbus
/// runs every method of a connection on that connection's one executor
/// thread, so each method runs its core call on a thread of the `blocking`
/// pool: a caller polkit is still asking about holds up no other call.
pub struct ManagerInterface<S: ServiceControl, A: Authority, R: Resolver> {
    manager: Arc<Manager<S, A, R>>,
}

impl<S: ServiceControl, A: Authority, R: Resolver> ManagerInterface<S, A, R> {
    pub fn new(manager: Arc<Manager<S, A, R>>) -> Self {
        Self { manager }
    }
}

impl<S, A, R> ManagerInterface<S, A, R>
where
    S: ServiceControl + Send + Sync + 'static,
    A: Authority + Send + Sync + 'static,
    R: Resolver + Send + Sync + 'static,
{
    /// `f` over the core, off the connection's executor thread.
    async fn core<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Manager<S, A, R>) -> T + Send + 'static,
    ) -> T {
        let manager = self.manager.clone();
        blocking::unblock(move || f(&manager)).await
    }
}

/// The caller of a call from its header.
fn sender_of(header: &zbus::message::Header<'_>) -> Result<Caller, ManagerError> {
    caller(header.sender().map(|s| s.as_str()))
}

/// The requester of a call from its header: its sender, with no principal
/// (the D-Bus face carries none: the `As` methods come with the client that
/// sends one).
fn requester_of(header: &zbus::message::Header<'_>) -> Result<Requester, ManagerError> {
    sender_of(header).map(|caller| Requester {
        caller,
        principal: None,
    })
}

/// The requester of an `As` call: its sender and the principal the caller
/// vouches for. A call with no sender is refused like the plain methods: the
/// core checks the caller's own account is the bff's before it trusts a
/// principal.
fn requester_as(
    header: &zbus::message::Header<'_>,
    principal: String,
) -> Result<Requester, ManagerError> {
    sender_of(header).map(|caller| Requester {
        caller,
        principal: Some(Principal(principal)),
    })
}

/// The rows of `ListApiKeys` as the bus carries them: id, name, creation time
/// and creator (GW2b).
fn api_key_rows(rows: Vec<super::api_keys::ApiKeyRow>) -> Vec<(String, String, i64, String)> {
    rows.into_iter()
        .map(|row| (row.id, row.name, row.created, row.created_by))
        .collect()
}

/// The port of `CreateServerProfile`: `0` on the wire is no port, the file
/// written with no `Port` key at all.
fn port_of(port: u16) -> Option<u16> {
    (port != 0).then_some(port)
}

/// One row of `Devices`, `a(ssstt)`: `(s id, s name, s backend, t total_mib,
/// t free_mib)`. The sizes are uint64: a card's total in MiB grows past a
/// uint16, and a signed type has no reading for a device that reports none.
type DeviceRow = (String, String, String, u64, u64);

/// The bus type of a save that re-renders answers, `a{sv}`
/// ([`affected_answer`], IP3c).
type AffectedAnswer = std::collections::HashMap<String, zbus::zvariant::Value<'static>>;

/// The node's device list as the bus answers it, with the moment of the probe
/// and the host's inventory beside it: `Devices` is
/// `(t probed_at, a(ssstt) devices, t ram_mib, u cpu_threads)` (R1,
/// ARCHITECTURE.md (1) "The node inventory"). `0` is no probe and no figure,
/// as `port_of`'s `0` is no port.
fn device_list(list: pai_core::client::NodeDevices) -> (u64, Vec<DeviceRow>, u64, u32) {
    (
        list.probed_at.unwrap_or_default(),
        list.devices
            .into_iter()
            .map(|d| (d.id, d.name, d.backend, d.total_mib, d.free_mib))
            .collect(),
        list.ram_mib,
        list.cpu_threads,
    )
}

/// The `CreateInstance` port as the core's verb reads it (UL1b): the bus
/// carries a `q`, and `0` names no port, the create then proposing the lowest
/// free one, so `0` crosses as the empty text the `Port` key's own reading
/// takes for none. Every other number crosses as its own text.
fn port_text(port: u16) -> String {
    if port == 0 {
        String::new()
    } else {
        port.to_string()
    }
}

/// The answer of a save that re-renders, as the bus carries it (IP3c,
/// `ARCHITECTURE.md` "Convergence"): `a{sv}` with `running`, the ids of the
/// running instances the save moved to a restart (`as`), and `notConverged`, one
/// `a{sv}` row per instance that kept its last good pair (`av`), each with the
/// `instance`, the `key` of the check that stopped it and its `args`. The fields
/// are named, as the page reads them by name; the stream's answer is the same
/// object. A dict of values is the one shape that carries both a list of texts
/// and a list of dicts, the bus having no null and no optional field.
/// The answer of a Shadow add: the drawn id beside the apply's rows, the same
/// `a{sv}` every save answers (`affected_answer`).
fn shadow_add_answer(answer: (String, Affected)) -> (String, AffectedAnswer) {
    (answer.0, affected_answer(answer.1))
}

fn affected_answer(affected: Affected) -> AffectedAnswer {
    use std::collections::HashMap;
    use zbus::zvariant::{OwnedValue, Value};
    let rows = affected
        .not_converged
        .iter()
        .map(|row| {
            let mut fields: HashMap<String, Value<'static>> = HashMap::new();
            fields.insert("instance".to_string(), Value::new(row.instance.clone()));
            fields.insert("key".to_string(), Value::new(row.key.clone()));
            fields.insert("args".to_string(), Value::new(row.args.clone()));
            OwnedValue::from(fields)
        })
        .collect::<Vec<_>>();
    let mut answer: AffectedAnswer = HashMap::new();
    answer.insert("running".to_string(), Value::new(affected.running));
    answer.insert("notConverged".to_string(), Value::new(rows));
    answer
}

/// The `ModelInfo` reply as the bus answers it:
/// `(s model, (b has_info, t block_count, b moe, t expert_count,
/// t expert_used, t mtp_heads, a(st) tensors, b tensors_truncated, s architecture,
/// i architecture_known), (s key, as args))`.
/// `model` is the path the read opened, the empty string when the profile names
/// none; `has_info` is the facts' part, `key` the keyed why's. The bus has no
/// null, so the flag says which half of the reply is there, and the half that
/// is not carries zeros, the empty strings and an empty list: exactly what the
/// stream's nulls say.
type ModelInfoRow = (
    String,
    (
        bool,
        u64,
        bool,
        u64,
        u64,
        u64,
        Vec<(String, u64)>,
        bool,
        String,
        i32,
    ),
    (String, Vec<String>),
);

fn model_info_row(reply: pai_core::client::ModelInfoReply) -> ModelInfoRow {
    let facts = reply
        .info
        .map(|f| {
            (
                true,
                f.block_count,
                f.moe,
                f.expert_count,
                f.expert_used,
                f.mtp_heads,
                f.tensors.into_iter().map(|t| (t.name, t.bytes)).collect(),
                f.tensors_truncated,
                f.architecture.unwrap_or_default(),
                match f.architecture_known {
                    Some(true) => 1,
                    Some(false) => 0,
                    None => -1,
                },
            )
        })
        .unwrap_or((
            false,
            0,
            false,
            0,
            0,
            0,
            Vec::new(),
            false,
            String::new(),
            -1,
        ));
    let reason = reply.reason.map(|r| (r.key, r.args)).unwrap_or_default();
    (reply.model.unwrap_or_default(), facts, reason)
}

/// BLs4: a reason as the bus carries it, `(s key, as args)`: the pair
/// [`wire_parts`] gives, the empty key for no reason, the bus having no null
/// (the way `ModelInfoRow` carries its reason).
fn failure_row(reason: Option<FailureReason>) -> (String, Vec<String>) {
    match reason {
        Some(reason) => {
            let (key, args) = wire_parts(&reason);
            (key.to_string(), args)
        }
        None => (String::new(), Vec::new()),
    }
}

/// BLs5d (brief 67 SD.1): the reason of a failed run with the run it belongs
/// to, as the bus carries it, `(s key, as args, s run)`: [`failure_row`]'s
/// pair and the invocation the reason was read for, the empty string for none
/// (the bus having no null, the way `failure_row` carries its reason).
type FailureReadRow = (String, Vec<String>, String);

fn failure_read_row(read: Option<FailureRead>) -> FailureReadRow {
    match read {
        Some(read) => {
            let (key, args) = wire_parts(&read.reason);
            (key.to_string(), args, read.run.unwrap_or_default())
        }
        None => (String::new(), Vec::new(), String::new()),
    }
}

/// One row of `NodeInfo`'s GPU list, as the bus answers it: `(s pci, s vendor,
/// s name, s driver, s version, b has_vulkan, s v_driver, s v_info)`, the list
/// `a(sssssbss)`. The bus has no null, so every text the host did not answer is
/// the empty string, and the Vulkan pair carries its own flag, the way
/// `ModelInfoRow` flags its facts: an empty driver name is not no Vulkan
/// device. The row carries no live memory (M7, `ARCHITECTURE.md` "Always
/// running, and the node's metrics"): the observer samples it.
type NodeGpuRow = (String, String, String, String, String, bool, String, String);

/// The `NodeInfo` reply as the bus answers it: `(s name, s version, s kernel,
/// s vulkan, a(sssssbss) gpus)`: the three OS texts, the Vulkan word (`ok`,
/// `none` or `failed`), then the rows in the manager's order, kernel rows
/// first. No read moment (M7): the live memory is the observer's.
type NodeInfoRow = (String, String, String, String, Vec<NodeGpuRow>);

fn node_info_row(info: pai_core::client::NodeInfoReply) -> NodeInfoRow {
    (
        info.os.name.unwrap_or_default(),
        info.os.version.unwrap_or_default(),
        info.os.kernel.unwrap_or_default(),
        pai_core::vulkan::word(info.vulkan).to_string(),
        info.gpus
            .into_iter()
            .map(|g| {
                // The pair travels only with its flag: no Vulkan device is
                // the flag false and the texts empty.
                let (has_vulkan, driver, v_info) = match g.vulkan {
                    Some(d) => (
                        true,
                        d.driver.unwrap_or_default(),
                        d.info.unwrap_or_default(),
                    ),
                    None => (false, String::new(), String::new()),
                };
                (
                    g.pci.unwrap_or_default(),
                    g.vendor.unwrap_or_default(),
                    g.name.unwrap_or_default(),
                    g.driver.unwrap_or_default(),
                    g.version.unwrap_or_default(),
                    has_vulkan,
                    driver,
                    v_info,
                )
            })
            .collect(),
    )
}

/// One row of `ModelFiles`' list, as the bus answers it: `(s path, t size,
/// t shards, b has_category, s category)`, the list `a(sttbs)`. The bus has no
/// null, so the category travels with its flag the way `NodeGpuRow`'s Vulkan
/// pair does: a file of the folder itself is the flag false and the empty
/// string, not a category of nothing.
type ModelFileBusRow = (String, u64, u64, bool, String);

/// The `ModelFiles` reply as the bus answers it: `(s dir, a(sttbs) files,
/// b truncated, (s key, as args))`: the folder as an absolute path, the rows
/// in the walk's order, the flag saying the walk stopped at its bound, and the
/// folder's keyed why (`key` the empty string when the folder read).
type ModelFilesRow = (String, Vec<ModelFileBusRow>, bool, (String, Vec<String>));

fn model_files_row(reply: pai_core::client::ModelFilesReply) -> ModelFilesRow {
    (
        reply.dir,
        reply
            .files
            .into_iter()
            .map(|f| {
                let (has_category, category) = match f.category {
                    Some(c) => (true, c),
                    None => (false, String::new()),
                };
                (f.path, f.size, f.shards, has_category, category)
            })
            .collect(),
        reply.truncated,
        reply.error.map(|e| (e.key, e.args)).unwrap_or_default(),
    )
}

/// One row of `LinkedFiles`, as the bus answers it: `(s role, s path,
/// as files, t size, as used_by, b deletable)`, the list `a(ssastasb)`.
/// `role` is the wire word of `pai_core::client::role_word` (`model`,
/// `mmproj`, `draft`); the bus has no null, so a row always carries every
/// field.
type LinkedFileBusRow = (String, String, Vec<String>, u64, Vec<String>, bool);

fn linked_file_rows(rows: Vec<super::remove_files::LinkedRow>) -> Vec<LinkedFileBusRow> {
    rows.into_iter()
        .map(|row| {
            (
                pai_core::client::role_word(row.file.role).to_string(),
                row.file.path.display().to_string(),
                row.file
                    .files
                    .iter()
                    .map(|file| file.display().to_string())
                    .collect(),
                row.file.size,
                row.file.used_by,
                row.deletable,
            )
        })
        .collect()
}

/// The `DeleteModelProfileWithFiles` reply as the bus answers it:
/// `(a(st) removed, a(sas) kept, a(ss) failed, as dirs_removed, as outside, as strata_kept)`:
/// the child's report as four lists (each removed and failed file with its
/// size or message, each kept entry with the profiles that hold it, the
/// folders emptied after them), the names of the files kept outside the
/// models folder and the paths a Strata model profile names (S8d8).
type DeletedFilesBusRow = (
    Vec<(String, u64)>,
    Vec<(String, Vec<String>)>,
    Vec<(String, String)>,
    Vec<String>,
    Vec<String>,
    Vec<String>,
);

fn deleted_files_row(deleted: super::remove_files::Deleted) -> DeletedFilesBusRow {
    (
        deleted
            .outcome
            .removed
            .iter()
            .map(|(file, size)| (file.display().to_string(), *size))
            .collect(),
        deleted
            .outcome
            .kept
            .iter()
            .map(|(name, users)| (name.clone(), users.clone()))
            .collect(),
        deleted
            .outcome
            .failed
            .iter()
            .map(|(file, error)| (file.display().to_string(), error.clone()))
            .collect(),
        deleted
            .outcome
            .dirs_removed
            .iter()
            .map(|dir| dir.display().to_string())
            .collect(),
        deleted.outside,
        deleted.kept,
    )
}

/// The roles of a `DeleteModelProfileWithFiles` as the bus carries them: the
/// wire words of `pai_core::client::role_word`. A word this manager's
/// protocol does not know is a call it cannot make: the reply is
/// `Error.Invalid` with a plain message, which the client reads as
/// `ClientError::Other`, as it reads the stream's BadRequest (a frame whose
/// field the manager cannot read). No keyed refusal fits: `checks::KEYS`
/// names no such refusal, and the call refuses whole, nothing deleted.
fn roles_of(words: Vec<String>) -> Result<Vec<pai_core::linked_files::Role>, Error> {
    let mut roles = Vec::with_capacity(words.len());
    for word in &words {
        match pai_core::client::role_of_word(word) {
            Some(role) => roles.push(role),
            None => {
                return Err(Error::Invalid(format!(
                    "the role `{word}` is not one this manager knows"
                )))
            }
        }
    }
    Ok(roles)
}

/// The state of a `Downloads` row as the bus carries it: the word
/// `pai_core::client::download_state_of_word` reads back (`running`, `done`,
/// `failed`, `cancelled`), the job's state of the manager's own list.
fn download_state_word(state: super::download::JobState) -> &'static str {
    match state {
        super::download::JobState::Running => "running",
        super::download::JobState::Done => "done",
        super::download::JobState::Failed => "failed",
        super::download::JobState::Cancelled => "cancelled",
    }
}

/// One row of `Downloads`, as the bus answers it: `(s job, s state, t done,
/// t total, s profile, s error, s name, s repo, s engine, s phase, s shadow, s source, s shadow_name)`,
/// the whole list one `a(ssttsssssssss)`. `state` is the word of
/// `download_state_word`; the bus has no null, so a row with no profile, no
/// error, no phase, no Shadow or no source carries the empty string, as every
/// other row's absent text does. `name` and `repo` (CM6m 1) are the profile name
/// and the repository the job asked for; `engine`, `phase` and `shadow` (S8d3)
/// are the engine the job runs for, its current step and the Strata Shadow it
/// adds; `source` (S8d8a) is the llama.cpp profile a Strata prepare started from.
type DownloadBusRow = (
    String,
    String,
    u64,
    u64,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
);

fn download_rows(rows: Vec<super::download::DownloadRow>) -> Vec<DownloadBusRow> {
    rows.into_iter()
        .map(|row| {
            (
                row.job,
                download_state_word(row.state).to_string(),
                row.done,
                row.total,
                row.profile.unwrap_or_default(),
                row.error.unwrap_or_default(),
                row.name,
                row.repo,
                row.engine,
                row.phase.unwrap_or_default(),
                row.shadow.unwrap_or_default(),
                row.source.unwrap_or_default(),
                row.shadow_name.unwrap_or_default(),
            )
        })
        .collect()
}

/// `ModelOrigin`'s answer as the bus answers it: `(b found, s repo, s tag,
/// s commit, as sidecars)`. The bus has no null, so `found` tells the profile's
/// model file with no origin row (CM6m 4): the other fields are then empty.
type ModelOriginBusRow = (bool, String, String, String, Vec<String>);

fn model_origin_row(origin: Option<super::download::ModelOrigin>) -> ModelOriginBusRow {
    match origin {
        Some(origin) => (
            true,
            origin.repo,
            origin.tag,
            origin.commit,
            origin.sidecars,
        ),
        None => (
            false,
            String::new(),
            String::new(),
            String::new(),
            Vec::new(),
        ),
    }
}

#[zbus::interface(name = "org.privateai.Manager1")]
impl<S, A, R> ManagerInterface<S, A, R>
where
    S: ServiceControl + Send + Sync + 'static,
    A: Authority + Send + Sync + 'static,
    R: Resolver + Send + Sync + 'static,
{
    async fn list_instances(&self) -> Vec<String> {
        self.core(|m| m.list_instances()).await
    }

    /// `Instances`: one row per instance, the struct `(s id, s engine,
    /// s server_profile, q port, as profile_tags, as instance_tags, s label,
    /// s instance_profile, s hostname, s display, s bind, b dynamicPort,
    /// as urls)`, the third field the name of the server profile its section
    /// names (the empty string when it names none), the two arrays the tags of
    /// that profile and the tags of its own section, then the label of its
    /// section, the instance profile it runs, the `Hostname` its section sets
    /// (IP4b) and the display name, then the bind choice and the dynamic port
    /// flag (BL3b) and the urls the choice gives on the row's port (BL5u): all
    /// appended to the row and each text the empty string when the section
    /// names none, the display never empty: the label, else
    /// `<engine> :<port>` (UL1b), the bind the empty string when the section
    /// sets none (BL3b): the bus has no null. Answered to any
    /// caller, as the list of ids is. The three states of the apply (IP3c) are
    /// not in this row: they are the sibling method [`Self::instance_states`],
    /// which the client merges back into these rows.
    async fn instances(
        &self,
    ) -> Vec<(
        String,
        String,
        String,
        u16,
        Vec<String>,
        Vec<String>,
        String,
        String,
        String,
        String,
        String,
        bool,
        Vec<String>,
    )> {
        self.core(|m| {
            m.instances()
                .into_iter()
                .map(|i| {
                    (
                        i.id,
                        i.engine,
                        i.server_profile.unwrap_or_default(),
                        i.port,
                        i.profile_tags,
                        i.instance_tags,
                        i.label.unwrap_or_default(),
                        // The two fields appended to the row (IP4b): the
                        // instance profile the section names and the host its
                        // section sets, the bus's empty string being none.
                        i.instance_profile.unwrap_or_default(),
                        i.hostname.unwrap_or_default(),
                        // The display name appended to the row (UL1b): the
                        // label, else `<engine> :<port>`, as the manager drew
                        // it.
                        i.display,
                        // The bind choice and the dynamic port flag appended
                        // to the row (BL3b): the choice the empty string when
                        // the section sets none, the flag false when unset.
                        i.bind,
                        i.dynamic_port,
                        // The urls appended to the row (BL5u): the list the
                        // choice gives on the row's port, empty when the
                        // section names no address.
                        i.urls,
                    )
                })
                .collect()
        })
        .await
    }

    /// `InstanceStates`: the three states of the apply of every instance of the
    /// record, `a(sbssasbsbssas)`, one row `(s id, b converged, s reason key,
    /// as reason args, b pendingRestart, s group, b gatewayStart, s phase,
    /// s target, as stopping)` per instance, the reason the empty
    /// string and no args for a converged instance, the group and the phase the
    /// empty string for none. The sibling method of
    /// [`Self::instances`], whose row keeps its signature (IP3c review 6): the
    /// client of the bus calls both and merges the rows, as the web service
    /// reads them in one row over the stream. Converged with its reason are the
    /// rows the last render pass left in memory (review 8), the drift the compare
    /// of the pair on disk against what the instance's launch applied, shown
    /// only while the unit is Active (PR1): the call reads each row's unit
    /// state and asks the engine's probe for no card.
    /// Answered to any caller, as the list it belongs to is.
    #[allow(clippy::type_complexity)]
    async fn instance_states(
        &self,
    ) -> Vec<(
        String,
        bool,
        String,
        Vec<String>,
        bool,
        String,
        bool,
        String,
        String,
        Vec<String>,
    )> {
        self.core(|m| {
            m.instances()
                .into_iter()
                .map(|i| {
                    let (key, args) = match i.reason {
                        Some(reason) => (reason.key, reason.args),
                        None => (String::new(), Vec::new()),
                    };
                    let switching = i.switching.unwrap_or_default();
                    (
                        i.id,
                        i.converged,
                        key,
                        args,
                        i.pending_restart,
                        i.group.unwrap_or_default(),
                        i.gateway_start.unwrap_or_default(),
                        switching.phase,
                        switching.target,
                        switching.stopping,
                    )
                })
                .collect()
        })
        .await
    }

    /// `ServerProfiles`: one row per server profile of the node, `a(ssqass)`,
    /// the last field the id of the instance that runs it (the empty string
    /// when no instance does). Answered to any caller, as the list of instances
    /// is.
    async fn server_profiles(&self) -> Vec<(String, String, u16, Vec<String>, String)> {
        self.core(|m| {
            m.server_profiles()
                .into_iter()
                .map(|p| {
                    (
                        p.id,
                        p.engine,
                        p.port,
                        p.tags,
                        p.instance.unwrap_or_default(),
                    )
                })
                .collect()
        })
        .await
    }

    /// `Devices`: the node's compute devices as the engine's own probe read
    /// them, `(t probed_at, a(ssstt) devices, t ram_mib, u cpu_threads)`: the
    /// first the Unix seconds of the probe, 0 when no probe answered, the rows
    /// the id `device` takes, the product name, the backend and the device
    /// memory in MiB, in the probe's order, the CPU pseudo-device left out;
    /// then the host's own RAM in MiB and its logical CPUs, answered whatever
    /// the probe did. `control` asked of polkit WITHOUT interaction: the
    /// manager runs the engine to read this, and a device list is worth no
    /// challenge over the caller's own session.
    async fn devices(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> Result<(u64, Vec<DeviceRow>, u64, u32), Error> {
        let who = requester_of(&header)?;
        Ok(device_list(self.core(move |m| m.devices(&who)).await?))
    }

    /// `DevicesAs`: the same list, asked as a principal the caller vouches for:
    /// the bff's account, and a current member of `pai`. No polkit question at
    /// all: the pair is the right.
    async fn devices_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
    ) -> Result<(u64, Vec<DeviceRow>, u64, u32), Error> {
        let who = requester_as(&header, principal)?;
        Ok(device_list(self.core(move |m| m.devices(&who)).await?))
    }

    /// `ModelInfo`: the layer facts of one saved model profile's `model` file,
    /// `(s model, (b has_info, t block_count, b moe, t expert_count,
    /// t expert_used, t mtp_heads, a(st) tensors, b tensors_truncated, s architecture,
    /// i architecture_known), (s key, as args))`,
    /// the parts of `model_info_row`. The
    /// gate of reading `models.ini`: `control` asked of polkit WITHOUT
    /// interaction, and a refused read opens nothing. An id the pool has no
    /// section for, and `*`, are the keyed `no-model-profile-named`.
    async fn model_info(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
    ) -> Result<ModelInfoRow, Error> {
        let who = requester_of(&header)?;
        Ok(model_info_row(
            self.core(move |m| m.model_info(&who, &profile)).await?,
        ))
    }

    /// `ModelInfoAs`: the same facts, asked as a principal the caller vouches
    /// for: the bff's account, and a current member of `pai`. No polkit
    /// question at all: the pair is the right.
    async fn model_info_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
    ) -> Result<ModelInfoRow, Error> {
        let who = requester_as(&header, principal)?;
        Ok(model_info_row(
            self.core(move |m| m.model_info(&who, &profile)).await?,
        ))
    }

    /// `ModelInfoOf` (NB6): `ModelInfo` of the file one engine's form of the profile names, the
    /// same reply and the same gate.
    async fn model_info_of(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
        engine: String,
    ) -> Result<ModelInfoRow, Error> {
        let who = requester_of(&header)?;
        Ok(model_info_row(
            self.core(move |m| m.model_info_of(&who, &profile, &engine))
                .await?,
        ))
    }

    /// `ModelInfoOfAs`: [`Self::model_info_of`] asked as a principal the caller vouches for.
    async fn model_info_of_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
        engine: String,
    ) -> Result<ModelInfoRow, Error> {
        let who = requester_as(&header, principal)?;
        Ok(model_info_row(
            self.core(move |m| m.model_info_of(&who, &profile, &engine))
                .await?,
        ))
    }

    /// `LinkedFiles`: the files a model profile's section links,
    /// `a(ssastasb)`, the rows of `linked_file_rows`: the role's wire word,
    /// the path, every shard's path, the bytes on disk, the other profiles
    /// that link the file and whether the delete may take it (CM3b). Guarded
    /// as `configure` is: a caller with no right is refused with nothing read.
    /// An id the pool names no section of is the keyed `no-model-profile-named`.
    async fn linked_files(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
    ) -> Result<Vec<LinkedFileBusRow>, Error> {
        let who = requester_of(&header)?;
        Ok(linked_file_rows(
            self.core(move |m| m.linked_files(&who, &profile)).await?,
        ))
    }

    /// `LinkedFilesAs`: the same list, asked as a principal the caller vouches
    /// for: the bff's account, and a current member of `pai`. No polkit
    /// question at all: the pair is the right.
    async fn linked_files_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
    ) -> Result<Vec<LinkedFileBusRow>, Error> {
        let who = requester_as(&header, principal)?;
        Ok(linked_file_rows(
            self.core(move |m| m.linked_files(&who, &profile)).await?,
        ))
    }

    /// `StartDownload`: starts one download job and answers its id (CM3):
    /// the repository, the candidate's file, the sidecar kinds and the
    /// display name of the profile the job creates. One job at a time on the
    /// node: a second start while one runs is the keyed `download-busy`. The
    /// job runs on its own thread; the list answers its progress from
    /// `Downloads`. On Windows the verb answers `not-on-this-os`. Guarded as
    /// `configure` is: a caller with no right is refused with no job started.
    async fn start_download(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        repo: String,
        file: String,
        sidecars: Vec<String>,
        name: String,
    ) -> Result<String, Error> {
        let who = requester_of(&header)?;
        let request = super::download::DownloadRequest {
            repo,
            file,
            sidecars,
            name,
        };
        let manager = self.manager.clone();
        // The job runs on a thread that carries the manager, so the call
        // goes to the `Arc` itself, not through `core`'s borrow of it.
        Ok(blocking::unblock(move || manager.start_download(&who, request)).await?)
    }

    /// `StartDownload` for `principal`, the principal first (`ssass`): the
    /// bff's account, and a current member of `pai`. No polkit question at
    /// all: the pair is the right.
    async fn start_download_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        repo: String,
        file: String,
        sidecars: Vec<String>,
        name: String,
    ) -> Result<String, Error> {
        let who = requester_as(&header, principal)?;
        let request = super::download::DownloadRequest {
            repo,
            file,
            sidecars,
            name,
        };
        let manager = self.manager.clone();
        Ok(blocking::unblock(move || manager.start_download(&who, request)).await?)
    }

    /// `Downloads`: the node's download jobs, in start order, the rows of
    /// `download_rows` (CM3). Guarded as `configure` is: a caller with no
    /// right is refused with nothing read. On Windows the verb answers
    /// `not-on-this-os`.
    async fn downloads(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> Result<Vec<DownloadBusRow>, Error> {
        let who = requester_of(&header)?;
        Ok(download_rows(self.core(move |m| m.downloads(&who)).await?))
    }

    /// `StartStrataPrepareAs` (S8d3): as `StartStrataPrepare` of the pipe, for `principal`, the
    /// bff's account and a current member of `pai`. `instance_profile` is the empty string for no
    /// Shadow (the bus has no null). Guarded as `configure` is; the job's row is `DownloadsAs`'s.
    #[allow(clippy::too_many_arguments)]
    async fn start_strata_prepare_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
        build: u32,
        instance_profile: String,
        mtp: bool,
        vision: bool,
    ) -> Result<String, Error> {
        let who = requester_as(&header, principal)?;
        let request = super::strata_prepare::StrataPrepare {
            profile,
            build,
            instance_profile: (!instance_profile.is_empty()).then_some(instance_profile),
            mtp,
            vision,
        };
        let manager = self.manager.clone();
        Ok(blocking::unblock(move || manager.start_strata_prepare(&who, request)).await?)
    }

    /// `DownloadsAs`: the same list, asked as a principal the caller vouches
    /// for: the bff's account, and a current member of `pai`.
    async fn downloads_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
    ) -> Result<Vec<DownloadBusRow>, Error> {
        let who = requester_as(&header, principal)?;
        Ok(download_rows(self.core(move |m| m.downloads(&who)).await?))
    }

    /// `CancelDownload`: stops the running job `job`, its partial kept so a
    /// retry resumes from it (CM3). An unknown job is the `Io` error's
    /// `NotFound`; a stopped job answers nothing. Guarded as `configure` is.
    /// On Windows the verb answers `not-on-this-os`.
    async fn cancel_download(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        job: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self.core(move |m| m.cancel_download(&who, &job)).await?)
    }

    /// `CancelDownload` for `principal`, the principal first (`ss`).
    async fn cancel_download_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        job: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self.core(move |m| m.cancel_download(&who, &job)).await?)
    }

    /// `DiscardDownload`: drops a stopped job `job`'s partials (CM3). A
    /// running job refuses the keyed `download-running`; an unknown job is
    /// the `Io` error's `NotFound`. Guarded as `configure` is. On Windows the
    /// verb answers `not-on-this-os`.
    async fn discard_download(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        job: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self.core(move |m| m.discard_download(&who, &job)).await?)
    }

    /// `DiscardDownload` for `principal`, the principal first (`ss`).
    async fn discard_download_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        job: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self.core(move |m| m.discard_download(&who, &job)).await?)
    }

    /// `ModelOrigin`: the origin row of the model profile `profile`'s model
    /// file (CM6m 4), `(b found, s repo, s tag, s commit, as sidecars)`,
    /// `found` false when the file has no row. An id the pool names no
    /// section of is the keyed `no-model-profile-named`. Guarded as
    /// `configure` is: a caller with no right is refused with nothing read.
    /// On Windows the verb answers `not-on-this-os`.
    async fn model_origin(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
    ) -> Result<ModelOriginBusRow, Error> {
        let who = requester_of(&header)?;
        Ok(model_origin_row(
            self.core(move |m| m.model_origin(&who, &profile)).await?,
        ))
    }

    /// `ModelOriginAs`: the same origin, asked as a principal the caller
    /// vouches for: the bff's account, and a current member of `pai`. No
    /// polkit question at all: the pair is the right.
    async fn model_origin_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
    ) -> Result<ModelOriginBusRow, Error> {
        let who = requester_as(&header, principal)?;
        Ok(model_origin_row(
            self.core(move |m| m.model_origin(&who, &profile)).await?,
        ))
    }

    /// `StrataScanAs` (S8d2): the scan of the Strata model profile `profile`'s model file, asked as
    /// `principal` the caller vouches for; the answer is Strata's JSON text, checked by the manager.
    /// Guarded as `configure` is.
    async fn strata_scan_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
    ) -> Result<String, Error> {
        let who = requester_as(&header, principal)?;
        Ok(self.core(move |m| m.strata_scan(&who, &profile)).await?)
    }

    /// `NodeInfo`: the node's own info, `(s name, s version, s kernel,
    /// s vulkan, a(sssssbss) gpus)` (AN3, ARCHITECTURE.md "About and node
    /// info"): the three OS texts, the word the node's Vulkan read answered,
    /// one row per GPU with the kernel's driver and the Vulkan one joined onto
    /// it, kernel rows first. No memory fields (M7): the observer samples the
    /// node's live memory.
    /// `control` asked of polkit WITHOUT interaction, as `Devices` asks it:
    /// the read may spawn the Vulkan child, and a node's drivers are worth no
    /// challenge over the caller's own session.
    async fn node_info(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> Result<NodeInfoRow, Error> {
        let who = requester_of(&header)?;
        Ok(node_info_row(self.core(move |m| m.node_info(&who)).await?))
    }

    /// `NodeInfoAs`: the same document, asked as a principal the caller
    /// vouches for: the bff's account, and a current member of `pai`. No
    /// polkit question at all: the pair is the right.
    async fn node_info_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
    ) -> Result<NodeInfoRow, Error> {
        let who = requester_as(&header, principal)?;
        Ok(node_info_row(self.core(move |m| m.node_info(&who)).await?))
    }

    /// `ModelsDir`: the node's models folder as the setting of `manager.ini`
    /// gives it, the default folder when the setting is absent (F2b, F5). A
    /// plain read: no header, no principal and no polkit question, as
    /// `Version` is.
    async fn models_dir(&self) -> String {
        self.core(|m| m.models_dir()).await
    }

    /// `ModelFiles`: the node's one models folder as the model-file picker's
    /// list, `(s dir, a(sttbs) files, b truncated, (s key, as args))`, the
    /// parts of `model_files_row`. The gate of [`Self::devices`]: `control`
    /// asked of polkit WITHOUT interaction, and a refused read opens no folder.
    /// A folder that is missing, is not a folder, or cannot be read is a
    /// SUCCESS with no rows and the keyed `models-dir-unreadable` in the last
    /// part: the picker's empty list with a text, never an error reply.
    async fn model_files(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> Result<ModelFilesRow, Error> {
        let who = requester_of(&header)?;
        Ok(model_files_row(
            self.core(move |m| m.model_files(&who)).await?,
        ))
    }

    /// `ModelFilesAs`: the same list, asked as a principal the caller vouches
    /// for: the bff's account, and a current member of `pai`. No polkit
    /// question at all: the pair is the right.
    async fn model_files_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
    ) -> Result<ModelFilesRow, Error> {
        let who = requester_as(&header, principal)?;
        Ok(model_files_row(
            self.core(move |m| m.model_files(&who)).await?,
        ))
    }

    async fn status(&self, id: String) -> Result<String, Error> {
        let state = self.core(move |m| m.status(&id)).await?;
        Ok(state_name(state).to_string())
    }

    /// `InstanceFailure`: the reason of instance `id`'s failed run,
    /// `(s key, as args)`, the flat pair [`failure_row`] answers, the empty
    /// key for a unit that is not failed or whose journal gives no reason.
    /// Guarded as `control` is, the right that starts the instance: the answer
    /// carries a line of a journal the caller may not read itself
    /// (ARCHITECTURE.md, the BLs design, decision 2). An id the grammar
    /// refuses and a unit that is not failed are answered, the reason the
    /// read gives.
    async fn instance_failure(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        id: String,
    ) -> Result<(String, Vec<String>), Error> {
        let who = requester_of(&header)?;
        Ok(failure_row(
            self.core(move |m| m.instance_failure(&who, &id)).await?,
        ))
    }

    /// `InstanceFailureAs`: the same reason, asked as a principal the caller
    /// vouches for: the bff's account, and a current member of `pai`. No
    /// polkit question at all: the pair is the right.
    async fn instance_failure_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        id: String,
    ) -> Result<(String, Vec<String>), Error> {
        let who = requester_as(&header, principal)?;
        Ok(failure_row(
            self.core(move |m| m.instance_failure(&who, &id)).await?,
        ))
    }

    /// `InstanceFailureRead`: the reason of instance `id`'s failed run with
    /// the run it belongs to (BLs5d, brief 67 SD.1),
    /// `(s key, as args, s run)`: the pair [`Self::instance_failure`] answers
    /// and the invocation the reason was read for, the empty string for no
    /// invocation. Guarded as `control` is, the same right as
    /// [`Self::instance_failure`]: the answer carries a line of a journal the
    /// caller may not read itself (ARCHITECTURE.md, the BLs design, decision
    /// 2). The empty key for a unit that is not failed or whose journal gives
    /// no reason.
    async fn instance_failure_read(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        id: String,
    ) -> Result<FailureReadRow, Error> {
        let who = requester_of(&header)?;
        Ok(failure_read_row(
            self.core(move |m| m.instance_failure_read(&who, &id))
                .await?,
        ))
    }

    /// `InstanceFailureReadAs`: the same read, asked as a principal the
    /// caller vouches for: the bff's account, and a current member of `pai`.
    /// No polkit question at all: the pair is the right.
    async fn instance_failure_read_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        id: String,
    ) -> Result<FailureReadRow, Error> {
        let who = requester_as(&header, principal)?;
        Ok(failure_read_row(
            self.core(move |m| m.instance_failure_read(&who, &id))
                .await?,
        ))
    }

    async fn start(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        id: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self.core(move |m| m.start(&who, &id)).await?)
    }

    async fn stop(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        id: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self.core(move |m| m.stop(&who, &id)).await?)
    }

    async fn restart(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        id: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self.core(move |m| m.restart(&who, &id)).await?)
    }

    async fn boot_enabled(&self, id: String) -> Result<bool, Error> {
        Ok(self.core(move |m| m.boot_enabled(&id)).await?)
    }

    async fn set_boot_enabled(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        id: String,
        enabled: bool,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.set_boot_enabled(&who, &id, enabled))
            .await?)
    }

    async fn read_file(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        name: String,
    ) -> Result<(bool, String, bool), Error> {
        let who = requester_of(&header).ok();
        Ok(
            match self.core(move |m| m.read_file(who.as_ref(), &name)).await? {
                Some(file) => (true, file.text, file.withheld),
                None => (false, String::new(), false),
            },
        )
    }

    /// The bff's sign-in: (ok, can_configure); only the bff may ask.
    async fn authenticate(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        user: String,
        password: String,
    ) -> Result<(bool, bool), Error> {
        let caller = sender_of(&header)?;
        Ok(self
            .core(move |m| m.authenticate(&caller, &user, &password))
            .await?)
    }

    /// `SetHfTokenAs`: the bff's account writes the signed-in user's Hugging
    /// Face record, `(ss)`: the principal, then the record's `hf.ini` text (M5b).
    async fn set_hf_token_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        record: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self.core(move |m| m.set_hf_token(&who, &record)).await?)
    }

    /// `ClearHfTokenAs`: removes the signed-in user's Hugging Face record, `(s)`
    /// the principal; an absent record is ok (M5b).
    async fn clear_hf_token_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self.core(move |m| m.clear_hf_token(&who)).await?)
    }

    /// `HfCredentials`: the bff's account reads the Hugging Face record, `s`:
    /// its `hf.ini` text, the empty text when there is none (M5b).
    async fn hf_credentials(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> Result<String, Error> {
        let caller = sender_of(&header)?;
        let record = self.core(move |m| m.hf_credentials(&caller)).await?;
        Ok(match record {
            Some(record) => super::service::hf_record_text(&record)?,
            None => String::new(),
        })
    }

    /// `RefreshHfToken`: the bff's account replaces the tokens of the stored
    /// record when `expected`, the SHA-256 hex of its refresh token, is that
    /// token's hash, `(ss)`: the hash, then the record's `hf.ini` text (M5b).
    async fn refresh_hf_token(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        expected: String,
        record: String,
    ) -> Result<(), Error> {
        let caller = sender_of(&header)?;
        Ok(self
            .core(move |m| m.refresh_hf_token(&caller, &expected, &record))
            .await?)
    }

    /// `CreateApiKey`: a gateway key named `name`, `(s)`, answered once: its
    /// text (GW2b). Guarded by `configure`.
    async fn create_api_key(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        name: String,
    ) -> Result<String, Error> {
        let who = requester_of(&header)?;
        let key = self.core(move |m| m.create_api_key(&who, &name)).await?;
        Ok(key.as_str().to_string())
    }

    /// `CreateApiKeyAs`: the same, `(ss)`: the principal, then the name (GW2b).
    async fn create_api_key_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        name: String,
    ) -> Result<String, Error> {
        let who = requester_as(&header, principal)?;
        let key = self.core(move |m| m.create_api_key(&who, &name)).await?;
        Ok(key.as_str().to_string())
    }

    /// `ListApiKeys`: the gateway keys, `a(ssxs)`: each id, name, creation time
    /// and creator, never its hash (GW2b).
    async fn list_api_keys(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> Result<Vec<(String, String, i64, String)>, Error> {
        let who = requester_of(&header)?;
        let rows = self.core(move |m| m.list_api_keys(&who)).await?;
        Ok(api_key_rows(rows))
    }

    /// `ListApiKeysAs`: the same, `(s)`: the principal (GW2b).
    async fn list_api_keys_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
    ) -> Result<Vec<(String, String, i64, String)>, Error> {
        let who = requester_as(&header, principal)?;
        let rows = self.core(move |m| m.list_api_keys(&who)).await?;
        Ok(api_key_rows(rows))
    }

    /// `GatewayConfig`: the gateway's configuration, `s`: its JSON text, answered
    /// to the gateway's account alone (GW2b2).
    async fn gateway_config(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> Result<String, Error> {
        let who = requester_of(&header)?;
        let cfg = self.core(move |m| m.gateway_config(&who)).await?;
        Ok(pai_core::client::gateway_config_json(&cfg).to_string())
    }

    /// `EngineSync`: the gateway's report and the switcher's answer, both `s`: JSON text,
    /// answered to the gateway's account alone (GW6c).
    async fn engine_sync(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        report: String,
    ) -> Result<String, Error> {
        let who = requester_of(&header)?;
        Ok(self.core(move |m| m.engine_sync(&who, &report)).await?)
    }

    /// `NodeSettings`: the framework's own settings, `s`: their JSON text; no
    /// right asked, the gateway's account refused (NS2).
    async fn node_settings(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> Result<String, Error> {
        let caller = sender_of(&header)?;
        let reply = self.core(move |m| m.node_settings(&caller)).await?;
        Ok(pai_core::client::node_settings_json(&reply).to_string())
    }

    /// `NodeInterfaces`: the machine's interfaces with their classed addresses,
    /// `s`: the JSON text of the list (BL2); no right asked, no `As` form.
    async fn node_interfaces(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> Result<String, Error> {
        let caller = sender_of(&header)?;
        let reply = self.core(move |m| m.node_interfaces(&caller)).await?;
        Ok(pai_core::client::node_interfaces_json(&reply).to_string())
    }

    /// `SetNodeSetting`: writes one of the framework's own settings, `(sss)`:
    /// the key, the value and the value the caller read (NS4).
    async fn set_node_setting(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        key: String,
        value: String,
        expected: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.set_node_setting(&who, &key, &value, &expected))
            .await?)
    }

    /// `SetNodeSetting` for `principal`, the principal first (`ssss`): the
    /// bff's account vouching for a signed-in user (NS4b).
    async fn set_node_setting_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        key: String,
        value: String,
        expected: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.set_node_setting(&who, &key, &value, &expected))
            .await?)
    }

    /// `SetGatewayEnabled`: the gateway's unit switched on and off, `(b)`:
    /// on starts it now and at every boot, off stops it and keeps it stopped
    /// (NS7b, ARCHITECTURE.md "SetGatewayEnabled").
    async fn set_gateway_enabled(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        on: bool,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self.core(move |m| m.set_gateway_enabled(&who, on)).await?)
    }

    /// `SetGatewayEnabled` for `principal`, the principal first (`sb`): the
    /// bff's account vouching for a signed-in user (NS7b).
    async fn set_gateway_enabled_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        on: bool,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self.core(move |m| m.set_gateway_enabled(&who, on)).await?)
    }

    /// `DeleteApiKey`: removes the gateway key of `id`, `(s)` (GW2b).
    async fn delete_api_key(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        id: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self.core(move |m| m.delete_api_key(&who, &id)).await?)
    }

    /// `DeleteApiKeyAs`: the same, `(ss)`: the principal, then the id (GW2b).
    async fn delete_api_key_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        id: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self.core(move |m| m.delete_api_key(&who, &id)).await?)
    }

    async fn write_file(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        name: String,
        contents: String,
        keep_api_key: bool,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.write_file(&who, &name, &contents, keep_api_key))
            .await?)
    }

    /// The compare and swap: `expected` is the text the caller read, and the
    /// file still holds (`Manager::write_file_if`).
    async fn write_file_if(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        name: String,
        contents: String,
        expected: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_of(&header)?;
        Ok(affected_answer(
            self.core(move |m| m.write_file_if(&who, &name, &contents, &expected))
                .await?,
        ))
    }

    /// `Start` for `principal`, the signed-in user the caller vouches for;
    /// the principal comes first, as the design's `StartAs(s principal, s id)`.
    async fn start_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        id: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self.core(move |m| m.start(&who, &id)).await?)
    }

    /// `Stop` for `principal`.
    async fn stop_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        id: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self.core(move |m| m.stop(&who, &id)).await?)
    }

    /// `Restart` for `principal`.
    async fn restart_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        id: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self.core(move |m| m.restart(&who, &id)).await?)
    }

    /// `SetBootEnabled` for `principal`.
    async fn set_boot_enabled_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        id: String,
        enabled: bool,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.set_boot_enabled(&who, &id, enabled))
            .await?)
    }

    /// `SetInstanceTags`: the record's own tags of one instance, `(sas)`.
    async fn set_instance_tags(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        instance: String,
        tags: Vec<String>,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.set_instance_tags(&who, &instance, &tags))
            .await?)
    }

    /// `SetInstanceTags` for `principal`, the principal first as every `As`
    /// method has it (`ssas`).
    async fn set_instance_tags_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        instance: String,
        tags: Vec<String>,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.set_instance_tags(&who, &instance, &tags))
            .await?)
    }

    /// `SetInstanceLabel`: the label of one instance, `(ss)`. The empty text
    /// removes the key.
    async fn set_instance_label(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        instance: String,
        label: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.set_instance_label(&who, &instance, &label))
            .await?)
    }

    /// `SetInstanceLabel` for `principal`, the principal first as every `As`
    /// method has it (`sss`).
    async fn set_instance_label_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        instance: String,
        label: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.set_instance_label(&who, &instance, &label))
            .await?)
    }

    /// `SetInstanceGroup`: the exclusive group of one instance, `(ss)`; blank removes it.
    async fn set_instance_group(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        instance: String,
        group: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.set_instance_group(&who, &instance, &group))
            .await?)
    }

    /// `SetInstanceGroup` for `principal`.
    async fn set_instance_group_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        instance: String,
        group: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.set_instance_group(&who, &instance, &group))
            .await?)
    }

    /// `SetInstanceGatewayStart`: whether the gateway may start one instance, `(sb)`.
    async fn set_instance_gateway_start(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        instance: String,
        on: bool,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.set_instance_gateway_start(&who, &instance, on))
            .await?)
    }

    /// `SetInstanceGatewayStart` for `principal`.
    async fn set_instance_gateway_start_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        instance: String,
        on: bool,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.set_instance_gateway_start(&who, &instance, on))
            .await?)
    }

    /// `SetInstanceTurns`: the instances one instance takes turns with, `(sas)`.
    async fn set_instance_turns(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        instance: String,
        with: Vec<String>,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.set_instance_turns(&who, &instance, &with))
            .await?)
    }

    /// `SetInstanceTurns` for `principal`.
    async fn set_instance_turns_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        instance: String,
        with: Vec<String>,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.set_instance_turns(&who, &instance, &with))
            .await?)
    }

    /// `SetModelProfileTags`: the tags of one model profile in `model-tags.ini`,
    /// `(as)`: the profile, then the list that replaces the tags of it.
    async fn set_model_profile_tags(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
        tags: Vec<String>,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.set_model_profile_tags(&who, &profile, &tags))
            .await?)
    }

    /// `SetModelProfileTags` for `principal`, the principal first as every `As`
    /// method has it (`sas`).
    async fn set_model_profile_tags_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
        tags: Vec<String>,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.set_model_profile_tags(&who, &profile, &tags))
            .await?)
    }

    /// `SetServerProfileName`: the name of one server profile, `(ss)`.
    async fn set_server_profile_name(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
        name: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.set_server_profile_name(&who, &profile, &name))
            .await?)
    }

    /// `SetServerProfileName` for `principal`, the principal first (`sss`).
    async fn set_server_profile_name_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
        name: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.set_server_profile_name(&who, &profile, &name))
            .await?)
    }

    /// `SetModelProfileName`: the name of one model profile, `(ss)`, answering
    /// the save's `Affected` as `SaveModelProfile` does.
    async fn set_model_profile_name(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        model: String,
        name: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_of(&header)?;
        Ok(affected_answer(
            self.core(move |m| m.set_model_profile_name(&who, &model, &name))
                .await?,
        ))
    }

    /// `SetModelProfileName` for `principal`, the principal first (`sss`).
    async fn set_model_profile_name_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        model: String,
        name: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_as(&header, principal)?;
        Ok(affected_answer(
            self.core(move |m| m.set_model_profile_name(&who, &model, &name))
                .await?,
        ))
    }

    /// `UpdateModelProfile`: the save of a model profile's record and one form, `(ssa(ss)a(ss)s)`:
    /// the profile, the engine, the neutral values, the form's keys and the revision read.
    async fn update_model_profile(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
        engine: String,
        values: Vec<(String, String)>,
        form: Vec<(String, String)>,
        revision: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_of(&header)?;
        Ok(affected_answer(
            self.core(move |m| {
                m.update_model_profile(&who, &profile, &engine, &values, &form, &revision)
            })
            .await?,
        ))
    }

    /// `UpdateModelProfile` for `principal`, the principal first.
    #[allow(clippy::too_many_arguments)]
    async fn update_model_profile_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
        engine: String,
        values: Vec<(String, String)>,
        form: Vec<(String, String)>,
        revision: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_as(&header, principal)?;
        Ok(affected_answer(
            self.core(move |m| {
                m.update_model_profile(&who, &profile, &engine, &values, &form, &revision)
            })
            .await?,
        ))
    }

    /// `RemoveModelProfileForm`: removes one engine's form of a model profile, `(ss)`.
    async fn remove_model_profile_form(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
        engine: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_of(&header)?;
        Ok(affected_answer(
            self.core(move |m| m.remove_model_profile_form(&who, &profile, &engine))
                .await?,
        ))
    }

    /// `RemoveModelProfileForm` for `principal`, the principal first.
    async fn remove_model_profile_form_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
        engine: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_as(&header, principal)?;
        Ok(affected_answer(
            self.core(move |m| m.remove_model_profile_form(&who, &profile, &engine))
                .await?,
        ))
    }

    /// `SetInstanceProfileName`: the name of one instance profile, `(ss)`.
    async fn set_instance_profile_name(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
        name: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.set_instance_profile_name(&who, &profile, &name))
            .await?)
    }

    /// `SetInstanceProfileName` for `principal`, the principal first (`sss`).
    async fn set_instance_profile_name_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
        name: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.set_instance_profile_name(&who, &profile, &name))
            .await?)
    }

    /// `ProfileNames`: the display name of every profile, `a(sss)`: each row
    /// the kind (`server`, `model`, `instance`), the id and the name.
    async fn profile_names(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> Result<Vec<(String, String, String)>, Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.profile_names(&who))
            .await?
            .into_iter()
            .map(|p| (p.kind, p.id, p.name))
            .collect())
    }

    /// `ProfileNames` for `principal`, the principal first (`s`).
    async fn profile_names_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
    ) -> Result<Vec<(String, String, String)>, Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.profile_names(&who))
            .await?
            .into_iter()
            .map(|p| (p.kind, p.id, p.name))
            .collect())
    }

    /// `CreateServerProfile`: writes a new server profile, `(ssq)`, the engine,
    /// the name and the port (`0` leaves the file no `Port` key). Its reply is
    /// the unit.
    async fn create_server_profile(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        engine: String,
        profile: String,
        port: u16,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.create_server_profile(&who, &engine, &profile, port_of(port)))
            .await?)
    }

    /// `CreateServerProfile` for `principal`, the principal first as every `As`
    /// method has it (`sssq`).
    async fn create_server_profile_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        engine: String,
        profile: String,
        port: u16,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.create_server_profile(&who, &engine, &profile, port_of(port)))
            .await?)
    }

    /// `DeleteServerProfile`: removes an unused server profile, `(ss)`, the
    /// engine and the name.
    async fn delete_server_profile(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        engine: String,
        profile: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.delete_server_profile(&who, &engine, &profile))
            .await?)
    }

    /// `DeleteServerProfile` for `principal`, the principal first as every `As`
    /// method has it (`sss`).
    async fn delete_server_profile_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        engine: String,
        profile: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.delete_server_profile(&who, &engine, &profile))
            .await?)
    }

    /// `CopyServerProfile`: copies an existing server profile to a new name,
    /// `(sss)`: the engine, the source and the new name. Its reply is the
    /// unit.
    async fn copy_server_profile(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        engine: String,
        from: String,
        profile: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.copy_server_profile(&who, &engine, &from, &profile))
            .await?)
    }

    /// `CopyServerProfile` for `principal`, the principal first as every `As`
    /// method has it (`ssss`).
    async fn copy_server_profile_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        engine: String,
        from: String,
        profile: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.copy_server_profile(&who, &engine, &from, &profile))
            .await?)
    }

    // ── The instance profile verbs (`ARCHITECTURE.md` "Instance profiles").

    /// `InstanceProfiles`: the node's instance profiles, `a(ssas)`: each one
    /// the id, the server profile its section names and the model profiles
    /// its entries give it.
    async fn instance_profiles(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> Result<Vec<(String, String, Vec<String>)>, Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| {
                m.instance_profiles(&who).map(|rows| {
                    rows.into_iter()
                        .map(|p| (p.id, p.server_profile, p.entries))
                        .collect()
                })
            })
            .await?)
    }

    /// `InstanceProfiles` for `principal`, the principal first (`s`).
    async fn instance_profiles_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
    ) -> Result<Vec<(String, String, Vec<String>)>, Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| {
                m.instance_profiles(&who).map(|rows| {
                    rows.into_iter()
                        .map(|p| (p.id, p.server_profile, p.entries))
                        .collect()
                })
            })
            .await?)
    }

    /// `GetInstanceProfile`: one instance profile, `(s profile)`, answering
    /// `(s server_profile, as entries, s revision)`, the revision the text of
    /// `instance-profiles.ini` the read returned.
    async fn get_instance_profile(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
    ) -> Result<(String, Vec<String>, String), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| {
                m.instance_profile(&who, &profile)
                    .map(|p| (p.server_profile, p.entries, p.revision))
            })
            .await?)
    }

    /// `GetInstanceProfile` for `principal`, the principal first (`ss`).
    async fn get_instance_profile_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
    ) -> Result<(String, Vec<String>, String), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| {
                m.instance_profile(&who, &profile)
                    .map(|p| (p.server_profile, p.entries, p.revision))
            })
            .await?)
    }

    /// `CreateInstanceProfile`: writes a new instance profile, `(ss)`: its id
    /// and the server profile it runs.
    async fn create_instance_profile(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
        server_profile: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.create_instance_profile(&who, &profile, &server_profile))
            .await?)
    }

    /// `CreateInstanceProfile` for `principal`, the principal first (`sss`).
    async fn create_instance_profile_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
        server_profile: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.create_instance_profile(&who, &profile, &server_profile))
            .await?)
    }

    /// `DeleteInstanceProfile`: removes an instance profile no instance runs,
    /// `(s)`, its id.
    async fn delete_instance_profile(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.delete_instance_profile(&who, &profile))
            .await?)
    }

    /// `DeleteInstanceProfile` for `principal`, the principal first (`ss`).
    async fn delete_instance_profile_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.delete_instance_profile(&who, &profile))
            .await?)
    }

    /// `CopyInstanceProfile`: copies an existing instance profile, its entry
    /// sections with it, `(ss)`: the source and the new name. Its reply is the
    /// unit.
    async fn copy_instance_profile(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        from: String,
        profile: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.copy_instance_profile(&who, &from, &profile))
            .await?)
    }

    /// `CopyInstanceProfile` for `principal`, the principal first as every
    /// `As` method has it (`sss`).
    async fn copy_instance_profile_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        from: String,
        profile: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.copy_instance_profile(&who, &from, &profile))
            .await?)
    }

    /// `CopyInstanceProfileCarrying`: copies an existing instance profile,
    /// carrying only the listed entries, `(ssas)`: source, new name and the
    /// model ids to carry. Its reply is the unit.
    async fn copy_instance_profile_carrying(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        from: String,
        profile: String,
        carry: Vec<String>,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| {
                let carry: Vec<&str> = carry.iter().map(String::as_str).collect();
                m.copy_instance_profile_carrying(&who, &from, &profile, &carry)
            })
            .await?)
    }

    /// `CopyInstanceProfileCarrying` for `principal`, the principal first as
    /// every `As` method has it (`sssas`).
    async fn copy_instance_profile_carrying_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        from: String,
        profile: String,
        carry: Vec<String>,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| {
                let carry: Vec<&str> = carry.iter().map(String::as_str).collect();
                m.copy_instance_profile_carrying(&who, &from, &profile, &carry)
            })
            .await?)
    }

    /// `AddInstanceProfileShadow`: gives an instance profile a Shadow of a model
    /// profile, `(sssss)`: the profile, the original, the name, and the source
    /// profile and entry (both empty for none). Answers the new Shadow's id and
    /// the apply's rows, `(s, a{sv})`, as every save answers them.
    async fn add_instance_profile_shadow(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
        original: String,
        name: String,
        from_profile: String,
        from_entry: String,
    ) -> Result<(String, AffectedAnswer), Error> {
        let who = requester_of(&header)?;
        Ok(shadow_add_answer(
            self.core(move |m| {
                m.add_instance_profile_shadow(
                    &who,
                    &profile,
                    &original,
                    &name,
                    &from_profile,
                    &from_entry,
                )
                .and_then(|(id, _)| m.affected().map(|affected| (id, affected)))
            })
            .await?,
        ))
    }

    /// `AddInstanceProfileShadow` for `principal`, the principal first
    /// (`ssssss`).
    #[allow(clippy::too_many_arguments)]
    async fn add_instance_profile_shadow_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
        original: String,
        name: String,
        from_profile: String,
        from_entry: String,
    ) -> Result<(String, AffectedAnswer), Error> {
        let who = requester_as(&header, principal)?;
        Ok(shadow_add_answer(
            self.core(move |m| {
                m.add_instance_profile_shadow(
                    &who,
                    &profile,
                    &original,
                    &name,
                    &from_profile,
                    &from_entry,
                )
                .and_then(|(id, _)| m.affected().map(|affected| (id, affected)))
            })
            .await?,
        ))
    }

    /// `RemoveInstanceProfileModel`: takes a model profile away from an
    /// instance profile, `(ss)`: the profile and the model.
    async fn remove_instance_profile_model(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
        model: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_of(&header)?;
        Ok(affected_answer(
            self.core(move |m| {
                m.remove_instance_profile_model(&who, &profile, &model)
                    .and_then(|_| m.affected())
            })
            .await?,
        ))
    }

    /// `RemoveInstanceProfileModel` for `principal`, the principal first
    /// (`sss`).
    async fn remove_instance_profile_model_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
        model: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_as(&header, principal)?;
        Ok(affected_answer(
            self.core(move |m| {
                m.remove_instance_profile_model(&who, &profile, &model)
                    .and_then(|_| m.affected())
            })
            .await?,
        ))
    }

    /// `SetInstanceProfileModel`: the keys of one entry of an instance profile,
    /// `(ssa(ss)s)`: the profile, the model, the entry's keys as they were
    /// sent, and the revision, the text of `instance-profiles.ini` the caller
    /// read. The entry belongs to the profile (IP4): it lands in the render of
    /// every instance running the profile, so the save names no instance. The
    /// reply is the apply's rows ([`affected_answer`], IP3c): the running
    /// instances the save moved to a restart, and the instances that kept their
    /// last good pair.
    async fn set_instance_profile_model(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
        model: String,
        values: Vec<(String, String)>,
        revision: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_of(&header)?;
        Ok(affected_answer(
            self.core(move |m| {
                m.set_instance_profile_model(&who, &profile, &model, &values, &revision)
            })
            .await?,
        ))
    }

    /// `SetInstanceProfileModel` for `principal`, the principal first
    /// (`sssa(ss)s`).
    async fn set_instance_profile_model_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
        model: String,
        values: Vec<(String, String)>,
        revision: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_as(&header, principal)?;
        Ok(affected_answer(
            self.core(move |m| {
                m.set_instance_profile_model(&who, &profile, &model, &values, &revision)
            })
            .await?,
        ))
    }

    /// `SetInstanceProfileServer`: points an instance profile at another server
    /// profile, `(ss)`: the profile and the server profile. The switch moves the
    /// ground of every entry of the profile, so it answers the apply's rows
    /// ([`affected_answer`], IP4a), the instances whose card the switch took
    /// away among them.
    async fn set_instance_profile_server(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
        server_profile: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_of(&header)?;
        Ok(affected_answer(
            self.core(move |m| m.set_instance_profile_server(&who, &profile, &server_profile))
                .await?,
        ))
    }

    /// `SetInstanceProfileServer` for `principal`, the principal first
    /// (`sss`).
    async fn set_instance_profile_server_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
        server_profile: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_as(&header, principal)?;
        Ok(affected_answer(
            self.core(move |m| m.set_instance_profile_server(&who, &profile, &server_profile))
                .await?,
        ))
    }

    /// `SetInstanceProfileShadowEnabled`: switches a Shadow of an instance
    /// profile on or off, `(ssb)`: the profile, the Shadow and the state
    /// (ARCHITECTURE.md "Switching a Shadow off"). The answer is the apply's
    /// rows, as the entry save's.
    async fn set_instance_profile_shadow_enabled(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
        shadow: String,
        enabled: bool,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_of(&header)?;
        Ok(affected_answer(
            self.core(move |m| {
                m.set_instance_profile_shadow_enabled(&who, &profile, &shadow, enabled)
            })
            .await?,
        ))
    }

    /// `SetInstanceProfileShadowEnabled` for `principal`, the principal first
    /// (`sssb`).
    async fn set_instance_profile_shadow_enabled_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
        shadow: String,
        enabled: bool,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_as(&header, principal)?;
        Ok(affected_answer(
            self.core(move |m| {
                m.set_instance_profile_shadow_enabled(&who, &profile, &shadow, enabled)
            })
            .await?,
        ))
    }

    /// `SetInstanceProfile`: points an instance at an instance profile,
    /// `(sss)`: the instance, the profile and the revision, the text of
    /// `instance-profiles.ini` the caller read.
    async fn set_instance_profile(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        instance: String,
        profile: String,
        revision: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_of(&header)?;
        Ok(affected_answer(
            self.core(move |m| m.set_instance_profile(&who, &instance, &profile, &revision))
                .await?,
        ))
    }

    /// `SetInstanceProfile` for `principal`, the principal first (`ssss`).
    async fn set_instance_profile_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        instance: String,
        profile: String,
        revision: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_as(&header, principal)?;
        Ok(affected_answer(
            self.core(move |m| m.set_instance_profile(&who, &instance, &profile, &revision))
                .await?,
        ))
    }

    /// `SetInstanceAddress`: the address an instance listens on, `(ssss)`: the
    /// instance, the host, the port as a text, and the revision, the text of
    /// `instances.ini` the caller read.
    async fn set_instance_address(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        instance: String,
        host: String,
        port: String,
        revision: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_of(&header)?;
        Ok(affected_answer(
            self.core(move |m| m.set_instance_address(&who, &instance, &host, &port, &revision))
                .await?,
        ))
    }

    /// `SetInstanceAddress` for `principal`, the principal first (`sssss`).
    async fn set_instance_address_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        instance: String,
        host: String,
        port: String,
        revision: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_as(&header, principal)?;
        Ok(affected_answer(
            self.core(move |m| m.set_instance_address(&who, &instance, &host, &port, &revision))
                .await?,
        ))
    }

    /// `SetInstanceBind`: the bind choice and the dynamic port flag of an
    /// instance, `(sssbs)`: the instance, the choice, the port as a text
    /// (ignored when the flag is ticked), the dynamic flag and the revision,
    /// the text of `instances.ini` the caller read (BL3b,
    /// ARCHITECTURE.md "Bind addresses as a choice, and a dynamic port").
    async fn set_instance_bind(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        instance: String,
        bind: String,
        port: String,
        dynamic: bool,
        revision: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_of(&header)?;
        Ok(affected_answer(
            self.core(move |m| {
                m.set_instance_bind(&who, &instance, &bind, &port, dynamic, &revision)
            })
            .await?,
        ))
    }

    /// `SetInstanceBind` for `principal`, the principal first (`ssssbs`). The
    /// verb takes one argument more than the rule's bound counts.
    #[allow(clippy::too_many_arguments)]
    async fn set_instance_bind_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        instance: String,
        bind: String,
        port: String,
        dynamic: bool,
        revision: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_as(&header, principal)?;
        Ok(affected_answer(
            self.core(move |m| {
                m.set_instance_bind(&who, &instance, &bind, &port, dynamic, &revision)
            })
            .await?,
        ))
    }

    /// `CreateInstance`: writes the record section, the render and the
    /// assignment of a new instance, `(ssssq)`: the engine, the INSTANCE
    /// profile it runs, the label, the host and the port (UL1b,
    /// `ARCHITECTURE.md` "Amendment: generated ids", "The verb": no id, the id
    /// is drawn; the empty label names none, the empty host leaves the server
    /// profile's bind, a port of `0` names none and the create proposes the
    /// lowest free one). The reply is the drawn id beside the port, `(sq)`.
    /// The body of the retired verb, `(sss)`, is no call: zbus answers the
    /// signature mismatch and the manager writes nothing.
    async fn create_instance(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        engine: String,
        instance_profile: String,
        label: String,
        hostname: String,
        port: u16,
    ) -> Result<(String, u16), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| {
                m.create_instance_generated(
                    &who,
                    &engine,
                    &instance_profile,
                    &label,
                    &hostname,
                    &port_text(port),
                )
            })
            .await?)
    }

    /// `CreateInstance` for `principal`, the principal first as every `As`
    /// method has it (`sssssq`), answering the drawn id beside the port. The
    /// verb takes one argument more than the rule's bound counts.
    #[allow(clippy::too_many_arguments)]
    async fn create_instance_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        engine: String,
        instance_profile: String,
        label: String,
        hostname: String,
        port: u16,
    ) -> Result<(String, u16), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| {
                m.create_instance_generated(
                    &who,
                    &engine,
                    &instance_profile,
                    &label,
                    &hostname,
                    &port_text(port),
                )
            })
            .await?)
    }

    /// `RemoveInstance`: takes an instance away, `(s)`, its id, the id a create
    /// answered (UL1b).
    async fn remove_instance(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        id: String,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self.core(move |m| m.remove_instance(&who, &id)).await?)
    }

    /// `RemoveInstance` for `principal`, the principal first (`ss`).
    async fn remove_instance_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        id: String,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self.core(move |m| m.remove_instance(&who, &id)).await?)
    }

    /// `CreateModelProfile`: writes a new model profile, `(ssa(ss))`, the id,
    /// the profile to copy (`""` for none) and the keys of the file pick. Its
    /// reply is the unit.
    async fn create_model_profile(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
        from: String,
        values: Vec<(String, String)>,
    ) -> Result<(), Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.create_model_profile(&who, &profile, &from, &values))
            .await?)
    }

    /// `CreateModelProfile` for `principal`, the principal first as every `As`
    /// method has it (`sssa(ss)`).
    async fn create_model_profile_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
        from: String,
        values: Vec<(String, String)>,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.create_model_profile(&who, &profile, &from, &values))
            .await?)
    }

    /// `CreateServerProfileNamed`: writes a new server profile whose id the
    /// manager draws, `(sss)`: the engine, the name and the profile to copy
    /// (`""` for a fresh one). Its reply is the drawn id (N5t).
    async fn create_server_profile_named(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        engine: String,
        name: String,
        from: String,
    ) -> Result<String, Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.create_server_profile_named(&who, &engine, &name, &from))
            .await?)
    }

    /// `CreateServerProfileNamed` for `principal`, the principal first (`ssss`).
    async fn create_server_profile_named_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        engine: String,
        name: String,
        from: String,
    ) -> Result<String, Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.create_server_profile_named(&who, &engine, &name, &from))
            .await?)
    }

    /// `CreateInstanceProfileNamed`: writes a new instance profile whose id the
    /// manager draws, `(sss)`: the name, the server profile it runs and the
    /// profile to copy (`""` for a fresh one). Its reply is the drawn id (N5t).
    async fn create_instance_profile_named(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        name: String,
        server_profile: String,
        from: String,
    ) -> Result<String, Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| {
                m.create_instance_profile_named(&who, &name, &server_profile, &from, None)
            })
            .await?)
    }

    /// `CreateInstanceProfileNamed` for `principal`, the principal first (`ssss`).
    async fn create_instance_profile_named_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        name: String,
        server_profile: String,
        from: String,
    ) -> Result<String, Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| {
                m.create_instance_profile_named(&who, &name, &server_profile, &from, None)
            })
            .await?)
    }

    /// `CreateInstanceProfileNamedCarrying`: writes a new instance profile
    /// whose id the manager draws, copying `from` and carrying only the listed
    /// entries, `(sssas)`: the name, the server profile it runs, the profile to
    /// copy and the model ids to carry. Its reply is the drawn id (N5t, S20b).
    async fn create_instance_profile_named_carrying(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        name: String,
        server_profile: String,
        from: String,
        carry: Vec<String>,
    ) -> Result<String, Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| {
                let carry: Vec<&str> = carry.iter().map(String::as_str).collect();
                m.create_instance_profile_named(&who, &name, &server_profile, &from, Some(&carry))
            })
            .await?)
    }

    /// `CreateInstanceProfileNamedCarrying` for `principal`, the principal
    /// first (`ssssas`).
    async fn create_instance_profile_named_carrying_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        name: String,
        server_profile: String,
        from: String,
        carry: Vec<String>,
    ) -> Result<String, Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| {
                let carry: Vec<&str> = carry.iter().map(String::as_str).collect();
                m.create_instance_profile_named(&who, &name, &server_profile, &from, Some(&carry))
            })
            .await?)
    }

    /// `CreateModelProfileNamed`: writes a new model profile whose id the
    /// manager draws, `(ssa(ss))`: the name, the profile to copy (`""` for
    /// none) and the keys of the file pick. Its reply is the drawn id (N5t).
    async fn create_model_profile_named(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        name: String,
        from: String,
        values: Vec<(String, String)>,
    ) -> Result<String, Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.create_model_profile_named(&who, &name, &from, &values))
            .await?)
    }

    /// `CreateModelProfileNamed` for `principal`, the principal first (`sssa(ss)`).
    async fn create_model_profile_named_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        name: String,
        from: String,
        values: Vec<(String, String)>,
    ) -> Result<String, Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.create_model_profile_named(&who, &name, &from, &values))
            .await?)
    }

    /// `CreateModelProfileInEngine`: writes a new model profile in the engine `engine` names,
    /// whose id the manager draws, `(sssa(ss))`: the engine, the name, the profile to copy (`""`
    /// for none) and the keys of the file pick. Its reply is the drawn id (S7m4).
    async fn create_model_profile_in_engine(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        engine: String,
        name: String,
        from: String,
        values: Vec<(String, String)>,
    ) -> Result<String, Error> {
        let who = requester_of(&header)?;
        Ok(self
            .core(move |m| m.create_model_profile_in_engine(&who, &engine, &name, &from, &values))
            .await?)
    }

    /// `CreateModelProfileInEngine` for `principal`, the principal first (`ssssa(ss)`).
    async fn create_model_profile_in_engine_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        engine: String,
        name: String,
        from: String,
        values: Vec<(String, String)>,
    ) -> Result<String, Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.create_model_profile_in_engine(&who, &engine, &name, &from, &values))
            .await?)
    }

    /// `DeleteModelProfile`: removes a switched-off, unassigned model profile,
    /// `(s)`, its id.
    async fn delete_model_profile(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_of(&header)?;
        Ok(affected_answer(
            self.core(move |m| m.delete_model_profile(&who, &profile))
                .await?,
        ))
    }

    /// `DeleteModelProfile` for `principal`, the principal first (`ss`).
    async fn delete_model_profile_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_as(&header, principal)?;
        Ok(affected_answer(
            self.core(move |m| m.delete_model_profile(&who, &profile))
                .await?,
        ))
    }

    /// `DeleteModelProfileWithFiles`: the delete of a model profile with its
    /// files, `(s profile, as roles, b even_if_shared)`, the roles the wire
    /// words of `pai_core::client::role_word` (CM3b). The refusals come first
    /// and remove nothing: an unknown id, an instance profile listing it, and,
    /// unless `even_if_shared`, a file of an asked role another profile still
    /// links. The reply is the child's report, `deleted_files_row`. Guarded as
    /// `configure` is.
    async fn delete_model_profile_with_files(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        profile: String,
        roles: Vec<String>,
        even_if_shared: bool,
    ) -> Result<DeletedFilesBusRow, Error> {
        let who = requester_of(&header)?;
        let roles = roles_of(roles)?;
        Ok(deleted_files_row(
            self.core(move |m| {
                m.delete_model_profile_with_files(&who, &profile, &roles, even_if_shared)
            })
            .await?,
        ))
    }

    /// `DeleteModelProfileWithFiles` for `principal`, the principal first
    /// (`ssasb`).
    async fn delete_model_profile_with_files_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        profile: String,
        roles: Vec<String>,
        even_if_shared: bool,
    ) -> Result<DeletedFilesBusRow, Error> {
        let who = requester_as(&header, principal)?;
        let roles = roles_of(roles)?;
        Ok(deleted_files_row(
            self.core(move |m| {
                m.delete_model_profile_with_files(&who, &profile, &roles, even_if_shared)
            })
            .await?,
        ))
    }

    /// `ReadFile` for `principal`. The reply has the plain method's shape;
    /// a member of `pai` may configure, so a member's read is never withheld.
    async fn read_file_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        name: String,
    ) -> Result<(bool, String, bool), Error> {
        let who = requester_as(&header, principal)?;
        Ok(
            match self.core(move |m| m.read_file(Some(&who), &name)).await? {
                Some(file) => (true, file.text, file.withheld),
                None => (false, String::new(), false),
            },
        )
    }

    /// `WriteFile` for `principal`.
    async fn write_file_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        name: String,
        contents: String,
        keep_api_key: bool,
    ) -> Result<(), Error> {
        let who = requester_as(&header, principal)?;
        Ok(self
            .core(move |m| m.write_file(&who, &name, &contents, keep_api_key))
            .await?)
    }

    /// `WriteFileIf` for `principal`.
    async fn write_file_if_as(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        principal: String,
        name: String,
        contents: String,
        expected: String,
    ) -> Result<AffectedAnswer, Error> {
        let who = requester_as(&header, principal)?;
        Ok(affected_answer(
            self.core(move |m| m.write_file_if(&who, &name, &contents, &expected))
                .await?,
        ))
    }

    /// The framework version this manager was built with, beside the protocol
    /// number of the `As` methods. It asks nothing of anybody: every caller
    /// gets it, a call with no sender included.
    async fn version(&self) -> (String, u32) {
        (env!("CARGO_PKG_VERSION").to_string(), PROTOCOL)
    }
}

/// BLs3: the seam of the unit journal read (ARCHITECTURE.md, "BLs: a start
/// that fails at once is reported as failed", decision 4): asked the
/// `InvocationID` of one run, it answers the first error line of that run's
/// journal, `None` when the read fails or the journal has no error line. The
/// production implementation runs `journalctl` as a child; a test implements
/// it in-process, as [`super::download::DownloadChild`] is faked.
pub trait UnitJournal: Send + Sync {
    fn error_line(&self, invocation: &[u8]) -> Option<String>;
}

/// The bound of the journal read: past it the child is killed rather than
/// waited on forever (ARCHITECTURE.md, BLs decision 4: at most 2 s).
const JOURNAL_BOUND: std::time::Duration = std::time::Duration::from_secs(2);
/// How much of the journal one read keeps, and how long its reader is picked
/// up after the child is gone before the read answers nothing.
const JOURNAL_CAP: u64 = 64 << 10;
const JOURNAL_PICKUP: std::time::Duration = std::time::Duration::from_secs(1);

/// BLs3: the program the production journal read runs.
pub(crate) fn journal_program() -> &'static str {
    "/usr/bin/journalctl"
}

/// The production journal read: `journalctl _SYSTEMD_INVOCATION_ID=<hex>
/// -o cat --no-pager`, the run's text, the first error line of it.
struct Journalctl;

impl UnitJournal for Journalctl {
    fn error_line(&self, invocation: &[u8]) -> Option<String> {
        use std::io::Read;
        use std::process::{Command, Stdio};

        let hex: String = invocation
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let mut child = Command::new(journal_program())
            .arg(format!("_SYSTEMD_INVOCATION_ID={hex}"))
            .arg("-o")
            .arg("cat")
            .arg("--no-pager")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let Some(stdout) = child.stdout.take() else {
            // The child is killed and reaped rather than left running.
            let _ = child.kill();
            let _ = child.wait();
            return None;
        };
        // The text is read to its end on its own thread, kept to the cap, so
        // a child writing more than a pipe buffer is never stopped by the
        // full pipe.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut text = Vec::new();
            let _ = stdout.take(JOURNAL_CAP).read_to_end(&mut text);
            let _ = tx.send(text);
        });
        // The child is waited with a bound and killed past it, then reaped.
        let at = std::time::Instant::now();
        let done = loop {
            match child.try_wait() {
                Ok(Some(_)) => break true,
                Ok(None) if at.elapsed() < JOURNAL_BOUND => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                _ => break false,
            }
        };
        if !done {
            let _ = child.kill();
            let _ = child.wait();
        }
        // The child is gone, so its end of the pipe is closed and the reader
        // ends; past the pickup grace the reader is left detached and the
        // read answers nothing.
        let text = rx.recv_timeout(JOURNAL_PICKUP).ok()?;
        pai_core::unit_failure::first_error_line(&String::from_utf8_lossy(&text))
    }
}

/// [`ServiceControl`] over systemd's D-Bus API (`org.freedesktop.systemd1.Manager`
/// `StartUnit` / `StopUnit` / `RestartUnit` / `TryRestartUnit`, mode "replace",
/// on the unit named: an instance's `llama.cpp@<id>.service`, a framework
/// component's service name; the state is the unit's `ActiveState`, a unit
/// not loaded reading as inactive; the start at boot is its unit file state
/// "enabled", changed by `EnableUnitFiles` / `DisableUnitFiles` then
/// `Reload`, as `systemctl enable/disable` does). The start, stop and state
/// are checked in a real run; the start at boot against a stand-in too.
/// Its connection is not the one the interface is served on: a blocking
/// call from a method handler would stall that connection's own executor.
pub struct SystemdService {
    conn: Connection,
    /// BLs3: the journal read of a failed run's error line, [`Journalctl`]
    /// unless wired otherwise.
    journal: Arc<dyn UnitJournal>,
}

impl SystemdService {
    pub fn new(conn: Connection) -> Self {
        Self {
            conn,
            journal: Arc::new(Journalctl),
        }
    }

    /// BLs3: the journal read wired in place of the [`Journalctl`] child (a
    /// test wires its fake).
    pub fn with_journal(mut self, journal: impl UnitJournal + 'static) -> Self {
        self.journal = Arc::new(journal);
        self
    }

    /// A unit job (`StartUnit`, `StopUnit`, `RestartUnit`, `TryRestartUnit`,
    /// mode "replace") on `unit`, named whole: an instance's unit is
    /// `llama.cpp@<id>.service`, a framework component's its service name.
    fn unit_job(&self, method: &str, unit: &str) -> Result<(), ServiceError> {
        self.manager()?
            .call::<_, _, OwnedObjectPath>(method, &(unit, "replace"))
            .map(|_job| ())
            .map_err(service_error)
    }

    /// The state of `unit` from its `ActiveState` and its queued job, `None`
    /// when its `LoadState` is "not-found".
    fn unit_state(&self, unit: &str) -> Result<Option<UnitState>, ServiceError> {
        let path: OwnedObjectPath = self
            .manager()?
            .call("LoadUnit", &(unit,))
            .map_err(service_error)?;
        let proxy = Proxy::new(
            &self.conn,
            "org.freedesktop.systemd1",
            path,
            "org.freedesktop.systemd1.Unit",
        )
        .map_err(service_error)?;
        let load: String = proxy.get_property("LoadState").map_err(service_error)?;
        if load == "not-found" {
            return Ok(None);
        }
        let state: String = proxy.get_property("ActiveState").map_err(service_error)?;
        let job = self.queued_job(&proxy);
        Ok(Some(unit_state_of(&state, job.as_deref())))
    }

    /// BLs2: the type of the job queued on `unit` (the unit's `Job` property
    /// gives the job's id and the path of its object, a job id of 0 meaning
    /// none; the `JobType` of the object at the path is the type,
    /// org.freedesktop.systemd1(5)). `None` when no job is queued or the read
    /// fails: the state then answers the `ActiveState` alone.
    fn queued_job(&self, unit: &Proxy<'_>) -> Option<String> {
        let (id, path): (u32, OwnedObjectPath) = unit.get_property("Job").ok()?;
        if id == 0 {
            return None;
        }
        let job = Proxy::new(
            &self.conn,
            "org.freedesktop.systemd1",
            path,
            "org.freedesktop.systemd1.Job",
        )
        .ok()?;
        job.get_property("JobType").ok()
    }

    fn unit_enabled(&self, unit: &str) -> Result<bool, ServiceError> {
        let state: String = self
            .manager()?
            .call("GetUnitFileState", &(unit,))
            .map_err(service_error)?;
        Ok(state == "enabled")
    }

    /// NS7a: `ResetFailedUnit` on `unit`, the failed state cleared so a unit
    /// that failed can start again (`systemctl reset-failed`,
    /// org.freedesktop.systemd1(5)). A unit systemd has unloaded has no
    /// failed state to reset: its not-loaded answer is no failure here.
    fn reset_failed(&self, unit: &str) -> Result<(), ServiceError> {
        match self
            .manager()?
            .call::<_, _, ()>("ResetFailedUnit", &(unit,))
        {
            Err(e) if not_loaded(&e) => Ok(()),
            other => other.map_err(service_error),
        }
    }

    /// NS7a: `EnableUnitFiles` on `unit`, runtime and force false, as
    /// `systemctl enable` makes it; the manager is reloaded by the caller.
    fn enable_unit(&self, unit: &str) -> Result<(), ServiceError> {
        let units: &[&str] = &[unit];
        self.manager()?
            .call::<_, _, (bool, Vec<(String, String, String)>)>(
                "EnableUnitFiles",
                &(units, false, false),
            )
            .map(|_changes| ())
            .map_err(service_error)
    }

    /// NS7a: `DisableUnitFiles` on `unit`, runtime false; the manager is
    /// reloaded by the caller.
    fn disable_unit(&self, unit: &str) -> Result<(), ServiceError> {
        let units: &[&str] = &[unit];
        self.manager()?
            .call::<_, _, Vec<(String, String, String)>>("DisableUnitFiles", &(units, false))
            .map(|_changes| ())
            .map_err(service_error)
    }

    /// NS7a: `Reload`, the manager re-reads its unit files
    /// (`systemctl daemon-reload`).
    fn reload(&self) -> Result<(), ServiceError> {
        self.manager()?
            .call::<_, _, ()>("Reload", &())
            .map_err(service_error)
    }

    fn manager(&self) -> Result<Proxy<'_>, ServiceError> {
        Proxy::new(
            &self.conn,
            "org.freedesktop.systemd1",
            "/org/freedesktop/systemd1",
            "org.freedesktop.systemd1.Manager",
        )
        .map_err(service_error)
    }
}

/// The state of a unit from its `ActiveState` and the type of its queued job
/// (`Job`, read through the job's `JobType`): a queued `start` or `restart`
/// over an `inactive` or `failed` unit reads `Activating`, the job already
/// queued while the unit still shows the state before it; with no job, or a
/// job of another type, the `ActiveState` is the state.
pub(crate) fn unit_state_of(active: &str, job: Option<&str>) -> UnitState {
    if matches!(active, "inactive" | "failed") && matches!(job, Some("start") | Some("restart")) {
        return UnitState::Activating;
    }
    match active {
        "active" => UnitState::Active,
        "failed" => UnitState::Failed,
        "activating" => UnitState::Activating,
        "deactivating" => UnitState::Deactivating,
        _ => UnitState::Inactive,
    }
}

fn service_error(e: zbus::Error) -> ServiceError {
    ServiceError(e.to_string())
}

/// systemd's answer for a unit it has not loaded: the unit is not in
/// systemd's memory, where the failed state lives, so the switch's
/// `ResetFailedUnit` has nothing to reset (a unit running or failed is
/// always loaded). The switch answers such a reset ok; every other error
/// keeps ending the sequence (NS7a). `StopUnit` never needs this: it loads
/// the unit from its file first, and its own `NoSuchUnit` is the
/// not-installed case the switch's state refusal catches first. The
/// instance start's reset ignores the whole answer for the same reason
/// (BLs2).
fn not_loaded(e: &zbus::Error) -> bool {
    matches!(e, zbus::Error::MethodError(name, _, _) if name.as_str() == NO_SUCH_UNIT)
}

const NO_SUCH_UNIT: &str = "org.freedesktop.systemd1.NoSuchUnit";

impl ServiceControl for SystemdService {
    /// BLs2: the failed state cleared first (`ResetFailedUnit`, as the
    /// gateway's switch does, NS7a), so the read after the start does not
    /// show the old failure and the next start is not refused by
    /// `start-limit-hit`. A reset systemd refuses does not stop the start (a
    /// unit systemd never saw has nothing to reset). The call answers once
    /// systemd has queued the job, never waiting for it to end.
    fn start(&self, engine: Engine, id: &str) -> Result<(), ServiceError> {
        let unit = engine.unit(id);
        let _ = self.reset_failed(&unit);
        self.unit_job("StartUnit", &unit)
    }

    fn stop(&self, engine: Engine, id: &str) -> Result<(), ServiceError> {
        self.unit_job("StopUnit", &engine.unit(id))
    }

    /// BLs2: the reset [`ServiceControl::start`] makes before `StartUnit`,
    /// before the `RestartUnit`.
    fn restart(&self, engine: Engine, id: &str) -> Result<(), ServiceError> {
        let unit = engine.unit(id);
        let _ = self.reset_failed(&unit);
        self.unit_job("RestartUnit", &unit)
    }

    fn status(&self, engine: Engine, id: &str) -> Result<UnitState, ServiceError> {
        let unit = engine.unit(id);
        Ok(self.unit_state(&unit)?.unwrap_or(UnitState::Inactive))
    }

    fn boot_enabled(&self, engine: Engine, id: &str) -> Result<bool, ServiceError> {
        self.unit_enabled(&engine.unit(id))
    }

    fn set_boot_enabled(
        &self,
        engine: Engine,
        id: &str,
        enabled: bool,
    ) -> Result<(), ServiceError> {
        let unit = engine.unit(id);
        let units: &[&str] = &[unit.as_str()];
        let manager = self.manager()?;
        if enabled {
            manager
                .call::<_, _, (bool, Vec<(String, String, String)>)>(
                    "EnableUnitFiles",
                    &(units, false, false),
                )
                .map(|_changes| ())
        } else {
            manager
                .call::<_, _, Vec<(String, String, String)>>("DisableUnitFiles", &(units, false))
                .map(|_changes| ())
        }
        .map_err(service_error)?;
        manager
            .call::<_, _, ()>("Reload", &())
            .map_err(service_error)
    }

    /// systemd's own three steps, in this order: the unit's enablement gone
    /// (`DisableUnitFiles`, the `wants/` links of the next boot included), the
    /// manager reloaded so the unit is dropped from its runtime set, and the
    /// unit's failed state reset. A unit systemd has never seen has nothing to
    /// reset: `ResetFailedUnit` answering an error is not the removal's failure,
    /// while a refusal of `DisableUnitFiles` is, and nothing after it runs. The
    /// unit file itself stays on disk: the package owns it, and a later instance
    /// of the same id starts from it.
    fn remove(&self, engine: Engine, id: &str) -> Result<(), ServiceError> {
        let unit = engine.unit(id);
        let units: &[&str] = &[unit.as_str()];
        let manager = self.manager()?;
        manager
            .call::<_, _, Vec<(String, String, String)>>("DisableUnitFiles", &(units, false))
            .map_err(service_error)?;
        manager
            .call::<_, _, ()>("Reload", &())
            .map_err(service_error)?;
        let _ = manager.call::<_, _, ()>("ResetFailedUnit", &(unit.as_str(),));
        Ok(())
    }

    /// BLs3: the reason of the instance's failed run, `None` for a unit that
    /// is not failed: the unit's `Result`, `ExecMainStatus` and `ExecMainCode`
    /// of the `org.freedesktop.systemd1.Service` interface, with the first
    /// error line of the run's journal, read through [`UnitJournal`] for the
    /// unit's `InvocationID` only; an empty `InvocationID` reads no journal.
    fn failure(&self, engine: Engine, id: &str) -> Result<Option<FailureReason>, ServiceError> {
        let unit = engine.unit(id);
        let path: OwnedObjectPath = self
            .manager()?
            .call("LoadUnit", &(unit.as_str(),))
            .map_err(service_error)?;
        let proxy = Proxy::new(
            &self.conn,
            "org.freedesktop.systemd1",
            path.clone(),
            "org.freedesktop.systemd1.Unit",
        )
        .map_err(service_error)?;
        let state: String = proxy.get_property("ActiveState").map_err(service_error)?;
        if state != "failed" {
            return Ok(None);
        }
        let service = Proxy::new(
            &self.conn,
            "org.freedesktop.systemd1",
            path,
            "org.freedesktop.systemd1.Service",
        )
        .map_err(service_error)?;
        let result: String = service.get_property("Result").map_err(service_error)?;
        let status: i32 = service
            .get_property("ExecMainStatus")
            .map_err(service_error)?;
        let code: i32 = service
            .get_property("ExecMainCode")
            .map_err(service_error)?;
        let invocation: Vec<u8> = proxy.get_property("InvocationID").map_err(service_error)?;
        let line = if invocation.is_empty() {
            None
        } else {
            self.journal.error_line(&invocation)
        };
        Ok(Some(failure_reason(&UnitFailure {
            result,
            status,
            code,
            line,
        })))
    }

    /// BLs4: the `InvocationID` of the unit's last run, the identity the
    /// reason of that run is cached under, as lowercase hex: `None` when the
    /// unit has never run (the property is empty), so the manager caches
    /// nothing for it and reads the journal once per run that has one.
    fn invocation(&self, engine: Engine, id: &str) -> Result<Option<String>, ServiceError> {
        let unit = engine.unit(id);
        let path: OwnedObjectPath = self
            .manager()?
            .call("LoadUnit", &(unit.as_str(),))
            .map_err(service_error)?;
        let proxy = Proxy::new(
            &self.conn,
            "org.freedesktop.systemd1",
            path,
            "org.freedesktop.systemd1.Unit",
        )
        .map_err(service_error)?;
        let invocation: Vec<u8> = proxy.get_property("InvocationID").map_err(service_error)?;
        Ok((!invocation.is_empty()).then(|| {
            invocation
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        }))
    }
}

/// [`Authority`] over polkit (`org.freedesktop.PolicyKit1.Authority.CheckAuthorization`,
/// subject "system-bus-name" with the caller's name, AllowUserInteraction or,
/// for the quiet question, no flags;
/// any failure answers not authorized). Checked in a real run, not by tests.
/// Like [`SystemdService`], on a connection other than the served one.
pub struct PolkitAuthority {
    conn: Connection,
}

impl PolkitAuthority {
    pub fn new(conn: Connection) -> Self {
        Self { conn }
    }
}

/// The `CheckAuthorizationFlags` of a polkit check: `AllowUserInteraction`
/// when the caller may be prompted, `None` otherwise.
pub fn check_flags(allow_interaction: bool) -> u32 {
    u32::from(allow_interaction)
}

impl PolkitAuthority {
    /// polkit's answer for `caller` and `action` with `flags`; a challenge
    /// (the caller would have to authenticate) and any failure are false.
    fn check(&self, caller: &Caller, action: Action, flags: u32) -> bool {
        use std::collections::HashMap;
        use zbus::zvariant::Value;
        let subject = (
            "system-bus-name",
            HashMap::from([("name", Value::from(caller.0.as_str()))]),
        );
        let details: HashMap<&str, &str> = HashMap::new();
        let result = Proxy::new(
            &self.conn,
            "org.freedesktop.PolicyKit1",
            "/org/freedesktop/PolicyKit1/Authority",
            "org.freedesktop.PolicyKit1.Authority",
        )
        .and_then(|authority| {
            authority.call::<_, _, (bool, bool, HashMap<String, String>)>(
                "CheckAuthorization",
                &(subject, action.id(), details, flags, ""),
            )
        });
        matches!(result, Ok((true, _, _)))
    }
}

impl Authority for PolkitAuthority {
    fn is_authorized_quietly(&self, caller: &Caller, action: Action) -> bool {
        self.check(caller, action, check_flags(false))
    }

    fn is_authorized(&self, caller: &Caller, action: Action) -> bool {
        self.check(caller, action, check_flags(true))
    }

    /// The caller's uid from the bus (`GetConnectionUnixUser`) against the
    /// uid of the user `private-ai-bff`, both looked up at each call.
    fn is_bff(&self, caller: &Caller) -> bool {
        is_bff_uid(self.caller_uid(caller), super::accounts::uid_of(BFF_USER))
    }

    /// The caller's uid against the uid of the gateway's account, as `is_bff`.
    fn is_gateway(&self, caller: &Caller) -> bool {
        is_gateway_uid(
            self.caller_uid(caller),
            super::accounts::uid_of(GATEWAY_USER),
        )
    }

    /// The account name of the caller's uid (`getpwuid_r` through nix); None
    /// when the bus does not name a uid or the uid has no account.
    fn account_name(&self, caller: &Caller) -> Option<String> {
        let uid = nix::unistd::Uid::from_raw(self.caller_uid(caller)?);
        nix::unistd::User::from_uid(uid)
            .ok()
            .flatten()
            .map(|user| user.name)
    }
}

impl PolkitAuthority {
    /// The caller's uid as the bus reports it (`GetConnectionUnixUser`); None
    /// for a failed lookup.
    fn caller_uid(&self, caller: &Caller) -> Option<u32> {
        let bus = zbus::blocking::fdo::DBusProxy::new(&self.conn).ok()?;
        let name = zbus::names::BusName::try_from(caller.0.as_str()).ok()?;
        bus.get_connection_unix_user(name).ok()
    }
}

/// The bff's system user (its sysusers.d entry).
const BFF_USER: &str = "private-ai-bff";

/// The gateway's system user (its sysusers.d entry, GW2b2).
const GATEWAY_USER: &str = "private-ai-gateway";

/// Whether a caller whose uid is `caller_uid` (the bus's
/// `GetConnectionUnixUser`) is the bff, whose account `private-ai-bff` has
/// `bff_uid`; either unknown (a failed lookup, no such user) is false.
pub fn is_bff_uid(caller_uid: Option<u32>, bff_uid: Option<u32>) -> bool {
    caller_uid.is_some() && caller_uid == bff_uid
}

/// Whether a caller whose uid is `caller_uid` is the gateway, whose account
/// `private-ai-gateway` has `gateway_uid`; either unknown is nobody, and root is
/// refused whatever the account says (GW2b2).
pub fn is_gateway_uid(caller_uid: Option<u32>, gateway_uid: Option<u32>) -> bool {
    matches!((caller_uid, gateway_uid), (Some(caller), Some(gateway)) if caller == gateway && caller != 0)
}

/// The framework's own units over systemd: the reads and the restart.
pub struct SystemdComponents {
    systemd: SystemdService,
}

impl SystemdComponents {
    pub fn new(conn: Connection) -> Self {
        Self {
            systemd: SystemdService::new(conn),
        }
    }
}

fn component_unit(component: super::service::Component) -> String {
    use super::service::Component;
    let name = match component {
        Component::Bff => pai_core::bff_cfg::SERVICE_NAME,
        Component::Gateway => pai_core::gateway_cfg::SERVICE_NAME,
    };
    format!("{name}.service")
}

impl super::service::ComponentControl for SystemdComponents {
    /// `RestartUnit` on the component's unit, mode "replace": systemd
    /// queues the job and the call answers before the unit has restarted;
    /// a unit not running is started by it (org.freedesktop.systemd1(5)).
    fn restart(&self, c: super::service::Component) -> Result<(), ServiceError> {
        self.systemd.unit_job("RestartUnit", &component_unit(c))
    }
    /// `TryRestartUnit` on the component's unit, mode "replace": a unit not
    /// running is left alone by it (org.freedesktop.systemd1(5)).
    fn try_restart(&self, c: super::service::Component) -> Result<(), ServiceError> {
        self.systemd.unit_job("TryRestartUnit", &component_unit(c))
    }
    fn state(&self, c: super::service::Component) -> Result<Option<UnitState>, ServiceError> {
        self.systemd.unit_state(&component_unit(c))
    }
    fn enabled(&self, c: super::service::Component) -> Result<bool, ServiceError> {
        self.systemd.unit_enabled(&component_unit(c))
    }
    fn set_enabled(&self, _: super::service::Component, _: bool) -> Result<(), ServiceError> {
        Err(ServiceError("not implemented".into()))
    }
    /// NS7a: the gateway's switch, one systemd call each (`set_gateway_enabled`
    /// runs them in the order of ARCHITECTURE.md "SetGatewayEnabled").
    fn reset_failed(&self, c: super::service::Component) -> Result<(), ServiceError> {
        self.systemd.reset_failed(&component_unit(c))
    }
    fn enable(&self, c: super::service::Component) -> Result<(), ServiceError> {
        self.systemd.enable_unit(&component_unit(c))
    }
    fn disable(&self, c: super::service::Component) -> Result<(), ServiceError> {
        self.systemd.disable_unit(&component_unit(c))
    }
    fn start(&self, c: super::service::Component) -> Result<(), ServiceError> {
        self.systemd.unit_job("StartUnit", &component_unit(c))
    }
    fn stop(&self, c: super::service::Component) -> Result<(), ServiceError> {
        self.systemd.unit_job("StopUnit", &component_unit(c))
    }
    fn reload(&self) -> Result<(), ServiceError> {
        self.systemd.reload()
    }
}

/// The production manager `serve()` wires, over the systemd client `client`.
pub fn build_manager(
    client: Connection,
) -> Manager<SystemdService, PolkitAuthority, SystemResolver> {
    Manager::new(
        SystemdService::new(client.clone()),
        PolkitAuthority::new(client.clone()),
        SystemResolver,
    )
    // Every record goes on stderr, which the unit sends to the journal.
    .with_log(WriterLog::new(std::sync::Arc::new(std::sync::Mutex::new(
        std::io::stderr(),
    ))))
    // The memory check measures against the node's own cards.
    .with_gpus(ProbedGpus::for_node())
    // The create of an instance whose caller names no id draws its 8 hex
    // digits from the node's own source.
    .with_id_random(os_random())
    // The node-info read answers the host: os-release, the kernel, the PCI
    // tree, and the cached Vulkan child.
    .with_node_facts(HostNodeFacts::for_node())
    // The framework's own units (the web service and the gateway) over systemd.
    .with_components(SystemdComponents::new(client))
    // CM3: the download child, the manager's own executable run as the
    // instance account with the same privilege drop as the probe, without a
    // bound: a download runs as long as the transfer takes.
    .with_download_child(super::download::DownloadSpawner::new(
        std::env::current_exe().unwrap_or_default(),
        super::service::INSTANCE_GROUP,
    ))
    // CM3b: the removal child, the manager's own executable run as the
    // instance account with the same privilege drop: a delete of a model
    // profile's files runs through it, never as root.
    .with_remove_child(super::remove_files::RemoveSpawner::new(
        std::env::current_exe().unwrap_or_default(),
        super::service::INSTANCE_GROUP,
    ))
    // CM5: the adoption child, the manager's own executable run as the
    // instance account with the same privilege drop: the cache folders are
    // adopted through it, never as root.
    .with_adopt_child(super::adopt::AdoptSpawner::new(
        std::env::current_exe().unwrap_or_default(),
        super::service::INSTANCE_GROUP,
    ))
}

/// The system-bus service: [`ManagerInterface`] over systemd and polkit
/// served at [`OBJECT_PATH`] under [`BUS_NAME`]; it starts no instance:
/// systemd starts the enabled ones at boot. The connection to keep alive
/// while serving.
pub fn serve() -> zbus::Result<Connection> {
    let client = Connection::system()?;
    let core = Arc::new(build_manager(client));
    // An install of the old model files is migrated before anything reads them,
    // and the instances read `models@<id>.ini`, so the pool on disk is rendered
    // before anyone can ask for it. A render that fails leaves the files as
    // they are, names its instance in the log, and the next write of a pool
    // file renders again.
    let failures = core.start_up();
    core.report_render_failures(&failures);
    let connection = zbus::blocking::connection::Builder::system()?
        .serve_at(OBJECT_PATH, ManagerInterface::new(core.clone()))?
        .name(BUS_NAME)?
        .build()?;
    // M8: the re-key of the instances runs once the name is owned, in a thread
    // nothing joins: a stop's wait of up to 620 s never holds the service's
    // exit. A SIGTERM mid-way ends the thread with the process; the next start
    // reads the record's `Rekey*` keys and resumes (`rekey_instance`).
    let rekey = core.clone();
    if !core.rekey_failed() {
        std::thread::spawn(move || {
            rekey.rekey_instances();
        });
    }
    // The engine switcher's thread, which nothing joins: what it holds is in memory only.
    let switching = core.clone();
    std::thread::spawn(move || switching.run_switcher());
    Ok(connection)
}

#[cfg(test)]
#[path = "dbus_tests.rs"]
mod tests;
// The items the moved file declares at its top level: every
// caller names them here, as it always did.
#[cfg(test)]
pub(crate) use tests::*;
