//! [`ManagerClient`] over D-Bus: interface `org.privateai.Manager1` at
//! `/org/privateai/Manager1`, on the system bus or on a given connection.
//!
//! A client [`DbusClient::acting_for`] a signed-in user vouches for: `Start`,
//! `Stop`, `Restart`, `ReadFile`, `WriteFile`, `WriteFileIf`,
//! `SetBootEnabled`,
//! `CreateServerProfile`, `DeleteServerProfile`, `CopyServerProfile`,
//! `CopyInstanceProfile`, `CopyInstanceProfileCarrying` and
//! `SetInstanceTags` and `SetInstanceLabel` and `SetModelProfileTags` and
//! `ModelInfo` and `NodeInfo` and
//! `ModelFiles` and `LinkedFiles` and
//! `DeleteModelProfileWithFiles` and `StartDownload` and `Downloads` and
//! `CancelDownload` and `DiscardDownload` go as the `As` form of the same
//! method, with the user's name as
//! its first argument
//! (the manager answers a principal for the bff's account alone) and answers
//! the plain method's shape. The methods that need no right are unchanged,
//! `Instances` among them: the name the caller vouches for is no credential.
//!
//! ```text
//! StartAs(s principal, s id)          ReadFileAs(s principal, s name)
//! StopAs(s principal, s id)           RestartAs(s principal, s id)
//! SetBootEnabledAs(s principal, s id, b enabled)
//! WriteFileAs(s principal, s name, s contents, b keep_api_key)
//! WriteFileIfAs(s principal, s name, s contents, s expected)
//! CreateServerProfileAs(s principal, s engine, s profile, q port)
//! DeleteServerProfileAs(s principal, s engine, s profile)
//! CopyServerProfileAs(s principal, s engine, s from, s profile)
//! CopyInstanceProfileAs(s principal, s from, s profile)
//! CopyInstanceProfileCarrying(s from, s profile, as carry)
//! CopyInstanceProfileCarryingAs(s principal, s from, s profile, as carry)
//! CreateInstanceProfileNamedCarrying(s name, s server_profile, s from,
//!                                    as carry) -> s  (the drawn id)
//! CreateInstanceProfileNamedCarryingAs(s principal, s name, s server_profile,
//!                                      s from, as carry)   (the same reply)
//! SetInstanceTagsAs(s principal, s instance, as tags)
//! SetInstanceLabel(s instance, s label)
//! SetInstanceLabelAs(s principal, s instance, s label)
//! SetInstanceGroup(s instance, s group)
//! SetInstanceGroupAs(s principal, s instance, s group)
//! SetInstanceGatewayStart(s instance, b on)
//! SetInstanceGatewayStartAs(s principal, s instance, b on)
//! SetInstanceTurns(s instance, as with)
//! SetInstanceTurnsAs(s principal, s instance, as with)
//! SetModelProfileTags(s profile, as tags)
//! SetModelProfileTagsAs(s principal, s profile, as tags)
//! ModelInfo(s profile) -> (s model, (b has_info, t block_count, b moe,
//!                                    t expert_count, t expert_used,
//!                                    t mtp_heads, a(st) tensors,
//!                                    b tensors_truncated,
//!                                    s architecture, i architecture_known),
//!                          (s key, as args))
//! ModelInfoAs(s principal, s profile)    (the same reply)
//! NodeInfo() -> (s name, s version, s kernel, s vulkan, a(sssssbss) gpus)
//! NodeInfoAs(s principal)                (the same reply)
//! ModelFiles() -> (s dir, a(sttbs) files, b truncated, (s key, as args))
//! ModelFilesAs(s principal)              (the same reply)
//! LinkedFiles(s profile) -> a(ssastasb)  (role word, path, every shard's
//!                                          path, size, the other profiles
//!                                          that link it, deletable)
//! LinkedFilesAs(s principal, s profile)   (the same reply)
//! DeleteModelProfileWithFiles(s profile, as roles, b even_if_shared)
//!   -> (a(st) removed, a(sas) kept, a(ss) failed, as dirs_removed, as outside, as strata_kept)
//! DeleteModelProfileWithFilesAs(s principal, s profile, as roles,
//!                               b even_if_shared)   (the same reply)
//! StartDownload(s repo, s file, as sidecars, s name) -> s  (the drawn id)
//! StartDownloadAs(s principal, s repo, s file, as sidecars, s name)
//!                                   (the same reply)
//! Downloads() -> a(ssttsssssssss)  (job, state word, bytes done, bytes total,
//!                            the profile a done job created, the error of a
//!                            failed one: each empty when unset, then the
//!                            profile name and the repository the job asked
//!                            for, then the engine, the phase, the Shadow and
//!                            the source profile)
//! DownloadsAs(s principal)           (the same reply)
//! CancelDownload(s job)
//! CancelDownloadAs(s principal, s job)
//! DiscardDownload(s job)
//! DiscardDownloadAs(s principal, s job)
//! StrataScanAs(s principal, s profile)  (the JSON text of Strata's scan)
//! StartStrataPrepareAs(s principal, s profile, u build,
//!                      s instance_profile, b mtp, b vision) -> s  (the drawn id;
//!                      the empty instance_profile names no Shadow)
//! ModelOrigin(s profile) -> (b found, s repo, s tag, s commit, as sidecars)
//!   (found false: the profile's model file has no origin row)
//! ModelOriginAs(s principal, s profile)   (the same reply)
//! Instances() -> a(sssqasasssss)  (id, engine, server profile, port, profile
//!                                   tags, instance tags, label, instance
//!                                   profile, hostname, display: each empty
//!                                   when unset)
//! InstanceStates() -> a(sbssasbsbssas)  (id, converged, reason key, reason args,
//!                                   restart pending: the states of the apply;
//!                                   then the group, empty for none, the start
//!                                   mark, and the switch: phase, empty for
//!                                   none, target and the ids being stopped)
//! CreateInstance(s engine, s instance_profile, s label, s host, q port)
//!                                   -> (s id, q port)  (UL1b: the verb names
//!                                   no id, the manager draws it and answers
//!                                   it beside the port; an empty label and
//!                                   host name none, a port of 0 names none
//!                                   and the create proposes one. The body of
//!                                   the retired verb, `(s s s)`, is no call.)
//! CreateInstanceAs(s principal, s engine, s instance_profile, s label,
//!                                   s host, q port)     (same answer)
//! ServerProfiles() -> a(ssqass)       (id, engine, port, tags, instance)
//! Version() -> (s version, u protocol)
//! ModelsDir() -> s                    (the setting's folder, "" when absent)
//! CreateApiKey(s name) -> s           (GW2b: the key's text, answered once)
//! CreateApiKeyAs(s principal, s name) -> s   (the same)
//! ListApiKeys() -> a(ssxs)            (id, name, created, created by: the
//!                                      keys' rows, never their hash)
//! ListApiKeysAs(s principal)          (the same reply)
//! DeleteApiKey(s id)
//! DeleteApiKeyAs(s principal, s id)
//! ```

use super::{
    download_state_of_word, gateway_config_of, gateway_reply_refused, node_interfaces_of,
    node_interfaces_refused, node_settings_of, node_settings_refused, role_of_word, role_word,
    Affected, ApiKeyInfo, ClientError, DeletedFiles, DeviceInfo, DownloadJob, GatewayConfig,
    InstanceInfo, InstanceProfileInfo, InstanceState, InstanceSwitching, LinkedFileRow,
    ManagerClient, ManagerFile, ManagerVersion, ModelFacts, ModelFileRow, ModelFilesReply,
    ModelInfoReply, ModelOrigin, ModelProfileSource, NodeDevices, NodeInfoReply, NodeSettingsReply,
    NotConverged, NotConvergedRow, ProfileName, Reason, ServerProfileInfo, TensorRow,
};
use crate::api_keys::{self, Key};
use crate::host::OsInfo;
use crate::linked_files::{LinkedFile, Outcome};
use crate::unit_failure::wire_reason;
use crate::vulkan::{status_of, Driver, NodeGpu, Status};
use std::path::PathBuf;
use zbus::blocking::Connection;
use zbus::export::serde::Serialize;
use zbus::message::Message;
use zbus::zvariant::DynamicType;

