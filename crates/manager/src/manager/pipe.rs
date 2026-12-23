//! The manager over a byte stream: the face of `pai-manager` on Windows,
//! where the configurator reaches it over a local named pipe. OS-neutral:
//! the frame format and the requests are `pai_core::client::pipe`'s (its
//! module header), the errors the same (name, message) pairs the D-Bus
//! interface replies with. The guarded methods answer in their `As` form
//! too, with the principal the caller vouches for; `Version` answers the
//! framework version and [`PROTOCOL`] to anybody. The pipe itself, its
//! security descriptor and the caller's identity are the Windows side's.

pub use super::service::error_reply;
use super::service::{
    state_name, Affected, Authority, Caller, Manager, ManagerError, NotConverged, Principal,
    Requester, Resolver, ServiceControl,
};
use pai_core::client::pipe::{read_frame, write_frame, FrameError};
use pai_core::client::{role_of_word, role_word};
use pai_core::linked_files::Role;
use pai_core::unit_failure::wire_parts;
use serde_json::{json, Value};
use std::io::{Error, ErrorKind, Read, Write};
use std::sync::Arc;

/// The error name of the reply to a frame that is no request: pai-core's, the
/// name the client reads as the same answer.
pub use pai_core::client::pipe::BAD_REQUEST;

/// The protocol version this manager answers with, the number `Version`
/// reports beside the framework version. 2 is the `As` methods; 3 adds
/// `SetModelProfile`, the assignment verb, and `SetServerProfile`, the switch
/// of an instance to another server profile, each with its `As` form (IP4f
/// retires both: a manager of this protocol answers neither, and a client of
/// it asks neither), and
/// `Instances`, the list with each instance's tags, and `SetInstanceTags`
/// with its `As` form; 3 also carries `CreateServerProfile` and
/// `DeleteServerProfile`, each with its `As` form, and `ServerProfiles`, the
/// list of the node's profiles, and `CreateInstance` and `RemoveInstance`,
/// each with its `As` form, and `ModelInfo` with its `As` form, the layer
/// facts of one saved model profile, and `NodeInfo` with its `As` form, the
/// node's own info; 3 also carries `ModelFiles` with its `As` form, the node's
/// one models folder as the model-file picker's list; 3 also carries
/// `SetInstanceProfileModel` with its `As` form, the keys of one entry of an
/// instance profile, and `SetInstanceProfileServer` with its `As` form, the
/// switch of an instance profile to another server profile (IP4a); 4 appends
/// the instance profile and the host to the rows of `Instances` and
/// `ListInstances`, and makes `CreateInstance` take the INSTANCE profile and
/// answer the port it proposed for the new instance (IP4b); UL1b amends
/// `CreateInstance` to name the instance profile, the label, the host and the
/// port and NO id, answering the drawn id beside the port; 5 adds the gateway
/// key verbs, `CreateApiKey`, `ListApiKeys` and `DeleteApiKey`, each with its
/// `As` form (GW2b); 6 adds the CM3 and CM3b verbs, `StartDownload`,
/// `Downloads`, `CancelDownload` and `DiscardDownload`, and the linked-files
/// pair `LinkedFiles` and `DeleteModelProfileWithFiles`, each with its `As`
/// form; 7 carries the CM6m changes, the `Downloads` rows naming the profile
/// and the repository the job asked and `ModelOrigin` with its `As` form, the
/// origin row of a model profile's model file; 8 carries the LM3 changes, the
/// node read's live GPU memory: the GPU rows' `memory` and `memory_reason`
/// and the reply's `memory_read_at` (ARCHITECTURE.md "Live GPU memory on the
/// node page"); 9 carries the NS4 change, `SetNodeSetting` with its `As` form,
/// the write of one of the framework's own settings (ARCHITECTURE.md "Settings
/// for PAI's own components"); 10 carries the NS7b change,
/// `SetGatewayEnabled`, the gateway's unit switched on and off, each with its
/// `As` form, and the BL2
/// change, `NodeInterfaces`, the machine's interfaces with their classed
/// addresses, and the `SetNodeSetting` values of `web.listen` and
/// `gateway.listen` as a JSON choice, `bind` and `port`; 10 also carries the
/// BL3b change, `SetInstanceBind` with its `As` form, an instance's bind
/// choice, its port and its dynamic-port flag, and BL5u appends `bind`,
/// `dynamicPort` and `urls` to the rows of `ListInstances` and `Instances`.
/// 11 carries the BLs4 change, `InstanceFailure` guarded as `control` is with
/// its `As` form, the reason of an instance's failed run; the rows of
/// `ListInstances` and `Instances` carry no reason, the reason travelling
/// only through that method. 11 also carries the NK1 change, the top-level
/// `keyless` of the `GatewayConfig` answer (ARCHITECTURE.md "No key, no
/// header"): an additive reply field, the number unchanged. 11 also carries
/// the BLs5d change (brief 67 SD.1), the `InstanceFailure` reply's optional
/// `run`, the invocation the reason was read for: an additive reply field,
/// the number unchanged. 12 carries the M7 change, the node info's memory
/// fields gone: the GPU rows answer no `memory` and no `memory_reason` and
/// the reply no `memory_read_at`, the observer sampling the node's live
/// memory (ARCHITECTURE.md "Always running, and the node's metrics").
/// 13 carries the PLAN.md step 17 change, `AddInstanceProfileModelFrom` with
/// its `As` form, the add of a model profile to an instance profile holding
/// exactly the settings of one entry of the pool
/// (ARCHITECTURE.md "Copy another model entry's settings when adding a
/// model").
/// 14 carries the PLAN.md step 20 S20b change, `CopyInstanceProfileCarrying`
/// and `CreateInstanceProfileNamedCarrying`, each with its `As` form, the copy
/// of an instance profile carrying only the entries a list names
/// (ARCHITECTURE.md "The instance profile copy carries the chosen model profiles").
/// 15 carries the PLAN.md step 31 change (Shadows, ARCHITECTURE.md "Shadows: a
/// model profile is a template"): `AddInstanceProfileShadow` with its `As` form
/// replaces `AddInstanceProfileModel` and `AddInstanceProfileModelFrom`, which
/// an older client's call now meets as an unknown method. The answer is the
/// apply's answer with the new Shadow's `id`.
/// 16 carries the PLAN.md step 35b change, `SetInstanceProfileShadowEnabled`
/// with its `As` form, the switch of a Shadow on or off (ARCHITECTURE.md
/// "Switching a Shadow off"); an older manager meets it as an unknown method.
/// 17 carries the PLAN.md step S6c change: `Start`, `Stop`, `Restart`, `Status`,
/// `BootEnabled`, `SetBootEnabled` and `RemoveInstance` reach a Strata instance's
/// unit when Strata's record holds its id, `CreateInstance` takes `strata` as its
/// engine, and `CreateServerProfile` and `CreateInstanceProfile` write in
/// Strata's folder; no reply changes its shape.
/// 18 carries the S7m2 change of the Strata engine (ARCHITECTURE.md "Strata as the second
/// engine", (8) decision 8): `ReadFile` takes the literal `strata/` names `models.ini`,
/// `instances.ini`, `model-tags.ini` and `server@<id>.ini`, and `ServerProfiles`,
/// `InstanceProfiles`, `GetInstanceProfile` and `ProfileNames` list Strata's rows beside
/// llama.cpp's; the id draws skip Strata's files. No reply changes its shape.
/// 19 carries the S8d2 verb `StrataScanAs` (ARCHITECTURE.md "Strata as the second engine", (7)
/// S8d2): the scan of a Strata model profile's file, answered as the JSON text of Strata's scan,
/// checked by the manager. No other reply changes its shape.
/// 20 carries the S8d3 verb `StartStrataPrepareAs` (ARCHITECTURE.md "Strata as the second engine",
/// (7) S8d3): the prepare of a Strata model build, a download job of the Strata kind; the
/// `Downloads` rows gain `engine`, `phase` and `shadow`, additive fields (`null` for none).
/// 21 carries the S8d8 change of `DeleteModelProfileWithFiles` and its `As` form (ARCHITECTURE.md
/// "Strata as the second engine", (8) decision 12): a file a Strata model profile names is kept,
/// never removed nor refused, and named back in a new `kept` list (the pipe's top-level `kept`,
/// the bus's sixth `as` row); the reply's other fields are unchanged.
/// 22 carries the S8d8a change of the `Downloads` rows (ARCHITECTURE.md "Strata as the second
/// engine", (8)): each row gains `source`, the llama.cpp model profile a Strata prepare started
/// from (the pipe's `source`, the bus's twelfth string, `null` or empty for none); no verb changes.
/// 23 carries the M36a change of `ModelInfo`: `info` gains
/// `mtp_heads`, the file's `<arch>.nextn_predict_layers` (0 for none), the bus's row gains the
/// same count after `expert_used`; no verb changes.
/// 24 carries the SD107 change of the `Downloads` rows: each row gains `shadow_name`, the name the
/// Shadow a Strata prepare added took (the pipe's `shadow_name`, the bus's thirteenth string, `null`
/// or empty for none); no verb changes.
/// 25 carries the SG1 change of `ModelInfo` (ARCHITECTURE.md (11) Brief 109, decision 1): it also
/// answers the facts of a Strata model profile, read from its absolute `native`; no reply changes
/// its shape.
/// 26 carries the LA3 change of `ModelInfo`: `info` gains `architecture`, the file's
/// `general.architecture` (null for none), and `architecture_known`, whether the installed
/// llama.cpp lists it (null when unknown); the bus's facts gain `s architecture` and
/// `i architecture_known` (-1 unknown, 0 false, 1 true) after `tensors_truncated`; no verb changes.
/// 27 carries the NB5 verbs over the model profile record: `UpdateModelProfile(As)` (`profile`,
/// `engine`, `values`, `form`, `revision`; answers the apply's rows) and
/// `RemoveModelProfileForm(As)` (`profile`, `engine`; answers the apply's rows); no reply changes
/// its shape. It also carries NB6: `ModelInfoOf(As)` (`profile`, `engine`; the reply of
/// `ModelInfo`, of that engine's form), and `StartStrataPrepareAs` without `name` (the bus's
/// signature is `principal, profile, build, instance_profile, mtp, vision`).
/// 28 carries the GW6a verbs (ARCHITECTURE.md "Switching engines"): `SetInstanceGroup(As)`
/// (`instance`, `group`) and `SetInstanceGatewayStart(As)` (`instance`, `on`); no reply changes
/// its shape.
/// 29 carries the GW6c verb `EngineSync` (`report`: the gateway's JSON text; answers the JSON of
/// the switcher's answer, to the gateway's account alone); no other reply changes its shape.
/// 30 carries the GW10a verb `SetInstanceTurns(As)` (`instance`, `with`), and the rows of
/// `Instances` (on the bus, `InstanceStates`) gain `group`, `gatewayStart` and `switching`.
pub const PROTOCOL: u32 = 30;

