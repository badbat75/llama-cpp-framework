//! The configurator's client of the manager (`pai-manager`): the instances it
//! runs and the files of the system directory, behind [`ManagerClient`]. On
//! Linux the client speaks D-Bus ([`dbus`]).

use crate::checks::Refusal;
use crate::host::OsInfo;
use crate::instance_profiles;
use crate::strings;
use crate::vulkan::{NodeGpu, Status};

/// The prefix of the manager's error names, `<prefix><Kind>`.
const ERROR_PREFIX: &str = "org.privateai.Manager1.Error.";

#[cfg(target_os = "linux")]
pub mod dbus;
pub mod pipe;
#[cfg(windows)]
pub mod timed_pipe;

/// The state of an instance, as the manager names it (systemd's
/// `ActiveState`); a name it does not know is kept as [`InstanceState::Other`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceState {
    Active,
    Inactive,
    Activating,
    Deactivating,
    Failed,
    Other(String),
}

impl InstanceState {
    /// The state the manager's `Status` reply `name` stands for.
    pub fn from_name(name: &str) -> InstanceState {
        match name {
            "active" => InstanceState::Active,
            "inactive" => InstanceState::Inactive,
            "activating" => InstanceState::Activating,
            "deactivating" => InstanceState::Deactivating,
            "failed" => InstanceState::Failed,
            other => InstanceState::Other(other.to_string()),
        }
    }

    /// The manager's name of the state, the one [`InstanceState::from_name`]
    /// read.
    pub fn name(&self) -> &str {
        match self {
            InstanceState::Active => "active",
            InstanceState::Inactive => "inactive",
            InstanceState::Activating => "activating",
            InstanceState::Deactivating => "deactivating",
            InstanceState::Failed => "failed",
            InstanceState::Other(name) => name,
        }
    }
}

/// Why a call to the manager failed: one variant per error the manager
/// replies with (`org.privateai.Manager1.Error.<Kind>`), plus
/// [`ClientError::Unavailable`] when there is no manager to ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientError {
    NotAuthorized,
    InvalidId,
    NoInstance,
    /// The instance runs under Strata: its server profile is edited in the web UI (S6d1), so
    /// the command line reads and writes none of its files.
    InstanceEngineStrata,
    BadFileName,
    /// The id of the instance already on that address.
    AddressInUse(String),
    /// No server profile of that name: no such file, or a name that builds
    /// none.
    NoServerProfile(String),
    /// No instance profile of that name in the pool.
    NoInstanceProfile(String),
    /// The server profile is used by this other instance. The wire message is
    /// the profile and the instance, in that order, split on `SEP`, as a
    /// refusal's values are.
    ServerProfileInUse(String, String),
    /// A server profile with that name is already there: a create overwrites
    /// nothing.
    ServerProfileExists(String),
    /// An instance profile with that name is already there: a
    /// create overwrites nothing.
    InstanceProfileExists(String),
    /// The instance profile is the one this instance runs. The
    /// wire message is the profile and the instance, split on `SEP`.
    InstanceProfileInUse(String, String),
    /// The host that does not resolve.
    UnresolvableHost(String),
    /// The service manager's own message.
    Service(String),
    /// The I/O error kind.
    Io(String),
    /// The content check that refused the write.
    Invalid(Refusal),
    /// The file no longer holds the content the caller named, or is not
    /// there: the compare and swap refused, nothing was written.
    Changed,
    /// No manager answers: not running, its name not on the bus, no bus.
    Unavailable,
    /// Any other failure, with its detail.
    Other(String),
}

impl ClientError {
    /// The error an error reply named `name` with message `message` stands for.
    pub fn from_reply(name: &str, message: &str) -> ClientError {
        let other = || ClientError::Other(format!("{name}: {message}"));
        match name {
            "org.freedesktop.DBus.Error.ServiceUnknown"
            | "org.freedesktop.DBus.Error.NameHasNoOwner"
            | "org.freedesktop.DBus.Error.UnknownObject" => return ClientError::Unavailable,
            _ => {}
        }
        let Some(kind) = name.strip_prefix(ERROR_PREFIX) else {
            return other();
        };
        match kind {
            "NotAuthorized" => ClientError::NotAuthorized,
            "InvalidId" => ClientError::InvalidId,
            "NoInstance" => ClientError::NoInstance,
            "BadFileName" => ClientError::BadFileName,
            "AddressInUse" => ClientError::AddressInUse(message.to_string()),
            "UnresolvableHost" => ClientError::UnresolvableHost(message.to_string()),
            "Service" => ClientError::Service(message.to_string()),
            "Io" => ClientError::Io(message.to_string()),
            "Invalid" => Refusal::decode(message).map_or_else(other, ClientError::Invalid),
            "Changed" => ClientError::Changed,
            // The server profile that is not there, and the instance running
            // it: both name the profile, the second names the holder too,
            // after the separator `checks::SEP` (the manager's `encode`).
            "NoServerProfile" => ClientError::NoServerProfile(message.to_string()),
            "NoInstanceProfile" => ClientError::NoInstanceProfile(message.to_string()),
            "ServerProfileExists" => ClientError::ServerProfileExists(message.to_string()),
            // The instance profile pair, the in-use one split at
            // the separator as the server profile's is.
            "InstanceProfileExists" => ClientError::InstanceProfileExists(message.to_string()),
            "InstanceProfileInUse" => {
                message
                    .split_once('\u{1f}')
                    .map_or_else(other, |(profile, instance)| {
                        ClientError::InstanceProfileInUse(profile.to_string(), instance.to_string())
                    })
            }
            "ServerProfileInUse" => {
                const SEP: char = '\u{1f}';
                message
                    .split_once(SEP)
                    .map_or_else(&other, |(profile, instance)| {
                        ClientError::ServerProfileInUse(profile.to_string(), instance.to_string())
                    })
            }
            _ => other(),
        }
    }

    /// The text the configurator shows, from the strings file.
    pub fn text(&self) -> String {
        match self {
            ClientError::NotAuthorized => strings::t("client-not-authorized"),
            ClientError::InvalidId => strings::t("client-invalid-id"),
            ClientError::NoInstance => strings::t("client-no-instance"),
            ClientError::InstanceEngineStrata => strings::t("instance-engine-strata"),
            ClientError::BadFileName => strings::t("client-bad-file-name"),
            ClientError::AddressInUse(id) => strings::fill("client-address-in-use", &[id]),
            // The arms are forced by the exhaustive match, the smallest the
            // tests below pin.
            ClientError::NoServerProfile(_) => strings::t("client-no-server-profile"),
            ClientError::NoInstanceProfile(_) => strings::t("client-no-instance-profile"),
            ClientError::ServerProfileInUse(profile, instance) => {
                strings::fill("client-server-profile-in-use", &[profile, instance])
            }
            ClientError::ServerProfileExists(profile) => {
                strings::fill("client-server-profile-exists", &[profile])
            }
            ClientError::InstanceProfileExists(profile) => {
                strings::fill("client-instance-profile-exists", &[profile])
            }
            ClientError::InstanceProfileInUse(profile, instance) => {
                strings::fill("client-instance-profile-in-use", &[profile, instance])
            }
            ClientError::UnresolvableHost(host) => {
                strings::fill("client-unresolvable-host", &[host])
            }
            ClientError::Service(m) => strings::fill("client-service-failed", &[m]),
            ClientError::Io(kind) => strings::fill("client-io-failed", &[kind]),
            ClientError::Invalid(r) => r.text(),
            ClientError::Changed => strings::t("client-changed"),
            ClientError::Unavailable => strings::t("client-unavailable"),
            ClientError::Other(detail) => strings::fill("client-other", &[detail]),
        }
    }
}

/// A file the manager read: its text, and whether the manager withheld
/// `OpencodeApiKey` from it (the value blanked: the caller may not configure).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagerFile {
    pub text: String,
    pub withheld: bool,
}

/// What the manager's `Version` answers: the framework version it runs, and
/// the version of the protocol it speaks, which grows with each additive
/// change to the manager's methods.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagerVersion {
    pub version: String,
    pub protocol: u32,
}

/// One instance, as `instances()` answers it: the id, the engine it runs, the
/// server profile its section names, the port that profile answers on, the
/// tags of that profile and the tags of the record. The two lists stay apart:
/// the web UI shows the profile's first, and says which is which.
///
/// `server_profile` is the `ServerProfile` of the instance's `instances.ini`
/// section verbatim: the server file the instance reads is
/// `server@<server_profile>.ini`, not one named after the id. `None` is a
/// manager of an older protocol, which answers no field.
///
/// `label` is the `Label` of the instance's section, trimmed as the writer
/// wrote it (IL1): the name the web UI shows beside the id. `None` is no
/// label, which is what a section with no `Label` key is, and what a manager
/// of an older protocol answers: the UI falls back to the engine and the port.
///
/// The last three are the states of the apply (IP3c, `ARCHITECTURE.md`
/// "Convergence"), derived by the manager from the files and never kept:
/// `converged` says the instance's rendered pair is the pair its profiles
/// render, `reason` is the keyed check that stopped the pair when it is not
/// (`None` for a converged instance), and `pending_restart` says the running
/// instance runs a pair that is not the one on disk. A manager of a protocol
/// that answers none of them reads converged with no drift.
///
/// The last two are appended to the row (IP4b): `instance_profile` is the
/// `InstanceProfile` of the instance's section, the instance profile it runs,
/// and `hostname` the `Hostname` its section sets. Each is `None` when the
/// section names none: the bus answers the empty string, the pipe a null, and
/// the record's blank is the same. `server_profile` sits one step behind
/// `instance_profile`, the profile the pool's section for it names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstanceInfo {
    pub id: String,
    pub engine: String,
    pub server_profile: Option<String>,
    pub port: u16,
    pub profile_tags: Vec<String>,
    pub instance_tags: Vec<String>,
    pub label: Option<String>,
    pub converged: bool,
    pub reason: Option<NotConverged>,
    pub pending_restart: bool,
    pub instance_profile: Option<String>,
    pub hostname: Option<String>,
    /// The display name of the row, appended to it (UL1b): the label, else
    /// `<engine> :<port>` (ARCHITECTURE.md, "The display name"). The manager
    /// draws it from the section; a pipe row of a manager that answers no
    /// `display` reads empty.
    pub display: String,
    /// The bind choice of the section, canonical, `""` when unset
    /// (ARCHITECTURE.md "Bind addresses as a choice, and a dynamic port",
    /// the rows' `bind`).
    pub bind: String,
    /// The section's dynamic port flag (the row's `dynamicPort`).
    pub dynamic_port: bool,
    /// The urls the row's choice gives on its port (BL5u,
    /// `pai_core::bind::urls`), empty when the section names no address.
    pub urls: Vec<String>,
    /// The word of the instances that take turns with this one (`ExclusiveGroup`).
    pub group: Option<String>,
    /// Whether the gateway may start it, `None` when unread.
    pub gateway_start: Option<bool>,
    /// The switch this instance is in, as its target or as one stopped for it.
    pub switching: Option<InstanceSwitching>,
}

/// One switch as the rows of its instances show it: `phase` is `waiting`, `stopping` or
/// `starting`, `target` and `stopping` are instance ids.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstanceSwitching {
    pub phase: String,
    pub target: String,
    pub stopping: Vec<String>,
}

/// One instance's not-converged reason: the keyed check that refused to write
/// its pair, with the arguments the check carried (the strings file fills them
/// in, `pai_core::checks`). The manager answers it as `{key, args}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotConverged {
    pub key: String,
    pub args: Vec<String>,
}