/// The well-known name the manager owns on the system bus.
pub const BUS_NAME: &str = "org.privateai.Manager1";
/// The object the interface is served at.
pub const OBJECT_PATH: &str = "/org/privateai/Manager1";
/// The interface name.
pub const INTERFACE: &str = "org.privateai.Manager1";

/// The D-Bus error for a method the served object does not have: a manager
/// built before `Version` answers [`DbusClient::version`] with it.
const UNKNOWN_METHOD: &str = "org.freedesktop.DBus.Error.UnknownMethod";

/// One row of `Instances`, as the bus answers it: `(s id, s engine,
/// s server_profile, q port, as profile_tags, as instance_tags, s label,
/// s instance_profile, s hostname, s display, s bind, b dynamicPort,
/// as urls)`, the whole list an array of that struct. A section naming no
/// server profile is
/// the empty string, which the client reads as none; so is a section with no
/// label, no instance profile or no host (the bus has no null). The last six
/// fields are appended to the row: the instance profile and the host (IP4b),
/// the display name of UL1b (the label, else `<engine> :<port>`), then the
/// bind choice and the dynamic port flag of BL3b, the choice the empty string
/// when the section sets none, and the urls of BL5u, so a client of an older
/// row reads the fields it knows and never moves.
type InstanceRow = (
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
);

/// One row of `InstanceStates`, as the bus answers it: `(s id, b converged,
/// s reason key, as reason args, b pendingRestart, s group, b gatewayStart,
/// s phase, s target, as stopping)`, the sibling method of `Instances` (IP3c
/// review 6). The bus has no null, so a converged row carries the empty reason
/// key and no args, no group is the empty string and no switch the empty phase.
type StateRow = (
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
);

/// The row of a manager built before the three members of the turns.
type OldStateRow = (String, bool, String, Vec<String>, bool);

/// The states, and whether they carry the members of the turns.
type InstanceStates = (Vec<StateRow>, bool);

/// One row of `ServerProfiles`, as the bus answers it: `(s id, s engine,
/// q port, as tags, s instance)`, the whole list one `a(ssqass)`. A profile no
/// instance runs names no instance: the empty string, which the client reads
/// as none.
type ServerProfileRow = (String, String, u16, Vec<String>, String);

/// One row of `InstanceProfiles`, as the bus answers it: `(s id,
/// s server_profile, as entries)`, the whole list one `a(ssas)`.
type InstanceProfileRow = (String, String, Vec<String>);

/// One row of `ListApiKeys` as the bus answers it: `(s id, s name, x created,
/// s created by)`.
type ApiKeyRow = (String, String, i64, String);

/// One row of `Devices`, as the bus answers it: `(s id, s name, s backend,
/// t total_mib, t free_mib)`, the list beside the moment of the probe and the
/// host's inventory: `(t probed_at, a(ssstt) devices, t ram_mib, u cpu_threads)`.
/// The sizes are uint64: a card's total in
/// MiB grows past a uint16, and a signed type has no reading for a device
/// with no memory. A probe that answered nothing is 0 with an empty list.
type DeviceRow = (String, String, String, u64, u64);

/// The `ModelInfo` reply as the bus answers it:
/// `(s model, (b has_info, t block_count, b moe, t expert_count,
/// t expert_used, t mtp_heads, a(st) tensors, b tensors_truncated, s architecture,
/// i architecture_known), (s key, as args))`. The bus has no null, so
/// the path is the empty string when the profile names none, `has_info` says
/// the counts are there, and a non-empty `key` is the keyed why. The half of the
/// reply that is not there carries zeros and the empty strings.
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

/// One row of `LinkedFiles`, as the bus answers it: `(s role, s path,
/// as files, t size, as used_by, b deletable)`, the whole list one
/// `a(ssastasb)`. `role` is the wire word of `pai_core::client::role_word`
/// (`model`, `mmproj`, `draft`); the bus has no null, so every field is there.
type LinkedFileBusRow = (String, String, Vec<String>, u64, Vec<String>, bool);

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

/// One row of `Downloads`, as the bus answers it: `(s job, s state, t done,
/// t total, s profile, s error, s name, s repo, s engine, s phase, s shadow, s source, s shadow_name)`,
/// the whole list one `a(ssttsssssssss)`. `state` is the word
/// `download_state_of_word` reads back (`running`, `done`, `failed`,
/// `cancelled`); the bus has no null, so a row with no profile, error, phase,
/// Shadow or source carries the empty string, which the client reads as none.
/// `name` and `repo` (CM6m 1) are the profile name and the repository the job
/// asked for; `engine`, `phase` and `shadow` (S8d3) are the engine, the current
/// step and the Strata Shadow entry; `source` (S8d8a) is the llama.cpp profile a
/// Strata prepare started from.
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

/// The manager's client over one D-Bus connection.
pub struct DbusClient {
    conn: Connection,
    /// The signed-in user this client vouches for, None when it acts as its
    /// own caller: a guarded method then names the `As` form of the method,
    /// with the name as its first argument.
    principal: Option<String>,
}

impl DbusClient {
    /// A client over `conn` (a bus or a peer-to-peer connection).
    pub fn new(conn: Connection) -> DbusClient {
        DbusClient {
            conn,
            principal: None,
        }
    }

    /// A client on the system bus; no bus is [`ClientError::Unavailable`].
    pub fn connect_system() -> Result<DbusClient, ClientError> {
        Connection::system()
            .map(DbusClient::new)
            .map_err(|_| ClientError::Unavailable)
    }

    /// The connection under the client: for a call the client itself does
    /// not wrap (a method of a sibling interface, called by name).
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// A client of the same connection whose guarded calls act for
    /// `principal`, the signed-in user this caller vouches for.
    ///
    /// The connection is the same, because it is the caller: the manager
    /// checks the account a call comes from before it looks at the name.
    pub fn acting_for(&self, principal: &str) -> Self {
        Self {
            conn: self.conn.clone(),
            principal: Some(principal.to_string()),
        }
    }

    /// The manager's framework version, beside the protocol number of the
    /// `As` methods.
    ///
    /// A manager that answers no `Version` (one built before the method) is
    /// `Ok(None)`: the version is a question, never a call that must be
    /// allowed.
    pub fn version(&self) -> Result<Option<ManagerVersion>, ClientError> {
        match self.call_raw("Version", &()) {
            Ok(reply) => {
                let (version, protocol) = body(reply)?;
                Ok(Some(ManagerVersion { version, protocol }))
            }
            // The one transport error that is an answer: the served object has
            // no such method, so the manager predates it. Nothing else is: a
            // refused, timed out or missing call stays an error.
            Err(zbus::Error::MethodError(name, _, _)) if name.as_str() == UNKNOWN_METHOD => {
                Ok(None)
            }
            Err(e) => Err(error(e)),
        }
    }

    /// The reply to `method` with `body`.
    fn call<B: Serialize + DynamicType>(
        &self,
        method: &str,
        body: &B,
    ) -> Result<Message, ClientError> {
        self.call_raw(method, body).map_err(error)
    }

    /// The reply to `method` with `body`, with the transport's own error:
    /// [`DbusClient::version`] reads an error *name* out of it, as the pipe's
    /// `version` reads the reply header.
    fn call_raw<B: Serialize + DynamicType>(
        &self,
        method: &str,
        body: &B,
    ) -> Result<Message, zbus::Error> {
        self.conn
            .call_method(Some(BUS_NAME), OBJECT_PATH, Some(INTERFACE), method, body)
    }

    /// `method` on an instance id, with no reply value, as the client's own
    /// caller.
    fn on_instance(&self, method: &str, id: &str) -> Result<(), ClientError> {
        self.call(method, &(id,)).map(|_| ())
    }

    /// The acting name, when this client vouches for a principal.
    fn acting(&self) -> Option<&str> {
        self.principal.as_deref()
    }