/// The suffix of the `As` form of a guarded method, the one that carries a
/// `principal`.
const AS_SUFFIX: &str = "As";

/// A request, its arguments read (`pai_core::client::pipe`'s header). The
/// guarded methods carry the principal the caller vouches for, None when
/// the call is the caller's own.
enum Request {
    ListInstances,
    /// Every instance with the tags of its server profile and its own.
    Instances,
    Status(String),
    /// `id`: the reason of instance `id`'s failed run, for a caller with
    /// `control` (BLs4). The `As` form carries the principal the caller
    /// vouches for.
    InstanceFailure(String, Option<Principal>),
    Version,
    Start(String, Option<Principal>),
    Stop(String, Option<Principal>),
    Restart(String, Option<Principal>),
    ReadFile(String, Option<Principal>),
    WriteFile(String, String, bool, Option<Principal>),
    WriteFileIf(String, String, String, Option<Principal>),
    BootEnabled(String),
    SetBootEnabled(String, bool, Option<Principal>),
    /// `instance`, `tags`: the record's own tags of an instance.
    SetInstanceTags(String, Vec<String>, Option<Principal>),
    /// `instance`, `label`: the label of an instance, the text the web UI shows
    /// beside its id (IL1). The empty text removes the key.
    SetInstanceLabel(String, String, Option<Principal>),
    /// `instance`, `group`: the exclusive group of an instance; blank removes it.
    SetInstanceGroup(String, String, Option<Principal>),
    /// `instance`, `on`: whether the gateway may start the instance.
    SetInstanceGatewayStart(String, bool, Option<Principal>),
    /// `instance`, `with`: the instances it takes turns with.
    SetInstanceTurns(String, Vec<String>, Option<Principal>),
    /// `profile`, `tags`: the tags of a model profile in `model-tags.ini`.
    SetModelProfileTags(String, Vec<String>, Option<Principal>),
    /// `profile`, `name`: the name of a server profile (N4).
    SetServerProfileName(String, String, Option<Principal>),
    /// `model`, `name`: the name of a model profile, answering the save's rows
    /// as `SetModelProfile`'s answer does (N4).
    SetModelProfileName(String, String, Option<Principal>),
    /// `profile`, `engine`, `values`, `form`, `revision`: the save of a model profile's record and
    /// one form (NB5), answering the apply's rows.
    UpdateModelProfile(
        String,
        String,
        Vec<(String, String)>,
        Vec<(String, String)>,
        String,
        Option<Principal>,
    ),
    /// `profile`, `engine`: removes one engine's form of a model profile (NB5).
    RemoveModelProfileForm(String, String, Option<Principal>),
    /// `profile`, `name`: the name of an instance profile (N4).
    SetInstanceProfileName(String, String, Option<Principal>),
    /// The display name of every profile (N4), each row `kind`, `id`, `name`.
    ProfileNames(Option<Principal>),
    /// `engine`, `name`, `from`: writes a new server profile whose id the
    /// manager draws, named `name`; `from` the profile to copy (`""` for a
    /// fresh one). Answers the drawn id (N5t).
    CreateServerProfileNamed(String, String, String, Option<Principal>),
    /// `name`, `server_profile`, `from`: writes a new instance profile whose
    /// id the manager draws (N5t). Answers the drawn id.
    CreateInstanceProfileNamed(String, String, String, Option<Principal>),
    /// `name`, `server_profile`, `from`, `carry`: writes a new instance
    /// profile whose id the manager draws, copying `from` and carrying only
    /// the listed entries (N5t, S20b). Answers the drawn id.
    CreateInstanceProfileNamedCarrying(String, String, String, Vec<String>, Option<Principal>),
    /// `name`, `from`, `values`: writes a new model profile whose id the
    /// manager draws (N5t). Answers the drawn id.
    CreateModelProfileNamed(String, String, Vec<(String, String)>, Option<Principal>),
    /// `engine`, `name`, `from`, `values`: writes a new model profile in the named engine
    /// whose id the manager draws (S7m4). Answers the drawn id.
    CreateModelProfileInEngine(
        String,
        String,
        String,
        Vec<(String, String)>,
        Option<Principal>,
    ),
    /// `engine`, `profile`, `port`: writes a new server profile (`0` leaves
    /// the file no `Port` key).
    CreateServerProfile(String, String, u16, Option<Principal>),
    /// `engine`, `profile`: removes a server profile no instance points at.
    DeleteServerProfile(String, String, Option<Principal>),
    /// `engine`, `from`, `profile`: copies a server profile's file to a new
    /// name, byte for byte.
    CopyServerProfile(String, String, String, Option<Principal>),
    // ── The instance profile verbs (`ARCHITECTURE.md` "Instance profiles").
    /// No arguments: the node's instance profiles.
    InstanceProfiles(Option<Principal>),
    /// `profile`: one instance profile, with the pool's text as revision.
    GetInstanceProfile(String, Option<Principal>),
    /// `profile`, `server_profile`: writes a new instance profile.
    CreateInstanceProfile(String, String, Option<Principal>),
    /// `profile`: removes an instance profile no instance runs.
    DeleteInstanceProfile(String, Option<Principal>),
    /// `from`, `profile`: copies an instance profile, its entry sections with
    /// it.
    CopyInstanceProfile(String, String, Option<Principal>),
    /// `from`, `profile`, `carry`: copies an instance profile, carrying only
    /// the listed entries.
    CopyInstanceProfileCarrying(String, String, Vec<String>, Option<Principal>),
    /// `profile`, `original`, `name`, `from_profile`, `from_entry`: gives the
    /// instance profile a Shadow of the model profile `original`, named `name`,
    /// with the hardware keys of the entry `[<from_profile>/<from_entry>]` when
    /// `from_profile` is not empty (STEP 31).
    AddInstanceProfileShadow(String, String, String, String, String, Option<Principal>),
    /// `profile`, `model`: takes a model profile away from an instance profile.
    RemoveInstanceProfileModel(String, String, Option<Principal>),
    /// `profile`, `model`, `values`, `revision`: the keys of one entry of an
    /// instance profile, and `values` the entry holds afterwards, in the order
    /// they were sent. The entry belongs to the profile: the save names no
    /// instance (IP4).
    SetInstanceProfileModel(
        String,
        String,
        Vec<(String, String)>,
        String,
        Option<Principal>,
    ),
    /// `profile`, `server_profile`: points an instance profile at another server
    /// profile (IP4a).
    SetInstanceProfileServer(String, String, Option<Principal>),
    /// `profile`, `shadow`, `enabled`: switches a Shadow of an instance profile
    /// on or off (ARCHITECTURE.md "Switching a Shadow off").
    SetInstanceProfileShadowEnabled(String, String, bool, Option<Principal>),
    /// `instance`, `profile`, `revision`: points an instance at an instance
    /// profile, the revision the text of `instance-profiles.ini` the caller
    /// read.
    SetInstanceProfile(String, String, String, Option<Principal>),
    /// `instance`, `host`, `port`, `revision`: the address an instance
    /// listens on, the port a text, the revision the text of `instances.ini`
    /// the caller read.
    SetInstanceAddress(String, String, String, String, Option<Principal>),
    /// `instance`, `bind`, `port`, `dynamic`, `revision`: the bind choice and
    /// the dynamic port flag of an instance (BL3b), the port a text (ignored
    /// when `dynamic`), the revision the text of `instances.ini` the caller
    /// read.
    SetInstanceBind(String, String, String, bool, String, Option<Principal>),
    /// `profile`, `from`, `values`: writes a new model profile, `from` a
    /// profile to copy (`""` for none) and `values` the keys of the file pick.
    CreateModelProfile(String, String, Vec<(String, String)>, Option<Principal>),
    /// `profile`: removes a switched-off, unassigned model profile.
    DeleteModelProfile(String, Option<Principal>),
    /// `profile`: the files the section of one model profile links, with the
    /// verdict of the delete (CM3b).
    LinkedFiles(String, Option<Principal>),
    /// `profile`, `roles`, `even_if_shared`: the delete of a model profile with
    /// the files of the asked roles (CM3b).
    DeleteModelProfileWithFiles(String, Vec<Role>, bool, Option<Principal>),
    /// `repo`, `file`, `sidecars`, `name`: starts one download job, answers
    /// its id (CM3).
    StartDownload(String, String, Vec<String>, String, Option<Principal>),
    /// The node's download jobs, in start order (CM3).
    Downloads(Option<Principal>),
    /// `job`: stops a running job, its partial kept (CM3).
    CancelDownload(String, Option<Principal>),
    /// `job`: drops a stopped job's partials (CM3).
    DiscardDownload(String, Option<Principal>),
    /// `profile`: the origin row of the profile's model file (CM6m 4), None
    /// when the file has no row.
    ModelOrigin(String, Option<Principal>),
    /// `profile`: the scan of a Strata model profile's model file (S8d2), answered as the JSON
    /// text of Strata's scan.
    StrataScan(String, Option<Principal>),
    /// `profile`, `build`, `instance_profile` (`None` for none), `mtp`, `vision`: starts
    /// the prepare of a Strata model build (S8d3), answering the job's id.
    StartStrataPrepare(String, u32, Option<String>, bool, bool, Option<Principal>),
    /// `engine`, `instance_profile`, `label`, `hostname`, `port`: creates an
    /// instance whose id the manager DRAWS (UL1b, `ARCHITECTURE.md` "The
    /// verb"), answering the drawn id beside the port. The frame's `port` is a
    /// number, `0` naming none: the create then proposes the lowest free one.
    CreateInstanceGenerated(String, String, String, String, u16, Option<Principal>),
    /// `instance`: removes an instance.
    RemoveInstance(String, Option<Principal>),
    /// Every server profile of the node, with the instance running it.
    ServerProfiles,
    /// The node's compute devices, from the engine's own probe.
    Devices(Option<Principal>),
    /// `profile`: the layer facts of one saved model profile's model.
    ModelInfo(String, Option<Principal>),
    /// `profile`, `engine`: the layer facts of the file one engine's form of the profile names (NB6).
    ModelInfoOf(String, String, Option<Principal>),
    /// The node's own info: its OS and kernel, the Vulkan word and the rows.
    NodeInfo(Option<Principal>),
    /// The node's one models folder: its path, its `.gguf` rows, the walk's
    /// bound and the folder's keyed why.
    ModelFiles(Option<Principal>),
    /// The node's models folder as the `manager.ini` setting gives it (F2b).
    ModelsDir,
    Authenticate(String, String),
    /// `principal`, `record`: the bff writes the signed-in user's Hugging Face
    /// record, the `hf.ini` text (M5b).
    SetHfToken(Principal, String),
    /// `principal`: removes the record of the signed-in user (M5b).
    ClearHfToken(Principal),
    /// The bff's read of the record: its text, or null when there is none.
    HfCredentials,
    /// `expected`, `record`: the compare and swap of a refresh (M5b).
    RefreshHfToken(String, String),
    /// The gateway's configuration, answered to the gateway's account alone (GW2b2).
    GatewayConfig,
    /// `report`: the gateway's state of the engine switching (GW6c), answered to it alone.
    EngineSync(String),
    /// The framework's own settings (NS2): no right asked, the gateway refused.
    NodeSettings,
    /// The machine's interfaces with their classed addresses (BL2): no right
    /// asked, no `As` form.
    NodeInterfaces,
    /// `key`, `value`, `expected`: writes one of the framework's own settings
    /// (NS4), `expected` the value the caller read. The `As` form (NS4b)
    /// carries the principal the bff vouches for.
    SetNodeSetting(String, String, String, Option<Principal>),
    /// `on`: the gateway's unit switched on and off (NS7b,
    /// ARCHITECTURE.md "SetGatewayEnabled"). The `As` form carries the
    /// principal the bff vouches for.
    SetGatewayEnabled(bool, Option<Principal>),
    /// `name`: creates a gateway key, answered once with its text (GW2b).
    CreateApiKey(String, Option<Principal>),
    /// Every gateway key's id, name, creator and creation time, never its hash.
    ListApiKeys(Option<Principal>),
    /// `id`: removes a gateway key (GW2b).
    DeleteApiKey(String, Option<Principal>),
}