/// One instance a save's render pass refused, as the save's own answer reports
/// it (IP4a): the instance, and the keyed check that stopped its pair, with the
/// arguments that check carried. The wire row is `{instance, key, args}`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NotConvergedRow {
    pub instance: String,
    pub key: String,
    pub args: Vec<String>,
}

/// What every save that re-renders answers (`ARCHITECTURE.md` "Convergence",
/// IP4a): `running`, the running instances the write left drifting from the pair
/// they launched with, in id order, beside `not_converged`, one row per instance
/// whose pair the write did not leave, with the key of the check that stopped it.
/// [`ManagerClient`]'s re-rendering writes answer it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Affected {
    pub running: Vec<String>,
    pub not_converged: Vec<NotConvergedRow>,
}

/// One row of [`ManagerClient::profile_names`] (N4): the profile's kind, its
/// id and its display name (the name key, else the id). `kind` is `server`,
/// `model` or `instance`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileName {
    pub kind: String,
    pub id: String,
    pub name: String,
}

/// One compute device of the node, as the engine's own probe reported it: the
/// id `device` takes (`ROCm0`), the product name, the backend (the id without
/// its trailing digits, case kept), and the device memory in MiB at the moment
/// of the probe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub backend: String,
    pub total_mib: u64,
    pub free_mib: u64,
}

/// The node's inventory, as [`ManagerClient::devices`] answers it: the
/// moment of the probe in Unix seconds UTC (`None` when no probe answered,
/// which is no list either) and one entry per device in the probe's order,
/// the CPU pseudo-device left out. The list lives as long as the manager's
/// probe does, so the moment travels with it: the memory of a card is what it
/// was at the probe, never now.
///
/// Beside the list, the host the cards sit in (ARCHITECTURE.md (1) "The node
/// inventory"): `ram_mib`, the total physical memory in MiB, and
/// `cpu_threads`, the logical CPUs the manager may use. They travel with the
/// list because they are one read of what the node holds, never because the
/// engine reported them: a probe that failed leaves both answered, and 0 on
/// each is the host's own "no figure" (a caller caps nothing at 0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeDevices {
    pub probed_at: Option<u64>,
    pub ram_mib: u64,
    pub cpu_threads: u32,
    pub devices: Vec<DeviceInfo>,
}

/// One server profile, as `server_profiles()` answers it: the name of its file
/// (`server@<id>.ini`), the engine it serves, the port its `Port` answers (the
/// default when the file names none), the tags of its `[Server]` section, and
/// the first instance whose `instances.ini` section points at it (`None` when
/// no section does).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerProfileInfo {
    pub id: String,
    pub engine: String,
    pub port: u16,
    pub tags: Vec<String>,
    pub instance: Option<String>,
}

/// One instance profile, as `instance_profiles()` and
/// `instance_profile()` answer it (`ARCHITECTURE.md` "Instance profiles",
/// slice IP3): the section's id, the server profile its section names, and
/// the model profiles its entry sections give it. `revision` is the text of
/// `instance-profiles.ini` the read returned, the revision
/// `set_instance_profile` and `set_instance_address` send back: the pool has
/// one text, so `instance_profiles` leaves it empty and only
/// `instance_profile` answers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceProfileInfo {
    pub id: String,
    pub server_profile: String,
    pub entries: Vec<String>,
    pub revision: String,
}

/// What a new model profile is built from (`CreateModelProfile`,
/// `ARCHITECTURE.md` "Create, clone and delete model profiles from the web"):
/// a copy of a profile the pool holds, a `model` file of the node, or a
/// Hugging Face repository with an optional file inside it (the `value` object
/// `GET api/hf/files` answers). Exactly one source, which is why the client
/// carries one enum: the manager judges the shape of a call that arrives with
/// two, or none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelProfileSource {
    /// A copy of the pool's model profile `id`, its section's lines kept.
    From(String),
    /// A new profile with one `model` line.
    Model(String),
    /// A new profile with `hf-repo`, and its `hf-file` when the pick named one.
    Hf { repo: String, file: Option<String> },
    /// A new profile with the caller's own lines: the model key and every
    /// other key of the profile a caller already has (a download's model
    /// profile, whose keys come with it). The manager judges each key, so a
    /// key of the entry is refused as on a pick.
    Keys(Vec<(String, String)>),
}

impl ModelProfileSource {
    /// The pair `CreateModelProfile` takes: the profile to copy, `""` when the
    /// source is a pick, and the pick's keys, `""` for a clone. A `Keys` source
    /// is no copy either: its lines are the caller's own. A transport expands
    /// the enum this way, the manager never seeing it.
    pub fn as_source(&self) -> (String, Vec<(String, String)>) {
        match self {
            Self::From(id) => (id.clone(), Vec::new()),
            Self::Model(model) => (String::new(), vec![("model".into(), model.clone())]),
            Self::Hf { repo, file } => {
                let mut values = vec![("hf-repo".into(), repo.clone())];
                if let Some(file) = file {
                    values.push(("hf-file".into(), file.clone()));
                }
                (String::new(), values)
            }
            Self::Keys(values) => (String::new(), values.clone()),
        }
    }
}

/// One tensor of a model, as the tensor list of [`ModelFacts`] carries it: the
/// name the GGUF header spells (`blk.7.ffn_gate_exps.weight`), and the bytes the
/// tensor occupies in its shard. The page places weights by these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TensorRow {
    pub name: String,
    pub bytes: u64,
}

/// The layer facts of one saved model profile's `model` file, as
/// [`ManagerClient::model_info`] answers them: what the model profile page's
/// sliders run over. The counts are the GGUF header's own (`<arch>.block_count`,
/// `<arch>.expert_count`, `<arch>.expert_used_count`), the block count falling
/// back to the blocks the tensor names mention, and an expert count the header
/// lacks is 0. `moe` is the file having routed-expert tensors. `tensors` is every
/// tensor of every shard, each shard's tensors in data-offset order, shard
/// after shard, at most `gguf_shape::MAX_TENSOR_ROWS` of them and within
/// `gguf_shape::MAX_TENSOR_LIST_BYTES` of their JSON, and `tensors_truncated`
/// says the model has more than the list carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelFacts {
    pub block_count: u64,
    pub moe: bool,
    pub expert_count: u64,
    pub expert_used: u64,
    pub tensors: Vec<TensorRow>,
    pub tensors_truncated: bool,
    /// `<arch>.nextn_predict_layers`: the MTP heads the file embeds, 0 for none.
    pub mtp_heads: u64,
    /// The GGUF's `general.architecture`, `None` when the reply carries none (LA3).
    pub architecture: Option<String>,
    /// Whether the installed llama.cpp lists that architecture; `None` when unknown (LA3).
    pub architecture_known: Option<bool>,
}

/// Why a model profile answers no facts, as the page shows it: a key of the
/// strings files and the values of its `{0}`, `{1}` (the wire's `{key, args}`).
/// It is the answer of a read that worked, not a refusal: the manager answers
/// `Ok` with `reason` where it has no facts to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason {
    pub key: String,
    pub args: Vec<String>,
}

impl Reason {
    /// The text of the key with its args filled in, in the strings file this
    /// process reads, the way [`Refusal::text`] renders a refusal.
    ///
    /// One arm per key, each with its own args, so the strings lint
    /// (`binding_lint`) holds every text to the values it passes. A key this
    /// build does not know (a manager of another protocol) renders as the key
    /// itself, what `strings::t` makes of a key with no entry.
    pub fn text(&self) -> String {
        let v = |i: usize| self.args.get(i).map_or("", String::as_str);
        match self.key.as_str() {
            "model-info-fetched" => strings::fill("model-info-fetched", &[&v(0)]),
            "model-profile-no-model" => strings::fill("model-profile-no-model", &[&v(0)]),
            "model-info-no-native" => strings::fill("model-info-no-native", &[&v(0)]),
            "model-info-missing" => strings::fill("model-info-missing", &[&v(0)]),
            "model-info-unreadable" => strings::fill("model-info-unreadable", &[&v(0)]),
            other => strings::t(other),
        }
    }
}

/// The `ModelInfo` / `ModelInfoAs` reply: `model` is the profile's `model`
/// resolved to an absolute path (the pool's `[*]` standing in for a section
/// that names none; `None` when there is nothing to resolve), `info` the facts
/// of that file, and `reason` why there are none. Exactly one of `info` and
/// `reason` is `Some`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelInfoReply {
    pub model: Option<String>,
    pub info: Option<ModelFacts>,
    pub reason: Option<Reason>,
}

// The rows of the download verbs (CM3) and of the linked-files verbs
// (CM3b): both transports fill them.

/// A download job's state as the jobs list reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadState {
    Running,
    Done,
    Failed,
    Cancelled,
}

/// The origin of a profile's model file (CM6m 4): the repository, the tag and
/// the commit its download fetched, and the sidecar kinds it took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelOrigin {
    pub repo: String,
    pub tag: String,
    pub commit: String,
    pub sidecars: Vec<String>,
}

/// One row of the download jobs list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadJob {
    pub job: String,
    /// CM6m 1: the profile name the job asked for.
    pub name: String,
    /// CM6m 1: the repository the job asked for.
    pub repo: String,
    pub state: DownloadState,
    pub done: u64,
    pub total: u64,
    pub profile: Option<String>,
    pub error: Option<String>,
    /// S8d3: the engine the job prepares for (`llama.cpp` or `strata`).
    pub engine: String,
    /// S8d3: the last step title a Strata job reported, as its own words.
    pub phase: Option<String>,
    /// S8d3: the Shadow a Strata job added (`<instance profile>/<model id>`).
    pub shadow: Option<String>,
    /// S8d8a: the llama.cpp model profile a Strata prepare started from; none for a llama.cpp download.
    pub source: Option<String>,
    /// SD107: the name of the Shadow a Strata job added (its `display-name`); none before the job reports one.
    pub shadow_name: Option<String>,
}

/// The state a wire word stands for (`running`, `done`, `failed`,
/// `cancelled`), the state of a `Downloads` row as the bus and the stream
/// carry it. A word this protocol does not know is `None`.
pub fn download_state_of_word(word: &str) -> Option<DownloadState> {
    match word {
        "running" => Some(DownloadState::Running),
        "done" => Some(DownloadState::Done),
        "failed" => Some(DownloadState::Failed),
        "cancelled" => Some(DownloadState::Cancelled),
        _ => None,
    }
}

/// One file a model profile links, with the verdict of the delete
/// ([`ManagerClient::linked_files`], CM3b): the file as the manager's
/// [`crate::linked_files`] read reports it, and `deletable`, whether the
/// delete may take it (a file outside the models folder's four subfolders is
/// never removed).
#[derive(Debug, Clone, PartialEq)]
pub struct LinkedFileRow {
    pub file: crate::linked_files::LinkedFile,
    pub deletable: bool,
}

/// What a delete with its files did
/// ([`ManagerClient::delete_model_profile_with_files`], CM3b): the child's
/// report, every file it was asked for removed or failed with its size or
/// message and the folders it emptied, beside the names of the files the
/// profile linked outside the models folder, kept on disk.
#[derive(Debug, PartialEq)]
pub struct DeletedFiles {
    pub outcome: crate::linked_files::Outcome,
    pub outside: Vec<String>,
    /// The paths a Strata model profile names, kept on disk (S8d8).
    pub kept: Vec<String>,
}