    /// The three states of the apply of every instance, as the sibling method
    /// of `Instances` answers them (IP3c review 6): the manager derives them
    /// from the files, so it is a call of its own beside the list. A manager
    /// that answers no `InstanceStates` (one built before the method) is read
    /// as answering no states, exactly as [`DbusClient::version`] reads the
    /// method it lacks: the rows beside it read converged, with no reason and
    /// no drift.
    fn instance_states(&self) -> Result<InstanceStates, ClientError> {
        match self.call_raw("InstanceStates", &()) {
            Ok(reply) => match reply.body().deserialize::<Vec<StateRow>>() {
                Ok(rows) => Ok((rows, true)),
                Err(_) => {
                    let old: Vec<OldStateRow> = body(reply)?;
                    let rows = old
                        .into_iter()
                        .map(|(id, converged, key, args, pending)| {
                            let none = (String::new(), false, String::new(), String::new());
                            (
                                id,
                                converged,
                                key,
                                args,
                                pending,
                                none.0,
                                none.1,
                                none.2,
                                none.3,
                                Vec::new(),
                            )
                        })
                        .collect();
                    Ok((rows, false))
                }
            },
            Err(zbus::Error::MethodError(name, _, _)) if name.as_str() == UNKNOWN_METHOD => {
                Ok((Vec::new(), false))
            }
            Err(e) => Err(error(e)),
        }
    }
}

/// The error a failed call stands for: an error reply by its name, a
/// connection that is gone as no manager to ask.
fn error(e: zbus::Error) -> ClientError {
    use zbus::DBusError;
    match e {
        zbus::Error::MethodError(name, detail, _) => {
            ClientError::from_reply(name.as_str(), detail.as_deref().unwrap_or(""))
        }
        zbus::Error::FDO(e) => {
            ClientError::from_reply(e.name().as_str(), e.description().unwrap_or(""))
        }
        zbus::Error::InputOutput(_) => ClientError::Unavailable,
        other => ClientError::Other(other.to_string()),
    }
}

/// The row of the node's GPU list (AN3, `ARCHITECTURE.md` "About and node
/// info") as the client reads it: `(s pci, s vendor, s name, s driver,
/// s version, b has_vulkan, s v_driver, s v_info)`. The bus has no null, so
/// an absent text is the empty string, and the Vulkan pair travels only with
/// its flag: an empty driver name is not no Vulkan device. The row carries no
/// live memory (M7, `ARCHITECTURE.md` "Always running, and the node's
/// metrics"): the observer samples it.
type NodeGpuRow = (String, String, String, String, String, bool, String, String);

/// The whole `NodeInfo` reply as the client reads it: `(s name, s version,
/// s kernel, s vulkan, a(sssssbss) gpus)`, the kernel's rows first, then a
/// Vulkan device no kernel row carries. No read moment (M7): the live memory
/// is the observer's.
type NodeInfoRow = (String, String, String, String, Vec<NodeGpuRow>);

/// One row of `ModelFiles`' list (M3, `ARCHITECTURE.md`) as the client reads
/// it: `(s path, t size, t shards, b has_category, s category)`. The bus has no
/// null, so the category travels with its flag, the way `NodeGpuRow`'s Vulkan
/// pair does: a file of the folder itself is the flag false and the empty
/// string.
type ModelFileRowWire = (String, u64, u64, bool, String);

/// The whole `ModelFiles` reply as the client reads it: `(s dir, a(sttbs)
/// files, b truncated, (s key, as args))`, the last part the folder's keyed
/// why, its `key` empty when the folder read.
type ModelFilesRow = (String, Vec<ModelFileRowWire>, bool, (String, Vec<String>));

/// The text of the wire, `None` when it is empty: the bus carries no null, so
/// the empty string is the fact the host did not answer, the way the stream's
/// `null` says it.
fn text(value: String) -> Option<String> {
    (!value.is_empty()).then_some(value)
}

/// The id a named create answers: a text, never empty; anything else is
/// [`ClientError::Other`].
fn drawn_id(reply: Message) -> Result<String, ClientError> {
    let id: String = body(reply)?;
    if id.is_empty() {
        return Err(ClientError::Other("an empty id".into()));
    }
    Ok(id)
}

/// The error of a create's reply that is no key: a fixed text, since the reply
/// may carry a key's text.
fn key_reply_refused() -> ClientError {
    ClientError::Other("the manager's CreateApiKey reply is not a key".into())
}

/// The reply of `ModelInfo` and `ModelInfoOf`, from its bus row.
fn model_info_reply(row: ModelInfoRow) -> ModelInfoReply {
    let (model, facts, reason) = row;
    let (
        has_info,
        block_count,
        moe,
        expert_count,
        expert_used,
        mtp_heads,
        tensors,
        tensors_truncated,
        architecture,
        architecture_known,
    ) = facts;
    let (key, args) = reason;
    ModelInfoReply {
        model: (!model.is_empty()).then_some(model),
        info: has_info.then_some(ModelFacts {
            mtp_heads,
            // The bus has no null: the empty name is none, -1 unknown, 0 false, 1 true (LA3).
            architecture: (!architecture.is_empty()).then_some(architecture),
            architecture_known: match architecture_known {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            },
            block_count,
            moe,
            expert_count,
            expert_used,
            tensors: tensors
                .into_iter()
                .map(|(name, bytes)| TensorRow { name, bytes })
                .collect(),
            tensors_truncated,
        }),
        reason: (!key.is_empty()).then_some(Reason { key, args }),
    }
}

/// The body of `reply`; one that is not `T` is [`ClientError::Other`].
fn body<T>(reply: Message) -> Result<T, ClientError>
where
    T: for<'d> zbus::export::serde::Deserialize<'d> + zbus::zvariant::Type,
{
    reply
        .body()
        .deserialize()
        .map_err(|e| ClientError::Other(e.to_string()))
}

/// The answer of a save that re-renders, as the bus carries it (IP3c,
/// `ARCHITECTURE.md` "Convergence"): the `a{sv}` of [`affected_of`].
type AffectedFields = std::collections::HashMap<String, zbus::zvariant::OwnedValue>;

/// The value a variant carries. The bus wraps every value of an `a{sv}` and
/// every element of an `av` in a variant, so the rows and their fields arrive
/// as `Value::Value`, and the field is read through the wrapper.
fn plain<'a>(value: &'a zbus::zvariant::Value<'a>) -> &'a zbus::zvariant::Value<'a> {
    match value {
        zbus::zvariant::Value::Value(inner) => plain(inner),
        other => other,
    }
}

/// A field's text, the empty string for a field that is no text: the row's own
/// fields are read by name, as every other row of the bus reads them.
fn field_text(value: &zbus::zvariant::Value<'_>) -> String {
    match plain(value) {
        zbus::zvariant::Value::Str(text) => text.as_str().to_string(),
        _ => String::new(),
    }
}

/// A field's list of texts, empty for a field that is no list.
fn field_texts(value: &zbus::zvariant::Value<'_>) -> Vec<String> {
    match plain(value) {
        zbus::zvariant::Value::Array(list) => list.inner().iter().map(field_text).collect(),
        _ => Vec::new(),
    }
}

/// One row of a save's `notConverged` (an `a{sv}` naming the instance, the key
/// of the check that stopped its pair and that check's args).
fn not_converged_row(value: &zbus::zvariant::Value<'_>) -> NotConvergedRow {
    let mut row = NotConvergedRow::default();
    if let zbus::zvariant::Value::Dict(fields) = plain(value) {
        for (key, field) in fields.iter() {
            match field_text(key).as_str() {
                "instance" => row.instance = field_text(field),
                "key" => row.key = field_text(field),
                "args" => row.args = field_texts(field),
                _ => {}
            }
        }
    }
    row
}