/// The arguments of `StartStrataPrepareAs` (S8d3): the profile, the build index,
/// the instance profile (`null` for none), and the two install options.
fn strata_prepare_args(v: &Value) -> Option<(String, u32, Option<String>, bool, bool)> {
    let text = |key: &str| v.get(key)?.as_str().map(str::to_string);
    // The empty string names no Shadow, as the bus's does.
    let instance_profile = match v.get("instance_profile") {
        None | Some(Value::Null) => None,
        Some(one) => {
            let text = one.as_str()?;
            (!text.is_empty()).then(|| text.to_string())
        }
    };
    Some((
        text("profile")?,
        u32::try_from(v.get("build")?.as_u64()?).ok()?,
        instance_profile,
        v.get("mtp")?.as_bool()?,
        v.get("vision")?.as_bool()?,
    ))
}

/// The frame of a `ModelInfo` or `ModelInfoOf` answer.
fn model_info_json(reply: pai_core::client::ModelInfoReply) -> Value {
    json!({
        "model": reply.model,
        "info": reply.info.map(|f| json!({
            "block_count": f.block_count,
            "moe": f.moe,
            "expert_count": f.expert_count,
            "expert_used": f.expert_used,
            "mtp_heads": f.mtp_heads,
            "tensors": f
                .tensors
                .iter()
                .map(|t| json!({"name": t.name, "bytes": t.bytes}))
                .collect::<Vec<_>>(),
            "tensors_truncated": f.tensors_truncated,
            "architecture": f.architecture,
            "architecture_known": f.architecture_known,
        })),
        "reason": reply
            .reason
            .map(|r| json!({"key": r.key, "args": r.args})),
    })
}