/// The role's word on the wire: the role of a `LinkedFiles` row and the roles
/// a `DeleteModelProfileWithFiles` asks for (`model`, `mmproj`, `draft`). A
/// word this protocol does not know is [`role_of_word`]'s `None`.
pub fn role_word(role: crate::linked_files::Role) -> &'static str {
    match role {
        crate::linked_files::Role::Model => "model",
        crate::linked_files::Role::Mmproj => "mmproj",
        crate::linked_files::Role::Draft => "draft",
        crate::linked_files::Role::Ple => "ple",
    }
}

/// The role a wire word stands for, `None` for a word this protocol does not
/// know.
pub fn role_of_word(word: &str) -> Option<crate::linked_files::Role> {
    match word {
        "model" => Some(crate::linked_files::Role::Model),
        "mmproj" => Some(crate::linked_files::Role::Mmproj),
        "draft" => Some(crate::linked_files::Role::Draft),
        "ple" => Some(crate::linked_files::Role::Ple),
        _ => None,
    }
}

/// The node's own info, as [`ManagerClient::node_info`] answers it
/// (`ARCHITECTURE.md`, "About and node info", slice AN3): the operating system
/// the host runs, what the node's Vulkan read answered, and one row per GPU
/// with the kernel's driver and the Vulkan one. The three parts are the
/// readers' own types ([`OsInfo`], [`Status`] and [`NodeGpu`]), so the reply is
/// the host's answer with nothing added to it: a fact the host did not answer
/// is `None`, and a Vulkan read that gave nothing to trust is [`Status::Failed`].
///
/// The bounds are the manager's, read into these types by `pai-core`'s own
/// readers: at most `MAX_GPU_ROWS` rows (32, `host`, the join in `vulkan`
/// truncating to the same const) and texts of at most 128 bytes for a sysfs
/// value (`SYSFS_VALUE_MAX_BYTES`) and `TEXT_MAX_BYTES` (256) for a Vulkan one,
/// a text over the cap being `None`. A caller of this reply reads the answer it
/// is given: the bff sends every field as it arrived and caps nothing again, so
/// one reader's bound is the only one a row ever meets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeInfoReply {
    pub os: OsInfo,
    pub vulkan: Status,
    pub gpus: Vec<NodeGpu>,
}

/// One model file of the node's models folder, as the file list of
/// [`ModelFilesReply`] carries it (M3 of "Choosing the model file on the web",
/// `ARCHITECTURE.md`): the absolute path (the value a pick writes into the
/// profile, naming the same file on every instance), the bytes of the file
/// (the first shard's, for a split model), the number of shards of a split
/// model (1 for a single file), and the first subfolder under the models
/// folder (the GUI's `model_scan::Category::subdir` layout: `models`,
/// `mmprojs`, `mtps`, `dflashs`), `None` for a file that sits in the folder
/// itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelFileRow {
    pub path: String,
    pub size: u64,
    pub shards: u64,
    pub category: Option<String>,
}

/// The node's one models folder, as [`ManagerClient::model_files`] answers it:
/// the folder as an absolute path, the `.gguf` files under it (regular files,
/// any case, recursive to the manager's depth bound, a split model once as its
/// first shard, symlinked directories not followed, dot-folders skipped, at
/// most the manager's entry bound of them and then `truncated` true), and
/// `error`: the keyed [`Reason`] the folder answered nothing (missing, not a
/// folder, unreadable). That answer is a SUCCESS of the call, not a refusal:
/// the picker shows the empty list with the folder's own text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelFilesReply {
    pub dir: String,
    pub files: Vec<ModelFileRow>,
    pub truncated: bool,
    pub error: Option<Reason>,
}

/// GW2b2: the most bytes of a `GatewayConfig` answer's JSON, half the pipe's frame.
pub const GATEWAY_ANSWER_MAX_BYTES: usize = 512 * 1024;

/// Bounds a `GatewayConfig` answer's JSON to `max_bytes`: the rows in their order
/// keep their first that fit, the rest go, and every key stays (GW2b2). Exact: the
/// answer it returns is at most `max_bytes` long as serde_json spells it.
pub fn bound_gateway_answer(mut answer: serde_json::Value, max_bytes: usize) -> serde_json::Value {
    use serde_json::Value;
    let mut rows = match answer.get_mut("backends").map(Value::take) {
        Some(Value::Array(rows)) => rows,
        Some(other) => {
            answer["backends"] = other;
            return answer;
        }
        None => return answer,
    };
    answer["backends"] = Value::Array(Vec::new());
    // The answer with its rows array empty ("[]" among its bytes), then each row
    // in turn: its own bytes, and a comma from the second one on.
    let mut used = answer.to_string().len();
    let mut kept = 0;
    for row in &rows {
        let len = row.to_string().len() + usize::from(kept > 0);
        if used + len > max_bytes {
            break;
        }
        used += len;
        kept += 1;
    }
    rows.truncate(kept);
    answer["backends"] = Value::Array(rows);
    answer
}

/// The manager's `GatewayConfig` answer (ARCHITECTURE.md, "The
/// gateway (R11", "Where its configuration comes from").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayConfig {
    pub revision: String,
    pub keys: Vec<GatewayKey>,
    /// Empty: no option is defined.
    pub options: serde_json::Value,
    pub backends: Vec<GatewayBackend>,
    /// True while the node has no key: the gateway answers without one (NK1, ARCHITECTURE.md "No key, no header").
    pub keyless: bool,
}

/// One key of a `GatewayConfig`: its id and the SHA-256 of its text, never the text.
/// Its `Debug` leaves the hash out.
#[derive(Clone, PartialEq, Eq)]
pub struct GatewayKey {
    pub id: String,
    pub sha256: String,
}

impl std::fmt::Debug for GatewayKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GatewayKey")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// The JSON of a `GatewayConfig` answer, as the transports carry it (GW2b2).
pub fn gateway_config_json(cfg: &GatewayConfig) -> serde_json::Value {
    use serde_json::json;
    json!({
        "revision": cfg.revision,
        "keys": cfg.keys.iter().map(|k| json!({"id": k.id, "sha256": k.sha256})).collect::<Vec<_>>(),
        "options": cfg.options,
        "backends": cfg.backends.iter().map(|b| {
            let models = b.models.iter()
                .map(|m| {
                    let mut model =
                        json!({"name": m.name, "profile": m.profile, "tags": m.tags, "use": m.usage});
                    if let Some(config) = &m.config {
                        model["config"] = json!(config);
                    }
                    if let Some(settings) = &m.settings {
                        model["settings"] = json!(settings);
                    }
                    model
                })
                .collect::<Vec<_>>();
            let mut row = json!({
                "name": b.name,
                "address": b.address,
                "state": b.state,
                "group": b.group,
                "startable": b.startable,
                "models": models,
            });
            if let Some(version) = &b.engine_version {
                row["engineVersion"] = json!(version);
            }
            row
        }).collect::<Vec<_>>(),
        "keyless": cfg.keyless,
    })
}