/// The reply of a save that re-renders, read back into [`Affected`] (IP4a):
/// `running`, the ids of the running instances the write left drifting, and
/// `notConverged`, one row per instance that kept its last good pair. The two
/// fields are the shape every such save answers (the manager answers both,
/// empty when it moved nothing), so a reply that carries neither list is no
/// answer: the rows are never read out of an answer that has none.
fn affected_of(reply: Message) -> Result<Affected, ClientError> {
    affected_fields(body(reply)?)
}

/// The `a{sv}` of [`affected_of`], read out of its fields.
fn affected_fields(mut fields: AffectedFields) -> Result<Affected, ClientError> {
    use zbus::zvariant::{OwnedValue, Value};
    let mut list = |name: &str| -> Result<Vec<OwnedValue>, ClientError> {
        match fields.remove(name) {
            Some(value) => match plain(&value) {
                Value::Array(list) => list
                    .inner()
                    .to_vec()
                    .into_iter()
                    .map(OwnedValue::try_from)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| ClientError::Other(format!("{name}: {e}"))),
                other => Err(ClientError::Other(format!("{name} is no list: {other}"))),
            },
            None => Err(ClientError::Other(format!("the answer carries no {name}"))),
        }
    };
    let running = list("running")?
        .into_iter()
        .map(|id| {
            String::try_from(id)
                .map_err(|e| ClientError::Other(format!("a running id is no text: {e}")))
        })
        .collect::<Result<Vec<_>, ClientError>>()?;
    let mut not_converged = Vec::new();
    for row in list("notConverged")? {
        not_converged.push(not_converged_row(&row));
    }
    Ok(Affected {
        running,
        not_converged,
    })
}