impl Request {
    /// The request a frame's body holds, None when it holds none.
    fn parse(body: &[u8]) -> Option<Request> {
        let v: Value = serde_json::from_slice(body).ok()?;
        let method = v.get("method")?.as_str()?;
        // The principal travels only on the `As` form, and always: a method
        // and a field that do not agree is no request. Every other unknown
        // field stays ignored, as a client of an older protocol expects.
        let as_form = method.ends_with(AS_SUFFIX);
        if v.get("principal").is_some() != as_form {
            return None;
        }
        let arg = |name: &str| v.get(name)?.as_str().map(str::to_string);
        // A missing principal, or one that is not a string, is no request (the
        // `?` at the use); present, it is the `Some` the `As` request carries.
        let principal = || Some(Principal(v.get("principal")?.as_str()?.to_string()));
        // The tags list: an array of strings. An entry that is not a string,
        // or a value that is no array, is no request: the rule of the list is
        // the manager's, not the frame's.
        let tags = || {
            v.get("tags")?
                .as_array()?
                .iter()
                .map(|t| t.as_str().map(str::to_string))
                .collect::<Option<Vec<String>>>()
        };
        // The roles of a delete with its files (CM3b): an array of the wire
        // words of `pai_core::client::role_word`. A word this manager's
        // protocol does not know, or a value that is no array of them, is no
        // request: the frame's rule, as every other field's is.
        let roles = || {
            v.get("roles")?
                .as_array()?
                .iter()
                .map(|r| role_of_word(r.as_str()?))
                .collect::<Option<Vec<Role>>>()
        };
        // The sidecar kinds of a download start (CM3): an array of strings,
        // as the request lists them. A value that is no array of strings is no
        // request: the frame's rule, what a kind means is the core's.
        let sidecars = || {
            v.get("sidecars")?
                .as_array()?
                .iter()
                .map(|s| s.as_str().map(str::to_string))
                .collect::<Option<Vec<String>>>()
        };
        let with = || {
            v.get("with")?
                .as_array()?
                .iter()
                .map(|s| s.as_str().map(str::to_string))
                .collect::<Option<Vec<String>>>()
        };
        // The entries a carrying copy takes: an array of strings, as the
        // client lists them. A value that is no array of strings is no request.
        let carry = || {
            v.get("carry")?
                .as_array()?
                .iter()
                .map(|s| s.as_str().map(str::to_string))
                .collect::<Option<Vec<String>>>()
        };
        // The port of a create: an integer 0 to 65535, 0 for no port. A
        // string, a fraction, a sign, a number out of range, or no field, is
        // no request: the shape of the frame is the frame's rule, what a port
        // means is the core's.
        let port = || u16::try_from(v.get("port")?.as_u64()?).ok();
        // The source of a model profile create: `from` the name of the profile
        // to copy, no field being none, and `values` the keys of the file pick,
        // an object of strings, required. A `from` that is no string, a
        // `values` that is no object (an array of pairs is the bus's shape, not
        // the frame's), an entry that is no string, or `values` missing, is no
        // request.
        let from = || match v.get("from") {
            Some(value) => value.as_str().map(str::to_string),
            None => Some(String::new()),
        };
        let values = || {
            v.get("values")?
                .as_object()?
                .iter()
                .map(|(key, value)| Some((key.clone(), value.as_str()?.to_string())))
                .collect::<Option<Vec<(String, String)>>>()
        };
        // The `values` and `form` of `UpdateModelProfile`: arrays of `[key, value]` pairs of
        // strings, in the order sent (a JSON object has no order to keep).
        let pairs = |name: &str| {
            v.get(name)?
                .as_array()?
                .iter()
                .map(|pair| {
                    let pair = pair.as_array()?;
                    match pair.as_slice() {
                        [key, value] => {
                            Some((key.as_str()?.to_string(), value.as_str()?.to_string()))
                        }
                        _ => None,
                    }
                })
                .collect::<Option<Vec<(String, String)>>>()
        };
        // The keys of one entry of an instance profile: `values` as an array of
        // `{key, value}` objects, in the order the caller sent them. The entry
        // holds exactly the keys sent, in that order (IP3b), so the frame carries
        // a list, not an object of them: a JSON object has no order to keep. A
        // `values` that is no array, an entry with no `key` or no `value` or a
        // `value` that is no string, is no request.
        let entry = || {
            v.get("values")?
                .as_array()?
                .iter()
                .map(|pair| {
                    Some((
                        pair.get("key")?.as_str()?.to_string(),
                        pair.get("value")?.as_str()?.to_string(),
                    ))
                })
                .collect::<Option<Vec<(String, String)>>>()
        };
        Some(match method {
            "ListInstances" => Request::ListInstances,
            "Instances" => Request::Instances,
            "Status" => Request::Status(arg("id")?),
            "InstanceFailure" => Request::InstanceFailure(arg("id")?, None),
            "InstanceFailureAs" => Request::InstanceFailure(arg("id")?, principal().map(Some)?),
            "Version" => Request::Version,
            "Start" => Request::Start(arg("id")?, None),
            "StartAs" => Request::Start(arg("id")?, principal().map(Some)?),
            "Stop" => Request::Stop(arg("id")?, None),
            "StopAs" => Request::Stop(arg("id")?, principal().map(Some)?),
            "Restart" => Request::Restart(arg("id")?, None),
            "RestartAs" => Request::Restart(arg("id")?, principal().map(Some)?),
            "ReadFile" => Request::ReadFile(arg("name")?, None),
            "ReadFileAs" => Request::ReadFile(arg("name")?, principal().map(Some)?),
            "WriteFile" => Request::WriteFile(
                arg("name")?,
                arg("contents")?,
                v.get("keep_api_key")?.as_bool()?,
                None,
            ),
            "WriteFileAs" => Request::WriteFile(
                arg("name")?,
                arg("contents")?,
                v.get("keep_api_key")?.as_bool()?,
                principal().map(Some)?,
            ),
            // The compare and swap names no `keep_api_key`: the caller holds
            // the file's own text, key line included, and sends it back.
            "WriteFileIf" => {
                Request::WriteFileIf(arg("name")?, arg("contents")?, arg("expected")?, None)
            }
            "WriteFileIfAs" => Request::WriteFileIf(
                arg("name")?,
                arg("contents")?,
                arg("expected")?,
                principal().map(Some)?,
            ),
            "BootEnabled" => Request::BootEnabled(arg("id")?),
            "SetBootEnabled" => {
                Request::SetBootEnabled(arg("id")?, v.get("enabled")?.as_bool()?, None)
            }
            "SetBootEnabledAs" => Request::SetBootEnabled(
                arg("id")?,
                v.get("enabled")?.as_bool()?,
                principal().map(Some)?,
            ),
            // The tags verb: the instance and the list that replaces the
            // record's own tags of it.
            "SetInstanceTags" => Request::SetInstanceTags(arg("instance")?, tags()?, None),
            "SetInstanceTagsAs" => {
                Request::SetInstanceTags(arg("instance")?, tags()?, principal().map(Some)?)
            }
            // The label verb: the instance and the text the web UI shows beside
            // its id. The text is required, and `""` is a text: the clear.
            "SetInstanceLabel" => Request::SetInstanceLabel(arg("instance")?, arg("label")?, None),
            "SetInstanceLabelAs" => {
                Request::SetInstanceLabel(arg("instance")?, arg("label")?, principal().map(Some)?)
            }
            "SetInstanceGroup" => Request::SetInstanceGroup(arg("instance")?, arg("group")?, None),
            "SetInstanceGroupAs" => {
                Request::SetInstanceGroup(arg("instance")?, arg("group")?, principal().map(Some)?)
            }
            "SetInstanceGatewayStart" => {
                Request::SetInstanceGatewayStart(arg("instance")?, v.get("on")?.as_bool()?, None)
            }
            "SetInstanceGatewayStartAs" => Request::SetInstanceGatewayStart(
                arg("instance")?,
                v.get("on")?.as_bool()?,
                principal().map(Some)?,
            ),
            "SetInstanceTurns" => Request::SetInstanceTurns(arg("instance")?, with()?, None),
            "SetInstanceTurnsAs" => {
                Request::SetInstanceTurns(arg("instance")?, with()?, principal().map(Some)?)
            }
            // The tags of a model profile: the profile and the list that
            // replaces its tags in `model-tags.ini`.
            "SetModelProfileTags" => Request::SetModelProfileTags(arg("profile")?, tags()?, None),
            "SetModelProfileTagsAs" => {
                Request::SetModelProfileTags(arg("profile")?, tags()?, principal().map(Some)?)
            }
            // The name verbs (N4): the profile and the name, the model's id
            // in `model`. The name is required, and `""` is a text.
            "SetServerProfileName" => {
                Request::SetServerProfileName(arg("profile")?, arg("name")?, None)
            }
            "SetServerProfileNameAs" => {
                Request::SetServerProfileName(arg("profile")?, arg("name")?, principal().map(Some)?)
            }
            "SetModelProfileName" => {
                Request::SetModelProfileName(arg("model")?, arg("name")?, None)
            }
            "SetModelProfileNameAs" => {
                Request::SetModelProfileName(arg("model")?, arg("name")?, principal().map(Some)?)
            }
            "UpdateModelProfile" => Request::UpdateModelProfile(
                arg("profile")?,
                arg("engine")?,
                pairs("values")?,
                pairs("form")?,
                arg("revision")?,
                None,
            ),
            "UpdateModelProfileAs" => Request::UpdateModelProfile(
                arg("profile")?,
                arg("engine")?,
                pairs("values")?,
                pairs("form")?,
                arg("revision")?,
                principal().map(Some)?,
            ),
            "RemoveModelProfileForm" => {
                Request::RemoveModelProfileForm(arg("profile")?, arg("engine")?, None)
            }
            "RemoveModelProfileFormAs" => Request::RemoveModelProfileForm(
                arg("profile")?,
                arg("engine")?,
                principal().map(Some)?,
            ),
            "SetInstanceProfileName" => {
                Request::SetInstanceProfileName(arg("profile")?, arg("name")?, None)
            }
            "SetInstanceProfileNameAs" => Request::SetInstanceProfileName(
                arg("profile")?,
                arg("name")?,
                principal().map(Some)?,
            ),
            "ProfileNames" => Request::ProfileNames(None),
            "ProfileNamesAs" => Request::ProfileNames(principal().map(Some)?),
            // The create of a server profile: the engine, the name and the port.
            "CreateServerProfile" => {
                Request::CreateServerProfile(arg("engine")?, arg("profile")?, port()?, None)
            }
            "CreateServerProfileAs" => Request::CreateServerProfile(
                arg("engine")?,
                arg("profile")?,
                port()?,
                principal().map(Some)?,
            ),
            // Its removal.
            "DeleteServerProfile" => {
                Request::DeleteServerProfile(arg("engine")?, arg("profile")?, None)
            }
            "DeleteServerProfileAs" => Request::DeleteServerProfile(
                arg("engine")?,
                arg("profile")?,
                principal().map(Some)?,
            ),
            // Its copy: the source, then the new name.
            "CopyServerProfile" => {
                Request::CopyServerProfile(arg("engine")?, arg("from")?, arg("profile")?, None)
            }
            "CopyServerProfileAs" => Request::CopyServerProfile(
                arg("engine")?,
                arg("from")?,
                arg("profile")?,
                principal().map(Some)?,
            ),
            // The instance profile verbs (`ARCHITECTURE.md` "Instance
            // profiles"). The reads take no argument beside `profile`; the
            // writes carry `revision`, the file's text the caller read.
            "InstanceProfiles" => Request::InstanceProfiles(None),
            "InstanceProfilesAs" => Request::InstanceProfiles(principal().map(Some)?),
            "GetInstanceProfile" => Request::GetInstanceProfile(arg("profile")?, None),
            "GetInstanceProfileAs" => {
                Request::GetInstanceProfile(arg("profile")?, principal().map(Some)?)
            }
            "CreateInstanceProfile" => {
                Request::CreateInstanceProfile(arg("profile")?, arg("server_profile")?, None)
            }
            "CreateInstanceProfileAs" => Request::CreateInstanceProfile(
                arg("profile")?,
                arg("server_profile")?,
                principal().map(Some)?,
            ),
            "DeleteInstanceProfile" => Request::DeleteInstanceProfile(arg("profile")?, None),
            "DeleteInstanceProfileAs" => {
                Request::DeleteInstanceProfile(arg("profile")?, principal().map(Some)?)
            }
            "CopyInstanceProfile" => {
                Request::CopyInstanceProfile(arg("from")?, arg("profile")?, None)
            }
            "CopyInstanceProfileAs" => {
                Request::CopyInstanceProfile(arg("from")?, arg("profile")?, principal().map(Some)?)
            }
            "CopyInstanceProfileCarrying" => {
                Request::CopyInstanceProfileCarrying(arg("from")?, arg("profile")?, carry()?, None)
            }
            "CopyInstanceProfileCarryingAs" => Request::CopyInstanceProfileCarrying(
                arg("from")?,
                arg("profile")?,
                carry()?,
                principal().map(Some)?,
            ),
            "AddInstanceProfileShadow" => Request::AddInstanceProfileShadow(
                arg("profile")?,
                arg("original")?,
                arg("name")?,
                arg("from_profile")?,
                arg("from_entry")?,
                None,
            ),
            "AddInstanceProfileShadowAs" => Request::AddInstanceProfileShadow(
                arg("profile")?,
                arg("original")?,
                arg("name")?,
                arg("from_profile")?,
                arg("from_entry")?,
                principal().map(Some)?,
            ),
            "RemoveInstanceProfileModel" => {
                Request::RemoveInstanceProfileModel(arg("profile")?, arg("model")?, None)
            }
            "RemoveInstanceProfileModelAs" => Request::RemoveInstanceProfileModel(
                arg("profile")?,
                arg("model")?,
                principal().map(Some)?,
            ),
            // The entry save: the keys the page sent, as an ordered list of
            // `{key, value}` objects (`values` is required). The entry belongs to
            // the profile, so the save names no instance (IP4).
            "SetInstanceProfileModel" => Request::SetInstanceProfileModel(
                arg("profile")?,
                arg("model")?,
                entry()?,
                arg("revision")?,
                None,
            ),
            "SetInstanceProfileModelAs" => Request::SetInstanceProfileModel(
                arg("profile")?,
                arg("model")?,
                entry()?,
                arg("revision")?,
                principal().map(Some)?,
            ),
            // The switch of an instance profile to another server profile.
            "SetInstanceProfileServer" => {
                Request::SetInstanceProfileServer(arg("profile")?, arg("server_profile")?, None)
            }
            "SetInstanceProfileServerAs" => Request::SetInstanceProfileServer(
                arg("profile")?,
                arg("server_profile")?,
                principal().map(Some)?,
            ),
            // The switch of a Shadow on or off: `enabled` a JSON boolean.
            "SetInstanceProfileShadowEnabled" => Request::SetInstanceProfileShadowEnabled(
                arg("profile")?,
                arg("shadow")?,
                v.get("enabled")?.as_bool()?,
                None,
            ),
            "SetInstanceProfileShadowEnabledAs" => Request::SetInstanceProfileShadowEnabled(
                arg("profile")?,
                arg("shadow")?,
                v.get("enabled")?.as_bool()?,
                principal().map(Some)?,
            ),
            "SetInstanceProfile" => Request::SetInstanceProfile(
                arg("instance")?,
                arg("profile")?,
                arg("revision")?,
                None,
            ),
            "SetInstanceProfileAs" => Request::SetInstanceProfile(
                arg("instance")?,
                arg("profile")?,
                arg("revision")?,
                principal().map(Some)?,
            ),
            "SetInstanceAddress" => Request::SetInstanceAddress(
                arg("instance")?,
                arg("host")?,
                arg("port")?,
                arg("revision")?,
                None,
            ),
            "SetInstanceAddressAs" => Request::SetInstanceAddress(
                arg("instance")?,
                arg("host")?,
                arg("port")?,
                arg("revision")?,
                principal().map(Some)?,
            ),
            // The bind choice and the dynamic flag (BL3b): `bind` and `port`
            // are texts (`port` the empty one when the flag draws it),
            // `dynamic` a JSON boolean, both required; a field missing or of
            // another type is no request, as every frame's is.
            "SetInstanceBind" => Request::SetInstanceBind(
                arg("instance")?,
                arg("bind")?,
                arg("port")?,
                v.get("dynamic")?.as_bool()?,
                arg("revision")?,
                None,
            ),
            "SetInstanceBindAs" => Request::SetInstanceBind(
                arg("instance")?,
                arg("bind")?,
                arg("port")?,
                v.get("dynamic")?.as_bool()?,
                arg("revision")?,
                principal().map(Some)?,
            ),
            // The create of a model profile: the id, the profile to copy (no
            // field is none) and the keys of the file pick, an object of
            // strings. A `values` that is no object, a value that is no
            // string, a `from` that is no string, is no request.
            "CreateModelProfile" => {
                Request::CreateModelProfile(arg("profile")?, from()?, values()?, None)
            }
            "CreateModelProfileAs" => Request::CreateModelProfile(
                arg("profile")?,
                from()?,
                values()?,
                principal().map(Some)?,
            ),
            // The named creates (N5t): the name is required; `from` is required
            // for the server and instance profiles (`""` for a fresh one) and
            // optional for the model, as its create's is.
            "CreateServerProfileNamed" => {
                Request::CreateServerProfileNamed(arg("engine")?, arg("name")?, arg("from")?, None)
            }
            "CreateServerProfileNamedAs" => Request::CreateServerProfileNamed(
                arg("engine")?,
                arg("name")?,
                arg("from")?,
                principal().map(Some)?,
            ),
            "CreateInstanceProfileNamed" => Request::CreateInstanceProfileNamed(
                arg("name")?,
                arg("server_profile")?,
                arg("from")?,
                None,
            ),
            "CreateInstanceProfileNamedAs" => Request::CreateInstanceProfileNamed(
                arg("name")?,
                arg("server_profile")?,
                arg("from")?,
                principal().map(Some)?,
            ),
            "CreateInstanceProfileNamedCarrying" => Request::CreateInstanceProfileNamedCarrying(
                arg("name")?,
                arg("server_profile")?,
                arg("from")?,
                carry()?,
                None,
            ),
            "CreateInstanceProfileNamedCarryingAs" => Request::CreateInstanceProfileNamedCarrying(
                arg("name")?,
                arg("server_profile")?,
                arg("from")?,
                carry()?,
                principal().map(Some)?,
            ),
            "CreateModelProfileNamed" => {
                Request::CreateModelProfileNamed(arg("name")?, from()?, values()?, None)
            }
            "CreateModelProfileNamedAs" => Request::CreateModelProfileNamed(
                arg("name")?,
                from()?,
                values()?,
                principal().map(Some)?,
            ),
            "CreateModelProfileInEngine" => Request::CreateModelProfileInEngine(
                arg("engine")?,
                arg("name")?,
                from()?,
                values()?,
                None,
            ),
            "CreateModelProfileInEngineAs" => Request::CreateModelProfileInEngine(
                arg("engine")?,
                arg("name")?,
                from()?,
                values()?,
                principal().map(Some)?,
            ),
            // Its removal.
            "DeleteModelProfile" => Request::DeleteModelProfile(arg("profile")?, None),
            "DeleteModelProfileAs" => {
                Request::DeleteModelProfile(arg("profile")?, principal().map(Some)?)
            }
            // The linked-files read and the delete with its files (CM3b):
            // guarded as `configure` is, on both forms. The delete names the
            // roles as the wire words and `even_if_shared`, the flag past a
            // shared file.
            "LinkedFiles" => Request::LinkedFiles(arg("profile")?, None),
            "LinkedFilesAs" => Request::LinkedFiles(arg("profile")?, principal().map(Some)?),
            "DeleteModelProfileWithFiles" => Request::DeleteModelProfileWithFiles(
                arg("profile")?,
                roles()?,
                v.get("even_if_shared")?.as_bool()?,
                None,
            ),
            "DeleteModelProfileWithFilesAs" => Request::DeleteModelProfileWithFiles(
                arg("profile")?,
                roles()?,
                v.get("even_if_shared")?.as_bool()?,
                principal().map(Some)?,
            ),
            // The download verbs (CM3): guarded as `configure` is, on both
            // forms. The start carries the repository, the candidate's file,
            // the sidecar kinds and the display name; the cancel and the
            // discard name the job by its id.
            "StartDownload" => {
                Request::StartDownload(arg("repo")?, arg("file")?, sidecars()?, arg("name")?, None)
            }
            "StartDownloadAs" => Request::StartDownload(
                arg("repo")?,
                arg("file")?,
                sidecars()?,
                arg("name")?,
                principal().map(Some)?,
            ),
            "Downloads" => Request::Downloads(None),
            "DownloadsAs" => Request::Downloads(principal().map(Some)?),
            "CancelDownload" => Request::CancelDownload(arg("job")?, None),
            "CancelDownloadAs" => Request::CancelDownload(arg("job")?, principal().map(Some)?),
            "DiscardDownload" => Request::DiscardDownload(arg("job")?, None),
            "DiscardDownloadAs" => Request::DiscardDownload(arg("job")?, principal().map(Some)?),
            // The origin read (CM6m 4): guarded as `configure` is, on both
            // forms.
            "ModelOrigin" => Request::ModelOrigin(arg("profile")?, None),
            "ModelOriginAs" => Request::ModelOrigin(arg("profile")?, principal().map(Some)?),
            "StrataScanAs" => Request::StrataScan(arg("profile")?, principal().map(Some)?),
            // The prepare of a Strata model build (S8d3): the `As` form only, as `StrataScanAs` is.
            "StartStrataPrepareAs" => {
                let (profile, build, instance_profile, mtp, vision) = strata_prepare_args(&v)?;
                Request::StartStrataPrepare(
                    profile,
                    build,
                    instance_profile,
                    mtp,
                    vision,
                    principal().map(Some)?,
                )
            }
            // The create of an instance. The UL1b verb (`ARCHITECTURE.md`,
            // "Amendment: generated ids", "The verb") names the engine, the
            // INSTANCE profile, the label, the host and the port, and no id:
            // the id is drawn and travels in the answer. The frame's `port` is
            // a number (0: none, the create proposes one).
            "CreateInstance" => Request::CreateInstanceGenerated(
                arg("engine")?,
                arg("instance_profile")?,
                arg("label")?,
                arg("hostname")?,
                port()?,
                None,
            ),
            "CreateInstanceAs" => Request::CreateInstanceGenerated(
                arg("engine")?,
                arg("instance_profile")?,
                arg("label")?,
                arg("hostname")?,
                port()?,
                principal().map(Some)?,
            ),
            // Its removal.
            "RemoveInstance" => Request::RemoveInstance(arg("instance")?, None),
            "RemoveInstanceAs" => Request::RemoveInstance(arg("instance")?, principal().map(Some)?),
            // The list, like `Instances`, with no `As` form: it is answered to
            // any caller.
            "ServerProfiles" => Request::ServerProfiles,
            // The device list: guarded, because the manager runs the engine to
            // read it. It takes no argument.
            "Devices" => Request::Devices(None),
            "DevicesAs" => Request::Devices(principal().map(Some)?),
            // The layer facts of one saved model profile: guarded as reading
            // `models.ini` is, because the manager reads the model file.
            "ModelInfo" => Request::ModelInfo(arg("profile")?, None),
            "ModelInfoAs" => Request::ModelInfo(arg("profile")?, principal().map(Some)?),
            "ModelInfoOf" => Request::ModelInfoOf(arg("profile")?, arg("engine")?, None),
            "ModelInfoOfAs" => {
                Request::ModelInfoOf(arg("profile")?, arg("engine")?, principal().map(Some)?)
            }
            // The node's own info: guarded as `Devices` is, because the read
            // may spawn the Vulkan child. It takes no argument.
            "NodeInfo" => Request::NodeInfo(None),
            "NodeInfoAs" => Request::NodeInfo(principal().map(Some)?),
            // The models folder list: guarded as `Devices` is, because the
            // manager, not the caller, reads the folder. It takes no argument.
            "ModelFiles" => Request::ModelFiles(None),
            "ModelFilesAs" => Request::ModelFiles(principal().map(Some)?),
            // The setting's folder: a plain read, as `Version` is, so no
            // `As` form and no principal.
            "ModelsDir" => Request::ModelsDir,
            "Authenticate" => Request::Authenticate(arg("user")?, arg("password")?),
            // The Hugging Face record (M5b): the bff's account alone, the core
            // judges the principal and the record.
            "SetHfTokenAs" => Request::SetHfToken(principal()?, arg("record")?),
            "ClearHfTokenAs" => Request::ClearHfToken(principal()?),
            "HfCredentials" => Request::HfCredentials,
            "RefreshHfToken" => Request::RefreshHfToken(arg("expected")?, arg("record")?),
            "GatewayConfig" => Request::GatewayConfig,
            "EngineSync" => Request::EngineSync(arg("report")?),
            "NodeSettings" => Request::NodeSettings,
            // The machine's interfaces (BL2): a plain read, as `NodeSettings`
            // is, so no `As` form and no principal.
            "NodeInterfaces" => Request::NodeInterfaces,
            // The setting's write (NS4): the key, the new value and the value
            // the caller read.
            "SetNodeSetting" => {
                Request::SetNodeSetting(arg("key")?, arg("value")?, arg("expected")?, None)
            }
            "SetNodeSettingAs" => Request::SetNodeSetting(
                arg("key")?,
                arg("value")?,
                arg("expected")?,
                principal().map(Some)?,
            ),
            // The gateway's switch (NS7b): `on` is a JSON boolean, for both
            // forms; any other value is no request.
            "SetGatewayEnabled" => Request::SetGatewayEnabled(v.get("on")?.as_bool()?, None),
            "SetGatewayEnabledAs" => {
                Request::SetGatewayEnabled(v.get("on")?.as_bool()?, principal().map(Some)?)
            }
            // The gateway keys (GW2b): guarded by `configure` on both forms.
            "CreateApiKey" => Request::CreateApiKey(arg("name")?, None),
            "CreateApiKeyAs" => Request::CreateApiKey(arg("name")?, principal().map(Some)?),
            "ListApiKeys" => Request::ListApiKeys(None),
            "ListApiKeysAs" => Request::ListApiKeys(principal().map(Some)?),
            "DeleteApiKey" => Request::DeleteApiKey(arg("id")?, None),
            "DeleteApiKeyAs" => Request::DeleteApiKey(arg("id")?, principal().map(Some)?),
            _ => return None,
        })
    }
}