/// The `GatewayConfig` a reply's JSON holds, `None` when a field is missing or of
/// another shape: a reply that is no complete configuration is no answer (GW2b2).
pub fn gateway_config_of(v: &serde_json::Value) -> Option<GatewayConfig> {
    use serde_json::Value;
    let text = |v: &Value, key: &str| v.get(key)?.as_str().map(str::to_string);
    let keys = v
        .get("keys")?
        .as_array()?
        .iter()
        .map(|k| {
            Some(GatewayKey {
                id: text(k, "id")?,
                sha256: text(k, "sha256")?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let backends = v
        .get("backends")?
        .as_array()?
        .iter()
        .map(|b| {
            let group = match b.get("group")? {
                Value::Null => None,
                Value::String(group) => Some(group.clone()),
                _ => return None,
            };
            let models = b
                .get("models")?
                .as_array()?
                .iter()
                .map(|m| {
                    // GW9a: an earlier manager leaves `tags` out, read as none; any
                    // other value than a list of texts is no answer.
                    let tags = match m.get("tags") {
                        None => Vec::new(),
                        Some(tags) => tags
                            .as_array()?
                            .iter()
                            .map(|tag| tag.as_str().map(str::to_string))
                            .collect::<Option<Vec<_>>>()?,
                    };
                    // LT2: an earlier manager leaves `use` out; a word not known
                    // passes, any other value than a text is no answer.
                    let usage = match m.get("use") {
                        None | Some(Value::Null) => None,
                        Some(usage) => Some(usage.as_str()?.to_string()),
                    };
                    // SH1: an earlier manager leaves `config` out; any other value
                    // than a text is no answer.
                    let config = match m.get("config") {
                        None | Some(serde_json::Value::Null) => None,
                        Some(config) => Some(config.as_str()?.to_string()),
                    };
                    let settings = match m.get("settings") {
                        None => None,
                        Some(Value::String(settings)) => Some(settings.clone()),
                        Some(_) => return None,
                    };
                    Some(GatewayModel {
                        config,
                        settings,
                        name: text(m, "name")?,
                        profile: text(m, "profile")?,
                        tags,
                        usage,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            let engine_version = match b.get("engineVersion") {
                None => None,
                Some(Value::String(version)) => Some(version.clone()),
                Some(_) => return None,
            };
            Some(GatewayBackend {
                engine_version,
                name: text(b, "name")?,
                address: text(b, "address")?,
                state: text(b, "state")?,
                group,
                startable: b.get("startable")?.as_bool()?,
                models,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    // NK1: `keyless` is optional, an earlier manager leaves it out: absent is
    // false, a value that is not a bool is no answer.
    let keyless = match v.get("keyless") {
        None => false,
        Some(value) => value.as_bool()?,
    };
    Some(GatewayConfig {
        revision: text(v, "revision")?,
        keys,
        options: v.get("options")?.clone(),
        backends,
        keyless,
    })
}

/// One instance of a `GatewayConfig`, running or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayBackend {
    /// `<engine>-<id>`.
    pub name: String,
    /// The IP socket address the instance listens on.
    pub address: String,
    /// `running`, `starting`, `stopping`, `stopped` or `failed`.
    pub state: String,
    /// Null until GW6.
    pub group: Option<String>,
    /// False until GW6.
    pub startable: bool,
    pub models: Vec<GatewayModel>,
    /// SH7: the version of the engine the instance runs; `None` when the
    /// manager does not say it, or while the instance waits for a restart.
    pub engine_version: Option<String>,
}

/// One model an instance serves, from its render: the display name and the model
/// profile's generated id, with that profile's tags (GW9a).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GatewayModel {
    /// The id of the configuration (the Shadow) the model is served by.
    pub config: Option<String>,
    /// SH7: 8 hex digits over the settings the model is served with; `None`
    /// as `engine_version`.
    pub settings: Option<String>,
    pub name: String,
    pub profile: String,
    pub tags: Vec<String>,
    /// The wire's `use`: `text`, `embedding` or `rerank`; `None` from a manager
    /// that does not say it.
    pub usage: Option<String>,
}

/// One gateway API key as the list answers it (GW2b): never its text nor its hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiKeyInfo {
    pub id: String,
    pub name: String,
    /// Unix seconds of the create.
    pub created: i64,
    pub created_by: String,
}

/// The instance profiles of the pool, each with the pool's text as its
/// revision: the list's revision when it carries one, else the profile's own
/// read. Only a profile with entries is read, since a Shadow is an entry. A
/// profile deleted between the list and its read is left out; any other
/// failure of a read is the answer's error.
pub fn pool_with_texts<C: ManagerClient + ?Sized>(
    client: &C,
) -> Result<Vec<InstanceProfileInfo>, ClientError> {
    let mut pool = Vec::new();
    for mut profile in client.instance_profiles()? {
        if !profile.entries.is_empty() && profile.revision.is_empty() {
            match client.instance_profile(&profile.id) {
                Ok(full) => profile.revision = full.revision,
                Err(ClientError::NoInstanceProfile(_)) => continue,
                Err(e) => return Err(e),
            }
        }
        pool.push(profile);
    }
    Ok(pool)
}

/// The ids of the profiles of `pool` holding a configuration whose `same-as`
/// is `model` (any letter case), in the pool's order, each once. The text
/// names the originals, so a profile is an owner by its text alone.
pub fn shadow_owners(pool: &[InstanceProfileInfo], model: &str) -> Vec<String> {
    let mut owners: Vec<String> = Vec::new();
    for shadow in pool_shadows(pool, model) {
        if !owners.contains(&shadow.owner) {
            owners.push(shadow.owner);
        }
    }
    owners
}

/// One Shadow of a model profile in the instance profile pool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolShadow {
    /// The pool entry's id, as the list gives it.
    pub owner: String,
    /// The instance profile's id as its section spells it.
    pub profile: String,
    /// The Shadow's entry id.
    pub id: String,
    pub name: Option<String>,
    pub enabled: bool,
}

/// The Shadows of `model` in `pool` (any letter case of `same-as`), in the pool's
/// order: only the entries of the profile's own section count. A text shared by
/// several profiles (the pool's text is every profile's revision) is parsed once.
pub fn pool_shadows(pool: &[InstanceProfileInfo], model: &str) -> Vec<PoolShadow> {
    let mut parsed: Vec<(&str, Vec<instance_profiles::Profile>)> = Vec::new();
    let mut shadows = Vec::new();
    for profile in pool {
        let at = match parsed
            .iter()
            .position(|(text, _)| *text == profile.revision)
        {
            Some(at) => at,
            None => {
                parsed.push((
                    &profile.revision,
                    instance_profiles::parse(&profile.revision),
                ));
                parsed.len() - 1
            }
        };
        for found in parsed[at]
            .1
            .iter()
            .filter(|found| found.id.eq_ignore_ascii_case(&profile.id))
        {
            for entry in found.entries.iter().filter(|entry| {
                entry
                    .same_as
                    .as_deref()
                    .is_some_and(|same| same.eq_ignore_ascii_case(model))
            }) {
                shadows.push(PoolShadow {
                    owner: profile.id.clone(),
                    profile: found.id.clone(),
                    id: entry.model.clone(),
                    name: entry.name.clone(),
                    enabled: entry.enabled,
                });
            }
        }
    }
    shadows
}

/// What the configurator asks the manager.
pub trait ManagerClient {
    fn list_instances(&self) -> Result<Vec<String>, ClientError>;
    fn status(&self, id: &str) -> Result<InstanceState, ClientError>;
    fn start(&self, id: &str) -> Result<(), ClientError>;
    fn stop(&self, id: &str) -> Result<(), ClientError>;
    fn restart(&self, id: &str) -> Result<(), ClientError>;
    /// The file, or None when it does not exist.
    fn read_file(&self, name: &str) -> Result<Option<ManagerFile>, ClientError>;
    /// Replace the file with `contents`. With `keep_api_key`, an instance
    /// file keeps the `OpencodeApiKey` the manager holds, whatever `contents`
    /// says of it: for a caller the key was withheld from.
    fn write_file(&self, name: &str, contents: &str, keep_api_key: bool)
        -> Result<(), ClientError>;
    /// Replace the file with `contents` only while it still holds `expected`,
    /// the text the caller read: a file that is not there, or holds something
    /// else, is [`ClientError::Changed`], and nothing is written. Guarded as
    /// `write_file` is. No `keep_api_key`: the caller that holds the file's
    /// own text has no key to preserve.
    ///
    /// A write of a served file re-renders, so it answers [`Affected`] (IP4a).
    ///
    /// The default body is for a transport that speaks no compare and swap:
    /// the call is one it cannot make, said as [`ClientError::Other`]. A
    /// transport that speaks the method overrides it.
    fn write_file_if(
        &self,
        name: &str,
        contents: &str,
        expected: &str,
    ) -> Result<Affected, ClientError> {
        let _ = (name, contents, expected);
        Err(ClientError::Other(
            "this transport of the manager speaks no compare and swap".into(),
        ))
    }
    /// Whether the instance starts when the system starts.
    fn boot_enabled(&self, id: &str) -> Result<bool, ClientError>;
    /// Make the instance start when the system starts, or not.
    fn set_boot_enabled(&self, id: &str, enabled: bool) -> Result<(), ClientError>;
    /// The instances the manager knows, each with the tags of the server
    /// profile it points at and the tags of the record itself. Answered to any
    /// caller, as the list of ids is.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no Instances".into(),
        ))
    }
    /// The reason of instance `id`'s failed run (`InstanceFailure`, or its
    /// `As` form on an acting client). A transport that speaks the method
    /// overrides it.
    fn instance_failure(
        &self,
        _id: &str,
    ) -> Result<Option<crate::unit_failure::FailureReason>, ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no InstanceFailure".into(),
        ))
    }
    /// BLs5d (brief 67 SD.1): the reason of instance `id`'s failed run with
    /// the run it belongs to, [`crate::unit_failure::FailureRead`]: the
    /// invocation the reason was read for, `None` when the service manager
    /// gives none. On the bus it is `InstanceFailureRead` (and its `As`
    /// form), on the pipe the `run` member of the `InstanceFailure` reply;
    /// the gate is [`Self::instance_failure`]'s. A transport that speaks the
    /// method overrides it; the default answers as a transport that cannot
    /// make the call.
    fn instance_failure_read(
        &self,
        id: &str,
    ) -> Result<Option<crate::unit_failure::FailureRead>, ClientError> {
        let _ = id;
        Err(ClientError::Other(
            "this transport of the manager has no InstanceFailureRead".into(),
        ))
    }
    /// Creates an instance of the engine `engine`, pointing it at the instance
    /// profile `instance_profile` and naming it `label` and `hostname`, on
    /// `port` (`0` for none, the manager then proposes the lowest free one of
    /// the engines' range, `EnginePorts`): a name the pool has no section for is
    /// [`ClientError::NoInstanceProfile`]. The manager DRAWS the instance's id,
    /// writes the record's section and answers the drawn id beside the port
    /// (UL1b, `ARCHITECTURE.md`, "Amendment: generated ids", "The API").
    /// Guarded as a write of a served file is.
    fn create_instance(
        &self,
        engine: &str,
        instance_profile: &str,
        label: &str,
        hostname: &str,
        port: u16,
    ) -> Result<(String, u16), ClientError> {
        let _ = (engine, instance_profile, label, hostname, port);
        Err(ClientError::Other(
            "this transport of the manager has no CreateInstance".into(),
        ))
    }
    /// Removes the instance `id`: its unit, its record section, its assignment
    /// sections and its model-profile render, leaving the server profile, the
    /// model profiles and the state. Guarded as a write of a served file is.
    fn remove_instance(&self, id: &str) -> Result<(), ClientError> {
        let _ = id;
        Err(ClientError::Other(
            "this transport of the manager has no RemoveInstance".into(),
        ))
    }
    /// Writes the server profile `profile` of the engine `engine`: a new
    /// `server@<profile>.ini` with the server config's defaults and `port`
    /// (`None` leaves the file no `Port`, so the default port answers). An
    /// entry already at that name is [`ClientError::ServerProfileExists`], and
    /// nothing is written. Guarded as a write of a served file is.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn create_server_profile(
        &self,
        engine: &str,
        profile: &str,
        port: Option<u16>,
    ) -> Result<(), ClientError> {
        let _ = (engine, profile, port);
        Err(ClientError::Other(
            "this transport of the manager has no CreateServerProfile".into(),
        ))
    }
    /// Removes the server profile `profile` of the engine `engine`, when no
    /// instance points at it: one a section names is
    /// [`ClientError::ServerProfileInUse`], one that is no file
    /// [`ClientError::NoServerProfile`]. Guarded as a write of a served file is.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn delete_server_profile(&self, engine: &str, profile: &str) -> Result<(), ClientError> {
        let _ = (engine, profile);
        Err(ClientError::Other(
            "this transport of the manager has no DeleteServerProfile".into(),
        ))
    }
    /// Copies the server profile `from` of the engine `engine` to a new
    /// profile `profile`, byte for byte: the same file a save writes, with
    /// the source's keys (the API key included, which never leaves the
    /// manager). A name the id rule refuses is the keyed
    /// `server-profile-bad-id`, a name the engine has is
    /// [`ClientError::ServerProfileExists`], a source with no file is
    /// [`ClientError::NoServerProfile`]. Guarded as a write of a served
    /// file is.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn copy_server_profile(
        &self,
        engine: &str,
        from: &str,
        profile: &str,
    ) -> Result<(), ClientError> {
        let _ = (engine, from, profile);
        Err(ClientError::Other(
            "this transport of the manager has no CopyServerProfile".into(),
        ))
    }
    // The instance profile verbs (ARCHITECTURE.md "Instance
    // profiles", slice IP3). The default bodies say the transport speaks none
    // of them, as every verb of an older manager does.
    /// The node's instance profiles, each with its server profile, its entry
    /// models and the file's text as revision.
    fn instance_profiles(&self) -> Result<Vec<InstanceProfileInfo>, ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no InstanceProfiles".into(),
        ))
    }
    /// The ids of the instance profiles whose entries list the model profile
    /// `model`: what the web UI's model profile list and page answer `usedBy`
    /// with (the design's IP4, "Model profiles", slice IP4e). The profiles
    /// holding a configuration whose `same-as` is the model, in the pool's
    /// order, each once ([`shadow_owners`]). Entries are configuration ids, so
    /// an entry's own id is never compared with the model: only the text's
    /// `same-as` names the original. The pool is read by [`pool_with_texts`]
    /// over [`Self::instance_profiles`] and [`Self::instance_profile`], the
    /// verbs every transport of a manager of this protocol speaks; a machine
    /// with no pool answers no owner.
    fn used_by(&self, model: &str) -> Result<Vec<String>, ClientError> {
        Ok(shadow_owners(&pool_with_texts(self)?, model))
    }
    /// One instance profile, by id.
    fn instance_profile(&self, profile: &str) -> Result<InstanceProfileInfo, ClientError> {
        let _ = profile;
        Err(ClientError::Other(
            "this transport of the manager has no GetInstanceProfile".into(),
        ))
    }
    /// Writes a new instance profile running the server profile
    /// `server_profile`. Guarded as a write of a served file is.
    fn create_instance_profile(
        &self,
        profile: &str,
        server_profile: &str,
    ) -> Result<(), ClientError> {
        let _ = (profile, server_profile);
        Err(ClientError::Other(
            "this transport of the manager has no CreateInstanceProfile".into(),
        ))
    }
    /// Removes an instance profile no instance runs. Guarded as a write of a
    /// served file is.
    fn delete_instance_profile(&self, profile: &str) -> Result<(), ClientError> {
        let _ = profile;
        Err(ClientError::Other(
            "this transport of the manager has no DeleteInstanceProfile".into(),
        ))
    }
    /// Copies the instance profile `from` to a new profile `profile`: the
    /// section and every entry section `[<from>/<model>]` of the source, in
    /// the source's order, appended to the pool. A name the id rule refuses
    /// is the keyed `instance-profile-bad-id`, a name the pool has is
    /// [`ClientError::InstanceProfileExists`], a source the pool has no
    /// section for is [`ClientError::NoInstanceProfile`]. Guarded as a write
    /// of a served file is.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn copy_instance_profile(&self, from: &str, profile: &str) -> Result<(), ClientError> {
        let _ = (from, profile);
        Err(ClientError::Other(
            "this transport of the manager has no CopyInstanceProfile".into(),
        ))
    }
    /// Copies the instance profile `from` to a new profile `profile`, carrying
    /// only the entries `carry` names (S20b): the carried sections cross byte
    /// for byte in the source's order, the name drops, the source is untouched.
    /// An empty `carry` is the keyed `instance-profile-empty-carry`, a carry id
    /// the source does not list is `no-instance-profile-model` `[from, model]`.
    /// Guarded as a write of a served file is.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn copy_instance_profile_carrying(
        &self,
        from: &str,
        profile: &str,
        carry: &[&str],
    ) -> Result<(), ClientError> {
        let _ = (from, profile, carry);
        Err(ClientError::Other(
            "this transport of the manager has no CopyInstanceProfileCarrying".into(),
        ))
    }
    /// Gives the instance profile `profile` a Shadow of the model profile
    /// `original`, named `name` (STEP 31): the id the manager drew, and the
    /// apply's answer ([`Affected`]). `from_profile` and `from_entry` name the
    /// entry whose hardware keys the Shadow copies; both empty for none. Guarded
    /// as a write of a served file is.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn add_instance_profile_shadow(
        &self,
        profile: &str,
        original: &str,
        name: &str,
        from_profile: &str,
        from_entry: &str,
    ) -> Result<(String, Affected), ClientError> {
        let _ = (profile, original, name, from_profile, from_entry);
        Err(ClientError::Other(
            "this transport of the manager has no AddInstanceProfileShadow".into(),
        ))
    }
    /// Takes the model profile `model` away from the instance profile
    /// `profile`. Guarded as a write of a served file is. Answers
    /// [`Affected`].
    fn remove_instance_profile_model(
        &self,
        profile: &str,
        model: &str,
    ) -> Result<Affected, ClientError> {
        let _ = (profile, model);
        Err(ClientError::Other(
            "this transport of the manager has no RemoveInstanceProfileModel".into(),
        ))
    }
    /// Saves the entry `[<profile>/<model>]` with `values`, the entry whole as
    /// the page sent it, only while `instance-profiles.ini` still holds
    /// `revision`, the text the caller read: other bytes are
    /// [`ClientError::Changed`], and the save writes nothing. The entry belongs
    /// to the profile, so no instance is named (IP4a): the save re-renders every
    /// instance running the profile, and answers [`Affected`]. An entry of a
    /// profile that does not list the model is the keyed refusal
    /// `no-instance-profile-model`, and a value the entry checks refuse is
    /// [`ClientError::Invalid`]. Guarded as a write of a served file is.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn set_instance_profile_model(
        &self,
        profile: &str,
        model: &str,
        values: &[(String, String)],
        revision: &str,
    ) -> Result<Affected, ClientError> {
        let _ = (profile, model, values, revision);
        Err(ClientError::Other(
            "this transport of the manager has no SetInstanceProfileModel".into(),
        ))
    }
    /// Points the instance profile `profile` at the server profile
    /// `server_profile`: the switch moves the ground of every entry of the
    /// profile, so every instance running it renders again. No revision: it is
    /// one set-like change. A profile the pool has no section for is
    /// [`ClientError::NoInstanceProfile`], a server profile the node has no file
    /// for is [`ClientError::NoServerProfile`]. A card the switch takes away is
    /// no refusal: the instances whose render stops on the card keep their last
    /// good pair and arrive in [`Affected`]'s `not_converged`. Guarded as a
    /// write of a served file is.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn set_instance_profile_server(
        &self,
        profile: &str,
        server_profile: &str,
    ) -> Result<Affected, ClientError> {
        let _ = (profile, server_profile);
        Err(ClientError::Other(
            "this transport of the manager has no SetInstanceProfileServer".into(),
        ))
    }
    /// Switches the Shadow `shadow` of the instance profile `profile` on or off
    /// (ARCHITECTURE.md "Switching a Shadow off"): the one line of its entry
    /// moves, nothing else of the pool. A state the Shadow has already changes
    /// nothing and answers empty. A profile the pool has no section for is
    /// [`ClientError::NoInstanceProfile`], a Shadow the profile does not list is
    /// the keyed `no-instance-profile-model`. Guarded as a write of a served
    /// file is.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn set_instance_profile_shadow_enabled(
        &self,
        profile: &str,
        shadow: &str,
        enabled: bool,
    ) -> Result<Affected, ClientError> {
        let _ = (profile, shadow, enabled);
        Err(ClientError::Other(
            "this transport of the manager has no SetInstanceProfileShadowEnabled".into(),
        ))
    }
    /// Points the instance `instance` at the instance profile `profile`,
    /// only while `instance-profiles.ini` still holds `revision`, the text
    /// the caller read: other bytes are `ClientError::Changed`, and the
    /// switch writes nothing. Guarded as a write of a served file is. Answers
    /// [`Affected`].
    fn set_instance_profile(
        &self,
        instance: &str,
        profile: &str,
        revision: &str,
    ) -> Result<Affected, ClientError> {
        let _ = (instance, profile, revision);
        Err(ClientError::Other(
            "this transport of the manager has no SetInstanceProfile".into(),
        ))
    }
    /// Sets the address of the instance `instance` to `host` and `port`
    /// (strings, as every address text on the wire; the empty host removes
    /// the key), only while `instances.ini` still holds `revision`, the text
    /// the caller read: other bytes are `ClientError::Changed`, and the
    /// address writes nothing. An address another instance of the node, or
    /// the web service, holds is `ClientError::AddressInUse`. Guarded as a
    /// write of a served file is. The address is a card fact, so the write
    /// re-renders and answers [`Affected`].
    fn set_instance_address(
        &self,
        instance: &str,
        host: &str,
        port: &str,
        revision: &str,
    ) -> Result<Affected, ClientError> {
        let _ = (instance, host, port, revision);
        Err(ClientError::Other(
            "this transport of the manager has no SetInstanceAddress".into(),
        ))
    }
    /// `SetInstanceBind`, the bind choice and dynamic port of an instance
    /// (ARCHITECTURE.md "Bind addresses as a choice, and a dynamic port"): the
    /// same guard, revision and answer as [`Self::set_instance_address`], with
    /// `bind` the choice's text and `port` the port as text (ignored when
    /// `dynamic`).
    ///
    /// The default body is for a transport that speaks to a manager of an older
    /// protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn set_instance_bind(
        &self,
        instance: &str,
        bind: &str,
        port: &str,
        dynamic: bool,
        revision: &str,
    ) -> Result<Affected, ClientError> {
        let _ = (instance, bind, port, dynamic, revision);
        Err(ClientError::Other(
            "this transport of the manager has no SetInstanceBind".into(),
        ))
    }
    /// The node's server profiles, each with the instance that points at it.
    /// Answered to any caller, as the list of instances is.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn server_profiles(&self) -> Result<Vec<ServerProfileInfo>, ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no ServerProfiles".into(),
        ))
    }
    /// Writes the model profile `profile` into `models.ini.disabled`: born
    /// switched off and assigned nothing, never overwriting a name either pool
    /// file holds (`ClientError::Invalid` with `model-profile-name-taken`).
    /// Guarded as a write of a served file is.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn create_model_profile(
        &self,
        profile: &str,
        source: &ModelProfileSource,
    ) -> Result<(), ClientError> {
        let _ = (profile, source);
        Err(ClientError::Other(
            "this transport of the manager has no CreateModelProfile".into(),
        ))
    }
    /// Removes the model profile `profile` from `models.ini`, the one pool, when
    /// no instance profile's entry lists it: a name the file has no section for
    /// is `no-model-profile-named`, one an entry lists is
    /// `model-profile-assigned` naming the instance profiles (both
    /// `ClientError::Invalid`). Guarded as a write of a served file is. A delete
    /// re-renders, so it answers [`Affected`].
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn delete_model_profile(&self, profile: &str) -> Result<Affected, ClientError> {
        let _ = profile;
        Err(ClientError::Other(
            "this transport of the manager has no DeleteModelProfile".into(),
        ))
    }
    /// Replaces the tags of the instance `instance`: the record's own list,
    /// shown by the web UI beside the tags of its server profile. Guarded as a
    /// write of a served file is: a caller who may not configure is
    /// [`ClientError::NotAuthorized`], and a list the rule refuses is
    /// [`ClientError::Invalid`], with nothing written.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn set_instance_tags(&self, instance: &str, tags: &[String]) -> Result<(), ClientError> {
        let _ = (instance, tags);
        Err(ClientError::Other(
            "this transport of the manager has no SetInstanceTags".into(),
        ))
    }
    /// Replaces the tags of model profile `profile` in `model-tags.ini`, the
    /// record of `Manager::set_model_profile_tags`: guarded as
    /// [`Self::set_instance_tags`] is, and a list the rule refuses is
    /// [`ClientError::Invalid`] with nothing written. The default body is for a
    /// transport that speaks to a manager of an older protocol.
    fn set_model_profile_tags(&self, profile: &str, tags: &[String]) -> Result<(), ClientError> {
        let _ = (profile, tags);
        Err(ClientError::Other(
            "this transport of the manager has no SetModelProfileTags".into(),
        ))
    }
    /// Writes the label of the instance `instance` (IL1): the text the web UI
    /// shows beside the id, with the spaces and tabs of its ends trimmed; the
    /// empty text removes the key, leaving no label. Guarded as a write of a
    /// served file is: a caller who may not configure is
    /// [`ClientError::NotAuthorized`], a text the rule refuses is
    /// [`ClientError::Invalid`] with `instance-bad-label` or `comment-markers`,
    /// a label another instance of the node holds is [`ClientError::Invalid`]
    /// with `instance-label-taken`, and an id the record lacks is
    /// [`ClientError::NoInstance`], each with nothing written. It works while
    /// the instance runs: the label is nothing the engine reads.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn set_instance_label(&self, instance: &str, label: &str) -> Result<(), ClientError> {
        let _ = (instance, label);
        Err(ClientError::Other(
            "this transport of the manager has no SetInstanceLabel".into(),
        ))
    }
    /// Sets the exclusive group of an instance; blank removes it.
    fn set_instance_group(&self, instance: &str, group: &str) -> Result<(), ClientError> {
        let _ = (instance, group);
        Err(ClientError::Other(
            "this transport of the manager has no SetInstanceGroup".into(),
        ))
    }
    /// Makes the instances `instance` takes turns with exactly `with`.
    fn set_instance_turns(&self, instance: &str, with: &[String]) -> Result<(), ClientError> {
        let _ = (instance, with);
        Err(ClientError::Other(
            "this transport of the manager has no SetInstanceTurns".into(),
        ))
    }
    /// Marks an instance the gateway may start, or removes the mark.
    fn set_instance_gateway_start(&self, instance: &str, on: bool) -> Result<(), ClientError> {
        let _ = (instance, on);
        Err(ClientError::Other(
            "this transport of the manager has no SetInstanceGatewayStart".into(),
        ))
    }
    /// Sets the name of server profile `profile` (N4). A transport that
    /// speaks the method overrides it; the default answers
    /// [`ClientError::Other`].
    fn set_server_profile_name(&self, profile: &str, name: &str) -> Result<(), ClientError> {
        let _ = (profile, name);
        Err(ClientError::Other(
            "this transport of the manager has no SetServerProfileName".into(),
        ))
    }
    /// Sets the name of model profile `model` (N4), answering [`Affected`]
    /// as the save of the model does. The default answers
    /// [`ClientError::Other`].
    fn set_model_profile_name(&self, model: &str, name: &str) -> Result<Affected, ClientError> {
        let _ = (model, name);
        Err(ClientError::Other(
            "this transport of the manager has no SetModelProfileName".into(),
        ))
    }
    /// Saves model profile `profile` on `engine` (NB5): the neutral `values` into the record and
    /// the engine's `form` keys into its pool, in one hold of the manager's lock. `revision` is
    /// the profile's text in that engine's view the caller read; other text is
    /// [`ClientError::Changed`] with nothing written. The default answers [`ClientError::Other`].
    fn update_model_profile(
        &self,
        profile: &str,
        engine: &str,
        values: &[(String, String)],
        form: &[(String, String)],
        revision: &str,
    ) -> Result<Affected, ClientError> {
        let _ = (profile, engine, values, form, revision);
        Err(ClientError::Other(
            "this transport of the manager has no UpdateModelProfile".into(),
        ))
    }
    /// Removes the form of model profile `profile` on `engine` (NB5), refused while an instance
    /// profile of that engine holds a Shadow of it. The default answers [`ClientError::Other`].
    fn remove_model_profile_form(
        &self,
        profile: &str,
        engine: &str,
    ) -> Result<Affected, ClientError> {
        let _ = (profile, engine);
        Err(ClientError::Other(
            "this transport of the manager has no RemoveModelProfileForm".into(),
        ))
    }
    /// `ModelInfo` of one form (NB6): the layer facts of the file the profile's form on `engine`
    /// names (llama.cpp's `model`, Strata's `native`). The default answers [`ClientError::Other`].
    fn model_info_of(&self, profile: &str, engine: &str) -> Result<ModelInfoReply, ClientError> {
        let _ = (profile, engine);
        Err(ClientError::Other(
            "this transport of the manager has no ModelInfoOf".into(),
        ))
    }
    /// Sets the name of instance profile `profile` (N4). The default answers
    /// [`ClientError::Other`].
    fn set_instance_profile_name(&self, profile: &str, name: &str) -> Result<(), ClientError> {
        let _ = (profile, name);
        Err(ClientError::Other(
            "this transport of the manager has no SetInstanceProfileName".into(),
        ))
    }
    /// The display names of every profile of the three kinds (N4), gated as a
    /// read of `models.ini`. The default answers [`ClientError::Other`].
    fn profile_names(&self) -> Result<Vec<ProfileName>, ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no ProfileNames".into(),
        ))
    }
    /// Creates a server profile of engine `engine` named `name`, its id drawn
    /// by the manager, or a copy of the profile `from` when it is not empty.
    /// Answers the id. The default answers [`ClientError::Other`].
    fn create_server_profile_named(
        &self,
        engine: &str,
        name: &str,
        from: &str,
    ) -> Result<String, ClientError> {
        let _ = (engine, name, from);
        Err(ClientError::Other(
            "this transport of the manager has no CreateServerProfileNamed".into(),
        ))
    }
    /// Creates an instance profile named `name` running `server_profile`, or a
    /// copy of the instance profile `from` when it is not empty. Answers the
    /// drawn id. The default answers [`ClientError::Other`].
    fn create_instance_profile_named(
        &self,
        name: &str,
        server_profile: &str,
        from: &str,
    ) -> Result<String, ClientError> {
        let _ = (name, server_profile, from);
        Err(ClientError::Other(
            "this transport of the manager has no CreateInstanceProfileNamed".into(),
        ))
    }
    /// Creates an instance profile named `name` running `server_profile`,
    /// copying the profile `from` and carrying only the entries `carry`
    /// names (S20b): the carried sections cross byte for byte in the source's
    /// order, the source's name drops, the source is untouched, and the answer
    /// is the drawn id. An empty `carry` is the keyed
    /// `instance-profile-empty-carry`, a carry id the source does not list is
    /// `no-instance-profile-model` `[from, model]`, and an empty `from` with a
    /// carry list is [`ClientError::NoInstanceProfile`]: the list takes the
    /// copy branch whatever `from` names. Guarded as a write of a served file
    /// is.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn create_instance_profile_named_carrying(
        &self,
        name: &str,
        server_profile: &str,
        from: &str,
        carry: &[&str],
    ) -> Result<String, ClientError> {
        let _ = (name, server_profile, from, carry);
        Err(ClientError::Other(
            "this transport of the manager has no CreateInstanceProfileNamedCarrying".into(),
        ))
    }
    /// Creates a model profile named `name` from its `values` (or a copy of the
    /// model profile `from` when it is not empty). Answers the drawn id. The
    /// default answers [`ClientError::Other`].
    fn create_model_profile_named(
        &self,
        name: &str,
        from: &str,
        values: &[(String, String)],
    ) -> Result<String, ClientError> {
        let _ = (name, from, values);
        Err(ClientError::Other(
            "this transport of the manager has no CreateModelProfileNamed".into(),
        ))
    }
    /// Creates a model profile in the engine `engine` names (`llama.cpp` or `strata`), from its
    /// `values` (or a copy of the model profile `from` when it is not empty). Answers the drawn
    /// id. The default answers [`ClientError::Other`].
    fn create_model_profile_in_engine(
        &self,
        engine: &str,
        name: &str,
        from: &str,
        values: &[(String, String)],
    ) -> Result<String, ClientError> {
        let _ = (engine, name, from, values);
        Err(ClientError::Other(
            "this transport of the manager has no CreateModelProfileInEngine".into(),
        ))
    }
    /// The node's compute devices, from the engine's own probe, with the
    /// moment of that probe: the list a model profile distributes a model
    /// over, the CPU pseudo-device left out. The reply carries the host's
    /// inventory beside the list ([`NodeDevices`]'s `ram_mib` and
    /// `cpu_threads`): the manager reads its own machine for those, so the
    /// numbers are the node's, not the engine's. The manager runs its probe
    /// for this, so it is guarded as `control` (asked without interaction,
    /// the way a read that can prompt for nothing is asked), and as every
    /// `As` method for the bff's read of a signed-in user: a caller with no
    /// right is [`ClientError::NotAuthorized`] and runs no probe.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn devices(&self) -> Result<NodeDevices, ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no Devices".into(),
        ))
    }
    /// The layer facts of the model of ONE saved model profile, by its id: the
    /// manager reads the file (its `model`, resolved as the GPU memory check
    /// resolves it) and answers the counts, the resolved path, or the keyed
    /// [`Reason`] why it has none (a profile to fetch, no `model`, a file that
    /// is missing, or one it cannot read as a GGUF). The read is the memory
    /// check's own, so it is guarded as reading `models.ini` is: `control`
    /// asked without interaction, and as every `As` method for the bff's read
    /// for a signed-in user, who must be a current member of `pai`; a caller
    /// with no right is [`ClientError::NotAuthorized`] with nothing read. An
    /// id the pool has no section for, and `*`, are
    /// [`ClientError::Invalid`] `no-model-profile-named`.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn model_info(&self, profile: &str) -> Result<ModelInfoReply, ClientError> {
        let _ = profile;
        Err(ClientError::Other(
            "this transport of the manager has no ModelInfo".into(),
        ))
    }
    /// The node's own info ([`NodeInfoReply`]): its operating system and kernel,
    /// what its Vulkan read answered, and one row per GPU with both drivers.
    /// The manager reads the host and, for the Vulkan part, runs a child of its
    /// own executable, so the read is guarded exactly as `devices` is: `control`
    /// asked without interaction, and as every `As` method for the bff's read
    /// for a signed-in user, who must be a current member of `pai`; a caller
    /// with no right is [`ClientError::NotAuthorized`] with no child spawned.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn node_info(&self) -> Result<NodeInfoReply, ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no NodeInfo".into(),
        ))
    }
    /// The node's one models folder as the model-file picker's list
    /// ([`ModelFilesReply`], M3 of "Choosing the model file on the web",
    /// `ARCHITECTURE.md`): the manager walks the folder (the bff's account
    /// cannot read it), so the read is guarded exactly as `devices` is:
    /// `control` asked without interaction, and as every `As` method for the
    /// bff's read for a signed-in user, who must be a current member of `pai`;
    /// a caller with no right is [`ClientError::NotAuthorized`] with the
    /// folder never opened.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn model_files(&self) -> Result<ModelFilesReply, ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no ModelFiles".into(),
        ))
    }
    /// `StartDownloadAs` (CM3): starts one download job and answers its id:
    /// the repository, the candidate's file, the sidecar kinds and the
    /// display name of the profile the job creates. One job at a time on the
    /// node: a second start while one runs is [`ClientError::Invalid`]
    /// `download-busy`. Guarded as `configure` is: a caller with no right is
    /// [`ClientError::NotAuthorized`] with no job started. On Windows the
    /// verb answers `not-on-this-os`.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn start_download(
        &self,
        repo: &str,
        file: &str,
        sidecars: &[String],
        name: &str,
    ) -> Result<String, ClientError> {
        let _ = (repo, file, sidecars, name);
        Err(ClientError::Other(
            "this transport of the manager has no StartDownload".into(),
        ))
    }
    /// `StrataScanAs` (S8d2): the builds Strata's scan finds in the model file of the Strata model
    /// profile `profile` ([`crate::strata_prepare::ScanAnswer`]); a refusal is keyed.
    fn strata_scan(&self, profile: &str) -> Result<crate::strata_prepare::ScanAnswer, ClientError> {
        let _ = profile;
        Err(ClientError::Other(
            "this transport of the manager has no StrataScanAs".into(),
        ))
    }
    /// `StartStrataPrepareAs` (S8d3): starts the prepare of the Strata model build `build` (an
    /// index of the fresh scan of the llama.cpp model profile `profile`) as a download job, and
    /// answers the job's id. `instance_profile` names the Strata instance profile whose Shadow the
    /// finished model gets, or none. The job's row is read through [`ManagerClient::downloads`].
    fn start_strata_prepare(
        &self,
        profile: &str,
        build: u32,
        instance_profile: Option<&str>,
        mtp: bool,
        vision: bool,
    ) -> Result<String, ClientError> {
        let _ = (profile, build, instance_profile, mtp, vision);
        Err(ClientError::Other(
            "this transport of the manager has no StartStrataPrepareAs".into(),
        ))
    }
    /// `DownloadsAs` (CM3): the node's download jobs, in start order
    /// ([`DownloadJob`]), with the bytes each has written and the profile a
    /// done job created. Guarded as `configure` is: a caller with no right is
    /// [`ClientError::NotAuthorized`] with nothing read.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn downloads(&self) -> Result<Vec<DownloadJob>, ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no Downloads".into(),
        ))
    }
    /// `ModelOriginAs` (CM6m 4): the origin row of profile `profile`'s model
    /// file, `None` when the file has no row. An id the pool names no section
    /// of is an error. Guarded as `configure` is.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn model_origin(&self, profile: &str) -> Result<Option<ModelOrigin>, ClientError> {
        let _ = profile;
        Err(ClientError::Other(
            "this transport of the manager has no ModelOrigin".into(),
        ))
    }
    /// `CancelDownloadAs` (CM3): stops a running job, its partial kept, so a
    /// retry resumes from it. An unknown job is an error; a stopped job
    /// answers nothing. Guarded as `configure` is.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn cancel_download(&self, job: &str) -> Result<(), ClientError> {
        let _ = job;
        Err(ClientError::Other(
            "this transport of the manager has no CancelDownload".into(),
        ))
    }
    /// `DiscardDownloadAs` (CM3): drops a stopped job's partials. A running
    /// job refuses [`ClientError::Invalid`] `download-running`; an unknown
    /// job is an error. Guarded as `configure` is.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn discard_download(&self, job: &str) -> Result<(), ClientError> {
        let _ = job;
        Err(ClientError::Other(
            "this transport of the manager has no DiscardDownload".into(),
        ))
    }
    /// `LinkedFiles` (CM3b): the files a model profile's section links, each
    /// with its role, its bytes, the other profiles that link it and whether
    /// the delete may take it ([`LinkedFileRow`]). Guarded as `configure` is:
    /// a caller with no right is [`ClientError::NotAuthorized`] with nothing
    /// read. An id the pool names no section of is [`ClientError::Invalid`]
    /// `no-model-profile-named`.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn linked_files(&self, profile: &str) -> Result<Vec<LinkedFileRow>, ClientError> {
        let _ = profile;
        Err(ClientError::Other(
            "this transport of the manager has no LinkedFiles".into(),
        ))
    }
    /// `DeleteModelProfileWithFiles` (CM3b): the delete of a model profile
    /// with the files of the asked roles ([`DeletedFiles`]). The refusals come
    /// first and remove nothing: an unknown id (`no-model-profile-named`), an
    /// instance profile listing it (`model-profile-assigned`), and, unless
    /// `even_if_shared`, a file of an asked role another profile still links
    /// (`model-profile-file-shared`). Guarded as `configure` is: a caller with
    /// no right is [`ClientError::NotAuthorized`] with nothing removed.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn delete_model_profile_with_files(
        &self,
        profile: &str,
        roles: &[crate::linked_files::Role],
        even_if_shared: bool,
    ) -> Result<DeletedFiles, ClientError> {
        let _ = (profile, roles, even_if_shared);
        Err(ClientError::Other(
            "this transport of the manager has no DeleteModelProfileWithFiles".into(),
        ))
    }
    /// The node's models folder as the setting of `[Node] ModelsDir` in
    /// `manager.ini` gives it (F2b of the F1 amendment (7)): the plain read,
    /// no principal and no polkit question, answering the folder's text, or
    /// the default folder (`paths::default_models_dir`) when the setting is
    /// absent.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn models_dir(&self) -> Result<String, ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no ModelsDir".into(),
        ))
    }
    /// Whether `password` is `user`'s OS password, and whether that user may
    /// configure: (ok, can_configure). The manager answers only the bff's
    /// account; anyone else is [`ClientError::NotAuthorized`].
    fn authenticate(&self, user: &str, password: &str) -> Result<(bool, bool), ClientError>;
    /// Writes the Hugging Face record of the signed-in user `principal`
    /// (`ARCHITECTURE.md` "(9) M5", M5b): the bff's account only, a principal
    /// who is a current member of `pai`. A record a rule refuses is
    /// [`ClientError::Invalid`] with `hf-token-invalid`, nothing written.
    ///
    /// The default body is for a transport that speaks to a manager of an
    /// older protocol: the call is one it cannot make, said as
    /// [`ClientError::Other`]. A transport that speaks the method overrides it.
    fn set_hf_token(
        &self,
        principal: &str,
        record: &crate::hf_account::Record,
    ) -> Result<(), ClientError> {
        let _ = (principal, record);
        Err(ClientError::Other(
            "this transport of the manager has no SetHfTokenAs".into(),
        ))
    }
    /// Removes the Hugging Face record of `principal` (M5b); an absent record
    /// is ok. The default answers [`ClientError::Other`].
    fn clear_hf_token(&self, principal: &str) -> Result<(), ClientError> {
        let _ = principal;
        Err(ClientError::Other(
            "this transport of the manager has no ClearHfTokenAs".into(),
        ))
    }
    /// The bff's read of the record (M5b): `None` when there is none. The
    /// default answers [`ClientError::Other`].
    fn hf_credentials(&self) -> Result<Option<crate::hf_account::Record>, ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no HfCredentials".into(),
        ))
    }
    /// Replaces the record's tokens when the refresh token it holds hashes to
    /// `expected` (the SHA-256 hex, M5b), keeping its account and client id. A
    /// mismatch, or no record, is [`ClientError::Changed`]. The default answers
    /// [`ClientError::Other`].
    fn refresh_hf_token(
        &self,
        expected: &str,
        record: &crate::hf_account::Record,
    ) -> Result<(), ClientError> {
        let _ = (expected, record);
        Err(ClientError::Other(
            "this transport of the manager has no RefreshHfToken".into(),
        ))
    }
    /// GW2b: creates a gateway key named `name` (the acting form when the
    /// transport acts for a principal). The key text is answered once.
    fn create_api_key(&self, name: &str) -> Result<crate::api_keys::Key, ClientError> {
        let _ = name;
        Err(ClientError::Other(
            "this transport of the manager has no CreateApiKey".into(),
        ))
    }
    /// GW2b: the gateway keys, without their text or hash.
    fn list_api_keys(&self) -> Result<Vec<ApiKeyInfo>, ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no ListApiKeys".into(),
        ))
    }
    /// GW2b: removes the gateway key of `id`.
    fn delete_api_key(&self, id: &str) -> Result<(), ClientError> {
        let _ = id;
        Err(ClientError::Other(
            "this transport of the manager has no DeleteApiKey".into(),
        ))
    }
    /// BL2: `NodeInterfaces`, the machine's interfaces with their classed
    /// addresses, no right asked. The default answers [`ClientError::Other`].
    fn node_interfaces(&self) -> Result<Vec<crate::bind::NodeInterface>, ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no NodeInterfaces".into(),
        ))
    }
    /// NS2: the framework's own settings, no right asked.
    fn node_settings(&self) -> Result<NodeSettingsReply, ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no NodeSettings".into(),
        ))
    }
    /// NS4: write one of the framework's own settings (`gateway.listen`,
    /// `node.engine-ports`); `expected` is the value the caller read.
    fn set_node_setting(
        &self,
        _key: &str,
        _value: &str,
        _expected: &str,
    ) -> Result<(), ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no SetNodeSetting".into(),
        ))
    }
    /// GW2b2: the gateway's configuration, answered to the gateway's account only.
    fn gateway_config(&self) -> Result<GatewayConfig, ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no GatewayConfig".into(),
        ))
    }
    /// GW7a1: the gateway's report (JSON text) to the switcher; the answer's JSON text.
    fn engine_sync(&self, _report: &str) -> Result<String, ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no EngineSync".into(),
        ))
    }
    /// NS7b: switch the gateway's unit on and off (the acting form when the
    /// transport acts for a principal). The default answers
    /// [`ClientError::Other`].
    fn set_gateway_enabled(&self, _on: bool) -> Result<(), ClientError> {
        Err(ClientError::Other(
            "this transport of the manager has no SetGatewayEnabled".into(),
        ))
    }
}