impl ManagerClient for DbusClient {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        body(self.call("ListInstances", &())?)
    }
    fn status(&self, id: &str) -> Result<InstanceState, ClientError> {
        let name: String = body(self.call("Status", &(id,))?)?;
        Ok(InstanceState::from_name(&name))
    }
    fn start(&self, id: &str) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("StartAs", &(principal, id)).map(|_| ()),
            None => self.on_instance("Start", id),
        }
    }
    fn stop(&self, id: &str) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("StopAs", &(principal, id)).map(|_| ()),
            None => self.on_instance("Stop", id),
        }
    }
    fn restart(&self, id: &str) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("RestartAs", &(principal, id)).map(|_| ()),
            None => self.on_instance("Restart", id),
        }
    }
    /// The manager answers (exists, text, withheld): a missing file is
    /// (false, "", false).
    fn read_file(&self, name: &str) -> Result<Option<ManagerFile>, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call("ReadFileAs", &(principal, name))?,
            None => self.call("ReadFile", &(name,))?,
        };
        let (exists, text, withheld): (bool, String, bool) = body(reply)?;
        Ok(exists.then_some(ManagerFile { text, withheld }))
    }
    fn write_file(
        &self,
        name: &str,
        contents: &str,
        keep_api_key: bool,
    ) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("WriteFileAs", &(principal, name, contents, keep_api_key)),
            None => self.call("WriteFile", &(name, contents, keep_api_key)),
        }
        .map(|_| ())
    }
    fn write_file_if(
        &self,
        name: &str,
        contents: &str,
        expected: &str,
    ) -> Result<Affected, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call("WriteFileIfAs", &(principal, name, contents, expected)),
            None => self.call("WriteFileIf", &(name, contents, expected)),
        }?;
        affected_of(reply)
    }
    fn boot_enabled(&self, id: &str) -> Result<bool, ClientError> {
        body(self.call("BootEnabled", &(id,))?)
    }
    fn set_boot_enabled(&self, id: &str, enabled: bool) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("SetBootEnabledAs", &(principal, id, enabled)),
            None => self.call("SetBootEnabled", &(id, enabled)),
        }
        .map(|_| ())
    }
    fn create_server_profile(
        &self,
        engine: &str,
        profile: &str,
        port: Option<u16>,
    ) -> Result<(), ClientError> {
        // No port is 0 on the wire: the file the manager writes carries no
        // `Port` key.
        let port = port.unwrap_or(0);
        match self.acting() {
            Some(principal) => {
                self.call("CreateServerProfileAs", &(principal, engine, profile, port))
            }
            None => self.call("CreateServerProfile", &(engine, profile, port)),
        }
        .map(|_| ())
    }
    fn delete_server_profile(&self, engine: &str, profile: &str) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("DeleteServerProfileAs", &(principal, engine, profile)),
            None => self.call("DeleteServerProfile", &(engine, profile)),
        }
        .map(|_| ())
    }
    fn copy_server_profile(
        &self,
        engine: &str,
        from: &str,
        profile: &str,
    ) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => {
                self.call("CopyServerProfileAs", &(principal, engine, from, profile))
            }
            None => self.call("CopyServerProfile", &(engine, from, profile)),
        }
        .map(|_| ())
    }
    // The instance profile verbs, mirroring the server profile pair's shape,
    // the `As` form carrying the principal first. The two reads are guarded
    // too: the pool is a `configure` read, so a caller vouching for a signed-in
    // user asks for that user.
    fn instance_profiles(&self) -> Result<Vec<InstanceProfileInfo>, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call("InstanceProfilesAs", &(principal,))?,
            None => self.call("InstanceProfiles", &())?,
        };
        let rows: Vec<InstanceProfileRow> = body(reply)?;
        Ok(rows
            .into_iter()
            .map(|(id, server_profile, entries)| InstanceProfileInfo {
                id,
                server_profile,
                entries,
                // The pool has one text: the list answers no revision.
                revision: String::new(),
            })
            .collect())
    }
    fn instance_profile(&self, profile: &str) -> Result<InstanceProfileInfo, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call("GetInstanceProfileAs", &(principal, profile))?,
            None => self.call("GetInstanceProfile", &(profile,))?,
        };
        let (server_profile, entries, revision): (String, Vec<String>, String) = body(reply)?;
        Ok(InstanceProfileInfo {
            id: profile.to_string(),
            server_profile,
            entries,
            revision,
        })
    }
    fn create_instance_profile(
        &self,
        profile: &str,
        server_profile: &str,
    ) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call(
                "CreateInstanceProfileAs",
                &(principal, profile, server_profile),
            ),
            None => self.call("CreateInstanceProfile", &(profile, server_profile)),
        }
        .map(|_| ())
    }
    fn delete_instance_profile(&self, profile: &str) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("DeleteInstanceProfileAs", &(principal, profile)),
            None => self.call("DeleteInstanceProfile", &(profile,)),
        }
        .map(|_| ())
    }
    fn copy_instance_profile(&self, from: &str, profile: &str) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("CopyInstanceProfileAs", &(principal, from, profile)),
            None => self.call("CopyInstanceProfile", &(from, profile)),
        }
        .map(|_| ())
    }
    fn copy_instance_profile_carrying(
        &self,
        from: &str,
        profile: &str,
        carry: &[&str],
    ) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call(
                "CopyInstanceProfileCarryingAs",
                &(principal, from, profile, carry),
            ),
            None => self.call("CopyInstanceProfileCarrying", &(from, profile, carry)),
        }
        .map(|_| ())
    }
    fn add_instance_profile_shadow(
        &self,
        profile: &str,
        original: &str,
        name: &str,
        from_profile: &str,
        from_entry: &str,
    ) -> Result<(String, Affected), ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call(
                "AddInstanceProfileShadowAs",
                &(principal, profile, original, name, from_profile, from_entry),
            ),
            None => self.call(
                "AddInstanceProfileShadow",
                &(profile, original, name, from_profile, from_entry),
            ),
        }?;
        let (id, fields): (String, AffectedFields) = body(reply)?;
        Ok((id, affected_fields(fields)?))
    }
    fn remove_instance_profile_model(
        &self,
        profile: &str,
        model: &str,
    ) -> Result<Affected, ClientError> {
        let reply = match self.acting() {
            Some(principal) => {
                self.call("RemoveInstanceProfileModelAs", &(principal, profile, model))
            }
            None => self.call("RemoveInstanceProfileModel", &(profile, model)),
        }?;
        affected_of(reply)
    }
    /// `SetInstanceProfileModelAs` / `SetInstanceProfileModel`: the entry whole,
    /// as `Vec<(String, String)>`, beside the revision it swaps against. The
    /// entry belongs to the profile, so the save names no instance: every
    /// instance running the profile renders again, and the save answers the rows
    /// that write left ([`affected_of`]).
    fn set_instance_profile_model(
        &self,
        profile: &str,
        model: &str,
        values: &[(String, String)],
        revision: &str,
    ) -> Result<Affected, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call(
                "SetInstanceProfileModelAs",
                &(principal, profile, model, values, revision),
            ),
            None => self.call(
                "SetInstanceProfileModel",
                &(profile, model, values, revision),
            ),
        }?;
        affected_of(reply)
    }
    /// `SetInstanceProfileServerAs` / `SetInstanceProfileServer`: the switch of
    /// an instance profile to another server profile, answering the rows that
    /// write left, the instances whose card the switch took away among them.
    fn set_instance_profile_server(
        &self,
        profile: &str,
        server_profile: &str,
    ) -> Result<Affected, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call(
                "SetInstanceProfileServerAs",
                &(principal, profile, server_profile),
            ),
            None => self.call("SetInstanceProfileServer", &(profile, server_profile)),
        }?;
        affected_of(reply)
    }
    /// `SetInstanceProfileShadowEnabledAs` / `SetInstanceProfileShadowEnabled`
    /// (35b): the Shadow's state, answering the apply's rows.
    fn set_instance_profile_shadow_enabled(
        &self,
        profile: &str,
        shadow: &str,
        enabled: bool,
    ) -> Result<Affected, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call(
                "SetInstanceProfileShadowEnabledAs",
                &(principal, profile, shadow, enabled),
            ),
            None => self.call(
                "SetInstanceProfileShadowEnabled",
                &(profile, shadow, enabled),
            ),
        }?;
        affected_of(reply)
    }
    fn set_instance_profile(
        &self,
        instance: &str,
        profile: &str,
        revision: &str,
    ) -> Result<Affected, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call(
                "SetInstanceProfileAs",
                &(principal, instance, profile, revision),
            ),
            None => self.call("SetInstanceProfile", &(instance, profile, revision)),
        }?;
        affected_of(reply)
    }
    fn set_instance_address(
        &self,
        instance: &str,
        host: &str,
        port: &str,
        revision: &str,
    ) -> Result<Affected, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call(
                "SetInstanceAddressAs",
                &(principal, instance, host, port, revision),
            ),
            None => self.call("SetInstanceAddress", &(instance, host, port, revision)),
        }?;
        affected_of(reply)
    }
    fn set_instance_bind(
        &self,
        instance: &str,
        bind: &str,
        port: &str,
        dynamic: bool,
        revision: &str,
    ) -> Result<Affected, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call(
                "SetInstanceBindAs",
                &(principal, instance, bind, port, dynamic, revision),
            ),
            None => self.call(
                "SetInstanceBind",
                &(instance, bind, port, dynamic, revision),
            ),
        }?;
        affected_of(reply)
    }
    fn create_model_profile(
        &self,
        profile: &str,
        source: &ModelProfileSource,
    ) -> Result<(), ClientError> {
        let (from, values) = source.as_source();
        match self.acting() {
            Some(principal) => {
                self.call("CreateModelProfileAs", &(principal, profile, from, values))
            }
            None => self.call("CreateModelProfile", &(profile, from, values)),
        }
        .map(|_| ())
    }
    fn delete_model_profile(&self, profile: &str) -> Result<Affected, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call("DeleteModelProfileAs", &(principal, profile)),
            None => self.call("DeleteModelProfile", &(profile,)),
        }?;
        affected_of(reply)
    }
    /// `CreateInstance`: the engine and the INSTANCE profile the new instance
    /// runs, the label, the host and the port (`0` naming none), and no id:
    /// the manager draws the instance's id and answers the drawn id beside the
    /// port the create proposed (UL1b, `ARCHITECTURE.md`, "Amendment: generated
    /// ids", "The API").
    fn create_instance(
        &self,
        engine: &str,
        instance_profile: &str,
        label: &str,
        hostname: &str,
        port: u16,
    ) -> Result<(String, u16), ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call(
                "CreateInstanceAs",
                &(principal, engine, instance_profile, label, hostname, port),
            ),
            None => self.call(
                "CreateInstance",
                &(engine, instance_profile, label, hostname, port),
            ),
        }?;
        body(reply)
    }
    fn remove_instance(&self, id: &str) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("RemoveInstanceAs", &(principal, id)),
            None => self.call("RemoveInstance", &(id,)),
        }
        .map(|_| ())
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        let rows: Vec<InstanceRow> = body(self.call("Instances", &())?)?;
        let (states, turns) = self.instance_states()?;
        Ok(rows
            .into_iter()
            // A row naming no server profile is a section that names no
            // server file: no instance to act on, and its row is left out, as
            // over the pipe.
            .filter(|row| !row.2.is_empty())
            .map(
                |(
                    id,
                    engine,
                    server_profile,
                    port,
                    profile_tags,
                    instance_tags,
                    label,
                    instance_profile,
                    hostname,
                    display,
                    bind,
                    dynamic_port,
                    urls,
                )| {
                    // The states of the apply ride the sibling method, keyed by
                    // the id (IP3c review 6). A row the states do not name
                    // reads converged, with no reason and no drift.
                    let state = states.iter().find(|state| state.0 == id);
                    let marked = state.filter(|_| turns);
                    InstanceInfo {
                        // The urls appended to the row (BL5u): the list the
                        // choice gives on the row's port, empty when the
                        // section names no address.
                        urls,
                        // The bind choice and the dynamic flag appended to the
                        // row (BL3b): the bus has no null, so the empty string
                        // is the choice the section sets none.
                        bind,
                        dynamic_port,
                        id,
                        engine,
                        server_profile: Some(server_profile),
                        port,
                        profile_tags,
                        instance_tags,
                        // The bus has no null: the empty string is "this
                        // section has no label".
                        label: (!label.is_empty()).then_some(label),
                        converged: state.is_some_and(|state| state.1),
                        // Likewise the empty reason key is no reason.
                        reason: state.and_then(|state| {
                            (!state.2.is_empty()).then(|| NotConverged {
                                key: state.2.clone(),
                                args: state.3.clone(),
                            })
                        }),
                        pending_restart: state.is_some_and(|state| state.4),
                        // The two appended fields (IP4b), each the empty string
                        // when the section names none.
                        instance_profile: (!instance_profile.is_empty())
                            .then_some(instance_profile),
                        hostname: (!hostname.is_empty()).then_some(hostname),
                        // The display name appended to the row (UL1b), handed
                        // over as the manager drew it.
                        display,
                        group: marked.and_then(|s| (!s.5.is_empty()).then(|| s.5.clone())),
                        gateway_start: marked.map(|s| s.6),
                        switching: marked.and_then(|s| {
                            (!s.7.is_empty()).then(|| InstanceSwitching {
                                phase: s.7.clone(),
                                target: s.8.clone(),
                                stopping: s.9.clone(),
                            })
                        }),
                    }
                },
            )
            .collect())
    }
    fn instance_failure(
        &self,
        id: &str,
    ) -> Result<Option<crate::unit_failure::FailureReason>, ClientError> {
        // `(s key, as args)`, the empty key for a unit that is not failed or
        // whose journal gives no reason, the bus's none (the way `ModelInfo`
        // carries its reason). The `As` form is the bff's, vouching for a
        // current member of `pai`; the plain form is the caller's own.
        let (key, args): (String, Vec<String>) = match self.acting() {
            Some(principal) => body(self.call("InstanceFailureAs", &(principal, id))?)?,
            None => body(self.call("InstanceFailure", &(id,))?)?,
        };
        if key.is_empty() {
            return Ok(None);
        }
        wire_reason(&key, args).map(Some).ok_or_else(|| {
            ClientError::Other("the manager's InstanceFailure reply names no known key".into())
        })
    }
    fn instance_failure_read(
        &self,
        id: &str,
    ) -> Result<Option<crate::unit_failure::FailureRead>, ClientError> {
        // BLs5d (brief 67 SD.1): `(s key, as args, s run)`, the reason with
        // the invocation it was read for: the empty key for a unit that is
        // not failed or whose journal gives no reason, and the empty run for
        // no invocation (the bus's none, the way the pair itself carries it).
        // The `As` form is the bff's, vouching for a current member of `pai`;
        // the plain form is the caller's own.
        let (key, args, run): (String, Vec<String>, String) = match self.acting() {
            Some(principal) => body(self.call("InstanceFailureReadAs", &(principal, id))?)?,
            None => body(self.call("InstanceFailureRead", &(id,))?)?,
        };
        if key.is_empty() {
            return Ok(None);
        }
        wire_reason(&key, args)
            .map(|reason| {
                Some(crate::unit_failure::FailureRead {
                    reason,
                    run: (!run.is_empty()).then_some(run),
                })
            })
            .ok_or_else(|| {
                ClientError::Other(
                    "the manager's InstanceFailureRead reply names no known key".into(),
                )
            })
    }
    fn server_profiles(&self) -> Result<Vec<ServerProfileInfo>, ClientError> {
        let rows: Vec<ServerProfileRow> = body(self.call("ServerProfiles", &())?)?;
        Ok(rows
            .into_iter()
            .map(|(id, engine, port, tags, instance)| ServerProfileInfo {
                id,
                engine,
                port,
                tags,
                instance: (!instance.is_empty()).then_some(instance),
            })
            .collect())
    }
    fn set_instance_tags(&self, instance: &str, tags: &[String]) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("SetInstanceTagsAs", &(principal, instance, tags)),
            None => self.call("SetInstanceTags", &(instance, tags)),
        }
        .map(|_| ())
    }
    fn set_instance_label(&self, instance: &str, label: &str) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("SetInstanceLabelAs", &(principal, instance, label)),
            None => self.call("SetInstanceLabel", &(instance, label)),
        }
        .map(|_| ())
    }
    fn set_instance_group(&self, instance: &str, group: &str) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("SetInstanceGroupAs", &(principal, instance, group)),
            None => self.call("SetInstanceGroup", &(instance, group)),
        }
        .map(|_| ())
    }
    fn set_instance_gateway_start(&self, instance: &str, on: bool) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("SetInstanceGatewayStartAs", &(principal, instance, on)),
            None => self.call("SetInstanceGatewayStart", &(instance, on)),
        }
        .map(|_| ())
    }
    fn set_instance_turns(&self, instance: &str, with: &[String]) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("SetInstanceTurnsAs", &(principal, instance, with)),
            None => self.call("SetInstanceTurns", &(instance, with)),
        }
        .map(|_| ())
    }
    fn set_model_profile_tags(&self, profile: &str, tags: &[String]) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("SetModelProfileTagsAs", &(principal, profile, tags)),
            None => self.call("SetModelProfileTags", &(profile, tags)),
        }
        .map(|_| ())
    }
    fn set_server_profile_name(&self, profile: &str, name: &str) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("SetServerProfileNameAs", &(principal, profile, name)),
            None => self.call("SetServerProfileName", &(profile, name)),
        }
        .map(|_| ())
    }
    fn set_model_profile_name(&self, model: &str, name: &str) -> Result<Affected, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call("SetModelProfileNameAs", &(principal, model, name)),
            None => self.call("SetModelProfileName", &(model, name)),
        }?;
        affected_of(reply)
    }
    fn update_model_profile(
        &self,
        profile: &str,
        engine: &str,
        values: &[(String, String)],
        form: &[(String, String)],
        revision: &str,
    ) -> Result<Affected, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call(
                "UpdateModelProfileAs",
                &(principal, profile, engine, values, form, revision),
            ),
            None => self.call(
                "UpdateModelProfile",
                &(profile, engine, values, form, revision),
            ),
        }?;
        affected_of(reply)
    }
    fn remove_model_profile_form(
        &self,
        profile: &str,
        engine: &str,
    ) -> Result<Affected, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call("RemoveModelProfileFormAs", &(principal, profile, engine)),
            None => self.call("RemoveModelProfileForm", &(profile, engine)),
        }?;
        affected_of(reply)
    }
    fn set_instance_profile_name(&self, profile: &str, name: &str) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("SetInstanceProfileNameAs", &(principal, profile, name)),
            None => self.call("SetInstanceProfileName", &(profile, name)),
        }
        .map(|_| ())
    }
    fn profile_names(&self) -> Result<Vec<ProfileName>, ClientError> {
        // `a(sss)`: the kind, the id and the display name of each profile.
        let reply = match self.acting() {
            Some(principal) => self.call("ProfileNamesAs", &(principal,))?,
            None => self.call("ProfileNames", &())?,
        };
        let rows: Vec<(String, String, String)> = body(reply)?;
        Ok(rows
            .into_iter()
            .map(|(kind, id, name)| ProfileName { kind, id, name })
            .collect())
    }
    fn create_server_profile_named(
        &self,
        engine: &str,
        name: &str,
        from: &str,
    ) -> Result<String, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call(
                "CreateServerProfileNamedAs",
                &(principal, engine, name, from),
            ),
            None => self.call("CreateServerProfileNamed", &(engine, name, from)),
        }?;
        drawn_id(reply)
    }
    fn create_instance_profile_named(
        &self,
        name: &str,
        server_profile: &str,
        from: &str,
    ) -> Result<String, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call(
                "CreateInstanceProfileNamedAs",
                &(principal, name, server_profile, from),
            ),
            None => self.call("CreateInstanceProfileNamed", &(name, server_profile, from)),
        }?;
        drawn_id(reply)
    }
    fn create_instance_profile_named_carrying(
        &self,
        name: &str,
        server_profile: &str,
        from: &str,
        carry: &[&str],
    ) -> Result<String, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call(
                "CreateInstanceProfileNamedCarryingAs",
                &(principal, name, server_profile, from, carry),
            ),
            None => self.call(
                "CreateInstanceProfileNamedCarrying",
                &(name, server_profile, from, carry),
            ),
        }?;
        drawn_id(reply)
    }
    fn create_model_profile_named(
        &self,
        name: &str,
        from: &str,
        values: &[(String, String)],
    ) -> Result<String, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call(
                "CreateModelProfileNamedAs",
                &(principal, name, from, values),
            ),
            None => self.call("CreateModelProfileNamed", &(name, from, values)),
        }?;
        drawn_id(reply)
    }
    fn create_model_profile_in_engine(
        &self,
        engine: &str,
        name: &str,
        from: &str,
        values: &[(String, String)],
    ) -> Result<String, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call(
                "CreateModelProfileInEngineAs",
                &(principal, engine, name, from, values),
            ),
            None => self.call("CreateModelProfileInEngine", &(engine, name, from, values)),
        }?;
        drawn_id(reply)
    }
    fn devices(&self) -> Result<NodeDevices, ClientError> {
        // `(t probed_at, a(ssstt) devices, t ram_mib, u cpu_threads)`: the
        // list with the host's inventory beside it (R1), the RAM `t` like the
        // card sizes, the thread count a `u`. The inventory is the host's, so
        // it is answered whatever the probe did, 0 for "no figure".
        let (probed_at, rows, ram_mib, cpu_threads): (u64, Vec<DeviceRow>, u64, u32) =
            match self.acting() {
                Some(principal) => body(self.call("DevicesAs", &(principal,))?)?,
                None => body(self.call("Devices", &())?)?,
            };
        Ok(NodeDevices {
            // 0 on the wire is no probe, as the pipe reads it.
            probed_at: (probed_at != 0).then_some(probed_at),
            ram_mib,
            cpu_threads,
            devices: rows
                .into_iter()
                .map(|(id, name, backend, total_mib, free_mib)| DeviceInfo {
                    id,
                    name,
                    backend,
                    total_mib,
                    free_mib,
                })
                .collect(),
        })
    }
    fn model_info(&self, profile: &str) -> Result<ModelInfoReply, ClientError> {
        // `(s model, (b has_info, t block_count, b moe, t expert_count,
        // t expert_used, t mtp_heads, a(st) tensors, b tensors_truncated),
        // (s key, as args))`: the path the read opened, the counts and the
        // tensor list when there are facts, the keyed why when there are
        // none. The bus has no null and no shape to get wrong: the flags say
        // which half of the reply is there, the way the stream's nulls do,
        // and the manager answers exactly one of the two.
        let row: ModelInfoRow = match self.acting() {
            Some(principal) => body(self.call("ModelInfoAs", &(principal, profile))?)?,
            None => body(self.call("ModelInfo", &(profile,))?)?,
        };
        Ok(model_info_reply(row))
    }
    fn model_info_of(&self, profile: &str, engine: &str) -> Result<ModelInfoReply, ClientError> {
        let row: ModelInfoRow = match self.acting() {
            Some(principal) => body(self.call("ModelInfoOfAs", &(principal, profile, engine))?)?,
            None => body(self.call("ModelInfoOf", &(profile, engine))?)?,
        };
        Ok(model_info_reply(row))
    }
    fn linked_files(&self, profile: &str) -> Result<Vec<LinkedFileRow>, ClientError> {
        // `a(ssastasb)`: the role's wire word, the path, every shard's path,
        // the bytes on disk, the other profiles that link it and the delete's
        // verdict. A role word this protocol does not know is no answer.
        let rows: Vec<LinkedFileBusRow> = match self.acting() {
            Some(principal) => body(self.call("LinkedFilesAs", &(principal, profile))?)?,
            None => body(self.call("LinkedFiles", &(profile,))?)?,
        };
        let mut files = Vec::with_capacity(rows.len());
        for (role, path, shards, size, used_by, deletable) in rows {
            let Some(role) = role_of_word(&role) else {
                return Err(ClientError::Other(format!(
                    "the role `{role}` is not one this protocol knows"
                )));
            };
            files.push(LinkedFileRow {
                file: LinkedFile {
                    role,
                    path: PathBuf::from(path),
                    files: shards.into_iter().map(PathBuf::from).collect(),
                    size,
                    used_by,
                },
                deletable,
            });
        }
        Ok(files)
    }
    fn delete_model_profile_with_files(
        &self,
        profile: &str,
        roles: &[crate::linked_files::Role],
        even_if_shared: bool,
    ) -> Result<DeletedFiles, ClientError> {
        // `(a(st) removed, a(sas) kept, a(ss) failed, as dirs_removed, as
        // outside, as strata_kept)`: the child's report as four lists, the
        // names of the files kept outside the models folder and the paths a
        // Strata model profile names. The roles go as the wire words of
        // `pai_core::client::role_word`.
        let words = roles
            .iter()
            .map(|role| role_word(*role).to_string())
            .collect::<Vec<_>>();
        let (removed, kept, failed, dirs_removed, outside, strata_kept): DeletedFilesBusRow =
            match self.acting() {
                Some(principal) => body(self.call(
                    "DeleteModelProfileWithFilesAs",
                    &(principal, profile, words.as_slice(), even_if_shared),
                )?)?,
                None => body(self.call(
                    "DeleteModelProfileWithFiles",
                    &(profile, words.as_slice(), even_if_shared),
                )?)?,
            };
        Ok(DeletedFiles {
            outcome: Outcome {
                removed: removed
                    .into_iter()
                    .map(|(file, size)| (PathBuf::from(file), size))
                    .collect(),
                kept,
                failed: failed
                    .into_iter()
                    .map(|(file, error)| (PathBuf::from(file), error))
                    .collect(),
                dirs_removed: dirs_removed.into_iter().map(PathBuf::from).collect(),
            },
            outside,
            kept: strata_kept,
        })
    }
    fn start_download(
        &self,
        repo: &str,
        file: &str,
        sidecars: &[String],
        name: &str,
    ) -> Result<String, ClientError> {
        // The reply is the drawn job id.
        let id: String = match self.acting() {
            Some(principal) => {
                body(self.call("StartDownloadAs", &(principal, repo, file, sidecars, name))?)?
            }
            None => body(self.call("StartDownload", &(repo, file, sidecars, name))?)?,
        };
        Ok(id)
    }
    fn downloads(&self) -> Result<Vec<DownloadJob>, ClientError> {
        // `a(ssttsssssssss)`: the job, the state's word, the bytes done and the
        // total, the profile a done job created and the error of a failed
        // one, the profile name and the repository the job asked for (CM6m 1),
        // the engine, the phase, the Shadow (S8d3) and the source (S8d8a).
        // A state word this protocol does not know is no answer.
        let rows: Vec<DownloadBusRow> = match self.acting() {
            Some(principal) => body(self.call("DownloadsAs", &(principal,))?)?,
            None => body(self.call("Downloads", &())?)?,
        };
        let mut jobs = Vec::with_capacity(rows.len());
        for (
            job,
            state,
            done,
            total,
            profile,
            error,
            name,
            repo,
            engine,
            phase,
            shadow,
            source,
            shadow_name,
        ) in rows
        {
            let Some(state) = download_state_of_word(&state) else {
                return Err(ClientError::Other(format!(
                    "the state `{state}` is not one this protocol knows"
                )));
            };
            jobs.push(DownloadJob {
                job,
                name,
                repo,
                state,
                done,
                total,
                profile: (!profile.is_empty()).then_some(profile),
                error: (!error.is_empty()).then_some(error),
                engine,
                phase: (!phase.is_empty()).then_some(phase),
                shadow: (!shadow.is_empty()).then_some(shadow),
                source: (!source.is_empty()).then_some(source),
                shadow_name: (!shadow_name.is_empty()).then_some(shadow_name),
            });
        }
        Ok(jobs)
    }
    fn cancel_download(&self, job: &str) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("CancelDownloadAs", &(principal, job)),
            None => self.call("CancelDownload", &(job,)),
        }
        .map(|_| ())
    }
    fn discard_download(&self, job: &str) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("DiscardDownloadAs", &(principal, job)),
            None => self.call("DiscardDownload", &(job,)),
        }
        .map(|_| ())
    }
    fn strata_scan(&self, profile: &str) -> Result<crate::strata_prepare::ScanAnswer, ClientError> {
        // The As form only; the answer is Strata's JSON text, read by the same parse a file is.
        let Some(principal) = self.acting() else {
            return Err(ClientError::Other(
                "StrataScanAs needs the principal it acts for".into(),
            ));
        };
        let text: String = body(self.call("StrataScanAs", &(principal, profile))?)?;
        crate::strata_prepare::parse_scan(&text).map_err(ClientError::Invalid)
    }
    fn start_strata_prepare(
        &self,
        profile: &str,
        build: u32,
        instance_profile: Option<&str>,
        mtp: bool,
        vision: bool,
    ) -> Result<String, ClientError> {
        // The As form only; the empty string names no Shadow (the bus has no null).
        let Some(principal) = self.acting() else {
            return Err(ClientError::Other(
                "StartStrataPrepareAs needs the principal it acts for".into(),
            ));
        };
        let instance_profile = instance_profile.unwrap_or_default();
        body(self.call(
            "StartStrataPrepareAs",
            &(principal, profile, build, instance_profile, mtp, vision),
        )?)
    }
    fn model_origin(&self, profile: &str) -> Result<Option<ModelOrigin>, ClientError> {
        // `(b found, s repo, s tag, s commit, as sidecars)`: `found` false is
        // the file with no origin row (the bus has no null, CM6m 4).
        let row: (bool, String, String, String, Vec<String>) = match self.acting() {
            Some(principal) => body(self.call("ModelOriginAs", &(principal, profile))?)?,
            None => body(self.call("ModelOrigin", &(profile,))?)?,
        };
        let (found, repo, tag, commit, sidecars) = row;
        Ok(found.then_some(ModelOrigin {
            repo,
            tag,
            commit,
            sidecars,
        }))
    }
    fn authenticate(&self, user: &str, password: &str) -> Result<(bool, bool), ClientError> {
        body(self.call("Authenticate", &(user, password))?)
    }
    fn set_hf_token(
        &self,
        principal: &str,
        record: &crate::hf_account::Record,
    ) -> Result<(), ClientError> {
        let text = super::hf_record_text(record)?;
        self.call("SetHfTokenAs", &(principal, text.as_str()))
            .map(|_| ())
    }
    fn clear_hf_token(&self, principal: &str) -> Result<(), ClientError> {
        self.call("ClearHfTokenAs", &(principal,)).map(|_| ())
    }
    fn hf_credentials(&self) -> Result<Option<crate::hf_account::Record>, ClientError> {
        // The bus has no null: an empty text is no record.
        let text: String = body(self.call("HfCredentials", &())?)?;
        if text.is_empty() {
            return Ok(None);
        }
        crate::hf_account::parse_record(&text)
            .map(Some)
            .map_err(|e| ClientError::Other(e.to_string()))
    }
    fn refresh_hf_token(
        &self,
        expected: &str,
        record: &crate::hf_account::Record,
    ) -> Result<(), ClientError> {
        let text = super::hf_record_text(record)?;
        self.call("RefreshHfToken", &(expected, text.as_str()))
            .map(|_| ())
    }
    fn create_api_key(&self, name: &str) -> Result<Key, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call("CreateApiKeyAs", &(principal, name))?,
            None => self.call("CreateApiKey", &(name,))?,
        };
        // The reply is the key's text: a reply that is no key is refused with a
        // fixed text, never with the body.
        let text: String = body(reply).map_err(|_| key_reply_refused())?;
        api_keys::parse(&text).ok_or_else(key_reply_refused)
    }
    fn list_api_keys(&self) -> Result<Vec<ApiKeyInfo>, ClientError> {
        let reply = match self.acting() {
            Some(principal) => self.call("ListApiKeysAs", &(principal,))?,
            None => self.call("ListApiKeys", &())?,
        };
        let rows: Vec<ApiKeyRow> = body(reply).map_err(|_| {
            ClientError::Other("the manager's ListApiKeys reply is not a list of keys".into())
        })?;
        Ok(rows
            .into_iter()
            .map(|(id, name, created, created_by)| ApiKeyInfo {
                id,
                name,
                created,
                created_by,
            })
            .collect())
    }
    fn gateway_config(&self) -> Result<GatewayConfig, ClientError> {
        // The reply is the JSON text of the answer (GW2b2): a text that is no
        // configuration is refused with a fixed text, never with the body.
        let text: String =
            body(self.call("GatewayConfig", &())?).map_err(|_| gateway_reply_refused())?;
        let v: serde_json::Value =
            serde_json::from_str(&text).map_err(|_| gateway_reply_refused())?;
        gateway_config_of(&v).ok_or_else(gateway_reply_refused)
    }
    fn engine_sync(&self, report: &str) -> Result<String, ClientError> {
        body(self.call("EngineSync", &(report,))?).map_err(|_| gateway_reply_refused())
    }
    fn node_settings(&self) -> Result<NodeSettingsReply, ClientError> {
        let text: String =
            body(self.call("NodeSettings", &())?).map_err(|_| node_settings_refused())?;
        let v: serde_json::Value =
            serde_json::from_str(&text).map_err(|_| node_settings_refused())?;
        node_settings_of(&v).ok_or_else(node_settings_refused)
    }
    fn node_interfaces(&self) -> Result<Vec<crate::bind::NodeInterface>, ClientError> {
        // BL2: the reply is the JSON text of the answer, as `GatewayConfig` and
        // `NodeSettings` carry theirs: a text that is no interface list is
        // refused with a fixed text, never with the body.
        let text: String =
            body(self.call("NodeInterfaces", &())?).map_err(|_| node_interfaces_refused())?;
        let v: serde_json::Value =
            serde_json::from_str(&text).map_err(|_| node_interfaces_refused())?;
        node_interfaces_of(&v).ok_or_else(node_interfaces_refused)
    }
    fn set_node_setting(&self, key: &str, value: &str, expected: &str) -> Result<(), ClientError> {
        // NS4: `(sss)`, and the `As` form (NS4b) when this client acts for a
        // principal: the principal first, as every `As` verb. The reply's body
        // is nothing to read.
        match self.acting() {
            Some(principal) => self
                .call("SetNodeSettingAs", &(principal, key, value, expected))
                .map(|_| ()),
            None => self
                .call("SetNodeSetting", &(key, value, expected))
                .map(|_| ()),
        }
    }
    fn delete_api_key(&self, id: &str) -> Result<(), ClientError> {
        match self.acting() {
            Some(principal) => self.call("DeleteApiKeyAs", &(principal, id)),
            None => self.call("DeleteApiKey", &(id,)),
        }
        .map(|_| ())
    }
    fn set_gateway_enabled(&self, on: bool) -> Result<(), ClientError> {
        // NS7b: `(b)`, and the `As` form when this client acts for a principal:
        // the principal first, as every `As` verb.
        match self.acting() {
            Some(principal) => self.call("SetGatewayEnabledAs", &(principal, on)),
            None => self.call("SetGatewayEnabled", &(on,)),
        }
        .map(|_| ())
    }
    fn node_info(&self) -> Result<NodeInfoReply, ClientError> {
        // `(s name, s version, s kernel, s vulkan, a(sssssbss) gpus)`: the
        // three OS texts, the Vulkan word and the rows (AN3). No memory
        // fields (M7): the observer samples the node's live memory. The bus
        // has no null: an empty text is a fact the host did not answer, the
        // way the stream reads its `null`, and a row's Vulkan pair travels
        // only with its flag. A word that is not one of the three is a
        // manager of another protocol, read as `failed`, the way the child's
        // parser reads a document with no contract word.
        let (name, version, kernel, vulkan, rows): NodeInfoRow = match self.acting() {
            Some(principal) => body(self.call("NodeInfoAs", &(principal,))?)?,
            None => body(self.call("NodeInfo", &())?)?,
        };
        Ok(NodeInfoReply {
            os: OsInfo {
                name: text(name),
                version: text(version),
                kernel: text(kernel),
            },
            vulkan: status_of(&vulkan).unwrap_or(Status::Failed),
            gpus: rows
                .into_iter()
                .map(
                    |(pci, vendor, name, driver, version, has_vulkan, v_driver, v_info)| NodeGpu {
                        pci: text(pci),
                        vendor: text(vendor),
                        name: text(name),
                        driver: text(driver),
                        version: text(version),
                        vulkan: has_vulkan.then_some(Driver {
                            driver: text(v_driver),
                            info: text(v_info),
                        }),
                    },
                )
                .collect(),
        })
    }
    fn models_dir(&self) -> Result<String, ClientError> {
        // A plain read: no principal is sent, whoever the caller acts for.
        body(self.call("ModelsDir", &())?)
    }
    fn model_files(&self) -> Result<ModelFilesReply, ClientError> {
        // `(s dir, a(sttbs) files, b truncated, (s key, as args))`: the folder
        // as an absolute path, the rows in the walk's order, the flag saying
        // the walk stopped at its bound, and the folder's keyed why (M3). The
        // bus has no null: the category travels with its flag, and the why with
        // its key, an empty key being the folder having read, the way the
        // stream's `null` says it.
        let (dir, rows, truncated, (key, args)): ModelFilesRow = match self.acting() {
            Some(principal) => body(self.call("ModelFilesAs", &(principal,))?)?,
            None => body(self.call("ModelFiles", &())?)?,
        };
        Ok(ModelFilesReply {
            dir,
            files: rows
                .into_iter()
                .map(
                    |(path, size, shards, has_category, category)| ModelFileRow {
                        path,
                        size,
                        shards,
                        category: has_category.then_some(category),
                    },
                )
                .collect(),
            truncated,
            error: (!key.is_empty()).then_some(Reason { key, args }),
        })
    }
}

#[cfg(test)]
#[path = "dbus_tests.rs"]
mod tests;