/// The requester of a guarded call: the caller, and the principal the
/// request vouches for when it is an `As` method. A caller with no identity
/// and no principal is refused before anybody is asked, as a D-Bus call
/// without a sender is (`dbus::caller`); with a principal, the caller's
/// identity is the core's business (only the bff vouches,
/// `Manager::check_principal`).
fn requester(caller: &Caller, principal: Option<Principal>) -> Result<Requester, ManagerError> {
    if principal.is_none() && caller.0.is_empty() {
        Err(ManagerError::NotAuthorized)
    } else {
        Ok(Requester {
            caller: caller.clone(),
            principal,
        })
    }
}

/// One instance of the list, as the pipe answers it: the id, the engine, the
/// server profile and the port, the two tag lists, the label, and the three
/// states of the apply (IP3c, `ARCHITECTURE.md` "Convergence"). `converged`
/// says the instance's rendered pair is the pair its profiles render, `reason`
/// is the keyed check that stopped that pair (`null` for a converged instance),
/// and `pendingRestart` says the pair the instance launched with, as its
/// `applied` record holds it, is not the pair on disk: a compare of the files,
/// shown only while the unit is Active (IP3c review 4, PR1). `ListInstances` and `Instances` give the same
/// rows, so a client of the older list of plain ids reads the id out of each
/// row. The label is
/// JSON `null` when the section has none: the pipe has a null, so the row says
/// "no label" and not "an empty label". The instance profile the section runs
/// and the `Hostname` its section sets are appended to the row (IP4b), each
/// `null` when the section names none, the same spelling the label has. The
/// display name is appended after them (UL1b), never `null`: the label, else
/// `<engine> :<port>`, as the manager drew it. The bind choice and the dynamic
/// port flag follow (BL3b): `bind` the canonical choice, the empty string when
/// the section sets none (never `null`, as the D-Bus row has no null), and
/// `dynamicPort` the flag, `false` when unset. The urls follow (BL5u): `urls`
/// the list the section's choice gives on the row's port, empty when the
/// section names no address.
fn instance_row(i: &pai_core::client::InstanceInfo) -> Value {
    json!({
        "id": i.id,
        "engine": i.engine,
        "server_profile": i.server_profile.clone().unwrap_or_default(),
        "port": i.port,
        "profile_tags": i.profile_tags,
        "instance_tags": i.instance_tags,
        "label": i.label,
        "converged": i.converged,
        "reason": i.reason.as_ref().map(|r| json!({
            "key": r.key,
            "args": r.args,
        })),
        "pendingRestart": i.pending_restart,
        "instance_profile": i.instance_profile,
        "hostname": i.hostname,
        "display": i.display,
        "bind": i.bind,
        "dynamicPort": i.dynamic_port,
        "urls": i.urls,
        "group": i.group,
        "gatewayStart": i.gateway_start,
        "switching": i.switching.as_ref().map(|s| json!({
            "phase": s.phase,
            "target": s.target,
            "stopping": s.stopping,
        })),
    })
}