/// Gives the instance profile `profile` a Shadow of `original` named `base`, the
/// default name of the command line and the bff (STEP 31): when the manager
/// refuses the name as taken (`profile-name-taken`), the next of
/// `<base>_cp01`, `<base>_cp02`... is asked, and the first free one is the
/// Shadow. Any other refusal, or a name that is free, answers as the add does.
/// Answers the name the Shadow took, its id and the affected answer.
pub fn add_shadow_first_free(
    client: &dyn ManagerClient,
    profile: &str,
    original: &str,
    base: &str,
    from_profile: &str,
    from_entry: &str,
) -> Result<(String, String, Affected), ClientError> {
    let mut outcome = Err(ClientError::Unavailable);
    for name in instance_profiles::shadow_name_candidates(base) {
        outcome = client
            .add_instance_profile_shadow(profile, original, &name, from_profile, from_entry)
            .map(|(id, affected)| (name, id, affected));
        if !matches!(&outcome, Err(ClientError::Invalid(r)) if r.key == "profile-name-taken") {
            break;
        }
    }
    outcome
}

/// NS2: one setting of `NodeSettings`: the file's line, what the reader
/// uses and the keyed reason when the file's value is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeSettingRow {
    pub name: String,
    pub value: Option<String>,
    pub effective: Option<String>,
    pub reason: Option<Reason>,
    // The listen rows' choice (BL5s, ARCHITECTURE.md "(3)"): the saved `Bind`
    // as its canonical text, its `Port`, the earlier `Listen` literal while the
    // file holds no `Bind`, the revision a save sends back as `expected`, and
    // the urls the choice gives; the empty readings on the other rows.
    pub bind: Option<String>,
    pub port: Option<u16>,
    pub legacy: Option<String>,
    pub revision: Option<String>,
    pub urls: Vec<String>,
}

/// NS2: the gateway unit's facts in `NodeSettings`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayUnit {
    pub installed: bool,
    pub enabled: bool,
    pub state: String,
    /// NK2: `no`, `loopback` or `network`, computed by the manager.
    pub open: String,
}

/// NS2: the manager's `NodeSettings` answer, the four settings in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeSettingsReply {
    pub settings: Vec<NodeSettingRow>,
    pub gateway: GatewayUnit,
    pub gateway_source: String,
    /// GQ2c: the gateway's figures row (`gateway.ini`'s lines, the figures in
    /// use, the section revision and the first refused line's reason), `None`
    /// while the gateway is not installed.
    pub gateway_row: Option<crate::node_settings::GatewayFigures>,
}

/// The names of the settings, in the order a reply lists them.
const NODE_SETTING_NAMES: [&str; 5] = [
    "web.listen",
    "gateway.listen",
    "node.engine-ports",
    "node.models-dir",
    "web.session-idle",
];

/// The JSON of a `NodeSettings` answer, the shape of the web route: `settings`
/// keyed by name, each `{value, effective, reason}`, then `gateway` and
/// `gatewaySource`. The two listen settings' rows carry the choice of BL5s
/// (`bind`, `port`, `legacy`, `revision`, `urls`) beside them; the other rows
/// keep the shape they had. The `gateway` row (GQ2c) joins `settings` when the
/// reply carries figures, absent while not installed.
pub fn node_settings_json(reply: &NodeSettingsReply) -> serde_json::Value {
    let mut settings: serde_json::Map<String, serde_json::Value> = reply
        .settings
        .iter()
        .map(|row| {
            let reason = row.reason.as_ref().map_or(
                serde_json::Value::Null,
                |r| serde_json::json!({"key": r.key, "args": r.args}),
            );
            let mut value = serde_json::json!({
                "value": row.value,
                "effective": row.effective,
                "reason": reason,
            });
            if listen_setting(&row.name) {
                value["bind"] = serde_json::json!(row.bind);
                value["port"] = serde_json::json!(row.port);
                value["legacy"] = serde_json::json!(row.legacy);
                value["revision"] = serde_json::json!(row.revision);
                value["urls"] = serde_json::json!(row.urls);
            }
            (row.name.clone(), value)
        })
        .collect();
    if let Some(figures) = &reply.gateway_row {
        settings.insert("gateway".to_string(), gateway_row_json(figures));
    }
    serde_json::json!({
        "settings": settings,
        "gateway": {
            "installed": reply.gateway.installed,
            "enabled": reply.gateway.enabled,
            "state": reply.gateway.state,
            "open": reply.gateway.open,
        },
        "gatewaySource": reply.gateway_source,
    })
}