/// One row of a save's `notConverged`: the instance that kept its last good
/// pair, and the keyed check that stopped it, with that check's arguments. The
/// same shape the row of `Instances` carries its `reason` in, so one page reads
/// the tile and a save's answer the same way.
fn not_converged_row(row: &NotConverged) -> Value {
    json!({
        "instance": row.instance,
        "key": row.key,
        "args": row.args,
    })
}

/// The answer of a save that re-renders, as the stream carries it (IP3c,
/// `ARCHITECTURE.md` "Convergence"): the running instances the save moved to a
/// restart, and the instances that kept their last good pair, each with the
/// check that stopped it.
fn affected_answer(affected: Affected) -> Value {
    json!({
        "running": affected.running,
        "notConverged": affected
            .not_converged
            .iter()
            .map(not_converged_row)
            .collect::<Vec<_>>(),
    })
}

/// The answer of a write of the instance profile pool: the same object every
/// save that re-renders answers (IP3c). The entry add and remove write the pool,
/// which is a source of every instance's render, so the states they leave are
/// the states of the node: [`Manager::affected`] reads them from the files, and
/// asks the units for nothing more.
fn pool_answer<S, A, R>(manager: &Manager<S, A, R>) -> Result<Value, ManagerError>
where
    S: ServiceControl,
    A: Authority,
    R: Resolver,
{
    manager.affected().map(affected_answer)
}

/// The state of a `Downloads` row as the stream carries it: the word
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