/// Whether the setting is one of the two listen ones, whose rows carry the
/// choice fields of BL5s.
fn listen_setting(name: &str) -> bool {
    matches!(
        crate::node_settings::Setting::from_name(name),
        Some(
            crate::node_settings::Setting::WebListen | crate::node_settings::Setting::GatewayListen
        )
    )
}

/// GQ2c: the `gateway` row's JSON: each figure `{value, effective}` (a null
/// value when the section holds no line), the switch (GQ7b) `{value,
/// effective}` of JSON booleans, the section revision and the keyed
/// `reason`, null when every line passes.
fn gateway_row_json(figures: &crate::node_settings::GatewayFigures) -> serde_json::Value {
    let figure = |f: &crate::node_settings::Figure| serde_json::json!({"value": f.value, "effective": f.effective});
    let mut row = serde_json::json!({
        "inFlight": figure(&figures.in_flight),
        "queueLength": figure(&figures.queue_length),
        "queueWait": figure(&figures.queue_wait),
        "bodySize": figure(&figures.body_size),
        "affinityTtl": figure(&figures.affinity_ttl),
        "keepalive": {"value": figures.keepalive.value, "effective": figures.keepalive.effective},
        "keepaliveIdle": figure(&figures.keepalive_idle),
        "keepaliveInterval": figure(&figures.keepalive_interval),
        "keepaliveCount": figure(&figures.keepalive_count),
        "revision": figures.revision,
        "reason": figures.reason.as_ref().map_or(
            serde_json::Value::Null,
            |r| serde_json::json!({"key": r.key, "args": r.args}),
        ),
    });
    for (key, held) in crate::gateway_cfg::SWITCH_KEYS.iter().zip(&figures.switch) {
        row[key.member] = figure(held);
    }
    row
}