/// The reply to `request`, run through `manager` as `caller`.
fn answer<S, A, R>(manager: &Arc<Manager<S, A, R>>, caller: &Caller, request: Request) -> Value
where
    S: ServiceControl + Send + Sync + 'static,
    A: Authority + Send + Sync + 'static,
    R: Resolver + Send + Sync + 'static,
{
    let result = match request {
        // One row per instance (`instance_row`): `ListInstances` and `Instances`
        // answer the same rows, so a client of the older list of plain ids reads
        // the id out of each row.
        Request::ListInstances => Ok(json!(manager
            .instances()
            .iter()
            .map(instance_row)
            .collect::<Vec<_>>())),
        // The two tag lists kept apart: the web UI shows the profile's first and
        // says which is which. The server profile of a section that names none is
        // the empty string, the same answer the bus gives.
        Request::Instances => Ok(json!(manager
            .instances()
            .iter()
            .map(instance_row)
            .collect::<Vec<_>>())),
        Request::Status(id) => manager.status(&id).map(|s| json!(state_name(s))),
        // BLs4: the reason of a failed run, for a caller with `control`. The
        // reply is `null` for a unit that is not failed or whose journal gives
        // no reason, the flat `{key, args}` pair for a reason. BLs5d (brief 67
        // SD.1): the pair carries the run the reason was read for, the
        // invocation the manager's cache keys it by, as a `run` member left
        // out when the service manager gives none (never null). The rows carry
        // no reason: the ungated list reads no journal and no run identity, and the
        // reason travels only through this method.
        Request::InstanceFailure(id, principal) => requester(caller, principal)
            .and_then(|who| manager.instance_failure_read(&who, &id))
            .map(|read| match read {
                Some(read) => {
                    let (key, args) = wire_parts(&read.reason);
                    match read.run {
                        Some(run) => json!({"key": key, "args": args, "run": run}),
                        None => json!({"key": key, "args": args}),
                    }
                }
                None => Value::Null,
            }),
        // The setting's folder asks nothing of anybody, as the version does: a
        // text, the empty one when the setting is absent.
        Request::ModelsDir => Ok(json!(manager.models_dir())),
        // The version asks nothing of anybody: every caller gets it, the
        // empty one included.
        Request::Version => Ok(json!({"version": env!("CARGO_PKG_VERSION"), "protocol": PROTOCOL})),
        Request::Start(id, principal) => requester(caller, principal)
            .and_then(|who| manager.start(&who, &id))
            .map(|()| Value::Null),
        Request::Stop(id, principal) => requester(caller, principal)
            .and_then(|who| manager.stop(&who, &id))
            .map(|()| Value::Null),
        Request::Restart(id, principal) => requester(caller, principal)
            .and_then(|who| manager.restart(&who, &id))
            .map(|()| Value::Null),
        Request::ReadFile(name, principal) => manager
            .read_file(requester(caller, principal).ok().as_ref(), &name)
            .map(|file| json!(file.map(|f| json!({"text": f.text, "withheld": f.withheld})))),
        Request::WriteFile(name, contents, keep, principal) => requester(caller, principal)
            .and_then(|who| manager.write_file(&who, &name, &contents, keep))
            .map(|()| Value::Null),
        // The compare and swap: `expected` is the text the caller read, and
        // the core answers `Changed` when the file no longer holds it.
        Request::WriteFileIf(name, contents, expected, principal) => requester(caller, principal)
            .and_then(|who| manager.write_file_if(&who, &name, &contents, &expected))
            .map(affected_answer),
        Request::BootEnabled(id) => manager.boot_enabled(&id).map(|on| json!(on)),
        Request::SetBootEnabled(id, enabled, principal) => requester(caller, principal)
            .and_then(|who| manager.set_boot_enabled(&who, &id, enabled))
            .map(|()| Value::Null),
        // The record's own tags of one instance.
        Request::SetInstanceTags(instance, tags, principal) => requester(caller, principal)
            .and_then(|who| manager.set_instance_tags(&who, &instance, &tags))
            .map(|()| Value::Null),
        // The label of one instance, the text the web UI shows beside its id.
        Request::SetInstanceLabel(instance, label, principal) => requester(caller, principal)
            .and_then(|who| manager.set_instance_label(&who, &instance, &label))
            .map(|()| Value::Null),
        Request::SetInstanceGroup(instance, group, principal) => requester(caller, principal)
            .and_then(|who| manager.set_instance_group(&who, &instance, &group))
            .map(|()| Value::Null),
        Request::SetInstanceGatewayStart(instance, on, principal) => requester(caller, principal)
            .and_then(|who| manager.set_instance_gateway_start(&who, &instance, on))
            .map(|()| Value::Null),
        Request::SetInstanceTurns(instance, with, principal) => requester(caller, principal)
            .and_then(|who| manager.set_instance_turns(&who, &instance, &with))
            .map(|()| Value::Null),
        // The tags of one model profile, in `model-tags.ini`.
        Request::SetModelProfileTags(profile, tags, principal) => requester(caller, principal)
            .and_then(|who| manager.set_model_profile_tags(&who, &profile, &tags))
            .map(|()| Value::Null),
        // The name verbs (N4): the server and instance profiles answer nothing,
        // the model's save answers the apply's rows.
        Request::SetServerProfileName(profile, name, principal) => requester(caller, principal)
            .and_then(|who| manager.set_server_profile_name(&who, &profile, &name))
            .map(|()| Value::Null),
        Request::SetModelProfileName(model, name, principal) => requester(caller, principal)
            .and_then(|who| manager.set_model_profile_name(&who, &model, &name))
            .map(affected_answer),
        Request::UpdateModelProfile(profile, engine, values, form, revision, principal) => {
            requester(caller, principal)
                .and_then(|who| {
                    manager.update_model_profile(&who, &profile, &engine, &values, &form, &revision)
                })
                .map(affected_answer)
        }
        Request::RemoveModelProfileForm(profile, engine, principal) => requester(caller, principal)
            .and_then(|who| manager.remove_model_profile_form(&who, &profile, &engine))
            .map(affected_answer),
        Request::SetInstanceProfileName(profile, name, principal) => requester(caller, principal)
            .and_then(|who| manager.set_instance_profile_name(&who, &profile, &name))
            .map(|()| Value::Null),
        Request::ProfileNames(principal) => requester(caller, principal)
            .and_then(|who| manager.profile_names(&who))
            .map(|rows| {
                json!(rows
                    .iter()
                    .map(|p| json!({"kind": p.kind, "id": p.id, "name": p.name}))
                    .collect::<Vec<_>>())
            }),
        // A new server profile. The port travels as an integer and 0 is no
        // port, so the file the core writes carries no `Port` key.
        Request::CreateServerProfile(engine, profile, port, principal) => {
            requester(caller, principal)
                .and_then(|who| {
                    manager.create_server_profile(
                        &who,
                        &engine,
                        &profile,
                        (port != 0).then_some(port),
                    )
                })
                .map(|()| Value::Null)
        }
        // Its removal.
        Request::DeleteServerProfile(engine, profile, principal) => requester(caller, principal)
            .and_then(|who| manager.delete_server_profile(&who, &engine, &profile))
            .map(|()| Value::Null),
        // Its copy: the source's bytes land in the new file, and the reply is
        // the unit.
        Request::CopyServerProfile(engine, from, profile, principal) => {
            requester(caller, principal)
                .and_then(|who| manager.copy_server_profile(&who, &engine, &from, &profile))
                .map(|()| Value::Null)
        }
        // A new model profile, born switched off: the id, the profile to copy
        // and the keys of the file pick.
        Request::CreateModelProfile(profile, from, values, principal) => {
            requester(caller, principal)
                .and_then(|who| manager.create_model_profile(&who, &profile, &from, &values))
                .map(|()| Value::Null)
        }
        // The named creates (N5t): the drawn id is the answer.
        Request::CreateServerProfileNamed(engine, name, from, principal) => {
            requester(caller, principal)
                .and_then(|who| manager.create_server_profile_named(&who, &engine, &name, &from))
                .map(Value::String)
        }
        Request::CreateInstanceProfileNamed(name, server_profile, from, principal) => {
            requester(caller, principal)
                .and_then(|who| {
                    manager.create_instance_profile_named(&who, &name, &server_profile, &from, None)
                })
                .map(Value::String)
        }
        Request::CreateInstanceProfileNamedCarrying(
            name,
            server_profile,
            from,
            carry,
            principal,
        ) => requester(caller, principal)
            .and_then(|who| {
                let carry: Vec<&str> = carry.iter().map(String::as_str).collect();
                manager.create_instance_profile_named(
                    &who,
                    &name,
                    &server_profile,
                    &from,
                    Some(&carry),
                )
            })
            .map(Value::String),
        Request::CreateModelProfileNamed(name, from, values, principal) => {
            requester(caller, principal)
                .and_then(|who| manager.create_model_profile_named(&who, &name, &from, &values))
                .map(Value::String)
        }
        Request::CreateModelProfileInEngine(engine, name, from, values, principal) => {
            requester(caller, principal)
                .and_then(|who| {
                    manager.create_model_profile_in_engine(&who, &engine, &name, &from, &values)
                })
                .map(Value::String)
        }
        // Its removal. The delete re-renders, so it answers the apply's rows
        // like every save that re-renders (IP4a).
        Request::DeleteModelProfile(profile, principal) => requester(caller, principal)
            .and_then(|who| manager.delete_model_profile(&who, &profile))
            .map(affected_answer),
        // Every file the profile's section links (CM3b): one row per file, the
        // role's wire word, the path, every shard's path, the bytes on disk,
        // the other profiles that link it and the delete's verdict.
        Request::LinkedFiles(profile, principal) => requester(caller, principal)
            .and_then(|who| manager.linked_files(&who, &profile))
            .map(|rows| {
                json!(rows
                    .iter()
                    .map(|row| json!({
                        "role": role_word(row.file.role),
                        "path": row.file.path.display().to_string(),
                        "files": row
                            .file
                            .files
                            .iter()
                            .map(|file| file.display().to_string())
                            .collect::<Vec<_>>(),
                        "size": row.file.size,
                        "used_by": row.file.used_by,
                        "deletable": row.deletable,
                    }))
                    .collect::<Vec<_>>())
            }),
        // The delete with its files (CM3b): the child's report, the files it
        // removed, kept and failed with their sizes, messages and the profiles
        // that hold them, and the folders it emptied, beside the names of the
        // files kept outside the models folder, and the paths a Strata model
        // profile names (`kept`, S8d8). A file the child failed is
        // reported here and does not bring the section back.
        Request::DeleteModelProfileWithFiles(profile, roles, even_if_shared, principal) => {
            requester(caller, principal)
                .and_then(|who| {
                    manager.delete_model_profile_with_files(&who, &profile, &roles, even_if_shared)
                })
                .map(|deleted| {
                    json!({
                        "outcome": {
                            "removed": deleted.outcome.removed.iter()
                                .map(|(file, size)| json!([file.display().to_string(), size]))
                                .collect::<Vec<_>>(),
                            "kept": deleted.outcome.kept.iter()
                                .map(|(name, users)| json!([name, users]))
                                .collect::<Vec<_>>(),
                            "failed": deleted.outcome.failed.iter()
                                .map(|(file, error)| json!([file.display().to_string(), error]))
                                .collect::<Vec<_>>(),
                            "dirs_removed": deleted.outcome.dirs_removed.iter()
                                .map(|dir| dir.display().to_string())
                                .collect::<Vec<_>>(),
                        },
                        "outside": deleted.outside,
                        "kept": deleted.kept,
                    })
                })
        }
        // The download verbs (CM3): the start answers the drawn job id, the
        // list the jobs with their progress, the cancel and the discard
        // nothing. Each is guarded as `configure` is.
        Request::StartDownload(repo, file, sidecars, name, principal) => {
            requester(caller, principal)
                .and_then(|who| {
                    manager.start_download(
                        &who,
                        super::download::DownloadRequest {
                            repo,
                            file,
                            sidecars,
                            name,
                        },
                    )
                })
                .map(Value::String)
        }
        Request::Downloads(principal) => requester(caller, principal)
            .and_then(|who| manager.downloads(&who))
            .map(|rows| {
                json!(rows
                    .iter()
                    .map(|row| json!({
                        "job": row.job,
                        "state": download_state_word(row.state),
                        "done": row.done,
                        "total": row.total,
                        "profile": row.profile,
                        "error": row.error,
                        "name": row.name,
                        "repo": row.repo,
                        "engine": row.engine,
                        "phase": row.phase,
                        "shadow": row.shadow,
                        "source": row.source,
                        "shadow_name": row.shadow_name,
                    }))
                    .collect::<Vec<_>>())
            }),
        Request::CancelDownload(job, principal) => requester(caller, principal)
            .and_then(|who| manager.cancel_download(&who, &job))
            .map(|()| Value::Null),
        Request::DiscardDownload(job, principal) => requester(caller, principal)
            .and_then(|who| manager.discard_download(&who, &job))
            .map(|()| Value::Null),
        // The origin row of the profile's model file (CM6m 4): the repository,
        // the tag, the commit and the sidecar kinds, or JSON null when the
        // file has no row. An id the pool names no section of is the keyed
        // `no-model-profile-named`.
        Request::ModelOrigin(profile, principal) => requester(caller, principal)
            .and_then(|who| manager.model_origin(&who, &profile))
            .map(|origin| {
                origin
                    .map(|origin| {
                        json!({
                            "repo": origin.repo,
                            "tag": origin.tag,
                            "commit": origin.commit,
                            "sidecars": origin.sidecars,
                        })
                    })
                    .unwrap_or(Value::Null)
            }),
        // The scan of a Strata model profile's file (S8d2): Strata's answer, as the manager
        // checked it.
        Request::StrataScan(profile, principal) => requester(caller, principal)
            .and_then(|who| manager.strata_scan(&who, &profile))
            .map(Value::String),
        // The prepare of a Strata model build (S8d3): the job's id.
        Request::StartStrataPrepare(profile, build, instance_profile, mtp, vision, principal) => {
            requester(caller, principal)
                .and_then(|who| {
                    manager.start_strata_prepare(
                        &who,
                        super::strata_prepare::StrataPrepare {
                            profile,
                            build,
                            instance_profile,
                            mtp,
                            vision,
                        },
                    )
                })
                .map(Value::String)
        }
        // A new instance whose id the manager drew (UL1b). The reply is the
        // drawn id beside the port, the pair the caller of the web reads: it
        // never named the id and cannot list it. The frame's `port` of 0 names
        // none: the create then proposes the lowest free one, as the empty
        // address text does in the core.
        Request::CreateInstanceGenerated(
            engine,
            instance_profile,
            label,
            hostname,
            port,
            principal,
        ) => requester(caller, principal)
            .and_then(|who| {
                manager.create_instance_generated(
                    &who,
                    &engine,
                    &instance_profile,
                    &label,
                    &hostname,
                    &if port == 0 {
                        String::new()
                    } else {
                        port.to_string()
                    },
                )
            })
            .map(|(id, port)| json!({ "id": id, "port": port })),
        // Its removal.
        Request::RemoveInstance(instance, principal) => requester(caller, principal)
            .and_then(|who| manager.remove_instance(&who, &instance))
            .map(|()| Value::Null),
        // ── The instance profile verbs (`ARCHITECTURE.md` "Instance
        // profiles"). The answers are the shape the bff reads: one object per
        // profile, the pool's text as `revision` on `GetInstanceProfile`
        // alone (the pool has one text).
        Request::InstanceProfiles(principal) => requester(caller, principal)
            .and_then(|who| manager.instance_profiles(&who))
            .map(|rows| {
                json!(rows
                    .iter()
                    .map(|p| json!({
                        "id": p.id,
                        "server_profile": p.server_profile,
                        "entries": p.entries,
                    }))
                    .collect::<Vec<_>>())
            }),
        Request::GetInstanceProfile(profile, principal) => requester(caller, principal)
            .and_then(|who| manager.instance_profile(&who, &profile))
            .map(|p| {
                json!({
                    "server_profile": p.server_profile,
                    "entries": p.entries,
                    "revision": p.revision,
                })
            }),
        Request::CreateInstanceProfile(profile, server_profile, principal) => {
            requester(caller, principal)
                .and_then(|who| manager.create_instance_profile(&who, &profile, &server_profile))
                .map(|()| Value::Null)
        }
        Request::DeleteInstanceProfile(profile, principal) => requester(caller, principal)
            .and_then(|who| manager.delete_instance_profile(&who, &profile))
            .map(|()| Value::Null),
        Request::CopyInstanceProfile(from, profile, principal) => requester(caller, principal)
            .and_then(|who| manager.copy_instance_profile(&who, &from, &profile))
            .map(|()| Value::Null),
        Request::CopyInstanceProfileCarrying(from, profile, carry, principal) => {
            requester(caller, principal)
                .and_then(|who| {
                    let carry: Vec<&str> = carry.iter().map(String::as_str).collect();
                    manager.copy_instance_profile_carrying(&who, &from, &profile, &carry)
                })
                .map(|()| Value::Null)
        }
        // An entry of the pool is the render of every instance running the
        // profile, so these two writes answer the apply as every save does
        // (IP3c, `ARCHITECTURE.md` "Convergence").
        // STEP 31: the Shadow's id, with the apply's answer (IP3c).
        Request::AddInstanceProfileShadow(
            profile,
            original,
            name,
            from_profile,
            from_entry,
            principal,
        ) => requester(caller, principal)
            .and_then(|who| {
                manager.add_instance_profile_shadow(
                    &who,
                    &profile,
                    &original,
                    &name,
                    &from_profile,
                    &from_entry,
                )
            })
            .and_then(|(id, _)| {
                pool_answer(manager).map(|mut answer| {
                    answer["id"] = json!(id);
                    answer
                })
            }),
        Request::RemoveInstanceProfileModel(profile, model, principal) => {
            requester(caller, principal)
                .and_then(|who| manager.remove_instance_profile_model(&who, &profile, &model))
                .and_then(|_| pool_answer(manager))
        }
        // The keys of one entry: the entry rides the render of every instance
        // running the profile, so the answer is the whole apply, the running
        // instances the write left drifting beside the rows of the node
        // (`Manager::set_instance_profile_model`). The save names no instance
        // (IP4).
        Request::SetInstanceProfileModel(profile, model, values, revision, principal) => {
            requester(caller, principal)
                .and_then(|who| {
                    manager.set_instance_profile_model(&who, &profile, &model, &values, &revision)
                })
                .map(affected_answer)
        }
        // The switch of an instance profile to another server profile: it moves
        // the ground of every entry of the profile, so it answers the apply too,
        // the instances whose card the switch took away among them (IP4a).
        Request::SetInstanceProfileServer(profile, server_profile, principal) => {
            requester(caller, principal)
                .and_then(|who| {
                    manager.set_instance_profile_server(&who, &profile, &server_profile)
                })
                .map(affected_answer)
        }
        // The switch of a Shadow: the one line of its entry moves, and the
        // answer is the apply's rows as the entry save's (35b).
        Request::SetInstanceProfileShadowEnabled(profile, shadow, enabled, principal) => {
            requester(caller, principal)
                .and_then(|who| {
                    manager.set_instance_profile_shadow_enabled(&who, &profile, &shadow, enabled)
                })
                .map(affected_answer)
        }
        Request::SetInstanceProfile(instance, profile, revision, principal) => {
            requester(caller, principal)
                .and_then(|who| manager.set_instance_profile(&who, &instance, &profile, &revision))
                .map(affected_answer)
        }
        Request::SetInstanceAddress(instance, host, port, revision, principal) => {
            requester(caller, principal)
                .and_then(|who| {
                    manager.set_instance_address(&who, &instance, &host, &port, &revision)
                })
                .map(affected_answer)
        }
        Request::SetInstanceBind(instance, bind, port, dynamic, revision, principal) => {
            requester(caller, principal)
                .and_then(|who| {
                    manager.set_instance_bind(&who, &instance, &bind, &port, dynamic, &revision)
                })
                .map(affected_answer)
        }
        // One object per server profile, the instance that runs it the empty
        // string when no instance does: the same answer the bus gives.
        Request::ServerProfiles => Ok(json!(manager
            .server_profiles()
            .iter()
            .map(|p| json!({
                "id": p.id,
                "engine": p.engine,
                "port": p.port,
                "tags": p.tags,
                "instance": p.instance.clone().unwrap_or_default(),
            }))
            .collect::<Vec<_>>())),
        // The node's compute devices, as the probe read them, with the second
        // it ran beside them: 0 is no probe, as on the bus. The rows are the
        // probe's own, in its order, the CPU pseudo-device left out by the
        // core. Beside them the host's inventory (R1): `ram_mib` MiB of RAM and
        // `cpu_threads` logical CPUs, the node's own reading, answered whatever
        // the probe did, 0 for a figure the host did not give.
        Request::Devices(principal) => requester(caller, principal)
            .and_then(|who| manager.devices(&who))
            .map(|list| {
                json!({
                    "probed_at": list.probed_at.unwrap_or_default(),
                    "ram_mib": list.ram_mib,
                    "cpu_threads": list.cpu_threads,
                    "devices": list
                        .devices
                        .iter()
                        .map(|d| json!({
                            "id": d.id,
                            "name": d.name,
                            "backend": d.backend,
                            "total_mib": d.total_mib,
                            "free_mib": d.free_mib,
                        }))
                        .collect::<Vec<_>>(),
                })
            }),
        // The layer facts of one saved model profile, the reply of the design:
        // `model` the path it resolved (null when the section names none),
        // `info` the four counts with the tensor list (`tensors` rows of `name`
        // and `bytes`, `tensors_truncated`), `reason` the keyed why. Exactly one
        // of the two is ever there: an outcome the read could not answer is a
        // success of the call with `info` null, and the reader's own text never
        // travels, so no byte of a file it refused reaches the frame.
        Request::ModelInfo(profile, principal) => requester(caller, principal)
            .and_then(|who| manager.model_info(&who, &profile))
            .map(model_info_json),
        // `ModelInfo` of one engine's form of the profile (NB6): the same reply.
        Request::ModelInfoOf(profile, engine, principal) => requester(caller, principal)
            .and_then(|who| manager.model_info_of(&who, &profile, &engine))
            .map(model_info_json),
        // The node's own info, the document of the design: `os` its three
        // texts, `vulkan` the word the child answered, `gpus` one row per GPU
        // with the kernel's driver and the Vulkan one joined onto it. Every
        // text is a string or null, and the serializer writes every key: a
        // fact the host did not answer is `null`, and the row's `vulkan` is
        // the pair or null, never a pair of nothing. No memory fields (M7,
        // ARCHITECTURE.md "Always running, and the node's metrics"): the
        // observer samples the node's live memory.
        Request::NodeInfo(principal) => requester(caller, principal)
            .and_then(|who| manager.node_info(&who))
            .map(|reply| {
                json!({
                    "os": {
                        "name": reply.os.name,
                        "version": reply.os.version,
                        "kernel": reply.os.kernel,
                    },
                    "vulkan": pai_core::vulkan::word(reply.vulkan),
                    "gpus": reply
                        .gpus
                        .iter()
                        .map(|g| json!({
                            "pci": g.pci,
                            "vendor": g.vendor,
                            "name": g.name,
                            "driver": g.driver,
                            "version": g.version,
                            "vulkan": g.vulkan.as_ref().map(|d| json!({
                                "driver": d.driver,
                                "info": d.info,
                            })),
                        }))
                        .collect::<Vec<_>>(),
                })
            }),
        // The node's one models folder, the document of the design: `dir` the
        // folder as an absolute path, `files` one row per `.gguf` with its
        // bytes, its shard count and its category (the first subfolder, `null`
        // for a file of the folder itself), `truncated` the walk's bound, and
        // `error` the folder's keyed why. A folder that is missing, is not a
        // folder, or cannot be read is an OK answer with `files` empty and the
        // key there: the picker's empty list with a text, never the call's
        // failure.
        Request::ModelFiles(principal) => requester(caller, principal)
            .and_then(|who| manager.model_files(&who))
            .map(|reply| {
                json!({
                    "dir": reply.dir,
                    "files": reply
                        .files
                        .iter()
                        .map(|f| json!({
                            "path": f.path,
                            "size": f.size,
                            "shards": f.shards,
                            "category": f.category,
                        }))
                        .collect::<Vec<_>>(),
                    "truncated": reply.truncated,
                    "error": reply
                        .error
                        .map(|e| json!({"key": e.key, "args": e.args})),
                })
            }),
        // The Hugging Face record (M5b): every one goes to the core, which
        // answers only the bff's account; a record the rules refuse is refused
        // whole, with nothing written.
        Request::SetHfToken(principal, text) => requester(caller, Some(principal))
            .and_then(|who| manager.set_hf_token(&who, &text))
            .map(|()| Value::Null),
        Request::ClearHfToken(principal) => requester(caller, Some(principal))
            .and_then(|who| manager.clear_hf_token(&who))
            .map(|()| Value::Null),
        Request::HfCredentials => manager
            .hf_credentials(caller)
            .and_then(|record| match record {
                Some(record) => super::service::hf_record_text(&record).map(Value::String),
                None => Ok(Value::Null),
            }),
        Request::RefreshHfToken(expected, text) => manager
            .refresh_hf_token(caller, &expected, &text)
            .map(|()| Value::Null),
        // The gateway's configuration: the JSON of the answer, to the gateway alone.
        Request::GatewayConfig => requester(caller, None)
            .and_then(|who| manager.gateway_config(&who))
            .map(|cfg| pai_core::client::gateway_config_json(&cfg)),
        Request::EngineSync(report) => requester(caller, None)
            .and_then(|who| manager.engine_sync(&who, &report))
            .and_then(|answer| {
                serde_json::from_str(&answer)
                    .map_err(|_| ManagerError::Io(std::io::ErrorKind::InvalidData))
            }),
        Request::NodeSettings => manager
            .node_settings(caller)
            .map(|reply| pai_core::client::node_settings_json(&reply)),
        // The machine's interfaces (BL2): the JSON of the list, no right asked.
        Request::NodeInterfaces => manager
            .node_interfaces(caller)
            .map(|rows| pai_core::client::node_interfaces_json(&rows)),
        // The setting's write (NS4): the caller's own call, or the `As` form
        // (NS4b) the bff sends for a signed-in user.
        Request::SetNodeSetting(key, value, expected, principal) => requester(caller, principal)
            .and_then(|who| manager.set_node_setting(&who, &key, &value, &expected))
            .map(|()| Value::Null),
        // The gateway's switch (NS7b): the caller's own call, or the `As` form
        // the bff sends for a signed-in user.
        Request::SetGatewayEnabled(on, principal) => requester(caller, principal)
            .and_then(|who| manager.set_gateway_enabled(&who, on))
            .map(|()| Value::Null),
        // The gateway keys (GW2b): the create answers the key text once, the list
        // its rows without the hash, the delete nothing.
        Request::CreateApiKey(name, principal) => requester(caller, principal)
            .and_then(|who| manager.create_api_key(&who, &name))
            .map(|key| Value::String(key.as_str().to_string())),
        Request::ListApiKeys(principal) => requester(caller, principal)
            .and_then(|who| manager.list_api_keys(&who))
            .map(|rows| {
                Value::Array(
                    rows.iter()
                        .map(|row| {
                            json!({
                                "id": row.id,
                                "name": row.name,
                                "created": row.created,
                                "createdBy": row.created_by,
                            })
                        })
                        .collect(),
                )
            }),
        Request::DeleteApiKey(id, principal) => requester(caller, principal)
            .and_then(|who| manager.delete_api_key(&who, &id))
            .map(|()| Value::Null),
        // The empty caller too goes to the core, which answers only the bff.
        Request::Authenticate(user, password) => manager
            .authenticate(caller, &user, &password)
            .map(|(ok, admin)| json!({"authenticated": ok, "can_configure": admin})),
    };
    match result {
        Ok(value) => json!({"ok": value}),
        Err(e) => error_value(error_reply(&e)),
    }
}