/// The `NodeSettingsReply` a reply's JSON holds, the rows in the design's
/// order; `None` when a part is missing or of another shape. The
/// `web.session-idle` row alone may be absent: an older manager has none.
pub fn node_settings_of(v: &serde_json::Value) -> Option<NodeSettingsReply> {
    use serde_json::Value;
    let text = |v: &Value, key: &str| match v.get(key)? {
        Value::Null => Some(None),
        Value::String(s) => Some(Some(s.clone())),
        _ => None,
    };
    // The BL5s choice fields read back when the document holds them: a
    // document from before the fields answers their empty readings.
    let maybe_text = |v: &Value, key: &str| match v.get(key) {
        None | Some(Value::Null) => Some(None),
        Some(Value::String(s)) => Some(Some(s.clone())),
        Some(_) => None,
    };
    let settings = v.get("settings")?;
    let rows = NODE_SETTING_NAMES
        .iter()
        .filter(|name| {
            settings.get(name).is_some()
                || crate::node_settings::Setting::from_name(name)
                    != Some(crate::node_settings::Setting::WebSessionIdle)
        })
        .map(|name| {
            let row = settings.get(name)?;
            let reason = match row.get("reason")? {
                Value::Null => None,
                r => Some(Reason {
                    key: r.get("key")?.as_str()?.to_string(),
                    args: r
                        .get("args")?
                        .as_array()?
                        .iter()
                        .map(|a| a.as_str().map(str::to_string))
                        .collect::<Option<Vec<_>>>()?,
                }),
            };
            let port = match row.get("port") {
                None | Some(Value::Null) => None,
                Some(p) => Some(u16::try_from(p.as_u64()?).ok()?),
            };
            let urls = match row.get("urls") {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::Array(list)) => list
                    .iter()
                    .map(|u| u.as_str().map(str::to_string))
                    .collect::<Option<Vec<_>>>()?,
                Some(_) => return None,
            };
            Some(NodeSettingRow {
                name: (*name).to_string(),
                value: text(row, "value")?,
                effective: text(row, "effective")?,
                reason,
                bind: maybe_text(row, "bind")?,
                port,
                legacy: maybe_text(row, "legacy")?,
                revision: maybe_text(row, "revision")?,
                urls,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    // GQ2c: the `gateway` row. Absent (an older manager, or a gateway not
    // installed) decodes as no row, never as no answer; a row of another shape
    // makes the reply no answer, as a field of another shape does.
    let gateway_row = match settings.get("gateway") {
        None | Some(Value::Null) => None,
        Some(row) => {
            let figure = |key: &str| {
                let f = row.get(key)?;
                Some(crate::node_settings::Figure {
                    value: match f.get("value")? {
                        Value::Null => None,
                        Value::String(s) => Some(s.clone()),
                        _ => return None,
                    },
                    effective: u32::try_from(f.get("effective")?.as_u64()?).ok()?,
                })
            };
            // GQ7b: the switch's member, `{value: bool | null, effective:
            // bool}`: the line's boolean, null when the section holds no
            // line, and the switch in use. A member of another shape makes
            // the reply no answer, as the figures' do.
            let flag = |key: &str| {
                let f = row.get(key)?;
                Some(crate::node_settings::FlagFigure {
                    value: match f.get("value")? {
                        Value::Null => None,
                        Value::Bool(b) => Some(*b),
                        _ => return None,
                    },
                    effective: f.get("effective")?.as_bool()?,
                })
            };
            let reason = match row.get("reason")? {
                Value::Null => None,
                r => Some(Reason {
                    key: r.get("key")?.as_str()?.to_string(),
                    args: r
                        .get("args")?
                        .as_array()?
                        .iter()
                        .map(|a| a.as_str().map(str::to_string))
                        .collect::<Option<Vec<_>>>()?,
                }),
            };
            // The switching figures, optional as the members above: a row
            // without one reads its default.
            let mut switch =
                crate::gateway_cfg::SWITCH_KEYS.map(|key| crate::node_settings::Figure {
                    value: None,
                    effective: key.default,
                });
            for (held, key) in switch.iter_mut().zip(crate::gateway_cfg::SWITCH_KEYS) {
                if row.get(key.member).is_some() {
                    *held = figure(key.member)?;
                }
            }
            Some(crate::node_settings::GatewayFigures {
                in_flight: figure("inFlight")?,
                queue_length: figure("queueLength")?,
                queue_wait: figure("queueWait")?,
                body_size: figure("bodySize")?,
                // GW5c: the fifth figure, optional in a reply from an older
                // manager (GQ2c's row predates it): absent, it reads as the
                // gateway's own default, never as no row.
                affinity_ttl: match row.get("affinityTtl") {
                    None => crate::node_settings::Figure {
                        value: None,
                        effective: crate::gateway_cfg::DEFAULT_AFFINITY_TTL,
                    },
                    Some(_) => figure("affinityTtl")?,
                },
                // The four keepalive members (GQ7b), optional in a reply
                // from an older manager (the row predates them): absent,
                // they read as the gateway's own defaults, never as no row,
                // as `affinityTtl` does.
                keepalive: match row.get("keepalive") {
                    None => crate::node_settings::FlagFigure {
                        value: None,
                        effective: crate::gateway_cfg::DEFAULT_KEEPALIVE,
                    },
                    Some(_) => flag("keepalive")?,
                },
                keepalive_idle: match row.get("keepaliveIdle") {
                    None => crate::node_settings::Figure {
                        value: None,
                        effective: crate::gateway_cfg::DEFAULT_KEEPALIVE_IDLE,
                    },
                    Some(_) => figure("keepaliveIdle")?,
                },
                keepalive_interval: match row.get("keepaliveInterval") {
                    None => crate::node_settings::Figure {
                        value: None,
                        effective: crate::gateway_cfg::DEFAULT_KEEPALIVE_INTERVAL,
                    },
                    Some(_) => figure("keepaliveInterval")?,
                },
                keepalive_count: match row.get("keepaliveCount") {
                    None => crate::node_settings::Figure {
                        value: None,
                        effective: crate::gateway_cfg::DEFAULT_KEEPALIVE_COUNT,
                    },
                    Some(_) => figure("keepaliveCount")?,
                },
                switch,
                revision: row.get("revision")?.as_str()?.to_string(),
                reason,
            })
        }
    };
    let gateway = v.get("gateway")?;
    // NK2: `open` is the manager's word, one of the three; absent, or a value
    // that is no word, makes the reply no answer, as a field of another
    // shape does.
    let open = gateway.get("open")?.as_str()?;
    if !matches!(open, "no" | "loopback" | "network") {
        return None;
    }
    Some(NodeSettingsReply {
        settings: rows,
        gateway: GatewayUnit {
            installed: gateway.get("installed")?.as_bool()?,
            enabled: gateway.get("enabled")?.as_bool()?,
            state: gateway.get("state")?.as_str()?.to_string(),
            open: open.to_string(),
        },
        gateway_source: v.get("gatewaySource")?.as_str()?.to_string(),
        gateway_row,
    })
}

/// The error of a `NodeSettings` reply that is no settings document.
pub(crate) fn node_settings_refused() -> ClientError {
    ClientError::Other("the manager's NodeSettings reply is not a settings document".into())
}

/// The JSON of a `NodeInterfaces` answer (BL2): the list, each interface a row
/// of `name`, `up`, `loopback` and `addresses`, each address `ip` and `scope`.
pub fn node_interfaces_json(interfaces: &[crate::bind::NodeInterface]) -> serde_json::Value {
    serde_json::Value::Array(
        interfaces
            .iter()
            .map(|iface| {
                serde_json::json!({
                    "name": iface.name,
                    "up": iface.up,
                    "loopback": iface.loopback,
                    "addresses": iface.addresses.iter().map(|addr| serde_json::json!({
                        "ip": addr.ip.to_string(),
                        "scope": addr.scope.as_str(),
                    })).collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
}

/// The interface list a reply's JSON holds; `None` when a part is missing or of
/// another shape, every field read strictly.
pub fn node_interfaces_of(v: &serde_json::Value) -> Option<Vec<crate::bind::NodeInterface>> {
    v.as_array()?
        .iter()
        .map(|iface| {
            Some(crate::bind::NodeInterface {
                name: iface.get("name")?.as_str()?.to_string(),
                up: iface.get("up")?.as_bool()?,
                loopback: iface.get("loopback")?.as_bool()?,
                addresses: iface
                    .get("addresses")?
                    .as_array()?
                    .iter()
                    .map(|addr| {
                        Some(crate::bind::NodeAddress {
                            ip: addr.get("ip")?.as_str()?.parse().ok()?,
                            scope: crate::bind::Scope::from_text(addr.get("scope")?.as_str()?)?,
                        })
                    })
                    .collect::<Option<Vec<_>>>()?,
            })
        })
        .collect()
}

/// The error of a `NodeInterfaces` reply that is no interface list.
pub(crate) fn node_interfaces_refused() -> ClientError {
    ClientError::Other("the manager's NodeInterfaces reply is not an interface list".into())
}

/// The error of a `GatewayConfig` reply that is no configuration: a fixed text,
/// since the reply carries the hashes of the keys.
fn gateway_reply_refused() -> ClientError {
    ClientError::Other("the manager's GatewayConfig reply is not a configuration".into())
}

/// The `hf.ini` text of a record the client sends. A record no rule holds is
/// refused here as the manager would refuse it: nothing is sent.
pub(crate) fn hf_record_text(record: &crate::hf_account::Record) -> Result<String, ClientError> {
    record.render().map_err(|_| {
        ClientError::Invalid(crate::checks::Refusal {
            key: "hf-token-invalid",
            values: Vec::new(),
        })
    })
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;