fn error_value((name, message): (String, String)) -> Value {
    json!({"error": {"name": name, "message": message}})
}

/// Answer BadRequest, then end the connection with an error.
fn bad_request(stream: &mut impl Write) -> std::io::Result<()> {
    let reply = error_value((BAD_REQUEST.to_string(), "BadRequest".to_string()));
    write_frame(stream, reply.to_string().as_bytes())?;
    Err(Error::new(ErrorKind::InvalidData, BAD_REQUEST))
}

/// Serve one connection: read requests until the stream ends, answer each
/// through `manager` in order, as `caller` (who opened the connection; an
/// empty one is refused its own changes, nobody asked; an `As` request goes
/// to the core, which gates the principal on the caller). Ok when the stream
/// ends between frames; an error when it ends inside one, fails, or carries
/// a frame that is no request (answered with [`BAD_REQUEST`] first, the rest
/// of the stream left unread). Never panics on what it reads.
pub fn serve_stream<S, A, R>(
    manager: &Arc<Manager<S, A, R>>,
    caller: Caller,
    mut stream: impl Read + Write,
) -> std::io::Result<()>
where
    S: ServiceControl + Send + Sync + 'static,
    A: Authority + Send + Sync + 'static,
    R: Resolver + Send + Sync + 'static,
{
    loop {
        let body = match read_frame(&mut stream) {
            Ok(Some(body)) => body,
            Ok(None) => return Ok(()),
            Err(FrameError::Io(e)) => return Err(e),
            Err(FrameError::TooLong(_)) => return bad_request(&mut stream),
        };
        let Some(request) = Request::parse(&body) else {
            return bad_request(&mut stream);
        };
        let reply = answer(manager, &caller, request);
        write_frame(&mut stream, reply.to_string().as_bytes())?;
    }
}

#[cfg(test)]
#[path = "pipe_tests.rs"]
mod tests;
